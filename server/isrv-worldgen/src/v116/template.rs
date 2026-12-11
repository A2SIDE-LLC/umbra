//! 1.16.5 구조물 틀(.nbt) — 정품 ctb StructureTemplate (b(md) 읽기 · a(bsk,fx,fx,csx,Random,int) placeInWorld · a(fx,bzm,fx,byg) 상자).
//!
//! 틀 파일은 정품 jar 의 data/minecraft/structures/<이름>.nbt 를 **실행 중에** 읽는다 (커밋 안 함).
//! 서버가 `set_source` 로 「이름 → 풀린 NBT 바이트」 함수를 넣는다. 없으면 틀 구조물은 건너뛴다.
//!
//! 정품과 다른 점 (미확인):
//! - 정품 StructureManager 는 옛 DataVersion 틀에 DataFixer 를 돌린다 — 여기서는 안 돌린다 (모르는 블록 이름은 공기).
//! - 놓은 뒤 updateShapeAtEdge·Block.updateFromNeighbourShapes (울타리·계단 이음) 를 하지 않는다.
//! - 물 퍼짐 고리 (흐르는 물 칸의 placeLiquid 재시도) 를 하지 않는다. 물 원천 칸에 놓인 waterlogged 블록만 잠긴다.
//! - 블록 상태 회전·뒤집기는 속성 이름(facing·axis·rotation·north/east/south/west·shape) 으로 일반 처리.

use super::deco::P;
use super::states::{self, S};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

// ───────── NBT ─────────

#[derive(Clone, Debug)]
pub enum Nbt {
    Num(f64),
    Long(i64),
    Bytes(Vec<u8>),
    Str(String),
    List(Vec<Nbt>),
    Comp(Vec<(String, Nbt)>),
    Ints(Vec<i32>),
    Longs(Vec<i64>),
}

impl Nbt {
    pub fn get(&self, k: &str) -> Option<&Nbt> {
        match self {
            Nbt::Comp(v) => v.iter().find(|(n, _)| n == k).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn str(&self) -> &str {
        match self {
            Nbt::Str(s) => s,
            _ => "",
        }
    }
    pub fn int(&self) -> i32 {
        match self {
            Nbt::Num(v) => *v as i32,
            Nbt::Long(v) => *v as i32,
            _ => 0,
        }
    }
    pub fn list(&self) -> &[Nbt] {
        match self {
            Nbt::List(v) => v,
            _ => &[],
        }
    }
}

struct Rd<'a> {
    b: &'a [u8],
    i: usize,
}

impl Rd<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let v = self.b.get(self.i..self.i + n)?;
        self.i += n;
        Some(v)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn i16(&mut self) -> Option<i16> {
        Some(i16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }
    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }
    fn i64(&mut self) -> Option<i64> {
        Some(i64::from_be_bytes(self.take(8)?.try_into().ok()?))
    }
    fn s(&mut self) -> Option<String> {
        let n = self.i16()? as u16 as usize;
        Some(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    fn tag(&mut self, t: u8, depth: u32) -> Option<Nbt> {
        if depth > 64 {
            return None;
        }
        Some(match t {
            1 => Nbt::Num(self.u8()? as i8 as f64),
            2 => Nbt::Num(self.i16()? as f64),
            3 => Nbt::Num(self.i32()? as f64),
            4 => Nbt::Long(self.i64()?),
            5 => Nbt::Num(f32::from_bits(self.i32()? as u32) as f64),
            6 => Nbt::Num(f64::from_bits(self.i64()? as u64)),
            7 => {
                let n = self.i32()?.max(0) as usize;
                Nbt::Bytes(self.take(n)?.to_vec())
            }
            8 => Nbt::Str(self.s()?),
            9 => {
                let et = self.u8()?;
                let n = self.i32()?.max(0) as usize;
                let mut v = Vec::with_capacity(n.min(65536));
                for _ in 0..n {
                    v.push(self.tag(et, depth + 1)?);
                }
                Nbt::List(v)
            }
            10 => {
                let mut v = Vec::new();
                loop {
                    let ct = self.u8()?;
                    if ct == 0 {
                        break;
                    }
                    let k = self.s()?;
                    v.push((k, self.tag(ct, depth + 1)?));
                }
                Nbt::Comp(v)
            }
            11 => {
                let n = self.i32()?.max(0) as usize;
                let mut v = Vec::with_capacity(n.min(65536));
                for _ in 0..n {
                    v.push(self.i32()?);
                }
                Nbt::Ints(v)
            }
            12 => {
                let n = self.i32()?.max(0) as usize;
                let mut v = Vec::with_capacity(n.min(65536));
                for _ in 0..n {
                    v.push(self.i64()?);
                }
                Nbt::Longs(v)
            }
            _ => return None,
        })
    }
}

/// 풀린(gzip 아님) NBT 바이트 → 뿌리 복합 태그
pub fn parse_nbt(b: &[u8]) -> Option<Nbt> {
    let mut r = Rd { b, i: 0 };
    let t = r.u8()?;
    r.s()?;
    r.tag(t, 0)
}

// ───────── 틀 ─────────

#[derive(Clone, Debug)]
pub struct Info {
    pub pos: P,
    pub state: S,
    /// 블록 엔티티 NBT 의 id (있을 때) — 상자 등
    pub nbt_id: Option<String>,
    /// structure_block 의 mode·metadata (DATA 표시용)
    pub data: Option<(String, String)>,
    /// 블록 NBT 전체 (지그소 name·target·pool·final_state·joint, 상자 LootTable …)
    pub tag: Option<Nbt>,
}

#[derive(Clone, Debug)]
pub struct EntInfo {
    pub pos: (f64, f64, f64),
    pub block_pos: P,
    pub id: String,
    pub nbt: crate::structure::template::Nbt,
}

pub struct Template {
    pub size: P,
    pub palettes: Vec<Vec<Info>>,
    pub entities: Vec<EntInfo>,
}

type SourceFn = Box<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;
static SOURCE: OnceLock<SourceFn> = OnceLock::new();
static CACHE: OnceLock<Mutex<HashMap<String, Option<Arc<Template>>>>> = OnceLock::new();

/// 서버가 한 번 넣는다: "shipwreck/with_mast" → 풀린 NBT 바이트
pub fn set_source(f: SourceFn) {
    let _ = SOURCE.set(f);
}

pub fn available() -> bool {
    SOURCE.get().is_some()
}

/// 틀 읽기 (캐시). 원천이 없거나 파일이 없으면 None
pub fn get(name: &str) -> Option<Arc<Template>> {
    let src = SOURCE.get()?;
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(t) = cache.lock().unwrap().get(name) {
        return t.clone();
    }
    let t = src(name).and_then(|b| parse_nbt(&b)).and_then(|n| load(&n)).map(Arc::new);
    cache.lock().unwrap().insert(name.to_string(), t.clone());
    t
}

fn ints(n: Option<&Nbt>) -> Option<P> {
    let l = n?.list();
    if l.len() < 3 {
        return None;
    }
    Some((l[0].int(), l[1].int(), l[2].int()))
}

/// ctb.b(md) + ctb.a(mj, mj) — 팔레트마다 블록 목록, (y, x, z) 정렬 후 「막힌 블록 → nbt 블록 → 나머지」 차례
fn load(n: &Nbt) -> Option<Template> {
    let size = ints(n.get("size"))?;
    let blocks = n.get("blocks")?.list();
    let pals: Vec<&[Nbt]> = if let Some(p) = n.get("palettes") {
        p.list().iter().map(|x| x.list()).collect()
    } else {
        vec![n.get("palette")?.list()]
    };
    let mut palettes = Vec::new();
    for pal in pals {
        let ids: Vec<S> = pal
            .iter()
            .map(|e| {
                let name = e.get("Name").map(|x| x.str()).unwrap_or("minecraft:air");
                let props: Vec<(&str, &str)> = match e.get("Properties") {
                    Some(Nbt::Comp(v)) => v.iter().map(|(k, v)| (k.as_str(), v.str())).collect(),
                    _ => Vec::new(),
                };
                states::state(name, &props)
            })
            .collect();
        let (mut full, mut nbt, mut rest) = (Vec::new(), Vec::new(), Vec::new());
        for b in blocks {
            let Some(pos) = ints(b.get("pos")) else { continue };
            let st = b.get("state").map(|x| x.int()).unwrap_or(0) as usize;
            let state = ids.get(st).copied().unwrap_or(0);
            let tag = b.get("nbt");
            let info = Info {
                pos,
                state,
                nbt_id: tag.and_then(|t| t.get("id")).map(|x| x.str().to_string()),
                data: tag.and_then(|t| {
                    let m = t.get("mode")?.str().to_string();
                    let d = t.get("metadata").map(|x| x.str().to_string()).unwrap_or_default();
                    Some((m, d))
                }),
                tag: tag.cloned(),
            };
            if tag.is_some() {
                nbt.push(info);
            } else if states::full_collision(state) {
                // ctb.a(c, …): !hasBlockEntity && isCollisionShapeFullBlock → 첫 목록, 아니면 셋째 (블록 엔티티 여부는 nbt 로만 — 미확인)
                full.push(info);
            } else {
                rest.push(info);
            }
        }
        let key = |i: &Info| (i.pos.1, i.pos.0, i.pos.2);
        full.sort_by_key(key);
        nbt.sort_by_key(key);
        rest.sort_by_key(key);
        let mut v = full;
        v.extend(rest);
        v.extend(nbt);
        palettes.push(v);
    }
    let mut entities = Vec::new();
    if let Some(ents) = n.get("entities") {
        for e in ents.list() {
            let Some(nbt_raw) = e.get("nbt") else { continue };
            let id = nbt_raw.get("id").map(|x| x.str()).unwrap_or("");
            if id.is_empty() {
                continue;
            }
            let pos = match e.get("pos").map(|x| x.list()) {
                Some(l) if l.len() >= 3 => {
                    let f = |v: &Nbt| match *v {
                        Nbt::Num(x) => x,
                        Nbt::Long(x) => x as f64,
                        _ => 0.0,
                    };
                    (f(&l[0]), f(&l[1]), f(&l[2]))
                }
                _ => continue,
            };
            let block_pos = ints(e.get("blockPos")).unwrap_or((pos.0.floor() as i32, pos.1.floor() as i32, pos.2.floor() as i32));
            entities.push(EntInfo { pos, block_pos, id: id.to_string(), nbt: to_struct_nbt(nbt_raw) });
        }
    }
    Some(Template { size, palettes, entities })
}

/// v116::template::Nbt → structure::template::Nbt (엔티티 소환용)
pub fn to_struct_nbt(n: &Nbt) -> crate::structure::template::Nbt {
    use crate::structure::template::Nbt as S;
    match n {
        Nbt::Num(v) => {
            if v.fract() == 0.0 && *v >= i32::MIN as f64 && *v <= i32::MAX as f64 {
                S::Int(*v as i32)
            } else {
                S::Double(*v)
            }
        }
        Nbt::Long(v) => S::Long(*v),
        Nbt::Bytes(v) => S::ByteArray(v.iter().map(|&b| b as i8).collect()),
        Nbt::Str(s) => S::Str(s.clone()),
        Nbt::List(v) => {
            let items: Vec<S> = v.iter().map(to_struct_nbt).collect();
            let elem_ty = match items.first() {
                Some(S::Byte(_)) => 1,
                Some(S::Short(_)) => 2,
                Some(S::Int(_)) => 3,
                Some(S::Long(_)) => 4,
                Some(S::Float(_)) => 5,
                Some(S::Double(_)) => 6,
                Some(S::ByteArray(_)) => 7,
                Some(S::Str(_)) => 8,
                Some(S::List(..)) => 9,
                Some(S::Compound(_)) => 10,
                Some(S::IntArray(_)) => 11,
                Some(S::LongArray(_)) => 12,
                None => 0,
            };
            S::List(elem_ty, items)
        }
        Nbt::Comp(v) => S::Compound(v.iter().map(|(k, x)| (k.clone(), to_struct_nbt(x))).collect()),
        Nbt::Ints(v) => S::IntArray(v.clone()),
        Nbt::Longs(v) => S::LongArray(v.clone()),
    }
}

// ───────── 회전·뒤집기 ─────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rot {
    None,
    Cw90,
    Cw180,
    Ccw90,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mirror {
    None,
    LeftRight,
    FrontBack,
}

impl Rot {
    /// bzm.values()[n]
    pub fn from(n: i32) -> Rot {
        [Rot::None, Rot::Cw90, Rot::Cw180, Rot::Ccw90][n as usize & 3]
    }
    fn turns(self) -> usize {
        match self {
            Rot::None => 0,
            Rot::Cw90 => 1,
            Rot::Cw180 => 2,
            Rot::Ccw90 => 3,
        }
    }
}

/// ctb.a(fx, byg, bzm, fx) transform
pub fn transform(p: P, m: Mirror, r: Rot, pivot: P) -> P {
    let (mut x, y, mut z) = p;
    match m {
        Mirror::LeftRight => z = -z,
        Mirror::FrontBack => x = -x,
        Mirror::None => {}
    }
    let (px, pz) = (pivot.0, pivot.2);
    match r {
        Rot::Ccw90 => (px - pz + z, y, px + pz - x),
        Rot::Cw90 => (px + pz - z, y, pz - px + x),
        Rot::Cw180 => (px + px - x, y, pz + pz - z),
        Rot::None => (x, y, z),
    }
}

/// ctb.a(dck, byg, bzm, fx) transform (엔티티 실수 좌표)
pub fn transform_pos_f64(p: (f64, f64, f64), r: Rot, m: Mirror, pivot: P) -> (f64, f64, f64) {
    let (mut x, y, mut z) = p;
    match m {
        Mirror::LeftRight => z = 1.0 - z,
        Mirror::FrontBack => x = 1.0 - x,
        Mirror::None => {}
    }
    let (px, pz) = (pivot.0 as f64, pivot.2 as f64);
    match r {
        Rot::Ccw90 => (px - pz + z, y, px + pz + 1.0 - x),
        Rot::Cw90 => (px + pz + 1.0 - z, y, pz - px + x),
        Rot::Cw180 => (px + px + 1.0 - x, y, pz + pz + 1.0 - z),
        Rot::None => (x, y, z),
    }
}

/// (x0,y0,z0,x1,y1,z1) — ctb.a(fx, bzm, fx, byg)
pub type BB = (i32, i32, i32, i32, i32, i32);

pub fn bbox(t: &Template, pos: P, r: Rot, pivot: P, m: Mirror) -> BB {
    let sz = if matches!(r, Rot::Cw90 | Rot::Ccw90) { (t.size.2, t.size.1, t.size.0) } else { t.size };
    let (px, pz) = (pivot.0, pivot.2);
    let (a, b, c) = (sz.0 - 1, sz.1 - 1, sz.2 - 1);
    let mut bb = match r {
        Rot::Ccw90 => (px - pz, 0, px + pz - c, px - pz + a, b, px + pz),
        Rot::Cw90 => (px + pz - a, 0, pz - px, px + pz, b, pz - px + c),
        Rot::Cw180 => (px + px - a, 0, pz + pz - c, px + px, b, pz + pz),
        Rot::None => (0, 0, 0, a, b, c),
    };
    // ctb.a(bzm,int,int,cra,gc,gc) 뒤집기 보정
    let shift = |r: Rot, d1: (i32, i32), d2: (i32, i32), n2: i32, n3: i32| -> (i32, i32) {
        let rot = |d: (i32, i32), r: Rot| match r {
            Rot::Cw90 => (-d.1, d.0),
            Rot::Ccw90 => (d.1, -d.0),
            Rot::Cw180 => (-d.0, -d.1),
            Rot::None => d,
        };
        if r == Rot::Cw90 || r == Rot::Ccw90 {
            let d = rot(d1, r);
            (d.0 * n3, d.1 * n3)
        } else if r == Rot::Cw180 {
            (d2.0 * n2, d2.1 * n2)
        } else {
            (d1.0 * n2, d1.1 * n2)
        }
    };
    let off = match m {
        // gc.c NORTH (0,-1) · gc.d SOUTH (0,1)
        Mirror::LeftRight => shift(r, (0, -1), (0, 1), c, a),
        // gc.e WEST (-1,0) · gc.f EAST (1,0)
        Mirror::FrontBack => shift(r, (-1, 0), (1, 0), a, c),
        Mirror::None => (0, 0),
    };
    bb.0 += off.0;
    bb.3 += off.0;
    bb.2 += off.1;
    bb.5 += off.1;
    (bb.0 + pos.0, bb.1 + pos.1, bb.2 + pos.2, bb.3 + pos.0, bb.4 + pos.1, bb.5 + pos.2)
}

const HZ: [&str; 4] = ["north", "east", "south", "west"];

fn hrot(d: &str, turns: usize) -> &'static str {
    match HZ.iter().position(|h| *h == d) {
        Some(i) => HZ[(i + turns) % 4],
        None => match d {
            "up" => "up",
            "down" => "down",
            _ => "north",
        },
    }
}

fn hmirror(d: &str, m: Mirror) -> &'static str {
    match (m, d) {
        (Mirror::LeftRight, "north") => "south",
        (Mirror::LeftRight, "south") => "north",
        (Mirror::FrontBack, "east") => "west",
        (Mirror::FrontBack, "west") => "east",
        _ => hrot(d, 0),
    }
}

/// 레일 shape 의 방향 하나씩 옮기기 (bza RailBlock·cae PoweredRailBlock .a(bzm)/.a(byg) 표와 같은 결과)
fn rail_shape(v: &str, f: &dyn Fn(&str) -> &'static str) -> &'static str {
    const ALL: [&str; 10] = [
        "north_south", "east_west", "ascending_east", "ascending_west", "ascending_north", "ascending_south",
        "south_east", "south_west", "north_west", "north_east",
    ];
    if let Some(d) = v.strip_prefix("ascending_") {
        let n = f(d);
        return ALL.iter().find(|s| s.strip_prefix("ascending_") == Some(n)).copied().unwrap_or("north_south");
    }
    let mut it = v.split('_');
    let (a, b) = (f(it.next().unwrap_or("north")), f(it.next().unwrap_or("south")));
    ALL.iter()
        .find(|s| !s.starts_with("ascending") && {
            let mut q = s.split('_');
            let (x, y) = (q.next().unwrap(), q.next().unwrap());
            (x == a && y == b) || (x == b && y == a)
        })
        .copied()
        .unwrap_or("north_south")
}

fn is_rail(s: S) -> bool {
    matches!(states::block_name(s), "rail" | "powered_rail" | "detector_rail" | "activator_rail")
}

/// ceh.a(byg) 뒤집기 → .a(bzm) 회전 (ctb.a: var19.b.a(mirror).a(rotation)).
/// 블록별 특례: 계단(ccc.a(byg) 모양 좌우), 문(경첩 바꿈), 상자(종류 좌우), 레일(shape). 그 밖은 facing·이음·axis·rotation 일반 처리 (미확인: 드문 블록)
pub fn rotate_state(s: S, m: Mirror, r: Rot) -> S {
    let mut s = s;
    if m != Mirror::None {
        let name = states::block_name(s);
        if is_rail(s) {
            if let Some(v) = states::prop(s, "shape") {
                s = states::with(s, "shape", rail_shape(v, &|d| hmirror(d, m)));
            }
        } else if name.ends_with("_stairs") {
            // ccc StairBlock.a(byg): 미러 축과 facing 축이 같을 때만 180° 돌리고 모양 좌우를 바꾼다
            let f = states::prop(s, "facing").unwrap_or("north");
            let fz = f == "north" || f == "south";
            if (m == Mirror::LeftRight && fz) || (m == Mirror::FrontBack && !fz) {
                s = states::with(s, "facing", hrot(f, 2));
                let sh = states::prop(s, "shape").unwrap_or("straight");
                let ns = match sh {
                    "inner_left" => "inner_right",
                    "inner_right" => "inner_left",
                    "outer_left" => "outer_right",
                    "outer_right" => "outer_left",
                    o => o,
                };
                s = states::with(s, "shape", ns);
            }
        } else {
            let before = states::prop(s, "facing");
            s = map_dirs(s, |d| hmirror(d, m));
            if let Some(v) = states::prop(s, "rotation") {
                // byg.a(int,16): FRONT_BACK (16-r)%16 · LEFT_RIGHT (8-r+16)%16
                let n: i32 = v.parse().unwrap_or(0);
                let k = if m == Mirror::LeftRight { (24 - n) % 16 } else { (16 - n) % 16 };
                s = states::with_i(s, "rotation", k);
            }
            if name.ends_with("_door") {
                // bwj DoorBlock.a(byg): 회전 + 경첩 바꿈
                let h = if states::prop(s, "hinge") == Some("left") { "right" } else { "left" };
                s = states::with(s, "hinge", h);
            } else if (name == "chest" || name == "trapped_chest") && before.is_some() {
                // bve ChestBlock.a(byg): 종류 반대 (single 은 그대로)
                let t = match states::prop(s, "type") {
                    Some("left") => "right",
                    Some("right") => "left",
                    _ => "single",
                };
                s = states::with(s, "type", t);
            }
        }
    }
    let t = r.turns();
    if t != 0 {
        if let Some(o) = states::prop(s, "orientation") {
            // bxr JigsawBlock.a(bzm): FrontAndTop 의 두 방향을 같이 돌림
            let (f, tp) = o.split_once('_').unwrap_or(("north", "up"));
            let n = format!("{}_{}", hrot(f, t), hrot(tp, t));
            return states::with(s, "orientation", &n);
        }
        if is_rail(s) {
            if let Some(v) = states::prop(s, "shape") {
                s = states::with(s, "shape", rail_shape(v, &|d| hrot(d, t)));
            }
            return s;
        }
        s = map_dirs(s, |d| hrot(d, t));
        if t % 2 == 1 {
            if let Some(a) = states::prop(s, "axis") {
                let b = match a {
                    "x" => "z",
                    "z" => "x",
                    o => o,
                };
                s = states::with(s, "axis", b);
            }
        }
        if let Some(v) = states::prop(s, "rotation") {
            let n: i32 = v.parse().unwrap_or(0);
            s = states::with_i(s, "rotation", (n + 4 * t as i32) % 16);
        }
    }
    s
}

/// facing/north·east·south·west 속성을 방향 함수로 옮긴다
fn map_dirs(s: S, f: impl Fn(&str) -> &'static str) -> S {
    let mut o = s;
    if let Some(v) = states::prop(s, "facing") {
        o = states::with(o, "facing", f(v));
    }
    // 이음 속성: 새 방향 이름에 옛 방향 값을 넣는다
    let vals: Vec<(&str, &'static str)> = HZ.iter().filter_map(|h| states::prop(s, h).map(|v| (*h, v))).collect();
    if vals.len() == 4 {
        for (h, v) in vals {
            o = states::with(o, f(h), v);
        }
    }
    o
}

// ───────── 놓기 ─────────

/// 놓기 결과 — DATA 표시 (자리, metadata)
pub struct Placed {
    pub data: Vec<(P, String)>,
}

/// csx 의 쓰는 부분
pub struct Settings {
    pub rot: Rot,
    pub mirror: Mirror,
    pub pivot: P,
    /// 놓을 수 있는 상자 (정품 csx.a(cra) — 장식 중인 청크)
    pub bb: BB,
    /// cse BlockIgnoreProcessor 가 지우는 블록 이름
    pub ignore: &'static [&'static str],
    /// csg BlockRotProcessor integrity (1.0 = 없음). 칸마다 new Random(Mth.getSeed(자리)).nextFloat() <= integrity 만 남김
    pub integrity: f32,
}

/// afm.c(int,int,int) Mth.getSeed
pub fn mth_seed(x: i32, y: i32, z: i32) -> i64 {
    let mut l = (x.wrapping_mul(3129871) as i64) ^ (z as i64).wrapping_mul(116129781) ^ (y as i64);
    l = l.wrapping_mul(l).wrapping_mul(42317861).wrapping_add(l.wrapping_mul(11));
    l >> 16
}

pub fn inside(bb: &BB, p: P) -> bool {
    p.0 >= bb.0 && p.0 <= bb.3 && p.1 >= bb.1 && p.1 <= bb.4 && p.2 >= bb.2 && p.2 <= bb.5
}

/// 상자·통 등 RandomizableContainerBlockEntity (cdd) — 놓을 때 LootTableSeed 에 nextLong
fn is_container(id: &str) -> bool {
    let id = id.strip_prefix("minecraft:").unwrap_or(id);
    matches!(id, "chest" | "trapped_chest" | "barrel" | "dispenser" | "dropper" | "hopper" | "shulker_box")
}

/// ctb.a(bsk, fx, fx, csx, Random, int) — palette 는 csx.a(팔레트들, fx) 로 고른 것
pub fn place(
    c: &mut super::Ctx,
    r: &mut super::R,
    t: &Template,
    pos: P,
    set: &Settings,
) -> Option<Placed> {
    if t.palettes.is_empty() {
        return None;
    }
    // csx.a(팔레트들, fx): new Random(Mth.getSeed(pos)).nextInt(수)
    let pi = super::R::new(mth_seed(pos.0, pos.1, pos.2)).next_int(t.palettes.len() as i32) as usize;
    let list = &t.palettes[pi];
    if t.size.0 < 1 || t.size.1 < 1 || t.size.2 < 1 {
        return None;
    }
    let water = states::st("water");
    let mut data = Vec::new();
    for b in list {
        if set.ignore.iter().any(|n| states::is(b.state, n)) {
            continue;
        }
        let q = transform(b.pos, set.mirror, set.rot, set.pivot);
        let w = (q.0 + pos.0, q.1 + pos.1, q.2 + pos.2);
        if set.integrity < 1.0 && super::R::new(mth_seed(w.0, w.1, w.2)).next_float() > set.integrity {
            continue;
        }
        if !inside(&set.bb, w) {
            continue;
        }
        let before = c.get(w.0, w.1, w.2);
        let mut s = rotate_state(b.state, set.mirror, set.rot);
        // byc.a placeLiquid — 물 원천 칸이면 잠김
        if before == water && states::has_prop(s, "waterlogged") {
            s = states::with_b(s, "waterlogged", true);
        }
        c.set(w.0, w.1, w.2, s);
        if let Some(id) = &b.nbt_id {
            if is_container(id) {
                // LootTableSeed 만 넣고 LootTable 은 없음 (DATA 표시가 나중에 채운다)
                r.next_long();
                let short: &'static str = if id.ends_with("chest") { "chest" } else { "container" };
                c.reg.add_tile(super::Tile { x: w.0, y: w.1, z: w.2, id: short, loot: None, spawner: None });
            }
        }
    }
    // crx: structure_block DATA 표시 — ctb.a(fx, csx, buo, true) filterBlocks 는 csx 상자(청크 상자) 밖 것을 거른다
    for b in list {
        if states::is(b.state, "structure_block") {
            if let Some((mode, meta)) = &b.data {
                if mode == "DATA" {
                    let q = transform(b.pos, set.mirror, set.rot, set.pivot);
                    let w = (q.0 + pos.0, q.1 + pos.1, q.2 + pos.2);
                    if inside(&set.bb, w) {
                        data.push((w, meta.clone()));
                    }
                }
            }
        }
    }
    for e in &t.entities {
        let q = transform(e.block_pos, set.mirror, set.rot, set.pivot);
        let w = (q.0 + pos.0, q.1 + pos.1, q.2 + pos.2);
        if inside(&set.bb, w) {
            c.reg.add_entity(super::struct_mobs::from_template_entity(e, pos, set.rot, set.mirror, set.pivot, None));
        }
    }
    Some(Placed { data })
}
