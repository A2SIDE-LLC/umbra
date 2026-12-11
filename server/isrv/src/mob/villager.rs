//! 주민 번식·먹을거리 (정품 wi EntityVillager 의 인벤토리 bB·Willing bu·isMating bo·E() 마을 찾기,
//! rk EntityAIVillagerMate, sj EntityAIVillagerInteract, rf EntityAIHarvestFarmland(ro MoveToBlock), rp MoveTowardsRestriction).
//! 마을 자체는 crate::village (th·tf·te).
//! rw 아이들 놀기, rm 집 안으로, sb 문 제한, ru 문 열기, si·rj 거래 중 멈춤·바라보기, sg 골렘 꽃 받기 — more.rs MoreTask.

use super::ai::{self, Task};
use super::phys::{mc_cos, mc_sin, DVec3};
use super::{Ctx, Extra, Fx, Kind, Mob};
use crate::proto::Item;
use crate::server::Server;
use std::cell::RefCell;
use std::collections::HashMap;

const BREAD: i16 = 297;
const WHEAT: i16 = 296;
const SEEDS: i16 = 295;
const CARROT: i16 = 391;
const POTATO: i16 = 392;

/// wi 의 번식 상태 (MoreExtra::Villager.st)
#[derive(Clone, Debug)]
pub struct VState {
    /// wi.bB 인벤토리 (oq "Items", 8칸)
    pub inv: Vec<Option<Item>>,
    /// wi.bo isMating
    pub mating: bool,
    /// wi.bn randomTickDivider
    pub tick_div: i32,
    /// wi.bm 마을 (village.rs Village.id)
    pub village: Option<u32>,
    /// wi.bz isLookingForHome → 다음 마을 찾기 때 명성 +5 (wi.cp)
    pub rep_boost: bool,
    /// wi.bA areAdditionalTasksSet
    pub tasks_added: bool,
    /// wi.bp isPlaying (rw)
    pub playing: bool,
}

impl Default for VState {
    fn default() -> Self {
        VState { inv: vec![None; 8], mating: false, tick_div: 0, village: None, rep_boost: false, tasks_added: false, playing: false }
    }
}

/// 다른 주민이 읽는 요약 (틱 앞에 찍는다)
#[derive(Clone, Copy, Debug, Default)]
pub struct VInfo {
    pub age: i32,
    pub willing: bool,
    /// n(true) 가 참이 될 것 (이미 Willing 이거나 먹을 게 있어 먹고 Willing 이 됨)
    pub would_will: bool,
    pub mating: bool,
    /// ct() 먹을 게 필요함
    pub wants: bool,
    /// cn() isPlaying
    pub playing: bool,
}

/// 마을 요약 (틱 앞에 찍는다)
#[derive(Clone, Copy, Debug)]
pub struct VView {
    pub id: u32,
    pub center: (i32, i32, i32),
    pub radius: i32,
    pub doors: i32,
    pub pop: i32,
    pub season: bool,
}

thread_local! {
    static INFO: RefCell<HashMap<i32, VInfo>> = RefCell::new(HashMap::new());
    static VIEWS: RefCell<Vec<VView>> = const { RefCell::new(Vec::new()) };
    /// 마을 번호 → (tf.k 공격자 eid, tf.d(이름) 명성 −15 이하인 플레이어 eid) — 철 골렘 sl 용
    static DEFEND: RefCell<HashMap<u32, (Vec<i32>, Vec<i32>)>> = RefCell::new(HashMap::new());
    /// 마을 번호 → 문 (tf.f() 순서) — 골렘 rn, 주민 rm·sb 용
    static DOORS: RefCell<HashMap<u32, Vec<DoorView>>> = RefCell::new(HashMap::new());
}

/// te 요약: 문 자리 a, 안쪽 칸 b (= a 에서 안쪽으로 2), 안쪽 방향 c, 열기 제한 수 f
#[derive(Clone, Copy, Debug)]
pub struct DoorView {
    pub pos: (i32, i32, i32),
    pub inside_pos: (i32, i32, i32),
    pub facing: (i32, i32),
    pub openings: i32,
}

impl DoorView {
    /// te.a(cj): 문 자리 거리² (정수)
    pub fn dist_door(&self, p: (i32, i32, i32)) -> i32 {
        ((p.0 - self.pos.0).pow(2) + (p.1 - self.pos.1).pow(2) + (p.2 - self.pos.2).pow(2)) as i32
    }
    /// te.b(cj): 안쪽 칸 거리² (정수)
    pub fn dist_inside(&self, p: (i32, i32, i32)) -> i32 {
        ((p.0 - self.inside_pos.0).pow(2) + (p.1 - self.inside_pos.1).pow(2) + (p.2 - self.inside_pos.2).pow(2)) as i32
    }
    /// te.c(cj) isInsideSide — 정품 그대로 z 차이에 문 y 를 쓴다 (☃.p() − a.o())
    pub fn inside_side(&self, p: (i32, i32, i32)) -> bool {
        let dx = p.0 - self.pos.0;
        let dz = p.2 - self.pos.1;
        dx * self.facing.0 + dz * self.facing.1 >= 0
    }
}

/// th.a(cj, r) 로 찾은 마을 (번호, 문들)
pub fn village_doors(p: (i32, i32, i32), r: i32) -> Option<(u32, Vec<DoorView>)> {
    let v = nearest_view(p, r)?;
    DOORS.with(|d| d.borrow().get(&v.id).cloned()).map(|d| (v.id, d))
}

/// th.a(cj, 0) 로 찾은 마을의 문 자리들
pub fn doors_near(p: (i32, i32, i32)) -> Option<Vec<(i32, i32, i32)>> {
    village_doors(p, 0).map(|(_, d)| d.iter().map(|d| d.pos).collect())
}

/// wi.cn isPlaying (다른 주민)
pub fn playing(eid: i32) -> bool {
    info(eid).is_some_and(|i| i.playing)
}

pub fn set_playing(m: &mut Mob, v: bool) {
    if let Some(st) = state_mut(m) {
        st.playing = v;
    }
}

/// sl 이 쓰는 마을 공격자·미움받는 플레이어
pub fn defend_info(village: u32) -> Option<(Vec<i32>, Vec<i32>)> {
    DEFEND.with(|d| d.borrow().get(&village).cloned())
}

fn info(eid: i32) -> Option<VInfo> {
    INFO.with(|m| m.borrow().get(&eid).copied())
}

fn view(id: u32) -> Option<VView> {
    VIEWS.with(|v| v.borrow().iter().find(|v| v.id == id).copied())
}

/// th.a(cj, r) getNearestVillage 를 요약에서
fn nearest_view(p: (i32, i32, i32), r: i32) -> Option<VView> {
    VIEWS.with(|vs| {
        let mut best = None;
        let mut bd = f32::MAX as f64;
        for v in vs.borrow().iter() {
            let (dx, dy, dz) = ((v.center.0 - p.0) as f64, (v.center.1 - p.1) as f64, (v.center.2 - p.2) as f64);
            let d = dx * dx + dy * dy + dz * dz;
            if d >= bd {
                continue;
            }
            let f = (r + v.radius) as f32;
            if d > (f * f) as f64 {
                continue;
            }
            best = Some(*v);
            bd = d;
        }
        best
    })
}

pub fn state(m: &Mob) -> Option<&VState> {
    match &m.x {
        Extra::More(super::more::MoreExtra::Villager { st, .. }) => Some(st),
        _ => None,
    }
}

pub fn state_mut(m: &mut Mob) -> Option<&mut VState> {
    match &mut m.x {
        Extra::More(super::more::MoreExtra::Villager { st, .. }) => Some(st),
        _ => None,
    }
}

fn profession(m: &Mob) -> i32 {
    match &m.x {
        // ---- fix12s-mob ---- 1.12 ady.dl(): % 6 (5 = nitwit — 농부로 보지 않게)
        Extra::More(super::more::MoreExtra::Villager { profession, .. }) => profession.rem_euclid(if crate::ver::current().v19() { 6 } else { 5 }),
        _ => 0,
    }
}

fn age(m: &Mob) -> i32 {
    match &m.x {
        Extra::More(super::more::MoreExtra::Villager { age, .. }) => *age,
        _ => 0,
    }
}

fn willing(m: &Mob) -> bool {
    match &m.x {
        Extra::More(super::more::MoreExtra::Villager { trades, .. }) => trades.willing,
        _ => false,
    }
}

fn set_willing(m: &mut Mob, w: bool) {
    if let Extra::More(super::more::MoreExtra::Villager { trades, .. }) = &mut m.x {
        trades.willing = w;
    }
}

/// wi.s(int) hasEnoughFoodToBreed 의 배수판
fn food(m: &Mob, mult: i32) -> bool {
    let farmer = profession(m) == 0;
    let Some(st) = state(m) else { return false };
    st.inv.iter().flatten().any(|it| {
        let n = it.count as i32;
        (it.id == BREAD && n >= 3 * mult) || (it.id == POTATO && n >= 12 * mult) || (it.id == CARROT && n >= 12 * mult) || (farmer && it.id == WHEAT && n >= 9 * mult)
    })
}

/// wi.cs: 남는 먹을거리 (나눠 줄 수 있음)
fn surplus(m: &Mob) -> bool {
    food(m, 2)
}

/// wi.ct: 먹을 게 필요함 (농부는 5배까지 모은다)
fn wants(m: &Mob) -> bool {
    if profession(m) == 0 {
        !food(m, 5)
    } else {
        !food(m, 1)
    }
}

/// wi.cu: 심을 것이 있음 (씨앗·당근·감자)
fn has_seeds(m: &Mob) -> bool {
    state(m).is_some_and(|st| st.inv.iter().flatten().any(|it| matches!(it.id, SEEDS | CARROT | POTATO)))
}

/// wi.n(boolean) getIsWillingToMate(true): 아직 아니면 빵 3·당근/감자 12 를 먹고 Willing (상태 18)
pub fn make_willing(m: &mut Mob, fx: &mut Vec<Fx>) -> bool {
    if !willing(m) && food(m, 1) {
        let eid = m.eid;
        let Some(st) = state_mut(m) else { return false };
        let mut ate = false;
        for slot in st.inv.iter_mut() {
            if let Some(it) = slot {
                if it.id == BREAD && it.count >= 3 {
                    it.count -= 3;
                    ate = true;
                } else if (it.id == POTATO || it.id == CARROT) && it.count >= 12 {
                    it.count -= 12;
                    ate = true;
                }
                if it.count <= 0 {
                    *slot = None;
                }
            }
            if ate {
                fx.push(Fx::Status { eid, status: 18 });
                set_willing(m, true);
                break;
            }
        }
    }
    willing(m)
}

fn would_will(m: &Mob) -> bool {
    willing(m) || state(m).is_some_and(|st| st.inv.iter().flatten().any(|it| (it.id == BREAD && it.count >= 3) || ((it.id == POTATO || it.id == CARROT) && it.count >= 12)))
}

/// oq.a(zx) func_174894_a: 같은 것끼리 먼저 채우고 빈 칸에. 남은 것 (없으면 None)
pub fn add_item(inv: &mut [Option<Item>], item: Item) -> Option<Item> {
    let mut left = item;
    for slot in inv.iter_mut() {
        let Some(it) = slot else { continue };
        if it.id == left.id && it.damage == left.damage && it.tag == left.tag {
            let max = it.max_stack().min(64);
            let room = max - it.count as i32;
            if room > 0 {
                let n = room.min(left.count as i32);
                it.count += n as i8;
                left.count -= n as i8;
                if left.count <= 0 {
                    return None;
                }
            }
        }
    }
    for slot in inv.iter_mut() {
        if slot.is_none() {
            *slot = Some(left);
            return None;
        }
    }
    Some(left)
}

/// wi.a(zw): 주울 것 (빵·감자·당근·밀·씨앗)
fn wanted(id: i16) -> bool {
    matches!(id, BREAD | POTATO | CARROT | WHEAT | SEEDS)
}

/// 틱 앞: 다른 주민·마을 요약을 찍는다
pub fn snapshot(srv: &mut Server) {
    let villages: Vec<VView> = crate::village::get(srv)
        .list
        .iter()
        .map(|v| VView { id: v.id, center: v.center, radius: v.radius, doors: v.doors.len() as i32, pop: v.pop, season: v.mating_season() })
        .collect();
    VIEWS.with(|v| *v.borrow_mut() = villages);
    let names: Vec<(String, i32)> = srv.players.iter().filter(|p| p.joined).map(|p| (p.name.clone(), p.eid)).collect();
    let defend: HashMap<u32, (Vec<i32>, Vec<i32>)> = crate::village::get(srv)
        .list
        .iter()
        .map(|v| {
            // tf.c(pr): j.keySet() 중 d(이름) 이고 adm.a(이름) 으로 찾은 플레이어
            let bad: Vec<i32> = v
                .reputation
                .iter()
                .filter(|(_, &r)| r <= -15)
                .filter_map(|(name, _)| names.iter().find(|(n, _)| n == name).map(|(_, e)| *e))
                .collect();
            (v.id, (v.aggressor_ids(), bad))
        })
        .collect();
    DEFEND.with(|d| *d.borrow_mut() = defend);
    let doors: HashMap<u32, Vec<DoorView>> = crate::village::get(srv)
        .list
        .iter()
        .map(|v| {
            let ds = v
                .doors
                .iter()
                .map(|d| {
                    // te(cj, idx, idz, ts): 방향 = idx<0 서, >0 동, 아니면 idz<0 북, 아니면 남 — b = a 에서 2칸
                    let f = if d.inside.0 < 0 {
                        (-1, 0)
                    } else if d.inside.0 > 0 {
                        (1, 0)
                    } else if d.inside.1 < 0 {
                        (0, -1)
                    } else {
                        (0, 1)
                    };
                    DoorView { pos: d.pos, inside_pos: (d.pos.0 + f.0 * 2, d.pos.1, d.pos.2 + f.1 * 2), facing: f, openings: d.openings }
                })
                .collect();
            (v.id, ds)
        })
        .collect();
    DOORS.with(|d| *d.borrow_mut() = doors);
    let infos: HashMap<i32, VInfo> = srv
        .mobs
        .list
        .iter()
        .filter(|m| m.kind == Kind::Villager && !m.removed)
        .map(|m| (m.eid, VInfo { age: age(m), willing: willing(m), would_will: would_will(m), mating: state(m).is_some_and(|s| s.mating), wants: wants(m), playing: state(m).is_some_and(|s| s.playing) }))
        .collect();
    INFO.with(|m| *m.borrow_mut() = infos);
}

/// ty.E updateAITasks: 70+rand(50) 틱마다 가까운 마을(32) — 있으면 집 = 중심·(int)(반지름×0.6), 없으면 집 없앰
pub fn golem_village(srv: &mut Server) {
    for k in 0..srv.mobs.list.len() {
        let m = &mut srv.mobs.list[k];
        if m.kind != Kind::IronGolem || !m.alive() || m.no_ai {
            continue;
        }
        let p = (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32);
        let Extra::More(super::more::MoreExtra::Golem { home_div, .. }) = &mut m.x else { continue };
        *home_div -= 1;
        if *home_div > 0 {
            continue;
        }
        *home_div = 70 + m.rng.next_int_n(50);
        let near = crate::village::get(srv).nearest(p, 32).map(|v| (v.id, v.center, v.radius));
        let m = &mut srv.mobs.list[k];
        let Extra::More(super::more::MoreExtra::Golem { village, .. }) = &mut m.x else { continue };
        *village = near.map(|v| v.0);
        m.home = near.map(|(_, c, r)| (c, ((r as f32 * 0.6) as i32) as f32));
    }
}

/// wi.E 앞부분 (updateAITasks): 70+rand(50) 틱마다 자리를 마을 모음에 알리고 가까운 마을(32)을 집으로
pub fn find_village(srv: &mut Server) {
    for k in 0..srv.mobs.list.len() {
        let m = &mut srv.mobs.list[k];
        if m.kind != Kind::Villager || !m.alive() || m.no_ai {
            continue;
        }
        let p = (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32);
        let next = 70 + m.rng.next_int_n(50);
        let Some(st) = state_mut(m) else { continue };
        st.tick_div -= 1;
        if st.tick_div > 0 {
            continue;
        }
        st.tick_div = next;
        let vs = crate::village::get(srv);
        vs.add_position(p);
        let near = vs.nearest(p, 32).map(|v| (v.id, v.center, v.radius));
        let m = &mut srv.mobs.list[k];
        match near {
            None => {
                // py.cj detachHome
                m.home = None;
                if let Some(st) = state_mut(m) {
                    st.village = None;
                }
            }
            Some((id, center, radius)) => {
                m.home = Some((center, radius as f32));
                let boost = state_mut(m).map(|st| {
                    st.village = Some(id);
                    std::mem::take(&mut st.rep_boost)
                });
                if boost == Some(true) {
                    // tf.b(5): 모든 플레이어 명성 +5
                    if let Some(v) = crate::village::get(srv).get_mut(id) {
                        let names: Vec<String> = v.reputation.keys().cloned().collect();
                        for n in names {
                            v.add_reputation(&n, 5);
                        }
                    }
                }
            }
        }
    }
}

/// pr.m 의 줍기 (wi.a(uz)): 살아 있고 mobGriefing 이면 몸 상자 ±1 (y 0) 안의 아이템 중 먹을거리를 인벤토리로 (소리·집는 몸짓 없음)
pub fn pick_up(srv: &mut Server) {
    if !srv.level.rule_bool("mobGriefing") {
        return;
    }
    for k in 0..srv.mobs.list.len() {
        let m = &srv.mobs.list[k];
        if m.kind != Kind::Villager || !m.alive() {
            continue;
        }
        let bb = m.b.bb;
        let (x0, y0, z0, x1, y1, z1) = (bb.min.x - 1.0, bb.min.y, bb.min.z - 1.0, bb.max.x + 1.0, bb.max.y, bb.max.z + 1.0);
        let mut changed = Vec::new();
        for e in srv.entities.iter_mut() {
            if e.removed {
                continue;
            }
            let crate::entity::Kind::Item { item, pickup_delay, .. } = &mut e.kind else { continue };
            if *pickup_delay > 0 || !wanted(item.id) {
                continue;
            }
            // uz 상자 0.25×0.25
            if !(e.x + 0.125 > x0 && e.x - 0.125 < x1 && e.y + 0.25 > y0 && e.y < y1 && e.z + 0.125 > z0 && e.z - 0.125 < z1) {
                continue;
            }
            let Some(st) = state_mut(&mut srv.mobs.list[k]) else { break };
            match add_item(&mut st.inv, item.clone()) {
                None => e.removed = true,
                Some(left) => {
                    if left.count != item.count {
                        *item = left;
                        changed.push((e.eid, item.clone(), e.x, e.z));
                    }
                }
            }
        }
        // 남은 수가 바뀐 아이템: S1C 10 (uz.a(zx) setEntityItemStack → 데이터 감시)
        for (eid, item, x, z) in changed {
            let mut o = crate::proto::Out::id(0x1C);
            o.varint(eid).u8((5 << 5) | 10).slot(Some(&item)).u8(0x7F);
            super::broadcast_near(srv, x, z, &o);
        }
    }
}

// ───────── 작업 ─────────

#[derive(Clone, Debug)]
pub enum VTask {
    /// rk: 짝 (마을 번호·짝 eid·남은 틱)
    Mate { timer: i32, partner: Option<i32>, village: Option<u32> },
    /// sj (rg ← ri, 주민 3칸, 0.02): 바라보다 10틱 뒤 먹을거리 던져 주기
    Interact { target: Option<i32>, time: i32, give: i32 },
    /// rf (ro 16칸, 속도): 다 자란 작물 부수기 / 빈 농지에 심기
    Harvest { speed: f64, delay: i32, target: (i32, i32, i32), timeout: i32, max: i32, reached: bool, job: i32, seeds: bool, wants: bool },
    /// rp: 집 밖이면 집 쪽으로
    Restrict { speed: f64, t: DVec3 },
}

impl VTask {
    pub fn mutex(&self) -> u32 {
        match self {
            VTask::Mate { .. } | VTask::Interact { .. } => 3,
            VTask::Harvest { .. } => 5,
            VTask::Restrict { .. } => 1,
        }
    }
}

pub fn harvest(speed: f64) -> Task {
    Task::Villager(VTask::Harvest { speed, delay: 0, target: (0, 0, 0), timeout: 0, max: 0, reached: false, job: -1, seeds: false, wants: false })
}

/// 기본 작업 (wi 생성자 중 우리가 옮긴 것)
pub fn base_tasks(t: &mut ai::TaskList) {
    use super::more::MoreTask;
    t.add(1, Task::More(MoreTask::TradeStop));
    t.add(1, Task::More(MoreTask::WatchTrader { inner: Box::new(Task::Watch { range: 8.0, chance: 0.02, target: None, time: 0 }) }));
    t.add(2, Task::More(MoreTask::MoveIndoors { door: None, last: None }));
    t.add(3, Task::More(MoreTask::RestrictDoor { village: 0, door: None }));
    t.add(4, Task::More(MoreTask::OpenDoor { close: true, timer: 0, door: (0, 0, 0), passed: false, dx: 0.0, dz: 0.0 }));
    t.add(5, Task::Villager(VTask::Restrict { speed: 0.6, t: DVec3::ZERO }));
    t.add(6, Task::Villager(VTask::Mate { timer: 0, partner: None, village: None }));
    t.add(7, Task::More(super::more::MoreTask::TakeRose { golem: None, at: 0, going: false }));
    t.add(9, Task::Villager(VTask::Interact { target: None, time: 0, give: 0 }));
}

/// wi.cv: 아기면 rw(8, 0.32), 어른 농부면 rf(6, 0.6). onInitialSpawn·NBT 읽기 때 한 번
pub fn additional_tasks(m: &mut Mob) {
    let child = age(m) < 0;
    let farmer = profession(m) == 0;
    let Some(st) = state_mut(m) else { return };
    if st.tasks_added {
        return;
    }
    st.tasks_added = true;
    if child {
        m.tasks.add(8, Task::More(super::more::MoreTask::Play { speed: 0.32, friend: None, timer: 0 }));
    } else if farmer {
        m.tasks.add(6, harvest(0.6));
    }
}

/// wi.n onGrowingAdult: 농부면 rf(8, 0.6) 를 더 붙인다
pub fn grown_up(m: &mut Mob) {
    if profession(m) == 0 {
        m.tasks.add(8, harvest(0.6));
    }
}

fn mate_ok(v: &VView) -> bool {
    // rk.f: 짝짓기 철 && 주민 수 < (문 수 × 0.35)
    v.season && v.pop < (v.doors as f64 * 0.35) as i32
}

/// adm.a(Class, aabb, pk) findNearestEntityWithinAABB — 주민
fn nearest_villager(m: &Mob, c: &Ctx, gx: f64, gy: f64, gz: f64) -> Option<i32> {
    let bb = m.b.bb;
    let (x0, y0, z0, x1, y1, z1) = (bb.min.x - gx, bb.min.y - gy, bb.min.z - gz, bb.max.x + gx, bb.max.y + gy, bb.max.z + gz);
    let mut best: Option<(i32, f64)> = None;
    for e in c.ents.iter() {
        if e.eid == m.eid || e.kind != Some(Kind::Villager) || !e.alive {
            continue;
        }
        if !(e.bb.max.x > x0 && e.bb.min.x < x1 && e.bb.max.y > y0 && e.bb.min.y < y1 && e.bb.max.z > z0 && e.bb.min.z < z1) {
            continue;
        }
        let d = m.dist_sq_ent(e);
        if best.is_none_or(|(_, b)| d < b) {
            best = Some((e.eid, d));
        }
    }
    best.map(|b| b.0)
}

fn block_pos(m: &Mob) -> (i32, i32, i32) {
    (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32)
}

/// py.e(cj) isWithinHomeDistance
pub fn within_home(m: &Mob, p: (i32, i32, i32)) -> bool {
    match m.home {
        None => true,
        Some((h, r)) => {
            let (dx, dy, dz) = ((h.0 - p.0) as f64, (h.1 - p.1) as f64, (h.2 - p.2) as f64);
            dx * dx + dy * dy + dz * dz < (r * r) as f64
        }
    }
}

fn crop(id: u16) -> bool {
    matches!(id, 59 | 141 | 142)
}

/// rf.a(adm, cj) shouldMoveTo: 농지 위가 다 자란 작물(부수기) 또는 공기(심기)
fn harvest_spot(c: &Ctx, p: (i32, i32, i32), job: &mut i32, seeds: bool, wants: bool) -> bool {
    if c.block(p.0, p.1, p.2) >> 4 != 60 {
        return false;
    }
    let up = c.block(p.0, p.1 + 1, p.2);
    if crop(up >> 4) && up & 7 == 7 && wants && (*job == 0 || *job < 0) {
        *job = 0;
        return true;
    }
    if up >> 4 == 0 && seeds && (*job == 1 || *job < 0) {
        *job = 1;
        return true;
    }
    false
}

pub fn should(t: &mut VTask, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) -> bool {
    match t {
        VTask::Mate { partner, village, .. } => {
            if age(m) != 0 || m.rng.next_int_n(500) != 0 {
                return false;
            }
            let Some(v) = nearest_view(block_pos(m), 0) else { return false };
            *village = Some(v.id);
            if !(mate_ok(&v) && make_willing(m, fx)) {
                return false;
            }
            let Some(p) = nearest_villager(m, c, 8.0, 3.0, 8.0) else { return false };
            *partner = Some(p);
            let Some(pi) = info(p) else { return false };
            if pi.age != 0 || !pi.would_will {
                return false;
            }
            if !pi.willing {
                // 짝의 n(true) — 짝이 먹고 Willing 이 되는 것은 틱 끝에
                fx.push(Fx::VillagerWilling { eid: p });
            }
            true
        }
        VTask::Interact { target, .. } => {
            if m.rng.next_float() >= 0.02 {
                return false;
            }
            if m.attack_target.is_some() {
                *target = m.attack_target;
            }
            *target = nearest_villager(m, c, 3.0, 3.0, 3.0);
            target.is_some()
        }
        VTask::Harvest { speed: _, delay, target, job, seeds, wants, .. } => {
            if *delay <= 0 {
                if !c.griefing {
                    return false;
                }
                *job = -1;
                *seeds = has_seeds(m);
                *wants = self::wants(m);
            }
            // ro.a
            if *delay > 0 {
                *delay -= 1;
                return false;
            }
            *delay = 200 + m.rng.next_int_n(200);
            // ro.g: 16칸, 높이 0·1·−1 (발 아래 기준)
            let base = block_pos(m);
            let mut dy = 0;
            while dy <= 1 {
                for k in 0..16 {
                    let mut dx = 0;
                    while dx <= k {
                        let mut dz = if dx < k && dx > -k { k } else { 0 };
                        while dz <= k {
                            let p = (base.0 + dx, base.1 + dy - 1, base.2 + dz);
                            if within_home(m, p) && harvest_spot(c, p, job, *seeds, *wants) {
                                *target = p;
                                return true;
                            }
                            dz = if dz > 0 { -dz } else { 1 - dz };
                        }
                        dx = if dx > 0 { -dx } else { 1 - dx };
                    }
                }
                dy = if dy > 0 { -dy } else { 1 - dy };
            }
            false
        }
        VTask::Restrict { t, .. } => {
            let Some((h, _)) = m.home else { return false };
            if within_home(m, block_pos(m)) {
                return false;
            }
            let toward = DVec3::new(h.0 as f64 - m.b.pos.x, h.1 as f64 - m.b.pos.y, h.2 as f64 - m.b.pos.z);
            match ai::random_target(m, c, 16, 7, Some(toward)) {
                Some(v) => {
                    *t = v;
                    true
                }
                None => false,
            }
        }
    }
}

pub fn cont(t: &mut VTask, m: &mut Mob, c: &Ctx) -> bool {
    match t {
        VTask::Mate { timer, village, .. } => *timer >= 0 && village.and_then(view).is_some_and(|v| mate_ok(&v)) && age(m) == 0 && willing(m),
        VTask::Interact { target, time, .. } => {
            let Some(e) = target.and_then(|t| c.ent(t)) else { return false };
            e.alive && m.dist_sq_ent(e) <= 9.0 && *time > 0
        }
        VTask::Harvest { target, timeout, max, job, seeds, wants, .. } => {
            *job >= 0 && *timeout >= -*max && *timeout <= 1200 && harvest_spot(c, *target, job, *seeds, *wants)
        }
        VTask::Restrict { .. } => !m.nav.no_path(),
    }
}

pub fn start(t: &mut VTask, m: &mut Mob, c: &Ctx) {
    match t {
        VTask::Mate { timer, .. } => {
            *timer = 300;
            if let Some(st) = state_mut(m) {
                st.mating = true;
            }
        }
        VTask::Interact { target, time, give } => {
            *time = 40 + m.rng.next_int_n(40);
            // sj.c: 내가 남고 상대가 모자라면 10틱 뒤 던진다
            let other_wants = target.and_then(info).is_some_and(|i| i.wants);
            *give = if surplus(m) && other_wants { 10 } else { 0 };
        }
        VTask::Harvest { speed, target, timeout, max, .. } => {
            m.move_to(c, target.0 as f64 + 0.5, (target.1 + 1) as f64, target.2 as f64 + 0.5, *speed);
            *timeout = 0;
            let r = m.rng.next_int_n(1200) + 1200;
            *max = m.rng.next_int_n(r) + 1200;
        }
        VTask::Restrict { speed, t } => {
            let v = *t;
            m.move_to(c, v.x, v.y, v.z, *speed);
        }
    }
}

pub fn reset(t: &mut VTask, m: &mut Mob) {
    match t {
        VTask::Mate { partner, village, .. } => {
            *partner = None;
            *village = None;
            if let Some(st) = state_mut(m) {
                st.mating = false;
            }
        }
        VTask::Interact { target, .. } => *target = None,
        VTask::Harvest { .. } | VTask::Restrict { .. } => {}
    }
}

pub fn update(t: &mut VTask, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match t {
        VTask::Mate { timer, partner, .. } => {
            *timer -= 1;
            let Some(p) = partner.and_then(|p| c.ent(p)).cloned() else { return };
            m.look_at(&p, 10.0, 30.0);
            if m.dist_sq_ent(&p) > 2.25 {
                m.move_to_ent(c, &p, 0.25);
            } else if *timer == 0 && info(p.eid).is_some_and(|i| i.mating) {
                fx.push(Fx::VillagerBirth { parent: m.eid, partner: p.eid });
            }
            if m.rng.next_int_n(35) == 0 {
                fx.push(Fx::Status { eid: m.eid, status: 12 });
            }
        }
        VTask::Interact { target, time, give } => {
            if let Some(e) = target.and_then(|t| c.ent(t)).cloned() {
                let fs = m.face_speed();
                m.look_at_pos(e.pos.x, e.pos.y + e.eye, e.pos.z, 10.0, fs);
            }
            *time -= 1;
            if *give > 0 {
                *give -= 1;
                if *give == 0 {
                    throw_food(m, fx);
                }
            }
        }
        VTask::Harvest { speed, delay, target, timeout, reached, job, .. } => {
            // ro.e
            let (cx, cy, cz) = (target.0 as f64 + 0.5, (target.1 + 1) as f64 + 0.5, target.2 as f64 + 0.5);
            let d = (m.b.pos.x - cx).powi(2) + (m.b.pos.y - cy).powi(2) + (m.b.pos.z - cz).powi(2);
            if d > 1.0 {
                *reached = false;
                *timeout += 1;
                if *timeout % 40 == 0 {
                    m.move_to(c, target.0 as f64 + 0.5, (target.1 + 1) as f64, target.2 as f64 + 0.5, *speed);
                }
            } else {
                *reached = true;
                *timeout -= 1;
            }
            // rf.e
            let fs = m.face_speed();
            m.look_at_pos(target.0 as f64 + 0.5, (target.1 + 1) as f64, target.2 as f64 + 0.5, 10.0, fs);
            if *reached {
                let up = (target.0, target.1 + 1, target.2);
                let s = c.block(up.0, up.1, up.2);
                if *job == 0 && crop(s >> 4) && s & 7 == 7 {
                    fx.push(Fx::DestroyBlock { x: up.0, y: up.1, z: up.2 });
                } else if *job == 1 && s >> 4 == 0 {
                    plant(m, up, fx);
                }
                *job = -1;
                *delay = 10;
            }
        }
        VTask::Restrict { .. } => {}
    }
}

/// rf.e 심기: 인벤토리에서 처음 나오는 씨앗→밀(59)·당근→141·감자→142 하나
fn plant(m: &mut Mob, p: (i32, i32, i32), fx: &mut Vec<Fx>) {
    let Some(st) = state_mut(m) else { return };
    for slot in st.inv.iter_mut() {
        let Some(it) = slot else { continue };
        let block = match it.id {
            SEEDS => 59,
            CARROT => 141,
            POTATO => 142,
            _ => continue,
        };
        fx.push(Fx::SetBlock { x: p.0, y: p.1, z: p.2, state: block << 4, effect: false });
        it.count -= 1;
        if it.count <= 0 {
            *slot = None;
        }
        return;
    }
}

/// sj.e: 빵·당근·감자 4개 이상이면 절반, 밀 6개 이상이면 (n/2/3×3) 개를 빵(÷3)으로 — 눈 높이 −0.3 에서 머리 방향 0.3
fn throw_food(m: &mut Mob, fx: &mut Vec<Fx>) {
    let (x, y, z) = (m.b.pos.x, m.b.pos.y - 0.3f32 as f64 + m.eye_height() as f64, m.b.pos.z);
    let (yaw, pitch) = (m.head_yaw, m.pitch);
    let Some(st) = state_mut(m) else { return };
    for slot in st.inv.iter_mut() {
        let mut out = None;
        if let Some(it) = slot {
            if matches!(it.id, BREAD | CARROT | POTATO) && it.count > 3 {
                let n = it.count / 2;
                it.count -= n;
                out = Some(Item::new(it.id, n, it.damage));
            } else if it.id == WHEAT && it.count > 5 {
                let n = it.count / 2 / 3 * 3;
                it.count -= n;
                out = Some(Item::new(BREAD, n / 3, 0));
            }
            if it.count <= 0 {
                *slot = None;
            }
        }
        if let Some(item) = out {
            let f = 0.3f32;
            let (ys, yc) = (mc_sin(yaw / 180.0 * std::f32::consts::PI), mc_cos(yaw / 180.0 * std::f32::consts::PI));
            let (ps, pc) = (mc_sin(pitch / 180.0 * std::f32::consts::PI), mc_cos(pitch / 180.0 * std::f32::consts::PI));
            let vx = -ys * pc * f;
            let vz = yc * pc * f;
            let vy = -ps * f + 0.1;
            fx.push(Fx::Throw { x, y, z, item, v: (vx as f64, vy as f64, vz as f64) });
            break;
        }
    }
}

/// rk.g giveBirth: 아기 주민(onInitialSpawn, 나이 −24000), 부모 둘 다 6000·Willing 끝, 상태 12
pub fn birth(srv: &mut Server, parent: i32, partner: i32) {
    let Some(pi) = srv.mobs.list.iter().position(|m| m.eid == parent && m.alive()) else { return };
    let pos = srv.mobs.list[pi].b.pos;
    for eid in [partner, parent] {
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
            set_age(m, 6000);
            set_willing(m, false);
        }
    }
    let seed = srv.mobs.rng().next_long();
    let mut child = Mob::new(Kind::Villager, pos.x, pos.y, pos.z, seed);
    // wi.b(ph) createChild: new wi → onInitialSpawn (그때는 아직 어른이라 농부면 rf 가 붙는다)
    super::spawn::on_initial_spawn(srv, &mut child);
    set_age(&mut child, -24000);
    child.place(pos.x, pos.y, pos.z, 0.0, 0.0);
    let eid = super::add(srv, child);
    let mut o = crate::proto::Out::id(0x1A);
    o.i32(eid).i8(12);
    super::broadcast_near(srv, pos.x, pos.z, &o);
}

/// ph.b(int) setGrowingAge (주민)
pub fn set_age(m: &mut Mob, a: i32) {
    if let Extra::More(super::more::MoreExtra::Villager { age, .. }) = &mut m.x {
        *age = a;
    }
    m.refresh_size();
    m.meta_dirty = true;
}

/// ph.m 나이 (주민): 음수면 +1 (0 이 되면 onGrowingAdult), 양수면 −1
pub fn tick_age(m: &mut Mob) {
    let Extra::More(super::more::MoreExtra::Villager { age, .. }) = &mut m.x else { return };
    let before = *age;
    if *age < 0 {
        *age += 1;
    } else if *age > 0 {
        *age -= 1;
    }
    let now = *age;
    if (before < 0) != (now < 0) {
        m.refresh_size();
        m.meta_dirty = true;
    }
    if before < 0 && now == 0 {
        grown_up(m);
    }
}

/// 마을 일 (wi.b(pr) setRevengeTarget / wi.a(ow) onDeath) — 틱 끝에 서버에서
#[derive(Clone, Copy, Debug)]
pub enum VEvent {
    /// 맞음: 때린 쪽, 아기인지, 살아 있는지
    Hurt { by: i32, child: bool, alive: bool },
    /// 죽음: 원인 엔티티 (ow.j)
    Died { by: Option<i32> },
}

pub fn village_event(srv: &mut Server, eid: i32, ev: VEvent) {
    let Some(m) = srv.mobs.list.iter().find(|m| m.eid == eid) else { return };
    let Some(id) = state(m).and_then(|s| s.village) else { return };
    let pos = m.b.pos;
    let player_name = |srv: &Server, e: i32| srv.players.iter().find(|p| p.eid == e).map(|p| p.name.clone());
    match ev {
        VEvent::Hurt { by, child, alive } => {
            let name = player_name(srv, by);
            let Some(v) = crate::village::get(srv).get_mut(id) else { return };
            v.add_aggressor(by);
            if let Some(n) = name {
                v.add_reputation(&n, if child { -3 } else { -1 });
                if alive {
                    let mut o = crate::proto::Out::id(0x1A);
                    o.i32(eid).i8(13);
                    super::broadcast_near(srv, pos.x, pos.z, &o);
                }
            }
        }
        VEvent::Died { by } => match by {
            Some(e) => {
                let name = player_name(srv, e);
                let monster = srv.mobs.list.iter().find(|m| m.eid == e).is_some_and(|m| m.kind.is_monster());
                let Some(v) = crate::village::get(srv).get_mut(id) else { return };
                if let Some(n) = name {
                    v.add_reputation(&n, -2);
                } else if monster {
                    v.end_mating_season();
                }
            }
            None => {
                // adm.a(pk, 16) 가장 가까운 플레이어가 있으면 짝짓기 철 끝
                let near = srv.players.iter().any(|p| p.joined && !p.spectator() && (p.x - pos.x).powi(2) + (p.y - pos.y).powi(2) + (p.z - pos.z).powi(2) < 256.0);
                if near {
                    if let Some(v) = crate::village::get(srv).get_mut(id) {
                        v.end_mating_season();
                    }
                }
            }
        },
    }
}

/// wi.a(dn)/b(dn): Inventory (Slot 없는 목록)
pub fn read_nbt(t: &crate::nbt::Compound, st: &mut VState) {
    st.inv = vec![None; 8];
    for it in t.list("Inventory").iter().filter_map(|c| c.compound()).filter_map(Item::from_nbt) {
        let _ = add_item(&mut st.inv, it);
    }
}

pub fn write_nbt(t: &mut crate::nbt::Compound, st: &VState) {
    let list = st.inv.iter().flatten().map(|it| crate::nbt::Tag::Compound(it.to_nbt(None))).collect();
    t.set("Inventory", crate::nbt::Tag::List(10, list));
}
