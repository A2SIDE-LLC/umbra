//! c1101 spawn (cmp1030 S14) — 서버가 보내는 청크 본문의 바이옴 칸에 255(「아직 안 정함」)가
//! 남는 경로가 있는지. 정품 클라는 255 를 받으면 `amy.a(cj, aec)` 에서 자기 생성 레이어(시드 0)로
//! 직접 계산한다 — 서버 생성기와 다른 바이옴이 되고, 렌더 스레드와 겹치면 IntCache 경합으로
//! `Biome ID is out of bounds` 경고가 난다. 정품 서버는 생성한 청크에 늘 바이옴을 채워 보낸다
//! (ChunkProviderGenerate.provideChunk `abyte[k] = (byte)biomesForGeneration[k].biomeID`).
//!
//! 경로: 순차 생성(load_chunk) · 병렬 생성(request_chunk+pump_generation) · 저장 후 다시 불러오기,
//! 생성기: default·flat·largeBiomes·amplified·default_1_1·customized·지옥·엔드.

use crate::world::World;
use std::collections::HashSet;

fn biomes_of(w: &mut World, cx: i32, cz: i32) -> Vec<u8> {
    let (_, d) = w.chunk_body(cx, cz).expect("청크 본문");
    d[d.len() - 256..].to_vec()
}

fn no_255(w: &mut World, cx: i32, cz: i32, what: &str) {
    let b = biomes_of(w, cx, cz);
    let bad = b.iter().filter(|&&v| v == 0xFF).count();
    assert_eq!(bad, 0, "{what}: 청크 {cx},{cz} 바이옴 255 가 {bad}칸");
    // 정품 클라가 받아들이는 범위 (ady.aE 길이 256 안의 등록된 id) — 0..=167 사이
    assert!(b.iter().all(|&v| v <= 167), "{what}: 청크 {cx},{cz} 바이옴 id 범위 밖 {:?}", b.iter().max());
}

fn dir(tag: &str) -> std::path::PathBuf {
    let d = crate::scratch().join(format!("isrv-biome-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn gens() -> Vec<(&'static str, i32, Box<dyn Fn() -> Box<dyn crate::gen::ChunkGen>>)> {
    vec![
        ("default", 0, Box::new(|| crate::gen::for_level(1234, "default", "", true))),
        ("flat", 0, Box::new(|| crate::gen::for_level(1234, "flat", "", true))),
        ("largeBiomes", 0, Box::new(|| crate::gen::for_level(1234, "largeBiomes", "", false))),
        ("amplified", 0, Box::new(|| crate::gen::for_level(1234, "amplified", "", false))),
        ("default_1_1", 0, Box::new(|| crate::gen::for_level(1234, "default_1_1", "", false))),
        ("customized", 0, Box::new(|| crate::gen::for_level(1234, "customized", "", false))),
        ("nether", -1, Box::new(|| crate::dimgen::for_dim(-1, 1234, true).0)),
        ("end", 1, Box::new(|| crate::dimgen::for_dim(1, 1234, true).0)),
    ]
}

/// 순차 생성 → 저장 → 내리기 → 다시 불러오기, 모든 단계에서 255 없음
#[test]
fn generated_and_reloaded_chunks_have_biomes() {
    for (name, dim, mk) in gens() {
        let d = dir(&format!("seq-{name}"));
        let mut w = World::new(&d, dim, mk());
        for cx in -1..=1 {
            for cz in -1..=1 {
                w.load_chunk(cx, cz);
            }
        }
        for cx in -1..=1 {
            for cz in -1..=1 {
                no_255(&mut w, cx, cz, &format!("{name} 생성"));
            }
        }
        w.save(false).unwrap();
        w.flush_saves().unwrap();
        drop(w);
        let mut w2 = World::new(&d, dim, mk());
        for cx in -1..=1 {
            for cz in -1..=1 {
                w2.load_chunk(cx, cz);
                no_255(&mut w2, cx, cz, &format!("{name} 다시 불러오기"));
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// 병렬 생성(작업 스레드) 경로와, 내린 뒤(unload_except) 다시 불러온 경로
#[test]
fn parallel_generated_chunks_have_biomes() {
    for (name, dim, mk) in gens() {
        let d = dir(&format!("par-{name}"));
        let mut w = World::new(&d, dim, mk());
        if w.start_workers(2) == 0 {
            // 작업 스레드용 생성기가 없는 생성기 — 서버도 순차 경로만 쓴다 (위 시험이 본다)
            assert!(!matches!(name, "default" | "flat"), "{name}: 작업 스레드가 떠야 함");
            eprintln!("[biome_fill] {name}: 병렬 생성 없음 — 건너뜀");
            continue;
        }
        let mut keys = Vec::new();
        for cx in -5..=5 {
            for cz in -5..=5 {
                keys.push((cx, cz));
                w.request_chunk(cx, cz);
            }
        }
        w.begin_gen_budget(f64::MAX);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(120);
        while w.pending_jobs() > 0 && std::time::Instant::now() < until {
            if w.pump_generation() == 0 {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        assert_eq!(w.pending_jobs(), 0, "{name}: 생성이 안 끝남");
        for &(cx, cz) in &keys {
            no_255(&mut w, cx, cz, &format!("{name} 병렬 생성"));
        }
        // 다 내리고(저장) 다시 요청 — 지역 파일에서 읽는 길
        w.unload_except(&HashSet::new()).unwrap();
        w.flush_saves().unwrap();
        for &(cx, cz) in &keys {
            w.request_chunk(cx, cz);
        }
        while w.pending_jobs() > 0 && std::time::Instant::now() < until {
            if w.pump_generation() == 0 {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        for &(cx, cz) in &keys {
            w.load_chunk(cx, cz);
            no_255(&mut w, cx, cz, &format!("{name} 내린 뒤 다시"));
        }
        drop(w);
        let _ = std::fs::remove_dir_all(&d);
    }
}
