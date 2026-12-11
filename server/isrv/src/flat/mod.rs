//! ---- isflat ---- 1.16.5 서버 모드의 1.13~1.16 블록·아이템 (설계: docs/lanes/isflat.md §1).
//!
//! 서버 속 칸 값은 모든 버전에서 `id<<4|meta`(u16) 그대로다. 1.16.5 모드에서만:
//! - 1.8/1.12 에 짝이 있는 1.16 상태 → 그 1.8/1.12 번호 (게임 규칙 코드 800곳이 그대로 돈다)
//! - 짝이 없는 새 블록 232종(상태 8422) → **확장 번호** id [`EXT_FIRST`].. (클라 v1165c newblocks 순서·상태 순번 그대로, 서버 id = 3072 + (클라 id − 256))
//! - 짝이 있지만 1.8 번호로 담기면 잃는 속성(물 잠김·계단 모양·울타리 연결·잎 거리 …)은 단면의 **보존 칸**([`crate::chunk::Section::keep`])에
//!   정확한 1.16 상태로 둔다 — 그 칸을 게임이 바꾸면 사라진다 (1.8 규칙이 다시 정함)
//! - 새 아이템 280종 → 확장 아이템 번호 [`ITEM_FIRST`].. (블록 아이템이면 `ItemRow.block` = 확장 블록 id)
//! v5 모드 블록 번호는 1.16.5 모드에서 3072 아래만 (ver::current 가 1.16.5 일 때 `v5::block::block_num_ok`).
//!
//! 표: data/flat1165.json (tools/gen_flat1165.py ← tools/dump/SrvDump1165.java 가 정품 1.16.5 client.jar 에서 뽑은 상태별 값)
//! 대조한 정품 (1.16.5 난독 → 공식): ceg$a BlockStateBase h getDestroySpeed · q requiresCorrectToolForDrops · b getLightBlock · f getLightEmission ·
//! k getCollisionShape (클라 표) · buo Block f getExplosionResistance · h asItem · cva Material a/b/c/d/e · bmb ItemStack a(ceh)/b(ceh) ·
//! blx Item i getMaxStackSize · j getMaxDamage · u isFireResistant · t getFoodProperties

pub mod anvil;
pub mod dig16; // ---- blk1165 ----
pub mod place;
pub mod redstone;
pub mod use16; // ---- blk1165 ----
pub mod survive16; // ---- blk1165 ----
pub mod work;
#[cfg(test)]
mod tests;

use crate::block::{BlockRow, ItemRow};
use std::collections::HashMap;
use std::sync::OnceLock;

const JSON: &str = include_str!("../../../../data/flat1165.json");
const PACK_JSON: &str = include_str!("../../../../data/flat1165pack.json");

/// 첫 확장 블록 id (1.16.5 모드에서 v5 블록 번호는 이 아래만)
pub const EXT_FIRST: u16 = 3072;
/// 첫 확장 아이템 번호
pub const ITEM_FIRST: u16 = 3800;
/// 확장 raw 시작
pub const EXT_RAW_FIRST: u16 = EXT_FIRST << 4;

// 깃발 비트 (gen_flat1165.py)
pub const F_LIQUID: u16 = 1;
pub const F_SOLID: u16 = 2;
pub const F_BLOCKS: u16 = 4;
pub const F_FLAMMABLE: u16 = 8;
pub const F_REPLACE: u16 = 16;
pub const F_RANDOM_TICK: u16 = 32;
pub const F_COLLISION: u16 = 64;

/// 상태 하나 (1.16 값)
#[derive(Clone, Copy, Debug)]
pub struct St {
    pub hardness: f32,
    pub need_tool: bool,
    pub light: u8,
    pub light_block: u8,
    pub fl: u16,
    pub shape: u16,
    pub tool: u16,
}

impl St {
    /// cva PushReaction 순번 (0 NORMAL 1 DESTROY 2 BLOCK 3 IGNORE 4 PUSH_ONLY)
    pub fn push(&self) -> u8 {
        (self.fl >> 8) as u8 & 7
    }
}

pub struct Blk {
    /// "minecraft:…"
    pub name: String,
    pub s0: u32,
    pub id: u16,
    pub props: Vec<(String, Vec<String>)>,
    pub res: f32,
    pub mat: String,
    pub snd: String,
    /// 블록 아이템 (1.16 이름, 없으면 "")
    pub item: String,
    /// 기본 상태 순번 (reports default)
    pub def: usize,
    pub st: Vec<St>,
}

impl Blk {
    pub fn local(&self) -> &str {
        self.name.strip_prefix("minecraft:").unwrap_or(&self.name)
    }
    /// 속성 값들 → 블록 안 상태 순번 (1.16 StateDefinition 순서: 마지막 속성이 가장 빨리 바뀜)
    pub fn index_of(&self, vals: &[usize]) -> usize {
        let mut i = 0;
        for (k, p) in self.props.iter().enumerate() {
            i = i * p.1.len() + vals[k].min(p.1.len() - 1);
        }
        i
    }
    /// 순번 → 속성 값 번호들
    pub fn values(&self, mut i: usize) -> Vec<usize> {
        let mut v = vec![0; self.props.len()];
        for k in (0..self.props.len()).rev() {
            let n = self.props[k].1.len();
            v[k] = i % n;
            i /= n;
        }
        v
    }
    pub fn prop(&self, name: &str) -> Option<usize> {
        self.props.iter().position(|p| p.0 == name)
    }
    /// 그 속성의 값 이름 (상태 순번 i)
    pub fn get(&self, i: usize, name: &str) -> Option<&str> {
        let k = self.prop(name)?;
        Some(self.props[k].1[self.values(i)[k]].as_str())
    }
    /// 상태 i 에서 속성 하나를 바꾼 순번 (값이 없으면 그대로)
    pub fn with(&self, i: usize, name: &str, val: &str) -> usize {
        let Some(k) = self.prop(name) else { return i };
        let Some(vi) = self.props[k].1.iter().position(|v| v == val) else { return i };
        let mut v = self.values(i);
        v[k] = vi;
        self.index_of(&v)
    }
    pub fn raw(&self, i: usize) -> u16 {
        (self.id << 4) + i as u16
    }
}

pub struct Tool {
    pub speed: HashMap<String, f32>,
    pub ok: Vec<String>,
}

pub struct ExtItem {
    pub name: String,
    pub i16: i32,
    pub id: u16,
    pub food: Vec<f32>,
    pub fire: bool,
    pub row: &'static ItemRow,
}

pub struct Table {
    pub blocks: Vec<Blk>,
    pub tools: Vec<Tool>,
    pub shapes: Vec<Vec<[f64; 6]>>,
    pub items: Vec<ExtItem>,
    /// (id − EXT_FIRST) → 블록 번호
    by_id: Vec<u16>,
    /// 블록마다 줄 (id 마다 같은 줄)
    rows: Vec<&'static BlockRow>,
    block_by_name: HashMap<String, usize>,
    item_by_name: HashMap<String, usize>,
    item_by_i16: HashMap<i32, usize>,
    /// 클라 표에 짝이 빠진 블록 아이템 (1.16 번호 → 1.12 본문)
    pub item_fix: HashMap<i32, (i16, i16)>,
    pub last_id: u16,
    /// 1.16 블록 레지스트리 전부: (이름, 첫 상태, 속성들) — 청크 Palette 읽기·쓰기
    pub all: Vec<(String, u32, Vec<(String, Vec<String>)>, u32)>,
    all_by_name: HashMap<String, usize>,
}

pub fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(JSON).expect("data/flat1165.json");
        assert_eq!(v["ext_block_first"].as_u64(), Some(EXT_FIRST as u64));
        assert_eq!(v["ext_item_first"].as_u64(), Some(ITEM_FIRST as u64));
        let shapes: Vec<Vec<[f64; 6]>> = serde_json::from_value(v["shapes"].clone()).expect("shapes");
        let tools = v["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| Tool {
                speed: t["speed"].as_object().unwrap().iter().map(|(k, x)| (k.clone(), x.as_f64().unwrap() as f32)).collect(),
                ok: t["ok"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect(),
            })
            .collect();
        let mut blocks = Vec::new();
        let mut by_id = Vec::new();
        let mut rows = Vec::new();
        let mut block_by_name = HashMap::new();
        for b in v["blocks"].as_array().unwrap() {
            let props: Vec<(String, Vec<String>)> = b["props"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()))
                .collect();
            let st: Vec<St> = b["st"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| St {
                    hardness: s[0].as_f64().unwrap() as f32,
                    need_tool: s[1].as_u64().unwrap() != 0,
                    light: s[2].as_u64().unwrap() as u8,
                    light_block: s[3].as_u64().unwrap() as u8,
                    fl: s[4].as_u64().unwrap() as u16,
                    shape: s[5].as_u64().unwrap() as u16,
                    tool: s[6].as_u64().unwrap() as u16,
                })
                .collect();
            let blk = Blk {
                name: b["n"].as_str().unwrap().to_string(),
                s0: b["s0"].as_u64().unwrap() as u32,
                id: b["id"].as_u64().unwrap() as u16,
                props,
                res: b["res"].as_f64().unwrap() as f32,
                mat: b["mat"].as_str().unwrap().to_string(),
                snd: b["snd"].as_str().unwrap().to_string(),
                item: b["item"].as_str().unwrap().to_string(),
                def: b["def"].as_u64().unwrap() as usize,
                st,
            };
            let bi = blocks.len();
            let n_ids = blk.st.len().div_ceil(16);
            assert_eq!(blk.id as usize - EXT_FIRST as usize, by_id.len(), "확장 id 가 차례로");
            let s0 = blk.st[0];
            let full = shapes.get(s0.shape as usize).is_some_and(|b| b.len() == 1 && b[0] == [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
            let row: &'static BlockRow = Box::leak(Box::new(BlockRow {
                name: Box::leak(blk.local().to_string().into_boxed_str()),
                light: s0.light,
                opacity: s0.light_block,
                hardness: s0.hardness,
                opaque_cube: full && s0.light_block >= 15,
                solid: s0.fl & F_SOLID != 0,
                liquid: s0.fl & F_LIQUID != 0,
                blocks_move: s0.fl & F_BLOCKS != 0,
                metas: [0; 16],
                known: true,
            }));
            for j in 0..n_ids {
                by_id.push(bi as u16);
                // id 마다 meta 표가 다르다 (마지막 id 는 남는 칸이 없는 상태)
                let mut r = BlockRow { name: row.name, metas: [255; 16], ..*row };
                for m in 0..16 {
                    if j * 16 + m < blk.st.len() {
                        r.metas[m] = m as u8;
                    }
                }
                rows.push(&*Box::leak(Box::new(r)));
            }
            block_by_name.insert(blk.name.clone(), bi);
            blocks.push(blk);
        }
        let last_id = EXT_FIRST + by_id.len() as u16 - 1;
        let mut items = Vec::new();
        let mut item_by_name = HashMap::new();
        let mut item_by_i16 = HashMap::new();
        for it in v["items"].as_array().unwrap() {
            let name = it["n"].as_str().unwrap().to_string();
            let id = it["id"].as_u64().unwrap() as u16;
            let bname = it["block"].as_str().unwrap();
            let block = block_by_name.get(bname).map(|&bi: &usize| blocks[bi].id as i32).unwrap_or(-1);
            let row: &'static ItemRow = Box::leak(Box::new(ItemRow {
                id,
                name: Box::leak(name.strip_prefix("minecraft:").unwrap_or(&name).to_string().into_boxed_str()),
                stack: it["stack"].as_i64().unwrap() as i32,
                block,
                max_damage: it["dmg"].as_i64().unwrap() as i32,
            }));
            let k = items.len();
            item_by_name.insert(name.clone(), k);
            let i16 = it["i16"].as_i64().unwrap() as i32;
            item_by_i16.insert(i16, k);
            items.push(ExtItem {
                name,
                i16,
                id,
                food: it["food"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect(),
                fire: it["fire"].as_u64().unwrap() != 0,
                row,
            });
        }
        // ---- gui1165 ---- 무색 셜커 상자: 정품 1.13 DataFixer 가 1.12 purple_shulker_box(229) 를 shulker_box 로 보내 items1165.json 짝이
        // 「229 ↔ shulker_box」 라 새 아이템 목록에서 빠졌다. Umbra 는 1.12 세계(229 = 보라)라 229 는 보라로 두고 (v1165/tables.rs),
        // 무색은 확장 블록(minecraft:shulker_box)의 확장 아이템으로 끝에 붙인다 (기존 번호는 그대로)
        if !item_by_name.contains_key("minecraft:shulker_box") {
            if let (Some(&bi), Some(i16)) = (block_by_name.get("minecraft:shulker_box"), crate::v1165::tables::items_named16("shulker_box")) {
                let id = items.iter().map(|x: &ExtItem| x.id).max().unwrap_or(ITEM_FIRST - 1) + 1;
                let row: &'static ItemRow = Box::leak(Box::new(ItemRow { id, name: "shulker_box", stack: 1, block: blocks[bi].id as i32, max_damage: 0 }));
                item_by_name.insert("minecraft:shulker_box".to_string(), items.len());
                item_by_i16.insert(i16, items.len());
                items.push(ExtItem { name: "minecraft:shulker_box".into(), i16, id, food: vec![], fire: false, row });
            }
        }
        let item_fix = v["item_fix"].as_array().unwrap().iter().map(|e| (e[0].as_i64().unwrap() as i32, (e[1].as_i64().unwrap() as i16, e[2].as_i64().unwrap() as i16))).collect();
        let all: Vec<(String, u32, Vec<(String, Vec<String>)>, u32)> = v["allprops"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| {
                let props = b[2].as_array().unwrap().iter().map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect())).collect();
                (b[0].as_str().unwrap().to_string(), b[1].as_u64().unwrap() as u32, props, b[3].as_u64().unwrap() as u32)
            })
            .collect();
        let all_by_name = all.iter().enumerate().map(|(i, b)| (b.0.clone(), i)).collect();
        Table { blocks, tools, shapes, items, by_id, rows, block_by_name, item_by_name, item_by_i16, item_fix, last_id, all, all_by_name }
    })
}

/// 청크 Palette 한 줄 (Name, Properties) → 1.16 전역 상태. 모르는 이름 None, 모르는 값·빠진 속성은 기본 상태 값 (정품 NbtUtils.readBlockState)
pub fn state_of(name: &str, props: &[(String, String)]) -> Option<u32> {
    let t = table();
    let &bi = t.all_by_name.get(name)?;
    let (_, s0, defs, d) = &t.all[bi];
    // 기본 상태의 값들에서 시작해 아는 속성만 바꿈 (NbtUtils.readBlockState)
    let mut dv = vec![0u32; defs.len()];
    let mut rest = *d;
    for (j, (_, vals)) in defs.iter().enumerate().rev() {
        dv[j] = rest % vals.len() as u32;
        rest /= vals.len() as u32;
    }
    let mut i = 0u32;
    for (j, (k, vals)) in defs.iter().enumerate() {
        let vi = props.iter().find(|p| p.0 == *k).and_then(|p| vals.iter().position(|v| *v == p.1)).map(|x| x as u32).unwrap_or(dv[j]);
        i = i * vals.len() as u32 + vi;
    }
    Some(s0 + i)
}

/// 1.16 전역 상태 → (이름, 속성들) (청크 Palette 쓰기)
pub fn props_of(s16: u32) -> Option<(&'static str, Vec<(&'static str, &'static str)>)> {
    let t = table();
    let k = t.all.partition_point(|b| b.1 <= s16);
    let (name, s0, defs, _) = t.all.get(k.checked_sub(1)?)?;
    let mut i = s16 - s0;
    let mut out = vec![("", ""); defs.len()];
    let total: u32 = defs.iter().map(|d| d.1.len() as u32).product();
    if i >= total {
        return None;
    }
    for (j, (k, vals)) in defs.iter().enumerate().rev() {
        let n = vals.len() as u32;
        out[j] = (k.as_str(), vals[(i % n) as usize].as_str());
        i /= n;
    }
    Some((name.as_str(), out))
}

/// 1.16.5 서버 스레드인가 (확장 번호가 살아 있는 곳)
#[inline]
pub fn on() -> bool {
    crate::ver::current() == crate::ver::SrvVer::V1_16_5
}

/// 확장 블록 id 범위인가 (표만 본다 — 버전은 안 봄)
#[inline]
pub fn is_ext_id(id: u16) -> bool {
    id >= EXT_FIRST && id <= table().last_id
}

/// 확장 raw → (블록, 상태 순번)
pub fn ext(raw: u16) -> Option<(&'static Blk, usize)> {
    let id = raw >> 4;
    if id < EXT_FIRST {
        return None;
    }
    let t = table();
    let bi = *t.by_id.get((id - EXT_FIRST) as usize)? as usize;
    let b = &t.blocks[bi];
    let i = (raw - (b.id << 4)) as usize;
    (i < b.st.len()).then_some((b, i))
}

/// ---- ai165 ---- 확장 raw 가 물 fluid 를 품었나 (FluidState.is(WATER)): 늘 잠긴 해초·큰 해초·켈프·거품 기둥 + waterlogged=true 상태
pub fn ext_water(raw: u16) -> bool {
    let Some((b, i)) = ext(raw) else { return false };
    matches!(b.local(), "seagrass" | "tall_seagrass" | "kelp" | "kelp_plant" | "bubble_column") || b.get(i, "waterlogged") == Some("true")
}

/// 확장 raw 의 상태 값
pub fn st(raw: u16) -> Option<&'static St> {
    ext(raw).map(|(b, i)| &b.st[i])
}

/// 확장 raw → 1.16 전역 상태 번호 (확장 아니면 None)
pub fn down(raw: u16) -> Option<u32> {
    ext(raw).map(|(b, i)| b.s0 + i as u32)
}

/// 1.16 전역 상태 → 서버 raw. 새 블록이면 확장 번호(정확), 아니면 클라 표의 1.8/1.12 번호(속성이 빠질 수 있음 — 보존 칸 몫)
pub fn up(s16: u32) -> u16 {
    let t = table();
    // 새 블록: s0 로 이분 찾기 (blocks 는 s0 순서가 아닐 수 있어 선형 대신 정렬표)
    static BY_S0: OnceLock<Vec<(u32, u32, u16)>> = OnceLock::new();
    let v = BY_S0.get_or_init(|| {
        let mut v: Vec<(u32, u32, u16)> = t.blocks.iter().map(|b| (b.s0, b.st.len() as u32, b.id)).collect();
        v.sort();
        v
    });
    let k = v.partition_point(|e| e.0 <= s16);
    if k > 0 {
        let (s0, n, id) = v[k - 1];
        if s16 < s0 + n {
            return (id << 4) + (s16 - s0) as u16;
        }
    }
    crate::v1165::tables::state_up(s16)
}

/// 1.16 상태가 `up` 한 번호로 정확히 돌아오나 (아니면 보존 칸이 필요)
pub fn exact(s16: u32) -> bool {
    let r = up(s16);
    state16(r) == s16
}

/// 서버 raw → 1.16 상태 (확장이면 표, 아니면 s1165 역평탄화 표)
#[inline]
pub fn state16(raw: u16) -> u32 {
    if raw >= EXT_RAW_FIRST {
        if let Some(s) = down(raw) {
            return s;
        }
    }
    crate::v1165::tables::state16(raw)
}

/// block::row 갈래 (1.16.5 모드의 확장 id)
#[inline]
pub fn row(id: u16) -> Option<&'static BlockRow> {
    if id < EXT_FIRST || !on() {
        return None;
    }
    let t = table();
    t.rows.get((id - EXT_FIRST) as usize).copied()
}

/// 확장 블록 표지판 (1.14+ 나무 표지판·벽 표지판 — 1.8 의 63/68 자리). 1.16.5 모드에서만 참
pub fn is_sign_id(id: u16) -> bool {
    id >= EXT_FIRST && on() && ext(id << 4).is_some_and(|(b, _)| b.local().ends_with("_sign"))
}

pub fn block(name: &str) -> Option<&'static Blk> {
    let t = table();
    let full = if name.contains(':') { name.to_string() } else { format!("minecraft:{name}") };
    t.block_by_name.get(&full).map(|&i| &t.blocks[i])
}

/// 이름 → 확장 블록 id (1.16.5 모드만)
pub fn block_by_name(name: &str) -> Option<u16> {
    on().then(|| block(name).map(|b| b.id)).flatten()
}

/// 확장 아이템 (번호)
pub fn item(id: i32) -> Option<&'static ExtItem> {
    if id < ITEM_FIRST as i32 || id > 4095 {
        return None;
    }
    let t = table();
    t.items.get((id - ITEM_FIRST as i32) as usize).filter(|x| x.id as i32 == id)
}

/// block::item 갈래 (1.16.5 모드)
pub fn item_row(id: i32) -> Option<&'static ItemRow> {
    if !on() {
        return None;
    }
    item(id).map(|x| x.row)
}

pub fn item_named(name: &str) -> Option<&'static ExtItem> {
    let t = table();
    let full = if name.contains(':') { name.to_string() } else { format!("minecraft:{name}") };
    t.item_by_name.get(&full).map(|&i| &t.items[i])
}

/// 이름 → 확장 아이템 줄 (1.16.5 모드)
pub fn item_by_name(name: &str) -> Option<&'static ItemRow> {
    on().then(|| item_named(name).map(|x| x.row)).flatten()
}

/// 확장 아이템 번호 → 1.16 아이템 번호
pub fn item16(id: i32) -> Option<i32> {
    item(id).map(|x| x.i16)
}

/// 1.16 아이템 번호 → 서버 아이템 (확장 또는 짝 고침). 표에 없으면 None
pub fn item_up(i16: i32) -> Option<(i16, i16)> {
    let t = table();
    if let Some(&k) = t.item_by_i16.get(&i16) {
        return Some((t.items[k].id as i16, 0));
    }
    t.item_fix.get(&i16).copied()
}

/// 확장 블록의 충돌 상자 (블록 칸 기준 0..1)
pub fn boxes(raw: u16) -> Option<&'static [[f64; 6]]> {
    let s = st(raw)?;
    table().shapes.get(s.shape as usize).map(|v| v.as_slice())
}

/// 도구 힘과 캘 수 있나 (bmb.a(ceh) getDestroySpeed · bmb.b(ceh) isCorrectToolForDrops) — 든 것이 1.8/1.12 도구면 1.16 이름으로
pub fn tool(held: Option<&crate::proto::Item>, raw: u16) -> (f32, bool) {
    let Some(s) = st(raw) else { return (1.0, true) };
    let t = &table().tools[s.tool as usize];
    let name = held.and_then(|h| held_name16(h.id, h.damage));
    let speed = name.as_deref().and_then(|n| t.speed.get(n)).copied().unwrap_or(1.0);
    let ok = !s.need_tool || name.as_deref().is_some_and(|n| t.ok.iter().any(|x| x == n));
    (speed, ok)
}

/// 서버 아이템 → 1.16 이름 (ns 없이)
pub fn held_name16(id: i16, damage: i16) -> Option<String> {
    if let Some(x) = item(id as i32) {
        return Some(x.row.name.to_string());
    }
    let n = crate::v1165::tables::item16(id, damage)?;
    crate::v1165::tables::item_name16(n).map(|s| s.to_string())
}

// ───────── 내장 vanilla 팩에 더하는 파일 (새 블록 전리품·새 아이템 조합법) ─────────

fn pack() -> &'static serde_json::Value {
    static P: OnceLock<serde_json::Value> = OnceLock::new();
    P.get_or_init(|| serde_json::from_str(PACK_JSON).expect("data/flat1165pack.json"))
}

/// `dir` = "recipes" | "loot_tables/blocks" … → 팩 안 경로들 (`recipes/x.json`)
pub fn pack_list(dir: &str) -> Vec<String> {
    let (key, sub) = match dir {
        "recipes" => ("recipes", ""),
        "loot_tables" => ("loot", ""),
        d if d.starts_with("loot_tables/") => ("loot", &d["loot_tables/".len()..]),
        d if d.starts_with("recipes/") => ("recipes", &d["recipes/".len()..]),
        _ => return vec![],
    };
    let base = if key == "loot" { "loot_tables" } else { "recipes" };
    pack()[key].as_object().map(|m| m.keys().filter(|k| sub.is_empty() || k.starts_with(&format!("{sub}/"))).map(|k| format!("{base}/{k}.json")).collect()).unwrap_or_default()
}

pub fn pack_file(path: &str) -> Option<Vec<u8>> {
    let (key, rest) = if let Some(r) = path.strip_prefix("recipes/") {
        ("recipes", r)
    } else if let Some(r) = path.strip_prefix("loot_tables/") {
        ("loot", r)
    } else {
        return None;
    };
    let v = pack()[key].get(rest.strip_suffix(".json")?)?;
    serde_json::to_vec(v).ok()
}

/// ---- 와이어 ---- 블록 바꿈 패킷의 값 → 1.16 상태: 0x10000 이상은 보존 칸(1.16 상태 그대로, World::wire_state), 아니면 서버 번호
#[inline]
pub fn wire16(v: i32) -> u32 {
    if v >= 0x10000 {
        (v - 0x10000) as u32
    } else {
        state16(v as u16)
    }
}

/// 청크를 보낸 뒤 그 청크의 보존 칸들을 S22 하나로 (1.16.5 모드에만 보존 칸이 있다)
pub fn send_keeps(srv: &crate::server::Server, i: usize, cx: i32, cz: i32) {
    let Some(c) = srv.world.chunks.get(&(cx, cz)) else { return };
    let k = c.keeps();
    if k.is_empty() {
        return;
    }
    for part in k.chunks(4096) {
        let mut o = crate::proto::Out::id(0x22);
        o.i32(cx).i32(cz).varint(part.len() as i32);
        for &(x, y, z, s) in part {
            o.u8((((x & 15) << 4) | (z & 15)) as u8).u8(y as u8).varint(0x10000 + s as i32);
        }
        srv.players[i].conn.send(o);
    }
}

// ───────── 작업 블록 (용광로·훈연기 — furnace.rs, container/tiles.rs) ─────────

/// 이 칸이 용광로("blasting")·훈연기("smoking")인가 (1.16.5 모드 확장 블록)
pub fn cook_kind(raw: u16) -> Option<&'static str> {
    if raw < EXT_RAW_FIRST || !on() {
        return None;
    }
    match ext(raw)?.0.local() {
        "blast_furnace" => Some("blasting"),
        "smoker" => Some("smoking"),
        _ => None,
    }
}

/// 용광로·훈연기 조합법 (켠 데이터팩 — 내장 vanilla 팩의 flat1165pack 조합법 포함)
pub fn cook_recipe(kind: &str, it: &crate::proto::Item) -> Option<&'static crate::craft::Smelt> {
    let a = crate::datapack::active()?;
    let list: &'static [crate::craft::Smelt] = if kind == "blasting" { a.recipes.blasting } else { a.recipes.smoking };
    list.iter().find(|s| s.input.0 == it.id && (s.input.1 == 32767 || s.input.1 == it.damage))
}

/// 서버 속 표식 S3F 채널: 뒤의 바이트가 1.16 패킷 통째 (v1165 와이어가 그대로 내보냄, 바깥으로는 S3F 가 안 나감)
pub const RAW16_CHANNEL: &str = "isrv:raw16";

fn slot16(o: &mut crate::proto::Out, it: &crate::proto::Item) -> bool {
    let Some(n) = crate::v1165::tables::item16(it.id, it.damage) else { return false };
    o.bool(true).varint(n).i8(it.count).u8(0);
    true
}

/// ClientboundUpdateRecipesPacket (1.16.5 0x5A): 지금은 석재 절단 조합법만 (클라 석재 절단기 목록용 — 조합법 책은 1.12 꼴 그대로 안 보냄).
/// 정품 꼴: varint 개수, [직렬기 이름, 조합법 id, SingleItemRecipe.Serializer.toNetwork(group, Ingredient(varint n, 슬롯 n), 결과 슬롯)]
pub fn recipes_packet16() -> Option<Vec<u8>> {
    // ---- sp1165b ---- 정품 rw 처럼 모든 조합법 (조합법 책·석재 절단기 둘 다 이걸 씀). 읽은 것이 없으면(옛 팩) 아래 석재 절단만
    if crate::datapack::active().is_some_and(|a| !a.recipes.net16.is_empty()) {
        return Some(crate::v1165::rbook::declare_packet().0);
    }
    let act = crate::datapack::active()?;
    let mut body = crate::proto::Out::id(0x5A);
    let mut n = 0;
    let mut rows = crate::proto::Out(Vec::new());
    for (id, ing, out) in &act.recipes.stonecutting {
        let mut r = crate::proto::Out(Vec::new());
        r.string("minecraft:stonecutting").string(id).string("");
        r.varint(ing.len() as i32);
        let mut ok = true;
        for &(iid, d) in ing {
            ok &= slot16(&mut r, &crate::proto::Item::new(iid, 1, if d == 32767 { 0 } else { d }));
        }
        ok &= slot16(&mut r, out);
        if ok {
            rows.bytes(&r.0);
            n += 1;
        }
    }
    body.varint(n).bytes(&rows.0);
    Some(body.0)
}

/// 1.16 접속에 조합법 패킷 (PlayerList.placeNewPlayer: ClientboundUpdateRecipesPacket) — 1.16.5 모드만
pub fn send_recipes(srv: &crate::server::Server, i: usize) {
    if !on() {
        return;
    }
    let Some(pk) = recipes_packet16() else { return };
    let mut o = crate::proto::Out::id(0x3F);
    o.string(RAW16_CHANNEL).bytes(&pk);
    srv.players[i].conn.send(o);
}
