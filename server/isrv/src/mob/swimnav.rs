//! ---- ai165 ---- 1.16.5 물 길찾기·따라가기 (버그 #12 「1.16.5 에서 ai 매우 멍청」).
//!
//! 예전에는 물 몹(물고기·돌고래·헤엄치는 드라운드)이 길찾기 없이 마지막 목표로 곧게 밀고 갔다 — 벽·바닥에 막히면
//! 막힘 검사가 없어 영영 그 자리에서 밀었고(그 동안 새 목표도 안 고름), 돌고래는 목표 위를 맴돌았다.
//! 여기서 정품을 그대로 옮긴다 (1.16.5 공식 이름 / 난독):
//!   PathFinder cxf (A*, 이웃 최대 32, 방문 최대 = floor(따라가기 거리 × 16)) · BinaryHeap cwy · Node cxb · Target cxh · Path cxd ·
//!   SwimNodeEvaluator cxg (6 방향, 몸 크기만큼 물인지 = isFree, 돌고래만 BREACH) · BlockPathTypes cwz (WATER 8 · BREACH 4 · BLOCKED −1) ·
//!   PathNavigation ayj (createPath · moveTo(path) · isDone · stop) · WaterBoundPathNavigation ayl (tick · followThePath · 막힘 검사 · canMoveDirectly) ·
//!   RandomPos azj (getPos · getPosAvoid — generateRandomPos) · RandomSwimmingGoal awu.g.
//! 정품과 다른 것: 시간 초과 검사(ayl.a(dcn))는 정품이 실제 밀리초(Util.getMillis)를 쓰는데 여기서는 틱 × 50 ms (20 TPS 기준) ·
//! PathNavigationRegion(시작점 ± (거리+8) 밖 청크는 공기)은 안 따로 둠 — 길은 시작점에서 따라가기 거리 안이라 같은 칸만 읽는다 ·
//! 블록이 바뀌면 길을 다시 찾는 ayj.b(fx)·j() 는 없음 · canMoveDirectly 의 clip 은 isrv `ai::ray_blocked`(0.05 칸 걸음) 로.

use super::blocks::{floor, table};
use super::path::Path;
use super::phys::DVec3;
use super::{Ctx, Mob};
use std::collections::HashMap;

/// cwz BlockPathTypes 중 물 길찾기가 쓰는 셋
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    Blocked,
    Water,
    Breach,
}

/// 몹 쪽 정보 (cxc.a(bsi, aqn) prepare 가 읽는 것 + 몹 malus)
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub width: f32,
    pub height: f32,
    /// aqn.a(cwz) getPathfindingMalus(WATER): 기본 8 — bay WaterAnimal·bde Drowned 는 생성자에서 0
    pub water_malus: f32,
    /// ayl.p = 돌고래(baf) → cxg(allowBreaching)
    pub breach: bool,
    /// arl.b FOLLOW_RANGE
    pub follow: f32,
}

/// 물 길 따라가기 상태 (ayj/ayl 필드) — `path::Navigator::wn`
#[derive(Clone, Debug, Default)]
pub struct WaterNav {
    /// ayj.e tick
    tick: i32,
    /// ayj.f lastStuckCheck · g lastStuckCheckPos
    last_stuck: i32,
    last_stuck_pos: DVec3,
    /// ayj.h timeoutCachedNode (gr.d = 0,0,0) · i timeoutTimer · j lastTimeoutCheck · k timeoutLimit
    timeout_node: (i32, i32, i32),
    timeout_ms: i64,
    last_timeout_ms: i64,
    timeout_limit: f64,
    /// ayj.p targetPos (createPath 이 같은 목표면 지금 길을 돌려줌 · 드라운드 bde.eO)
    pub target: Option<(i32, i32, i32)>,
}

impl WaterNav {
    /// ayj.f resetStuckTimeout
    fn reset_timeout(&mut self) {
        self.timeout_node = (0, 0, 0);
        self.timeout_ms = 0;
        self.timeout_limit = 0.0;
    }
}

// ───────── 칸 판정 (cxg) ─────────

/// FluidState.is(FluidTags.WATER): 물(8 흐름·9 고인) · ---- ai165 ---- 1.16 확장 블록 중 물에 잠긴 것(waterlogged=true, 해초·켈프·거품 기둥)
pub fn fluid_water(c: &Ctx, x: i32, y: i32, z: i32) -> bool {
    water_raw(c.block(x, y, z))
}

pub fn water_raw(raw: u16) -> bool {
    let id = raw >> 4;
    if id == 8 || id == 9 {
        return true;
    }
    if raw >= crate::flat::EXT_RAW_FIRST && crate::flat::on() {
        return crate::flat::ext_water(raw);
    }
    false
}

/// BlockState.isCollisionShapeFullBlock: 충돌 상자가 칸 하나를 꽉 채움 (isPathfindable(LAND) 의 반대 — 유리·잎도 꽉 참)
pub fn full_block(c: &Ctx, x: i32, y: i32, z: i32) -> bool {
    let mut bx = Vec::new();
    let mask = super::phys::Aabb::new(x as f64, y as f64, z as f64, x as f64 + 1.0, y as f64 + 1.0, z as f64 + 1.0);
    super::blocks::add_boxes(c.w, table(), x, y, z, &mask, &mut bx);
    bx.iter().any(|b| b.min.x <= x as f64 && b.min.y <= y as f64 && b.min.z <= z as f64 && b.max.x >= x as f64 + 1.0 && b.max.y >= y as f64 + 1.0 && b.max.z >= z as f64 + 1.0)
}

fn fluid_empty(c: &Ctx, x: i32, y: i32, z: i32) -> bool {
    let raw = c.block(x, y, z);
    let id = table().id(raw);
    !(water_raw(raw) || id == 10 || id == 11)
}

fn is_air(c: &Ctx, x: i32, y: i32, z: i32) -> bool {
    c.block(x, y, z) == 0
}

/// cxg.a(brc, int, int, int) getBlockPathType (한 칸)
fn path_type(c: &Ctx, x: i32, y: i32, z: i32) -> Ty {
    // fluid 가 비었고, 블록이 isPathfindable(아래 칸, WATER) = 아래가 물, 그리고 공기 → BREACH
    if fluid_empty(c, x, y, z) && fluid_water(c, x, y - 1, z) && is_air(c, x, y, z) {
        Ty::Breach
    } else if fluid_water(c, x, y, z) {
        // fluid 물 && isPathfindable(그 칸, WATER) (= 그 칸이 물)
        Ty::Water
    } else {
        Ty::Blocked
    }
}

fn malus(s: &Spec, t: Ty) -> f32 {
    match t {
        Ty::Water => s.water_malus,
        Ty::Breach => 4.0,
        Ty::Blocked => -1.0,
    }
}

// ───────── 노드·힙 (cxb · cwy) ─────────

#[derive(Clone, Debug)]
struct Node {
    x: i32,
    y: i32,
    z: i32,
    /// d heapIdx
    heap: i32,
    /// e g · f h · g f
    g: f32,
    h: f32,
    f: f32,
    /// h cameFrom
    parent: Option<usize>,
    /// i closed
    closed: bool,
    /// j walkedDistance · k costMalus
    walked: f32,
    malus: f32,
}

impl Node {
    fn new(x: i32, y: i32, z: i32) -> Node {
        Node { x, y, z, heap: -1, g: 0.0, h: 0.0, f: 0.0, parent: None, closed: false, walked: 0.0, malus: 0.0 }
    }
    fn dist(&self, o: (i32, i32, i32)) -> f32 {
        let (a, b, c) = ((o.0 - self.x) as f32, (o.1 - self.y) as f32, (o.2 - self.z) as f32);
        (a * a + b * b + c * c).sqrt()
    }
    fn manhattan(&self, o: (i32, i32, i32)) -> f32 {
        ((o.0 - self.x).abs() + (o.1 - self.y).abs() + (o.2 - self.z).abs()) as f32
    }
    fn at(&self) -> (i32, i32, i32) {
        (self.x, self.y, self.z)
    }
}

/// cwy BinaryHeap (f 오름차순, 같은 값이면 정품과 같은 자리 바꿈)
struct Heap {
    a: Vec<usize>,
}

impl Heap {
    fn insert(&mut self, n: &mut [Node], i: usize) {
        self.a.push(i);
        n[i].heap = (self.a.len() - 1) as i32;
        self.up(n, self.a.len() - 1);
    }
    fn pop(&mut self, n: &mut [Node]) -> usize {
        let top = self.a[0];
        let last = self.a.pop().unwrap();
        if !self.a.is_empty() {
            self.a[0] = last;
            self.down(n, 0);
        }
        n[top].heap = -1;
        top
    }
    fn change(&mut self, n: &mut [Node], i: usize, f: f32) {
        let old = n[i].f;
        n[i].f = f;
        if f < old {
            self.up(n, n[i].heap as usize);
        } else {
            self.down(n, n[i].heap as usize);
        }
    }
    fn up(&mut self, n: &mut [Node], mut k: usize) {
        let me = self.a[k];
        let f = n[me].f;
        while k > 0 {
            let p = (k - 1) >> 1;
            let pi = self.a[p];
            if !(f < n[pi].f) {
                break;
            }
            self.a[k] = pi;
            n[pi].heap = k as i32;
            k = p;
        }
        self.a[k] = me;
        n[me].heap = k as i32;
    }
    fn down(&mut self, n: &mut [Node], mut k: usize) {
        let me = self.a[k];
        let f = n[me].f;
        loop {
            let l = 1 + (k << 1);
            let r = l + 1;
            if l >= self.a.len() {
                break;
            }
            let li = self.a[l];
            let lf = n[li].f;
            let (ri, rf) = if r >= self.a.len() { (usize::MAX, f32::INFINITY) } else { (self.a[r], n[self.a[r]].f) };
            if lf < rf {
                if !(lf < f) {
                    break;
                }
                self.a[k] = li;
                n[li].heap = k as i32;
                k = l;
            } else {
                if !(rf < f) {
                    break;
                }
                self.a[k] = ri;
                n[ri].heap = k as i32;
                k = r;
            }
        }
        self.a[k] = me;
        n[me].heap = k as i32;
    }
}

// ───────── 길찾기 (cxf + cxg) ─────────

struct Finder<'a, 'b> {
    c: &'a Ctx<'b>,
    s: Spec,
    nodes: Vec<Node>,
    map: HashMap<(i32, i32, i32), usize>,
    /// cxc.d/e/f = floor(너비+1) · floor(키+1) · floor(너비+1)
    sx: i32,
    sy: i32,
    sz: i32,
}

impl Finder<'_, '_> {
    /// cxc.a(int,int,int) 노드 얻기 (없으면 만듦)
    fn base(&mut self, x: i32, y: i32, z: i32) -> usize {
        if let Some(&i) = self.map.get(&(x, y, z)) {
            return i;
        }
        self.nodes.push(Node::new(x, y, z));
        let i = self.nodes.len() - 1;
        self.map.insert((x, y, z), i);
        i
    }
    /// cxg.a(int,int,int) getNode: 종류 malus ≥ 0 이면 노드(malus = max, 물이 아니면 +8)
    fn node(&mut self, x: i32, y: i32, z: i32) -> Option<usize> {
        let t = path_type(self.c, x, y, z);
        let m = malus(&self.s, t);
        if m < 0.0 {
            return None;
        }
        let i = self.base(x, y, z);
        let n = &mut self.nodes[i];
        n.malus = n.malus.max(m);
        if fluid_empty(self.c, x, y, z) {
            n.malus += 8.0;
        }
        Some(i)
    }
    /// cxg.c(int,int,int) isFree: 몸 크기 칸이 모두 물인가 (BREACH: 비었고 아래가 물인 공기)
    fn free(&self, x: i32, y: i32, z: i32) -> Ty {
        for i in x..x + self.sx {
            for j in y..y + self.sy {
                for k in z..z + self.sz {
                    if fluid_empty(self.c, i, j, k) && fluid_water(self.c, i, j - 1, k) && is_air(self.c, i, j, k) {
                        return Ty::Breach;
                    }
                    if !fluid_water(self.c, i, j, k) {
                        return Ty::Blocked;
                    }
                }
            }
        }
        if fluid_water(self.c, x, y, z) {
            Ty::Water
        } else {
            Ty::Blocked
        }
    }
    /// cxg.a(cxb[], cxb) getNeighbors: gc.values() 차례 (아래·위·북·남·서·동)
    fn neighbors(&mut self, cur: usize, out: &mut Vec<usize>) {
        out.clear();
        let (x, y, z) = self.nodes[cur].at();
        for (dx, dy, dz) in [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)] {
            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
            // cxg.b getWaterNode: (돌고래가 아니거나 BREACH 아님) 이고 WATER 아님 → 없음
            let t = self.free(nx, ny, nz);
            if (!self.s.breach || t != Ty::Breach) && t != Ty::Water {
                continue;
            }
            if let Some(i) = self.node(nx, ny, nz) {
                if !self.nodes[i].closed {
                    out.push(i);
                }
            }
        }
    }
}

/// ayj.a(Set<fx>, …) → cxf.a(…): 시작 = cxg.b() (상자 최소 x, 최소 y + 0.5, 최소 z), 목표 = cxg.a(double×3).
/// `bb_min` = 몹 상자 최소점. `tx,ty,tz` = 목표 칸. `reach` = 닿았다고 볼 맨해튼 거리 (moveTo 1 · pathTo(엔티티) 1).
pub fn find(c: &Ctx, s: Spec, bb_min: DVec3, t: (i32, i32, i32), reach: i32) -> Option<Path> {
    let mut f = Finder { c, s, nodes: Vec::new(), map: HashMap::new(), sx: (s.width + 1.0).floor() as i32, sy: (s.height + 1.0).floor() as i32, sz: (s.width + 1.0).floor() as i32 };
    let start = f.base(floor(bb_min.x), floor(bb_min.y + 0.5), floor(bb_min.z));
    // cxg.a(double, double, double): Target(노드(floor(x − 너비/2), floor(y + 0.5), floor(z − 너비/2))) — x 는 목표 칸 정수를 double 로
    let goal = ((t.0 as f64 - s.width as f64 / 2.0).floor() as i32, (t.1 as f64 + 0.5).floor() as i32, (t.2 as f64 - s.width as f64 / 2.0).floor() as i32);
    // cxh: bestHeuristic · bestNode · reached
    let mut best_h = f32::MAX;
    let mut best: Option<usize> = None;
    let mut reached = false;
    let max_range = s.follow;
    let max_visit = (((s.follow * 16.0).floor() as i32) as f32 * 1.0) as i32;
    // cxf.a(cxb, Set<cxh>) 휴리스틱: 목표까지 거리, 목표의 best 갱신
    let heur = |n: &Node, best_h: &mut f32, best: &mut Option<usize>, i: usize| -> f32 {
        let d = n.dist(goal);
        if d < *best_h {
            *best_h = d;
            *best = Some(i);
        }
        d
    };
    {
        let h = heur(&f.nodes[start], &mut best_h, &mut best, start);
        let n = &mut f.nodes[start];
        n.g = 0.0;
        n.h = h;
        n.f = h;
    }
    let mut heap = Heap { a: Vec::new() };
    heap.insert(&mut f.nodes, start);
    let mut count = 0;
    let mut nb = Vec::with_capacity(6);
    while !heap.a.is_empty() {
        count += 1;
        if count >= max_visit {
            break;
        }
        let cur = heap.pop(&mut f.nodes);
        f.nodes[cur].closed = true;
        if f.nodes[cur].manhattan(goal) <= reach as f32 {
            reached = true;
        }
        if reached {
            break;
        }
        let sp = f.nodes[start].at();
        if !(f.nodes[cur].dist(sp) >= max_range) {
            f.neighbors(cur, &mut nb);
            for &i in &nb {
                let d = f.nodes[cur].dist(f.nodes[i].at());
                f.nodes[i].walked = f.nodes[cur].walked + d;
                let g = f.nodes[cur].g + d + f.nodes[i].malus;
                if f.nodes[i].walked < max_range && (!(f.nodes[i].heap >= 0) || g < f.nodes[i].g) {
                    f.nodes[i].parent = Some(cur);
                    f.nodes[i].g = g;
                    let h = heur(&f.nodes[i], &mut best_h, &mut best, i) * 1.5;
                    f.nodes[i].h = h;
                    if f.nodes[i].heap >= 0 {
                        heap.change(&mut f.nodes, i, g + h);
                    } else {
                        f.nodes[i].f = g + h;
                        heap.insert(&mut f.nodes, i);
                    }
                }
            }
        }
    }
    // cxf.a(cxb, fx, boolean): 목표의 bestNode 에서 거꾸로 (닿았든 못 닿았든 — 목표가 하나라 고르기는 없음)
    let end = best?;
    let mut pts = vec![f.nodes[end].at()];
    let mut k = end;
    while let Some(p) = f.nodes[k].parent {
        pts.push(f.nodes[p].at());
        k = p;
    }
    pts.reverse();
    let _ = reached;
    let len = pts.len();
    Some(Path { points: pts, index: 0, len })
}

// ───────── RandomPos (azj) ─────────

/// azj.a(Random, xz, y, yOff, dir, angle): 방향이 있으면 그 쪽 ± angle 부채꼴, 없으면 상자
fn offset(m: &mut Mob, xz: i32, y: i32, dir: Option<DVec3>, angle: f64) -> Option<(i32, i32, i32)> {
    match dir {
        Some(d) if angle < std::f64::consts::PI => {
            let base = (d.z).atan2(d.x) - std::f32::consts::FRAC_PI_2 as f64;
            let a = base + (2.0 * m.rng.next_float() - 1.0) as f64 * angle;
            let r = m.rng.next_double().sqrt() * std::f32::consts::SQRT_2 as f64 * xz as f64;
            let ox = -r * a.sin();
            let oz = r * a.cos();
            if ox.abs() > xz as f64 || oz.abs() > xz as f64 {
                return None;
            }
            let oy = m.rng.next_int_n(2 * y + 1) - y;
            Some((ox.floor() as i32, oy, oz.floor() as i32))
        }
        _ => {
            let ox = m.rng.next_int_n(2 * xz + 1) - xz;
            let oy = m.rng.next_int_n(2 * y + 1) - y;
            let oz = m.rng.next_int_n(2 * xz + 1) - xz;
            Some((ox, oy, oz))
        }
    }
}

/// ayl.a(fx) isStableDestination: 불투명 꽉 찬 블록(isSolidRender)이 아님
fn stable(c: &Ctx, x: i32, y: i32, z: i32) -> bool {
    let raw = c.block(x, y, z);
    if water_raw(raw) {
        return true;
    }
    !table().info(raw).normal
}

/// cxj.a(brc, fx.a) getBlockPathTypeStatic 의 malus 가 0 인가 (물 몹·드라운드: WATER 0 · OPEN·WALKABLE 0 — 막힘·용암·불은 아님).
/// 정품의 옆 칸 위험(불·선인장·달콤한 열매 = DANGER 8) 검사는 안 따로 본다 — 물속에선 해당 없음
fn walk_ok(c: &Ctx, x: i32, y: i32, z: i32) -> bool {
    let raw = c.block(x, y, z);
    if water_raw(raw) {
        return true;
    }
    let id = table().id(raw);
    if matches!(id, 10 | 11 | 51) {
        return false;
    }
    let mut bx = Vec::new();
    let mask = super::phys::Aabb::new(x as f64, y as f64, z as f64, x as f64 + 1.0, y as f64 + 1.0, z as f64 + 1.0);
    super::blocks::add_boxes(c.w, table(), x, y, z, &mask, &mut bx);
    bx.is_empty()
}

/// azj.a(aqu, …) generateRandomPos — allowWater 참·aboveSolid 없음·isStableDestination 검사 갈래 (제한 구역 없음). 걷기 값 aqu.f: 물 몹 0 · 드라운드(bdn) 0.5 − 밝기
pub fn random_pos(m: &mut Mob, c: &Ctx, xz: i32, y: i32, dir: Option<DVec3>, angle: f64) -> Option<DVec3> {
    let mut found = None;
    let mut best = f64::NEG_INFINITY;
    for _ in 0..10 {
        let Some((ox, oy, oz)) = offset(m, xz, y, dir, angle) else { continue };
        let (x, yy, z) = (floor(ox as f64 + m.b.pos.x), floor(oy as f64 + m.b.pos.y), floor(oz as f64 + m.b.pos.z));
        // isStableDestination 은 지금 길찾기 것: 물(ayl) = 그 칸이 꽉 찬 불투명 블록 아님 · 땅(ayi, 물 밖 드라운드) = 아래 칸이 꽉 찬 불투명 블록
        let ok = if super::m16::water_spec(m, c).is_some() { stable(c, x, yy, z) } else { table().info(c.block(x, yy - 1, z)).normal };
        if yy >= 0 && yy <= 256 && ok && walk_ok(c, x, yy, z) {
            // aqu.f(fx) getWalkTargetValue: 물 몹(aqu 기본) 0 · 드라운드(bdn Monster) 0.5 − 밝기 — 더 큰 것만 (같으면 처음 것)
            let v = if m.kind.is_monster() { m.path_weight(c, x, yy, z) as f64 } else { 0.0 };
            if v > best {
                best = v;
                found = Some((x, yy, z));
            }
        }
    }
    // dcn.c(fx) atBottomCenterOf
    found.map(|(x, y, z)| DVec3::new(x as f64 + 0.5, y as f64, z as f64 + 0.5))
}

/// awu.g RandomSwimmingGoal.getPosition: azj.a(10, 7) 가 물 칸(isPathfindable WATER)이 아니면 10 번까지 다시
pub fn random_swim_pos(m: &mut Mob, c: &Ctx, xz: i32, y: i32) -> Option<DVec3> {
    let mut p = random_pos(m, c, xz, y, None, std::f64::consts::FRAC_PI_2);
    let mut i = 0;
    while let Some(v) = p {
        if fluid_water(c, floor(v.x), floor(v.y), floor(v.z)) {
            break;
        }
        i += 1;
        if i > 10 {
            break;
        }
        p = random_pos(m, c, xz, y, None, std::f64::consts::FRAC_PI_2);
    }
    p
}

// ───────── 길 따라가기 (ayj · ayl) ─────────

/// ayl.a() canUpdatePath: 돌고래이거나 물·용암 속
pub fn can_update(m: &Mob, c: &Ctx, s: &Spec) -> bool {
    s.breach || m.b.in_water || m.b.in_lava(c.w)
}

/// ayj.a(Set<fx>, int, boolean, int) createPath (목표 하나)
pub fn create_path(m: &mut Mob, c: &Ctx, s: Spec, t: (i32, i32, i32), reach: i32) -> Option<Path> {
    if m.b.pos.y < 0.0 || !can_update(m, c, &s) {
        return None;
    }
    if let Some(p) = &m.nav.path {
        if !p.finished() && m.nav.wn.target == Some(t) {
            return Some(p.clone());
        }
    }
    let p = find(c, s, m.b.bb.min, t, reach);
    if p.is_some() {
        m.nav.wn.target = Some(t);
        m.nav.wn.reset_timeout();
    }
    p
}

/// ayl.b() getTempMobPos: (x, y + 키 × 0.5, z)
fn temp_pos(m: &Mob) -> DVec3 {
    DVec3::new(m.b.pos.x, m.b.pos.y + m.b.height as f64 * 0.5, m.b.pos.z)
}

/// ayj.a(cxd, double) moveTo(path)
pub fn move_path(m: &mut Mob, p: Option<Path>, speed: f64) -> bool {
    let Some(p) = p else {
        m.nav.path = None;
        return false;
    };
    let same = m.nav.path.as_ref().is_some_and(|o| o.points[..o.len] == p.points[..p.len]);
    if !same {
        m.nav.path = Some(p);
    }
    if m.nav.no_path() {
        return false;
    }
    if m.nav.path.as_ref().is_some_and(|p| p.len == 0) {
        return false;
    }
    m.nav.speed = speed;
    let tp = temp_pos(m);
    m.nav.wn.last_stuck = m.nav.wn.tick;
    m.nav.wn.last_stuck_pos = tp;
    true
}

/// ayj.a(double,double,double,double) moveTo(x, y, z, speed) — reach 1
pub fn move_to(m: &mut Mob, c: &Ctx, s: Spec, x: f64, y: f64, z: f64, speed: f64) -> bool {
    let p = create_path(m, c, s, (floor(x), floor(y), floor(z)), 1);
    move_path(m, p, speed)
}

/// cxd.a(aqa, int) getEntityPosAtNode: 칸 + (int)(너비+1) × 0.5
fn node_pos(m: &Mob, p: &Path, i: usize) -> DVec3 {
    p.vec(m.b.width, i)
}

/// ayl.c() tick. 따라갈 자리(MoveControl.setWantedPosition)를 돌려준다
pub fn tick(m: &mut Mob, c: &Ctx, s: &Spec) -> Option<(DVec3, f64)> {
    m.nav.wn.tick += 1;
    if m.nav.no_path() {
        return None;
    }
    if can_update(m, c, s) {
        follow(m, c);
    } else if let Some(p) = &m.nav.path {
        if !p.finished() {
            let v = node_pos(m, p, p.index);
            if floor(m.b.pos.x) == floor(v.x) && floor(m.b.pos.y) == floor(v.y) && floor(m.b.pos.z) == floor(v.z) {
                m.nav.path.as_mut().unwrap().index += 1;
            }
        }
    }
    if m.nav.no_path() {
        return None;
    }
    let p = m.nav.path.as_ref().unwrap();
    Some((node_pos(m, p, p.index), m.nav.speed))
}

/// ayl.l() followThePath
fn follow(m: &mut Mob, c: &Ctx) {
    let pos = temp_pos(m);
    let w = m.b.width;
    let mut r: f32 = if w > 0.75 { w / 2.0 } else { 0.75 - w / 2.0 };
    let v = m.b.vel;
    if v.x.abs() > 0.2 || v.z.abs() > 0.2 {
        r = (r as f64 * ((v.x * v.x + v.y * v.y + v.z * v.z).sqrt() * 6.0)) as f32;
    }
    let (bx, by, bz) = {
        let p = m.nav.path.as_ref().unwrap();
        let n = p.points[p.index];
        (n.0 as f64 + 0.5, n.1 as f64, n.2 as f64 + 0.5)
    };
    if (m.b.pos.x - bx).abs() < r as f64 && (m.b.pos.z - bz).abs() < r as f64 && (m.b.pos.y - by).abs() < (r * 2.0) as f64 {
        m.nav.path.as_mut().unwrap().index += 1;
    }
    let (idx, len) = {
        let p = m.nav.path.as_ref().unwrap();
        (p.index, p.len)
    };
    if len > 0 {
        let mut i = (idx + 6).min(len - 1);
        while i > idx {
            let t = node_pos(m, m.nav.path.as_ref().unwrap(), i);
            let d2 = (t.x - pos.x).powi(2) + (t.y - pos.y).powi(2) + (t.z - pos.z).powi(2);
            // ayl.a(dcn, dcn, …) canMoveDirectly: (몸 가운데) → (그 자리 + 키 × 0.5) 를 COLLIDER·NONE 으로 clip 해 안 맞으면
            if !(d2 > 36.0) && !super::ai::ray_blocked(c, pos, DVec3::new(t.x, t.y + m.b.height as f64 * 0.5, t.z)) {
                m.nav.path.as_mut().unwrap().index = i;
                break;
            }
            i -= 1;
        }
    }
    stuck(m, pos);
}

/// ayj.a(dcn) doStuckDetection: 100 틱에 1.5 칸 못 가면 멈춤 · 같은 다음 칸에 (거리 / 속도 × 1000) × 3 ms 넘게 머물면 멈춤
fn stuck(m: &mut Mob, pos: DVec3) {
    let speed = m.ai_speed;
    let wn = &mut m.nav.wn;
    let mut stop = false;
    if wn.tick - wn.last_stuck > 100 {
        let d = wn.last_stuck_pos;
        if (pos.x - d.x).powi(2) + (pos.y - d.y).powi(2) + (pos.z - d.z).powi(2) < 2.25 {
            stop = true;
        }
        wn.last_stuck = wn.tick;
        wn.last_stuck_pos = pos;
    }
    // 정품 Util.getMillis — 20 TPS 의 틱 × 50
    let now = wn.tick as i64 * 50;
    if !stop {
        if let Some(p) = m.nav.path.as_ref().filter(|p| !p.finished()) {
            let n = p.points[p.index];
            let wn = &mut m.nav.wn;
            if n == wn.timeout_node {
                wn.timeout_ms += now - wn.last_timeout_ms;
            } else {
                wn.timeout_node = n;
                // gr.f(dcn.a(gr)) — 몸 가운데에서 칸 한가운데(+0.5, +0.5, +0.5)까지
                let (cx, cy, cz) = (n.0 as f64 + 0.5, n.1 as f64 + 0.5, n.2 as f64 + 0.5);
                let d = ((pos.x - cx).powi(2) + (pos.y - cy).powi(2) + (pos.z - cz).powi(2)).sqrt();
                wn.timeout_limit = if speed > 0.0 { d / speed as f64 * 1000.0 } else { 0.0 };
            }
            if wn.timeout_limit > 0.0 && wn.timeout_ms as f64 > wn.timeout_limit * 3.0 {
                wn.reset_timeout();
                stop = true;
            }
            // ayj.j lastTimeoutCheck 는 길이 있을 때만 갱신
            m.nav.wn.last_timeout_ms = now;
        }
    }
    if stop {
        m.nav.path = None;
    }
}
