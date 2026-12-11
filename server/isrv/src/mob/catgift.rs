//! ---- sp1165 ---- 1.16.5 고양이 「주인 옆에 눕기·아침 선물」. 1.16.5 서버에서만 (N16::Cat 은 1.16.5 에서만 생김).
//!
//! 대조한 정품 클래스: bab (Cat) · bab.b (CatRelaxOnOwnerGoal, 디컴파일 struct1165-out/re3/bab.java 397~503) ·
//! avv (Goal) · cyq.ak (BuiltInLootTables.CAT_MORNING_GIFT = gameplay/cat_morning_gift) · bcv (ItemEntity).
//!
//! 옮긴 것 (bab.b 그대로):
//! - canUse(a): 길듦(eK) · 앉으라 안 함(eO) · 주인이 플레이어 · 자는 중(em) · 거리² ≤ 100 ·
//!   주인 발밑 칸(cB)이 침대(aed.L beds 태그) → 그 칸을 목표로.
//! - canContinueToUse(b): 길듦 · 안 앉음 · 주인 자는 중.
//! - start(c): 목표 칸으로 1.1 속도 이동.
//! - tick(e): 계속 이동 · 주인과 거리² < 2.5 면 셈 +1 → 16 넘으면 눕기(x true)·느긋1(y false),
//!   아니면 주인 보기(45, 45)·느긋1 true. 멀면 눕기 false.
//! - stop(d): 눕기 끔 · 시각 f(1.0) 이 0.77..0.8 이고 주인 잠 시간(eC) ≥ 100 이고 nextFloat < 0.7 이면 선물(h) ·
//!   셈 0 · 느긋1 끔 · 길찾기 멈춤.
//! - 선물(h): gameplay/cat_morning_gift 를 굴려(this = 고양이) 고양이 칸 (x − sin(몸방향), y, z + cos(몸방향)) 에 아이템.
//!   표 굴리기는 피글린 물물교환과 같은 길(crate::datapack::loot::gameplay — 팩·jar 정품 표).
//!
//! 빠진 것·미확인:
//! - 침대 FACING 으로 목표 칸 옮기기(ceh.d(buj.aq) → fx.a(gc.f())): 블록 상태 읽기를 확인 못 해 주인 발밑 칸 그대로.
//! - 다른 고양이가 그 침대에 이미 누움/느긋(g(): 목표 둘레 2 안 bab.eW/eX): Ent 에 고양이 눕기 상태가 없어 빠짐.
//! - 선물 전 randomTeleport(±5, ±2, ±5, false): 안전한 칸 고르기가 없어 빠짐 (고양이 지금 칸에 떨굼).
//! - 주인 잠 시간 eC(sleepCounter ≥ 100): Ent 에 없어 이 goal 이 「주인 자는 걸 본 틱 수」로 대신 셈 (정품과 다를 수 있음).
//! - 플레이어 자는 중: Ent 에 따로 칸이 없어 player_ent 의 `width 0.2` (sleeping || dead) 와 alive(죽음 아님)로 읽음.
//! - ---- sp1165b ---- 1.16.5 고양이 길들이기(bab.b(bfw,aot): 대구·연어 1/3 · 상태 7/6 · 앉으라 명령), 앉기 goal(axb),
//!   주인 따라가기(avt), 길들지 않은 피하기(bab.a, eL 에서 넣고 뺌), 목걸이 염료, 메타 16·17·19·20·21 = `interact` · `CatTask::Sit` · m16 write_meta.
//! - 고양이 avj(침대 위에 눕기 CatLieOnBedGoal)·avk(상자 위 앉기)·avt(주인 따라가기)는 이 파일 몫 아님(다음).
//! - 크리퍼가 고양이 피하기: ai.rs 크리퍼 목록엔 오셀롯(is_ocelot)만 있고 1.16.5 고양이는 없음 (확인만, 안 고침).
use super::{Ctx, Ent, Extra, Fx, Mob};

/// State.flags 비트 (m16 메타 연결용)
pub const LYING: i32 = 1;
pub const RELAX_ONE: i32 = 2;

#[derive(Clone, Debug)]
pub enum CatTask {
    None,
    /// bab.b CatRelaxOnOwnerGoal: b 주인 eid · c 목표 칸 · d 셈 · slept 주인이 자는 걸 본 틱 (eC 대신)
    Relax { owner: Option<i32>, bed: Option<(i32, i32, i32)>, count: i32, slept: i32 },
    /// ---- sp1165b ---- axb SitWhenOrderedToSitGoal (are 앉으라 명령 bq → 메타 앉음 깃발)
    Sit,
}

fn relax() -> CatTask {
    CatTask::Relax { owner: None, bed: None, count: 0, slept: 0 }
}

/// m16::setup_tasks 끝에서 부름 — bab.o: 1 axb 앉기 · 2 bab.b · 6 avt 주인 따라가기(1.0, 10, 5) / bab.eL: 길들지 않았으면 4 bab.a 플레이어 피하기(16, 0.8, 1.33)
pub fn setup(m: &mut Mob) {
    use super::ai::Task;
    m.tasks.add(1, Task::M16(super::m16::T16::CatGift(CatTask::Sit)));
    m.tasks.add(2, Task::M16(super::m16::T16::CatGift(relax())));
    m.tasks.add(6, Task::More(super::more::MoreTask::FollowOwner { speed: 1.0, min: 10.0, max: 5.0, timer: 0, saved_avoid: false, owner: None }));
    tame_changed(m);
}

/// bab.a 피하기 대상: aqd.e (창작·관전 아닌) 플레이어
fn avoid_target(e: &Ent) -> bool {
    e.player && !e.invulnerable
}

fn is_avoid(t: &super::ai::Task) -> bool {
    matches!(t, super::ai::Task::More(super::more::MoreTask::Avoid { what, .. }) if *what as usize == avoid_target as fn(&Ent) -> bool as usize)
}

/// bab.eL (길듦이 바뀔 때·생성 때): 피하기 goal 을 빼고, 안 길들었으면 4 에 다시 넣음.
/// bab.c 유혹(3)은 a() 가 !eK() 라 길들면 안 돎 — 같은 뜻으로 길들면 뺌
pub fn tame_changed(m: &mut Mob) {
    use super::ai::Task;
    let tamed = matches!(&m.x, Extra::Animal(a) if a.tamed);
    m.tasks.remove_where(is_avoid);
    if tamed {
        m.tasks.remove_where(|t| matches!(t, Task::Tempt { .. }));
    } else {
        m.tasks.add(4, Task::More(super::more::MoreTask::Avoid { what: avoid_target, dist: 16.0, far: 0.8, near: 1.33, from: None, t: super::phys::DVec3::ZERO, untamed: false }));
    }
}

/// bab.b 는 setFlags 를 안 부름 → 0 · axb 는 JUMP(c)·MOVE(a)
pub fn mutex(t: &CatTask) -> u32 {
    match t {
        CatTask::Sit => 1 | 4,
        _ => 0,
    }
}

fn sit_order(m: &Mob) -> bool {
    super::m16::st(m).is_some_and(|s| s.sit_order)
}

fn set_sitting(m: &mut Mob, v: bool) {
    if let Extra::Animal(a) = &mut m.x {
        if a.sitting != v {
            a.sitting = v;
            m.meta_dirty = true;
        }
    }
}

/// axb.a canUse: 길듦 · 물 아님 · 땅 위 · 주인 없음 → 참 · 주인 12 칸 안이 맞고 있으면(cZ) 거짓 · 아니면 앉으라 명령
fn sit_should(m: &Mob, c: &Ctx) -> bool {
    if !matches!(&m.x, Extra::Animal(a) if a.tamed) || m.b.in_water || !m.b.on_ground {
        return false;
    }
    match super::more::owner_info_pub(m) {
        None => true,
        Some(o) => {
            let near = c.ent(o.eid).is_some_and(|e| m.dist_sq_ent(e) < 144.0);
            if near && o.revenge.is_some() {
                false
            } else {
                sit_order(m)
            }
        }
    }
}

/// are.a(md) 끝: Owner → 주인·길듦, Sitting → 앉음 깃발
pub fn loaded(t: &crate::nbt::Compound, m: &mut Mob) {
    let owner = match t.get("Owner") {
        Some(crate::nbt::Tag::Ints(v)) if v.len() == 4 => Some(v.iter().fold(0u128, |a, &x| (a << 32) | x as u32 as u128)),
        Some(crate::nbt::Tag::Str(s)) => super::more::parse_uuid(s),
        _ => None,
    };
    let sit = super::m16::st(m).is_some_and(|s| s.sit_order);
    if let Extra::Animal(a) = &mut m.x {
        if owner.is_some() {
            a.owner = owner;
            a.tamed = true;
        }
        a.sitting = sit;
    }
    tame_changed(m);
    m.meta_dirty = true;
}

/// bab.br: 대구·연어 (1.8 안쪽 번호 349 날생선 0 대구 · 1 연어)
pub fn is_food(it: &crate::proto::Item) -> bool {
    it.id == 349 && matches!(it.damage, 0 | 1)
}

/// ---- sp1165b ---- bky DyeItem → bkx DyeColor 번호. 1.16 의 DyeItem 은 `<색>_dye` 16 개뿐 (청금석·코코아·뼛가루·먹물은 아님) —
/// 서버 안 아이템을 1.16 이름으로 되돌려 본다 (1.8 의 351:4 = lapis_lazuli 는 염료 아님)
fn dye_color(it: &crate::proto::Item) -> Option<i32> {
    const COLORS: [&str; 16] = ["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black"];
    let n16 = crate::v1165::tables::item16(it.id, it.damage)?;
    let name = crate::v1165::tables::item_name16(n16)?;
    let c = name.strip_suffix("_dye")?;
    COLORS.iter().position(|x| *x == c).map(|k| k as i32)
}

/// ---- sp1165b ---- bab.b(bfw, aot) Cat.mobInteract (서버 쪽). 다뤘으면 true (아니면 living.rs 다음 길)
pub fn interact(srv: &mut crate::server::Server, i: usize, mi: usize) -> bool {
    use crate::proto::Out;
    let puuid = srv.players[i].uuid;
    let creative = srv.players[i].creative();
    let held = srv.players[i].inv.held_item().cloned();
    let consume = |srv: &mut crate::server::Server| {
        // bfw.a(bmb) usePlayerItem: 창작이 아니면 하나 줄임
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
    let (tamed, owner, age, love, health, max) = {
        let m = &srv.mobs.list[mi];
        let Extra::Animal(a) = &m.x else { return false };
        (a.tamed, a.owner, a.age, a.in_love, m.health, m.attrs.max_health as f32)
    };
    let food = held.as_ref().is_some_and(is_food);
    if tamed {
        if owner == Some(puuid) {
            if let Some(c) = held.as_ref().and_then(dye_color) {
                let m = &mut srv.mobs.list[mi];
                if super::m16::st(m).map(|s| s.collar.unwrap_or(14)) != Some(c) {
                    if let Some(s) = super::m16::st_mut(m) {
                        s.collar = Some(c);
                    }
                    m.persistent = true;
                    m.meta_dirty = true;
                    consume(srv);
                    return true;
                }
            } else if food && health < max {
                // blx.s() 먹을 것 · k(bmb) · 체력 < 최대 → 먹이고 영양값(대구·연어 날것 2)만큼 회복
                eat_sound(srv, mi);
                consume(srv);
                let m = &mut srv.mobs.list[mi];
                m.health = (m.health + 2.0).min(max);
                m.meta_dirty = true;
                return true;
            } else {
                // super.b (azz Animal.mobInteract): 먹이로 사랑·아기 자람이면 SUCCESS — 그 밖(PASS)이거나 아기면 앉으라 명령 뒤집기
                let child = age < 0;
                let consumes = food && ((age == 0 && love <= 0) || child);
                if !consumes || child {
                    let m = &mut srv.mobs.list[mi];
                    if let Some(s) = super::m16::st_mut(m) {
                        s.sit_order = !s.sit_order;
                    }
                }
                if consumes {
                    animal_feed(srv, i, mi, consume);
                }
                return true;
            }
        }
    } else if food {
        eat_sound(srv, mi);
        consume(srv);
        let m = &mut srv.mobs.list[mi];
        let ok = m.rng.next_int_n(3) == 0;
        if ok {
            // are.f(bfw) tame: 길듦·주인 · w(true) 앉으라 · 상태 7 (하트)
            if let Extra::Animal(a) = &mut m.x {
                a.tamed = true;
                a.owner = Some(puuid);
            }
            if let Some(s) = super::m16::st_mut(m) {
                s.sit_order = true;
            }
            tame_changed(m);
        }
        m.persistent = true;
        m.meta_dirty = true;
        let (eid, x, z) = (m.eid, m.b.pos.x, m.b.pos.z);
        let mut o = Out::id(0x1A);
        o.i32(eid).i8(if ok { 7 } else { 6 });
        super::broadcast_near(srv, x, z, &o);
        return true;
    }
    // 남은 것: super.b — 먹이(대구·연어)면 사랑/자람, 아니면 PASS
    if food && ((age == 0 && love <= 0) || age < 0) {
        animal_feed(srv, i, mi, consume);
        srv.mobs.list[mi].persistent = true;
        return true;
    }
    // 열대어·복어 등은 고양이 먹이가 아님 — living.rs 의 번식 먹이(349 전부)로 새지 않게 여기서 끊음
    held.as_ref().is_some_and(|it| it.id == 349)
}

/// ---- sp1165b ---- bab.a(bfw, bmb) usePlayerItem 덮어씀: 먹이면 entity.cat.eat (adq.bt, 1.0·1.0) 뒤 하나 줄임
fn eat_sound(srv: &mut crate::server::Server, mi: usize) {
    let p = srv.mobs.list[mi].b.pos;
    super::sound(srv, "entity.cat.eat", p.x, p.y, p.z, 1.0, 1.0);
}

/// azz.b(bfw, aot) 먹이 부분: 나이 0 · 사랑 아님 → 600 사랑(상태 18), 아기 → (−나이/20)×0.1 초 자람
fn animal_feed(srv: &mut crate::server::Server, i: usize, mi: usize, consume: impl Fn(&mut crate::server::Server)) {
    let puuid = srv.players[i].uuid;
    eat_sound(srv, mi);
    consume(srv);
    let m = &mut srv.mobs.list[mi];
    let Extra::Animal(a) = &mut m.x else { return };
    if a.age == 0 {
        a.in_love = 600;
        a.love_cause = Some(puuid);
        let eid = m.eid;
        let mut o = crate::proto::Out::id(0x1A);
        o.i32(eid).i8(18);
        super::living::watchers_send(srv, eid, &o, None);
    } else if a.age < 0 {
        let grow = ((-a.age / 20) as f32 * 0.1) as i32;
        a.age = (a.age + grow * 20).min(0);
        m.refresh_size();
        m.meta_dirty = true;
    }
}

/// 플레이어 자는 중 (player_ent: width 0.2 = sleeping || dead, alive = 안 죽음)
fn sleeping(e: &Ent) -> bool {
    e.player && e.alive && e.width < 0.3
}

pub fn is_bed_name(local: &str) -> bool {
    local.ends_with("_bed")
}

fn is_bed(raw: u16) -> bool {
    crate::flat::ext(raw).is_some_and(|(b, _)| is_bed_name(b.local()))
}

/// (길듦 eK && 앉으라 명령 아님 !eO, 주인 UUID)
fn tame(m: &Mob) -> Option<u128> {
    let ordered = super::m16::st(m).is_some_and(|s| s.sit_order);
    match &m.x {
        Extra::Animal(a) if a.tamed && !ordered => a.owner,
        _ => None,
    }
}

fn owner_ent<'a>(m: &Mob, c: &'a Ctx) -> Option<&'a Ent> {
    let u = tame(m)?;
    c.ents.iter().find(|e| e.player && e.uuid == u)
}

fn dist_sq(m: &Mob, e: &Ent) -> f64 {
    let (dx, dy, dz) = (m.b.pos.x - e.pos.x, m.b.pos.y - e.pos.y, m.b.pos.z - e.pos.z);
    dx * dx + dy * dy + dz * dz
}

/// 시각 f(1.0) 이 선물 창 (0.77, 0.8) 안
pub fn gift_window(day_time: i64) -> bool {
    let f = super::celestial_angle(day_time) as f64;
    f > 0.77 && f < 0.8
}

/// bab.b.e 한 틱: (새 셈, 눕기, 느긋1) — None 이면 「멀어서 눕기 끔」
pub fn relax_step(count: i32, d2: f64) -> Option<(i32, bool, bool)> {
    if d2 < 2.5 {
        let n = count + 1;
        Some(if n > 16 { (n, true, false) } else { (n, false, true) })
    } else {
        None
    }
}

fn set_flag(m: &mut Mob, bit: i32, on: bool) {
    if let Some(s) = super::m16::st_mut(m) {
        let old = s.flags;
        s.flags = if on { old | bit } else { old & !bit };
        if s.flags != old {
            m.meta_dirty = true;
        }
    }
}

pub fn should(t: &mut CatTask, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) -> bool {
    if let CatTask::Sit = t {
        return sit_should(m, c);
    }
    let CatTask::Relax { owner, bed, .. } = t else { return false };
    let Some(o) = owner_ent(m, c) else { return false };
    if !sleeping(o) || dist_sq(m, o) > 100.0 {
        return false;
    }
    let p = (o.pos.x.floor() as i32, o.pos.y.floor() as i32, o.pos.z.floor() as i32);
    if !is_bed(c.w.get(p.0, p.1, p.2)) {
        return false;
    }
    *owner = Some(o.eid);
    *bed = Some(p);
    true
}

pub fn cont(t: &mut CatTask, m: &mut Mob, c: &Ctx) -> bool {
    // axb.b canContinueToUse = 앉으라 명령 그대로
    if let CatTask::Sit = t {
        return sit_order(m);
    }
    let CatTask::Relax { owner, bed, slept, .. } = t else { return false };
    let ok = tame(m).is_some() && bed.is_some() && owner.and_then(|id| c.ents.iter().find(|e| e.eid == id)).is_some_and(sleeping);
    if ok {
        *slept += 1;
    }
    ok
}

pub fn start(t: &mut CatTask, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) {
    // axb.c: 길 멈춤 · 앉음 깃발
    if let CatTask::Sit = t {
        m.nav.clear();
        set_sitting(m, true);
        return;
    }
    if let CatTask::Relax { bed: Some(p), slept, .. } = t {
        *slept = 0;
        m.move_to(c, p.0 as f64, p.1 as f64, p.2 as f64, 1.1);
    }
}

pub fn reset(t: &mut CatTask, m: &mut Mob, c: &Ctx) {
    // axb.d: 앉음 깃발 끔
    if let CatTask::Sit = t {
        set_sitting(m, false);
        return;
    }
    set_flag(m, LYING, false);
    let slept = if let CatTask::Relax { slept, .. } = t { *slept } else { 0 };
    // d(): eC ≥ 100 · f(1.0) ∈ (0.77, 0.8) · nextFloat < 0.7 — 선물은 reset 이 fx 를 못 받으니 server_step 이 떨굼
    if slept >= 100 && gift_window(c.day_time) && m.rng.next_float() < 0.7 {
        PENDING.with(|p| p.borrow_mut().push(m.eid));
    }
    if let CatTask::Relax { count, slept, .. } = t {
        *count = 0;
        *slept = 0;
    }
    set_flag(m, RELAX_ONE, false);
    m.nav.clear();
}

thread_local! {
    /// reset(d) 에서 정한 선물 (fx 를 못 받음) — 다음 server_step 에서 굴림
    static PENDING: std::cell::RefCell<Vec<i32>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn update(t: &mut CatTask, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) {
    let CatTask::Relax { owner: Some(id), bed: Some(p), count, .. } = t else { return };
    let Some(o) = c.ents.iter().find(|e| e.eid == *id) else { return };
    m.move_to(c, p.0 as f64, p.1 as f64, p.2 as f64, 1.1);
    match relax_step(*count, dist_sq(m, o)) {
        Some((n, lying, relax1)) => {
            *count = n;
            if !lying {
                m.look_at(o, 45.0, 45.0);
            }
            set_flag(m, LYING, lying);
            set_flag(m, RELAX_ONE, relax1);
        }
        None => set_flag(m, LYING, false),
    }
}

/// bab.b.h 선물: cat_morning_gift 를 굴려 (x − sin(몸방향), y, z + cos(몸방향)) 에 ItemEntity
fn gift(m: &mut Mob, fx: &mut Vec<Fx>) {
    let items = crate::datapack::loot::gameplay("minecraft:gameplay/cat_morning_gift", "minecraft:cat", m.rng.next_long());
    let (bx, by, bz) = (m.b.pos.x.floor(), m.b.pos.y.floor(), m.b.pos.z.floor());
    let r = (m.body_yaw * (std::f32::consts::PI / 180.0)) as f64;
    for item in items {
        fx.push(Fx::Drop { x: bx - r.sin(), y: by, z: bz + r.cos(), item, vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
    }
}

/// m16::pre_living 몹별 서버 단계 (매 틱)
pub fn server_step(m: &mut Mob, _c: &Ctx, fx: &mut Vec<Fx>) {
    let due = PENDING.with(|p| {
        let mut v = p.borrow_mut();
        let before = v.len();
        v.retain(|&e| e != m.eid);
        v.len() != before
    });
    if due {
        gift(m, fx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wake_time_is_gift_window() {
        // 잠에서 깨면 시각 0 → f(1.0) ≈ 0.7845
        assert!(gift_window(0));
        assert!(gift_window(24000 * 3));
        assert!(!gift_window(1000));
        assert!(!gift_window(6000));
        assert!(!gift_window(13000));
    }

    #[test]
    fn relax_counts_then_lies() {
        let mut n = 0;
        for _ in 0..16 {
            let (c, lying, relax1) = relax_step(n, 1.0).unwrap();
            assert!(!lying && relax1);
            n = c;
        }
        assert_eq!(relax_step(n, 1.0), Some((17, true, false)));
        assert_eq!(relax_step(n, 2.5), None);
    }

    #[test]
    fn bed_names() {
        assert!(is_bed_name("red_bed"));
        assert!(is_bed_name("white_bed"));
        assert!(!is_bed_name("bedrock"));
        assert!(!is_bed_name("bed_rock"));
    }
}
