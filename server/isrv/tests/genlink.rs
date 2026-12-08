//! 생성기 연결 시험: 정품 시드 동일 생성기(isrv-worldgen)가 붙은 러스트 서버로 새 세계 → 접속 → 청크가
//! 생성기 단독(VanillaWorld, 정품 적재 순서 흉내 — 정품과 99.9999% 같음)과 블록까지 같은지.
mod common;
use common::{tmp, Bot};
use isrv_worldgen::vanilla::VanillaWorld;
use isrv_worldgen::{Generator, WorldAccess, WorldType};
use mc189_isrv::{start, NewWorld, Options};
use std::time::Instant;

fn default_world(dir: &std::path::Path, seed: i64) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "생성".into(), seed, game_mode: 1, hardcore: false, cheats: true, generator: "default".into(), generator_options: String::new(), map_features: false, difficulty: 0 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}

#[test]
fn new_default_world_matches_generator_and_far_chunks_are_real_terrain() {
    let dir = tmp("genlink");
    let progress = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let mut o = default_world(&dir, 12345);
    o.progress = Some(progress.clone());
    let t0 = Instant::now();
    let h = start(o).unwrap();
    let started = t0.elapsed();
    assert_eq!(progress.load(std::sync::atomic::Ordering::Relaxed), 1000);
    let mut bot = Bot::join(h.port, "host");
    let t1 = Instant::now();
    assert!(bot.until(20.0, |b| b.chunks.len() >= 81), "청크 {}개", bot.chunks.len());
    let joined = t1.elapsed();
    eprintln!("[수치] 새 default 세계 시작(스폰 찾기+625청크) {started:?}, 접속~81청크 {joined:?}");

    // 생성기 단독으로 같은 시드 정품 순서
    let mut v = VanillaWorld::new(Generator::new(12345, WorldType::Default));
    let (sx, sy, sz) = v.find_spawn();
    assert_eq!((sx, sy, sz), (-243, 64, 130), "정품 스폰 (docs 표)");
    v.load_spawn_area(sx, sz);
    let mut diff = 0;
    let mut total = 0;
    let mut ticked = 0;
    for (&(cx, cz), blocks) in &bot.chunks {
        if !v.populated.contains(&(cx, cz)) || !v.populated.contains(&(cx - 1, cz - 1)) {
            continue;
        }
        for i in 0..65536 {
            let (x, y, z) = (cx * 16 + (i & 15) as i32, (i >> 8) as i32, cz * 16 + ((i >> 4) & 15) as i32);
            total += 1;
            // 접속 전 몇 틱 동안 무작위 틱이 돈다 (le.h) — 나뭇잎이 둘레 통나무를 찾으면 check_decay(8) 를 끈다(ahs.b).
            // 정품도 같으므로 잎의 8 비트만 빼고 비교한다
            let (g, s) = (v.world.get_block(x, y, z), blocks[i]);
            let leaf = matches!(g >> 4, 18 | 161) && g >> 4 == s >> 4;
            // 잔디 번짐/죽음(ahe.b): 흙(3:0) ↔ 잔디(2) 도 무작위 틱 결과
            let grass = matches!((g, s), (0x30, 0x20) | (0x20, 0x30));
            if grass || (leaf && g != s) {
                ticked += 1;
            }
            if !grass && if leaf { g & !8 != s & !8 } else { g != s } {
                if diff < 12 {
                    eprintln!("[다름] ({x},{y},{z}) 생성기 {}:{} 서버 {}:{}", v.world.get_block(x, y, z) >> 4, v.world.get_block(x, y, z) & 15, blocks[i] >> 4, blocks[i] & 15);
                }
                diff += 1;
            }
        }
    }
    assert!(total > 60 * 65536, "비교한 칸 {total}");
    eprintln!("[수치] 무작위 틱으로 바뀐 칸 (잎 check_decay·잔디 번짐) {ticked}");
    assert!(ticked < 2000, "무작위 틱 변화가 너무 많다 {ticked}");
    assert_eq!(diff, 0, "러스트 서버가 보낸 청크 vs 생성기 단독: {diff}/{total} 다름");

    // 멀리 (아직 없는 청크) → 진짜 지형 (기반암 무늬 = 생성기 지형과 같음)
    bot.chat("/tp 4000 120 4000");
    assert!(bot.until(20.0, |b| b.chunks.contains_key(&(250, 250))), "먼 청크 안 옴");
    let mut terr = Generator::new(12345, WorldType::Default);
    let t = terr.gen_chunk(250, 250);
    let got = &bot.chunks[&(250, 250)];
    // 장식(광석)은 기반암을 안 바꾼다 → y0..4 의 기반암 자리가 지형과 같아야 한다 (임시 평지면 y1..4 에 기반암 없음)
    let mut bedrock = 0;
    for i in 0..(5 << 8) {
        assert_eq!(got[i] == 7 << 4, t.blocks[i] == 7 << 4, "먼 청크 기반암 무늬 {i}");
        bedrock += (i >= 256 && got[i] == 7 << 4) as u32;
    }
    assert!(bedrock > 100, "y1..4 기반암 {bedrock}");
    drop(bot);
    h.stop();
    let l = mc189_isrv::level::Level::load(&dir).unwrap();
    assert_eq!(l.spawn(), (-243, 64, 130));
    let _ = std::fs::remove_dir_all(&dir);
}
