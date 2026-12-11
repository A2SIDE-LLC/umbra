//! 정품 `MinecraftServer.k()` initialWorldChunkLoad (MinecraftServer.java:227-254) — c1101 spawn.
//!
//! 정품은 `loadAllWorlds` 끝에서 **매번**(새 세계든 이미 있는 세계든, 생성기 종류와 상관없이) 겉세계
//! (`worldServers[0]`)의 스폰 둘레를 미리 불러온다:
//! ```text
//! b("menu.generatingTerrain"); k.info("Preparing start region for level 0");
//! cj spawn = d[0].M(); long k1 = az();
//! for (l1 = -192; l1 <= 192 && v(); l1 += 16)
//!   for (i2 = -192; i2 <= 192 && v(); i2 += 16) {
//!     long j2 = az(); if (j2 - k1 > 1000L) { a_("Preparing spawn area", i1 * 100 / 625); k1 = j2; }
//!     i1++;
//!     d[0].b.c(spawn.n() + l1 >> 4, spawn.p() + i2 >> 4);   // ChunkProviderServer.loadChunk
//!   }
//! s();
//! ```
//! `a_` 는 `k.info(s + ": " + i + "%")`. x 가 바깥 고리, z 가 안쪽 고리 — 장식(populate) 순서가
//! 이 순서에 달려 있어 같아야 정품 세계와 같은 블록이 나온다 (docs/lanes/rsingle-gen.md).
//!
//! 병렬 생성(작업 스레드)일 때: 지형만 작업 스레드가 만들고 설치(빛·장식)는 요청한 순서대로 한다
//! (World::pump_generation). 지역 파일에 이미 있는 청크는 생성 대신 바로 읽는데, 앞서 맡긴 생성이
//! 남아 있으면 그것들을 먼저 다 설치한 뒤 읽는다 — 읽은 청크의 장식 검사가 정품 순서보다 앞서지 않게.
//!
//! 정품과 다른 점: `v()`(isServerRunning) 검사 없음 — 적재 중에는 서버를 멈출 길이 없다(Handle 이
//! 아직 없다). 병렬일 때 「Preparing spawn area」 백분율은 설치를 마친 수(정품은 loadChunk 를 부른 수)로 센다 —
//! 둘 다 「이번 것 전까지」 수라 100% 는 안 나온다.

use crate::world::World;
use std::time::{Duration, Instant};

/// 정품 상수: 반경 192 블록, 16 블록 간격 → 25×25 = 625
pub const RADIUS: i32 = 192;
pub const TOTAL: u32 = 625;

/// 정품 순서의 청크 좌표 625개 (x 바깥, z 안쪽)
pub fn keys(sx: i32, sz: i32) -> Vec<(i32, i32)> {
    let mut v = Vec::with_capacity(TOTAL as usize);
    let mut l1 = -RADIUS;
    while l1 <= RADIUS {
        let mut i2 = -RADIUS;
        while i2 <= RADIUS {
            v.push(((sx + l1) >> 4, (sz + i2) >> 4));
            i2 += 16;
        }
        l1 += 16;
    }
    v
}

/// ---- ui1165 ---- 지금 적재 중인 스폰 둘레 (스폰 x, 스폰 z, 끝낸 수) — 클라 1.16 LevelLoadingScreen(dog) 의 청크 지도가 읽는다.
/// 끝낸 n 개 = keys(sx, sz)[..n] (병렬이어도 설치는 요청 순서). 적재 전이면 None
pub static PREP: std::sync::Mutex<Option<(i32, i32, u32)>> = std::sync::Mutex::new(None);

fn prep_set(v: Option<(i32, i32, u32)>) {
    *PREP.lock().unwrap_or_else(|e| e.into_inner()) = v;
}

/// 스폰 둘레를 불러온다. `progress(n)` 은 끝낸 수(0..=625).
pub fn initial_world_chunk_load(world: &mut World, sx: i32, sz: i32, mut progress0: impl FnMut(u32)) {
    prep_set(Some((sx, sz, 0)));
    let mut progress = |n: u32| {
        prep_set(Some((sx, sz, n)));
        progress0(n)
    };
    eprintln!("[isrv] Preparing start region for level 0");
    let keys = keys(sx, sz);
    let mut last_log = Instant::now();
    let mut log = |done: u32| {
        // 정품: 1초(1000ms) 넘게 지났을 때만
        if last_log.elapsed() > Duration::from_millis(1000) {
            eprintln!("[isrv] Preparing spawn area: {}%", done * 100 / TOTAL);
            last_log = Instant::now();
        }
    };
    let mut n = 0u32;
    if world.workers() > 0 {
        world.begin_gen_budget(f64::MAX);
        // 백분율은 정품처럼 「부르기 전 수」로 찍는다 (그래서 100% 는 안 나온다)
        let drain = |world: &mut World, n: &mut u32, until_zero: bool, progress: &mut dyn FnMut(u32), log: &mut dyn FnMut(u32)| loop {
            log(*n);
            let got = world.pump_generation() as u32;
            *n += got;
            if got > 0 {
                progress(*n);
            }
            if !until_zero || world.pending_jobs() == 0 {
                break;
            }
            if got == 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        for &(cx, cz) in &keys {
            if world.is_loaded(cx, cz) {
                // 스폰 찾기 등에서 이미 불러온 청크 — 정품 loadChunk 도 그냥 돌려준다
                n += 1;
                progress(n);
                continue;
            }
            if world.stored(cx, cz) {
                // 앞서 맡긴 생성을 먼저 다 설치 (순서 유지)
                drain(world, &mut n, true, &mut progress, &mut log);
                log(n);
                world.load_chunk(cx, cz);
                n += 1;
                progress(n);
                continue;
            }
            if !world.request_chunk(cx, cz) {
                log(n);
                world.load_chunk(cx, cz);
                n += 1;
                progress(n);
            }
            // 이미 끝난 것은 그때그때 설치 (메모리에 결과가 쌓이지 않게)
            drain(world, &mut n, false, &mut progress, &mut log);
        }
        drain(world, &mut n, true, &mut progress, &mut log);
    } else {
        for &(cx, cz) in &keys {
            log(n);
            n += 1;
            world.load_chunk(cx, cz);
            progress(n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 정품 k(): 625개, 첫 칸은 (spawn-192, spawn-192), z 가 먼저 바뀐다, >> 4 는 내림
    #[test]
    fn keys_match_vanilla_order() {
        let k = keys(0, 0);
        assert_eq!(k.len(), 625);
        assert_eq!(k[0], (-12, -12));
        assert_eq!(k[1], (-12, -11));
        assert_eq!(k[25], (-11, -12));
        assert_eq!(k[624], (12, 12));
        // 스폰 -243,130: (-243-192)>>4 = -435>>4 = -28 (자바 >> 도 내림), (130-192)>>4 = -62>>4 = -4
        let k = keys(-243, 130);
        assert_eq!(k[0], (-28, -4));
        assert_eq!(k[624], ((-243 + 192) >> 4, (130 + 192) >> 4));
        assert_eq!(k[624], (-4, 20));
    }

    /// 순차와 병렬이 같은 청크를 같은 결과로 불러온다 (평지 — 빠르게), 이미 저장된 세계도 다 불러온다
    #[test]
    fn loads_all_625_sequential_parallel_and_existing() {
        let d = crate::scratch().join(format!("isrv-spawnprep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut w = World::new(&d, 0, Box::new(crate::gen::FlatGen::classic()));
        let mut last = 0;
        initial_world_chunk_load(&mut w, 8, -8, |n| last = n);
        assert_eq!(last, 625);
        for (cx, cz) in keys(8, -8) {
            assert!(w.is_loaded(cx, cz));
        }
        w.save(false).unwrap();
        w.flush_saves().unwrap();
        drop(w);
        // 이미 있는 세계 + 병렬: 저장된 청크는 읽고, 반경 밖으로 넓힌 스폰의 새 칸은 생성
        let mut w = World::new(&d, 0, Box::new(crate::gen::FlatGen::classic()));
        assert!(w.start_workers(2) > 0);
        let mut last = 0;
        initial_world_chunk_load(&mut w, 8 + 64, -8, |n| last = n);
        assert_eq!(last, 625);
        assert_eq!(w.pending_jobs(), 0);
        for (cx, cz) in keys(8 + 64, -8) {
            assert!(w.is_loaded(cx, cz), "{cx},{cz}");
        }
        drop(w);
        let _ = std::fs::remove_dir_all(&d);
    }
}
