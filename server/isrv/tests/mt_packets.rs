//! 청크 패킷 캐시 시험 (docs/lanes/rs-perf2.md).
//!
//! 정품 `gx.a(amy, boolean, int)` (S21/S26 본문 만들기)는 플레이어마다 새로 만든다. isrv 는 같은
//! 청크를 여러 명에게 보낼 때 한 번 만든 본문을 재사용한다 (청크 rev 가 바뀌면 무효).
//!
//! 1) `same_spot_two_players_get_identical_chunk_bytes`: 한 자리에 둘이 접속해 받은 S26 의 청크
//!    본문 바이트가 같은지 (캐시를 켠 채로).
//! 2) `ten_players_same_spot_tick`: 10명이 같은 자리에 접속해 289청크씩 받는 동안의 틱 시간을
//!    캐시 끔/켬으로 잰다 (블록을 해독하지 않는 가벼운 봇 — 메모리).
mod common;

use mc189_isrv::proto::{self, Buf, Out};
use mc189_isrv::{start, NewWorld, Options};
use std::collections::{HashMap, HashSet};
use std::io::{BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// 봇이 받은 S26 패킷들에서 (청크 → 본문 바이트). 본문 길이는 단면 표에서 센다
/// (정품 gx: 단면당 블록 8192 + 블록빛 2048 [+ 하늘빛 2048], 끝에 바이옴 256)
fn s26_bodies(b: &common::Bot) -> HashMap<(i32, i32), Vec<u8>> {
    let mut out = HashMap::new();
    for p in &b.log {
        let mut buf = Buf::new(p);
        if buf.varint().ok() != Some(0x26) {
            continue;
        }
        let Ok(sky) = buf.bool() else { continue };
        let Ok(n) = buf.varint() else { continue };
        let mut metas = Vec::new();
        for _ in 0..n {
            let (Ok(x), Ok(z), Ok(m)) = (buf.i32(), buf.i32(), buf.u16()) else { break };
            metas.push((x, z, m));
        }
        for (cx, cz, m) in metas {
            let len = m.count_ones() as usize * if sky { 12288 } else { 10240 } + 256;
            let Ok(d) = buf.take(len) else { break };
            out.insert((cx, cz), d.to_vec());
        }
    }
    out
}

/// 청크 좌표만 세는 가벼운 1.8.9 봇 (본문은 버린다 — 10명 시험에서 메모리를 쓰지 않게)
struct Tiny {
    ws: TcpStream,
    rx: Receiver<Vec<u8>>,
    chunks: HashSet<(i32, i32)>,
}

impl Tiny {
    fn join(port: u16, name: &str) -> Tiny {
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
        Tiny { ws: ws2, rx, chunks: HashSet::new() }
    }

    fn send(&mut self, o: Out) {
        let _ = self.ws.write_all(&proto::frame(&o.0, 256));
    }

    /// 받은 패킷을 처리하며 조건이 참이 될 때까지 (또는 마감까지)
    fn until(&mut self, deadline: Instant, mut f: impl FnMut(&Tiny) -> bool) -> bool {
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

fn opts(dir: &Path, cache: bool) -> Options {
    let mut o = Options::new(dir);
    // 기본 지형(단면 6개 안팎)으로 둔다 — 평지는 단면이 2개뿐이라 본문 만들기 값이 작아
    // 캐시 효과가 틱 시간에 묻힌다. 실제 세계에 가까운 쪽으로 잰다.
    o.create = Some(NewWorld { name: "pkt".into(), seed: 7, game_mode: 1, hardcore: false, cheats: true, generator: "default".into(), generator_options: String::new(), map_features: false, difficulty: 0 });
    o.view_distance = 10;
    o.max_players = 12;
    o.host = Some("p0".into());
    o.cheats = Some(true);
    o.work_threads = 8;
    o.packet_cache = cache;
    o
}

/// 10명 시험용: 쓰기 스레드의 zlib 압축이 서버 스레드와 CPU 를 다투면 틱 시간이 흔들린다 —
/// 서버 스레드가 하는 본문 만들기 값만 재려고 압축을 끈다 (정품 network-compression-threshold -1)
fn opts_nocompress(dir: &Path, cache: bool) -> Options {
    let mut o = opts(dir, cache);
    o.compression_threshold = -1;
    o
}

#[test]
fn same_spot_two_players_get_identical_chunk_bytes() {
    let dir = common::tmp("perf2-pkt-bytes");
    let mut o = opts(&dir, true);
    o.view_distance = 4;
    let h = start(o).unwrap();
    // 무작위 틱(le.h)이 돌면 두 사람이 들어오는 사이에 잎의 check_decay 비트 같은 게 바뀌어 청크가 정말 달라진다 —
    // 캐시 바이트 비교만 보려고 먼저 들어온 사람이 무작위 틱을 끄고 나서 둘을 들인다
    let mut host = common::Bot::join(h.port, "p0");
    host.chat("/gamerule randomTickSpeed 0");
    host.pump(0.5);
    let mut a = common::Bot::join(h.port, "a");
    let mut b = common::Bot::join(h.port, "b");
    // 같은 자리 (스폰). 둘 다 81청크를 받을 때까지
    assert!(a.until(30.0, |a| a.chunks.len() >= 81), "a 청크 {}", a.chunks.len());
    assert!(b.until(30.0, |b| b.chunks.len() >= 81), "b 청크 {}", b.chunks.len());
    let ba = s26_bodies(&a);
    let bb = s26_bodies(&b);
    assert!(!ba.is_empty() && !bb.is_empty(), "S26 본문을 못 읽었다 {} {}", ba.len(), bb.len());
    let mut common_n = 0;
    for (k, da) in &ba {
        let Some(db) = bb.get(k) else { continue };
        common_n += 1;
        assert_eq!(da, db, "청크 {k:?} 의 S26 본문 바이트가 두 플레이어에서 다르다");
    }
    eprintln!("[수치] 두 플레이어가 같은 자리에서 받은 청크 {common_n}개, 본문 바이트 전부 같음");
    assert!(common_n >= 60, "공통 청크가 적다: {common_n}");
    drop((a, b, host));
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// 10명이 같은 자리에 접속해 289청크씩 받는 동안 (틱 최장 ms, 평균 ms, 걸린 초)
fn run_ten(cache: bool, tag: &str) -> (f64, f64, f64) {
    let dir = common::tmp(&format!("perf2-pkt-{tag}"));
    let h = start(opts_nocompress(&dir, cache)).unwrap();
    // 몹 틱이 최장 틱을 흐리지 않게 스폰을 끈다 (청크 스트리밍만 재도록)
    h.command("gamerule doMobSpawning false");
    std::thread::sleep(Duration::from_millis(100));
    h.reset_tick_stats();
    let t0 = Instant::now();
    let mut bots: Vec<Tiny> = (0..10).map(|k| Tiny::join(h.port, &format!("p{k}"))).collect();
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        let mut all = true;
        for b in bots.iter_mut() {
            all &= b.chunks.len() >= 441;
            if !all {
                b.until(deadline.min(Instant::now() + Duration::from_millis(100)), |b| b.chunks.len() >= 441);
            }
        }
        if all || Instant::now() > deadline {
            assert!(all, "청크가 다 안 왔다: {:?}", bots.iter().map(|b| b.chunks.len()).collect::<Vec<_>>());
            break;
        }
    }
    let wall = t0.elapsed().as_secs_f64();
    let (max, avg, n) = h.tick_stats();
    drop(bots);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
    eprintln!("[수치] {tag}: 10명×441청크 {wall:.2}s (틱 {n}개), 틱 최장 {max:.1}ms, 평균 {avg:.2}ms");
    (max, avg, wall)
}

#[test]
fn ten_players_same_spot_tick() {
    // 부하가 흔들리는 기계라 한 번씩만 재면 흔들린다 — 세 번 재서 가운데 값을 쓴다
    let mut off = Vec::new();
    let mut on = Vec::new();
    for _ in 0..3 {
        off.push(run_ten(false, "cache-off"));
        on.push(run_ten(true, "cache-on"));
    }
    off.sort_by(|a, b| a.1.total_cmp(&b.1));
    on.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (max_off, avg_off, wall_off) = off[1];
    let (max_on, avg_on, wall_on) = on[1];
    eprintln!("[수치] 청크 패킷 캐시: 평균 틱 {avg_off:.2}ms → {avg_on:.2}ms, 최장 {max_off:.1}ms → {max_on:.1}ms, 준비 {wall_off:.2}s → {wall_on:.2}s");
    eprintln!("[수치] 평균 틱 표본(캐시 끔) {:?}", off.iter().map(|r| (r.1 * 100.0).round() / 100.0).collect::<Vec<_>>());
    eprintln!("[수치] 평균 틱 표본(캐시 켬) {:?}", on.iter().map(|r| (r.1 * 100.0).round() / 100.0).collect::<Vec<_>>());
    assert!(avg_on < avg_off * 0.95, "캐시로 평균 틱이 줄지 않았다: {avg_off:.2} → {avg_on:.2}");
}
