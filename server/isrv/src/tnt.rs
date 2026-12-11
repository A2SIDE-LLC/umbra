//! 점화된 TNT (정품 vj EntityTNTPrimed, S0E 50). 폭발은 mob/explode.rs 를 그대로 쓴다.
//!
//! - 블록 46 이 전원을 받거나(ake.c/ake.a), 부싯돌·디스펜서로 점화되면 80틱 뒤 폭발.
//! - 중력 0.04, 공기저항 0.98, 땅에 닿으면 vx·vz 0.7, vy -0.5 (vj.t_).
//! - 폭발: 크기 4.0, 불 없음, 블록 부숨 (vj.l → World.newExplosion(..., 4.0, true)).
//! - 연쇄: 폭발에 휩쓸린 TNT 블록은 10..30틱 뒤에 터진다 (ake.a(adm,cj,alz,adi)).
//! - 불·불화살 점화: 불이 옆에 있으면 점화. 불화살은 화살 쪽에 연결이 없어 미확인.

use crate::mob::explode;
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
    /// ---- engfix ---- vj.b tntPlacedBy (pr, vj.j() getTntPlacedBy): 점화한 산 것의 eid. 부싯돌·화염구 = 그 플레이어,
    /// 폭발 연쇄 = 그 폭발의 adi.c() getExplosivePlacedBy, 레드스톤·불·디스펜서 = None (정품 null)
    pub placer: Option<i32>,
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

pub fn spawn(srv: &mut Server, x: f64, y: f64, z: f64, fuse: i32, placer: Option<i32>) {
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
        placer,
        sent: (i32::MIN, 0, 0),
        sent_vel: false,
    };
    srv.broadcast(spawn_packet(&t));
    TNTS.with(|v| v.borrow_mut().push(t));
}

/// ---- bug1165 ---- /summon tnt (정품 1.16.5 bcw PrimedTnt: EntityType.create(level) → 무작위 밀기 없음 · readAdditionalSaveData
/// Fuse = getShort("Fuse") — 칸이 없으면 0 → 다음 틱에 터진다 (정품도 /summon tnt 는 바로 터짐). Motion 은 NBT 그대로
pub fn summon(srv: &mut Server, x: f64, y: f64, z: f64, fuse: i32, v: (f64, f64, f64)) {
    spawn(srv, x, y, z, fuse, None);
    TNTS.with(|t| {
        if let Some(t) = t.borrow_mut().last_mut() {
            (t.vx, t.vy, t.vz) = v;
        }
    });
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
    spawn(srv, x as f64 + 0.5, y as f64, z as f64 + 0.5, 80, None);
    // game.tnt.primed (ake.a)
    let mut o = Out::id(0x29);
    o.string("game.tnt.primed").i32((x * 8) as i32).i32((y * 8) as i32).i32((z * 8) as i32).f32(1.0).u8(63);
    srv.broadcast(o);
    true
}

/// ake.a(adm, cj, alz(explode), pr) explode: 불붙은 TNT + game.tnt.primed (블록은 이미 바뀌어 있다 — 불이 태운 경우)
pub fn prime_at(srv: &mut Server, x: i32, y: i32, z: i32) {
    spawn(srv, x as f64 + 0.5, y as f64, z as f64 + 0.5, 80, None);
    let mut o = Out::id(0x29);
    o.string("game.tnt.primed").i32((x * 8) as i32).i32((y * 8) as i32).i32((z * 8) as i32).f32(1.0).u8(63);
    srv.broadcast(o);
}

/// ---- engfix ---- ake.a(adm,cj,alz,wn,cq,…) onBlockActivated: 부싯돌(zy.d 259)·화염구(zy.bL 385)를 든 플레이어가 누르면
/// ake.a(adm,cj,alz(explode=true),pr) 로 그 플레이어를 점화자로 불붙이고 블록을 지운다 (adm.g setBlockToAir).
/// 부싯돌은 zx.a(1, wn) 내구 1, 화염구는 크리에이티브(wn.bA.d)가 아니면 하나 줄인다. 처리했으면 true (놓기·아이템 쓰기로 안 이어짐)
pub fn activate(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> bool {
    let Some(id) = srv.players[i].inv.held_item().map(|h| h.id) else { return false };
    if id != 259 && id != 385 {
        return false;
    }
    let eid = srv.players[i].eid;
    let pos = (x as f64 + 0.5, y as f64, z as f64 + 0.5);
    spawn(srv, pos.0, pos.1, pos.2, 80, Some(eid));
    // ake.a(…, pr): adm.a(pk 그 TNT, "game.tnt.primed", 1, 1) — 엔티티 자리
    crate::mob::sound(srv, "game.tnt.primed", pos.0, pos.1, pos.2, 1.0, 1.0);
    crate::tick::set_block(srv, x, y, z, 0);
    if id == 259 {
        crate::items::wear(srv, i);
    } else if !srv.players[i].creative() {
        let h = srv.players[i].inv.held;
        if let Some(it) = &mut srv.players[i].inv.main[h] {
            it.count -= 1;
            if it.count <= 0 {
                srv.players[i].inv.main[h] = None;
            }
        }
        srv.send_slot(i, 36 + h as i16);
    }
    true
}

/// ---- engfix ---- 이 eid 가 불붙은 TNT 면 그 점화자 (vj.j() getTntPlacedBy) — TNT 가 아니면 None, 점화자 없으면 Some(None)
pub fn placer_of(eid: i32) -> Option<Option<i32>> {
    TNTS.with(|v| v.borrow().iter().find(|t| t.eid == eid).map(|t| t.placer))
}

/// 시험용: 불붙은 TNT 들의 (eid, 점화자)
#[cfg(test)]
pub fn placers() -> Vec<(i32, Option<i32>)> {
    TNTS.with(|v| v.borrow().iter().map(|t| (t.eid, t.placer)).collect())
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
            booms.push((t.eid, t.placer, t.x, t.y + 0.98 / 16.0, t.z));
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
    // 폭발 (연쇄 TNT 는 explode 의 블록 부수기가 ake.a(adm,cj,adi) 로 잇는다 — 점화자 = 이 TNT 의 점화자)
    for (eid, placer, x, y, z) in booms {
        crate::v5::event::set_boom("PrimedTnt"); // ---- mods v6 서버 ----
        // ---- engfix ---- vj.l → adm.a(this, …) : exploder = 이 TNT, adi.c() = vj.j() 점화자. 점화자가 없거나 사라졌으면 None
        let owner = placer.filter(|&p| srv.players.iter().any(|q| q.eid == p) || srv.mobs.list.iter().any(|m| m.eid == p && !m.removed));
        explode::explode_owned(srv, Some(eid), owner, x, y, z, 4.0, true);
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
