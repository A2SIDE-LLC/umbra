//! 1.16.5 네더 요새 — 정품 cke NetherFortressFeature ($a 시작) · cri NetherBridgePieces.
//!
//! 조각 (cri.x): a 다리 교차로 · b 끝 · c 곧은 다리 · d 복도 계단 · e T 발코니 · f 용암 우물 방 · g 작은 교차 복도 ·
//! h 왼쪽 꺾임 · i 복도 · j 오른쪽 꺾임 · k 네더 사마귀 방 · l 블레이즈 스포너 대 · o 방 교차로 · p 계단 방 · q 시작(a 를 이음).
//! 1.8 aqj 와 상자·차례는 같고, 울타리 이음·계단 방향을 블록 상태로 직접 적는다 (울타리는 postprocessing 으로 다시 잇는다).
//!
//! 정품과 다른 점 (미확인): 용암 우물 방 용암의 액체 틱 예약 없음, 블레이즈 스포너는 블록 엔티티 기록만.

use super::piece::{collides, Base, Bb, Dir, Piece, StartRec};
use super::states::{self, S};
use super::{Ctx, Tile, R};

const LOOT: &str = "minecraft:chests/nether_bridge";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum T {
    Straight,
    Crossing,
    RoomCrossing,
    StairsRoom,
    Throne,
    LavaRoom,
    Corridor,
    SmallCrossing,
    RightTurn,
    LeftTurn,
    CorridorStairs,
    TBalcony,
    WartRoom,
    End,
}

#[derive(Clone, Debug)]
pub enum Kind {
    Plain(T),
    /// cri.b — 끝 모양 씨앗 (random.nextInt())
    End { seed: i32 },
    /// cri.h / cri.j — 상자 놓을 차례
    Turn { left: bool, chest: bool },
    /// cri.l — 스포너 놓음
    Throne { placed: bool },
}

#[derive(Clone, Debug)]
pub struct FPiece {
    pub base: Base,
    pub kind: Kind,
}

/// cri.n PieceWeight
#[derive(Clone, Copy, Debug)]
struct W {
    t: T,
    weight: i32,
    placed: i32,
    max: i32,
    repeat: bool,
}

impl W {
    const fn new(t: T, weight: i32, max: i32, repeat: bool) -> W {
        W { t, weight, placed: 0, max, repeat }
    }
    /// n.a(int) / n.a()
    fn ok(&self) -> bool {
        self.max == 0 || self.placed < self.max
    }
}

/// cri.a 다리 쪽
const BRIDGE: [W; 6] = [
    W::new(T::Straight, 30, 0, true),
    W::new(T::Crossing, 10, 4, false),
    W::new(T::RoomCrossing, 10, 4, false),
    W::new(T::StairsRoom, 10, 3, false),
    W::new(T::Throne, 5, 2, false),
    W::new(T::LavaRoom, 5, 1, false),
];
/// cri.b 성 쪽
const CASTLE: [W; 7] = [
    W::new(T::Corridor, 25, 0, true),
    W::new(T::SmallCrossing, 15, 5, false),
    W::new(T::RightTurn, 5, 10, false),
    W::new(T::LeftTurn, 5, 10, false),
    W::new(T::CorridorStairs, 10, 3, true),
    W::new(T::TBalcony, 7, 2, false),
    W::new(T::WartRoom, 5, 2, false),
];

fn fence(sides: &[&str]) -> S {
    let mut s = states::st("nether_brick_fence");
    for d in sides {
        s = states::with_b(s, d, true);
    }
    s
}
fn stairs(f: &str) -> S {
    states::with(states::st("nether_brick_stairs"), "facing", f)
}

impl FPiece {
    pub fn shift(&mut self, dx: i32, dy: i32, dz: i32) {
        self.base.bb.shift(dx, dy, dz);
    }
    pub fn ty(&self) -> T {
        match &self.kind {
            Kind::Plain(t) => *t,
            Kind::End { .. } => T::End,
            Kind::Turn { left: true, .. } => T::LeftTurn,
            Kind::Turn { left: false, .. } => T::RightTurn,
            Kind::Throne { .. } => T::Throne,
        }
    }
    /// cru.a(bsr,bsn,cfy,Random,cra,brd,fx) postProcess
    pub fn place(&mut self, c: &mut Ctx, r: &mut R, cbb: &Bb) -> bool {
        let b = self.base.clone();
        match &mut self.kind {
            Kind::End { seed } => end(&b, c, cbb, *seed),
            Kind::Turn { left: true, chest } => left_turn(&b, c, r, cbb, chest),
            Kind::Turn { left: false, chest } => right_turn(&b, c, r, cbb, chest),
            Kind::Throne { placed } => throne(&b, c, cbb, placed),
            Kind::Plain(t) => match t {
                T::Straight => straight(&b, c, cbb),
                T::Crossing => crossing(&b, c, cbb),
                T::RoomCrossing => room_crossing(&b, c, cbb),
                T::StairsRoom => stairs_room(&b, c, cbb),
                T::LavaRoom => lava_room(&b, c, cbb),
                T::Corridor => corridor(&b, c, cbb),
                T::SmallCrossing => small_crossing(&b, c, cbb),
                T::CorridorStairs => corridor_stairs(&b, c, cbb),
                T::TBalcony => t_balcony(&b, c, cbb),
                T::WartRoom => wart_room(&b, c, cbb),
                _ => {}
            },
        }
        true
    }
}

struct Gen<'a> {
    list: Vec<FPiece>,
    r: &'a mut R,
    /// q.b / q.c — 시작이 가진 가중치 목록
    bridge: Vec<W>,
    castle: Vec<W>,
    /// q.a 마지막으로 놓은 종류
    last: Option<T>,
    /// q.d 자식 붙일 차례 (list 색인)
    pending: Vec<usize>,
    /// 시작 상자 x0·z0
    sx: i32,
    sz: i32,
}

impl Gen<'_> {
    fn bbs(&self) -> Vec<Bb> {
        self.list.iter().map(|p| p.base.bb).collect()
    }
    /// cri.b(n, List, Random, x, y, z, gc, depth) — 종류별 상자·만들기 (m.a(cra) = y0 > 10 · 겹치지 않음)
    #[allow(clippy::too_many_arguments)]
    fn make(&mut self, t: T, x: i32, y: i32, z: i32, d: Dir, depth: i32) -> Option<FPiece> {
        let (ox, oy, oz, w, h, dd) = match t {
            T::Straight => (-1, -3, 0, 5, 10, 19),
            T::Crossing => (-8, -3, 0, 19, 10, 19),
            T::RoomCrossing => (-2, 0, 0, 7, 9, 7),
            T::StairsRoom => (-2, 0, 0, 7, 11, 7),
            T::Throne => (-2, 0, 0, 7, 8, 9),
            T::LavaRoom | T::WartRoom => (-5, -3, 0, 13, 14, 13),
            T::Corridor | T::SmallCrossing | T::RightTurn | T::LeftTurn => (-1, 0, 0, 5, 7, 5),
            T::CorridorStairs => (-1, -7, 0, 5, 14, 10),
            T::TBalcony => (-3, 0, 0, 9, 7, 9),
            T::End => (-1, -3, 0, 5, 10, 8),
        };
        let bb = Bb::orient(x, y, z, ox, oy, oz, w, h, dd, d);
        if bb.y0 <= 10 || collides(&self.bbs(), &bb) {
            return None;
        }
        let kind = match t {
            T::End => Kind::End { seed: self.r.next_i32() },
            T::LeftTurn => Kind::Turn { left: true, chest: self.r.next_int(3) == 0 },
            T::RightTurn => Kind::Turn { left: false, chest: self.r.next_int(3) == 0 },
            T::Throne => Kind::Throne { placed: false },
            _ => Kind::Plain(t),
        };
        Some(FPiece { base: Base::new(depth, bb, Some(d)), kind })
    }

    /// cri.m.a(List<n>) — 아직 다 안 찬 것이 있으면 무게 합, 없으면 -1
    fn total(l: &[W]) -> i32 {
        let mut any = false;
        let mut n = 0;
        for w in l {
            if w.max > 0 && w.placed < w.max {
                any = true;
            }
            n += w.weight;
        }
        if any {
            n
        } else {
            -1
        }
    }

    /// cri.m.a(q, List<n>, List<cru>, Random, x, y, z, gc, depth) — 무게로 고르기 (5번), 못 고르면 끝 조각
    #[allow(clippy::too_many_arguments)]
    fn choose(&mut self, castle: bool, x: i32, y: i32, z: i32, d: Dir, depth: i32) -> Option<FPiece> {
        let total = Self::total(if castle { &self.castle } else { &self.bridge });
        let go = total > 0 && depth <= 30;
        let mut tries = 0;
        'outer: while tries < 5 && go {
            tries += 1;
            let mut n8 = self.r.next_int(total);
            let len = if castle { self.castle.len() } else { self.bridge.len() };
            let mut i = 0;
            while i < len {
                let w = if castle { self.castle[i] } else { self.bridge[i] };
                i += 1;
                n8 -= w.weight;
                if n8 >= 0 {
                    continue;
                }
                if !w.ok() || (self.last == Some(w.t) && !w.repeat) {
                    continue 'outer;
                }
                let Some(p) = self.make(w.t, x, y, z, d, depth) else { continue };
                let l = if castle { &mut self.castle } else { &mut self.bridge };
                let wi = i - 1;
                l[wi].placed += 1;
                self.last = Some(w.t);
                if !l[wi].ok() {
                    l.remove(wi);
                }
                return Some(p);
            }
        }
        self.make(T::End, x, y, z, d, depth)
    }

    /// cri.m.a(q, List<cru>, Random, x, y, z, gc, depth, castle) — 시작에서 112 넘게 멀면 끝 조각
    #[allow(clippy::too_many_arguments)]
    fn next(&mut self, x: i32, y: i32, z: i32, d: Dir, depth: i32, castle: bool) {
        if (x - self.sx).abs() > 112 || (z - self.sz).abs() > 112 {
            // 끝 조각은 목록에 넣지 않는다 (정품: 돌려준 값을 버림)
            let _ = self.make(T::End, x, y, z, d, depth);
            return;
        }
        if let Some(p) = self.choose(castle, x, y, z, d, depth + 1) {
            self.list.push(p);
            self.pending.push(self.list.len() - 1);
        }
    }
    /// m.a(q, List, Random, n2, n3, castle) 앞으로
    fn fwd(&mut self, me: usize, n2: i32, n3: i32, castle: bool) {
        let b = &self.list[me].base;
        let (n, dep) = (b.bb, b.depth);
        match b.dir {
            Some(Dir::North) => self.next(n.x0 + n2, n.y0 + n3, n.z0 - 1, Dir::North, dep, castle),
            Some(Dir::South) => self.next(n.x0 + n2, n.y0 + n3, n.z1 + 1, Dir::South, dep, castle),
            Some(Dir::West) => self.next(n.x0 - 1, n.y0 + n3, n.z0 + n2, Dir::West, dep, castle),
            Some(Dir::East) => self.next(n.x1 + 1, n.y0 + n3, n.z0 + n2, Dir::East, dep, castle),
            None => {}
        }
    }
    /// m.b(…) 왼쪽
    fn left(&mut self, me: usize, n2: i32, n3: i32, castle: bool) {
        let b = &self.list[me].base;
        let (n, dep) = (b.bb, b.depth);
        match b.dir {
            Some(Dir::North) | Some(Dir::South) => self.next(n.x0 - 1, n.y0 + n2, n.z0 + n3, Dir::West, dep, castle),
            Some(Dir::West) | Some(Dir::East) => self.next(n.x0 + n3, n.y0 + n2, n.z0 - 1, Dir::North, dep, castle),
            None => {}
        }
    }
    /// m.c(…) 오른쪽
    fn right(&mut self, me: usize, n2: i32, n3: i32, castle: bool) {
        let b = &self.list[me].base;
        let (n, dep) = (b.bb, b.depth);
        match b.dir {
            Some(Dir::North) | Some(Dir::South) => self.next(n.x1 + 1, n.y0 + n2, n.z0 + n3, Dir::East, dep, castle),
            Some(Dir::West) | Some(Dir::East) => self.next(n.x0 + n3, n.y0 + n2, n.z1 + 1, Dir::South, dep, castle),
            None => {}
        }
    }

    /// cru.a(cru, List, Random) addChildren
    fn children(&mut self, me: usize) {
        match self.list[me].ty() {
            T::TBalcony => {
                let d = self.list[me].base.dir;
                let n2 = if matches!(d, Some(Dir::West) | Some(Dir::North)) { 5 } else { 1 };
                let a = self.r.next_int(8) > 0;
                self.left(me, 0, n2, a);
                let b = self.r.next_int(8) > 0;
                self.right(me, 0, n2, b);
            }
            T::CorridorStairs | T::Corridor => self.fwd(me, 1, 0, true),
            T::LeftTurn => self.left(me, 0, 1, true),
            T::RightTurn => self.right(me, 0, 1, true),
            T::SmallCrossing => {
                self.fwd(me, 1, 0, true);
                self.left(me, 0, 1, true);
                self.right(me, 0, 1, true);
            }
            T::WartRoom => {
                self.fwd(me, 5, 3, true);
                self.fwd(me, 5, 11, true);
            }
            T::LavaRoom => self.fwd(me, 5, 3, true),
            T::StairsRoom => self.right(me, 6, 2, false),
            T::RoomCrossing => {
                self.fwd(me, 2, 0, false);
                self.left(me, 0, 2, false);
                self.right(me, 0, 2, false);
            }
            T::Crossing => {
                self.fwd(me, 8, 3, false);
                self.left(me, 3, 8, false);
                self.right(me, 3, 8, false);
            }
            T::Straight => self.fwd(me, 1, 3, false),
            T::Throne | T::End => {}
        }
    }
}

/// cke.a.a(gn,cfy,csw,int,int,bsv,cmh) generatePieces
pub fn generate(s: &mut StartRec, r: &mut R) {
    let (x, z) = ((s.cx << 4) + 2, (s.cz << 4) + 2);
    // cri.q(Random, x, z) → cri.a(Random, x, z): 방향 = 아무 가로, 상자 (x,64,z)~(x+18,73,z+18)
    let d = Dir::random(r);
    let q = FPiece { base: Base::new(0, Bb::new(x, 64, z, x + 18, 73, z + 18), Some(d)), kind: Kind::Plain(T::Crossing) };
    let mut g = Gen { list: vec![q], r, bridge: BRIDGE.to_vec(), castle: CASTLE.to_vec(), last: None, pending: Vec::new(), sx: x, sz: z };
    g.children(0);
    while !g.pending.is_empty() {
        let i = g.r.next_int(g.pending.len() as i32) as usize;
        let me = g.pending.remove(i);
        g.children(me);
    }
    let Gen { list, r, .. } = g;
    s.pieces = list.into_iter().map(Piece::Fort).collect();
    s.calc_bb();
    s.move_inside(r, 48, 70);
}

// ───────── 조각별 그리기 (cri.?.a(bsr,…) postProcess) ─────────

/// cri.e
fn t_balcony(b: &Base, c: &mut Ctx, cbb: &Bb) {
    let ceh2 = fence(&["north", "south"]);
    let ceh3 = fence(&["west", "east"]);
    b.gen_box(c, cbb, 0, 0, 0, 8, 1, 8, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 0, 8, 5, 8, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 0, 6, 0, 8, 6, 5, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 0, 2, 5, 0, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 6, 2, 0, 8, 5, 0, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 3, 0, 1, 4, 0, ceh3, ceh3, false);
    b.gen_box(c, cbb, 7, 3, 0, 7, 4, 0, ceh3, ceh3, false);
    b.gen_box(c, cbb, 0, 2, 4, 8, 2, 8, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 1, 4, 2, 2, 4, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 6, 1, 4, 7, 2, 4, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 1, 3, 8, 7, 3, 8, ceh3, ceh3, false);
    b.put(c, fence(&["east", "south"]), 0, 3, 8, cbb);
    b.put(c, fence(&["west", "south"]), 8, 3, 8, cbb);
    b.gen_box(c, cbb, 0, 3, 6, 0, 3, 7, ceh2, ceh2, false);
    b.gen_box(c, cbb, 8, 3, 6, 8, 3, 7, ceh2, ceh2, false);
    b.gen_box(c, cbb, 0, 3, 4, 0, 5, 5, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 8, 3, 4, 8, 5, 5, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 3, 5, 2, 5, 5, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 6, 3, 5, 7, 5, 5, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 4, 5, 1, 5, 5, ceh3, ceh3, false);
    b.gen_box(c, cbb, 7, 4, 5, 7, 5, 5, ceh3, ceh3, false);
    for i2 in 0..=5 {
        for i3 in 0..=8 {
            b.fill_down(c, states::st("nether_bricks"), i3, -1, i2, cbb);
        }
    }
}

/// cri.d
fn corridor_stairs(b: &Base, c: &mut Ctx, cbb: &Bb) {
    let ceh2 = stairs("south");
    let ceh3 = fence(&["north", "south"]);
    for i2 in 0..=9 {
        let n2 = 1.max(7 - i2);
        let n3 = (n2 + 5).max(14 - i2).min(13);
        let n4 = i2;
        b.gen_box(c, cbb, 0, 0, n4, 4, n2, n4, states::st("nether_bricks"), states::st("nether_bricks"), false);
        b.gen_box(c, cbb, 1, n2 + 1, n4, 3, n3 - 1, n4, states::st("air"), states::st("air"), false);
        if i2 <= 6 {
            b.put(c, ceh2, 1, n2 + 1, n4, cbb);
            b.put(c, ceh2, 2, n2 + 1, n4, cbb);
            b.put(c, ceh2, 3, n2 + 1, n4, cbb);
        }
        b.gen_box(c, cbb, 0, n3, n4, 4, n3, n4, states::st("nether_bricks"), states::st("nether_bricks"), false);
        b.gen_box(c, cbb, 0, n2 + 1, n4, 0, n3 - 1, n4, states::st("nether_bricks"), states::st("nether_bricks"), false);
        b.gen_box(c, cbb, 4, n2 + 1, n4, 4, n3 - 1, n4, states::st("nether_bricks"), states::st("nether_bricks"), false);
        if (i2 & 1) == 0 {
            b.gen_box(c, cbb, 0, n2 + 2, n4, 0, n2 + 3, n4, ceh3, ceh3, false);
            b.gen_box(c, cbb, 4, n2 + 2, n4, 4, n2 + 3, n4, ceh3, ceh3, false);
        }
        for i3 in 0..=4 {
            b.fill_down(c, states::st("nether_bricks"), i3, -1, n4, cbb);
        }
    }
}

/// cri.h
fn left_turn(b: &Base, c: &mut Ctx, r: &mut R, cbb: &Bb, chest: &mut bool) {
    b.gen_box(c, cbb, 0, 0, 0, 4, 1, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 0, 4, 5, 4, states::st("air"), states::st("air"), false);
    let ceh2 = fence(&["west", "east"]);
    let ceh3 = fence(&["north", "south"]);
    b.gen_box(c, cbb, 4, 2, 0, 4, 5, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 4, 3, 1, 4, 4, 1, ceh3, ceh3, false);
    b.gen_box(c, cbb, 4, 3, 3, 4, 4, 3, ceh3, ceh3, false);
    b.gen_box(c, cbb, 0, 2, 0, 0, 5, 0, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 4, 3, 5, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 3, 4, 1, 4, 4, ceh2, ceh2, false);
    b.gen_box(c, cbb, 3, 3, 4, 3, 4, 4, ceh2, ceh2, false);
    if *chest && cbb.has(b.wx(3, 3), b.wy(2), b.wz(3, 3)) {
        *chest = false;
        b.chest(c, cbb, r, 3, 2, 3, LOOT, None);
    }
    b.gen_box(c, cbb, 0, 6, 0, 4, 6, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    for i2 in 0..=4 {
        for i3 in 0..=4 {
            b.fill_down(c, states::st("nether_bricks"), i2, -1, i3, cbb);
        }
    }
}

/// cri.j
fn right_turn(b: &Base, c: &mut Ctx, r: &mut R, cbb: &Bb, chest: &mut bool) {
    b.gen_box(c, cbb, 0, 0, 0, 4, 1, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 0, 4, 5, 4, states::st("air"), states::st("air"), false);
    let ceh2 = fence(&["west", "east"]);
    let ceh3 = fence(&["north", "south"]);
    b.gen_box(c, cbb, 0, 2, 0, 0, 5, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 3, 1, 0, 4, 1, ceh3, ceh3, false);
    b.gen_box(c, cbb, 0, 3, 3, 0, 4, 3, ceh3, ceh3, false);
    b.gen_box(c, cbb, 4, 2, 0, 4, 5, 0, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 2, 4, 4, 5, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 3, 4, 1, 4, 4, ceh2, ceh2, false);
    b.gen_box(c, cbb, 3, 3, 4, 3, 4, 4, ceh2, ceh2, false);
    if *chest && cbb.has(b.wx(1, 3), b.wy(2), b.wz(1, 3)) {
        *chest = false;
        b.chest(c, cbb, r, 1, 2, 3, LOOT, None);
    }
    b.gen_box(c, cbb, 0, 6, 0, 4, 6, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    for i2 in 0..=4 {
        for i3 in 0..=4 {
            b.fill_down(c, states::st("nether_bricks"), i2, -1, i3, cbb);
        }
    }
}

/// cri.g
fn small_crossing(b: &Base, c: &mut Ctx, cbb: &Bb) {
    b.gen_box(c, cbb, 0, 0, 0, 4, 1, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 0, 4, 5, 4, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 0, 2, 0, 0, 5, 0, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 4, 2, 0, 4, 5, 0, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 4, 0, 5, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 4, 2, 4, 4, 5, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 6, 0, 4, 6, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    for i2 in 0..=4 {
        for i3 in 0..=4 {
            b.fill_down(c, states::st("nether_bricks"), i2, -1, i3, cbb);
        }
    }
}

/// cri.i
fn corridor(b: &Base, c: &mut Ctx, cbb: &Bb) {
    b.gen_box(c, cbb, 0, 0, 0, 4, 1, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 0, 4, 5, 4, states::st("air"), states::st("air"), false);
    let ceh2 = fence(&["north", "south"]);
    b.gen_box(c, cbb, 0, 2, 0, 0, 5, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 4, 2, 0, 4, 5, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 3, 1, 0, 4, 1, ceh2, ceh2, false);
    b.gen_box(c, cbb, 0, 3, 3, 0, 4, 3, ceh2, ceh2, false);
    b.gen_box(c, cbb, 4, 3, 1, 4, 4, 1, ceh2, ceh2, false);
    b.gen_box(c, cbb, 4, 3, 3, 4, 4, 3, ceh2, ceh2, false);
    b.gen_box(c, cbb, 0, 6, 0, 4, 6, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    for i2 in 0..=4 {
        for i3 in 0..=4 {
            b.fill_down(c, states::st("nether_bricks"), i2, -1, i3, cbb);
        }
    }
}

/// cri.k
fn wart_room(b: &Base, c: &mut Ctx, cbb: &Bb) {
    b.gen_box(c, cbb, 0, 3, 0, 12, 4, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 5, 0, 12, 13, 12, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 0, 5, 0, 1, 12, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 11, 5, 0, 12, 12, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 2, 5, 11, 4, 12, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 8, 5, 11, 10, 12, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 5, 9, 11, 7, 12, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 2, 5, 0, 4, 12, 1, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 8, 5, 0, 10, 12, 1, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 5, 9, 0, 7, 12, 1, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 2, 11, 2, 10, 12, 10, states::st("nether_bricks"), states::st("nether_bricks"), false);
    let ceh2 = fence(&["west", "east"]);
    let ceh3 = fence(&["north", "south"]);
    let ceh4 = states::with_b(ceh3, "west", true);
    let ceh5 = states::with_b(ceh3, "east", true);
    for n5 in (1..=11).step_by(2) {
        b.gen_box(c, cbb, n5, 10, 0, n5, 11, 0, ceh2, ceh2, false);
        b.gen_box(c, cbb, n5, 10, 12, n5, 11, 12, ceh2, ceh2, false);
        b.gen_box(c, cbb, 0, 10, n5, 0, 11, n5, ceh3, ceh3, false);
        b.gen_box(c, cbb, 12, 10, n5, 12, 11, n5, ceh3, ceh3, false);
        b.put(c, states::st("nether_bricks"), n5, 13, 0, cbb);
        b.put(c, states::st("nether_bricks"), n5, 13, 12, cbb);
        b.put(c, states::st("nether_bricks"), 0, 13, n5, cbb);
        b.put(c, states::st("nether_bricks"), 12, 13, n5, cbb);
        if n5 == 11 { continue; }
        b.put(c, ceh2, n5 + 1, 13, 0, cbb);
        b.put(c, ceh2, n5 + 1, 13, 12, cbb);
        b.put(c, ceh3, 0, 13, n5 + 1, cbb);
        b.put(c, ceh3, 12, 13, n5 + 1, cbb);
    }
    b.put(c, fence(&["north", "east"]), 0, 13, 0, cbb);
    b.put(c, fence(&["south", "east"]), 0, 13, 12, cbb);
    b.put(c, fence(&["south", "west"]), 12, 13, 12, cbb);
    b.put(c, fence(&["north", "west"]), 12, 13, 0, cbb);
    for n5 in (3..=9).step_by(2) {
        b.gen_box(c, cbb, 1, 7, n5, 1, 8, n5, ceh4, ceh4, false);
        b.gen_box(c, cbb, 11, 7, n5, 11, 8, n5, ceh5, ceh5, false);
    }
    let ceh6 = stairs("north");
    for n4 in 0..=6 {
        let n6 = n4 + 4;
        for n3 in 5..=7 {
            b.put(c, ceh6, n3, 5 + n4, n6, cbb);
        }
        if n6 >= 5 && n6 <= 8 {
            b.gen_box(c, cbb, 5, 5, n6, 7, n4 + 4, n6, states::st("nether_bricks"), states::st("nether_bricks"), false);
        } else if n6 >= 9 && n6 <= 10 {
            b.gen_box(c, cbb, 5, 8, n6, 7, n4 + 4, n6, states::st("nether_bricks"), states::st("nether_bricks"), false);
        }
        if n4 < 1 { continue; }
        b.gen_box(c, cbb, 5, 6 + n4, n6, 7, 9 + n4, n6, states::st("air"), states::st("air"), false);
    }
    for n4 in 5..=7 {
        b.put(c, ceh6, n4, 12, 11, cbb);
    }
    b.gen_box(c, cbb, 5, 6, 7, 5, 7, 7, ceh5, ceh5, false);
    b.gen_box(c, cbb, 7, 6, 7, 7, 7, 7, ceh4, ceh4, false);
    b.gen_box(c, cbb, 5, 13, 12, 7, 13, 12, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 2, 5, 2, 3, 5, 3, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 2, 5, 9, 3, 5, 10, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 2, 5, 4, 2, 5, 8, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 9, 5, 2, 10, 5, 3, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 9, 5, 9, 10, 5, 10, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 10, 5, 4, 10, 5, 8, states::st("nether_bricks"), states::st("nether_bricks"), false);
    let ceh7 = states::with(ceh6, "facing", "east");
    let ceh8 = states::with(ceh6, "facing", "west");
    b.put(c, ceh8, 4, 5, 2, cbb);
    b.put(c, ceh8, 4, 5, 3, cbb);
    b.put(c, ceh8, 4, 5, 9, cbb);
    b.put(c, ceh8, 4, 5, 10, cbb);
    b.put(c, ceh7, 8, 5, 2, cbb);
    b.put(c, ceh7, 8, 5, 3, cbb);
    b.put(c, ceh7, 8, 5, 9, cbb);
    b.put(c, ceh7, 8, 5, 10, cbb);
    b.gen_box(c, cbb, 3, 4, 4, 4, 4, 8, states::st("soul_sand"), states::st("soul_sand"), false);
    b.gen_box(c, cbb, 8, 4, 4, 9, 4, 8, states::st("soul_sand"), states::st("soul_sand"), false);
    b.gen_box(c, cbb, 3, 5, 4, 4, 5, 8, states::st("nether_wart"), states::st("nether_wart"), false);
    b.gen_box(c, cbb, 8, 5, 4, 9, 5, 8, states::st("nether_wart"), states::st("nether_wart"), false);
    b.gen_box(c, cbb, 4, 2, 0, 8, 2, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 4, 12, 2, 8, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 4, 0, 0, 8, 1, 3, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 4, 0, 9, 8, 1, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 0, 4, 3, 1, 8, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 9, 0, 4, 12, 1, 8, states::st("nether_bricks"), states::st("nether_bricks"), false);
    for n3 in 4..=8 {
        for n2 in 0..=2 {
            b.fill_down(c, states::st("nether_bricks"), n3, -1, n2, cbb);
            b.fill_down(c, states::st("nether_bricks"), n3, -1, 12 - n2, cbb);
        }
    }
    for n3 in 0..=2 {
        for n2 in 4..=8 {
            b.fill_down(c, states::st("nether_bricks"), n3, -1, n2, cbb);
            b.fill_down(c, states::st("nether_bricks"), 12 - n3, -1, n2, cbb);
        }
    }
}

/// cri.f
fn lava_room(b: &Base, c: &mut Ctx, cbb: &Bb) {
    b.gen_box(c, cbb, 0, 3, 0, 12, 4, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 5, 0, 12, 13, 12, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 0, 5, 0, 1, 12, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 11, 5, 0, 12, 12, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 2, 5, 11, 4, 12, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 8, 5, 11, 10, 12, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 5, 9, 11, 7, 12, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 2, 5, 0, 4, 12, 1, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 8, 5, 0, 10, 12, 1, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 5, 9, 0, 7, 12, 1, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 2, 11, 2, 10, 12, 10, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 5, 8, 0, 7, 8, 0, fence(&[]), fence(&[]), false);
    let ceh2 = fence(&["west", "east"]);
    let ceh3 = fence(&["north", "south"]);
    for n3 in (1..=11).step_by(2) {
        b.gen_box(c, cbb, n3, 10, 0, n3, 11, 0, ceh2, ceh2, false);
        b.gen_box(c, cbb, n3, 10, 12, n3, 11, 12, ceh2, ceh2, false);
        b.gen_box(c, cbb, 0, 10, n3, 0, 11, n3, ceh3, ceh3, false);
        b.gen_box(c, cbb, 12, 10, n3, 12, 11, n3, ceh3, ceh3, false);
        b.put(c, states::st("nether_bricks"), n3, 13, 0, cbb);
        b.put(c, states::st("nether_bricks"), n3, 13, 12, cbb);
        b.put(c, states::st("nether_bricks"), 0, 13, n3, cbb);
        b.put(c, states::st("nether_bricks"), 12, 13, n3, cbb);
        if n3 == 11 { continue; }
        b.put(c, ceh2, n3 + 1, 13, 0, cbb);
        b.put(c, ceh2, n3 + 1, 13, 12, cbb);
        b.put(c, ceh3, 0, 13, n3 + 1, cbb);
        b.put(c, ceh3, 12, 13, n3 + 1, cbb);
    }
    b.put(c, fence(&["north", "east"]), 0, 13, 0, cbb);
    b.put(c, fence(&["south", "east"]), 0, 13, 12, cbb);
    b.put(c, fence(&["south", "west"]), 12, 13, 12, cbb);
    b.put(c, fence(&["north", "west"]), 12, 13, 0, cbb);
    for n3 in (3..=9).step_by(2) {
        b.gen_box(c, cbb, 1, 7, n3, 1, 8, n3, states::with_b(ceh3, "west", true), states::with_b(ceh3, "west", true), false);
        b.gen_box(c, cbb, 11, 7, n3, 11, 8, n3, states::with_b(ceh3, "east", true), states::with_b(ceh3, "east", true), false);
    }
    b.gen_box(c, cbb, 4, 2, 0, 8, 2, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 4, 12, 2, 8, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 4, 0, 0, 8, 1, 3, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 4, 0, 9, 8, 1, 12, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 0, 4, 3, 1, 8, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 9, 0, 4, 12, 1, 8, states::st("nether_bricks"), states::st("nether_bricks"), false);
    for n3 in 4..=8 {
        for n2 in 0..=2 {
            b.fill_down(c, states::st("nether_bricks"), n3, -1, n2, cbb);
            b.fill_down(c, states::st("nether_bricks"), n3, -1, 12 - n2, cbb);
        }
    }
    for n3 in 0..=2 {
        for n2 in 4..=8 {
            b.fill_down(c, states::st("nether_bricks"), n3, -1, n2, cbb);
            b.fill_down(c, states::st("nether_bricks"), 12 - n3, -1, n2, cbb);
        }
    }
    b.gen_box(c, cbb, 5, 5, 5, 7, 5, 7, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 6, 1, 6, 6, 4, 6, states::st("air"), states::st("air"), false);
    b.put(c, states::st("nether_bricks"), 6, 0, 6, cbb);
    b.put(c, states::st("lava"), 6, 5, 6, cbb);
    // bsr2.I().a(자리, 용암, 0) 액체 틱 예약 — 이 생성기에 없음 (미확인)
}

/// cri.l
fn throne(b: &Base, c: &mut Ctx, cbb: &Bb, placed: &mut bool) {
    b.gen_box(c, cbb, 0, 2, 0, 6, 7, 7, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 1, 0, 0, 5, 1, 7, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 2, 1, 5, 2, 7, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 3, 2, 5, 3, 7, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 4, 3, 5, 4, 7, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 2, 0, 1, 4, 2, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 5, 2, 0, 5, 4, 2, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 5, 2, 1, 5, 3, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 5, 5, 2, 5, 5, 3, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 5, 3, 0, 5, 8, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 6, 5, 3, 6, 5, 8, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 5, 8, 5, 5, 8, states::st("nether_bricks"), states::st("nether_bricks"), false);
    let ceh2 = fence(&["west", "east"]);
    let ceh3 = fence(&["north", "south"]);
    b.put(c, fence(&["west"]), 1, 6, 3, cbb);
    b.put(c, fence(&["east"]), 5, 6, 3, cbb);
    b.put(c, fence(&["east", "north"]), 0, 6, 3, cbb);
    b.put(c, fence(&["west", "north"]), 6, 6, 3, cbb);
    b.gen_box(c, cbb, 0, 6, 4, 0, 6, 7, ceh3, ceh3, false);
    b.gen_box(c, cbb, 6, 6, 4, 6, 6, 7, ceh3, ceh3, false);
    b.put(c, fence(&["east", "south"]), 0, 6, 8, cbb);
    b.put(c, fence(&["west", "south"]), 6, 6, 8, cbb);
    b.gen_box(c, cbb, 1, 6, 8, 5, 6, 8, ceh2, ceh2, false);
    b.put(c, fence(&["east"]), 1, 7, 8, cbb);
    b.gen_box(c, cbb, 2, 7, 8, 4, 7, 8, ceh2, ceh2, false);
    b.put(c, fence(&["west"]), 5, 7, 8, cbb);
    b.put(c, fence(&["east"]), 2, 8, 8, cbb);
    b.put(c, ceh2, 3, 8, 8, cbb);
    b.put(c, fence(&["west"]), 4, 8, 8, cbb);
    let p3 = (b.wx(3, 5), b.wy(5), b.wz(3, 5));
    if !*placed && cbb.has(p3.0, p3.1, p3.2) {
        *placed = true;
        c.set(p3.0, p3.1, p3.2, states::st("spawner"));
        c.reg.add_tile(Tile { x: p3.0, y: p3.1, z: p3.2, id: "mob_spawner", loot: None, spawner: Some("minecraft:blaze") });
    }
    for i2 in 0..=6 {
        for i3 in 0..=6 {
            b.fill_down(c, states::st("nether_bricks"), i2, -1, i3, cbb);
        }
    }
}

/// cri.p
fn stairs_room(b: &Base, c: &mut Ctx, cbb: &Bb) {
    b.gen_box(c, cbb, 0, 0, 0, 6, 1, 6, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 0, 6, 10, 6, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 0, 2, 0, 1, 8, 0, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 5, 2, 0, 6, 8, 0, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 1, 0, 8, 6, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 6, 2, 1, 6, 8, 6, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 2, 6, 5, 8, 6, states::st("nether_bricks"), states::st("nether_bricks"), false);
    let ceh2 = fence(&["west", "east"]);
    let ceh3 = fence(&["north", "south"]);
    b.gen_box(c, cbb, 0, 3, 2, 0, 5, 4, ceh3, ceh3, false);
    b.gen_box(c, cbb, 6, 3, 2, 6, 5, 2, ceh3, ceh3, false);
    b.gen_box(c, cbb, 6, 3, 4, 6, 5, 4, ceh3, ceh3, false);
    b.put(c, states::st("nether_bricks"), 5, 2, 5, cbb);
    b.gen_box(c, cbb, 4, 2, 5, 4, 3, 5, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 3, 2, 5, 3, 4, 5, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 2, 2, 5, 2, 5, 5, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 2, 5, 1, 6, 5, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 7, 1, 5, 7, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 6, 8, 2, 6, 8, 4, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 2, 6, 0, 4, 8, 0, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 2, 5, 0, 4, 5, 0, ceh2, ceh2, false);
    for i2 in 0..=6 {
        for i3 in 0..=6 {
            b.fill_down(c, states::st("nether_bricks"), i2, -1, i3, cbb);
        }
    }
}

/// cri.o
fn room_crossing(b: &Base, c: &mut Ctx, cbb: &Bb) {
    b.gen_box(c, cbb, 0, 0, 0, 6, 1, 6, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 0, 6, 7, 6, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 0, 2, 0, 1, 6, 0, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 6, 1, 6, 6, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 5, 2, 0, 6, 6, 0, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 5, 2, 6, 6, 6, 6, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 0, 0, 6, 1, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 5, 0, 6, 6, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 6, 2, 0, 6, 6, 1, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 6, 2, 5, 6, 6, 6, states::st("nether_bricks"), states::st("nether_bricks"), false);
    let ceh2 = fence(&["west", "east"]);
    let ceh3 = fence(&["north", "south"]);
    b.gen_box(c, cbb, 2, 6, 0, 4, 6, 0, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 2, 5, 0, 4, 5, 0, ceh2, ceh2, false);
    b.gen_box(c, cbb, 2, 6, 6, 4, 6, 6, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 2, 5, 6, 4, 5, 6, ceh2, ceh2, false);
    b.gen_box(c, cbb, 0, 6, 2, 0, 6, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 5, 2, 0, 5, 4, ceh3, ceh3, false);
    b.gen_box(c, cbb, 6, 6, 2, 6, 6, 4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 6, 5, 2, 6, 5, 4, ceh3, ceh3, false);
    for i2 in 0..=6 {
        for i3 in 0..=6 {
            b.fill_down(c, states::st("nether_bricks"), i2, -1, i3, cbb);
        }
    }
}

/// cri.a
fn crossing(b: &Base, c: &mut Ctx, cbb: &Bb) {
    b.gen_box(c, cbb, 7, 3, 0, 11, 4, 18, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 3, 7, 18, 4, 11, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 8, 5, 0, 10, 7, 18, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 0, 5, 8, 18, 7, 10, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 7, 5, 0, 7, 5, 7, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 7, 5, 11, 7, 5, 18, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 11, 5, 0, 11, 5, 7, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 11, 5, 11, 11, 5, 18, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 5, 7, 7, 5, 7, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 11, 5, 7, 18, 5, 7, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 5, 11, 7, 5, 11, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 11, 5, 11, 18, 5, 11, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 7, 2, 0, 11, 2, 5, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 7, 2, 13, 11, 2, 18, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 7, 0, 0, 11, 1, 3, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 7, 0, 15, 11, 1, 18, states::st("nether_bricks"), states::st("nether_bricks"), false);
    for n3 in 7..=11 {
        for n2 in 0..=2 {
            b.fill_down(c, states::st("nether_bricks"), n3, -1, n2, cbb);
            b.fill_down(c, states::st("nether_bricks"), n3, -1, 18 - n2, cbb);
        }
    }
    b.gen_box(c, cbb, 0, 2, 7, 5, 2, 11, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 13, 2, 7, 18, 2, 11, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 0, 7, 3, 1, 11, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 15, 0, 7, 18, 1, 11, states::st("nether_bricks"), states::st("nether_bricks"), false);
    for n3 in 0..=2 {
        for n2 in 7..=11 {
            b.fill_down(c, states::st("nether_bricks"), n3, -1, n2, cbb);
            b.fill_down(c, states::st("nether_bricks"), 18 - n3, -1, n2, cbb);
        }
    }
}

/// cri.b
fn end(b: &Base, c: &mut Ctx, cbb: &Bb, seed: i32) {
    let mut r2 = R::new(seed as i64);
    let (mut n2, mut n3, mut n4): (i32, i32, i32);
    for n4 in 0..=4 {
        for n3 in 3..=4 {
            n2 = r2.next_int(8);
            b.gen_box(c, cbb, n4, n3, 0, n4, n3, n2, states::st("nether_bricks"), states::st("nether_bricks"), false);
        }
    }
    n4 = r2.next_int(8);
    b.gen_box(c, cbb, 0, 5, 0, 0, 5, n4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    n4 = r2.next_int(8);
    b.gen_box(c, cbb, 4, 5, 0, 4, 5, n4, states::st("nether_bricks"), states::st("nether_bricks"), false);
    for n4 in 0..=4 {
        n3 = r2.next_int(5);
        b.gen_box(c, cbb, n4, 2, 0, n4, 2, n3, states::st("nether_bricks"), states::st("nether_bricks"), false);
    }
    for n4 in 0..=4 {
        for n3 in 0..=1 {
            n2 = r2.next_int(3);
            b.gen_box(c, cbb, n4, n3, 0, n4, n3, n2, states::st("nether_bricks"), states::st("nether_bricks"), false);
        }
    }
}

/// cri.c
fn straight(b: &Base, c: &mut Ctx, cbb: &Bb) {
    b.gen_box(c, cbb, 0, 3, 0, 4, 4, 18, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 1, 5, 0, 3, 7, 18, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 0, 5, 0, 0, 5, 18, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 4, 5, 0, 4, 5, 18, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 0, 4, 2, 5, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 2, 13, 4, 2, 18, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 0, 0, 4, 1, 3, states::st("nether_bricks"), states::st("nether_bricks"), false);
    b.gen_box(c, cbb, 0, 0, 15, 4, 1, 18, states::st("nether_bricks"), states::st("nether_bricks"), false);
    for i2 in 0..=4 {
        for i3 in 0..=2 {
            b.fill_down(c, states::st("nether_bricks"), i2, -1, i3, cbb);
            b.fill_down(c, states::st("nether_bricks"), i2, -1, 18 - i3, cbb);
        }
    }
    let ceh2 = fence(&["north", "south"]);
    let ceh3 = states::with_b(ceh2, "east", true);
    let ceh4 = states::with_b(ceh2, "west", true);
    b.gen_box(c, cbb, 0, 1, 1, 0, 4, 1, ceh3, ceh3, false);
    b.gen_box(c, cbb, 0, 3, 4, 0, 4, 4, ceh3, ceh3, false);
    b.gen_box(c, cbb, 0, 3, 14, 0, 4, 14, ceh3, ceh3, false);
    b.gen_box(c, cbb, 0, 1, 17, 0, 4, 17, ceh3, ceh3, false);
    b.gen_box(c, cbb, 4, 1, 1, 4, 4, 1, ceh4, ceh4, false);
    b.gen_box(c, cbb, 4, 3, 4, 4, 4, 4, ceh4, ceh4, false);
    b.gen_box(c, cbb, 4, 3, 14, 4, 4, 14, ceh4, ceh4, false);
    b.gen_box(c, cbb, 4, 1, 17, 4, 4, 17, ceh4, ceh4, false);
}
