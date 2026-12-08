//! 돼지 타기 — tt EntityPig (a(wn) 올라타기·e(float,float) flyPig) · qw EntityAIControlledByPlayer (당근 낚싯대로 몰기)
//! · yw ItemCarrotOnAStick (우클릭 가속) · pr.q dismountEntity (내릴 자리).

use super::blocks::{floor, MAT_AIR};
use super::phys::{mc_cos, mc_sin, wrap180, Aabb, BlockAccess};
use super::{ai, broadcast_near, more, Animal, Ctx, Ent, Extra, Fx, Kind, Mob};
use crate::proto::{Item, Out};
use crate::server::Server;

/// qw 의 b (최대 속도, tt 생성자 new qw(this, 0.3F))
pub const MAX_SPEED: f32 = 0.3;

fn animal(m: &Mob) -> Option<&Animal> {
    match &m.x {
        Extra::Animal(a) if m.kind == Kind::Pig => Some(a),
        _ => None,
    }
}

fn animal_mut(m: &mut Mob) -> Option<&mut Animal> {
    match &mut m.x {
        Extra::Animal(a) if m.kind == Kind::Pig => Some(a),
        _ => None,
    }
}

/// tt.l 의 riddenByEntity (돼지만)
pub fn rider(m: &Mob) -> Option<i32> {
    animal(m).and_then(|a| a.rider)
}

/// tt.a(wn) 뒷부분: super.a(wn)(번식 먹이·스폰 알)이 거짓이고, 안장이 있고, 아무도 안 탔거나 이 플레이어면 wn.a(this).
/// 플레이어 쪽 대상 상호작용(wn.u) 순서상 이것이 아이템 쓰기(안장·이름표…)보다 먼저다.
pub fn interact(srv: &mut Server, i: usize, mi: usize) -> bool {
    let m = &srv.mobs.list[mi];
    let Some(a) = animal(m) else { return false };
    let peid = srv.players[i].eid;
    if !a.saddle || a.rider.is_some_and(|r| r != peid) {
        return false;
    }
    // super.a(wn): tm.a 번식 먹이(당근 — 어른·사랑 아님이면 사랑, 아기면 자람)·ph.a 같은 종류 스폰 알이 참이면 그쪽
    if let Some(h) = srv.players[i].inv.held_item() {
        if h.id == 391 && ((a.age == 0 && a.in_love <= 0) || a.age < 0) {
            return false;
        }
        if h.id == 383 && h.damage == 90 {
            return false;
        }
    }
    if a.rider == Some(peid) {
        // lh.a(pk): 같은 탈것이면 바뀐 것 없음 (패킷 없음)
        return true;
    }
    mount(srv, i, mi);
    true
}

/// wn.a(pk) → pk.a(pk) mountEntity: 플레이어의 m 을 돼지로, 돼지의 l 을 플레이어로. S1B 로 알린다
pub fn mount(srv: &mut Server, i: usize, mi: usize) {
    // 다른 탈것에 타고 있었으면 그 탈것은 놓는다 (pk.a: this.m.l = null)
    if let Some(old) = srv.players[i].vehicle {
        if let Some(oi) = srv.mobs.list.iter().position(|m| m.eid == old) {
            if let Extra::Animal(a) = &mut srv.mobs.list[oi].x {
                a.rider = None;
            }
        }
        let peid = srv.players[i].eid;
        crate::minecart::clear_rider(srv, old, peid);
        crate::boat::clear_rider(srv, old, peid);
    }
    let peid = srv.players[i].eid;
    let eid = srv.mobs.list[mi].eid;
    if let Some(a) = animal_mut(&mut srv.mobs.list[mi]) {
        a.rider = Some(peid);
    }
    srv.players[i].vehicle = Some(eid);
    srv.players[i].steer = (0.0, 0.0, false);
    let mut o = Out::id(0x1B);
    o.i32(peid).i32(eid).u8(0);
    let (x, z) = (srv.mobs.list[mi].b.pos.x, srv.mobs.list[mi].b.pos.z);
    broadcast_near(srv, x, z, &o);
}

/// 돼지에서 내리기 — pr.a(null) → pr.q(pk) dismountEntity (내릴 자리) + S1B −1. 돼지가 아니거나 탄 사람이 없으면 아무것도 안 한다
pub fn dismount(srv: &mut Server, mi: usize) {
    let Some(r) = rider(&srv.mobs.list[mi]) else { return };
    if let Some(a) = animal_mut(&mut srv.mobs.list[mi]) {
        a.rider = None;
    }
    let (vx, vz, vmin, vh) = {
        let m = &srv.mobs.list[mi];
        (m.b.pos.x, m.b.pos.z, m.b.bb.min.y, m.b.height)
    };
    if let Some(pi) = srv.players.iter().position(|p| p.eid == r) {
        srv.players[pi].vehicle = None;
        srv.players[pi].steer = (0.0, 0.0, false);
        let (x, y, z) = dismount_spot(srv, pi, vx, vmin, vh, vz);
        srv.players[pi].x = x;
        srv.players[pi].y = y;
        srv.players[pi].z = z;
        srv.teleport(pi, None);
    }
    let mut o = Out::id(0x1B);
    o.i32(r).i32(-1).u8(0);
    broadcast_near(srv, vx, vz, &o);
}

/// pr.q(pk) dismountEntity: 기본은 탈것 (x, 상자 아래 + 높이, z). 둘레 (−1..1, −1..0) 칸에서 한 칸 위로 옮긴 플레이어 상자가
/// 비어 있으면 — 그 칸 (int)y 가 윗면 단단하면 바로 거기 (y + 1), (int)y − 1 이 단단하거나 물이면 후보로 기억.
/// (int) 는 정품 그대로 0 쪽 자르기.
pub fn dismount_spot(srv: &Server, pi: usize, vx: f64, vmin_y: f64, vh: f32, vz: f64) -> (f64, f64, f64) {
    let p = &srv.players[pi];
    let (px, py, pz) = (p.x, p.y, p.z);
    let bb = Aabb::new(px - 0.3, py, pz - 0.3, px + 0.3, py + 1.8f32 as f64, pz + 0.3);
    let (mut x, mut y, mut z) = (vx, vmin_y + vh as f64, vz);
    for dx in -1..=1i32 {
        for dz in -1..1i32 {
            if dx == 0 && dz == 0 {
                continue;
            }
            let ix = (px + dx as f64) as i32;
            let iz = (pz + dz as f64) as i32;
            let mut out = Vec::new();
            super::blocks::colliding_boxes(&srv.world, &bb.offset(dx as f64, 1.0, dz as f64), &mut out);
            if out.is_empty() {
                if crate::randtick::solid_top(srv, ix, py as i32, iz) {
                    return (px + dx as f64, py + 1.0, pz + dz as f64);
                }
                let below = srv.world.get(ix, py as i32 - 1, iz) >> 4;
                if crate::randtick::solid_top(srv, ix, py as i32 - 1, iz) || matches!(below, 8 | 9) {
                    x = px + dx as f64;
                    y = py + 1.0;
                    z = pz + dz as f64;
                }
            }
        }
    }
    (x, y, z)
}

/// qw 상태: c 지금 속도, d 가속 중, e 가속 틱, f 가속 길이
#[derive(Clone, Debug, Default)]
pub struct Control {
    pub speed: f32,
    pub boosting: bool,
    pub boost_time: i32,
    pub boost_len: i32,
}

/// tt.bW(): 탄 플레이어가 당근 낚싯대(398)를 들었나
fn rider_holds_stick(m: &Mob, c: &Ctx) -> bool {
    rider(m).and_then(|r| c.ent(r)).is_some_and(|e| e.player && e.held == Some(398))
}

/// qw.a() shouldExecute (b() 도 같음): 살아 있고, 탄 것이 플레이어이고, 가속 중이거나 낚싯대를 들었다
pub fn should(s: &Control, m: &Mob, c: &Ctx) -> bool {
    m.alive() && rider(m).and_then(|r| c.ent(r)).is_some_and(|e| e.player) && (s.boosting || rider_holds_stick(m, c))
}

/// qw.c() startExecuting
pub fn start(s: &mut Control) {
    s.speed = 0.0;
}

/// qw.d() resetTask
pub fn reset(s: &mut Control) {
    s.boosting = false;
    s.speed = 0.0;
}

/// aju BlockStairs · ahh BlockSlab (qw.a(afh))
fn stairs_or_slab(id: u16) -> bool {
    matches!(id, 53 | 67 | 108 | 109 | 114 | 128 | 134 | 135 | 136 | 156 | 163 | 164 | 180 | 43 | 44 | 125 | 126 | 181 | 182)
}

/// qw.e() updateTask
pub fn update(s: &mut Control, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    let Some(r) = rider(m).and_then(|r| c.ent(r)).cloned() else { return };
    // 탄 사람 쪽으로 몸 돌리기: 차이 × 0.5, ±5 로 자름
    let turn = (wrap180(r.yaw - m.yaw) * 0.5).clamp(-5.0, 5.0);
    m.yaw = wrap180(m.yaw + turn);
    if s.speed < MAX_SPEED {
        s.speed += (MAX_SPEED - s.speed) * 0.01;
    }
    if s.speed > MAX_SPEED {
        s.speed = MAX_SPEED;
    }
    let bx = floor(m.b.pos.x);
    let by = floor(m.b.pos.y);
    let bz = floor(m.b.pos.z);
    let mut f = s.speed;
    if s.boosting {
        let e = s.boost_time;
        s.boost_time += 1;
        if e > s.boost_len {
            s.boosting = false;
        }
        f += f * 1.15 * mc_sin(s.boost_time as f32 / s.boost_len as f32 * std::f32::consts::PI);
    }
    let mut slip = 0.91f32;
    if m.b.on_ground {
        slip = super::blocks::table().info(c.w.raw(bx, by - 1, bz)).slip * 0.91;
    }
    let mult = 0.16277136f32 / (slip * slip * slip);
    let sn = mc_sin(m.yaw * std::f32::consts::PI / 180.0);
    let cs = mc_cos(m.yaw * std::f32::consts::PI / 180.0);
    let land = m.ai_speed * mult;
    let k = land / f.max(1.0);
    let step = f * k;
    let mut dx = -(step * sn);
    let mut dz = step * cs;
    let half = m.b.width / 2.0;
    if dx.abs() > dz.abs() {
        if dx < 0.0 {
            dx -= half;
        }
        if dx > 0.0 {
            dx += half;
        }
        dz = 0.0;
    } else {
        dx = 0.0;
        if dz < 0.0 {
            dz -= half;
        }
        if dz > 0.0 {
            dz += half;
        }
    }
    let nx = floor(m.b.pos.x + dx as f64);
    let nz = floor(m.b.pos.z + dz as f64);
    let size = ((m.b.width + 1.0).floor() as i32, (m.b.height + r_height(&r) + 1.0).floor() as i32, (m.b.width + 1.0).floor() as i32);
    if bx != nx || bz != nz {
        let here = c.w.raw(bx, by, bz) >> 4;
        let below = c.w.raw(bx, by - 1, bz) >> 4;
        let here_air = super::blocks::table().info(c.w.raw(bx, by, bz)).mat == MAT_AIR;
        let flat = !stairs_or_slab(here) && (!here_air || !stairs_or_slab(below));
        let w = m.walker(c);
        let flags = super::path::NodeFlags { enter_doors: true, ..Default::default() };
        if flat
            && super::path::vertical_offset(c.w, &w, nx, by, nz, size, &flags) == 0
            && super::path::vertical_offset(c.w, &w, bx, by + 1, bz, size, &flags) == 1
            && super::path::vertical_offset(c.w, &w, nx, by + 1, nz, size, &flags) == 1
        {
            m.jump_pending = true;
        }
    }
    // 서바이벌 기수: 속도가 절반 이상이고 가속 중이 아니면 0.006 확률로 낚싯대 1 닳음
    if !r.invulnerable && s.speed >= MAX_SPEED * 0.5 && m.rng.next_float() < 0.006 && !s.boosting {
        fx.push(Fx::PigStick { player: r.eid, amount: 1 });
    }
    // this.a.g(0, f) moveEntityWithHeading — 정품은 이 뒤 pr.m 의 travel 이 한 번 더 g(aZ, ba) 를 부른다
    let (yaw, sp) = (m.yaw, m.ai_speed);
    m.b.move_with_heading(c.w, yaw, 0.0, f, sp, 0.02);
}

/// 탄 사람 높이 (wn K = 1.8)
fn r_height(e: &Ent) -> f32 {
    if e.player {
        1.8
    } else {
        e.bb.max.y as f32 - e.bb.min.y as f32
    }
}

/// qw.h(): 가속할 수 있나 (가속 중 아님, 속도 > 최대 × 0.3)
pub fn can_boost(s: &Control) -> bool {
    !s.boosting && s.speed > MAX_SPEED * 0.3
}

/// qw.g() 가속 시작은 use_stick 안에서 (길이 = 돼지 rng 841 + 140)
fn control_mut(m: &mut Mob) -> Option<&mut Control> {
    m.tasks.entries.iter_mut().find_map(|e| match &mut e.task {
        ai::Task::More(more::MoreTask::PigControl(s)) => Some(s),
        _ => None,
    })
}

/// 시험·디버그: 돼지의 qw 상태
pub fn control(m: &Mob) -> Option<&Control> {
    m.tasks.entries.iter().find_map(|e| match &e.task {
        ai::Task::More(more::MoreTask::PigControl(s)) => Some(s),
        _ => None,
    })
}

/// yw.a(zx, adm, wn) 당근 낚싯대 우클릭: 돼지를 타고 있고, qw.h() 이고, 남은 내구 ≥ 7 이면 가속 + 7 닳음 (zx.a(7, wn))
pub fn use_stick(srv: &mut Server, i: usize) {
    let Some(v) = srv.players[i].vehicle else { return };
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == v && m.kind == Kind::Pig && !m.removed) else { return };
    let Some(h) = srv.players[i].inv.held_item() else { return };
    if h.id != 398 || 25 - (h.damage as i32) < 7 {
        return;
    }
    let m = &mut srv.mobs.list[mi];
    if !control(m).is_some_and(can_boost) {
        return;
    }
    let len = m.rng.next_int_n(841) + 140;
    if let Some(s) = control_mut(m) {
        s.boosting = true;
        s.boost_time = 0;
        s.boost_len = len;
    }
    damage_stick(srv, i, 7);
}

/// zx.a(int, pr) damageItem (크리에이티브는 안 닳음, 내구성 마법) → 부서지면(개수 0) 낚싯대(346)로 바꾸고 태그를 옮긴다
/// (qw.e / yw.a 의 `new zx(zy.aR)` + d(o()))
pub fn damage_stick(srv: &mut Server, i: usize, amount: i32) {
    if srv.players[i].creative() {
        return;
    }
    let p = &mut srv.players[i];
    let held = p.inv.held;
    let Some(it) = &mut p.inv.main[held] else { return };
    if it.id != 398 {
        return;
    }
    if crate::enchant::with_rng(|r| crate::enchant::damage_item(it, amount, false, r)) {
        let tag = it.tag.take();
        let mut rod = Item::new(346, 1, 0);
        rod.tag = tag;
        p.inv.main[held] = Some(rod);
        // pr.b(zx) renderBrokenItemStack: 깨지는 소리 (wn.b → random.break 0.8, 0.8 + rand × 0.4)
        let (x, y, z) = (p.x, p.y, p.z);
        super::sound(srv, "random.break", x, y, z, 0.8, 0.8 + crate::enchant::with_rng(|r| r.next_float()) * 0.4);
    }
    srv.send_slot(i, 36 + held as i16);
}

/// tt.e(float, float): 낙하 거리 > 5 에 플레이어가 타고 있으면 flyPig
pub fn on_fall(m: &Mob, dist: f32, c: &Ctx, fx: &mut Vec<Fx>) {
    if m.kind != Kind::Pig || dist <= 5.0 {
        return;
    }
    if let Some(e) = rider(m).and_then(|r| c.ent(r)) {
        if e.player {
            fx.push(Fx::Achieve { player: e.eid, name: "flyPig" });
        }
    }
}

/// 돼지 위 탑승자 자리 (pk.al updateRiderPosition: (s, t + an() + am(), u) — an = 높이 × 0.75, wn.am = −0.35). mob::tick 끝에서
pub fn after_mobs(srv: &mut Server) {
    for mi in 0..srv.mobs.list.len() {
        if srv.mobs.list[mi].kind != Kind::Pig || srv.mobs.list[mi].removed {
            continue;
        }
        let Some(r) = rider(&srv.mobs.list[mi]) else { continue };
        let Some(pi) = srv.players.iter().position(|p| p.eid == r) else {
            // 탄 사람이 없어졌다 (나감·죽음) — 돼지 쪽 l 만 비운다
            if let Some(a) = animal_mut(&mut srv.mobs.list[mi]) {
                a.rider = None;
            }
            continue;
        };
        if srv.players[pi].vehicle != Some(srv.mobs.list[mi].eid) {
            if let Some(a) = animal_mut(&mut srv.mobs.list[mi]) {
                a.rider = None;
            }
            continue;
        }
        let (x, y, z, h) = {
            let m = &srv.mobs.list[mi];
            (m.b.pos.x, m.b.pos.y, m.b.pos.z, m.b.height)
        };
        let (nx, ny, nz) = (x, y + h as f64 * 0.75 - 0.35, z);
        let p = &mut srv.players[pi];
        let jump = (p.x - nx).abs() > 4.0 || (p.y - ny).abs() > 4.0 || (p.z - nz).abs() > 4.0;
        p.x = nx;
        p.y = ny;
        p.z = nz;
        p.on_ground = true;
        if jump {
            let mut o = Out::id(0x08);
            o.f64(nx).f64(ny).f64(nz).f32(p.yaw).f32(p.pitch).u8(0);
            p.conn.send(o);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mob::{self as mobmod, Extra, Kind, Mob};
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

    fn pig(srv: &mut Server, x: f64, z: f64, saddle: bool) -> (i32, usize) {
        let mut m = Mob::new(Kind::Pig, x, 4.0, z, 5);
        if let Extra::Animal(a) = &mut m.x {
            a.saddle = saddle;
        }
        let e = mobmod::add(srv, m);
        (e, srv.mobs.list.iter().position(|m| m.eid == e).unwrap())
    }

    fn tick(srv: &mut Server) {
        srv.tick += 1;
        mobmod::tick(srv);
    }

    /// tt.a(wn): 안장 없으면 안 탐, 안장 있으면 빈손으로 탐. 당근(번식 먹이)이 먹히는 어른이면 번식이 먼저.
    /// 웅크리면 pr.q 자리로 내린다 (평지: 둘레 칸의 (int)y 가 공기라 윗면 아님 → (int)y−1 풀 윗면 후보 → y + 1).
    #[test]
    fn saddled_pig_mounts_and_breeding_carrot_wins() {
        let mut srv = test_server("pig-mount", 2);
        srv.mobs.no_natural = true;
        let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
        let (bare, bi) = pig(&mut srv, 3.5, 3.5, false);
        mobmod::living::player_interact(&mut srv, pi, bare);
        assert_eq!(srv.players[pi].vehicle, None, "안장 없는 돼지");
        let _ = bi;
        let (e, mi) = pig(&mut srv, 5.5, 5.5, true);
        let h = srv.players[pi].inv.held;
        srv.players[pi].inv.main[h] = Some(Item::new(391, 2, 0));
        mobmod::living::player_interact(&mut srv, pi, e);
        assert_eq!(srv.players[pi].vehicle, None, "당근 → tm.a 번식이 먼저");
        assert!(matches!(&srv.mobs.list[mi].x, Extra::Animal(a) if a.in_love == 600));
        // 이미 사랑 중이면 tm.a 가 거짓 → 탄다
        mobmod::living::player_interact(&mut srv, pi, e);
        assert_eq!(srv.players[pi].vehicle, Some(e));
        assert_eq!(rider(&srv.mobs.list[mi]), Some(srv.players[pi].eid));
        tick(&mut srv);
        let py = srv.players[pi].y;
        let my = srv.mobs.list[mi].b.pos.y;
        assert!((py - (my + 0.9f32 as f64 * 0.75 - 0.35)).abs() < 1e-9, "pk.al: y + an() + am() ({py} vs {my})");
        // 웅크림 → 내림
        crate::mob::more2::steer(&mut srv, pi, 0.0, 0.0, false, true);
        assert_eq!(srv.players[pi].vehicle, None);
        assert_eq!(rider(&srv.mobs.list[mi]), None);
        let (px, py2) = (srv.players[pi].x, srv.players[pi].y);
        // 둘레 첫 후보 (−1, −1) 의 (int)(y) − 1 = 3 (풀) 은 단단 → 후보, 다음 칸들도 같아 마지막 (1, 0) 이 남는다
        assert!((py2 - (py + 1.0)).abs() < 1e-9, "y + 1 ({py2})");
        assert!((px - (srv.mobs.list[mi].b.pos.x + 1.0)).abs() < 1e-6, "마지막 후보 dx = 1 ({px})");
    }

    /// qw: 낚싯대를 든 기수 쪽으로 틱마다 최대 5도 돌고, 속도 c 가 (0.3 − c) × 0.01 씩 오르며 앞으로 간다.
    /// 낚싯대 없으면 qw 가 안 돈다. yw: c > 0.09 이면 가속 + 7 닳음.
    #[test]
    fn carrot_stick_steers_and_boosts() {
        let mut srv = test_server("pig-steer", 2);
        srv.mobs.no_natural = true;
        let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
        let (e, mi) = pig(&mut srv, 0.5, 0.5, true);
        srv.mobs.list[mi].yaw = 0.0;
        // pr.bm aiMoveSpeed: qw 는 정품도 마지막으로 정해진 값(돌아다니기 1.0 × 0.25)을 그대로 쓴다 — 갓 난 돼지는 0 이라 안 움직임
        srv.mobs.list[mi].ai_speed = 0.25;
        mount(&mut srv, pi, mi);
        srv.players[pi].yaw = 90.0;
        let h = srv.players[pi].inv.held;
        srv.players[pi].inv.main[h] = Some(Item::new(398, 1, 0));
        tick(&mut srv);
        let mi = srv.mobs.list.iter().position(|m| m.eid == e).unwrap();
        let c = control(&srv.mobs.list[mi]).unwrap().clone();
        assert!((c.speed - 0.003).abs() < 1e-7, "첫 틱 c = 0.3 × 0.01 ({})", c.speed);
        assert!((srv.mobs.list[mi].yaw - 5.0).abs() < 1e-4, "5도까지만 ({})", srv.mobs.list[mi].yaw);
        let x0 = srv.mobs.list[mi].b.pos.x;
        for _ in 0..40 {
            tick(&mut srv);
        }
        let mi = srv.mobs.list.iter().position(|m| m.eid == e).unwrap();
        let m = &srv.mobs.list[mi];
        assert!((m.yaw - 90.0).abs() < 1e-3, "기수 yaw 로 ({})", m.yaw);
        assert!(m.b.pos.x < x0 - 0.05, "yaw 90 = −x 쪽으로 감 ({} → {})", x0, m.b.pos.x);
        let c = control(m).unwrap().clone();
        assert!(c.speed > MAX_SPEED * 0.3, "41틱이면 c > 0.09 ({})", c.speed);
        // 가속: 7 닳음 (내구성 없음)
        use_stick(&mut srv, pi);
        let mi = srv.mobs.list.iter().position(|m| m.eid == e).unwrap();
        let c = control(&srv.mobs.list[mi]).unwrap().clone();
        assert!(c.boosting && (140..=980).contains(&c.boost_len), "가속 {c:?}");
        let d = srv.players[pi].inv.main[h].as_ref().unwrap().damage;
        assert!(d >= 7, "7 닳음 (+ 우연한 0.006 닳음) — {d}");
        // 가속 중엔 다시 못 함
        use_stick(&mut srv, pi);
        assert_eq!(srv.players[pi].inv.main[h].as_ref().unwrap().damage, d);
        // 낚싯대를 내려놓으면: 가속 중이라 qw 는 계속, 끝나면 멈춤
        srv.players[pi].inv.main[h] = None;
        for _ in 0..1000 {
            tick(&mut srv);
        }
        let mi = srv.mobs.list.iter().position(|m| m.eid == e).unwrap();
        let c = control(&srv.mobs.list[mi]).unwrap().clone();
        assert!(!c.boosting && c.speed == 0.0, "가속 끝 → qw.d() reset ({c:?})");
    }

    /// qw.e 낚싯대가 닳아 없어지면 낚싯대(346) — 태그를 옮긴다. 크리에이티브는 안 닳음
    #[test]
    fn broken_stick_turns_into_fishing_rod() {
        let mut srv = test_server("pig-stick", 2);
        let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
        let h = srv.players[pi].inv.held;
        let mut it = Item::new(398, 1, 24);
        let mut tag = crate::nbt::Compound::new();
        tag.set("x", crate::nbt::Tag::Int(3));
        it.tag = Some(tag);
        srv.players[pi].inv.main[h] = Some(it);
        damage_stick(&mut srv, pi, 1);
        assert_eq!(srv.players[pi].inv.main[h].as_ref().unwrap().damage, 25, "25 는 아직 (최대 25 넘어야 부서짐)");
        damage_stick(&mut srv, pi, 1);
        let rod = srv.players[pi].inv.main[h].as_ref().unwrap();
        assert_eq!((rod.id, rod.damage), (346, 0));
        assert!(rod.tag.is_some(), "태그 옮김");
    }

    /// tt.e: 플레이어를 태운 돼지가 5 넘게 떨어지면 flyPig (부모 killCow)
    #[test]
    fn falling_ridden_pig_gives_fly_pig() {
        let mut srv = test_server("pig-fly", 2);
        srv.mobs.no_natural = true;
        let pi = add_player(&mut srv, 0.5, 14.0, 0.5);
        for s in ["openInventory", "mineWood", "buildWorkBench", "buildSword", "killCow"] {
            srv.players[pi].stats.insert(format!("achievement.{s}"), 1);
        }
        let (e, mi) = pig(&mut srv, 0.5, 0.5, true);
        srv.mobs.list[mi].b.set_position(0.5, 14.0, 0.5);
        mount(&mut srv, pi, mi);
        for _ in 0..60 {
            tick(&mut srv);
        }
        assert!(srv.mobs.list.iter().any(|m| m.eid == e));
        assert_eq!(crate::stats::get(&srv.players[pi].stats, "achievement.flyPig"), 1, "10칸 낙하");
    }
}
