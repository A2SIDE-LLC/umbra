//! AI 작업 (정품 re EntityAITasks 스케줄러 + rd 작업들) 과 도우미 (qp 시선, qq 이동, qo 점프, tc 무작위 자리, ta 시야).
//!
//! 작업 번호·우선순위·mutex 는 각 몹 생성자(we/wa/vn/wc/vo/wb/tt/to/tv/tn/ua)의 `this.i.a(p, new …)` 그대로.

use super::blocks::{floor, table, Kind as BKind};
use super::path::{self, Walker};
use super::phys::{wrap180, Aabb, DVec3};
use super::{dist_sq, Ctx, Ent, Extra, Fx, Kind, Mob};

// ───────── 작업 ─────────

#[derive(Clone, Debug)]
pub enum Task {
    /// ra EntityAISwimming
    Swim,
    /// rv EntityAIPanic
    Panic { speed: f64, t: DVec3 },
    /// qv EntityAIMate
    Mate { speed: f64, partner: Option<i32>, delay: i32 },
    /// sh EntityAITempt (겁먹기 없음 — 우리 몹은 모두 false)
    Tempt { speed: f64, item: i16, player: Option<i32>, delay: i32, running: bool, saved_avoid: bool },
    /// rc EntityAIFollowParent
    FollowParent { speed: f64, parent: Option<i32>, delay: i32 },
    /// qy EntityAIEatGrass
    EatGrass { timer: i32 },
    /// rz EntityAIWander
    Wander { speed: f64, chance: i32, t: DVec3, must: bool },
    /// ri EntityAIWatchClosest (플레이어만)
    Watch { range: f32, chance: f32, target: Option<i32>, time: i32 },
    /// ry EntityAILookIdle
    LookIdle { dx: f64, dz: f64, time: i32 },
    /// rl EntityAIAttackOnCollide (only: 생성자의 Class g — isAssignableFrom 으로 대상 종류 제한, None 이면 아무나)
    /// ---- rest165 ---- 1.16 월드면 awf MeleeAttackGoal (+ axm ZombieAttackGoal): checked = awf.k 마지막 canUse 시각(20 틱 간격), ticks = axm.c
    Melee { speed: f64, long_memory: bool, only: Option<fn(&Ent) -> bool>, delay: i32, cooldown: i32, last: DVec3, spider: bool, checked: i64, ticks: i32 },
    /// rh EntityAILeapAtTarget
    Leap { vy: f32, target: Option<i32> },
    /// sf EntityAICreeperSwell
    CreeperSwell { target: Option<i32> },
    /// sc EntityAIRestrictSun
    RestrictSun,
    /// qz EntityAIFleeSun
    FleeSun { speed: f64, t: DVec3 },
    /// sa EntityAIArrowAttack (스켈레톤: 1.0, 20, 60, 15)
    Arrow { speed: f64, min: i32, max: i32, range: f32, target: Option<i32>, timer: i32, seen: i32 },
    /// wb.b/a/e/c 슬라임 뜨기·공격·방향·뛰기
    SlimeFloat,
    SlimeAttack { timer: i32 },
    SlimeFaceRandom { yaw: f32, timer: i32 },
    SlimeHop,
    // ── 대상 고르기 (st EntityAITarget 계열) ──
    /// sm EntityAIHurtByTarget
    HurtBy { call_help: bool, seq: i32, t: TargetBase },
    /// sp EntityAINearestAttackableTarget (플레이어). spider = wc.c (밝으면 안 함). sheep = 늑대 sq (길들지 않은 늑대가 양·토끼 — ua 술어 tv || tu)
    Nearest { chance: i32, check_sight: bool, spider: bool, sheep: bool, filter: Option<fn(&Ent) -> bool>, found: Option<i32>, t: TargetBase },
    /// so EntityAIFindEntityNearestPlayer (슬라임). golem = sn EntityAIFindEntityNearest(ty) — 술어·유지 조건이 so 와 같은 꼴
    /// (따라가는 거리, 웅크리면 ×0.8, st.a(…, false, true)), 대상만 철 골렘
    NearestPlayer { found: Option<i32>, golem: bool },
    /// rs-arrow 레인 새 몹 작업 (more.rs)
    More(super::more::MoreTask),
    Nether(super::nether::NTask),
    /// 주민 번식·먹을거리·집 (villager.rs)
    Villager(super::villager::VTask),
    /// ---- isrv12b ---- 1.12.2 몹 작업 (m12.rs)
    M12(super::m12::M12Task),
    /// ---- mob1165 ---- 1.16.5 몹 작업 (m16.rs)
    M16(super::m16::T16),
}

/// st 공통 상태: 보이지 않은 틱 (60 넘으면 포기)
#[derive(Clone, Debug, Default)]
pub struct TargetBase {
    pub check_sight: bool,
    pub unseen: i32,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub pri: i32,
    pub task: Task,
}

#[derive(Clone, Debug, Default)]
pub struct TaskList {
    pub entries: Vec<Entry>,
    /// 실행 중 (시작한 순서)
    pub exec: Vec<usize>,
    count: u32,
}

impl TaskList {
    pub fn add(&mut self, pri: i32, task: Task) {
        self.entries.push(Entry { pri, task });
    }
    /// re.a(rd) removeTask: 지우고 실행 중이면 reset 없이 뺀다 (정품은 reset 을 부르지만 우리 쓰임새(전투 작업 바꾸기)에선 차이 없음)
    pub fn remove_where(&mut self, f: impl Fn(&Task) -> bool) {
        let mut map = Vec::with_capacity(self.entries.len());
        let mut kept = Vec::new();
        for (i, e) in std::mem::take(&mut self.entries).into_iter().enumerate() {
            if f(&e.task) {
                map.push(None);
            } else {
                map.push(Some(kept.len()));
                kept.push(e);
            }
            let _ = i;
        }
        self.entries = kept;
        self.exec = self.exec.iter().filter_map(|&i| map[i]).collect();
    }
    pub fn running(&self, f: impl Fn(&Task) -> bool) -> bool {
        self.exec.iter().any(|&i| f(&self.entries[i].task))
    }
}

impl Task {
    /// rd.j getMutexBits
    pub(crate) fn mutex(&self) -> u32 {
        match self {
            Task::Swim => 4,
            Task::Panic { .. } | Task::Wander { .. } | Task::CreeperSwell { .. } | Task::FleeSun { .. } => 1,
            Task::Mate { .. } | Task::Tempt { .. } | Task::LookIdle { .. } | Task::Melee { .. } | Task::Arrow { .. } => 3,
            Task::FollowParent { .. } | Task::RestrictSun => 0,
            Task::EatGrass { .. } => 7,
            Task::Watch { .. } => 2,
            Task::Leap { .. } => 5,
            Task::SlimeFloat | Task::SlimeHop => 5,
            Task::SlimeAttack { .. } | Task::SlimeFaceRandom { .. } => 2,
            Task::HurtBy { .. } | Task::Nearest { .. } => 1,
            Task::NearestPlayer { .. } => 0,
            Task::More(t) => t.mutex(),
            Task::Nether(t) => t.mutex(),
            Task::Villager(t) => t.mutex(),
            Task::M12(t) => t.mutex(),
            Task::M16(t) => t.mutex(),
        }
    }
}

/// re.a() onUpdateTasks
pub fn run(list: &mut TaskList, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    // ---- ai165 / rest165 ---- 1.16 GoalSelector(avw.b)는 틱마다 모든 목표를 본다 (1.8 EntityAITasks 의 tickRate 3 이 없음).
    // aqn.dP serverAiStep 이 targetSelector·goalSelector 둘 다 매 틱 b() — 1.16 월드면 옛 종류(좀비·소 …)도 같다.
    // 1.7.10·1.8.9·1.12.2 월드는 그대로 3 틱마다.
    let full = list.count % 3 == 0 || crate::flat::on();
    list.count = list.count.wrapping_add(1);
    if full {
        for i in 0..list.entries.len() {
            let running = list.exec.contains(&i);
            if running {
                if can_use(list, i) && cont(&mut list.entries[i].task, m, c) {
                    continue;
                }
                reset(&mut list.entries[i].task, m, c, fx);
                list.exec.retain(|&x| x != i);
            }
            if can_use(list, i) && should(&mut list.entries[i].task, m, c, fx) {
                start(&mut list.entries[i].task, m, c, fx);
                list.exec.push(i);
            }
        }
    } else {
        let mut k = 0;
        while k < list.exec.len() {
            let i = list.exec[k];
            if !cont(&mut list.entries[i].task, m, c) {
                reset(&mut list.entries[i].task, m, c, fx);
                list.exec.remove(k);
            } else {
                k += 1;
            }
        }
    }
    let exec = list.exec.clone();
    for i in exec {
        update(&mut list.entries[i].task, m, c, fx);
    }
}

/// re.b canUse: 우선순위가 같거나 높은(숫자 작은) 실행 중 작업과 mutex 가 겹치면 못 씀, 낮은 것은 끼어들 수 있음
fn can_use(list: &TaskList, i: usize) -> bool {
    let me = &list.entries[i];
    for (k, o) in list.entries.iter().enumerate() {
        if k == i || !list.exec.contains(&k) {
            continue;
        }
        if me.pri >= o.pri {
            if me.task.mutex() & o.task.mutex() != 0 {
                return false;
            }
        } else if !interruptible(&o.task) {
            return false;
        }
    }
    true
}

fn interruptible(_t: &Task) -> bool {
    // rd.i isInterruptible: 우리 작업은 모두 true (정품: 문 부수기·레이저만 false)
    true
}

// ───────── 몹 쪽 도우미 ─────────

impl Mob {
    pub fn walker(&self, c: &Ctx) -> Walker {
        Walker {
            pos: self.b.pos,
            bb: self.b.bb,
            width: self.b.width,
            height: self.b.height,
            in_water: self.b.in_water,
            in_lava: self.b.in_lava(c.w),
            on_ground: self.b.on_ground,
            max_fall: self.max_fall(c.difficulty),
        }
    }
    /// pk.aE getMaxFallHeight: 대상 없으면 3, 있으면 (체력 - 최대×0.33) - (3-난이도)×4 (0 아래면 0) + 3. 크리퍼(vn.aE)는 3 + (체력-1)
    fn max_fall(&self, difficulty: u8) -> i32 {
        if self.attack_target.is_none() {
            return 3;
        }
        if self.kind == Kind::Creeper {
            return 3 + (self.health - 1.0) as i32;
        }
        let mut i = (self.health - self.max_health() * 0.33) as i32;
        i -= (3 - difficulty as i32) * 4;
        i.max(0) + 3
    }
    /// sw.b canNavigate 를 지나야 길을 만든다
    fn can_path(&self, c: &Ctx) -> bool {
        // ---- ai165 ---- 1.16 드라운드 땅 길찾기 ayi(ayj.a canUpdatePath): 땅 위거나 액체 속 (canFloat 안 봄 — 드라운드는 FloatGoal 이 없어 물속에서도 길을 만든다)
        if self.kind == Kind::M16(super::m16::N16::Drowned) && (self.b.in_water || self.b.in_lava(c.w)) {
            return true;
        }
        self.b.on_ground || self.nav.flags.can_swim && (self.b.in_water || self.b.in_lava(c.w))
    }
    /// sw.a(double,double,double,double) tryMoveToXYZ
    pub fn move_to(&mut self, c: &Ctx, x: f64, y: f64, z: f64, speed: f64) -> bool {
        // ---- ai165 ---- 1.16 물 몹: ayj.a(x, y, z, 속도) → swimnav
        if let Some(sp) = super::m16::water_spec(self, c) {
            return super::swimnav::move_to(self, c, sp, x, y, z, speed);
        }
        if !self.can_path(c) {
            self.nav.path = None;
            return false;
        }
        let (bx, by, bz) = (floor(x), y as i32, floor(z));
        let range = self.attrs.follow as f32;
        let p = path::find(c.w, self.walker(c), self.nav.flags, bx as f64 + 0.5, by as f64 + 0.5, bz as f64 + 0.5, range);
        let walker = self.walker(c);
        let sky = |x: i32, y: i32, z: i32| c.can_see_sky(x, y, z);
        self.nav.set_path(c.w, &walker, &sky, p, speed)
    }
    /// sw.a(cj) getPathToPos (칸 가운데)
    pub fn path_to_pos(&mut self, c: &Ctx, p: (i32, i32, i32)) -> Option<path::Path> {
        // ---- ai165 ---- ayj.a(fx, 0)
        if let Some(sp) = super::m16::water_spec(self, c) {
            return super::swimnav::create_path(self, c, sp, p, 0);
        }
        if !self.can_path(c) {
            return None;
        }
        path::find(c.w, self.walker(c), self.nav.flags, p.0 as f64 + 0.5, p.1 as f64 + 0.5, p.2 as f64 + 0.5, self.attrs.follow as f32)
    }
    /// sw.a(asx, double) setPath
    pub fn set_path(&mut self, c: &Ctx, p: Option<path::Path>, speed: f64) -> bool {
        // ---- ai165 ---- ayj.a(cxd, 속도)
        if super::m16::water_spec(self, c).is_some() {
            return super::swimnav::move_path(self, p, speed);
        }
        let walker = self.walker(c);
        let sky = |x: i32, y: i32, z: i32| c.can_see_sky(x, y, z);
        self.nav.set_path(c.w, &walker, &sky, p, speed)
    }
    /// sw.a(pk) getPathToEntityLiving
    pub fn path_to(&mut self, c: &Ctx, t: &Ent) -> Option<path::Path> {
        // ---- ai165 ---- ayj.a(aqa, 0) createPath(대상.blockPosition, 0) (MeleeAttackGoal)
        if let Some(sp) = super::m16::water_spec(self, c) {
            return super::swimnav::create_path(self, c, sp, (floor(t.pos.x), floor(t.pos.y), floor(t.pos.z)), 0);
        }
        if !self.can_path(c) {
            return None;
        }
        path::find(c.w, self.walker(c), self.nav.flags, t.pos.x, t.bb.min.y, t.pos.z, self.attrs.follow as f32)
    }
    /// sw.a(pk, double) tryMoveToEntityLiving
    pub fn move_to_ent(&mut self, c: &Ctx, t: &Ent, speed: f64) -> bool {
        // ---- ai165 ---- ayj.a(aqa, 속도) = moveTo(createPath(대상, 1), 속도)
        if let Some(sp) = super::m16::water_spec(self, c) {
            let p = super::swimnav::create_path(self, c, sp, (floor(t.pos.x), floor(t.pos.y), floor(t.pos.z)), 1);
            return super::swimnav::move_path(self, p, speed);
        }
        let p = self.path_to(c, t);
        if p.is_none() {
            return false;
        }
        let walker = self.walker(c);
        let sky = |x: i32, y: i32, z: i32| c.can_see_sky(x, y, z);
        self.nav.set_path(c.w, &walker, &sky, p, speed)
    }
    /// qp.a(pk, float, float) setLookPositionWithEntity
    pub fn look_at(&mut self, t: &Ent, dyaw: f32, dpitch: f32) {
        self.look = super::Look { x: t.pos.x, y: t.pos.y + t.eye, z: t.pos.z, dyaw, dpitch, active: true };
    }
    pub fn look_at_pos(&mut self, x: f64, y: f64, z: f64, dyaw: f32, dpitch: f32) {
        self.look = super::Look { x, y, z, dyaw, dpitch, active: true };
    }
    /// ps.bQ getVerticalFaceSpeed
    pub fn face_speed(&self) -> f32 {
        if self.kind.slimy() {
            0.0
        } else if matches!(&self.x, Extra::Animal(a) if a.sitting) {
            // ua.bQ: 앉은 늑대 20
            20.0
        } else {
            40.0
        }
    }
    pub fn dist_sq_ent(&self, t: &Ent) -> f64 {
        dist_sq(self.b.pos, t.pos)
    }
    /// ta.a canSee (틱마다 비움) → pr.t(pk): 눈에서 눈으로 블록 광선
    pub fn can_see(&mut self, c: &Ctx, t: &Ent) -> bool {
        if let Some(&(_, v)) = self.seen.iter().find(|(e, _)| *e == t.eid) {
            return v;
        }
        let a = DVec3::new(self.b.pos.x, self.b.pos.y + self.eye_height() as f64, self.b.pos.z);
        let b = DVec3::new(t.pos.x, t.pos.y + t.eye, t.pos.z);
        let v = !ray_blocked(c, a, b);
        self.seen.push((t.eid, v));
        v
    }
    /// py.a(cj) getBlockPathWeight
    pub fn path_weight(&self, c: &Ctx, x: i32, y: i32, z: i32) -> f32 {
        if self.kind.is_monster() {
            0.5 - c.brightness(x, y, z)
        } else if self.kind.animal() {
            if c.block(x, y - 1, z) >> 4 == 2 {
                10.0
            } else {
                c.brightness(x, y, z) - 0.5
            }
        } else {
            0.0
        }
    }
    /// pk.at isBurning
    pub fn burning(&self) -> bool {
        self.fire > 0
    }
    pub fn set_target(&mut self, t: Option<i32>) {
        self.attack_target = t;
    }
}

/// tc.c(py, int, int, aui) findRandomTargetBlock (집이 있으면 집 쪽으로 rand(xz/2) 당기고 집 밖 자리는 버린다)
pub fn random_target(m: &mut Mob, c: &Ctx, xz: i32, y: i32, away: Option<DVec3>) -> Option<DVec3> {
    let mut best = -99999.0f32;
    let mut found = None;
    let home_far = match m.home {
        Some((h, r)) => {
            let (fx, fy, fz) = (floor(m.b.pos.x), floor(m.b.pos.y), floor(m.b.pos.z));
            let d = ((h.0 - fx) as f64).powi(2) + ((h.1 - fy) as f64).powi(2) + ((h.2 - fz) as f64).powi(2) + 4.0;
            let d1 = (r + xz as f32) as f64;
            d < d1 * d1
        }
        None => false,
    };
    for _ in 0..10 {
        let mut dx = m.rng.next_int_n(2 * xz + 1) - xz;
        let dy = m.rng.next_int_n(2 * y + 1) - y;
        let mut dz = m.rng.next_int_n(2 * xz + 1) - xz;
        if let Some(v) = away {
            if (dx as f64) * v.x + (dz as f64) * v.z < 0.0 {
                continue;
            }
        }
        if let Some((h, _)) = m.home {
            if xz > 1 {
                if m.b.pos.x > h.0 as f64 {
                    dx -= m.rng.next_int_n(xz / 2);
                } else {
                    dx += m.rng.next_int_n(xz / 2);
                }
                if m.b.pos.z > h.2 as f64 {
                    dz -= m.rng.next_int_n(xz / 2);
                } else {
                    dz += m.rng.next_int_n(xz / 2);
                }
            }
        }
        let (bx, by, bz) = (dx + floor(m.b.pos.x), dy + floor(m.b.pos.y), dz + floor(m.b.pos.z));
        if home_far && !super::villager::within_home(m, (bx, by, bz)) {
            continue;
        }
        let wgt = m.path_weight(c, bx, by, bz);
        if wgt > best {
            best = wgt;
            found = Some(DVec3::new(bx as f64, by as f64, bz as f64));
        }
    }
    found
}

/// adm.a(aui, aui) rayTraceBlocks 의 간단판: 0.05 칸씩 걸으며 블록 상자(선택 상자는 충돌 상자로 대신, 액체·공기·불 빼고) 안에 들어가면 막힘
pub fn ray_blocked(c: &Ctx, a: DVec3, b: DVec3) -> bool {
    let t = table();
    let (dx, dy, dz) = (b.x - a.x, b.y - a.y, b.z - a.z);
    let len = (dx * dx + dy * dy + dz * dz).sqrt();
    if len < 1e-6 {
        return false;
    }
    let steps = (len / 0.05).ceil() as i32;
    let mut last = (i32::MIN, i32::MIN, i32::MIN);
    let mut boxes = Vec::new();
    for s in 0..=steps {
        let f = s as f64 / steps as f64;
        let (x, y, z) = (a.x + dx * f, a.y + dy * f, a.z + dz * f);
        let cell = (floor(x), floor(y), floor(z));
        if cell != last {
            last = cell;
            let raw = c.block(cell.0, cell.1, cell.2);
            let id = t.id(raw);
            if matches!(id, 0 | 8 | 9 | 10 | 11 | 51) {
                boxes.clear();
                continue;
            }
            boxes.clear();
            let mask = Aabb::new(cell.0 as f64, cell.1 as f64, cell.2 as f64, cell.0 as f64 + 1.0, cell.1 as f64 + 1.0, cell.2 as f64 + 1.0);
            super::blocks::add_boxes(c.w, t, cell.0, cell.1, cell.2, &mask, &mut boxes);
            if boxes.is_empty() && !matches!(t.blocks[id as usize].kind, BKind::Plain) {
                continue;
            }
        }
        let p = Aabb::new(x, y, z, x, y, z);
        if boxes.iter().any(|bb| p.min.x >= bb.min.x && p.min.x <= bb.max.x && p.min.y >= bb.min.y && p.min.y <= bb.max.y && p.min.z >= bb.min.z && p.min.z <= bb.max.z) {
            return true;
        }
    }
    false
}

// ───────── 작업 정의 ─────────

// 정품 작업 생성자의 Class 인수 (isAssignableFrom — 이 종류들은 하위 클래스가 없다)
/// wn EntityPlayer
pub fn is_player(e: &Ent) -> bool {
    e.player
}
/// wi EntityVillager
pub fn is_villager(e: &Ent) -> bool {
    e.kind == Some(Kind::Villager)
}
/// ty EntityIronGolem
pub fn is_golem(e: &Ent) -> bool {
    e.kind == Some(Kind::IronGolem)
}
/// ua EntityWolf
pub fn is_wolf(e: &Ent) -> bool {
    e.kind == Some(Kind::Wolf)
}
/// ts EntityOcelot
pub fn is_ocelot(e: &Ent) -> bool {
    e.kind == Some(Kind::Ocelot)
}

/// 몹 생성자의 작업 목록
pub fn setup_tasks(m: &mut Mob) {
    // rs-arrow 새 몹은 more.rs 가 채운다
    let handled = super::more::setup_tasks(m) || super::nether::setup_tasks(m) || super::wither::setup_tasks(m) || super::m12::setup_tasks(m) || super::m16::setup_tasks(m);
    let t = &mut m.tasks;
    let g = &mut m.targets;
    let wander = |speed: f64| Task::Wander { speed, chance: 120, t: DVec3::ZERO, must: false };
    let watch = |range: f32| Task::Watch { range, chance: 0.02, target: None, time: 0 };
    let idle = || Task::LookIdle { dx: 0.0, dz: 0.0, time: 0 };
    let melee = |speed: f64, long: bool, players_only: bool| Task::Melee { speed, long_memory: long, only: if players_only { Some(is_player) } else { None }, delay: 0, cooldown: 0, last: DVec3::ZERO, spider: false, checked: 0, ticks: 0 };
    let hurt = |call_help: bool| Task::HurtBy { call_help, seq: 0, t: TargetBase { check_sight: false, unseen: 0 } };
    let nearest = |check_sight: bool| Task::Nearest { chance: 10, check_sight, spider: false, sheep: false, filter: None, found: None, t: TargetBase { check_sight, unseen: 0 } };
    let nearest_of = |f: fn(&Ent) -> bool, check_sight: bool| Task::Nearest { chance: 10, check_sight, spider: false, sheep: false, filter: Some(f), found: None, t: TargetBase { check_sight, unseen: 0 } };
    let avoid = |what: fn(&Ent) -> bool, dist: f32, far: f64, near: f64| Task::More(super::more::MoreTask::Avoid { what, dist, far, near, from: None, t: DVec3::ZERO, untamed: false });
    match m.kind {
        _ if handled => {}
        Kind::Zombie if crate::flat::on() => {
            // ---- rest165 ---- 1.16 bej.o: 4 bej.a 거북알 밟기 · 8 awd(플레이어 8) · 8 aws / bej.m: 2 axm(1.0, 짧은 기억) ·
            // 6 awi 마을 지나기(1.0, 밤만) · 7 axk 물 피해 돌기(1.0) — FloatGoal 없음 (물에 가라앉아 드라운드로 바뀜, m16::zombie_water)
            // 대상: 1 axp(부르기, 좀비 피글린 빼고) · 2 플레이어(보임) · 3 주민(안 보여도) · 3 골렘(보임) · 5 땅 위 아기 거북(보임)
            m.nav.flags.break_doors = true;
            t.add(4, Task::M16(super::m16::T16::TrampleEgg(super::turtle::new_trample_egg())));
            t.add(8, watch(8.0));
            t.add(8, idle());
            t.add(2, melee(1.0, false, false));
            t.add(6, Task::More(super::more::MoreTask::VillageWalk { speed: 1.0, night_only: true, visited: Vec::new(), door: None, path: None }));
            t.add(7, wander(1.0));
            g.add(1, hurt(true));
            g.add(2, nearest(true));
            g.add(3, nearest_of(is_villager, false));
            g.add(3, nearest_of(is_golem, true));
            g.add(5, nearest_of(|e| e.kind == Some(Kind::M16(super::m16::N16::Turtle)) && e.child, true));
        }
        Kind::Zombie => {
            // we 생성자: 0 수영(ra), 2 플레이어 근접(rl wn 1.0 짧은 기억), 5 집 쪽(rp 1.0), 7 돌기(rz 1.0), 8 보기(ri wn 8), 8 두리번(ry)
            // we.n(): 4 주민 근접(rl wi 1.0 긴 기억), 4 골렘 근접(rl ty 1.0 긴 기억), 6 마을 지나기(rn 1.0, 밤만 아님)
            // 대상: 1 맞으면(sm, 부르기, vw 제외 — kind 가 같은 것만 부르므로 돼지좀비는 빠진다), 2 플레이어(sp 보임), 2 주민(sp 안 보여도), 2 골렘(sp 보임)
            m.nav.flags.break_doors = true;
            t.add(0, Task::Swim);
            t.add(2, melee(1.0, false, true));
            t.add(5, Task::Villager(super::villager::VTask::Restrict { speed: 1.0, t: DVec3::ZERO }));
            t.add(7, wander(1.0));
            t.add(8, watch(8.0));
            t.add(8, idle());
            t.add(4, Task::Melee { speed: 1.0, long_memory: true, only: Some(is_villager), delay: 0, cooldown: 0, last: DVec3::ZERO, spider: false, checked: 0, ticks: 0 });
            t.add(4, Task::Melee { speed: 1.0, long_memory: true, only: Some(is_golem), delay: 0, cooldown: 0, last: DVec3::ZERO, spider: false, checked: 0, ticks: 0 });
            t.add(6, Task::More(super::more::MoreTask::VillageWalk { speed: 1.0, night_only: false, visited: Vec::new(), door: None, path: None }));
            g.add(1, hurt(true));
            g.add(2, nearest(true));
            g.add(2, nearest_of(is_villager, false));
            g.add(2, nearest_of(is_golem, true));
        }
        Kind::Skeleton => {
            // wa 생성자: 1 수영, 2 해 피하기(sc), 3 해 달아나기(qz 1.0), 3 늑대 피하기(qs ua 6, 1.0, 1.2), 4 돌기 1.0, 6 보기 8, 6 두리번
            // 대상: 1 맞으면, 2 플레이어(보임), 3 골렘(보임). 활/칼 작업 4 번은 combat_task (wa.n setCombatTask) 가 끝에 붙인다
            t.add(1, Task::Swim);
            t.add(2, Task::RestrictSun);
            t.add(3, Task::FleeSun { speed: 1.0, t: DVec3::ZERO });
            t.add(3, avoid(is_wolf, 6.0, 1.0, 1.2));
            // ---- fix12s-mob ---- 1.12 acp.r(): 돌기(yp 물 피하기 1.0) 는 5 번 — 활 작업 4 번이 끼어들 수 있다
            t.add(if super::living::v12() || crate::ver::current().v19() { 5 } else { 4 }, wander(1.0));
            t.add(6, watch(8.0));
            t.add(6, idle());
            g.add(1, hurt(false));
            g.add(2, nearest(true));
            g.add(3, nearest_of(is_golem, true));
        }
        Kind::Creeper => {
            // vn 생성자: 1 수영, 2 부풀기(sf), 3 오셀롯 피하기(qs ts 6, 1.0, 1.2), 4 근접(rl 1.0 짧은 기억, 종류 없음), 5 돌기 0.8, 6 보기 8, 6 두리번
            // 대상: 1 플레이어(보임), 2 맞으면
            t.add(1, Task::Swim);
            t.add(2, Task::CreeperSwell { target: None });
            t.add(3, avoid(is_ocelot, 6.0, 1.0, 1.2));
            t.add(4, melee(1.0, false, false));
            t.add(5, wander(0.8));
            t.add(6, watch(8.0));
            t.add(6, idle());
            g.add(1, nearest(true));
            g.add(2, hurt(false));
        }
        Kind::Spider => {
            // wc 생성자: 1 수영, 3 도약 0.4, 4 wc.a(wn), 4 wc.a(ty) (rl 1.0 긴 기억 + 밝으면 1/100 포기, 닿는 거리 4+폭), 5 돌기 0.8, 6 보기 8, 6 두리번
            // 대상: 1 맞으면, 2 wc.c(wn), 3 wc.c(ty) (sp 보임 + 밝으면 안 함)
            spider_tasks(t, g);
        }
        Kind::Enderman => {
            // vo: 0 수영, 2 근접, 7 돌기, 8 보기, 8 두리번, 10 블록 내려놓기(vo.a), 11 집기(vo.c)
            // 대상: 1 맞으면, 2 쳐다본 플레이어(vo.b), 3 플레이어가 낳은 엔더진드기 (sp(vp, 10, true, false, vp.n()))
            t.add(0, Task::Swim);
            t.add(2, melee(1.0, false, false));
            t.add(7, wander(1.0));
            t.add(8, watch(8.0));
            t.add(8, idle());
            t.add(10, Task::More(super::more::MoreTask::EndermanPlace));
            t.add(11, Task::More(super::more::MoreTask::EndermanTake));
            g.add(1, hurt(false));
            g.add(2, Task::More(super::enderman::stare_task()));
            g.add(3, nearest_of(|e| e.kind == Some(Kind::Endermite) && e.player_spawned, true));
        }
        Kind::Slime | Kind::LavaSlime => {
            t.add(1, Task::SlimeFloat);
            t.add(2, Task::SlimeAttack { timer: 0 });
            t.add(3, Task::SlimeFaceRandom { yaw: 0.0, timer: 0 });
            t.add(5, Task::SlimeHop);
            // wb 생성자 대상: 1 so(가장 가까운 플레이어), 3 sn(ty 가장 가까운 골렘)
            g.add(1, Task::NearestPlayer { found: None, golem: false });
            g.add(3, Task::NearestPlayer { found: None, golem: true });
            m.nav.flags.can_swim = true;
        }
        Kind::Pig | Kind::Cow | Kind::Sheep | Kind::Chicken => {
            let (panic, tempt_speed, tempt_item, follow) = match m.kind {
                Kind::Pig => (1.25, 1.2, 391, 1.1),
                Kind::Cow => (2.0, 1.25, 296, 1.25),
                Kind::Sheep => (1.25, 1.1, 296, 1.1),
                _ => (1.4, 1.0, 295, 1.1),
            };
            t.add(0, Task::Swim);
            t.add(1, Task::Panic { speed: panic, t: DVec3::ZERO });
            let mate_pri = if m.kind == Kind::Pig { 3 } else { 2 };
            t.add(mate_pri, Task::Mate { speed: 1.0, partner: None, delay: 0 });
            t.add(mate_pri + 1, Task::Tempt { speed: tempt_speed, item: tempt_item, player: None, delay: 0, running: false, saved_avoid: false });
            if m.kind == Kind::Pig {
                // tt: 2 qw EntityAIControlledByPlayer(0.3F)
                t.add(2, Task::More(super::more::MoreTask::PigControl(Default::default())));
            }
            if m.kind == Kind::Pig {
                // 당근 낚싯대에도 끌린다 (tt: 4 번 두 개)
                t.add(4, Task::Tempt { speed: 1.2, item: 398, player: None, delay: 0, running: false, saved_avoid: false });
            }
            t.add(mate_pri + 2, Task::FollowParent { speed: follow, parent: None, delay: 0 });
            let mut next = mate_pri + 3;
            if m.kind == Kind::Sheep {
                t.add(5, Task::EatGrass { timer: 0 });
                next = 6;
            }
            t.add(next, wander(1.0));
            t.add(next + 1, watch(6.0));
            t.add(next + 2, idle());
            if matches!(m.kind, Kind::Sheep) {
                m.nav.flags.avoid_water = true;
            }
            if m.kind == Kind::Cow {
                m.nav.flags.avoid_water = true;
            }
        }
        // ua: more::wolf_tasks (앉기·주인 따라가기·구걸·주인 지키기 포함)
        Kind::Wolf => {}
        _ => {}
    }
    // sv: 문 들어가기 (ps.b(adm) → sv.a() 의 ata.a(true))
    m.nav.flags.enter_doors = true;
    if t.entries.iter().any(|e| matches!(e.task, Task::Swim)) {
        m.nav.flags.can_swim = true;
    }
}

/// wc 생성자 (거미, 동굴 거미 vm 도 같다)
pub fn spider_tasks(t: &mut TaskList, g: &mut TaskList) {
    let sp_melee = |f: fn(&Ent) -> bool| Task::Melee { speed: 1.0, long_memory: true, only: Some(f), delay: 0, cooldown: 0, last: DVec3::ZERO, spider: true, checked: 0, ticks: 0 };
    let sp_nearest = |f: fn(&Ent) -> bool| Task::Nearest { chance: 10, check_sight: true, spider: true, sheep: false, filter: Some(f), found: None, t: TargetBase { check_sight: true, unseen: 0 } };
    t.add(1, Task::Swim);
    t.add(3, Task::Leap { vy: 0.4, target: None });
    t.add(4, sp_melee(is_player));
    t.add(4, sp_melee(is_golem));
    t.add(5, Task::Wander { speed: 0.8, chance: 120, t: DVec3::ZERO, must: false });
    t.add(6, Task::Watch { range: 8.0, chance: 0.02, target: None, time: 0 });
    t.add(6, Task::LookIdle { dx: 0.0, dz: 0.0, time: 0 });
    g.add(1, Task::HurtBy { call_help: false, seq: 0, t: TargetBase { check_sight: false, unseen: 0 } });
    g.add(2, sp_nearest(is_player));
    g.add(3, sp_nearest(is_golem));
}

/// wa.n setCombatTask: 손에 활이면 4 번에 sa (1.0, 20, 60, 15), 아니면 rl (플레이어, 1.2, 짧은 기억)
pub fn combat_task(m: &mut Mob) {
    if m.kind != Kind::Skeleton {
        return;
    }
    m.tasks.remove_where(|t| matches!(t, Task::Arrow { .. } | Task::Melee { .. } | Task::M12(super::m12::M12Task::Bow12 { .. })));
    let bow = m.equipment[0].as_ref().is_some_and(|i| i.id == 261);
    // ---- fix12s-mob ---- 1.12 acp.dm(): 활이면 ye(1.0, 20/40, 15) (옆걸음·당기기), 아니면 xo(1.2, false)
    if super::living::v12() || crate::ver::current().v19() {
        super::m12::reset_hand(m);
        if bow {
            m.tasks.add(4, super::m12::bow12(1.0, 0, 15.0));
        } else {
            // xo(this, 1.2, false): 종류 거르기 없음
            m.tasks.add(4, Task::Melee { speed: 1.2, long_memory: false, only: None, delay: 0, cooldown: 0, last: DVec3::ZERO, spider: false, checked: 0, ticks: 0 });
        }
        return;
    }
    if bow {
        m.tasks.add(4, Task::Arrow { speed: 1.0, min: 20, max: 60, range: 15.0, target: None, timer: -1, seen: 0 });
    } else {
        m.tasks.add(4, Task::Melee { speed: 1.2, long_memory: false, only: Some(is_player), delay: 0, cooldown: 0, last: DVec3::ZERO, spider: false, checked: 0, ticks: 0 });
    }
}

fn target_ent<'a>(m: &Mob, c: &'a Ctx) -> Option<&'a Ent> {
    m.attack_target.and_then(|e| c.ent(e)).filter(|e| e.alive)
}

/// st.a(ps, pr, boolean, boolean) isSuitableTarget
pub(crate) fn suitable(m: &mut Mob, c: &Ctx, t: &Ent, include_invincible: bool, check_sight: bool) -> bool {
    if t.eid == m.eid || !t.alive {
        return false;
    }
    // ps.a(Class) canAttackClass: 가스트 빼고 전부
    if t.player && !include_invincible && t.invulnerable {
        return false;
    }
    // st.a(pr, boolean): py.e(cj) isWithinHomeDistance (집이 있는 몹만 — 골렘·주민)
    let p = (t.pos.x.floor() as i32, t.pos.y.floor() as i32, t.pos.z.floor() as i32);
    if !super::villager::within_home(m, p) {
        return false;
    }
    !check_sight || m.can_see(c, t)
}

/// st.b continueExecuting (대상 공통)
pub(crate) fn target_cont(m: &mut Mob, c: &Ctx, tb: &mut TargetBase) -> bool {
    let Some(t) = target_ent(m, c) else { return false };
    let t = t.clone();
    let follow = m.attrs.follow;
    if m.dist_sq_ent(&t) > follow * follow {
        return false;
    }
    if tb.check_sight {
        if m.can_see(c, &t) {
            tb.unseen = 0;
        } else {
            tb.unseen += 1;
            if tb.unseen > 60 {
                return false;
            }
        }
    }
    !(t.player && t.invulnerable)
}

pub(crate) fn should(task: &mut Task, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) -> bool {
    match task {
        Task::More(t) => super::more::should(t, m, c, _fx),
        Task::M12(t) => super::m12::should(t, m, c, _fx),
        Task::M16(t) => super::m16::should(t, m, c, _fx),
        Task::Nether(t) => super::nether::should(t, m, c, _fx),
        Task::Villager(t) => super::villager::should(t, m, c, _fx),
        Task::Swim | Task::SlimeFloat => m.b.in_water || m.b.in_lava(c.w),
        Task::Panic { t, .. } => {
            if m.revenge.is_none() && !m.burning() {
                return false;
            }
            match random_target(m, c, 5, 4, None) {
                Some(v) => {
                    *t = v;
                    true
                }
                None => false,
            }
        }
        Task::Mate { partner, .. } => {
            // ---- raid1165 ---- bax.a.a: 알을 품은 거북은 교미 안 함
            if !in_love(m) || (crate::flat::on() && super::turtle::is_turtle(m.kind) && super::m16::st(m).is_some_and(|s| s.has_egg)) {
                return false;
            }
            // qv.f getNearbyMate: 같은 종류, 8 칸 상자, 둘 다 사랑
            let bb = m.b.bb.grow(8.0, 8.0, 8.0);
            let mut best: Option<(i32, f64)> = None;
            for e in c.ents.iter().filter(|e| e.kind == Some(m.kind) && e.eid != m.eid && e.alive && e.in_love && bb.intersects(&e.bb) && super::more::can_mate(m, e)) {
                let d = m.dist_sq_ent(e);
                if best.is_none_or(|(_, b)| d < b) {
                    best = Some((e.eid, d));
                }
            }
            *partner = best.map(|b| b.0);
            partner.is_some()
        }
        Task::Tempt { item, player, delay, .. } => {
            if *delay > 0 {
                *delay -= 1;
                return false;
            }
            *player = c.closest_player(m.b.pos, 10.0).map(|e| e.eid);
            match player.and_then(|p| c.ent(p)) {
                Some(p) => p.held == Some(*item),
                None => false,
            }
        }
        Task::FollowParent { parent, .. } => {
            if !m.child() {
                return false;
            }
            let bb = m.b.bb.grow(8.0, 4.0, 8.0);
            let mut best: Option<(i32, f64)> = None;
            for e in c.ents.iter().filter(|e| e.kind == Some(m.kind) && e.eid != m.eid && !e.child && bb.intersects(&e.bb)) {
                let d = m.dist_sq_ent(e);
                if best.is_none_or(|(_, b)| !(d > b)) {
                    best = Some((e.eid, d));
                }
            }
            match best {
                Some((e, d)) if d >= 9.0 => {
                    *parent = Some(e);
                    true
                }
                _ => false,
            }
        }
        Task::EatGrass { .. } => {
            if m.rng.next_int_n(if m.child() { 50 } else { 1000 }) != 0 {
                return false;
            }
            let (x, y, z) = (floor(m.b.pos.x), floor(m.b.pos.y), floor(m.b.pos.z));
            c.block(x, y, z) == (31 << 4 | 1) || c.block(x, y - 1, z) >> 4 == 2
        }
        Task::Wander { chance, t, must, .. } => {
            if !*must {
                if m.entity_age >= 100 {
                    return false;
                }
                if m.rng.next_int_n(*chance) != 0 {
                    return false;
                }
            }
            match random_target(m, c, 10, 7, None) {
                Some(v) => {
                    *t = v;
                    *must = false;
                    true
                }
                None => false,
            }
        }
        Task::Watch { range, chance, target, .. } => {
            if m.rng.next_float() >= *chance {
                return false;
            }
            if m.attack_target.is_some() {
                *target = m.attack_target;
            }
            // ri.a: 대상이 있으면 그것, 그래도 플레이어 종류면 가장 가까운 플레이어로 덮어쓴다 (adm.a(pk, double) — 관전은 Ent.alive 로 빠짐)
            *target = c.closest_player(m.b.pos, *range as f64).map(|e| e.eid);
            target.is_some()
        }
        Task::LookIdle { .. } => m.rng.next_float() < 0.02,
        Task::Melee { only, checked, .. } => {
            // ---- rest165 ---- 1.16 awf.a: 마지막 검사에서 20 틱 안이면 안 함 (level.getGameTime)
            if crate::flat::on() {
                let now = c.tick as i64;
                if now - *checked < 20 {
                    return false;
                }
                *checked = now;
            }
            let Some(t) = target_ent(m, c).cloned() else { return false };
            if only.is_some_and(|f| !f(&t)) {
                return false;
            }
            // ---- rest165 ---- bde.a DrownedAttackGoal.a: super && bde.i(대상)
            if m.kind == Kind::M16(super::m16::N16::Drowned) && !drowned_ok(m, c, &t) {
                return false;
            }
            if crate::flat::on() {
                // awf.a: d = createPath(대상, 0) · 길이 없어도 닿는 거리 안이면 시작 (awf.a(aqm) = (폭×2)² + 대상 폭)
                let p = m.path_to(c, &t);
                if p.is_none() {
                    let reach = (m.b.width * 2.0 * (m.b.width * 2.0)) as f64 + t.width as f64;
                    return dist_sq(m.b.pos, t.pos) <= reach;
                }
                m.set_path(c, p, 0.0);
                return true;
            }
            // rl.a: 길이 있어야 시작 (start 에서 그 길을 쓴다)
            let p = m.path_to(c, &t);
            if p.is_none() {
                return false;
            }
            let walker = m.walker(c);
            let sky = |x: i32, y: i32, z: i32| c.can_see_sky(x, y, z);
            // start 에서 setPath 하는 대신 여기서 바로 (같은 틱, 같은 길)
            m.nav.set_path(c.w, &walker, &sky, p, 0.0);
            true
        }
        Task::Leap { target, .. } => {
            let Some(t) = target_ent(m, c).cloned() else { return false };
            *target = Some(t.eid);
            let d = m.dist_sq_ent(&t);
            if !(4.0..=16.0).contains(&d) {
                return false;
            }
            if !m.b.on_ground {
                return false;
            }
            m.rng.next_int_n(5) == 0
        }
        Task::CreeperSwell { .. } => {
            let state = match &m.x {
                Extra::Creeper { state, .. } => *state,
                _ => -1,
            };
            state > 0 || target_ent(m, c).is_some_and(|t| m.dist_sq_ent(t) < 9.0)
        }
        Task::RestrictSun => c.daytime(),
        Task::FleeSun { t, .. } => {
            if !c.daytime() || !m.burning() || !c.can_see_sky(floor(m.b.pos.x), floor(m.b.bb.min.y), floor(m.b.pos.z)) {
                return false;
            }
            let base = (floor(m.b.pos.x), floor(m.b.bb.min.y), floor(m.b.pos.z));
            for _ in 0..10 {
                let p = (base.0 + m.rng.next_int_n(20) - 10, base.1 + m.rng.next_int_n(6) - 3, base.2 + m.rng.next_int_n(20) - 10);
                if !c.can_see_sky(p.0, p.1, p.2) && m.path_weight(c, p.0, p.1, p.2) < 0.0 {
                    *t = DVec3::new(p.0 as f64, p.1 as f64, p.2 as f64);
                    return true;
                }
            }
            false
        }
        Task::Arrow { target, .. } => {
            *target = target_ent(m, c).map(|t| t.eid);
            target.is_some() && super::m16::ranged_ok(m)
        }
        Task::SlimeAttack { .. } => target_ent(m, c).is_some_and(|t| !(t.player && t.invulnerable)),
        Task::SlimeFaceRandom { .. } => m.attack_target.is_none() && (m.b.on_ground || m.b.in_water || m.b.in_lava(c.w)),
        Task::SlimeHop => true,
        Task::HurtBy { seq, .. } => {
            if m.revenge_seq == *seq {
                return false;
            }
            let Some(r) = m.revenge.and_then(|e| c.ent(e)).cloned() else { return false };
            suitable(m, c, &r, false, false)
        }
        Task::Nearest { chance, check_sight, spider, sheep, filter, found, .. } => {
            if *spider && m.light_brightness(c) >= 0.5 {
                return false;
            }
            // sq: 길든 늑대는 양을 안 노린다
            if *sheep && super::more::tamed(m) {
                return false;
            }
            if *chance > 0 && m.rng.next_int_n(*chance) != 0 {
                return false;
            }
            let follow = m.attrs.follow;
            let bb = m.b.bb.grow(follow, 4.0, follow);
            let mut cands: Vec<(f64, Ent)> = Vec::new();
            for e in c.ents.iter() {
                let wanted = if let Some(f) = filter { f(e) && e.alive } else if *sheep { matches!(e.kind, Some(Kind::Sheep | Kind::Rabbit)) } else { e.player };
                if !wanted || !bb.intersects(&e.bb) {
                    continue;
                }
                // ---- rest165 ---- bde.m: 플레이어 axq(…, this::i) — 드라운드는 밤이거나 물속 플레이어만 (1.16)
                if e.player && m.kind == Kind::M16(super::m16::N16::Drowned) && !drowned_ok(m, c, e) {
                    continue;
                }
                if e.player {
                    // sp 술어: 따라가는 거리 (웅크리면 ×0.8) 보다 멀면 안 됨
                    let mut r = follow;
                    if e.sneaking {
                        r *= 0.8f32 as f64;
                    }
                    if m.dist_sq_ent(e).sqrt() > r {
                        continue;
                    }
                }
                cands.push((m.dist_sq_ent(e), e.clone()));
            }
            cands.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, e) in cands {
                if suitable(m, c, &e, false, *check_sight) {
                    *found = Some(e.eid);
                    return true;
                }
                // sp 는 술어로 거른 뒤 가장 가까운 하나만 본다 → 첫 후보가 안 맞으면 다음 후보로 (정품은 술어 안에서 거르므로 같음)
            }
            false
        }
        Task::NearestPlayer { found, golem } => {
            let follow = m.attrs.follow;
            let bb = m.b.bb.grow(follow, 4.0, follow);
            let golem = *golem;
            let mut cands: Vec<(f64, Ent)> = c.ents.iter().filter(|e| if golem { is_golem(e) } else { e.player } && e.alive && bb.intersects(&e.bb)).map(|e| (m.dist_sq_ent(e), e.clone())).collect();
            cands.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, e) in cands {
                let mut r = follow;
                if e.sneaking {
                    r *= 0.8f32 as f64;
                }
                if m.dist_sq_ent(&e).sqrt() > r {
                    continue;
                }
                if suitable(m, c, &e, false, true) {
                    *found = Some(e.eid);
                    return true;
                }
            }
            false
        }
    }
}

pub(crate) fn cont(task: &mut Task, m: &mut Mob, c: &Ctx) -> bool {
    match task {
        Task::More(t) => super::more::cont(t, m, c),
        Task::M12(t) => super::m12::cont(t, m, c),
        Task::M16(t) => super::m16::cont(t, m, c),
        Task::Nether(t) => super::nether::cont(t, m, c),
        Task::Villager(t) => super::villager::cont(t, m, c),
        Task::Swim | Task::SlimeFloat => m.b.in_water || m.b.in_lava(c.w),
        Task::Panic { .. } | Task::Wander { .. } | Task::FleeSun { .. } => !m.nav.no_path(),
        Task::Mate { partner, delay, .. } => partner.and_then(|p| c.ent(p)).is_some_and(|p| p.alive && p.in_love) && *delay < 60,
        Task::Tempt { item, player, delay, .. } => {
            // sh.b: 겁먹기 꺼짐 → shouldExecute 다시
            if *delay > 0 {
                *delay -= 1;
                return false;
            }
            *player = c.closest_player(m.b.pos, 10.0).map(|e| e.eid);
            player.and_then(|p| c.ent(p)).is_some_and(|p| p.held == Some(*item))
        }
        Task::FollowParent { parent, .. } => {
            if !m.child() {
                return false;
            }
            let Some(p) = parent.and_then(|p| c.ent(p)) else { return false };
            if !p.alive {
                return false;
            }
            let d = m.dist_sq_ent(p);
            (9.0..=256.0).contains(&d)
        }
        Task::EatGrass { timer } => *timer > 0,
        Task::Watch { range, target, time, .. } => {
            let Some(t) = target.and_then(|t| c.ent(t)) else { return false };
            if !t.alive {
                return false;
            }
            m.dist_sq_ent(t) <= (*range as f64) * (*range as f64) && *time > 0
        }
        Task::LookIdle { time, .. } => *time >= 0,
        Task::Melee { long_memory, spider, .. } => {
            if *spider && m.light_brightness(c) >= 0.5 && m.rng.next_int_n(100) == 0 {
                m.attack_target = None;
                return false;
            }
            let Some(t) = target_ent(m, c) else { return false };
            // ---- rest165 ---- bde.a.b: super && bde.i(대상)
            if m.kind == Kind::M16(super::m16::N16::Drowned) && !drowned_ok(m, c, t) {
                return false;
            }
            if *long_memory {
                // ---- rest165 ---- 1.16 awf.b: 긴 기억이면 플레이어가 창작·관전이 아니어야 (aqd.e NO_CREATIVE_OR_SPECTATOR)
                !(crate::flat::on() && t.player && t.invulnerable)
            } else {
                !m.nav.no_path()
            }
        }
        Task::Leap { .. } => !m.b.on_ground,
        Task::CreeperSwell { .. } | Task::RestrictSun | Task::SlimeFaceRandom { .. } | Task::NearestPlayer { .. } | Task::HurtBy { .. } | Task::Nearest { .. } => match task {
            Task::CreeperSwell { .. } => {
                let state = match &m.x {
                    Extra::Creeper { state, .. } => *state,
                    _ => -1,
                };
                state > 0 || target_ent(m, c).is_some_and(|t| m.dist_sq_ent(t) < 9.0)
            }
            Task::RestrictSun => c.daytime(),
            Task::SlimeFaceRandom { .. } => m.attack_target.is_none() && (m.b.on_ground || m.b.in_water || m.b.in_lava(c.w)),
            Task::NearestPlayer { .. } => {
                // so.b: 대상 살아 있고 따라가는 거리 안, 크리에이티브 아님
                let Some(t) = target_ent(m, c) else { return false };
                let f = m.attrs.follow;
                m.dist_sq_ent(t) <= f * f && !(t.player && t.invulnerable)
            }
            Task::HurtBy { t, .. } | Task::Nearest { t, .. } => target_cont(m, c, t),
            _ => unreachable!(),
        },
        Task::Arrow { .. } => (target_ent(m, c).is_some() && super::m16::ranged_ok(m)) || !m.nav.no_path(),
        Task::SlimeAttack { timer } => {
            let Some(t) = target_ent(m, c) else { return false };
            if t.player && t.invulnerable {
                return false;
            }
            *timer -= 1;
            *timer > 0
        }
        Task::SlimeHop => true,
    }
}

pub(crate) fn start(task: &mut Task, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match task {
        Task::More(t) => super::more::start(t, m, c, fx),
        Task::M12(t) => super::m12::start(t, m, c, fx),
        Task::M16(t) => super::m16::start(t, m, c, fx),
        Task::Nether(t) => super::nether::start(t, m, c, fx),
        Task::Villager(t) => super::villager::start(t, m, c),
        Task::Panic { speed, t } | Task::Wander { speed, t, .. } | Task::FleeSun { speed, t } => {
            let (x, y, z, s) = (t.x, t.y, t.z, *speed);
            m.move_to(c, x, y, z, s);
        }
        Task::Tempt { running, saved_avoid, player, .. } => {
            let _ = player;
            *running = true;
            *saved_avoid = m.nav.flags.avoid_water;
            m.nav.flags.avoid_water = false;
        }
        Task::FollowParent { delay, .. } => *delay = 0,
        Task::EatGrass { timer } => {
            *timer = 40;
            fx.push(Fx::Status { eid: m.eid, status: 10 });
            m.nav.clear();
        }
        Task::Watch { time, .. } => *time = 40 + m.rng.next_int_n(40),
        Task::LookIdle { dx, dz, time } => {
            let a = std::f64::consts::PI * 2.0 * m.rng.next_double();
            *dx = a.cos();
            *dz = a.sin();
            *time = 20 + m.rng.next_int_n(20);
        }
        Task::Melee { speed, delay, cooldown, ticks, .. } => {
            // rl.c: setPath(f, speed) — 길은 should 에서 넣었다, 속도만
            m.nav.speed = *speed;
            *delay = 0;
            // ---- rest165 ---- 1.16 awf.c: setAggressive(true) · h = 0 · i = 0 (공격 쿨다운도 0 — 1.8 rl 은 안 비움) / axm.c: c = 0
            if crate::flat::on() {
                *cooldown = 0;
                *ticks = 0;
                set_aggressive(m, true);
            }
        }
        // ---- rest165 ---- 1.16 bde.f.c (드라운드 삼지창): super.c() · s(true) setAggressive · c(aot.a) startUsingItem(손 쓰기 메타는 미이식)
        Task::Arrow { .. } if crate::flat::on() && m.kind == Kind::M16(super::m16::N16::Drowned) => set_aggressive(m, true),
        Task::Leap { target, .. } => {
            let Some(t) = target.and_then(|t| c.ent(t)) else { return };
            let (dx, dz) = (t.pos.x - m.b.pos.x, t.pos.z - m.b.pos.z);
            let f = (dx * dx + dz * dz).sqrt() as f32 as f64;
            m.b.vel.x += dx / f * 0.5 * 0.8f32 as f64 + m.b.vel.x * 0.2f32 as f64;
            m.b.vel.z += dz / f * 0.5 * 0.8f32 as f64 + m.b.vel.z * 0.2f32 as f64;
            if let Task::Leap { vy, .. } = task {
                m.b.vel.y = *vy as f64;
            }
        }
        Task::CreeperSwell { target } => {
            m.nav.clear();
            *target = m.attack_target;
        }
        Task::RestrictSun => m.nav.avoid_sun = true,
        Task::SlimeAttack { timer } => *timer = 300,
        Task::HurtBy { call_help, seq, t } => {
            m.attack_target = m.revenge;
            *seq = m.revenge_seq;
            if *call_help {
                let f = m.attrs.follow;
                let bb = Aabb::new(m.b.pos.x, m.b.pos.y, m.b.pos.z, m.b.pos.x + 1.0, m.b.pos.y + 1.0, m.b.pos.z + 1.0).grow(f, 10.0, f);
                if let Some(r) = m.revenge {
                    for e in c.ents.iter().filter(|e| e.kind == Some(m.kind) && e.eid != m.eid && e.target.is_none() && bb.intersects(&e.bb)) {
                        fx.push(Fx::SetTarget { eid: e.eid, target: r });
                    }
                }
            }
            t.unseen = 0;
        }
        Task::Nearest { found, t, .. } => {
            m.attack_target = *found;
            t.unseen = 0;
        }
        Task::NearestPlayer { found, .. } => m.attack_target = *found,
        _ => {}
    }
}

pub(crate) fn reset(task: &mut Task, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) {
    match task {
        Task::More(t) => super::more::reset(t, m, c, _fx),
        Task::M12(t) => super::m12::reset(t, m, c, _fx),
        Task::M16(t) => super::m16::reset(t, m, c, _fx),
        Task::Nether(t) => super::nether::reset(t, m, c, _fx),
        Task::Villager(t) => super::villager::reset(t, m),
        Task::Mate { partner, delay, .. } => {
            *partner = None;
            *delay = 0;
        }
        Task::Tempt { player, delay, running, saved_avoid, .. } => {
            *player = None;
            m.nav.clear();
            *delay = 100;
            *running = false;
            m.nav.flags.avoid_water = *saved_avoid;
        }
        Task::FollowParent { parent, .. } => *parent = None,
        Task::EatGrass { timer } => *timer = 0,
        Task::Watch { target, .. } => *target = None,
        Task::Melee { .. } => {
            // ---- rest165 ---- 1.16 awf.d: 대상이 창작·관전 플레이어면 대상 지움 · setAggressive(false) (axm.d 도 같음)
            if crate::flat::on() {
                if m.attack_target.and_then(|e| c.ent(e)).is_some_and(|t| t.player && t.invulnerable) {
                    m.attack_target = None;
                }
                set_aggressive(m, false);
            }
            m.nav.clear();
            super::m12::bear_melee_reset(m);
        }
        Task::CreeperSwell { target } => *target = None,
        Task::RestrictSun => m.nav.avoid_sun = false,
        Task::Arrow { target, timer, seen, .. } => {
            *target = None;
            *seen = 0;
            *timer = -1;
            // ---- rest165 ---- 1.16 bde.f.d: super.d() · ec() stopUsingItem · s(false)
            if crate::flat::on() && m.kind == Kind::M16(super::m16::N16::Drowned) {
                set_aggressive(m, false);
            }
        }
        Task::HurtBy { .. } | Task::Nearest { .. } => m.attack_target = None,
        Task::NearestPlayer { .. } => m.attack_target = None,
        _ => {}
    }
}

pub(crate) fn update(task: &mut Task, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match task {
        Task::More(t) => super::more::update(t, m, c, fx),
        Task::M12(t) => super::m12::update(t, m, c, fx),
        Task::M16(t) => super::m16::update(t, m, c, fx),
        Task::Nether(t) => super::nether::update(t, m, c, fx),
        Task::Villager(t) => super::villager::update(t, m, c, fx),
        Task::Swim => {
            if m.rng.next_float() < 0.8 {
                m.jump_pending = true;
            }
        }
        Task::SlimeFloat => {
            if m.rng.next_float() < 0.8 {
                m.jump_pending = true;
            }
            slime_speed(m, 1.2);
        }
        Task::Mate { speed, partner, delay } => {
            let Some(p) = partner.and_then(|p| c.ent(p)).cloned() else { return };
            let fs = m.face_speed();
            m.look_at(&p, 10.0, fs);
            m.move_to_ent(c, &p, *speed);
            *delay += 1;
            if *delay >= 60 && m.dist_sq_ent(&p) < 9.0 {
                // ---- raid1165 ---- 1.16.5 거북은 아기 대신 알 (bax.a)
                if !super::turtle::breed(m, p.eid, fx, c.mob_loot) {
                    breed(m, &p, c, fx);
                }
            }
        }
        Task::Tempt { speed, player, .. } => {
            let Some(p) = player.and_then(|p| c.ent(p)).cloned() else { return };
            let fs = m.face_speed();
            m.look_at(&p, 30.0, fs);
            if m.dist_sq_ent(&p) < 6.25 {
                m.nav.clear();
            } else {
                m.move_to_ent(c, &p, *speed);
            }
        }
        Task::FollowParent { speed, parent, delay } => {
            *delay -= 1;
            if *delay <= 0 {
                *delay = 10;
                if let Some(p) = parent.and_then(|p| c.ent(p)).cloned() {
                    m.move_to_ent(c, &p, *speed);
                }
            }
        }
        Task::EatGrass { timer } => {
            *timer = (*timer - 1).max(0);
            if *timer == 4 {
                let (x, y, z) = (floor(m.b.pos.x), floor(m.b.pos.y), floor(m.b.pos.z));
                if c.block(x, y, z) == (31 << 4 | 1) {
                    if c.griefing {
                        fx.push(Fx::SetBlock { x, y, z, state: 0, effect: true });
                    }
                    eat_grass_bonus(m);
                } else if c.block(x, y - 1, z) >> 4 == 2 {
                    if c.griefing {
                        fx.push(Fx::SetBlock { x, y: y - 1, z, state: 3 << 4, effect: true });
                    }
                    eat_grass_bonus(m);
                }
            }
        }
        Task::Watch { target, time, .. } => {
            if let Some(t) = target.and_then(|t| c.ent(t)).cloned() {
                let fs = m.face_speed();
                m.look_at_pos(t.pos.x, t.pos.y + t.eye, t.pos.z, 10.0, fs);
            }
            *time -= 1;
        }
        Task::LookIdle { dx, dz, time } => {
            *time -= 1;
            let fs = m.face_speed();
            let (x, y, z) = (m.b.pos.x + *dx, m.b.pos.y + m.eye_height() as f64, m.b.pos.z + *dz);
            m.look_at_pos(x, y, z, 10.0, fs);
        }
        Task::Melee { speed, long_memory, delay, cooldown, last, spider, ticks, .. } => {
            let Some(t) = target_ent(m, c).cloned() else { return };
            m.look_at(&t, 30.0, 30.0);
            let d = dist_sq(m.b.pos, DVec3::new(t.pos.x, t.bb.min.y, t.pos.z));
            let reach = if *spider { 4.0 + t.width as f64 } else { (m.b.width * 2.0 * (m.b.width * 2.0)) as f64 + t.width as f64 };
            *delay -= 1;
            if (*long_memory || m.can_see(c, &t)) && *delay <= 0 && (*last == DVec3::ZERO || dist_sq(DVec3::new(t.pos.x, t.bb.min.y, t.pos.z), *last) >= 1.0 || m.rng.next_float() < 0.05) {
                *last = DVec3::new(t.pos.x, t.bb.min.y, t.pos.z);
                *delay = 4 + m.rng.next_int_n(7);
                if d > 1024.0 {
                    *delay += 10;
                } else if d > 256.0 {
                    *delay += 5;
                }
                if !m.move_to_ent(c, &t, *speed) {
                    *delay += 15;
                }
            }
            *cooldown = (*cooldown - 1).max(0);
            if d <= reach && *cooldown <= 0 {
                *cooldown = 20;
                // ---- rest165 ---- 1.16 awf.a(aqm, double): 손이 비어도 늘 swing(MAIN_HAND) (1.8 rl 은 손에 든 게 있을 때만)
                if m.equipment[0].is_some() || crate::flat::on() {
                    fx.push(Fx::Animation { eid: m.eid, anim: 0 });
                }
                melee_hit(m, &t, fx);
            }
            // ---- rest165 ---- 1.16 axm.e ZombieAttackGoal (좀비 갈래·드라운드): 5 틱 지나고 쿨다운이 절반(10) 아래면 팔 들기
            if crate::flat::on() && zombie_attack16(m) {
                *ticks += 1;
                set_aggressive(m, *ticks >= 5 && *cooldown < 10);
            }
        }
        Task::CreeperSwell { target } => {
            let new = match target.and_then(|t| c.ent(t)).cloned() {
                None => -1,
                Some(t) if m.dist_sq_ent(&t) > 49.0 => -1,
                Some(t) if !m.can_see(c, &t) => -1,
                Some(_) => 1,
            };
            if let Extra::Creeper { state, .. } = &mut m.x {
                if *state != new {
                    *state = new;
                    m.meta_dirty = true;
                }
            }
        }
        Task::Arrow { speed, min, max, range, target, timer, seen } => {
            let Some(t) = target.and_then(|t| c.ent(t)).cloned() else { return };
            let d = dist_sq(m.b.pos, DVec3::new(t.pos.x, t.bb.min.y, t.pos.z));
            let vis = m.can_see(c, &t);
            if vis {
                *seen += 1;
            } else {
                *seen = 0;
            }
            let r2 = (*range * *range) as f64;
            // ---- rest165 ---- 1.16 awv.e: 보는 시간 5 틱이면 멈춤 (1.8 rw·1.12 는 20) · 쏠 때 거리 검사 없음 (보이면 쏨, 힘은 0.1..1 로 자름)
            let v16 = crate::flat::on();
            if !(d > r2) && *seen >= if v16 { 5 } else { 20 } {
                m.nav.clear();
            } else {
                m.move_to_ent(c, &t, *speed);
            }
            m.look_at(&t, 30.0, 30.0);
            *timer -= 1;
            if *timer == 0 {
                if (d > r2 && !v16) || !vis {
                    return;
                }
                let f = (d.sqrt() as f32) / *range;
                let force = f.clamp(0.1, 1.0);
                fx.push(Fx::Arrow { by: m.eid, target: t.eid, force });
                *timer = (f * (*max - *min) as f32 + *min as f32).floor() as i32;
            } else if *timer < 0 {
                let f = (d.sqrt() as f32) / *range;
                *timer = (f * (*max - *min) as f32 + *min as f32).floor() as i32;
            }
        }
        Task::SlimeAttack { .. } => {
            if let Some(t) = target_ent(m, c).cloned() {
                m.look_at(&t, 10.0, 10.0);
            }
            let y = m.yaw;
            slime_dir(m, y, true);
        }
        Task::SlimeFaceRandom { yaw, timer } => {
            *timer -= 1;
            if *timer <= 0 {
                *timer = 40 + m.rng.next_int_n(60);
                *yaw = m.rng.next_int_n(360) as f32;
            }
            slime_dir(m, *yaw, false);
        }
        Task::SlimeHop => slime_speed(m, 1.0),
        _ => {}
    }
}

impl Mob {
    pub fn light_brightness(&self, c: &Ctx) -> f32 {
        // pk.c(float) getBrightness: 눈 높이 칸
        let y = floor(self.b.pos.y + self.eye_height() as f64);
        c.brightness(floor(self.b.pos.x), y, floor(self.b.pos.z))
    }
}

fn in_love(m: &Mob) -> bool {
    matches!(&m.x, Extra::Animal(a) if a.in_love > 0)
}

fn eat_grass_bonus(m: &mut Mob) {
    // tv.v eatGrassBonus: 털 다시 남, 아기면 60 틱 빨리 큼
    let child = m.child();
    if let Extra::Animal(a) = &mut m.x {
        a.sheared = false;
        if child {
            a.age = (a.age + 60).min(0);
        }
    }
    m.meta_dirty = true;
    if child {
        m.refresh_size();
    }
}

/// tv.a(tm, tm): 두 부모 털 색의 염료(zd.b() = 15 − 색)를 2×1 조합 칸(xp)에 넣고 abt.a 로 찾아, 결과가 염료(zy.aW)면 그 색
/// (zd.a(damage) byDyeDamage → 털 15 − damage), 아니면 반반 (정품 세계 Random adm.s — 여기선 몹 rng, 씨앗이 바깥에 안 보이기는 같다)
pub(crate) fn lamb_color(a: u8, b: u8, rng: &mut super::rand::JRand) -> u8 {
    let dye = |c: u8| Some(crate::proto::Item::new(351, 1, 15 - (c & 15) as i16));
    let slots = [dye(a), dye(b)];
    let no_maps = |_: i16| None;
    match crate::craft::find(&crate::craft::Grid { slots: &slots, w: 2, h: 1 }, &no_maps) {
        Some((out, _)) if out.id == 351 => {
            let d = out.damage as i32;
            // zd.a(int): 범위 밖이면 0 (= 검정 염료 → 털 15)
            let d = if (0..16).contains(&d) { d } else { 0 };
            (15 - d) as u8
        }
        _ => {
            if rng.next_bool() {
                a
            } else {
                b
            }
        }
    }
}

/// qv.g spawnBaby
fn breed(m: &mut Mob, p: &Ent, c: &Ctx, fx: &mut Vec<Fx>) {
    let seed = m.rng.next_long();
    let mut baby = Mob::new(m.kind, m.b.pos.x, m.b.pos.y, m.b.pos.z, seed);
    if m.kind == super::Kind::Sheep {
        let mine = if let Extra::Animal(a) = &m.x { a.color } else { 0 };
        let col = lamb_color(mine, p.color, &mut m.rng);
        if let Extra::Animal(a) = &mut baby.x {
            a.color = col;
        }
    }
    super::more::wolf_child(m, &mut baby);
    super::more2::horse_child(m, &mut baby);
    baby.set_age(-24000);
    baby.place(m.b.pos.x, m.b.pos.y, m.b.pos.z, 0.0, 0.0);
    if let Extra::Animal(a) = &mut m.x {
        a.age = 6000;
        a.in_love = 0;
    }
    let cause = if let Extra::Animal(a) = &m.x { a.love_cause } else { None };
    fx.push(Fx::Bred { mate: p.eid, cause, cow: matches!(m.kind, super::Kind::Cow | super::Kind::Mooshroom) });
    fx.push(Fx::SetTarget { eid: p.eid, target: i32::MIN }); // 짝도 6000/사랑 끝 (apply 에서 특별 처리)
    fx.push(Fx::Spawn(Box::new(baby)));
    if c.mob_loot {
        let n = m.rng.next_int_n(7) + 1;
        fx.push(Fx::Xp { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, amount: n });
    }
}

/// vv.r / ua.r attackEntityAsMob 의 공격자 쪽 (피해 적용은 apply)
pub(crate) fn melee_hit(m: &mut Mob, t: &Ent, fx: &mut Vec<Fx>) {
    let dmg = super::effects::attack(m, m.attrs.attack) as f32;
    let fire = match &m.x {
        // we.r: 불붙은 좀비가 손이 비었으면 난이도×0.3 확률로 대상에 불 (2×난이도 초) — 난이도는 apply 에서
        Extra::Zombie { .. } if m.equipment[0].is_none() && m.burning() => -1,
        _ => 0,
    };
    fx.push(Fx::Attack { by: m.eid, target: t.eid, damage: dmg, knock: 0, fire });
}

/// ---- rest165 ---- 1.16 aqn.s(bool) setAggressive — 바뀌면 메타 다시 (aqn 깃발 14 의 0x04)
fn set_aggressive(m: &mut Mob, on: bool) {
    if m.aggressive != on {
        m.aggressive = on;
        m.meta_dirty = true;
    }
}

/// ---- rest165 ---- bde.i(aqm): 대상이 있으면 낮이 아니거나(!level.isDay — brx.M, 고정 시간 차원은 늘 밤 취급) 대상이 물속(aE isInWater)
fn drowned_ok(_m: &Mob, c: &Ctx, t: &Ent) -> bool {
    !c.is_day16() || super::dolphin::in_water(c, t)
}

/// 1.16 에서 근접이 axm ZombieAttackGoal 인 종류 (bej.m 좀비·허스크·좀비 주민 / bde.a 드라운드 — 좀비 피글린도 bej.m)
fn zombie_attack16(m: &Mob) -> bool {
    matches!(m.kind, Kind::Zombie | Kind::PigZombie | Kind::M16(super::m16::N16::Drowned))
}

/// wb.d.a(float, boolean) setDirection
fn slime_dir(m: &mut Mob, yaw: f32, aggressive: bool) {
    m.slime_turn = Some((yaw, aggressive));
}

/// wb.d.a(double) setSpeed
fn slime_speed(m: &mut Mob, s: f64) {
    m.mv.speed = s;
    m.mv.active = true;
}

// ───────── 도우미 갱신 (ps.bK 의 move / look / jump) ─────────

/// qq.c onUpdateMoveHelper (슬라임은 wb.d)
pub fn update_move(m: &mut Mob, c: &Ctx) {
    if super::nether::update_move(m, c) || super::m16::update_move(m, c) {
        return;
    }
    if m.kind.slimy() {
        slime_move(m, c);
        return;
    }
    // ---- fix12s-mob ---- 1.12 wq.a(): 옆걸음(STRAFE)·뛰기(JUMPING) 상태, 방향 90°, 높이 차는 posY 기준
    if super::living::v12() {
        update_move12(m, c);
        return;
    }
    m.move_forward = 0.0;
    if !m.mv.active {
        return;
    }
    m.mv.active = false;
    let i = floor(m.b.bb.min.y + 0.5);
    let dx = m.mv.x - m.b.pos.x;
    let dz = m.mv.z - m.b.pos.z;
    let dy = m.mv.y - i as f64;
    let d = dx * dx + dy * dy + dz * dz;
    if !(d < 2.5000003E-7f32 as f64) {
        let f = (dz.atan2(dx) * 180.0 / std::f32::consts::PI as f64) as f32 - 90.0;
        m.yaw = limit_angle(m.yaw, f, 30.0);
        let s = (m.mv.speed * m.attrs.speed * super::effects::speed_factor(m)) as f32;
        m.ai_speed = s;
        m.move_forward = s;
        if dy > 0.0 && dx * dx + dz * dz < 1.0 {
            m.jump_pending = true;
        }
    }
}

/// ---- fix12s-mob ---- 1.12 wq.a() onUpdateMoveHelper (상태 a WAIT · b MOVE_TO · c STRAFE · d JUMPING)
fn update_move12(m: &mut Mob, c: &Ctx) {
    let attr = (m.attrs.speed * super::effects::speed_factor(m)) as f32;
    if let Some((fwd, side)) = m.strafe12.take() {
        // c STRAFE: 속도 e = 0.25 (vr.a(float, float))
        m.mv.active = false;
        m.mv_jumping = false;
        let mut x = 0.25f32 * attr;
        let (mut f, mut g) = (fwd, side);
        let mut n = (f * f + g * g).sqrt();
        if n < 1.0 {
            n = 1.0;
        }
        n = x / n;
        let (a, b) = (f * n, g * n);
        let r = m.yaw * (std::f32::consts::PI / 180.0);
        let (sn, cs) = (crate::bow::msin(r), crate::bow::mcos(r));
        let ox = a * cs - b * sn;
        let oz = b * cs + a * sn;
        // ze.r() 노드 처리기 · bek.a(amy, x, y, z) != beh.c WALKABLE 이면 앞으로만
        if !walkable12(c.w, floor(m.b.pos.x + ox as f64), floor(m.b.pos.y), floor(m.b.pos.z + oz as f64)) {
            f = 1.0;
            g = 0.0;
            x = attr;
        }
        m.ai_speed = x;
        m.move_forward = f;
        m.move_strafe = g;
        return;
    }
    if m.mv.active {
        // b MOVE_TO
        m.mv.active = false;
        m.mv_jumping = false;
        let dx = m.mv.x - m.b.pos.x;
        let dz = m.mv.z - m.b.pos.z;
        let dy = m.mv.y - m.b.pos.y;
        let d = dx * dx + dy * dy + dz * dz;
        if d < 2.5000003E-7f32 as f64 {
            m.move_forward = 0.0;
            return;
        }
        let f = (dz.atan2(dx) * 180.0 / std::f32::consts::PI as f64) as f32 - 90.0;
        m.yaw = limit_angle(m.yaw, f, 90.0);
        let s = (m.mv.speed * attr as f64) as f32;
        m.ai_speed = s;
        m.move_forward = s;
        // vg.P 발 높이 0.6 · vg.G 폭
        if dy > 0.6f32 as f64 && dx * dx + dz * dz < (1.0f32).max(m.b.width) as f64 {
            m.jump_pending = true;
            m.mv_jumping = true;
        }
    } else if m.mv_jumping {
        // d JUMPING
        let s = (m.mv.speed * attr as f64) as f32;
        m.ai_speed = s;
        m.move_forward = s;
        if m.b.on_ground {
            m.mv_jumping = false;
        }
    } else {
        m.move_forward = 0.0;
    }
}

/// ---- fix12s-mob ---- 1.12 beo.a(amy, x, y, z) getPathNodeType 이 c WALKABLE 인가 (옆걸음 막기에만 씀):
/// 이 칸 b() 가 OPEN 이고 아래 칸 b() 가 WALKABLE·OPEN·WATER·LAVA 가 아니며, 아래가 불·마그마·선인장이 아니고, 둘레 8칸에 선인장·불이 없을 때
fn walkable12<B: crate::mob::phys::BlockAccess + ?Sized>(w: &B, x: i32, y: i32, z: i32) -> bool {
    #[derive(PartialEq)]
    enum T {
        Open,
        Blocked,
        Water,
        Lava,
        Fire,
        Cactus,
        Other,
    }
    let id = |x: i32, y: i32, z: i32| if (0..256).contains(&y) { w.raw(x, y, z) >> 4 } else { 0 };
    let ty = |x: i32, y: i32, z: i32| -> T {
        let b = id(x, y, z);
        match b {
            0 => T::Open,
            96 | 167 | 111 => T::Other,
            51 => T::Fire,
            81 => T::Cactus,
            64 | 71 | 193..=197 | 27 | 28 | 66 | 157 | 85 | 113 | 188..=192 | 139 => T::Other,
            107 | 183..=187 if !super::path::passable(w, x, y, z) => T::Other,
            8 | 9 => T::Water,
            10 | 11 => T::Lava,
            _ => {
                if super::path::passable(w, x, y, z) {
                    T::Open
                } else {
                    T::Blocked
                }
            }
        }
    };
    if y < 1 || ty(x, y, z) != T::Open {
        return false;
    }
    let below = ty(x, y - 1, z);
    if matches!(below, T::Open | T::Water | T::Lava | T::Fire | T::Cactus) || id(x, y - 1, z) == 213 {
        return false;
    }
    // 이 칸 블록이 WALKABLE 일 때 둘레 8칸 선인장 → DANGER_CACTUS · 불 → DANGER_FIRE
    for ox in -1..=1 {
        for oz in -1..=1 {
            if (ox != 0 || oz != 0) && matches!(id(x + ox, y, z + oz), 81 | 51) {
                return false;
            }
        }
    }
    true
}

/// qq.a(float, float, float) limitAngle (0..360 로 감음)
pub(crate) fn limit_angle(cur: f32, target: f32, max: f32) -> f32 {
    let mut f = wrap180(target - cur);
    if f > max {
        f = max;
    }
    if f < -max {
        f = -max;
    }
    let mut r = cur + f;
    if r < 0.0 {
        r += 360.0;
    } else if r > 360.0 {
        r -= 360.0;
    }
    r
}

fn slime_move(m: &mut Mob, _c: &Ctx) {
    let (yaw, aggressive) = m.slime_turn.unwrap_or((m.yaw, false));
    m.yaw = limit_angle(m.yaw, yaw, 30.0);
    m.head_yaw = m.yaw;
    m.body_yaw = m.yaw;
    if !m.mv.active {
        m.move_forward = 0.0;
        return;
    }
    m.mv.active = false;
    let s = (m.mv.speed * m.attrs.speed * super::effects::speed_factor(m)) as f32;
    if m.b.on_ground {
        m.ai_speed = s;
        m.move_forward = s;
        let Extra::Slime { jump_delay, size, .. } = &mut m.x else { return };
        let jd = *jump_delay;
        *jump_delay -= 1;
        if jd <= 0 {
            // wb.cg getJumpDelay = rand(20)+10, 공격 중이면 /3
            let mut d = m.rng.next_int_n(20) + 10;
            if aggressive {
                d /= 3;
            }
            // vu.cg: 마그마 큐브는 × 4
            let d = super::nether::magma::jump_delay(m, d);
            if let Extra::Slime { jump_delay, .. } = &mut m.x {
                *jump_delay = d;
            }
            m.jump_pending = true;
            let size = m.slime_size();
            if size > 0 {
                m.pending_sounds.push((super::nether::magma::jump_sound(m), 0.4 * size as f32, ((m.rng.next_float() - m.rng.next_float()) * 0.2 + 1.0) * 0.8));
            }
        } else {
            let _ = size;
            m.move_strafe = 0.0;
            m.move_forward = 0.0;
            m.ai_speed = 0.0;
        }
    } else {
        m.ai_speed = s;
        m.move_forward = s;
    }
}

/// qp.a onUpdateLook
pub fn update_look(m: &mut Mob) {
    // ---- ai165 ---- 돌고래 = auw DolphinLookControl(10): pitch 를 0 으로 되돌리지 않는다 (baf.a 이동 제어가 기울인 그대로)
    if m.kind == Kind::M16(super::m16::N16::Dolphin) {
        dolphin_look(m);
        return;
    }
    m.pitch = 0.0;
    if m.look.active {
        m.look.active = false;
        let dx = m.look.x - m.b.pos.x;
        let dy = m.look.y - (m.b.pos.y + m.eye_height() as f64);
        let dz = m.look.z - m.b.pos.z;
        let h = (dx * dx + dz * dz).sqrt() as f32 as f64;
        let yaw = (dz.atan2(dx) * 180.0 / std::f32::consts::PI as f64) as f32 - 90.0;
        let pitch = -((dy.atan2(h) * 180.0 / std::f32::consts::PI as f64) as f32);
        m.pitch = update_rot(m.pitch, pitch, m.look.dpitch);
        m.head_yaw = update_rot(m.head_yaw, yaw, m.look.dyaw);
    } else {
        m.head_yaw = update_rot(m.head_yaw, m.body_yaw, 10.0);
    }
    let f = wrap180(m.head_yaw - m.body_yaw);
    if !m.nav.no_path() {
        if f < -75.0 {
            m.head_yaw = m.body_yaw - 75.0;
        }
        if f > 75.0 {
            m.head_yaw = m.body_yaw + 75.0;
        }
    }
}

/// ---- ai165 ---- auw.a: 볼 곳이 있으면 머리 yaw +20·pitch +10 쪽으로, 없으면 (길 끝났을 때만) pitch 를 0 쪽으로 5 도씩 · 머리는 몸 쪽으로 ·
/// 머리−몸이 ±10 을 넘으면 몸을 4 도씩 돌림
fn dolphin_look(m: &mut Mob) {
    if m.look.active {
        m.look.active = false;
        let dx = m.look.x - m.b.pos.x;
        let dy = m.look.y - (m.b.pos.y + m.eye_height() as f64);
        let dz = m.look.z - m.b.pos.z;
        let h = (dx * dx + dz * dz).sqrt();
        let yaw = (dz.atan2(dx) * 180.0 / std::f32::consts::PI as f64) as f32 - 90.0;
        let pitch = -((dy.atan2(h) * 180.0 / std::f32::consts::PI as f64) as f32);
        m.head_yaw = update_rot(m.head_yaw, yaw + 20.0, m.look.dyaw);
        m.pitch = update_rot(m.pitch, pitch + 10.0, m.look.dpitch);
    } else {
        if m.nav.no_path() {
            m.pitch = update_rot(m.pitch, 0.0, 5.0);
        }
        m.head_yaw = update_rot(m.head_yaw, m.body_yaw, m.look.dyaw);
    }
    let f = wrap180(m.head_yaw - m.body_yaw);
    if f < -10.0 {
        m.body_yaw -= 4.0;
    } else if f > 10.0 {
        m.body_yaw += 4.0;
    }
}

/// qp.a(float, float, float) updateRotation
fn update_rot(cur: f32, target: f32, max: f32) -> f32 {
    let mut f = wrap180(target - cur);
    if f > max {
        f = max;
    }
    if f < -max {
        f = -max;
    }
    cur + f
}

/// sw.k 결과를 이동 도우미로
pub fn update_nav(m: &mut Mob, c: &Ctx) {
    // ---- ai165 ---- 1.16 물 몹 = ayl WaterBoundPathNavigation.tick
    if let Some(sp) = super::m16::water_spec(m, c) {
        if let Some((t, speed)) = super::swimnav::tick(m, c, &sp) {
            m.mv = super::MoveHelper { x: t.x, y: t.y, z: t.z, speed, active: true };
        }
        return;
    }
    let walker = m.walker(c);
    if let Some(t) = m.nav.update(c.w, &walker) {
        m.mv = super::MoveHelper { x: t.x, y: t.y, z: t.z, speed: t.speed, active: true };
    }
}

#[cfg(test)]
mod lamb_tests {
    use super::lamb_color;
    use crate::mob::rand::JRand;

    /// tv.a(tm, tm): 조합표가 있으면 그 색, 없으면 두 부모 중 하나
    #[test]
    fn lamb_color_uses_dye_mixing() {
        let mut r = JRand::new(1);
        // 흰(0) + 빨강(14): 뼛가루 + 장미 빨강 → 분홍 염료(9) → 털 6
        assert_eq!(lamb_color(0, 14, &mut r), 6);
        assert_eq!(lamb_color(14, 0, &mut r), 6);
        // 검정(15) + 흰(0) → 회색 염료(8) → 털 7
        assert_eq!(lamb_color(15, 0, &mut r), 7);
        // 노랑(4) + 빨강(14) → 주황 염료(14) → 털 1
        assert_eq!(lamb_color(4, 14, &mut r), 1);
        // 조합 없는 짝(흰 + 흰, 검정 + 빨강)은 둘 중 하나
        assert_eq!(lamb_color(0, 0, &mut r), 0);
        let mut seen = [false; 2];
        for _ in 0..64 {
            match lamb_color(15, 14, &mut r) {
                15 => seen[0] = true,
                14 => seen[1] = true,
                c => panic!("부모 색이 아님 {c}"),
            }
        }
        assert!(seen[0] && seen[1]);
    }
}
