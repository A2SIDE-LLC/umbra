//! ---- srv-combat ---- 소켓 없는 서버(server::test_server)에서 피해 계산 순서를 정품 숫자로 확인.
//! 프로토콜 시험은 tests/combat.rs.
use crate::proto::Item;
use crate::server::{test_server, Server};

fn add(srv: &mut Server, x: f64) -> (usize, std::sync::mpsc::Receiver<crate::conn::Msg>) {
    let (conn, rx) = crate::conn::Conn::test();
    let eid = 1 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
    p.joined = true;
    p.x = x;
    p.y = 4.0;
    p.z = 0.5;
    p.on_ground = true;
    srv.players.push(p);
    (srv.players.len() - 1, rx)
}

fn ids(rx: &std::sync::mpsc::Receiver<crate::conn::Msg>) -> Vec<Vec<u8>> {
    let mut v = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let crate::conn::Msg::Packet(b) = m {
            v.push(b);
        }
    }
    v
}

const MOB: &str = "{\"translate\":\"death.attack.mob\"}";

/// wn.d 순서: 막기 → 갑옷(b) → 저항·보호(c) → 흡수. 다이아 갑옷 한 벌(20) + 막기 + 흡수 4:
/// 9 → (1+9)×0.5 = 5 → 5×5/25 = 1 → 흡수 4 → 3, 체력 그대로
#[test]
fn damage_order_block_armor_absorption() {
    let mut srv = test_server("cmb-order", 2);
    let (v, _rv) = add(&mut srv, 0.5);
    let p = &mut srv.players[v];
    p.inv.armor = [Some(Item::new(313, 1, 0)), Some(Item::new(312, 1, 0)), Some(Item::new(311, 1, 0)), Some(Item::new(310, 1, 0))];
    p.inv.main[0] = Some(Item::new(276, 1, 0));
    p.inv.held = 0;
    p.using = Some(0);
    p.absorption = 4.0;
    assert!(crate::items::is_blocking(&srv.players[v]));
    assert_eq!(crate::tick::hurt_ex(&mut srv, v, 9.0, MOB, true), Some(true));
    let p = &srv.players[v];
    eprintln!("[수치] 막기+다이아 갑옷+흡수4, 9 → 체력 {} 흡수 {}", p.health, p.absorption);
    assert_eq!(p.absorption, 3.0);
    assert_eq!(p.health, 20.0);
    // 막을 수 없는 피해(ow.e — armor=false)는 막기·갑옷 안 탐: 흡수 3 − 3 → 0, 체력 20 − 2
    srv.players[v].hurt_time = 0;
    crate::tick::hurt_ex(&mut srv, v, 5.0, "{\"translate\":\"death.attack.magic\"}", false);
    assert_eq!(srv.players[v].absorption, 0.0);
    assert_eq!(srv.players[v].health, 18.0);
}

/// 흡수가 다 받으면 var7 == 0: 허기 0.3 도 damageTaken 도 없음
#[test]
fn fully_absorbed_hit_costs_no_hunger() {
    let mut srv = test_server("cmb-abs0", 2);
    let (v, _rv) = add(&mut srv, 0.5);
    srv.players[v].absorption = 8.0;
    crate::tick::hurt_ex(&mut srv, v, 5.0, MOB, true);
    assert_eq!(srv.players[v].exhaustion, 0.0);
    assert_eq!(srv.players[v].absorption, 3.0);
    assert_eq!(crate::stats::get(&srv.players[v].stats, "stat.damageTaken"), 0);
}

/// pa 흡수 물약: 넣으면 +4(L+1), 합치면 빼고 다시 넣기(합친 세기), 끝나면 빼기
#[test]
fn absorption_potion_modifier() {
    let mut srv = test_server("cmb-pa", 2);
    let (v, _rv) = add(&mut srv, 0.5);
    let fx = |amp, dur| crate::potion::Effect { id: 22, amp, dur, ambient: false, particles: true };
    crate::potion::add(&mut srv, v, fx(0, 100));
    assert_eq!(srv.players[v].absorption, 4.0);
    srv.players[v].absorption = 1.0; // 맞아서 줄었다
    crate::potion::add(&mut srv, v, fx(1, 100));
    // 빼기: max(0, 1 − 8) = 0 → 넣기 8
    assert_eq!(srv.players[v].absorption, 8.0);
    crate::potion::remove(&mut srv, v, 22);
    assert_eq!(srv.players[v].absorption, 0.0);
}

/// 공격력 속성: 힘 I 다이아 칼 = 8 × 2.3 (double) → float 18.4, 나약함 II 맨손 = max(0, 1 − 1) = 0 → 때리기 없음
#[test]
fn attack_attribute_values() {
    let mut srv = test_server("cmb-attr", 2);
    let (a, _ra) = add(&mut srv, 0.5);
    let sword = Item::new(276, 1, 0);
    let e = |id, amp| crate::potion::Effect { id, amp, dur: 100, ambient: false, particles: true };
    crate::potion::add(&mut srv, a, e(5, 0));
    assert_eq!(crate::items::player_attack_damage(&srv, a, Some(&sword)), (8.0f64 * (1.0 + 1.3)) as f32);
    crate::potion::clear(&mut srv, a);
    crate::potion::add(&mut srv, a, e(18, 1));
    assert_eq!(crate::items::player_attack_damage(&srv, a, None), 0.0);
    assert_eq!(crate::items::player_attack_damage(&srv, a, Some(&sword)), 7.0);
}

/// 치명 조건 !V(): 물 판정은 발 칸이 아니라 지난 W() handleWaterMovement 결과
#[test]
fn crit_uses_in_water_flag() {
    let mut srv = test_server("cmb-crit", 2);
    let (a, _ra) = add(&mut srv, 0.5);
    let (v, rv) = add(&mut srv, 1.5);
    srv.players[a].fall = 1.0;
    srv.players[a].on_ground = false;
    srv.players[a].in_water = true;
    let veid = srv.players[v].eid;
    let _ = ids(&rv);
    crate::tick::use_entity(&mut srv, a, veid, 1);
    let crit = |p: &Vec<Vec<u8>>| p.iter().any(|b| b[0] == 0x0B && b.last() == Some(&4));
    assert!(!crit(&ids(&rv)), "물 안: 치명 없음");
    assert_eq!(srv.players[v].health, 19.0);
    srv.players[v].hurt_time = 0;
    srv.players[a].in_water = false;
    crate::tick::use_entity(&mut srv, a, veid, 1);
    assert!(crit(&ids(&rv)), "물 밖: 치명");
    assert_eq!(srv.players[v].health, 17.5);
}

/// 칼 내구도 1 씩 — 불굴 III 이면 nextInt(4) > 0 일 때 건너뜀 (약 1/4 만 닳음)
#[test]
fn unbreaking_applies_to_held_weapon() {
    let mut srv = test_server("cmb-unb", 2);
    let (a, _ra) = add(&mut srv, 0.5);
    let mut sword = Item::new(276, 1, 0);
    let mut c = crate::nbt::Compound::new();
    c.set("id", crate::nbt::Tag::Short(34));
    c.set("lvl", crate::nbt::Tag::Short(3));
    let mut tag = crate::nbt::Compound::new();
    tag.set("ench", crate::nbt::Tag::List(10, vec![crate::nbt::Tag::Compound(c)]));
    sword.tag = Some(tag);
    srv.players[a].inv.main[0] = Some(sword);
    srv.players[a].inv.held = 0;
    for _ in 0..400 {
        crate::mob::living::damage_held_pub(&mut srv, a);
    }
    let d = srv.players[a].inv.main[0].as_ref().unwrap().damage;
    eprintln!("[수치] 불굴 III 400 번 → 내구 {d}");
    assert!((60..=150).contains(&d), "약 100: {d}");
}

/// 창작도 공허는 맞는다 (wn.a 676 ow.g), 다른 피해는 없음
#[test]
fn creative_only_void() {
    let mut srv = test_server("cmb-cre", 2);
    let (a, _ra) = add(&mut srv, 0.5);
    srv.players[a].mode = 1;
    assert!(crate::tick::hurt_ex(&mut srv, a, 4.0, MOB, true).is_none());
    assert!(crate::tick::hurt_ex(&mut srv, a, 4.0, "{\"translate\":\"death.attack.outOfWorld\"}", false).is_some());
    assert_eq!(srv.players[a].health, 16.0);
}

/// 사거리 gate: 6 칸 = 36 → 무시, 5.9 칸 → 처리, 자기 자신 때리기 → 킥
#[test]
fn reach_gate() {
    let mut srv = test_server("cmb-gate", 2);
    let (a, _ra) = add(&mut srv, 0.5);
    let (v, _rv) = add(&mut srv, 6.5);
    let veid = srv.players[v].eid;
    assert!(matches!(crate::reach::gate(&srv, a, veid, 1), crate::reach::Gate::Ignore));
    srv.players[v].x = 6.4;
    assert!(matches!(crate::reach::gate(&srv, a, veid, 1), crate::reach::Gate::Pass));
    let me = srv.players[a].eid;
    assert!(matches!(crate::reach::gate(&srv, a, me, 1), crate::reach::Gate::Kick));
    assert!(matches!(crate::reach::gate(&srv, a, me, 0), crate::reach::Gate::Pass));
}
