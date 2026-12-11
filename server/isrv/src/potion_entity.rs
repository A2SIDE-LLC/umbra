//! 투척 물약 (xc EntityPotion) — rs-dim 6번 마녀. S0E 73.
//! wy EntityThrowable 물리 (중력 0.05, 끌림 0.99·물 0.8), 블록/엔티티에 닿으면 터져
//! grow(4,2,4) 안 16칸 엔티티에 효과 (거리 1−√d/4, 맞힌 쪽은 1.0). 차원마다 따로 (dim.rs Here.potions).

use crate::mob::phys::{Aabb, DVec3};
use crate::mob::rand::JRand;
use crate::proto::Out;
use crate::server::Server;

static NEXT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(320_000_000);

#[derive(Clone, Debug)]
pub struct Potion {
    pub eid: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    /// aai 손상값 (효과 비트)
    pub meta: i32,
    /// 쏜 쪽 eid
    pub shooter: i32,
    pub air: i32,
    yaw: f32,
    pitch: f32,
    dead: bool,
    /// auh.d entityHit (터질 때 직접 맞은 엔티티)
    hit: Option<i32>,
    /// xc.c 아이템 스택 (NBT CustomPotionEffects 를 aai.h(zx) 로 우선) — 마녀는 xc(adm, pr, int) 라 None (meta 만)
    item: Option<crate::proto::Item>,
    /// pk.Y inWater — 틱 처음 pk.K → W() handleWaterMovement 결과 (끌림 0.8 에 씀)
    in_water: bool,
    watchers: std::collections::HashSet<i32>,
}

impl Potion {
    fn bb(&self) -> Aabb {
        Aabb::new(self.x - 0.125, self.y, self.z - 0.125, self.x + 0.125, self.y + 0.25, self.z + 0.125)
    }
}

/// wd.a(pr, float) → wy.c(dx, dy + 수평·0.2F, dz, 0.75F, 8F): 방향 `dir` 은 부른 쪽이 정품식으로 구해 넘긴다.
/// `gauss` = nextGaussian() 세 번 (wy.c 흔들림)
pub fn throw(srv: &mut Server, by: i32, meta: i32, pos: (f64, f64, f64), dir: (f64, f64, f64), gauss: (f64, f64, f64)) {
    throw_with(srv, by, meta, pos, dir, gauss, 0.75, 8.0);
}

/// 발사기 (kb zy.bz 의 ka: xc(adm, x, y, z, zx) → wy.c(dx, dy + 0.1, dz, 1.1 × 1.25, 6 × 0.5)). 쏜 쪽 없음 (eid 0)
pub fn dispense(srv: &mut Server, meta: i32, pos: (f64, f64, f64), dir: (f64, f64, f64), speed: f32, inacc: f32) {
    let mut r = JRand::new(crate::level::now_ms() ^ (srv.tick as i64).rotate_left(17));
    let g = (r.next_gaussian(), r.next_gaussian(), r.next_gaussian());
    throw_with(srv, 0, meta, pos, dir, g, speed as f64, inacc as f64);
}

/// 발사기: 스택 복사본(☃.k())을 그대로 들고 쏜다 — CustomPotionEffects 유지 (PVP-DIFF 12)
pub fn dispense_item(srv: &mut Server, item: &crate::proto::Item, pos: (f64, f64, f64), dir: (f64, f64, f64), speed: f32, inacc: f32) {
    dispense(srv, item.damage as i32, pos, dir, speed, inacc);
    if let Some(p) = srv.dims.here.potions.last_mut() {
        let mut it = item.clone();
        it.count = 1;
        p.item = Some(it);
    }
}

/// wy.c(double, double, double, float speed, float inaccuracy) setThrowableHeading
#[allow(clippy::too_many_arguments)]
fn throw_with(srv: &mut Server, by: i32, meta: i32, pos: (f64, f64, f64), dir: (f64, f64, f64), gauss: (f64, f64, f64), speed: f64, inacc: f64) {
    let (dx, dy, dz) = dir;
    let len = (dx * dx + dy * dy + dz * dz).sqrt() as f32 as f64;
    // wy.c: 단위 벡터 + 가우스 × 0.0075 × 부정확, 그 뒤 × speed
    let mut vx = dx / len + gauss.0 * 0.0075 * inacc;
    let mut vy = dy / len + gauss.1 * 0.0075 * inacc;
    let mut vz = dz / len + gauss.2 * 0.0075 * inacc;
    vx *= speed;
    vy *= speed;
    vz *= speed;
    let yaw = (vx.atan2(vz) as f32).to_degrees();
    let pitch = ((vy.atan2((vx * vx + vz * vz).sqrt())) as f32).to_degrees();
    srv.dims.here.potions.push(Potion {
        eid: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        x: pos.0,
        y: pos.1,
        z: pos.2,
        vx,
        vy,
        vz,
        meta,
        shooter: by,
        air: 0,
        yaw,
        pitch,
        dead: false,
        hit: None,
        item: None,
        in_water: false,
        watchers: Default::default(),
    });
}

/// aai.a(zx, adm, wn): 투척 물약 — 하나 줄이고 random.bow, xc(adm, pr, zx) = wy(adm, pr) 생성자 (눈 높이·0.16 옆·0.1 아래,
/// 0.4 세기 방향에 pitch −20(xc.l), wy.c(..., 0.5(xc.j), 1.0) 정규화 + 가우스 0.0075)
pub fn throw_player(srv: &mut Server, i: usize) {
    let Some(held) = srv.players[i].inv.held_item().cloned() else { return };
    let creative = srv.players[i].creative();
    if !creative {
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
    let (px, py, pz, yaw, pitch, sneak, eid) = {
        let p = &srv.players[i];
        (p.x, p.y, p.z, p.yaw, p.pitch, p.sneaking, p.eid)
    };
    let mut rng = JRand::new(crate::level::now_ms() ^ (eid as i64).rotate_left(23));
    let snd = 0.4 / (rng.next_float() * 0.4 + 0.8);
    crate::mob::sound(srv, "random.bow", px, py, pz, 0.5, snd);
    let sin = |v: f32| crate::mob::phys::mc_sin(v);
    let cos = |v: f32| crate::mob::phys::mc_cos(v);
    let r = std::f32::consts::PI / 180.0;
    // wn.aS getEyeHeight: 1.62, 웅크리면 −0.08
    let eye = if sneak { 1.62f32 - 0.08 } else { 1.62f32 } as f64;
    let x = px - (cos(yaw * r) * 0.16) as f64;
    let y = py + eye - 0.1f32 as f64;
    let z = pz - (sin(yaw * r) * 0.16) as f64;
    let f = 0.4f32;
    let mx = (-sin(yaw * r) * cos(pitch * r) * f) as f64;
    let mz = (cos(yaw * r) * cos(pitch * r) * f) as f64;
    let my = (-sin((pitch + -20.0) * r) * f) as f64;
    // wy.c(double, double, double, float, float)
    let len = (mx * mx + my * my + mz * mz).sqrt() as f32 as f64;
    let (mut vx, mut vy, mut vz) = (mx / len, my / len, mz / len);
    vx += rng.next_gaussian() * 0.0075f32 as f64 * 1.0;
    vy += rng.next_gaussian() * 0.0075f32 as f64 * 1.0;
    vz += rng.next_gaussian() * 0.0075f32 as f64 * 1.0;
    vx *= 0.5;
    vy *= 0.5;
    vz *= 0.5;
    let h = (vx * vx + vz * vz).sqrt() as f32 as f64;
    let yaw = (vx.atan2(vz) * 180.0 / std::f32::consts::PI as f64) as f32;
    let pitch = (vy.atan2(h) * 180.0 / std::f32::consts::PI as f64) as f32;
    srv.dims.here.potions.push(Potion {
        eid: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        x,
        y,
        z,
        vx,
        vy,
        vz,
        meta: held.damage as i32,
        shooter: eid,
        air: 0,
        yaw,
        pitch,
        dead: false,
        hit: None,
        item: Some(held.clone()),
        in_water: false,
        watchers: Default::default(),
    });
}

fn spawn_packet(p: &Potion) -> Out {
    let mut o = Out::id(0x0E);
    let ang = |v: f32| (v * 256.0 / 360.0) as i32 as i8;
    o.varint(p.eid).u8(73);
    o.i32((p.x * 32.0).floor() as i32).i32((p.y * 32.0).floor() as i32).i32((p.z * 32.0).floor() as i32).i8(ang(p.pitch)).i8(ang(p.yaw));
    o.i32(p.meta);
    o.i16((p.vx * 8000.0) as i16).i16((p.vy * 8000.0) as i16).i16((p.vz * 8000.0) as i16);
    o
}

pub fn tick(srv: &mut Server) {
    let mut list = std::mem::take(&mut srv.dims.here.potions);
    for p in list.iter_mut() {
        step(srv, p);
    }
    for p in list.iter().filter(|p| p.dead) {
        let mut d = Out::id(0x13);
        d.varint(1).varint(p.eid);
        for pl in &srv.players {
            if p.watchers.contains(&pl.eid) {
                pl.conn.send_raw(d.0.clone());
            }
        }
    }
    list.retain(|p| !p.dead);
    list.append(&mut srv.dims.here.potions);
    srv.dims.here.potions = list;
}

fn step(srv: &mut Server, p: &mut Potion) {
    // wy.t_ 에는 던진 쪽이 죽었는지 보는 곳이 없다 (pk.K: y < −64 면 kill)
    let loaded = srv.world.chunks.contains_key(&((p.x.floor() as i32) >> 4, (p.z.floor() as i32) >> 4));
    if !loaded || p.y < -64.0 {
        p.dead = true;
        return;
    }
    // super.t_() → pk.K onEntityUpdate → W(): 움직이기 전 상자로 물 판정 + 흐름에 밀림 (PVP-DIFF 6)
    p.in_water = water_movement(srv, p);
    p.air += 1;
    let from = (p.x, p.y, p.z);
    let mut to = (p.x + p.vx, p.y + p.vy, p.z + p.vz);
    // 블록 (wy.t_: o.a(vec, vec) = rayTraceBlocks(a, b, false, false, false) — ignoreBlockWithoutBoundingBox 거짓이라
    // 풀·꽃·횃불처럼 충돌 상자 없는 블록도 맞는다 (PVP-DIFF 9, 눈덩이 bow/snowball.rs 와 같음)
    let block = crate::bow::ray_blocks_as(srv, from, to, false);
    if let Some((_, q)) = block {
        to = q;
    }
    // 엔티티: 상자 + 이동 + 0.3 넓힘 (wy.t_)
    let bb = p.bb().expand_towards(p.vx, p.vy, p.vz).grow(1.0, 1.0, 1.0);
    let mut hit_entity: Option<i32> = None;
    let mut best = f64::MAX;
    let mut consider = |eid: i32, b: Aabb| {
        if !b.intersects(&bb) || (eid == p.shooter && p.air < 5) {
            return;
        }
        let g = b.grow(0.3, 0.3, 0.3);
        if let Some(q) = crate::bow::aabb_clip((g.min.x, g.min.y, g.min.z, g.max.x, g.max.y, g.max.z), from, to) {
            let d = ((q.0 - from.0).powi(2) + (q.1 - from.1).powi(2) + (q.2 - from.2).powi(2)).sqrt();
            if d < best {
                best = d;
                hit_entity = Some(eid);
            }
        }
    };
    // adm.b(pk, aug) = NOT_SPECTATING 선택자 + ad() canBeCollidedWith: 살아 있는 것(pr: !I, 관전자 제외), 아머스탠드(표지 아님),
    // 수레·보트, 엔더 수정·용 조각, 큰 화염구 (PVP-DIFF 10). 미구현: 그림·액자·끈 매듭(un), 떨어지는 블록(uy), 불붙은 TNT(vj)
    for m in srv.mobs.list.iter().filter(|m| !m.removed) {
        consider(m.eid, m.b.bb);
    }
    for pl in &srv.players {
        if !pl.joined || pl.dead || pl.spectator() {
            continue;
        }
        consider(pl.eid, pl.bb());
    }
    for (eid, b) in crate::armorstand::hittable(srv).into_iter().chain(crate::vehicle::hittable()).chain(crate::end::boxes(srv)).chain(crate::fireball::boxes(srv)) {
        consider(eid, b);
    }
    // wy.t_: 블록을 맞았는데 그 블록이 네더 포탈(afi.aY = 90)이면 d(cj) setPortal 만 — 안 터지고 그대로 지나간다
    let portal = hit_entity.is_none() && block.is_some_and(|(b, _)| srv.world.get(b.0, b.1, b.2) >> 4 == 90);
    if portal {
        to = (p.x + p.vx, p.y + p.vy, p.z + p.vz);
    }
    let hit = (block.is_some() && !portal) || hit_entity.is_some();
    if hit {
        p.hit = hit_entity;
        // ---- fix12s-content ---- aez.a(bhc): 잔류면 구름 (aez.a(aip, akg)), 아니면 터짐 — 이벤트 2007(즉시 종류)/2002 + aki.c 색
        if let Some(it) = p.item.clone().filter(|it| it.id == crate::brewing::LINGERING && crate::v1122::item::on()) {
            crate::v1122::cloud::lingering(srv, p.x, p.y, p.z, p.shooter, &it);
            let ev = if crate::v1122::cloud::type_instant(&it) { 2007 } else { 2002 };
            let (bx, by, bz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
            let mut o = Out::id(0x28);
            o.i32(ev).pos(bx, by, bz).i32(crate::v1122::cloud::item_color(&it)).bool(false);
            for pl in srv.players.iter().filter(|pl| pl.joined) {
                let (dx, dy, dz) = (bx as f64 - pl.x, by as f64 - pl.y, bz as f64 - pl.z);
                if dx * dx + dy * dy + dz * dz < 64.0 * 64.0 {
                    pl.conn.send_raw(o.0.clone());
                }
            }
            p.dead = true;
            return;
        }
        splash(srv, p);
        p.dead = true;
        return;
    }
    p.x = to.0;
    p.y = to.1;
    p.z = to.2;
    // 회전 (wy.t_)
    let mut pitch = ((p.vy.atan2((p.vx * p.vx + p.vz * p.vz).sqrt())) as f32).to_degrees();
    let mut yaw = (p.vx.atan2(p.vz) as f32).to_degrees();
    while pitch - p.pitch < -180.0 {
        p.pitch -= 360.0;
    }
    while pitch - p.pitch >= 180.0 {
        p.pitch += 360.0;
    }
    while yaw - p.yaw < -180.0 {
        p.yaw -= 360.0;
    }
    while yaw - p.yaw >= 180.0 {
        p.yaw += 360.0;
    }
    pitch = p.pitch + (pitch - p.pitch) * 0.2;
    yaw = p.yaw + (yaw - p.yaw) * 0.2;
    p.pitch = pitch;
    p.yaw = yaw;
    // 끌림·중력: V() (틱 처음 W() 결과) 면 0.8 — 물에서 터지지 않고 감속하며 지나간다 (입자는 클라 몫)
    let drag = if p.in_water { 0.8 } else { 0.99 };
    p.vx *= drag;
    p.vy *= drag;
    p.vz *= drag;
    p.vy -= 0.05;
    // 추적: 64칸, 10틱마다 위치·속도
    let pos = ((p.x * 32.0).floor() as i32, (p.y * 32.0).floor() as i32, (p.z * 32.0).floor() as i32);
    for pl in &srv.players {
        let d = ((pl.x - p.x).powi(2) + (pl.z - p.z).powi(2)).sqrt();
        let vis = d <= 64.0 && pl.joined;
        if vis && !p.watchers.contains(&pl.eid) {
            p.watchers.insert(pl.eid);
            pl.conn.send(spawn_packet(p));
            // ---- fix12s-content ---- 1.12 잔류 물약: 메타 6 아이템을 441 로 (v1122::meta (73, 10))
            if let Some(it) = p.item.as_ref().filter(|it| it.id == crate::brewing::LINGERING) {
                let mut m = Out::id(0x1C);
                m.varint(p.eid).u8((5 << 5) | 10).slot(Some(it)).u8(0x7F);
                pl.conn.send(m);
            }
            // lp.b(lf) EntityTrackerEntry: 속도 갱신 추적(xc 는 true)이면 생성 직후 S12 — 정품 클라(bcy)는 73 의 S0E 속도를 버린다
            let mut v = Out::id(0x12);
            v.varint(p.eid).i16((p.vx.clamp(-3.9, 3.9) * 8000.0) as i16).i16((p.vy.clamp(-3.9, 3.9) * 8000.0) as i16).i16((p.vz.clamp(-3.9, 3.9) * 8000.0) as i16);
            pl.conn.send(v);
        } else if !vis && p.watchers.contains(&pl.eid) {
            p.watchers.remove(&pl.eid);
            let mut o = Out::id(0x13);
            o.varint(1).varint(p.eid);
            pl.conn.send(o);
        }
    }
    if p.air % 10 == 0 {
        let mut o = Out::id(0x18);
        o.varint(p.eid).i32(pos.0).i32(pos.1).i32(pos.2).i8((p.yaw * 256.0 / 360.0) as i32 as i8).i8((p.pitch * 256.0 / 360.0) as i32 as i8).bool(false);
        let mut v = Out::id(0x12);
        v.varint(p.eid).i16((p.vx * 8000.0) as i16).i16((p.vy * 8000.0) as i16).i16((p.vz * 8000.0) as i16);
        for pl in &srv.players {
            if p.watchers.contains(&pl.eid) {
                pl.conn.send_raw(o.0.clone());
                pl.conn.send_raw(v.0.clone());
            }
        }
    }
    // 정품 wy.t_ 에는 물에서 터지는 곳이 없다 — 터지는 곳은 a(auh)(블록/엔티티 맞음) 하나뿐 (PVP-DIFF 6: 예전엔 물에 닿으면 터졌다)
}

/// pk.W() handleWaterMovement: 상자 y 0.4 줄이고 0.001 줄여 adm.a(aug, arm.h, pk) — 물이면 참, 흐름 방향으로 0.014 밀기 (pk.aL 참)
fn water_movement(srv: &Server, p: &mut Potion) -> bool {
    let bb = p.bb().grow(0.0, -0.4f32 as f64, 0.0).shrink(0.001, 0.001, 0.001);
    let (found, push) = crate::mob::phys::material_push(&srv.world, &bb, crate::mob::blocks::MAT_WATER, true);
    if let Some(v) = push {
        p.vx += v.x * 0.014;
        p.vy += v.y * 0.014;
        p.vz += v.z * 0.014;
    }
    found
}

/// 마녀가 쓰는 물약 손상값은 abe 표 (data/magic189.json) 에 없다 — 정품 abe.b 로 푼 효과를 그대로 적는다.
/// (32732 즉시 피해 I, 32698 느림 I 1351, 32660 독 II 338, 32696 약화 II 1351,
///  8237 물 호흡 3600, 16307 화염 저항 3600, 16341 즉시 치유, 16274 신속 3600)
pub fn effects(meta: i32) -> Vec<(i32, i32, i32)> {
    match meta {
        32732 => vec![(7, 0, 1)],
        32698 => vec![(2, 0, 1351)],
        32660 => vec![(19, 1, 338)],
        32696 => vec![(18, 1, 1351)],
        8237 => vec![(13, 0, 3600)],
        16307 => vec![(12, 0, 3600)],
        16341 => vec![(6, 0, 1)],
        16274 => vec![(1, 0, 3600)],
        _ => crate::potion::effects_of_meta(meta).unwrap_or_default(),
    }
}

/// wy.n() getThrower — 지금 이 차원에 있는 던진 쪽 (없으면 None → 정품 ow.l magic, 있으면 ow.b(물약, 던진 쪽) indirectMagic)
pub struct Thrower {
    pub eid: i32,
    pub x: f64,
    pub z: f64,
    /// 플레이어면 srv.players 자리
    pub player: Option<usize>,
    /// pk.f_() getDisplayName 의 JSON (플레이어 이름 / 몹 custom name 또는 번역 키)
    pub name: String,
    /// pr.bA() getHeldItem
    pub held: Option<crate::proto::Item>,
}

pub fn thrower(srv: &Server, eid: i32) -> Option<Thrower> {
    if eid == 0 {
        return None;
    }
    if let Some(k) = srv.players.iter().position(|p| p.eid == eid && p.joined) {
        let p = &srv.players[k];
        return Some(Thrower { eid, x: p.x, z: p.z, player: Some(k), name: serde_json::to_string(&p.name).unwrap(), held: p.inv.held_item().cloned() });
    }
    let m = srv.mobs.list.iter().find(|m| m.eid == eid && !m.removed)?;
    let name = if m.custom_name.is_empty() { format!("{{\"translate\":\"{}\"}}", m.kind.lang()) } else { serde_json::to_string(&m.custom_name).unwrap() };
    Some(Thrower { eid, x: m.b.pos.x, z: m.b.pos.z, player: None, name, held: m.equipment[0].clone() })
}

/// 맞은 플레이어 죽음 메시지: oy.b(pr) — 던진 쪽이 있으면 death.attack.indirectMagic [맞은 쪽, 던진 쪽]
/// (던진 쪽이 든 아이템에 이름이 있으면 .item [맞은 쪽, 던진 쪽, zx.C()]), 없으면 ow.b(pr) death.attack.magic [맞은 쪽] (PVP-DIFF 5).
/// ow.b(pr) 의 ".player" 변형은 death.attack.magic.player 번역이 없어(di.c 거짓) 늘 기본
pub fn death_json(srv: &Server, victim: usize, t: Option<&Thrower>) -> String {
    let v = serde_json::to_string(&srv.players[victim].name).unwrap();
    match t {
        None => format!("{{\"translate\":\"death.attack.magic\",\"with\":[{v}]}}"),
        Some(t) => crate::death_msg::json("indirectMagic", &v, &t.name, t.held.as_ref()),
    }
}

/// 즉시 피해로 플레이어를 때림: target.a(ow.b(물약, 던진 쪽) 또는 ow.l, v) → wn.a/pr.a(ow, float) (PVP-DIFF 3).
/// 새 타격(☃ flag)이면 pr.ac() 로 G 가 켜지고, ow.j() = 던진 쪽이 있으면 던진 쪽 위치 기준 pr.a(pk, float, dx, dz) 넉백
/// (맞기 전 서버 속도/2 + 0.4, y 상한 0.4 — player_phys::knockback, 자기 자신이면 dx·dz 가 0 이라 무작위 방향).
/// G 는 트래커(lh.a 끝 `if G: b(hm)`)가 자기 + 주변에 S12 — isrv 는 맞은 사람에게 바로 (화살 bow.rs hurt_player 와 같은 근사).
/// 죽으면 lf.a(ow) onDeath: 던진 쪽 플레이어에게 playerKills·점수판 kill (tick::player_attack_player 와 같은 곳).
pub fn hurt_player(srv: &mut Server, pi: usize, dmg: f32, t: Option<&Thrower>) -> Option<bool> {
    let json = death_json(srv, pi, t);
    crate::v5::event::set_attacker(t.map(|t| t.eid).unwrap_or(-1)); // ---- mods v6 서버 ----
    let flag = crate::tick::hurt_ex(srv, pi, dmg, &json, false)?;
    if flag {
        let prev = srv.players[pi].vel;
        let v = match t {
            Some(t) => {
                let (x, z, eid) = (srv.players[pi].x, srv.players[pi].z, srv.players[pi].eid);
                // pr.a: Math.random() 두 개 (dx·dz 가 1e-4 안일 때만 쓰임)
                let mut r = crate::jrand::JRandom::new(srv.tick as i64 ^ eid as i64 ^ 0x5017);
                crate::v1122::combat::player_hurt_knockback(srv, pi, prev, t.x - x, t.z - z, &mut || r.next_double())
            }
            // ow.j() 가 null: 넉백 없음 (aw 만 무작위). G 는 켜져 지금 속도 그대로 S12
            None => prev,
        };
        srv.players[pi].vel = v;
        let c = |x: f64| (x.clamp(-3.9, 3.9) * 8000.0) as i16;
        let mut o = Out::id(0x12);
        o.varint(srv.players[pi].eid).i16(c(v.x)).i16(c(v.y)).i16(c(v.z));
        srv.players[pi].conn.send(o);
    }
    if srv.players[pi].dead {
        if let Some(k) = t.and_then(|t| t.player).filter(|&k| k != pi && k < srv.players.len()) {
            // wn.b(pk, int) addToPlayerScore: playerKills + 점수판 kill 기준 (미확인: 자기 물약으로 죽은 경우 정품 bt() 판정)
            srv.add_stat(k, "stat.playerKills", 1);
            let (kn, vn) = (srv.players[k].name.clone(), srv.players[pi].name.clone());
            crate::scoreboard::on_kill(srv, &kn, &vn, true);
        }
    }
    Some(flag)
}

/// pd.a(pk, pk, pr, int, double): 즉시 치유 `(int)(세기 × (4 << L) + 0.5)` (pe.java:140-141)
pub fn heal_amount(amp: i32, factor: f64) -> f32 {
    (factor * (4 << amp) as f64 + 0.5) as i32 as f32
}

/// 즉시 피해 `(int)(세기 × (6 << L) + 0.5)` (pe.java:128-131)
pub fn harm_amount(amp: i32, factor: f64) -> f32 {
    (factor * (6 << amp) as f64 + 0.5) as i32 as f32
}

/// 투척 물약 깨짐 S28 의 (이벤트, data). 1.8.9 xc: 2002 + 물약 데미지 (클라가 데미지로 색을 찾음).
/// 1.9+ (1.12.2 afh EntityPotion.a / 1.16.5 bgw): 종류에 즉시 효과가 있으면 2007, 아니면 2002, data = aki.c(stack)
/// PotionUtils.getColor RGB. isrv 속 투척 물약은 1.8 꼴(373 + 데미지)이라 1.12 꼴(438 + Potion 태그)로 바꿔 색을 낸다
fn break_event(p: &Potion) -> (i32, i32) {
    if !crate::ver::current().v19() {
        return (2002, p.meta);
    }
    let it = p.item.clone().unwrap_or_else(|| crate::proto::Item::new(373, 1, p.meta as i16));
    let it = if it.id == 373 { crate::v1122::item::to_1122(&it) } else { it };
    let ev = if crate::v1122::cloud::type_instant(&it) { 2007 } else { 2002 };
    (ev, crate::v1122::cloud::item_color(&it))
}

/// xc.a(auh): grow(4,2,4), 거리 < 16, factor = 1 − √d/4 (auh.d entityHit — 직접 맞은 엔티티만 1.0)
fn splash(srv: &mut Server, p: &Potion) {
    // zy.bz.h(this.c) getEffects(stack): NBT CustomPotionEffects 목록이 있으면 그것(비어 있으면 효과 없음), 없으면 meta 표 (PVP-DIFF 12).
    // splash 는 new pf(id, 시간, 세기) 라 Ambient·ShowParticles 는 버린다
    let effects: Vec<(i32, i32, i32)> = match p.item.as_ref().filter(|it| matches!(it.tag.as_ref().and_then(|t| t.get("CustomPotionEffects")), Some(crate::nbt::Tag::List(..)))) {
        Some(it) => crate::potion::effects_of(it).into_iter().map(|e| (e.id, e.amp, e.dur)).collect(),
        None => effects(p.meta),
    };
    let thrower = thrower(srv, p.shooter);
    // this.aR().b(4.0, 2.0, 4.0): 물약 상자(0.25×0.25)를 넓힌 것 — x/z ±4.125, y −2 ~ +2.25 (PVP-DIFF 11)
    let box_ = p.bb().grow(4.0, 2.0, 4.0);
    let mut targets: Vec<(i32, bool, f64)> = Vec::new();
    // adm.a(pr.class, aug) — NOT_SPECTATING: 관전자 제외 (PVP-DIFF 10). 미구현: 아머스탠드(um)·용(ug)도 pr 이라 정품은 효과 대상
    for pl in &srv.players {
        let pb = pl.bb();
        if !pl.joined || pl.dead || pl.spectator() || !box_.intersects(&pb) {
            continue;
        }
        let d2 = (pl.x - p.x).powi(2) + (pl.y - p.y).powi(2) + (pl.z - p.z).powi(2);
        if d2 < 16.0 {
            targets.push((pl.eid, true, d2));
        }
    }
    for m in &srv.mobs.list {
        if m.removed || !box_.intersects(&m.b.bb) {
            continue;
        }
        let d2 = (m.b.pos.x - p.x).powi(2) + (m.b.pos.y - p.y).powi(2) + (m.b.pos.z - p.z).powi(2);
        if d2 < 16.0 {
            targets.push((m.eid, false, d2));
        }
    }
    for (eid, is_player, d) in targets {
        let factor = if Some(eid) == p.hit { 1.0 } else { 1.0 - d.sqrt() / 4.0 };
        if factor <= 0.0 {
            continue;
        }
        for (id, amp, dur) in &effects {
            let instant = matches!(id, 6 | 7 | 23);
            if instant {
                if is_player {
                    if let Some(pi) = srv.players.iter().position(|pl| pl.eid == eid) {
                        match id {
                            6 => {
                                // pd.a(…): int v = (int)(세기 × (4 << L) + 0.5) → pr.h(float) heal: 체력 > 0 이면 i(체력 + v) (PVP-DIFF 4)
                                let h = heal_amount(*amp, factor);
                                if srv.players[pi].health > 0.0 {
                                    srv.players[pi].health = (srv.players[pi].health + h).clamp(0.0, 20.0);
                                }
                                srv.send_health(pi);
                            }
                            // pe.a: 던진 쪽이 있으면 ow.b(물약, 던진 쪽) — lf.a(ow, float) 의 pvp·팀 검사 (자기 자신도)
                            7 if crate::combat::pvp_blocks(srv, pi, Some(p.shooter)) => {}
                            7 => {
                                // pe.a(pk, pk, pr, int, double) → pr.a(ow, float) 그대로: 무적 틱(Z > aD/2)이면 지난 피해보다 클 때 차이만 (PVP-DIFF 2)
                                // int v = (int)(세기 × (6 << L) + 0.5) (PVP-DIFF 4)
                                let dmg = harm_amount(*amp, factor);
                                hurt_player(srv, pi, dmg, thrower.as_ref());
                            }
                            _ => {}
                        }
                    }
                } else if let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == eid) {
                    // pd.a(pk, pk, pr, int, double): 언데드는 회복·피해가 뒤집힌다, 피해원은 ow.b(물약, 던진 쪽) 간접 마법
                    match crate::mob::effects::instant(&srv.mobs.list[mi], *id, *amp, factor) {
                        Some(crate::mob::effects::Act::Heal(n)) => crate::mob::living::heal(&mut srv.mobs.list[mi], n),
                        Some(crate::mob::effects::Act::Hurt(_, n)) => {
                            // ow.j() = 던진 쪽: 넉백 기준도 던진 쪽 위치 (없으면 ow.l — 넉백 없음)
                            let (src, from) = match &thrower {
                                Some(t) => (crate::mob::living::Source::Magic { by: t.eid }, Some(DVec3::new(t.x, 0.0, t.z))),
                                None => (crate::mob::living::Source::PotionMagic, None),
                            };
                            crate::mob::living::hurt_mob(srv, eid, n, src, from, None);
                        }
                        None => {}
                    }
                }
            } else {
                let d2 = (factor * *dur as f64 + 0.5) as i32;
                if d2 > 20 {
                    let e = crate::potion::Effect { id: *id, amp: *amp, dur: d2, ambient: false, particles: true };
                    if is_player {
                        if let Some(pi) = srv.players.iter().position(|pl| pl.eid == eid) {
                            crate::potion::add(srv, pi, e);
                        }
                    } else if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
                        crate::mob::effects::add(m, e);
                    }
                }
            }
        }
    }
    // adm.b(2002, new cj(this), meta) playAuxSFX → lb.a → lx.a(null, x, y, z, 64.0, 차원, S28): 같은 차원(srv.players)
    // 블록 자리(정수 좌표)에서 거리² < 64² 인 플레이어에게만 (PVP-DIFF 16)
    let (bx, by, bz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
    let (ev, data) = break_event(p);
    let mut o = Out::id(0x28);
    o.i32(ev).pos(bx, by, bz).i32(data).bool(false);
    for pl in srv.players.iter().filter(|pl| pl.joined) {
        let (dx, dy, dz) = (bx as f64 - pl.x, by as f64 - pl.y, bz as f64 - pl.z);
        if dx * dx + dy * dy + dz * dz < 64.0 * 64.0 {
            pl.conn.send_raw(o.0.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn add(srv: &mut Server, x: f64, z: f64) -> (usize, std::sync::mpsc::Receiver<crate::conn::Msg>) {
        let (conn, rx) = crate::conn::Conn::test();
        let eid = 1 + srv.players.len() as i32;
        let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
        p.joined = true;
        p.x = x;
        p.y = 4.0;
        p.z = z;
        p.on_ground = true;
        p.mode = 0;
        srv.players.push(p);
        (srv.players.len() - 1, rx)
    }

    /// PVP-DIFF 5: 던진 쪽이 있으면 indirectMagic [맞은 쪽, 던진 쪽], 이름 붙은 아이템이면 .item, 없으면 magic [맞은 쪽]
    #[test]
    fn death_message_like_oy() {
        let mut srv = crate::server::test_server("pot-death", 2);
        let (a, _ra) = add(&mut srv, 0.5, 0.5);
        let (v, _rv) = add(&mut srv, 1.5, 0.5);
        let aeid = srv.players[a].eid;
        assert_eq!(death_json(&srv, v, None), r#"{"translate":"death.attack.magic","with":["p2"]}"#);
        let t = thrower(&srv, aeid);
        assert_eq!(death_json(&srv, v, t.as_ref()), r#"{"translate":"death.attack.indirectMagic","with":["p2","p1"]}"#);
        assert!(thrower(&srv, 0).is_none(), "발사기(쏜 쪽 없음)");
        let mut it = crate::proto::Item::new(373, 1, 16396);
        let mut disp = crate::nbt::Compound::default();
        disp.set("Name", crate::nbt::Tag::Str("독병".into()));
        let mut tag = crate::nbt::Compound::default();
        tag.set("display", crate::nbt::Tag::Compound(disp));
        it.tag = Some(tag);
        let h = srv.players[a].inv.held;
        srv.players[a].inv.main[h] = Some(it);
        let j = death_json(&srv, v, thrower(&srv, aeid).as_ref());
        let val: serde_json::Value = serde_json::from_str(&j).unwrap();
        assert_eq!(val["translate"], "death.attack.indirectMagic.item");
        assert_eq!(val["with"][1], "p1");
        assert_eq!(val["with"][2]["extra"][0]["text"], "독병");
        assert_eq!(crate::enchant::Hurt::from_death(&j), crate::enchant::Hurt::Generic);
    }

    pub(crate) fn pot(meta: i32, shooter: i32, x: f64, y: f64, z: f64, hit: Option<i32>) -> Potion {
        Potion { eid: 9, x, y, z, vx: 0.0, vy: 0.0, vz: 0.0, meta, shooter, air: 10, yaw: 0.0, pitch: 0.0, dead: false, hit, item: None, in_water: false, watchers: Default::default() }
    }

    pub(crate) fn s12(rx: &std::sync::mpsc::Receiver<crate::conn::Msg>, eid: i32) -> Vec<(i16, i16, i16)> {
        let mut out = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let crate::conn::Msg::Packet(b) = m {
                if b[0] == 0x12 {
                    let mut r = crate::proto::Buf::new(&b[1..]);
                    if r.varint().unwrap() == eid {
                        out.push((r.i16().unwrap(), r.i16().unwrap(), r.i16().unwrap()));
                    }
                }
            }
        }
        out
    }

    /// PVP-DIFF 3: 던진 쪽 기준 넉백(S12) + 킬 크레딧, 던진 쪽 없으면 넉백 없음
    #[test]
    fn harming_knocks_back_from_thrower_and_credits_kill() {
        let mut srv = crate::server::test_server("pot-kb", 2);
        srv.props.pvp = true;
        // 던진 사람은 터짐 범위(거리² < 16) 밖
        let (a, _ra) = add(&mut srv, -2.6, 0.5);
        let (v, rv) = add(&mut srv, 1.5, 0.5);
        let (aeid, veid) = (srv.players[a].eid, srv.players[v].eid);
        // 직접 맞음(세기 1.0) 피해 I = 6: 던진 쪽이 −x 에 있으니 +x 로 0.4, 위로 0.4
        splash(&mut srv, &pot(16396, aeid, 1.5, 4.5, 0.5, Some(veid)));
        assert_eq!(srv.players[v].health, 14.0);
        assert_eq!(s12(&rv, veid), vec![(3200, 3200, 0)]);
        // 무적 틱 안 같은 세기: 피해·넉백 없음 (PVP-DIFF 2)
        splash(&mut srv, &pot(16396, aeid, 1.5, 4.5, 0.5, Some(veid)));
        assert_eq!(srv.players[v].health, 14.0);
        assert!(s12(&rv, veid).is_empty());
        // 무적 틱 안 더 센 것(피해 II 12): 차이 6 만, 넉백 없음
        splash(&mut srv, &pot(16428, aeid, 1.5, 4.5, 0.5, Some(veid)));
        assert_eq!(srv.players[v].health, 8.0);
        assert!(s12(&rv, veid).is_empty());
        // 던진 쪽 없음(발사기): 넉백 없이 지금 속도(0) S12
        srv.players[v].hurt_time = 0;
        srv.players[v].vel = crate::mob::phys::DVec3::new(0.0, 0.0, 0.0);
        splash(&mut srv, &pot(16396, 0, 1.5, 4.5, 0.5, Some(veid)));
        assert_eq!(srv.players[v].health, 2.0);
        assert_eq!(s12(&rv, veid), vec![(0, 0, 0)]);
        // 죽으면 던진 사람 playerKills
        srv.players[v].hurt_time = 0;
        splash(&mut srv, &pot(16396, aeid, 1.5, 4.5, 0.5, Some(veid)));
        assert!(srv.players[v].dead);
        assert_eq!(srv.players[a].stats.get("stat.playerKills").copied(), Some(1));
    }

    /// PVP-DIFF 6: 물속을 지날 때 터지지 않고 0.8 감속 (wy.t_ V())
    #[test]
    fn potion_passes_through_water() {
        let mut srv = crate::server::test_server("pot-water", 2);
        for x in -2..6 {
            for y in 4..8 {
                for z in -2..3 {
                    crate::tick::set_block_quiet(&mut srv, x, y, z, 9 << 4);
                }
            }
        }
        let mut p = pot(16396, 0, 0.5, 5.5, 0.5, None);
        p.vx = 0.3;
        step(&mut srv, &mut p);
        assert!(!p.dead, "물에서 안 터짐");
        assert!(p.in_water);
        assert!((p.x - 0.8).abs() < 1e-9);
        assert!((p.vx - 0.3 * 0.8).abs() < 1e-9, "vx {}", p.vx);
        assert!((p.vy - (-0.05)).abs() < 1e-9, "vy {}", p.vy);
        // 물 밖(공중)은 0.99
        let mut q = pot(16396, 0, 0.5, 12.5, 0.5, None);
        q.vx = 0.3;
        step(&mut srv, &mut q);
        assert!(!q.in_water && (q.vx - 0.3 * 0.99).abs() < 1e-9);
    }

    /// PVP-DIFF 9: 충돌 상자 없는 블록(키 큰 풀)에서 깨진다, 네더 포탈은 지나간다
    #[test]
    fn potion_breaks_on_grass_not_portal() {
        let mut srv = crate::server::test_server("pot-grass", 2);
        // 키 큰 풀 (31:1) 한 칸
        crate::tick::set_block_quiet(&mut srv, 1, 5, 0, (31 << 4) | 1);
        let mut p = pot(16396, 0, 0.5, 5.5, 0.5, None);
        p.vx = 1.0;
        step(&mut srv, &mut p);
        assert!(p.dead, "풀에서 깨짐");
        crate::tick::set_block_quiet(&mut srv, 1, 5, 0, 90 << 4);
        let mut q = pot(16396, 0, 0.5, 5.5, 0.5, None);
        q.vx = 1.0;
        step(&mut srv, &mut q);
        assert!(!q.dead, "포탈은 지나감");
        assert!((q.x - 1.5).abs() < 1e-9);
    }

    /// PVP-DIFF 10: 관전자는 못 맞히고 효과도 없음, 보트는 맞힌다
    #[test]
    fn potion_targets_like_wy() {
        let mut srv = crate::server::test_server("pot-targets", 2);
        let (s, _rs) = add(&mut srv, 2.0, 0.5);
        srv.players[s].mode = 3;
        let mut p = pot(16396, 0, 0.5, 4.8, 0.5, None);
        p.vx = 1.0;
        step(&mut srv, &mut p);
        assert!(!p.dead, "관전자를 지나감");
        // 관전자 옆에서 터져도 효과 없음
        splash(&mut srv, &pot(16396, 0, 2.0, 4.5, 0.5, None));
        assert_eq!(srv.players[s].health, 20.0);
        let b = crate::boat::spawn_at(&mut srv, 6.0, 4.0, 0.5);
        let mut q = pot(16396, 0, 4.5, 4.3, 0.5, None);
        q.vx = 1.0;
        step(&mut srv, &mut q);
        assert!(q.dead, "보트(eid {b})에서 깨짐");
    }

    /// PVP-DIFF 11: 영향 상자는 물약 상자를 (4,2,4) 넓힌 것 — 위로 2.25 (발 높이 차 2.2 인 플레이어도 상자 안)
    #[test]
    fn splash_box_is_grown_potion_box() {
        let mut srv = crate::server::test_server("pot-box", 2);
        let (v, _rv) = add(&mut srv, 0.5, 0.5);
        srv.players[v].y = 6.2;
        // 플레이어 상자 6.2..8.0, 물약 y 4.0: 옛 상자(y+2 = 6.0)면 밖, 정품(+2.25)이면 안, 거리² 4.84 < 16
        splash(&mut srv, &pot(16396, 0, 0.5, 4.0, 0.5, None));
        assert!(srv.players[v].health < 20.0);
    }

    fn s28_count(rx: &std::sync::mpsc::Receiver<crate::conn::Msg>) -> usize {
        let mut n = 0;
        while let Ok(m) = rx.try_recv() {
            if let crate::conn::Msg::Packet(b) = m {
                if b[0] == 0x28 && i32::from_be_bytes([b[1], b[2], b[3], b[4]]) == 2002 {
                    n += 1;
                }
            }
        }
        n
    }

    /// PVP-DIFF 16: 2002 는 64칸 안에만
    #[test]
    fn splash_effect_only_within_64() {
        let mut srv = crate::server::test_server("pot-2002", 2);
        let (_n, rn) = add(&mut srv, 30.0, 0.5);
        let (_f, rf) = add(&mut srv, 70.0, 0.5);
        splash(&mut srv, &pot(16396, 0, 0.5, 4.0, 0.5, None));
        assert_eq!(s28_count(&rn), 1);
        assert_eq!(s28_count(&rf), 0);
    }

    /// 1.12.2 서버: 투척 물약 깨짐은 1.8 데미지가 아니라 정품 색 — 치유(즉시) = 2007, 독 = 2002, data = aki.c 색.
    /// 1.8.9 서버는 그대로 2002 + 데미지
    #[test]
    fn splash_break_event_is_color_on_1122() {
        fn s28(rx: &std::sync::mpsc::Receiver<crate::conn::Msg>) -> Vec<(i32, i32)> {
            let mut v = Vec::new();
            while let Ok(m) = rx.try_recv() {
                if let crate::conn::Msg::Packet(b) = m {
                    if b[0] == 0x28 {
                        v.push((i32::from_be_bytes([b[1], b[2], b[3], b[4]]), i32::from_be_bytes([b[13], b[14], b[15], b[16]])));
                    }
                }
            }
            v
        }
        let col12 = |name: &str| {
            let mut tag = crate::nbt::Compound::default();
            tag.set("Potion", crate::nbt::Tag::Str(format!("minecraft:{name}")));
            let mut it = crate::proto::Item::new(438, 1, 0);
            it.tag = Some(tag);
            crate::v1122::cloud::item_color(&it)
        };
        let (heal, poison) = (col12("healing"), col12("poison"));
        // 효과 색 (uz 치유 16262179 · 독 5149489) 하나뿐이라 그 색이어야
        let one = |id| crate::v1122::cloud::potion_color(&[crate::potion::Effect { id, amp: 0, dur: 1, ambient: false, particles: true }]);
        assert_eq!((heal, poison), (one(6), one(19)));
        assert!(heal != 0 && poison != 0 && heal != poison);

        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut srv = crate::server::test_server("pot-2007", 2);
        let (_n, rn) = add(&mut srv, 30.0, 0.5);
        splash(&mut srv, &pot(16389, 0, 0.5, 4.0, 0.5, None)); // 투척 치유
        let got_heal = s28(&rn);
        // 손에서 던진 것처럼 아이템(1.8 꼴)을 든 투척 독
        let mut p = pot(16388, 0, 0.5, 4.0, 0.5, None);
        p.item = Some(crate::proto::Item::new(373, 1, 16388));
        splash(&mut srv, &p);
        let got_poison = s28(&rn);
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        assert_eq!(got_heal, vec![(2007, heal)]);
        assert_eq!(got_poison, vec![(2002, poison)]);

        let mut srv = crate::server::test_server("pot-2002-189", 2);
        let (_n, rn) = add(&mut srv, 30.0, 0.5);
        splash(&mut srv, &pot(16389, 0, 0.5, 4.0, 0.5, None));
        assert_eq!(s28(&rn), vec![(2002, 16389)]);
    }

    /// PVP-DIFF 12: CustomPotionEffects 가 있으면 그것 (meta 0 이어도), 빈 목록이면 효과 없음
    #[test]
    fn splash_uses_custom_effects() {
        use crate::nbt::{Compound, Tag};
        let mut srv = crate::server::test_server("pot-nbt", 2);
        let (v, _rv) = add(&mut srv, 0.5, 0.5);
        let veid = srv.players[v].eid;
        let mut e = Compound::default();
        e.set("Id", Tag::Byte(1));
        e.set("Amplifier", Tag::Byte(1));
        e.set("Duration", Tag::Int(400));
        let mut tag = Compound::default();
        tag.set("CustomPotionEffects", Tag::List(10, vec![Tag::Compound(e)]));
        let mut it = crate::proto::Item::new(373, 1, 16384);
        it.tag = Some(tag);
        let mut p = pot(16384, 0, 0.5, 4.5, 0.5, Some(veid));
        p.item = Some(it.clone());
        splash(&mut srv, &p);
        assert_eq!(crate::potion::amplifier(veid, 1), Some(1), "신속 II");
        let mut empty = it;
        empty.tag.as_mut().unwrap().set("CustomPotionEffects", Tag::List(10, vec![]));
        let mut q = pot(16396, 0, 0.5, 4.5, 0.5, Some(veid));
        q.item = Some(empty);
        splash(&mut srv, &q);
        assert_eq!(srv.players[v].health, 20.0, "빈 목록이면 meta(피해) 무시");
    }

    /// PVP-DIFF 4: 즉시 치유·피해는 정수 (정품 (int)(세기 × 기본 + 0.5))
    #[test]
    fn instant_amounts_round_like_pd() {
        // 스플래시 치유 II (8) 를 세기 0.62 에서: 정품 +5 (우리 옛 값 4.96)
        assert_eq!(heal_amount(1, 0.62), 5.0);
        assert_eq!(heal_amount(0, 1.0), 4.0);
        assert_eq!(heal_amount(1, 0.1), 1.0);
        assert_eq!(heal_amount(0, 0.1), 0.0);
        // 피해 II (12) 0.7 → 8.9 → 8, 피해 I 0.75 → 5.0 → 5
        assert_eq!(harm_amount(1, 0.7), 8.0);
        assert_eq!(harm_amount(0, 0.75), 5.0);
        assert_eq!(harm_amount(0, 0.74), 4.0);
    }
}
