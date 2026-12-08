//! 점화된 TNT (정품 vj EntityTNTPrimed, S0E 50). 폭발은 mob/explode.rs 를 그대로 쓴다.
//!
//! - 블록 46 이 전원을 받거나(ake.c/ake.a), 부싯돌·디스펜서로 점화되면 80틱 뒤 폭발.
//! - 중력 0.04, 공기저항 0.98, 땅에 닿으면 vx·vz 0.7, vy -0.5 (vj.t_).
//! - 폭발: 크기 4.0, 불 없음, 블록 부숨 (vj.l → World.newExplosion(..., 4.0, true)).
//! - 연쇄: 폭발에 휩쓸린 TNT 블록은 10..30틱 뒤에 터진다 (ake.a(adm,cj,alz,adi)).
//! - 불·불화살 점화: 불이 옆에 있으면 점화. 불화살은 화살 쪽에 연결이 없어 미확인.

use crate::mob::explode;
use crate::mob::rand::JRand;
use crate::proto::Out;
use crate::server::{angle, Server};
use std::cell::RefCell;

pub struct Tnt {
    pub eid: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub fuse: i32,
    pub on_ground: bool,
    pub removed: bool,
    sent: (i32, i32, i32),
    sent_vel: bool,
}

thread_local! {
    static TNTS: RefCell<Vec<Tnt>> = const { RefCell::new(Vec::new()) };
}

/// 차원 바꿀 때 불붙은 TNT 목록을 맞바꾼다 (dim::swap_in)
#[derive(Default)]
pub struct Stash(Vec<Tnt>);
pub fn swap_dim(s: &mut Stash) {
    TNTS.with(|t| std::mem::swap(&mut *t.borrow_mut(), &mut s.0));
}

fn next_eid(srv: &mut Server) -> i32 {
    // 플레이어(1..)·아이템(1_000_000..)·몹(100_000_000..) 과 안 겹치게
    let mut e = 200_000_000 + srv.tick as i32 * 8;
    while TNTS.with(|t| t.borrow().iter().any(|x| x.eid == e)) {
        e += 1;
    }
    e
}

fn vel(v: f64) -> i16 {
    (v.clamp(-3.9, 3.9) * 8000.0) as i16
}

fn spawn_packet(t: &Tnt) -> Out {
    let mut o = Out::id(0x0E);
    o.varint(t.eid).u8(50).i32((t.x * 32.0).floor() as i32).i32((t.y * 32.0).floor() as i32).i32((t.z * 32.0).floor() as i32).i8(0).i8(0).i32(0);
    o
}

pub fn spawn(srv: &mut Server, x: f64, y: f64, z: f64, fuse: i32) {
    let eid = next_eid(srv);
    let a = srv.randf() as f64 * std::f64::consts::TAU;
    let t = Tnt {
        eid,
        x,
        y,
        z,
        vx: -a.sin() * 0.02,
        vy: 0.2,
        vz: -a.cos() * 0.02,
        fuse,
        on_ground: false,
        removed: false,
        sent: (i32::MIN, 0, 0),
        sent_vel: false,
    };
    srv.broadcast(spawn_packet(&t));
    TNTS.with(|v| v.borrow_mut().push(t));
}

pub fn send_all_to(srv: &Server, i: usize) {
    TNTS.with(|v| {
        for t in v.borrow().iter() {
            srv.players[i].conn.send(spawn_packet(t));
            let mut p = Out::id(0x18);
            p.varint(t.eid).i32((t.x * 32.0).floor() as i32).i32((t.y * 32.0).floor() as i32).i32((t.z * 32.0).floor() as i32).i8(0).i8(0).bool(t.on_ground);
            srv.players[i].conn.send(p);
        }
    });
}

/// 블록 46 이 점화됐는가 (ake.c / ake.a)
pub fn ignite(srv: &mut Server, x: i32, y: i32, z: i32) -> bool {
    if srv.world.get(x, y, z) >> 4 != 46 {
        return false;
    }
    crate::tick::set_block(srv, x, y, z, 0);
    spawn(srv, x as f64 + 0.5, y as f64, z as f64 + 0.5, 80);
    // game.tnt.primed (ake.a)
    let mut o = Out::id(0x29);
    o.string("game.tnt.primed").i32((x * 8) as i32).i32((y * 8) as i32).i32((z * 8) as i32).f32(1.0).u8(63);
    srv.broadcast(o);
    true
}

/// ake.a(adm, cj, alz(explode), pr) explode: 불붙은 TNT + game.tnt.primed (블록은 이미 바뀌어 있다 — 불이 태운 경우)
pub fn prime_at(srv: &mut Server, x: i32, y: i32, z: i32) {
    spawn(srv, x as f64 + 0.5, y as f64, z as f64 + 0.5, 80);
    let mut o = Out::id(0x29);
    o.string("game.tnt.primed").i32((x * 8) as i32).i32((y * 8) as i32).i32((z * 8) as i32).f32(1.0).u8(63);
    srv.broadcast(o);
}

fn solid(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    let r = crate::block::row(srv.world.get(x, y, z) >> 4);
    r.blocks_move && !r.liquid
}

fn collides(srv: &Server, x: f64, y: f64, z: f64) -> bool {
    let hw = 0.49;
    let h = 0.98;
    let (x0, x1) = ((x - hw).floor() as i32, (x + hw - 1e-7).floor() as i32);
    let (y0, y1) = (y.floor() as i32, (y + h - 1e-7).floor() as i32);
    let (z0, z1) = ((z - hw).floor() as i32, (z + hw - 1e-7).floor() as i32);
    for bx in x0..=x1 {
        for by in y0..=y1 {
            for bz in z0..=z1 {
                if solid(srv, bx, by, bz) {
                    return true;
                }
            }
        }
    }
    false
}

pub fn tick(srv: &mut Server) {
    let mut list = TNTS.with(|v| std::mem::take(&mut *v.borrow_mut()));
    let mut gone = Vec::new();
    let mut booms = Vec::new();
    for t in list.iter_mut() {
        t.fuse -= 1;
        if t.fuse <= 0 {
            t.removed = true;
            booms.push((t.eid, t.x, t.y + 0.98 / 16.0, t.z));
            continue;
        }
        // vj.t_
        t.vy -= 0.04;
        let ny = t.y + t.vy;
        if collides(srv, t.x, ny, t.z) {
            if t.vy < 0.0 {
                t.y = ny.floor() + 1.0;
                t.on_ground = true;
            }
            t.vy = 0.0;
        } else {
            t.y = ny;
            t.on_ground = false;
        }
        let nx = t.x + t.vx;
        if collides(srv, nx, t.y, t.z) {
            t.vx = 0.0;
        } else {
            t.x = nx;
        }
        let nz = t.z + t.vz;
        if collides(srv, t.x, t.y, nz) {
            t.vz = 0.0;
        } else {
            t.z = nz;
        }
        t.vx *= 0.98;
        t.vy *= 0.98;
        t.vz *= 0.98;
        if t.on_ground {
            t.vx *= 0.7;
            t.vz *= 0.7;
            t.vy *= -0.5;
        }
        if t.y < -64.0 {
            t.removed = true;
        }
    }
    // 폭발 + 연쇄 TNT
    for (eid, x, y, z) in booms {
        // 연쇄: 폭발에 휩쓸리는 TNT 블록은 10..30틱 뒤 (ake.a(adm,cj,alz,adi))
        let mut rng = JRand::new(srv.mobs.rng().next_long());
        let blocks = explode::affected(&srv.world, &mut rng, x, y, z, 4.0);
        let mut chain = Vec::new();
        for &p in &blocks {
            if srv.world.get(p.0, p.1, p.2) >> 4 == 46 {
                chain.push(p);
            }
        }
        // ---- mods v6 서버 ---- EXPLOSION PRE 를 듣는 모드가 있으면 그 모드가 남긴 칸 목록에 든 TNT 만 잇는다 (막았으면 없음)
        let v6 = crate::v5::event::wants(srv, crate::v5::event::kind::EXPLOSION, crate::v5::event::PRE);
        crate::v5::event::set_boom("PrimedTnt"); // ---- mods v6 서버 ----
        let kept = explode::explode(srv, Some(eid), x, y, z, 4.0, true);
        if v6 {
            chain.retain(|p| kept.contains(p));
        }
        for (bx, by, bz) in chain {
            if srv.world.get(bx, by, bz) >> 4 == 46 {
                crate::tick::set_block(srv, bx, by, bz, 0);
            }
            let fuse = (srv.rand() % 20) as i32 + 10;
            spawn(srv, bx as f64 + 0.5, by as f64, bz as f64 + 0.5, fuse);
        }
    }
    // 보내기
    for t in list.iter_mut() {
        if t.removed {
            gone.push(t.eid);
            continue;
        }
        let pos = ((t.x * 32.0).floor() as i32, (t.y * 32.0).floor() as i32, (t.z * 32.0).floor() as i32);
        if pos != t.sent || !t.sent_vel {
            t.sent = pos;
            t.sent_vel = true;
            let mut p = Out::id(0x18);
            p.varint(t.eid).i32(pos.0).i32(pos.1).i32(pos.2).i8(angle(0.0)).i8(0).bool(t.on_ground);
            srv.broadcast(p);
            let mut v = Out::id(0x12);
            v.varint(t.eid).i16(vel(t.vx)).i16(vel(t.vy)).i16(vel(t.vz));
            srv.broadcast(v);
        }
    }
    list.retain(|t| !t.removed);
    let mut cur = TNTS.with(|v| std::mem::take(&mut *v.borrow_mut()));
    cur.extend(list);
    TNTS.with(|v| *v.borrow_mut() = cur);
    if !gone.is_empty() {
        let mut d = Out::id(0x13);
        d.varint(gone.len() as i32);
        for g in gone {
            d.varint(g);
        }
        srv.broadcast(d);
    }
}

pub fn count() -> usize {
    TNTS.with(|v| v.borrow().len())
}

/// 센서(압력판)용 위치 목록
pub fn list() -> Vec<(f64, f64, f64)> {
    TNTS.with(|v| v.borrow().iter().map(|t| (t.x, t.y, t.z)).collect())
}
