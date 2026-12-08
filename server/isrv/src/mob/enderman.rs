//! 엔더맨 AI 남은 조각 (정품 vo): 쳐다본 플레이어에게 화내기(vo.b, 대상 2), 블록 집기(vo.c, 11)·내려놓기(vo.a, 10),
//! vo.c(wn) shouldAttackPlayer (호박 투구면 안 됨, 시선과 엔더맨 눈 쪽 방향 내적 > 1 − 0.025/거리 이고 보임),
//! vo.b(pk) teleportToEntity.

use super::ai::{self, TargetBase};
use super::blocks::table;
use super::more::MoreTask;
use super::phys::{mc_cos, mc_sin, DVec3};
use super::{Ctx, Ent, Extra, Fx, Mob};

/// vo.c 집을 수 있는 블록: 풀·흙·모래·자갈·민들레·꽃·버섯 둘·TNT·선인장·점토·호박·수박·균사체
pub const CARRIABLE: [u16; 14] = [2, 3, 12, 13, 37, 38, 39, 40, 46, 81, 82, 86, 103, 110];

/// vo.b 의 상태 (sp(vo, wn, true) 을 이음 — mutex 1)
#[derive(Clone, Debug, Default)]
pub struct Stare {
    /// vo.b.g 쳐다본 플레이어 (아직 대상 아님)
    pick: Option<i32>,
    /// vo.b.h 남은 틱 (5)
    wait: i32,
    /// vo.b.i 멀리 있을 때 순간이동 셈
    far: i32,
    /// 속도 덤 (Attacking speed boost +0.15, 연산 0) 을 붙였나
    boosted: bool,
    pub t: TargetBase,
}

pub fn stare_task() -> MoreTask {
    MoreTask::EndermanStare(Stare { t: TargetBase { check_sight: true, unseen: 0 }, ..Default::default() })
}

fn carried(m: &Mob) -> u16 {
    match &m.x {
        Extra::Enderman { carried, .. } => *carried,
        _ => 0,
    }
}

fn set_screaming(m: &mut Mob, v: bool) {
    if let Extra::Enderman { screaming, .. } = &mut m.x {
        if *screaming != v {
            *screaming = v;
            m.meta_dirty = true;
        }
    }
}

/// pk.f(pitch, yaw) getVectorForRotation
fn look_vec(pitch: f32, yaw: f32) -> DVec3 {
    let f = mc_cos(-yaw * 0.017453292 - std::f32::consts::PI);
    let f1 = mc_sin(-yaw * 0.017453292 - std::f32::consts::PI);
    let f2 = -mc_cos(-pitch * 0.017453292);
    let f3 = mc_sin(-pitch * 0.017453292);
    DVec3::new((f1 * f2) as f64, f3 as f64, (f * f2) as f64)
}

/// aui.a() normalize (길이 < 1e-4 면 0)
fn norm(v: DVec3) -> DVec3 {
    let d = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
    if d < 1.0E-4 {
        DVec3::ZERO
    } else {
        DVec3::new(v.x / d, v.y / d, v.z / d)
    }
}

/// vo.c(wn) shouldAttackPlayer
pub fn stared_at(m: &mut Mob, c: &Ctx, p: &Ent) -> bool {
    if p.pumpkin {
        return false;
    }
    let look = norm(look_vec(p.pitch, p.yaw));
    let to = DVec3::new(m.b.pos.x - p.pos.x, m.b.bb.min.y + (m.b.height / 2.0) as f64 - (p.pos.y + p.eye), m.b.pos.z - p.pos.z);
    let d = (to.x * to.x + to.y * to.y + to.z * to.z).sqrt();
    let to = norm(to);
    let dot = look.x * to.x + look.y * to.y + look.z * to.z;
    // wn.t(pk) canEntityBeSeen — 같은 두 눈 사이 광선이라 몹 쪽 can_see 로 잰다
    dot > 1.0 - 0.025 / d && m.can_see(c, p)
}

/// ps.a(pk, float, float) faceEntity (10, 10)
fn face(m: &mut Mob, t: &Ent) {
    let dx = t.pos.x - m.b.pos.x;
    let dz = t.pos.z - m.b.pos.z;
    let dy = t.pos.y + t.eye - (m.b.pos.y + m.eye_height() as f64);
    let h = ((dx * dx + dz * dz).sqrt() as f32) as f64;
    let yaw = (dz.atan2(dx) * 180.0 / std::f32::consts::PI as f64) as f32 - 90.0;
    let pitch = (-(dy.atan2(h) * 180.0 / std::f32::consts::PI as f64)) as f32;
    let step = |cur: f32, want: f32, max: f32| {
        let d = super::phys::wrap180(want - cur).clamp(-max, max);
        cur + d
    };
    m.pitch = step(m.pitch, pitch, 10.0);
    m.yaw = step(m.yaw, yaw, 10.0);
}

// ───────── vo.b 쳐다본 사람 ─────────

pub fn stare_should(s: &mut Stare, m: &mut Mob, c: &Ctx) -> bool {
    // sp 술어 + this.e.o.a(wn, aR().b(f, 4, f), c) → 거리순 첫 사람 (vo.b 는 확률을 안 쓴다)
    let follow = m.attrs.follow;
    let bb = m.b.bb.grow(follow, 4.0, follow);
    let mut cands: Vec<(f64, Ent)> = c
        .ents
        .iter()
        .filter(|e| e.player && e.alive && bb.intersects(&e.bb))
        .filter(|e| {
            let mut r = follow;
            if e.sneaking {
                r *= 0.8f32 as f64;
            }
            m.dist_sq_ent(e).sqrt() <= r
        })
        .map(|e| (m.dist_sq_ent(e), e.clone()))
        .collect();
    cands.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, e) in cands {
        if ai::suitable(m, c, &e, false, true) {
            s.pick = Some(e.eid);
            return true;
        }
    }
    false
}

pub fn stare_start(s: &mut Stare) {
    s.wait = 5;
    s.far = 0;
}

pub fn stare_cont(s: &mut Stare, m: &mut Mob, c: &Ctx) -> bool {
    if let Some(p) = s.pick {
        let Some(e) = c.ent(p).cloned() else { return false };
        if !stared_at(m, c, &e) {
            return false;
        }
        if let Extra::Enderman { bm, .. } = &mut m.x {
            *bm = true;
        }
        face(m, &e);
        true
    } else {
        ai::target_cont(m, c, &mut s.t)
    }
}

pub fn stare_update(s: &mut Stare, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    if let Some(p) = s.pick {
        s.wait -= 1;
        if s.wait <= 0 {
            // sp.c(): 대상 = 쳐다본 사람, st.c() 안 보인 틱 0
            m.attack_target = Some(p);
            s.pick = None;
            s.t.unseen = 0;
            fx.push(Fx::Sound { name: "mob.endermen.stare", x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: 1.0, pitch: 1.0 });
            set_screaming(m, true);
            if !s.boosted {
                m.attrs.speed += 0.15;
                s.boosted = true;
            }
        }
    } else if let Some(t) = m.attack_target.and_then(|e| c.ent(e)).cloned() {
        if t.player && stared_at(m, c, &t) {
            if m.dist_sq_ent(&t) < 16.0 {
                super::living::teleport_random(m, c, fx);
            }
            s.far = 0;
        } else if m.dist_sq_ent(&t) > 256.0 {
            let n = s.far;
            s.far += 1;
            if n >= 30 && teleport_to_entity(m, c, &t, fx) {
                s.far = 0;
            }
        }
    }
}

pub fn stare_reset(s: &mut Stare, m: &mut Mob) {
    s.pick = None;
    set_screaming(m, false);
    if s.boosted {
        m.attrs.speed -= 0.15;
        s.boosted = false;
    }
    m.attack_target = None;
}

/// vo.b(pk) teleportToEntity (정품의 `− e.t + e.aS()` 부호 그대로)
pub fn teleport_to_entity(m: &mut Mob, c: &Ctx, e: &Ent, fx: &mut Vec<Fx>) -> bool {
    let v = norm(DVec3::new(m.b.pos.x - e.pos.x, m.b.bb.min.y + (m.b.height / 2.0) as f64 - e.pos.y + e.eye, m.b.pos.z - e.pos.z));
    let x = m.b.pos.x + (m.rng.next_double() - 0.5) * 8.0 - v.x * 16.0;
    let y = m.b.pos.y + (m.rng.next_int_n(16) - 8) as f64 - v.y * 16.0;
    let z = m.b.pos.z + (m.rng.next_double() - 0.5) * 8.0 - v.z * 16.0;
    super::living::teleport_to(m, c, x, y, z, fx)
}

// ───────── vo.c 집기 · vo.a 놓기 ─────────

pub fn take_should(m: &mut Mob, c: &Ctx) -> bool {
    c.griefing && carried(m) >> 4 == 0 && m.rng.next_int_n(20) == 0
}

pub fn take_update(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    let x = (m.b.pos.x - 2.0 + m.rng.next_double() * 4.0).floor() as i32;
    let y = (m.b.pos.y + m.rng.next_double() * 3.0).floor() as i32;
    let z = (m.b.pos.z - 2.0 + m.rng.next_double() * 4.0).floor() as i32;
    let state = c.block(x, y, z);
    if CARRIABLE.contains(&(state >> 4)) {
        if let Extra::Enderman { carried, .. } = &mut m.x {
            *carried = state;
        }
        m.meta_dirty = true;
        fx.push(Fx::SetBlock { x, y, z, state: 0, effect: false });
    }
}

pub fn place_should(m: &mut Mob, c: &Ctx) -> bool {
    c.griefing && carried(m) >> 4 != 0 && m.rng.next_int_n(2000) == 0
}

pub fn place_update(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    let x = (m.b.pos.x - 1.0 + m.rng.next_double() * 2.0).floor() as i32;
    let y = (m.b.pos.y + m.rng.next_double() * 2.0).floor() as i32;
    let z = (m.b.pos.z - 1.0 + m.rng.next_double() * 2.0).floor() as i32;
    let held = carried(m);
    let at = c.block(x, y, z);
    let below = c.block(x, y - 1, z);
    // vo.a.a(adm, cj, 든 것, 그 칸, 아래): 든 것.d(adm, cj) canPlaceBlockAt && 그 칸 공기 && 아래 공기 아님 && 아래 온전한 큐브
    if at >> 4 == 0 && below >> 4 != 0 && table().info(below).full && can_place_at(c, held >> 4, x, y, z) {
        fx.push(Fx::SetBlock { x, y, z, state: held, effect: false });
        if let Extra::Enderman { carried, .. } = &mut m.x {
            *carried = 0;
        }
        m.meta_dirty = true;
    }
}

/// afh.d(adm, cj) canPlaceBlockAt — 엔더맨이 드는 블록들만 (칸이 공기인 것은 위에서 봤다)
fn can_place_at(c: &Ctx, id: u16, x: i32, y: i32, z: i32) -> bool {
    let below = c.block(x, y - 1, z) >> 4;
    match id {
        // agw/afi 덤불: 아래가 풀·흙·농지 (afi.c/d/ak)
        37 | 38 => matches!(below, 2 | 3 | 60),
        // aia.f 버섯: 아래 균사체, 회백토(흙 meta 2), 아니면 adm.k(빛, 뺌 없음) < 13 이고 아래가 afh.r (fullBlock)
        39 | 40 => {
            let b = c.block(x, y - 1, z);
            below == 110 || b == (3 << 4) | 2 || c.sky_light(x, y, z).max(c.block_light(x, y, z)) < 13 && table().info(b).fullblock
        }
        // afo 선인장: 옆 네 칸이 단단한 재질(arm.a())이 아니고 아래가 선인장·모래
        81 => {
            let solid = |dx: i32, dz: i32| table().info(c.block(x + dx, y, z + dz)).msolid;
            !solid(-1, 0) && !solid(1, 0) && !solid(0, -1) && !solid(0, 1) && matches!(below, 81 | 12)
        }
        // aiv 호박: 아래가 adm.a(adm, cj) doesBlockHaveSolidTopSurface
        86 => super::spawn::solid_top(c, x, y - 1, z),
        _ => true,
    }
}

#[cfg(test)]
mod tests;
