//! ---- raid1165 ---- 1.16.5 벌 행동 (정품 Bee baa). 1.16.5 서버에서만 (벌은 그 서버에만 있음).
//!
//! 대조 (공식/난독): Bee baa — registerGoals o() · customServerAiStep N() · aiStep k() · doHurtTarget B(aqa) · hurt a(apk,float) ·
//! wantsToEnterHive fd · isHiveValid fj · isFlowerValid k(fx) · pathfindRandomlyTowards h(fx) · dropOffNectar fb · 저장 b(md)/a(md) ·
//! goal: BeeAttackGoal baa.b · BeeBecomeAngryTargetGoal baa.c · BeeEnterHiveGoal baa.d · BeeGoToHiveGoal baa.e · BeeGoToKnownFlowerGoal baa.f ·
//! BeeGrowCropGoal baa.g · BeeHurtByOtherGoal baa.h · BeeLocateHiveGoal baa.i · BeePollinateGoal baa.k · BeeWanderGoal baa.l ·
//! NeutralMob aqs (updatePersistentAnger a(aag,boolean) · startPersistentAngerTimer G_ (afu.a(20,39) = 400..780 틱) · stopBeingAngry J_ · isAngryAt a_) ·
//! 메타 16 깃발(2 구르기 · 4 침 쏨 · 8 꿀) · 17 화난 시간.
//!
//! 근사 (docs/lanes/raid1165.md): 길찾기는 FlyingPathNavigation 대신 곧은 줄 날기(m16 fly_control) — 「길 없음/못 감」 은 늘 감,
//! RandomPos(azj) 고르기는 같은 반지름·각도의 무작위 점, 꽃 유혹(TemptGoal 꽃 태그)은 없음.

use super::ai::Task;
use super::m16::{st, st_mut, T16};
use super::phys::DVec3;
use super::{dist_sq, Ctx, Ent, Extra, Fx, Kind, Mob};

const BEE: Kind = Kind::M16(super::m16::N16::Bee);
pub const F_ROLL: i32 = 2;
pub const F_STUNG: i32 = 4;
pub const F_NECTAR: i32 = 8;

#[derive(Clone, Debug)]
pub enum BeeTask {
    /// baa.b BeeAttackGoal (MeleeAttackGoal 1.4, 긴 기억) — 화났고 침을 안 쐈을 때
    Attack { cooldown: i32 },
    /// baa.d
    EnterHive,
    /// baa.k: h 틱 · d 성공 틱 · e 마지막 소리 · g 맴도는 곳
    Pollinate { ticks: i32, ok: i32, last: i32, hover: Option<DVec3> },
    /// baa.i
    LocateHive,
    /// baa.e: c 가는 틱 · f 같은 길 틱 · e 지난 길(목표)
    GoToHive { travel: i32, stuck: i32, last: Option<DVec3> },
    /// baa.f
    GoToFlower { travel: i32 },
    /// baa.g
    GrowCrop,
    /// baa.c (대상 고르기)
    AngryTarget,
}

/// setup_tasks 의 벌 줄 (baa.o)
pub fn setup(m: &mut Mob) {
    let t = &mut m.tasks;
    t.add(0, Task::M16(T16::Bee(BeeTask::Attack { cooldown: 0 })));
    t.add(1, Task::M16(T16::Bee(BeeTask::EnterHive)));
    t.add(2, Task::Mate { speed: 1.0, partner: None, delay: 0 });
    // ---- audit1165 ---- 3 axf 꽃 유혹 1.25 (민들레 37 · 양귀비류 38)
    t.add(3, Task::Tempt { speed: 1.25, item: 37, player: None, delay: 0, running: false, saved_avoid: false });
    t.add(3, Task::Tempt { speed: 1.25, item: 38, player: None, delay: 0, running: false, saved_avoid: false });
    t.add(4, Task::M16(T16::Bee(BeeTask::Pollinate { ticks: 0, ok: 0, last: 0, hover: None })));
    t.add(5, Task::FollowParent { speed: 1.25, parent: None, delay: 0 });
    t.add(5, Task::M16(T16::Bee(BeeTask::LocateHive)));
    t.add(5, Task::M16(T16::Bee(BeeTask::GoToHive { travel: 0, stuck: 0, last: None })));
    t.add(6, Task::M16(T16::Bee(BeeTask::GoToFlower { travel: 0 })));
    t.add(7, Task::M16(T16::Bee(BeeTask::GrowCrop)));
    t.add(8, Task::M16(T16::BeeWander));
    t.add(9, Task::Swim);
    let g = &mut m.targets;
    // 1 baa.h 맞으면 (둘레 벌 부르기) · 2 baa.c 화난 플레이어 · 3 axw 화 풀기(universalAnger 끔 — 할 일 없음)
    g.add(1, Task::HurtBy { call_help: true, seq: 0, t: super::ai::TargetBase { check_sight: false, unseen: 0 } });
    g.add(2, Task::M16(T16::Bee(BeeTask::AngryTarget)));
}

/// 뮤텍스 (avv.a.a MOVE = 1)
pub fn mutex(t: &BeeTask) -> u32 {
    match t {
        BeeTask::Attack { .. } => 3,
        BeeTask::AngryTarget => 0,
        _ => 1,
    }
}

fn flags(m: &Mob) -> i32 {
    st(m).map(|s| s.flags).unwrap_or(0)
}
fn set_flag(m: &mut Mob, f: i32, on: bool) {
    if let Some(s) = st_mut(m) {
        let old = s.flags;
        s.flags = if on { s.flags | f } else { s.flags & !f };
        if old != s.flags {
            m.meta_dirty = true;
        }
    }
}
pub fn nectar(m: &Mob) -> bool {
    flags(m) & F_NECTAR != 0
}
pub fn stung(m: &Mob) -> bool {
    flags(m) & F_STUNG != 0
}
/// aqs.H_ isAngry
pub fn angry(m: &Mob) -> bool {
    st(m).is_some_and(|s| s.anger > 0)
}

/// baa.t(boolean) setHasNectar: 켜면 꽃가루 없는 틱 0
pub fn set_nectar(m: &mut Mob, on: bool) {
    if on {
        if let Some(s) = st_mut(m) {
            s.bee_poll = 0;
        }
    }
    set_flag(m, F_NECTAR, on);
}

/// baa.fb dropOffNectar
pub fn drop_nectar(m: &mut Mob) {
    set_nectar(m, false);
    if let Some(s) = st_mut(m) {
        s.bee_crops = 0;
    }
}

/// ccg.a(int, baa) setBeeReleaseData
pub fn release_data(m: &mut Mob, ticks: i32) {
    if let Extra::Animal(a) = &mut m.x {
        if a.age < 0 {
            a.age = (a.age + ticks).min(0);
        } else if a.age > 0 {
            a.age = (a.age - ticks).max(0);
        }
        a.in_love = (a.in_love - ticks).max(0);
    }
    if let Some(s) = st_mut(m) {
        s.bee_poll = 0;
    }
}

/// 벌집이 화나게 함 (Mob.setTarget → 다음 N() 의 updatePersistentAnger 가 화난 시간을 켬). isrv 는 그 자리에서 켬 (같은 틱 차이 — 미확인)
pub fn anger_at(m: &mut Mob, eid: i32, uuid: u128) {
    m.attack_target = Some(eid);
    let r = 400 + m.rng.next_int_n(381);
    if let Some(s) = st_mut(m) {
        if s.angry_at != Some(uuid) {
            s.angry_at = Some(uuid);
            s.anger = r;
        }
    }
    m.meta_dirty = true;
}

/// aqs.J_ stopBeingAngry
fn stop_angry(m: &mut Mob) {
    m.attack_target = None;
    m.revenge = None;
    if let Some(s) = st_mut(m) {
        s.angry_at = None;
        s.anger = 0;
    }
    m.meta_dirty = true;
}

fn hive_of(m: &Mob) -> Option<(i32, i32, i32)> {
    st(m).and_then(|s| s.hive)
}
fn flower_of(m: &Mob) -> Option<(i32, i32, i32)> {
    st(m).and_then(|s| s.flower)
}
fn bpos(m: &Mob) -> (i32, i32, i32) {
    (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32)
}
fn center(p: (i32, i32, i32)) -> DVec3 {
    DVec3::new(p.0 as f64 + 0.5, p.1 as f64 + 0.5, p.2 as f64 + 0.5)
}
/// Vec3i.closerThan(Position, d): 칸 가운데와 거리² < d²
fn near_pos(p: (i32, i32, i32), v: DVec3, d: f64) -> bool {
    dist_sq(center(p), v) < d * d
}
/// baa.b(fx, int) closerThan(blockPosition, d) — Vec3i 끼리 (가운데 안 맞춤)
fn near_block(a: (i32, i32, i32), b: (i32, i32, i32), d: f64) -> bool {
    let (dx, dy, dz) = ((a.0 - b.0) as f64, (a.1 - b.1) as f64, (a.2 - b.2) as f64);
    dx * dx + dy * dy + dz * dz < d * d
}

/// baa.fj isHiveValid: 벌집 자리가 있고 그 칸이 벌집 블록 (블록 엔티티 종류 ccg — isrv 는 블록으로 봄)
fn hive_valid(m: &Mob, c: &Ctx) -> bool {
    hive_of(m).is_some_and(|h| super::hive::hive_block(c.block(h.0, h.1, h.2)).is_some())
}

/// brx.N isNight (겉세계만)
fn night(c: &Ctx) -> bool {
    c.w.dim == 0 && !c.daytime()
}

/// baa.fd wantsToEnterHive
fn wants_hive(m: &Mob, c: &Ctx) -> bool {
    let Some(s) = st(m) else { return false };
    if s.bee_stay_out > 0 || s.bee_pollinating || stung(m) || m.attack_target.is_some() {
        return false;
    }
    let want = s.bee_poll > 3600 || c.raining || night(c) || nectar(m);
    // baa.ff isHiveNearFire
    want && !hive_of(m).is_some_and(|h| super::hive::near_fire(c.w, h))
}

/// aed.O flowers 태그 (작은 꽃 + 큰 꽃 위·아래)
fn is_flower(c: &Ctx, raw: u16) -> bool {
    small_flower(raw) || tall_flower(c, raw).is_some()
}
/// aed.K small_flowers: 민들레 37 · 꽃 38 (0..8) · 수레국화·은방울꽃·위더 장미 (확장)
fn small_flower(raw: u16) -> bool {
    match raw >> 4 {
        37 => true,
        38 => raw & 15 <= 8,
        id if id >= crate::flat::EXT_FIRST => crate::flat::ext(raw).is_some_and(|(b, _)| matches!(b.local(), "cornflower" | "lily_of_the_valley" | "wither_rose")),
        _ => false,
    }
}
/// aed.N tall_flowers: 큰 풀 175 의 해바라기 0·라일락 1·장미 덤불 4·모란 5 (위 반쪽은 아래 칸으로 종류). Some(해바라기 아래 반쪽인가)
fn tall_flower(_c: &Ctx, raw: u16) -> Option<bool> {
    if raw >> 4 != 175 {
        return None;
    }
    let m = raw & 15;
    if m & 8 != 0 {
        // 위 반쪽: 1.8 은 종류를 아래 칸에 둠 — 위 반쪽만으로는 큰 풀/양치일 수도 (근사: 꽃으로 봄, 해바라기 아님)
        return Some(false);
    }
    matches!(m, 0 | 1 | 4 | 5).then_some(m == 0)
}

/// baa.k(fx) isFlowerValid: 올라온 칸이고 꽃
fn flower_valid(c: &Ctx, p: (i32, i32, i32)) -> bool {
    c.w.chunks.contains_key(&(p.0 >> 4, p.2 >> 4)) && is_flower(c, c.block(p.0, p.1, p.2))
}

/// baa.k.c 꽃가루 먹일 꽃 (큰 꽃: 해바라기는 아래 반쪽만 · 그 밖 큰 꽃은 다 · 아니면 작은 꽃)
fn pollinate_ok(_c: &Ctx, raw: u16) -> bool {
    if raw >> 4 == 175 {
        let m = raw & 15;
        if m & 8 != 0 {
            return true;
        }
        return matches!(m, 0 | 1 | 4 | 5);
    }
    small_flower(raw)
}

/// 날아갈 곳 (m16 fly_control 이 곧은 줄로)
fn fly_to(m: &mut Mob, t: Option<DVec3>, speed: f64) {
    if let Some(s) = st_mut(m) {
        s.swim = t.map(|t| (t, speed));
        s.bee_hover = false;
    }
}
fn flying(m: &Mob) -> bool {
    st(m).is_some_and(|s| s.swim.is_some())
}

/// baa.h(fx) pathfindRandomlyTowards: 높이차 ±2 넘으면 ±4, 15 안이면 반지름 = 거리/2 (기본 6·8), 18° 안 무작위 점 (azj.b 근사)
fn toward(m: &mut Mob, p: (i32, i32, i32)) {
    let to = center(p);
    let me = bpos(m);
    let dyo = if p.1 - me.1 > 2 {
        4
    } else if p.1 - me.1 < -2 {
        -4
    } else {
        0
    };
    let d = (((p.0 - me.0).pow(2) + (p.1 - me.1).pow(2) + (p.2 - me.2).pow(2)) as f64).sqrt() as i32;
    let (mut xz, mut y) = (6, 8);
    if d < 15 {
        xz = d / 2;
        y = d / 2;
    }
    let dir = DVec3::new(to.x - m.b.pos.x, 0.0, to.z - m.b.pos.z);
    let len = (dir.x * dir.x + dir.z * dir.z).sqrt().max(1e-6);
    let ang = (m.rng.next_float() * 2.0 - 1.0) as f64 * std::f64::consts::PI / 10.0;
    let (ca, sa) = (ang.cos(), ang.sin());
    let (ux, uz) = (dir.x / len, dir.z / len);
    let (rx, rz) = (ux * ca - uz * sa, ux * sa + uz * ca);
    let step = xz.max(1) as f64;
    let dy = if y > 0 { m.rng.next_int_n(2 * y + 1) - y } else { 0 } + dyo;
    let t = DVec3::new(m.b.pos.x + rx * step, m.b.pos.y + (dy as f64).clamp(-(y.max(1) as f64), y.max(1) as f64), m.b.pos.z + rz * step);
    fly_to(m, Some(t), 1.0);
}

pub fn should(t: &mut BeeTask, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) -> bool {
    match t {
        BeeTask::Attack { .. } => angry(m) && !stung(m) && m.attack_target.and_then(|e| c.ent(e)).is_some_and(|e| e.alive && !e.invulnerable),
        BeeTask::EnterHive => {
            // baa.d.g: 벌집 있고 들어가고 싶고 벌집 가운데 2 안, 꽉 차지 않음 (꽉 차면 벌집 잊음) · baa.a: 화나지 않았을 때
            if angry(m) {
                return false;
            }
            let Some(h) = hive_of(m) else { return false };
            if !wants_hive(m, c) || !near_pos(h, m.b.pos, 2.0) {
                return false;
            }
            if super::hive::hive_block(c.block(h.0, h.1, h.2)).is_none() {
                return false;
            }
            if !super::hive::full(c.w, h) {
                return true;
            }
            if let Some(s) = st_mut(m) {
                s.hive = None;
            }
            false
        }
        BeeTask::Pollinate { .. } => {
            if angry(m) {
                return false;
            }
            let Some(s) = st(m) else { return false };
            if s.bee_cd_flower > 0 || nectar(m) || c.raining || m.rng.next_float() < 0.7 {
                return false;
            }
            match find_flower(m, c) {
                Some(f) => {
                    if let Some(s) = st_mut(m) {
                        s.flower = Some(f);
                    }
                    fly_to(m, Some(DVec3::new(f.0 as f64 + 0.5, f.1 as f64 + 0.5, f.2 as f64 + 0.5)), 1.2);
                    true
                }
                None => false,
            }
        }
        BeeTask::LocateHive => !angry(m) && st(m).is_some_and(|s| s.bee_cd_hive == 0) && hive_of(m).is_none() && wants_hive(m, c),
        BeeTask::GoToHive { .. } => {
            // baa.e.g: 벌집 있고 · 묶인 곳 없음 · 들어가고 싶음 · 닿지 않음 · 그 칸이 벌집 태그
            !angry(m) && hive_of(m).is_some_and(|h| wants_hive(m, c) && !reached(m, h) && super::hive::hive_block(c.block(h.0, h.1, h.2)).is_some())
        }
        BeeTask::GoToFlower { .. } => !angry(m) && flower_of(m).is_some_and(|f| st(m).is_some_and(|s| s.bee_poll > 2400) && flower_valid(c, f) && !near_block(f, bpos(m), 2.0)),
        BeeTask::GrowCrop => {
            if angry(m) || st(m).is_some_and(|s| s.bee_crops >= 10) {
                return false;
            }
            if m.rng.next_float() < 0.3 {
                return false;
            }
            nectar(m) && hive_valid(m, c)
        }
        BeeTask::AngryTarget => {
            // baa.c: 화났고 침 안 쏨 → axq<플레이어>(10, 보여야, isAngryAt)
            if !angry(m) || stung(m) || m.rng.next_int_n(10) != 0 {
                return false;
            }
            let Some(u) = st(m).and_then(|s| s.angry_at) else { return false };
            let follow = m.attrs.follow;
            let p = c.ents.iter().filter(|e| e.player && e.alive && !e.invulnerable && e.uuid == u && dist_sq(e.pos, m.b.pos) <= follow * follow).min_by(|a, b| dist_sq(a.pos, m.b.pos).total_cmp(&dist_sq(b.pos, m.b.pos)));
            match p.cloned() {
                Some(e) if m.can_see(c, &e) => {
                    m.attack_target = Some(e.eid);
                    true
                }
                _ => false,
            }
        }
    }
}

/// baa.e.d hasReachedTarget: 2 칸 안 (Vec3i), 아니면 길 끝이 그 칸이고 닿을 수 있음 — 곧은 줄이라 앞 갈래만
fn reached(m: &Mob, h: (i32, i32, i32)) -> bool {
    near_block(h, bpos(m), 2.0)
}

pub fn cont(t: &mut BeeTask, m: &mut Mob, c: &Ctx) -> bool {
    match t {
        BeeTask::Attack { .. } => angry(m) && !stung(m) && m.attack_target.and_then(|e| c.ent(e)).is_some_and(|e| e.alive && !e.invulnerable),
        BeeTask::EnterHive | BeeTask::LocateHive => false,
        BeeTask::Pollinate { ok, .. } => {
            let Some(s) = st(m) else { return false };
            if !s.bee_pollinating || s.flower.is_none() || c.raining || angry(m) {
                return false;
            }
            if *ok > 400 {
                return m.rng.next_float() < 0.2;
            }
            if m.ticks % 20 == 0 && !s.flower.is_some_and(|f| flower_valid(c, f)) {
                if let Some(s) = st_mut(m) {
                    s.flower = None;
                }
                return false;
            }
            true
        }
        BeeTask::GoToHive { .. } => !angry(m) && hive_of(m).is_some_and(|h| wants_hive(m, c) && !reached(m, h) && super::hive::hive_block(c.block(h.0, h.1, h.2)).is_some()),
        BeeTask::GoToFlower { .. } => !angry(m) && flower_of(m).is_some_and(|f| st(m).is_some_and(|s| s.bee_poll > 2400) && flower_valid(c, f) && !near_block(f, bpos(m), 2.0)),
        BeeTask::GrowCrop => !angry(m) && st(m).is_some_and(|s| s.bee_crops < 10) && m.rng.next_float() >= 0.3 && nectar(m) && hive_valid(m, c),
        BeeTask::AngryTarget => {
            // axq 대상 이어가기: 화나 있고 대상이 살아 있음
            let ok = angry(m) && !stung(m) && m.attack_target.and_then(|e| c.ent(e)).is_some_and(|e| e.alive && !e.invulnerable);
            if !ok {
                m.attack_target = None;
            }
            ok
        }
    }
}

pub fn start(t: &mut BeeTask, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match t {
        BeeTask::Attack { cooldown } => *cooldown = 0,
        BeeTask::EnterHive => {
            if let Some(h) = hive_of(m) {
                fx.push(Fx::Bee(BeeFx::Enter { eid: m.eid, pos: h, nectar: nectar(m) }));
            }
        }
        BeeTask::Pollinate { ticks, ok, last, .. } => {
            *ok = 0;
            *ticks = 0;
            *last = 0;
            if let Some(s) = st_mut(m) {
                s.bee_pollinating = true;
                s.bee_poll = 0;
            }
        }
        BeeTask::LocateHive => {
            // baa.i.c: 200 틱 기다림 · 20 안 벌집·벌통 지점 중 꽉 안 찬 것 가까운 순 → 지난번 못 간 것 빼고 첫째, 다 못 간 것이면 목록 비우고 첫째
            if let Some(s) = st_mut(m) {
                s.bee_cd_hive = 200;
            }
            let me = bpos(m);
            let mut v: Vec<(i32, i32, i32)> = super::poi::in_range(c.w, me, 20, |p| p == super::poi::Poi::Hive).into_iter().map(|(p, _)| p).filter(|p| !super::hive::full(c.w, *p)).collect();
            v.sort_by(|a, b| super::poi::dist_sqr(*a, me).total_cmp(&super::poi::dist_sqr(*b, me)));
            if v.is_empty() {
                return;
            }
            let black = st(m).map(|s| s.bee_blacklist.clone()).unwrap_or_default();
            let pick = v.iter().copied().find(|p| !black.contains(p));
            if let Some(s) = st_mut(m) {
                match pick {
                    Some(p) => s.hive = Some(p),
                    None => {
                        s.bee_blacklist.clear();
                        s.hive = Some(v[0]);
                    }
                }
            }
        }
        BeeTask::GoToHive { travel, stuck, .. } => {
            *travel = 0;
            *stuck = 0;
        }
        BeeTask::GoToFlower { travel } => *travel = 0,
        BeeTask::GrowCrop | BeeTask::AngryTarget => {}
    }
}

pub fn reset(t: &mut BeeTask, m: &mut Mob, _c: &Ctx) {
    match t {
        BeeTask::Pollinate { ok, .. } => {
            // baa.k.d: 400 틱 넘게 했으면 꿀 · 그만 · 길 멈춤 · 꽃 찾기 200 틱 쉼
            if *ok > 400 {
                set_nectar(m, true);
            }
            if let Some(s) = st_mut(m) {
                s.bee_pollinating = false;
                s.bee_cd_flower = 200;
            }
            fly_to(m, None, 0.0);
        }
        BeeTask::GoToHive { travel, stuck, .. } => {
            *travel = 0;
            *stuck = 0;
            fly_to(m, None, 0.0);
        }
        BeeTask::GoToFlower { travel } => {
            *travel = 0;
            fly_to(m, None, 0.0);
        }
        BeeTask::AngryTarget => {}
        BeeTask::Attack { .. } => fly_to(m, None, 0.0),
        _ => {}
    }
}

pub fn update(t: &mut BeeTask, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match t {
        BeeTask::Attack { cooldown } => {
            // awf.e (MeleeAttackGoal): 대상 쪽으로 (1.4) · 닿을 거리 (너비×2)² + 대상 너비 · 20 틱마다
            let Some(tg) = m.attack_target.and_then(|e| c.ent(e)).cloned() else { return };
            let to = DVec3::new(tg.pos.x, tg.pos.y + (tg.bb.max.y - tg.bb.min.y) * 0.5, tg.pos.z);
            fly_to(m, Some(to), 1.4);
            m.look_at(&tg, 30.0, 30.0);
            *cooldown = (*cooldown - 1).max(0);
            let reach = (m.b.width as f64 * 2.0).powi(2) + tg.width as f64;
            let d = dist_sq(tg.pos, m.b.pos);
            if d <= reach && *cooldown <= 0 {
                *cooldown = 20;
                fx.push(Fx::Animation { eid: m.eid, anim: 0 });
                let poison = match c.difficulty {
                    2 => 10,
                    3 => 18,
                    _ => 0,
                };
                fx.push(Fx::Bee(BeeFx::Sting { by: m.eid, target: tg.eid, damage: m.attrs.attack as f32, poison }));
            }
        }
        BeeTask::Pollinate { ticks, ok, last, hover } => {
            // baa.k.e
            *ticks += 1;
            let Some(f) = flower_of(m) else { return };
            if *ticks > 600 {
                if let Some(s) = st_mut(m) {
                    s.flower = None;
                }
                return;
            }
            let at = DVec3::new(f.0 as f64 + 0.5, f.1 as f64 + 0.6, f.2 as f64 + 0.5);
            if dist_sq(at, m.b.pos) > 1.0 {
                *hover = Some(at);
                hover_to(m, at);
                return;
            }
            let h = *hover.get_or_insert(at);
            let close = dist_sq(m.b.pos, h) <= 0.1;
            let mut go = true;
            if close {
                if m.rng.next_int_n(25) == 0 {
                    let n = |r: &mut super::rand::JRand| ((r.next_float() * 2.0 - 1.0) * 0.33333334) as f64;
                    let (ax, az) = (n(&mut m.rng), n(&mut m.rng));
                    *hover = Some(DVec3::new(at.x + ax, at.y, at.z + az));
                    fly_to(m, None, 0.0);
                } else {
                    go = false;
                }
                m.look_at_pos(at.x, at.y, at.z, 10.0, 40.0);
            }
            if go {
                if let Some(h) = *hover {
                    hover_to(m, h);
                }
            }
            *ok += 1;
            if m.rng.next_float() < 0.05 && *ok > *last + 60 {
                *last = *ok;
                let p = m.b.pos;
                fx.push(Fx::Sound { name: "entity.bee.pollinate", x: p.x, y: p.y, z: p.z, vol: 1.0, pitch: 1.0 });
            }
        }
        BeeTask::GoToHive { travel, stuck, last } => {
            let Some(h) = hive_of(m) else { return };
            *travel += 1;
            if *travel > 600 {
                drop_and_blacklist(m);
                return;
            }
            if flying(m) {
                // 「같은 길 60 틱」: 목표가 그대로이고 16 안인데 아직 못 닿음
                if near_block(h, bpos(m), 16.0) && *last == Some(center(h)) {
                    *stuck += 1;
                    if *stuck > 60 {
                        drop_hive(m);
                        *stuck = 0;
                    }
                }
                return;
            }
            if !near_block(h, bpos(m), 16.0) {
                if !near_block(h, bpos(m), 32.0) {
                    drop_hive(m);
                } else {
                    toward(m, h);
                }
            } else {
                // baa.e.a(fx): 길찾기 범위 10 으로 그 칸까지 — 곧은 줄이라 늘 「길 있음」
                fly_to(m, Some(center(h)), 1.0);
                *last = Some(center(h));
            }
        }
        BeeTask::GoToFlower { travel } => {
            let Some(f) = flower_of(m) else { return };
            *travel += 1;
            if *travel > 600 {
                if let Some(s) = st_mut(m) {
                    s.flower = None;
                }
            } else if !flying(m) {
                if !near_block(f, bpos(m), 32.0) {
                    if let Some(s) = st_mut(m) {
                        s.flower = None;
                    }
                } else {
                    toward(m, f);
                }
            }
        }
        BeeTask::GrowCrop => {
            // baa.g.e: 1/30 로 아래 1·2 칸의 bee_growables (작물 bvs·줄기 cam·달콤한 열매 덤불) 한 단계
            if m.rng.next_int_n(30) != 0 {
                return;
            }
            let me = bpos(m);
            for k in 1..=2 {
                let (x, y, z) = (me.0, me.1 - k, me.2);
                let raw = c.block(x, y, z);
                if let Some(next) = grow_crop(raw) {
                    fx.push(Fx::Effect { id: 2005, x, y, z });
                    fx.push(Fx::SetBlock { x, y, z, state: next, effect: false });
                    if let Some(s) = st_mut(m) {
                        s.bee_crops += 1;
                    }
                }
            }
        }
        BeeTask::EnterHive | BeeTask::LocateHive | BeeTask::AngryTarget => {}
    }
}

/// 맴돌기 (MoveControl.setWantedPosition 0.35 — 아주 가까이까지)
fn hover_to(m: &mut Mob, at: DVec3) {
    if let Some(s) = st_mut(m) {
        s.swim = Some((at, 0.35));
        s.bee_hover = true;
    }
}

/// bee_growables 한 단계 자란 칸 (자라지 않으면 None)
fn grow_crop(raw: u16) -> Option<u16> {
    let (id, meta) = (raw >> 4, raw & 15);
    match id {
        // 밀 59 · 당근 141 · 감자 142 (bvs CropBlock 최대 7)
        59 | 141 | 142 if meta < 7 => Some(raw + 1),
        // 비트 207 (1.12 블록, 최대 3)
        207 if meta < 3 => Some(raw + 1),
        // 호박·수박 줄기 104·105 (cam age < 7)
        104 | 105 if meta < 7 => Some(raw + 1),
        _ if id >= crate::flat::EXT_FIRST => {
            let (b, i) = crate::flat::ext(raw)?;
            if b.local() != "sweet_berry_bush" {
                return None;
            }
            let age: i32 = b.get(i, "age")?.parse().ok()?;
            (age < 3).then(|| b.raw(b.with(i, "age", &(age + 1).to_string())))
        }
        _ => None,
    }
}

/// baa.e.k dropAndBlacklistHive · l dropHive (벌집 잊고 200 틱 찾기 쉼)
fn drop_and_blacklist(m: &mut Mob) {
    if let Some(s) = st_mut(m) {
        if let Some(h) = s.hive {
            s.bee_blacklist.push(h);
            while s.bee_blacklist.len() > 3 {
                s.bee_blacklist.remove(0);
            }
        }
    }
    drop_hive(m);
}
fn drop_hive(m: &mut Mob) {
    if let Some(s) = st_mut(m) {
        s.hive = None;
        s.bee_cd_hive = 200;
    }
}

/// baa.k.o: 5 칸 안을 정품 나선 순서로 (dy 0,1,-1,2,-2… · 고리 i · dx·dz 0,1,-1,…)
fn find_flower(m: &Mob, c: &Ctx) -> Option<(i32, i32, i32)> {
    let me = bpos(m);
    let r = 5.0f64;
    let next = |v: i32| if v > 0 { -v } else { 1 - v };
    let mut dy = 0;
    while dy as f64 <= r {
        let mut i = 0;
        while (i as f64) < r {
            let mut dx = 0;
            while dx <= i {
                let mut dz = if dx < i && dx > -i { i } else { 0 };
                while dz <= i {
                    let p = (me.0 + dx, me.1 + dy - 1, me.2 + dz);
                    if near_block(p, me, r) && pollinate_ok(c, c.block(p.0, p.1, p.2)) {
                        return Some(p);
                    }
                    dz = next(dz);
                }
                dx = next(dx);
            }
            i += 1;
        }
        dy = next(dy);
    }
    None
}

/// BeeWanderGoal baa.l.g 의 방향: 벌집이 있고 22 밖이면 벌집 쪽, 아니면 보는 쪽
pub fn wander_dir(m: &Mob, c: &Ctx) -> DVec3 {
    if let Some(h) = hive_of(m).filter(|_| hive_valid(m, c)) {
        if !near_block(h, bpos(m), 22.0) {
            let d = DVec3::new(h.0 as f64 - m.b.pos.x, h.1 as f64 - m.b.pos.y, h.2 as f64 - m.b.pos.z);
            let l = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt().max(1e-6);
            return DVec3::new(d.x / l, d.y / l, d.z / l);
        }
    }
    let (yr, pr) = ((m.yaw as f64).to_radians(), (m.pitch as f64).to_radians());
    DVec3::new(-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos())
}

/// N() customServerAiStep + k() aiStep 의 서버 쪽 (living 의 pre_living 에서)
pub fn server_step(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    // hurt: 맞으면 꽃가루 그만 (bC.l)
    if m.hurt_time == 10 {
        if let Some(s) = st_mut(m) {
            s.bee_pollinating = false;
        }
    }
    // N: 물속 20 틱 넘으면 익사 1
    let wet = m.b.in_water;
    let (mut under, mut stung_t) = st(m).map(|s| (s.bee_wet, s.bee_sting_t)).unwrap_or_default();
    under = if wet { under + 1 } else { 0 };
    if under > 20 {
        super::living::self_damage(m, super::living::Source::Drown, 1.0, c, fx);
    }
    // 침 쏜 벌: 5 틱마다 rand(clamp(1200 − 틱, 1, 1200)) == 0 이면 죽음 (generic, 체력만큼)
    if stung(m) {
        stung_t += 1;
        if stung_t % 5 == 0 && m.rng.next_int_n((1200 - stung_t).clamp(1, 1200)) == 0 {
            let h = m.health;
            // apk.n generic — isrv 에 generic 이 없어 갑옷 무시 갈래(벌 갑옷 0 이라 같은 값)
            super::living::self_damage(m, super::living::Source::OutOfWorld, h, c, fx);
        }
    }
    let nec = nectar(m);
    if let Some(s) = st_mut(m) {
        s.bee_wet = under;
        s.bee_sting_t = stung_t;
        if !nec {
            s.bee_poll += 1;
        }
    }
    update_anger(m, c);
    // k: 기다림 시간들 줄이기 · 구르기 깃발 · 20 틱마다 벌집 확인
    if let Some(s) = st_mut(m) {
        s.bee_stay_out = (s.bee_stay_out - 1).max(0);
        s.bee_cd_hive = (s.bee_cd_hive - 1).max(0);
        s.bee_cd_flower = (s.bee_cd_flower - 1).max(0);
    }
    let roll = angry(m) && !stung(m) && m.attack_target.and_then(|e| c.ent(e)).is_some_and(|e| dist_sq(e.pos, m.b.pos) < 4.0);
    set_flag(m, F_ROLL, roll);
    if m.ticks % 20 == 0 && !hive_valid(m, c) {
        if let Some(s) = st_mut(m) {
            s.hive = None;
        }
    }
}

/// aqs.a(aag, false) updatePersistentAnger
fn update_anger(m: &mut Mob, c: &Ctx) {
    let target = m.attack_target.and_then(|e| c.ent(e)).cloned();
    let angry_at = st(m).and_then(|s| s.angry_at);
    let dead = target.as_ref().map(|t| !t.alive).unwrap_or(true);
    // 대상이 없거나 죽었고, 화난 상대가 몹이면 화 풀림
    if dead && angry_at.is_some_and(|u| c.ents.iter().any(|e| !e.player && e.uuid == u)) {
        stop_angry(m);
        return;
    }
    if let Some(t) = &target {
        if angry_at != Some(t.uuid) {
            let r = 400 + m.rng.next_int_n(381);
            if let Some(s) = st_mut(m) {
                s.angry_at = Some(t.uuid);
                s.anger = r;
            }
            m.meta_dirty = true;
        }
    }
    let a = st(m).map(|s| s.anger).unwrap_or(0);
    if a > 0 {
        if let Some(s) = st_mut(m) {
            s.anger = a - 1;
        }
        if a - 1 == 0 {
            stop_angry(m);
        } else if (a - 1) % 20 == 0 {
            m.meta_dirty = true;
        }
    }
}

/// 벌이 세계에 미치는 일 (Server 가 있어야 함)
pub enum BeeFx {
    /// baa.d.c → ccg.a(aqa, boolean) addOccupant
    Enter { eid: i32, pos: (i32, i32, i32), nectar: bool },
    /// baa.B doHurtTarget (침): 맞으면 독(초) · 침 쏨 · 화 풀림 · 소리
    Sting { by: i32, target: i32, damage: f32, poison: i32 },
}

pub fn apply(srv: &mut crate::server::Server, f: BeeFx) {
    match f {
        BeeFx::Enter { eid, pos, nectar } => {
            super::hive::add_occupant(srv, eid, pos, nectar);
        }
        BeeFx::Sting { by, target, damage, poison } => {
            let hp = |s: &crate::server::Server| s.players.iter().find(|p| p.eid == target).map(|p| p.health).or_else(|| s.mobs.list.iter().find(|m| m.eid == target).map(|m| m.health));
            let before = hp(srv);
            super::living::apply(srv, vec![Fx::Attack { by, target, damage, knock: 0, fire: 0 }]);
            // 성공 판정 근사: 체력이 줄었음 (정품 hurt() 의 참/거짓 — 흡수·무적 틱에 다를 수 있음)
            if before.is_none() || hp(srv) >= before {
                return;
            }
            if poison > 0 {
                super::m12::give_effect(srv, target, 19, poison * 20, 0);
            }
            if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == by) {
                set_flag(m, F_STUNG, true);
                stop_angry(m);
                let p = m.b.pos;
                super::sound(srv, "entity.bee.sting", p.x, p.y, p.z, 1.0, 1.0);
            }
        }
    }
}

/// Ent 로 벌인가
pub fn is_bee(e: &Ent) -> bool {
    e.kind == Some(BEE)
}
