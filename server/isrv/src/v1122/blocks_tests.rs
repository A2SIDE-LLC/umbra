//! 1.12 블록 서버 규칙 시험 (v1122/blocks.rs — 셜커 상자 부수기·콘크리트 가루 굳기·떨어짐·흙길·청크 읽기 낮추기)
use crate::proto::Item;
use crate::server::Server;
use crate::tick;

fn srv12(tag: &str) -> Server {
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    let mut s = crate::randtick::tests::overworld(tag);
    s.props.ver = crate::ver::SrvVer::V1_12_2;
    s
}

fn items_at(s: &Server) -> Vec<Item> {
    s.entities.iter().filter_map(|e| if let crate::entity::Kind::Item { item, .. } = &e.kind { Some(item.clone()) } else { None }).collect()
}

#[test]
fn shulker_break_keeps_contents() {
    let mut s = srv12("v12-shulker");
    tick::set_block(&mut s, 2, 4, 2, (225 << 4) | 1);
    crate::container::tiles::ensure(&s, (2, 4, 2));
    crate::container::tiles::set((2, 4, 2), 4, Some(Item::new(264, 7, 0)));
    tick::break_block(&mut s, 2, 4, 2, None, true);
    assert_eq!(s.world.get(2, 4, 2), 0);
    let v = items_at(&s);
    assert_eq!(v.len(), 1, "내용을 흩뿌리지 않고 상자 하나 {v:?}");
    assert_eq!(v[0].id, 225);
    let back = crate::v1122::blocks::shulker_items_of(&v[0]).unwrap();
    assert_eq!(back[4], Some(Item::new(264, 7, 0)));
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}

#[test]
fn concrete_powder_hardens_and_falls() {
    let mut s = srv12("v12-powder");
    // 물 옆에 놓으면 바로 콘크리트 (apq.c → e)
    tick::set_block(&mut s, 1, 4, 1, 9 << 4);
    tick::set_block(&mut s, 2, 4, 1, (252 << 4) | 5);
    assert_eq!(s.world.get(2, 4, 1), (251 << 4) | 5);
    // 공중에 놓으면 떨어지는 블록 (aqm 예약 틱 2)
    tick::set_block(&mut s, -8, 9, -8, (252 << 4) | 3);
    for _ in 0..60 {
        tick::world_tick(&mut s);
        crate::entity::tick_entities(&mut s);
        s.tick += 1;
    }
    assert_eq!(s.world.get(-8, 9, -8), 0, "떨어짐");
    assert_eq!(s.world.get(-8, 4, -8), (252 << 4) | 3, "잔디 위 (색 유지, 물이 퍼지는 거리 밖)");
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}

#[test]
fn grass_path_reverts_under_solid() {
    let mut s = srv12("v12-path");
    tick::set_block(&mut s, 0, 3, 0, 208 << 4);
    tick::set_block(&mut s, 0, 4, 0, 1 << 4);
    assert_eq!(s.world.get(0, 3, 0), 3 << 4, "arc.b: 위가 단단하면 흙");
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}

#[test]
fn chunk_load_keeps_or_downgrades() {
    use crate::nbt::{Compound, Tag};
    // 셜커 상자 하나와 콘크리트 하나 있는 섹션
    let mut blocks = vec![0u8; 4096];
    let mut data = vec![0u8; 2048];
    blocks[0] = 219;
    data[0] = 3; // 셜커 facing 남
    blocks[1] = 251;
    data[0] |= 14 << 4; // 콘크리트 빨강
    let mut sec = Compound::new();
    sec.set("Y", Tag::Byte(0));
    sec.set("Blocks", Tag::Bytes(blocks.clone()));
    sec.set("Data", Tag::Bytes(data.clone()));
    let mut te = Compound::new();
    te.set("id", Tag::Str("ShulkerBox".into()));
    te.set("x", Tag::Int(0));
    te.set("y", Tag::Int(0));
    te.set("z", Tag::Int(0));
    let mut lvl = Compound::new();
    lvl.set("xPos", Tag::Int(0));
    lvl.set("zPos", Tag::Int(0));
    lvl.set("Sections", Tag::List(10, vec![Tag::Compound(sec)]));
    lvl.set("TileEntities", Tag::List(10, vec![Tag::Compound(te)]));
    let mut root = Compound::new();
    root.set("Level", Tag::Compound(lvl));
    let run = |v, root: Compound| {
        std::thread::spawn(move || {
            crate::ver::set_current(v);
            let c = crate::chunk::Chunk::from_nbt(&root, true).unwrap();
            (c.get(0, 0, 0), c.get(1, 0, 0), c.extra.list("TileEntities")[0].compound().unwrap().str("id").to_string())
        })
    };
    let (a, b, t) = run(crate::ver::SrvVer::V1_12_2, root.clone()).join().unwrap();
    assert_eq!((a, b, t.as_str()), ((219 << 4) | 3, (251 << 4) | 14, "ShulkerBox"), "1.12.2 서버는 그대로");
    let (a, b, t) = run(crate::ver::SrvVer::V1_8_9, root.clone()).join().unwrap();
    assert_eq!((a, b, t.as_str()), ((54 << 4) | 3, (35 << 4) | 14, "Chest"), "1.8.9 서버는 상자·양털로 (내용은 Chest 타일)");
}

#[test]
fn creative_items_and_names() {
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    assert_eq!(crate::block::item(251).unwrap().name, "concrete");
    assert_eq!(crate::block::item_by_name("minecraft:white_shulker_box").unwrap().id, 219);
    assert_eq!(crate::block::item_by_name("shulker_shell").unwrap().id, 450);
    assert_eq!(crate::block::block_by_name("magma"), Some(213));
    assert_eq!(crate::block::row(213).hardness, 0.5);
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    assert!(crate::block::item(251).is_none() && crate::block::item_by_name("concrete").is_none() && crate::block::block_by_name("magma").is_none(), "1.8.9 서버엔 없음");
}
