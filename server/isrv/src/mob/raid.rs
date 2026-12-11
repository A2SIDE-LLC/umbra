//! ---- raid1165 ---- 1.16.5 습격 (정품 Raid bhb · Raids bhd · Raider bhc · PathfindToRaidGoal awq · PatrollingMonster bdr ·
//! BAD_OMEN 효과 apw.E · HERO_OF_THE_VILLAGE apw.F · BellBlock bum · BellBlockEntity cch · ServerBossEvent aad). 1.16.5 서버에서만.
//!
//! 마을 판정(ServerLevel.isVillage aag.a_)은 poi.rs (주민 표 = 근사). 습격·습격자 상태는 thread_local (차원마다 Raids, eid 마다 Raider) —
//! 몹 틱(Ctx 만 있음)에서도 읽고 쓴다. 저장: `data/raids.dat` (정품 SavedData 꼴 {data:{NextAvailableID, Tick, Raids}}), 몹 NBT 는 정품 칸
//! (Wave · CanJoinRaid · RaidId · PatrolLeader · Patrolling · PatrolTarget).
//!
//! 보스 막대·나팔 소리·종 흔들기는 1.16 패킷을 직접 (v1165 raw16): ClientboundBossEventPacket 0x0C · ClientboundCustomSoundPacket 0x18 ·
//! ClientboundBlockEventPacket 0x0A.

use super::ai::Task;
use super::m16::{N16, T16};
use super::phys::DVec3;
use super::{dist_sq, Ctx, Fx, Kind, Mob};
use super::rand::JRand as JRandom;
use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use crate::server::Server;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

/// aqe 습격자 종류 (bhc 하위: 약탈자·변명자·소환사·환술사·마녀·파괴수)
pub fn is_raider(k: Kind) -> bool {
    matches!(k, Kind::Vindicator | Kind::Evoker | Kind::Illusioner | Kind::Witch | Kind::M16(N16::Pillager) | Kind::M16(N16::Ravager))
}

/// bdr.eN canBeLeader (마녀 beg·파괴수 bdv 는 거짓)
fn can_lead(k: Kind) -> bool {
    !matches!(k, Kind::Witch | Kind::M16(N16::Ravager))
}

/// bhc.eL getCelebrateSound
fn celebrate_sound(k: Kind) -> &'static str {
    match k {
        Kind::Vindicator => "entity.vindicator.celebrate",
        Kind::Evoker => "entity.evoker.celebrate",
        Kind::Witch => "entity.witch.celebrate",
        Kind::M16(N16::Ravager) => "entity.ravager.celebrate",
        Kind::Illusioner => "entity.illusioner.ambient",
        _ => "entity.pillager.celebrate",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ongoing,
    Victory,
    Loss,
    Stopped,
}

impl Status {
    fn name(self) -> &'static str {
        match self {
            Status::Ongoing => "ongoing",
            Status::Victory => "victory",
            Status::Loss => "loss",
            Status::Stopped => "stopped",
        }
    }
    fn of(s: &str) -> Status {
        match s.to_ascii_lowercase().as_str() {
            "victory" => Status::Victory,
            "loss" => Status::Loss,
            "stopped" => Status::Stopped,
            _ => Status::Ongoing,
        }
    }
}

/// 보스 막대 이름 (bhb.a·d·e · raiders_remaining)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarName {
    Raid,
    Remaining(i32),
    Victory,
    Defeat,
}

impl BarName {
    /// Component.Serializer 꼴 (style → extra → translate → with 순서)
    pub fn json(self) -> String {
        match self {
            BarName::Raid => r#"{"translate":"event.minecraft.raid"}"#.to_string(),
            BarName::Remaining(n) => format!(r#"{{"extra":[{{"text":" - "}},{{"translate":"event.minecraft.raid.raiders_remaining","with":["{n}"]}}],"translate":"event.minecraft.raid"}}"#),
            BarName::Victory => r#"{"extra":[{"text":" - "},{"translate":"event.minecraft.raid.victory"}],"translate":"event.minecraft.raid"}"#.to_string(),
            BarName::Defeat => r#"{"extra":[{"text":" - "},{"translate":"event.minecraft.raid.defeat"}],"translate":"event.minecraft.raid"}"#.to_string(),
        }
    }
}

/// aad ServerBossEvent (빨강 aok.a.c · 눈금 10 aok.b.c) 상태 — 보낼 일은 `pending` 에 쌓고 Server 가 있는 곳에서 내보냄
#[derive(Clone, Debug)]
pub struct Bar {
    pub uuid: u128,
    pub players: Vec<i32>,
    pub progress: f32,
    pub name: BarName,
    pub visible: bool,
    /// (플레이어 eid, 1.16 패킷)
    pending: Vec<(i32, Vec<u8>)>,
}

impl Bar {
    fn new(uuid: u128) -> Bar {
        Bar { uuid, players: vec![], progress: 0.0, name: BarName::Raid, visible: true, pending: vec![] }
    }
    fn head(&self, op: i32) -> Out {
        let mut o = Out::id(0x0C);
        o.i64((self.uuid >> 64) as i64).i64(self.uuid as i64).varint(op);
        o
    }
    fn add_pk(&self) -> Vec<u8> {
        let mut o = self.head(0);
        o.string(&self.name.json()).f32(self.progress).varint(2).varint(2).u8(0);
        o.0
    }
    fn send_all(&mut self, pk: Vec<u8>) {
        if self.visible {
            for &p in &self.players {
                self.pending.push((p, pk.clone()));
            }
        }
    }
    /// BossEvent.setPercent → 바뀌면 UPDATE_PCT
    fn set_progress(&mut self, v: f32) {
        if v != self.progress {
            self.progress = v;
            let mut o = self.head(2);
            o.f32(v);
            self.send_all(o.0);
        }
    }
    /// setName → 다르면 UPDATE_NAME
    fn set_name(&mut self, n: BarName) {
        if n != self.name {
            self.name = n;
            let mut o = self.head(3);
            o.string(&n.json());
            self.send_all(o.0);
        }
    }
    /// aad.d(boolean) setVisible: 바뀌면 모두에게 더하기/빼기
    fn set_visible(&mut self, v: bool) {
        if v != self.visible {
            self.visible = v;
            let pk = if v { self.add_pk() } else { self.head(1).0 };
            for &p in &self.players {
                self.pending.push((p, pk.clone()));
            }
        }
    }
    fn add_player(&mut self, eid: i32) {
        if !self.players.contains(&eid) {
            self.players.push(eid);
            if self.visible {
                let pk = self.add_pk();
                self.pending.push((eid, pk));
            }
        }
    }
    fn remove_player(&mut self, eid: i32) {
        if let Some(k) = self.players.iter().position(|&p| p == eid) {
            self.players.remove(k);
            if self.visible {
                let pk = self.head(1).0;
                self.pending.push((eid, pk));
            }
        }
    }
    /// aad.b removeAllPlayers
    fn remove_all(&mut self) {
        for p in std::mem::take(&mut self.players) {
            if self.visible {
                let pk = self.head(1).0;
                self.pending.push((p, pk));
            }
        }
    }
}

/// bhb Raid
#[derive(Clone, Debug)]
pub struct Raid {
    pub id: i32,
    pub started: bool,
    pub active: bool,
    pub ticks_active: i64,
    pub bad_omen: i32,
    pub groups: i32,
    /// t raidCooldownTicks (처음 300)
    pub cooldown: i32,
    /// s postRaidTicks
    pub post: i32,
    pub total_health: f32,
    pub num_groups: i32,
    pub status: Status,
    /// x celebrationTicks
    pub celebration: i32,
    pub center: (i32, i32, i32),
    pub heroes: Vec<u128>,
    pub spawn_pos: Option<(i32, i32, i32)>,
    /// g groupRaiderMap (파도 → eid)
    pub raiders: BTreeMap<i32, Vec<i32>>,
    /// f groupToLeaderMap
    pub leaders: BTreeMap<i32, i32>,
    pub bar: Bar,
    rng: JRandom,
}

/// bhb.a(aor) getNumGroups
pub fn num_groups(difficulty: u8) -> i32 {
    match difficulty {
        1 => 3,
        2 => 5,
        3 => 7,
        _ => 0,
    }
}

/// bhb.b 파도별 수 (RaiderType.spawnsPerWaveBeforeBonus) — 순서 = 정품 enum (변명자·소환사·약탈자·마녀·파괴수)
pub const WAVES: [(Kind, [i32; 8]); 5] = [
    (Kind::Vindicator, [0, 0, 2, 0, 1, 4, 2, 5]),
    (Kind::Evoker, [0, 0, 0, 0, 0, 1, 1, 2]),
    (Kind::M16(N16::Pillager), [0, 4, 3, 3, 4, 4, 4, 2]),
    (Kind::Witch, [0, 0, 0, 0, 3, 0, 0, 1]),
    (Kind::M16(N16::Ravager), [0, 0, 0, 1, 0, 1, 0, 2]),
];

impl Raid {
    fn new(id: i32, center: (i32, i32, i32), difficulty: u8, seed: i64) -> Raid {
        let mut rng = JRandom::new(seed);
        let uuid = ((rng.next_long() as u64 as u128) << 64) | rng.next_long() as u64 as u128;
        // UUID v4 꼴 (Mth.createInsecureUUID)
        let uuid = (uuid & !(0xF000u128 << 64)) | (0x4000u128 << 64);
        let uuid = (uuid & !(0xC000u128 << 48)) | (0x8000u128 << 48);
        Raid {
            id,
            started: false,
            active: true,
            ticks_active: 0,
            bad_omen: 0,
            groups: 0,
            cooldown: 300,
            post: 0,
            total_health: 0.0,
            num_groups: num_groups(difficulty),
            status: Status::Ongoing,
            celebration: 0,
            center,
            heroes: vec![],
            spawn_pos: None,
            raiders: BTreeMap::new(),
            leaders: BTreeMap::new(),
            bar: Bar::new(uuid),
            rng,
        }
    }
    fn read(t: &Compound, seed: i64) -> Raid {
        let mut r = Raid::new(t.int("Id") as i32, (t.int("CX") as i32, t.int("CY") as i32, t.int("CZ") as i32), 0, seed);
        r.started = t.boolean("Started");
        r.active = t.boolean("Active");
        r.ticks_active = t.int("TicksActive");
        r.bad_omen = t.int("BadOmenLevel") as i32;
        r.groups = t.int("GroupsSpawned") as i32;
        r.cooldown = t.int("PreRaidTicks") as i32;
        r.post = t.int("PostRaidTicks") as i32;
        r.total_health = t.float("TotalHealth") as f32;
        r.num_groups = t.int("NumGroups") as i32;
        r.status = Status::of(t.str("Status"));
        for h in t.list("HeroesOfTheVillage") {
            if let Tag::Ints(v) = h {
                if v.len() == 4 {
                    r.heroes.push(v.iter().fold(0u128, |a, &x| (a << 32) | x as u32 as u128));
                }
            }
        }
        r
    }
    /// bhb.a(md) save
    pub fn write(&self) -> Compound {
        let mut t = Compound::new();
        t.set("Id", Tag::Int(self.id));
        t.set("Started", Tag::Byte(self.started as i8));
        t.set("Active", Tag::Byte(self.active as i8));
        t.set("TicksActive", Tag::Long(self.ticks_active));
        t.set("BadOmenLevel", Tag::Int(self.bad_omen));
        t.set("GroupsSpawned", Tag::Int(self.groups));
        t.set("PreRaidTicks", Tag::Int(self.cooldown));
        t.set("PostRaidTicks", Tag::Int(self.post));
        t.set("TotalHealth", Tag::Float(self.total_health));
        t.set("NumGroups", Tag::Int(self.num_groups));
        t.set("Status", Tag::Str(self.status.name().into()));
        t.set("CX", Tag::Int(self.center.0));
        t.set("CY", Tag::Int(self.center.1));
        t.set("CZ", Tag::Int(self.center.2));
        t.set("HeroesOfTheVillage", Tag::List(11, self.heroes.iter().map(|&u| super::m16::uuid_tag(u)).collect()));
        t
    }
    pub fn is_over(&self) -> bool {
        matches!(self.status, Status::Victory | Status::Loss)
    }
    pub fn is_loss(&self) -> bool {
        self.status == Status::Loss
    }
    pub fn stopped(&self) -> bool {
        self.status == Status::Stopped
    }
    /// bhb.b isBetweenWaves
    pub fn between_waves(&self) -> bool {
        self.groups > 0 && self.alive() == 0 && self.cooldown > 0
    }
    /// bhb.r getTotalRaidersAlive
    pub fn alive(&self) -> i32 {
        self.raiders.values().map(|v| v.len() as i32).sum()
    }
    /// bhb.n stop
    fn stop(&mut self) {
        self.active = false;
        self.bar.remove_all();
        self.status = Status::Stopped;
    }
    fn has_bonus(&self) -> bool {
        self.bad_omen > 1
    }
    fn final_wave(&self) -> bool {
        self.groups == self.num_groups
    }
    fn spawned_bonus(&self) -> bool {
        self.groups > self.num_groups
    }
    /// bhb.A hasMoreWaves
    fn more_waves(&self) -> bool {
        if self.has_bonus() {
            !self.spawned_bonus()
        } else {
            !self.final_wave()
        }
    }
    /// bhb.E shouldSpawnBonusGroup
    fn bonus_now(&self) -> bool {
        self.final_wave() && self.alive() == 0 && self.has_bonus()
    }
    /// bhb.G shouldSpawnGroup
    fn should_spawn(&self) -> bool {
        self.cooldown == 0 && (self.groups < self.num_groups || self.bonus_now()) && self.alive() == 0
    }
    /// bhb.w getEnchantOdds
    pub fn enchant_odds(&self) -> f32 {
        match self.bad_omen {
            2 => 0.1,
            3 => 0.25,
            4 => 0.5,
            5 => 0.75,
            _ => 0.0,
        }
    }
    /// bhb.a(RaiderType, wave, bonus) getDefaultNumSpawns
    fn default_spawns(&self, k: usize, wave: i32, bonus: bool) -> i32 {
        let t = &WAVES[k].1;
        if bonus {
            t[self.num_groups.clamp(0, 7) as usize]
        } else {
            t[wave.clamp(0, 7) as usize]
        }
    }
    /// bhb.a(RaiderType, Random, wave, DifficultyInstance, bonus) getPotentialBonusSpawns
    fn bonus_spawns(&mut self, k: usize, wave: i32, difficulty: u8, bonus: bool) -> i32 {
        let easy = difficulty == 1;
        let normal = difficulty == 2;
        let n = match WAVES[k].0 {
            Kind::Witch => {
                if easy || wave <= 2 || wave == 4 {
                    return 0;
                }
                1
            }
            Kind::M16(N16::Pillager) | Kind::Vindicator => {
                if easy {
                    self.rng.next_int_n(2)
                } else if normal {
                    1
                } else {
                    2
                }
            }
            Kind::M16(N16::Ravager) => (!easy && bonus) as i32,
            _ => return 0,
        };
        if n > 0 {
            self.rng.next_int_n(n + 1)
        } else {
            0
        }
    }
    /// bhb.a(int, bhc, boolean) addWaveMob
    fn add_wave_mob(&mut self, wave: i32, eid: i32, health: f32, add_health: bool) -> bool {
        let set = self.raiders.entry(wave).or_default();
        if !set.contains(&eid) {
            set.push(eid);
        }
        if add_health {
            self.total_health += health;
        }
        true
    }
    /// bhb.a(bhc, boolean) removeFromRaid
    fn remove_raider(&mut self, eid: i32, wave: i32, health: f32, sub: bool) -> bool {
        let Some(set) = self.raiders.get_mut(&wave) else { return false };
        let Some(k) = set.iter().position(|&e| e == eid) else { return false };
        set.remove(k);
        if sub {
            self.total_health -= health;
        }
        true
    }
}

/// bhc Raider 쪽 상태 (eid 마다)
#[derive(Clone, Debug, Default)]
pub struct Raider {
    pub raid: Option<i32>,
    pub wave: i32,
    pub can_join: bool,
    /// bq ticksOutsideRaid
    pub outside: i32,
    /// 메타 15 IS_CELEBRATING
    pub celebrating: bool,
    /// bdr PatrolLeader · Patrolling · PatrolTarget
    pub leader: bool,
    pub patrolling: bool,
    pub patrol_target: Option<(i32, i32, i32)>,
    /// 마지막으로 본 몸 상태 (Raid 쪽 계산에 — 체력·자리·살았나·차원)
    pub health: f32,
    pub pos: (f64, f64, f64),
    pub alive: bool,
    pub dim: i32,
    pub no_action: i32,
    pub ticks: i32,
    pub uuid: u128,
}

#[derive(Default)]
pub struct Raids {
    pub list: BTreeMap<i32, Raid>,
    pub next_id: i32,
    pub tick: i32,
    pub loaded: bool,
}

thread_local! {
    static RAIDS: RefCell<HashMap<i32, Raids>> = RefCell::new(HashMap::new());
    static RAIDERS: RefCell<HashMap<i32, Raider>> = RefCell::new(HashMap::new());
}

pub fn with_raids<R>(dim: i32, f: impl FnOnce(&mut Raids) -> R) -> R {
    RAIDS.with(|m| {
        let mut m = m.borrow_mut();
        let r = m.entry(dim).or_insert_with(|| Raids { next_id: 1, ..Default::default() });
        f(r)
    })
}

pub fn raider(eid: i32) -> Option<Raider> {
    RAIDERS.with(|m| m.borrow().get(&eid).cloned())
}

fn raider_mut<R>(eid: i32, f: impl FnOnce(&mut Raider) -> R) -> R {
    RAIDERS.with(|m| f(m.borrow_mut().entry(eid).or_default()))
}

thread_local! {
    /// joinRaid 안 (finalizeSpawn 이유 EVENT)
    static EVENT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn in_event() -> bool {
    EVENT.with(|e| e.get())
}

/// 아직 세계에 안 든 몹(eid 0)의 칸을 새 eid 로
pub fn adopt(eid: i32) {
    RAIDERS.with(|m| {
        let mut m = m.borrow_mut();
        if let Some(r) = m.remove(&0) {
            m.insert(eid, r);
        }
    });
}

/// 시험용
#[cfg(test)]
pub fn clear() {
    RAIDS.with(|m| m.borrow_mut().clear());
    RAIDERS.with(|m| m.borrow_mut().clear());
}

/// bhc.fb hasActiveRaid
fn active_raid_of(dim: i32, eid: i32) -> Option<(i32, (i32, i32, i32), Status)> {
    let r = raider(eid)?;
    let id = r.raid?;
    with_raids(dim, |rs| rs.list.get(&id).filter(|x| x.active).map(|x| (x.id, x.center, x.status)))
}

/// aag.b_ getRaidAt: 9216 (=96²) 안 가장 가까운 활성 습격
pub fn raid_at(dim: i32, p: (i32, i32, i32)) -> Option<i32> {
    with_raids(dim, |rs| {
        let mut best = None;
        let mut bd = 9216.0;
        for r in rs.list.values() {
            let d = super::poi::dist_sqr(r.center, p);
            if r.active && d < bd {
                best = Some(r.id);
                bd = d;
            }
        }
        best
    })
}

// ───────── 파일 ─────────

fn file_name(dim: i32) -> &'static str {
    // bhd.a(chd) "raids" + 차원 꼬리표 (겉 "", 엔드 "_end", 네더 "_nether" — 네더는 hasRaids 거짓이라 안 씀)
    match dim {
        1 => "raids_end.dat",
        -1 => "raids_nether.dat",
        _ => "raids.dat",
    }
}

fn ensure_loaded(srv: &mut Server) {
    let dim = srv.world.dim;
    if with_raids(dim, |r| r.loaded) {
        return;
    }
    let path = srv.level.dir.join("data").join(file_name(dim));
    let seed = srv.mobs.rng().next_long();
    with_raids(dim, |rs| {
        rs.loaded = true;
        let Ok(bytes) = std::fs::read(&path) else { return };
        let Ok(root) = crate::nbt::read_gzip(&bytes) else { return };
        let d = root.compound("data").cloned().unwrap_or(root);
        rs.next_id = d.int("NextAvailableID") as i32;
        rs.tick = d.int("Tick") as i32;
        for (k, t) in d.list("Raids").iter().filter_map(|t| t.compound()).enumerate() {
            let r = Raid::read(t, seed ^ k as i64);
            rs.list.insert(r.id, r);
        }
    });
}

/// bhd.b(md) + SavedData (DataVersion) — 서버 저장 때
pub fn save(srv: &mut Server) {
    if !crate::flat::on() {
        return;
    }
    let dim = srv.world.dim;
    let Some(data) = with_raids(dim, |rs| {
        if !rs.loaded && rs.list.is_empty() {
            return None;
        }
        let mut d = Compound::new();
        d.set("NextAvailableID", Tag::Int(rs.next_id));
        d.set("Tick", Tag::Int(rs.tick));
        d.set("Raids", Tag::List(10, rs.list.values().map(|r| Tag::Compound(r.write())).collect()));
        Some(d)
    }) else {
        return;
    };
    let mut root = Compound::new();
    root.set("data", Tag::Compound(data));
    root.set("DataVersion", Tag::Int(2586));
    let dir = srv.level.dir.join("data");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(b) = crate::nbt::write_gzip(&root) {
        let _ = std::fs::write(dir.join(file_name(dim)), b);
    }
}

// ───────── 마을·주민 ─────────

fn villagers(srv: &Server) -> Vec<(f64, f64, f64)> {
    srv.mobs.list.iter().filter(|m| m.kind == Kind::Villager && !m.removed && m.alive()).map(|m| (m.b.pos.x, m.b.pos.y, m.b.pos.z)).collect()
}

pub fn is_village(srv: &Server, p: (i32, i32, i32)) -> bool {
    super::poi::is_village(&srv.world, &villagers(srv), p)
}

/// 몹 틱에서 (Ctx) — 주민 자리는 ents 에서
fn is_village_c(c: &Ctx, p: (i32, i32, i32)) -> bool {
    let v: Vec<(f64, f64, f64)> = c.ents.iter().filter(|e| e.kind == Some(Kind::Villager) && e.alive).map(|e| (e.pos.x, e.pos.y, e.pos.z)).collect();
    super::poi::is_village(c.w, &v, p)
}

// ───────── 나쁜 징조 ─────────

/// apw.E BadOmenMobEffect.applyEffectTick (틱마다 — isDurationEffectTick 늘 참): 관전 아님 · 평화로움 아님 · 마을이면 Raids.createOrExtendRaid
pub fn bad_omen_tick(srv: &mut Server, i: usize) {
    if !crate::flat::on() || srv.players[i].mode == 3 || srv.level.difficulty() == 0 {
        return;
    }
    let p = (srv.players[i].x.floor() as i32, srv.players[i].y.floor() as i32, srv.players[i].z.floor() as i32);
    if is_village(srv, p) {
        create_or_extend(srv, i);
    }
}

/// bhd.a(aah) createOrExtendRaid
pub fn create_or_extend(srv: &mut Server, i: usize) -> Option<i32> {
    if srv.players[i].mode == 3 || srv.level.rule_bool("disableRaids") {
        return None;
    }
    // chd.j hasRaids: 겉세계·엔드
    if srv.world.dim == -1 {
        return None;
    }
    ensure_loaded(srv);
    let dim = srv.world.dim;
    let pp = (srv.players[i].x.floor() as i32, srv.players[i].y.floor() as i32, srv.players[i].z.floor() as i32);
    // 64 안 차 있는 관심 지점(아무 종류)의 평균 → 중심, 없으면 플레이어 자리
    let vs = villagers(srv);
    let pts: Vec<(i32, i32, i32)> = super::poi::in_range(&srv.world, pp, 64, |k| k != super::poi::Poi::Hive).into_iter().map(|(p, _)| p).filter(|p| super::poi::occupied(&vs, *p)).collect();
    let center = if pts.is_empty() {
        pp
    } else {
        let n = pts.len() as f64;
        let (sx, sy, sz) = pts.iter().fold((0.0, 0.0, 0.0), |a, p| (a.0 + p.0 as f64, a.1 + p.1 as f64, a.2 + p.2 as f64));
        ((sx / n).floor() as i32, (sy / n).floor() as i32, (sz / n).floor() as i32)
    };
    let diff = srv.level.difficulty();
    let seed = srv.mobs.rng().next_long();
    let id = match raid_at(dim, center) {
        Some(id) => id,
        None => with_raids(dim, |rs| {
            rs.next_id += 1;
            let id = rs.next_id;
            rs.list.insert(id, Raid::new(id, center, diff, seed));
            id
        }),
    };
    let (started, omen) = with_raids(dim, |rs| rs.list.get(&id).map(|r| (r.started, r.bad_omen)).unwrap_or((false, 0)));
    let eid = srv.players[i].eid;
    let mut go = false;
    if !started || omen < 5 {
        go = true;
    } else {
        crate::potion::remove(srv, i, 31);
        entity_event(srv, i, eid, 43);
    }
    if go {
        // bhb.a(bfw) absorbBadOmen: 단계 += 세기 + 1 (0..5) · 효과 지움
        let amp = crate::potion::active(srv, i).into_iter().find(|e| e.id == 31).map(|e| e.amp);
        with_raids(dim, |rs| {
            if let Some(r) = rs.list.get_mut(&id) {
                if let Some(a) = amp {
                    r.bad_omen = (r.bad_omen + a + 1).clamp(0, 5);
                }
            }
        });
        crate::potion::remove(srv, i, 31);
        entity_event(srv, i, eid, 43);
        let first = with_raids(dim, |rs| rs.list.get(&id).is_some_and(|r| r.groups > 0));
        if !first {
            srv.add_stat(i, "stat.raidTrigger", 1);
        }
    }
    Some(id)
}

/// ClientboundEntityEventPacket (1.8 S1A — 43 = 나쁜 징조 입자, 1.16 클라만 앎) — bhd.a: 그 플레이어에게만 (connection.send)
fn entity_event(srv: &Server, i: usize, eid: i32, ev: i8) {
    let mut o = Out::id(0x1A);
    o.i32(eid).i8(ev);
    srv.players[i].conn.send(o);
}

// ───────── 틱 ─────────

/// bhd.a tick (차원 틱마다, 1.16.5 서버만)
pub fn tick(srv: &mut Server) {
    if !crate::flat::on() || srv.world.dim == -1 {
        return;
    }
    ensure_loaded(srv);
    sync_raiders(srv);
    bell_tick(srv);
    let dim = srv.world.dim;
    let disable = srv.level.rule_bool("disableRaids");
    let ids: Vec<i32> = with_raids(dim, |rs| {
        rs.tick += 1;
        rs.list.keys().copied().collect()
    });
    for id in ids {
        if disable {
            with_raids(dim, |rs| rs.list.get_mut(&id).map(|r| r.stop()));
        }
        if with_raids(dim, |rs| rs.list.get(&id).is_some_and(|r| r.stopped())) {
            flush_bar(srv, id);
            with_raids(dim, |rs| rs.list.remove(&id));
            continue;
        }
        raid_tick(srv, id);
        flush_bar(srv, id);
    }
    // 죽거나 사라진 습격자 정리 (몹 목록에 없는 eid)
    let live: std::collections::HashSet<i32> = srv.mobs.list.iter().filter(|m| !m.removed).map(|m| m.eid).collect();
    RAIDERS.with(|m| m.borrow_mut().retain(|e, r| live.contains(e) || r.dim != dim));
}

/// 몸 상태를 Raider 표에 (Raid 계산이 몹 목록을 안 뒤지게)
fn sync_raiders(srv: &Server) {
    let dim = srv.world.dim;
    RAIDERS.with(|t| {
        let mut t = t.borrow_mut();
        for m in srv.mobs.list.iter().filter(|m| is_raider(m.kind)) {
            let r = t.entry(m.eid).or_default();
            r.health = m.health;
            r.pos = (m.b.pos.x, m.b.pos.y, m.b.pos.z);
            r.alive = m.alive() && !m.removed;
            r.dim = dim;
            r.no_action = m.entity_age;
            r.ticks = m.ticks;
            r.uuid = m.uuid;
        }
    });
}

fn flush_bar(srv: &Server, id: i32) {
    let dim = srv.world.dim;
    let pend = with_raids(dim, |rs| rs.list.get_mut(&id).map(|r| std::mem::take(&mut r.bar.pending)).unwrap_or_default());
    for (eid, pk) in pend {
        if let Some(p) = srv.players.iter().find(|p| p.eid == eid) {
            p.conn.send(crate::v1165::wire::raw16(Out(pk)));
        }
    }
}

/// bhb.o tick
fn raid_tick(srv: &mut Server, id: i32) {
    let dim = srv.world.dim;
    let Some(mut r) = with_raids(dim, |rs| rs.list.remove(&id)) else { return };
    raid_tick_inner(srv, &mut r);
    with_raids(dim, |rs| rs.list.insert(id, r));
}

fn raid_tick_inner(srv: &mut Server, r: &mut Raid) {
    if r.stopped() {
        return;
    }
    if r.status == Status::Ongoing {
        let was = r.active;
        // aag.C hasChunkAt
        r.active = srv.world.is_loaded(r.center.0 >> 4, r.center.2 >> 4);
        if srv.level.difficulty() == 0 {
            r.stop();
            return;
        }
        if was != r.active {
            r.bar.set_visible(r.active);
        }
        if !r.active {
            return;
        }
        if !is_village(srv, r.center) {
            move_center(srv, r);
        }
        if !is_village(srv, r.center) {
            if r.groups > 0 {
                r.status = Status::Loss;
            } else {
                r.stop();
            }
        }
        r.ticks_active += 1;
        if r.ticks_active >= 48000 {
            r.stop();
            return;
        }
        let alive = r.alive();
        if alive == 0 && r.more_waves() {
            if r.cooldown <= 0 {
                if r.cooldown == 0 && r.groups > 0 {
                    r.cooldown = 300;
                    r.bar.set_name(BarName::Raid);
                    return;
                }
            } else {
                let has = r.spawn_pos.is_some();
                let mut find = !has && r.cooldown % 5 == 0;
                // isPositionEntityTicking (청크가 올라와 있음)
                if let Some(p) = r.spawn_pos {
                    if !srv.world.is_loaded(p.0 >> 4, p.2 >> 4) {
                        find = true;
                    }
                }
                if find {
                    // 정품도 「< 40 이면 2」 갈래가 「< 100」 뒤라 닿지 않음
                    let k = if r.cooldown < 100 { 1 } else { 0 };
                    r.spawn_pos = valid_spawn(srv, r, k);
                }
                if r.cooldown == 300 || r.cooldown % 20 == 0 {
                    update_players(srv, r);
                }
                r.cooldown -= 1;
                r.bar.set_progress(((300 - r.cooldown) as f32 / 300.0).clamp(0.0, 1.0));
            }
        }
        if r.ticks_active % 20 == 0 {
            update_players(srv, r);
            update_raiders(srv, r);
            let n = r.alive();
            if n > 0 && n <= 2 {
                r.bar.set_name(BarName::Remaining(n));
            } else {
                r.bar.set_name(BarName::Raid);
            }
        }
        let mut horn = false;
        let mut tries = 0;
        while r.should_spawn() {
            let pos = r.spawn_pos.or_else(|| find_spawn(srv, r, tries, 20));
            match pos {
                Some(p) => {
                    r.started = true;
                    spawn_group(srv, r, p);
                    if !horn {
                        play_horn(srv, r, p);
                        horn = true;
                    }
                }
                None => tries += 1,
            }
            if tries > 3 {
                r.stop();
                break;
            }
        }
        if r.started && !r.more_waves() && alive == 0 {
            if r.post < 40 {
                r.post += 1;
            } else {
                r.status = Status::Victory;
                let heroes = r.heroes.clone();
                let amp = (r.bad_omen - 1).max(0);
                for u in heroes {
                    if let Some(i) = srv.players.iter().position(|p| p.uuid == u && p.joined && p.mode != 3) {
                        // 영웅 효과 48000 틱 · 세기 나쁜 징조−1 · ambient 끔 · 입자 끔 · 아이콘 (보이지 않는 효과 — isrv Effect 에 아이콘 칸 없음, 와이어가 켬)
                        crate::potion::add(srv, i, crate::potion::Effect { id: 32, amp, dur: 48000, ambient: false, particles: false });
                        srv.add_stat(i, "stat.raidWin", 1);
                    } else if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.uuid == u && !m.removed) {
                        super::effects::add(m, crate::potion::Effect { id: 32, amp, dur: 48000, ambient: false, particles: false });
                    }
                }
            }
        }
    } else if r.is_over() {
        r.celebration += 1;
        if r.celebration >= 600 {
            r.stop();
            return;
        }
        if r.celebration % 20 == 0 {
            update_players(srv, r);
            r.bar.set_visible(true);
            if r.status == Status::Victory {
                r.bar.set_progress(0.0);
                r.bar.set_name(BarName::Victory);
            } else {
                r.bar.set_name(BarName::Defeat);
            }
        }
    }
}

/// bhb.z moveRaidCenterToNearbyVillageSection: 구역 거리 2 안 마을 구역 중 그 구역 가운데가 중심에 가장 가까운 것
fn move_center(srv: &Server, r: &mut Raid) {
    let s = super::poi::section(r.center);
    let vs = villagers(srv);
    let mut best: Option<((i32, i32, i32), f64)> = None;
    for dx in -2..=2 {
        for dy in -2..=2 {
            for dz in -2..=2 {
                let (sx, sy, sz) = (s.0 + dx, s.1 + dy, s.2 + dz);
                if !(0..16).contains(&sy) {
                    continue;
                }
                let c = (sx * 16 + 8, sy * 16 + 8, sz * 16 + 8);
                if !super::poi::is_village(&srv.world, &vs, c) {
                    continue;
                }
                let d = super::poi::dist_sqr(c, r.center);
                if best.is_none_or(|(_, b)| d < b) {
                    best = Some((c, d));
                }
            }
        }
    }
    if let Some((c, _)) = best {
        r.center = c;
    }
}

/// bhb.y updatePlayers: 살아 있고 그 자리 습격(getRaidAt)이 이것인 플레이어
fn update_players(srv: &Server, r: &mut Raid) {
    let dim = srv.world.dim;
    let want: Vec<i32> = srv
        .players
        .iter()
        .filter(|p| p.joined && !p.dead && {
            let pp = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
            // getRaidAt: 다른 습격이 더 가까우면 그쪽 — 이 습격은 지금 표에서 빠져 있으니 거리만 비교
            let d = super::poi::dist_sqr(r.center, pp);
            d < 9216.0 && raid_at(dim, pp).is_none_or(|o| with_raids(dim, |rs| rs.list.get(&o).is_none_or(|x| super::poi::dist_sqr(x.center, pp) >= d)))
        })
        .map(|p| p.eid)
        .collect();
    let have = r.bar.players.clone();
    for &e in &want {
        if !have.contains(&e) {
            r.bar.add_player(e);
        }
    }
    for e in have {
        if !want.contains(&e) {
            r.bar.remove_player(e);
        }
    }
}

/// bhb.F updateRaiders (20 틱마다)
fn update_raiders(srv: &Server, r: &mut Raid) {
    let dim = srv.world.dim;
    let mut gone = Vec::new();
    for (&wave, set) in &r.raiders {
        for &e in set {
            let Some(rd) = raider(e) else {
                gone.push((e, wave));
                continue;
            };
            let p = (rd.pos.0.floor() as i32, rd.pos.1.floor() as i32, rd.pos.2.floor() as i32);
            let cd = ((r.center.0 as f64 + 0.5 - p.0 as f64).powi(2) + (r.center.1 as f64 + 0.5 - p.1 as f64).powi(2) + (r.center.2 as f64 + 0.5 - p.2 as f64).powi(2)).max(0.0);
            let exists = srv.mobs.list.iter().any(|m| m.eid == e && !m.removed);
            if !exists || !rd.alive || rd.dim != dim || cd >= 12544.0 {
                gone.push((e, wave));
            } else if rd.ticks > 600 {
                if !is_village(srv, p) && rd.no_action > 2400 {
                    raider_mut(e, |x| x.outside += 1);
                }
                if raider(e).is_some_and(|x| x.outside >= 30) {
                    gone.push((e, wave));
                }
            }
        }
    }
    for (e, wave) in gone {
        let h = raider(e).map(|x| x.health).unwrap_or(0.0);
        if r.remove_raider(e, wave, h, true) {
            raider_mut(e, |x| x.raid = None);
            update_bar(r);
        }
    }
}

/// bhb.p updateBossbar
fn update_bar(r: &mut Raid) {
    let h = raider_health(r);
    let v = if r.total_health > 0.0 { (h / r.total_health).clamp(0.0, 1.0) } else { 0.0 };
    r.bar.set_progress(v);
}

fn raider_health(r: &Raid) -> f32 {
    r.raiders.values().flatten().map(|&e| raider(e).map(|x| x.health).unwrap_or(0.0)).sum()
}

/// bhb.d(int) getValidSpawnPos: 3 번
fn valid_spawn(srv: &mut Server, r: &Raid, k: i32) -> Option<(i32, i32, i32)> {
    (0..3).find_map(|_| find_spawn(srv, r, k, 1))
}

/// bhb.a(int, int) findRandomSpawnPos
fn find_spawn(srv: &mut Server, r: &Raid, outer: i32, tries: i32) -> Option<(i32, i32, i32)> {
    let mult = if outer == 0 { 2 } else { 2 - outer };
    for _ in 0..tries {
        let a = srv.mobs.rng().next_float() * std::f32::consts::PI * 2.0;
        let x = r.center.0 + (a.cos() * 32.0 * mult as f32).floor() as i32 + srv.mobs.rng().next_int_n(5);
        let z = r.center.2 + (a.sin() * 32.0 * mult as f32).floor() as i32 + srv.mobs.rng().next_int_n(5);
        // chn.a.b WORLD_SURFACE 높이 (isrv 높이표 — 빛 막는 블록 기준, 미확인 차이: 유리·잎)
        let y = srv.world.chunks.get(&(x >> 4, z >> 4)).map(|c| c.height[(((z & 15) << 4) | (x & 15)) as usize]).unwrap_or(-1);
        if y < 0 {
            continue;
        }
        let p = (x, y, z);
        let loaded = (-10..=10).step_by(10).all(|dx| (-10..=10).step_by(10).all(|dz| srv.world.is_loaded((x + dx) >> 4, (z + dz) >> 4)));
        if (!is_village(srv, p) || outer >= 2) && loaded && spawn_ok(srv, p) {
            return Some(p);
        }
    }
    None
}

/// NaturalSpawner.isSpawnPositionOk(ON_GROUND, 파괴수) 근사: 아래 단단한 칸 · 자리·위 칸 비어 있고 액체 아님 — 또는 아래 눈 층 + 자리 공기
fn spawn_ok(srv: &Server, p: (i32, i32, i32)) -> bool {
    let below = srv.world.get(p.0, p.1 - 1, p.2);
    let row = |raw: u16| crate::block::row(raw >> 4);
    let empty = |raw: u16| { let r = row(raw); !r.blocks_move && !r.liquid };
    let solid = { let r = row(below); r.solid && !r.liquid } && below >> 4 != 7;
    (solid && empty(srv.world.get(p.0, p.1, p.2)) && empty(srv.world.get(p.0, p.1 + 1, p.2))) || (below >> 4 == 78 && srv.world.get(p.0, p.1, p.2) >> 4 == 0)
}

/// bhb.a(fx) playSound: 각 플레이어에게 그 방향 13 칸 자리에서 나팔 (64 안이거나 막대에 있으면)
fn play_horn(srv: &Server, r: &Raid, p: (i32, i32, i32)) {
    for pl in srv.players.iter().filter(|q| q.joined) {
        let (px, pz) = (pl.x, pl.z);
        let (tx, tz) = (p.0 as f64, p.2 as f64);
        let f = (((tx - px) * (tx - px) + (tz - pz) * (tz - pz)) as f32).sqrt();
        let (x, z) = if f > 0.0 {
            (px + (13.0 / f) as f64 * (tx - px), pz + (13.0 / f) as f64 * (tz - pz))
        } else {
            (px, pz)
        };
        if f <= 64.0 || r.bar.players.contains(&pl.eid) {
            // ClientboundSoundPacket 0x51 (등록 소리 번호 event.raid.horn 679 · NEUTRAL 6 · ×8 · 64 · 1) — 정품 실측 sid 679
            let mut o = Out::id(0x51);
            o.varint(679).varint(6).i32((x * 8.0) as i32).i32((pl.y * 8.0) as i32).i32((z * 8.0) as i32).f32(64.0).f32(1.0);
            pl.conn.send(crate::v1165::wire::raw16(o));
        }
    }
}

/// bhb.b(fx) spawnGroup
fn spawn_group(srv: &mut Server, r: &mut Raid, p: (i32, i32, i32)) {
    let mut has_leader = false;
    let wave = r.groups + 1;
    r.total_health = 0.0;
    let diff = srv.level.difficulty();
    let bonus = r.bonus_now();
    for k in 0..WAVES.len() {
        let n = r.default_spawns(k, wave, bonus) + r.bonus_spawns(k, wave, diff, bonus);
        let mut ravagers = 0;
        for _ in 0..n {
            let kind = WAVES[k].0;
            let mut m = Mob::new(kind, p.0 as f64 + 0.5, p.1 as f64 + 1.0, p.2 as f64 + 0.5, srv.mobs.rng().next_long());
            let lead = !has_leader && can_lead(kind);
            let eid = join_raid_new(srv, r, wave, &mut m, p);
            if lead {
                has_leader = true;
                set_leader(srv, r, wave, eid);
            }
            if kind == Kind::M16(N16::Ravager) {
                let rider = if wave == num_groups(2) {
                    Some(Kind::M16(N16::Pillager))
                } else if wave >= num_groups(3) {
                    Some(if ravagers == 0 { Kind::Evoker } else { Kind::Vindicator })
                } else {
                    None
                };
                ravagers += 1;
                if let Some(rk) = rider {
                    let mut rm = Mob::new(rk, p.0 as f64 + 0.5, p.1 as f64 + 1.0, p.2 as f64 + 0.5, srv.mobs.rng().next_long());
                    let re = join_raid_new(srv, r, wave, &mut rm, p);
                    if srv.mobs.list.iter().any(|m| m.eid == re) && srv.mobs.list.iter().any(|m| m.eid == eid) {
                        super::mount(srv, re, eid);
                    }
                }
            }
        }
    }
    r.spawn_pos = None;
    r.groups += 1;
    update_bar(r);
}

/// bhb.a(int, bhc, fx, false) joinRaid (새 몹): 파도에 넣고 · 습격 · 자리 · finalizeSpawn(EVENT) · 습격 강화 · 땅 · 세계에. eid
fn join_raid_new(srv: &mut Server, r: &mut Raid, wave: i32, m: &mut Mob, p: (i32, i32, i32)) -> i32 {
    m.place(p.0 as f64 + 0.5, p.1 as f64 + 1.0, p.2 as f64 + 0.5, 0.0, 0.0);
    EVENT.with(|e| e.set(true));
    super::spawn::on_initial_spawn(srv, m);
    EVENT.with(|e| e.set(false));
    // finalizeSpawn(EVENT): bdr 의 6% 대장은 EVENT 면 안 됨 — initial_spawn 이 세운 것 지움
    let health = m.health;
    let mut mm = std::mem::replace(m, Mob::new(m.kind, 0.0, 0.0, 0.0, 0));
    apply_buffs(r, wave, &mut mm);
    mm.b.on_ground = true;
    mm.persistent = true;
    let eid = super::add(srv, mm);
    RAIDERS.with(|t| {
        let mut t = t.borrow_mut();
        let x = t.entry(eid).or_default();
        x.leader = false;
        x.raid = Some(r.id);
        x.wave = wave;
        x.can_join = true;
        x.outside = 0;
        x.health = health;
        x.alive = true;
        x.dim = srv.world.dim;
    });
    r.add_wave_mob(wave, eid, health, true);
    eid
}

/// bhb.a(int, bhc) setLeader: 머리에 불길한 깃발, 떨굼 2.0
fn set_leader(srv: &mut Server, r: &mut Raid, wave: i32, eid: i32) {
    r.leaders.insert(wave, eid);
    raider_mut(eid, |x| {
        x.leader = true;
        x.patrolling = true;
    });
    if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
        m.equipment[4] = Some(ominous_banner());
        m.drop_chances[4] = 2.0;
        m.meta_dirty = true;
    }
}

/// 1.16.5 쇠뇌 확장 마법 ID (v1165/item.rs ENCH · bow/ranged16.rs 와 동일)
pub(crate) const ENCH_MULTISHOT: i16 = 72;
pub(crate) const ENCH_QUICK_CHARGE: i16 = 73;

/// bhc.a(int, boolean) applyRaidBuffs: 약탈자 bdt (확률 getEnchantOdds — 쇠뇌 + 빠른 장전 1·2 · 다중 발사) · 변명자 bef (철 도끼 + 확률로 날카로움 1·2)
pub(crate) fn apply_buffs(r: &mut Raid, wave: i32, m: &mut Mob) {
    let odds = r.enchant_odds();
    match m.kind {
        Kind::M16(N16::Pillager) => {
            if m.rng.next_float() <= odds {
                if let Some(cb) = crate::flat::item_named("crossbow") {
                    let mut it = Item::new(cb.id as i16, 1, 0);
                    let mut en = vec![];
                    if wave > num_groups(2) {
                        en.push((ENCH_QUICK_CHARGE, 2));
                    } else if wave > num_groups(1) {
                        en.push((ENCH_QUICK_CHARGE, 1));
                    }
                    en.push((ENCH_MULTISHOT, 1));
                    set_ench(&mut it, &en);
                    m.equipment[0] = Some(it);
                }
            }
        }
        Kind::Vindicator => {
            let mut axe = Item::new(258, 1, 0);
            let lvl = if wave > num_groups(2) { 2 } else { 1 };
            if m.rng.next_float() <= odds {
                set_ench(&mut axe, &[(16, lvl)]);
            }
            m.equipment[0] = Some(axe);
        }
        _ => {}
    }
}

/// 1.8 꼴 ench 목록 (id 는 isrv 번호 — 다중 발사 72 · 빠른 장전 73 은 v1165/item.rs ENCH 와 동일)
fn set_ench(it: &mut Item, en: &[(i16, i16)]) {
    let mut tag = it.tag.clone().unwrap_or_default();
    let list: Vec<Tag> = en
        .iter()
        .map(|&(id, lvl)| {
            let mut c = Compound::new();
            c.set("id", Tag::Short(id));
            c.set("lvl", Tag::Short(lvl));
            Tag::Compound(c)
        })
        .collect();
    tag.set("ench", Tag::List(10, list));
    it.tag = Some(tag);
}

/// bhb.s getLeaderBannerInstance: 흰 깃발 + 무늬 8 + HideFlags 32 + 이름 block.minecraft.ominous_banner (금색).
/// 1.8 깃발 425 손상값 15 = 흰색, 무늬 색은 1.8 염료 번호(15 − 1.16 색). 무늬: mr 청록 · bs 회백 · cs 회색 · bo 회백 · ms 검정 · hh 회백 · mc 회백 · bo 검정
pub fn ominous_banner() -> Item {
    let mut it = Item::new(425, 1, 15);
    let pats: [(&str, i32); 8] = [("mr", 9), ("bs", 8), ("cs", 7), ("bo", 8), ("ms", 15), ("hh", 8), ("mc", 8), ("bo", 15)];
    let mut be = Compound::new();
    be.set(
        "Patterns",
        Tag::List(
            10,
            pats.iter()
                .map(|(p, c16)| {
                    let mut c = Compound::new();
                    c.set("Pattern", Tag::Str((*p).into()));
                    c.set("Color", Tag::Int(15 - c16));
                    Tag::Compound(c)
                })
                .collect(),
        ),
    );
    let mut tag = Compound::new();
    tag.set("BlockEntityTag", Tag::Compound(be));
    tag.set("HideFlags", Tag::Int(32));
    let mut d = Compound::new();
    d.set("Name", Tag::Str(r#"{"color":"gold","translate":"block.minecraft.ominous_banner"}"#.into()));
    tag.set("display", Tag::Compound(d));
    it.tag = Some(tag);
    it
}

/// bmb.b(a, b) 같은 아이템 (불길한 깃발인가)
pub fn is_ominous(it: &Item) -> bool {
    it.id == 425 && it.tag.as_ref().and_then(|t| t.compound("display")).is_some_and(|d| d.str("Name").contains("block.minecraft.ominous_banner"))
}

// ───────── 습격자 ─────────

/// 습격자 goal 더하기 (bhc.o — 1.16.5 서버에서, 종류 setup 다음): 3 awq PathfindToRaidGoal · 4 bhc.d(1.05, 1) 마을 지나기 · 5 bhc.c 축하
pub fn add_tasks(m: &mut Mob) {
    if !crate::flat::on() || !is_raider(m.kind) {
        return;
    }
    m.tasks.add(3, Task::M16(T16::Raid(RaidTask::Pathfind)));
    m.tasks.add(4, Task::M16(T16::Raid(RaidTask::Village { target: None, visited: vec![], stuck: false })));
    m.tasks.add(5, Task::M16(T16::Raid(RaidTask::Celebrate)));
}

#[derive(Clone, Debug)]
pub enum RaidTask {
    /// awq PathfindToRaidGoal
    Pathfind,
    /// bhc.d RaiderMoveThroughVillageGoal (집 지점 = 침대 머리)
    Village { target: Option<(i32, i32, i32)>, visited: Vec<(i32, i32, i32)>, stuck: bool },
    /// bhc.c RaiderCelebration
    Celebrate,
}

pub fn mutex(_t: &RaidTask) -> u32 {
    1
}

fn bpos(m: &Mob) -> (i32, i32, i32) {
    (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32)
}

pub fn should(t: &mut RaidTask, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) -> bool {
    let raid = active_raid_of(c.w.dim, m.eid);
    match t {
        RaidTask::Pathfind => m.attack_target.is_none() && m.riding.is_none() && raid.is_some_and(|r| !matches!(r.2, Status::Victory | Status::Loss)) && !is_village_c(c, bpos(m)),
        RaidTask::Village { target, visited, .. } => {
            if visited.len() > 2 {
                visited.remove(0);
            }
            if !raid.is_some_and(|r| !matches!(r.2, Status::Victory | Status::Loss)) || m.attack_target.is_some() {
                return false;
            }
            // azo.a(home, 안 간 곳, ANY, 48, 무작위) getRandom
            let me = bpos(m);
            let homes: Vec<(i32, i32, i32)> = super::poi::in_range(c.w, me, 48, |k| k == super::poi::Poi::Home).into_iter().map(|(p, _)| p).filter(|p| !visited.contains(p)).collect();
            if homes.is_empty() {
                return false;
            }
            let k = m.rng.next_int_n(homes.len() as i32) as usize;
            *target = Some(homes[k]);
            true
        }
        RaidTask::Celebrate => {
            // bhc.c.a: 살았고 대상 없고 습격이 졌을 때 (isLoss)
            m.alive() && m.attack_target.is_none() && raider(m.eid).and_then(|x| x.raid).is_some_and(|id| with_raids(c.w.dim, |rs| rs.list.get(&id).is_some_and(|r| r.is_loss())))
        }
    }
}

pub fn cont(t: &mut RaidTask, m: &mut Mob, c: &Ctx) -> bool {
    let raid = active_raid_of(c.w.dim, m.eid);
    match t {
        RaidTask::Pathfind => raid.is_some_and(|r| !matches!(r.2, Status::Victory | Status::Loss)) && !is_village_c(c, bpos(m)),
        RaidTask::Village { target, stuck, .. } => {
            if m.nav.no_path() {
                return false;
            }
            let Some(h) = *target else { return false };
            let d = m.b.width as f64 + 1.0;
            let near = (h.0 as f64 + 0.5 - m.b.pos.x).powi(2) + (h.1 as f64 + 0.5 - m.b.pos.y).powi(2) + (h.2 as f64 + 0.5 - m.b.pos.z).powi(2) < d * d;
            m.attack_target.is_none() && !near && !*stuck
        }
        RaidTask::Celebrate => should(t, m, c, &mut vec![]),
    }
}

pub fn start(t: &mut RaidTask, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) {
    match t {
        RaidTask::Village { target, stuck, .. } => {
            m.entity_age = 0;
            if let Some(h) = *target {
                m.move_to(c, h.0 as f64, h.1 as f64, h.2 as f64, 1.05);
            }
            *stuck = false;
        }
        RaidTask::Celebrate => {
            raider_mut(m.eid, |x| x.celebrating = true);
            m.meta_dirty = true;
            if let Some(s) = super::m16::st_mut(m) {
                s.celebrating = true;
            } else {
                _fx.push(Fx::Raid(RaidFx::Celebrate { eid: m.eid, on: true }));
            }
        }
        RaidTask::Pathfind => {}
    }
}

pub fn reset(t: &mut RaidTask, m: &mut Mob, _c: &Ctx, _fx: &mut Vec<Fx>) {
    match t {
        RaidTask::Village { target, visited, .. } => {
            if let Some(h) = *target {
                let d = 1.0;
                if (h.0 as f64 + 0.5 - m.b.pos.x).powi(2) + (h.1 as f64 + 0.5 - m.b.pos.y).powi(2) + (h.2 as f64 + 0.5 - m.b.pos.z).powi(2) < d * d {
                    visited.push(h);
                }
            }
        }
        RaidTask::Celebrate => {
            raider_mut(m.eid, |x| x.celebrating = false);
            m.meta_dirty = true;
            if let Some(s) = super::m16::st_mut(m) {
                s.celebrating = false;
            } else {
                _fx.push(Fx::Raid(RaidFx::Celebrate { eid: m.eid, on: false }));
            }
        }
        RaidTask::Pathfind => {}
    }
}

pub fn update(t: &mut RaidTask, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match t {
        RaidTask::Pathfind => {
            let Some((id, center, _)) = active_raid_of(c.w.dim, m.eid) else { return };
            // 20 틱마다 둘레 16 의 습격 안 든 습격자 불러 넣기 (awq.a(bhb))
            if m.ticks % 20 == 0 {
                fx.push(Fx::Raid(RaidFx::Recruit { raid: id, eid: m.eid }));
            }
            if m.nav.no_path() {
                // azj.b(15, 4, 중심) getPosTowards 근사: 중심 쪽 15 칸 안 무작위
                let me = m.b.pos;
                let to = DVec3::new(center.0 as f64 - me.x, 0.0, center.2 as f64 - me.z);
                let l = (to.x * to.x + to.z * to.z).sqrt().max(1e-6);
                let k = (m.rng.next_int_n(15) + 1) as f64;
                let (x, z) = (me.x + to.x / l * k.min(l), me.z + to.z / l * k.min(l));
                let y = me.y + (m.rng.next_int_n(9) - 4) as f64;
                m.move_to(c, x, y, z, 1.0);
            }
        }
        RaidTask::Village { target, stuck, .. } => {
            if m.nav.no_path() {
                let Some(h) = *target else { return };
                // azj.a(16, 7, 집 쪽, π/10) → 없으면 azj.b(8, 7, 집) — 근사: 집으로 바로
                if !m.move_to(c, h.0 as f64, h.1 as f64, h.2 as f64, 1.05) {
                    *stuck = true;
                }
            }
        }
        RaidTask::Celebrate => {
            if m.rng.next_int_n(100) == 0 {
                let p = (m.rng.next_float() - m.rng.next_float()) * 0.2 + 1.0;
                fx.push(Fx::Sound { name: celebrate_sound(m.kind), x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: 1.0, pitch: p });
            }
            if m.riding.is_none() && m.rng.next_int_n(50) == 0 {
                m.jumping = true;
            }
        }
    }
}

/// bhc.k aiStep 앞부분 (몹 틱에서): 습격에 들 수 있는데 없으면 20 틱마다 그 자리 습격에 듦 · 있으면 대상이 플레이어/골렘이면 noActionTime 0
pub fn raider_step(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    if !crate::flat::on() || !is_raider(m.kind) || !m.alive() {
        return;
    }
    let Some(r) = raider(m.eid) else { return };
    if !r.can_join {
        return;
    }
    if active_raid_of(c.w.dim, m.eid).is_none() && r.raid.is_none() {
        if c.tick % 20 == 0 {
            fx.push(Fx::Raid(RaidFx::JoinHere { eid: m.eid }));
        }
    } else if m.attack_target.and_then(|t| c.ent(t)).is_some_and(|t| t.player || t.kind == Some(Kind::IronGolem)) {
        m.entity_age = 0;
    }
}

/// bhd.a(bhc, bhb) canJoinRaid
fn can_join(dim: i32, eid: i32) -> bool {
    raider(eid).is_some_and(|r| r.alive && r.can_join && r.no_action <= 2400 && r.dim == dim)
}

pub enum RaidFx {
    /// bhc.k: getRaidAt(자리) 가 있고 들 수 있으면 joinRaid(groupsSpawned, this, null, true)
    JoinHere { eid: i32 },
    /// awq.a(bhb): 16 안 습격 없는 습격자를 넣음
    Recruit { raid: i32, eid: i32 },
    /// bhc.a(apk) die
    Died { eid: i32, killer: Option<i32> },
    /// 1.8 몸 습격자(변명자·소환사·환술사·마녀)의 메타 15 IS_CELEBRATING — 1.12 사슬에 그 칸이 없어 1.16 SetEntityData(0x44) 를 직접
    Celebrate { eid: i32, on: bool },
}

pub fn apply(srv: &mut Server, f: RaidFx) {
    let dim = srv.world.dim;
    match f {
        RaidFx::JoinHere { eid } => {
            let Some(m) = srv.mobs.list.iter().find(|m| m.eid == eid) else { return };
            let p = (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32);
            let Some(id) = raid_at(dim, p) else { return };
            if can_join(dim, eid) {
                join_existing(srv, id, eid);
            }
        }
        RaidFx::Recruit { raid, eid } => {
            if !with_raids(dim, |rs| rs.list.get(&raid).is_some_and(|r| r.active)) {
                return;
            }
            let Some(me) = srv.mobs.list.iter().find(|m| m.eid == eid).map(|m| m.b.bb.grow(16.0, 16.0, 16.0)) else { return };
            let near: Vec<i32> = srv.mobs.list.iter().filter(|o| o.eid != eid && is_raider(o.kind) && !o.removed && me.intersects(&o.b.bb) && active_raid_of(dim, o.eid).is_none() && can_join(dim, o.eid)).map(|o| o.eid).collect();
            for e in near {
                join_existing(srv, raid, e);
            }
        }
        RaidFx::Died { eid, killer } => on_death(srv, eid, killer),
        RaidFx::Celebrate { eid, on } => {
            let mut o = Out::id(0x44);
            // 칸 15 · 직렬화기 7 (1.16 Boolean) · 값 · 끝 0xFF
            o.varint(eid).u8(15).varint(7).bool(on).u8(0xFF);
            for p in srv.players.iter().filter(|p| p.joined) {
                p.conn.send(crate::v1165::wire::raw16(Out(o.0.clone())));
            }
        }
    }
}

/// joinRaid(groupsSpawned, raider, null, true) — 이미 세계에 있는 몹
fn join_existing(srv: &mut Server, id: i32, eid: i32) {
    let dim = srv.world.dim;
    let health = srv.mobs.list.iter().find(|m| m.eid == eid).map(|m| m.health).unwrap_or(0.0);
    with_raids(dim, |rs| {
        if let Some(r) = rs.list.get_mut(&id) {
            let wave = r.groups;
            r.add_wave_mob(wave, eid, health, true);
            update_bar(r);
            raider_mut(eid, |x| {
                x.raid = Some(id);
                x.wave = wave;
                x.can_join = true;
                x.outside = 0;
            });
        }
    });
}

/// bhc.a(apk) die: 대장이면 대장 지움 · 플레이어가 죽였으면 영웅 · 습격에서 뺌. 순찰 대장이 습격 밖에서 플레이어에게 죽으면 나쁜 징조
fn on_death(srv: &mut Server, eid: i32, killer: Option<i32>) {
    let dim = srv.world.dim;
    let Some(rd) = raider(eid) else { return };
    let killer_i = killer.and_then(|k| srv.players.iter().position(|p| p.eid == k));
    if let Some(id) = rd.raid {
        let ku = killer_i.map(|i| srv.players[i].uuid);
        with_raids(dim, |rs| {
            if let Some(r) = rs.list.get_mut(&id) {
                if rd.leader {
                    r.leaders.remove(&rd.wave);
                }
                if let Some(u) = ku {
                    if !r.heroes.contains(&u) {
                        r.heroes.push(u);
                    }
                }
                if r.remove_raider(eid, rd.wave, rd.health, false) {
                    update_bar(r);
                }
            }
        });
        raider_mut(eid, |x| x.raid = None);
    }
    let p = srv
        .mobs
        .list
        .iter()
        .find(|m| m.eid == eid)
        .map(|m| (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32))
        .unwrap_or((rd.pos.0.floor() as i32, rd.pos.1.floor() as i32, rd.pos.2.floor() as i32));
    if rd.leader && rd.raid.is_none() && raid_at(dim, p).is_none() {
        let helm = srv.mobs.list.iter().find(|m| m.eid == eid).and_then(|m| m.equipment[4].clone());
        if let (Some(h), Some(i)) = (helm, killer_i) {
            if is_ominous(&h) && !srv.level.rule_bool("disableRaids") {
                let old = crate::potion::active(srv, i).into_iter().find(|e| e.id == 31).map(|e| e.amp);
                let mut amp = 1;
                match old {
                    Some(a) => {
                        amp += a;
                        crate::potion::remove(srv, i, 31);
                    }
                    None => amp -= 1,
                }
                let amp = amp.clamp(0, 4);
                crate::potion::add(srv, i, crate::potion::Effect { id: 31, amp, dur: 120000, ambient: false, particles: false });
            }
        }
    }
}

/// 순찰 대장(PatrolLeader) 지정 — 불길한 깃발 머리 장착 + 떨굼 2.0
pub fn set_patrol_leader(m: &mut Mob) {
    if !crate::flat::on() || !is_raider(m.kind) || !can_lead(m.kind) {
        return;
    }
    raider_mut(m.eid, |x| {
        x.leader = true;
        x.patrolling = true;
    });
    m.equipment[4] = Some(ominous_banner());
    m.drop_chances[4] = 2.0;
    m.meta_dirty = true;
}

/// bdr.a finalizeSpawn 의 대장 갈래 (PATROL·EVENT·STRUCTURE 가 아니고 0.06) + bhc.a canJoinRaid (마녀가 자연 생성이면 거짓). initial_spawn 다음에
pub fn initial_spawn(m: &mut Mob, natural: bool, event: bool) {
    if !crate::flat::on() || !is_raider(m.kind) {
        return;
    }
    let lead = !event && can_lead(m.kind) && m.rng.next_float() < 0.06;
    let can_join = m.kind != Kind::Witch || !natural;
    raider_mut(m.eid, |x| {
        x.can_join = can_join;
        if lead {
            x.leader = true;
        }
    });
    if lead {
        m.equipment[4] = Some(ominous_banner());
        m.drop_chances[4] = 2.0;
    }
}

/// bhc.h(double) removeWhenFarAway · K requiresCustomPersistence: 습격 중이면 안 사라짐
pub fn keep(m: &Mob) -> bool {
    crate::flat::on() && is_raider(m.kind) && raider(m.eid).is_some_and(|r| r.raid.is_some())
}

/// 메타 15 IS_CELEBRATING (1.12 습격자·마녀 — v1165 meta 가 1.16 칸으로)
pub fn celebrating(eid: i32) -> bool {
    raider(eid).is_some_and(|r| r.celebrating)
}

/// bhc.b(md) / bdr.b(md) 저장
pub fn write_nbt(m: &Mob, t: &mut Compound) {
    if !crate::flat::on() || !is_raider(m.kind) {
        return;
    }
    let r = raider(m.eid).unwrap_or_default();
    if let Some(p) = r.patrol_target {
        t.set("PatrolTarget", super::hive::pos_tag(p));
    }
    t.set("PatrolLeader", Tag::Byte(r.leader as i8));
    t.set("Patrolling", Tag::Byte(r.patrolling as i8));
    t.set("Wave", Tag::Int(r.wave));
    t.set("CanJoinRaid", Tag::Byte(r.can_join as i8));
    if let Some(id) = r.raid {
        t.set("RaidId", Tag::Int(id));
    } else {
        t.remove("RaidId");
    }
}

/// 읽기 — 몹 eid 가 정해진 뒤 (add_loaded 다음) `attach_loaded` 가 습격에 다시 붙임
pub fn read_nbt(t: &Compound, m: &Mob) -> Option<(Raider, Option<i32>)> {
    if !crate::flat::on() || !is_raider(m.kind) {
        return None;
    }
    let r = Raider {
        wave: t.int("Wave") as i32,
        can_join: t.boolean("CanJoinRaid"),
        leader: t.boolean("PatrolLeader"),
        patrolling: t.boolean("Patrolling"),
        patrol_target: t.compound("PatrolTarget").map(super::hive::pos_of),
        ..Default::default()
    };
    let id = t.opt_int("RaidId").map(|v| v as i32);
    Some((r, id))
}

/// bhc.a(md) 끝: RaidId 가 있으면 그 습격의 파도에 (체력 안 더함), 대장이면 대장으로
pub fn attach_loaded(srv: &mut Server, eid: i32, mut r: Raider, id: Option<i32>) {
    ensure_loaded(srv);
    let dim = srv.world.dim;
    r.dim = dim;
    r.alive = true;
    if let Some(id) = id {
        let ok = with_raids(dim, |rs| {
            let Some(raid) = rs.list.get_mut(&id) else { return false };
            raid.add_wave_mob(r.wave, eid, 0.0, false);
            if r.leader {
                raid.leaders.insert(r.wave, eid);
            }
            true
        });
        if ok {
            r.raid = Some(id);
        }
    }
    RAIDERS.with(|t| t.borrow_mut().insert(eid, r));
}

// ───────── 종 (BellBlock bum · BellBlockEntity cch) ─────────

#[derive(Clone, Debug, Default)]
struct Bell {
    /// a ticks · b shaking · i resonating · j resonationTicks
    ticks: i32,
    shaking: bool,
    resonating: bool,
    res_ticks: i32,
    /// g lastRingTimestamp · h nearbyEntities (f() 에서 48 상자 안 살아 있는 것을 잡아 둠 — 그 뒤 h()·발광은 이 목록만 봄)
    last: i64,
    near: Option<Vec<i32>>,
}

thread_local! {
    static BELLS: RefCell<BTreeMap<(i32, (i32, i32, i32)), Bell>> = RefCell::new(BTreeMap::new());
}

fn is_bell(raw: u16) -> bool {
    crate::flat::ext(raw).is_some_and(|(b, _)| b.local() == "bell")
}

/// bum.a(brx, fx, gc) attemptToRing: 블록 사건(흔들기) · 소리 block.bell.use (BLOCKS 2.0 1.0) · 사람이 쳤으면 bell_ring 통계.
/// 정품은 맞은 면·높이(0.8124)·달린 방식을 본다 (bum.a(ceh, gc, double)) — isrv 누르기는 커서 자리를 안 넘겨 늘 울림 (미확인)
pub fn ring(srv: &mut Server, i: Option<usize>, p: (i32, i32, i32)) -> bool {
    let raw = srv.world.get(p.0, p.1, p.2);
    if !crate::flat::on() || !is_bell(raw) {
        return false;
    }
    let dir = crate::flat::ext(raw).and_then(|(b, k)| b.get(k, "facing").map(|s| s.to_string())).unwrap_or_default();
    // cch.a(gc): 흔들고 있으면 틱 0, 아니면 흔들기 · 블록 사건 1 (방향 번호 gc 3D: 아래0 위1 북2 남3 서4 동5)
    let d = match dir.as_str() {
        "north" => 2,
        "south" => 3,
        "west" => 4,
        _ => 5,
    };
    let dim = srv.world.dim;
    let now = srv.level.time();
    // cch.f updateEntities: 지난 잡기 + 60 틱 뒤거나 없으면 dci(fx).g(48) 안 LivingEntity 를 다시 잡음
    let (lo, hi) = (DVec3::new(p.0 as f64 - 48.0, p.1 as f64 - 48.0, p.2 as f64 - 48.0), DVec3::new(p.0 as f64 + 49.0, p.1 as f64 + 49.0, p.2 as f64 + 49.0));
    let grab: Vec<i32> = srv.mobs.list.iter().filter(|m| !m.removed && {
        let bb = m.b.bb;
        bb.max.x > lo.x && bb.min.x < hi.x && bb.max.y > lo.y && bb.min.y < hi.y && bb.max.z > lo.z && bb.min.z < hi.z
    }).map(|m| m.eid).collect();
    BELLS.with(|b| {
        let mut b = b.borrow_mut();
        let e = b.entry((dim, p)).or_default();
        if now > e.last + 60 || e.near.is_none() {
            e.last = now;
            e.near = Some(grab);
        }
        if e.shaking {
            e.ticks = 0;
        } else {
            e.shaking = true;
        }
        // cch.a_(1, d) triggerEvent: f() updateEntities · j = 0 · ticks 0 · shaking
        e.res_ticks = 0;
        e.ticks = 0;
        e.shaking = true;
    });
    let reg = crate::v1165::tables::block_reg_of_state(crate::flat::state16(raw));
    let mut o = Out::id(0x0A);
    o.i64(pos14(p)).u8(1).u8(d).varint(reg);
    for q in srv.players.iter().filter(|q| q.joined) {
        if (q.x - p.0 as f64).powi(2) + (q.z - p.2 as f64).powi(2) < 64.0 * 64.0 {
            q.conn.send(crate::v1165::wire::raw16(Out(o.0.clone())));
        }
    }
    super::sound(srv, "block.bell.use", p.0 as f64 + 0.5, p.1 as f64 + 0.5, p.2 as f64 + 0.5, 2.0, 1.0);
    if let Some(i) = i {
        srv.add_stat(i, "stat.bellRing", 1);
    }
    true
}

/// 1.14 BlockPos.asLong
fn pos14(p: (i32, i32, i32)) -> i64 {
    (((p.0 as i64) & 0x3FFFFFF) << 38) | (((p.2 as i64) & 0x3FFFFFF) << 12) | ((p.1 as i64) & 0xFFF)
}

/// cch.aj_ tick: 50 틱 흔들림 · 5 틱 뒤 32 안 습격자가 있으면 울림(resonate) 소리 → 40 틱 뒤 48 안 습격자 발광 60 틱
fn bell_tick(srv: &mut Server) {
    let dim = srv.world.dim;
    let list: Vec<(i32, i32, i32)> = BELLS.with(|b| b.borrow().keys().filter(|(d, _)| *d == dim).map(|(_, p)| *p).collect());
    for p in list {
        if !is_bell(srv.world.get(p.0, p.1, p.2)) {
            BELLS.with(|b| b.borrow_mut().remove(&(dim, p)));
            continue;
        }
        let c = DVec3::new(p.0 as f64 + 0.5, p.1 as f64 + 0.5, p.2 as f64 + 0.5);
        let near: Vec<i32> = BELLS.with(|b| b.borrow().get(&(dim, p)).and_then(|e| e.near.clone()).unwrap_or_default());
        // cch.h · cch.a(aqm): 잡아 둔 목록 중 살아 있고 · 지워지지 않고 · 칸 가운데에서 r 안 · raiders 태그
        let raiders_in = |srv: &Server, r: f64| -> Vec<i32> {
            near.iter().copied().filter(|&e| srv.mobs.list.iter().any(|m| m.eid == e && is_raider(m.kind) && m.alive() && !m.removed && dist_sq(m.b.pos, c) < r * r)).collect()
        };
        let near32 = !raiders_in(srv, 32.0).is_empty();
        let mut resonate = false;
        let mut glow = false;
        let done = BELLS.with(|b| {
            let mut b = b.borrow_mut();
            let Some(e) = b.get_mut(&(dim, p)) else { return true };
            if e.shaking {
                e.ticks += 1;
            }
            if e.ticks >= 50 {
                e.shaking = false;
                e.ticks = 0;
            }
            if e.ticks >= 5 && e.res_ticks == 0 && near32 {
                e.resonating = true;
                resonate = true;
            }
            if e.resonating {
                if e.res_ticks < 40 {
                    e.res_ticks += 1;
                } else {
                    glow = true;
                    e.resonating = false;
                }
            }
            !e.shaking && !e.resonating
        });
        if resonate {
            super::sound(srv, "block.bell.resonate", p.0 as f64 + 0.5, p.1 as f64 + 0.5, p.2 as f64 + 0.5, 1.0, 1.0);
        }
        if glow {
            for e in raiders_in(srv, 48.0) {
                if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == e) {
                    // apw.x 발광 (24) 60 틱
                    super::effects::add(m, crate::potion::Effect { id: 24, amp: 0, dur: 60, ambient: false, particles: true });
                }
            }
        }
        if done {
            BELLS.with(|b| b.borrow_mut().remove(&(dim, p)));
        }
    }
}
