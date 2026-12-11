//! 여러 차원 (정품 MinecraftServer.worldServers[0, -1, 1] · ServerConfigurationManager.transferPlayerToDimension(lx.a(lf,int))).
//!
//! 기존 코드는 `srv.world`·`srv.players`·`srv.entities`·`srv.mobs.list` 와 서버 스레드 thread_local(예약 틱·화살·눈덩이·
//! 경험치 구슬·상자 타일)을 「지금 세계」로 쓴다. 그래서 차원마다 그 묶음을 [`Slot`] 에 넣어 두고, 차원 하나를 돌릴 때
//! 그 차원 묶음을 서버 자리로 바꿔 끼운다 ([`with_dim`]). 바꿔 끼우기는 값 옮기기뿐이라 싸다.
//!
//! 바깥(do_tick 맨 위)에서는 늘 겉세계(0)가 끼워져 있다. 플레이어는 자기 차원 묶음 안에 산다 —
//! 다른 차원 플레이어는 그 차원이 끼워졌을 때만 `srv.players` 에 보인다 (정품도 몹·추적·청크는 차원별 플레이어만 본다).
//! 채팅·플레이어 목록(S38)은 [`all_players`] 로 모든 차원에.
//!
//! 차원 옮기기(포탈·죽음·명령)는 틱 중에 바로 하지 않고 [`Dims::moves`] 에 쌓았다가 모든 차원 틱이 끝난 뒤 [`apply_moves`] 가 한다.

use crate::entity::Entity;
use crate::mob::Mob;
use crate::player::Player;
use crate::proto::Out;
use crate::server::Server;
use crate::world::World;
use std::collections::{HashMap, HashSet};

/// 정품 MinecraftServer.worldServers 순서 (틱 순서도 이것)
pub const ALL: [i32; 3] = [0, -1, 1];

/// 차원 하나의 묶음 (끼워지지 않은 동안 여기 산다)
pub struct Slot {
    pub world: World,
    pub players: Vec<Player>,
    pub entities: Vec<Entity>,
    /// 떠 있는 번개 (정품 uv — 세계마다)
    bolts: Vec<crate::lightning::Bolt>,
    mobs: Vec<Mob>,
    ingested: HashSet<(i32, i32)>,
    fresh: HashSet<(i32, i32)>,
    mob_rng: Option<crate::mob::rand::JRand>,
    sched: crate::tick::Scheduled,
    arrows: crate::bow::Stash,
    balls: crate::bow::snowball::Stash,
    orbs: crate::xp::Stash,
    tiles: crate::container::tiles::Tiles,
    wins: crate::container::WinStash,
    stuck: crate::bow::StuckStash,
    sensors: std::collections::HashSet<(i32, i32, i32)>,
    tnts: crate::tnt::Stash,
    hooks: crate::fishing::Stash,
    tile_changed: Vec<(i32, i32, i32)>,
    here: Here,
    vehicles: crate::vehicle::Stash,
    hanging: crate::hanging::Stash,
}

impl Slot {
    pub fn new(world: World) -> Slot {
        Slot { world, players: Vec::new(), entities: Vec::new(), bolts: Vec::new(), mobs: Vec::new(), ingested: HashSet::new(), fresh: HashSet::new(), mob_rng: None, sched: Default::default(), arrows: Default::default(), balls: Default::default(), orbs: Default::default(), tiles: Default::default(), wins: Default::default(), stuck: Default::default(), sensors: Default::default(), tnts: Default::default(), hooks: Default::default(), tile_changed: Vec::new(), here: Here::default(), vehicles: Default::default(), hanging: Default::default() }
    }
}

/// 차원마다 따로인 이 레인 몫 상태 (포탈 세기·Teleporter 캐시·엔드 싸움)
#[derive(Default)]
pub struct Here {
    /// 엔티티 eid → 포탈 상태 (pk.ak/al/aj/an/ao/ap)
    pub portal: HashMap<i32, crate::portal::PortalState>,
    /// 정품 le.Q Teleporter (adu) — 세계마다 하나, 처음 쓸 때 만든다 (Random(seed))
    pub tele: Option<crate::portal::Teleporter>,
    /// 엔드: 드래곤 싸움 (end.rs)
    pub end: crate::end::Fight,
    /// 생성기 손잡이 (요새 판정·엔드 수정)
    pub hooks: crate::dimgen::Hooks,
    /// 날아가는 화염구 (가스트 ws·블레이즈 ww) — 저장하지 않는다
    pub fireballs: Vec<crate::fireball::Fireball>,
    /// ---- isrv12b ---- 셜커 탄·라마 침·송곳니 (v1122/proj.rs) — 저장하지 않는다
    pub proj12: Vec<crate::v1122::proj::Proj>,
    /// ---- fix12s-content ---- 남는 구름 ve (v1122/cloud.rs) — 저장하지 않는다
    pub clouds12: Vec<crate::v1122::cloud::Cloud>,
    /// 날아가는 투척 물약 (마녀 xc) — 저장하지 않는다
    pub potions: Vec<crate::potion_entity::Potion>,
    /// 날아가는 폭죽 로켓 (wt) — 저장하지 않는다
    pub rockets: Vec<crate::firework::Rocket>,
    /// 날아가는 위더 해골 (xd) — 저장하지 않는다 (rs-boss)
    pub skulls: Vec<crate::mob::wither::Skull>,
    /// th VillageCollection (village.rs — 처음 쓸 때 읽는다)
    pub villages: Option<crate::village::Villages>,
    /// 비·천둥 세기·adm.m (weather.rs)
    pub weather: crate::weather::Weather,
    /// 갑옷 거치대 (armorstand.rs — 청크 Entities 로 저장)
    pub stands: Vec<crate::armorstand::Stand>,
    pub next_stand: i32,
}

/// 옮기기 방식
#[derive(Clone, Debug)]
pub enum How {
    /// 네더 포탈·엔드 포탈 (정품 travelToDimension → lx.a(pk,int,le,le) transferEntityToWorld)
    Portal,
    /// 죽은 뒤 C16 (lx.a(lf,int,boolean) recreatePlayerEntity — 겉세계로)
    Respawn,
    /// 엔드 귀환 포탈: 엔딩 글자 뒤 C16 으로 다시 들어오기 (playerConqueredTheEnd)
    Conquered,
    /// 명령 (/tp … 차원)
    Exact(f64, f64, f64, f32, f32),
}

#[derive(Clone, Debug)]
pub struct Move {
    pub uuid: u128,
    pub from: i32,
    pub to: i32,
    pub how: How,
}

/// 몹·아이템이 포탈을 지남 (pk.c(int) travelToDimension)
#[derive(Clone, Debug)]
pub struct EntMove {
    pub eid: i32,
    pub from: i32,
    pub to: i32,
    pub kind: EntKind,
}

/// 차원을 옮길 엔티티 종류
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum EntKind {
    Item,
    Mob,
    /// 광산 수레·보트 (vehicle 묶음)
    Vehicle,
}

#[derive(Default)]
pub struct Dims {
    /// 끼워지지 않은 차원들
    pub parked: Vec<Slot>,
    /// 지금 끼워진 차원 몫
    pub here: Here,
    pub moves: Vec<Move>,
    pub ent_moves: Vec<EntMove>,
    /// 엔드에서 귀환 포탈을 탄 플레이어 (C16 기다림 — lf.i playerConqueredTheEnd)
    pub won: HashSet<u128>,
    /// 차원을 건너는 중인 엔티티의 포탈 상태 (옛 세계 → 새 세계)
    pub carry: HashMap<i32, crate::portal::PortalState>,
}

pub fn dim_name(d: i32) -> &'static str {
    match d {
        -1 => "the_nether",
        1 => "the_end",
        _ => "overworld",
    }
}

/// 차원 생성기 (WorldProvider.createChunkGenerator) — 네더 anw, 엔드 aob
pub fn gen_for(dim: i32, seed: i64, map_features: bool) -> (Box<dyn crate::gen::ChunkGen>, crate::dimgen::Hooks) {
    crate::dimgen::for_dim(dim, seed, map_features)
}

/// 서버 시작 때 네더·엔드 묶음 만들기 (정품도 세 세계를 늘 연다. 스폰 둘레 첫 적재는 겉세계만 — MinecraftServer.k())
pub fn open_others(srv: &mut Server, world_dir: &std::path::Path, workers: usize) {
    let seed = srv.level.seed();
    let mf = srv.level.data.boolean("MapFeatures");
    for d in [-1, 1] {
        let (g, hooks) = gen_for(d, seed, mf);
        let mut w = World::new(world_dir, d, g);
        w.time = srv.world.time;
        // 차원마다 작업 스레드 (네더는 공유 Random 때문에 0, 엔드는 지형이 순수 계산이라 붙는다).
        // 끼워져 있지 않은 차원은 드물게 쓰므로 적게 (겉세계가 코어를 다 쓴다)
        w.start_workers(workers.min(4));
        let mut s = Slot::new(w);
        s.here.hooks = hooks;
        srv.dims.parked.push(s);
    }
}

fn swap_in(srv: &mut Server, s: &mut Slot) {
    use std::mem::swap;
    swap(&mut srv.world, &mut s.world);
    swap(&mut srv.players, &mut s.players);
    swap(&mut srv.entities, &mut s.entities);
    swap(&mut srv.bolts, &mut s.bolts);
    swap(&mut srv.mobs.list, &mut s.mobs);
    swap(&mut srv.mobs.ingested, &mut s.ingested);
    swap(&mut srv.mobs.fresh, &mut s.fresh);
    swap(&mut srv.mobs.rng, &mut s.mob_rng);
    crate::tick::swap_sched(&mut s.sched);
    crate::bow::swap_dim(&mut s.arrows);
    crate::bow::snowball::swap_dim(&mut s.balls);
    crate::xp::swap_dim(&mut s.orbs);
    crate::container::tiles::TILES.with(|t| swap(&mut *t.borrow_mut(), &mut s.tiles));
    crate::container::swap_dim(&mut s.wins);
    crate::bow::swap_stuck(&mut s.stuck);
    crate::redstone_sensor::swap_dim(&mut s.sensors);
    crate::tnt::swap_dim(&mut s.tnts);
    crate::fishing::swap_dim(&mut s.hooks);
    crate::container::tiles::swap_changed(&mut s.tile_changed);
    swap(&mut srv.dims.here, &mut s.here);
    crate::vehicle::swap_dim(&mut s.vehicles);
    crate::hanging::swap_dim(&mut s.hanging);
}

/// 차원 d 를 서버 자리에 끼운다 (없는 차원이면 그대로)
pub fn activate(srv: &mut Server, d: i32) {
    if srv.world.dim == d {
        return;
    }
    let Some(k) = srv.dims.parked.iter().position(|s| s.world.dim == d) else { return };
    let mut slot = srv.dims.parked.swap_remove(k);
    swap_in(srv, &mut slot);
    srv.dims.parked.push(slot);
}

/// 차원 d 를 끼우고 f 를 부른 뒤 원래 차원으로 되돌린다 (겹쳐 불러도 된다 — 플레이어 순서는 그대로 돌아온다)
pub fn with_dim<R>(srv: &mut Server, d: i32, f: impl FnOnce(&mut Server) -> R) -> R {
    let prev = srv.world.dim;
    activate(srv, d);
    let r = f(srv);
    activate(srv, prev);
    r
}

pub fn has_dim(srv: &Server, d: i32) -> bool {
    srv.world.dim == d || srv.dims.parked.iter().any(|s| s.world.dim == d)
}

/// 모든 차원의 플레이어 (채팅·목록용)
pub fn all_players(srv: &Server) -> impl Iterator<Item = &Player> {
    srv.players.iter().chain(srv.dims.parked.iter().flat_map(|s| s.players.iter()))
}

pub fn total_players(srv: &Server) -> usize {
    all_players(srv).count()
}

/// 이름으로 플레이어 찾기 → (차원, 그 차원 안 번호)
pub fn find_player(srv: &Server, name: &str) -> Option<(i32, usize)> {
    if let Some(i) = srv.players.iter().position(|p| p.name.eq_ignore_ascii_case(name)) {
        return Some((srv.world.dim, i));
    }
    for s in &srv.dims.parked {
        if let Some(i) = s.players.iter().position(|p| p.name.eq_ignore_ascii_case(name)) {
            return Some((s.world.dim, i));
        }
    }
    None
}

/// 저장된 플레이어 NBT 의 Dimension (없거나 모르는 값이면 0)
pub fn dim_of_nbt(c: Option<&crate::nbt::Compound>) -> i32 {
    match c.map(|c| c.int("Dimension") as i32) {
        Some(d @ (-1 | 1)) => d,
        _ => 0,
    }
}

/// 겉세계 시간을 다른 차원에 (정품 DerivedWorldInfo: 시간은 겉세계 것)
pub fn sync_time(srv: &mut Server) {
    let t = srv.world.time;
    for s in &mut srv.dims.parked {
        s.world.time = t;
    }
}

/// 차원 하나의 틱 끝에서 (dim_tick 안, 연결 끊김 정리 앞): 포탈·엔드
pub fn tick_here(srv: &mut Server) {
    crate::portal::tick(srv);
    crate::end::tick(srv);
    crate::fireball::tick(srv);
    crate::v1122::proj::tick(srv); // ---- isrv12b ----
    crate::v1122::cloud::tick(srv); // ---- fix12s-content ----
    crate::potion_entity::tick(srv);
    crate::firework::tick(srv);
    crate::mob::wither::tick(srv);
    // ---- s1122 ---- 1.12.2 보스 막대 (1.8.9 서버는 바로 돌아감)
    crate::v1122::bossbar::tick(srv);
    // ---- isrv12 ---- 1.12.2 발전 과제 (조건·알림·ku)
    crate::v1122::advance::tick(srv);
    crate::v1122::structgen::tick(srv); // ---- fix12s-struct ---- 구조물 엔티티
}

/// 플레이어를 다른 차원으로 옮겨 달라고 쌓는다
pub fn queue_player(srv: &mut Server, i: usize, to: i32, how: How) {
    let uuid = srv.players[i].uuid;
    if srv.dims.moves.iter().any(|m| m.uuid == uuid) {
        return;
    }
    let from = srv.world.dim;
    srv.dims.moves.push(Move { uuid, from, to, how });
}

/// 모든 차원 틱이 끝난 뒤: 쌓인 옮기기 (정품은 틱 안에서 바로 — 순서만 다르고 결과는 같다)
pub fn apply_moves(srv: &mut Server) {
    for m in std::mem::take(&mut srv.dims.ent_moves) {
        transfer_entity(srv, m);
    }
    for m in std::mem::take(&mut srv.dims.moves) {
        transfer_player(srv, m);
    }
}

/// 이 차원에서 플레이어를 뺀다 (lx.a(lf,int) 앞부분: removePlayerEntityDangerously + PlayerManager.removePlayer)
/// 차원을 건너며 들고 가는 플레이어 몫 thread_local 상태 (인벤토리 창·꽂힌 화살)
struct Carried {
    wins: Option<crate::container::WinEntry>,
    stuck: Option<(i32, i32)>,
}

fn take_player(srv: &mut Server, uuid: u128) -> Option<(Player, Carried)> {
    let i = srv.players.iter().position(|p| p.uuid == uuid)?;
    crate::container::close_screen(srv, i);
    let eid = srv.players[i].eid;
    // ---- isrvscale ---- 떠나는 세계 트래커에서 빼기 (la.b(pk) — 보던 사람에게 S13)
    crate::ptrack::remove(srv, i);
    crate::mob::forget_player(srv, eid);
    // 말을 타고 차원을 옮기면 먼저 내린다 (정품은 기수도 함께 옮기지만 여기선 말만 남는다 — 다른 점)
    if let Some(v) = srv.players[i].vehicle {
        if let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == v) {
            crate::mob::more2::dismount_horse(srv, mi, false);
            crate::mob::pig::dismount(srv, mi);
        }
        srv.players[i].vehicle = None;
        srv.players[i].steer = (0.0, 0.0, false);
    }
    crate::vehicle::on_player_leave(srv, i);
    let mut p = srv.players.remove(i);
    p.sent.clear();
    crate::portal::carry_out(srv, eid);
    let c = Carried { wins: crate::container::take_wins(eid), stuck: crate::bow::take_stuck(eid) };
    Some((p, c))
}

/// 새 차원에 넣고 정품 순서대로 알린다: S07 → (자리 정하기) → S08 → 시간·날씨 → 인벤토리·체력 → 물약.
/// 청크는 다음 틱 stream_chunks 가 보낸다 (정품 preparePlayer → PlayerManager.addPlayer 도 다음 틱부터 보냄)
fn put_player(srv: &mut Server, (p, carried): (Player, Carried), how: &How, from: i32) {
    let to = srv.world.dim;
    if let Some(w) = carried.wins {
        crate::container::put_wins(p.eid, w);
    }
    if let Some(v) = carried.stuck {
        crate::bow::put_stuck(p.eid, v);
    }
    let respawn = matches!(how, How::Respawn);
    if !respawn {
        // S07 Respawn: 차원·난이도·게임 모드·세계 종류 (lx.a(lf,int): he(am, aa, P().u(), c.b()))
        let mut o = Out::id(0x07);
        o.i32(to).u8(srv.level.difficulty()).u8(p.mode as u8).string(&crate::server::level_type(&srv.level.generator()));
        p.conn.send(o);
    }
    let eid = p.eid;
    let old_pos = (p.x, p.y, p.z, p.yaw, p.pitch);
    srv.players.push(p);
    let i = srv.players.len() - 1;
    match how {
        How::Respawn => {
            // 죽은 뒤 리스폰은 tick::respawn 이 S07 부터 다 한다
            srv.players[i].dead = true;
            crate::tick::respawn(srv, i);
        }
        How::Conquered => {
            // lx.a(lf, 0, true) recreatePlayerEntity(conqueredEnd): 인벤토리·체력·경험치 그대로, 침대 또는 세계 스폰
            srv.players[i].dead = false;
            let bed = crate::sleep::respawn_spot(srv, i);
            let (sx, sy, sz) = srv.level.spawn();
            let y = srv.world.top_y(sx, sz).max(sy);
            srv.teleport(i, Some(bed.map(|(x, y, z)| (x, y, z, 0.0, 0.0)).unwrap_or((sx as f64 + 0.5, y as f64, sz as f64 + 0.5, 0.0, 0.0))));
        }
        How::Exact(x, y, z, yaw, pitch) => {
            let (x, y, z, yaw, pitch) = (*x, *y, *z, *yaw, *pitch);
            srv.world.load_chunk((x.floor() as i32) >> 4, (z.floor() as i32) >> 4);
            srv.teleport(i, Some((x, y, z, yaw, pitch)));
        }
        How::Portal => {
            let pos = crate::portal::arrive(srv, from, old_pos, eid, true);
            srv.teleport(i, Some(pos));
        }
    }
    if !respawn {
        let tp = srv.time_packet();
        srv.players[i].conn.send(tp);
        // lx.b(lf, le): 그 세계에 비가 오면 S2B 1 + 7 + 8
        for r in crate::weather::join_packets(srv) {
            srv.players[i].conn.send(r);
        }
        let a = crate::server::abilities_packet(&srv.players[i]);
        srv.players[i].conn.send(a);
        srv.send_inventory(i);
        srv.players[i].sent_health = None;
        srv.send_health(i);
        srv.send_xp(i);
    }
    // 같은 차원 플레이어끼리 보이기, 이 차원 엔티티 보내기
    srv.players[i].sent_equip = crate::server::equipment(&srv.players[i]);
    srv.players[i].sent_offhand = srv.players[i].inv.offhand.clone();
    // ---- isrvscale ---- 도착한 세계 트래커에 넣기 (la.a(pk) — ptrack.rs)
    crate::ptrack::add(srv, i);
    crate::entity::send_all_to(srv, i);
    crate::lightning::send_all_to(srv, i);
    crate::vehicle::send_all_to(srv, i);
    crate::hanging::send_all_to(srv, i);
    crate::armorstand::send_all_to(srv, i);
    crate::potion::send_all_to(srv, i);
    crate::bow::send_all_to(srv, i);
    crate::xp::send_all_to(srv, i);
    crate::ride::send_all_to(srv, i);
    crate::end::forget_player(srv, eid);
    eprintln!("[isrv] {} 차원 {} → {} ({:.1},{:.1},{:.1})", srv.players[i].name, from, to, srv.players[i].x, srv.players[i].y, srv.players[i].z);
}

fn transfer_player(srv: &mut Server, m: Move) {
    if !has_dim(srv, m.from) || !has_dim(srv, m.to) {
        return;
    }
    let Some(p) = with_dim(srv, m.from, |s| take_player(s, m.uuid)) else { return };
    with_dim(srv, m.to, |s| put_player(s, p, &m.how, m.from));
}

/// 몹·아이템 차원 옮기기 (pk.c(int)): 옛 세계에서 빼고 (S13), 새 세계에 새 eid 로 넣는다 (정품도 EntityList 로 새로 만든다)
fn transfer_entity(srv: &mut Server, m: EntMove) {
    if !has_dim(srv, m.from) || !has_dim(srv, m.to) {
        return;
    }
    enum Taken {
        Mob(Box<Mob>),
        Item(Entity),
        Vehicle(crate::vehicle::Taken),
    }
    let taken = with_dim(srv, m.from, |s| {
        crate::portal::carry_out(s, m.eid);
        if m.kind == EntKind::Vehicle {
            crate::vehicle::take_out(s, m.eid).map(Taken::Vehicle)
        } else if m.kind == EntKind::Mob {
            let k = s.mobs.list.iter().position(|x| x.eid == m.eid && !x.removed)?;
            let mob = s.mobs.list.remove(k);
            let mut d = Out::id(0x13);
            d.varint(1).varint(mob.eid);
            for p in &s.players {
                if mob.track.watchers.contains(&p.eid) {
                    p.conn.send_raw(d.0.clone());
                }
            }
            Some(Taken::Mob(Box::new(mob)))
        } else {
            let k = s.entities.iter().position(|x| x.eid == m.eid && !x.removed)?;
            let e = s.entities.remove(k);
            let mut d = Out::id(0x13);
            d.varint(1).varint(e.eid);
            s.broadcast(d);
            Some(Taken::Item(e))
        }
    });
    let Some(taken) = taken else { return };
    with_dim(srv, m.to, |s| match taken {
        Taken::Mob(mut mob) => {
            let pos = crate::portal::arrive(s, m.from, (mob.b.pos.x, mob.b.pos.y, mob.b.pos.z, mob.yaw, mob.pitch), m.eid, false);
            let (vx, vy, vz) = crate::portal::take_motion(s, m.eid).unwrap_or((mob.b.vel.x, mob.b.vel.y, mob.b.vel.z));
            mob.track = Default::default();
            mob.place(pos.0, pos.1, pos.2, pos.3, pos.4);
            mob.b.vel.x = vx;
            mob.b.vel.y = vy;
            mob.b.vel.z = vz;
            let neid = crate::mob::add(s, *mob);
            crate::portal::carry_cooldown(s, m.eid, neid);
        }
        Taken::Vehicle(v) => {
            let (x, y, z, yaw) = match &v {
                crate::vehicle::Taken::Cart(c) => (c.x, c.y, c.z, c.yaw),
                crate::vehicle::Taken::Boat(b) => (b.x, b.y, b.z, b.yaw),
            };
            let pos = crate::portal::arrive(s, m.from, (x, y, z, yaw, 0.0), m.eid, false);
            let vel = crate::portal::take_motion(s, m.eid);
            let neid = crate::vehicle::put_in(s, v, (pos.0, pos.1, pos.2, pos.3), vel);
            crate::portal::carry_cooldown(s, m.eid, neid);
        }
        Taken::Item(mut e) => {
            let pos = crate::portal::arrive(s, m.from, (e.x, e.y, e.z, 0.0, 0.0), m.eid, false);
            if let Some((vx, vy, vz)) = crate::portal::take_motion(s, m.eid) {
                e.vx = vx;
                e.vy = vy;
                e.vz = vz;
            }
            e.x = pos.0;
            e.y = pos.1;
            e.z = pos.2;
            let neid = crate::entity::next_eid(s);
            crate::portal::carry_cooldown(s, m.eid, neid);
            e.eid = neid;
            crate::entity::add(s, e);
        }
    });
}

/// C16 0 (리스폰 누름): 엔드를 이기고 엔딩 글자를 본 플레이어면 겉세계로 다시 (lm.a(in) PERFORM_RESPAWN → playerConqueredTheEnd)
/// 처리했으면 true
pub fn on_client_respawn(srv: &mut Server, i: usize) -> bool {
    let uuid = srv.players[i].uuid;
    if srv.dims.won.remove(&uuid) {
        let to = 0;
        if srv.world.dim == to {
            // 이미 겉세계 (드묾): 그냥 리스폰
            srv.players[i].dead = true;
            crate::tick::respawn(srv, i);
        } else {
            queue_player(srv, i, to, How::Conquered);
        }
        return true;
    }
    false
}

/// 죽은 플레이어 리스폰 (tick::respawn 맨 앞): 리스폰 차원(기본 겉세계, 1.16.5 네더 정박기는 -1)이
/// 현재 차원과 다르면 그 차원으로 옮겨 리스폰한다.
pub fn respawn_elsewhere(srv: &mut Server, i: usize) -> bool {
    let target = if srv.players[i].spawn_point.is_some() {
        srv.players[i].spawn_dim
    } else {
        0
    };
    if srv.world.dim == target {
        return false;
    }
    if target != 0 && !srv.dims.parked.iter().any(|s| s.world.dim == target) {
        // 대상 차원이 없으면 겉세계로 (단일 차원 테스트 포함)
        if srv.world.dim == 0 {
            return false;
        }
        queue_player(srv, i, 0, How::Respawn);
        return true;
    }
    queue_player(srv, i, target, How::Respawn);
    true
}

/// 네더/엔드에서 스폰 지점(예: 정박기 충전 0/파괴)이 무효일 때 겉세계가 있으면 겉세계로 되돌려 리스폰한다.
pub fn respawn_fallback_overworld(srv: &mut Server, i: usize) -> bool {
    if srv.world.dim == 0 || !srv.dims.parked.iter().any(|s| s.world.dim == 0) {
        return false;
    }
    queue_player(srv, i, 0, How::Respawn);
    true
}

/// /tp 의 차원 인자 (cmd.rs 연결): `/tp [대상] x y z <overworld|nether|end>` — 정품 1.8.9 에는 없는 확장.
/// 마지막 인자가 차원 이름이 아니면 None (원래 /tp 로)
pub fn cmd_tp(srv: &mut Server, me: Option<usize>, a: &[&str]) -> Option<Vec<String>> {
    let last = *a.last()?;
    let to = match last.to_ascii_lowercase().as_str() {
        "overworld" | "the_overworld" => 0,
        "nether" | "the_nether" => -1,
        "end" | "the_end" => 1,
        _ => return None,
    };
    let rest = &a[..a.len() - 1];
    let (who, coords): (Option<usize>, &[&str]) = match rest.len() {
        3 => (me, rest),
        4 => (srv.players.iter().position(|p| p.name.eq_ignore_ascii_case(rest[0])), &rest[1..]),
        _ => return Some(vec!["Usage: /tp [target player] <x> <y> <z> <overworld|nether|end>".into()]),
    };
    let Some(t) = who else { return Some(vec![crate::cmd_tr::player_not_found()]) };
    let p = &srv.players[t];
    let c = |base: f64, s: &str, center: bool| -> Option<f64> {
        if let Some(r) = s.strip_prefix('~') {
            Some(base + if r.is_empty() { 0.0 } else { r.parse::<f64>().ok()? })
        } else {
            let v: f64 = s.parse().ok()?;
            Some(if center && !s.contains('.') { v + 0.5 } else { v })
        }
    };
    let (Some(x), Some(y), Some(z)) = (c(p.x, coords[0], true), c(p.y, coords[1], false), c(p.z, coords[2], true)) else { return Some(vec!["Invalid coordinates".into()]) };
    let (yaw, pitch, name) = (p.yaw, p.pitch, p.name.clone());
    if to == srv.world.dim {
        srv.teleport(t, Some((x, y, z, yaw, pitch)));
    } else {
        queue_player(srv, t, to, How::Exact(x, y, z, yaw, pitch));
    }
    Some(vec![format!("Teleported {name} to {x:.2}, {y:.2}, {z:.2} ({})", dim_name(to))])
}
