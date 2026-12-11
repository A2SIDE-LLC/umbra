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
/// 툴팁 줄 최대. ---- rtmgaps ---- 8 → 32 (RTM ItemTrain.addInformation 은 모델 이름 + 사용법 8줄 = 9줄 이상). 정규 바이트의 줄 수 칸은 예전부터 u8
pub const MAX_LORE: usize = 32;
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
    /// ---- eng3 ---- 이 아이템이 결과인 조합이 맞을 때 (정품 xq/xy.a(og) onCraftMatrixChanged → 결과 칸, Forge IRecipe.getCraftingResult·
    /// 1.20 CustomRecipe.assemble 자리). 재료는 훅 안에서 `mc_srv_item.craft_slot`·`craft_nbt`. eid = 플레이어, x = 조합칸 너비(2·3),
    /// y = 결과 개수, damage = 조합법의 결과 손상값. 돌려준 값: 0 = 그대로 · n > 0 = 결과 손상값 n − 1 · 음수 = 결과 없음
    pub const CRAFT: i32 = 5;
    pub const NAMES: [(&str, i32); 5] = [("use", USE), ("hit_entity", HIT_ENTITY), ("use_on_block", USE_ON_BLOCK), ("using", USING), ("craft", CRAFT)];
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
    /// ---- eng4 ---- zw.k() getHasSubtypes (정의 `"subtypes": true`) — 손상값이 「종류」라 손상값 다르면 한 칸에 안 합친다
    /// (xi.a(zx,int,int,boolean) mergeItemStack·zx.b(zx,zx) 비교) · 닳지 않는다 (zw.m isDamageable = maxDamage > 0 && !hasSubtypes)
    pub subtypes: bool,
    /// ---- itemvar ---- 종류(손상값)별 보이는 이름 (정의 `"variants":[{"damage":3,"display":"애자"},…]`, `subtypes:true` 일 때만).
    /// 원본 포지 모드의 getUnlocalizedName(ItemStack)·getSubItems 자리 — 클라 이름은 팩 `item.<모드>:<이름>.<damage>.name` → 여기 display → 아이템 display,
    /// 크리에이티브 탭에 이름만 적으면 이 순서대로 칸이 펼쳐진다. display 가 빈 글이면 「이름 없음」(아이템 display 로 폴백).
    /// 비었으면 정규 바이트가 예전 그대로
    pub variants: Vec<(u16, String)>,
    /// ---- rtmgaps ---- 이름 번역 열쇠의 이름 부분 (정의 `"lang":"installedObject"`) — 원본 포지 모드의 setUnlocalizedName 자리.
    /// 등록 이름 규칙([a-z0-9_./])에 안 맞는 원본 열쇠(`item.rtm:installedObject.3.name`)를 팩 lang 에서 찾게 한다.
    /// `:` 가 있으면 이름공간까지 통째로(`rtm:installedObject` → `item.rtm:installedObject…`), 없으면 `item.<모드id>:<lang>…`. None 이면 정규 바이트 예전 그대로
    pub lang: Option<String>,
    /// ---- rtmgaps ---- 마법 부여 없이 반짝임 (정의 `"glint": true` — 원본 Item.hasEffect 를 늘 true 로 재정의한 자리). false 면 정규 바이트 예전 그대로
    pub glint: bool,
    /// ---- rtmgaps ---- 종류별 반짝임·고정 설명 줄 (variants 원소의 `glint`·`lore`). 둘 다 없는 종류는 안 들어간다 (비었으면 정규 바이트 예전 그대로)
    pub variant_info: Vec<VariantInfo>,
    /// ---- rtmgaps2 ---- 종류별 이름 번역 열쇠 (variants 원소 `"lang":"rtm:mirror.plate"` 또는 `["rtm:bullet.0","ammo"]`).
    /// 원소마다 팩 `item.<원소>.name` 을 찾아 이어 붙인 뒤 앞뒤 공백을 뺀다 (원본 ItemAmmunition.getItemStackDisplayName `(s1 + s2).trim()`).
    /// 정의 `lang` 과 달리 모드 id 를 끼우지 않는 **통째 열쇠**다. 비었으면 정규 바이트 예전 그대로
    pub variant_lang: Vec<(u16, Vec<String>)>,
    /// ---- rtmgaps2 ---- 스택에 NBT `EkInfo` 가 없을 때만 나오는 설명 줄 (정의 `"info":[…]`) — subtypes 가 아니어도 된다.
    /// 원본 ItemWithModel.addInformation 의 기본 모델 이름 줄 자리 (itemSignal·itemWire·itemLargeRail). 종류 `lore` 가 있는 종류는 그것이 먼저(그때는 안 나옴).
    /// 비었으면 정규 바이트 예전 그대로
    pub info: Vec<String>,
}

/// ---- rtmgaps ---- 종류 하나의 반짝임·설명 줄 (variants 원소 `{"damage":3,"glint":true,"lore":["…"]}`)
#[derive(Clone, Debug, PartialEq, Default)]
pub struct VariantInfo {
    pub damage: u16,
    pub glint: bool,
    /// 아이템 정의 `lore` 앞에 나오는 줄 (원본 ItemWithModel.addInformation 의 기본 모델 이름 줄 자리). 회색
    pub lore: Vec<String>,
}

/// ---- rtmgaps ---- 정의 `lang` 이 쓸 수 있는 글자: 원본 포지 unlocalizedName 에 흔한 대소문자·숫자·`_.:-` (1..64)
pub fn valid_lang(n: &str) -> bool {
    !n.is_empty() && n.len() <= 64 && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-')) && n.matches(':').count() <= 1 && !n.starts_with(':') && !n.ends_with(':')
}

/// ---- rtmgaps ---- 스택 NBT 의 엔진 깃발 (v5 모드 아이템만 본다 — 정품·다른 서버 아이템 동작은 그대로)
pub mod nbt_key {
    /// 바이트(또는 아무 숫자) ≠ 0 → 반짝임 (원본 hasEffect(ItemStack) 를 NBT 상태로 정하는 모드 — RTM 오프셋·마커 높이)
    pub const GLINT: &str = "EkGlint";
    /// 문자열 목록 → 그 스택만의 설명 줄 (원본 addInformation 의 스택별 줄 — 모델 이름 등). 있으면 종류별 `lore` 대신 그 자리에
    pub const INFO: &str = "EkInfo";
    /// EkInfo 줄 수 최대 (넘는 줄은 안 그림)
    pub const INFO_MAX: usize = 32;
}
/// ---- rtmgaps2 ---- 종류 이름 열쇠 하나가 이어 붙일 수 있는 열쇠 수 (원본 ItemAmmunition 은 2)
pub const MAX_VARIANT_LANG: usize = 4;

/// ---- rtmgaps2 ---- 설명 줄(정의 `lore`·`info`·종류 `lore`·NBT `EkInfo`) 안의 번역 표시 `{@열쇠}`·`{@열쇠|인자|인자…}` 를 푼다.
/// 원본 StatCollector.translateToLocal / translateToLocalFormatted 자리:
/// - `lang(열쇠)` 가 None 이면 열쇠 글자 그대로 (StatCollector 가 못 찾은 열쇠를 그대로 돌려주는 것과 같음)
/// - 인자는 Java String.format 의 `%s`·`%d`(차례대로)·`%1$s`·`%2$d`(번호)·`%%` 자리에 글자 그대로 들어간다. 인자가 모자라면 그 자리는 그대로 둔다
/// - 열쇠 글자는 [A-Za-z0-9_.:-] 1..128. 틀린 꼴(닫는 `}` 없음·빈 열쇠·다른 글자)은 손대지 않고 글자 그대로
/// - 인자 안에는 `|`·`}` 를 못 쓴다 (겹친 `{@…}` 도 안 푼다)
pub fn tr_line(line: &str, lang: &dyn Fn(&str) -> Option<String>) -> String {
    if !line.contains("{@") {
        return line.to_string();
    }
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find("{@") {
        out.push_str(&rest[..at]);
        let body = &rest[at + 2..];
        let Some(end) = body.find('}') else {
            out.push_str(&rest[at..]);
            return out;
        };
        let mut parts = body[..end].split('|');
        let key = parts.next().unwrap_or("");
        let key_ok = !key.is_empty() && key.len() <= 128 && key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'));
        if !key_ok {
            out.push_str("{@");
            rest = body;
            continue;
        }
        let args: Vec<&str> = parts.collect();
        let fmt = lang(key).unwrap_or_else(|| key.to_string());
        out.push_str(&if args.is_empty() && !fmt.contains('%') { fmt } else { java_format(&fmt, &args) });
        rest = &body[end + 1..];
    }
    out.push_str(rest);
    out
}

/// ---- rtmgaps2 ---- String.format 의 글자 자리만 (`%s`·`%d`·`%n$s`·`%n$d`·`%%`). 다른 꼴은 그대로 둔다
fn java_format(f: &str, args: &[&str]) -> String {
    let b = f.as_bytes();
    let mut out = String::with_capacity(f.len());
    let (mut i, mut next, mut lit) = (0usize, 0usize, 0usize);
    while i < b.len() {
        if b[i] != b'%' {
            i += 1;
            continue;
        }
        out.push_str(&f[lit..i]);
        // %% → %
        if b.get(i + 1) == Some(&b'%') {
            out.push('%');
            i += 2;
            lit = i;
            continue;
        }
        // %n$s · %n$d
        let mut j = i + 1;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        let (idx, conv_at) = if j > i + 1 && b.get(j) == Some(&b'$') { (f[i + 1..j].parse::<usize>().ok().filter(|n| *n >= 1).map(|n| n - 1), j + 1) } else { (None, i + 1) };
        let positional = conv_at != i + 1;
        match b.get(conv_at) {
            Some(b's') | Some(b'd') if !positional || idx.is_some() => {
                let k = if positional { idx.unwrap() } else { next };
                match args.get(k) {
                    Some(a) => {
                        out.push_str(a);
                        if !positional {
                            next += 1;
                        }
                    }
                    None => out.push_str(&f[i..conv_at + 1]),
                }
                i = conv_at + 1;
            }
            _ => {
                out.push('%');
                i += 1;
            }
        }
        lit = i;
    }
    out.push_str(&f[lit..]);
    out
}

/// ---- itemvar ---- 아이템 하나가 낼 수 있는 종류 수
pub const MAX_VARIANTS: usize = 1024;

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

/// 설명 줄 목록 (`lore`·`variants.lore`): 문자열 0..[`MAX_LORE`] 줄, 줄마다 128 글자까지
fn parse_lore(v: Option<&serde_json::Value>, what: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    match v {
        None | Some(serde_json::Value::Null) => {}
        Some(serde_json::Value::Array(a)) => {
            if a.len() > MAX_LORE {
                return Err(format!("{what} 가 {} 줄 (최대 {MAX_LORE})", a.len()));
            }
            for x in a {
                let t = x.as_str().ok_or_else(|| format!("{what} 줄은 문자열"))?;
                if t.chars().count() > 128 {
                    return Err(format!("{what} 줄은 128 글자까지"));
                }
                out.push(t.to_string());
            }
        }
        Some(_) => return Err(format!("{what} 는 문자열 목록")),
    }
    Ok(out)
}

impl ItemDef {
    /// `mc_reg.item(이름)` 의 기본 정의: 64 개 쌓이는 평범한 아이템
    pub fn basic(full_name: &str) -> ItemDef {
        ItemDef { name: full_name.to_string(), stack: 64, durability: 0, tool: None, food: None, hooks: 0, fuel: 0, display: full_name.to_string(), lore: vec![], explicit: false, missing: false, using: None, subtypes: false, variants: vec![], lang: None, glint: false, variant_info: vec![], variant_lang: vec![], info: vec![] }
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
        // ---- eng4 ---- 하위 종류 (zw.a(boolean) setHasSubtypes)
        d.subtypes = match v.get("subtypes") {
            None | Some(serde_json::Value::Null) => false,
            Some(x) => x.as_bool().ok_or("subtypes 는 true/false")?,
        };
        d.stack = int(&v, "stack", 1, 64, if d.tool.is_some() { 1 } else { 64 })? as u8;
        d.durability = int(&v, "durability", 0, 32767, 0)? as u16;
        d.fuel = int(&v, "fuel", 0, 32767, 0)? as u16;
        d.hooks = match v.get("hooks") {
            None | Some(serde_json::Value::Null) => 0,
            Some(serde_json::Value::Array(a)) => {
                let mut bits = 0u8;
                for x in a {
                    let n = x.as_str().ok_or("hooks 는 이름 목록")?;
                    let (_, ev) = hook::NAMES.iter().find(|(k, _)| *k == n).ok_or_else(|| format!("item hook `{n}` 를 모른다 (use·hit_entity·use_on_block·using·craft)"))?;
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
        // ---- rtmgaps ---- 원본 lang 열쇠 이름 · 반짝임
        match v.get("lang") {
            None | Some(serde_json::Value::Null) => {}
            Some(x) => {
                let t = x.as_str().ok_or("lang 은 문자열")?;
                if !valid_lang(t) {
                    return Err(format!("lang `{t}` 은 [A-Za-z0-9_.-] 1..64 글자 (이름공간 `:` 하나까지)"));
                }
                d.lang = Some(t.to_string());
            }
        }
        d.glint = match v.get("glint") {
            None | Some(serde_json::Value::Null) => false,
            Some(x) => x.as_bool().ok_or("glint 는 true/false")?,
        };
        // ---- itemvar ---- 종류별 이름
        match v.get("variants") {
            None | Some(serde_json::Value::Null) => {}
            Some(serde_json::Value::Array(a)) => {
                if !d.subtypes {
                    return Err("variants 는 subtypes:true 인 아이템만 쓸 수 있다".into());
                }
                if a.len() > MAX_VARIANTS {
                    return Err(format!("variants 가 {} 개 (최대 {MAX_VARIANTS})", a.len()));
                }
                for x in a {
                    if !x.is_object() {
                        return Err("variants 원소는 {damage, display} 객체".into());
                    }
                    let dmg = x.get("damage").ok_or("variants 원소에 `damage` 가 없다")?;
                    let dmg = dmg.as_i64().filter(|n| (0..=32767).contains(n)).ok_or("variants.damage 는 0..32767 정수")? as u16;
                    if d.variants.iter().any(|(k, _)| *k == dmg) {
                        return Err(format!("variants 에 damage {dmg} 가 두 번 있다"));
                    }
                    let disp = match x.get("display") {
                        None | Some(serde_json::Value::Null) => String::new(),
                        Some(t) => {
                            let t = t.as_str().ok_or("variants.display 는 문자열")?;
                            if t.is_empty() || t.chars().count() > 64 {
                                return Err("variants.display 는 1..64 글자".into());
                            }
                            t.to_string()
                        }
                    };
                    // ---- rtmgaps ---- 종류별 반짝임·설명 줄
                    let glint = match x.get("glint") {
                        None | Some(serde_json::Value::Null) => false,
                        Some(g) => g.as_bool().ok_or("variants.glint 는 true/false")?,
                    };
                    let lore = parse_lore(x.get("lore"), "variants.lore")?;
                    if glint || !lore.is_empty() {
                        d.variant_info.push(VariantInfo { damage: dmg, glint, lore });
                    }
                    // ---- rtmgaps2 ---- 종류 이름 통째 열쇠 (하나 또는 이어 붙일 목록)
                    let keys: Vec<String> = match x.get("lang") {
                        None | Some(serde_json::Value::Null) => vec![],
                        Some(serde_json::Value::String(t)) => vec![t.clone()],
                        Some(serde_json::Value::Array(l)) => {
                            if l.is_empty() || l.len() > MAX_VARIANT_LANG {
                                return Err(format!("variants.lang 목록은 1..{MAX_VARIANT_LANG} 개"));
                            }
                            l.iter().map(|k| k.as_str().map(str::to_string).ok_or("variants.lang 목록은 문자열")).collect::<Result<_, _>>()?
                        }
                        Some(_) => return Err("variants.lang 은 문자열이나 문자열 목록".into()),
                    };
                    if let Some(bad) = keys.iter().find(|k| !valid_lang(k)) {
                        return Err(format!("variants.lang `{bad}` 은 [A-Za-z0-9_.-] 1..64 글자 (이름공간 `:` 하나까지)"));
                    }
                    if !keys.is_empty() {
                        d.variant_lang.push((dmg, keys));
                    }
                    d.variants.push((dmg, disp));
                }
            }
            Some(_) => return Err("variants 는 {damage, display} 목록".into()),
        }
        d.lore = parse_lore(v.get("lore"), "lore")?;
        // ---- rtmgaps2 ---- EkInfo 가 없을 때만 나오는 줄 (subtypes 아니어도)
        d.info = parse_lore(v.get("info"), "info")?;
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
        // ---- eng4 ---- 하위 종류는 true 일 때만 (false 면 예전 바이트 그대로)
        if self.subtypes {
            o.extend(b"subtypes-v1");
        }
        // ---- itemvar ---- 종류별 이름은 있을 때만 (없으면 예전 바이트 그대로 — 기존 모드 등록 해시 불변)
        if !self.variants.is_empty() {
            o.extend(b"variants-v1");
            o.extend((self.variants.len() as u16).to_be_bytes());
            for (k, n) in &self.variants {
                o.extend(k.to_be_bytes());
                s(&mut o, n);
            }
        }
        // ---- rtmgaps ---- 세 칸 모두 있을 때만 (없으면 예전 바이트 그대로)
        if let Some(l) = &self.lang {
            o.extend(b"lang-v1");
            s(&mut o, l);
        }
        if self.glint {
            o.extend(b"glint-v1");
        }
        if !self.variant_info.is_empty() {
            o.extend(b"vinfo-v1");
            o.extend((self.variant_info.len() as u16).to_be_bytes());
            for x in &self.variant_info {
                o.extend(x.damage.to_be_bytes());
                o.push(x.glint as u8);
                o.push(x.lore.len() as u8);
                for l in &x.lore {
                    s(&mut o, l);
                }
            }
        }
        // ---- rtmgaps2 ---- 종류 이름 열쇠·EkInfo 없을 때 줄: 있을 때만 (없으면 예전 바이트 그대로)
        if !self.variant_lang.is_empty() {
            o.extend(b"vlang-v1");
            o.extend((self.variant_lang.len() as u16).to_be_bytes());
            for (k, keys) in &self.variant_lang {
                o.extend(k.to_be_bytes());
                o.push(keys.len() as u8);
                for t in keys {
                    s(&mut o, t);
                }
            }
        }
        if !self.info.is_empty() {
            o.extend(b"info-v1");
            o.push(self.info.len() as u8);
            for l in &self.info {
                s(&mut o, l);
            }
        }
        o
    }

    /// ---- rtmgaps2 ---- 이 손상값 종류의 이름 통째 열쇠들 (subtypes 아이템만)
    pub fn variant_lang(&self, damage: i16) -> Option<&[String]> {
        if self.missing || !self.subtypes || damage < 0 {
            return None;
        }
        self.variant_lang.iter().find(|(k, _)| *k == damage as u16).map(|(_, v)| v.as_slice())
    }

    /// ---- rtmgaps2 ---- NBT `EkInfo` 가 없을 때 이름 바로 아래 줄: 이 종류의 `lore` 가 있으면 그것, 없으면 정의 `info`
    pub fn default_info(&self, damage: i16) -> &[String] {
        match self.variant_info(damage) {
            Some(v) if !v.lore.is_empty() => &v.lore,
            _ if self.missing => &[],
            _ => &self.info,
        }
    }

    /// ---- rtmgaps ---- 이 손상값 종류의 반짝임·설명 줄 (subtypes 아이템만)
    pub fn variant_info(&self, damage: i16) -> Option<&VariantInfo> {
        if self.missing || !self.subtypes || damage < 0 {
            return None;
        }
        self.variant_info.iter().find(|x| x.damage == damage as u16)
    }

    /// ---- rtmgaps ---- 정의로 정해진 반짝임 (아이템 `glint` 또는 그 종류 `glint`). NBT 깃발 [`nbt_key::GLINT`] 은 클라가 따로 본다
    pub fn glints(&self, damage: i16) -> bool {
        !self.missing && (self.glint || self.variant_info(damage).is_some_and(|x| x.glint))
    }

    /// ---- rtmgaps ---- 팩 lang 에서 찾을 열쇠의 앞부분 `<kind>.<이름공간>:<이름>` — 정의 `lang` 이 있으면 그것, 없으면 등록 이름
    pub fn lang_base(&self, kind: &str) -> Option<String> {
        let l = self.lang.as_ref()?;
        Some(if l.contains(':') { format!("{kind}.{l}") } else { format!("{kind}.{}:{l}", self.name.split(':').next().unwrap_or("")) })
    }

    /// ---- itemvar ---- 이 손상값의 종류 (variants 에 있으면 그 보이는 이름 — 빈 글이면 이름 없음)
    pub fn variant(&self, damage: i16) -> Option<&str> {
        if self.missing || damage < 0 {
            return None;
        }
        self.variants.iter().find(|(k, _)| *k == damage as u16).map(|(_, n)| n.as_str())
    }

    /// ---- eng4 ---- zw.m() isDamageable: 최대 내구 > 0 이고 하위 종류가 아님
    pub fn damageable(&self) -> bool {
        self.durability > 0 && !self.subtypes && !self.missing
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

// ------------------------------------------------------------------ ---- itemalias ---- 옛 이름 별칭 (서버만 쓴다, 등록 해시 밖)

/// `mc_reg.item_alias` JSON 최대 바이트
pub const MAX_ALIAS_JSON: usize = 1024;
/// 모드 하나의 별칭 최대
pub const MAX_ALIASES: usize = 1024;

/// `mc_reg.item_alias(json)` 한 줄: 세계·플레이어 데이터에 저장된 옛 아이템 이름 `from` 을 읽을 때 `to` 로 바꾸고 damage 를 덮는다.
/// 이름은 모두 `모드id:이름` 으로 바꿔 둔다. 등록 해시에 안 넣는다 (클라는 몰라도 된다 — 읽기만 하고 보관)
#[derive(Clone, Debug, PartialEq)]
pub struct AliasDef {
    /// 옛 이름 (이 모드 이름공간만)
    pub from: String,
    /// 새 이름 (`이름` = 이 모드, `모드id:이름`·`minecraft:이름` 도 됨)
    pub to: String,
    /// 덮을 damage. 없으면 저장된 damage 그대로
    pub damage: Option<i16>,
}

impl AliasDef {
    /// `{"from":"insulator","to":"installed_object","damage":3}`
    pub fn parse(mod_id: &str, json: &[u8]) -> Result<AliasDef, String> {
        let v: serde_json::Value = serde_json::from_slice(json).map_err(|e| format!("아이템 별칭 JSON 오류: {e}"))?;
        let o = v.as_object().ok_or("아이템 별칭은 JSON 객체여야 한다")?;
        if let Some(k) = o.keys().find(|k| !matches!(k.as_str(), "from" | "to" | "damage")) {
            return Err(format!("아이템 별칭에 모르는 칸 `{k}` (from·to·damage)"));
        }
        let from = o.get("from").and_then(|x| x.as_str()).ok_or("아이템 별칭에 `from` 이 없다")?;
        let from = match from.split_once(':') {
            None => from,
            Some((ns, l)) if ns == mod_id => l,
            Some(_) => return Err(format!("별칭 from `{from}` — 이 모드(`{mod_id}:`) 이름공간만 된다")),
        };
        if !super::valid_name(from) {
            return Err(format!("별칭 from `{from}` 이 [a-z0-9_./]{{1,64}} 가 아니다"));
        }
        let to = o.get("to").and_then(|x| x.as_str()).ok_or("아이템 별칭에 `to` 가 없다")?;
        let to = match to.split_once(':') {
            None if super::valid_name(to) => format!("{mod_id}:{to}"),
            Some((ns, l)) if !ns.is_empty() && super::valid_name(l) && ns.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') => to.to_string(),
            _ => return Err(format!("별칭 to `{to}` 가 `이름`·`모드id:이름` 이 아니다")),
        };
        let from = format!("{mod_id}:{from}");
        if from == to {
            return Err(format!("별칭 `{from}` 이 자기 자신을 가리킨다"));
        }
        let damage = match o.get("damage") {
            None | Some(serde_json::Value::Null) => None,
            Some(x) => Some(x.as_i64().filter(|d| (0..=32767).contains(d)).ok_or("별칭 damage 는 0..32767 정수")? as i16),
        };
        Ok(AliasDef { from, to, damage })
    }
}

/// 한 모드의 별칭 목록에 하나 더하기 검사 — 같은 from 두 번, 체인(to 가 다른 별칭의 from, 또는 from 이 다른 별칭의 to)은 거절
pub fn alias_conflict(list: &[AliasDef], a: &AliasDef) -> Option<String> {
    if list.iter().any(|x| x.from == a.from) {
        return Some(format!("별칭 from `{}` 을 두 번 냈다", a.from));
    }
    if list.iter().any(|x| x.from == a.to || x.to == a.from) {
        return Some(format!("별칭 `{}` → `{}` 가 다른 별칭과 사슬이 된다 (별칭은 한 단계만)", a.from, a.to));
    }
    None
}

/// 저장된 아이템을 별칭으로 바꾼 결과 (번호, damage). NBT(`tag`)는 손대지 않는다
#[inline]
pub fn apply_alias(to: (i16, Option<i16>), saved_damage: i16) -> (i16, i16) {
    (to.0, to.1.unwrap_or(saved_damage))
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
    // ---- itemalias ---- 옛 이름 → (새 번호, 덮을 damage). 저장 이름이 숫자인 옛 저장은 번호표의 옛 번호로
    aliases: HashMap<String, (i16, Option<i16>)>,
    alias_nums: HashMap<i16, (i16, Option<i16>)>,
    /// 별칭이 실제로 바꾼 수 (적재 스레드·서버 스레드 합 — 서버 틱이 주기마다 꺼내 로그 한 줄)
    pub alias_hits: std::sync::atomic::AtomicU64,
    /// 받아들인 별칭 (옛 이름, 새 이름, damage) — 로그용
    pub alias_list: Vec<(String, String, Option<i16>)>,
}

impl ItemSet {
    /// (번호, 정의) 들로 (조합법 없음)
    pub fn new(list: impl IntoIterator<Item = (u16, ItemDef)>) -> ItemSet {
        let mut s = ItemSet { defs: HashMap::new(), rows: HashMap::new(), by_name: HashMap::new(), recipes: Resolved { crafting: vec![], smelting: vec![] }, bad: vec![], aliases: HashMap::new(), alias_nums: HashMap::new(), alias_hits: Default::default(), alias_list: vec![] };
        for (num, d) in list {
            if Kind::of_num(num) != Some(Kind::Item) {
                continue;
            }
            let name: &'static str = Box::leak(d.name.clone().into_boxed_str());
            let row: &'static ItemRow = Box::leak(Box::new(ItemRow { id: num, name, stack: d.stack as i32, block: -1, max_damage: if d.subtypes { 0 } else { d.durability as i32 } })); // ---- eng4 ---- 하위 종류는 안 닳음 (zx.a(int,Random) → zw.m)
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
        let map: Vec<(&String, &u16)> = map.into_iter().collect();
        let list: Vec<(u16, ItemDef)> = map
            .iter()
            .copied()
            .filter(|(_, n)| Kind::of_num(**n) == Some(Kind::Item))
            .map(|(name, &n)| (n, live.get(name.as_str()).map(|d| (*d).clone()).unwrap_or_else(|| ItemDef::placeholder(name))))
            .collect();
        let mut s = ItemSet::new(list);
        for r in regs.clone() {
            for rd in &r.recipes {
                match s.resolve(rd, vanilla, blocks) {
                    Ok(()) => {}
                    Err(e) => s.bad.push(e),
                }
            }
        }
        // ---- itemalias ---- 모드마다 검사한 별칭을 모아 번호로. 모드끼리 사슬(to 가 다른 모드 별칭의 from)도 여기서 거절
        let froms: std::collections::HashSet<&str> = regs.clone().into_iter().flat_map(|r| r.aliases.iter().map(|a| a.from.as_str())).collect();
        for r in regs {
            for a in &r.aliases {
                if froms.contains(a.to.as_str()) {
                    s.bad.push(format!("별칭 `{}` → `{}`: to 가 다른 별칭의 from 이다 (별칭은 한 단계만)", a.from, a.to));
                    continue;
                }
                let Some((id, _)) = s.look(&a.to, vanilla, blocks) else {
                    s.bad.push(format!("별칭 `{}` → `{}`: to 를 이 세계에서 못 찾았다", a.from, a.to));
                    continue;
                };
                s.aliases.insert(a.from.clone(), (id, a.damage));
                if let Some((_, &n)) = map.iter().find(|(k, _)| **k == a.from) {
                    s.alias_nums.insert(n as i16, (id, a.damage));
                }
                s.alias_list.push((a.from.clone(), a.to.clone(), a.damage));
            }
        }
        s
    }

    /// [`alias_nbt`] 본체 (깊이 32 까지)
    fn alias_nbt_in(&self, c: &mut crate::nbt::Compound, depth: u32) -> u32 {
        use crate::nbt::Tag;
        if depth > 32 {
            return 0;
        }
        let mut n = 0;
        if c.has("Count") {
            if let Some(Tag::Str(id)) = c.get("id") {
                if let Some((to, d)) = self.aliases.get(id.as_str()).copied() {
                    if let Some(name) = self.alias_name(to) {
                        c.set("id", Tag::Str(name));
                        if let Some(d) = d {
                            c.set("Damage", Tag::Short(d));
                        }
                        self.alias_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        n += 1;
                    }
                }
            }
        }
        for (_, v) in c.0.iter_mut() {
            n += self.alias_tag_in(v, depth + 1);
        }
        n
    }

    fn alias_tag_in(&self, t: &mut crate::nbt::Tag, depth: u32) -> u32 {
        use crate::nbt::Tag;
        match t {
            Tag::Compound(c) => self.alias_nbt_in(c, depth),
            Tag::List(_, l) => l.iter_mut().map(|x| self.alias_tag_in(x, depth)).sum(),
            _ => 0,
        }
    }

    /// 별칭 to 번호의 저장 이름 (proto::Item::to_nbt 와 같은 꼴)
    fn alias_name(&self, id: i16) -> Option<String> {
        if let Some(r) = self.rows.get(&(id as u16)).filter(|_| id >= 0) {
            return Some(r.name.to_string());
        }
        crate::block::item(id as i32).map(|r| if r.name.contains(':') { r.name.to_string() } else { format!("minecraft:{}", r.name) })
    }

    /// ---- itemalias ---- 저장된 아이템 이름(`Some`) 또는 숫자 id(`None` 일 때 `num`)의 별칭. 찾으면 바꾼 수에 1 더한다
    #[inline]
    pub fn alias(&self, name: Option<&str>, num: i16) -> Option<(i16, Option<i16>)> {
        if self.aliases.is_empty() {
            return None;
        }
        let r = match name {
            Some(n) => self.aliases.get(n),
            None => self.alias_nums.get(&num),
        }
        .copied()?;
        self.alias_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Some(r)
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
        self.by_name.is_empty() && self.recipes.crafting.is_empty() && self.recipes.smelting.is_empty() && self.aliases.is_empty()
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

/// ---- itemalias ---- 이 스레드 묶음의 별칭 ([`ItemSet::alias`]). v5 없는 서버는 바로 None
#[inline]
pub fn alias(name: Option<&str>, num: i16) -> Option<(i16, Option<i16>)> {
    with(|s| s.alias(name, num))
}

/// ---- itemalias ---- 아직 해석 안 한 NBT(청크의 타일 엔티티) 안의 아이템 묶음을 제자리에서 바꾼다: `id` 문자열이 별칭 from 이고
/// `Count` 가 있는 compound 를 모두 (상자 `Items`·화로·호퍼·모드 컨테이너 칸·주크박스 `RecordItem` 등 형식을 가리지 않고 아래로 내려가며).
/// id 는 새 이름(문자열), damage 는 별칭 값으로 덮고 그 밖의 칸은 그대로. 바꾼 수를 돌려준다 (합계에도 더함)
pub fn alias_nbt(c: &mut crate::nbt::Compound) -> u32 {
    with(|s| (!s.aliases.is_empty()).then(|| s.alias_nbt_in(c, 0))).unwrap_or(0)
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

    /// ---- itemvar ---- variants: subtypes 아이템만, damage 겹침·범위·display 길이 검사, 종류 찾기
    #[test]
    fn itemvar_variants_읽기() {
        let d = ItemDef::parse("rtm", r#"{"name":"installed_object","subtypes":true,"display":"설치물","variants":[{"damage":3,"display":"애자"},{"damage":10,"display":"ATC 지상자"},{"damage":11}]}"#.as_bytes()).unwrap();
        assert_eq!(d.variants, vec![(3, "애자".to_string()), (10, "ATC 지상자".to_string()), (11, String::new())]);
        assert_eq!((d.variant(3), d.variant(10), d.variant(11), d.variant(0), d.variant(-1)), (Some("애자"), Some("ATC 지상자"), Some(""), None, None));
        assert!(!d.damageable(), "subtypes 는 안 닳음 (eng4 그대로)");
        let e = ItemDef::parse("rtm", br#"{"name":"x","subtypes":true,"variants":[]}"#).unwrap();
        assert!(e.variants.is_empty());
        for bad in [
            r#"{"name":"x","variants":[{"damage":1}]}"#,
            r#"{"name":"x","subtypes":false,"variants":[{"damage":1}]}"#,
            r#"{"name":"x","subtypes":true,"variants":[{"damage":1},{"damage":1}]}"#,
            r#"{"name":"x","subtypes":true,"variants":[{"damage":32768}]}"#,
            r#"{"name":"x","subtypes":true,"variants":[{"damage":-1}]}"#,
            r#"{"name":"x","subtypes":true,"variants":[{"display":"a"}]}"#,
            r#"{"name":"x","subtypes":true,"variants":[{"damage":1,"display":""}]}"#,
            r#"{"name":"x","subtypes":true,"variants":[{"damage":1,"display":5}]}"#,
            r#"{"name":"x","subtypes":true,"variants":[3]}"#,
            r#"{"name":"x","subtypes":true,"variants":{"3":"a"}}"#,
        ] {
            assert!(ItemDef::parse("ex", bad.as_bytes()).is_err(), "{bad}");
        }
        let many: Vec<String> = (0..=MAX_VARIANTS).map(|k| format!(r#"{{"damage":{k}}}"#)).collect();
        assert!(ItemDef::parse("ex", format!(r#"{{"name":"x","subtypes":true,"variants":[{}]}}"#, many.join(",")).as_bytes()).is_err(), "개수 상한");
        let long = "가".repeat(65);
        assert!(ItemDef::parse("ex", format!(r#"{{"name":"x","subtypes":true,"variants":[{{"damage":1,"display":"{long}"}}]}}"#).as_bytes()).is_err());
    }

    /// ---- itemvar ---- variants 를 안 쓰는 정의의 정규 바이트·등록 해시는 바뀌기 전(merge1112 5e2c6c59)과 바이트 단위로 같다.
    /// 아래 값은 바뀌기 전 코드로 잰 것 (같은 Reg 를 5e2c6c59 의 isrv 에서 hash() — 보고서 REPORT-eng-itemvar.md)
    #[test]
    fn itemvar_variants_없으면_해시_그대로() {
        let mut reg = super::super::Reg::default();
        reg.add("ex", Kind::Item, "plain").unwrap();
        reg.add_item_def("ex", br#"{"name":"shard","display":"Shard","lore":["a","b"]}"#).unwrap();
        reg.add_item_def("ex", br#"{"name":"pick","tool":{"kind":"pickaxe","level":2,"speed":7,"damage":2},"durability":300,"hooks":["use_on_block"]}"#).unwrap();
        reg.add_item_def("ex", br#"{"name":"bun","food":{"heal":5,"saturation":0.6,"always":true},"fuel":100}"#).unwrap();
        reg.add_item_def("ex", br#"{"name":"gun","using":{"action":"bow","duration":16,"needs_durability":true},"durability":30}"#).unwrap();
        reg.add_item_def("ex", br#"{"name":"obj","subtypes":true,"display":"Object"}"#).unwrap();
        reg.add_item_def("ex", br#"{"name":"obj2","subtypes":true,"variants":[]}"#).unwrap();
        reg.add_recipe(br#"{"type":"shapeless","ingredients":["ex:shard","stick"],"result":{"item":"ex:obj","meta":10}}"#).unwrap();
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        let canon: Vec<String> = reg.items.iter().map(|d| hex(&d.canon())).collect();
        let h = hex(&reg.hash());
        eprintln!("[itemvar] golden hash {h}");
        for c in &canon {
            eprintln!("[itemvar] golden canon {c}");
        }
        assert_eq!(h, GOLDEN_HASH, "기존 정의의 등록 해시가 바뀌었다");
        assert_eq!(canon.join(","), GOLDEN_CANON, "기존 정의의 정규 바이트가 바뀌었다");
        // variants 를 더하면 그 아이템 정규 바이트·해시가 바뀐다 (옛 클라는 접속 거절 — 같은 모드인지 확인값)
        let mut r2 = reg.clone();
        r2.items[5] = ItemDef::parse("ex", br#"{"name":"obj","subtypes":true,"display":"Object","variants":[{"damage":3,"display":"A"}]}"#).unwrap();
        assert_ne!(r2.hash(), reg.hash());
        let c = r2.items[5].canon();
        assert!(c.starts_with(&reg.items[5].canon()), "예전 바이트 뒤에 덧붙음");
        let mut r3 = r2.clone();
        r3.items[5].variants[0].1 = "B".into();
        assert_ne!(r3.hash(), r2.hash(), "종류 이름만 고쳐도 해시가 바뀐다 (display 와 같음)");
    }

    /// ---- rtmgaps ---- 정의 칸 `lang`·`glint`·종류 `glint`/`lore`, 설명 줄 32: 없으면 예전 바이트(위 골든 시험), 있으면 뒤에 덧붙고 해시가 바뀐다
    #[test]
    fn rtmgaps_정의_칸() {
        let base = ItemDef::parse("rtm", br#"{"name":"installed_object","subtypes":true,"variants":[{"damage":3,"display":"A"}]}"#).unwrap();
        assert!(base.lang.is_none() && !base.glint && base.variant_info.is_empty());
        let d = ItemDef::parse(
            "rtm",
            r#"{"name":"installed_object","subtypes":true,"lang":"installedObject","variants":[{"damage":3,"display":"A","glint":true,"lore":["insulator01"]},{"damage":4},{"damage":5,"lore":["m"]}]}"#.as_bytes(),
        )
        .unwrap();
        assert_eq!(d.lang.as_deref(), Some("installedObject"));
        assert_eq!(d.lang_base("item").as_deref(), Some("item.rtm:installedObject"));
        assert_eq!(d.variant_info, vec![VariantInfo { damage: 3, glint: true, lore: vec!["insulator01".into()] }, VariantInfo { damage: 5, glint: false, lore: vec!["m".into()] }]);
        assert!(d.glints(3) && !d.glints(4) && !d.glints(5) && !d.glints(-1));
        assert_eq!(d.variant_info(5).unwrap().lore, vec!["m".to_string()]);
        assert!(d.variant_info(4).is_none(), "glint·lore 둘 다 없는 종류는 안 들어간다");
        // 이름공간까지 적은 lang
        let d2 = ItemDef::parse("kaiz", br#"{"name":"x","lang":"rtm:itemTrain"}"#).unwrap();
        assert_eq!(d2.lang_base("item").as_deref(), Some("item.rtm:itemTrain"));
        assert!(ItemDef::parse("m", br#"{"name":"x","glint":true}"#).unwrap().glints(0));
        // 설명 줄: 9줄 이상 (RTM 열차 = 모델 이름 + 사용법 8) · 32 넘으면 거절
        let lore9: Vec<String> = (0..9).map(|i| format!("\"l{i}\"")).collect();
        let j = format!(r#"{{"name":"t","lore":[{}]}}"#, lore9.join(","));
        assert_eq!(ItemDef::parse("m", j.as_bytes()).unwrap().lore.len(), 9);
        let lore33: Vec<String> = (0..33).map(|i| format!("\"l{i}\"")).collect();
        let j = format!(r#"{{"name":"t","lore":[{}]}}"#, lore33.join(","));
        assert!(ItemDef::parse("m", j.as_bytes()).unwrap_err().contains("최대 32"));
        // 틀린 값
        for bad in [
            r#"{"name":"x","lang":""}"#,
            r#"{"name":"x","lang":"a b"}"#,
            r#"{"name":"x","lang":"a:b:c"}"#,
            r#"{"name":"x","lang":":a"}"#,
            r#"{"name":"x","lang":3}"#,
            r#"{"name":"x","glint":1}"#,
            r#"{"name":"x","subtypes":true,"variants":[{"damage":1,"glint":"y"}]}"#,
            r#"{"name":"x","subtypes":true,"variants":[{"damage":1,"lore":"one"}]}"#,
        ] {
            assert!(ItemDef::parse("m", bad.as_bytes()).is_err(), "{bad}");
        }
        // 정규 바이트: 칸마다 예전 바이트 뒤에 덧붙고, 하나만 바꿔도 다르다
        let c0 = base.canon();
        let with = |j: &str| ItemDef::parse("rtm", j.as_bytes()).unwrap().canon();
        let c_lang = with(r#"{"name":"installed_object","subtypes":true,"variants":[{"damage":3,"display":"A"}],"lang":"installedObject"}"#);
        let c_glint = with(r#"{"name":"installed_object","subtypes":true,"variants":[{"damage":3,"display":"A"}],"glint":true}"#);
        let c_vg = with(r#"{"name":"installed_object","subtypes":true,"variants":[{"damage":3,"display":"A","glint":true}]}"#);
        let c_vl = with(r#"{"name":"installed_object","subtypes":true,"variants":[{"damage":3,"display":"A","lore":["q"]}]}"#);
        for c in [&c_lang, &c_glint, &c_vg, &c_vl] {
            assert!(c.starts_with(&c0) && c.len() > c0.len());
        }
        let all = [&c0, &c_lang, &c_glint, &c_vg, &c_vl];
        for i in 0..all.len() {
            for k in i + 1..all.len() {
                assert_ne!(all[i], all[k], "{i} {k}");
            }
        }
    }

    /// ---- rtmgaps2 ---- 종류 통째 열쇠(`variants[].lang` 하나·목록)·`info`(subtypes 아니어도): 없으면 예전 바이트, 있으면 뒤에 덧붙고 해시가 바뀐다
    #[test]
    fn rtmgaps2_종류_열쇠와_info() {
        let d = ItemDef::parse(
            "kaiz",
            r#"{"name":"mirror","subtypes":true,"variants":[{"damage":0,"display":"거울판","lang":"rtm:mirror.plate"},{"damage":20,"lang":["rtm:mirror.block.0"]},{"damage":21}]}"#.as_bytes(),
        )
        .unwrap();
        assert_eq!(d.variant_lang(0), Some(&["rtm:mirror.plate".to_string()][..]));
        assert_eq!(d.variant_lang(20), Some(&["rtm:mirror.block.0".to_string()][..]));
        assert_eq!((d.variant_lang(21), d.variant_lang(-1)), (None, None));
        let b = ItemDef::parse("rtm", br#"{"name":"bullet","subtypes":true,"variants":[{"damage":4,"lang":["rtm:bullet.1","ammo"]},{"damage":5,"lang":["rtm:bullet.1","bullet"]}]}"#).unwrap();
        assert_eq!(b.variant_lang(4).unwrap(), &["rtm:bullet.1".to_string(), "ammo".to_string()]);
        // info: subtypes 아니어도, 종류 lore 가 있는 종류는 그것
        let sig = ItemDef::parse("rtm", br#"{"name":"item_signal","info":["SignalDefault"],"lore":["u"]}"#).unwrap();
        assert_eq!(sig.default_info(0), &["SignalDefault".to_string()]);
        let mixed = ItemDef::parse("rtm", br#"{"name":"x","subtypes":true,"info":["base"],"variants":[{"damage":1,"lore":["one"]},{"damage":2,"glint":true}]}"#).unwrap();
        assert_eq!((mixed.default_info(1), mixed.default_info(2), mixed.default_info(3)), (&["one".to_string()][..], &["base".to_string()][..], &["base".to_string()][..]));
        assert!(ItemDef::placeholder("rtm:x").default_info(0).is_empty());
        for bad in [
            r#"{"name":"x","subtypes":true,"variants":[{"damage":1,"lang":""}]}"#,
            r#"{"name":"x","subtypes":true,"variants":[{"damage":1,"lang":"a b"}]}"#,
            r#"{"name":"x","subtypes":true,"variants":[{"damage":1,"lang":[]}]}"#,
            r#"{"name":"x","subtypes":true,"variants":[{"damage":1,"lang":["a","b","c","d","e"]}]}"#,
            r#"{"name":"x","subtypes":true,"variants":[{"damage":1,"lang":[3]}]}"#,
            r#"{"name":"x","subtypes":true,"variants":[{"damage":1,"lang":{"k":"v"}}]}"#,
            r#"{"name":"x","info":"one"}"#,
            r#"{"name":"x","info":[1]}"#,
        ] {
            assert!(ItemDef::parse("m", bad.as_bytes()).is_err(), "{bad}");
        }
        let info33: Vec<String> = (0..33).map(|i| format!("\"l{i}\"")).collect();
        assert!(ItemDef::parse("m", format!(r#"{{"name":"t","info":[{}]}}"#, info33.join(",")).as_bytes()).is_err(), "info 도 32 줄까지");
        // 정규 바이트: 없으면 예전 그대로(골든 시험), 있으면 덧붙음·서로 다름
        let with = |j: &str| ItemDef::parse("rtm", j.as_bytes()).unwrap().canon();
        let c0 = with(r#"{"name":"m","subtypes":true,"variants":[{"damage":0,"display":"A"}]}"#);
        let c_vl = with(r#"{"name":"m","subtypes":true,"variants":[{"damage":0,"display":"A","lang":"rtm:mirror.plate"}]}"#);
        let c_vl2 = with(r#"{"name":"m","subtypes":true,"variants":[{"damage":0,"display":"A","lang":["rtm:mirror.plate","ammo"]}]}"#);
        let c_info = with(r#"{"name":"m","subtypes":true,"variants":[{"damage":0,"display":"A"}],"info":["i"]}"#);
        for c in [&c_vl, &c_vl2, &c_info] {
            assert!(c.starts_with(&c0) && c.len() > c0.len());
        }
        assert!(c_vl != c_vl2 && c_vl != c_info && c_vl2 != c_info);
        let p0 = with(r#"{"name":"p"}"#);
        let p_info = with(r#"{"name":"p","info":["i"]}"#);
        assert!(p_info.starts_with(&p0) && p_info.len() > p0.len(), "subtypes 아닌 아이템도 info 만 덧붙음");
    }

    /// ---- rtmgaps2 ---- 설명 줄 번역 표시 `{@열쇠|인자…}` (StatCollector.translateToLocal / translateToLocalFormatted)
    #[test]
    fn rtmgaps2_설명_줄_번역() {
        let table: std::collections::HashMap<&str, &str> = [
            ("usage.train.0", "Right click: ride"),
            ("item.marker.height", "Height"),
            ("item.ticket.remaining", "Remaining"),
            ("fmt.two", "%s → %d"),
            ("fmt.pos", "%2$s/%1$s"),
            ("fmt.pct", "100%% %s"),
            ("fmt.odd", "%x %5s %s"),
        ]
        .into();
        let lang = |k: &str| table.get(k).map(|v| v.to_string());
        let t = |l: &str| tr_line(l, &lang);
        assert_eq!(t("plain §7text"), "plain §7text");
        assert_eq!(t("{@usage.train.0}"), "Right click: ride");
        assert_eq!(t("§7{@item.marker.height}: 3"), "§7Height: 3", "원본 ItemBlockMarker: 회색 + 번역 + \": N\"");
        assert_eq!(t("{@item.ticket.remaining}:{@missing.key}"), "Remaining:missing.key", "못 찾으면 열쇠 그대로 (StatCollector)");
        assert_eq!(t("{@fmt.two|a|7}"), "a → 7");
        assert_eq!(t("{@fmt.pos|x|y}"), "y/x", "번호 자리");
        assert_eq!(t("{@fmt.pct|z}"), "100% z");
        assert_eq!(t("{@fmt.two|only}"), "only → %d", "인자가 모자라면 자리 그대로");
        assert_eq!(t("{@fmt.odd|q}"), "%x %5s q", "모르는 꼴은 그대로");
        assert_eq!(t("{@usage.train.0|extra}"), "Right click: ride", "% 없는 글에 인자는 무시");
        // 틀린 꼴은 글자 그대로
        assert_eq!(t("{@}"), "{@}");
        assert_eq!(t("{@a b}"), "{@a b}");
        assert_eq!(t("{@usage.train.0"), "{@usage.train.0");
        assert_eq!(t("{@ {@usage.train.0}"), "{@ Right click: ride");
        assert_eq!(t("a{b}c {@item.marker.height}{@item.marker.height}"), "a{b}c HeightHeight");
        assert_eq!(t("한글 {@item.marker.height} 끝"), "한글 Height 끝");
    }

    const GOLDEN_HASH: &str = "3fb0ce475fada492f079d30fd9adc82c65463d24efd986f912359731b570a2b0";
    const GOLDEN_CANON: &str = "000865783a706c61696e4000000000000000000865783a706c61696e00,000865783a736861726440000000000000000005536861726402000161000162,000765783a7069636b01012c010240e000004000000000080000000765783a7069636b00,000665783a62756e4000000001053f19999a01000064000665783a62756e00,000665783a67756e40001e0000000000000665783a67756e007573696e672d7638040000001001,000665783a6f626a400000000000000000064f626a6563740073756274797065732d7631,000765783a6f626a324000000000000000000765783a6f626a320073756274797065732d7631";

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

    // ---- itemalias ----
    #[test]
    fn itemalias_json_검사() {
        let a = AliasDef::parse("rtm", br#"{"from":"insulator","to":"installed_object","damage":3}"#).unwrap();
        assert_eq!(a, AliasDef { from: "rtm:insulator".into(), to: "rtm:installed_object".into(), damage: Some(3) });
        let a = AliasDef::parse("rtm", br#"{"from":"rtm:old","to":"other:new"}"#).unwrap();
        assert_eq!((a.from.as_str(), a.to.as_str(), a.damage), ("rtm:old", "other:new", None), "모드id: 붙은 from·다른 모드 to, damage 없으면 그대로");
        assert_eq!(AliasDef::parse("rtm", br#"{"from":"x","to":"minecraft:stick","damage":0}"#).unwrap().to, "minecraft:stick");
        for bad in [
            r#"{"from":"other:insulator","to":"installed_object"}"#,
            r#"{"from":"insulator","to":"insulator"}"#,
            r#"{"from":"rtm:insulator","to":"rtm:insulator"}"#,
            r#"{"from":"insulator","to":"installed_object","damage":-1}"#,
            r#"{"from":"insulator","to":"installed_object","damage":32768}"#,
            r#"{"from":"insulator","to":"installed_object","damage":"3"}"#,
            r#"{"from":"Insulator","to":"installed_object"}"#,
            r#"{"from":"insulator","to":"Bad Name"}"#,
            r#"{"from":"insulator","to":":x"}"#,
            r#"{"from":"insulator"}"#,
            r#"{"to":"installed_object"}"#,
            r#"{"from":"insulator","to":"installed_object","meta":3}"#,
            r#"["insulator","installed_object"]"#,
            r#"not json"#,
        ] {
            assert!(AliasDef::parse("rtm", bad.as_bytes()).is_err(), "{bad}");
        }
        // 한 모드 안: 같은 from 두 번·사슬 거절, 등록 해시에는 안 들어간다
        let mut reg = super::super::Reg::default();
        reg.add_item_def("rtm", br#"{"name":"installed_object","subtypes":true}"#).unwrap();
        let h0 = reg.hash();
        assert_eq!(reg.add_item_alias("rtm", br#"{"from":"insulator","to":"installed_object","damage":3}"#), Ok(0));
        assert!(reg.add_item_alias("rtm", br#"{"from":"insulator","to":"installed_object","damage":4}"#).is_err(), "같은 from 두 번");
        assert!(reg.add_item_alias("rtm", br#"{"from":"older","to":"insulator"}"#).is_err(), "사슬: to 가 다른 별칭의 from");
        assert!(reg.add_item_alias("rtm", br#"{"from":"installed_object","to":"x"}"#).is_err(), "사슬: from 이 다른 별칭의 to");
        assert_eq!(reg.add_item_alias("rtm", br#"{"from":"atc","to":"installed_object","damage":10}"#), Ok(1));
        assert_eq!(reg.aliases.len(), 2);
        assert_eq!(reg.hash(), h0, "별칭은 등록 해시 밖 (옛 클라 호환 영향 없음)");
    }

    #[test]
    fn itemalias_바꾸기_이름_damage_nbt() {
        let mut reg = super::super::Reg::default();
        reg.add_item_def("ex", br#"{"name":"obj","subtypes":true}"#).unwrap();
        reg.add_item_def("ex", br#"{"name":"old"}"#).unwrap(); // 옛 등록이 남아 있어도 별칭이 이긴다
        reg.add_item_alias("ex", br#"{"from":"old","to":"obj","damage":3}"#).unwrap();
        reg.add_item_alias("ex", br#"{"from":"gone","to":"obj"}"#).unwrap(); // 등록은 빠지고 번호표에만 남은 옛 이름, damage 그대로
        reg.add_item_alias("ex", br#"{"from":"van","to":"minecraft:stick","damage":0}"#).unwrap();
        reg.add_item_alias("ex", br#"{"from":"nowhere","to":"ex:missing"}"#).unwrap(); // to 를 못 찾음 → 버림
        let mut other = super::super::Reg::default();
        other.add_item_alias("zz", br#"{"from":"a","to":"ex:old"}"#).unwrap(); // 모드끼리 사슬 → 버림
        let map: std::collections::BTreeMap<String, u16> =
            [("ex:obj".to_string(), 4096u16), ("ex:old".to_string(), 4097), ("ex:gone".to_string(), 4098)].into();
        let van = |n: &str| (n == "stick").then_some((280i16, false));
        let s = ItemSet::from_table(map.iter(), [&reg, &other], &van, &|_| None);
        assert_eq!(s.bad.len(), 2, "{:?}", s.bad);
        assert!(s.bad.iter().any(|e| e.contains("ex:missing")) && s.bad.iter().any(|e| e.contains("zz:a")), "{:?}", s.bad);
        assert_eq!(s.alias(Some("ex:old"), 0), Some((4096, Some(3))));
        assert_eq!(s.alias(Some("ex:gone"), 0), Some((4096, None)));
        assert_eq!(s.alias(Some("ex:van"), 0), Some((280, Some(0))));
        assert_eq!(s.alias(None, 4097), Some((4096, Some(3))), "숫자 id 로 저장된 옛 번호도");
        assert_eq!(s.alias(Some("ex:obj"), 0), None);
        assert_eq!(s.alias(None, 4096), None);
        assert_eq!(s.alias(Some("zz:a"), 0), None);
        assert_eq!(s.alias_hits.load(std::sync::atomic::Ordering::Relaxed), 4, "실제로 바꾼 것만 센다");
        assert_eq!(apply_alias((4096, Some(3)), 7), (4096, 3));
        assert_eq!(apply_alias((4096, None), 7), (4096, 7));
        // 공용 지점 proto::Item::from_nbt: 이 스레드에 묶음을 걸면 이름·damage 가 바뀌고 Count·tag 는 그대로
        install(Some(Arc::new(s)));
        let mut c = crate::nbt::Compound::new();
        c.set("id", crate::nbt::Tag::Str("ex:old".into()));
        c.set("Count", crate::nbt::Tag::Byte(5));
        c.set("Damage", crate::nbt::Tag::Short(9));
        let mut t = crate::nbt::Compound::new();
        t.set("keep", crate::nbt::Tag::Int(42));
        c.set("tag", crate::nbt::Tag::Compound(t.clone()));
        let it = crate::proto::Item::from_nbt(&c).unwrap();
        assert_eq!((it.id, it.count, it.damage, it.tag.as_ref()), (4096, 5, 3, Some(&t)));
        c.set("id", crate::nbt::Tag::Str("ex:gone".into()));
        assert_eq!(crate::proto::Item::from_nbt(&c).map(|i| (i.id, i.damage)), Some((4096, 9)), "damage 없는 별칭은 저장값 그대로");
        c.set("id", crate::nbt::Tag::Short(4097));
        assert_eq!(crate::proto::Item::from_nbt(&c).map(|i| (i.id, i.damage)), Some((4096, 3)), "옛 숫자 저장");
        c.set("id", crate::nbt::Tag::Str("ex:obj".into()));
        assert_eq!(crate::proto::Item::from_nbt(&c).map(|i| (i.id, i.damage)), Some((4096, 9)), "별칭 아닌 이름은 그대로");
        let back = crate::proto::Item::from_nbt(&c).unwrap().to_nbt(None);
        assert_eq!(back.str("id"), "ex:obj", "저장은 새 이름");
        assert_eq!(current().unwrap().alias_hits.load(std::sync::atomic::Ordering::Relaxed), 7);
        // 해석 전 타일 NBT (청크 TileEntities): 형식을 가리지 않고 Count 있는 아이템 묶음만, 이름 문자열·damage 덮기, tag 그대로
        use crate::nbt::{Compound, Tag};
        let item = |id: &str, dmg: i16| {
            let mut c = Compound::new();
            c.set("id", Tag::Str(id.into()));
            c.set("Count", Tag::Byte(2));
            c.set("Damage", Tag::Short(dmg));
            c.set("tag", Tag::Compound(t.clone()));
            c
        };
        let mut te = Compound::new();
        te.set("id", Tag::Str("ex:old".into())); // Count 없는 묶음(타일 자신)은 안 바꾼다
        te.set("Items", Tag::List(10, vec![Tag::Compound(item("ex:old", 0)), Tag::Compound(item("ex:obj", 1)), Tag::Compound(item("ex:gone", 6))]));
        te.set("RecordItem", Tag::Compound(item("ex:van", 4)));
        assert_eq!(alias_nbt(&mut te), 3);
        assert_eq!(te.str("id"), "ex:old");
        let l: Vec<&Compound> = te.list("Items").iter().filter_map(Tag::compound).collect();
        assert_eq!((l[0].str("id"), l[0].int("Damage"), l[0].int("Count"), l[0].compound("tag")), ("ex:obj", 3, 2, Some(&t)));
        assert_eq!((l[1].str("id"), l[1].int("Damage")), ("ex:obj", 1));
        assert_eq!((l[2].str("id"), l[2].int("Damage")), ("ex:obj", 6), "damage 없는 별칭");
        assert_eq!(te.compound("RecordItem").map(|c| c.str("id")), Some("minecraft:stick"));
        assert_eq!(alias_nbt(&mut te), 0, "두 번 바꿔도 같다");
        install(None);
        assert_eq!(alias_nbt(&mut te), 0, "v5 없는 스레드");
        c.set("id", crate::nbt::Tag::Str("minecraft:stick".into()));
        assert_eq!(crate::proto::Item::from_nbt(&c).map(|i| (i.id, i.damage)), Some((280, 9)), "v5 없는 스레드는 예전 그대로");
    }
}
