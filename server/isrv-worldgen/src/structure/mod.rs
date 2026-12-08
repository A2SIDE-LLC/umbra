//! 구조물 (정품 MapGenStructure aqq 일가). 폐광(aqf/aqh/aqg) …
//!
//! 정품 흐름:
//! - provideChunk (지형) 때마다 MapGenBase.generate (any): 둘레 ±8 청크마다 rand 를 (청크 좌표, 월드 시드)로 맞추고
//!   recursiveGenerate → 시작점 맵에 없으면 `rand.nextInt()` 후 canSpawnStructureAtCoords → getStructureStart (조각 전부 짓기).
//! - populate 때 generateStructure (aqq.a(adm,Random,adg)): 시작점 맵(HashMap<Long,StructureStart>)을 **정품 HashMap 순서로**
//!   돌며 이 청크 장식 상자(+8 오프셋 16×16)와 겹치는 시작점의 조각들 addComponentParts — 장식 rand 를 같이 쓴다.
//!
//! 블록 쓰기는 장식과 같은 World.setBlockState(…, 2) (GenWorld 덤 동작 포함).

pub mod fortress;
pub mod mineshaft;
pub mod monument;
pub mod stronghold;
pub mod temple;
pub mod village;

use crate::blocks::*;
use crate::feature::dungeon;
use crate::rand::JavaRandom;
use crate::WorldAccess;
use std::collections::HashMap;

pub type R = JavaRandom;

/// cq 의 가로 네 방향
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Facing {
    North,
    South,
    West,
    East,
}

impl Facing {
    /// cq.b() getHorizontalIndex (S0 W1 N2 E3)
    pub fn horizontal_index(self) -> i32 {
        match self {
            Facing::South => 0,
            Facing::West => 1,
            Facing::North => 2,
            Facing::East => 3,
        }
    }
    /// cq.a() getIndex (N2 S3 W4 E5)
    pub fn index(self) -> i32 {
        match self {
            Facing::North => 2,
            Facing::South => 3,
            Facing::West => 4,
            Facing::East => 5,
        }
    }
    /// cq.b(int) getHorizontal
    pub fn from_horizontal(i: i32) -> Facing {
        [Facing::South, Facing::West, Facing::North, Facing::East][(i % 4).unsigned_abs() as usize]
    }
    /// cq.a(int) getFront (가로만; 0/1 아래·위는 None)
    pub fn from_index(i: i32) -> Option<Facing> {
        match (i % 6).abs() {
            2 => Some(Facing::North),
            3 => Some(Facing::South),
            4 => Some(Facing::West),
            5 => Some(Facing::East),
            _ => None,
        }
    }
    pub fn opposite(self) -> Facing {
        match self {
            Facing::North => Facing::South,
            Facing::South => Facing::North,
            Facing::West => Facing::East,
            Facing::East => Facing::West,
        }
    }
    /// cq.e() rotateY (N→E→S→W)
    pub fn rotate_y(self) -> Facing {
        match self {
            Facing::North => Facing::East,
            Facing::East => Facing::South,
            Facing::South => Facing::West,
            Facing::West => Facing::North,
        }
    }
    /// cq.f() rotateYCCW
    pub fn rotate_ccw(self) -> Facing {
        match self {
            Facing::North => Facing::West,
            Facing::West => Facing::South,
            Facing::South => Facing::East,
            Facing::East => Facing::North,
        }
    }
    /// cq.c.a(Random) — Plane.HORIZONTAL.random: facings() = N, E, S, W
    pub fn random(r: &mut R) -> Facing {
        [Facing::North, Facing::East, Facing::South, Facing::West][r.next_int_n(4) as usize]
    }
    pub fn dx(self) -> i32 {
        match self {
            Facing::West => -1,
            Facing::East => 1,
            _ => 0,
        }
    }
    pub fn dz(self) -> i32 {
        match self {
            Facing::North => -1,
            Facing::South => 1,
            _ => 0,
        }
    }
}

/// aqe StructureBoundingBox
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BB {
    pub x0: i32,
    pub y0: i32,
    pub z0: i32,
    pub x1: i32,
    pub y1: i32,
    pub z1: i32,
}

impl BB {
    pub const fn new(x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) -> BB {
        BB { x0, y0, z0, x1, y1, z1 }
    }
    /// aqe.a() getNewBoundingBox
    pub fn empty() -> BB {
        BB::new(i32::MAX, i32::MAX, i32::MAX, i32::MIN, i32::MIN, i32::MIN)
    }
    /// aqe(int,int,int,int) — y 1..512
    pub fn xz(x0: i32, z0: i32, x1: i32, z1: i32) -> BB {
        BB::new(x0, 1, z0, x1, 512, z1)
    }
    /// aqe.a(…, cq) getComponentToAddBoundingBox
    #[allow(clippy::too_many_arguments)]
    pub fn component(x: i32, y: i32, z: i32, ow: i32, oh: i32, od: i32, w: i32, h: i32, d: i32, f: Facing) -> BB {
        match f {
            Facing::North => BB::new(x + ow, y + oh, z - d + 1 + od, x + w - 1 + ow, y + h - 1 + oh, z + od),
            Facing::South => BB::new(x + ow, y + oh, z + od, x + w - 1 + ow, y + h - 1 + oh, z + d - 1 + od),
            Facing::West => BB::new(x - d + 1 + od, y + oh, z + ow, x + od, y + h - 1 + oh, z + w - 1 + ow),
            Facing::East => BB::new(x + od, y + oh, z + ow, x + d - 1 + od, y + h - 1 + oh, z + w - 1 + ow),
        }
    }
    /// aqe.a(int×6) createProper
    pub fn proper(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) -> BB {
        BB::new(a.min(d), b.min(e), c.min(f), a.max(d), b.max(e), c.max(f))
    }
    pub fn intersects(&self, o: &BB) -> bool {
        self.x1 >= o.x0 && self.x0 <= o.x1 && self.z1 >= o.z0 && self.z0 <= o.z1 && self.y1 >= o.y0 && self.y0 <= o.y1
    }
    pub fn intersects_xz(&self, x0: i32, z0: i32, x1: i32, z1: i32) -> bool {
        self.x1 >= x0 && self.x0 <= x1 && self.z1 >= z0 && self.z0 <= z1
    }
    pub fn expand(&mut self, o: &BB) {
        self.x0 = self.x0.min(o.x0);
        self.y0 = self.y0.min(o.y0);
        self.z0 = self.z0.min(o.z0);
        self.x1 = self.x1.max(o.x1);
        self.y1 = self.y1.max(o.y1);
        self.z1 = self.z1.max(o.z1);
    }
    pub fn offset(&mut self, dx: i32, dy: i32, dz: i32) {
        self.x0 += dx;
        self.y0 += dy;
        self.z0 += dz;
        self.x1 += dx;
        self.y1 += dy;
        self.z1 += dz;
    }
    pub fn contains(&self, x: i32, y: i32, z: i32) -> bool {
        x >= self.x0 && x <= self.x1 && z >= self.z0 && z <= self.z1 && y >= self.y0 && y <= self.y1
    }
    pub fn xsize(&self) -> i32 {
        self.x1 - self.x0 + 1
    }
    pub fn ysize(&self) -> i32 {
        self.y1 - self.y0 + 1
    }
    pub fn zsize(&self) -> i32 {
        self.z1 - self.z0 + 1
    }
    /// aqe.f() getCenter
    pub fn center(&self) -> (i32, i32, i32) {
        (self.x0 + (self.x1 - self.x0 + 1) / 2, self.y0 + (self.y1 - self.y0 + 1) / 2, self.z0 + (self.z1 - self.z0 + 1) / 2)
    }
}

/// 블록 엔티티 (정품 TileEntityChest/Dispenser/MobSpawner 저장 형식으로 서버 본체가 NBT 를 쓴다)
#[derive(Clone, Debug, PartialEq)]
pub enum Tile {
    /// 상자 27칸 (Items)
    Chest(Vec<Slot>),
    /// 발사기 9칸
    Dispenser(Vec<Slot>),
    /// 몹 생성기 EntityId
    Spawner(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub slot: u8,
    /// "minecraft:iron_ingot"
    pub item: &'static str,
    pub count: u8,
    pub damage: i16,
    /// 마법 부여 책 StoredEnchantments (id, lvl)
    pub stored: Vec<(i16, i16)>,
}

/// ob WeightedRandomChestContent: (아이템, 데미지, 최소, 최대, 무게, 한 칸 최대 개수)
#[derive(Clone, Debug)]
pub struct Loot {
    pub item: &'static str,
    pub damage: i16,
    pub min: i32,
    pub max: i32,
    pub weight: i32,
    pub stack: i32,
    pub stored: Vec<(i16, i16)>,
}

pub const fn loot(item: &'static str, damage: i16, min: i32, max: i32, weight: i32, stack: i32) -> (&'static str, i16, i32, i32, i32, i32) {
    (item, damage, min, max, weight, stack)
}

pub fn loot_list(t: &[(&'static str, i16, i32, i32, i32, i32)]) -> Vec<Loot> {
    t.iter().map(|&(item, damage, min, max, weight, stack)| Loot { item, damage, min, max, weight, stack, stored: Vec::new() }).collect()
}

/// zi.b(Random) — 마법 부여 책 한 권 (무게 1, 1개)
pub fn enchanted_book(r: &mut R) -> Loot {
    let stored = dungeon::enchant_book_stored(r);
    Loot { item: "minecraft:enchanted_book", damage: 0, min: 1, max: 1, weight: 1, stack: 1, stored }
}

/// ob.a(Random, List, IInventory, int) generateChestContents
pub fn fill_loot(r: &mut R, list: &[Loot], size: i32, n: i32) -> Vec<Slot> {
    let total: i32 = list.iter().map(|l| l.weight).sum();
    let mut out: Vec<Slot> = Vec::new();
    let put = |out: &mut Vec<Slot>, s: Slot| {
        out.retain(|o| o.slot != s.slot);
        out.push(s);
    };
    for _ in 0..n {
        let mut k = r.next_int_n(total);
        let mut pick = &list[0];
        for l in list {
            k -= l.weight;
            if k < 0 {
                pick = l;
                break;
            }
        }
        let count = pick.min + r.next_int_n(pick.max - pick.min + 1);
        if pick.stack >= count {
            let slot = r.next_int_n(size) as u8;
            put(&mut out, Slot { slot, item: pick.item, count: count as u8, damage: pick.damage, stored: pick.stored.clone() });
        } else {
            for _ in 0..count {
                let slot = r.next_int_n(size) as u8;
                put(&mut out, Slot { slot, item: pick.item, count: 1, damage: pick.damage, stored: pick.stored.clone() });
            }
        }
    }
    out.sort_by_key(|s| s.slot);
    out
}

/// aqt StructureComponent 공통 칸 (boundingBox, coordBaseMode, componentType)
#[derive(Clone, Debug)]
pub struct Base {
    pub bb: BB,
    pub facing: Option<Facing>,
    pub ty: i32,
    /// 사막 마을 조각 (aqw.n.b Desert) — 놓는 블록을 aqw.n.a(alz) 로 사암 계열로 바꾼다
    pub desert: bool,
}

const STAIRS: [u16; 5] = [67, 53, 114, 109, 128];
const DIRECTIONAL: [u16; 16] = [26, 127, 120, 107, 183, 184, 185, 186, 187, 86, 91, 93, 94, 149, 150, 131];
const DOORS: [u16; 7] = [64, 71, 193, 194, 195, 196, 197];

impl Base {
    pub fn new(ty: i32, bb: BB, facing: Option<Facing>) -> Base {
        Base { bb, facing, ty, desert: false }
    }
    /// aqw.n.a(alz) func_175847_a — 사막 마을이면 나무·조약돌·판자·계단·자갈을 사암 계열로
    pub fn village_block(&self, s: u16) -> u16 {
        if !self.desert {
            return s;
        }
        match id_of(s) {
            17 | 162 | 4 | 13 => st(24, 0),
            5 => st(24, 2),
            // 사암 계단 기본 상태에 FACING 만 옮김 (반 블록 위아래는 버림)
            53 | 67 => st(128, s & 3),
            _ => s,
        }
    }
    /// aqt.a(int,int) getXWithOffset
    pub fn wx(&self, x: i32, z: i32) -> i32 {
        match self.facing {
            None => x,
            Some(Facing::North) | Some(Facing::South) => self.bb.x0 + x,
            Some(Facing::West) => self.bb.x1 - z,
            Some(Facing::East) => self.bb.x0 + z,
        }
    }
    /// aqt.d(int) getYWithOffset
    pub fn wy(&self, y: i32) -> i32 {
        if self.facing.is_none() {
            y
        } else {
            y + self.bb.y0
        }
    }
    /// aqt.b(int,int) getZWithOffset
    pub fn wz(&self, x: i32, z: i32) -> i32 {
        match self.facing {
            None => z,
            Some(Facing::North) => self.bb.z1 - z,
            Some(Facing::South) => self.bb.z0 + z,
            Some(Facing::West) | Some(Facing::East) => self.bb.z0 + x,
        }
    }

    /// aqt.a(afh,int) getMetadataWithOffset
    pub fn meta(&self, block: u16, meta: i32) -> i32 {
        let m = self.facing;
        use Facing::*;
        if block == 66 {
            if m == Some(West) || m == Some(East) {
                return if meta == 1 { 0 } else { 1 };
            }
        } else if DOORS.contains(&block) {
            if m == Some(South) {
                if meta == 0 {
                    return 2;
                }
                if meta == 2 {
                    return 0;
                }
            } else {
                if m == Some(West) {
                    return (meta + 1) & 3;
                }
                if m == Some(East) {
                    return (meta + 3) & 3;
                }
            }
        } else if !STAIRS.contains(&block) {
            if block == 65 {
                let (n, s, w, e) = (North.index(), South.index(), West.index(), East.index());
                match m {
                    Some(South) => {
                        if meta == n {
                            return s;
                        }
                        if meta == s {
                            return n;
                        }
                    }
                    Some(West) => {
                        if meta == n {
                            return w;
                        }
                        if meta == s {
                            return e;
                        }
                        if meta == w {
                            return n;
                        }
                        if meta == e {
                            return s;
                        }
                    }
                    Some(East) => {
                        if meta == n {
                            return e;
                        }
                        if meta == s {
                            return w;
                        }
                        if meta == w {
                            return n;
                        }
                        if meta == e {
                            return s;
                        }
                    }
                    _ => {}
                }
            } else if block == 77 {
                match m {
                    Some(South) => {
                        if meta == 3 {
                            return 4;
                        }
                        if meta == 4 {
                            return 3;
                        }
                    }
                    Some(West) => {
                        if meta == 3 {
                            return 1;
                        }
                        if meta == 4 {
                            return 2;
                        }
                        if meta == 2 {
                            return 3;
                        }
                        if meta == 1 {
                            return 4;
                        }
                    }
                    Some(East) => {
                        if meta == 3 {
                            return 2;
                        }
                        if meta == 4 {
                            return 1;
                        }
                        if meta == 2 {
                            return 3;
                        }
                        if meta == 1 {
                            return 4;
                        }
                    }
                    _ => {}
                }
            } else if DIRECTIONAL.contains(&block) {
                let f = Facing::from_horizontal(meta);
                match m {
                    Some(South) => {
                        if f == South || f == North {
                            return f.opposite().horizontal_index();
                        }
                    }
                    Some(West) => {
                        return match f {
                            North => West,
                            South => East,
                            West => North,
                            East => South,
                        }
                        .horizontal_index();
                    }
                    Some(East) => {
                        return match f {
                            North => East,
                            South => West,
                            West => North,
                            East => South,
                        }
                        .horizontal_index();
                    }
                    _ => {}
                }
            } else if block == 33 || block == 29 || block == 69 || block == 23 {
                let (n, s, w, e) = (North.index(), South.index(), West.index(), East.index());
                match m {
                    Some(South) => {
                        if meta == n || meta == s {
                            return Facing::from_index(meta).unwrap().opposite().index();
                        }
                    }
                    Some(West) => {
                        if meta == n {
                            return w;
                        }
                        if meta == s {
                            return e;
                        }
                        if meta == w {
                            return n;
                        }
                        if meta == e {
                            return s;
                        }
                    }
                    Some(East) => {
                        if meta == n {
                            return e;
                        }
                        if meta == s {
                            return w;
                        }
                        if meta == w {
                            return n;
                        }
                        if meta == e {
                            return s;
                        }
                    }
                    _ => {}
                }
            }
        } else {
            match m {
                Some(South) => {
                    if meta == 2 {
                        return 3;
                    }
                    if meta == 3 {
                        return 2;
                    }
                }
                Some(West) => {
                    if meta == 0 {
                        return 2;
                    }
                    if meta == 1 {
                        return 3;
                    }
                    if meta == 2 {
                        return 0;
                    }
                    if meta == 3 {
                        return 1;
                    }
                }
                Some(East) => {
                    if meta == 0 {
                        return 2;
                    }
                    if meta == 1 {
                        return 3;
                    }
                    if meta == 2 {
                        return 1;
                    }
                    if meta == 3 {
                        return 0;
                    }
                }
                _ => {}
            }
        }
        meta
    }

    /// aqt.a(adm, alz, x,y,z, aqe) setBlockState
    pub fn set<W: WorldAccess>(&self, w: &mut W, s: u16, x: i32, y: i32, z: i32, sbb: &BB) {
        let s = self.village_block(s);
        let (px, py, pz) = (self.wx(x, z), self.wy(y), self.wz(x, z));
        if sbb.contains(px, py, pz) {
            w.set_block(px, py, pz, s);
        }
    }
    /// aqt.a(adm, x,y,z, aqe) getBlockStateFromPos
    pub fn get<W: WorldAccess>(&self, w: &mut W, x: i32, y: i32, z: i32, sbb: &BB) -> u16 {
        let (px, py, pz) = (self.wx(x, z), self.wy(y), self.wz(x, z));
        if !sbb.contains(px, py, pz) {
            AIR
        } else {
            w.get_block(px, py, pz)
        }
    }
    pub fn is_air<W: WorldAccess>(&self, w: &mut W, x: i32, y: i32, z: i32, sbb: &BB) -> bool {
        mat_of(self.get(w, x, y, z, sbb)) == Mat::Air
    }
    /// aqt.a(adm, aqe, 6×int) fillWithAir
    #[allow(clippy::too_many_arguments)]
    pub fn fill_air<W: WorldAccess>(&self, w: &mut W, sbb: &BB, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    self.set(w, AIR, x, y, z, sbb);
                }
            }
        }
    }
    /// aqt.a(adm, aqe, 6×int, alz, alz, boolean) fillWithBlocks
    #[allow(clippy::too_many_arguments)]
    pub fn fill<W: WorldAccess>(&self, w: &mut W, sbb: &BB, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, edge: u16, inside: u16, existing: bool) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if !existing || !self.is_air(w, x, y, z, sbb) {
                        if y != y0 && y != y1 && x != x0 && x != x1 && z != z0 && z != z1 {
                            self.set(w, inside, x, y, z, sbb);
                        } else {
                            self.set(w, edge, x, y, z, sbb);
                        }
                    }
                }
            }
        }
    }
    /// aqt.a(adm, aqe, 6×int, boolean, Random, aqt.a) fillWithRandomizedBlocks
    #[allow(clippy::too_many_arguments)]
    pub fn fill_random<W: WorldAccess>(&self, w: &mut W, sbb: &BB, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, existing: bool, r: &mut R, sel: &mut dyn FnMut(&mut R, i32, i32, i32, bool) -> u16) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if !existing || !self.is_air(w, x, y, z, sbb) {
                        let edge = y == y0 || y == y1 || x == x0 || x == x1 || z == z0 || z == z1;
                        let s = sel(r, x, y, z, edge);
                        self.set(w, s, x, y, z, sbb);
                    }
                }
            }
        }
    }
    /// aqt.a(adm, aqe, Random, float, 6×int, alz, alz, boolean) func_175805_a
    #[allow(clippy::too_many_arguments)]
    pub fn fill_chance<W: WorldAccess>(&self, w: &mut W, sbb: &BB, r: &mut R, chance: f32, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, edge: u16, inside: u16, existing: bool) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if !(r.next_float() > chance) && (!existing || !self.is_air(w, x, y, z, sbb)) {
                        if y != y0 && y != y1 && x != x0 && x != x1 && z != z0 && z != z1 {
                            self.set(w, inside, x, y, z, sbb);
                        } else {
                            self.set(w, edge, x, y, z, sbb);
                        }
                    }
                }
            }
        }
    }
    /// aqt.a(adm, aqe, Random, float, x,y,z, alz) randomlyPlaceBlock
    #[allow(clippy::too_many_arguments)]
    pub fn random_place<W: WorldAccess>(&self, w: &mut W, sbb: &BB, r: &mut R, chance: f32, x: i32, y: i32, z: i32, s: u16) {
        if r.next_float() < chance {
            self.set(w, s, x, y, z, sbb);
        }
    }
    /// aqt.a(adm, aqe, 6×int, alz, boolean) randomlyRareFillWithBlocks (타원체)
    #[allow(clippy::too_many_arguments)]
    pub fn ellipsoid<W: WorldAccess>(&self, w: &mut W, sbb: &BB, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, s: u16, existing: bool) {
        let f = (x1 - x0 + 1) as f32;
        let f1 = (y1 - y0 + 1) as f32;
        let f2 = (z1 - z0 + 1) as f32;
        let f3 = x0 as f32 + f / 2.0;
        let f4 = z0 as f32 + f2 / 2.0;
        for y in y0..=y1 {
            let f5 = (y - y0) as f32 / f1;
            for x in x0..=x1 {
                let f6 = (x as f32 - f3) / (f * 0.5);
                for z in z0..=z1 {
                    let f7 = (z as f32 - f4) / (f2 * 0.5);
                    if !existing || !self.is_air(w, x, y, z, sbb) {
                        let f8 = f6 * f6 + f5 * f5 + f7 * f7;
                        if f8 <= 1.05 {
                            self.set(w, s, x, y, z, sbb);
                        }
                    }
                }
            }
        }
    }
    /// aqt.b(adm, x,y,z, aqe) clearCurrentPositionBlocksUpwards
    pub fn clear_up<W: WorldAccess>(&self, w: &mut W, x: i32, y: i32, z: i32, sbb: &BB) {
        let (px, mut py, pz) = (self.wx(x, z), self.wy(y), self.wz(x, z));
        if sbb.contains(px, py, pz) {
            while mat_of(w.get_block(px, py, pz)) != Mat::Air && py < 255 {
                w.set_block(px, py, pz, AIR);
                py += 1;
            }
        }
    }
    /// aqt.b(adm, alz, x,y,z, aqe) replaceAirAndLiquidDownwards
    pub fn fill_down<W: WorldAccess>(&self, w: &mut W, s: u16, x: i32, y: i32, z: i32, sbb: &BB) {
        let s = self.village_block(s);
        let (px, mut py, pz) = (self.wx(x, z), self.wy(y), self.wz(x, z));
        if sbb.contains(px, py, pz) {
            loop {
                let m = mat_of(w.get_block(px, py, pz));
                if !((m == Mat::Air || m.is_liquid()) && py > 1) {
                    break;
                }
                w.set_block(px, py, pz, s);
                py -= 1;
            }
        }
    }
    /// aqt.a(adm, aqe, Random, x,y,z, cq) — 참나무 문 (zb.a ItemDoor.placeDoor, 방향 = cq.f() rotateYCCW)
    pub fn door<W: WorldAccess>(&self, w: &mut W, sbb: &BB, x: i32, y: i32, z: i32, f: Facing) {
        let (px, py, pz) = (self.wx(x, z), self.wy(y), self.wz(x, z));
        if sbb.contains(px, py, pz) {
            place_door(w, px, py, pz, f.rotate_ccw(), 64);
        }
    }
    /// aqt.a(adm, aqe) isLiquidInStructureBoundingBox
    pub fn liquid_in<W: WorldAccess>(&self, w: &mut W, sbb: &BB) -> bool {
        let x0 = (self.bb.x0 - 1).max(sbb.x0);
        let y0 = (self.bb.y0 - 1).max(sbb.y0);
        let z0 = (self.bb.z0 - 1).max(sbb.z0);
        let x1 = (self.bb.x1 + 1).min(sbb.x1);
        let y1 = (self.bb.y1 + 1).min(sbb.y1);
        let z1 = (self.bb.z1 + 1).min(sbb.z1);
        let liq = |w: &mut W, x, y, z| mat_of(w.get_block(x, y, z)).is_liquid();
        for x in x0..=x1 {
            for z in z0..=z1 {
                if liq(w, x, y0, z) || liq(w, x, y1, z) {
                    return true;
                }
            }
        }
        for x in x0..=x1 {
            for y in y0..=y1 {
                if liq(w, x, y, z0) || liq(w, x, y, z1) {
                    return true;
                }
            }
        }
        for z in z0..=z1 {
            for y in y0..=y1 {
                if liq(w, x0, y, z) || liq(w, x1, y, z) {
                    return true;
                }
            }
        }
        false
    }
    /// aqt.a(adm, aqe, Random, x,y,z, List, int) generateChestContents — 상자 블록 + 전리품 (타일 NBT)
    #[allow(clippy::too_many_arguments)]
    pub fn chest<W: WorldAccess>(&self, w: &mut W, sbb: &BB, r: &mut R, x: i32, y: i32, z: i32, list: &[Loot], n: i32) -> bool {
        let (px, py, pz) = (self.wx(x, z), self.wy(y), self.wz(x, z));
        if sbb.contains(px, py, pz) && id_of(w.get_block(px, py, pz)) != CHEST {
            let m = dungeon::chest_meta(w, px, py, pz);
            w.set_block(px, py, pz, st(CHEST, m));
            dungeon::chest_added(w, px, py, pz);
            let items = fill_loot(r, list, 27, n);
            w.set_tile(px, py, pz, Tile::Chest(items));
            true
        } else {
            false
        }
    }
    /// aqt.a(adm, aqe, Random, x,y,z, meta, List, int) generateDispenserContents
    #[allow(clippy::too_many_arguments)]
    pub fn dispenser<W: WorldAccess>(&self, w: &mut W, sbb: &BB, r: &mut R, x: i32, y: i32, z: i32, meta: i32, list: &[Loot], n: i32) -> bool {
        let (px, py, pz) = (self.wx(x, z), self.wy(y), self.wz(x, z));
        if sbb.contains(px, py, pz) && id_of(w.get_block(px, py, pz)) != 23 {
            w.set_block(px, py, pz, st(23, self.meta(23, meta) as u16));
            let items = fill_loot(r, list, 9, n);
            w.set_tile(px, py, pz, Tile::Dispenser(items));
            true
        } else {
            false
        }
    }
}

/// zb.a ItemDoor.placeDoor — 양옆(rotateY 쪽 j, rotateYCCW 쪽 i)의 꽉 찬 블록·문으로 경첩을 정한다
pub fn place_door<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32, f: Facing, door: u16) {
    let (r, l) = (f.rotate_y(), f.rotate_ccw());
    let (rx, rz, lx, lz) = (x + r.dx(), z + r.dz(), x + l.dx(), z + l.dz());
    let normal = |w: &mut W, x, y, z| is_normal_cube(w.get_block(x, y, z)) as i32;
    let i = normal(w, lx, y, lz) + normal(w, lx, y + 1, lz);
    let j = normal(w, rx, y, rz) + normal(w, rx, y + 1, rz);
    let is_door = |w: &mut W, x, y, z| id_of(w.get_block(x, y, z)) == door;
    let flag = is_door(w, lx, y, lz) || is_door(w, lx, y + 1, lz);
    let flag1 = is_door(w, rx, y, rz) || is_door(w, rx, y + 1, rz);
    let right = (flag && !flag1) || j > i;
    // agh.c getMetaFromState: 아래 = facing.rotateY 가로 색인, 위 = 8 | 경첩 오른쪽 1
    w.set_block(x, y, z, st(door, f.rotate_y().horizontal_index() as u16));
    w.set_block(x, y + 1, z, st(door, 8 | right as u16));
}

/// aqu StructureStart — 조각 목록 + 전체 상자
#[derive(Clone, Debug)]
pub struct Start<P> {
    pub cx: i32,
    pub cz: i32,
    pub pieces: Vec<P>,
    pub bb: BB,
    /// aqu.d() isSizeableStructure (마을: 집 2채 이상)
    pub valid: bool,
}

pub trait Piece: Clone {
    fn base(&self) -> &Base;
    fn base_mut(&mut self) -> &mut Base;
    /// aqt.a(int,int,int) func_181138_a (자식 상자도 같이 옮기는 조각은 덮어쓴다)
    fn offset(&mut self, dx: i32, dy: i32, dz: i32) {
        self.base_mut().bb.offset(dx, dy, dz);
    }
}

impl<P: Piece> Start<P> {
    pub fn new(cx: i32, cz: i32) -> Self {
        Start { cx, cz, pieces: Vec::new(), bb: BB::empty(), valid: true }
    }
    /// aqu.c() updateBoundingBox
    pub fn update_bb(&mut self) {
        self.bb = BB::empty();
        for p in &self.pieces {
            self.bb.expand(&p.base().bb);
        }
    }
    /// aqu.a(adm, Random, int) markAvailableHeight (해수면 63)
    pub fn mark_available_height(&mut self, r: &mut R, sea: i32, off: i32) {
        let i = sea - off;
        let mut j = self.bb.ysize() + 1;
        if j < i {
            j += r.next_int_n(i - j);
        }
        let k = j - self.bb.y1;
        self.bb.offset(0, k, 0);
        for p in &mut self.pieces {
            p.offset(0, k, 0);
        }
    }
    /// aqu.a(adm, Random, int, int) setRandomHeight
    pub fn set_random_height(&mut self, r: &mut R, lo: i32, hi: i32) {
        let i = hi - lo + 1 - self.bb.ysize();
        let j = if i > 1 { lo + r.next_int_n(i) } else { lo };
        let k = j - self.bb.y0;
        self.bb.offset(0, k, 0);
        for p in &mut self.pieces {
            p.offset(0, k, 0);
        }
    }
}

/// aqt.a(List, aqe) findIntersecting
pub fn find_intersecting<P: Piece>(list: &[P], bb: &BB) -> Option<usize> {
    list.iter().position(|p| p.base().bb.intersects(bb))
}

/// adg.a(x,z) ChunkCoordIntPair.chunkXZ2Int
pub fn chunk_key(x: i32, z: i32) -> i64 {
    (x as i64 & 0xFFFF_FFFF) | ((z as i64 & 0xFFFF_FFFF) << 32)
}

/// 정품 java.util.HashMap<Long, V> 의 반복 순서를 흉내내는 맵 (지우기 없음)
pub struct JavaMap<V> {
    entries: Vec<(i64, V)>,
    index: HashMap<i64, usize>,
}

impl<V> Default for JavaMap<V> {
    fn default() -> Self {
        JavaMap { entries: Vec::new(), index: HashMap::new() }
    }
}

impl<V> JavaMap<V> {
    pub fn contains(&self, k: i64) -> bool {
        self.index.contains_key(&k)
    }
    pub fn insert(&mut self, k: i64, v: V) {
        if let Some(&i) = self.index.get(&k) {
            self.entries[i].1 = v;
        } else {
            self.index.insert(k, self.entries.len());
            self.entries.push((k, v));
        }
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    /// HashMap.values() 순서의 색인: 칸 = spread(Long.hashCode) & (용량-1), 같은 칸은 넣은 순
    /// (용량 16 에서 시작, 크기 > 0.75·용량 이면 두 배; 나눌 때 칸 안 순서 유지. 칸당 8개 넘는 나무화는 무시)
    pub fn order(&self) -> Vec<usize> {
        let mut cap = 16usize;
        while self.entries.len() > cap * 3 / 4 {
            cap *= 2;
        }
        let mut v: Vec<usize> = (0..self.entries.len()).collect();
        v.sort_by_key(|&i| {
            let k = self.entries[i].0;
            let h = (k ^ ((k as u64) >> 32) as i64) as i32;
            let h = h ^ ((h as u32) >> 16) as i32;
            ((h as u32 as usize) & (cap - 1), i)
        });
        v
    }
    pub fn get_mut_at(&mut self, i: usize) -> &mut V {
        &mut self.entries[i].1
    }
    pub fn get_at(&self, i: usize) -> &V {
        &self.entries[i].1
    }
}

/// 한 세계의 구조물 생성기 전부 (aoa 의 x 폐광 · w 마을 · v 요새 · y 사원 · A 해저 신전)
pub struct Structures {
    pub seed: i64,
    pub sea: i32,
    pub mineshafts: mineshaft::MapGen,
    pub use_mineshafts: bool,
    pub villages: village::MapGen,
    pub use_villages: bool,
    pub strongholds: stronghold::MapGen,
    pub use_strongholds: bool,
    pub temples: temple::MapGen,
    pub use_temples: bool,
    pub monuments: monument::MapGen,
    pub use_monuments: bool,
    /// 구조물이 보는 바이옴 (정품 WorldChunkManager — 지형 쪽과 같은 레이어를 따로 만들어 둔다)
    biomes: Option<crate::overworld::Biomes>,
}

impl Structures {
    pub fn new(seed: i64, s: &crate::Settings, biomes: Option<crate::overworld::Biomes>) -> Structures {
        Structures {
            seed,
            sea: s.sea_level,
            mineshafts: mineshaft::MapGen::default(),
            use_mineshafts: s.use_mineshafts,
            villages: village::MapGen::default(),
            use_villages: s.use_villages,
            strongholds: stronghold::MapGen::default(),
            use_strongholds: s.use_strongholds,
            temples: temple::MapGen::default(),
            use_temples: s.use_temples,
            monuments: monument::MapGen::default(),
            use_monuments: s.use_monuments,
            biomes,
        }
    }

    /// provideChunk 의 구조물 generate 들 (aoa.d 의 순서: 폐광, 마을, 요새, 사원, 신전)
    pub fn provide(&mut self, cx: i32, cz: i32) {
        let seed = self.seed;
        if self.use_mineshafts {
            let sea = self.sea;
            map_gen_base(seed, cx, cz, &mut |r, i, j| self.mineshafts.recursive(r, i, j, sea));
        }
        let Some(biomes) = self.biomes.as_mut() else { return };
        if self.use_villages {
            let v = &mut self.villages;
            map_gen_base(seed, cx, cz, &mut |r, i, j| v.recursive(r, seed, biomes, i, j));
        }
        if self.use_strongholds {
            let (sh, sea) = (&mut self.strongholds, self.sea);
            map_gen_base(seed, cx, cz, &mut |r, i, j| sh.recursive(r, seed, sea, biomes, i, j));
        }
        // WorldChunkManager.getBiomeGenerator(pos) — 1:1 바이옴
        let mut biome = |x: i32, z: i32| biomes.block(x, z, 1, 1)[0].id as u8;
        if self.use_temples {
            let t = &mut self.temples;
            map_gen_base(seed, cx, cz, &mut |r, i, j| t.recursive(r, seed, i, j, &mut biome));
        }
        if self.use_monuments {
            let (m, sea) = (&mut self.monuments, self.sea);
            map_gen_base(seed, cx, cz, &mut |r, i, j| m.recursive(r, seed, sea, biomes, i, j));
        }
    }

    /// ---- isrv12b ---- MapGenStructure.b(et) isInsideStructure (1.12 location 조건 feature "Stronghold"):
    /// 시작점 상자 안이고 조각 상자 하나 안 (지어진 시작점만 — 정품도 initializeStructureData 로 읽은 것만 본다)
    pub fn inside_stronghold(&self, x: i32, y: i32, z: i32) -> bool {
        if !self.use_strongholds {
            return false;
        }
        (0..self.strongholds.starts.len()).any(|i| {
            let s = self.strongholds.starts.get_at(i);
            s.valid && s.bb.contains(x, y, z) && s.pieces.iter().any(|p| p.b.bb.contains(x, y, z))
        })
    }

    /// aqo.b(adm, cj) getClosestStrongholdPos — 그 청크 시작점을 등록한 뒤, 지어진 요새의 첫 조각 가운데 중 가장 가까운 것
    /// (없으면 세 자리 목록 (x<<4)+8, 64, (z<<4)+8 중 가장 가까운 것). 엔더의 눈이 날아갈 곳
    pub fn closest_stronghold(&mut self, x: i32, y: i32, z: i32) -> Option<(i32, i32, i32)> {
        if !self.use_strongholds {
            return None;
        }
        let biomes = self.biomes.as_mut()?;
        let seed = self.seed;
        let mut r = R::new(seed);
        let j = r.next_long();
        let k = r.next_long();
        r.set_seed(((x >> 4) as i64).wrapping_mul(j) ^ ((z >> 4) as i64).wrapping_mul(k) ^ seed);
        self.strongholds.recursive(&mut r, seed, self.sea, biomes, x >> 4, z >> 4);
        let d2 = |a: (i32, i32, i32)| {
            let (dx, dy, dz) = ((a.0 - x) as f64, (a.1 - y) as f64, (a.2 - z) as f64);
            dx * dx + dy * dy + dz * dz
        };
        let mut best = f64::MAX;
        let mut pos = None;
        for i in self.strongholds.starts.order() {
            let s = self.strongholds.starts.get_at(i);
            if s.valid {
                if let Some(p) = s.pieces.first() {
                    let c = p.b.bb.center();
                    let d = d2(c);
                    if d < best {
                        best = d;
                        pos = Some(c);
                    }
                }
            }
        }
        if pos.is_some() {
            return pos;
        }
        let coords = self.strongholds.coords.clone()?;
        let mut out = None;
        for (cx, cz) in coords {
            let c = ((cx << 4) + 8, 64, (cz << 4) + 8);
            let d = d2(c);
            if d < best {
                best = d;
                out = Some(c);
            }
        }
        out
    }

    /// populate 의 generateStructure 들. 마을이 지어졌으면 true (호수 건너뜀)
    pub fn populate<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, cx: i32, cz: i32) -> bool {
        if self.use_mineshafts {
            self.mineshafts.generate(w, r, cx, cz);
        }
        let village = self.use_villages && self.villages.generate(w, r, cx, cz);
        if self.use_strongholds {
            self.strongholds.generate(w, r, cx, cz);
        }
        if self.use_temples {
            self.temples.generate(w, r, cx, cz);
        }
        if self.use_monuments {
            self.monuments.generate(w, r, cx, cz);
        }
        village
    }

    /// aql.r.a(adm, aqe, x,y,z) 가 남긴 엘더 자리 (서버 몹 레인이 가져간다)
    pub fn take_monument_spawns(&mut self) -> Vec<(i32, i32, i32)> {
        if self.use_monuments {
            self.monuments.take_spawns()
        } else {
            Vec::new()
        }
    }

    /// 마녀 오두막이 세운 마녀 자리
    pub fn take_hut_spawns(&mut self) -> Vec<(i32, i32, i32)> {
        if self.use_temples {
            self.temples.take_spawns()
        } else {
            Vec::new()
        }
    }

    /// aqm.a(cj) — 마녀 오두막 안인가 (ChunkProviderGenerate.getPossibleCreatures: 괴물이면 마녀 표)
    pub fn inside_hut(&self, x: i32, y: i32, z: i32) -> bool {
        self.use_temples && self.temples.inside_hut(x, y, z)
    }

    /// aqq.a(adm, cj) — 해저 신전 조각 상자 안인가 (aoa.a(pt, cj) 의 신전 분기)
    pub fn inside_monument(&self, x: i32, y: i32, z: i32) -> bool {
        self.use_monuments && self.monuments.inside(x, y, z)
    }
}

/// any.a MapGenBase.generate — 둘레 ±8 청크마다 rand 를 맞춰 recursiveGenerate
pub fn map_gen_base(seed: i64, cx: i32, cz: i32, f: &mut dyn FnMut(&mut R, i32, i32)) {
    let range = 8;
    let mut r = R::new(seed);
    let a = r.next_long();
    let b = r.next_long();
    for i in cx - range..=cx + range {
        for j in cz - range..=cz + range {
            let p = (i as i64).wrapping_mul(a);
            let q = (j as i64).wrapping_mul(b);
            r.set_seed(p ^ q ^ seed);
            f(&mut r, i, j);
        }
    }
}

/// 장식 상자 (aqq.a(adm,Random,adg)): (cx<<4)+8 부터 16×16, y 1..512
pub fn chunk_box(cx: i32, cz: i32) -> BB {
    let x = (cx << 4) + 8;
    let z = (cz << 4) + 8;
    BB::xz(x, z, x + 15, z + 15)
}
