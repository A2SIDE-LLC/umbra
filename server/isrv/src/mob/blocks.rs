//! (클라 src/physics/blocks.rs 를 서버 몹용으로 옮긴 것 — 같은 표·같은 규칙. 고칠 땐 둘 다)
//! 블록 충돌 상자 + 블록 물리 속성 (정품 1.8.9 에서 덤프한 data/phys189.json + 이웃 의존 블록 규칙).
//!
//! - 단독으로 결정되는 블록(반블록·눈·카펫·소울샌드·사다리·가마솥·호퍼·침대·케이크 …)은 정품 jar 에서
//!   상태(raw)별로 `setBlockBoundsBasedOnState` → `addCollisionBoxesToList` 를 직접 불러 뽑은 표를 그대로 쓴다.
//! - 이웃에 따라 모양이 바뀌는 블록(울타리·벽·판유리/철창·계단·문·상자)은 정품 코드(agt/akl/akd/aju/agh/afs)를
//!   그대로 옮겨 계산한다.
//! - 1.8 클라는 정식 상태가 아닌 meta(예: 울타리 meta 3)를 공기로 읽는다 (Block.BLOCK_STATE_IDS 에 없음) → 똑같이 처리.

use super::phys::{Aabb, BlockAccess};
use serde_json::Value;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Plain,
    Fence,
    FenceGate,
    Wall,
    Pane,
    Stairs,
    Door,
    Chest,
    Liquid,
}

#[derive(Clone, Copy, Debug)]
pub struct BlockInfo {
    pub kind: Kind,
    /// 재질 (정품 arm 의 정적 필드 이름 첫 글자: a=공기 h=물 i=용암 w=얼음 C=호박/수박 …)
    pub mat: u8,
    /// Material.isSolid
    pub msolid: bool,
    /// Material.blocksMovement
    pub mblocks: bool,
    pub mliquid: bool,
    /// Material.isOpaque
    pub mopaque: bool,
    /// Block.isFullCube
    pub full: bool,
    /// Block.isFullBlock
    pub fullblock: bool,
    /// Block.isNormalCube
    pub normal: bool,
    /// slipperiness
    pub slip: f32,
}

pub struct StateInfo {
    pub boxes: Vec<[f64; 6]>,
    /// 계단: 2 북 3 남 4 서 5 동 (EnumFacing 번호)
    pub facing: u8,
    pub top: bool,
}

pub struct PhysTable {
    pub blocks: Vec<BlockInfo>,
    /// raw(id<<4|meta) → states 번호, u32::MAX = 정품 클라에서 공기로 읽힘
    pub raw_state: Vec<u32>,
    pub states: Vec<StateInfo>,
}

pub const MAT_AIR: u8 = b'a';
pub const MAT_WATER: u8 = b'h';
pub const MAT_LAVA: u8 = b'i';
pub const MAT_ICE: u8 = b'w';
pub const MAT_GOURD: u8 = b'C';

pub const ID_WEB: u16 = 30;
pub const ID_LADDER: u16 = 65;
pub const ID_SOUL_SAND: u16 = 88;
pub const ID_VINE: u16 = 106;
pub const ID_SLIME: u16 = 165;
pub const ID_BARRIER: u16 = 166;
const ID_GLASS: u16 = 20;
const ID_STAINED_GLASS: u16 = 95;
const ID_STAINED_PANE: u16 = 160;

const AIR: BlockInfo = BlockInfo {
    kind: Kind::Plain,
    mat: MAT_AIR,
    msolid: false,
    mblocks: false,
    mliquid: false,
    mopaque: false,
    full: true,
    fullblock: false,
    normal: false,
    slip: 0.6,
};

pub fn table() -> &'static PhysTable {
    static T: OnceLock<PhysTable> = OnceLock::new();
    T.get_or_init(|| {
        let r: Value = serde_json::from_str(include_str!("../../../../data/phys189.json")).expect("phys189.json");
        let mut blocks = vec![AIR; 4096];
        for b in r["blocks"].as_array().expect("blocks") {
            let cls: Vec<&str> = b["cls"].as_array().map(|a| a.iter().filter_map(|v| v.as_str()).collect()).unwrap_or_default();
            let has = |c: &str| cls.iter().any(|x| *x == c);
            let kind = if has("agt") {
                Kind::Fence
            } else if has("agu") {
                Kind::FenceGate
            } else if has("akl") {
                Kind::Wall
            } else if has("akd") {
                Kind::Pane
            } else if has("aju") {
                Kind::Stairs
            } else if has("agh") {
                Kind::Door
            } else if has("afs") {
                Kind::Chest
            } else if has("ahv") {
                Kind::Liquid
            } else {
                Kind::Plain
            };
            let f = |k: &str| b[k].as_bool().unwrap_or(false);
            let id = b["id"].as_u64().unwrap_or(0) as usize;
            blocks[id] = BlockInfo {
                kind,
                mat: b["mat"].as_str().unwrap_or("a").as_bytes()[0],
                msolid: f("msolid"),
                mblocks: f("mblocks"),
                mliquid: f("mliquid"),
                mopaque: f("mopaque"),
                full: f("full"),
                fullblock: f("fullblock"),
                normal: f("normal"),
                slip: b["slip"].as_f64().unwrap_or(0.6) as f32,
            };
        }
        let mut raw_state = vec![u32::MAX; 65536];
        let rs = r["states"].as_array().expect("states");
        let mut states = Vec::with_capacity(rs.len());
        for sv in rs {
            let s_str = sv["s"].as_str().unwrap_or("");
            let raw = sv["raw"].as_u64().unwrap_or(0) as usize;
            let boxes: Vec<[f64; 6]> = sv["boxes"].as_array().map(|a| a.iter().filter_map(|b| {
                let v: Vec<f64> = b.as_array()?.iter().filter_map(|x| x.as_f64()).collect();
                (v.len() == 6).then(|| [v[0], v[1], v[2], v[3], v[4], v[5]])
            }).collect()).unwrap_or_default();
            let prop = |k: &str| -> Option<&str> {
                let i = s_str.find('[')?;
                s_str[i + 1..s_str.len() - 1].split(',').find_map(|p| p.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
            };
            let facing = match prop("facing") {
                Some("north") => 2,
                Some("south") => 3,
                Some("west") => 4,
                Some("east") => 5,
                _ => 0,
            };
            let top = prop("half") == Some("top");
            raw_state[raw] = states.len() as u32;
            states.push(StateInfo { boxes, facing, top });
        }
        // ---- isrv12 ---- 1.12 블록 198..=255 의 재질·충돌 상자 (data/phys1122.json — 클라 레인 PhysDump1122 정품 덤프).
        // 이 번호들은 1.12.2 서버 세계에만 있어 1.8.9 표와 섞어도 1.8.9 서버엔 영향이 없다. 1.8.9 블록의 1.9+ 상자 변화는 안 옮김(미구현)
        let r12: Value = serde_json::from_str(include_str!("../../../../data/phys1122.json")).expect("phys1122.json");
        for b in r12["blocks"].as_array().expect("blocks") {
            let id = b["id"].as_u64().unwrap_or(0) as usize;
            if !(198..256).contains(&id) {
                continue;
            }
            let f = |k: &str| b[k].as_bool().unwrap_or(false);
            let kind = match b["kind"].as_str().unwrap_or("Plain") {
                "Stairs" => Kind::Stairs,
                _ => Kind::Plain,
            };
            blocks[id] = BlockInfo {
                kind,
                mat: b["mat"].as_str().unwrap_or("a").as_bytes()[0],
                msolid: f("msolid"),
                mblocks: f("mblocks"),
                mliquid: f("mliquid"),
                mopaque: f("mopaque"),
                full: f("full"),
                fullblock: f("fullblock"),
                normal: f("normal"),
                slip: b["slip"].as_f64().unwrap_or(0.6) as f32,
            };
        }
        for sv in r12["states"].as_array().expect("states") {
            let raw = sv["raw"].as_u64().unwrap_or(0) as usize;
            if !(198 << 4..256 << 4).contains(&raw) {
                continue;
            }
            let s_str = sv["s"].as_str().unwrap_or("");
            let boxes: Vec<[f64; 6]> = sv["boxes"].as_array().map(|a| a.iter().filter_map(|b| {
                let v: Vec<f64> = b.as_array()?.iter().filter_map(|x| x.as_f64()).collect();
                (v.len() == 6).then(|| [v[0], v[1], v[2], v[3], v[4], v[5]])
            }).collect()).unwrap_or_default();
            let prop = |k: &str| -> Option<&str> {
                let i = s_str.find('[')?;
                s_str[i + 1..s_str.len() - 1].split(',').find_map(|p| p.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
            };
            let facing = match prop("facing") {
                Some("north") => 2,
                Some("south") => 3,
                Some("west") => 4,
                Some("east") => 5,
                _ => 0,
            };
            let top = prop("half") == Some("top");
            raw_state[raw] = states.len() as u32;
            states.push(StateInfo { boxes, facing, top });
        }
        PhysTable { blocks, raw_state, states }
    })
}

impl PhysTable {
    /// 정품 클라가 읽는 블록 id (정식이 아닌 meta 는 공기 = 0)
    #[inline]
    pub fn id(&self, raw: u16) -> u16 {
        if self.raw_state[raw as usize] == u32::MAX { 0 } else { raw >> 4 }
    }
    #[inline]
    pub fn meta(&self, raw: u16) -> u16 {
        if self.raw_state[raw as usize] == u32::MAX { 0 } else { raw & 15 }
    }
    #[inline]
    pub fn info(&self, raw: u16) -> &BlockInfo {
        &self.blocks[self.id(raw) as usize]
    }
    #[inline]
    fn state(&self, raw: u16) -> Option<&StateInfo> {
        let i = self.raw_state[raw as usize];
        if i == u32::MAX { None } else { Some(&self.states[i as usize]) }
    }
}

/// 블록 하나의 충돌 상자들 중 mask 와 겹치는 것을 out 에 넣는다 (Block.addCollisionBoxesToList).
pub fn add_boxes<B: BlockAccess + ?Sized>(w: &B, t: &PhysTable, x: i32, y: i32, z: i32, mask: &Aabb, out: &mut Vec<Aabb>) {
    if !(0..256).contains(&y) {
        return;
    }
    let raw = w.raw(x, y, z);
    // ---- isflat ---- 1.16.5 모드 확장 블록: 정품 1.16 getCollisionShape 상자 (상태마다)
    if raw >= crate::flat::EXT_RAW_FIRST && crate::flat::on() {
        if let Some(bx) = crate::flat::boxes(raw) {
            let (fx, fy, fz) = (x as f64, y as f64, z as f64);
            for b in bx {
                let bb = Aabb::new(fx + b[0], fy + b[1], fz + b[2], fx + b[3], fy + b[4], fz + b[5]);
                if mask.intersects(&bb) {
                    out.push(bb);
                }
            }
            return;
        }
    }
    // ---- mods v5 2단계 ---- v5 블록(256..4095)은 등록 데이터의 상태별 상자를 그 순서 그대로 (클라 src/physics 와 isrv mob/blocks.rs 가 같은 코드).
    // 이 스레드에 v5 묶음이 없으면(v5 없는 세계) 예전처럼 통과 — 정품 표에 없는 raw 라 아래 t.state 도 None
    if raw >> 4 >= crate::v5::block::BLOCK_FIRST {
        crate::v5::block::with(|s| {
            let d = s.def(raw >> 4)?;
            let (fx, fy, fz) = (x as f64, y as f64, z as f64);
            for b in d.boxes((raw & 15) as u8) {
                let bb = Aabb::new(fx + b[0], fy + b[1], fz + b[2], fx + b[3], fy + b[4], fz + b[5]);
                if mask.intersects(&bb) {
                    out.push(bb);
                }
            }
            Some(())
        });
        return;
    }
    let Some(st) = t.state(raw) else { return };
    let id = raw >> 4;
    let info = &t.blocks[id as usize];
    let (fx, fy, fz) = (x as f64, y as f64, z as f64);
    let mut add = |b: [f64; 6]| {
        let bb = Aabb::new(fx + b[0], fy + b[1], fz + b[2], fx + b[3], fy + b[4], fz + b[5]);
        if mask.intersects(&bb) {
            out.push(bb);
        }
    };
    let rid = |dx: i32, dz: i32| t.id(w.raw(x + dx, y, z + dz));
    match info.kind {
        Kind::Fence => {
            let can = |nid: u16| -> bool {
                if nid == ID_BARRIER {
                    return false;
                }
                let n = &t.blocks[nid as usize];
                if (n.kind == Kind::Fence && n.mat == info.mat) || n.kind == Kind::FenceGate {
                    return true;
                }
                n.mopaque && n.full && n.mat != MAT_GOURD
            };
            // ---- mods v5 3단계 ---- 옆 칸이 v5 블록이면 그 정의의 꽉 찬 불투명 여부
            let cv = |dx: i32, dz: i32| {
                let r = w.raw(x + dx, y, z + dz);
                crate::v5::block::neighbor_full(r).unwrap_or_else(|| can(t.id(r)))
            };
            let (n, s, we, e) = (cv(0, -1), cv(0, 1), cv(-1, 0), cv(1, 0));
            let (mut x0, mut x1, mut z0, mut z1) = (0.375, 0.625, 0.375, 0.625);
            if n {
                z0 = 0.0;
            }
            if s {
                z1 = 1.0;
            }
            if n || s {
                add([x0, 0.0, z0, x1, 1.5, z1]);
            }
            z0 = 0.375;
            z1 = 0.625;
            if we {
                x0 = 0.0;
            }
            if e {
                x1 = 1.0;
            }
            if we || e || (!n && !s) {
                add([x0, 0.0, z0, x1, 1.5, z1]);
            }
        }
        Kind::Wall => {
            let can = |nid: u16| -> bool {
                if nid == ID_BARRIER {
                    return false;
                }
                let n = &t.blocks[nid as usize];
                if nid == id || n.kind == Kind::FenceGate {
                    return true;
                }
                n.mopaque && n.full && n.mat != MAT_GOURD
            };
            // ---- mods v5 3단계 ---- 옆 칸이 v5 블록이면 그 정의의 꽉 찬 불투명 여부
            let cv = |dx: i32, dz: i32| {
                let r = w.raw(x + dx, y, z + dz);
                crate::v5::block::neighbor_full(r).unwrap_or_else(|| can(t.id(r)))
            };
            let (n, s, we, e) = (cv(0, -1), cv(0, 1), cv(-1, 0), cv(1, 0));
            let (mut x0, mut x1, mut z0, mut z1) = (0.25, 0.75, 0.25, 0.75);
            if n {
                z0 = 0.0;
            }
            if s {
                z1 = 1.0;
            }
            if we {
                x0 = 0.0;
            }
            if e {
                x1 = 1.0;
            }
            if n && s && !we && !e {
                x0 = 0.3125;
                x1 = 0.6875;
            } else if !n && !s && we && e {
                z0 = 0.3125;
                z1 = 0.6875;
            }
            // getCollisionBoundingBox: maxY 를 1.5 로 (0.8125 짜리 직선 벽도 충돌은 1.5)
            add([x0, 0.0, z0, x1, 1.5, z1]);
        }
        Kind::Pane => {
            let can = |nid: u16| -> bool {
                let n = &t.blocks[nid as usize];
                n.fullblock || nid == id || nid == ID_GLASS || nid == ID_STAINED_GLASS || nid == ID_STAINED_PANE || n.kind == Kind::Pane
            };
            // ---- mods v5 3단계 ---- 옆 칸이 v5 블록이면 그 정의의 꽉 찬 불투명 여부
            let cv = |dx: i32, dz: i32| {
                let r = w.raw(x + dx, y, z + dz);
                crate::v5::block::neighbor_full(r).unwrap_or_else(|| can(t.id(r)))
            };
            let (n, s, we, e) = (cv(0, -1), cv(0, 1), cv(-1, 0), cv(1, 0));
            if (!we || !e) && (we || e || n || s) {
                if we {
                    add([0.0, 0.0, 0.4375, 0.5, 1.0, 0.5625]);
                } else if e {
                    add([0.5, 0.0, 0.4375, 1.0, 1.0, 0.5625]);
                }
            } else {
                add([0.0, 0.0, 0.4375, 1.0, 1.0, 0.5625]);
            }
            if (!n || !s) && (we || e || n || s) {
                if n {
                    add([0.4375, 0.0, 0.0, 0.5625, 1.0, 0.5]);
                } else if s {
                    add([0.4375, 0.0, 0.5, 0.5625, 1.0, 1.0]);
                }
            } else {
                add([0.4375, 0.0, 0.0, 0.5625, 1.0, 1.0]);
            }
        }
        Kind::Stairs => stairs(w, t, x, y, z, st, &mut add),
        Kind::Door => {
            let m = t.meta(raw);
            let upper = m & 8 != 0;
            let lower_m = if upper { t.meta(w.raw(x, y - 1, z)) } else { m };
            let upper_m = if upper { m } else { t.meta(w.raw(x, y + 1, z)) };
            let c = (lower_m & 7) | if upper { 8 } else { 0 } | if upper_m & 1 != 0 { 16 } else { 0 } | if upper_m & 2 != 0 { 32 } else { 0 };
            // EnumFacing.getHorizontal(c&3).rotateYCCW(): 0 남→동, 1 서→남, 2 북→서, 3 동→북
            let facing = [5u8, 3, 4, 2][(c & 3) as usize];
            let open = c & 4 != 0;
            let hinge = c & 16 != 0;
            let d = 0.1875;
            let b = if open {
                match (facing, hinge) {
                    (5, false) => [0.0, 0.0, 0.0, 1.0, 1.0, d],
                    (5, true) => [0.0, 0.0, 1.0 - d, 1.0, 1.0, 1.0],
                    (3, false) => [1.0 - d, 0.0, 0.0, 1.0, 1.0, 1.0],
                    (3, true) => [0.0, 0.0, 0.0, d, 1.0, 1.0],
                    (4, false) => [0.0, 0.0, 1.0 - d, 1.0, 1.0, 1.0],
                    (4, true) => [0.0, 0.0, 0.0, 1.0, 1.0, d],
                    (2, false) => [0.0, 0.0, 0.0, d, 1.0, 1.0],
                    _ => [1.0 - d, 0.0, 0.0, 1.0, 1.0, 1.0],
                }
            } else {
                match facing {
                    5 => [0.0, 0.0, 0.0, d, 1.0, 1.0],
                    3 => [0.0, 0.0, 0.0, 1.0, 1.0, d],
                    4 => [1.0 - d, 0.0, 0.0, 1.0, 1.0, 1.0],
                    _ => [0.0, 0.0, 1.0 - d, 1.0, 1.0, 1.0],
                }
            };
            add(b);
        }
        Kind::Chest => {
            // 정품은 getCollisionBoundingBox 가 공유 bounds 를 그대로 써서 "마지막으로 조준한 상자" 모양이 된다.
            // 여기서는 그 상자를 조준했을 때 모양(setBlockBoundsBasedOnState)으로 고정.
            let b = if rid(0, -1) == id {
                [0.0625, 0.0, 0.0, 0.9375, 0.875, 0.9375]
            } else if rid(0, 1) == id {
                [0.0625, 0.0, 0.0625, 0.9375, 0.875, 1.0]
            } else if rid(-1, 0) == id {
                [0.0, 0.0, 0.0625, 0.9375, 0.875, 0.9375]
            } else if rid(1, 0) == id {
                [0.0625, 0.0, 0.0625, 1.0, 0.875, 0.9375]
            } else {
                [0.0625, 0.0, 0.0625, 0.9375, 0.875, 0.9375]
            };
            add(b);
        }
        _ => {
            for b in &st.boxes {
                add(*b);
            }
        }
    }
}

/// BlockStairs.addCollisionBoxesToList (aju): 반블록 바닥 + 주 계단 + (안쪽 모서리면) 추가 조각
fn stairs<B: BlockAccess + ?Sized>(w: &B, t: &PhysTable, x: i32, y: i32, z: i32, st: &StateInfo, add: &mut impl FnMut([f64; 6])) {
    let top = st.top;
    let facing = st.facing;
    // (계단인가, 같은 half, facing)
    let nb = |dx: i32, dz: i32| -> Option<u8> {
        let r = w.raw(x + dx, y, z + dz);
        if t.info(r).kind != Kind::Stairs {
            return None;
        }
        let s = t.state(r)?;
        if s.top != top {
            return None;
        }
        Some(s.facing)
    };
    // isSameStair: 계단 + 같은 half + 같은 facing
    let same = |dx: i32, dz: i32| nb(dx, dz) == Some(facing);
    const N: u8 = 2;
    const S: u8 = 3;
    const W: u8 = 4;
    const E: u8 = 5;
    // 바닥 반블록
    if top {
        add([0.0, 0.5, 0.0, 1.0, 1.0, 1.0]);
    } else {
        add([0.0, 0.0, 0.0, 1.0, 0.5, 1.0]);
    }
    let (y0, y1) = if top { (0.0, 0.5) } else { (0.5, 1.0) };
    // h(): 주 계단
    let (mut x0, mut x1, mut z0, mut z1) = (0.0, 1.0, 0.0, 0.5);
    let mut full = true;
    match facing {
        E => {
            x0 = 0.5;
            z1 = 1.0;
            match nb(1, 0) {
                Some(N) if !same(0, 1) => {
                    z1 = 0.5;
                    full = false;
                }
                Some(S) if !same(0, -1) => {
                    z0 = 0.5;
                    full = false;
                }
                _ => {}
            }
        }
        W => {
            x1 = 0.5;
            z1 = 1.0;
            match nb(-1, 0) {
                Some(N) if !same(0, 1) => {
                    z1 = 0.5;
                    full = false;
                }
                Some(S) if !same(0, -1) => {
                    z0 = 0.5;
                    full = false;
                }
                _ => {}
            }
        }
        S => {
            z0 = 0.5;
            z1 = 1.0;
            match nb(0, 1) {
                Some(W) if !same(1, 0) => {
                    x1 = 0.5;
                    full = false;
                }
                Some(E) if !same(-1, 0) => {
                    x0 = 0.5;
                    full = false;
                }
                _ => {}
            }
        }
        N => match nb(0, -1) {
            Some(W) if !same(1, 0) => {
                x1 = 0.5;
                full = false;
            }
            Some(E) if !same(-1, 0) => {
                x0 = 0.5;
                full = false;
            }
            _ => {}
        },
        _ => {}
    }
    add([x0, y0, z0, x1, y1, z1]);
    if !full {
        return;
    }
    // i(): 안쪽 모서리 추가 조각
    let (mut x0, mut x1, mut z0, mut z1) = (0.0, 0.5, 0.5, 1.0);
    let mut extra = false;
    match facing {
        E => match nb(-1, 0) {
            Some(N) if !same(0, -1) => {
                z0 = 0.0;
                z1 = 0.5;
                extra = true;
            }
            Some(S) if !same(0, 1) => {
                z0 = 0.5;
                z1 = 1.0;
                extra = true;
            }
            _ => {}
        },
        W => {
            if let Some(f) = nb(1, 0) {
                x0 = 0.5;
                x1 = 1.0;
                if f == N && !same(0, -1) {
                    z0 = 0.0;
                    z1 = 0.5;
                    extra = true;
                } else if f == S && !same(0, 1) {
                    z0 = 0.5;
                    z1 = 1.0;
                    extra = true;
                }
            }
        }
        S => {
            if let Some(f) = nb(0, -1) {
                z0 = 0.0;
                z1 = 0.5;
                if f == W && !same(-1, 0) {
                    extra = true;
                } else if f == E && !same(1, 0) {
                    x0 = 0.5;
                    x1 = 1.0;
                    extra = true;
                }
            }
        }
        N => {
            if let Some(f) = nb(0, 1) {
                if f == W && !same(-1, 0) {
                    extra = true;
                } else if f == E && !same(1, 0) {
                    x0 = 0.5;
                    x1 = 1.0;
                    extra = true;
                }
            }
        }
        _ => {}
    }
    if extra {
        add([x0, y0, z0, x1, y1, z1]);
    }
}

/// World.getCollidingBoundingBoxes 의 블록 부분 (엔티티 상자는 없음).
/// 세계 경계(adm.a(pk, aug) 814-880)는 경계 밖 칸을 배리어(afi.b, 꽉 찬 상자)로 친다 —
/// 상자 가운데가 경계에서 1칸 넘게 나가 있으면 모든 칸이 배리어라 그 자리에 붙잡힌다.
pub fn colliding_boxes<B: BlockAccess + ?Sized>(w: &B, bb: &Aabb, out: &mut Vec<Aabb>) {
    out.clear();
    let t = table();
    let x0 = floor(bb.min.x);
    let x1 = floor(bb.max.x + 1.0);
    let y0 = floor(bb.min.y);
    let y1 = floor(bb.max.y + 1.0);
    let z0 = floor(bb.min.z);
    let z1 = floor(bb.max.z + 1.0);
    let border = w.border();
    // adm.a(ams, pk): 경계 안쪽 판정은 엔티티 가운데(pk.s·pk.u)로, 안쪽이면 1칸 넓게 본다
    let inside = border.map_or(true, |(bx0, bx1, bz0, bz1)| {
        let cx = (bb.min.x + bb.max.x) / 2.0;
        let cz = (bb.min.z + bb.max.z) / 2.0;
        cx > bx0 - 1.0 && cx < bx1 + 1.0 && cz > bz0 - 1.0 && cz < bz1 + 1.0
    });
    for x in x0..x1 {
        for z in z0..z1 {
            let blocked = match border {
                // ams.a(cj): 이 칸이 경계 안이 아니면 배리어
                Some((bx0, bx1, bz0, bz1)) => !inside || !((x as f64) + 1.0 > bx0 && (x as f64) < bx1 && (z as f64) + 1.0 > bz0 && (z as f64) < bz1),
                None => false,
            };
            for y in y0 - 1..y1 {
                if blocked {
                    out.push(Aabb::new(x as f64, y as f64, z as f64, x as f64 + 1.0, y as f64 + 1.0, z as f64 + 1.0));
                } else {
                    add_boxes(w, t, x, y, z, bb, out);
                }
            }
        }
    }
}

/// MathHelper.floor_double
#[inline]
pub fn floor(v: f64) -> i32 {
    let i = v as i32;
    if v < i as f64 { i - 1 } else { i }
}
