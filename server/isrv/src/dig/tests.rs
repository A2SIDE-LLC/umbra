//! lg 파기 판정 시험 — 평지 서버 (y=3 까지 땅, 서 있는 자리 y=4)
use super::*;
use crate::server::test_server;
use std::sync::mpsc::Receiver;

fn add(srv: &mut Server, x: f64, z: f64) -> (usize, Receiver<crate::conn::Msg>) {
    let (conn, rx) = crate::conn::Conn::test();
    let eid = 1000 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, format!("p{}", srv.players.len()), eid as u128, conn);
    p.joined = true;
    p.x = x;
    p.y = 4.0;
    p.z = z;
    p.on_ground = true;
    srv.players.push(p);
    (srv.players.len() - 1, rx)
}

fn s25(rx: &Receiver<crate::conn::Msg>) -> Vec<i8> {
    rx.try_iter()
        .filter_map(|m| match m {
            crate::conn::Msg::Packet(b) if b.first() == Some(&0x25) => Some(*b.last().unwrap() as i8),
            _ => None,
        })
        .collect()
}

fn hold(srv: &mut Server, i: usize, id: i16) {
    let h = srv.players[i].inv.held;
    srv.players[i].inv.main[h] = Some(Item::new(id, 1, 0));
}

#[test]
fn relative_hardness_like_afh_a() {
    let mut srv = test_server("dig-hard", 2);
    let (i, _rx) = add(&mut srv, 0.5, 0.5);
    // 돌(1.5, 도구 필요) 맨손: 1 / 1.5 / 100
    assert!((relative_hardness(&srv, i, 1 << 4) - 1.0 / 1.5 / 100.0).abs() < 1e-6);
    // 철 곡괭이: 6 / 1.5 / 30
    hold(&mut srv, i, 257);
    assert!((relative_hardness(&srv, i, 1 << 4) - 6.0 / 1.5 / 30.0).abs() < 1e-6);
    // 공중이면 /5
    srv.players[i].on_ground = false;
    assert!((relative_hardness(&srv, i, 1 << 4) - 6.0 / 1.5 / 30.0 / 5.0).abs() < 1e-6);
    // 흙(0.5, 도구 필요 없음) 맨손: 1 / 0.5 / 30
    srv.players[i].on_ground = true;
    let h = srv.players[i].inv.held;
    srv.players[i].inv.main[h] = None;
    assert!((relative_hardness(&srv, i, 3 << 4) - 1.0 / 0.5 / 30.0).abs() < 1e-6);
    // 기반암(−1) = 0
    assert_eq!(relative_hardness(&srv, i, 7 << 4), 0.0);
}

#[test]
fn finish_too_early_waits_then_breaks() {
    let mut srv = test_server("dig-early", 2);
    let (i, _rx) = add(&mut srv, 0.5, 0.5);
    let (_j, rx2) = add(&mut srv, 3.5, 0.5);
    hold(&mut srv, i, 257);
    srv.world.set(1, 4, 0, 1 << 4);
    // 0.1333/틱: 시작 → 바로 끝 패킷 (0.13 < 0.7) → 늦은 파기
    assert!(!start(&mut srv, i, (1, 4, 0), |_| {}));
    assert_eq!(s25(&rx2), vec![1], "시작 S25 단계 (int)(0.133×10)=1 — 다른 사람에게");
    finish(&mut srv, i, (1, 4, 0));
    assert_eq!(srv.world.get(1, 4, 0) >> 4, 1, "0.7 안 됨 → 아직");
    // 늦은 파기: (지난 틱+1)×0.1333 ≥ 1 이 되는 틱에 부서진다 — 8틱째 (7+1)×0.133=1.07
    let mut broke_at = None;
    for t in 1..=10 {
        tick(&mut srv, i);
        if srv.world.get(1, 4, 0) >> 4 == 0 && broke_at.is_none() {
            broke_at = Some(t);
        }
    }
    assert_eq!(broke_at, Some(7), "lg.a(): g−j+1 = 8 → f = 1.07");
    // 곡괭이 닳음 (yg: 단단함 ≠ 0 이면 1)
    let h = srv.players[i].inv.held;
    assert_eq!(srv.players[i].inv.main[h].as_ref().map(|s| s.damage), Some(1));
}

#[test]
fn finish_in_time_breaks_and_bare_hand_stone_needs_long() {
    let mut srv = test_server("dig-ok", 2);
    let (i, _rx) = add(&mut srv, 0.5, 0.5);
    hold(&mut srv, i, 257);
    srv.world.set(1, 4, 0, 1 << 4);
    start(&mut srv, i, (1, 4, 0), |_| {});
    for _ in 0..5 {
        tick(&mut srv, i);
    }
    // 5틱 뒤: (5+1)×0.1333 = 0.8 ≥ 0.7
    finish(&mut srv, i, (1, 4, 0));
    assert_eq!(srv.world.get(1, 4, 0) >> 4, 0);
    // 맨손 돌: 0.00667/틱 — 10틱 뒤 끝 패킷은 늦은 파기, 바로 안 부서짐
    let h = srv.players[i].inv.held;
    srv.players[i].inv.main[h] = None;
    srv.world.set(2, 4, 0, 1 << 4);
    start(&mut srv, i, (2, 4, 0), |_| {});
    for _ in 0..10 {
        tick(&mut srv, i);
    }
    finish(&mut srv, i, (2, 4, 0));
    assert_eq!(srv.world.get(2, 4, 0) >> 4, 1);
    // 꽃(단단함 0) 은 누르자마자
    srv.world.set(3, 4, 0, 38 << 4);
    assert!(start(&mut srv, i, (3, 4, 0), |_| {}));
    assert_eq!(srv.world.get(3, 4, 0) >> 4, 0);
}

#[test]
fn tool_wear_like_on_block_destroyed() {
    assert_eq!(tool_wear(257, 1), Some(1));
    assert_eq!(tool_wear(257, 38), None, "꽃 단단함 0");
    assert_eq!(tool_wear(267, 1), Some(2));
    assert_eq!(tool_wear(359, 18), Some(1));
    assert_eq!(tool_wear(359, 1), None);
    assert_eq!(tool_wear(290, 1), None, "괭이는 zw.a 기본 — 안 닳음");
}

#[test]
fn adventure_can_destroy() {
    let mut srv = test_server("dig-adv", 2);
    let (i, _rx) = add(&mut srv, 0.5, 0.5);
    srv.players[i].mode = 2;
    assert!(adventure_blocked(&srv, i, 3));
    let mut it = Item::new(256, 1, 0);
    let mut t = crate::nbt::Compound::new();
    t.set("CanDestroy", crate::nbt::Tag::List(8, vec![crate::nbt::Tag::Str("minecraft:dirt".into())]));
    it.tag = Some(t);
    let h = srv.players[i].inv.held;
    srv.players[i].inv.main[h] = Some(it.clone());
    assert!(!adventure_blocked(&srv, i, 3));
    assert!(adventure_blocked(&srv, i, 1));
    // 숫자도 afh.b 로 읽는다
    let mut t2 = crate::nbt::Compound::new();
    t2.set("CanPlaceOn", crate::nbt::Tag::List(8, vec![crate::nbt::Tag::Str("1".into())]));
    it.tag = Some(t2);
    assert!(can_place_on(Some(&it), 1) && !can_place_on(Some(&it), 3));
    // 관전자는 늘 막힘
    srv.players[i].mode = 3;
    assert!(adventure_blocked(&srv, i, 3));
}

/// ---- mods v5 2단계 ---- v5 블록 캐기: 정품 공식(힘 / 단단함 / 30·100) 그대로 + 등록 도구·등급 + 드롭 표 + 빛
#[test]
fn v5_블록_캐기_시간_드롭_빛() {
    use crate::v5::block::{self as vb, BlockDef, BlockSet};
    let ledge = BlockDef::parse("ex", br#"{"name":"ledge","states":8,"collision":[[0,0,0,1,0.5,1]],"hardness":2,"tool":"pickaxe","harvest_level":0,"place":"facing4_half"}"#).unwrap();
    let lamp = BlockDef::parse("ex", br#"{"name":"lamp","light":15,"hardness":0.3,"drops":[{"item":"minecraft:glowstone_dust","count":[2,4]}]}"#).unwrap();
    vb::install(Some(std::sync::Arc::new(BlockSet::new([(432, ledge), (433, lamp)]))));
    let mut srv = test_server("dig-v5", 2);
    let (i, _rx) = add(&mut srv, 0.5, 0.5);
    // 맨손: 등급 0 이 필요해 못 캔다 → 1 / 2 / 100, 나무 곡괭이 2 / 2 / 30, 돌 곡괭이 4 / 2 / 30
    assert!((relative_hardness(&srv, i, 432 << 4 | 5) - 1.0 / 2.0 / 100.0).abs() < 1e-7);
    hold(&mut srv, i, 270);
    assert!((relative_hardness(&srv, i, 432 << 4) - 2.0 / 2.0 / 30.0).abs() < 1e-7);
    hold(&mut srv, i, 274);
    assert!((relative_hardness(&srv, i, 432 << 4) - 4.0 / 2.0 / 30.0).abs() < 1e-7);
    // 도끼는 곡괭이 블록에 힘이 없다 (1) 하지만 등급 판정도 곡괭이만
    hold(&mut srv, i, 258);
    assert!((relative_hardness(&srv, i, 432 << 4) - 1.0 / 2.0 / 100.0).abs() < 1e-7);
    // 돌 곡괭이로 실제로 캐기: 0.0667/틱 → 시작 뒤 (t+1)×f ≥ 0.7 이 되는 첫 끝 패킷에 부서짐
    hold(&mut srv, i, 274);
    srv.world.set(1, 4, 0, 432 << 4 | 2);
    assert!(!start(&mut srv, i, (1, 4, 0), |_| {}));
    for _ in 0..9 {
        tick(&mut srv, i);
    }
    // (9+1)×0.0667 = 0.667 < 0.7 → 아직 (늦은 파기로)
    finish(&mut srv, i, (1, 4, 0));
    assert_eq!(srv.world.get(1, 4, 0) >> 4, 432);
    let mut broke = None;
    for t in 1..=10 {
        tick(&mut srv, i);
        if srv.world.get(1, 4, 0) >> 4 == 0 && broke.is_none() {
            broke = Some(t);
        }
    }
    // 늦은 파기: (지난 틱+1)×f ≥ 1 — 시작 기준 15틱째 = 끝 패킷 뒤 5틱
    assert_eq!(broke, Some(5));
    // 드롭: 블록 아이템(= 블록 번호) 하나, 곡괭이 닳음
    let items: Vec<(i16, i8)> = crate::drops::drops(432 << 4, Some(&Item::new(274, 1, 0)), 3).iter().map(|x| (x.id, x.count)).collect();
    assert_eq!(items, vec![(432, 1)]);
    assert!(crate::drops::drops(432 << 4, None, 3).is_empty(), "맨손은 드롭 없음");
    let dust = crate::drops::drops(433 << 4, None, 12345);
    assert_eq!(dust.len(), 1);
    assert_eq!(dust[0].id, crate::block::item_by_name("glowstone_dust").unwrap().id as i16);
    assert!((2..=4).contains(&dust[0].count));
    // 블록 아이템 이름·놓기 (facing4_half: yaw 180 = 북쪽 보기, 옆면 위쪽 반 → 2 | 4)
    assert_eq!(crate::block::item_by_name("ex:ledge").map(|r| r.id), Some(432));
    let pl = crate::place::placement(432, 0, 1 << 4, 3, (0.5, 0.8, 0.5), 180.0).unwrap();
    assert_eq!(pl.state, 432 << 4 | 6);
    assert_eq!(crate::cmd_build::block_arg("ex:lamp"), Some((433, 0)));
    // 빛: lamp 는 15, 옆 칸 14 (block::row 가 v5 자기 줄)
    assert_eq!(crate::block::row(433).light, 15);
    assert_eq!(crate::block::row(432).opacity, 0);
    crate::tick::set_block(&mut srv, 3, 5, 3, 433 << 4);
    srv.world.flush_light();
    assert_eq!(srv.world.light(false, 3, 5, 3), 15);
    assert_eq!(srv.world.light(false, 4, 5, 3), 14);
    assert_eq!(srv.world.light(false, 3, 7, 3), 13);
    vb::install(None);
    // 묶음이 없으면 256 이상은 정품 블록 흉내를 내지 않는다 (예전 id & 255)
    assert!(!crate::block::row(433).known);
    assert_eq!(crate::block::row(433).light, 0);
}
