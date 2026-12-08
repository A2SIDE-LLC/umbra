//! c1101-mobcmp: 정품 server.jar ↔ isrv 몹 비교(tools/cmp/mobbot.py)에서 나온 차이의 단위 시험.
//! `cargo test --release --lib mobcmp -- --nocapture`

use crate::mob::{self as mobmod, Kind};
use crate::server::{test_server, Server};

fn add_player(srv: &mut Server, x: f64, y: f64, z: f64) -> usize {
    let (conn, rx) = crate::conn::Conn::test();
    std::mem::forget(rx);
    let eid = 1 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
    p.joined = true;
    p.x = x;
    p.y = y;
    p.z = z;
    p.on_ground = true;
    srv.players.push(p);
    srv.players.len() - 1
}

fn tick(srv: &mut Server) {
    srv.tick += 1;
    for p in srv.players.iter_mut() {
        if p.hurt_time > 0 {
            p.hurt_time -= 1;
        }
    }
    mobmod::tick(srv);
    crate::potion::tick(srv);
}

/// 정품 pr.c(ow, float) applyPotionDamageCalculations: 저항 증폭 4 → (25 − 25)/25 = 0. 좀비가 때려도 체력 그대로.
/// (mobbot 비교: 정품은 status 2 만 12번·체력 20 그대로, isrv 는 3씩 깎여 죽었다)
#[test]
fn mobcmp_resistance5_blocks_zombie_hits() {
    let mut srv = test_server("mobcmp-resist", 2);
    let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
    crate::potion::add(&mut srv, pi, crate::potion::Effect { id: 11, amp: 4, dur: 20000, ambient: false, particles: false });
    let _z = mobmod::summon(&mut srv, Kind::Zombie, 2.5, 4.0, 0.5);
    let mut hurt = 0;
    for _ in 0..200 {
        let h = srv.players[pi].hurt_time;
        tick(&mut srv);
        if srv.players[pi].hurt_time > h {
            hurt += 1;
        }
    }
    eprintln!("[수치] 저항 V 좀비 10초: 맞음 {hurt}번, 체력 {}", srv.players[pi].health);
    assert!(hurt > 0, "좀비가 때리기는 해야 한다");
    assert_eq!(srv.players[pi].health, 20.0);
}

/// 원인: 네더 틱(dim::with_dim, 거기 플레이어 없음)의 potion::tick 이 「나간 사람 정리」로 겉세계 사람 효과를 지웠다.
#[test]
fn mobcmp_other_dim_tick_keeps_overworld_effects() {
    let mut srv = test_server("mobcmp-dimfx", 2);
    let dir = crate::scratch().join(format!("mobcmp-dimfx-{}", std::process::id()));
    crate::dim::open_others(&mut srv, &dir, 0);
    // test_server 의 세계는 dim 1 로 만들어진다 — 겹치는 엔드 칸은 빼고 네더만 둔다
    let here = srv.world.dim;
    srv.dims.parked.retain(|s| s.world.dim != here);
    assert!(crate::dim::has_dim(&srv, -1));
    let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
    let eid = srv.players[pi].eid;
    crate::potion::add(&mut srv, pi, crate::potion::Effect { id: 11, amp: 4, dur: 20000, ambient: false, particles: false });
    let n = crate::dim::with_dim(&mut srv, -1, |s| {
        crate::potion::tick(s);
        s.players.len()
    });
    assert_eq!(n, 0, "네더에는 사람이 없다");
    assert_eq!(crate::potion::amplifier(eid, 11), Some(4), "네더 틱 뒤에도 저항이 남아야 한다");
    // 정말 나간 사람은 지운다
    srv.players.clear();
    crate::potion::tick(&mut srv);
    assert_eq!(crate::potion::amplifier(eid, 11), None);
}
