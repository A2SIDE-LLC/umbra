//! 1.9 전투 (1.12.2 서버 규칙) — `SrvVer::V1_12_2` 일 때만 부른다. 차이 지도: docs/lanes/isrv-v1122.md §2·§3.
//! 대조한 정품 1.12.2 서버 클래스: aed.f(vg) attackTargetEntityWithCurrentItem · aed.n/dr/ds (쿨다운) · aed.B_ (aE++, 손 바뀜 ds) ·
//! oq.a(ub) swingArm(ds) · vp.a(vg,float,double,double) knockBack · vp.b/c(ur,float) 방어·저항·보호 · up(CombatRules) ·
//! alw.a(int,ur) 보호 인챈트 · alh.a(int,vu) 날카로움 · ajy/agy/ajb/ajn/aim·ahq 무기·도구 수정자 · ain.a(ToolMaterial) ·
//! agv.a(ArmorMaterial) · uz/uw 힘·나약함 · afp FoodStats · aik 황금 사과 · ur 기본 허기 0.1.

use crate::proto::{Item, Out};
use crate::server::Server;

/// 이 서버가 1.12.2 규칙인가
pub fn on(srv: &Server) -> bool {
    srv.props.ver.v19()
}

/// 플레이어마다 1.12 상태 (player.rs 의 `v12` 칸)
#[derive(Clone, Debug, Default)]
pub struct PlayerV12 {
    /// aE ticksSinceLastSwing
    pub swing: i32,
    /// bV 지난 틱의 주손 (id, 손상값)
    pub main: Option<(i16, i16)>,
    /// 마지막으로 보낸 속성 (공격 속도 · 갑옷 칸별 · 강도) — 바뀌면 다시 S20
    pub sent: Option<Vec<u64>>,
    /// 지난 틱 끝 위치 (J - I: 이번 틱에 걸은 거리)
    pub tick_xz: Option<(f64, f64)>,
    /// 아이템 쿨다운 (aio CooldownTracker): (아이템, 끝 틱)
    pub cooldowns: Vec<(i16, u64)>,
    /// vp.cH() getActiveHand == OFF_HAND: `using` 가 보조손 것인가 (shield.rs)
    pub using_off: bool,
    /// vp 깃발 7 isElytraFlying (elytra.rs)
    pub fall_flying: bool,
    /// vp.bq ticksElytraFlying
    pub fly_ticks: u32,
    /// pa.s·t·u: 이번 틱 시작 때 탄 보트 자리 (boat.rs vehicle_move)
    pub veh_start: Option<(f64, f64, f64)>,
    /// 노 젓기 (보트 eid, 왼쪽, 오른쪽) — afd e[0]·e[1]
    pub paddles: Option<(i32, bool, bool)>,
    /// 1.12.2 S08/0x2F 텔레포트 번호 (wire.rs S2c.tp 와 동기)
    pub tp_id: i32,
    /// 마지막으로 확인된 0x00 ConfirmTeleport 번호
    pub tp_confirmed: i32,
}

/// 1.12.2 0x00 ConfirmTeleport: 보낸 tp_id 와 맞으면 teleport_pending 해제
pub fn confirm_teleport(srv: &mut crate::server::Server, i: usize, tp_id: i32) {
    let p = &mut srv.players[i];
    if tp_id > 0 && tp_id == p.v12.tp_id {
        p.v12.tp_confirmed = tp_id;
        p.teleport_pending = None;
    }
}

// ───────── 무기·도구 수정자 ─────────

/// ain.a ToolMaterial 순번 (0 나무 1 돌 2 철 3 다이아 4 금) 과 종류
fn tool(id: i16) -> Option<(char, usize)> {
    let mat = |w, s, i, d, g| match id {
        x if x == w => Some(0),
        x if x == s => Some(1),
        x if x == i => Some(2),
        x if x == d => Some(3),
        x if x == g => Some(4),
        _ => None,
    };
    if let Some(m) = mat(268, 272, 267, 276, 283) {
        return Some(('s', m));
    }
    if let Some(m) = mat(271, 275, 258, 279, 286) {
        return Some(('a', m));
    }
    if let Some(m) = mat(270, 274, 257, 278, 285) {
        return Some(('p', m));
    }
    if let Some(m) = mat(269, 273, 256, 277, 284) {
        return Some(('v', m));
    }
    if let Some(m) = mat(290, 291, 292, 293, 294) {
        return Some(('h', m));
    }
    None
}

/// ain.a.c() getAttackDamage (나무 0 돌 1 철 2 다이아 3 금 0)
const MAT_DMG: [f32; 5] = [0.0, 1.0, 2.0, 3.0, 0.0];

/// 주손 아이템의 (공격력 수정, 공격 속도 수정) — op 0 「Weapon/Tool modifier」. 없으면 None (기본 1 · 4)
pub fn weapon_mods(held: Option<&Item>) -> Option<(f32, f32)> {
    let (k, m) = tool(held?.id)?;
    Some(match k {
        // ajy: this.a = 3.0F + c(), 속도 -2.4F
        's' => (3.0 + MAT_DMG[m], -2.4),
        // agy: f[] = {6,8,8,8,6}, n[] = {-3.2,-3.2,-3.1,-3.0,-3.0} (재질 순번)
        'a' => ([6.0, 8.0, 8.0, 8.0, 6.0][m], [-3.2, -3.2, -3.1, -3.0, -3.0][m]),
        // ajb: super(1.0F, -2.8F) → ahq: b = 1.0 + c()
        'p' => (1.0 + MAT_DMG[m], -2.8),
        // ajn: super(1.5F, -3.0F)
        'v' => (1.5 + MAT_DMG[m], -3.0),
        // aim (괭이): 공격력 0, 속도 b - 4 = (c() + 1) - 4
        _ => (0.0, MAT_DMG[m] + 1.0 - 4.0),
    })
}

/// generic.attackDamage 값: 1 + 무기 + 힘 3×(L+1) + 나약함 -4×(L+1) (모두 op 0, uw.a), 0..2048 자르기
pub fn attack_damage(srv: &Server, i: usize) -> f32 {
    let eid = srv.players[i].eid;
    let held = srv.players[i].inv.held_item();
    let mut v = 1.0f64 + weapon_mods(held).map(|w| w.0 as f64).unwrap_or(0.0);
    if let Some(a) = crate::potion::amplifier(eid, 5) {
        v += 3.0 * (a + 1) as f64;
    }
    if let Some(a) = crate::potion::amplifier(eid, 18) {
        v += -4.0 * (a + 1) as f64;
    }
    v.clamp(0.0, 2048.0) as f32
}

/// generic.attackSpeed 값: 4 + 무기 (op 0) — 물약 없을 때
pub fn attack_speed(held: Option<&Item>) -> f64 {
    4.0 + weapon_mods(held).map(|w| w.1 as f64).unwrap_or(0.0)
}

/// ---- isrv12c ---- uz 서둘러(3) AF8B6E3F… +0.1F · 피로(4) 55FCED67… −0.1F, op 2, uz.a(int, we) = 값 × (L+1)
const HASTE_UUID: u128 = 0xAF8B6E3F_3328_4C0A_AA36_5BA2BB9DBEF3;
const FATIGUE_UUID: u128 = 0x55FCED67_E92A_486E_9800_B47F202C4386;

fn potion_speed_mods(eid: i32) -> Vec<(u128, f64)> {
    let mut v = Vec::new();
    if let Some(a) = crate::potion::amplifier(eid, 3) {
        v.push((HASTE_UUID, 0.1f32 as f64 * (a + 1) as f64));
    }
    if let Some(a) = crate::potion::amplifier(eid, 4) {
        v.push((FATIGUE_UUID, -0.1f32 as f64 * (a + 1) as f64));
    }
    v
}

/// ---- isrv12c ---- tx.g(): (기본 + op 0) → op 2 마다 × (1 + 값), 0..1024 (adh.g RangedAttribute)
pub fn attack_speed_of(eid: i32, held: Option<&Item>) -> f64 {
    let mut v = attack_speed(held);
    for (_, m) in potion_speed_mods(eid) {
        v *= 1.0 + m;
    }
    v.clamp(0.0, 1024.0)
}

/// aed.dr() getCooldownPeriod = 1 / 공격속도 × 20
pub fn cooldown_period(speed: f64) -> f32 {
    (1.0 / speed * 20.0) as f32
}

/// aed.n(f) getCooledAttackStrength = clamp((aE + f) / dr, 0, 1)
pub fn strength(swing: i32, speed: f64, f: f32) -> f32 {
    ((swing as f32 + f) / cooldown_period(speed)).clamp(0.0, 1.0)
}

/// alh.a(int, vu): 날카로움 1 + max(0, L-1)×0.5, 강타·살충 L×2.5 (대상 종류가 맞을 때)
pub fn damage_bonus(held: Option<&Item>, undead: bool, arthropod: bool) -> f32 {
    let lv = |id| crate::enchant::level(held, id);
    let mut f = 0.0;
    let s = lv(16);
    if s > 0 {
        f += 1.0 + (s - 1).max(0) as f32 * 0.5;
    }
    if undead {
        f += lv(17) as f32 * 2.5;
    }
    if arthropod {
        f += lv(18) as f32 * 2.5;
    }
    f
}

// ───────── 방어 ─────────

/// up.a(float, float, float) getDamageAfterAbsorb: 피해 × (1 - clamp(방어 - 피해/(2 + 강도/4), 방어×0.2, 20)/25)
pub fn after_armor(dmg: f32, armor: f32, tough: f32) -> f32 {
    let f = 2.0 + tough / 4.0;
    let g = (armor - dmg / f).clamp(armor * 0.2, 20.0);
    dmg * (1.0 - g / 25.0)
}

/// up.a(float, float) getDamageAfterMagicAbsorb
pub fn after_magic(dmg: f32, epf: f32) -> f32 {
    let f = epf.clamp(0.0, 20.0);
    dmg * (1.0 - f / 25.0)
}

/// agv.a.e (다이아) 강도 2.0, 나머지 0 — 298..317 의 다이아 칸 310..313
pub fn toughness(armor: &[Option<Item>]) -> f32 {
    armor.iter().flatten().filter(|a| (310..=313).contains(&a.id)).count() as f32 * 2.0
}

/// alw.a(int, ur) 를 갑옷 전부 더한 것 (alm.a(Iterable, ur)) — 무작위 없음 (1.8.9 는 ½~1 무작위)
pub fn protection_epf(armor: &[Option<Item>], h: crate::enchant::Hurt) -> i32 {
    use crate::enchant::Hurt;
    if h == Hurt::Void {
        return 0; // ur.g() canHarmInCreative → 0
    }
    let mut n = 0;
    for a in armor.iter().flatten() {
        let lv = |id| crate::enchant::level(Some(a), id);
        n += lv(0);
        n += match h {
            Hurt::Fire => lv(1) * 2,
            Hurt::Fall => lv(2) * 3,
            Hurt::Explosion => lv(3) * 2,
            Hurt::Projectile => lv(4) * 2,
            _ => 0,
        };
    }
    n
}

/// vp.a(vg, float, double, double) knockBack (1.12): 가로 /2 후 비율×세기를 빼고, **땅 위일 때만** 세로 /2 + 세기 (≤ 0.4)
pub fn knockback(prev: crate::mob::phys::DVec3, mut x: f64, mut z: f64, strength: f32, on_ground: bool, rnd: &mut impl FnMut() -> f64) -> crate::mob::phys::DVec3 {
    // vp.a(ur, float): dx·dz 가 너무 작으면 (Math.random() - Math.random()) × 0.01
    while x * x + z * z < 1.0e-4 {
        x = (rnd() - rnd()) * 0.01;
        z = (rnd() - rnd()) * 0.01;
    }
    let f = ((x * x + z * z) as f32).sqrt() as f64;
    let s = strength as f64;
    let mut v = prev;
    v.x /= 2.0;
    v.z /= 2.0;
    v.x -= x / f * s;
    v.z -= z / f * s;
    if on_ground {
        v.y /= 2.0;
        v.y += s;
        if v.y > 0.4f32 as f64 {
            v.y = 0.4f32 as f64;
        }
    }
    v
}

/// 플레이어가 맞을 때 (vp.a(ur, float) 안) 때린 쪽으로의 넉백: 1.12.2 서버면 a(vg, 0.4, dx, dz) (땅에 있을 때만 위로),
/// 아니면 1.8.9 pr.a(pk, float, double, double) (늘 /2 + 0.4) — 몹·폭발·물약·화염구·드래곤·화살 공통
pub fn player_hurt_knockback(srv: &Server, i: usize, prev: crate::mob::phys::DVec3, dx: f64, dz: f64, rnd: &mut impl FnMut() -> f64) -> crate::mob::phys::DVec3 {
    if on(srv) {
        knockback(prev, dx, dz, 0.4, srv.players[i].on_ground, rnd)
    } else {
        crate::player_phys::knockback(prev, dx, dz, rnd)
    }
}

// ───────── 틱 ─────────

/// aed.B_ 의 aE++ · 손 바뀜이면 ds() · 속성 동기화 (watched: attackSpeed·armor·armorToughness — adh .a(true))
pub fn player_tick(srv: &mut Server, i: usize) {
    let cur = srv.players[i].inv.held_item().map(|h| (h.id, h.damage));
    let p = &mut srv.players[i];
    p.v12.swing += 1;
    if p.v12.main != cur {
        // aip.d(a, b) areItemsEqualIgnoreDurability: 같은 아이템 + (닳는 것이면 손상값 무시, 아니면 같은 메타)
        let same = match (p.v12.main, cur) {
            (Some(a), Some(b)) => a.0 == b.0 && (crate::block::item(a.0 as i32).is_some_and(|r| r.max_damage > 0) || a.1 == b.1),
            (None, None) => true,
            _ => false,
        };
        if !same {
            p.v12.swing = 0;
        }
        p.v12.main = cur;
    }
    p.v12.tick_xz = Some((p.x, p.z));
    let now = srv.tick;
    let p = &mut srv.players[i];
    p.v12.cooldowns.retain(|c| c.1 > now);
    sync_attrs(srv, i);
    // vp.n() 안 vp.r(): 겉날개 깃발 검사·내구도 (그 뒤 vp.B_ 끝의 bq++ 까지 함께)
    crate::v1122::elytra::tick(srv, i);
    crate::v1122::boat::tick_start(srv, i);
    // aed.B_ 117 super.B_() → vp.B_ → vp.n(): 서버 쪽 한 틱 물리 (속도·onGround)
    crate::player_phys::v1122_tick(srv, i);
}

/// oq.a(ub) swingArm → ds()
pub fn on_swing(srv: &mut Server, i: usize) {
    srv.players[i].v12.swing = 0;
}

/// ItemArmor 수정자 UUID (agv: 발·다리·가슴·머리 순) — isrv 갑옷 칸은 0 머리 1 가슴 2 다리 3 발
const ARMOR_UUID: [u128; 4] = [0x2AD3F246_FEE1_4E67_B886_69FD380BB150, 0x9F3D476D_C118_4544_8365_64846904B48E, 0xD8499B04_0E66_4726_AB29_64469D734E0D, 0x845DB27C_C624_495F_8C9F_6020A9A58B6B];
/// ain.i ATTACK_SPEED_MODIFIER
const SPEED_UUID: u128 = 0xFA233E1C_4180_4865_B01B_BCCE9785ACA3;

fn sync_attrs(srv: &mut Server, i: usize) {
    let p = &srv.players[i];
    let held = p.inv.held_item();
    let speed_mod = weapon_mods(held).map(|w| w.1 as f64);
    let armor: Vec<(f64, f64)> = p.inv.armor.iter().map(|a| match a {
        Some(a) if (298..=317).contains(&a.id) => (crate::items::armor_points(a.id) as f64, if (310..=313).contains(&a.id) { 2.0 } else { 0.0 }),
        _ => (0.0, 0.0),
    }).collect();
    let pot = potion_speed_mods(p.eid);
    let key: Vec<u64> = std::iter::once(speed_mod.unwrap_or(f64::NAN).to_bits())
        .chain(pot.iter().map(|m| m.1.to_bits())).chain(armor.iter().flat_map(|a| [a.0.to_bits(), a.1.to_bits()])).collect();
    if p.v12.sent.as_ref() == Some(&key) {
        return;
    }
    // kv (S20 형식 같음): 속성 3개 — 기본값 + 수정자 (op 0)
    let mut o = Out::id(0x20);
    o.varint(p.eid).i32(3);
    o.string("generic.attackSpeed").f64(4.0);
    // ---- isrv12c ---- + 물약 수정자 (op 2)
    o.varint(speed_mod.is_some() as i32 + pot.len() as i32);
    if let Some(m) = speed_mod {
        o.uuid(SPEED_UUID).f64(m).u8(0);
    }
    for (u, m) in &pot {
        o.uuid(*u).f64(*m).u8(2);
    }
    for (k, (name, idx)) in [("generic.armor", 0), ("generic.armorToughness", 1)].into_iter().enumerate() {
        let _ = k;
        o.string(name).f64(0.0);
        let mods: Vec<(u128, f64)> = armor.iter().enumerate().filter(|(_, a)| (if idx == 0 { a.0 } else { a.1 }) != 0.0).map(|(s, a)| (ARMOR_UUID[s], if idx == 0 { a.0 } else { a.1 })).collect();
        o.varint(mods.len() as i32);
        for (u, v) in mods {
            o.uuid(u).f64(v).u8(0);
        }
    }
    let p = &mut srv.players[i];
    p.conn.send(o);
    p.v12.sent = Some(key);
}

// ───────── 아이템 쿨다운 (aio · SetCooldown 0x17) ─────────

/// 쿨다운 중인가
pub fn cooling(srv: &Server, i: usize, item: i16) -> bool {
    srv.players[i].v12.cooldowns.iter().any(|c| c.0 == item && c.1 > srv.tick)
}

/// aio.a(ain, int) + oq 의 iv 패킷 (1.12 전용 — 와이어 0xF0 으로 그대로 감싼다)
pub fn set_cooldown(srv: &mut Server, i: usize, item: i16, ticks: i32) {
    let end = srv.tick + ticks as u64;
    let p = &mut srv.players[i];
    p.v12.cooldowns.retain(|c| c.0 != item);
    p.v12.cooldowns.push((item, end));
    let mut o = Out::id(0x17);
    o.varint(item as i32).varint(ticks);
    p.conn.send(super::wire::raw12(o));
}

// ───────── 황금 사과 (aik.a(aip, amu, aed)) ─────────

/// 1.12 황금 사과 효과. 처리했으면 true (1.8.9 food_fx 를 건너뜀)
pub fn golden_apple(srv: &mut Server, i: usize, it: &Item) -> bool {
    if it.id != 322 {
        return false;
    }
    let fx = |id, dur, amp| crate::potion::Effect { id, amp, dur, ambient: false, particles: true };
    if it.damage > 0 {
        crate::potion::add(srv, i, fx(10, 400, 1));
        crate::potion::add(srv, i, fx(11, 6000, 0));
        crate::potion::add(srv, i, fx(12, 6000, 0));
        crate::potion::add(srv, i, fx(22, 2400, 3));
    } else {
        crate::potion::add(srv, i, fx(10, 100, 1));
        crate::potion::add(srv, i, fx(22, 2400, 0));
    }
    true
}

// ───────── 배고픔 (afp.a(aed)) ─────────

/// afp.a(aed) 의 회복 갈래 (소모 4 넘김은 1.8.9 와 같아 부르는 쪽이 한다). 돌려주는 값: (회복량, 굶주림 피해 여부)
pub fn food_regen(p: &mut crate::player::Player, regen: bool, difficulty: u8) -> (f32, bool) {
    let hurt = p.health > 0.0 && p.health < 20.0; // aed.dj() shouldHeal
    if regen && p.saturation > 0.0 && hurt && p.food >= 20 {
        p.food_timer += 1;
        if p.food_timer >= 10 {
            let f = p.saturation.min(6.0);
            // afp.a(float) addExhaustion: min(c + f, 40)
            p.exhaustion = (p.exhaustion + f).min(40.0);
            p.food_timer = 0;
            return (f / 6.0, false);
        }
    } else if regen && p.food >= 18 && hurt {
        p.food_timer += 1;
        if p.food_timer >= 80 {
            p.exhaustion = (p.exhaustion + 6.0).min(40.0);
            p.food_timer = 0;
            return (1.0, false);
        }
    } else if p.food <= 0 {
        p.food_timer += 1;
        if p.food_timer >= 80 {
            let starve = p.health > 10.0 || difficulty == 3 || (p.health > 1.0 && difficulty == 2);
            p.food_timer = 0;
            return (0.0, starve);
        }
    } else {
        p.food_timer = 0;
    }
    (0.0, false)
}

// ───────── 때리기 (aed.f(vg)) ─────────

fn sound(srv: &Server, i: usize, name: &str) {
    let (x, y, z) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
    // this.l.a(null, x, y, z, 소리, bK() PLAYERS, 1, 1) — 때린 사람 포함 모두
    crate::mob::sound_except(srv, None, name, x, y, z, 1.0, 1.0);
}

fn particle(srv: &Server, id: i32, x: f64, y: f64, z: f64, ox: f32, oy: f32, oz: f32, speed: f32, count: i32) {
    // jg (S2A 와 형식 같음): 1.12 입자 번호 (fj: 44 damageIndicator · 45 sweepAttack)
    let mut o = Out::id(0x2A);
    o.i32(id).bool(false).f32(x as f32).f32(y as f32).f32(z as f32).f32(ox).f32(oy).f32(oz).f32(speed).i32(count);
    srv.broadcast(o);
}

/// 같은 팀인가 (vg.r(vg) isOnSameTeam — 점수판 팀이 같으면)
fn same_team(srv: &Server, a: usize, b: usize) -> bool {
    match (srv.scoreboard.team_of(&srv.players[a].name), srv.scoreboard.team_of(&srv.players[b].name)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

/// 플레이어 t 의 속도 넉백을 적용하고 S12 (oq 이고 ai(velocityChanged) 면 kf 를 보내고 되돌림 — aed.f 의 「☃ instanceof oq && ☃.D」)
fn send_velocity(srv: &mut Server, t: usize, v: crate::mob::phys::DVec3, restore: crate::mob::phys::DVec3) {
    let c = |x: f64| (x.clamp(-3.9, 3.9) * 8000.0) as i16;
    let mut o = Out::id(0x12);
    o.varint(srv.players[t].eid).i16(c(v.x)).i16(c(v.y)).i16(c(v.z));
    srv.players[t].conn.send(o);
    srv.players[t].vel = restore;
}

/// aed.f(vg) — 대상이 플레이어일 때 (몹은 attack_mob)
pub fn attack_player(srv: &mut Server, i: usize, t: usize) {
    let held = srv.players[i].inv.held_item().cloned();
    let speed = attack_speed_of(srv.players[i].eid, held.as_ref());
    // ☃ = 공격력 속성, ☃x = 인챈트 (대상이 vp 면 그 creature 종류 — 플레이어는 vu.a 보통)
    let mut f = attack_damage(srv, i);
    let mut ench = damage_bonus(held.as_ref(), false, false);
    let s = strength(srv.players[i].v12.swing, speed, 0.5);
    f *= 0.2 + s * s * 0.8;
    ench *= s;
    // this.ds()
    srv.players[i].v12.swing = 0;
    if !(f > 0.0 || ench > 0.0) {
        return;
    }
    let strong = s > 0.9;
    let mut k = crate::enchant::level(held.as_ref(), 19);
    let mut kb_hit = false;
    if srv.players[i].sprinting && strong {
        sound(srv, i, "entity.player.attack.knockback");
        k += 1;
        kb_hit = true;
    }
    let crit = {
        let p = &srv.players[i];
        let feet = srv.world.get(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32) >> 4;
        let ladder = matches!(feet, 65 | 106);
        let blind = crate::potion::active(srv, i).iter().any(|e| e.id == 15);
        // L > 0 && !z && !m_() && !ao() && !실명 && !aS() (탐) && 대상 vp, 그리고 !aV() (달리기 아님)
        strong && p.fall > 0.0 && !p.on_ground && !ladder && !p.in_water && !blind && p.vehicle.is_none() && !p.sprinting
    };
    if crit {
        f *= 1.5;
    }
    f += ench;
    // 휩쓸기: 세기 > 0.9 · 치명 아님 · 넉백 공격 아님 · 땅 위 · (J - I) < cy() 걷는 속도 · 주손이 검(ajy)
    let sweep = {
        let p = &srv.players[i];
        let walked = p.v12.tick_xz.map(|(x, z)| ((p.x - x).powi(2) + (p.z - z).powi(2)).sqrt() * 0.6).unwrap_or(0.0);
        let move_speed = 0.1 * crate::attr_sync::speed_modifiers(srv, i).iter().fold(1.0, |m, x| if x.op == 2 { m * (1.0 + x.amount) } else { m });
        strong && !crit && !kb_hit && p.on_ground && walked < move_speed && held.as_ref().is_some_and(|h| tool(h.id).is_some_and(|t| t.0 == 's'))
    };
    let hp_before = srv.players[t].health;
    // 발화 (alm.c): 대상이 안 타고 있으면 i(1) — 실패하면 끔
    let fire = crate::enchant::level(held.as_ref(), 20);
    let mut lit = false;
    if fire > 0 && srv.players[t].fire <= 0 {
        lit = true;
        srv.players[t].fire = 20;
    }
    let prev = srv.players[t].vel;
    let json = crate::death_msg::json("player", &serde_json::to_string(&srv.players[t].name).unwrap(), &serde_json::to_string(&srv.players[i].name).unwrap(), held.as_ref());
    let pe = srv.players[i].eid;
    let res = if crate::combat::can_attack_player(srv, t, i) {
        crate::v5::event::set_attacker(pe); // ---- mods v6 서버 ----
        crate::v1122::shield::set_player(srv, i);
        crate::tick::hurt_ex(srv, t, f, &json, true)
    } else {
        None
    };
    let Some(flag) = res else {
        sound(srv, i, "entity.player.attack.nodamage");
        if lit {
            srv.players[t].fire = 0;
        }
        return;
    };
    let yaw = srv.players[i].yaw * std::f32::consts::PI / 180.0;
    let (sy, cy) = (crate::mob::phys::mc_sin(yaw) as f64, crate::mob::phys::mc_cos(yaw) as f64);
    // 맞기 넉백 (vp.a(ur, float) 안: flag 일 때 knockBack(때린 쪽, 0.4, dx, dz))
    let mut v = prev;
    let tg = srv.players[t].on_ground;
    if flag {
        let (dx, dz) = (srv.players[i].x - srv.players[t].x, srv.players[i].z - srv.players[t].z);
        let mut r = crate::jrand::JRandom::new(srv.tick as i64 ^ srv.players[t].eid as i64);
        v = knockback(v, dx, dz, 0.4, tg, &mut || r.next_double());
    }
    if k > 0 {
        // ((vp)☃).a(this, k × 0.5, sin(yaw), -cos(yaw)), 때린 쪽 s·u ×0.6, f(false)
        v = knockback(v, sy, -cy, k as f32 * 0.5, tg, &mut || 0.0);
        srv.players[i].vel.x *= 0.6;
        srv.players[i].vel.z *= 0.6;
        crate::attr_sync::set_sprinting(srv, i, false);
    }
    if sweep {
        // alm.a(aed) 휩쓸기 날: L/(L+1)
        let sl = crate::enchant::level(held.as_ref(), 22);
        let ratio = if sl > 0 { sl as f32 / (sl + 1) as f32 } else { 0.0 };
        let dmg = 1.0 + ratio * f;
        let tb = srv.players[t].bb().grow(1.0, 0.25, 1.0);
        let (ax, ay, az) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
        let near: Vec<usize> = (0..srv.players.len())
            .filter(|&o| o != i && o != t && !srv.players[o].dead && !srv.players[o].spectator() && srv.players[o].bb().intersects(&tb) && !same_team(srv, i, o))
            .filter(|&o| {
                let q = &srv.players[o];
                (q.x - ax).powi(2) + (q.y - ay).powi(2) + (q.z - az).powi(2) < 9.0
            })
            .collect();
        for o in near {
            let pv = srv.players[o].vel;
            let og = srv.players[o].on_ground;
            let nv = knockback(pv, sy, -cy, 0.4, og, &mut || 0.0);
            srv.players[o].vel = nv;
            let jo = crate::death_msg::json("player", &serde_json::to_string(&srv.players[o].name).unwrap(), &serde_json::to_string(&srv.players[i].name).unwrap(), held.as_ref());
            if crate::combat::can_attack_player(srv, o, i) {
                crate::v5::event::set_attacker(pe);
                crate::v1122::shield::set_player(srv, i);
                if crate::tick::hurt_ex(srv, o, dmg, &jo, true) == Some(true) {
                    let (dx, dz) = (ax - srv.players[o].x, az - srv.players[o].z);
                    let mut r = crate::jrand::JRandom::new(srv.tick as i64 ^ srv.players[o].eid as i64);
                    let nv2 = knockback(srv.players[o].vel, dx, dz, 0.4, og, &mut || r.next_double());
                    srv.players[o].vel = nv2;
                }
            }
            // 트래커가 ai(velocityChanged) 를 보고 kf 를 보낸다 — 여기선 바로
            let vv = srv.players[o].vel;
            send_velocity(srv, o, vv, vv);
        }
        sweep_mobs(srv, i, &tb, None, dmg, sy, cy);
        sound(srv, i, "entity.player.attack.sweep");
        // cX() spawnSweepParticles: (x - sin(yaw), y + 높이×0.5, z + cos(yaw)), 개수 0, d0 = -sin, …
        let (px, py, pz) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
        particle(srv, 45, px - sy, py + 1.8 * 0.5, pz + cy, -sy as f32, 0.0, cy as f32, 0.0, 0);
    }
    if flag || k > 0 {
        send_velocity(srv, t, v, prev);
    } else {
        srv.players[t].vel = v;
    }
    let teid = srv.players[t].eid;
    if crit {
        sound(srv, i, "entity.player.attack.crit");
        let mut o = Out::id(0x0B);
        o.varint(teid).u8(4);
        srv.broadcast(o);
    }
    if !crit && !sweep {
        sound(srv, i, if strong { "entity.player.attack.strong" } else { "entity.player.attack.weak" });
    }
    if ench > 0.0 {
        let mut o = Out::id(0x0B);
        o.varint(teid).u8(5);
        srv.broadcast(o);
    }
    #[cfg(feature = "mods")]
    crate::v5::srvitem::on_hit_entity(srv, i, teid);
    crate::mob::living::damage_held_pub(srv, i);
    // 준 피해 = 맞기 전 체력 - 지금 (qs.y damageDealt ×10)
    let dealt = hp_before - srv.players[t].health;
    srv.add_stat(i, "stat.damageDealt", (dealt * 10.0).round() as i32);
    if fire > 0 {
        srv.players[t].fire = srv.players[t].fire.max(fire * 4 * 20);
    }
    if dealt > 2.0 {
        let (x, y, z) = (srv.players[t].x, srv.players[t].y, srv.players[t].z);
        particle(srv, 44, x, y + 1.8 * 0.5, z, 0.1, 0.0, 0.1, 0.2, (dealt as f64 * 0.5) as i32);
    }
    if srv.players[t].dead {
        srv.add_stat(i, "stat.playerKills", 1);
        let (kn, vn) = (srv.players[i].name.clone(), srv.players[t].name.clone());
        crate::scoreboard::on_kill(srv, &kn, &vn, true);
    }
    // this.a(0.1F)
    srv.players[i].exhaustion += 0.1;
}

/// 휩쓸기 고리의 몹 몫: 대상 상자를 (1, 0.25, 1) 키운 안의 vp(살아 있는 몹), 때린 쪽과 거리² < 9.
/// 정품 순서 그대로 먼저 a(this, 0.4, sin, -cos) 넉백, 그다음 a(ur.a(this), 1 + 휩쓸기 비율 × f).
/// (CraftBukkit/Paper 는 피해 먼저·맞았을 때만 넉백 — 정품을 따른다)
fn sweep_mobs(srv: &mut Server, i: usize, tb: &crate::mob::phys::Aabb, skip: Option<i32>, dmg: f32, sy: f64, cy: f64) {
    let (ax, ay, az) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
    let pe = srv.players[i].eid;
    let near: Vec<i32> = srv
        .mobs
        .list
        .iter()
        .filter(|m| Some(m.eid) != skip && m.alive() && m.b.bb.intersects(tb))
        .filter(|m| (m.b.pos.x - ax).powi(2) + (m.b.pos.y - ay).powi(2) + (m.b.pos.z - az).powi(2) < 9.0)
        .map(|m| m.eid)
        .collect();
    for e in near {
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == e) {
            crate::mob::living::knock_back12_s(m, 0.4, sy, -cy);
        }
        crate::v5::event::set_attacker(pe);
        crate::mob::living::hurt_mob(srv, e, dmg, crate::mob::living::Source::Player { eid: pe }, None, None);
    }
}

/// aed.f(vg) — 대상이 몹(vp)일 때. 1.8.9 의 living::player_attack 거리 검사 다음에 갈라져 온다.
/// 숫자·순서는 attack_player 와 같고, 몹 쪽 피해·넉백은 living::damage_entity12·knock_back12 (vp.d·vp.a 894).
pub fn attack_mob(srv: &mut Server, i: usize, target: i32) {
    use crate::mob::living;
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == target) else { return };
    let held = srv.players[i].inv.held_item().cloned();
    let speed = attack_speed_of(srv.players[i].eid, held.as_ref());
    let kind = srv.mobs.list[mi].kind;
    let mut f = attack_damage(srv, i);
    // alm.a(co, vs): 대상 vp 의 cj() creature 종류 — 언데드(강타)·절지(살충)
    let mut ench = damage_bonus(held.as_ref(), crate::mob::effects::undead(kind), kind.arthropod());
    let s = strength(srv.players[i].v12.swing, speed, 0.5);
    f *= 0.2 + s * s * 0.8;
    ench *= s;
    srv.players[i].v12.swing = 0;
    if !(f > 0.0 || ench > 0.0) {
        return;
    }
    let strong = s > 0.9;
    let mut k = crate::enchant::level(held.as_ref(), crate::enchant::KNOCKBACK);
    let mut kb_hit = false;
    if srv.players[i].sprinting && strong {
        sound(srv, i, "entity.player.attack.knockback");
        k += 1;
        kb_hit = true;
    }
    let crit = {
        let p = &srv.players[i];
        let feet = srv.world.get(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32) >> 4;
        let ladder = matches!(feet, 65 | 106);
        let blind = crate::potion::active(srv, i).iter().any(|e| e.id == 15);
        strong && p.fall > 0.0 && !p.on_ground && !ladder && !p.in_water && !blind && p.vehicle.is_none() && !p.sprinting
    };
    if crit {
        f *= 1.5;
    }
    f += ench;
    let sweep = {
        let p = &srv.players[i];
        let walked = p.v12.tick_xz.map(|(x, z)| ((p.x - x).powi(2) + (p.z - z).powi(2)).sqrt() * 0.6).unwrap_or(0.0);
        let move_speed = 0.1 * crate::attr_sync::speed_modifiers(srv, i).iter().fold(1.0, |m, x| if x.op == 2 { m * (1.0 + x.amount) } else { m });
        strong && !crit && !kb_hit && p.on_ground && walked < move_speed && held.as_ref().is_some_and(|h| tool(h.id).is_some_and(|t| t.0 == 's'))
    };
    let hp_before = srv.mobs.list[mi].health;
    let was_alive = srv.mobs.list[mi].alive();
    // 발화 (alm.c): 대상이 안 타고 있으면(aR() = !isImmuneToFire && fire > 0 이 아님) i(1), 못 때리면 끔
    let fire = crate::enchant::level(held.as_ref(), crate::enchant::FIRE_ASPECT);
    let mut lit = false;
    {
        let m = &mut srv.mobs.list[mi];
        let immune = crate::mob::nether::fire_immune(m) || crate::mob::wither::fire_immune(m.kind) || crate::mob::m12::fire_immune(m.kind) || matches!(&m.x, crate::mob::Extra::V5(v) if v.def.fire_immune);
        if fire > 0 && !(!immune && m.fire > 0) {
            lit = true;
            living::set_fire(m, 1);
        }
    }
    let pe = srv.players[i].eid;
    crate::v5::event::set_attacker(pe);
    let ok = living::hurt_mob(srv, target, f, crate::mob::living::Source::Player { eid: pe }, None, None);
    if !ok {
        sound(srv, i, "entity.player.attack.nodamage");
        if lit {
            if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == target) {
                m.fire = 0;
            }
        }
        return;
    }
    let yaw = srv.players[i].yaw * std::f32::consts::PI / 180.0;
    let (sy, cy) = (crate::mob::phys::mc_sin(yaw) as f64, crate::mob::phys::mc_cos(yaw) as f64);
    if k > 0 {
        // ((vp)☃).a(this, k × 0.5, sin(yaw), -cos(yaw)); 때린 쪽 s·u ×0.6, f(false)
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == target) {
            living::knock_back12_s(m, k as f32 * 0.5, sy, -cy);
        }
        srv.players[i].vel.x *= 0.6;
        srv.players[i].vel.z *= 0.6;
        crate::attr_sync::set_sprinting(srv, i, false);
    }
    if sweep {
        let sl = crate::enchant::level(held.as_ref(), 22);
        let ratio = if sl > 0 { sl as f32 / (sl + 1) as f32 } else { 0.0 };
        let dmg = 1.0 + ratio * f;
        if let Some(tb) = srv.mobs.list.iter().find(|m| m.eid == target).map(|m| m.b.bb.grow(1.0, 0.25, 1.0)) {
            let (ax, ay, az) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
            let near: Vec<usize> = (0..srv.players.len())
                .filter(|&o| o != i && !srv.players[o].dead && !srv.players[o].spectator() && srv.players[o].bb().intersects(&tb) && !same_team(srv, i, o))
                .filter(|&o| {
                    let q = &srv.players[o];
                    (q.x - ax).powi(2) + (q.y - ay).powi(2) + (q.z - az).powi(2) < 9.0
                })
                .collect();
            for o in near {
                let og = srv.players[o].on_ground;
                srv.players[o].vel = knockback(srv.players[o].vel, sy, -cy, 0.4, og, &mut || 0.0);
                let jo = crate::death_msg::json("player", &serde_json::to_string(&srv.players[o].name).unwrap(), &serde_json::to_string(&srv.players[i].name).unwrap(), held.as_ref());
                if crate::combat::can_attack_player(srv, o, i) {
                    crate::v5::event::set_attacker(pe);
                    crate::v1122::shield::set_player(srv, i);
                    if crate::tick::hurt_ex(srv, o, dmg, &jo, true) == Some(true) {
                        let (dx, dz) = (ax - srv.players[o].x, az - srv.players[o].z);
                        let mut r = crate::jrand::JRandom::new(srv.tick as i64 ^ srv.players[o].eid as i64);
                        srv.players[o].vel = knockback(srv.players[o].vel, dx, dz, 0.4, og, &mut || r.next_double());
                    }
                }
                let vv = srv.players[o].vel;
                send_velocity(srv, o, vv, vv);
            }
            sweep_mobs(srv, i, &tb, Some(target), dmg, sy, cy);
        }
        sound(srv, i, "entity.player.attack.sweep");
        let (px, py, pz) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
        particle(srv, 45, px - sy, py + 1.8 * 0.5, pz + cy, -sy as f32, 0.0, cy as f32, 0.0, 0);
    }
    if crit {
        sound(srv, i, "entity.player.attack.crit");
        let mut o = Out::id(0x0B);
        o.varint(target).u8(4);
        living::watchers_send(srv, target, &o, Some(pe));
    }
    if !crit && !sweep {
        sound(srv, i, if strong { "entity.player.attack.strong" } else { "entity.player.attack.weak" });
    }
    if ench > 0.0 {
        let mut o = Out::id(0x0B);
        o.varint(target).u8(5);
        living::watchers_send(srv, target, &o, Some(pe));
    }
    // this.z(☃) setLastAttackedEntity — 몹이 플레이어를 기억하는 쪽 (1.8.9 와 같은 기록)
    crate::mob::more::note_player_hit(pe, target, srv.tick);
    #[cfg(feature = "mods")]
    crate::v5::srvitem::on_hit_entity(srv, i, target);
    living::damage_held_pub(srv, i);
    // 준 피해 = 맞기 전 체력 − 지금 (qs.y damageDealt ×10) · 발화 i(단계 × 4)
    let (hp_now, alive_now) = srv.mobs.list.iter().find(|m| m.eid == target).map(|m| (m.health, m.alive())).unwrap_or((0.0, false));
    let dealt = hp_before - hp_now;
    srv.add_stat(i, "stat.damageDealt", (dealt * 10.0).round() as i32);
    if fire > 0 {
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == target) {
            living::set_fire(m, fire * 4);
        }
    }
    if dealt > 2.0 {
        if let Some(m) = srv.mobs.list.iter().find(|m| m.eid == target) {
            let (x, y, z, h) = (m.b.pos.x, m.b.pos.y, m.b.pos.z, m.b.height as f64);
            particle(srv, 44, x, y + h * 0.5, z, 0.1, 0.0, 0.1, 0.2, (dealt as f64 * 0.5) as i32);
        }
    }
    // 죽였으면 onKillEntity (aed.a(vp)·b(vg,int)): mobKills·killEntity·점수판 — 1.12 는 업적 대신 발전과제(미구현)
    if was_alive && !alive_now {
        let pname = srv.players[i].name.clone();
        srv.add_stat(i, "stat.mobKills", 1);
        srv.add_stat(i, &format!("stat.killEntity.{}", kind.name()), 1);
        crate::scoreboard::on_kill(srv, &pname, &format!("{:?}", kind), false);
    }
    // this.a(0.1F)
    srv.players[i].exhaustion += 0.1;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 정품 1.12.2 숫자 대조 (손으로 계산한 aed.f 공식 — 다이아 검 공격력 7, 속도 1.6 → 쿨다운 12.5 틱)
    #[test]
    fn cooldown_numbers() {
        let sword = Item::new(276, 1, 0);
        assert_eq!(weapon_mods(Some(&sword)), Some((6.0, -2.4)));
        let speed = attack_speed(Some(&sword));
        assert!((speed - 1.6).abs() < 1e-6, "{speed}");
        assert!((cooldown_period(speed) - 12.5).abs() < 1e-4);
        // 맨손 4.0 → 5 틱
        assert_eq!(cooldown_period(attack_speed(None)), 5.0);
        // ---- isrv12c ---- 서둘러 II: 4 × (1 + 0.1F×2) · 피로 I 함께: × (1 − 0.1F)
        crate::potion::test_set(9001, 3, 1);
        let h = 0.1f32 as f64;
        assert_eq!(attack_speed_of(9001, None), 4.0 * (1.0 + h * 2.0));
        crate::potion::test_set(9001, 4, 0);
        assert_eq!(attack_speed_of(9001, None), 4.0 * (1.0 + h * 2.0) * (1.0 - h));
        // 바로 다시 때리기 (aE = 0): 세기 0.5/12.5 = 0.04 → 피해 7 × (0.2 + 0.0016×0.8)
        let s = strength(0, speed, 0.5);
        assert!((s - 0.04).abs() < 1e-6);
        let d = 7.0 * (0.2 + s * s * 0.8);
        assert!((d - 1.40896).abs() < 1e-4, "{d}");
        // 12 틱 기다림: (12.5)/12.5 = 1.0 → 7
        // 1.6 은 double 로 정확하지 않아 dr 가 12.5 ± ε (정품도 같은 계산) → 1.0 근처
        assert!((strength(12, speed, 0.5) - 1.0).abs() < 1e-5);
        // 도끼·곡괭이·삽·괭이 (정품 표)
        assert_eq!(weapon_mods(Some(&Item::new(279, 1, 0))), Some((8.0, -3.0)));
        assert_eq!(weapon_mods(Some(&Item::new(271, 1, 0))), Some((6.0, -3.2)));
        assert_eq!(weapon_mods(Some(&Item::new(258, 1, 0))), Some((8.0, -3.1)));
        assert_eq!(weapon_mods(Some(&Item::new(278, 1, 0))), Some((4.0, -2.8)));
        assert_eq!(weapon_mods(Some(&Item::new(277, 1, 0))), Some((4.5, -3.0)));
        assert_eq!(weapon_mods(Some(&Item::new(293, 1, 0))), Some((0.0, 0.0)));
        assert_eq!(weapon_mods(Some(&Item::new(290, 1, 0))), Some((0.0, -3.0)));
        assert_eq!(weapon_mods(Some(&Item::new(268, 1, 0))), Some((3.0, -2.4)));
        assert_eq!(weapon_mods(Some(&Item::new(1, 1, 0))), None);
    }

    #[test]
    fn armor_formula() {
        // 다이아 풀세트: 방어 20, 강도 8. 피해 7 → 2 + 8/4 = 4 → 20 - 7/4 = 18.25 → 7 × (1 - 18.25/25) = 1.89
        let d = after_armor(7.0, 20.0, 8.0);
        assert!((d - 1.89).abs() < 1e-5, "{d}");
        // 철 풀세트 15, 강도 0, 피해 10: 15 - 10/2 = 10 → 10 × 0.6 = 6
        assert!((after_armor(10.0, 15.0, 0.0) - 6.0).abs() < 1e-5);
        // 하한 방어×0.2: 피해 100, 방어 20 → max(20 - 100/4, 4) = 4 → 84
        assert!((after_armor(100.0, 20.0, 8.0) - 84.0).abs() < 1e-3);
        // 보호 IV 네 벌 = 16 → 1 - 16/25
        assert!((after_magic(10.0, 16.0) - 3.6).abs() < 1e-5);
        assert!((after_magic(10.0, 30.0) - 2.0).abs() < 1e-5, "20 에서 자름");
        assert_eq!(damage_bonus(None, false, false), 0.0);
    }

    #[test]
    fn knockback_air_vs_ground() {
        use crate::mob::phys::DVec3;
        let prev = DVec3::new(0.0, -0.0784, 0.0);
        let g = knockback(prev, 1.0, 0.0, 0.4, true, &mut || 0.0);
        // 세기 0.4 는 float (0.4f) 라 f64 로 0.40000000596…
        assert!((g.x + 0.4).abs() < 1e-6 && (g.y - (-0.0392 + 0.4)).abs() < 1e-6);
        let a = knockback(prev, 1.0, 0.0, 0.4, false, &mut || 0.0);
        assert_eq!(a.y, -0.0784, "공중이면 세로 그대로 (1.8.9 와 다름)");
    }

    #[test]
    fn food_fast_regen() {
        let (conn, rx) = crate::conn::Conn::test();
        std::mem::forget(rx);
        let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
        p.health = 10.0;
        p.food = 20;
        p.saturation = 5.0;
        let mut healed = 0.0;
        for _ in 0..10 {
            healed += food_regen(&mut p, true, 2).0;
        }
        // 10 틱째에 min(5, 6)/6 회복, 소모 5
        assert!((healed - 5.0 / 6.0).abs() < 1e-6);
        assert!((p.exhaustion - 5.0).abs() < 1e-6);
        // 배부름 18, 포만 0 → 80 틱에 1, 소모 6
        p.food = 18;
        p.saturation = 0.0;
        p.exhaustion = 0.0;
        let mut h = 0.0;
        for _ in 0..80 {
            h += food_regen(&mut p, true, 2).0;
        }
        assert_eq!(h, 1.0);
        assert_eq!(p.exhaustion, 6.0);
    }
}
