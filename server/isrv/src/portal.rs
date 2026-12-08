//! 네더 포탈 (정품 aip BlockPortal + aip.a 크기 검사 + adu Teleporter + pk 엔티티 포탈 세기 + lx.a(pk,int,le,le) transferEntityToWorld).
//!
//! - 흑요석 틀 안에 불이 생기면 (agv BlockFire.onBlockAdded → aip.e trySpawnPortal) X 축, 안 되면 Z 축 크기 검사 → 포탈 블록(90, 메타 1=X 2=Z).
//! - 포탈 블록 이웃이 바뀌면 (aip.a(…, afh) onNeighborBlockChange) 다시 재서 틀이 깨졌으면 공기 (이웃 알림으로 이어서 사라짐).
//! - 엔티티: 상자가 포탈 칸에 닿으면 setPortal (pk.d(cj)), 엔티티 갱신 때 세기 (pk.K 의 "portal" 부분):
//!   플레이어 80틱(크리에이티브 0 → 바로), 몹·아이템 0. 넘으면 쿨다운(플레이어 10, 나머지 300) 걸고 다른 차원으로.
//! - Teleporter: 좌표 ÷8 (×8), 둘레 128 칸 기존 포탈 찾기(위치 캐시 — 300틱 안 쓰면 지움), 없으면 16 칸 안에 새로 만들기.

use crate::proto::Out;
use crate::server::Server;
use std::collections::HashMap;

// ───────── 방향 (cq EnumFacing) ─────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum F {
    Down,
    Up,
    #[default]
    North,
    South,
    West,
    East,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl F {
    pub fn vec(self) -> (i32, i32, i32) {
        match self {
            F::Down => (0, -1, 0),
            F::Up => (0, 1, 0),
            F::North => (0, 0, -1),
            F::South => (0, 0, 1),
            F::West => (-1, 0, 0),
            F::East => (1, 0, 0),
        }
    }
    pub fn axis(self) -> Axis {
        match self {
            F::Down | F::Up => Axis::Y,
            F::North | F::South => Axis::Z,
            F::West | F::East => Axis::X,
        }
    }
    /// cq.c().a(): +1 / -1
    pub fn axis_sign(self) -> i32 {
        match self {
            F::Up | F::South | F::East => 1,
            _ => -1,
        }
    }
    /// cq.d() getOpposite
    pub fn opposite(self) -> F {
        match self {
            F::Down => F::Up,
            F::Up => F::Down,
            F::North => F::South,
            F::South => F::North,
            F::West => F::East,
            F::East => F::West,
        }
    }
    /// cq.e() rotateY (북→동→남→서)
    pub fn rotate_y(self) -> F {
        match self {
            F::North => F::East,
            F::East => F::South,
            F::South => F::West,
            F::West => F::North,
            f => f,
        }
    }
    /// cq.f() rotateYCCW
    pub fn rotate_ccw(self) -> F {
        match self {
            F::North => F::West,
            F::East => F::North,
            F::South => F::East,
            F::West => F::South,
            f => f,
        }
    }
    /// cq.b() getHorizontalIndex (남 0 서 1 북 2 동 3)
    pub fn horiz(self) -> i32 {
        match self {
            F::South => 0,
            F::West => 1,
            F::North => 2,
            F::East => 3,
            _ => -1,
        }
    }
    /// cq.a(cq.b, cq.a) — 축 방향 + 축
    pub fn from_axis(sign: i32, axis: Axis) -> F {
        match (axis, sign > 0) {
            (Axis::X, true) => F::East,
            (Axis::X, false) => F::West,
            (Axis::Y, true) => F::Up,
            (Axis::Y, false) => F::Down,
            (Axis::Z, true) => F::South,
            (Axis::Z, false) => F::North,
        }
    }
}

type Pos = (i32, i32, i32);

fn off(p: Pos, f: F, n: i32) -> Pos {
    let (x, y, z) = f.vec();
    (p.0 + x * n, p.1 + y * n, p.2 + z * n)
}

const OBSIDIAN: u16 = 49;
const FIRE: u16 = 51;
const PORTAL: u16 = 90;

fn bid(srv: &mut Server, p: Pos) -> u16 {
    if !(0..256).contains(&p.1) {
        return 0;
    }
    srv.world.get_loading(p.0, p.1, p.2) >> 4
}

// ───────── aip.a 포탈 크기 ─────────

pub struct Size {
    axis: Axis,
    /// c (오른쪽), d (왼쪽)
    right: F,
    left: F,
    /// e 안에 이미 있는 포탈 블록 수
    pub portals: i32,
    /// f 왼쪽 아래
    bottom_left: Option<Pos>,
    /// g 높이, h 너비
    pub height: i32,
    pub width: i32,
}

impl Size {
    pub fn new(srv: &mut Server, pos: Pos, axis: Axis) -> Size {
        let (left, right) = if axis == Axis::X { (F::East, F::West) } else { (F::North, F::South) };
        let mut s = Size { axis, right, left, portals: 0, bottom_left: None, height: 0, width: 0 };
        let mut p = pos;
        while p.1 > pos.1 - 21 && p.1 > 0 && is_empty(bid(srv, off(p, F::Down, 1))) {
            p = off(p, F::Down, 1);
        }
        let k = s.dist(srv, p, left) - 1;
        if k >= 0 {
            let bl = off(p, left, k);
            s.bottom_left = Some(bl);
            s.width = s.dist(srv, bl, right);
            if s.width < 2 || s.width > 21 {
                s.bottom_left = None;
                s.width = 0;
            }
        }
        if s.bottom_left.is_some() {
            s.height = s.calc_height(srv);
        }
        s
    }

    fn dist(&self, srv: &mut Server, p: Pos, f: F) -> i32 {
        let mut i = 0;
        while i < 22 {
            let q = off(p, f, i);
            if !is_empty(bid(srv, q)) || bid(srv, off(q, F::Down, 1)) != OBSIDIAN {
                break;
            }
            i += 1;
        }
        if bid(srv, off(p, f, i)) == OBSIDIAN {
            i
        } else {
            0
        }
    }

    fn calc_height(&mut self, srv: &mut Server) -> i32 {
        let bl = self.bottom_left.unwrap();
        self.height = 0;
        'outer: while self.height < 21 {
            for i in 0..self.width {
                let q = off(off(bl, self.right, i), F::Up, self.height);
                let b = bid(srv, q);
                if !is_empty(b) {
                    break 'outer;
                }
                if b == PORTAL {
                    self.portals += 1;
                }
                if i == 0 {
                    if bid(srv, off(q, self.left, 1)) != OBSIDIAN {
                        break 'outer;
                    }
                } else if i == self.width - 1 && bid(srv, off(q, self.right, 1)) != OBSIDIAN {
                    break 'outer;
                }
            }
            self.height += 1;
        }
        for i in 0..self.width {
            if bid(srv, off(off(bl, self.right, i), F::Up, self.height)) != OBSIDIAN {
                self.height = 0;
                break;
            }
        }
        if (3..=21).contains(&self.height) {
            self.height
        } else {
            self.bottom_left = None;
            self.width = 0;
            self.height = 0;
            0
        }
    }

    pub fn valid(&self) -> bool {
        self.bottom_left.is_some() && (2..=21).contains(&self.width) && (3..=21).contains(&self.height)
    }

    /// aip.a.e(): 포탈 블록 채우기 (flag 2 — 이웃 알림 없음)
    fn place(&self, srv: &mut Server) {
        let bl = self.bottom_left.unwrap();
        let meta = if self.axis == Axis::X { 1 } else { 2 };
        for i in 0..self.width {
            let q = off(bl, self.right, i);
            for j in 0..self.height {
                let p = off(q, F::Up, j);
                srv.world.set(p.0, p.1, p.2, PORTAL << 4 | meta);
            }
        }
    }
}

/// aip.a.a(afh): 공기 재질·불·포탈
fn is_empty(b: u16) -> bool {
    b == 0 || b == FIRE || b == PORTAL
}

/// aip.e(adm, cj) trySpawnPortal
pub fn try_spawn(srv: &mut Server, x: i32, y: i32, z: i32) -> bool {
    for axis in [Axis::X, Axis::Z] {
        let s = Size::new(srv, (x, y, z), axis);
        if s.valid() && s.portals == 0 {
            s.place(srv);
            return true;
        }
    }
    false
}

/// agv.c onBlockAdded 의 포탈 부분: 엔드(차원 > 0)가 아니면 포탈 만들어 보기 (tick.rs on_added 연결)
/// agv.c 가 부르는 aip.e(adm, cj) — 포탈이 생기면 true
pub fn try_spawn_fire(srv: &mut Server, x: i32, y: i32, z: i32) -> bool {
    try_spawn(srv, x, y, z)
}

pub fn on_fire_added(srv: &mut Server, x: i32, y: i32, z: i32) {
    if srv.world.dim <= 0 {
        try_spawn(srv, x, y, z);
    }
}

/// aip.a(adm, cj, alz, afh) onNeighborBlockChange (tick.rs neighbor_changed 연결)
pub fn neighbor_changed(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    let axis = match state & 3 {
        2 => Axis::Z,
        _ => Axis::X,
    };
    // 메타 0 (정품 a(int): (m & 3) == 2 ? Z : X) 도 X 로 본다
    let s = Size::new(srv, (x, y, z), axis);
    if !s.valid() || s.portals < s.width * s.height {
        crate::tick::set_block(srv, x, y, z, 0);
    }
}

// ───────── aip.f(adm, cj) 패턴 도우미 (amd.b) ─────────

#[derive(Clone, Copy, Debug)]
pub struct Helper {
    /// frontTopLeft
    pub top_left: Pos,
    /// forwards (finger)
    pub fwd: F,
    pub width: i32,
    pub height: i32,
}

fn cross(a: (i32, i32, i32), b: (i32, i32, i32)) -> (i32, i32, i32) {
    (a.1 * b.2 - a.2 * b.1, a.2 * b.0 - a.0 * b.2, a.0 * b.1 - a.1 * b.0)
}

impl Helper {
    /// amd.a(cj, cq finger, cq thumb=위, palm, thumb, finger)
    fn translate(&self, palm: i32, thumb: i32, finger: i32) -> Pos {
        let f = self.fwd.vec();
        let u = F::Up.vec();
        let c = cross(f, u);
        let p = self.top_left;
        (p.0 + u.0 * -thumb + c.0 * palm + f.0 * finger, p.1 + u.1 * -thumb + c.1 * palm + f.1 * finger, p.2 + u.2 * -thumb + c.2 * palm + f.2 * finger)
    }
}

pub fn pattern(srv: &mut Server, pos: Pos) -> Helper {
    let mut axis = Axis::Z;
    let mut s = Size::new(srv, pos, Axis::X);
    if !s.valid() {
        axis = Axis::X;
        s = Size::new(srv, pos, Axis::Z);
    }
    if !s.valid() {
        return Helper { top_left: pos, fwd: F::North, width: 1, height: 1 };
    }
    let facing = s.right.rotate_ccw();
    let base = off(s.bottom_left.unwrap(), F::Up, s.height - 1);
    let mut counts = [0i32; 2];
    let mk = |sign: i32| Helper { top_left: if facing.axis_sign() == sign { base } else { off(base, s.right, s.width - 1) }, fwd: F::from_axis(sign, axis), width: s.width, height: s.height };
    for (k, sign) in [1, -1].into_iter().enumerate() {
        let h = mk(sign);
        for i in 0..s.width {
            for j in 0..s.height {
                let p = h.translate(i, j, 1);
                if bid(srv, p) != 0 {
                    counts[k] += 1;
                }
            }
        }
    }
    let sign = if counts[1] < counts[0] { -1 } else { 1 };
    mk(sign)
}

// ───────── 엔티티 포탈 상태 (pk.ak/al/aj/an/ao/ap) ─────────

#[derive(Clone, Debug, Default)]
pub struct PortalState {
    pub in_portal: bool,
    pub counter: i32,
    pub cooldown: i32,
    pub last_pos: Option<Pos>,
    pub last_vec: (f64, f64),
    pub dir: F,
    /// Teleporter 가 돌린 속도 (몹·아이템)
    pub motion: Option<(f64, f64, f64)>,
}

/// pk.d(cj) setPortal
fn set_portal(srv: &mut Server, eid: i32, pos: Pos, x: f64, y: f64, z: f64) {
    let cd = srv.dims.here.portal.get(&eid).map(|s| s.cooldown).unwrap_or(0);
    if cd > 0 {
        let c = cooldown_of(eid, srv);
        srv.dims.here.portal.entry(eid).or_default().cooldown = c;
        return;
    }
    let need = srv.dims.here.portal.get(&eid).is_none_or(|s| s.last_pos != Some(pos));
    if need {
        let h = pattern(srv, pos);
        let d0 = if h.fwd.axis() == Axis::X { h.top_left.2 as f64 } else { h.top_left.0 as f64 };
        let mut d1 = if h.fwd.axis() == Axis::X { z } else { x };
        let neg = if h.fwd.rotate_y().axis_sign() < 0 { 1.0 } else { 0.0 };
        d1 = ((d1 - neg - d0) / ((d0 - h.width as f64) - d0)).abs();
        let ty = h.top_left.1 as f64;
        let d2 = ((y - 1.0) - ty) / ((ty - h.height as f64) - ty);
        let st = srv.dims.here.portal.entry(eid).or_default();
        st.last_pos = Some(pos);
        st.last_vec = (d1, d2);
        st.dir = h.fwd;
    }
    srv.dims.here.portal.entry(eid).or_default().in_portal = true;
}

/// pk.aq getPortalCooldown: 플레이어 10, 나머지 300
fn cooldown_of(eid: i32, srv: &Server) -> i32 {
    if srv.players.iter().any(|p| p.eid == eid) {
        10
    } else {
        300
    }
}

/// pk.K 의 "portal" 부분. 옮길 차원이면 Some
fn step(srv: &mut Server, eid: i32, max: i32, riding: bool) -> Option<i32> {
    let cool = cooldown_of(eid, srv);
    let allow = srv.props.allow_nether;
    let dim = srv.world.dim;
    let st = srv.dims.here.portal.get_mut(&eid)?;
    let mut go = None;
    if st.in_portal {
        // MinecraftServer.C() getAllowNether (통합 서버 늘 참 · ko allow-nether): 거짓이면 세기도 안 하고 ak 도 안 지운다 (정품 그대로)
        if allow {
            if !riding {
                let c = st.counter;
                st.counter += 1;
                if c >= max {
                    st.counter = max;
                    st.cooldown = cool;
                    go = Some(if dim == -1 { 0 } else { -1 });
                }
            }
            st.in_portal = false;
        }
    } else {
        if st.counter > 0 {
            st.counter -= 4;
        }
        if st.counter < 0 {
            st.counter = 0;
        }
    }
    if st.cooldown > 0 {
        st.cooldown -= 1;
    }
    go
}

/// 엔티티 상자(0.001 줄임)와 겹치는 칸 중 포탈(90)·엔드 포탈(119) (pk.Q doBlockCollisions 의 onEntityCollidedWithBlock)
fn touching(srv: &Server, bb: [f64; 6]) -> (Option<Pos>, bool) {
    let (x0, y0, z0) = ((bb[0] + 0.001).floor() as i32, (bb[1] + 0.001).floor() as i32, (bb[2] + 0.001).floor() as i32);
    let (x1, y1, z1) = ((bb[3] - 0.001).floor() as i32, (bb[4] - 0.001).floor() as i32, (bb[5] - 0.001).floor() as i32);
    let mut portal = None;
    let mut end = false;
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                match srv.world.get(x, y, z) >> 4 {
                    // 칸마다 setPortal 이 불려 마지막 칸이 lastPortalPos 로 남는다 (x → y → z 순서)
                    PORTAL => portal = Some((x, y, z)),
                    119 => end = true,
                    _ => {}
                }
            }
        }
    }
    (portal, end)
}

/// 플레이어 C03~C06 (server.rs on_move 끝 연결): lm.a(ip) 의 lf.l() onUpdateEntity → moveEntity 충돌 순서
pub fn player_moved(srv: &mut Server, i: usize) {
    if srv.players[i].dead || srv.players[i].spectator() {
        return;
    }
    let eid = srv.players[i].eid;
    let max = if srv.players[i].creative() { 0 } else { 80 };
    srv.dims.here.portal.entry(eid).or_default();
    // pk.K: 탄 채로는 (m != null) 포탈 시간이 안 찬다
    let riding = srv.players[i].vehicle.is_some();
    if let Some(to) = step(srv, eid, max, riding) {
        // lf.c(int): 네더 포탈 이동은 portal
        crate::achievement::trigger(srv, i, "portal");
        crate::dim::queue_player(srv, i, to, crate::dim::How::Portal);
        return;
    }
    let p = &srv.players[i];
    let bb = p.bb6();
    let (x, y, z) = (p.x, p.y, p.z);
    let (portal, end) = touching(srv, bb);
    if let Some(pp) = portal {
        set_portal(srv, eid, pp, x, y, z);
    }
    if end {
        crate::end::enter_end_portal_player(srv, i);
    }
}

/// 차원 틱 (dim::tick_here): 몹·아이템 포탈, 캐시 지우기
pub fn tick(srv: &mut Server) {
    let now = srv.world.time;
    if let Some(t) = &mut srv.dims.here.tele {
        t.remove_stale(now);
    }
    let dim = srv.world.dim;
    // 몹
    let mobs: Vec<(i32, [f64; 6], f64, f64, f64)> = srv.mobs.list.iter().filter(|m| m.alive()).map(|m| (m.eid, [m.b.bb.min.x, m.b.bb.min.y, m.b.bb.min.z, m.b.bb.max.x, m.b.bb.max.y, m.b.bb.max.z], m.b.pos.x, m.b.pos.y, m.b.pos.z)).collect();
    for (eid, bb, x, y, z) in mobs {
        ent_portal(srv, eid, bb, (x, y, z), crate::dim::EntKind::Mob, false, dim);
    }
    let items: Vec<(i32, [f64; 6], f64, f64, f64)> = srv.entities.iter().filter(|e| !e.removed && matches!(e.kind, crate::entity::Kind::Item { .. })).map(|e| (e.eid, [e.x - 0.125, e.y, e.z - 0.125, e.x + 0.125, e.y + 0.25, e.z + 0.125], e.x, e.y, e.z)).collect();
    for (eid, bb, x, y, z) in items {
        ent_portal(srv, eid, bb, (x, y, z), crate::dim::EntKind::Item, false, dim);
    }
    // 광산 수레·보트 (va.t_ 의 "portal" 부분 = pk.K 와 같다, L() = 0)
    let vehicles = crate::vehicle::portal_boxes();
    for (eid, bb, pos, ridden) in &vehicles {
        ent_portal(srv, *eid, *bb, *pos, crate::dim::EntKind::Vehicle, *ridden, dim);
    }
    // 사라진 엔티티의 상태 지우기
    let live: std::collections::HashSet<i32> = srv.players.iter().map(|p| p.eid).chain(srv.mobs.list.iter().map(|m| m.eid)).chain(srv.entities.iter().map(|e| e.eid)).chain(vehicles.iter().map(|v| v.0)).collect();
    srv.dims.here.portal.retain(|k, _| live.contains(k));
}

/// `ridden` = 누가 타고 있음 (pk.l riddenByEntity) — 엔드 포탈은 타고 있거나 탄 것이면 안 태운다 (BlockEndPortal: m == null && l == null)
fn ent_portal(srv: &mut Server, eid: i32, bb: [f64; 6], (x, y, z): (f64, f64, f64), kind: crate::dim::EntKind, ridden: bool, dim: i32) {
    let (portal, end) = touching(srv, bb);
    let tracked = srv.dims.here.portal.contains_key(&eid);
    if !tracked && portal.is_none() && !end {
        return;
    }
    srv.dims.here.portal.entry(eid).or_default();
    // 몹·아이템 L() = 0: 들어간 다음 틱에 바로
    if let Some(to) = step(srv, eid, 0, false) {
        if !srv.dims.ent_moves.iter().any(|m| m.eid == eid && m.from == dim) {
            srv.dims.ent_moves.push(crate::dim::EntMove { eid, from: dim, to, kind });
        }
        return;
    }
    if let Some(pp) = portal {
        set_portal(srv, eid, pp, x, y, z);
    }
    if end && !ridden && !srv.dims.ent_moves.iter().any(|m| m.eid == eid && m.from == dim) {
        // BlockEndPortal.onEntityCollidedWithBlock: travelToDimension(1) — 엔드 안에서 타면 pk.c 가 겉세계로 돌린다
        let to = if dim == 1 { 0 } else { 1 };
        srv.dims.ent_moves.push(crate::dim::EntMove { eid, from: dim, to, kind });
    }
}

/// 옮기기 전 상태를 들고 가기 (dim.rs 가 옛 세계에서 부름)
pub fn carry_out(srv: &mut Server, eid: i32) {
    if let Some(st) = srv.dims.here.portal.remove(&eid) {
        srv.dims.carry.insert(eid, st);
    }
}

/// 새 eid 로 쿨다운 넘기기 (pk.n(pk) copyDataFromOld 가 PortalCooldown 을 옮김)
pub fn carry_cooldown(srv: &mut Server, old: i32, new: i32) {
    if let Some(st) = srv.dims.carry.remove(&old) {
        srv.dims.here.portal.insert(new, PortalState { cooldown: st.cooldown, ..Default::default() });
    }
}

pub fn take_motion(srv: &mut Server, eid: i32) -> Option<(f64, f64, f64)> {
    srv.dims.carry.get_mut(&eid).and_then(|s| s.motion.take())
}

/// lx.a(pk, int, le, le) transferEntityToWorld 의 자리 정하기 + Teleporter.placeInPortal. 지금 끼워진 세계 = 새 세계.
/// 돌려주는 값 = 새 자리 (x, y, z, yaw, pitch)
pub fn arrive(srv: &mut Server, from: i32, (x0, y0, z0, yaw0, pitch0): (f64, f64, f64, f32, f32), eid: i32, player: bool) -> (f64, f64, f64, f32, f32) {
    let to = srv.world.dim;
    let mut st = srv.dims.carry.remove(&eid).unwrap_or_default();
    let (mut x, mut y, mut z, mut yaw, mut pitch) = (x0, y0, z0, yaw0, pitch0);
    let f = yaw0;
    // 기본 세계 경계 (지름 6e7): minX = -3e7
    let (lo, hi) = (-3.0e7 + 16.0, 3.0e7 - 16.0);
    if to == -1 {
        x = (x / 8.0).clamp(lo, hi);
        z = (z / 8.0).clamp(lo, hi);
    } else if to == 0 {
        x = (x * 8.0).clamp(lo, hi);
        z = (z * 8.0).clamp(lo, hi);
    } else {
        // 엔드: 엔드 스폰 좌표 (anu? WorldProviderEnd.h() = (100, 50, 0)), 엔드에서 엔드면 세계 스폰
        let (bx, by, bz) = if from == 1 { srv.level.spawn() } else { crate::end::SPAWN };
        x = bx as f64;
        y = by as f64;
        z = bz as f64;
        yaw = 90.0;
        pitch = 0.0;
    }
    if from != 1 {
        x = ((x as i32).clamp(-29999872, 29999872)) as f64;
        z = ((z as i32).clamp(-29999872, 29999872)) as f64;
        let mut e = Ent { x, y, z, yaw, pitch, motion: st.motion.unwrap_or((0.0, 0.0, 0.0)), last_vec: st.last_vec, dir: st.dir };
        if srv.dims.here.tele.is_none() {
            srv.dims.here.tele = Some(Teleporter::new(srv.level.seed()));
        }
        let mut t = srv.dims.here.tele.take().unwrap();
        t.place_in_portal(srv, &mut e, f);
        srv.dims.here.tele = Some(t);
        x = e.x;
        y = e.y;
        z = e.z;
        yaw = e.yaw;
        pitch = e.pitch;
        st.motion = Some(e.motion);
    } else if !player && to == 0 {
        // pk.c(int): 엔드에서 나온 엔티티 → 겉세계 스폰의 getTopSolidOrLiquidBlock (moveToBlockPosAndAngles: +0.5)
        let (sx, _, sz) = srv.level.spawn();
        let ty = top_solid_or_liquid(srv, sx, sz);
        x = sx as f64 + 0.5;
        y = ty as f64;
        z = sz as f64 + 0.5;
    }
    st.in_portal = false;
    if player {
        srv.dims.here.portal.insert(eid, st);
    } else {
        srv.dims.carry.insert(eid, st);
    }
    (x, y, z, yaw, pitch)
}

/// adm.r(cj) getTopSolidOrLiquidBlock: 청크 맨 위 단면 + 16 부터 내려가며 막는 재질(잎 빼고) 위 칸
pub fn top_solid_or_liquid(srv: &mut Server, x: i32, z: i32) -> i32 {
    let c = srv.world.load_chunk(x >> 4, z >> 4);
    let top = c.sections.iter().rposition(|s| s.is_some()).map(|k| k as i32 * 16).unwrap_or(0);
    let mut y = top + 16;
    while y > 0 {
        let b = srv.world.get(x, y - 1, z) >> 4;
        let r = crate::block::row(b);
        // arm.c() blocksMovement && != leaves(arm.j)
        if r.blocks_move && b != 18 && b != 161 {
            break;
        }
        y -= 1;
    }
    y
}

/// Teleporter 가 다루는 엔티티 몫
pub struct Ent {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub motion: (f64, f64, f64),
    pub last_vec: (f64, f64),
    pub dir: F,
}

// ───────── adu Teleporter ─────────

pub struct Teleporter {
    rand: crate::jrand::JRandom,
    /// adg.a(x, z) 키 → (포탈 칸, 마지막 쓴 때)
    cache: HashMap<i64, (Pos, i64)>,
    keys: Vec<i64>,
}

fn ckey(x: i32, z: i32) -> i64 {
    ((x as i64) & 0xFFFF_FFFF) | (((z as i64) & 0xFFFF_FFFF) << 32)
}

impl Teleporter {
    pub fn new(seed: i64) -> Teleporter {
        Teleporter { rand: crate::jrand::JRandom::new(seed), cache: HashMap::new(), keys: Vec::new() }
    }

    /// adu.a(pk, float) placeInPortal
    pub fn place_in_portal(&mut self, srv: &mut Server, e: &mut Ent, yaw: f32) {
        if srv.world.dim != 1 {
            if !self.place_existing(srv, e, yaw) {
                self.make_portal(srv, e);
                self.place_existing(srv, e, yaw);
            }
        } else {
            // 엔드: 발밑 5×5 흑요석 + 위 3칸 비우기
            let i = e.x.floor() as i32;
            let j = e.y.floor() as i32 - 1;
            let k = e.z.floor() as i32;
            let (l, m) = (1, 0);
            for a in -2..=2 {
                for b in -2..=2 {
                    for c in -1..3 {
                        let x = i + b * l + a * m;
                        let y = j + c;
                        let z = k + b * m - a * l;
                        let st = if c < 0 { OBSIDIAN << 4 } else { 0 };
                        crate::tick::set_block(srv, x, y, z, st);
                    }
                }
            }
            e.x = i as f64;
            e.y = j as f64;
            e.z = k as f64;
            e.pitch = 0.0;
            e.motion = (0.0, 0.0, 0.0);
        }
    }

    /// adu.b(pk, float) placeInExistingPortal
    pub fn place_existing(&mut self, srv: &mut Server, e: &mut Ent, yaw: f32) -> bool {
        let mut best = -1.0f64;
        let (ix, iz) = (e.x.floor() as i32, e.z.floor() as i32);
        let mut fresh = true;
        let mut found: Pos = (0, 0, 0);
        let key = ckey(ix, iz);
        let now = srv.world.time;
        if let Some(c) = self.cache.get_mut(&key) {
            best = 0.0;
            found = c.0;
            c.1 = now;
            fresh = false;
        } else {
            let base = (e.x.floor() as i32, e.y.floor() as i32, e.z.floor() as i32);
            let h = actual_height(srv);
            for dx in -128..=128 {
                for dz in -128..=128 {
                    let mut p = (base.0 + dx, h - 1, base.2 + dz);
                    while p.1 >= 0 {
                        let mut below = (p.0, p.1 - 1, p.2);
                        if bid(srv, p) == PORTAL {
                            loop {
                                below = (p.0, p.1 - 1, p.2);
                                if bid(srv, below) != PORTAL {
                                    break;
                                }
                                p = below;
                            }
                            let d = {
                                let (a, b, c) = ((p.0 - base.0) as f64, (p.1 - base.1) as f64, (p.2 - base.2) as f64);
                                a * a + b * b + c * c
                            };
                            if best < 0.0 || d < best {
                                best = d;
                                found = p;
                            }
                        }
                        p = below;
                    }
                }
            }
        }
        if best < 0.0 {
            return false;
        }
        if fresh {
            self.cache.insert(key, (found, now));
            self.keys.push(key);
        }
        let mut d5 = found.0 as f64 + 0.5;
        let mut d7 = found.2 as f64 + 0.5;
        let h = pattern(srv, found);
        let flag1 = h.fwd.rotate_y().axis_sign() < 0;
        let mut d2 = if h.fwd.axis() == Axis::X { h.top_left.2 as f64 } else { h.top_left.0 as f64 };
        let d6 = (h.top_left.1 + 1) as f64 - e.last_vec.1 * h.height as f64;
        if flag1 {
            d2 += 1.0;
        }
        let sign = h.fwd.rotate_y().axis_sign() as f64;
        if h.fwd.axis() == Axis::X {
            d7 = d2 + (1.0 - e.last_vec.0) * h.width as f64 * sign;
        } else {
            d5 = d2 + (1.0 - e.last_vec.0) * h.width as f64 * sign;
        }
        let (mut f, mut f1, mut f2, mut f3) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let opp = h.fwd.opposite();
        if opp == e.dir {
            f = 1.0;
            f1 = 1.0;
        } else if opp == e.dir.opposite() {
            f = -1.0;
            f1 = -1.0;
        } else if opp == e.dir.rotate_y() {
            f2 = 1.0;
            f3 = -1.0;
        } else {
            f2 = -1.0;
            f3 = 1.0;
        }
        let (mx, mz) = (e.motion.0, e.motion.2);
        e.motion.0 = mx * f + mz * f3;
        e.motion.2 = mx * f2 + mz * f1;
        e.yaw = yaw - (e.dir.opposite().horiz() * 90) as f32 + (h.fwd.horiz() * 90) as f32;
        e.x = d5;
        e.y = d6;
        e.z = d7;
        true
    }

    /// adu.a(pk) makePortal
    pub fn make_portal(&mut self, srv: &mut Server, e: &Ent) -> bool {
        let r = 16;
        let mut best = -1.0f64;
        let (ix, iy, iz) = (e.x.floor() as i32, e.y.floor() as i32, e.z.floor() as i32);
        let (mut bx, mut by, mut bz) = (ix, iy, iz);
        let mut bdir = 0;
        let start = self.rand.next_int_n(4);
        let h = actual_height(srv);
        for x in ix - r..=ix + r {
            let dx = x as f64 + 0.5 - e.x;
            for z in iz - r..=iz + r {
                let dz = z as f64 + 0.5 - e.z;
                let mut y = h - 1;
                'col: while y >= 0 {
                    if is_air(srv, (x, y, z)) {
                        while y > 0 && is_air(srv, (x, y - 1, z)) {
                            y -= 1;
                        }
                        for k in start..start + 4 {
                            let mut a = k % 2;
                            let mut b = 1 - a;
                            if k % 4 >= 2 {
                                a = -a;
                                b = -b;
                            }
                            for i in 0..3 {
                                for j in 0..4 {
                                    for l in -1..4 {
                                        let p = (x + (j - 1) * a + i * b, y + l, z + (j - 1) * b - i * a);
                                        if (l < 0 && !crate::block::row(bid(srv, p)).solid) || (l >= 0 && !is_air(srv, p)) {
                                            y -= 1;
                                            continue 'col;
                                        }
                                    }
                                }
                            }
                            let dy = y as f64 + 0.5 - e.y;
                            let d = dx * dx + dy * dy + dz * dz;
                            if best < 0.0 || d < best {
                                best = d;
                                bx = x;
                                by = y;
                                bz = z;
                                bdir = k % 4;
                            }
                        }
                    }
                    y -= 1;
                }
            }
        }
        if best < 0.0 {
            for x in ix - r..=ix + r {
                let dx = x as f64 + 0.5 - e.x;
                for z in iz - r..=iz + r {
                    let dz = z as f64 + 0.5 - e.z;
                    let mut y = h - 1;
                    'col2: while y >= 0 {
                        if is_air(srv, (x, y, z)) {
                            while y > 0 && is_air(srv, (x, y - 1, z)) {
                                y -= 1;
                            }
                            for k in start..start + 2 {
                                let a = k % 2;
                                let b = 1 - a;
                                for j in 0..4 {
                                    for l in -1..4 {
                                        let p = (x + (j - 1) * a, y + l, z + (j - 1) * b);
                                        if (l < 0 && !crate::block::row(bid(srv, p)).solid) || (l >= 0 && !is_air(srv, p)) {
                                            y -= 1;
                                            continue 'col2;
                                        }
                                    }
                                }
                                let dy = y as f64 + 0.5 - e.y;
                                let d = dx * dx + dy * dy + dz * dz;
                                if best < 0.0 || d < best {
                                    best = d;
                                    bx = x;
                                    by = y;
                                    bz = z;
                                    bdir = k % 2;
                                }
                            }
                        }
                        y -= 1;
                    }
                }
            }
        }
        let (i1, mut j1, k1) = (bx, by, bz);
        let mut a = bdir % 2;
        let mut b = 1 - a;
        if bdir % 4 >= 2 {
            a = -a;
            b = -b;
        }
        if best < 0.0 {
            by = by.clamp(70, h - 10);
            j1 = by;
            for i in -1..=1 {
                for j in 1..3 {
                    for l in -1..3 {
                        let p = (i1 + (j - 1) * a + i * b, j1 + l, k1 + (j - 1) * b - i * a);
                        crate::tick::set_block(srv, p.0, p.1, p.2, if l < 0 { OBSIDIAN << 4 } else { 0 });
                    }
                }
            }
        }
        let portal = PORTAL << 4 | if a != 0 { 1 } else { 2 };
        for _ in 0..4 {
            for j in 0..4 {
                for l in -1..4 {
                    let p = (i1 + (j - 1) * a, j1 + l, k1 + (j - 1) * b);
                    let frame = j == 0 || j == 3 || l == -1 || l == 3;
                    // flag 2: 이웃 알림 없음
                    srv.world.set(p.0, p.1, p.2, if frame { OBSIDIAN << 4 } else { portal });
                }
            }
            for j in 0..4 {
                for l in -1..4 {
                    let p = (i1 + (j - 1) * a, j1 + l, k1 + (j - 1) * b);
                    // adm.c(cj, afh) notifyNeighborsOfStateChange — 틀이 맞으니 포탈은 그대로
                    let _ = p;
                }
            }
        }
        true
    }

    /// adu.a(long) removeStalePortalLocations
    pub fn remove_stale(&mut self, now: i64) {
        if now % 100 == 0 {
            let old = now - 300;
            let cache = &mut self.cache;
            self.keys.retain(|k| match cache.get(k) {
                Some(c) if c.1 >= old => true,
                _ => {
                    cache.remove(k);
                    false
                }
            });
        }
    }

    pub fn cached(&self) -> usize {
        self.cache.len()
    }
}

fn is_air(srv: &mut Server, p: Pos) -> bool {
    bid(srv, p) == 0
}

/// adm.V getActualHeight: 하늘 없는 차원 128
fn actual_height(srv: &Server) -> i32 {
    if srv.world.sky {
        256
    } else {
        128
    }
}

/// 포탈 블록 소리 등은 클라 몫 (aip.c randomDisplayTick). 서버 무작위 틱의 좀비 피그맨 스폰은 mob 쪽 (미구현이면 건너뜀)
pub fn _unused(_o: Out) {}

#[cfg(test)]
mod allow_nether_tests {
    /// pk.K: MinecraftServer.C() (allow-nether) 거짓이면 세지 않고 ak(in_portal)도 지우지 않는다
    #[test]
    fn allow_nether_false_stops_counting() {
        let mut s = crate::randtick::tests::overworld("portal-allow");
        s.props.allow_nether = false;
        s.dims.here.portal.entry(77).or_default().in_portal = true;
        for _ in 0..5 {
            assert_eq!(super::step(&mut s, 77, 0, false), None);
        }
        let st = s.dims.here.portal.get(&77).unwrap();
        assert!(st.in_portal && st.counter == 0);
        s.props.allow_nether = true;
        assert_eq!(super::step(&mut s, 77, 0, false), Some(-1));
    }
}
