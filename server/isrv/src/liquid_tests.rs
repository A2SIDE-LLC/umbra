//! 물·용암 흐름 시험 (정품 agl BlockDynamicLiquid · ajw BlockStaticLiquid · ahv BlockLiquid) — 평지 서버, 바닥 위 y=4.
//! 틱 수치는 정품 server.jar 와 같은 장면을 맞대어 본 값 (docs/lanes/c1101-liquid.md).

use crate::server::{test_server, Server};
use crate::tick;

fn run(srv: &mut Server, n: u64) {
    for _ in 0..n {
        srv.tick += 1;
        tick::world_tick(srv);
    }
}

fn g(srv: &Server, x: i32, y: i32, z: i32) -> (u16, u16) {
    let s = srv.world.get(x, y, z);
    (s >> 4, s & 15)
}

#[test]
fn still_water_from_setblock_does_not_flow_until_neighbor_changes() {
    // ajw.c 는 섞임 검사만, notifyNeighbors 는 자기 칸을 안 부른다 → 고인 물은 그대로
    let mut srv = test_server("liq1", 0);
    tick::set_block(&mut srv, 0, 4, 0, 9 << 4);
    run(&mut srv, 40);
    assert_eq!(g(&srv, 1, 4, 0), (0, 0), "이웃이 안 바뀌면 안 흐름");
    // 옆에 돌 → ajw.a onNeighborBlockChange → 흐르는 물(8)로 + 5틱 예약
    tick::set_block(&mut srv, 1, 4, 0, 1 << 4);
    assert_eq!(g(&srv, 0, 4, 0), (8, 0));
    run(&mut srv, 4);
    assert_eq!(g(&srv, -1, 4, 0), (0, 0));
    run(&mut srv, 1);
    assert_eq!(g(&srv, -1, 4, 0), (8, 1), "5틱 뒤 한 칸");
}

#[test]
fn flowing_water_spreads_seven_blocks_five_ticks_each() {
    let mut srv = test_server("liq2", 0);
    tick::set_block(&mut srv, 0, 4, 0, 8 << 4);
    run(&mut srv, 5);
    assert_eq!(g(&srv, 0, 4, 0), (8, 0), "원천: 정적으로 바뀐 뒤 이웃이 바뀌어 다시 흐르는 물");
    assert_eq!(g(&srv, 1, 4, 0), (8, 1));
    assert_eq!(g(&srv, 2, 4, 0), (0, 0));
    run(&mut srv, 5);
    assert_eq!(g(&srv, 0, 4, 0), (9, 0));
    assert_eq!(g(&srv, 2, 4, 0), (8, 2));
    run(&mut srv, 200);
    assert_eq!(g(&srv, 7, 4, 0), (9, 7));
    assert_eq!(g(&srv, 8, 4, 0), (0, 0));
    assert_eq!(g(&srv, 4, 4, 3), (9, 7), "맨해튼 거리 7");
}

#[test]
fn lava_overworld_step_two_rate_thirty() {
    let mut srv = test_server("liq3", 0);
    srv.world.dim = 0; // test_server 는 dim 1 로 만든다
    tick::set_block(&mut srv, 0, 4, 0, 10 << 4);
    run(&mut srv, 29);
    assert_eq!(g(&srv, 1, 4, 0), (0, 0));
    run(&mut srv, 1);
    assert_eq!(g(&srv, 1, 4, 0), (10, 2));
    run(&mut srv, 30);
    assert_eq!(g(&srv, 2, 4, 0), (10, 4));
    run(&mut srv, 300);
    assert_eq!(g(&srv, 3, 4, 0), (11, 6));
    assert_eq!(g(&srv, 4, 4, 0), (0, 0), "겉세계 용암은 3칸");
}

#[test]
fn lava_nether_step_one_rate_ten() {
    // agl.b: anm.n() (네더) 면 1칸씩, ahv.a(adm): anm.o() (하늘 없음) 이면 10틱
    let mut srv = test_server("liq4", 0);
    srv.world.dim = -1;
    tick::set_block(&mut srv, 0, 4, 0, 10 << 4);
    run(&mut srv, 9);
    assert_eq!(g(&srv, 1, 4, 0), (0, 0));
    run(&mut srv, 1);
    assert_eq!(g(&srv, 1, 4, 0), (10, 1));
    run(&mut srv, 400);
    assert_eq!(g(&srv, 7, 4, 0), (11, 7));
    assert_eq!(g(&srv, 8, 4, 0), (0, 0));
}

#[test]
fn lava_end_step_two_rate_ten() {
    let mut srv = test_server("liq5", 0);
    srv.world.dim = 1;
    tick::set_block(&mut srv, 0, 4, 0, 10 << 4);
    run(&mut srv, 10);
    assert_eq!(g(&srv, 1, 4, 0), (10, 2));
}

#[test]
fn lava_finds_hole_four_away() {
    // agl.a(adm, cj, int, cq): 1.8.9 는 용암도 거리 4 까지 구멍을 찾는다
    let mut srv = test_server("liq6", 0);
    srv.world.dim = 0; // test_server 는 dim 1 로 만든다
    srv.world.set(4, 3, 0, 0);
    tick::set_block(&mut srv, 0, 4, 0, 10 << 4);
    run(&mut srv, 30);
    assert_eq!(g(&srv, 1, 4, 0), (10, 2), "구멍 쪽(동)");
    assert_eq!(g(&srv, -1, 4, 0), (0, 0), "반대쪽(서)으로는 안 흐름");
    assert_eq!(g(&srv, 0, 4, 1), (0, 0));
}

#[test]
fn water_finds_hole_and_skips_other_sides() {
    let mut srv = test_server("liq7", 0);
    srv.world.set(-3, 3, 0, 0);
    tick::set_block(&mut srv, 0, 4, 0, 8 << 4);
    run(&mut srv, 5);
    assert_eq!(g(&srv, -1, 4, 0), (8, 1));
    assert_eq!(g(&srv, 1, 4, 0), (0, 0));
    run(&mut srv, 15);
    assert_eq!(g(&srv, -3, 4, 0), (8, 3), "정적이 됐다가 아래 칸이 바뀌어 다시 흐름 (정품 C 장면과 같음)");
    assert_eq!(g(&srv, -3, 3, 0), (8, 11), "구멍으로 떨어짐");
}

#[test]
fn mixing_obsidian_cobble_stone() {
    let mut srv = test_server("liq8", 0);
    // 흑요석: 고인 용암 원천 옆에 물 (ahv.e: 아래 빼고 다섯 방향 중 물, 원천이면 흑요석)
    tick::set_block(&mut srv, 0, 4, 0, 11 << 4);
    tick::set_block(&mut srv, 1, 4, 0, 9 << 4);
    assert_eq!(g(&srv, 0, 4, 0), (49, 0));
    // 조약돌: 흐르는 용암 4 이하 옆에 물
    tick::set_block(&mut srv, 10, 4, 0, (10 << 4) | 4);
    tick::set_block(&mut srv, 11, 4, 0, 9 << 4);
    assert_eq!(g(&srv, 10, 4, 0), (4, 0));
    // 5 이상은 안 섞임
    tick::set_block(&mut srv, 20, 4, 0, (10 << 4) | 6);
    tick::set_block(&mut srv, 21, 4, 0, 9 << 4);
    assert_eq!(g(&srv, 20, 4, 0), (10, 6));
    // 돌: 용암이 물 위로 흐름 (agl.b: 아래가 물이면 stone)
    let mut srv = test_server("liq9", 0);
    tick::set_block(&mut srv, 0, 4, 0, 9 << 4);
    tick::set_block(&mut srv, 0, 5, 0, 10 << 4);
    run(&mut srv, 30);
    assert_eq!(g(&srv, 0, 4, 0), (1, 0));
}

#[test]
fn water_washes_torch_without_air_step() {
    let mut srv = test_server("liq10", 0);
    tick::set_block(&mut srv, 1, 4, 0, (50 << 4) | 5);
    tick::set_block(&mut srv, 0, 4, 0, 8 << 4);
    run(&mut srv, 5);
    assert_eq!(g(&srv, 1, 4, 0), (8, 1), "횃불 자리에 물");
}

/// 검사: notify_around 가 자기 칸을 안 부르게 된 뒤에도 전원 옆에 놓은 TNT·피스톤·호퍼는 정품 onBlockAdded 대로 반응한다
/// (ake.c 점화, als.c checkForMove, ahn.c updateState)
#[test]
fn placed_next_to_power_tnt_piston_hopper_react() {
    let mut srv = test_server("liq-onadded", 0);
    // 레드스톤 블록(152) 옆에 TNT → 바로 점화되어 공기
    tick::set_block(&mut srv, 0, 4, 0, 152 << 4);
    tick::set_block(&mut srv, 1, 4, 0, 46 << 4);
    assert_eq!(g(&srv, 1, 4, 0), (0, 0), "전원 옆 TNT 는 놓자마자 점화");
    // 레드스톤 블록 옆 피스톤(동쪽 5) → 확장
    tick::set_block(&mut srv, 0, 4, 5, 152 << 4);
    tick::set_block(&mut srv, 1, 4, 5, (33 << 4) | 5);
    run(&mut srv, 5);
    let (id, meta) = g(&srv, 1, 4, 5);
    assert_eq!((id, meta & 8), (33, 8), "전원 옆 피스톤은 놓자마자 확장: {:?}", (id, meta));
    assert_eq!(g(&srv, 2, 4, 5).0, 34, "머리");
    // 레드스톤 블록 옆 호퍼 → 꺼짐(bit 8)
    tick::set_block(&mut srv, 0, 4, 10, 152 << 4);
    tick::set_block(&mut srv, 1, 4, 10, 154 << 4);
    assert_eq!(g(&srv, 1, 4, 10).1 & 8, 8, "전원 옆 호퍼는 꺼짐");
    // 전원 없는 곳은 그대로
    tick::set_block(&mut srv, 10, 4, 0, 46 << 4);
    assert_eq!(g(&srv, 10, 4, 0), (46, 0));
}
