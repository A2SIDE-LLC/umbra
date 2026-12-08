//! 화살 프로토콜 시험: 스켈레톤이 8칸 앞 플레이어를 쏜다 → 받은 S06 체력 감소를 모은다.
//! 같은 순서를 정품 1.8.9 server.jar 에도 돌려 (기본 무시 시험) 수치를 나란히 찍는다:
//!   cargo test --release --test arrows -- --ignored --nocapture
//! 정품 jar 는 ISRV_VANILLA_JAR 로 지정한다 (정품 jar 는 이 저장소에 없다). 127.0.0.1 빈 포트에 띄우고 콘솔(stdin)로 명령한다.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::Buf;
use mc189_isrv::{start, NewWorld, Options};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
struct Run {
    shots: usize,
    hits: Vec<f32>,
    /// 소환부터 첫 화살까지 (초)
    first: f64,
    /// 화살 사이 (초)
    gaps: Vec<f64>,
}

fn arrow_spawns(b: &Bot) -> usize {
    b.log.iter().filter(|p| p[0] == 0x0E && { let mut r = Buf::new(&p[1..]); r.varint().unwrap(); r.u8().unwrap() == 60 }).count()
}

/// 서버 하나에 붙어 난이도 d 로 스켈레톤 사격을 `want` 번 맞을 때까지 (또는 secs 초) 본다
fn skeleton_run(port: u16, cmd: &mut dyn FnMut(&str), d: u8, want: usize, secs: f64) -> Run {
    let mut bot = Bot::join(port, "host");
    assert!(bot.until(20.0, |b| b.chunks.len() >= 9 && b.health.is_some()), "입장");
    for c in ["gamerule doMobSpawning false", &format!("difficulty {d}"), "time set 18000", "tp host 0.5 4 0.5", "gamemode 0 host"] {
        cmd(c);
    }
    bot.pump(1.0);
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.3);
    let mut last = bot.health.unwrap().0;
    let mut run = Run::default();
    cmd("summon Skeleton 0.5 4 8.5");
    let t0 = Instant::now();
    let mut seen = arrow_spawns(&bot);
    let mut last_shot: Option<Instant> = None;
    let end = t0 + Duration::from_secs_f64(secs);
    while Instant::now() < end && run.hits.len() < want {
        // 정품 클라처럼 틱마다 C03 (정품 lf.bQ 입장 무적 60틱은 C03 → onUpdateEntity 에서만 줄어든다)
        let mut o = mc189_isrv::proto::Out::id(0x03);
        o.bool(true);
        bot.send(o);
        bot.pump(0.05);
        let n = arrow_spawns(&bot);
        if n > seen {
            let now = Instant::now();
            match last_shot {
                None => run.first = (now - t0).as_secs_f64(),
                Some(l) => run.gaps.push((now - l).as_secs_f64()),
            }
            last_shot = Some(now);
            run.shots += n - seen;
            seen = n;
        }
        if let Some((h, _)) = bot.health {
            if h < last - 0.01 {
                run.hits.push(last - h);
            }
            last = h;
            if h <= 0.0 {
                break;
            }
        }
    }
    run
}

fn summary(tag: &str, d: u8, r: &Run) -> String {
    let n = r.hits.len().max(1) as f32;
    let mean = r.hits.iter().sum::<f32>() / n;
    let lo = r.hits.iter().cloned().fold(99.0, f32::min);
    let hi = r.hits.iter().cloned().fold(0.0, f32::max);
    let gap = r.gaps.iter().sum::<f64>() / r.gaps.len().max(1) as f64;
    format!("{tag} 난이도 {d}: 화살 {} 발, 맞음 {} (피해 {:?}), 최소 {lo} 평균 {mean:.2} 최대 {hi}, 첫 사격 {:.1}s, 간격 평균 {gap:.2}s", r.shots, r.hits.len(), r.hits, r.first)
}

fn rust_opts(dir: &std::path::Path, d: u8) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "화살".into(), seed: 7, game_mode: 0, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: d });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}

fn rust_run(d: u8, want: usize, secs: f64) -> Run {
    let dir = tmp(&format!("arrows-{d}"));
    let h = start(rust_opts(&dir, d)).unwrap();
    let r = skeleton_run(h.port, &mut |c| h.command(c), d, want, secs);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
    r
}

#[test]
fn skeleton_shoots_player_normal() {
    let r = rust_run(2, 4, 25.0);
    eprintln!("[수치] {}", summary("러스트", 2, &r));
    assert!(r.shots >= 2, "화살 S0E {r:?}");
    assert!(r.hits.len() >= 2, "맞음 {r:?}");
    assert!(r.hits.iter().all(|&h| (1.0..=4.0).contains(&h)), "8칸 피해 범위 {r:?}");
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// 정품 server.jar 를 평지·오프라인으로 띄우고 콘솔 명령 손잡이를 준다
fn vanilla_run(jar: &std::path::Path, d: u8, want: usize, secs: f64) -> Run {
    let dir = tmp(&format!("vanilla-arrows-{d}"));
    std::fs::create_dir_all(&dir).unwrap();
    let port = free_port();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    std::fs::write(
        dir.join("server.properties"),
        format!("online-mode=false\nserver-ip=127.0.0.1\nserver-port={port}\nlevel-type=FLAT\ngenerate-structures=false\ndifficulty={d}\nspawn-monsters=false\nspawn-animals=false\nspawn-npcs=false\nspawn-protection=0\nview-distance=4\nsnooper-enabled=false\nnetwork-compression-threshold=256\nuse-native-transport=false\n"),
    )
    .unwrap();
    struct Kill(std::process::Child);
    impl Drop for Kill {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let child = Command::new("java").args(["-Xmx1G", "-jar"]).arg(jar).arg("nogui").current_dir(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("java");
    let mut child = Kill(child);
    let mut out = BufReader::new(child.0.stdout.take().unwrap());
    let mut line = String::new();
    let t0 = Instant::now();
    loop {
        line.clear();
        if out.read_line(&mut line).unwrap() == 0 || t0.elapsed().as_secs() > 120 {
            panic!("정품 서버가 안 뜸");
        }
        if line.contains("Done (") {
            break;
        }
    }
    // 나머지 출력은 버린다 (파이프가 막히지 않게)
    std::thread::spawn(move || {
        let mut l = String::new();
        while out.read_line(&mut l).map(|n| n > 0).unwrap_or(false) {
            l.clear();
        }
    });
    let mut stdin = child.0.stdin.take().unwrap();
    let r = skeleton_run(port, &mut |c| {
        let _ = writeln!(stdin, "{c}");
        let _ = stdin.flush();
        std::thread::sleep(Duration::from_millis(100));
    }, d, want, secs);
    let _ = writeln!(stdin, "stop");
    let _ = stdin.flush();
    let _ = child.0.wait();
    let _ = std::fs::remove_dir_all(&dir);
    r
}

#[test]
#[ignore]
fn skeleton_vs_vanilla_table() {
    let jar = std::env::var_os("ISRV_VANILLA_JAR").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from("vanilla/server.jar"));
    assert!(jar.exists(), "정품 jar 없음 {jar:?}");
    let mut lines = Vec::new();
    for d in 1..=3u8 {
        let v = vanilla_run(&jar, d, 8, 40.0);
        let r = rust_run(d, 8, 40.0);
        lines.push(summary("정품", d, &v));
        lines.push(summary("러스트", d, &r));
    }
    for l in &lines {
        eprintln!("[수치] {l}");
    }
}
