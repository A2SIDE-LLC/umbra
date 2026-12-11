//! 엔드 — 엔더의 눈 (zj ItemEnderEye · wr EntityEnderEye), 엔드 포탈 틀 켜기 (zj.a(...) onItemUse),
//! 엔더 수정 (uf EntityEnderCrystal), 엔더 드래곤 (ug EntityDragon · ue EntityDragonPart), 귀환 포탈 (ug.a(cj)),
//! 엔드 포탈 → 엔딩 (lf.c(int) travelToDimension(1) 의 엔드 갈래).
//!
//! 엔티티는 이 차원 몫 [`Fight`] (dim.rs `Here.end`) 에 산다 — 엔더의 눈은 겉세계에서도 날아서 차원마다 따로다.
//! 드래곤·수정은 청크 `Entities` 에 "EnderDragon"·"EnderCrystal" 로 저장한다 (정품 이름·칸).
//! 추적 (EntityTracker): 드래곤 160칸·3틱·속도, 수정 256칸·안 갱신, 눈 64칸·4틱·속도 — 거리는 시야(view×16−16)로 잘린다.
//! 위치 갱신은 늘 S18 (절대) 로 보낸다 (정품은 작은 움직임이면 S15~S17 상대 — 클라 결과는 같음, 다른 점).

use crate::mob::phys::{mc_cos, mc_sin, Aabb, DVec3};
use crate::mob::rand::JRand;
use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use crate::server::Server;
use std::collections::HashSet;
use std::sync::atomic::{AtomicI32, Ordering};

/// WorldProviderEnd.h() getSpawnCoordinate
pub const SPAWN: (i32, i32, i32) = (100, 50, 0);

const PI: f32 = std::f32::consts::PI;

/// 이 레인 엔티티 eid (플레이어·아이템·몹 범위와 안 겹치게). 드래곤은 몸통 + 조각 7 = 8칸 연속
static NEXT: AtomicI32 = AtomicI32::new(300_000_000);
fn alloc(n: i32) -> i32 {
    NEXT.fetch_add(n, Ordering::Relaxed)
}

pub(crate) fn sqrt_f(v: f64) -> f32 {
    v.sqrt() as f32
}
pub(crate) fn wrap_d(mut v: f64) -> f64 {
    v %= 360.0;
    if v >= 180.0 {
        v -= 360.0;
    }
    if v < -180.0 {
        v += 360.0;
    }
    v
}
pub(crate) fn wrap_f(v: f32) -> f32 {
    crate::mob::phys::wrap180(v)
}
fn ang(f: f32) -> i8 {
    (f * 256.0 / 360.0) as i32 as i8
}
fn fl32(v: f64) -> i32 {
    (v * 32.0).floor() as i32
}
fn vel(v: f64) -> i16 {
    (v.clamp(-3.9, 3.9) * 8000.0) as i16
}
pub(crate) fn normalize(x: f64, y: f64, z: f64) -> (f64, f64, f64) {
    // aui.a() normalize: 길이 < 1e-4 면 0
    let l = (x * x + y * y + z * z).sqrt();
    if l < 1.0e-4 {
        (0.0, 0.0, 0.0)
    } else {
        (x / l, y / l, z / l)
    }
}

// ───────── 추적 (EntityTrackerEntry 줄임) ─────────

#[derive(Default, Clone, Debug)]
pub struct Watch {
    set: HashSet<i32>,
}

fn destroy_packet(eid: i32) -> Out {
    let mut o = Out::id(0x13);
    o.varint(1).varint(eid);
    o
}

/// 보는 플레이어 갱신: 새로 보이면 spawn, 멀어지면 S13. 지금 보는 플레이어 색인을 돌려준다
fn track(srv: &Server, w: &mut Watch, eid: i32, x: f64, z: f64, range: i32, spawn: &dyn Fn() -> Vec<Out>) -> Vec<usize> {
    let mut now = Vec::new();
    let mut seen = HashSet::new();
    for (k, p) in srv.players.iter().enumerate() {
        if !p.joined {
            continue;
        }
        let r = range.min(p.view * 16 - 16).max(16) as f64;
        let ok = (p.x - x).abs() <= r && (p.z - z).abs() <= r && p.sent.contains(&((x.floor() as i32) >> 4, (z.floor() as i32) >> 4));
        if ok {
            seen.insert(p.eid);
            if w.set.insert(p.eid) {
                for o in spawn() {
                    p.conn.send(o);
                }
            }
            now.push(k);
        } else if w.set.remove(&p.eid) {
            p.conn.send(destroy_packet(eid));
        }
    }
    w.set.retain(|e| seen.contains(e));
    now
}

fn send_to(srv: &Server, who: &[usize], o: &Out) {
    for &k in who {
        srv.players[k].conn.send_raw(o.0.clone());
    }
}

fn untrack(srv: &Server, w: &mut Watch, eid: i32) {
    for p in &srv.players {
        if w.set.remove(&p.eid) {
            p.conn.send(destroy_packet(eid));
        }
    }
    w.set.clear();
}

// ───────── 엔티티 ─────────

/// wr EntityEnderEye
#[derive(Clone, Debug)]
pub struct Eye {
    pub eid: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    yaw: f32,
    pitch: f32,
    /// wr.a/b/c 목표
    pub target: (f64, f64, f64),
    /// wr.d 산 틱
    pub life: i32,
    /// wr.e 떨어뜨릴지 (nextInt(5) > 0)
    pub survive: bool,
    watch: Watch,
}

/// uf EntityEnderCrystal
#[derive(Clone, Debug)]
pub struct Crystal {
    pub eid: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    yaw: f32,
    /// uf.a innerRotation (클라 회전용 — 서버는 셈만)
    age: i32,
    /// uf.b health (DataWatcher 8)
    health: i32,
    pub dead: bool,
    watch: Watch,
    /// ---- fix12s-content ---- 1.12 abc: BeamTarget(6)·ShowBottom(7)·Invulnerable (vg.at)
    pub beam: Option<(i32, i32, i32)>,
    pub show_bottom: bool,
    pub invulnerable: bool,
    pub meta_dirty: bool,
}

impl Crystal {
    pub(crate) fn new(x: f64, y: f64, z: f64, yaw: f32, r: &mut JRand) -> Crystal {
        Crystal { eid: alloc(1), x, y, z, yaw, age: r.next_int_n(100000), health: 5, dead: false, watch: Watch::default(), beam: None, show_bottom: true, invulnerable: false, meta_dirty: false }
    }
    /// 크기 2×2 (pk.a(2,2))
    pub fn bb(&self) -> Aabb {
        Aabb::new(self.x - 1.0, self.y, self.z - 1.0, self.x + 1.0, self.y + 2.0, self.z + 1.0)
    }
}

/// ue EntityDragonPart (자리 = 발 가운데, 크기 w×h)
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub w: f64,
    pub h: f64,
}

impl Part {
    pub fn bb(&self) -> Aabb {
        let r = self.w / 2.0;
        Aabb::new(self.x - r, self.y, self.z - r, self.x + r, self.y + self.h, self.z + r)
    }
    pub(crate) fn set(&mut self, x: f64, y: f64, z: f64) {
        self.x = x;
        self.y = y;
        self.z = z;
    }
}

/// 조각 순서 (ug.bm): 머리, 몸, 꼬리 3, 날개 2 — eid 는 드래곤 eid + 1 + 색인 (정품 클라가 같은 식으로 맞춘다)
pub const HEAD: usize = 0;
const BODY: usize = 1;
/// ug.m() 의 J/K 대입 (ug.java:250-259): 머리 3×3, 몸 5×3, 꼬리 2×2, 날개 4×2·4×3 — (폭, 키)
const PART_SIZE: [(f64, f64); 7] = [(3.0, 3.0), (5.0, 3.0), (2.0, 2.0), (2.0, 2.0), (2.0, 2.0), (4.0, 2.0), (4.0, 3.0)];

/// ug EntityDragon
#[derive(Clone, Debug)]
pub struct Dragon {
    pub eid: i32,
    pub uuid: u128,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub(crate) rng: JRand,
    /// ug.bk / bl (yaw, y) 고리 64
    pub(crate) ring: [[f64; 3]; 64],
    pub(crate) ring_i: i32,
    /// ug.a/b/c 목표 자리
    pub target_pos: (f64, f64, f64),
    /// ug.bA 쫓는 플레이어 eid
    pub target: Option<i32>,
    /// ug.bw 새 목표 고르기
    pub(crate) new_target: bool,
    /// ug.bx 블록에 막혀 느려짐
    pub(crate) slowed: bool,
    /// pr.bb randomYawVelocity
    pub(crate) yaw_vel: f32,
    /// ug.by 죽는 틱
    pub death: i32,
    pub hurt_time: i32,
    pub(crate) hurt_resist: i32,
    pub(crate) last_damage: f32,
    /// ug.bz 고쳐 주는 수정 eid
    pub healing: Option<i32>,
    pub(crate) ticks: i32,
    pub(crate) living_sound: i32,
    /// 1.8.9 는 앞 7개 (머리·몸·꼬리 3·날개 2), 1.12 는 8개 (머리·목·몸·꼬리 3·날개 2 — v1122::dragon12)
    pub parts: [Part; 8],
    /// ---- fix12s-content ---- 1.12 단계 AI (abu PhaseManager) — v19 서버에서만
    pub p12: Option<Box<crate::v1122::dragon12::St>>,
    pub(crate) meta_dirty: bool,
    watch: Watch,
    pub(crate) track_tick: i32,
}

impl Dragon {
    pub fn new(x: f64, y: f64, z: f64, yaw: f32, seed: i64) -> Dragon {
        let mut rng = JRand::new(seed);
        let uuid = ((rng.next_long() as u64 as u128) << 64) | rng.next_long() as u64 as u128;
        let p = |w: f64| Part { x, y, z, w, h: w };
        Dragon {
            // 1.12 는 조각 8개 (머리·목·몸·꼬리 3·날개 2) — 1.8.9 는 7개라 한 칸 남는다
            eid: alloc(9),
            uuid,
            x,
            y,
            z,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            yaw,
            pitch: 0.0,
            health: 200.0,
            rng,
            ring: [[0.0; 3]; 64],
            ring_i: -1,
            target_pos: (0.0, 100.0, 0.0),
            target: None,
            new_target: false,
            slowed: false,
            yaw_vel: 0.0,
            death: 0,
            hurt_time: 0,
            hurt_resist: 0,
            last_damage: 0.0,
            healing: None,
            ticks: 0,
            living_sound: 0,
            parts: [p(6.0), p(8.0), p(4.0), p(4.0), p(4.0), p(4.0), p(4.0), p(4.0)],
            p12: None,
            meta_dirty: false,
            watch: Watch::default(),
            track_tick: 0,
        }
    }

    /// ug.b(int, float) — 몸 자세 고리 (부분 틱 1.0 → 고리 값 그대로)
    pub(crate) fn ring_at(&self, n: i32) -> [f64; 3] {
        let f = if self.health <= 0.0 { 0.0 } else { 1.0 };
        let f = 1.0 - f;
        let i = ((self.ring_i - n) & 63) as usize;
        let j = ((self.ring_i - n - 1) & 63) as usize;
        let mut v = [0.0; 3];
        v[0] = self.ring[i][0] + wrap_d(self.ring[j][0] - self.ring[i][0]) * f;
        v[1] = self.ring[i][1] + (self.ring[j][1] - self.ring[i][1]) * f;
        v[2] = self.ring[i][2] + (self.ring[j][2] - self.ring[i][2]) * f;
        v
    }

    /// 크기 16×8 (pk.a(16,8))
    pub fn bb(&self) -> Aabb {
        Aabb::new(self.x - 8.0, self.y, self.z - 8.0, self.x + 8.0, self.y + 8.0, self.z + 8.0)
    }

    fn spawn_packets(&self) -> Vec<Out> {
        let mut o = Out::id(0x0F);
        o.varint(self.eid).u8(63);
        o.i32(fl32(self.x)).i32(fl32(self.y)).i32(fl32(self.z));
        o.i8(ang(self.yaw)).i8(ang(self.pitch)).i8(ang(self.yaw));
        o.i16(vel(self.vx)).i16(vel(self.vy)).i16(vel(self.vz));
        self.write_meta(&mut o);
        vec![o]
    }

    fn write_meta(&self, o: &mut Out) {
        // pk 0 깃발·1 숨·2 이름·3·4, pr 6 체력·7·8·9, ps 15 NoAI
        o.u8(0).i8(0);
        o.u8((1 << 5) | 1).i16(300);
        o.u8((4 << 5) | 2).string("");
        o.u8(3).i8(0);
        o.u8(4).i8(0);
        o.u8((3 << 5) | 6).f32(self.health);
        o.u8((2 << 5) | 7).i32(0);
        o.u8(8).i8(0);
        o.u8(9).i8(0);
        o.u8(15).i8(0);
        // ---- fix12s-content ---- abd.a 단계 번호 (isrv 안 16 → 1.12 12 VarInt)
        if let Some(p) = &self.p12 {
            o.u8((2 << 5) | 16).i32(p.phase as i32);
        }
        o.u8(0x7F);
    }

    /// 조각 eid → 색인
    pub fn part_of(&self, eid: i32) -> Option<usize> {
        let k = eid - self.eid - 1;
        (0..nparts()).contains(&k).then_some(k as usize)
    }
}

/// 조각 수: 1.12 는 목까지 8, 1.8.9 는 7
pub(crate) fn nparts() -> i32 {
    if crate::ver::current().v19() {
        8
    } else {
        7
    }
}

/// 엔드 싸움 + 이 차원 엔더의 눈
#[derive(Default)]
pub struct Fight {
    pub dragon: Option<Dragon>,
    pub crystals: Vec<Crystal>,
    pub eyes: Vec<Eye>,
    /// 엔티티를 꺼낸 청크
    ingested: HashSet<(i32, i32)>,
    rng: Option<JRand>,
    /// ---- fix12s-content ---- 1.12 싸움 관리자 (ayr DragonFightManager) — v19 서버 엔드에서만
    pub mgr12: Option<Box<crate::v1122::endfight::Mgr>>,
}

impl Fight {
    pub(crate) fn rng(&mut self) -> &mut JRand {
        self.rng.get_or_insert_with(|| JRand::new(0x5DEECE66D ^ 0x0E4D))
    }
}

// ───────── 틱 ─────────

/// 차원마다 틱 끝 (dim.rs tick_here)
pub fn tick(srv: &mut Server) {
    tick_eyes(srv);
    if srv.world.dim != 1 {
        return;
    }
    take_spawns(srv);
    ingest(srv);
    // ---- fix12s-content ---- 1.12 싸움 관리자 ayr·끝 관문 awf
    if crate::ver::current().v19() {
        crate::v1122::endfight::tick(srv);
    }
    tick_crystals(srv);
    if let Some(mut d) = srv.dims.here.end.dragon.take() {
        let k = ((d.x.floor() as i32) >> 4, (d.z.floor() as i32) >> 4);
        // adm.a(pk, boolean) updateEntityWithOptionalForce: 둘레 32칸이 안 올라와 있으면 안 돈다
        let loaded = (k.0 - 2..=k.0 + 2).all(|cx| (k.1 - 2..=k.1 + 2).all(|cz| srv.world.chunks.contains_key(&(cx, cz))));
        let mut alive = true;
        if loaded {
            alive = tick_dragon(srv, &mut d);
        }
        if alive {
            track_dragon(srv, &mut d);
            srv.dims.here.end.dragon = Some(d);
        } else {
            untrack(srv, &mut d.watch, d.eid);
        }
    }
}

/// 생성기 (aob 장식) 가 세운 수정·드래곤을 세계에 넣는다
fn take_spawns(srv: &mut Server) {
    let Some(h) = srv.dims.here.hooks.end_spawns.clone() else { return };
    let list: Vec<isrv_worldgen::end::Spawn> = std::mem::take(&mut *h.lock().unwrap());
    for s in list {
        match s {
            isrv_worldgen::end::Spawn::Crystal(x, y, z, yaw) => {
                let f = &mut srv.dims.here.end;
                let c = Crystal::new(x, y, z, yaw, f.rng());
                f.crystals.push(c);
            }
            // ---- fix12s-struct ---- 엔드 도시 셜커·겉날개 액자
            isrv_worldgen::end::Spawn::Entity(e) => crate::v1122::structgen::spawn(srv, &e),
            isrv_worldgen::end::Spawn::Dragon(x, y, z, yaw) => {
                let seed = srv.dims.here.end.rng().next_long();
                if srv.dims.here.end.dragon.is_none() {
                    srv.dims.here.end.dragon = Some(Dragon::new(x, y, z, yaw, seed));
                }
            }
        }
    }
}

fn tick_crystals(srv: &mut Server) {
    let mut list = std::mem::take(&mut srv.dims.here.end.crystals);
    for c in list.iter_mut() {
        // uf.t_: a++, 8 = b, 발밑 칸이 불이 아니면 불 (엔드 차원에서만)
        c.age += 1;
        let (bx, by, bz) = (c.x.floor() as i32, c.y.floor() as i32, c.z.floor() as i32);
        if srv.world.chunks.contains_key(&(bx >> 4, bz >> 4)) && srv.world.get(bx, by, bz) >> 4 != 51 {
            crate::tick::set_block(srv, bx, by, bz, 51 << 4);
        }
        let cc = c.clone();
        let spawn = move || crystal_spawn(&cc);
        let who = track(srv, &mut c.watch, c.eid, c.x, c.z, 256, &spawn);
        if c.meta_dirty {
            c.meta_dirty = false;
            let mut m = Out::id(0x1C);
            m.varint(c.eid);
            crystal_meta12(c, &mut m);
            m.u8(0x7F);
            send_to(srv, &who, &m);
        }
    }
    // 그 사이 (불 놓기 등) 새로 생긴 수정
    list.append(&mut srv.dims.here.end.crystals);
    srv.dims.here.end.crystals = list;
}

/// S0E 51 + S1C (8 = 체력)
fn crystal_spawn(c: &Crystal) -> Vec<Out> {
    let mut o = Out::id(0x0E);
    o.varint(c.eid).u8(51).i32(fl32(c.x)).i32(fl32(c.y)).i32(fl32(c.z)).i8(0).i8(ang(c.yaw)).i32(0);
    let mut m = Out::id(0x1C);
    m.varint(c.eid);
    m.u8(0).i8(0);
    m.u8((1 << 5) | 1).i16(300);
    m.u8((4 << 5) | 2).string("");
    m.u8(3).i8(0);
    m.u8(4).i8(0);
    m.u8((2 << 5) | 8).i32(c.health);
    crystal_meta12(c, &mut m);
    m.u8(0x7F);
    vec![o, m]
}

/// ---- fix12s-content ---- 1.12 abc 메타 (isrv 안 번호 → v1122/meta.rs 가 6 BeamTarget·7 ShowBottom 으로)
fn crystal_meta12(c: &Crystal, m: &mut Out) {
    if !crate::ver::current().v19() {
        return;
    }
    match c.beam {
        Some((x, y, z)) => {
            m.u8((6 << 5) | 9).i32(x).i32(y).i32(z);
        }
        None => {
            m.u8(11).i8(0);
        }
    }
    m.u8(10).i8(c.show_bottom as i8);
}

/// 플레이어 (i) 가 이 차원에 새로 들어옴: 다음 틱에 이 차원 엔티티를 다시 보낸다
pub fn forget_player(srv: &mut Server, eid: i32) {
    let f = &mut srv.dims.here.end;
    if let Some(d) = f.dragon.as_mut() {
        d.watch.set.remove(&eid);
    }
    for c in f.crystals.iter_mut() {
        c.watch.set.remove(&eid);
    }
    for e in f.eyes.iter_mut() {
        e.watch.set.remove(&eid);
    }
}

// ───────── 드래곤 ─────────

/// pr.t_ (K: 맞음 시간·죽음, ps.K 울음) → ug.m onLivingUpdate. 아직 살아 있으면 true
fn tick_dragon(srv: &mut Server, d: &mut Dragon) -> bool {
    d.ticks += 1;
    if d.hurt_time > 0 {
        d.hurt_time -= 1;
    }
    if d.hurt_resist > 0 {
        d.hurt_resist -= 1;
    }
    if d.health <= 0.0 {
        if !death_update(srv, d) {
            return false;
        }
    } else {
        // ps.K: rand(1000) < a_++ 이면 울음 (w() = 80)
        let n = d.rng.next_int_n(1000);
        let t = d.living_sound;
        d.living_sound += 1;
        if n < t {
            d.living_sound = -80;
            let pitch = (d.rng.next_float() - d.rng.next_float()) * 0.2 + 1.0;
            crate::mob::sound(srv, "mob.enderdragon.growl", d.x, d.y, d.z, 5.0, pitch);
        }
    }
    // ---- fix12s-content ---- 1.12 abd.n (단계 AI)
    if crate::ver::current().v19() {
        crate::v1122::dragon12::living_update(srv, d);
    } else {
        living_update(srv, d);
    }
    true
}

/// ug.m (서버 갈래)
fn living_update(srv: &mut Server, d: &mut Dragon) {
    if d.health <= 0.0 {
        // 죽는 중: 폭발 조각만 (클라 몫) — 서버는 rand 3번
        for _ in 0..3 {
            d.rng.next_float();
        }
        return;
    }
    heal(srv, d);
    d.yaw = wrap_f(d.yaw);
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

    let d0 = d.target_pos.0 - d.x;
    let mut d1 = d.target_pos.1 - d.y;
    let d2 = d.target_pos.2 - d.z;
    let d3 = d0 * d0 + d1 * d1 + d2 * d2;
    let tgt = d.target.and_then(|e| srv.players.iter().find(|p| p.eid == e && p.joined).map(|p| (p.x, p.y, p.z)));
    if let Some((px, py, pz)) = tgt {
        d.target_pos.0 = px;
        d.target_pos.2 = pz;
        let dx = d.target_pos.0 - d.x;
        let dz = d.target_pos.2 - d.z;
        let dd = (dx * dx + dz * dz).sqrt();
        let mut up = 0.4f32 as f64 + dd / 80.0 - 1.0;
        if up > 10.0 {
            up = 10.0;
        }
        d.target_pos.1 = py + up;
    } else {
        d.target = None;
        d.target_pos.0 += d.rng.next_gaussian() * 2.0;
        d.target_pos.2 += d.rng.next_gaussian() * 2.0;
    }
    if d.new_target || d3 < 100.0 || d3 > 22500.0 {
        choose_target(srv, d);
    }
    d1 /= sqrt_f(d0 * d0 + d2 * d2) as f64;
    let lim = 0.6f32 as f64;
    d1 = d1.clamp(-lim, lim);
    d.vy += d1 * 0.1f32 as f64;
    d.yaw = wrap_f(d.yaw);
    let d8 = 180.0 - d0.atan2(d2) * 180.0 / PI as f64;
    let mut d9 = wrap_d(d8 - d.yaw as f64);
    d9 = d9.clamp(-50.0, 50.0);
    let v3 = normalize(d.target_pos.0 - d.x, d.target_pos.1 - d.y, d.target_pos.2 - d.z);
    let yr = d.yaw * PI / 180.0;
    let d4 = -(mc_cos(yr) as f64);
    let v31 = normalize(mc_sin(yr) as f64, d.vy, d4);
    let mut f4 = ((v31.0 * v3.0 + v31.1 * v3.1 + v31.2 * v3.2) as f32 + 0.5) / 1.5;
    if f4 < 0.0 {
        f4 = 0.0;
    }
    d.yaw_vel *= 0.8;
    let f5 = sqrt_f(d.vx * d.vx + d.vz * d.vz) * 1.0 + 1.0;
    let mut d10 = (d.vx * d.vx + d.vz * d.vz).sqrt() * 1.0 + 1.0;
    if d10 > 40.0 {
        d10 = 40.0;
    }
    d.yaw_vel = (d.yaw_vel as f64 + d9 * (0.7f32 as f64 / d10 / f5 as f64)) as f32;
    d.yaw += d.yaw_vel * 0.1;
    let f6 = (2.0 / (d10 + 1.0)) as f32;
    let f7 = 0.06f32;
    move_flying(d, 0.0, -1.0, f7 * (f4 * f6 + (1.0 - f6)));
    // noClip 이동 (pk.d: 충돌 없이 그대로)
    if d.slowed {
        d.x += d.vx * 0.8f32 as f64;
        d.y += d.vy * 0.8f32 as f64;
        d.z += d.vz * 0.8f32 as f64;
    } else {
        d.x += d.vx;
        d.y += d.vy;
        d.z += d.vz;
    }
    let v32 = normalize(d.vx, d.vy, d.vz);
    let mut f8 = ((v32.0 * v31.0 + v32.1 * v31.1 + v32.2 * v31.2) as f32 + 1.0) / 2.0;
    f8 = 0.8 + 0.15 * f8;
    d.vx *= f8 as f64;
    d.vz *= f8 as f64;
    d.vy *= 0.91f32 as f64;

    // 조각 자리
    // ug.java:250-259 — J/K(폭·키)를 먼저 바꾼다. 정품은 setSize 가 아니라 필드라 다음 setPosition 이 상자를 다시 만든다
    for (p, &(w, h)) in d.parts.iter_mut().zip(PART_SIZE.iter()) {
        p.w = w;
        p.h = h;
    }
    let f12 = (d.ring_at(5)[1] - d.ring_at(10)[1]) as f32 * 10.0 / 180.0 * PI;
    let f13 = mc_cos(f12);
    let f14 = -mc_sin(f12);
    let f15 = d.yaw * PI / 180.0;
    let f16 = mc_sin(f15);
    let f17 = mc_cos(f15);
    let (x, y, z) = (d.x, d.y, d.z);
    d.parts[BODY].set(x + (f16 * 0.5) as f64, y, z - (f17 * 0.5) as f64);
    d.parts[5].set(x + (f17 * 4.5) as f64, y + 2.0, z + (f16 * 4.5) as f64);
    d.parts[6].set(x - (f17 * 4.5) as f64, y + 2.0, z - (f16 * 4.5) as f64);
    if d.hurt_time == 0 {
        let body = d.parts[BODY];
        wing_push(srv, d.parts[5].bb().grow(4.0, 2.0, 4.0).offset(0.0, -2.0, 0.0), body.x, body.z);
        wing_push(srv, d.parts[6].bb().grow(4.0, 2.0, 4.0).offset(0.0, -2.0, 0.0), body.x, body.z);
        head_attack(srv, d, d.parts[HEAD].bb().grow(1.0, 1.0, 1.0));
    }
    let a5 = d.ring_at(5);
    let a0 = d.ring_at(0);
    let f3 = mc_sin(d.yaw * PI / 180.0 - d.yaw_vel * 0.01);
    let f18 = mc_cos(d.yaw * PI / 180.0 - d.yaw_vel * 0.01);
    d.parts[HEAD].set(x + (f3 * 5.5 * f13) as f64, y + (a0[1] - a5[1]) * 1.0 + (f14 * 5.5) as f64, z - (f18 * 5.5 * f13) as f64);
    for j in 0..3 {
        let a2 = d.ring_at(12 + j * 2);
        let f19 = d.yaw * PI / 180.0 + wrap_d(a2[0] - a5[0]) as f32 * PI / 180.0 * 1.0;
        let f20 = mc_sin(f19);
        let f21 = mc_cos(f19);
        let f22 = 1.5f32;
        let f23 = (j + 1) as f32 * 2.0;
        d.parts[2 + j as usize].set(
            x - ((f16 * f22 + f20 * f23) * f13) as f64,
            y + (a2[1] - a5[1]) * 1.0 - ((f23 + f22) * f14) as f64 + 1.5,
            z + ((f17 * f22 + f21 * f23) * f13) as f64,
        );
    }
    let h = d.parts[HEAD].bb();
    let b = d.parts[BODY].bb();
    d.slowed = destroy_blocks(srv, d, &h) | destroy_blocks(srv, d, &b);
}

/// pk.a(float, float, float) moveFlying
fn move_flying(d: &mut Dragon, strafe: f32, forward: f32, friction: f32) {
    let mut f = strafe * strafe + forward * forward;
    if f >= 1.0e-4 {
        f = f.sqrt();
        if f < 1.0 {
            f = 1.0;
        }
        f = friction / f;
        let (s, fw) = (strafe * f, forward * f);
        let f1 = mc_sin(d.yaw * PI / 180.0);
        let f2 = mc_cos(d.yaw * PI / 180.0);
        d.vx += (s * f2 - fw * f1) as f64;
        d.vz += (fw * f2 + s * f1) as f64;
    }
}

/// ug.n(): 고쳐 주는 수정 (부서지면 머리에 폭발 10), 10틱마다 +1, rand(10)==0 이면 32칸 안 가장 가까운 수정
fn heal(srv: &mut Server, d: &mut Dragon) {
    if let Some(c) = d.healing {
        if !srv.dims.here.end.crystals.iter().any(|k| k.eid == c && !k.dead) {
            d.healing = None;
            part_hurt(srv, d, HEAD, 10.0, Src::Explosion);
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

/// ug.cf(): 반은 (관전 아닌) 플레이어 하나, 아니면 둘레 ±60·높이 70~120 의 10칸 넘게 떨어진 점
fn choose_target(srv: &Server, d: &mut Dragon) {
    d.new_target = false;
    let list: Vec<i32> = srv.players.iter().filter(|p| p.joined && !p.spectator()).map(|p| p.eid).collect();
    if d.rng.next_int_n(2) == 0 && !list.is_empty() {
        let k = d.rng.next_int_n(list.len() as i32) as usize;
        d.target = Some(list[k]);
    } else {
        loop {
            let mut a = 0.0;
            let b = (70.0f32 + d.rng.next_float() * 50.0) as f64;
            let mut c = 0.0;
            a += (d.rng.next_float() * 120.0 - 60.0) as f64;
            c += (d.rng.next_float() * 120.0 - 60.0) as f64;
            d.target_pos = (a, b, c);
            let (dx, dy, dz) = (d.x - a, d.y - b, d.z - c);
            if dx * dx + dy * dy + dz * dz > 100.0 {
                break;
            }
        }
        d.target = None;
    }
}

/// ug.a(List): 날개 상자 안 생물을 몸 가운데에서 밀어낸다 (pk.g addVelocity(dx/d²×4, 0.2, dz/d²×4))
pub(crate) fn wing_push(srv: &mut Server, area: Aabb, cx: f64, cz: f64) {
    for k in 0..srv.players.len() {
        let p = &srv.players[k];
        if !p.joined || p.dead || p.spectator() {
            continue;
        }
        let bb = p.bb();
        if !bb.intersects(&area) {
            continue;
        }
        let (dx, dz) = (p.x - cx, p.z - cz);
        let dd = dx * dx + dz * dz;
        let eid = p.eid;
        // pk.g addVelocity 는 ai(velocityChanged)를 세우므로 트래커가 S12 로 「더한 뒤」 속도를 보낸다
        let mut v = srv.players[k].vel;
        v.x += dx / dd * 4.0;
        v.y += 0.2f32 as f64;
        v.z += dz / dd * 4.0;
        srv.players[k].vel = v;
        let c = |x: f64| (x.clamp(-3.9, 3.9) * 8000.0) as i16;
        let mut o = Out::id(0x12);
        o.varint(eid).i16(c(v.x)).i16(c(v.y)).i16(c(v.z));
        srv.players[k].conn.send(o);
    }
    for m in srv.mobs.list.iter_mut() {
        if m.removed || !m.alive() || !m.b.bb.intersects(&area) {
            continue;
        }
        let (dx, dz) = (m.b.pos.x - cx, m.b.pos.z - cz);
        let dd = dx * dx + dz * dz;
        m.b.vel.x += dx / dd * 4.0;
        m.b.vel.y += 0.2f32 as f64;
        m.b.vel.z += dz / dd * 4.0;
        m.b.air_borne = true;
        m.track.velocity_changed = true;
    }
}

/// ug.b(List): 머리 상자 (+1) 안 생물에게 몹 공격 10 — 플레이어만 (몹 피해는 미확인·안 함)
pub(crate) fn head_attack(srv: &mut Server, d: &Dragon, area: Aabb) {
    let hits: Vec<usize> = srv
        .players
        .iter()
        .enumerate()
        .filter(|(_, p)| p.joined && !p.dead && !p.spectator() && p.bb().intersects(&area))
        .map(|(k, _)| k)
        .collect();
    for k in hits {
        let dmg = crate::mob::living::scale_for_difficulty(srv.level.difficulty(), 10.0);
        let name = srv.players[k].name.clone();
        let before = (srv.players[k].health, srv.players[k].hurt_time);
        crate::tick::hurt(srv, k, dmg, &format!("{{\"translate\":\"death.attack.mob\",\"with\":[\"{name}\",{{\"translate\":\"entity.EnderDragon.name\"}}]}}"), true);
        if before == (srv.players[k].health, srv.players[k].hurt_time) {
            continue;
        }
        // pr.a(pk, float, double, double) knockBack — 출처는 드래곤(ug.b(List) 의 ow.a((pr)this))
        let (prev, eid) = (srv.players[k].vel, srv.players[k].eid);
        let mut r = JRand::new(srv.tick as i64 ^ d.eid as i64);
        let kb = crate::v1122::combat::player_hurt_knockback(srv, k, prev, d.x - srv.players[k].x, d.z - srv.players[k].z, &mut || r.next_double());
        srv.players[k].vel = kb;
        let mut o = Out::id(0x12);
        o.varint(eid).i16(vel(kb.x)).i16(vel(kb.y)).i16(vel(kb.z));
        srv.players[k].conn.send(o);
    }
}

/// ug.b(aug): 상자 안 블록 — 장벽·흑요석·엔드 돌·기반암·명령 블록 말고는 (mobGriefing 이면) 지운다. 못 지운 게 있으면 true
fn destroy_blocks(srv: &mut Server, d: &mut Dragon, bb: &Aabb) -> bool {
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
                let s = srv.world.get(x, y, z);
                let id = s >> 4;
                if id == 0 {
                    continue;
                }
                if !matches!(id, 166 | 49 | 121 | 7 | 137) && grief {
                    crate::tile::remove(srv, x, y, z);
                    crate::tick::set_block(srv, x, y, z, 0);
                    broke = true;
                } else {
                    blocked = true;
                }
            }
        }
    }
    if broke {
        // 폭발 조각 자리 (클라 몫) — rand 3번
        for _ in 0..3 {
            d.rng.next_float();
        }
    }
    blocked
}

/// ug.aZ onDeathUpdate. 사라지면 false
fn death_update(srv: &mut Server, d: &mut Dragon) -> bool {
    d.death += 1;
    if d.death >= 180 && d.death <= 200 {
        for _ in 0..3 {
            d.rng.next_float();
        }
    }
    let loot = srv.level.rule_bool("doMobLoot");
    // ---- fix12s-content ---- 1.12 abd.bO: 500 (처음 잡을 때 12000) × 0.08 / × 0.2 (rk.d 내림)
    let v12 = crate::ver::current().v19();
    let base = if v12 && !crate::v1122::endfight::previously_killed(srv) { 12000.0f32 } else { 500.0 };
    if d.death > 150 && d.death % 5 == 0 && loot {
        orbs(srv, d, if v12 { (base * 0.08).floor() as i32 } else { 1000 });
    }
    if d.death == 1 {
        // 1018 드래곤 죽음 소리 (모든 차원 모든 플레이어 — playBroadcastSound)
        let mut o = Out::id(0x28);
        // ---- fix12s-content ---- 1.12 abd.bO: 1028
        o.i32(if v12 { 1028 } else { 1018 }).pos(d.x.floor() as i32, d.y.floor() as i32, d.z.floor() as i32).i32(0).bool(true);
        for p in crate::dim::all_players(srv) {
            if p.joined {
                p.conn.send_raw(o.0.clone());
            }
        }
    }
    d.y += 0.1f32 as f64;
    d.yaw += 20.0;
    if d.death == 200 {
        if loot {
            orbs(srv, d, if v12 { (base * 0.2).floor() as i32 } else { 2000 });
        }
        if v12 {
            // ayr.a(abd): 귀환 포탈 켜기·끝 관문·(처음이면) 알
            crate::v1122::endfight::dragon_killed(srv, d.uuid);
        } else {
            exit_portal(srv, d.x.floor() as i32, 64, d.z.floor() as i32);
        }
        return false;
    }
    true
}

fn orbs(srv: &mut Server, d: &Dragon, mut n: i32) {
    while n > 0 {
        let k = crate::xp::split(n);
        n -= k;
        crate::xp::spawn_orb(srv, d.x, d.y, d.z, k);
    }
}

/// ug.a(cj) — 귀환 포탈: 반지름² ≤ 12.25, 아래 기반암 (≤ 6.25), 위 32칸 공기, 바닥 테두리 기반암·속 엔드 포탈,
/// 가운데 기반암 기둥 0..3 + 횃불 4개 (2칸 높이) + 꼭대기 알
pub fn exit_portal(srv: &mut Server, x: i32, y: i32, z: i32) {
    for dy in -1..=32 {
        for dx in -4..=4 {
            for dz in -4..=4 {
                let r = (dx * dx + dz * dz) as f64;
                if r > 12.25 {
                    continue;
                }
                let (bx, by, bz) = (x + dx, y + dy, z + dz);
                let s = if dy < 0 {
                    if r <= 6.25 {
                        Some(7 << 4)
                    } else {
                        None
                    }
                } else if dy > 0 {
                    Some(0)
                } else if r > 6.25 {
                    Some(7 << 4)
                } else {
                    Some(119 << 4)
                };
                if let Some(s) = s {
                    srv.world.load_chunk(bx >> 4, bz >> 4);
                    crate::tick::set_block(srv, bx, by, bz, s);
                }
            }
        }
    }
    crate::tick::set_block(srv, x, y, z, 7 << 4);
    crate::tick::set_block(srv, x, y + 1, z, 7 << 4);
    crate::tick::set_block(srv, x, y + 2, z, 7 << 4);
    // 횃불 (akf.a facing): 서쪽 칸은 동쪽 보기 1, 동쪽 칸 2, 북쪽 칸 남쪽 보기 3, 남쪽 칸 4
    crate::tick::set_block(srv, x - 1, y + 2, z, (50 << 4) | 1);
    crate::tick::set_block(srv, x + 1, y + 2, z, (50 << 4) | 2);
    crate::tick::set_block(srv, x, y + 2, z - 1, (50 << 4) | 3);
    crate::tick::set_block(srv, x, y + 2, z + 1, (50 << 4) | 4);
    crate::tick::set_block(srv, x, y + 3, z, 7 << 4);
    crate::tick::set_block(srv, x, y + 4, z, 122 << 4);
}

pub(crate) fn track_dragon(srv: &mut Server, d: &mut Dragon) {
    let dc = d.clone();
    let spawn = move || dc.spawn_packets();
    let who = track(srv, &mut d.watch, d.eid, d.x, d.z, 160, &spawn);
    d.track_tick += 1;
    if d.track_tick % 3 == 0 || d.meta_dirty {
        let mut o = Out::id(0x18);
        o.varint(d.eid).i32(fl32(d.x)).i32(fl32(d.y)).i32(fl32(d.z)).i8(ang(d.yaw)).i8(ang(d.pitch)).bool(false);
        send_to(srv, &who, &o);
        let mut h = Out::id(0x19);
        h.varint(d.eid).i8(ang(d.yaw));
        send_to(srv, &who, &h);
        let mut v = Out::id(0x12);
        v.varint(d.eid).i16(vel(d.vx)).i16(vel(d.vy)).i16(vel(d.vz));
        send_to(srv, &who, &v);
        if d.meta_dirty {
            d.meta_dirty = false;
            let mut m = Out::id(0x1C);
            m.varint(d.eid);
            d.write_meta(&mut m);
            send_to(srv, &who, &m);
        }
    }
}

// ───────── 피해 ─────────

/// 피해 출처 (ow 가운데 드래곤·수정이 가리는 것만)
#[derive(Clone, Copy, Debug)]
pub enum Src {
    /// 플레이어가 직접 (때림) 또는 플레이어가 쏜 화살·던진 눈덩이 — 넉백 방향은 플레이어 자리
    Player { x: f64, z: f64 },
    /// 폭발 (ow.c() isExplosion)
    Explosion,
    /// 그 밖 (몹이 쏜 화살 등 — 드래곤은 안 받고 수정은 받는다)
    Other,
}

/// ug.a(ue, ow, float) attackEntityFromPart
fn part_hurt(srv: &mut Server, d: &mut Dragon, part: usize, mut amount: f32, src: Src) -> bool {
    if part != HEAD {
        amount = amount / 4.0 + 1.0;
    }
    let f = d.yaw * PI / 180.0;
    let (s, c) = (mc_sin(f), mc_cos(f));
    let a = d.x + (s * 5.0) as f64 + ((d.rng.next_float() - 0.5) * 2.0) as f64;
    let b = d.y + (d.rng.next_float() * 3.0) as f64 + 1.0;
    let cz = d.z - (c * 5.0) as f64 + ((d.rng.next_float() - 0.5) * 2.0) as f64;
    d.target_pos = (a, b, cz);
    d.target = None;
    if matches!(src, Src::Player { .. } | Src::Explosion) {
        living_hurt(srv, d, amount, src);
    }
    true
}

/// pr.a(ow, float) attackEntityFrom (드래곤: 갑옷 0)
pub(crate) fn living_hurt(srv: &mut Server, d: &mut Dragon, amount: f32, src: Src) -> bool {
    if d.health <= 0.0 {
        return false;
    }
    let first;
    if d.hurt_resist as f32 > 10.0 {
        if amount <= d.last_damage {
            return false;
        }
        d.health = (d.health - (amount - d.last_damage)).clamp(0.0, 200.0);
        d.last_damage = amount;
        first = false;
    } else {
        d.last_damage = amount;
        d.hurt_resist = 20;
        d.health = (d.health - amount).clamp(0.0, 200.0);
        d.hurt_time = 10;
        first = true;
    }
    d.meta_dirty = true;
    if first {
        let mut st = Out::id(0x1A);
        st.i32(d.eid).i8(2);
        srv.broadcast(st);
        if let Src::Player { x, z } = src {
            let (mut dx, mut dz) = (x - d.x, z - d.z);
            while dx * dx + dz * dz < 1.0e-4 {
                dx = (d.rng.next_double() - d.rng.next_double()) * 0.01;
                dz = (d.rng.next_double() - d.rng.next_double()) * 0.01;
            }
            // pr.a(pk, float, double, double) knockBack (밀림 저항 0)
            if d.rng.next_double() >= 0.0 {
                let f1 = (dx * dx + dz * dz).sqrt() as f32 as f64;
                let f2 = 0.4f32 as f64;
                d.vx /= 2.0;
                d.vy /= 2.0;
                d.vz /= 2.0;
                d.vx -= dx / f1 * f2;
                d.vy += f2;
                d.vz -= dz / f1 * f2;
                if d.vy > 0.4f32 as f64 {
                    d.vy = 0.4f32 as f64;
                }
            }
        }
    }
    let pitch = (d.rng.next_float() - d.rng.next_float()) * 0.2 + 1.0;
    if d.health <= 0.0 {
        crate::mob::sound(srv, "game.neutral.die", d.x, d.y, d.z, 5.0, pitch);
        let mut st = Out::id(0x1A);
        st.i32(d.eid).i8(3);
        srv.broadcast(st);
    } else if first {
        crate::mob::sound(srv, "mob.enderdragon.hit", d.x, d.y, d.z, 5.0, pitch);
    }
    true
}

thread_local! {
    /// ---- fix12s-content ---- 지금 맞힌 것이 화살이면 그 eid (1.12 앉은 단계 abg 가 튕기고 불붙임)
    static ARROW: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
}

/// 화살이 드래곤 조각·수정을 맞힘 (bow.rs) — 1.12 abg 가 화살을 알아야 해서 따로
pub fn hurt_arrow(srv: &mut Server, eid: i32, amount: f32, src: Src, arrow: i32) -> Option<bool> {
    ARROW.with(|a| a.set(Some(arrow)));
    let r = hurt(srv, eid, amount, src);
    ARROW.with(|a| a.set(None));
    r
}

/// 드래곤 조각·수정이면 피해 처리 (때리기·화살·눈덩이·폭발). 이 차원 엔드 엔티티가 아니면 None, 받으면 Some(받았나)
pub fn hurt(srv: &mut Server, eid: i32, amount: f32, src: Src) -> Option<bool> {
    if let Some(k) = srv.dims.here.end.crystals.iter().position(|c| c.eid == eid) {
        // uf.a(ow, float): 아무 피해든 체력 0 → 사라지고 폭발 6 (블록 부숨)
        let c = &mut srv.dims.here.end.crystals[k];
        if c.dead {
            return Some(false);
        }
        // ---- fix12s-content ---- 1.12 abc.a(ur, float): 무적(vg.b — 되살리기 중 기둥 수정)이면 안 받음 (창작 플레이어 예외는 미확인)
        let v12 = crate::ver::current().v19();
        if v12 && c.invulnerable {
            return Some(false);
        }
        c.dead = true;
        c.health = 0;
        let (x, y, z, ceid) = (c.x, c.y, c.z, c.eid);
        let mut w = std::mem::take(&mut c.watch);
        untrack(srv, &mut w, ceid);
        srv.dims.here.end.crystals.retain(|c| c.eid != ceid);
        // uf.a: this.o.a(null, s, t, u, 6.0F, true) — World.createExplosion(6번째 인자는 isSmoking).
        // 정품 createExplosion 은 isFlaming=false 로 넘기므로 불은 안 붙는다 (adm.java:1508-1510). 폭발 주체는 null.
        // 1.12: 폭발로 부서지면 (ur.c isExplosion) 또 터지지 않는다
        if !(v12 && matches!(src, Src::Explosion)) {
            crate::v5::event::set_boom("EnderCrystal"); // ---- mods v6 서버 ----
            let _ = crate::mob::explode::explode(srv, None, x, y, z, 6.0, true);
        }
        if v12 {
            crate::v1122::endfight::crystal_destroyed(srv, ceid);
            crate::v1122::dragon12::crystal_destroyed(srv, ceid, (x, y, z), src);
        }
        return Some(true);
    }
    let part = srv.dims.here.end.dragon.as_ref().and_then(|d| if d.eid == eid { Some(None) } else { d.part_of(eid).map(Some) })?;
    let Some(part) = part else {
        // 몸통 자체 (ug.a(ow, float)): 가시 (ox.w) 말고는 안 받음
        return Some(false);
    };
    let mut d = srv.dims.here.end.dragon.take()?;
    let r = if crate::ver::current().v19() { crate::v1122::dragon12::part_hurt(srv, &mut d, part, amount, src, ARROW.with(|a| a.get())) } else { part_hurt(srv, &mut d, part, amount, src) };
    srv.dims.here.end.dragon = Some(d);
    Some(r)
}

/// ---- fix12s-content ---- 드래곤을 세계에서 빼고 보던 플레이어에게 지우기 (ayr 훑기 «포탈 없는 드래곤»)
pub fn untrack_dragon(srv: &mut Server, d: &mut Dragon, eid: i32) {
    untrack(srv, &mut d.watch, eid);
}

/// ---- fix12s-content ---- 수정 하나를 조용히 없앤다 (ayq d 의 abc.X setDead)
pub fn remove_crystal(srv: &mut Server, eid: i32) {
    let Some(k) = srv.dims.here.end.crystals.iter().position(|c| c.eid == eid) else { return };
    let mut c = srv.dims.here.end.crystals.remove(k);
    untrack(srv, &mut c.watch, eid);
}

/// 화살·폭발 후보 상자: (eid, 상자) — 드래곤 조각 + 수정 (ad() canBeCollidedWith)
pub fn boxes(srv: &Server) -> Vec<(i32, Aabb)> {
    let f = &srv.dims.here.end;
    let mut v = Vec::new();
    if let Some(d) = f.dragon.as_ref() {
        for (k, p) in d.parts.iter().enumerate().take(nparts() as usize) {
            v.push((d.eid + 1 + k as i32, p.bb()));
        }
    }
    for c in f.crystals.iter().filter(|c| !c.dead) {
        v.push((c.eid, c.bb()));
    }
    v
}

/// 폭발 (mob/explode.rs) 이 고르는 이 레인 엔티티: (eid, 피해) — 정품 식 그대로 (밀기는 조각·수정에 소용없어 뺀다)
pub fn explosion_targets(srv: &Server, c: &crate::mob::Ctx, center: DVec3, f3: f64, area: &Aabb, by: Option<i32>) -> Vec<(i32, f32)> {
    let mut out = Vec::new();
    for (eid, bb) in boxes(srv) {
        if Some(eid) == by || !bb.intersects(area) {
            continue;
        }
        let pos = DVec3::new((bb.min.x + bb.max.x) / 2.0, bb.min.y, (bb.min.z + bb.max.z) / 2.0);
        let d = ((pos.x - center.x).powi(2) + (pos.y - center.y).powi(2) + (pos.z - center.z).powi(2)).sqrt() / f3;
        if d > 1.0 {
            continue;
        }
        let eye = (bb.max.y - bb.min.y) * 0.85f32 as f64;
        let (dx, dy, dz) = (pos.x - center.x, pos.y + eye - center.y, pos.z - center.z);
        if (dx * dx + dy * dy + dz * dz).sqrt() == 0.0 {
            continue;
        }
        let d14 = crate::mob::explode::density(c, center, &bb) as f64;
        let d10 = (1.0 - d) * d14;
        let dmg = ((d10 * d10 + d10) / 2.0 * 8.0 * f3 + 1.0) as i32 as f32;
        out.push((eid, dmg));
    }
    out
}

/// C02 USE_ENTITY 가 조각·수정이면 처리하고 true (tick.rs use_entity 맨 앞)
pub fn use_entity(srv: &mut Server, i: usize, target: i32, action: i32) -> bool {
    let mine = boxes(srv).iter().any(|(e, _)| *e == target) || srv.dims.here.end.dragon.as_ref().is_some_and(|d| d.eid == target);
    if !mine {
        return false;
    }
    if action != 1 || srv.players[i].spectator() || srv.players[i].dead {
        return true;
    }
    // lm.a(in): 거리² 36 안 (조각 자리 = 발 가운데)
    let Some((_, bb)) = boxes(srv).into_iter().find(|(e, _)| *e == target) else { return true };
    let (tx, ty, tz) = ((bb.min.x + bb.max.x) / 2.0, bb.min.y, (bb.min.z + bb.max.z) / 2.0);
    let p = &srv.players[i];
    if (p.x - tx).powi(2) + (p.y - ty).powi(2) + (p.z - tz).powi(2) >= 36.0 {
        return true;
    }
    // wn.f(pk) attackTargetEntityWithCurrentItem: 기본 + 날카로움, 떨어지는 중이면 ×1.5
    let held = srv.players[i].inv.held_item().cloned();
    let mut f = crate::items::player_attack_damage(srv, i, held.as_ref());
    let f1 = crate::enchant::damage_bonus(held.as_ref(), false, false);
    // 치명 조건 끝의 `&& ☃ instanceof pr` (wn.java:858): 용 조각(ue)·엔더 수정은 pr 이 아니라 치명이 없다
    let crit = false;
    if crit && f > 0.0 {
        f *= 1.5;
    }
    f += f1;
    if f <= 0.0 {
        return true;
    }
    let (px, pz) = (srv.players[i].x, srv.players[i].z);
    if hurt(srv, target, f, Src::Player { x: px, z: pz }) == Some(true) {
        srv.players[i].exhaustion += 0.3;
    }
    true
}

// ───────── 엔더의 눈 ─────────

/// zj.a(zx, wn, adm, cj, cq, …) onItemUse: 눈 없는 엔드 포탈 틀에 끼우고, 고리가 다 차면 3×3 엔드 포탈
pub fn eye_on_block(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> bool {
    let s = srv.world.get(x, y, z);
    if s >> 4 != 120 || s & 4 != 0 {
        return false;
    }
    let s = s | 4;
    crate::tick::set_block(srv, x, y, z, s);
    // ☃.b-- (크리에이티브여도 줄어듦 — 정품 그대로)
    {
        let p = &mut srv.players[i];
        let h = p.inv.held;
        if let Some(it) = p.inv.main[h].as_mut() {
            it.count -= 1;
            if it.count <= 0 {
                p.inv.main[h] = None;
            }
        }
    }
    srv.send_inventory(i);
    // 조각 16 (클라 몫) — rand 32번 (전역 rand 라 셈 안 함)
    activate_ring(srv, x, y, z, s);
    true
}

/// 가로 방향 (meta & 3: 0 남 1 서 2 북 3 동) → (dx, dz)
fn dir(h: u16) -> (i32, i32) {
    match h & 3 {
        0 => (0, 1),
        1 => (-1, 0),
        2 => (0, -1),
        _ => (1, 0),
    }
}

/// 엔드 포탈 고리 검사 (zj.a 나머지): 틀이 보는 쪽 cq, 그 시계 방향 옆 cq.e()
fn activate_ring(srv: &mut Server, x: i32, y: i32, z: i32, s: u16) {
    let (fx, fz) = dir(s);
    // cq.e() rotateY: 남→서, 서→북, 북→동, 동→남
    let (sx, sz) = dir((s & 3) + 1);
    let is_full = |srv: &Server, x: i32, y: i32, z: i32| {
        let t = srv.world.get(x, y, z);
        (t >> 4 == 120, t & 4 != 0)
    };
    let (mut first, mut last) = (0, 0);
    let mut found = false;
    let mut ok = true;
    for k in -2..=2 {
        let (bx, bz) = (x + sx * k, z + sz * k);
        let (frame, eye) = is_full(srv, bx, y, bz);
        if frame {
            if !eye {
                ok = false;
                break;
            }
            last = k;
            if !found {
                first = k;
                found = true;
            }
        }
    }
    if !(ok && last == first + 2) {
        return;
    }
    let (ox, oz) = (x + fx * 4, z + fz * 4);
    for k in first..=last {
        let (frame, eye) = is_full(srv, ox + sx * k, y, oz + sz * k);
        if !frame || !eye {
            ok = false;
            break;
        }
    }
    let mut k = first - 1;
    while k <= last + 1 {
        let (bx, bz) = (x + sx * k, z + sz * k);
        for j in 1..=3 {
            let (frame, eye) = is_full(srv, bx + fx * j, y, bz + fz * j);
            if !frame || !eye {
                ok = false;
                break;
            }
        }
        k += 4;
    }
    if !ok {
        return;
    }
    for k in first..=last {
        let (bx, bz) = (x + sx * k, z + sz * k);
        for j in 1..=3 {
            crate::tick::set_block(srv, bx + fx * j, y, bz + fz * j, 119 << 4);
        }
    }
}

/// zj.a(zx, adm, wn) onItemRightClick: 틀을 보고 있으면 안 던짐, 아니면 가장 가까운 요새 쪽으로 wr 를 날린다
pub fn throw_eye(srv: &mut Server, i: usize) {
    if looking_at_frame(srv, i) {
        return;
    }
    let (px, py, pz) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
    let Some((tx, ty, tz)) = srv.world.gen.stronghold(px.floor() as i32, py.floor() as i32, pz.floor() as i32) else { return };
    let f = &mut srv.dims.here.end;
    let r = f.rng();
    let e = new_eye(px, py, pz, (tx, ty, tz), r);
    let pitch = 0.4 / (r.next_float() * 0.4 + 0.8);
    f.eyes.push(e);
    crate::mob::sound(srv, "random.bow", px, py, pz, 0.5, pitch);
    // 1002 (클릭 소리) — 플레이어 자리
    let mut o = Out::id(0x28);
    o.i32(1002).pos(px.floor() as i32, py.floor() as i32, pz.floor() as i32).i32(0).bool(false);
    crate::mob::broadcast_near(srv, px, pz, &o);
    if !srv.players[i].creative() {
        let p = &mut srv.players[i];
        let h = p.inv.held;
        if let Some(it) = p.inv.main[h].as_mut() {
            it.count -= 1;
            if it.count <= 0 {
                p.inv.main[h] = None;
            }
        }
        srv.send_inventory(i);
    }
}

/// wr(adm, x, y, z) + wr.a(cj): 12칸 넘게 멀면 그 쪽으로 12칸·8칸 위, 아니면 요새 자리 그대로. e = rand(5) > 0
pub fn new_eye(x: f64, y: f64, z: f64, (tx, ty, tz): (i32, i32, i32), r: &mut JRand) -> Eye {
    let mut e = Eye { eid: alloc(1), x, y, z, vx: 0.0, vy: 0.0, vz: 0.0, yaw: 0.0, pitch: 0.0, target: (0.0, 0.0, 0.0), life: 0, survive: false, watch: Watch::default() };
    let (dx, dz) = (tx as f64 - e.x, tz as f64 - e.z);
    let l = sqrt_f(dx * dx + dz * dz);
    if l > 12.0 {
        e.target = (e.x + dx / l as f64 * 12.0, e.y + 8.0, e.z + dz / l as f64 * 12.0);
    } else {
        e.target = (tx as f64, ty as f64, tz as f64);
    }
    e.life = 0;
    e.survive = r.next_int_n(5) > 0;
    e
}

/// zw.a(adm, wn, boolean) 의 블록 광선 (거리 5, 액체 무시) 이 엔드 포탈 틀에 닿나 — 0.05 걸음 근사
fn looking_at_frame(srv: &Server, i: usize) -> bool {
    let p = &srv.players[i];
    let (ex, ey, ez) = p.eye();
    let (yaw, pitch) = ((p.yaw as f64).to_radians(), (p.pitch as f64).to_radians());
    let d = (-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos());
    let mut t = 0.0;
    while t < 5.0 {
        let (x, y, z) = ((ex + d.0 * t).floor() as i32, (ey + d.1 * t).floor() as i32, (ez + d.2 * t).floor() as i32);
        let s = srv.world.get(x, y, z) >> 4;
        if s == 120 {
            // 틀 높이 13/16
            return (ey + d.1 * t) - y as f64 <= 0.8125;
        }
        if crate::block::row(s).blocks_move {
            return false;
        }
        t += 0.05;
    }
    false
}

fn eye_spawn(e: &Eye) -> Vec<Out> {
    let mut o = Out::id(0x0E);
    o.varint(e.eid).u8(72).i32(fl32(e.x)).i32(fl32(e.y)).i32(fl32(e.z)).i8(ang(e.pitch)).i8(ang(e.yaw)).i32(0);
    let mut v = Out::id(0x12);
    v.varint(e.eid).i16(vel(e.vx)).i16(vel(e.vy)).i16(vel(e.vz));
    vec![o, v]
}

fn tick_eyes(srv: &mut Server) {
    let mut list = std::mem::take(&mut srv.dims.here.end.eyes);
    let mut dead = Vec::new();
    for e in list.iter_mut() {
        // wr.t_
        let (prev_yaw, prev_pitch) = (e.yaw, e.pitch);
        e.x += e.vx;
        e.y += e.vy;
        e.z += e.vz;
        let f = sqrt_f(e.vx * e.vx + e.vz * e.vz);
        e.yaw = (e.vx.atan2(e.vz) * 180.0 / PI as f64) as f32;
        e.pitch = (e.vy.atan2(f as f64) * 180.0 / PI as f64) as f32;
        let (mut pp, mut py) = (prev_pitch, prev_yaw);
        while e.pitch - pp < -180.0 {
            pp -= 360.0;
        }
        while e.pitch - pp >= 180.0 {
            pp += 360.0;
        }
        while e.yaw - py < -180.0 {
            py -= 360.0;
        }
        while e.yaw - py >= 180.0 {
            py += 360.0;
        }
        e.pitch = pp + (e.pitch - pp) * 0.2;
        e.yaw = py + (e.yaw - py) * 0.2;
        let d0 = e.target.0 - e.x;
        let d1 = e.target.2 - e.z;
        let f1 = (d0 * d0 + d1 * d1).sqrt() as f32;
        let f2 = d1.atan2(d0) as f32;
        let mut d2 = f as f64 + (f1 - f) as f64 * 0.0025;
        if f1 < 1.0 {
            d2 *= 0.8;
            e.vy *= 0.8;
        }
        e.vx = (f2 as f64).cos() * d2;
        e.vz = (f2 as f64).sin() * d2;
        if e.y < e.target.1 {
            e.vy += (1.0 - e.vy) * 0.015f32 as f64;
        } else {
            e.vy += (-1.0 - e.vy) * 0.015f32 as f64;
        }
        e.life += 1;
        if e.life > 80 {
            dead.push(e.clone());
            continue;
        }
        let ec = e.clone();
        let spawn = move || eye_spawn(&ec);
        let who = track(srv, &mut e.watch, e.eid, e.x, e.z, 64, &spawn);
        if e.life % 4 == 0 {
            let mut o = Out::id(0x18);
            o.varint(e.eid).i32(fl32(e.x)).i32(fl32(e.y)).i32(fl32(e.z)).i8(ang(e.yaw)).i8(ang(e.pitch)).bool(false);
            send_to(srv, &who, &o);
            let mut v = Out::id(0x12);
            v.varint(e.eid).i16(vel(e.vx)).i16(vel(e.vy)).i16(vel(e.vz));
            send_to(srv, &who, &v);
        }
    }
    list.retain(|e| e.life <= 80);
    list.append(&mut srv.dims.here.end.eyes);
    srv.dims.here.end.eyes = list;
    for mut e in dead {
        untrack(srv, &mut e.watch, e.eid);
        if e.survive {
            crate::entity::spawn_item(srv, e.x, e.y, e.z, Item::new(381, 1, 0), false);
        } else {
            let mut o = Out::id(0x28);
            o.i32(2003).pos(e.x.floor() as i32, e.y.floor() as i32, e.z.floor() as i32).i32(0).bool(false);
            crate::mob::broadcast_near(srv, e.x, e.z, &o);
        }
    }
}

/// 시험용: 지금 차원의 눈 (eid, x, y, z, 목표)
pub fn eyes(srv: &Server) -> Vec<(i32, f64, f64, f64, (f64, f64, f64))> {
    srv.dims.here.end.eyes.iter().map(|e| (e.eid, e.x, e.y, e.z, e.target)).collect()
}

// ───────── 저장 (청크 Entities) ─────────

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

fn is_mine(t: &Tag) -> bool {
    t.compound().is_some_and(|c| matches!(c.str("id"), "EnderDragon" | "EnderCrystal"))
}

fn base_tag(id: &str, x: f64, y: f64, z: f64, v: (f64, f64, f64), yaw: f32, pitch: f32, uuid: u128) -> Compound {
    let mut t = Compound::new();
    t.set("id", Tag::Str(id.into()));
    t.set("Pos", Tag::doubles(&[x, y, z]));
    t.set("Motion", Tag::doubles(&[v.0, v.1, v.2]));
    t.set("Rotation", Tag::floats(&[yaw, pitch]));
    t.set("FallDistance", Tag::Float(0.0));
    t.set("Fire", Tag::Short(-1));
    t.set("Air", Tag::Short(300));
    t.set("OnGround", Tag::Byte(0));
    t.set("Dimension", Tag::Int(1));
    t.set("Invulnerable", Tag::Byte(0));
    t.set("PortalCooldown", Tag::Int(0));
    t.set("UUIDMost", Tag::Long((uuid >> 64) as u64 as i64));
    t.set("UUIDLeast", Tag::Long(uuid as u64 as i64));
    t
}

/// 새로 올라온 청크에서 드래곤·수정을 꺼낸다
pub(crate) fn ingest(srv: &mut Server) {
    let keys: Vec<(i32, i32)> = srv.world.chunks.keys().filter(|k| !srv.dims.here.end.ingested.contains(k)).copied().collect();
    for k in keys {
        srv.dims.here.end.ingested.insert(k);
        let c = srv.world.chunks.get_mut(&k).unwrap();
        if !c.extra.has("Entities") {
            continue;
        }
        let ents = entities_mut(c);
        let (mine, rest): (Vec<Tag>, Vec<Tag>) = std::mem::take(ents).into_iter().partition(is_mine);
        *ents = rest;
        for t in mine {
            let Some(t) = t.compound() else { continue };
            let pos: Vec<f64> = t.list("Pos").iter().map(|v| v.float().unwrap_or(0.0)).collect();
            if pos.len() != 3 {
                continue;
            }
            let rot: Vec<f64> = t.list("Rotation").iter().map(|v| v.float().unwrap_or(0.0)).collect();
            let yaw = rot.first().copied().unwrap_or(0.0) as f32;
            let f = &mut srv.dims.here.end;
            if t.str("id") == "EnderCrystal" {
                let mut c = Crystal::new(pos[0], pos[1], pos[2], yaw, f.rng());
                // ---- fix12s-content ---- abc.a(fy) BeamTarget·ShowBottom, vg Invulnerable
                if let Some(b) = t.compound("BeamTarget") {
                    c.beam = Some((b.int("X") as i32, b.int("Y") as i32, b.int("Z") as i32));
                }
                if t.has("ShowBottom") {
                    c.show_bottom = t.boolean("ShowBottom");
                }
                c.invulnerable = t.boolean("Invulnerable");
                f.crystals.push(c);
            } else if f.dragon.is_none() {
                let seed = f.rng().next_long();
                let mut d = Dragon::new(pos[0], pos[1], pos[2], yaw, seed);
                let mot: Vec<f64> = t.list("Motion").iter().map(|v| v.float().unwrap_or(0.0)).collect();
                if mot.len() == 3 {
                    (d.vx, d.vy, d.vz) = (mot[0], mot[1], mot[2]);
                }
                d.health = if t.has("HealF") { t.float("HealF") as f32 } else { t.int("Health") as f32 };
                if t.has("UUIDMost") {
                    d.uuid = ((t.int("UUIDMost") as u64 as u128) << 64) | t.int("UUIDLeast") as u64 as u128;
                }
                // ---- fix12s-content ---- abd.a(fy) DragonPhase
                if crate::ver::current().v19() {
                    let ph = if t.has("DragonPhase") { t.int("DragonPhase") as i32 } else { crate::v1122::dragon12::HOVER };
                    crate::v1122::dragon12::set_phase(&mut d, ph);
                }
                f.dragon = Some(d);
            }
        }
    }
}

/// 저장 직전 (mob::store_all): 드래곤·수정을 자기 청크 Entities 에 넣는다
pub fn store_all(srv: &mut Server) {
    if srv.world.dim != 1 {
        return;
    }
    clear_tags(srv);
    let mut tags: Vec<((i32, i32), Compound)> = Vec::new();
    let f = &srv.dims.here.end;
    if let Some(d) = f.dragon.as_ref() {
        let mut t = base_tag("EnderDragon", d.x, d.y, d.z, (d.vx, d.vy, d.vz), d.yaw, d.pitch, d.uuid);
        t.set("HealF", Tag::Float(d.health));
        t.set("Health", Tag::Short(d.health.ceil() as i16));
        t.set("HurtTime", Tag::Short(d.hurt_time as i16));
        t.set("DeathTime", Tag::Short(0));
        t.set("PersistenceRequired", Tag::Byte(0));
        if let Some(p) = &d.p12 {
            t.set("DragonPhase", Tag::Int(p.phase as i32));
        }
        tags.push((((d.x.floor() as i32) >> 4, (d.z.floor() as i32) >> 4), t));
    }
    for c in f.crystals.iter().filter(|c| !c.dead) {
        let mut t = base_tag("EnderCrystal", c.x, c.y, c.z, (0.0, 0.0, 0.0), c.yaw, 0.0, c.eid as u128);
        if crate::ver::current().v19() {
            // ---- fix12s-content ---- abc.b(fy)
            if let Some((x, y, z)) = c.beam {
                let mut b = Compound::new();
                b.set("X", Tag::Int(x));
                b.set("Y", Tag::Int(y));
                b.set("Z", Tag::Int(z));
                t.set("BeamTarget", Tag::Compound(b));
            }
            t.set("ShowBottom", Tag::Byte(c.show_bottom as i8));
            t.set("Invulnerable", Tag::Byte(c.invulnerable as i8));
        }
        tags.push((((c.x.floor() as i32) >> 4, (c.z.floor() as i32) >> 4), t));
    }
    for (k, t) in tags {
        if let Some(c) = srv.world.chunks.get_mut(&k) {
            entities_mut(c).push(Tag::Compound(t));
            c.dirty = true;
        }
    }
}

fn clear_tags(srv: &mut Server) {
    for c in srv.world.chunks.values_mut() {
        if c.extra.has("Entities") {
            entities_mut(c).retain(|t| !is_mine(t));
        }
    }
}

/// 저장 뒤 / 청크 내린 뒤: 넣었던 칸을 빼고, 청크가 내려간 드래곤·수정은 목록에서 뺀다 (다시 올라오면 ingest)
pub fn after_store(srv: &mut Server) {
    if srv.world.dim != 1 {
        return;
    }
    clear_tags(srv);
    let world = &srv.world;
    srv.dims.here.end.ingested.retain(|k| world.chunks.contains_key(k));
    let loaded = |x: f64, z: f64| world.chunks.contains_key(&((x.floor() as i32) >> 4, (z.floor() as i32) >> 4));
    let f = &mut srv.dims.here.end;
    if f.dragon.as_ref().is_some_and(|d| !loaded(d.x, d.z)) {
        let mut d = f.dragon.take().unwrap();
        let w = std::mem::take(&mut d.watch);
        let eid = d.eid;
        let mut w = w;
        untrack(srv, &mut w, eid);
    }
    let f = &mut srv.dims.here.end;
    let (gone, keep): (Vec<Crystal>, Vec<Crystal>) = std::mem::take(&mut f.crystals).into_iter().partition(|c| !loaded(c.x, c.z));
    f.crystals = keep;
    for mut c in gone {
        untrack(srv, &mut c.watch, c.eid);
    }
}

// ───────── 엔드 포탈 ─────────

/// 플레이어가 엔드 포탈 칸에 닿음 (BlockEndPortal → lf.c(1))
pub fn enter_end_portal_player(srv: &mut Server, i: usize) {
    if srv.world.dim == 1 {
        // lf.c(int): 엔드에서 1 → theEnd2, 엔딩 (S2B 4), 세계에서 빠짐, C16 기다림
        crate::achievement::trigger(srv, i, "theEnd2");
        let uuid = srv.players[i].uuid;
        if srv.dims.won.insert(uuid) {
            let mut o = crate::proto::Out::id(0x2B);
            o.u8(4).f32(0.0);
            srv.players[i].conn.send(o);
            srv.players[i].dead = true;
            // ---- isrvscale ---- 트래커에서 빼기 (보던 사람에게 S13 — ptrack.rs)
            crate::ptrack::remove(srv, i);
        }
    } else {
        // lf.c(int): 겉세계 → 엔드면 theEnd, 그 밖(네더에서 엔드 포탈은 없음)은 portal
        crate::achievement::trigger(srv, i, if srv.world.dim == 0 { "theEnd" } else { "portal" });
        crate::dim::queue_player(srv, i, 1, crate::dim::How::Portal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::test_server;

    fn add_player(srv: &mut Server, x: f64, y: f64, z: f64) -> usize {
        let (conn, rx) = crate::conn::Conn::test();
        std::mem::forget(rx);
        let eid = 1 + srv.players.len() as i32;
        let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
        p.joined = true;
        p.x = x;
        p.y = y;
        p.z = z;
        p.on_ground = true;
        srv.players.push(p);
        srv.players.len() - 1
    }

    fn end_server(tag: &str) -> Server {
        let mut srv = test_server(tag, 2);
        srv.world.dim = 1;
        srv
    }

    fn run(srv: &mut Server, n: i32) {
        for _ in 0..n {
            srv.tick += 1;
            tick(srv);
        }
    }

    /// 틀 12 개 (속 3×3 이 x0..2, z0..2, y=4) — 저마다 안쪽을 본다. eyes 개는 눈을 미리 끼운다
    fn ring(srv: &mut Server, eyes: usize) -> Vec<(i32, i32, i32)> {
        let mut v = Vec::new();
        for k in 0..3 {
            v.push((k, -1, 0u16)); // 북쪽 줄: 남쪽 보기
            v.push((k, 3, 2)); // 남쪽 줄: 북쪽 보기
            v.push((-1, k, 3)); // 서쪽 줄: 동쪽 보기
            v.push((3, k, 1)); // 동쪽 줄: 서쪽 보기
        }
        let mut out = Vec::new();
        for (n, (x, z, f)) in v.into_iter().enumerate() {
            let eye = if n < eyes { 4 } else { 0 };
            srv.world.set(x, 4, z, (120 << 4) | f | eye);
            out.push((x, 4, z));
        }
        out
    }

    #[test]
    fn eye_fills_last_frame_and_opens_portal() {
        let mut srv = test_server("endframe", 2);
        let i = add_player(&mut srv, 1.5, 4.0, 5.5);
        let frames = ring(&mut srv, 11);
        let last = frames[11];
        srv.players[i].inv.main[0] = Some(Item::new(381, 3, 0));
        srv.players[i].inv.held = 0;
        // 눈이 이미 있는 틀은 안 받는다
        assert!(!eye_on_block(&mut srv, i, frames[0].0, 4, frames[0].2));
        assert!(eye_on_block(&mut srv, i, last.0, 4, last.2));
        assert_eq!(srv.world.get(last.0, 4, last.2) & 4, 4, "눈 끼움");
        assert_eq!(srv.players[i].inv.main[0].as_ref().map(|it| it.count), Some(2), "눈 하나 씀");
        for x in 0..3 {
            for z in 0..3 {
                assert_eq!(srv.world.get(x, 4, z) >> 4, 119, "엔드 포탈 ({x},{z})");
            }
        }
        // 고리 밖·모서리는 그대로
        assert_eq!(srv.world.get(-1, 4, -1) >> 4, 0);
    }

    #[test]
    fn eye_ring_with_wrong_facing_stays_closed() {
        let mut srv = test_server("endframe2", 2);
        let i = add_player(&mut srv, 1.5, 4.0, 5.5);
        let frames = ring(&mut srv, 11);
        // 정품은 다른 틀의 방향은 안 본다 — 마지막에 누른 틀 (동쪽 줄) 이 바깥 (동쪽) 을 보면 반대편을 못 찾는다
        let last = frames[11];
        srv.world.set(last.0, 4, last.2, (120 << 4) | 3);
        srv.players[i].inv.main[0] = Some(Item::new(381, 1, 0));
        assert!(eye_on_block(&mut srv, i, last.0, 4, last.2));
        let open = (0..3).flat_map(|x| (0..3).map(move |z| (x, z))).filter(|&(x, z)| srv.world.get(x, 4, z) >> 4 == 119).count();
        assert_eq!(open, 0, "방향이 틀리면 안 열림");
    }

    #[test]
    fn thrown_eye_target_and_flight() {
        let mut srv = test_server("endeye", 2);
        let _ = add_player(&mut srv, 0.5, 4.0, 0.5);
        let mut r = JRand::new(5);
        // 멀면 그 쪽 12칸·8칸 위
        let e = new_eye(0.5, 4.0, 0.5, (1000, 40, 0), &mut r);
        assert!((e.target.0 - 12.5).abs() < 1e-3 && (e.target.1 - 12.0).abs() < 1e-9 && (e.target.2 - 0.494).abs() < 1e-3, "{:?}", e.target);
        // 가까우면 그 자리
        let e2 = new_eye(0.5, 4.0, 0.5, (5, 30, 3), &mut r);
        assert_eq!(e2.target, (5.0, 30.0, 3.0));
        let survive = e.survive;
        srv.dims.here.end.eyes.push(e);
        let mut path = Vec::new();
        for _ in 0..81 {
            srv.tick += 1;
            tick(&mut srv);
            if let Some(e) = eyes(&srv).first() {
                path.push((e.1, e.2, e.3));
            }
        }
        assert_eq!(path.len(), 80, "81 틱째 사라짐");
        let (x80, y80, z80) = path[79];
        eprintln!("[수치] 엔더의 눈 80틱 뒤 ({x80:.3},{y80:.3},{z80:.3}) 목표 (12.5,12,0.5), 남김 {survive}");
        assert!(x80 > 6.0 && x80 < 13.5 && (z80 - 0.5).abs() < 0.2, "목표 쪽으로 {path:?}");
        assert!(y80 > 6.0, "위로 뜸");
        assert!(eyes(&srv).is_empty());
        let items = srv.entities.iter().filter(|e| matches!(&e.kind, crate::entity::Kind::Item { item, .. } if item.id == 381)).count();
        assert_eq!(items, survive as usize, "남김이면 눈 아이템");
    }

    #[test]
    fn dragon_flies_heals_and_crystal_explosion_hurts_it() {
        let mut srv = end_server("enddragon");
        let mut d = Dragon::new(0.5, 30.0, 0.5, 0.0, 9);
        d.health = 150.0;
        srv.dims.here.end.dragon = Some(d);
        // 기둥 꼭대기처럼 수정 밑에 기반암 (정품 agv.c onBlockAdded: 받침 없는 불은 바로 공기)
        srv.world.set(10, 9, 0, 7 << 4);
        let c = Crystal::new(10.5, 10.0, 0.5, 0.0, &mut JRand::new(1));
        let ceid = c.eid;
        srv.dims.here.end.crystals.push(c);
        let mut healed = 0.0f32;
        let mut moved = 0.0f64;
        for _ in 0..200 {
            run(&mut srv, 1);
            let d = srv.dims.here.end.dragon.as_ref().unwrap();
            healed = healed.max(d.health);
            moved = moved.max(((d.x - 0.5).powi(2) + (d.z - 0.5).powi(2)).sqrt());
            if d.healing.is_some() {
                break;
            }
        }
        // 고치는 수정 이어짐 → 10틱마다 +1
        assert_eq!(srv.dims.here.end.dragon.as_ref().unwrap().healing, Some(ceid), "가까운 수정");
        let h0 = srv.dims.here.end.dragon.as_ref().unwrap().health;
        run(&mut srv, 25);
        let d = srv.dims.here.end.dragon.as_ref().unwrap();
        assert!(d.health >= h0 + 2.0, "수정 회복 {h0} → {}", d.health);
        // 수정 아래 불
        assert_eq!(srv.world.get(10, 10, 0) >> 4, 51, "수정 발밑 불");
        // 수정을 때리면 터지고, 이어진 드래곤은 다음 틱 머리에 폭발 10
        let before = d.health;
        let hurt_resist = d.hurt_resist;
        assert_eq!(hurt(&mut srv, ceid, 1.0, Src::Player { x: 10.0, z: 5.0 }), Some(true));
        assert!(srv.dims.here.end.crystals.is_empty(), "수정 사라짐");
        run(&mut srv, 1);
        let d = srv.dims.here.end.dragon.as_ref().unwrap();
        eprintln!("[수치] 드래곤 처음 200틱 안 최대 이동 {moved:.1}칸, 수정 회복 뒤 {before} → 수정 폭발 뒤 {} (맞음 저항 {hurt_resist})", d.health);
        assert!(d.health <= before - 10.0 + 1e-3 || d.health < before, "수정이 부서지면 드래곤 피해 {before} → {}", d.health);
        let p0 = (d.x, d.y, d.z);
        let mut path = 0.0;
        for _ in 0..200 {
            let a = srv.dims.here.end.dragon.as_ref().map(|d| (d.x, d.z)).unwrap();
            run(&mut srv, 1);
            let b = srv.dims.here.end.dragon.as_ref().map(|d| (d.x, d.z)).unwrap();
            path += ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
        }
        eprintln!("[수치] 200틱 날아간 길 {path:.1}칸 (틱당 {:.2})", path / 200.0);
        let d = srv.dims.here.end.dragon.as_ref().unwrap();
        let far = ((d.x - p0.0).powi(2) + (d.z - p0.2).powi(2)).sqrt();
        eprintln!("[수치] 그 뒤 200틱 이동 {far:.1}칸, 자리 ({:.1},{:.1},{:.1}), 머리-몸 거리 {:.2}", d.x, d.y, d.z, ((d.parts[HEAD].x - d.parts[BODY].x).powi(2) + (d.parts[HEAD].z - d.parts[BODY].z).powi(2)).sqrt());
        assert!(far > 10.0 && moved >= 0.0, "날아다님");
    }

    #[test]
    fn dragon_part_damage_rules() {
        let mut srv = end_server("endparts");
        let d = Dragon::new(0.5, 40.0, 0.5, 0.0, 3);
        let eid = d.eid;
        srv.dims.here.end.dragon = Some(d);
        // 머리 그대로, 다른 조각은 /4 + 1
        assert_eq!(hurt(&mut srv, eid + 1, 8.0, Src::Player { x: 0.0, z: 10.0 }), Some(true));
        assert_eq!(srv.dims.here.end.dragon.as_ref().unwrap().health, 192.0);
        srv.dims.here.end.dragon.as_mut().unwrap().hurt_resist = 0;
        assert_eq!(hurt(&mut srv, eid + 2, 8.0, Src::Player { x: 0.0, z: 10.0 }), Some(true));
        assert_eq!(srv.dims.here.end.dragon.as_ref().unwrap().health, 189.0, "몸 8/4+1 = 3");
        // 몹이 쏜 화살 (플레이어 아님, 폭발 아님) → 안 받음 (그래도 true)
        srv.dims.here.end.dragon.as_mut().unwrap().hurt_resist = 0;
        assert_eq!(hurt(&mut srv, eid + 1, 8.0, Src::Other), Some(true));
        assert_eq!(srv.dims.here.end.dragon.as_ref().unwrap().health, 189.0);
        // 몸통 eid 는 안 받음
        assert_eq!(hurt(&mut srv, eid, 8.0, Src::Explosion), Some(false));
        // 맞음 저항 (20틱 안 같은 피해는 안 들어감)
        assert_eq!(hurt(&mut srv, eid + 1, 2.0, Src::Explosion), Some(true));
        let h = srv.dims.here.end.dragon.as_ref().unwrap().health;
        assert_eq!(hurt(&mut srv, eid + 1, 2.0, Src::Explosion), Some(true));
        assert_eq!(srv.dims.here.end.dragon.as_ref().unwrap().health, h, "맞음 저항");
        assert_eq!(hurt(&mut srv, 12345, 2.0, Src::Explosion), None);
    }

    #[test]
    fn dragon_death_xp_exit_portal_and_egg() {
        let mut srv = end_server("enddeath");
        let mut d = Dragon::new(3.5, 70.0, -2.5, 0.0, 4);
        d.health = 5.0;
        srv.dims.here.end.dragon = Some(d);
        let eid = srv.dims.here.end.dragon.as_ref().unwrap().eid;
        hurt(&mut srv, eid + 1, 50.0, Src::Player { x: 0.0, z: 0.0 });
        assert_eq!(srv.dims.here.end.dragon.as_ref().unwrap().health, 0.0);
        let mut last = (0.0, 0.0, 0.0);
        let mut ticks = 0;
        while srv.dims.here.end.dragon.is_some() && ticks < 300 {
            let d = srv.dims.here.end.dragon.as_ref().unwrap();
            last = (d.x, d.y, d.z);
            run(&mut srv, 1);
            ticks += 1;
        }
        assert_eq!(ticks, 200, "죽는 데 200틱");
        let total = crate::xp::orb_total();
        eprintln!("[수치] 드래곤 죽음 {ticks}틱, 경험치 구슬 합 {total}, 마지막 자리 {last:?}");
        assert_eq!(total, 12000, "1000×10 + 2000");
        let (x, z) = (last.0.floor() as i32, last.2.floor() as i32);
        let y = 64;
        assert_eq!(srv.world.get(x, y, z) >> 4, 7, "가운데 기반암");
        assert_eq!(srv.world.get(x, y + 3, z) >> 4, 7);
        assert_eq!(srv.world.get(x, y + 4, z) >> 4, 122, "알");
        // 횃불: 정품 ug.a(cj) 은 기둥 서쪽 칸에 FACING=EAST (받침 = 그 서쪽 공기) 처럼 반대로 놓아
        // akf.c onBlockAdded → f() 가 바로 떨어뜨린다. 놓였거나 떨어진 횃불 합이 4
        let placed = [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)].iter().filter(|&&(a, b)| srv.world.get(a, y + 2, b) >> 4 == 50).count();
        let dropped: i32 = srv.entities.iter().filter_map(|e| match &e.kind {
            crate::entity::Kind::Item { item, .. } if item.id == 50 => Some(item.count as i32),
            _ => None,
        }).sum();
        eprintln!("[수치] 귀환 포탈 횃불: 놓임 {placed}, 떨어짐 {dropped}");
        assert_eq!(placed as i32 + dropped, 4, "횃불 4");
        let portal = (-4..=4).flat_map(|dx| (-4..=4).map(move |dz| (dx, dz))).filter(|&(dx, dz)| srv.world.get(x + dx, y, z + dz) >> 4 == 119).count();
        let rim = (-4..=4).flat_map(|dx| (-4..=4).map(move |dz| (dx, dz))).filter(|&(dx, dz)| (dx != 0 || dz != 0) && srv.world.get(x + dx, y, z + dz) >> 4 == 7).count();
        assert_eq!(portal, 20, "엔드 포탈 칸 (반지름² ≤ 6.25, 가운데 빼고)");
        assert_eq!(rim, 16, "테두리 기반암 (6.25 < r² ≤ 12.25)");
        assert_eq!(srv.world.get(x + 2, y - 1, z) >> 4, 7, "아래 기반암");
    }

    #[test]
    fn ring_and_parts_follow_body() {
        let mut d = Dragon::new(0.0, 128.0, 0.0, 30.0, 1);
        d.ring_i = 0;
        for r in d.ring.iter_mut() {
            r[0] = 30.0;
            r[1] = 128.0;
        }
        assert_eq!(d.ring_at(5), [30.0, 128.0, 0.0]);
        // 조각 eid: 몸통 + 1..7
        assert_eq!(d.part_of(d.eid + 1), Some(HEAD));
        assert_eq!(d.part_of(d.eid + 7), Some(6));
        assert_eq!(d.part_of(d.eid), None);
        assert_eq!(d.part_of(d.eid + 8), None);
    }

    #[test]
    fn frame_direction_rotation() {
        // cq.e() rotateY (시계): 남(0)→서(1)→북(2)→동(3)→남
        assert_eq!(dir(0), (0, 1));
        assert_eq!(dir(1), (-1, 0));
        assert_eq!(dir(2), (0, -1));
        assert_eq!(dir(3), (1, 0));
        assert_eq!(dir(4), (0, 1));
    }
}

#[cfg(test)]
mod endfix_tests {
    //! endfix: ug.a(ue, ow, float) 부위 피해식과 ug.n() 의 수정 회복/파괴 피해 (ug.java:246-330)
    use super::*;
    use crate::server::test_server;

    #[test]
    fn part_damage_head_quarter_plus_one_and_explosion_heal() {
        let mut srv = test_server("endfix-part", 2);
        srv.world.dim = 1;
        let mut d = Dragon::new(0.0, 64.0, 0.0, 0.0, 7);
        // 머리는 피해 그대로 (ug.java:247-249)
        assert!(part_hurt(&mut srv, &mut d, HEAD, 7.0, Src::Player { x: 0.0, z: 3.0 }));
        assert!((d.health - 193.0).abs() < 1e-4, "머리 7 → {}", d.health);
        // 다른 부위는 피해/4 + 1 — 무적 창이 지난 뒤
        d.hurt_resist = 0;
        assert!(part_hurt(&mut srv, &mut d, BODY, 7.0, Src::Player { x: 0.0, z: 3.0 }));
        assert!((d.health - (193.0 - 2.75)).abs() < 1e-4, "몸 7/4+1 = 2.75 → {}", d.health);
        // 그 밖(몹이 쏜 화살)은 안 들어간다
        d.hurt_resist = 0;
        let before = d.health;
        assert!(part_hurt(&mut srv, &mut d, HEAD, 10.0, Src::Other));
        assert_eq!(d.health, before, "Src::Other 는 피해 없음");

        // ug.n(): 회복 중인 수정이 죽으면 머리에 폭발 10 (ow.a(null) = causeExplosionDamage(null))
        let mut c = Crystal::new(0.0, 64.0, 0.0, 0.0, &mut JRand::new(3));
        let ceid = c.eid;
        srv.dims.here.end.crystals.push(c);
        d.healing = Some(ceid);
        d.health = 100.0;
        d.ticks = 10;
        d.hurt_resist = 0;
        heal(&mut srv, &mut d);
        assert_eq!(d.health, 101.0, "10틱마다 +1");
        srv.dims.here.end.crystals.clear();
        d.hurt_resist = 0;
        heal(&mut srv, &mut d);
        assert_eq!(d.healing, None, "죽은 수정은 놓는다");
        assert_eq!(d.health, 91.0, "머리에 폭발 10");
    }

    #[test]
    fn crystal_break_explodes_power_6_and_frees_heal() {
        let mut srv = test_server("endfix-crystal", 2);
        srv.world.dim = 1;
        let c = Crystal::new(0.0, 64.0, 0.0, 0.0, &mut JRand::new(4));
        let ceid = c.eid;
        srv.dims.here.end.crystals.push(c);
        let mut d = Dragon::new(0.0, 64.0, 8.0, 0.0, 9);
        d.healing = Some(ceid);
        srv.dims.here.end.dragon = Some(d);
        assert_eq!(hurt(&mut srv, ceid, 1.0, Src::Player { x: 0.0, z: 2.0 }), Some(true));
        assert!(srv.dims.here.end.crystals.is_empty(), "수정이 목록에서 빠진다 (S13 는 추적 몫)");
        // 폭발 6.0 은 S27 로 나가고(플레이어 없으면 안 나감), 드래곤 조각 피해 계산에 쓰인다
        let mut d = srv.dims.here.end.dragon.take().unwrap();
        assert_eq!(d.healing, Some(ceid), "드래곤은 다음 틱에야 안다 (bz.I)");
        d.health = 200.0;
        d.hurt_resist = 0;
        heal(&mut srv, &mut d);
        assert_eq!(d.healing, None);
        assert_eq!(d.health, 190.0, "수정이 부서지면 드래곤 10");
        srv.dims.here.end.dragon = Some(d);
    }
}
