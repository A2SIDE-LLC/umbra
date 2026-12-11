//! ---- sp1165b ---- Umbra 1.16.5 조합법 책 (서버 쪽). 1.16.5 서버 모드에서만 (`flat::on()`).
//!
//! 대조한 정품 1.16.5 클래스 (공식 이름 / 난독):
//!   ClientboundUpdateRecipesPacket rw (varint 개수 · [직렬기 이름 · 조합법 id · 직렬기 toNetwork]) ·
//!   ClientboundRecipePacket ql (상태 enum ql$a a INIT · b ADD · c REMOVE → adu 설정 8 bool → 목록 → INIT 만 강조 목록) ·
//!   RecipeBookSettings adu (bjk 4 종류: 작업대·화로·용광로·훈연기 × (열림, 거르기), NBT 이름 isGuiOpen·isFilteringCraftable·isFurnace…·isBlastingFurnace…·isSmoker…) ·
//!   ServerRecipeBook adv (a(Collection, aah) 더하기: 모르고 특수(af_) 아닌 것만 아는 것·강조에 넣고 recipe_unlocked(ac.f) — ADD 패킷은 비어도 보냄 ·
//!   b() NBT recipes·toBeDisplayed · a(md, bor) 읽기(모르는 id 버림) · a(aah) INIT 보내기) ·
//!   ServerboundRecipeBookChangeSettingsPacket tc (varint 종류, bool 열림, bool 거르기) · ServerboundRecipeBookSeenRecipePacket td (id → 강조 뺌) ·
//!   AdvancementRewards (recipes → aah.a(vk[]) awardRecipesByKey: bor.a(vk) 있는 것만).
//!   Ingredient bon.toNetwork (값마다 아이템 — 태그는 태그 차례로 펼침, 거르기 없음) · ShapedRecipe.Serializer (w, h, group, w×h 재료, 결과) ·
//!   ShapelessRecipe.Serializer (group, n, 재료, 결과) · SimpleCookingSerializer (group, 재료, 결과, float xp, varint 시간 — 기본 200/100/100/100) ·
//!   SingleItemRecipe.Serializer (group, 재료, 결과 count) · UpgradeRecipe.Serializer (base, addition, 결과) · SimpleRecipeSerializer (몸 없음).
//!
//! 순서: 정품 RecipeManager.getRecipes() 는 HashSet(Collectors.toSet, 조합법 객체 identity hash) 이라 실행마다 다르다 → 여기선 id 의
//! 자바 HashMap 차례(datapack::advance::java_hash_order)로 고정. 아는 것·강조 목록(adt 의 HashSet<ResourceLocation>)은 같은 HashMap 차례.
//!   (sp1165b 실측: 정품 서버를 두 번 띄우면 0x5A 바이트 차례가 다르고, 이름순 내용은 두 실행·isrv 셋이 같음 — 859 개)
//!
//! 빠진 것·미확인: ServerboundPlaceRecipePacket(sx, 0x19 — 책에서 눌러 재료 옮기기·유령 조합법 0x2F) 은 아직 버림 (다음).
//! /recipe give·take 명령은 iscmd 몫. 서버 속 1.8 조합(craft.rs)에 없는 1.16 조합법도 책에는 정품처럼 나온다 (그 아이템을 1.8 본문이 못 가지면 만들 수 없음).

use crate::nbt::{Compound, Tag};
use crate::proto::Out;
use serde_json::Value;

/// 1.16 조합법 하나의 와이어 꼴 (직렬기 이름, 몸)
#[derive(Clone, Debug)]
pub struct Row {
    pub id: String,
    pub ser: String,
    pub body: Vec<u8>,
}

impl Row {
    /// boq.af_ isSpecial: ComplexRecipe(crafting_special_*) 만 참
    pub fn special(&self) -> bool {
        self.ser.starts_with("minecraft:crafting_special_")
    }
}

fn item_id16(name: &str) -> Option<i32> {
    let full = crate::datapack::tags::res(name).ok()?;
    crate::datapack::tags::regs().item_ix.get(&full).map(|&i| i as i32)
}

/// FriendlyByteBuf.writeItem: 있음 bool · varint id · byte 개수 · NBT.
/// 정품 bmb(blx) 생성자는 내구 아이템(blx.k() > 0)이면 b(0) setDamageValue → 태그 {Damage:0} 이 붙는다 — 그 밖은 NBT 없음(0)
fn slot(o: &mut Out, id: i32, count: i8) {
    o.bool(true).varint(id).i8(count);
    if damageable16(id) {
        o.u8(10).u16(0).u8(3).u16(6).bytes(b"Damage").i32(0).u8(0);
    } else {
        o.u8(0);
    }
}

/// 1.16 아이템 번호 → 이름 → isrv 아이템 표(1.16 확장 · 없으면 1.8 이름)의 최대 내구 > 0
fn damageable16(id: i32) -> bool {
    let Some(name) = crate::v1165::tables::item_name16(id) else { return false };
    let row = crate::flat::item_named(name).map(|x| x.row).or_else(|| crate::block::item_by_name(name));
    row.is_some_and(|r| r.max_damage > 0)
}

/// bon 재료 JSON → 아이템 1.16 번호 목록 (값 차례, 태그는 태그 차례로 펼침)
fn ingredient(v: &Value, tags: &crate::datapack::tags::Tags) -> Option<Vec<i32>> {
    let one = |o: &Value| -> Option<Vec<i32>> {
        if let Some(n) = o.get("item").and_then(|x| x.as_str()) {
            return Some(vec![item_id16(n)?]);
        }
        let t = o.get("tag").and_then(|x| x.as_str())?;
        let full = crate::datapack::tags::res(t).ok()?;
        let vals = tags.get("items", &full)?;
        // bon.c TagValue.getItems: 빈 태그면 정품은 「Empty Tag」 이름 붙은 장벽 하나 — 그대로
        if vals.is_empty() {
            return Some(vec![item_id16("minecraft:barrier")?]);
        }
        vals.iter().map(|n| item_id16(n)).collect()
    };
    match v {
        Value::Array(a) => {
            let mut out = Vec::new();
            for x in a {
                out.extend(one(x)?);
            }
            Some(out)
        }
        Value::Object(_) => one(v),
        _ => None,
    }
}

fn put_ing(o: &mut Out, ids: &[i32]) {
    o.varint(ids.len() as i32);
    for &i in ids {
        slot(o, i, 1);
    }
}

/// ShapedRecipe.itemFromJson {"item", "count"}
fn result_obj(v: &Value) -> Option<(i32, i8)> {
    let id = item_id16(v.get("item")?.as_str()?)?;
    Some((id, v.get("count").and_then(|x| x.as_i64()).unwrap_or(1).clamp(1, 127) as i8))
}

fn group(j: &Value) -> &str {
    j.get("group").and_then(|x| x.as_str()).unwrap_or("")
}

/// bpj.a(String...) shrink 를 거친 줄 (datapack::recipe 와 같은 깎기)
fn shrink(rows: &[String]) -> Vec<String> {
    let mut first_col = usize::MAX;
    let mut last_col = 0;
    let mut first_row = None;
    let mut last_row = 0;
    for (y, r) in rows.iter().enumerate() {
        let cs: Vec<char> = r.chars().collect();
        if let Some(a) = cs.iter().position(|c| *c != ' ') {
            let b = cs.iter().rposition(|c| *c != ' ').unwrap_or(a);
            first_col = first_col.min(a);
            last_col = last_col.max(b);
            first_row.get_or_insert(y);
            last_row = y;
        }
    }
    let Some(fr) = first_row else { return vec![] };
    (fr..=last_row).map(|y| rows[y].chars().chain(std::iter::repeat(' ')).skip(first_col).take(last_col + 1 - first_col).collect()).collect()
}

/// 조합법 JSON 하나 → 와이어 꼴. 정품이 읽기에서 버릴 것(모르는 아이템 등)은 None
pub fn row(id: &str, j: &Value, tags: &crate::datapack::tags::Tags) -> Option<Row> {
    let ser = crate::datapack::tags::res(j.get("type")?.as_str()?).ok()?;
    let mut o = Out(Vec::new());
    match ser.as_str() {
        "minecraft:crafting_shaped" => {
            let pat: Vec<String> = j.get("pattern")?.as_array()?.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect();
            let key = j.get("key")?.as_object()?;
            let rows = shrink(&pat);
            let (h, w) = (rows.len(), rows.first().map(|r| r.chars().count()).unwrap_or(0));
            o.varint(w as i32).varint(h as i32).string(group(j));
            for r in &rows {
                for c in r.chars() {
                    if c == ' ' {
                        // bon.a EMPTY: 아이템 0 개
                        o.varint(0);
                    } else {
                        put_ing(&mut o, &ingredient(key.get(&c.to_string())?, tags)?);
                    }
                }
            }
            let (rid, n) = result_obj(j.get("result")?)?;
            slot(&mut o, rid, n);
        }
        "minecraft:crafting_shapeless" => {
            // bpk.a(JsonArray): 빈 재료(아이템 0) 는 뺌
            let mut ings = Vec::new();
            for v in j.get("ingredients")?.as_array()? {
                let x = ingredient(v, tags)?;
                if !x.is_empty() {
                    ings.push(x);
                }
            }
            o.string(group(j)).varint(ings.len() as i32);
            for x in &ings {
                put_ing(&mut o, x);
            }
            let (rid, n) = result_obj(j.get("result")?)?;
            slot(&mut o, rid, n);
        }
        "minecraft:smelting" | "minecraft:blasting" | "minecraft:smoking" | "minecraft:campfire_cooking" => {
            let def = if ser == "minecraft:smelting" { 200 } else { 100 };
            let ing = ingredient(j.get("ingredient")?, tags)?;
            let rid = item_id16(j.get("result")?.as_str()?)?;
            o.string(group(j));
            put_ing(&mut o, &ing);
            slot(&mut o, rid, 1);
            o.f32(j.get("experience").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32);
            o.varint(j.get("cookingtime").and_then(|x| x.as_i64()).unwrap_or(def) as i32);
        }
        "minecraft:stonecutting" => {
            let ing = ingredient(j.get("ingredient")?, tags)?;
            let rid = item_id16(j.get("result")?.as_str()?)?;
            let n = j.get("count").and_then(|x| x.as_i64()).unwrap_or(1).clamp(1, 127) as i8;
            o.string(group(j));
            put_ing(&mut o, &ing);
            slot(&mut o, rid, n);
        }
        "minecraft:smithing" => {
            let base = ingredient(j.get("base")?, tags)?;
            let add = ingredient(j.get("addition")?, tags)?;
            let (rid, n) = result_obj(j.get("result")?)?;
            put_ing(&mut o, &base);
            put_ing(&mut o, &add);
            slot(&mut o, rid, n);
        }
        s if s.starts_with("minecraft:crafting_special_") => {}
        _ => return None,
    }
    Some(Row { id: id.to_string(), ser, body: o.0 })
}

/// ---- sp1165b ---- 정품 jar `data/minecraft/recipes/*.json` 을 와이어 꼴로 (use_jar(id) 가 참인 id — 팩이 덮지 않은 것 — 는 jar 것으로 바꾸거나 더함)
pub fn add_jar(rows: &mut Vec<Row>, tags: &crate::datapack::tags::Tags, use_jar: impl Fn(&str) -> bool) {
    let Some(z) = crate::datapack::res::vanilla_jar() else { return };
    let pre = "data/minecraft/recipes/";
    let mut n = 0;
    for e in &z.entries {
        let Some(rest) = e.name.strip_prefix(pre).and_then(|r| r.strip_suffix(".json")) else { continue };
        let id = format!("minecraft:{rest}");
        if !use_jar(&id) {
            continue;
        }
        let Some(j) = z.read(&e.name).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
        let Some(r) = row(&id, &j, tags) else {
            eprintln!("[isrv] 조합법 책: jar 조합법 {id} 를 1.16 꼴로 못 바꿈");
            continue;
        };
        rows.retain(|x| x.id != id);
        rows.push(r);
        n += 1;
    }
    eprintln!("[isrv] 조합법 책: 정품 jar 조합법 {n} 개 (0x5A)");
}

fn with_rows<R>(f: impl FnOnce(&[Row]) -> R) -> R {
    match crate::datapack::active() {
        Some(a) => f(&a.recipes.net16),
        None => f(&[]),
    }
}

/// (있음, 특수)
fn lookup(id: &str) -> Option<bool> {
    with_rows(|all| all.iter().find(|r| r.id == id).map(|r| r.special()))
}

fn exists(id: &str) -> bool {
    lookup(id).is_some()
}

/// rw 본문 (1.16.5 0x5A) — 정품 차례는 실행마다 다르므로 고정 차례(HashMap 차례)
/// 석재 절단 조합법은 서버 절단기 창(container/flat.rs `cutter_list`)이 쓰는 목록(`recipes.stonecutting`, 이름순)과 **같은 것·같은 차례**여야
/// 클라가 보낸 고른 번호가 맞는다 → 절단 줄만 그 목록에 있는 것을 이름순으로, 절단 줄이 나올 자리에 차례로 끼움
pub fn declare_packet() -> Out {
    let act = crate::datapack::active();
    let cut: Vec<String> = act.as_ref().map(|a| a.recipes.stonecutting.iter().map(|r| r.0.clone()).collect()).unwrap_or_default();
    with_rows(|all| {
        let ids: Vec<String> = all.iter().map(|r| r.id.clone()).collect();
        let order = crate::datapack::advance::java_hash_order(&ids, ids.len());
        let mut cuts: Vec<&Row> = all.iter().filter(|r| r.ser == "minecraft:stonecutting" && cut.contains(&r.id)).collect();
        cuts.sort_by(|a, b| cut.iter().position(|x| *x == a.id).cmp(&cut.iter().position(|x| *x == b.id)));
        let mut cuts = cuts.into_iter();
        let mut o = Out::id(0x5A);
        let mut body = Out(Vec::new());
        let mut n = 0;
        for k in order {
            let r = if all[k].ser == "minecraft:stonecutting" {
                match cuts.next() {
                    Some(c) => c,
                    None => continue,
                }
            } else {
                &all[k]
            };
            body.string(&r.ser).string(&r.id).bytes(&r.body);
            n += 1;
        }
        o.varint(n).bytes(&body.0);
        o
    })
}

/// adv ServerRecipeBook + adu RecipeBookSettings (한 플레이어)
#[derive(Default, Clone, Debug)]
pub struct Book16 {
    pub on: bool,
    /// adt.a 아는 것 · adt.b 강조(toBeDisplayed) — 넣은 차례 (내보낼 때 HashMap 차례로)
    pub known: Vec<String>,
    pub highlight: Vec<String>,
    /// bjk 작업대·화로·용광로·훈연기 (열림, 거르기)
    pub settings: [(bool, bool); 4],
}

const NBT_NAMES: [(&str, &str); 4] = [
    ("isGuiOpen", "isFilteringCraftable"),
    ("isFurnaceGuiOpen", "isFurnaceFilteringCraftable"),
    ("isBlastingFurnaceGuiOpen", "isBlastingFurnaceFilteringCraftable"),
    ("isSmokerGuiOpen", "isSmokerFilteringCraftable"),
];

fn hash_sorted(v: &[String]) -> Vec<String> {
    crate::datapack::advance::java_hash_order(v, v.len()).into_iter().map(|k| v[k].clone()).collect()
}

impl Book16 {
    /// adv.a(md, bor): 설정 · recipes · toBeDisplayed (모르는 id 는 "Tried to load unrecognized recipe" 로 버림)
    pub fn from_nbt(c: Option<&Compound>) -> Book16 {
        let mut b = Book16 { on: true, ..Default::default() };
        let Some(c) = c else { return b };
        for (k, (o, f)) in NBT_NAMES.iter().enumerate() {
            b.settings[k] = (c.boolean(o), c.boolean(f));
        }
        let mut load = |key: &str, out: &mut Vec<String>| {
            for t in c.list(key) {
                let Some(s) = t.str() else { continue };
                let Ok(id) = crate::datapack::tags::res(s) else {
                    eprintln!("[isrv] Tried to load improperly formatted recipe: {s} removed now.");
                    continue;
                };
                if exists(&id) {
                    if !out.contains(&id) {
                        out.push(id);
                    }
                } else {
                    eprintln!("[isrv] Tried to load unrecognized recipe: {id} removed now.");
                }
            }
        };
        let (mut k, mut h) = (Vec::new(), Vec::new());
        load("recipes", &mut k);
        load("toBeDisplayed", &mut h);
        b.known = k;
        b.highlight = h;
        b
    }

    /// adv.b(): 설정 NBT 이름 · recipes · toBeDisplayed
    pub fn to_nbt(&self) -> Compound {
        let mut c = Compound::new();
        for (k, (o, f)) in NBT_NAMES.iter().enumerate() {
            c.set(o, Tag::Byte(self.settings[k].0 as i8));
            c.set(f, Tag::Byte(self.settings[k].1 as i8));
        }
        let list = |v: &[String]| Tag::List(8, hash_sorted(v).into_iter().map(Tag::Str).collect());
        c.set("recipes", list(&self.known));
        c.set("toBeDisplayed", list(&self.highlight));
        c
    }

    /// ql 본문: 상태 · 설정 8 · 목록 (INIT 이면 강조 목록도)
    pub fn packet(&self, state: i32, list: &[String]) -> Out {
        let mut o = Out::id(0x35);
        o.varint(state);
        for (open, filt) in self.settings {
            o.bool(open).bool(filt);
        }
        o.varint(list.len() as i32);
        for id in list {
            o.string(id);
        }
        if state == 0 {
            let h = hash_sorted(&self.highlight);
            o.varint(h.len() as i32);
            for id in &h {
                o.string(id);
            }
        }
        o
    }

    /// adv.a(aah) 접속 때 INIT
    pub fn init_packet(&self) -> Out {
        self.packet(0, &hash_sorted(&self.known))
    }
}

fn send(srv: &crate::server::Server, i: usize, o: Out) {
    srv.players[i].conn.send(super::wire::raw16(o));
}

/// aah.a(vk[]) awardRecipesByKey → adv.a(Collection, aah): 있는 조합법만 · 모르고 특수 아닌 것만 더함 · recipe_unlocked · ADD (비어도)
pub fn award(srv: &mut crate::server::Server, i: usize, keys: &[String]) -> usize {
    if !crate::flat::on() || i >= srv.players.len() || !srv.players[i].rbook16.on {
        return 0;
    }
    let mut added = Vec::new();
    for k in keys {
        let Some(special) = lookup(k) else { continue };
        if special || srv.players[i].rbook16.known.contains(k) {
            continue;
        }
        let b = &mut srv.players[i].rbook16;
        b.known.push(k.clone());
        if !b.highlight.contains(k) {
            b.highlight.push(k.clone());
        }
        added.push(k.clone());
        let key = k.clone();
        crate::datapack::advance::trigger(srv, i, "recipe_unlocked", &move |_, c: &Value| {
            c.get("recipe").and_then(|r| r.as_str()).and_then(|r| crate::datapack::tags::res(r).ok()).is_some_and(|r| r == key)
        });
    }
    let o = srv.players[i].rbook16.packet(1, &added);
    send(srv, i, o);
    added.len()
}

/// 1.16 C2S 를 서버 속 1.8 C17 로 넘길 때 쓰는 채널 (v1165 wire C2s 가 0x1E·0x1F 를 이 채널로 감쌈)
pub const CHANNEL: &str = "isrv:rbook16";

/// tc(0x1E)·td(0x1F) — 본문 첫 바이트가 1.16 번호
pub fn on_plugin(srv: &mut crate::server::Server, i: usize, data: &[u8]) {
    if !crate::flat::on() || data.is_empty() {
        return;
    }
    let mut b = crate::proto::Buf::new(&data[1..]);
    match data[0] {
        // aah.a(tc) → adt.a(bjk, 열림, 거르기)
        0x1E => {
            let (Ok(k), Ok(open), Ok(filt)) = (b.varint(), b.bool(), b.bool()) else { return };
            if (0..4).contains(&k) {
                srv.players[i].rbook16.settings[k as usize] = (open, filt);
            }
        }
        // pa.a(td): bor.a(id) 가 있으면 adt.f(조합법) 강조 뺌
        0x1F => {
            let Ok(s) = b.string(32767) else { return };
            let Ok(id) = crate::datapack::tags::res(&s) else { return };
            if exists(&id) {
                srv.players[i].rbook16.highlight.retain(|x| *x != id);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_shapes() {
        let mut b = Book16 { on: true, ..Default::default() };
        b.settings[1] = (true, false);
        b.known = vec!["minecraft:stick".into(), "minecraft:crafting_table".into()];
        b.highlight = vec!["minecraft:stick".into()];
        let o = b.init_packet();
        let mut r = crate::proto::Buf::new(&o.0);
        assert_eq!(r.varint().unwrap(), 0x35);
        assert_eq!(r.varint().unwrap(), 0, "INIT");
        let s: Vec<bool> = (0..8).map(|_| r.bool().unwrap()).collect();
        assert_eq!(s, vec![false, false, true, false, false, false, false, false]);
        assert_eq!(r.varint().unwrap(), 2);
        let mut ids = vec![r.string(64).unwrap(), r.string(64).unwrap()];
        ids.sort();
        assert_eq!(ids, vec!["minecraft:crafting_table", "minecraft:stick"]);
        assert_eq!(r.varint().unwrap(), 1, "강조 목록은 INIT 에만");
        assert_eq!(r.string(64).unwrap(), "minecraft:stick");
        // ADD 는 강조 목록이 없음
        let o = b.packet(1, &[]);
        assert_eq!(o.0.len(), 1 + 1 + 8 + 1);
        // NBT 왕복 이름
        let c = b.to_nbt();
        assert!(c.boolean("isFurnaceGuiOpen") && !c.boolean("isGuiOpen"));
    }

    #[test]
    fn shrink_pattern() {
        let r = shrink(&[" # ".into(), " # ".into(), "   ".into()]);
        assert_eq!(r, vec!["#".to_string(), "#".to_string()]);
    }
}
