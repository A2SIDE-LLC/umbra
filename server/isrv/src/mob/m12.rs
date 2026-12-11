//! ---- isrv12b ---- 1.12.2 서버에만 있는 몹 (정품 1.12.2 서버 디컴파일 대조, docs/lanes/isrv-v1122.md §8):
//! 셜커 adi · 북극곰 aae · 라마 aas(aan·aao) · 변명자 adq · 소환사 acx · 벡스 adp · 앵무새 aac(aah·wb) · 환술사 adc
//! (공통: 습격자 aco · 주문 adm). 투사체(셜커 탄 aer · 라마 침 aeo · 송곳니 aej)는 v1122/proj.rs.
//! 1.8.9 서버에선 만들어지지 않는다 (kinds::ALL12 는 1.12.2 서버에서만 이름·번호로 찾힘).
//!
//! 1.12 의 일반 AI 작업(xl·yc·yb·wz·xo·xy·xd·yt·yw …)은 isrv 의 1.8.9 작업(ri·rz·ry·ra·rl·rv·rc·sm·sp)을 그대로 쓴다 —
//! 숫자(우선순위·속도·거리)는 1.12 생성자대로, 작업 안의 1.9~1.12 차이(예: yc 물 피하기, xl 의 vq 보기)는 미확인.

use super::ai::{self, Task, TargetBase};
use super::phys::{Aabb, DVec3};
use super::{dist_sq, Ctx, Ent, Extra, Fx, Kind, Mob};
use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct Shulker {
    /// adi.a AttachFace (fa 순서 0 아래 1 위 2 북 3 남 4 서 5 동)
    pub face: u8,
    /// adi.b 붙은 칸 (None = 아직 안 정함 → 첫 틱에 지금 칸)
    pub attach: Option<(i32, i32, i32)>,
    /// adi.c Peek 0..100
    pub peek: u8,
    /// adi.bx Color (16 = 기본 보라 — ahs.k 10 이 아니라 adi.by = ahs.k → a() 10)
    pub color: u8,
    /// adi.bC / bB 열림 보간 (서버도 상자 크기에 쓴다)
    pub amt: f32,
    pub prev_amt: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Illager {
    /// aco.a 깃발 (1 = 공격 자세 — 변명자 a(boolean)·환술사 p(boolean))
    pub flags: u8,
    /// adm.c 주문 (0 없음 1 소환 2 송곳니 3 울롤로 4 분신 5 실명)
    pub spell: u8,
    /// adm.b SpellTicks
    pub spell_ticks: i32,
    /// adq.b Johnny
    pub johnny: bool,
    /// acx.c 울롤로 대상 양
    pub wololo: Option<i32>,
    /// adc.c 분신 흔들림 (클라 그림 — 서버는 세기만)
    pub mirror: i32,
}

#[derive(Clone, Debug, Default)]
pub struct Vex {
    /// adp.a 깃발 1 = 돌진
    pub charging: bool,
    /// adp.b 부른 소환사 eid
    pub owner: Option<i32>,
    /// adp.c BoundX/Y/Z
    pub bound: Option<(i32, i32, i32)>,
    /// adp.bx/by LifeTicks (없으면 영원)
    pub life: Option<i32>,
}

#[derive(Clone, Debug)]
pub enum M12 {
    Shulker(Shulker),
    Illager(Illager),
    Vex(Vex),
}

/// 동물 몹 (북극곰·라마·앵무새) 의 덧칸 — super::Animal.m12
#[derive(Clone, Debug, Default)]
pub struct AnimalM12 {
    /// aae.bx 선 자세
    pub standing: bool,
    /// aae.bB 경고 소리 쿨다운 (40)
    pub warn: i32,
    /// aas.bH Strength 1..5
    pub strength: i32,
    /// aas.bJ Variant 0..3 (앵무새 aac.bG 0..4 도 여기)
    pub variant: i32,
    /// aas.bI 깔개 색 (-1 없음)
    pub decor: i32,
    /// aas.bL 앞 라마 (카라반) eid / bM 뒤 라마
    pub head: Option<i32>,
    pub follower: Option<i32>,
    /// aas.bK 막 침을 뱉음 (aas.c 가 한 번 끊는다)
    pub spat: bool,
    /// aac.bN 주크박스 근처 춤추기
    pub party: bool,
    /// 재생 중인 주크박스 위치
    pub jukebox: Option<(i32, i32, i32)>,
}

pub fn extra_for(kind: Kind) -> Option<Extra> {
    Some(match kind {
        Kind::Shulker => Extra::M12(M12::Shulker(Shulker { color: 10, ..Default::default() })),
        Kind::Vindicator | Kind::Evoker | Kind::Illusioner => Extra::M12(M12::Illager(Illager::default())),
        Kind::Vex => Extra::M12(M12::Vex(Vex::default())),
        Kind::PolarBear | Kind::Llama | Kind::Parrot => Extra::Animal(super::Animal { m12: AnimalM12 { strength: 1, decor: -1, ..Default::default() }, ..Default::default() }),
        _ => return None,
    })
}

fn sh(m: &Mob) -> Option<&Shulker> {
    match &m.x {
        Extra::M12(M12::Shulker(s)) => Some(s),
        _ => None,
    }
}
fn sh_mut(m: &mut Mob) -> Option<&mut Shulker> {
    match &mut m.x {
        Extra::M12(M12::Shulker(s)) => Some(s),
        _ => None,
    }
}
fn ill_mut(m: &mut Mob) -> Option<&mut Illager> {
    match &mut m.x {
        Extra::M12(M12::Illager(s)) => Some(s),
        _ => None,
    }
}
fn vex_mut(m: &mut Mob) -> Option<&mut Vex> {
    match &mut m.x {
        Extra::M12(M12::Vex(s)) => Some(s),
        _ => None,
    }
}
fn an(m: &Mob) -> Option<&AnimalM12> {
    match &m.x {
        Extra::Animal(a) if m.kind.only_1122() => Some(&a.m12),
        _ => None,
    }
}
fn an_mut(m: &mut Mob) -> Option<&mut AnimalM12> {
    match &mut m.x {
        Extra::Animal(a) => Some(&mut a.m12),
        _ => None,
    }
}

/// 셜커 닫힘 (adi.ds: Peek 0)
pub fn shulker_closed(m: &Mob) -> bool {
    sh(m).is_some_and(|s| s.peek == 0)
}

/// adi.a(int) setPeekTick: 0 이면 "Covered armor bonus" +20 (adh.h 방어) 와 닫힘 소리, 아니면 열림 소리
fn set_peek(m: &mut Mob, v: u8) {
    let Some(s) = sh_mut(m) else { return };
    if s.peek == v {
        return;
    }
    s.peek = v;
    m.meta_dirty = true;
    let name = if v == 0 { "entity.shulker.close" } else { "entity.shulker.open" };
    m.pending_sounds.push((name, 1.0, 1.0));
}

/// 1.12 vp.cg 방어 기본값에 더할 것 (adi.bA Covered armor bonus 20)
pub fn armor_bonus(m: &Mob) -> f64 {
    if shulker_closed(m) {
        20.0
    } else {
        0.0
    }
}

// ───────── 작업 ─────────

#[derive(Clone, Debug)]
pub enum M12Task {
    /// adi.a 셜커 쏘기 (mutex 3)
    ShulkerAttack { timer: i32 },
    /// adi.e 가끔 열기 (mutex 0)
    ShulkerPeek { timer: i32 },
    /// adi.d 가까운 플레이어 (yw, 붙은 축으로만 4칸 — 평화로움이면 안 함)
    ShulkerTarget { found: Option<i32>, t: TargetBase },
    /// aae.e 아기이거나 불탈 때만 겁먹기 (xy 2.0)
    BearPanic(Box<Task>),
    /// aae.a 둘레(8,4,8)에 아기 곰이 있을 때만, 따라가는 거리 ½ 로 플레이어 (yw 20, 보임)
    BearNearest(Box<Task>),
    /// adm.b 주문 거는 동안 서서 대상 보기 (mutex 3)
    Cast,
    /// adm.c 주문 (mutex 0): 남은 틱 c, 다음 쓸 수 있는 틱 d
    Spell { kind: u8, warm: i32, next: i32 },
    /// adp.a 돌진 (mutex 1)
    VexCharge,
    /// adp.d 둘레 아무 데나 날기 (mutex 1)
    VexWander,
    /// adp.b 소환사의 대상을 따라 노림 (za — mutex 1)
    VexCopy { t: TargetBase },
    /// xk 카라반 따라가기 (mutex 1)
    Caravan { speed: f64, timer: i32 },
    /// aas.c (yt): 막 침을 뱉었으면 한 번 끊김
    LlamaHurt(Box<Task>),
    /// aas.a 길들지 않은 늑대 (yw 16, 안 보여도, 따라가는 거리 ¼)
    LlamaWolf(Box<Task>),
    /// yi 앵무새 앉기 (mutex 5)
    Sit { order: bool },
    /// xb / yo 앵무새 아무 데나 날기 (mutex 1)
    ParrotWander { t: DVec3 },
    /// ---- fix12s-mob ---- ye EntityAIAttackRangedBow (스켈레톤·스트레이·위더 스켈레톤 acp · 환술사 adc), mutex 3.
    /// speed b · cooldown c · range² d · attack_time e · see_time f · 옆걸음 방향 g(시계)·h(뒤) · strafe_time i
    Bow12 { speed: f64, cooldown: i32, range2: f32, attack_time: i32, see_time: i32, cw: bool, back: bool, strafe_time: i32 },
}

impl M12Task {
    pub fn mutex(&self) -> u32 {
        match self {
            M12Task::ShulkerAttack { .. } | M12Task::Cast => 3,
            M12Task::ShulkerPeek { .. } | M12Task::Spell { .. } => 0,
            M12Task::ShulkerTarget { .. } | M12Task::VexCharge | M12Task::VexWander | M12Task::VexCopy { .. } | M12Task::Caravan { .. } | M12Task::ParrotWander { .. } => 1,
            M12Task::BearPanic(t) | M12Task::BearNearest(t) | M12Task::LlamaHurt(t) | M12Task::LlamaWolf(t) => t.mutex(),
            M12Task::Sit { .. } => 5,
            M12Task::Bow12 { .. } => 3,
        }
    }
}

/// 생성자 r(): 작업 목록. 다룬 종류면 true
pub fn setup_tasks(m: &mut Mob) -> bool {
    let wander = |speed: f64| Task::Wander { speed, chance: 120, t: DVec3::ZERO, must: false };
    let watch = |range: f32, chance: f32| Task::Watch { range, chance, target: None, time: 0 };
    let idle = || Task::LookIdle { dx: 0.0, dz: 0.0, time: 0 };
    let hurt = |call_help: bool| Task::HurtBy { call_help, seq: 0, t: TargetBase { check_sight: false, unseen: 0 } };
    let nearest_of = |f: fn(&Ent) -> bool, check_sight: bool, chance: i32| Task::Nearest { chance, check_sight, spider: false, sheep: false, filter: Some(f), found: None, t: TargetBase { check_sight, unseen: 0 } };
    let players = |check_sight: bool| Task::Nearest { chance: 10, check_sight, spider: false, sheep: false, filter: None, found: None, t: TargetBase { check_sight, unseen: 0 } };
    let melee = |speed: f64, long: bool| Task::Melee { speed, long_memory: long, only: None, delay: 0, cooldown: 0, last: DVec3::ZERO, spider: false, checked: 0, ticks: 0 };
    let spell = |kind: u8| Task::M12(M12Task::Spell { kind, warm: 0, next: 0 });
    let (t, g) = (&mut m.tasks, &mut m.targets);
    match m.kind {
        Kind::Shulker => {
            // adi.r: 1 xl(aed 8) · 4 쏘기 · 7 열기 · 8 yb / 대상 1 yt(true) · 2 adi.d · 3 adi.c (팀이 있을 때만 — isrv 팀 없음, 넣지 않음)
            t.add(1, watch(8.0, 0.02));
            t.add(4, Task::M12(M12Task::ShulkerAttack { timer: 0 }));
            t.add(7, Task::M12(M12Task::ShulkerPeek { timer: 0 }));
            t.add(8, idle());
            g.add(1, hurt(true));
            g.add(2, Task::M12(M12Task::ShulkerTarget { found: None, t: TargetBase { check_sight: true, unseen: 0 } }));
        }
        Kind::PolarBear => {
            // aae.r: 0 wz · 1 aae.d(xo 1.25 긴 기억) · 1 aae.e(xy 2.0) · 4 xd 1.25 · 5 yc 1.0 · 6 xl(aed 6) · 7 yb / 대상 1 aae.c · 2 aae.a
            t.add(0, Task::Swim);
            t.add(1, melee(1.25, true));
            t.add(1, Task::M12(M12Task::BearPanic(Box::new(Task::Panic { speed: 2.0, t: DVec3::ZERO }))));
            t.add(4, Task::FollowParent { speed: 1.25, parent: None, delay: 0 });
            t.add(5, wander(1.0));
            t.add(6, watch(6.0, 0.02));
            t.add(7, idle());
            g.add(1, hurt(false));
            let mut n = players(true);
            if let Task::Nearest { chance, .. } = &mut n {
                *chance = 20;
            }
            g.add(2, Task::M12(M12Task::BearNearest(Box::new(n))));
        }
        Kind::Llama => {
            // aas.r: 0 wz · 1 yh(타면 날뜀 — 탈 수 없어 안 넣음) · 2 xk 2.1 · 3 yd(1.25, 40, 20) · 3 xy 1.2 · 4 wv(길들여야 — 안 넣음) · 5 xd 1.0 · 6 yp 0.7 · 7 xl(aed 6) · 8 yb
            // 대상 1 aas.c(yt false) · 2 aas.a(늑대)
            t.add(0, Task::Swim);
            t.add(2, Task::M12(M12Task::Caravan { speed: 2.1, timer: 0 }));
            t.add(3, Task::Arrow { speed: 1.25, min: 40, max: 40, range: 20.0, target: None, timer: -1, seen: 0 });
            t.add(3, Task::Panic { speed: 1.2, t: DVec3::ZERO });
            t.add(5, Task::FollowParent { speed: 1.0, parent: None, delay: 0 });
            t.add(6, wander(0.7));
            t.add(7, watch(6.0, 0.02));
            t.add(8, idle());
            g.add(1, Task::M12(M12Task::LlamaHurt(Box::new(hurt(false)))));
            g.add(2, Task::M12(M12Task::LlamaWolf(Box::new(nearest_of(|e| e.kind == Some(Kind::Wolf) && e.tame.is_none(), false, 16)))));
        }
        Kind::Vindicator => {
            // adq.r: 0 wz · 4 xo(1.0 짧은 기억) · 8 yc 0.6 · 9 xl(aed 3, 1.0) · 10 xl(vq 8) / 대상 1 yt(true, adq) · 2 플레이어 · 3 주민 · 3 골렘 · 4 Johnny
            t.add(0, Task::Swim);
            t.add(4, melee(1.0, false));
            t.add(8, wander(0.6));
            t.add(9, watch(3.0, 1.0));
            t.add(10, watch(8.0, 0.02));
            g.add(1, hurt(true));
            g.add(2, players(true));
            g.add(3, nearest_of(ai::is_villager, true, 10));
            g.add(3, nearest_of(ai::is_golem, true, 10));
            g.add(4, nearest_of(johnny_ok, true, 1));
        }
        Kind::Evoker => {
            // acx.r: 0 wz · 1 acx.b(주문 보기) · 2 ws(aed 8, 0.6, 1.0) · 4 소환 · 5 송곳니 · 6 울롤로 · 8 yc 0.6 · 9 xl(aed 3, 1.0) · 10 xl(vq 8)
            // 대상 1 yt(true, acx) · 2 플레이어(보임, 300틱 — 미확인: b(300) 은 안 보인 채 견딜 틱) · 3 주민(안 보여도) · 3 골렘(안 보여도)
            t.add(0, Task::Swim);
            t.add(1, Task::M12(M12Task::Cast));
            t.add(2, Task::More(super::more::MoreTask::Avoid { what: ai::is_player, dist: 8.0, far: 0.6, near: 1.0, from: None, t: DVec3::ZERO, untamed: false }));
            t.add(4, spell(1));
            t.add(5, spell(2));
            t.add(6, spell(3));
            t.add(8, wander(0.6));
            t.add(9, watch(3.0, 1.0));
            t.add(10, watch(8.0, 0.02));
            g.add(1, hurt(true));
            g.add(2, players(true));
            g.add(3, nearest_of(ai::is_villager, false, 10));
            g.add(3, nearest_of(ai::is_golem, false, 10));
        }
        Kind::Illusioner => {
            // adc.r: 0 wz · 1 adm.b · 4 분신(b) · 5 실명(a) · 6 ye(0.5, 20, 15 — isrv sa 활 작업으로) · 8 yc 0.6 · 9 xl(aed 3, 1.0) · 10 xl(vq 8)
            t.add(0, Task::Swim);
            t.add(1, Task::M12(M12Task::Cast));
            t.add(4, spell(4));
            t.add(5, spell(5));
            // ---- fix12s-mob ---- ye(0.5, 20, 15) 그대로
            t.add(6, bow12(0.5, 20, 15.0));
            t.add(8, wander(0.6));
            t.add(9, watch(3.0, 1.0));
            t.add(10, watch(8.0, 0.02));
            g.add(1, hurt(true));
            g.add(2, players(true));
            g.add(3, nearest_of(ai::is_villager, false, 10));
            g.add(3, nearest_of(ai::is_golem, false, 10));
        }
        Kind::Vex => {
            // adp.r: 0 wz · 4 돌진 · 8 날기 · 9 xl(aed 3, 1.0) · 10 xl(vq 8) / 대상 1 yt(true, adp) · 2 소환사 대상 · 3 플레이어
            t.add(0, Task::Swim);
            t.add(4, Task::M12(M12Task::VexCharge));
            t.add(8, Task::M12(M12Task::VexWander));
            t.add(9, watch(3.0, 1.0));
            t.add(10, watch(8.0, 0.02));
            g.add(1, hurt(true));
            g.add(2, Task::M12(M12Task::VexCopy { t: TargetBase { check_sight: false, unseen: 0 } }));
            g.add(3, players(true));
        }
        Kind::Parrot => {
            // aac.r: 0 xy 1.25 · 0 wz · 1 xl(aed 8) · 2 yi 앉기 · 2 xb 주인 따라 날기(1.0, 5, 1) · 2 yo 날며 돌기 1.0 · 3 xi 어깨 · 3 xa 따라가기(1.0, 3, 7)
            // 어깨(xi)·다른 몹 따라가기(xa) 는 미구현. xb 는 isrv rb(주인 따라가기)로
            t.add(0, Task::Panic { speed: 1.25, t: DVec3::ZERO });
            t.add(0, Task::Swim);
            t.add(1, watch(8.0, 0.02));
            t.add(2, Task::M12(M12Task::Sit { order: false }));
            t.add(2, Task::More(super::more::MoreTask::FollowOwner { speed: 1.0, min: 5.0, max: 1.0, timer: 0, saved_avoid: false, owner: None }));
            t.add(2, Task::M12(M12Task::ParrotWander { t: DVec3::ZERO }));
        }
        _ => return false,
    }
    true
}

/// adq.c: Johnny 는 vp 이고 cS() (살아 있는 것 — 같은 편 습격자는 r(vg) 이 걸러냄)
fn johnny_ok(e: &Ent) -> bool {
    !e.kind.is_some_and(|k| k.illager())
}

fn target_of<'a>(m: &Mob, c: &'a Ctx) -> Option<&'a Ent> {
    m.attack_target.and_then(|t| c.ent(t))
}

pub fn should(task: &mut M12Task, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) -> bool {
    match task {
        // ye.a(): 대상이 있고 f() 주손에 활
        M12Task::Bow12 { .. } => target_of(m, c).is_some() && holds_bow(m),
        M12Task::ShulkerAttack { .. } => target_of(m, c).is_some_and(|t| t.alive) && c.difficulty != 0,
        M12Task::ShulkerPeek { .. } => m.attack_target.is_none() && m.rng.next_int_n(40) == 0,
        M12Task::ShulkerTarget { found, .. } => {
            if c.difficulty == 0 || m.rng.next_int_n(10) != 0 {
                return false;
            }
            let follow = m.attrs.follow;
            let face = sh(m).map(|s| s.face).unwrap_or(0);
            // adi.d.a(double): 붙은 면의 축(fa.k)만 4칸, 다른 두 축은 따라가는 거리
            let bb = match face {
                4 | 5 => m.b.bb.grow(4.0, follow, follow),
                2 | 3 => m.b.bb.grow(follow, follow, 4.0),
                _ => m.b.bb.grow(follow, 4.0, follow),
            };
            let mut best: Option<(f64, Ent)> = None;
            for e in c.ents.iter().filter(|e| e.player && e.alive && bb.intersects(&e.bb)) {
                let d = m.dist_sq_ent(e);
                if best.as_ref().is_none_or(|b| d < b.0) {
                    best = Some((d, e.clone()));
                }
            }
            let Some((_, e)) = best else { return false };
            if !ai::suitable(m, c, &e, false, true) {
                return false;
            }
            *found = Some(e.eid);
            true
        }
        M12Task::BearPanic(t) => (m.child() || m.burning()) && ai::should(t, m, c, fx),
        M12Task::BearNearest(t) => {
            if m.child() {
                return false;
            }
            if ai::should(t, m, c, fx) {
                let bb = m.b.bb.grow(8.0, 4.0, 8.0);
                if c.ents.iter().any(|e| e.kind == Some(Kind::PolarBear) && e.child && e.alive && bb.intersects(&e.bb)) {
                    // aae.a.i(): 따라가는 거리 ½
                    if let Task::Nearest { found: Some(f), .. } = &**t {
                        let half = m.attrs.follow * 0.5;
                        if c.ent(*f).is_some_and(|e| m.dist_sq_ent(e) <= half * half) {
                            return true;
                        }
                    }
                }
            }
            m.set_target(None);
            false
        }
        M12Task::Cast => m.alive() && ill(m).is_some_and(|i| i.spell_ticks > 0),
        M12Task::Spell { kind, next, .. } => {
            let casting = ill(m).is_some_and(|i| i.spell_ticks > 0);
            match *kind {
                // acx.d 울롤로: 대상 없을 때·mobGriefing·둘레(16,4,16) 파란 양
                3 => {
                    if m.attack_target.is_some() || casting || m.ticks < *next || !c.griefing {
                        return false;
                    }
                    let bb = m.b.bb.grow(16.0, 4.0, 16.0);
                    let sheep: Vec<i32> = c.ents.iter().filter(|e| e.kind == Some(Kind::Sheep) && e.alive && e.color == 11 && bb.intersects(&e.bb)).map(|e| e.eid).collect();
                    if sheep.is_empty() {
                        return false;
                    }
                    let pick = sheep[m.rng.next_int_n(sheep.len() as i32) as usize];
                    if let Some(i) = ill_mut(m) {
                        i.wololo = Some(pick);
                    }
                    true
                }
                _ => {
                    if m.attack_target.is_none() || casting || m.ticks < *next {
                        return false;
                    }
                    match *kind {
                        // acx.c: 둘레 16 벡스 수 < rand(8)+1
                        1 => {
                            let bb = m.b.bb.grow(16.0, 16.0, 16.0);
                            let n = c.ents.iter().filter(|e| e.kind == Some(Kind::Vex) && e.alive && bb.intersects(&e.bb)).count() as i32;
                            m.rng.next_int_n(8) + 1 > n
                        }
                        // adc.b 분신: 투명이 아닐 때
                        4 => !super::effects::has(m, 14),
                        // adc.a 실명: 대상 eid 가 지난번과 다르고 지역 난이도 ≥ 보통(tz.c) — 대상 바뀜 비교는 미확인(eid 로)
                        5 => c.difficulty >= 2,
                        _ => true,
                    }
                }
            }
        }
        M12Task::VexCharge => {
            let Some(t) = target_of(m, c) else { return false };
            let t = t.clone();
            !m.mv.active && m.rng.next_int_n(7) == 0 && m.dist_sq_ent(&t) > 4.0
        }
        M12Task::VexWander => !m.mv.active && m.rng.next_int_n(7) == 0,
        M12Task::VexCopy { .. } => {
            let owner = match &m.x {
                Extra::M12(M12::Vex(v)) => v.owner,
                _ => None,
            };
            let Some(t) = owner.and_then(|o| c.ent(o)).and_then(|o| o.target).and_then(|t| c.ent(t)).cloned() else { return false };
            if !ai::suitable(m, c, &t, false, false) {
                return false;
            }
            m.set_target(Some(t.eid));
            true
        }
        M12Task::Caravan { .. } => caravan_should(m, c, fx),
        M12Task::LlamaHurt(t) | M12Task::LlamaWolf(t) => ai::should(t, m, c, fx),
        M12Task::Sit { order } => {
            // yi: 길들고 물·공중 아님, 주인이 없거나 맞지 않았으면 명령대로
            let tamed = matches!(&m.x, Extra::Animal(a) if a.tamed);
            tamed && !m.b.in_water && m.b.on_ground && *order
        }
        M12Task::ParrotWander { t } => {
            // yo: rand(120) 이 아니면 안 함 — 앵무새 머리 위 둘레로 (yo.f: 15·7 칸 공기, 없으면 rz 랜덤)
            if m.rng.next_int_n(120) != 0 {
                return false;
            }
            match ai::random_target(m, c, 8, 7, None) {
                Some(v) => {
                    *t = v;
                    true
                }
                None => false,
            }
        }
    }
}

fn ill(m: &Mob) -> Option<&Illager> {
    match &m.x {
        Extra::M12(M12::Illager(s)) => Some(s),
        _ => None,
    }
}

pub fn cont(task: &mut M12Task, m: &mut Mob, c: &Ctx) -> bool {
    match task {
        // ye.b(): (a() || !길 없음) && f()
        M12Task::Bow12 { .. } => (target_of(m, c).is_some() || !m.nav.no_path()) && holds_bow(m),
        M12Task::ShulkerAttack { .. } => target_of(m, c).is_some_and(|t| t.alive) && c.difficulty != 0,
        M12Task::ShulkerPeek { timer } => m.attack_target.is_none() && *timer > 0,
        M12Task::ShulkerTarget { t, .. } => c.difficulty != 0 && ai::target_cont(m, c, t),
        M12Task::BearPanic(t) | M12Task::BearNearest(t) | M12Task::LlamaWolf(t) => ai::cont(t, m, c),
        M12Task::LlamaHurt(t) => {
            if let Some(a) = an_mut(m) {
                if a.spat {
                    a.spat = false;
                    return false;
                }
            }
            ai::cont(t, m, c)
        }
        M12Task::Cast => ill(m).is_some_and(|i| i.spell_ticks > 0),
        M12Task::Spell { kind: 3, warm, .. } => ill(m).is_some_and(|i| i.wololo.is_some()) && *warm > 0,
        M12Task::Spell { warm, .. } => m.attack_target.is_some() && *warm > 0,
        M12Task::VexCharge => m.mv.active && matches!(&m.x, Extra::M12(M12::Vex(v)) if v.charging) && target_of(m, c).is_some_and(|t| t.alive),
        M12Task::VexWander => false,
        M12Task::VexCopy { t } => ai::target_cont(m, c, t),
        M12Task::Caravan { speed, timer } => {
            let Some(head) = an(m).and_then(|a| a.head) else { return false };
            let Some(h) = c.ent(head).cloned() else { return false };
            if !h.alive || !chain_ok(m.eid, 0) {
                return false;
            }
            let d = m.dist_sq_ent(&h);
            if d > 676.0 {
                if *speed <= 3.0 {
                    *speed *= 1.2;
                    *timer = 40;
                    return true;
                }
                if *timer == 0 {
                    return false;
                }
            }
            if *timer > 0 {
                *timer -= 1;
            }
            true
        }
        M12Task::Sit { order } => *order,
        M12Task::ParrotWander { .. } => !m.nav.no_path(),
    }
}

pub fn start(task: &mut M12Task, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match task {
        // ye.c(): p(true) 팔 들기 (acp.a 메타 — 1.8 꼴 와이어에 칸이 없어 안 보냄, 미확인)
        M12Task::Bow12 { .. } => {}
        M12Task::ShulkerAttack { timer } => {
            *timer = 20;
            set_peek(m, 100);
        }
        M12Task::ShulkerPeek { timer } => {
            *timer = 20 * (1 + m.rng.next_int_n(3));
            set_peek(m, 30);
        }
        M12Task::ShulkerTarget { found, t } => {
            m.set_target(found.take());
            t.unseen = 0;
        }
        M12Task::BearPanic(t) | M12Task::BearNearest(t) | M12Task::LlamaWolf(t) => ai::start(t, m, c, fx),
        M12Task::LlamaHurt(t) => ai::start(t, m, c, fx),
        M12Task::Cast => m.nav.clear(),
        M12Task::Spell { kind, warm, next } => {
            let (w, ticks, cool, prep, spell) = spell_numbers(*kind);
            *warm = w;
            *next = m.ticks + cool;
            if let Some(i) = ill_mut(m) {
                i.spell_ticks = ticks;
                i.spell = spell;
            }
            m.meta_dirty = true;
            m.pending_sounds.push((prep, 1.0, 1.0));
        }
        M12Task::VexCharge => {
            if let Some(t) = target_of(m, c).cloned() {
                // vp.f(1.0) 눈 자리
                let eye = DVec3::new(t.pos.x, t.pos.y + t.eye, t.pos.z);
                m.mv = super::MoveHelper { x: eye.x, y: eye.y, z: eye.z, speed: 1.0, active: true };
                if let Some(v) = vex_mut(m) {
                    v.charging = true;
                }
                m.meta_dirty = true;
                m.pending_sounds.push(("entity.vex.charge", 1.0, 1.0));
            }
        }
        M12Task::VexWander => {}
        M12Task::VexCopy { t } => t.unseen = 0,
        M12Task::Caravan { .. } => {}
        M12Task::Sit { .. } => {
            m.nav.clear();
            if let Extra::Animal(a) = &mut m.x {
                a.sitting = true;
            }
            m.meta_dirty = true;
        }
        M12Task::ParrotWander { t } => {
            let v = *t;
            m.move_to(c, v.x, v.y, v.z, 1.0);
        }
    }
}

/// adm.c 의 (c 남은 틱 m(), adm.b f(), d 다음 i(), 준비 소리 k(), 주문 l()) — acx.c 소환 · acx.a 송곳니 · acx.d 울롤로 · adc.b 분신 · adc.a 실명
fn spell_numbers(kind: u8) -> (i32, i32, i32, &'static str, u8) {
    match kind {
        1 => (20, 100, 340, "entity.evocation_illager.prepare_summon", 1),
        2 => (20, 40, 100, "entity.evocation_illager.prepare_attack", 2),
        3 => (40, 60, 140, "entity.evocation_illager.prepare_wololo", 3),
        4 => (20, 20, 340, "entity.illusion_illager.prepare_mirror", 4),
        _ => (20, 20, 180, "entity.illusion_illager.prepare_blindness", 5),
    }
}

pub fn reset(task: &mut M12Task, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match task {
        // ye.d(): p(false) · f = 0 · e = −1 · cN()
        M12Task::Bow12 { see_time, attack_time, .. } => {
            *see_time = 0;
            *attack_time = -1;
            reset_hand(m);
        }
        M12Task::ShulkerAttack { .. } => set_peek(m, 0),
        M12Task::ShulkerPeek { .. } => {
            if m.attack_target.is_none() {
                set_peek(m, 0);
            }
        }
        M12Task::ShulkerTarget { .. } | M12Task::VexCopy { .. } => m.set_target(None),
        M12Task::BearPanic(t) | M12Task::BearNearest(t) | M12Task::LlamaHurt(t) | M12Task::LlamaWolf(t) => ai::reset(t, m, c, fx),
        M12Task::Cast => {
            if let Some(i) = ill_mut(m) {
                i.spell = 0;
            }
            m.meta_dirty = true;
        }
        M12Task::Spell { kind: 3, .. } => {
            if let Some(i) = ill_mut(m) {
                i.wololo = None;
            }
        }
        M12Task::Spell { .. } => {}
        M12Task::VexCharge => {
            if let Some(v) = vex_mut(m) {
                v.charging = false;
            }
            m.meta_dirty = true;
        }
        M12Task::VexWander => {}
        M12Task::Caravan { speed, .. } => {
            // xk.d: dU() 카라반 풀기
            if let Some(a) = an_mut(m) {
                if let Some(h) = a.head.take() {
                    fx.push(Fx::M12(M12Fx::Follower { head: h, follower: None }));
                }
            }
            *speed = 2.1;
        }
        M12Task::Sit { .. } => {
            if let Extra::Animal(a) = &mut m.x {
                a.sitting = false;
            }
            m.meta_dirty = true;
        }
        M12Task::ParrotWander { .. } => {}
    }
}

pub fn update(task: &mut M12Task, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match task {
        M12Task::Bow12 { speed, cooldown, range2, attack_time, see_time, cw, back, strafe_time } => bow12_update(m, c, fx, *speed, *cooldown, *range2, attack_time, see_time, cw, back, strafe_time),
        M12Task::ShulkerAttack { timer } => {
            if c.difficulty == 0 {
                return;
            }
            *timer -= 1;
            let Some(t) = target_of(m, c).cloned() else { return };
            m.look_at(&t, 180.0, 180.0);
            if m.dist_sq_ent(&t) < 400.0 {
                if *timer <= 0 {
                    *timer = 20 + m.rng.next_int_n(10) * 20 / 2;
                    let face = sh(m).map(|s| s.face).unwrap_or(0);
                    // new aer(world, this, target, dl().k()) — 붙은 면의 축
                    fx.push(Fx::M12(M12Fx::Bullet { by: m.eid, target: t.eid, axis: axis_of(face) }));
                    let p = (m.rng.next_float() - m.rng.next_float()) * 0.2 + 1.0;
                    m.pending_sounds.push(("entity.shulker.shoot", 2.0, p));
                }
            } else {
                m.set_target(None);
            }
        }
        M12Task::ShulkerPeek { timer } => *timer -= 1,
        M12Task::ShulkerTarget { .. } => {}
        M12Task::BearPanic(t) | M12Task::BearNearest(t) | M12Task::LlamaHurt(t) | M12Task::LlamaWolf(t) => ai::update(t, m, c, fx),
        M12Task::Cast => {
            if let Some(t) = target_of(m, c).cloned() {
                m.look_at(&t, 10.0, 40.0);
            } else if let Some(s) = ill(m).and_then(|i| i.wololo).and_then(|s| c.ent(s)).cloned() {
                m.look_at(&s, 10.0, 40.0);
            }
        }
        M12Task::Spell { kind, warm, .. } => {
            *warm -= 1;
            if *warm == 0 {
                cast(*kind, m, c, fx);
                let name = if m.kind == Kind::Evoker { "entity.evocation_illager.cast_spell" } else { "entity.illusion_illager.cast_spell" };
                m.pending_sounds.push((name, 1.0, 1.0));
            }
        }
        M12Task::VexCharge => {
            let Some(t) = target_of(m, c).cloned() else { return };
            if m.b.bb.intersects(&t.bb) {
                super::ai::melee_hit(m, &t, fx);
                if let Some(v) = vex_mut(m) {
                    v.charging = false;
                }
                m.meta_dirty = true;
            } else if m.dist_sq_ent(&t) < 9.0 {
                m.mv = super::MoveHelper { x: t.pos.x, y: t.pos.y + t.eye, z: t.pos.z, speed: 1.0, active: true };
            }
        }
        M12Task::VexWander => {
            let base = match &m.x {
                Extra::M12(M12::Vex(v)) => v.bound,
                _ => None,
            }
            .unwrap_or((m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32));
            for _ in 0..3 {
                let p = (base.0 + m.rng.next_int_n(15) - 7, base.1 + m.rng.next_int_n(11) - 5, base.2 + m.rng.next_int_n(15) - 7);
                if c.block(p.0, p.1, p.2) >> 4 == 0 {
                    let (x, y, z) = (p.0 as f64 + 0.5, p.1 as f64 + 0.5, p.2 as f64 + 0.5);
                    m.mv = super::MoveHelper { x, y, z, speed: 0.25, active: true };
                    if m.attack_target.is_none() {
                        m.look_at_pos(x, y, z, 180.0, 20.0);
                    }
                    break;
                }
            }
        }
        M12Task::VexCopy { .. } => {}
        M12Task::Caravan { speed, .. } => {
            let Some(h) = an(m).and_then(|a| a.head).and_then(|h| c.ent(h)).cloned() else { return };
            let d = m.dist_sq_ent(&h).sqrt();
            let v = DVec3::new(h.pos.x - m.b.pos.x, h.pos.y - m.b.pos.y, h.pos.z - m.b.pos.z);
            let len = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
            if len > 1.0e-4 {
                let k = (d - 2.0).max(0.0) / len;
                let (x, y, z) = (m.b.pos.x + v.x * k, m.b.pos.y + v.y * k, m.b.pos.z + v.z * k);
                let s = *speed;
                m.move_to(c, x, y, z, s);
            }
        }
        M12Task::Sit { .. } => {}
        M12Task::ParrotWander { .. } => {}
    }
}

/// ye(몹, speed, cooldown, range) 생성자 (cooldown 0 = 난이도로)
pub fn bow12(speed: f64, cooldown: i32, range: f32) -> Task {
    Task::M12(M12Task::Bow12 { speed, cooldown, range2: range * range, attack_time: -1, see_time: 0, cw: false, back: false, strafe_time: -1 })
}

/// ye.f(): 주손이 활(air.g)
fn holds_bow(m: &Mob) -> bool {
    m.equipment[0].as_ref().is_some_and(|it| it.id == 261)
}

/// vp.cN() resetActiveHand (손 쓰기 메타 꺼짐)
pub fn reset_hand(m: &mut Mob) {
    if m.use_ticks.take().is_some() {
        m.meta_dirty = true;
    }
}

/// ye.e() updateTask
#[allow(clippy::too_many_arguments)]
fn bow12_update(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>, speed: f64, cooldown: i32, range2: f32, attack_time: &mut i32, see_time: &mut i32, cw: &mut bool, back: &mut bool, strafe_time: &mut i32) {
    let Some(t) = target_of(m, c).cloned() else { return };
    // vp.cK() updateActiveHand: 이 틱 쓴 시간 (정품은 엔티티 틱 앞에서 센다 — 작업만 손을 쓰므로 여기서)
    if let Some(u) = m.use_ticks.as_mut() {
        *u += 1;
    }
    let d = dist_sq(m.b.pos, DVec3::new(t.pos.x, t.bb.min.y, t.pos.z));
    let vis = m.can_see(c, &t);
    if vis != (*see_time > 0) {
        *see_time = 0;
    }
    if vis {
        *see_time += 1;
    } else {
        *see_time -= 1;
    }
    if !(d > range2 as f64) && *see_time >= 20 {
        m.nav.clear();
        *strafe_time += 1;
    } else {
        m.move_to_ent(c, &t, speed);
        *strafe_time = -1;
    }
    if *strafe_time >= 20 {
        if (m.rng.next_float() as f64) < 0.3 {
            *cw = !*cw;
        }
        if (m.rng.next_float() as f64) < 0.3 {
            *back = !*back;
        }
        *strafe_time = 0;
    }
    if *strafe_time > -1 {
        if d > (range2 * 0.75) as f64 {
            *back = false;
        } else if d < (range2 * 0.25) as f64 {
            *back = true;
        }
        // u().a(앞, 옆) strafe · vq.a(vg, 30, 30) faceEntity
        m.strafe12 = Some((if *back { -0.5 } else { 0.5 }, if *cw { 0.5 } else { -0.5 }));
        face_entity(m, &t, 30.0, 30.0);
    } else {
        m.look_at(&t, 30.0, 30.0);
    }
    if let Some(used) = m.use_ticks {
        if !vis && *see_time < -60 {
            reset_hand(m);
        } else if vis && used >= 20 {
            reset_hand(m);
            // acp.a(vp, ahg.b(쓴 틱))
            let force = crate::v1122::arrow12::bow_force(used);
            fx.push(Fx::Arrow { by: m.eid, target: t.eid, force });
            // acp.dm(): 어려움 20, 아니면 40 (cooldown 0 = 난이도로 — 정품은 dm() 부를 때 정해 둔다)
            *attack_time = if cooldown > 0 { cooldown } else if c.difficulty == 3 { 20 } else { 40 };
        }
    } else {
        *attack_time -= 1;
        if *attack_time <= 0 && *see_time >= -60 {
            // c(ub.a) setActiveHand
            m.use_ticks = Some(0);
            m.meta_dirty = true;
        }
    }
}

/// vq.a(vg, float, float) faceEntity: 몸 방향(v)·고개(w)를 바로 돌림 (0..360 감기 없음)
fn face_entity(m: &mut Mob, t: &Ent, dyaw: f32, dpitch: f32) {
    let dx = t.pos.x - m.b.pos.x;
    let dz = t.pos.z - m.b.pos.z;
    let dy = t.pos.y + t.eye - (m.b.pos.y + m.eye_height() as f64);
    let h = ((dx * dx + dz * dz) as f32).sqrt() as f64;
    let yaw = (dz.atan2(dx) * 180.0 / std::f64::consts::PI) as f32 - 90.0;
    let pitch = (-(dy.atan2(h) * 180.0 / std::f64::consts::PI)) as f32;
    let step = |cur: f32, tgt: f32, max: f32| cur + super::phys::wrap180(tgt - cur).clamp(-max, max);
    m.pitch = step(m.pitch, pitch, dpitch);
    m.yaw = step(m.yaw, yaw, dyaw);
}

/// adm.c.j() 주문 거는 순간
fn cast(kind: u8, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match kind {
        // acx.c: 소환사 둘레 (-2..2, +1, -2..2) 에 벡스 셋, 수명 20 × (30 + rand(90))
        1 => {
            for k in 0..3 {
                let (bx, by, bz) = (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32);
                let p = (bx - 2 + m.rng.next_int_n(5), by + 1, bz - 2 + m.rng.next_int_n(5));
                let seed = m.rng.next_long() ^ k;
                let mut v = Mob::new(Kind::Vex, p.0 as f64, p.1 as f64, p.2 as f64, seed);
                v.place(p.0 as f64, p.1 as f64, p.2 as f64, 0.0, 0.0);
                let life = 20 * (30 + m.rng.next_int_n(90));
                if let Extra::M12(M12::Vex(x)) = &mut v.x {
                    x.owner = Some(m.eid);
                    x.bound = Some(p);
                    x.life = Some(life);
                }
                vex_equip(&mut v);
                fx.push(Fx::Spawn(Box::new(v)));
            }
        }
        // acx.a 송곳니: 9칸 안이면 둘레 5+8, 아니면 대상 쪽 16 줄
        2 => {
            let Some(t) = target_of(m, c).cloned() else { return };
            let lo = t.pos.y.min(m.b.pos.y);
            let hi = t.pos.y.max(m.b.pos.y) + 1.0;
            let ang = (t.pos.z - m.b.pos.z).atan2(t.pos.x - m.b.pos.x) as f32;
            if m.dist_sq_ent(&t) < 9.0 {
                for i in 0..5 {
                    let a = ang + i as f32 * std::f32::consts::PI * 0.4;
                    fang(m, c, fx, m.b.pos.x + crate::mob::phys::mc_cos(a) as f64 * 1.5, m.b.pos.z + crate::mob::phys::mc_sin(a) as f64 * 1.5, lo, hi, a, 0);
                }
                for i in 0..8 {
                    let a = ang + i as f32 * std::f32::consts::PI * 2.0 / 8.0 + (std::f64::consts::PI * 2.0 / 5.0) as f32;
                    fang(m, c, fx, m.b.pos.x + crate::mob::phys::mc_cos(a) as f64 * 2.5, m.b.pos.z + crate::mob::phys::mc_sin(a) as f64 * 2.5, lo, hi, a, 3);
                }
            } else {
                for i in 0..16 {
                    let d = 1.25 * (i + 1) as f64;
                    fang(m, c, fx, m.b.pos.x + crate::mob::phys::mc_cos(ang) as f64 * d, m.b.pos.z + crate::mob::phys::mc_sin(ang) as f64 * d, lo, hi, ang, i);
                }
            }
        }
        // acx.d: 파란 양(11) → 빨강(14)
        3 => {
            if let Some(s) = ill(m).and_then(|i| i.wololo) {
                if c.ent(s).is_some_and(|e| e.alive) {
                    fx.push(Fx::M12(M12Fx::SheepColor { eid: s, color: 14 }));
                }
            }
        }
        // adc.b: 자기에게 투명 1200
        4 => super::effects::add(m, crate::potion::Effect { id: 14, amp: 0, dur: 1200, ambient: false, particles: true }),
        // adc.a: 대상에게 실명 400
        _ => {
            if let Some(t) = m.attack_target {
                fx.push(Fx::M12(M12Fx::Effect { target: t, id: 15, dur: 400, amp: 0 }));
            }
        }
    }
}

/// acx.a.a(x, z, 아래, 위, 각, 늦춤): 위에서 아래로 내려가며 이 칸이 안 단단하고 아래 칸 윗면이 단단한 곳 (칸이 공기가 아니면 그 블록 상자 꼭대기)
#[allow(clippy::too_many_arguments)]
fn fang(m: &Mob, c: &Ctx, fx: &mut Vec<Fx>, x: f64, z: f64, lo: f64, hi: f64, yaw: f32, warmup: i32) {
    let (bx, bz) = (x.floor() as i32, z.floor() as i32);
    let mut y = hi.floor() as i32;
    let stop = lo.floor() as i32 - 1;
    loop {
        let here = c.block(bx, y, bz);
        let below = c.block(bx, y - 1, bz);
        if !super::spawn::solid_top(c, bx, y, bz) && super::spawn::solid_top(c, bx, y - 1, bz) {
            let mut top = 0.0;
            if here >> 4 != 0 {
                // awt.d(world, pos) 상자: 반블록 등은 높이 — isrv 는 반블록 아래(44·126 메타 < 8)만 0.5 로 (그 밖 블록 모양 미확인)
                if matches!(here >> 4, 44 | 126 | 182) && here & 8 == 0 {
                    top = 0.5;
                }
            }
            let _ = below;
            fx.push(Fx::M12(M12Fx::Fangs { by: m.eid, x, y: y as f64 + top, z, yaw, warmup }));
            return;
        }
        y -= 1;
        if y < stop {
            return;
        }
    }
}

/// adp.a(ua): 철칼, 떨굼 확률 0
pub fn vex_equip(v: &mut Mob) {
    v.equipment[0] = Some(Item::new(267, 1, 0));
    v.drop_chances[0] = 0.0;
}

fn axis_of(face: u8) -> u8 {
    // fa.k(): 0·1 → Y(1), 2·3 → Z(2), 4·5 → X(0)
    match face {
        0 | 1 => 1,
        2 | 3 => 2,
        _ => 0,
    }
}

// ───────── 라마 카라반 (xk) ─────────

thread_local! {
    /// 이 틱 처음의 라마 카라반 상태 (eid → (끈에 묶임, 앞 라마, 뒤 라마 있음))
    static CARAVAN: RefCell<HashMap<i32, (bool, Option<i32>, bool)>> = RefCell::new(HashMap::new());
}

/// 몹 틱 앞 (mob::tick): 라마 상태를 모아 둔다
pub fn snapshot(list: &[Mob]) {
    CARAVAN.with(|c| {
        let mut c = c.borrow_mut();
        c.clear();
        for m in list.iter().filter(|m| m.kind == Kind::Llama && !m.removed) {
            let a = an(m).cloned().unwrap_or_default();
            c.insert(m.eid, (m.leashed, a.head, a.follower.is_some()));
        }
    });
}

fn llama(eid: i32) -> Option<(bool, Option<i32>, bool)> {
    CARAVAN.with(|c| c.borrow().get(&eid).copied())
}

/// xk.a(aas, int): 앞으로 8 단계 안에 끈에 묶인 라마가 있음
fn chain_ok(eid: i32, n: i32) -> bool {
    if n > 8 {
        return false;
    }
    match llama(eid) {
        Some((_, Some(h), _)) => llama(h).is_some_and(|x| x.0) || chain_ok(h, n + 1),
        _ => false,
    }
}

fn caravan_should(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) -> bool {
    if m.leashed || an(m).is_some_and(|a| a.head.is_some()) {
        return false;
    }
    let bb = m.b.bb.grow(9.0, 4.0, 9.0);
    let near: Vec<Ent> = c.ents.iter().filter(|e| e.kind == Some(Kind::Llama) && e.eid != m.eid && bb.intersects(&e.bb)).cloned().collect();
    let mut best: Option<(f64, i32)> = None;
    // 먼저 카라반에 든 것(앞이 있고 뒤가 없는), 없으면 끈에 묶인 것(뒤가 없는)
    for pass in 0..2 {
        for e in &near {
            let Some((leashed, head, has_f)) = llama(e.eid) else { continue };
            let ok = if pass == 0 { head.is_some() && !has_f } else { leashed && !has_f };
            if ok {
                let d = m.dist_sq_ent(e);
                if best.is_none_or(|b| d <= b.0) {
                    best = Some((d, e.eid));
                }
            }
        }
        if best.is_some() {
            break;
        }
    }
    let Some((d, h)) = best else { return false };
    if d < 4.0 {
        return false;
    }
    let head_leashed = llama(h).is_some_and(|x| x.0);
    if !head_leashed && !chain_ok(h, 1) {
        return false;
    }
    if let Some(a) = an_mut(m) {
        a.head = Some(h);
    }
    fx.push(Fx::M12(M12Fx::Follower { head: h, follower: Some(m.eid) }));
    true
}

// ───────── 세계에 미치는 일 ─────────

#[derive(Clone, Debug)]
pub enum M12Fx {
    /// adi.a: new aer(셜커, 대상, 축)
    Bullet { by: i32, target: i32, axis: u8 },
    /// aas.e(vp): 라마 침
    Spit { by: i32, target: i32 },
    /// acx.a: new aej(x, y, z, 각, 늦춤, 소환사)
    Fangs { by: i32, x: f64, y: f64, z: f64, yaw: f32, warmup: i32 },
    /// acx.d: 양 색 (aag.b(ahs))
    SheepColor { eid: i32, color: u8 },
    /// 효과 주기 (adc.a 실명 · aer 공중부양)
    Effect { target: i32, id: i32, dur: i32, amp: i32 },
    /// aas.a(aas)/dU(): 앞 라마의 bM (뒤 라마)
    Follower { head: i32, follower: Option<i32> },
    /// adi.B_: 뚜껑이 열릴 때 겹치는 엔티티를 열리는 방향으로 밀어냄
    ShulkerPush { eid: i32, bb: Aabb, dir: (i32, i32, i32), push: f64 },
}

pub fn apply(srv: &mut crate::server::Server, f: M12Fx) {
    match f {
        M12Fx::Bullet { by, target, axis } => crate::v1122::proj::bullet(srv, by, target, axis),
        M12Fx::Spit { by, target } => crate::v1122::proj::spit(srv, by, target),
        M12Fx::Fangs { by, x, y, z, yaw, warmup } => crate::v1122::proj::fangs(srv, by, x, y, z, yaw, warmup),
        M12Fx::SheepColor { eid, color } => {
            if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
                if let Extra::Animal(a) = &mut m.x {
                    a.color = color;
                    m.meta_dirty = true;
                }
            }
        }
        M12Fx::Effect { target, id, dur, amp } => give_effect(srv, target, id, dur, amp),
        M12Fx::Follower { head, follower } => {
            if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == head) {
                if let Some(a) = an_mut(m) {
                    a.follower = follower;
                }
            }
        }
        M12Fx::ShulkerPush { eid, bb, dir, push } => {
            let d = push + 0.01;
            let (dx, dy, dz) = (dir.0 as f64 * d, dir.1 as f64 * d, dir.2 as f64 * d);
            for m in &mut srv.mobs.list {
                if m.eid != eid && m.kind != Kind::Shulker && m.b.bb.intersects(&bb) {
                    m.b.pos.x += dx;
                    m.b.pos.y += dy;
                    m.b.pos.z += dz;
                    m.b.bb = m.b.bb.offset(dx, dy, dz);
                }
            }
            for p in &mut srv.players {
                if p.dead || p.spectator() {
                    continue;
                }
                let pbb = Aabb::new(p.x - 0.3, p.y, p.z - 0.3, p.x + 0.3, p.y + 1.8, p.z + 0.3);
                if pbb.intersects(&bb) {
                    p.x += dx;
                    p.y += dy;
                    p.z += dz;
                }
            }
        }
    }
}

/// 플레이어면 potion::add, 몹이면 effects::add
pub fn give_effect(srv: &mut crate::server::Server, target: i32, id: i32, dur: i32, amp: i32) {
    let e = crate::potion::Effect { id, amp, dur, ambient: false, particles: true };
    if let Some(i) = srv.players.iter().position(|p| p.eid == target) {
        crate::potion::add(srv, i, e);
    } else if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == target) {
        super::effects::add(m, e);
    }
}

// ───────── 몸 (틱마다) ─────────

thread_local! {
    /// 맞은 1.12 몹 (eid, 때린 쪽) — after_hurt 는 Ctx 가 필요해 다음 pre_living 에서 (한 틱 늦음 — 정품은 맞는 그 자리)
    static HURT: RefCell<Vec<(i32, Option<i32>)>> = const { RefCell::new(Vec::new()) };
}

pub fn queue_hurt(eid: i32, by: Option<i32>) {
    HURT.with(|h| h.borrow_mut().push((eid, by)));
}

/// m() 앞 — adi.B_ 셜커 붙이기·열림, adp.B_ 벡스 수명, adm.M 주문 틱, aae.B_ 경고 쿨다운
pub fn pre_living(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    if m.kind.only_1122() {
        let mine: Vec<Option<i32>> = HURT.with(|h| {
            let mut h = h.borrow_mut();
            let v = h.iter().filter(|x| x.0 == m.eid).map(|x| x.1).collect();
            h.retain(|x| x.0 != m.eid);
            v
        });
        for by in mine {
            after_hurt(m, c, by, fx);
        }
    }
    match m.kind {
        Kind::Shulker => shulker_tick(m, c, fx),
        Kind::Vex => {
            let mut hurt = false;
            if let Some(v) = vex_mut(m) {
                if let Some(l) = &mut v.life {
                    *l -= 1;
                    if *l <= 0 {
                        *l = 20;
                        hurt = true;
                    }
                }
            }
            if hurt {
                // ur.i starve (갑옷 무시 1)
                super::living::self_damage(m, super::living::Source::Wither, 1.0, c, fx);
            }
        }
        Kind::Vindicator | Kind::Evoker | Kind::Illusioner => {
            let target = m.attack_target.is_some();
            let vind = m.kind == Kind::Vindicator;
            let mut dirty = false;
            if let Some(i) = ill_mut(m) {
                if i.spell_ticks > 0 {
                    i.spell_ticks -= 1;
                }
                // adq.M: 대상이 있으면 공격 자세
                if vind {
                    let f = if target { 1 } else { 0 };
                    if i.flags & 1 != f {
                        i.flags = (i.flags & !1) | f;
                        dirty = true;
                    }
                }
            }
            m.meta_dirty |= dirty;
            if m.kind == Kind::Illusioner {
                if let Some(i) = ill_mut(m) {
                    i.mirror = (i.mirror - 1).max(0);
                }
                // adc.n: 1200틱마다 분신 자리 바꾸기 — 소리 entity.illusion_illager.mirror_move (투명일 때만, 클라 그림은 클라 몫)
                if super::effects::has(m, 14) && m.ticks % 1200 == 0 {
                    m.pending_sounds.push(("entity.illusion_illager.mirror_move", 1.0, 1.0));
                }
            }
        }
        Kind::PolarBear => {
            if let Some(a) = an_mut(m) {
                if a.warn > 0 {
                    a.warn -= 1;
                }
            }
        }
        Kind::Parrot => {
            parrot_jukebox(m, c);
            parrot_imitate(m, c, fx);
        }
        _ => {}
    }
}

/// aac.B_: 주변 3칸 안 재생 중인 주크박스(블록 84, meta & 1 != 0)가 있으면 춤추기
fn parrot_jukebox(m: &mut Mob, c: &Ctx) {
    let (px, py, pz) = (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32);
    let mut found = None;
    'outer: for dx in -3..=3 {
        for dy in -3..=3 {
            for dz in -3..=3 {
                let s = c.block(px + dx, py + dy, pz + dz);
                if (s >> 4) == 84 && (s & 1) != 0 {
                    found = Some((px + dx, py + dy, pz + dz));
                    break 'outer;
                }
            }
        }
    }
    if let Some(a) = an_mut(m) {
        let party = found.is_some();
        if a.party != party || a.jukebox != found {
            a.party = party;
            a.jukebox = found;
            m.meta_dirty = true;
        }
    }
}

/// adi.B_ (서버 쪽)
fn shulker_tick(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    let here = (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32);
    let Some(s) = sh_mut(m) else { return };
    let mut pos = *s.attach.get_or_insert(here);
    if m.riding.is_some() {
        // aS() 탄 채면 붙지 않음 (몸 돌기는 탈것)
        return;
    }
    // 붙은 칸에 피스톤 머리(34)·움직이는 블록(36)이 있으면 그 방향으로 밀림 — 칸이 비면 따라가고 아니면 순간이동
    let blk = c.block(pos.0, pos.1, pos.2);
    let mut need_tp = false;
    if blk >> 4 != 0 {
        if matches!(blk >> 4, 34 | 36) {
            let d = face_vec((blk & 7) as u8);
            let n = (pos.0 + d.0, pos.1 + d.1, pos.2 + d.2);
            if c.block(n.0, n.1, n.2) >> 4 == 0 {
                pos = n;
            } else {
                need_tp = true;
            }
        } else {
            need_tp = true;
        }
    }
    let Some(s) = sh_mut(m) else { return };
    s.attach = Some(pos);
    // 붙은 면 블록이 단단한 윗면이 아니면 다른 면 (fa.values 순서), 다 안 되면 순간이동
    let f = face_vec(s.face);
    if !side_solid(c, (pos.0 + f.0, pos.1 + f.1, pos.2 + f.2)) {
        let mut found = None;
        for k in 0..6u8 {
            let v = face_vec(k);
            if side_solid(c, (pos.0 + v.0, pos.1 + v.1, pos.2 + v.2)) {
                found = Some(k);
                break;
            }
        }
        match found {
            Some(k) => {
                s.face = k;
                m.meta_dirty = true;
            }
            None => need_tp = true,
        }
    }
    let Some(s) = sh_mut(m) else { return };
    let f = face_vec(s.face);
    if side_solid(c, (pos.0 - f.0, pos.1 - f.1, pos.2 - f.2)) {
        need_tp = true;
    }
    // 열림 보간 (bC 가 Peek×0.01 쪽으로 0.05 씩)
    let target = s.peek as f32 * 0.01;
    s.prev_amt = s.amt;
    if s.amt > target {
        s.amt = (s.amt - 0.05).clamp(target, 1.0);
    } else if s.amt < target {
        s.amt = (s.amt + 0.05).clamp(0.0, target);
    }
    let amt = s.amt;
    let prev_amt = s.prev_amt;
    let face = s.face;
    // 자리 = 칸 가운데 아래, 상자 = 1×1×1 + 열린 만큼 붙은 면 반대로
    let (x, y, z) = (pos.0 as f64 + 0.5, pos.1 as f64, pos.2 as f64 + 0.5);
    m.b.pos = DVec3::new(x, y, z);
    m.b.prev = m.b.pos;
    m.b.vel = DVec3::ZERO;
    let e = 0.5 - (crate::mob::phys::mc_sin((0.5 + amt) * std::f32::consts::PI) as f64) * 0.5;
    let prev_e = 0.5 - (crate::mob::phys::mc_sin((0.5 + prev_amt) * std::f32::consts::PI) as f64) * 0.5;
    m.b.bb = match face {
        0 => Aabb::new(x - 0.5, y, z - 0.5, x + 0.5, y + 1.0 + e, z + 0.5),
        1 => Aabb::new(x - 0.5, y - e, z - 0.5, x + 0.5, y + 1.0, z + 0.5),
        2 => Aabb::new(x - 0.5, y, z - 0.5, x + 0.5, y + 1.0, z + 0.5 + e),
        3 => Aabb::new(x - 0.5, y, z - 0.5 - e, x + 0.5, y + 1.0, z + 0.5),
        4 => Aabb::new(x - 0.5, y, z - 0.5, x + 0.5 + e, y + 1.0, z + 0.5),
        _ => Aabb::new(x - 0.5 - e, y, z - 0.5, x + 0.5, y + 1.0, z + 0.5),
    };
    if e > prev_e {
        let dir = (-f.0, -f.1, -f.2);
        fx.push(Fx::M12(M12Fx::ShulkerPush { eid: m.eid, bb: m.b.bb, dir, push: e - prev_e }));
    }
    if need_tp {
        teleport(m, c, fx);
    }
}

/// fa 번호 → 칸 차이 (0 아래 1 위 2 북(-z) 3 남(+z) 4 서(-x) 5 동(+x))
fn face_vec(f: u8) -> (i32, i32, i32) {
    match f {
        0 => (0, -1, 0),
        1 => (0, 1, 0),
        2 => (0, 0, -1),
        3 => (0, 0, 1),
        4 => (-1, 0, 0),
        _ => (1, 0, 0),
    }
}

/// amu.d(pos, false) isBlockNormalCube 근사: 불투명 꽉 찬 블록
fn side_solid(c: &Ctx, p: (i32, i32, i32)) -> bool {
    let b = c.block(p.0, p.1, p.2) >> 4;
    b != 0 && crate::block::row(b).opaque_cube
}

/// adi.p(): 살아 있으면 5번까지 ±8 칸 — 위 0 보다 높고 공기, 엔티티 없음, 꽉 찬 면이 하나라도 있으면 그 면에 붙어 순간이동
pub fn teleport(m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) -> bool {
    if m.no_ai || !m.alive() {
        return true;
    }
    let here = (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32);
    for _ in 0..5 {
        let p = (here.0 + 8 - m.rng.next_int_n(17), here.1 + 8 - m.rng.next_int_n(17), here.2 + 8 - m.rng.next_int_n(17));
        if p.1 <= 0 || c.block(p.0, p.1, p.2) >> 4 != 0 {
            continue;
        }
        let bb = Aabb::new(p.0 as f64, p.1 as f64, p.2 as f64, p.0 as f64 + 1.0, p.1 as f64 + 1.0, p.2 as f64 + 1.0);
        if c.ents.iter().any(|e| e.eid != m.eid && e.alive && e.bb.intersects(&bb)) {
            continue;
        }
        for k in 0..6u8 {
            let v = face_vec(k);
            if side_solid(c, (p.0 + v.0, p.1 + v.1, p.2 + v.2)) {
                m.pending_sounds.push(("entity.shulker.teleport", 1.0, 1.0));
                if let Some(s) = sh_mut(m) {
                    s.face = k;
                    s.attach = Some(p);
                    s.peek = 0;
                }
                m.b.set_position(p.0 as f64 + 0.5, p.1 as f64, p.2 as f64 + 0.5);
                m.b.prev = m.b.pos;
                m.set_target(None);
                m.meta_dirty = true;
                return true;
            }
        }
    }
    false
}

/// aac.b(world, this): 1/50 로 둘레 20 칸 흉내 낼 몹 하나의 소리 (bK 표), 아니면 1/200 로 a(Random)
fn parrot_imitate(m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) {
    if m.rng.next_int_n(50) == 0 {
        let bb = m.b.bb.grow(20.0, 20.0, 20.0);
        let near: Vec<Kind> = c.ents.iter().filter(|e| !e.player && e.alive && bb.intersects(&e.bb)).filter_map(|e| e.kind).filter(|k| imitate(*k).is_some()).collect();
        if !near.is_empty() {
            let k = near[m.rng.next_int_n(near.len() as i32) as usize];
            let p = (m.rng.next_float() - m.rng.next_float()) * 0.2 + 1.0;
            m.pending_sounds.push((imitate(k).unwrap(), 0.7, p));
            return;
        }
    }
    if m.rng.next_int_n(200) == 0 {
        let p = (m.rng.next_float() - m.rng.next_float()) * 0.2 + 1.0;
        m.pending_sounds.push(("entity.parrot.ambient", 1.0, p));
    }
}

/// aac.bK 흉내 표 (vi 종류 → entity.parrot.imitate.*) — 1.12 클래스가 따로인 엘더·위더 스켈레톤·좀비 주민·허스크·스트레이·드래곤은 isrv 변종이라 기본 종류로
fn imitate(k: Kind) -> Option<&'static str> {
    let v16 = crate::ver::current() == crate::ver::SrvVer::V1_16_5;
    Some(match k {
        Kind::Blaze => "entity.parrot.imitate.blaze",
        Kind::CaveSpider | Kind::Spider => "entity.parrot.imitate.spider",
        Kind::Creeper => "entity.parrot.imitate.creeper",
        Kind::Enderman if !v16 => "entity.parrot.imitate.enderman",
        Kind::Endermite => "entity.parrot.imitate.endermite",
        Kind::Evoker => "entity.parrot.imitate.evocation_illager",
        Kind::Ghast => "entity.parrot.imitate.ghast",
        Kind::Illusioner => "entity.parrot.imitate.illusion_illager",
        Kind::LavaSlime => "entity.parrot.imitate.magmacube",
        Kind::PigZombie if !v16 => "entity.parrot.imitate.zombie_pigman",
        Kind::PolarBear if !v16 => "entity.parrot.imitate.polar_bear",
        Kind::Shulker => "entity.parrot.imitate.shulker",
        Kind::Silverfish => "entity.parrot.imitate.silverfish",
        Kind::Skeleton => "entity.parrot.imitate.skeleton",
        Kind::Slime => "entity.parrot.imitate.slime",
        Kind::Vex => "entity.parrot.imitate.vex",
        Kind::Vindicator => "entity.parrot.imitate.vindication_illager",
        Kind::Witch => "entity.parrot.imitate.witch",
        Kind::Wither => "entity.parrot.imitate.wither",
        Kind::Wolf if !v16 => "entity.parrot.imitate.wolf",
        Kind::Zombie => "entity.parrot.imitate.zombie",
        _ => return None,
    })
}

/// 이동 (몸 g(strafe, forward) 대신). 다룬 종류면 true
/// - 셜커: 움직이지 않음 (adi.e(float,float)·zz 빈 메서드, adi.n 에서 속도 0)
/// - 벡스: 벽 통과(Q)·중력 없음, adp.c 이동 도우미가 속도를 직접, vp.a(float,float,float) 공기 마찰 0.91
/// - 앵무새: 날 때 wn(FlyingMoveHelper) — 목표 쪽으로 날기 속도(0.4)·위아래, 땅이면 걷기 (근사: 날기 마찰 0.91)
pub fn custom_move(m: &mut Mob, c: &Ctx) -> bool {
    match m.kind {
        Kind::Shulker => true,
        Kind::Vex => {
            if m.mv.active {
                let (dx, dy, dz) = (m.mv.x - m.b.pos.x, m.mv.y - m.b.pos.y, m.mv.z - m.b.pos.z);
                let d = ((dx * dx + dy * dy + dz * dz) as f32).sqrt() as f64;
                let size = (m.b.bb.max.x - m.b.bb.min.x + m.b.bb.max.y - m.b.bb.min.y + m.b.bb.max.z - m.b.bb.min.z) / 3.0;
                if d < size {
                    m.mv.active = false;
                    m.b.vel.x *= 0.5;
                    m.b.vel.y *= 0.5;
                    m.b.vel.z *= 0.5;
                } else {
                    let s = m.mv.speed;
                    m.b.vel.x += dx / d * 0.05 * s;
                    m.b.vel.y += dy / d * 0.05 * s;
                    m.b.vel.z += dz / d * 0.05 * s;
                    let yaw = if let Some(t) = m.attack_target.and_then(|t| c.ent(t)) {
                        -((t.pos.x - m.b.pos.x).atan2(t.pos.z - m.b.pos.z) as f32) * 180.0 / std::f32::consts::PI
                    } else {
                        -(m.b.vel.x.atan2(m.b.vel.z) as f32) * 180.0 / std::f32::consts::PI
                    };
                    m.yaw = yaw;
                    m.body_yaw = yaw;
                }
            }
            let v = m.b.vel;
            m.b.set_position(m.b.pos.x + v.x, m.b.pos.y + v.y, m.b.pos.z + v.z);
            m.b.on_ground = false;
            m.b.fall_distance = 0.0;
            m.b.vel = DVec3::new(v.x * 0.91f32 as f64, v.y * 0.91f32 as f64, v.z * 0.91f32 as f64);
            true
        }
        Kind::Parrot if !m.b.on_ground || m.mv.active && m.mv.y > m.b.pos.y + 0.5 => {
            // wn: 목표가 있으면 날기 속도로 목표 쪽 (aac.bM 날기 0.4)
            if m.mv.active {
                let (dx, dy, dz) = (m.mv.x - m.b.pos.x, m.mv.y - m.b.pos.y, m.mv.z - m.b.pos.z);
                let h = (dx * dx + dz * dz).sqrt();
                let sp = (m.mv.speed * 0.4) as f32;
                let yaw = (dz.atan2(dx) as f32) * 180.0 / std::f32::consts::PI - 90.0;
                m.yaw = super::ai::limit_angle(m.yaw, yaw, 10.0);
                m.ai_speed = sp;
                m.move_forward = sp;
                let pitch = -((dy.atan2(h) as f32) * 180.0 / std::f32::consts::PI);
                m.pitch = super::ai::limit_angle(m.pitch, pitch, 10.0);
                m.b.vel.y += if dy > 0.0 { sp as f64 * 0.1 } else { -(sp as f64) * 0.1 };
                if (dx * dx + dy * dy + dz * dz) < 0.25 {
                    m.mv.active = false;
                }
            } else {
                // aac.dx: 날지 않으면 떨어질 때 ×0.6
                if m.b.vel.y < 0.0 {
                    m.b.vel.y *= 0.6;
                }
            }
            let (yaw, f) = (m.yaw, m.move_forward);
            m.b.move_flying(yaw, 0.0, f, 0.02);
            let v = m.b.vel;
            m.b.move_entity(c.w, v.x, v.y, v.z);
            m.b.vel = DVec3::new(m.b.vel.x * 0.91f32 as f64, m.b.vel.y * 0.91f32 as f64, m.b.vel.z * 0.91f32 as f64);
            true
        }
        _ => false,
    }
}

/// 낙하 피해 없음: 셜커(zz.e 빈)·벡스(중력 없음)·앵무새(aac.e 빈)
pub fn no_fall(k: Kind) -> bool {
    matches!(k, Kind::Shulker | Kind::Vex | Kind::Parrot)
}

/// vg.X isImmuneToFire: 셜커·벡스
pub fn fire_immune(k: Kind) -> bool {
    matches!(k, Kind::Shulker | Kind::Vex)
}

/// 맞기 전 (vp.a(ur,float) 앞): 셜커 닫혀 있으면 화살(aeh) 막음. 막았으면 true
pub fn blocks_hit(m: &Mob, src: &super::living::Source) -> bool {
    m.kind == Kind::Shulker && shulker_closed(m) && matches!(src, super::living::Source::Arrow { .. })
}

/// 맞은 뒤: 셜커 체력 ½ 미만이면 1/4 로 순간이동 (adi.a(ur,float)) · 아기 북극곰이 맞으면 둘레 어른 곰을 부름 (aae.c.c → yt.f)
pub fn after_hurt(m: &mut Mob, c: &Ctx, by: Option<i32>, fx: &mut Vec<Fx>) {
    match m.kind {
        Kind::Shulker => {
            if (m.health as f64) < m.attrs.max_health * 0.5 && m.rng.next_int_n(4) == 0 {
                teleport(m, c, fx);
            }
        }
        Kind::PolarBear if m.child() => {
            if let Some(by) = by {
                let r = m.attrs.follow;
                let bb = Aabb::new(m.b.pos.x, m.b.pos.y, m.b.pos.z, m.b.pos.x + 1.0, m.b.pos.y + 1.0, m.b.pos.z + 1.0).grow(r, 10.0, r);
                for e in c.ents.iter().filter(|e| e.kind == Some(Kind::PolarBear) && !e.child && e.alive && e.target.is_none() && bb.intersects(&e.bb)) {
                    fx.push(Fx::SetTarget { eid: e.eid, target: by });
                }
            }
        }
        _ => {}
    }
}

/// aae.d.a(vp, double): 북극곰 근접 (닿으면 때리고 서기 풂, 두 배 거리 안이면 쿨다운 ≤ 10 에서 서서 경고, 아니면 쿨다운 20). 다뤘으면 true
pub fn bear_melee(m: &mut Mob, t: &Ent, cooldown: &mut i32, fx: &mut Vec<Fx>) -> bool {
    if m.kind != Kind::PolarBear {
        return false;
    }
    let d = dist_sq(m.b.pos, DVec3::new(t.pos.x, t.bb.min.y, t.pos.z));
    // aae.d.a(vp): 4 + 너비 (xo 는 이 값을 제곱하지 않고 거리² 와 비교 — 정품 그대로)
    let reach = 4.0 + t.width as f64;
    let mut stand = None;
    if d <= reach && *cooldown <= 0 {
        *cooldown = 20;
        super::ai::melee_hit(m, t, fx);
        stand = Some(false);
    } else if d <= reach * 2.0 {
        if *cooldown <= 0 {
            stand = Some(false);
            *cooldown = 20;
        }
        if *cooldown <= 10 {
            stand = Some(true);
            if let Some(a) = an_mut(m) {
                if a.warn <= 0 {
                    a.warn = 40;
                    m.pending_sounds.push(("entity.polar_bear.warning", 1.0, 1.0));
                }
            }
        }
    } else {
        *cooldown = 20;
        stand = Some(false);
    }
    if let (Some(s), Some(a)) = (stand, an_mut(m)) {
        if a.standing != s {
            a.standing = s;
            m.meta_dirty = true;
        }
    }
    true
}

/// 근접 작업이 끝날 때 (aae.d.d): 서기 풂
pub fn bear_melee_reset(m: &mut Mob) {
    if let Some(a) = an_mut(m) {
        if a.standing {
            a.standing = false;
            m.meta_dirty = true;
        }
    }
}

/// 몹 소리 고르기 (ps.z 대신). None = 종류 기본
pub fn living_sound(m: &Mob) -> Option<Option<&'static str>> {
    Some(match m.kind {
        Kind::PolarBear if m.child() => Some("entity.polar_bear.baby_ambient"),
        // adi.D: 닫혀 있으면 소리 안 냄 (D() 가 super 를 안 부름) — 열림 여부는 정품은 playLivingSound 앞
        Kind::Shulker if shulker_closed(m) => None,
        // aac.F: 1/1000 로 흉내 표 아무 소리 (isrv 는 흉내를 parrot_imitate 가 따로 — 여기선 기본)
        _ => return None,
    })
}

/// 셜커 맞는 소리 (adi.d(ur): 닫혀 있으면 hurt_closed)
pub fn hurt_sound(m: &Mob) -> Option<&'static str> {
    (m.kind == Kind::Shulker && shulker_closed(m)).then_some("entity.shulker.hurt_closed")
}

// ───────── 처음 스폰 (onInitialSpawn) ─────────

pub fn initial_spawn(m: &mut Mob, cd: f32, group: &mut Option<super::spawn::Group>) -> bool {
    match m.kind {
        Kind::Shulker => {
            // adi.a(ua, vs): 몸·머리 180
            m.yaw = 180.0;
            m.body_yaw = 180.0;
            m.head_yaw = 180.0;
        }
        Kind::PolarBear => {
            // aae.a(ua, vs): 무리 자료가 aae.b 면 a(=true) 이면 아기 (-24000), 첫 것은 무리 자료만 만듦
            let child = matches!(group, Some(super::spawn::Group::Bear))
                ;
            if child {
                m.set_age(-24000);
            } else {
                *group = Some(super::spawn::Group::Bear);
            }
        }
        Kind::Llama => {
            // aas.a(ua, vs): super(aao: 체력·점프·속도 굴림) → dY 세기 (0.04 로 5, 아니면 3 중에서 1+) → 변종 (무리 공유)
            llama_stats(m);
            let k = if m.rng.next_float() < 0.04 { 5 } else { 3 };
            let st = 1 + m.rng.next_int_n(k);
            let v = match group {
                Some(super::spawn::Group::Llama { variant }) => *variant,
                _ => {
                    let v = m.rng.next_int_n(4);
                    *group = Some(super::spawn::Group::Llama { variant: v });
                    v
                }
            };
            if let Some(a) = an_mut(m) {
                a.strength = st.clamp(1, 5);
                a.variant = v;
            }
        }
        Kind::Parrot => {
            // aac.a(ua, vs): 변종 rand(5)
            let v = m.rng.next_int_n(5);
            if let Some(a) = an_mut(m) {
                a.variant = v;
            }
        }
        Kind::Vindicator => {
            // adq.a(ua, vs): 철도끼(258) + 지역 난이도(0.25 * cd) 마법 부여 (EntityLiving.setEnchantmentBasedOnDifficulty)
            let mut axe = Item::new(258, 1, 0);
            if m.rng.next_float() < 0.25 * cd {
                let lvl = (5.0 + cd * m.rng.next_int_n(18) as f32) as i32;
                let list = crate::enchant::build_list12(&mut m.rng, &axe, lvl, false);
                for (id, l) in list {
                    crate::enchant::add(&mut axe, id, l);
                }
            }
            m.equipment[0] = Some(axe);
        }
        Kind::Illusioner => m.equipment[0] = Some(Item::new(261, 1, 0)),
        Kind::Vex => vex_equip(m),
        Kind::Evoker => {}
        _ => return false,
    }
    let g = m.rng.next_gaussian() * 0.05;
    m.attrs.follow *= 1.0 + g;
    m.meta_dirty = true;
    true
}

/// aao.a(ua,vs) 의 라마 몫 (aas.dn 덮어씀 없음 — aao.bM: 체력 15 + rand(8) + rand(9), 속도 0.175 (aas 는 속도 굴림 안 덮음 — 미확인: aao.ds/dt/du 굴림 그대로))
fn llama_stats(m: &mut Mob) {
    let hp = 15.0 + m.rng.next_int_n(8) as f64 + m.rng.next_int_n(9) as f64;
    m.attrs.max_health = hp;
    m.health = hp as f32;
}

/// 자연 스폰 조건 (vq.P). 다룬 종류면 Some
pub fn can_spawn_here(m: &mut Mob, c: &Ctx) -> Option<bool> {
    match m.kind {
        // aac.P (EntityParrot.getCanSpawnHere): 정글 잔디(2)·잎(18,161)·통나무(17,162) 위 + 발/머리 공기 + 빛 > 8
        Kind::Parrot => {
            let (x, y, z) = (m.b.pos.x.floor() as i32, m.b.bb.min.y.floor() as i32, m.b.pos.z.floor() as i32);
            let below = c.block(x, y - 1, z) >> 4;
            let feet = c.block(x, y, z) >> 4;
            let head = c.block(x, y + 1, z) >> 4;
            let light = c.light(x, y, z);
            Some(matches!(below, 2 | 17 | 18 | 161 | 162) && feet == 0 && head == 0 && light > 8)
        }
        _ => None,
    }
}

/// 경험치 (b_): 셜커 5·변명자 5(ade)·소환사 10·환술사 5·벡스 3. 동물은 None (기본 1..3)
pub fn xp(m: &Mob) -> Option<i32> {
    Some(match m.kind {
        Kind::Shulker | Kind::Vindicator | Kind::Illusioner => 5,
        Kind::Evoker => 10,
        Kind::Vex => 3,
        _ => return None,
    })
}

// ───────── 떨굼 (bfn 노획 표 entities/*.json) ─────────

/// 노획 표. 다룬 종류면 true. (정품은 LootContext 의 난수 — isrv 는 몹 난수, 굴림 순서 미확인)
pub fn drop_few(m: &mut Mob, hit: bool, looting: i32, fx: &mut Vec<Fx>) -> bool {
    let drop = |m: &Mob, fx: &mut Vec<Fx>, id: i16, n: i32, dmg: i16| {
        if n > 0 {
            fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: Item::new(id, n as i8, dmg), vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
        }
    };
    // set_count {min, max} = min + rand(max-min+1) (균등 정수), looting_enchant {0,1} = 약탈 × rand(0..1) 더하기 (count 마다 굴림 — bfy)
    let count = |m: &mut Mob, lo: i32, hi: i32| lo + m.rng.next_int_n(hi - lo + 1);
    let loot = |m: &mut Mob, n: i32| {
        if looting > 0 {
            n + (0..looting).map(|_| m.rng.next_int_n(2)).sum::<i32>()
        } else {
            n
        }
    };
    match m.kind {
        // shulker: 0.5 + 약탈 0.0625 확률로 셜커 껍데기(450)
        Kind::Shulker => {
            if m.rng.next_float() < 0.5 + looting as f32 * 0.0625 {
                drop(m, fx, 450, 1, 0);
            }
        }
        // polar_bear: 날생선 3 : 연어 1, 0..2 + 약탈
        Kind::PolarBear => {
            let salmon = m.rng.next_int_n(4) == 3;
            let n = count(m, 0, 2);
            let n = loot(m, n);
            drop(m, fx, 349, n, if salmon { 1 } else { 0 });
        }
        // llama: 가죽 0..2 + 약탈 + 장착한 상자(54)·깔개(171) 드롭
        Kind::Llama => {
            let n = count(m, 0, 2);
            let n = loot(m, n);
            drop(m, fx, 334, n, 0);
            if let Extra::Animal(a) = &m.x {
                if a.chest {
                    drop(m, fx, 54, 1, 0);
                }
                if a.m12.decor >= 0 {
                    drop(m, fx, 171, 1, a.m12.decor as i16);
                }
            }
        }
        // parrot: 깃털 1..2 + 약탈
        Kind::Parrot => {
            let n = count(m, 1, 2);
            let n = loot(m, n);
            drop(m, fx, 288, n, 0);
        }
        // vindication_illager: 플레이어가 죽였을 때 에메랄드 0..1 + 약탈
        Kind::Vindicator => {
            if hit {
                let n = count(m, 0, 1);
                let n = loot(m, n);
                drop(m, fx, 388, n, 0);
            }
        }
        // evocation_illager: 불사의 토템(449) 1 + 플레이어가 죽였을 때 에메랄드 0..1 + 약탈
        Kind::Evoker => {
            drop(m, fx, 449, 1, 0);
            if hit {
                let n = count(m, 0, 1);
                let n = loot(m, n);
                drop(m, fx, 388, n, 0);
            }
        }
        // vex: 빈 표 · illusion_illager: bfn.a (빈 표)
        Kind::Vex | Kind::Illusioner => {}
        _ => return false,
    }
    true
}

// ───────── 플레이어 손 쓰기 (몹별 a(aed, ub)) ─────────

/// 다뤘으면 true
pub fn interact(srv: &mut crate::server::Server, i: usize, target: i32) -> bool {
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == target) else { return false };
    let kind = srv.mobs.list[mi].kind;
    if !kind.only_1122() {
        return false;
    }
    let held = srv.players[i].inv.held_item().cloned();
    let creative = srv.players[i].creative();
    let peid = srv.players[i].eid;
    let puuid = srv.players[i].uuid;
    let take_one = |srv: &mut crate::server::Server| {
        if !creative {
            let p = &mut srv.players[i];
            let h = p.inv.held;
            if let Some(it) = &mut p.inv.main[h] {
                it.count -= 1;
                if it.count <= 0 {
                    p.inv.main[h] = None;
                }
            }
            srv.send_slot(i, 36 + h as i16);
        }
    };
    match kind {
        Kind::Parrot => {
            if let Some(it) = held {
                // aac.bJ 씨앗 (밀 씨 295·호박 361·수박 362·비트 435) — 길들지 않았으면 1/10 로 길듦 (상태 7), 아니면 상태 6
                if matches!(it.id, 295 | 361 | 362 | 435) {
                    let tamed = matches!(&srv.mobs.list[mi].x, Extra::Animal(a) if a.tamed);
                    if !tamed {
                        take_one(srv);
                        let m = &mut srv.mobs.list[mi];
                        let p = 1.0 + (m.rng.next_float() - m.rng.next_float()) * 0.2;
                        m.pending_sounds.push(("entity.parrot.eat", 1.0, p));
                        let ok = m.rng.next_int_n(10) == 0;
                        if ok {
                            if let Extra::Animal(a) = &mut m.x {
                                a.tamed = true;
                                a.owner = Some(puuid);
                                a.sitting = true;
                            }
                            crate::v1122::advance::queue(crate::v1122::advance::Who::Uuid(puuid), crate::v1122::advance::Ev::Tamed(crate::v1122::advance::Ent::mob(m)));
                            m.tasks.entries.iter_mut().for_each(|e| {
                                if let Task::M12(M12Task::Sit { order }) = &mut e.task {
                                    *order = true;
                                }
                            });
                            m.nav.clear();
                            m.set_target(None);
                            m.meta_dirty = true;
                        }
                        let (x, y, z) = (m.b.pos.x, m.b.pos.y, m.b.pos.z);
                        let snd = m.pending_sounds.pop();
                        let mut o = Out::id(0x1A);
                        o.i32(target).i8(if ok { 7 } else { 6 });
                        super::living::watchers_send(srv, target, &o, None);
                        if let Some((n, v, p)) = snd {
                            super::sound(srv, n, x, y, z, v, p);
                        }
                        return true;
                    }
                }
                // aac.bI 쿠키(357): 독 900, 창작이거나 무적이 아니면 Float.MAX 피해
                if it.id == 357 {
                    take_one(srv);
                    if let Some(m) = srv.mobs.list.get_mut(mi) {
                        super::effects::add(m, crate::potion::Effect { id: 19, amp: 0, dur: 900, ambient: false, particles: true });
                    }
                    super::living::hurt_mob(srv, target, f32::MAX, super::living::Source::Player { eid: peid }, None, None);
                    return true;
                }
            }
            // 주인이 길들인 앵무새에게 씨앗(미길들임)·쿠키 외 어떤 아이템/빈 손으로 상호작용하면 앉기 토글
            let m = &mut srv.mobs.list[mi];
            if let Extra::Animal(a) = &mut m.x {
                if a.tamed && a.owner == Some(puuid) {
                    a.sitting = !a.sitting;
                    let s = a.sitting;
                    m.tasks.entries.iter_mut().for_each(|e| {
                        if let Task::M12(M12Task::Sit { order }) = &mut e.task {
                            *order = s;
                        }
                    });
                    m.meta_dirty = true;
                    return true;
                }
            }
            false
        }
        Kind::Llama => {
            // 1) 밀(296) / 건초(170): 먹이 · 성장 · 길들임 · 번식(건초)
            if let Some(it) = held.as_ref().filter(|it| matches!(it.id, 296 | 170)) {
                let (grow, temper, heal) = if it.id == 296 { (10, 3, 2.0f32) } else { (90, 6, 10.0) };
                let m = &mut srv.mobs.list[mi];
                let mut ate = false;
                let mut became_tamed = false;
                let mut entered_love = false;
                if m.health < m.max_health() {
                    m.health = (m.health + heal).min(m.max_health());
                    m.meta_dirty = true;
                    ate = true;
                }
                if m.child() && grow > 0 {
                    if let Extra::Animal(a) = &mut m.x {
                        a.age = (a.age + grow * 20).min(0);
                    }
                    m.refresh_size();
                    ate = true;
                }
                let is_child = m.child();
                if let Extra::Animal(a) = &mut m.x {
                    if it.id == 170 && a.tamed && !is_child && a.age == 0 && a.in_love == 0 {
                        a.in_love = 600;
                        a.love_cause = Some(puuid);
                        entered_love = true;
                        ate = true;
                    }
                    if temper > 0 && (ate || !a.tamed) && a.temper < 30 {
                        a.temper = (a.temper + temper).min(100);
                        ate = true;
                        if !a.tamed && a.temper >= 30 {
                            a.tamed = true;
                            a.owner = Some(puuid);
                            became_tamed = true;
                            m.meta_dirty = true;
                        }
                    }
                }
                if became_tamed {
                    crate::v1122::advance::queue(crate::v1122::advance::Who::Uuid(puuid), crate::v1122::advance::Ev::Tamed(crate::v1122::advance::Ent::mob(m)));
                }
                if ate {
                    let p = 1.0 + (m.rng.next_float() - m.rng.next_float()) * 0.2;
                    let (x, y, z) = (m.b.pos.x, m.b.pos.y, m.b.pos.z);
                    take_one(srv);
                    super::sound(srv, "entity.llama.eat", x, y, z, 1.0, p);
                    if became_tamed || entered_love {
                        let mut o = Out::id(0x1A);
                        o.i32(target).i8(if became_tamed { 7 } else { 18 });
                        super::living::watchers_send(srv, target, &o, None);
                    }
                }
                return ate;
            }
            let is_child = srv.mobs.list[mi].child();
            if is_child {
                return false;
            }
            // 2) 길들인 라마에 상자(54) 장착
            if let Some(it) = held.as_ref().filter(|it| it.id == 54) {
                let _ = it;
                let can_chest = matches!(&srv.mobs.list[mi].x, Extra::Animal(a) if a.tamed && !a.chest);
                if can_chest {
                    let (x, y, z) = {
                        let m = &mut srv.mobs.list[mi];
                        if let Extra::Animal(a) = &mut m.x {
                            a.chest = true;
                        }
                        m.meta_dirty = true;
                        (m.b.pos.x, m.b.pos.y, m.b.pos.z)
                    };
                    take_one(srv);
                    super::sound(srv, "entity.donkey.chest", x, y, z, 1.0, 1.0);
                    return true;
                }
            }
            // 3) 길들인 라마에 깔개(171) 장착 (기존 깔개는 드롭)
            if let Some(it) = held.as_ref().filter(|it| it.id == 171) {
                let tamed = matches!(&srv.mobs.list[mi].x, Extra::Animal(a) if a.tamed);
                if tamed {
                    let color = (it.damage as i32).clamp(0, 15);
                    let (old_decor, x, y, z) = {
                        let m = &mut srv.mobs.list[mi];
                        let old = if let Extra::Animal(a) = &mut m.x {
                            let prev = a.m12.decor;
                            a.m12.decor = color;
                            prev
                        } else {
                            -1
                        };
                        m.meta_dirty = true;
                        (old, m.b.pos.x, m.b.pos.y, m.b.pos.z)
                    };
                    if old_decor >= 0 {
                        crate::entity::spawn_item_delay(srv, x, y + 0.5, z, Item::new(171, 1, old_decor as i16), 10);
                    }
                    take_one(srv);
                    super::sound(srv, "entity.llama.swag", x, y, z, 0.5, 1.0);
                    return true;
                }
            }
            // 4) 탑승 (길들지 않았으면 길들이기 진행 후 탑승)
            let can_ride = matches!(&srv.mobs.list[mi].x, Extra::Animal(a) if a.rider.is_none());
            if can_ride && srv.players[i].vehicle.is_none() {
                let mut became_tamed = false;
                let (x, z) = {
                    let m = &mut srv.mobs.list[mi];
                    if let Extra::Animal(a) = &mut m.x {
                        a.rider = Some(peid);
                        if !a.tamed {
                            a.temper = (a.temper + 10).min(100);
                            if a.temper >= 30 {
                                a.tamed = true;
                                a.owner = Some(puuid);
                                became_tamed = true;
                            }
                        }
                    }
                    m.meta_dirty = true;
                    (m.b.pos.x, m.b.pos.z)
                };
                if became_tamed {
                    let m = &srv.mobs.list[mi];
                    crate::v1122::advance::queue(crate::v1122::advance::Who::Uuid(puuid), crate::v1122::advance::Ev::Tamed(crate::v1122::advance::Ent::mob(m)));
                    let mut s = Out::id(0x1A);
                    s.i32(target).i8(7);
                    super::living::watchers_send(srv, target, &s, None);
                }
                srv.players[i].vehicle = Some(target);
                srv.players[i].steer = (0.0, 0.0, false);
                let mut o = Out::id(0x1B);
                o.i32(peid).i32(target).u8(0);
                super::broadcast_near(srv, x, z, &o);
                return true;
            }
            false
        }
        _ => false,
    }
}

// ───────── 저장 (NBT) ─────────

pub fn read_nbt(t: &Compound, m: &mut Mob) {
    match &mut m.x {
        Extra::M12(M12::Shulker(s)) => {
            s.face = (t.int("AttachFace") as u8).min(5);
            s.peek = t.int("Peek") as u8;
            if t.has("Color") {
                s.color = t.int("Color") as u8;
            }
            s.attach = t.has("APX").then(|| (t.int("APX") as i32, t.int("APY") as i32, t.int("APZ") as i32));
        }
        Extra::M12(M12::Illager(i)) => {
            i.spell_ticks = t.int("SpellTicks") as i32;
            i.johnny = t.boolean("Johnny");
        }
        Extra::M12(M12::Vex(v)) => {
            if t.has("BoundX") {
                v.bound = Some((t.int("BoundX") as i32, t.int("BoundY") as i32, t.int("BoundZ") as i32));
            }
            if t.has("LifeTicks") {
                v.life = Some(t.int("LifeTicks") as i32);
            }
        }
        Extra::Animal(a) if m.kind == Kind::Llama => {
            a.m12.strength = (t.int("Strength") as i32).clamp(1, 5);
            a.m12.variant = t.int("Variant") as i32;
            a.tamed = t.boolean("Tame");
            a.temper = t.int("Temper") as i32;
            a.chest = t.boolean("ChestedHorse");
            if let Some(Tag::Compound(d)) = t.get("DecorItem") {
                let dmg = d.int("Damage") as i32;
                a.m12.decor = dmg;
            }
        }
        Extra::Animal(a) if m.kind == Kind::Parrot => {
            a.m12.variant = t.int("Variant") as i32;
            a.sitting = t.boolean("Sitting");
            let owner = t.str("OwnerUUID");
            a.owner = super::more::parse_uuid(owner);
            a.tamed = a.owner.is_some();
        }
        _ => {}
    }
    if m.kind == Kind::Parrot {
        let s = matches!(&m.x, Extra::Animal(a) if a.sitting);
        m.tasks.entries.iter_mut().for_each(|e| {
            if let Task::M12(M12Task::Sit { order }) = &mut e.task {
                *order = s;
            }
        });
    }
}

pub fn write_nbt(m: &Mob, t: &mut Compound) {
    match &m.x {
        Extra::M12(M12::Shulker(s)) => {
            t.set("AttachFace", Tag::Byte(s.face as i8));
            t.set("Peek", Tag::Byte(s.peek as i8));
            t.set("Color", Tag::Byte(s.color as i8));
            if let Some((x, y, z)) = s.attach {
                t.set("APX", Tag::Int(x));
                t.set("APY", Tag::Int(y));
                t.set("APZ", Tag::Int(z));
            }
        }
        Extra::M12(M12::Illager(i)) => {
            if m.kind != Kind::Vindicator {
                t.set("SpellTicks", Tag::Int(i.spell_ticks));
            }
            if i.johnny {
                t.set("Johnny", Tag::Byte(1));
            }
        }
        Extra::M12(M12::Vex(v)) => {
            if let Some((x, y, z)) = v.bound {
                t.set("BoundX", Tag::Int(x));
                t.set("BoundY", Tag::Int(y));
                t.set("BoundZ", Tag::Int(z));
            }
            if let Some(l) = v.life {
                t.set("LifeTicks", Tag::Int(l));
            }
        }
        Extra::Animal(a) if m.kind == Kind::Llama => {
            t.set("Variant", Tag::Int(a.m12.variant));
            t.set("Strength", Tag::Int(a.m12.strength));
            t.set("Tame", Tag::Byte(a.tamed as i8));
            t.set("Temper", Tag::Int(a.temper));
            t.set("ChestedHorse", Tag::Byte(a.chest as i8));
            if a.m12.decor >= 0 {
                let mut d = Compound::new();
                d.set("id", Tag::Str("minecraft:carpet".into()));
                d.set("Count", Tag::Byte(1));
                d.set("Damage", Tag::Short(a.m12.decor as i16));
                t.set("DecorItem", Tag::Compound(d));
            }
        }
        Extra::Animal(a) if m.kind == Kind::Parrot => {
            t.set("Variant", Tag::Int(a.m12.variant));
            t.set("Sitting", Tag::Byte(a.sitting as i8));
            t.set("OwnerUUID", Tag::Str(a.owner.map(super::more::uuid_str).unwrap_or_default()));
        }
        _ => {}
    }
}

// ───────── 메타데이터 (isrv 안 1.8.9 꼴 번호 → v1122::meta 가 1.12 번호로) ─────────

/// 16 이상은 isrv 가 정한 번호 (v1122::meta::convert 의 69·102·103·34..37·105 갈래와 짝)
pub fn write_meta(o: &mut Out, m: &Mob) {
    let b = |o: &mut Out, i: u8, v: i8| {
        o.u8(i).i8(v);
    };
    let int = |o: &mut Out, i: u8, v: i32| {
        o.u8((2 << 5) | i).i32(v);
    };
    match &m.x {
        Extra::M12(M12::Shulker(s)) => {
            b(o, 16, s.face as i8);
            let (x, y, z) = s.attach.unwrap_or((m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32));
            o.u8((6 << 5) | 17).i32(x).i32(y).i32(z);
            b(o, 18, s.peek as i8);
            b(o, 19, s.color as i8);
        }
        Extra::M12(M12::Illager(i)) => {
            b(o, 16, i.flags as i8);
            b(o, 17, i.spell as i8);
        }
        Extra::M12(M12::Vex(v)) => b(o, 16, v.charging as i8),
        Extra::Animal(a) => match m.kind {
            Kind::PolarBear => {
                b(o, 12, a.age.clamp(-1, 1) as i8);
                b(o, 16, a.m12.standing as i8);
            }
            Kind::Llama => {
                b(o, 12, a.age.clamp(-1, 1) as i8);
                // aao.bI 깃발 2 길듦 · 8 번식 · 32 먹기 · 64 일어서기 · 128 입 (isrv 는 길듦만)
                b(o, 16, if a.tamed { 2 } else { 0 });
                o.u8((4 << 5) | 17).string(&a.owner.map(super::more::uuid_str).unwrap_or_default());
                b(o, 18, a.chest as i8);
                int(o, 19, a.m12.strength);
                int(o, 20, a.m12.decor);
                int(o, 21, a.m12.variant);
            }
            Kind::Parrot => {
                b(o, 12, a.age.clamp(-1, 1) as i8);
                b(o, 16, (a.sitting as i8) | if a.tamed { 4 } else { 0 });
                o.u8((4 << 5) | 17).string(&a.owner.map(super::more::uuid_str).unwrap_or_default());
                int(o, 18, a.m12.variant);
            }
            _ => {}
        },
        _ => {}
    }
}

// ───────── 1.12 동물 스폰 목록 ─────────

/// 1.12.2 바이옴 생물 목록 (anh 생성자: 양 12·돼지 10·닭 10·소 8 — 토끼 없음) + 바이옴별 (원래 바이옴 번호, 돌연변이 포함).
/// anu 눈(12·13·140): 지우고 토끼 10/2/3·북극곰 1/1/2 · ano 사막(2·17·130): 지우고 토끼 4/2/3 · aog 타이가(5·19·30·31·32·33·133·158·160·161): 늑대 8·토끼 4/2/3
/// · anr 꽃 숲(132): 토끼 4/2/3 · anp 산(3·20·34·131·162): 라마 5/4/6 · aod 사바나 고원(36 — 기본 높이 > 1.1): 라마 8/4/4 · anv 정글(21·22·23·149·151): 앵무새 40/1/2
pub fn creatures_1122(biome: u8, v: &mut Vec<super::spawn::Entry>) {
    use super::spawn::e;
    let b = if biome >= 128 { biome - 128 } else { biome };
    v.retain(|x| x.kind != Some(Kind::Rabbit));
    match b {
        12 | 13 => {
            v.clear();
            v.push(e(Some(Kind::Rabbit), 10, 2, 3));
            v.push(e(Some(Kind::PolarBear), 1, 1, 2));
        }
        2 | 17 => {
            v.clear();
            v.push(e(Some(Kind::Rabbit), 4, 2, 3));
        }
        5 | 19 | 30..=33 => v.push(e(Some(Kind::Rabbit), 4, 2, 3)),
        4 if biome == 132 => v.push(e(Some(Kind::Rabbit), 4, 2, 3)),
        3 | 20 | 34 => v.push(e(Some(Kind::Llama), 5, 4, 6)),
        36 if biome == 36 => v.push(e(Some(Kind::Llama), 8, 4, 4)),
        // anv: 기본 목록 뒤에 앵무새, 그다음 닭 10 (isrv 정글 닭은 이미 끝에 있음)
        21..=23 => {
            let n = v.len().saturating_sub(1);
            v.insert(n, e(Some(Kind::Parrot), 40, 1, 2));
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "m12_tests.rs"]
mod tests;
