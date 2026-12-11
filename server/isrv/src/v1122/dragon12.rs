//! ---- fix12s-content ---- 1.12.2 엔드 드래곤 단계 AI (abd EntityDragon · abu PhaseManager · abt PhaseList · abf…abs 단계).
//! 1.8.9 서버는 end.rs `living_update` (ug) 를 그대로 쓰고 이 길로 오지 않는다.
//!
//! - 몸 움직임 (abd.n 서버 갈래): 단계가 준 목표(g)·최대 오름(f)·회전 배율(h) 로 날기 — noClip, 막히면 ×0.8
//! - 조각 8개 (머리 1×1·목 3×3·몸 5×3·꼬리 2×2 ×3·날개 4×2·4×3), 날개 밀기 (앉지 않았으면 5 피해), 머리·목 10 피해
//! - 길 (abd.p/k/a): 24 점 (바깥 고리 12 · 가운데 8 · 안 4) + 이웃 비트, beg 쌓기 A* — 수정이 다 깨지면 안쪽 12..23 만
//! - 단계 11개: 맴돌기 · 플레이어 쏘기(화염구 aei) · 내려오기 · 앉기 · 날아오르기 · 불 뿜기(구름) · 둘러보기 · 앉아 공격 ·
//!   돌진 · 죽어 가기 · 떠 있기. 단계 번호는 메타 12 (isrv 안 16)
//! - 피해 (abd.a(abb, ur, float)): 앉은 단계는 화살을 튕기고 불붙임, 머리 아니면 /4 + min(1), 체력 0 이면 1 로 두고 죽어 가기,
//!   앉아서 50 넘게 맞으면 날아오르기

use crate::end::{Dragon, Src};
use crate::mob::phys::{mc_cos, mc_sin, Aabb, DVec3};
use crate::server::Server;

const PI: f32 = std::f32::consts::PI;

// abt 번호
pub const HOLDING: i32 = 0;
pub const STRAFE: i32 = 1;
pub const APPROACH: i32 = 2;
pub const LANDING: i32 = 3;
pub const TAKEOFF: i32 = 4;
pub const FLAMING: i32 = 5;
pub const SCANNING: i32 = 6;
pub const ATTACKING: i32 = 7;
pub const CHARGING: i32 = 8;
pub const DYING: i32 = 9;
pub const HOVER: i32 = 10;

// 1.12 조각 색인 (abd.bv)
const HEAD: usize = 0;
const NECK: usize = 1;
const BODY: usize = 2;
const WING1: usize = 6;
const WING2: usize = 7;

/// bel Path: 점 목록 + 지금 색인
#[derive(Clone, Debug, Default)]
pub struct Path {
    pts: Vec<(i32, i32, i32)>,
    i: usize,
}

impl Path {
    fn next(&mut self) {
        self.i += 1;
    }
    fn done(&self) -> bool {
        self.i >= self.pts.len()
    }
    fn pos(&self) -> DVec3 {
        let p = self.pts[self.i];
        DVec3::new(p.0 as f64, p.1 as f64, p.2 as f64)
    }
}

/// 단계마다 따로 남는 값 (abu.c 가 단계 객체를 캐시하므로 d() 가 지우지 않는 것은 다음 번에도 남는다)
#[derive(Clone, Debug, Default)]
pub struct St {
    pub phase: i32,
    // abj HoldingPattern
    hold_path: Option<Path>,
    hold_target: Option<DVec3>,
    hold_cw: bool,
    // abr StrafePlayer
    strafe_n: i32,
    strafe_path: Option<Path>,
    strafe_target: Option<DVec3>,
    strafe_player: Option<i32>,
    strafe_cw: bool,
    // abl LandingApproach
    appr_path: Option<Path>,
    appr_target: Option<DVec3>,
    // abm Landing
    land_target: Option<DVec3>,
    // abs Takeoff
    take_first: bool,
    take_path: Option<Path>,
    take_target: Option<DVec3>,
    // abp SittingFlaming
    flame_t: i32,
    flame_count: i32,
    flame_cloud: Option<i32>,
    // abq · abo
    scan_t: i32,
    attack_t: i32,
    // abh ChargingPlayer
    charge_target: Option<DVec3>,
    charge_t: i32,
    // abi Dying
    dying_target: Option<DVec3>,
    dying_t: i32,
    // abk Hover
    hover_target: Option<DVec3>,
    /// abd.bO 24 점 · bP 이웃 비트 (처음 쓸 때 만든다)
    nodes: Option<[(i32, i32, i32); 24]>,
    /// abd.bN 앉아서 받은 피해
    sit_dmg: i32,
}

const LINKS: [i32; 24] = [6146, 8197, 8202, 16404, 32808, 32848, 65696, 131392, 131712, 263424, 526848, 525313, 1581057, 3166214, 2138120, 6373424, 4358208, 12910976, 9044480, 9706496, 15216640, 13688832, 11763712, 8257536];

fn sitting(ph: i32) -> bool {
    matches!(ph, FLAMING | SCANNING | ATTACKING | HOVER)
}

fn st(d: &mut Dragon) -> &mut St {
    d.p12.get_or_insert_with(|| Box::new(St { phase: HOVER, ..Default::default() }))
}

/// abu.a(abt): 다르면 옛 단계 e() → 새 단계 d() · 메타
pub fn set_phase(d: &mut Dragon, ph: i32) {
    let ph = if (0..=10).contains(&ph) { ph } else { HOLDING };
    let first = d.p12.is_none();
    let s = st(d);
    if !first && s.phase == ph {
        return;
    }
    // e() end: 불 뿜기만 구름을 치운다 (abp.e) — 구름 지우기는 tick 쪽에서 (flame_cloud 를 dead 로)
    let old_cloud = if s.phase == FLAMING { s.flame_cloud.take() } else { None };
    if let Some(c) = old_cloud {
        KILL_CLOUD.with(|k| k.borrow_mut().push(c));
    }
    s.phase = ph;
    // d() begin
    match ph {
        HOLDING => {
            s.hold_path = None;
            s.hold_target = None;
        }
        STRAFE => {
            s.strafe_n = 0;
            s.strafe_target = None;
            s.strafe_path = None;
            s.strafe_player = None;
        }
        APPROACH => {
            s.appr_path = None;
            s.appr_target = None;
        }
        LANDING => s.land_target = None,
        TAKEOFF => {
            s.take_first = true;
            s.take_path = None;
            s.take_target = None;
        }
        FLAMING => {
            s.flame_t = 0;
            s.flame_count += 1;
        }
        SCANNING => s.scan_t = 0,
        ATTACKING => s.attack_t = 0,
        CHARGING => {
            s.charge_target = None;
            s.charge_t = 0;
        }
        DYING => {
            s.dying_target = None;
            s.dying_t = 0;
        }
        _ => s.hover_target = None,
    }
    d.meta_dirty = true;
}

thread_local! {
    static KILL_CLOUD: std::cell::RefCell<Vec<i32>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn flush_clouds(srv: &mut Server) {
    let ids = KILL_CLOUD.with(|k| std::mem::take(&mut *k.borrow_mut()));
    for id in ids {
        if let Some(c) = srv.dims.here.clouds12.iter_mut().find(|c| c.eid == id) {
            c.dead = true;
        }
    }
}

// ───────── 도우미 ─────────

fn wrap(mut v: f64) -> f64 {
    v %= 360.0;
    if v >= 180.0 {
        v -= 360.0;
    }
    if v < -180.0 {
        v += 360.0;
    }
    v
}

fn wrapf(v: f32) -> f32 {
    wrap(v as f64) as f32
}

fn norm(v: DVec3) -> DVec3 {
    let l = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
    if l < 1.0e-4 {
        DVec3::ZERO
    } else {
        DVec3::new(v.x / l, v.y / l, v.z / l)
    }
}

fn dot(a: DVec3, b: DVec3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

fn pos(d: &Dragon) -> DVec3 {
    DVec3::new(d.x, d.y, d.z)
}

fn dist2(a: DVec3, x: f64, y: f64, z: f64) -> f64 {
    (a.x - x).powi(2) + (a.y - y).powi(2) + (a.z - z).powi(2)
}

/// amu.q(azt.a) getTopSolidOrLiquidBlock(0,0,0)
fn podium_top(srv: &mut Server) -> (i32, i32, i32) {
    let y = crate::v1122::endfight::top_solid(srv, 0, 0);
    (0, y, 0)
}

/// vg.d(et) getDistanceSq(BlockPos): 칸 가운데까지
fn dist2_block(d: &Dragon, b: (i32, i32, i32)) -> f64 {
    (d.x - (b.0 as f64 + 0.5)).powi(2) + (d.y - (b.1 as f64 + 0.5)).powi(2) + (d.z - (b.2 as f64 + 0.5)).powi(2)
}

/// amu.a(x, y, z, maxXZ, maxY, null, null) getNearestAttackablePlayer: 창작·관전 아님, 웅크리면 ×0.8 (투명 갑옷 배율은 미확인·안 함),
/// |dy| < maxY² (정품 그대로), 수평 d² < maxXZ²
fn nearest_attackable(srv: &Server, x: f64, y: f64, z: f64, max_xz: f64, max_y: f64) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (k, p) in srv.players.iter().enumerate() {
        if !p.joined || p.dead || p.spectator() || p.creative() {
            continue;
        }
        let d1 = (p.x - x).powi(2) + (p.z - z).powi(2);
        let mut d2 = max_xz;
        if p.sneaking {
            d2 = max_xz * 0.800000011920929;
        }
        if (max_y < 0.0 || (p.y - y).abs() < max_y * max_y) && (max_xz < 0.0 || d1 < d2 * d2) && best.is_none_or(|(_, b)| d1 < b) {
            best = Some((k, d1));
        }
    }
    best.map(|b| b.0)
}

/// vg.f(pitch, yaw) getVectorForRotation
fn look(pitch: f32, yaw: f32) -> DVec3 {
    let f = mc_cos(-yaw * 0.017453292 - PI);
    let f1 = mc_sin(-yaw * 0.017453292 - PI);
    let f2 = -mc_cos(-pitch * 0.017453292);
    let f3 = mc_sin(-pitch * 0.017453292);
    DVec3::new((f1 * f2) as f64, f3 as f64, (f * f2) as f64)
}

/// abd.a(float) 머리 보는 쪽: 앉기·날아오르기는 받침 거리로 pitch, 앉은 단계는 −45
fn head_look(srv: &mut Server, d: &Dragon) -> DVec3 {
    let ph = d.p12.as_ref().map(|s| s.phase).unwrap_or(HOLDING);
    if ph == LANDING || ph == TAKEOFF {
        let b = podium_top(srv);
        let f = ((dist2_block(d, b).sqrt() as f32) / 4.0).max(1.0);
        let f2 = 6.0 / f;
        look(-f2 * 1.5 * 5.0, d.yaw)
    } else if sitting(ph) {
        look(-45.0, d.yaw)
    } else {
        look(d.pitch, d.yaw)
    }
}

// ───────── 길 (abd.p · k · a) ─────────

fn nodes(srv: &mut Server, d: &mut Dragon) -> [(i32, i32, i32); 24] {
    if let Some(n) = st(d).nodes {
        return n;
    }
    let mut n = [(0, 0, 0); 24];
    for (i, slot) in n.iter_mut().enumerate() {
        let mut up = 5;
        let (x, z);
        if i < 12 {
            let a = 2.0 * (-PI + (PI / 12.0) * i as f32);
            x = (60.0 * mc_cos(a)) as i32;
            z = (60.0 * mc_sin(a)) as i32;
        } else if i < 20 {
            let a = 2.0 * (-PI + (PI / 8.0) * (i - 12) as f32);
            x = (40.0 * mc_cos(a)) as i32;
            z = (40.0 * mc_sin(a)) as i32;
            up += 10;
        } else {
            let a = 2.0 * (-PI + (PI / 4.0) * (i - 20) as f32);
            x = (20.0 * mc_cos(a)) as i32;
            z = (20.0 * mc_sin(a)) as i32;
        }
        srv.world.load_chunk(x >> 4, z >> 4);
        let top = crate::v1122::endfight::top_solid(srv, x, z);
        // amu.M() 바다 높이 63
        let y = (63 + 10).max(top + up);
        *slot = (x, y, z);
    }
    st(d).nodes = Some(n);
    n
}

/// 수정이 없으면 (bK == null || c() == 0) 안쪽 12.. 만
fn inner_only(srv: &Server) -> bool {
    crate::v1122::endfight::alive_crystals(srv).is_none_or(|c| c == 0)
}

/// abd.p(): 지금 자리에서 가장 가까운 점
fn nearest_node(srv: &mut Server, d: &mut Dragon) -> usize {
    let (x, y, z) = (d.x, d.y, d.z);
    nodes(srv, d);
    node_near(srv, d, x, y, z)
}

/// abd.k(x, y, z)
fn node_near(srv: &mut Server, d: &mut Dragon, x: f64, y: f64, z: f64) -> usize {
    let n = nodes(srv, d);
    let p = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
    let start = if inner_only(srv) { 12 } else { 0 };
    let mut best = 10000.0f32;
    let mut k = 0;
    for (i, q) in n.iter().enumerate().skip(start) {
        let f = dsq(*q, p);
        if f < best {
            best = f;
            k = i;
        }
    }
    k
}

fn dsq(a: (i32, i32, i32), b: (i32, i32, i32)) -> f32 {
    let (x, y, z) = ((b.0 - a.0) as f32, (b.1 - a.1) as f32, (b.2 - a.2) as f32);
    x * x + y * y + z * z
}

fn dist(a: (i32, i32, i32), b: (i32, i32, i32)) -> f32 {
    dsq(a, b).sqrt()
}

#[derive(Clone, Copy)]
struct Node {
    heap: i32,
    total: f32,
    next: f32,
    target: f32,
    prev: Option<usize>,
    visited: bool,
}

/// beg 쌓기 (정품 그대로 — 같은 값일 때 순서까지)
struct Heap {
    a: Vec<usize>,
}

impl Heap {
    fn push(&mut self, n: &mut [Node], k: usize) {
        self.a.push(k);
        n[k].heap = (self.a.len() - 1) as i32;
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
    fn change(&mut self, n: &mut [Node], k: usize, v: f32) {
        let old = n[k].target;
        n[k].target = v;
        if v < old {
            self.up(n, n[k].heap as usize);
        } else {
            self.down(n, n[k].heap as usize);
        }
    }
    fn up(&mut self, n: &mut [Node], mut i: usize) {
        let k = self.a[i];
        let f = n[k].target;
        while i > 0 {
            let p = (i - 1) >> 1;
            let pk = self.a[p];
            if f >= n[pk].target {
                break;
            }
            self.a[i] = pk;
            n[pk].heap = i as i32;
            i = p;
        }
        self.a[i] = k;
        n[k].heap = i as i32;
    }
    fn down(&mut self, n: &mut [Node], mut i: usize) {
        let k = self.a[i];
        let f = n[k].target;
        loop {
            let l = 1 + (i << 1);
            let r = l + 1;
            if l >= self.a.len() {
                break;
            }
            let lk = self.a[l];
            let lf = n[lk].target;
            let (rk, rf) = if r >= self.a.len() { (usize::MAX, f32::INFINITY) } else { (self.a[r], n[self.a[r]].target) };
            if lf < rf {
                if lf >= f {
                    break;
                }
                self.a[i] = lk;
                n[lk].heap = i as i32;
                i = l;
            } else {
                if rf >= f {
                    break;
                }
                self.a[i] = rk;
                n[rk].heap = i as i32;
                i = r;
            }
        }
        self.a[i] = k;
        n[k].heap = i as i32;
    }
}

/// abd.a(int, int, bej): from → to, 끝에 extra 를 붙임
fn find_path(srv: &mut Server, d: &mut Dragon, from: usize, to: usize, extra: Option<(i32, i32, i32)>) -> Option<Path> {
    let pts = nodes(srv, d);
    let mut n = [Node { heap: -1, total: 0.0, next: 0.0, target: 0.0, prev: None, visited: false }; 24];
    n[from].total = 0.0;
    n[from].next = dist(pts[from], pts[to]);
    n[from].target = n[from].next;
    let mut heap = Heap { a: Vec::new() };
    heap.push(&mut n, from);
    let mut closest = from;
    let start = if inner_only(srv) { 12 } else { 0 };
    let build = |n: &[Node], end: usize| -> Path {
        let mut chain = vec![pts[end]];
        let mut c = end;
        while let Some(p) = n[c].prev {
            chain.push(pts[p]);
            c = p;
        }
        chain.reverse();
        if let Some(e) = extra {
            chain.push(e);
        }
        Path { pts: chain, i: 0 }
    };
    while !heap.a.is_empty() {
        let cur = heap.pop(&mut n);
        if pts[cur] == pts[to] {
            return Some(build(&n, cur));
        }
        if dist(pts[cur], pts[to]) < dist(pts[closest], pts[to]) {
            closest = cur;
        }
        n[cur].visited = true;
        for j in start..24 {
            if LINKS[cur] & (1 << j) > 0 && !n[j].visited {
                let t = n[cur].total + dist(pts[cur], pts[j]);
                if n[j].heap < 0 || t < n[j].total {
                    n[j].prev = Some(cur);
                    n[j].total = t;
                    n[j].next = dist(pts[j], pts[to]);
                    if n[j].heap >= 0 {
                        let v = n[j].total + n[j].next;
                        heap.change(&mut n, j, v);
                    } else {
                        n[j].target = n[j].total + n[j].next;
                        heap.push(&mut n, j);
                    }
                }
            }
        }
    }
    if closest == from {
        return None;
    }
    Some(build(&n, closest))
}

/// abj/abr/abl/abs 의 k(): 다음 점 + 0..20 위
fn next_target(d: &mut Dragon, path: &mut Path) -> DVec3 {
    let v = path.pos();
    path.next();
    let mut y;
    loop {
        y = v.y + (d.rng.next_float() * 20.0) as f64;
        if y >= v.y {
            break;
        }
    }
    DVec3::new(v.x, y, v.z)
}

/// 도는 쪽 정리 (abj.j · abr.j · abs.j 공통): 수정이 남았으면 % 12, 아니면 안쪽 고리 12..19
fn wrap_node(srv: &Server, mut k: i32, strict: bool) -> i32 {
    let c = crate::v1122::endfight::alive_crystals(srv);
    let has = match c {
        Some(c) if strict => c > 0,
        Some(c) => c >= 0,
        None => false,
    };
    if has {
        k %= 12;
        if k < 0 {
            k += 12;
        }
    } else {
        k -= 12;
        k &= 7;
        k += 12;
    }
    k
}

// ───────── 단계 c() (서버) ─────────

fn phase_tick(srv: &mut Server, d: &mut Dragon) {
    let ph = st(d).phase;
    let p = pos(d);
    match ph {
        HOLDING | APPROACH => {
            let t = if ph == HOLDING { st(d).hold_target } else { st(d).appr_target };
            let dd = t.map(|t| dist2(t, p.x, p.y, p.z)).unwrap_or(0.0);
            if dd < 100.0 || dd > 22500.0 {
                if ph == HOLDING {
                    holding_pick(srv, d);
                } else {
                    approach_pick(srv, d);
                }
            }
        }
        STRAFE => strafe_tick(srv, d),
        LANDING => {
            if st(d).land_target.is_none() {
                let b = podium_top(srv);
                st(d).land_target = Some(DVec3::new(b.0 as f64, b.1 as f64, b.2 as f64));
            }
            let t = st(d).land_target.unwrap();
            if dist2(t, p.x, p.y, p.z) < 1.0 {
                st(d).flame_count = 0;
                set_phase(d, SCANNING);
            }
        }
        TAKEOFF => {
            let s = st(d);
            if !s.take_first && s.take_path.is_some() {
                let b = podium_top(srv);
                if dist2_block(d, b) > 100.0 {
                    set_phase(d, HOLDING);
                }
            } else {
                st(d).take_first = false;
                takeoff_pick(srv, d);
            }
        }
        FLAMING => flaming_tick(srv, d),
        SCANNING => scanning_tick(srv, d),
        ATTACKING => {
            let s = st(d);
            let t = s.attack_t;
            s.attack_t += 1;
            if t >= 40 {
                set_phase(d, FLAMING);
            }
        }
        CHARGING => {
            let s = st(d);
            match s.charge_target {
                None => set_phase(d, HOLDING),
                Some(t) => {
                    if s.charge_t > 0 && {
                        let c = s.charge_t;
                        s.charge_t += 1;
                        c >= 10
                    } {
                        set_phase(d, HOLDING);
                    } else {
                        let dd = dist2(t, p.x, p.y, p.z);
                        if dd < 100.0 || dd > 22500.0 {
                            st(d).charge_t += 1;
                        }
                    }
                }
            }
        }
        DYING => {
            st(d).dying_t += 1;
            if st(d).dying_target.is_none() {
                // amu.l(azt.a) getHeight
                let y = srv.world.top_y(0, 0);
                st(d).dying_target = Some(DVec3::new(0.0, y as f64, 0.0));
            }
            let t = st(d).dying_target.unwrap();
            let dd = dist2(t, p.x, p.y, p.z);
            let h = if !(dd < 100.0) && !(dd > 22500.0) { 1.0 } else { 0.0 };
            if d.health != h {
                d.health = h;
                d.meta_dirty = true;
            }
        }
        _ => {
            if st(d).hover_target.is_none() {
                st(d).hover_target = Some(p);
            }
        }
    }
}

/// abj.j()
fn holding_pick(srv: &mut Server, d: &mut Dragon) {
    if st(d).hold_path.as_ref().is_some_and(|p| p.done()) {
        let b = podium_top(srv);
        let c = crate::v1122::endfight::alive_crystals(srv).unwrap_or(0);
        if d.rng.next_int_n(c + 3) == 0 {
            set_phase(d, APPROACH);
            return;
        }
        let mut dd = 64.0;
        let pl = nearest_attackable(srv, b.0 as f64, b.1 as f64, b.2 as f64, dd, dd);
        if let Some(k) = pl {
            let q = &srv.players[k];
            dd = dist2_block_p(q.x, q.y, q.z, b) / 512.0;
        }
        if let Some(k) = pl {
            if d.rng.next_int_n((dd as i32).abs() + 2) == 0 || d.rng.next_int_n(c + 2) == 0 {
                let eid = srv.players[k].eid;
                start_strafe(srv, d, eid);
                return;
            }
        }
    }
    if st(d).hold_path.as_ref().is_none_or(|p| p.done()) {
        let a = nearest_node(srv, d) as i32;
        let mut b = a;
        if d.rng.next_int_n(8) == 0 {
            st(d).hold_cw = !st(d).hold_cw;
            b = a + 6;
        }
        if st(d).hold_cw {
            b += 1;
        } else {
            b -= 1;
        }
        let b = wrap_node(srv, b, false);
        let mut path = find_path(srv, d, a as usize, b as usize, None);
        if let Some(p) = path.as_mut() {
            p.next();
        }
        st(d).hold_path = path;
    }
    // k()
    if let Some(mut path) = st(d).hold_path.take() {
        if !path.done() {
            let t = next_target(d, &mut path);
            st(d).hold_target = Some(t);
        }
        st(d).hold_path = Some(path);
    }
}

fn dist2_block_p(x: f64, y: f64, z: f64, b: (i32, i32, i32)) -> f64 {
    (x - (b.0 as f64 + 0.5)).powi(2) + (y - (b.1 as f64 + 0.5)).powi(2) + (z - (b.2 as f64 + 0.5)).powi(2)
}

/// abj.a(aed) → abr.a(vp)
fn start_strafe(srv: &mut Server, d: &mut Dragon, player: i32) {
    set_phase(d, STRAFE);
    st(d).strafe_player = Some(player);
    let Some(p) = srv.players.iter().find(|p| p.eid == player) else { return };
    let (px, py, pz) = (p.x, p.y, p.z);
    let a = nearest_node(srv, d);
    let b = node_near(srv, d, px, py, pz);
    let (bx, bz) = (px.floor() as i32, pz.floor() as i32);
    let (dx, dz) = (bx as f64 - d.x, bz as f64 - d.z);
    let h = (dx * dx + dz * dz).sqrt() as f32 as f64;
    let up = (0.4f32 as f64 + h / 80.0 - 1.0).min(10.0);
    let by = (py + up).floor() as i32;
    let mut path = find_path(srv, d, a, b, Some((bx, by, bz)));
    if let Some(p) = path.as_mut() {
        p.next();
        if !p.done() {
            let t = next_target(d, p);
            st(d).strafe_target = Some(t);
        }
    }
    st(d).strafe_path = path;
}

/// abr.c()
fn strafe_tick(srv: &mut Server, d: &mut Dragon) {
    let Some(pe) = st(d).strafe_player else {
        set_phase(d, HOLDING);
        return;
    };
    let Some(k) = srv.players.iter().position(|p| p.eid == pe && p.joined && !p.dead) else {
        set_phase(d, HOLDING);
        return;
    };
    let (px, py, pz) = (srv.players[k].x, srv.players[k].y, srv.players[k].z);
    if st(d).strafe_path.as_ref().is_some_and(|p| p.done()) {
        let (dx, dz) = (px - d.x, pz - d.z);
        let h = (dx * dx + dz * dz).sqrt() as f32 as f64;
        let up = (0.4f32 as f64 + h / 80.0 - 1.0).min(10.0);
        st(d).strafe_target = Some(DVec3::new(px, py + up, pz));
    }
    let dd = st(d).strafe_target.map(|t| dist2(t, d.x, d.y, d.z)).unwrap_or(0.0);
    if dd < 100.0 || dd > 22500.0 {
        // abr.j()
        if st(d).strafe_path.as_ref().is_none_or(|p| p.done()) {
            let a = nearest_node(srv, d) as i32;
            let mut b = a;
            if d.rng.next_int_n(8) == 0 {
                st(d).strafe_cw = !st(d).strafe_cw;
                b = a + 6;
            }
            if st(d).strafe_cw {
                b += 1;
            } else {
                b -= 1;
            }
            let b = wrap_node(srv, b, true);
            let mut path = find_path(srv, d, a as usize, b as usize, None);
            if let Some(p) = path.as_mut() {
                p.next();
            }
            st(d).strafe_path = path;
        }
        if let Some(mut path) = st(d).strafe_path.take() {
            if !path.done() {
                let t = next_target(d, &mut path);
                st(d).strafe_target = Some(t);
            }
            st(d).strafe_path = Some(path);
        }
    }
    let pd2 = (px - d.x).powi(2) + (py - d.y).powi(2) + (pz - d.z).powi(2);
    if pd2 < 4096.0 {
        let eye_p = srv.players[k].eye();
        let seen = crate::bow::ray_blocks_as(srv, (d.x, d.y + 8.0 * 0.85, d.z), eye_p, true).is_none();
        if seen {
            st(d).strafe_n += 1;
            let to = norm(DVec3::new(px - d.x, 0.0, pz - d.z));
            let fw = norm(DVec3::new(mc_sin(d.yaw * (PI / 180.0)) as f64, 0.0, -mc_cos(d.yaw * (PI / 180.0)) as f64));
            let c = dot(fw, to) as f32;
            let ang = (c as f64).acos() as f32 * 180.0 / PI + 0.5;
            if st(d).strafe_n >= 5 && (0.0..10.0).contains(&ang) {
                let lk = look(d.pitch, d.yaw);
                let head = d.parts[HEAD];
                let hx = head.x - lk.x;
                let hy = head.y + head.h / 2.0 + 0.5;
                let hz = head.z - lk.z;
                let ax = px - hx;
                let ay = py + 1.8 / 2.0 - (hy + head.h / 2.0);
                let az = pz - hz;
                // 1017 드래곤 쏘는 소리 (amu.a(null, 1017, et, 0) — 64칸)
                event_near(srv, 1017, d.x.floor() as i32, d.y.floor() as i32, d.z.floor() as i32);
                let seed = d.rng.next_long();
                crate::fireball::spawn_dragon(srv, d.eid, (hx, hy, hz), (ax, ay, az), seed);
                st(d).strafe_n = 0;
                if let Some(p) = st(d).strafe_path.as_mut() {
                    while !p.done() {
                        p.next();
                    }
                }
                set_phase(d, HOLDING);
            }
        } else if st(d).strafe_n > 0 {
            st(d).strafe_n -= 1;
        }
    } else if st(d).strafe_n > 0 {
        st(d).strafe_n -= 1;
    }
}

fn event_near(srv: &Server, id: i32, x: i32, y: i32, z: i32) {
    let mut o = crate::proto::Out::id(0x28);
    o.i32(id).pos(x, y, z).i32(0).bool(false);
    for p in srv.players.iter().filter(|p| p.joined) {
        let (dx, dy, dz) = (x as f64 - p.x, y as f64 - p.y, z as f64 - p.z);
        if dx * dx + dy * dy + dz * dz < 64.0 * 64.0 {
            p.conn.send_raw(o.0.clone());
        }
    }
}

/// abl.j()
fn approach_pick(srv: &mut Server, d: &mut Dragon) {
    if st(d).appr_path.as_ref().is_none_or(|p| p.done()) {
        let a = nearest_node(srv, d);
        let b = podium_top(srv);
        let pl = nearest_attackable(srv, b.0 as f64, b.1 as f64, b.2 as f64, 128.0, 128.0);
        let to = match pl {
            Some(k) => {
                let v = norm(DVec3::new(srv.players[k].x, 0.0, srv.players[k].z));
                node_near(srv, d, -v.x * 40.0, 105.0, -v.z * 40.0)
            }
            None => node_near(srv, d, 40.0, b.1 as f64, 0.0),
        };
        let mut path = find_path(srv, d, a, to, Some(b));
        if let Some(p) = path.as_mut() {
            p.next();
        }
        st(d).appr_path = path;
    }
    if let Some(mut path) = st(d).appr_path.take() {
        if !path.done() {
            let t = next_target(d, &mut path);
            st(d).appr_target = Some(t);
        }
        st(d).appr_path = Some(path);
    }
    if st(d).appr_path.as_ref().is_some_and(|p| p.done()) {
        set_phase(d, LANDING);
    }
}

/// abs.j()
fn takeoff_pick(srv: &mut Server, d: &mut Dragon) {
    let a = nearest_node(srv, d);
    let lk = head_look(srv, d);
    let b = node_near(srv, d, -lk.x * 40.0, 105.0, -lk.z * 40.0) as i32;
    let b = wrap_node(srv, b, true);
    let mut path = find_path(srv, d, a, b as usize, None);
    if let Some(p) = path.as_mut() {
        p.next();
        // abs.k(): 끝났는지 안 보고 바로 (정품 그대로)
        if !p.done() {
            let t = next_target(d, p);
            st(d).take_target = Some(t);
        }
    }
    st(d).take_path = path;
}

/// abp.c()
fn flaming_tick(srv: &mut Server, d: &mut Dragon) {
    st(d).flame_t += 1;
    let t = st(d).flame_t;
    if t >= 200 {
        if st(d).flame_count >= 4 {
            set_phase(d, TAKEOFF);
        } else {
            set_phase(d, SCANNING);
        }
    } else if t == 10 {
        let head = d.parts[HEAD];
        let v = norm(DVec3::new(head.x - d.x, 0.0, head.z - d.z));
        let cx = head.x + v.x * 5.0 / 2.0;
        let cz = head.z + v.z * 5.0 / 2.0;
        let mut cy = head.y + head.h / 2.0;
        let (bx, bz) = (cx.floor() as i32, cz.floor() as i32);
        // amu.d(et) isAirBlock 동안 내려감
        while srv.world.get(bx, cy.floor() as i32, bz) >> 4 == 0 && cy > 0.0 {
            cy -= 1.0;
        }
        let cy = (cy.floor() as i32 + 1) as f64;
        let mut c = crate::v1122::cloud::Cloud::new(cx, cy, cz);
        c.owner = Some(d.eid);
        c.owner_dragon = true;
        c.radius = 5.0;
        c.duration = 200;
        c.particle = crate::v1122::cloud::DRAGON_BREATH;
        c.add_effect(crate::potion::Effect { id: 7, amp: 0, dur: 0, ambient: false, particles: true });
        st(d).flame_cloud = Some(c.eid);
        srv.dims.here.clouds12.push(c);
    }
}

/// abq.c()
fn scanning_tick(srv: &mut Server, d: &mut Dragon) {
    st(d).scan_t += 1;
    let t = st(d).scan_t;
    if let Some(k) = nearest_attackable(srv, d.x, d.y, d.z, 20.0, 10.0) {
        if t > 25 {
            set_phase(d, ATTACKING);
        } else {
            let (px, pz) = (srv.players[k].x, srv.players[k].z);
            let to = norm(DVec3::new(px - d.x, 0.0, pz - d.z));
            let fw = norm(DVec3::new(mc_sin(d.yaw * (PI / 180.0)) as f64, 0.0, -mc_cos(d.yaw * (PI / 180.0)) as f64));
            let c = dot(fw, to) as f32;
            let ang = (c as f64).acos() as f32 * 180.0 / PI + 0.5;
            if !(0.0..=10.0).contains(&ang) {
                let head = d.parts[HEAD];
                let (dx, dz) = (px - head.x, pz - head.z);
                let r = wrap(180.0 - dx.atan2(dz) * 180.0 / PI as f64 - d.yaw as f64).clamp(-100.0, 100.0);
                d.yaw_vel *= 0.8;
                let mut f = (dx * dx + dz * dz).sqrt() as f32 + 1.0;
                let f2 = f;
                if f > 40.0 {
                    f = 40.0;
                }
                d.yaw_vel = (d.yaw_vel as f64 + r * (0.7 / f / f2) as f64) as f32;
                d.yaw += d.yaw_vel;
            }
        }
    } else if t >= 100 {
        let far = nearest_attackable(srv, d.x, d.y, d.z, 150.0, 150.0);
        set_phase(d, TAKEOFF);
        if let Some(k) = far {
            let q = DVec3::new(srv.players[k].x, srv.players[k].y, srv.players[k].z);
            set_phase(d, CHARGING);
            st(d).charge_target = Some(q);
        }
    }
}

/// 단계 g() 목표
fn phase_target(d: &mut Dragon) -> Option<DVec3> {
    let s = st(d);
    match s.phase {
        HOLDING => s.hold_target,
        STRAFE => s.strafe_target,
        APPROACH => s.appr_target,
        LANDING => s.land_target,
        TAKEOFF => s.take_target,
        CHARGING => s.charge_target,
        DYING => s.dying_target,
        HOVER => s.hover_target,
        _ => None,
    }
}

/// 단계 f() 최대 오름
fn max_rise(ph: i32) -> f32 {
    match ph {
        LANDING => 1.5,
        CHARGING | DYING => 3.0,
        HOVER => 1.0,
        _ => 0.6,
    }
}

/// 단계 h() 회전 배율
fn turn(d: &Dragon, ph: i32) -> f32 {
    let f = ((d.vx * d.vx + d.vz * d.vz).sqrt() as f32) + 1.0;
    let f2 = f.min(40.0);
    if ph == LANDING {
        f2 / f
    } else {
        0.7 / f2 / f
    }
}

// ───────── abd.n 서버 갈래 ─────────

pub fn living_update(srv: &mut Server, d: &mut Dragon) {
    flush_clouds(srv);
    if d.health <= 0.0 {
        for _ in 0..3 {
            d.rng.next_float();
        }
        return;
    }
    heal(srv, d);
    d.yaw = wrapf(d.yaw);
    if d.ring_i < 0 {
        for r in d.ring.iter_mut() {
            r[0] = d.yaw as f64;
            r[1] = d.y;
        }
    }
    d.ring_i += 1;
    if d.ring_i == 64 {
        d.ring_i = 0;
    }
    let ri = d.ring_i as usize;
    d.ring[ri][0] = d.yaw as f64;
    d.ring[ri][1] = d.y;

    let before = st(d).phase;
    phase_tick(srv, d);
    if st(d).phase != before {
        phase_tick(srv, d);
    }
    flush_clouds(srv);
    let ph = st(d).phase;
    if let Some(t) = phase_target(d) {
        let dx = t.x - d.x;
        let mut dy = t.y - d.y;
        let dz = t.z - d.z;
        let d3 = dx * dx + dy * dy + dz * dz;
        let f = max_rise(ph) as f64;
        dy = (dy / ((dx * dx + dz * dz).sqrt() as f32) as f64).clamp(-f, f);
        d.vy += dy * 0.1f32 as f64;
        d.yaw = wrapf(d.yaw);
        let r = wrap(180.0 - dx.atan2(dz) * 180.0 / PI as f64 - d.yaw as f64).clamp(-50.0, 50.0);
        let v3 = norm(DVec3::new(dx, t.y - d.y, dz));
        let yr = d.yaw * (PI / 180.0);
        let v31 = norm(DVec3::new(mc_sin(yr) as f64, d.vy, -mc_cos(yr) as f64));
        let f4 = ((dot(v31, v3) as f32 + 0.5) / 1.5).max(0.0);
        d.yaw_vel *= 0.8;
        d.yaw_vel = (d.yaw_vel as f64 + r * turn(d, ph) as f64) as f32;
        d.yaw += d.yaw_vel * 0.1;
        let f6 = (2.0 / (d3 + 1.0)) as f32;
        let fr = 0.06f32 * (f4 * f6 + (1.0 - f6));
        // vg.b(strafe 0, up 0, forward −1, friction) moveRelative
        let (s, fw) = (0.0f32, -1.0f32 * fr);
        let ys = mc_sin(d.yaw * 0.017453292);
        let yc = mc_cos(d.yaw * 0.017453292);
        d.vx += (s * yc - fw * ys) as f64;
        d.vz += (fw * yc + s * ys) as f64;
        if d.slowed {
            d.x += d.vx * 0.8f32 as f64;
            d.y += d.vy * 0.8f32 as f64;
            d.z += d.vz * 0.8f32 as f64;
        } else {
            d.x += d.vx;
            d.y += d.vy;
            d.z += d.vz;
        }
        let v32 = norm(DVec3::new(d.vx, d.vy, d.vz));
        let f8 = 0.8 + 0.15 * ((dot(v32, v31) as f32 + 1.0) / 2.0);
        d.vx *= f8 as f64;
        d.vz *= f8 as f64;
        d.vy *= 0.91f32 as f64;
    }
    // 조각
    const SIZE: [(f64, f64); 8] = [(1.0, 1.0), (3.0, 3.0), (5.0, 3.0), (2.0, 2.0), (2.0, 2.0), (2.0, 2.0), (4.0, 2.0), (4.0, 3.0)];
    for (p, &(w, h)) in d.parts.iter_mut().zip(SIZE.iter()) {
        p.w = w;
        p.h = h;
    }
    let f12 = (d.ring_at(5)[1] - d.ring_at(10)[1]) as f32 * 10.0 * (PI / 180.0);
    let f13 = mc_cos(f12);
    let f14 = mc_sin(f12);
    let f15 = d.yaw * (PI / 180.0);
    let f16 = mc_sin(f15);
    let f17 = mc_cos(f15);
    let (x, y, z) = (d.x, d.y, d.z);
    d.parts[BODY].set(x + (f16 * 0.5) as f64, y, z - (f17 * 0.5) as f64);
    d.parts[WING1].set(x + (f17 * 4.5) as f64, y + 2.0, z + (f16 * 4.5) as f64);
    d.parts[WING2].set(x - (f17 * 4.5) as f64, y + 2.0, z - (f16 * 4.5) as f64);
    if d.hurt_time == 0 {
        let body = d.parts[BODY];
        let w1 = d.parts[WING1].bb().grow(4.0, 2.0, 4.0).offset(0.0, -2.0, 0.0);
        let w2 = d.parts[WING2].bb().grow(4.0, 2.0, 4.0).offset(0.0, -2.0, 0.0);
        let sit = sitting(ph);
        wing(srv, d, w1, body.x, body.z, sit);
        wing(srv, d, w2, body.x, body.z, sit);
        let h = d.parts[HEAD].bb().grow(1.0, 1.0, 1.0);
        let n = d.parts[NECK].bb().grow(1.0, 1.0, 1.0);
        crate::end::head_attack(srv, d, h);
        crate::end::head_attack(srv, d, n);
    }
    let a5 = d.ring_at(5);
    let f3 = mc_sin(d.yaw * (PI / 180.0) - d.yaw_vel * 0.01);
    let f18 = mc_cos(d.yaw * (PI / 180.0) - d.yaw_vel * 0.01);
    // abd.q(1): 앉은 단계 −1, 아니면 고리 5 − 고리 0
    let hy = if sitting(ph) { -1.0 } else { (a5[1] - d.ring_at(0)[1]) as f32 };
    d.parts[HEAD].set(x + (f3 * 6.5 * f13) as f64, y + hy as f64 + (f14 * 6.5) as f64, z - (f18 * 6.5 * f13) as f64);
    d.parts[NECK].set(x + (f3 * 5.5 * f13) as f64, y + hy as f64 + (f14 * 5.5) as f64, z - (f18 * 5.5 * f13) as f64);
    for j in 0..3 {
        let a2 = d.ring_at(12 + j * 2);
        let f19 = d.yaw * (PI / 180.0) + wrap(a2[0] - a5[0]) as f32 * (PI / 180.0);
        let f20 = mc_sin(f19);
        let f21 = mc_cos(f19);
        let f23 = (j + 1) as f32 * 2.0;
        d.parts[3 + j as usize].set(x - ((f16 * 1.5 + f20 * f23) * f13) as f64, y + (a2[1] - a5[1]) - ((f23 + 1.5) * f14) as f64 + 1.5, z + ((f17 * 1.5 + f21 * f23) * f13) as f64);
    }
    let (h, n, b) = (d.parts[HEAD].bb(), d.parts[NECK].bb(), d.parts[BODY].bb());
    d.slowed = destroy(srv, d, &h) | destroy(srv, d, &n) | destroy(srv, d, &b);
}

/// abd.dg(): 고쳐 주는 수정 (1.12 는 수정이 깨질 때 머리 피해를 abd.a(abc, et, ur) 가 준다)
fn heal(srv: &mut Server, d: &mut Dragon) {
    if let Some(c) = d.healing {
        if !srv.dims.here.end.crystals.iter().any(|k| k.eid == c && !k.dead) {
            d.healing = None;
        } else if d.ticks % 10 == 0 && d.health < 200.0 {
            d.health = (d.health + 1.0).min(200.0);
            d.meta_dirty = true;
        }
    }
    if d.rng.next_int_n(10) == 0 {
        let area = d.bb().grow(32.0, 32.0, 32.0);
        let mut best = None;
        let mut bd = f64::MAX;
        for c in srv.dims.here.end.crystals.iter() {
            if c.dead || !c.bb().intersects(&area) {
                continue;
            }
            let dd = (c.x - d.x).powi(2) + (c.y - d.y).powi(2) + (c.z - d.z).powi(2);
            if dd < bd {
                bd = dd;
                best = Some(c.eid);
            }
        }
        d.healing = best;
    }
}

/// abd.a(List): 밀기 + (앉지 않았으면) 5 피해
fn wing(srv: &mut Server, d: &Dragon, area: Aabb, cx: f64, cz: f64, sit: bool) {
    crate::end::wing_push(srv, area, cx, cz);
    if sit {
        return;
    }
    let hits: Vec<usize> = srv.players.iter().enumerate().filter(|(_, p)| p.joined && !p.dead && !p.spectator() && p.bb().intersects(&area)).map(|(k, _)| k).collect();
    for k in hits {
        // ur.a(vp) 몹 공격 5 (난이도 배율) — 정품 bT() < T − 2 (복수 타이머) 조건은 미확인·늘 참
        let dmg = crate::mob::living::scale_for_difficulty(srv.level.difficulty(), 5.0);
        let name = srv.players[k].name.clone();
        crate::tick::hurt(srv, k, dmg, &format!("{{\"translate\":\"death.attack.mob\",\"with\":[\"{name}\",{{\"translate\":\"entity.EnderDragon.name\"}}]}}"), true);
    }
    let _ = d;
}

/// abd.b(bhb): 공기·불 아니면 — mobGriefing 거짓이면 막힘, 장벽·흑요석·엔드 돌·기반암·엔드 포탈·틀은 막힘,
/// 명령 블록 3종·철창·끝 관문도 막힘, 나머지는 지움
fn destroy(srv: &mut Server, d: &mut Dragon, bb: &Aabb) -> bool {
    let (x0, y0, z0) = (bb.min.x.floor() as i32, bb.min.y.floor() as i32, bb.min.z.floor() as i32);
    let (x1, y1, z1) = (bb.max.x.floor() as i32, bb.max.y.floor() as i32, bb.max.z.floor() as i32);
    let grief = srv.level.rule_bool("mobGriefing");
    let mut blocked = false;
    let mut broke = false;
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                if !(0..256).contains(&y) || !srv.world.chunks.contains_key(&(x >> 4, z >> 4)) {
                    continue;
                }
                let id = srv.world.get(x, y, z) >> 4;
                if id == 0 || id == 51 {
                    continue;
                }
                if !grief || matches!(id, 166 | 49 | 121 | 7 | 119 | 120) || matches!(id, 137 | 210 | 211 | 101 | 209) {
                    blocked = true;
                } else {
                    crate::tile::remove(srv, x, y, z);
                    crate::tick::set_block(srv, x, y, z, 0);
                    broke = true;
                }
            }
        }
    }
    if broke {
        for _ in 0..3 {
            d.rng.next_float();
        }
    }
    blocked
}

/// abd.a(abb, ur, float) attackEntityFromPart
pub fn part_hurt(srv: &mut Server, d: &mut Dragon, part: usize, mut amount: f32, src: Src, arrow: Option<i32>) -> bool {
    let ph = st(d).phase;
    // abg.a: 앉은 단계 + 화살 → 불 1초, 0
    if sitting(ph) {
        if let Some(a) = arrow {
            crate::bow::set_fire(a, 20);
            amount = 0.0;
        }
    }
    if part != HEAD {
        amount = amount / 4.0 + amount.min(1.0);
    }
    if amount < 0.01 {
        return false;
    }
    if matches!(src, Src::Player { .. } | Src::Explosion) {
        let h0 = d.health;
        crate::end::living_hurt(srv, d, amount, src);
        if d.health <= 0.0 && !sitting(ph) {
            d.health = 1.0;
            d.meta_dirty = true;
            set_phase(d, DYING);
        }
        if sitting(st(d).phase) {
            let hp = d.health;
            let s = st(d);
            s.sit_dmg = (s.sit_dmg as f32 + (h0 - hp)) as i32;
            if s.sit_dmg as f32 > 0.25 * 200.0 {
                s.sit_dmg = 0;
                set_phase(d, TAKEOFF);
            }
        }
    }
    true
}

/// abd.a(abc, et, ur): 깨진 수정 — 쏜 플레이어(없으면 64 안 가장 가까운)·고쳐 주던 수정이면 머리 10 · 맴돌기면 쏘러 감
pub fn crystal_destroyed(srv: &mut Server, ceid: i32, at: (f64, f64, f64), src: Src) {
    let Some(mut d) = srv.dims.here.end.dragon.take() else { return };
    let player = match src {
        // 출처 플레이어 eid 는 Src 에 없어 그 자리에서 가장 가까운 플레이어로 (미확인 — 보통 같은 사람)
        Src::Player { x, z } => srv.players.iter().enumerate().filter(|(_, p)| p.joined && !p.dead).min_by(|a, b| ((a.1.x - x).powi(2) + (a.1.z - z).powi(2)).total_cmp(&((b.1.x - x).powi(2) + (b.1.z - z).powi(2)))).map(|(k, _)| k),
        _ => nearest_attackable(srv, at.0, at.1, at.2, 64.0, 64.0),
    };
    if d.healing == Some(ceid) {
        part_hurt(srv, &mut d, HEAD, 10.0, Src::Explosion, None);
    }
    // abj.a(abc, et, ur, aed): 창작(disableDamage) 아니면 쏘기
    if st(&mut d).phase == HOLDING {
        if let Some(k) = player.filter(|&k| !srv.players[k].creative()) {
            let eid = srv.players[k].eid;
            start_strafe(srv, &mut d, eid);
        }
    }
    srv.dims.here.end.dragon = Some(d);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// abd.p(): 24 점 자리 (평평한 시험 세계는 땅이 낮아 높이 = 바다 63 + 10)
    #[test]
    fn nodes_and_path() {
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut srv = crate::server::test_server("drg12", 1);
        let mut d = Dragon::new(0.0, 128.0, 0.0, 0.0, 5);
        set_phase(&mut d, HOLDING);
        let n = nodes(&mut srv, &mut d);
        // 정품 식: (int)(60·cos(2(−π + π/12·i)))
        assert_eq!((n[0].0, n[0].2), (60, 0));
        assert_eq!((n[3].0, n[3].2), ((60.0 * mc_cos(2.0 * (-PI + PI / 12.0 * 3.0))) as i32, (60.0 * mc_sin(2.0 * (-PI + PI / 12.0 * 3.0))) as i32));
        assert_eq!(n[12].1, 73.max(n[12].1));
        assert!(n[12].1 >= 73 && n[0].1 >= 73);
        // 이웃 비트: 0 ↔ 1·11·12
        assert_eq!(LINKS[0], (1 << 1) | (1 << 11) | (1 << 12));
        // 수정이 없으면 (관리자 없음) 안쪽만 → 0 에서 가는 길은 null 이 아닌 가까운 점까지
        let p = find_path(&mut srv, &mut d, 12, 16, None).expect("안쪽 길");
        assert_eq!(p.pts.first(), Some(&n[12]));
        assert_eq!(p.pts.last(), Some(&n[16]));
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-drg12-{}", std::process::id())));
    }

    /// 단계 흐름: 내려오기 → 앉기(받침 1칸 안) → 둘러보기, 앉은 단계에서 화살은 0, 체력 0 이면 1 로 두고 죽어 가기
    #[test]
    fn phases_and_hurt() {
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut srv = crate::server::test_server("drg12b", 1);
        let mut d = Dragon::new(0.0, 100.0, 0.0, 0.0, 6);
        set_phase(&mut d, LANDING);
        let b = podium_top(&mut srv);
        d.x = b.0 as f64;
        d.y = b.1 as f64;
        d.z = b.2 as f64;
        phase_tick(&mut srv, &mut d);
        assert_eq!(st(&mut d).phase, SCANNING);
        // 앉은 단계: 화살 0 → 안 받음
        assert!(!part_hurt(&mut srv, &mut d, HEAD, 9.0, Src::Player { x: 5.0, z: 5.0 }, Some(-1)));
        // 날아다니는 단계: 조각 피해 /4 + min(1)
        set_phase(&mut d, HOLDING);
        let h0 = d.health;
        assert!(part_hurt(&mut srv, &mut d, BODY, 8.0, Src::Player { x: 5.0, z: 5.0 }, None));
        assert!((h0 - d.health - 3.0).abs() < 1e-6, "{}", h0 - d.health);
        // 죽을 만큼 → 체력 1 · 죽어 가기
        d.hurt_resist = 0;
        d.health = 2.0;
        part_hurt(&mut srv, &mut d, HEAD, 50.0, Src::Explosion, None);
        assert_eq!(d.health, 1.0);
        assert_eq!(st(&mut d).phase, DYING);
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-drg12b-{}", std::process::id())));
    }

    /// 맴돌기에서 실제로 날아 목표 점 쪽으로 간다 (단계 AI 가 목표를 준다)
    #[test]
    fn holding_flies_along_path() {
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut srv = crate::server::test_server("drg12c", 1);
        let mut d = Dragon::new(0.0, 128.0, 0.0, 0.0, 7);
        set_phase(&mut d, HOLDING);
        for _ in 0..200 {
            living_update(&mut srv, &mut d);
        }
        assert!(st(&mut d).hold_target.is_some(), "목표가 정해짐");
        let moved = (d.x * d.x + d.z * d.z).sqrt();
        assert!(moved > 5.0, "날아감 {moved}");
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-drg12c-{}", std::process::id())));
    }
}
