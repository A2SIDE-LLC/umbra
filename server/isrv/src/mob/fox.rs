//! ---- sp1165 ---- 1.16.5 여우 (정품 bah Fox · bah.t SleepGoal · bah.r PerchAndSearchGoal · bah.u StalkPreyGoal ·
//! bah.o FoxPounceGoal · bah.d FoxBehaviorGoal(g/h) · bah.c 깨우는 것 판정 · bah.j/fd/fc). 1.16.5 서버에서만.
//!
//! 옮긴 것:
//! - 깃발(bah bp, 메타 17 = m16 State.flags): 1 앉기 · 4 웅크리기 · 8 관심(고개 갸웃) · 16 덮치기 · 32 잠 · 64 처박힘 · 128 지키기.
//! - bah.t 잠(우선순위 7, 이동|보기|뛰기): 입력 0 · 쉼(rand 140) 끝 · 낮 · 머리 위 하늘 못 봄 · 12/6/12 안에 깨우는 것(bah.c) 없음.
//!   시작: 앉기·웅크리기·관심·뛰기 끔 · 잠 켬 · 길 지움. 끝: 쉼 rand 140 · 깃발 전부 끔(fd).
//! - bah.r 앉아 둘러보기(13, 이동|보기): 맞은 적 없음 · 0.02 · 안 잠 · 대상 없음 · 길 끝 · 깨우는 것 없음 · 덮치기·웅크림 아님.
//!   2+rand3 번, 80+rand20 틱마다 무작위 방향 보기 · 앉기 켬/끔.
//! - bah.u 살금살금(5, 이동|보기): 대상이 닭·토끼 · 거리² > 36 · 웅크림·관심·뛰기 아님 → 1.5 로 다가가다 36 안이면 웅크림+관심, 길 멈춤.
//! - bah.o 덮치기(6, 깃발 없음): 웅크림 15 틱(bB 0.2씩 3.0) 뒤 · 대상 살아 있음 · 위로 길 막힘 없음(bah.a) →
//!   덮치기 켬 · 관심 끔 · 속도 += (dx·0.8, 0.9, dz·0.8)(방향 단위) · 2 안이면 때림. 끝나면 웅크림·관심·덮치기 끔.
//! - bah.j: 물속이거나 대상 있으면 잠 끔 · 물속이거나 잠이면 앉기 끔 · 웅크림 정도(bB) 올리기.
//! - bah.k: 잠·(가만) 이면 뛰기·입력 0.
//! - 대상 고르기 4: 닭·토끼 (m16 setup_tasks 에 이미). 물고기(azy)·아기 거북 대상은 이 파일에 없음.
//!
//! 빠진 것(미확인/다음): 입에 물기(bah.b(bcv) 줍기 · bah.k 먹기 600 틱 · bah.p 찾기 · 떨구기) — 아이템 엔티티·손 칸 접근 안 옮김.
//! 처박힘(64) 2001 입자 · bah.b 처박힘 goal · bah.s 숨기(폭풍·밤 하늘) · bah.q 마을 돌기 · bah.f 열매 먹기 · bah.e 번식 신뢰 ·
//! bah.a 지키기 대상 · 천둥(l.W) 깨우기 · bah.d.g 의 walkTargetValue ≥ 0 (참으로 둠) · bah.a(bah,aqm) 의 블록 「막힘」 판정은
//! 공기만 빈 칸으로 봄(근사) · bah.o.e 의 피치(q) 회전·눈 블록 처박힘(bup.cC) · bB 는 State.fox_crouch (×5 정수, 15 = 3.0 — sp1165b 에서 빌린 칸 걷어냄).
use super::m16::{st, st_mut, N16, T16};
use super::ai::Task;
use super::{Ctx, Ent, Fx, Kind, Mob};

pub const SITTING: i32 = 1;
pub const CROUCHING: i32 = 4;
pub const INTERESTED: i32 = 8;
pub const POUNCING: i32 = 16;
pub const SLEEPING: i32 = 32;
pub const FACEPLANTED: i32 = 64;
pub const DEFENDING: i32 = 128;

#[derive(Clone, Debug)]
pub enum FoxTask {
    None,
    /// bah.t: c 쉼
    Sleep { cool: i32 },
    /// bah.r: c,d 방향 · e 남은 틱 · f 남은 번
    Perch { dx: f64, dz: f64, look: i32, left: i32 },
    /// bah.u
    Stalk,
    /// bah.o
    Pounce,
    /// ---- sp1165b ---- bah.p 아이템 찾기 (11, 움직임)
    Seek,
}

fn flags(m: &Mob) -> i32 {
    st(m).map(|s| s.flags).unwrap_or(0)
}

pub fn has(m: &Mob, f: i32) -> bool {
    flags(m) & f != 0
}

/// bah.d(int, boolean)
pub fn set(m: &mut Mob, f: i32, on: bool) {
    if let Some(s) = st_mut(m) {
        let n = if on { s.flags | f } else { s.flags & !f };
        if n != s.flags {
            s.flags = n;
            m.meta_dirty = true;
        }
    }
}

/// bah.fd: 관심·웅크림·앉기·잠·지키기·처박힘 끔
fn clear_states(m: &mut Mob) {
    set(m, INTERESTED | CROUCHING | SITTING | SLEEPING | DEFENDING | FACEPLANTED, false);
}

/// bah.eV: bB == 3.0
fn crouched_full(m: &Mob) -> bool {
    st(m).is_some_and(|s| s.fox_crouch >= 15)
}

/// bah.d.g: 머리 위(bb 꼭대기) 하늘 못 봄 (walkTargetValue 는 미확인 — 참)
fn sheltered(m: &Mob, c: &Ctx) -> bool {
    let top = m.b.pos.y + m.b.height as f64;
    !c.can_see_sky(m.b.pos.x.floor() as i32, top.floor() as i32, m.b.pos.z.floor() as i32)
}

/// bah.c: 여우를 깨우는/방해하는 것
fn disturbs(e: &Ent) -> bool {
    if e.kind == Some(Kind::M16(N16::Fox)) || !e.alive {
        return false;
    }
    if matches!(e.kind, Some(Kind::Chicken | Kind::Rabbit | Kind::M16(N16::Phantom))) {
        return true;
    }
    if e.player {
        return !e.invulnerable && !e.sneaking;
    }
    false
}

/// bah.d.h: 12/6/12 안에 깨우는 것 (azg 12 · 보이는지 안 봄)
fn disturbed(m: &Mob, c: &Ctx) -> bool {
    c.ents.iter().any(|e| e.eid != m.eid && disturbs(e) && (e.pos.x - m.b.pos.x).abs() <= 12.0 && (e.pos.y - m.b.pos.y).abs() <= 6.0 && (e.pos.z - m.b.pos.z).abs() <= 12.0)
}

fn target<'a>(m: &Mob, c: &'a Ctx) -> Option<&'a Ent> {
    m.attack_target.and_then(|t| c.ent(t)).filter(|e| e.alive)
}

/// bah.bu: 닭·토끼
fn small_prey(e: &Ent) -> bool {
    matches!(e.kind, Some(Kind::Chicken | Kind::Rabbit))
}

fn dist_sq(m: &Mob, e: &Ent) -> f64 {
    let (dx, dy, dz) = (e.pos.x - m.b.pos.x, e.pos.y - m.b.pos.y, e.pos.z - m.b.pos.z);
    dx * dx + dy * dy + dz * dz
}

/// bah.a(bah, aqm): 여우→대상 6 걸음마다 위 1..3 칸이 비었나 (공기만 — 근사)
fn clear_jump(m: &Mob, c: &Ctx, e: &Ent) -> bool {
    let d2 = e.pos.z - m.b.pos.z;
    let d3 = e.pos.x - m.b.pos.x;
    let d4 = d2 / d3;
    for i in 0..6 {
        let f = i as f32 / 6.0;
        let d5 = if d4 == 0.0 { 0.0 } else { d2 * f as f64 };
        let d6 = if d4 == 0.0 { d3 * f as f64 } else { d5 / d4 };
        for k in 1..4 {
            let (x, y, z) = ((m.b.pos.x + d6).floor() as i32, (m.b.pos.y + k as f64).floor() as i32, (m.b.pos.z + d5).floor() as i32);
            if c.block(x, y, z) >> 4 != 0 {
                return false;
            }
        }
    }
    true
}

/// ---- sp1165b ---- bah.bv: 웅크리지 않음(bx isDiscrete) · aqd.e NO_CREATIVE_OR_SPECTATOR (믿는 플레이어 bah.c · 지키기 fb 는 아직 없음)
pub fn avoids_player(e: &super::Ent) -> bool {
    e.player && !e.sneaking && !e.invulnerable
}

/// ---- sp1165b ---- bah.o: 늑대(baz)는 안 길든 것만 (!eK)
pub fn avoids_wolf(e: &super::Ent) -> bool {
    e.kind == Some(super::Kind::Wolf) && e.tame.is_none()
}

/// ---- sp1165b ---- bah.o: 북극곰(bao) 8
pub fn avoids_bear(e: &super::Ent) -> bool {
    e.kind == Some(super::Kind::PolarBear)
}

/// m16::setup_tasks 끝에서 부름 (정품 goal 더하기)
pub fn setup(m: &mut Mob) {
    let cool = m.rng.next_int_n(140);
    let t = &mut m.tasks;
    t.add(5, Task::M16(T16::Fox(FoxTask::Stalk)));
    t.add(6, Task::M16(T16::Fox(FoxTask::Pounce)));
    t.add(7, Task::M16(T16::Fox(FoxTask::Sleep { cool })));
    t.add(11, Task::M16(T16::Fox(FoxTask::Seek)));
    t.add(13, Task::M16(T16::Fox(FoxTask::Perch { dx: 0.0, dz: 0.0, look: 0, left: 0 })));
}

/// avv.a MOVE 1 · LOOK 2 · JUMP 4
pub fn mutex(t: &FoxTask) -> u32 {
    match t {
        FoxTask::None | FoxTask::Pounce => 0,
        FoxTask::Seek => 1,
        FoxTask::Sleep { .. } => 1 | 2 | 4,
        FoxTask::Perch { .. } | FoxTask::Stalk => 1 | 2,
    }
}

/// bah.t.j
fn sleep_ok(cool: &mut i32, m: &Mob, c: &Ctx) -> bool {
    if *cool > 0 {
        *cool -= 1;
        return false;
    }
    c.daytime() && sheltered(m, c) && !disturbed(m, c)
}

pub fn should(t: &mut FoxTask, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) -> bool {
    match t {
        FoxTask::None => false,
        FoxTask::Seek => seek_ok(m),
        FoxTask::Sleep { cool } => {
            if m.move_strafe != 0.0 || m.move_forward != 0.0 {
                return false;
            }
            sleep_ok(cool, m, c) || has(m, SLEEPING)
        }
        FoxTask::Perch { .. } => {
            m.revenge.is_none()
                && m.rng.next_float() < 0.02
                && !has(m, SLEEPING)
                && m.attack_target.is_none()
                && m.nav.no_path()
                && !disturbed(m, c)
                && !has(m, POUNCING)
                && !has(m, CROUCHING)
        }
        FoxTask::Stalk => {
            if has(m, SLEEPING) {
                return false;
            }
            let Some(e) = target(m, c) else { return false };
            small_prey(e) && dist_sq(m, e) > 36.0 && !has(m, CROUCHING) && !has(m, INTERESTED) && !m.jumping
        }
        FoxTask::Pounce => {
            if !crouched_full(m) {
                return false;
            }
            let Some(e) = target(m, c) else { return false };
            let ok = clear_jump(m, c, e);
            if !ok {
                let e = e.clone();
                m.move_to_ent(c, &e, 0.0);
                set(m, CROUCHING | INTERESTED, false);
            }
            ok
        }
    }
}

pub fn cont(t: &mut FoxTask, m: &mut Mob, c: &Ctx) -> bool {
    match t {
        FoxTask::None => false,
        // avv.b 기본: a() 다시 (nextInt(10) 도 다시)
        FoxTask::Seek => seek_ok(m),
        FoxTask::Sleep { cool } => sleep_ok(cool, m, c),
        FoxTask::Perch { left, .. } => *left > 0,
        FoxTask::Stalk => {
            // avv.b 기본: a() 다시
            !has(m, SLEEPING) && target(m, c).is_some_and(|e| small_prey(e) && dist_sq(m, e) > 36.0) && !has(m, CROUCHING) && !has(m, INTERESTED) && !m.jumping
        }
        FoxTask::Pounce => {
            if target(m, c).is_none() {
                return false;
            }
            let vy = m.b.vel.y;
            !(vy * vy < 0.05f32 as f64 && m.pitch.abs() < 15.0 && m.b.on_ground || has(m, FACEPLANTED))
        }
    }
}

fn perch_dir(dx: &mut f64, dz: &mut f64, look: &mut i32, m: &mut Mob) {
    let a = std::f64::consts::PI * 2.0 * m.rng.next_double();
    *dx = a.cos();
    *dz = a.sin();
    *look = 80 + m.rng.next_int_n(20);
}

pub fn start(t: &mut FoxTask, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) {
    match t {
        FoxTask::None => {}
        // bah.p.c: 8 안 첫 아이템으로 1.2
        FoxTask::Seek => {
            if let Some((x, y, z)) = super::panda::items_near(m, 8.0, |_| true) {
                m.move_to(c, x, y, z, 1.2f32 as f64);
            }
        }
        FoxTask::Sleep { .. } => {
            set(m, SITTING | CROUCHING | INTERESTED, false);
            m.jumping = false;
            set(m, SLEEPING, true);
            m.nav.clear();
            m.mv.active = false;
        }
        FoxTask::Perch { dx, dz, look, left } => {
            perch_dir(dx, dz, look, m);
            *left = 2 + m.rng.next_int_n(3);
            set(m, SITTING, true);
            m.nav.clear();
        }
        FoxTask::Stalk => set(m, SITTING | FACEPLANTED, false),
        FoxTask::Pounce => {
            m.jumping = true;
            set(m, POUNCING, true);
            set(m, INTERESTED, false);
            if let Some(e) = target(m, c) {
                m.look_at(e, 60.0, 30.0);
                let (dx, dy, dz) = (e.pos.x - m.b.pos.x, e.pos.y - m.b.pos.y, e.pos.z - m.b.pos.z);
                let l = (dx * dx + dy * dy + dz * dz).sqrt();
                let (nx, nz) = if l < 1.0e-4 { (0.0, 0.0) } else { (dx / l, dz / l) };
                m.b.vel.x += nx * 0.8;
                m.b.vel.y += 0.9;
                m.b.vel.z += nz * 0.8;
            }
            m.nav.clear();
        }
    }
}

pub fn reset(t: &mut FoxTask, m: &mut Mob, c: &Ctx) {
    match t {
        FoxTask::None | FoxTask::Seek => {}
        FoxTask::Sleep { cool } => {
            *cool = m.rng.next_int_n(140);
            clear_states(m);
        }
        FoxTask::Perch { .. } => set(m, SITTING, false),
        FoxTask::Stalk => {
            // bah.u.d: 덮칠 수 있으면 관심·웅크림 켜고 길 멈춤·대상 보기, 아니면 끔
            match target(m, c).cloned() {
                Some(e) if clear_jump(m, c, &e) => {
                    set(m, INTERESTED | CROUCHING, true);
                    m.nav.clear();
                    let fs = m.face_speed();
                    m.look_at(&e, 10.0, fs);
                }
                _ => set(m, INTERESTED | CROUCHING, false),
            }
        }
        FoxTask::Pounce => {
            set(m, CROUCHING, false);
            if let Some(s) = st_mut(m) {
                s.fox_crouch = 0;
            }
            set(m, INTERESTED | POUNCING, false);
        }
    }
}

pub fn update(t: &mut FoxTask, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) {
    match t {
        FoxTask::None | FoxTask::Sleep { .. } => {}
        // bah.p.e: 입이 비었고 8 안 아이템이 있으면 첫 것으로 1.2
        FoxTask::Seek => {
            if m.equipment[0].is_none() {
                if let Some((x, y, z)) = super::panda::items_near(m, 8.0, |_| true) {
                    m.move_to(c, x, y, z, 1.2f32 as f64);
                }
            }
        }
        FoxTask::Perch { dx, dz, look, left } => {
            *look -= 1;
            if *look <= 0 {
                *left -= 1;
                perch_dir(dx, dz, look, m);
            }
            let eye = m.b.pos.y + m.eye_height() as f64;
            let fs = m.face_speed();
            m.look_at_pos(m.b.pos.x + *dx, eye, m.b.pos.z + *dz, 10.0, fs);
        }
        FoxTask::Stalk => {
            let Some(e) = target(m, c).cloned() else { return };
            m.look_at(&e, 10.0, m.face_speed());
            if dist_sq(m, &e) <= 36.0 {
                set(m, INTERESTED | CROUCHING, true);
                m.nav.clear();
            } else {
                m.move_to_ent(c, &e, 1.5);
            }
        }
        FoxTask::Pounce => {
            let Some(e) = target(m, c).cloned() else { return };
            m.look_at(&e, 60.0, 30.0);
            if dist_sq(m, &e).sqrt() <= 2.0 {
                let dmg = m.attrs.attack as f32;
                _fx.push(Fx::Attack { by: m.eid, target: e.eid, damage: dmg, knock: 0, fire: 0 });
            }
        }
    }
}

/// m16::pre_living 몹별 서버 단계 (매 틱) — bah.j · bah.k 앞부분
pub fn server_step(m: &mut Mob, _c: &Ctx, _fx: &mut Vec<Fx>) {
    if m.health <= 0.0 {
        return;
    }
    let wet = m.b.in_water;
    if wet || m.attack_target.is_some() {
        set(m, SLEEPING, false);
    }
    if wet || has(m, SLEEPING) {
        set(m, SITTING, false);
    }
    // bB: 웅크리면 0.2 씩 3.0 까지 (×5 정수), 아니면 0
    let crouch = has(m, CROUCHING);
    if let Some(s) = st_mut(m) {
        s.fox_crouch = if crouch { (s.fox_crouch + 1).min(15) } else { 0 };
    }
    // bah.k: 잠이면 뛰기·입력 0
    if has(m, SLEEPING) {
        m.jumping = false;
        m.move_strafe = 0.0;
        m.move_forward = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fox() -> Mob {
        Mob::new(Kind::M16(N16::Fox), 0.0, 64.0, 0.0, 1)
    }

    #[test]
    fn flag_bits_match_bah() {
        let mut m = fox();
        set(&mut m, SLEEPING, true);
        assert_eq!(flags(&m), 32);
        set(&mut m, CROUCHING | INTERESTED, true);
        assert_eq!(flags(&m), 32 | 4 | 8);
        clear_states(&mut m);
        assert_eq!(flags(&m), 0);
    }

    #[test]
    fn mutex_bits() {
        assert_eq!(mutex(&FoxTask::Sleep { cool: 0 }), 7);
        assert_eq!(mutex(&FoxTask::Pounce), 0);
        assert_eq!(mutex(&FoxTask::Stalk), 3);
    }

    #[test]
    fn crouch_counter_reaches_full_after_15() {
        let mut m = fox();
        set(&mut m, CROUCHING, true);
        assert!(!crouched_full(&m));
        if let Some(s) = st_mut(&mut m) {
            for _ in 0..15 {
                s.fox_crouch = (s.fox_crouch + 1).min(15);
            }
        }
        assert!(crouched_full(&m));
    }
}

// ───────── ---- sp1165b ---- 입에 무는 아이템 (bah.a(aos) · bah.e/h · bah.b(bcv) · bah.k · bah.p) ─────────

/// bah.fe canMove: 잠·앉음·처박힘 아님
fn can_move(m: &Mob) -> bool {
    !has(m, SLEEPING) && !has(m, SITTING) && !has(m, FACEPLANTED)
}

/// bah.p.a: 입이 빔 · 대상 없음 · 때린 것 없음(cZ) · fe · nextInt(10) == 0 · 8 안 아이템(bs)
fn seek_ok(m: &mut Mob) -> bool {
    if m.equipment[0].is_some() || m.attack_target.is_some() || m.revenge.is_some() || !can_move(m) {
        return false;
    }
    if m.rng.next_int_n(10) != 0 {
        return false;
    }
    super::panda::items_near(m, 8.0, |_| true).is_some()
}

/// bah.a(aos): nextFloat < 0.2 → 에메랄드 0.05 · 달걀 0.2 · (토끼발|토끼가죽) 0.4 · 밀 0.6 · 가죽 0.8 · 깃털
pub fn spawn_item(m: &mut Mob) {
    if m.rng.next_float() < 0.2 {
        let f = m.rng.next_float();
        let id: i16 = if f < 0.05 {
            388
        } else if f < 0.2 {
            344
        } else if f < 0.4 {
            if m.rng.next_bool() { 414 } else { 415 }
        } else if f < 0.6 {
            296
        } else if f < 0.8 {
            334
        } else {
            288
        };
        m.equipment[0] = Some(crate::proto::Item::new(id, 1, 0));
    }
}

/// aqn.j getEquipmentSlotForItem 가 주손인가 (갑옷·머리·방패(보조손)·겉날개(가슴) 아님) — 1.16 이름으로
fn mainhand_item(it: &crate::proto::Item) -> bool {
    if super::loot::slot_of(it) != 0 {
        return false;
    }
    let Some(name) = crate::v1165::tables::item16(it.id, it.damage).and_then(crate::v1165::tables::item_name16) else { return true };
    !(["_helmet", "_chestplate", "_leggings", "_boots", "_head", "_skull"].iter().any(|x| name.ends_with(x)) || matches!(name, "carved_pumpkin" | "shield" | "elytra"))
}

/// blx.s() isEdible
fn edible(id: i16) -> bool {
    crate::items::food(id).is_some() || crate::flat::item(id as i32).is_some_and(|x| !x.food.is_empty())
}

/// aqn.k aiStep 줍기 → bah.e(bmb) wantsToPickUp (입이 빔 · 주손 아이템) → bah.b(bcv): 여럿이면 나머지는 그 자리에 새 아이템(n),
/// 입에 하나 · 떨굼 2 · take(S0D, 1) · 없앰 · bD = 0. 범위 = 몸 상자 ±1 (y 0), mobGriefing 은 loot::pick_up 이 봄
pub fn pick_up(srv: &mut crate::server::Server, k: usize) {
    let m = &srv.mobs.list[k];
    if !m.alive() || m.removed || m.equipment[0].is_some() {
        return;
    }
    let bb = m.b.bb;
    let (x0, y0, z0, x1, y1, z1) = (bb.min.x - 1.0, bb.min.y, bb.min.z - 1.0, bb.max.x + 1.0, bb.max.y, bb.max.z + 1.0);
    let (me, mx, my, mz) = (m.eid, m.b.pos.x, m.b.pos.y, m.b.pos.z);
    let mut got = None;
    for e in srv.entities.iter_mut() {
        if e.removed {
            continue;
        }
        let crate::entity::Kind::Item { item, pickup_delay, .. } = &e.kind else { continue };
        if *pickup_delay > 0 || item.count <= 0 || !mainhand_item(item) {
            continue;
        }
        if !(e.x + 0.125 > x0 && e.x - 0.125 < x1 && e.y + 0.25 > y0 && e.y < y1 && e.z + 0.125 > z0 && e.z - 0.125 < z1) {
            continue;
        }
        got = Some((e.eid, item.clone()));
        e.removed = true;
        break;
    }
    let Some((eid, item)) = got else { return };
    if item.count > 1 {
        // bah.n(bmb): new bcv(세계, 여우 자리, 나머지) — bcv 생성자 움직임 (rand×0.2−0.1, 0.2, rand×0.2−0.1)
        let mut rest = item.clone();
        rest.count -= 1;
        let r = &mut srv.mobs.list[k].rng;
        let (vx, vz) = (r.next_double() * 0.2 - 0.1, r.next_double() * 0.2 - 0.1);
        crate::entity::spawn_item_motion_delay(srv, mx, my, mz, rest, vx, 0.2, vz, 0);
    }
    let m = &mut srv.mobs.list[k];
    let mut one = item;
    one.count = 1;
    m.equipment[0] = Some(one);
    m.drop_chances[0] = 2.0;
    if let Some(s) = st_mut(m) {
        s.fox_eat = 0;
    }
    let mut c = crate::proto::Out::id(0x0D);
    c.varint(eid).varint(me);
    super::broadcast_near(srv, mx, mz, &c);
}

/// bah.k aiStep 앞부분 (서버 · 살아 있음): bD + 1 → 입에 먹을 것 · 대상 없음 · 땅 · 안 잠(l(bmb)) 이면
/// bD > 600: 먹음 (aqm.a(brx,bmb) eat — entity.fox.eat 1.0 · 1+(r−r)×0.4, 하나 줄임) · bD = 0, 아니고 bD > 560 · 0.1 이면 entity.fox.eat 1·1 + 상태 45
pub fn eat_step(m: &mut Mob, fx: &mut Vec<Fx>) {
    if !m.alive() {
        return;
    }
    let bd = st(m).map(|s| s.fox_eat).unwrap_or(0) + 1;
    if let Some(s) = st_mut(m) {
        s.fox_eat = bd;
    }
    let food = m.equipment[0].as_ref().is_some_and(|it| edible(it.id));
    if !(food && m.attack_target.is_none() && m.b.on_ground && !has(m, SLEEPING)) {
        return;
    }
    let (x, y, z) = (m.b.pos.x, m.b.pos.y, m.b.pos.z);
    if bd > 600 {
        // 소리 피치는 세계 난수(brx.t) — 몹 난수로 대신 (미확인 차이: 난수 줄기만)
        let pitch = 1.0 + (m.rng.next_float() - m.rng.next_float()) * 0.4;
        fx.push(Fx::Sound { name: "entity.fox.eat", x, y, z, vol: 1.0, pitch });
        if let Some(it) = m.equipment[0].as_mut() {
            it.count -= 1;
            if it.count <= 0 {
                m.equipment[0] = None;
            }
        }
        if let Some(s) = st_mut(m) {
            s.fox_eat = 0;
        }
    } else if bd > 560 && m.rng.next_float() < 0.1 {
        fx.push(Fx::Sound { name: "entity.fox.eat", x, y, z, vol: 1.0, pitch: 1.0 });
        fx.push(Fx::Status { eid: m.eid, status: 45 });
    }
}
