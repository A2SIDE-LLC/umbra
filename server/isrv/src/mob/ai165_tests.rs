//! ---- ai165 ---- 1.16.5 물 몹 AI 시험 (버그 #12). `cargo test --release -p mc189-isrv --lib ai165`
//! 장면 = tools/ai165/run.sh water 와 같다: 평지 위 33×11×33 물웅덩이(y 4..14, 둘레 유리) + 돌기둥, 플레이어는 물 위 y 22.

use super::m16::N16;
use super::*;
use crate::mob::{self as mobmod, Kind};
use crate::server::{test_server, Server};
use crate::ver::{set_current, SrvVer};

fn srv16(tag: &str) -> Server {
    set_current(SrvVer::V1_16_5);
    // 무리 표는 스레드 것 — 앞 시험의 eid 가 남지 않게
    super::m16::school::clear();
    let mut s = test_server(tag, 2);
    s.props.ver = SrvVer::V1_16_5;
    s
}

fn add_player(srv: &mut Server, x: f64, y: f64, z: f64) {
    let (conn, rx) = crate::conn::Conn::test();
    std::mem::forget(rx);
    let eid = 1 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
    p.joined = true;
    p.x = x;
    p.y = y;
    p.z = z;
    srv.players.push(p);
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

/// run.sh water 장면: 바닥 y3 아래는 돌, y 4..14 물, 돌기둥 둘·모래 비탈
pub(crate) fn scene(tag: &str) -> Server {
    let mut s = srv16(tag);
    // ---- rest165 ---- run.sh 장면은 오버월드 낮. test_server 는 엔드(dim 1)인데, 1.16 isDay(brx.M)는 고정 시간 차원에서 늘 거짓이라 드라운드가 「밤」으로 움직인다
    s.world.dim = 0;
    fill(&mut s, -20, 0, -20, 20, 3, 20, 1 << 4);
    fill(&mut s, -20, 4, -20, 20, 30, 20, 0);
    // 둘레 유리 (run.sh 와 같음 — 물 몹이 웅덩이 밖으로 못 나감)
    fill(&mut s, -17, 4, -17, 17, 15, 17, 20 << 4);
    fill(&mut s, -16, 4, -16, 16, 15, 16, 0);
    fill(&mut s, -16, 4, -16, 16, 14, 16, 9 << 4);
    fill(&mut s, 4, 4, 4, 7, 12, 7, 1 << 4);
    fill(&mut s, -9, 4, -3, -6, 9, 0, 1 << 4);
    fill(&mut s, -16, 4, 8, -4, 6, 16, 12 << 4);
    add_player(&mut s, 0.5, 22.0, 0.5);
    s
}

/// 몹마다 1초(20틱) 칸으로 0.2칸 넘게 움직인 비율 (traj.py 와 같은 잣대)
pub(crate) fn moved_ratio(s: &mut Server, eids: &[i32], secs: usize, log: bool) -> Vec<f64> {
    let pos = |s: &Server, e: i32| s.mobs.list.iter().find(|m| m.eid == e).map(|m| m.b.pos);
    let mut prev: Vec<_> = eids.iter().map(|&e| pos(s, e)).collect();
    let mut moved = vec![0usize; eids.len()];
    for sec in 0..secs {
        for _ in 0..20 {
            tick(s);
        }
        for (i, &e) in eids.iter().enumerate() {
            let p = pos(s, e);
            if let (Some(a), Some(b)) = (prev[i], p) {
                if dist_sq(a, b).sqrt() > 0.2 {
                    moved[i] += 1;
                }
            }
            if log && (sec % 5 == 0 || secs <= 30) {
                if let Some(m) = s.mobs.list.iter().find(|m| m.eid == e) {
                    let run: Vec<String> = m.tasks.exec.iter().map(|&k| format!("{:?}", m.tasks.entries[k].task).chars().take(40).collect()).collect();
                    let sw = m.mv.active.then(|| (DVec3::new(m.mv.x, m.mv.y, m.mv.z), m.mv.speed));
                    let np = m.nav.path.as_ref().map(|p| (p.index, p.len, p.points.get(p.len.saturating_sub(1)).copied()));
                    eprintln!(
                        "[ai165] t{sec} {:?} e{e} pos ({:.2},{:.2},{:.2}) v ({:.3},{:.3},{:.3}) water {} ground {} air {} fwd {:.3} sp {:.3} age {} mv {:?} nav {} {:?} pitch {:.1} lead {:?} run {:?}",
                        m.kind, m.b.pos.x, m.b.pos.y, m.b.pos.z, m.b.vel.x, m.b.vel.y, m.b.vel.z, m.b.in_water, m.b.on_ground, m.air, m.move_forward, m.ai_speed, m.entity_age, sw.map(|(t, v)| ((t.x * 10.0).round() / 10.0, (t.y * 10.0).round() / 10.0, (t.z * 10.0).round() / 10.0, v)), !m.nav.no_path(), np, m.pitch, super::m16::school::leader(m.eid), run
                    );
                }
            }
            prev[i] = p;
        }
    }
    moved.iter().map(|&n| n as f64 / secs as f64).collect()
}

fn summon_all(s: &mut Server, list: &[(N16, f64, f64, f64)]) -> Vec<i32> {
    list.iter()
        .map(|&(n, x, y, z)| {
            let e = mobmod::summon(s, Kind::M16(n), x, y, z);
            s.mobs.list.iter_mut().find(|m| m.eid == e).unwrap().persistent = true;
            e
        })
        .collect()
}

#[test]
fn ai165_diag_water() {
    let mut s = scene("ai165diag");
    let eids = summon_all(&mut s, &[(N16::Cod, -10.5, 8.0, -10.5), (N16::Salmon, 12.5, 6.0, -12.5), (N16::Dolphin, 8.5, 10.0, -4.5), (N16::Drowned, -8.5, 8.0, -14.5)]);
    let sq = mobmod::summon(&mut s, Kind::Squid, -4.5, 9.0, 4.5);
    let mut all = eids.clone();
    all.push(sq);
    let r = moved_ratio(&mut s, &all, 60, true);
    eprintln!("[ai165] 움직임 비율 {r:?}");
    set_current(SrvVer::V1_8_9);
}

/// /summon … {PersistenceRequired:1b} 는 정품도 finalizeSpawn 을 건너뛰어 숨 0 으로 시작 — 돌고래는 숨 쉬기(avh)로 수면에 가야 한다
#[test]
fn ai165_diag_breath() {
    let mut s = scene("ai165breath");
    let e = summon_all(&mut s, &[(N16::Dolphin, 8.5, 10.0, -4.5)])[0];
    s.mobs.list.iter_mut().find(|m| m.eid == e).unwrap().air = 0;
    let r = moved_ratio(&mut s, &[e], 30, true);
    let m = s.mobs.list.iter().find(|m| m.eid == e).expect("돌고래가 살아 있어야 (숨 쉬러 수면에 감)");
    eprintln!("[ai165] 숨 돌고래 움직임 {r:?} 숨 {} 체력 {}", m.air, m.health);
    assert!(m.air >= 140, "숨을 채웠어야: {}", m.air);
    set_current(SrvVer::V1_8_9);
}

/// 드라운드(대상 없음, 낮) = 땅 길찾기로 바닥을 걷는다 (awt 1.0) — 틱마다 찍어 본다
#[test]
fn ai165_diag_drowned() {
    let mut s = scene("ai165drowned");
    let e = summon_all(&mut s, &[(N16::Drowned, -8.5, 8.0, -12.5)])[0];
    let mut on = 0;
    for t in 0..1200 {
        tick(&mut s);
        let m = s.mobs.list.iter().find(|m| m.eid == e).unwrap();
        if !m.nav.no_path() {
            on += 1;
        }
        if !m.nav.no_path() && on <= 60 {
            let np = m.nav.path.as_ref().map(|p| (p.index, p.len, p.points.get(p.index).copied(), p.points.get(p.len.saturating_sub(1)).copied()));
            eprintln!(
                "[ai165d] t{t} pos ({:.3},{:.3},{:.3}) v ({:.4},{:.4},{:.4}) yaw {:.1} fwd {:.3} mv ({:.2},{:.2},{:.2} {}) ground {} water {} path {:?}",
                m.b.pos.x, m.b.pos.y, m.b.pos.z, m.b.vel.x, m.b.vel.y, m.b.vel.z, m.yaw, m.move_forward, m.mv.x, m.mv.y, m.mv.z, m.mv.active, m.b.on_ground, m.b.in_water, np
            );
        }
    }
    eprintln!("[ai165d] 길 있는 틱 {on}/1200");
    set_current(SrvVer::V1_8_9);
}

fn ctx16<'a>(s: &'a Server, ents: &'a [Ent]) -> Ctx<'a> {
    Ctx { w: &s.world, ents, tick: 0, day_time: 6000, raining: false, difficulty: 2, griefing: true, mob_loot: true, cramming: 0, sky_sub: super::sky_subtracted(6000, 0.0, 0.0) }
}

fn mob_mut(s: &mut Server, e: i32) -> &mut Mob {
    s.mobs.list.iter_mut().find(|m| m.eid == e).unwrap()
}

/// 물 장면 60 초: 물고기·돌고래·오징어가 정품처럼 대부분의 초에 움직인다 (정품 측정 m7: 대구 81% · 연어 81% · 돌고래 94% · 오징어 90%).
/// 고치기 전 isrv 는 대구 12% · 연어 4% · 돌고래 0% (m4)
#[test]
fn ai165_water_mobs_keep_moving() {
    let mut s = scene("ai165move");
    let eids = summon_all(&mut s, &[(N16::Cod, -10.5, 8.0, -10.5), (N16::Salmon, 12.5, 6.0, -12.5), (N16::Dolphin, 8.5, 10.0, -4.5), (N16::TropicalFish, 0.5, 6.0, 12.5)]);
    let sq = mobmod::summon(&mut s, Kind::Squid, -4.5, 9.0, 4.5);
    let mut all = eids.clone();
    all.push(sq);
    let r = moved_ratio(&mut s, &all, 60, false);
    eprintln!("[ai165] 움직임 {r:?}");
    for (i, n) in ["대구", "연어", "돌고래", "열대어", "오징어"].iter().enumerate() {
        assert!(r[i] >= 0.5, "{n} 움직인 초 비율 {} < 0.5", r[i]);
    }
    set_current(SrvVer::V1_8_9);
}

/// avr.a/azy: 상자 8 안 같은 종류는 하나가 대장(c = 무리 크기), 나머지가 따른다 · 대장이 죽으면 따르기 끝
#[test]
fn ai165_school_gathers_same_kind() {
    let mut s = scene("ai165school");
    let cods = summon_all(&mut s, &[(N16::Cod, -10.5, 8.0, -10.5), (N16::Cod, -9.5, 8.0, -10.5), (N16::Cod, -10.5, 9.0, -9.5)]);
    let salmon = summon_all(&mut s, &[(N16::Salmon, -9.5, 9.0, -9.5)])[0];
    let ents: Vec<Ent> = s.mobs.list.iter().map(|m| m.ent()).collect();
    {
        let c = ctx16(&s, &ents);
        let m0 = s.mobs.list.iter().find(|m| m.eid == cods[0]).unwrap();
        super::m16::school::gather(m0, &c);
        let lead: Vec<_> = cods.iter().map(|&e| super::m16::school::leader(e)).collect();
        // 아무도 따를 수 없는 처음엔 부른 물고기가 대장 → 나머지 둘이 따름
        assert_eq!(lead[0], None);
        assert_eq!(lead[1], Some(cods[0]));
        assert_eq!(lead[2], Some(cods[0]));
        assert_eq!(super::m16::school::size(cods[0]), 3);
        assert!(super::m16::school::is_follower(cods[1], &c));
        // 연어는 다른 종류(getClass)라 안 붙음
        assert_eq!(super::m16::school::leader(salmon), None);
    }
    // 대장이 사라지면 따르던 것은 is_follower 거짓
    let ents2: Vec<Ent> = s.mobs.list.iter().filter(|m| m.eid != cods[0]).map(|m| m.ent()).collect();
    let c = ctx16(&s, &ents2);
    assert!(!super::m16::school::is_follower(cods[1], &c));
    super::m16::school::stop_following(cods[1]);
    super::m16::school::stop_following(cods[2]);
    assert_eq!(super::m16::school::size(cods[0]), 1);
    set_current(SrvVer::V1_8_9);
}

/// cxg/cxf 물 길찾기: 돌기둥(4..7, 4..12, 4..7)을 사이에 둔 두 자리 — 길이 돌 칸을 지나지 않고 목표 1 칸 안에서 끝남
#[test]
fn ai165_swim_path_avoids_stone() {
    let mut s = scene("ai165path");
    let e = summon_all(&mut s, &[(N16::Cod, 2.5, 8.0, 5.5)])[0];
    // 한 틱 돌려 물속 판정(canUpdatePath = isInLiquid)을 채움
    tick(&mut s);
    let ents: Vec<Ent> = s.mobs.list.iter().map(|m| m.ent()).collect();
    let k = s.mobs.list.iter().position(|m| m.eid == e).unwrap();
    let mut m = s.mobs.list.remove(k);
    m.nav.path = None;
    m.nav.wn.target = None;
    let c = ctx16(&s, &ents);
    let sp = super::m16::water_spec(&m, &c).expect("물고기는 물 길찾기");
    let p = super::swimnav::create_path(&mut m, &c, sp, (9, 8, 5), 1).expect("길");
    for i in 0..p.len {
        let (x, y, z) = p.points[i];
        assert!(super::swimnav::fluid_water(&c, x, y, z), "길 칸 {:?} 이 물이 아님", (x, y, z));
    }
    // 목표 노드 = floor(9 − 너비/2), floor(8 + 0.5), floor(5 − 너비/2) = (8, 8, 4) — 거기서 맨해튼 1 안
    let last = p.points[p.len - 1];
    assert!((last.0 - 8).abs() + (last.1 - 8).abs() + (last.2 - 4).abs() <= 1, "끝 {last:?}");
    // 곧은 줄(x 2→8)은 7~8 칸 — 기둥을 돌면 더 길다
    assert!(p.len > 8, "기둥을 돌아가야 함 (길이 {})", p.len);
    set_current(SrvVer::V1_8_9);
}

/// 숨 0 돌고래(/summon {…} 은 정품도 finalizeSpawn 을 건너뜀)는 숨 쉬러 수면에 가고, 물 밖에서 baf.m 으로 한 번에 4800 이 된다
#[test]
fn ai165_dolphin_refills_air_at_once() {
    let mut s = scene("ai165air");
    let e = summon_all(&mut s, &[(N16::Dolphin, 0.5, 10.0, -8.5)])[0];
    mob_mut(&mut s, e).air = 0;
    let mut full = false;
    let mut pitched = false;
    for _ in 0..400 {
        tick(&mut s);
        let m = s.mobs.list.iter().find(|m| m.eid == e).expect("돌고래가 살아 있어야");
        full |= m.air == 4800;
        // baf.a 가 기울인 pitch 를 auw 가 0 으로 되돌리지 않음 (예전 isrv 는 매 틱 0)
        pitched |= super::phys::wrap180(m.pitch).abs() > 20.0;
        assert!(m.b.pos.x.abs() < 17.0 && m.b.pos.z.abs() < 17.0, "웅덩이 밖으로 나감 {:?}", m.b.pos);
    }
    assert!(full, "물 밖에서 숨이 4800 이 되어야");
    assert!(pitched, "헤엄치며 pitch 가 기울어야");
    set_current(SrvVer::V1_8_9);
}

/// 1.16 aqm.aiStep 은 |속도| < 0.003 만 버린다 (1.8 은 0.005): 물속 드라운드 걸음(틱당 ~0.0035)이 쌓여야 한다
#[test]
fn ai165_drowned_walks_on_floor() {
    let mut s = scene("ai165walk");
    let e = summon_all(&mut s, &[(N16::Drowned, -8.5, 5.0, -12.5)])[0];
    for _ in 0..40 {
        tick(&mut s);
    }
    let start = s.mobs.list.iter().find(|m| m.eid == e).unwrap().b.pos;
    let ents: Vec<Ent> = s.mobs.list.iter().map(|m| m.ent()).collect();
    {
        let k = s.mobs.list.iter().position(|m| m.eid == e).unwrap();
        let mut m = s.mobs.list.remove(k);
        let c = ctx16(&s, &ents);
        // 땅 길찾기(대상 없음, 낮)의 azj 자리: 아래 칸이 꽉 찬 블록(바닥 돌 y3 · 기둥 위)인 자리만
        for _ in 0..30 {
            if let Some(p) = super::swimnav::random_pos(&mut m, &c, 10, 7, None, std::f64::consts::FRAC_PI_2) {
                let below = c.block(p.x.floor() as i32, p.y as i32 - 1, p.z.floor() as i32);
                assert!(super::blocks::table().info(below).normal, "자리 {p:?} 아래가 빈칸/물");
            }
        }
        drop(c);
        s.mobs.list.push(m);
    }
    let mut moved = 0.0f64;
    let mut prev = start;
    for _ in 0..1200 {
        tick(&mut s);
        let p = s.mobs.list.iter().find(|m| m.eid == e).unwrap().b.pos;
        moved += dist_sq(prev, p).sqrt();
        prev = p;
    }
    eprintln!("[ai165] 드라운드 60 초 거리 {moved:.1}");
    assert!(moved > 3.0, "드라운드가 바닥을 걸어야 (60 초 {moved:.2} 칸)");
    set_current(SrvVer::V1_8_9);
}

/// bde.aJ setSwimming: 서버 안 빌린 0x80 → 1.16 공유 깃발 0x10 (불 0x01 은 그대로), 1.16 몹이 아니면 안 바꿈
#[test]
fn ai165_drowned_swim_flag_to_116() {
    use crate::v1165::meta::{convert, K16, M12};
    let v = vec![(0u8, M12::Byte((0x80u8 | 0x01) as i8))];
    assert_eq!(convert(K16::Mob(200), &v).unwrap(), vec![0, 0, 0x11, 255]);
    let v = vec![(0u8, M12::Byte(0x01))];
    assert_eq!(convert(K16::Mob(200), &v).unwrap(), vec![0, 0, 0x01, 255]);
    let v = vec![(0u8, M12::Byte(0x20))];
    assert_eq!(convert(K16::Mob(54), &v).unwrap(), vec![0, 0, 0x20, 255]);
}
