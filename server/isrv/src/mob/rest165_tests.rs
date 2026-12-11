//! ---- rest165 ---- 1.16.5 땅 몹 AI·근접공격 시험. `cargo test --release -p mc189-isrv --lib rest165`
//! 장면 = tools/ai165/run.sh land 와 같다: 돌판 41×41(y3), 밤, 소·좀비, 플레이어는 위 y 30 (창작).

use super::*;
use crate::mob::{self as mobmod, Kind};
use crate::server::{test_server, Server};
use crate::ver::{set_current, SrvVer};

fn srv(tag: &str, v: SrvVer) -> Server {
    set_current(v);
    super::m16::school::clear();
    let mut s = test_server(tag, 2);
    s.props.ver = v;
    // test_server 는 엔드(dim 1)로 만든다 — 엔드는 늘 「낮」(sky_sub 0) 이라 밤 장면이 안 됨
    s.world.dim = 0;
    s
}

fn add_player(srv: &mut Server, x: f64, y: f64, z: f64, mode: i32) -> i32 {
    let (conn, rx) = crate::conn::Conn::test();
    std::mem::forget(rx);
    let eid = 1 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
    p.joined = true;
    p.x = x;
    p.y = y;
    p.z = z;
    p.mode = mode;
    srv.players.push(p);
    eid
}

fn tick(srv: &mut Server) {
    srv.tick += 1;
    mobmod::tick(srv);
}

fn fill(srv: &mut Server, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, st: u16) {
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                srv.world.set(x, y, z, st);
            }
        }
    }
}

/// run.sh land: 돌판 + 밤 + 소 6 · 좀비 6
fn land(tag: &str, v: SrvVer) -> (Server, Vec<i32>, Vec<i32>) {
    let mut s = srv(tag, v);
    fill(&mut s, -24, 0, -24, 24, 3, 24, 1 << 4);
    fill(&mut s, -24, 4, -24, 24, 40, 24, 0);
    s.level.set_time(18000, 18000);
    add_player(&mut s, 0.5, 30.0, 0.5, 1);
    let mut put = |s: &mut Server, k: Kind, l: &[(f64, f64)]| -> Vec<i32> {
        l.iter()
            .map(|&(x, z)| {
                let e = mobmod::summon(s, k, x + 0.5, 4.0, z + 0.5);
                s.mobs.list.iter_mut().find(|m| m.eid == e).unwrap().persistent = true;
                e
            })
            .collect()
    };
    let z = put(&mut s, Kind::Zombie, &[(-6.0, -6.0), (6.0, 6.0), (-12.0, 0.0), (12.0, 0.0), (0.0, -12.0), (0.0, 12.0)]);
    let c = put(&mut s, Kind::Cow, &[(-6.0, 6.0), (6.0, -6.0), (0.0, 9.0), (-14.0, -14.0), (14.0, 14.0), (-14.0, 14.0)]);
    (s, z, c)
}

/// 몹마다 1 초(20 틱) 칸으로 0.2 칸 넘게 움직인 비율 (traj.py 잣대) 의 평균
fn moved(s: &mut Server, eids: &[i32], secs: usize) -> f64 {
    let pos = |s: &Server, e: i32| s.mobs.list.iter().find(|m| m.eid == e).map(|m| m.b.pos);
    let mut prev: Vec<_> = eids.iter().map(|&e| pos(s, e)).collect();
    let mut n = 0usize;
    for _ in 0..secs {
        for _ in 0..20 {
            tick(s);
        }
        for (i, &e) in eids.iter().enumerate() {
            let p = pos(s, e);
            if let (Some(a), Some(b)) = (prev[i], p) {
                if dist_sq(a, b).sqrt() > 0.2 {
                    n += 1;
                }
            }
            prev[i] = p;
        }
    }
    n as f64 / (secs * eids.len()) as f64
}

/// 1.16 GoalSelector(avw.b)는 매 틱 — 1.16 월드의 소·좀비는 1.8 월드(3 틱마다)보다 훨씬 자주 돈다.
/// 정품 1.16.5 측정(ai165 m9): 소 48% · 좀비 43~47% / 고치기 전 isrv 소 22% · 좀비 19%
#[test]
fn rest165_land_mobs_stroll_like_116() {
    let (mut s, z, c) = land("rest165land16", SrvVer::V1_16_5);
    for _ in 0..40 {
        tick(&mut s);
    }
    let all: Vec<i32> = z.iter().chain(c.iter()).copied().collect();
    let r16 = moved(&mut s, &all, 120);
    let (mut s8, z8, c8) = land("rest165land8", SrvVer::V1_8_9);
    for _ in 0..40 {
        tick(&mut s8);
    }
    let all8: Vec<i32> = z8.iter().chain(c8.iter()).copied().collect();
    let r8 = moved(&mut s8, &all8, 120);
    eprintln!("[rest165] 땅 몹 움직인 비율 1.16 {r16:.2} · 1.8 {r8:.2}");
    assert!(r16 >= 0.33, "1.16 땅 몹이 정품처럼 자주 돌아야 (정품 0.43~0.48): {r16:.2}");
    assert!(r8 < r16, "1.8 월드는 그대로 3 틱마다 (덜 돎): 1.8 {r8:.2} · 1.16 {r16:.2}");
    set_current(SrvVer::V1_8_9);
}

/// 1.16 bej: FloatGoal 없음 · axm 하나(종류 거르기 없음) · 마을 지나기 밤만 / 1.8 we 는 그대로 (수영 0 · 근접 셋)
#[test]
fn rest165_zombie_goals_116_vs_18() {
    let (s, z, _) = land("rest165zg16", SrvVer::V1_16_5);
    let m = s.mobs.list.iter().find(|m| m.eid == z[0]).unwrap();
    assert!(!m.tasks.entries.iter().any(|e| matches!(e.task, ai::Task::Swim)), "1.16 좀비는 FloatGoal 없음");
    assert_eq!(m.tasks.entries.iter().filter(|e| matches!(e.task, ai::Task::Melee { .. })).count(), 1);
    assert!(m.tasks.entries.iter().any(|e| e.pri == 2 && matches!(e.task, ai::Task::Melee { only: None, .. })));
    assert!(!m.nav.flags.can_swim);
    let (s8, z8, _) = land("rest165zg8", SrvVer::V1_8_9);
    let m = s8.mobs.list.iter().find(|m| m.eid == z8[0]).unwrap();
    assert!(m.tasks.entries.iter().any(|e| e.pri == 0 && matches!(e.task, ai::Task::Swim)));
    assert_eq!(m.tasks.entries.iter().filter(|e| matches!(e.task, ai::Task::Melee { .. })).count(), 3);
    set_current(SrvVer::V1_8_9);
}

/// 1.16 awf/axm: 생존 플레이어 옆 좀비 — 20 틱마다 친다,
/// 5 틱 뒤 쿨다운이 10 아래면 팔 들기(aggressive), 20 틱마다 한 번.
#[test]
fn rest165_zombie_melee16_swing_and_arms() {
    let mut s = srv("rest165melee", SrvVer::V1_16_5);
    fill(&mut s, -10, 0, -10, 10, 3, 10, 1 << 4);
    fill(&mut s, -10, 4, -10, 10, 20, 10, 0);
    s.level.set_time(18000, 18000);
    let p = add_player(&mut s, 0.5, 4.0, 0.5, 0);
    let e = mobmod::summon(&mut s, Kind::Zombie, 2.5, 4.0, 0.5);
    {
        let m = s.mobs.list.iter_mut().find(|m| m.eid == e).unwrap();
        m.persistent = true;
        m.equipment = Default::default();
    }
    let mut hits = Vec::new();
    let mut aggro = Vec::new();
    for t in 0..120 {
        // 플레이어는 맞아도 안 죽게 (맞으면 체력이 20 아래로)
        if let Some(pl) = s.players.iter_mut().find(|q| q.eid == p) {
            pl.health = 20.0;
            // 시험은 플레이어 틱이 안 돌아 맞은 뒤 무적 틱(hurt_time)이 안 줄어든다 — 매 틱 비움
            pl.hurt_time = 0;
            pl.last_damage = 0.0;
        }
        tick(&mut s);
        if s.players.iter().find(|q| q.eid == p).is_some_and(|q| q.health < 20.0) {
            hits.push(t);
        }
        let m = s.mobs.list.iter().find(|m| m.eid == e).unwrap();
        aggro.push(m.aggressive);
    }
    eprintln!("[rest165] 친 틱 {hits:?}");
    assert!(hits.len() >= 3, "20 틱마다 휘둘러야: {hits:?}");
    // 붙어 있으면 길이 끝나 목표가 멈췄다가 awf.a 20 틱 간격 검사로 다시 시작(쿨다운 0 → 바로 침) — 그래서 13..=20
    for w in hits.windows(2) {
        assert!((13..=20).contains(&(w[1] - w[0])), "1.16 awf: 20 틱 쿨다운 또는 다시 시작: {hits:?}");
    }
    assert!(aggro.iter().any(|&a| a), "axm: 팔을 들어야");
    assert!(aggro.iter().any(|&a| !a), "axm: 쿨다운 절반 위에선 내림");
    set_current(SrvVer::V1_8_9);
}

/// 좀비 setAggressive: 서버 안 30 → 1.12 팔 14 → 1.16 깃발 14 의 0x04
#[test]
fn rest165_zombie_aggressive_meta_to_116() {
    use crate::v1122::meta::{convert as c12, Kind as K12, V12, V8};
    use crate::v1165::meta::{convert, K16, M12};
    let v = c12(K12::Mob(54), 54, &[(30, V8::Byte(1))]);
    assert_eq!(v, vec![(14, V12::Bool(true))]);
    assert_eq!(convert(K16::Mob(54), &[(14, M12::Bool(true))]).unwrap(), vec![14, 0, 0x04, 255]);
    assert_eq!(convert(K16::Mob(200), &[(30, M12::Byte(1))]).unwrap(), vec![14, 0, 0x04, 255]);
}

/// 드라운드 메타 30(공격 중)은 m.aggressive 하나만 — 대상이 있어도 aggressive 가 거짓이면 0 (m16::write_meta 가 「대상 있음」으로 덮던 것, 실측 팔듦 94% ↔ 정품 38%)
#[test]
fn rest165_drowned_meta30_follows_aggressive() {
    let mut s = srv("rest165meta30", SrvVer::V1_16_5);
    let e = mobmod::summon(&mut s, Kind::M16(super::m16::N16::Drowned), 0.5, 5.0, 0.5);
    let m = s.mobs.list.iter_mut().find(|m| m.eid == e).unwrap();
    m.attack_target = Some(12345);
    for on in [false, true] {
        m.aggressive = on;
        let mut o = crate::proto::Out::id(0);
        track::write_meta(&mut o, m);
        let v = crate::v1122::meta::read_189(&mut crate::proto::Buf::new(&o.0[1..])).unwrap();
        let w: Vec<_> = v.iter().filter(|(i, _)| *i == 30).collect();
        assert_eq!(w.len(), 1, "30 은 한 번만: {w:?}");
        assert_eq!(format!("{:?}", w[0].1), format!("{:?}", crate::v1122::meta::V8::Byte(on as i8)));
    }
}

/// bde.f 드라운드 삼지창 (awv 1.0, 40, 10): 사거리 10 밖(14칸)이어도 보이면 던진다(awv.e 는 거리 검사 없음 — 1.8 rw 는 있음),
/// 도는 동안 setAggressive(true) (bde.f.c).
#[test]
fn rest165_drowned_trident_awv() {
    let mut s = srv("rest165trident", SrvVer::V1_16_5);
    fill(&mut s, -20, 0, -20, 20, 3, 20, 1 << 4);
    fill(&mut s, -20, 4, -20, 20, 20, 20, 0);
    s.level.set_time(18000, 18000);
    crate::bow::tests_clear();
    let p = add_player(&mut s, 0.5, 4.0, 0.5, 0);
    let e = mobmod::summon(&mut s, Kind::M16(super::m16::N16::Drowned), 14.5, 4.0, 0.5);
    let tid = crate::flat::item_named("trident").expect("삼지창").id as i16;
    {
        let m = s.mobs.list.iter_mut().find(|m| m.eid == e).unwrap();
        m.persistent = true;
        m.equipment = Default::default();
        m.equipment[0] = Some(crate::proto::Item::new(tid, 1, 0));
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut aggr = 0;
    let mut far_throw = false;
    for _ in 0..200 {
        if let Some(pl) = s.players.iter_mut().find(|q| q.eid == p) {
            pl.health = 20.0;
            pl.hurt_time = 0;
        }
        tick(&mut s);
        let m = s.mobs.list.iter().find(|m| m.eid == e).unwrap();
        let d = ((m.b.pos.x - 0.5).powi(2) + (m.b.pos.z - 0.5).powi(2)).sqrt();
        let running = m.tasks.exec.iter().any(|&k| matches!(m.tasks.entries[k].task, ai::Task::Arrow { .. }));
        if running && m.aggressive {
            aggr += 1;
        }
        for (eid, ..) in crate::bow::arrows_brief() {
            if seen.insert(eid) && d > 10.0 {
                far_throw = true;
            }
        }
    }
    eprintln!("[rest165] 삼지창 {} 개 · 사거리 밖 {far_throw} · 공격 중 {aggr} 틱", seen.len());
    assert!(!seen.is_empty(), "삼지창을 던져야");
    assert!(aggr > 0, "awv 도는 동안 aggressive");
}

/// bde.b GoToBeach: 밤, 바다 높이(63) − 3 위 물속 드라운드는 위 두 칸이 빈 뭍 칸(awj 찾기 8 · 세로 2)을 골라 그쪽으로 간다.
/// 낮이면 안 고른다. (물에서 계단 한 칸 올라서기는 우리 1.8 꼴 땅 길찾기가 못 만들어 물가에서 멈춘다 — rest165 남은 것)
#[test]
fn rest165_drowned_goes_to_beach_at_night() {
    for night in [true, false] {
        let mut s = srv(if night { "rest165beachn" } else { "rest165beachd" }, SrvVer::V1_16_5);
        // 바닥 y59 · 물 y60..62 (바다 63 − 3 위) · 뭍은 x 1..3 계단(윗면 60·61·62) 뒤 평평 (윗면 62)
        fill(&mut s, -12, 40, -8, 12, 59, 8, 1 << 4);
        fill(&mut s, -12, 60, -8, 12, 70, 8, 0);
        fill(&mut s, -12, 60, -8, 0, 62, 8, 9 << 4);
        fill(&mut s, 1, 60, -8, 1, 60, 8, 1 << 4);
        fill(&mut s, 2, 60, -8, 2, 61, 8, 1 << 4);
        fill(&mut s, 3, 60, -8, 12, 62, 8, 1 << 4);
        let t = if night { 18000 } else { 6000 };
        s.level.set_time(t, t);
        let e = mobmod::summon(&mut s, Kind::M16(super::m16::N16::Drowned), -4.5, 60.0, 0.5);
        s.mobs.list.iter_mut().find(|m| m.eid == e).unwrap().persistent = true;
        let mut beach = None;
        for _ in 0..400 {
            tick(&mut s);
            let m = s.mobs.list.iter().find(|m| m.eid == e).unwrap();
            for &i in &m.tasks.exec {
                if let ai::Task::M16(super::m16::T16::Beach(b)) = &m.tasks.entries[i].task {
                    beach = Some(format!("{b:?}"));
                }
            }
        }
        let m = s.mobs.list.iter().find(|m| m.eid == e).unwrap();
        eprintln!("[rest165] 바닷가 밤 {night}: 목표 {beach:?} 자리 ({:.1},{:.1},{:.1})", m.b.pos.x, m.b.pos.y, m.b.pos.z);
        if night {
            let b = beach.expect("밤엔 바닷가 목표가 돌아야");
            assert!(b.contains("target: Some((1, 60, 0))"), "가장 가까운 뭍 칸 (1,60,0): {b}");
            assert!(m.b.pos.x > -1.0, "물가 쪽으로 가야: {:.2}", m.b.pos.x);
        } else {
            assert!(beach.is_none(), "낮엔 안 함");
        }
    }
    set_current(SrvVer::V1_8_9);
}

/// run.sh chase 꼴 — 물속 생존 플레이어를 쫓는 드라운드: 치고, 팔은 늘 들려 있지 않다 (axm: 5 틱 뒤 쿨다운 < 10 일 때만)
#[test]
fn rest165_drowned_chase_hits_and_arms() {
    let mut s = super::ai165_tests::scene("rest165dchase");
    s.players[0].y = 8.0;
    s.players[0].mode = 0;
    let p = s.players[0].eid;
    let e = mobmod::summon(&mut s, Kind::M16(super::m16::N16::Drowned), -3.5, 8.0, 0.5);
    {
        let m = s.mobs.list.iter_mut().find(|m| m.eid == e).unwrap();
        m.persistent = true;
        m.equipment = Default::default();
    }
    let (mut hits, mut up) = (0, 0);
    for _ in 0..400 {
        if let Some(pl) = s.players.iter_mut().find(|q| q.eid == p) {
            pl.health = 20.0;
            // 시험은 플레이어 틱이 안 돌아 맞은 뒤 무적 틱(hurt_time)이 안 줄어든다 — 매 틱 비움
            pl.hurt_time = 0;
            pl.last_damage = 0.0;
        }
        tick(&mut s);
        if s.players.iter().find(|q| q.eid == p).is_some_and(|q| q.health < 20.0) {
            hits += 1;
        }
        let m = s.mobs.list.iter().find(|m| m.eid == e).unwrap();
        up += m.aggressive as i32;
    }
    eprintln!("[rest165] 드라운드 400 틱: 침 {hits} · 팔 든 틱 {up}");
    assert!(hits > 0, "드라운드가 쳐야");
    assert!(up > 0 && up < 300, "팔 든 틱 {up}/400 — 늘 들려 있으면 안 됨");
    set_current(SrvVer::V1_8_9);
}
