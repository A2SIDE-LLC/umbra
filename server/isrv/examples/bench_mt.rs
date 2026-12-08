//! 성능 측정 (docs/lanes/rs-mt.md): "10명이 서로 3000칸씩 떨어진 곳으로 순간이동" 상황에서
//!   (a) 모든 청크가 준비될 때까지 걸린 시간
//!   (b) 그동안 최장 틱 시간 (ms)
//!   (c) 서버 스레드(isrv-server + isrv-gen-*) 평균 CPU 코어 사용률
//! 을 작업 스레드 1개(순차)와 코어 수-1개(병렬)로 각각 재서 표로 찍는다.
//!
//! 실행:
//!   cd server/isrv
//!   CARGO_TARGET_DIR=~/.cache/mc189rs-rs-mt-target nice cargo run --release -j3 --example bench_mt
//! 인자: [시야거리=10] [플레이어수=10] [간격=3000]
use mc189_isrv::proto::{self, Buf, Out};
use mc189_isrv::{start, NewWorld, Options};
use std::collections::HashSet;
use std::io::{BufReader, Write};
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// 시험용 최소 1.8.9 클라: 로그인, 킵얼라이브 응답, S08 확인(C06), 받은 청크 수만 센다
struct Bot {
    ws: TcpStream,
    rx: Receiver<Vec<u8>>,
    chunks: HashSet<(i32, i32)>,
    eid: i32,
}

impl Bot {
    fn join(port: u16, name: &str) -> Bot {
        let s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_nodelay(true).unwrap();
        let mut ws = s.try_clone().unwrap();
        let mut hs = Out::id(0);
        hs.varint(47).string("127.0.0.1").u16(port).varint(2);
        ws.write_all(&proto::frame(&hs.0, -1)).unwrap();
        let mut ls = Out::id(0);
        ls.string(name);
        ws.write_all(&proto::frame(&ls.0, -1)).unwrap();
        let mut rd = BufReader::new(s.try_clone().unwrap());
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut thr = -1;
        loop {
            let p = proto::read_packet(&mut rd, thr).unwrap();
            let mut b = Buf::new(&p);
            match b.varint().unwrap() {
                0x03 => thr = b.varint().unwrap(),
                0x02 => break,
                0x00 => panic!("로그인 거부: {}", b.string(32767).unwrap()),
                x => panic!("로그인 중 모르는 패킷 {x}"),
            }
        }
        s.set_read_timeout(None).unwrap();
        let (tx, rx) = mpsc::channel();
        let ws2 = s.try_clone().unwrap();
        std::thread::spawn(move || {
            while let Ok(p) = proto::read_packet(&mut rd, thr) {
                if tx.send(p).is_err() {
                    break;
                }
            }
        });
        Bot { ws: ws2, rx, chunks: HashSet::new(), eid: 0 }
    }

    fn send(&mut self, o: Out) {
        let _ = self.ws.write_all(&proto::frame(&o.0, 256));
    }

    /// 받은 패킷을 처리하며 조건이 참이 될 때까지 (또는 마감까지)
    fn until(&mut self, deadline: Instant, mut f: impl FnMut(&Bot) -> bool) -> bool {
        loop {
            if f(self) {
                return true;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return f(self);
            }
            match self.rx.recv_timeout(left.min(Duration::from_millis(50))) {
                Ok(p) => {
                    let mut b = Buf::new(&p);
                    let Ok(id) = b.varint() else { continue };
                    match id {
                        0x00 => {
                            if let Ok(k) = b.varint() {
                                let mut o = Out::id(0);
                                o.varint(k);
                                self.send(o);
                            }
                        }
                        0x01 => self.eid = b.i32().unwrap_or(0),
                        0x08 => {
                            // 정품 클라처럼 받은 자리를 C06 으로 확인
                            if let (Ok(x), Ok(y), Ok(z), Ok(yaw), Ok(pitch)) = (b.f64(), b.f64(), b.f64(), b.f32(), b.f32()) {
                                let mut o = Out::id(0x06);
                                o.f64(x).f64(y).f64(z).f32(yaw).f32(pitch).bool(false);
                                self.send(o);
                            }
                        }
                        0x21 => {
                            if let (Ok(x), Ok(z), Ok(full), Ok(mask)) = (b.i32(), b.i32(), b.bool(), b.u16()) {
                                let _ = b.varint();
                                if full && mask == 0 {
                                    self.chunks.remove(&(x, z));
                                } else {
                                    self.chunks.insert((x, z));
                                }
                            }
                        }
                        0x26 => {
                            let _sky = b.bool().unwrap_or(true);
                            let n = b.varint().unwrap_or(0);
                            for _ in 0..n {
                                if let (Ok(x), Ok(z), Ok(_m)) = (b.i32(), b.i32(), b.u16()) {
                                    self.chunks.insert((x, z));
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return f(self),
            }
        }
    }
}

/// 이 프로세스의 상주 메모리 (MiB)
fn rss_mib() -> f64 {
    let Ok(s) = std::fs::read_to_string("/proc/self/statm") else { return 0.0 };
    let pages: f64 = s.split_whitespace().nth(1).and_then(|v| v.parse().ok()).unwrap_or(0.0);
    pages * 4096.0 / (1024.0 * 1024.0)
}

/// 이 프로세스에서 이름이 `isrv-server`/`isrv-gen-*` 인 스레드들의 CPU 틱 합 (utime+stime)
fn server_cpu_ticks() -> u64 {
    cpu_ticks(false)
}

/// `all` 이면 `isrv-*` 전부(연결 쓰기 스레드의 zlib 압축·저장 워커 포함) — 표의 (c) 는 서버+생성만이다
fn cpu_ticks(all: bool) -> u64 {
    let mut sum = 0;
    let Ok(rd) = std::fs::read_dir("/proc/self/task") else { return 0 };
    for e in rd.flatten() {
        let Ok(stat) = std::fs::read_to_string(e.path().join("stat")) else { continue };
        let Some(i) = stat.rfind(')') else { continue };
        let name = stat[..i].rsplit('(').next().unwrap_or("");
        let keep = if all { name.starts_with("isrv-") } else { name == "isrv-server" || name.starts_with("isrv-gen-") };
        if !keep {
            continue;
        }
        let rest: Vec<&str> = stat[i + 1..].split_whitespace().collect();
        // rest[0]=state … rest[11]=utime, rest[12]=stime
        let u: u64 = rest.get(11).and_then(|s| s.parse().ok()).unwrap_or(0);
        let s: u64 = rest.get(12).and_then(|s| s.parse().ok()).unwrap_or(0);
        sum += u + s;
    }
    sum
}

struct Row {
    label: String,
    threads: usize,
    ready: f64,
    max_tick: f64,
    avg_tick: f64,
    cores: f64,
}

fn run(label: &str, threads: usize, view: i32, players: usize, gap: i32, seed: i64, budget: f64) -> Row {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../.scratch/isrv/bench-{label}"));
    let _ = std::fs::remove_dir_all(&dir);
    let mut o = Options::new(&dir);
    o.create = Some(NewWorld { name: "bench".into(), seed, game_mode: 1, hardcore: false, cheats: true, generator: "default".into(), generator_options: String::new(), map_features: true, difficulty: 0 });
    o.view_distance = view;
    o.max_players = players + 1;
    o.host = Some("b0".into());
    o.cheats = Some(true);
    o.work_threads = threads;
    o.gen_budget_ms = budget;
    o.mob_seed = Some(1234);
    let t = Instant::now();
    let h = start(o).unwrap();
    eprintln!("[{label}] 서버 시작(스폰 625청크 포함) {:?}", t.elapsed());
    let mut bots: Vec<Bot> = (0..players).map(|k| Bot::join(h.port, &format!("b{k}"))).collect();
    let per = ((2 * view + 1) * (2 * view + 1)) as usize;
    let warm = Instant::now() + Duration::from_secs(120);
    for b in &mut bots {
        b.until(warm, |b| b.chunks.len() >= per);
    }
    eprintln!("[{label}] 접속 직후 청크 {}/{} (적재 {}청크, RSS {:.0}MiB)", bots[0].chunks.len(), per, h.chunks(), rss_mib());
    // 목표 자리 둘레의 청크 목록 (이것이 다 오면 "모든 청크 준비")
    let targets: Vec<(i32, i32)> = (0..players).map(|k| ((((k as i32) + 1) * gap) >> 4, 0)).collect();
    let squares: Vec<Vec<(i32, i32)>> = targets
        .iter()
        .map(|&(tcx, tcz)| {
            let mut v = Vec::with_capacity(per);
            for x in tcx - view..=tcx + view {
                for z in tcz - view..=tcz + view {
                    v.push((x, z));
                }
            }
            v
        })
        .collect();
    // 측정 시작
    h.reset_tick_stats();
    let t0 = Instant::now();
    let c0 = server_cpu_ticks();
    let a0 = cpu_ticks(true);
    for k in 0..players {
        h.command(&format!("tp b{k} {} 120 0", (k as i32 + 1) * gap));
    }
    let deadline = t0 + Duration::from_secs(300);
    let mut all = false;
    while Instant::now() < deadline {
        all = true;
        for (k, b) in bots.iter_mut().enumerate() {
            let need = &squares[k];
            if need.iter().all(|c| b.chunks.contains(c)) {
                continue;
            }
            let until = Instant::now() + Duration::from_millis(200);
            b.until(until, |b| need.iter().all(|c| b.chunks.contains(c)));
            all &= need.iter().all(|c| b.chunks.contains(c));
        }
        // 최소 1초는 재서 틱 표본을 남긴다
        if all && t0.elapsed() > Duration::from_secs(1) {
            break;
        }
    }
    let got: Vec<usize> = bots.iter().enumerate().map(|(k, b)| squares[k].iter().filter(|c| b.chunks.contains(c)).count()).collect();
    eprintln!("[{label}] 목표 둘레 받은 청크 {got:?} / {}", per);
    let ready = t0.elapsed().as_secs_f64();
    let wall = ready.max(0.001);
    let c1 = server_cpu_ticks();
    let a1 = cpu_ticks(true);
    let (max_tick, avg_tick, n) = h.tick_stats();
    let cores = (c1.saturating_sub(c0)) as f64 / 100.0 / wall;
    let cores_all = (a1.saturating_sub(a0)) as f64 / 100.0 / wall;
    eprintln!("[{label}] 준비 {} ({all}), 틱 {n}개, 최장 {max_tick:.1}ms, 평균 {avg_tick:.2}ms, 코어 {cores:.2} (isrv-* 전체 {cores_all:.2})", if all { format!("{ready:.2}s") } else { format!("{ready:.2}s (시간 초과)") });
    eprintln!("[{label}] 준비 뒤 적재 {}청크, RSS {:.0}MiB", h.chunks(), rss_mib());
    let r = Row { label: label.into(), threads: h_workers(&h), ready: if all { ready } else { f64::NAN }, max_tick, avg_tick, cores };
    drop(bots);
    // 모두 나간 뒤 내리기(200틱마다) + 힙 반환(다른 스레드)이 돌 시간을 준다
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(250));
    }
    eprintln!("[{label}] 모두 나간 뒤 적재 {}청크, RSS {:.0}MiB", h.chunks(), rss_mib());
    // 진단: 남은 것이 할당기 몫인지 — 이 스레드에서 직접 힙을 돌려 달라고 해 본다
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        // SAFETY: glibc malloc_trim(0) — 인자 0 은 가능한 만큼 반환
        unsafe {
            malloc_trim(0);
        }
    }
    eprintln!("[{label}] 직접 trim 뒤 RSS {:.0}MiB", rss_mib());
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
    r
}

/// 실제로 띄운 작업 스레드 수 (Handle 로는 모르므로 서버 로그 대신 프로세스 스레드 이름으로 센다)
fn h_workers(_h: &mc189_isrv::Handle) -> usize {
    let Ok(rd) = std::fs::read_dir("/proc/self/task") else { return 0 };
    let mut n = 0;
    for e in rd.flatten() {
        let Ok(stat) = std::fs::read_to_string(e.path().join("stat")) else { continue };
        if let Some(i) = stat.rfind(')') {
            if stat[..i].contains("(isrv-gen-") {
                n += 1;
            }
        }
    }
    n
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let view: i32 = a.first().and_then(|s| s.parse().ok()).unwrap_or(10);
    let players: usize = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    let gap: i32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(3000);
    let budgets: Vec<f64> = match a.get(3) {
        Some(s) => s.split(',').filter_map(|v| v.parse().ok()).collect(),
        None => vec![45.0],
    };
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let only = std::env::var("ISRV_BENCH_ONLY").unwrap_or_default();
    let mut rows = Vec::new();
    if only != "par" {
        rows.push(run("순차", 1, view, players, gap, 12345, 0.0));
    }
    if only != "seq" {
        for b in budgets {
            rows.push(run(&format!("병렬(예산 {b:.0}ms)"), cores.saturating_sub(1), view, players, gap, 12345, b));
        }
    }
    println!();
    println!("| 설정 | 작업 스레드 | (a) 모든 청크 준비 | (b) 최장 틱 | (b) 평균 틱 | (c) 서버 CPU 코어 |");
    println!("|---|---|---|---|---|---|");
    for r in &rows {
        println!("| {} | {} | {:.2}s | {:.1}ms | {:.2}ms | {:.2} |", r.label, r.threads, r.ready, r.max_tick, r.avg_tick, r.cores);
    }
    println!();
    println!("(시야 {view}, 플레이어 {players}명, 간격 {gap}칸, 청크/명 {}개, 코어 {cores})", (2 * view + 1) * (2 * view + 1));
}
