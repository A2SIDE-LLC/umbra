//! 로컬 확인용 (기본 무시): 정품이 만든 저장을 복사해 러스트 서버로 열고, 붙어서 청크를 받고, 저장한 뒤
//! 모든 청크 블록이 원본과 같은지 본다. 저장 원본은 손대지 않는다 (.scratch 로 복사).
//!   ISRV_VANILLA_SAVE="$HOME/.minecraft/saves/New World" cargo test --release --test vanilla_save -- --ignored --nocapture
mod common;
use common::{tmp, Bot};
use mc189_isrv::chunk::Chunk;
use mc189_isrv::region::Regions;
use std::path::Path;

fn copy_dir(a: &Path, b: &Path) {
    std::fs::create_dir_all(b).unwrap();
    for e in std::fs::read_dir(a).unwrap().flatten() {
        let p = e.path();
        let t = b.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &t);
        } else if e.file_name() != "session.lock" {
            std::fs::copy(&p, &t).unwrap();
        }
    }
}

fn all_chunks(dir: &Path) -> Vec<((i32, i32), Vec<u16>)> {
    let mut out = Vec::new();
    let mut regs = Regions::new(dir);
    for e in std::fs::read_dir(dir.join("region")).unwrap().flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        let parts: Vec<&str> = n.split('.').collect();
        if parts.len() != 4 || parts[3] != "mca" {
            continue;
        }
        let (rx, rz): (i32, i32) = (parts[1].parse().unwrap(), parts[2].parse().unwrap());
        for lz in 0..32 {
            for lx in 0..32 {
                let (cx, cz) = (rx * 32 + lx, rz * 32 + lz);
                if let Ok(Some(n)) = regs.read(cx, cz) {
                    let c = Chunk::from_nbt(&n, true).unwrap();
                    let mut v = Vec::with_capacity(65536);
                    for y in 0..256 {
                        for z in 0..16 {
                            for x in 0..16 {
                                v.push(c.get(x, y, z));
                            }
                        }
                    }
                    out.push(((cx, cz), v));
                }
            }
        }
    }
    out.sort_by_key(|k| k.0);
    out
}

#[test]
#[ignore]
fn open_vanilla_save_roundtrip() {
    let Some(src) = std::env::var_os("ISRV_VANILLA_SAVE") else {
        eprintln!("ISRV_VANILLA_SAVE 없음 — 건너뜀");
        return;
    };
    let src = std::path::PathBuf::from(src);
    let dir = tmp("vanilla");
    copy_dir(&src, &dir);
    let before = all_chunks(&dir);
    let lvl = mc189_isrv::level::Level::load(&dir).unwrap();
    let host = std::env::var("ISRV_HOST").unwrap_or_else(|_| "Player".into());
    eprintln!("[원본] 청크 {}개, 시드 {}, 스폰 {:?}, 시간 {}, Player 태그 {}", before.len(), lvl.seed(), lvl.spawn(), lvl.time(), lvl.host_player().is_some());
    let mut o = mc189_isrv::Options::new(&dir);
    o.view_distance = 4;
    o.host = Some(host.clone());
    let h = mc189_isrv::start(o).unwrap();
    let mut bot = Bot::join(h.port, &host);
    assert!(bot.until(15.0, |b| b.chunks.len() >= 81 && b.pos != (0.0, 0.0, 0.0)), "청크 {}", bot.chunks.len());
    let (px, py, pz) = bot.pos;
    let feet = bot.block(px.floor() as i32, py.floor() as i32, pz.floor() as i32);
    let under = bot.block(px.floor() as i32, py.floor() as i32 - 1, pz.floor() as i32);
    eprintln!("[접속] 위치 {:.2},{:.2},{:.2} 발 {:?} 발밑 {:?} 받은 청크 {}", px, py, pz, feet.map(|s| s >> 4), under.map(|s| s >> 4), bot.chunks.len());
    // 받은 청크 블록 = 원본 블록
    let mut same = 0;
    let mut diff = 0;
    for ((cx, cz), v) in &before {
        if let Some(got) = bot.chunks.get(&(*cx, *cz)) {
            if got == v {
                same += 1;
            } else {
                diff += 1;
            }
        }
    }
    eprintln!("[전송] 원본과 같은 청크 {same}, 다른 청크 {diff}");
    eprintln!("[블록] (1..5, 4, 2) = {:?}", (1..5).map(|x| bot.block(x, 4, 2).map(|s| s >> 4)).collect::<Vec<_>>());
    drop(bot);
    std::thread::sleep(std::time::Duration::from_millis(300));
    h.stop();
    let after = all_chunks(&dir);
    let lost = before.iter().filter(|(k, _)| !after.iter().any(|(a, _)| a == k)).count();
    let changed = before.iter().filter(|(k, v)| after.iter().find(|(a, _)| a == k).is_some_and(|(_, w)| w != v)).count();
    eprintln!("[저장 뒤] 청크 {}개 (원본 {}), 잃은 것 {lost}, 블록 바뀐 것 {changed}", after.len(), before.len());
    assert_eq!(diff, 0);
    assert_eq!(lost, 0);
    assert_eq!(changed, 0);
    let l2 = mc189_isrv::level::Level::load(&dir).unwrap();
    assert_eq!(l2.seed(), lvl.seed());
    eprintln!("[결과] 저장 복사본: {}", dir.display());
}

/// 로컬 확인용: 러스트 서버로 세계를 만들고 블록을 놓은 뒤 남겨 둔다 (정품 서버가 그것을 여는지 따로 확인)
#[test]
#[ignore]
fn make_world_for_vanilla() {
    let dir = tmp("forvanilla");
    let mut o = mc189_isrv::Options::new(&dir);
    o.create = Some(mc189_isrv::NewWorld { name: "rs".into(), seed: 5, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("rs".into());
    let h = mc189_isrv::start(o).unwrap();
    let mut bot = Bot::join(h.port, "rs");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81 && b.pos != (0.0, 0.0, 0.0)));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.creative_slot(36, Some(mc189_isrv::proto::Item::new(57, 64, 0)));
    bot.pump(0.2);
    for x in 1..5 {
        bot.place(x, 3, 2, 1, Some(mc189_isrv::proto::Item::new(57, 64, 0)));
    }
    assert!(bot.until(3.0, |b| (1..5).all(|x| b.block(x, 4, 2) == Some(57 << 4))));
    drop(bot);
    std::thread::sleep(std::time::Duration::from_millis(200));
    h.stop();
    eprintln!("[결과] 세계: {}", dir.display());
}
