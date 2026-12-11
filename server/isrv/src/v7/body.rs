//! mods v7 「몸」 서버 쪽 — import 모듈 `mc_srv_body` (isrv 만 링크, 클라는 트랩). docs/lanes/mods-v7.md §3.
//!
//! - 훅·`mc_server_tick` 안에서만 서버를 본다 (밖이면 -1, v5/srvent.rs 와 같은 방법).
//! - 위치·물리·좌석·탈것은 **이 모드가 등록한 몹**만. 탄 사람은 살아 있는 플레이어(관전 아님) 또는 이 모드 몹.
//! - 몹 틱 뒤 [`after_mobs`] 가 플레이어 탄 사람 자리를 좌석대로 맞추고(정품 pk.al updateRiderPosition), 바뀐 좌석을 `gesshoku:seat` 로 보낸다.
//! - C0C 는 [`steer`] 가 받는다 (mob/more2.rs steer 맨 앞 한 줄).

use super::ride::{dismount_player, frozen, rider_of, v7_mut, vehicle_of, Input, INPUTS};
use super::{phys, seat, Seat};
use crate::mob::phys::Aabb;
use crate::mob::{Extra, Mob};
use crate::proto::Out;
use crate::server::Server;
use crate::v5::run::{mem_of, slice, SState};
use wasmtime::{Caller, Linker};

const M: &str = super::MOD_SRV_BODY;

fn server<'a>(c: &mut Caller<'_, SState>) -> Option<&'a mut Server> {
    let p = c.data().srv;
    if p == 0 {
        return None;
    }
    // 안전: v5 실행기가 &mut Server 에서 얻은 주소를 훅 호출 동안만 두고, 그동안 바깥은 서버를 만지지 않는다 (v5/srvent.rs 와 같다)
    Some(unsafe { &mut *(p as *mut Server) })
}

fn finite(v: &[f64]) -> bool {
    v.iter().all(|x| x.is_finite())
}

/// 이 모드(`id`)가 등록한 살아 있는 몹인가
fn mine(m: &Mob, id: &str) -> bool {
    !m.removed && matches!(&m.x, Extra::V5(v) if v.def.name.split_once(':').is_some_and(|(a, _)| a == id))
}

fn put(mem: &mut [u8], p: i32, b: &[u8]) -> bool {
    let p = p as u32 as usize;
    match p.checked_add(b.len()).and_then(|e| mem.get_mut(p..e)) {
        Some(d) => {
            d.copy_from_slice(b);
            true
        }
        None => false,
    }
}

fn boxes(srv: &Server, bb: &Aabb, mask: i32) -> Vec<i32> {
    let mut v: Vec<i32> = Vec::new();
    if mask & 1 != 0 {
        v.extend(srv.players.iter().filter(|p| p.joined && !p.dead && p.bb().intersects(bb)).map(|p| p.eid));
    }
    if mask & 2 != 0 {
        v.extend(srv.mobs.list.iter().filter(|m| !m.removed && m.b.bb.intersects(bb)).map(|m| m.eid));
    }
    if mask & 4 != 0 {
        // 그 밖 엔티티(아이템·떨어지는 블록·화살 …)는 isrv 목록에 크기가 없다 → 0.25 상자 (EntityItem setSize(0.25, 0.25)) — 다른 종류는 미확인 근사
        v.extend(srv.entities.iter().filter(|e| !e.removed && Aabb::new(e.x - 0.125, e.y, e.z - 0.125, e.x + 0.125, e.y + 0.25, e.z + 0.125).intersects(bb)).map(|e| e.eid));
    }
    v
}

pub fn link(l: &mut Linker<SState>) {
    use crate::v5::hosttrace::HostLink;
    // pk.a(x,y,z,yaw,pitch) setPositionAndRotation — /tp 아님, 물리 안 탐
    l.host(M, "set_pos", |mut c: Caller<'_, SState>, eid: i32, x: f64, y: f64, z: f64, yaw: f32, pitch: f32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        if !finite(&[x, y, z, yaw as f64, pitch as f64]) || !(-64.0..320.0).contains(&y) || !srv.world.is_loaded((x.floor() as i32) >> 4, (z.floor() as i32) >> 4) {
            return -1;
        }
        let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid && mine(m, &id)) else { return -1 };
        // pk.a: p = s = x … A = y = yaw, B = z = pitch, prevYaw 를 ±180 안으로, b(s,t,u), b(yaw,pitch)
        m.b.set_position(x, y, z);
        m.b.prev = m.b.pos;
        let pitch = pitch.clamp(-90.0, 90.0);
        let yaw = yaw % 360.0;
        m.yaw = yaw;
        m.pitch = pitch;
        m.head_yaw = yaw;
        m.body_yaw = yaw;
        m.b.vel = crate::mob::phys::DVec3::new(0.0, 0.0, 0.0);
        0
    })
    .unwrap();
    l.host(M, "set_physics", |mut c: Caller<'_, SState>, eid: i32, flags: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        if flags < 0 || flags as u8 as i32 != flags || flags as u8 & !phys::ALL != 0 {
            return -1;
        }
        let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid && mine(m, &id)) else { return -1 };
        let Some(v) = v7_mut(m) else { return -1 };
        v.phys = flags as u8;
        if v.frozen() {
            m.b.vel = crate::mob::phys::DVec3::new(0.0, 0.0, 0.0);
            m.b.fall_distance = 0.0;
        }
        0
    })
    .unwrap();
    // pk.a(pk) mountEntity + S1B
    l.host(M, "mount", |mut c: Caller<'_, SState>, rider: i32, vehicle: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        let Some(vm) = srv.mobs.list.iter().find(|m| m.eid == vehicle && mine(m, &id) && m.alive()) else { return -1 };
        let vp = vm.b.pos;
        if let Some(r) = rider_of(srv, vehicle) {
            return if r == rider { 0 } else { -2 };
        }
        let near = |x: f64, y: f64, z: f64| (x - vp.x).powi(2) + (y - vp.y).powi(2) + (z - vp.z).powi(2) <= 64.0 * 64.0;
        if let Some(pi) = srv.players.iter().position(|p| p.eid == rider) {
            let p = &srv.players[pi];
            if !p.joined || p.dead || p.spectator() || !near(p.x, p.y, p.z) {
                return -1;
            }
            // 다른 것에 타고 있었으면 먼저 놓는다 (pk.a: this.m.l = null)
            if let Some(old) = p.vehicle {
                if srv.mobs.list.iter().any(|m| m.eid == old && matches!(m.x, Extra::V5(_))) {
                    dismount_player(srv, pi);
                } else {
                    if let Some(oi) = srv.mobs.list.iter().position(|m| m.eid == old) {
                        match srv.mobs.list[oi].kind {
                            crate::mob::Kind::Pig => crate::mob::pig::dismount(srv, oi),
                            crate::mob::Kind::Horse => crate::mob::more2::dismount_horse(srv, oi, false),
                            _ => {}
                        }
                    }
                    crate::vehicle::on_player_leave(srv, pi);
                }
            }
            srv.players[pi].vehicle = Some(vehicle);
            srv.players[pi].steer = (0.0, 0.0, false);
            let tick = srv.tick;
            INPUTS.with(|s| s.borrow_mut().insert(rider, Input { tick, ..Default::default() }));
            let mut o = Out::id(0x1B);
            o.i32(rider).i32(vehicle).u8(0);
            crate::mob::broadcast_near(srv, vp.x, vp.z, &o);
            return 0;
        }
        // 이 모드 몹이 탈 때 (mob::mount — 자리는 mob ride_sync 의 정품 식)
        let ok = srv.mobs.list.iter().any(|m| m.eid == rider && rider != vehicle && mine(m, &id) && m.alive() && near(m.b.pos.x, m.b.pos.y, m.b.pos.z));
        if !ok {
            return -1;
        }
        crate::mob::mount(srv, rider, vehicle);
        0
    })
    .unwrap();
    l.host(M, "dismount", |mut c: Caller<'_, SState>, rider: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        if let Some(pi) = srv.players.iter().position(|p| p.eid == rider) {
            let Some(v) = srv.players[pi].vehicle else { return -1 };
            if !srv.mobs.list.iter().any(|m| m.eid == v && mine(m, &id)) {
                return -1;
            }
            return if dismount_player(srv, pi) { 0 } else { -1 };
        }
        let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == rider && m.riding.is_some()) else { return -1 };
        let v = srv.mobs.list[mi].riding.unwrap();
        if !srv.mobs.list.iter().any(|m| m.eid == v && mine(m, &id)) {
            return -1;
        }
        let (x, y, z) = srv.mobs.list.iter().find(|m| m.eid == v).map(|m| (m.b.pos.x, m.b.pos.y + m.b.height as f64, m.b.pos.z)).unwrap();
        let m = &mut srv.mobs.list[mi];
        m.riding = None;
        m.b.set_position(x, y, z);
        let mut o = Out::id(0x1B);
        o.i32(rider).i32(-1).u8(0);
        crate::mob::broadcast_near(srv, x, z, &o);
        0
    })
    .unwrap();
    l.host(M, "rider", |mut c: Caller<'_, SState>, vehicle: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        rider_of(srv, vehicle).unwrap_or(-1)
    })
    .unwrap();
    // EK-01: 이 엔티티가 탄 탈것 eid (없으면 -1). 남의 몹·정품 엔티티도 읽기만 하므로 가린다 없음
    l.host(M, "vehicle", |mut c: Caller<'_, SState>, eid: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        vehicle_of(srv, eid).unwrap_or(-1)
    })
    .unwrap();
    l.host(M, "seat", |mut c: Caller<'_, SState>, vehicle: i32, x: f32, y: f32, z: f32, flags: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        if ![x, y, z].iter().all(|v| v.is_finite() && v.abs() <= 64.0) || flags < 0 || flags > seat::ALL as i32 {
            return -1;
        }
        let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == vehicle && mine(m, &id)) else { return -1 };
        let Some(v) = v7_mut(m) else { return -1 };
        let s = Some(Seat { x, y, z, flags: flags as u8 });
        if v.seat != s {
            v.seat = s;
            v.seat_dirty = true;
        }
        0
    })
    .unwrap();
    // C0C 탄 사람 입력 16 바이트
    l.host(M, "input", |mut c: Caller<'_, SState>, vehicle: i32, p: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(r) = srv.players.iter().find(|q| q.joined && q.vehicle == Some(vehicle)).map(|q| q.eid) else { return -1 };
        let now = srv.tick;
        let Some(inp) = INPUTS.with(|s| s.borrow().get(&r).copied()) else { return -1 };
        let mut b = [0u8; 16];
        b[0..4].copy_from_slice(&inp.strafe.to_le_bytes());
        b[4..8].copy_from_slice(&inp.forward.to_le_bytes());
        b[8..12].copy_from_slice(&inp.flags.to_le_bytes());
        b[12..16].copy_from_slice(&(now.saturating_sub(inp.tick).min(u32::MAX as u64) as u32).to_le_bytes());
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        if put(mem, p, &b) {
            0
        } else {
            -1
        }
    })
    .unwrap();
    // adm.b(pk, aug) getEntitiesWithinAABBExcludingEntity 의 상자 교차
    l.host(M, "overlap", |mut c: Caller<'_, SState>, x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64, mask: i32, p: i32, cap: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !finite(&[x0, y0, z0, x1, y1, z1]) || x1 < x0 || y1 < y0 || z1 < z0 || x1 - x0 > 256.0 || y1 - y0 > 256.0 || z1 - z0 > 256.0 || cap < 0 {
            return -1;
        }
        let v = boxes(srv, &Aabb::new(x0, y0, z0, x1, y1, z1), mask);
        let b: Vec<u8> = v.iter().take(cap as usize).flat_map(|e| e.to_le_bytes()).collect();
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        if !put(mem, p, &b) {
            return -1;
        }
        v.len() as i32
    })
    .unwrap();
    // pk.g(x,y,z) addVelocity (ai velocityChanged) — 플레이어는 S12
    l.host(M, "push", |mut c: Caller<'_, SState>, eid: i32, dx: f64, dy: f64, dz: f64| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !finite(&[dx, dy, dz]) {
            return -1;
        }
        let (dx, dy, dz) = (dx.clamp(-4.0, 4.0), dy.clamp(-4.0, 4.0), dz.clamp(-4.0, 4.0));
        if let Some(p) = srv.players.iter_mut().find(|p| p.eid == eid && p.joined && !p.dead) {
            if p.spectator() || p.flying || p.vehicle.is_some() {
                return -1;
            }
            p.vel = crate::mob::phys::DVec3::new(p.vel.x + dx, p.vel.y + dy, p.vel.z + dz);
            let q = |v: f64| (v.clamp(-3.9, 3.9) * 8000.0) as i16;
            let mut o = Out::id(0x12);
            o.varint(eid).i16(q(p.vel.x)).i16(q(p.vel.y)).i16(q(p.vel.z));
            p.conn.send(o);
            return 0;
        }
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid && !m.removed) {
            if frozen(m) {
                return -1;
            }
            m.b.vel = crate::mob::phys::DVec3::new(m.b.vel.x + dx, m.b.vel.y + dy, m.b.vel.z + dz);
            m.b.air_borne = true;
            m.track.velocity_changed = true;
            return 0;
        }
        -1
    })
    .unwrap();
    // adm.a(pk, aug) getCollidingBoundingBoxes 의 블록 부분
    l.host(M, "blocked", |mut c: Caller<'_, SState>, x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !finite(&[x0, y0, z0, x1, y1, z1]) || x1 < x0 || y1 < y0 || z1 < z0 || x1 - x0 > 64.0 || y1 - y0 > 64.0 || z1 - z0 > 64.0 {
            return -1;
        }
        let mut out = Vec::new();
        crate::mob::blocks::colliding_boxes(&srv.world, &Aabb::new(x0, y0, z0, x1, y1, z1), &mut out);
        let bb = Aabb::new(x0, y0, z0, x1, y1, z1);
        out.iter().any(|b| b.intersects(&bb)) as i32
    })
    .unwrap();
    l.host(M, "budget_left_us", |c: Caller<'_, SState>| -> i32 { c.data().v7.left_us() }).unwrap();
    // 내 묶음 .ogg → S29 `모드id:이름` (정품 adm.a(x,y,z,이름,vol,pitch) playSoundEffect 의 거리)
    l.host(M, "sound", |mut c: Caller<'_, SState>, np: i32, nl: i32, x: f64, y: f64, z: f64, vol: f32, pitch: f32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        let Some(name) = slice(mem, np, nl).and_then(|b| std::str::from_utf8(b).ok()).filter(|n| super::valid_sound(n)) else { return -1 };
        if !finite(&[x, y, z, vol as f64, pitch as f64]) {
            return -1;
        }
        let full = format!("{}:{name}", st.id);
        crate::mob::sound(srv, &full, x, y, z, vol.clamp(0.0, 16.0), pitch.clamp(0.0, 4.0));
        0
    })
    .unwrap();
}
