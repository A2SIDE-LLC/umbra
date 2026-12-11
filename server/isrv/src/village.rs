//! 마을 (정품 th VillageCollection · tf Village · te VillageDoorInfo) — 차원마다 하나 (dim.rs Here.villages).
//! 주민이 70+rand(50) 틱마다 자기 자리를 알려 주면(th.a(cj)) 한 틱에 하나씩 둘레 32×8×32 의 나무 문을 찾아
//! 하늘이 보이는 쪽·안 보이는 쪽이 다른 문을 마을 문으로 넣는다. 마을 중심 = 문 평균, 반지름 = max(32, 가장 먼 문 거리+1).
//! 저장: data/villages{,_nether,_end}.dat ({data:{Tick, Villages}}).
//! 미구현: 주민의 문 열기·집 안으로(rm·sb·ru), 철 골렘이 명성 −15 이하 플레이어를 노리기, (좀비 습격 tg VillageSiege 는 siege.rs).

use crate::nbt::{Compound, Tag};
use crate::server::Server;

type Pos = (i32, i32, i32);

/// te VillageDoorInfo
#[derive(Clone, Debug)]
pub struct Door {
    /// te.a 문 자리 (아래 칸이 먼저 찾아진다)
    pub pos: Pos,
    /// te.c 안쪽 방향 (x, z)
    pub inside: (i32, i32),
    /// te.d lastActivityTimestamp
    pub ts: i32,
    /// te.f 문 열기 제한 수
    pub openings: i32,
}

impl Door {
    /// te.a(cj): 문 자리와의 거리² (정수로 자름)
    fn dist_sq(&self, p: Pos) -> i32 {
        dist_sq(self.pos, p) as i32
    }
}

fn dist_sq(a: Pos, b: Pos) -> f64 {
    let (dx, dy, dz) = ((a.0 - b.0) as f64, (a.1 - b.1) as f64, (a.2 - b.2) as f64);
    dx * dx + dy * dy + dz * dz
}

/// tf Village
#[derive(Clone, Debug, Default)]
pub struct Village {
    /// 저장하지 않는 번호 (주민이 자기 마을을 가리킨다 — 정품 wi.bm 참조)
    pub id: u32,
    pub doors: Vec<Door>,
    /// tf.c centerHelper (문 자리 합)
    acc: Pos,
    /// tf.d center
    pub center: Pos,
    /// tf.e villageRadius
    pub radius: i32,
    /// tf.f lastAddDoorTimestamp
    stable: i32,
    /// tf.g tickCounter
    tick: i32,
    /// tf.h numVillagers
    pub pop: i32,
    /// tf.i noBreedTicks
    no_breed: i32,
    /// tf.j playerReputation (이름 → −30..10)
    pub reputation: std::collections::BTreeMap<String, i32>,
    /// tf.k villageAgressors (eid, 마지막 틱)
    aggressors: Vec<(i32, i32)>,
    /// tf.l numIronGolems
    golems: i32,
}

impl Village {
    /// tf.i isMatingSeason
    pub fn mating_season(&self) -> bool {
        self.no_breed == 0 || self.tick - self.no_breed >= 3600
    }
    /// tf.h endMatingSeason
    pub fn end_mating_season(&mut self) {
        self.no_breed = self.tick;
    }
    /// tf.d() — 마지막 문 추가 뒤 지난 틱 (g − f)
    pub fn since_door(&self) -> i32 {
        self.tick - self.stable
    }
    /// tf.a(cj) isBlockPosWithinSqVillageRadius
    pub fn contains(&self, p: Pos) -> bool {
        dist_sq(self.center, p) < (self.radius * self.radius) as f64
    }
    /// tf.a(String, int) modifyPlayerReputation (−30..10)
    pub fn add_reputation(&mut self, name: &str, d: i32) -> i32 {
        let v = (self.reputation.get(name).copied().unwrap_or(0) + d).clamp(-30, 10);
        self.reputation.insert(name.to_string(), v);
        v
    }
    /// tf.a(pr) addOrRenewAgressor
    pub fn add_aggressor(&mut self, eid: i32) {
        if let Some(a) = self.aggressors.iter_mut().find(|a| a.0 == eid) {
            a.1 = self.tick;
            return;
        }
        self.aggressors.push((eid, self.tick));
    }
    /// te.b() 문 열기 제한 수 +1 (sb.e)
    pub fn door_restrict(&mut self, pos: Pos) {
        if let Some(d) = self.doors.iter_mut().find(|d| d.pos == pos) {
            d.openings += 1;
        }
    }
    /// tf.k villageAgressors 의 eid (목록 순서)
    pub fn aggressor_ids(&self) -> Vec<i32> {
        self.aggressors.iter().map(|a| a.0).collect()
    }
    /// tf.a(te) addVillageDoorInfo
    fn add_door(&mut self, d: Door) {
        self.acc = (self.acc.0 + d.pos.0, self.acc.1 + d.pos.1, self.acc.2 + d.pos.2);
        self.stable = d.ts;
        self.doors.push(d);
        self.update_center();
    }
    /// tf.n updateVillageRadiusAndCenter
    fn update_center(&mut self) {
        let n = self.doors.len() as i32;
        if n == 0 {
            self.center = (0, 0, 0);
            self.radius = 0;
            return;
        }
        self.center = (self.acc.0 / n, self.acc.1 / n, self.acc.2 / n);
        let far = self.doors.iter().map(|d| d.dist_sq(self.center)).max().unwrap_or(0);
        self.radius = 32.max((far as f64).sqrt() as i32 + 1);
    }
    /// tf.e(cj) getExistedDoor
    fn door_at(&mut self, p: Pos) -> Option<&mut Door> {
        if dist_sq(self.center, p) > (self.radius * self.radius) as f64 {
            return None;
        }
        self.doors.iter_mut().find(|d| d.pos.0 == p.0 && d.pos.2 == p.2 && (d.pos.1 - p.1).abs() <= 1)
    }
    fn bounds(&self) -> (f64, f64, f64, f64, f64, f64) {
        let (c, r) = (self.center, self.radius);
        ((c.0 - r) as f64, (c.1 - 4) as f64, (c.2 - r) as f64, (c.0 + r) as f64, (c.1 + 4) as f64, (c.2 + r) as f64)
    }

    fn read(t: &Compound) -> Village {
        let mut v = Village {
            pop: t.int("PopSize") as i32,
            radius: t.int("Radius") as i32,
            golems: t.int("Golems") as i32,
            stable: t.int("Stable") as i32,
            tick: t.int("Tick") as i32,
            no_breed: t.int("MTick") as i32,
            center: (t.int("CX") as i32, t.int("CY") as i32, t.int("CZ") as i32),
            acc: (t.int("ACX") as i32, t.int("ACY") as i32, t.int("ACZ") as i32),
            ..Default::default()
        };
        for d in t.list("Doors").iter().filter_map(|d| d.compound()) {
            // te(cj, IDX, IDZ, TS): IDX<0 서, >0 동, 아니면 IDZ<0 북 / 남
            let (idx, idz) = (d.int("IDX") as i32, d.int("IDZ") as i32);
            let inside = if idx < 0 {
                (-1, 0)
            } else if idx > 0 {
                (1, 0)
            } else if idz < 0 {
                (0, -1)
            } else {
                (0, 1)
            };
            v.doors.push(Door { pos: (d.int("X") as i32, d.int("Y") as i32, d.int("Z") as i32), inside, ts: d.int("TS") as i32, openings: 0 });
        }
        // Players: UUID 는 이름으로 못 바꾼다 (사용자 캐시 없음) → Name 만
        for p in t.list("Players").iter().filter_map(|p| p.compound()) {
            if p.has("Name") {
                v.reputation.insert(p.str("Name").to_string(), p.int("S") as i32);
            }
        }
        v
    }

    fn write(&self, srv: &Server) -> Compound {
        let mut t = Compound::new();
        t.set("PopSize", Tag::Int(self.pop));
        t.set("Radius", Tag::Int(self.radius));
        t.set("Golems", Tag::Int(self.golems));
        t.set("Stable", Tag::Int(self.stable));
        t.set("Tick", Tag::Int(self.tick));
        t.set("MTick", Tag::Int(self.no_breed));
        t.set("CX", Tag::Int(self.center.0));
        t.set("CY", Tag::Int(self.center.1));
        t.set("CZ", Tag::Int(self.center.2));
        t.set("ACX", Tag::Int(self.acc.0));
        t.set("ACY", Tag::Int(self.acc.1));
        t.set("ACZ", Tag::Int(self.acc.2));
        let doors = self
            .doors
            .iter()
            .map(|d| {
                Tag::Compound(Compound(vec![
                    ("X".into(), Tag::Int(d.pos.0)),
                    ("Y".into(), Tag::Int(d.pos.1)),
                    ("Z".into(), Tag::Int(d.pos.2)),
                    ("IDX".into(), Tag::Int(d.inside.0 * 2)),
                    ("IDZ".into(), Tag::Int(d.inside.1 * 2)),
                    ("TS".into(), Tag::Int(d.ts)),
                ]))
            })
            .collect();
        t.set("Doors", Tag::List(10, doors));
        // tf.b(dn): 이름 → GameProfile 이 있는 사람만 UUID 로 (우리는 접속한 적 있는 플레이어 UUID)
        let mut players = Vec::new();
        for (name, s) in &self.reputation {
            if let Some(uuid) = crate::dim::all_players(srv).find(|p| &p.name == name).map(|p| p.uuid) {
                players.push(Tag::Compound(Compound(vec![("UUID".into(), Tag::Str(crate::level::uuid_string(uuid))), ("S".into(), Tag::Int(*s))])));
            } else {
                players.push(Tag::Compound(Compound(vec![("Name".into(), Tag::Str(name.clone())), ("S".into(), Tag::Int(*s))])));
            }
        }
        t.set("Players", Tag::List(10, players));
        t
    }
}

/// th VillageCollection
#[derive(Debug, Default)]
pub struct Villages {
    /// th.c villagerPositionsList (64 까지)
    positions: Vec<Pos>,
    /// th.d newDoors
    new_doors: Vec<Door>,
    /// th.e villageList
    pub list: Vec<Village>,
    /// th.f tickCounter
    tick: i32,
    next_id: u32,
    /// le.d VillageSiege (저장 안 함)
    pub siege: crate::siege::Siege,
}

impl Villages {
    /// th.a(cj, int) getNearestVillage: 중심 거리² 가 (r + 반지름)² 안인 가장 가까운 마을
    pub fn nearest(&self, p: Pos, r: i32) -> Option<&Village> {
        self.nearest_idx(p, r).map(|k| &self.list[k])
    }
    fn nearest_idx(&self, p: Pos, r: i32) -> Option<usize> {
        let mut best = None;
        let mut bd = f32::MAX as f64;
        for (k, v) in self.list.iter().enumerate() {
            let d = dist_sq(v.center, p);
            if d >= bd {
                continue;
            }
            let f = (r + v.radius) as f32;
            if d > (f * f) as f64 {
                continue;
            }
            best = Some(k);
            bd = d;
        }
        best
    }
    pub fn get_mut(&mut self, id: u32) -> Option<&mut Village> {
        self.list.iter_mut().find(|v| v.id == id)
    }
    /// th.a(cj) addToVillagerPositionList
    pub fn add_position(&mut self, p: Pos) {
        if self.positions.len() <= 64 && !self.positions.contains(&p) {
            self.positions.push(p);
        }
    }
    fn new_village(&mut self) -> Village {
        self.next_id += 1;
        Village { id: self.next_id, ..Default::default() }
    }
}

fn file_name(dim: i32) -> &'static str {
    match dim {
        -1 => "villages_nether.dat",
        1 => "villages_end.dat",
        _ => "villages.dat",
    }
}

fn path(srv: &Server) -> std::path::PathBuf {
    srv.level.dir.join("data").join(file_name(srv.world.dim))
}

/// 이 차원 마을 (처음 쓸 때 data/villages*.dat 에서 읽는다)
pub fn get(srv: &mut Server) -> &mut Villages {
    if srv.dims.here.villages.is_none() {
        let mut vs = Villages::default();
        if let Ok(bytes) = std::fs::read(path(srv)) {
            if let Ok(root) = crate::nbt::read_gzip(&bytes) {
                let data = root.compound("data").cloned().unwrap_or(root);
                vs.tick = data.int("Tick") as i32;
                for v in data.list("Villages").iter().filter_map(|v| v.compound()) {
                    let mut v = Village::read(v);
                    vs.next_id += 1;
                    v.id = vs.next_id;
                    vs.list.push(v);
                }
            }
        }
        srv.dims.here.villages = Some(vs);
    }
    srv.dims.here.villages.as_mut().unwrap()
}

/// 저장 (server.rs save_here) — 마을을 한 번도 안 읽었으면 그대로 둔다
pub fn save(srv: &mut Server) {
    let Some(vs) = srv.dims.here.villages.as_ref() else { return };
    let list = vs.list.iter().map(|v| Tag::Compound(v.write(srv))).collect();
    let mut data = Compound::new();
    data.set("Tick", Tag::Int(vs.tick));
    data.set("Villages", Tag::List(10, list));
    let mut root = Compound::new();
    root.set("data", Tag::Compound(data));
    let p = path(srv);
    let _ = std::fs::create_dir_all(p.parent().unwrap());
    if let Err(e) = crate::nbt::save_gzip_file(&p, &root) {
        eprintln!("[isrv] 마을 저장 실패: {e}");
    }
}

/// agh 나무 문 (재질 arm.d 나무): 참나무·가문비·자작·정글·아카시아·짙은 참나무 문
fn wood_door(srv: &Server, p: Pos) -> bool {
    matches!(srv.world.get(p.0, p.1, p.2) >> 4, 64 | 193 | 194 | 195 | 196 | 197)
}

/// agh.h(adq, cj) getFacing: 아래 칸 meta & 3 (위 칸이면 아래 칸을 본다) → cq.b(meta).f() 의 앞 방향
fn door_facing(srv: &Server, p: Pos) -> (i32, i32) {
    let s = srv.world.get(p.0, p.1, p.2);
    let lower = if s & 8 != 0 { srv.world.get(p.0, p.1 - 1, p.2) } else { s };
    // agh.b(int) = cq.b(meta & 3).f(): 0 남→동, 1 서→남, 2 북→서, 3 동→북 … 정품 combineMetadata 의 FACING = cq.b(i & 3).f()
    match lower & 3 {
        0 => (1, 0),
        1 => (0, 1),
        2 => (-1, 0),
        _ => (0, -1),
    }
}

/// adm.i(cj) canSeeSky: 높이표 이상
fn sky(srv: &Server, p: Pos) -> bool {
    match srv.world.chunks.get(&(p.0 >> 4, p.2 >> 4)) {
        Some(c) => p.1 >= c.height[(((p.2 & 15) << 4) | (p.0 & 15)) as usize],
        None => false,
    }
}

/// th.a(cj, cq, int) countBlocksCanSeeSky (1..=5칸, limit 에서 멈춤)
fn count_sky(srv: &Server, p: Pos, f: (i32, i32), limit: i32) -> i32 {
    let mut n = 0;
    for k in 1..=5 {
        if sky(srv, (p.0 + f.0 * k, p.1, p.2 + f.1 * k)) {
            n += 1;
            if n >= limit {
                return n;
            }
        }
    }
    n
}

/// th.c(cj) checkDoorExistence: 새 문 목록 → 마을들
fn existing<'a>(vs: &'a mut Villages, p: Pos) -> Option<&'a mut Door> {
    if let Some(k) = vs.new_doors.iter().position(|d| d.pos.0 == p.0 && d.pos.2 == p.2 && (d.pos.1 - p.1).abs() <= 1) {
        return Some(&mut vs.new_doors[k]);
    }
    for v in vs.list.iter_mut() {
        if let Some(d) = v.door_at(p) {
            return Some(d);
        }
    }
    None
}

/// th.b(cj) addDoorsAround: 둘레 16×4×16 (−16..15, −4..3, −16..15)
fn scan_doors(srv: &mut Server, c: Pos) {
    for dx in -16..16 {
        for dy in -4..4 {
            for dz in -16..16 {
                let p = (c.0 + dx, c.1 + dy, c.2 + dz);
                if !wood_door(srv, p) {
                    continue;
                }
                let tick = get(srv).tick;
                if let Some(d) = existing(get(srv), p) {
                    d.ts = tick;
                    continue;
                }
                // th.d(cj) addToNewDoorsList: 앞쪽 하늘 칸 수(최대 5) vs 뒤쪽(최대 앞+1) — 다르면 적은 쪽이 안
                let f = door_facing(srv, p);
                let back = (-f.0, -f.1);
                let a = count_sky(srv, p, f, 5);
                let b = count_sky(srv, p, back, a + 1);
                if a != b {
                    let inside = if a < b { f } else { back };
                    get(srv).new_doors.push(Door { pos: p, inside, ts: tick, openings: 0 });
                }
            }
        }
    }
}

/// th.a() tick (WorldServer.tick 의 villageCollectionObj.tick — 엔티티 갱신 앞)
pub fn tick(srv: &mut Server) {
    let vs = get(srv);
    vs.tick += 1;
    let t = vs.tick;
    // tf.a(int) — 마을마다
    for k in 0..get(srv).list.len() {
        village_tick(srv, k, t);
    }
    // th.e removeAnnihilatedVillages
    get(srv).list.retain(|v| !v.doors.is_empty());
    // th.f dropOldestVillagerPosition
    let first = {
        let vs = get(srv);
        if vs.positions.is_empty() {
            None
        } else {
            Some(vs.positions.remove(0))
        }
    };
    if let Some(p) = first {
        scan_doors(srv, p);
    }
    // th.g addNewDoorsToVillageOrCreateVillage
    let vs = get(srv);
    let doors = std::mem::take(&mut vs.new_doors);
    for d in doors {
        let k = match vs.nearest_idx(d.pos, 32) {
            Some(k) => k,
            None => {
                let v = vs.new_village();
                vs.list.push(v);
                vs.list.len() - 1
            }
        };
        vs.list[k].add_door(d);
    }
}

/// tf.a(int) tick
fn village_tick(srv: &mut Server, k: usize, t: i32) {
    get(srv).list[k].tick = t;
    // tf.m removeDeadAndOutOfRangeDoors: rand(50)==0 이면 모든 문 제한 수 0
    let reset = (srv.rand() % 50) == 0;
    let doors = get(srv).list[k].doors.clone();
    let mut keep = Vec::with_capacity(doors.len());
    let mut changed = false;
    let mut acc = get(srv).list[k].acc;
    for mut d in doors {
        if reset {
            d.openings = 0;
        }
        if !wood_door(srv, d.pos) || (t - d.ts).abs() > 1200 {
            acc = (acc.0 - d.pos.0, acc.1 - d.pos.1, acc.2 - d.pos.2);
            changed = true;
            continue;
        }
        keep.push(d);
    }
    {
        let v = &mut get(srv).list[k];
        v.doors = keep;
        v.acc = acc;
        if changed {
            v.update_center();
        }
    }
    // tf.l removeDeadAndOldAgressors
    let alive: std::collections::HashSet<i32> = srv.mobs.list.iter().filter(|m| m.alive()).map(|m| m.eid).chain(srv.players.iter().filter(|p| !p.dead).map(|p| p.eid)).collect();
    get(srv).list[k].aggressors.retain(|a| alive.contains(&a.0) && (t - a.1).abs() <= 300);
    let (x0, y0, z0, x1, y1, z1) = get(srv).list[k].bounds();
    let inside = |m: &crate::mob::Mob| m.alive() && m.b.bb.max.x > x0 && m.b.bb.min.x < x1 && m.b.bb.max.y > y0 && m.b.bb.min.y < y1 && m.b.bb.max.z > z0 && m.b.bb.min.z < z1;
    // tf.k updateNumVillagers (20틱)
    if t % 20 == 0 {
        let n = srv.mobs.list.iter().filter(|m| m.kind == crate::mob::Kind::Villager && inside(m)).count() as i32;
        let v = &mut get(srv).list[k];
        v.pop = n;
        if n == 0 {
            v.reputation.clear();
        }
    }
    // tf.j updateNumIronGolems (30틱)
    if t % 30 == 0 {
        let n = srv.mobs.list.iter().filter(|m| m.kind == crate::mob::Kind::IronGolem && inside(m)).count() as i32;
        get(srv).list[k].golems = n;
    }
    // 철 골렘: 골렘 < 주민/10, 문 > 20, rand(7000) == 0
    let (vid, radius, golems, pop, doors, center) = {
        let v = &get(srv).list[k];
        (v.id, v.radius, v.golems, v.pop, v.doors.len(), v.center)
    };
    if golems < pop / 10 && doors > 20 && srv.mobs.rng().next_int_n(7000) == 0 {
        if let Some(p) = golem_spot(srv, k, center) {
            let seed = srv.mobs.rng().next_long();
            let mut g = crate::mob::Mob::new(crate::mob::Kind::IronGolem, p.0 as f64, p.1 as f64, p.2 as f64, seed);
            // ty.b(x,y,z) setPosition 만 (onInitialSpawn 없음, 방향 0)
            g.place(p.0 as f64, p.1 as f64, p.2 as f64, 0.0, 0.0);
            if let crate::mob::Extra::More(crate::mob::more::MoreExtra::Golem { village, .. }) = &mut g.x {
                *village = Some(vid);
            }
            g.home = Some((center, ((radius as f32 * 0.6) as i32) as f32));
            crate::mob::add(srv, g);
            get(srv).list[k].golems += 1;
        }
    }
}

/// tf.a(cj, 2, 4, 2) findRandomSpawnPos: 10번, 중심 ±8/±3/±8 — 마을 안 + 아래가 윗면 단단 + 2×4×2 가 정상 블록 아님
fn golem_spot(srv: &mut Server, k: usize, c: Pos) -> Option<Pos> {
    let t = crate::mob::blocks::table();
    for _ in 0..10 {
        let r = srv.mobs.rng();
        let p = (c.0 + r.next_int_n(16) - 8, c.1 + r.next_int_n(6) - 3, c.2 + r.next_int_n(16) - 8);
        if !get(srv).list[k].contains(p) {
            continue;
        }
        // adm.a(adq, cj) doesBlockHaveSolidTopSurface
        let ents = [];
        if !crate::mob::spawn::solid_top(&crate::mob::living::ctx(srv, &ents), p.0, p.1 - 1, p.2) {
            continue;
        }
        let mut ok = true;
        'b: for x in p.0 - 1..p.0 + 1 {
            for y in p.1..p.1 + 4 {
                for z in p.2 - 1..p.2 + 1 {
                    // afh.v() isNormalCube
                    if t.info(srv.world.get(x, y, z)).normal {
                        ok = false;
                        break 'b;
                    }
                }
            }
        }
        if ok {
            return Some(p);
        }
    }
    None
}

/// 시험용: 문 n 개(중심에 모아)·주민 pop·마지막 문 뒤 since 틱인 마을을 이 차원에 넣는다
#[cfg(test)]
pub(crate) fn test_village(srv: &mut Server, center: Pos, radius: i32, doors: usize, pop: i32, since: i32) -> u32 {
    let vs = get(srv);
    let mut v = vs.new_village();
    for _ in 0..doors {
        v.doors.push(Door { pos: center, inside: (1, 0), ts: 0, openings: 0 });
    }
    v.center = center;
    v.radius = radius;
    v.pop = pop;
    v.tick = since;
    v.stable = 0;
    let id = v.id;
    vs.list.push(v);
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn center_and_radius_follow_tf_n() {
        let mut v = Village::default();
        v.add_door(Door { pos: (0, 64, 0), inside: (1, 0), ts: 0, openings: 0 });
        v.add_door(Door { pos: (10, 64, 0), inside: (1, 0), ts: 0, openings: 0 });
        assert_eq!(v.center, (5, 64, 0));
        assert_eq!(v.radius, 32);
        v.add_door(Door { pos: (95, 64, 0), inside: (1, 0), ts: 0, openings: 0 });
        // 합 105/3 = 35 → 가장 먼 문 60² → 61
        assert_eq!(v.center, (35, 64, 0));
        assert_eq!(v.radius, 61);
        assert!(v.mating_season());
        v.tick = 100;
        v.end_mating_season();
        v.tick = 3699;
        assert!(!v.mating_season());
        v.tick = 3700;
        assert!(v.mating_season());
        assert_eq!(v.add_reputation("a", -40), -30);
        assert_eq!(v.add_reputation("a", 50), 10);
    }
}
