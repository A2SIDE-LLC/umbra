//! 1.16.5 구조물 조각 공통 — 정품 cru StructurePiece · cra BoundingBox · crv StructureStart (placeInChunk) 와
//! 구조물 시작 창고 (정품은 청크 NBT 의 Starts·References — 여기서는 작업 스레드가 같이 쓰는 표).
//!
//! - 시작(StartRec)은 처음 필요할 때 한 번 만든다 (정품 STRUCTURE_STARTS 단계). 조각 목록은 같이 쓰고,
//!   placeInChunk 에서 `false` 를 돌려준 조각은 정품처럼 목록에서 빠진다 (그 뒤 다른 청크에서도 안 놓임).
//!   그래서 결과가 청크 장식 차례에 따라 달라질 수 있다 — 정품도 같은 성질 (차례는 정품과 다를 수 있음, 미확인).
//! - cru.a(bsr, ceh, …) placeBlock 의 SHAPE_CHECK_BLOCKS 표시(markPosForPostprocessing)는 [`super::Region::mark_post`].

use super::states::{self, S};
use super::template::{rotate_state, Mirror, Rot};
use super::terrain::{Hm, Terrain};
use super::{Ctx, R};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// cra BoundingBox (a b c d e f = x0 y0 z0 x1 y1 z1)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bb {
    pub x0: i32,
    pub y0: i32,
    pub z0: i32,
    pub x1: i32,
    pub y1: i32,
    pub z1: i32,
}

impl Bb {
    pub const fn new(x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) -> Bb {
        Bb { x0, y0, z0, x1, y1, z1 }
    }
    /// cra.a() getUnknownBox
    pub fn unknown() -> Bb {
        Bb::new(i32::MAX, i32::MAX, i32::MAX, i32::MIN, i32::MIN, i32::MIN)
    }
    /// cra(int,int,int,int) — 청크 상자 (y 1..512)
    pub fn xz(x0: i32, z0: i32, x1: i32, z1: i32) -> Bb {
        Bb::new(x0, 1, z0, x1, 512, z1)
    }
    /// cra.a(int×6) createProper
    pub fn proper(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) -> Bb {
        Bb::new(a.min(d), b.min(e), c.min(f), a.max(d), b.max(e), c.max(f))
    }
    /// cra.a(x,y,z, ox,oy,oz, w,h,d, gc) orientBox
    #[allow(clippy::too_many_arguments)]
    pub fn orient(x: i32, y: i32, z: i32, ox: i32, oy: i32, oz: i32, w: i32, h: i32, d: i32, dir: Dir) -> Bb {
        match dir {
            Dir::North => Bb::new(x + ox, y + oy, z - d + 1 + oz, x + w - 1 + ox, y + h - 1 + oy, z + oz),
            Dir::South => Bb::new(x + ox, y + oy, z + oz, x + w - 1 + ox, y + h - 1 + oy, z + d - 1 + oz),
            Dir::West => Bb::new(x - d + 1 + oz, y + oy, z + ox, x + oz, y + h - 1 + oy, z + w - 1 + ox),
            Dir::East => Bb::new(x + oz, y + oy, z + ox, x + d - 1 + oz, y + h - 1 + oy, z + w - 1 + ox),
        }
    }
    /// cra.b(cra) intersects
    pub fn hits(&self, o: &Bb) -> bool {
        self.x1 >= o.x0 && self.x0 <= o.x1 && self.z1 >= o.z0 && self.z0 <= o.z1 && self.y1 >= o.y0 && self.y0 <= o.y1
    }
    /// cra.a(int,int,int,int) intersects (xz)
    pub fn hits_xz(&self, x0: i32, z0: i32, x1: i32, z1: i32) -> bool {
        self.x1 >= x0 && self.x0 <= x1 && self.z1 >= z0 && self.z0 <= z1
    }
    /// cra.c(cra) expand
    pub fn expand(&mut self, o: &Bb) {
        self.x0 = self.x0.min(o.x0);
        self.y0 = self.y0.min(o.y0);
        self.z0 = self.z0.min(o.z0);
        self.x1 = self.x1.max(o.x1);
        self.y1 = self.y1.max(o.y1);
        self.z1 = self.z1.max(o.z1);
    }
    /// cra.a(int,int,int) move
    pub fn shift(&mut self, dx: i32, dy: i32, dz: i32) {
        self.x0 += dx;
        self.y0 += dy;
        self.z0 += dz;
        self.x1 += dx;
        self.y1 += dy;
        self.z1 += dz;
    }
    /// cra.b(int,int,int) moved
    pub fn moved(&self, dx: i32, dy: i32, dz: i32) -> Bb {
        let mut b = *self;
        b.shift(dx, dy, dz);
        b
    }
    /// cra.b(gr) isInside
    pub fn has(&self, x: i32, y: i32, z: i32) -> bool {
        x >= self.x0 && x <= self.x1 && z >= self.z0 && z <= self.z1 && y >= self.y0 && y <= self.y1
    }
    pub fn xs(&self) -> i32 {
        self.x1 - self.x0 + 1
    }
    pub fn ys(&self) -> i32 {
        self.y1 - self.y0 + 1
    }
    pub fn zs(&self) -> i32 {
        self.z1 - self.z0 + 1
    }
    /// cra.g() getCenter
    pub fn center(&self) -> (i32, i32, i32) {
        (self.x0 + (self.x1 - self.x0 + 1) / 2, self.y0 + (self.y1 - self.y0 + 1) / 2, self.z0 + (self.z1 - self.z0 + 1) / 2)
    }
    pub fn is_inside_xz_only(&self, x: i32, z: i32) -> bool {
        x >= self.x0 && x <= self.x1 && z >= self.z0 && z <= self.z1
    }
}

/// gc 의 가로 넷 (gc.c NORTH · d SOUTH · e WEST · f EAST)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    North,
    South,
    West,
    East,
}

impl Dir {
    /// gc.c.a(Random) Plane.HORIZONTAL.getRandomDirection — 차례 NORTH EAST SOUTH WEST
    pub fn random(r: &mut R) -> Dir {
        [Dir::North, Dir::East, Dir::South, Dir::West][r.next_int(4) as usize]
    }
    pub fn axis_z(self) -> bool {
        matches!(self, Dir::North | Dir::South)
    }
    pub fn name(self) -> &'static str {
        match self {
            Dir::North => "north",
            Dir::South => "south",
            Dir::West => "west",
            Dir::East => "east",
        }
    }
    pub fn opposite(self) -> Dir {
        match self {
            Dir::North => Dir::South,
            Dir::South => Dir::North,
            Dir::West => Dir::East,
            Dir::East => Dir::West,
        }
    }
    /// gc.g() getClockWise
    pub fn cw(self) -> Dir {
        match self {
            Dir::North => Dir::East,
            Dir::East => Dir::South,
            Dir::South => Dir::West,
            Dir::West => Dir::North,
        }
    }
    /// gc.h() getCounterClockWise
    pub fn ccw(self) -> Dir {
        match self {
            Dir::North => Dir::West,
            Dir::West => Dir::South,
            Dir::South => Dir::East,
            Dir::East => Dir::North,
        }
    }
    /// gc.d() get2DDataValue (S0 W1 N2 E3)
    pub fn data2d(self) -> i32 {
        match self {
            Dir::South => 0,
            Dir::West => 1,
            Dir::North => 2,
            Dir::East => 3,
        }
    }
    pub fn from_2d(i: i32) -> Dir {
        [Dir::South, Dir::West, Dir::North, Dir::East][(i & 3) as usize]
    }
    pub fn dx(self) -> i32 {
        match self {
            Dir::West => -1,
            Dir::East => 1,
            _ => 0,
        }
    }
    pub fn dz(self) -> i32 {
        match self {
            Dir::North => -1,
            Dir::South => 1,
            _ => 0,
        }
    }
}

/// cru.e SHAPE_CHECK_BLOCKS — placeBlock 뒤 postprocessing 표시
fn shape_check(s: S) -> bool {
    matches!(
        states::block_name(s),
        "nether_brick_fence"
            | "torch"
            | "wall_torch"
            | "oak_fence"
            | "spruce_fence"
            | "dark_oak_fence"
            | "acacia_fence"
            | "birch_fence"
            | "jungle_fence"
            | "ladder"
            | "iron_bars"
    )
}

/// cru 의 상자·방향 칸 (n · a · b(mirror) · c(rotation) · o(genDepth))
#[derive(Clone, Debug)]
pub struct Base {
    pub bb: Bb,
    pub dir: Option<Dir>,
    pub mirror: Mirror,
    pub rot: Rot,
    pub depth: i32,
}

impl Base {
    pub fn new(depth: i32, bb: Bb, dir: Option<Dir>) -> Base {
        let mut b = Base { bb, dir: None, mirror: Mirror::None, rot: Rot::None, depth };
        b.set_dir(dir);
        b
    }
    /// cru.a(gc) setOrientation
    pub fn set_dir(&mut self, d: Option<Dir>) {
        self.dir = d;
        let (m, r) = match d {
            None => (Mirror::None, Rot::None),
            Some(Dir::South) => (Mirror::LeftRight, Rot::None),
            Some(Dir::West) => (Mirror::LeftRight, Rot::Cw90),
            Some(Dir::East) => (Mirror::None, Rot::Cw90),
            Some(Dir::North) => (Mirror::None, Rot::None),
        };
        self.mirror = m;
        self.rot = r;
    }
    /// cru.a(int,int) getWorldX
    pub fn wx(&self, x: i32, z: i32) -> i32 {
        match self.dir {
            None => x,
            Some(Dir::North) | Some(Dir::South) => self.bb.x0 + x,
            Some(Dir::West) => self.bb.x1 - z,
            Some(Dir::East) => self.bb.x0 + z,
        }
    }
    /// cru.d(int) getWorldY
    pub fn wy(&self, y: i32) -> i32 {
        if self.dir.is_none() {
            y
        } else {
            y + self.bb.y0
        }
    }
    /// cru.b(int,int) getWorldZ
    pub fn wz(&self, x: i32, z: i32) -> i32 {
        match self.dir {
            None => z,
            Some(Dir::North) => self.bb.z1 - z,
            Some(Dir::South) => self.bb.z0 + z,
            Some(Dir::West) | Some(Dir::East) => self.bb.z0 + x,
        }
    }
    pub fn world(&self, x: i32, y: i32, z: i32) -> (i32, i32, i32) {
        (self.wx(x, z), self.wy(y), self.wz(x, z))
    }

    /// cru.a(bsr, ceh, x, y, z, cra) placeBlock — 뒤집기 → 회전, setBlock(…, 2), 모양 확인 블록 표시
    pub fn put(&self, c: &mut Ctx, s: S, x: i32, y: i32, z: i32, cbb: &Bb) {
        let p = self.world(x, y, z);
        if !cbb.has(p.0, p.1, p.2) {
            return;
        }
        let s = rotate_state(s, self.mirror, self.rot);
        c.set(p.0, p.1, p.2, s);
        // 액체 틱 예약(getLiquidTicks)은 이 생성기에 없다 (미확인)
        if shape_check(s) {
            c.reg.mark_post(p.0, p.1, p.2);
        }
    }
    /// cru.a(brc, x, y, z, cra) getBlock — 상자 밖이면 공기
    pub fn block(&self, c: &Ctx, x: i32, y: i32, z: i32, cbb: &Bb) -> S {
        let p = self.world(x, y, z);
        if !cbb.has(p.0, p.1, p.2) {
            return states::st("air");
        }
        c.get(p.0, p.1, p.2)
    }
    /// cru.a(brz, x, y, z, cra) isInterior — 한 칸 위가 OCEAN_FLOOR_WG 높이 아래
    pub fn interior(&self, c: &mut Ctx, x: i32, y: i32, z: i32, cbb: &Bb) -> bool {
        let (wx, wy, wz) = (self.wx(x, z), self.wy(y + 1), self.wz(x, z));
        if !cbb.has(wx, wy, wz) {
            return false;
        }
        wy < c.height(Hm::OceanFloorWg, wx, wz)
    }
    /// cru.b(bsr, cra, …) generateAirBox
    #[allow(clippy::too_many_arguments)]
    pub fn air_box(&self, c: &mut Ctx, cbb: &Bb, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) {
        let air = states::st("air");
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    self.put(c, air, x, y, z, cbb);
                }
            }
        }
    }
    /// cru.a(bsr, cra, x0..z1, edge, inner, skipAir) generateBox
    #[allow(clippy::too_many_arguments)]
    pub fn gen_box(&self, c: &mut Ctx, cbb: &Bb, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, edge: S, inner: S, skip_air: bool) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if skip_air && states::is_air(self.block(c, x, y, z, cbb)) {
                        continue;
                    }
                    let e = y == y0 || y == y1 || x == x0 || x == x1 || z == z0 || z == z1;
                    self.put(c, if e { edge } else { inner }, x, y, z, cbb);
                }
            }
        }
    }
    /// cru.a(bsr, cra, x0..z1, skipAir, Random, cru.a selector) generateBox (고르개)
    #[allow(clippy::too_many_arguments)]
    pub fn gen_box_sel(&self, c: &mut Ctx, cbb: &Bb, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, skip_air: bool, r: &mut R, sel: &mut dyn FnMut(&mut R, i32, i32, i32, bool) -> S) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if skip_air && states::is_air(self.block(c, x, y, z, cbb)) {
                        continue;
                    }
                    let e = y == y0 || y == y1 || x == x0 || x == x1 || z == z0 || z == z1;
                    let s = sel(r, x, y, z, e);
                    self.put(c, s, x, y, z, cbb);
                }
            }
        }
    }
    /// cru.a(bsr, cra, Random, float, x0..z1, edge, inner, skipAir, needInterior) generateMaybeBox
    #[allow(clippy::too_many_arguments)]
    pub fn maybe_box(
        &self,
        c: &mut Ctx,
        cbb: &Bb,
        r: &mut R,
        f: f32,
        x0: i32,
        y0: i32,
        z0: i32,
        x1: i32,
        y1: i32,
        z1: i32,
        edge: S,
        inner: S,
        skip_air: bool,
        need_interior: bool,
    ) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if r.next_float() > f {
                        continue;
                    }
                    if skip_air && states::is_air(self.block(c, x, y, z, cbb)) {
                        continue;
                    }
                    if need_interior && !self.interior(c, x, y, z, cbb) {
                        continue;
                    }
                    let e = y == y0 || y == y1 || x == x0 || x == x1 || z == z0 || z == z1;
                    self.put(c, if e { edge } else { inner }, x, y, z, cbb);
                }
            }
        }
    }
    /// cru.a(bsr, cra, Random, float, x, y, z, ceh) maybeGenerateBlock
    #[allow(clippy::too_many_arguments)]
    pub fn maybe(&self, c: &mut Ctx, cbb: &Bb, r: &mut R, f: f32, x: i32, y: i32, z: i32, s: S) {
        if r.next_float() < f {
            self.put(c, s, x, y, z, cbb);
        }
    }
    /// cru.a(bsr, cra, x0..z1, ceh, skipAir) generateUpperHalfSphere
    #[allow(clippy::too_many_arguments)]
    pub fn half_sphere(&self, c: &mut Ctx, cbb: &Bb, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, s: S, skip_air: bool) {
        let f = (x1 - x0 + 1) as f32;
        let g = (y1 - y0 + 1) as f32;
        let h = (z1 - z0 + 1) as f32;
        let cx = x0 as f32 + f / 2.0;
        let cz = z0 as f32 + h / 2.0;
        for y in y0..=y1 {
            let fy = (y - y0) as f32 / g;
            for x in x0..=x1 {
                let fx = (x as f32 - cx) / (f * 0.5);
                for z in z0..=z1 {
                    let fz = (z as f32 - cz) / (h * 0.5);
                    if skip_air && states::is_air(self.block(c, x, y, z, cbb)) {
                        continue;
                    }
                    if fx * fx + fy * fy + fz * fz <= 1.05 {
                        self.put(c, s, x, y, z, cbb);
                    }
                }
            }
        }
    }
    /// cru.b(bsr, ceh, x, y, z, cra) fillColumnDown — 공기·액체인 동안 아래로 (setBlock 직접, 회전 없음)
    pub fn fill_down(&self, c: &mut Ctx, s: S, x: i32, y: i32, z: i32, cbb: &Bb) {
        let (wx, mut wy, wz) = self.world(x, y, z);
        if !cbb.has(wx, wy, wz) {
            return;
        }
        loop {
            let cur = c.get(wx, wy, wz);
            if !((states::is_air(cur) || states::mat_liquid(cur)) && wy > 1) {
                break;
            }
            c.set(wx, wy, wz, s);
            wy -= 1;
        }
    }
    /// cru.a(brc, cra) edgesLiquid — 상자 껍질(청크 상자로 자름)에 액체 재질이 있으면 true
    pub fn edges_liquid(&self, c: &Ctx, cbb: &Bb) -> bool {
        let b = &self.bb;
        let x0 = (b.x0 - 1).max(cbb.x0);
        let y0 = (b.y0 - 1).max(cbb.y0);
        let z0 = (b.z0 - 1).max(cbb.z0);
        let x1 = (b.x1 + 1).min(cbb.x1);
        let y1 = (b.y1 + 1).min(cbb.y1);
        let z1 = (b.z1 + 1).min(cbb.z1);
        let liq = |x, y, z| states::mat_liquid(c.get(x, y, z));
        for x in x0..=x1 {
            for z in z0..=z1 {
                if liq(x, y0, z) || liq(x, y1, z) {
                    return true;
                }
            }
        }
        for x in x0..=x1 {
            for y in y0..=y1 {
                if liq(x, y, z0) || liq(x, y, z1) {
                    return true;
                }
            }
        }
        for z in z0..=z1 {
            for y in y0..=y1 {
                if liq(x0, y, z) || liq(x1, y, z) {
                    return true;
                }
            }
        }
        false
    }
    /// cru.a(bsr, cra, Random, x, y, z, vk) createChest (조각 좌표)
    #[allow(clippy::too_many_arguments)]
    pub fn chest(&self, c: &mut Ctx, cbb: &Bb, r: &mut R, x: i32, y: i32, z: i32, loot: &str, state: Option<S>) -> bool {
        let p = self.world(x, y, z);
        create_chest(c, cbb, r, p, loot, state)
    }
}

/// cru.a(bsk, cra, Random, fx, vk, ceh) createChest (세계 좌표)
pub fn create_chest(c: &mut Ctx, cbb: &Bb, r: &mut R, p: (i32, i32, i32), loot: &str, state: Option<S>) -> bool {
    if !cbb.has(p.0, p.1, p.2) || states::is(c.get(p.0, p.1, p.2), "chest") {
        return false;
    }
    let s = match state {
        Some(s) => s,
        None => super::feature::reorient(c, p, states::st("chest")),
    };
    c.set(p.0, p.1, p.2, s);
    let seed = r.next_long();
    c.reg.add_tile(super::Tile { x: p.0, y: p.1, z: p.2, id: "chest", loot: Some((loot.into(), seed)), spawner: None });
    true
}

/// cru.a(List, cra) findCollisionPiece
pub fn collides(list: &[Bb], b: &Bb) -> bool {
    list.iter().any(|o| o.hits(b))
}

// ───────── 시작 창고 ─────────

/// 조각 하나 (구조물마다)
pub enum Piece {
    Mine(super::mineshaft::MPiece),
    Pool(super::jigsaw::PoolPiece),
    Fort(super::fortress::FPiece),
    Temple(super::temple::TPiece),
    Monument(super::monument::MonPiece),
}

impl Piece {
    pub fn bb(&self) -> &Bb {
        match self {
            Piece::Mine(p) => &p.base.bb,
            Piece::Pool(p) => &p.bb,
            Piece::Fort(p) => &p.base.bb,
            Piece::Temple(p) => &p.base.bb,
            Piece::Monument(p) => &p.bb,
        }
    }
    pub fn shift(&mut self, dx: i32, dy: i32, dz: i32) {
        match self {
            Piece::Mine(p) => p.shift(dx, dy, dz),
            Piece::Pool(p) => p.shift(dx, dy, dz),
            Piece::Fort(p) => p.shift(dx, dy, dz),
            Piece::Temple(p) => p.shift(dx, dy, dz),
            Piece::Monument(p) => p.shift(dx, dy, dz),
        }
    }
    /// cru.a(bsr,bsn,cfy,Random,cra,brd,fx) postProcess
    fn place(&mut self, c: &mut Ctx, r: &mut R, cbb: &Bb, origin: (i32, i32, i32)) -> bool {
        match self {
            Piece::Mine(p) => p.place(c, r, cbb),
            Piece::Pool(p) => p.place(c, r, cbb, origin),
            Piece::Fort(p) => p.place(c, r, cbb),
            Piece::Temple(p) => p.place(c, r, cbb),
            Piece::Monument(p) => p.place(c, r, cbb),
        }
    }
}

/// crv StructureStart
pub struct StartRec {
    pub kind: &'static str,
    pub cx: i32,
    pub cz: i32,
    pub bb: Bb,
    pub pieces: Vec<Piece>,
    /// cqz BeardedStructureStart 의 상자 넓힘 (지그소 12, 그 밖 0)
    pub pad: i32,
}

impl StartRec {
    pub fn new(kind: &'static str, cx: i32, cz: i32) -> StartRec {
        StartRec { kind, cx, cz, bb: Bb::unknown(), pieces: Vec::new(), pad: 0 }
    }
    /// crv.b() calculateBoundingBox (cqz.b: 사방 +12)
    pub fn calc_bb(&mut self) {
        let mut b = Bb::unknown();
        for p in &self.pieces {
            b.expand(p.bb());
        }
        let k = self.pad;
        if k != 0 {
            b = Bb::new(b.x0 - k, b.y0 - k, b.z0 - k, b.x1 + k, b.y1 + k, b.z1 + k);
        }
        self.bb = b;
    }
    /// crv.a(int, Random, int) moveBelowSeaLevel
    pub fn move_below_sea(&mut self, sea: i32, r: &mut R, off: i32) {
        let n4 = sea - off;
        let mut n5 = self.bb.ys() + 1;
        if n5 < n4 {
            n5 += r.next_int(n4 - n5);
        }
        let d = n5 - self.bb.y1;
        self.shift_all(d);
    }
    /// crv.a(Random, int, int) moveInsideHeights
    pub fn move_inside(&mut self, r: &mut R, lo: i32, hi: i32) {
        let n4 = hi - lo + 1 - self.bb.ys();
        let n5 = if n4 > 1 { lo + r.next_int(n4) } else { lo };
        let d = n5 - self.bb.y0;
        self.shift_all(d);
    }
    pub fn shift_all(&mut self, dy: i32) {
        self.bb.shift(0, dy, 0);
        for p in &mut self.pieces {
            p.shift(0, dy, 0);
        }
    }
    /// crv.a(bsr,bsn,cfy,Random,cra,brd) placeInChunk
    pub fn place_in_chunk(&mut self, c: &mut Ctx, r: &mut R, cbb: &Bb) {
        if self.pieces.is_empty() {
            return;
        }
        let b0 = *self.pieces[0].bb();
        let ctr = b0.center();
        let origin = (ctr.0, b0.y0, ctr.2);
        let mut i = 0;
        while i < self.pieces.len() {
            if self.pieces[i].bb().hits(cbb) && !self.pieces[i].place(c, r, cbb, origin) {
                self.pieces.remove(i);
            } else {
                i += 1;
            }
        }
        self.calc_bb();
    }
}

pub type StartRef = Arc<Mutex<StartRec>>;

/// 작업 스레드가 같이 쓰는 시작 표 — (종류 색인, cx, cz) → 시작 (없으면 None)
#[derive(Default)]
pub struct Starts {
    map: Mutex<HashMap<(u8, i32, i32), Option<StartRef>>>,
}

fn kind_index(kind: &str) -> u8 {
    super::structure::NAMES.iter().position(|(_, k)| *k == kind).unwrap_or(255) as u8
}

impl Starts {
    /// 이 청크의 이 종류 시작 (처음이면 만든다)
    pub fn get(&self, t: &mut Terrain, seed: i64, kind: &'static str, cx: i32, cz: i32) -> Option<StartRef> {
        let key = (kind_index(kind), cx, cz);
        if let Some(v) = self.map.lock().unwrap().get(&key) {
            return v.clone();
        }
        let made = make_start(t, seed, kind, cx, cz).map(|s| Arc::new(Mutex::new(s)));
        self.map.lock().unwrap().entry(key).or_insert(made).clone()
    }
    /// 이 청크를 참조하는 시작들 (cfy.a(bsr,bsn,cfw) createReferences — 둘레 8 청크, 시작 상자가 청크와 겹침).
    /// 차례는 x 다음 z (정품 LongOpenHashSet 차례는 미확인)
    pub fn referencing(&self, t: &mut Terrain, seed: i64, kind: &'static str, cx: i32, cz: i32) -> Vec<StartRef> {
        let mut out = Vec::new();
        let (x0, z0) = (cx << 4, cz << 4);
        for sx in cx - 8..=cx + 8 {
            for sz in cz - 8..=cz + 8 {
                if let Some(s) = self.get(t, seed, kind, sx, sz) {
                    let hit = s.lock().unwrap().bb.hits_xz(x0, z0, x0 + 15, z0 + 15);
                    if hit {
                        out.push(s);
                    }
                }
            }
        }
        out
    }
    /// 이미 생성된 `kind` 구조물 시작 상자 안에 `(x, y, z)` 가 들어가는가 (가디언·마녀·약탈자 스폰 판정)
    pub fn inside(&self, kind: &'static str, x: i32, y: i32, z: i32) -> bool {
        let ki = kind_index(kind);
        let (cx, cz) = (x >> 4, z >> 4);
        let Ok(map) = self.map.lock() else { return false };
        for sx in cx - 8..=cx + 8 {
            for sz in cz - 8..=cz + 8 {
                if let Some(Some(s)) = map.get(&(ki, sx, sz)) {
                    if let Ok(rec) = s.lock() {
                        if rec.bb.has(x, y, z) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

/// cla.a(…) generate → crv.a(gn,cfy,csw,int,int,bsv,C) generatePieces. 조각 없으면 None (isValid)
fn make_start(t: &mut Terrain, seed: i64, kind: &'static str, cx: i32, cz: i32) -> Option<StartRec> {
    let sea = t.set.sea_level;
    let st = super::structure::start_at(&mut t.source, seed, sea, kind, cx, cz)?;
    let mut r = R::new(0);
    r.set_large_feature_seed(seed, cx, cz);
    let mut s = StartRec::new(kind, cx, cz);
    match kind {
        "minecraft:mineshaft" => super::mineshaft::generate(&mut s, &mut r, t, st.configured),
        "minecraft:village" | "minecraft:pillager_outpost" | "minecraft:bastion_remnant" => {
            super::jigsaw::generate(&mut s, &mut r, t, seed, st.configured)
        }
        "minecraft:fortress" => super::fortress::generate(&mut s, &mut r),
        "minecraft:desert_pyramid" | "minecraft:swamp_hut" | "minecraft:jungle_pyramid" => super::temple::generate(&mut s, &mut r, kind),
        "minecraft:monument" => super::monument::generate(&mut s, &mut r, sea),
        _ => return None,
    }
    if s.pieces.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// 시작 창고를 쓰는 구조물인가
pub fn uses_starts(kind: &str) -> bool {
    matches!(kind, "minecraft:mineshaft" | "minecraft:village" | "minecraft:pillager_outpost" | "minecraft:bastion_remnant" | "minecraft:fortress" | "minecraft:desert_pyramid" | "minecraft:swamp_hut" | "minecraft:jungle_pyramid" | "minecraft:monument")
}

/// bsv.a 의 구조물 한 종류: startsForFeature → placeInChunk
pub fn place_kind(c: &mut Ctx, r: &mut R, kind: &'static str, cx: i32, cz: i32) {
    let seed = c.seed;
    let list = c.starts.referencing(c.t, seed, kind, cx, cz);
    let cbb = Bb::xz(cx << 4, cz << 4, (cx << 4) + 15, (cz << 4) + 15);
    for s in list {
        s.lock().unwrap().place_in_chunk(c, r, &cbb);
    }
}

// ───────── postprocessing (LevelChunk.postProcessGeneration → Block.updateFromNeighbourShapes) ─────────

/// 울타리·철창이 이을 수 없는 블록 (Block.isExceptionForConnection)
fn connect_exception(s: S) -> bool {
    let n = states::block_name(s);
    n.ends_with("_leaves") || n.ends_with("shulker_box") || matches!(n, "barrier" | "carved_pumpkin" | "jack_o_lantern" | "melon" | "pumpkin")
}

/// 옆 블록 면이 튼튼한가 — 정품 isFaceSturdy(옆, 반대 방향). 여기서는 꽉 찬 충돌 상자로 갈음 (미확인: 계단·반블록 면)
fn sturdy(s: S) -> bool {
    states::full_collision(s)
}

fn is_fence(s: S) -> bool {
    states::in_tag(s, "fences")
}

/// bwq FenceBlock.connectsTo
fn fence_connects(me: S, n: S, dir: Dir) -> bool {
    let same = is_fence(n) && (states::in_tag(n, "wooden_fences") == states::in_tag(me, "wooden_fences"));
    let gate = states::in_tag(n, "fence_gates") && {
        // bww FenceGateBlock.connectsToDirection: 문 축이 dir 에 수직
        let f = states::prop(n, "facing").unwrap_or("north");
        let fz = f == "north" || f == "south";
        fz != dir.axis_z()
    };
    (!connect_exception(n) && sturdy(n)) || same || gate
}

/// bxq IronBarsBlock.attachsTo
fn bars_connects(n: S) -> bool {
    let pane = states::block_name(n).ends_with("glass_pane") || states::is(n, "iron_bars");
    (!connect_exception(n) && sturdy(n)) || pane || states::in_tag(n, "walls")
}

/// 표시된 칸 하나의 모양 갱신 (UPDATE_SHAPE_ORDER = WEST EAST NORTH SOUTH DOWN UP).
/// get 은 세계 칸 읽기. 바뀐 상태(없어지면 공기)를 돌려준다
pub fn update_shape(s: S, p: (i32, i32, i32), get: &dyn Fn(i32, i32, i32) -> S) -> S {
    let n = states::block_name(s);
    let at = |d: Dir| get(p.0 + d.dx(), p.1, p.2 + d.dz());
    if is_fence(s) || n == "iron_bars" || n.ends_with("glass_pane") {
        let mut o = s;
        for d in [Dir::West, Dir::East, Dir::North, Dir::South] {
            let ns = at(d);
            let v = if is_fence(s) { fence_connects(s, ns, d) } else { bars_connects(ns) };
            o = states::with_b(o, d.name(), v);
        }
        return o;
    }
    if n == "wall_torch" || n == "ladder" {
        // 붙은 면(facing 반대쪽)이 튼튼하지 않으면 없어짐 — canSurvive
        let f = states::prop(s, "facing").unwrap_or("north");
        let d = match f {
            "south" => Dir::South,
            "west" => Dir::West,
            "east" => Dir::East,
            _ => Dir::North,
        };
        let back = at(d.opposite());
        if !sturdy(back) {
            return states::st("air");
        }
        return s;
    }
    if n == "torch" {
        // bxw/cba: 아래 칸 canSupportCenter — 꽉 찬 블록·울타리·벽 (미확인: 그 밖의 가운데 받침)
        let below = get(p.0, p.1 - 1, p.2);
        if !(sturdy(below) || is_fence(below) || states::in_tag(below, "walls")) {
            return states::st("air");
        }
        return s;
    }
    s
}
