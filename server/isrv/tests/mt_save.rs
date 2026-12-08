//! 자동 저장 분산 시험 (docs/lanes/rs-perf2.md).
//!
//! 정품은 900틱마다 `MinecraftServer.A()` → `a(true)` → `ld.a(true,null)` 로 dirty 청크 전부를
//! 서버 스레드에서 NBT 로 직렬화해 대기열에 넣고, 디스크 쓰기는 File IO Thread(auc)가 한다.
//! isrv 는 직렬화+zlib 를 `isrv-save-*` 워커로 넘기고 지역 파일 쓰기는 틱마다 조금씩 한다.
//!
//! 1) `world_autosave_off_the_tick`: dirty 청크 1681개. 워커 없음(=바꾸기 전, 이 스레드에서
//!    직렬화·압축·쓰기)과 워커 있음의 저장 틱 시간을 잰다. 저장 뒤 디스크에서 다시 읽어
//!    청크 NBT 바이트가 두 경우 모두 같은지, 블록이 그대로인지 본다.
//! 2) `server_autosave_tick_900`: 8명이 서로 800칸 떨어져 2312청크를 적재한 서버에서
//!    900틱 자동 저장이 낀 틱의 최장 시간을 워커 없음/있음으로 잰다.
mod common;

use mc189_isrv::chunk::Chunk;
use mc189_isrv::gen;
use mc189_isrv::region::Regions;
use mc189_isrv::world::World;
use mc189_isrv::{start, NewWorld, Options};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

const R: i32 = 20; // 41×41 = 1681 청크

fn keys() -> Vec<(i32, i32)> {
    let mut v = Vec::new();
    for x in -R..=R {
        for z in -R..=R {
            v.push((x, z));
        }
    }
    v
}

/// 청크마다 표시 블록 하나를 놓아 dirty 로 만든다 (청크 안 위치는 좌표로 정해 결정적)
fn dirty(w: &mut World, keys: &[(i32, i32)]) {
    for &(cx, cz) in keys {
        let x = cx * 16 + (cx.rem_euclid(16) as i32);
        let z = cz * 16 + (cz.rem_euclid(16) as i32);
        w.set(x, 70, z, (35 << 4) | 14); // 양털 빨강
    }
}

fn build(dir: &Path, workers: usize) -> World {
    let mut w = World::new(dir, 0, gen::for_level(4242, "flat", "", true));
    let n = w.start_workers(workers);
    let keys = keys();
    if n > 1 {
        for &(cx, cz) in &keys {
            if !w.request_chunk(cx, cz) {
                w.load_chunk(cx, cz);
            }
        }
        w.begin_gen_budget(f64::MAX);
        while w.pump_generation() > 0 || w.pending_jobs() > 0 {
            if w.pump_generation() == 0 && w.pending_jobs() == 0 {
                break;
            }
        }
    } else {
        for &(cx, cz) in &keys {
            w.load_chunk(cx, cz);
        }
    }
    assert_eq!(w.chunks.len(), keys.len(), "적재 {} != {}", w.chunks.len(), keys.len());
    dirty(&mut w, &keys);
    w
}

/// 청크 안 모든 칸 (y 0..256) — 디스크와 메모리를 비교하는 기준
fn blocks(c: &Chunk) -> Vec<u16> {
    let mut v = Vec::with_capacity(65536);
    for y in 0..256 {
        for z in 0..16 {
            for x in 0..16 {
                v.push(c.get(x, y, z));
            }
        }
    }
    v
}

/// 디스크의 청크를 (좌표 → 블록 전체) 로 읽는다
fn read_back(dir: &Path, keys: &[(i32, i32)]) -> BTreeMap<(i32, i32), Vec<u16>> {
    let mut r = Regions::new(dir);
    let mut out = BTreeMap::new();
    for &k in keys {
        let n = r.read(k.0, k.1).unwrap_or_else(|e| panic!("{k:?} 읽기: {e}")).unwrap_or_else(|| panic!("{k:?} 가 디스크에 없다"));
        let c = Chunk::from_nbt(&n, true).unwrap();
        out.insert(k, blocks(&c));
    }
    out
}

/// 저장 한 번: (저장을 부른 스레드가 붙잡힌 시간 ms, 틱마다 쓰는 동안의 최장 ms, 전체 ms)
fn save_timed(w: &mut World) -> (f64, f64, f64) {
    let t = Instant::now();
    let n = w.save(true).unwrap();
    assert_eq!(n, keys().len(), "저장한 청크 {n}");
    let enqueue = t.elapsed().as_secs_f64() * 1000.0;
    let mut max_poll: f64 = 0.0;
    let mut polls = 0;
    let start = Instant::now();
    while w.saves_pending() > 0 {
        let t = Instant::now();
        w.poll_saves().unwrap();
        max_poll = max_poll.max(t.elapsed().as_secs_f64() * 1000.0);
        polls += 1;
        // 20 TPS 처럼 한 틱에 한 번
        std::thread::sleep(Duration::from_millis(1));
        assert!(start.elapsed() < Duration::from_secs(120), "저장이 안 끝난다 (남은 {})", w.saves_pending());
    }
    w.flush_saves().unwrap();
    eprintln!("[수치] 저장: 부른 스레드 {enqueue:.1}ms, 틱 최장 {max_poll:.2}ms ({polls}회), 전체 {:.1}ms", start.elapsed().as_secs_f64() * 1000.0);
    (enqueue, max_poll, start.elapsed().as_secs_f64() * 1000.0)
}

#[test]
fn world_autosave_off_the_tick() {
    let keys = keys();
    let d1 = common::tmp("perf2-save-inline");
    let d2 = common::tmp("perf2-save-worker");

    // (a) 바꾸기 전: 워커 없음 — 저장을 부른(서버) 스레드가 직렬화·압축·쓰기를 다 한다
    let mut a = build(&d1, 1);
    assert_eq!(a.workers(), 0, "워커가 없어야 한다");
    let mem_a: BTreeMap<(i32, i32), Vec<u16>> = keys.iter().map(|&k| (k, blocks(&a.chunks[&k]))).collect();
    let (inline_ms, _, _) = save_timed(&mut a);

    // (b) 바꾼 뒤: 저장 워커 (스냅샷 → 워커가 NBT+zlib, 지역 파일 쓰기는 틱마다)
    let mut b = build(&d2, 8);
    assert!(b.workers() > 1, "작업 스레드가 안 떴다");
    let mem_b: BTreeMap<(i32, i32), Vec<u16>> = keys.iter().map(|&k| (k, blocks(&b.chunks[&k]))).collect();
    let (worker_ms, tick_ms, _) = save_timed(&mut b);

    // 저장한 내용이 메모리와 같은가 (디스크에서 다시 읽어 바이트 비교)
    let disk_a = read_back(&d1, &keys);
    let disk_b = read_back(&d2, &keys);
    assert_eq!(disk_a, mem_a, "워커 없음: 디스크 != 메모리");
    assert_eq!(disk_b, mem_b, "워커 있음: 디스크 != 메모리");
    assert_eq!(disk_a, disk_b, "두 저장의 디스크 내용이 다르다");
    // 청크 NBT 바이트도 같은가 (압축 전 직렬화 결과)
    let mut ra = Regions::new(&d1);
    let mut rb = Regions::new(&d2);
    for &k in &keys {
        let na = mc189_isrv::nbt::write(&ra.read(k.0, k.1).unwrap().unwrap());
        let nb = mc189_isrv::nbt::write(&rb.read(k.0, k.1).unwrap().unwrap());
        assert_eq!(na, nb, "{k:?} NBT 바이트가 다르다");
    }

    // 표시 블록이 남아 있는가
    assert_eq!(disk_b[&(0, 0)][(70 << 8) | ((0 & 15) << 4) | 0], (35 << 4) | 14, "양털이 디스크에 없다");

    eprintln!("[수치] 저장을 부른 스레드가 붙잡힌 시간: 워커 없음 {inline_ms:.1}ms → 워커 있음 {worker_ms:.1}ms ({:.0}배 줄었다)", inline_ms / worker_ms.max(0.001));
    eprintln!("[수치] 워커 있음일 때 틱마다 지역 파일 쓰는 최장 {tick_ms:.2}ms");
    assert!(worker_ms < inline_ms / 4.0, "워커 저장이 충분히 싸지 않다: {worker_ms:.1}ms vs {inline_ms:.1}ms");
    let _ = std::fs::remove_dir_all(&d1);
    let _ = std::fs::remove_dir_all(&d2);
}

/// 900틱 자동 저장이 낀 틱의 최장 시간 (ms). 지금 틱에서 **다음** 900 의 배수를 기다려
/// 그 5틱 전에 계측을 0 으로, 6틱 뒤에 읽는다 (절대 틱 번호로 맞춘다).
/// 기다리는 동안 봇의 킵얼라이브에 답한다 (안 하면 600틱에 서버가 내보낸다).
fn autosave_tick_max(h: &mc189_isrv::Handle, bots: &mut [common::Bot]) -> f64 {
    let next = (h.ticks() / 900 + 1) * 900;
    let until = Instant::now() + Duration::from_secs(120);
    while h.ticks() + 5 < next && Instant::now() < until {
        for b in bots.iter_mut() {
            b.until(0.01, |_| false);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    h.reset_tick_stats();
    while h.ticks() < next + 6 && Instant::now() < until {
        for b in bots.iter_mut() {
            b.until(0.01, |_| false);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let (max, avg, n) = h.tick_stats();
    eprintln!("[수치] 자동 저장 창 (틱 {next} 포함): 틱 {n}개, 최장 {max:.1}ms, 평균 {avg:.2}ms");
    max
}

fn server(workers: usize, dir: &Path) -> mc189_isrv::Handle {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "save".into(), seed: 99, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 0 });
    o.view_distance = 8;
    o.max_players = 9;
    o.host = Some("p0".into());
    o.cheats = Some(true);
    o.work_threads = workers;
    o.gen_budget_ms = 45.0;
    let h = start(o).unwrap();
    h
}

#[test]
fn server_autosave_tick_900() {
    let d1 = common::tmp("perf2-srv-inline");
    let d2 = common::tmp("perf2-srv-worker");
    let view = 8;
    let mut out = Vec::new();
    for (workers, dir, tag) in [(1usize, &d1, "워커 없음"), (24, &d2, "워커 있음")] {
        let h = server(workers, dir);
        h.command("gamerule doMobSpawning false");
        let mut bots: Vec<common::Bot> = (0..8).map(|k| common::Bot::join(h.port, &format!("p{k}"))).collect();
        // 8명을 서로 800칸 떨어진 곳으로 옮기고, 각자 둘레 청크가 다 올 때까지 (한꺼번에 기다린다)
        for k in 0..8 {
            h.command(&format!("tp p{k} {} 70 0", (k as i32 + 1) * 800));
        }
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let mut all = true;
            for (k, b) in bots.iter_mut().enumerate() {
                let tcx = ((k as i32 + 1) * 800) >> 4;
                let need: Vec<(i32, i32)> = (tcx - view..=tcx + view).flat_map(|x| (-view..=view).map(move |z| (x, z))).collect();
                all &= need.iter().all(|c| b.chunks.contains_key(c));
                if !all {
                    b.until(0.1, |b| need.iter().all(|c| b.chunks.contains_key(c)));
                }
            }
            if all || Instant::now() > deadline {
                assert!(all, "청크가 다 안 왔다");
                break;
            }
        }
        let loaded = h.chunks();
        // 방금 자동 저장이 지나간 직후로 맞춘다 — 그러면 아래에서 바꾼 칸이 반드시 다음 자동 저장에 잡힌다.
        // 기다리는 동안 봇의 킵얼라이브에 답해야 한다 (30초 넘게 안 답하면 서버가 내보낸다)
        let until = Instant::now() + Duration::from_secs(60);
        while h.ticks() % 900 != 2 && Instant::now() < until {
            for b in &mut bots {
                b.until(0.01, |_| false);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        // 청크마다 한 칸씩 바꿔 dirty 로 만든다 (y=70 은 평지에서 공기 → 돌)
        let mut n = 0;
        for k in 0..8 {
            let tcx = ((k as i32 + 1) * 800) >> 4;
            for x in tcx - view..=tcx + view {
                for z in -view..=view {
                    h.command(&format!("setblock {} 70 {} stone", x * 16, z * 16));
                    n += 1;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(500));
        bots[0].pump(1.0);
        // 저장 틱을 재기 전에 이미 스폰된 몹을 치운다 (몹 틱이 최장 틱을 흐리지 않게)
        h.command("kill @e[type=!Player]");
        bots[0].pump(0.5);
        let next = (h.ticks() / 900 + 1) * 900;
        let max = autosave_tick_max(&h, &mut bots);
        // 정말 저장됐는가: 바꾼 칸 하나를 디스크에서 다시 읽는다
        let tcx = 800 >> 4;
        let mut r = Regions::new(dir);
        let saved = r.read(tcx - view, -view).unwrap().unwrap();
        let c = Chunk::from_nbt(&saved, true).unwrap();
        assert_eq!(c.get(0, 70, 0), 1 << 4, "자동 저장이 바꾼 칸을 디스크에 안 썼다");
        eprintln!("[수치] {tag}: 적재 {loaded}청크, 바꾼 칸 {n}개, 틱 {next} 저장이 낀 최장 {max:.1}ms");
        out.push((tag, loaded, max));
        drop(bots);
        h.stop();
    }
    let (_, _, a) = out[0];
    let (_, _, b) = out[1];
    eprintln!("[수치] 900틱 자동 저장 틱: 워커 없음 {a:.1}ms → 워커 있음 {b:.1}ms");
    assert!(out[0].1 > 1500, "청크가 수천 개가 아니다: {}", out[0].1);
    assert!(b < a / 2.0, "자동 저장 틱이 충분히 줄지 않았다: {a:.1}ms → {b:.1}ms");
    let _ = std::fs::remove_dir_all(&d1);
    let _ = std::fs::remove_dir_all(&d2);
}
