//! 해저 신전 — MapGenOceanMonument (aqk), 조각 StructureOceanMonumentPieces (aql).
//! 시작점 aqk.a: 간격 32·분리 5, setRandomSeed 소금 10387313, (nextInt+nextInt)/2 두 번씩, 그 칸 바이옴이 깊은 바다이고
//! 반지름 29 안 1/4 레이어가 전부 바다·깊은 바다·강·언 바다·언 강이어야 한다.
//! 조각: aql.h 본관 하나가 시작점 목록에 들어가고, 방 그래프(aql.v 75칸 + 1001~1003)로 고른 방 조각들(aql.r 자식)과
//! 날개 둘(aql.u)·옥탑(aql.q)을 자기 addComponentParts 안에서 그린다.
//! 엘더 가디언(aql.r.a(adm, aqe, x,y,z) — vt 엔티티)은 자리만 기록하고 (`Monument.spawns`) 서버 몹 레인이 세운다.

use super::*;
use crate::overworld::Biomes;
use std::collections::HashSet;

/// aql.r.a/b/c/d/e/f — 프리즈머린(168) 0 보통·1 벽돌·2 어두운, 바다 랜턴(169), 물(9)
const P0: u16 = st(168, 0);
const P1: u16 = st(168, 1);
const P2: u16 = st(168, 2);
const LAMP: u16 = st(169, 0);
const WATER: u16 = st(9, 0);

/// cq 색인 (아래 0, 위 1, 북 2, 남 3, 서 4, 동 5) 의 (dx, dy, dz)
const DIRS: [(i32, i32, i32); 6] = [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)];
const UP: usize = 1;
const NORTH: usize = 2;
const SOUTH: usize = 3;
const EAST: usize = 5;

/// aql.r.b(x,y,z) — 방 칸 번호
const fn room_index(x: i32, y: i32, z: i32) -> i32 {
    y * 25 + z * 5 + x
}
/// aql.r.g/h/i/j
const ENTRY_ROOM: i32 = room_index(2, 0, 0);
const TOP_ROOM: i32 = room_index(2, 2, 0);
const LEFT_WING_ROOM: i32 = room_index(0, 1, 0);
const RIGHT_WING_ROOM: i32 = room_index(4, 1, 0);

/// aql.v RoomDefinition
#[derive(Clone, Debug)]
pub struct Room {
    /// a 칸 번호 (75 이상은 날개·옥탑 자리)
    pub idx: i32,
    /// b 이웃 (cq 색인)
    pub b: [Option<usize>; 6],
    /// c 열린 쪽
    pub c: [bool; 6],
    /// d 조각이 맡음
    pub d: bool,
    /// e 입구
    pub e: bool,
    /// f 탐색 표시
    pub f: i32,
}

impl Room {
    fn new(idx: i32) -> Room {
        Room {
            idx,
            b: [None; 6],
            c: [false; 6],
            d: false,
            e: false,
            f: 0,
        }
    }
    /// aql.v.c() — 열린 쪽 수
    pub fn count(&self) -> i32 {
        self.c.iter().filter(|&&c| c).count() as i32
    }
}

/// aql.v.a(cq, v) setConnection
fn link(rooms: &mut [Room], a: usize, dir: usize, b: usize) {
    rooms[a].b[dir] = Some(b);
    rooms[b].b[dir ^ 1] = Some(a);
}

/// aql.v.a(int) findSource — 입구까지 이어지나
fn reach(rooms: &mut [Room], v: usize, i: i32) -> bool {
    if rooms[v].e {
        return true;
    }
    rooms[v].f = i;
    for j in 0..6 {
        if let Some(n) = rooms[v].b[j] {
            if rooms[v].c[j] && rooms[n].f != i && reach(rooms, n, i) {
                return true;
            }
        }
    }
    false
}

/// 방 이웃 (있는 것이 보장된 곳)
fn nb(rooms: &[Room], v: usize, dir: usize) -> usize {
    rooms[v].b[dir].unwrap()
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Core,
    DoubleX,
    DoubleXY,
    DoubleY,
    DoubleYZ,
    DoubleZ,
    Entry,
    Penthouse,
    Simple { o: i32 },
    SimpleTop,
    Wing { o: i32 },
}

#[derive(Clone, Debug)]
struct Child {
    b: Base,
    kind: Kind,
    /// aql.r.k 방 (옥탑·날개는 없음)
    room: Option<usize>,
}

/// aql.r(int, cq, v, j, k, l) — 방 크기 (x j칸, y k칸, z l칸) 로 상자, 방 칸 위치로 옮김
fn room_child(f: Facing, rooms: &[Room], v: usize, j: i32, k: i32, l: i32, kind: Kind) -> Child {
    let i1 = rooms[v].idx;
    let (j1, k1, l1) = (i1 % 5, i1 / 5 % 5, i1 / 25);
    let mut bb = if f != Facing::North && f != Facing::South {
        BB::new(0, 0, 0, l * 8 - 1, k * 4 - 1, j * 8 - 1)
    } else {
        BB::new(0, 0, 0, j * 8 - 1, k * 4 - 1, l * 8 - 1)
    };
    match f {
        Facing::North => bb.offset(j1 * 8, l1 * 4, -(k1 + l) * 8 + 1),
        Facing::South => bb.offset(j1 * 8, l1 * 4, k1 * 8),
        Facing::West => bb.offset(-(k1 + l) * 8 + 1, l1 * 4, j1 * 8),
        Facing::East => bb.offset(k1 * 8, l1 * 4, j1 * 8),
    }
    Child {
        b: Base::new(1, bb, Some(f)),
        kind,
        room: Some(v),
    }
}

/// aql.i 의 a·b·c·d·e·f·g (h 생성자의 목록 순서: b, d, e, a, c, g, f)
fn fit(rooms: &mut [Room], v: usize, which: char, f: Facing, r: &mut R) -> Option<Child> {
    let free = |rooms: &[Room], v: usize, d: usize| rooms[v].c[d] && !rooms[rooms[v].b[d].unwrap()].d;
    match which {
        // aql.b → OMDXYR
        'b' => {
            if !(free(rooms, v, EAST) && free(rooms, v, UP) && free(rooms, nb(rooms, v, EAST), UP)) {
                return None;
            }
            let (e, u) = (nb(rooms, v, EAST), nb(rooms, v, UP));
            let eu = nb(rooms, e, UP);
            for x in [v, e, u, eu] {
                rooms[x].d = true;
            }
            Some(room_child(f, rooms, v, 2, 2, 1, Kind::DoubleXY))
        }
        // aql.d → OMDYZR
        'd' => {
            if !(free(rooms, v, NORTH) && free(rooms, v, UP) && free(rooms, nb(rooms, v, NORTH), UP)) {
                return None;
            }
            let (n, u) = (nb(rooms, v, NORTH), nb(rooms, v, UP));
            let nu = nb(rooms, n, UP);
            for x in [v, n, u, nu] {
                rooms[x].d = true;
            }
            Some(room_child(f, rooms, v, 1, 2, 2, Kind::DoubleYZ))
        }
        // aql.e → OMDZR (맞는 쪽이 아니면 남쪽 방을 쓰는 가지는 fit 조건상 안 탐)
        'e' => {
            if !free(rooms, v, NORTH) {
                return None;
            }
            let n = nb(rooms, v, NORTH);
            rooms[v].d = true;
            rooms[n].d = true;
            Some(room_child(f, rooms, v, 1, 1, 2, Kind::DoubleZ))
        }
        // aql.a → OMDXR
        'a' => {
            if !free(rooms, v, EAST) {
                return None;
            }
            let e = nb(rooms, v, EAST);
            rooms[v].d = true;
            rooms[e].d = true;
            Some(room_child(f, rooms, v, 2, 1, 1, Kind::DoubleX))
        }
        // aql.c → OMDYR
        'c' => {
            if !free(rooms, v, UP) {
                return None;
            }
            let u = nb(rooms, v, UP);
            rooms[v].d = true;
            rooms[u].d = true;
            Some(room_child(f, rooms, v, 1, 2, 1, Kind::DoubleY))
        }
        // aql.g → OMSimpleT (위·옆이 다 막힘)
        'g' => {
            let c = rooms[v].c;
            if c[4] || c[5] || c[2] || c[3] || c[1] {
                return None;
            }
            rooms[v].d = true;
            Some(room_child(f, rooms, v, 1, 1, 1, Kind::SimpleTop))
        }
        // aql.f → OMSimple (aql.s 생성자: nextInt(3))
        _ => {
            rooms[v].d = true;
            let mut c = room_child(f, rooms, v, 1, 1, 1, Kind::Simple { o: 0 });
            c.kind = Kind::Simple { o: r.next_int_n(3) };
            Some(c)
        }
    }
}

/// aql.h.a(Random) — 방 그래프. (방들, 반환 목록, 입구 방, 중심방)
fn gen_rooms(r: &mut R) -> (Vec<Room>, Vec<usize>, usize, usize) {
    let mut rooms: Vec<Room> = Vec::new();
    let mut slot: [Option<usize>; 75] = [None; 75];
    let add = |rooms: &mut Vec<Room>, slot: &mut [Option<usize>; 75], l: i32| {
        slot[l as usize] = Some(rooms.len());
        rooms.push(Room::new(l));
    };
    for i in 0..5 {
        for j in 0..4 {
            add(&mut rooms, &mut slot, room_index(i, 0, j));
        }
    }
    for i in 0..5 {
        for j in 0..4 {
            add(&mut rooms, &mut slot, room_index(i, 1, j));
        }
    }
    for i in 1..4 {
        for j in 0..2 {
            add(&mut rooms, &mut slot, room_index(i, 2, j));
        }
    }
    let o = slot[ENTRY_ROOM as usize].unwrap();
    for k2 in 0..5 {
        for j3 in 0..5 {
            for i4 in 0..3 {
                let Some(a) = slot[room_index(k2, i4, j3) as usize] else { continue };
                for (d, &(dx, dy, dz)) in DIRS.iter().enumerate() {
                    let (i1, j1, k1) = (k2 + dx, i4 + dy, j3 + dz);
                    if (0..5).contains(&i1) && (0..5).contains(&k1) && (0..3).contains(&j1) {
                        if let Some(bn) = slot[room_index(i1, j1, k1) as usize] {
                            // 정품 그대로: z 이웃은 반대 방향으로 잇는다
                            if k1 != j3 {
                                link(&mut rooms, a, d ^ 1, bn);
                            } else {
                                link(&mut rooms, a, d, bn);
                            }
                        }
                    }
                }
            }
        }
    }
    let v1003 = rooms.len();
    rooms.push(Room::new(1003));
    link(&mut rooms, slot[TOP_ROOM as usize].unwrap(), UP, v1003);
    let v1001 = rooms.len();
    rooms.push(Room::new(1001));
    link(&mut rooms, slot[LEFT_WING_ROOM as usize].unwrap(), SOUTH, v1001);
    let v1002 = rooms.len();
    rooms.push(Room::new(1002));
    link(&mut rooms, slot[RIGHT_WING_ROOM as usize].unwrap(), SOUTH, v1002);
    for x in [v1003, v1001, v1002] {
        rooms[x].d = true;
    }
    rooms[o].e = true;
    let p = slot[room_index(r.next_int_n(4), 0, 2) as usize].unwrap();
    let pe = nb(&rooms, p, EAST);
    let pn = nb(&rooms, p, NORTH);
    let pen = nb(&rooms, pe, NORTH);
    let pu = nb(&rooms, p, UP);
    let peu = nb(&rooms, pe, UP);
    let pnu = nb(&rooms, pn, UP);
    let penu = nb(&rooms, pen, UP);
    for x in [p, pe, pn, pen, pu, peu, pnu, penu] {
        rooms[x].d = true;
    }
    let mut list = Vec::new();
    for s in slot.iter().flatten() {
        let c: [bool; 6] = std::array::from_fn(|i| rooms[*s].b[i].is_some());
        rooms[*s].c = c;
        list.push(*s);
    }
    let c: [bool; 6] = std::array::from_fn(|i| rooms[v1003].b[i].is_some());
    rooms[v1003].c = c;
    // Collections.shuffle(list, random)
    for i in (2..=list.len()).rev() {
        let j = r.next_int_n(i as i32) as usize;
        list.swap(i - 1, j);
    }
    let mut i5 = 1;
    for &v in &list {
        let (mut j5, mut k5) = (0, 0);
        while j5 < 2 && k5 < 5 {
            k5 += 1;
            let l5 = r.next_int_n(6) as usize;
            if rooms[v].c[l5] {
                let i6 = l5 ^ 1;
                let n = nb(&rooms, v, l5);
                rooms[v].c[l5] = false;
                rooms[n].c[i6] = false;
                let a = reach(&mut rooms, v, i5);
                i5 += 1;
                let ok = a && {
                    let b = reach(&mut rooms, n, i5);
                    i5 += 1;
                    b
                };
                if ok {
                    j5 += 1;
                } else {
                    rooms[v].c[l5] = true;
                    rooms[n].c[i6] = true;
                }
            }
        }
    }
    list.push(v1003);
    list.push(v1001);
    list.push(v1002);
    (rooms, list, o, p)
}

/// aql.h MonumentBuilding (OMB)
#[derive(Clone, Debug)]
pub struct Monument {
    pub b: Base,
    rooms: Vec<Room>,
    children: Vec<Child>,
    sea: i32,
    /// aql.r.a(adm, aqe, x,y,z) 가 세울 엘더 자리 (절대 좌표) — 생성기는 자리만 남기고 서버가 엔티티를 세운다
    pub spawns: Vec<(i32, i32, i32)>,
}

impl Piece for Monument {
    fn base(&self) -> &Base {
        &self.b
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.b
    }
}

impl Monument {
    /// aql.h(Random, x, z, cq)
    pub fn new(r: &mut R, x: i32, z: i32, f: Facing, sea: i32) -> Monument {
        let b = Base::new(0, BB::new(x, 39, z, x + 58 - 1, 61, z + 58 - 1), Some(f));
        let (mut rooms, list, o, p) = gen_rooms(r);
        rooms[o].d = true;
        let mut children = vec![room_child(f, &rooms, o, 1, 1, 1, Kind::Entry), room_child(f, &rooms, p, 2, 2, 2, Kind::Core)];
        for &v in &list {
            if !rooms[v].d && rooms[v].idx < 75 {
                for which in ['b', 'd', 'e', 'a', 'c', 'g', 'f'] {
                    if let Some(c) = fit(&mut rooms, v, which, f, r) {
                        children.push(c);
                        break;
                    }
                }
            }
        }
        let l = b.bb.y0;
        let (i1, j1) = (b.wx(9, 22), b.wz(9, 22));
        for c in &mut children {
            c.b.bb.offset(i1, l, j1);
        }
        let w1 = BB::proper(b.wx(1, 1), b.wy(1), b.wz(1, 1), b.wx(23, 21), b.wy(8), b.wz(23, 21));
        let w2 = BB::proper(b.wx(34, 1), b.wy(1), b.wz(34, 1), b.wx(56, 21), b.wy(8), b.wz(56, 21));
        let pent = BB::proper(b.wx(22, 22), b.wy(13), b.wz(22, 22), b.wx(35, 35), b.wy(17), b.wz(35, 35));
        let k = r.next_int();
        children.push(Child {
            b: Base::new(1, w1, Some(f)),
            kind: Kind::Wing { o: k & 1 },
            room: None,
        });
        children.push(Child {
            b: Base::new(1, w2, Some(f)),
            kind: Kind::Wing { o: k.wrapping_add(1) & 1 },
            room: None,
        });
        children.push(Child {
            b: Base::new(1, pent, Some(f)),
            kind: Kind::Penthouse,
            room: None,
        });
        Monument { b, rooms, children, sea, spawns: Vec::new() }
    }

    /// 조각 수 (진단용: 본관 + 자식)
    pub fn piece_count(&self) -> usize {
        1 + self.children.len()
    }

    /// aql.h.a(adm, Random, aqe)
    pub fn add_parts<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, sbb: &BB) -> bool {
        let sea = self.sea;
        h_main(&self.b, w, sbb, sea);
        let dummy = Room::new(-1);
        let mut spawns = std::mem::take(&mut self.spawns);
        for c in &self.children {
            if !c.b.bb.intersects(sbb) {
                continue;
            }
            let rm = c.room.map(|i| &self.rooms[i]).unwrap_or(&dummy);
            let rooms = &self.rooms[..];
            let b = &c.b;
            match c.kind {
                Kind::Core => core(b, rm, rooms, 0, w, r, sbb, sea),
                Kind::DoubleX => double_x(b, rm, rooms, 0, w, r, sbb, sea),
                Kind::DoubleXY => double_xy(b, rm, rooms, 0, w, r, sbb, sea),
                Kind::DoubleY => double_y(b, rm, rooms, 0, w, r, sbb, sea),
                Kind::DoubleYZ => double_yz(b, rm, rooms, 0, w, r, sbb, sea),
                Kind::DoubleZ => double_z(b, rm, rooms, 0, w, r, sbb, sea),
                Kind::Entry => entry(b, rm, rooms, 0, w, r, sbb, sea),
                Kind::Penthouse => penthouse(b, rm, rooms, 0, w, r, sbb, sea, &mut spawns),
                Kind::Simple { o } => simple(b, rm, rooms, o, w, r, sbb, sea),
                Kind::SimpleTop => simple_top(b, rm, rooms, 0, w, r, sbb, sea),
                Kind::Wing { o } => wing(b, rm, rooms, o, w, r, sbb, sea, &mut spawns),
            }
        }
        self.spawns = spawns;
        true
    }
}

/// aql.r.a(adm, aqe, 6×int, boolean) — 물 채우기 (해수면 이상이면 공기). flag 면 공기 칸은 건너뜀
#[allow(clippy::too_many_arguments)]
fn water<W: WorldAccess>(b: &Base, w: &mut W, sbb: &BB, sea: i32, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, skip_air: bool) {
    for y in y0..=y1 {
        for x in x0..=x1 {
            for z in z0..=z1 {
                if !skip_air || !b.is_air(w, x, y, z, sbb) {
                    if b.wy(y) >= sea {
                        b.set(w, AIR, x, y, z, sbb);
                    } else {
                        b.set(w, WATER, x, y, z, sbb);
                    }
                }
            }
        }
    }
}

/// aql.r.a(adm, aqe, 6×int, alz) — 물인 칸만 바꿈
#[allow(clippy::too_many_arguments)]
fn replace_water<W: WorldAccess>(b: &Base, w: &mut W, sbb: &BB, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, s: u16) {
    for y in y0..=y1 {
        for x in x0..=x1 {
            for z in z0..=z1 {
                if b.get(w, x, y, z, sbb) == WATER {
                    b.set(w, s, x, y, z, sbb);
                }
            }
        }
    }
}

/// aql.r.a(adm, aqe, i, j, boolean) — 바닥 (열렸으면 가운데 구멍)
fn floor<W: WorldAccess>(b: &Base, w: &mut W, sbb: &BB, i: i32, j: i32, open: bool) {
    if open {
        b.fill(w, sbb, i, 0, j, i + 2, 0, j + 8 - 1, P0, P0, false);
        b.fill(w, sbb, i + 5, 0, j, i + 8 - 1, 0, j + 8 - 1, P0, P0, false);
        b.fill(w, sbb, i + 3, 0, j, i + 4, 0, j + 2, P0, P0, false);
        b.fill(w, sbb, i + 3, 0, j + 5, i + 4, 0, j + 8 - 1, P0, P0, false);
        b.fill(w, sbb, i + 3, 0, j + 2, i + 4, 0, j + 2, P1, P1, false);
        b.fill(w, sbb, i + 3, 0, j + 5, i + 4, 0, j + 5, P1, P1, false);
        b.fill(w, sbb, i + 2, 0, j + 3, i + 2, 0, j + 4, P1, P1, false);
        b.fill(w, sbb, i + 5, 0, j + 3, i + 5, 0, j + 4, P1, P1, false);
    } else {
        b.fill(w, sbb, i, 0, j, i + 8 - 1, 0, j + 8 - 1, P0, P0, false);
    }
}

/// aql.r.a(aqe, i, j, k, l) — 가로 (i,j)~(k,l) 이 상자와 겹치나
fn isect(b: &Base, sbb: &BB, i: i32, j: i32, k: i32, l: i32) -> bool {
    let (i1, j1, k1, l1) = (b.wx(i, j), b.wz(i, j), b.wx(k, l), b.wz(k, l));
    sbb.intersects_xz(i1.min(k1), j1.min(l1), i1.max(k1), j1.max(l1))
}

/// aqk — 바다·깊은 바다·강·언 바다·언 강
pub(crate) const OCEANIC: [i32; 5] = [0, 24, 7, 10, 11];

/// WorldChunkManager.areBiomesViable (1/4 레이어)
pub(crate) fn viable(biomes: &mut Biomes, x: i32, z: i32, radius: i32, list: &[i32]) -> bool {
    let (i, j, k, l) = ((x - radius) >> 2, (z - radius) >> 2, (x + radius) >> 2, (z + radius) >> 2);
    biomes.gen_layer.get_ints(i, j, k - i + 1, l - j + 1).iter().all(|b| list.contains(b))
}

/// aqk MapGenOceanMonument
pub struct MapGen {
    pub starts: JavaMap<Start<Monument>>,
    /// aqk.a.c — 이미 그린 청크 (StructureStart.isValidForPostProcess)
    processed: HashMap<i64, HashSet<i64>>,
    pub(crate) spacing: i32,
    pub(crate) separation: i32,
    /// 조각이 남긴 엘더 자리 (서버가 가져간다)
    pub spawns: Vec<(i32, i32, i32)>,
}

impl Default for MapGen {
    fn default() -> Self {
        MapGen {
            starts: JavaMap::default(),
            processed: HashMap::new(),
            spacing: 32,
            separation: 5,
            spawns: Vec::new(),
        }
    }
}

impl MapGen {
    /// aqk.a(int,int) canSpawnStructureAtCoords
    pub(crate) fn can_spawn(&self, seed: i64, biomes: &mut Biomes, i: i32, j: i32) -> bool {
        self.can_spawn_v(seed, biomes, i, j, false)
    }

    /// `v12` = 1.12.2 bbo.a(int,int): 가운데 한 칸 대신 areBiomesViable(16, [깊은 바다]) (1.8 aqk 는 한 점이 깊은 바다인지)
    pub(crate) fn can_spawn_v(&self, seed: i64, biomes: &mut Biomes, i: i32, j: i32, v12: bool) -> bool {
        let (k, l) = (i, j);
        let (mut i, mut j) = (i, j);
        if i < 0 {
            i -= self.spacing - 1;
        }
        if j < 0 {
            j -= self.spacing - 1;
        }
        let mut i1 = i / self.spacing;
        let mut j1 = j / self.spacing;
        let mut r = R::new(
            (i1 as i64)
                .wrapping_mul(341873128712)
                .wrapping_add((j1 as i64).wrapping_mul(132897987541))
                .wrapping_add(seed)
                .wrapping_add(10387313),
        );
        i1 *= self.spacing;
        j1 *= self.spacing;
        let d = self.spacing - self.separation;
        i1 += (r.next_int_n(d) + r.next_int_n(d)) / 2;
        j1 += (r.next_int_n(d) + r.next_int_n(d)) / 2;
        if k == i1 && l == j1 {
            if v12 {
                if !viable(biomes, k * 16 + 8, l * 16 + 8, 16, &[24]) {
                    return false;
                }
            } else if biomes.block(k * 16 + 8, l * 16 + 8, 1, 1)[0].id != 24 {
                return false;
            }
            return viable(biomes, k * 16 + 8, l * 16 + 8, 29, &OCEANIC);
        }
        false
    }

    /// aqq.a recursiveGenerate
    pub fn recursive(&mut self, r: &mut R, seed: i64, sea: i32, biomes: &mut Biomes, i: i32, j: i32) {
        let key = chunk_key(i, j);
        if self.starts.contains(key) {
            return;
        }
        r.next_int();
        if self.can_spawn(seed, biomes, i, j) {
            // aqk.a.b(adm, Random, i, j)
            r.set_seed(seed);
            let a = r.next_long();
            let b = r.next_long();
            r.set_seed((i as i64).wrapping_mul(a) ^ (j as i64).wrapping_mul(b) ^ seed);
            let (k1, l1) = (i * 16 + 8 - 29, j * 16 + 8 - 29);
            let f = Facing::random(r);
            let mut s = Start::new(i, j);
            s.pieces.push(Monument::new(r, k1, l1, f, sea));
            s.update_bb();
            self.starts.insert(key, s);
        }
    }

    /// aqq.a(adm, Random, adg) generateStructure (+ aqk.a.a(adg)/b(adg) 한 청크 한 번)
    pub fn generate<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, cx: i32, cz: i32) -> bool {
        let sbb = chunk_box(cx, cz);
        let here = chunk_key(cx, cz);
        let mut any = false;
        let mut collected: Vec<(i32, i32, i32)> = Vec::new();
        for i in self.starts.order() {
            let s = self.starts.get_mut_at(i);
            let sk = chunk_key(s.cx, s.cz);
            let done = self.processed.get(&sk).is_some_and(|p| p.contains(&here));
            if s.valid && !done && s.bb.intersects_xz(sbb.x0, sbb.z0, sbb.x1, sbb.z1) {
                s.pieces.retain_mut(|p| {
                    if !p.b.bb.intersects(&sbb) {
                        return true;
                    }
                    let keep = p.add_parts(w, r, &sbb);
                    collected.append(&mut p.spawns);
                    keep
                });
                self.processed.entry(sk).or_default().insert(here);
                any = true;
            }
        }
        self.spawns.append(&mut collected);
        any
    }

    /// 서버가 가져갈 엘더 자리
    pub fn take_spawns(&mut self) -> Vec<(i32, i32, i32)> {
        std::mem::take(&mut self.spawns)
    }

    /// aqq.a(adm, cj) isPositionInStructure — 지어진 신전 조각 상자 안인가 (몹 스폰 표 판정)
    pub fn inside(&self, x: i32, y: i32, z: i32) -> bool {
        for i in self.starts.order() {
            let s = self.starts.get_at(i);
            if s.valid && s.pieces.iter().any(|p| p.b.bb.contains(x, y, z)) {
                return true;
            }
        }
        false
    }
}

// ---- 조각 본문 (aql 의 addComponentParts, .scratch/re2/om2r.py 로 옮기고 다듬음) ----

/// aql.h.a(adm, Random, aqe) 본관 앞부분 (방 조각은 Monument::add_parts 에서)
fn h_main<W: WorldAccess>(b: &Base, w: &mut W, sbb: &BB, sea: i32) {
    let i = sea.max(64) - b.bb.y0;
    water(b, w, sbb, sea, 0, 0, 0, 58, i, 58, false);
    h_wing(b, w, sbb, sea, false, 0);
    h_wing(b, w, sbb, sea, true, 33);
    h_b(b, w, sbb, sea);
    h_c(b, w, sbb, sea);
    h_d(b, w, sbb, sea);
    h_e(b, w, sbb, sea);
    h_f(b, w, sbb, sea);
    h_g(b, w, sbb, sea);

    for j in 0..7 {
        let mut k = 0;

        while k < 7 {
            if k == 0 && j == 3 {
                k = 6;
            }

            let l = j * 9;
            let i1 = k * 9;

            for j1 in 0..4 {
                for k1 in 0..4 {
                    b.set(w, P1, l + j1, 0, i1 + k1, sbb);
                    b.fill_down(w, P1, l + j1, -1, i1 + k1, sbb);
                }
            }

            if j != 0 && j != 6 {
                k += 6;
            } else {
                k += 1;
            }
        }
    }

    for l1 in 0..5 {
        water(b, w, sbb, sea, -1 - l1, 0 + l1 * 2, -1 - l1, -1 - l1, 23, 58 + l1, false);
        water(b, w, sbb, sea, 58 + l1, 0 + l1 * 2, -1 - l1, 58 + l1, 23, 58 + l1, false);
        water(b, w, sbb, sea, 0 - l1, 0 + l1 * 2, -1 - l1, 57 + l1, 23, -1 - l1, false);
        water(b, w, sbb, sea, 0 - l1, 0 + l1 * 2, 58 + l1, 57 + l1, 23, 58 + l1, false);
    }
}

/// aql.h.a(boolean, int, …) — 아래층 양쪽 큰 방
fn h_wing<W: WorldAccess>(b: &Base, w: &mut W, sbb: &BB, sea: i32, flag: bool, i: i32) {
    if isect(b, sbb, i, 0, i + 23, 20) {
        b.fill(w, sbb, i + 0, 0, 0, i + 24, 0, 20, P0, P0, false);
        water(b, w, sbb, sea, i + 0, 1, 0, i + 24, 10, 20, false);

        for k in 0..4 {
            b.fill(w, sbb, i + k, k + 1, k, i + k, k + 1, 20, P1, P1, false);
            b.fill(w, sbb, i + k + 7, k + 5, k + 7, i + k + 7, k + 5, 20, P1, P1, false);
            b.fill(w, sbb, i + 17 - k, k + 5, k + 7, i + 17 - k, k + 5, 20, P1, P1, false);
            b.fill(w, sbb, i + 24 - k, k + 1, k, i + 24 - k, k + 1, 20, P1, P1, false);
            b.fill(w, sbb, i + k + 1, k + 1, k, i + 23 - k, k + 1, k, P1, P1, false);
            b.fill(w, sbb, i + k + 8, k + 5, k + 7, i + 16 - k, k + 5, k + 7, P1, P1, false);
        }

        b.fill(w, sbb, i + 4, 4, 4, i + 6, 4, 20, P0, P0, false);
        b.fill(w, sbb, i + 7, 4, 4, i + 17, 4, 6, P0, P0, false);
        b.fill(w, sbb, i + 18, 4, 4, i + 20, 4, 20, P0, P0, false);
        b.fill(w, sbb, i + 11, 8, 11, i + 13, 8, 20, P0, P0, false);
        b.set(w, P1, i + 12, 9, 12, sbb);
        b.set(w, P1, i + 12, 9, 15, sbb);
        b.set(w, P1, i + 12, 9, 18, sbb);
        let k1 = if flag { i + 19 } else { i + 5 };
        let l = if flag { i + 5 } else { i + 19 };

        for i1 in (5..=20).rev().step_by(3) {
            b.set(w, P1, k1, 5, i1, sbb);
        }

        for l1 in (7..=19).rev().step_by(3) {
            b.set(w, P1, l, 5, l1, sbb);
        }

        for i2 in 0..4 {
            let j1 = if flag { i + (24 - (17 - i2 * 3)) } else { i + 17 - i2 * 3 };
            b.set(w, P1, j1, 5, 5, sbb);
        }

        b.set(w, P1, l, 5, 5, sbb);
        b.fill(w, sbb, i + 11, 1, 12, i + 13, 7, 12, P0, P0, false);
        b.fill(w, sbb, i + 12, 1, 11, i + 12, 7, 13, P0, P0, false);
    }
}

/// aql.h.b
fn h_b<W: WorldAccess>(b: &Base, w: &mut W, sbb: &BB, sea: i32) {
    if isect(b, sbb, 22, 5, 35, 17) {
        water(b, w, sbb, sea, 25, 0, 0, 32, 8, 20, false);

        for i in 0..4 {
            b.fill(w, sbb, 24, 2, 5 + i * 4, 24, 4, 5 + i * 4, P1, P1, false);
            b.fill(w, sbb, 22, 4, 5 + i * 4, 23, 4, 5 + i * 4, P1, P1, false);
            b.set(w, P1, 25, 5, 5 + i * 4, sbb);
            b.set(w, P1, 26, 6, 5 + i * 4, sbb);
            b.set(w, LAMP, 26, 5, 5 + i * 4, sbb);
            b.fill(w, sbb, 33, 2, 5 + i * 4, 33, 4, 5 + i * 4, P1, P1, false);
            b.fill(w, sbb, 34, 4, 5 + i * 4, 35, 4, 5 + i * 4, P1, P1, false);
            b.set(w, P1, 32, 5, 5 + i * 4, sbb);
            b.set(w, P1, 31, 6, 5 + i * 4, sbb);
            b.set(w, LAMP, 31, 5, 5 + i * 4, sbb);
            b.fill(w, sbb, 27, 6, 5 + i * 4, 30, 6, 5 + i * 4, P0, P0, false);
        }
    }
}

/// aql.h.c
fn h_c<W: WorldAccess>(b: &Base, w: &mut W, sbb: &BB, sea: i32) {
    if isect(b, sbb, 15, 20, 42, 21) {
        b.fill(w, sbb, 15, 0, 21, 42, 0, 21, P0, P0, false);
        water(b, w, sbb, sea, 26, 1, 21, 31, 3, 21, false);
        b.fill(w, sbb, 21, 12, 21, 36, 12, 21, P0, P0, false);
        b.fill(w, sbb, 17, 11, 21, 40, 11, 21, P0, P0, false);
        b.fill(w, sbb, 16, 10, 21, 41, 10, 21, P0, P0, false);
        b.fill(w, sbb, 15, 7, 21, 42, 9, 21, P0, P0, false);
        b.fill(w, sbb, 16, 6, 21, 41, 6, 21, P0, P0, false);
        b.fill(w, sbb, 17, 5, 21, 40, 5, 21, P0, P0, false);
        b.fill(w, sbb, 21, 4, 21, 36, 4, 21, P0, P0, false);
        b.fill(w, sbb, 22, 3, 21, 26, 3, 21, P0, P0, false);
        b.fill(w, sbb, 31, 3, 21, 35, 3, 21, P0, P0, false);
        b.fill(w, sbb, 23, 2, 21, 25, 2, 21, P0, P0, false);
        b.fill(w, sbb, 32, 2, 21, 34, 2, 21, P0, P0, false);
        b.fill(w, sbb, 28, 4, 20, 29, 4, 21, P1, P1, false);
        b.set(w, P1, 27, 3, 21, sbb);
        b.set(w, P1, 30, 3, 21, sbb);
        b.set(w, P1, 26, 2, 21, sbb);
        b.set(w, P1, 31, 2, 21, sbb);
        b.set(w, P1, 25, 1, 21, sbb);
        b.set(w, P1, 32, 1, 21, sbb);

        for i in 0..7 {
            b.set(w, P2, 28 - i, 6 + i, 21, sbb);
            b.set(w, P2, 29 + i, 6 + i, 21, sbb);
        }

        for j in 0..4 {
            b.set(w, P2, 28 - j, 9 + j, 21, sbb);
            b.set(w, P2, 29 + j, 9 + j, 21, sbb);
        }

        b.set(w, P2, 28, 12, 21, sbb);
        b.set(w, P2, 29, 12, 21, sbb);

        for k in 0..3 {
            b.set(w, P2, 22 - k * 2, 8, 21, sbb);
            b.set(w, P2, 22 - k * 2, 9, 21, sbb);
            b.set(w, P2, 35 + k * 2, 8, 21, sbb);
            b.set(w, P2, 35 + k * 2, 9, 21, sbb);
        }

        water(b, w, sbb, sea, 15, 13, 21, 42, 15, 21, false);
        water(b, w, sbb, sea, 15, 1, 21, 15, 6, 21, false);
        water(b, w, sbb, sea, 16, 1, 21, 16, 5, 21, false);
        water(b, w, sbb, sea, 17, 1, 21, 20, 4, 21, false);
        water(b, w, sbb, sea, 21, 1, 21, 21, 3, 21, false);
        water(b, w, sbb, sea, 22, 1, 21, 22, 2, 21, false);
        water(b, w, sbb, sea, 23, 1, 21, 24, 1, 21, false);
        water(b, w, sbb, sea, 42, 1, 21, 42, 6, 21, false);
        water(b, w, sbb, sea, 41, 1, 21, 41, 5, 21, false);
        water(b, w, sbb, sea, 37, 1, 21, 40, 4, 21, false);
        water(b, w, sbb, sea, 36, 1, 21, 36, 3, 21, false);
        water(b, w, sbb, sea, 33, 1, 21, 34, 1, 21, false);
        water(b, w, sbb, sea, 35, 1, 21, 35, 2, 21, false);
    }
}

/// aql.h.d
fn h_d<W: WorldAccess>(b: &Base, w: &mut W, sbb: &BB, sea: i32) {
    if isect(b, sbb, 21, 21, 36, 36) {
        b.fill(w, sbb, 21, 0, 22, 36, 0, 36, P0, P0, false);
        water(b, w, sbb, sea, 21, 1, 22, 36, 23, 36, false);

        for i in 0..4 {
            b.fill(w, sbb, 21 + i, 13 + i, 21 + i, 36 - i, 13 + i, 21 + i, P1, P1, false);
            b.fill(w, sbb, 21 + i, 13 + i, 36 - i, 36 - i, 13 + i, 36 - i, P1, P1, false);
            b.fill(w, sbb, 21 + i, 13 + i, 22 + i, 21 + i, 13 + i, 35 - i, P1, P1, false);
            b.fill(w, sbb, 36 - i, 13 + i, 22 + i, 36 - i, 13 + i, 35 - i, P1, P1, false);
        }

        b.fill(w, sbb, 25, 16, 25, 32, 16, 32, P0, P0, false);
        b.fill(w, sbb, 25, 17, 25, 25, 19, 25, P1, P1, false);
        b.fill(w, sbb, 32, 17, 25, 32, 19, 25, P1, P1, false);
        b.fill(w, sbb, 25, 17, 32, 25, 19, 32, P1, P1, false);
        b.fill(w, sbb, 32, 17, 32, 32, 19, 32, P1, P1, false);
        b.set(w, P1, 26, 20, 26, sbb);
        b.set(w, P1, 27, 21, 27, sbb);
        b.set(w, LAMP, 27, 20, 27, sbb);
        b.set(w, P1, 26, 20, 31, sbb);
        b.set(w, P1, 27, 21, 30, sbb);
        b.set(w, LAMP, 27, 20, 30, sbb);
        b.set(w, P1, 31, 20, 31, sbb);
        b.set(w, P1, 30, 21, 30, sbb);
        b.set(w, LAMP, 30, 20, 30, sbb);
        b.set(w, P1, 31, 20, 26, sbb);
        b.set(w, P1, 30, 21, 27, sbb);
        b.set(w, LAMP, 30, 20, 27, sbb);
        b.fill(w, sbb, 28, 21, 27, 29, 21, 27, P0, P0, false);
        b.fill(w, sbb, 27, 21, 28, 27, 21, 29, P0, P0, false);
        b.fill(w, sbb, 28, 21, 30, 29, 21, 30, P0, P0, false);
        b.fill(w, sbb, 30, 21, 28, 30, 21, 29, P0, P0, false);
    }
}

/// aql.h.e
fn h_e<W: WorldAccess>(b: &Base, w: &mut W, sbb: &BB, sea: i32) {
    if isect(b, sbb, 0, 21, 6, 58) {
        b.fill(w, sbb, 0, 0, 21, 6, 0, 57, P0, P0, false);
        water(b, w, sbb, sea, 0, 1, 21, 6, 7, 57, false);
        b.fill(w, sbb, 4, 4, 21, 6, 4, 53, P0, P0, false);

        for i in 0..4 {
            b.fill(w, sbb, i, i + 1, 21, i, i + 1, 57 - i, P1, P1, false);
        }

        for j in (23..53).step_by(3) {
            b.set(w, P1, 5, 5, j, sbb);
        }

        b.set(w, P1, 5, 5, 52, sbb);

        for k in 0..4 {
            b.fill(w, sbb, k, k + 1, 21, k, k + 1, 57 - k, P1, P1, false);
        }

        b.fill(w, sbb, 4, 1, 52, 6, 3, 52, P0, P0, false);
        b.fill(w, sbb, 5, 1, 51, 5, 3, 53, P0, P0, false);
    }

    if isect(b, sbb, 51, 21, 58, 58) {
        b.fill(w, sbb, 51, 0, 21, 57, 0, 57, P0, P0, false);
        water(b, w, sbb, sea, 51, 1, 21, 57, 7, 57, false);
        b.fill(w, sbb, 51, 4, 21, 53, 4, 53, P0, P0, false);

        for l in 0..4 {
            b.fill(w, sbb, 57 - l, l + 1, 21, 57 - l, l + 1, 57 - l, P1, P1, false);
        }

        for i1 in (23..53).step_by(3) {
            b.set(w, P1, 52, 5, i1, sbb);
        }

        b.set(w, P1, 52, 5, 52, sbb);
        b.fill(w, sbb, 51, 1, 52, 53, 3, 52, P0, P0, false);
        b.fill(w, sbb, 52, 1, 51, 52, 3, 53, P0, P0, false);
    }

    if isect(b, sbb, 0, 51, 57, 57) {
        b.fill(w, sbb, 7, 0, 51, 50, 0, 57, P0, P0, false);
        water(b, w, sbb, sea, 7, 1, 51, 50, 10, 57, false);

        for j1 in 0..4 {
            b.fill(w, sbb, j1 + 1, j1 + 1, 57 - j1, 56 - j1, j1 + 1, 57 - j1, P1, P1, false);
        }
    }
}

/// aql.h.f
fn h_f<W: WorldAccess>(b: &Base, w: &mut W, sbb: &BB, sea: i32) {
    if isect(b, sbb, 7, 21, 13, 50) {
        b.fill(w, sbb, 7, 0, 21, 13, 0, 50, P0, P0, false);
        water(b, w, sbb, sea, 7, 1, 21, 13, 10, 50, false);
        b.fill(w, sbb, 11, 8, 21, 13, 8, 53, P0, P0, false);

        for i in 0..4 {
            b.fill(w, sbb, i + 7, i + 5, 21, i + 7, i + 5, 54, P1, P1, false);
        }

        for j in (21..=45).step_by(3) {
            b.set(w, P1, 12, 9, j, sbb);
        }
    }

    if isect(b, sbb, 44, 21, 50, 54) {
        b.fill(w, sbb, 44, 0, 21, 50, 0, 50, P0, P0, false);
        water(b, w, sbb, sea, 44, 1, 21, 50, 10, 50, false);
        b.fill(w, sbb, 44, 8, 21, 46, 8, 53, P0, P0, false);

        for k in 0..4 {
            b.fill(w, sbb, 50 - k, k + 5, 21, 50 - k, k + 5, 54, P1, P1, false);
        }

        for l in (21..=45).step_by(3) {
            b.set(w, P1, 45, 9, l, sbb);
        }
    }

    if isect(b, sbb, 8, 44, 49, 54) {
        b.fill(w, sbb, 14, 0, 44, 43, 0, 50, P0, P0, false);
        water(b, w, sbb, sea, 14, 1, 44, 43, 10, 50, false);

        for i1 in (12..=45).step_by(3) {
            b.set(w, P1, i1, 9, 45, sbb);
            b.set(w, P1, i1, 9, 52, sbb);
            if i1 == 12 || i1 == 18 || i1 == 24 || i1 == 33 || i1 == 39 || i1 == 45 {
                b.set(w, P1, i1, 9, 47, sbb);
                b.set(w, P1, i1, 9, 50, sbb);
                b.set(w, P1, i1, 10, 45, sbb);
                b.set(w, P1, i1, 10, 46, sbb);
                b.set(w, P1, i1, 10, 51, sbb);
                b.set(w, P1, i1, 10, 52, sbb);
                b.set(w, P1, i1, 11, 47, sbb);
                b.set(w, P1, i1, 11, 50, sbb);
                b.set(w, P1, i1, 12, 48, sbb);
                b.set(w, P1, i1, 12, 49, sbb);
            }
        }

        for j1 in 0..3 {
            b.fill(w, sbb, 8 + j1, 5 + j1, 54, 49 - j1, 5 + j1, 54, P0, P0, false);
        }

        b.fill(w, sbb, 11, 8, 54, 46, 8, 54, P1, P1, false);
        b.fill(w, sbb, 14, 8, 44, 43, 8, 53, P0, P0, false);
    }
}

/// aql.h.g
fn h_g<W: WorldAccess>(b: &Base, w: &mut W, sbb: &BB, sea: i32) {
    if isect(b, sbb, 14, 21, 20, 43) {
        b.fill(w, sbb, 14, 0, 21, 20, 0, 43, P0, P0, false);
        water(b, w, sbb, sea, 14, 1, 22, 20, 14, 43, false);
        b.fill(w, sbb, 18, 12, 22, 20, 12, 39, P0, P0, false);
        b.fill(w, sbb, 18, 12, 21, 20, 12, 21, P1, P1, false);

        for i in 0..4 {
            b.fill(w, sbb, i + 14, i + 9, 21, i + 14, i + 9, 43 - i, P1, P1, false);
        }

        for j in (23..=39).step_by(3) {
            b.set(w, P1, 19, 13, j, sbb);
        }
    }

    if isect(b, sbb, 37, 21, 43, 43) {
        b.fill(w, sbb, 37, 0, 21, 43, 0, 43, P0, P0, false);
        water(b, w, sbb, sea, 37, 1, 22, 43, 14, 43, false);
        b.fill(w, sbb, 37, 12, 22, 39, 12, 39, P0, P0, false);
        b.fill(w, sbb, 37, 12, 21, 39, 12, 21, P1, P1, false);

        for k in 0..4 {
            b.fill(w, sbb, 43 - k, k + 9, 21, 43 - k, k + 9, 43 - k, P1, P1, false);
        }

        for l in (23..=39).step_by(3) {
            b.set(w, P1, 38, 13, l, sbb);
        }
    }

    if isect(b, sbb, 15, 37, 42, 43) {
        b.fill(w, sbb, 21, 0, 37, 36, 0, 43, P0, P0, false);
        water(b, w, sbb, sea, 21, 1, 37, 36, 14, 43, false);
        b.fill(w, sbb, 21, 12, 37, 36, 12, 39, P0, P0, false);

        for i1 in 0..4 {
            b.fill(w, sbb, 15 + i1, i1 + 9, 43 - i1, 42 - i1, i1 + 9, 43 - i1, P1, P1, false);
        }

        for j1 in (21..=36).step_by(3) {
            b.set(w, P1, j1, 13, 38, sbb);
        }
    }
}

/// aql.j OMCR 중심방 .a(adm, Random, aqe)
#[allow(unused_variables, unused_mut)]
fn core<W: WorldAccess>(b: &Base, rm: &Room, rooms: &[Room], o: i32, w: &mut W, r: &mut R, sbb: &BB, sea: i32) {
    replace_water(b, w, sbb, 1, 8, 0, 14, 8, 14, P0);
    let mut i = 7;
    let mut alz = P1;
    b.fill(w, sbb, 0, i, 0, 0, i, 15, alz, alz, false);
    b.fill(w, sbb, 15, i, 0, 15, i, 15, alz, alz, false);
    b.fill(w, sbb, 1, i, 0, 15, i, 0, alz, alz, false);
    b.fill(w, sbb, 1, i, 15, 14, i, 15, alz, alz, false);

    for k in 1..=6 {
        alz = P1;
        if k == 2 || k == 6 {
            alz = P0;
        }

        for j in (0..=15).step_by(15) {
            b.fill(w, sbb, j, k, 0, j, k, 1, alz, alz, false);
            b.fill(w, sbb, j, k, 6, j, k, 9, alz, alz, false);
            b.fill(w, sbb, j, k, 14, j, k, 15, alz, alz, false);
        }

        b.fill(w, sbb, 1, k, 0, 1, k, 0, alz, alz, false);
        b.fill(w, sbb, 6, k, 0, 9, k, 0, alz, alz, false);
        b.fill(w, sbb, 14, k, 0, 14, k, 0, alz, alz, false);
        b.fill(w, sbb, 1, k, 15, 14, k, 15, alz, alz, false);
    }

    b.fill(w, sbb, 6, 3, 6, 9, 6, 9, P2, P2, false);
    b.fill(w, sbb, 7, 4, 7, 8, 5, 8, st(41, 0), st(41, 0), false);

    for l in (3..=6).step_by(3) {
        for i1 in (6..=9).step_by(3) {
            b.set(w, LAMP, i1, l, 6, sbb);
            b.set(w, LAMP, i1, l, 9, sbb);
        }
    }

    b.fill(w, sbb, 5, 1, 6, 5, 2, 6, P1, P1, false);
    b.fill(w, sbb, 5, 1, 9, 5, 2, 9, P1, P1, false);
    b.fill(w, sbb, 10, 1, 6, 10, 2, 6, P1, P1, false);
    b.fill(w, sbb, 10, 1, 9, 10, 2, 9, P1, P1, false);
    b.fill(w, sbb, 6, 1, 5, 6, 2, 5, P1, P1, false);
    b.fill(w, sbb, 9, 1, 5, 9, 2, 5, P1, P1, false);
    b.fill(w, sbb, 6, 1, 10, 6, 2, 10, P1, P1, false);
    b.fill(w, sbb, 9, 1, 10, 9, 2, 10, P1, P1, false);
    b.fill(w, sbb, 5, 2, 5, 5, 6, 5, P1, P1, false);
    b.fill(w, sbb, 5, 2, 10, 5, 6, 10, P1, P1, false);
    b.fill(w, sbb, 10, 2, 5, 10, 6, 5, P1, P1, false);
    b.fill(w, sbb, 10, 2, 10, 10, 6, 10, P1, P1, false);
    b.fill(w, sbb, 5, 7, 1, 5, 7, 6, P1, P1, false);
    b.fill(w, sbb, 10, 7, 1, 10, 7, 6, P1, P1, false);
    b.fill(w, sbb, 5, 7, 9, 5, 7, 14, P1, P1, false);
    b.fill(w, sbb, 10, 7, 9, 10, 7, 14, P1, P1, false);
    b.fill(w, sbb, 1, 7, 5, 6, 7, 5, P1, P1, false);
    b.fill(w, sbb, 1, 7, 10, 6, 7, 10, P1, P1, false);
    b.fill(w, sbb, 9, 7, 5, 14, 7, 5, P1, P1, false);
    b.fill(w, sbb, 9, 7, 10, 14, 7, 10, P1, P1, false);
    b.fill(w, sbb, 2, 1, 2, 2, 1, 3, P1, P1, false);
    b.fill(w, sbb, 3, 1, 2, 3, 1, 2, P1, P1, false);
    b.fill(w, sbb, 13, 1, 2, 13, 1, 3, P1, P1, false);
    b.fill(w, sbb, 12, 1, 2, 12, 1, 2, P1, P1, false);
    b.fill(w, sbb, 2, 1, 12, 2, 1, 13, P1, P1, false);
    b.fill(w, sbb, 3, 1, 13, 3, 1, 13, P1, P1, false);
    b.fill(w, sbb, 13, 1, 12, 13, 1, 13, P1, P1, false);
    b.fill(w, sbb, 12, 1, 13, 12, 1, 13, P1, P1, false);
}

/// aql.k OMDXR .a(adm, Random, aqe)
#[allow(unused_variables, unused_mut)]
fn double_x<W: WorldAccess>(b: &Base, rm: &Room, rooms: &[Room], o: i32, w: &mut W, r: &mut R, sbb: &BB, sea: i32) {
    let v = &rooms[rm.b[5].unwrap()];
    let mut vx = rm;
    if rm.idx / 25 > 0 {
        floor(b, w, sbb, 8, 0, v.c[0]);
        floor(b, w, sbb, 0, 0, vx.c[0]);
    }

    if vx.b[1].is_none() {
        replace_water(b, w, sbb, 1, 4, 1, 7, 4, 6, P0);
    }

    if v.b[1].is_none() {
        replace_water(b, w, sbb, 8, 4, 1, 14, 4, 6, P0);
    }

    b.fill(w, sbb, 0, 3, 0, 0, 3, 7, P1, P1, false);
    b.fill(w, sbb, 15, 3, 0, 15, 3, 7, P1, P1, false);
    b.fill(w, sbb, 1, 3, 0, 15, 3, 0, P1, P1, false);
    b.fill(w, sbb, 1, 3, 7, 14, 3, 7, P1, P1, false);
    b.fill(w, sbb, 0, 2, 0, 0, 2, 7, P0, P0, false);
    b.fill(w, sbb, 15, 2, 0, 15, 2, 7, P0, P0, false);
    b.fill(w, sbb, 1, 2, 0, 15, 2, 0, P0, P0, false);
    b.fill(w, sbb, 1, 2, 7, 14, 2, 7, P0, P0, false);
    b.fill(w, sbb, 0, 1, 0, 0, 1, 7, P1, P1, false);
    b.fill(w, sbb, 15, 1, 0, 15, 1, 7, P1, P1, false);
    b.fill(w, sbb, 1, 1, 0, 15, 1, 0, P1, P1, false);
    b.fill(w, sbb, 1, 1, 7, 14, 1, 7, P1, P1, false);
    b.fill(w, sbb, 5, 1, 0, 10, 1, 4, P1, P1, false);
    b.fill(w, sbb, 6, 2, 0, 9, 2, 3, P0, P0, false);
    b.fill(w, sbb, 5, 3, 0, 10, 3, 4, P1, P1, false);
    b.set(w, LAMP, 6, 2, 3, sbb);
    b.set(w, LAMP, 9, 2, 3, sbb);
    if vx.c[3] {
        water(b, w, sbb, sea, 3, 1, 0, 4, 2, 0, false);
    }

    if vx.c[2] {
        water(b, w, sbb, sea, 3, 1, 7, 4, 2, 7, false);
    }

    if vx.c[4] {
        water(b, w, sbb, sea, 0, 1, 3, 0, 2, 4, false);
    }

    if v.c[3] {
        water(b, w, sbb, sea, 11, 1, 0, 12, 2, 0, false);
    }

    if v.c[2] {
        water(b, w, sbb, sea, 11, 1, 7, 12, 2, 7, false);
    }

    if v.c[5] {
        water(b, w, sbb, sea, 15, 1, 3, 15, 2, 4, false);
    }
}

/// aql.l OMDXYR .a(adm, Random, aqe)
#[allow(unused_variables, unused_mut)]
fn double_xy<W: WorldAccess>(b: &Base, rm: &Room, rooms: &[Room], o: i32, w: &mut W, r: &mut R, sbb: &BB, sea: i32) {
    let v = &rooms[rm.b[5].unwrap()];
    let mut vx = rm;
    let vxx = &rooms[vx.b[1].unwrap()];
    let vxxx = &rooms[v.b[1].unwrap()];
    if rm.idx / 25 > 0 {
        floor(b, w, sbb, 8, 0, v.c[0]);
        floor(b, w, sbb, 0, 0, vx.c[0]);
    }

    if vxx.b[1].is_none() {
        replace_water(b, w, sbb, 1, 8, 1, 7, 8, 6, P0);
    }

    if vxxx.b[1].is_none() {
        replace_water(b, w, sbb, 8, 8, 1, 14, 8, 6, P0);
    }

    for i in 1..=7 {
        let mut alz = P1;
        if i == 2 || i == 6 {
            alz = P0;
        }

        b.fill(w, sbb, 0, i, 0, 0, i, 7, alz, alz, false);
        b.fill(w, sbb, 15, i, 0, 15, i, 7, alz, alz, false);
        b.fill(w, sbb, 1, i, 0, 15, i, 0, alz, alz, false);
        b.fill(w, sbb, 1, i, 7, 14, i, 7, alz, alz, false);
    }

    b.fill(w, sbb, 2, 1, 3, 2, 7, 4, P1, P1, false);
    b.fill(w, sbb, 3, 1, 2, 4, 7, 2, P1, P1, false);
    b.fill(w, sbb, 3, 1, 5, 4, 7, 5, P1, P1, false);
    b.fill(w, sbb, 13, 1, 3, 13, 7, 4, P1, P1, false);
    b.fill(w, sbb, 11, 1, 2, 12, 7, 2, P1, P1, false);
    b.fill(w, sbb, 11, 1, 5, 12, 7, 5, P1, P1, false);
    b.fill(w, sbb, 5, 1, 3, 5, 3, 4, P1, P1, false);
    b.fill(w, sbb, 10, 1, 3, 10, 3, 4, P1, P1, false);
    b.fill(w, sbb, 5, 7, 2, 10, 7, 5, P1, P1, false);
    b.fill(w, sbb, 5, 5, 2, 5, 7, 2, P1, P1, false);
    b.fill(w, sbb, 10, 5, 2, 10, 7, 2, P1, P1, false);
    b.fill(w, sbb, 5, 5, 5, 5, 7, 5, P1, P1, false);
    b.fill(w, sbb, 10, 5, 5, 10, 7, 5, P1, P1, false);
    b.set(w, P1, 6, 6, 2, sbb);
    b.set(w, P1, 9, 6, 2, sbb);
    b.set(w, P1, 6, 6, 5, sbb);
    b.set(w, P1, 9, 6, 5, sbb);
    b.fill(w, sbb, 5, 4, 3, 6, 4, 4, P1, P1, false);
    b.fill(w, sbb, 9, 4, 3, 10, 4, 4, P1, P1, false);
    b.set(w, LAMP, 5, 4, 2, sbb);
    b.set(w, LAMP, 5, 4, 5, sbb);
    b.set(w, LAMP, 10, 4, 2, sbb);
    b.set(w, LAMP, 10, 4, 5, sbb);
    if vx.c[3] {
        water(b, w, sbb, sea, 3, 1, 0, 4, 2, 0, false);
    }

    if vx.c[2] {
        water(b, w, sbb, sea, 3, 1, 7, 4, 2, 7, false);
    }

    if vx.c[4] {
        water(b, w, sbb, sea, 0, 1, 3, 0, 2, 4, false);
    }

    if v.c[3] {
        water(b, w, sbb, sea, 11, 1, 0, 12, 2, 0, false);
    }

    if v.c[2] {
        water(b, w, sbb, sea, 11, 1, 7, 12, 2, 7, false);
    }

    if v.c[5] {
        water(b, w, sbb, sea, 15, 1, 3, 15, 2, 4, false);
    }

    if vxx.c[3] {
        water(b, w, sbb, sea, 3, 5, 0, 4, 6, 0, false);
    }

    if vxx.c[2] {
        water(b, w, sbb, sea, 3, 5, 7, 4, 6, 7, false);
    }

    if vxx.c[4] {
        water(b, w, sbb, sea, 0, 5, 3, 0, 6, 4, false);
    }

    if vxxx.c[3] {
        water(b, w, sbb, sea, 11, 5, 0, 12, 6, 0, false);
    }

    if vxxx.c[2] {
        water(b, w, sbb, sea, 11, 5, 7, 12, 6, 7, false);
    }

    if vxxx.c[5] {
        water(b, w, sbb, sea, 15, 5, 3, 15, 6, 4, false);
    }
}

/// aql.m OMDYR .a(adm, Random, aqe)
#[allow(unused_variables, unused_mut)]
fn double_y<W: WorldAccess>(b: &Base, rm: &Room, rooms: &[Room], o: i32, w: &mut W, r: &mut R, sbb: &BB, sea: i32) {
    if rm.idx / 25 > 0 {
        floor(b, w, sbb, 0, 0, rm.c[0]);
    }

    let v = &rooms[rm.b[1].unwrap()];
    if v.b[1].is_none() {
        replace_water(b, w, sbb, 1, 8, 1, 6, 8, 6, P0);
    }

    b.fill(w, sbb, 0, 4, 0, 0, 4, 7, P1, P1, false);
    b.fill(w, sbb, 7, 4, 0, 7, 4, 7, P1, P1, false);
    b.fill(w, sbb, 1, 4, 0, 6, 4, 0, P1, P1, false);
    b.fill(w, sbb, 1, 4, 7, 6, 4, 7, P1, P1, false);
    b.fill(w, sbb, 2, 4, 1, 2, 4, 2, P1, P1, false);
    b.fill(w, sbb, 1, 4, 2, 1, 4, 2, P1, P1, false);
    b.fill(w, sbb, 5, 4, 1, 5, 4, 2, P1, P1, false);
    b.fill(w, sbb, 6, 4, 2, 6, 4, 2, P1, P1, false);
    b.fill(w, sbb, 2, 4, 5, 2, 4, 6, P1, P1, false);
    b.fill(w, sbb, 1, 4, 5, 1, 4, 5, P1, P1, false);
    b.fill(w, sbb, 5, 4, 5, 5, 4, 6, P1, P1, false);
    b.fill(w, sbb, 6, 4, 5, 6, 4, 5, P1, P1, false);
    let mut vx = rm;

    for i in (1..=5).step_by(4) {
        let mut j = 0;
        if vx.c[3] {
            b.fill(w, sbb, 2, i, j, 2, i + 2, j, P1, P1, false);
            b.fill(w, sbb, 5, i, j, 5, i + 2, j, P1, P1, false);
            b.fill(w, sbb, 3, i + 2, j, 4, i + 2, j, P1, P1, false);
        } else {
            b.fill(w, sbb, 0, i, j, 7, i + 2, j, P1, P1, false);
            b.fill(w, sbb, 0, i + 1, j, 7, i + 1, j, P0, P0, false);
        }

        let mut b0 = 7;
        if vx.c[2] {
            b.fill(w, sbb, 2, i, b0, 2, i + 2, b0, P1, P1, false);
            b.fill(w, sbb, 5, i, b0, 5, i + 2, b0, P1, P1, false);
            b.fill(w, sbb, 3, i + 2, b0, 4, i + 2, b0, P1, P1, false);
        } else {
            b.fill(w, sbb, 0, i, b0, 7, i + 2, b0, P1, P1, false);
            b.fill(w, sbb, 0, i + 1, b0, 7, i + 1, b0, P0, P0, false);
        }

        let mut k = 0;
        if vx.c[4] {
            b.fill(w, sbb, k, i, 2, k, i + 2, 2, P1, P1, false);
            b.fill(w, sbb, k, i, 5, k, i + 2, 5, P1, P1, false);
            b.fill(w, sbb, k, i + 2, 3, k, i + 2, 4, P1, P1, false);
        } else {
            b.fill(w, sbb, k, i, 0, k, i + 2, 7, P1, P1, false);
            b.fill(w, sbb, k, i + 1, 0, k, i + 1, 7, P0, P0, false);
        }

        let mut b1 = 7;
        if vx.c[5] {
            b.fill(w, sbb, b1, i, 2, b1, i + 2, 2, P1, P1, false);
            b.fill(w, sbb, b1, i, 5, b1, i + 2, 5, P1, P1, false);
            b.fill(w, sbb, b1, i + 2, 3, b1, i + 2, 4, P1, P1, false);
        } else {
            b.fill(w, sbb, b1, i, 0, b1, i + 2, 7, P1, P1, false);
            b.fill(w, sbb, b1, i + 1, 0, b1, i + 1, 7, P0, P0, false);
        }

        vx = v;
    }
}

/// aql.n OMDYZR .a(adm, Random, aqe)
#[allow(unused_variables, unused_mut)]
fn double_yz<W: WorldAccess>(b: &Base, rm: &Room, rooms: &[Room], o: i32, w: &mut W, r: &mut R, sbb: &BB, sea: i32) {
    let v = &rooms[rm.b[2].unwrap()];
    let mut vx = rm;
    let vxx = &rooms[v.b[1].unwrap()];
    let vxxx = &rooms[vx.b[1].unwrap()];
    if rm.idx / 25 > 0 {
        floor(b, w, sbb, 0, 8, v.c[0]);
        floor(b, w, sbb, 0, 0, vx.c[0]);
    }

    if vxxx.b[1].is_none() {
        replace_water(b, w, sbb, 1, 8, 1, 6, 8, 7, P0);
    }

    if vxx.b[1].is_none() {
        replace_water(b, w, sbb, 1, 8, 8, 6, 8, 14, P0);
    }

    for i in 1..=7 {
        let mut alz = P1;
        if i == 2 || i == 6 {
            alz = P0;
        }

        b.fill(w, sbb, 0, i, 0, 0, i, 15, alz, alz, false);
        b.fill(w, sbb, 7, i, 0, 7, i, 15, alz, alz, false);
        b.fill(w, sbb, 1, i, 0, 6, i, 0, alz, alz, false);
        b.fill(w, sbb, 1, i, 15, 6, i, 15, alz, alz, false);
    }

    for j in 1..=7 {
        let mut alz = P2;
        if j == 2 || j == 6 {
            alz = LAMP;
        }

        b.fill(w, sbb, 3, j, 7, 4, j, 8, alz, alz, false);
    }

    if vx.c[3] {
        water(b, w, sbb, sea, 3, 1, 0, 4, 2, 0, false);
    }

    if vx.c[5] {
        water(b, w, sbb, sea, 7, 1, 3, 7, 2, 4, false);
    }

    if vx.c[4] {
        water(b, w, sbb, sea, 0, 1, 3, 0, 2, 4, false);
    }

    if v.c[2] {
        water(b, w, sbb, sea, 3, 1, 15, 4, 2, 15, false);
    }

    if v.c[4] {
        water(b, w, sbb, sea, 0, 1, 11, 0, 2, 12, false);
    }

    if v.c[5] {
        water(b, w, sbb, sea, 7, 1, 11, 7, 2, 12, false);
    }

    if vxxx.c[3] {
        water(b, w, sbb, sea, 3, 5, 0, 4, 6, 0, false);
    }

    if vxxx.c[5] {
        water(b, w, sbb, sea, 7, 5, 3, 7, 6, 4, false);
        b.fill(w, sbb, 5, 4, 2, 6, 4, 5, P1, P1, false);
        b.fill(w, sbb, 6, 1, 2, 6, 3, 2, P1, P1, false);
        b.fill(w, sbb, 6, 1, 5, 6, 3, 5, P1, P1, false);
    }

    if vxxx.c[4] {
        water(b, w, sbb, sea, 0, 5, 3, 0, 6, 4, false);
        b.fill(w, sbb, 1, 4, 2, 2, 4, 5, P1, P1, false);
        b.fill(w, sbb, 1, 1, 2, 1, 3, 2, P1, P1, false);
        b.fill(w, sbb, 1, 1, 5, 1, 3, 5, P1, P1, false);
    }

    if vxx.c[2] {
        water(b, w, sbb, sea, 3, 5, 15, 4, 6, 15, false);
    }

    if vxx.c[4] {
        water(b, w, sbb, sea, 0, 5, 11, 0, 6, 12, false);
        b.fill(w, sbb, 1, 4, 10, 2, 4, 13, P1, P1, false);
        b.fill(w, sbb, 1, 1, 10, 1, 3, 10, P1, P1, false);
        b.fill(w, sbb, 1, 1, 13, 1, 3, 13, P1, P1, false);
    }

    if vxx.c[5] {
        water(b, w, sbb, sea, 7, 5, 11, 7, 6, 12, false);
        b.fill(w, sbb, 5, 4, 10, 6, 4, 13, P1, P1, false);
        b.fill(w, sbb, 6, 1, 10, 6, 3, 10, P1, P1, false);
        b.fill(w, sbb, 6, 1, 13, 6, 3, 13, P1, P1, false);
    }
}

/// aql.o OMDZR .a(adm, Random, aqe)
#[allow(unused_variables, unused_mut)]
fn double_z<W: WorldAccess>(b: &Base, rm: &Room, rooms: &[Room], o: i32, w: &mut W, r: &mut R, sbb: &BB, sea: i32) {
    let v = &rooms[rm.b[2].unwrap()];
    let mut vx = rm;
    if rm.idx / 25 > 0 {
        floor(b, w, sbb, 0, 8, v.c[0]);
        floor(b, w, sbb, 0, 0, vx.c[0]);
    }

    if vx.b[1].is_none() {
        replace_water(b, w, sbb, 1, 4, 1, 6, 4, 7, P0);
    }

    if v.b[1].is_none() {
        replace_water(b, w, sbb, 1, 4, 8, 6, 4, 14, P0);
    }

    b.fill(w, sbb, 0, 3, 0, 0, 3, 15, P1, P1, false);
    b.fill(w, sbb, 7, 3, 0, 7, 3, 15, P1, P1, false);
    b.fill(w, sbb, 1, 3, 0, 7, 3, 0, P1, P1, false);
    b.fill(w, sbb, 1, 3, 15, 6, 3, 15, P1, P1, false);
    b.fill(w, sbb, 0, 2, 0, 0, 2, 15, P0, P0, false);
    b.fill(w, sbb, 7, 2, 0, 7, 2, 15, P0, P0, false);
    b.fill(w, sbb, 1, 2, 0, 7, 2, 0, P0, P0, false);
    b.fill(w, sbb, 1, 2, 15, 6, 2, 15, P0, P0, false);
    b.fill(w, sbb, 0, 1, 0, 0, 1, 15, P1, P1, false);
    b.fill(w, sbb, 7, 1, 0, 7, 1, 15, P1, P1, false);
    b.fill(w, sbb, 1, 1, 0, 7, 1, 0, P1, P1, false);
    b.fill(w, sbb, 1, 1, 15, 6, 1, 15, P1, P1, false);
    b.fill(w, sbb, 1, 1, 1, 1, 1, 2, P1, P1, false);
    b.fill(w, sbb, 6, 1, 1, 6, 1, 2, P1, P1, false);
    b.fill(w, sbb, 1, 3, 1, 1, 3, 2, P1, P1, false);
    b.fill(w, sbb, 6, 3, 1, 6, 3, 2, P1, P1, false);
    b.fill(w, sbb, 1, 1, 13, 1, 1, 14, P1, P1, false);
    b.fill(w, sbb, 6, 1, 13, 6, 1, 14, P1, P1, false);
    b.fill(w, sbb, 1, 3, 13, 1, 3, 14, P1, P1, false);
    b.fill(w, sbb, 6, 3, 13, 6, 3, 14, P1, P1, false);
    b.fill(w, sbb, 2, 1, 6, 2, 3, 6, P1, P1, false);
    b.fill(w, sbb, 5, 1, 6, 5, 3, 6, P1, P1, false);
    b.fill(w, sbb, 2, 1, 9, 2, 3, 9, P1, P1, false);
    b.fill(w, sbb, 5, 1, 9, 5, 3, 9, P1, P1, false);
    b.fill(w, sbb, 3, 2, 6, 4, 2, 6, P1, P1, false);
    b.fill(w, sbb, 3, 2, 9, 4, 2, 9, P1, P1, false);
    b.fill(w, sbb, 2, 2, 7, 2, 2, 8, P1, P1, false);
    b.fill(w, sbb, 5, 2, 7, 5, 2, 8, P1, P1, false);
    b.set(w, LAMP, 2, 2, 5, sbb);
    b.set(w, LAMP, 5, 2, 5, sbb);
    b.set(w, LAMP, 2, 2, 10, sbb);
    b.set(w, LAMP, 5, 2, 10, sbb);
    b.set(w, P1, 2, 3, 5, sbb);
    b.set(w, P1, 5, 3, 5, sbb);
    b.set(w, P1, 2, 3, 10, sbb);
    b.set(w, P1, 5, 3, 10, sbb);
    if vx.c[3] {
        water(b, w, sbb, sea, 3, 1, 0, 4, 2, 0, false);
    }

    if vx.c[5] {
        water(b, w, sbb, sea, 7, 1, 3, 7, 2, 4, false);
    }

    if vx.c[4] {
        water(b, w, sbb, sea, 0, 1, 3, 0, 2, 4, false);
    }

    if v.c[2] {
        water(b, w, sbb, sea, 3, 1, 15, 4, 2, 15, false);
    }

    if v.c[4] {
        water(b, w, sbb, sea, 0, 1, 11, 0, 2, 12, false);
    }

    if v.c[5] {
        water(b, w, sbb, sea, 7, 1, 11, 7, 2, 12, false);
    }
}

/// aql.p OMEntry .a(adm, Random, aqe)
#[allow(unused_variables, unused_mut)]
fn entry<W: WorldAccess>(b: &Base, rm: &Room, rooms: &[Room], o: i32, w: &mut W, r: &mut R, sbb: &BB, sea: i32) {
    b.fill(w, sbb, 0, 3, 0, 2, 3, 7, P1, P1, false);
    b.fill(w, sbb, 5, 3, 0, 7, 3, 7, P1, P1, false);
    b.fill(w, sbb, 0, 2, 0, 1, 2, 7, P1, P1, false);
    b.fill(w, sbb, 6, 2, 0, 7, 2, 7, P1, P1, false);
    b.fill(w, sbb, 0, 1, 0, 0, 1, 7, P1, P1, false);
    b.fill(w, sbb, 7, 1, 0, 7, 1, 7, P1, P1, false);
    b.fill(w, sbb, 0, 1, 7, 7, 3, 7, P1, P1, false);
    b.fill(w, sbb, 1, 1, 0, 2, 3, 0, P1, P1, false);
    b.fill(w, sbb, 5, 1, 0, 6, 3, 0, P1, P1, false);
    if rm.c[2] {
        water(b, w, sbb, sea, 3, 1, 7, 4, 2, 7, false);
    }

    if rm.c[4] {
        water(b, w, sbb, sea, 0, 1, 3, 1, 2, 4, false);
    }

    if rm.c[5] {
        water(b, w, sbb, sea, 6, 1, 3, 7, 2, 4, false);
    }
}

/// aql.q OMPenthouse .a(adm, Random, aqe)
#[allow(unused_variables, unused_mut)]
fn penthouse<W: WorldAccess>(b: &Base, rm: &Room, rooms: &[Room], o: i32, w: &mut W, r: &mut R, sbb: &BB, sea: i32, spawns: &mut Vec<(i32, i32, i32)>) {
    b.fill(w, sbb, 2, -1, 2, 11, -1, 11, P1, P1, false);
    b.fill(w, sbb, 0, -1, 0, 1, -1, 11, P0, P0, false);
    b.fill(w, sbb, 12, -1, 0, 13, -1, 11, P0, P0, false);
    b.fill(w, sbb, 2, -1, 0, 11, -1, 1, P0, P0, false);
    b.fill(w, sbb, 2, -1, 12, 11, -1, 13, P0, P0, false);
    b.fill(w, sbb, 0, 0, 0, 0, 0, 13, P1, P1, false);
    b.fill(w, sbb, 13, 0, 0, 13, 0, 13, P1, P1, false);
    b.fill(w, sbb, 1, 0, 0, 12, 0, 0, P1, P1, false);
    b.fill(w, sbb, 1, 0, 13, 12, 0, 13, P1, P1, false);

    for i in (2..=11).step_by(3) {
        b.set(w, LAMP, 0, 0, i, sbb);
        b.set(w, LAMP, 13, 0, i, sbb);
        b.set(w, LAMP, i, 0, 0, sbb);
    }

    b.fill(w, sbb, 2, 0, 3, 4, 0, 9, P1, P1, false);
    b.fill(w, sbb, 9, 0, 3, 11, 0, 9, P1, P1, false);
    b.fill(w, sbb, 4, 0, 9, 9, 0, 11, P1, P1, false);
    b.set(w, P1, 5, 0, 8, sbb);
    b.set(w, P1, 8, 0, 8, sbb);
    b.set(w, P1, 10, 0, 10, sbb);
    b.set(w, P1, 3, 0, 10, sbb);
    b.fill(w, sbb, 3, 0, 3, 3, 0, 7, P2, P2, false);
    b.fill(w, sbb, 10, 0, 3, 10, 0, 7, P2, P2, false);
    b.fill(w, sbb, 6, 0, 10, 7, 0, 10, P2, P2, false);
    let mut l = 3;

    for j in 0..2 {
        for k in (2..=8).step_by(3) {
            b.fill(w, sbb, l, 0, k, l, 2, k, P1, P1, false);
        }

        l = 10;
    }

    b.fill(w, sbb, 5, 0, 10, 5, 2, 10, P1, P1, false);
    b.fill(w, sbb, 8, 0, 10, 8, 2, 10, P1, P1, false);
    b.fill(w, sbb, 6, -1, 7, 7, -1, 8, P2, P2, false);
    water(b, w, sbb, sea, 6, -1, 3, 7, -1, 4, false);
    /* 엘더 가디언 6, 1, 6 */
    elder(b, sbb, 6, 1, 6, spawns);
}

/// aql.r.a(adm, aqe, x, y, z) — 그 자리가 생성 중인 청크 상자 안이면 엘더 자리로 남긴다
fn elder(b: &Base, sbb: &BB, x: i32, y: i32, z: i32, spawns: &mut Vec<(i32, i32, i32)>) {
    let p = (b.wx(x, z), b.wy(y), b.wz(x, z));
    if sbb.contains(p.0, p.1, p.2) {
        spawns.push(p);
    }
}

/// aql.s OMSimple .a(adm, Random, aqe)
#[allow(unused_variables, unused_mut)]
fn simple<W: WorldAccess>(b: &Base, rm: &Room, rooms: &[Room], o: i32, w: &mut W, r: &mut R, sbb: &BB, sea: i32) {
    if rm.idx / 25 > 0 {
        floor(b, w, sbb, 0, 0, rm.c[0]);
    }

    if rm.b[1].is_none() {
        replace_water(b, w, sbb, 1, 4, 1, 6, 4, 6, P0);
    }

    let mut flag = o != 0 && r.next_bool() && !rm.c[0] && !rm.c[1] && rm.count() > 1;
    if o == 0 {
        b.fill(w, sbb, 0, 1, 0, 2, 1, 2, P1, P1, false);
        b.fill(w, sbb, 0, 3, 0, 2, 3, 2, P1, P1, false);
        b.fill(w, sbb, 0, 2, 0, 0, 2, 2, P0, P0, false);
        b.fill(w, sbb, 1, 2, 0, 2, 2, 0, P0, P0, false);
        b.set(w, LAMP, 1, 2, 1, sbb);
        b.fill(w, sbb, 5, 1, 0, 7, 1, 2, P1, P1, false);
        b.fill(w, sbb, 5, 3, 0, 7, 3, 2, P1, P1, false);
        b.fill(w, sbb, 7, 2, 0, 7, 2, 2, P0, P0, false);
        b.fill(w, sbb, 5, 2, 0, 6, 2, 0, P0, P0, false);
        b.set(w, LAMP, 6, 2, 1, sbb);
        b.fill(w, sbb, 0, 1, 5, 2, 1, 7, P1, P1, false);
        b.fill(w, sbb, 0, 3, 5, 2, 3, 7, P1, P1, false);
        b.fill(w, sbb, 0, 2, 5, 0, 2, 7, P0, P0, false);
        b.fill(w, sbb, 1, 2, 7, 2, 2, 7, P0, P0, false);
        b.set(w, LAMP, 1, 2, 6, sbb);
        b.fill(w, sbb, 5, 1, 5, 7, 1, 7, P1, P1, false);
        b.fill(w, sbb, 5, 3, 5, 7, 3, 7, P1, P1, false);
        b.fill(w, sbb, 7, 2, 5, 7, 2, 7, P0, P0, false);
        b.fill(w, sbb, 5, 2, 7, 6, 2, 7, P0, P0, false);
        b.set(w, LAMP, 6, 2, 6, sbb);
        if rm.c[3] {
            b.fill(w, sbb, 3, 3, 0, 4, 3, 0, P1, P1, false);
        } else {
            b.fill(w, sbb, 3, 3, 0, 4, 3, 1, P1, P1, false);
            b.fill(w, sbb, 3, 2, 0, 4, 2, 0, P0, P0, false);
            b.fill(w, sbb, 3, 1, 0, 4, 1, 1, P1, P1, false);
        }

        if rm.c[2] {
            b.fill(w, sbb, 3, 3, 7, 4, 3, 7, P1, P1, false);
        } else {
            b.fill(w, sbb, 3, 3, 6, 4, 3, 7, P1, P1, false);
            b.fill(w, sbb, 3, 2, 7, 4, 2, 7, P0, P0, false);
            b.fill(w, sbb, 3, 1, 6, 4, 1, 7, P1, P1, false);
        }

        if rm.c[4] {
            b.fill(w, sbb, 0, 3, 3, 0, 3, 4, P1, P1, false);
        } else {
            b.fill(w, sbb, 0, 3, 3, 1, 3, 4, P1, P1, false);
            b.fill(w, sbb, 0, 2, 3, 0, 2, 4, P0, P0, false);
            b.fill(w, sbb, 0, 1, 3, 1, 1, 4, P1, P1, false);
        }

        if rm.c[5] {
            b.fill(w, sbb, 7, 3, 3, 7, 3, 4, P1, P1, false);
        } else {
            b.fill(w, sbb, 6, 3, 3, 7, 3, 4, P1, P1, false);
            b.fill(w, sbb, 7, 2, 3, 7, 2, 4, P0, P0, false);
            b.fill(w, sbb, 6, 1, 3, 7, 1, 4, P1, P1, false);
        }
    } else if o == 1 {
        b.fill(w, sbb, 2, 1, 2, 2, 3, 2, P1, P1, false);
        b.fill(w, sbb, 2, 1, 5, 2, 3, 5, P1, P1, false);
        b.fill(w, sbb, 5, 1, 5, 5, 3, 5, P1, P1, false);
        b.fill(w, sbb, 5, 1, 2, 5, 3, 2, P1, P1, false);
        b.set(w, LAMP, 2, 2, 2, sbb);
        b.set(w, LAMP, 2, 2, 5, sbb);
        b.set(w, LAMP, 5, 2, 5, sbb);
        b.set(w, LAMP, 5, 2, 2, sbb);
        b.fill(w, sbb, 0, 1, 0, 1, 3, 0, P1, P1, false);
        b.fill(w, sbb, 0, 1, 1, 0, 3, 1, P1, P1, false);
        b.fill(w, sbb, 0, 1, 7, 1, 3, 7, P1, P1, false);
        b.fill(w, sbb, 0, 1, 6, 0, 3, 6, P1, P1, false);
        b.fill(w, sbb, 6, 1, 7, 7, 3, 7, P1, P1, false);
        b.fill(w, sbb, 7, 1, 6, 7, 3, 6, P1, P1, false);
        b.fill(w, sbb, 6, 1, 0, 7, 3, 0, P1, P1, false);
        b.fill(w, sbb, 7, 1, 1, 7, 3, 1, P1, P1, false);
        b.set(w, P0, 1, 2, 0, sbb);
        b.set(w, P0, 0, 2, 1, sbb);
        b.set(w, P0, 1, 2, 7, sbb);
        b.set(w, P0, 0, 2, 6, sbb);
        b.set(w, P0, 6, 2, 7, sbb);
        b.set(w, P0, 7, 2, 6, sbb);
        b.set(w, P0, 6, 2, 0, sbb);
        b.set(w, P0, 7, 2, 1, sbb);
        if !rm.c[3] {
            b.fill(w, sbb, 1, 3, 0, 6, 3, 0, P1, P1, false);
            b.fill(w, sbb, 1, 2, 0, 6, 2, 0, P0, P0, false);
            b.fill(w, sbb, 1, 1, 0, 6, 1, 0, P1, P1, false);
        }

        if !rm.c[2] {
            b.fill(w, sbb, 1, 3, 7, 6, 3, 7, P1, P1, false);
            b.fill(w, sbb, 1, 2, 7, 6, 2, 7, P0, P0, false);
            b.fill(w, sbb, 1, 1, 7, 6, 1, 7, P1, P1, false);
        }

        if !rm.c[4] {
            b.fill(w, sbb, 0, 3, 1, 0, 3, 6, P1, P1, false);
            b.fill(w, sbb, 0, 2, 1, 0, 2, 6, P0, P0, false);
            b.fill(w, sbb, 0, 1, 1, 0, 1, 6, P1, P1, false);
        }

        if !rm.c[5] {
            b.fill(w, sbb, 7, 3, 1, 7, 3, 6, P1, P1, false);
            b.fill(w, sbb, 7, 2, 1, 7, 2, 6, P0, P0, false);
            b.fill(w, sbb, 7, 1, 1, 7, 1, 6, P1, P1, false);
        }
    } else if o == 2 {
        b.fill(w, sbb, 0, 1, 0, 0, 1, 7, P1, P1, false);
        b.fill(w, sbb, 7, 1, 0, 7, 1, 7, P1, P1, false);
        b.fill(w, sbb, 1, 1, 0, 6, 1, 0, P1, P1, false);
        b.fill(w, sbb, 1, 1, 7, 6, 1, 7, P1, P1, false);
        b.fill(w, sbb, 0, 2, 0, 0, 2, 7, P2, P2, false);
        b.fill(w, sbb, 7, 2, 0, 7, 2, 7, P2, P2, false);
        b.fill(w, sbb, 1, 2, 0, 6, 2, 0, P2, P2, false);
        b.fill(w, sbb, 1, 2, 7, 6, 2, 7, P2, P2, false);
        b.fill(w, sbb, 0, 3, 0, 0, 3, 7, P1, P1, false);
        b.fill(w, sbb, 7, 3, 0, 7, 3, 7, P1, P1, false);
        b.fill(w, sbb, 1, 3, 0, 6, 3, 0, P1, P1, false);
        b.fill(w, sbb, 1, 3, 7, 6, 3, 7, P1, P1, false);
        b.fill(w, sbb, 0, 1, 3, 0, 2, 4, P2, P2, false);
        b.fill(w, sbb, 7, 1, 3, 7, 2, 4, P2, P2, false);
        b.fill(w, sbb, 3, 1, 0, 4, 2, 0, P2, P2, false);
        b.fill(w, sbb, 3, 1, 7, 4, 2, 7, P2, P2, false);
        if rm.c[3] {
            water(b, w, sbb, sea, 3, 1, 0, 4, 2, 0, false);
        }

        if rm.c[2] {
            water(b, w, sbb, sea, 3, 1, 7, 4, 2, 7, false);
        }

        if rm.c[4] {
            water(b, w, sbb, sea, 0, 1, 3, 0, 2, 4, false);
        }

        if rm.c[5] {
            water(b, w, sbb, sea, 7, 1, 3, 7, 2, 4, false);
        }
    }

    if flag {
        b.fill(w, sbb, 3, 1, 3, 4, 1, 4, P1, P1, false);
        b.fill(w, sbb, 3, 2, 3, 4, 2, 4, P0, P0, false);
        b.fill(w, sbb, 3, 3, 3, 4, 3, 4, P1, P1, false);
    }
}

/// aql.t OMSimpleT .a(adm, Random, aqe)
#[allow(unused_variables, unused_mut)]
fn simple_top<W: WorldAccess>(b: &Base, rm: &Room, rooms: &[Room], o: i32, w: &mut W, r: &mut R, sbb: &BB, sea: i32) {
    if rm.idx / 25 > 0 {
        floor(b, w, sbb, 0, 0, rm.c[0]);
    }

    if rm.b[1].is_none() {
        replace_water(b, w, sbb, 1, 4, 1, 6, 4, 6, P0);
    }

    for i in 1..=6 {
        for j in 1..=6 {
            if r.next_int_n(3) != 0 {
                let mut k = 2 + (if r.next_int_n(4) == 0 { 0 } else { 1 });
                b.fill(w, sbb, i, k, j, i, 3, j, st(19, 1), st(19, 1), false);
            }
        }
    }

    b.fill(w, sbb, 0, 1, 0, 0, 1, 7, P1, P1, false);
    b.fill(w, sbb, 7, 1, 0, 7, 1, 7, P1, P1, false);
    b.fill(w, sbb, 1, 1, 0, 6, 1, 0, P1, P1, false);
    b.fill(w, sbb, 1, 1, 7, 6, 1, 7, P1, P1, false);
    b.fill(w, sbb, 0, 2, 0, 0, 2, 7, P2, P2, false);
    b.fill(w, sbb, 7, 2, 0, 7, 2, 7, P2, P2, false);
    b.fill(w, sbb, 1, 2, 0, 6, 2, 0, P2, P2, false);
    b.fill(w, sbb, 1, 2, 7, 6, 2, 7, P2, P2, false);
    b.fill(w, sbb, 0, 3, 0, 0, 3, 7, P1, P1, false);
    b.fill(w, sbb, 7, 3, 0, 7, 3, 7, P1, P1, false);
    b.fill(w, sbb, 1, 3, 0, 6, 3, 0, P1, P1, false);
    b.fill(w, sbb, 1, 3, 7, 6, 3, 7, P1, P1, false);
    b.fill(w, sbb, 0, 1, 3, 0, 2, 4, P2, P2, false);
    b.fill(w, sbb, 7, 1, 3, 7, 2, 4, P2, P2, false);
    b.fill(w, sbb, 3, 1, 0, 4, 2, 0, P2, P2, false);
    b.fill(w, sbb, 3, 1, 7, 4, 2, 7, P2, P2, false);
    if rm.c[3] {
        water(b, w, sbb, sea, 3, 1, 0, 4, 2, 0, false);
    }
}

/// aql.u OMWing(날개) .a(adm, Random, aqe)
#[allow(unused_variables, unused_mut)]
fn wing<W: WorldAccess>(b: &Base, rm: &Room, rooms: &[Room], o: i32, w: &mut W, r: &mut R, sbb: &BB, sea: i32, spawns: &mut Vec<(i32, i32, i32)>) {
    if o == 0 {
        for i in 0..4 {
            b.fill(w, sbb, 10 - i, 3 - i, 20 - i, 12 + i, 3 - i, 20, P1, P1, false);
        }

        b.fill(w, sbb, 7, 0, 6, 15, 0, 16, P1, P1, false);
        b.fill(w, sbb, 6, 0, 6, 6, 3, 20, P1, P1, false);
        b.fill(w, sbb, 16, 0, 6, 16, 3, 20, P1, P1, false);
        b.fill(w, sbb, 7, 1, 7, 7, 1, 20, P1, P1, false);
        b.fill(w, sbb, 15, 1, 7, 15, 1, 20, P1, P1, false);
        b.fill(w, sbb, 7, 1, 6, 9, 3, 6, P1, P1, false);
        b.fill(w, sbb, 13, 1, 6, 15, 3, 6, P1, P1, false);
        b.fill(w, sbb, 8, 1, 7, 9, 1, 7, P1, P1, false);
        b.fill(w, sbb, 13, 1, 7, 14, 1, 7, P1, P1, false);
        b.fill(w, sbb, 9, 0, 5, 13, 0, 5, P1, P1, false);
        b.fill(w, sbb, 10, 0, 7, 12, 0, 7, P2, P2, false);
        b.fill(w, sbb, 8, 0, 10, 8, 0, 12, P2, P2, false);
        b.fill(w, sbb, 14, 0, 10, 14, 0, 12, P2, P2, false);

        for i1 in (7..=18).rev().step_by(3) {
            b.set(w, LAMP, 6, 3, i1, sbb);
            b.set(w, LAMP, 16, 3, i1, sbb);
        }

        b.set(w, LAMP, 10, 0, 10, sbb);
        b.set(w, LAMP, 12, 0, 10, sbb);
        b.set(w, LAMP, 10, 0, 12, sbb);
        b.set(w, LAMP, 12, 0, 12, sbb);
        b.set(w, LAMP, 8, 3, 6, sbb);
        b.set(w, LAMP, 14, 3, 6, sbb);
        b.set(w, P1, 4, 2, 4, sbb);
        b.set(w, LAMP, 4, 1, 4, sbb);
        b.set(w, P1, 4, 0, 4, sbb);
        b.set(w, P1, 18, 2, 4, sbb);
        b.set(w, LAMP, 18, 1, 4, sbb);
        b.set(w, P1, 18, 0, 4, sbb);
        b.set(w, P1, 4, 2, 18, sbb);
        b.set(w, LAMP, 4, 1, 18, sbb);
        b.set(w, P1, 4, 0, 18, sbb);
        b.set(w, P1, 18, 2, 18, sbb);
        b.set(w, LAMP, 18, 1, 18, sbb);
        b.set(w, P1, 18, 0, 18, sbb);
        b.set(w, P1, 9, 7, 20, sbb);
        b.set(w, P1, 13, 7, 20, sbb);
        b.fill(w, sbb, 6, 0, 21, 7, 4, 21, P1, P1, false);
        b.fill(w, sbb, 15, 0, 21, 16, 4, 21, P1, P1, false);
        /* 엘더 가디언 11, 2, 16 */
        elder(b, sbb, 11, 2, 16, spawns);
    } else if o == 1 {
        b.fill(w, sbb, 9, 3, 18, 13, 3, 20, P1, P1, false);
        b.fill(w, sbb, 9, 0, 18, 9, 2, 18, P1, P1, false);
        b.fill(w, sbb, 13, 0, 18, 13, 2, 18, P1, P1, false);
        let mut j1 = 9;
        let mut j = 20;
        let mut k = 5;

        for l in 0..2 {
            b.set(w, P1, j1, k + 1, j, sbb);
            b.set(w, LAMP, j1, k, j, sbb);
            b.set(w, P1, j1, k - 1, j, sbb);
            j1 = 13;
        }

        b.fill(w, sbb, 7, 3, 7, 15, 3, 14, P1, P1, false);
        let mut b0 = 10;

        for k1 in 0..2 {
            b.fill(w, sbb, b0, 0, 10, b0, 6, 10, P1, P1, false);
            b.fill(w, sbb, b0, 0, 12, b0, 6, 12, P1, P1, false);
            b.set(w, LAMP, b0, 0, 10, sbb);
            b.set(w, LAMP, b0, 0, 12, sbb);
            b.set(w, LAMP, b0, 4, 10, sbb);
            b.set(w, LAMP, b0, 4, 12, sbb);
            b0 = 12;
        }

        b0 = 8;

        for l1 in 0..2 {
            b.fill(w, sbb, b0, 0, 7, b0, 2, 7, P1, P1, false);
            b.fill(w, sbb, b0, 0, 14, b0, 2, 14, P1, P1, false);
            b0 = 14;
        }

        b.fill(w, sbb, 8, 3, 8, 8, 3, 13, P2, P2, false);
        b.fill(w, sbb, 14, 3, 8, 14, 3, 13, P2, P2, false);
        /* 엘더 가디언 11, 5, 13 */
        elder(b, sbb, 11, 5, 13, spawns);
    }
}

#[cfg(test)]
mod tests {
    use crate::vanilla::VanillaWorld;
    use crate::{Generator, WorldType};

    /// 시드 199 는 스폰 둘레에 해저 신전이 있다 (docs/lanes/rsingle-gen.md). 조각이 남긴 엘더 자리 3곳.
    #[test]
    fn elder_positions_recorded() {
        let mut vw = VanillaWorld::new(Generator::new(199, WorldType::Default));
        let (sx, _sy, sz) = vw.find_spawn();
        // 정품 첫 적재와 같은 스폰 ±192 (25×25 청크)
        vw.load_spawn_area(sx, sz);
        let spawns = vw.g.take_structure_spawns();
        assert_eq!(spawns.len(), 3, "엘더 3마리 자리: {spawns:?}");
        assert!(spawns.iter().all(|p| (0..256).contains(&p.1)));
        assert!(spawns.windows(2).all(|w| w[0] != w[1]));
        eprintln!("[수치] 엘더 자리 {spawns:?}");
    }
}
