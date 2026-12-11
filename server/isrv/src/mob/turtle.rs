//! ---- raid1165 ---- 1.16.5 거북 알 (정품 bax Turtle · bax.a TurtleBreedGoal · bax.b TurtleGoHomeGoal · bax.d TurtleLayEggGoal(awj MoveToBlockGoal) · cbf TurtleEggBlock · bej.a ZombieAttackTurtleEggGoal).
//! 1.16.5 서버에서만.
//!
//! - 교미(bax.a.g): 아기 대신 **그 거북이 알을 품음**(HasEgg) · 둘 다 사랑 끝 · 경험치 1..7 (번식 통계는 Fx::Bred 그대로).
//! - 집 돌아가기(bax.b, 우선순위 4): 알을 품고 집에서 9 칸 밖이면 집 모래 해변으로 이동 (`going_home = true`).
//! - 알 낳기(bax.d, 우선순위 1): 알을 품고 집 9 안(거리² < 81)일 때 · awj 찾기 16·세로 1 — 위가 비고 그 칸이 모래(aed.C sand 태그)인 칸 ·
//!   닿으면(물 밖) 낳는 중 켜고 200 틱 넘으면 소리 entity.turtle.lay_egg (BLOCKS 0.3) · 그 위에 turtle_egg eggs rand(4)+1 · 알·낳는 중 끔 · 사랑 600.
//!   낳는 동안 5 틱마다 아래가 모래면 2001 (모래 조각).
//! - 알 무작위 틱(cbf.b): 모래 위 · 시각 0.65..0.69 거나 1/500 → hatch < 2 면 +1 (entity.turtle.egg_crack) 아니면 entity.turtle.egg_hatch ·
//!   블록 지움 · 알마다 2001 + 아기 거북(나이 −24000, 집 = 그 칸, x+0.3+i·0.2, z+0.3).
//! - 좀비·드라운드·허스크 알 밟기(bej.a / axc RemoveBlockGoal, 우선순위 4): mobGriefing 켜짐일 때 반경 24·세로 3 안 거북 알을 찾아
//!   위로 뛰며(vel.y = 0.2) 금 가기(entity.turtle.egg_crack) → 60 틱마다 알 1개씩 깨뜨림(entity.turtle.egg_break).

use super::m16::{st, st_mut, N16};
use super::phys::DVec3;
use super::rand::JRand;
use super::{Ctx, Extra, Fx, Kind, Mob};
use crate::server::Server;

pub fn is_turtle(k: Kind) -> bool {
    k == Kind::M16(N16::Turtle)
}

/// 좀비·허스크(Kind::Zombie)·드라운드(N16::Drowned)가 거북 알을 밟는다.
pub fn can_trample_egg(k: Kind) -> bool {
    matches!(k, Kind::Zombie | Kind::M16(N16::Drowned))
}

fn egg_block() -> Option<&'static crate::flat::Blk> {
    crate::flat::block("turtle_egg")
}

pub fn is_egg(raw: u16) -> bool {
    crate::flat::ext(raw).is_some_and(|(b, _)| b.local() == "turtle_egg")
}

/// cbf.b isSand: aed.C (sand 태그 = 모래·붉은 모래 — 1.8 12 둘 다)
pub fn is_sand(raw: u16) -> bool {
    raw >> 4 == 12
}

/// 거북 알 상태의 (eggs 1..=4, hatch 0..=2) 조회
pub fn egg_props(raw: u16) -> Option<(i32, i32)> {
    let (b, i) = crate::flat::ext(raw)?;
    if b.local() != "turtle_egg" {
        return None;
    }
    let eggs: i32 = b.get(i, "eggs").and_then(|v| v.parse().ok()).unwrap_or(1);
    let hatch: i32 = b.get(i, "hatch").and_then(|v| v.parse().ok()).unwrap_or(0);
    Some((eggs, hatch))
}

/// turtle_egg[eggs=1..=4, hatch=0..=2] 블록 상태 생성
pub fn egg_state(eggs: i32, hatch: i32) -> Option<u16> {
    let b = egg_block()?;
    let eggs = eggs.clamp(1, 4);
    let hatch = hatch.clamp(0, 2);
    let i = b.with(b.with(0, "eggs", &eggs.to_string()), "hatch", &hatch.to_string());
    Some(b.raw(i))
}

/// 무작위 틱 1회 부화 진행:
/// - `None`: 거북 알이 아님
/// - `Some(Some(next))`: hatch + 1 된 다음 상태
/// - `Some(None)`: hatch == 2 에서 부화 완료(블록 제거 + 아기 생성)
pub fn next_hatch_state(raw: u16) -> Option<Option<u16>> {
    let (eggs, hatch) = egg_props(raw)?;
    if hatch < 2 {
        Some(egg_state(eggs, hatch + 1))
    } else {
        Some(None)
    }
}

/// 알 1개 깨짐(밟기/파괴):
/// - `None`: 거북 알이 아님
/// - `Some(Some(next))`: eggs - 1 된 다음 상태 (hatch 유지)
/// - `Some(None)`: 마지막 알이 깨짐(공기 0)
pub fn decrease_egg_state(raw: u16) -> Option<Option<u16>> {
    let (eggs, hatch) = egg_props(raw)?;
    if eggs > 1 {
        Some(egg_state(eggs - 1, hatch))
    } else {
        Some(None)
    }
}

/// cbf.a(brx) TurtleEggBlock.shouldUpdateHatchLevel:
/// 천체각(celestial_angle) 0.65..0.69 (새벽/늦은 밤) 이면 항상 참, 그 외에는 1/500 확률.
pub fn should_update_hatch_level(day_time: i64, rng: &mut JRand) -> bool {
    let f = super::celestial_angle(day_time);
    (f < 0.69 && f > 0.65) || rng.next_int_n(500) == 0
}

fn has_egg(m: &Mob) -> bool {
    st(m).is_some_and(|s| s.has_egg)
}

fn home(m: &Mob) -> (i32, i32, i32) {
    st(m).map(|s| s.home).unwrap_or((0, 0, 0))
}

/// Vec3i.closerThan(Position, d): 칸 가운데 맞춤 거리² < d²
fn closer(p: (i32, i32, i32), at: DVec3, d: f64) -> bool {
    let (dx, dy, dz) = (p.0 as f64 + 0.5 - at.x, p.1 as f64 + 0.5 - at.y, p.2 as f64 + 0.5 - at.z);
    dx * dx + dy * dy + dz * dz < d * d
}

/// bax.a.g breed (ai.rs breed 대신, 1.16.5 서버 거북만): 참이면 아기를 안 만듦
pub fn breed(m: &mut Mob, mate: i32, fx: &mut Vec<Fx>, mob_loot: bool) -> bool {
    if !crate::flat::on() || !is_turtle(m.kind) {
        return false;
    }
    if let Some(s) = st_mut(m) {
        s.has_egg = true;
    }
    m.meta_dirty = true;
    // aoi.eT resetLove: 사랑 0 (나이는 안 건드림 — 정품 bax.a 는 setAge 를 안 부름)
    let cause = if let Extra::Animal(a) = &mut m.x {
        a.in_love = 0;
        a.love_cause
    } else {
        None
    };
    fx.push(Fx::Bred { mate, cause, cow: false });
    fx.push(Fx::SetTarget { eid: mate, target: i32::MIN + 1 });
    if mob_loot {
        let n = m.rng.next_int_n(7) + 1;
        fx.push(Fx::Xp { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, amount: n });
    }
    true
}

// ───────── bax.b TurtleGoHomeGoal (집 해변으로 돌아가기) ─────────

#[derive(Clone, Debug, Default)]
pub struct GoHome {
    stuck: bool,
    close_ticks: i32,
    recalc: i32,
}

pub fn new_go_home() -> GoHome {
    GoHome::default()
}

fn set_going_home(m: &mut Mob, on: bool) {
    if let Some(s) = st_mut(m) {
        if s.going_home != on {
            s.going_home = on;
            m.meta_dirty = true;
        }
    }
}

fn step_toward_home(m: &mut Mob, c: &Ctx) {
    let h = home(m);
    let hx = h.0 as f64 + 0.5;
    let hy = h.1 as f64;
    let hz = h.2 as f64 + 0.5;
    let dx = hx - m.b.pos.x;
    let dz = hz - m.b.pos.z;
    let dist = (dx * dx + dz * dz).sqrt();
    let (tx, tz) = if dist > 16.0 {
        (m.b.pos.x + dx / dist * 16.0, m.b.pos.z + dz / dist * 16.0)
    } else {
        (hx, hz)
    };
    m.move_to(c, tx, hy, tz, 1.0);
}

/// bax.b.a canUse
pub fn go_home_should(_t: &mut GoHome, m: &mut Mob) -> bool {
    if m.child() {
        return false;
    }
    let h = home(m);
    if has_egg(m) {
        return !closer(h, m.b.pos, 9.0);
    }
    m.rng.next_int_n(700) == 0 && !closer(h, m.b.pos, 64.0)
}

/// bax.b.b canContinueToUse
pub fn go_home_cont(t: &mut GoHome, m: &mut Mob) -> bool {
    !closer(home(m), m.b.pos, 7.0) && !t.stuck && t.close_ticks <= 600
}

/// bax.b.c start
pub fn go_home_start(t: &mut GoHome, m: &mut Mob, c: &Ctx) {
    set_going_home(m, true);
    t.stuck = false;
    t.close_ticks = 0;
    t.recalc = 0;
    step_toward_home(m, c);
}

/// bax.b.d stop
pub fn go_home_reset(t: &mut GoHome, m: &mut Mob) {
    set_going_home(m, false);
    t.stuck = false;
    t.close_ticks = 0;
    t.recalc = 0;
}

/// bax.b.e tick
pub fn go_home_update(t: &mut GoHome, m: &mut Mob, c: &Ctx) {
    let h = home(m);
    if closer(h, m.b.pos, 16.0) {
        t.close_ticks += 1;
    }
    if m.nav.no_path() {
        if t.recalc > 0 {
            t.recalc -= 1;
        } else {
            step_toward_home(m, c);
            t.recalc = 20;
            if m.nav.no_path() && t.close_ticks > 200 {
                t.stuck = true;
            }
        }
    }
}

// ───────── bax.d TurtleLayEggGoal (모래 파기 · 알 낳기) ─────────

#[derive(Clone, Debug, Default)]
pub struct LayEgg {
    /// awj.b nextStartTick · c tryTicks · d maxStayTicks · e blockPos · g reachedTarget
    next: i32,
    tries: i32,
    stay: i32,
    target: Option<(i32, i32, i32)>,
    reached: bool,
    /// bax.bv layEggCounter
    counter: i32,
}

pub fn new_task() -> LayEgg {
    LayEgg::default()
}

/// awj.a(brz, fx) isValidTarget: 위가 비고 모래
fn valid(c: &Ctx, p: (i32, i32, i32)) -> bool {
    c.w.get(p.0, p.1 + 1, p.2) >> 4 == 0 && is_sand(c.w.get(p.0, p.1, p.2))
}

/// awj.m findNearestBlock (찾기 16 · 세로 1, 정품 차례: k 0,1,-1 · 반지름 l 0.. · x −l..l, z 는 가장자리만 아닌 꼴)
fn find(m: &Mob, c: &Ctx) -> Option<(i32, i32, i32)> {
    let b = (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32);
    let (range, vert) = (16, 1);
    let mut k = 0;
    while k <= vert {
        for l in 0..range {
            let mut x = 0;
            while x <= l {
                let mut z = if x < l && x > -l { l } else { 0 };
                while z <= l {
                    let p = (b.0 + x, b.1 + k - 1, b.2 + z);
                    if valid(c, p) {
                        return Some(p);
                    }
                    z = if z > 0 { -z } else { 1 - z };
                }
                x = if x > 0 { -x } else { 1 - x };
            }
        }
        k = if k > 0 { -k } else { 1 - k };
    }
    None
}

pub fn should(t: &mut LayEgg, m: &mut Mob, c: &Ctx) -> bool {
    if !has_egg(m) || !closer(home(m), m.b.pos, 9.0) {
        return false;
    }
    if t.next > 0 {
        t.next -= 1;
        return false;
    }
    t.next = 200 + m.rng.next_int_n(200);
    t.target = find(m, c);
    t.target.is_some()
}

pub fn cont(t: &mut LayEgg, m: &mut Mob, c: &Ctx) -> bool {
    t.tries >= -t.stay && t.tries <= 1200 && t.target.is_some_and(|p| valid(c, p)) && has_egg(m) && closer(home(m), m.b.pos, 9.0)
}

pub fn start(t: &mut LayEgg, m: &mut Mob, c: &Ctx) {
    if let Some(p) = t.target {
        m.move_to(c, p.0 as f64 + 0.5, p.1 as f64 + 1.0, p.2 as f64 + 0.5, 1.0);
    }
    t.tries = 0;
    let a = m.rng.next_int_n(1200) + 1200;
    t.stay = m.rng.next_int_n(a) + 1200;
}

pub fn reset(t: &mut LayEgg, m: &mut Mob) {
    t.reached = false;
    t.counter = 0;
    set_laying(m, false);
}

pub fn update(t: &mut LayEgg, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    let Some(p) = t.target else { return };
    // awj.e: 위 칸이 1.0 안이 아니면 다가감 (40 틱마다 길 다시)
    if !closer((p.0, p.1 + 1, p.2), m.b.pos, 1.0) {
        t.reached = false;
        t.tries += 1;
        if t.tries % 40 == 0 {
            m.move_to(c, p.0 as f64 + 0.5, p.1 as f64 + 1.0, p.2 as f64 + 0.5, 1.0);
        }
    } else {
        t.reached = true;
        t.tries -= 1;
    }
    // bax.d.e
    if !m.b.in_water && t.reached {
        if t.counter < 1 {
            t.counter = 1;
            set_laying(m, true);
        } else if t.counter > 200 {
            let pitch = 0.9 + m.rng.next_float() * 0.2;
            fx.push(Fx::Sound { name: "entity.turtle.lay_egg", x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: 0.3, pitch });
            let n = m.rng.next_int_n(4) + 1;
            if let Some(state) = egg_state(n, 0) {
                fx.push(Fx::SetBlock { x: p.0, y: p.1 + 1, z: p.2, state, effect: false });
            }
            if let Some(s) = st_mut(m) {
                s.has_egg = false;
            }
            t.counter = 0;
            set_laying(m, false);
            if let Extra::Animal(a) = &mut m.x {
                a.in_love = 600;
            }
        }
        if t.counter >= 1 {
            t.counter += 1;
            // bax.k aiStep: 낳는 중 5 틱마다 아래가 모래면 2001 (모래 조각 + 소리)
            if t.counter % 5 == 0 && is_sand(c.w.get(m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32 - 1, m.b.pos.z.floor() as i32)) {
                fx.push(Fx::EffectData { id: 2001, x: m.b.pos.x.floor() as i32, y: m.b.pos.y.floor() as i32, z: m.b.pos.z.floor() as i32, data: 12 });
            }
        }
    }
}

fn set_laying(m: &mut Mob, on: bool) {
    if let Some(s) = st_mut(m) {
        if s.laying_egg != on {
            s.laying_egg = on;
            m.meta_dirty = true;
        }
    }
}

// ───────── bej.a ZombieAttackTurtleEggGoal / axc RemoveBlockGoal (알 밟기) ─────────

#[derive(Clone, Debug, Default)]
pub struct TrampleEgg {
    next: i32,
    tries: i32,
    stay: i32,
    target: Option<(i32, i32, i32)>,
    reached: bool,
    counter: i32,
}

pub fn new_trample_egg() -> TrampleEgg {
    TrampleEgg::default()
}

/// axc.a isValidTarget: 거북 알이고 위 2칸이 비어 있어야 밟을 수 있음
fn trample_valid(c: &Ctx, p: (i32, i32, i32)) -> bool {
    is_egg(c.w.get(p.0, p.1, p.2)) && c.w.get(p.0, p.1 + 1, p.2) >> 4 == 0 && c.w.get(p.0, p.1 + 2, p.2) >> 4 == 0
}

/// axc findNearestBlock (반경 24 · 세로 3)
fn find_egg(m: &Mob, c: &Ctx) -> Option<(i32, i32, i32)> {
    let b = (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32);
    let (range, vert) = (24, 3);
    let mut k = 0;
    while k <= vert {
        for l in 0..range {
            let mut x = 0;
            while x <= l {
                let mut z = if x < l && x > -l { l } else { 0 };
                while z <= l {
                    let p = (b.0 + x, b.1 + k, b.2 + z);
                    if trample_valid(c, p) {
                        return Some(p);
                    }
                    z = if z > 0 { -z } else { 1 - z };
                }
                x = if x > 0 { -x } else { 1 - x };
            }
        }
        k = if k > 0 { -k } else { 1 - k };
    }
    None
}

pub fn trample_should(t: &mut TrampleEgg, m: &mut Mob, c: &Ctx) -> bool {
    if !crate::flat::on() || !c.griefing || !can_trample_egg(m.kind) {
        return false;
    }
    if t.next > 0 {
        t.next -= 1;
        return false;
    }
    t.target = find_egg(m, c);
    if t.target.is_some() {
        t.next = 20;
        true
    } else {
        t.next = 200 + m.rng.next_int_n(200);
        false
    }
}

pub fn trample_cont(t: &mut TrampleEgg, c: &Ctx) -> bool {
    c.griefing && t.tries >= -t.stay && t.tries <= 1200 && t.target.is_some_and(|p| trample_valid(c, p))
}

pub fn trample_start(t: &mut TrampleEgg, m: &mut Mob, c: &Ctx) {
    if let Some(p) = t.target {
        m.move_to(c, p.0 as f64 + 0.5, p.1 as f64 + 1.0, p.2 as f64 + 0.5, 1.0);
    }
    t.tries = 0;
    let a = m.rng.next_int_n(1200) + 1200;
    t.stay = m.rng.next_int_n(a) + 1200;
    t.counter = 0;
    t.reached = false;
}

pub fn trample_reset(t: &mut TrampleEgg) {
    t.reached = false;
    t.counter = 0;
}

pub fn trample_update(t: &mut TrampleEgg, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    let Some(p) = t.target else { return };
    if !(closer((p.0, p.1 + 1, p.2), m.b.pos, 1.14) || closer(p, m.b.pos, 1.14)) {
        t.reached = false;
        t.tries += 1;
        if t.tries % 40 == 0 {
            m.move_to(c, p.0 as f64 + 0.5, p.1 as f64 + 1.0, p.2 as f64 + 0.5, 1.0);
        }
        return;
    }
    t.reached = true;
    t.tries -= 1;
    let raw = c.w.get(p.0, p.1, p.2);
    let Some(dec) = decrease_egg_state(raw) else {
        t.target = None;
        return;
    };
    // axc.e tick: 2 틱마다 뛰기 · 0/6 틱마다 금 가는 소리 · 60 틱 넘으면 알 1개 깨뜨림
    if t.counter % 2 == 0 {
        m.b.vel.y = 0.2;
    }
    if t.counter == 0 || (t.counter > 0 && t.counter % 6 == 0) {
        let pitch = 0.9 + m.rng.next_float() * 0.2;
        fx.push(Fx::Sound { name: "entity.turtle.egg_crack", x: p.0 as f64 + 0.5, y: p.1 as f64 + 0.5, z: p.2 as f64 + 0.5, vol: 0.7, pitch });
    }
    t.counter += 1;
    if t.counter > 60 {
        let pitch = 0.9 + m.rng.next_float() * 0.2;
        fx.push(Fx::Sound { name: "entity.turtle.egg_break", x: p.0 as f64 + 0.5, y: p.1 as f64 + 0.5, z: p.2 as f64 + 0.5, vol: 0.7, pitch });
        let next = dec.unwrap_or(0);
        fx.push(Fx::SetBlock { x: p.0, y: p.1, z: p.2, state: next, effect: false });
        t.counter = 0;
        if next == 0 {
            t.target = None;
        }
    }
}

// ───────── cbf.b TurtleEggBlock randomTick ─────────

/// cbf.b randomTick
pub fn egg_random_tick(srv: &mut Server, x: i32, y: i32, z: i32, raw: u16) {
    let Some((eggs, _)) = egg_props(raw) else { return };
    if !is_sand(srv.world.get(x, y - 1, z)) {
        return;
    }
    if !should_update_hatch_level(srv.level.day_time(), srv.mobs.rng()) {
        return;
    }
    let Some(next) = next_hatch_state(raw) else { return };
    let pitch = 0.9 + srv.mobs.rng().next_float() * 0.2;
    if let Some(next_raw) = next {
        super::sound(srv, "entity.turtle.egg_crack", x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, 0.7, pitch);
        crate::tick::set_block(srv, x, y, z, next_raw);
    } else {
        super::sound(srv, "entity.turtle.egg_hatch", x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, 0.7, pitch);
        crate::tick::set_block(srv, x, y, z, 0);
        for k in 0..eggs {
            // 2001 의 블록은 확장 블록이라 1.12 사슬(state16_of_12)로 못 감 — 1.16 LevelEvent(0x21) 를 직접
            let mut o = crate::proto::Out::id(0x21);
            o.i32(2001).i64(pos14(x, y, z)).i32(crate::flat::state16(raw) as i32).bool(false);
            for p in srv.players.iter().filter(|p| p.joined) {
                p.conn.send(crate::v1165::wire::raw16(crate::proto::Out(o.0.clone())));
            }
            let seed = srv.mobs.rng().next_long();
            let mut t = Mob::new(Kind::M16(N16::Turtle), x as f64 + 0.3 + k as f64 * 0.2, y as f64, z as f64 + 0.3, seed);
            t.set_age(-24000);
            if let Some(s) = st_mut(&mut t) {
                s.home = (x, y, z);
            }
            t.place(x as f64 + 0.3 + k as f64 * 0.2, y as f64, z as f64 + 0.3, 0.0, 0.0);
            super::add(srv, t);
        }
    }
}

fn pos14(x: i32, y: i32, z: i32) -> i64 {
    (((x as i64) & 0x3FFFFFF) << 38) | (((z as i64) & 0x3FFFFFF) << 12) | ((y as i64) & 0xFFF)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::test_server;
    use crate::ver::{set_current, SrvVer};

    fn ctx<'a>(w: &'a crate::world::World, griefing: bool) -> Ctx<'a> {
        Ctx { w, ents: &[], tick: 1, day_time: 18000, raining: false, difficulty: 2, griefing, mob_loot: true, sky_sub: 0, cramming: 0 }
    }

    #[test]
    fn egg_hatch_and_decrease_progression() {
        set_current(SrvVer::V1_16_5);
        let s0 = egg_state(3, 0).expect("turtle_egg state");
        assert!(is_egg(s0));
        assert_eq!(egg_props(s0), Some((3, 0)));

        // hatch 0 -> 1 -> 2 -> None (hatch complete)
        let s1 = next_hatch_state(s0).unwrap().unwrap();
        assert_eq!(egg_props(s1), Some((3, 1)));
        let s2 = next_hatch_state(s1).unwrap().unwrap();
        assert_eq!(egg_props(s2), Some((3, 2)));
        assert_eq!(next_hatch_state(s2), Some(None));

        // decrease eggs 3 -> 2 -> 1 -> None (broken), preserving hatch
        let d2 = decrease_egg_state(s1).unwrap().unwrap();
        assert_eq!(egg_props(d2), Some((2, 1)));
        let d1 = decrease_egg_state(d2).unwrap().unwrap();
        assert_eq!(egg_props(d1), Some((1, 1)));
        assert_eq!(decrease_egg_state(d1), Some(None));

        // non-egg returns None
        assert_eq!(next_hatch_state(12 << 4), None);
        assert_eq!(decrease_egg_state(12 << 4), None);
    }

    #[test]
    fn night_vs_day_hatch_probability() {
        // day_time = 21600 -> celestial_angle ~0.6756 (inside 0.65..0.69): always true
        let mut rng_night = JRand::new(12345);
        let mut night_hits = 0;
        for _ in 0..100 {
            if should_update_hatch_level(21600, &mut rng_night) {
                night_hits += 1;
            }
        }
        assert_eq!(night_hits, 100, "pre-dawn window (0.65..0.69) always updates hatch level");

        // day_time = 6000 (noon) -> celestial_angle ~0.0: 1/500 chance
        let mut rng_day = JRand::new(12345);
        let mut day_hits = 0;
        for _ in 0..2000 {
            if should_update_hatch_level(6000, &mut rng_day) {
                day_hits += 1;
            }
        }
        assert!(day_hits < 30, "noon hatch rate should be ~1/500, got {day_hits}/2000");
    }

    #[test]
    fn turtle_go_home_and_lay_egg_transition() {
        set_current(SrvVer::V1_16_5);
        let mut srv = test_server("turtle-lay-unit", 2);
        srv.props.ver = SrvVer::V1_16_5;
        srv.world.load_chunk(0, 0);
        // Sand beach at y=4, air above at y=5
        for x in -4..=4 {
            for z in -4..=4 {
                srv.world.set(x, 4, z, 12 << 4);
                srv.world.set(x, 5, z, 0);
                srv.world.set(x, 6, z, 0);
            }
        }
        let mut m = Mob::new(Kind::M16(N16::Turtle), 20.5, 5.0, 0.5, 7);
        if let Some(s) = st_mut(&mut m) {
            s.home = (0, 5, 0);
        }
        let mut fx = Vec::new();
        assert!(breed(&mut m, 42, &mut fx, true));
        assert!(has_egg(&m));

        // Far from home (>9 blocks): GoHome activates, LayEgg does not
        let mut gh = new_go_home();
        assert!(go_home_should(&mut gh, &mut m));
        let c = ctx(&srv.world, true);
        go_home_start(&mut gh, &mut m, &c);
        assert!(st(&m).unwrap().going_home);
        go_home_reset(&mut gh, &mut m);
        assert!(!st(&m).unwrap().going_home);

        // Move turtle back to home sand beach
        m.b.pos = DVec3::new(0.5, 5.0, 0.5);
        assert!(!go_home_should(&mut gh, &mut m));

        let mut lay = new_task();
        assert!(should(&mut lay, &mut m, &c));
        start(&mut lay, &mut m, &c);
        lay.target = Some((0, 4, 0));

        // Tick through digging (201+ ticks) until eggs are laid
        fx.clear();
        for _ in 0..210 {
            update(&mut lay, &mut m, &c, &mut fx);
            if !has_egg(&m) {
                break;
            }
        }
        assert!(!has_egg(&m), "has_egg cleared after laying");
        assert!(!st(&m).unwrap().laying_egg, "laying_egg cleared after laying");
        assert!(fx.iter().any(|f| matches!(f, Fx::EffectData { id: 2001, data: 12, .. })), "sand digging particles emitted");
        assert!(fx.iter().any(|f| matches!(f, Fx::Sound { name: "entity.turtle.lay_egg", .. })), "lay_egg sound emitted");
        let placed = fx.iter().find_map(|f| match *f {
            Fx::SetBlock { x: 0, y: 5, z: 0, state, .. } => Some(state),
            _ => None,
        });
        let raw = placed.expect("turtle_egg block placed on sand");
        let (eggs, hatch) = egg_props(raw).expect("valid turtle_egg props");
        assert!((1..=4).contains(&eggs));
        assert_eq!(hatch, 0);
    }

    #[test]
    fn zombie_drowned_trample_egg_goal() {
        set_current(SrvVer::V1_16_5);
        assert!(can_trample_egg(Kind::Zombie));
        assert!(can_trample_egg(Kind::M16(N16::Drowned)));
        assert!(!can_trample_egg(Kind::M16(N16::Turtle)));
        assert!(!can_trample_egg(Kind::Cow));

        let mut srv = test_server("turtle-trample-unit", 2);
        srv.props.ver = SrvVer::V1_16_5;
        srv.world.load_chunk(0, 0);
        srv.world.set(0, 4, 0, 12 << 4);
        let two_eggs = egg_state(2, 0).unwrap();
        srv.world.set(0, 5, 0, two_eggs);
        srv.world.set(0, 6, 0, 0);
        srv.world.set(0, 7, 0, 0);

        let mut z = Mob::new(Kind::Zombie, 0.5, 5.0, 0.5, 11);
        assert!(z.tasks.entries.iter().any(|e| e.pri == 4 && matches!(e.task, super::super::ai::Task::M16(super::super::m16::T16::TrampleEgg(_)))));

        let d = Mob::new(Kind::M16(N16::Drowned), 0.5, 5.0, 0.5, 12);
        assert!(d.tasks.entries.iter().any(|e| e.pri == 4 && matches!(e.task, super::super::ai::Task::M16(super::super::m16::T16::TrampleEgg(_)))));

        // Respects mobGriefing = false
        let mut tr = new_trample_egg();
        let c_no_grief = ctx(&srv.world, false);
        assert!(!trample_should(&mut tr, &mut z, &c_no_grief));

        // Finds egg and tramples 2 eggs -> 1 egg -> air
        let c = ctx(&srv.world, true);
        assert!(trample_should(&mut tr, &mut z, &c));
        assert_eq!(tr.target, Some((0, 5, 0)));
        trample_start(&mut tr, &mut z, &c);

        let mut fx = Vec::new();
        for _ in 0..65 {
            trample_update(&mut tr, &mut z, &c, &mut fx);
        }
        assert!(fx.iter().any(|f| matches!(f, Fx::Sound { name: "entity.turtle.egg_crack", .. })), "crack sound while jumping");
        assert!(fx.iter().any(|f| matches!(f, Fx::Sound { name: "entity.turtle.egg_break", .. })), "break sound after 60 ticks");
        let after_first = fx.iter().find_map(|f| match *f {
            Fx::SetBlock { x: 0, y: 5, z: 0, state, .. } => Some(state),
            _ => None,
        }).expect("egg count decremented");
        assert_eq!(egg_props(after_first), Some((1, 0)));

        // Apply first break to world and trample the last egg -> air (0)
        srv.world.set(0, 5, 0, after_first);
        let c2 = ctx(&srv.world, true);
        fx.clear();
        for _ in 0..65 {
            trample_update(&mut tr, &mut z, &c2, &mut fx);
        }
        assert!(fx.iter().any(|f| matches!(f, Fx::SetBlock { x: 0, y: 5, z: 0, state: 0, .. })), "last egg destroyed to air");
        assert!(tr.target.is_none());
    }
}

