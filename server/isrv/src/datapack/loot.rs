//! ---- isdpack ---- 노획표 — 정품 1.16.5 cyz LootTables (`loot_tables/**.json`, 위 팩 것 하나, minecraft:empty 는 다시 정의 못 함) ·
//! cyy LootTable (pools · functions · 쪼개기 createStackSplitter · fill: 빈 칸 섞기 + shuffleAndSplitItems) ·
//! cyv LootPool (rolls · bonus_rolls · entries · conditions · functions, 무게 고르기) ·
//! 원소 dae…: item · tag(expand) · loot_table · empty · alternatives · group · sequence (dynamic 은 미확인 — 안 냄) ·
//! 함수 dbx…: set_count · set_damage · set_nbt · set_name · set_lore · limit_count · looting_enchant · furnace_smelt · explosion_decay ·
//! apply_bonus(ore_drops · uniform_bonus_count · binomial_with_bonus_count) · enchant_randomly · enchant_with_levels. 나머지 함수는 건너뜀(기록).
//!
//! 덮어쓰기: 서버 속 노획(drops.rs 블록 · mob/living.rs 몹 죽음 · 상자 LootTable)은 isrv 코드 표 = 내장 vanilla 팩이다.
//! 켠 팩에 같은 이름의 표가 있으면 그 표가 이긴다. vanilla 팩을 끄면 정품처럼 내장 노획도 없다 (팩 표만).

use super::pred::{self, Ctx};
use super::res::Manager;
use super::Active;
use crate::jrand::JRandom;
use crate::proto::Item;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Default)]
pub struct Tables {
    pub map: HashMap<String, Value>,
}

const FUNCS: &[&str] = &[
    "set_count", "set_damage", "set_nbt", "set_name", "set_lore", "limit_count", "looting_enchant", "furnace_smelt", "explosion_decay", "apply_bonus",
    "enchant_randomly", "enchant_with_levels",
];

fn warn_funcs(v: &Value, id: &str) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| warn_funcs(x, id)),
        Value::Object(o) => {
            if let Some(f) = o.get("function").and_then(|x| x.as_str()) {
                let f = f.strip_prefix("minecraft:").unwrap_or(f);
                if !FUNCS.contains(&f) {
                    eprintln!("[isrv] 노획표 {id}: 함수 {f} 는 isrv 에 없음 — 건너뜀 (미확인)");
                }
            }
            for (k, x) in o {
                if k == "conditions" {
                    pred::warn_unknown(x, id);
                } else {
                    warn_funcs(x, id);
                }
            }
        }
        _ => {}
    }
}

/// cyz.a(Map): 읽기. minecraft:empty 는 버리고 경고
pub fn load(mgr: &Manager) -> Tables {
    let mut map = HashMap::new();
    for (ns, path) in mgr.list("loot_tables", ".json") {
        let id = format!("{ns}:{}", &path["loot_tables/".len()..path.len() - 5]);
        let Some((_, raw)) = mgr.top(&ns, &path) else { continue };
        match serde_json::from_slice::<Value>(&raw) {
            Ok(v) if v.is_object() => {
                if id == "minecraft:empty" {
                    eprintln!("[isrv] Datapack tried to redefine minecraft:empty loot table, ignoring");
                    continue;
                }
                warn_funcs(&v, &id);
                map.insert(id, v);
            }
            Ok(_) => eprintln!("[isrv] Couldn't parse loot table {id}: expected a JsonObject"),
            Err(e) => eprintln!("[isrv] Couldn't parse data file {id} from {ns}:{path}: {e}"),
        }
    }
    Tables { map }
}

thread_local! {
    static SKIPPED: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::new(Default::default());
}

/// 1.16 아이템 이름 → 1.12 본문 아이템 (없으면 한 번 기록)
fn make(name: &str) -> Option<Item> {
    let full = super::tags::res(name).ok()?;
    match super::tags::item_from16(&full) {
        Some((id, d)) if crate::block::item(id as i32).is_some() => Some(Item::new(id, 1, d)),
        _ => {
            SKIPPED.with(|s| {
                if s.borrow_mut().insert(full.clone()) {
                    eprintln!("[isrv] 노획표 아이템 {full} 은 1.8 본문에 없음 — 건너뜀");
                }
            });
            None
        }
    }
}

fn conds_ok(o: &serde_json::Map<String, Value>, ctx: &Ctx, r: &mut JRandom, act: &Active) -> bool {
    o.get("conditions").and_then(|c| c.as_array()).is_none_or(|a| a.iter().all(|c| pred::test(c, ctx, r, act, 0)))
}

fn set_count(it: &mut Item, n: i32) {
    it.count = n.clamp(0, 127) as i8;
}

/// 함수 하나 (조건이 거짓이면 그대로)
fn apply(f: &Value, mut it: Item, ctx: &Ctx, r: &mut JRandom, act: &Active) -> Item {
    let Some(o) = f.as_object() else { return it };
    if !conds_ok(o, ctx, r, act) {
        return it;
    }
    let name = o.get("function").and_then(|x| x.as_str()).unwrap_or("");
    match name.strip_prefix("minecraft:").unwrap_or(name) {
        "set_count" => {
            let n = pred::int(o.get("count"), r, 1);
            set_count(&mut it, n);
        }
        "set_damage" => {
            // dcf SetItemDamageFunction: 닳는 것만 — damage = floor((1 − f) × 최대)
            let max = crate::block::item(it.id as i32).map(|x| x.max_damage).unwrap_or(0);
            if max > 0 {
                let v = pred::float(o.get("damage"), r, 1.0);
                it.damage = ((1.0 - v) * max as f32).floor() as i16;
            }
        }
        "set_nbt" => {
            if let Some(t) = o.get("tag").and_then(|x| x.as_str()).and_then(|s| crate::snbt::parse(s).ok()) {
                let mut base = it.tag.take().unwrap_or_default();
                for (k, v) in t.0 {
                    base.set(&k, v);
                }
                it.tag = Some(base);
            }
        }
        "set_name" => {
            if let Some(n) = o.get("name") {
                let txt = match n {
                    Value::String(s) => s.clone(),
                    v => crate::tile::plain_line(&v.to_string()),
                };
                let mut tag = it.tag.take().unwrap_or_default();
                let mut d = match tag.get("display") {
                    Some(crate::nbt::Tag::Compound(c)) => c.clone(),
                    _ => Default::default(),
                };
                d.set("Name", crate::nbt::Tag::Str(txt));
                tag.set("display", crate::nbt::Tag::Compound(d));
                it.tag = Some(tag);
            }
        }
        "set_lore" => {
            if let Some(Value::Array(l)) = o.get("lore") {
                let lines: Vec<crate::nbt::Tag> = l.iter().map(|v| crate::nbt::Tag::Str(match v { Value::String(s) => s.clone(), v => crate::tile::plain_line(&v.to_string()) })).collect();
                let mut tag = it.tag.take().unwrap_or_default();
                let mut d = match tag.get("display") {
                    Some(crate::nbt::Tag::Compound(c)) => c.clone(),
                    _ => Default::default(),
                };
                d.set("Lore", crate::nbt::Tag::List(8, lines));
                tag.set("display", crate::nbt::Tag::Compound(d));
                it.tag = Some(tag);
            }
        }
        "limit_count" => {
            let (lo, hi) = match o.get("limit") {
                Some(Value::Number(n)) => {
                    let v = n.as_i64().unwrap_or(0) as i32;
                    (v, v)
                }
                Some(Value::Object(m)) => (m.get("min").and_then(|x| x.as_i64()).map(|x| x as i32).unwrap_or(i32::MIN), m.get("max").and_then(|x| x.as_i64()).map(|x| x as i32).unwrap_or(i32::MAX)),
                _ => (i32::MIN, i32::MAX),
            };
            let c = (it.count as i32).clamp(lo, hi);
            set_count(&mut it, c);
        }
        "looting_enchant" => {
            // dce LootingEnchantFunction: 죽인 쪽이 있을 때 count += round(약탈 × f), limit > 0 이면 자름
            if ctx.killer_kind.is_some() || ctx.by_player {
                let lv = ctx.looting;
                if lv > 0 {
                    let f = lv as f32 * pred::float(o.get("count"), r, 0.0);
                    let mut c = it.count as i32 + f.round() as i32;
                    let lim = o.get("limit").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                    if lim > 0 && c > lim {
                        c = lim;
                    }
                    set_count(&mut it, c);
                }
            }
        }
        "furnace_smelt" => {
            if let Some(sm) = crate::craft::smelt(&it) {
                let mut o2 = sm.out.clone();
                o2.count = it.count;
                it = o2;
            }
        }
        "explosion_decay" => {
            if let Some(rad) = ctx.explosion.filter(|r| *r > 0.0) {
                let p = 1.0 / rad;
                let n = (0..it.count).filter(|_| r.next_float() <= p).count() as i32;
                set_count(&mut it, n);
            }
        }
        "apply_bonus" => {
            let lv = o.get("enchantment").and_then(|x| x.as_str()).and_then(pred::ench_id).map(|id| crate::enchant::level(ctx.tool.as_ref(), id)).unwrap_or(0);
            let p = o.get("parameters");
            let c = it.count as i32;
            let f = o.get("formula").and_then(|x| x.as_str()).unwrap_or("");
            let n = match f.strip_prefix("minecraft:").unwrap_or(f) {
                // dbu.d OreDrops: 레벨 > 0 이면 i = nextInt(레벨 + 2) − 1 (음수면 0), 개수 × (i + 1)
                "ore_drops" => {
                    if lv > 0 {
                        let i = (r.next_int_n(lv + 2) - 1).max(0);
                        c * (i + 1)
                    } else {
                        c
                    }
                }
                // dbu.e UniformBonusCount: 레벨 > 0 이면 + nextInt(배수 × 레벨 + 1)
                "uniform_bonus_count" => {
                    let m = p.and_then(|p| p.get("bonusMultiplier")).and_then(|x| x.as_i64()).unwrap_or(1) as i32;
                    if lv > 0 {
                        c + r.next_int_n(m * lv + 1)
                    } else {
                        c
                    }
                }
                // dbu.b BinomialWithBonusCount: 레벨 + extra 번 probability 로 하나씩
                "binomial_with_bonus_count" => {
                    let extra = p.and_then(|p| p.get("extra")).and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                    let pr = p.and_then(|p| p.get("probability")).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                    c + (0..lv + extra).filter(|_| r.next_float() < pr).count() as i32
                }
                _ => c,
            };
            set_count(&mut it, n);
        }
        "enchant_randomly" => {
            let list: Vec<i16> = match o.get("enchantments").and_then(|x| x.as_array()) {
                Some(a) => a.iter().filter_map(|v| v.as_str()).filter_map(pred::ench_id).collect(),
                None => crate::enchant::list().filter(|e| it.id == 340 || e.table.contains(&it.id)).map(|e| e.id).collect(),
            };
            if !list.is_empty() {
                let id = list[r.next_int_n(list.len() as i32) as usize];
                if let Some(e) = crate::enchant::ench(id) {
                    let lv = if e.max_level > e.min_level { e.min_level + r.next_int_n(e.max_level - e.min_level + 1) } else { e.min_level };
                    // 책이면 마법이 부여된 책으로 (dbz: Items.BOOK → ENCHANTED_BOOK)
                    if it.id == 340 {
                        it.id = 403;
                        crate::enchant::add_stored(&mut it, id, lv);
                    } else {
                        crate::enchant::add(&mut it, id, lv);
                    }
                }
            }
        }
        "enchant_with_levels" => {
            let lv = pred::int(o.get("levels"), r, 0);
            let book = it.id == 340;
            if let Some(es) = crate::enchant::build_list(r, &it, lv) {
                if book {
                    it.id = 403;
                }
                for (id, l) in es {
                    if book {
                        crate::enchant::add_stored(&mut it, id, l);
                    } else {
                        crate::enchant::add(&mut it, id, l);
                    }
                }
            }
        }
        _ => {}
    }
    it
}

fn apply_all(fs: Option<&Value>, mut it: Item, ctx: &Ctx, r: &mut JRandom, act: &Active) -> Item {
    if let Some(Value::Array(a)) = fs {
        for f in a {
            it = apply(f, it, ctx, r, act);
        }
    }
    it
}

/// 원소를 펼쳐 고를 수 있는 낱 원소(무게, 원소, tag expand 의 한 아이템) 목록에 넣는다. 펼쳤으면 참 (dah.expand)
fn expand<'a>(e: &'a Value, ctx: &Ctx, r: &mut JRandom, act: &Active, out: &mut Vec<(i32, &'a Value, Option<String>)>) -> bool {
    let Some(o) = e.as_object() else { return false };
    if !conds_ok(o, ctx, r, act) {
        return false;
    }
    let ty = o.get("type").and_then(|x| x.as_str()).unwrap_or("");
    let w = |o: &serde_json::Map<String, Value>| {
        let weight = o.get("weight").and_then(|x| x.as_i64()).unwrap_or(1) as f32;
        let q = o.get("quality").and_then(|x| x.as_i64()).unwrap_or(0) as f32;
        ((weight + q * ctx.luck).floor() as i32).max(0)
    };
    let children = || o.get("children").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    match ty.strip_prefix("minecraft:").unwrap_or(ty) {
        "alternatives" => {
            if let Some(cs) = o.get("children").and_then(|c| c.as_array()) {
                for c in cs {
                    if expand(c, ctx, r, act, out) {
                        return true;
                    }
                }
            }
            false
        }
        "group" => {
            if let Some(cs) = o.get("children").and_then(|c| c.as_array()) {
                for c in cs {
                    expand(c, ctx, r, act, out);
                }
            }
            true
        }
        "sequence" => {
            let _ = children;
            if let Some(cs) = o.get("children").and_then(|c| c.as_array()) {
                for c in cs {
                    if !expand(c, ctx, r, act, out) {
                        return false;
                    }
                }
            }
            true
        }
        "tag" if o.get("expand").and_then(|x| x.as_bool()).unwrap_or(false) => {
            let t = o.get("name").and_then(|x| x.as_str()).and_then(|n| super::tags::res(n).ok()).unwrap_or_default();
            for n in act.tags.get("items", &t).unwrap_or(&[]) {
                out.push((w(o), e, Some(n.clone())));
            }
            true
        }
        _ => {
            out.push((w(o), e, None));
            true
        }
    }
}

/// 낱 원소 → 아이템들 (원소 함수까지)
fn create(e: &Value, one: Option<&str>, ctx: &Ctx, r: &mut JRandom, act: &Active, depth: u32, out: &mut Vec<Item>) {
    let Some(o) = e.as_object() else { return };
    let ty = o.get("type").and_then(|x| x.as_str()).unwrap_or("");
    let mut got = Vec::new();
    match ty.strip_prefix("minecraft:").unwrap_or(ty) {
        "item" => {
            if let Some(it) = o.get("name").and_then(|x| x.as_str()).and_then(make) {
                got.push(it);
            }
        }
        "tag" => match one {
            Some(n) => got.extend(make(n)),
            None => {
                let t = o.get("name").and_then(|x| x.as_str()).and_then(|n| super::tags::res(n).ok()).unwrap_or_default();
                for n in act.tags.get("items", &t).unwrap_or(&[]) {
                    got.extend(make(n));
                }
            }
        },
        "loot_table" => {
            let id = o.get("name").and_then(|x| x.as_str()).and_then(|n| super::tags::res(n).ok()).unwrap_or_default();
            got.extend(roll_raw(&id, ctx, r, act, depth + 1));
        }
        _ => {}
    }
    for it in got {
        out.push(apply_all(o.get("functions"), it, ctx, r, act));
    }
}

/// cyv.b addRandomItems
fn pool(p: &Value, ctx: &Ctx, r: &mut JRandom, act: &Active, depth: u32, out: &mut Vec<Item>) {
    let Some(o) = p.as_object() else { return };
    if !conds_ok(o, ctx, r, act) {
        return;
    }
    let n = pred::int(o.get("rolls"), r, 1) + (pred::float(o.get("bonus_rolls"), r, 0.0) * ctx.luck).floor() as i32;
    let empty = Vec::new();
    let entries = o.get("entries").and_then(|x| x.as_array()).unwrap_or(&empty);
    for _ in 0..n {
        let mut list = Vec::new();
        for e in entries {
            expand(e, ctx, r, act, &mut list);
        }
        list.retain(|x| x.0 > 0);
        let total: i32 = list.iter().map(|x| x.0).sum();
        if total == 0 || list.is_empty() {
            continue;
        }
        let pick = if list.len() == 1 {
            0
        } else {
            let mut j = r.next_int_n(total);
            let mut k = 0;
            for (i, x) in list.iter().enumerate() {
                j -= x.0;
                if j < 0 {
                    k = i;
                    break;
                }
            }
            k
        };
        let (_, e, one) = &list[pick];
        let mut got = Vec::new();
        create(e, one.as_deref(), ctx, r, act, depth, &mut got);
        for it in got {
            out.push(apply_all(o.get("functions"), it, ctx, r, act));
        }
    }
}

/// 표 하나 (쪼개기 전)
fn roll_raw(id: &str, ctx: &Ctx, r: &mut JRandom, act: &Active, depth: u32) -> Vec<Item> {
    let mut out = Vec::new();
    if depth > 32 {
        return out;
    }
    let Some(t) = act.loot.map.get(id) else { return out };
    let mut raw = Vec::new();
    if let Some(Value::Array(ps)) = t.get("pools") {
        for p in ps {
            pool(p, ctx, r, act, depth, &mut raw);
        }
    }
    for it in raw {
        out.push(apply_all(t.get("functions"), it, ctx, r, act));
    }
    out
}

/// cyy.a(dad) getRandomItems: 표를 굴려 최대 쌓기로 쪼갠 아이템들
pub fn roll(id: &str, ctx: &Ctx, r: &mut JRandom, act: &Active) -> Vec<Item> {
    let mut out = Vec::new();
    for it in roll_raw(id, ctx, r, act, 0) {
        // cyy.a(Consumer) createStackSplitter: 개수가 최대 쌓기보다 많으면 나눔 (0 이하는 버림)
        if it.count <= 0 {
            continue;
        }
        let max = it.max_stack().max(1);
        let mut left = it.count as i32;
        while left > 0 {
            let n = left.min(max);
            let mut c = it.clone();
            c.count = n as i8;
            out.push(c);
            left -= n;
        }
    }
    out
}

/// 팩에 그 표가 있나
pub fn has(id: &str) -> bool {
    super::active().is_some_and(|a| a.loot.map.contains_key(id))
}

/// 블록 부수기 (drops.rs 첫머리): 켠 팩에 `minecraft:blocks/<1.16 이름>` 이 있으면 그 표, 내장 vanilla 가 꺼졌으면 빈 것. None = 내장 그대로
pub fn block_override(state: u16, tool: Option<&Item>, rnd: u64) -> Option<Vec<Item>> {
    block_override16(state, None, tool, rnd)
}

/// ---- fin1165 ---- 1.16 상태까지 (block_state_property 속성 비교 — 문 half·침대 part·반 블록 type …)
pub fn block_override16(state: u16, s16: Option<u32>, tool: Option<&Item>, rnd: u64) -> Option<Vec<Item>> {
    let act = super::active()?;
    let name = s16.and_then(|s| crate::flat::props_of(s)).map(|(n, _)| n).or_else(|| super::tags::block_name16(state))?;
    let id = format!("minecraft:blocks/{}", name.strip_prefix("minecraft:").unwrap_or(name));
    if !act.loot.map.contains_key(&id) {
        return (!act.vanilla).then(Vec::new);
    }
    let ctx = Ctx { tool: tool.cloned(), block: Some(state), block16: s16, ..Default::default() };
    let mut r = JRandom::new(rnd as i64);
    Some(roll(&id, &ctx, &mut r, &act))
}

/// 몹 죽음 (mob/living.rs on_death): `minecraft:entities/<1.16 이름>` 이 팩에 있으면 그 표 (dropFewItems·rareDrop 자리). None = 내장 그대로
pub fn entity_override(kind16: &str, by_player: bool, killer16: Option<&str>, looting: i32, on_fire: bool, rnd: i64) -> Option<Vec<Item>> {
    let act = super::active()?;
    let id = format!("minecraft:entities/{}", kind16.strip_prefix("minecraft:").unwrap_or(kind16));
    if !act.loot.map.contains_key(&id) {
        return (!act.vanilla).then(Vec::new);
    }
    let ctx = Ctx { by_player, killer_kind: killer16.map(str::to_string), this_kind: Some(kind16.to_string()), this_on_fire: on_fire, looting, ..Default::default() };
    let mut r = JRandom::new(rnd);
    Some(roll(&id, &ctx, &mut r, &act))
}

/// ---- mob1165 ---- gameplay 표 (피글린 물물교환 bet.i: THIS_ENTITY = 그 몹, 무작위 = 세계). 표가 없으면 빈 것
pub fn gameplay(id: &str, this16: &str, rnd: i64) -> Vec<Item> {
    let Some(act) = super::active() else { return vec![] };
    let ctx = Ctx { this_kind: Some(this16.to_string()), ..Default::default() };
    let mut r = JRandom::new(rnd);
    roll(id, &ctx, &mut r, &act)
}

/// 몹 노획을 팩(또는 vanilla 끔)이 맡나
pub fn entity_overridden(kind16: &str) -> bool {
    let Some(act) = super::active() else { return false };
    !act.vanilla || act.loot.map.contains_key(&format!("minecraft:entities/{}", kind16.strip_prefix("minecraft:").unwrap_or(kind16)))
}

/// Collections.shuffle(list, Random)
fn shuffle<T>(v: &mut [T], r: &mut JRandom) {
    for i in (1..v.len()).rev() {
        let j = r.next_int_n(i as i32 + 1) as usize;
        v.swap(i, j);
    }
}

/// cyy.a(aon, dad) fill: 빈 칸을 섞고 shuffleAndSplitItems 로 나눠 넣는다. `slots` = 칸 내용 (Some = 차 있음). 넣은 (칸, 아이템)
pub fn fill(id: &str, slots: &[Option<Item>], seed: i64, ctx: &Ctx) -> Vec<(usize, Item)> {
    let Some(act) = super::active() else { return vec![] };
    let mut r = if seed == 0 { JRandom::new(crate::level::now_ms() ^ 0x5DEE_CE66) } else { JRandom::new(seed) };
    let mut items = roll(id, ctx, &mut r, &act);
    // cyy.a(aon, Random) getAvailableSlots: 빈 칸 목록 섞기
    let mut free: Vec<usize> = (0..slots.len()).filter(|&k| slots[k].is_none()).collect();
    shuffle(&mut free, &mut r);
    // shuffleAndSplitItems
    let mut split = Vec::new();
    let mut keep = Vec::new();
    for it in items.drain(..) {
        if it.count <= 0 {
            continue;
        }
        if it.count > 1 {
            split.push(it);
        } else {
            keep.push(it);
        }
    }
    let mut items = keep;
    while free.len() as i64 - items.len() as i64 - split.len() as i64 > 0 && !split.is_empty() {
        let k = r.next_int_n(split.len() as i32) as usize;
        let mut a = split.remove(k);
        // afm.a(random, 1, a.count / 2)
        let hi = (a.count as i32 / 2).max(1);
        let i = if hi <= 1 { 1 } else { 1 + r.next_int_n(hi) };
        let mut b = a.clone();
        b.count = i as i8;
        a.count -= i as i8;
        if a.count > 1 && r.next_bool() {
            split.push(a);
        } else {
            items.push(a);
        }
        if b.count > 1 && r.next_bool() {
            split.push(b);
        } else {
            items.push(b);
        }
    }
    items.extend(split);
    shuffle(&mut items, &mut r);
    let mut out = Vec::new();
    for it in items {
        let Some(k) = free.pop() else {
            eprintln!("[isrv] Tried to over-fill a container");
            break;
        };
        out.push((k, it));
    }
    out
}

/// 틱마다 세계 값 (weather_check·time_check 용)
pub fn set_world(srv: &crate::server::Server) {
    let w = pred::World { raining: srv.level.data.boolean("raining"), thundering: srv.level.data.boolean("thundering"), day_time: srv.level.day_time() % 24000 };
    pred::WORLD.with(|c| c.set(w));
}

/// cbb? RandomizableContainerBlockEntity.unpackLootTable: 상자 타일 NBT 에 `LootTable` 이 있으면 (팩 표로) 채우고 LootTable·LootTableSeed 를 지운다.
/// 창을 열 때 부른다 (정품은 열기·호퍼·부수기 때도 — isrv 는 열기만, 미확인). 플레이어가 열면 그 사람 행운(luck)·killer_player 문맥 (미확인: 행운 0)
pub fn unpack_tile(p: (i32, i32, i32)) {
    if super::active().is_none() {
        return;
    }
    let want = crate::container::tiles::with(|t| {
        let x = t.map.get_mut(&p)?;
        let id = x.nbt.get("LootTable").and_then(|v| v.str()).map(str::to_string)?;
        let seed = x.nbt.int("LootTableSeed");
        x.nbt.remove("LootTable");
        x.nbt.remove("LootTableSeed");
        x.dirty = true;
        Some((id, seed, x.items.clone()))
    });
    let Some((id, seed, slots)) = want else { return };
    let id = super::tags::res(&id).unwrap_or(id);
    for (k, it) in fill(&id, &slots, seed, &Ctx::default()) {
        crate::container::tiles::set(p, k, Some(it));
    }
}
