//! 아이템 엔티티 (정품 uz EntityItem) 와 떨어지는 블록 (uy EntityFallingBlock). 다른 엔티티(몹)는 아직 없음.
//! 저장: 청크 Entities 에 넣지 않는다 (서버를 끄면 바닥 아이템은 사라짐 — 정품과 다른 점, docs/lanes/rsingle.md).

use crate::block;
use crate::proto::{Item, Out};
use crate::server::{angle, Server};
use crate::v1122::blocks as b12;

pub enum Kind {
    /// thrower = uz.f (Thrower) — Q 로 던진 플레이어 이름 (wn.a(zx, false, true) 의 uz.c(e_()))
    Item { item: Item, pickup_delay: i32, thrower: Option<String> },
    /// uy: 블록 상태, fall = pk.O fallDistance, hurt = uy.f hurtEntities (모루 aez.a(uy) 가 켬), broken = uy.e (모루가 부서져 사라짐).
    /// ---- onecmd ---- time = uy.a Time, drop = uy.b DropItem, hurt_max = uy.g FallHurtMax(40), hurt_amount = uy.h FallHurtAmount(2),
    /// tile = uy.c TileEntityData
    Falling { state: u16, fall: f32, hurt: bool, broken: bool, time: i32, drop: bool, hurt_max: i32, hurt_amount: f32, tile: Option<crate::nbt::Compound> },
}

pub struct Entity {
    pub eid: i32,
    pub kind: Kind,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub on_ground: bool,
    pub age: i32,
    pub removed: bool,
    /// uz.<init>: y = (float)(Math.random()*360) — 아이템만 무작위, 떨어지는 블록은 0
    pub yaw: f32,
    /// 마지막으로 보낸 위치 (1/32 칸)
    sent: (i32, i32, i32),
    /// ---- onecmd ---- pk.J·K 크기. new uy(adm, x,y,z, alz) 는 0.98×0.98 이지만 NBT 로 만든 uy(adm) (/summon·청크) 는
    /// pk 기본 0.6×1.8 그대로다 (uy(adm) 생성자가 a(0.98F, 0.98F) 를 부르지 않는다)
    pub w: f32,
    pub h: f32,
    /// ---- onecmd ---- pk.m ridingEntity (ride.rs). 탄 동안 이 목록의 틱은 건너뛰고 ride::tick 이 pk.ak 로 돌린다
    pub riding: Option<i32>,
    /// ---- onecmd ---- pk.e(dn) 의 나머지 칸 (UUID·Fire·Air·Invulnerable·PortalCooldown·CustomName·Silent·CommandStats·Dimension) 을 그대로 들고 있다가 저장
    pub base: crate::nbt::Compound,
    /// pk.z pitch
    pub pitch: f32,
    /// pk.i fire (불 남은 틱, 음수 = 불 저항 대기). 아이템만 돌린다 — 떨어지는 블록은 예전대로 base 의 Fire
    pub fire: i32,
    /// uz.e health (새 아이템 5, NBT Health & 255)
    pub health: i32,
    /// pk.W ticksExisted (adm.a(pk, boolean) 가 t_ 앞에서 1 올림, 저장 안 함)
    pub ticks: i32,
    /// pk.Y inWater (uz.W)
    pub in_water: bool,
    /// pk.aa firstUpdate (첫 틱 물 첨벙 소리 없음)
    first_update: bool,
    /// pk.H isInWeb (거미줄 — 다음 moveEntity 가 씀)
    in_web: bool,
    /// pk.O fallDistance (아이템 — 떨어지는 블록은 Kind::Falling.fall)
    pub fall: f32,
    /// 마지막으로 보낸 감시 0 번 플래그 (pk.b(0, i > 0))
    sent_flags: u8,
    /// ---- item-motion ---- 아이템의 정품 lh EntityTrackerEntry (la.a: uz 범위 64·주기 20·속도 보냄)
    trk: crate::track::Track,
    /// ---- item-motion ---- 10 번 감시(아이템) 가 바뀜 (합치기) — 트래커 lh.b() 가 S1C 로 보낸다
    item_dirty: bool,
}

impl Entity {
    /// 새 엔티티 (uz 0.25×0.25, new uy(..., alz) 0.98×0.98)
    pub fn new(eid: i32, kind: Kind, x: f64, y: f64, z: f64, vx: f64, vy: f64, vz: f64) -> Entity {
        let (w, h) = match kind {
            Kind::Item { .. } => (0.25, 0.25),
            Kind::Falling { .. } => (0.98, 0.98),
        };
        Entity {
            eid,
            kind,
            x,
            y,
            z,
            vx,
            vy,
            vz,
            on_ground: false,
            age: 0,
            removed: false,
            yaw: 0.0,
            sent: (0, 0, 0),
            w,
            h,
            riding: None,
            base: crate::nbt::Compound::new(),
            pitch: 0.0,
            fire: 0,
            health: 5,
            ticks: 0,
            in_water: false,
            first_update: true,
            in_web: false,
            fall: 0.0,
            trk: crate::track::Track::default(),
            item_dirty: false,
            sent_flags: 0,
        }
    }
    fn half_width(&self) -> f64 {
        self.w as f64 / 2.0
    }
    fn height(&self) -> f64 {
        self.h as f64
    }
    /// pk.an() getMountedYOffset = 높이 × 0.75 (uy·uz 는 덮어쓰지 않는다)
    pub fn mounted_y(&self) -> f64 {
        self.h as f64 * 0.75
    }
}

/// uy 기본 칸 (new uy(adm, x,y,z, alz) — 모루면 aez.a(uy) 가 hurt 를 켬)
pub fn falling_kind(state: u16) -> Kind {
    Kind::Falling { state, fall: 0.0, hurt: state >> 4 == 145, broken: false, time: 0, drop: true, hurt_max: 40, hurt_amount: 2.0, tile: None }
}

pub(crate) fn next_eid(srv: &mut Server) -> i32 {
    // 플레이어 eid 와 겹치지 않게 큰 수부터
    let base = 1_000_000 + srv.entities.len() as i32;
    let mut e = base + (srv.tick as i32 & 0xFFFF) * 64;
    while srv.entities.iter().any(|x| x.eid == e) || srv.players.iter().any(|p| p.eid == e) {
        e += 1;
    }
    e
}

fn spawn_packets(e: &Entity) -> Vec<Out> {
    let mut v = Vec::new();
    let (ty, data) = match &e.kind {
        Kind::Item { .. } => (2u8, 1i32),
        // S0E 70: 데이터 = id | meta << 12
        Kind::Falling { state, .. } => (70u8, ((state >> 4) as i32) | (((state & 15) as i32) << 12)),
    };
    let mut o = Out::id(0x0E);
    o.varint(e.eid).u8(ty).i32((e.x * 32.0).floor() as i32).i32((e.y * 32.0).floor() as i32).i32((e.z * 32.0).floor() as i32).i8(0).i8(angle(e.yaw)).i32(data);
    if data != 0 {
        o.i16(vel(e.vx)).i16(vel(e.vy)).i16(vel(e.vz));
    }
    v.push(o);
    if let Kind::Item { item, .. } = &e.kind {
        // S1C: 10 번 = 아이템 (종류 5 slot). 타는 중이면 0 번 플래그(종류 0 byte)도 — 정품은 감시 전부를 보낸다(그 밖 칸은 미확인·생략)
        let mut m = Out::id(0x1C);
        m.varint(e.eid);
        if item_flags(e) != 0 {
            m.u8(0).u8(item_flags(e));
        }
        m.u8((5 << 5) | 10).slot(Some(item)).u8(0x7F);
        v.push(m);
    }
    v
}

fn vel(v: f64) -> i16 {
    (v.clamp(-3.9, 3.9) * 8000.0) as i16
}

pub(crate) fn add(srv: &mut Server, mut e: Entity) {
    if matches!(e.kind, Kind::Item { .. }) {
        // 정품 uz 생성자: this.y = (float)(Math.random() * 360.0)
        e.yaw = srv.randf() * 360.0;
    }
    e.sent_flags = item_flags(&e);
    for o in spawn_packets(&e) {
        srv.broadcast(o);
    }
    if matches!(e.kind, Kind::Item { .. }) {
        // ---- item-motion ---- la.a(uz): new lh(e, 64, 20, true) → lh.b(lf): 생성 패킷 뒤 u(속도 보냄)면 hm(S12) 지금 motion
        e.trk = crate::track::Track::start(20, &item_snap(&e));
        let mut v = Out::id(0x12);
        v.varint(e.eid).i16(vel(e.vx)).i16(vel(e.vy)).i16(vel(e.vz));
        srv.broadcast(v);
    }
    srv.entities.push(e);
}

/// ---- item-motion ---- 트래커가 보는 아이템 상태 (pk.s/t/u, y/z, v/w/x, C)
fn item_snap(e: &Entity) -> crate::track::Snap {
    crate::track::Snap { eid: e.eid, pos: (e.x, e.y, e.z), yaw: e.yaw, pitch: e.pitch, vel: (e.vx, e.vy, e.vz), on_ground: e.on_ground }
}

pub fn send_all_to(srv: &Server, i: usize) {
    for e in &srv.entities {
        for o in spawn_packets(e) {
            srv.players[i].conn.send(o);
        }
    }
}

/// afh.a(adm, cj, zx) spawnAsEntity: 칸 안 무작위 자리 (0.25..0.75), 작은 무작위 속도, 줍기 지연 10
pub fn spawn_item(srv: &mut Server, x: f64, y: f64, z: f64, item: Item, scatter: bool) {
    let (ox, oy, oz) = if scatter { (srv.randf() as f64 * 0.5 - 0.25, srv.randf() as f64 * 0.5 - 0.25, srv.randf() as f64 * 0.5 - 0.25) } else { (0.0, 0.0, 0.0) };
    // uz.<init>: 속도 (rand*0.2 - 0.1, 0.2, rand*0.2 - 0.1)
    let vx = srv.randf() as f64 * 0.2 - 0.1;
    let vz = srv.randf() as f64 * 0.2 - 0.1;
    let eid = next_eid(srv);
    add(srv, Entity::new(eid, Kind::Item { item, pickup_delay: 10, thrower: None }, x + ox, y + oy, z + oz, vx, 0.2, vz));
}

/// new uz(adm, x, y, z, zx) 를 그대로 세계에 넣음 (속도 (r·0.2 − 0.1, 0.2, r·0.2 − 0.1), 줍기 지연은 넘긴 값 — 기본 0, uz.p() 면 10)
pub fn spawn_item_delay(srv: &mut Server, x: f64, y: f64, z: f64, item: Item, delay: i32) {
    let vx = srv.randf() as f64 * 0.2 - 0.1;
    let vz = srv.randf() as f64 * 0.2 - 0.1;
    let eid = next_eid(srv);
    add(srv, Entity::new(eid, Kind::Item { item, pickup_delay: delay, thrower: None }, x, y, z, vx, 0.2, vz));
}

/// uz(adm, x, y, z, zx) 로 만든 뒤 속도를 직접 넣는 자리 (낚시 ur.l). 줍기 지연 10
pub fn spawn_item_motion(srv: &mut Server, x: f64, y: f64, z: f64, item: Item, vx: f64, vy: f64, vz: f64) {
    let eid = next_eid(srv);
    add(srv, Entity::new(eid, Kind::Item { item, pickup_delay: 10, thrower: None }, x, y, z, vx, vy, vz));
}

/// ---- blk1165 ---- spawn_item_motion 에 줍기 지연을 넘김 (1.16 aoq Containers.dropItemStack: new bcv 그대로 → 0)
pub fn spawn_item_motion_delay(srv: &mut Server, x: f64, y: f64, z: f64, item: Item, vx: f64, vy: f64, vz: f64, delay: i32) {
    let eid = next_eid(srv);
    add(srv, Entity::new(eid, Kind::Item { item, pickup_delay: delay, thrower: None }, x, y, z, vx, vy, vz));
}

/// wn.a(zx, boolean dropAround, boolean traceItem) dropItem: 눈 높이 - 0.3 에서 바라보는 쪽으로, 줍기 지연 40
pub fn drop_from_player(srv: &mut Server, i: usize, item: Item, toward_look: bool) {
    drop_from_player_delay(srv, i, item, toward_look, 40);
}

/// wn.a(boolean) dropOneItem → wn.a(zx, false, true): 던진 사람 이름을 남긴다 (uz.c(e_()))
pub fn drop_thrown(srv: &mut Server, i: usize, item: Item) {
    let name = srv.players[i].name.clone();
    let eid = drop_from_player_delay(srv, i, item, true, 40);
    if let Some(e) = srv.entities.iter_mut().find(|e| e.eid == eid) {
        if let Kind::Item { thrower, .. } = &mut e.kind {
            *thrower = Some(name);
        }
    }
}

/// 같은 것, 줍기 지연을 고른다 (/give 의 남은 몫은 정품 aj 가 q() 로 0)
pub fn drop_from_player_delay(srv: &mut Server, i: usize, item: Item, toward_look: bool, delay: i32) -> i32 {
    let p = &srv.players[i];
    let (x, y, z) = (p.x, p.y + 1.62 - 0.3, p.z);
    let (yaw, pitch) = ((p.yaw as f64).to_radians(), (p.pitch as f64).to_radians());
    let (vx, vy, vz) = if toward_look || !p.dead {
        let f = 0.3;
        let r = srv.randf() as f64 * std::f64::consts::TAU;
        let s = 0.02 * srv.randf() as f64;
        (-yaw.sin() * pitch.cos() * f + r.cos() * s, -pitch.sin() * f + 0.1 + (srv.randf() - srv.randf()) as f64 * 0.1, yaw.cos() * pitch.cos() * f + r.sin() * s)
    } else {
        // 죽어서 흩뿌림 (dropAround): 무작위 방향 0..0.5
        let f = srv.randf() as f64 * 0.5;
        let a = srv.randf() as f64 * std::f64::consts::TAU;
        (-a.sin() * f, 0.2, a.cos() * f)
    };
    let eid = next_eid(srv);
    add(srv, Entity::new(eid, Kind::Item { item, pickup_delay: delay, thrower: None }, x, y, z, vx, vy, vz));
    eid
}

pub fn spawn_falling(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    let eid = next_eid(srv);
    // aez.a(uy) onStartFalling: 모루면 uy.a(true) 엔티티 다치게 함 (falling_kind)
    add(srv, Entity::new(eid, falling_kind(state), x as f64 + 0.5, y as f64, z as f64 + 0.5, 0.0, 0.0, 0.0));
}

/// 감시 0 번 플래그 바이트: bit0 = 불 (pk.b(0, i > 0)). 아이템은 웅크림·달리기·투명 등이 없다
fn item_flags(e: &Entity) -> u8 {
    (matches!(e.kind, Kind::Item { .. }) && e.fire > 0) as u8
}

/// 아이템 피해 원인 (uz.a(ow, float) 에 들어오는 ow)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ItemDamage {
    /// ow.a inFire (pk.d 끝 isFlammableWithin → uz.f(1))
    InFire,
    /// ow.c onFire (pk.K 불 틱)
    OnFire,
    /// ow.d lava (pk.M setOnFireFromLava)
    Lava,
    /// ow.h cactus (afo.a(adm, cj, alz, pk))
    Cactus,
    /// ow.c() isExplosion 이 참인 원인 (폭발) — 아직 isrv 폭발이 아이템을 때리지 않는다 (미확인/다음)
    Explosion,
}

/// uz.a(ow, float) attackEntityFrom: pk.b(ow) 무적(Invulnerable 이고 outOfWorld·창작 플레이어가 아님 — 여기 원인은 다 해당)이면 무시,
/// 네더의 별(zy.bZ 399)은 폭발에 면역, 아니면 ac() 뒤 e = (int)(e − 피해), 0 이하면 J()
pub fn item_attack(e: &mut Entity, src: ItemDamage, amount: f32) -> bool {
    let Kind::Item { item, .. } = &e.kind else { return false };
    if e.base.boolean("Invulnerable") {
        return false;
    }
    if src == ItemDamage::Explosion && item.id == 399 {
        return false;
    }
    // ac() setBeenAttacked: pk.G velocityChanged — isrv 는 움직일 때마다 S12 를 보내므로 따로 표시하지 않음
    e.health = (e.health as f32 - amount) as i32;
    if e.health <= 0 {
        e.removed = true;
    }
    false
}

/// pk.e(int) setFire: 초 × 20, acr.a(pk, int) 화염 보호 (아이템은 장비 없음 → 그대로), 더 길 때만
fn item_set_fire(e: &mut Entity, secs: i32) {
    let t = secs * 20;
    if e.fire < t {
        e.fire = t;
    }
}

/// pk.a(String, float, float) playSound: R() (Silent) 이 아니면 adm.a(pk, …)
fn item_sound(srv: &Server, e: &Entity, name: &str, vol: f32, pitch: f32) {
    if !e.base.boolean("Silent") {
        crate::mob::sound(srv, name, e.x, e.y, e.z, vol, pitch);
    }
}

fn item_bb(e: &Entity) -> crate::mob::phys::Aabb {
    let hw = e.half_width();
    crate::mob::phys::Aabb::new(e.x - hw, e.y, e.z - hw, e.x + hw, e.y + e.height(), e.z + hw)
}

/// uz.W() handleWaterMovement 덮어쓰기: adm.a(aR(), arm.h, this) (상자를 줄이지 않음 — pk.W 와 다름) 로 물 흐름 밀기,
/// 처음 들어가면(첫 틱 아님) X() 첨벙 소리. pk.W 와 달리 불(i)·낙하 거리를 건드리지 않는다
fn item_water(srv: &mut Server, e: &mut Entity) -> bool {
    let bb = item_bb(e);
    let (found, push) = crate::mob::phys::material_push(&srv.world, &bb, crate::mob::blocks::MAT_WATER, true);
    if let Some(v) = push {
        // pk.aL() isPushedByWater = true
        e.vx += v.x * 0.014;
        e.vy += v.y * 0.014;
        e.vz += v.z * 0.014;
    }
    if found {
        if !e.in_water && !e.first_update {
            // pk.X(): 소리 크기 = sqrt(v²×0.2 + w² + x²×0.2) × 0.2 (최대 1), 입자(cy.e·cy.f)는 클라 몫
            let mut vol = ((e.vx * e.vx * 0.2f32 as f64 + e.vy * e.vy + e.vz * e.vz * 0.2f32 as f64) as f32).sqrt() * 0.2;
            if vol > 1.0 {
                vol = 1.0;
            }
            let pitch = 1.0 + (srv.randf() - srv.randf()) * 0.4;
            item_sound(srv, e, "game.neutral.swim.splash", vol, pitch);
        }
        e.in_water = true;
    } else {
        e.in_water = false;
    }
    e.in_water
}

/// adm.u(cj) isBlockFullCube: 블록 충돌 상자의 평균 변 길이 ≥ 1 (충돌 상자 여러 개는 감싸는 상자로 — 울타리 등 모양 블록은 미확인)
/// ---- item-motion ---- 계단(aju)은 addCollisionBoxesToList 끝에 경계를 전체로 되돌려 참이 맞다. 엔더 차원문 틀(120)은 끝 경계 키 0.8125 라 거짓
fn full_cube(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    if srv.world.get(x, y, z) >> 4 == 120 {
        return false;
    }
    let mut out = Vec::new();
    let mask = crate::mob::phys::Aabb::new(x as f64 - 1.0, y as f64 - 1.0, z as f64 - 1.0, x as f64 + 2.0, y as f64 + 2.0, z as f64 + 2.0);
    crate::mob::blocks::add_boxes(&srv.world, crate::mob::blocks::table(), x, y, z, &mask, &mut out);
    let Some(f) = out.first().copied() else { return false };
    let u = out.iter().fold(f, |a, b| crate::mob::phys::Aabb::new(a.min.x.min(b.min.x), a.min.y.min(b.min.y), a.min.z.min(b.min.z), a.max.x.max(b.max.x), a.max.y.max(b.max.y), a.max.z.max(b.max.z)));
    ((u.max.x - u.min.x) + (u.max.y - u.min.y) + (u.max.z - u.min.z)) / 3.0 >= 1.0
}

/// pk.j(double, double, double) pushOutOfBlocks — uz.t_ 가 (s, 상자 가운데 y, u) 로 부르고 결과를 T (noClip) 에 넣는다
fn push_out_of_blocks(srv: &mut Server, e: &mut Entity, x: f64, y: f64, z: f64) -> bool {
    use crate::mob::blocks::floor;
    let (bx, by, bz) = (floor(x), floor(y), floor(z));
    let (fx, fy, fz) = (x - bx as f64, y - by as f64, z - bz as f64);
    let mut boxes = Vec::new();
    // adm.a(aug) getCollidingBoundingBoxes (블록만)
    crate::mob::blocks::colliding_boxes(&srv.world, &item_bb(e), &mut boxes);
    if boxes.is_empty() && !full_cube(srv, bx, by, bz) {
        return false;
    }
    let mut dir = 3;
    let mut best = 9999.0;
    if !full_cube(srv, bx - 1, by, bz) && fx < best {
        best = fx;
        dir = 0;
    }
    if !full_cube(srv, bx + 1, by, bz) && 1.0 - fx < best {
        best = 1.0 - fx;
        dir = 1;
    }
    if !full_cube(srv, bx, by + 1, bz) && 1.0 - fy < best {
        best = 1.0 - fy;
        dir = 3;
    }
    if !full_cube(srv, bx, by, bz - 1) && fz < best {
        best = fz;
        dir = 4;
    }
    if !full_cube(srv, bx, by, bz + 1) && 1.0 - fz < best {
        dir = 5;
    }
    let f = (srv.randf() * 0.2 + 0.1) as f64;
    match dir {
        0 => e.vx = -f,
        1 => e.vx = f,
        3 => e.vy = f,
        4 => e.vz = -f,
        5 => e.vz = f,
        _ => {}
    }
    true
}

/// ---- blk1165 ---- 1.16.5 bcv.tick: noPhysics = !level.noCollision(this) → aqa.l(x, 상자 가운데 y, z) moveTowardsClosestSpace.
/// 1.8 pushOutOfBlocks 와 다른 점: 방향 차례 북·남·서·동·위 (아래 없음), 옆 칸 검사는 ceh.r isCollisionShapeFullBlock
/// (충돌 모양이 꽉 찬 한 칸), 고른 축만 ±(r·0.2+0.1) 로 바꾸고 나머지 두 축은 지금 속도 × 0.75.
/// 퇴비통(속 빈 충돌 모양)에서 뼛가루가 밀려 나가는 쪽이 정품과 달랐다 (int1 I)
fn push_out16(srv: &mut Server, e: &mut Entity, x: f64, y: f64, z: f64) -> bool {
    use crate::mob::blocks::floor;
    let mut boxes = Vec::new();
    crate::mob::blocks::colliding_boxes(&srv.world, &item_bb(e), &mut boxes);
    if boxes.is_empty() {
        return false;
    }
    let (bx, by, bz) = (floor(x), floor(y), floor(z));
    let (fx, fy, fz) = (x - bx as f64, y - by as f64, z - bz as f64);
    let full = |srv: &Server, x: i32, y: i32, z: i32| {
        let mut out = Vec::new();
        let mask = crate::mob::phys::Aabb::new(x as f64 - 1.0, y as f64 - 1.0, z as f64 - 1.0, x as f64 + 2.0, y as f64 + 2.0, z as f64 + 2.0);
        crate::mob::blocks::add_boxes(&srv.world, crate::mob::blocks::table(), x, y, z, &mask, &mut out);
        let (x, y, z) = (x as f64, y as f64, z as f64);
        out.iter().any(|b| b.min.x <= x && b.min.y <= y && b.min.z <= z && b.max.x >= x + 1.0 && b.max.y >= y + 1.0 && b.max.z >= z + 1.0)
    };
    // (dx, dy, dz, 거리) — gc.c 북 · gc.d 남 · gc.e 서 · gc.f 동 · gc.b 위
    let dirs = [(0, 0, -1, fz), (0, 0, 1, 1.0 - fz), (-1, 0, 0, fx), (1, 0, 0, 1.0 - fx), (0, 1, 0, 1.0 - fy)];
    let mut pick = (0, 1, 0);
    let mut best = f64::MAX;
    for (dx, dy, dz, d) in dirs {
        if !full(srv, bx + dx, by + dy, bz + dz) && d < best {
            best = d;
            pick = (dx, dy, dz);
        }
    }
    let f = (srv.randf() * 0.2 + 0.1) as f64;
    let (ox, oy, oz) = (e.vx * 0.75, e.vy * 0.75, e.vz * 0.75);
    match pick {
        (dx, 0, 0) if dx != 0 => (e.vx, e.vy, e.vz) = (dx as f64 * f, oy, oz),
        (0, dy, 0) if dy != 0 => (e.vx, e.vy, e.vz) = (ox, dy as f64 * f, oz),
        (_, _, dz) => (e.vx, e.vy, e.vz) = (ox, oy, dz as f64 * f),
    }
    true
}

/// pk.U() isWet: 물 속이거나 발·머리(t + K) 칸에 비 (adm.C canLightningStrike)
fn item_wet(srv: &Server, e: &Entity) -> bool {
    if e.in_water {
        return true;
    }
    let (x, z) = (e.x.floor() as i32, e.z.floor() as i32);
    crate::randtick::can_rain_at(srv, x, e.y.floor() as i32, z) || crate::randtick::can_rain_at(srv, x, (e.y + e.h as f64).floor() as i32, z)
}

/// pk.d(double, double, double) moveEntity — T (noClip) 면 상자만 옮기고 끝 (충돌·밟기·불 검사 없음),
/// 아니면 mob::phys 정품 이식(오르기 0, pr 물 확인 없음) → pk.Q 의 선인장·가마솥 → 끝의 불·물 검사
fn item_move(srv: &mut Server, e: &mut Entity, noclip: bool) {
    use crate::mob::blocks::floor;
    let (mx, my, mz) = (e.vx, e.vy, e.vz);
    if noclip {
        // a(aR().c(v, w, x)) + m(): 상자 가운데로 위치
        e.x += mx;
        e.y += my;
        e.z += mz;
        return;
    }
    let mut b = crate::mob::phys::Body::new(e.x, e.y, e.z, e.w, e.h);
    b.step_height = 0.0;
    b.living = false;
    b.on_ground = e.on_ground;
    b.in_web = e.in_web;
    b.in_water = e.in_water;
    b.fall_distance = e.fall;
    b.vel = crate::mob::phys::DVec3::new(mx, my, mz);
    b.move_entity(&srv.world, mx, my, mz);
    e.x = b.pos.x;
    e.y = b.pos.y;
    e.z = b.pos.z;
    e.vx = b.vel.x;
    e.vy = b.vel.y;
    e.vz = b.vel.z;
    e.on_ground = b.on_ground;
    e.in_web = b.in_web;
    e.fall = b.fall_distance;
    // pk.Q doBlockCollisions 의 나머지: 선인장(afo) 1 피해, 가마솥(afr) 은 타는 엔티티가 물 높이 아래면 끄고 한 칸 줄임
    // (소울샌드·거미줄은 move_entity 안). 감압판·철사 등 다른 블록은 각 모듈이 엔티티 목록을 훑는다
    let (x0, y0, z0) = (floor(b.bb.min.x + 0.001), floor(b.bb.min.y + 0.001), floor(b.bb.min.z + 0.001));
    let (x1, y1, z1) = (floor(b.bb.max.x - 0.001), floor(b.bb.max.y - 0.001), floor(b.bb.max.z - 0.001));
    if y1 >= 0 && y0 < 256 {
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    let raw = srv.world.get(x, y, z);
                    match raw >> 4 {
                        81 => {
                            item_attack(e, ItemDamage::Cactus, 1.0);
                        }
                        118 => {
                            let lvl = (raw & 3) as i32;
                            let top = y as f32 + (6.0 + 3.0 * lvl as f32) / 16.0;
                            if e.fire > 0 && lvl > 0 && b.bb.min.y <= top as f64 {
                                e.fire = 0;
                                crate::clickable::set_cauldron(srv, x, y, z, lvl - 1);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    // 끝: U() 젖음 → isFlammableWithin(상자 0.001 줄임) 이면 f(1) (uz.f → a(ow.a, 1)), 젖지 않았으면 i++ 하고 0 이 되면 e(8).
    // 아니면 i ≤ 0 일 때 i = −X (X fireResistance = 1). 젖었고 타면 random.fizz 0.7 · 1.6 ± 0.4, i = −X
    let wet = item_wet(srv, e);
    if crate::player_env::flammable_within(srv, &b.bb.shrink(0.001, 0.001, 0.001)) {
        item_attack(e, ItemDamage::InFire, 1.0);
        if !wet {
            e.fire += 1;
            if e.fire == 0 {
                item_set_fire(e, 8);
            }
        }
    } else if e.fire <= 0 {
        e.fire = -1;
    }
    if wet && e.fire > 0 {
        let pitch = 1.6 + (srv.randf() - srv.randf()) * 0.4;
        item_sound(srv, e, "random.fizz", 0.7, pitch);
        e.fire = -1;
    }
}

/// uz.t_() (정품 그대로의 순서): pk.K onEntityUpdate → 줍기 지연 → 중력 0.04F → pushOutOfBlocks → moveEntity →
/// (블록 칸이 바뀌었거나 W % 25 == 0) 용암 칸이면 튀어오름 + random.fizz → 마찰 → Age → W() → 6000 이면 J()
fn item_tick(srv: &mut Server, e: &mut Entity) {
    // ── pk.K ── (탄 것 정리·포털은 ride.rs·portal.rs, Y() 달리기 입자는 아이템에 없음)
    item_water(srv, e);
    // ab (isImmuneToFire) = false
    if e.fire > 0 {
        if e.fire % 20 == 0 {
            item_attack(e, ItemDamage::OnFire, 1.0);
        }
        e.fire -= 1;
    }
    // ab() isInLava: 상자를 (−0.1, −0.4, −0.1) 만큼 키움 (뒤집혀 정렬된 상자) → M() setOnFireFromLava
    let probe = crate::mob::phys::Body::new(e.x, e.y, e.z, e.w, e.h);
    if probe.in_lava(&srv.world) {
        item_attack(e, ItemDamage::Lava, 4.0);
        item_set_fire(e, 15);
        e.fall *= 0.5;
    }
    if e.y < -64.0 {
        // O() → J()
        e.removed = true;
    }
    // b(0, i > 0): 보내기는 tick_entities 끝 (sent_flags)
    e.first_update = false;
    // ── uz.t_ 나머지 ──
    if let Kind::Item { pickup_delay, .. } = &mut e.kind {
        if *pickup_delay > 0 && *pickup_delay != 32767 {
            *pickup_delay -= 1;
        }
    }
    let (px, py, pz) = (e.x, e.y, e.z);
    e.vy -= 0.04f32 as f64;
    let (cx, cy, cz) = (e.x, (e.y + (e.y + e.height())) / 2.0, e.z);
    let noclip = if crate::flat::on() { push_out16(srv, e, cx, cy, cz) } else { push_out_of_blocks(srv, e, cx, cy, cz) };
    item_move(srv, e, noclip);
    let moved = px as i32 != e.x as i32 || py as i32 != e.y as i32 || pz as i32 != e.z as i32;
    if moved || e.ticks % 25 == 0 {
        if matches!(srv.world.get(e.x.floor() as i32, e.y.floor() as i32, e.z.floor() as i32) >> 4, 10 | 11) {
            e.vy = 0.2f32 as f64;
            e.vx = ((srv.randf() - srv.randf()) * 0.2) as f64;
            e.vz = ((srv.randf() - srv.randf()) * 0.2) as f64;
            let pitch = 2.0 + srv.randf() * 0.4;
            item_sound(srv, e, "random.fizz", 0.4, pitch);
        }
        // w() searchForOtherItemsNearby 는 tick_entities 의 2 틱 합치기가 대신한다 (정품 조건과 다름 — 미확인/다음)
    }
    let mut f = 0.98f32;
    if e.on_ground {
        let below = srv.world.get(e.x.floor() as i32, e.y.floor() as i32 - 1, e.z.floor() as i32) >> 4;
        f = slipperiness(below) * 0.98;
    }
    e.vx *= f as f64;
    e.vy *= 0.98f32 as f64;
    e.vz *= f as f64;
    if e.on_ground {
        e.vy *= -0.5;
    }
    if e.age != -32768 {
        e.age += 1;
    }
    item_water(srv, e);
    if e.age >= 6000 {
        e.removed = true;
    }
}

/// 엔티티 하나의 t_() (uz.t_ / uy.t_). 탄 채로 도는 pk.ak 도 이것을 부른다 (ride.rs)
pub(crate) fn tick_one(srv: &mut Server, e: &mut Entity) {
    if e.removed {
        return;
    }
    e.ticks += 1;
    match &e.kind {
        Kind::Item { .. } => item_tick(srv, e),
        Kind::Falling { .. } => {
            e.age += 1;
            falling_tick(srv, e);
            if e.y < -64.0 {
                e.removed = true;
            }
        }
    }
}

/// ---- onecmd ---- uy.t_() 그대로: 공기면 J(), Time 0 이면 그 칸이 같은 블록일 때 공기로(아니면 J()), 중력 0.04 → pk.d moveEntity → ×0.98,
/// 땅이면 ×0.7·×−0.5, 움직이는 블록(36)이 아니면 J() 하고 (부서진 모루가 아니면) adm.a(블록, 칸, true, UP) canBlockBePlaced
/// && !agr.e(아래) canFallInto && 놓기 → 떨어지는 블록(agr)이면 a_ onEndFalling, TileEntityData 가 있고 타일 블록이면 x·y·z 뺀 키를 덮어 읽음.
/// 못 놓으면 DropItem && doEntityDrops 일 때 아이템. 공중이면 Time > 100 이고 y < 1 또는 > 256, 또는 Time > 600 이면 아이템 + J()
fn falling_tick(srv: &mut Server, e: &mut Entity) {
    let Kind::Falling { state, time, .. } = &mut e.kind else { return };
    let st = *state;
    let id = st >> 4;
    if id == 0 {
        e.removed = true;
        return;
    }
    let t0 = *time;
    *time += 1;
    if t0 == 0 {
        let (bx, by, bz) = (e.x.floor() as i32, e.y.floor() as i32, e.z.floor() as i32);
        if srv.world.get(bx, by, bz) >> 4 == id {
            crate::tick::set_block(srv, bx, by, bz, 0);
        } else {
            e.removed = true;
            return;
        }
    }
    e.vy -= 0.04;
    // pk.d(v, w, x) moveEntity — 블록 상자와 축별 충돌 (mob::phys 의 정품 이식), 오르기 높이 0
    let mut b = crate::mob::phys::Body::new(e.x, e.y, e.z, e.w, e.h);
    b.step_height = 0.0;
    b.on_ground = e.on_ground;
    b.vel = crate::mob::phys::DVec3::new(e.vx, e.vy, e.vz);
    if let Kind::Falling { fall, .. } = &e.kind {
        b.fall_distance = *fall;
    }
    let (mx, my, mz) = (e.vx, e.vy, e.vz);
    b.move_entity(&srv.world, mx, my, mz);
    e.x = b.pos.x;
    e.y = b.pos.y;
    e.z = b.pos.z;
    e.vx = b.vel.x;
    e.vy = b.vel.y;
    e.vz = b.vel.z;
    e.on_ground = b.on_ground;
    let landed = b.landed;
    if let Kind::Falling { fall, .. } = &mut e.kind {
        *fall = b.fall_distance;
    }
    // pk.a(double, boolean, afh, cj) updateFallState → uy.e(float, float) fall: 모루는 겹친 엔티티를 다치게 한다
    if landed > 0.0 {
        falling_hurt(srv, e, landed);
    }
    e.vx *= 0.98f32 as f64;
    e.vy *= 0.98f32 as f64;
    e.vz *= 0.98f32 as f64;
    let (bx, by, bz) = (e.x.floor() as i32, e.y.floor() as i32, e.z.floor() as i32);
    let Kind::Falling { state: st, broken, time, drop, .. } = e.kind else { unreachable!() };
    let id = st >> 4;
    // ---- isrv12 ---- 1.12 uy.B_: 콘크리트 가루(aox.dS)는 들어간 칸이 물(bcz.h)이면 땅이 아니어도 내려앉는다 (flag1).
    // 빠를 때(속도² > 1)의 지난 자리→지금 자리 광선 물 찾기는 미구현 (미확인)
    let powder_wet = id == b12::CONCRETE_POWDER && matches!(srv.world.get(bx, by, bz) >> 4, 8 | 9);
    if e.on_ground || powder_wet {
        e.vx *= 0.7f32 as f64;
        e.vz *= 0.7f32 as f64;
        e.vy *= -0.5;
        if srv.world.get(bx, by, bz) >> 4 != 36 {
            e.removed = true;
            if !broken {
                let here = srv.world.get(bx, by, bz);
                if can_land(srv, id, here, bx, by, bz) && (powder_wet || !crate::tick::falls_through(srv.world.get(bx, by - 1, bz))) && srv.world.get(bx, by, bz) != st {
                    crate::tick::set_block(srv, bx, by, bz, st);
                    // ---- isrv12 ---- apq.a(amu, et, awt, awt) onEndFalling: 내려앉은 칸이 액체였으면 콘크리트로
                    if id == b12::CONCRETE_POWDER && matches!(here >> 4, 8 | 9 | 10 | 11) {
                        crate::tick::set_block(srv, bx, by, bz, (251 << 4) | (st & 15));
                    }
                    if id == 145 {
                        // aez.a_(adm, cj) onEndFalling: adm.b(1022) (모루 소리, lb 64 칸)
                        aux_sfx(srv, 1022, bx, by, bz);
                    }
                    let tile = if let Kind::Falling { tile, .. } = &e.kind { tile.clone() } else { None };
                    if let (Some(t), true) = (tile, crate::tile::has_tile_block(id)) {
                        if crate::tile::get_nbt(srv, bx, by, bz).is_some() {
                            // uy.t_: 지금 타일을 b(dn) 로 쓰고 x·y·z 를 뺀 키를 덮은 뒤 a(dn) 로 다시 읽음, p_() markDirty
                            let mut c = t.clone();
                            c.remove("x");
                            c.remove("y");
                            c.remove("z");
                            crate::tile::read_tag_into(srv, bx, by, bz, &c);
                            crate::tile::send_update(srv, bx, by, bz);
                        }
                    }
                } else if drop && srv.level.rule_bool("doEntityDrops") {
                    drop_block_item(srv, e, st);
                }
            }
        }
    } else if (time > 100 && (by < 1 || by > 256)) || time > 600 {
        if drop && srv.level.rule_bool("doEntityDrops") {
            drop_block_item(srv, e, st);
        }
        e.removed = true;
    }
}

/// pk.a(zx, 0.0F) entityDropItem: new uz(x, y + 0, z) + uz.p() 기본 줍기 지연 10. 아이템 = afh.a(alz) damageDropped
/// (모루는 금 단계 meta >> 2, 모래·양털 등은 종류 meta, 그 밖은 0 — block_drop_meta)
fn drop_block_item(srv: &mut Server, e: &Entity, st: u16) {
    let id = st >> 4;
    let item = id as i16; // zx(afh, 1, meta) → afh 의 ItemBlock (id 같음)
    let meta = block_drop_meta(st);
    spawn_item_delay(srv, e.x, e.y, e.z, Item::new(item, 1, meta), 10);
}

/// afh.a(alz) damageDropped 가운데 떨어지는 블록이 될 만한 것 (미확인: 표에 없는 블록은 0)
fn block_drop_meta(st: u16) -> i16 {
    let (id, m) = (st >> 4, st & 15);
    (match id {
        145 => m >> 2,
        12 | 35 | 95 | 159 | 171 | 160 | 5 | 1 | 3 | 24 | 179 | 97 | 98 | 168 | 155 => m,
        _ => 0,
    }) as i16
}

/// adm.a(afh, cj, true, cq.b, null, null) canBlockBePlaced (충돌 상자 검사 안 함): 지금 칸이 회로(circuits) 재질이고 모루면 참,
/// 아니면 지금 칸 재질이 바꿀 수 있고 afh.a(adm, cj, cq, zx) → canPlaceBlockOnSide → canPlaceBlockAt.
/// canPlaceBlockAt 은 레일(afe·agc·aih: 아래 adm.a(adq, cj) 단단한 윗면)만 옮겼다 — 그 밖 블록의 받침 조건은 미확인(기본 = 바꿀 수 있는 칸)
fn can_land(srv: &Server, id: u16, here: u16, x: i32, y: i32, z: i32) -> bool {
    let h = here >> 4;
    // arm.q circuits 재질 블록 (레일·가루·횃불·버튼·레버·반복기·비교기·철사 고리·철사·화분·머리) — 목록은 정품 재질 대조 미확인
    if id == 145 && matches!(h, 27 | 28 | 66 | 157 | 55 | 50 | 75 | 76 | 69 | 77 | 143 | 93 | 94 | 149 | 150 | 131 | 132 | 140 | 144) {
        return true;
    }
    if !block::replaceable(h) {
        return false;
    }
    match id {
        27 | 28 | 66 | 157 => crate::randtick::solid_top(srv, x, y - 1, z),
        _ => true,
    }
}

pub fn tick_entities(srv: &mut Server) {
    let mut list = std::mem::take(&mut srv.entities);
    for k in 0..list.len() {
        // ---- onecmd ---- adm.i updateEntities: 탄 엔티티는 탈것이 살아 있고 탈것의 탄 쪽이 자기면 건너뛴다 (탈것 다음에 ride::tick 이 pk.ak 로).
        // 탈것이 죽었으면 m = null 로 끊고 이번 틱에 보통으로 돈다
        if let Some(v) = list[k].riding {
            let here = list.iter().any(|o| o.eid == v && !o.removed);
            if here || crate::ride::alive_elsewhere(srv, v) {
                continue;
            }
            list[k].riding = None;
            if crate::ride::vehicle_died_now(v) {
                continue;
            }
        }
        tick_one(srv, &mut list[k]);
        if list[k].removed {
            crate::ride::note_died(list[k].eid);
        }
    }
    // 줍기는 아래에서
    // 줍기 (uz.d(wn) onCollideWithPlayer): 플레이어 상자 + (1, 0.5, 1) 와 겹치면
    for e in list.iter_mut() {
        if e.removed {
            continue;
        }
        let Kind::Item { item, pickup_delay, thrower } = &mut e.kind else { continue };
        if *pickup_delay > 0 {
            continue;
        }
        for i in 0..srv.players.len() {
            let p = &srv.players[i];
            if p.dead || p.spectator() || !p.joined {
                continue;
            }
            let q = p.bb().grow(1.0, 0.5, 1.0);
            let near = e.x + 0.125 > q.min.x && e.x - 0.125 < q.max.x && e.y + 0.25 > q.min.y && e.y < q.max.y && e.z + 0.125 > q.min.z && e.z - 0.125 < q.max.z;
            if !near {
                continue;
            }
            // ---- mods v6 서버 ---- ITEM_PICKUP PRE: 막으면 이 플레이어는 안 줍는다 (아이템은 땅에 그대로 — 인벤토리가 찬 것과 같은 길)
            if crate::v5::event::wants(srv, crate::v5::event::kind::ITEM_PICKUP, crate::v5::event::PRE) {
                let ev = crate::v5::event::Event::pre(crate::v5::event::kind::ITEM_PICKUP, vec![srv.players[i].eid as f64, e.eid as f64, item.id as f64, item.count as f64, item.damage as f64]);
                if crate::v5::event::pre(srv, ev).0 {
                    continue;
                }
            }
            let before = item.count;
            let left = srv.players[i].inv.add(item.clone());
            let taken = before - left.as_ref().map(|l| l.count).unwrap_or(0);
            if taken > 0 {
                // uz.d: 줍기 업적, 다이아몬드를 다른 사람이 던졌으면 던진 사람이 diamondsToYou (adm.a(String) 이름으로 찾기)
                crate::achievement::on_pickup(srv, i, item.id);
                if item.id == 264 {
                    if let Some(t) = thrower.as_deref().and_then(|n| srv.players.iter().position(|p| p.name == n)) {
                        if t != i {
                            crate::achievement::trigger(srv, t, "diamondsToYou");
                        }
                    }
                }
                let mut c = Out::id(0x0D);
                c.varint(e.eid).varint(srv.players[i].eid);
                srv.broadcast(c);
                srv.send_inventory(i);
            }
            match left {
                None => {
                    e.removed = true;
                    break;
                }
                Some(l) => *item = l,
            }
        }
    }
    // 같은 아이템 합치기 (uz.w() searchForOtherItemsNearby: 0.5 칸 안)
    if srv.tick % 2 == 0 {
        let n = list.len();
        for a in 0..n {
            for b in a + 1..n {
                if list[a].removed || list[b].removed {
                    continue;
                }
                let close = (list[a].x - list[b].x).abs() < 0.5 && (list[a].y - list[b].y).abs() < 0.0 + 0.5 && (list[a].z - list[b].z).abs() < 0.5;
                if !close {
                    continue;
                }
                let (Kind::Item { item: ia, .. }, Kind::Item { item: ib, .. }) = (&list[a].kind, &list[b].kind) else { continue };
                if !ia.stacks_with(ib) || ia.count as i32 + ib.count as i32 > ia.max_stack() {
                    continue;
                }
                let add = ib.count;
                if let Kind::Item { item, .. } = &mut list[a].kind {
                    item.count += add;
                }
                list[b].removed = true;
                // ---- item-motion ---- 감시 10 번이 바뀜 → 트래커(lh.a)가 이번 틱에 돌며 S1C 로 보냄
                list[a].item_dirty = true;
            }
        }
    }
    // 보내기: 움직였으면 S18 (+속도)
    let mut gone = Vec::new();
    for e in list.iter_mut() {
        if e.removed {
            gone.push(e.eid);
            continue;
        }
        // ---- item-motion ---- 아이템: 정품 lh.a — 20 틱마다(또는 감시 값이 바뀐 틱) 상대 이동/텔레포트 + 속도 차가 크면 S12
        if matches!(e.kind, Kind::Item { .. }) {
            let fl = item_flags(e);
            let mut meta = None;
            if fl != e.sent_flags || e.item_dirty {
                let mut m = Out::id(0x1C);
                m.varint(e.eid);
                if fl != e.sent_flags {
                    m.u8(0).u8(fl);
                }
                if e.item_dirty {
                    if let Kind::Item { item, .. } = &e.kind {
                        m.u8((5 << 5) | 10).slot(Some(item));
                    }
                }
                m.u8(0x7F);
                e.sent_flags = fl;
                e.item_dirty = false;
                meta = Some(m);
            }
            let snap = item_snap(e);
            let mut trk = std::mem::take(&mut e.trk);
            trk.tick(srv, &snap, false, meta, false);
            e.trk = trk;
            continue;
        }
        // pk.K 의 b(0, i > 0): 감시 값이 바뀌면 트래커(la)가 S1C 로 보낸다
        let fl = item_flags(e);
        if fl != e.sent_flags {
            e.sent_flags = fl;
            let mut m = Out::id(0x1C);
            m.varint(e.eid).u8(0).u8(fl).u8(0x7F);
            srv.broadcast(m);
        }
        let pos = ((e.x * 32.0).floor() as i32, (e.y * 32.0).floor() as i32, (e.z * 32.0).floor() as i32);
        if pos != e.sent && (e.ticks % 2 == 0 || matches!(e.kind, Kind::Falling { .. })) {
            e.sent = pos;
            let mut t = Out::id(0x18);
            t.varint(e.eid).i32(pos.0).i32(pos.1).i32(pos.2).i8(angle(e.yaw)).i8(0).bool(e.on_ground);
            srv.broadcast(t);
            let mut v = Out::id(0x12);
            v.varint(e.eid).i16(vel(e.vx)).i16(vel(e.vy)).i16(vel(e.vz));
            srv.broadcast(v);
        }
    }
    list.retain(|e| !e.removed);
    let later = std::mem::take(&mut srv.entities);
    list.extend(later);
    srv.entities = list;
    if !gone.is_empty() {
        let mut d = Out::id(0x13);
        d.varint(gone.len() as i32);
        for g in gone {
            d.varint(g);
        }
        srv.broadcast(d);
    }
}

/// adm.b(int, cj, int) playAuxSFX → lb: 64 칸 안 모두에게 S28
fn aux_sfx(srv: &Server, id: i32, x: i32, y: i32, z: i32) {
    let mut o = Out::id(0x28);
    o.i32(id).pos(x, y, z).i32(0).bool(false);
    let (cx, cy, cz) = (x as f64, y as f64, z as f64);
    for p in &srv.players {
        if p.joined && (p.x - cx).powi(2) + (p.y - cy).powi(2) + (p.z - cz).powi(2) < 64.0 * 64.0 {
            p.conn.send_raw(o.0.clone());
        }
    }
}

/// uy.e(float, float) fall: hurtEntities 면 i = ceil(거리 − 1) > 0 일 때 겹친 엔티티(adm.b(this, aR()))에게
/// min(ceil(i × FallHurtAmount 2), FallHurtMax 40) — 모루는 ow.n "anvil", 그 밖은 ow.o "fallingBlock".
/// 그 뒤 모루는 nextFloat < 0.05 + i × 0.05 이면 금 한 단계 (셋째면 uy.e = 부서짐).
/// 맞는 쪽 pr.a(ow, float): 이 두 피해는 투구가 (int)(피해 × 4 + rand × 피해 × 2) 닳고 피해 × 0.75.
/// 플레이어·몹만 맞는다 (아이템·갑옷 거치대·수레는 미확인 — 다치지 않음)
pub fn falling_hurt(srv: &mut Server, e: &mut Entity, dist: f32) {
    let Kind::Falling { state, hurt, .. } = e.kind else { return };
    if !hurt {
        return;
    }
    let i = (dist - 1.0).ceil() as i32;
    if i <= 0 {
        return;
    }
    let anvil = state >> 4 == 145;
    let dmg = ((i as f32 * 2.0).ceil()).min(40.0);
    let bb = crate::mob::phys::Aabb::new(e.x - 0.49, e.y, e.z - 0.49, e.x + 0.49, e.y + 0.98, e.z + 0.49);
    let key = if anvil { "death.attack.anvil" } else { "death.attack.fallingBlock" };
    let players: Vec<usize> = (0..srv.players.len()).filter(|&j| srv.players[j].joined && !srv.players[j].dead && srv.players[j].bb().intersects(&bb)).collect();
    for j in players {
        let mut amount = dmg;
        let p = &mut srv.players[j];
        if p.mode == 0 || p.mode == 2 {
            if let Some(h) = &mut p.inv.armor[3] {
                let n = crate::enchant::with_rng(|r| (amount * 4.0 + r.next_float() * amount * 2.0) as i32);
                if crate::enchant::with_rng(|r| crate::enchant::damage_item(h, n, true, r)) {
                    p.inv.armor[3] = None;
                }
                amount *= 0.75;
                srv.send_slot(j, 5);
            }
        }
        let name = srv.players[j].name.clone();
        crate::tick::hurt(srv, j, amount, &format!("{{\"translate\":\"{key}\",\"with\":[\"{name}\"]}}"), true);
    }
    let mobs: Vec<i32> = srv.mobs.list.iter().filter(|m| m.alive() && m.b.bb.intersects(&bb)).map(|m| m.eid).collect();
    let src = if anvil { crate::mob::living::Source::Anvil } else { crate::mob::living::Source::FallingBlock };
    for eid in mobs {
        crate::mob::living::hurt_mob(srv, eid, dmg, src, None, None);
    }
    if anvil {
        let r = crate::enchant::with_rng(|r| r.next_float());
        if (r as f64) < 0.05 + i as f64 * 0.05 {
            let d = ((state & 15) >> 2) + 1;
            if let Kind::Falling { state: st, broken, .. } = &mut e.kind {
                if d > 2 {
                    *broken = true;
                } else {
                    *st = (*st & !0b1100) | (d << 2);
                }
            }
        }
    }
}


/// afh.L slipperiness: 얼음 0.98, 슬라임 0.8, 나머지 0.6
fn slipperiness(id: u16) -> f32 {
    match id {
        79 | 174 => 0.98,
        165 => 0.8,
        _ => 0.6,
    }
}

// ───────── ---- onecmd ---- NBT 읽기·쓰기 (pk.f/e + uy.a/b + uz.a/b) ─────────

use crate::nbt::{Compound, Tag};

/// pk.e(dn) 가 쓰지만 이 구조체가 따로 들지 않는 칸 — base 에 그대로 남긴다
const MODELED: &[&str] = &["id", "Pos", "Motion", "Rotation", "FallDistance", "OnGround", "Riding", "Block", "Data", "TileID", "Tile", "Time", "DropItem", "HurtEntities", "FallHurtAmount", "FallHurtMax", "TileEntityData", "Age", "PickupDelay", "Thrower", "Item"];

pub fn is_save_id(s: &str) -> bool {
    s == "FallingSand" || s == "Item"
}

fn list_f64(t: &Compound, k: &str, n: usize) -> Vec<f64> {
    let v: Vec<f64> = t.list(k).iter().filter_map(|x| x.float()).collect();
    if v.len() == n {
        v
    } else {
        vec![0.0; n]
    }
}

/// pm.a(dn, adm) createEntityFromNBT 의 uy/uz 몫 → 세계에 넣고 eid. 아이템이 비면 uz.a 가 J() (None)
pub fn load_tag(srv: &mut Server, t: &Compound) -> Option<i32> {
    let id = t.str("id");
    let kind = match id {
        "FallingSand" => {
            // uy.a(dn)
            let data = (t.int("Data") & 255) as u16;
            let block = match t.get("Block") {
                Some(Tag::Str(name)) => crate::cmd_build::block_or_id(name).map(|b| b.0),
                _ => match t.get("TileID") {
                    Some(v) if !matches!(v, Tag::Str(_) | Tag::Compound(_) | Tag::List(..)) => Some(v.int().unwrap_or(0) as u16),
                    _ => Some((t.int("Tile") & 255) as u16),
                },
            };
            // afh.a(int) getStateFromMeta — 메타는 아래 4 비트 (블록마다 다른 거르기는 미확인)
            let mut state = block.map(|b| (b << 4) | (data & 15));
            let blk = state.map(|s| s >> 4).unwrap_or(0);
            let numeric = |k: &str| t.get(k).is_some_and(|v| !matches!(v, Tag::Str(_) | Tag::Compound(_) | Tag::List(..) | Tag::Bytes(_) | Tag::Ints(_)));
            let (mut hurt, mut amount, mut max) = (false, 2.0f32, 40i32);
            if numeric("HurtEntities") {
                hurt = t.boolean("HurtEntities");
                amount = t.float("FallHurtAmount") as f32;
                max = t.int("FallHurtMax") as i32;
            } else if blk == 145 {
                hurt = true;
            }
            let drop = if numeric("DropItem") { t.boolean("DropItem") } else { true };
            let tile = t.compound("TileEntityData").cloned();
            // 블록이 없거나 공기 재질이면 모래 (afi.m.Q())
            if blk == 0 || !crate::block::row(blk).known {
                state = Some(12 << 4);
            }
            Kind::Falling { state: state.unwrap(), fall: 0.0, hurt, broken: false, time: (t.int("Time") & 255) as i32, drop, hurt_max: max, hurt_amount: amount, tile }
        }
        "Item" => {
            let item = t.compound("Item").and_then(Item::from_nbt)?;
            let delay = if t.has("PickupDelay") { t.int("PickupDelay") as i32 } else { 0 };
            Kind::Item { item, pickup_delay: delay, thrower: t.get("Thrower").and_then(Tag::str).map(String::from) }
        }
        _ => return None,
    };
    let p = list_f64(t, "Pos", 3);
    let mut m = list_f64(t, "Motion", 3);
    for v in m.iter_mut() {
        if v.abs() > 10.0 {
            *v = 0.0;
        }
    }
    let r: Vec<f32> = {
        let v: Vec<f32> = t.list("Rotation").iter().filter_map(|x| x.float()).map(|x| x as f32).collect();
        if v.len() == 2 { v } else { vec![0.0, 0.0] }
    };
    let eid = next_eid(srv);
    let mut e = Entity::new(eid, kind, p[0], p[1], p[2], m[0], m[1], m[2]);
    // NBT 로 만든 엔티티는 uy(adm)·uz(adm) 생성자 — uy 는 pk 기본 0.6×1.8, uz 는 0.25×0.25
    if matches!(e.kind, Kind::Falling { .. }) {
        e.w = 0.6;
        e.h = 1.8;
    }
    e.on_ground = t.boolean("OnGround");
    if let Kind::Falling { fall, .. } = &mut e.kind {
        *fall = t.float("FallDistance") as f32;
    }
    if let Kind::Item { .. } = e.kind {
        // uz.a: Age (짧은 정수) — age 칸이 그 몫
        e.age = t.int("Age") as i32;
    }
    let mut base = Compound::new();
    base.set("Air", Tag::Short(t.int("Air") as i16));
    base.set("Fire", Tag::Short(t.int("Fire") as i16));
    for (k, v) in &t.0 {
        if !MODELED.contains(&k.as_str()) {
            base.set(k, v.clone());
        }
    }
    if let Kind::Item { .. } = e.kind {
        // pk.f: i = e("Fire") (short), uz.a: e = e("Health") & 255 (없으면 0 — 새 uz 는 5). 둘 다 칸으로 들고 base 에선 뺀다
        e.fire = t.int("Fire") as i16 as i32;
        e.health = (t.int("Health") as i16 as i32) & 255;
        e.fall = t.float("FallDistance") as f32;
        base.remove("Fire");
        base.remove("Health");
    }
    if !base.has("UUIDMost") || !base.has("UUIDLeast") {
        let (a, b) = (srv.mobs.rng().next_long(), srv.mobs.rng().next_long());
        base.set("UUIDMost", Tag::Long(a));
        base.set("UUIDLeast", Tag::Long(b));
    }
    e.base = base;
    e.sent_flags = item_flags(&e);
    for o in spawn_packets(&e) {
        srv.broadcast(o);
    }
    e.yaw = r[0];
    e.pitch = r[1];
    srv.entities.push(e);
    Some(eid)
}

/// pk.e(dn) writeToNBT + uy.b / uz.b (Riding 은 부르는 쪽이 붙인다)
pub fn write_tag(e: &Entity) -> Compound {
    let mut t = Compound::new();
    t.set("id", Tag::Str(match e.kind { Kind::Falling { .. } => "FallingSand", Kind::Item { .. } => "Item" }.into()));
    t.set("Pos", Tag::doubles(&[e.x, e.y, e.z]));
    t.set("Motion", Tag::doubles(&[e.vx, e.vy, e.vz]));
    t.set("Rotation", Tag::floats(&[e.yaw, e.pitch]));
    let fall = if let Kind::Falling { fall, .. } = &e.kind { *fall } else { e.fall };
    t.set("FallDistance", Tag::Float(fall));
    // pk.d moveEntity 끝: 불 속이 아니면 i = -X (fireResistance 1) → Fire −1. Air: 정품 저장본에서 아이템 0 (tools/onecmd 대조) — 떨어지는 블록도 같다고 봄(미확인)
    // Air: pk.f 가 h(e("Air")) — NBT 로 만든 것은 읽은 값(없으면 0), 새 엔티티는 감시 1 기본 300
    // 아이템: pk.e 의 (short)i 그대로. 떨어지는 블록은 아직 불을 돌리지 않는다 (예전 근사 — 미확인)
    let fire = if matches!(e.kind, Kind::Item { .. }) {
        Tag::Short(e.fire as i16)
    } else if e.age == 0 {
        e.base.get("Fire").cloned().unwrap_or(Tag::Short(0))
    } else {
        Tag::Short(-1)
    };
    t.set("Fire", fire);
    t.set("Air", e.base.get("Air").cloned().unwrap_or(Tag::Short(300)));
    t.set("OnGround", Tag::Byte(e.on_ground as i8));
    for (k, d) in [("Dimension", Tag::Int(0)), ("Invulnerable", Tag::Byte(0)), ("PortalCooldown", Tag::Int(0))] {
        t.set(k, e.base.get(k).cloned().unwrap_or(d));
    }
    for (k, v) in &e.base.0 {
        if !t.has(k) {
            t.set(k, v.clone());
        }
    }
    match &e.kind {
        Kind::Falling { state, time, drop, hurt, hurt_amount, hurt_max, tile, .. } => {
            let r = crate::block::row(state >> 4);
            let name = if r.known { format!("minecraft:{}", r.name) } else { String::new() };
            t.set("Block", Tag::Str(name));
            t.set("Data", Tag::Byte((state & 15) as i8));
            t.set("Time", Tag::Byte(*time as u8 as i8));
            t.set("DropItem", Tag::Byte(*drop as i8));
            t.set("HurtEntities", Tag::Byte(*hurt as i8));
            t.set("FallHurtAmount", Tag::Float(*hurt_amount));
            t.set("FallHurtMax", Tag::Int(*hurt_max));
            if let Some(c) = tile {
                t.set("TileEntityData", Tag::Compound(c.clone()));
            }
        }
        Kind::Item { item, pickup_delay, thrower } => {
            // uz.b: Health (short)(byte)e
            t.set("Health", Tag::Short(e.health as i8 as i16));
            t.set("Age", Tag::Short(e.age as i16));
            t.set("PickupDelay", Tag::Short(*pickup_delay as i16));
            if let Some(n) = thrower {
                t.set("Thrower", Tag::Str(n.clone()));
            }
            t.set("Item", Tag::Compound(item.to_nbt(None)));
        }
    }
    t
}

/// 저장할 엔티티: 아무도 안 타는 것만 (탄 쪽이 Riding 으로 품는다 — pk.d writeToNBTOptional 의 l == null)
pub fn saved(srv: &Server) -> Vec<((i32, i32), Compound)> {
    srv.entities
        .iter()
        .filter(|e| !e.removed && !crate::ride::is_ridden(srv, e.eid))
        .filter_map(|e| Some((((e.x.floor() as i32) >> 4, (e.z.floor() as i32) >> 4), crate::ride::node(srv, e.eid)?)))
        .collect()
}

/// eid 의 NBT (Riding 포함)
pub fn node_for(srv: &Server, eid: i32) -> Option<Compound> {
    crate::ride::node(srv, eid)
}

/// 내려간 청크의 엔티티를 뺀다 (저장 뒤)
pub fn forget_unloaded(srv: &mut Server) {
    let w = &srv.world;
    srv.entities.retain(|e| w.chunks.contains_key(&((e.x.floor() as i32) >> 4, (e.z.floor() as i32) >> 4)));
}
