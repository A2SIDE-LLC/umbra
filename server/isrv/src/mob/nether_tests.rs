//! 네더 몹 단위 시험: 소켓 없는 평지 서버 (server::test_server) 에서 몹·화염구 틱을 직접 돌린다.
//! 수치는 [수치] 줄로 찍는다 (`cargo test --release --lib nether -- --nocapture`).

use super::*;
use crate::mob::living::{self, Source};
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

fn nether_server(tag: &str) -> Server {
    let mut srv = test_server(tag, 2);
    srv.world.dim = -1;
    srv
}

fn mob_of(srv: &Server, eid: i32) -> Option<&Mob> {
    srv.mobs.list.iter().find(|m| m.eid == eid)
}

fn tick(srv: &mut Server) {
    srv.tick += 1;
    for p in srv.players.iter_mut() {
        if p.hurt_time > 0 {
            p.hurt_time -= 1;
        }
    }
    mobmod::tick(srv);
    crate::fireball::tick(srv);
}

fn anger(m: &Mob) -> i32 {
    match m.x {
        Extra::Nether(NExtra::PigZombie { anger, .. }) => anger,
        _ => -1,
    }
}

#[test]
fn pigzombie_group_anger_and_gold_sword() {
    let mut srv = nether_server("pigman");
    let k = add_player(&mut srv, 0.5, 4.0, 0.5);
    let pe = srv.players[k].eid;
    let ids: Vec<i32> = (0..3).map(|n| mobmod::summon(&mut srv, Kind::PigZombie, 4.5 + n as f64, 4.0, 4.5)).collect();
    for &e in &ids {
        let m = mob_of(&srv, e).unwrap();
        assert_eq!(m.equipment[0].as_ref().map(|i| i.id), Some(283), "vw.a(ok) 금칼");
        assert_eq!(anger(m), 0, "처음엔 안 화남");
    }
    // 아무도 안 때리면 플레이어를 노리지 않는다 (vw.a: 화났을 때만 가장 가까운 플레이어)
    for _ in 0..40 {
        tick(&mut srv);
    }
    assert!(ids.iter().all(|&e| mob_of(&srv, e).unwrap().attack_target.is_none()), "안 화난 피그맨은 가만");
    // 하나를 때린다 → 그놈 화남 (400 + rand(400)), 도움 요청으로 다른 놈도 화남 (vw.b)
    assert!(living::hurt_mob(&mut srv, ids[0], 1.0, Source::Player { eid: pe }, Some(crate::mob::phys::DVec3::new(0.5, 4.0, 0.5)), None));
    let a0 = anger(mob_of(&srv, ids[0]).unwrap());
    assert!((400..800).contains(&a0), "분노 {a0}");
    for _ in 0..60 {
        tick(&mut srv);
        if ids.iter().all(|&e| anger(mob_of(&srv, e).unwrap()) > 300 && mob_of(&srv, e).unwrap().attack_target == Some(pe)) {
            break;
        }
    }
    let angers: Vec<i32> = ids.iter().map(|&e| anger(mob_of(&srv, e).unwrap())).collect();
    let targets: Vec<Option<i32>> = ids.iter().map(|&e| mob_of(&srv, e).unwrap().attack_target).collect();
    eprintln!("[수치] 피그맨 분노 {angers:?}, 노림 {targets:?}");
    assert!(angers.iter().all(|&a| a > 300), "무리 전부 화남 {angers:?}");
    assert!(targets.iter().all(|&t| t == Some(pe)), "무리 전부 플레이어 노림 {targets:?}");
    // 화나면 속도 덤 (vw.E: 공격 속도 덤 수정치 +0.05, 0.23 → 0.28, 아기 빼고)
    tick(&mut srv);
    let m0 = mob_of(&srv, ids[0]).unwrap();
    assert!((m0.attrs.speed - 0.28000000417232513).abs() < 1e-12, "때린 피그맨 속도 {}", m0.attrs.speed);
    // 도우러 온 무리는 작업 차례(3틱)가 돌아야 화난다 → 그 뒤엔 셋 다 0.28
    for _ in 0..100 {
        if ids.iter().all(|&e| mob_of(&srv, e).unwrap().attrs.speed > 0.27) {
            break;
        }
        tick(&mut srv);
    }
    let speeds: Vec<f64> = ids.iter().map(|&e| mob_of(&srv, e).unwrap().attrs.speed).collect();
    eprintln!("[수치] 화난 피그맨 속도 {speeds:?}");
    assert!(speeds.iter().all(|s| (s - 0.28000000417232513).abs() < 1e-12), "무리 전부 속도 덤 {speeds:?}");
    // 저장 → 다시 읽기: Anger 유지
    let m = mob_of(&srv, ids[1]).unwrap();
    let t = crate::mob::store::write(m);
    let back = crate::mob::store::read(&t, 5).unwrap();
    assert_eq!(back.kind, Kind::PigZombie);
    assert!(anger(&back) > 300, "Anger NBT {}", anger(&back));
    let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-pigman-{}", std::process::id())));
}

#[test]
fn wither_skeletons_in_nether() {
    let mut srv = nether_server("wskel");
    let mut wither = 0;
    let n = 100;
    let mut first = None;
    for k in 0..n {
        let e = mobmod::summon(&mut srv, Kind::Skeleton, (k % 10) as f64 * 3.0 - 15.0, 4.0, (k / 10) as f64 * 3.0 - 15.0);
        let m = mob_of(&srv, e).unwrap();
        if matches!(m.x, Extra::Skeleton { kind: crate::mob::SkeletonKind::Wither, .. }) {
            wither += 1;
            assert_eq!(m.equipment[0].as_ref().map(|i| i.id), Some(272), "돌칼");
            assert!((m.b.width - 0.72).abs() < 1e-6 && (m.b.height - 2.535).abs() < 1e-6, "크기 {} {}", m.b.width, m.b.height);
            assert!(m.tasks.entries.iter().any(|t| matches!(t.task, super::super::ai::Task::Melee { .. })), "근접 작업");
            assert!(fire_immune(m));
            first.get_or_insert(e);
        } else {
            assert_eq!(m.equipment[0].as_ref().map(|i| i.id), Some(261), "활");
        }
    }
    eprintln!("[수치] 네더 스켈레톤 {n}마리 중 위더 {wither} (정품 기대 4/5)");
    assert!((65..=95).contains(&wither), "위더 비율 {wither}");
    // 위더 스켈레톤이 때리면 위더 효과 (pe.v = 20, 200틱)
    let w = first.unwrap();
    for m in srv.mobs.list.iter_mut().filter(|m| m.eid != w) {
        m.removed = true;
    }
    tick(&mut srv);
    let (wx, wz) = { let m = mob_of(&srv, w).unwrap(); (m.b.pos.x, m.b.pos.z) };
    let k = add_player(&mut srv, wx + 1.2, 4.0, wz);
    let mut hit = false;
    for _ in 0..300 {
        srv.players[k].x = wx + 1.2;
        srv.players[k].z = wz;
        tick(&mut srv);
        if srv.players[k].health < 20.0 {
            hit = true;
            break;
        }
    }
    let lost = 20.0 - srv.players[k].health;
    let eff = crate::potion::active(&srv, k);
    eprintln!("[수치] 위더 스켈레톤 한 대 {lost}, 효과 {:?}", eff.iter().map(|e| (e.id, e.dur)).collect::<Vec<_>>());
    assert!(hit, "위더 스켈레톤이 때림");
    assert!(eff.iter().any(|e| e.id == 20 && e.dur > 190), "위더 효과");
    // 오버월드에서는 그냥 스켈레톤 (활)
    srv.world.dim = 0;
    let e = mobmod::summon(&mut srv, Kind::Skeleton, 0.5, 4.0, 0.5);
    assert!(matches!(mob_of(&srv, e).unwrap().x, Extra::Skeleton { kind: crate::mob::SkeletonKind::Normal, .. }));
}

#[test]
fn magma_cube_attack_fire_and_split() {
    let mut srv = nether_server("magma");
    let e = mobmod::summon(&mut srv, Kind::LavaSlime, 0.5, 4.0, 0.5);
    {
        let m = srv.mobs.list.iter_mut().find(|m| m.eid == e).unwrap();
        m.set_slime_size(2);
        m.health = m.attrs.max_health as f32;
        m.fire = 100;
    }
    tick(&mut srv);
    let m = mob_of(&srv, e).unwrap();
    assert_eq!(m.health, 4.0, "불 피해 없음 (ab 불 면역)");
    assert_eq!(m.fire, 96, "불 시간 4 씩 (pk.K)");
    assert_eq!(magma::attack(m), Some(4.0), "공격 = 크기 + 2");
    assert_eq!(armor_value_of(m), 6, "갑옷 = 크기 × 3");
    assert_eq!(magma::lava_jump(m), Some((0.22f32 + 2.0 * 0.05) as f64));
    // 슬라임 크기 1 은 못 때리지만 마그마 큐브는 1 도 때린다
    let mut small = Mob::new(Kind::LavaSlime, 0.0, 4.0, 0.0, 1);
    small.set_slime_size(1);
    assert_eq!(magma::attack(&small), Some(3.0));
    let mut slime = Mob::new(Kind::Slime, 0.0, 4.0, 0.0, 1);
    slime.set_slime_size(1);
    assert_eq!(magma::attack(&slime), None);
    // 닿으면 때림 (wb.d(wn) → 피해 = cj)
    let k = add_player(&mut srv, 0.5, 4.0, 0.5);
    let mut lost = 0.0;
    for _ in 0..40 {
        let (x, z) = { let m = mob_of(&srv, e).unwrap(); (m.b.pos.x, m.b.pos.z) };
        srv.players[k].x = x + 0.3;
        srv.players[k].z = z;
        tick(&mut srv);
        lost = 20.0 - srv.players[k].health;
        if lost > 0.0 {
            break;
        }
    }
    eprintln!("[수치] 마그마 큐브 (크기 2) 닿기 피해 {lost}");
    assert_eq!(lost, 4.0);
    // 죽으면 크기 1 마그마 큐브로 갈라짐 (wb.J), 크기 > 1 이라 마그마 크림 rand(4)-2 (+약탈)
    let pe = srv.players[k].eid;
    assert!(living::hurt_mob(&mut srv, e, 100.0, Source::Player { eid: pe }, None, None));
    for _ in 0..21 {
        tick(&mut srv);
    }
    let kids: Vec<&Mob> = srv.mobs.list.iter().filter(|m| m.kind == Kind::LavaSlime && m.eid != e && !m.removed).collect();
    eprintln!("[수치] 갈라진 마그마 큐브 {}마리, 크기 {:?}", kids.len(), kids.iter().map(|m| m.slime_size()).collect::<Vec<_>>());
    assert!((2..=4).contains(&kids.len()), "갈라짐 {}", kids.len());
    assert!(kids.iter().all(|m| m.slime_size() == 1));
}

fn armor_value_of(m: &Mob) -> i32 {
    super::super::living::armor_value_pub(m)
}

#[test]
fn blaze_fires_three_small_fireballs() {
    let mut srv = nether_server("blaze");
    let k = add_player(&mut srv, 0.5, 4.0, 10.5);
    let pe = srv.players[k].eid;
    let b = mobmod::summon(&mut srv, Kind::Blaze, 0.5, 4.0, 0.5);
    {
        let m = srv.mobs.list.iter_mut().find(|m| m.eid == b).unwrap();
        m.attack_target = Some(pe);
    }
    let mut shots: Vec<(u64, i32)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut charged_at = None;
    for _ in 0..200 {
        srv.players[k].health = 20.0;
        tick(&mut srv);
        if let Some(m) = mob_of(&srv, b) {
            if charged_at.is_none() && matches!(m.x, Extra::Nether(NExtra::Blaze { charged: true, .. })) {
                charged_at = Some(srv.tick);
            }
        }
        for f in &srv.dims.here.fireballs {
            if seen.insert(f.eid) {
                assert!(f.small, "블레이즈는 작은 화염구");
                assert_eq!(f.shooter, Some(b));
                shots.push((srv.tick, f.eid));
            }
        }
    }
    let ticks: Vec<u64> = shots.iter().map(|s| s.0).collect();
    eprintln!("[수치] 블레이즈 불 붙음 {charged_at:?}, 화염구 틱 {ticks:?}");
    assert!(ticks.len() >= 3, "화염구 3발 {ticks:?}");
    // vl.a.e: 붙고 60틱 뒤 첫 발, 6틱 간격으로 3발, 그다음 100틱 쉼
    assert_eq!(ticks[1] - ticks[0], 6);
    assert_eq!(ticks[2] - ticks[1], 6);
    if ticks.len() >= 4 {
        assert!(ticks[3] - ticks[2] >= 100, "쉼 {}", ticks[3] - ticks[2]);
    }
    if let Some(c) = charged_at {
        assert_eq!(ticks[0] - c, 60, "붙고 60틱 뒤");
    }
}

#[test]
fn ghast_fireball_and_deflect_kills_ghast() {
    let mut srv = nether_server("ghast");
    let k = add_player(&mut srv, 0.5, 4.0, 0.5);
    let pe = srv.players[k].eid;
    let g = mobmod::summon(&mut srv, Kind::Ghast, 0.5, 8.0, 20.5);
    // 날기 대신 제자리 (vr 움직임 도우미) — 시야 확인은 그대로
    let mut first = None;
    for t in 0..200 {
        srv.players[k].health = 20.0;
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == g) {
            m.place(0.5, 8.0, 20.5, m.yaw, m.pitch);
            m.b.vel = crate::mob::phys::DVec3::ZERO;
        }
        tick(&mut srv);
        if let Some(f) = srv.dims.here.fireballs.first() {
            first = Some((t, f.eid, f.x, f.y, f.z, f.ax, f.ay, f.az, f.power));
            break;
        }
    }
    let (t, fe, fx, fy, fz, ax, ay, az, power) = first.expect("가스트 화염구");
    eprintln!("[수치] 가스트 첫 화염구 {t}틱, 자리 ({fx:.2},{fy:.2},{fz:.2}), 가속 ({ax:.4},{ay:.4},{az:.4}), 힘 {power}");
    assert!(!srv.dims.here.fireballs[0].small);
    assert_eq!(power, 1);
    assert!(az < 0.0, "플레이어 (−z) 쪽으로");
    assert!(((ax * ax + ay * ay + az * az).sqrt() - 0.1).abs() < 1e-6, "가속 크기 0.1");
    // 화염구가 몇 틱 날아오게 둔 뒤 플레이어가 가스트를 보고 친다 (ws.a(ow, float))
    for _ in 0..5 {
        tick(&mut srv);
    }
    let gm = mob_of(&srv, g).unwrap();
    let (dx, dy, dz) = (gm.b.pos.x - srv.players[k].x, gm.b.pos.y + 2.0 - (srv.players[k].y + 1.62), gm.b.pos.z - srv.players[k].z);
    srv.players[k].yaw = (-dx.atan2(dz)).to_degrees() as f32;
    srv.players[k].pitch = (-(dy).atan2((dx * dx + dz * dz).sqrt())).to_degrees() as f32;
    assert!(crate::fireball::use_entity(&mut srv, k, fe, 1));
    let f = srv.dims.here.fireballs.iter().find(|f| f.eid == fe).unwrap();
    assert_eq!(f.shooter, Some(pe));
    assert!(f.az > 0.0, "되받아쳐 가스트 쪽으로 {:?}", (f.ax, f.ay, f.az));
    let mut dead_at = None;
    for t in 0..80 {
        srv.players[k].health = 20.0;
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == g) {
            m.place(0.5, 8.0, 20.5, m.yaw, m.pitch);
            m.b.vel = crate::mob::phys::DVec3::ZERO;
        }
        tick(&mut srv);
        if mob_of(&srv, g).is_none_or(|m| m.health <= 0.0) {
            dead_at = Some(t);
            break;
        }
    }
    eprintln!("[수치] 되받아친 화염구가 가스트를 {dead_at:?}틱 만에 죽임");
    assert!(dead_at.is_some(), "플레이어가 되받아친 화염구 = 1000 피해 (vr.a)");
}
