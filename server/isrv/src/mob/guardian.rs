//! 가디언·엘더 가디언 (vt EntityGuardian, 몹 번호 68) — rs-boss 레인.
//!
//! 정품 대조:
//! - 크기 0.85×0.85 (엘더 1.9975×1.9975), 눈 높이 ×0.5, 속성 체력 30·공격 6·속도 0.5·따라가기 16,
//!   엘더는 체력 80·공격 8·속도 0.3 (`vt.aX`, `vt.a(boolean)`).
//! - 물속 이동 `vt.g`: moveFlying(0.1) → moveEntity → 속도 ×0.9, 가시가 펴져 있고 대상이 없으면 vy −0.005.
//!   땅에서는 정품 그대로 `super.g` (펄럭임).
//! - 레이저 `vt.a`(GuardianAttack): 대상은 플레이어·오징어, 9칸보다 멀 때만, 1/10 확률·시야 필요.
//!   충전 `cm()` = 80 (엘더 60)틱, 시작에 메타 17 = 대상 eid + 상태 21,
//!   60틱째부터 20틱마다 `mob.guardian.attack`, 끝나면 간접 마법 피해(1 + 어려움 2 + 엘더 2)와
//!   공격 속성 피해(6/8)를 따로 준다.
//! - 가시 반사 `vt.a(ow,float)`: 가시가 펴져 있고(2번 깃발 꺼짐) 투사체가 아닌 엔티티 피해면
//!   때린 쪽에 2 피해(`damage.thorns`).
//! - 엘더 저주 `vt.E`: 1200틱마다 50칸 안 플레이어에게 채굴 피로 III 6000틱 + S2B 10.
//! - 떨굼 `vt.b(boolean,int)`: 프리즈머린 조각 0~2(+약탈), 물고기/수정, 엘더는 젖은 스펀지.
//! - 저장 `vt.a/b(dn)`: Elder 바이트. 메타 16 (2 가시 접힘, 4 엘더), 17 레이저 대상.
//!
//! 정품과 다른 점:
//! - 길찾기는 물 전용 `sy`(PathNavigateSwimmer) 대신 80틱마다 고른 물속 자리로 곧장 헤엄친다 (근사).
//! - 레이저 대상이 있어도 정품은 이동 작업이 멈추지만, 여기서는 같은 규칙으로 이동을 멈춘다 (일치).
//! - 드문 떨굼(`vt.bq`)은 물고기 종류를 0~3 균등으로 고른다 (정품 가중치 표 미확인).
//! - 구조물 생성 때 엘더 3마리 세우기는 worldgen 이 기록한 자리를 mob 쪽이 받아 세운다 (아래 tick_spawns).

use super::phys::DVec3;
use super::{dist_sq, Ctx, Extra, Fx, Kind, Mob};
use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use crate::server::Server;

/// vt 필드: bp 공격 충전, bo/bn/bm 클라 애니메이션, br 공격 작업
#[derive(Clone, Debug, Default)]
pub struct Guardian {
    /// cn() 엘더
    pub elder: bool,
    /// bp — 공격 충전 (0 부터 cm() 까지)
    pub attack_time: i32,
    /// ac 17 레이저 대상 eid
    pub beam_target: i32,
    /// 대상 고르기 상태 (st.b 의 보이지 않은 틱)
    pub unseen: i32,
    /// 물속 배회 목적지
    pub wander: Option<DVec3>,
    pub wander_timer: i32,
    /// n() 가시 접힘 (메타 16 의 2번 깃발)
    pub retract: bool,
}

pub fn extra_for(kind: Kind) -> Option<Extra> {
    (kind == Kind::Guardian).then(|| Extra::Guardian(Guardian::default()))
}

/// 엘더 크기 (vt.a(boolean): 1.9975)
pub fn size(m: &Mob) -> Option<(f32, f32)> {
    match &m.x {
        Extra::Guardian(g) if g.elder => Some((1.9975, 1.9975)),
        _ => None,
    }
}

pub fn is_elder(m: &Mob) -> bool {
    matches!(&m.x, Extra::Guardian(g) if g.elder)
}

/// vt.a(boolean) setElder: 깃발 4, 크기, 속성, 체력 가득
pub fn set_elder(m: &mut Mob, elder: bool) {
    if let Extra::Guardian(g) = &mut m.x {
        g.elder = elder;
    }
    if elder {
        m.attrs.speed = 0.3;
        m.attrs.attack = 8.0;
        m.attrs.max_health = 80.0;
        m.health = 80.0;
        m.refresh_size();
        m.meta_dirty = true;
    }
}

/// vt.cm() — 공격 충전 틱
fn charge_time(m: &Mob) -> i32 {
    if is_elder(m) {
        60
    } else {
        80
    }
}

/// vt.n() — 가시 접힘 (2번 깃발)
fn retracted(m: &Mob) -> bool {
    matches!(&m.x, Extra::Guardian(g) if g.retract)
}

fn set_retracted(m: &mut Mob, v: bool) {
    if let Extra::Guardian(g) = &mut m.x {
        if v != g.retract {
            g.retract = v;
            m.meta_dirty = true;
        }
    }
}

/// vt.z/bo/bp — 물이 아니면 land, 물이면 엘더 여부
pub fn living_sound(m: &mut Mob) -> Option<&'static str> {
    if !m.b.in_water {
        return Some("mob.guardian.land.idle");
    }
    Some(if is_elder(m) { "mob.guardian.elder.idle" } else { "mob.guardian.idle" })
}

pub fn hurt_sound(m: &Mob) -> &'static str {
    if !m.b.in_water {
        "mob.guardian.land.hit"
    } else if is_elder(m) {
        "mob.guardian.elder.hit"
    } else {
        "mob.guardian.hit"
    }
}

pub fn death_sound(m: &Mob) -> &'static str {
    if !m.b.in_water {
        "mob.guardian.land.death"
    } else if is_elder(m) {
        "mob.guardian.elder.death"
    } else {
        "mob.guardian.death"
    }
}

/// st.a(ps, pr, …) isSuitableTarget 의 vt.b 술어: 플레이어·오징어, 9칸보다 멀다
fn suitable_target(m: &mut Mob, c: &Ctx, e: &super::Ent) -> bool {
    if !e.alive || e.eid == m.eid {
        return false;
    }
    if e.player && e.invulnerable {
        return false;
    }
    if !(e.player || e.kind == Some(Kind::Squid)) {
        return false;
    }
    let d = m.dist_sq_ent(e);
    d > 81.0 && d <= m.attrs.follow * m.attrs.follow && m.can_see(c, e)
}

/// vt.a(pr, float) attackEntity — 가시 반사. 때린 쪽이 살아 있는 엔티티면 2
pub fn on_hurt(m: &mut Mob, src: &super::living::Source, fx: &mut Vec<Fx>) {
    if m.kind != Kind::Guardian {
        return;
    }
    // !this.n() && !ow.s() (투사체 아님) && ow.i() instanceof pr
    if retracted(m) || matches!(src, super::living::Source::Arrow { .. }) {
        return;
    }
    let Some(e) = src.entity() else { return };
    if e == m.eid {
        return;
    }
    fx.push(Fx::Thorns { by: m.eid, target: e, damage: 2.0 });
}

/// vt.m()/vt.E() 서버 몫: 저주, 대상 고르기, 레이저, 물속 배회. pre_living 에서 부른다
pub fn pre_living(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    if m.kind != Kind::Guardian || !m.alive() {
        return;
    }
    // ── vt.E() 엘더 저주: (W + F()) % 1200 == 0 ──
    let elder = is_elder(m);
    if elder {
        let (x, y, z) = (m.b.pos.x, m.b.pos.y, m.b.pos.z);
        // vt.E: (ticksExisted + F() = entityId) % 1200 == 0
        if (m.ticks + m.eid) % 1200 == 0 {
            fx.push(Fx::ElderCurse { x, y, z });
        }
    }
    // ── 대상 고르기 (sp: 1/10, 시야) ──
    let mut target = m.attack_target;
    if let Some(t) = target.and_then(|e| c.ent(e)) {
        // st.b: 따라가는 거리·시야(60틱)
        let seen = m.can_see(c, t);
        let unseen = {
            let g = match &mut m.x {
                Extra::Guardian(g) => g,
                _ => return,
            };
            if seen {
                g.unseen = 0;
            } else {
                g.unseen += 1;
            }
            g.unseen
        };
        if !t.alive || m.dist_sq_ent(t) > m.attrs.follow * m.attrs.follow || unseen > 60 || (t.player && t.invulnerable) {
            target = None;
        }
    } else {
        target = None;
    }
    if target.is_none() {
        // sp.b() 는 60틱마다? 정품은 매 틱 targetChance=10 검사
        if m.rng.next_int_n(10) == 0 {
            let mut best: Option<(f64, i32)> = None;
            for e in c.ents.iter() {
                if suitable_target(m, c, e) {
                    let d = m.dist_sq_ent(e);
                    if best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, e.eid));
                    }
                }
            }
            target = best.map(|b| b.1);
        }
    }
    m.attack_target = target;
    let target_ent = target.and_then(|e| c.ent(e)).cloned();

    // ── vt.a GuardianAttack ──
    let mut atk = match &mut m.x {
        Extra::Guardian(g) => g.attack_time,
        _ => return,
    };
    let dist = target_ent.as_ref().map(|t| m.dist_sq_ent(t)).unwrap_or(f64::MAX);
    let keep = target_ent.is_some() && (elder || dist > 81.0);
    if keep {
        let t = target_ent.as_ref().unwrap();
        m.nav.clear();
        let fs = m.face_speed();
        m.look_at(t, 90.0, 90.0);
        let _ = fs;
        if atk == 0 {
            if let Extra::Guardian(g) = &mut m.x {
                g.beam_target = t.eid;
            }
            m.meta_dirty = true;
            fx.push(Fx::Status { eid: m.eid, status: 21 });
        }
        atk += 1;
        let cm = charge_time(m);
        if atk >= cm {
            let magic = 1.0 + if c.difficulty == 3 { 2.0 } else { 0.0 } + if elder { 2.0 } else { 0.0 };
            let melee = super::effects::attack(m, m.attrs.attack) as f32;
            fx.push(Fx::GuardianBeam { by: m.eid, target: t.eid, magic, melee });
            m.attack_target = None;
            if let Extra::Guardian(g) = &mut m.x {
                g.beam_target = 0;
            }
            m.meta_dirty = true;
            atk = 0;
        } else if atk >= 60 && atk % 20 == 0 {
            let (x, y, z) = (m.b.pos.x, m.b.pos.y, m.b.pos.z);
            fx.push(Fx::Sound { name: "mob.guardian.attack", x, y, z, vol: 0.5, pitch: 1.0 });
        }
    } else {
        if atk != 0 {
            atk = 0;
            if let Extra::Guardian(g) = &mut m.x {
                g.beam_target = 0;
            }
            m.meta_dirty = true;
        }
        if let Extra::Guardian(g) = &mut m.x {
            if g.beam_target != 0 {
                g.beam_target = 0;
                m.meta_dirty = true;
            }
        }
    }
    if let Extra::Guardian(g) = &mut m.x {
        g.attack_time = atk;
    }

}

/// vt.g(float,float) — 물속 이동. true 면 기본 이동을 건너뛴다.
/// 이동은 여기서 정한다 (공격 중이면 멈추고, 아니면 80틱마다 고른 물속 자리로 — rz 근사)
pub fn custom_move(m: &mut Mob, c: &Ctx) -> bool {
    if m.kind != Kind::Guardian || !m.b.in_water {
        return false;
    }
    let elder = is_elder(m);
    let attacking = m.attack_target.is_some_and(|e| c.ent(e).is_some_and(|t| t.alive && (elder || dist_sq(t.pos, m.b.pos) > 81.0)));
    if attacking {
        m.move_forward = 0.0;
        m.move_strafe = 0.0;
        set_retracted(m, false);
    } else {
        let (mut wander, mut timer) = match &m.x {
            Extra::Guardian(g) => (g.wander, g.wander_timer),
            _ => (None, 0),
        };
        timer -= 1;
        let need = wander.is_none() || timer <= 0 || dist_sq(wander.unwrap(), m.b.pos) < 1.0;
        if need {
            // tc.a(entity, 10, 7): 물 칸을 고른다 (vt.a(cj): 물이면 10 + 빛 - 0.5)
            let mut best: Option<(f32, DVec3)> = None;
            for _ in 0..10 {
                let dx = m.rng.next_int_n(21) - 10;
                let dy = m.rng.next_int_n(15) - 7;
                let dz = m.rng.next_int_n(21) - 10;
                let (bx, by, bz) = (m.b.pos.x.floor() as i32 + dx, m.b.pos.y.floor() as i32 + dy, m.b.pos.z.floor() as i32 + dz);
                let st = c.block(bx, by, bz) >> 4;
                let wgt = if matches!(st, 8 | 9) { 10.0 + c.light(bx, by, bz) as f32 - 0.5 } else { 0.5 - c.brightness(bx, by, bz) };
                if best.is_none_or(|(b, _)| wgt > b) {
                    best = Some((wgt, DVec3::new(bx as f64 + 0.5, by as f64, bz as f64 + 0.5)));
                }
            }
            wander = best.map(|b| b.1);
            timer = 80;
        }
        if let Extra::Guardian(g) = &mut m.x {
            g.wander = wander;
            g.wander_timer = timer;
        }
        if let Some(w) = wander {
            let (dx, dz) = (w.x - m.b.pos.x, w.z - m.b.pos.z);
            if dx * dx + dz * dz > 1.0 {
                m.yaw = (dz.atan2(dx) * 180.0 / std::f64::consts::PI) as f32 - 90.0;
                m.move_forward = m.attrs.speed as f32;
                m.move_strafe = 0.0;
                set_retracted(m, true);
            } else {
                m.move_forward = 0.0;
                set_retracted(m, false);
            }
        }
    }
    let retracted = matches!(&m.x, Extra::Guardian(g) if g.retract);
    let (yaw, s, f) = (m.yaw, m.move_strafe, m.move_forward);
    m.b.move_flying(yaw, s, f, 0.1);
    let (vx, vy, vz) = (m.b.vel.x, m.b.vel.y, m.b.vel.z);
    m.b.move_entity(c.w, vx, vy, vz);
    m.b.vel.x *= 0.9;
    m.b.vel.y *= 0.9;
    m.b.vel.z *= 0.9;
    if !retracted && m.attack_target.is_none() {
        m.b.vel.y -= 0.005;
    }
    true
}

/// vt.bR: (rand(20)==0 || 그 칸이 공기가 아님) && super.bR — 앞 조건만 여기서 본다 (나머지는 spawn::can_spawn_here 공통)
pub fn can_spawn_here(m: &mut Mob, c: &Ctx) -> Option<bool> {
    if m.kind != Kind::Guardian {
        return None;
    }
    let (x, y, z) = (super::blocks::floor(m.b.pos.x), super::blocks::floor(m.b.bb.min.y), super::blocks::floor(m.b.pos.z));
    if m.rng.next_int_n(20) != 0 && c.block(x, y, z) >> 4 == 0 {
        return Some(false);
    }
    None
}

/// vt.a(dn) / vt.b(dn): Elder 면 setElder 처럼 크기·속성도 (vt.a(dn) 는 super 뒤에 부른다)
pub fn read_nbt(t: &Compound, m: &mut Mob) {
    if t.boolean("Elder") {
        set_elder(m, true);
    }
}

/// store::read 가 NBT Health 를 덮어쓴 뒤 (vt.a(dn): super.a → a(Elder) 순서라 엘더 체력이 마지막)
pub fn after_read(m: &mut Mob) {
    if is_elder(m) {
        m.health = m.max_health();
    }
}

pub fn write_nbt(m: &Mob, t: &mut Compound) {
    if let Extra::Guardian(g) = &m.x {
        t.set("Elder", Tag::Byte(g.elder as i8));
    }
}

/// 메타 16 (2 가시 접힘, 4 엘더), 17 레이저 대상
pub fn write_meta(o: &mut Out, m: &Mob) {
    let Extra::Guardian(g) = &m.x else { return };
    let mut flags = 0i32;
    if g.retract {
        flags |= 2;
    }
    if g.elder {
        flags |= 4;
    }
    o.u8((2 << 5) | 16).i32(flags);
    o.u8((2 << 5) | 17).i32(g.beam_target);
}

/// vt.b(boolean, int) dropFewItems. 처리했으면 true
pub fn drop_few(m: &mut Mob, _hit: bool, looting: i32, fx: &mut Vec<Fx>) -> bool {
    if m.kind != Kind::Guardian {
        return false;
    }
    let elder = is_elder(m);
    let i = m.rng.next_int_n(3) + m.rng.next_int_n(1 + looting);
    if i > 0 {
        // vt.b: entityDropItem(new ItemStack(prismarine_shard, i)) — 한 뭉치
        drop_n(m, fx, 409, i as i8, 0);
    }
    if m.rng.next_int_n(3 + i) > 1 {
        // zy.aU 물고기, zp.a.a.a() = 종류 0..3
        let d = m.rng.next_int_n(4) as i16;
        drop(m, fx, 349, d);
    } else if m.rng.next_int_n(3 + i) > 1 {
        drop(m, fx, 410, 0);
    }
    if i > 0 && elder {
        drop(m, fx, 19, 1);
    }
    true
}

fn drop(m: &Mob, fx: &mut Vec<Fx>, id: i16, damage: i16) {
    drop_n(m, fx, id, 1, damage);
}

fn drop_n(m: &Mob, fx: &mut Vec<Fx>, id: i16, count: i8, damage: i16) {
    fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: Item::new(id, count, damage), vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
}

/// vt.bq() dropRareDrop — 물고기 하나 (종류 0..3). 처리했으면 true
pub fn rare_drop(m: &mut Mob, fx: &mut Vec<Fx>) -> bool {
    if m.kind != Kind::Guardian {
        return false;
    }
    let d = m.rng.next_int_n(4) as i16;
    drop(m, fx, 349, d);
    true
}

/// vt.b_ = 10
pub fn xp(m: &Mob) -> Option<i32> {
    (m.kind == Kind::Guardian).then_some(10)
}

/// 구조물 생성 때 기록된 엘더 자리 (worldgen) 를 받아 세운다. mob::tick 에서 부른다
pub fn tick_spawns(srv: &mut Server) {
    let spawns = srv.world.gen.take_structure_spawns();
    for (x, y, z) in spawns {
        let seed = srv.mobs.rng().next_long();
        let mut m = Mob::new(Kind::Guardian, x as f64 + 0.5, y as f64, z as f64 + 0.5, seed);
        m.place(x as f64 + 0.5, y as f64, z as f64 + 0.5, 0.0, 0.0);
        set_elder(&mut m, true);
        m.health = m.max_health();
        super::spawn::on_initial_spawn(srv, &mut m);
        super::add(srv, m);
    }
    // aqn.d (마녀 오두막): wd 를 x + 0.5, y, z + 0.5 (0, 0) 에 → onInitialSpawn(지역 난이도, null) → 세움
    for (x, y, z) in srv.world.gen.take_hut_spawns() {
        let seed = srv.mobs.rng().next_long();
        let mut m = Mob::new(Kind::Witch, x as f64 + 0.5, y as f64, z as f64 + 0.5, seed);
        m.place(x as f64 + 0.5, y as f64, z as f64 + 0.5, 0.0, 0.0);
        super::spawn::on_initial_spawn(srv, &mut m);
        super::add(srv, m);
    }
}
