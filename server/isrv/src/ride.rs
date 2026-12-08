//! ---- onecmd ---- 일반 엔티티 탈것 — 정품 pk.a(pk) mountEntity · pk.ak updateRidden · pk.al updateRiderPosition · adm.a(pk, boolean) 의 탄 쪽 갱신.
//!
//! 몹이 몹·수레·보트를 타는 것(mob.riding, mob::ride_sync)과 플레이어가 타는 것(players[i].vehicle)은 예전 그대로 둔다.
//! 여기서 다루는 것은 그 밖의 **탄 쪽** — 떨어지는 블록·아이템(entity.rs `Entity::riding`), 수레(`Cart::riding`), 갑옷 거치대(`Stand::riding`) —
//! 와, 몹이 그런 엔티티를 탈 때의 자리다. 보트가 무엇을 타는 것은 없다(미확인: 사슬에 있으면 묶지 않는다).
//!
//! 정품 순서 (adm.i updateEntities → adm.a(pk, true)):
//! - 탄 엔티티는 목록 차례에서 건너뛴다 (탈것이 살아 있고 탈것의 탄 쪽이 자기일 때). 탈것이 죽었으면 m = null 로 끊고 보통으로 돈다.
//! - 탈것이 갱신된 바로 뒤 탄 쪽을 갱신한다: 탈것이 죽었으면 pk.ak 가 m = null 만 하고 끝(이번 틱 t_() 없음),
//!   아니면 속도 0 → t_() → 탈것.al() = 자리를 (탈것 x, 탈것 y + 탈것.an() + 탄 쪽.am(), 탈것 z) 로.
//! isrv 는 목록이 종류별로 나뉘어 있어 탈것의 틱이 다 끝난 뒤(server dim_tick 의 armorstand::tick 다음) 한꺼번에 탄 쪽을 돈다.
//! 같은 사슬 안의 차례(아래 → 위)는 정품과 같다. 서로 다른 사슬끼리의 차례는 미확인.

use crate::server::Server;

#[derive(Clone, Copy, PartialEq, Debug)]
enum K {
    Ent,
    Cart,
    Stand,
}

/// eid 가 이 차원 어느 목록에든 살아 있나 (srv.entities 포함)
pub fn alive(srv: &Server, eid: i32) -> bool {
    srv.entities.iter().any(|e| e.eid == eid && !e.removed) || alive_elsewhere(srv, eid)
}

/// srv.entities 밖의 목록 (몹·수레·보트·거치대·플레이어) 에 살아 있나
pub fn alive_elsewhere(srv: &Server, eid: i32) -> bool {
    srv.mobs.list.iter().any(|m| m.eid == eid && !m.removed && m.alive())
        || crate::vehicle::with(|s| s.carts.iter().any(|c| c.eid == eid && !c.removed) || s.boats.iter().any(|b| b.eid == eid && !b.removed))
        || srv.dims.here.stands.iter().any(|s| s.eid == eid && !s.removed)
        || srv.players.iter().any(|p| p.eid == eid && p.joined && !p.dead)
}

/// (x, y, z, an() getMountedYOffset)
pub fn vehicle_pos(srv: &Server, eid: i32) -> Option<(f64, f64, f64, f64)> {
    if let Some(e) = srv.entities.iter().find(|e| e.eid == eid && !e.removed) {
        return Some((e.x, e.y, e.z, e.mounted_y()));
    }
    if let Some(m) = srv.mobs.list.iter().find(|m| m.eid == eid && !m.removed && m.alive()) {
        return Some((m.b.pos.x, m.b.pos.y, m.b.pos.z, crate::mob::mounted_offset(m)));
    }
    if let Some(p) = crate::vehicle::with(|s| s.carts.iter().find(|c| c.eid == eid && !c.removed).map(|c| (c.x, c.y, c.z, 0.0))) {
        // va.an() = 0.0
        return Some(p);
    }
    if let Some(p) = crate::vehicle::with(|s| s.boats.iter().find(|b| b.eid == eid && !b.removed).map(|b| (b.x, b.y, b.z, -0.3))) {
        // ux.an() = −0.3 (보트의 al 은 yaw 쪽 0.4 옆이지만 일반 탄 쪽에는 미확인 — 가운데에 둔다)
        return Some(p);
    }
    if let Some(s) = srv.dims.here.stands.iter().find(|s| s.eid == eid && !s.removed) {
        // um 은 an() 을 덮어쓰지 않는다: pk.an = 높이 × 0.75
        return Some((s.b.pos.x, s.b.pos.y, s.b.pos.z, s.b.height as f64 * 0.75));
    }
    None
}

/// 일반 탄 쪽의 pk.m (없으면 None)
pub fn riding_of(srv: &Server, eid: i32) -> Option<i32> {
    if let Some(e) = srv.entities.iter().find(|e| e.eid == eid) {
        return e.riding;
    }
    if let Some(r) = crate::vehicle::with(|s| s.carts.iter().find(|c| c.eid == eid).map(|c| c.riding)) {
        return r;
    }
    if let Some(s) = srv.dims.here.stands.iter().find(|s| s.eid == eid) {
        return s.riding;
    }
    None
}

fn kind_of(srv: &Server, eid: i32) -> Option<K> {
    if srv.entities.iter().any(|e| e.eid == eid) {
        return Some(K::Ent);
    }
    if crate::vehicle::with(|s| s.carts.iter().any(|c| c.eid == eid)) {
        return Some(K::Cart);
    }
    if srv.dims.here.stands.iter().any(|s| s.eid == eid) {
        return Some(K::Stand);
    }
    None
}

pub(crate) fn set_riding(srv: &mut Server, eid: i32, v: Option<i32>) {
    if let Some(e) = srv.entities.iter_mut().find(|e| e.eid == eid) {
        e.riding = v;
        return;
    }
    if crate::vehicle::with(|s| s.carts.iter_mut().find(|c| c.eid == eid).map(|c| c.riding = v).is_some()) {
        return;
    }
    if let Some(s) = srv.dims.here.stands.iter_mut().find(|s| s.eid == eid) {
        s.riding = v;
    }
}

/// 일반 탄 쪽인지 (몹·플레이어가 아닌 것) — /summon 사슬이 여기로 보낼지 고를 때
pub fn is_generic(srv: &Server, eid: i32) -> bool {
    kind_of(srv, eid).is_some()
}

/// pk.a(pk) mountEntity(vehicle): 탈것 사슬 위에 자기가 있으면 안 탄다, 이미 그 탈것을 탄 쪽은 떨어진다(탈것.l 이 바뀜) + S1B.
/// 몹이 타면 mob::mount (자리는 mob::ride_sync 가 맞춘다)
pub fn mount(srv: &mut Server, rider: i32, vehicle: i32) {
    // 정품: for (pk e = vehicle.m; e != null; e = e.m) if (e == this) return
    let mut cur = Some(vehicle);
    let mut guard = 0;
    while let Some(c) = cur {
        if c == rider || guard > 64 {
            return;
        }
        guard += 1;
        cur = riding_of(srv, c).or_else(|| srv.mobs.list.iter().find(|m| m.eid == c).and_then(|m| m.riding));
    }
    if srv.mobs.list.iter().any(|m| m.eid == rider) {
        crate::mob::mount(srv, rider, vehicle);
        // 몹 말고 일반 탄 쪽이 같은 탈것을 탔으면 떨어진다
        clear_riders_of(srv, vehicle, rider);
        return;
    }
    if kind_of(srv, rider).is_none() {
        return;
    }
    clear_riders_of(srv, vehicle, rider);
    for m in srv.mobs.list.iter_mut() {
        if m.riding == Some(vehicle) {
            m.riding = None;
        }
    }
    set_riding(srv, rider, Some(vehicle));
    let mut o = crate::proto::Out::id(0x1B);
    o.i32(rider).i32(vehicle).u8(0);
    srv.broadcast(o);
}

fn clear_riders_of(srv: &mut Server, vehicle: i32, keep: i32) {
    for e in srv.entities.iter_mut() {
        if e.riding == Some(vehicle) && e.eid != keep {
            e.riding = None;
        }
    }
    crate::vehicle::with(|s| {
        for c in s.carts.iter_mut() {
            if c.riding == Some(vehicle) && c.eid != keep {
                c.riding = None;
            }
        }
    });
    for s in srv.dims.here.stands.iter_mut() {
        if s.riding == Some(vehicle) && s.eid != keep {
            s.riding = None;
        }
    }
}

/// 이번 틱의 일반 탄 쪽 (eid, 탈것, 종류) — 목록 차례대로 (엔티티 → 수레 → 거치대)
fn riders(srv: &Server) -> Vec<(i32, i32, K)> {
    let mut v: Vec<(i32, i32, K)> = Vec::new();
    v.extend(srv.entities.iter().filter(|e| !e.removed).filter_map(|e| e.riding.map(|r| (e.eid, r, K::Ent))));
    crate::vehicle::with(|s| v.extend(s.carts.iter().filter(|c| !c.removed).filter_map(|c| c.riding.map(|r| (c.eid, r, K::Cart)))));
    v.extend(srv.dims.here.stands.iter().filter(|s| !s.removed).filter_map(|s| s.riding.map(|r| (s.eid, r, K::Stand))));
    v
}

thread_local! {
    /// 이번 틱에 제 갱신 안에서 죽은 탈것 (떨어지는 블록이 놓임 등)
    static DIED: std::cell::RefCell<std::collections::HashSet<i32>> = std::cell::RefCell::new(std::collections::HashSet::new());
}

/// 제 t_() 안에서 죽었다 (엔티티·수레·거치대 틱이 부른다)
pub fn note_died(eid: i32) {
    DIED.with(|d| d.borrow_mut().insert(eid));
}

/// 탄 쪽의 탈것이 죽었을 때 이번 틱에 t_() 를 건너뛰나.
/// 정품 adm.i: 탈것이 제 갱신(updateEntity) 안에서 죽으면 뒤따르는 탄 쪽 갱신은 pk.ak 가 m = null 만 하고 t_() 를 안 부른다 —
/// 탄 쪽이 목록에서 탈것보다 앞이면(/summon 사슬은 늘 바깥=탄 쪽을 먼저 넣는다) 그 틱엔 다시 안 돈다.
/// 탈것이 틱 밖(/kill 등)에서 죽었으면 본 순환이 m = null 로 끊고 그 틱에 보통으로 돈다.
/// isrv 는 종류별 목록이라 목록 차례를 모른다 — 탄 쪽이 앞이라고 본다 (뒤에 탄 경우는 미확인). 정품 대조 tools/onecmd b
pub fn vehicle_died_now(eid: i32) -> bool {
    DIED.with(|d| d.borrow().contains(&eid))
}

/// 틱마다 (차원 하나, 모든 목록의 틱 뒤): 사슬 아래부터 탄 쪽을 pk.ak 로 돌리고 자리를 맞춘다
pub fn tick(srv: &mut Server) {
    tick_chains(srv);
    DIED.with(|d| d.borrow_mut().clear());
}

fn tick_chains(srv: &mut Server) {
    let list = riders(srv);
    if list.is_empty() {
        return;
    }
    let is_rider: std::collections::HashSet<i32> = list.iter().map(|r| r.0).collect();
    // 사슬 뿌리 = 일반 탄 쪽이 아닌 탈것 (이미 이번 틱에 돌았다). 뿌리마다 위로 올라가며 차례대로
    let mut roots: Vec<i32> = Vec::new();
    for &(_, v, _) in &list {
        if !is_rider.contains(&v) && !roots.contains(&v) {
            roots.push(v);
        }
    }
    let mut done = std::collections::HashSet::new();
    for r in roots {
        step_children(srv, r, &list, &mut done);
    }
    // 고리(서로 탐)는 정품 mountEntity 가 막지만, 남은 것은 끊는다
    for &(r, _, _) in &list {
        if !done.contains(&r) {
            set_riding(srv, r, None);
        }
    }
}

fn step_children(srv: &mut Server, v: i32, list: &[(i32, i32, K)], done: &mut std::collections::HashSet<i32>) {
    // 정품 adm.a(pk, boolean) 끝: 탄 쪽(l)이 있으면 this.g(l) 로 재귀 — 깊이 제한이 없다 (원커맨드 수레 사슬은 100개를 넘는다).
    // 같은 차례(깊이 우선, 목록 순)로 스택을 써서 돈다. 고리는 done 이 막는다
    let kids_of = |v: i32, done: &std::collections::HashSet<i32>| -> Vec<(i32, i32, K)> {
        // 정품 탈것.l 은 하나 — 같은 탈것을 둘이 가리키면 나중에 탄 쪽만 남는다 (mount 가 앞 것을 끊는다)
        list.iter().filter(|r| r.1 == v && !done.contains(&r.0)).map(|r| (r.0, v, r.2)).rev().collect()
    };
    let mut stack = kids_of(v, done);
    while let Some((r, v, k)) = stack.pop() {
        if done.contains(&r) {
            continue;
        }
        done.insert(r);
        if step(srv, r, v, k) {
            stack.extend(kids_of(r, done));
        }
    }
}

/// adm.a(pk, true) 끝의 탄 쪽 갱신: 탄 쪽이 죽었으면 안 돎. 탈것이 죽었으면 pk.ak 의 m = null 만. 아니면 속도 0 → t_() → al.
/// 탄 쪽이 살아남았나 (위 사슬을 계속 돌지)
fn step(srv: &mut Server, r: i32, v: i32, k: K) -> bool {
    if !alive(srv, r) {
        return false;
    }
    let Some((vx, vy, vz, an)) = vehicle_pos(srv, v) else {
        set_riding(srv, r, None);
        return true;
    };
    match k {
        K::Ent => {
            let mut list = std::mem::take(&mut srv.entities);
            if let Some(i) = list.iter().position(|e| e.eid == r) {
                let e = &mut list[i];
                e.vx = 0.0;
                e.vy = 0.0;
                e.vz = 0.0;
                crate::entity::tick_one(srv, e);
                // pk.al: 탄 쪽.am() = 0 (uy·uz 는 덮어쓰지 않는다)
                if e.riding == Some(v) {
                    e.x = vx;
                    e.y = vy + an;
                    e.z = vz;
                }
            }
            let added = std::mem::take(&mut srv.entities);
            list.extend(added);
            srv.entities = list;
        }
        K::Cart => {
            let mut carts = crate::vehicle::with(|s| std::mem::take(&mut s.carts));
            let mut pending = None;
            if let Some(i) = carts.iter().position(|c| c.eid == r) {
                let c = &mut carts[i];
                c.vx = 0.0;
                c.vy = 0.0;
                c.vz = 0.0;
                crate::minecart::tick_one(srv, c);
                if c.riding == Some(v) {
                    // va.am() = 0
                    c.x = vx;
                    c.y = vy + an;
                    c.z = vz;
                }
                if c.cmd_pending_now() {
                    pending = Some(c.eid);
                }
            }
            crate::vehicle::with(|s| {
                let added = std::mem::take(&mut s.carts);
                s.carts = carts;
                s.carts.extend(added);
            });
            if let Some(eid) = pending {
                crate::minecart::run_pending(srv, eid);
            }
        }
        K::Stand => {
            if let Some(s) = srv.dims.here.stands.iter_mut().find(|s| s.eid == r) {
                s.b.vel = crate::mob::phys::DVec3::ZERO;
            }
            crate::armorstand::tick_one(srv, r);
            if let Some(s) = srv.dims.here.stands.iter_mut().find(|s| s.eid == r) {
                if s.riding == Some(v) {
                    // um.am() = 0 (pk 기본)
                    s.b.set_position(vx, vy + an, vz);
                }
            }
        }
    }
    true
}

/// 새로 본 플레이어에게 탄 사이 S1B (정품 lh.b(lf): 엔티티를 처음 보낼 때 m 이 있으면 S1B)
pub fn send_all_to(srv: &Server, i: usize) {
    for (r, v, _) in riders(srv) {
        let mut o = crate::proto::Out::id(0x1B);
        o.i32(r).i32(v).u8(0);
        srv.players[i].conn.send(o);
    }
}

/// 이 엔티티를 누가 타고 있나 (몹·일반 탄 쪽 — 플레이어는 예전 그대로 각 목록이 본다). 정품 pk.d(dn): l != null 이면 청크 목록에 안 쓴다
pub fn is_ridden(srv: &Server, eid: i32) -> bool {
    srv.mobs.list.iter().any(|o| o.riding == Some(eid) && !o.removed && o.alive())
        || srv.entities.iter().any(|e| e.riding == Some(eid) && !e.removed)
        || crate::vehicle::with(|s| s.carts.iter().any(|c| c.riding == Some(eid) && !c.removed))
        || srv.dims.here.stands.iter().any(|s| s.riding == Some(eid) && !s.removed)
}

/// pk.e(dn) + "Riding" = 탈것.c(dn) 을 사슬 끝까지 (어느 목록의 엔티티든)
pub fn node(srv: &Server, eid: i32) -> Option<crate::nbt::Compound> {
    node_depth(srv, eid, 0)
}

fn node_depth(srv: &Server, eid: i32, depth: u32) -> Option<crate::nbt::Compound> {
    // 정품 pk.e(dn) 는 사슬 끝까지 쓴다. 읽기 쪽 NBT 깊이 한도(nbt.rs 512, dn.a)와 맞춘다
    if depth > 512 {
        return None;
    }
    let (mut t, riding) = if let Some(e) = srv.entities.iter().find(|e| e.eid == eid && !e.removed) {
        (crate::entity::write_tag(e), e.riding)
    } else if let Some(m) = srv.mobs.list.iter().find(|m| m.eid == eid && !m.removed) {
        (crate::mob::store::write(m), m.riding)
    } else if let Some(x) = crate::vehicle::with(|s| s.carts.iter().find(|c| c.eid == eid && !c.removed).map(|c| (crate::minecart::write_tag(c), c.riding))) {
        x
    } else if let Some(x) = crate::vehicle::with(|s| s.boats.iter().find(|b| b.eid == eid && !b.removed).map(crate::boat::write_tag)) {
        (x, None)
    } else if let Some(s) = srv.dims.here.stands.iter().find(|s| s.eid == eid && !s.removed) {
        (crate::armorstand::write_tag(s), s.riding)
    } else {
        return None;
    };
    if let Some(v) = riding {
        if let Some(vt) = node_depth(srv, v, depth + 1) {
            t.set("Riding", crate::nbt::Tag::Compound(vt));
        }
    }
    Some(t)
}
