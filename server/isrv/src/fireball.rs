//! 화염구 (ws EntityFireball · wu EntityLargeFireball 가스트 · ww EntitySmallFireball 블레이즈) — rs-dim 레인.
//! 차원마다 따로 (dim.rs `Here.fireballs`). 저장 안 함 (정품은 청크에 "Fireball"/"SmallFireball" 로 남긴다 — 다른 점).
//! 추적: S0E 63/64 (자료 = 쏜 쪽 eid, 가속 ×8000), 10틱마다 S18 (EntityTracker: 64칸·10틱·속도 없음).

use crate::mob::phys::DVec3;
use crate::mob::rand::JRand;
use crate::proto::Out;
use crate::server::Server;

static NEXT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(310_000_000);

#[derive(Clone, Debug)]
pub struct Fireball {
    pub eid: i32,
    pub small: bool,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    /// ws.b/c/d acceleration
    pub ax: f64,
    pub ay: f64,
    pub az: f64,
    /// ws.a shootingEntity
    pub shooter: Option<i32>,
    pub shooter_player: bool,
    /// ws.as ticksInAir
    pub air: i32,
    /// wu.e explosionPower
    pub power: i32,
    yaw: f32,
    pitch: f32,
    rng: JRand,
    life: i32,
    dead: bool,
    watchers: std::collections::HashSet<i32>,
}

impl Fireball {
    fn half(&self) -> f64 {
        if self.small {
            0.3125 / 2.0
        } else {
            0.5
        }
    }
    fn h(&self) -> f64 {
        if self.small {
            0.3125
        } else {
            1.0
        }
    }
    pub fn bb(&self) -> crate::mob::phys::Aabb {
        let r = self.half();
        crate::mob::phys::Aabb::new(self.x - r, self.y, self.z - r, self.x + r, self.y + self.h(), self.z + r)
    }
}

/// ws(adm, x, y, z, ax, ay, az): 쏜 쪽 없이 그 자리에서, 가속은 그대로 길이 0.1 (가우스 없음) — 발사기 화염구 ww (kb zy.bL)
pub fn spawn_free(srv: &mut Server, small: bool, pos: (f64, f64, f64), accel: (f64, f64, f64), seed: i64) {
    let (ax, ay, az) = accel;
    let d = (ax * ax + ay * ay + az * az).sqrt() as f32 as f64;
    let f = Fireball {
        eid: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        small,
        x: pos.0,
        y: pos.1,
        z: pos.2,
        vx: 0.0,
        vy: 0.0,
        vz: 0.0,
        ax: ax / d * 0.1,
        ay: ay / d * 0.1,
        az: az / d * 0.1,
        shooter: None,
        shooter_player: false,
        air: 0,
        power: 1,
        yaw: 0.0,
        pitch: 0.0,
        rng: JRand::new(seed),
        life: 0,
        dead: false,
        watchers: Default::default(),
    };
    srv.dims.here.fireballs.push(f);
}

/// ws(adm, pr, ax, ay, az): 쏜 몹 자리에서, 가속에 가우스 ×0.4 를 더하고 길이 0.1 로. 그 뒤 쏜 쪽이 자리를 고친다
pub fn spawn(srv: &mut Server, by: i32, small: bool, pos: (f64, f64, f64), accel: (f64, f64, f64), power: i32, seed: i64) {
    let mut rng = JRand::new(seed);
    let (mut ax, mut ay, mut az) = accel;
    ax += rng.next_gaussian() * 0.4;
    ay += rng.next_gaussian() * 0.4;
    az += rng.next_gaussian() * 0.4;
    let d = (ax * ax + ay * ay + az * az).sqrt() as f32 as f64;
    let f = Fireball {
        eid: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        small,
        x: pos.0,
        y: pos.1,
        z: pos.2,
        vx: 0.0,
        vy: 0.0,
        vz: 0.0,
        ax: ax / d * 0.1,
        ay: ay / d * 0.1,
        az: az / d * 0.1,
        shooter: Some(by),
        shooter_player: false,
        air: 0,
        power,
        yaw: 0.0,
        pitch: 0.0,
        rng,
        life: 0,
        dead: false,
        watchers: Default::default(),
    };
    srv.dims.here.fireballs.push(f);
}

fn spawn_packet(f: &Fireball) -> Out {
    let mut o = Out::id(0x0E);
    let ang = |v: f32| (v * 256.0 / 360.0) as i32 as i8;
    o.varint(f.eid).u8(if f.small { 64 } else { 63 });
    o.i32((f.x * 32.0).floor() as i32).i32((f.y * 32.0).floor() as i32).i32((f.z * 32.0).floor() as i32).i8(ang(f.pitch)).i8(ang(f.yaw));
    let data = f.shooter.unwrap_or(0).max(1);
    o.i32(data);
    o.i16((f.ax * 8000.0) as i16).i16((f.ay * 8000.0) as i16).i16((f.az * 8000.0) as i16);
    o
}

/// 이 차원 화염구 (eid, 상자) — 화살이 맞히는 후보 (큰 것만: ww.ad() = false)
pub fn boxes(srv: &Server) -> Vec<(i32, crate::mob::phys::Aabb)> {
    srv.dims.here.fireballs.iter().filter(|f| !f.small && !f.dead).map(|f| (f.eid, f.bb())).collect()
}

pub fn is_fireball(srv: &Server, eid: i32) -> bool {
    srv.dims.here.fireballs.iter().any(|f| f.eid == eid && !f.small)
}

/// ws.a(ow, float): 엔티티가 친 화염구 — 그 엔티티 시선 방향으로 (가속 = 시선 × 0.1), 쏜 쪽이 그 엔티티
pub fn deflect(srv: &mut Server, eid: i32, by: i32, by_player: bool, look: (f64, f64, f64)) -> bool {
    let Some(f) = srv.dims.here.fireballs.iter_mut().find(|f| f.eid == eid && !f.small) else { return false };
    f.vx = look.0;
    f.vy = look.1;
    f.vz = look.2;
    f.ax = look.0 * 0.1;
    f.ay = look.1 * 0.1;
    f.az = look.2 * 0.1;
    f.shooter = Some(by);
    f.shooter_player = by_player;
    // 모양이 바뀌었으니 다시 보낸다 (정품: setBeenAttacked → 다음 추적에서 속도)
    let o = spawn_packet(f);
    let ids: Vec<i32> = f.watchers.iter().copied().collect();
    let mut d = Out::id(0x13);
    d.varint(1).varint(eid);
    for p in &srv.players {
        if ids.contains(&p.eid) {
            p.conn.send_raw(d.0.clone());
            p.conn.send_raw(o.0.clone());
        }
    }
    true
}

/// 플레이어 시선 (pk.ap getLookVec — 머리 방향)
pub fn player_look(srv: &Server, i: usize) -> (f64, f64, f64) {
    let p = &srv.players[i];
    let (yaw, pitch) = (p.yaw, p.pitch);
    let f = crate::mob::phys::mc_cos(-yaw * 0.017453292 - std::f32::consts::PI);
    let f1 = crate::mob::phys::mc_sin(-yaw * 0.017453292 - std::f32::consts::PI);
    let f2 = -crate::mob::phys::mc_cos(-pitch * 0.017453292);
    let f3 = crate::mob::phys::mc_sin(-pitch * 0.017453292);
    ((f1 * f2) as f64, f3 as f64, (f * f2) as f64)
}

/// pk.f(pitch, yaw) getVectorForRotation
pub fn look_of(pitch: f32, yaw: f32) -> (f64, f64, f64) {
    let f = crate::mob::phys::mc_cos(-yaw * 0.017453292 - std::f32::consts::PI);
    let f1 = crate::mob::phys::mc_sin(-yaw * 0.017453292 - std::f32::consts::PI);
    let f2 = -crate::mob::phys::mc_cos(-pitch * 0.017453292);
    let f3 = crate::mob::phys::mc_sin(-pitch * 0.017453292);
    ((f1 * f2) as f64, f3 as f64, (f * f2) as f64)
}

/// C02 때리기가 화염구면 되받아치기 (tick.rs use_entity)
pub fn use_entity(srv: &mut Server, i: usize, target: i32, action: i32) -> bool {
    if !srv.dims.here.fireballs.iter().any(|f| f.eid == target) {
        return false;
    }
    if action == 1 && !srv.players[i].spectator() {
        let look = player_look(srv, i);
        let eid = srv.players[i].eid;
        deflect(srv, target, eid, true, look);
    }
    true
}

pub fn tick(srv: &mut Server) {
    let mut list = std::mem::take(&mut srv.dims.here.fireballs);
    for f in list.iter_mut() {
        step(srv, f);
    }
    for f in list.iter().filter(|f| f.dead) {
        let mut d = Out::id(0x13);
        d.varint(1).varint(f.eid);
        for p in &srv.players {
            if f.watchers.contains(&p.eid) {
                p.conn.send_raw(d.0.clone());
            }
        }
    }
    list.retain(|f| !f.dead);
    list.append(&mut srv.dims.here.fireballs);
    srv.dims.here.fireballs = list;
}

fn step(srv: &mut Server, f: &mut Fireball) {
    // ws.t_: 쏜 쪽이 죽었거나 청크가 안 올라와 있으면 사라짐
    let shooter_dead = f.shooter.is_some_and(|s| !srv.players.iter().any(|p| p.eid == s && !p.dead) && !srv.mobs.list.iter().any(|m| m.eid == s && !m.removed));
    let loaded = srv.world.chunks.contains_key(&((f.x.floor() as i32) >> 4, (f.z.floor() as i32) >> 4));
    if shooter_dead || !loaded || f.y < -64.0 {
        f.dead = true;
        return;
    }
    f.life += 1;
    f.air += 1;
    let from = (f.x, f.y, f.z);
    let mut to = (f.x + f.vx, f.y + f.vy, f.z + f.vz);
    let block = crate::bow::ray_blocks_as(srv, from, to, true);
    if let Some((_, q)) = block {
        to = q;
    }
    // 엔티티: 상자 + 이동 + 1 과 겹치는 ad() 인 것 (쏜 쪽은 25틱 뒤부터), 0.3 넓힌 상자와 선분 교점이 가장 가까운 것
    let bb = f.bb().expand_towards(f.vx, f.vy, f.vz).grow(1.0, 1.0, 1.0);
    let mut best: Option<(Hit, f64)> = None;
    let mut consider = |h: Hit, eid: i32, b: crate::mob::phys::Aabb| {
        if !b.intersects(&bb) || (Some(eid) == f.shooter && f.air < 25) {
            return;
        }
        let g = b.grow(0.3, 0.3, 0.3);
        if let Some(q) = crate::bow::aabb_clip((g.min.x, g.min.y, g.min.z, g.max.x, g.max.y, g.max.z), from, to) {
            let d = ((q.0 - from.0).powi(2) + (q.1 - from.1).powi(2) + (q.2 - from.2).powi(2)).sqrt();
            if best.as_ref().is_none_or(|(_, bd)| d < *bd || *bd == 0.0) {
                best = Some((h, d));
            }
        }
    };
    for (k, p) in srv.players.iter().enumerate() {
        if p.joined && !p.dead && !p.spectator() {
            consider(Hit::Player(k), p.eid, p.bb());
        }
    }
    for m in srv.mobs.list.iter().filter(|m| !m.removed) {
        consider(Hit::Mob(m.eid), m.eid, m.b.bb);
    }
    for (eid, b) in crate::end::boxes(srv) {
        consider(Hit::End(eid), eid, b);
    }
    let hit = best.map(|b| b.0).or(block.map(|(p, _)| Hit::Block(p)));
    if let Some(h) = hit {
        impact(srv, f, h);
        if f.dead {
            return;
        }
    }
    f.x += f.vx;
    f.y += f.vy;
    f.z += f.vz;
    let h = (f.vx * f.vx + f.vz * f.vz).sqrt() as f32;
    let (py, pp) = (f.yaw, f.pitch);
    f.yaw = (f.vz.atan2(f.vx) * 180.0 / std::f64::consts::PI) as f32 + 90.0;
    f.pitch = ((h as f64).atan2(f.vy) * 180.0 / std::f64::consts::PI) as f32 - 90.0;
    let (mut pp, mut py) = (pp, py);
    while f.pitch - pp < -180.0 {
        pp -= 360.0;
    }
    while f.pitch - pp >= 180.0 {
        pp += 360.0;
    }
    while f.yaw - py < -180.0 {
        py -= 360.0;
    }
    while f.yaw - py >= 180.0 {
        py += 360.0;
    }
    f.pitch = pp + (f.pitch - pp) * 0.2;
    f.yaw = py + (f.yaw - py) * 0.2;
    let bx = f.x.floor() as i32;
    let by = f.y.floor() as i32;
    let bz = f.z.floor() as i32;
    let water = matches!(srv.world.get(bx, by, bz) >> 4, 8 | 9);
    let fr = if water { 0.8f32 } else { 0.95f32 } as f64;
    f.vx += f.ax;
    f.vy += f.ay;
    f.vz += f.az;
    f.vx *= fr;
    f.vy *= fr;
    f.vz *= fr;
    // 추적
    let (cx, cz) = (bx >> 4, bz >> 4);
    let mut tp = Out::id(0x18);
    let ang = |v: f32| (v * 256.0 / 360.0) as i32 as i8;
    tp.varint(f.eid).i32((f.x * 32.0).floor() as i32).i32((f.y * 32.0).floor() as i32).i32((f.z * 32.0).floor() as i32).i8(ang(f.yaw)).i8(ang(f.pitch)).bool(false);
    for p in &srv.players {
        let r = 64f64.min((p.view * 16 - 16).max(16) as f64);
        let near = p.joined && (p.x - f.x).abs() <= r && (p.z - f.z).abs() <= r && p.sent.contains(&(cx, cz));
        if near && f.watchers.insert(p.eid) {
            p.conn.send(spawn_packet(f));
        } else if near && f.life % 10 == 0 {
            p.conn.send_raw(tp.0.clone());
        } else if !near && f.watchers.remove(&p.eid) {
            let mut d = Out::id(0x13);
            d.varint(1).varint(f.eid);
            p.conn.send(d);
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Hit {
    Player(usize),
    Mob(i32),
    End(i32),
    Block((i32, i32, i32)),
}

fn shooter_pos(srv: &Server, f: &Fireball) -> Option<DVec3> {
    let s = f.shooter?;
    srv.players.iter().find(|p| p.eid == s).map(|p| DVec3::new(p.x, p.y, p.z)).or_else(|| srv.mobs.list.iter().find(|m| m.eid == s).map(|m| m.b.pos))
}

fn shooter_kind(srv: &Server, f: &Fireball) -> Option<crate::mob::Kind> {
    let s = f.shooter?;
    srv.mobs.list.iter().find(|m| m.eid == s).map(|m| m.kind)
}

/// wu.a / ww.a onImpact
fn impact(srv: &mut Server, f: &mut Fireball, h: Hit) {
    let dmg = if f.small { 5.0 } else { 6.0 };
    let from = shooter_pos(srv, f).unwrap_or(DVec3::new(f.x, f.y, f.z));
    let kind = shooter_kind(srv, f);
    let mut ok = false;
    // 넉백 S12 는 폭발(S27) 뒤에 (정품 트래커는 틱 끝에 보낸다)
    let mut s12: Option<(usize, DVec3)> = None;
    match h {
        Hit::Player(k) => {
            // ow.a(ws, pk) "fireball" (간접, 난이도 배율 없음 — 직접 엔티티가 화염구)
            let name = srv.players[k].name.clone();
            let by = match kind {
                Some(k) => format!("{{\"translate\":\"{}\"}}", k.lang()),
                None => "{\"translate\":\"entity.Fireball.name\"}".into(),
            };
            let json = format!("{{\"translate\":\"death.attack.fireball\",\"with\":[\"{name}\",{by}]}}");
            let prev = srv.players[k].vel;
            let res = crate::tick::hurt_ex(srv, k, dmg, &json, true);
            ok = res.is_some();
            // pr.a(pk, float, double, double): 맞기 전 속도의 절반 + 0.4 (무적 틱 안 「더 센 타격」만이면 flag=false 라 넉백 없음).
            // 방향은 출처 엔티티 = 화염구 자신 (ow.a(ws, pk).j() — 쏜 몹 자리가 아니다). 속도는 서버에도 남는다
            if let Some(true) = res {
                let p = &srv.players[k];
                let (dx, dz) = (f.x - p.x, f.z - p.z);
                let kb = crate::v1122::combat::player_hurt_knockback(srv, k, prev, dx, dz, &mut || f.rng.next_double());
                srv.players[k].vel = kb;
                // S12 는 정품에서 트래커가 틱 끝에 보낸다 — 폭발(S27) 뒤에 보내야 클라가 밀기를 더하지 않는다
                s12 = Some((k, kb));
            }
            if ok && f.small {
                // ww: 불 면역이 아니면 5초
                let p = &mut srv.players[k];
                if p.fire < 100 {
                    p.fire = 100;
                }
            }
        }
        Hit::Mob(e) => {
            // vr.a: 플레이어가 친 큰 화염구는 가스트에게 1000
            let ghast = srv.mobs.list.iter().any(|m| m.eid == e && m.kind == crate::mob::Kind::Ghast);
            let amount = if !f.small && ghast && f.shooter_player { 1000.0 } else { dmg };
            let src = crate::mob::living::Source::Arrow { shooter: f.shooter, player: f.shooter_player, kind };
            ok = crate::mob::living::hurt_mob(srv, e, amount, src, Some(from), None);
            // ---- isrv12b ---- 화염구로 죽였으면 m.b killing_blow = 발사체 · 직접 엔티티 fireball (return_to_sender)
            if f.shooter_player && !srv.mobs.list.iter().any(|m| m.eid == e && m.alive()) {
                if let (Some(s), Some(m)) = (f.shooter, srv.mobs.list.iter().find(|m| m.eid == e)) {
                    let d = crate::v1122::advance::Dmg { projectile: true, direct: Some(if f.small { "small_fireball" } else { "fireball" }), ..Default::default() };
                    crate::v1122::advance::queue(crate::v1122::advance::Who::Eid(s), crate::v1122::advance::Ev::Killed(crate::v1122::advance::Ent::mob(m), d));
                }
            }
            // vr.a: "fireball" 이고 j() 가 플레이어면 (super.a 결과와 상관없이) ghast 업적
            if ghast && f.shooter_player {
                if let Some(i) = f.shooter.and_then(|s| srv.players.iter().position(|p| p.eid == s)) {
                    crate::achievement::trigger(srv, i, "ghast");
                }
            }
            if ok && f.small {
                if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == e) {
                    if !crate::mob::nether::fire_immune(m) && !crate::mob::m12::fire_immune(m.kind) {
                        crate::mob::living::set_fire(m, 5);
                        m.meta_dirty = true;
                    }
                }
            }
        }
        Hit::End(e) => {
            let src = if f.shooter_player { crate::end::Src::Player { x: from.x, z: from.z } } else { crate::end::Src::Other };
            ok = crate::end::hurt(srv, e, dmg, src).unwrap_or(false);
        }
        Hit::Block(p) => {
            if f.small {
                // ww: 쏜 쪽이 몹이면 mobGriefing 일 때만, 맞은 면 너머 공기에 불
                let grief = if kind.is_some() { srv.level.rule_bool("mobGriefing") } else { true };
                if grief {
                    let side = side_of(f, p);
                    let (x, y, z) = (p.0 + side.0, p.1 + side.1, p.2 + side.2);
                    if srv.world.get(x, y, z) >> 4 == 0 {
                        crate::tick::set_block(srv, x, y, z, 51 << 4);
                    }
                }
            }
        }
    }
    let _ = ok;
    if !f.small {
        // wu: 폭발 (힘 = ExplosionPower, 불·부숨 = mobGriefing)
        let grief = srv.level.rule_bool("mobGriefing");
        crate::v5::event::set_boom("Fireball"); // ---- mods v6 서버 ----
        let blocks = crate::mob::explode::explode(srv, None, f.x, f.y, f.z, f.power as f32, grief);
        if grief {
            // Explosion.doExplosionB isFlaming: 공기 칸이고 아래가 꽉 찬 블록이면 1/3 로 불
            for (bx, by, bz) in blocks {
                if srv.world.get(bx, by, bz) >> 4 == 0 && crate::block::row(srv.world.get(bx, by - 1, bz) >> 4).opaque_cube && f.rng.next_int_n(3) == 0 {
                    crate::tick::set_block(srv, bx, by, bz, 51 << 4);
                }
            }
        }
    }
    if let Some((k, v)) = s12 {
        let c = |x: f64| (x.clamp(-3.9, 3.9) * 8000.0) as i16;
        let mut o = Out::id(0x12);
        o.varint(srv.players[k].eid).i16(c(v.x)).i16(c(v.y)).i16(c(v.z));
        srv.players[k].conn.send(o);
    }
    f.dead = true;
}

/// 맞은 블록 면 (지나온 방향의 반대) — 이동 방향 가장 큰 축
fn side_of(f: &Fireball, p: (i32, i32, i32)) -> (i32, i32, i32) {
    let c = (p.0 as f64 + 0.5, p.1 as f64 + 0.5, p.2 as f64 + 0.5);
    let (dx, dy, dz) = (f.x - c.0, f.y - c.1, f.z - c.2);
    let (ax, ay, az) = (dx.abs(), dy.abs(), dz.abs());
    if ax >= ay && ax >= az {
        (dx.signum() as i32, 0, 0)
    } else if ay >= az {
        (0, dy.signum() as i32, 0)
    } else {
        (0, 0, dz.signum() as i32)
    }
}

pub fn count(srv: &Server) -> usize {
    srv.dims.here.fireballs.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// wu.a/ww.a onImpact → pr.a(pk,float,dx,dz): 맞기 전 속도의 절반 + 0.4, 방향은 출처 엔티티 = 화염구 자신
    /// (ow.a(ws, pk).j()). 작은 화염구(폭발 없음, 피해 5)로 넉백만 본다.
    #[test]
    fn fireball_hit_knocks_player_back_from_fireball_position() {
        let mut srv = crate::server::test_server("fb-kb", 2);
        let (conn, rx) = crate::conn::Conn::test();
        let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
        p.joined = true;
        p.x = 0.5;
        p.y = 4.0;
        p.z = 0.5;
        p.on_ground = true;
        p.vel = DVec3::new(0.0, 0.0, -0.2);
        srv.players.push(p);
        let g = crate::mob::summon(&mut srv, crate::mob::Kind::Ghast, 0.5, 8.0, 5.5);
        spawn(&mut srv, g, true, (0.5, 4.0, 3.5), (0.0, 0.0, 1.0), 1, 3);
        let mut f = srv.dims.here.fireballs.pop().expect("화염구");
        f.x = 0.5;
        f.y = 4.0;
        f.z = 3.5;
        impact(&mut srv, &mut f, Hit::Player(0));
        // dz = 3.5-0.5 = 3, f = 3 → v = prev/2 + (0, 0.4, -0.4)
        let v = srv.players[0].vel;
        assert!(v.x.abs() < 1e-9, "vx {v:?}");
        assert!((v.y - 0.4).abs() < 1e-7, "vy {v:?}");
        assert!((v.z - -0.5).abs() < 1e-7, "vz {v:?}");
        assert_eq!(srv.players[0].health, 15.0, "작은 화염구 5 피해");
        assert_eq!(srv.players[0].fire, 100, "ww: 5초 불");
        let mut got = None;
        while let Ok(crate::conn::Msg::Packet(b)) = rx.try_recv() {
            if b[0] == 0x12 {
                let mut i = 1;
                while b[i] & 0x80 != 0 {
                    i += 1;
                }
                i += 1;
                let r = |j: usize| i16::from_be_bytes([b[j], b[j + 1]]) as f64 / 8000.0;
                got = Some((r(i), r(i + 2), r(i + 4)));
            }
        }
        let s = got.expect("S12");
        assert!(s.0.abs() < 1e-4 && (s.1 - 0.4).abs() < 2e-4 && (s.2 - -0.5).abs() < 2e-4, "s12 {s:?}");
    }
}
