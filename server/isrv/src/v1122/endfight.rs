//! ---- fix12s-content ---- 1.12.2 엔드 싸움 관리자·끝 관문·엔드 수정 아이템 (audit712 #22).
//!
//! | 무엇 | 정품 1.12.2 |
//! |---|---|
//! | 싸움 관리자 (level.dat `DimensionData.1.DragonFight`, 드래곤 세우기·죽음·알·관문 20개) | ayr DragonFightManager |
//! | 귀환 포탈 받침 | azt WorldGenEndPodium |
//! | 되살리기 단계 (수정 4개 → 기둥 다시 짓기 → 드래곤) | ayq DragonSpawnManager |
//! | 끝 관문 블록 엔티티 (Age·ExitPortal·ExactTeleport, 순간이동·나갈 곳 찾기) | awf TileEntityEndGateway |
//! | 끝 관문 짓기 | azr WorldGenEndGateway (isrv_worldgen::end::end_gateway) |
//! | 엔드 수정 아이템 놓기 | ahz ItemEndCrystal |
//!
//! 정품과 다른 점 (미확인 포함): 처음 훑기(ayr.g/h)는 블록 엔티티 대신 (0,y,0) 기둥에서 받침 모양(azt 의 기반암 칸)만 맞춘다.
//! playEvent 3000·3001 은 64칸 안 플레이어에게만 (정품 sendToAllNearExcept 64). 블록 부수기(ayq c 의 destroyBlock)는
//! 부서짐 입자(2001) 없이 공기로. 관문 Age 는 메모리에서 세고 NBT 에는 관문이 바뀔 때만 쓴다.

use crate::nbt::{Compound, Tag};
use crate::proto::Out;
use crate::server::Server;
use isrv_worldgen::end::{end_gateway, end_island, spikes, Spawn};
use isrv_worldgen::rand::JavaRandom;
use std::collections::{HashMap, HashSet};

/// ayq 되살리기 단계 (a START · b PREPARING_TO_SUMMON_PILLARS · c SUMMONING_PILLARS · d SUMMONING_DRAGON · e END)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Start,
    Prepare,
    Pillars,
    Dragon,
    End,
}

#[derive(Clone, Debug, Default)]
pub struct Gate {
    /// awf.f Age
    pub age: i64,
    /// awf.g 식는 시간
    pub cooldown: i32,
    /// awf.h ExitPortal
    pub exit: Option<(i32, i32, i32)>,
    /// awf.i ExactTeleport
    pub exact: bool,
}

/// ayr DragonFightManager
#[derive(Clone, Debug)]
pub struct Mgr {
    /// ayr.k dragonKilled
    pub killed: bool,
    /// ayr.l previouslyKilled
    pub prev_killed: bool,
    /// ayr.m dragonUniqueId
    pub uuid: Option<u128>,
    /// ayr.e 남은 관문 번호
    pub gateways: Vec<i32>,
    /// ayr.o exitPortalLocation
    pub exit: Option<(i32, i32, i32)>,
    /// ayr.p respawnState · q respawnStateTicks · r crystals
    pub respawn: Option<Stage>,
    pub q: i32,
    pub respawn_crystals: Vec<i32>,
    /// ayr.n scanForLegacyFight
    scan: bool,
    /// ayr.g ticksSinceDragonSeen · i ticksSinceCrystalsScanned · j ticksSinceLastPlayerScan
    g: i32,
    i: i32,
    /// ayr.h aliveCrystals
    pub alive_crystals: i32,
    /// 이 차원 끝 관문 (청크에서 읽은 것 + 새로 지은 것)
    pub gates: HashMap<(i32, i32, i32), Gate>,
    gate_chunks: HashSet<(i32, i32)>,
}


impl Mgr {
    /// ayr(oo, fy) — `DragonFight` 컴파운드에서 (없으면 새 싸움: 죽음·이전 죽음 참, 관문 0..19 를 세계 시드로 섞음)
    pub fn load(c: Option<&Compound>, seed: i64) -> Mgr {
        let mut m = Mgr { killed: true, prev_killed: true, uuid: None, gateways: Vec::new(), exit: None, respawn: None, q: 0, respawn_crystals: Vec::new(), scan: true, g: 0, i: 0, alive_crystals: 0, gates: HashMap::new(), gate_chunks: HashSet::new() };
        if let Some(c) = c {
            if c.has("DragonKilled") {
                if c.has("DragonUUIDMost") {
                    m.uuid = Some(((c.int("DragonUUIDMost") as u64 as u128) << 64) | c.int("DragonUUIDLeast") as u64 as u128);
                }
                m.killed = c.boolean("DragonKilled");
                m.prev_killed = c.boolean("PreviouslyKilled");
                if c.boolean("IsRespawning") {
                    m.respawn = Some(Stage::Start);
                }
                if let Some(e) = c.compound("ExitPortalLocation") {
                    m.exit = Some((e.int("X") as i32, e.int("Y") as i32, e.int("Z") as i32));
                }
            }
            if let Some(Tag::List(_, v)) = c.get("Gateways") {
                m.gateways = v.iter().filter_map(|t| t.int()).map(|x| x as i32).collect();
                return m;
            }
        }
        m.gateways = (0..20).collect();
        shuffle(&mut m.gateways, &mut JavaRandom::new(seed));
        m
    }

    /// ayr.a() — 저장 컴파운드
    pub fn save(&self) -> Compound {
        let mut c = Compound::new();
        if let Some(u) = self.uuid {
            c.set("DragonUUIDMost", Tag::Long((u >> 64) as u64 as i64));
            c.set("DragonUUIDLeast", Tag::Long(u as u64 as i64));
        }
        c.set("DragonKilled", Tag::Byte(self.killed as i8));
        c.set("PreviouslyKilled", Tag::Byte(self.prev_killed as i8));
        if let Some((x, y, z)) = self.exit {
            let mut e = Compound::new();
            e.set("X", Tag::Int(x));
            e.set("Y", Tag::Int(y));
            e.set("Z", Tag::Int(z));
            c.set("ExitPortalLocation", Tag::Compound(e));
        }
        c.set("Gateways", Tag::List(3, self.gateways.iter().map(|&g| Tag::Int(g)).collect()));
        c
    }
}

/// java.util.Collections.shuffle (RandomAccess)
fn shuffle(v: &mut [i32], r: &mut JavaRandom) {
    let mut i = v.len();
    while i > 1 {
        let j = r.next_int_n(i as i32) as usize;
        v.swap(i - 1, j);
        i -= 1;
    }
}

// ───────── 세계 접근 ─────────

/// isrv_worldgen 장식 함수(관문·섬·기둥)를 서버 세계에 쓰는 다리
struct W<'a> {
    srv: &'a mut Server,
    #[allow(dead_code)]
    spawned: Vec<Spawn>,
}

impl isrv_worldgen::WorldAccess for W<'_> {
    fn get_block(&mut self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        self.srv.world.load_chunk(x >> 4, z >> 4);
        self.srv.world.get(x, y, z)
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u16) {
        if !(0..256).contains(&y) {
            return;
        }
        self.srv.world.load_chunk(x >> 4, z >> 4);
        if self.srv.world.get(x, y, z) != state {
            crate::tile::remove(self.srv, x, y, z);
            crate::tick::set_block(self.srv, x, y, z, state);
        }
    }
    fn height(&mut self, x: i32, z: i32) -> i32 {
        self.srv.world.top_y(x, z)
    }
    fn biome(&mut self, _x: i32, _z: i32) -> u8 {
        9
    }
    fn set_tile(&mut self, x: i32, y: i32, z: i32, t: isrv_worldgen::structure::Tile) {
        crate::tile::put_nbt(self.srv, x, y, z, crate::gen_vanilla::tile_nbt(x, y, z, &t));
    }
}

fn get(srv: &mut Server, x: i32, y: i32, z: i32) -> u16 {
    if !(0..256).contains(&y) {
        return 0;
    }
    srv.world.load_chunk(x >> 4, z >> 4);
    srv.world.get(x, y, z)
}

fn set(srv: &mut Server, x: i32, y: i32, z: i32, s: u16) {
    if !(0..256).contains(&y) {
        return;
    }
    srv.world.load_chunk(x >> 4, z >> 4);
    if srv.world.get(x, y, z) != s {
        crate::tile::remove(srv, x, y, z);
        crate::tick::set_block(srv, x, y, z, s);
    }
}

/// World.playEvent(id, pos, 0) — 64칸 안 (S28, 전역 아님)
fn event(srv: &Server, id: i32, (x, y, z): (i32, i32, i32)) {
    let mut o = Out::id(0x28);
    o.i32(id).pos(x, y, z).i32(0).bool(false);
    for p in srv.players.iter().filter(|p| p.joined) {
        let (dx, dy, dz) = (p.x - x as f64, p.y - y as f64, p.z - z as f64);
        if dx * dx + dy * dy + dz * dz < 64.0 * 64.0 {
            p.conn.send_raw(o.0.clone());
        }
    }
}

/// adm.r(cj) getTopSolidOrLiquidBlock 의 y (막는 재질 — 잎 빼고 — 바로 위)
pub(crate) fn top_solid(srv: &mut Server, x: i32, z: i32) -> i32 {
    let mut y = srv.world.top_y(x, z).max(0) + 1;
    while y > 0 {
        let id = get(srv, x, y - 1, z) >> 4;
        let r = crate::block::row(id);
        if r.blocks_move && !matches!(id, 18 | 161) {
            break;
        }
        y -= 1;
    }
    y
}

fn mgr(srv: &mut Server) -> &mut Mgr {
    if srv.dims.here.end.mgr12.is_none() {
        let seed = srv.level.seed();
        let c = srv.level.data.compound("DimensionData").and_then(|d| d.compound("1")).and_then(|d| d.compound("DragonFight")).cloned();
        srv.dims.here.end.mgr12 = Some(Box::new(Mgr::load(c.as_ref(), seed)));
        store(srv);
    }
    srv.dims.here.end.mgr12.as_mut().unwrap()
}

/// level.dat `DimensionData.1.DragonFight` 에 쓴다 (WorldServer.saveLevel → ays.q → ayr.a)
fn store(srv: &mut Server) {
    let Some(m) = srv.dims.here.end.mgr12.as_ref() else { return };
    let fight = m.save();
    let d = &mut srv.level.data;
    if d.compound("DimensionData").is_none() {
        d.set("DimensionData", Tag::Compound(Compound::new()));
    }
    let dd = d.compound_mut("DimensionData").unwrap();
    if dd.compound("1").is_none() {
        dd.set("1", Tag::Compound(Compound::new()));
    }
    dd.compound_mut("1").unwrap().set("DragonFight", Tag::Compound(fight));
}

/// ayr.d() — 처음 잡은 뒤인가 (드래곤 경험치 12000/500)
pub fn previously_killed(srv: &mut Server) -> bool {
    !crate::ver::current().v19() || srv.world.dim != 1 || mgr(srv).prev_killed
}

// ───────── 틱 ─────────

/// ayr.b() — 엔드 차원 틱마다 (end::tick)
pub fn tick(srv: &mut Server) {
    if srv.world.dim != 1 {
        return;
    }
    mgr(srv);
    ingest_gates(srv);
    tick_gates(srv);
    // vk.a(살아 있음) + 0,128,0 에서 192칸 안 (보스 막대 플레이어)
    let fighting = srv.players.iter().any(|p| p.joined && !p.dead && p.x * p.x + (p.y - 128.0).powi(2) + p.z * p.z < 192.0 * 192.0);
    if !fighting {
        return;
    }
    if mgr(srv).scan {
        // 이전 싸움 훑기: 둘레 -8..8 청크를 올리고 받침이 있나, 드래곤이 있나
        load_around(srv);
        crate::end::ingest(srv);
        mgr(srv).scan = false;
        let portal = find_portal(srv).is_some();
        if portal {
            eprintln!("[isrv] Found that the dragon has been killed in this world already.");
            mgr(srv).prev_killed = true;
        } else {
            eprintln!("[isrv] Found that the dragon has not yet been killed in this world.");
            mgr(srv).prev_killed = false;
            podium(srv, false);
        }
        match srv.dims.here.end.dragon.as_ref().map(|d| d.uuid) {
            None => mgr(srv).killed = true,
            Some(u) => {
                let m = mgr(srv);
                m.uuid = Some(u);
                m.killed = false;
                if !portal {
                    // But we didn't have a portal, let's remove it.
                    if let Some(mut d) = srv.dims.here.end.dragon.take() {
                        let eid = d.eid;
                        crate::end::untrack_dragon(srv, &mut d, eid);
                    }
                    mgr(srv).uuid = None;
                }
            }
        }
        let m = mgr(srv);
        if !m.prev_killed && m.killed {
            m.killed = false;
        }
        store(srv);
    }
    if mgr(srv).respawn.is_some() {
        respawn_tick(srv);
    }
    if !mgr(srv).killed {
        let have = srv.dims.here.end.dragon.as_ref().map(|d| d.uuid);
        if have.is_some() && have == mgr(srv).uuid {
            // abd.n → ayr.b(abd) updateDragon: g = 0
            mgr(srv).g = 0;
        }
        let m = mgr(srv);
        m.g += 1;
        if m.uuid.is_none() || m.g >= 1200 {
            load_around(srv);
            crate::end::ingest(srv);
            match srv.dims.here.end.dragon.as_ref().map(|d| d.uuid) {
                None => spawn_dragon(srv),
                Some(u) => mgr(srv).uuid = Some(u),
            }
            mgr(srv).g = 0;
            store(srv);
        }
        let m = mgr(srv);
        m.i += 1;
        if m.i >= 100 {
            count_crystals(srv);
        }
    }
}

/// ayr.i() — 둘레 -8..8 청크 올리기
fn load_around(srv: &mut Server) {
    for cx in -8..=8 {
        for cz in -8..=8 {
            srv.world.load_chunk(cx, cz);
        }
    }
}

/// ayr.k() — 기둥 상자 안 산 수정 수
fn count_crystals(srv: &mut Server) {
    let seed = srv.level.seed();
    let n = spikes(seed)
        .iter()
        .map(|s| {
            let (x0, z0, x1, z1) = ((s.x - s.r) as f64, (s.z - s.r) as f64, (s.x + s.r) as f64, (s.z + s.r) as f64);
            srv.dims.here.end.crystals.iter().filter(|c| !c.dead && c.x + 1.0 > x0 && c.x - 1.0 < x1 && c.z + 1.0 > z0 && c.z - 1.0 < z1).count() as i32
        })
        .sum();
    let m = mgr(srv);
    m.i = 0;
    m.alive_crystals = n;
}

/// azt 받침의 기반암 칸이 (0,y,0) 가운데로 다 있나 (ayr.f BlockPattern 의 `#` 칸)
fn podium_at(srv: &mut Server, y: i32) -> bool {
    let b = |srv: &mut Server, x: i32, yy: i32, z: i32| get(srv, x, yy, z) >> 4 == 7;
    for dy in 1..=3 {
        if !b(srv, 0, y + dy, 0) {
            return false;
        }
    }
    // 받침 높이: 가운데 + 거리 2.5..3.5 고리
    if !b(srv, 0, y, 0) {
        return false;
    }
    let ring: [(i32, i32); 12] = [(-1, -3), (0, -3), (1, -3), (-2, -2), (2, -2), (-3, -1), (3, -1), (-3, 0), (3, 0), (-3, 1), (3, 1), (-1, 3)];
    for (dx, dz) in ring.iter().chain([(0, 3), (1, 3), (-2, 2), (2, 2)].iter()) {
        if !b(srv, *dx, y, *dz) {
            return false;
        }
    }
    // 아래 원판 (가운데 3·5·5·5·3)
    for dz in -2..=2i32 {
        let w = if dz.abs() == 2 { 1 } else { 2 };
        for dx in -w..=w {
            if !b(srv, dx, y - 1, dz) {
                return false;
            }
        }
    }
    true
}

/// ayr.h() findExitPortal — (0,0) 높이부터 아래로
fn find_portal(srv: &mut Server) -> Option<(i32, i32, i32)> {
    if let Some(e) = mgr(srv).exit {
        if podium_at(srv, e.1) {
            return Some(e);
        }
    }
    let top = srv.world.top_y(0, 0);
    for y in (0..=top).rev() {
        if podium_at(srv, y) {
            let m = mgr(srv);
            if m.exit.is_none() {
                m.exit = Some((0, y, 0));
            }
            return Some((0, y, 0));
        }
    }
    None
}

/// ayr.a(boolean) generatePortal → azt.b
fn podium(srv: &mut Server, active: bool) {
    if mgr(srv).exit.is_none() {
        let mut y = top_solid(srv, 0, 0) - 1;
        while get(srv, 0, y, 0) >> 4 == 7 && y > 63 {
            y -= 1;
        }
        mgr(srv).exit = Some((0, y, 0));
    }
    let (cx, cy, cz) = mgr(srv).exit.unwrap();
    for x in cx - 4..=cx + 4 {
        for y in cy - 1..=cy + 32 {
            for z in cz - 4..=cz + 4 {
                // fq.h(x,y,z) getDistance(가운데 x, 이 칸 y, 가운데 z) — 수평 거리
                let d = (((x - cx) * (x - cx) + (z - cz) * (z - cz)) as f64).sqrt();
                if d > 3.5 {
                    continue;
                }
                if y < cy {
                    if d <= 2.5 {
                        set(srv, x, y, z, 7 << 4);
                    } else {
                        set(srv, x, y, z, 121 << 4);
                    }
                } else if y > cy {
                    set(srv, x, y, z, 0);
                } else if d > 2.5 {
                    set(srv, x, y, z, 7 << 4);
                } else if active {
                    set(srv, x, y, z, 119 << 4);
                } else {
                    set(srv, x, y, z, 0);
                }
            }
        }
    }
    for k in 0..4 {
        set(srv, cx, cy + k, cz, 7 << 4);
    }
    // 횃불 (auq facing): 북(z−1)=4 · 동(x+1)=1 · 남(z+1)=3 · 서(x−1)=2
    set(srv, cx, cy + 2, cz - 1, (50 << 4) | 4);
    set(srv, cx + 1, cy + 2, cz, (50 << 4) | 1);
    set(srv, cx, cy + 2, cz + 1, (50 << 4) | 3);
    set(srv, cx - 1, cy + 2, cz, (50 << 4) | 2);
}

/// ayr.m() createNewDragon — (0,128,0), HoldingPattern, yaw = world.rand × 360
fn spawn_dragon(srv: &mut Server) {
    srv.world.load_chunk(0, 0);
    let f = &mut srv.dims.here.end;
    let yaw = f.rng().next_float() * 360.0;
    let seed = f.rng().next_long();
    let mut d = crate::end::Dragon::new(0.0, 128.0, 0.0, yaw, seed);
    // ayr.o: abd.de().a(abt.a) HoldingPattern
    crate::v1122::dragon12::set_phase(&mut d, crate::v1122::dragon12::HOLDING);
    let u = d.uuid;
    f.dragon = Some(d);
    mgr(srv).uuid = Some(u);
}

/// ayr.a(abd) processDragonDeath
pub fn dragon_killed(srv: &mut Server, uuid: u128) {
    if mgr(srv).uuid != Some(uuid) {
        return;
    }
    podium(srv, true);
    spawn_new_gateway(srv);
    if !mgr(srv).prev_killed {
        // 알: (0,0) 높이표 칸
        let y = srv.world.top_y(0, 0);
        set(srv, 0, y, 0, 122 << 4);
    }
    let m = mgr(srv);
    m.prev_killed = true;
    m.killed = true;
    store(srv);
}

/// ayr.l() — 남은 관문 하나를 (96cos, 75, 96sin) 에
fn spawn_new_gateway(srv: &mut Server) {
    let Some(k) = mgr(srv).gateways.pop() else { return };
    let a = 2.0 * (-std::f64::consts::PI + (std::f64::consts::PI / 20.0) * k as f64);
    let p = ((96.0 * a.cos()) as i32, 75, (96.0 * a.sin()) as i32);
    event(srv, 3000, p);
    let mut w = W { srv, spawned: Vec::new() };
    end_gateway(&mut w, p.0, p.1, p.2);
    new_gate(srv, p, None, false);
}

fn new_gate(srv: &mut Server, p: (i32, i32, i32), exit: Option<(i32, i32, i32)>, exact: bool) {
    let t = isrv_worldgen::structure::Tile::EndGateway { exit, exact, age: 0 };
    crate::tile::put_nbt(srv, p.0, p.1, p.2, crate::gen_vanilla::tile_nbt(p.0, p.1, p.2, &t));
    mgr(srv).gates.insert(p, Gate { age: 0, cooldown: 0, exit, exact });
    crate::tile::send_update_later(srv, p.0, p.1, p.2);
}

// ───────── 되살리기 (ayr.e · ayq) ─────────

/// ayr.e() respawnDragon — 수정 아이템을 놓은 뒤: 귀환 포탈 둘레 네 방향 2칸에 수정이 다 있으면 시작
pub fn try_respawn(srv: &mut Server) {
    let m = mgr(srv);
    if !m.killed || m.respawn.is_some() {
        return;
    }
    if m.exit.is_none() && find_portal(srv).is_none() {
        podium(srv, true);
    }
    let Some((x, y, z)) = mgr(srv).exit else { return };
    let mut list = Vec::new();
    for (dx, dz) in [(0, -2), (2, 0), (0, 2), (-2, 0)] {
        let (bx, by, bz) = ((x + dx) as f64, (y + 1) as f64, (z + dz) as f64);
        let found: Vec<i32> = srv
            .dims
            .here
            .end
            .crystals
            .iter()
            .filter(|c| !c.dead && c.x + 1.0 > bx && c.x - 1.0 < bx + 1.0 && c.y + 2.0 > by && c.y < by + 1.0 && c.z + 1.0 > bz && c.z - 1.0 < bz + 1.0)
            .map(|c| c.eid)
            .collect();
        if found.is_empty() {
            return;
        }
        list.extend(found);
    }
    // ayr.a(List): 받침 기반암·포탈을 엔드 돌로 (찾을 때마다), 새 (꺼진) 받침
    while let Some((px, py, pz)) = find_portal(srv) {
        for xx in px - 3..=px + 3 {
            for yy in py - 1..=py + 3 {
                for zz in pz - 3..=pz + 3 {
                    if matches!(get(srv, xx, yy, zz) >> 4, 7 | 119) {
                        set(srv, xx, yy, zz, 121 << 4);
                    }
                }
            }
        }
        if podium_at(srv, py) {
            break;
        }
    }
    let m = mgr(srv);
    m.respawn = Some(Stage::Start);
    m.q = 0;
    m.respawn_crystals = list;
    podium(srv, false);
}

fn set_beam(srv: &mut Server, eids: &[i32], beam: Option<(i32, i32, i32)>) {
    for c in srv.dims.here.end.crystals.iter_mut().filter(|c| eids.contains(&c.eid)) {
        c.beam = beam;
        c.meta_dirty = true;
    }
}

/// ayq 단계 한 틱 (ayr.b 의 this.p.a(…, this.q++, …))
fn respawn_tick(srv: &mut Server) {
    let (stage, q, list) = {
        let m = mgr(srv);
        let q = m.q;
        m.q += 1;
        (m.respawn.unwrap(), q, m.respawn_crystals.clone())
    };
    // 수정이 사라졌으면 (정품: r == null 이면 멈추고 처음부터) — 목록 그대로 둔다
    let seed = srv.level.seed();
    match stage {
        Stage::Start => {
            set_beam(srv, &list, Some((0, 128, 0)));
            set_stage(srv, Stage::Prepare);
        }
        Stage::Prepare => {
            if q < 100 {
                if q == 0 || q == 50 || q == 51 || q == 52 || q >= 95 {
                    event(srv, 3001, (0, 128, 0));
                }
            } else {
                set_stage(srv, Stage::Pillars);
            }
        }
        Stage::Pillars => {
            let (start, end) = (q % 40 == 0, q % 40 == 39);
            if start || end {
                let sp = spikes(seed);
                let k = (q / 40) as usize;
                if k < sp.len() {
                    let s = sp[k];
                    if start {
                        set_beam(srv, &list, Some((s.x, s.h + 1, s.z)));
                    } else {
                        for x in s.x - 10..=s.x + 10 {
                            for y in s.h - 10..=s.h + 10 {
                                for z in s.z - 10..=s.z + 10 {
                                    if get(srv, x, y, z) != 0 {
                                        set(srv, x, y, z, 0);
                                    }
                                }
                            }
                        }
                        let _ = crate::mob::explode::explode(srv, None, (s.x as f32 + 0.5) as f64, s.h as f64, (s.z as f32 + 0.5) as f64, 5.0, true);
                        // bas: 무적 + 빛줄기 (0,128,0)
                        let mut w = W { srv, spawned: Vec::new() };
                        let mut r = JavaRandom::new(seed ^ q as i64);
                        let mut out = Vec::new();
                        isrv_worldgen::end::spike12(&mut w, &mut r, &s, &mut out);
                        let spawned = out;
                        for sp in spawned {
                            if let Spawn::Crystal(x, y, z, yaw) = sp {
                                let f = &mut srv.dims.here.end;
                                let mut c = crate::end::Crystal::new(x, y, z, yaw, f.rng());
                                c.invulnerable = true;
                                c.beam = Some((0, 128, 0));
                                f.crystals.push(c);
                            }
                        }
                    }
                } else if start {
                    set_stage(srv, Stage::Dragon);
                }
            }
        }
        Stage::Dragon => {
            if q >= 100 {
                set_stage(srv, Stage::End);
                reset_spike_crystals(srv);
                for eid in list {
                    let Some(c) = srv.dims.here.end.crystals.iter().find(|c| c.eid == eid && !c.dead) else { continue };
                    let (x, y, z) = (c.x, c.y, c.z);
                    let _ = crate::mob::explode::explode(srv, Some(eid), x, y, z, 6.0, false);
                    crate::end::remove_crystal(srv, eid);
                }
            } else if q >= 80 {
                event(srv, 3001, (0, 128, 0));
            } else if q == 0 {
                set_beam(srv, &list, Some((0, 128, 0)));
            } else if q < 5 {
                event(srv, 3001, (0, 128, 0));
            }
        }
        Stage::End => {}
    }
}

/// ayr.a(ayq) setRespawnState
fn set_stage(srv: &mut Server, s: Stage) {
    let m = mgr(srv);
    m.q = 0;
    if s == Stage::End {
        m.respawn = None;
        m.killed = false;
        spawn_dragon(srv);
        for pi in 0..srv.players.len() {
            if srv.world.dim == 1 {
                super::advance::summoned(srv, pi, super::advance::Ent { name: Some("ender_dragon"), pos: (0.0, 128.0, 0.0) });
            }
        }
        store(srv);
    } else {
        m.respawn = Some(s);
    }
}

/// ayr.f() resetSpikeCrystals — 기둥 상자 안 수정의 무적·빛줄기 끄기
fn reset_spike_crystals(srv: &mut Server) {
    let seed = srv.level.seed();
    for s in spikes(seed) {
        let (x0, z0, x1, z1) = ((s.x - s.r) as f64, (s.z - s.r) as f64, (s.x + s.r) as f64, (s.z + s.r) as f64);
        for c in srv.dims.here.end.crystals.iter_mut().filter(|c| c.x + 1.0 > x0 && c.x - 1.0 < x1 && c.z + 1.0 > z0 && c.z - 1.0 < z1) {
            c.invulnerable = false;
            c.beam = None;
            c.meta_dirty = true;
        }
    }
}

/// ayr.a(abc, ur) onCrystalDestroyed — 되살리기 수정이면 멈추고 포탈 다시 켜기, 아니면 수 다시 세기
pub fn crystal_destroyed(srv: &mut Server, eid: i32) {
    if srv.world.dim != 1 {
        return;
    }
    let m = mgr(srv);
    if m.respawn.is_some() && m.respawn_crystals.contains(&eid) {
        m.respawn = None;
        m.q = 0;
        reset_spike_crystals(srv);
        podium(srv, true);
    } else {
        count_crystals(srv);
    }
}

// ───────── 끝 관문 (awf) ─────────

/// 새로 올라온 청크의 EndGateway 타일을 관문 목록에 (내려간 청크 것은 뺀다)
fn ingest_gates(srv: &mut Server) {
    let world = &srv.world;
    let new: Vec<(i32, i32)> = world.chunks.keys().filter(|k| !srv.dims.here.end.mgr12.as_ref().unwrap().gate_chunks.contains(k)).copied().collect();
    let mut found = Vec::new();
    for k in &new {
        for t in world.chunks[k].extra.list("TileEntities") {
            let Some(c) = t.compound() else { continue };
            if c.str("id") != "EndGateway" {
                continue;
            }
            let p = (c.int("x") as i32, c.int("y") as i32, c.int("z") as i32);
            let exit = c.compound("ExitPortal").map(|e| (e.int("X") as i32, e.int("Y") as i32, e.int("Z") as i32));
            found.push((p, Gate { age: c.int("Age"), cooldown: 0, exit, exact: c.boolean("ExactTeleport") }));
        }
    }
    let m = srv.dims.here.end.mgr12.as_mut().unwrap();
    m.gate_chunks.retain(|k| world.chunks.contains_key(k));
    m.gate_chunks.extend(new);
    m.gates.retain(|p, _| world.chunks.contains_key(&(p.0 >> 4, p.2 >> 4)));
    for (p, g) in found {
        m.gates.entry(p).or_insert(g);
    }
}

/// awf.e() update
fn tick_gates(srv: &mut Server) {
    let keys: Vec<(i32, i32, i32)> = mgr(srv).gates.keys().copied().collect();
    for p in keys {
        if srv.world.get(p.0, p.1, p.2) >> 4 != isrv_worldgen::end::END_GATEWAY {
            mgr(srv).gates.remove(&p);
            continue;
        }
        let g = mgr(srv).gates.get_mut(&p).unwrap();
        let cooling = g.cooldown > 0;
        g.age += 1;
        if cooling {
            g.cooldown -= 1;
            continue;
        }
        let age = g.age;
        // 관문 칸 상자 안 첫 엔티티 (플레이어 먼저 — 정품은 목록 순서)
        let bb = crate::mob::phys::Aabb::new(p.0 as f64, p.1 as f64, p.2 as f64, p.0 as f64 + 1.0, p.1 as f64 + 1.0, p.2 as f64 + 1.0);
        let who = srv.players.iter().position(|q| q.joined && !q.dead && q.bb().intersects(&bb));
        if let Some(i) = who {
            teleport(srv, p, i);
        } else if age % 2400 == 0 {
            beam(srv, p);
        }
    }
}

/// awf.h() triggerCooldown — 식는 40틱 + 블록 동작 1
fn beam(srv: &mut Server, p: (i32, i32, i32)) {
    if let Some(g) = mgr(srv).gates.get_mut(&p) {
        g.cooldown = 40;
    }
    let mut o = Out::id(0x24);
    o.pos(p.0, p.1, p.2).u8(1).u8(0).varint(isrv_worldgen::end::END_GATEWAY as i32);
    srv.broadcast(o);
}

/// awf.a(vg) teleportEntity
fn teleport(srv: &mut Server, p: (i32, i32, i32), i: usize) {
    mgr(srv).gates.get_mut(&p).unwrap().cooldown = 100;
    if mgr(srv).gates[&p].exit.is_none() {
        find_exit(srv, p);
    }
    let g = mgr(srv).gates[&p].clone();
    if let Some(e) = g.exit {
        let t = if g.exact { e } else { let b = highest(srv, e, 5, false); (b.0, b.1 + 1, b.2) };
        let (yaw, pitch) = (srv.players[i].yaw, srv.players[i].pitch);
        super::advance::entered_block(srv, i, isrv_worldgen::end::END_GATEWAY);
        srv.teleport(i, Some((t.0 as f64 + 0.5, t.1 as f64 + 0.5, t.2 as f64 + 0.5, yaw, pitch)));
    }
    beam(srv, p);
}

/// awf.a(amu, et, int, boolean) — 둘레 r 안에서 가장 높은 꽉 찬 블록 (center=false 면 가운데 줄 빼고, 기반암 빼고)
fn highest(srv: &mut Server, at: (i32, i32, i32), r: i32, center: bool) -> (i32, i32, i32) {
    let mut best: Option<(i32, i32, i32)> = None;
    for dx in -r..=r {
        for dz in -r..=r {
            if dx == 0 && dz == 0 && !center {
                continue;
            }
            let floor = best.map(|b| b.1).unwrap_or(0);
            let mut y = 255;
            while y > floor {
                let id = get(srv, at.0 + dx, y, at.2 + dz) >> 4;
                if crate::block::row(id).opaque_cube && (center || id != 7) {
                    best = Some((at.0 + dx, y, at.2 + dz));
                    break;
                }
                y -= 1;
            }
        }
    }
    best.unwrap_or(at)
}

/// 청크 가장 높은 블록이 있는 단면 바닥 y (axw.g getTopFilledSegment — 빈 청크 0)
fn top_segment(srv: &mut Server, cx: i32, cz: i32) -> i32 {
    srv.world.load_chunk(cx, cz);
    for y in (0..256).rev() {
        for z in 0..16 {
            for x in 0..16 {
                if srv.world.get(cx * 16 + x, y, cz * 16 + z) != 0 {
                    return y & !15;
                }
            }
        }
    }
    0
}

/// awf.k() findExitPortal — 관문 방향으로 1024칸 → 땅 찾기 → 둘레 16 가장 높은 곳 위 10칸에 짝 관문
fn find_exit(srv: &mut Server, p: (i32, i32, i32)) {
    let l = ((p.0 as f64).powi(2) + (p.2 as f64).powi(2)).sqrt();
    let (nx, nz) = if l < 1.0e-4 { (0.0, 0.0) } else { (p.0 as f64 / l, p.2 as f64 / l) };
    let (mut vx, mut vz) = (nx * 1024.0, nz * 1024.0);
    let chunk = |v: f64| (v / 16.0).floor() as i32;
    let mut n = 16;
    while top_segment(srv, chunk(vx), chunk(vz)) > 0 && {
        n -= 1;
        n >= 0
    } {
        vx += nx * -16.0;
        vz += nz * -16.0;
    }
    let mut n = 16;
    while top_segment(srv, chunk(vx), chunk(vz)) == 0 && {
        n -= 1;
        n >= 0
    } {
        vx += nx * 16.0;
        vz += nz * 16.0;
    }
    let (cx, cz) = (chunk(vx), chunk(vz));
    // awf.a(axw) findSpawnpointInChunk: 엔드 돌 + 위 두 칸이 꽉 찬 블록 아님, 원점에서 가장 가까운 것
    let top = top_segment(srv, cx, cz) + 15;
    let mut best: Option<((i32, i32, i32), f64)> = None;
    for x in cx * 16..cx * 16 + 16 {
        for y in 30..=top {
            for z in cz * 16..cz * 16 + 16 {
                if get(srv, x, y, z) >> 4 == 121 && !crate::block::row(get(srv, x, y + 1, z) >> 4).opaque_cube && !crate::block::row(get(srv, x, y + 2, z) >> 4).opaque_cube {
                    let d = (x as f64).powi(2) + (y as f64).powi(2) + (z as f64).powi(2);
                    if best.is_none_or(|b| d < b.1) {
                        best = Some(((x, y, z), d));
                    }
                }
            }
        }
    }
    let at = match best {
        Some((b, _)) => b,
        None => {
            let h = ((vx + 0.5).floor() as i32, 75, (vz + 0.5).floor() as i32);
            // BlockPos.toLong 씨앗
            let key = (((h.0 as i64) & 0x3FFFFFF) << 38) | (((h.1 as i64) & 0xFFF) << 26) | ((h.2 as i64) & 0x3FFFFFF);
            let mut w = W { srv, spawned: Vec::new() };
            end_island(&mut w, &mut JavaRandom::new(key), h.0, h.1, h.2);
            h
        }
    };
    let top = highest(srv, at, 16, true);
    let e = (top.0, top.1 + 10, top.2);
    let mut w = W { srv, spawned: Vec::new() };
    end_gateway(&mut w, e.0, e.1, e.2);
    new_gate(srv, e, Some(p), false);
    let g = mgr(srv).gates.get_mut(&p).unwrap();
    g.exit = Some(e);
    let t = isrv_worldgen::structure::Tile::EndGateway { exit: Some(e), exact: g.exact, age: g.age };
    crate::tile::put_nbt(srv, p.0, p.1, p.2, crate::gen_vanilla::tile_nbt(p.0, p.1, p.2, &t));
}

// ───────── 엔드 수정 아이템 (ahz) ─────────

fn replaceable(id: u16) -> bool {
    matches!(id, 0 | 8 | 9 | 10 | 11 | 31 | 32 | 51 | 78 | 106 | 175)
}

/// ahz.a onItemUse: 흑요석·기반암 위, 위 두 칸이 비고 엔티티 없으면 수정 (바닥판 안 보임). 엔드면 되살리기 검사
pub fn use_crystal_item(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> bool {
    if !matches!(srv.world.get(x, y, z) >> 4, 49 | 7) || srv.players[i].mode == 3 {
        return false;
    }
    if !replaceable(srv.world.get(x, y + 1, z) >> 4) || !replaceable(srv.world.get(x, y + 2, z) >> 4) {
        return false;
    }
    let bb = crate::mob::phys::Aabb::new(x as f64, (y + 1) as f64, z as f64, x as f64 + 1.0, (y + 3) as f64, z as f64 + 1.0);
    let busy = srv.players.iter().any(|p| p.joined && !p.dead && !p.spectator() && p.bb().intersects(&bb))
        || srv.mobs.list.iter().any(|m| !m.removed && m.alive() && m.b.bb.intersects(&bb))
        || srv.dims.here.end.crystals.iter().any(|c| !c.dead && c.bb().intersects(&bb));
    if busy {
        return false;
    }
    let f = &mut srv.dims.here.end;
    let mut c = crate::end::Crystal::new((x as f32 + 0.5) as f64, (y + 1) as f64, (z as f32 + 0.5) as f64, 0.0, f.rng());
    c.show_bottom = false;
    f.crystals.push(c);
    if !srv.players[i].creative() {
        let h = srv.players[i].inv.held;
        if let Some(it) = &mut srv.players[i].inv.main[h] {
            it.count -= 1;
            if it.count <= 0 {
                srv.players[i].inv.main[h] = None;
            }
        }
    }
    if srv.world.dim == 1 {
        try_respawn(srv);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ayr 새 싸움: 관문 0..19 를 Random(시드) 로 섞고 저장·읽기 왕복
    #[test]
    fn fight_roundtrip_and_shuffle() {
        let m = Mgr::load(None, 12345);
        let mut want: Vec<i32> = (0..20).collect();
        shuffle(&mut want, &mut JavaRandom::new(12345));
        assert_eq!(m.gateways, want);
        assert!(m.killed && m.prev_killed);
        let mut m2 = m.clone();
        m2.killed = false;
        m2.prev_killed = false;
        m2.uuid = Some(0x1234_5678_9abc_def0_1122_3344_5566_7788);
        m2.exit = Some((0, 64, 0));
        m2.gateways.pop();
        let c = m2.save();
        let back = Mgr::load(Some(&c), 99);
        assert_eq!((back.killed, back.prev_killed, back.uuid, back.exit, back.gateways.len()), (false, false, m2.uuid, Some((0, 64, 0)), 19));
    }

    fn server(tag: &str) -> Server {
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut srv = crate::server::test_server(tag, 1);
        srv.props.ver = crate::ver::SrvVer::V1_12_2;
        srv.world.dim = 1;
        let (conn, _rx) = crate::conn::Conn::test();
        std::mem::forget(_rx);
        let mut p = crate::player::Player::new(100, "w".into(), 100, conn);
        p.joined = true;
        p.x = 5.5;
        p.y = 4.0;
        p.z = 5.5;
        p.mode = 1;
        srv.players.push(p);
        srv
    }

    /// 새 1.12 엔드: 받침(꺼짐)·드래곤 → 죽음: 포탈 켜짐·관문·알 → 수정 4개로 되살리기 → 새 드래곤
    #[test]
    fn fight_spawn_kill_respawn() {
        let mut srv = server("ef-fight");
        crate::end::tick(&mut srv);
        let m = srv.dims.here.end.mgr12.as_ref().unwrap();
        assert!(!m.prev_killed && !m.killed);
        let (ex, ey, ez) = m.exit.unwrap();
        assert_eq!((ex, ez), (0, 0));
        assert!(srv.dims.here.end.dragon.is_some(), "관리자가 드래곤을 세운다");
        for k in 0..4 {
            assert_eq!(srv.world.get(0, ey + k, 0) >> 4, 7, "가운데 기둥");
        }
        assert_eq!(srv.world.get(0, ey, 2) >> 4, 0, "꺼진 받침");
        assert_eq!(srv.world.get(3, ey, 0) >> 4, 7, "고리");
        assert_eq!(srv.world.get(0, ey + 2, -1), (50 << 4) | 4, "북쪽 횃불");
        // 드래곤 죽음 끝
        let gate = *srv.dims.here.end.mgr12.as_ref().unwrap().gateways.last().unwrap();
        {
            let d = srv.dims.here.end.dragon.as_mut().unwrap();
            d.health = 0.0;
            d.death = 199;
        }
        crate::end::tick(&mut srv);
        assert!(srv.dims.here.end.dragon.is_none());
        let m = srv.dims.here.end.mgr12.as_ref().unwrap();
        assert!(m.prev_killed && m.killed && m.gateways.len() == 19);
        assert_eq!(srv.world.get(0, ey, 2) >> 4, 119, "켜진 포탈");
        let a = 2.0 * (-std::f64::consts::PI + (std::f64::consts::PI / 20.0) * gate as f64);
        let (gx, gz) = ((96.0 * a.cos()) as i32, (96.0 * a.sin()) as i32);
        assert_eq!(srv.world.get(gx, 75, gz) >> 4, 209, "관문 ({gx},75,{gz})");
        assert_eq!(srv.world.get(gx, 76, gz) >> 4, 7);
        assert!(m.gates.contains_key(&(gx, 75, gz)));
        assert_eq!(srv.world.get(0, ey + 4, 0) >> 4, 122, "처음 잡으면 알 (기둥 위)");
        // 수정 4개 (고리 바깥 기반암 위)
        for (dx, dz) in [(0, 3), (3, 0), (0, -3), (-3, 0)] {
            assert!(use_crystal_item(&mut srv, 0, dx, ey, dz), "수정 {dx},{dz}");
        }
        assert_eq!(srv.dims.here.end.mgr12.as_ref().unwrap().respawn, Some(Stage::Start));
        assert_eq!(srv.world.get(0, ey, 2) >> 4, 0, "되살리기 중 포탈 끔");
        let mut guard = 0;
        while srv.dims.here.end.dragon.is_none() && guard < 2000 {
            crate::end::tick(&mut srv);
            guard += 1;
        }
        assert!(srv.dims.here.end.dragon.is_some(), "되살린 드래곤 ({guard}틱)");
        assert!((600..700).contains(&guard), "단계 길이 {guard}");
        let m = srv.dims.here.end.mgr12.as_ref().unwrap();
        assert!(!m.killed && m.respawn.is_none());
        // 되살리기 수정은 터져 없어지고, 다시 지은 기둥 수정 10개는 무적 풀림
        let seed = srv.level.seed();
        let sp = spikes(seed);
        let on_spikes = srv.dims.here.end.crystals.iter().filter(|c| sp.iter().any(|s| (c.x - (s.x as f64 + 0.5)).abs() < 0.01 && (c.z - (s.z as f64 + 0.5)).abs() < 0.01)).count();
        assert_eq!(on_spikes, 10);
        assert!(srv.dims.here.end.crystals.iter().all(|c| !c.invulnerable && c.beam.is_none()));
        assert_eq!(srv.world.get(sp[0].x, sp[0].h, sp[0].z) >> 4, 7, "기둥 꼭대기 기반암");
        let dd = srv.level.data.compound("DimensionData").unwrap().compound("1").unwrap().compound("DragonFight").unwrap();
        assert!(!dd.boolean("DragonKilled") && dd.boolean("PreviouslyKilled"));
        let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-ef-fight-{}", std::process::id())));
    }
}

/// ---- fix12s-content ---- ayr.c() 살아 있는 수정 수 (100틱마다 셈) — 관리자가 없으면 None (abd.bK == null)
pub fn alive_crystals(srv: &Server) -> Option<i32> {
    srv.dims.here.end.mgr12.as_ref().map(|m| m.alive_crystals)
}
