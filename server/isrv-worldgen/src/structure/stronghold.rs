//! 요새 — MapGenStronghold (aqo), 시작점 aqo.a, 조각 aqp (StructureStrongholdPieces).
//! a 상자 복도(SHCC) · b 막힌 복도(SHFC) · c 5갈래(SH5C) · d 왼쪽(SHLT) · e 도서관(SHLi) · g 포털 방(SHPR)
//! · h 감옥(SHPH) · i 오른쪽(SHRT) · j 방 교차(SHRC) · l 계단(SHSD) · m 시작(SHStart) · n 곧은 복도(SHS) · o 곧은 계단(SHSSD).

use super::*;
use crate::overworld::Biomes;

/// aqp.a.a — 상자 복도
const LOOT_A: [(&str, i16, i32, i32, i32, i32); 18] = [
    loot("minecraft:ender_pearl", 0, 1, 1, 10, 16),
    loot("minecraft:diamond", 0, 1, 3, 3, 64),
    loot("minecraft:iron_ingot", 0, 1, 5, 10, 64),
    loot("minecraft:gold_ingot", 0, 1, 3, 5, 64),
    loot("minecraft:redstone", 0, 4, 9, 5, 64),
    loot("minecraft:bread", 0, 1, 3, 15, 64),
    loot("minecraft:apple", 0, 1, 3, 15, 64),
    loot("minecraft:iron_pickaxe", 0, 1, 1, 5, 1),
    loot("minecraft:iron_sword", 0, 1, 1, 5, 1),
    loot("minecraft:iron_chestplate", 0, 1, 1, 5, 1),
    loot("minecraft:iron_helmet", 0, 1, 1, 5, 1),
    loot("minecraft:iron_leggings", 0, 1, 1, 5, 1),
    loot("minecraft:iron_boots", 0, 1, 1, 5, 1),
    loot("minecraft:golden_apple", 0, 1, 1, 1, 64),
    loot("minecraft:saddle", 0, 1, 1, 1, 1),
    loot("minecraft:iron_horse_armor", 0, 1, 1, 1, 1),
    loot("minecraft:golden_horse_armor", 0, 1, 1, 1, 1),
    loot("minecraft:diamond_horse_armor", 0, 1, 1, 1, 1),
];

/// aqp.e.a — 도서관 (끝에 마법 부여 책 zi.a(random, 1, 5, 2))
const LOOT_E: [(&str, i16, i32, i32, i32, i32); 4] = [
    loot("minecraft:book", 0, 1, 3, 20, 64),
    loot("minecraft:paper", 0, 2, 7, 20, 64),
    loot("minecraft:map", 0, 1, 1, 1, 64),
    loot("minecraft:compass", 0, 1, 1, 1, 64),
];

/// aqp.j.b — 방 교차 (창고)
const LOOT_J: [(&str, i16, i32, i32, i32, i32); 7] = [
    loot("minecraft:iron_ingot", 0, 1, 5, 10, 64),
    loot("minecraft:gold_ingot", 0, 1, 3, 5, 64),
    loot("minecraft:redstone", 0, 4, 9, 5, 64),
    loot("minecraft:coal", 0, 3, 8, 10, 64),
    loot("minecraft:bread", 0, 1, 3, 15, 64),
    loot("minecraft:apple", 0, 1, 3, 15, 64),
    loot("minecraft:iron_pickaxe", 0, 1, 1, 1, 1),
];

/// zi.a(Random, min, max, weight) — 마법 부여 책 (마법 부여 30)
fn enchanted_book_n(r: &mut R, min: i32, max: i32, weight: i32) -> Loot {
    let mut l = enchanted_book(r);
    l.min = min;
    l.max = max;
    l.weight = weight;
    l
}

/// aqp.k — 요새 돌 (가장자리: 금 간 0.2, 이끼 0.5, 좀벌레 0.55, 아니면 석재 벽돌 / 안쪽 공기)
fn stone(r: &mut R, _x: i32, _y: i32, _z: i32, edge: bool) -> u16 {
    if edge {
        let f = r.next_float();
        if f < 0.2 {
            st(98, 2)
        } else if f < 0.5 {
            st(98, 1)
        } else if f < 0.55 {
            st(97, 2)
        } else {
            st(98, 0)
        }
    } else {
        st(0, 0)
    }
}

/// aqp.p.a(adm, Random, aqe, 문 종류, x, y, z) placeDoor — 0 구멍 · 1 나무 문 · 2 쇠창살 · 3 철문 + 버튼
fn entry_door<W: WorldAccess>(b: &Base, w: &mut W, sbb: &BB, door: u8, x: i32, y: i32, z: i32) {
    let frame = |w: &mut W, s: u16| {
        b.set(w, s, x, y, z, sbb);
        b.set(w, s, x, y + 1, z, sbb);
        b.set(w, s, x, y + 2, z, sbb);
        b.set(w, s, x + 1, y + 2, z, sbb);
        b.set(w, s, x + 2, y + 2, z, sbb);
        b.set(w, s, x + 2, y + 1, z, sbb);
        b.set(w, s, x + 2, y, z, sbb);
    };
    match door {
        1 => {
            frame(w, st(98, 0));
            // afi.ao.Q() 아래 (북향 → rotateY 동 = 3), a(8) 위
            b.set(w, st(64, 3), x + 1, y, z, sbb);
            b.set(w, st(64, 8), x + 1, y + 1, z, sbb);
        }
        2 => {
            b.set(w, st(0, 0), x + 1, y, z, sbb);
            b.set(w, st(0, 0), x + 1, y + 1, z, sbb);
            frame(w, st(101, 0));
        }
        3 => {
            frame(w, st(98, 0));
            b.set(w, st(71, 3), x + 1, y, z, sbb);
            b.set(w, st(71, 8), x + 1, y + 1, z, sbb);
            b.set(w, st(77, b.meta(77, 4) as u16), x + 2, y + 1, z + 1, sbb);
            b.set(w, st(77, b.meta(77, 3) as u16), x + 2, y + 1, z - 1, sbb);
        }
        _ => b.fill(w, sbb, x, y, z, x + 2, y + 2, z, st(0, 0), st(0, 0), false),
    }
}

/// aqp.p.a(Random) getRandomDoor
fn random_door(r: &mut R) -> u8 {
    match r.next_int_n(5) {
        2 => 1,
        3 => 2,
        4 => 3,
        _ => 0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    Straight,
    Prison,
    LeftTurn,
    RightTurn,
    RoomCrossing,
    StairsStraight,
    Stairs,
    Crossing,
    ChestCorridor,
    Library,
    PortalRoom,
}

#[derive(Clone, Debug)]
pub enum Kind {
    ChestCorridor {
        chest: bool,
    },
    Corridor {
        steps: i32,
    },
    Crossing {
        left_low: bool,
        left_high: bool,
        right_low: bool,
        right_high: bool,
    },
    LeftTurn,
    RightTurn,
    Library {
        large: bool,
    },
    PortalRoom {
        spawner: bool,
    },
    Prison,
    RoomCrossing {
        room: i32,
    },
    /// source: 시작 계단 (aqp.l.a)
    Stairs {
        source: bool,
    },
    Straight {
        left: bool,
        right: bool,
    },
    StairsStraight,
}

#[derive(Clone, Debug)]
pub struct P {
    pub b: Base,
    /// aqp.p.d EntryDoor
    pub door: u8,
    pub k: Kind,
}

impl Piece for P {
    fn base(&self) -> &Base {
        &self.b
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.b
    }
}

/// aqp.f PieceWeight
#[derive(Clone, Debug)]
struct Weight {
    ty: Ty,
    weight: i32,
    count: i32,
    limit: i32,
}

impl Weight {
    fn has_room(&self) -> bool {
        self.limit == 0 || self.count < self.limit
    }
    /// 도서관은 깊이 4 넘어서, 포털 방은 5 넘어서
    fn can(&self, depth: i32) -> bool {
        self.has_room()
            && match self.ty {
                Ty::Library => depth > 4,
                Ty::PortalRoom => depth > 5,
                _ => true,
            }
    }
}

/// aqp.b 표 (종류, 무게, 최대)
const WEIGHTS: [(Ty, i32, i32); 11] = [
    (Ty::Straight, 40, 0),
    (Ty::Prison, 5, 5),
    (Ty::LeftTurn, 20, 0),
    (Ty::RightTurn, 20, 0),
    (Ty::RoomCrossing, 10, 6),
    (Ty::StairsStraight, 5, 5),
    (Ty::Stairs, 5, 5),
    (Ty::Crossing, 5, 4),
    (Ty::ChestCorridor, 5, 4),
    (Ty::Library, 10, 2),
    (Ty::PortalRoom, 20, 1),
];

/// aqp 정적 상태 + aqp.m 시작 조각의 a(마지막)·b(포털 방)·c(대기 목록)
struct Build {
    weights: Vec<Weight>,
    /// aqp.d strongComponentType — 다음에 꼭 만들 종류
    forced: Option<Ty>,
    last: Option<Ty>,
    portal: bool,
    pending: Vec<usize>,
    start_bb: BB,
}

fn ok(bb: &BB) -> bool {
    bb.y0 > 10
}

impl Build {
    /// aqp.a(Class, …) — 종류별 정적 생성
    #[allow(clippy::too_many_arguments)]
    fn make(&self, ty: Ty, list: &[P], r: &mut R, x: i32, y: i32, z: i32, f: Facing, depth: i32) -> Option<P> {
        let mk = |bb: BB, door: u8, k: Kind| {
            Some(P {
                b: Base::new(depth, bb, Some(f)),
                door,
                k,
            })
        };
        let fits = |bb: &BB| ok(bb) && find_intersecting(list, bb).is_none();
        match ty {
            Ty::ChestCorridor => {
                let bb = BB::component(x, y, z, -1, -1, 0, 5, 5, 7, f);
                if !fits(&bb) {
                    return None;
                }
                let door = random_door(r);
                mk(bb, door, Kind::ChestCorridor { chest: false })
            }
            Ty::Crossing => {
                let bb = BB::component(x, y, z, -4, -3, 0, 10, 9, 11, f);
                if !fits(&bb) {
                    return None;
                }
                let door = random_door(r);
                let left_low = r.next_bool();
                let left_high = r.next_bool();
                let right_low = r.next_bool();
                let right_high = r.next_int_n(3) > 0;
                mk(
                    bb,
                    door,
                    Kind::Crossing {
                        left_low,
                        left_high,
                        right_low,
                        right_high,
                    },
                )
            }
            Ty::LeftTurn | Ty::RightTurn => {
                let bb = BB::component(x, y, z, -1, -1, 0, 5, 5, 5, f);
                if !fits(&bb) {
                    return None;
                }
                let door = random_door(r);
                // 정품 버그: aqp.a 가 aqp.i.a(…) 를 부르지만 aqp.i 는 정적 a 가 없어 aqp.d.a 가 불린다 → 오른쪽 무게로도 왼쪽 회전이 생긴다
                mk(bb, door, Kind::LeftTurn)
            }
            Ty::Library => {
                let mut bb = BB::component(x, y, z, -4, -1, 0, 14, 11, 15, f);
                if !fits(&bb) {
                    bb = BB::component(x, y, z, -4, -1, 0, 14, 6, 15, f);
                    if !fits(&bb) {
                        return None;
                    }
                }
                let door = random_door(r);
                mk(bb, door, Kind::Library { large: bb.ysize() > 6 })
            }
            Ty::PortalRoom => {
                let bb = BB::component(x, y, z, -4, -1, 0, 11, 8, 16, f);
                if !fits(&bb) {
                    return None;
                }
                mk(bb, 0, Kind::PortalRoom { spawner: false })
            }
            Ty::Prison => {
                let bb = BB::component(x, y, z, -1, -1, 0, 9, 5, 11, f);
                if !fits(&bb) {
                    return None;
                }
                let door = random_door(r);
                mk(bb, door, Kind::Prison)
            }
            Ty::RoomCrossing => {
                let bb = BB::component(x, y, z, -4, -1, 0, 11, 7, 11, f);
                if !fits(&bb) {
                    return None;
                }
                let door = random_door(r);
                let room = r.next_int_n(5);
                mk(bb, door, Kind::RoomCrossing { room })
            }
            Ty::Stairs => {
                let bb = BB::component(x, y, z, -1, -7, 0, 5, 11, 5, f);
                if !fits(&bb) {
                    return None;
                }
                let door = random_door(r);
                mk(bb, door, Kind::Stairs { source: false })
            }
            Ty::Straight => {
                let bb = BB::component(x, y, z, -1, -1, 0, 5, 5, 7, f);
                if !fits(&bb) {
                    return None;
                }
                let door = random_door(r);
                let left = r.next_int_n(2) == 0;
                let right = r.next_int_n(2) == 0;
                mk(bb, door, Kind::Straight { left, right })
            }
            Ty::StairsStraight => {
                let bb = BB::component(x, y, z, -1, -7, 0, 5, 11, 8, f);
                if !fits(&bb) {
                    return None;
                }
                let door = random_door(r);
                mk(bb, door, Kind::StairsStraight)
            }
        }
    }

    /// aqp.b — 다음 조각 고르기
    #[allow(clippy::too_many_arguments)]
    fn next(&mut self, list: &[P], r: &mut R, x: i32, y: i32, z: i32, f: Facing, depth: i32) -> Option<P> {
        // aqp.d(): 자리 남은 게 있나 + 무게 합
        let room = self.weights.iter().any(|w| w.limit > 0 && w.count < w.limit);
        let total: i32 = self.weights.iter().map(|w| w.weight).sum();
        if !room {
            return None;
        }
        if let Some(ty) = self.forced.take() {
            if let Some(p) = self.make(ty, list, r, x, y, z, f, depth) {
                return Some(p);
            }
        }
        for _ in 0..5 {
            let mut i1 = r.next_int_n(total);
            let mut idx = 0;
            while idx < self.weights.len() {
                i1 -= self.weights[idx].weight;
                if i1 < 0 {
                    let wgt = self.weights[idx].clone();
                    if !wgt.can(depth) || Some(wgt.ty) == self.last {
                        break;
                    }
                    if let Some(p) = self.make(wgt.ty, list, r, x, y, z, f, depth) {
                        self.weights[idx].count += 1;
                        self.last = Some(wgt.ty);
                        if !self.weights[idx].has_room() {
                            self.weights.remove(idx);
                        }
                        return Some(p);
                    }
                }
                idx += 1;
            }
        }
        // aqp.b.a — 막힌 복도: 앞에 겹치는 조각이 같은 바닥 높이면 1..3 칸
        let bb = BB::component(x, y, z, -1, -1, 0, 5, 5, 4, f);
        let other = find_intersecting(list, &bb)?;
        let ob = list[other].b.bb;
        if ob.y0 == bb.y0 {
            for i1 in (1..=3).rev() {
                let t = BB::component(x, y, z, -1, -1, 0, 5, 5, i1 - 1, f);
                if !ob.intersects(&t) {
                    let bb = BB::component(x, y, z, -1, -1, 0, 5, 5, i1, f);
                    if bb.y0 > 1 {
                        let steps = if f != Facing::North && f != Facing::South { bb.xsize() } else { bb.zsize() };
                        return Some(P {
                            b: Base::new(depth, bb, Some(f)),
                            door: 0,
                            k: Kind::Corridor { steps },
                        });
                    }
                    return None;
                }
            }
        }
        None
    }

    /// aqp.c generateAndAddPiece
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, list: &mut Vec<P>, r: &mut R, x: i32, y: i32, z: i32, f: Facing, depth: i32) {
        if depth > 50 || (x - self.start_bb.x0).abs() > 112 || (z - self.start_bb.z0).abs() > 112 {
            return;
        }
        if let Some(p) = self.next(list, r, x, y, z, f, depth + 1) {
            list.push(p);
            self.pending.push(list.len() - 1);
        }
    }

    /// aqp.p.a — 앞으로
    fn forward(&mut self, list: &mut Vec<P>, r: &mut R, i: usize, a: i32, c: i32) {
        let (bb, f, d) = (list[i].b.bb, list[i].b.facing.unwrap(), list[i].b.ty);
        match f {
            Facing::North => self.add(list, r, bb.x0 + a, bb.y0 + c, bb.z0 - 1, f, d),
            Facing::South => self.add(list, r, bb.x0 + a, bb.y0 + c, bb.z1 + 1, f, d),
            Facing::West => self.add(list, r, bb.x0 - 1, bb.y0 + c, bb.z0 + a, f, d),
            Facing::East => self.add(list, r, bb.x1 + 1, bb.y0 + c, bb.z0 + a, f, d),
        }
    }
    /// aqp.p.b — 왼쪽
    fn left(&mut self, list: &mut Vec<P>, r: &mut R, i: usize, a: i32, c: i32) {
        let (bb, f, d) = (list[i].b.bb, list[i].b.facing.unwrap(), list[i].b.ty);
        match f {
            Facing::North | Facing::South => self.add(list, r, bb.x0 - 1, bb.y0 + a, bb.z0 + c, Facing::West, d),
            _ => self.add(list, r, bb.x0 + c, bb.y0 + a, bb.z0 - 1, Facing::North, d),
        }
    }
    /// aqp.p.c — 오른쪽
    fn right(&mut self, list: &mut Vec<P>, r: &mut R, i: usize, a: i32, c: i32) {
        let (bb, f, d) = (list[i].b.bb, list[i].b.facing.unwrap(), list[i].b.ty);
        match f {
            Facing::North | Facing::South => self.add(list, r, bb.x1 + 1, bb.y0 + a, bb.z0 + c, Facing::East, d),
            _ => self.add(list, r, bb.x0 + c, bb.y0 + a, bb.z1 + 1, Facing::South, d),
        }
    }

    /// 조각 buildComponent
    fn build(&mut self, list: &mut Vec<P>, r: &mut R, i: usize) {
        let f = list[i].b.facing.unwrap();
        match list[i].k.clone() {
            Kind::ChestCorridor { .. } | Kind::Prison | Kind::StairsStraight => self.forward(list, r, i, 1, 1),
            Kind::Crossing {
                left_low,
                left_high,
                right_low,
                right_high,
            } => {
                let (mut a, mut b) = (3, 5);
                if f == Facing::West || f == Facing::North {
                    a = 8 - a;
                    b = 8 - b;
                }
                self.forward(list, r, i, 5, 1);
                if left_low {
                    self.left(list, r, i, a, 1);
                }
                if left_high {
                    self.left(list, r, i, b, 7);
                }
                if right_low {
                    self.right(list, r, i, a, 1);
                }
                if right_high {
                    self.right(list, r, i, b, 7);
                }
            }
            Kind::LeftTurn => {
                if f != Facing::North && f != Facing::East {
                    self.right(list, r, i, 1, 1);
                } else {
                    self.left(list, r, i, 1, 1);
                }
            }
            Kind::RightTurn => {
                if f != Facing::North && f != Facing::East {
                    self.left(list, r, i, 1, 1);
                } else {
                    self.right(list, r, i, 1, 1);
                }
            }
            Kind::PortalRoom { .. } => self.portal = true,
            Kind::RoomCrossing { .. } => {
                self.forward(list, r, i, 4, 1);
                self.left(list, r, i, 1, 4);
                self.right(list, r, i, 1, 4);
            }
            Kind::Stairs { source } => {
                if source {
                    self.forced = Some(Ty::Crossing);
                }
                self.forward(list, r, i, 1, 1);
            }
            Kind::Straight { left, right } => {
                self.forward(list, r, i, 1, 1);
                if left {
                    self.left(list, r, i, 1, 2);
                }
                if right {
                    self.right(list, r, i, 1, 2);
                }
            }
            Kind::Library { .. } | Kind::Corridor { .. } => {}
        }
    }
}

/// aqo.a 시작 (aqp.m 계단 시작 → 대기 목록을 nextInt 로 펼침 → markAvailableHeight(10)). 포털 방이 있는지도 돌려준다.
fn try_start(r: &mut R, cx: i32, cz: i32, sea: i32) -> (Start<P>, bool) {
    let mut s = Start::new(cx, cz);
    let (x, z) = ((cx << 4) + 2, (cz << 4) + 2);
    let f = Facing::random(r);
    let bb = BB::new(x, 64, z, x + 4, 74, z + 4);
    let mut list = vec![P {
        b: Base::new(0, bb, Some(f)),
        door: 0,
        k: Kind::Stairs { source: true },
    }];
    let weights = WEIGHTS.iter().map(|&(ty, weight, limit)| Weight { ty, weight, count: 0, limit }).collect();
    let mut bld = Build {
        weights,
        forced: None,
        last: None,
        portal: false,
        pending: Vec::new(),
        start_bb: bb,
    };
    bld.build(&mut list, r, 0);
    while !bld.pending.is_empty() {
        let k = r.next_int_n(bld.pending.len() as i32) as usize;
        let i = bld.pending.remove(k);
        bld.build(&mut list, r, i);
    }
    s.pieces = list;
    s.update_bb();
    s.mark_available_height(r, sea, 10);
    (s, bld.portal)
}

impl P {
    pub fn add_parts<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, sbb: &BB) -> bool {
        let b = self.b.clone();
        let f = b.facing.unwrap();
        let door = self.door;
        let _ = (&f, &door);
        match &mut self.k {
            Kind::ChestCorridor { chest } => {
                if b.liquid_in(w, sbb) {
                    return false;
                } else {
                    b.fill_random(w, sbb, 0, 0, 0, 4, 4, 6, true, r, &mut stone);
                    entry_door(&b, w, sbb, door, 1, 1, 0);
                    entry_door(&b, w, sbb, 0, 1, 1, 6);
                    b.fill(w, sbb, 3, 1, 2, 3, 1, 4, st(98, 0), st(98, 0), false);
                    b.set(w, st(44, (5) as u16), 3, 1, 1, sbb);
                    b.set(w, st(44, (5) as u16), 3, 1, 5, sbb);
                    b.set(w, st(44, (5) as u16), 3, 2, 2, sbb);
                    b.set(w, st(44, (5) as u16), 3, 2, 4, sbb);

                    for i in 2..=4 {
                        b.set(w, st(44, (5) as u16), 2, 1, i, sbb);
                    }

                    if !*chest && sbb.contains(b.wx(3, 3), b.wy(2), b.wz(3, 3)) {
                        *chest = true;
                        let mut list = loot_list(&LOOT_A);
                        list.push(enchanted_book(r));
                        let n = 2 + r.next_int_n(2);
                        b.chest(w, sbb, r, 3, 2, 3, &list, n);
                    }

                    return true;
                }
            }
            Kind::Corridor { steps } => {
                if b.liquid_in(w, sbb) {
                    return false;
                } else {
                    for i in 0..*steps {
                        b.set(w, st(98, 0), 0, 0, i, sbb);
                        b.set(w, st(98, 0), 1, 0, i, sbb);
                        b.set(w, st(98, 0), 2, 0, i, sbb);
                        b.set(w, st(98, 0), 3, 0, i, sbb);
                        b.set(w, st(98, 0), 4, 0, i, sbb);

                        for j in 1..=3 {
                            b.set(w, st(98, 0), 0, j, i, sbb);
                            b.set(w, st(0, 0), 1, j, i, sbb);
                            b.set(w, st(0, 0), 2, j, i, sbb);
                            b.set(w, st(0, 0), 3, j, i, sbb);
                            b.set(w, st(98, 0), 4, j, i, sbb);
                        }

                        b.set(w, st(98, 0), 0, 4, i, sbb);
                        b.set(w, st(98, 0), 1, 4, i, sbb);
                        b.set(w, st(98, 0), 2, 4, i, sbb);
                        b.set(w, st(98, 0), 3, 4, i, sbb);
                        b.set(w, st(98, 0), 4, 4, i, sbb);
                    }

                    return true;
                }
            }
            Kind::Crossing {
                left_low,
                left_high,
                right_low,
                right_high,
            } => {
                if b.liquid_in(w, sbb) {
                    return false;
                } else {
                    b.fill_random(w, sbb, 0, 0, 0, 9, 8, 10, true, r, &mut stone);
                    entry_door(&b, w, sbb, door, 4, 3, 0);
                    if *left_low {
                        b.fill(w, sbb, 0, 3, 1, 0, 5, 3, st(0, 0), st(0, 0), false);
                    }

                    if *right_low {
                        b.fill(w, sbb, 9, 3, 1, 9, 5, 3, st(0, 0), st(0, 0), false);
                    }

                    if *left_high {
                        b.fill(w, sbb, 0, 5, 7, 0, 7, 9, st(0, 0), st(0, 0), false);
                    }

                    if *right_high {
                        b.fill(w, sbb, 9, 5, 7, 9, 7, 9, st(0, 0), st(0, 0), false);
                    }

                    b.fill(w, sbb, 5, 1, 10, 7, 3, 10, st(0, 0), st(0, 0), false);
                    b.fill_random(w, sbb, 1, 2, 1, 8, 2, 6, false, r, &mut stone);
                    b.fill_random(w, sbb, 4, 1, 5, 4, 4, 9, false, r, &mut stone);
                    b.fill_random(w, sbb, 8, 1, 5, 8, 4, 9, false, r, &mut stone);
                    b.fill_random(w, sbb, 1, 4, 7, 3, 4, 9, false, r, &mut stone);
                    b.fill_random(w, sbb, 1, 3, 5, 3, 3, 6, false, r, &mut stone);
                    b.fill(w, sbb, 1, 3, 4, 3, 3, 4, st(44, 0), st(44, 0), false);
                    b.fill(w, sbb, 1, 4, 6, 3, 4, 6, st(44, 0), st(44, 0), false);
                    b.fill_random(w, sbb, 5, 1, 7, 7, 1, 8, false, r, &mut stone);
                    b.fill(w, sbb, 5, 1, 9, 7, 1, 9, st(44, 0), st(44, 0), false);
                    b.fill(w, sbb, 5, 2, 7, 7, 2, 7, st(44, 0), st(44, 0), false);
                    b.fill(w, sbb, 4, 5, 7, 4, 5, 9, st(44, 0), st(44, 0), false);
                    b.fill(w, sbb, 8, 5, 7, 8, 5, 9, st(44, 0), st(44, 0), false);
                    b.fill(w, sbb, 5, 5, 7, 7, 5, 9, st(43, 0), st(43, 0), false);
                    b.set(w, st(50, 5), 6, 5, 6, sbb);
                    return true;
                }
            }
            Kind::LeftTurn => {
                if b.liquid_in(w, sbb) {
                    return false;
                } else {
                    b.fill_random(w, sbb, 0, 0, 0, 4, 4, 4, true, r, &mut stone);
                    entry_door(&b, w, sbb, door, 1, 1, 0);
                    if f != Facing::North && f != Facing::East {
                        b.fill(w, sbb, 4, 1, 1, 4, 3, 3, st(0, 0), st(0, 0), false);
                    } else {
                        b.fill(w, sbb, 0, 1, 1, 0, 3, 3, st(0, 0), st(0, 0), false);
                    }

                    return true;
                }
            }
            Kind::RightTurn => {
                if b.liquid_in(w, sbb) {
                    return false;
                } else {
                    b.fill_random(w, sbb, 0, 0, 0, 4, 4, 4, true, r, &mut stone);
                    entry_door(&b, w, sbb, door, 1, 1, 0);
                    if f != Facing::North && f != Facing::East {
                        b.fill(w, sbb, 0, 1, 1, 0, 3, 3, st(0, 0), st(0, 0), false);
                    } else {
                        b.fill(w, sbb, 4, 1, 1, 4, 3, 3, st(0, 0), st(0, 0), false);
                    }

                    return true;
                }
            }
            Kind::Library { large } => {
                if b.liquid_in(w, sbb) {
                    return false;
                } else {
                    let mut i = 11;
                    if !*large {
                        i = 6;
                    }

                    b.fill_random(w, sbb, 0, 0, 0, 13, i - 1, 14, true, r, &mut stone);
                    entry_door(&b, w, sbb, door, 4, 1, 0);
                    b.fill_chance(w, sbb, r, 0.07, 2, 1, 1, 11, 4, 13, st(30, 0), st(30, 0), false);
                    let _j = 1;
                    let _k = 12;

                    for l in 1..=13 {
                        if (l - 1) % 4 == 0 {
                            b.fill(w, sbb, 1, 1, l, 1, 4, l, st(5, 0), st(5, 0), false);
                            b.fill(w, sbb, 12, 1, l, 12, 4, l, st(5, 0), st(5, 0), false);
                            b.set(w, st(50, 5), 2, 3, l, sbb);
                            b.set(w, st(50, 5), 11, 3, l, sbb);
                            if *large {
                                b.fill(w, sbb, 1, 6, l, 1, 9, l, st(5, 0), st(5, 0), false);
                                b.fill(w, sbb, 12, 6, l, 12, 9, l, st(5, 0), st(5, 0), false);
                            }
                        } else {
                            b.fill(w, sbb, 1, 1, l, 1, 4, l, st(47, 0), st(47, 0), false);
                            b.fill(w, sbb, 12, 1, l, 12, 4, l, st(47, 0), st(47, 0), false);
                            if *large {
                                b.fill(w, sbb, 1, 6, l, 1, 9, l, st(47, 0), st(47, 0), false);
                                b.fill(w, sbb, 12, 6, l, 12, 9, l, st(47, 0), st(47, 0), false);
                            }
                        }
                    }

                    for k1 in (3..12).step_by((2) as usize) {
                        b.fill(w, sbb, 3, 1, k1, 4, 3, k1, st(47, 0), st(47, 0), false);
                        b.fill(w, sbb, 6, 1, k1, 7, 3, k1, st(47, 0), st(47, 0), false);
                        b.fill(w, sbb, 9, 1, k1, 10, 3, k1, st(47, 0), st(47, 0), false);
                    }

                    if *large {
                        b.fill(w, sbb, 1, 5, 1, 3, 5, 13, st(5, 0), st(5, 0), false);
                        b.fill(w, sbb, 10, 5, 1, 12, 5, 13, st(5, 0), st(5, 0), false);
                        b.fill(w, sbb, 4, 5, 1, 9, 5, 2, st(5, 0), st(5, 0), false);
                        b.fill(w, sbb, 4, 5, 12, 9, 5, 13, st(5, 0), st(5, 0), false);
                        b.set(w, st(5, 0), 9, 5, 11, sbb);
                        b.set(w, st(5, 0), 8, 5, 11, sbb);
                        b.set(w, st(5, 0), 9, 5, 10, sbb);
                        b.fill(w, sbb, 3, 6, 2, 3, 6, 12, st(85, 0), st(85, 0), false);
                        b.fill(w, sbb, 10, 6, 2, 10, 6, 10, st(85, 0), st(85, 0), false);
                        b.fill(w, sbb, 4, 6, 2, 9, 6, 2, st(85, 0), st(85, 0), false);
                        b.fill(w, sbb, 4, 6, 12, 8, 6, 12, st(85, 0), st(85, 0), false);
                        b.set(w, st(85, 0), 9, 6, 11, sbb);
                        b.set(w, st(85, 0), 8, 6, 11, sbb);
                        b.set(w, st(85, 0), 9, 6, 10, sbb);
                        let l1 = b.meta(65, 3);
                        b.set(w, st(65, (l1) as u16), 10, 1, 13, sbb);
                        b.set(w, st(65, (l1) as u16), 10, 2, 13, sbb);
                        b.set(w, st(65, (l1) as u16), 10, 3, 13, sbb);
                        b.set(w, st(65, (l1) as u16), 10, 4, 13, sbb);
                        b.set(w, st(65, (l1) as u16), 10, 5, 13, sbb);
                        b.set(w, st(65, (l1) as u16), 10, 6, 13, sbb);
                        b.set(w, st(65, (l1) as u16), 10, 7, 13, sbb);
                        let i1 = 7;
                        let j1 = 7;
                        b.set(w, st(85, 0), i1 - 1, 9, j1, sbb);
                        b.set(w, st(85, 0), i1, 9, j1, sbb);
                        b.set(w, st(85, 0), i1 - 1, 8, j1, sbb);
                        b.set(w, st(85, 0), i1, 8, j1, sbb);
                        b.set(w, st(85, 0), i1 - 1, 7, j1, sbb);
                        b.set(w, st(85, 0), i1, 7, j1, sbb);
                        b.set(w, st(85, 0), i1 - 2, 7, j1, sbb);
                        b.set(w, st(85, 0), i1 + 1, 7, j1, sbb);
                        b.set(w, st(85, 0), i1 - 1, 7, j1 - 1, sbb);
                        b.set(w, st(85, 0), i1 - 1, 7, j1 + 1, sbb);
                        b.set(w, st(85, 0), i1, 7, j1 - 1, sbb);
                        b.set(w, st(85, 0), i1, 7, j1 + 1, sbb);
                        b.set(w, st(50, 5), i1 - 2, 8, j1, sbb);
                        b.set(w, st(50, 5), i1 + 1, 8, j1, sbb);
                        b.set(w, st(50, 5), i1 - 1, 8, j1 - 1, sbb);
                        b.set(w, st(50, 5), i1 - 1, 8, j1 + 1, sbb);
                        b.set(w, st(50, 5), i1, 8, j1 - 1, sbb);
                        b.set(w, st(50, 5), i1, 8, j1 + 1, sbb);
                    }

                    let mut list = loot_list(&LOOT_E);
                    list.push(enchanted_book_n(r, 1, 5, 2));
                    let n = 1 + r.next_int_n(4);
                    b.chest(w, sbb, r, 3, 3, 5, &list, n);
                    if *large {
                        b.set(w, st(0, 0), 12, 9, 1, sbb);
                        let mut list = loot_list(&LOOT_E);
                        list.push(enchanted_book_n(r, 1, 5, 2));
                        let n = 1 + r.next_int_n(4);
                        b.chest(w, sbb, r, 12, 8, 1, &list, n);
                    }

                    return true;
                }
            }
            Kind::PortalRoom { spawner } => {
                b.fill_random(w, sbb, 0, 0, 0, 10, 7, 15, false, r, &mut stone);
                entry_door(&b, w, sbb, 2, 4, 1, 0);
                let i = 6;
                b.fill_random(w, sbb, 1, i, 1, 1, i, 14, false, r, &mut stone);
                b.fill_random(w, sbb, 9, i, 1, 9, i, 14, false, r, &mut stone);
                b.fill_random(w, sbb, 2, i, 1, 8, i, 2, false, r, &mut stone);
                b.fill_random(w, sbb, 2, i, 14, 8, i, 14, false, r, &mut stone);
                b.fill_random(w, sbb, 1, 1, 1, 2, 1, 4, false, r, &mut stone);
                b.fill_random(w, sbb, 8, 1, 1, 9, 1, 4, false, r, &mut stone);
                b.fill(w, sbb, 1, 1, 1, 1, 1, 3, st(10, 0), st(10, 0), false);
                b.fill(w, sbb, 9, 1, 1, 9, 1, 3, st(10, 0), st(10, 0), false);
                b.fill_random(w, sbb, 3, 1, 8, 7, 1, 12, false, r, &mut stone);
                b.fill(w, sbb, 4, 1, 9, 6, 1, 11, st(10, 0), st(10, 0), false);

                for j in (3..14).step_by((2) as usize) {
                    b.fill(w, sbb, 0, 3, j, 0, 4, j, st(101, 0), st(101, 0), false);
                    b.fill(w, sbb, 10, 3, j, 10, 4, j, st(101, 0), st(101, 0), false);
                }

                for k1 in (2..9).step_by((2) as usize) {
                    b.fill(w, sbb, k1, 3, 15, k1, 4, 15, st(101, 0), st(101, 0), false);
                }

                let l1 = b.meta(109, 3);
                b.fill_random(w, sbb, 4, 1, 5, 6, 1, 7, false, r, &mut stone);
                b.fill_random(w, sbb, 4, 2, 6, 6, 2, 7, false, r, &mut stone);
                b.fill_random(w, sbb, 4, 3, 7, 6, 3, 7, false, r, &mut stone);

                for k in 4..=6 {
                    b.set(w, st(109, (l1) as u16), k, 1, 4, sbb);
                    b.set(w, st(109, (l1) as u16), k, 2, 5, sbb);
                    b.set(w, st(109, (l1) as u16), k, 3, 6, sbb);
                }

                let mut i2 = 2;
                let mut l = 0;
                let mut i1 = 3;
                let mut j1 = 1;
                match f {
                    Facing::South => {
                        i2 = 0;
                        l = 2;
                    }
                    Facing::West => {
                        i2 = 1;
                        l = 3;
                        i1 = 0;
                        j1 = 2;
                    }
                    Facing::East => {
                        i2 = 3;
                        l = 1;
                        i1 = 0;
                        j1 = 2;
                    }
                    Facing::North => {}
                }

                b.set(w, st(120, (i2 | if r.next_float() > 0.9 { 4 } else { 0 }) as u16), 4, 3, 8, sbb);
                b.set(w, st(120, (i2 | if r.next_float() > 0.9 { 4 } else { 0 }) as u16), 5, 3, 8, sbb);
                b.set(w, st(120, (i2 | if r.next_float() > 0.9 { 4 } else { 0 }) as u16), 6, 3, 8, sbb);
                b.set(w, st(120, (l | if r.next_float() > 0.9 { 4 } else { 0 }) as u16), 4, 3, 12, sbb);
                b.set(w, st(120, (l | if r.next_float() > 0.9 { 4 } else { 0 }) as u16), 5, 3, 12, sbb);
                b.set(w, st(120, (l | if r.next_float() > 0.9 { 4 } else { 0 }) as u16), 6, 3, 12, sbb);
                b.set(w, st(120, (i1 | if r.next_float() > 0.9 { 4 } else { 0 }) as u16), 3, 3, 9, sbb);
                b.set(w, st(120, (i1 | if r.next_float() > 0.9 { 4 } else { 0 }) as u16), 3, 3, 10, sbb);
                b.set(w, st(120, (i1 | if r.next_float() > 0.9 { 4 } else { 0 }) as u16), 3, 3, 11, sbb);
                b.set(w, st(120, (j1 | if r.next_float() > 0.9 { 4 } else { 0 }) as u16), 7, 3, 9, sbb);
                b.set(w, st(120, (j1 | if r.next_float() > 0.9 { 4 } else { 0 }) as u16), 7, 3, 10, sbb);
                b.set(w, st(120, (j1 | if r.next_float() > 0.9 { 4 } else { 0 }) as u16), 7, 3, 11, sbb);
                if !*spawner {
                    let (x, y, z) = (b.wx(5, 6), b.wy(3), b.wz(5, 6));
                    if sbb.contains(x, y, z) {
                        *spawner = true;
                        w.set_block(x, y, z, st(52, 0));
                        w.set_tile(x, y, z, Tile::Spawner("Silverfish"));
                    }
                }

                return true;
            }
            Kind::Prison => {
                if b.liquid_in(w, sbb) {
                    return false;
                } else {
                    b.fill_random(w, sbb, 0, 0, 0, 8, 4, 10, true, r, &mut stone);
                    entry_door(&b, w, sbb, door, 1, 1, 0);
                    b.fill(w, sbb, 1, 1, 10, 3, 3, 10, st(0, 0), st(0, 0), false);
                    b.fill_random(w, sbb, 4, 1, 1, 4, 3, 1, false, r, &mut stone);
                    b.fill_random(w, sbb, 4, 1, 3, 4, 3, 3, false, r, &mut stone);
                    b.fill_random(w, sbb, 4, 1, 7, 4, 3, 7, false, r, &mut stone);
                    b.fill_random(w, sbb, 4, 1, 9, 4, 3, 9, false, r, &mut stone);
                    b.fill(w, sbb, 4, 1, 4, 4, 3, 6, st(101, 0), st(101, 0), false);
                    b.fill(w, sbb, 5, 1, 5, 7, 3, 5, st(101, 0), st(101, 0), false);
                    b.set(w, st(101, 0), 4, 3, 2, sbb);
                    b.set(w, st(101, 0), 4, 3, 8, sbb);
                    b.set(w, st(71, (b.meta(71, 3)) as u16), 4, 1, 2, sbb);
                    b.set(w, st(71, (b.meta(71, 3) + 8) as u16), 4, 2, 2, sbb);
                    b.set(w, st(71, (b.meta(71, 3)) as u16), 4, 1, 8, sbb);
                    b.set(w, st(71, (b.meta(71, 3) + 8) as u16), 4, 2, 8, sbb);
                    return true;
                }
            }
            Kind::RoomCrossing { room } => {
                if b.liquid_in(w, sbb) {
                    return false;
                } else {
                    b.fill_random(w, sbb, 0, 0, 0, 10, 6, 10, true, r, &mut stone);
                    entry_door(&b, w, sbb, door, 4, 1, 0);
                    b.fill(w, sbb, 4, 1, 10, 6, 3, 10, st(0, 0), st(0, 0), false);
                    b.fill(w, sbb, 0, 1, 4, 0, 3, 6, st(0, 0), st(0, 0), false);
                    b.fill(w, sbb, 10, 1, 4, 10, 3, 6, st(0, 0), st(0, 0), false);
                    match *room {
                        0 => {
                            b.set(w, st(98, 0), 5, 1, 5, sbb);
                            b.set(w, st(98, 0), 5, 2, 5, sbb);
                            b.set(w, st(98, 0), 5, 3, 5, sbb);
                            b.set(w, st(50, 5), 4, 3, 5, sbb);
                            b.set(w, st(50, 5), 6, 3, 5, sbb);
                            b.set(w, st(50, 5), 5, 3, 4, sbb);
                            b.set(w, st(50, 5), 5, 3, 6, sbb);
                            b.set(w, st(44, 0), 4, 1, 4, sbb);
                            b.set(w, st(44, 0), 4, 1, 5, sbb);
                            b.set(w, st(44, 0), 4, 1, 6, sbb);
                            b.set(w, st(44, 0), 6, 1, 4, sbb);
                            b.set(w, st(44, 0), 6, 1, 5, sbb);
                            b.set(w, st(44, 0), 6, 1, 6, sbb);
                            b.set(w, st(44, 0), 5, 1, 4, sbb);
                            b.set(w, st(44, 0), 5, 1, 6, sbb);
                        }
                        1 => {
                            for i1 in 0..5 {
                                b.set(w, st(98, 0), 3, 1, 3 + i1, sbb);
                                b.set(w, st(98, 0), 7, 1, 3 + i1, sbb);
                                b.set(w, st(98, 0), 3 + i1, 1, 3, sbb);
                                b.set(w, st(98, 0), 3 + i1, 1, 7, sbb);
                            }

                            b.set(w, st(98, 0), 5, 1, 5, sbb);
                            b.set(w, st(98, 0), 5, 2, 5, sbb);
                            b.set(w, st(98, 0), 5, 3, 5, sbb);
                            b.set(w, st(8, 0), 5, 4, 5, sbb);
                        }
                        2 => {
                            for i in 1..=9 {
                                b.set(w, st(4, 0), 1, 3, i, sbb);
                                b.set(w, st(4, 0), 9, 3, i, sbb);
                            }

                            for j in 1..=9 {
                                b.set(w, st(4, 0), j, 3, 1, sbb);
                                b.set(w, st(4, 0), j, 3, 9, sbb);
                            }

                            b.set(w, st(4, 0), 5, 1, 4, sbb);
                            b.set(w, st(4, 0), 5, 1, 6, sbb);
                            b.set(w, st(4, 0), 5, 3, 4, sbb);
                            b.set(w, st(4, 0), 5, 3, 6, sbb);
                            b.set(w, st(4, 0), 4, 1, 5, sbb);
                            b.set(w, st(4, 0), 6, 1, 5, sbb);
                            b.set(w, st(4, 0), 4, 3, 5, sbb);
                            b.set(w, st(4, 0), 6, 3, 5, sbb);

                            for k in 1..=3 {
                                b.set(w, st(4, 0), 4, k, 4, sbb);
                                b.set(w, st(4, 0), 6, k, 4, sbb);
                                b.set(w, st(4, 0), 4, k, 6, sbb);
                                b.set(w, st(4, 0), 6, k, 6, sbb);
                            }

                            b.set(w, st(50, 5), 5, 3, 5, sbb);

                            for l in 2..=8 {
                                b.set(w, st(5, 0), 2, 3, l, sbb);
                                b.set(w, st(5, 0), 3, 3, l, sbb);
                                if l <= 3 || l >= 7 {
                                    b.set(w, st(5, 0), 4, 3, l, sbb);
                                    b.set(w, st(5, 0), 5, 3, l, sbb);
                                    b.set(w, st(5, 0), 6, 3, l, sbb);
                                }

                                b.set(w, st(5, 0), 7, 3, l, sbb);
                                b.set(w, st(5, 0), 8, 3, l, sbb);
                            }

                            b.set(w, st(65, (b.meta(65, 4)) as u16), 9, 1, 3, sbb);
                            b.set(w, st(65, (b.meta(65, 4)) as u16), 9, 2, 3, sbb);
                            b.set(w, st(65, (b.meta(65, 4)) as u16), 9, 3, 3, sbb);
                            let mut list = loot_list(&LOOT_J);
                            list.push(enchanted_book(r));
                            let n = 1 + r.next_int_n(4);
                            b.chest(w, sbb, r, 3, 4, 8, &list, n);
                        }
                        _ => {}
                    }

                    return true;
                }
            }
            Kind::Stairs { .. } => {
                if b.liquid_in(w, sbb) {
                    return false;
                } else {
                    b.fill_random(w, sbb, 0, 0, 0, 4, 10, 4, true, r, &mut stone);
                    entry_door(&b, w, sbb, door, 1, 7, 0);
                    entry_door(&b, w, sbb, 0, 1, 1, 4);
                    b.set(w, st(98, 0), 2, 6, 1, sbb);
                    b.set(w, st(98, 0), 1, 5, 1, sbb);
                    b.set(w, st(44, (0) as u16), 1, 6, 1, sbb);
                    b.set(w, st(98, 0), 1, 5, 2, sbb);
                    b.set(w, st(98, 0), 1, 4, 3, sbb);
                    b.set(w, st(44, (0) as u16), 1, 5, 3, sbb);
                    b.set(w, st(98, 0), 2, 4, 3, sbb);
                    b.set(w, st(98, 0), 3, 3, 3, sbb);
                    b.set(w, st(44, (0) as u16), 3, 4, 3, sbb);
                    b.set(w, st(98, 0), 3, 3, 2, sbb);
                    b.set(w, st(98, 0), 3, 2, 1, sbb);
                    b.set(w, st(44, (0) as u16), 3, 3, 1, sbb);
                    b.set(w, st(98, 0), 2, 2, 1, sbb);
                    b.set(w, st(98, 0), 1, 1, 1, sbb);
                    b.set(w, st(44, (0) as u16), 1, 2, 1, sbb);
                    b.set(w, st(98, 0), 1, 1, 2, sbb);
                    b.set(w, st(44, (0) as u16), 1, 1, 3, sbb);
                    return true;
                }
            }
            Kind::Straight { left, right } => {
                if b.liquid_in(w, sbb) {
                    return false;
                } else {
                    b.fill_random(w, sbb, 0, 0, 0, 4, 4, 6, true, r, &mut stone);
                    entry_door(&b, w, sbb, door, 1, 1, 0);
                    entry_door(&b, w, sbb, 0, 1, 1, 6);
                    b.random_place(w, sbb, r, 0.1, 1, 2, 1, st(50, 5));
                    b.random_place(w, sbb, r, 0.1, 3, 2, 1, st(50, 5));
                    b.random_place(w, sbb, r, 0.1, 1, 2, 5, st(50, 5));
                    b.random_place(w, sbb, r, 0.1, 3, 2, 5, st(50, 5));
                    if *left {
                        b.fill(w, sbb, 0, 1, 2, 0, 3, 4, st(0, 0), st(0, 0), false);
                    }

                    if *right {
                        b.fill(w, sbb, 4, 1, 2, 4, 3, 4, st(0, 0), st(0, 0), false);
                    }

                    return true;
                }
            }
            Kind::StairsStraight => {
                if b.liquid_in(w, sbb) {
                    return false;
                } else {
                    b.fill_random(w, sbb, 0, 0, 0, 4, 10, 7, true, r, &mut stone);
                    entry_door(&b, w, sbb, door, 1, 7, 0);
                    entry_door(&b, w, sbb, 0, 1, 1, 7);
                    let i = b.meta(67, 2);

                    for j in 0..6 {
                        b.set(w, st(67, (i) as u16), 1, 6 - j, 1 + j, sbb);
                        b.set(w, st(67, (i) as u16), 2, 6 - j, 1 + j, sbb);
                        b.set(w, st(67, (i) as u16), 3, 6 - j, 1 + j, sbb);
                        if j < 5 {
                            b.set(w, st(98, 0), 1, 5 - j, 1 + j, sbb);
                            b.set(w, st(98, 0), 2, 5 - j, 1 + j, sbb);
                            b.set(w, st(98, 0), 3, 5 - j, 1 + j, sbb);
                        }
                    }

                    return true;
                }
            }
        }
    }
}

/// aqo MapGenStronghold — 3개, 거리 32, 퍼짐 3
pub struct MapGen {
    pub starts: JavaMap<Start<P>>,
    /// aqo.g 위치 (첫 canSpawn 때 한 번 계산)
    pub coords: Option<Vec<(i32, i32)>>,
    pub count: usize,
    pub distance: f64,
    pub spread: i32,
}

impl Default for MapGen {
    fn default() -> Self {
        MapGen {
            starts: JavaMap::default(),
            coords: None,
            count: 3,
            distance: 32.0,
            spread: 3,
        }
    }
}

/// WorldChunkManager.findBiomePosition (1/4 레이어)
fn find_biome_position(biomes: &mut Biomes, x: i32, z: i32, range: i32, ok: &dyn Fn(i32) -> bool, r: &mut R) -> Option<(i32, i32)> {
    let (i, j, k, l) = ((x - range) >> 2, (z - range) >> 2, (x + range) >> 2, (z + range) >> 2);
    let (w, h) = (k - i + 1, l - j + 1);
    let a = biomes.gen_layer.get_ints(i, j, w, h);
    let mut pos = None;
    let mut n = 0;
    for (m, &b) in a.iter().enumerate() {
        let m = m as i32;
        let (px, pz) = ((i + m % w) << 2, (j + m / w) << 2);
        if ok(b) && (pos.is_none() || r.next_int_n(n + 1) == 0) {
            pos = Some((px, pz));
            n += 1;
        }
    }
    pos
}

impl MapGen {
    /// aqo.a(int,int) canSpawnStructureAtCoords — 처음 부를 때 세 자리를 정한다
    fn can_spawn(&mut self, seed: i64, biomes: &mut Biomes, i: i32, j: i32) -> bool {
        if self.coords.is_none() {
            let mut r = R::new(seed);
            let mut d0 = r.next_double() * std::f64::consts::PI * 2.0;
            let mut k = 1;
            let mut v = Vec::new();
            // aqo.d: minHeight > 0 인 바이옴 (변이 포함)
            let ok = |id: i32| crate::biome::get(id).is_some_and(|b| b.min_h > 0.0);
            for l in 0..self.count {
                let d1 = (1.25 * k as f64 + r.next_double()) * (self.distance * k as f64);
                let mut i1 = (d0.cos() * d1).round() as i32;
                let mut j1 = (d0.sin() * d1).round() as i32;
                if let Some((x, z)) = find_biome_position(biomes, (i1 << 4) + 8, (j1 << 4) + 8, 112, &ok, &mut r) {
                    i1 = x >> 4;
                    j1 = z >> 4;
                }
                v.push((i1, j1));
                d0 += std::f64::consts::PI * 2.0 * k as f64 / self.spread as f64;
                if l as i32 == self.spread {
                    k += 2 + r.next_int_n(5);
                    self.spread += 1 + r.next_int_n(2);
                }
            }
            self.coords = Some(v);
        }
        self.coords.as_ref().unwrap().contains(&(i, j))
    }

    /// aqq.a recursiveGenerate (aqo.b: 포털 방이 나올 때까지 같은 rand 로 다시)
    pub fn recursive(&mut self, r: &mut R, seed: i64, sea: i32, biomes: &mut Biomes, i: i32, j: i32) {
        let key = chunk_key(i, j);
        if self.starts.contains(key) {
            return;
        }
        r.next_int();
        if self.can_spawn(seed, biomes, i, j) {
            loop {
                let (s, portal) = try_start(r, i, j, sea);
                if !s.pieces.is_empty() && portal {
                    self.starts.insert(key, s);
                    break;
                }
            }
        }
    }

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
}
