//! ---- sp1165 ---- 1.16.5 판다 (정품 bal Panda · bal$a Gene · bal.f 눕기 · bal.l 재채기 · bal.j 구르기). 1.16.5 서버에서만.
//!
//! 대조한 정품: re3/bal.java (bal.e 유전자 칸, bal.j() 서버 틱, bal.fq 구르기, bal.fr 재채기, bal.fg 성격 속성, bal$a 유전자 표).
//! 데이터 칸: 16 bp 불만 틱 · 17 bq 재채기 틱 · 18 br 먹기 틱 · 19 bs 주 유전자 · 20 bt 숨은 유전자 · 21 bu 깃발
//!   (2 재채기 · 4 구르기 · 8 앉기 · 16 눕기). m16 State: variant = 주, variant2 = 숨은, flags = 21 칸.
//! 옮긴 것:
//! - 유전자 번호(normal 0 lazy 1 worried 2 playful 3 brown 4 weak 5 aggressive 6), 열성(brown·weak),
//!   성격 = 주 유전자가 열성이면 숨은 유전자와 같을 때만 그대로, 아니면 normal (bal$a.b). 무작위 유전자 무게(bal$a.a(Random), nextInt(16)).
//! - fh (아무것도 안 하는 중) · fg (게으름 속도 0.07 · 약함 최대 체력 10 — 정품은 스폰·번식 때, 여기선 매 틱 같은 값으로 맞춤).
//! - 눕기 bal.f(8): 게으름 · 한가 · 1/400 · 쉼 tickCount+200 · 계속 = 물 밖 · (게으름 아니면 1/600 끝) · 1/2000 끝.
//! - 재채기 bal.l(8): 아기 · 한가 · 약함 1/500 또는 1/6000 → 깃발 2 · 서버 틱: 1 에서 pre_sneeze, 20 넘으면 끄고 sneeze.
//! - 구르기 bal.j(12, 움직임·보기·점프 묶음): 아기거나 장난 · 땅 · 한가 · 앞 아래 칸이 공기거나 장난 1/60 거나 1/500 → 깃발 4 ·
//!   서버 틱 32 넘으면 끔 · 1 틱 바라보는 쪽으로 (아기 0.1 · 0.2) + 위 0.27 · 7·15·23 틱 제자리 (땅이면 0.27) · 나머지 그 방향 유지.
//! - 맞으면(B/a(apk,f)) 앉기 끔 → 여기선 hurt_time 이 막 켜진 틱에 앉기 끔.
//! - 공격(aggressive)의 반격은 m16 의 HurtBy 대상 고르기 그대로(정품 bal.e 는 bw/bx 깃발 조건 — 미확인 차이).
//! 빠진 것(미확인·다음):
//! - ---- sp1165b ---- 앉아 먹기 bal.k(7) · bal.b(bcv) 줍기 · bal.fl/fm 먹기 틱 br(메타 18)·소리 — 옮김 (아래 eat_step·pick_up).
//! - 걱정(worried): 천둥 때 앉기 — sp1165b 에서 옮김. 겁쟁이 피하기 bal.c(6 avd) · 걱정 baly bal.i 겁먹기(특수).
//! - 재채기 때 주변 판다 점프(dK) · 슬라임볼 1/700 · 재채기 입자 hh.T. 데이터 칸 16·17·18 은 m16 이 0 으로 보내므로 클라 재채기 틱 동기 없음.
//! - 구르기 첫 틱의 「현재 속도 +」 (정품 by = 현재 속도 + 방향) — 여기선 방향만 (상태 칸 없음).
//! - 유전자 물려주기 bal.a(bal,bal) · 1/32 돌연변이: m16/ai 번식 경로 밖이라 함수만(inherit_gene).
//! - ---- sp1165b ---- 재채기 셈은 State.panda_sneeze(메타 17 bq), 구르기 틱은 panda_roll(bal.bo, 저장 안 함 — 정품도 안 함). 빌린 칸 걷어냄.
use super::ai::Task;
use super::m16::{st, st_mut, T16};
use super::phys::DVec3;
use super::{Ctx, Fx, Mob};

pub const NORMAL: i32 = 0;
pub const LAZY: i32 = 1;
pub const WORRIED: i32 = 2;
pub const PLAYFUL: i32 = 3;
pub const BROWN: i32 = 4;
pub const WEAK: i32 = 5;
pub const AGGRESSIVE: i32 = 6;

const F_SNEEZE: i32 = 2;
const F_ROLL: i32 = 4;
const F_SIT: i32 = 8;
const F_LIE: i32 = 16;

/// bal$a.c isRecessive
pub fn recessive(g: i32) -> bool {
    g == BROWN || g == WEAK
}

/// bal$a.a(int) byId: 범위 밖 = normal
fn by_id(g: i32) -> i32 {
    if (0..=6).contains(&g) { g } else { NORMAL }
}

/// bal$a.b getVariantFromGenes (주, 숨은) → 성격
pub fn personality(main: i32, hidden: i32) -> i32 {
    let (a, b) = (by_id(main), by_id(hidden));
    if recessive(a) {
        if a == b { a } else { NORMAL }
    } else {
        a
    }
}

/// bal$a.a(Random) 의 nextInt(16) 값 → 유전자
pub fn gene_of_roll(n: i32) -> i32 {
    match n {
        0 => LAZY,
        1 => WORRIED,
        2 => PLAYFUL,
        4 => AGGRESSIVE,
        _ if n < 9 => WEAK,
        _ if n < 11 => BROWN,
        _ => NORMAL,
    }
}

pub fn random_gene(m: &mut Mob) -> i32 {
    let n = m.rng.next_int_n(16);
    gene_of_roll(n)
}

/// bal.a(bal, bal) 아기 유전자 (부모 a·b 의 (주, 숨은)): fs = 둘 중 하나 무작위 · 각 1/32 돌연변이
pub fn inherit_gene(m: &mut Mob, a: (i32, i32), b: (i32, i32)) -> (i32, i32) {
    let pick = |m: &mut Mob, p: (i32, i32)| if m.rng.next_bool() { p.0 } else { p.1 };
    let (mut main, mut hidden) = if m.rng.next_bool() {
        let x = pick(m, a);
        (x, pick(m, b))
    } else {
        let x = pick(m, b);
        (x, pick(m, a))
    };
    if m.rng.next_int_n(32) == 0 {
        main = random_gene(m);
    }
    if m.rng.next_int_n(32) == 0 {
        hidden = random_gene(m);
    }
    (main, hidden)
}

fn genes(m: &Mob) -> (i32, i32) {
    st(m).map(|s| (s.variant, s.variant2)).unwrap_or((0, 0))
}

pub fn kind_of(m: &Mob) -> i32 {
    let (a, b) = genes(m);
    personality(a, b)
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

/// bal.fh 한가 (눕기·걱정 앉기·먹기·구르기·앉기 아님). 걱정 천둥·먹기 틱은 여기 없어 깃발만 봄
pub fn idle_flags(fl: i32) -> bool {
    fl & (F_LIE | F_ROLL | F_SIT) == 0
}

#[derive(Clone, Debug)]
pub enum PandaTask {
    None,
    /// bal.f: b = 다시 할 수 있는 tickCount
    Lie { next: i32 },
    /// bal.l
    Sneeze,
    /// bal.j
    Roll,
    /// ---- sp1165b ---- bal.k 대나무·케이크 먹기 (b = 다시 할 수 있는 tickCount)
    Eat { next: i32 },
}

/// m16::setup_tasks 끝에서 부름 (정품 goal 더하기)
pub fn setup(m: &mut Mob) {
    let t = &mut m.tasks;
    t.add(7, Task::M16(T16::Panda(PandaTask::Eat { next: 0 })));
    t.add(8, Task::M16(T16::Panda(PandaTask::Lie { next: 0 })));
    t.add(8, Task::M16(T16::Panda(PandaTask::Sneeze)));
    t.add(12, Task::M16(T16::Panda(PandaTask::Roll)));
}

/// avv.a 묶음: 1 움직임 · 2 보기 · 4 점프 (bal.j 만 셋 다, f·l 은 없음)
pub fn mutex(t: &PandaTask) -> u32 {
    match t {
        PandaTask::Roll => 7,
        // bal.k: EnumSet.of(MOVE)
        PandaTask::Eat { .. } => 1,
        _ => 0,
    }
}

pub fn should(t: &mut PandaTask, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) -> bool {
    let fl = flags(m);
    // ---- sp1165b ---- bal.fh: 깃발 셋 + 먹는 중 아님(eO) + 천둥 걱정 아님(ff)
    let idle = idle_flags(fl) && !eating(m) && !worried_now(m);
    let fl = if idle { fl } else { fl | F_SIT };
    match t {
        PandaTask::None => false,
        // bal.k.a: b > K · 아기 · 물 · 한가 아님 · 불만(eK > 0) 이면 거짓 → 몸 상자 6 안에 먹을 아이템이 있거나 손에 든 게 있으면
        PandaTask::Eat { next } => {
            if *next > m.entity_age || m.child() || m.b.in_water || !idle || st(m).is_some_and(|s| s.panda_unhappy > 0) {
                return false;
            }
            nearest_food(m, 6.0).is_some() || m.equipment[0].is_some()
        }
        PandaTask::Lie { next } => {
            *next < m.entity_age && kind_of(m) == LAZY && idle_flags(fl) && m.rng.next_int_n(400) == 1
        }
        PandaTask::Sneeze => {
            if !m.child() || !idle_flags(fl) {
                return false;
            }
            if kind_of(m) == WEAK && m.rng.next_int_n(500) == 1 {
                return true;
            }
            m.rng.next_int_n(6000) == 1
        }
        PandaTask::Roll => {
            let playful = kind_of(m) == PLAYFUL;
            if (!m.child() && !playful) || !m.b.on_ground || !idle_flags(fl) {
                return false;
            }
            let f = m.yaw.to_radians();
            let (fx_, fz_) = (-f.sin(), f.cos());
            let dx = if fx_.abs() > 0.5 { fx_.signum() as i32 } else { 0 };
            let dz = if fz_.abs() > 0.5 { fz_.signum() as i32 } else { 0 };
            let (bx, by, bz) = (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32);
            if c.w.get(bx + dx, by - 1, bz + dz) >> 4 == 0 {
                return true;
            }
            if playful && m.rng.next_int_n(60) == 1 {
                return true;
            }
            m.rng.next_int_n(500) == 1
        }
    }
}

pub fn cont(t: &mut PandaTask, m: &mut Mob, _c: &Ctx) -> bool {
    match t {
        PandaTask::Lie { .. } => {
            if m.b.in_water || (kind_of(m) != LAZY && m.rng.next_int_n(600) == 1) {
                return false;
            }
            m.rng.next_int_n(2000) != 1
        }
        // bal.k.b: 물이면 끝 · 게으름 아니면 1/600 끝 · 1/2000 끝
        PandaTask::Eat { .. } => {
            if m.b.in_water || (kind_of(m) != LAZY && m.rng.next_int_n(600) == 1) {
                return false;
            }
            m.rng.next_int_n(2000) != 1
        }
        _ => false,
    }
}

pub fn start(t: &mut PandaTask, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) {
    match t {
        PandaTask::Lie { .. } => set_flag(m, F_LIE, true),
        PandaTask::Sneeze => {
            set_flag(m, F_SNEEZE, true);
            if let Some(s) = st_mut(m) {
                s.panda_sneeze = 0;
            }
        }
        PandaTask::Roll => {
            set_flag(m, F_ROLL, true);
        }
        // bal.k.c: 몸 상자 8 안 아이템이 있고 손이 비면 그리로 1.2, 아니고 손에 들었으면 ft 앉기 · b = 0
        PandaTask::Eat { next } => {
            match nearest_food(m, 8.0) {
                Some((x, y, z)) if m.equipment[0].is_none() => {
                    m.move_to(c, x, y, z, 1.2f32 as f64);
                }
                _ if m.equipment[0].is_some() => sit_down(m),
                _ => {}
            }
            *next = 0;
        }
        PandaTask::None => {}
    }
}

/// bal.ft: 물 밖이면 앞으로 0(zza) · 길 멈춤 · 앉기
fn sit_down(m: &mut Mob) {
    if !m.b.in_water {
        m.move_forward = 0.0;
        m.nav.path = None;
        set_flag(m, F_SIT, true);
    }
}

fn eating(m: &Mob) -> bool {
    st(m).is_some_and(|s| s.panda_eat > 0)
}

/// ---- sp1165b ---- bal.fh: 눕기(eN)·걱정 천둥(ff)·먹기 틱(eO)·구르기(eX)·앉기(eM) 아님
pub fn can_act(m: &Mob) -> bool {
    idle_flags(flags(m)) && !worried_now(m) && !eating(m)
}

/// ---- sp1165b ---- aqm.dK jumpFromGround: y 속도 = 0.42 (블록 뛰기 배율 1) + 뛰기 강화 0.1×(세기+1), hasImpulse
pub fn jump_from_ground(m: &mut Mob) {
    let mut f = 0.42f32;
    if let Some(a) = super::effects::amp(m, 8) {
        f += 0.1 * (a + 1) as f32;
    }
    m.b.vel.y = f as f64;
    m.b.air_borne = true;
    m.track.air_borne = true;
}

/// bal.ff: 걱정 많음 && 천둥
fn worried_now(m: &Mob) -> bool {
    kind_of(m) == WORRIED && THUNDER.with(|t| t.get())
}

/// bal.l(bmb): 번식 먹이(대나무) 또는 케이크
pub fn eats(id: i16) -> bool {
    id == 354 || crate::flat::item_named("bamboo").is_some_and(|x| x.id as i16 == id)
}

/// bal.bG + l.a(bcv, cc().c(r,r,r), bG): 몸 상자를 r 만큼 넓힌 안의 대나무·케이크 아이템 (bcv.aX isAlive · !bcv.p hasPickUpDelay) — 첫 것
fn nearest_food(m: &Mob, r: f64) -> Option<(f64, f64, f64)> {
    items_near(m, r, eats)
}

/// 몸 상자를 r 만큼 넓힌 안, 살아 있고 줍기 지연 없는 아이템 중 ok(아이템 번호) 인 첫 것 (정품 l.a(bcv, 상자, 술어) 의 첫 것 — 차례는 엔티티 차례)
pub fn items_near(m: &Mob, r: f64, ok: impl Fn(i16) -> bool) -> Option<(f64, f64, f64)> {
    let bb = m.b.bb;
    ITEMS.with(|f| {
        f.borrow().iter().find(|&&(x, y, z, id)| {
            ok(id) && x + 0.125 > bb.min.x - r && x - 0.125 < bb.max.x + r && y + 0.25 > bb.min.y - r && y < bb.max.y + r && z + 0.125 > bb.min.z - r && z - 0.125 < bb.max.z + r
        }).map(|&(x, y, z, _)| (x, y, z))
    })
}

/// living::ctx 에서 몹 틱 앞에 한 번: 살아 있고(aX) 줍기 지연 없는(!p) 아이템 자리·번호 (판다 bG · 여우 bs)
pub fn set_items(srv: &crate::server::Server) {
    let v: Vec<(f64, f64, f64, i16)> = srv
        .entities
        .iter()
        .filter(|e| !e.removed)
        .filter_map(|e| match &e.kind {
            crate::entity::Kind::Item { item, pickup_delay, .. } if *pickup_delay <= 0 => Some((e.x, e.y, e.z, item.id)),
            _ => None,
        })
        .collect();
    ITEMS.with(|f| *f.borrow_mut() = v);
}

/// bal.b(bcv) pickUpItem: 손이 비었고 bG (대나무·케이크 · 살아 있음 · 줍기 지연 없음) 면 통째로 손에, 떨굼 확률 2 (bm[손] = 2), take(S0D), 없앰.
/// 줍는 범위는 aqn.k aiStep: 몸 상자 ±1 (y 0) · mobGriefing (loot::pick_up 이 이미 봄) · 살아 있음
pub fn pick_up(srv: &mut crate::server::Server, k: usize) {
    let m = &srv.mobs.list[k];
    if !m.alive() || m.removed || m.equipment[0].is_some() {
        return;
    }
    let bb = m.b.bb;
    let (x0, y0, z0, x1, y1, z1) = (bb.min.x - 1.0, bb.min.y, bb.min.z - 1.0, bb.max.x + 1.0, bb.max.y, bb.max.z + 1.0);
    let me = m.eid;
    let (mx, mz) = (m.b.pos.x, m.b.pos.z);
    let mut got = None;
    for e in srv.entities.iter_mut() {
        if e.removed {
            continue;
        }
        let crate::entity::Kind::Item { item, pickup_delay, .. } = &e.kind else { continue };
        if *pickup_delay > 0 || !eats(item.id) {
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
    let m = &mut srv.mobs.list[k];
    m.equipment[0] = Some(item);
    m.drop_chances[0] = 2.0;
    let mut c = crate::proto::Out::id(0x0D);
    c.varint(eid).varint(me);
    super::broadcast_near(srv, mx, mz, &c);
}

/// bal.fl (j() 끝 · fm 소리): 앉았고 손에 든 게 있으면 1/80 로 먹기 시작(br = 1), 손이 비거나 안 앉았으면 끔.
/// 먹는 중이면 5 틱마다 entity.panda.eat (0.5 + 0.5·rand2, (f−f)·0.2 + 1 — 입자 hh.I 는 서버 세계에선 안 보냄),
/// br > 80 이고 1/20 이면: br > 100 이고 먹을 것이면 손 비우고 앉기 끔 → 먹기 끔. 아니면 br + 1
pub fn eat_step(m: &mut Mob, fx: &mut Vec<Fx>) {
    let sitting = flags(m) & F_SIT != 0;
    let held = m.equipment[0].as_ref().map(|i| i.id);
    if !eating(m) && sitting && !worried_now(m) && held.is_some() && m.rng.next_int_n(80) == 1 {
        set_eat(m, 1);
    } else if held.is_none() || !sitting {
        set_eat(m, 0);
    }
    if !eating(m) {
        return;
    }
    let br = st(m).map(|s| s.panda_eat).unwrap_or(0);
    if br % 5 == 0 {
        let vol = 0.5 + 0.5 * m.rng.next_int_n(2) as f32;
        let pitch = (m.rng.next_float() - m.rng.next_float()) * 0.2 + 1.0;
        // 입자 6 개 몫 nextFloat (dcn 방향 3 · 자리 2 + Math.random) — 정품 서버도 J 를 굴린다
        for _ in 0..6 {
            for _ in 0..5 {
                m.rng.next_float();
            }
        }
        fx.push(Fx::Sound { name: "entity.panda.eat", x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol, pitch });
    }
    if br > 80 && m.rng.next_int_n(20) == 1 {
        if br > 100 && held.is_some_and(eats) {
            m.equipment[0] = None;
            set_flag(m, F_SIT, false);
        }
        set_eat(m, 0);
        return;
    }
    set_eat(m, br + 1);
}

pub fn reset(t: &mut PandaTask, m: &mut Mob, _c: &Ctx) {
    if let PandaTask::Lie { next } = t {
        set_flag(m, F_LIE, false);
        *next = m.entity_age + 200;
    }
    // bal.k.d: 손에 든 것을 떨구고(spawnAtLocation) 비움 · b = K + (게으름 10+rand50 · 아니면 10+rand150)×20 · 앉기 끔
    if let PandaTask::Eat { next } = t {
        if let Some(it) = m.equipment[0].take() {
            DROPS.with(|d| d.borrow_mut().push((m.b.pos.x, m.b.pos.y, m.b.pos.z, it)));
            let n = if kind_of(m) == LAZY { m.rng.next_int_n(50) + 10 } else { m.rng.next_int_n(150) + 10 };
            *next = m.entity_age + n * 20;
        }
        set_flag(m, F_SIT, false);
    }
}

/// bal.k.e: 안 앉았고 손에 든 게 있으면 ft 앉기
pub fn update(t: &mut PandaTask, m: &mut Mob, _c: &Ctx, _fx: &mut Vec<Fx>) {
    if let PandaTask::Eat { .. } = t {
        if flags(m) & F_SIT == 0 && m.equipment[0].is_some() {
            sit_down(m);
        }
    }
}

fn sound(m: &Mob, name: &'static str) -> Fx {
    Fx::Sound { name, x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: 1.0, pitch: 1.0 }
}

/// m16::pre_living 몹별 서버 단계 (매 틱) — bal.j() 의 서버 쪽
pub fn server_step(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    // bal.fg: 성격 속성 (정품은 스폰·번식 때 한 번 — 결과 값은 같음)
    match kind_of(m) {
        WEAK if m.attrs.max_health != 10.0 => {
            m.attrs.max_health = 10.0;
            if m.health > 10.0 {
                m.health = 10.0;
            }
        }
        LAZY => m.attrs.speed = 0.07f32 as f64,
        _ => {}
    }
    // bal.a(apk, f): 맞으면 앉기 끔 (hurt_time 이 켜진 첫 틱 = 10)
    if m.hurt_time == 10 {
        set_flag(m, F_SIT, false);
    }
    // ---- sp1165b ---- bal.j: 걱정 많은(fb) 판다는 천둥(l.W)이고 물 밖(!aE)이면 앉기(t true)·먹기 끔(v false), 아니면 먹는 중 아닐 때 앉기 끔
    if kind_of(m) == WORRIED {
        if THUNDER.with(|t| t.get()) && !m.b.in_water {
            set_flag(m, F_SIT, true);
            set_eat(m, 0);
        } else if st(m).is_some_and(|s| s.panda_eat == 0) {
            set_flag(m, F_SIT, false);
        }
    }
    // ---- sp1165b ---- bal.j: eK() > 0 이면 하나 줄임 (29·14 에 entity.panda.cant_breed) — 메타 16
    let unhappy = st(m).map(|s| s.panda_unhappy).unwrap_or(0);
    if unhappy > 0 {
        if unhappy == 29 || unhappy == 14 {
            fx.push(sound(m, "entity.panda.cant_breed"));
        }
        if let Some(s) = st_mut(m) {
            s.panda_unhappy = unhappy - 1;
        }
        m.meta_dirty = true;
    }
    let fl = flags(m);
    // 재채기 (eL · eU)
    if fl & F_SNEEZE != 0 {
        let n = st_mut(m).map(|s| {
            s.panda_sneeze += 1;
            s.panda_sneeze
        });
        // 메타 17 (bq) 이 틱마다 바뀜 → 정품처럼 틱마다 내보냄
        m.meta_dirty = true;
        match n {
            Some(n) if n > 20 => {
                set_flag(m, F_SNEEZE, false);
                if let Some(s) = st_mut(m) {
                    s.panda_sneeze = 0;
                }
                // ---- sp1165b ---- bal.fr: 부스러기(hh.T 는 서버 addParticle = 보냄 없음) · 소리 · 곁 판다 뛰기 · 1/700 슬라임볼(doMobLoot)
                fx.push(sound(m, "entity.panda.sneeze"));
                fx.push(Fx::PandaSneeze { eid: m.eid });
                if m.rng.next_int_n(700) == 0 && c.mob_loot {
                    fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: crate::proto::Item::new(341, 1, 0), vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
                }
            }
            Some(1) => fx.push(sound(m, "entity.panda.pre_sneeze")),
            _ => {}
        }
    }
    // 구르기 (eX · bo · fq)
    if fl & F_ROLL != 0 {
        let bo = st_mut(m).map(|s| {
            s.panda_roll += 1;
            s.panda_roll
        });
        let Some(bo) = bo else { return };
        if bo > 32 {
            set_flag(m, F_ROLL, false);
            return;
        }
        let f = m.yaw.to_radians();
        let k = if m.child() { 0.1f32 } else { 0.2f32 };
        let (dx, dz) = ((-f.sin() * k) as f64, (f.cos() * k) as f64);
        let v = m.b.vel;
        if bo == 1 {
            m.b.vel = DVec3::new(dx, 0.27, dz);
        } else if bo == 7 || bo == 15 || bo == 23 {
            m.b.vel = DVec3::new(0.0, if m.b.on_ground { 0.27 } else { v.y }, 0.0);
        } else {
            m.b.vel = DVec3::new(dx, v.y, dz);
        }
    } else if let Some(s) = st_mut(m) {
        s.panda_roll = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panda_personality_table() {
        // 우성은 주 유전자 그대로
        for g in [NORMAL, LAZY, WORRIED, PLAYFUL, AGGRESSIVE] {
            for h in 0..7 {
                assert_eq!(personality(g, h), g);
            }
        }
        // 열성은 둘이 같을 때만
        assert_eq!(personality(BROWN, BROWN), BROWN);
        assert_eq!(personality(WEAK, WEAK), WEAK);
        assert_eq!(personality(BROWN, WEAK), NORMAL);
        assert_eq!(personality(WEAK, LAZY), NORMAL);
        assert_eq!(personality(BROWN, NORMAL), NORMAL);
        // 범위 밖 = normal
        assert_eq!(personality(9, 9), NORMAL);
    }

    #[test]
    fn panda_random_gene_weights() {
        let mut cnt = [0; 7];
        for n in 0..16 {
            cnt[gene_of_roll(n) as usize] += 1;
        }
        // normal 5 (11..15) · lazy 1 · worried 1 · playful 1 · brown 2 (9,10) · weak 5 (3,5..8) · aggressive 1
        assert_eq!(cnt, [5, 1, 1, 1, 2, 5, 1]);
    }

    #[test]
    fn panda_idle_flags() {
        assert!(idle_flags(0));
        assert!(idle_flags(F_SNEEZE));
        assert!(!idle_flags(F_LIE));
        assert!(!idle_flags(F_ROLL));
        assert!(!idle_flags(F_SIT));
    }
}

thread_local! {
    /// ---- sp1165b ---- 이번 틱 겉세계 천둥 (brx.W isThundering) — living.rs 가 몹 틱 앞에서 넣음
    static THUNDER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// ---- sp1165b ---- 살아 있고 줍기 지연 없는 아이템 (set_items) — 판다·여우
    static ITEMS: std::cell::RefCell<Vec<(f64, f64, f64, i16)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// ---- sp1165b ---- bal.k.d 가 떨군 손 아이템 (take_drops 로 세계에)
    static DROPS: std::cell::RefCell<Vec<(f64, f64, f64, crate::proto::Item)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// loot::pick_up 앞: 먹기를 그만둔 판다가 떨군 것
pub fn take_drops() -> Vec<(f64, f64, f64, crate::proto::Item)> {
    DROPS.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

pub fn set_thundering(v: bool) {
    THUNDER.with(|t| t.set(v));
}

fn set_eat(m: &mut Mob, v: i32) {
    if let Some(s) = st_mut(m) {
        if s.panda_eat != v {
            s.panda_eat = v;
            m.meta_dirty = true;
        }
    }
}
