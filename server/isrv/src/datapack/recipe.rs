//! ---- isdpack ---- 조합법 — 정품 1.16.5 bor RecipeManager (`recipes/**.json`, 위 팩 것 하나 · "Parsing error loading recipe" · 종류별 표) ·
//! bpj ShapedRecipe (pattern·key, 빈 줄/칸 깎기 shrink, 거울) · bpl? ShapelessRecipe · bok Ingredient (item · tag · 배열) ·
//! bon? AbstractCookingRecipe (smelting·blasting·smoking·campfire_cooking: ingredient · result(이름) · experience · cookingtime) ·
//! bpo StonecutterRecipe · bpq UpgradeRecipe(smithing).
//!
//! 서버 속(1.8 본문)에 작업대·화로만 있으니 crafting_shaped·crafting_shapeless·smelting 만 실제로 돈다 (craft.rs `find`·`smelt` 첫머리).
//! 용광로·훈연기·모닥불·석재 절단기·대장장이 작업대는 1.8 본문에 없는 블록이라 읽고 세기만 하고 「건너뜀」 목록에 (이유와 함께).
//! 재료·결과 아이템이 1.8 본문에 없으면 그 조합법을 건너뛰고 기록한다 (재료 후보가 여럿이면 없는 후보만 뺀다).
//! 같은 이름의 내장 조합법(1.12.2 표의 이름 — 1.13 에 바뀐 이름은 못 맞춤, 미확인)은 끈다. vanilla 팩을 끄면 내장 조합법 모두 꺼짐.
//! 근사: 정품 getRecipeFor 는 HashMap 순서의 첫 것 — 여기선 팩 조합법(이름순)이 내장보다 먼저.

use super::res::Manager;
use super::tags::Tags;
use crate::craft::{Recipe, Smelt};
use crate::proto::Item;
use serde_json::Value;

const ANY: i16 = 32767;

#[derive(Default)]
pub struct Book {
    /// (이름, 조합법) — 이름순
    pub crafting: Vec<(String, Recipe)>,
    /// 화로 (Box::leak — 다시 읽을 때마다 조금 샌다, craft::smelt 가 &'static 을 돌려주므로)
    pub smelting: &'static [Smelt],
    /// ---- isflat ---- 용광로·훈연기 (1.16.5 모드 확장 블록 — furnace.rs 가 종류로 고름)
    pub blasting: &'static [Smelt],
    pub smoking: &'static [Smelt],
    /// ---- isflat ---- 석재 절단기 bpo StonecutterRecipe (재료 후보, 결과) — 이름순
    pub stonecutting: Vec<(String, Vec<(i16, i16)>, Item)>,
    /// ---- isflat ---- 대장장이 작업대 bpq UpgradeRecipe (base, addition, 결과 — NBT 는 base 것을 옮김)
    pub smithing: Vec<(String, Vec<(i16, i16)>, Vec<(i16, i16)>, Item)>,
    cook_b: Vec<Smelt>,
    cook_s: Vec<Smelt>,
    /// ---- blk1165 ---- 모닥불 boj CampfireCookingRecipe (재료 하나씩, cookingtime) — 1.16.5 모드
    pub campfire: Vec<(Smelt, i32)>,
    /// 읽었지만 동작 안 하는 것 (이름, 이유)
    pub skipped: Vec<(String, String)>,
    /// 팩이 덮은 내장 조합법 이름 (minecraft:…)
    pub overridden: Vec<String>,
    pub total: usize,
    /// ---- sp1165b ---- 1.16.5 와이어 꼴 (0x5A DeclareRecipes · 조합법 책) — 읽기에 성공한 것 모두 (1.8 본문에 없는 것도 정품처럼)
    pub net16: Vec<crate::v1165::rbook::Row>,
}

impl Book {
    pub fn count(&self) -> usize {
        self.total
    }
}

/// 1.16 이름 하나 → (번호, 메타 — 하위 종류가 없는 것은 아무거나)
fn ing_item(name: &str) -> Option<(i16, i16)> {
    let full = super::tags::res(name).ok()?;
    let (id, d) = super::tags::item_from16(&full)?;
    crate::block::item(id as i32)?;
    // bok Ingredient.test: 아이템만 본다 (1.13+ 는 손상값이 따로) — 1.8 본문에서 손상값이 종류인 것(양털 색 등)만 메타를 맞춘다
    let sub = crate::craft::info(id).sub;
    Some((id, if sub { d } else { ANY }))
}

/// bok.a(JsonElement): {"item"} · {"tag"} · 그 배열. 빈 재료면 Err
fn ingredient(v: &Value, tags: &Tags, miss: &mut Vec<String>) -> Result<Vec<(i16, i16)>, String> {
    let one = |o: &Value, miss: &mut Vec<String>| -> Result<Vec<(i16, i16)>, String> {
        if let Some(n) = o.get("item").and_then(|x| x.as_str()) {
            if o.get("tag").is_some() {
                return Err("An ingredient entry is either a tag or an item, not both".into());
            }
            let full = super::tags::res(n)?;
            if !super::tags::regs().item_ix.contains_key(&full) {
                return Err(format!("Unknown item '{full}'"));
            }
            return Ok(match ing_item(&full) {
                Some(x) => vec![x],
                None => {
                    miss.push(full);
                    vec![]
                }
            });
        }
        if let Some(t) = o.get("tag").and_then(|x| x.as_str()) {
            let full = super::tags::res(t)?;
            let Some(vals) = tags.get("items", &full) else { return Err(format!("Unknown item tag '{full}'")) };
            let mut out = Vec::new();
            for n in vals {
                match ing_item(n) {
                    Some(x) if !out.contains(&x) => out.push(x),
                    Some(_) => {}
                    None => miss.push(n.clone()),
                }
            }
            return Ok(out);
        }
        Err("An ingredient entry needs either a tag or an item".into())
    };
    match v {
        Value::Array(a) => {
            if a.is_empty() {
                return Err("Item array cannot be empty, at least one item must be defined".into());
            }
            let mut out = Vec::new();
            for x in a {
                for c in one(x, miss)? {
                    if !out.contains(&c) {
                        out.push(c);
                    }
                }
            }
            Ok(out)
        }
        Value::Object(_) => one(v, miss),
        _ => Err("Expected item to be object or array of objects".into()),
    }
}

/// bpj.a(JsonObject) 결과: {"item", "count"} (조합) — 1.8 본문에 없으면 None
fn result(v: &Value, miss: &mut Vec<String>) -> Result<Option<Item>, String> {
    let n = v.get("item").and_then(|x| x.as_str()).ok_or("Missing item, expected to find a string")?;
    let full = super::tags::res(n)?;
    if !super::tags::regs().item_ix.contains_key(&full) {
        return Err(format!("Unknown item '{full}'"));
    }
    let c = v.get("count").and_then(|x| x.as_i64()).unwrap_or(1);
    Ok(match super::tags::item_from16(&full).filter(|(id, _)| crate::block::item(*id as i32).is_some()) {
        Some((id, d)) => Some(Item::new(id, c.clamp(1, 127) as i8, d)),
        None => {
            miss.push(full);
            None
        }
    })
}

/// bpj.a(String...) shrink: 앞뒤 빈 칸(공백) 열·줄 깎기
fn shrink(rows: &[String]) -> Vec<String> {
    let w = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
    let mut first_col = w;
    let mut last_col = 0;
    let mut first_row = None;
    let mut last_row = 0;
    for (y, r) in rows.iter().enumerate() {
        let cs: Vec<char> = r.chars().collect();
        let a = cs.iter().position(|c| *c != ' ');
        if let Some(a) = a {
            let b = cs.iter().rposition(|c| *c != ' ').unwrap_or(a);
            first_col = first_col.min(a);
            last_col = last_col.max(b);
            if first_row.is_none() {
                first_row = Some(y);
            }
            last_row = y;
        }
    }
    let Some(fr) = first_row else { return vec![] };
    (fr..=last_row).map(|y| rows[y].chars().chain(std::iter::repeat(' ')).skip(first_col).take(last_col + 1 - first_col).collect()).collect()
}

fn parse(id: &str, j: &Value, tags: &Tags, book: &mut Book, smelt: &mut Vec<Smelt>) -> Result<(), String> {
    let ty = j.get("type").and_then(|x| x.as_str()).ok_or("Missing type, expected to find a string")?;
    let ty = super::tags::res(ty)?;
    let mut miss = Vec::new();
    match ty.as_str() {
        "minecraft:crafting_shaped" => {
            let pat: Vec<String> = j.get("pattern").and_then(|x| x.as_array()).ok_or("Missing pattern, expected to find a JsonArray")?.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect();
            if pat.is_empty() {
                return Err("Invalid pattern: empty pattern not allowed".into());
            }
            if pat.len() > 3 {
                return Err("Invalid pattern: too many rows, 3 is maximum".into());
            }
            let w0 = pat[0].chars().count();
            if w0 > 3 {
                return Err("Invalid pattern: too many columns, 3 is maximum".into());
            }
            if pat.iter().any(|r| r.chars().count() != w0) {
                return Err("Invalid pattern: each row must be the same width".into());
            }
            let key = j.get("key").and_then(|x| x.as_object()).ok_or("Missing key, expected to find a JsonObject")?;
            let mut map = std::collections::HashMap::new();
            for (k, v) in key {
                if k.chars().count() != 1 {
                    return Err(format!("Invalid key entry: '{k}' is an invalid symbol (must be 1 character only)."));
                }
                if k == " " {
                    return Err("Invalid key entry: ' ' is a reserved symbol.".into());
                }
                map.insert(k.chars().next().unwrap_or(' '), ingredient(v, tags, &mut miss)?);
            }
            let rows = shrink(&pat);
            let h = rows.len();
            let w = rows.first().map(|r| r.chars().count()).unwrap_or(0);
            let mut input = Vec::new();
            let mut used = std::collections::HashSet::new();
            for r in &rows {
                for c in r.chars() {
                    if c == ' ' {
                        input.push(None);
                        continue;
                    }
                    let Some(v) = map.get(&c) else { return Err(format!("Pattern references symbol '{c}' but it's not defined in the key")) };
                    used.insert(c);
                    if v.is_empty() {
                        book.skipped.push((id.into(), format!("재료가 1.8 본문에 없음: {}", miss.join(", "))));
                        return Ok(());
                    }
                    input.push(Some(v.clone()));
                }
            }
            if let Some(c) = map.keys().find(|c| !used.contains(c)) {
                return Err(format!("Key defines symbols that aren't used in pattern: [{c}]"));
            }
            let Some(out) = result(j.get("result").ok_or("Missing result, expected to find a JsonObject")?, &mut miss)? else {
                book.skipped.push((id.into(), format!("결과가 1.8 본문에 없음: {}", miss.join(", "))));
                return Ok(());
            };
            book.crafting.push((id.into(), Recipe::Shaped12 { w, h, input, out }));
        }
        "minecraft:crafting_shapeless" => {
            let ings = j.get("ingredients").and_then(|x| x.as_array()).ok_or("Missing ingredients, expected to find a JsonArray")?;
            let mut input = Vec::new();
            for v in ings {
                let c = ingredient(v, tags, &mut miss)?;
                // bpk.a(JsonArray): 빈 재료(bok.d)는 빼고 셈
                if c.is_empty() {
                    if miss.is_empty() {
                        continue;
                    }
                    book.skipped.push((id.into(), format!("재료가 1.8 본문에 없음: {}", miss.join(", "))));
                    return Ok(());
                }
                input.push(c);
            }
            if input.is_empty() {
                return Err("No ingredients for shapeless recipe".into());
            }
            if input.len() > 9 {
                return Err("Too many ingredients for shapeless recipe".into());
            }
            let Some(out) = result(j.get("result").ok_or("Missing result, expected to find a JsonObject")?, &mut miss)? else {
                book.skipped.push((id.into(), format!("결과가 1.8 본문에 없음: {}", miss.join(", "))));
                return Ok(());
            };
            book.crafting.push((id.into(), Recipe::Shapeless12 { input, out }));
        }
        "minecraft:smelting" | "minecraft:blasting" | "minecraft:smoking" | "minecraft:campfire_cooking" => {
            let ing = ingredient(j.get("ingredient").ok_or("Missing ingredient, expected to find a JsonObject or JsonArray")?, tags, &mut miss)?;
            let rname = j.get("result").and_then(|x| x.as_str()).ok_or("Missing result, expected to find a string")?;
            let full = super::tags::res(rname)?;
            if !super::tags::regs().item_ix.contains_key(&full) {
                return Err(format!("Item: {full} does not exist"));
            }
            let xp = j.get("experience").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
            // ---- isflat ---- 용광로·훈연기는 1.16.5 모드 확장 블록에 있다 (모닥불은 아직 — docs/lanes/isflat.md 다음)
            if ty != "minecraft:smelting" && !crate::flat::on() {
                book.skipped.push((id.into(), format!("{ty}: 1.8 본문에 그 작업 블록이 없음")));
                return Ok(());
            }
            let Some((oid, od)) = super::tags::item_from16(&full).filter(|(i, _)| crate::block::item(*i as i32).is_some()) else {
                book.skipped.push((id.into(), format!("결과가 1.8 본문에 없음: {full}")));
                return Ok(());
            };
            if ing.is_empty() {
                book.skipped.push((id.into(), format!("재료가 1.8 본문에 없음: {}", miss.join(", "))));
                return Ok(());
            }
            // 미확인: cookingtime — isrv 화로는 1.8 처럼 늘 200 틱 (용광로·훈연기 100)
            if ty == "minecraft:campfire_cooking" {
                // bou.a(SimpleCookingSerializer): cookingtime 없으면 기본값 (모닥불 bot.e → 100)
                let t = j.get("cookingtime").and_then(|x| x.as_i64()).unwrap_or(100) as i32;
                for c in ing {
                    book.campfire.push((Smelt { input: c, out: Item::new(oid, 1, od), xp }, t));
                }
                return Ok(());
            }
            let dst: &mut Vec<Smelt> = match ty.as_str() {
                "minecraft:blasting" => &mut book.cook_b,
                "minecraft:smoking" => &mut book.cook_s,
                _ => &mut *smelt,
            };
            for c in ing {
                dst.push(Smelt { input: c, out: Item::new(oid, 1, od), xp });
            }
        }
        // ---- isflat ---- 석재 절단기 bpo (ingredient·result·count) · 대장장이 bpq (base·addition·result)
        "minecraft:stonecutting" if crate::flat::on() => {
            let ing = ingredient(j.get("ingredient").ok_or("Missing ingredient")?, tags, &mut miss)?;
            let rname = j.get("result").and_then(|x| x.as_str()).ok_or("Missing result")?;
            let full = super::tags::res(rname)?;
            let n = j.get("count").and_then(|x| x.as_i64()).unwrap_or(1).clamp(1, 64) as i8;
            match super::tags::item_from16(&full).filter(|(i, _)| crate::block::item(*i as i32).is_some()) {
                Some((oid, od)) if !ing.is_empty() => book.stonecutting.push((id.into(), ing, Item::new(oid, n, od))),
                _ => book.skipped.push((id.into(), format!("재료·결과가 본문에 없음: {full} {}", miss.join(", ")))),
            }
        }
        "minecraft:smithing" if crate::flat::on() => {
            let base = ingredient(j.get("base").ok_or("Missing base")?, tags, &mut miss)?;
            let add = ingredient(j.get("addition").ok_or("Missing addition")?, tags, &mut miss)?;
            match result(j.get("result").ok_or("Missing result")?, &mut miss)? {
                Some(out) if !base.is_empty() && !add.is_empty() => book.smithing.push((id.into(), base, add, out)),
                _ => book.skipped.push((id.into(), format!("재료·결과가 본문에 없음: {}", miss.join(", ")))),
            }
        }
        "minecraft:stonecutting" | "minecraft:smithing" => {
            book.skipped.push((id.into(), format!("{ty}: 1.8 본문에 그 작업 블록이 없음")));
        }
        t if t.starts_with("minecraft:crafting_special_") => {
            // 내장 특수 조합(가죽 염색·폭죽 …)은 isrv 코드가 늘 맡는다
            book.skipped.push((id.into(), format!("{t}: 특수 조합은 내장 코드 그대로")));
        }
        t => return Err(format!("Invalid or unsupported recipe type '{t}'")),
    }
    Ok(())
}

/// bor.a(Map): 조합법 모두 읽기
pub fn load(mgr: &Manager, tags: &Tags) -> Book {
    let mut book = Book::default();
    let mut smelt = Vec::new();
    for (ns, path) in mgr.list("recipes", ".json") {
        let id = format!("{ns}:{}", &path["recipes/".len()..path.len() - 5]);
        let Some((_, raw)) = mgr.top(&ns, &path) else { continue };
        let j: Value = match serde_json::from_slice(&raw) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("[isrv] Couldn't parse data file {id} from {ns}:{path}: {e}");
                continue;
            }
        };
        if !j.is_object() {
            eprintln!("[isrv] Parsing error loading recipe {id}: Expected top element to be a JsonObject");
            continue;
        }
        match parse(&id, &j, tags, &mut book, &mut smelt) {
            Ok(()) => {
                book.total += 1;
                if let Some(r) = crate::v1165::rbook::row(&id, &j, tags) {
                    book.net16.push(r);
                }
                if ns == "minecraft" {
                    book.overridden.push(id.clone());
                }
            }
            Err(e) => eprintln!("[isrv] Parsing error loading recipe {id}: {e}"),
        }
    }
    // ---- sp1165b ---- 0x5A·조합법 책은 정품 jar 의 조합법 전부 (내장 vanilla 팩은 1.8 본문이 돌릴 수 있는 것만 들고 있다).
    // 내장 vanilla 팩이 낸 것과 jar 에만 있는 것은 jar JSON 으로 바꿔/더해 넣는다 (서버 조합 자체는 위 book.crafting 그대로)
    if mgr.packs.iter().any(|(id, _)| *id == "vanilla") {
        crate::v1165::rbook::add_jar(&mut book.net16, tags, |id| {
            let path = format!("recipes/{}.json", id.strip_prefix("minecraft:").unwrap_or(id));
            mgr.top("minecraft", &path).is_none_or(|(p, _)| p == "vanilla")
        });
    }
    for (n, why) in &book.skipped {
        eprintln!("[isrv] 조합법 {n} 건너뜀 — {why}");
    }
    book.smelting = Box::leak(smelt.into_boxed_slice());
    book.blasting = Box::leak(std::mem::take(&mut book.cook_b).into_boxed_slice());
    book.smoking = Box::leak(std::mem::take(&mut book.cook_s).into_boxed_slice());
    book
}

/// craft::find 가 묻는 것: 내장 조합법 k 번(이름)을 쓸 수 있나
pub fn builtin_on(k: usize) -> bool {
    let Some(a) = super::active() else { return true };
    if !a.vanilla {
        return false;
    }
    if a.recipes.overridden.is_empty() {
        return true;
    }
    match crate::craft::tables().book.get(k) {
        Some(b) => !a.recipes.overridden.iter().any(|n| *n == b.name),
        None => true,
    }
}

/// 팩 조합법 번호 시작 (craft::find 가 돌려주는 번호 — 내장 표·모드 표와 겹치지 않게)
pub const PACK_BASE: usize = 1 << 20;
