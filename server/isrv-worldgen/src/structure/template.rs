//! ---- fix12s-struct ---- 1.12 구조물 틀 (정품 bcj Template · bch PlacementSettings · bcf BlockRotationProcessor · bcg TemplateManager ·
//! bbz StructureComponentTemplate). 틀(`assets/minecraft/structures/*.nbt`)은 정품 에셋이라 저장소에 없다 —
//! 서버 본체가 실행 때 사용자 PC 의 정품 jar 에서 읽어 [`set_loader`] 로 건넨다. 틀이 없으면 그 구조물은 짓지 않는다.
//!
//! 블록 상태: palette 의 이름+속성 → 1.12 id:meta 는 `data/states1122.txt` (정품 jar 덤프, tools/dump/StateDump1122.java).
//! 돌림·뒤집기(awt.a(atm)·awt.a(ary))도 같은 표의 R 줄.

use super::{BB, R};
use crate::WorldAccess;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

// ───────── NBT (압축 푼 바이너리) ─────────

#[derive(Clone, Debug, PartialEq)]
pub enum Nbt {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    Str(String),
    List(u8, Vec<Nbt>),
    Compound(Vec<(String, Nbt)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Nbt {
    pub fn get(&self, k: &str) -> Option<&Nbt> {
        match self {
            Nbt::Compound(v) => v.iter().find(|(n, _)| n == k).map(|(_, x)| x),
            _ => None,
        }
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            Nbt::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn int(&self) -> Option<i32> {
        match *self {
            Nbt::Byte(v) => Some(v as i32),
            Nbt::Short(v) => Some(v as i32),
            Nbt::Int(v) => Some(v),
            Nbt::Long(v) => Some(v as i32),
            _ => None,
        }
    }
    pub fn float(&self) -> Option<f64> {
        match *self {
            Nbt::Float(v) => Some(v as f64),
            Nbt::Double(v) => Some(v),
            _ => self.int().map(|v| v as f64),
        }
    }
    pub fn list(&self) -> &[Nbt] {
        match self {
            Nbt::List(_, v) => v,
            _ => &[],
        }
    }
    /// 겹침 키 넣기 (있으면 바꿈)
    pub fn set(&mut self, k: &str, v: Nbt) {
        if let Nbt::Compound(c) = self {
            if let Some(e) = c.iter_mut().find(|(n, _)| n == k) {
                e.1 = v;
            } else {
                c.push((k.to_string(), v));
            }
        }
    }
    pub fn remove(&mut self, k: &str) {
        if let Nbt::Compound(c) = self {
            c.retain(|(n, _)| n != k);
        }
    }

    /// 이름 붙은 맨 위 겹침 하나 (gi.a — 압축은 부른 쪽이 푼다)
    pub fn parse(b: &[u8]) -> Option<Nbt> {
        let mut i = 0;
        if *b.first()? != 10 {
            return None;
        }
        i += 1;
        let n = u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize;
        i += 2 + n;
        let (v, _) = read(b, i, 10, 0)?;
        Some(v)
    }
}

fn read(b: &[u8], mut i: usize, t: u8, depth: u32) -> Option<(Nbt, usize)> {
    if depth > 512 {
        return None;
    }
    macro_rules! take {
        ($n:expr) => {{
            let s = b.get(i..i + $n)?;
            i += $n;
            s
        }};
    }
    let v = match t {
        1 => Nbt::Byte(take!(1)[0] as i8),
        2 => Nbt::Short(i16::from_be_bytes(take!(2).try_into().ok()?)),
        3 => Nbt::Int(i32::from_be_bytes(take!(4).try_into().ok()?)),
        4 => Nbt::Long(i64::from_be_bytes(take!(8).try_into().ok()?)),
        5 => Nbt::Float(f32::from_be_bytes(take!(4).try_into().ok()?)),
        6 => Nbt::Double(f64::from_be_bytes(take!(8).try_into().ok()?)),
        7 => {
            let n = i32::from_be_bytes(take!(4).try_into().ok()?).max(0) as usize;
            Nbt::ByteArray(take!(n).iter().map(|&x| x as i8).collect())
        }
        8 => {
            let n = u16::from_be_bytes(take!(2).try_into().ok()?) as usize;
            Nbt::Str(String::from_utf8_lossy(take!(n)).into_owned())
        }
        9 => {
            let et = take!(1)[0];
            let n = i32::from_be_bytes(take!(4).try_into().ok()?).max(0) as usize;
            let mut v = Vec::with_capacity(n.min(1 << 16));
            for _ in 0..n {
                let (x, j) = read(b, i, et, depth + 1)?;
                i = j;
                v.push(x);
            }
            Nbt::List(et, v)
        }
        10 => {
            let mut v = Vec::new();
            loop {
                let tt = take!(1)[0];
                if tt == 0 {
                    break;
                }
                let n = u16::from_be_bytes(take!(2).try_into().ok()?) as usize;
                let name = String::from_utf8_lossy(take!(n)).into_owned();
                let (x, j) = read(b, i, tt, depth + 1)?;
                i = j;
                v.push((name, x));
            }
            Nbt::Compound(v)
        }
        11 => {
            let n = i32::from_be_bytes(take!(4).try_into().ok()?).max(0) as usize;
            let s = take!(n * 4);
            Nbt::IntArray(s.chunks(4).map(|c| i32::from_be_bytes(c.try_into().unwrap())).collect())
        }
        12 => {
            let n = i32::from_be_bytes(take!(4).try_into().ok()?).max(0) as usize;
            let s = take!(n * 8);
            Nbt::LongArray(s.chunks(8).map(|c| i64::from_be_bytes(c.try_into().unwrap())).collect())
        }
        _ => return None,
    };
    Some((v, i))
}

// ───────── 블록 상태 표 ─────────

struct States {
    /// 이름 → (id, 메타에 드는 속성들, (값들, meta) 목록)
    by_name: HashMap<String, (u16, Vec<String>, Vec<(Vec<String>, u16)>)>,
    /// state → [돌림90, 돌림180, 돌림270, 좌우, 앞뒤] 메타
    rot: HashMap<u16, [u16; 5]>,
}

fn states() -> &'static States {
    static S: OnceLock<States> = OnceLock::new();
    S.get_or_init(|| {
        let txt = include_str!("../../../../data/states1122.txt");
        let mut by_name: HashMap<String, (u16, Vec<String>, Vec<(Vec<String>, u16)>)> = HashMap::new();
        let mut by_id: HashMap<u16, String> = HashMap::new();
        let mut rot = HashMap::new();
        for l in txt.lines() {
            let f: Vec<&str> = l.split(' ').collect();
            match f.first() {
                Some(&"B") if f.len() == 4 => {
                    let id: u16 = f[2].parse().unwrap_or(0);
                    let keys = if f[3] == "-" { vec![] } else { f[3].split(',').map(str::to_string).collect() };
                    by_id.insert(id, f[1].to_string());
                    by_name.insert(f[1].to_string(), (id, keys, Vec::new()));
                }
                Some(&"S") if f.len() == 4 => {
                    let id: u16 = f[1].parse().unwrap_or(0);
                    let m: u16 = f[2].parse().unwrap_or(0);
                    let vals = if f[3] == "-" { vec![] } else { f[3].split(',').map(str::to_string).collect() };
                    if let Some(e) = by_id.get(&id).and_then(|n| by_name.get_mut(n)) {
                        e.2.push((vals, m));
                    }
                }
                Some(&"R") if f.len() == 8 => {
                    let n: Vec<u16> = f[1..].iter().map(|x| x.parse().unwrap_or(0)).collect();
                    let s = n[0] << 4 | n[1];
                    rot.insert(s, [n[0] << 4 | n[2], n[0] << 4 | n[3], n[0] << 4 | n[4], n[0] << 4 | n[5], n[0] << 4 | n[6]]);
                }
                _ => {}
            }
        }
        States { by_name, rot }
    })
}

/// ---- fix12s-struct ---- gj.a(fy, awt) NBTUtil.writeBlockState 의 이름·속성 (1.12 state → "minecraft:이름", [(속성, 값)])
/// 표에 없는 메타는 그 블록 첫 상태. 표에 없는 블록은 공기
pub fn state_name(st: u16) -> (String, Vec<(String, String)>) {
    let s = states();
    let (id, m) = (st >> 4, st & 15);
    for (name, (bid, keys, list)) in &s.by_name {
        if *bid != id {
            continue;
        }
        let vals = list.iter().find(|(_, mm)| *mm == m).or(list.first()).map(|(v, _)| v.clone()).unwrap_or_default();
        return (name.clone(), keys.iter().cloned().zip(vals).collect());
    }
    ("minecraft:air".into(), vec![])
}

/// gj.d(fy) NBTUtil.readBlockState → 1.12 state (id<<4|meta). 모르는 이름은 공기 (정품: 등록 안 된 블록 = 공기)
pub fn state_of(name: &str, props: &[(String, String)]) -> u16 {
    let s = states();
    let name = if name.contains(':') { name.to_string() } else { format!("minecraft:{name}") };
    let Some((id, keys, list)) = s.by_name.get(&name) else { return 0 };
    let want: Vec<Option<&str>> = keys.iter().map(|k| props.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())).collect();
    for (vals, m) in list {
        if vals.iter().zip(&want).all(|(v, w)| w.is_none_or(|w| w == v)) {
            return id << 4 | m;
        }
    }
    id << 4
}

/// atm Rotation (values() 순서 a 0 · b 90 · c 180 · d 270)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Rot {
    #[default]
    None,
    Cw90,
    Cw180,
    Ccw90,
}

impl Rot {
    pub const ALL: [Rot; 4] = [Rot::None, Rot::Cw90, Rot::Cw180, Rot::Ccw90];
    pub fn random(r: &mut R) -> Rot {
        Rot::ALL[r.next_int_n(4) as usize]
    }
    fn q(self) -> i32 {
        self as i32
    }
    /// atm.a(atm) add
    pub fn add(self, o: Rot) -> Rot {
        Rot::ALL[((self.q() + o.q()) % 4) as usize]
    }
    /// atm.a(int,int) rotate(값, 갈래 수)
    pub fn rotate_int(self, v: i32, n: i32) -> i32 {
        match self {
            Rot::Cw90 => (v + n / 4) % n,
            Rot::Cw180 => (v + n / 2) % n,
            Rot::Ccw90 => (v + n * 3 / 4) % n,
            Rot::None => v,
        }
    }
    /// atm.a(fa) rotate(EnumFacing) — 가로만 (super::Facing)
    pub fn facing(self, f: super::Facing) -> super::Facing {
        match self {
            Rot::Cw90 => f.rotate_y(),
            Rot::Cw180 => f.opposite(),
            Rot::Ccw90 => f.rotate_ccw(),
            Rot::None => f,
        }
    }
    pub fn name(self) -> &'static str {
        ["NONE", "CLOCKWISE_90", "CLOCKWISE_180", "COUNTERCLOCKWISE_90"][self as usize]
    }
}

/// ary Mirror (a 없음 · b LEFT_RIGHT · c FRONT_BACK)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mirror {
    #[default]
    None,
    LeftRight,
    FrontBack,
}

impl Mirror {
    /// ary.a(int,int) mirrorRotation
    pub fn mirror_int(self, v: i32, n: i32) -> i32 {
        let i = n / 2;
        let j = if v > i { v - n } else { v };
        match self {
            Mirror::FrontBack => (n - j) % n,
            Mirror::LeftRight => (i - j + n) % n,
            Mirror::None => v,
        }
    }
}

/// awt.a(ary) withMirror 다음 awt.a(atm) withRotation 의 메타
pub fn transform_state(s: u16, m: Mirror, r: Rot) -> u16 {
    let t = &states().rot;
    let mut s = s;
    if m != Mirror::None {
        if let Some(x) = t.get(&s) {
            s = x[if m == Mirror::LeftRight { 3 } else { 4 }];
        }
    }
    if r != Rot::None {
        if let Some(x) = t.get(&s) {
            s = x[r as usize - 1];
        }
    }
    s
}

/// bcj.b(et, ary, atm) getTransformedPos
pub fn transform_pos(p: (i32, i32, i32), m: Mirror, r: Rot) -> (i32, i32, i32) {
    let (mut x, y, mut z) = p;
    match m {
        Mirror::LeftRight => z = -z,
        Mirror::FrontBack => x = -x,
        Mirror::None => {}
    }
    match r {
        Rot::Ccw90 => (z, y, -x),
        Rot::Cw90 => (-z, y, x),
        Rot::Cw180 => (-x, y, -z),
        Rot::None => (x, y, z),
    }
}

/// bcj.a(bhe, ary, atm) 엔티티 자리
pub fn transform_vec(p: (f64, f64, f64), m: Mirror, r: Rot) -> (f64, f64, f64) {
    let (mut x, y, mut z) = p;
    match m {
        Mirror::LeftRight => z = 1.0 - z,
        Mirror::FrontBack => x = 1.0 - x,
        Mirror::None => {}
    }
    match r {
        Rot::Ccw90 => (z, y, 1.0 - x),
        Rot::Cw90 => (1.0 - z, y, x),
        Rot::Cw180 => (1.0 - x, y, 1.0 - z),
        Rot::None => (x, y, z),
    }
}

/// bcj.a(et, ary, atm, int, int) getZeroPositionWithTransform
pub fn zero_pos(p: (i32, i32, i32), m: Mirror, r: Rot, sx: i32, sz: i32) -> (i32, i32, i32) {
    let (sx, sz) = (sx - 1, sz - 1);
    let i = if m == Mirror::FrontBack { sx } else { 0 };
    let j = if m == Mirror::LeftRight { sz } else { 0 };
    let (dx, dz) = match r {
        Rot::Ccw90 => (j, sx - i),
        Rot::Cw90 => (sz - j, i),
        Rot::Cw180 => (sx - i, sz - j),
        Rot::None => (i, j),
    };
    (p.0 + dx, p.1, p.2 + dz)
}

// ───────── 틀 ─────────

pub const STRUCTURE_BLOCK: u16 = 255;
pub const STRUCTURE_VOID: u16 = 217;
const SKULL: u16 = 144;

#[derive(Clone, Debug)]
pub struct BlockInfo {
    pub pos: (i32, i32, i32),
    pub state: u16,
    pub nbt: Option<Nbt>,
}

#[derive(Clone, Debug)]
pub struct EntityInfo {
    pub pos: (f64, f64, f64),
    pub block_pos: (i32, i32, i32),
    pub nbt: Nbt,
}

#[derive(Clone, Debug, Default)]
pub struct Template {
    pub size: (i32, i32, i32),
    pub blocks: Vec<BlockInfo>,
    pub entities: Vec<EntityInfo>,
}

/// bch PlacementSettings
#[derive(Clone, Debug)]
pub struct Place {
    pub mirror: Mirror,
    pub rot: Rot,
    /// c ignoreEntities
    pub ignore_entities: bool,
    /// d replacedBlock (이 블록 id 는 놓지 않음)
    pub replaced: Option<u16>,
    /// f boundingBox
    pub bb: Option<BB>,
    /// g ignoreStructureBlock (기본 true)
    pub ignore_structure_block: bool,
    /// h integrity
    pub integrity: f32,
}

impl Default for Place {
    fn default() -> Self {
        Place { mirror: Mirror::None, rot: Rot::None, ignore_entities: false, replaced: None, bb: None, ignore_structure_block: true, integrity: 1.0 }
    }
}

/// 틀이 세울 엔티티 (세계 자리, 돌린 yaw, 그 밖 NBT 는 틀 그대로 — Pos·UUID 는 받는 쪽이 새로)
#[derive(Clone, Debug)]
pub struct EntitySpawn {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub nbt: Nbt,
}

fn wrap_deg(v: f32) -> f32 {
    let mut f = v % 360.0;
    if f >= 180.0 {
        f -= 360.0;
    }
    if f < -180.0 {
        f += 360.0;
    }
    f
}

/// bch.a(et) getRandom — 설정 난수가 없을 때 자리로 심은 Random
pub fn pos_random(x: i32, z: i32) -> R {
    let a = x.wrapping_mul(x).wrapping_mul(4987142).wrapping_add(x.wrapping_mul(5947611)) as i64;
    let b = (z.wrapping_mul(z) as i64).wrapping_mul(4392871);
    let c = z.wrapping_mul(389711) as i64;
    R::new(a.wrapping_add(b).wrapping_add(c) ^ 987234911)
}

/// java.util.HashMap 반복 순서 (키 hashCode 목록 → 넣은 순 색인). 칸 = (h ^ h>>>16) & (용량−1), 용량 16 에서 크기 > 0.75·용량 이면 두 배
pub fn java_hash_order(hashes: &[i32]) -> Vec<usize> {
    let mut cap = 16usize;
    while hashes.len() > cap * 3 / 4 {
        cap *= 2;
    }
    let mut v: Vec<usize> = (0..hashes.len()).collect();
    v.sort_by_key(|&i| {
        let h = hashes[i];
        let h = h ^ ((h as u32) >> 16) as i32;
        ((h as u32 as usize) & (cap - 1), i)
    });
    v
}

/// et.hashCode (fq Vec3i): (y + z·31)·31 + x
pub fn pos_hash(p: (i32, i32, i32)) -> i32 {
    (p.1.wrapping_add(p.2.wrapping_mul(31))).wrapping_mul(31).wrapping_add(p.0)
}

impl Template {
    /// bcj.b(fy) read
    pub fn from_nbt(t: &Nbt) -> Option<Template> {
        let sz: Vec<i32> = t.get("size")?.list().iter().filter_map(Nbt::int).collect();
        if sz.len() != 3 {
            return None;
        }
        let palette: Vec<u16> = t
            .get("palette")
            .map(|p| {
                p.list()
                    .iter()
                    .map(|e| {
                        let name = e.get("Name").and_then(Nbt::str).unwrap_or("minecraft:air");
                        let props: Vec<(String, String)> = match e.get("Properties") {
                            Some(Nbt::Compound(c)) => c.iter().filter_map(|(k, v)| v.str().map(|s| (k.clone(), s.to_string()))).collect(),
                            _ => vec![],
                        };
                        state_of(name, &props)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut blocks = Vec::new();
        for b in t.get("blocks").map(Nbt::list).unwrap_or(&[]) {
            let p: Vec<i32> = b.get("pos").map(Nbt::list).unwrap_or(&[]).iter().filter_map(Nbt::int).collect();
            if p.len() != 3 {
                continue;
            }
            let si = b.get("state").and_then(Nbt::int).unwrap_or(0);
            // bcj.a.a(int): 없는 번호 = 공기
            let state = palette.get(si as usize).copied().unwrap_or(0);
            blocks.push(BlockInfo { pos: (p[0], p[1], p[2]), state, nbt: b.get("nbt").cloned() });
        }
        let mut entities = Vec::new();
        for e in t.get("entities").map(Nbt::list).unwrap_or(&[]) {
            let p: Vec<f64> = e.get("pos").map(Nbt::list).unwrap_or(&[]).iter().filter_map(Nbt::float).collect();
            let bp: Vec<i32> = e.get("blockPos").map(Nbt::list).unwrap_or(&[]).iter().filter_map(Nbt::int).collect();
            let Some(n) = e.get("nbt") else { continue };
            if p.len() == 3 && bp.len() == 3 {
                entities.push(EntityInfo { pos: (p[0], p[1], p[2]), block_pos: (bp[0], bp[1], bp[2]), nbt: n.clone() });
            }
        }
        Some(Template { size: (sz[0], sz[1], sz[2]), blocks, entities })
    }

    /// bcj.a(atm) transformedSize
    pub fn size_t(&self, r: Rot) -> (i32, i32, i32) {
        match r {
            Rot::Ccw90 | Rot::Cw90 => (self.size.2, self.size.1, self.size.0),
            _ => self.size,
        }
    }

    /// bcj.a(bch, et, bch, et) calculateConnectedPos
    pub fn connected(a: &Place, pa: (i32, i32, i32), b: &Place, pb: (i32, i32, i32)) -> (i32, i32, i32) {
        let x = transform_pos(pa, a.mirror, a.rot);
        let y = transform_pos(pb, b.mirror, b.rot);
        (x.0 - y.0, x.1 - y.1, x.2 - y.2)
    }

    /// bcj.a(et, bch) getDataBlocks — 구조물 블록(DATA) 의 metadata, 정품 HashMap<et,String> 반복 순서로
    pub fn data_blocks(&self, pos: (i32, i32, i32), s: &Place) -> Vec<((i32, i32, i32), String)> {
        let mut out = Vec::new();
        for b in &self.blocks {
            let t = transform_pos(b.pos, s.mirror, s.rot);
            let p = (t.0 + pos.0, t.1 + pos.1, t.2 + pos.2);
            if s.bb.is_some_and(|bb| !bb.contains(p.0, p.1, p.2)) {
                continue;
            }
            if b.state >> 4 == STRUCTURE_BLOCK {
                if let Some(n) = &b.nbt {
                    if n.get("mode").and_then(Nbt::str) == Some("DATA") {
                        out.push((p, n.get("metadata").and_then(Nbt::str).unwrap_or("").to_string()));
                    }
                }
            }
        }
        let order = java_hash_order(&out.iter().map(|(p, _)| pos_hash(*p)).collect::<Vec<_>>());
        order.into_iter().map(|i| out[i].clone()).collect()
    }

    /// bcj.a(amu, et, bci, bch, int) addBlocksToWorld (처리기 = bcf: integrity 가 1 보다 작으면 nextFloat() <= integrity 인 블록만).
    /// `rng` = 설정의 Random (bch.i) — 없으면 bch.a(et) 자리 난수. 돌려주는 것 = 세울 엔티티 (ignore_entities 면 빔).
    /// 미확인: 둘째 고리의 이웃 알림(notifyNeighborsRespectDebug)·te.markDirty, 이미 있던 상자 비우기(barrier 거쳐 놓기)는 하지 않는다.
    pub fn place<W: WorldAccess>(&self, w: &mut W, pos: (i32, i32, i32), s: &Place, rng: Option<&mut R>) -> Vec<EntitySpawn> {
        if (self.blocks.is_empty() && (s.ignore_entities || self.entities.is_empty())) || self.size.0 < 1 || self.size.1 < 1 || self.size.2 < 1 {
            return Vec::new();
        }
        let mut own = None;
        let rng: Option<&mut R> = if s.integrity < 1.0 {
            Some(match rng {
                Some(r) => r,
                None => own.insert(pos_random(pos.0, pos.2)),
            })
        } else {
            None
        };
        let mut rng = rng;
        for b in &self.blocks {
            let t = transform_pos(b.pos, s.mirror, s.rot);
            let p = (t.0 + pos.0, t.1 + pos.1, t.2 + pos.2);
            // bcf.a: !(h >= 1) && !(nextFloat() <= h) → 버림
            if let Some(r) = rng.as_deref_mut() {
                if r.next_float() > s.integrity {
                    continue;
                }
            }
            let id = b.state >> 4;
            if s.replaced == Some(id) || (s.ignore_structure_block && id == STRUCTURE_BLOCK) {
                continue;
            }
            if s.bb.is_some_and(|bb| !bb.contains(p.0, p.1, p.2)) {
                continue;
            }
            if !(0..256).contains(&p.1) {
                continue;
            }
            let st = transform_state(b.state, s.mirror, s.rot);
            w.set_block(p.0, p.1, p.2, st);
            if let Some(n) = &b.nbt {
                let mut n = n.clone();
                n.set("x", Nbt::Int(p.0));
                n.set("y", Nbt::Int(p.1));
                n.set("z", Nbt::Int(p.2));
                // avj.a(ary)·a(atm): 머리(awy) 만 — 바닥에 선 머리(facing up = meta 1)의 Rot 16갈래
                if id == SKULL && st & 7 == 1 {
                    if let Some(rv) = n.get("Rot").and_then(Nbt::int) {
                        let v = s.rot.rotate_int(s.mirror.mirror_int(rv, 16), 16);
                        n.set("Rot", Nbt::Byte(v as i8));
                    }
                }
                w.set_tile(p.0, p.1, p.2, super::Tile::Nbt(n));
            }
        }
        let mut out = Vec::new();
        if !s.ignore_entities {
            for e in &self.entities {
                let t = transform_pos(e.block_pos, s.mirror, s.rot);
                let bp = (t.0 + pos.0, t.1 + pos.1, t.2 + pos.2);
                if s.bb.is_some_and(|bb| !bb.contains(bp.0, bp.1, bp.2)) {
                    continue;
                }
                let v = transform_vec(e.pos, s.mirror, s.rot);
                let (x, y, z) = (v.0 + pos.0 as f64, v.1 + pos.1 as f64, v.2 + pos.2 as f64);
                let rot: Vec<f64> = e.nbt.get("Rotation").map(Nbt::list).unwrap_or(&[]).iter().filter_map(Nbt::float).collect();
                let (yaw, pitch) = (rot.first().copied().unwrap_or(0.0) as f32, rot.get(1).copied().unwrap_or(0.0) as f32);
                // vg.a(ary) getMirroredYaw + (v − vg.a(atm) getRotatedYaw)
                let f = wrap_deg(yaw);
                let mirrored = match s.mirror {
                    Mirror::LeftRight => -f,
                    Mirror::FrontBack => 180.0 - f,
                    Mirror::None => f,
                };
                let rotated = f + [0.0, 90.0, 180.0, 270.0][s.rot as usize];
                out.push(EntitySpawn { x, y, z, yaw: mirrored + (yaw - rotated), pitch, nbt: e.nbt.clone() });
            }
        }
        out
    }
}

// ───────── 틀 관리자 (bcg) ─────────

type Loader = Box<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;
static LOADER: OnceLock<Loader> = OnceLock::new();

fn cache() -> &'static Mutex<HashMap<String, Option<Arc<Template>>>> {
    static C: OnceLock<Mutex<HashMap<String, Option<Arc<Template>>>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// 서버 본체가 한 번 건넨다: 틀 이름(`endcity/base_floor`) → 압축 푼 NBT 바이트 (정품 jar 의 `assets/minecraft/structures/<이름>.nbt`)
pub fn set_loader(f: Loader) {
    let _ = LOADER.set(f);
}

/// 시험용: 틀 하나를 바로 넣는다
pub fn insert(name: &str, t: Template) {
    cache().lock().unwrap().insert(name.to_string(), Some(Arc::new(t)));
}

/// bcg.a(MinecraftServer, nf) getTemplate — 없으면 None (정품은 빈 틀을 만든다: 여기선 그 구조물을 짓지 않는 쪽으로 쓴다)
pub fn get(name: &str) -> Option<Arc<Template>> {
    if let Some(t) = cache().lock().unwrap().get(name) {
        return t.clone();
    }
    let t = LOADER.get().and_then(|f| f(name)).and_then(|b| Nbt::parse(&b)).and_then(|n| Template::from_nbt(&n)).map(Arc::new);
    if t.is_none() {
        eprintln!("[isrv-worldgen] 구조물 틀 {name} 을 못 읽음 (정품 1.12.2 jar 없음?) — 그 구조물은 건너뜀");
    }
    cache().lock().unwrap().insert(name.to_string(), t.clone());
    t
}

/// 틀 묶음이 모두 있나 (하나라도 없으면 그 구조물을 통째로 건너뛴다)
pub fn all_present(names: &[&str]) -> bool {
    names.iter().all(|n| get(n).is_some())
}

// ───────── bbz StructureComponentTemplate ─────────

/// 틀 조각 하나 (bbz: a 틀 · b 설정 · c 틀 자리 · l 상자 · m componentType)
#[derive(Clone, Debug)]
pub struct TPiece {
    pub name: String,
    pub tpl: Arc<Template>,
    pub place: Place,
    pub pos: (i32, i32, i32),
    pub bb: BB,
    pub ty: i32,
}

impl TPiece {
    /// bbz.a(bcj, et, bch) setup + b() setBoundingBoxFromTemplate (정품 그대로 x·z 끝이 크기만큼 — 한 칸 넓다)
    pub fn new(name: &str, tpl: Arc<Template>, pos: (i32, i32, i32), place: Place) -> TPiece {
        let sz = tpl.size_t(place.rot);
        let mut bb = BB::new(0, 0, 0, sz.0, sz.1 - 1, sz.2);
        match place.rot {
            Rot::Cw90 => bb.offset(-sz.0, 0, 0),
            Rot::Ccw90 => bb.offset(0, 0, -sz.2),
            Rot::Cw180 => bb.offset(-sz.0, 0, -sz.2),
            Rot::None => {}
        }
        // 뒤집기 갈래 (fa.e WEST·fa.f? — 정품 bbz.b): 쓰는 구조물(대저택)만 — 아래 mirror_offset
        let (mx, mz) = mirror_offset(place.mirror, place.rot, sz);
        bb.offset(mx, 0, mz);
        bb.offset(pos.0, pos.1, pos.2);
        TPiece { name: name.to_string(), tpl, place, pos, bb, ty: 0 }
    }
    /// bbz.a(int,int,int) offset (상자와 틀 자리)
    pub fn offset(&mut self, dx: i32, dy: i32, dz: i32) {
        self.bb.offset(dx, dy, dz);
        self.pos = (self.pos.0 + dx, self.pos.1 + dy, self.pos.2 + dz);
    }
    /// bbz.a(amu, Random, bbg) addComponentParts: 틀 놓기(flags 18) → 데이터 표시마다 `data(이름, 자리, w, r, 상자)`
    pub fn generate<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, sbb: &BB, data: &mut dyn FnMut(&TPiece, &str, (i32, i32, i32), &mut W, &mut R, &BB)) -> Vec<EntitySpawn> {
        self.place.bb = Some(*sbb);
        let out = self.tpl.place(w, self.pos, &self.place, None);
        for (p, name) in self.tpl.data_blocks(self.pos, &self.place) {
            data(self, &name, p, w, r, sbb);
        }
        out
    }
}

/// bbz.b() 의 뒤집기 갈래: FRONT_BACK(c) 이면 x 쪽, LEFT_RIGHT(b) 이면 z 쪽으로 크기만큼 (돌림에 따라 방향이 바뀜)
fn mirror_offset(m: Mirror, r: Rot, sz: (i32, i32, i32)) -> (i32, i32) {
    // fa: c NORTH(0,0,-1) d SOUTH(0,0,1) e WEST(-1,0,0) f EAST(1,0,0); r.a(fa) = 돌림 적용
    use super::Facing::*;
    let mv = |f: super::Facing, n: i32| (f.dx() * n, f.dz() * n);
    match m {
        Mirror::None => (0, 0),
        Mirror::FrontBack => {
            if r == Rot::Cw90 || r == Rot::Ccw90 {
                mv(r.facing(West), sz.2)
            } else if r == Rot::Cw180 {
                mv(East, sz.0)
            } else {
                mv(West, sz.0)
            }
        }
        Mirror::LeftRight => {
            if r == Rot::Cw90 || r == Rot::Ccw90 {
                mv(r.facing(North), sz.0)
            } else if r == Rot::Cw180 {
                mv(South, sz.2)
            } else {
                mv(North, sz.2)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_table_reads() {
        // 보라 계단 facing=north,half=top → 203:7, 정품 R 줄로 돌림
        let s = state_of("minecraft:purpur_stairs", &[("facing".into(), "north".into()), ("half".into(), "top".into()), ("shape".into(), "straight".into())]);
        assert_eq!(s, 203 << 4 | 7);
        assert_eq!(state_of("minecraft:air", &[]), 0);
        assert_eq!(state_of("minecraft:end_bricks", &[]), 206 << 4);
        // 참나무 계단 meta 0(east) → 돌림90 = 2(south)… 정품 덤프 R 53 0 2 1 3 0 1
        assert_eq!(transform_state(53 << 4, Mirror::None, Rot::Cw90), 53 << 4 | 2);
        assert_eq!(transform_state(53 << 4, Mirror::FrontBack, Rot::None), 53 << 4 | 1);
    }

    #[test]
    fn transforms_match_bcj() {
        assert_eq!(transform_pos((1, 2, 3), Mirror::None, Rot::Cw90), (-3, 2, 1));
        assert_eq!(transform_pos((1, 2, 3), Mirror::None, Rot::Ccw90), (3, 2, -1));
        assert_eq!(transform_pos((1, 2, 3), Mirror::LeftRight, Rot::Cw180), (-1, 2, 3));
        assert_eq!(zero_pos((0, 0, 0), Mirror::None, Rot::Cw90, 5, 7), (6, 0, 0));
        assert_eq!(Rot::Cw90.add(Rot::Cw180), Rot::Ccw90);
        assert_eq!(Mirror::LeftRight.mirror_int(4, 16), 4);
        assert_eq!(Mirror::FrontBack.mirror_int(4, 16), 12);
    }

    #[test]
    fn nbt_roundtrip_small() {
        // {size:[1,1,1], palette:[{Name:"minecraft:stone"}], blocks:[{pos:[0,0,0],state:0}], entities:[]}
        let mut b = vec![10, 0, 0];
        let name = |b: &mut Vec<u8>, t: u8, n: &str| {
            b.push(t);
            b.extend((n.len() as u16).to_be_bytes());
            b.extend(n.as_bytes());
        };
        name(&mut b, 9, "size");
        b.push(3);
        b.extend(3i32.to_be_bytes());
        for _ in 0..3 {
            b.extend(1i32.to_be_bytes());
        }
        name(&mut b, 9, "palette");
        b.push(10);
        b.extend(1i32.to_be_bytes());
        name(&mut b, 8, "Name");
        b.extend(15u16.to_be_bytes());
        b.extend(b"minecraft:stone");
        b.push(0);
        name(&mut b, 9, "blocks");
        b.push(10);
        b.extend(1i32.to_be_bytes());
        name(&mut b, 9, "pos");
        b.push(3);
        b.extend(3i32.to_be_bytes());
        for _ in 0..3 {
            b.extend(0i32.to_be_bytes());
        }
        name(&mut b, 3, "state");
        b.extend(0i32.to_be_bytes());
        b.push(0);
        b.push(0);
        let t = Template::from_nbt(&Nbt::parse(&b).unwrap()).unwrap();
        assert_eq!(t.size, (1, 1, 1));
        assert_eq!(t.blocks[0].state, 1 << 4);
    }
}
