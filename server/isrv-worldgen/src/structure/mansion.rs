//! ---- fix12s-struct ---- 1.12 삼림 대저택 (정품 bcc MapGenWoodlandMansion · bcc.a Start · bcd WoodlandMansionPieces).
//! 틀은 `mansion/*.nbt` (실행 때 정품 jar 에서 — template.rs). 쓰는 틀이 하나라도 없으면 그 저택은 짓지 않는다.
//!
//! 이름 대조 (bcd): g SimpleGrid · c Grid(배치도) · d Placer · e 벽 걷기 상태 · b 방 모음(a 1층 · f 2층 · h 3층) · i 조각(bbz).
//! 같은 이름 지역 변수가 겹친 곳(fa 둘·격자 둘)은 javap 슬롯으로 갈랐다 (레인 문서).

use super::endcity::{loot_chest, EntSpawn, FastMap};
use super::template::{self, Mirror, Nbt, Place, Rot, TPiece, Template};
use super::{chunk_key, Facing, BB, R};
use crate::blocks::{id_of, st, AIR, CHEST, COBBLESTONE, FLOWING_LAVA, FLOWING_WATER, LAVA, WATER};
use crate::primer::Primer;
use crate::WorldAccess;
use std::sync::Arc;
use Facing::*;

/// fa.c.a HORIZONTAL 반복 순서 (N, E, S, W)
const HORIZ: [Facing; 4] = [North, East, South, West];

/// bcd.e 의 방향 칸: 가로 넷 + 위(fa.b — 2×2 비밀방·1×2 계단방 표시)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Dir {
    H(Facing),
    Up,
}

fn is(d: Option<Dir>, f: Facing) -> bool {
    d == Some(Dir::H(f))
}

type P = (i32, i32, i32);

fn off(p: P, f: Facing, n: i32) -> P {
    (p.0 + f.dx() * n, p.1, p.2 + f.dz() * n)
}
fn up(p: P, n: i32) -> P {
    (p.0, p.1 + n, p.2)
}

// ───────── bcd.g SimpleGrid ─────────

#[derive(Clone)]
struct Grid {
    a: Vec<i32>,
    w: i32,
    h: i32,
    def: i32,
}

impl Grid {
    fn new(w: i32, h: i32, def: i32) -> Grid {
        Grid { a: vec![0; (w * h) as usize], w, h, def }
    }
    fn set(&mut self, x: i32, y: i32, v: i32) {
        if x >= 0 && x < self.w && y >= 0 && y < self.h {
            self.a[(x * self.h + y) as usize] = v;
        }
    }
    fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, v: i32) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.set(x, y, v);
            }
        }
    }
    fn get(&self, x: i32, y: i32) -> i32 {
        if x >= 0 && x < self.w && y >= 0 && y < self.h {
            self.a[(x * self.h + y) as usize]
        } else {
            self.def
        }
    }
    fn set_if(&mut self, x: i32, y: i32, old: i32, v: i32) {
        if self.get(x, y) == old {
            self.set(x, y, v);
        }
    }
    /// g.b(int,int,int) edgesTo
    fn edges_to(&self, x: i32, y: i32, v: i32) -> bool {
        self.get(x - 1, y) == v || self.get(x + 1, y) == v || self.get(x, y + 1) == v || self.get(x, y - 1) == v
    }
}

/// c.a(g,int,int) isHouse
fn is_house(g: &Grid, x: i32, y: i32) -> bool {
    matches!(g.get(x, y), 1..=4)
}

/// Collections.shuffle(list, rnd)
fn shuffle<T>(v: &mut [T], r: &mut R) {
    for i in (2..=v.len()).rev() {
        let j = r.next_int_n(i as i32) as usize;
        v.swap(i - 1, j);
    }
}

// ───────── bcd.c 배치도 ─────────

struct Layout {
    base: Grid,
    third: Grid,
    floors: [Grid; 3],
    sx: i32,
    sy: i32,
}

impl Layout {
    fn new(r: &mut R) -> Layout {
        let (e, f) = (7, 4);
        let mut base = Grid::new(11, 11, 5);
        base.fill(e, f, e + 1, f + 1, 3);
        base.fill(e - 1, f, e - 1, f + 1, 2);
        base.fill(e + 2, f - 2, e + 3, f + 3, 5);
        base.fill(e + 1, f - 2, e + 1, f - 1, 1);
        base.fill(e + 1, f + 2, e + 1, f + 3, 1);
        base.set(e - 1, f - 1, 1);
        base.set(e - 1, f + 2, 1);
        base.fill(0, 0, 11, 1, 5);
        base.fill(0, 9, 11, 11, 5);
        corridor(&mut base, r, e, f - 2, West, 6);
        corridor(&mut base, r, e, f + 3, West, 6);
        corridor(&mut base, r, e - 2, f - 1, West, 3);
        corridor(&mut base, r, e - 2, f + 2, West, 3);
        while clean_edges(&mut base) {}
        let mut l = Layout { third: Grid::new(base.w, base.h, 5), floors: [Grid::new(11, 11, 5), Grid::new(11, 11, 5), Grid::new(11, 11, 5)], base, sx: e, sy: f };
        identify_rooms(&l.base, &mut l.floors[0], r);
        identify_rooms(&l.base, &mut l.floors[1], r);
        l.floors[0].fill(e + 1, f, e + 1, f + 1, 8388608);
        l.floors[1].fill(e + 1, f, e + 1, f + 1, 8388608);
        l.third = Grid::new(l.base.w, l.base.h, 5);
        l.setup_third(r);
        let third = l.third.clone();
        identify_rooms(&third, &mut l.floors[2], r);
        l
    }

    /// c.a(g,int,int,int,int) isRoomId (첫 칸 격자는 안 씀)
    fn is_room_id(&self, x: i32, y: i32, floor: usize, id: i32) -> bool {
        (self.floors[floor].get(x, y) & 65535) == id
    }

    /// c.b(…) get1x2RoomDirection
    fn dir_1x2(&self, x: i32, y: i32, floor: usize, id: i32) -> Option<Facing> {
        HORIZ.into_iter().find(|f| self.is_room_id(x + f.dx(), y + f.dz(), floor, id))
    }

    /// c.b() setupThirdFloor
    fn setup_third(&mut self, r: &mut R) {
        let mut list = Vec::new();
        for i in 0..self.third.h {
            for j in 0..self.third.w {
                let k = self.floors[1].get(j, i);
                if k & 983040 == 131072 && k & 2097152 == 2097152 {
                    list.push((j, i));
                }
            }
        }
        let (w, h) = (self.third.w, self.third.h);
        if list.is_empty() {
            self.third.fill(0, 0, w, h, 5);
            return;
        }
        let (tx, ty) = list[r.next_int_n(list.len() as i32) as usize];
        let l1 = self.floors[1].get(tx, ty);
        self.floors[1].set(tx, ty, l1 | 4194304);
        // 정품은 null 이면 NPE — 2097152 표시가 있는 1×2 방이라 늘 짝이 있다
        let fa = self.dir_1x2(tx, ty, 1, l1 & 65535).unwrap_or(North);
        let (i2, i1) = (tx + fa.dx(), ty + fa.dz());
        for j1 in 0..h {
            for k1 in 0..w {
                if !is_house(&self.base, k1, j1) {
                    self.third.set(k1, j1, 5);
                } else if k1 == tx && j1 == ty {
                    self.third.set(k1, j1, 3);
                } else if k1 == i2 && j1 == i1 {
                    self.third.set(k1, j1, 3);
                    self.floors[2].set(k1, j1, 8388608);
                }
            }
        }
        let list1: Vec<Facing> = HORIZ.into_iter().filter(|f| self.third.get(i2 + f.dx(), i1 + f.dz()) == 0).collect();
        if list1.is_empty() {
            self.third.fill(0, 0, w, h, 5);
            self.floors[1].set(tx, ty, l1);
        } else {
            let f = list1[r.next_int_n(list1.len() as i32) as usize];
            corridor(&mut self.third, r, i2 + f.dx(), i1 + f.dz(), f, 4);
            while clean_edges(&mut self.third) {}
        }
    }
}

/// c.a(g,int,int,fa,int) recursiveCorridor
fn corridor(g: &mut Grid, r: &mut R, x: i32, y: i32, f: Facing, len: i32) {
    if len <= 0 {
        return;
    }
    g.set(x, y, 1);
    g.set_if(x + f.dx(), y + f.dz(), 0, 1);
    for _ in 0..8 {
        let f2 = Facing::from_horizontal(r.next_int_n(4));
        if f2 != f.opposite() && (f2 != East || !r.next_bool()) {
            let (j, k) = (x + f.dx(), y + f.dz());
            if g.get(j + f2.dx(), k + f2.dz()) == 0 && g.get(j + f2.dx() * 2, k + f2.dz() * 2) == 0 {
                corridor(g, r, x + f.dx() + f2.dx(), y + f.dz() + f2.dz(), f2, len - 1);
                break;
            }
        }
    }
    let a = f.rotate_y();
    let b = f.rotate_ccw();
    g.set_if(x + a.dx(), y + a.dz(), 0, 2);
    g.set_if(x + b.dx(), y + b.dz(), 0, 2);
    g.set_if(x + f.dx() + a.dx(), y + f.dz() + a.dz(), 0, 2);
    g.set_if(x + f.dx() + b.dx(), y + f.dz() + b.dz(), 0, 2);
    g.set_if(x + f.dx() * 2, y + f.dz() * 2, 0, 2);
    g.set_if(x + a.dx() * 2, y + a.dz() * 2, 0, 2);
    g.set_if(x + b.dx() * 2, y + b.dz() * 2, 0, 2);
}

/// c.a(g) cleanEdges
fn clean_edges(g: &mut Grid) -> bool {
    let mut flag = false;
    for i in 0..g.h {
        for j in 0..g.w {
            if g.get(j, i) == 0 {
                let k = [is_house(g, j + 1, i), is_house(g, j - 1, i), is_house(g, j, i + 1), is_house(g, j, i - 1)].iter().filter(|b| **b).count();
                if k >= 3 {
                    g.set(j, i, 2);
                    flag = true;
                } else if k == 2 {
                    let l = [is_house(g, j + 1, i + 1), is_house(g, j - 1, i + 1), is_house(g, j + 1, i - 1), is_house(g, j - 1, i - 1)].iter().filter(|b| **b).count();
                    if l <= 1 {
                        g.set(j, i, 2);
                        flag = true;
                    }
                }
            }
        }
    }
    flag
}

/// c.a(g,g) identifyRooms — 검사 ==0 은 층 격자, ==2·edgesTo 는 바탕 격자 (javap aload_2/aload_1)
fn identify_rooms(grid: &Grid, fl: &mut Grid, r: &mut R) {
    let mut list = Vec::new();
    for i in 0..grid.h {
        for j in 0..grid.w {
            if grid.get(j, i) == 2 {
                list.push((j, i));
            }
        }
    }
    shuffle(&mut list, r);
    let mut k3 = 10;
    for (k, l) in list {
        if fl.get(k, l) != 0 {
            continue;
        }
        let (mut i1, mut j1, mut k1, mut l1, mut i2) = (k, k, l, l, 65536);
        let free = |fl: &Grid, x: i32, y: i32| fl.get(x, y) == 0;
        let two = |x: i32, y: i32| grid.get(x, y) == 2;
        if free(fl, k + 1, l) && free(fl, k, l + 1) && free(fl, k + 1, l + 1) && two(k + 1, l) && two(k, l + 1) && two(k + 1, l + 1) {
            j1 = k + 1;
            l1 = l + 1;
            i2 = 262144;
        } else if free(fl, k - 1, l) && free(fl, k, l + 1) && free(fl, k - 1, l + 1) && two(k - 1, l) && two(k, l + 1) && two(k - 1, l + 1) {
            i1 = k - 1;
            l1 = l + 1;
            i2 = 262144;
        } else if free(fl, k - 1, l) && free(fl, k, l - 1) && free(fl, k - 1, l - 1) && two(k - 1, l) && two(k, l - 1) && two(k - 1, l - 1) {
            i1 = k - 1;
            k1 = l - 1;
            i2 = 262144;
        } else if free(fl, k + 1, l) && two(k + 1, l) {
            j1 = k + 1;
            i2 = 131072;
        } else if free(fl, k, l + 1) && two(k, l + 1) {
            l1 = l + 1;
            i2 = 131072;
        } else if free(fl, k - 1, l) && two(k - 1, l) {
            i1 = k - 1;
            i2 = 131072;
        } else if free(fl, k, l - 1) && two(k, l - 1) {
            k1 = l - 1;
            i2 = 131072;
        }
        let mut j2 = if r.next_bool() { i1 } else { j1 };
        let mut k2 = if r.next_bool() { k1 } else { l1 };
        let mut l2 = 2097152;
        let sw = |v: i32, a: i32, b: i32| if v == a { b } else { a };
        if !grid.edges_to(j2, k2, 1) {
            j2 = sw(j2, i1, j1);
            k2 = sw(k2, k1, l1);
            if !grid.edges_to(j2, k2, 1) {
                k2 = sw(k2, k1, l1);
                if !grid.edges_to(j2, k2, 1) {
                    j2 = sw(j2, i1, j1);
                    k2 = sw(k2, k1, l1);
                    if !grid.edges_to(j2, k2, 1) {
                        l2 = 0;
                        j2 = i1;
                        k2 = k1;
                    }
                }
            }
        }
        for i3 in k1..=l1 {
            for j3 in i1..=j1 {
                if j3 == j2 && i3 == k2 {
                    fl.set(j3, i3, 1048576 | l2 | i2 | k3);
                } else {
                    fl.set(j3, i3, i2 | k3);
                }
            }
        }
        k3 += 1;
    }
}

// ───────── bcd.b 방 모음 ─────────

#[derive(Clone, Copy, PartialEq)]
enum Rooms {
    First,
    /// 2층(f)·3층(h extends f)
    Second,
}

impl Rooms {
    fn n(r: &mut R, s: &str, k: i32) -> String {
        format!("{s}{}", r.next_int_n(k) + 1)
    }
    fn get_1x1(self, r: &mut R) -> String {
        match self {
            Rooms::First => Self::n(r, "1x1_a", 5),
            Rooms::Second => Self::n(r, "1x1_b", 4),
        }
    }
    fn get_1x1_secret(self, r: &mut R) -> String {
        Self::n(r, "1x1_as", 4)
    }
    fn get_1x2_side(self, r: &mut R, stairs: bool) -> String {
        match self {
            Rooms::First => Self::n(r, "1x2_a", 9),
            Rooms::Second if stairs => "1x2_c_stairs".into(),
            Rooms::Second => Self::n(r, "1x2_c", 4),
        }
    }
    fn get_1x2_front(self, r: &mut R, stairs: bool) -> String {
        match self {
            Rooms::First => Self::n(r, "1x2_b", 5),
            Rooms::Second if stairs => "1x2_d_stairs".into(),
            Rooms::Second => Self::n(r, "1x2_d", 5),
        }
    }
    fn get_1x2_secret(self, r: &mut R) -> String {
        match self {
            Rooms::First => Self::n(r, "1x2_s", 2),
            Rooms::Second => Self::n(r, "1x2_se", 1),
        }
    }
    fn get_2x2(self, r: &mut R) -> String {
        match self {
            Rooms::First => Self::n(r, "2x2_a", 4),
            Rooms::Second => Self::n(r, "2x2_b", 5),
        }
    }
    fn get_2x2_secret(self) -> String {
        "2x2_s1".into()
    }
}

// ───────── bcd.d Placer ─────────

/// bcd.e 벽 걷기 (a 돌림 · b 자리 · c 틀 이름)
struct Walk {
    rot: Rot,
    pos: P,
    name: &'static str,
}

/// 조각 하나 (bcd.i 생성자 인수) — 틀은 나중에 붙인다
pub struct Spec {
    pub name: String,
    pub pos: P,
    pub rot: Rot,
    pub mirror: Mirror,
}

struct Placer<'a> {
    r: &'a mut R,
    out: Vec<Spec>,
    sx: i32,
    sy: i32,
}

impl Placer<'_> {
    fn add(&mut self, name: &str, pos: P, rot: Rot) {
        self.add_m(name, pos, rot, Mirror::None);
    }
    fn add_m(&mut self, name: &str, pos: P, rot: Rot, mirror: Mirror) {
        self.out.push(Spec { name: name.to_string(), pos, rot, mirror });
    }
    /// 격자 칸 (j 가로, i 세로) 의 세계 자리
    fn cell(&self, base: P, rot: Rot, i: i32, j: i32, ex: i32) -> P {
        let p = off(base, rot.facing(South), 8 + (i - self.sy) * 8);
        off(p, rot.facing(East), ex + (j - self.sx) * 8)
    }

    /// d.a(et, atm, List, c) createMansion
    fn create(&mut self, pos: P, rot: Rot, g: &Layout) {
        let mut e = Walk { rot, pos, name: "wall_flat" };
        self.entrance(&mut e);
        let mut ex = Walk { rot: e.rot, pos: up(e.pos, 8), name: "wall_window" };
        let (base, third) = (&g.base, &g.third);
        self.sx = g.sx + 1;
        self.sy = g.sy + 1;
        let (i, j) = (g.sx + 1, g.sy);
        let (sx, sy) = (self.sx, self.sy);
        self.outer_walls(&mut e, base, South, sx, sy, i, j);
        self.outer_walls(&mut ex, base, South, sx, sy, i, j);
        let mut exx = Walk { rot: e.rot, pos: up(e.pos, 19), name: "wall_window" };
        let mut flag = false;
        let mut k = 0;
        while k < third.h && !flag {
            let mut l = third.w - 1;
            while l >= 0 && !flag {
                if is_house(third, l, k) {
                    exx.pos = off(exx.pos, rot.facing(South), 8 + (k - self.sy) * 8);
                    exx.pos = off(exx.pos, rot.facing(East), (l - self.sx) * 8);
                    self.wall_piece(&mut exx);
                    self.outer_walls(&mut exx, third, South, l, k, l, k);
                    flag = true;
                }
                l -= 1;
            }
            k += 1;
        }
        self.roof(up(pos, 16), rot, base, Some(third));
        self.roof(up(pos, 27), rot, third, None);
        let rooms = [Rooms::First, Rooms::Second, Rooms::Second];
        for l2 in 0..3usize {
            let etx = up(pos, 8 * l2 as i32 + if l2 == 2 { 3 } else { 0 });
            let fl = &g.floors[l2];
            let gr = if l2 == 2 { third } else { base };
            let s = if l2 == 0 { "carpet_south" } else { "carpet_south_2" };
            let s1 = if l2 == 0 { "carpet_west" } else { "carpet_west_2" };
            let mark = |x: i32, y: i32| gr.get(x, y) == 1 || fl.get(x, y) & 8388608 == 8388608;
            for i1 in 0..gr.h {
                for j1 in 0..gr.w {
                    if gr.get(j1, i1) == 1 {
                        let p = self.cell(etx, rot, i1, j1, 0);
                        self.add("corridor_floor", p, rot);
                        if mark(j1, i1 - 1) {
                            self.add("carpet_north", up(off(p, rot.facing(East), 1), 1), rot);
                        }
                        if mark(j1 + 1, i1) {
                            self.add("carpet_east", up(off(off(p, rot.facing(South), 1), rot.facing(East), 5), 1), rot);
                        }
                        if mark(j1, i1 + 1) {
                            self.add(s, off(off(p, rot.facing(South), 5), rot.facing(West), 1), rot);
                        }
                        if mark(j1 - 1, i1) {
                            self.add(s1, off(off(p, rot.facing(West), 1), rot.facing(North), 1), rot);
                        }
                    }
                }
            }
            let s2 = if l2 == 0 { "indoors_wall" } else { "indoors_wall_2" };
            let s3 = if l2 == 0 { "indoors_door" } else { "indoors_door_2" };
            for k1 in 0..gr.h {
                for l1 in 0..gr.w {
                    let mut flag1 = l2 == 2 && gr.get(l1, k1) == 3;
                    if gr.get(l1, k1) != 2 && !flag1 {
                        continue;
                    }
                    let i2 = fl.get(l1, k1);
                    let j2 = i2 & 983040;
                    let k2 = i2 & 65535;
                    flag1 = flag1 && i2 & 8388608 == 8388608;
                    let mut list1 = Vec::new();
                    if i2 & 2097152 == 2097152 {
                        for f in HORIZ {
                            if gr.get(l1 + f.dx(), k1 + f.dz()) == 1 {
                                list1.push(f);
                            }
                        }
                    }
                    let fax = if !list1.is_empty() {
                        Some(Dir::H(list1[self.r.next_int_n(list1.len() as i32) as usize]))
                    } else if i2 & 1048576 == 1048576 {
                        Some(Dir::Up)
                    } else {
                        None
                    };
                    let p = self.cell(etx, rot, k1, l1, -1);
                    if is_house(gr, l1 - 1, k1) && !g.is_room_id(l1 - 1, k1, l2, k2) {
                        self.add(if is(fax, West) { s3 } else { s2 }, p, rot);
                    }
                    if gr.get(l1 + 1, k1) == 1 && !flag1 {
                        self.add(if is(fax, East) { s3 } else { s2 }, off(p, rot.facing(East), 8), rot);
                    }
                    if is_house(gr, l1, k1 + 1) && !g.is_room_id(l1, k1 + 1, l2, k2) {
                        let q = off(off(p, rot.facing(South), 7), rot.facing(East), 7);
                        self.add(if is(fax, South) { s3 } else { s2 }, q, rot.add(Rot::Cw90));
                    }
                    if gr.get(l1, k1 - 1) == 1 && !flag1 {
                        let q = off(off(p, rot.facing(North), 1), rot.facing(East), 7);
                        self.add(if is(fax, North) { s3 } else { s2 }, q, rot.add(Rot::Cw90));
                    }
                    let rm = rooms[l2];
                    if j2 == 65536 {
                        self.room_1x1(p, rot, fax, rm);
                    } else if j2 == 131072 && fax.is_some() {
                        let front = g.dir_1x2(l1, k1, l2, k2);
                        let stairs = i2 & 4194304 == 4194304;
                        self.room_1x2(p, rot, front, fax.unwrap(), rm, stairs);
                    } else if j2 == 262144 && fax.is_some() && fax != Some(Dir::Up) {
                        let Some(Dir::H(side)) = fax else { unreachable!() };
                        let mut front = side.rotate_y();
                        if !g.is_room_id(l1 + front.dx(), k1 + front.dz(), l2, k2) {
                            front = front.opposite();
                        }
                        self.room_2x2(p, rot, front, side, rm);
                    } else if j2 == 262144 && fax == Some(Dir::Up) {
                        self.room_2x2_secret(p, rot, rm);
                    }
                }
            }
        }
    }

    /// d.a(List, e, g, fa, int×4) traverseOuterWalls
    #[allow(clippy::too_many_arguments)]
    fn outer_walls(&mut self, e: &mut Walk, g: &Grid, f: Facing, i: i32, j: i32, k: i32, l: i32) {
        let (mut i1, mut j1) = (i, j);
        let start = f;
        let mut cur = f;
        loop {
            if !is_house(g, i1 + cur.dx(), j1 + cur.dz()) {
                self.turn(e);
                cur = cur.rotate_y();
                if i1 != k || j1 != l || start != cur {
                    self.wall_piece(e);
                }
            } else if is_house(g, i1 + cur.dx(), j1 + cur.dz()) && is_house(g, i1 + cur.dx() + cur.rotate_ccw().dx(), j1 + cur.dz() + cur.rotate_ccw().dz()) {
                self.inner_turn(e);
                i1 += cur.dx();
                j1 += cur.dz();
                cur = cur.rotate_ccw();
            } else {
                i1 += cur.dx();
                j1 += cur.dz();
                if i1 != k || j1 != l || start != cur {
                    self.wall_piece(e);
                }
            }
            if !(i1 != k || j1 != l || start != cur) {
                break;
            }
        }
    }

    /// d.a(List, et, atm, g, g) createRoof (둘째 덩이도 바탕 격자 칸을 본다 — javap aload_4)
    fn roof(&mut self, pos: P, rot: Rot, g: &Grid, upper: Option<&Grid>) {
        let (e, w, s, n) = (rot.facing(East), rot.facing(West), rot.facing(South), rot.facing(North));
        for i in 0..g.h {
            for j in 0..g.w {
                let p = self.cell(pos, rot, i, j, 0);
                let flag = upper.is_some_and(|u| is_house(u, j, i));
                if is_house(g, j, i) && !flag {
                    self.add("roof", up(p, 3), rot);
                    if !is_house(g, j + 1, i) {
                        self.add("roof_front", off(p, e, 6), rot);
                    }
                    if !is_house(g, j - 1, i) {
                        self.add("roof_front", off(off(p, e, 0), s, 7), rot.add(Rot::Cw180));
                    }
                    if !is_house(g, j, i - 1) {
                        self.add("roof_front", off(p, w, 1), rot.add(Rot::Ccw90));
                    }
                    if !is_house(g, j, i + 1) {
                        self.add("roof_front", off(off(p, e, 6), s, 6), rot.add(Rot::Cw90));
                    }
                }
            }
        }
        if let Some(u) = upper {
            for k in 0..g.h {
                for i1 in 0..g.w {
                    let p = self.cell(pos, rot, k, i1, 0);
                    let flag1 = is_house(u, i1, k);
                    if is_house(g, i1, k) && flag1 {
                        if !is_house(g, i1 + 1, k) {
                            self.add("small_wall", off(p, e, 7), rot);
                        }
                        if !is_house(g, i1 - 1, k) {
                            self.add("small_wall", off(off(p, w, 1), s, 6), rot.add(Rot::Cw180));
                        }
                        if !is_house(g, i1, k - 1) {
                            self.add("small_wall", off(off(p, w, 0), n, 1), rot.add(Rot::Ccw90));
                        }
                        if !is_house(g, i1, k + 1) {
                            self.add("small_wall", off(off(p, e, 6), s, 7), rot.add(Rot::Cw90));
                        }
                        if !is_house(g, i1 + 1, k) {
                            if !is_house(g, i1, k - 1) {
                                self.add("small_wall_corner", off(off(p, e, 7), n, 2), rot);
                            }
                            if !is_house(g, i1, k + 1) {
                                self.add("small_wall_corner", off(off(p, e, 8), s, 7), rot.add(Rot::Cw90));
                            }
                        }
                        if !is_house(g, i1 - 1, k) {
                            if !is_house(g, i1, k - 1) {
                                self.add("small_wall_corner", off(off(p, w, 2), n, 1), rot.add(Rot::Ccw90));
                            }
                            if !is_house(g, i1, k + 1) {
                                self.add("small_wall_corner", off(off(p, w, 1), s, 8), rot.add(Rot::Cw180));
                            }
                        }
                    }
                }
            }
        }
        for l in 0..g.h {
            for j1 in 0..g.w {
                let p = self.cell(pos, rot, l, j1, 0);
                let flag2 = upper.is_some_and(|u| is_house(u, j1, l));
                if !(is_house(g, j1, l) && !flag2) {
                    continue;
                }
                if !is_house(g, j1 + 1, l) {
                    let q = off(p, e, 6);
                    if !is_house(g, j1, l + 1) {
                        self.add("roof_corner", off(q, s, 6), rot);
                    } else if is_house(g, j1 + 1, l + 1) {
                        self.add("roof_inner_corner", off(q, s, 5), rot);
                    }
                    if !is_house(g, j1, l - 1) {
                        self.add("roof_corner", q, rot.add(Rot::Ccw90));
                    } else if is_house(g, j1 + 1, l - 1) {
                        self.add("roof_inner_corner", off(off(p, e, 9), n, 2), rot.add(Rot::Cw90));
                    }
                }
                if !is_house(g, j1 - 1, l) {
                    let q = off(off(p, e, 0), s, 0);
                    if !is_house(g, j1, l + 1) {
                        self.add("roof_corner", off(q, s, 6), rot.add(Rot::Cw90));
                    } else if is_house(g, j1 - 1, l + 1) {
                        self.add("roof_inner_corner", off(off(q, s, 8), w, 3), rot.add(Rot::Ccw90));
                    }
                    if !is_house(g, j1, l - 1) {
                        self.add("roof_corner", q, rot.add(Rot::Cw180));
                    } else if is_house(g, j1 - 1, l - 1) {
                        self.add("roof_inner_corner", off(q, s, 1), rot.add(Rot::Cw180));
                    }
                }
            }
        }
    }

    /// d.a(List, e) entrance
    fn entrance(&mut self, e: &mut Walk) {
        let f = e.rot.facing(West);
        self.add("entrance", off(e.pos, f, 9), e.rot);
        e.pos = off(e.pos, e.rot.facing(South), 16);
    }
    /// d.b(List, e) traverseWallPiece
    fn wall_piece(&mut self, e: &mut Walk) {
        self.add(e.name, off(e.pos, e.rot.facing(East), 7), e.rot);
        e.pos = off(e.pos, e.rot.facing(South), 8);
    }
    /// d.c(List, e) traverseTurn
    fn turn(&mut self, e: &mut Walk) {
        e.pos = off(e.pos, e.rot.facing(South), -1);
        self.add("wall_corner", e.pos, e.rot);
        e.pos = off(e.pos, e.rot.facing(South), -7);
        e.pos = off(e.pos, e.rot.facing(West), -6);
        e.rot = e.rot.add(Rot::Cw90);
    }
    /// d.d(List, e) traverseInnerTurn
    fn inner_turn(&mut self, e: &mut Walk) {
        e.pos = off(e.pos, e.rot.facing(South), 6);
        e.pos = off(e.pos, e.rot.facing(East), 8);
        e.rot = e.rot.add(Rot::Ccw90);
    }

    /// d.a(List, et, atm, fa, b) addRoom1x1
    fn room_1x1(&mut self, p: P, rot: Rot, fax: Option<Dir>, rm: Rooms) {
        let mut r2 = Rot::None;
        let mut s = rm.get_1x1(self.r);
        if !is(fax, East) {
            if is(fax, North) {
                r2 = r2.add(Rot::Ccw90);
            } else if is(fax, West) {
                r2 = r2.add(Rot::Cw180);
            } else if is(fax, South) {
                r2 = r2.add(Rot::Cw90);
            } else {
                s = rm.get_1x1_secret(self.r);
            }
        }
        let z = template::zero_pos((1, 0, 0), Mirror::None, r2, 7, 7);
        let r2 = r2.add(rot);
        let z = template::transform_pos(z, Mirror::None, rot);
        self.add(&s, (p.0 + z.0, p.1, p.2 + z.2), r2);
    }

    /// d.a(List, et, atm, fa 앞, fa 옆, b, boolean) addRoom1x2 — 비교는 (옆, 앞) 순 (javap aload 5 → 4)
    fn room_1x2(&mut self, p: P, rot: Rot, front: Option<Facing>, side: Dir, rm: Rooms, stairs: bool) {
        let (e, s, w, n) = (rot.facing(East), rot.facing(South), rot.facing(West), rot.facing(North));
        let fr = |f: Facing| front == Some(f);
        let sd = |f: Facing| side == Dir::H(f);
        let r = &mut *self.r;
        let (name, pos, ro, mi) = if sd(East) && fr(South) {
            (rm.get_1x2_side(r, stairs), off(p, e, 1), rot, Mirror::None)
        } else if sd(East) && fr(North) {
            (rm.get_1x2_side(r, stairs), off(off(p, e, 1), s, 6), rot, Mirror::LeftRight)
        } else if sd(West) && fr(North) {
            (rm.get_1x2_side(r, stairs), off(off(p, e, 7), s, 6), rot.add(Rot::Cw180), Mirror::None)
        } else if sd(West) && fr(South) {
            (rm.get_1x2_side(r, stairs), off(p, e, 7), rot, Mirror::FrontBack)
        } else if sd(South) && fr(East) {
            (rm.get_1x2_side(r, stairs), off(p, e, 1), rot.add(Rot::Cw90), Mirror::LeftRight)
        } else if sd(South) && fr(West) {
            (rm.get_1x2_side(r, stairs), off(p, e, 7), rot.add(Rot::Cw90), Mirror::None)
        } else if sd(North) && fr(West) {
            (rm.get_1x2_side(r, stairs), off(off(p, e, 7), s, 6), rot.add(Rot::Cw90), Mirror::FrontBack)
        } else if sd(North) && fr(East) {
            (rm.get_1x2_side(r, stairs), off(off(p, e, 1), s, 6), rot.add(Rot::Ccw90), Mirror::None)
        } else if sd(South) && fr(North) {
            (rm.get_1x2_front(r, stairs), off(off(p, e, 1), n, 8), rot, Mirror::None)
        } else if sd(North) && fr(South) {
            (rm.get_1x2_front(r, stairs), off(off(p, e, 7), s, 14), rot.add(Rot::Cw180), Mirror::None)
        } else if sd(West) && fr(East) {
            (rm.get_1x2_front(r, stairs), off(p, e, 15), rot.add(Rot::Cw90), Mirror::None)
        } else if sd(East) && fr(West) {
            (rm.get_1x2_front(r, stairs), off(off(p, w, 7), s, 6), rot.add(Rot::Ccw90), Mirror::None)
        } else if side == Dir::Up && fr(East) {
            (rm.get_1x2_secret(r), off(p, e, 15), rot.add(Rot::Cw90), Mirror::None)
        } else if side == Dir::Up && fr(South) {
            (rm.get_1x2_secret(r), off(off(p, e, 1), n, 0), rot, Mirror::None)
        } else {
            return;
        };
        self.add_m(&name, pos, ro, mi);
    }

    /// d.a(List, et, atm, fa 앞, fa 옆, b) addRoom2x2 — 비교는 (옆, 앞) 순
    fn room_2x2(&mut self, p: P, rot: Rot, front: Facing, side: Facing, rm: Rooms) {
        let (mut i, mut j, mut ro, mut mi) = (0, 0, rot, Mirror::None);
        match (side, front) {
            (East, South) => i = -7,
            (East, North) => {
                i = -7;
                j = 6;
                mi = Mirror::LeftRight;
            }
            (North, East) => {
                i = 1;
                j = 14;
                ro = rot.add(Rot::Ccw90);
            }
            (North, West) => {
                i = 7;
                j = 14;
                ro = rot.add(Rot::Ccw90);
                mi = Mirror::LeftRight;
            }
            (South, West) => {
                i = 7;
                j = -8;
                ro = rot.add(Rot::Cw90);
            }
            (South, East) => {
                i = 1;
                j = -8;
                ro = rot.add(Rot::Cw90);
                mi = Mirror::LeftRight;
            }
            (West, North) => {
                i = 15;
                j = 6;
                ro = rot.add(Rot::Cw180);
            }
            (West, South) => {
                i = 15;
                mi = Mirror::FrontBack;
            }
            _ => {}
        }
        let q = off(off(p, rot.facing(East), i), rot.facing(South), j);
        let name = rm.get_2x2(self.r);
        self.add_m(&name, q, ro, mi);
    }

    /// d.a(List, et, atm, b) addRoom2x2Secret
    fn room_2x2_secret(&mut self, p: P, rot: Rot, rm: Rooms) {
        self.add_m(&rm.get_2x2_secret(), off(p, rot.facing(East), 1), rot, Mirror::None);
    }
}

/// bcd.a(bcg, et, atm, List, Random) generateMansion → 조각 목록 (틀 붙이기 전)
pub fn layout(pos: P, rot: Rot, r: &mut R) -> Vec<Spec> {
    let g = Layout::new(r);
    let mut p = Placer { r, out: Vec::new(), sx: 0, sy: 0 };
    p.create(pos, rot, &g);
    p.out
}

// ───────── bcc MapGenWoodlandMansion ─────────

/// bcc.a 바이옴 목록: 어두운 숲 29 · 어두운 숲 M 157
pub const BIOMES: [i32; 2] = [29, 157];

/// bcc.a Start
pub struct Start {
    pub cx: i32,
    pub cz: i32,
    pub pieces: Vec<TPiece>,
    pub bb: BB,
    pub valid: bool,
}

#[derive(Default)]
pub struct MapGen {
    pub starts: FastMap<Start>,
    /// 세울 소환사·변명자 (Structures 가 모은다)
    pub ents: Vec<EntSpawn>,
    /// 이번 provide 에서 마지막으로 만든 시작점 청크 (정품 aze.D 덮어쓰기 — lib.rs gen_chunk)
    pub last_new: Option<(i32, i32)>,
}

/// bcc.a(int,int) 의 격자 부분 (간격 80, 떨어짐 20, 소금 10387319, 삼각)
pub fn grid_pick(seed: i64, cx: i32, cz: i32) -> bool {
    let (mut x, mut z) = (cx, cz);
    if x < 0 {
        x -= 79;
    }
    if z < 0 {
        z -= 79;
    }
    let (mut k, mut l) = (x / 80, z / 80);
    let mut r = R::new((k as i64).wrapping_mul(341873128712).wrapping_add((l as i64).wrapping_mul(132897987541)).wrapping_add(seed).wrapping_add(10387319));
    k *= 80;
    l *= 80;
    k += (r.next_int_n(60) + r.next_int_n(60)) / 2;
    l += (r.next_int_n(60) + r.next_int_n(60)) / 2;
    cx == k && cz == l
}

/// bcc.a(int,int) canSpawnStructureAtCoords
pub fn can_spawn(seed: i64, biomes: &mut crate::overworld::Biomes, cx: i32, cz: i32) -> bool {
    grid_pick(seed, cx, cz) && super::monument::viable(biomes, cx * 16 + 8, cz * 16 + 8, 32, &BIOMES)
}

/// ayw.a(x,z) findGroundBlockIdx
fn ground(p: &Primer, x: i32, z: i32) -> i32 {
    (0..256).rev().find(|&y| p.get(x, y, z) != AIR).unwrap_or(0)
}

/// 대저택 조각 하나 (bcd.i: `mansion/` + 이름, bch.a(true) 엔티티 무시 · 돌림 · 뒤집기)
pub fn piece(s: &Spec) -> Option<TPiece> {
    let tpl: Arc<Template> = template::get(&format!("mansion/{}", s.name))?;
    let place = Place { rot: s.rot, mirror: s.mirror, ignore_entities: true, ..Default::default() };
    Some(TPiece::new(&s.name, tpl, s.pos, place))
}

impl MapGen {
    /// bbu.a recursiveGenerate — `terrain(x,z)` = aze.a(x,z,ayw) setBlocksInChunk
    pub fn recursive(&mut self, r: &mut R, seed: i64, biomes: &mut crate::overworld::Biomes, cx: i32, cz: i32, terrain: &mut dyn FnMut(i32, i32) -> Primer) {
        let key = chunk_key(cx, cz);
        if self.starts.contains(key) {
            return;
        }
        r.next_int();
        if !can_spawn(seed, biomes, cx, cz) {
            return;
        }
        // bcc.a.a(amu, aze, Random, x, z)
        let rot = Rot::ALL[r.next_int_n(4) as usize];
        let p = terrain(cx, cz);
        self.last_new = Some((cx, cz));
        let (i, j) = match rot {
            Rot::Cw90 => (-5, 5),
            Rot::Cw180 => (-5, -5),
            Rot::Ccw90 => (5, -5),
            Rot::None => (5, 5),
        };
        let h = ground(&p, 7, 7).min(ground(&p, 7, 7 + j)).min(ground(&p, 7 + i, 7).min(ground(&p, 7 + i, 7 + j)));
        let mut s = Start { cx, cz, pieces: Vec::new(), bb: BB::empty(), valid: false };
        if h >= 60 {
            let specs = layout((cx * 16 + 8, h + 1, cz * 16 + 8), rot, r);
            let pieces: Option<Vec<TPiece>> = specs.iter().map(piece).collect();
            if let Some(pieces) = pieces {
                for p in &pieces {
                    s.bb.expand(&p.bb);
                }
                s.pieces = pieces;
                s.valid = true;
            }
        }
        self.starts.insert(key, s);
    }

    /// bbu.a(amu, Random, amn) generateStructure → bcc.a.a(amu, Random, bbg): 조각 → 바닥 밑 조약돌 채우기
    pub fn generate<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, cx: i32, cz: i32) -> bool {
        let sbb = super::chunk_box(cx, cz);
        let mut any = false;
        let mut out = Vec::new();
        for i in self.starts.order() {
            let s = self.starts.get_mut_at(i);
            if !s.valid || !s.bb.intersects_xz(sbb.x0, sbb.z0, sbb.x1, sbb.z1) {
                continue;
            }
            for p in s.pieces.iter_mut() {
                if p.bb.intersects(&sbb) {
                    p.generate(w, r, &sbb, &mut |pc, name, pos, w, r, sbb| data_marker(pc, name, pos, w, r, sbb, &mut out));
                }
            }
            let y = s.bb.y0;
            for x in sbb.x0..=sbb.x1 {
                for z in sbb.z0..=sbb.z1 {
                    if w.get_block(x, y, z) == AIR || !s.bb.contains(x, y, z) {
                        continue;
                    }
                    if !s.pieces.iter().any(|p| p.bb.contains(x, y, z)) {
                        continue;
                    }
                    for yy in (2..y).rev() {
                        let b = w.get_block(x, yy, z);
                        let liquid = matches!(id_of(b), FLOWING_WATER | WATER | FLOWING_LAVA | LAVA);
                        if b != AIR && !liquid {
                            break;
                        }
                        w.set_block(x, yy, z, st(COBBLESTONE, 0));
                    }
                }
            }
            any = true;
        }
        self.ents.append(&mut out);
        any
    }

    /// 지어진 저택 조각 상자 안인가
    pub fn inside(&self, x: i32, y: i32, z: i32) -> bool {
        (0..self.starts.len()).any(|i| {
            let s = self.starts.get_at(i);
            s.valid && s.bb.contains(x, y, z) && s.pieces.iter().any(|p| p.bb.contains(x, y, z))
        })
    }
}

/// bcd.i.a(String, et, amu, Random, bbg) handleDataMarker
fn data_marker<W: WorldAccess>(pc: &TPiece, name: &str, pos: P, w: &mut W, r: &mut R, sbb: &BB, out: &mut Vec<EntSpawn>) {
    if name.starts_with("Chest") {
        let rot = pc.place.rot;
        let f = match name {
            "ChestWest" => rot.facing(West),
            "ChestEast" => rot.facing(East),
            "ChestSouth" => rot.facing(South),
            "ChestNorth" => rot.facing(North),
            _ => North,
        };
        // bbx.a(amu, bbg, Random, et, nf, awt) generateChest
        if sbb.contains(pos.0, pos.1, pos.2) && id_of(w.get_block(pos.0, pos.1, pos.2)) != CHEST {
            w.set_block(pos.0, pos.1, pos.2, st(CHEST, f.index() as u16));
            w.set_tile(pos.0, pos.1, pos.2, loot_chest(pos, "minecraft:chests/woodland_mansion", r.next_long()));
        }
    } else if name == "Mage" || name == "Warrior" {
        // acx EntityEvoker / adq EntityVindicator: enablePersistence · moveToBlockPosAndAngles(et, 0, 0) (+0.5, y, +0.5)
        let mut nbt = vec![("PersistenceRequired".to_string(), Nbt::Byte(1))];
        let id = if name == "Mage" {
            "minecraft:evocation_illager"
        } else {
            // adq.a(DifficultyInstance, null) onInitialSpawn → setEquipmentBasedOnDifficulty: 쇠 도끼 (마법 부여는 미확인)
            let axe = Nbt::Compound(vec![("id".into(), Nbt::Str("minecraft:iron_axe".into())), ("Count".into(), Nbt::Byte(1)), ("Damage".into(), Nbt::Short(0))]);
            nbt.push(("HandItems".into(), Nbt::List(10, vec![axe, Nbt::Compound(vec![])])));
            "minecraft:vindication_illager"
        };
        out.push(EntSpawn { id: id.into(), x: pos.0 as f64 + 0.5, y: pos.1 as f64, z: pos.2 as f64 + 0.5, yaw: 0.0, pitch: 0.0, nbt: Nbt::Compound(nbt) });
        w.set_block(pos.0, pos.1, pos.2, AIR);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_one_per_cell() {
        let seed = 12345;
        let n = (0..80).flat_map(|x| (0..80).map(move |z| (x, z))).filter(|&(x, z)| grid_pick(seed, x, z)).count();
        assert_eq!(n, 1);
    }

    #[test]
    fn layout_is_deterministic_and_has_entrance() {
        for s in 0..20i64 {
            let a = layout((8, 70, 8), Rot::ALL[(s % 4) as usize], &mut R::new(s));
            let b = layout((8, 70, 8), Rot::ALL[(s % 4) as usize], &mut R::new(s));
            assert_eq!(a.len(), b.len());
            assert_eq!(a[0].name, "entrance");
            assert!(a.iter().any(|p| p.name == "roof"));
            assert!(a.iter().any(|p| p.name.starts_with("1x1_") || p.name.starts_with("2x2_") || p.name.starts_with("1x2_")));
            assert!(a.iter().zip(&b).all(|(x, y)| x.name == y.name && x.pos == y.pos && x.rot == y.rot && x.mirror == y.mirror));
        }
    }

    fn fnv(h: u64, s: &str) -> u64 {
        s.bytes().fold(h, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
    }

    /// 정품 1.12.2 bcd.a 조각 목록과 같은가 (data/physref1122/struct1122.txt, tools/dump/StructDump1122.java) — 틀 크기가 필요 없는 자리·돌림·뒤집기
    #[test]
    fn layout_matches_vanilla() {
        let want = include_str!("../../../../data/physref1122/struct1122.txt");
        // 첫 대저택(씨앗 0 돌림 0)은 조각마다 (순서까지) 먼저 본다
        let first: Vec<String> = want.lines().skip(1).take_while(|l| l.starts_with("p ")).map(|l| l.split_whitespace().skip(1).take(6).collect::<Vec<_>>().join(" ")).collect();
        let mine: Vec<String> = layout((8, 64, -8), Rot::None, &mut R::new(0)).iter().map(|p| format!("{} {} {} {} {} {}", p.name, p.pos.0, p.pos.1, p.pos.2, p.rot as usize, p.mirror as usize)).collect();
        for (k, w) in first.iter().enumerate() {
            assert_eq!(mine.get(k), Some(w), "조각 {k}");
        }
        assert_eq!(mine.len(), first.len());
        let mut n = 0;
        for line in want.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.first() != Some(&"mansion") {
                continue;
            }
            let (s, r): (i64, usize) = (f[1].parse().unwrap(), f[2].parse().unwrap());
            let pos = (8 + 16 * s as i32, 64 + s as i32, -8 - 16 * s as i32);
            let list = layout(pos, Rot::ALL[r], &mut R::new(s * 1000003 + r as i64));
            let h = list.iter().fold(0xcbf29ce484222325u64, |h, p| fnv(h, &format!("{} {} {} {} {} {}\n", p.name, p.pos.0, p.pos.1, p.pos.2, p.rot as usize, p.mirror as usize)));
            assert_eq!((list.len(), format!("{h:x}")), (f[3].parse().unwrap(), f[4].to_string()), "대저택 씨앗 {s} 돌림 {r}");
            n += 1;
        }
        assert_eq!((n, first.len()), (16, 590));
    }
}
