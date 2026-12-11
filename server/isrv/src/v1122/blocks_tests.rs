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

// ───────── ---- fix12s-core ---- 피스톤 1.12 표 (audit712 #1) ─────────

fn run12(s: &mut Server, n: u64) {
    for _ in 0..n {
        s.tick += 1;
        tick::world_tick(s);
    }
}

/// 동쪽(5)을 보는 피스톤을 (x,4,z) 에 놓고 그 앞 블록을 민다 → (앞, 그 앞) 상태
fn push_east(s: &mut Server, z: i32, sticky: bool, front: u16) -> (u16, u16) {
    let p = if sticky { 29 } else { 33 };
    tick::set_block(s, 1, 4, z, (p << 4) | 5);
    tick::set_block(s, 2, 4, z, front);
    tick::set_block(s, 0, 4, z, 152 << 4);
    run12(s, 6);
    (s.world.get(2, 4, z), s.world.get(3, 4, z))
}

#[test]
fn piston_pushes_112_blocks() {
    let mut s = srv12("v12-piston");
    // 콘크리트(251) 는 보통 → 한 칸 밀림 (예전: 공기로 봐 지움)
    let (a, b) = push_east(&mut s, 0, false, (251 << 4) | 3);
    assert_eq!((a >> 4, b), (34, (251 << 4) | 3), "콘크리트 밀림");
    // 관찰자(218) 보통 → 밀림
    let (_, b) = push_east(&mut s, 3, false, (218 << 4) | 1);
    assert_eq!(b >> 4, 218, "관찰자 밀림");
    // 유약 테라코타(235) PUSH_ONLY → 밀림
    let (_, b) = push_east(&mut s, 6, true, (235 << 4) | 2);
    assert_eq!(b, (235 << 4) | 2, "테라코타 밀림");
    // 끈끈이 피스톤이 수축해도 테라코타는 안 당김 (awj 174줄 `o() == bdc.a`)
    tick::set_block(&mut s, 0, 4, 6, 0);
    run12(&mut s, 6);
    assert_eq!(s.world.get(3, 4, 6), (235 << 4) | 2, "테라코타 안 당김");
    assert_eq!(s.world.get(2, 4, 6), 0);
    // 같은 자리 콘크리트는 당김
    let _ = push_east(&mut s, 9, true, 251 << 4);
    tick::set_block(&mut s, 0, 4, 9, 0);
    run12(&mut s, 6);
    assert_eq!(s.world.get(2, 4, 9), 251 << 4, "콘크리트 당김");
    // 구조물 블록(255)·끝 관문(209) 은 못 밂 → 피스톤 안 펴짐
    let (a, _) = push_east(&mut s, 12, false, 255 << 4);
    assert_eq!(a >> 4, 255);
    assert_eq!(s.world.get(1, 4, 12) & 8, 0, "못 미는 블록 앞 피스톤은 안 펴짐");
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}

#[test]
fn piston_breaks_shulker_with_contents() {
    let mut s = srv12("v12-piston-shulker");
    tick::set_block(&mut s, 1, 4, 0, (33 << 4) | 5);
    tick::set_block(&mut s, 2, 4, 0, (225 << 4) | 1);
    crate::container::tiles::ensure(&s, (2, 4, 0));
    crate::container::tiles::set((2, 4, 0), 3, Some(Item::new(264, 5, 0)));
    tick::set_block(&mut s, 0, 4, 0, 152 << 4);
    run12(&mut s, 6);
    assert_eq!(s.world.get(2, 4, 0) >> 4, 34, "셜커 상자(부서짐) 자리에 머리");
    let v = items_at(&s);
    assert_eq!(v.len(), 1, "내용을 담은 셜커 상자 하나 {v:?}");
    assert_eq!(v[0].id, 225);
    assert_eq!(crate::v1122::blocks::shulker_items_of(&v[0]).unwrap()[3], Some(Item::new(264, 5, 0)));
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}
