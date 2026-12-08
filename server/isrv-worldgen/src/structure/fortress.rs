//! 네더 요새 — MapGenNetherBridge (aqi), StructureNetherBridgeStart (aqi.a), StructureNetherBridgePieces (aqj).
//!
//! 조각 (aqj.x): a 다리 교차로(NeBCr), b 끝(NeBEF), c 곧은 다리(NeBS), d 복도 계단(NeCCS), e T 발코니(NeCTB),
//! f 용암 우물 방(NeCE), g 작은 교차 복도(NeSCSC), h 왼쪽 꺾임(NeSCLT), i 복도(NeSC), j 오른쪽 꺾임(NeSCRT),
//! k 네더 사마귀 방(NeCSR), l 블레이즈 스포너 대(NeMT), o 방 교차로(NeRC), p 계단 방(NeSR), q 시작(NeStart).

use super::*;

const BRICK: u16 = st(NETHER_BRICK, 0);
const FENCE: u16 = st(113, 0);
const STAIRS_ID: u16 = 114;
const WART: u16 = st(115, 0);

/// aqj.m.a 상자 전리품
const LOOT: [(&str, i16, i32, i32, i32, i32); 12] = [
    loot("minecraft:diamond", 0, 1, 3, 5, 64),
    loot("minecraft:iron_ingot", 0, 1, 5, 5, 64),
    loot("minecraft:gold_ingot", 0, 1, 3, 15, 64),
    loot("minecraft:golden_sword", 0, 1, 1, 5, 1),
    loot("minecraft:golden_chestplate", 0, 1, 1, 5, 1),
    loot("minecraft:flint_and_steel", 0, 1, 1, 5, 1),
    loot("minecraft:nether_wart", 0, 3, 7, 5, 64),
    loot("minecraft:saddle", 0, 1, 1, 10, 1),
    loot("minecraft:golden_horse_armor", 0, 1, 1, 8, 1),
    loot("minecraft:iron_horse_armor", 0, 1, 1, 5, 1),
    loot("minecraft:diamond_horse_armor", 0, 1, 1, 3, 1),
    loot("minecraft:obsidian", 0, 2, 4, 2, 64),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum T {
    Crossing,
    End,
    Straight,
    CorridorStairs,
    TBalcony,
    LavaRoom,
    SmallCrossing,
    LeftTurn,
    Corridor,
    RightTurn,
    WartRoom,
    Throne,
    RoomCrossing,
    Stairs,
}

#[derive(Clone, Debug)]
pub enum Kind {
    Crossing,
    /// aqj.b Seed
    End { seed: i32 },
    Straight,
    CorridorStairs,
    TBalcony,
    LavaRoom,
    SmallCrossing,
    /// aqj.h Chest
    LeftTurn { chest: bool },
    Corridor,
    /// aqj.j Chest
    RightTurn { chest: bool },
    WartRoom,
    /// aqj.l Mob
    Throne { mob: bool },
    RoomCrossing,
    Stairs,
}

#[derive(Clone, Debug)]
pub struct P {
    pub b: Base,
    pub kind: Kind,
}

impl Piece for P {
    fn base(&self) -> &Base {
        &self.b
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.b
    }
}

/// aqj.n PieceWeight
#[derive(Clone, Debug)]
struct N {
    t: T,
    weight: i32,
    placed: i32,
    max: i32,
    repeat: bool,
}

impl N {
    fn ok(&self) -> bool {
        self.max == 0 || self.placed < self.max
    }
}

fn bridge_list() -> Vec<N> {
    let n = |t, weight, max, repeat| N { t, weight, placed: 0, max, repeat };
    vec![n(T::Straight, 30, 0, true), n(T::Crossing, 10, 4, false), n(T::RoomCrossing, 10, 4, false), n(T::Stairs, 10, 3, false), n(T::Throne, 5, 2, false), n(T::LavaRoom, 5, 1, false)]
}

fn castle_list() -> Vec<N> {
    let n = |t, weight, max, repeat| N { t, weight, placed: 0, max, repeat };
    vec![
        n(T::Corridor, 25, 0, true),
        n(T::SmallCrossing, 15, 5, false),
        n(T::RightTurn, 5, 10, false),
        n(T::LeftTurn, 5, 10, false),
        n(T::CorridorStairs, 10, 3, true),
        n(T::TBalcony, 7, 2, false),
        n(T::WartRoom, 5, 2, false),
    ]
}

/// 시작 조각(aqj.q)이 들고 다니는 상태
struct Ctx {
    start_bb: BB,
    bridge: Vec<N>,
    castle: Vec<N>,
    /// aqj.q.b — 마지막에 놓은 무게 항목
    last: Option<T>,
    /// aqj.q.e — 아직 buildComponent 안 한 조각 (list 색인)
    pending: Vec<usize>,
    list: Vec<P>,
}

/// aqj.b(n, …) — 종류별 정적 생성 함수 (상자 · 위 10 초과 · 안 겹침)
#[allow(clippy::too_many_arguments)]
fn make(t: T, list: &[P], r: &mut R, x: i32, y: i32, z: i32, f: Facing, depth: i32) -> Option<P> {
    let (ow, oh, od, w, h, d) = match t {
        T::Straight => (-1, -3, 0, 5, 10, 19),
        T::Crossing => (-8, -3, 0, 19, 10, 19),
        T::RoomCrossing => (-2, 0, 0, 7, 9, 7),
        T::Stairs => (-2, 0, 0, 7, 11, 7),
        T::Throne => (-2, 0, 0, 7, 8, 9),
        T::LavaRoom => (-5, -3, 0, 13, 14, 13),
        T::Corridor | T::RightTurn | T::LeftTurn | T::SmallCrossing => (-1, 0, 0, 5, 7, 5),
        T::CorridorStairs => (-1, -7, 0, 5, 14, 10),
        T::TBalcony => (-3, 0, 0, 9, 7, 9),
        T::WartRoom => (-5, -3, 0, 13, 14, 13),
        T::End => (-1, -3, 0, 5, 10, 8),
    };
    let bb = BB::component(x, y, z, ow, oh, od, w, h, d, f);
    // aqj.m.a(aqe): bb.y0 > 10, aqt.a(List, aqe) findIntersecting
    if bb.y0 <= 10 || find_intersecting(list, &bb).is_some() {
        return None;
    }
    let kind = match t {
        T::Crossing => Kind::Crossing,
        T::End => Kind::End { seed: r.next_int() },
        T::Straight => Kind::Straight,
        T::CorridorStairs => Kind::CorridorStairs,
        T::TBalcony => Kind::TBalcony,
        T::LavaRoom => Kind::LavaRoom,
        T::SmallCrossing => Kind::SmallCrossing,
        T::LeftTurn => Kind::LeftTurn { chest: r.next_int_n(3) == 0 },
        T::Corridor => Kind::Corridor,
        T::RightTurn => Kind::RightTurn { chest: r.next_int_n(3) == 0 },
        T::WartRoom => Kind::WartRoom,
        T::Throne => Kind::Throne { mob: false },
        T::RoomCrossing => Kind::RoomCrossing,
        T::Stairs => Kind::Stairs,
    };
    Some(P { b: Base::new(depth, bb, Some(f)), kind })
}

impl Ctx {
    /// aqj.m.a(List<n>) — 아직 놓을 수 있는 게 있으면 무게 합, 아니면 -1
    fn total(l: &[N]) -> i32 {
        let mut any = false;
        let mut sum = 0;
        for n in l {
            if n.max > 0 && n.placed < n.max {
                any = true;
            }
            sum += n.weight;
        }
        if any { sum } else { -1 }
    }

    /// aqj.m.a(q, List<n>, List<aqt>, Random, x,y,z, cq, int)
    #[allow(clippy::too_many_arguments)]
    fn choose(&mut self, castle: bool, r: &mut R, x: i32, y: i32, z: i32, f: Facing, depth: i32) -> Option<P> {
        let total = Self::total(if castle { &self.castle } else { &self.bridge });
        let ok = total > 0 && depth <= 30;
        let mut tries = 0;
        while tries < 5 && ok {
            tries += 1;
            let mut k = r.next_int_n(total);
            let len = if castle { self.castle.len() } else { self.bridge.len() };
            let mut i = 0;
            while i < len {
                let (t, weight, okn, repeat) = {
                    let n = if castle { &self.castle[i] } else { &self.bridge[i] };
                    (n.t, n.weight, n.ok(), n.repeat)
                };
                k -= weight;
                if k < 0 {
                    if !okn || (Some(t) == self.last && !repeat) {
                        break;
                    }
                    if let Some(p) = make(t, &self.list, r, x, y, z, f, depth) {
                        let l = if castle { &mut self.castle } else { &mut self.bridge };
                        l[i].placed += 1;
                        self.last = Some(t);
                        if !l[i].ok() {
                            l.remove(i);
                        }
                        return Some(p);
                    }
                }
                i += 1;
            }
        }
        make(T::End, &self.list, r, x, y, z, f, depth)
    }

    /// aqj.m.a(q, List<aqt>, Random, x,y,z, cq, int, boolean) — 시작점에서 112 칸 안이면 무게 표에서, 아니면 끝 조각(목록에 안 넣음)
    #[allow(clippy::too_many_arguments)]
    fn next(&mut self, r: &mut R, x: i32, y: i32, z: i32, f: Facing, depth: i32, castle: bool) {
        if (x - self.start_bb.x0).abs() <= 112 && (z - self.start_bb.z0).abs() <= 112 {
            if let Some(p) = self.choose(castle, r, x, y, z, f, depth + 1) {
                self.list.push(p);
                self.pending.push(self.list.len() - 1);
            }
        } else {
            let _ = make(T::End, &self.list, r, x, y, z, f, depth);
        }
    }

    /// aqj.m.a(q, List, Random, int, int, boolean) getNextComponentNormal
    fn normal(&mut self, me: usize, r: &mut R, i: i32, j: i32, castle: bool) {
        let (bb, f, d) = (self.list[me].b.bb, self.list[me].b.facing, self.list[me].b.ty);
        match f {
            Some(Facing::North) => self.next(r, bb.x0 + i, bb.y0 + j, bb.z0 - 1, Facing::North, d, castle),
            Some(Facing::South) => self.next(r, bb.x0 + i, bb.y0 + j, bb.z1 + 1, Facing::South, d, castle),
            Some(Facing::West) => self.next(r, bb.x0 - 1, bb.y0 + j, bb.z0 + i, Facing::West, d, castle),
            Some(Facing::East) => self.next(r, bb.x1 + 1, bb.y0 + j, bb.z0 + i, Facing::East, d, castle),
            None => {}
        }
    }

    /// aqj.m.b — 왼쪽 (getNextComponentX)
    fn left(&mut self, me: usize, r: &mut R, i: i32, j: i32, castle: bool) {
        let (bb, f, d) = (self.list[me].b.bb, self.list[me].b.facing, self.list[me].b.ty);
        match f {
            Some(Facing::North) | Some(Facing::South) => self.next(r, bb.x0 - 1, bb.y0 + i, bb.z0 + j, Facing::West, d, castle),
            Some(Facing::West) | Some(Facing::East) => self.next(r, bb.x0 + j, bb.y0 + i, bb.z0 - 1, Facing::North, d, castle),
            None => {}
        }
    }

    /// aqj.m.c — 오른쪽 (getNextComponentZ)
    fn right(&mut self, me: usize, r: &mut R, i: i32, j: i32, castle: bool) {
        let (bb, f, d) = (self.list[me].b.bb, self.list[me].b.facing, self.list[me].b.ty);
        match f {
            Some(Facing::North) | Some(Facing::South) => self.next(r, bb.x1 + 1, bb.y0 + i, bb.z0 + j, Facing::East, d, castle),
            Some(Facing::West) | Some(Facing::East) => self.next(r, bb.x0 + j, bb.y0 + i, bb.z1 + 1, Facing::South, d, castle),
            None => {}
        }
    }

    /// aqt.a(aqt, List, Random) buildComponent
    fn build(&mut self, me: usize, r: &mut R) {
        let kind = self.list[me].kind.clone();
        match kind {
            Kind::Crossing => {
                self.normal(me, r, 8, 3, false);
                self.left(me, r, 3, 8, false);
                self.right(me, r, 3, 8, false);
            }
            Kind::Straight => self.normal(me, r, 1, 3, false),
            Kind::CorridorStairs => self.normal(me, r, 1, 0, true),
            Kind::TBalcony => {
                let f = self.list[me].b.facing;
                let i = if f == Some(Facing::West) || f == Some(Facing::North) { 5 } else { 1 };
                let c = r.next_int_n(8) > 0;
                self.left(me, r, 0, i, c);
                let c = r.next_int_n(8) > 0;
                self.right(me, r, 0, i, c);
            }
            Kind::LavaRoom => self.normal(me, r, 5, 3, true),
            Kind::SmallCrossing => {
                self.normal(me, r, 1, 0, true);
                self.left(me, r, 0, 1, true);
                self.right(me, r, 0, 1, true);
            }
            Kind::LeftTurn { .. } => self.left(me, r, 0, 1, true),
            Kind::Corridor => self.normal(me, r, 1, 0, true),
            Kind::RightTurn { .. } => self.right(me, r, 0, 1, true),
            Kind::WartRoom => {
                self.normal(me, r, 5, 3, true);
                self.normal(me, r, 5, 11, true);
            }
            Kind::RoomCrossing => {
                self.normal(me, r, 2, 0, false);
                self.left(me, r, 0, 2, false);
                self.right(me, r, 0, 2, false);
            }
            Kind::Stairs => self.right(me, r, 6, 2, false),
            Kind::End { .. } | Kind::Throne { .. } => {}
        }
    }
}

/// aqi.a StructureNetherBridgeStart
pub fn start(r: &mut R, cx: i32, cz: i32) -> Start<P> {
    let (x, z) = ((cx << 4) + 2, (cz << 4) + 2);
    // aqj.a(Random,int,int): 방향 = cq.c.a.a(Random), 상자는 방향과 무관
    let f = Facing::random(r);
    let bb = BB::new(x, 64, z, x + 19 - 1, 73, z + 19 - 1);
    let q = P { b: Base::new(0, bb, Some(f)), kind: Kind::Crossing };
    let mut c = Ctx { start_bb: bb, bridge: bridge_list(), castle: castle_list(), last: None, pending: Vec::new(), list: vec![q] };
    c.build(0, r);
    while !c.pending.is_empty() {
        let i = r.next_int_n(c.pending.len() as i32) as usize;
        let p = c.pending.remove(i);
        c.build(p, r);
    }
    let mut s = Start::new(cx, cz);
    s.pieces = c.list;
    s.update_bb();
    s.set_random_height(r, 48, 70);
    s
}

impl P {
    /// aqt.a(adm, Random, aqe) addComponentParts
    pub fn add_parts<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, sbb: &BB) -> bool {
        let b = &self.b;
        let fill = |w: &mut W, x0, y0, z0, x1, y1, z1, s: u16| b.fill(w, sbb, x0, y0, z0, x1, y1, z1, s, s, false);
        let air = st(AIR, 0);
        match &mut self.kind {
            Kind::Crossing => {
                fill(w, 7, 3, 0, 11, 4, 18, BRICK);
                fill(w, 0, 3, 7, 18, 4, 11, BRICK);
                fill(w, 8, 5, 0, 10, 7, 18, air);
                fill(w, 0, 5, 8, 18, 7, 10, air);
                fill(w, 7, 5, 0, 7, 5, 7, BRICK);
                fill(w, 7, 5, 11, 7, 5, 18, BRICK);
                fill(w, 11, 5, 0, 11, 5, 7, BRICK);
                fill(w, 11, 5, 11, 11, 5, 18, BRICK);
                fill(w, 0, 5, 7, 7, 5, 7, BRICK);
                fill(w, 11, 5, 7, 18, 5, 7, BRICK);
                fill(w, 0, 5, 11, 7, 5, 11, BRICK);
                fill(w, 11, 5, 11, 18, 5, 11, BRICK);
                fill(w, 7, 2, 0, 11, 2, 5, BRICK);
                fill(w, 7, 2, 13, 11, 2, 18, BRICK);
                fill(w, 7, 0, 0, 11, 1, 3, BRICK);
                fill(w, 7, 0, 15, 11, 1, 18, BRICK);
                for x in 7..=11 {
                    for z in 0..=2 {
                        b.fill_down(w, BRICK, x, -1, z, sbb);
                        b.fill_down(w, BRICK, x, -1, 18 - z, sbb);
                    }
                }
                fill(w, 0, 2, 7, 5, 2, 11, BRICK);
                fill(w, 13, 2, 7, 18, 2, 11, BRICK);
                fill(w, 0, 0, 7, 3, 1, 11, BRICK);
                fill(w, 15, 0, 7, 18, 1, 11, BRICK);
                for x in 0..=2 {
                    for z in 7..=11 {
                        b.fill_down(w, BRICK, x, -1, z, sbb);
                        b.fill_down(w, BRICK, 18 - x, -1, z, sbb);
                    }
                }
            }
            Kind::End { seed } => {
                let mut q = R::new(*seed as i64);
                for x in 0..=4 {
                    for y in 3..=4 {
                        let k = q.next_int_n(8);
                        fill(w, x, y, 0, x, y, k, BRICK);
                    }
                }
                let k = q.next_int_n(8);
                fill(w, 0, 5, 0, 0, 5, k, BRICK);
                let k = q.next_int_n(8);
                fill(w, 4, 5, 0, 4, 5, k, BRICK);
                for x in 0..=4 {
                    let k = q.next_int_n(5);
                    fill(w, x, 2, 0, x, 2, k, BRICK);
                }
                for x in 0..=4 {
                    for y in 0..=1 {
                        let k = q.next_int_n(3);
                        fill(w, x, y, 0, x, y, k, BRICK);
                    }
                }
            }
            Kind::Straight => {
                fill(w, 0, 3, 0, 4, 4, 18, BRICK);
                fill(w, 1, 5, 0, 3, 7, 18, air);
                fill(w, 0, 5, 0, 0, 5, 18, BRICK);
                fill(w, 4, 5, 0, 4, 5, 18, BRICK);
                fill(w, 0, 2, 0, 4, 2, 5, BRICK);
                fill(w, 0, 2, 13, 4, 2, 18, BRICK);
                fill(w, 0, 0, 0, 4, 1, 3, BRICK);
                fill(w, 0, 0, 15, 4, 1, 18, BRICK);
                for x in 0..=4 {
                    for z in 0..=2 {
                        b.fill_down(w, BRICK, x, -1, z, sbb);
                        b.fill_down(w, BRICK, x, -1, 18 - z, sbb);
                    }
                }
                fill(w, 0, 1, 1, 0, 4, 1, FENCE);
                fill(w, 0, 3, 4, 0, 4, 4, FENCE);
                fill(w, 0, 3, 14, 0, 4, 14, FENCE);
                fill(w, 0, 1, 17, 0, 4, 17, FENCE);
                fill(w, 4, 1, 1, 4, 4, 1, FENCE);
                fill(w, 4, 3, 4, 4, 4, 4, FENCE);
                fill(w, 4, 3, 14, 4, 4, 14, FENCE);
                fill(w, 4, 1, 17, 4, 4, 17, FENCE);
            }
            Kind::CorridorStairs => {
                let m = st(STAIRS_ID, b.meta(STAIRS_ID, 2) as u16);
                for z in 0..=9 {
                    let i = (7 - z).max(1);
                    let j = (i + 5).max(14 - z).min(13);
                    fill(w, 0, 0, z, 4, i, z, BRICK);
                    fill(w, 1, i + 1, z, 3, j - 1, z, air);
                    if z <= 6 {
                        b.set(w, m, 1, i + 1, z, sbb);
                        b.set(w, m, 2, i + 1, z, sbb);
                        b.set(w, m, 3, i + 1, z, sbb);
                    }
                    fill(w, 0, j, z, 4, j, z, BRICK);
                    fill(w, 0, i + 1, z, 0, j - 1, z, BRICK);
                    fill(w, 4, i + 1, z, 4, j - 1, z, BRICK);
                    if z & 1 == 0 {
                        fill(w, 0, i + 2, z, 0, i + 3, z, FENCE);
                        fill(w, 4, i + 2, z, 4, i + 3, z, FENCE);
                    }
                    for x in 0..=4 {
                        b.fill_down(w, BRICK, x, -1, z, sbb);
                    }
                }
            }
            Kind::TBalcony => {
                fill(w, 0, 0, 0, 8, 1, 8, BRICK);
                fill(w, 0, 2, 0, 8, 5, 8, air);
                fill(w, 0, 6, 0, 8, 6, 5, BRICK);
                fill(w, 0, 2, 0, 2, 5, 0, BRICK);
                fill(w, 6, 2, 0, 8, 5, 0, BRICK);
                fill(w, 1, 3, 0, 1, 4, 0, FENCE);
                fill(w, 7, 3, 0, 7, 4, 0, FENCE);
                fill(w, 0, 2, 4, 8, 2, 8, BRICK);
                fill(w, 1, 1, 4, 2, 2, 4, air);
                fill(w, 6, 1, 4, 7, 2, 4, air);
                fill(w, 0, 3, 8, 8, 3, 8, FENCE);
                fill(w, 0, 3, 6, 0, 3, 7, FENCE);
                fill(w, 8, 3, 6, 8, 3, 7, FENCE);
                fill(w, 0, 3, 4, 0, 5, 5, BRICK);
                fill(w, 8, 3, 4, 8, 5, 5, BRICK);
                fill(w, 1, 3, 5, 2, 5, 5, BRICK);
                fill(w, 6, 3, 5, 7, 5, 5, BRICK);
                fill(w, 1, 4, 5, 1, 5, 5, FENCE);
                fill(w, 7, 4, 5, 7, 5, 5, FENCE);
                for z in 0..=5 {
                    for x in 0..=8 {
                        b.fill_down(w, BRICK, x, -1, z, sbb);
                    }
                }
            }
            Kind::LavaRoom | Kind::WartRoom => {
                let lava = matches!(self.kind, Kind::LavaRoom);
                fill(w, 0, 3, 0, 12, 4, 12, BRICK);
                fill(w, 0, 5, 0, 12, 13, 12, air);
                fill(w, 0, 5, 0, 1, 12, 12, BRICK);
                fill(w, 11, 5, 0, 12, 12, 12, BRICK);
                fill(w, 2, 5, 11, 4, 12, 12, BRICK);
                fill(w, 8, 5, 11, 10, 12, 12, BRICK);
                fill(w, 5, 9, 11, 7, 12, 12, BRICK);
                fill(w, 2, 5, 0, 4, 12, 1, BRICK);
                fill(w, 8, 5, 0, 10, 12, 1, BRICK);
                fill(w, 5, 9, 0, 7, 12, 1, BRICK);
                fill(w, 2, 11, 2, 10, 12, 10, BRICK);
                if lava {
                    fill(w, 5, 8, 0, 7, 8, 0, FENCE);
                }
                let mut i = 1;
                while i <= 11 {
                    fill(w, i, 10, 0, i, 11, 0, FENCE);
                    fill(w, i, 10, 12, i, 11, 12, FENCE);
                    fill(w, 0, 10, i, 0, 11, i, FENCE);
                    fill(w, 12, 10, i, 12, 11, i, FENCE);
                    b.set(w, BRICK, i, 13, 0, sbb);
                    b.set(w, BRICK, i, 13, 12, sbb);
                    b.set(w, BRICK, 0, 13, i, sbb);
                    b.set(w, BRICK, 12, 13, i, sbb);
                    b.set(w, FENCE, i + 1, 13, 0, sbb);
                    b.set(w, FENCE, i + 1, 13, 12, sbb);
                    b.set(w, FENCE, 0, 13, i + 1, sbb);
                    b.set(w, FENCE, 12, 13, i + 1, sbb);
                    i += 2;
                }
                b.set(w, FENCE, 0, 13, 0, sbb);
                b.set(w, FENCE, 0, 13, 12, sbb);
                b.set(w, FENCE, 0, 13, 0, sbb);
                b.set(w, FENCE, 12, 13, 0, sbb);
                let mut i = 3;
                while i <= 9 {
                    fill(w, 1, 7, i, 1, 8, i, FENCE);
                    fill(w, 11, 7, i, 11, 8, i, FENCE);
                    i += 2;
                }
                if lava {
                    fill(w, 4, 2, 0, 8, 2, 12, BRICK);
                    fill(w, 0, 2, 4, 12, 2, 8, BRICK);
                    fill(w, 4, 0, 0, 8, 1, 3, BRICK);
                    fill(w, 4, 0, 9, 8, 1, 12, BRICK);
                    fill(w, 0, 0, 4, 3, 1, 8, BRICK);
                    fill(w, 9, 0, 4, 12, 1, 8, BRICK);
                    for x in 4..=8 {
                        for z in 0..=2 {
                            b.fill_down(w, BRICK, x, -1, z, sbb);
                            b.fill_down(w, BRICK, x, -1, 12 - z, sbb);
                        }
                    }
                    for x in 0..=2 {
                        for z in 4..=8 {
                            b.fill_down(w, BRICK, x, -1, z, sbb);
                            b.fill_down(w, BRICK, 12 - x, -1, z, sbb);
                        }
                    }
                    fill(w, 5, 5, 5, 7, 5, 7, BRICK);
                    fill(w, 6, 1, 6, 6, 4, 6, air);
                    b.set(w, BRICK, 6, 0, 6, sbb);
                    b.set(w, st(FLOWING_LAVA, 0), 6, 5, 6, sbb);
                    let (px, py, pz) = (b.wx(6, 6), b.wy(5), b.wz(6, 6));
                    if sbb.contains(px, py, pz) {
                        w.force_update_tick(px, py, pz, FLOWING_LAVA);
                    }
                } else {
                    let s3 = st(STAIRS_ID, b.meta(STAIRS_ID, 3) as u16);
                    for x in 0..=6 {
                        let z = x + 4;
                        for xx in 5..=7 {
                            b.set(w, s3, xx, 5 + x, z, sbb);
                        }
                        if (5..=8).contains(&z) {
                            fill(w, 5, 5, z, 7, x + 4, z, BRICK);
                        } else if (9..=10).contains(&z) {
                            fill(w, 5, 8, z, 7, x + 4, z, BRICK);
                        }
                        if x >= 1 {
                            fill(w, 5, 6 + x, z, 7, 9 + x, z, air);
                        }
                    }
                    for x in 5..=7 {
                        b.set(w, s3, x, 12, 11, sbb);
                    }
                    fill(w, 5, 6, 7, 5, 7, 7, FENCE);
                    fill(w, 7, 6, 7, 7, 7, 7, FENCE);
                    fill(w, 5, 13, 12, 7, 13, 12, air);
                    fill(w, 2, 5, 2, 3, 5, 3, BRICK);
                    fill(w, 2, 5, 9, 3, 5, 10, BRICK);
                    fill(w, 2, 5, 4, 2, 5, 8, BRICK);
                    fill(w, 9, 5, 2, 10, 5, 3, BRICK);
                    fill(w, 9, 5, 9, 10, 5, 10, BRICK);
                    fill(w, 10, 5, 4, 10, 5, 8, BRICK);
                    let s0 = st(STAIRS_ID, b.meta(STAIRS_ID, 0) as u16);
                    let s1 = st(STAIRS_ID, b.meta(STAIRS_ID, 1) as u16);
                    for z in [2, 3, 9, 10] {
                        b.set(w, s1, 4, 5, z, sbb);
                    }
                    for z in [2, 3, 9, 10] {
                        b.set(w, s0, 8, 5, z, sbb);
                    }
                    fill(w, 3, 4, 4, 4, 4, 8, st(SOUL_SAND, 0));
                    fill(w, 8, 4, 4, 9, 4, 8, st(SOUL_SAND, 0));
                    fill(w, 3, 5, 4, 4, 5, 8, WART);
                    fill(w, 8, 5, 4, 9, 5, 8, WART);
                    fill(w, 4, 2, 0, 8, 2, 12, BRICK);
                    fill(w, 0, 2, 4, 12, 2, 8, BRICK);
                    fill(w, 4, 0, 0, 8, 1, 3, BRICK);
                    fill(w, 4, 0, 9, 8, 1, 12, BRICK);
                    fill(w, 0, 0, 4, 3, 1, 8, BRICK);
                    fill(w, 9, 0, 4, 12, 1, 8, BRICK);
                    for x in 4..=8 {
                        for z in 0..=2 {
                            b.fill_down(w, BRICK, x, -1, z, sbb);
                            b.fill_down(w, BRICK, x, -1, 12 - z, sbb);
                        }
                    }
                    for x in 0..=2 {
                        for z in 4..=8 {
                            b.fill_down(w, BRICK, x, -1, z, sbb);
                            b.fill_down(w, BRICK, 12 - x, -1, z, sbb);
                        }
                    }
                }
            }
            Kind::SmallCrossing => {
                fill(w, 0, 0, 0, 4, 1, 4, BRICK);
                fill(w, 0, 2, 0, 4, 5, 4, air);
                fill(w, 0, 2, 0, 0, 5, 0, BRICK);
                fill(w, 4, 2, 0, 4, 5, 0, BRICK);
                fill(w, 0, 2, 4, 0, 5, 4, BRICK);
                fill(w, 4, 2, 4, 4, 5, 4, BRICK);
                fill(w, 0, 6, 0, 4, 6, 4, BRICK);
                floor5(b, w, sbb);
            }
            Kind::LeftTurn { chest } => {
                fill(w, 0, 0, 0, 4, 1, 4, BRICK);
                fill(w, 0, 2, 0, 4, 5, 4, air);
                fill(w, 4, 2, 0, 4, 5, 4, BRICK);
                fill(w, 4, 3, 1, 4, 4, 1, FENCE);
                fill(w, 4, 3, 3, 4, 4, 3, FENCE);
                fill(w, 0, 2, 0, 0, 5, 0, BRICK);
                fill(w, 0, 2, 4, 3, 5, 4, BRICK);
                b.fill(w, sbb, 1, 3, 4, 1, 4, 4, FENCE, BRICK, false);
                b.fill(w, sbb, 3, 3, 4, 3, 4, 4, FENCE, BRICK, false);
                if *chest && sbb.contains(b.wx(3, 3), b.wy(2), b.wz(3, 3)) {
                    *chest = false;
                    let n = 2 + r.next_int_n(4);
                    b.chest(w, sbb, r, 3, 2, 3, &loot_list(&LOOT), n);
                }
                fill(w, 0, 6, 0, 4, 6, 4, BRICK);
                floor5(b, w, sbb);
            }
            Kind::Corridor => {
                fill(w, 0, 0, 0, 4, 1, 4, BRICK);
                fill(w, 0, 2, 0, 4, 5, 4, air);
                fill(w, 0, 2, 0, 0, 5, 4, BRICK);
                fill(w, 4, 2, 0, 4, 5, 4, BRICK);
                fill(w, 0, 3, 1, 0, 4, 1, FENCE);
                fill(w, 0, 3, 3, 0, 4, 3, FENCE);
                fill(w, 4, 3, 1, 4, 4, 1, FENCE);
                fill(w, 4, 3, 3, 4, 4, 3, FENCE);
                fill(w, 0, 6, 0, 4, 6, 4, BRICK);
                floor5(b, w, sbb);
            }
            Kind::RightTurn { chest } => {
                fill(w, 0, 0, 0, 4, 1, 4, BRICK);
                fill(w, 0, 2, 0, 4, 5, 4, air);
                fill(w, 0, 2, 0, 0, 5, 4, BRICK);
                fill(w, 0, 3, 1, 0, 4, 1, FENCE);
                fill(w, 0, 3, 3, 0, 4, 3, FENCE);
                fill(w, 4, 2, 0, 4, 5, 0, BRICK);
                fill(w, 1, 2, 4, 4, 5, 4, BRICK);
                b.fill(w, sbb, 1, 3, 4, 1, 4, 4, FENCE, BRICK, false);
                b.fill(w, sbb, 3, 3, 4, 3, 4, 4, FENCE, BRICK, false);
                if *chest && sbb.contains(b.wx(1, 3), b.wy(2), b.wz(1, 3)) {
                    *chest = false;
                    let n = 2 + r.next_int_n(4);
                    b.chest(w, sbb, r, 1, 2, 3, &loot_list(&LOOT), n);
                }
                fill(w, 0, 6, 0, 4, 6, 4, BRICK);
                floor5(b, w, sbb);
            }
            Kind::Throne { mob } => {
                fill(w, 0, 2, 0, 6, 7, 7, air);
                fill(w, 1, 0, 0, 5, 1, 7, BRICK);
                fill(w, 1, 2, 1, 5, 2, 7, BRICK);
                fill(w, 1, 3, 2, 5, 3, 7, BRICK);
                fill(w, 1, 4, 3, 5, 4, 7, BRICK);
                fill(w, 1, 2, 0, 1, 4, 2, BRICK);
                fill(w, 5, 2, 0, 5, 4, 2, BRICK);
                fill(w, 1, 5, 2, 1, 5, 3, BRICK);
                fill(w, 5, 5, 2, 5, 5, 3, BRICK);
                fill(w, 0, 5, 3, 0, 5, 8, BRICK);
                fill(w, 6, 5, 3, 6, 5, 8, BRICK);
                fill(w, 1, 5, 8, 5, 5, 8, BRICK);
                b.set(w, FENCE, 1, 6, 3, sbb);
                b.set(w, FENCE, 5, 6, 3, sbb);
                fill(w, 0, 6, 3, 0, 6, 8, FENCE);
                fill(w, 6, 6, 3, 6, 6, 8, FENCE);
                fill(w, 1, 6, 8, 5, 7, 8, FENCE);
                fill(w, 2, 8, 8, 4, 8, 8, FENCE);
                if !*mob {
                    let (px, py, pz) = (b.wx(3, 5), b.wy(5), b.wz(3, 5));
                    if sbb.contains(px, py, pz) {
                        *mob = true;
                        w.set_block(px, py, pz, st(MOB_SPAWNER, 0));
                        w.set_tile(px, py, pz, Tile::Spawner("Blaze"));
                    }
                }
                for x in 0..=6 {
                    for z in 0..=6 {
                        b.fill_down(w, BRICK, x, -1, z, sbb);
                    }
                }
            }
            Kind::RoomCrossing => {
                fill(w, 0, 0, 0, 6, 1, 6, BRICK);
                fill(w, 0, 2, 0, 6, 7, 6, air);
                fill(w, 0, 2, 0, 1, 6, 0, BRICK);
                fill(w, 0, 2, 6, 1, 6, 6, BRICK);
                fill(w, 5, 2, 0, 6, 6, 0, BRICK);
                fill(w, 5, 2, 6, 6, 6, 6, BRICK);
                fill(w, 0, 2, 0, 0, 6, 1, BRICK);
                fill(w, 0, 2, 5, 0, 6, 6, BRICK);
                fill(w, 6, 2, 0, 6, 6, 1, BRICK);
                fill(w, 6, 2, 5, 6, 6, 6, BRICK);
                fill(w, 2, 6, 0, 4, 6, 0, BRICK);
                fill(w, 2, 5, 0, 4, 5, 0, FENCE);
                fill(w, 2, 6, 6, 4, 6, 6, BRICK);
                fill(w, 2, 5, 6, 4, 5, 6, FENCE);
                fill(w, 0, 6, 2, 0, 6, 4, BRICK);
                fill(w, 0, 5, 2, 0, 5, 4, FENCE);
                fill(w, 6, 6, 2, 6, 6, 4, BRICK);
                fill(w, 6, 5, 2, 6, 5, 4, FENCE);
                for x in 0..=6 {
                    for z in 0..=6 {
                        b.fill_down(w, BRICK, x, -1, z, sbb);
                    }
                }
            }
            Kind::Stairs => {
                fill(w, 0, 0, 0, 6, 1, 6, BRICK);
                fill(w, 0, 2, 0, 6, 10, 6, air);
                fill(w, 0, 2, 0, 1, 8, 0, BRICK);
                fill(w, 5, 2, 0, 6, 8, 0, BRICK);
                fill(w, 0, 2, 1, 0, 8, 6, BRICK);
                fill(w, 6, 2, 1, 6, 8, 6, BRICK);
                fill(w, 1, 2, 6, 5, 8, 6, BRICK);
                fill(w, 0, 3, 2, 0, 5, 4, FENCE);
                fill(w, 6, 3, 2, 6, 5, 2, FENCE);
                fill(w, 6, 3, 4, 6, 5, 4, FENCE);
                b.set(w, BRICK, 5, 2, 5, sbb);
                fill(w, 4, 2, 5, 4, 3, 5, BRICK);
                fill(w, 3, 2, 5, 3, 4, 5, BRICK);
                fill(w, 2, 2, 5, 2, 5, 5, BRICK);
                fill(w, 1, 2, 5, 1, 6, 5, BRICK);
                fill(w, 1, 7, 1, 5, 7, 4, BRICK);
                fill(w, 6, 8, 2, 6, 8, 4, air);
                fill(w, 2, 6, 0, 4, 8, 0, BRICK);
                fill(w, 2, 5, 0, 4, 5, 0, FENCE);
                for x in 0..=6 {
                    for z in 0..=6 {
                        b.fill_down(w, BRICK, x, -1, z, sbb);
                    }
                }
            }
        }
        true
    }
}

/// 5×5 복도 바닥 기둥 (g·h·i·j 공통 꼬리)
fn floor5<W: WorldAccess>(b: &Base, w: &mut W, sbb: &BB) {
    for x in 0..=4 {
        for z in 0..=4 {
            b.fill_down(w, BRICK, x, -1, z, sbb);
        }
    }
}

#[derive(Default)]
pub struct MapGen {
    pub starts: JavaMap<Start<P>>,
}

impl MapGen {
    /// aqq.a(adm, x, z, …) recursiveGenerate + aqi.a(int,int) canSpawnStructureAtCoords
    pub fn recursive(&mut self, r: &mut R, seed: i64, i: i32, j: i32) {
        let k = chunk_key(i, j);
        if self.starts.contains(k) {
            return;
        }
        r.next_int();
        let (a, b) = (i >> 4, j >> 4);
        r.set_seed((a ^ (b << 4)) as i64 ^ seed);
        r.next_int();
        if r.next_int_n(3) != 0 {
            return;
        }
        if i != (a << 4) + 4 + r.next_int_n(8) {
            return;
        }
        if j != (b << 4) + 4 + r.next_int_n(8) {
            return;
        }
        let s = start(r, i, j);
        self.starts.insert(k, s);
    }

    /// aqq.a(adm, Random, adg) generateStructure
    pub fn generate<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, cx: i32, cz: i32) -> bool {
        let sbb = chunk_box(cx, cz);
        let mut any = false;
        for i in self.starts.order() {
            let s = self.starts.get_mut_at(i);
            if s.valid && s.bb.intersects_xz(sbb.x0, sbb.z0, sbb.x1, sbb.z1) {
                s.pieces.retain_mut(|p| !p.b.bb.intersects(&sbb) || p.add_parts(w, r, &sbb));
                any = true;
            }
        }
        any
    }

    /// aqi.b(cj) / aqq.a(adm, cj) — 그 자리가 요새 조각 안인가 (몹 스폰 표 고르기)
    pub fn inside_piece(&self, x: i32, y: i32, z: i32) -> bool {
        for i in 0..self.starts.len() {
            let s = self.starts.get_at(i);
            if s.valid && s.bb.contains(x, y, z) && s.pieces.iter().any(|p| p.b.bb.contains(x, y, z)) {
                return true;
            }
        }
        false
    }
    /// aqq.b(cj) — 요새 전체 상자 안인가
    pub fn inside_bounds(&self, x: i32, y: i32, z: i32) -> bool {
        (0..self.starts.len()).any(|i| {
            let s = self.starts.get_at(i);
            s.valid && s.bb.contains(x, y, z)
        })
    }
}

/// 네더 생성기가 들고 있는 요새 상태 (aqi). 지형용·장식용 생성기가 같은 시작점 맵을 나눠 쓴다 ([`Fortress::share`])
pub struct Fortress {
    pub seed: i64,
    pub mg: std::sync::Arc<std::sync::Mutex<MapGen>>,
    /// 장식 중(맵 잠김) 들어온 provide — 다음에 처리
    pending: std::sync::Arc<std::sync::Mutex<Vec<(i32, i32)>>>,
}

impl Fortress {
    pub fn new(seed: i64) -> Fortress {
        Fortress { seed, mg: Default::default(), pending: Default::default() }
    }
    pub fn share(&mut self, o: &Fortress) {
        self.mg = o.mg.clone();
        self.pending = o.pending.clone();
    }
    fn drain(&self, g: &mut MapGen) {
        let seed = self.seed;
        let pend: Vec<_> = std::mem::take(&mut *self.pending.lock().unwrap());
        for (cx, cz) in pend {
            map_gen_base(seed, cx, cz, &mut |r, i, j| g.recursive(r, seed, i, j));
        }
    }
    /// provideChunk 의 this.B.a(…) — MapGenBase 반경 8
    pub fn provide(&mut self, cx: i32, cz: i32) {
        let seed = self.seed;
        match self.mg.try_lock() {
            Ok(mut g) => {
                self.drain(&mut g);
                map_gen_base(seed, cx, cz, &mut |r, i, j| g.recursive(r, seed, i, j));
            }
            Err(_) => self.pending.lock().unwrap().push((cx, cz)),
        }
    }
    /// populate 의 this.B.a(h, j, chunk) — 블록 갱신 규칙(용암 우물의 forceBlockUpdateTick)은 GenWorld 로
    pub fn populate<W: WorldAccess>(&mut self, p: &mut crate::nether::Pop<W>, cx: i32, cz: i32) {
        p.sync();
        let mut r = std::mem::replace(&mut p.r, R::new(0));
        {
            let mut mg = self.mg.lock().unwrap();
            self.drain(&mut mg);
            let mut g = crate::genworld::GenWorld::new(&mut *p);
            mg.generate(&mut g, &mut r, cx, cz);
        }
        p.r = r;
    }
    /// 그 자리가 요새 조각 안인가 (aqi.b(cj) — 몹 스폰 표)
    pub fn inside_piece(&self, x: i32, y: i32, z: i32) -> bool {
        self.mg.lock().map(|g| g.inside_piece(x, y, z)).unwrap_or(false)
    }
    pub fn inside_bounds(&self, x: i32, y: i32, z: i32) -> bool {
        self.mg.lock().map(|g| g.inside_bounds(x, y, z)).unwrap_or(false)
    }
}
