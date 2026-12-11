//! 인챈트 (정품 aci Enchantment, ack EnchantmentHelper, acg 내구성, acr 보호, acf 날카로움).
//! 표는 data/magic189.json (tools/dump/MagicDump.java 가 정품 jar 에서 뽑음).

use crate::jrand::JRandom;
use crate::nbt::{Compound, Tag};
use crate::proto::Item;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;

pub const PROTECTION: i16 = 0;
pub const FIRE_PROTECTION: i16 = 1;
pub const FEATHER_FALLING: i16 = 2;
pub const BLAST_PROTECTION: i16 = 3;
pub const PROJECTILE_PROTECTION: i16 = 4;
pub const THORNS: i16 = 7;
pub const DEPTH_STRIDER: i16 = 8;
pub const SHARPNESS: i16 = 16;
pub const BANE_OF_ARTHROPODS: i16 = 18;
pub const KNOCKBACK: i16 = 19;
pub const FIRE_ASPECT: i16 = 20;
pub const LOOTING: i16 = 21;
pub const EFFICIENCY: i16 = 32;
pub const SILK_TOUCH: i16 = 33;
pub const UNBREAKING: i16 = 34;
pub const FORTUNE: i16 = 35;
pub const POWER: i16 = 48;
pub const PUNCH: i16 = 49;
pub const FLAME: i16 = 50;
pub const INFINITY: i16 = 51;

pub struct Ench {
    pub id: i16,
    pub weight: i32,
    pub min_level: i32,
    pub max_level: i32,
    /// 레벨 1..5 의 최소·최대 인챈트 수치 (aci.a(int)/b(int))
    pub min: [i32; 5],
    pub max: [i32; 5],
    /// acj.a(zw): 인챈트 테이블 대상 아이템
    pub table: Vec<i16>,
    /// aci.a(zx): 모루에서 붙는 아이템
    pub anvil: Vec<i16>,
    /// aci.a(aci): 같이 붙는 인챈트
    pub compat: Vec<i16>,
    /// ---- fix12s-core ---- 1.12 alk.c() 보물 (인챈트 테이블에 안 나옴: 서리 걷기·수선·두 저주) · alk.d() 저주. 1.8.9 표는 늘 false
    pub treasure: bool,
    pub curse: bool,
}

pub struct ItemMagic {
    pub enchantable: bool,
    pub repair: Vec<(i16, i16)>,
    /// zx.q() 기본 이름 (en_US, meta 0..15)
    pub names: Vec<String>,
    /// ---- fix12s-core ---- 1.12 ain.c() 인챈트 가능 수치 (1.8.9 표엔 없음 — craft::info 의 값을 쓴다)
    pub ench: Option<i32>,
}

pub struct Tables {
    /// aci.b 순서 (id 오름차순)
    pub list: Vec<Ench>,
    pub items: HashMap<i16, ItemMagic>,
    pub json: Value,
}

fn load(src: &str) -> Tables {
    let v: Value = serde_json::from_str(src).expect("magic*.json");
    let ids = |x: &Value| x.as_array().unwrap().iter().map(|n| n.as_i64().unwrap() as i16).collect::<Vec<_>>();
    let arr5 = |x: &Value| {
        let a: Vec<i32> = x.as_array().unwrap().iter().map(|n| n.as_i64().unwrap() as i32).collect();
        [a[0], a[1], a[2], a[3], a[4]]
    };
    let list = v["enchantments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| Ench {
            id: e["id"].as_i64().unwrap() as i16,
            weight: e["weight"].as_i64().unwrap() as i32,
            min_level: e["min_level"].as_i64().unwrap() as i32,
            max_level: e["max_level"].as_i64().unwrap() as i32,
            min: arr5(&e["min"]),
            max: arr5(&e["max"]),
            table: ids(&e["table"]),
            anvil: ids(&e["anvil"]),
            compat: ids(&e["compat"]),
            treasure: e["treasure"].as_bool().unwrap_or(false),
            curse: e["curse"].as_bool().unwrap_or(false),
        })
        .collect();
    let items = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|it| {
            let repair = it["repair"].as_array().unwrap().iter().map(|p| (p[0].as_i64().unwrap() as i16, p[1].as_i64().unwrap() as i16)).collect();
            let names = it["names"].as_array().unwrap().iter().map(|n| n.as_str().unwrap().to_string()).collect();
            let ench = it["ench"].as_i64().map(|n| n as i32);
            (it["id"].as_i64().unwrap() as i16, ItemMagic { enchantable: it["enchantable"].as_bool().unwrap(), repair, names, ench })
        })
        .collect();
    Tables { list, items, json: v }
}

/// 1.8.9 표 (물약·양조 json 은 늘 이것 — potion.rs)
pub fn tables189() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| load(include_str!("../../../data/magic189.json")))
}

/// 지금 서버 버전의 인챈트 표. ---- fix12s-core ---- 1.9 이후(1.12.2·1.16.5)는 정품 1.12.2 alk 30종
/// (data/magic1122.json, tools/dump/MagicDump1122.java — 9 서리 걷기·10 귀속 저주·22 휩쓸기 날·70 수선·71 소실 저주 포함, 무게·수치도 1.9 값)
pub fn tables() -> &'static Tables {
    if crate::ver::current().v19() {
        static T: OnceLock<Tables> = OnceLock::new();
        return T.get_or_init(|| load(include_str!("../../../data/magic1122.json")));
    }
    tables189()
}

pub const FROST_WALKER: i16 = 9;
pub const BINDING_CURSE: i16 = 10;
pub const SWEEPING: i16 = 22;
pub const MENDING: i16 = 70;
pub const VANISHING_CURSE: i16 = 71;

pub fn ench(id: i16) -> Option<&'static Ench> {
    list().find(|e| e.id == id)
}

/// 그 판의 aci.b / aft.b. 1.7.10 aft.b 는 1.8.9 표에서 물갈퀴(8, 1.8 신규)만 빠지고 나머지
/// (무게·레벨·수치·대상·같이 붙음)는 같다 — 정품 1.7.10 jar 에서 뽑아 대조함 (tools/dump/EnchDump1710.java)
pub fn list() -> impl Iterator<Item = &'static Ench> {
    let v17 = crate::ver::current() == crate::ver::SrvVer::V1_7_10;
    tables().list.iter().filter(move |e| !(v17 && e.id == DEPTH_STRIDER))
}

/// aci.a(aci) canApplyTogether
pub fn compatible(a: i16, b: i16) -> bool {
    ench(a).is_some_and(|e| e.compat.contains(&b))
}

fn list_of<'a>(it: &'a Item, key: &str) -> &'a [Tag] {
    match it.tag.as_ref() {
        Some(t) => t.list(key),
        None => &[],
    }
}

/// ack.a(int, zx) getEnchantmentLevel: tag.ench 목록의 {id, lvl}
pub fn level(it: Option<&Item>, id: i16) -> i32 {
    let Some(it) = it else { return 0 };
    for e in list_of(it, "ench") {
        if let Some(c) = e.compound() {
            if c.int("id") as i16 == id {
                return c.int("lvl") as i32;
            }
        }
    }
    0
}

/// zx.w() isItemEnchanted
pub fn is_enchanted(it: &Item) -> bool {
    it.tag.as_ref().is_some_and(|t| t.has("ench"))
}

/// zx.v() isItemEnchantable: zw.f_ && !이미 인챈트
pub fn enchantable(it: &Item) -> bool {
    tables().items.get(&it.id).is_some_and(|m| m.enchantable) && !is_enchanted(it)
}

/// zx.q() 의 기본 이름 (이름표 없을 때, 정품 서버의 en_US). 하위 종류 meta 16 이상(물약 등)은 미확인 → 0 번 이름
pub fn default_name(it: &Item) -> String {
    // 1.12 물약·투척·잔류·묻은 화살 이름은 Potion 태그로 (aip.b 등) — 손상값 표가 아님
    if crate::ver::current().v19() && matches!(it.id, 373 | 438 | 440 | 441) {
        return crate::v1122::cloud::display_name(it);
    }
    let Some(m) = tables().items.get(&it.id) else { return String::new() };
    let k = if m.names.len() > 1 { (it.damage as usize).min(15) } else { 0 };
    m.names.get(k).or(m.names.first()).cloned().unwrap_or_default()
}

/// zw.a(zx, zx) getIsRepairable
pub fn repairable_with(it: &Item, mat: &Item) -> bool {
    tables().items.get(&it.id).is_some_and(|m| m.repair.iter().any(|&(id, d)| id == mat.id && d == mat.damage))
}

/// ack.a(zx) getEnchantments (책은 StoredEnchantments). 순서 유지 (LinkedHashMap)
pub fn get_map(it: &Item) -> Vec<(i16, i32)> {
    let key = if it.id == 403 { "StoredEnchantments" } else { "ench" };
    let mut out: Vec<(i16, i32)> = Vec::new();
    for e in list_of(it, key) {
        if let Some(c) = e.compound() {
            let (id, l) = (c.int("id") as i16, c.int("lvl") as i32);
            match out.iter_mut().find(|x| x.0 == id) {
                Some(x) => x.1 = l,
                None => out.push((id, l)),
            }
        }
    }
    out
}

fn ench_tag(id: i16, lvl: i32) -> Tag {
    Tag::Compound(Compound(vec![("id".into(), Tag::Short(id)), ("lvl".into(), Tag::Short(lvl as i16))]))
}

/// ack.a(Map, zx) setEnchantments
pub fn set_map(m: &[(i16, i32)], it: &mut Item) {
    let list: Vec<Tag> = m.iter().filter(|(id, _)| ench(*id).is_some()).map(|&(id, l)| ench_tag(id, l)).collect();
    if it.id == 403 {
        for &(id, l) in m {
            if ench(id).is_some() {
                add_stored(it, id, l);
            }
        }
        return;
    }
    if !list.is_empty() {
        let t = it.tag.get_or_insert_with(Compound::new);
        t.set("ench", Tag::List(10, list));
    } else if let Some(t) = it.tag.as_mut() {
        t.0.retain(|(k, _)| k != "ench");
    }
}

/// zx.a(aci, int) addEnchantment (lvl 은 byte 로 잘린 뒤 short)
pub fn add(it: &mut Item, id: i16, lvl: i32) {
    let t = it.tag.get_or_insert_with(Compound::new);
    if !matches!(t.get("ench"), Some(Tag::List(..))) {
        t.set("ench", Tag::List(10, Vec::new()));
    }
    if let Some(Tag::List(k, v)) = t.get_mut("ench") {
        *k = 10;
        v.push(ench_tag(id, lvl as i8 as i32));
    }
}

/// zi.a(zx, acl) ItemEnchantedBook.addEnchantment: 같은 id 면 높은 레벨만
pub fn add_stored(it: &mut Item, id: i16, lvl: i32) {
    let t = it.tag.get_or_insert_with(Compound::new);
    if !matches!(t.get("StoredEnchantments"), Some(Tag::List(..))) {
        t.set("StoredEnchantments", Tag::List(10, Vec::new()));
    }
    let Some(Tag::List(_, v)) = t.get_mut("StoredEnchantments") else { return };
    for e in v.iter_mut() {
        if let Tag::Compound(c) = e {
            if c.int("id") as i16 == id {
                if (c.int("lvl") as i32) < lvl {
                    c.set("lvl", Tag::Short(lvl as i16));
                }
                return;
            }
        }
    }
    v.push(ench_tag(id, lvl));
}

/// zw.b() getItemEnchantability (recipes189.json items.ench) · 1.12 ain.c() (magic1122.json items.ench)
pub fn enchantability(id: i16) -> i32 {
    if let Some(e) = tables().items.get(&id).and_then(|m| m.ench) {
        return e;
    }
    crate::craft::info(id).ench
}

/// ack.a(Random, int slot, int bookshelves, zx) calcItemStackEnchantability
pub fn table_level(r: &mut JRandom, slot: i32, shelves: i32, it: &Item) -> i32 {
    if enchantability(it.id) <= 0 {
        return 0;
    }
    let b = shelves.min(15);
    let k = r.next_int_n(8) + 1 + (b >> 1) + r.next_int_n(b + 1);
    if slot == 0 {
        (k / 3).max(1)
    } else if slot == 1 {
        k * 2 / 3 + 1
    } else {
        k.max(b * 2)
    }
}

/// ack.b(int, zx) mapEnchantmentData: 그 수치에서 붙을 수 있는 (인챈트, 레벨).
/// 정품은 HashMap<Integer, acl> — 도는 순서를 java.util.HashMap 과 같게 (칸 = id & (용량-1), 같은 칸은 넣은 순서).
fn possible(power: i32, it: &Item) -> Vec<(i16, i32)> {
    let book = it.id == 340;
    let mut out: Vec<(i16, i32)> = Vec::new();
    for e in list() {
        if !(e.table.contains(&it.id) || book) {
            continue;
        }
        for l in e.min_level..=e.max_level {
            let k = (l - 1) as usize;
            if power >= e.min[k] && power <= e.max[k] {
                match out.iter_mut().find(|x| x.0 == e.id) {
                    Some(x) => x.1 = l,
                    None => out.push((e.id, l)),
                }
            }
        }
    }
    let n = out.len();
    let mut cap = 16;
    while n as f64 > cap as f64 * 0.75 {
        cap *= 2;
    }
    // 같은 칸 안은 넣은 순서 = id 오름차순 (aci.b 순서). 늘릴 때 나뉘어도 순서는 유지된다
    out.sort_by_key(|&(id, _)| ((id as i32) & (cap - 1), id));
    out
}

fn weight(id: i16) -> i32 {
    ench(id).map(|e| e.weight).unwrap_or(0)
}

/// 인챈트 난수 (정품 java.util.Random). JRandom·mob::rand::JRand 둘 다 같은 수열이라
/// 주민 거래(wi.V = 몹 Random)와 화살/인챈트 테이블(JRandom) 양쪽에서 같은 함수를 쓴다.
pub trait EnchRng {
    fn next_int_n(&mut self, n: i32) -> i32;
    fn next_float(&mut self) -> f32;
}

impl EnchRng for JRandom {
    fn next_int_n(&mut self, n: i32) -> i32 {
        JRandom::next_int_n(self, n)
    }
    fn next_float(&mut self) -> f32 {
        JRandom::next_float(self)
    }
}

impl EnchRng for crate::mob::rand::JRand {
    fn next_int_n(&mut self, n: i32) -> i32 {
        crate::mob::rand::JRand::next_int_n(self, n)
    }
    fn next_float(&mut self) -> f32 {
        crate::mob::rand::JRand::next_float(self)
    }
}

/// oa.a(Random, Collection) getRandomItem (무게)
fn pick<R: EnchRng + ?Sized>(r: &mut R, v: &[(i16, i32)]) -> Option<(i16, i32)> {
    let total: i32 = v.iter().map(|x| weight(x.0)).sum();
    if total <= 0 {
        // 정품은 IllegalArgumentException — 여기선 없음
        return None;
    }
    let mut k = r.next_int_n(total);
    for &x in v {
        k -= weight(x.0);
        if k < 0 {
            return Some(x);
        }
    }
    None
}

/// ---- fix12s-core ---- 1.12 alm.a(int, aip, boolean) getEnchantmentDatas: 등록 순서(id)대로, 보물은 `treasure` 일 때만,
/// 대상(all.a(ain), 책이면 다)이고 그 수치가 들어가는 가장 높은 레벨 하나씩 (HashMap 이 아니라 목록)
fn possible12(power: i32, it: &Item, treasure: bool) -> Vec<(i16, i32)> {
    let book = it.id == 340;
    let mut out = Vec::new();
    for e in &tables().list {
        if (e.treasure && !treasure) || !(e.table.contains(&it.id) || book) {
            continue;
        }
        for l in (e.min_level..=e.max_level).rev() {
            let k = (l - 1).clamp(0, 4) as usize;
            if power >= e.min[k] && power <= e.max[k] {
                out.push((e.id, l));
                break;
            }
        }
    }
    out
}

/// ---- fix12s-core ---- 1.12 alm.b(Random, aip, int, boolean) buildEnchantmentList
pub fn build_list12<R: EnchRng + ?Sized>(r: &mut R, it: &Item, level: i32, treasure: bool) -> Vec<(i16, i32)> {
    let mut out = Vec::new();
    let e = enchantability(it.id);
    if e <= 0 {
        return out;
    }
    let mut level = level + 1 + r.next_int_n(e / 4 + 1) + r.next_int_n(e / 4 + 1);
    let f = (r.next_float() + r.next_float() - 1.0) * 0.15;
    // rk.a(Math.round(level + level × f), 1, MAX)
    level = ((level as f32 + level as f32 * f + 0.5).floor() as i64).clamp(1, i32::MAX as i64) as i32;
    let mut cand = possible12(level, it, treasure);
    if cand.is_empty() {
        return out;
    }
    let Some(x) = pick(r, &cand) else { return out };
    out.push(x);
    while r.next_int_n(50) <= level {
        // alm.a(List, aln): 마지막에 고른 것과 같이 못 붙는 것을 뺀다 (alk.c(alk) — 양쪽 다 봄, 자기 자신도 빠짐)
        let last = out.last().unwrap().0;
        cand.retain(|&(id, _)| compatible(last, id));
        if cand.is_empty() {
            break;
        }
        let Some(x) = pick(r, &cand) else { break };
        out.push(x);
        level /= 2;
    }
    out
}

/// ack.b(Random, zx, int) buildEnchantmentList
pub fn build_list<R: EnchRng + ?Sized>(r: &mut R, it: &Item, level: i32) -> Option<Vec<(i16, i32)>> {
    // ---- fix12s-core ---- 1.9 이후는 1.12 알고리즘 (보물 없이 — 인챈트 테이블·주민·낚시 모두 같은 함수를 부른다. 낚시 보물은 미확인)
    if crate::ver::current().v19() {
        let v = build_list12(r, it, level, false);
        return (!v.is_empty()).then_some(v);
    }
    let e = enchantability(it.id);
    if e <= 0 {
        return None;
    }
    let e = e / 2;
    let e = 1 + r.next_int_n((e >> 1) + 1) + r.next_int_n((e >> 1) + 1);
    let k = e + level;
    let f = (r.next_float() + r.next_float() - 1.0) * 0.15;
    let mut power = (k as f32 * (1.0 + f) + 0.5) as i32;
    if power < 1 {
        power = 1;
    }
    let mut map = possible(power, it);
    if map.is_empty() {
        return None;
    }
    let first = pick(r, &map)?;
    let mut out = vec![first];
    let mut p = power;
    while r.next_int_n(50) <= p {
        map.retain(|&(id, _)| out.iter().all(|o| compatible(o.0, id)));
        if !map.is_empty() {
            if let Some(x) = pick(r, &map) {
                out.push(x);
            }
        }
        p >>= 1;
    }
    Some(out)
}

// ───────── 효과 ─────────

/// 피해 종류 (ow DamageSource 의 판정만)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hurt {
    Generic,
    Fall,
    Fire,
    Explosion,
    Projectile,
    /// 공허 (ow.j: canHarmInCreative → 보호 0)
    Void,
    /// 굶주림 (ow.g: isDamageAbsolute → 계산 안 함)
    Starve,
}

impl Hurt {
    /// tick::hurt 에 넘어오는 죽음 메시지의 번역 키(맨 위 "translate")로 판정 (호출하는 곳을 바꾸지 않으려고).
    /// 정품은 ow 객체의 성질(isProjectile·isFireDamage·isExplosion·isDamageAbsolute — ack.java:113-124, pr.java:790-835)로 본다.
    /// 예전에는 JSON 문자열 전체에서 찾아 `with` 안의 플레이어 이름(`arrow…`·`lava…`·`starve…`)에 속았다 (PVP-DIFF 14)
    pub fn from_death(json: &str) -> Hurt {
        let key = death_key(json);
        let key = key.as_str();
        if key.starts_with("death.attack.fall") || key.starts_with("death.fell") {
            Hurt::Fall
        } else if key.contains("outOfWorld") {
            Hurt::Void
        } else if key.contains("starve") {
            Hurt::Starve
        } else if key.contains("arrow") || key.contains("thrown") {
            Hurt::Projectile
        } else if key.contains("inFire") || key.contains("onFire") || key.contains("lava") || key.contains("hotFloor") {
            Hurt::Fire
        } else if key.contains("explosion") {
            Hurt::Explosion
        } else {
            Hurt::Generic
        }
    }
}

/// 죽음 메시지 JSON 의 맨 위 번역 키. JSON 으로 못 읽으면 처음 나오는 `"translate":"…"` (모든 호출이 키를 맨 앞에 쓴다), 그것도 없으면 빈 문자열(Generic)
pub fn death_key(json: &str) -> String {
    if let Some(k) = serde_json::from_str::<serde_json::Value>(json).ok().and_then(|v| v.get("translate").and_then(|t| t.as_str()).map(|s| s.to_string())) {
        return k;
    }
    const T: &str = "\"translate\":\"";
    json.find(T).and_then(|a| json[a + T.len()..].split('"').next()).unwrap_or("").to_string()
}

/// acr.a(int, ow) calcModifierDamage
fn protection_points(id: i16, lvl: i32, h: Hurt) -> i32 {
    if h == Hurt::Void {
        return 0;
    }
    let f = (6 + lvl * lvl) as f32 / 3.0;
    let m = match (id, h) {
        (PROTECTION, _) => 0.75,
        (FIRE_PROTECTION, Hurt::Fire) => 1.25,
        (FEATHER_FALLING, Hurt::Fall) => 2.5,
        (BLAST_PROTECTION, Hurt::Explosion) => 1.5,
        (PROJECTILE_PROTECTION, Hurt::Projectile) => 1.5,
        _ => return 0,
    };
    (f * m).floor() as i32
}

/// ack.a(zx[], ow) getEnchantmentModifierDamage: 갑옷 전부 합 → 0..25 → (n+1>>1) + rand((n>>1)+1)
pub fn modifier_damage(armor: &[Option<Item>], h: Hurt, r: &mut JRandom) -> i32 {
    let mut n = 0;
    for a in armor.iter().flatten() {
        for (id, l) in get_map_ench(a) {
            n += protection_points(id, l, h);
        }
    }
    let n = n.clamp(0, 25);
    (n + 1 >> 1) + r.next_int_n((n >> 1) + 1)
}

fn get_map_ench(a: &Item) -> Vec<(i16, i32)> {
    list_of(a, "ench").iter().filter_map(|e| e.compound()).map(|c| (c.int("id") as i16, c.int("lvl") as i32)).collect()
}

/// pr.b(ow, float) applyPotionDamageCalculations 의 인챈트 부분 (저항 물약은 potion.rs)
pub fn apply_protection(armor: &[Option<Item>], amount: f32, h: Hurt, r: &mut JRandom) -> f32 {
    if h == Hurt::Starve || amount <= 0.0 {
        return amount;
    }
    let k = modifier_damage(armor, h, r).min(20);
    if k > 0 {
        amount * (25 - k) as f32 / 25.0
    } else {
        amount
    }
}

/// ack.a(zx, pw) getModifierForCreature: 날카로움 lvl×1.25 (강타·살충은 몹 종류가 있어야 — 몹 레인이 creature 를 넘기면 됨)
pub fn damage_bonus(held: Option<&Item>, undead: bool, arthropod: bool) -> f32 {
    let Some(h) = held else { return 0.0 };
    let mut f = 0.0;
    for (id, l) in get_map_ench(h) {
        f += match id {
            16 => l as f32 * 1.25,
            17 if undead => l as f32 * 2.5,
            18 if arthropod => l as f32 * 2.5,
            _ => 0.0,
        };
    }
    f
}

/// zx.a(int, Random) attemptDamageItem: 내구성 acg.a(zx, int, Random) 로 한 칸씩 건너뜀. 부서졌으면 true
pub fn damage_item(it: &mut Item, amount: i32, armor: bool, r: &mut JRandom) -> bool {
    let max = crate::block::item(it.id as i32).map(|r| r.max_damage).unwrap_or(0);
    if max <= 0 {
        return false;
    }
    let mut amount = amount;
    if amount > 0 {
        let u = level(Some(it), UNBREAKING);
        let mut skip = 0;
        if u > 0 {
            for _ in 0..amount {
                // acg.a: 갑옷이면 60% 는 그대로 닳음, 아니면 nextInt(lvl+1) > 0 이면 건너뜀
                let neg = if armor && r.next_float() < 0.6 { false } else { r.next_int_n(u + 1) > 0 };
                if neg {
                    skip += 1;
                }
            }
        }
        amount -= skip;
        if amount <= 0 {
            return false;
        }
    }
    it.damage = (it.damage as i32 + amount) as i16;
    it.damage as i32 > max
}

thread_local! {
    static RNG: std::cell::RefCell<JRandom> = std::cell::RefCell::new(JRandom::new(crate::level::now_ms() as i64 ^ 0x1234_5678));
}

/// 정품은 엔티티마다 Random — 여기선 서버 스레드 하나 (미리보기 씨앗처럼 수열이 맞아야 하는 곳은 따로 JRandom)
pub fn with_rng<R>(f: impl FnOnce(&mut JRandom) -> R) -> R {
    RNG.with(|r| f(&mut r.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// PVP-DIFF 14: 피해 종류는 번역 키로만 — with 안 플레이어 이름(starve·arrow·lava·explosion…)에 속지 않는다
    #[test]
    fn hurt_kind_ignores_player_names() {
        assert_eq!(Hurt::from_death(r#"{"translate":"death.attack.player","with":["starve_cat","arrow99"]}"#), Hurt::Generic);
        assert_eq!(Hurt::from_death(r#"{"translate":"death.attack.player","with":["lavaKing","explosionX"]}"#), Hurt::Generic);
        assert_eq!(Hurt::from_death(r#"{"translate":"death.attack.mob","with":["outOfWorld"]}"#), Hurt::Generic);
        assert_eq!(Hurt::from_death(r#"{"translate":"death.attack.arrow","with":["a","b"]}"#), Hurt::Projectile);
        assert_eq!(Hurt::from_death(r#"{"translate":"death.attack.arrow.item","with":["a","b",{"text":"["}]}"#), Hurt::Projectile);
        assert_eq!(Hurt::from_death(r#"{"translate":"death.attack.starve","with":["arrow"]}"#), Hurt::Starve);
        assert_eq!(Hurt::from_death(r#"{"translate":"death.attack.lava","with":["x"]}"#), Hurt::Fire);
        assert_eq!(Hurt::from_death(r#"{"translate":"death.fell.accident.generic","with":["x"]}"#), Hurt::Fall);
        assert_eq!(Hurt::from_death(r#"{"translate":"death.attack.outOfWorld","with":["x"]}"#), Hurt::Void);
        assert_eq!(Hurt::from_death(r#"{"translate":"death.attack.explosion.player","with":["x",{"translate":"entity.Creeper.name"}]}"#), Hurt::Explosion);
        // JSON 이 깨져도 맨 앞 키로
        assert_eq!(Hurt::from_death("{\"translate\":\"death.attack.arrow\",\"with\":[starve"), Hurt::Projectile);
    }
    #[test]
    fn tables_load() {
        let t = tables();
        assert_eq!(t.list.len(), 25);
        let p = ench(PROTECTION).unwrap();
        assert_eq!((p.weight, p.min[0], p.max[0]), (10, 1, 21));
        assert!(compatible(PROTECTION, UNBREAKING) && !compatible(PROTECTION, FIRE_PROTECTION) && !compatible(SILK_TOUCH, FORTUNE));
        assert!(enchantable(&Item::new(276, 1, 0)) && enchantable(&Item::new(340, 1, 0)) && !enchantable(&Item::new(1, 1, 0)));
        assert!(repairable_with(&Item::new(276, 1, 5), &Item::new(264, 1, 0)));
    }
    #[test]
    fn enchant_add_and_level() {
        let mut s = Item::new(276, 1, 0);
        add(&mut s, SHARPNESS, 3);
        assert_eq!(level(Some(&s), SHARPNESS), 3);
        assert_eq!(damage_bonus(Some(&s), false, false), 3.75);
        let mut b = Item::new(403, 1, 0);
        add_stored(&mut b, 0, 2);
        add_stored(&mut b, 0, 4);
        assert_eq!(get_map(&b), vec![(0, 4)]);
    }
}
