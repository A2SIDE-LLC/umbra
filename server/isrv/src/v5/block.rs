//! v5 정적 블록 (mods-v5.md §4, 2단계) — 클라와 isrv 가 **같은 코드**로 읽는 블록 정의와 세계별 블록 묶음.
//!
//! - 모드는 `mc_common_init` 안에서 `mc_reg.block_def(json)` 로 정의를 낸다 (`mc_reg.block(이름)` 은 기본 정의 = 돌 같은 꽉 찬 블록).
//!   JSON 을 여기 [`BlockDef::parse`] 가 읽고, 읽은 결과의 정규 바이트([`BlockDef::canon`])가 등록 해시에 들어간다
//!   → 클라·서버가 다른 충돌·빛·단단함을 가지면 접속 때 「모드 판이 서버와 다릅니다」로 끊긴다.
//! - 충돌·모양은 데이터(AABB 목록)뿐이다. 클라 물리(src/physics)와 isrv 물리(mob/blocks.rs)가 같은 상자를 같은 순서로 넣는다.
//! - 세계별 번호 → 정의는 [`BlockSet`]. 게임 스레드마다 [`install`] 해 둔다 (isrv: 적재·서버 스레드, 클라: 게임 스레드).
//!   설치가 없으면(v5 없는 서버·세계) 모든 조회가 None — 예전 동작 그대로.
//! - 블록 아이템 id = 블록 번호 (정품 규칙). 그래서 블록 번호는 지원하는 모든 버전의 정품 아이템 id(256..=453 — 1.12.2 의 마지막 453 지식의 책,
//!   +여유 454..=511, 음반 2256..=2267)를 건너뛴다 ([`block_num_ok`]). 예전에는 1.8.9 까지(256..=431)만 건너뛰어 432.. 의 모드 블록이
//!   1.12 접속에서 후렴과·분광 화살·방패…로 보였다 — 옛 세계 번호는 table.rs 가 옮긴다 (mods-v5.md §2).

use super::Kind;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

/// 첫 v5 블록 번호 (물리 핫패스 비교용 = BLOCK_MIN)
pub const BLOCK_FIRST: u16 = super::BLOCK_MIN;

/// 상태 수 최대 (meta 4비트)
pub const MAX_STATES: usize = 16;
/// 상태 하나의 충돌 상자 최대
pub const MAX_BOXES: usize = 16;
/// 드롭 줄 최대
pub const MAX_DROPS: usize = 8;
/// `mc_reg.block_def` JSON 최대 바이트
pub const MAX_DEF_JSON: usize = 64 << 10;

/// 정품 아이템 id 범위 (블록 아이템 id = 블록 번호라서 v5 블록 번호로 쓰지 않는다).
/// 1.7.10(256..=422)·1.8.9(256..=431)·1.12.2(256..=453, 정품 aip 등록 `knowledge_book` 453 이 마지막) 를 모두 덮는다.
/// 454..=511 은 여유(모드 블록 첫 번호 = 512, 디버그 때 알아보기 쉽게). 1.13 부터는 숫자 id 가 없어 그 버전 길이 번호를 따로 옮긴다.
pub const VANILLA_ITEMS: [(u16, u16); 2] = [(256, 511), (2256, 2267)];

/// 첫 v5 블록 번호 (새 세계)
pub const FIRST_FREE: u16 = 512;

/// v5 블록 번호로 쓸 수 있나 (256..4095 중 정품 아이템 id·여유 칸이 아닌 것)
pub fn block_num_ok(n: u16) -> bool {
    (super::BLOCK_MIN..=super::BLOCK_MAX).contains(&n) && !VANILLA_ITEMS.iter().any(|(a, b)| (*a..=*b).contains(&n))
        // ---- isflat ---- 1.16.5 모드: 3072.. 은 1.16 새 블록·아이템 확장 번호 (docs/lanes/isflat.md §1)
        // ---- content1165 ---- 1.16.5 모드: 256..1024 는 클라 엔진의 1.16 새 블록 id (src/ver/v1165/newblocks.rs) — 와이어로 옮길 수 있는 것만 (v5map)
        && (!crate::flat::on() || crate::v1165::v5map::is_block(n))
}

/// ---- content1165 ---- v5 아이템 번호로 쓸 수 있나 — 1.16.5 모드에선 30000.. 이 클라 엔진의 1.16 새 아이템 자리 (v5map::ITEM_LAST)
pub fn item_num_ok(n: u16) -> bool {
    (super::ITEM_MIN..=super::ITEM_MAX).contains(&n) && (!crate::flat::on() || n <= crate::v1165::v5map::ITEM_LAST)
}

/// 도구 종류 (정품 ItemTool 갈래)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    None,
    Pickaxe,
    Axe,
    Shovel,
    Sword,
    Shears,
}

impl Tool {
    fn parse(s: &str) -> Result<Tool, String> {
        Ok(match s {
            "" | "none" => Tool::None,
            "pickaxe" => Tool::Pickaxe,
            "axe" => Tool::Axe,
            "shovel" => Tool::Shovel,
            "sword" => Tool::Sword,
            "shears" => Tool::Shears,
            o => return Err(format!("tool `{o}` 를 모른다 (pickaxe·axe·shovel·sword·shears)")),
        })
    }
}

/// 놓을 때 상태(meta) 정하기
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Place {
    /// 늘 meta 0
    #[default]
    Fixed,
    /// 플레이어가 보는 수평 방향(정품 계단 getHorizontalFacing): meta 0 남 1 서 2 북 3 동 (EnumFacing 수평 번호)
    Facing4,
    /// 위 반쪽이면 meta 1 (정품 반 블록: 아래 면을 눌렀거나 옆면 위쪽 반)
    Half,
    /// Facing4 + Half×4 (meta 0..7)
    Facing4Half,
    /// (rtmb) 블록 아이템의 damage & 15 = meta (정품 ItemBlockWithMetadata·ItemCloth — 색 블록)
    Damage,
}

impl Place {
    fn parse(s: &str) -> Result<Place, String> {
        Ok(match s {
            "" | "fixed" => Place::Fixed,
            "facing4" => Place::Facing4,
            "half" => Place::Half,
            "facing4_half" => Place::Facing4Half,
            "damage" => Place::Damage,
            o => return Err(format!("place `{o}` 를 모른다 (fixed·facing4·half·facing4_half·damage)")),
        })
    }
    /// 놓을 meta. face = 누른 면(0 아래 1 위 2 북 3 남 4 서 5 동), cursor_y = 면 위 0..1, yaw = 플레이어 yaw(도)
    pub fn meta(self, face: u8, cursor_y: f32, yaw: f32) -> u8 {
        // MathHelper.floor_double(yaw * 4 / 360 + 0.5) & 3 = 수평 번호(0 남 1 서 2 북 3 동) — 보는 방향
        let look = ((yaw as f64 * 4.0 / 360.0 + 0.5).floor() as i32 & 3) as u8;
        let top = face == 0 || (face != 1 && cursor_y > 0.5);
        match self {
            Place::Fixed => 0,
            Place::Facing4 => look,
            Place::Half => top as u8,
            Place::Facing4Half => look | (top as u8) << 2,
            // placement() 가 item damage 로 바꿔 넣는다
            Place::Damage => 0,
        }
    }
}

/// 드롭 한 줄
#[derive(Clone, Debug, PartialEq)]
pub struct Drop {
    /// `self` = 이 블록, `minecraft:이름`, `모드id:이름`
    pub item: String,
    pub min: u8,
    pub max: u8,
    pub meta: i16,
    /// 0..1 (1 = 늘)
    pub chance: f32,
}

/// 블록 정의 (등록 데이터 — 양쪽 같음)
#[derive(Clone, Debug, PartialEq)]
pub struct BlockDef {
    /// `모드id:이름`
    pub name: String,
    /// 상태 수 1..16 (meta 0..states-1)
    pub states: u8,
    /// 상태별 충돌 상자 (0..1, [x0,y0,z0,x1,y1,z1]). 비면 통과
    pub collision: Vec<Vec<[f64; 6]>>,
    /// 상태별 선택 상자 (없으면 충돌 상자들을 감싼 것, 그것도 없으면 꽉 찬 칸)
    pub outline: Vec<[f64; 6]>,
    pub hardness: f32,
    pub resistance: f32,
    pub tool: Tool,
    /// -1 = 도구 없이도 떨굼. 0 이상 = 그 도구(나무 0 돌 1 철 2 다이아 3, 금 0)가 있어야 떨굼
    pub harvest_level: i8,
    /// 빛 내기 0..15
    pub light: u8,
    /// 빛 막기 0..255 (정품 lightOpacity)
    pub opacity: u8,
    pub translucent: bool,
    /// 정품 소리 묶음 이름 (stone·wood·gravel·grass·metal·glass·cloth·sand·snow·ladder·anvil·slime)
    pub sound: String,
    pub drops: Vec<Drop>,
    pub place: Place,
    /// 바닐라 클라용 대체 블록 이름 (2단계는 자리만)
    pub fallback: String,
    /// 모드가 빠져 「없는 블록」 자리표시인가 (등록 데이터 아님 — 해시에 안 들어감)
    pub missing: bool,
    /// 3단계: 서버 훅 비트 ([`hook`]) — 이 블록에 isrv 가 부를 `mc_block_hook` 사건
    pub hooks: u16,
    /// 3단계: 정품 canProvidePower (레드스톤 가루가 붙고, 꽉 찬 칸이어도 normal cube 가 아님)
    pub power_source: bool,
    /// 3단계: 정품 hasComparatorInputOverride (비교기가 타일 엔티티 `C` 값을 읽는다)
    pub comparator: bool,
    /// 3단계: 타일 엔티티 (모드 바이트를 isrv 가 청크와 같이 저장)
    pub tile: bool,
    // ---- mods v6 컨테이너 ---- 상자식 인벤토리 (v5/inv.rs). None = 컨테이너 아님 (정규 바이트·해시 그대로)
    pub inventory: Option<Box<super::inv::InvDef>>,
    /// ---- rtmb 사다리 ---- 정품 Block.isLadder (포지 — RTM BlockIronPillar·BlockLinePole). 플레이어·몹이 사다리처럼 오른다. false 면 정규 바이트 그대로
    pub climbable: bool,
    /// ---- rtmb 파편 ---- 부수기·캐는 중 파편(EntityDiggingFX) 그림을 이 정품 블록(`minecraft:gravel` 같은 이름)의 것으로.
    /// 없으면 모드 모델 텍스처 (RTM BlockLargeRail* 는 setBlockTextureName("gravel") 이라 투명 모델이어도 자갈 파편). None 이면 정규 바이트 그대로
    pub particle: Option<String>,
    /// ---- sbwengine ---- 블록 아이템의 display 변환 (정품 1.8.9 ItemCameraTransforms 키별: rotation 도·translation 화소·scale).
    /// None 이면 정품 돌(block/block.json) 그대로 — 정규 바이트 그대로
    pub item_display: Option<Box<ItemDisplay>>,
    /// ---- engfix ---- 피스톤 반응 (정품 afh.k() getMobilityFlag / Material.getMaterialMobility: 0 보통·1 부서짐·2 못 밂).
    /// JSON `"push":"normal"|"destroy"|"block"`, 기본 normal (정품 Material 기본 = NORMAL). normal 이면 정규 바이트 그대로
    pub push: Push,
    /// ---- engfix ---- 불 성질 (정품 agv BlockFire.a(afh, int encouragement, int flammability) setFireInfo — 나무판자 5·20, TNT 15·100).
    /// JSON `"fire_spread"`(불을 북돋움 = encouragement)·`"flammability"`(타 없어짐). 둘 다 0 이면 안 탐 · 정규 바이트 그대로
    pub fire_spread: i32,
    pub flammability: i32,
    /// ---- bug26 ---- 블록 아이템 표시 이름 (JSON `"display"`, 1..64 글자 — 아이템 정의 display 와 같은 규칙).
    /// 리소스 팩 `tile.<모드id>:<이름>.name` 번역이 있으면 그것이 먼저. None 이면 등록 이름 · 정규 바이트 그대로
    pub display: Option<String>,
}

/// ---- engfix ---- 피스톤 반응 (정품 1.8 Material.getMaterialMobility 의 0·1·2 그대로)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Push {
    #[default]
    Normal = 0,
    Destroy = 1,
    Block = 2,
}

impl Push {
    pub fn parse(s: &str) -> Result<Push, String> {
        Ok(match s {
            "normal" => Push::Normal,
            "destroy" => Push::Destroy,
            "block" => Push::Block,
            _ => return Err(format!("push `{s}` 를 모른다 (normal·destroy·block)")),
        })
    }
}

/// ---- sbwengine ---- 블록 아이템 display: [`ItemDisplay::KEYS`] 순서로 키마다 (rotation, translation, scale). None 인 키는 정품 돌 것
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemDisplay(pub [Option<[[f32; 3]; 3]>; 6]);

impl ItemDisplay {
    /// 정품 1.8.9 ItemCameraTransforms.TransformType (NONE 제외) — 클라 item.rs TRANSFORM_KEYS[1..] 와 같은 순서
    pub const KEYS: [&'static str; 6] = ["thirdperson", "firstperson", "head", "gui", "ground", "fixed"];

    /// `{"gui": {"rotation": [30, 225, 0], "translation": [0, 0, 0], "scale": [0.625, 0.625, 0.625]}, …}`.
    /// 정품 ItemTransformVec3f.Deserializer 처럼 빠진 칸은 rotation 0·translation 0·scale 1, translation 은 화소(/16 해서 ±1.5 블록), scale ±4
    pub fn parse(v: &serde_json::Value) -> Result<ItemDisplay, String> {
        let o = v.as_object().ok_or("item_display 는 객체 ({\"gui\": {...}})")?;
        let mut d = ItemDisplay::default();
        for (k, t) in o {
            let i = Self::KEYS.iter().position(|x| x == k).ok_or_else(|| format!("item_display 키 `{k}` 를 모른다 ({})", Self::KEYS.join("·")))?;
            let t = t.as_object().ok_or_else(|| format!("item_display.{k} 는 객체"))?;
            let v3 = |n: &str, def: f32, lim: f32| -> Result<[f32; 3], String> {
                match t.get(n) {
                    None => Ok([def; 3]),
                    Some(a) => {
                        let a = a.as_array().filter(|a| a.len() == 3).ok_or_else(|| format!("item_display.{k}.{n} 는 숫자 셋"))?;
                        let mut r = [0f32; 3];
                        for (j, x) in a.iter().enumerate() {
                            let f = x.as_f64().filter(|f| f.is_finite()).ok_or_else(|| format!("item_display.{k}.{n} 는 숫자 셋"))? as f32;
                            r[j] = f.clamp(-lim, lim);
                        }
                        Ok(r)
                    }
                }
            };
            if let Some(x) = t.keys().find(|x| !["rotation", "translation", "scale"].contains(&x.as_str())) {
                return Err(format!("item_display.{k}.{x} 를 모른다 (rotation·translation·scale)"));
            }
            d.0[i] = Some([v3("rotation", 0.0, 360.0)?, v3("translation", 0.0, 24.0)?, v3("scale", 1.0, 4.0)?]);
        }
        Ok(d)
    }

    fn canon(&self, o: &mut Vec<u8>) {
        let mask = self.0.iter().enumerate().fold(0u8, |m, (i, t)| m | (t.is_some() as u8) << i);
        o.push(mask);
        for t in self.0.iter().flatten() {
            for x in t.iter().flatten() {
                o.extend(x.to_bits().to_be_bytes());
            }
        }
    }
}

/// 3단계 서버 훅 사건 번호 (`mc_block_hook(ev, …)`) 와 정의 JSON `hooks` 이름. 비트 = 1 << 번호
pub mod hook {
    /// afh.c(adm, cj, alz) onBlockAdded — 어떤 까닭이든 이 블록이 새로 놓임 (a = 옛 상태 raw)
    pub const ADDED: i32 = 1;
    /// afh.b(adm, cj, alz) breakBlock — 이 블록이 다른 블록으로 바뀜 (a = 새 상태 raw). 타일 엔티티는 훅 뒤에 지운다
    pub const REMOVED: i32 = 2;
    /// afh.a(adm, cj, alz, wn, cq, f, f, f) onBlockActivated — 우클릭 (a = 플레이어 eid, b = 누른 면). 1 을 돌려주면 놓기 막음
    pub const USE: i32 = 3;
    /// afh.a(adm, cj, alz, afh) onNeighborBlockChange (a = 알린 칸 블록 id, 모르면 0)
    pub const NEIGHBOR: i32 = 4;
    /// afh.b(adm, cj, alz, Random) randomTick (정품 needsRandomTick)
    pub const RANDOM_TICK: i32 = 5;
    /// afh.b(adm, cj, alz, Random) updateTick — 예약 틱 (mc_srv_block.schedule 로 건 것)
    pub const SCHEDULED_TICK: i32 = 6;
    /// afh.a(adm, cj, alz, pk) onEntityCollidedWithBlock — 엔티티 상자가 이 칸에 걸침 (a = eid)
    pub const ENTITY_INSIDE: i32 = 7;
    /// afh.a(adm, cj, alz, pr, zx) onBlockPlacedBy — 플레이어가 놓음 (a = eid, b = 누른 면)
    pub const PLACED_BY: i32 = 8;
    /// afh.a(adm, cj, alz, wn) onBlockHarvested — 플레이어가 부수기 직전 (a = eid)
    pub const HARVESTED: i32 = 9;
    /// ---- engfix ---- agv.a(adm,cj,int,Random,int) catchOnFire 가 이 블록을 태워 없앰 (정품은 TNT 에만 ake.d onBlockDestroyedByPlayer(explode=true)
    /// 를 부르는 자리). 훅 때 칸은 이미 불·공기 — 상태 = 옛 상태. 용암이 놓은 불도 이 길로 온다
    pub const CAUGHT_FIRE: i32 = 10;
    pub const NAMES: [(&str, i32); 10] = [
        ("added", ADDED),
        ("removed", REMOVED),
        ("use", USE),
        ("neighbor", NEIGHBOR),
        ("random_tick", RANDOM_TICK),
        ("scheduled_tick", SCHEDULED_TICK),
        ("entity_inside", ENTITY_INSIDE),
        ("placed_by", PLACED_BY),
        ("harvested", HARVESTED),
        ("caught_fire", CAUGHT_FIRE),
    ];
    pub const fn bit(ev: i32) -> u16 {
        1 << ev
    }
}

pub const FULL: [f64; 6] = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];

const SOUNDS: &[&str] = &["stone", "wood", "gravel", "grass", "metal", "glass", "cloth", "sand", "snow", "ladder", "anvil", "slime"];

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

fn aabb(v: &serde_json::Value) -> Result<[f64; 6], String> {
    let a = v.as_array().filter(|a| a.len() == 6).ok_or("상자는 숫자 6개 [x0,y0,z0,x1,y1,z1] 여야 한다")?;
    let mut b = [0.0; 6];
    for (i, x) in a.iter().enumerate() {
        let f = x.as_f64().ok_or("상자 값은 숫자여야 한다")?;
        // 정품 상자는 칸 밖으로 조금 나갈 수 있다(울타리 1.5). -1..2 로 묶는다
        if !f.is_finite() || !(-1.0..=2.0).contains(&f) {
            return Err(format!("상자 값 {f} 가 -1..2 밖이다"));
        }
        b[i] = f;
    }
    if !(b[0] < b[3] && b[1] < b[4] && b[2] < b[5]) {
        return Err(format!("상자 {b:?} 의 최소가 최대보다 작지 않다"));
    }
    Ok(b)
}

/// 상자 목록 하나: `[[6]…]`. `"full"` = 꽉 찬 칸, `"none"`/`[]` = 없음
fn box_list(v: &serde_json::Value) -> Result<Vec<[f64; 6]>, String> {
    match v {
        serde_json::Value::String(s) if s == "full" => Ok(vec![FULL]),
        serde_json::Value::String(s) if s == "none" => Ok(vec![]),
        serde_json::Value::Array(a) => {
            if a.len() > MAX_BOXES {
                return Err(format!("상자가 {} 개 (최대 {MAX_BOXES})", a.len()));
            }
            a.iter().map(aabb).collect()
        }
        _ => Err("충돌은 \"full\"·\"none\"·상자 목록이어야 한다".into()),
    }
}

/// 상자 목록을 감싼 상자 (비면 꽉 찬 칸)
pub fn hull(b: &[[f64; 6]]) -> [f64; 6] {
    if b.is_empty() {
        return FULL;
    }
    let mut h = b[0];
    for x in &b[1..] {
        for k in 0..3 {
            h[k] = h[k].min(x[k]);
            h[k + 3] = h[k + 3].max(x[k + 3]);
        }
    }
    h
}

impl BlockDef {
    /// `mc_reg.block(이름)` 의 기본 정의: 돌처럼 꽉 찬 블록 (단단함 1.5, 곡괭이 없어도 떨굼, 소리 stone)
    pub fn basic(full_name: &str) -> BlockDef {
        BlockDef {
            name: full_name.to_string(),
            states: 1,
            collision: vec![vec![FULL]],
            outline: vec![FULL],
            hardness: 1.5,
            resistance: 30.0,
            tool: Tool::Pickaxe,
            harvest_level: -1,
            light: 0,
            opacity: 255,
            translucent: false,
            sound: "stone".into(),
            drops: vec![Drop { item: "self".into(), min: 1, max: 1, meta: 0, chance: 1.0 }],
            place: Place::Fixed,
            fallback: "minecraft:stone".into(),
            missing: false,
            hooks: 0,
            power_source: false,
            comparator: false,
            tile: false,
            inventory: None,
            climbable: false,
            particle: None,
            item_display: None,
            push: Push::Normal,
            fire_spread: 0,
            flammability: 0,
            display: None,
        }
    }

    /// 모드가 빠진 번호의 자리표시: 꽉 찬 칸·못 부숨(데이터 보존 — 부수면 사라지므로)·빛 막음·드롭 없음
    pub fn placeholder(full_name: &str) -> BlockDef {
        BlockDef { hardness: -1.0, resistance: 6_000_000.0, tool: Tool::None, drops: vec![], missing: true, ..BlockDef::basic(full_name) }
    }

    /// `mc_reg.block_def` JSON → 정의. mod_id 는 이름 앞에 붙는다
    pub fn parse(mod_id: &str, json: &[u8]) -> Result<BlockDef, String> {
        let v: serde_json::Value = serde_json::from_slice(json).map_err(|e| format!("블록 정의 JSON 오류: {e}"))?;
        if !v.is_object() {
            return Err("블록 정의는 JSON 객체여야 한다".into());
        }
        let name = v.get("name").and_then(|x| x.as_str()).ok_or("블록 정의에 `name` 이 없다")?;
        if !super::valid_name(name) {
            return Err(format!("등록 이름 `{name}` 이 [a-z0-9_./]{{1,64}} 가 아니다"));
        }
        let mut d = BlockDef::basic(&format!("{mod_id}:{name}"));
        d.states = num(&v, "states", 1.0, MAX_STATES as f64, 1.0)? as u8;
        let n = d.states as usize;
        // collision: 목록 하나(모든 상태) 또는 {"0": 목록, …} 또는 상태별 목록의 목록 ("per_state": true 없이도 [[[6]]] 꼴이면)
        d.collision = match v.get("collision") {
            None | Some(serde_json::Value::Null) => vec![vec![FULL]; n],
            Some(serde_json::Value::Object(m)) => {
                let mut out = vec![vec![FULL]; n];
                for (k, b) in m {
                    let i: usize = k.parse().map_err(|_| format!("collision 상태 `{k}` 는 0..{} 숫자여야 한다", n - 1))?;
                    if i >= n {
                        return Err(format!("collision 상태 {i} 가 states {n} 밖이다"));
                    }
                    out[i] = box_list(b)?;
                }
                out
            }
            Some(b) => vec![box_list(b)?; n],
        };
        d.outline = match v.get("outline") {
            None | Some(serde_json::Value::Null) => d.collision.iter().map(|c| hull(c)).collect(),
            Some(serde_json::Value::Object(m)) => {
                let mut out: Vec<[f64; 6]> = d.collision.iter().map(|c| hull(c)).collect();
                for (k, b) in m {
                    let i: usize = k.parse().map_err(|_| format!("outline 상태 `{k}` 는 숫자여야 한다"))?;
                    if i >= n {
                        return Err(format!("outline 상태 {i} 가 states {n} 밖이다"));
                    }
                    out[i] = aabb(b)?;
                }
                out
            }
            Some(b) => vec![aabb(b)?; n],
        };
        let full_cube = d.collision.iter().all(|c| c.len() == 1 && c[0] == FULL);
        d.hardness = num(&v, "hardness", -1.0, 1.0e6, 1.5)? as f32;
        if d.hardness < 0.0 {
            d.hardness = -1.0;
        }
        // 정품 setHardness: resistance = max(resistance, hardness*5) 꼴 — 여기서는 안 적으면 hardness×5 (×3 은 폭발 쪽이 나눔)
        d.resistance = num(&v, "resistance", 0.0, 1.0e7, (d.hardness.max(0.0) * 5.0) as f64)? as f32;
        d.tool = Tool::parse(v.get("tool").and_then(|x| x.as_str()).unwrap_or(if v.get("tool").is_some() { "?" } else { "pickaxe" }))?;
        d.harvest_level = num(&v, "harvest_level", -1.0, 3.0, -1.0)? as i8;
        d.light = num(&v, "light", 0.0, 15.0, 0.0)? as u8;
        d.translucent = match v.get("translucent") {
            None | Some(serde_json::Value::Null) => false,
            Some(x) => x.as_bool().ok_or("`translucent` 는 true/false")?,
        };
        let opaque = full_cube && !d.translucent;
        d.opacity = num(&v, "opacity", 0.0, 255.0, if opaque { 255.0 } else { 0.0 })? as u8;
        d.sound = match v.get("sound") {
            None | Some(serde_json::Value::Null) => "stone".into(),
            Some(x) => {
                let s = x.as_str().ok_or("`sound` 는 문자열")?;
                if !SOUNDS.contains(&s) {
                    return Err(format!("sound `{s}` 를 모른다 ({})", SOUNDS.join("·")));
                }
                s.to_string()
            }
        };
        d.drops = match v.get("drops") {
            None | Some(serde_json::Value::Null) => d.drops,
            Some(serde_json::Value::Array(a)) => {
                if a.len() > MAX_DROPS {
                    return Err(format!("drops 가 {} 줄 (최대 {MAX_DROPS})", a.len()));
                }
                let mut out = Vec::new();
                for x in a {
                    let item = x.get("item").and_then(|i| i.as_str()).ok_or("drops 줄에 `item` 이 없다")?;
                    let ok = item == "self" || item.split_once(':').is_some_and(|(ns, p)| (ns == "minecraft" || super::valid_id(ns)) && !p.is_empty() && super::valid_name(p));
                    if !ok {
                        return Err(format!("drops item `{item}` 는 self·minecraft:이름·모드id:이름 이어야 한다"));
                    }
                    let (min, max) = match x.get("count") {
                        None | Some(serde_json::Value::Null) => (1, 1),
                        Some(serde_json::Value::Number(c)) => {
                            let c = c.as_u64().filter(|c| *c <= 64).ok_or("count 는 0..64")? as u8;
                            (c, c)
                        }
                        Some(serde_json::Value::Array(c)) if c.len() == 2 => {
                            let a = c[0].as_u64().filter(|c| *c <= 64).ok_or("count 는 0..64")? as u8;
                            let b = c[1].as_u64().filter(|c| *c <= 64).ok_or("count 는 0..64")? as u8;
                            if a > b {
                                return Err("count [최소, 최대] 순서가 틀렸다".into());
                            }
                            (a, b)
                        }
                        _ => return Err("count 는 숫자나 [최소, 최대]".into()),
                    };
                    let meta = num(x, "meta", 0.0, 32767.0, 0.0)? as i16;
                    let chance = num(x, "chance", 0.0, 1.0, 1.0)? as f32;
                    out.push(Drop { item: item.to_string(), min, max, meta, chance });
                }
                out
            }
            Some(_) => return Err("drops 는 목록이어야 한다".into()),
        };
        d.place = Place::parse(v.get("place").and_then(|x| x.as_str()).unwrap_or(""))?;
        if matches!(d.place, Place::Facing4) && n < 4 || matches!(d.place, Place::Half) && n < 2 || matches!(d.place, Place::Facing4Half) && n < 8 {
            return Err(format!("place 규칙에 상태 {n} 개가 모자란다"));
        }
        d.fallback = v.get("fallback").and_then(|x| x.as_str()).unwrap_or("minecraft:stone").to_string();
        // 3단계: 서버 훅·레드스톤·타일 엔티티
        d.hooks = match v.get("hooks") {
            None | Some(serde_json::Value::Null) => 0,
            Some(serde_json::Value::Array(a)) => {
                let mut bits = 0u16;
                for x in a {
                    let n = x.as_str().ok_or("hooks 는 이름 목록")?;
                    let (_, ev) = hook::NAMES.iter().find(|(k, _)| *k == n).ok_or_else(|| format!("hook `{n}` 를 모른다 ({})", hook::NAMES.iter().map(|(k, _)| *k).collect::<Vec<_>>().join("·")))?;
                    bits |= hook::bit(*ev);
                }
                bits
            }
            Some(_) => return Err("hooks 는 이름 목록이어야 한다".into()),
        };
        let flag = |k: &str| -> Result<bool, String> {
            match v.get(k) {
                None | Some(serde_json::Value::Null) => Ok(false),
                Some(x) => x.as_bool().ok_or_else(|| format!("`{k}` 는 true/false")),
            }
        };
        d.power_source = flag("power_source")?;
        d.comparator = flag("comparator")?;
        d.tile = flag("tile")?;
        // ---- rtmb 사다리 ----
        d.climbable = flag("climbable")?;
        // ---- rtmb 파편 ----
        d.particle = match v.get("particle") {
            None | Some(serde_json::Value::Null) => None,
            Some(x) => Some(x.as_str().filter(|t| t.starts_with("minecraft:")).ok_or("`particle` 은 정품 블록 이름 (minecraft:…)")?.to_string()),
        };
        // ---- sbwengine ---- 블록 아이템 display
        d.item_display = match v.get("item_display") {
            None | Some(serde_json::Value::Null) => None,
            Some(x) => Some(Box::new(ItemDisplay::parse(x)?)).filter(|d| d.0.iter().any(|t| t.is_some())),
        };
        // ---- engfix ---- 피스톤 반응
        d.push = match v.get("push") {
            None | Some(serde_json::Value::Null) => Push::Normal,
            Some(x) => Push::parse(x.as_str().ok_or("`push` 는 normal·destroy·block 문자열")?)?,
        };
        // ---- engfix ---- 불 성질
        d.fire_spread = num(&v, "fire_spread", 0.0, 300.0, 0.0)? as i32;
        d.flammability = num(&v, "flammability", 0.0, 300.0, 0.0)? as i32;
        // ---- bug26 ---- 표시 이름 (아이템 정의 display 와 같은 규칙)
        d.display = match v.get("display") {
            None | Some(serde_json::Value::Null) => None,
            Some(x) => {
                let t = x.as_str().ok_or("display 는 문자열")?;
                if t.is_empty() || t.chars().count() > 64 {
                    return Err("display 는 1..64 글자".into());
                }
                Some(t.to_string())
            }
        };
        // ---- mods v6 컨테이너 ----
        d.inventory = match v.get("inventory") {
            None | Some(serde_json::Value::Null) => None,
            Some(x) => Some(Box::new(super::inv::InvDef::parse(x)?)),
        };
        Ok(d)
    }

    /// 정규 바이트 (등록 해시에 들어간다). 같은 정의면 같은 바이트 — f64 는 비트 그대로
    pub fn canon(&self) -> Vec<u8> {
        let mut o = Vec::new();
        let s = |o: &mut Vec<u8>, t: &str| {
            o.extend((t.len() as u16).to_be_bytes());
            o.extend(t.as_bytes());
        };
        s(&mut o, &self.name);
        o.push(self.states);
        for c in &self.collision {
            o.push(c.len() as u8);
            for b in c {
                for x in b {
                    o.extend(x.to_bits().to_be_bytes());
                }
            }
        }
        for b in &self.outline {
            for x in b {
                o.extend(x.to_bits().to_be_bytes());
            }
        }
        o.extend(self.hardness.to_bits().to_be_bytes());
        o.extend(self.resistance.to_bits().to_be_bytes());
        o.push(self.tool as u8);
        o.push(self.harvest_level as u8);
        o.extend([self.light, self.opacity, self.translucent as u8]);
        s(&mut o, &self.sound);
        o.push(self.drops.len() as u8);
        for d in &self.drops {
            s(&mut o, &d.item);
            o.extend([d.min, d.max]);
            o.extend(d.meta.to_be_bytes());
            o.extend(d.chance.to_bits().to_be_bytes());
        }
        o.push(self.place as u8);
        s(&mut o, &self.fallback);
        // 3단계 칸은 하나라도 쓸 때만 붙인다 (2단계 정의의 정규 바이트·등록 해시는 그대로)
        if self.has_logic() {
            o.extend(b"logic-v3");
            o.extend(self.hooks.to_be_bytes());
            o.push(self.power_source as u8 | (self.comparator as u8) << 1 | (self.tile as u8) << 2);
        }
        // ---- mods v6 컨테이너 ---- 인벤토리가 있을 때만 (없는 블록의 정규 바이트·등록 해시는 그대로)
        if let Some(inv) = &self.inventory {
            o.extend(b"inv-v6");
            inv.canon(&mut o);
        }
        // ---- rtmb 사다리 ---- 켰을 때만 (없는 블록의 정규 바이트·등록 해시는 그대로)
        if self.climbable {
            o.extend(b"climb-v8");
        }
        // ---- rtmb 파편 ---- 있을 때만
        if let Some(p) = &self.particle {
            o.extend(b"particle-v8");
            s(&mut o, p);
        }
        // ---- sbwengine ---- 블록 아이템 display: 있을 때만
        if let Some(d) = &self.item_display {
            o.extend(b"idisp-v14");
            d.canon(&mut o);
        }
        // ---- engfix ---- 피스톤 반응: normal 이 아닐 때만 (없는 블록의 정규 바이트·등록 해시는 그대로)
        if self.push != Push::Normal {
            o.extend(b"push-v15");
            o.push(self.push as u8);
        }
        // ---- engfix ---- 불 성질: 하나라도 0 이 아닐 때만
        if self.fire_spread != 0 || self.flammability != 0 {
            o.extend(b"fire-v15");
            o.extend(self.fire_spread.to_be_bytes());
            o.extend(self.flammability.to_be_bytes());
        }
        // ---- bug26 ---- 표시 이름: 있을 때만 (없는 블록의 정규 바이트·등록 해시는 그대로)
        if let Some(t) = &self.display {
            o.extend(b"disp-v26");
            s(&mut o, t);
        }
        o
    }

    /// 3단계 칸(훅·전력·비교기·타일)을 하나라도 쓰나
    pub fn has_logic(&self) -> bool {
        self.hooks != 0 || self.power_source || self.comparator || self.tile
    }

    /// 이 사건 훅을 받나
    #[inline]
    pub fn wants(&self, ev: i32) -> bool {
        !self.missing && self.hooks & hook::bit(ev) != 0
    }

    /// 상태 meta 의 충돌 상자 (없는 meta 는 0 번 상태)
    #[inline]
    pub fn boxes(&self, meta: u8) -> &[[f64; 6]] {
        self.collision.get(meta as usize).or_else(|| self.collision.first()).map(|v| v.as_slice()).unwrap_or(&[])
    }

    pub fn outline_of(&self, meta: u8) -> [f64; 6] {
        self.outline.get(meta as usize).or_else(|| self.outline.first()).copied().unwrap_or(FULL)
    }

    /// 모든 상태가 꽉 찬 칸 하나
    pub fn full_cube(&self) -> bool {
        self.collision.iter().all(|c| c.len() == 1 && c[0] == FULL)
    }

    /// 정품 isOpaqueCube: 꽉 찬 칸이고 투명 아님
    pub fn opaque_cube(&self) -> bool {
        self.full_cube() && !self.translucent
    }

    /// meta → 정규 meta (없는 상태는 255)
    pub fn metas(&self) -> [u8; 16] {
        std::array::from_fn(|m| if m < self.states as usize { m as u8 } else { 255 })
    }
}

// ------------------------------------------------------------------ 캐기 (정품 공식 그대로, 도구 표만 데이터)

/// 정품 아이템 id → (도구 종류, 재질 힘, 캐기 등급). ToolMaterial: 나무 2/0 · 돌 4/1 · 철 6/2 · 다이아 8/3 · 금 12/0
pub fn item_tool(id: i32) -> Option<(Tool, f32, i8)> {
    let mat = |w, s, i, d, g| -> Option<(f32, i8)> {
        Some(if id == w {
            (2.0, 0)
        } else if id == s {
            (4.0, 1)
        } else if id == i {
            (6.0, 2)
        } else if id == d {
            (8.0, 3)
        } else if id == g {
            (12.0, 0)
        } else {
            return None;
        })
    };
    if let Some((e, l)) = mat(270, 274, 257, 278, 285) {
        return Some((Tool::Pickaxe, e, l));
    }
    if let Some((e, l)) = mat(271, 275, 258, 279, 286) {
        return Some((Tool::Axe, e, l));
    }
    if let Some((e, l)) = mat(269, 273, 256, 277, 284) {
        return Some((Tool::Shovel, e, l));
    }
    if let Some((_, l)) = mat(268, 272, 267, 276, 283) {
        return Some((Tool::Sword, 1.5, l));
    }
    if id == 359 {
        return Some((Tool::Shears, 5.0, 2));
    }
    // ---- mods v5 4단계 ---- v5 도구 (등록 데이터의 종류·힘·등급)
    super::item::block_tool(id)
}

/// zx.a(afh) getStrVsBlock + zw.b(afh) canHarvestBlock 의 v5 판: 든 것이 이 블록 도구면 재질 힘, 아니면 1.
/// 캘 수 있나 = harvest_level < 0 (도구 필요 없음) 또는 도구 종류가 같고 등급 ≥ harvest_level
pub fn strength(def: &BlockDef, held: Option<i32>) -> (f32, bool) {
    let t = held.and_then(item_tool).filter(|t| t.0 == def.tool && def.tool != Tool::None);
    let f = t.map(|t| t.1).unwrap_or(1.0);
    let harvest = def.harvest_level < 0 || t.is_some_and(|t| t.2 >= def.harvest_level);
    (f, harvest)
}

// ------------------------------------------------------------------ 세계별 묶음

/// isrv 블록 표 줄 (block::row 가 256 이상에서 돌려준다) — 새어 나가게(leak) 만들어 &'static
pub struct V5Rows {
    pub block: &'static crate::block::BlockRow,
    pub item: &'static crate::block::ItemRow,
}

/// 세계 하나의 v5 블록: 번호 → 정의. 블록 아이템은 같은 번호
pub struct BlockSet {
    defs: Vec<Option<Arc<BlockDef>>>,
    rows: Vec<Option<V5Rows>>,
    by_name: HashMap<String, u16>,
}

impl BlockSet {
    /// (번호, 정의) 들로. 블록 범위 밖 번호는 버린다
    pub fn new(list: impl IntoIterator<Item = (u16, BlockDef)>) -> BlockSet {
        let n = (super::BLOCK_MAX - super::BLOCK_MIN + 1) as usize;
        let mut s = BlockSet { defs: vec![None; n], rows: (0..n).map(|_| None).collect(), by_name: HashMap::new() };
        for (num, d) in list {
            if Kind::of_num(num) != Some(Kind::Block) {
                continue;
            }
            let i = (num - super::BLOCK_MIN) as usize;
            let name: &'static str = Box::leak(d.name.clone().into_boxed_str());
            let block = Box::leak(Box::new(crate::block::BlockRow {
                name,
                light: d.light,
                opacity: d.opacity,
                hardness: d.hardness,
                opaque_cube: d.opaque_cube(),
                solid: d.collision.iter().any(|c| !c.is_empty()),
                liquid: false,
                blocks_move: d.collision.iter().any(|c| !c.is_empty()),
                metas: d.metas(),
                known: true,
            }));
            let item = Box::leak(Box::new(crate::block::ItemRow { id: num, name, stack: 64, block: num as i32, max_damage: 0 }));
            s.rows[i] = Some(V5Rows { block, item });
            s.by_name.insert(d.name.clone(), num);
            s.defs[i] = Some(Arc::new(d));
        }
        s
    }

    /// 번호표(이름→번호)와 등록 결과들로: 살아 있는 등록은 그 정의, 표에만 있는 블록 이름은 자리표시
    pub fn from_table<'a>(map: impl IntoIterator<Item = (&'a String, &'a u16)>, regs: impl IntoIterator<Item = &'a super::Reg>) -> BlockSet {
        let mut live: HashMap<&str, &BlockDef> = HashMap::new();
        for r in regs {
            for d in &r.blocks {
                live.insert(d.name.as_str(), d);
            }
        }
        let list: Vec<(u16, BlockDef)> = map
            .into_iter()
            .filter(|(_, n)| Kind::of_num(**n) == Some(Kind::Block))
            .map(|(name, &n)| (n, live.get(name.as_str()).map(|d| (*d).clone()).unwrap_or_else(|| BlockDef::placeholder(name))))
            .collect();
        BlockSet::new(list)
    }

    #[inline]
    pub fn def(&self, num: u16) -> Option<&Arc<BlockDef>> {
        self.defs.get(num.checked_sub(super::BLOCK_MIN)? as usize)?.as_ref()
    }
    #[inline]
    pub fn rows(&self, num: u16) -> Option<&V5Rows> {
        self.rows.get(num.checked_sub(super::BLOCK_MIN)? as usize)?.as_ref()
    }
    pub fn num(&self, name: &str) -> Option<u16> {
        self.by_name.get(name).copied()
    }
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = (u16, &Arc<BlockDef>)> {
        self.defs.iter().enumerate().filter_map(|(i, d)| d.as_ref().map(|d| (i as u16 + super::BLOCK_MIN, d)))
    }
}

thread_local! {
    static CUR: RefCell<Option<Arc<BlockSet>>> = const { RefCell::new(None) };
}

/// 이 스레드의 v5 블록 묶음을 정한다 (None = v5 없음)
pub fn install(s: Option<Arc<BlockSet>>) {
    CUR.with(|c| *c.borrow_mut() = s);
}

/// 이 스레드의 묶음
pub fn current() -> Option<Arc<BlockSet>> {
    CUR.with(|c| c.borrow().clone())
}

/// 이 스레드의 묶음으로 무언가 (없으면 None)
#[inline]
pub fn with<R>(f: impl FnOnce(&BlockSet) -> Option<R>) -> Option<R> {
    CUR.with(|c| c.borrow().as_deref().and_then(f))
}

/// ---- rtmb 사다리 ---- 그 칸이 오를 수 있는 v5 블록인가 (정품 isOnLadder 의 사다리·덩굴 옆에 — 클라 physics 와 isrv mob/phys 가 같은 함수)
#[inline]
pub fn climbable(raw: u16) -> bool {
    raw >> 4 >= BLOCK_FIRST && with(|s| s.def(raw >> 4).map(|d| d.climbable && !d.missing)).unwrap_or(false)
}

/// 3단계: 울타리·벽·판유리가 옆 칸 v5 블록에 붙나 (정품 agt/akn canConnectTo 의 `material.isOpaque() && isFullCube()`,
/// aiq canPaneConnectToBlock 의 `isFullBlock()` — v5 는 셋 다 [`BlockDef::opaque_cube`]). v5 칸이 아니면 None (정품 표 그대로)
#[inline]
pub fn neighbor_full(raw: u16) -> Option<bool> {
    if raw >> 4 < BLOCK_FIRST {
        return None;
    }
    Some(with(|s| s.def(raw >> 4).map(|d| d.opaque_cube())).unwrap_or(false))
}

/// 번호의 정의 (이 스레드 묶음)
#[inline]
pub fn def(num: u16) -> Option<Arc<BlockDef>> {
    if num < super::BLOCK_MIN {
        return None;
    }
    with(|s| s.def(num).cloned())
}

/// 드롭 (afh.a harvestBlock 의 v5 판): 캘 수 없으면 없음. 줄마다 chance → 개수 min..=max. `self` 는 이 블록 아이템.
/// 이름을 못 찾은 줄은 건너뛴다. 돌려주는 값 = (아이템 id, 개수, meta)
pub fn drops(s: &BlockSet, num: u16, held: Option<i32>, mut rnd: impl FnMut() -> u64, vanilla_item: impl Fn(&str) -> Option<i16>) -> Vec<(i16, i8, i16)> {
    let Some(d) = s.def(num) else { return vec![] };
    if !strength(d, held).1 {
        return vec![];
    }
    let mut out = Vec::new();
    for dr in &d.drops {
        if dr.chance < 1.0 && ((rnd() % 1_000_000) as f32 / 1_000_000.0) >= dr.chance {
            continue;
        }
        let n = if dr.max > dr.min { dr.min + (rnd() % (dr.max - dr.min + 1) as u64) as u8 } else { dr.min };
        if n == 0 {
            continue;
        }
        let id = if dr.item == "self" {
            Some(num as i16)
        } else if let Some(p) = dr.item.strip_prefix("minecraft:") {
            vanilla_item(p)
        } else {
            s.num(&dr.item).map(|n| n as i16)
        };
        if let Some(id) = id {
            out.push((id, n as i8, dr.meta));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ---- sbwengine ---- 블록 아이템 display: 원본 SBW 탈것 조립대 (gui rotation 30·−135·0, scale 0.3). 빠진 칸은 정품 기본값,
    /// 없으면 정규 바이트 그대로, 모르는 키·숫자 아닌 것은 거절, 범위는 정품 ItemTransformVec3f 처럼 자름
    #[test]
    fn sbw_블록_아이템_display() {
        let a = BlockDef::parse("ex", br#"{"name":"t"}"#).unwrap();
        let b = BlockDef::parse("ex", br#"{"name":"t","item_display":{"gui":{"rotation":[30,-135,0],"scale":[0.3,0.3,0.3]},"ground":{"translation":[0,99,0]}}}"#).unwrap();
        assert!(a.item_display.is_none());
        let d = b.item_display.as_ref().unwrap();
        assert_eq!(d.0[3], Some([[30.0, -135.0, 0.0], [0.0; 3], [0.3; 3]]), "gui = KEYS[3]");
        assert_eq!(d.0[4], Some([[0.0; 3], [0.0, 24.0, 0.0], [1.0; 3]]), "translation 은 ±24 화소로 자름");
        assert!(d.0[0].is_none() && d.0[1].is_none());
        assert!(!a.canon().windows(9).any(|w| w == b"idisp-v14") && b.canon().windows(9).any(|w| w == b"idisp-v14"));
        assert_eq!(a.canon(), BlockDef::parse("ex", br#"{"name":"t","item_display":{}}"#).unwrap().canon(), "빈 객체 = 없음");
        assert!(BlockDef::parse("ex", br#"{"name":"t","item_display":{"inventory":{}}}"#).is_err());
        assert!(BlockDef::parse("ex", br#"{"name":"t","item_display":{"gui":{"rotate":[1,2,3]}}}"#).is_err());
        assert!(BlockDef::parse("ex", br#"{"name":"t","item_display":{"gui":{"scale":[1,2]}}}"#).is_err());
    }

    /// ---- bug26 ---- 블록 정의 display: 아이템 정의 display 와 같은 규칙(1..64 글자 문자열), 없으면 정규 바이트 그대로, 있으면 해시가 달라짐
    #[test]
    fn bug26_블록_display_이름() {
        let a = BlockDef::parse("rtm", br#"{"name":"marker_slope"}"#).unwrap();
        let b = BlockDef::parse("rtm", "{\"name\":\"marker_slope\",\"display\":\"경사 마커\"}".as_bytes()).unwrap();
        assert_eq!(a.display, None);
        assert_eq!(b.display.as_deref(), Some("경사 마커"));
        assert_eq!(a.canon(), BlockDef::parse("rtm", br#"{"name":"marker_slope","display":null}"#).unwrap().canon(), "null = 없음");
        assert!(!a.canon().windows(8).any(|w| w == b"disp-v26") && b.canon().windows(8).any(|w| w == b"disp-v26"));
        assert_ne!(a.canon(), b.canon());
        assert!(BlockDef::parse("rtm", br#"{"name":"m","display":""}"#).is_err());
        assert!(BlockDef::parse("rtm", br#"{"name":"m","display":3}"#).is_err());
        assert!(BlockDef::parse("rtm", format!("{{\"name\":\"m\",\"display\":\"{}\"}}", "가".repeat(65)).as_bytes()).is_err());
        assert!(BlockDef::parse("rtm", format!("{{\"name\":\"m\",\"display\":\"{}\"}}", "가".repeat(64)).as_bytes()).is_ok());
    }

    #[test]
    fn rtmb_사다리와_damage_놓기() {
        let a = BlockDef::parse("ex", br#"{"name":"p"}"#).unwrap();
        let b = BlockDef::parse("ex", br#"{"name":"p","climbable":true}"#).unwrap();
        let c = BlockDef::parse("ex", br#"{"name":"s","states":16,"place":"damage"}"#).unwrap();
        assert!(!a.climbable && b.climbable);
        assert!(!a.canon().windows(8).any(|w| w == b"climb-v8") && b.canon().windows(8).any(|w| w == b"climb-v8"));
        assert!(matches!(c.place, Place::Damage));
        assert_ne!(c.canon(), BlockDef::parse("ex", br#"{"name":"s","states":16}"#).unwrap().canon());
        assert!(BlockDef::parse("ex", br#"{"name":"s","place":"colour"}"#).is_err());
    }

    #[test]
    fn 정의_읽기와_기본값() {
        let d = BlockDef::parse("ex", br#"{"name":"slab","states":8,"collision":{"0":[[0,0,0,1,0.5,1]],"4":[[0,0.5,0,1,1,1]]},"hardness":2,"tool":"pickaxe","harvest_level":1,"place":"facing4_half","sound":"wood"}"#).unwrap();
        assert_eq!(d.name, "ex:slab");
        assert_eq!(d.states, 8);
        assert_eq!(d.boxes(0), &[[0.0, 0.0, 0.0, 1.0, 0.5, 1.0]]);
        assert_eq!(d.boxes(1), &[FULL]);
        assert_eq!(d.boxes(4), &[[0.0, 0.5, 0.0, 1.0, 1.0, 1.0]]);
        assert_eq!(d.outline_of(0), [0.0, 0.0, 0.0, 1.0, 0.5, 1.0]);
        assert_eq!(d.opacity, 0, "꽉 차지 않은 블록은 빛을 안 막는다(기본)");
        assert_eq!(d.resistance, 10.0);
        assert_eq!(d.metas()[7], 7);
        assert_eq!(d.metas()[8], 255);
        let b = BlockDef::parse("ex", br#"{"name":"lamp","light":15}"#).unwrap();
        assert_eq!((b.light, b.opacity, b.full_cube()), (15, 255, true));
        for bad in [
            r#"{"name":"x","states":17}"#,
            r#"{"name":"X"}"#,
            r#"{"name":"x","collision":[[0,0,0,1,1]]}"#,
            r#"{"name":"x","collision":[[1,0,0,0,1,1]]}"#,
            r#"{"name":"x","tool":"hammer"}"#,
            r#"{"name":"x","light":16}"#,
            r#"{"name":"x","sound":"boom"}"#,
            r#"{"name":"x","place":"facing4"}"#,
            r#"{"name":"x","drops":[{"item":"Bad"}]}"#,
        ] {
            assert!(BlockDef::parse("ex", bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn 정규_바이트는_값을_본다() {
        let a = BlockDef::parse("ex", br#"{"name":"x","hardness":2}"#).unwrap();
        let b = BlockDef::parse("ex", br#"{"hardness":2.0,"name":"x"}"#).unwrap();
        let c = BlockDef::parse("ex", br#"{"name":"x","hardness":2.5}"#).unwrap();
        assert_eq!(a.canon(), b.canon());
        assert_ne!(a.canon(), c.canon());
    }

    #[test]
    fn 번호는_정품_아이템을_피한다() {
        assert!(!block_num_ok(256) && !block_num_ok(431) && !block_num_ok(432) && !block_num_ok(453) && !block_num_ok(511) && block_num_ok(FIRST_FREE));
        assert!(!block_num_ok(2256) && !block_num_ok(2267) && block_num_ok(2268) && block_num_ok(4095) && !block_num_ok(4096));
    }

    #[test]
    fn 도구와_캐기() {
        let d = BlockDef::parse("ex", br#"{"name":"ore","hardness":3,"tool":"pickaxe","harvest_level":2}"#).unwrap();
        assert_eq!(strength(&d, None), (1.0, false));
        assert_eq!(strength(&d, Some(274)), (4.0, false), "돌 곡괭이는 등급 1");
        assert_eq!(strength(&d, Some(257)), (6.0, true));
        assert_eq!(strength(&d, Some(271)), (1.0, false), "도끼는 곡괭이 블록에 힘 없음");
        let free = BlockDef::parse("ex", br#"{"name":"dirt2","tool":"shovel"}"#).unwrap();
        assert_eq!(strength(&free, None), (1.0, true));
        assert_eq!(strength(&free, Some(277)), (8.0, true));
    }

    #[test]
    fn 놓기_규칙() {
        // yaw 0 = 남쪽을 봄 → 0, 90 서 → 1, 180 북 → 2, 270 동 → 3
        assert_eq!(Place::Facing4.meta(1, 0.0, 0.0), 0);
        assert_eq!(Place::Facing4.meta(1, 0.0, 90.0), 1);
        assert_eq!(Place::Facing4.meta(1, 0.0, 180.0), 2);
        assert_eq!(Place::Facing4.meta(1, 0.0, -90.0), 3);
        assert_eq!(Place::Half.meta(1, 0.9, 0.0), 0, "위 면을 누르면 아래 반쪽");
        assert_eq!(Place::Half.meta(0, 0.0, 0.0), 1, "아래 면이면 위 반쪽");
        assert_eq!(Place::Half.meta(2, 0.7, 0.0), 1);
        assert_eq!(Place::Facing4Half.meta(3, 0.7, 180.0), 6);
    }

    #[test]
    fn 묶음과_드롭() {
        let ore = BlockDef::parse("ex", br#"{"name":"ore","harvest_level":1,"drops":[{"item":"minecraft:coal","count":[1,3]},{"item":"self","chance":0}]}"#).unwrap();
        let s = BlockSet::new([(432, ore), (433, BlockDef::placeholder("gone:x"))]);
        assert_eq!(s.num("ex:ore"), Some(432));
        assert!(s.def(433).unwrap().missing);
        assert_eq!(s.rows(432).unwrap().item.block, 432);
        let mut r = 7u64;
        let rnd = || {
            r = r.wrapping_mul(6364136223846793005).wrapping_add(1);
            r >> 33
        };
        assert!(drops(&s, 432, None, rnd, |n| (n == "coal").then_some(263)).is_empty(), "맨손은 못 캔다");
        let mut r = 7u64;
        let rnd = || {
            r = r.wrapping_mul(6364136223846793005).wrapping_add(1);
            r >> 33
        };
        let got = drops(&s, 432, Some(274), rnd, |n| (n == "coal").then_some(263));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, 263);
        assert!((1..=3).contains(&got[0].1));
        assert!(drops(&s, 433, Some(278), || 0, |_| None).is_empty(), "자리표시는 드롭 없음");
    }

    #[test]
    fn 스레드_설치() {
        assert!(def(432).is_none());
        install(Some(Arc::new(BlockSet::new([(432, BlockDef::basic("ex:a"))]))));
        assert_eq!(def(432).unwrap().name, "ex:a");
        assert!(def(1).is_none());
        std::thread::spawn(|| assert!(def(432).is_none(), "다른 스레드는 따로")).join().unwrap();
        install(None);
        assert!(def(432).is_none());
    }
}
