//! ---- fix12s-content ---- 1.12.2 남는 구름 (ve EntityAreaEffectCloud): 잔류 물약(aez 441) · 드래곤 화염구(aei) · 드래곤 불 뿜기(abp).
//! 1.8.9 서버는 이 길로 오지 않는다. 차원마다 따로 (`dim.rs Here.clouds12`), 저장하지 않는다 (정품은 청크에 AreaEffectCloud — 다른 점).
//!
//! - 추적 (ol): 160칸 · 주기 MAX (메타가 바뀔 때만) · 속도 보냄
//! - 생성 (os.c): S0E 3 (data 0) + 메타 6 반지름(float) · 7 색(VarInt) · 8 기다림(bool) · 9 입자 · 10·11 입자 인수
//!   isrv 안 1.8.9 메타 번호는 16..21 (v1122::meta 가 6..11 로 바꿈)
//! - 틱 (ve.B_): T ≥ 기다림+지속 → 사라짐 · T < 기다림 이면 기다림 메타만 · 반지름 += 틱당 (0.5 미만이면 사라짐) ·
//!   5틱마다 상자(반지름×2 × 0.5) 안 생물 중 수평 거리² ≤ 반지름² 이고 다시 걸기 표에 없는 것에 효과
//!   (물약 종류 효과는 시간 /4, 즉시 효과는 0.5 세기) → 다시 걸기 = T + 지연, 반지름 += 쓸 때, 지속 += 쓸 때

use crate::mob::phys::Aabb;
use crate::potion::Effect;
use crate::proto::Out;
use crate::server::Server;
use std::collections::{HashMap, HashSet};

static NEXT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(330_000_000);

/// fj 입자 번호
pub const MOB_SPELL: i32 = 15;
pub const DRAGON_BREATH: i32 = 42;

/// isrv 안 메타 번호 (→ 1.12 6..11)
pub const M_RADIUS: u8 = 16;
pub const M_COLOR: u8 = 17;
pub const M_WAIT: u8 = 18;
pub const M_PARTICLE: u8 = 19;

#[derive(Clone, Debug)]
pub struct Cloud {
    pub eid: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// 데이터 감시 a (기본 0.5 — 생성자 a(3.0F))
    pub radius: f32,
    /// 데이터 감시 b · ax (색을 직접 정했으면 효과 바뀌어도 그대로)
    pub color: i32,
    color_fixed: bool,
    pub particle: i32,
    /// g 물약 종류 이름 ("empty" 면 없음)
    pub potion: String,
    /// h 사용자 효과
    pub effects: Vec<Effect>,
    /// au 지속 600 · av 기다림 20 · aw 다시 걸기 20 · ay 쓸 때 지속 · az 쓸 때 반지름 · aA 틱당 반지름
    pub duration: i32,
    pub wait: i32,
    pub reapply: i32,
    pub dur_on_use: i32,
    pub radius_on_use: f32,
    pub radius_per_tick: f32,
    /// T ticksExisted
    pub age: i32,
    /// aB 주인 eid (드래곤 숨 담기는 주인이 드래곤이어야 — ahf)
    pub owner: Option<i32>,
    /// 주인이 엔드 드래곤인가 (ahf: y() instanceof abd)
    pub owner_dragon: bool,
    hit: HashMap<i32, i32>,
    waiting: bool,
    pub dead: bool,
    sent: (f32, i32, bool),
    watchers: HashSet<i32>,
}

impl Cloud {
    /// ve(amu, x, y, z): 반지름 3 · 입자 mobSpell
    pub fn new(x: f64, y: f64, z: f64) -> Cloud {
        Cloud {
            eid: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            x,
            y,
            z,
            radius: 3.0,
            color: 0,
            color_fixed: false,
            particle: MOB_SPELL,
            potion: "empty".into(),
            effects: Vec::new(),
            duration: 600,
            wait: 20,
            reapply: 20,
            dur_on_use: 0,
            radius_on_use: 0.0,
            radius_per_tick: 0.0,
            age: 0,
            owner: None,
            owner_dragon: false,
            hit: HashMap::new(),
            waiting: false,
            dead: false,
            sent: (f32::NAN, 0, false),
            watchers: HashSet::new(),
        }
    }

    /// ve.a(int) setColor
    pub fn set_color(&mut self, c: i32) {
        self.color_fixed = true;
        self.color = c;
    }

    /// ve.C() updateFixedColor: 종류 없고 효과 없으면 0, 아니면 aki.a(목록) 색
    fn refresh_color(&mut self) {
        if self.color_fixed {
            return;
        }
        let all = self.all_effects(false);
        self.color = if all.is_empty() { 0 } else { potion_color(&all) };
    }

    pub fn set_potion(&mut self, name: &str) {
        self.potion = name.trim_start_matches("minecraft:").to_string();
        self.refresh_color();
    }

    pub fn add_effect(&mut self, e: Effect) {
        self.effects.push(e);
        self.refresh_color();
    }

    /// 종류 효과 (quarter 면 시간 /4 — ve.B_ 의 new va(…, b() / 4, …)) + 사용자 효과
    fn all_effects(&self, quarter: bool) -> Vec<Effect> {
        let mut v: Vec<Effect> = type_effects(&self.potion).iter().map(|&(id, dur, amp)| Effect { id, amp, dur: if quarter { dur / 4 } else { dur }, ambient: false, particles: true }).collect();
        v.extend(self.effects.iter().cloned());
        v
    }

    /// setSize(반지름×2, 0.5) 상자
    pub fn bb(&self) -> Aabb {
        let r = self.radius as f64;
        Aabb::new(self.x - r, self.y, self.z - r, self.x + r, self.y + 0.5, self.z + r)
    }
}

/// akg 물약 종류 → (효과, 시간, 세기) (정품 akg 등록 표)
pub fn type_effects(name: &str) -> &'static [(i32, i32, i32)] {
    match name.trim_start_matches("minecraft:") {
        "night_vision" => &[(16, 3600, 0)],
        "long_night_vision" => &[(16, 9600, 0)],
        "invisibility" => &[(14, 3600, 0)],
        "long_invisibility" => &[(14, 9600, 0)],
        "leaping" => &[(8, 3600, 0)],
        "long_leaping" => &[(8, 9600, 0)],
        "strong_leaping" => &[(8, 1800, 1)],
        "fire_resistance" => &[(12, 3600, 0)],
        "long_fire_resistance" => &[(12, 9600, 0)],
        "swiftness" => &[(1, 3600, 0)],
        "long_swiftness" => &[(1, 9600, 0)],
        "strong_swiftness" => &[(1, 1800, 1)],
        "slowness" => &[(2, 1800, 0)],
        "long_slowness" => &[(2, 4800, 0)],
        "water_breathing" => &[(13, 3600, 0)],
        "long_water_breathing" => &[(13, 9600, 0)],
        "healing" => &[(6, 1, 0)],
        "strong_healing" => &[(6, 1, 1)],
        "harming" => &[(7, 1, 0)],
        "strong_harming" => &[(7, 1, 1)],
        "poison" => &[(19, 900, 0)],
        "long_poison" => &[(19, 1800, 0)],
        "strong_poison" => &[(19, 432, 1)],
        "regeneration" => &[(10, 900, 0)],
        "long_regeneration" => &[(10, 1800, 0)],
        "strong_regeneration" => &[(10, 450, 1)],
        "strength" => &[(5, 3600, 0)],
        "long_strength" => &[(5, 9600, 0)],
        "strong_strength" => &[(5, 1800, 1)],
        "weakness" => &[(18, 1800, 0)],
        "long_weakness" => &[(18, 4800, 0)],
        "luck" => &[(26, 6000, 0)],
        _ => &[],
    }
}

/// aki.a(Collection<va>) getPotionColorFromEffectList: 효과가 없으면 3694022, 아니면 입자 보이는 효과마다 (세기+1)번 평균
/// 정품 aip.b·aiy·aip 갈래 getItemStackDisplayName = I18n(akg.b(접두)) — 물약 373 `potion.effect.`·투척 438 `splash_potion.effect.`·
/// 잔류 441 `lingering_potion.effect.`·묻은 화살 440 `tipped_arrow.effect.`. akg.b 는 기본 이름(long_/strong_ 을 뗀 등록 이름),
/// 모르는 이름·태그 없음은 empty (akg.a 기본값). 글은 en_us 그대로.
pub fn display_name(item: &crate::proto::Item) -> String {
    let raw = item.tag.as_ref().map(|t| t.str("Potion").trim_start_matches("minecraft:").to_string()).unwrap_or_default();
    let base = raw.trim_start_matches("long_").trim_start_matches("strong_");
    let known = matches!(raw.as_str(), "empty" | "water" | "mundane" | "thick" | "awkward") || !type_effects(&raw).is_empty();
    let base = if known { base } else { "empty" };
    let words = |b: &str| b.split('_').map(|w| { let mut c = w.chars(); c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default() }).collect::<Vec<_>>().join(" ");
    let s = match (item.id, base) {
        (440, "empty") => "Uncraftable Tipped Arrow",
        (440, "water") => "Arrow of Splashing",
        (440, "mundane" | "thick" | "awkward") => "Tipped Arrow",
        (440, b) => return format!("Arrow of {}", words(b)),
        (_, "empty") => match item.id { 438 => "Splash Uncraftable Potion", 441 => "Lingering Uncraftable Potion", _ => "Uncraftable Potion" },
        (_, "water") => match item.id { 438 => "Splash Water Bottle", 441 => "Lingering Water Bottle", _ => "Water Bottle" },
        (_, b @ ("mundane" | "thick" | "awkward")) => {
            return format!("{} {}", words(b), match item.id { 438 => "Splash Potion", 441 => "Lingering Potion", _ => "Potion" });
        }
        (_, b) => return format!("{}Potion of {}", match item.id { 438 => "Splash ", 441 => "Lingering ", _ => "" }, words(b)),
    };
    s.to_string()
}

pub fn potion_color(effects: &[Effect]) -> i32 {
    if effects.is_empty() {
        return 3694022;
    }
    let (c, _) = crate::mob::effects::color_of(effects.iter());
    c
}

/// 즉시 효과 (uz.b() isInstant): 6 치유 · 7 피해 · (23 포화)
fn instant(id: i32) -> bool {
    matches!(id, 6 | 7 | 23)
}

/// ---- 잔류 물약 (aez.a(aip, akg)) ----
/// 반지름 3 · 쓸 때 −0.5 · 기다림 10 · 틱당 −반지름/지속 · 종류 · 사용자 효과 (aki.b) · CustomPotionColor
pub fn lingering(srv: &mut Server, x: f64, y: f64, z: f64, owner: i32, item: &crate::proto::Item) {
    let mut c = Cloud::new(x, y, z);
    c.owner = (owner != 0).then_some(owner);
    c.radius = 3.0;
    c.radius_on_use = -0.5;
    c.wait = 10;
    c.radius_per_tick = -c.radius / c.duration as f32;
    let tag = item.tag.as_ref();
    c.set_potion(tag.map(|t| t.str("Potion")).unwrap_or("empty"));
    if let Some(crate::nbt::Tag::List(_, l)) = tag.and_then(|t| t.get("CustomPotionEffects")) {
        for e in l.iter().filter_map(|e| e.compound()).filter_map(crate::potion::from_nbt) {
            c.add_effect(e);
        }
    }
    if let Some(col) = tag.filter(|t| t.has("CustomPotionColor")).map(|t| t.int("CustomPotionColor") as i32) {
        c.set_color(col);
    }
    srv.dims.here.clouds12.push(c);
}

/// 물약 아이템의 색 (aki.c(aip) getColor: CustomPotionColor 가 있으면 그것, 아니면 효과 목록 색 — 물이면 3694022 … 「empty」는 16253176)
pub fn item_color(item: &crate::proto::Item) -> i32 {
    let tag = item.tag.as_ref();
    if let Some(c) = tag.filter(|t| t.has("CustomPotionColor")).map(|t| t.int("CustomPotionColor") as i32) {
        return c;
    }
    let name = tag.map(|t| t.str("Potion").trim_start_matches("minecraft:").to_string()).unwrap_or_default();
    if name.is_empty() || name == "empty" {
        if !tag.is_some_and(|t| t.has("CustomPotionEffects")) {
            return 16253176;
        }
    }
    let mut v: Vec<Effect> = type_effects(&name).iter().map(|&(id, dur, amp)| Effect { id, amp, dur, ambient: false, particles: true }).collect();
    if let Some(crate::nbt::Tag::List(_, l)) = tag.and_then(|t| t.get("CustomPotionEffects")) {
        v.extend(l.iter().filter_map(|e| e.compound()).filter_map(crate::potion::from_nbt));
    }
    potion_color(&v)
}

/// 종류에 즉시 효과가 있나 (akg.c() hasInstantEffect — 종류 효과만)
pub fn type_instant(item: &crate::proto::Item) -> bool {
    let name = item.tag.as_ref().map(|t| t.str("Potion").to_string()).unwrap_or_default();
    type_effects(&name).iter().any(|e| instant(e.0))
}

/// ---- ahf ItemGlassBottle: 둘레 2 안 드래곤 숨 구름 → 반지름 −0.5, 드래곤 숨(437) ----
pub fn try_bottle(srv: &mut Server, i: usize) -> bool {
    let pb = srv.players[i].bb().grow(2.0, 2.0, 2.0);
    let Some(k) = srv.dims.here.clouds12.iter().position(|c| !c.dead && c.owner_dragon && c.bb().intersects(&pb)) else {
        return false;
    };
    srv.dims.here.clouds12[k].radius -= 0.5;
    let (x, y, z) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
    crate::mob::sound(srv, "item.bottle.fill_dragonbreath", x, y, z, 1.0, 1.0);
    // ahf.a(aip, aed, aip): 하나 줄이고, 다 쓰면 그 칸에, 아니면 인벤토리 (넘치면 떨굼)
    let creative = srv.players[i].creative();
    let slot = srv.players[i].inv.held;
    let breath = crate::proto::Item::new(437, 1, 0);
    if !creative {
        let last = srv.players[i].inv.main[slot].as_ref().is_some_and(|h| h.count <= 1);
        if last {
            srv.players[i].inv.main[slot] = Some(breath);
            srv.send_inventory(i);
            return true;
        }
        if let Some(h) = &mut srv.players[i].inv.main[slot] {
            h.count -= 1;
        }
    }
    if let Some(left) = srv.players[i].inv.add(breath) {
        crate::entity::drop_from_player(srv, i, left, false);
    }
    srv.send_inventory(i);
    true
}

// ───────── 틱 ─────────

pub fn tick(srv: &mut Server) {
    if srv.dims.here.clouds12.is_empty() {
        return;
    }
    let mut list = std::mem::take(&mut srv.dims.here.clouds12);
    for c in list.iter_mut() {
        c.age += 1;
        step(srv, c);
        if !c.dead {
            track(srv, c);
        }
    }
    for c in list.iter().filter(|c| c.dead) {
        let mut d = Out::id(0x13);
        d.varint(1).varint(c.eid);
        for pl in &srv.players {
            if c.watchers.contains(&pl.eid) {
                pl.conn.send_raw(d.0.clone());
            }
        }
    }
    list.retain(|c| !c.dead);
    list.append(&mut srv.dims.here.clouds12);
    srv.dims.here.clouds12 = list;
}

/// ve.B_ 서버 갈래
fn step(srv: &mut Server, c: &mut Cloud) {
    if c.age >= c.wait + c.duration {
        c.dead = true;
        return;
    }
    let waiting = c.age < c.wait;
    if c.waiting != waiting {
        c.waiting = waiting;
    }
    if waiting {
        return;
    }
    if c.radius_per_tick != 0.0 {
        c.radius += c.radius_per_tick;
        if c.radius < 0.5 {
            c.dead = true;
            return;
        }
    }
    if c.age % 5 != 0 {
        return;
    }
    let age = c.age;
    c.hit.retain(|_, until| age < *until);
    let effects = c.all_effects(true);
    if effects.is_empty() {
        c.hit.clear();
        return;
    }
    let bb = c.bb();
    // adm.a(vp.class, bw()): 생물 (플레이어 · 몹) — 정품 목록 순서는 청크 순, 여기는 플레이어 → 몹
    let mut targets: Vec<(i32, bool, f64, f64)> = Vec::new();
    for p in &srv.players {
        if p.joined && !p.dead && !p.spectator() && bb.intersects(&p.bb()) {
            targets.push((p.eid, true, p.x, p.z));
        }
    }
    for m in &srv.mobs.list {
        if m.alive() && bb.intersects(&m.b.bb) {
            targets.push((m.eid, false, m.b.pos.x, m.b.pos.z));
        }
    }
    let thrower = c.owner.and_then(|o| crate::potion_entity::thrower(srv, o));
    for (eid, is_player, ex, ez) in targets {
        if c.hit.contains_key(&eid) {
            continue;
        }
        let d2 = (ex - c.x).powi(2) + (ez - c.z).powi(2);
        if d2 > (c.radius * c.radius) as f64 {
            continue;
        }
        c.hit.insert(eid, c.age + c.reapply);
        for e in &effects {
            apply(srv, eid, is_player, e, c.owner.unwrap_or(0), thrower.as_ref());
        }
        if c.radius_on_use != 0.0 {
            c.radius += c.radius_on_use;
            if c.radius < 0.5 {
                c.dead = true;
                return;
            }
        }
        if c.dur_on_use != 0 {
            c.duration += c.dur_on_use;
            if c.duration <= 0 {
                c.dead = true;
                return;
            }
        }
    }
}

/// 효과 하나 걸기: 즉시면 uz.a(구름, 주인, 대상, 세기, 0.5), 아니면 new va(e) 그대로
fn apply(srv: &mut Server, eid: i32, is_player: bool, e: &Effect, owner: i32, thrower: Option<&crate::potion_entity::Thrower>) {
    let factor = 0.5;
    if instant(e.id) {
        if is_player {
            let Some(pi) = srv.players.iter().position(|p| p.eid == eid) else { return };
            match e.id {
                6 => {
                    let h = crate::potion_entity::heal_amount(e.amp, factor);
                    if srv.players[pi].health > 0.0 {
                        srv.players[pi].health = (srv.players[pi].health + h).clamp(0.0, 20.0);
                    }
                    srv.send_health(pi);
                }
                7 if crate::combat::pvp_blocks(srv, pi, (owner != 0).then_some(owner)) => {}
                7 => {
                    let dmg = crate::potion_entity::harm_amount(e.amp, factor);
                    crate::potion_entity::hurt_player(srv, pi, dmg, thrower);
                }
                _ => {}
            }
        } else if let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == eid) {
            match crate::mob::effects::instant(&srv.mobs.list[mi], e.id, e.amp, factor) {
                Some(crate::mob::effects::Act::Heal(n)) => crate::mob::living::heal(&mut srv.mobs.list[mi], n),
                Some(crate::mob::effects::Act::Hurt(_, n)) => {
                    let (src, from) = match thrower {
                        Some(t) => (crate::mob::living::Source::Magic { by: t.eid }, Some(crate::mob::phys::DVec3::new(t.x, 0.0, t.z))),
                        None => (crate::mob::living::Source::PotionMagic, None),
                    };
                    crate::mob::living::hurt_mob(srv, eid, n, src, from, None);
                }
                None => {}
            }
        }
    } else if is_player {
        if let Some(pi) = srv.players.iter().position(|p| p.eid == eid) {
            crate::potion::add(srv, pi, e.clone());
        }
    } else if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
        crate::mob::effects::add(m, e.clone());
    }
}

fn spawn_packets(c: &Cloud) -> Vec<Out> {
    let mut o = Out::id(0x0E);
    o.varint(c.eid).u8(3).i32((c.x * 32.0).floor() as i32).i32((c.y * 32.0).floor() as i32).i32((c.z * 32.0).floor() as i32).i8(0).i8(0).i32(0);
    vec![o, meta_all(c)]
}

fn meta_all(c: &Cloud) -> Out {
    let mut m = Out::id(0x1C);
    m.varint(c.eid);
    m.u8((3 << 5) | M_RADIUS).f32(c.radius);
    m.u8((2 << 5) | M_COLOR).i32(c.color);
    m.u8(M_WAIT).i8(c.waiting as i8);
    m.u8((2 << 5) | M_PARTICLE).i32(c.particle);
    m.u8(0x7F);
    m
}

/// ol 160칸 · 메타가 바뀔 때만
fn track(srv: &Server, c: &mut Cloud) {
    let cur = (c.radius, c.color, c.waiting);
    let dirty = cur.0.to_bits() != c.sent.0.to_bits() || cur.1 != c.sent.1 || cur.2 != c.sent.2;
    let mut upd = None;
    if dirty {
        let mut m = Out::id(0x1C);
        m.varint(c.eid);
        if cur.0.to_bits() != c.sent.0.to_bits() {
            m.u8((3 << 5) | M_RADIUS).f32(cur.0);
        }
        if cur.1 != c.sent.1 {
            m.u8((2 << 5) | M_COLOR).i32(cur.1);
        }
        if cur.2 != c.sent.2 {
            m.u8(M_WAIT).i8(cur.2 as i8);
        }
        m.u8(0x7F);
        c.sent = cur;
        upd = Some(m);
    }
    for pl in &srv.players {
        if !pl.joined {
            continue;
        }
        let near = (pl.x - c.x).abs() <= 160.0 && (pl.z - c.z).abs() <= 160.0;
        let has = c.watchers.contains(&pl.eid);
        if near && !has {
            for o in spawn_packets(c) {
                pl.conn.send_raw(o.0.clone());
            }
            c.watchers.insert(pl.eid);
        } else if !near && has {
            let mut d = Out::id(0x13);
            d.varint(1).varint(c.eid);
            pl.conn.send_raw(d.0);
            c.watchers.remove(&pl.eid);
        } else if has {
            if let Some(m) = &upd {
                pl.conn.send_raw(m.0.clone());
            }
        }
    }
}

pub fn count(srv: &Server) -> usize {
    srv.dims.here.clouds12.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(srv: &mut Server, x: f64, z: f64) -> usize {
        let (conn, _rx) = crate::conn::Conn::test();
        let eid = 1 + srv.players.len() as i32;
        let mut p = crate::player::Player::new(eid, format!("c{eid}"), eid as u128, conn);
        p.joined = true;
        p.x = x;
        p.y = 4.0;
        p.z = z;
        p.mode = 0;
        srv.players.push(p);
        srv.players.len() - 1
    }

    /// 정품 aez.a(aip, akg) 값과 ve.B_ 순서: 기다림 10틱 → 5틱마다 · 쓸 때 −0.5 · 종류 효과는 시간 /4
    #[test]
    fn lingering_cloud_applies_quarter_and_shrinks() {
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut srv = crate::server::test_server("cloud12", 1);
        let pi = player(&mut srv, 0.5, 0.5);
        let mut it = crate::proto::Item::new(441, 1, 0);
        let mut tag = crate::nbt::Compound::new();
        tag.set("Potion", crate::nbt::Tag::Str("minecraft:long_swiftness".into()));
        it.tag = Some(tag);
        lingering(&mut srv, 0.5, 4.0, 0.5, 0, &it);
        {
            let c = &srv.dims.here.clouds12[0];
            assert_eq!(c.radius, 3.0);
            assert!((c.radius_per_tick - (-3.0 / 600.0)).abs() < 1e-9);
            assert_eq!(c.color, potion_color(&[Effect { id: 1, amp: 0, dur: 9600, ambient: false, particles: true }]));
        }
        // 1..9 틱: 기다림
        for _ in 0..9 {
            tick(&mut srv);
        }
        assert!(!crate::potion::has(&srv, pi, 1), "기다리는 동안 없음");
        tick(&mut srv); // 10: 기다림 끝 (T < 10 거짓) — 10 % 5 == 0 → 걸림
        assert!(crate::potion::has(&srv, pi, 1));
        let c = &srv.dims.here.clouds12[0];
        // 반지름: 3 − 1/200 (10틱째 한 번) − 0.5
        let want = 3.0f32 + (-3.0f32 / 600.0) - 0.5;
        assert!((c.radius - want).abs() < 1e-6, "{}", c.radius);
        assert_eq!(crate::potion::active(&srv, pi).iter().find(|e| e.id == 1).map(|e| e.dur), Some(9600 / 4));
        // 다시 걸기 20틱 동안은 또 안 걸림 → 반지름 그대로 (틱당만)
        for _ in 0..5 {
            tick(&mut srv);
        }
        let r2 = srv.dims.here.clouds12[0].radius;
        assert!((r2 - (want + 5.0 * (-3.0f32 / 600.0))).abs() < 1e-5);
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-cloud12-{}", std::process::id())));
    }

    /// 정품 en_us.lang 의 potion/splash_potion/lingering_potion/tipped_arrow.effect.* 와 같은 글
    #[test]
    fn potion_display_names() {
        let it = |id: i16, p: Option<&str>| {
            let mut it = crate::proto::Item::new(id, 1, 0);
            if let Some(p) = p {
                let mut tag = crate::nbt::Compound::new();
                tag.set("Potion", crate::nbt::Tag::Str(p.into()));
                it.tag = Some(tag);
            }
            display_name(&it)
        };
        assert_eq!(it(441, Some("minecraft:long_swiftness")), "Lingering Potion of Swiftness");
        assert_eq!(it(373, Some("minecraft:strong_healing")), "Potion of Healing");
        assert_eq!(it(438, Some("fire_resistance")), "Splash Potion of Fire Resistance");
        assert_eq!(it(438, Some("mundane")), "Mundane Splash Potion");
        assert_eq!(it(441, Some("awkward")), "Awkward Lingering Potion");
        assert_eq!(it(373, Some("water")), "Water Bottle");
        assert_eq!(it(438, Some("water")), "Splash Water Bottle");
        assert_eq!(it(373, None), "Uncraftable Potion");
        assert_eq!(it(441, Some("nope")), "Lingering Uncraftable Potion");
        assert_eq!(it(440, Some("water")), "Arrow of Splashing");
        assert_eq!(it(440, Some("thick")), "Tipped Arrow");
        assert_eq!(it(440, None), "Uncraftable Tipped Arrow");
        assert_eq!(it(440, Some("long_water_breathing")), "Arrow of Water Breathing");
        assert_eq!(it(373, Some("night_vision")), "Potion of Night Vision");
        assert_eq!(it(373, Some("luck")), "Potion of Luck");
    }

    #[test]
    fn type_table_and_colors() {
        assert_eq!(type_effects("minecraft:strong_poison"), &[(19, 432, 1)]);
        assert_eq!(type_effects("water"), &[] as &[(i32, i32, i32)]);
        assert_eq!(potion_color(&[]), 3694022);
    }
}
