//! 폭죽 로켓 (wt EntityFireworkRocket, zo ItemFirework) — S0E 76, DW8 = 폭죽 아이템.
//! zo.a onItemUse: 누른 자리(블록 + 커서)에 로켓, 하나 줄임 (크리에이티브 빼고).
//! wt(adm, x, y, z, zx): 비행 = 1 + Fireworks.Flight, 속도 (가우스×0.001, 0.05, 가우스×0.001),
//! 수명 = 10×비행 + rand(6) + rand(7). t_: 가로 ×1.15, 세로 +0.04, pk.d 로 옮김, 첫 틱 fireworks.launch (3.0, 1.0),
//! 수명 넘으면 상태 17(클라가 터뜨림) 뒤 없앰. 추적 lp: 64 칸·10틱·속도 갱신. 저장 안 함 (정품은 청크에 남긴다 — 다른 점).
//! 피해 없음 (1.8 폭죽은 터져도 다치게 하지 않는다).

use crate::mob::phys::Body;
use crate::mob::rand::JRand;
use crate::proto::{Item, Out};
use crate::server::Server;

static NEXT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(330_000_000);

#[derive(Clone, Debug)]
pub struct Rocket {
    pub eid: i32,
    pub b: Body,
    pub item: Item,
    /// wt.a 지난 틱 · wt.b 수명
    pub life: i32,
    pub lifetime: i32,
    yaw: f32,
    pitch: f32,
    rng: JRand,
    pub dead: bool,
    watchers: std::collections::HashSet<i32>,
}

/// zo.a(zx, wn, adm, cj, cq, float, float, float)
pub fn use_on_block(srv: &mut Server, i: usize, held: &Item, at: (f64, f64, f64)) -> bool {
    if held.id != 401 {
        return false;
    }
    let seed = srv.rand() as i64;
    launch(srv, at, held.clone(), seed);
    if !srv.players[i].creative() {
        let h = srv.players[i].inv.held;
        if let Some(it) = &mut srv.players[i].inv.main[h] {
            it.count -= 1;
            if it.count <= 0 {
                srv.players[i].inv.main[h] = None;
            }
        }
    }
    true
}

/// wt(adm, double, double, double, zx)
pub fn launch(srv: &mut Server, at: (f64, f64, f64), item: Item, seed: i64) -> i32 {
    let mut rng = JRand::new(seed);
    let mut flight = 1;
    let mut it = item;
    it.count = 1;
    if let Some(f) = it.tag.as_ref().and_then(|t| t.compound("Fireworks")) {
        flight += f.int("Flight") as i8 as i32;
    }
    let mut b = Body::new(at.0, at.1, at.2, 0.25, 0.25);
    b.vel.x = rng.next_gaussian() * 0.001;
    b.vel.z = rng.next_gaussian() * 0.001;
    b.vel.y = 0.05;
    let lifetime = 10 * flight + rng.next_int_n(6) + rng.next_int_n(7);
    let eid = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    srv.dims.here.rockets.push(Rocket { eid, b, item: it, life: 0, lifetime, yaw: 0.0, pitch: 0.0, rng, dead: false, watchers: Default::default() });
    eid
}

fn spawn_packets(r: &Rocket) -> Vec<Out> {
    let ang = |v: f32| (v * 256.0 / 360.0) as i32 as i8;
    let mut o = Out::id(0x0E);
    o.varint(r.eid).u8(76);
    o.i32((r.b.pos.x * 32.0).floor() as i32).i32((r.b.pos.y * 32.0).floor() as i32).i32((r.b.pos.z * 32.0).floor() as i32).i8(ang(r.pitch)).i8(ang(r.yaw));
    o.i32(0);
    // DW8 아이템 (형 5)
    let mut m = Out::id(0x1C);
    m.varint(r.eid).u8((5 << 5) | 8).slot(Some(&r.item)).u8(0x7F);
    let mut v = Out::id(0x12);
    v.varint(r.eid).i16(vel(r.b.vel.x)).i16(vel(r.b.vel.y)).i16(vel(r.b.vel.z));
    vec![o, m, v]
}

fn vel(v: f64) -> i16 {
    (v.clamp(-3.9, 3.9) * 8000.0) as i16
}

pub fn tick(srv: &mut Server) {
    let mut list = std::mem::take(&mut srv.dims.here.rockets);
    for r in list.iter_mut() {
        step(srv, r);
    }
    for r in list.iter().filter(|r| r.dead) {
        let mut d = Out::id(0x13);
        d.varint(1).varint(r.eid);
        for pl in &srv.players {
            if r.watchers.contains(&pl.eid) {
                pl.conn.send_raw(d.0.clone());
            }
        }
    }
    list.retain(|r| !r.dead);
    list.append(&mut srv.dims.here.rockets);
    srv.dims.here.rockets = list;
}

fn step(srv: &mut Server, r: &mut Rocket) {
    // pk.K: y < −64 면 없앰
    if r.b.pos.y < -64.0 {
        r.dead = true;
        return;
    }
    // 추적 (보는 사람 늘고 줄기 — 먼저 해야 첫 틱 소리와 상태 17 을 받는다)
    for pl in &srv.players {
        let d = ((pl.x - r.b.pos.x).powi(2) + (pl.z - r.b.pos.z).powi(2)).sqrt();
        let vis = d <= 64.0 && pl.joined;
        if vis && !r.watchers.contains(&pl.eid) {
            r.watchers.insert(pl.eid);
            for o in spawn_packets(r) {
                pl.conn.send(o);
            }
        } else if !vis && r.watchers.contains(&pl.eid) {
            r.watchers.remove(&pl.eid);
            let mut o = Out::id(0x13);
            o.varint(1).varint(r.eid);
            pl.conn.send(o);
        }
    }
    r.b.vel.x *= 1.15;
    r.b.vel.z *= 1.15;
    r.b.vel.y += 0.04;
    let (vx, vy, vz) = (r.b.vel.x, r.b.vel.y, r.b.vel.z);
    r.b.move_entity(&srv.world, vx, vy, vz);
    let h = (r.b.vel.x * r.b.vel.x + r.b.vel.z * r.b.vel.z).sqrt() as f32;
    let mut yaw = (r.b.vel.x.atan2(r.b.vel.z) * 180.0 / std::f32::consts::PI as f64) as f32;
    let mut pitch = (r.b.vel.y.atan2(h as f64) * 180.0 / std::f32::consts::PI as f64) as f32;
    while pitch - r.pitch < -180.0 {
        r.pitch -= 360.0;
    }
    while pitch - r.pitch >= 180.0 {
        r.pitch += 360.0;
    }
    while yaw - r.yaw < -180.0 {
        r.yaw -= 360.0;
    }
    while yaw - r.yaw >= 180.0 {
        r.yaw += 360.0;
    }
    pitch = r.pitch + (pitch - r.pitch) * 0.2;
    yaw = r.yaw + (yaw - r.yaw) * 0.2;
    r.pitch = pitch;
    r.yaw = yaw;
    if r.life == 0 {
        let mut o = Out::id(0x29);
        o.string("fireworks.launch").i32((r.b.pos.x * 8.0) as i32).i32((r.b.pos.y * 8.0) as i32).i32((r.b.pos.z * 8.0) as i32).f32(3.0).u8(63);
        srv.broadcast(o);
    }
    r.life += 1;
    // 클라 몫 입자 (o.D 일 때만) 의 nextGaussian 은 서버가 굴리지 않는다
    let _ = &mut r.rng;
    if r.life > r.lifetime {
        // adm.a(pk, byte 17) → S1A, 그 뒤 J()
        let mut s = Out::id(0x1A);
        s.i32(r.eid).i8(17);
        for pl in &srv.players {
            if r.watchers.contains(&pl.eid) {
                pl.conn.send_raw(s.0.clone());
            }
        }
        r.dead = true;
        return;
    }
    if r.life % 10 == 0 {
        let mut o = Out::id(0x18);
        o.varint(r.eid).i32((r.b.pos.x * 32.0).floor() as i32).i32((r.b.pos.y * 32.0).floor() as i32).i32((r.b.pos.z * 32.0).floor() as i32).i8((r.yaw * 256.0 / 360.0) as i32 as i8).i8((r.pitch * 256.0 / 360.0) as i32 as i8).bool(false);
        let mut v = Out::id(0x12);
        v.varint(r.eid).i16(vel(r.b.vel.x)).i16(vel(r.b.vel.y)).i16(vel(r.b.vel.z));
        for pl in &srv.players {
            if r.watchers.contains(&pl.eid) {
                pl.conn.send_raw(o.0.clone());
                pl.conn.send_raw(v.0.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 비행 2 로켓: 수명 = 30 + rand(6) + rand(7), 그동안 위로 날다 사라진다
    #[test]
    fn rocket_flies_and_expires() {
        let mut srv = crate::server::test_server("firework", 2);
        let mut it = Item::new(401, 1, 0);
        let mut f = crate::nbt::Compound::new();
        f.set("Flight", crate::nbt::Tag::Byte(2));
        let mut t = crate::nbt::Compound::new();
        t.set("Fireworks", crate::nbt::Tag::Compound(f));
        it.tag = Some(t);
        launch(&mut srv, (0.5, 4.0, 0.5), it, 5);
        let lt = srv.dims.here.rockets[0].lifetime;
        let mut probe = JRand::new(5);
        probe.next_gaussian();
        probe.next_gaussian();
        assert_eq!(lt, 30 + probe.next_int_n(6) + probe.next_int_n(7));
        let mut ticks = 0;
        let mut top = 0.0;
        while !srv.dims.here.rockets.is_empty() {
            tick(&mut srv);
            ticks += 1;
            if let Some(r) = srv.dims.here.rockets.first() {
                top = r.b.pos.y;
            }
            assert!(ticks < 100);
        }
        assert_eq!(ticks, lt + 1, "수명 + 1 틱째 상태 17");
        // 세로: 0.05 에서 매 틱 +0.04 → 30 틱 넘게면 수십 칸
        assert!(top > 20.0, "높이 {top}");
    }
}
