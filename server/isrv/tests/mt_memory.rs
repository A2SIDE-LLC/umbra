//! 메모리 시험 (docs/lanes/rs-mt.md): 아무도 안 보는 청크는 정품처럼 내리는가.
//!
//! 1) World 수준: 400청크를 적재하고 스폰 둘레만 남기고 내리면 정확히 그만큼만 남는다.
//! 2) 서버 수준: 3명이 2000칸 떨어진 곳으로 순간이동 → 청크가 쌓인다. 모두 나가면 200틱마다 도는
//!    내리기가 돌아 적재 수가 스폰 둘레로 돌아온다. RSS 는 함께 찍어 보고한다 (할당기 몫이라 단정하지 않는다).
mod common;

use mc189_isrv::gen;
use mc189_isrv::world::World;
use mc189_isrv::{start, NewWorld, Options};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// 이 프로세스의 상주 메모리 (MiB)
fn rss_mib() -> f64 {
    let Ok(s) = std::fs::read_to_string("/proc/self/statm") else { return 0.0 };
    let pages: f64 = s.split_whitespace().nth(1).and_then(|v| v.parse().ok()).unwrap_or(0.0);
    pages * 4096.0 / (1024.0 * 1024.0)
}

#[test]
fn world_unload_drops_unwatched_chunks() {
    let dir = common::tmp("mt-unload");
    let mut w = World::new(&dir, 0, gen::for_level(777, "default", "", true));
    for x in -10..10 {
        for z in -10..10 {
            w.load_chunk(x, z);
        }
    }
    let before = w.chunks.len();
    assert_eq!(before, 400, "적재 {before}");
    let mut keep = HashSet::new();
    for x in -2..=2 {
        for z in -2..=2 {
            keep.insert((x, z));
        }
    }
    w.unload_except(&keep).unwrap();
    assert_eq!(w.chunks.len(), 25, "내린 뒤 {}", w.chunks.len());
    for (x, z) in keep {
        assert!(w.chunks.contains_key(&(x, z)), "지켜야 할 청크 {x},{z} 가 없다");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn server_unloads_after_everyone_leaves() {
    let dir = common::tmp("mt-mem");
    let mut o = Options::new(&dir);
    o.create = Some(NewWorld { name: "mem".into(), seed: 4242, game_mode: 1, hardcore: false, cheats: true, generator: "default".into(), generator_options: String::new(), map_features: false, difficulty: 0 });
    o.view_distance = 4;
    o.max_players = 8;
    o.host = Some("p0".into());
    o.cheats = Some(true);
    let h = start(o).unwrap();
    let mut bots: Vec<common::Bot> = (0..3).map(|k| common::Bot::join(h.port, &format!("p{k}"))).collect();
    let per = 81; // (2*4+1)^2
    for b in &mut bots {
        b.until(60.0, |b| b.chunks.len() >= per);
    }
    for k in 0..3 {
        h.command(&format!("tp p{k} {} 120 0", (k + 1) * 2000));
    }
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(120) {
        let mut all = true;
        for (k, b) in bots.iter_mut().enumerate() {
            let tcx = ((k as i32 + 1) * 2000) >> 4;
            let need: Vec<_> = (-4..=4).flat_map(|x| (-4..=4).map(move |z| (tcx + x, z))).collect();
            if need.iter().all(|c| b.chunks.contains_key(c)) {
                continue;
            }
            b.until(0.2, |b| need.iter().all(|c| b.chunks.contains_key(c)));
            all &= need.iter().all(|c| b.chunks.contains_key(c));
        }
        if all {
            break;
        }
    }
    let loaded = h.chunks();
    let rss_loaded = rss_mib();
    eprintln!("[메모리] 순간이동 뒤 적재 {}청크, RSS {rss_loaded:.0}MiB", loaded);
    assert!(loaded > 250, "순간이동 뒤 적재가 너무 적다: {loaded}");
    drop(bots);
    // 모두 나감 → 200틱(10초)마다 도는 내리기. 넉넉히 30초 기다린다
    let t0 = Instant::now();
    // 스폰 청크(정품 adm.c isSpawnChunk: 청크 중심 − 스폰 이 ±128 안)는 사람이 없어도 붙잡아 둔다 (cmp1030 S6).
    // 그 상자는 많아야 17×17 = 289 청크 (실측 272 = 17×16; 예전 ±2청크 기준은 40). 나머지(순간이동한 곳)는 내려가야 한다
    let spawn_held = 289;
    while t0.elapsed() < Duration::from_secs(30) && h.chunks() > spawn_held {
        std::thread::sleep(Duration::from_millis(200));
    }
    let after = h.chunks();
    let rss_after = rss_mib();
    eprintln!("[메모리] 모두 나간 뒤 적재 {after}청크, RSS {rss_after:.0}MiB (할당기가 OS 에 안 돌려줄 수 있다)");
    assert!(after <= spawn_held, "안 보는 청크가 안 내려갔다: {after}");
    assert!(after < loaded / 3, "적재 {} → {}", loaded, after);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
