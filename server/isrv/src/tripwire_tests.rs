//! 철사 고리(akj)·철사(aki) 시험 — 평지 서버 (바닥 위 y=4)

use crate::server::{test_server, Server};
use crate::tick;

fn add_player(srv: &mut Server, x: f64, z: f64) -> usize {
    let (conn, rx) = crate::conn::Conn::test();
    std::mem::forget(rx);
    let eid = 1 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
    p.joined = true;
    p.x = x;
    p.y = 4.0;
    p.z = z;
    p.on_ground = true;
    srv.players.push(p);
    srv.players.len() - 1
}

fn run(srv: &mut Server, n: u64) {
    for _ in 0..n {
        srv.tick += 1;
        tick::world_tick(srv);
    }
}

/// 벽(0)·고리(1, 동쪽)·철사(2..4)·고리(5, 서쪽)·벽(6)
fn setup(srv: &mut Server) {
    tick::set_block(srv, 0, 4, 0, 1 << 4);
    tick::set_block(srv, 6, 4, 0, 1 << 4);
    tick::set_block(srv, 1, 4, 0, (131 << 4) | 3);
    crate::redstone_sensor::hook_placed(srv, 1, 4, 0);
    tick::set_block(srv, 5, 4, 0, (131 << 4) | 1);
    crate::redstone_sensor::hook_placed(srv, 5, 4, 0);
    for x in 2..=4 {
        tick::set_block(srv, x, 4, 0, 132 << 4);
    }
}

#[test]
fn string_places_tripwire() {
    assert_eq!(crate::place::item_block(287), Some(132));
    assert_eq!(crate::drops::drops(132 << 4, None, 0), vec![crate::proto::Item::new(287, 1, 0)]);
}

#[test]
fn hooks_attach_and_trigger_then_release() {
    let mut srv = test_server("tw1", 2);
    setup(&mut srv);
    let g = |srv: &Server, x| srv.world.get(x, 4, 0);
    assert_eq!(g(&srv, 1), (131 << 4) | 4 | 3, "고리1 붙음");
    assert_eq!(g(&srv, 5), (131 << 4) | 4 | 1, "고리2 붙음");
    for x in 2..=4 {
        assert_eq!(g(&srv, x) & 4, 4, "철사 {x} 붙음");
        assert_eq!(g(&srv, x) & 2, 0, "땅 위라 안 매달림");
    }
    let i = add_player(&mut srv, 3.5, 0.5);
    run(&mut srv, 1);
    assert_eq!(g(&srv, 3) & 1, 1, "밟은 철사 켜짐");
    assert_eq!(g(&srv, 1) & 8, 8, "고리1 켜짐");
    assert_eq!(g(&srv, 5) & 8, 8, "고리2 켜짐");
    assert_eq!(crate::redstone_power::strong_power(&srv, 0, 4, 0), 15, "붙은 벽이 강하게 켜짐");
    srv.players[i].x = 30.5;
    run(&mut srv, 25);
    assert_eq!(g(&srv, 3) & 1, 0, "떠나면 꺼짐");
    assert_eq!(g(&srv, 1) & 8, 0);
    assert_eq!(g(&srv, 5) & 8, 0);
}

#[test]
fn breaking_wire_detaches_and_shears_disarm() {
    let mut srv = test_server("tw2", 2);
    setup(&mut srv);
    // 손으로 부수면 aki.b 가 powered 로 알림 → 고리가 켜진다 (정품 함정)
    tick::break_block(&mut srv, 3, 4, 0, None, false);
    let g = |srv: &Server, x| srv.world.get(x, 4, 0);
    assert_eq!(g(&srv, 1) & 8, 8, "부순 순간은 켜짐 (정품: 빈 칸을 넘겨받은 powered 철사로 본다)");
    run(&mut srv, 11);
    assert_eq!(g(&srv, 1) & 12, 0, "10틱 뒤 다시 재면 끊겨서 떨어짐");
    assert_eq!(g(&srv, 2) & 4, 0, "남은 철사도 붙음 풀림");

    let mut srv = test_server("tw3", 2);
    setup(&mut srv);
    let i = add_player(&mut srv, 30.5, 0.5);
    srv.players[i].inv.main[0] = Some(crate::proto::Item::new(359, 1, 0));
    srv.players[i].inv.held = 0;
    tick::break_block(&mut srv, 3, 4, 0, Some(i), false);
    assert_eq!(g(&srv, 1) & 8, 0, "가위로 자르면 안 켜짐");
}

#[test]
fn hook_drops_without_wall() {
    let mut srv = test_server("tw4", 2);
    setup(&mut srv);
    tick::set_block(&mut srv, 0, 4, 0, 0);
    assert_eq!(srv.world.get(1, 4, 0), 0, "벽이 없으면 고리 떨어짐");
}
