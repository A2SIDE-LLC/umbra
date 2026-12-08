//! tg VillageSiege 시험 — 평지 서버, 소켓 없는 플레이어
use super::*;
use crate::server::{test_server, Server};

fn add_player(srv: &mut Server, x: f64, y: f64, z: f64) {
    let (conn, rx) = crate::conn::Conn::test();
    std::mem::forget(rx);
    let eid = 1000 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, format!("p{}", srv.players.len()), eid as u128, conn);
    p.joined = true;
    p.x = x;
    p.y = y;
    p.z = z;
    srv.players.push(p);
}

fn night(srv: &mut Server, day: i64) {
    // test_server 는 차원 1(엔드 해 각도 0) 이라 겉세계로
    srv.world.dim = 0;
    srv.level.data.set("DayTime", crate::nbt::Tag::Long(day));
    srv.dims.here.weather.sky_sub = 11;
}

fn zombies(srv: &Server) -> Vec<&Mob> {
    srv.mobs.list.iter().filter(|m| m.kind == Kind::Zombie).collect()
}

/// 습격 밤이 될 때까지 씨앗을 바꿔 가며: 첫 rand(10) == 0 인 경우만 1
fn siege_night(tag: &str) -> Server {
    for k in 0..200u64 {
        let mut srv = test_server(&format!("{tag}{k}"), 2);
        srv.mobs.rng = Some(crate::mob::rand::JRand::new(k as i64));
        srv.mobs.no_natural = true;
        night(&mut srv, 18000);
        crate::village::get(&mut srv).siege.state = 0;
        tick(&mut srv);
        if crate::village::get(&mut srv).siege.state == 1 {
            return srv;
        }
    }
    panic!("200 씨앗 안에 습격 밤이 없음");
}

#[test]
fn day_resets_and_angle_window() {
    let mut srv = test_server("siege-day", 2);
    srv.dims.here.weather.sky_sub = 0;
    tick(&mut srv);
    assert_eq!(crate::village::get(&mut srv).siege.state, 0);
    // 해 각도 0.5..0.501 밖이면 그대로 0
    night(&mut srv, 14000);
    tick(&mut srv);
    assert_eq!(crate::village::get(&mut srv).siege.state, 0);
    // 처음(−1)인 밤은 아무것도 안 한다 (낮을 한 번 지나야 0)
    let mut srv = test_server("siege-first", 2);
    night(&mut srv, 18000);
    tick(&mut srv);
    assert_eq!(crate::village::get(&mut srv).siege.state, -1);
}

#[test]
fn twenty_zombies_every_three_ticks() {
    let mut srv = siege_night("siege-run");
    // 아직 마을 없음: 설정 실패 → 상태 1 유지, 좀비 없음
    assert!(zombies(&srv).is_empty());
    let id = crate::village::test_village(&mut srv, (8, 4, 8), 40, 10, 20, 20);
    add_player(&mut srv, 8.5, 4.0, 8.5);
    let mut first = None;
    for t in 0..200 {
        tick(&mut srv);
        let n = zombies(&srv).len();
        if n == 1 && first.is_none() {
            first = Some(t);
        }
    }
    let zs = zombies(&srv);
    assert!(first.is_some(), "좀비가 안 나옴");
    // 자리가 막히면 그 차례는 건너뛰므로 20 이하, 모두 마을 안 정수 자리·주민 좀비 아님·집 = 마을
    assert!(zs.len() <= 20 && zs.len() >= 15, "{}", zs.len());
    assert_eq!(crate::village::get(&mut srv).siege.state, 2);
    let v = crate::village::get(&mut srv).list.iter().find(|v| v.id == id).unwrap().clone();
    for z in zombies(&srv) {
        let p = z.b.pos;
        assert_eq!((p.x.fract(), p.z.fract()), (0.0, 0.0));
        assert!(v.contains((p.x as i32, p.y as i32, p.z as i32)));
        assert!(matches!(z.x, Extra::Zombie { kind: crate::mob::ZombieKind::Plain, .. }));
        assert_eq!(z.home, Some(((8, 4, 8), 40.0)));
    }
}

#[test]
fn small_village_or_spectator_no_siege() {
    for (doors, pop, since, mode) in [(9, 20, 20, 0), (10, 19, 20, 0), (10, 20, 19, 0), (10, 20, 20, 3)] {
        let mut srv = siege_night(&format!("siege-no{doors}{pop}{since}{mode}-"));
        crate::village::test_village(&mut srv, (8, 4, 8), 40, doors, pop, since);
        add_player(&mut srv, 8.5, 4.0, 8.5);
        srv.players[0].mode = mode;
        for _ in 0..100 {
            tick(&mut srv);
        }
        assert!(zombies(&srv).is_empty(), "{doors} {pop} {since} {mode}");
        assert_eq!(crate::village::get(&mut srv).siege.state, 1);
    }
}
