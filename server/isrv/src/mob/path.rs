//! 길찾기: 정품 asy PathFinder (A*, 거리 제곱 비용 — 1.8 그대로), asu Path(이진 힙), ata WalkNodeProcessor(칸 판정),
//! asx PathEntity, sw/sv PathNavigate(Ground) 의 따라가기·직선 지름길·막힘 검사.

use super::blocks::{floor, table, Kind, MAT_AIR, MAT_LAVA, MAT_WATER};
use super::phys::{Aabb, BlockAccess, DVec3};

#[derive(Clone, Copy, Debug)]
struct Point {
    x: i32,
    y: i32,
    z: i32,
    /// 힙 안 자리 (-1 = 밖)
    index: i32,
    total: f32,
    to_next: f32,
    to_target: f32,
    prev: i32,
    visited: bool,
}

impl Point {
    fn dist(&self, o: &Point) -> f32 {
        let (a, b, c) = ((o.x - self.x) as f32, (o.y - self.y) as f32, (o.z - self.z) as f32);
        (a * a + b * b + c * c).sqrt()
    }
    fn dist_sq(&self, o: &Point) -> f32 {
        let (a, b, c) = ((o.x - self.x) as f32, (o.y - self.y) as f32, (o.z - self.z) as f32);
        a * a + b * b + c * c
    }
}

/// asx PathEntity
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub points: Vec<(i32, i32, i32)>,
    pub index: usize,
    pub len: usize,
}

impl Path {
    pub fn finished(&self) -> bool {
        self.index >= self.len
    }
    pub fn last(&self) -> Option<(i32, i32, i32)> {
        if self.len > 0 {
            Some(self.points[self.len - 1])
        } else {
            None
        }
    }
    /// asx.a(pk, int): 칸 + (int)(너비+1) × 0.5
    pub fn vec(&self, width: f32, i: usize) -> DVec3 {
        let (x, y, z) = self.points[i];
        let o = ((width + 1.0) as i32) as f64 * 0.5;
        DVec3::new(x as f64 + o, y as f64, z as f64 + o)
    }
    fn same(&self, o: &Path) -> bool {
        self.points == o.points
    }
}

/// 몹 쪽 정보 (길찾기에 필요한 것만)
#[derive(Clone, Copy, Debug)]
pub struct Walker {
    pub pos: DVec3,
    pub bb: Aabb,
    pub width: f32,
    pub height: f32,
    pub in_water: bool,
    pub in_lava: bool,
    pub on_ground: bool,
    /// pk.aE getMaxFallHeight
    pub max_fall: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NodeFlags {
    pub enter_doors: bool,
    pub break_doors: bool,
    pub avoid_water: bool,
    pub can_swim: bool,
}

/// afh.b(adq, cj) isPassable — 덮어쓴 블록들 (agt 울타리·akl 벽 false, agh 문·agu 울타리문·akh 다락문 열림, ajp 눈 < 5겹,
/// ahv 액체는 용암 아님, afa 깃발·ajl 표지판·afd 누름판 true) + 나머지 !Material.blocksMovement
pub fn passable<B: BlockAccess + ?Sized>(w: &B, x: i32, y: i32, z: i32) -> bool {
    let t = table();
    let raw = if (0..256).contains(&y) { w.raw(x, y, z) } else { 0 };
    let id = t.id(raw);
    let meta = t.meta(raw);
    match id {
        85 | 113 | 188..=192 | 139 => false,
        64 | 71 | 193..=197 => {
            // 문 열림은 아래쪽 반의 bit 4
            let lower = if meta & 8 != 0 { t.meta(w.raw(x, y - 1, z)) } else { meta };
            lower & 4 != 0
        }
        107 | 183..=187 => meta & 4 != 0,
        96 | 167 => meta & 4 == 0,
        78 => (meta & 7) + 1 < 5,
        8 | 9 => true,
        10 | 11 => false,
        176 | 177 | 63 | 68 | 70 | 72 | 147 | 148 => true,
        _ => !t.blocks[id as usize].mblocks,
    }
}

fn is_rail(id: u16) -> bool {
    matches!(id, 27 | 28 | 66 | 157)
}

/// ata.a(adq, pk, x,y,z, sx,sy,sz, avoidWater, breakDoors, enterDoors) getVerticalOffset 의 칸 판정:
/// 2 = 물/다락문 있음(지날 수 있음), 1 = 열림, 0 = 막힘, -1 = 물 피함, -2 = 용암, -3 = 울타리/레일, -4 = 다락문
pub(crate) fn vertical_offset<B: BlockAccess + ?Sized>(w: &B, e: &Walker, x: i32, y: i32, z: i32, s: (i32, i32, i32), f: &NodeFlags) -> i32 {
    let t = table();
    let mut wet = false;
    let epos = (floor(e.pos.x), floor(e.pos.y), floor(e.pos.z));
    for i in x..x + s.0 {
        for j in y..y + s.1 {
            for k in z..z + s.2 {
                let raw = if (0..256).contains(&j) { w.raw(i, j, k) } else { 0 };
                // ---- engfix ---- v5 모드 블록: 표(t.id)는 번호 256 이상을 공기로 읽는다 → 길찾기가 모드 블록을 뚫고 지나갔다.
                // 정품 갈래 그대로: 재질이 있고 !isPassable(충돌 상자가 있음) 이면 0 (막힘), 통과 블록이면 다음 칸
                if raw >> 4 >= crate::v5::BLOCK_MIN {
                    if crate::block::row(raw >> 4).blocks_move {
                        return 0;
                    }
                    continue;
                }
                let id = t.id(raw);
                let info = &t.blocks[id as usize];
                if info.mat == MAT_AIR {
                    continue;
                }
                let door = info.kind == Kind::Door;
                let wood = info.mat == b'd';
                if id == 96 || id == 167 {
                    wet = true;
                } else if id != 8 && id != 9 {
                    if !f.enter_doors && door && wood {
                        return 0;
                    }
                } else {
                    if f.avoid_water {
                        return -1;
                    }
                    wet = true;
                }
                if is_rail(id) {
                    let here = t.id(w.raw(epos.0, epos.1, epos.2));
                    let below = t.id(w.raw(epos.0, epos.1 - 1, epos.2));
                    if !is_rail(here) && !is_rail(below) {
                        return -3;
                    }
                } else if !passable(w, i, j, k) && !(f.break_doors && door && wood) {
                    if matches!(info.kind, Kind::Fence | Kind::FenceGate | Kind::Wall) {
                        return -3;
                    }
                    if id == 96 || id == 167 {
                        return -4;
                    }
                    if info.mat != MAT_LAVA {
                        return 0;
                    }
                    if !e.in_lava {
                        return -2;
                    }
                }
            }
        }
    }
    if wet {
        2
    } else {
        1
    }
}

struct Finder<'a, B: BlockAccess + ?Sized> {
    w: &'a B,
    e: Walker,
    flags: NodeFlags,
    size: (i32, i32, i32),
    nodes: Vec<Point>,
    map: std::collections::HashMap<(i32, i32, i32), usize>,
    heap: Vec<usize>,
    /// ata.h 를 시작 칸 동안만 끄는 정품 동작 (canSwim + 물 속 시작)
    avoid_water_now: bool,
}

impl<'a, B: BlockAccess + ?Sized> Finder<'a, B> {
    fn open(&mut self, x: i32, y: i32, z: i32) -> usize {
        if let Some(&i) = self.map.get(&(x, y, z)) {
            return i;
        }
        let i = self.nodes.len();
        self.nodes.push(Point { x, y, z, index: -1, total: 0.0, to_next: 0.0, to_target: 0.0, prev: -1, visited: false });
        self.map.insert((x, y, z), i);
        i
    }
    fn vo(&self, x: i32, y: i32, z: i32) -> i32 {
        let mut f = self.flags;
        f.avoid_water = self.avoid_water_now;
        vertical_offset(self.w, &self.e, x, y, z, self.size, &f)
    }
    /// ata.a(pk, x, y, z, stepUp) getSafePoint
    fn safe_point(&mut self, x: i32, mut y: i32, z: i32, step: i32) -> Option<usize> {
        let mut p = None;
        let v = self.vo(x, y, z);
        if v == 2 {
            return Some(self.open(x, y, z));
        }
        if v == 1 {
            p = Some(self.open(x, y, z));
        }
        if p.is_none() && step > 0 && v != -3 && v != -4 && self.vo(x, y + step, z) == 1 {
            p = Some(self.open(x, y + step, z));
            y += step;
        }
        if p.is_some() {
            let mut fall = 0;
            let mut k = 0;
            while y > 0 {
                k = self.vo(x, y - 1, z);
                if self.avoid_water_now && k == -1 {
                    return None;
                }
                if k != 1 {
                    break;
                }
                if fall >= self.e.max_fall {
                    return None;
                }
                fall += 1;
                y -= 1;
                if y <= 0 {
                    return None;
                }
                p = Some(self.open(x, y, z));
            }
            if k == -2 {
                return None;
            }
        }
        p
    }
    /// ata.a(asv[], pk, cur, target, max) findPathOptions: 남·서·동·북 순서
    fn options(&mut self, cur: usize, target: usize, max: f32) -> Vec<usize> {
        let (x, y, z) = (self.nodes[cur].x, self.nodes[cur].y, self.nodes[cur].z);
        let step = if self.vo(x, y + 1, z) == 1 { 1 } else { 0 };
        let cands = [self.safe_point(x, y, z + 1, step), self.safe_point(x - 1, y, z, step), self.safe_point(x + 1, y, z, step), self.safe_point(x, y, z - 1, step)];
        let t = self.nodes[target];
        cands.into_iter().flatten().filter(|&p| !self.nodes[p].visited && self.nodes[p].dist(&t) < max).collect()
    }
    // asu 이진 힙 (정품과 같은 동작이어야 같은 길)
    fn heap_add(&mut self, n: usize) {
        let i = self.heap.len();
        self.heap.push(n);
        self.nodes[n].index = i as i32;
        self.sort_back(i);
    }
    fn heap_pop(&mut self) -> usize {
        let top = self.heap[0];
        let last = self.heap.pop().unwrap();
        if !self.heap.is_empty() {
            self.heap[0] = last;
            self.nodes[last].index = 0;
            self.sort_forward(0);
        }
        self.nodes[top].index = -1;
        top
    }
    fn heap_change(&mut self, n: usize, d: f32) {
        let old = self.nodes[n].to_target;
        self.nodes[n].to_target = d;
        let i = self.nodes[n].index as usize;
        if d < old {
            self.sort_back(i);
        } else {
            self.sort_forward(i);
        }
    }
    fn sort_back(&mut self, mut i: usize) {
        let n = self.heap[i];
        let d = self.nodes[n].to_target;
        while i > 0 {
            let p = (i - 1) >> 1;
            let pn = self.heap[p];
            if !(d < self.nodes[pn].to_target) {
                break;
            }
            self.heap[i] = pn;
            self.nodes[pn].index = i as i32;
            i = p;
        }
        self.heap[i] = n;
        self.nodes[n].index = i as i32;
    }
    fn sort_forward(&mut self, mut i: usize) {
        let n = self.heap[i];
        let d = self.nodes[n].to_target;
        let len = self.heap.len();
        loop {
            let a = 1 + (i << 1);
            let b = a + 1;
            if a >= len {
                break;
            }
            let an = self.heap[a];
            let ad = self.nodes[an].to_target;
            let (bn, bd) = if b >= len { (usize::MAX, f32::INFINITY) } else { (self.heap[b], self.nodes[self.heap[b]].to_target) };
            if ad < bd {
                if !(ad < d) {
                    break;
                }
                self.heap[i] = an;
                self.nodes[an].index = i as i32;
                i = a;
            } else {
                if !(bd < d) {
                    break;
                }
                self.heap[i] = bn;
                self.nodes[bn].index = i as i32;
                i = b;
            }
        }
        self.heap[i] = n;
        self.nodes[n].index = i as i32;
    }

    fn build(&self, end: usize) -> Path {
        let mut v = Vec::new();
        let mut c = end as i32;
        while c >= 0 {
            let p = &self.nodes[c as usize];
            v.push((p.x, p.y, p.z));
            c = p.prev;
        }
        v.reverse();
        let len = v.len();
        Path { points: v, index: 0, len }
    }
}

/// asy.a(adq, pk, x, y, z, max) createEntityPathTo
pub fn find<B: BlockAccess + ?Sized>(w: &B, e: Walker, flags: NodeFlags, tx: f64, ty: f64, tz: f64, max: f32) -> Option<Path> {
    let size = ((e.width + 1.0).floor() as i32, (e.height + 1.0).floor() as i32, (e.width + 1.0).floor() as i32);
    let mut f = Finder { w, e, flags, size, nodes: Vec::new(), map: Default::default(), heap: Vec::new(), avoid_water_now: flags.avoid_water };
    // ata.a(pk) 시작 칸: 헤엄칠 수 있고 물 속이면 물 위 칸까지 올라가고, 그 동안 물 피하기를 끈다
    let sy = if flags.can_swim && e.in_water {
        let mut y = e.bb.min.y as i32;
        let (bx, bz) = (floor(e.pos.x), floor(e.pos.z));
        let t = table();
        while matches!(t.id(w.raw(bx, y, bz)), 8 | 9) {
            y += 1;
        }
        f.avoid_water_now = false;
        y
    } else {
        floor(e.bb.min.y + 0.5)
    };
    let start = f.open(floor(e.bb.min.x), sy, floor(e.bb.min.z));
    let target = f.open(floor(tx - (e.width / 2.0) as f64), floor(ty), floor(tz - (e.width / 2.0) as f64));
    let tp = f.nodes[target];
    {
        let s = &mut f.nodes[start];
        s.total = 0.0;
        s.to_next = s.dist_sq(&tp);
        s.to_target = s.to_next;
    }
    f.heap_add(start);
    let mut closest = start;
    let mut result = None;
    while !f.heap.is_empty() {
        let cur = f.heap_pop();
        if cur == target {
            result = Some(f.build(target));
            break;
        }
        if f.nodes[cur].dist_sq(&tp) < f.nodes[closest].dist_sq(&tp) {
            closest = cur;
        }
        f.nodes[cur].visited = true;
        for n in f.options(cur, target, max) {
            let d = f.nodes[cur].total + f.nodes[cur].dist_sq(&f.nodes[n]);
            let assigned = f.nodes[n].index >= 0;
            if d < max * 2.0 && (!assigned || d < f.nodes[n].total) {
                f.nodes[n].prev = cur as i32;
                f.nodes[n].total = d;
                let tn = f.nodes[n].dist_sq(&tp);
                f.nodes[n].to_next = tn;
                if assigned {
                    f.heap_change(n, d + tn);
                } else {
                    f.nodes[n].to_target = d + tn;
                    f.heap_add(n);
                }
            }
        }
    }
    // ata.a() postProcess: avoidWater 를 원래대로 (여기선 Finder 가 사라지므로 할 일 없음)
    match result {
        Some(p) => Some(p),
        None if closest == start => None,
        None => Some(f.build(closest)),
    }
}

// ───────── PathNavigateGround (sv) ─────────

#[derive(Clone, Debug, Default)]
pub struct Navigator {
    pub path: Option<Path>,
    pub speed: f64,
    pub flags: NodeFlags,
    /// sv.f avoidSun (해 피하기 — RestrictSun)
    pub avoid_sun: bool,
    total_ticks: i32,
    ticks_at_last: i32,
    last_pos: DVec3,
    /// ---- ai165 ---- 물 길 따라가기 상태 (1.16.5 물 몹 — swimnav.rs)
    pub wn: super::swimnav::WaterNav,
}

/// 길 따라가기 결과: 이동 도우미에게 넘길 목표
pub struct MoveTarget {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub speed: f64,
}

impl Navigator {
    pub fn no_path(&self) -> bool {
        self.path.as_ref().is_none_or(|p| p.finished())
    }
    pub fn clear(&mut self) {
        self.path = None;
    }
    /// sw.b canNavigate (sv: 땅 위거나, 헤엄치며 물/용암 속)
    fn can_navigate(&self, e: &Walker) -> bool {
        e.on_ground || self.flags.can_swim && (e.in_water || e.in_lava)
    }
    /// sv.p: 지금 길 위 y (헤엄치면 물 위)
    fn path_y<B: BlockAccess + ?Sized>(&self, w: &B, e: &Walker) -> i32 {
        if e.in_water && self.flags.can_swim {
            let mut y = e.bb.min.y as i32;
            let (bx, bz) = (floor(e.pos.x), floor(e.pos.z));
            let t = table();
            let mut n = 0;
            while matches!(t.id(w.raw(bx, y, bz)), 8 | 9) {
                y += 1;
                n += 1;
                if n > 16 {
                    return e.bb.min.y as i32;
                }
            }
            y
        } else {
            (e.bb.min.y + 0.5) as i32
        }
    }
    fn entity_pos<B: BlockAccess + ?Sized>(&self, w: &B, e: &Walker) -> DVec3 {
        DVec3::new(e.pos.x, self.path_y(w, e) as f64, e.pos.z)
    }

    /// sw.a(asx, double) setPath
    pub fn set_path<B: BlockAccess + ?Sized>(&mut self, w: &B, e: &Walker, sky: &dyn Fn(i32, i32, i32) -> bool, p: Option<Path>, speed: f64) -> bool {
        let Some(mut p) = p else {
            self.path = None;
            return false;
        };
        if let Some(old) = &self.path {
            if old.same(&p) {
                p = old.clone();
            }
        }
        // sv.d removeSunnyPath
        if self.avoid_sun {
            let here = (floor(e.pos.x), (e.bb.min.y + 0.5) as i32, floor(e.pos.z));
            if !sky(here.0, here.1, here.2) {
                for i in 0..p.len {
                    let (x, y, z) = p.points[i];
                    if sky(x, y, z) {
                        p.len = i.saturating_sub(1);
                        break;
                    }
                }
            }
        }
        if p.len == 0 {
            self.path = Some(p);
            return false;
        }
        self.speed = speed;
        let pos = self.entity_pos(w, e);
        self.ticks_at_last = self.total_ticks;
        self.last_pos = pos;
        self.path = Some(p);
        true
    }

    /// sw.k onUpdateNavigation. 따라갈 목표를 돌려준다
    pub fn update<B: BlockAccess + ?Sized>(&mut self, w: &B, e: &Walker) -> Option<MoveTarget> {
        self.total_ticks += 1;
        if self.no_path() {
            return None;
        }
        if self.can_navigate(e) {
            self.path_follow(w, e);
        } else if let Some(p) = &mut self.path {
            if p.index < p.len {
                let pos = DVec3::new(e.pos.x, (e.bb.min.y + 0.5) as i32 as f64, e.pos.z);
                let v = p.vec(e.width, p.index);
                if pos.y > v.y && !e.on_ground && floor(pos.x) == floor(v.x) && floor(pos.z) == floor(v.z) {
                    p.index += 1;
                }
            }
        }
        if self.no_path() {
            return None;
        }
        let p = self.path.as_ref().unwrap();
        let v = p.vec(e.width, p.index);
        // 목표 칸 아래 충돌 상자 꼭대기로 y 를 맞춤
        let bb = Aabb::new(v.x - 0.5, v.y - 0.5, v.z - 0.5, v.x + 0.5, v.y + 0.5, v.z + 0.5);
        let mut list = Vec::new();
        super::blocks::colliding_boxes(w, &bb.offset(0.0, -1.0, 0.0), &mut list);
        let mut d = -1.0;
        let bb = bb.offset(0.0, 1.0, 0.0);
        for b in &list {
            d = b.calc_y(&bb, d);
        }
        Some(MoveTarget { x: v.x, y: v.y + d, z: v.z, speed: self.speed })
    }

    /// sw.l pathFollow
    fn path_follow<B: BlockAccess + ?Sized>(&mut self, w: &B, e: &Walker) {
        let pos = self.entity_pos(w, e);
        let p = self.path.as_mut().unwrap();
        let mut i = p.len;
        for j in p.index..p.len {
            if p.points[j].1 != pos.y as i32 {
                i = j;
                break;
            }
        }
        let f = e.width * e.width;
        for k in p.index..i {
            let v = p.vec(e.width, k);
            let (dx, dy, dz) = (v.x - pos.x, v.y - pos.y, v.z - pos.z);
            if dx * dx + dy * dy + dz * dz < f as f64 {
                p.index = k + 1;
            }
        }
        let sx = e.width.ceil() as i32;
        let sy = e.height as i32 + 1;
        let start = p.index;
        let mut k = i as isize - 1;
        while k >= start as isize {
            let v = p.vec(e.width, k as usize);
            if direct(w, e, &self.flags, pos, v, sx, sy, sx) {
                p.index = k as usize;
                break;
            }
            k -= 1;
        }
        // sw.a(aui) checkForStuck: 100 틱 동안 1.5 칸 못 가면 길 버림
        if self.total_ticks - self.ticks_at_last > 100 {
            let (dx, dy, dz) = (pos.x - self.last_pos.x, pos.y - self.last_pos.y, pos.z - self.last_pos.z);
            if dx * dx + dy * dy + dz * dz < 2.25 {
                self.path = None;
            }
            self.ticks_at_last = self.total_ticks;
            self.last_pos = pos;
        }
    }
}

/// sv.a(aui, aui, int, int, int) isDirectPathBetweenPoints
fn direct<B: BlockAccess + ?Sized>(w: &B, e: &Walker, _f: &NodeFlags, a: DVec3, b: DVec3, mut sx: i32, sy: i32, mut sz: i32) -> bool {
    let mut i = floor(a.x);
    let mut j = floor(a.z);
    let mut d0 = b.x - a.x;
    let mut d1 = b.z - a.z;
    let d2 = d0 * d0 + d1 * d1;
    if d2 < 1.0e-8 {
        return false;
    }
    let d3 = 1.0 / d2.sqrt();
    d0 *= d3;
    d1 *= d3;
    sx += 2;
    sz += 2;
    if !safe_to_stand(w, e, i, a.y as i32, j, sx, sy, sz, a, d0, d1) {
        return false;
    }
    sx -= 2;
    sz -= 2;
    let d4 = 1.0 / d0.abs();
    let d5 = 1.0 / d1.abs();
    let mut d6 = i as f64 - a.x;
    let mut d7 = j as f64 - a.z;
    if d0 >= 0.0 {
        d6 += 1.0;
    }
    if d1 >= 0.0 {
        d7 += 1.0;
    }
    d6 /= d0;
    d7 /= d1;
    let k = if d0 < 0.0 { -1 } else { 1 };
    let l = if d1 < 0.0 { -1 } else { 1 };
    let i1 = floor(b.x);
    let j1 = floor(b.z);
    let mut k1 = i1 - i;
    let mut l1 = j1 - j;
    let mut guard = 0;
    while k1 * k > 0 || l1 * l > 0 {
        if d6 < d7 {
            d6 += d4;
            i += k;
            k1 = i1 - i;
        } else {
            d7 += d5;
            j += l;
            l1 = j1 - j;
        }
        if !safe_to_stand(w, e, i, a.y as i32, j, sx, sy, sz, a, d0, d1) {
            return false;
        }
        guard += 1;
        if guard > 1024 {
            return false;
        }
    }
    true
}

/// sv.a(int ×6, aui, double, double) isSafeToStandAt
#[allow(clippy::too_many_arguments)]
fn safe_to_stand<B: BlockAccess + ?Sized>(w: &B, e: &Walker, x: i32, y: i32, z: i32, sx: i32, sy: i32, sz: i32, v: DVec3, dx: f64, dz: f64) -> bool {
    let i = x - sx / 2;
    let j = z - sz / 2;
    if !position_clear(w, i, y, j, sx, sy, sz, v, dx, dz) {
        return false;
    }
    let t = table();
    for k in i..i + sx {
        for l in j..j + sz {
            let d0 = k as f64 + 0.5 - v.x;
            let d1 = l as f64 + 0.5 - v.z;
            if !(d0 * dx + d1 * dz < 0.0) {
                let mat = t.info(if (0..256).contains(&(y - 1)) { w.raw(k, y - 1, l) } else { 0 }).mat;
                if mat == MAT_AIR {
                    return false;
                }
                if mat == MAT_WATER && !e.in_water {
                    return false;
                }
                if mat == MAT_LAVA {
                    return false;
                }
            }
        }
    }
    true
}

/// sv.b isPositionClear
#[allow(clippy::too_many_arguments)]
fn position_clear<B: BlockAccess + ?Sized>(w: &B, x: i32, y: i32, z: i32, sx: i32, sy: i32, sz: i32, v: DVec3, dx: f64, dz: f64) -> bool {
    for bx in x..x + sx {
        for by in y..y + sy {
            for bz in z..z + sz {
                let d0 = bx as f64 + 0.5 - v.x;
                let d1 = bz as f64 + 0.5 - v.z;
                if !(d0 * dx + d1 * dz < 0.0) && !passable(w, bx, by, bz) {
                    return false;
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct W(HashMap<(i32, i32, i32), u16>);
    impl BlockAccess for W {
        fn raw(&self, x: i32, y: i32, z: i32) -> u16 {
            if y < 4 {
                return 1 << 4;
            }
            *self.0.get(&(x, y, z)).unwrap_or(&0)
        }
    }

    fn walker(x: f64, y: f64, z: f64) -> Walker {
        Walker { pos: DVec3::new(x, y, z), bb: Aabb::new(x - 0.3, y, z - 0.3, x + 0.3, y + 1.95, z + 0.3), width: 0.6, height: 1.95, in_water: false, in_lava: false, on_ground: true, max_fall: 3 }
    }

    #[test]
    fn path_around_wall() {
        // x=3 에 z -3..=3 두 칸 높이 벽 → (0,4,0) 에서 (6,4,0) 으로 가려면 벽 끝을 돌아야 한다
        let mut m = HashMap::new();
        for z in -3..=3 {
            m.insert((3, 4, z), 1 << 4);
            m.insert((3, 5, z), 1 << 4);
        }
        let w = W(m);
        let p = find(&w, walker(0.5, 4.0, 0.5), NodeFlags::default(), 6.5, 4.0, 0.5, 40.0).expect("길");
        assert_eq!(p.points.first(), Some(&(0, 4, 0)));
        assert_eq!(p.points.last(), Some(&(6, 4, 0)));
        assert!(p.points.iter().all(|&(x, _, z)| !(x == 3 && (-3..=3).contains(&z))), "벽을 뚫지 않음: {:?}", p.points);
        assert!(p.points.iter().any(|&(_, _, z)| z.abs() >= 4), "벽 끝으로 돎");
        for w2 in p.points.windows(2) {
            let d = (w2[0].0 - w2[1].0).abs() + (w2[0].2 - w2[1].2).abs();
            assert_eq!(d, 1, "이웃 칸만");
        }
    }

    #[test]
    fn steps_up_one_and_not_fence() {
        let mut m = HashMap::new();
        m.insert((2, 4, 0), 1 << 4); // 한 칸 턱
        for z in -1..=1 {
            m.insert((5, 4, z), 85 << 4); // 울타리 (1.5 높이)
        }
        let w = W(m);
        let p = find(&w, walker(0.5, 4.0, 0.5), NodeFlags::default(), 2.5, 5.0, 0.5, 40.0).expect("턱 위");
        assert_eq!(p.points.last(), Some(&(2, 5, 0)));
        // 울타리 너머 (6,4,0): 울타리 줄 끝(|z|≥2)으로 돌아간다
        let p = find(&w, walker(0.5, 4.0, 0.5), NodeFlags::default(), 6.5, 4.0, 0.5, 40.0).expect("울타리 돌기");
        assert!(!p.points.iter().any(|&(x, _, z)| x == 5 && z.abs() <= 1), "울타리 칸 안 지남 {:?}", p.points);
    }
}
