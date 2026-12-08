//! 로컬 확인용 (기본 무시): 정품 저장 복사본의 상자를 러스트 서버로 열어 칸 내용이 NBT 그대로인지,
//! 저장하고 나서 상자 Items 가 원본과 같은지 본다. 저장 원본은 손대지 않는다 (.scratch 로 복사).
//!   ISRV_VANILLA_SAVE="$HOME/.minecraft/saves/New World" cargo test --release --test vanilla_chest -- --ignored --nocapture
mod common;
use common::{tmp, Bot};
use mc189_isrv::nbt::Compound;
use mc189_isrv::proto::{Buf, Item};
use mc189_isrv::region::Regions;
use std::collections::BTreeMap;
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

type Inv = BTreeMap<i64, Item>;

/// 정품 타일 NBT → Tile → NBT 왕복 (저장 때 쓰는 to_nbt 를 직접 본다): Items 가 같으면 true
fn tile_roundtrip(c: &Compound) -> bool {
    use mc189_isrv::container::tiles::{TKind, Tile};
    let t = Tile::from_nbt(TKind::Chest, c);
    let back = t.to_nbt((c.int("x") as i32, c.int("y") as i32, c.int("z") as i32));
    items(&back) == items(c) && back.str("CustomName") == c.str("CustomName")
}

/// 모든 청크의 TileEntities 중 상자 (위치 → 칸 → 아이템)
fn chests(dir: &Path) -> BTreeMap<(i32, i32, i32), Inv> {
    let mut out = BTreeMap::new();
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
                let Ok(Some(root)) = regs.read(rx * 32 + lx, rz * 32 + lz) else { continue };
                let Some(level) = root.compound("Level") else { continue };
                for t in level.list("TileEntities") {
                    let Some(c) = t.compound() else { continue };
                    if c.str("id") != "Chest" {
                        continue;
                    }
                    assert!(tile_roundtrip(c), "타일 NBT 왕복 {:?}", (c.int("x"), c.int("y"), c.int("z")));
                    out.insert((c.int("x") as i32, c.int("y") as i32, c.int("z") as i32), items(c));
                }
            }
        }
    }
    out
}

fn items(c: &Compound) -> Inv {
    let mut m = Inv::new();
    for t in c.list("Items") {
        let Some(s) = t.compound() else { continue };
        if let Some(it) = Item::from_nbt(s) {
            m.insert(s.int("Slot") & 255, it);
        }
    }
    m
}

#[test]
#[ignore]
fn vanilla_chest_open_and_roundtrip() {
    let Some(src) = std::env::var_os("ISRV_VANILLA_SAVE") else {
        eprintln!("ISRV_VANILLA_SAVE 없음 — 건너뜀");
        return;
    };
    let dir = tmp("vchest");
    copy_dir(Path::new(&src), &dir);
    let before = chests(&dir);
    let full: Vec<_> = before.iter().filter(|(_, v)| !v.is_empty()).map(|(k, _)| *k).collect();
    eprintln!("[원본] 상자 {}개, 내용 있는 상자 {}개", before.len(), full.len());
    if full.is_empty() {
        eprintln!("내용 있는 상자 없음 — 왕복만 본다");
    }
    let host = std::env::var("ISRV_HOST").unwrap_or_else(|_| "Player".into());
    let mut o = mc189_isrv::Options::new(&dir);
    o.view_distance = 2;
    o.host = Some(host.clone());
    let h = mc189_isrv::start(o).unwrap();
    let mut bot = Bot::join(h.port, &host);
    assert!(bot.until(15.0, |b| b.chunks.len() >= 25 && b.pos != (0.0, 0.0, 0.0)));
    let mut opened = 0;
    let mut matched = 0;
    for &(x, y, z) in full.iter().take(8) {
        bot.chat(&format!("/tp {} {} {}", x as f64 + 0.5, y + 1, z as f64 + 0.5));
        let p = (x as f64 + 0.5, (y + 1) as f64);
        assert!(bot.until(5.0, |b| (b.pos.0 - p.0).abs() < 0.01 && (b.pos.1 - p.1).abs() < 0.01), "tp");
        bot.pump(0.5);
        let at = bot.log.len();
        bot.place(x, y, z, 1, None);
        let ok = bot.until(3.0, |b| b.log[at..].iter().any(|p| p[0] == 0x30 && p.get(1).copied() != Some(0)));
        if !ok {
            eprintln!("[{x},{y},{z}] 안 열림 (위가 막힘?)");
            continue;
        }
        opened += 1;
        let mut win = Vec::new();
        let mut wid = 0;
        let mut n = 0;
        for p in &bot.log[at..] {
            let mut b = Buf::new(p);
            match b.varint().unwrap() {
                0x2D => {
                    wid = b.u8().unwrap();
                    b.string(32).unwrap();
                    b.string(32767).unwrap();
                    n = b.u8().unwrap() as usize;
                }
                0x30 if b.u8().unwrap() == wid => {
                    let c = b.i16().unwrap();
                    win = (0..c).map(|_| b.slot().unwrap()).collect();
                }
                _ => {}
            }
        }
        // 큰 상자면 이 상자가 앞 또는 뒤 반쪽
        let mine = &before[&(x, y, z)];
        let half = |off: usize| (0..27).all(|k| win.get(off + k).cloned().flatten() == mine.get(&(k as i64)).cloned());
        let good = half(0) || (n == 54 && half(27));
        eprintln!("[{x},{y},{z}] 창 {n}칸, 아이템 {}개, NBT 와 같음 {good}", mine.len());
        if good {
            matched += 1;
        }
        let mut c = mc189_isrv::proto::Out::id(0x0D);
        c.u8(wid);
        bot.send(c);
        bot.pump(0.2);
    }
    drop(bot);
    std::thread::sleep(std::time::Duration::from_millis(300));
    h.stop();
    let after = chests(&dir);
    let lost = before.keys().filter(|k| !after.contains_key(k)).count();
    let changed = before.iter().filter(|(k, v)| after.get(k).is_some_and(|w| w != *v)).count();
    eprintln!("[결과] 연 상자 {opened}, 내용 일치 {matched} / 저장 뒤 상자 {} (원본 {}), 잃은 것 {lost}, 내용 바뀐 것 {changed}", after.len(), before.len());
    assert_eq!(opened, matched);
    assert_eq!(lost, 0);
    assert_eq!(changed, 0);
    eprintln!("[복사본] {}", dir.display());
}
