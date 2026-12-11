//! 갑옷 거치대 (정품 `um` EntityArmorStand, 아이템 `yk` ItemArmorStand 416).
//!
//! - 놓기 `yk.a(onItemUse)`: 아래 면은 안 됨, 누른 칸이 바꿀 수 있는 칸이면 그 칸 아니면 면 칸, 그 칸·위 칸이 공기거나 바꿀 수 있어야 하고
//!   1×2×1 상자에 엔티티가 없어야 한다. 두 칸을 공기로 만들고 칸 가운데에 yaw = floor((wrap(플레이어 yaw − 180) + 22.5) / 45) × 45 로 놓는다.
//!   세계 난수로 머리 x += r·5, 머리 y += r·20 − 10, 몸 y += r·10 − 5 (`yk.a(um, Random)`), 아이템의 EntityTag 를 합친다. 하나 줄임
//! - 우클릭 `um.a(wn, aui)` (C02 INTERACT_AT 의 맞은 자리): 든 아이템 종류로 칸, 맞은 높이로 꺼낼 칸, DisabledSlots 비트, `um.a(wn, int)` 맞바꾸기
//! - 피해 `um.a(ow, float)`: outOfWorld 는 바로 사라짐, 무적·투명(this.h)·표지(Marker) 면 무시, 폭발은 장비만 떨굼, inFire 는 불붙이기/0.15,
//!   onFire 는 체력 > 0.5 일 때 4, 플레이어·화살만 그 다음으로 — 화살은 없앰, 모험(allowEdit 아님) 플레이어는 무시, 크리에이티브는 가루 + 사라짐,
//!   5 틱 안에 두 번 치면 거치대 아이템 + 장비 떨굼 + 가루
//! - 움직임 `pr.m` → `um.g`: NoGravity 가 아니면 moveEntityWithHeading(0, 0), NoGravity 면 속도 × 0.98 만
//! - 생성 `lh.c()` = S0E 78 (데이터 0), 그 뒤 S1C 전체 · S20 (maxHealth·movementSpeed) · S04 장비 (`lh.b(lf)`), 추적 `la` 범위 160·주기 3·속도 보냄
//! - 저장 `um.b(dn)`: Equipment·Invisible·Small·ShowArms·DisabledSlots·NoGravity·NoBasePlate·Marker(있을 때만)·Pose (기본과 다른 부위만)
//!
//! 다른 점(미확인): `um.bL` (0.2 안의 탈 수 있는 수레를 미는 것) 은 없다. 체력 0 의 pr 사망 갈래 대신 um.a(float) 대로 바로 사라진다.

use crate::mob::phys::{Aabb, Body};
use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use crate::server::Server;

/// um.a..f 기본 자세 (머리·몸·왼팔·오른팔·왼다리·오른다리)
pub const DEFAULT_POSE: [[f32; 3]; 6] = [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-10.0, 0.0, -10.0], [-15.0, 0.0, 10.0], [-1.0, 0.0, -1.0], [1.0, 0.0, 1.0]];
const POSE_KEYS: [&str; 6] = ["Head", "Body", "LeftArm", "RightArm", "LeftLeg", "RightLeg"];

pub const SMALL: u8 = 1;
pub const NO_GRAVITY: u8 = 2;
pub const SHOW_ARMS: u8 = 4;
pub const NO_BASE_PLATE: u8 = 8;
pub const MARKER: u8 = 16;

#[derive(Clone, Debug)]
pub struct Stand {
    pub eid: i32,
    pub uuid: u128,
    pub b: Body,
    pub yaw: f32,
    /// um.g: 0 손, 1 발, 2 다리, 3 몸, 4 머리
    pub equip: [Option<Item>; 5],
    /// 데이터 감시 10
    pub flags: u8,
    /// um.h (투명 — 폭발·피해 무시에도 쓰임)
    pub invisible: bool,
    /// um.bi DisabledSlots
    pub disabled: i32,
    pub pose: [[f32; 3]; 6],
    pub health: f32,
    /// pk.i fire
    pub fire: i32,
    /// um.i 마지막으로 맞은 세계 시각
    last_hit: i64,
    pub invulnerable: bool,
    pub custom_name: String,
    pub name_visible: bool,
    pub silent: bool,
    pub removed: bool,
    track: crate::track::Track,
    sent_meta: Vec<u8>,
    sent_equip: [Option<Item>; 5],
    /// ---- iscmd ---- 태그(Tags) 도 여기 (tags.rs)
    pub(crate) nbt_extra: Compound,
    /// ---- onecmd ---- pk.m ridingEntity (ride.rs) — 탄 동안 tick 은 건너뛰고 ride::tick 이 pk.ak 로 돌린다
    pub riding: Option<i32>,
}

impl Stand {
    pub fn new(x: f64, y: f64, z: f64, yaw: f32) -> Stand {
        Stand {
            eid: 0,
            uuid: 0,
            b: Body::new(x, y, z, 0.5, 1.975),
            yaw,
            equip: Default::default(),
            flags: 0,
            invisible: false,
            disabled: 0,
            pose: DEFAULT_POSE,
            health: 20.0,
            fire: 0,
            last_hit: 0,
            invulnerable: false,
            custom_name: String::new(),
            name_visible: false,
            silent: false,
            removed: false,
            track: Default::default(),
            sent_meta: Vec::new(),
            sent_equip: Default::default(),
            nbt_extra: Compound::new(),
            riding: None,
        }
    }

    pub fn small(&self) -> bool {
        self.flags & SMALL != 0
    }
    pub fn marker(&self) -> bool {
        self.flags & MARKER != 0
    }
    pub fn no_gravity(&self) -> bool {
        self.flags & NO_GRAVITY != 0
    }
    pub fn show_arms(&self) -> bool {
        self.flags & SHOW_ARMS != 0
    }

    /// um.a(boolean): 표지면 크기 0×0, 아니면 0.5×1.975 (자리 다시 맞춤)
    fn apply_size(&mut self) {
        let (x, y, z) = (self.b.pos.x, self.b.pos.y, self.b.pos.z);
        if self.marker() {
            self.b.width = 0.0;
            self.b.height = 0.0;
        } else {
            self.b.width = 0.5;
            self.b.height = 1.975;
        }
        self.b.set_position(x, y, z);
    }

    /// um.aS() getEyeHeight
    pub fn eye_height(&self) -> f64 {
        (if self.small() { self.b.height * 0.5 } else { self.b.height * 0.9 }) as f64
    }

    pub fn bb(&self) -> Aabb {
        self.b.bb
    }
}

fn list(srv: &Server) -> &Vec<Stand> {
    &srv.dims.here.stands
}

fn find(srv: &mut Server, eid: i32) -> Option<&mut Stand> {
    srv.dims.here.stands.iter_mut().find(|s| s.eid == eid && !s.removed)
}

pub fn exists(srv: &Server, eid: i32) -> bool {
    list(srv).iter().any(|s| s.eid == eid && !s.removed)
}

/// (eid, 자리, 상자) — 선택자·화살 후보
pub fn boxes(srv: &Server) -> Vec<(i32, (f64, f64, f64), Aabb)> {
    list(srv).iter().filter(|s| !s.removed).map(|s| (s.eid, (s.b.pos.x, s.b.pos.y, s.b.pos.z), s.b.bb)).collect()
}

/// pk.ad() canBeCollidedWith (화살·손이 맞힐 수 있는지): `super.ad() && !s()` — 표지는 안 됨
pub fn hittable(srv: &Server) -> Vec<(i32, Aabb)> {
    list(srv).iter().filter(|s| !s.removed && !s.marker()).map(|s| (s.eid, s.b.bb)).collect()
}

pub fn yaw_of(srv: &Server, eid: i32) -> Option<f32> {
    list(srv).iter().find(|s| s.eid == eid).map(|s| s.yaw)
}

// ───────── 패킷 ─────────

fn meta_bytes(s: &Stand) -> Vec<u8> {
    let mut o = Out::id(0x1C);
    write_meta(&mut o, s);
    o.0
}

/// pk.h · pr.h · um.h 의 데이터 감시 칸 (0x7F 로 끝)
fn write_meta(o: &mut Out, s: &Stand) {
    let mut f = 0i8;
    if s.fire > 0 {
        f |= 1;
    }
    if s.invisible {
        f |= 32;
    }
    o.u8(0).i8(f);
    o.u8((1 << 5) | 1).i16(300);
    o.u8((4 << 5) | 2).string(&s.custom_name);
    o.u8(3).i8(s.name_visible as i8);
    o.u8(4).i8(s.silent as i8);
    o.u8((3 << 5) | 6).f32(s.health);
    o.u8((2 << 5) | 7).i32(0);
    o.u8(8).i8(0);
    o.u8(9).i8(0);
    o.u8(10).i8(s.flags as i8);
    for (k, p) in s.pose.iter().enumerate() {
        o.u8((7 << 5) | (11 + k as u8)).f32(p[0]).f32(p[1]).f32(p[2]);
    }
    o.u8(0x7F);
}

fn meta_packet(s: &Stand) -> Out {
    let mut o = Out::id(0x1C);
    o.varint(s.eid);
    write_meta(&mut o, s);
    o
}

/// lh.c() fk(this, 78) + lh.b(lf) 의 S1C · S20 · S12(속도) · S04
fn spawn_packets(s: &Stand) -> Vec<Out> {
    let mut v = Vec::new();
    let mut o = Out::id(0x0E);
    o.varint(s.eid).u8(78);
    o.i32((s.b.pos.x * 32.0).floor() as i32).i32((s.b.pos.y * 32.0).floor() as i32).i32((s.b.pos.z * 32.0).floor() as i32);
    // fk: h = pitch, i = yaw (ns.d(… * 256 / 360)), 데이터 0 → 속도 없음
    o.i8(0).i8(((s.yaw * 256.0 / 360.0).floor() as i32) as i8).i32(0);
    v.push(o);
    v.push(meta_packet(s));
    // ia: pr 의 지켜보는 속성 (최대 체력 20, 이동 속도 기본 0.7)
    let mut p = Out::id(0x20);
    p.varint(s.eid).i32(2);
    p.string("generic.maxHealth").f64(20.0).varint(0);
    p.string("generic.movementSpeed").f64(0.699999988079071).varint(0);
    v.push(p);
    // u = true: hm(S12) 속도
    let mut m = Out::id(0x12);
    m.varint(s.eid).i16(crate::track::vel8000(s.b.vel.x)).i16(crate::track::vel8000(s.b.vel.y)).i16(crate::track::vel8000(s.b.vel.z));
    v.push(m);
    for (k, it) in s.equip.iter().enumerate() {
        if let Some(it) = it {
            let mut e = Out::id(0x04);
            e.varint(s.eid).i16(k as i16).slot(Some(it));
            v.push(e);
        }
    }
    v
}

pub fn send_all_to(srv: &Server, i: usize) {
    let pkts: Vec<Out> = list(srv).iter().filter(|s| !s.removed).flat_map(spawn_packets).collect();
    for o in pkts {
        srv.players[i].conn.send(o);
    }
}

fn destroy_packet(srv: &Server, eid: i32) {
    let mut d = Out::id(0x13);
    d.varint(1).varint(eid);
    srv.broadcast(d);
}

/// 세계에 넣는다 (eid·uuid 를 매김)
pub fn add(srv: &mut Server, mut s: Stand) -> i32 {
    // ---- 버전 사슬 ---- 1.7.10 에는 갑옷 거치대(1.8 pm 30)가 없다
    if !srv.props.ver.has_entity(30) {
        return 0;
    }
    let h = &mut srv.dims.here;
    if h.next_stand < 240_000_000 {
        h.next_stand = 240_000_000;
    }
    h.next_stand += 1;
    s.eid = h.next_stand;
    if s.uuid == 0 {
        let r = srv.mobs.rng();
        s.uuid = ((r.next_long() as u64 as u128) << 64) | r.next_long() as u64 as u128;
    }
    s.sent_meta = meta_bytes(&s);
    s.sent_equip = s.equip.clone();
    for o in spawn_packets(&s) {
        srv.broadcast(o);
    }
    let eid = s.eid;
    srv.dims.here.stands.push(s);
    eid
}

/// le.a(cy.M blockdust, x, y + K/1.5, z, 10, J/4, K/4, J/4, 0.05, 참나무 판자 상태) — 32 칸 안 (칸 자리 기준 거리² ≤ 256)
fn planks_particles(srv: &Server, s: &Stand) {
    let (x, y, z) = (s.b.pos.x, s.b.pos.y + s.b.height as f64 / 1.5, s.b.pos.z);
    let mut o = Out::id(0x2A);
    o.i32(38).bool(false);
    o.f32(x as f32).f32(y as f32).f32(z as f32);
    o.f32(s.b.width / 4.0).f32(s.b.height / 4.0).f32(s.b.width / 4.0).f32(0.05);
    o.i32(10);
    // afh.f(afi.f.Q()) = 5 (meta 0)
    o.varint(5);
    let pkt = o.0;
    for p in &srv.players {
        if !p.joined {
            continue;
        }
        let (dx, dy, dz) = (p.x.floor() - x, p.y.floor() - y, p.z.floor() - z);
        if dx * dx + dy * dy + dz * dz <= 256.0 {
            p.conn.send(Out(pkt.clone()));
        }
    }
}

// ───────── 놓기 ─────────

/// afh.a(adm, cj) isReplaceable (눈 층은 한 층일 때만 — aji.a)
fn replaceable(state: u16) -> bool {
    let id = state >> 4;
    if id == 78 {
        return state & 7 == 0;
    }
    crate::block::replaceable(id)
}

/// 그 상자에 닿는 엔티티가 있는지 (adm.b(null, aug) — 플레이어·몹·수레·보트·아이템 따위·다른 거치대)
fn any_entity_in(srv: &Server, bb: &Aabb) -> bool {
    let pl = srv.players.iter().any(|p| p.joined && !p.dead && p.bb().intersects(bb));
    let mobs = srv.mobs.list.iter().any(|m| !m.removed && m.b.bb.intersects(bb));
    let stands = list(srv).iter().any(|s| !s.removed && s.b.bb.intersects(bb));
    let ents = srv.entities.iter().any(|e| {
        let (hw, h) = match e.kind {
            crate::entity::Kind::Item { .. } => (0.125, 0.25),
            crate::entity::Kind::Falling { .. } => (0.49, 0.98),
        };
        !e.removed && Aabb::new(e.x - hw, e.y, e.z - hw, e.x + hw, e.y + h, e.z + hw).intersects(bb)
    });
    let veh = crate::vehicle::with(|v| {
        v.carts.iter().any(|c| !c.removed && Aabb::new(c.x - 0.49, c.y, c.z - 0.49, c.x + 0.49, c.y + 0.7, c.z + 0.49).intersects(bb))
            || v.boats.iter().any(|b| !b.removed && Aabb::new(b.x - 0.75, b.y, b.z - 0.75, b.x + 0.75, b.y + 0.6, b.z + 0.75).intersects(bb))
    });
    pl || mobs || stands || ents || veh
}

/// dn.a(dn) merge: 묶음끼리는 안으로, 나머지는 덮어씀
pub fn merge(into: &mut Compound, from: &Compound) {
    for (k, v) in &from.0 {
        if let Tag::Compound(c) = v {
            if let Some(Tag::Compound(dst)) = into.get_mut(k) {
                merge(dst, c);
                continue;
            }
        }
        into.set(k, v.clone());
    }
}

/// yk.a(zx, wn, adm, cj, cq, …) onItemUse
pub fn use_item_on_block(srv: &mut Server, i: usize, held: &Item, x: i32, y: i32, z: i32, face: u8) -> bool {
    if held.id != 416 {
        return false;
    }
    if face == 0 {
        return false;
    }
    let (dx, dy, dz) = crate::place::face_offset(face);
    let pos = if replaceable(srv.world.get(x, y, z)) { (x, y, z) } else { (x + dx, y + dy, z + dz) };
    // wn.a(cj, cq, zx) canPlayerEdit: 모험 모드는 안 됨 (CanPlaceOn 은 아직 없다)
    if srv.players[i].mode == 2 || srv.players[i].spectator() {
        return true;
    }
    let up = (pos.0, pos.1 + 1, pos.2);
    let blocked = |st: u16| st >> 4 != 0 && !replaceable(st);
    if blocked(srv.world.get(pos.0, pos.1, pos.2)) || blocked(srv.world.get(up.0, up.1, up.2)) {
        return true;
    }
    let (fx, fy, fz) = (pos.0 as f64, pos.1 as f64, pos.2 as f64);
    if any_entity_in(srv, &Aabb::new(fx, fy, fz, fx + 1.0, fy + 2.0, fz + 1.0)) {
        return true;
    }
    // adm.g(cj) setBlockToAir 두 칸
    crate::tick::set_block(srv, pos.0, pos.1, pos.2, 0);
    crate::tick::set_block(srv, up.0, up.1, up.2, 0);
    let pyaw = srv.players[i].yaw;
    let yaw = ((crate::mob::phys::wrap180(pyaw - 180.0) + 22.5) / 45.0).floor() * 45.0;
    let mut s = Stand::new(fx + 0.5, fy, fz + 0.5, yaw);
    // yk.a(um, Random) — 세계 난수 adm.s
    {
        let r = srv.mobs.rng();
        let a = r.next_float() * 5.0;
        let b = r.next_float() * 20.0 - 10.0;
        s.pose[0] = [s.pose[0][0] + a, s.pose[0][1] + b, s.pose[0][2]];
        let c = r.next_float() * 10.0 - 5.0;
        s.pose[1] = [s.pose[1][0], s.pose[1][1] + c, s.pose[1][2]];
    }
    if let Some(et) = held.tag.as_ref().and_then(|t| t.compound("EntityTag")) {
        // um.d(dn) writeToNBT → 합치기 → um.f(dn) readFromNBT (자리·UUID 는 그대로 남는다)
        let mut t = write_tag(&s);
        merge(&mut t, et);
        if let Some(n) = read_tag(&t) {
            let keep = (s.b.pos, s.uuid);
            s = n;
            let p = s.b.pos;
            if t.list("Pos").len() != 3 {
                s.b.set_position(keep.0.x, keep.0.y, keep.0.z);
            } else {
                s.b.set_position(p.x, p.y, p.z);
            }
        }
    }
    add(srv, s);
    if !srv.players[i].creative() {
        let slot = srv.players[i].inv.held;
        if let Some(st) = &mut srv.players[i].inv.main[slot] {
            st.count -= 1;
            if st.count <= 0 {
                srv.players[i].inv.main[slot] = None;
            }
        }
        srv.send_slot(i, 36 + slot as i16);
    }
    true
}

// ───────── 쓰기 · 때리기 ─────────

/// 든 아이템이 들어갈 칸 (um.a(wn, aui) 앞부분): yj 갑옷 종류 3→1, 2→2, 1→3, 0→4, 해골·호박 → 4, 그 밖 0
fn target_slot(it: &Item) -> usize {
    match it.id {
        298 | 302 | 306 | 310 | 314 => 4,
        299 | 303 | 307 | 311 | 315 => 3,
        300 | 304 | 308 | 312 | 316 => 2,
        301 | 305 | 309 | 313 | 317 => 1,
        397 | 86 => 4,
        _ => 0,
    }
}

/// C02 INTERACT_AT: um.a(wn, aui) — hy 는 맞은 자리의 엔티티 기준 높이
pub fn interact_at(srv: &mut Server, i: usize, eid: i32, hy: f32) -> bool {
    let Some(s) = list(srv).iter().find(|s| s.eid == eid && !s.removed).cloned() else {
        return false;
    };
    if s.marker() || srv.players[i].spectator() {
        return true;
    }
    let held = srv.players[i].inv.held_item().cloned();
    let has = held.is_some();
    let want = held.as_ref().map(target_slot).unwrap_or(0);
    let small = s.small();
    let h = if small { hy as f64 * 2.0 } else { hy as f64 };
    let g = &s.equip;
    let mut take = 0usize;
    if h >= 0.1 && h < 0.1 + if small { 0.8 } else { 0.45 } && g[1].is_some() {
        take = 1;
    } else if h >= 0.9 + if small { 0.3 } else { 0.0 } && h < 0.9 + if small { 1.0 } else { 0.7 } && g[3].is_some() {
        take = 3;
    } else if h >= 0.4 && h < 0.4 + if small { 1.0 } else { 0.8 } && g[2].is_some() {
        take = 2;
    } else if h >= 1.6 && g[4].is_some() {
        take = 4;
    }
    let occupied = g[take].is_some();
    let bi = s.disabled;
    if bi & (1 << take) != 0 || bi & (1 << want) != 0 {
        take = want;
        if bi & (1 << want) != 0 {
            if bi & 1 != 0 {
                return true;
            }
            take = 0;
        }
    }
    if has && want == 0 && !s.show_arms() {
        return true;
    }
    if has {
        swap(srv, i, eid, want);
    } else if occupied {
        swap(srv, i, eid, take);
    }
    true
}

/// um.a(wn, int): 손의 아이템과 그 칸을 맞바꿈 (DisabledSlots 8·16 비트 = 꺼내기·넣기 막음)
fn swap(srv: &mut Server, i: usize, eid: i32, slot: usize) {
    let Some(s) = list(srv).iter().find(|s| s.eid == eid).cloned() else {
        return;
    };
    let cur = s.equip[slot].clone();
    if cur.is_some() && s.disabled & (1 << (slot + 8)) != 0 {
        return;
    }
    if cur.is_none() && s.disabled & (1 << (slot + 16)) != 0 {
        return;
    }
    let hs = srv.players[i].inv.held;
    let held = srv.players[i].inv.main[hs].clone();
    let creative = srv.players[i].creative();
    let new_slot;
    if creative && cur.is_none() && held.is_some() {
        let mut c = held.unwrap();
        c.count = 1;
        new_slot = Some(c);
    } else if held.as_ref().is_none_or(|h| h.count <= 1) {
        new_slot = held;
        srv.players[i].inv.main[hs] = cur;
        srv.send_slot(i, 36 + hs as i16);
    } else if cur.is_none() {
        let mut c = held.unwrap();
        c.count = 1;
        new_slot = Some(c);
        if let Some(h) = &mut srv.players[i].inv.main[hs] {
            h.count -= 1;
        }
        srv.send_slot(i, 36 + hs as i16);
    } else {
        return;
    }
    if let Some(st) = find(srv, eid) {
        st.equip[slot] = new_slot;
    }
    send_equip_changes(srv);
}

/// 바뀐 장비 칸을 S04 로 (pr.t_ 의 장비 비교 → lh 로 보냄)
fn send_equip_changes(srv: &mut Server) {
    let mut out = Vec::new();
    for s in srv.dims.here.stands.iter_mut() {
        for k in 0..5 {
            if s.equip[k] != s.sent_equip[k] {
                s.sent_equip[k] = s.equip[k].clone();
                let mut e = Out::id(0x04);
                e.varint(s.eid).i16(k as i16).slot(s.equip[k].as_ref());
                out.push(e);
            }
        }
    }
    for o in out {
        srv.broadcast(o);
    }
}

/// 피해 출처 (um.a(ow, float) 가 가르는 것만)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Src {
    OutOfWorld,
    Explosion,
    InFire,
    OnFire,
    /// 플레이어가 직접 침
    Player(usize),
    /// 화살 (쏜 플레이어가 있으면 그 번호)
    Arrow(Option<usize>),
    /// 그 밖 (넘어짐·물·선인장 따위 — 아무 일 없음)
    Other,
}

/// afh.a(adm, cj, zx) spawnAsEntity — doTileDrops 를 따른다
fn drop_block(srv: &mut Server, bx: i32, by: i32, bz: i32, it: Item) {
    if !srv.level.rule_bool("doTileDrops") {
        return;
    }
    crate::entity::spawn_item(srv, bx as f64 + 0.5, by as f64 + 0.5, bz as f64 + 0.5, it, true);
}

/// um.D(): 장비를 거치대 칸 위 칸에 떨굼
fn drop_equipment(srv: &mut Server, eid: i32) {
    let Some(s) = find(srv, eid) else { return };
    let items: Vec<Item> = s.equip.iter_mut().filter_map(|e| e.take()).filter(|e| e.count > 0).collect();
    let (bx, by, bz) = (s.b.pos.x.floor() as i32, s.b.pos.y.floor() as i32, s.b.pos.z.floor() as i32);
    for it in items {
        drop_block(srv, bx, by + 1, bz, it);
    }
}

/// pk.J() setDead
fn set_dead(srv: &mut Server, eid: i32) {
    if let Some(s) = find(srv, eid) {
        s.removed = true;
        destroy_packet(srv, eid);
    }
    srv.dims.here.stands.retain(|s| !s.removed);
}

/// um.a(float): 체력을 줄이고 0.5 이하면 장비 떨굼 + 사라짐
fn lose_health(srv: &mut Server, eid: i32, amount: f32) {
    let Some(s) = find(srv, eid) else { return };
    let h = s.health - amount;
    if h <= 0.5 {
        drop_equipment(srv, eid);
        set_dead(srv, eid);
    } else {
        s.health = h;
    }
}

/// um.a(ow, float) attackEntityFrom — 늘 false 를 돌려주므로 화살은 튕기지만 (그 앞에서 화살을 없앤다) 이 함수는 화살을 없앴는지를 돌려준다
pub fn damage(srv: &mut Server, eid: i32, src: Src) -> bool {
    let Some(s) = list(srv).iter().find(|s| s.eid == eid && !s.removed).cloned() else {
        return false;
    };
    if src == Src::OutOfWorld {
        set_dead(srv, eid);
        return false;
    }
    // pk.b(ow) isEntityInvulnerable: 무적이고 크리에이티브 플레이어가 아님
    let by_creative = match src {
        Src::Player(k) | Src::Arrow(Some(k)) => srv.players.get(k).is_some_and(|p| p.creative()),
        _ => false,
    };
    if (s.invulnerable && !by_creative) || s.invisible || s.marker() {
        return false;
    }
    match src {
        Src::Explosion => {
            drop_equipment(srv, eid);
            set_dead(srv, eid);
            false
        }
        Src::InFire => {
            if s.fire <= 0 {
                if let Some(st) = find(srv, eid) {
                    st.fire = st.fire.max(100);
                }
            } else {
                lose_health(srv, eid, 0.15);
            }
            false
        }
        Src::OnFire => {
            if s.health > 0.5 {
                lose_health(srv, eid, 4.0);
            }
            false
        }
        Src::Other | Src::OutOfWorld => false,
        Src::Player(_) | Src::Arrow(_) => {
            let arrow = matches!(src, Src::Arrow(_));
            let who = match src {
                Src::Player(k) | Src::Arrow(Some(k)) => Some(k),
                _ => None,
            };
            // ☃.j() instanceof wn && !allowEdit (모험·관전)
            if who.is_some_and(|k| srv.players.get(k).is_some_and(|p| p.mode == 2 || p.mode == 3)) {
                return arrow;
            }
            if by_creative {
                planks_particles(srv, &s);
                set_dead(srv, eid);
                return arrow;
            }
            let now = srv.level.time();
            if now - s.last_hit > 5 && !arrow {
                if let Some(st) = find(srv, eid) {
                    st.last_hit = now;
                }
            } else {
                // um.C(): 거치대 아이템 + 장비, A(): 가루, J()
                let (bx, by, bz) = (s.b.pos.x.floor() as i32, s.b.pos.y.floor() as i32, s.b.pos.z.floor() as i32);
                drop_block(srv, bx, by, bz, Item::new(416, 1, 0));
                drop_equipment(srv, eid);
                planks_particles(srv, &s);
                set_dead(srv, eid);
            }
            arrow
        }
    }
}

/// C02: 0 = 쓰기 (pk.e 는 false — 아무 일 없음), 1 = 때리기 (wn.f → um.a(ow 플레이어))
pub fn use_entity(srv: &mut Server, i: usize, eid: i32, action: i32) -> bool {
    if !exists(srv, eid) {
        return false;
    }
    if action == 1 && !srv.players[i].spectator() {
        damage(srv, eid, Src::Player(i));
    }
    true
}

/// /kill (pk.G → J)
pub fn kill(srv: &mut Server, eid: i32) -> bool {
    if !exists(srv, eid) {
        return false;
    }
    set_dead(srv, eid);
    true
}

/// adi.a doExplosionA 의 엔티티 갈래 — um.aW() isImmuneToExplosions = 투명
pub fn explosion(srv: &mut Server, center: (f64, f64, f64), f3: f64, area: &Aabb) {
    let hit: Vec<i32> = list(srv)
        .iter()
        .filter(|s| !s.removed && !s.invisible && s.b.bb.intersects(area))
        .filter(|s| {
            let (dx, dy, dz) = (s.b.pos.x - center.0, s.b.pos.y - center.1, s.b.pos.z - center.2);
            if (dx * dx + dy * dy + dz * dz).sqrt() / f3 > 1.0 {
                return false;
            }
            let ey = s.b.pos.y + s.eye_height() - center.1;
            (dx * dx + ey * ey + dz * dz).sqrt() != 0.0
        })
        .map(|s| s.eid)
        .collect();
    for eid in hit {
        damage(srv, eid, Src::Explosion);
    }
}

// ───────── 틱 ─────────

/// adm.e(aug) isFlammableWithin: 불·용암 칸
fn flammable_within(srv: &Server, bb: &Aabb) -> bool {
    let (x0, x1) = (bb.min.x.floor() as i32, (bb.max.x + 1.0).floor() as i32);
    let (y0, y1) = (bb.min.y.floor() as i32, (bb.max.y + 1.0).floor() as i32);
    let (z0, z1) = (bb.min.z.floor() as i32, (bb.max.z + 1.0).floor() as i32);
    for x in x0..x1 {
        for y in y0..y1 {
            for z in z0..z1 {
                if matches!(srv.world.get(x, y, z) >> 4, 51 | 10 | 11) {
                    return true;
                }
            }
        }
    }
    false
}

/// pk.U() isWet: 물 속이거나 발·머리 칸에 비가 옴
fn wet(srv: &Server, s: &Stand) -> bool {
    if s.b.in_water {
        return true;
    }
    if !crate::weather::is_raining(srv) {
        return false;
    }
    let (x, y, z) = (s.b.pos.x.floor() as i32, s.b.pos.y.floor() as i32, s.b.pos.z.floor() as i32);
    crate::randtick::can_rain_at(srv, x, y, z) || crate::randtick::can_rain_at(srv, x, (s.b.pos.y + s.b.height as f64).floor() as i32, z)
}

/// pr.t_ (pk.K onEntityUpdate → pr.m onLivingUpdate → um.g) 와 추적 lh.a
pub fn tick(srv: &mut Server) {
    // ---- onecmd ---- 탄 거치대는 탈것이 살아 있으면 여기서 안 돈다 (ride::tick 이 pk.ak), 죽었으면 끊고 보통으로
    let eids: Vec<(i32, Option<i32>)> = list(srv).iter().filter(|s| !s.removed).map(|s| (s.eid, s.riding)).collect();
    for (eid, riding) in eids {
        if let Some(v) = riding {
            if crate::ride::alive(srv, v) {
                continue;
            }
            if let Some(s) = find(srv, eid) {
                s.riding = None;
            }
            if crate::ride::vehicle_died_now(v) {
                continue;
            }
        }
        tick_one(srv, eid);
        if !list(srv).iter().any(|s| s.eid == eid && !s.removed) {
            crate::ride::note_died(eid);
        }
    }
    send_equip_changes(srv);
    // 추적 (la: 160, 3, true)
    let n = srv.dims.here.stands.len();
    for k in 0..n {
        let (snap, meta, mut tr) = {
            let s = &mut srv.dims.here.stands[k];
            if s.removed {
                continue;
            }
            let now = meta_bytes(s);
            let meta = if now != s.sent_meta {
                s.sent_meta = now;
                Some(meta_packet(s))
            } else {
                None
            };
            let snap = crate::track::Snap { eid: s.eid, pos: (s.b.pos.x, s.b.pos.y, s.b.pos.z), yaw: s.yaw, pitch: 0.0, vel: (s.b.vel.x, s.b.vel.y, s.b.vel.z), on_ground: s.b.on_ground };
            (snap, meta, std::mem::take(&mut s.track))
        };
        let airborne = srv.dims.here.stands[k].b.air_borne;
        if tr.tick(srv, &snap, airborne, meta, false) {
            srv.dims.here.stands[k].b.air_borne = false;
        }
        srv.dims.here.stands[k].track = tr;
    }
}

pub(crate) fn tick_one(srv: &mut Server, eid: i32) {
    // ── pk.K onEntityUpdate ──
    let Some(s) = find(srv, eid) else { return };
    s.b.prev = s.b.pos;
    let mut b = s.b.clone();
    b.handle_water_movement(&srv.world);
    let Some(s) = find(srv, eid) else { return };
    s.b = b;
    if s.b.in_water {
        s.fire = 0;
    }
    if s.fire > 0 {
        let hit = s.fire % 20 == 0;
        if hit {
            damage(srv, eid, Src::OnFire);
        }
        let Some(s) = find(srv, eid) else { return };
        s.fire -= 1;
    }
    let Some(s) = find(srv, eid) else { return };
    let b = s.b.clone();
    if b.in_lava(&srv.world) {
        // pk.M setOnFireFromLava: a(ow.d lava, 4) 는 um 이 무시, e(15)
        let s = find(srv, eid).unwrap();
        s.fire = s.fire.max(300);
        s.b.fall_distance *= 0.5;
    }
    let s = find(srv, eid).unwrap();
    if s.b.pos.y < -64.0 {
        // pr.O() → a(ow.j outOfWorld, 4)
        damage(srv, eid, Src::OutOfWorld);
        return;
    }
    // ── pr.m onLivingUpdate ──
    let s = find(srv, eid).unwrap();
    if s.no_gravity() {
        // !bM(): 속도 × 0.98
        s.b.vel.x *= 0.98;
        s.b.vel.y *= 0.98;
        s.b.vel.z *= 0.98;
    }
    for v in [&mut s.b.vel.x, &mut s.b.vel.y, &mut s.b.vel.z] {
        if v.abs() < 0.005 {
            *v = 0.0;
        }
    }
    if s.no_gravity() {
        return;
    }
    // um.g → pr.g(0, 0) moveEntityWithHeading (점프 계수 0.02) — 그 안의 pk.d moveEntity 끝에서 불 칸 검사
    let mut b = s.b.clone();
    let yaw = s.yaw;
    b.move_with_heading(&srv.world, yaw, 0.0, 0.0, 0.7, 0.02);
    b.landed = 0.0;
    let s = find(srv, eid).unwrap();
    s.b = b;
    let snap = s.clone();
    let w = wet(srv, &snap);
    if flammable_within(srv, &snap.b.bb.grow(-0.001, -0.001, -0.001)) {
        // pk.f(1) dealFireDamage → a(ow.a inFire, 1), 젖지 않았으면 i++ (0 이 되면 e(8))
        damage(srv, eid, Src::InFire);
        let Some(s) = find(srv, eid) else { return };
        if !w {
            s.fire += 1;
            if s.fire == 0 {
                s.fire = 160;
            }
        }
    } else if snap.fire <= 0 {
        // i = -X (pk.X fireResistance = 1)
        find(srv, eid).unwrap().fire = -1;
    }
    let Some(s) = find(srv, eid) else { return };
    if w && s.fire > 0 {
        s.fire = -1;
        let (x, y, z) = (s.b.pos.x, s.b.pos.y, s.b.pos.z);
        let r = srv.mobs.rng();
        let pitch = 1.6 + (r.next_float() - r.next_float()) * 0.4;
        crate::mob::sound(srv, "random.fizz", x, y, z, 0.7, pitch);
    }
}

// ───────── 저장 ─────────

pub fn is_save_id(s: &str) -> bool {
    s == "ArmorStand"
}

fn rot_tag(p: [f32; 3]) -> Tag {
    Tag::floats(&p)
}

/// pk.e(dn) + pr.b(dn) + um.b(dn)
pub fn write_tag(s: &Stand) -> Compound {
    let mut t = s.nbt_extra.clone();
    t.set("id", Tag::Str("ArmorStand".into()));
    t.set("Pos", Tag::doubles(&[s.b.pos.x, s.b.pos.y, s.b.pos.z]));
    t.set("Motion", Tag::doubles(&[s.b.vel.x, s.b.vel.y, s.b.vel.z]));
    t.set("Rotation", Tag::floats(&[s.yaw, 0.0]));
    t.set("FallDistance", Tag::Float(s.b.fall_distance));
    t.set("Fire", Tag::Short(s.fire as i16));
    t.set("Air", Tag::Short(300));
    t.set("OnGround", Tag::Byte(s.b.on_ground as i8));
    if !t.has("Dimension") {
        t.set("Dimension", Tag::Int(0));
    }
    t.set("Invulnerable", Tag::Byte(s.invulnerable as i8));
    t.set("PortalCooldown", Tag::Int(0));
    t.set("UUIDMost", Tag::Long((s.uuid >> 64) as u64 as i64));
    t.set("UUIDLeast", Tag::Long(s.uuid as u64 as i64));
    t.remove("CustomName");
    t.remove("CustomNameVisible");
    if !s.custom_name.is_empty() {
        t.set("CustomName", Tag::Str(s.custom_name.clone()));
        t.set("CustomNameVisible", Tag::Byte(s.name_visible as i8));
    }
    // pk.e: Silent 은 켜졌을 때만 (R())
    t.remove("Silent");
    if s.silent {
        t.set("Silent", Tag::Byte(1));
    }
    // ---- onecmd ---- pr.b: Attributes = 이 몸의 속성 지도 (um: 최대 체력 20 · 밀쳐내기 저항 0 · 이동 속도 0.7f) — 바꾼 값·수정자는 미확인(기본만)
    if !t.has("Attributes") {
        let at = |n: &str, b: f64| {
            let mut c = Compound::new();
            c.set("Base", Tag::Double(b));
            c.set("Name", Tag::Str(n.into()));
            Tag::Compound(c)
        };
        t.set("Attributes", Tag::List(10, vec![at("generic.maxHealth", 20.0), at("generic.knockbackResistance", 0.0), at("generic.movementSpeed", 0.7f32 as f64)]));
    }
    t.set("HealF", Tag::Float(s.health));
    t.set("Health", Tag::Short(s.health.ceil() as i16));
    if !t.has("AbsorptionAmount") {
        t.set("AbsorptionAmount", Tag::Float(0.0));
    }
    t.set("HurtTime", Tag::Short(0));
    t.set("DeathTime", Tag::Short(0));
    if !t.has("HurtByTimestamp") {
        t.set("HurtByTimestamp", Tag::Int(0));
    }
    // um.b(dn)
    let eq: Vec<Tag> = s.equip.iter().map(|e| Tag::Compound(e.as_ref().map(|i| i.to_nbt(None)).unwrap_or_default())).collect();
    t.set("Equipment", Tag::List(10, eq));
    if s.name_visible && s.custom_name.is_empty() {
        t.set("CustomNameVisible", Tag::Byte(1));
    }
    t.set("Invisible", Tag::Byte(s.invisible as i8));
    t.set("Small", Tag::Byte(s.small() as i8));
    t.set("ShowArms", Tag::Byte(s.show_arms() as i8));
    t.set("DisabledSlots", Tag::Int(s.disabled));
    t.set("NoGravity", Tag::Byte(s.no_gravity() as i8));
    t.set("NoBasePlate", Tag::Byte((s.flags & NO_BASE_PLATE != 0) as i8));
    t.remove("Marker");
    if s.marker() {
        t.set("Marker", Tag::Byte(1));
    }
    let mut pose = Compound::new();
    for k in 0..6 {
        if s.pose[k] != DEFAULT_POSE[k] {
            pose.set(POSE_KEYS[k], rot_tag(s.pose[k]));
        }
    }
    t.set("Pose", Tag::Compound(pose));
    t
}

fn bool_of(t: &Compound, k: &str) -> bool {
    t.int(k) != 0
}

/// pk.f(dn) + pr.a(dn) + um.a(dn)
pub fn read_tag(t: &Compound) -> Option<Stand> {
    let p = t.list("Pos");
    let (x, y, z) = if p.len() == 3 { (p[0].float()?, p[1].float()?, p[2].float()?) } else { (0.0, 0.0, 0.0) };
    let rot = t.list("Rotation");
    let yaw = rot.first().and_then(|r| r.float()).unwrap_or(0.0) as f32;
    let mut s = Stand::new(x, y, z, yaw);
    let m = t.list("Motion");
    if m.len() == 3 {
        // pk.f: |motion| > 10 이면 0
        let f = |v: f64| if v.abs() > 10.0 { 0.0 } else { v };
        s.b.vel = crate::mob::phys::DVec3::new(f(m[0].float().unwrap_or(0.0)), f(m[1].float().unwrap_or(0.0)), f(m[2].float().unwrap_or(0.0)));
    }
    s.b.fall_distance = t.float("FallDistance") as f32;
    s.fire = t.int("Fire") as i32;
    s.b.on_ground = bool_of(t, "OnGround");
    s.invulnerable = bool_of(t, "Invulnerable");
    if t.has("UUIDMost") {
        s.uuid = ((t.int("UUIDMost") as u64 as u128) << 64) | t.int("UUIDLeast") as u64 as u128;
    }
    s.custom_name = t.str("CustomName").to_string();
    s.name_visible = bool_of(t, "CustomNameVisible");
    s.silent = bool_of(t, "Silent");
    // pr.a(dn): HealF, 아니면 Health (float 또는 short), 없으면 최대
    s.health = if t.has("HealF") {
        t.float("HealF") as f32
    } else {
        match t.get("Health") {
            Some(Tag::Float(f)) => *f,
            Some(Tag::Short(v)) => *v as f32,
            _ => 20.0,
        }
    };
    if let Some(Tag::List(_, eq)) = t.get("Equipment") {
        for k in 0..5 {
            s.equip[k] = eq.get(k).and_then(|e| e.compound()).and_then(Item::from_nbt);
        }
    }
    s.invisible = bool_of(t, "Invisible");
    let mut f = 0u8;
    for (k, bit) in [("Small", SMALL), ("ShowArms", SHOW_ARMS), ("NoGravity", NO_GRAVITY), ("NoBasePlate", NO_BASE_PLATE), ("Marker", MARKER)] {
        if bool_of(t, k) {
            f |= bit;
        }
    }
    s.flags = f;
    s.disabled = t.int("DisabledSlots") as i32;
    if let Some(pose) = t.compound("Pose") {
        for k in 0..6 {
            let l = pose.list(POSE_KEYS[k]);
            if !l.is_empty() {
                // dc(du): 원소 0..2 (없으면 0)
                let g = |i: usize| l.get(i).and_then(|v| v.float()).unwrap_or(0.0) as f32;
                s.pose[k] = [g(0), g(1), g(2)];
            }
        }
    }
    s.apply_size();
    let mut extra = t.clone();
    for k in ["Equipment", "Pose", "Marker"] {
        extra.remove(k);
    }
    s.nbt_extra = extra;
    Some(s)
}

pub fn load_tag(srv: &mut Server, t: &Compound) -> Option<i32> {
    let s = read_tag(t)?;
    if s.uuid != 0 && list(srv).iter().any(|o| o.uuid == s.uuid && !o.removed) {
        return None;
    }
    Some(add(srv, s))
}

/// 저장 직전 청크 Entities 에 넣는다
pub fn saved(srv: &Server) -> Vec<((i32, i32), Compound)> {
    // ---- onecmd ---- 누가 타고 있으면 그쪽 Riding 에 들어가므로 빼고, 거치대가 타면 Riding 사슬 (ride::node)
    list(srv)
        .iter()
        .filter(|s| !s.removed && !crate::ride::is_ridden(srv, s.eid))
        .filter_map(|s| Some((((s.b.pos.x.floor() as i32) >> 4, (s.b.pos.z.floor() as i32) >> 4), crate::ride::node(srv, s.eid)?)))
        .collect()
}

pub fn forget_unloaded(srv: &mut Server) {
    let world = &srv.world;
    srv.dims.here.stands.retain(|s| world.chunks.contains_key(&((s.b.pos.x.floor() as i32) >> 4, (s.b.pos.z.floor() as i32) >> 4)));
}

/// po (디스펜서 갑옷): 그 칸 상자에 닿는, 그 칸이 빈 거치대에 하나 입힘. 입혔으면 true
pub fn dispense_armor(srv: &mut Server, x: i32, y: i32, z: i32, item: &Item) -> bool {
    let slot = target_slot(item);
    let cell = Aabb::new(x as f64, y as f64, z as f64, x as f64 + 1.0, y as f64 + 1.0, z as f64 + 1.0);
    let Some(s) = srv.dims.here.stands.iter_mut().find(|s| !s.removed && s.b.bb.intersects(&cell) && s.equip[slot].is_none()) else {
        return false;
    };
    let mut it = item.clone();
    it.count = 1;
    s.equip[slot] = Some(it);
    send_equip_changes(srv);
    true
}

/// 시험용: 그 eid 의 상태
pub fn get(srv: &Server, eid: i32) -> Option<Stand> {
    list(srv).iter().find(|s| s.eid == eid).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::randtick::tests::{add_player, overworld};

    fn place_one(s: &mut Server, yaw: f32, tag: Option<Compound>) -> i32 {
        place_at(s, yaw, tag, 2)
    }

    fn place_at(s: &mut Server, yaw: f32, tag: Option<Compound>, x: i32) -> i32 {
        s.players[0].yaw = yaw;
        let mut it = Item::new(416, 2, 0);
        it.tag = tag;
        s.players[0].inv.main[0] = Some(it.clone());
        s.players[0].inv.held = 0;
        // 잔디(y=3) 윗면을 누름 → 공기 칸 (2,4,2) 에 놓임
        assert!(use_item_on_block(s, 0, &it, x, 3, 2, 1));
        s.dims.here.stands.last().map(|x| x.eid).unwrap()
    }

    #[test]
    fn place_snaps_yaw_consumes_item_and_reads_entity_tag() {
        let mut s = overworld("as-place");
        std::mem::forget(add_player(&mut s, 6.5, 4.0, 6.5));
        s.players[0].mode = 0;
        let mut et = Compound::new();
        et.set("ShowArms", Tag::Byte(1));
        et.set("Small", Tag::Byte(1));
        let mut tag = Compound::new();
        tag.set("EntityTag", Tag::Compound(et));
        // 플레이어 yaw 100 → wrap(100 − 180) = −80 → floor((−80 + 22.5)/45) = −2 → −90
        let eid = place_one(&mut s, 100.0, Some(tag));
        let st = get(&s, eid).unwrap();
        assert_eq!(st.yaw, -90.0);
        assert!((st.b.pos.x - 2.5).abs() < 1e-9 && (st.b.pos.y - 4.0).abs() < 1e-9 && (st.b.pos.z - 2.5).abs() < 1e-9);
        assert!(st.show_arms() && st.small());
        // 무작위 자세: 머리 x 0..5, 머리 y −10..10, 몸 y −5..5, 나머지는 기본
        assert!((0.0..5.0).contains(&st.pose[0][0]) && (-10.0..10.0).contains(&st.pose[0][1]) && (-5.0..5.0).contains(&st.pose[1][1]));
        assert_eq!(st.pose[2], DEFAULT_POSE[2]);
        assert_eq!(s.players[0].inv.main[0].as_ref().map(|i| i.count), Some(1));
        // 같은 자리에 또 놓으면 엔티티(거치대)가 있어 안 됨
        let before = s.dims.here.stands.len();
        let it = s.players[0].inv.main[0].clone().unwrap();
        assert!(use_item_on_block(&mut s, 0, &it, 2, 3, 2, 1));
        assert_eq!(s.dims.here.stands.len(), before);
        // 아래 면은 false
        assert!(!use_item_on_block(&mut s, 0, &it, 2, 3, 2, 0));
    }

    #[test]
    fn interact_puts_armor_by_type_and_takes_by_height() {
        let mut s = overworld("as-use");
        std::mem::forget(add_player(&mut s, 6.5, 4.0, 6.5));
        s.players[0].mode = 0;
        let eid = place_one(&mut s, 0.0, None);
        // 철 투구 1개 → 머리 칸(4), 손은 빔
        s.players[0].inv.main[0] = Some(Item::new(306, 1, 0));
        interact_at(&mut s, 0, eid, 0.5);
        assert_eq!(get(&s, eid).unwrap().equip[4].as_ref().map(|i| i.id), Some(306));
        assert!(s.players[0].inv.main[0].is_none());
        // 다이아 2개 (손 칸 0) — ShowArms 가 없으면 안 들어감
        s.players[0].inv.main[0] = Some(Item::new(264, 2, 0));
        interact_at(&mut s, 0, eid, 1.0);
        assert!(get(&s, eid).unwrap().equip[0].is_none());
        // 빈손으로 높이 1.7 (≥ 1.6, 머리 칸에 있음) → 투구를 꺼냄
        s.players[0].inv.main[0] = None;
        interact_at(&mut s, 0, eid, 1.7);
        assert!(get(&s, eid).unwrap().equip[4].is_none());
        assert_eq!(s.players[0].inv.main[0].as_ref().map(|i| i.id), Some(306));
        // DisabledSlots: 머리 넣기 막음(1 << 4+16)
        s.dims.here.stands.iter_mut().find(|x| x.eid == eid).unwrap().disabled = 1 << 20;
        interact_at(&mut s, 0, eid, 0.5);
        assert!(get(&s, eid).unwrap().equip[4].is_none());
        assert_eq!(s.players[0].inv.main[0].as_ref().map(|i| i.id), Some(306));
        // 다리 높이: 바지 2개 들고 → 한 개만 들어가고 하나 남음
        s.dims.here.stands.iter_mut().find(|x| x.eid == eid).unwrap().disabled = 0;
        s.players[0].inv.main[0] = Some(Item::new(308, 2, 0));
        interact_at(&mut s, 0, eid, 0.6);
        assert_eq!(get(&s, eid).unwrap().equip[2].as_ref().map(|i| i.count), Some(1));
        assert_eq!(s.players[0].inv.main[0].as_ref().map(|i| i.count), Some(1));
    }

    #[test]
    fn punch_twice_within_5_ticks_drops_stand_and_equipment_creative_does_not() {
        let mut s = overworld("as-hit");
        std::mem::forget(add_player(&mut s, 6.5, 4.0, 6.5));
        s.players[0].mode = 0;
        s.level.set_time(100, 100);
        let eid = place_one(&mut s, 0.0, None);
        s.dims.here.stands.iter_mut().find(|x| x.eid == eid).unwrap().equip[3] = Some(Item::new(307, 1, 0));
        let before = s.entities.len();
        use_entity(&mut s, 0, eid, 1);
        assert!(exists(&s, eid), "한 번은 버팀");
        // 6 틱 뒤에 치면 다시 처음
        s.level.set_time(106, 106);
        use_entity(&mut s, 0, eid, 1);
        assert!(exists(&s, eid));
        s.level.set_time(110, 110);
        use_entity(&mut s, 0, eid, 1);
        assert!(!exists(&s, eid));
        let ids: Vec<i16> = s.entities[before..].iter().filter_map(|e| if let crate::entity::Kind::Item { item, .. } = &e.kind { Some(item.id) } else { None }).collect();
        assert_eq!(ids, vec![416, 307]);
        // 모험 모드는 못 부숨, 크리에이티브는 한 번에 떨굼 없이
        let eid = place_at(&mut s, 0.0, None, -2);
        s.players[0].mode = 2;
        for _ in 0..3 {
            use_entity(&mut s, 0, eid, 1);
        }
        assert!(exists(&s, eid));
        s.players[0].mode = 1;
        let before = s.entities.len();
        use_entity(&mut s, 0, eid, 1);
        assert!(!exists(&s, eid));
        assert_eq!(s.entities.len(), before);
    }

    #[test]
    fn explosion_drops_only_equipment_invisible_is_immune() {
        let mut s = overworld("as-boom");
        std::mem::forget(add_player(&mut s, 30.5, 4.0, 30.5));
        s.players[0].mode = 0;
        let a = place_one(&mut s, 0.0, None);
        s.dims.here.stands.iter_mut().find(|x| x.eid == a).unwrap().equip[4] = Some(Item::new(310, 1, 0));
        let before = s.entities.len();
        let area = Aabb::new(-10.0, -10.0, -10.0, 10.0, 20.0, 10.0);
        explosion(&mut s, (2.5, 4.0, 4.0), 8.0, &area);
        assert!(!exists(&s, a));
        let ids: Vec<i16> = s.entities[before..].iter().filter_map(|e| if let crate::entity::Kind::Item { item, .. } = &e.kind { Some(item.id) } else { None }).collect();
        assert_eq!(ids, vec![310]);
        let b = place_at(&mut s, 0.0, None, -2);
        s.dims.here.stands.iter_mut().find(|x| x.eid == b).unwrap().invisible = true;
        explosion(&mut s, (2.5, 4.0, 4.0), 8.0, &area);
        assert!(exists(&s, b));
    }

    #[test]
    fn falls_with_gravity_unless_no_gravity_and_nbt_round_trip() {
        let mut s = overworld("as-fall");
        let mut st = Stand::new(1.5, 10.0, 1.5, 45.0);
        st.pose[3] = [1.0, 2.0, 3.0];
        st.flags = SHOW_ARMS | NO_BASE_PLATE;
        st.equip[1] = Some(Item::new(301, 1, 0));
        let a = add(&mut s, st);
        let mut ng = Stand::new(3.5, 10.0, 3.5, 0.0);
        ng.flags = NO_GRAVITY;
        let b = add(&mut s, ng);
        for _ in 0..60 {
            tick(&mut s);
        }
        let ga = get(&s, a).unwrap();
        assert!((ga.b.pos.y - 4.0).abs() < 1e-9 && ga.b.on_ground, "{:?}", ga.b.pos);
        assert!((get(&s, b).unwrap().b.pos.y - 10.0).abs() < 1e-9);
        let t = write_tag(&ga);
        assert!(t.compound("Pose").unwrap().has("RightArm") && !t.compound("Pose").unwrap().has("Head"));
        assert!(!t.has("Marker"));
        let r = read_tag(&t).unwrap();
        assert_eq!(r.pose, ga.pose);
        assert_eq!(r.flags, SHOW_ARMS | NO_BASE_PLATE);
        assert_eq!(r.equip[1].as_ref().map(|i| i.id), Some(301));
        assert_eq!(r.uuid, ga.uuid);
        // 표지: 크기 0
        let mut t2 = t.clone();
        t2.set("Marker", Tag::Byte(1));
        let m = read_tag(&t2).unwrap();
        assert_eq!((m.b.width, m.b.height), (0.0, 0.0));
    }

    #[test]
    fn burns_in_lava_and_dies_dropping_equipment() {
        let mut s = overworld("as-lava");
        // 용암 웅덩이 (2,4,2) 바닥 위
        crate::tick::set_block_quiet(&mut s, 2, 4, 2, 11 << 4);
        let mut st = Stand::new(2.5, 4.0, 2.5, 0.0);
        st.equip[4] = Some(Item::new(298, 1, 0));
        let a = add(&mut s, st);
        let before = s.entities.len();
        let mut died = None;
        for t in 0..400 {
            tick(&mut s);
            if !exists(&s, a) {
                died = Some(t);
                break;
            }
        }
        // 정품 순서: K 에서 301 → 300 (onFire 는 i % 20 == 0 일 때만), 용암 e(15) = 300, 이동 끝 i++ → 301 이라
        // 용암 속에서는 onFire 4 가 안 들고 inFire 0.15 만 든다 → 첫 틱은 불붙이기(e(5))만, 그 뒤 (20 − 0.5) / 0.15 = 130 번 → 틱 번호 130 에 사라짐
        let d = died.expect("타서 사라짐");
        assert_eq!(d, 130, "{d}");
        assert!(s.entities[before..].iter().any(|e| matches!(&e.kind, crate::entity::Kind::Item { item, .. } if item.id == 298)));
    }
}

/// ---- onecmd ---- ac CommandEntityData 의 거치대 몫: pk.e(dn) 로 쓴 것에 dn.a(dn) 로 합치고 (UUID 는 그대로), 같으면 Err(지금 NBT),
/// 다르면 pk.f(dn) 로 다시 읽는다 (eid·추적 상태·탄 사이는 그대로) → Ok(합친 NBT)
pub fn entitydata(srv: &mut Server, eid: i32, want: &Compound) -> Result<Compound, Compound> {
    let Some(cur) = list(srv).iter().find(|s| s.eid == eid && !s.removed).cloned() else { return Err(Compound::new()) };
    let mut have = write_tag(&cur);
    // ac: pk.e(dn) writeToNBT 라 "id" 가 없다 (id 는 pk.d writeToNBTOptional 만) — 정품 대조 tools/onecmd c
    let id = have.remove("id");
    let before = have.clone();
    let uuid = (have.get("UUIDMost").cloned(), have.get("UUIDLeast").cloned());
    merge(&mut have, want);
    if let (Some(a), Some(b)) = uuid {
        have.set("UUIDMost", a);
        have.set("UUIDLeast", b);
    }
    if have == before {
        return Err(have);
    }
    let mut full = have.clone();
    if let Some(i) = id {
        full.set("id", i);
    }
    let Some(mut n) = read_tag(&full) else { return Err(have) };
    let s = find(srv, eid).unwrap();
    n.eid = s.eid;
    n.track = std::mem::take(&mut s.track);
    n.sent_meta = s.sent_meta.clone();
    n.sent_equip = s.sent_equip.clone();
    n.riding = s.riding;
    *s = n;
    Ok(have)
}
