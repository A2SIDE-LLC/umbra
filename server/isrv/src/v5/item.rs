//! v5 4단계 — 아이템·조합법·화로 (docs/lanes/mods-v5.md §5·§13). 클라와 isrv 가 **같은 코드**로 읽는 아이템 정의와 세계별 아이템 묶음.
//!
//! - 모드는 `mc_common_init` 안에서 `mc_reg.item_def(json)` 로 아이템을, `mc_reg.recipe(json)` 로 조합법·화로 조합법을 낸다.
//!   읽은 결과의 정규 바이트가 등록 해시의 `items-v4` 칸에 들어간다 — **아이템 정의·조합법이 하나라도 있을 때만** (1~3단계 모드 해시 그대로).
//! - 숫자 번호는 블록처럼 세계 번호표(`Gesshoku.Registry`, 4096..31999)가 붙이고 저장 왕복에도 그대로다.
//! - 도구 캐기는 정품 공식 그대로: 힘·캐기 가능은 **같은 종류 정품 도구가 그 블록에 내는 값**(정품 덤프 src/dig_table.rs)에서 고른다.
//!   za(ItemTool).a(zx, afh) = 효과 블록이면 재질 힘 아니면 1 · aag(곡괭이)/yl(도끼) 는 재질 갈래로 재질 힘 · aay(칼) 은 거미줄 15 / 식물류 1.5 ·
//!   aag.b(afh) 는 재질 등급(zw.a.d())만 본다 — 그래서 「나무 곡괭이 값이 2.0(나무 재질 힘)이면 효과 블록」, 「등급이 같은 정품 곡괭이의 캐기 가능」이 정품과 같다.
//! - 세계별 번호 → 정의는 [`ItemSet`] (해석한 조합법·화로 조합법 포함). 게임 스레드마다 [`install`] (블록 묶음과 같은 방식).

use super::Kind;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

/// `mc_reg.item_def` JSON 최대 바이트
pub const MAX_DEF_JSON: usize = 16 << 10;
/// `mc_reg.recipe` JSON 최대 바이트
pub const MAX_RECIPE_JSON: usize = 16 << 10;
/// 모드 하나의 조합법 최대
pub const MAX_RECIPES: usize = 1024;
/// 툴팁 줄 최대
pub const MAX_LORE: usize = 8;
/// 정품 조합 재료 「아무 meta」 (zx 32767)
pub const ANY: i16 = 32767;

/// 도구 종류 (정품 za ItemTool 갈래 + aay 칼)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    /// aag ItemPickaxe
    Pickaxe = 1,
    /// yl ItemAxe
    Axe = 2,
    /// aaq ItemSpade
    Shovel = 3,
    /// aay ItemSword
    Sword = 4,
}

impl ToolKind {
    fn parse(s: &str) -> Result<ToolKind, String> {
        Ok(match s {
            "pickaxe" => ToolKind::Pickaxe,
            "axe" => ToolKind::Axe,
            "shovel" => ToolKind::Shovel,
            "sword" => ToolKind::Sword,
            o => return Err(format!("tool kind `{o}` 를 모른다 (pickaxe·axe·shovel·sword)")),
        })
    }
    /// 블록 정의의 도구 종류 (v5 블록 캐기)
    pub fn block_tool(self) -> super::block::Tool {
        use super::block::Tool;
        match self {
            ToolKind::Pickaxe => Tool::Pickaxe,
            ToolKind::Axe => Tool::Axe,
            ToolKind::Shovel => Tool::Shovel,
            ToolKind::Sword => Tool::Sword,
        }
    }
    /// 같은 종류 정품 도구 id, 등급별 (나무 0 · 돌 1 · 철 2 · 다이아 3) — 정품 덤프 표에서 값을 고를 때
    pub fn vanilla_by_level(self) -> [u16; 4] {
        match self {
            ToolKind::Pickaxe => [270, 274, 257, 278],
            ToolKind::Axe => [271, 275, 258, 279],
            ToolKind::Shovel => [269, 273, 256, 277],
            ToolKind::Sword => [268, 272, 267, 276],
        }
    }
    /// 정품 공격력 덧셈의 바탕: za(f, …) 의 f (곡괭이 2·도끼 3·삽 1), aay 는 4 (+ 재질 c())
    pub fn base_damage(self) -> f32 {
        match self {
            ToolKind::Pickaxe => 2.0,
            ToolKind::Axe => 3.0,
            ToolKind::Shovel => 1.0,
            ToolKind::Sword => 4.0,
        }
    }
    /// 정품 1인칭/3인칭 모양을 빌릴 정품 아이템 모델 (나무 도구)
    pub fn model_like(self) -> &'static str {
        match self {
            ToolKind::Pickaxe => "wooden_pickaxe",
            ToolKind::Axe => "wooden_axe",
            ToolKind::Shovel => "wooden_shovel",
            ToolKind::Sword => "wooden_sword",
        }
    }
}

/// 도구 칸 (정품 zw.a ToolMaterial 의 d() 등급·b() 힘·c() 공격 + 종류)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolDef {
    pub kind: ToolKind,
    /// 0..3 (zw.a.d() harvestLevel — 나무·금 0, 돌 1, 철 2, 다이아 3)
    pub level: u8,
    /// zw.a.b() efficiencyOnProperMaterial (나무 2 · 돌 4 · 철 6 · 다이아 8 · 금 12). 칼은 안 씀 (aay 는 고정값)
    pub speed: f32,
    /// zw.a.c() damageVsEntity (나무 0 · 돌 1 · 철 2 · 다이아 3 · 금 0)
    pub damage: f32,
}

/// 음식 칸 (정품 zs ItemFood)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoodDef {
    /// zs.b healAmount (zs.h(zx))
    pub heal: u8,
    /// zs.c saturationModifier (zs.i(zx))
    pub saturation: f32,
    /// zs.k alwaysEdible (zs.h() setAlwaysEdible) — 배불러도 먹음
    pub always: bool,
}

/// 4단계 서버 훅 사건 번호 (`mc_item_hook(ev, …)`) 와 정의 JSON `hooks` 이름. 비트 = 1 << 번호
pub mod hook {
    /// zw.a(zx, adm, wn) onItemRightClick — 허공 우클릭 (C08 face 255). 1 을 돌려주면 정품 쓰기(먹기 등)를 안 함
    pub const USE: i32 = 1;
    /// zw.a(zx, pr, pr) hitEntity — 이 아이템으로 엔티티를 때림 (맞은 뒤)
    pub const HIT_ENTITY: i32 = 2;
    /// zw.a(zx, wn, adm, cj, cq, f, f, f) onItemUse — 블록에 우클릭. 1 이면 처리함 (블록 놓기로 가지 않음)
    pub const USE_ON_BLOCK: i32 = 3;
    /// ---- RTM-B ---- zw.onUsingTick(zx, wn, count) — `using` 정의로 쓰는 중이면 서버 틱마다 (c = 줄이기 전 남은 틱 itemInUseCount)
    pub const USING: i32 = 4;
    pub const NAMES: [(&str, i32); 4] = [("use", USE), ("hit_entity", HIT_ENTITY), ("use_on_block", USE_ON_BLOCK), ("using", USING)];
    pub const fn bit(ev: i32) -> u8 {
        1 << ev
    }
}

/// 아이템 정의 (등록 데이터 — 양쪽 같음)
#[derive(Clone, Debug, PartialEq)]
pub struct ItemDef {
    /// `모드id:이름`
    pub name: String,
    /// zw.h maxStackSize 1..64 (도구 기본 1 — za 생성자 `this.h = 1`)
    pub stack: u8,
    /// zw.d(int) maxDamage (0 = 안 닳음)
    pub durability: u16,
    pub tool: Option<ToolDef>,
    pub food: Option<FoodDef>,
    /// 서버 훅 비트 ([`hook`])
    pub hooks: u8,
    /// alh.b(zx) getItemBurnTime (틱, 0 = 땔감 아님)
    pub fuel: u16,
    /// 보이는 이름 (번역표가 없어 글자 그대로)
    pub display: String,
    /// 툴팁 줄 (회색)
    pub lore: Vec<String>,
    /// `mc_reg.item_def` 로 낸 정의인가 (`mc_reg.item(이름)` 은 false — 1단계 해시 그대로를 가르는 데만 씀, 정규 바이트에 안 들어감)
    pub explicit: bool,
    /// 모드가 빠진 「없는 아이템」 자리표시 (등록 데이터 아님)
    pub missing: bool,
    /// ---- RTM-B ---- 쓰기 동작 (zw.e getItemUseAction · zw.d getMaxItemUseDuration — 예: RTM ItemGun 활 자세)
    pub using: Option<UseDef>,
}

/// ---- RTM-B ---- 정의 JSON `"using":{"action":"bow","duration":16,"needs_durability":true}`.
/// 허공 우클릭(use 훅 뒤)에서 setItemInUse — 클라도 같은 조건으로 당기기 자세를 시작한다.
/// needs_durability = 손상값 < 최대 내구일 때만 (RTM ItemGun.onItemRightClick: 탄이 남았을 때)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UseDef {
    /// 클라 UseAction: 3 = 막기(block), 4 = 활(bow)
    pub action: u8,
    /// 틱 1..72000
    pub duration: u32,
    pub needs_durability: bool,
}

fn num(v: &serde_json::Value, k: &str, lo: f64, hi: f64, def: f64) -> Result<f64, String> {
    match v.get(k) {
        None | Some(serde_json::Value::Null) => Ok(def),
        Some(x) => {
            let f = x.as_f64().ok_or_else(|| format!("`{k}` 는 숫자여야 한다"))?;
            if !f.is_finite() || f < lo || f > hi {
                return Err(format!("`{k}` = {f} 가 {lo}..{hi} 밖이다"));
            }
            Ok(f)
        }
    }
}

fn int(v: &serde_json::Value, k: &str, lo: i64, hi: i64, def: i64) -> Result<i64, String> {
    match v.get(k) {
        None | Some(serde_json::Value::Null) => Ok(def),
        Some(x) => {
            let f = x.as_i64().ok_or_else(|| format!("`{k}` 는 정수여야 한다"))?;
            if f < lo || f > hi {
                return Err(format!("`{k}` = {f} 가 {lo}..{hi} 밖이다"));
            }
            Ok(f)
        }
    }
}

fn s(o: &mut Vec<u8>, t: &str) {
    o.extend((t.len() as u16).to_be_bytes());
    o.extend(t.as_bytes());
}

impl ItemDef {
    /// `mc_reg.item(이름)` 의 기본 정의: 64 개 쌓이는 평범한 아이템
    pub fn basic(full_name: &str) -> ItemDef {
        ItemDef { name: full_name.to_string(), stack: 64, durability: 0, tool: None, food: None, hooks: 0, fuel: 0, display: full_name.to_string(), lore: vec![], explicit: false, missing: false, using: None }
    }

    /// 모드가 빠진 번호: 스택만 지킨다 (쓰기·조합 없음)
    pub fn placeholder(full_name: &str) -> ItemDef {
        ItemDef { missing: true, ..ItemDef::basic(full_name) }
    }

    /// `mc_reg.item_def` JSON → 정의
    pub fn parse(mod_id: &str, json: &[u8]) -> Result<ItemDef, String> {
        let v: serde_json::Value = serde_json::from_slice(json).map_err(|e| format!("아이템 정의 JSON 오류: {e}"))?;
        if !v.is_object() {
            return Err("아이템 정의는 JSON 객체여야 한다".into());
        }
        let name = v.get("name").and_then(|x| x.as_str()).ok_or("아이템 정의에 `name` 이 없다")?;
        if !super::valid_name(name) {
            return Err(format!("등록 이름 `{name}` 이 [a-z0-9_./]{{1,64}} 가 아니다"));
        }
        let mut d = ItemDef::basic(&format!("{mod_id}:{name}"));
        d.explicit = true;
        d.tool = match v.get("tool") {
            None | Some(serde_json::Value::Null) => None,
            Some(t @ serde_json::Value::Object(_)) => {
                let kind = ToolKind::parse(t.get("kind").and_then(|x| x.as_str()).ok_or("tool 에 `kind` 가 없다")?)?;
                Some(ToolDef {
                    kind,
                    level: int(t, "level", 0, 3, 0)? as u8,
                    speed: num(t, "speed", 0.0, 1000.0, 2.0)? as f32,
                    damage: num(t, "damage", 0.0, 1000.0, 0.0)? as f32,
                })
            }
            Some(_) => return Err("tool 은 객체 {kind, level, speed, damage} 여야 한다".into()),
        };
        d.food = match v.get("food") {
            None | Some(serde_json::Value::Null) => None,
            Some(f @ serde_json::Value::Object(_)) => Some(FoodDef {
                heal: int(f, "heal", 0, 20, 0)? as u8,
                // zs(int, boolean) 는 포만감 배율 0.6
                saturation: num(f, "saturation", 0.0, 10.0, 0.6)? as f32,
                always: match f.get("always") {
                    None | Some(serde_json::Value::Null) => false,
                    Some(x) => x.as_bool().ok_or("food.always 는 true/false")?,
                },
            }),
            Some(_) => return Err("food 는 객체 {heal, saturation, always} 여야 한다".into()),
        };
        d.using = match v.get("using") {
            None | Some(serde_json::Value::Null) => None,
            Some(u @ serde_json::Value::Object(_)) => Some(UseDef {
                action: match u.get("action").and_then(|x| x.as_str()) {
                    Some("bow") => 4,
                    Some("block") => 3,
                    _ => return Err("using.action 은 bow·block".into()),
                },
                duration: int(u, "duration", 1, 72000, 72000)? as u32,
                needs_durability: match u.get("needs_durability") {
                    None | Some(serde_json::Value::Null) => false,
                    Some(x) => x.as_bool().ok_or("using.needs_durability 는 true/false")?,
                },
            }),
            Some(_) => return Err("using 은 객체 {action, duration, needs_durability} 여야 한다".into()),
        };
        if d.using.is_some() && d.food.is_some() {
            return Err("using 과 food 를 같이 쓸 수 없다".into());
        }
        if d.tool.is_some() && d.food.is_some() {
            return Err("tool 과 food 를 같이 쓸 수 없다 (정품 아이템 갈래는 하나)".into());
        }
        d.stack = int(&v, "stack", 1, 64, if d.tool.is_some() { 1 } else { 64 })? as u8;
        d.durability = int(&v, "durability", 0, 32767, 0)? as u16;
        d.fuel = int(&v, "fuel", 0, 32767, 0)? as u16;
        d.hooks = match v.get("hooks") {
            None | Some(serde_json::Value::Null) => 0,
            Some(serde_json::Value::Array(a)) => {
                let mut bits = 0u8;
                for x in a {
                    let n = x.as_str().ok_or("hooks 는 이름 목록")?;
                    let (_, ev) = hook::NAMES.iter().find(|(k, _)| *k == n).ok_or_else(|| format!("item hook `{n}` 를 모른다 (use·hit_entity·use_on_block·using)"))?;
                    bits |= hook::bit(*ev);
                }
                bits
            }
            Some(_) => return Err("hooks 는 이름 목록이어야 한다".into()),
        };
        if let Some(x) = v.get("display").filter(|x| !x.is_null()) {
            let t = x.as_str().ok_or("display 는 문자열")?;
            if t.is_empty() || t.chars().count() > 64 {
                return Err("display 는 1..64 글자".into());
            }
            d.display = t.to_string();
        }
        match v.get("lore") {
            None | Some(serde_json::Value::Null) => {}
            Some(serde_json::Value::Array(a)) => {
                if a.len() > MAX_LORE {
                    return Err(format!("lore 가 {} 줄 (최대 {MAX_LORE})", a.len()));
                }
                for x in a {
                    let t = x.as_str().ok_or("lore 줄은 문자열")?;
                    if t.chars().count() > 128 {
                        return Err("lore 줄은 128 글자까지".into());
                    }
                    d.lore.push(t.to_string());
                }
            }
            Some(_) => return Err("lore 는 문자열 목록".into()),
        }
        Ok(d)
    }

    /// 정규 바이트 (등록 해시 `items-v4` 칸). f32 는 비트 그대로
    pub fn canon(&self) -> Vec<u8> {
        let mut o = Vec::new();
        s(&mut o, &self.name);
        o.push(self.stack);
        o.extend(self.durability.to_be_bytes());
        match &self.tool {
            None => o.push(0),
            Some(t) => {
                o.extend([t.kind as u8, t.level]);
                o.extend(t.speed.to_bits().to_be_bytes());
                o.extend(t.damage.to_bits().to_be_bytes());
            }
        }
        match &self.food {
            None => o.push(0),
            Some(f) => {
                o.extend([1, f.heal]);
                o.extend(f.saturation.to_bits().to_be_bytes());
                o.push(f.always as u8);
            }
        }
        o.push(self.hooks);
        o.extend(self.fuel.to_be_bytes());
        s(&mut o, &self.display);
        o.push(self.lore.len() as u8);
        for l in &self.lore {
            s(&mut o, l);
        }
        // ---- RTM-B ---- 쓰기 동작은 있을 때만 (없으면 예전 바이트 그대로)
        if let Some(u) = &self.using {
            o.extend(b"using-v8");
            o.push(u.action);
            o.extend(u.duration.to_be_bytes());
            o.push(u.needs_durability as u8);
        }
        o
    }

    /// ---- RTM-B ---- 이 손상값이면 쓰기(당기기)를 시작하나
    pub fn starts_using(&self, damage: i16) -> Option<UseDef> {
        self.using.filter(|u| !self.missing && (!u.needs_durability || (damage as i32) < self.durability as i32))
    }

    #[inline]
    pub fn wants(&self, ev: i32) -> bool {
        !self.missing && self.hooks & hook::bit(ev) != 0
    }

    /// 정품 공격 수정치 (za "Tool modifier" d = f + 재질 c() · aay "Weapon modifier" a = 4 + c()). 도구 아니면 0
    pub fn attack_bonus(&self) -> f32 {
        self.tool.filter(|_| !self.missing).map(|t| t.kind.base_damage() + t.damage).unwrap_or(0.0)
    }
}

// ------------------------------------------------------------------ 조합법 (등록 데이터, 이름 그대로)

/// 재료 하나 (이름 + meta, ANY = 아무 meta)
#[derive(Clone, Debug, PartialEq)]
pub struct Ing {
    /// `minecraft:이름` 또는 `모드id:이름`
    pub item: String,
    /// None = 정품 기본 (조합: 블록이면 32767·아이템이면 0 / 화로: 늘 32767). 해석 때 정한다
    pub meta: Option<i16>,
}

/// 결과
#[derive(Clone, Debug, PartialEq)]
pub struct Out {
    pub item: String,
    pub count: u8,
    pub meta: i16,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RecipeDef {
    /// abv ShapedRecipes (abt.a(zx, Object...)): 너비·높이·칸(왼→오, 위→아래)
    Shaped { w: u8, h: u8, cells: Vec<Option<Ing>>, out: Out },
    /// abw ShapelessRecipes (abt.b(zx, Object...))
    Shapeless { ings: Vec<Ing>, out: Out },
    /// abo FurnaceRecipes.a(zx, zx, float)
    Smelt { input: Ing, out: Out, xp: f32 },
    /// ---- RTM-B ---- RTM RepairRecipe: 칸 어디든 손상값 > 0 인 `tool` 하나 + `material`(meta 정확) 하나 → 그 tool 의 손상값 −1 (탄창 + 탄)
    Repair { tool: String, material: Ing },
}

fn item_name(x: &str) -> Result<String, String> {
    let full = if x.contains(':') { x.to_string() } else { format!("minecraft:{x}") };
    let ok = full.split_once(':').is_some_and(|(ns, p)| (ns == "minecraft" || super::valid_id(ns)) && super::valid_name(p));
    if !ok {
        return Err(format!("아이템 이름 `{x}` 는 minecraft:이름·모드id:이름 이어야 한다"));
    }
    Ok(full)
}

fn ing(v: &serde_json::Value) -> Result<Ing, String> {
    match v {
        serde_json::Value::String(x) => Ok(Ing { item: item_name(x)?, meta: None }),
        serde_json::Value::Object(_) => {
            let item = item_name(v.get("item").and_then(|x| x.as_str()).ok_or("재료에 `item` 이 없다")?)?;
            let meta = match v.get("meta") {
                None | Some(serde_json::Value::Null) => None,
                Some(_) => Some(int(v, "meta", 0, 32767, 0)? as i16),
            };
            Ok(Ing { item, meta })
        }
        _ => Err("재료는 \"이름\" 또는 {item, meta}".into()),
    }
}

fn out(v: Option<&serde_json::Value>) -> Result<Out, String> {
    let v = v.ok_or("조합법에 `result` 가 없다")?;
    match v {
        serde_json::Value::String(x) => Ok(Out { item: item_name(x)?, count: 1, meta: 0 }),
        serde_json::Value::Object(_) => Ok(Out {
            item: item_name(v.get("item").and_then(|x| x.as_str()).ok_or("result 에 `item` 이 없다")?)?,
            count: int(v, "count", 1, 64, 1)? as u8,
            meta: int(v, "meta", 0, 32767, 0)? as i16,
        }),
        _ => Err("result 는 \"이름\" 또는 {item, count, meta}".into()),
    }
}

impl RecipeDef {
    /// `mc_reg.recipe` JSON → 조합법 (이름은 해석하지 않는다 — 세계마다 [`ItemSet::new`] 가 번호로)
    pub fn parse(json: &[u8]) -> Result<RecipeDef, String> {
        let v: serde_json::Value = serde_json::from_slice(json).map_err(|e| format!("조합법 JSON 오류: {e}"))?;
        let ty = v.get("type").and_then(|x| x.as_str()).ok_or("조합법에 `type` 이 없다 (shaped·shapeless·smelting)")?;
        match ty {
            "shaped" => {
                let rows = v.get("pattern").and_then(|x| x.as_array()).ok_or("shaped 에 `pattern` 목록이 없다")?;
                if rows.is_empty() || rows.len() > 3 {
                    return Err("pattern 은 1..3 줄".into());
                }
                let rows: Vec<Vec<char>> = rows.iter().map(|r| r.as_str().map(|s| s.chars().collect())).collect::<Option<_>>().ok_or("pattern 줄은 문자열")?;
                let w = rows[0].len();
                if w == 0 || w > 3 || rows.iter().any(|r| r.len() != w) {
                    return Err("pattern 줄은 모두 같은 길이 1..3 이어야 한다 (정품 abt.a 는 마지막 줄 길이를 너비로 쓴다)".into());
                }
                let key = v.get("key").and_then(|x| x.as_object()).ok_or("shaped 에 `key` 객체가 없다")?;
                let mut map = HashMap::new();
                for (k, x) in key {
                    let mut cs = k.chars();
                    let (Some(c), None) = (cs.next(), cs.next()) else { return Err(format!("key `{k}` 는 글자 하나여야 한다")) };
                    if c == ' ' {
                        return Err("key 에 빈칸은 못 쓴다 (빈 칸 표시)".into());
                    }
                    map.insert(c, ing(x)?);
                }
                let mut cells = Vec::new();
                for r in &rows {
                    for c in r {
                        if *c == ' ' {
                            cells.push(None);
                        } else {
                            // 정품: key 에 없는 글자는 null 칸
                            cells.push(map.get(c).cloned());
                        }
                    }
                }
                if cells.iter().all(|c| c.is_none()) {
                    return Err("shaped 칸이 모두 비었다".into());
                }
                Ok(RecipeDef::Shaped { w: w as u8, h: rows.len() as u8, cells, out: out(v.get("result"))? })
            }
            "shapeless" => {
                let a = v.get("ingredients").and_then(|x| x.as_array()).ok_or("shapeless 에 `ingredients` 목록이 없다")?;
                if a.is_empty() || a.len() > 9 {
                    return Err("ingredients 는 1..9 개".into());
                }
                Ok(RecipeDef::Shapeless { ings: a.iter().map(ing).collect::<Result<_, _>>()?, out: out(v.get("result"))? })
            }
            "smelting" => Ok(RecipeDef::Smelt { input: ing(v.get("input").ok_or("smelting 에 `input` 이 없다")?)?, out: out(v.get("result"))?, xp: num(&v, "xp", 0.0, 1000.0, 0.0)? as f32 }),
            "repair" => Ok(RecipeDef::Repair {
                tool: item_name(v.get("tool").and_then(|x| x.as_str()).ok_or("repair 에 `tool` 이 없다")?)?,
                material: ing(v.get("material").ok_or("repair 에 `material` 이 없다")?)?,
            }),
            o => Err(format!("조합법 type `{o}` 를 모른다 (shaped·shapeless·smelting·repair)")),
        }
    }

    /// 정규 바이트 (등록 해시)
    pub fn canon(&self) -> Vec<u8> {
        let mut o = Vec::new();
        let ing = |o: &mut Vec<u8>, i: &Ing| {
            s(o, &i.item);
            o.extend(i.meta.map(|m| m as i32).unwrap_or(-1).to_be_bytes());
        };
        let res = |o: &mut Vec<u8>, r: &Out| {
            s(o, &r.item);
            o.push(r.count);
            o.extend(r.meta.to_be_bytes());
        };
        match self {
            RecipeDef::Shaped { w, h, cells, out } => {
                o.extend([1, *w, *h]);
                for c in cells {
                    match c {
                        None => o.push(0),
                        Some(i) => {
                            o.push(1);
                            ing(&mut o, i);
                        }
                    }
                }
                res(&mut o, out);
            }
            RecipeDef::Shapeless { ings, out } => {
                o.extend([2, ings.len() as u8]);
                for i in ings {
                    ing(&mut o, i);
                }
                res(&mut o, out);
            }
            RecipeDef::Smelt { input, out, xp } => {
                o.push(3);
                ing(&mut o, input);
                res(&mut o, out);
                o.extend(xp.to_bits().to_be_bytes());
            }
            RecipeDef::Repair { tool, material } => {
                o.push(4);
                s(&mut o, tool);
                ing(&mut o, material);
            }
        }
        o
    }
}

// ------------------------------------------------------------------ 캐기 (정품 덤프 표에서 고르기)

/// 정품 덤프 (src/dig_table.rs) 의 한 줄 값: (힘, 캐기 가능). 없으면 (1.0, false)
fn dump(table: &[(u16, u16, f32, bool)], item: u16, block: u16) -> (f32, bool) {
    table.iter().find(|e| e.0 == item && e.1 == block).map(|e| (e.2, e.3)).unwrap_or((1.0, false))
}

/// v5 도구가 **정품 블록**에 내는 zx.a(afh) getStrVsBlock · zx.b(afh) canHarvestBlock.
/// - 곡괭이·도끼·삽: 나무 도구(재질 힘 2.0)의 값이 2.0 이면 효과 블록 → 이 도구 힘, 아니면 1.0 (za.a / aag.a / yl.a)
/// - 칼: aay.a 는 재질과 무관(거미줄 15 · 식물류 1.5) → 나무 칼 값 그대로
/// - 캐기 가능: 같은 등급 정품 도구의 값 (aag.b 는 등급만 본다, 삽 aaq.b 눈·눈 칸, 칼 aay.b 거미줄, 도끼는 zw.b = false)
pub fn vanilla_block(t: &ToolDef, block: u16, table: &[(u16, u16, f32, bool)]) -> (f32, bool) {
    let ids = t.kind.vanilla_by_level();
    let (wood, _) = dump(table, ids[0], block);
    let speed = match t.kind {
        ToolKind::Sword => wood,
        _ => {
            if wood == 2.0 {
                t.speed
            } else {
                1.0
            }
        }
    };
    let (_, harvest) = dump(table, ids[t.level.min(3) as usize], block);
    (speed, harvest)
}

/// 든 것(`held`)이 v5 도구일 때 정품 블록 `block` 에 내는 (힘, 캐기 가능) — isrv dig::tool·클라 play.rs tool_strength 의 v5 갈래. v5 도구가 아니면 None
pub fn tool_vs_block(held: i32, block: u16) -> Option<(f32, bool)> {
    let t = tool(held)?;
    Some(vanilla_block(&t, block, crate::dig::table::TOOL))
}

// ------------------------------------------------------------------ 세계별 묶음

/// isrv 아이템 표 줄 (block::item 이 4096 이상에서 돌려준다) — 새어 나가게(leak) 만들어 &'static
pub type ItemRow = crate::block::ItemRow;

/// 해석한 조합법 (번호로)
pub struct Resolved {
    /// 모드 조합법 (정품 표 뒤에 붙는다 — 정품이 먼저 맞으면 정품이 이긴다, 포지 GameRegistry.addRecipe 와 같은 자리)
    pub crafting: Vec<crate::craft::Recipe>,
    /// 화로 (leak — craft::smelt 가 &'static 을 돌려준다)
    pub smelting: Vec<&'static crate::craft::Smelt>,
}

/// 세계 하나의 v5 아이템: 번호 → 정의 + 조합법
pub struct ItemSet {
    defs: HashMap<u16, Arc<ItemDef>>,
    rows: HashMap<u16, &'static ItemRow>,
    by_name: HashMap<String, u16>,
    pub recipes: Resolved,
    /// 해석 못 한 조합법 (모드 id, 까닭) — 로그용
    pub bad: Vec<String>,
}

impl ItemSet {
    /// (번호, 정의) 들로 (조합법 없음)
    pub fn new(list: impl IntoIterator<Item = (u16, ItemDef)>) -> ItemSet {
        let mut s = ItemSet { defs: HashMap::new(), rows: HashMap::new(), by_name: HashMap::new(), recipes: Resolved { crafting: vec![], smelting: vec![] }, bad: vec![] };
        for (num, d) in list {
            if Kind::of_num(num) != Some(Kind::Item) {
                continue;
            }
            let name: &'static str = Box::leak(d.name.clone().into_boxed_str());
            let row: &'static ItemRow = Box::leak(Box::new(ItemRow { id: num, name, stack: d.stack as i32, block: -1, max_damage: d.durability as i32 }));
            s.rows.insert(num, row);
            s.by_name.insert(d.name.clone(), num);
            s.defs.insert(num, Arc::new(d));
        }
        s
    }

    /// 번호표 + 등록 결과: 살아 있는 등록은 그 정의, 표에만 있는 아이템 이름은 자리표시. 조합법은 이름을 번호로 해석한다
    /// (`vanilla` = 정품 이름 → (id, 블록 아이템인가), `blocks` = v5 블록 이름 → 번호)
    pub fn from_table<'a>(
        map: impl IntoIterator<Item = (&'a String, &'a u16)>,
        regs: impl IntoIterator<Item = &'a super::Reg> + Clone,
        vanilla: &dyn Fn(&str) -> Option<(i16, bool)>,
        blocks: &dyn Fn(&str) -> Option<u16>,
    ) -> ItemSet {
        let mut live: HashMap<&str, &ItemDef> = HashMap::new();
        for r in regs.clone() {
            for d in &r.items {
                live.insert(d.name.as_str(), d);
            }
        }
        let list: Vec<(u16, ItemDef)> = map
            .into_iter()
            .filter(|(_, n)| Kind::of_num(**n) == Some(Kind::Item))
            .map(|(name, &n)| (n, live.get(name.as_str()).map(|d| (*d).clone()).unwrap_or_else(|| ItemDef::placeholder(name))))
            .collect();
        let mut s = ItemSet::new(list);
        for r in regs {
            for rd in &r.recipes {
                match s.resolve(rd, vanilla, blocks) {
                    Ok(()) => {}
                    Err(e) => s.bad.push(e),
                }
            }
        }
        s
    }

    /// 이름 → (번호, 블록인가)
    fn look(&self, name: &str, vanilla: &dyn Fn(&str) -> Option<(i16, bool)>, blocks: &dyn Fn(&str) -> Option<u16>) -> Option<(i16, bool)> {
        if let Some(p) = name.strip_prefix("minecraft:") {
            return vanilla(p);
        }
        if let Some(&n) = self.by_name.get(name) {
            return (!self.defs.get(&n)?.missing).then_some((n as i16, false));
        }
        blocks(name).map(|n| (n as i16, true))
    }

    fn resolve(&mut self, rd: &RecipeDef, vanilla: &dyn Fn(&str) -> Option<(i16, bool)>, blocks: &dyn Fn(&str) -> Option<u16>) -> Result<(), String> {
        let res = |s: &ItemSet, o: &Out| -> Result<crate::proto::Item, String> {
            let (id, _) = s.look(&o.item, vanilla, blocks).ok_or_else(|| format!("결과 `{}` 를 이 세계에서 못 찾았다", o.item))?;
            Ok(crate::proto::Item::new(id, o.count as i8, o.meta))
        };
        // kind: 0 = 모양 조합 (블록 기본 32767), 1 = 모양 없는 조합 (늘 0), 2 = 화로 (늘 32767)
        let ing = |s: &ItemSet, i: &Ing, kind: u8| -> Result<(i16, i16), String> {
            let (id, is_block) = s.look(&i.item, vanilla, blocks).ok_or_else(|| format!("재료 `{}` 를 이 세계에서 못 찾았다", i.item))?;
            let m = i.meta.unwrap_or(match kind {
                0 if is_block => ANY,
                2 => ANY,
                _ => 0,
            });
            Ok((id, m))
        };
        match rd {
            RecipeDef::Shaped { w, h, cells, out } => {
                let input = cells.iter().map(|c| c.as_ref().map(|i| ing(self, i, 0)).transpose()).collect::<Result<Vec<_>, _>>()?;
                let out = res(self, out)?;
                self.recipes.crafting.push(crate::craft::Recipe::Shaped { w: *w as usize, h: *h as usize, input, out, copy_nbt: false });
            }
            RecipeDef::Shapeless { ings, out } => {
                let input = ings.iter().map(|i| ing(self, i, 1)).collect::<Result<Vec<_>, _>>()?;
                let out = res(self, out)?;
                self.recipes.crafting.push(crate::craft::Recipe::Shapeless { input, out });
            }
            RecipeDef::Smelt { input, out, xp } => {
                let input = ing(self, input, 2)?;
                let out = res(self, out)?;
                self.recipes.smelting.push(Box::leak(Box::new(crate::craft::Smelt { input, out, xp: *xp })));
            }
            RecipeDef::Repair { tool, material } => {
                let (t, _) = self.look(tool, vanilla, blocks).ok_or_else(|| format!("재료 `{tool}` 를 이 세계에서 못 찾았다"))?;
                let mat = ing(self, material, 1)?;
                self.recipes.crafting.push(crate::craft::Recipe::ModRepair { tool: t, mat });
            }
        }
        Ok(())
    }

    #[inline]
    pub fn def(&self, num: u16) -> Option<&Arc<ItemDef>> {
        self.defs.get(&num)
    }
    #[inline]
    pub fn row(&self, num: u16) -> Option<&'static ItemRow> {
        self.rows.get(&num).copied()
    }
    pub fn num(&self, name: &str) -> Option<u16> {
        self.by_name.get(name).copied()
    }
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty() && self.recipes.crafting.is_empty() && self.recipes.smelting.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = (u16, &Arc<ItemDef>)> {
        let mut v: Vec<(u16, &Arc<ItemDef>)> = self.defs.iter().map(|(n, d)| (*n, d)).collect();
        v.sort_by_key(|(n, _)| *n);
        v.into_iter()
    }
}

thread_local! {
    static CUR: RefCell<Option<Arc<ItemSet>>> = const { RefCell::new(None) };
}

/// 이 스레드의 v5 아이템 묶음을 정한다 (None = v5 아이템 없음)
pub fn install(s: Option<Arc<ItemSet>>) {
    CUR.with(|c| *c.borrow_mut() = s);
}

pub fn current() -> Option<Arc<ItemSet>> {
    CUR.with(|c| c.borrow().clone())
}

#[inline]
pub fn with<R>(f: impl FnOnce(&ItemSet) -> Option<R>) -> Option<R> {
    CUR.with(|c| c.borrow().as_deref().and_then(f))
}

/// 번호의 정의 (이 스레드 묶음). 4096 밑은 바로 None
#[inline]
pub fn def(id: i32) -> Option<Arc<ItemDef>> {
    if !(super::ITEM_MIN as i32..=super::ITEM_MAX as i32).contains(&id) {
        return None;
    }
    with(|s| s.def(id as u16).cloned())
}

/// 번호의 isrv 아이템 표 줄 (block::item 의 v5 갈래)
#[inline]
pub fn row(id: i32) -> Option<&'static ItemRow> {
    if !(super::ITEM_MIN as i32..=super::ITEM_MAX as i32).contains(&id) {
        return None;
    }
    with(|s| s.row(id as u16))
}

/// 든 것이 v5 도구면 그 도구 칸 (자리표시는 None)
#[inline]
pub fn tool(id: i32) -> Option<ToolDef> {
    def(id).filter(|d| !d.missing).and_then(|d| d.tool)
}

/// 든 것이 v5 음식이면 (회복, 포만감 배율, 늘 먹음) — isrv items::food 와 같은 모양
#[inline]
pub fn food(id: i32) -> Option<(i32, f32, bool)> {
    def(id).filter(|d| !d.missing).and_then(|d| d.food).map(|f| (f.heal as i32, f.saturation, f.always))
}

/// v5 블록 캐기(block::item_tool) 의 v5 도구 갈래: (도구 종류, 힘, 등급). 칼은 정품 item_tool 처럼 1.5
pub fn block_tool(id: i32) -> Option<(super::block::Tool, f32, i8)> {
    let t = tool(id)?;
    let f = if t.kind == ToolKind::Sword { 1.5 } else { t.speed };
    Some((t.kind.block_tool(), f, t.level as i8))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::dig::table;

    #[test]
    fn 정의_읽기와_기본값() {
        let d = ItemDef::parse("ex", r#"{"name":"pick","tool":{"kind":"pickaxe","level":2,"speed":7,"damage":2},"durability":300,"hooks":["use_on_block"],"display":"달 곡괭이","lore":["a"]}"#.as_bytes()).unwrap();
        assert_eq!(d.name, "ex:pick");
        assert_eq!((d.stack, d.durability), (1, 300), "도구 기본 1개 (za: this.h = 1)");
        assert_eq!(d.tool.unwrap().kind, ToolKind::Pickaxe);
        assert!(d.wants(hook::USE_ON_BLOCK) && !d.wants(hook::USE));
        assert_eq!(d.attack_bonus(), 4.0, "곡괭이 2 + 재질 2");
        let f = ItemDef::parse("ex", br#"{"name":"bun","food":{"heal":5}}"#).unwrap();
        assert_eq!((f.stack, f.food.unwrap().saturation, f.food.unwrap().always), (64, 0.6, false), "zs(int, boolean) 포만감 0.6");
        assert_eq!(f.display, "ex:bun");
        for bad in [
            r#"{"name":"x","tool":{"kind":"hammer"}}"#,
            r#"{"name":"x","tool":{"kind":"axe","level":4}}"#,
            r#"{"name":"x","food":{"heal":21}}"#,
            r#"{"name":"x","tool":{"kind":"axe"},"food":{"heal":1}}"#,
            r#"{"name":"x","stack":65}"#,
            r#"{"name":"x","hooks":["eat"]}"#,
            r#"{"name":"X"}"#,
        ] {
            assert!(ItemDef::parse("ex", bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn 정규_바이트는_값을_본다() {
        let a = ItemDef::parse("ex", br#"{"name":"x","durability":5}"#).unwrap();
        let b = ItemDef::parse("ex", br#"{"durability":5,"name":"x"}"#).unwrap();
        let c = ItemDef::parse("ex", br#"{"name":"x","durability":6}"#).unwrap();
        assert_eq!(a.canon(), b.canon());
        assert_ne!(a.canon(), c.canon());
    }

    #[test]
    fn 조합법_읽기() {
        let r = RecipeDef::parse(br#"{"type":"shaped","pattern":["SSS"," T "," T "],"key":{"S":"ex:shard","T":"stick"},"result":{"item":"ex:pick"}}"#).unwrap();
        let RecipeDef::Shaped { w, h, cells, out } = &r else { panic!() };
        assert_eq!((*w, *h, cells.len()), (3, 3, 9));
        assert_eq!(cells[4].as_ref().unwrap().item, "minecraft:stick");
        assert!(cells[3].is_none());
        assert_eq!((out.item.as_str(), out.count), ("ex:pick", 1));
        for bad in [
            r#"{"type":"shaped","pattern":["SS","S"],"key":{"S":"stick"},"result":"stick"}"#,
            r#"{"type":"shaped","pattern":["SSSS"],"key":{"S":"stick"},"result":"stick"}"#,
            r#"{"type":"shapeless","ingredients":[],"result":"stick"}"#,
            r#"{"type":"smelting","input":"Bad!","result":"stick"}"#,
            r#"{"type":"brewing"}"#,
        ] {
            assert!(RecipeDef::parse(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn 해석은_정품_기본_meta() {
        let mut reg = super::super::Reg::default();
        reg.add_item_def("ex", br#"{"name":"shard"}"#).unwrap();
        reg.add_recipe(br#"{"type":"shaped","pattern":["W"],"key":{"W":"wool"},"result":"ex:shard"}"#).unwrap();
        reg.add_recipe(br#"{"type":"shapeless","ingredients":["wool","stick"],"result":{"item":"ex:shard","count":2}}"#).unwrap();
        reg.add_recipe(br#"{"type":"smelting","input":"stick","result":"ex:shard","xp":0.5}"#).unwrap();
        reg.add_recipe(br#"{"type":"smelting","input":"ex:nope","result":"stick"}"#).unwrap();
        let map: std::collections::BTreeMap<String, u16> = [("ex:shard".to_string(), 4096u16)].into();
        let van = |n: &str| match n {
            "wool" => Some((35i16, true)),
            "stick" => Some((280, false)),
            _ => None,
        };
        let s = ItemSet::from_table(map.iter(), [&reg], &van, &|_| None);
        assert_eq!(s.bad.len(), 1, "{:?}", s.bad);
        match &s.recipes.crafting[0] {
            crate::craft::Recipe::Shaped { input, out, .. } => {
                assert_eq!(input[0], Some((35, ANY)), "모양 조합의 블록 재료는 32767 (abt.a: new zx(afh, 1, 32767))");
                assert_eq!(out.id, 4096);
            }
            _ => panic!(),
        }
        match &s.recipes.crafting[1] {
            crate::craft::Recipe::Shapeless { input, out } => {
                assert_eq!(input, &vec![(35, 0), (280, 0)], "모양 없는 조합은 블록도 0 (abt.b: new zx(afh))");
                assert_eq!(out.count, 2);
            }
            _ => panic!(),
        }
        assert_eq!(s.recipes.smelting[0].input, (280, ANY), "화로는 늘 32767 (abo.a(zw, zx, float))");
        assert_eq!(s.row(4096).unwrap().stack, 64);
    }

    /// 정품 도구 덤프와 비트 같음: 정품 재질로 만든 v5 도구는 그 정품 도구와 모든 블록에서 같은 값 (금은 등급 0·힘 12)
    #[test]
    fn 도구는_정품_도구와_같다() {
        let mats: [(u8, f32, usize); 5] = [(0, 2.0, 0), (1, 4.0, 1), (2, 6.0, 2), (3, 8.0, 3), (0, 12.0, 4)];
        let ids: [(ToolKind, [u16; 5]); 4] = [
            (ToolKind::Pickaxe, [270, 274, 257, 278, 285]),
            (ToolKind::Axe, [271, 275, 258, 279, 286]),
            (ToolKind::Shovel, [269, 273, 256, 277, 284]),
            (ToolKind::Sword, [268, 272, 267, 276, 283]),
        ];
        let mut n = 0;
        for (kind, v) in ids {
            for (level, speed, k) in mats {
                let t = ToolDef { kind, level, speed, damage: 0.0 };
                for block in 0u16..256 {
                    let want = dump(table::TOOL, v[k], block);
                    assert_eq!(vanilla_block(&t, block, table::TOOL), want, "{kind:?} 등급 {level} 힘 {speed} 블록 {block}");
                    n += 1;
                }
            }
        }
        assert_eq!(n, 4 * 5 * 256);
    }
}
