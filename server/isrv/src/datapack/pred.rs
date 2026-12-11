//! ---- isdpack ---- 술어(조건) — 정품 1.16.5 cza PredicateManager (`predicates/**.json`, 한 파일 = 조건 하나 또는 배열 = 모두 참) 와
//! 노획표 조건 dbo LootItemConditions 의 종류들, 수 dap/dau RandomValueBounds·ConstantIntValue·BinomialDistributionGenerator.
//!
//! 판정하는 조건: inverted · alternative · reference · random_chance · random_chance_with_looting · killed_by_player · survives_explosion ·
//! match_tool(item·tag·count·durability·enchantments·nbt 일부) · block_state_property(블록 이름만 — 속성은 미확인) · table_bonus ·
//! entity_properties(type·flags is_on_fire/is_sneaking 일부) · weather_check · time_check · value_check(상수 값).
//! 못 하는 조건(entity_scores·damage_source_properties·location_check 의 세부 …)은 **거짓**으로 두고 읽을 때 한 번 기록한다 (미확인).

use super::res::Manager;
use crate::jrand::JRandom;
use crate::proto::Item;
use serde_json::Value;
use std::collections::HashMap;

/// 노획 문맥 (dad LootContext 의 매개변수 중 isrv 가 채우는 것)
#[derive(Default, Clone)]
pub struct Ctx {
    /// 도구 (dcx.i TOOL)
    pub tool: Option<Item>,
    /// 약탈 레벨 (죽인 쪽 손 — dcx.d KILLER_ENTITY 의 looting)
    pub looting: i32,
    /// dcx.b LAST_DAMAGE_PLAYER 있음
    pub by_player: bool,
    /// 이 엔티티 1.16 종류 이름 (dcx.a THIS_ENTITY)
    pub this_kind: Option<String>,
    pub this_on_fire: bool,
    pub this_sneaking: bool,
    /// 죽인 쪽 종류 (dcx.d KILLER_ENTITY)
    pub killer_kind: Option<String>,
    /// 부순 블록 (dcx.g BLOCK_STATE, 1.8 본문)
    pub block: Option<u16>,
    /// ---- fin1165 ---- 부순 블록의 1.16 상태 (보존 칸 — 1.8 본문 하나에 1.16 상태 여럿이 걸린 것). None 이면 본문에서 푼 것
    pub block16: Option<u32>,
    /// dcx.j EXPLOSION_RADIUS
    pub explosion: Option<f32>,
    pub luck: f32,
}

/// 틱마다 갱신하는 세계 값 (weather_check·time_check — 조합·부수기 길에는 서버가 없어서)
#[derive(Default, Clone, Copy)]
pub struct World {
    pub raining: bool,
    pub thundering: bool,
    pub day_time: i64,
}

thread_local! {
    pub static WORLD: std::cell::Cell<World> = const { std::cell::Cell::new(World { raining: false, thundering: false, day_time: 0 }) };
}

#[derive(Default)]
pub struct Preds {
    pub map: HashMap<String, Value>,
}

/// cza.a(…): predicates/**.json — 배열이면 「모두 참」 한 조건으로 (dbo.a AND)
pub fn load(mgr: &Manager) -> Preds {
    let mut map = HashMap::new();
    for (ns, path) in mgr.list("predicates", ".json") {
        let id = format!("{ns}:{}", &path["predicates/".len()..path.len() - 5]);
        let Some((_, raw)) = mgr.top(&ns, &path) else { continue };
        match serde_json::from_slice::<Value>(&raw) {
            Ok(v) if v.is_object() || v.is_array() => {
                warn_unknown(&v, &id);
                map.insert(id, v);
            }
            Ok(_) => eprintln!("[isrv] Couldn't parse loot table {id}: expected object or array"),
            Err(e) => eprintln!("[isrv] Couldn't parse data file {id} from {ns}:{path}: {e}"),
        }
    }
    Preds { map }
}

const KNOWN: &[&str] = &[
    "inverted", "alternative", "reference", "random_chance", "random_chance_with_looting", "killed_by_player", "survives_explosion", "match_tool",
    "block_state_property", "table_bonus", "entity_properties", "weather_check", "time_check", "value_check",
];

/// 모르는(못 하는) 조건 종류를 한 번 찍는다
pub fn warn_unknown(v: &Value, origin: &str) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| warn_unknown(x, origin)),
        Value::Object(o) => {
            if let Some(c) = o.get("condition").and_then(|x| x.as_str()) {
                let c = c.strip_prefix("minecraft:").unwrap_or(c);
                if !KNOWN.contains(&c) {
                    eprintln!("[isrv] {origin}: 조건 {c} 는 isrv 에 없음 — 거짓으로 봄 (미확인)");
                }
            }
            for k in ["term", "terms", "conditions"] {
                if let Some(x) = o.get(k) {
                    warn_unknown(x, origin);
                }
            }
        }
        _ => {}
    }
}

/// 수 (dap RandomIntGenerator): 숫자 = 상수, {min,max} 또는 type uniform = 고른 분포, type binomial = n·p
pub fn int(v: Option<&Value>, r: &mut JRandom, def: i32) -> i32 {
    let Some(v) = v else { return def };
    match v {
        Value::Number(n) => n.as_f64().map(|f| f as i32).unwrap_or(def),
        Value::Object(o) => {
            let ty = o.get("type").and_then(|t| t.as_str()).unwrap_or("minecraft:uniform");
            match ty.strip_prefix("minecraft:").unwrap_or(ty) {
                "binomial" => {
                    let n = o.get("n").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                    let p = o.get("p").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                    (0..n).filter(|_| r.next_float() < p).count() as i32
                }
                "constant" => o.get("value").and_then(|x| x.as_f64()).unwrap_or(def as f64) as i32,
                _ => {
                    // dau.a(Random) getInt: afm.a(random, floor(min), floor(max)) = min + nextInt(max − min + 1)
                    let min = o.get("min").and_then(|x| x.as_f64()).unwrap_or(0.0).floor() as i32;
                    let max = o.get("max").and_then(|x| x.as_f64()).unwrap_or(0.0).floor() as i32;
                    if min >= max {
                        min
                    } else {
                        min + r.next_int_n(max - min + 1)
                    }
                }
            }
        }
        _ => def,
    }
}

pub fn float(v: Option<&Value>, r: &mut JRandom, def: f32) -> f32 {
    let Some(v) = v else { return def };
    match v {
        Value::Number(n) => n.as_f64().map(|f| f as f32).unwrap_or(def),
        Value::Object(o) => {
            let ty = o.get("type").and_then(|t| t.as_str()).unwrap_or("minecraft:uniform");
            match ty.strip_prefix("minecraft:").unwrap_or(ty) {
                "binomial" => int(Some(v), r, 0) as f32,
                "constant" => o.get("value").and_then(|x| x.as_f64()).unwrap_or(def as f64) as f32,
                _ => {
                    // afm.a(random, min, max) nextFloat: min >= max 면 min, 아니면 nextFloat·(max−min)+min
                    let min = o.get("min").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                    let max = o.get("max").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                    if min >= max {
                        min
                    } else {
                        r.next_float() * (max - min) + min
                    }
                }
            }
        }
        _ => def,
    }
}

/// MinMaxBounds (숫자 또는 {min,max})
pub fn bound(v: Option<&Value>, x: f64) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|n| (n - x).abs() < 1e-9),
        Some(Value::Object(o)) => o.get("min").and_then(Value::as_f64).is_none_or(|m| x >= m) && o.get("max").and_then(Value::as_f64).is_none_or(|m| x <= m),
        _ => false,
    }
}

/// 1.16 마법부여 이름 → 1.8/1.12 번호
pub fn ench_id(name: &str) -> Option<i16> {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    Some(match n {
        "protection" => 0,
        "fire_protection" => 1,
        "feather_falling" => 2,
        "blast_protection" => 3,
        "projectile_protection" => 4,
        "respiration" => 5,
        "aqua_affinity" => 6,
        "thorns" => 7,
        "depth_strider" => 8,
        "frost_walker" => 9,
        "binding_curse" => 10,
        "sharpness" => 16,
        "smite" => 17,
        "bane_of_arthropods" => 18,
        "knockback" => 19,
        "fire_aspect" => 20,
        "looting" => 21,
        "sweeping" => 22,
        "efficiency" => 32,
        "silk_touch" => 33,
        "unbreaking" => 34,
        "fortune" => 35,
        "power" => 48,
        "punch" => 49,
        "flame" => 50,
        "infinity" => 51,
        "luck_of_the_sea" => 61,
        "lure" => 62,
        "mending" => 70,
        "vanishing_curse" => 71,
        _ => return None,
    })
}

/// bz ItemPredicate (1.16.5: item 하나 · tag · count · durability · enchantments · nbt)
pub fn item_ok(p: &Value, it: Option<&Item>, tags: &super::tags::Tags) -> bool {
    let Some(o) = p.as_object() else { return true };
    if o.is_empty() {
        return true;
    }
    let Some(it) = it else { return false };
    if let Some(n) = o.get("item").and_then(|x| x.as_str()) {
        let full = super::tags::res(n).unwrap_or_default();
        if super::tags::item_name16(it.id, it.damage) != Some(full.as_str()) {
            return false;
        }
    }
    if let Some(t) = o.get("tag").and_then(|x| x.as_str()) {
        let full = super::tags::res(t).unwrap_or_default();
        if !tags.item_has(&full, it.id, it.damage) {
            return false;
        }
    }
    if !bound(o.get("count"), it.count as f64) {
        return false;
    }
    if o.contains_key("durability") {
        let max = crate::block::item(it.id as i32).map(|r| r.max_damage).unwrap_or(0);
        if max <= 0 || !bound(o.get("durability"), (max - it.damage as i32) as f64) {
            return false;
        }
    }
    if let Some(Value::Array(es)) = o.get("enchantments") {
        for e in es {
            let lv = match e.get("enchantment").and_then(|x| x.as_str()) {
                Some(n) => match ench_id(n) {
                    Some(id) => crate::enchant::level(Some(it), id),
                    None => return false,
                },
                // 이름 없음 = 아무 마법부여 (cb EnchantmentPredicate: 하나라도 레벨 범위에 들면)
                None => crate::enchant::get_map(it).iter().map(|e| e.1).max().unwrap_or(0),
            };
            if lv == 0 || !bound(e.get("levels"), lv as f64) {
                return false;
            }
        }
    }
    if let Some(n) = o.get("nbt").and_then(|x| x.as_str()) {
        // cm NbtPredicate: 주어진 꼴이 아이템 tag 안에 들어 있나 (mq.a 부분 비교)
        let Ok(want) = crate::snbt::parse(n) else { return false };
        let have = it.tag.clone().unwrap_or_default();
        if !nbt_sub(&crate::nbt::Tag::Compound(want), &crate::nbt::Tag::Compound(have)) {
            return false;
        }
    }
    true
}

/// mq.a(a, b, true) compareNbt: a 의 칸이 b 에 모두 있나 (목록은 a 의 원소마다 b 에 맞는 것이 있나)
pub fn nbt_sub(a: &crate::nbt::Tag, b: &crate::nbt::Tag) -> bool {
    use crate::nbt::Tag;
    match (a, b) {
        (Tag::Compound(x), Tag::Compound(y)) => x.0.iter().all(|(k, v)| y.get(k).is_some_and(|w| nbt_sub(v, w))),
        (Tag::List(_, x), Tag::List(_, y)) => x.is_empty() && y.is_empty() || x.iter().all(|v| y.iter().any(|w| nbt_sub(v, w))),
        _ => a == b,
    }
}

/// dbo 조건 하나 (또는 배열 = 모두)
pub fn test(c: &Value, ctx: &Ctx, r: &mut JRandom, act: &super::Active, depth: u32) -> bool {
    if depth > 32 {
        // czg ValidationContext: 「Detected infinite loop in loot tables」 — 정품은 읽을 때 막는다
        return false;
    }
    if let Value::Array(a) = c {
        return a.iter().all(|x| test(x, ctx, r, act, depth + 1));
    }
    let Some(o) = c.as_object() else { return false };
    let kind = o.get("condition").and_then(|x| x.as_str()).unwrap_or("");
    let kind = kind.strip_prefix("minecraft:").unwrap_or(kind);
    let f = |k: &str| o.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
    match kind {
        "inverted" => o.get("term").is_some_and(|t| !test(t, ctx, r, act, depth + 1)),
        "alternative" => o.get("terms").and_then(|t| t.as_array()).is_some_and(|ts| ts.iter().any(|t| test(t, ctx, r, act, depth + 1))),
        "reference" => {
            let id = o.get("name").and_then(|x| x.as_str()).and_then(|n| super::tags::res(n).ok()).unwrap_or_default();
            match act.preds.map.get(&id) {
                Some(p) => test(p, ctx, r, act, depth + 1),
                None => false,
            }
        }
        "random_chance" => r.next_float() < f("chance"),
        "random_chance_with_looting" => r.next_float() < f("chance") + ctx.looting as f32 * f("looting_multiplier"),
        "killed_by_player" => ctx.by_player != o.get("inverse").and_then(|x| x.as_bool()).unwrap_or(false),
        // dbi ExplosionCondition: 폭발 반지름이 있으면 1/반지름 확률로 남음
        "survives_explosion" => match ctx.explosion {
            Some(rad) if rad > 0.0 => r.next_float() <= 1.0 / rad,
            _ => true,
        },
        "match_tool" => item_ok(o.get("predicate").unwrap_or(&Value::Null), ctx.tool.as_ref(), &act.tags),
        "block_state_property" => {
            let Some(b) = ctx.block else { return false };
            let want = o.get("block").and_then(|x| x.as_str()).and_then(|n| super::tags::res(n).ok()).unwrap_or_default();
            if super::tags::block_name16(b) != Some(want.as_str()) {
                return false;
            }
            // ---- fin1165 ---- cy StatePropertiesPredicate: 속성마다 값 그대로(문자열·수·참거짓) 또는 {min, max} 범위 (정수 속성)
            let Some(props) = o.get("properties").and_then(|p| p.as_object()).filter(|p| !p.is_empty()) else { return true };
            let s16 = ctx.block16.unwrap_or_else(|| crate::flat::state16(b));
            let Some((_, have)) = crate::flat::props_of(s16) else { return false };
            props.iter().all(|(k, want)| {
                let Some(v) = have.iter().find(|(n, _)| n == k).map(|(_, v)| *v) else { return false };
                match want {
                    Value::Object(r) => {
                        let Ok(n) = v.parse::<i64>() else { return false };
                        let lo = r.get("min").and_then(|x| x.as_i64().or_else(|| x.as_str().and_then(|s| s.parse().ok())));
                        let hi = r.get("max").and_then(|x| x.as_i64().or_else(|| x.as_str().and_then(|s| s.parse().ok())));
                        lo.is_none_or(|lo| n >= lo) && hi.is_none_or(|hi| n <= hi)
                    }
                    Value::String(w) => v == w,
                    Value::Bool(w) => v == if *w { "true" } else { "false" },
                    Value::Number(w) => v == w.to_string(),
                    _ => false,
                }
            })
        }
        "table_bonus" => {
            let lv = o.get("enchantment").and_then(|x| x.as_str()).and_then(ench_id).map(|id| crate::enchant::level(ctx.tool.as_ref(), id)).unwrap_or(0);
            let ch: Vec<f32> = o.get("chances").and_then(|x| x.as_array()).map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect()).unwrap_or_default();
            if ch.is_empty() {
                return false;
            }
            let p = ch[(lv as usize).min(ch.len() - 1)];
            r.next_float() < p
        }
        "entity_properties" => {
            let who = o.get("entity").and_then(|x| x.as_str()).unwrap_or("this");
            let pr = o.get("predicate").cloned().unwrap_or(Value::Null);
            let (kind, fire, sneak) = match who {
                "this" => (ctx.this_kind.clone(), ctx.this_on_fire, ctx.this_sneaking),
                "killer" | "direct_killer" => (ctx.killer_kind.clone(), false, false),
                "killer_player" => (ctx.by_player.then(|| "minecraft:player".to_string()), false, false),
                _ => (None, false, false),
            };
            let Some(kind) = kind else { return false };
            let Some(po) = pr.as_object() else { return true };
            for (k, v) in po {
                match k.as_str() {
                    "type" => {
                        let t = v.as_str().unwrap_or("");
                        let ok = match t.strip_prefix('#') {
                            Some(tag) => act.tags.entity_has(&super::tags::res(tag).unwrap_or_default(), &kind),
                            None => super::tags::res(t).ok().as_deref() == Some(kind.as_str()),
                        };
                        if !ok {
                            return false;
                        }
                    }
                    "flags" => {
                        if v.get("is_on_fire").and_then(|x| x.as_bool()).is_some_and(|b| b != fire) {
                            return false;
                        }
                        if v.get("is_sneaking").and_then(|x| x.as_bool()).is_some_and(|b| b != sneak) {
                            return false;
                        }
                    }
                    // 미확인: location·effects·nbt·equipment·distance … — 있으면 거짓
                    _ => return false,
                }
            }
            true
        }
        "weather_check" => {
            let w = WORLD.with(|w| w.get());
            o.get("raining").and_then(|x| x.as_bool()).is_none_or(|b| b == w.raining) && o.get("thundering").and_then(|x| x.as_bool()).is_none_or(|b| b == w.thundering)
        }
        "time_check" => {
            // dbn TimeCheck: 하루 시각(period 가 있으면 그 나머지)이 value 범위에 드나
            let w = WORLD.with(|w| w.get());
            let mut t = w.day_time;
            if let Some(p) = o.get("period").and_then(|x| x.as_i64()).filter(|p| *p > 0) {
                t %= p;
            }
            let v = o.get("value");
            match v {
                Some(Value::Object(m)) => m.get("min").and_then(|x| x.as_f64()).is_none_or(|a| t as f64 >= a) && m.get("max").and_then(|x| x.as_f64()).is_none_or(|b| t as f64 <= b),
                Some(Value::Number(n)) => n.as_i64() == Some(t),
                _ => true,
            }
        }
        "value_check" => {
            let v = int(o.get("value"), r, 0) as f64;
            bound(o.get("range"), v)
        }
        _ => false,
    }
}
