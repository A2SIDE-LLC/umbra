//! 1.16.5 3D 물 길찾기 도우미 및 돌고래 보물 안내 (`WaterBoundPathNavigation` / `DolphinSwimToTreasureGoal`).
//!
//! - `swimnav.rs` 의 바닐라 `PathFinder`/`WaterBoundPathNavigation` 과 함께 쓰는 경량 3D 물 길찾기:
//!   - 직선 시야(line-of-sight)가 모두 물로 열려 있으면 A* 없이 즉시 직선 경로를 돌려줌 (빠른 경로).
//!   - 막혀 있으면 최대 `MAX_NODES`(기본 256) 노드 예산 안에서 6방향 3D A* 로 고체 장애물(돌·산호 등)을 우회.
//!   - 목표에 닿을 수 없으면 예산 안에서 목표에 가장 가까운 물 칸까지의 부분 경로(`reached = false`)로 폴백.
//! - 돌고래 보물 안내:
//!   - `buried_treasure` / `shipwreck` / `ocean_ruin` 구조물 탐색 및 구조물 없는 월드용 결정론적 폴백 좌표.
//!   - 바닐라 1.16.5 `DolphinSwimToTreasureGoal.tick()` 방향 원뿔 탐색(`(16,1,π/8)` → `(8,4,π/2)` → `(8,5,π/2)`) + 3D 물 길찾기 우회.

use super::phys::DVec3;
use super::swimnav;
use super::{Ctx, Mob};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_8};

/// 틱 성능을 지키기 위한 3D 물 길찾기 기본 최대 확장 노드 수
pub const MAX_NODES: usize = 256;

/// 6방향 3D 이웃 오프셋 (동·서·상·하·남·북)
const DIRS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

/// 3D 물 경로 및 따라가기 커서
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaterPath {
    pub waypoints: Vec<(i32, i32, i32)>,
    pub index: usize,
    /// 목표 칸까지 완전히 도달했는지 여부 (false 면 가장 가까운 도달 가능 물 칸까지의 폴백 경로)
    pub reached: bool,
}

impl WaterPath {
    pub fn is_done(&self) -> bool {
        self.index >= self.waypoints.len()
    }

    pub fn remaining(&self) -> usize {
        self.waypoints.len().saturating_sub(self.index)
    }

    /// 현재 웨이포인트의 칸 중심 좌표 `(x + 0.5, y + 0.5, z + 0.5)`
    pub fn next_waypoint(&self) -> Option<DVec3> {
        let &(x, y, z) = self.waypoints.get(self.index)?;
        Some(DVec3::new(x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5))
    }

    /// 현재 위치 `pos` 가 웨이포인트 반경 `reach_dist` 안이면 다음 웨이포인트로 전진
    pub fn advance(&mut self, pos: DVec3, reach_dist: f64) {
        let r2 = reach_dist * reach_dist;
        while let Some(wp) = self.next_waypoint() {
            let (dx, dy, dz) = (wp.x - pos.x, wp.y - pos.y, wp.z - pos.z);
            if dx * dx + dy * dy + dz * dz <= r2 {
                self.index += 1;
            } else {
                break;
            }
        }
    }

    /// 현재 위치에서 다음 웨이포인트로 향하는 정규화된 3D 이동 방향 벡터 (끝났으면 `None`)
    pub fn next_direction(&mut self, pos: DVec3, reach_dist: f64) -> Option<DVec3> {
        self.advance(pos, reach_dist);
        let wp = self.next_waypoint()?;
        let (dx, dy, dz) = (wp.x - pos.x, wp.y - pos.y, wp.z - pos.z);
        let len = (dx * dx + dy * dy + dz * dz).sqrt();
        if len < 1.0e-6 {
            return None;
        }
        Some(DVec3::new(dx / len, dy / len, dz / len))
    }
}

#[derive(Clone, Copy, Debug)]
struct OpenEntry {
    f: i32,
    h: i32,
    pos: (i32, i32, i32),
}

impl PartialEq for OpenEntry {
    fn eq(&self, other: &Self) -> bool {
        self.f == other.f && self.h == other.h && self.pos == other.pos
    }
}
impl Eq for OpenEntry {}

impl PartialOrd for OpenEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OpenEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        // BinaryHeap 은 최대 힙이므로 f 작은 것, 동률이면 h 작은 것이 먼저 나오도록 뒤집음
        other
            .f
            .cmp(&self.f)
            .then_with(|| other.h.cmp(&self.h))
            .then_with(|| other.pos.cmp(&self.pos))
    }
}

#[inline]
fn manhattan(a: (i32, i32, i32), b: (i32, i32, i32)) -> i32 {
    (a.0 - b.0).abs() + (a.1 - b.1).abs() + (a.2 - b.2).abs()
}

/// 두 블록 좌표 사이의 직선 시야가 모두 통과 가능한 물인지 3D 샘플링으로 검사
pub fn line_of_sight_water<F>(start: (i32, i32, i32), goal: (i32, i32, i32), mut is_water: F) -> bool
where
    F: FnMut(i32, i32, i32) -> bool,
{
    if !is_water(start.0, start.1, start.2) || !is_water(goal.0, goal.1, goal.2) {
        return false;
    }
    let (dx, dy, dz) = (
        (goal.0 - start.0) as f64,
        (goal.1 - start.1) as f64,
        (goal.2 - start.2) as f64,
    );
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    let steps = (dist * 2.0).ceil().max(1.0) as i32;
    let mut prev = start;
    for s in 1..=steps {
        let t = s as f64 / steps as f64;
        let x = (start.0 as f64 + 0.5 + dx * t).floor() as i32;
        let y = (start.1 as f64 + 0.5 + dy * t).floor() as i32;
        let z = (start.2 as f64 + 0.5 + dz * t).floor() as i32;
        let cur = (x, y, z);
        if cur != prev {
            if !is_water(x, y, z) {
                return false;
            }
            prev = cur;
        }
    }
    true
}

/// 기본 예산(`MAX_NODES = 256`)으로 3D 물 길찾기 수행
pub fn find_path<F>(start: (i32, i32, i32), goal: (i32, i32, i32), is_water: F) -> Option<WaterPath>
where
    F: FnMut(i32, i32, i32) -> bool,
{
    find_path_budget(start, goal, MAX_NODES, is_water)
}

/// 최대 노드 예산 `max_nodes` 안에서 3D 물 경로를 찾음.
/// - 직선 시야가 열려 있으면 즉시 `[start, goal]` 반환 (fast path).
/// - 막혀 있으면 6방향 3D A* 탐색.
/// - 목표에 닿지 못하면 시작보다 목표에 더 가까운 최선 물 칸까지 부분 경로(`reached = false`) 반환.
pub fn find_path_budget<F>(
    start: (i32, i32, i32),
    goal: (i32, i32, i32),
    max_nodes: usize,
    mut is_water: F,
) -> Option<WaterPath>
where
    F: FnMut(i32, i32, i32) -> bool,
{
    if start == goal {
        return is_water(start.0, start.1, start.2).then(|| WaterPath {
            waypoints: vec![start],
            index: 0,
            reached: true,
        });
    }

    // 1. 직선 시야 빠른 경로
    if line_of_sight_water(start, goal, |x, y, z| is_water(x, y, z)) {
        return Some(WaterPath {
            waypoints: vec![start, goal],
            index: 1,
            reached: true,
        });
    }

    // 2. 예산 제한 3D A*
    let budget = max_nodes.max(1);
    let mut open = BinaryHeap::new();
    let mut g_score: HashMap<(i32, i32, i32), i32> = HashMap::new();
    let mut came_from: HashMap<(i32, i32, i32), (i32, i32, i32)> = HashMap::new();

    let start_h = manhattan(start, goal);
    g_score.insert(start, 0);
    open.push(OpenEntry { f: start_h, h: start_h, pos: start });

    let mut best_pos = start;
    let mut best_h = start_h;
    let mut expanded = 0usize;
    let mut reached = false;

    while let Some(cur) = open.pop() {
        let Some(&best_g) = g_score.get(&cur.pos) else { continue };
        if cur.f > best_g + cur.h {
            continue;
        }

        if cur.h < best_h {
            best_h = cur.h;
            best_pos = cur.pos;
        }

        if cur.pos == goal {
            reached = true;
            best_pos = goal;
            break;
        }

        expanded += 1;
        if expanded >= budget {
            break;
        }

        for (dx, dy, dz) in DIRS {
            let nb = (cur.pos.0 + dx, cur.pos.1 + dy, cur.pos.2 + dz);
            if !is_water(nb.0, nb.1, nb.2) {
                continue;
            }
            let tent_g = best_g + 1;
            let better = match g_score.get(&nb) {
                Some(&old_g) => tent_g < old_g,
                None => true,
            };
            if better {
                g_score.insert(nb, tent_g);
                came_from.insert(nb, cur.pos);
                let h = manhattan(nb, goal);
                if h < best_h {
                    best_h = h;
                    best_pos = nb;
                }
                open.push(OpenEntry { f: tent_g + h, h, pos: nb });
            }
        }
    }

    if !reached && best_pos == start {
        return None;
    }

    let mut waypoints = Vec::new();
    let mut cur = best_pos;
    waypoints.push(cur);
    while let Some(&prev) = came_from.get(&cur) {
        waypoints.push(prev);
        if prev == start {
            break;
        }
        cur = prev;
    }
    waypoints.reverse();

    let index = if waypoints.len() > 1 { 1 } else { 0 };
    Some(WaterPath { waypoints, index, reached })
}

/// `Ctx` 의 블록 상태를 읽어 3D 물 길찾기 수행 (`allow_breach` 참이면 수면 위 공기도 돌고래 점프 칸으로 허용)
pub fn find_path_ctx(
    c: &Ctx,
    start: (i32, i32, i32),
    goal: (i32, i32, i32),
    allow_breach: bool,
) -> Option<WaterPath> {
    find_path(start, goal, |x, y, z| {
        swimnav::fluid_water(c, x, y, z)
            || (allow_breach && c.block(x, y, z) == 0 && swimnav::fluid_water(c, x, y - 1, z))
    })
}

// ───────── 돌고래 보물 안내 (DolphinSwimToTreasureGoal) ─────────

/// 바닐라 `minecraft:fishes` 태그 (날 대구·연어·열대어·복어 349:0..3 · 익힌 대구·연어 350:0..1)
pub fn is_dolphin_fish(item: &crate::proto::Item) -> bool {
    (item.id == 349 && (0..4).contains(&item.damage))
        || (item.id == 350 && matches!(item.damage, 0 | 1))
}

/// 바닐라 1.16.5 돌고래 보물 구조물 탐색:
/// `buried_treasure` / `shipwreck` 를 반반 순서로 먼저 찾고, 둘 다 없으면 `ocean_ruin` 으로 폴백.
pub fn locate_treasure(c: &Ctx, x: i32, z: i32, coin_flip: bool) -> Option<(i32, i32)> {
    let (first, second) = if coin_flip {
        ("buried_treasure", "shipwreck")
    } else {
        ("shipwreck", "buried_treasure")
    };
    c.w.gen
        .locate116(first, x, z)
        .or_else(|| c.w.gen.locate116(second, x, z))
        .or_else(|| c.w.gen.locate116("ocean_ruin", x, z))
}

/// 구조물 탐색을 쓸 수 없을 때를 위한 결정론적 주변 수중 목표 좌표 (32~63 블록 거리)
pub fn fallback_treasure_target(origin: (i32, i32, i32), seed: u64) -> (i32, i32, i32) {
    let mixed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    let angle = ((mixed >> 16) & 0xFFFF) as f64 / 65536.0 * std::f64::consts::TAU;
    let dist = 32.0 + ((mixed >> 32) & 31) as f64;
    let tx = origin.0 + (angle.cos() * dist).round() as i32;
    let tz = origin.2 + (angle.sin() * dist).round() as i32;
    (tx, origin.1, tz)
}

/// 보물 목표에 4.0 블록 안으로 가까워졌는지 판정 (바닐라 `closerThan(pos, 4.0)`)
pub fn is_near_treasure(pos: DVec3, target: (i32, i32, i32)) -> bool {
    let dx = target.0 as f64 + 0.5 - pos.x;
    let dy = pos.y.floor() + 0.5 - pos.y;
    let dz = target.2 as f64 + 0.5 - pos.z;
    dx * dx + dy * dy + dz * dz < 16.0
}

/// 돌고래 보물 안내 상태 (독립 테스트 및 경로 추종용)
#[derive(Clone, Debug, Default)]
pub struct DolphinTreasure {
    pub target: Option<(i32, i32, i32)>,
    pub active: bool,
    pub stuck: bool,
    pub path: Option<WaterPath>,
}

impl DolphinTreasure {
    /// 물고기를 먹었을 때 보물 목표를 설정하고 안내 시작
    pub fn on_fed(&mut self, target: Option<(i32, i32, i32)>) {
        self.path = None;
        match target {
            Some(t) => {
                self.target = Some(t);
                self.active = true;
                self.stuck = false;
            }
            None => {
                self.target = None;
                self.active = false;
                self.stuck = true;
            }
        }
    }

    /// 현재 위치 `pos` 에서 보물 쪽으로 한 걸음 이동 방향을 계산.
    /// 보물에 도착하면 `active = false` 로 바꾸고 `None` 반환.
    pub fn step_toward_treasure<F>(&mut self, pos: DVec3, mut is_water: F) -> Option<DVec3>
    where
        F: FnMut(i32, i32, i32) -> bool,
    {
        if !self.active || self.stuck {
            return None;
        }
        let target = self.target?;
        if is_near_treasure(pos, target) {
            self.active = false;
            self.path = None;
            return None;
        }
        if let Some(p) = &mut self.path {
            if let Some(dir) = p.next_direction(pos, 0.75) {
                return Some(dir);
            }
        }
        let start = (pos.x.floor() as i32, pos.y.floor() as i32, pos.z.floor() as i32);
        let dx = target.0 as f64 - start.0 as f64;
        let dz = target.2 as f64 - start.2 as f64;
        let len = (dx * dx + dz * dz).sqrt();
        let step_goal = if len > 16.0 {
            (
                start.0 + (dx / len * 16.0).round() as i32,
                start.1,
                start.2 + (dz / len * 16.0).round() as i32,
            )
        } else {
            (target.0, start.1, target.2)
        };
        let Some(mut path) = find_path(start, step_goal, |x, y, z| is_water(x, y, z)) else {
            self.stuck = true;
            self.active = false;
            return None;
        };
        let dir = path.next_direction(pos, 0.75);
        self.path = Some(path);
        if dir.is_none() {
            self.stuck = true;
            self.active = false;
        }
        dir
    }
}

/// 바닐라 1.16.5 `DolphinSwimToTreasureGoal.tick()` 한 걸음 목표 고르기:
/// 1) 가까우면(≤16칸) 보물 쪽 직선 물 칸 우선 시도
/// 2) `RandomPos.getPosTowards` 방향 원뿔 탐색: `(16, 1, π/8)` → `(8, 4, π/2)` → `(8, 5, π/2)`
/// 3) 원뿔 샘플이 모두 막히면 `find_path_ctx` 3D 물 A* 로 장애물 우회 웨이포인트 선택
pub fn pick_dolphin_step(m: &mut Mob, c: &Ctx, target: (i32, i32, i32)) -> Option<DVec3> {
    let dx = target.0 as f64 + 0.5 - m.b.pos.x;
    let dz = target.2 as f64 + 0.5 - m.b.pos.z;
    let len = (dx * dx + dz * dz).sqrt();
    if len < 1.0e-4 {
        return None;
    }
    let dir = DVec3::new(dx, 0.0, dz);

    // 1) 보물이 16칸 안이고 그 높이 칸이 물이면 곧장 이동 시도
    if len <= 16.0 {
        let tx = target.0 as f64 + 0.5;
        let ty = m.b.pos.y;
        let tz = target.2 as f64 + 0.5;
        if swimnav::fluid_water(c, target.0, ty.floor() as i32, target.2)
            && m.move_to(c, tx, ty, tz, 1.3)
        {
            return Some(DVec3::new(tx, ty, tz));
        }
    }

    // 2) 바닐라 방향 원뿔 탐색: (16, 1, π/8) → (8, 4, π/2) → (8, 5, π/2)
    for (xz, y, angle) in [(16, 1, FRAC_PI_8), (8, 4, FRAC_PI_2), (8, 5, FRAC_PI_2)] {
        if let Some(p) = swimnav::random_pos(m, c, xz, y, Some(dir), angle) {
            let (bx, by, bz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
            if swimnav::fluid_water(c, bx, by, bz) && m.move_to(c, p.x, p.y, p.z, 1.3) {
                return Some(p);
            }
        }
    }

    // 3) 3D 물 A* 우회 폴백 (산호초·벽·섬이 원뿔 앞을 가로막을 때)
    let start = (
        m.b.pos.x.floor() as i32,
        m.b.pos.y.floor() as i32,
        m.b.pos.z.floor() as i32,
    );
    let step = len.min(16.0);
    let goal = (
        (m.b.pos.x + dx / len * step).floor() as i32,
        start.1,
        (m.b.pos.z + dz / len * step).floor() as i32,
    );
    let path = find_path_ctx(c, start, goal, true)?;
    let &(wx, wy, wz) = path.waypoints.last()?;
    let wp = DVec3::new(wx as f64 + 0.5, wy as f64, wz as f64 + 0.5);
    if m.move_to(c, wp.x, wp.y, wp.z, 1.3) {
        Some(wp)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Item;

    #[test]
    fn straight_line_unobstructed_fast_path() {
        let mut p = find_path((0, 5, 0), (10, 5, 0), |_, y, _| (1..=10).contains(&y))
            .expect("열린 물 직선 경로");
        assert!(p.reached);
        assert_eq!(p.waypoints, vec![(0, 5, 0), (10, 5, 0)]);
        let dir = p
            .next_direction(DVec3::new(0.5, 5.5, 0.5), 0.5)
            .expect("이동 방향");
        assert!((dir.x - 1.0).abs() < 1e-6);
        assert!(dir.y.abs() < 1e-6 && dir.z.abs() < 1e-6);
    }

    #[test]
    fn navigates_around_solid_wall_3d() {
        // x=5 평면에 y=3..=7, z=-2..=2 고체 산호/돌 벽 — 3D 물길로 위나 옆으로 우회해야 함
        let is_water = |x: i32, y: i32, z: i32| -> bool {
            if !(1..=12).contains(&y) {
                return false;
            }
            let wall = x == 5 && (3..=7).contains(&y) && (-2..=2).contains(&z);
            !wall
        };

        assert!(!line_of_sight_water((2, 5, 0), (8, 5, 0), is_water));
        let mut p = find_path((2, 5, 0), (8, 5, 0), is_water).expect("벽 우회 경로");
        assert!(p.reached, "목표까지 도달해야 함");
        assert_eq!(p.waypoints.first(), Some(&(2, 5, 0)));
        assert_eq!(p.waypoints.last(), Some(&(8, 5, 0)));
        assert!(p.waypoints.len() > 7, "직선(7칸)보다 길어야 우회한 것");
        for &(x, y, z) in &p.waypoints {
            assert!(is_water(x, y, z), "경로 칸 {:?} 이 고체 벽임", (x, y, z));
        }

        // 경로 추종 도우미가 끝까지 전진하는지 확인
        let mut pos = DVec3::new(2.5, 5.5, 0.5);
        let mut steps = 0;
        while let Some(dir) = p.next_direction(pos, 0.4) {
            pos = DVec3::new(pos.x + dir.x * 0.5, pos.y + dir.y * 0.5, pos.z + dir.z * 0.5);
            steps += 1;
            assert!(steps < 200, "무한 루프 없이 목표 도달해야 함");
        }
        assert!(p.is_done());
        assert!((pos.x - 8.5).abs() < 0.6 && (pos.y - 5.5).abs() < 0.6 && (pos.z - 0.5).abs() < 0.6);
    }

    #[test]
    fn unreachable_target_fallback_and_trapped_start() {
        // 목표 (8, 5, 0) 이 x>=6 전체 고체 벽 뒤에 갇혀 도달 불가
        let is_water = |x: i32, y: i32, _z: i32| x < 6 && (1..=10).contains(&y);
        let p = find_path_budget((0, 5, 0), (8, 5, 0), 64, is_water)
            .expect("도달 불가 시 가장 가까운 물 칸으로 폴백");
        assert!(!p.reached);
        let last = *p.waypoints.last().unwrap();
        assert!(manhattan(last, (8, 5, 0)) < manhattan((0, 5, 0), (8, 5, 0)));
        for &(x, y, z) in &p.waypoints {
            assert!(is_water(x, y, z));
        }

        // 시작점 자체가 사방이 막힌 1칸 물이면 None 반환
        let trapped = find_path((0, 5, 0), (8, 5, 0), |x, y, z| (x, y, z) == (0, 5, 0));
        assert!(trapped.is_none());
    }

    #[test]
    fn dolphin_treasure_state_and_guidance() {
        // 날 대구(349:0), 날 연어(349:1)는 true, 돌(1:0)은 false
        assert!(is_dolphin_fish(&Item::new(349, 1, 0)));
        assert!(is_dolphin_fish(&Item::new(349, 1, 1)));
        assert!(!is_dolphin_fish(&Item::new(1, 1, 0)));

        // 결정론적 폴백 좌표: 같은 시드 → 같은 결과, 거리 32..=64 안
        let fb1 = fallback_treasure_target((10, 40, -20), 12345);
        let fb2 = fallback_treasure_target((10, 40, -20), 12345);
        assert_eq!(fb1, fb2);
        let dist = (((fb1.0 - 10).pow(2) + (fb1.2 + 20).pow(2)) as f64).sqrt();
        assert!((31.0..=65.0).contains(&dist), "폴백 거리 {dist}");

        // 먹이 주기 → 장애물 우회 안내 → 도착 시 비활성화
        let mut dt = DolphinTreasure::default();
        dt.on_fed(Some((10, 5, 0)));
        assert!(dt.active && !dt.stuck);

        let is_water = |x: i32, y: i32, z: i32| {
            (1..=10).contains(&y) && !(x == 5 && (3..=7).contains(&y) && (-1..=1).contains(&z))
        };
        let dir = dt
            .step_toward_treasure(DVec3::new(0.5, 5.5, 0.5), is_water)
            .expect("보물 방향 벡터");
        let mag = (dir.x * dir.x + dir.y * dir.y + dir.z * dir.z).sqrt();
        assert!((mag - 1.0).abs() < 1e-5);
        assert!(dt.path.is_some());

        // 보물 4블록 안 도착 → 안내 종료
        assert!(is_near_treasure(DVec3::new(8.5, 5.5, 0.5), (10, 5, 0)));
        let done = dt.step_toward_treasure(DVec3::new(8.5, 5.5, 0.5), is_water);
        assert!(done.is_none());
        assert!(!dt.active);
    }
}
