//! 조합 (정품 abt CraftingManager, abv ShapedRecipes, abw ShapelessRecipes) 과 특수 조합법
//! (abh 가죽 염색, abm 폭죽, abj 깃발 무늬/복사, abk 책 복사, abp 지도 복사, abq 지도 늘리기, abu 수리).
//! 표는 정품 jar 에서 뽑은 data/recipes189.json (tools/dump/RecipeDump.java) — 순서도 정품 정렬 그대로, 첫 번째로 맞는 것이 이긴다.
//! 화로 조합법(abo FurnaceRecipes)·연료 시간(alh.b)·용기 아이템(zw.q)도 같은 표에서.

use crate::nbt::{Compound, Tag};
use crate::proto::Item;
use std::sync::OnceLock;

const ANY: i16 = 32767;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Special {
    ArmorDye,
    Fireworks,
    BannerPattern,
    BannerDuplicate,
    BookClone,
    MapClone,
    MapExtend,
    Repair,
    // ---- isrv12c ---- 1.12.2 에만 있는 특수 조합 (ala·aky.a·akz.a)
    TippedArrow,
    ShieldDecoration,
    ShulkerColoring,
}

pub enum Recipe {
    /// copy_nbt: 1.7.10 afh.c() — 결과에 재료의 NBT 를 복사 (당근 낚싯대가 낚싯대 마법부여·이름을 이어받음). 1.8.9 abv 표에는 켜진 것이 없다
    Shaped { w: usize, h: usize, input: Vec<Option<(i16, i16)>>, out: Item, copy_nbt: bool },
    Shapeless { input: Vec<(i16, i16)>, out: Item },
    Special(Special),
    /// ---- isrv12c ---- 1.12.2 akw ShapedRecipes: 칸마다 akq Ingredient (후보 (id, 메타) 목록, 메타 32767 = 아무거나 · None = 빈 칸 akq.a)
    Shaped12 { w: usize, h: usize, input: Vec<Option<Vec<(i16, i16)>>>, out: Item },
    /// ---- isrv12c ---- 1.12.2 akx ShapelessRecipes
    Shapeless12 { input: Vec<Vec<(i16, i16)>>, out: Item },
    /// ---- RTM-B ---- 모드 repair 조합 (RTM RepairRecipe.getCraftingResult): 첫 tool(손상 > 0) 복사본의 손상 −1
    ModRepair { tool: i16, mat: (i16, i16) },
}

pub struct Smelt {
    pub input: (i16, i16),
    pub out: Item,
    pub xp: f32,
}

#[derive(Clone, Copy, Default)]
pub struct ItemInfo {
    pub burn: i32,
    pub container: i16,
    pub repairable: bool,
    pub damageable: bool,
    /// zw.k() getHasSubtypes
    pub sub: bool,
    pub ench: i32,
}

pub struct Tables {
    pub crafting: Vec<Recipe>,
    pub smelting: Vec<Smelt>,
    pub items: std::collections::HashMap<i16, ItemInfo>,
    pub fleece_rgb: [[f32; 3]; 16],
    pub firework_rgb: [i32; 16],
    /// ---- isrv12c ---- 1.12.2 조합법 등록 이름·숨김(akt.c) — 번호 = crafting 칸 번호 = aku.a 레지스트리 번호 (1.8.9·1.7.10 표는 비어 있음)
    pub book: Vec<BookEntry>,
}

/// ---- isrv12c ---- 조합법 책에 쓰는 것 (aku.a 의 nf 이름 · akt.c() 숨김 · 무리)
pub struct BookEntry {
    pub name: String,
    pub hidden: bool,
    pub group: String,
}

fn hex_nbt(s: &str) -> Option<Compound> {
    let b: Vec<u8> = (0..s.len() / 2).filter_map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()).collect();
    crate::nbt::read(&b).ok()
}

fn parse_out(v: &serde_json::Value) -> Item {
    let a = v.as_array().unwrap();
    let mut it = Item::new(a[0].as_i64().unwrap() as i16, a[1].as_i64().unwrap() as i8, a[2].as_i64().unwrap() as i16);
    if let Some(h) = a.get(3).and_then(|x| x.as_str()) {
        it.tag = hex_nbt(h);
    }
    it
}

fn parse_ing(v: &serde_json::Value) -> Option<(i16, i16)> {
    let a = v.as_array()?;
    Some((a[0].as_i64()? as i16, a[1].as_i64()? as i16))
}

pub fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    // ---- 버전 사슬 ---- 1.7.10: 정품 1.7.10 server.jar 에서 뽑은 표 (tools/dump/RecipeDump1710.java — afe CraftingManager·afa FurnaceRecipes·adb Item)
    static T1710: OnceLock<Tables> = OnceLock::new();
    // ---- isrv12c ---- 1.12.2: 정품 1.12.2 server.jar 를 돌려 뽑은 표 (tools/dump/RecipeDump1122.java — aku 등록 순서 = 조합법 번호)
    static T1122: OnceLock<Tables> = OnceLock::new();
    if crate::ver::current() == crate::ver::SrvVer::V1_7_10 {
        return T1710.get_or_init(|| parse(include_str!("../../../data/recipes1710.json")));
    }
    if crate::ver::current().v19() {
        return T1122.get_or_init(|| parse(include_str!("../../../data/recipes1122.json")));
    }
    T.get_or_init(|| parse(include_str!("../../../data/recipes189.json")))
}

fn parse(src: &str) -> Tables {
    {
        let j: serde_json::Value = serde_json::from_str(src).expect("recipes json");
        let mut crafting = Vec::new();
        let mut book = Vec::new();
        // ---- isrv12c ---- 1.12.2 표: 줄마다 id·name, 재료 칸은 후보 목록
        let alts = |v: &serde_json::Value| -> Option<Vec<(i16, i16)>> { v.as_array().map(|a| a.iter().filter_map(parse_ing).collect()) };
        for r in j["crafting"].as_array().unwrap() {
            if let Some(name) = r.get("name").and_then(|n| n.as_str()) {
                book.push(BookEntry {
                    name: name.to_string(),
                    hidden: r.get("hidden").and_then(|h| h.as_bool()).unwrap_or(false),
                    group: r.get("group").and_then(|g| g.as_str()).unwrap_or("").to_string(),
                });
                if r.get("special").is_none() {
                    if let Some(sl) = r.get("shapeless") {
                        crafting.push(Recipe::Shapeless12 { input: sl.as_array().unwrap().iter().filter_map(alts).collect(), out: parse_out(&r["out"]) });
                    } else {
                        crafting.push(Recipe::Shaped12 {
                            w: r["w"].as_u64().unwrap() as usize,
                            h: r["h"].as_u64().unwrap() as usize,
                            input: r["in"].as_array().unwrap().iter().map(alts).collect(),
                            out: parse_out(&r["out"]),
                        });
                    }
                    continue;
                }
            }
            if let Some(s) = r.get("special").and_then(|s| s.as_str()) {
                crafting.push(Recipe::Special(match s {
                    "armor_dye" => Special::ArmorDye,
                    "fireworks" => Special::Fireworks,
                    "banner_pattern" => Special::BannerPattern,
                    "banner_duplicate" => Special::BannerDuplicate,
                    "book_clone" => Special::BookClone,
                    "map_clone" => Special::MapClone,
                    "map_extend" => Special::MapExtend,
                    "repair" => Special::Repair,
                    "tipped_arrow" => Special::TippedArrow,
                    "shield_decoration" => Special::ShieldDecoration,
                    "shulker_coloring" => Special::ShulkerColoring,
                    o => panic!("모르는 특수 조합법 {o}"),
                }));
            } else if let Some(sl) = r.get("shapeless") {
                crafting.push(Recipe::Shapeless { input: sl.as_array().unwrap().iter().filter_map(parse_ing).collect(), out: parse_out(&r["out"]) });
            } else {
                crafting.push(Recipe::Shaped {
                    w: r["w"].as_u64().unwrap() as usize,
                    h: r["h"].as_u64().unwrap() as usize,
                    input: r["in"].as_array().unwrap().iter().map(parse_ing).collect(),
                    out: parse_out(&r["out"]),
                    copy_nbt: r.get("copy_nbt").and_then(|b| b.as_bool()).unwrap_or(false),
                });
            }
        }
        let smelting = j["smelting"].as_array().unwrap().iter().map(|s| Smelt { input: parse_ing(&s["in"]).unwrap(), out: parse_out(&s["out"]), xp: s["xp"].as_f64().unwrap() as f32 }).collect();
        let mut items = std::collections::HashMap::new();
        for i in j["items"].as_array().unwrap() {
            items.insert(
                i["id"].as_i64().unwrap() as i16,
                ItemInfo {
                    burn: i["burn"].as_i64().unwrap() as i32,
                    container: i["container"].as_i64().unwrap() as i16,
                    repairable: i["repairable"].as_bool().unwrap(),
                    damageable: i["damageable"].as_bool().unwrap(),
                    sub: i["sub"].as_bool().unwrap(),
                    ench: i["ench"].as_i64().unwrap() as i32,
                },
            );
        }
        let mut fleece_rgb = [[0f32; 3]; 16];
        for (k, c) in j["fleece_rgb"].as_array().unwrap().iter().enumerate() {
            for m in 0..3 {
                fleece_rgb[k][m] = c[m].as_f64().unwrap() as f32;
            }
        }
        let mut firework_rgb = [0i32; 16];
        for (k, c) in j["firework_rgb"].as_array().unwrap().iter().enumerate() {
            firework_rgb[k] = c.as_i64().unwrap() as i32;
        }
        Tables { crafting, smelting, items, fleece_rgb, firework_rgb, book }
    }
}

pub fn info(id: i16) -> ItemInfo {
    // ---- mods v5 4단계 ---- v5 아이템: 땔감(alh.b 는 모드 칸)·닳는가·고칠 수 있나(zw.r = canRepair && isDamageable). 마법부여 수치는 0 (아직 안 함, §13)
    if let Some(d) = crate::v5::item::def(id as i32) {
        // ---- eng4 ---- 하위 종류 (zw.k getHasSubtypes) — 정의 `"subtypes"`. 닳는가는 zw.m = maxDamage > 0 && !hasSubtypes
        let dmg = d.damageable();
        return ItemInfo { burn: if d.missing { 0 } else { d.fuel as i32 }, container: 0, repairable: dmg, damageable: dmg, sub: d.subtypes && !d.missing, ench: 0 };
    }
    tables().items.get(&id).copied().unwrap_or_default()
}

/// alh.b(zx) getItemBurnTime
pub fn burn_time(it: Option<&Item>) -> i32 {
    it.map(|i| info(i.id).burn).unwrap_or(0)
}

/// zw.q() getContainerItem (양동이류 → 빈 양동이)
pub fn container_item(id: i16) -> Option<Item> {
    let c = info(id).container;
    (c > 0).then(|| Item::new(c, 1, 0))
}

/// abo.a(zx) getSmeltingResult (+ b(zx) 경험치)
pub fn smelt(it: &Item) -> Option<&'static Smelt> {
    // ---- isdpack ---- 1.13+ 데이터팩 화로 조합법이 먼저 (vanilla 팩을 끄면 내장 표는 없음)
    if let Some(a) = crate::datapack::active() {
        if let Some(s) = a.recipes.smelting.iter().find(|s| s.input.0 == it.id && (s.input.1 == ANY || s.input.1 == it.damage)) {
            return Some(s);
        }
        if !a.vanilla {
            return None;
        }
    }
    tables().smelting.iter().find(|s| s.input.0 == it.id && (s.input.1 == ANY || s.input.1 == it.damage))
        // ---- mods v5 4단계 ---- 모드 화로 조합법 (정품 뒤 — 같은 재료면 정품이 이긴다)
        .or_else(|| crate::v5::item::with(|s| s.recipes.smelting.iter().copied().find(|s| s.input.0 == it.id && (s.input.1 == ANY || s.input.1 == it.damage))))
}

/// 조합칸 (정품 xp InventoryCrafting): 칸 = 열 + 행 × 너비
pub struct Grid<'a> {
    pub slots: &'a [Option<Item>],
    pub w: usize,
    pub h: usize,
}

impl Grid<'_> {
    /// xp.c(int row, int column) getStackInRowAndColumn (정품은 column <= 높이 — 넘친 칸은 어차피 null)
    fn at(&self, col: usize, row: usize) -> Option<&Item> {
        if col < self.w && row < self.h {
            self.slots.get(col + row * self.w)?.as_ref()
        } else {
            None
        }
    }
    fn items(&self) -> impl Iterator<Item = &Item> {
        self.slots.iter().flatten()
    }
}

/// 지도 늘리기(abq)가 지도 축척을 물어볼 때 (data/map_N.dat 의 scale, 없으면 None)
pub type MapScale<'a> = &'a dyn Fn(i16) -> Option<i32>;

/// abt.a(xp, adm) findMatchingRecipe: (결과, 맞은 조합법 번호)
pub fn find(g: &Grid, maps: MapScale) -> Option<(Item, usize)> {
    // ---- isdpack ---- 1.13+ 데이터팩 조합법 (번호 = PACK_BASE + 순번). 같은 이름 내장 조합법·vanilla 팩 끔은 builtin_on 이 거른다
    if let Some(a) = crate::datapack::active() {
        for (k, (_, r)) in a.recipes.crafting.iter().enumerate() {
            if let Some(o) = result(r, g, maps) {
                return Some((o, crate::datapack::recipe::PACK_BASE + k));
            }
        }
    }
    // 1.7.10 은 표 자체가 정품 1.7.10 것 (afe.a(aae, ahb): 수리 분기가 목록보다 먼저 → 표 맨 앞 "repair")
    for (k, r) in tables().crafting.iter().enumerate() {
        if !crate::datapack::recipe::builtin_on(k) {
            continue;
        }
        if let Some(o) = result(r, g, maps) {
            return Some((o, k));
        }
    }
    // ---- mods v5 4단계 ---- 모드 조합법은 정품 표 뒤 (포지 GameRegistry.addRecipe 처럼 정렬 없이 끝에 붙음 — 정품이 먼저 맞으면 정품이 이긴다).
    // 번호 = 정품 표 길이 + 모드 순번 (remaining 이 본다)
    let base = tables().crafting.len();
    let set = crate::v5::item::current()?;
    for (k, r) in set.recipes.crafting.iter().enumerate() {
        if let Some(o) = result(r, g, maps) {
            return Some((o, base + k));
        }
    }
    None
}

fn result(r: &Recipe, g: &Grid, maps: MapScale) -> Option<Item> {
    match r {
        Recipe::Shaped { w, h, input, out, copy_nbt } => shaped_match(*w, *h, input, g).then(|| {
            let mut o = out.clone();
            // afh.a(aae): 태그 있는 재료마다 차례로 덮어씀 (마지막 것이 남는다)
            if *copy_nbt {
                for it in g.items() {
                    if it.tag.is_some() {
                        o.tag = it.tag.clone();
                    }
                }
            }
            o
        }),
        Recipe::Shapeless { input, out } => shapeless_match(input, g).then(|| out.clone()),
        // ---- isrv12c ---- akw.a(afy) = b().l() · akx.a(afy) = a.l() (복사)
        Recipe::Shaped12 { w, h, input, out } => shaped12_match(*w, *h, input, g).then(|| out.clone()),
        Recipe::Shapeless12 { input, out } => shapeless12_match(input, g).then(|| out.clone()),
        Recipe::Special(s) => special(*s, g, maps),
        Recipe::ModRepair { tool, mat } => {
            // getToolAndMaterial: 칸 순서대로 첫 tool(손상 > 0)·첫 재료(id·meta 같음). 다른 것이 더 있어도 맞는다
            let t = g.slots.iter().flatten().find(|s| s.id == *tool && s.damage > 0)?;
            g.slots.iter().flatten().find(|s| s.id == mat.0 && s.damage == mat.1)?;
            let mut o = t.clone();
            o.count = 1;
            o.damage -= 1;
            Some(o)
        }
    }
}

/// abv.a(xp, adm)
fn shaped_match(w: usize, h: usize, input: &[Option<(i16, i16)>], g: &Grid) -> bool {
    for i in 0..=3usize.saturating_sub(w) {
        for j in 0..=3usize.saturating_sub(h) {
            if shaped_at(w, h, input, g, i, j, true) || shaped_at(w, h, input, g, i, j, false) {
                return true;
            }
        }
    }
    false
}

fn shaped_at(w: usize, h: usize, input: &[Option<(i16, i16)>], g: &Grid, ox: usize, oy: usize, mirror: bool) -> bool {
    for k in 0..3 {
        for l in 0..3 {
            let (dx, dy) = (k as i32 - ox as i32, l as i32 - oy as i32);
            let want = if dx >= 0 && dy >= 0 && (dx as usize) < w && (dy as usize) < h {
                let (dx, dy) = (dx as usize, dy as usize);
                if mirror {
                    input[w - dx - 1 + dy * w]
                } else {
                    input[dx + dy * w]
                }
            } else {
                None
            };
            let have = g.at(k, l);
            match (have, want) {
                (None, None) => {}
                (Some(hv), Some((id, m))) => {
                    if hv.id != id || (m != ANY && m != hv.damage) {
                        return false;
                    }
                }
                _ => return false,
            }
        }
    }
    true
}

/// ---- isrv12c ---- akq.a(aip): 같은 아이템이고 후보 메타가 32767 이거나 같으면
fn ing_ok(cands: &[(i16, i16)], it: &Item) -> bool {
    cands.iter().any(|&(id, m)| id == it.id && (m == ANY || m == it.damage))
}

/// ---- isrv12c ---- akw.a(afy, amu): 0..=3-w × 0..=3-h, 거울(참) 먼저
fn shaped12_match(w: usize, h: usize, input: &[Option<Vec<(i16, i16)>>], g: &Grid) -> bool {
    for i in 0..=3usize.saturating_sub(w) {
        for j in 0..=3usize.saturating_sub(h) {
            if shaped12_at(w, h, input, g, i, j, true) || shaped12_at(w, h, input, g, i, j, false) {
                return true;
            }
        }
    }
    false
}

/// akw.a(afy, int, int, boolean): 칸 밖은 akq.a (빈 칸만 맞음)
fn shaped12_at(w: usize, h: usize, input: &[Option<Vec<(i16, i16)>>], g: &Grid, ox: usize, oy: usize, mirror: bool) -> bool {
    for k in 0..3 {
        for l in 0..3 {
            let (dx, dy) = (k as i32 - ox as i32, l as i32 - oy as i32);
            let want = if dx >= 0 && dy >= 0 && (dx as usize) < w && (dy as usize) < h {
                let (dx, dy) = (dx as usize, dy as usize);
                if mirror {
                    input[w - dx - 1 + dy * w].as_deref()
                } else {
                    input[dx + dy * w].as_deref()
                }
            } else {
                None
            };
            match (g.at(k, l), want) {
                (None, None) => {}
                (Some(hv), Some(c)) if ing_ok(c, hv) => {}
                _ => return false,
            }
        }
    }
    true
}

/// ---- isrv12c ---- akx.a(afy, amu): 칸 순서대로 처음 맞는 재료 하나를 지운다, 남으면 거짓
fn shapeless12_match(input: &[Vec<(i16, i16)>], g: &Grid) -> bool {
    let mut left: Vec<&Vec<(i16, i16)>> = input.iter().collect();
    for row in 0..g.h {
        for col in 0..g.w {
            if let Some(it) = g.at(col, row) {
                match left.iter().position(|c| ing_ok(c, it)) {
                    Some(p) => {
                        left.remove(p);
                    }
                    None => return false,
                }
            }
        }
    }
    left.is_empty()
}

/// abw.a(xp, adm)
fn shapeless_match(input: &[(i16, i16)], g: &Grid) -> bool {
    let mut left: Vec<(i16, i16)> = input.to_vec();
    for row in 0..g.h {
        for col in 0..g.w {
            if let Some(it) = g.at(col, row) {
                match left.iter().position(|&(id, m)| it.id == id && (m == ANY || it.damage == m)) {
                    Some(p) => {
                        left.remove(p);
                    }
                    None => return false,
                }
            }
        }
    }
    left.is_empty()
}

// ───────── 아이템 NBT 도우미 ─────────

fn display_name(it: &Item) -> Option<String> {
    it.tag.as_ref()?.compound("display").filter(|d| matches!(d.get("Name"), Some(Tag::Str(_)))).map(|d| d.str("Name").to_string())
}

fn set_display_name(it: &mut Item, name: &str) {
    let t = it.tag.get_or_insert_with(Compound::new);
    if t.compound("display").is_none() {
        t.set("display", Tag::Compound(Compound::new()));
    }
    t.compound_mut("display").unwrap().set("Name", Tag::Str(name.to_string()));
}

/// zx.a(String, boolean) getSubCompound(만들기)
fn sub_mut<'a>(it: &'a mut Item, key: &str) -> &'a mut Compound {
    let t = it.tag.get_or_insert_with(Compound::new);
    if t.compound(key).is_none() {
        t.set(key, Tag::Compound(Compound::new()));
    }
    t.compound_mut(key).unwrap()
}

fn is_leather_armor(id: i16) -> bool {
    (298..=301).contains(&id)
}
fn is_armor(id: i16) -> bool {
    (298..=317).contains(&id)
}

/// yj.d_(zx) hasColor (가죽만)
fn has_color(it: &Item) -> bool {
    it.tag.as_ref().and_then(|t| t.compound("display")).is_some_and(|d| matches!(d.get("color"), Some(Tag::Int(_))))
}
/// yj.b(zx) getColor: 없으면 10511680 (가죽 기본 갈색)
fn leather_color(it: &Item) -> i32 {
    it.tag.as_ref().and_then(|t| t.compound("display")).and_then(|d| match d.get("color") {
        Some(Tag::Int(c)) => Some(*c),
        _ => None,
    }).unwrap_or(10511680)
}

/// aku.b(zx) 깃발 바탕색
fn banner_base(it: &Item) -> i32 {
    match it.tag.as_ref().and_then(|t| t.compound("BlockEntityTag")) {
        Some(b) if b.has("Base") => b.int("Base") as i32,
        _ => it.damage as i32,
    }
}
/// aku.c(zx) 무늬 개수
fn banner_patterns(it: &Item) -> usize {
    it.tag.as_ref().and_then(|t| t.compound("BlockEntityTag")).map(|b| b.list("Patterns").len()).unwrap_or(0)
}

/// aku.a 무늬 (코드, 3줄 모양 또는 재료 아이템). 정품 enum 순서 (첫 번째로 맞는 것)
const BANNER: &[(&str, Option<[&str; 3]>, Option<(i16, i16)>)] = &[
    ("b", None, None),
    ("bl", Some(["   ", "   ", "#  "]), None),
    ("br", Some(["   ", "   ", "  #"]), None),
    ("tl", Some(["#  ", "   ", "   "]), None),
    ("tr", Some(["  #", "   ", "   "]), None),
    ("bs", Some(["   ", "   ", "###"]), None),
    ("ts", Some(["###", "   ", "   "]), None),
    ("ls", Some(["#  ", "#  ", "#  "]), None),
    ("rs", Some(["  #", "  #", "  #"]), None),
    ("cs", Some([" # ", " # ", " # "]), None),
    ("ms", Some(["   ", "###", "   "]), None),
    ("drs", Some(["#  ", " # ", "  #"]), None),
    ("dls", Some(["  #", " # ", "#  "]), None),
    ("ss", Some(["# #", "# #", "   "]), None),
    ("cr", Some(["# #", " # ", "# #"]), None),
    ("sc", Some([" # ", "###", " # "]), None),
    ("bt", Some(["   ", " # ", "# #"]), None),
    ("tt", Some(["# #", " # ", "   "]), None),
    ("bts", Some(["   ", "# #", " # "]), None),
    ("tts", Some([" # ", "# #", "   "]), None),
    ("ld", Some(["## ", "#  ", "   "]), None),
    ("rd", Some(["   ", "  #", " ##"]), None),
    ("lud", Some(["   ", "#  ", "## "]), None),
    ("rud", Some([" ##", "  #", "   "]), None),
    ("mc", Some(["   ", " # ", "   "]), None),
    ("mr", Some([" # ", "# #", " # "]), None),
    ("vh", Some(["## ", "## ", "## "]), None),
    ("hh", Some(["###", "###", "   "]), None),
    ("vhr", Some([" ##", " ##", " ##"]), None),
    ("hhb", Some(["   ", "###", "###"]), None),
    ("bo", Some(["###", "# #", "###"]), None),
    // 덩굴(106), 크리퍼 머리(397:4), 벽돌(45), 데이지(38:8), 황금 사과(322:1)
    ("cbo", None, Some((106, 0))),
    ("cre", None, Some((397, 4))),
    ("gra", Some(["# #", " # ", " # "]), None),
    ("gru", Some([" # ", " # ", "# #"]), None),
    ("bri", None, Some((45, 0))),
    ("sku", None, Some((397, 1))),
    ("flo", None, Some((38, 8))),
    ("moj", None, Some((322, 1))),
];

const DYE: i16 = 351;
const BANNER_ID: i16 = 425;

/// abj.a.c(xp): 맞는 무늬
fn banner_pattern(g: &Grid) -> Option<&'static str> {
    for (code, rows, item) in BANNER {
        if rows.is_none() && item.is_none() {
            continue;
        }
        let mut ok = true;
        if let Some((iid, imeta)) = item {
            let (mut got_item, mut got_dye) = (false, false);
            for it in g.items() {
                if it.id == BANNER_ID {
                    continue;
                }
                if it.id == DYE {
                    if got_dye {
                        ok = false;
                        break;
                    }
                    got_dye = true;
                } else {
                    if got_item || !(it.id == *iid && it.damage == *imeta) {
                        ok = false;
                        break;
                    }
                    got_item = true;
                }
            }
            if !got_item {
                ok = false;
            }
        } else if g.slots.len() == 9 {
            let rows = rows.unwrap();
            let mut dye = -1;
            for k in 0..9 {
                let (r, c) = (k / 3, k % 3);
                let ch = rows[r].as_bytes()[c];
                match g.slots[k].as_ref() {
                    Some(it) if it.id != BANNER_ID => {
                        if it.id != DYE || (dye != -1 && dye != it.damage as i32) || ch == b' ' {
                            ok = false;
                            break;
                        }
                        dye = it.damage as i32;
                    }
                    _ => {
                        if ch != b' ' {
                            ok = false;
                            break;
                        }
                    }
                }
            }
        } else {
            ok = false;
        }
        if ok {
            return Some(code);
        }
    }
    None
}

fn special(s: Special, g: &Grid, maps: MapScale) -> Option<Item> {
    let t = tables();
    match s {
        // abh RecipesArmorDyes
        Special::ArmorDye => {
            let mut armor: Option<Item> = None;
            let mut rgb = [0i32; 3];
            let mut maxsum = 0i32;
            let mut n = 0i32;
            for it in g.items() {
                if is_armor(it.id) {
                    if !is_leather_armor(it.id) || armor.is_some() {
                        return None;
                    }
                    let mut a = it.clone();
                    a.count = 1;
                    if has_color(it) {
                        let c = leather_color(it);
                        let (r, gg, b) = ((c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0);
                        maxsum = (maxsum as f32 + r.max(gg.max(b)) * 255.0) as i32;
                        rgb[0] = (rgb[0] as f32 + r * 255.0) as i32;
                        rgb[1] = (rgb[1] as f32 + gg * 255.0) as i32;
                        rgb[2] = (rgb[2] as f32 + b * 255.0) as i32;
                        n += 1;
                    }
                    armor = Some(a);
                } else {
                    if it.id != DYE {
                        return None;
                    }
                    let f = t.fleece_rgb[(it.damage & 15) as usize];
                    let (r, gg, b) = ((f[0] * 255.0) as i32, (f[1] * 255.0) as i32, (f[2] * 255.0) as i32);
                    maxsum += r.max(gg.max(b));
                    rgb[0] += r;
                    rgb[1] += gg;
                    rgb[2] += b;
                    n += 1;
                }
            }
            let mut a = armor?;
            if n == 0 {
                return None;
            }
            let (mut r, mut gg, mut b) = (rgb[0] / n, rgb[1] / n, rgb[2] / n);
            let avg = maxsum as f32 / n as f32;
            let mx = r.max(gg.max(b)) as f32;
            r = (r as f32 * avg / mx) as i32;
            gg = (gg as f32 * avg / mx) as i32;
            b = (b as f32 * avg / mx) as i32;
            let c = (r.wrapping_shl(8).wrapping_add(gg)).wrapping_shl(8).wrapping_add(b);
            sub_mut(&mut a, "display").set("color", Tag::Int(c));
            Some(a)
        }
        // abm RecipeFireworks
        Special::Fireworks => {
            let (mut paper, mut gunpowder, mut dye, mut charge, mut extra, mut shape) = (0, 0, 0, 0, 0, 0);
            for it in g.items() {
                match it.id {
                    289 => gunpowder += 1,
                    402 => charge += 1,
                    351 => dye += 1,
                    339 => paper += 1,
                    348 | 264 => extra += 1,
                    385 | 288 | 371 | 397 => shape += 1,
                    _ => return None,
                }
            }
            extra += dye + shape;
            if gunpowder > 3 || paper > 1 {
                return None;
            }
            if gunpowder >= 1 && paper == 1 && extra == 0 {
                let mut out = Item::new(401, 1, 0);
                if charge > 0 {
                    let mut explosions = Vec::new();
                    for it in g.items() {
                        if it.id == 402 {
                            if let Some(e) = it.tag.as_ref().and_then(|t| t.compound("Explosion")) {
                                explosions.push(Tag::Compound(e.clone()));
                            }
                        }
                    }
                    let mut fw = Compound::new();
                    fw.set("Explosions", Tag::List(10, explosions));
                    fw.set("Flight", Tag::Byte(gunpowder as i8));
                    let mut root = Compound::new();
                    root.set("Fireworks", Tag::Compound(fw));
                    out.tag = Some(root);
                }
                return Some(out);
            }
            if gunpowder == 1 && paper == 0 && charge == 0 && dye > 0 && shape <= 1 {
                let mut out = Item::new(402, 1, 0);
                let mut ex = Compound::new();
                let mut ty = 0i8;
                let mut colors = Vec::new();
                for it in g.items() {
                    match it.id {
                        351 => colors.push(t.firework_rgb[(it.damage & 15) as usize]),
                        348 => ex.set("Flicker", Tag::Byte(1)),
                        264 => ex.set("Trail", Tag::Byte(1)),
                        385 => ty = 1,
                        288 => ty = 4,
                        371 => ty = 2,
                        397 => ty = 3,
                        _ => {}
                    }
                }
                ex.set("Colors", Tag::Ints(colors));
                ex.set("Type", Tag::Byte(ty));
                let mut root = Compound::new();
                root.set("Explosion", Tag::Compound(ex));
                out.tag = Some(root);
                return Some(out);
            }
            if gunpowder == 0 && paper == 0 && charge == 1 && dye > 0 && dye == extra {
                let mut colors = Vec::new();
                let mut out: Option<Item> = None;
                for it in g.items() {
                    if it.id == 351 {
                        colors.push(t.firework_rgb[(it.damage & 15) as usize]);
                    } else if it.id == 402 {
                        let mut c = it.clone();
                        c.count = 1;
                        out = Some(c);
                    }
                }
                let mut o = out?;
                let ex = o.tag.as_mut()?.compound_mut("Explosion")?;
                ex.set("FadeColors", Tag::Ints(colors));
                return Some(o);
            }
            None
        }
        // abj.a 깃발 무늬
        Special::BannerPattern => {
            let mut banner: Option<Item> = None;
            for it in g.items() {
                if it.id == BANNER_ID {
                    if banner.is_some() || banner_patterns(it) >= 6 {
                        return None;
                    }
                    banner = Some(it.clone());
                }
            }
            let mut b = banner?;
            let code = banner_pattern(g)?;
            b.count = 1;
            let color = g.items().find(|i| i.id == DYE).map(|i| i.damage as i32).unwrap_or(0);
            let bet = sub_mut(&mut b, "BlockEntityTag");
            if !matches!(bet.get("Patterns"), Some(Tag::List(..))) {
                bet.set("Patterns", Tag::List(10, vec![]));
            }
            let mut p = Compound::new();
            p.set("Pattern", Tag::Str(code.to_string()));
            p.set("Color", Tag::Int(color));
            if let Some(Tag::List(k, v)) = bet.get_mut("Patterns") {
                *k = 10;
                v.push(Tag::Compound(p));
            }
            Some(b)
        }
        // abj.b 깃발 복사: 무늬 있는 것 하나 + 같은 바탕의 빈 깃발 하나
        Special::BannerDuplicate => {
            let (mut pat, mut blank): (Option<&Item>, Option<&Item>) = (None, None);
            for it in g.items() {
                if it.id != BANNER_ID || (pat.is_some() && blank.is_some()) {
                    return None;
                }
                let base = banner_base(it);
                let has = banner_patterns(it) > 0;
                if let Some(p) = pat {
                    if has || base != banner_base(p) {
                        return None;
                    }
                    blank = Some(it);
                } else if let Some(bl) = blank {
                    if !has || base != banner_base(bl) {
                        return None;
                    }
                    pat = Some(it);
                } else if has {
                    pat = Some(it);
                } else {
                    blank = Some(it);
                }
            }
            if pat.is_none() || blank.is_none() {
                return None;
            }
            let mut o = g.items().find(|i| banner_patterns(i) > 0)?.clone();
            o.count = 1;
            Some(o)
        }
        // abk RecipeBookCloning: 쓴 책 하나 + 책과 깃펜 n 개 → 사본 n (세대 +1, 2 미만만)
        Special::BookClone => {
            let mut book: Option<&Item> = None;
            let mut n = 0;
            for it in g.items() {
                if it.id == 387 {
                    if book.is_some() {
                        return None;
                    }
                    book = Some(it);
                } else if it.id == 386 {
                    n += 1;
                } else {
                    return None;
                }
            }
            let b = book?;
            let gen = b.tag.as_ref().map(|t| t.int("generation")).unwrap_or(0);
            if n < 1 || gen >= 2 {
                return None;
            }
            let mut o = Item::new(387, n, 0);
            let mut tag = b.tag.clone().unwrap_or_default();
            tag.set("generation", Tag::Int(gen as i32 + 1));
            o.tag = Some(tag);
            if let Some(nm) = display_name(b) {
                set_display_name(&mut o, &nm);
            }
            Some(o)
        }
        // abp RecipesMapCloning
        Special::MapClone => {
            let mut map: Option<&Item> = None;
            let mut n = 0;
            for it in g.items() {
                if it.id == 358 {
                    if map.is_some() {
                        return None;
                    }
                    map = Some(it);
                } else if it.id == 395 {
                    n += 1;
                } else {
                    return None;
                }
            }
            let m = map?;
            if n < 1 {
                return None;
            }
            let mut o = Item::new(358, n + 1, m.damage);
            if let Some(nm) = display_name(m) {
                set_display_name(&mut o, &nm);
            }
            Some(o)
        }
        // abq RecipesMapExtending: 종이 8 + 가운데 지도, 축척 < 4
        Special::MapExtend => {
            let paper = Some((339i16, 0i16));
            let input = [paper, paper, paper, paper, Some((358, ANY)), paper, paper, paper, paper];
            if !shaped_match(3, 3, &input, g) {
                return None;
            }
            let m = g.items().find(|i| i.id == 358)?;
            if maps(m.damage)? >= 4 {
                return None;
            }
            let mut o = m.clone();
            o.count = 1;
            o.tag.get_or_insert_with(Compound::new).set("map_is_scaling", Tag::Byte(1));
            Some(o)
        }
        // ---- isrv12c ---- ala RecipeTippedArrow: 3×3 꽉 차고 가운데 잔류 물약(441), 나머지 화살(262) → 묻은 화살(440) 8
        // aki.a(aip, aki.d(가운데)) Potion · aki.a(aip, aki.b(가운데)) CustomPotionEffects 를 옮긴다
        Special::TippedArrow => {
            if g.w != 3 || g.h != 3 {
                return None;
            }
            for row in 0..3 {
                for col in 0..3 {
                    let it = g.at(col, row)?;
                    let want = if row == 1 && col == 1 { 441 } else { 262 };
                    if it.id != want {
                        return None;
                    }
                }
            }
            let mid = g.at(1, 1)?;
            let mut o = Item::new(440, 8, 0);
            if let Some(t) = &mid.tag {
                // aki.a(aip, akg): akg.a(빈 것) 이면 태그를 안 씀 (모르는 이름도 aki.d 가 빈 것으로 읽음 — 이름 검사는 미확인)
                if let Some(Tag::Str(p)) = t.get("Potion") {
                    if !p.is_empty() && p != "minecraft:empty" && p != "empty" {
                        o.tag.get_or_insert_with(Compound::new).set("Potion", Tag::Str(p.clone()));
                    }
                }
                if let Some(Tag::List(10, v)) = t.get("CustomPotionEffects") {
                    if !v.is_empty() {
                        o.tag.get_or_insert_with(Compound::new).set("CustomPotionEffects", Tag::List(10, v.clone()));
                    }
                }
            }
            Some(o)
        }
        // ---- isrv12c ---- aky.a ShieldRecipes.Decoration: 방패(442, BlockEntityTag 없는 것) 하나 + 깃발(425) 하나 →
        // 방패 복사 + BlockEntityTag = 깃발 BlockEntityTag 복사 + Base = 깃발 메타 & 15
        Special::ShieldDecoration => {
            let (mut shield, mut banner): (Option<&Item>, Option<&Item>) = (None, None);
            for it in g.items() {
                if it.id == BANNER_ID {
                    if banner.is_some() {
                        return None;
                    }
                    banner = Some(it);
                } else {
                    if it.id != 442 || shield.is_some() || it.tag.as_ref().is_some_and(|t| t.compound("BlockEntityTag").is_some()) {
                        return None;
                    }
                    shield = Some(it);
                }
            }
            let (s, b) = (shield?, banner?);
            let mut o = s.clone();
            let mut bet = b.tag.as_ref().and_then(|t| t.compound("BlockEntityTag")).cloned().unwrap_or_default();
            bet.set("Base", Tag::Int((b.damage & 15) as i32));
            o.tag.get_or_insert_with(Compound::new).set("BlockEntityTag", Tag::Compound(bet));
            Some(o)
        }
        // ---- isrv12c ---- akz.a ShulkerBoxRecipes.ShulkerBoxColoring: 셜커 상자(219..=234) 하나 + 염료 하나 →
        // atr.b(ahs.a(염료 손상값)) = 그 색 상자 1개 (색 메타 = 15 - 손상값), 태그 복사
        Special::ShulkerColoring => {
            let (mut boxes, mut dyes) = (0, 0);
            let (mut bx, mut dy): (Option<&Item>, Option<&Item>) = (None, None);
            for it in g.items() {
                if (219..=234).contains(&it.id) {
                    boxes += 1;
                    bx = Some(it);
                } else {
                    if it.id != DYE {
                        return None;
                    }
                    dyes += 1;
                    dy = Some(it);
                }
                if dyes > 1 || boxes > 1 {
                    return None;
                }
            }
            if boxes != 1 || dyes != 1 {
                return None;
            }
            let (b, d) = (bx?, dy?);
            // ahs.a(int): 범위 밖이면 0 (흰 염료 아님 — 손상값 0 = 먹물 = 검정)
            let dmg = if (0..16).contains(&d.damage) { d.damage } else { 0 };
            let mut o = Item::new(219 + (15 - dmg), 1, 0);
            o.tag = b.tag.clone();
            Some(o)
        }
        // abu RecipeRepairItem: 같은 수리 가능 아이템 2개 → 남은 내구 합 + 최대의 5%
        Special::Repair => {
            let list: Vec<&Item> = g.items().collect();
            if list.len() != 2 {
                return None;
            }
            let (a, b) = (list[0], list[1]);
            if a.id != b.id || a.count != 1 || b.count != 1 || !info(a.id).repairable {
                return None;
            }
            let max = crate::block::item(a.id as i32).map(|r| r.max_damage).unwrap_or(0);
            let left = (max - a.damage as i32) + (max - b.damage as i32) + max * 5 / 100;
            Some(Item::new(a.id, 1, (max - left).max(0) as i16))
        }
    }
}

/// abs.b(xp) getRemainingItems: 조합 뒤 칸에 남는 것 (양동이 → 빈 양동이, 책 복사는 원본 책, 깃발 복사는 무늬 깃발)
pub fn remaining(recipe: Option<usize>, g: &Grid) -> Vec<Option<Item>> {
    // ---- mods v5 4단계 ---- 번호가 정품 표 밖이면 모드 조합법 (특수 조합 아님)
    let sp = recipe.and_then(|k| match tables().crafting.get(k) {
        Some(Recipe::Special(s)) => Some(*s),
        _ => None,
    });
    let mut out: Vec<Option<Item>> = vec![None; g.slots.len()];
    // ---- isrv12c ---- ala.b(afy): 묻은 화살은 아무것도 안 남긴다 (용기 아이템도)
    if sp == Some(Special::TippedArrow) {
        return out;
    }
    if sp == Some(Special::BookClone) {
        for (k, s) in g.slots.iter().enumerate() {
            if let Some(it) = s {
                if it.id == 387 {
                    out[k] = Some(it.clone());
                    break;
                }
            }
        }
        return out;
    }
    for (k, s) in g.slots.iter().enumerate() {
        if let Some(it) = s {
            if let Some(c) = container_item(it.id) {
                out[k] = Some(c);
            } else if sp == Some(Special::BannerDuplicate) && it.tag.is_some() && banner_patterns(it) > 0 {
                let mut c = it.clone();
                c.count = 1;
                out[k] = Some(c);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn grid(w: usize, v: &[(usize, i16, i16)]) -> Vec<Option<Item>> {
        let mut g = vec![None; w * w];
        for &(k, id, m) in v {
            g[k] = Some(Item::new(id, 1, m));
        }
        g
    }
    fn craft(w: usize, v: &[(usize, i16, i16)]) -> Option<Item> {
        let s = grid(w, v);
        find(&Grid { slots: &s, w, h: w }, &|_| None).map(|r| r.0)
    }
    #[test]
    fn vanilla_recipes() {
        let t = tables();
        assert_eq!(t.crafting.len(), 373);
        assert_eq!(t.smelting.len(), 26);
        // 원목(참나무) 1 → 판자 4, 2×2 어디든
        assert_eq!(craft(2, &[(3, 17, 0)]), Some(Item::new(5, 4, 0)));
        // 가문비 원목 → 가문비 판자
        assert_eq!(craft(3, &[(4, 17, 1)]), Some(Item::new(5, 4, 1)));
        // 판자 2 세로 → 막대 4
        assert_eq!(craft(2, &[(0, 5, 0), (2, 5, 0)]), Some(Item::new(280, 4, 0)));
        // 작업대 2×2
        assert_eq!(craft(2, &[(0, 5, 0), (1, 5, 0), (2, 5, 0), (3, 5, 0)]), Some(Item::new(58, 1, 0)));
        // 다이아 곡괭이 3×3 (2×2 에선 안 됨)
        let pick = [(0, 264, 0), (1, 264, 0), (2, 264, 0), (4, 280, 0), (7, 280, 0)];
        assert_eq!(craft(3, &pick), Some(Item::new(278, 1, 0)));
        // 활: 거울 모양도
        assert_eq!(craft(3, &[(1, 280, 0), (2, 287, 0), (3, 280, 0), (5, 287, 0), (7, 280, 0), (8, 287, 0)]), Some(Item::new(261, 1, 0)));
        assert_eq!(craft(3, &[(1, 280, 0), (0, 287, 0), (5, 280, 0), (3, 287, 0), (7, 280, 0), (6, 287, 0)]), Some(Item::new(261, 1, 0)));
        // 화로·상자
        let ring = |id| (0..9).filter(|&k| k != 4).map(|k| (k, id, 0)).collect::<Vec<_>>();
        assert_eq!(craft(3, &ring(4)), Some(Item::new(61, 1, 0)));
        assert_eq!(craft(3, &ring(5)), Some(Item::new(54, 1, 0)));
        // 무모양: 뼛가루 = 뼈 1 (아무 칸)
        assert_eq!(craft(3, &[(8, 352, 0)]), Some(Item::new(351, 3, 15)));
        // 염색 섞기 (빨강 + 노랑 = 주황 2)
        assert_eq!(craft(2, &[(0, 351, 1), (3, 351, 11)]), Some(Item::new(351, 2, 14)));
        // 틀린 것
        assert_eq!(craft(2, &[(0, 1, 0)]), Some(Item::new(77, 1, 0))); // 돌 1 = 돌 버튼
        assert_eq!(craft(2, &[(0, 3, 0)]), None);
        // 화로
        assert_eq!(smelt(&Item::new(15, 1, 0)).map(|s| (s.out.id, s.xp)), Some((265, 0.7)));
        assert_eq!(burn_time(Some(&Item::new(263, 1, 0))), 1600);
        assert_eq!(burn_time(Some(&Item::new(327, 1, 0))), 20000);
        assert_eq!(burn_time(Some(&Item::new(5, 1, 0))), 300);
        assert_eq!(burn_time(Some(&Item::new(280, 1, 0))), 100);
        assert_eq!(container_item(335), Some(Item::new(325, 1, 0)));
    }
    /// 1.7.10 표 (정품 1.7.10 afe CraftingManager 를 직접 돌려 뽑음): 개수·재료가 1.8.9 와 다른 것들
    #[test]
    fn v1710_recipes() {
        crate::ver::set_current(crate::ver::SrvVer::V1_7_10);
        let t = tables();
        assert_eq!(t.crafting.len(), 318);
        assert_eq!(t.smelting.len(), 22);
        assert!(matches!(t.crafting[0], Recipe::Special(Special::Repair)), "afe.a: 수리는 목록보다 먼저");
        let ring = |id| (0..9).filter(|&k| k != 4).map(|k| (k, id, 0)).collect::<Vec<_>>();
        // 울타리: 1.7 은 막대 6 → 2 (1.8: 판자+막대 → 3)
        let six = |id| [(3, id, 0), (4, id, 0), (5, id, 0), (6, id, 0), (7, id, 0), (8, id, 0)];
        assert_eq!(craft(3, &six(280)), Some(Item::new(85, 2, 0)));
        assert_eq!(craft(3, &[(3, 5, 0), (4, 280, 0), (5, 5, 0), (6, 5, 0), (7, 280, 0), (8, 5, 0)]), None);
        // 나무 문 1개 (어느 판자든), 철문 1개
        let door = |id| [(0, id, 0), (1, id, 0), (3, id, 0), (4, id, 0), (6, id, 0), (7, id, 0)];
        assert_eq!(craft(3, &door(5)), Some(Item::new(324, 1, 0)));
        assert_eq!(craft(3, &[(0, 5, 3), (1, 5, 3), (3, 5, 3), (4, 5, 3), (6, 5, 3), (7, 5, 3)]), Some(Item::new(324, 1, 0)));
        assert_eq!(craft(3, &door(265)), Some(Item::new(330, 1, 0)));
        // 울타리 문: 막대-판자-막대 (판자 아무거나)
        assert_eq!(craft(3, &[(3, 280, 0), (4, 5, 2), (5, 280, 0), (6, 280, 0), (7, 5, 2), (8, 280, 0)]), Some(Item::new(107, 1, 0)));
        // 불(51)로 사슬 갑옷 (1.7 에만 남아 있음)
        assert_eq!(craft(3, &[(0, 51, 0), (2, 51, 0), (3, 51, 0), (4, 51, 0), (5, 51, 0), (6, 51, 0), (7, 51, 0), (8, 51, 0)]), Some(Item::new(303, 1, 0)));
        // 1.8 전용: 철 함정문·슬라임 블록·깃발 없음
        assert_eq!(craft(2, &[(0, 265, 0), (1, 265, 0), (2, 265, 0), (3, 265, 0)]), None);
        assert_eq!(craft(3, &ring(341).into_iter().chain([(4, 341, 0)]).collect::<Vec<_>>()), None);
        // 그대로인 것
        assert_eq!(craft(2, &[(3, 17, 0)]), Some(Item::new(5, 4, 0)));
        assert_eq!(craft(3, &ring(4)), Some(Item::new(61, 1, 0)));
        // 수리 (같은 공식)
        let mut s = grid(2, &[]);
        s[0] = Some(Item::new(257, 1, 200));
        s[3] = Some(Item::new(257, 1, 100));
        assert_eq!(find(&Grid { slots: &s, w: 2, h: 2 }, &|_| None).map(|r| (r.0, r.1)), Some((Item::new(257, 1, 38), 0)));
        // 당근 낚싯대: afh.c() — 낚싯대의 NBT 를 이어받음
        let mut s = grid(2, &[(3, 391, 0)]);
        let mut rod = Item::new(346, 1, 0);
        let mut tag = Compound::new();
        tag.set("RepairCost", Tag::Int(3));
        rod.tag = Some(tag);
        s[0] = Some(rod.clone());
        let o = find(&Grid { slots: &s, w: 2, h: 2 }, &|_| None).unwrap().0;
        assert_eq!((o.id, o.count, o.tag), (398, 1, rod.tag.clone()));
        // 화로·땔감
        assert_eq!(smelt(&Item::new(15, 1, 0)).map(|s| (s.out.id, s.xp)), Some((265, 0.7)));
        assert_eq!(burn_time(Some(&Item::new(263, 1, 0))), 1600);
        assert_eq!(container_item(335), Some(Item::new(325, 1, 0)));
    }
    #[test]
    fn special_recipes() {
        // 수리: 철 곡괭이(최대 250) 손상 200 + 손상 100 → 남은 50+150+12 = 212 → 손상 38
        let mut s = grid(2, &[]);
        s[0] = Some(Item::new(257, 1, 200));
        s[3] = Some(Item::new(257, 1, 100));
        assert_eq!(find(&Grid { slots: &s, w: 2, h: 2 }, &|_| None).map(|r| r.0), Some(Item::new(257, 1, 38)));
        // 가죽 모자 + 빨강 염료
        let o = craft(2, &[(0, 298, 0), (1, 351, 1)]).unwrap();
        // 빨강 양털 rgb = 0.6,0.2,0.2 → 153,51,51 → 최대 153 → (153<<16)|(51<<8)|51
        assert_eq!(o.tag.unwrap().compound("display").unwrap().int("color"), (153 << 16 | 51 << 8 | 51) as i64);
        // 폭죽 탄: 화약 + 빨강 + 다이아(Trail)
        let o = craft(3, &[(0, 289, 0), (1, 351, 1), (2, 264, 0)]).unwrap();
        assert_eq!(o.id, 402);
        let ex = o.tag.clone().unwrap().compound("Explosion").unwrap().clone();
        assert_eq!(ex.int("Trail"), 1);
        assert_eq!(ex.ints("Colors").unwrap(), &[tables().firework_rgb[1]]);
        // 폭죽: 종이 + 화약 2 + 탄
        let mut g = grid(3, &[(0, 339, 0), (1, 289, 0), (2, 289, 0)]);
        g[3] = Some(o);
        let f = find(&Grid { slots: &g, w: 3, h: 3 }, &|_| None).unwrap().0;
        assert_eq!(f.id, 401);
        assert_eq!(f.tag.unwrap().compound("Fireworks").unwrap().int("Flight"), 2);
        // 깃발 무늬: 아래 줄 염료 3 (bs) 빨강
        let mut g = grid(3, &[(6, 351, 1), (7, 351, 1), (8, 351, 1)]);
        g[4] = Some(Item::new(425, 1, 15));
        let b = find(&Grid { slots: &g, w: 3, h: 3 }, &|_| None).unwrap().0;
        let p = b.tag.unwrap().compound("BlockEntityTag").unwrap().list("Patterns")[0].compound().unwrap().clone();
        assert_eq!((p.str("Pattern"), p.int("Color")), ("bs", 1));
        // 지도 복사
        assert_eq!(craft(2, &[(0, 358, 5), (1, 395, 0), (2, 395, 0)]), Some(Item::new(358, 3, 5)));
        // 책 복사 + 남는 것
        let mut wb = Item::new(387, 1, 0);
        let mut t = Compound::new();
        t.set("title", Tag::Str("a".into()));
        wb.tag = Some(t);
        let mut g = grid(2, &[(1, 386, 0)]);
        g[0] = Some(wb.clone());
        let gr = Grid { slots: &g, w: 2, h: 2 };
        let (o, k) = find(&gr, &|_| None).unwrap();
        assert_eq!((o.id, o.count, o.tag.as_ref().unwrap().int("generation")), (387, 1, 1));
        assert_eq!(remaining(Some(k), &gr)[0], Some(wb));
        // 우유 양동이 케이크: 남는 것 = 빈 양동이 3
        let cake = [(0, 335, 0), (1, 335, 0), (2, 335, 0), (3, 353, 0), (4, 344, 0), (5, 353, 0), (6, 296, 0), (7, 296, 0), (8, 296, 0)];
        let g = grid(3, &cake);
        let gr = Grid { slots: &g, w: 3, h: 3 };
        let (o, k) = find(&gr, &|_| None).unwrap();
        assert_eq!(o.id, 354);
        assert_eq!(remaining(Some(k), &gr).iter().flatten().count(), 3);
    }
}
