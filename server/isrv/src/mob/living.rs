//! 몹 한 틱 (pk.K onEntityUpdate → pr.m onLivingUpdate → ps.bK AI → 물리 → pr.h 몸 돌리기), 피해·죽음·떨굼,
//! 플레이어가 때리기 (wn.f attackTargetEntityWithCurrentItem) / 쓰기 (wn.u interactWith), 결과 적용.

use super::ai;
use super::blocks::{floor, table};
use super::phys::{mc_cos, mc_sin, wrap180, DVec3};
use super::rand::JRand;
use super::{dist_sq, Ctx, Ent, Extra, Fx, Kind, Mob};
use crate::proto::{Item, Out};
use crate::server::Server;

// ───────── 세계 한눈에 ─────────

pub fn snapshot(srv: &Server) -> Vec<Ent> {
    let mut v: Vec<Ent> = srv.players.iter().filter(|p| p.joined).map(super::player_ent).collect();
    v.extend(srv.mobs.list.iter().filter(|m| !m.removed).map(|m| m.ent()));
    v
}

pub fn ctx<'a>(srv: &'a Server, ents: &'a [Ent]) -> Ctx<'a> {
    // adm.j(1)/h(1) 비·천둥 세기 (weather.rs — 하늘 없는 차원은 세계를 열 때 값 그대로)
    let rain = crate::weather::rain_strength(srv);
    let thunder = crate::weather::thunder_strength(srv);
    // ---- sp1165b ---- 1.16 판다 걱정(bal.j l.W()) — 1.16.5 서버에서만
    if crate::flat::on() {
        super::panda::set_thundering(crate::weather::is_thundering(srv) && srv.world.dim == 0);
        super::panda::set_items(srv);
    }
    Ctx {
        w: &srv.world,
        ents,
        tick: srv.tick,
        day_time: srv.level.day_time(),
        // adm.S() — 몹 젖음 판정(c.raining && 하늘)은 바이옴 비 여부를 안 보므로, 비 없는 바이옴뿐인 네더·엔드(Hell·Sky)는 꺼 둔다
        // (정품은 세계를 열 때 비가 오면 네더·엔드도 S() 가 참이지만 isRainingAt 의 바이옴 검사에서 걸러진다)
        raining: crate::weather::is_raining(srv) && srv.world.dim == 0,
        difficulty: srv.level.difficulty(),
        griefing: srv.level.rule_bool("mobGriefing"),
        mob_loot: srv.level.rule_bool("doMobLoot"),
        cramming: if srv.props.ver.v19() { srv.level.rule("maxEntityCramming").trim().parse().unwrap_or(0) } else { 0 },
        // 네더 calculateCelestialAngle = 0.5 → 11, 엔드 0.0 → 0 (anv/anu WorldProviderHell/End.a(long, float)) — rs-dim
        sky_sub: match srv.world.dim {
            -1 => 11,
            1 => 0,
            _ => super::sky_subtracted(srv.level.day_time(), rain, thunder),
        },
    }
}

/// wn.a(ow, float): 난이도로 바뀌는 피해 (몹·폭발)
pub fn scale_for_difficulty(difficulty: u8, amount: f32) -> f32 {
    match difficulty {
        0 => 0.0,
        1 => (amount / 2.0 + 1.0).min(amount),
        3 => amount * 3.0 / 2.0,
        _ => amount,
    }
}

// ───────── 피해 ─────────

#[derive(Clone, Copy, Debug)]
pub enum Source {
    /// 플레이어 (eid)
    Player { eid: i32 },
    /// 다른 몹 (ow.a(pr) mobAttack) — 종류는 크리퍼 음반(vn.a: 죽인 쪽이 스켈레톤) 판정용
    Mob { eid: i32, kind: Kind },
    /// 화살 (ow.a(wq, pk) → oy "arrow"): 쏜 쪽 eid·플레이어인지·종류. 쏜 쪽이 없으면 화살 자신이 j() (넉백 방향만)
    Arrow { shooter: Option<i32>, player: bool, kind: Option<Kind> },
    /// 폭발 (ow.a(adi)) — `by` 는 폭발을 일으킨 엔티티 (화염구·엔더 수정은 없음)
    Explosion { by: Option<i32> },
    /// 간접 마법 (ow.b(pk,pk) indirectMagic) — 갑옷 무시
    Magic { by: i32 },
    OnFire,
    /// ow.a inFire (불·용암 블록에 닿음, pk.f(int) dealFireDamage) — 갑옷이 막는다
    InFire,
    Lava,
    /// ow.l magic (독·즉시 피해, 던진 쪽 없음)
    PotionMagic,
    /// ow.m wither
    Wither,
    Drown,
    /// ow.b lightningBolt (번개 — 갑옷은 막는다)
    Lightning,
    InWall,
    Fall,
    OutOfWorld,
    /// ow.n anvil / ow.o fallingBlock (떨어지는 블록 — 투구가 닳고 0.75 배)
    Anvil,
    FallingBlock,
}

impl Source {
    /// ow.e isUnblockable (갑옷 무시)
    fn unblockable(self) -> bool {
        matches!(self, Source::OnFire | Source::Drown | Source::InWall | Source::Fall | Source::OutOfWorld | Source::Magic { .. } | Source::PotionMagic | Source::Wither)
    }
    pub(crate) fn entity(self) -> Option<i32> {
        match self {
            Source::Player { eid } | Source::Mob { eid, .. } => Some(eid),
            Source::Explosion { by } => by,
            Source::Magic { by } => Some(by),
            Source::Arrow { shooter, .. } => shooter,
            _ => None,
        }
    }
    /// ow.j() getEntity 가 null 이 아님 (넉백·hurt 방향). 쏜 쪽 없는 화살도 화살 자신이 있다
    fn has_entity(self) -> bool {
        self.entity().is_some() || matches!(self, Source::Arrow { .. })
    }
    /// 죽인 쪽이 스켈레톤 (vn.a: ☃.j() instanceof wa)
    fn by_skeleton(self) -> bool {
        matches!(self, Source::Mob { kind: Kind::Skeleton, .. } | Source::Arrow { kind: Some(Kind::Skeleton), .. })
    }
}

/// pr.br getTotalArmorValue (좀비 +2)
#[cfg(test)]
pub(crate) fn armor_value_pub(m: &Mob) -> i32 {
    armor_value(m)
}

fn armor_value(m: &Mob) -> i32 {
    let mut i: i32 = m.equipment[1..].iter().flatten().map(|a| crate::items::armor_points(a.id)).sum();
    if matches!(m.kind, Kind::Zombie | Kind::PigZombie) {
        i = (i + 2).min(20);
    }
    // vu.br: 마그마 큐브 갑옷 = 크기 × 3
    if m.kind == Kind::LavaSlime {
        i = m.slime_size() * 3;
    }
    i
}

/// 소리 크기·높낮이 (pr.bB getSoundVolume, bC getSoundPitch)
fn sound_vp(m: &mut Mob) -> (f32, f32) {
    // bB: 슬라임 0.4×크기, 오징어 0.4, 박쥐 0.1 / bC: 박쥐 ×0.95
    let vol = match m.kind {
        Kind::Slime | Kind::LavaSlime => 0.4 * m.slime_size() as f32,
        Kind::Ghast => 10.0,
        Kind::Horse => 0.8,
        Kind::Ocelot => 0.4,
        Kind::Squid | Kind::Wolf => 0.4,
        Kind::Bat => 0.1,
        _ => 1.0,
    };
    let r = m.rng.next_float() - m.rng.next_float();
    let pitch = if m.child() { r * 0.2 + 1.5 } else { r * 0.2 + 1.0 };
    (vol, if m.kind == Kind::Bat { pitch * 0.95 } else { pitch })
}

/// pr.a(ow, float) attackEntityFrom. `from` = 때린 쪽 위치 (넉백 방향). 맞았으면 true.
/// 엔더맨은 vo.a(ow, float) 가 감싼다: 엔더진드기가 아닌 피해면 소리치기, 플레이어가 직접 때리면 bm (크리에이티브면
/// 소리 멈춤 — hurt_mob 이 고침), super 뒤 갑옷 무시 피해(ow.e)면 9/10 로 순간이동 (tp 깃발 → 부르는 쪽이 Ctx 로).
/// 화살(oy) 갈래는 hurt_mob 이 먼저 처리한다.
pub fn attack_from(m: &mut Mob, src: Source, amount: f32, from: Option<DVec3>, c_mob_loot: bool, fx: &mut Vec<Fx>) -> bool {
    if matches!(m.kind, Kind::Zombie | Kind::PigZombie) {
        // we.a(ow, float): super 가 참이면 노릴 것 = 지금 대상, 없으면 피해 준 쪽(살아 있는 것)
        let ok = attack_base(m, src, amount, from, c_mob_loot, fx);
        if ok {
            let by = match src {
                Source::Player { eid } | Source::Mob { eid, .. } | Source::Magic { by: eid } => Some(eid),
                Source::Arrow { shooter, .. } => shooter,
                Source::Explosion { by } => by,
                _ => None,
            };
            m.pending_help = m.attack_target.or(by);
        }
        return ok;
    }
    // ---- isrv12b ---- 셜커 순간이동·아기 북극곰 부르기는 다음 몹 틱(Ctx 가 있는 곳)에서 (m12::pre_living)
    if m.kind.only_1122() {
        let ok = attack_base(m, src, amount, from, c_mob_loot, fx);
        if ok {
            let by = match src {
                Source::Player { eid } | Source::Mob { eid, .. } | Source::Magic { by: eid } => Some(eid),
                Source::Arrow { shooter, .. } => shooter,
                _ => None,
            };
            super::m12::queue_hurt(m.eid, by);
        }
        return ok;
    }
    if m.kind != Kind::Enderman {
        return attack_base(m, src, amount, from, c_mob_loot, fx);
    }
    let by_mite = matches!(src, Source::Mob { kind: Kind::Endermite, .. });
    if !by_mite {
        if let Extra::Enderman { screaming, bm, .. } = &mut m.x {
            if !*screaming {
                *screaming = true;
                m.meta_dirty = true;
            }
            if matches!(src, Source::Player { .. }) {
                *bm = true;
            }
        }
    }
    let ok = attack_base(m, src, amount, from, c_mob_loot, fx);
    if src.unblockable() && m.rng.next_int_n(10) != 0 {
        if let Extra::Enderman { tp, .. } = &mut m.x {
            *tp = true;
        }
    }
    ok
}

/// we.a(ow, float) 지원군 (attack_from 바로 뒤에 부른다): 어려움이고 rand < spawnReinforcements 면 50 번까지
/// x·y·z ± ns.a(7, 40) × ns.a(−1, 1) 자리 — 아래가 윗면 단단(adm.a), 빛(l) < 10, 7 칸 안에 플레이어 없음,
/// 엔티티·블록·액체에 안 겹치면 새 좀비 (대상 = 노릴 것), 부른 쪽·온 쪽 모두 −0.05 (연산 0)
pub(crate) fn pending_reinforce(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    let Some(target) = m.pending_help.take() else { return };
    if c.difficulty != 3 || m.rng.next_float() >= m.reinforce as f32 {
        return;
    }
    let (x, y, z) = (floor(m.b.pos.x), floor(m.b.pos.y), floor(m.b.pos.z));
    // ns.a(Random, int, int): min + nextInt(max − min + 1)
    let r = |m: &mut Mob, lo: i32, hi: i32| lo + m.rng.next_int_n(hi - lo + 1);
    let seed = (m.uuid as i64) ^ ((m.uuid >> 64) as i64) ^ (m.ticks as i64) ^ 0x2E1F_04CE;
    let mut z2 = Mob::new(Kind::Zombie, 0.0, 0.0, 0.0, seed);
    for _ in 0..50 {
        let a = r(m, 7, 40);
        let px = x + a * r(m, -1, 1);
        let b = r(m, 7, 40);
        let py = y + b * r(m, -1, 1);
        let d = r(m, 7, 40);
        let pz = z + d * r(m, -1, 1);
        if super::spawn::solid_top(c, px, py - 1, pz) && c.light(px, py, pz) < 10 {
            z2.b.set_position(px as f64, py as f64, pz as f64);
            let near = c.ents.iter().any(|e| e.player && e.alive && dist_sq(e.pos, DVec3::new(px as f64, py as f64, pz as f64)) < 49.0);
            if !near && super::spawn::not_colliding(&z2, c) {
                z2.reinforce -= 0.05;
                m.reinforce -= 0.05;
                fx.push(Fx::Reinforce { mob: Box::new(z2), target });
                break;
            }
        }
    }
}

/// tp 깃발이 섰으면 vo.n() (attack_from 바로 뒤에 부른다)
pub(crate) fn pending_teleport(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    if let Extra::Enderman { tp, .. } = &mut m.x {
        if std::mem::take(tp) {
            teleport_random(m, c, fx);
        }
    }
}

fn attack_base(m: &mut Mob, src: Source, amount: f32, from: Option<DVec3>, c_mob_loot: bool, fx: &mut Vec<Fx>) -> bool {
    if m.removed || m.health <= 0.0 {
        return false;
    }
    // ---- eng3 ---- 걸이 전용 모드 엔티티: 몸 피해(불·익사·낙하·벽 낌 — 몹 틱의 self_damage)는 없다 (정품 un 은 pr 이 아니고 pk.K 도 안 돈다).
    // 바깥에서 오는 피해는 hurt_mob_inner 의 hanging_hit 이 먼저 받는다
    if crate::v5::ent::is_hanging(m) {
        return false;
    }
    // uk.a(ow,float): 무적·화살·언데드 면역
    if super::wither::immune(m, &src) {
        return false;
    }
    // ---- isrv12b ---- adi.a(ur,float): 닫힌 셜커는 화살을 안 받음
    if super::m12::blocks_hit(m, &src) {
        return false;
    }
    super::wither::after_hurt(m);
    // vz.a / tk.a: 좀벌레는 엔티티 피해(ox)면 부르기 시작, 박쥐는 매달림 풂 (super 앞)
    super::more::on_hurt(m, matches!(src, Source::Player { .. } | Source::Mob { .. } | Source::Arrow { .. } | Source::Explosion { .. }));
    super::more::on_hurt_any(m);
    // vt.a(ow,float): 가디언 가시 반사 (super 앞)
    super::guardian::on_hurt(m, &src, fx);
    // vw.a: 플레이어 (ow.j) 가 때리면 좀비 피그맨이 화남
    super::nether::on_hurt(m, match src {
        Source::Player { eid } | Source::Arrow { shooter: Some(eid), player: true, .. } => Some(eid),
        _ => None,
    });
    // ua.a(ow, float): 몹(플레이어·화살 아닌 엔티티) 피해는 (피해 + 1) / 2, 앉기 풀림
    let amount = super::more::wolf_hurt(m, matches!(src, Source::Mob { .. } | Source::Explosion { .. } | Source::Arrow { shooter: Some(_), player: false, .. }), amount);
    // pr.a(ow, float): 불 피해(ow.o 불·ow.p 불붙음·ow.q 용암)는 화염 저항이면 무시
    if matches!(src, Source::OnFire | Source::InFire | Source::Lava) && super::effects::has(m, 12) {
        return false;
    }
    m.entity_age = 0;
    // pr.a: 모루·떨어지는 블록은 투구가 (int)(피해 × 4 + rand × 피해 × 2) 닳고 피해 × 0.75 (몹 투구 내구성 마법은 셈하지 않음 — 미확인)
    let mut amount = amount;
    if matches!(src, Source::Anvil | Source::FallingBlock) && m.equipment[4].is_some() {
        let n = (amount * 4.0 + m.rng.next_float() * amount * 2.0) as i32;
        if let Some(h) = &mut m.equipment[4] {
            let max = crate::block::item(h.id as i32).map(|r| r.max_damage).unwrap_or(0);
            if max > 0 {
                h.damage += n as i16;
                if h.damage as i32 > max {
                    m.equipment[4] = None;
                    fx.push(Fx::Sound { name: "random.break", x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: 0.8, pitch: 0.8 + m.rng.next_float() * 0.4 });
                }
            }
        }
        amount *= 0.75;
    }
    let mut flag = true;
    if m.hurt_resist as f32 > 20.0 / 2.0 {
        if amount <= m.last_damage {
            return false;
        }
        let d = amount - m.last_damage;
        damage_entity(m, src, d, fx);
        m.last_damage = amount;
        flag = false;
    } else {
        m.last_damage = amount;
        m.hurt_resist = 20;
        damage_entity(m, src, amount, fx);
        m.hurt_time = 10;
    }
    if let Some(e) = src.entity() {
        set_revenge(m, Some(e));
        // wi.b(pr): 마을 공격자·플레이어면 명성 −1 (아기 −3), 살아 있으면 상태 13
        if m.kind == Kind::Villager {
            fx.push(Fx::Village { eid: m.eid, ev: super::villager::VEvent::Hurt { by: e, child: m.child(), alive: m.alive() } });
        }
        match src {
            Source::Player { eid } | Source::Arrow { shooter: Some(eid), player: true, .. } => {
                m.recently_hit = 100;
                m.attacking_player = Some(eid);
            }
            _ => {}
        }
    }
    if flag {
        fx.push(Fx::Status { eid: m.eid, status: 2 });
        if !matches!(src, Source::Drown) {
            m.track.velocity_changed = true;
        }
        if let (Some(p), true) = (from, src.has_entity()) {
            let mut d1 = p.x - m.b.pos.x;
            let mut d0 = p.z - m.b.pos.z;
            while !v12() && d1 * d1 + d0 * d0 < 1.0e-4 {
                d1 = (m.rng.next_double() - m.rng.next_double()) * 0.01;
                d0 = (m.rng.next_double() - m.rng.next_double()) * 0.01;
            }
            if v12() {
                // 1.12 vp.a(ur,float) 727-734: 가까우면 Math.random() 두 개 (몹 난수 S 를 쓰지 않음), 그다음 vp.a(vg,0.4,dx,dz)
                if d1 * d1 + d0 * d0 < 1.0e-4 {
                    d1 = p.x - m.b.pos.x;
                    d0 = p.z - m.b.pos.z;
                }
                knock_back12(m, d1, d0);
            } else {
                knock_back(m, d1, d0);
            }
        }
    }
    let big = m.slime_size() > 1;
    // ---- mods v5 5단계 ---- 맞음 훅 사건 (부르기는 v5::ent 가 몹 틱 밖에서) · 소리는 정의 값
    crate::v5::ent::queue(m, crate::v5::ent::hook::HURT, &src, amount);
    let v5_snd = if let Extra::V5(v) = &m.x { Some((v.def.hurt_sound, v.def.death_sound)) } else { None };
    // ---- fix12s-mob ---- 1.12 vp.a(ur,float): 체력 ≤ 0 이면 e(ur) 토템 — 쓰면 죽음·맞음 소리 둘 다 없다
    if v12() && m.health <= 0.0 && totem12(m, matches!(src, Source::OutOfWorld), fx) {
        return true;
    }
    if m.health <= 0.0 {
        super::more2::horse_on_death(m);
        let s = if let Some((_, d)) = v5_snd { d } else if m.kind == Kind::Guardian { super::guardian::death_sound(m) } else if let Some(s) = variant_sound(m, true).or_else(|| super::m16::variant_sound(m, true)) { s } else { m.kind.death_sound(big) };
        if flag && !s.is_empty() {
            let (v, p) = sound_vp(m);
            fx.push(Fx::Sound { name: s, x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: v, pitch: p });
        }
        on_death(m, src, c_mob_loot, fx);
    } else {
        // tp.bo() 는 맞아서 소리를 낼 때만 (flag) — 깃발 128/64 도 그때만
        if flag {
            super::more2::horse_on_hurt(m);
        }
        let s = if let Some((h, _)) = v5_snd { h } else if m.kind == Kind::Guardian { super::guardian::hurt_sound(m) } else if let Some(s) = variant_sound(m, false).or_else(|| super::m12::hurt_sound(m)).or_else(|| super::m16::variant_sound(m, false)) { s } else { m.kind.hurt_sound(big) };
        if flag && !s.is_empty() {
            let (v, p) = sound_vp(m);
            fx.push(Fx::Sound { name: s, x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: v, pitch: p });
        }
    }
    true
}

/// ---- fix12s-mob ---- vp.e(ur) checkTotemDeathProtection (몹): 공허(ur.g)가 아니면 ub.values() 순 — 주손(equipment 0) → 보조손 — 에서 토템(449)
/// 하나 줄이고, 체력 1 · bZ() 효과 다 지움 · 재생 900 세기 1 · 흡수 100 세기 1 · 상태 35. 썼으면 true
pub fn totem12(m: &mut Mob, void: bool, fx: &mut Vec<Fx>) -> bool {
    if void {
        return false;
    }
    let slot = if m.equipment[0].as_ref().is_some_and(|it| it.id == 449) {
        &mut m.equipment[0]
    } else if m.offhand.as_ref().is_some_and(|it| it.id == 449) {
        &mut m.offhand
    } else {
        return false;
    };
    if let Some(it) = slot.as_mut() {
        it.count -= 1;
        if it.count <= 0 {
            *slot = None;
        }
    }
    m.health = 1.0;
    m.meta_dirty = true;
    let ids: Vec<i32> = m.effects.keys().copied().collect();
    for id in ids {
        super::effects::remove(m, id);
    }
    super::effects::add(m, crate::potion::Effect { id: 10, amp: 1, dur: 900, ambient: false, particles: true });
    super::effects::add(m, crate::potion::Effect { id: 22, amp: 1, dur: 100, ambient: false, particles: true });
    fx.push(Fx::Status { eid: m.eid, status: 35 });
    true
}

/// pr.d(ow, float) damageEntity: 갑옷 (25 - 방어)/25, 흡수 없음
fn damage_entity(m: &mut Mob, src: Source, amount: f32, _fx: &mut Vec<Fx>) {
    if v12() {
        return damage_entity12(m, src, amount);
    }
    let mut amount = amount;
    if !src.unblockable() {
        // pr.j(float) damageArmor: 몹 갑옷은 닳지 않는다 (정품 ps 는 빈 메서드)
        let i = 25 - armor_value(m);
        amount = amount * i as f32 / 25.0;
    }
    // pr.c(ow, float) applyPotionDamageCalculations: 저항
    amount = super::effects::resist(m, matches!(src, Source::OutOfWorld), amount);
    if amount != 0.0 {
        m.health = (m.health - amount).max(0.0);
        m.meta_dirty = true;
    }
}

/// pr.h(float) heal
pub(crate) fn heal(m: &mut Mob, n: f32) {
    if m.health > 0.0 {
        m.health = (m.health + n).min(m.max_health());
        m.meta_dirty = true;
    }
}

/// pr.a(pk, float, double, double) knockBack
fn knock_back(m: &mut Mob, dx: f64, dz: f64) {
    if m.rng.next_double() >= m.attrs.kb_resist {
        m.b.air_borne = true;
        m.track.air_borne = true;
        let f1 = (dx * dx + dz * dz).sqrt() as f32 as f64;
        let f2 = 0.4f32 as f64;
        m.b.vel.x /= 2.0;
        m.b.vel.y /= 2.0;
        m.b.vel.z /= 2.0;
        m.b.vel.x -= dx / f1 * f2;
        m.b.vel.y += f2;
        m.b.vel.z -= dz / f1 * f2;
        if m.b.vel.y > 0.4f32 as f64 {
            m.b.vel.y = 0.4f32 as f64;
        }
    }
}

// ───────── 1.12.2 규칙 (s1122) — 1.8.9 경로는 위 그대로 ─────────

// 왜 ver::current() 가 아니라 따로인가: 단위 시험 몇 개(m12_tests·bossbar·hand·shield)는 srv.props.ver 만 1.12 로 두고
// 스레드 버전(ver::set_current)은 1.8.9 로 둔다. 실제 서버에선 둘이 늘 같지만(server::boot::start_inner), 하나로 합치면 그 시험들의
// 몹 규칙이 바뀐다. 합치려면 그 시험들이 ver::set_current 도 부르게 고친 뒤에.
thread_local! {
    /// 이 서버가 1.12.2 규칙인가 (mob::tick·use_entity 에서 v1122::combat::on 으로 맞춤)
    static V12: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
pub fn set_v12(on: bool) {
    V12.with(|c| c.set(on));
}
pub(crate) fn v12() -> bool {
    V12.with(|c| c.get())
}

/// 1.12 vp.cg(): floor(adh.h 방어 속성) — 기본값 + 갑옷 수정자, 속성 범위 0..30 (adh.h)
/// 기본값: 좀비 adt 2.0 (adt.java:48, 피그맨 aab·허스크도 adt), 마그마 큐브 add 크기×3 (add.java:32), 위더 abx 4.0 (abx.java:444)
fn armor12(m: &Mob) -> f32 {
    let base = match m.kind {
        Kind::Zombie | Kind::PigZombie => 2.0,
        Kind::LavaSlime => (m.slime_size() * 3) as f64,
        Kind::Wither => 4.0,
        _ => 0.0,
    } + super::m12::armor_bonus(m) + super::m16::armor_bonus(m);
    let items: i32 = m.equipment[1..].iter().flatten().map(|a| crate::items::armor_points(a.id)).sum();
    (base + items as f64).clamp(0.0, 30.0).floor() as f32
}

fn hurt_kind(src: Source) -> crate::enchant::Hurt {
    use crate::enchant::Hurt;
    match src {
        Source::OnFire | Source::InFire | Source::Lava => Hurt::Fire,
        Source::Fall => Hurt::Fall,
        Source::Explosion { .. } => Hurt::Explosion,
        Source::Arrow { .. } => Hurt::Projectile,
        Source::OutOfWorld => Hurt::Void,
        _ => Hurt::Generic,
    }
}

/// 1.12 vp.d(ur,float) 1023: (방패 b(ur) — 몹은 들지 않음) → b 갑옷 (up.a 방어·강도) → c 저항·보호 마법 → 체력.
/// 몹 갑옷 닳기 vp.i 는 빈 메서드 (vo 는 덮지 않음). 흡수(cD)는 몹 isrv 에 없어 0.
fn damage_entity12(m: &mut Mob, src: Source, amount: f32) {
    let mut amount = amount;
    // vp.b(ur,float) 990: !ur.e() 면 up.a(f, cg(), adh.i)
    if !src.unblockable() {
        amount = crate::v1122::combat::after_armor(amount, armor12(m), crate::v1122::combat::toughness(&m.equipment[1..]));
    }
    // vp.c(ur,float) 999: ur.h() 절대 피해 (굶주림 — 몹에겐 없음) 아니면 저항 (ur.m 공허 빼고)
    amount = super::effects::resist(m, matches!(src, Source::OutOfWorld), amount);
    if amount <= 0.0 {
        amount = 0.0;
    } else {
        // alm.a(aP(), ur): 몹 갑옷의 보호 마법 합 → up.a(f, k)
        let k = crate::v1122::combat::protection_epf(&m.equipment[1..], hurt_kind(src));
        if k > 0 {
            amount = crate::v1122::combat::after_magic(amount, k as f32);
        }
    }
    if amount != 0.0 {
        m.health = (m.health - amount).max(0.0);
        m.meta_dirty = true;
    }
}

/// 1.12 vp.a(vg,float,double,double) 894: 세기 0.4, 가로 /2 − 비율×세기, **땅 위일 때만** 세로 /2 + 세기 (≤ 0.4)
fn knock_back12(m: &mut Mob, dx: f64, dz: f64) {
    knock_back12_s(m, 0.4, dx, dz);
}

pub(crate) fn knock_back12_s(m: &mut Mob, s: f32, dx: f64, dz: f64) {
    if m.rng.next_double() >= m.attrs.kb_resist {
        m.b.air_borne = true;
        m.track.air_borne = true;
        let mut r = crate::jrand::JRandom::new(m.ticks as i64 ^ m.eid as i64 ^ 0x5017);
        let v = crate::v1122::combat::knockback(m.b.vel, dx, dz, s, m.b.on_ground, &mut || r.next_double());
        m.b.vel = v;
    }
}

fn set_revenge(m: &mut Mob, e: Option<i32>) {
    m.revenge = e;
    m.revenge_timer = m.ticks;
    m.revenge_seq = m.ticks;
}

thread_local! {
    /// hurt_mob_inner 가 세우는 죽인 플레이어의 약탈(21) 단계 — on_death 에서 읽고 바로 0 으로 되돌린다
    static KILLER_LOOTING: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

/// pr.a(ow) onDeath
fn on_death(m: &mut Mob, src: Source, mob_loot: bool, fx: &mut Vec<Fx>) {
    let looting = KILLER_LOOTING.with(|l| l.get());
    // wi.a(ow): 플레이어가 죽이면 명성 −2, 몬스터면 짝짓기 철 끝, 원인이 없으면 16칸 안 플레이어가 있을 때 끝
    if m.kind == Kind::Villager {
        fx.push(Fx::Village { eid: m.eid, ev: super::villager::VEvent::Died { by: src.entity() } });
    }
    // ---- raid1165 ---- bhc.a(apk) Raider.die (1.16.5 서버만)
    if crate::flat::on() && super::raid::is_raider(m.kind) {
        fx.push(Fx::Raid(super::raid::RaidFx::Died { eid: m.eid, killer: src.entity() }));
    }
    if !m.child() && mob_loot {
        let hit = m.recently_hit > 0;
        // ---- isdpack ---- 1.13+ 데이터팩 노획표 minecraft:entities/<이름> 이 있으면 dropFewItems·rareDrop 자리를 그 표로 (장비 떨굼은 그대로)
        let on_fire = m.fire > 0;
        // 팩 표가 걸린 몹일 때만 난수를 뽑는다 (내장 노획의 난수 차례를 바꾸지 않게)
        let name16 = crate::datapack::tags::entity_name16(m.kind).filter(|n| crate::datapack::loot::entity_overridden(n));
        let seed = if name16.is_some() { m.rng.next_int() as i64 } else { 0 };
        let pack = name16.and_then(|n| {
            let killer = match src {
                Source::Player { .. } => Some("minecraft:player"),
                Source::Arrow { player: true, .. } => Some("minecraft:player"),
                _ => None,
            };
            crate::datapack::loot::entity_override(n, hit, killer, looting, on_fire, seed)
        });
        match pack {
            Some(items) => {
                for it in items {
                    fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: it, vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
                }
                drop_equipment(m, hit, looting, fx);
            }
            None => {
                drop_few(m, hit, looting, fx);
                drop_equipment(m, hit, looting, fx);
                if hit && m.rng.next_float() < 0.025 + looting as f32 * 0.01 {
                    rare_drop(m, fx);
                }
            }
        }
    }
    // wa.a(ow): super.a 뒤 — 직접 엔티티가 화살(wq)이고 쏜 쪽이 플레이어면 거리 보고 snipeSkeleton
    if m.kind == Kind::Skeleton {
        if let Source::Arrow { shooter: Some(s), player: true, .. } = src {
            fx.push(Fx::Snipe { shooter: s, x: m.b.pos.x, z: m.b.pos.z });
        }
    }
    // vn.a(ow): 죽인 쪽(ow.j — 화살이면 쏜 쪽)이 스켈레톤이면 음반 (zy.cq 13 ~ zy.cB wait = 2256..2267). doMobLoot 와 무관
    if m.kind == Kind::Creeper && src.by_skeleton() {
        let id = 2256 + m.rng.next_int_n(2267 - 2256 + 1);
        drop(m, fx, id as i16, 1, 0);
    }
    // ---- isrv12b ---- 1.12 vp.a(ur) onDeath → aed.a(vg, int, ur) onKillEntity → m.b player_killed_entity (죽인 쪽이 플레이어일 때)
    if crate::v1122::blocks::on() {
        use crate::v1122::advance::{queue, Dmg, Ent, Ev, Who};
        let who = match src {
            Source::Player { eid } => Some((eid, Dmg::default())),
            Source::Arrow { shooter: Some(s), player: true, .. } => Some((s, Dmg { projectile: true, direct: Some("arrow"), ..Default::default() })),
            Source::Explosion { by: Some(e) } => Some((e, Dmg { explosion: true, ..Default::default() })),
            Source::Magic { by } => Some((by, Dmg { magic: true, ..Default::default() })),
            _ => None,
        };
        if let Some((e, d)) = who {
            queue(Who::Eid(e), Ev::Killed(Ent::mob(m), d));
        }
    }
    // ---- mods v5 5단계 ---- 죽음 훅 사건 (정의 drops 는 위 drop_few 에서 이미)
    crate::v5::ent::queue(m, crate::v5::ent::hook::DEATH, &src, 0.0);
    fx.push(Fx::Status { eid: m.eid, status: 3 });
}

fn drop(m: &Mob, fx: &mut Vec<Fx>, id: i16, count: i8, damage: i16) {
    if count <= 0 {
        return;
    }
    fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: Item::new(id, count, damage), vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
}

/// 몹별 b(boolean, int) dropFewItems
fn drop_few(m: &mut Mob, hit: bool, looting: i32, fx: &mut Vec<Fx>) {
    // ---- mods v5 5단계 ---- 정의 drops (정품 아이템만)
    if v5_drops(m, fx) {
        return;
    }
    if super::nether::drop_few(m, hit, looting, fx) || super::more2::drop_few(m, hit, looting, fx) || super::more2::horse_drop(m, looting, fx) || super::more2::rabbit_drop(m, looting, fx) || super::guardian::drop_few(m, hit, looting, fx) || super::wither::drop_few(m, hit, looting, fx) || super::more::drop_few(m, hit, looting, fx) || super::m12::drop_few(m, hit, looting, fx) || super::m16::drop_few(m) {
        return;
    }
    let burning = m.fire > 0;
    let lr = |m: &mut Mob| m.rng.next_int_n(1 + looting);
    match m.kind {
        Kind::Zombie | Kind::Creeper | Kind::Spider | Kind::CaveSpider | Kind::Slime => {
            // ps.b 기본: getDropItem 을 rand(3) (+ rand(looting+1)) 개
            let item = match m.kind {
                Kind::Zombie => Some(367),
                Kind::Creeper => Some(289),
                Kind::Spider | Kind::CaveSpider => Some(287),
                Kind::Slime if m.slime_size() == 1 => Some(341),
                _ => None,
            };
            if let Some(id) = item {
                let mut j = m.rng.next_int_n(3);
                if looting > 0 {
                    j += m.rng.next_int_n(looting + 1);
                }
                for _ in 0..j {
                    drop(m, fx, id, 1, 0);
                }
            }
            if m.kind.spider() && hit && (m.rng.next_int_n(3) == 0 || m.rng.next_int_n(1 + looting) > 0) {
                drop(m, fx, 375, 1, 0);
            }
        }
        Kind::Skeleton => {
            let wither = matches!(m.x, Extra::Skeleton { kind: crate::mob::SkeletonKind::Wither, .. });
            if wither {
                let j = m.rng.next_int_n(3 + looting) - 1;
                for _ in 0..j {
                    drop(m, fx, 263, 1, 0);
                }
            } else {
                let j = m.rng.next_int_n(3 + looting);
                for _ in 0..j {
                    drop(m, fx, 262, 1, 0);
                }
            }
            let j = m.rng.next_int_n(3 + looting);
            for _ in 0..j {
                drop(m, fx, 352, 1, 0);
            }
            // ---- isrv12 ---- 1.12 entities/stray 떨굼표 셋째 칸: 플레이어가 죽였을 때(killed_by_player) 느림 묻은 화살
            // set_count 0..1 + looting_enchant 0..1 (limit 1), set_nbt {Potion:"minecraft:slowness"}. 첫째·둘째 칸(화살·뼈 0..2 + 0..L)은 위 1.8.9 굴림 그대로 (근사)
            if hit && matches!(m.x, Extra::Skeleton { kind: crate::mob::SkeletonKind::Stray, .. }) {
                let mut n = m.rng.next_int_n(2);
                if looting > 0 {
                    n += m.rng.next_int_n(looting + 1);
                }
                let n = n.min(1);
                if n > 0 {
                    let mut it = Item::new(440, n as i8, 0);
                    let mut t = crate::nbt::Compound::new();
                    t.set("Potion", crate::nbt::Tag::Str("minecraft:slowness".into()));
                    it.tag = Some(t);
                    fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: it, vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
                }
            }
        }
        Kind::Enderman => {
            let j = m.rng.next_int_n(2 + looting);
            for _ in 0..j {
                drop(m, fx, 368, 1, 0);
            }
        }
        Kind::Pig => {
            let j = m.rng.next_int_n(3) + 1 + lr(m);
            for _ in 0..j {
                drop(m, fx, if burning { 320 } else { 319 }, 1, 0);
            }
            if matches!(&m.x, Extra::Animal(a) if a.saddle) {
                drop(m, fx, 329, 1, 0);
            }
        }
        Kind::Cow => {
            let j = m.rng.next_int_n(3) + lr(m);
            for _ in 0..j {
                drop(m, fx, 334, 1, 0);
            }
            let j = m.rng.next_int_n(3) + 1 + lr(m);
            for _ in 0..j {
                drop(m, fx, if burning { 364 } else { 363 }, 1, 0);
            }
        }
        Kind::Sheep => {
            if let Extra::Animal(a) = &m.x {
                if !a.sheared {
                    let c = a.color as i16;
                    drop(m, fx, 35, 1, c);
                }
            }
            // ---- 버전 사슬 ---- 1.7.10 wp.b(boolean, int): 깎이지 않았으면 양털 하나만 (양고기·그 난수 없음)
            if crate::ver::current() != crate::ver::SrvVer::V1_7_10 {
                let i = m.rng.next_int_n(2) + 1 + lr(m);
                for _ in 0..i {
                    drop(m, fx, if burning { 424 } else { 423 }, 1, 0);
                }
            }
        }
        Kind::Chicken => {
            let j = m.rng.next_int_n(3) + lr(m);
            for _ in 0..j {
                drop(m, fx, 288, 1, 0);
            }
            drop(m, fx, if burning { 366 } else { 365 }, 1, 0);
        }
        Kind::Wolf => {}
        _ => {}
    }
}

/// ---- mods v5 5단계 ---- 모드 몹 dropFewItems: 줄마다 chance(rand.nextFloat) → 개수 min + rand(max − min + 1), 몹 난수로
fn v5_drops(m: &mut Mob, fx: &mut Vec<Fx>) -> bool {
    let Extra::V5(v) = &m.x else { return false };
    let drops = v.def.drops.clone();
    for d in &drops {
        if d.chance < 1.0 && m.rng.next_float() >= d.chance {
            continue;
        }
        let n = if d.max > d.min { d.min as i32 + m.rng.next_int_n((d.max - d.min) as i32 + 1) } else { d.min as i32 };
        // 정품 이름 또는 v5 블록·아이템 이름 (block::item_by_name 이 둘 다 찾는다). 모드가 빠진 자리표시 아이템은 안 떨굼
        if crate::v5::item::with(|s| s.num(&d.item)).is_some_and(|n| crate::v5::item::def(n as i32).is_none_or(|x| x.missing)) {
            continue;
        }
        let Some(row) = crate::block::item_by_name(&d.item) else { continue };
        drop(m, fx, row.id as i16, n as i8, d.meta);
    }
    true
}

/// 몹별 bq addRandomDrop
fn rare_drop(m: &mut Mob, fx: &mut Vec<Fx>) {
    if super::guardian::rare_drop(m, fx) || super::wither::rare_drop(m, fx) {
        return;
    }
    match m.kind {
        Kind::Zombie => {
            let id = match m.rng.next_int_n(3) {
                0 => 265,
                1 => 391,
                _ => 392,
            };
            drop(m, fx, id, 1, 0);
        }
        Kind::Skeleton if matches!(m.x, Extra::Skeleton { kind: crate::mob::SkeletonKind::Wither, .. }) => drop(m, fx, 397, 1, 1),
        _ => {
            if let Some(id) = super::nether::rare_drop(m) {
                drop(m, fx, id, 1, 0);
            }
        }
    }
}

/// ps.a(boolean, int) dropEquipment
fn drop_equipment(m: &mut Mob, hit: bool, looting: i32, fx: &mut Vec<Fx>) {
    for j in 0..5 {
        let Some(mut it) = m.equipment[j].clone() else { continue };
        let chance = m.drop_chances[j];
        let always = chance > 1.0;
        if (hit || always) && m.rng.next_float() - looting as f32 * 0.01 < chance {
            let max = crate::block::item(it.id as i32).map(|r| r.max_damage).unwrap_or(0);
            if !always && max > 0 {
                let k = (max - 25).max(1);
                let r = m.rng.next_int_n(k) + 1;
                let mut l = max - m.rng.next_int_n(r);
                if l > k {
                    l = k;
                }
                if l < 1 {
                    l = 1;
                }
                it.damage = l as i16;
            }
            fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: it, vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
        }
    }
}

/// ps.b(wn) getExperiencePoints
fn xp_points(m: &mut Mob, world_rng: &mut JRand) -> i32 {
    // tn.b(wn): 기수 닭은 10
    let jockey = (m.kind == Kind::Chicken && matches!(&m.x, Extra::Animal(a) if a.jockey)).then_some(10);
    // ---- mods v5 5단계 ---- 정의 xp (ps.b_ experienceValue)
    let v5_xp = if let Extra::V5(v) = &m.x { Some(v.def.xp) } else { None };
    let base = match v5_xp.or(jockey).or_else(|| super::more2::xp(m)).or_else(|| super::nether::xp_base(m)).or_else(|| super::guardian::xp(m)).or_else(|| super::wither::xp(m)).or_else(|| super::m12::xp(m)).or_else(|| super::m16::xp(m)).or_else(|| super::more::xp_base(m, world_rng)) {
        Some(b) => b,
        None => match m.kind {
            k if k.animal() => 1 + world_rng.next_int_n(3),
            Kind::Slime | Kind::LavaSlime => m.slime_size(),
            _ => 5,
        },
    };
    let mut i = base;
    if base > 0 {
        for k in 0..5 {
            if m.equipment[k].is_some() && m.drop_chances[k] <= 1.0 {
                i += 1 + m.rng.next_int_n(3);
            }
        }
    }
    i
}

/// pp.a(int) getXPSplit
pub fn xp_split(v: i32) -> i32 {
    for t in [2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3] {
        if v >= t {
            return t;
        }
    }
    1
}

// ───────── 한 틱 ─────────

pub fn tick_mobs(srv: &mut Server) {
    let ents = snapshot(srv);
    super::more::snapshot_players(srv);
    let mut list = std::mem::take(&mut srv.mobs.list);
    let mut fx: Vec<Fx> = Vec::new();
    let mut world_rng = srv.mobs.rng.take().unwrap_or_else(|| JRand::new(crate::level::now_ms()));
    {
        let c = ctx(srv, &ents);
        let peaceful = c.difficulty == 0;
        for m in list.iter_mut() {
            if m.removed {
                continue;
            }
            tick_one(m, &c, peaceful, &mut world_rng, &mut fx);
            // ps.t_: super.t_() 뒤 ca() (끈)
            crate::lead::tick(m, &c, &mut fx);
        }
    }
    srv.mobs.rng = Some(world_rng);
    let died = list.iter().filter(|m| m.removed && m.health <= 0.0).count();
    srv.mobs.stats.died += died as u64;
    list.append(&mut srv.mobs.list);
    srv.mobs.list = list;
    apply(srv, fx);
}

/// qm EntityBodyHelper.a updateRenderAngles
fn body_helper(m: &mut Mob) {
    let bound = |a: f32, b: f32, max: f32| {
        let mut f = wrap180(a - b);
        f = f.clamp(-max, max);
        a - f
    };
    let (dx, dz) = (m.b.pos.x - m.b.prev.x, m.b.pos.z - m.b.prev.z);
    if dx * dx + dz * dz > 2.500000277905201E-7 {
        m.body_yaw = m.yaw;
        m.head_yaw = bound(m.body_yaw, m.head_yaw, 75.0);
        m.prev_head = m.head_yaw;
        m.body_ticks = 0;
    } else {
        let mut f = 75.0f32;
        if (m.head_yaw - m.prev_head).abs() > 15.0 {
            m.body_ticks = 0;
            m.prev_head = m.head_yaw;
        } else {
            m.body_ticks += 1;
            if m.body_ticks > 10 {
                f = (1.0 - (m.body_ticks - 10) as f32 / 10.0).max(0.0) * 75.0;
            }
        }
        m.body_yaw = bound(m.head_yaw, m.body_yaw, f);
    }
}

/// pk.aj isEntityInsideOpaqueBlock
fn inside_opaque(m: &Mob, c: &Ctx) -> bool {
    let t = table();
    for i in 0..8 {
        let d0 = m.b.pos.x + ((((i >> 0) % 2) as f32 - 0.5) * m.b.width * 0.8) as f64;
        let d1 = m.b.pos.y + ((((i >> 1) % 2) as f32 - 0.5) * 0.1) as f64;
        let d2 = m.b.pos.z + ((((i >> 2) % 2) as f32 - 0.5) * m.b.width * 0.8) as f64;
        let raw = c.block(floor(d0), floor(d1 + m.eye_height() as f64), floor(d2));
        let info = t.info(raw);
        if info.mblocks && info.full {
            return true;
        }
    }
    false
}

/// pk.a(arm.h) isInsideOfMaterial(water): 눈 높이가 물 높이 아래
pub fn eyes_in_water(m: &Mob, c: &Ctx) -> bool {
    let d0 = m.b.pos.y + m.eye_height() as f64;
    let (x, y, z) = (floor(m.b.pos.x), floor(d0), floor(m.b.pos.z));
    let raw = c.block(x, y, z);
    if !matches!(raw >> 4, 8 | 9) {
        return false;
    }
    let meta = (raw & 15) as i32;
    let pct = if meta >= 8 { 0.0 } else { (meta + 1) as f32 / 9.0 };
    let f = pct - 0.11111111;
    let f1 = (y + 1) as f32 - f;
    d0 < f1 as f64
}

/// pk.e(int) setFire: 초 × 20, 화염 보호(acr.a(pk, int): 장비 가운데 가장 높은 단계 × 0.15 만큼 덜) 다음 더 길 때만
pub fn set_fire(m: &mut Mob, secs: i32) {
    let mut i = secs * 20;
    let lvl = m.equipment.iter().map(|e| crate::enchant::level(e.as_ref(), crate::enchant::FIRE_PROTECTION)).max().unwrap_or(0);
    if lvl > 0 {
        i -= (i as f32 * (lvl as f32 * 0.15)).floor() as i32;
    }
    if m.fire < i {
        m.fire = i;
    }
}

pub(crate) fn self_damage(m: &mut Mob, src: Source, amount: f32, c: &Ctx, fx: &mut Vec<Fx>) {
    attack_from(m, src, amount, None, c.mob_loot, fx);
    pending_teleport(m, c, fx);
    pending_reinforce(m, c, fx);
}

pub(crate) fn tick_one(m: &mut Mob, c: &Ctx, peaceful: bool, world_rng: &mut JRand, fx: &mut Vec<Fx>) {
    m.ticks += 1;
    m.b.prev = m.b.pos;
    m.seen.clear();
    m.b.fire_log = 0;
    m.b.fire_moves = 0;
    let was_climb = m.b.collided_h;
    // we.t_: 치료 중인 좀비 주민 (super.t_ 앞)
    if m.kind == Kind::Zombie && super::cure::tick(m, &|x, y, z| c.block(x, y, z)) {
        fx.push(Fx::Cure { eid: m.eid });
    }
    // EntityMob / 슬라임 t_: 평화로움이면 사라짐
    if peaceful && (m.kind.is_monster() || m.kind.slimy() && m.slime_size() > 0 || m.kind == Kind::Ghast) {
        m.removed = true;
        return;
    }
    // vn.t_: 퓨즈
    if m.kind == Kind::Creeper && m.alive() {
        creeper_fuse(m, c, fx);
        if m.removed {
            return;
        }
    }
    // ── pk.K onEntityUpdate ──
    m.b.handle_water_movement(c.w);
    if m.b.in_water {
        m.fire = 0;
    }
    // pk.K: 불에 안 타는 몹 (ab isImmuneToFire) 은 불 시간 4씩 줄고 피해 없음
    let immune = super::nether::fire_immune(m) || super::wither::fire_immune(m.kind) || super::m12::fire_immune(m.kind) || super::m16::fire_immune(m.kind) || matches!(&m.x, Extra::V5(v) if v.def.fire_immune);
    if m.fire > 0 {
        if immune {
            m.fire = (m.fire - 4).max(0);
        } else {
            if m.fire % 20 == 0 {
                self_damage(m, Source::OnFire, 1.0, c, fx);
            }
            m.fire -= 1;
        }
    }
    if m.b.in_lava(c.w) {
        // pk.X setOnFireFromLava: 불에 안 타면 아무것도 안 함
        if !immune {
            self_damage(m, Source::Lava, 4.0, c, fx);
            set_fire(m, 15);
        }
        m.b.fall_distance *= 0.5;
    }
    if m.b.pos.y < -64.0 {
        self_damage(m, Source::OutOfWorld, 4.0, c, fx);
        m.removed = true;
    }
    // pk.K: if (!o.D) b(0, i > 0) — 틱 밖에서 붙은 불(불 화살·화염 속성·번개·불 블록)도 여기서 깃발로 나간다
    if m.fire_flag != (m.fire > 0) {
        m.fire_flag = m.fire > 0;
        m.meta_dirty = true;
    }
    // ---- mods v7 몸 ---- 물리 끈 모드 몹(FREEZE): 벽 끼임·이동(pr.m 의 moveEntityWithHeading·밀기·낙하) 없음 — RTM EntityTrainBase 의 빈 moveEntity
    let frozen = crate::v7::frozen_mob(m);
    // ── pr.K ──
    if m.alive() && !frozen && inside_opaque(m, c) {
        self_damage(m, Source::InWall, 1.0, c, fx);
    }
    if super::more::water_mob_air(m, c, fx) || super::m16::water_air(m, c, fx) {
        // 오징어: tz.K
    } else if m.alive() && eyes_in_water(m, c) {
        m.air -= 1;
        if m.air == -20 {
            m.air = 0;
            self_damage(m, Source::Drown, 2.0, c, fx);
        }
        m.fire = 0;
        m.meta_dirty = true;
    } else if crate::flat::on() {
        // ---- sp1165b ---- 1.16 aqm.aG baseTick: 공기 < 최대면 l(공기) increaseAirSupply = min(공기 + 4, 최대) (1.8 은 바로 300)
        if m.air < 300 {
            m.air = (m.air + 4).min(300);
            m.meta_dirty = true;
        }
    } else if m.air != 300 {
        m.air = 300;
        m.meta_dirty = true;
    }
    if m.hurt_time > 0 {
        m.hurt_time -= 1;
    }
    if m.hurt_resist > 0 {
        m.hurt_resist -= 1;
    }
    if m.health <= 0.0 {
        // pr.aZ onDeathUpdate
        m.death_time += 1;
        if m.death_time == 20 {
            if m.recently_hit > 0 && !m.child() && c.mob_loot {
                let mut i = xp_points(m, world_rng);
                while i > 0 {
                    let j = xp_split(i);
                    i -= j;
                    fx.push(Fx::Xp { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, amount: j });
                }
            }
            if m.kind.slimy() {
                slime_split(m, world_rng, fx);
            }
            m.removed = true;
            return;
        }
    }
    if m.recently_hit > 0 {
        m.recently_hit -= 1;
    } else {
        m.attacking_player = None;
    }
    if let Some(r) = m.revenge {
        if !c.ent(r).is_some_and(|e| e.alive) || m.ticks - m.revenge_timer > 100 {
            set_revenge(m, None);
        }
    }
    // pr.bi updatePotionEffects (pr.K 끝)
    if m.alive() {
        for a in super::effects::tick(m) {
            match a {
                super::effects::Act::Heal(n) => heal(m, n),
                super::effects::Act::Hurt(src, n) => self_damage(m, src, n, c, fx),
            }
        }
    }
    if m.effects_dirty {
        m.effects_dirty = false;
        m.meta_dirty = true;
    }
    // ps.K: 우는 소리
    if m.alive() {
        let ls = m.living_sound;
        m.living_sound += 1;
        if m.rng.next_int_n(1000) < ls {
            // ---- mods v5 5단계 ---- 정의 talk_interval
            m.living_sound = -(if let Extra::V5(v) = &m.x { v.def.talk } else { m.kind.talk_interval() });
            if let Some(s) = living_sound(m) {
                let (v, p) = sound_vp(m);
                fx.push(Fx::Sound { name: s, x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: v, pitch: p });
            }
        }
    }
    // pr.t_: 꽂힌 화살 수 (메타 9) 는 20×(30−개수) 틱마다 하나씩 빠진다
    if m.arrows > 0 {
        if m.arrow_timer <= 0 {
            m.arrow_timer = 20 * (30 - m.arrows);
        }
        m.arrow_timer -= 1;
        if m.arrow_timer <= 0 {
            m.arrows -= 1;
            m.meta_dirty = true;
        }
    }
    // ── 몹별 m() 앞부분 ──
    if m.alive() {
        pre_living(m, c, fx);
        super::nether::pre_living(m);
        super::guardian::pre_living(m, c, fx);
        super::wither::pre_living(m, c, fx);
        super::m12::pre_living(m, c, fx);
        super::m16::pre_living(m, c, fx);
        // ---- raid1165 ---- bhc.k Raider.aiStep 앞부분
        super::raid::raider_step(m, c, fx);
    }
    // ── pr.m onLivingUpdate ──
    if frozen {
        m.b.vel = DVec3::new(0.0, 0.0, 0.0);
        m.b.fall_distance = 0.0;
    } else {
        on_living_update(m, c, fx);
    }
    // pk.d moveEntity 끝의 불·용암 닿음 (이동 안에서 기록한 것을 순서대로)
    fire_contacts(m, c, immune, fx);
    // ── 몹별 m() 뒷부분 ──
    if m.alive() {
        super::more2::witch_living(m, c, fx);
        super::more2::horse_tame_tick(m, fx);
        post_living(m, c, world_rng, fx);
        super::more::post_living(m, c, fx);
        super::more::wolf_living(m);
    }
    // pr.t_ 의 몸 돌리기 → ps.h → qm
    body_helper(m);
    // wb.d(wn) onCollideWithPlayer: 플레이어 상자 + (1, 0.5, 1) 와 겹치면 (플레이어 틱의 collideWithPlayer) 크기 > 1 이면 때림
    if let (true, Some(dmg)) = (m.kind.slimy() && m.alive(), super::nether::magma::attack(m)) {
        let size = m.slime_size();
        let players: Vec<Ent> = c.ents.iter().filter(|e| e.player && e.alive && !e.invulnerable && e.bb.grow(1.0, 0.5, 1.0).intersects(&m.b.bb)).cloned().collect();
        for p in players {
            let r = 0.6 * size as f64;
            if m.can_see(c, &p) && dist_sq(m.b.pos, p.pos) < r * r {
                // 맞았을 때 "mob.attack" 소리는 mob_attack 이 낸다
                fx.push(Fx::Attack { by: m.eid, target: p.eid, damage: dmg, knock: 0, fire: 0 });
            }
        }
    }
    // 소리 (슬라임 뛰기)
    for (s, v, p) in std::mem::take(&mut m.pending_sounds) {
        fx.push(Fx::Sound { name: s, x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: v, pitch: p });
    }
    super::more::after_tick(m);
    if m.kind.spider() && was_climb != m.b.collided_h {
        // wc.t_: 옆이 막혔는지 (16 번 깃발, collided_h 로 쓴다) 가 바뀌면 메타데이터
        m.meta_dirty = true;
    }
}

/// pk.d moveEntity 끝 (몹 X fireResistance = 1):
/// ```text
/// boolean wet = U();
/// if (o.e(aR().d(0.001))) { f(1); if (!wet) { i++; if (i == 0) e(8); } } else if (i <= 0) i = -X;
/// if (wet && i > 0) { a("random.fizz", 0.7, 1.6 + (V.nextFloat() - V.nextFloat()) * 0.4); i = -X; }
/// ```
/// f(int) dealFireDamage 은 ab(불에 안 탐) 이면 피해 없음. e(8) 은 ab 이어도 불 시간을 준다 (pk.K 가 4 씩 깎음)
fn fire_contacts(m: &mut Mob, c: &Ctx, immune: bool, fx: &mut Vec<Fx>) {
    let (log, n) = (m.b.fire_log, m.b.fire_moves);
    for k in 0..n {
        let wet = mob_wet(m, c);
        if log & (1 << k) != 0 {
            if !immune {
                self_damage(m, Source::InFire, 1.0, c, fx);
            }
            if !wet {
                m.fire += 1;
                if m.fire == 0 {
                    set_fire(m, 8);
                }
            }
        } else if m.fire <= 0 {
            m.fire = -1;
        }
        if wet && m.fire > 0 {
            let pitch = 1.6 + (m.rng.next_float() - m.rng.next_float()) * 0.4;
            fx.push(Fx::Sound { name: "random.fizz", x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: 0.7, pitch });
            m.fire = -1;
        }
    }
}

/// pk.U isWet: 물 속 || 발 칸·머리 칸(t + K 높이)에 비 (adm.C isRainingAt). 비 판정은 하늘이 보이고 바이옴이 비 오는 곳 —
/// 눈 내리는 높이(can_snow_at)·강수 높이 비교는 빠짐 (미확인 근사, more.rs 눈 골렘과 같은 방식)
fn mob_wet(m: &Mob, c: &Ctx) -> bool {
    if m.b.in_water {
        return true;
    }
    if !c.raining {
        return false;
    }
    let (x, z) = (floor(m.b.pos.x), floor(m.b.pos.z));
    let biome_rain = {
        let b = c.w.chunks.get(&(x >> 4, z >> 4)).map(|ch| ch.biome(x & 15, z & 15)).unwrap_or(0xFF);
        b != 0xFF && crate::fishing::biome_can_rain(b)
    };
    biome_rain && (c.can_see_sky(x, floor(m.b.pos.y), z) || c.can_see_sky(x, floor(m.b.pos.y + m.b.height as f64), z))
}

fn living_sound(m: &mut Mob) -> Option<&'static str> {
    // ---- mods v5 5단계 ---- 정의 living_sound (빈 문자열 = 없음)
    if let Extra::V5(v) = &m.x {
        return Some(v.def.living_sound).filter(|s| !s.is_empty());
    }
    // ---- isrv12b ---- 아기 북극곰·닫힌 셜커
    if let Some(s) = super::m12::living_sound(m) {
        return s;
    }
    // ---- mob1165 ---- 물속 돌고래·드라운드, 화난 호글린 …
    if let Some(s) = super::m16::living_sound(m) {
        return s;
    }
    // 말: tp.z() 가 입을 벌리고 1/10 로 일어선다
    if m.kind == Kind::Horse {
        super::more2::horse_on_living(m);
    }
    // 마녀·오셀롯은 종류별 (more2)
    if matches!(m.kind, Kind::Witch | Kind::Ocelot) {
        return super::more2::living_sound(m);
    }
    if m.kind == Kind::Guardian {
        return super::guardian::living_sound(m);
    }
    // tk.z: 매달린 박쥐는 3/4 로 조용
    if let Extra::More(super::more::MoreExtra::Bat { hanging: true, .. }) = m.x {
        if m.rng.next_int_n(4) != 0 {
            return None;
        }
    }
    match &m.x {
        Extra::Enderman { screaming: true, .. } => Some("mob.endermen.scream"),
        Extra::Animal(a) if m.kind == Kind::Wolf => {
            // ua.z: 화남 → 으르렁, 1/3 로 (길들고 체력 < 10 이면 낑낑, 아니면 헐떡), 나머지 짖기
            if a.angry {
                Some("mob.wolf.growl")
            } else {
                let low = a.tamed && m.health < 10.0;
                if m.rng.next_int_n(3) == 0 {
                    Some(if low { "mob.wolf.whine" } else { "mob.wolf.panting" })
                } else {
                    Some("mob.wolf.bark")
                }
            }
        }
        // ---- isrv12 ---- adb.F() qf.cY · ado.F() qf.hR (1.12 이름 그대로 — 와이어가 그대로 넘김)
        Extra::Zombie { kind: crate::mob::ZombieKind::Husk, .. } => Some("entity.husk.ambient"),
        Extra::Skeleton { kind: crate::mob::SkeletonKind::Stray, .. } => Some("entity.stray.ambient"),
        _ => m.kind.living_sound(),
    }
}

/// ---- isrv12 ---- 1.12 허스크·스트레이의 아픔/죽음 소리 (adb.d(ur)·cf() / ado.d(ur)·cf())
fn variant_sound(m: &Mob, death: bool) -> Option<&'static str> {
    match (&m.x, death) {
        (Extra::Zombie { kind: crate::mob::ZombieKind::Husk, .. }, false) => Some("entity.husk.hurt"),
        (Extra::Zombie { kind: crate::mob::ZombieKind::Husk, .. }, true) => Some("entity.husk.death"),
        (Extra::Skeleton { kind: crate::mob::SkeletonKind::Stray, .. }, false) => Some("entity.stray.hurt"),
        (Extra::Skeleton { kind: crate::mob::SkeletonKind::Stray, .. }, true) => Some("entity.stray.death"),
        _ => None,
    }
}

/// vn.t_ 앞부분: 불붙음 → 상태 1, 퓨즈 차면 터짐
fn creeper_fuse(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    let Extra::Creeper { state, ignited, powered, since_ignited, last_since, fuse, radius } = &mut m.x else { return };
    *last_since = *since_ignited;
    if *ignited && *state != 1 {
        *state = 1;
        m.meta_dirty = true;
    }
    let i = *state as i32;
    if i > 0 && *since_ignited == 0 {
        fx.push(Fx::Sound { name: "creeper.primed", x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: 1.0, pitch: 0.5 });
    }
    *since_ignited += i;
    if *since_ignited < 0 {
        *since_ignited = 0;
    }
    if *since_ignited >= *fuse {
        *since_ignited = *fuse;
        let f = if *powered { 2.0 } else { 1.0 };
        fx.push(Fx::Explode { by: m.eid, x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, power: *radius as f32 * f, grief: c.griefing });
        m.removed = true;
    }
}

/// we.m / wa.m (햇빛 타기), vv.m (밝으면 entityAge +2), vo.E (물·햇빛 순간이동)
fn pre_living(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    // 말 깃발 타이머(bC·bD)와 건초 먹기(tp.t_/m())
    super::more2::horse_tick(m, c);
    let burnable = match &m.x {
        // adb.p() 거짓: 허스크는 햇빛에 안 탄다
        Extra::Zombie { child, kind, .. } => !*child && *kind != super::ZombieKind::Husk,
        Extra::Skeleton { kind, .. } => *kind != super::SkeletonKind::Wither,
        _ => false,
    };
    if burnable && c.daytime() {
        let f = m.light_brightness(c);
        let (x, y, z) = (floor(m.b.pos.x), m.b.pos.y.round() as i32, floor(m.b.pos.z));
        if f > 0.5 && m.rng.next_float() * 30.0 < (f - 0.4) * 2.0 && c.can_see_sky(x, y, z) {
            let mut burn = true;
            if let Some(h) = &mut m.equipment[4] {
                let max = crate::block::item(h.id as i32).map(|r| r.max_damage).unwrap_or(0);
                if max > 0 {
                    h.damage += m.rng.next_int_n(2) as i16;
                    if h.damage as i32 >= max {
                        m.equipment[4] = None;
                        fx.push(Fx::Sound { name: "random.break", x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: 0.8, pitch: 0.8 + m.rng.next_float() * 0.4 });
                    }
                }
                burn = false;
            }
            if burn {
                set_fire(m, 8);
            }
        }
    }
    if m.kind.is_monster() {
        // vv.m: bx() 팔 휘두르기 후 밝기 > 0.5 면 entityAge += 2
        if m.light_brightness(c) > 0.5 {
            m.entity_age += 2;
        }
    }
}

/// tn.m (닭 느린 낙하·알), ph.m (나이), tm.m (사랑), vo.E
fn post_living(m: &mut Mob, c: &Ctx, world_rng: &mut JRand, fx: &mut Vec<Fx>) {
    let _ = world_rng;
    if m.kind == Kind::Chicken {
        if !m.b.on_ground && m.b.vel.y < 0.0 {
            m.b.vel.y *= 0.6;
        }
        let child = m.child();
        if let Extra::Animal(a) = &mut m.x {
            a.egg_time -= 1;
            // tn.m: !j_() 아기 아님 && !cl() 기수 닭 아님
            if !child && !a.jockey && a.egg_time <= 0 {
                let p = (m.rng.next_float() - m.rng.next_float()) * 0.2 + 1.0;
                fx.push(Fx::Sound { name: "mob.chicken.plop", x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: 1.0, pitch: p });
                fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: Item::new(344, 1, 0), vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
                if let Extra::Animal(a) = &mut m.x {
                    a.egg_time = m.rng.next_int_n(6000) + 6000;
                }
            }
        }
    }
    if m.kind == Kind::Villager {
        super::villager::tick_age(m);
    }
    if let Extra::Animal(a) = &mut m.x {
        // ph.m: 나이 (부호가 바뀌면 크기·메타데이터)
        let before = a.age;
        if a.age < 0 {
            a.age += 1;
        } else if a.age > 0 {
            a.age -= 1;
        }
        // tm.m: 나이가 0 이 아니면 사랑 끝, 사랑 틱 줄이기
        if a.age != 0 {
            a.in_love = 0;
        }
        if a.in_love > 0 {
            a.in_love -= 1;
        }
        let changed = (before < 0) != (a.age < 0);
        if changed {
            m.refresh_size();
            m.meta_dirty = true;
        }
    }
    if m.kind == Kind::Enderman {
        // vo.E: 물에 젖으면 피해 1, 낮에 하늘 보이고 밝으면 순간이동
        if m.b.in_water || c.raining && c.can_see_sky(floor(m.b.pos.x), floor(m.b.pos.y), floor(m.b.pos.z)) {
            self_damage(m, Source::Drown, 1.0, c, fx);
        }
        // co() && !bm && 1/100 → 소리 멈춤
        if let Extra::Enderman { screaming: true, bm: false, .. } = &m.x {
            if m.rng.next_int_n(100) == 0 {
                if let Extra::Enderman { screaming, .. } = &mut m.x {
                    *screaming = false;
                }
                m.meta_dirty = true;
            }
        }
        if c.daytime() {
            let f = m.light_brightness(c);
            if f > 0.5 && c.can_see_sky(floor(m.b.pos.x), floor(m.b.pos.y), floor(m.b.pos.z)) && m.rng.next_float() * 30.0 < (f - 0.4) * 2.0 {
                m.attack_target = None;
                if let Extra::Enderman { screaming, bm, .. } = &mut m.x {
                    *bm = false;
                    if *screaming {
                        *screaming = false;
                        m.meta_dirty = true;
                    }
                }
                teleport_random(m, c, fx);
            }
        }
    }
}

/// vo.n teleportRandomly → vo.k teleportTo
pub(crate) fn teleport_random(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) -> bool {
    let x = m.b.pos.x + (m.rng.next_double() - 0.5) * 64.0;
    let y = m.b.pos.y + (m.rng.next_int_n(64) - 32) as f64;
    let z = m.b.pos.z + (m.rng.next_double() - 0.5) * 64.0;
    teleport_to(m, c, x, y, z, fx)
}

/// vo.k(double, double, double) teleportTo
pub(crate) fn teleport_to(m: &mut Mob, c: &Ctx, x: f64, y: f64, z: f64, fx: &mut Vec<Fx>) -> bool {
    let old = m.b.pos;
    let mut ny = y;
    let mut ok = false;
    if c.w.is_loaded(floor(x) >> 4, floor(z) >> 4) {
        let t = table();
        let (bx, bz) = (floor(x), floor(z));
        let mut by = floor(ny);
        let mut found = false;
        while !found && by > 0 {
            if t.info(c.block(bx, by - 1, bz)).mblocks {
                found = true;
            } else {
                ny -= 1.0;
                by -= 1;
            }
        }
        if found {
            m.b.set_position(x, ny, z);
            let mut boxes = Vec::new();
            super::blocks::colliding_boxes(c.w, &m.b.bb, &mut boxes);
            if boxes.is_empty() && !super::phys::any_liquid(c.w, &m.b.bb) {
                ok = true;
            }
        }
    }
    if !ok {
        m.b.set_position(old.x, old.y, old.z);
        return false;
    }
    // 입자 128 개 (서버에서는 보내지 않지만 난수는 똑같이 먹는다: nextFloat 셋 + nextDouble 셋)
    for _ in 0..128 {
        for _ in 0..3 {
            m.rng.next_float();
        }
        for _ in 0..3 {
            m.rng.next_double();
        }
    }
    // 정품은 이 순간이동을 다음 추적 때 S18 로 보낸다 (8 칸 넘게 움직였으니)
    fx.push(Fx::Sound { name: "mob.endermen.portal", x: old.x, y: old.y, z: old.z, vol: 1.0, pitch: 1.0 });
    fx.push(Fx::Sound { name: "mob.endermen.portal", x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: 1.0, pitch: 1.0 });
    true
}

/// pr.m onLivingUpdate (AI → 점프 → 이동 → 밀기) + 낙하 피해
fn on_living_update(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    if m.jump_ticks > 0 {
        m.jump_ticks -= 1;
    }
    // pr.m: bh(위치 보간) 은 서버에서 늘 0 → `else if (!this.bM())` — ps.bM() = super.bM() && !ce()(NoAI) 이면 속도 ×0.98
    if m.no_ai {
        m.b.vel.x *= 0.98;
        m.b.vel.y *= 0.98;
        m.b.vel.z *= 0.98;
    }
    // ---- ai165 ---- 1.16 aqm.aiStep 은 0.003 아래를 버린다 (1.8 pr.m 은 0.005) — 1.16 접속(flat)만. 드라운드 물속 걸음(틱당 0.0035)이 지워지던 것
    let eps = if crate::flat::on() { 0.003 } else { 0.005 };
    if m.b.vel.x.abs() < eps {
        m.b.vel.x = 0.0;
    }
    if m.b.vel.y.abs() < eps {
        m.b.vel.y = 0.0;
    }
    if m.b.vel.z.abs() < eps {
        m.b.vel.z = 0.0;
    }
    if m.health <= 0.0 {
        m.jumping = false;
        m.move_strafe = 0.0;
        m.move_forward = 0.0;
    } else if !m.no_ai {
        update_ai(m, c, fx);
    }
    if m.jumping {
        let lava = !m.b.in_water && m.b.in_lava(c.w);
        if let (true, Some(v)) = (lava, super::nether::magma::lava_jump(m)) {
            // vu.bH handleJumpLava
            m.b.vel.y = v;
            m.b.air_borne = true;
        } else if m.b.in_water || lava {
            m.b.vel.y += 0.03999999910593033;
        } else if m.b.on_ground && m.jump_ticks == 0 {
            // pr.bF jump (슬라임 wb.bF: 0.42 + 크기×0.1)
            m.b.vel.y = if m.kind.slimy() { (0.42f32 + m.slime_size() as f32 * 0.1) as f64 } else { 0.41999998688697815 };
            m.b.air_borne = true;
            m.track.air_borne = true;
            m.jump_ticks = 10;
        }
    } else {
        m.jump_ticks = 0;
    }
    m.move_strafe *= 0.98;
    m.move_forward *= 0.98;
    m.b.landed = 0.0;
    let (yaw, s, f, sp) = (m.yaw, m.move_strafe, m.move_forward, m.ai_speed);
    if !super::more2::custom_move(m, c) && !super::more::custom_move(m, c) && !super::nether::custom_move(m, c) && !super::guardian::custom_move(m, c) && !super::wither::custom_move(m, c) && !super::m12::custom_move(m, c) && !super::m16::custom_move(m, c) {
        // pr.g(float, float) moveEntityWithHeading: 통째로 `if (this.bM())` 안 — NoAI(ps.ce) 면 움직이지 않는다 (넉백 속도도 그대로 남음)
        if !m.no_ai {
            m.b.levitation = if crate::ver::current().v19() { super::effects::amp(m, 25).unwrap_or(-1) } else { -1 };
            m.b.move_with_heading(c.w, yaw, s, f, sp, 0.02);
        }
    }
    // pk.d 끝: s_() 이고 안 탔고 땅이면 floor(y − 0.2) 칸 블록을 밟는다 (afh.a(adm, cj, pk) — 몹에서 무언가 하는 건 aja 레드스톤 광석뿐).
    // s_() 거짓: tk 박쥐·tx 오징어·vz 좀벌레·vt 가디언
    if m.b.on_ground && m.riding.is_none() && !matches!(m.kind, Kind::Bat | Kind::Squid | Kind::Silverfish | Kind::Guardian) {
        let (wx, wy, wz) = (floor(m.b.pos.x), floor(m.b.pos.y - 0.2f32 as f64), floor(m.b.pos.z));
        if matches!(c.block(wx, wy, wz) >> 4, 73 | 74) {
            fx.push(Fx::RedstoneOre { x: wx, y: wy, z: wz });
        }
    }
    if m.kind.spider() {
        // wc.aA setInWeb: 거미는 거미줄에 안 걸린다
        m.b.in_web = false;
    }
    // 낙하 피해 (pk.a(double, boolean, afh, cj) → afh.a(adm, cj, pk, float) onFallenUpon → pr.e(float, float) fall)
    // tt.e(float, float): 탄 플레이어 flyPig (낙하 거리 > 5)
    if m.b.landed > 0.0 {
        super::pig::on_fall(m, m.b.landed, c, fx);
    }
    if m.b.landed > 0.0 && m.kind != Kind::Chicken && !super::more::no_fall(m.kind) && !super::nether::no_fall(m.kind) && !super::wither::no_fall(m.kind) && !super::m12::no_fall(m.kind) && !super::m16::no_fall(m.kind) {
        let dist = m.b.landed;
        let below = c.block(floor(m.b.pos.x), floor(m.b.pos.y - 0.2f32 as f64), floor(m.b.pos.z)) >> 4;
        let mult = match below {
            170 => 0.2,
            165 => 0.0,
            _ => 1.0,
        };
        let i = ((dist - 3.0) * mult).ceil() as i32;
        if i > 0 {
            let s = if i > 4 { "game.hostile.hurt.fall.big" } else { "game.hostile.hurt.fall.small" };
            fx.push(Fx::Sound { name: s, x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: 1.0, pitch: 1.0 });
            self_damage(m, Source::Fall, i as f32, c, fx);
        }
    }
    // pr.bL collideWithNearbyEntities (양쪽 틱에서 한 번씩 → 한 틱에 두 번 밀림)
    // ---- isrv12c ---- 1.12 vp.cB: 상자는 bw() 그대로 (0.2 안 늘림) · maxEntityCramming: 닿은 수 > 규칙−1 이고 S.nextInt(4)==0 이면
    // 타지 않은 것(aS) 수가 규칙−1 넘을 때 ur.g cramming 6 (갑옷 무시 k() — isrv 는 InWall 원인으로, 죽음 글은 미확인). 탄 것 세기는 isrv Ent 에 없어 전부 셈 (근사)
    let v12 = crate::ver::current().v19();
    let bb = if v12 { m.b.bb } else { m.b.bb.grow(0.2f32 as f64, 0.0, 0.2f32 as f64) };
    if v12 && c.cramming > 0 && m.kind != Kind::Bat {
        let n = c.ents.iter().filter(|e| e.eid != m.eid && e.alive && bb.intersects(&e.bb) && !crate::v7::no_push(e.eid)).count() as i32;
        if n > c.cramming - 1 && m.rng.next_int_n(4) == 0 && n > c.cramming - 1 {
            self_damage(m, Source::InWall, 6.0, c, fx);
        }
    }
    // tk.bL: 박쥐는 밀지도 않는다
    for e in c.ents.iter().filter(|_| m.kind != Kind::Bat) {
        if e.eid == m.eid || !e.alive || !bb.intersects(&e.bb) || crate::v7::no_push(e.eid) {
            continue;
        }
        let mut d0 = e.pos.x - m.b.pos.x;
        let mut d1 = e.pos.z - m.b.pos.z;
        let mut d2 = d0.abs().max(d1.abs());
        if d2 >= 0.009999999776482582 {
            d2 = d2.sqrt();
            d0 /= d2;
            d1 /= d2;
            let d3 = (1.0 / d2).min(1.0);
            d0 *= d3 * 0.05000000074505806;
            d1 *= d3 * 0.05000000074505806;
            m.b.vel.x -= d0 * 2.0;
            m.b.vel.z -= d1 * 2.0;
            m.b.air_borne = true;
        }
    }
}

/// ps.bK updateEntityActionState
fn update_ai(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    m.entity_age += 1;
    despawn(m, c);
    m.seen.clear();
    let mut targets = std::mem::take(&mut m.targets);
    ai::run(&mut targets, m, c, fx);
    m.targets = targets;
    let mut tasks = std::mem::take(&mut m.tasks);
    ai::run(&mut tasks, m, c, fx);
    m.tasks = tasks;
    ai::update_nav(m, c);
    super::more::update_ai_tasks(m, c, fx);
    super::nether::update_ai_tasks(m, c, fx);
    super::wither::update_ai_tasks(m, c, fx);
    // E() updateAITasks: 늑대 체력 메타데이터 (ua.E) 는 write_meta 가 늘 체력을 쓴다
    ai::update_move(m, c);
    ai::update_look(m);
    m.jumping = m.jump_pending;
    m.jump_pending = false;
}

/// ps.D despawnEntity
fn despawn(m: &mut Mob, c: &Ctx) {
    // ---- raid1165 ---- bhc.h removeWhenFarAway: 습격 중이면 안 사라짐
    if m.persistent || !m.custom_name.is_empty() || super::raid::keep(m) {
        m.entity_age = 0;
        return;
    }
    let Some(p) = c.closest_player(m.b.pos, -1.0) else { return };
    let d = dist_sq(p.pos, m.b.pos);
    // tm / tq / wi C() canDespawn = false
    // tn.C: 기수 닭이고 탄 쪽이 없으면 사라질 수 있다
    let jockey = m.kind == Kind::Chicken && !m.ridden && matches!(&m.x, Extra::Animal(a) if a.jockey);
    // ---- mods v5 5단계 ---- 모드 몹은 정의 despawn 일 때만
    let can = !matches!(&m.x, Extra::V5(v) if !v.def.despawn) && (!m.kind.animal() || jockey || super::more::wolf_can_despawn(m) || super::more2::can_despawn(m)) && !m.kind.golem() && m.kind != Kind::Villager && m.convert.is_none();
    if can && d > 16384.0 {
        m.removed = true;
    }
    if m.entity_age > 600 && m.rng.next_int_n(800) == 0 && d > 1024.0 && can {
        m.removed = true;
    } else if d < 1024.0 {
        m.entity_age = 0;
    }
}

/// wb.J setDead: 크기 > 1 이 죽으면 2+rand(3) 개로 나뉨
fn slime_split(m: &mut Mob, _world_rng: &mut JRand, fx: &mut Vec<Fx>) {
    let size = m.slime_size();
    if size <= 1 || m.health > 0.0 {
        return;
    }
    let j = 2 + m.rng.next_int_n(3);
    for k in 0..j {
        let f = ((k % 2) as f32 - 0.5) * size as f32 / 4.0;
        let f1 = ((k / 2) as f32 - 0.5) * size as f32 / 4.0;
        let mut s = Mob::new(m.kind, m.b.pos.x, m.b.pos.y, m.b.pos.z, m.rng.next_long());
        s.custom_name = m.custom_name.clone();
        s.persistent = m.persistent;
        s.set_slime_size(size / 2);
        let yaw = m.rng.next_float() * 360.0;
        s.place(m.b.pos.x + f as f64, m.b.pos.y + 0.5, m.b.pos.z + f1 as f64, yaw, 0.0);
        fx.push(Fx::Spawn(Box::new(s)));
    }
}

// ───────── 결과 적용 ─────────

pub(crate) fn watchers_send(srv: &Server, eid: i32, o: &Out, also: Option<i32>) {
    let Some(m) = srv.mobs.list.iter().find(|m| m.eid == eid) else { return };
    for p in &srv.players {
        if m.track.watchers.contains(&p.eid) || also == Some(p.eid) {
            p.conn.send_raw(o.0.clone());
        }
    }
}

pub fn apply(srv: &mut Server, fx: Vec<Fx>) {
    for f in fx {
        match f {
            Fx::Attack { by, target, damage, knock, fire } => mob_attack(srv, by, target, damage, knock, fire),
            Fx::Fireball { by, small, pos, accel, power, seed } => crate::fireball::spawn(srv, by, small, pos, accel, power, seed),
            Fx::Explode { by, x, y, z, power, grief } => {
                // ---- engfix ---- 크리퍼 xs.cr explode: adm.a(this, …) 폭발 **뒤에** J() setDead — 폭발(EXPLOSION 사건 포함) 동안은 살아 있다.
                // 틱 안에서 removed 를 먼저 세웠으므로 폭발 동안만 내렸다가 다시 세운다
                let revived = match srv.mobs.list.iter_mut().find(|m| m.eid == by && m.removed && m.health > 0.0) {
                    Some(m) => {
                        m.removed = false;
                        true
                    }
                    None => false,
                };
                super::explode::explode(srv, Some(by), x, y, z, power, grief);
                if revived {
                    if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == by) {
                        m.removed = true;
                    }
                }
            }
            Fx::M12(f) => super::m12::apply(srv, f),
            Fx::Bee(f) => super::bee::apply(srv, f),
            Fx::Raid(f) => super::raid::apply(srv, f),
            Fx::Spawn(m) => {
                super::add(srv, *m);
            }
            Fx::Reinforce { mob, target } => {
                let mut z = *mob;
                z.attack_target = Some(target);
                // we.a: ☃xxxx.a(o.E(new cj(☃xxxx)), null) — 지역 난이도는 그 자리
                super::spawn::on_initial_spawn(srv, &mut z);
                super::add(srv, z);
            }
            Fx::Cure { eid } => super::cure::convert(srv, eid),
            Fx::VillagerWilling { eid } => {
                let mut more = Vec::new();
                if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
                    super::villager::make_willing(m, &mut more);
                }
                apply(srv, more);
            }
            Fx::VillagerBirth { parent, partner } => super::villager::birth(srv, parent, partner),
            Fx::Throw { x, y, z, item, v } => crate::entity::spawn_item_motion(srv, x, y, z, item, v.0, v.1, v.2),
            Fx::DestroyBlock { x, y, z } => crate::tick::break_block(srv, x, y, z, None, true),
            Fx::Village { eid, ev } => super::villager::village_event(srv, eid, ev),
            Fx::Drop { x, y, z, item, .. } => {
                // 달걀·크리퍼 음반은 doMobLoot 와 무관 (정품 vn.a / to.m 은 규칙을 안 본다)
                if srv.level.rule_bool("doMobLoot") || item.id == 344 || item.id == 420 || (2256..=2267).contains(&item.id) {
                    crate::entity::spawn_item(srv, x, y, z, item, false);
                }
            }
            Fx::SetBlock { x, y, z, state, effect } => {
                if effect {
                    let old = srv.world.get(x, y, z);
                    let mut o = Out::id(0x28);
                    o.i32(2001).pos(x, y, z).i32(((old >> 4) as i32) | (((old & 15) as i32) << 12)).bool(false);
                    srv.broadcast(o);
                }
                crate::tick::set_block(srv, x, y, z, state);
            }
            Fx::Sound { name, x, y, z, vol, pitch } => super::sound(srv, name, x, y, z, vol, pitch),
            Fx::Door { x, y, z, open } => {
                // 미확인: 정품은 깃발 2 (이웃 알림 없음) — 여기는 set_block (알림 포함)
                let s = srv.world.get(x, y, z);
                if matches!(s >> 4, 64 | 193..=197) {
                    let (lx, ly, lz) = if s & 8 != 0 { (x, y - 1, z) } else { (x, y, z) };
                    let lower = srv.world.get(lx, ly, lz);
                    if lower >> 4 == s >> 4 && (lower & 4 != 0) != open {
                        crate::tick::set_block(srv, lx, ly, lz, (lower & !4) | if open { 4 } else { 0 });
                        let mut o = Out::id(0x28);
                        o.i32(if open { 1003 } else { 1006 }).pos(x, y, z).i32(0).bool(false);
                        srv.broadcast(o);
                    }
                }
            }
            Fx::DoorRestrict { village, door } => {
                if let Some(v) = crate::village::get(srv).list.iter_mut().find(|v| v.id == village) {
                    v.door_restrict(door);
                }
            }
            Fx::Golem { eid, stop_nav, drop_rose } => {
                if let Some(g) = srv.mobs.list.iter_mut().find(|m| m.eid == eid && !m.removed) {
                    if stop_nav {
                        g.nav.clear();
                    }
                    if drop_rose {
                        if let Extra::More(super::more::MoreExtra::Golem { rose, .. }) = &mut g.x {
                            *rose = 0;
                        }
                        let mut o = Out::id(0x1A);
                        o.i32(eid).i8(11);
                        watchers_send(srv, eid, &o, None);
                    }
                }
            }
            Fx::PandaSneeze { eid } => {
                // bal.fr: l.a(bal.class, cc().g(10.0)) — 겹침은 엄격 (min < max)
                let bb = srv.mobs.list.iter().find(|m| m.eid == eid && !m.removed).map(|m| m.b.bb.grow(10.0, 10.0, 10.0));
                if let Some(bb) = bb {
                    for p in srv.mobs.list.iter_mut() {
                        if p.removed || p.kind != Kind::M16(super::m16::N16::Panda) {
                            continue;
                        }
                        let o = &p.b.bb;
                        let hit = bb.min.x < o.max.x && bb.max.x > o.min.x && bb.min.y < o.max.y && bb.max.y > o.min.y && bb.min.z < o.max.z && bb.max.z > o.min.z;
                        if hit && !p.child() && p.b.on_ground && !p.b.in_water && super::panda::can_act(p) {
                            super::panda::jump_from_ground(p);
                        }
                    }
                }
            }
            Fx::Status { eid, status } => {
                let mut o = Out::id(0x1A);
                o.i32(eid).i8(status);
                watchers_send(srv, eid, &o, None);
            }
            Fx::Animation { eid, anim } => {
                let mut o = Out::id(0x0B);
                o.varint(eid).u8(anim);
                watchers_send(srv, eid, &o, None);
            }
            Fx::Bred { mate, cause, cow } => {
                // qv.g: 내 원인이 없으면 짝의 원인 (tm.cq)
                let mate_cause = srv.mobs.list.iter().find(|m| m.eid == mate).and_then(|m| match &m.x {
                    Extra::Animal(a) => a.love_cause,
                    _ => None,
                });
                if let Some(u) = cause.or(mate_cause) {
                    if let Some(i) = srv.players.iter().position(|p| p.uuid == u) {
                        // ---- isrv12b ---- xf.e spawnBaby → m.n bred_animals (부모·짝·새끼 — 같은 종류라 짝 자리로 셋 다 근사)
                        if let Some(e) = srv.mobs.list.iter().find(|m| m.eid == mate).map(crate::v1122::advance::Ent::mob) {
                            crate::v1122::advance::bred(srv, i, e.clone(), e.clone(), e);
                        }
                        srv.add_stat(i, "stat.animalsBred", 1);
                        if cow {
                            crate::achievement::trigger(srv, i, "breedCow");
                        }
                    }
                }
            }
            Fx::Snipe { shooter, x, z } => {
                if let Some(i) = srv.players.iter().position(|p| p.eid == shooter) {
                    let (dx, dz) = (srv.players[i].x - x, srv.players[i].z - z);
                    if dx * dx + dz * dz >= 2500.0 {
                        crate::achievement::trigger(srv, i, "snipeSkeleton");
                    }
                }
            }
            Fx::RedstoneOre { x, y, z } => crate::clickable::redstone_ore(srv, x, y, z),
            Fx::PigStick { player, amount } => {
                if let Some(i) = srv.players.iter().position(|p| p.eid == player) {
                    super::pig::damage_stick(srv, i, amount);
                }
            }
            Fx::Achieve { player, name } => {
                if let Some(i) = srv.players.iter().position(|p| p.eid == player) {
                    crate::achievement::trigger(srv, i, name);
                }
            }
            Fx::AchieveBox { min, max, name } => {
                let bb = super::phys::Aabb::new(min.0, min.1, min.2, max.0, max.1, max.2);
                crate::achievement::trigger_in_box(srv, &bb, name);
            }
            Fx::Unleash { eid, send, drop } => {
                // 틱 안에서 이미 풀었다 — 떨굼·S1B 만 (clear 는 묶여 있어야 일하므로 잠깐 되돌림)
                if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
                    m.leashed = true;
                }
                crate::lead::clear(srv, eid, send, drop);
            }
            Fx::Xp { x, y, z, amount } => {
                if let Some(h) = srv.mobs.hooks.drop_xp {
                    h(srv, x, y, z, amount);
                }
            }
            Fx::Arrow { by, target, force } => {
                // 마녀는 화살 대신 물약을 던진다 (wd.a(pr, float))
                if srv.mobs.list.iter().any(|m| m.eid == by && m.kind == Kind::Witch) {
                    super::more2::witch_attack(srv, by, target);
                } else if srv.mobs.list.iter().any(|m| m.eid == by && m.kind == Kind::Llama) {
                    // ---- isrv12b ---- aas.a(vp, float) → e(vp) 침
                    super::m12::apply(srv, super::m12::M12Fx::Spit { by, target });
                } else if srv.mobs.list.iter().any(|m| m.eid == by && m.kind == Kind::M16(super::m16::N16::Drowned)) {
                    // ---- mob1165 ---- bde.a(aqm, float): 드라운드는 삼지창을 던진다
                    crate::bow::mob_trident(srv, by, target);
                } else if let Some(h) = srv.mobs.hooks.shoot_arrow {
                    h(srv, by, target, force);
                }
            }
            Fx::Dismount { eid } => {
                if let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == eid && m.kind == Kind::Horse) {
                    super::more2::dismount_horse(srv, mi, true);
                }
            }
            Fx::Effect { id, x, y, z } => {
                let mut o = Out::id(0x28);
                o.i32(id).pos(x, y, z).i32(0).bool(false);
                srv.broadcast(o);
            }
            Fx::EffectData { id, x, y, z, data } => {
                let mut o = Out::id(0x28);
                o.i32(id).pos(x, y, z).i32(data).bool(false);
                srv.broadcast(o);
            }
            Fx::SetTarget { eid, target } => {
                if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
                    if target == i32::MIN + 1 {
                        // ---- raid1165 ---- bax.a 거북 교미: 짝은 resetLove 만 (나이 그대로)
                        if let Extra::Animal(a) = &mut m.x {
                            a.in_love = 0;
                        }
                    } else if target == i32::MIN {
                        // qv.g: 짝도 6000 틱 쉬고 사랑 끝
                        if let Extra::Animal(a) = &mut m.x {
                            a.age = 6000;
                            a.in_love = 0;
                        }
                    } else {
                        if m.attack_target.is_none() {
                            m.attack_target = Some(target);
                        }
                        // vw.b.a: 도우러 온 좀비 피그맨도 화남
                        super::nether::on_help(m, target);
                    }
                }
            }
            Fx::GuardianBeam { by, target, magic, melee } => guardian_beam(srv, by, target, magic, melee),
            Fx::Thorns { by, target, damage } => thorns(srv, by, target, damage),
            Fx::ElderCurse { x, y, z } => elder_curse(srv, x, y, z),
            Fx::Skull { by, head, x, y, z, dir, blue } => crate::mob::wither::spawn_skull(srv, by, head, x, y, z, dir, blue),
        }
    }
}

/// vt.a GuardianAttack 끝: 간접 마법(갑옷 무시) + 공격 속성 피해를 따로
fn guardian_beam(srv: &mut Server, by: i32, target: i32, magic: f32, melee: f32) {
    let name = srv.mobs.list.iter().find(|m| m.eid == by).map(|m| m.kind.lang()).unwrap_or_else(|| "entity.Guardian.name".into());
    if let Some(i) = srv.players.iter().position(|p| p.eid == target) {
        let pname = srv.players[i].name.clone();
        let json = format!("{{\"translate\":\"death.attack.indirectMagic\",\"with\":[\"{pname}\",{{\"translate\":\"{name}\"}}]}}");
        crate::tick::hurt(srv, i, magic, &json, false);
        if srv.players[i].health > 0.0 && !srv.players[i].dead {
            let json = format!("{{\"translate\":\"death.attack.mob\",\"with\":[\"{pname}\",{{\"translate\":\"{name}\"}}]}}");
            crate::tick::hurt(srv, i, melee, &json, true);
        }
        return;
    }
    if srv.mobs.list.iter().any(|m| m.eid == target) {
        hurt_mob(srv, target, magic, Source::Magic { by }, None, None);
        hurt_mob(srv, target, melee, Source::Mob { eid: by, kind: Kind::Guardian }, None, None);
    }
}

/// vt.a(ow,float): 가시 반사 (thorns)
fn thorns(srv: &mut Server, by: i32, target: i32, damage: f32) {
    let pos = srv.mobs.list.iter().find(|m| m.eid == by).map(|m| m.b.pos);
    if let Some(i) = srv.players.iter().position(|p| p.eid == target) {
        if srv.players[i].creative() || srv.players[i].spectator() {
            return;
        }
        let pname = srv.players[i].name.clone();
        let json = format!("{{\"translate\":\"death.attack.thorns\",\"with\":[\"{pname}\"]}}");
        crate::tick::hurt(srv, i, damage, &json, false);
    } else {
        hurt_mob(srv, target, damage, Source::Magic { by }, None, None);
    }
    if let Some(p) = pos {
        super::sound(srv, "enchant.thorns.hit", p.x, p.y, p.z, 0.5, 1.0);
    }
}

/// vt.E(): 50칸 안 플레이어에게 채굴 피로 III 6000틱 + S2B 10
fn elder_curse(srv: &mut Server, x: f64, y: f64, z: f64) {
    for i in 0..srv.players.len() {
        if !srv.players[i].joined {
            continue;
        }
        let p = &srv.players[i];
        let d = (p.x - x).powi(2) + (p.y - y).powi(2) + (p.z - z).powi(2);
        if d >= 2500.0 {
            continue;
        }
        // !player.a(pe.f) || player.b(pe.f).c() < 2 || player.b(pe.f).b() < 1200
        let has = crate::potion::active(srv, i).into_iter().find(|e| e.id == 4);
        let apply = match has {
            None => true,
            Some(e) => e.amp < 2 || e.dur < 1200,
        };
        if apply {
            crate::potion::add(srv, i, crate::potion::Effect { id: 4, amp: 2, dur: 6000, ambient: false, particles: true });
        }
        // gm(10, 0) = S2BChangeGameState 10 (엘더 저주 화면)
        let mut o = Out::id(0x2B);
        o.u8(10).f32(0.0);
        srv.players[i].conn.send(o);
    }
}

/// 몹 → 엔티티 근접 (vv.r attackEntityAsMob / we.r 불 옮기기)
fn mob_attack(srv: &mut Server, by: i32, target: i32, damage: f32, knock: i32, fire: i32) {
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == by) else { return };
    let (pos, yaw, held, name, kind) = {
        let m = &srv.mobs.list[mi];
        // ---- mods v5 5단계 ---- 모드 몹은 번역표가 없어 `모드id:이름` 그대로 (번역 키 자리)
        let lang = if let Extra::V5(v) = &m.x { v.def.name.clone() } else { m.kind.lang() };
        (m.b.pos, m.yaw, m.equipment[0].clone(), lang, m.kind)
    };
    let wither = super::nether::wither_hit(&srv.mobs.list[mi]);
    // ---- isrv12 ---- adb.B(vg): 허스크가 맨손으로 맞히면 허기(vb.q 17) 140 × (int) getAdditionalDifficulty 틱
    let husk_hunger = if matches!(srv.mobs.list[mi].x, Extra::Zombie { kind: crate::mob::ZombieKind::Husk, .. }) && held.is_none() {
        140 * super::spawn::local_additional(srv, pos.x, pos.z) as i32
    } else {
        0
    };
    // 공격력 속성 = 기본 + 든 무기 (zx 속성 수정치). 철 골렘 (ty.r) 은 7 + rand(15), 상태 4 + 던지는 소리 (맞든 안 맞든)
    let golem = super::more::golem_attack(&mut srv.mobs.list[mi]);
    let dmg = match golem {
        Some((d, _)) => d,
        None => damage + crate::items::attack_damage(held.as_ref()) - 1.0,
    };
    if golem.is_some() {
        let mut o = Out::id(0x1A);
        o.i32(by).i8(4);
        watchers_send(srv, by, &o, None);
        super::sound(srv, "mob.irongolem.throw", pos.x, pos.y, pos.z, 1.0, 1.0);
    }
    let difficulty = srv.level.difficulty();
    if let Some(i) = srv.players.iter().position(|p| p.eid == target) {
        let pname = srv.players[i].name.clone();
        let d = scale_for_difficulty(difficulty, dmg);
        let json = format!("{{\"translate\":\"death.attack.mob\",\"with\":[\"{pname}\",{{\"translate\":\"{name}\"}}]}}");
        let was_dead = srv.players[i].dead;
        crate::v5::event::set_attacker(by); // ---- mods v6 서버 ----
        // ---- s1122 ---- ur.a(vp) causeMobDamage: 방패가 막을 수 있는 출처 (1.8.9 서버는 hurt_ex 가 무시)
        crate::v1122::shield::set(crate::v1122::shield::Src { x: pos.x, y: pos.y, z: pos.z, attacker: crate::v1122::shield::Attacker::Mob(by), projectile: false });
        // vv.r: boolean ☃ = target.a(ow.a(this), f) — 거짓이면 아무것도. ☃(flag) = pr.a 안의 새 타격 여부
        let Some(fresh) = crate::tick::hurt_ex(srv, i, d, &json, true) else { return };
        // lf.a(ow) 295-299: 죽었으면 죽인 몹 종류의 stat.entityKilledBy.<이름> +1
        if !was_dead && srv.players[i].dead {
            srv.add_stat(i, &format!("stat.entityKilledBy.{}", kind.name()), 1);
        }
        super::more::note_player_hurt(target, Some(by), srv.tick);
        if kind == Kind::Slime {
            let m = &mut srv.mobs.list[mi];
            let pitch = (m.rng.next_float() - m.rng.next_float()) * 0.2 + 1.0;
            super::sound(srv, "mob.attack", pos.x, pos.y, pos.z, 1.0, pitch);
        }
        // 맞은 플레이어 넉백 (pr.a(pk, float, double, double)): 맞기 전 서버 속도(player_phys)의 절반에 더하고,
        // 그 속도가 남는다 (pk.G → 트래커가 본인에게 S12)
        // pr.a(ow, float) 의 넉백·ac()(G) 는 새 타격(flag)에서만 (pr.java:629-648) — 무적 틱 안 더 센 타격은 밀치기 덤만 서버 속도에
        let p = &srv.players[i];
        let (dx, dz) = (pos.x - p.x, pos.z - p.z);
        let prev = p.vel;
        let mut r = JRand::new(srv.tick as i64 ^ by as i64);
        // ---- s1122 ---- 1.12: vp.a(ur, float) 안의 a(vg, 0.4, dx, dz) — 땅에 있을 때만 위로 (vp.java:894-910),
        // 밀치기 덤은 ade.B 73: ((vp)☃).a(this, k × 0.5, sin(yaw), -cos(yaw)) — 같은 식, 땅 조건 (1.8.9 의 +0.1 없음)
        let mut v;
        if v12() {
            let og = srv.players[i].on_ground;
            v = if fresh { crate::v1122::combat::knockback(prev, dx, dz, 0.4, og, &mut || r.next_double()) } else { prev };
            if knock > 0 {
                let rad = yaw * std::f32::consts::PI / 180.0;
                v = crate::v1122::combat::knockback(v, mc_sin(rad) as f64, -mc_cos(rad) as f64, knock as f32 * 0.5, og, &mut || 0.0);
            }
        } else {
            v = if fresh { crate::player_phys::knockback(prev, dx, dz, &mut || r.next_double()) } else { prev };
            if knock > 0 {
                v.x += (-mc_sin(yaw * std::f32::consts::PI / 180.0) * knock as f32 * 0.5) as f64;
                v.y += 0.1;
                v.z += (mc_cos(yaw * std::f32::consts::PI / 180.0) * knock as f32 * 0.5) as f64;
            }
        }
        if let Some((_, vy)) = golem {
            v.y += vy as f64;
        }
        srv.players[i].vel = v;
        // S12 는 트래커가 G(velocityChanged) 일 때만 (lh.java:192-195) — G 는 새 타격의 ac() 에서만 켜짐
        if fresh {
            let mut o = Out::id(0x12);
            o.varint(srv.players[i].eid).i16((v.x.clamp(-3.9, 3.9) * 8000.0) as i16).i16((v.y.clamp(-3.9, 3.9) * 8000.0) as i16).i16((v.z.clamp(-3.9, 3.9) * 8000.0) as i16);
            srv.players[i].conn.send(o);
        }
        if fire == -1 {
            let mut r = srv.mobs.rng().clone();
            if r.next_float() < difficulty as f32 * 0.3 {
                let t = 2 * difficulty as i32 * 20;
                if srv.players[i].fire < t {
                    srv.players[i].fire = t;
                }
            }
            srv.mobs.rng = Some(r);
        }
        // wa.r: 위더 스켈레톤은 맞힌 쪽에 위더 (pe.v, 20) 200틱
        if wither {
            crate::potion::add(srv, i, crate::potion::Effect { id: 20, amp: 0, dur: 200, ambient: false, particles: true });
        }
        if husk_hunger > 0 {
            crate::potion::add(srv, i, crate::potion::Effect { id: 17, amp: 0, dur: husk_hunger, ambient: false, particles: true });
        }
        if kind == Kind::CaveSpider {
            // vm.r: 보통 7초·어려움 15초 독 (pf(19, 초×20, 0))
            let secs = super::more::cave_spider_poison(difficulty);
            if secs > 0 {
                crate::potion::add(srv, i, crate::potion::Effect { id: 19, amp: 0, dur: secs * 20, ambient: false, particles: true });
            }
        }
        return;
    }
    let was_alive = srv.mobs.list.iter().any(|m| m.eid == target && m.health > 0.0);
    let ok = hurt_mob(srv, target, dmg, Source::Mob { eid: by, kind }, Some(pos), None);
    if ok {
        // wa.r 위더 스켈레톤 위더 200 / vm.r 동굴 거미 독 — 맞은 쪽이 몹이어도 같다
        if let Some(t) = srv.mobs.list.iter_mut().find(|m| m.eid == target) {
            if wither {
                super::effects::add(t, crate::potion::Effect { id: 20, amp: 0, dur: 200, ambient: false, particles: true });
            }
            if husk_hunger > 0 {
                super::effects::add(t, crate::potion::Effect { id: 17, amp: 0, dur: husk_hunger, ambient: false, particles: true });
            }
            if kind == Kind::CaveSpider {
                let secs = super::more::cave_spider_poison(difficulty);
                if secs > 0 {
                    super::effects::add(t, crate::potion::Effect { id: 19, amp: 0, dur: secs * 20, ambient: false, particles: true });
                }
            }
        }
        // we.a(pr) onKillEntity
        let killed = was_alive && srv.mobs.list.iter().any(|m| m.eid == target && m.health <= 0.0);
        if killed && kind == Kind::Zombie && srv.mobs.list.iter().any(|m| m.eid == target && m.kind == Kind::Villager) {
            super::cure::infect(srv, by, target);
        }
        if let (Some((_, vy)), Some(t)) = (golem, srv.mobs.list.iter_mut().find(|m| m.eid == target)) {
            t.b.vel.y += vy as f64;
        }
    }
}

/// 목록 안 몹에게 피해 (틱 밖: 플레이어 공격·폭발·몹끼리)
pub fn hurt_mob(srv: &mut Server, eid: i32, amount: f32, src: Source, from: Option<DVec3>, push: Option<DVec3>) -> bool {
    // ---- mods v6 서버 ---- ENTITY_DAMAGE PRE: 막으면 정품 attackEntityFrom 이 false (피해·넉백·소리 없음), 피해 고치기
    let (code, by) = crate::v5::event::src_code(src);
    let mut amount = amount;
    if crate::v5::event::wants(srv, crate::v5::event::kind::ENTITY_DAMAGE, crate::v5::event::PRE) && srv.mobs.list.iter().any(|m| m.eid == eid) {
        let ev = crate::v5::event::Event::pre(crate::v5::event::kind::ENTITY_DAMAGE, vec![eid as f64, 2.0, code as f64, by as f64, amount as f64]).muts(1 << 4, false, false);
        let (stop, ev) = crate::v5::event::pre(srv, ev);
        if stop {
            return false;
        }
        amount = Some(ev.num(4) as f32).filter(|a| a.is_finite() && *a >= 0.0).unwrap_or(amount);
    }
    let ok = hurt_mob_inner(srv, eid, amount, src, from, push);
    if ok && crate::v5::event::wants(srv, crate::v5::event::kind::ENTITY_DAMAGE, crate::v5::event::POST) {
        let hp = srv.mobs.list.iter().find(|m| m.eid == eid).map(|m| m.health).unwrap_or(0.0);
        crate::v5::event::fire(srv, crate::v5::event::Event::post(crate::v5::event::kind::ENTITY_DAMAGE, vec![eid as f64, 2.0, code as f64, by as f64, amount as f64, hp as f64]));
    }
    ok
}

fn hurt_mob_inner(srv: &mut Server, eid: i32, amount: f32, src: Source, from: Option<DVec3>, push: Option<DVec3>) -> bool {
    let mob_loot = srv.level.rule_bool("doMobLoot");
    let Some(i) = srv.mobs.list.iter().position(|m| m.eid == eid) else { return false };
    // ---- eng3 ---- 걸이 전용 모드 엔티티 (정의 "hanging") — 정품 un.a(ow, float)
    if crate::v5::ent::is_hanging(&srv.mobs.list[i]) {
        return hanging_hit(srv, i, src, amount);
    }
    let mut fx = Vec::new();
    let from = match src {
        Source::Player { eid } => srv.players.iter().find(|p| p.eid == eid).map(|p| DVec3::new(p.x, p.y, p.z)),
        _ => from,
    };
    if srv.mobs.list[i].kind == Kind::Enderman && matches!(src, Source::Arrow { .. }) {
        // vo.a(ow, float): 간접 피해(oy — 화살)면 소리치고 64 번까지 순간이동, 되면 true (피해 없음)
        let ents = snapshot(srv);
        let mut list = std::mem::take(&mut srv.mobs.list);
        let ok = {
            let c = ctx(srv, &ents);
            let m = &mut list[i];
            if let Extra::Enderman { screaming, bm, .. } = &mut m.x {
                *screaming = true;
                *bm = false;
            }
            m.meta_dirty = true;
            (0..64).any(|_| teleport_random(m, &c, &mut fx))
        };
        list.append(&mut srv.mobs.list);
        srv.mobs.list = list;
        apply(srv, fx);
        return ok;
    }
    // vo.a: 크리에이티브 플레이어(lf.c.d())가 때리면 소리치기를 바로 끈다 (bm 은 그대로)
    let creative = match src {
        Source::Player { eid } => srv.players.iter().any(|p| p.eid == eid && p.mode == 1),
        _ => false,
    };
    let looting = match src {
        Source::Player { eid } | Source::Arrow { shooter: Some(eid), player: true, .. } => srv
            .players
            .iter()
            .find(|p| p.eid == eid)
            .map(|p| crate::enchant::level(p.inv.held_item(), crate::enchant::LOOTING).max(0))
            .unwrap_or(0),
        _ => 0,
    };
    let m = &mut srv.mobs.list[i];
    let bm_before = matches!(m.x, Extra::Enderman { bm: true, .. });
    KILLER_LOOTING.with(|l| l.set(looting));
    let ok = attack_from(m, src, amount, from, mob_loot, &mut fx);
    KILLER_LOOTING.with(|l| l.set(0));
    if creative {
        if let Extra::Enderman { screaming, bm, .. } = &mut m.x {
            *screaming = false;
            *bm = bm_before;
            m.meta_dirty = true;
        }
    }
    if matches!(m.x, Extra::Enderman { tp: true, .. }) || m.pending_help.is_some() {
        let ents = snapshot(srv);
        let mut list = std::mem::take(&mut srv.mobs.list);
        {
            let c = ctx(srv, &ents);
            pending_teleport(&mut list[i], &c, &mut fx);
            pending_reinforce(&mut list[i], &c, &mut fx);
        }
        list.append(&mut srv.mobs.list);
        srv.mobs.list = list;
    }
    let m = &mut srv.mobs.list[i];
    if let (Source::Explosion { .. }, Some(v)) = (src, push) {
        // adi.a: 폭발 밀기 (부르는 쪽이 acr.a 폭발 보호만큼 줄여서 준다)
        m.b.vel.x += v.x;
        m.b.vel.y += v.y;
        m.b.vel.z += v.z;
        m.track.velocity_changed = true;
    }
    apply(srv, fx);
    ok
}

/// ---- eng3 ---- 정품 un.a(ow, float) EntityHanging.attackEntityFrom:
/// `if (b(ow)) return false; if (!I && !o.D) { J(); ac(); b(ow.j()); } return true;` — 체력·무적 틱·넉백·소리 없이 부서진다.
/// 모드 정의에 `hurt` 훅이 있으면 부수지 않고 HURT 사건(원인·때린 쪽·피해)만 쌓는다 — 모드가 훅에서 `se::remove` 로 부수거나 무시한다
/// (원본 1.20 EDDEntity.hurt 처럼 어떤 피해는 무시하는 걸이). 받은 피해면 true (화살은 꽂히지 않고 사라진다 — 정품 wq 가 true 면 J()).
/// 훅이 없으면 b(pk) onBroken: doEntityDrops 이고 부순 쪽이 크리에이티브 플레이어가 아니면 정의 drops (정품 uq.b·uo.a 그림·액자 떨굼 규칙)
fn hanging_hit(srv: &mut Server, i: usize, src: Source, amount: f32) -> bool {
    // b(ow) isEntityInvulnerable: 정품 un 은 무적 깃발을 안 쓴다 — 걸러 낼 것은 받는 원인뿐
    if srv.mobs.list[i].removed || !crate::v5::ent::hanging_takes(&src) {
        return false;
    }
    let m = &mut srv.mobs.list[i];
    let hook = matches!(&m.x, Extra::V5(v) if v.def.wants(crate::v5::ent::hook::HURT));
    if hook {
        crate::v5::ent::queue(m, crate::v5::ent::hook::HURT, &src, amount);
        return true;
    }
    // J() setDead — 몹 목록 정리가 S13 을 보낸다 (죽는 20 틱·소리·경험치 없음)
    m.removed = true;
    let creative = src.entity().is_some_and(|e| srv.players.iter().any(|p| p.eid == e && p.mode == 1)) && matches!(src, Source::Player { .. });
    if srv.level.rule_bool("doEntityDrops") && !creative {
        let mut fx = Vec::new();
        v5_drops(&mut srv.mobs.list[i], &mut fx);
        apply(srv, fx);
    }
    true
}

// ───────── 플레이어 손 ─────────

/// C02 공격 (wn.f attackTargetEntityWithCurrentItem + lm.a(in) 거리 검사)
pub fn player_attack(srv: &mut Server, i: usize, target: i32) {
    if srv.players[i].spectator() || srv.players[i].dead {
        return;
    }
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == target) else { return };
    if !srv.mobs.list[mi].alive() {
        return;
    }
    // lm.a(in): 보이면 36, 아니면 9 (거리 제곱)
    let (eye, ppos) = {
        let p = &srv.players[i];
        (DVec3::new(p.x, p.y + if p.sneaking { 1.54 } else { 1.62 }, p.z), DVec3::new(p.x, p.y, p.z))
    };
    let (mpos, meye) = {
        let m = &srv.mobs.list[mi];
        (m.b.pos, DVec3::new(m.b.pos.x, m.b.pos.y + m.eye_height() as f64, m.b.pos.z))
    };
    let seen = {
        let ents = Vec::new();
        let c = ctx(srv, &ents);
        !ai::ray_blocked(&c, eye, meye)
    };
    let limit = if seen { 36.0 } else { 9.0 };
    if dist_sq(ppos, mpos) >= limit {
        return;
    }
    // ---- eng3 ---- wn.f(pk): `if (!☃.l(this))` — 걸이(un.l hitByEntity)는 un.a(ow.a(wn), 0.0F) 를 부르고 참을 돌려줘
    // 손 피해·치명·밀치기·허기·도구 닳기·통계를 모두 건너뛴다 (1.12 aed.f 도 같은 자리에 vg.t(this))
    if crate::v5::ent::is_hanging(&srv.mobs.list[mi]) {
        let peid = srv.players[i].eid;
        hurt_mob(srv, target, 0.0, Source::Player { eid: peid }, None, None);
        return;
    }
    // ---- s1122 ---- 1.12.2 aed.f (쿨다운·휩쓸기·넉백)
    if crate::v1122::combat::on(srv) {
        crate::v1122::combat::attack_mob(srv, i, target);
        return;
    }
    let held = srv.players[i].inv.held_item().cloned();
    let mut f = crate::items::player_attack_damage(srv, i, held.as_ref());
    // wn.f: ☃xx = ack.a(bA(), 대상.bz()) — 날카로움·강타(언데드)·살충(절지)
    let ench = {
        let kind = srv.mobs.list[mi].kind;
        crate::enchant::damage_bonus(held.as_ref(), super::effects::undead(kind), kind.arthropod())
    };
    // ☃x = ack.a(pr) 밀치기 단계 (+ 달리기 1)
    let mut k = crate::enchant::level(held.as_ref(), crate::enchant::KNOCKBACK);
    if srv.players[i].sprinting {
        k += 1;
    }
    if !(f > 0.0 || ench > 0.0) {
        return;
    }
    let crit = {
        let p = &srv.players[i];
        let feet = srv.world.get(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32) >> 4;
        let water = p.in_water; // V() inWater (player_phys W() 결과)
        let ladder = matches!(feet, 65 | 106);
        // 치명: … && !실명(pe.q) && m == null(안 탐) — tick.rs 플레이어끼리와 같은 조건
        let blind = crate::potion::active(srv, i).iter().any(|e| e.id == 15);
        p.fall > 0.0 && !p.on_ground && !ladder && !water && !blind && p.vehicle.is_none()
    };
    if crit && f > 0.0 {
        f *= 1.5;
    }
    f += ench;
    // 화염 속성 ack.b(pr): 대상이 안 타고 있으면(at() = !ab && i > 0 이 아님) 먼저 e(1), 못 때리면 N() 끔
    let fire_aspect = crate::enchant::level(held.as_ref(), crate::enchant::FIRE_ASPECT);
    let mut lit = false;
    {
        let m = &mut srv.mobs.list[mi];
        let immune = super::nether::fire_immune(m) || super::wither::fire_immune(m.kind) || super::m12::fire_immune(m.kind) || super::m16::fire_immune(m.kind) || matches!(&m.x, Extra::V5(v) if v.def.fire_immune);
        let burning = !immune && m.fire > 0;
        if fire_aspect > 0 && !burning {
            lit = true;
            set_fire(m, 1);
        }
    }
    let peid = srv.players[i].eid;
    let was_alive = srv.mobs.list[mi].alive();
    let ok = hurt_mob(srv, target, f, Source::Player { eid: peid }, None, None);
    if !ok {
        if lit {
            if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == target) {
                m.fire = 0;
            }
        }
        return;
    }
    // acf.a(pr, pk, int) EnchantmentDamage.onEntityDamaged: 살충(18) → 절지동물에게 구속 IV (20 + rand(10 * lvl) 틱)
    let bane = crate::enchant::level(held.as_ref(), crate::enchant::BANE_OF_ARTHROPODS);
    if bane > 0 {
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == target && m.alive() && m.kind.arthropod()) {
            let dur = 20 + m.rng.next_int_n(10 * bane);
            super::effects::add(m, crate::potion::Effect { id: 2, amp: 3, dur, ambient: false, particles: true });
        }
    }
    // wn.a(ow,float) 930: this.a(na.w, round(f × 10)) = damageDealt
    srv.add_stat(i, "stat.damageDealt", (f * 10.0).round() as i32);
    // wn.f(pk) 903: 18 이상이면 overkill
    if f >= 18.0 {
        crate::achievement::trigger(srv, i, "overkill");
    }
    // wn.a(pr) onKillEntity + wn.b(pk,int) onKillEntity: killEntity·mobKills·점수판
    if was_alive {
        if let Some(m) = srv.mobs.list.iter().find(|m| m.eid == target) {
            if !m.alive() {
                let kind = m.kind;
                let pname = srv.players[i].name.clone();
                let vname = format!("{:?}", kind);
                srv.add_stat(i, "stat.mobKills", 1);
                // wn.a(pr) onKillEntity: vq(IMob) 이면 killEnemy
                if kind.imob() {
                    crate::achievement::trigger(srv, i, "killEnemy");
                }
                srv.add_stat(i, &format!("stat.killEntity.{}", kind.name()), 1);
                crate::scoreboard::on_kill(srv, &pname, &vname, false);
            }
        }
    }
    super::more::note_player_hit(peid, target, srv.tick);
    let yaw = srv.players[i].yaw;
    if k > 0 {
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == target) {
            // pk.g addVelocity
            m.b.vel.x += (-mc_sin(yaw * std::f32::consts::PI / 180.0) * k as f32 * 0.5) as f64;
            m.b.vel.y += 0.1;
            m.b.vel.z += (mc_cos(yaw * std::f32::consts::PI / 180.0) * k as f32 * 0.5) as f64;
            m.b.air_borne = true;
            m.track.air_borne = true;
        }
        // 플레이어 쪽 속도 ×0.6·달리기 끄기는 클라 몫 (서버 플레이어 속도를 들고 있지 않음)
    }
    if crit {
        let mut o = Out::id(0x0B);
        o.varint(target).u8(4);
        watchers_send(srv, target, &o, Some(peid));
    }
    // wn.c(pk) onEnchantmentCritical: ☃xx > 0 이면 마법 치명 (S0B 5)
    if ench > 0.0 {
        let mut o = Out::id(0x0B);
        o.varint(target).u8(5);
        watchers_send(srv, target, &o, Some(peid));
    }
    // wn.f: 대상이 pr 이면 화염 속성 e(단계 × 4)
    if fire_aspect > 0 {
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == target) {
            set_fire(m, fire_aspect * 4);
        }
    }
    // ---- mods v5 4단계 ---- v5 아이템 hit_entity 훅 (hitEntity 자리, 정품 도구 닳기 앞)
    #[cfg(feature = "mods")]
    crate::v5::srvitem::on_hit_entity(srv, i, target);
    // zx.a(pr, wn) hitEntity: 칼 1, 도구 2
    damage_held(srv, i, true);
    srv.players[i].exhaustion += 0.3;
}

/// tick::player_attack_player 용 (zx.a(pr, wn) hitEntity)
pub fn damage_held_pub(srv: &mut Server, i: usize) {
    damage_held(srv, i, true);
}

/// ---- raid1165 ---- 쓰기로 1 닳음 (벌집 가위)
pub fn damage_held_use(srv: &mut Server, i: usize) {
    damage_held(srv, i, false);
}

/// 손에 든 것 닳기. hit = 엔티티 때림 (칼 1·도구 2) / 아니면 쓰기 1 (가위·부싯돌)
pub(super) fn damage_held(srv: &mut Server, i: usize, hit: bool) {
    let p = &mut srv.players[i];
    if p.creative() {
        return;
    }
    let held = p.inv.held;
    let Some(it) = &mut p.inv.main[held] else { return };
    let max = crate::block::item(it.id as i32).map(|r| r.max_damage).unwrap_or(0);
    if max <= 0 {
        return;
    }
    // ---- mods v5 4단계 ---- v5 도구도 종류대로 (aay 칼 1 · za 도구 2)
    let v5 = crate::v5::item::tool(it.id as i32).map(|t| t.kind == crate::v5::item::ToolKind::Sword);
    let is_sword = matches!(it.id, 267 | 268 | 272 | 276 | 283) || v5 == Some(true);
    let is_tool = matches!(it.id, 256..=258 | 269..=271 | 273..=275 | 277..=279 | 284..=286) || v5 == Some(false);
    let n = if !hit {
        1
    } else if is_sword {
        1
    } else if is_tool {
        2
    } else {
        return;
    };
    // zx.a(int, pr) damageItem → a(int, Random) attemptDamageItem: 불굴(34) 이면 한 칸마다 acg.a 로 건너뛸 수 있다 (enchant::damage_item)
    if crate::enchant::with_rng(|r| crate::enchant::damage_item(it, n, false, r)) {
        // zx.damageItem: 부서지면 na.ae (stat.breakItem.<아이템>) +1
        let stat = format!("stat.breakItem.minecraft.{}", crate::block::item(it.id as i32).map(|r| r.name).unwrap_or(""));
        p.inv.main[held] = None;
        srv.add_stat(i, &stat, 1);
    }
    srv.send_slot(i, 36 + held as i16);
}

fn consume_held(srv: &mut Server, i: usize) {
    let p = &mut srv.players[i];
    if p.creative() {
        return;
    }
    let held = p.inv.held;
    if let Some(it) = &mut p.inv.main[held] {
        it.count -= 1;
        if it.count <= 0 {
            p.inv.main[held] = None;
        }
    }
    srv.send_slot(i, 36 + held as i16);
}

/// tm.d(zx) isBreedingItem
fn breeding_item(k: Kind, id: i16) -> bool {
    match k {
        Kind::Pig => id == 391,
        Kind::Chicken => matches!(id, 295 | 361 | 362 | 372),
        Kind::Wolf => super::more::wolf_food(id).is_some(),
        Kind::Sheep | Kind::Cow | Kind::Mooshroom => id == 296,
        // ts.d: 생선 / tu.d: 당근·황금 당근·당근 블록
        Kind::Ocelot => id == 349,
        Kind::Rabbit => matches!(id, 391 | 396 | 141),
        Kind::Llama => id == 170,
        // ---- mob1165 ----
        Kind::M16(n) => super::m16::breed_item(n, id),
        _ => false,
    }
}

/// C02 쓰기 (wn.u interactWith → ps.e interactFirst → 몹별 a(wn), 그다음 zx.a(wn, pr) itemInteractionForEntity)
pub fn player_interact(srv: &mut Server, i: usize, target: i32) {
    if srv.players[i].spectator() || srv.players[i].dead {
        return;
    }
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == target) else { return };
    // ps.e(wn) 앞부분: 끈 풀기·묶기
    if crate::lead::interact(srv, i, target) {
        return;
    }
    // we.a(wn): 좀비 주민에게 황금사과 (나약함일 때)
    if super::cure::interact(srv, i, target) {
        return;
    }
    // ---- mob1165 ---- 물 양동이로 물고기 담기 (azw.b)
    if super::m16::interact(srv, i, target) {
        return;
    }
    // ---- isrv12b ---- 앵무새 aac.a(aed,ub) · 라마 aas.b(aed,aip)
    if super::m12::interact(srv, i, target) {
        return;
    }
    // wi.a(wn): 주민 거래 창 (빈손도, rs-trade)
    if crate::trade::interact(srv, i, target) {
        return;
    }
    // tp.a(wn) 말 / ts.a(wn) 오셀롯 (빈손도)
    if super::more2::horse_interact(srv, i, target) {
        return;
    }
    let held_for_cat = srv.players[i].inv.held_item().cloned();
    if super::more2::ocelot_interact(srv, i, target, held_for_cat.as_ref()) {
        return;
    }
    // ua.a(wn): 늑대 길들이기·앉히기·먹이기·목걸이 (빈손도)
    if super::more::wolf_interact(srv, i, target) {
        return;
    }
    // tt.a(wn): 안장 돼지 올라타기 (빈손도 — 아이템 쓰기보다 먼저)
    if super::pig::interact(srv, i, mi) {
        return;
    }
    let held = srv.players[i].inv.held_item().cloned();
    let Some(h) = held else { return };
    let kind = srv.mobs.list[mi].kind;
    let pos = srv.mobs.list[mi].b.pos;
    let creative = srv.players[i].creative();
    let puuid = srv.players[i].uuid;
    let child = srv.mobs.list[mi].child();
    let peid = srv.players[i].eid;
    // 버섯소 (tr.a): 그릇·가위
    if super::more::interact(srv, i, target, &h) {
        return;
    }
    // 소 젖 짜기 (to.a) — 버섯소도 소
    if matches!(kind, Kind::Cow | Kind::Mooshroom) && h.id == 325 && !creative {
        let p = &mut srv.players[i];
        let held = p.inv.held;
        let milk = Item::new(335, 1, 0);
        if h.count <= 1 {
            p.inv.main[held] = Some(milk);
        } else {
            if let Some(it) = &mut p.inv.main[held] {
                it.count -= 1;
            }
            if let Some(left) = p.inv.add(milk) {
                crate::entity::drop_from_player(srv, i, left, true);
            }
        }
        srv.send_inventory(i);
        return;
    }
    // 털 깎기 (tv.a)
    if kind == Kind::Sheep && h.id == 359 && !child {
        let sheared = matches!(&srv.mobs.list[mi].x, Extra::Animal(a) if a.sheared);
        if !sheared {
            let m = &mut srv.mobs.list[mi];
            let color = if let Extra::Animal(a) = &mut m.x {
                a.sheared = true;
                a.color
            } else {
                0
            };
            m.meta_dirty = true;
            let n = 1 + m.rng.next_int_n(3);
            for _ in 0..n {
                // pk.a(zx, float): 1 칸 위에서, 속도 덧붙임 (+rand×0.05, ±0.1) 은 아이템 엔티티가 받지 않아 생략 (미확인 차이)
                crate::entity::spawn_item(srv, pos.x, pos.y + 1.0, pos.z, Item::new(35, 1, color as i16), false);
            }
            damage_held(srv, i, false);
            super::sound(srv, "mob.sheep.shear", pos.x, pos.y, pos.z, 1.0, 1.0);
        }
        return;
    }
    // 크리퍼 불붙이기 (vn.a)
    if kind == Kind::Creeper && h.id == 259 {
        let pitch = {
            let m = &mut srv.mobs.list[mi];
            if let Extra::Creeper { ignited, .. } = &mut m.x {
                *ignited = true;
            }
            m.meta_dirty = true;
            m.rng.next_float() * 0.4 + 0.8
        };
        super::sound(srv, "fire.ignite", pos.x + 0.5, pos.y + 0.5, pos.z + 0.5, 1.0, pitch);
        let mut o = Out::id(0x0B);
        o.varint(peid).u8(0);
        srv.broadcast_except(i, &o);
        damage_held(srv, i, false);
        return;
    }
    // 번식 먹이 (tm.a)
    if kind.animal() && breeding_item(kind, h.id) {
        let m = &mut srv.mobs.list[mi];
        let (age, love) = match &m.x {
            Extra::Animal(a) => (a.age, a.in_love),
            _ => return,
        };
        if age == 0 && love <= 0 {
            if let Extra::Animal(a) = &mut m.x {
                a.in_love = 600;
                a.love_cause = Some(puuid);
            }
            let eid = m.eid;
            consume_held(srv, i);
            let mut o = Out::id(0x1A);
            o.i32(eid).i8(18);
            watchers_send(srv, eid, &o, None);
            return;
        } else if age < 0 {
            // 아기에게 먹이: (−나이/20) × 0.1 초만큼 자람 (ph.a(int, boolean))
            let grow = ((-age / 20) as f32 * 0.1) as i32;
            if let Extra::Animal(a) = &mut m.x {
                a.age = (a.age + grow * 20).min(0);
            }
            m.refresh_size();
            m.meta_dirty = true;
            consume_held(srv, i);
            return;
        }
    }
    // 이름표 (aaf.a): 표시 이름(zx.s hasDisplayName)이 있으면 ps.a(이름) + bX 영속, 하나 줄임 (크리에이티브는 복사본이라 안 줄음)
    if h.id == 421 {
        let name = h.tag.as_ref().and_then(|t| t.compound("display")).and_then(|d| match d.get("Name") {
            Some(crate::nbt::Tag::Str(n)) => Some(n.clone()),
            _ => None,
        });
        if let Some(name) = name {
            let m = &mut srv.mobs.list[mi];
            m.custom_name = name;
            m.persistent = true;
            m.meta_dirty = true;
            consume_held(srv, i);
        }
        return;
    }
    // 안장 (zw ItemSaddle.a): 안장 없는 어른 돼지
    if kind == Kind::Pig && h.id == 329 && !child {
        let m = &mut srv.mobs.list[mi];
        if let Extra::Animal(a) = &mut m.x {
            if !a.saddle {
                a.saddle = true;
                m.meta_dirty = true;
                super::sound(srv, "mob.horse.leather", pos.x, pos.y, pos.z, 0.5, 1.0);
                consume_held(srv, i);
            }
        }
    }
}

// 시험에서 쓰는 단축
#[allow(dead_code)]
pub(crate) fn yaw_to(from: DVec3, to: DVec3) -> f32 {
    ((to.z - from.z).atan2(to.x - from.x) * 180.0 / std::f64::consts::PI) as f32 - 90.0
}

// ---- s1122 ---- 1.12.2 몹 피해·넉백 숫자 대조 (vp.d 1023 · vp.b 990 · up.a · vp.a(vg,float,double,double) 894)
#[cfg(test)]
mod v12_tests {
    use super::*;

    #[test]
    fn armor12_bases() {
        let mut z = Mob::new(Kind::Zombie, 0.0, 4.0, 0.0, 1);
        assert_eq!(armor12(&z), 2.0); // adt.java:48 기본 방어 2
        z.equipment[3] = Some(Item::new(311, 1, 0)); // 다이아 흉갑 8
        assert_eq!(armor12(&z), 10.0);
        let w = Mob::new(Kind::Wither, 0.0, 4.0, 0.0, 1);
        assert_eq!(armor12(&w), 4.0); // abx.java:444
        let p = Mob::new(Kind::Pig, 0.0, 4.0, 0.0, 1);
        assert_eq!(armor12(&p), 0.0);
    }

    #[test]
    fn damage12_numbers() {
        // 좀비 방어 2·강도 0, 10 피해: up.a = 10 × (1 − clamp(2 − 10/2, 0.4, 20)/25) = 9.84
        let mut z = Mob::new(Kind::Zombie, 0.0, 4.0, 0.0, 1);
        let h = z.health;
        damage_entity12(&mut z, Source::Player { eid: 9 }, 10.0);
        assert!((h - z.health - 9.84).abs() < 1e-4, "{}", h - z.health);
        // 다이아 흉갑: 방어 10·강도 2 → 10 × (1 − (10 − 10/2.5)/25) = 7.6
        let mut z = Mob::new(Kind::Zombie, 0.0, 4.0, 0.0, 1);
        z.equipment[3] = Some(Item::new(311, 1, 0));
        let h = z.health;
        damage_entity12(&mut z, Source::Player { eid: 9 }, 10.0);
        assert!((h - z.health - 7.6).abs() < 1e-4, "{}", h - z.health);
        // 막을 수 없는 피해(공허)는 갑옷을 건너뜀
        let mut z = Mob::new(Kind::Zombie, 0.0, 4.0, 0.0, 1);
        let h = z.health;
        damage_entity12(&mut z, Source::OutOfWorld, 4.0);
        assert_eq!(h - z.health, 4.0);
    }

    #[test]
    fn knockback12_ground_only_vertical() {
        let mut p = Mob::new(Kind::Pig, 0.0, 4.0, 0.0, 1);
        p.b.on_ground = true;
        p.b.vel = DVec3::new(0.0, 0.0, 0.0);
        knock_back12_s(&mut p, 0.4, 1.0, 0.0);
        assert!((p.b.vel.x + 0.4).abs() < 1e-6 && (p.b.vel.y - 0.4f32 as f64).abs() < 1e-6 && p.b.vel.z == 0.0);
        assert!(p.b.air_borne);
        // 공중: 세로는 그대로 (1.8.9 는 /2 + 0.4 였음)
        let mut p = Mob::new(Kind::Pig, 0.0, 4.0, 0.0, 1);
        p.b.on_ground = false;
        p.b.vel = DVec3::new(0.2, -0.3, 0.0);
        knock_back12_s(&mut p, 0.4, 0.0, -1.0);
        assert!((p.b.vel.x - 0.1).abs() < 1e-6 && p.b.vel.y == -0.3 && (p.b.vel.z - 0.4).abs() < 1e-6);
    }

    /// 몹 → 플레이어 넉백: 1.12 는 vp.a(vg, 0.4, dx, dz) — 공중이면 세로 없음, 1.8.9 는 늘 /2 + 0.4
    fn zombie_hits(tag: &str, on12: bool, on_ground: bool) -> DVec3 {
        let mut srv = crate::server::test_server(tag, 2);
        set_v12(on12);
        let (conn, _rx) = crate::conn::Conn::test();
        let mut p = crate::player::Player::new(100, "p".into(), 100, conn);
        p.joined = true;
        p.x = 0.5;
        p.y = 4.0;
        p.z = 0.5;
        p.on_ground = on_ground;
        p.health = 20.0;
        srv.players.push(p);
        let mut z = Mob::new(Kind::Zombie, 2.5, 4.0, 0.5, 1);
        z.eid = 200;
        srv.mobs.list.push(z);
        mob_attack(&mut srv, 200, 100, 3.0, 0, 0);
        set_v12(false);
        srv.players[0].vel
    }

    #[test]
    fn mob_knocks_player_12() {
        // 좀비가 +x 쪽: 플레이어는 −x 로 0.4
        let v = zombie_hits("v12mobkb_air", true, false);
        assert!((v.x + 0.4).abs() < 1e-6 && v.y == 0.0 && v.z.abs() < 1e-6, "{v:?}");
        let v = zombie_hits("v12mobkb_ground", true, true);
        assert!((v.x + 0.4).abs() < 1e-6 && (v.y - 0.4f32 as f64).abs() < 1e-6, "{v:?}");
        // 1.8.9 는 공중이어도 위로 0.4 (그대로)
        let v = zombie_hits("v12mobkb_189", false, false);
        assert!((v.x + 0.4).abs() < 1e-6 && (v.y - 0.4f32 as f64).abs() < 1e-6, "{v:?}");
    }
}
