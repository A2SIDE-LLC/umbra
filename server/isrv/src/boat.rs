//! 보트 (정품 `ux` EntityBoat). 물 위 뜨기·조종·빠르게 부딪히면 부서짐(나무판 3 + 막대 2).
//!
//! `ux.t_()` 의 물 높이 5조각 검사, 부력 0.04·0.007, 가속 `b` 0.07→0.35, 최고 속도 0.35,
//! 조종 `rider.yaw - moveStrafing*90` 을 그대로 옮겼다. 저장은 정품 `ux.b/a` 가 비어 있어(1.8.9 보트는 저장 안 함)
//! 우리는 수레와 같이 청크 `Entities` 에 넣는다 — 다른 점.

use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use crate::server::{angle, Server};

pub struct Boat {
    pub eid: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub yaw: f32,
    pub prev_yaw: f32,
    pub on_ground: bool,
    pub removed: bool,
    pub rider: Option<i32>,
    /// ux.j() Damage
    pub damage: f32,
    /// ux.b 가속도 (0.07..0.35)
    pub accel: f64,
    pub nbt_extra: Compound,
    /// ---- c1102 ---- ux 데이터 감시 17 timeSinceHit (때리면 10, 틱마다 1씩 — ux.t_)
    pub time_since_hit: i32,
    /// ---- c1102 ---- ux 데이터 감시 18 forwardDirection (처음 1, 때릴 때마다 −m())
    pub forward_dir: i32,
    /// ---- c1102 ---- 정품 lh 추적 상태 (la.a(pk): 보트도 범위 80·주기 3·속도 보냄)
    trk: crate::track::Track,
    /// 클라에 마지막으로 간 17·18·19
    meta_sent: (i32, i32, f32),
    /// pk.ai — 탄 사람의 이동 패킷이 세운다 (lm.java:154)
    pub airborne: bool,
    /// pk.G — 때리면 ac() (ux.java:76)
    pub vel_changed: bool,
    /// ---- fix12s-content ---- afd.b 나무 종류 (데이터 감시 9 · NBT "Type"): 0 참나무 … 5 짙은 참나무. 1.8.9 는 늘 0
    pub kind: i32,
}

/// afd.b 이름 (afd.b.a())
pub const KIND_NAMES: [&str; 6] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak"];

/// afd.j(): 종류별 보트 아이템 (air.aH..aM = 333·444·445·446·447·448)
pub fn kind_item(kind: i32) -> i16 {
    match kind {
        1..=5 => 443 + kind as i16,
        _ => 333,
    }
}

/// 손에 든 아이템이 보트면 그 종류 (444..448 은 1.12 에서만)
pub fn item_kind(id: i16) -> Option<i32> {
    match id {
        333 => Some(0),
        444..=448 if crate::v1122::item::on() => Some(id as i32 - 443),
        _ => None,
    }
}

impl Boat {
    fn new(eid: i32, x: f64, y: f64, z: f64) -> Boat {
        Boat {
            eid,
            x,
            y,
            z,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            yaw: 0.0,
            prev_yaw: 0.0,
            on_ground: false,
            removed: false,
            rider: None,
            damage: 0.0,
            accel: 0.07,
            nbt_extra: Compound::new(),
            time_since_hit: 0,
            forward_dir: 1,
            trk: crate::track::Track::default(),
            meta_sent: (0, 1, 0.0),
            airborne: false,
            vel_changed: false,
            kind: 0,
        }
    }
}

/// isrv 안에서만 쓰는 보트 종류 메타 번호 (v1122::meta 가 afd 9 VarInt 로 바꿈)
pub const META_KIND: u8 = 22;

fn alloc_eid() -> i32 {
    crate::vehicle::with(|s| {
        if s.next_boat < 220_000_000 {
            s.next_boat = 220_000_000;
        }
        s.next_boat += 1;
        s.next_boat
    })
}

fn spawn_packets(b: &Boat) -> Vec<Out> {
    let mut o = Out::id(0x0E);
    // S0E: 종류 1 (보트), 데이터 0 → 속도 칸 없음
    o.varint(b.eid).u8(1).i32((b.x * 32.0).floor() as i32).i32((b.y * 32.0).floor() as i32).i32((b.z * 32.0).floor() as i32);
    o.i8(0).i8(angle(b.yaw)).i32(0);
    if b.kind == 0 {
        return vec![o];
    }
    // afd 데이터 감시 9 (isrv 안 번호 22 → v1122::meta)
    let mut m = Out::id(0x1C);
    m.varint(b.eid).u8((2 << 5) | META_KIND).i32(b.kind).u8(0x7F);
    vec![o, m]
}

pub fn add(srv: &mut Server, mut b: Boat) -> i32 {
    b.eid = alloc_eid();
    let eid = b.eid;
    for o in spawn_packets(&b) {
        srv.broadcast(o);
    }
    crate::vehicle::with(|s| s.boats.push(b));
    eid
}

pub fn send_all_to(srv: &Server, i: usize) {
    let pkts = crate::vehicle::with(|s| s.boats.iter().flat_map(spawn_packets).collect::<Vec<_>>());
    for o in pkts {
        srv.players[i].conn.send(o);
    }
}

fn is_water(s: u16) -> bool {
    matches!(s >> 4, 8 | 9)
}

fn water_in_box(srv: &Server, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> bool {
    let (bx0, bx1) = (x0.floor() as i32, (x1 - 1e-7).floor() as i32);
    let (by0, by1) = (y0.floor() as i32, (y1 - 1e-7).floor() as i32);
    let (bz0, bz1) = (z0.floor() as i32, (z1 - 1e-7).floor() as i32);
    for bx in bx0..=bx1 {
        for by in by0..=by1 {
            for bz in bz0..=bz1 {
                if is_water(srv.world.get(bx, by, bz)) {
                    return true;
                }
            }
        }
    }
    false
}

pub fn tick(srv: &mut Server) {
    let mut boats = crate::vehicle::with(|s| std::mem::take(&mut s.boats));
    for b in boats.iter_mut() {
        tick_one(srv, b);
    }
    let mut gone = Vec::new();
    for b in boats.iter_mut() {
        if b.removed {
            gone.push(b.eid);
            continue;
        }
        sync(b, srv);
    }
    boats.retain(|b| !b.removed);
    crate::vehicle::with(|s| s.boats = boats);
    if !gone.is_empty() {
        let mut d = Out::id(0x13);
        d.varint(gone.len() as i32);
        for g in gone {
            d.varint(g);
        }
        srv.broadcast(d);
    }
}

fn tick_one(srv: &mut Server, b: &mut Boat) {
    // adm.a(pk, true): ±32칸 청크가 다 올라와 있을 때만 (crate::minecart::area_loaded)
    if b.removed || !crate::minecart::area_loaded(srv, b.x, b.z) {
        return;
    }
    // ux.t_: l() timeSinceHit 17, j() damageTaken 19 를 한 틱씩 줄인다
    if b.time_since_hit > 0 {
        b.time_since_hit -= 1;
    }
    if b.damage > 0.0 {
        b.damage -= 1.0;
    }
    b.prev_yaw = b.yaw;
    // ---- s1122 ---- afd.B_ (1.12): 플레이어가 타면 bI() 거짓 → motion 0, 자리는 v1122::boat::vehicle_move 가 받은 대로
    if crate::v1122::boat::client_driven(srv, b.rider) {
        b.vx = 0.0;
        b.vy = 0.0;
        b.vz = 0.0;
        return;
    }
    let (px, pz) = (b.x, b.z);
    // ux.t_(): 물 5조각
    let mut water = 0.0;
    for i in 0..5 {
        let y0 = b.y + 0.6 * i as f64 / 5.0 - 0.125;
        let y1 = b.y + 0.6 * (i + 1) as f64 / 5.0 - 0.125;
        if water_in_box(srv, b.x - 0.75, b.x + 0.75, y0, y1, b.z - 0.75, b.z + 0.75) {
            water += 0.2;
        }
    }
    let speed0 = (b.vx * b.vx + b.vz * b.vz).sqrt();
    if water < 1.0 {
        b.vy += 0.04 * (water * 2.0 - 1.0);
    } else if b.vy < 0.0 {
        b.vy /= 2.0;
        b.vy += 0.007;
    }
    if let Some(r) = b.rider {
        if let Some(p) = srv.players.iter().find(|p| p.eid == r) {
            let angle = p.yaw as f64 - p.steer.0 as f64 * 90.0;
            let (s, c) = angle.to_radians().sin_cos();
            b.vx += -s * b.accel * p.steer.1 as f64 * 0.05;
            b.vz += c * b.accel * p.steer.1 as f64 * 0.05;
        }
    }
    let mut speed = (b.vx * b.vx + b.vz * b.vz).sqrt();
    if speed > 0.35 {
        let f = 0.35 / speed;
        b.vx *= f;
        b.vz *= f;
        speed = 0.35;
    }
    if speed > speed0 && b.accel < 0.35 {
        b.accel += (0.35 - b.accel) / 35.0;
        if b.accel > 0.35 {
            b.accel = 0.35;
        }
    } else {
        b.accel -= (b.accel - 0.07) / 35.0;
        if b.accel < 0.07 {
            b.accel = 0.07;
        }
    }
    // 눈·수련잎 부수기
    let fy = b.y.floor() as i32;
    for i in 0..4 {
        let bx = (b.x + (i as f64 % 2.0 - 0.5) * 0.8).floor() as i32;
        let bz = (b.z + (i as f64 / 2.0 - 0.5) * 0.8).floor() as i32;
        for j in 0..2 {
            let by = fy + j;
            match srv.world.get(bx, by, bz) >> 4 {
                78 => crate::tick::set_block(srv, bx, by, bz, 0),
                111 => crate::tick::break_block(srv, bx, by, bz, None, true),
                _ => {}
            }
        }
    }
    if b.on_ground {
        b.vx *= 0.5;
        b.vy *= 0.5;
        b.vz *= 0.5;
    }
    let collided_h = move_box(srv, b);
    // ---- c1102 ---- 정품은 `!this.D || !(☃xxx > 0.2975)` — D = isCollidedHorizontally (옆으로 부딪힘), ☃xxx = 가속 전 속도.
    // 예전엔 onGround 와 가속 뒤 속도로 봐서 빠르게 땅에 닿기만 해도 부서졌다
    if !(collided_h && speed0 > 0.2975) {
        b.vx *= 0.99;
        b.vy *= 0.95;
        b.vz *= 0.99;
    } else {
        // 빠르게 땅에 부딪히면 부서짐: 나무판 3 + 막대 2
        b.removed = true;
        if let Some(r) = b.rider.take() {
            detach(srv, b.eid, r);
        }
        if srv.level.rule_bool("doEntityDrops") {
            for _ in 0..3 {
                // afd.a(double, boolean, …): 나무판 메타 = 종류 (asr.a)
                crate::entity::spawn_item(srv, b.x, b.y, b.z, Item::new(5, 1, b.kind as i16), false);
            }
            for _ in 0..2 {
                crate::entity::spawn_item(srv, b.x, b.y, b.z, Item::new(280, 1, 0), false);
            }
        }
        return;
    }
    // 진행 방향 yaw (한 틱 20도)
    let dx = px - b.x;
    let dz = pz - b.z;
    let mut yaw = b.yaw;
    if dx * dx + dz * dz > 0.001 {
        yaw = (dz.atan2(dx) * 180.0 / std::f64::consts::PI) as f32;
    }
    let mut dyaw = wrap_degrees(yaw - b.yaw);
    if dyaw > 20.0 {
        dyaw = 20.0;
    }
    if dyaw < -20.0 {
        dyaw = -20.0;
    }
    b.yaw += dyaw;
}

fn wrap_degrees(mut d: f32) -> f32 {
    d %= 360.0;
    if d >= 180.0 {
        d -= 360.0;
    }
    if d < -180.0 {
        d += 360.0;
    }
    d
}

/// 돌려주는 값: 옆으로 부딪혔는지 (pk.D isCollidedHorizontally).
/// ---- c1102 ---- pk.d 1:1 (crate::minecart::move_clip) — 예전 간단판은 막히면 그 축 이동을 통째로 버려
/// 물가·벽에서 보트가 0.x 칸 앞에 서고, 내려앉을 때 y 를 칸 위로 올려 붙였다
fn move_box(srv: &mut Server, b: &mut Boat) -> bool {
    let (vx, vy, vz) = (b.vx, b.vy, b.vz);
    let (nx, ny, nz, ax, ay, az) = crate::minecart::move_clip(srv, b.x, b.y, b.z, 0.75, 0.6, vx, vy, vz, &[]);
    b.x = nx;
    b.y = ny;
    b.z = nz;
    b.on_ground = vy != ay && vy < 0.0;
    if vx != ax {
        b.vx = 0.0;
    }
    if vy != ay {
        b.vy = 0.0;
    }
    if vz != az {
        b.vz = 0.0;
    }
    vx != ax || vz != az
}

/// ---- c1102 ---- 정품 lh.a(List) (crate::track) — 예전엔 1/32 자리가 바뀔 때마다 틱마다 S18 + S12 를 보냈다.
/// 탄 사람 클라의 보트는 S18(텔레포트 표시)을 받으면 ux.a(…, true) 에서 자리를 서버 값으로 덮고 motion 을 0 으로 만든다
/// (ux.java:110-122) — 틱마다 그러니 클라가 돌리는 조종 물리가 매번 지워져 조작이 이상했다(c1102 계측).
/// 보트 pitch 는 서버 ux.t_ 가 늘 `this.z = 0.0F`. 17·18·19 가 바뀌면 그 틱 추적을 앞당기고 위치 패킷 뒤에 S1C (lh.b()).
fn sync(b: &mut Boat, srv: &Server) {
    let cur = (b.time_since_hit, b.forward_dir, b.damage);
    let meta = if cur != b.meta_sent {
        let mut m = Out::id(0x1C);
        m.varint(b.eid);
        if cur.0 != b.meta_sent.0 {
            m.u8((2 << 5) | 17).i32(cur.0);
        }
        if cur.1 != b.meta_sent.1 {
            m.u8((2 << 5) | 18).i32(cur.1);
        }
        if cur.2 != b.meta_sent.2 {
            m.u8((3 << 5) | 19).f32(cur.2);
        }
        m.u8(0x7F);
        b.meta_sent = cur;
        Some(m)
    } else {
        None
    };
    let snap = crate::track::Snap { eid: b.eid, pos: (b.x, b.y, b.z), yaw: b.yaw, pitch: 0.0, vel: (b.vx, b.vy, b.vz), on_ground: b.on_ground };
    if b.trk.tick(srv, &snap, b.airborne, meta, b.vel_changed) {
        b.airborne = false;
    }
    b.vel_changed = false;
}

// ───────── 타기·때리기 ─────────

fn mount(srv: &mut Server, i: usize, eid: i32) {
    let peid = srv.players[i].eid;
    crate::vehicle::with(|s| {
        if let Some(b) = s.boats.iter_mut().find(|b| b.eid == eid) {
            b.rider = Some(peid);
        }
    });
    srv.players[i].vehicle = Some(eid);
    srv.players[i].steer = (0.0, 0.0, false);
    let mut o = Out::id(0x1B);
    o.i32(peid).i32(eid).u8(0);
    srv.broadcast(o);
}

fn detach(srv: &mut Server, eid: i32, peid: i32) {
    let mut o = Out::id(0x1B);
    o.i32(peid).i32(-1).u8(0);
    srv.broadcast(o);
    let Some(pi) = srv.players.iter().position(|p| p.eid == peid) else { return };
    srv.players[pi].vehicle = None;
    srv.players[pi].steer = (0.0, 0.0, false);
    if let Some((x, y, z, yaw)) = crate::vehicle::with(|s| s.boats.iter().find(|b| b.eid == eid).map(|b| (b.x, b.y, b.z, b.yaw))) {
        let (ox, oz) = ((yaw as f64).to_radians().cos() * 1.2, (yaw as f64).to_radians().sin() * 1.2);
        srv.players[pi].x = x + ox;
        srv.players[pi].y = y + 0.2;
        srv.players[pi].z = z + oz;
        srv.teleport(pi, None);
    }
}

pub fn force_dismount(srv: &mut Server, eid: i32, peid: i32) {
    let has = crate::vehicle::with(|s| s.boats.iter().any(|b| b.eid == eid && b.rider == Some(peid)));
    if has {
        crate::vehicle::with(|s| {
            if let Some(b) = s.boats.iter_mut().find(|b| b.eid == eid) {
                b.rider = None;
            }
        });
        detach(srv, eid, peid);
    }
}

/// 자리 옮기기 없이 기수만 뗀다 (차원 이동·접속 끊김)
pub fn clear_rider(srv: &mut Server, eid: i32, peid: i32) {
    let had = crate::vehicle::with(|s| {
        if let Some(b) = s.boats.iter_mut().find(|b| b.eid == eid && b.rider == Some(peid)) {
            b.rider = None;
            true
        } else {
            false
        }
    });
    if had {
        let mut o = Out::id(0x1B);
        o.i32(peid).i32(-1).u8(0);
        srv.broadcast(o);
    }
}

pub fn steer(srv: &mut Server, i: usize, eid: i32, _side: f32, _forward: f32, _jumping: bool, sneaking: bool) {
    if sneaking {
        let peid = srv.players[i].eid;
        force_dismount(srv, eid, peid);
    }
}

pub fn use_entity(srv: &mut Server, i: usize, target: i32, action: i32) -> bool {
    let found = crate::vehicle::with(|s| s.boats.iter().find(|b| b.eid == target).map(|b| b.rider));
    let Some(rider) = found else { return false };
    if action == 0 {
        if rider.is_some() {
            return true;
        }
        mount(srv, i, target);
        true
    } else if action == 1 {
        if srv.players[i].spectator() {
            return true;
        }
        let dmg = crate::items::player_attack_damage(srv, i, srv.players[i].inv.held_item()) + crate::enchant::damage_bonus(srv.players[i].inv.held_item(), false, false);
        srv.players[i].exhaustion += 0.3;
        let creative = srv.players[i].creative();
        let mut destroy = false;
        // ux.a(ow, float): b(−m()) forwardDirection 뒤집기, a(10) timeSinceHit, a(j() + 피해·10) damageTaken, ac() velocityChanged.
        // ---- c1102 ---- S1C 는 추적기가 보낸다 (예전엔 여기서 18 = 0 으로 바로 보냈다 — 정품은 1 에서 시작해 뒤집는다)
        crate::vehicle::with(|s| {
            if let Some(b) = s.boats.iter_mut().find(|b| b.eid == target) {
                b.forward_dir = -b.forward_dir;
                b.time_since_hit = 10;
                b.damage += dmg * 10.0;
                b.vel_changed = true;
                if creative || b.damage > 40.0 {
                    destroy = true;
                }
            }
        });
        if destroy {
            destroy_boat(srv, target, creative);
        }
        true
    } else {
        false
    }
}

pub fn destroy_boat(srv: &mut Server, eid: i32, no_drops: bool) {
    let boat = crate::vehicle::with(|s| {
        let k = s.boats.iter().position(|b| b.eid == eid)?;
        let mut b = s.boats.remove(k);
        b.removed = true;
        Some(b)
    });
    let Some(mut b) = boat else { return };
    if let Some(r) = b.rider.take() {
        detach(srv, eid, r);
    }
    if !no_drops && srv.level.rule_bool("doEntityDrops") {
        crate::entity::spawn_item(srv, b.x, b.y, b.z, Item::new(kind_item(b.kind), 1, 0), false);
    }
    let mut d = Out::id(0x13);
    d.varint(1).varint(eid);
    srv.broadcast(d);
}

/// ux(adm, double, double, double) 자리에 보트 하나 (발사기 kb zy.aE)
pub fn spawn_at(srv: &mut Server, x: f64, y: f64, z: f64) -> i32 {
    spawn_kind(srv, x, y, z, 0)
}

/// ---- fix12s-content ---- 종류 있는 보트 (ni 발사기 보트 6종 · ahd)
pub fn spawn_kind(srv: &mut Server, x: f64, y: f64, z: f64, kind: i32) -> i32 {
    spawn_kind_yaw(srv, x, y, z, kind, 0.0)
}

pub fn spawn_kind_yaw(srv: &mut Server, x: f64, y: f64, z: f64, kind: i32, yaw: f32) -> i32 {
    let mut b = Boat::new(0, x, y, z);
    b.kind = kind;
    b.yaw = yaw;
    b.prev_yaw = yaw;
    add(srv, b)
}

/// yq ItemBoat.onItemRightClick: 물 블록을 누르면 그 위에 보트
pub fn use_item_on_water(srv: &mut Server, i: usize, held: &Item, x: i32, y: i32, z: i32) -> bool {
    let Some(kind) = item_kind(held.id) else {
        return false;
    };
    // ---- fix12s-content ---- 1.12 ahd 는 onItemUse 가 없고 손 쓰기(UseItem)에서 놓는다 (v1122::boat::use_item)
    if crate::v1122::item::on() {
        return false;
    }
    if !matches!(srv.world.get(x, y, z) >> 4, 8 | 9) {
        return false;
    }
    let by = y + 1;
    let yaw = (((srv.players[i].yaw * 4.0 / 360.0 + 0.5).floor() as i32) & 3) - 1;
    let mut b = Boat::new(0, x as f64 + 0.5, by as f64 + 1.0, z as f64 + 0.5);
    b.yaw = (yaw * 90) as f32;
    b.kind = kind;
    add(srv, b);
    if !srv.players[i].creative() {
        let slot = srv.players[i].inv.held;
        if let Some(h) = &mut srv.players[i].inv.main[slot] {
            h.count -= 1;
            if h.count <= 0 {
                srv.players[i].inv.main[slot] = None;
            }
        }
        srv.send_slot(i, 36 + slot as i16);
    }
    true
}

// ───────── 저장 ─────────

pub fn is_save_id(s: &str) -> bool {
    s == "Boat"
}

pub fn load_tag(srv: &mut Server, t: &Compound) -> Option<i32> {
    let pos: Vec<f64> = t.list("Pos").iter().map(|v| v.float().unwrap_or(0.0)).collect();
    if pos.len() != 3 {
        return None;
    }
    let mut b = Boat::new(0, pos[0], pos[1], pos[2]);
    let mot: Vec<f64> = t.list("Motion").iter().map(|v| v.float().unwrap_or(0.0)).collect();
    if mot.len() == 3 {
        b.vx = mot[0];
        b.vy = mot[1];
        b.vz = mot[2];
    }
    let rot: Vec<f64> = t.list("Rotation").iter().map(|v| v.float().unwrap_or(0.0)).collect();
    if rot.len() == 2 {
        b.yaw = rot[0] as f32;
        b.prev_yaw = b.yaw;
    }
    b.on_ground = t.boolean("OnGround");
    b.damage = t.float("Damage") as f32;
    // afd.a(fy): Type 문자열 (없거나 모르면 참나무)
    if crate::v1122::item::on() && t.has("Type") {
        let name = t.str("Type");
        b.kind = KIND_NAMES.iter().position(|n| *n == name).unwrap_or(0) as i32;
    }
    b.nbt_extra = t.clone();
    Some(add(srv, b))
}

pub(crate) fn write_tag(b: &Boat) -> Compound {
    let mut t = b.nbt_extra.clone();
    t.remove("Riding");
    t.set("id", Tag::Str("Boat".into()));
    t.set("Pos", Tag::doubles(&[b.x, b.y, b.z]));
    t.set("Motion", Tag::doubles(&[b.vx, b.vy, b.vz]));
    t.set("Rotation", Tag::floats(&[b.yaw, 0.0]));
    t.set("FallDistance", Tag::Float(0.0));
    t.set("Fire", Tag::Short(0));
    t.set("Air", Tag::Short(300));
    t.set("OnGround", Tag::Byte(b.on_ground as i8));
    if !t.has("Dimension") {
        t.set("Dimension", Tag::Int(0));
    }
    t.set("Damage", Tag::Float(b.damage));
    if crate::v1122::item::on() {
        t.set("Type", Tag::Str(KIND_NAMES[b.kind.clamp(0, 5) as usize].into()));
    }
    t
}

fn entities_mut(c: &mut crate::chunk::Chunk) -> &mut Vec<Tag> {
    if !matches!(c.extra.get("Entities"), Some(Tag::List(..))) {
        c.extra.set("Entities", Tag::List(10, vec![]));
    }
    match c.extra.get_mut("Entities") {
        Some(Tag::List(ty, v)) => {
            *ty = 10;
            v
        }
        _ => unreachable!(),
    }
}

pub fn store_all(srv: &mut Server) {
    let boats = crate::vehicle::with(|s| std::mem::take(&mut s.boats));
    // 정품 pk.d(dn): riddenByEntity 가 있으면 건너뛴다 (기수 NBT 의 Riding 으로 들어간다)
    let mut out = Vec::new();
    for b in &boats {
        if b.removed || b.rider.is_some() || crate::vehicle::has_mob_rider(srv, b.eid) {
            continue;
        }
        let k = ((b.x.floor() as i32) >> 4, (b.z.floor() as i32) >> 4);
        out.push((k, Tag::Compound(write_tag(b))));
    }
    crate::vehicle::with(|s| s.boats = boats);
    for (k, t) in out {
        if let Some(ch) = srv.world.chunks.get_mut(&k) {
            entities_mut(ch).push(t);
            ch.dirty = true;
        }
    }
}

pub fn after_store(srv: &mut Server) {
    crate::vehicle::with(|s| {
        for b in s.boats.iter_mut() {
            let k = ((b.x.floor() as i32) >> 4, (b.z.floor() as i32) >> 4);
            if !srv.world.chunks.contains_key(&k) {
                b.removed = true;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boat_water_ids_and_degrees() {
        assert!(is_water(8 << 4));
        assert!(is_water(9 << 4));
        assert!(!is_water(0));
        assert_eq!(wrap_degrees(350.0), -10.0);
        assert_eq!(wrap_degrees(-350.0), 10.0);
        let b = Boat::new(1, 0.0, 64.0, 0.0);
        assert_eq!((b.accel, b.damage, b.removed), (0.07, 0.0, false));
        assert!(is_save_id("Boat"));
    }
}
