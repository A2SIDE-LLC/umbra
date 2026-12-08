//! 탈것(광산 수레 `va` EntityMinecart, 보트 `ux` EntityBoat) 묶음 — rs-vehicle 레인.
//!
//! 수레·보트는 몹도 아이템 엔티티도 아니라서 `srv.entities` 에 넣지 않고 차원마다 따로 든다
//! ([`Stash`], dim.rs `swap_in` 이 맞바꾼다). 틱은 `server::dim_tick` 에서 `mob::tick` 뒤에 한 번.
//!
//! 공유 파일에 넣은 연결은 한 줄씩이다:
//! - server.rs / dim.rs: `vehicle::tick`, `vehicle::send_all_to`, `vehicle::on_player_leave`
//! - tick.rs: `vehicle::use_entity`(C02), `vehicle::use_on_block`(수레·보트 아이템), 레일 모양 갱신
//! - mob/more2.rs: C0C steer 를 수레·보트로 넘김
//! - mob/store.rs: 청크 `Entities` 저장·불러오기
//! - container/mod.rs: 상자·호퍼 수레 창 (`St::Cart`)

use crate::proto::{Item, Out};
use crate::server::Server;

#[derive(Default)]
pub struct Stash {
    pub carts: Vec<crate::minecart::Cart>,
    pub boats: Vec<crate::boat::Boat>,
    pub next_cart: i32,
    pub next_boat: i32,
}

thread_local! {
    static STATE: std::cell::RefCell<Stash> = std::cell::RefCell::new(Stash::default());
}

/// 차원 바꿀 때 (dim::swap_in)
pub fn swap_dim(s: &mut Stash) {
    STATE.with(|st| std::mem::swap(&mut *st.borrow_mut(), s));
}

pub fn with<R>(f: impl FnOnce(&mut Stash) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// pk.ad() canBeCollidedWith — va·ux 는 `!I` (안 없어졌으면 참). 던진 물약(wy) 후보용 (eid, 상자). ---- pvp-pot ----
/// 보트 상자 = ux setSize(1.5F, 0.6F)
pub fn hittable() -> Vec<(i32, crate::mob::phys::Aabb)> {
    with(|s| {
        let mut v: Vec<(i32, crate::mob::phys::Aabb)> = s.carts.iter().filter(|c| !c.removed).map(|c| (c.eid, c.bb())).collect();
        v.extend(s.boats.iter().filter(|b| !b.removed).map(|b| (b.eid, crate::mob::phys::Aabb::new(b.x - 0.75, b.y, b.z - 0.75, b.x + 0.75, b.y + 0.6, b.z + 0.75))));
        v
    })
}

/// 틱마다 (차원 하나): 수레·보트 움직임, 탄 사람 자리
pub fn tick(srv: &mut Server) {
    crate::minecart::tick(srv);
    crate::boat::tick(srv);
    riders(srv);
}

/// 탄 사람 자리를 탈것에 맞춘다 (정품 pk.al updateRidden). 수레·보트가 사라졌으면 내린다
fn riders(srv: &mut Server) {
    let mut dismount: Vec<(i32, i32)> = Vec::new(); // (player eid, vehicle eid)
    for i in 0..srv.players.len() {
        let peid = srv.players[i].eid;
        let Some(v) = srv.players[i].vehicle else { continue };
        if srv.players[i].dead {
            dismount.push((peid, v));
            continue;
        }
        let cart = with(|s| s.carts.iter().find(|c| c.eid == v).map(|c| (c.x, c.y, c.z, c.rider)));
        let boat = with(|s| s.boats.iter().find(|b| b.eid == v).map(|b| (b.x, b.y, b.z, b.yaw, b.rider)));
        if let Some((x, y, z, rider)) = cart {
            if rider != Some(peid) {
                dismount.push((peid, v));
                continue;
            }
            let p = &mut srv.players[i];
            let ny = y - 0.35; // wn.am() = -0.35 (va.an() = 0.0)
            // ---- c1102 ---- 정품 pk.ak updateRidden → va.al updateRiderPosition 은 서버 쪽 자리만 옮긴다 (lf 에 S08 없음).
            // 클라는 자기 수레(보간 자리)에 스스로 앉힌다. 예전엔 움직일 때마다 S08 을 보내 클라 몸이
            // 서버 수레 자리(클라 보간보다 앞)로 튀었다가 다음 틱 클라 수레 자리로 돌아와 시점이 떨렸다.
            p.x = x;
            p.y = ny;
            p.z = z;
            p.on_ground = true;
        } else if let Some((x, y, z, yaw, rider)) = boat {
            if rider != Some(peid) {
                dismount.push((peid, v));
                continue;
            }
            // ux.al(): yaw 방향으로 0.4 옆, 앉는 높이 = an()(-0.3) + rider.am()(-0.35)
            let (ox, oz) = ((yaw as f64).to_radians().cos() * 0.4, (yaw as f64).to_radians().sin() * 0.4);
            let (nx, ny, nz) = if crate::v1122::combat::on(srv) { crate::v1122::boat::seat(x, y, z) } else { (x + ox, y - 0.3 - 0.35, z + oz) };
            // ---- c1102 ---- 수레와 같이 S08 없음 (pk.ak → ux.al 은 서버 자리만). 1.8.9 보트는 탄 사람 클라가 조종 물리를 돌리는데
            // 틱마다 S08 이 오면 클라 몸이 서버 보트 자리로 끌려갔다
            let p = &mut srv.players[i];
            p.x = nx;
            p.y = ny;
            p.z = nz;
            p.on_ground = true;
        } else {
            dismount.push((peid, v));
        }
    }
    for (peid, veid) in dismount {
        crate::minecart::force_dismount(srv, veid, peid);
        crate::boat::force_dismount(srv, veid, peid);
    }
}

/// C02: 0 = 우클릭(타기·창·연료), 1 = 때리기. 처리했으면 true
pub fn use_entity(srv: &mut Server, i: usize, target: i32, action: i32) -> bool {
    crate::minecart::use_entity(srv, i, target, action) || crate::boat::use_entity(srv, i, target, action)
}

/// C0C: 탈것 조종 (수레·보트). 처리했으면 true
pub fn steer(srv: &mut Server, i: usize, side: f32, forward: f32, jumping: bool, sneaking: bool) -> bool {
    let Some(v) = srv.players[i].vehicle else { return false };
    let cart = with(|s| s.carts.iter().any(|c| c.eid == v));
    if cart {
        crate::minecart::steer(srv, i, v, side, forward, jumping, sneaking);
        return true;
    }
    let boat = with(|s| s.boats.iter().any(|b| b.eid == v));
    if boat {
        crate::boat::steer(srv, i, v, side, forward, jumping, sneaking);
        return true;
    }
    false
}

/// 수레·보트 아이템을 블록에 쓰기 (레일 위 수레, 물 위 보트). 처리했으면 true
pub fn use_on_block(srv: &mut Server, i: usize, held: &Item, x: i32, y: i32, z: i32) -> bool {
    crate::minecart::use_item_on_rail(srv, i, held, x, y, z) || crate::boat::use_item_on_water(srv, i, held, x, y, z)
}

/// 이어 붙인 플레이어에게 지금 차원의 탈것 보내기 (dim.rs put_player / server.rs join)
pub fn send_all_to(srv: &Server, i: usize) {
    crate::minecart::send_all_to(srv, i);
    crate::boat::send_all_to(srv, i);
}

/// 플레이어를 탈것에 태운다 (정품 pk.a(pk) mountEntity + S1B). playerdata Riding 복원용
pub fn mount_player(srv: &mut Server, i: usize, eid: i32) {
    let peid = srv.players[i].eid;
    let ok = with(|s| {
        if let Some(c) = s.carts.iter_mut().find(|c| c.eid == eid && !c.removed) {
            c.rider = Some(peid);
            true
        } else if let Some(b) = s.boats.iter_mut().find(|b| b.eid == eid && !b.removed) {
            b.rider = Some(peid);
            true
        } else {
            false
        }
    });
    if ok {
        srv.players[i].vehicle = Some(eid);
        srv.players[i].steer = (0.0, 0.0, false);
        let mut o = Out::id(0x1B);
        o.i32(peid).i32(eid).u8(0);
        srv.broadcast(o);
    }
}

/// 기수가 나갈 때 탈것을 세계에서 뺀다 (정품 lx.e: player.ridingEntity 를 world.removeEntity — 아이템은 안 떨군다)
pub fn take_ridden(srv: &mut Server, eid: i32) {
    let removed = with(|s| {
        let mut any = false;
        if let Some(k) = s.carts.iter().position(|c| c.eid == eid) {
            s.carts.remove(k);
            any = true;
        }
        if let Some(k) = s.boats.iter().position(|b| b.eid == eid) {
            s.boats.remove(k);
            any = true;
        }
        any
    });
    if removed {
        let mut d = Out::id(0x13);
        d.varint(1).varint(eid);
        srv.broadcast(d);
        crate::container::close_cart(srv, eid);
    }
}

/// 플레이어가 차원을 옮기거나 나갈 때: 타고 있던 수레·보트에서 내린다
pub fn on_player_leave(srv: &mut Server, i: usize) {
    if let Some(v) = srv.players[i].vehicle {
        let peid = srv.players[i].eid;
        crate::minecart::clear_rider(srv, v, peid);
        crate::boat::clear_rider(srv, v, peid);
    }
    srv.players[i].vehicle = None;
    srv.players[i].steer = (0.0, 0.0, false);
}

// ───────── 청크 Entities 저장 (mob/store.rs 연결) ─────────

pub fn is_tag(t: &crate::nbt::Tag) -> bool {
    t.compound().is_some_and(|c| crate::minecart::is_save_id(c.str("id")) || crate::boat::is_save_id(c.str("id")))
}

/// 이 탈것을 타고 있는 몹이 있나 (정품 pk.l riddenByEntity — 몹 쪽은 mob.riding)
pub fn has_mob_rider(srv: &Server, eid: i32) -> bool {
    srv.mobs.list.iter().any(|m| m.riding == Some(eid) && !m.removed)
}

/// eid 의 탈것 NBT (없으면 None). 정품 pk.c(dn) writeToNBT 에 해당
pub fn node_for(eid: i32) -> Option<crate::nbt::Compound> {
    with(|s| {
        if let Some(c) = s.carts.iter().find(|c| c.eid == eid && !c.removed) {
            return Some(crate::minecart::write_tag(c));
        }
        s.boats.iter().find(|b| b.eid == eid && !b.removed).map(crate::boat::write_tag)
    })
}

pub fn load_tag(srv: &mut Server, c: &crate::nbt::Compound) -> Option<i32> {
    if crate::minecart::is_save_id(c.str("id")) {
        crate::minecart::load_tag(srv, c)
    } else if crate::boat::is_save_id(c.str("id")) {
        crate::boat::load_tag(srv, c)
    } else {
        None
    }
}

pub fn store_all(srv: &mut Server) {
    crate::minecart::store_all(srv);
    crate::boat::store_all(srv);
}

pub fn after_store(srv: &mut Server) {
    crate::minecart::after_store(srv);
    crate::boat::after_store(srv);
}

/// 차원 옮기기로 빼낸 탈것 (dim::transfer_entity)
pub enum Taken {
    Cart(Box<crate::minecart::Cart>),
    Boat(Box<crate::boat::Boat>),
}

/// pk.c(int) 의 adm.e(pk) removeEntity: 탄 사람은 내려서 옛 세계에 남고 (riddenByEntity.mountEntity(null)), 탈것만 빠진다 (S13)
pub fn take_out(srv: &mut Server, eid: i32) -> Option<Taken> {
    let rider = with(|s| {
        let cart = s.carts.iter().find(|c| c.eid == eid && !c.removed).and_then(|c| c.rider);
        cart.or_else(|| s.boats.iter().find(|b| b.eid == eid && !b.removed).and_then(|b| b.rider))
    });
    if let Some(peid) = rider {
        crate::minecart::force_dismount(srv, eid, peid);
        crate::boat::force_dismount(srv, eid, peid);
    }
    let t = with(|s| {
        if let Some(k) = s.carts.iter().position(|c| c.eid == eid && !c.removed) {
            return Some(Taken::Cart(Box::new(s.carts.remove(k))));
        }
        let k = s.boats.iter().position(|b| b.eid == eid && !b.removed)?;
        Some(Taken::Boat(Box::new(s.boats.remove(k))))
    })?;
    let mut d = Out::id(0x13);
    d.varint(1).varint(eid);
    srv.broadcast(d);
    if matches!(t, Taken::Cart(_)) {
        crate::container::close_cart(srv, eid);
    }
    Some(t)
}

/// 새 세계에 넣기 (pm.a 로 새로 만든 엔티티 + pk.n(pk) copyDataFromOld) — 새 eid
pub fn put_in(srv: &mut Server, t: Taken, (x, y, z, yaw): (f64, f64, f64, f32), vel: Option<(f64, f64, f64)>) -> i32 {
    match t {
        Taken::Cart(mut c) => {
            (c.x, c.y, c.z, c.yaw, c.prev_yaw) = (x, y, z, yaw, yaw);
            if let Some((vx, vy, vz)) = vel {
                (c.vx, c.vy, c.vz) = (vx, vy, vz);
            }
            // ticksExisted 는 NBT 에 없어 새 엔티티는 0부터
            c.age = 0;
            c.cmd_last = 0;
            c.rider = None;
            crate::minecart::add(srv, *c);
            with(|s| s.carts.last().map(|c| c.eid)).unwrap_or(-1)
        }
        Taken::Boat(mut b) => {
            (b.x, b.y, b.z, b.yaw, b.prev_yaw) = (x, y, z, yaw, yaw);
            if let Some((vx, vy, vz)) = vel {
                (b.vx, b.vy, b.vz) = (vx, vy, vz);
            }
            b.rider = None;
            crate::boat::add(srv, *b);
            with(|s| s.boats.last().map(|b| b.eid)).unwrap_or(-1)
        }
    }
}

/// 포탈 검사용: (eid, 상자, 자리, 탄 사람 있음)
pub fn portal_boxes() -> Vec<(i32, [f64; 6], (f64, f64, f64), bool)> {
    with(|s| {
        let carts = s.carts.iter().filter(|c| !c.removed).map(|c| (c.eid, [c.x - 0.49, c.y, c.z - 0.49, c.x + 0.49, c.y + 0.7, c.z + 0.49], (c.x, c.y, c.z), c.rider.is_some()));
        // ux 크기 1.5×0.6
        let boats = s.boats.iter().filter(|b| !b.removed).map(|b| (b.eid, [b.x - 0.75, b.y, b.z - 0.75, b.x + 0.75, b.y + 0.6, b.z + 0.75], (b.x, b.y, b.z), b.rider.is_some()));
        carts.chain(boats).collect()
    })
}

/// ---- c1102 ---- /kill (pk.G → J setDead) 로 수레·보트·srv.entities 엔티티를 없앤다
pub fn kill(srv: &mut Server, eid: i32) {
    if crate::minecart::kill(srv, eid) {
        return;
    }
    if with(|s| s.boats.iter().any(|b| b.eid == eid && !b.removed)) {
        crate::boat::destroy_boat(srv, eid, true);
        return;
    }
    if let Some(e) = srv.entities.iter_mut().find(|e| e.eid == eid && !e.removed) {
        e.removed = true;
        let mut d = crate::proto::Out::id(0x13);
        d.varint(1).varint(eid);
        srv.broadcast(d);
    }
}
