//! ---- fix12s-struct ---- 1.12 상자 노획표 (정품 bfn LootTableList · LootTable.fillInventory · LootPool.createLootRoll ·
//! LootEntryItem · RandomValueRange · SetCount/SetMetadata/EnchantWithLevels/EnchantRandomly). 표 JSON 은 정품 jar 의
//! `assets/minecraft/loot_tables/<이름>.json` 을 실행 때 읽는다 (structgen.rs 의 jar 찾기). 1.13+ 데이터팩이 켜진 서버는 datapack/loot.rs 몫.
//! 행운(luck)은 0 (isrv 에 luck 속성 없음 — 미확인), 조건(conditions)이 있는 표는 그 원소를 건너뛴다(구조물 상자 세 표엔 없음).

use crate::jrand::JRandom;
use crate::proto::Item;
use serde_json::Value;

/// RandomValueRange.generateInt: min==max 면 그 값, 아니면 MathHelper.getInt(rand, min, max)
fn range_int(v: Option<&Value>, r: &mut JRandom, def: i32) -> i32 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(def as f64).floor() as i32,
        Some(Value::Object(o)) => {
            let min = o.get("min").and_then(Value::as_f64).unwrap_or(0.0);
            let max = o.get("max").and_then(Value::as_f64).unwrap_or(min);
            if min == max {
                min.floor() as i32
            } else {
                let (a, b) = (min.floor() as i32, max.floor() as i32);
                if a >= b {
                    a
                } else {
                    r.next_int_n(b - a + 1) + a
                }
            }
        }
        _ => def,
    }
}

fn item_of(name: &str) -> Option<Item> {
    let row = crate::block::item_by_name(name)?;
    Some(Item::new(row.id as i16, 1, 0))
}

fn apply(f: &Value, mut it: Item, r: &mut JRandom) -> Item {
    let Some(o) = f.as_object() else { return it };
    if o.contains_key("conditions") {
        return it;
    }
    let name = o.get("function").and_then(Value::as_str).unwrap_or("");
    match name.strip_prefix("minecraft:").unwrap_or(name) {
        "set_count" => it.count = range_int(o.get("count"), r, 1).clamp(0, 127) as i8,
        "set_data" => it.damage = range_int(o.get("data"), r, 0) as i16,
        // EnchantmentHelper.addRandomEnchantment(rand, stack, level, treasure)
        "enchant_with_levels" => {
            let lv = range_int(o.get("levels"), r, 0);
            let treasure = o.get("treasure").and_then(Value::as_bool).unwrap_or(false);
            let book = it.id == 340;
            let es = crate::enchant::build_list12(r, &it, lv, treasure);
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
        "enchant_randomly" => {
            // REGISTRY(번호 순) 중 책이거나 붙일 수 있는 것
            let list: Vec<i16> = crate::enchant::list().filter(|e| it.id == 340 || e.table.contains(&it.id)).map(|e| e.id).collect();
            if !list.is_empty() {
                let id = list[r.next_int_n(list.len() as i32) as usize];
                if let Some(e) = crate::enchant::ench(id) {
                    let lv = if e.min_level >= e.max_level { e.min_level } else { r.next_int_n(e.max_level - e.min_level + 1) + e.min_level };
                    if it.id == 340 {
                        it = Item::new(403, it.count, 0);
                        crate::enchant::add_stored(&mut it, id, lv);
                    } else {
                        crate::enchant::add(&mut it, id, lv);
                    }
                }
            }
        }
        f => eprintln!("[isrv] 1.12 노획표 함수 {f} 는 없음 — 건너뜀 (미확인)"),
    }
    it
}

/// RandomValueRange.generateFloat: bonus_rolls 용
fn range_float(v: Option<&Value>, r: &mut JRandom, def: f32) -> f32 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(def as f64) as f32,
        Some(Value::Object(o)) => {
            let min = o.get("min").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let max = o.get("max").and_then(Value::as_f64).unwrap_or(min as f64) as f32;
            if min >= max {
                min
            } else {
                r.next_float() * (max - min) + min
            }
        }
        _ => def,
    }
}

/// LootTable.generateLootForPools (행운 0)
pub fn roll(t: &Value, r: &mut JRandom) -> Vec<Item> {
    roll_with_luck(t, r, 0.0)
}

/// LootTable.generateLootForPools — generic.luck 을 bonus_rolls 및 entry quality 에 반영
pub fn roll_with_luck(t: &Value, r: &mut JRandom, luck: f32) -> Vec<Item> {
    let mut out = Vec::new();
    for pool in t.get("pools").and_then(Value::as_array).into_iter().flatten() {
        if pool.get("conditions").is_some() {
            continue;
        }
        let base_rolls = range_int(pool.get("rolls"), r, 1);
        let bonus = (range_float(pool.get("bonus_rolls"), r, 0.0) * luck).floor() as i32;
        let n = (base_rolls + bonus).max(0);
        let entries: Vec<&Value> = pool.get("entries").and_then(Value::as_array).into_iter().flatten().filter(|e| e.get("conditions").is_none()).collect();
        // getEffectiveWeight = max(floor(weight + quality·luck), 0) — 0 인 것은 빼고 합
        let w = |e: &Value| {
            let base = e.get("weight").and_then(Value::as_i64).unwrap_or(1) as f32;
            let q = e.get("quality").and_then(Value::as_i64).unwrap_or(0) as f32;
            ((base + q * luck).floor() as i32).max(0)
        };
        let list: Vec<&Value> = entries.into_iter().filter(|e| w(e) > 0).collect();
        let total: i32 = list.iter().map(|e| w(e)).sum();
        for _ in 0..n {
            if total == 0 || list.is_empty() {
                break;
            }
            let mut k = r.next_int_n(total);
            for e in &list {
                k -= w(e);
                if k < 0 {
                    add_entry(e, r, luck, &mut out);
                    break;
                }
            }
        }
    }
    out
}

/// LootEntryItem.addLoot: 함수 적용 → 최대 쌓기보다 많으면 나눔
fn add_entry(e: &Value, r: &mut JRandom, luck: f32, out: &mut Vec<Item>) {
    match e.get("type").and_then(Value::as_str).unwrap_or("item") {
        "item" => {
            let name = e.get("name").and_then(Value::as_str).unwrap_or("");
            let Some(mut it) = item_of(name) else {
                eprintln!("[isrv] 1.12 노획표 아이템 {name} 없음 — 건너뜀");
                return;
            };
            for f in e.get("functions").and_then(Value::as_array).into_iter().flatten() {
                it = apply(f, it, r);
            }
            if it.count > 0 {
                let max = it.max_stack().max(1);
                if (it.count as i32) < max {
                    out.push(it);
                } else {
                    let mut i = it.count as i32;
                    while i > 0 {
                        let mut c = it.clone();
                        c.count = i.min(max) as i8;
                        i -= c.count as i32;
                        out.push(c);
                    }
                }
            }
        }
        "loot_table" => {
            if let Some(t) = e.get("name").and_then(Value::as_str).and_then(table) {
                out.extend(roll_with_luck(&t, r, luck));
            }
        }
        _ => {}
    }
}

fn shuffle<T>(v: &mut [T], r: &mut JRandom) {
    for i in (1..v.len()).rev() {
        let j = r.next_int_n(i as i32 + 1) as usize;
        v.swap(i, j);
    }
}

/// LootTable.fillInventory: 굴림 → 빈 칸 섞기 → shuffleItems → 빈 칸 끝에서부터 넣음
pub fn fill(t: &Value, slots: &[Option<Item>], seed: i64) -> Vec<(usize, Item)> {
    fill_with_luck(t, slots, seed, 0.0)
}

/// LootTable.fillInventory (행운 포함)
pub fn fill_with_luck(t: &Value, slots: &[Option<Item>], seed: i64, luck: f32) -> Vec<(usize, Item)> {
    let mut r = if seed == 0 { JRandom::new(crate::level::now_ms() ^ 0x5DEE_CE66) } else { JRandom::new(seed) };
    let items = roll_with_luck(t, &mut r, luck);
    let mut free: Vec<usize> = (0..slots.len()).filter(|&k| slots[k].is_none()).collect();
    shuffle(&mut free, &mut r);
    // shuffleItems(list, 빈 칸 수, rand)
    let mut split = Vec::new();
    let mut keep = Vec::new();
    for it in items {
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
    let n = free.len() as i64;
    while n - items.len() as i64 - split.len() as i64 > 0 && !split.is_empty() {
        let k = r.next_int_n(split.len() as i32) as usize;
        let mut a = split.remove(k);
        let hi = a.count as i32 / 2;
        // MathHelper.getInt(rand, 1, count/2)
        let i = if 1 >= hi { 1 } else { r.next_int_n(hi) + 1 };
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

/// 노획표 하나 (`minecraft:chests/end_city_treasure`) — 정품 jar 에서, 이름마다 한 번
pub fn table(id: &str) -> Option<Value> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static C: OnceLock<Mutex<HashMap<String, Option<Value>>>> = OnceLock::new();
    let c = C.get_or_init(Default::default);
    if let Some(v) = c.lock().unwrap().get(id) {
        return v.clone();
    }
    let path = id.strip_prefix("minecraft:").unwrap_or(id);
    let v = super::structgen::jar_read(&format!("assets/minecraft/loot_tables/{path}.json")).and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    if v.is_none() {
        eprintln!("[isrv] 1.12 노획표 {id} 를 정품 jar 에서 못 읽음 — 상자는 빈 채로");
    }
    c.lock().unwrap().insert(id.to_string(), v.clone());
    v
}

/// TileEntityLockableLoot.fillWithLoot: 1.12·데이터팩 없는 서버에서 상자 타일 NBT 의 LootTable 을 굴리고 지운다 (창을 열 때)
pub fn unpack_tile(p: (i32, i32, i32), luck: f32) {
    if !crate::ver::current().v19() || crate::datapack::active().is_some() {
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
    let Some(t) = table(&id) else { return };
    for (k, it) in fill_with_luck(&t, &slots, seed, luck) {
        crate::container::tiles::set(p, k, Some(it));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roll_igloo_like() {
        let t: Value = serde_json::from_str(
            r#"{"pools":[{"rolls":{"min":2,"max":8},"entries":[{"type":"item","name":"minecraft:apple","weight":15,"functions":[{"function":"minecraft:set_count","count":{"min":1,"max":3}}]},{"type":"item","name":"minecraft:coal","weight":15}]},{"rolls":1,"entries":[{"type":"item","name":"minecraft:golden_apple","weight":1,"functions":[{"function":"set_data","data":1}]}]}]}"#,
        )
        .unwrap();
        let slots = vec![None; 27];
        let out = fill(&t, &slots, 12345);
        assert!(out.iter().any(|(_, i)| i.id == 322 && i.damage == 1), "황금 사과 1 (마법)");
        assert!(out.len() >= 3 && out.iter().all(|(k, _)| *k < 27));
        // 같은 씨앗 → 같은 결과
        let again = fill(&t, &slots, 12345);
        assert_eq!(out.iter().map(|(k, i)| (*k, i.id, i.count)).collect::<Vec<_>>(), again.iter().map(|(k, i)| (*k, i.id, i.count)).collect::<Vec<_>>());
    }

    #[test]
    fn luck_affects_bonus_rolls_and_quality() {
        // rolls=1, bonus_rolls=2 -> luck 0 gives 1 roll; luck 2 gives 1 + floor(2*2) = 5 rolls
        // quality: coal weight=10 quality=-5 (0 at luck=2), diamond weight=0 quality=5 (10 at luck=2)
        let t: Value = serde_json::from_str(
            r#"{"pools":[{"rolls":1,"bonus_rolls":2,"entries":[{"type":"item","name":"minecraft:coal","weight":10,"quality":-5},{"type":"item","name":"minecraft:diamond","weight":0,"quality":5}]}]}"#,
        )
        .unwrap();
        let mut r0 = JRandom::new(77);
        let items0 = roll_with_luck(&t, &mut r0, 0.0);
        assert_eq!(items0.len(), 1);
        assert_eq!(items0[0].id, 263, "luck 0 picks coal");

        let mut r2 = JRandom::new(77);
        let items2 = roll_with_luck(&t, &mut r2, 2.0);
        assert_eq!(items2.len(), 5, "luck 2 adds 4 bonus rolls");
        assert!(items2.iter().all(|it| it.id == 264), "luck 2 makes only diamond have positive weight");
    }
}
