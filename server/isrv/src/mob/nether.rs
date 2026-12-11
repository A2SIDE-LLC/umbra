//! 네더 몹 (rs-dim 레인): 좀비 피그맨 (vw EntityPigZombie), 마그마 큐브 (vu EntityMagmaCube), 블레이즈 (vl EntityBlaze),
//! 가스트 (vr EntityGhast), 위더 스켈레톤 (wa EntitySkeleton 종류 1 — 네더에서 처음 스폰 4/5).
//! 화염구 (wu·ww) 는 crate::fireball. 스폰 표는 spawn.rs (지옥 바이옴 ady.c / 요새 aqi.d).
//!
//! 기존 몹 코드 (rs-mobs·rs-arrow) 의 끼움 자리마다 한 줄씩 이 파일 함수를 부른다.

use super::ai::{self, Task, TargetBase};
use super::phys::{mc_cos, mc_sin};
use super::{dist_sq, Ctx, Ent, Extra, Fx, Kind, Mob, DVec3};
use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use super::rand::JRand;
use std::cell::Cell;

thread_local! {
    /// 지금 도는 세계가 네더인가 (wa.a(ok, pu): this.o.t instanceof ann)
    static NETHER: Cell<bool> = const { Cell::new(false) };
}

pub fn set_dim(dim: i32) {
    NETHER.with(|n| n.set(dim == -1));
}
pub fn in_nether() -> bool {
    NETHER.with(|n| n.get())
}

/// 네더 몹 종류별 상태
#[derive(Clone, Debug)]
pub enum NExtra {
    /// vw: bm 화난 틱, bn 화난 소리까지, bo 때린 플레이어 (정품은 UUID — 여기선 eid)
    PigZombie { child: bool, anger: i32, sound: i32, hurt_by: Option<i32> },
    /// vl: a 높이 덤, b 덤 바꾸기 타이머, 16 깃발 (불붙은 모습)
    Blaze { off: f32, timer: i32, charged: bool },
    /// vr: a 폭발 힘, 16 공격 얼굴, 이동 도우미 (vr.b: 목표·타이머)
    Ghast { power: i32, attacking: bool, mv: Option<(f64, f64, f64)>, mv_timer: i32 },
}

pub fn extra_for(kind: Kind) -> Option<Extra> {
    Some(Extra::Nether(match kind {
        Kind::PigZombie => NExtra::PigZombie { child: false, anger: 0, sound: 0, hurt_by: None },
        Kind::Blaze => NExtra::Blaze { off: 0.5, timer: 0, charged: false },
        Kind::Ghast => NExtra::Ghast { power: 1, attacking: false, mv: None, mv_timer: 0 },
        Kind::LavaSlime => return Some(Extra::Slime { size: 1, jump_delay: 0, squish: 0.0, was_on_ground: false }),
        _ => return None,
    }))
}

// ───────── 작업 ─────────

#[derive(Clone, Debug)]
pub enum NTask {
    /// vw.a: 화났을 때만 가까운 플레이어 (sp 그대로)
    Angry(Box<Task>),
    /// vl.a 블레이즈 화염구 공격
    BlazeFire { shots: i32, timer: i32 },
    /// vr.d 아무 데나 날기
    GhastFly,
    /// vr.a 바라보기
    GhastLook,
    /// vr.c 화염구 공격
    GhastFire { timer: i32 },
    /// so EntityAIFindEntityNearestPlayer
    NearestPlayer { found: Option<i32> },
}

impl NTask {
    pub fn mutex(&self) -> u32 {
        match self {
            NTask::Angry(_) => 1,
            NTask::BlazeFire { .. } => 3,
            NTask::GhastFly => 1,
            NTask::GhastLook => 2,
            NTask::GhastFire { .. } => 0,
            NTask::NearestPlayer { .. } => 1,
        }
    }
}

/// 몹 생성자의 작업 목록. 다룬 종류면 true
pub fn setup_tasks(m: &mut Mob) -> bool {
    let wander = |speed: f64| Task::Wander { speed, chance: 120, t: DVec3::ZERO, must: false };
    let watch = |range: f32| Task::Watch { range, chance: 0.02, target: None, time: 0 };
    let idle = || Task::LookIdle { dx: 0.0, dz: 0.0, time: 0 };
    let hurt = |call_help: bool| Task::HurtBy { call_help, seq: 0, t: TargetBase { check_sight: false, unseen: 0 } };
    let nearest = |check_sight: bool| Task::Nearest { chance: 10, check_sight, spider: false, sheep: false, filter: None, found: None, t: TargetBase { check_sight, unseen: 0 } };
    let (t, g) = (&mut m.tasks, &mut m.targets);
    match m.kind {
        Kind::PigZombie => {
            // we 생성자: 0 수영, 2 플레이어 근접 (1.0, 짧은 기억), 5 집쪽 (rp 1.0 — 집 없으면 안 돈다), 7 돌기, 8 보기, 8 두리번
            // vw.n(): 1 맞으면 (같은 무리 부르기·화냄), 2 화났을 때 플레이어
            m.nav.flags.break_doors = true;
            t.add(0, Task::Swim);
            t.add(2, Task::Melee { speed: 1.0, long_memory: false, only: Some(ai::is_player), delay: 0, cooldown: 0, last: DVec3::ZERO, spider: false, checked: 0, ticks: 0 });
            t.add(5, Task::Villager(super::villager::VTask::Restrict { speed: 1.0, t: DVec3::ZERO }));
            t.add(7, wander(1.0));
            t.add(8, watch(8.0));
            t.add(8, idle());
            g.add(1, hurt(true));
            g.add(2, Task::Nether(NTask::Angry(Box::new(nearest(true)))));
        }
        Kind::Blaze => {
            // vl: 4 화염구, 5 제자리로 (없음), 7 돌기, 8 보기, 8 두리번 / 1 맞으면 (부르기), 2 플레이어
            t.add(4, Task::Nether(NTask::BlazeFire { shots: 0, timer: 0 }));
            t.add(7, wander(1.0));
            t.add(8, watch(8.0));
            t.add(8, idle());
            g.add(1, hurt(true));
            g.add(2, nearest(true));
        }
        Kind::Ghast => {
            t.add(5, Task::Nether(NTask::GhastFly));
            t.add(7, Task::Nether(NTask::GhastLook));
            t.add(7, Task::Nether(NTask::GhastFire { timer: 0 }));
            g.add(1, Task::Nether(NTask::NearestPlayer { found: None }));
        }
        _ => return false,
    }
    true
}

fn target<'a>(m: &Mob, c: &'a Ctx) -> Option<&'a Ent> {
    m.attack_target.and_then(|e| c.ent(e)).filter(|e| e.alive)
}

fn angry(m: &Mob) -> bool {
    matches!(m.x, Extra::Nether(NExtra::PigZombie { anger, .. }) if anger > 0)
}

pub fn should(t: &mut NTask, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) -> bool {
    match t {
        NTask::Angry(inner) => angry(m) && ai::should(inner, m, c, fx),
        NTask::BlazeFire { .. } => target(m, c).is_some(),
        NTask::GhastFly => match ghast_mv(m) {
            None => true,
            Some((x, y, z)) => {
                let d = dist_sq(DVec3::new(x, y, z), m.b.pos);
                d < 1.0 || d > 3600.0
            }
        },
        NTask::GhastLook => true,
        NTask::GhastFire { .. } => m.attack_target.is_some(),
        NTask::NearestPlayer { found } => {
            // so.a: 따라가는 거리 (가스트 100) 안 관전·무적 아닌 가장 가까운 플레이어 (상자 ±d, 위아래 4)
            let d = m.attrs.follow;
            let bb = m.b.bb.grow(d, 4.0, d);
            let mut best: Option<(i32, f64)> = None;
            for e in c.ents.iter().filter(|e| e.player && e.alive && !e.invulnerable && e.bb.intersects(&bb)) {
                let dd = dist_sq(e.pos, m.b.pos);
                if dd <= d * d && best.is_none_or(|(_, b)| dd < b) {
                    best = Some((e.eid, dd));
                }
            }
            *found = best.map(|b| b.0);
            found.is_some()
        }
    }
}

pub fn cont(t: &mut NTask, m: &mut Mob, c: &Ctx) -> bool {
    match t {
        NTask::Angry(inner) => angry(m) && ai::cont(inner, m, c),
        NTask::BlazeFire { .. } => target(m, c).is_some(),
        NTask::GhastFly => false,
        NTask::GhastLook => true,
        NTask::GhastFire { .. } => m.attack_target.is_some(),
        NTask::NearestPlayer { .. } => {
            // so.b: 대상이 살아 있고 따라가는 거리 안
            let Some(e) = target(m, c) else { return false };
            if e.invulnerable {
                return false;
            }
            let d = m.attrs.follow;
            dist_sq(e.pos, m.b.pos) <= d * d
        }
    }
}

pub fn start(t: &mut NTask, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match t {
        NTask::Angry(inner) => ai::start(inner, m, c, fx),
        NTask::BlazeFire { shots, .. } => *shots = 0,
        NTask::GhastFly => {
            let x = m.b.pos.x + ((m.rng.next_float() * 2.0 - 1.0) * 16.0) as f64;
            let y = m.b.pos.y + ((m.rng.next_float() * 2.0 - 1.0) * 16.0) as f64;
            let z = m.b.pos.z + ((m.rng.next_float() * 2.0 - 1.0) * 16.0) as f64;
            if let Extra::Nether(NExtra::Ghast { mv, .. }) = &mut m.x {
                *mv = Some((x, y, z));
            }
        }
        NTask::GhastFire { timer } => *timer = 0,
        NTask::NearestPlayer { found } => m.attack_target = *found,
        NTask::GhastLook => {}
    }
}

pub fn reset(t: &mut NTask, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match t {
        NTask::Angry(inner) => ai::reset(inner, m, c, fx),
        NTask::BlazeFire { .. } => set_blaze_charged(m, false),
        NTask::GhastFire { .. } => set_ghast_attacking(m, false),
        NTask::NearestPlayer { .. } => m.attack_target = None,
        _ => {}
    }
}

pub fn update(t: &mut NTask, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match t {
        NTask::Angry(inner) => ai::update(inner, m, c, fx),
        NTask::BlazeFire { shots, timer } => blaze_fire(m, c, fx, shots, timer),
        NTask::GhastLook => {
            // vr.a.e
            match target(m, c) {
                None => {
                    m.yaw = -((m.b.vel.x.atan2(m.b.vel.z)) as f32) * 180.0 / std::f32::consts::PI;
                    m.body_yaw = m.yaw;
                }
                Some(e) => {
                    if dist_sq(e.pos, m.b.pos) < 64.0 * 64.0 {
                        let (dx, dz) = (e.pos.x - m.b.pos.x, e.pos.z - m.b.pos.z);
                        m.yaw = -(dx.atan2(dz) as f32) * 180.0 / std::f32::consts::PI;
                        m.body_yaw = m.yaw;
                    }
                }
            }
        }
        NTask::GhastFire { timer } => ghast_fire(m, c, fx, timer),
        _ => {}
    }
}

fn set_blaze_charged(m: &mut Mob, v: bool) {
    if let Extra::Nether(NExtra::Blaze { charged, .. }) = &mut m.x {
        if *charged != v {
            *charged = v;
            m.meta_dirty = true;
        }
    }
}

fn set_ghast_attacking(m: &mut Mob, v: bool) {
    if let Extra::Nether(NExtra::Ghast { attacking, .. }) = &mut m.x {
        if *attacking != v {
            *attacking = v;
            m.meta_dirty = true;
        }
    }
}

fn ghast_mv(m: &Mob) -> Option<(f64, f64, f64)> {
    match m.x {
        Extra::Nether(NExtra::Ghast { mv, .. }) => mv,
        _ => None,
    }
}

/// pk.d(float 1.0) getLook → pk.f(pitch, yaw) getVectorForRotation (pr 는 머리 방향)
fn look_vec(pitch: f32, yaw: f32) -> (f64, f64, f64) {
    let f = mc_cos(-yaw * 0.017453292 - std::f32::consts::PI);
    let f1 = mc_sin(-yaw * 0.017453292 - std::f32::consts::PI);
    let f2 = -mc_cos(-pitch * 0.017453292);
    let f3 = mc_sin(-pitch * 0.017453292);
    ((f1 * f2) as f64, f3 as f64, (f * f2) as f64)
}

/// vr.c.e
fn ghast_fire(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>, timer: &mut i32) {
    let Some(t) = target(m, c).cloned() else { return };
    let (x, y, z) = (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32);
    if dist_sq(t.pos, m.b.pos) < 64.0 * 64.0 && m.can_see(c, &t) {
        *timer += 1;
        if *timer == 10 {
            fx.push(Fx::Effect { id: 1007, x, y, z });
        }
        if *timer == 20 {
            let d = 4.0;
            let look = look_vec(m.pitch, m.head_yaw);
            let h = m.b.height as f64;
            let th = t.bb.max.y - t.bb.min.y;
            let dx = t.pos.x - (m.b.pos.x + look.0 * d);
            let dy = t.bb.min.y + (th as f32 / 2.0) as f64 - (0.5 + m.b.pos.y + (h as f32 / 2.0) as f64);
            let dz = t.pos.z - (m.b.pos.z + look.2 * d);
            fx.push(Fx::Effect { id: 1008, x, y, z });
            let power = match m.x {
                Extra::Nether(NExtra::Ghast { power, .. }) => power,
                _ => 1,
            };
            let pos = (m.b.pos.x + look.0 * d, m.b.pos.y + (h as f32 / 2.0) as f64 + 0.5, m.b.pos.z + look.2 * d);
            fx.push(Fx::Fireball { by: m.eid, small: false, pos, accel: (dx, dy, dz), power, seed: m.rng.next_long() });
            *timer = -40;
        }
    } else if *timer > 0 {
        *timer -= 1;
    }
    set_ghast_attacking(m, *timer > 10);
}

/// vl.a.e
fn blaze_fire(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>, shots: &mut i32, timer: &mut i32) {
    *timer -= 1;
    let Some(t) = target(m, c).cloned() else { return };
    let d = dist_sq(t.pos, m.b.pos);
    if d < 4.0 {
        if *timer <= 0 {
            *timer = 20;
            fx.push(Fx::Attack { by: m.eid, target: t.eid, damage: super::effects::attack(m, m.attrs.attack) as f32, knock: 0, fire: 0 });
        }
        set_move(m, t.pos.x, t.pos.y, t.pos.z, 1.0);
    } else if d < 256.0 {
        let th = t.bb.max.y - t.bb.min.y;
        let h = m.b.height;
        let dx = t.pos.x - m.b.pos.x;
        let dy = t.bb.min.y + (th as f32 / 2.0) as f64 - (m.b.pos.y + (h / 2.0) as f64);
        let dz = t.pos.z - m.b.pos.z;
        if *timer <= 0 {
            *shots += 1;
            if *shots == 1 {
                *timer = 60;
                set_blaze_charged(m, true);
            } else if *shots <= 4 {
                *timer = 6;
            } else {
                *timer = 100;
                *shots = 0;
                set_blaze_charged(m, false);
            }
            if *shots > 1 {
                let f = (d as f32).sqrt().sqrt() * 0.5;
                fx.push(Fx::Effect { id: 1009, x: m.b.pos.x as i32, y: m.b.pos.y as i32, z: m.b.pos.z as i32 });
                let ax = dx + m.rng.next_gaussian() * f as f64;
                let az = dz + m.rng.next_gaussian() * f as f64;
                let pos = (m.b.pos.x, m.b.pos.y + (h / 2.0) as f64 + 0.5, m.b.pos.z);
                fx.push(Fx::Fireball { by: m.eid, small: true, pos, accel: (ax, dy, az), power: 1, seed: m.rng.next_long() });
            }
        }
        m.look_at(&t, 10.0, 10.0);
    } else {
        m.nav.clear();
        set_move(m, t.pos.x, t.pos.y, t.pos.z, 1.0);
    }
}

fn set_move(m: &mut Mob, x: f64, y: f64, z: f64, speed: f64) {
    m.mv.x = x;
    m.mv.y = y;
    m.mv.z = z;
    m.mv.speed = speed;
    m.mv.active = true;
}

// ───────── 틱 끼움 ─────────

/// 몹별 m() 앞부분: 블레이즈 vl.m (떨어질 때 ×0.6)
pub fn pre_living(m: &mut Mob) {
    if m.kind == Kind::Blaze && !m.b.on_ground && m.b.vel.y < 0.0 {
        m.b.vel.y *= 0.6;
    }
}

/// E() updateAITasks (길 다음, 이동 도우미 앞): 피그맨 화남, 블레이즈 높이
pub fn update_ai_tasks(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match m.kind {
        Kind::PigZombie => {
            let child = m.child();
            let pos = m.b.pos;
            let a = angry(m);
            let (mut snd, mut reacquire) = (None, None);
            if let Extra::Nether(NExtra::PigZombie { anger, sound, hurt_by, .. }) = &mut m.x {
                // vw.E: 화났으면 공격 속도 덤 (+0.05, 아기는 빼고), 화 줄이기
                if *anger > 0 {
                    *anger -= 1;
                }
                if *sound > 0 {
                    *sound -= 1;
                    if *sound == 0 {
                        snd = Some(());
                    }
                }
                if *anger > 0 && m.revenge.is_none() {
                    reacquire = *hurt_by;
                }
            }
            m.attrs.speed = if a && !child { 0.23000000417232513 + 0.05 } else { 0.23000000417232513 };
            if snd.is_some() {
                let p = ((m.rng.next_float() - m.rng.next_float()) * 0.2 + 1.0) * 1.8;
                fx.push(Fx::Sound { name: "mob.zombiepig.zpigangry", x: pos.x, y: pos.y, z: pos.z, vol: 2.0, pitch: p });
            }
            if let Some(p) = reacquire {
                if c.ent(p).is_some_and(|e| e.alive) {
                    m.revenge = Some(p);
                    m.revenge_timer = m.ticks;
                    m.revenge_seq = m.ticks;
                    m.attacking_player = Some(p);
                    m.recently_hit = 100;
                }
            }
        }
        Kind::Blaze => {
            // vl.E: 젖으면 피해 1 (물), 100틱마다 높이 덤 0.5 + 가우스×3, 대상 눈이 더 높으면 위로
            if m.b.in_water || c.raining && c.can_see_sky(m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32) {
                let loot = c.mob_loot;
                super::living::attack_from(m, super::living::Source::Drown, 1.0, None, loot, fx);
            }
            let eye = m.eye_height() as f64;
            let t = target(m, c).map(|e| e.pos.y + e.eye);
            let Extra::Nether(NExtra::Blaze { off, timer, .. }) = &mut m.x else { return };
            *timer -= 1;
            if *timer <= 0 {
                *timer = 100;
                *off = 0.5 + m.rng.next_gaussian() as f32 * 3.0;
            }
            if let Some(ty) = t {
                if ty > m.b.pos.y + eye + *off as f64 {
                    m.b.vel.y += (0.3f32 as f64 - m.b.vel.y) * 0.3f32 as f64;
                    m.b.air_borne = true;
                }
            }
        }
        _ => {}
    }
}

/// 이동 도우미 대신 (가스트 vr.b.c). true 면 기본 도우미를 건너뛴다
pub fn update_move(m: &mut Mob, c: &Ctx) -> bool {
    if m.kind != Kind::Ghast {
        return false;
    }
    let Extra::Nether(NExtra::Ghast { mv: Some((tx, ty, tz)), mv_timer, .. }) = &mut m.x else { return true };
    let (tx, ty, tz) = (*tx, *ty, *tz);
    let (dx, dy, dz) = (tx - m.b.pos.x, ty - m.b.pos.y, tz - m.b.pos.z);
    let mut d = dx * dx + dy * dy + dz * dz;
    let t = *mv_timer;
    *mv_timer -= 1;
    if t <= 0 {
        let add = m.rng.next_int_n(5) + 2;
        if let Extra::Nether(NExtra::Ghast { mv_timer, .. }) = &mut m.x {
            *mv_timer += add;
        }
        d = (d.sqrt() as f32) as f64;
        if clear_path(m, c, tx, ty, tz, d) {
            m.b.vel.x += dx / d * 0.1;
            m.b.vel.y += dy / d * 0.1;
            m.b.vel.z += dz / d * 0.1;
        } else if let Extra::Nether(NExtra::Ghast { mv, .. }) = &mut m.x {
            *mv = None;
        }
    }
    true
}

/// vr.b.b: 상자를 한 칸씩 밀어 보며 블록에 안 닿는지
fn clear_path(m: &Mob, c: &Ctx, x: f64, y: f64, z: f64, d: f64) -> bool {
    let sx = (x - m.b.pos.x) / d;
    let sy = (y - m.b.pos.y) / d;
    let sz = (z - m.b.pos.z) / d;
    let mut bb = m.b.bb;
    let mut boxes = Vec::new();
    let mut i = 1.0;
    while i < d {
        bb = bb.offset(sx, sy, sz);
        boxes.clear();
        super::blocks::colliding_boxes(c.w, &bb, &mut boxes);
        if !boxes.is_empty() {
            return false;
        }
        i += 1.0;
    }
    true
}

/// pr.g moveEntityWithHeading 대신 (가스트: pq.g 나는 몸 — 무게 없음). true 면 기본 이동을 건너뛴다
pub fn custom_move(m: &mut Mob, c: &Ctx) -> bool {
    if m.kind != Kind::Ghast {
        return false;
    }
    let (yaw, s, f) = (m.yaw, m.move_strafe, m.move_forward);
    if m.b.in_water {
        m.b.move_flying(yaw, s, f, 0.02);
        let v = m.b.vel;
        m.b.move_entity(c.w, v.x, v.y, v.z);
        m.b.vel = DVec3::new(v.x * 0.800000011920929, v.y * 0.800000011920929, v.z * 0.800000011920929);
        m.b.vel = DVec3::new(m.b.vel.x, m.b.vel.y, m.b.vel.z);
    } else if m.b.in_lava(c.w) {
        m.b.move_flying(yaw, s, f, 0.02);
        let v = m.b.vel;
        m.b.move_entity(c.w, v.x, v.y, v.z);
        m.b.vel = DVec3::new(m.b.vel.x * 0.5, m.b.vel.y * 0.5, m.b.vel.z * 0.5);
    } else {
        let slip = |m: &Mob| {
            if m.b.on_ground {
                let b = c.block(m.b.pos.x.floor() as i32, (m.b.bb.min.y - 1.0).floor() as i32, m.b.pos.z.floor() as i32) >> 4;
                super::blocks::table().info(b << 4).slip * 0.91
            } else {
                0.91
            }
        };
        let f2 = slip(m);
        let f3 = 0.16277136 / (f2 * f2 * f2);
        m.b.move_flying(yaw, s, f, if m.b.on_ground { 0.1 * f3 } else { 0.02 });
        let f2 = slip(m) as f64;
        let v = m.b.vel;
        m.b.move_entity(c.w, v.x, v.y, v.z);
        m.b.vel = DVec3::new(m.b.vel.x * f2, m.b.vel.y * f2, m.b.vel.z * f2);
    }
    true
}

/// 맞음 (pr.a 앞): 피그맨은 플레이어에게 맞으면 화남 (vw.a(ow, float) → b(pk))
pub fn on_hurt(m: &mut Mob, player: Option<i32>) {
    let Some(p) = player else { return };
    if m.kind != Kind::PigZombie {
        return;
    }
    become_angry(m, p);
}

/// vw.b(pk): 화 400+rand(400), 소리 rand(40), 앙갚음 대상
pub fn become_angry(m: &mut Mob, target: i32) {
    let a = 400 + m.rng.next_int_n(400);
    let s = m.rng.next_int_n(40);
    if let Extra::Nether(NExtra::PigZombie { anger, sound, hurt_by, .. }) = &mut m.x {
        *anger = a;
        *sound = s;
        *hurt_by = Some(target);
    }
    m.revenge = Some(target);
    m.revenge_timer = m.ticks;
    m.revenge_seq = m.ticks;
}

/// HurtByTarget 도움 요청 (vw.b.a(py, pr)): 도우러 온 피그맨도 화낸다
pub fn on_help(m: &mut Mob, target: i32) {
    if m.kind == Kind::PigZombie {
        become_angry(m, target);
    }
}

/// 낙하 피해 없음 (pq.e / vl.e / vu.e 빈 메서드)
pub fn no_fall(k: Kind) -> bool {
    matches!(k, Kind::Ghast | Kind::Blaze | Kind::LavaSlime)
}

/// pk.ab isImmuneToFire
pub fn fire_immune(m: &Mob) -> bool {
    matches!(m.kind, Kind::PigZombie | Kind::Ghast | Kind::Blaze | Kind::LavaSlime) || matches!(m.x, Extra::Skeleton { kind: crate::mob::SkeletonKind::Wither, .. })
}

/// 몹별 b(boolean, int) dropFewItems. 다룬 종류면 true
pub fn drop_few(m: &mut Mob, hit: bool, looting: i32, fx: &mut Vec<Fx>) -> bool {
    let mut drop = |m: &mut Mob, id: i16, n: i32| {
        for _ in 0..n {
            fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: Item::new(id, 1, 0), vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
        }
    };
    match m.kind {
        Kind::PigZombie => {
            let n = m.rng.next_int_n(2 + looting);
            drop(m, 367, n);
            let n = m.rng.next_int_n(2 + looting);
            drop(m, 371, n);
        }
        Kind::LavaSlime => {
            if m.slime_size() > 1 {
                let mut n = m.rng.next_int_n(4) - 2;
                if looting > 0 {
                    n += m.rng.next_int_n(looting + 1);
                }
                drop(m, 378, n);
            }
        }
        Kind::Blaze => {
            if hit {
                let n = m.rng.next_int_n(2 + looting);
                drop(m, 369, n);
            }
        }
        Kind::Ghast => {
            let n = m.rng.next_int_n(2) + m.rng.next_int_n(1 + looting);
            drop(m, 370, n);
            let n = m.rng.next_int_n(3) + m.rng.next_int_n(1 + looting);
            drop(m, 289, n);
        }
        _ => return false,
    }
    true
}

/// bq addRandomDrop: 피그맨 금괴
pub fn rare_drop(m: &Mob) -> Option<i16> {
    (m.kind == Kind::PigZombie).then_some(266)
}

/// b_ experienceValue
pub fn xp_base(m: &Mob) -> Option<i32> {
    match m.kind {
        Kind::Blaze => Some(10),
        Kind::Ghast => Some(5),
        Kind::LavaSlime => Some(m.slime_size()),
        _ => None,
    }
}

/// 처음 스폰 (pu onInitialSpawn). 다룬 종류면 true
pub fn initial_spawn(m: &mut Mob, world_rng: &mut JRand, difficulty: u8, cd: f32, group: &mut Option<super::spawn::Group>) -> bool {
    match m.kind {
        Kind::PigZombie => {
            // we.a(ok, pu) (vw 는 장비 a(ok) 만 금칼로 바꾸고 m(false))
            let g = m.rng.next_gaussian() * 0.05;
            m.can_pick_up = m.rng.next_float() < 0.55 * cd;
            // vw 는 we 를 잇는다: 무리 자료 we.a 를 같이 쓴다 (주민 깃발은 vw.m 이 무시)
            let (child, _villager) = super::spawn::zombie_group(group, world_rng);
            if let Extra::Nether(NExtra::PigZombie { child: c, .. }) = &mut m.x {
                *c = child;
            }
            if child {
                m.refresh_size();
                super::spawn::chicken_jockey(m, world_rng, difficulty, cd);
            }
            m.nav.flags.break_doors = m.rng.next_float() < cd * 0.1;
            // vw.a(ok): 금칼 (갑옷 없음) + ps.b(ok) 마법 부여
            m.equipment[0] = Some(Item::new(283, 1, 0));
            super::spawn::enchant_equipment(m, cd);
            let add = m.rng.next_double() * 0.05f32 as f64;
            let mut follow = m.attrs.follow + add;
            let d0 = m.rng.next_double() * 1.5 * cd as f64;
            follow *= 1.0 + g;
            if d0 > 1.0 {
                follow *= 1.0 + d0;
            }
            m.attrs.follow = follow;
            if m.rng.next_float() < cd * 0.05 {
                // Leader zombie bonus (zombie.spawnReinforcements, 연산 0)
                m.reinforce += m.rng.next_double() * 0.25 + 0.5;
                let hp = m.rng.next_double() * 3.0 + 1.0;
                m.attrs.max_health *= 1.0 + hp;
                m.health = m.attrs.max_health as f32;
                m.nav.flags.break_doors = true;
            }
            true
        }
        Kind::Skeleton if in_nether() => {
            // wa.a(ok, pu): 네더면 rand(5) > 0 → 위더 스켈레톤 (근접, 돌칼, 공격력 4, 0.72×2.535, 불 면역)
            let g = m.rng.next_gaussian() * 0.05;
            m.attrs.follow *= 1.0 + g;
            if m.rng.next_int_n(5) > 0 {
                if let Extra::Skeleton { kind, .. } = &mut m.x {
                    *kind = crate::mob::SkeletonKind::Wither;
                }
                m.equipment[0] = Some(Item::new(272, 1, 0));
                m.attrs.attack = 4.0;
                m.refresh_size();
            } else {
                // wa.a(ok): 갑옷 (ps.a) + 활 + ps.b(ok) 마법 부여
                super::spawn::equip_armor(m, cd, difficulty);
                m.equipment[0] = Some(Item::new(261, 1, 0));
                super::spawn::enchant_equipment(m, cd);
            }
            m.can_pick_up = m.rng.next_float() < 0.55 * cd;
            true
        }
        _ => false,
    }
}

/// 몹 크기 (위더 스켈레톤 wa.a(int): 0.72 × 2.535)
pub fn size(m: &Mob) -> Option<(f32, f32)> {
    matches!(m.x, Extra::Skeleton { kind: crate::mob::SkeletonKind::Wither, .. }).then_some((0.72, 2.535))
}

/// 자연 스폰 조건 (bR getCanSpawnHere). 다룬 종류면 Some
pub fn can_spawn_here(m: &mut Mob, c: &Ctx) -> Option<bool> {
    Some(match m.kind {
        // vw.bR / vu.bR: 평화로움만 아니면 (빛·바닥 검사 없음)
        Kind::PigZombie | Kind::LavaSlime => c.difficulty != 0,
        // vr.bR: 1/20 이고 평화로움 아님
        Kind::Ghast => m.rng.next_int_n(20) == 0 && c.difficulty != 0,
        // vv.bR: 평화로움 아님 + 빛 (블레이즈 n_() = 늘 됨) + 길 무게 ≥ 0
        Kind::Blaze => {
            let (x, y, z) = (m.b.pos.x.floor() as i32, m.b.bb.min.y.floor() as i32, m.b.pos.z.floor() as i32);
            c.difficulty != 0 && m.path_weight(c, x, y, z) >= 0.0
        }
        _ => return None,
    })
}

/// 위더 스켈레톤 때림 (wa.r): 위더 효과 10초
pub fn wither_hit(m: &Mob) -> bool {
    matches!(m.x, Extra::Skeleton { kind: crate::mob::SkeletonKind::Wither, .. })
}

pub fn read_nbt(t: &Compound, m: &mut Mob) {
    match &mut m.x {
        Extra::Nether(NExtra::PigZombie { child, anger, .. }) => {
            *child = t.boolean("IsBaby");
            *anger = t.int("Anger") as i32;
        }
        Extra::Nether(NExtra::Ghast { power, .. }) => {
            if t.has("ExplosionPower") {
                *power = t.int("ExplosionPower") as i32;
            }
        }
        _ => {}
    }
    if matches!(m.x, Extra::Nether(NExtra::PigZombie { child: true, .. })) {
        m.refresh_size();
    }
}

pub fn write_nbt(m: &Mob, t: &mut Compound) {
    match &m.x {
        Extra::Nether(NExtra::PigZombie { child, anger, .. }) => {
            t.set("IsBaby", Tag::Byte(*child as i8));
            t.set("IsVillager", Tag::Byte(0));
            t.set("ConversionTime", Tag::Int(-1));
            t.set("CanBreakDoors", Tag::Byte(m.nav.flags.break_doors as i8));
            t.set("Anger", Tag::Short(*anger as i16));
            // 정품은 때린 플레이어 UUID — 여기선 eid 만 들고 있어 빈 칸 (다른 점)
            t.set("HurtBy", Tag::Str(String::new()));
        }
        Extra::Nether(NExtra::Ghast { power, .. }) => t.set("ExplosionPower", Tag::Int(*power)),
        _ => {}
    }
}

/// DataWatcher: 피그맨 (we 12 아기·13 마을사람·14 바뀜), 블레이즈 16 (불), 가스트 16 (공격)
pub fn write_meta(o: &mut Out, m: &Mob) {
    match &m.x {
        Extra::Nether(NExtra::PigZombie { child, .. }) => {
            o.u8(12).i8(*child as i8);
            o.u8(13).i8(0);
            o.u8(14).i8(0);
        }
        Extra::Nether(NExtra::Blaze { charged, .. }) => {
            o.u8(16).i8(*charged as i8);
        }
        Extra::Nether(NExtra::Ghast { attacking, .. }) => {
            o.u8(16).i8(*attacking as i8);
        }
        _ => {}
    }
}

/// 마그마 큐브 (vu) 가 슬라임 (wb) 과 다른 숫자
pub mod magma {
    use super::*;
    /// vu.cg getJumpDelay = 슬라임 × 4
    pub fn jump_delay(m: &Mob, d: i32) -> i32 {
        if m.kind == Kind::LavaSlime {
            d * 4
        } else {
            d
        }
    }
    /// vu.ck 뛰는 소리
    pub fn jump_sound(m: &Mob) -> &'static str {
        let big = m.slime_size() > 1;
        match (m.kind == Kind::LavaSlime, big) {
            (true, true) => "mob.magmacube.big",
            (true, false) => "mob.magmacube.small",
            (false, true) => "mob.slime.big",
            (false, false) => "mob.slime.small",
        }
    }
    /// vu.cj getAttackStrength = 크기 + 2, vu.ci canDamagePlayer = 늘
    pub fn attack(m: &Mob) -> Option<f32> {
        let size = m.slime_size();
        if m.kind == Kind::LavaSlime {
            Some((size + 2) as f32)
        } else if size > 1 {
            Some(size as f32)
        } else {
            None
        }
    }
    /// vu.bH handleJumpLava: 0.22 + 크기 × 0.05
    pub fn lava_jump(m: &Mob) -> Option<f64> {
        (m.kind == Kind::LavaSlime).then(|| (0.22f32 + m.slime_size() as f32 * 0.05) as f64)
    }
}

#[cfg(test)]
#[path = "nether_tests.rs"]
mod nether_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_vector_matches_yaw() {
        // yaw 0 = 남쪽 (+z), pitch 0
        let v = look_vec(0.0, 0.0);
        assert!(v.0.abs() < 1e-3 && (v.2 - 1.0).abs() < 1e-3 && v.1.abs() < 1e-6, "{v:?}");
        let v = look_vec(0.0, 90.0);
        assert!((v.0 + 1.0).abs() < 1e-3, "yaw 90 = 서쪽 {v:?}");
    }
}
