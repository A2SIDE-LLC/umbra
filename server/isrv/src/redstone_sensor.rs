//! 압력판(70/72/147/148, afd/ait/akp), 감지 레일(28, agc), 철사·철사 고리(131/132, akj/aki),
//! 일광 감지기(151/178, aga).
//!
//! - 압력판: 위 상자(x+0.125..x+0.875, y..y+0.25, z+0.125..z+0.875)와 겹치는 엔티티를 센다.
//!   돌 = 플레이어만, 나무 = 모든 엔티티, 금 = 15마리까지 세기, 철 = 150마리까지 세기.
//! - 감지 레일: 수레 엔티티가 없어 항상 꺼짐 (미확인 — 수레 레인 없음).
//! - 철사·고리: akj/aki 그대로 (고리 연결 계산·소리·예약 틱 10·가위 해제·받침 떨어짐). 엔티티 충돌은 pk.Q 처럼 틱마다 상자가 걸친 칸.
//! - 일광 감지기: 하늘빛 × 태양 높이, 거꾸로형은 15-값. 20틱마다 갱신.
//!
//! 정품과 다른 점: 압력판은 엔티티 충돌 콜백이 없어 틱마다 플레이어·몹·아이템·TNT 위치를 훑는다
//! (정품은 onEntityCollidedWithBlock + 20틱 예약).

use crate::redstone_power as rp;
use crate::server::Server;
use crate::tick;
use std::cell::RefCell;
use std::collections::HashSet;

type Pos = (i32, i32, i32);

thread_local! {
    /// 지금 켜져 있는 센서 (엔티티가 떠난 뒤에도 다시 확인해야 한다)
    static ACTIVE: RefCell<HashSet<Pos>> = RefCell::new(HashSet::new());
}

/// 차원 바꿀 때 켜진 센서 목록을 맞바꾼다 (dim::swap_in)
pub fn swap_dim(s: &mut HashSet<Pos>) {
    ACTIVE.with(|a| std::mem::swap(&mut *a.borrow_mut(), s));
}

pub fn neighbor_changed(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    match s >> 4 {
        70 | 72 | 147 | 148 => {
            // 받침이 없으면 떨어짐 (afd.a(adm,cj,alz,afh))
            if !crate::block::row(srv.world.get(x, y - 1, z) >> 4).opaque_cube {
                tick::break_block(srv, x, y, z, None, true);
            }
        }
        131 => hook_neighbor(srv, x, y, z),
        132 => wire_neighbor(srv, x, y, z),
        151 | 178 => update_daylight(srv, x, y, z),
        _ => {}
    }
}

pub fn on_added(srv: &mut Server, x: i32, y: i32, z: i32, s: u16) {
    match s >> 4 {
        70 | 72 | 147 | 148 => update_plate(srv, x, y, z),
        151 | 178 => {
            update_daylight(srv, x, y, z);
            tick::schedule(srv, x, y, z, s >> 4, 20);
        }
        _ => {}
    }
}

/// 예약 틱 (afd.b, aga/aki 는 자체 틱 없음). 예약한 블록과 다르면 건너뛴다.
pub fn scheduled(srv: &mut Server, x: i32, y: i32, z: i32, id: u16) {
    if srv.world.get(x, y, z) >> 4 != id {
        return;
    }
    match id {
        70 | 72 | 147 | 148 => update_plate(srv, x, y, z),
        // akj.b(adm, cj, alz, Random) updateTick
        131 => {
            let s = srv.world.get(x, y, z);
            hook_calc(srv, x, y, z, s, false, true, -1, None);
        }
        // aki.b updateTick: 켜져 있으면 다시 잰다
        132 => {
            if srv.world.get(x, y, z) & 1 != 0 {
                wire_update(srv, x, y, z);
            }
        }
        151 | 178 => {
            if srv.world.get(x, y, z) >> 4 == id {
                update_daylight(srv, x, y, z);
                tick::schedule(srv, x, y, z, id, 20);
            }
        }
        _ => {}
    }
}

/// 틱마다: 엔티티 발밑의 센서 + 켜져 있던 센서
pub fn tick(srv: &mut Server) {
    let mut cand: HashSet<Pos> = HashSet::new();
    for p in &srv.players {
        if p.dead || !p.joined {
            continue;
        }
        let (bx, by, bz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        cand.insert((bx, by, bz));
        cand.insert((bx, by - 1, bz));
    }
    for m in &srv.mobs.list {
        if m.removed {
            continue;
        }
        let (bx, by, bz) = (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32);
        cand.insert((bx, by, bz));
        cand.insert((bx, by - 1, bz));
    }
    for e in &srv.entities {
        if e.removed {
            continue;
        }
        let (bx, by, bz) = (e.x.floor() as i32, e.y.floor() as i32, e.z.floor() as i32);
        cand.insert((bx, by, bz));
    }
    wire_collisions(srv);
    let active: Vec<Pos> = ACTIVE.with(|a| a.borrow().iter().copied().collect());
    cand.extend(active);
    for (x, y, z) in cand {
        if !(0..256).contains(&y) || !srv.world.is_loaded(x >> 4, z >> 4) {
            continue;
        }
        let raw = srv.world.get(x, y, z);
        let id = raw >> 4;
        match id {
            70 | 72 | 147 | 148 => update_plate(srv, x, y, z),
            // ---- bug1165 ---- 1.16.5 새 압력판 (buf.entityInside)
            _ if crate::flat::redstone::is_plate(raw) => crate::flat::redstone::plate_touch(srv, x, y, z),
            _ => {}
        }
    }
}

fn player_intersects(p: &crate::player::Player, b: (f64, f64, f64, f64, f64, f64)) -> bool {
    let (x0, y0, z0, x1, y1, z1) = b;
    let q = p.bb();
    q.max.x > x0 && q.min.x < x1 && q.max.y > y0 && q.min.y < y1 && q.max.z > z0 && q.min.z < z1
}

fn any_entity_in(srv: &Server, x: i32, y: i32, z: i32, players_only: bool) -> bool {
    let b = (x as f64 + 0.125, y as f64, z as f64 + 0.125, x as f64 + 0.875, y as f64 + 0.25, z as f64 + 0.875);
    for p in &srv.players {
        if !p.dead && p.joined && player_intersects(p, b) {
            return true;
        }
    }
    if players_only {
        return false;
    }
    for m in &srv.mobs.list {
        if !m.removed && m.b.bb.max.x > b.0 && m.b.bb.min.x < b.3 && m.b.bb.max.y > b.1 && m.b.bb.min.y < b.4 && m.b.bb.max.z > b.2 && m.b.bb.min.z < b.5 {
            return true;
        }
    }
    for e in &srv.entities {
        if !e.removed && e.x + 0.125 > b.0 && e.x - 0.125 < b.3 && e.y + 0.25 > b.1 && e.y < b.4 && e.z + 0.125 > b.2 && e.z - 0.125 < b.5 {
            return true;
        }
    }
    for (ex, ey, ez) in crate::tnt::list() {
        if ex + 0.49 > b.0 && ex - 0.49 < b.3 && ey + 0.98 > b.1 && ey < b.4 && ez + 0.49 > b.2 && ez - 0.49 < b.5 {
            return true;
        }
    }
    false
}

/// ---- bug1165 ---- byy.getSignalStrength: 압력판 위 상자 안에 (living_only 면 살아 있는 것 = 플레이어·몹만, 아니면 모든 엔티티) 있나
pub(crate) fn plate_occupied(srv: &Server, x: i32, y: i32, z: i32, living_only: bool) -> bool {
    let b = (x as f64 + 0.125, y as f64, z as f64 + 0.125, x as f64 + 0.875, y as f64 + 0.25, z as f64 + 0.875);
    if living_only {
        srv.players.iter().any(|p| !p.dead && p.joined && p.mode != 3 && player_intersects(p, b))
            || srv.mobs.list.iter().any(|m| !m.removed && m.b.bb.max.x > b.0 && m.b.bb.min.x < b.3 && m.b.bb.max.y > b.1 && m.b.bb.min.y < b.4 && m.b.bb.max.z > b.2 && m.b.bb.min.z < b.5)
    } else {
        any_entity_in(srv, x, y, z, false)
    }
}

fn count_entities(srv: &Server, x: i32, y: i32, z: i32) -> i32 {
    let b = (x as f64 + 0.125, y as f64, z as f64 + 0.125, x as f64 + 0.875, y as f64 + 0.25, z as f64 + 0.875);
    let mut n = 0;
    for p in &srv.players {
        if !p.dead && p.joined && player_intersects(p, b) {
            n += 1;
        }
    }
    for m in &srv.mobs.list {
        if !m.removed && m.b.bb.max.x > b.0 && m.b.bb.min.x < b.3 && m.b.bb.max.y > b.1 && m.b.bb.min.y < b.4 && m.b.bb.max.z > b.2 && m.b.bb.min.z < b.5 {
            n += 1;
        }
    }
    for e in &srv.entities {
        if !e.removed && e.x + 0.125 > b.0 && e.x - 0.125 < b.3 && e.y + 0.25 > b.1 && e.y < b.4 && e.z + 0.125 > b.2 && e.z - 0.125 < b.5 {
            n += 1;
        }
    }
    n
}

/// afd.a(adm,cj,alz,int) / akp.f
fn update_plate(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    let id = s >> 4;
    let power: i32 = match id {
        70 => {
            if any_entity_in(srv, x, y, z, true) {
                15
            } else {
                0
            }
        }
        72 => {
            if any_entity_in(srv, x, y, z, false) {
                15
            } else {
                0
            }
        }
        147 => count_entities(srv, x, y, z).min(15),
        148 => {
            let n = count_entities(srv, x, y, z).min(150);
            ((n as f32 / 150.0 * 15.0) + 0.5).floor() as i32
        }
        _ => return,
    };
    let cur = if id == 147 || id == 148 { (s & 15) as i32 } else { (s & 1) as i32 * 15 };
    if power != cur {
        let meta = if id == 147 || id == 148 { power as u16 } else if power > 0 { 1 } else { 0 };
        tick::set_block(srv, x, y, z, (id << 4) | meta);
        if power > 0 {
            let mut o = crate::proto::Out::id(0x29);
            let pitch = if power > 0 { 0.5f32 } else { 0.6 };
            o.string("random.click").i32((x * 8) as i32).i32((y * 8) as i32).i32((z * 8) as i32).f32(0.3).u8((pitch * 63.0) as u8);
            srv.broadcast(o);
        }
    }
    ACTIVE.with(|a| {
        let mut a = a.borrow_mut();
        if power > 0 {
            a.insert((x, y, z));
        } else {
            a.remove(&(x, y, z));
        }
    });
    if power > 0 {
        tick::schedule(srv, x, y, z, id, 20);
    }
}

// ───────── 철사 고리 (akj) · 철사 (aki) ─────────
// 철사 메타: 1 powered, 2 suspended, 4 attached, 8 disarmed. 고리 메타: 0..3 facing(가로 색인), 4 attached, 8 powered.

/// adm.a(adq, cj) doesBlockHaveSolidTopSurface
fn solid_top(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    let raw = srv.world.get(x, y, z);
    let info = crate::mob::blocks::table().info(raw);
    if info.mopaque && info.full {
        return true;
    }
    let m = raw & 15;
    match raw >> 4 {
        53 | 67 | 108 | 109 | 114 | 128 | 134..=136 | 156 | 163 | 164 | 180 => m & 4 != 0,
        44 | 126 | 182 => m & 8 != 0,
        154 => true,
        78 => m == 7,
        _ => false,
    }
}

/// afh.v() isNormalCube (재질 불투명·꽉 찬 블록·전력 없음)
fn normal_cube(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    crate::mob::blocks::table().info(srv.world.get(x, y, z)).normal
}

fn h_offset(i: u16) -> (i32, i32) {
    let (a, _, b) = rp::offset(rp::h_index_dir(i));
    (a, b)
}

/// afh.b(adm, cj, alz, int) dropBlockAsItem + adm.g(cj) setBlockToAir (부서짐 효과 없음)
fn drop_and_clear(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    if srv.level.rule_bool("doTileDrops") {
        let r = srv.rand();
        for it in crate::drops::drops(s, None, r) {
            crate::entity::spawn_item(srv, x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, it, true);
        }
    }
    tick::set_block(srv, x, y, z, 0);
}

/// akj.a(adm, cj, boolean attached, boolean powered, boolean wasAttached, boolean wasPowered) 소리
fn hook_sound(srv: &mut Server, x: i32, y: i32, z: i32, att: bool, pow: bool, was_att: bool, was_pow: bool) {
    let (sx, sy, sz) = (x as f64 + 0.5, y as f64 + 0.1, z as f64 + 0.5);
    if pow && !was_pow {
        crate::mob::sound(srv, "random.click", sx, sy, sz, 0.4, 0.6);
    } else if !pow && was_pow {
        crate::mob::sound(srv, "random.click", sx, sy, sz, 0.4, 0.5);
    } else if att && !was_att {
        crate::mob::sound(srv, "random.click", sx, sy, sz, 0.4, 0.7);
    } else if !att && was_att {
        // 미확인: 정품은 월드 Random(adm.s) — 여기는 서버 난수
        let r = srv.randf();
        crate::mob::sound(srv, "random.bowhit", sx, sy, sz, 0.4, 1.2 / (r * 0.2 + 0.9));
    }
}

/// akj.a(adm, cj, cq): 고리 둘레와 붙은 블록 둘레에 이웃 바뀜
fn hook_notify(srv: &mut Server, x: i32, y: i32, z: i32, facing_i: u16) {
    tick::notify_block(srv, x, y, z);
    let (dx, dz) = h_offset((facing_i + 2) & 3);
    tick::notify_block(srv, x + dx, y, z + dz);
    crate::redstone::update_around(srv, x + dx, y, z + dz);
}

/// akj.a(adm, cj, alz, boolean removing, boolean notify, int wireIdx, alz wireState)
fn hook_calc(srv: &mut Server, x: i32, y: i32, z: i32, hook: u16, removing: bool, notify: bool, wire_idx: i32, wire: Option<u16>) {
    let fi = hook & 3;
    let (dx, dz) = h_offset(fi);
    let was_att = hook & 4 != 0;
    let was_pow = hook & 8 != 0;
    let suspended = !solid_top(srv, x, y - 1, z);
    let mut attached = !removing;
    let mut powered = false;
    let mut other = 0;
    let mut wires: [Option<u16>; 42] = [None; 42];
    for j in 1..42 {
        let (qx, qz) = (x + dx * j, z + dz * j);
        let mut st = srv.world.get(qx, y, qz);
        if st >> 4 == 131 {
            if st & 3 == (fi + 2) & 3 {
                other = j;
            }
            break;
        }
        if st >> 4 != 132 && j != wire_idx {
            wires[j as usize] = None;
            attached = false;
        } else {
            if j == wire_idx {
                st = wire.unwrap_or(st);
            }
            let armed = st & 8 == 0;
            let wpow = st & 1 != 0;
            let wsus = st & 2 != 0;
            attached &= wsus == suspended;
            powered |= armed && wpow;
            wires[j as usize] = Some(st);
            if j == wire_idx {
                tick::schedule(srv, x, y, z, 131, 10);
                attached &= armed;
            }
        }
    }
    attached &= other > 1;
    powered &= attached;
    let base = if attached { 4 } else { 0 } | if powered { 8 } else { 0 };
    if other > 0 {
        let (ox, oz) = (x + dx * other, z + dz * other);
        let ofi = (fi + 2) & 3;
        tick::set_block(srv, ox, y, oz, (131 << 4) | base | ofi);
        hook_notify(srv, ox, y, oz, ofi);
        hook_sound(srv, ox, y, oz, attached, powered, was_att, was_pow);
    }
    hook_sound(srv, x, y, z, attached, powered, was_att, was_pow);
    if !removing {
        tick::set_block(srv, x, y, z, (131 << 4) | base | fi);
        if notify {
            hook_notify(srv, x, y, z, fi);
        }
    }
    if was_att != attached {
        for k in 1..other {
            let (qx, qz) = (x + dx * k, z + dz * k);
            if let Some(w) = wires[k as usize] {
                if srv.world.get(qx, y, qz) >> 4 != 0 {
                    tick::set_block(srv, qx, y, qz, (w & !4) | if attached { 4 } else { 0 });
                }
            }
        }
    }
}

/// akj.a(adm, cj, alz, pr, zx) onBlockPlacedBy
pub fn hook_placed(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    if s >> 4 == 131 {
        hook_calc(srv, x, y, z, s, false, false, -1, None);
    }
}

/// akj.a(adm, cj, alz, afh) onNeighborBlockChange (e(): 가로 이웃 중 보통 블록이 없으면 떨어짐, 그다음 붙은 블록)
fn hook_neighbor(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    let any = [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().any(|&(dx, dz)| normal_cube(srv, x + dx, y, z + dz));
    if !any {
        drop_and_clear(srv, x, y, z);
        return;
    }
    let (dx, dz) = h_offset(((s & 3) + 2) & 3);
    if !normal_cube(srv, x + dx, y, z + dz) {
        drop_and_clear(srv, x, y, z);
    }
}

/// akj.b(adm, cj, alz) breakBlock — 옛 상태로
fn hook_broken(srv: &mut Server, x: i32, y: i32, z: i32, old: u16) {
    let att = old & 4 != 0;
    let pow = old & 8 != 0;
    if att || pow {
        hook_calc(srv, x, y, z, old, true, false, -1, None);
    }
    if pow {
        hook_notify(srv, x, y, z, old & 3);
    }
}

/// aki.e(adm, cj, alz) 양쪽 고리에 알림 — 정품은 남(d)·서(e) 쪽으로만 찾는다
fn wire_notify_hooks(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    // cq.d = SOUTH(가로 색인 0), cq.e = WEST(1)
    for di in [0u16, 1] {
        let (dx, dz) = h_offset(di);
        for j in 1..42 {
            let (qx, qz) = (x + dx * j, z + dz * j);
            let st = srv.world.get(qx, y, qz);
            if st >> 4 == 131 {
                if st & 3 == (di + 2) & 3 {
                    hook_calc(srv, qx, y, qz, st, false, true, j, Some(state));
                }
                break;
            }
            if st >> 4 != 132 {
                break;
            }
        }
    }
}

/// aki.c(adm, cj, alz) onBlockAdded
fn wire_added(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    let sus = !solid_top(srv, x, y - 1, z);
    let st = (state & !2) | if sus { 2 } else { 0 };
    tick::set_block(srv, x, y, z, st);
    wire_notify_hooks(srv, x, y, z, st);
}

/// aki.a(adm, cj, alz, afh) onNeighborBlockChange: 받침이 바뀌면 떨어짐
fn wire_neighbor(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    let sus = s & 2 != 0;
    if sus != !solid_top(srv, x, y - 1, z) {
        drop_and_clear(srv, x, y, z);
    }
}

/// aki.a(adm, cj, alz, wn) onBlockHarvested: 가위면 disarmed (깃발 4 — 클라에 안 보냄)
pub fn wire_harvested(srv: &mut Server, x: i32, y: i32, z: i32, held: Option<&crate::proto::Item>) {
    let s = srv.world.get(x, y, z);
    if s >> 4 == 132 && held.is_some_and(|it| it.id == 359) {
        srv.world.set(x, y, z, s | 8);
    }
}

/// aki.a(adq, cj) 상자 (붙음·매달림에 따라)
fn wire_bounds(s: u16) -> (f64, f64) {
    let att = s & 4 != 0;
    let sus = s & 2 != 0;
    if !sus {
        (0.0, 0.09375)
    } else if !att {
        (0.0, 0.5)
    } else {
        (0.0625, 0.15625)
    }
}

/// aki.e(adm, cj) 세기 갱신
fn wire_update(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    if s >> 4 != 132 {
        return;
    }
    let was = s & 1 != 0;
    let (y0, y1) = wire_bounds(s);
    let b = (x as f64, y as f64 + y0, z as f64, x as f64 + 1.0, y as f64 + y1, z as f64 + 1.0);
    let hit = entities_in(srv, b, false);
    if hit != was {
        let st = (s & !1) | hit as u16;
        tick::set_block(srv, x, y, z, st);
        wire_notify_hooks(srv, x, y, z, st);
    }
    if hit {
        tick::schedule(srv, x, y, z, 132, 10);
    }
}

/// adm.b(null, aug) 의 엔티티가 하나라도 있나 (pk.aI() doesEntityNotTriggerPressurePlate 인 관전자는 뺌)
fn entities_in(srv: &Server, b: (f64, f64, f64, f64, f64, f64), _players_only: bool) -> bool {
    let ov = |x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64| x1 > b.0 && x0 < b.3 && y1 > b.1 && y0 < b.4 && z1 > b.2 && z0 < b.5;
    srv.players.iter().any(|p| p.joined && !p.dead && !p.spectator() && {
            let q = p.bb6();
            ov(q[0], q[1], q[2], q[3], q[4], q[5])
        })
        || srv.mobs.list.iter().any(|m| !m.removed && ov(m.b.bb.min.x, m.b.bb.min.y, m.b.bb.min.z, m.b.bb.max.x, m.b.bb.max.y, m.b.bb.max.z))
        || srv.entities.iter().any(|e| !e.removed && ov(e.x - 0.125, e.y, e.z - 0.125, e.x + 0.125, e.y + 0.25, e.z + 0.125))
        || crate::tnt::list().into_iter().any(|(ex, ey, ez)| ov(ex - 0.49, ey, ez - 0.49, ex + 0.49, ey + 0.98, ez + 0.49))
}

/// pk.Q() doBlockCollisions: 엔티티 상자(±0.001 줄임)가 걸친 칸의 철사가 꺼져 있으면 aki.e
fn wire_collisions(srv: &mut Server) {
    let mut boxes: Vec<(f64, f64, f64, f64, f64, f64)> = Vec::new();
    for p in &srv.players {
        if p.joined && !p.dead && !p.spectator() {
            let q = p.bb6();
            boxes.push((q[0], q[1], q[2], q[3], q[4], q[5]));
        }
    }
    for m in &srv.mobs.list {
        if !m.removed {
            boxes.push((m.b.bb.min.x, m.b.bb.min.y, m.b.bb.min.z, m.b.bb.max.x, m.b.bb.max.y, m.b.bb.max.z));
        }
    }
    for e in &srv.entities {
        if !e.removed {
            boxes.push((e.x - 0.125, e.y, e.z - 0.125, e.x + 0.125, e.y + 0.25, e.z + 0.125));
        }
    }
    let mut cells: Vec<Pos> = Vec::new();
    for b in boxes {
        let (x0, y0, z0) = ((b.0 + 0.001).floor() as i32, (b.1 + 0.001).floor() as i32, (b.2 + 0.001).floor() as i32);
        let (x1, y1, z1) = ((b.3 - 0.001).floor() as i32, (b.4 - 0.001).floor() as i32, (b.5 - 0.001).floor() as i32);
        for x in x0..=x1 {
            for y in y0.max(0)..=y1.min(255) {
                for z in z0..=z1 {
                    if srv.world.is_loaded(x >> 4, z >> 4) {
                        let s = srv.world.get(x, y, z);
                        if s >> 4 == 132 && s & 1 == 0 && !cells.contains(&(x, y, z)) {
                            cells.push((x, y, z));
                        }
                    }
                }
            }
        }
    }
    for (x, y, z) in cells {
        if srv.world.get(x, y, z) & 1 == 0 {
            wire_update(srv, x, y, z);
        }
    }
}

/// tick::set_block 에서: 블록 종류가 바뀌었을 때 옛 블록 breakBlock / 새 블록 onBlockAdded (Chunk.setBlockState 순서)
pub fn block_changed(srv: &mut Server, x: i32, y: i32, z: i32, old: u16, new: u16) {
    if old >> 4 == new >> 4 {
        return;
    }
    match old >> 4 {
        131 => hook_broken(srv, x, y, z, old),
        // aki.b breakBlock: powered 로 바꾼 옛 상태로 고리에 알림
        132 => wire_notify_hooks(srv, x, y, z, old | 1),
        _ => {}
    }
    if new >> 4 == 132 {
        wire_added(srv, x, y, z, new);
    }
}

/// aga.f(adm,cj) 일광 감지기 세기
pub fn update_daylight(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    let id = s >> 4;
    if !matches!(id, 151 | 178) {
        return;
    }
    let sky = srv.world.light(true, x, y + 1, z) as f32;
    let t = (srv.level.day_time().rem_euclid(24000)) as f32 / 24000.0;
    let sun = (t * std::f32::consts::TAU).sin().max(0.0);
    let mut v = (sky * sun + 0.5).floor() as i32;
    v = v.clamp(0, 15);
    if id == 178 {
        v = 15 - v;
    }
    if (s & 15) as i32 != v {
        tick::set_block(srv, x, y, z, (id << 4) | v as u16);
    }
}
