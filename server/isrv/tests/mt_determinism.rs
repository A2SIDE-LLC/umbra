//! 결정성 시험 (docs/lanes/rs-mt.md): 같은 시드로 청크를 **순차 생성**한 것과 **병렬 생성**한 것이
//! 블록·메타·바이옴·높이표·하늘빛·블록빛까지 비트 단위로 같은가. 장식(populate)까지 끝난 최종 청크로 본다.
//!
//! 순차 = `World::load_chunk` (지형 생성 + 빛 + 장식 모두 서버 스레드)
//! 병렬 = `World::request_chunk` 로 같은 순서로 시키고 `World::pump_generation` 이 같은 순서로 설치
//!        (지형·청크 안쪽 빛은 워커, 구조물 시작점·이웃 빛·장식은 서버 스레드)
mod common;

use mc189_isrv::chunk::Chunk;
use mc189_isrv::gen::{self, ChunkGen};
use mc189_isrv::world::World;
use std::path::Path;

/// 정품 initialWorldChunkLoad 처럼 x 바깥·z 안쪽 순서
fn keys(radius: i32) -> Vec<(i32, i32)> {
    let mut v = Vec::new();
    for x in -radius..=radius {
        for z in -radius..=radius {
            v.push((x, z));
        }
    }
    v
}

fn build(dir: &Path, dim: i32, g: Box<dyn ChunkGen>, workers: usize, keys: &[(i32, i32)]) -> World {
    let mut w = World::new(dir, dim, g);
    let started = w.start_workers(workers);
    if started > 1 {
        for &(cx, cz) in keys {
            if !w.request_chunk(cx, cz) {
                w.load_chunk(cx, cz);
            }
        }
        w.begin_gen_budget(f64::MAX);
        loop {
            if w.pump_generation() == 0 && w.pending_jobs() == 0 {
                break;
            }
        }
    } else {
        for &(cx, cz) in keys {
            w.load_chunk(cx, cz);
        }
    }
    w
}

fn cmp_chunk(a: &Chunk, b: &Chunk, out: &mut Vec<String>) {
    if a.biomes != b.biomes {
        out.push("biomes".into());
    }
    if a.height != b.height {
        out.push("height".into());
    }
    if a.populated != b.populated {
        out.push(format!("populated {} vs {}", a.populated, b.populated));
    }
    for y in 0..16 {
        match (&a.sections[y], &b.sections[y]) {
            (None, None) => {}
            (Some(x), Some(y2)) => {
                if x.blocks != y2.blocks {
                    let n = x.blocks.iter().zip(y2.blocks.iter()).filter(|(p, q)| p != q).count();
                    out.push(format!("단면 {y} 블록 {n}개 다름"));
                }
                if x.block_light != y2.block_light {
                    out.push(format!("단면 {y} 블록빛"));
                }
                if x.sky_light != y2.sky_light {
                    out.push(format!("단면 {y} 하늘빛"));
                }
                if x.count != y2.count {
                    out.push(format!("단면 {y} count {} vs {}", x.count, y2.count));
                }
            }
            _ => out.push(format!("단면 {y} 있음/없음")),
        }
    }
}

fn check(tag: &str, dim: i32, workers: usize, radius: i32) {
    let keys = keys(radius);
    let seed = 12345i64;
    let d1 = common::tmp(&format!("mt-{tag}-seq"));
    let d2 = common::tmp(&format!("mt-{tag}-par"));
    let seq = build(&d1, dim, gen::for_level(seed, "default", "", true), 1, &keys);
    let par = build(&d2, dim, gen::for_level(seed, "default", "", true), workers, &keys);
    eprintln!("[{tag}] 순차 {}청크 / 병렬 {}청크 (워커 {})", seq.chunks.len(), par.chunks.len(), par.workers());
    if workers > 1 {
        assert!(par.workers() > 1, "[{tag}] 병렬 경로를 안 탔다 (워커 {})", par.workers());
    }
    // 시험이 의미 있게 돌았는지: 장식이 끝난 청크가 있고, 빛이 실제로 계산됐다 (어두운 칸이 있다)
    let pop = par.chunks.values().filter(|c| c.populated).count();
    assert!(pop > 0, "[{tag}] 장식 끝난 청크가 없다");
    let mut dark = 0usize;
    let mut lit_block = 0usize;
    for c in par.chunks.values() {
        for s in c.sections.iter().flatten() {
            dark += s.sky_light.iter().filter(|&&b| b & 15 == 0 || b >> 4 == 0).count();
            lit_block += s.block_light.iter().filter(|&&b| b != 0).count();
        }
    }
    assert!(dark > 0, "[{tag}] 하늘빛이 전부 밝다 — 빛 계산이 안 돈 것 같다");
    eprintln!("[{tag}] 장식 끝난 청크 {pop}, 어두운 하늘빛 바이트 {dark}, 블록빛 있는 바이트 {lit_block}");
    assert!(seq.chunks.len() >= keys.len(), "[{tag}] 순차 청크 {}", seq.chunks.len());
    assert_eq!(seq.chunks.len(), par.chunks.len(), "[{tag}] 청크 수 다름");
    let mut ks: Vec<_> = seq.chunks.keys().copied().collect();
    ks.sort();
    let mut bad = Vec::new();
    for k in ks {
        let (Some(a), Some(b)) = (seq.chunks.get(&k), par.chunks.get(&k)) else {
            bad.push(format!("{k:?} 한쪽에 없음"));
            continue;
        };
        let mut d = Vec::new();
        cmp_chunk(a, b, &mut d);
        if !d.is_empty() {
            bad.push(format!("{k:?}: {d:?}"));
        }
    }
    assert!(bad.is_empty(), "[{tag}] 순차 vs 병렬 다름 {}개: {:?}", bad.len(), &bad[..bad.len().min(5)]);
    let _ = std::fs::remove_dir_all(&d1);
    let _ = std::fs::remove_dir_all(&d2);
}

/// 겉세계: 지형·빛·장식까지 병렬과 순차가 같다
#[test]
fn overworld_parallel_matches_sequential() {
    check("overworld", 0, 6, 12);
}

/// 엔드: 지형은 병렬(aob.provide 는 시드+좌표만), 장식은 서버 스레드 — 결과가 같다
#[test]
fn end_parallel_matches_sequential() {
    check("end", 1, 4, 6);
}

/// 네더: 지형과 장식이 Random 하나(anw.j)를 나눠 써서 지형만 따로 만들 수 없다 → 워커 0(순차).
/// 이 시험은 "병렬 코드가 네더를 건드리지 않는다"는 것과 순차 결과가 두 번 돌려도 같다는 것을 본다.
#[test]
fn nether_is_sequential_and_stable() {
    let keys = keys(5);
    let d1 = common::tmp("mt-nether-a");
    let d2 = common::tmp("mt-nether-b");
    let a = build(&d1, -1, gen::for_level(12345, "default", "", true), 1, &keys);
    let b = build(&d2, -1, gen::for_level(12345, "default", "", true), 1, &keys);
    assert_eq!(a.workers(), 0, "네더는 병렬 생성기를 주면 안 된다");
    assert_eq!(a.chunks.len(), b.chunks.len());
    let mut ks: Vec<_> = a.chunks.keys().copied().collect();
    ks.sort();
    for k in ks {
        let mut d = Vec::new();
        cmp_chunk(&a.chunks[&k], &b.chunks[&k], &mut d);
        assert!(d.is_empty(), "네더 {k:?}: {d:?}");
    }
    let _ = std::fs::remove_dir_all(&d1);
    let _ = std::fs::remove_dir_all(&d2);
}

/// 평지 생성기도 병렬 경로가 같은 결과 (populate 없음 → 바로 보낼 수 있는 경로)
#[test]
fn flat_parallel_matches_sequential() {
    check("flat", 0, 4, 4);
}

/// 병렬 저장(작업 스레드가 NBT+zlib)이 순차 저장과 같은 지역 파일 내용을 만든다.
/// 파일 시각표는 다르므로 청크 내용으로 비교한다.
#[test]
fn parallel_save_matches_sequential() {
    let mut keys = Vec::new();
    for x in -2..=2 {
        for z in -2..=2 {
            keys.push((x, z));
        }
    }
    let d1 = common::tmp("mt-save-par");
    let d2 = common::tmp("mt-save-seq");
    let mut a = World::new(&d1, 0, gen::for_level(999, "default", "", true));
    assert!(a.start_workers(4) > 1, "작업 스레드가 안 떴다");
    let mut b = World::new(&d2, 0, gen::for_level(999, "default", "", true));
    for &(cx, cz) in &keys {
        a.load_chunk(cx, cz);
        b.load_chunk(cx, cz);
    }
    for w in [&mut a, &mut b] {
        w.set(0, 70, 0, 1 << 4);
        w.set(3, 65, -5, (50 << 4) | 5);
    }
    assert_eq!(a.save(false).unwrap(), keys.len());
    assert_eq!(b.save(false).unwrap(), keys.len());
    // 저장은 이제 정품처럼 대기열에 넣기만 한다 (압축은 워커, 쓰기는 틱마다) — 다 쓸 때까지 기다린다
    a.flush_saves().unwrap();
    b.flush_saves().unwrap();
    // 둘 다 디스크에서 다시 읽어 내용 비교
    drop(a);
    drop(b);
    let mut ra = World::new(&d1, 0, gen::for_level(999, "default", "", true));
    let mut rb = World::new(&d2, 0, gen::for_level(999, "default", "", true));
    for &(cx, cz) in &keys {
        ra.load_chunk(cx, cz);
        rb.load_chunk(cx, cz);
    }
    assert_eq!(ra.chunks.len(), keys.len());
    let mut bad = Vec::new();
    for &k in &keys {
        let mut d = Vec::new();
        cmp_chunk(&ra.chunks[&k], &rb.chunks[&k], &mut d);
        if !d.is_empty() {
            bad.push(format!("{k:?}: {d:?}"));
        }
    }
    assert!(bad.is_empty(), "병렬 저장 vs 순차 저장: {bad:?}");
    assert_eq!(ra.get(0, 70, 0), 1 << 4);
    assert_eq!(ra.get(3, 65, -5), (50 << 4) | 5);
    let _ = std::fs::remove_dir_all(&d1);
    let _ = std::fs::remove_dir_all(&d2);
}
