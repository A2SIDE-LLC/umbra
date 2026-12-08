//! 끈 (정품 `zz` ItemLead) 과 끈에 묶인 몹 (`ps` 의 bo leashed · bp leashedTo · bq 읽은 NBT, `py.ca` 끌기).
//! 울타리 매듭 엔티티는 crate::hanging 의 HKind::Knot (`up` EntityLeashKnot).
//!
//! - 몹 우클릭 `ps.e(wn)`: 나에게 묶였으면 풀기(크리에이티브가 아니면 끈 떨굼), 끈을 들었고 묶을 수 있으면(`cb`: 안 묶였고 IMob 아님,
//!   길든 동물은 주인만) 묶고 하나 줄임
//! - 울타리 우클릭 `agt.a` → `zz.a(wn, adm, cj)`: 그 플레이어에게 묶인 몹(±7)을 매듭으로 옮김 (매듭은 있으면 그것, 없으면 새로)
//! - 매듭 우클릭 `up.e`: 끈을 들었으면 내 몹을 매듭에, 아니면 매듭을 없앰(크리에이티브면 묶인 몹을 떨굼 없이 풂)
//! - 틱 `ps.ca`: 읽은 NBT 를 풀이(`ps.n`), 죽었거나 묶은 쪽이 없어지면 풂(떨굼) /
//!   `py.ca` (땅 몹): 집 = 묶은 쪽 자리 반지름 5, 처음이면 rp(1.0) 작업 2, 4 넘으면 길찾기 1.0, 6 넘으면 속도 끌기 ×0.4, 10 넘으면 풂.
//!   앉은 길든 동물은 10 넘을 때만 풂
//! - S1B 1 (hl(1, 몹, 묶은 쪽|null)): 묶기·풀기·새로 보는 사람에게
//! - 저장 `ps.b(dn)`: Leashed + Leash {UUIDMost, UUIDLeast} (생물) 또는 {X, Y, Z} (매듭)

use crate::mob::{ai, Extra, Kind, Mob};
use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use crate::server::Server;

/// agt BlockFence: 나무 울타리 85 · 네더 벽돌 울타리 113 · 가문비~아카시아 188..192
pub fn is_fence(state: u16) -> bool {
    matches!(state >> 4, 85 | 113 | 188..=192)
}

/// ps.cb() allowLeashing
fn can_leash(m: &Mob) -> bool {
    !m.leashed && !m.kind.imob()
}

/// py 를 상속하는가 (박쥐 tt·오징어 tx 는 ps 바로 아래라 끌기가 없다)
fn creature(k: Kind) -> bool {
    !matches!(k, Kind::Bat | Kind::Squid)
}

/// qa EntityTameable (늑대·오셀롯) 의 (길듦, 주인, 앉음)
fn tame_info(m: &Mob) -> Option<(bool, Option<u128>, bool)> {
    match (&m.x, m.kind) {
        (Extra::Animal(a), Kind::Wolf | Kind::Ocelot) => Some((a.tamed, a.owner, a.sitting)),
        _ => None,
    }
}

fn s1b(eid: i32, holder: Option<i32>) -> Out {
    let mut o = Out::id(0x1B);
    o.i32(eid).i32(holder.unwrap_or(-1)).u8(1);
    o
}

/// la.a(pk, ff) sendToAllTrackingEntity: 몹을 보는 사람에게
fn send_watchers(srv: &Server, eid: i32, o: &Out) {
    let Some(m) = srv.mobs.list.iter().find(|m| m.eid == eid) else { return };
    for p in &srv.players {
        if m.track.watchers.contains(&p.eid) {
            p.conn.send_raw(o.0.clone());
        }
    }
}

/// ps.a(pk, boolean) setLeashedToEntity
pub fn attach(srv: &mut Server, eid: i32, holder: i32, send: bool) {
    let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) else { return };
    m.leashed = true;
    m.leash = Some(holder);
    if send {
        send_watchers(srv, eid, &s1b(eid, Some(holder)));
    }
}

/// ps.a(boolean send, boolean drop) clearLeashed
pub fn clear(srv: &mut Server, eid: i32, send: bool, drop: bool) {
    let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) else { return };
    if !m.leashed {
        return;
    }
    m.leashed = false;
    m.leash = None;
    let (x, y, z) = (m.b.pos.x, m.b.pos.y, m.b.pos.z);
    if drop {
        // pk.a(zw, 1) → a(zx, 0.0F) entityDropItem
        crate::entity::spawn_item(srv, x, y, z, Item::new(420, 1, 0), false);
    }
    if send {
        send_watchers(srv, eid, &s1b(eid, None));
    }
}

/// 손에 든 것 하나 줄이기 (wn.u: 크리에이티브는 원래 개수로 되돌림)
fn use_one(srv: &mut Server, i: usize) {
    if srv.players[i].creative() {
        return;
    }
    let slot = srv.players[i].inv.held;
    if let Some(s) = &mut srv.players[i].inv.main[slot] {
        s.count -= 1;
        if s.count <= 0 {
            srv.players[i].inv.main[slot] = None;
        }
    }
    srv.send_slot(i, 36 + slot as i16);
}

/// ps.e(wn) 앞부분 — 받았으면 true (그 뒤 몹 상호작용은 하지 않음)
pub fn interact(srv: &mut Server, i: usize, eid: i32) -> bool {
    let peid = srv.players[i].eid;
    let puuid = srv.players[i].uuid;
    let Some(m) = srv.mobs.list.iter().find(|m| m.eid == eid) else { return false };
    if m.leashed && m.leash == Some(peid) {
        let creative = srv.players[i].creative();
        clear(srv, eid, true, !creative);
        return true;
    }
    let held_lead = srv.players[i].inv.held_item().is_some_and(|h| h.id == 420);
    if held_lead && can_leash(m) {
        let ok = match tame_info(m) {
            None | Some((false, _, _)) => true,
            // qa.e(pr) isOwner
            Some((true, owner, _)) => owner == Some(puuid),
        };
        if ok {
            attach(srv, eid, peid, true);
            use_one(srv, i);
            return true;
        }
    }
    false
}

/// 상자 [x−7, x+7] 안에서 holder 에게 묶인 몹들 (adm.a(ps.class, aug))
fn leashed_near(srv: &Server, holder: i32, c: (f64, f64, f64)) -> Vec<i32> {
    let r = 7.0;
    let bb = crate::mob::phys::Aabb::new(c.0 - r, c.1 - r, c.2 - r, c.0 + r, c.1 + r, c.2 + r);
    srv.mobs.list.iter().filter(|m| !m.removed && m.leashed && m.leash == Some(holder) && m.b.bb.intersects(&bb)).map(|m| m.eid).collect()
}

/// zz.a(wn, adm, cj) attachToFence — 옮긴 몹이 있으면 true
pub fn attach_to_fence(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> bool {
    let peid = srv.players[i].eid;
    let mobs = leashed_near(srv, peid, (x as f64, y as f64, z as f64));
    if mobs.is_empty() {
        return false;
    }
    let knot = crate::hanging::knot_at(srv, (x, y, z), true).unwrap();
    for e in mobs {
        attach(srv, e, knot, true);
    }
    true
}

/// zz.a onItemUse: 울타리면 늘 true (붙인 게 없어도)
pub fn use_on_block(srv: &mut Server, i: usize, held: &Item, x: i32, y: i32, z: i32) -> bool {
    if held.id != 420 || !is_fence(srv.world.get(x, y, z)) {
        return false;
    }
    attach_to_fence(srv, i, x, y, z);
    true
}

/// up.e(wn)
pub fn knot_interact(srv: &mut Server, i: usize, h: &crate::hanging::Hanging) {
    let peid = srv.players[i].eid;
    let mut moved = false;
    if srv.players[i].inv.held_item().is_some_and(|it| it.id == 420) {
        for e in leashed_near(srv, peid, (h.x, h.y, h.z)) {
            attach(srv, e, h.eid, true);
            moved = true;
        }
    }
    if !moved {
        crate::hanging::remove_knot(srv, h.eid);
        if srv.players[i].creative() {
            for e in leashed_near(srv, h.eid, (h.x, h.y, h.z)) {
                clear(srv, e, true, false);
            }
        }
    }
}

/// ps.n(): 읽은 Leash 태그를 묶은 쪽으로 (몹 틱 앞에서 — ps.ca 의 맨 앞)
pub fn resolve_pending(srv: &mut Server) {
    let pending: Vec<(i32, Compound, crate::mob::phys::Aabb)> = srv.mobs.list.iter().filter(|m| !m.removed && m.leash_tag.is_some()).map(|m| (m.eid, m.leash_tag.clone().unwrap(), m.b.bb)).collect();
    for (eid, t, bb) in pending {
        let mut holder = None;
        let mut cleared = false;
        if t.has("UUIDMost") && t.has("UUIDLeast") {
            let u = ((t.int("UUIDMost") as u64 as u128) << 64) | t.int("UUIDLeast") as u64 as u128;
            // aR().b(10, 10, 10) 안의 pr (플레이어·몹)
            let area = crate::mob::phys::Aabb::new(bb.min.x - 10.0, bb.min.y - 10.0, bb.min.z - 10.0, bb.max.x + 10.0, bb.max.y + 10.0, bb.max.z + 10.0);
            holder = srv
                .players
                .iter()
                .filter(|p| p.joined)
                .find(|p| p.uuid == u && crate::mob::player_ent(p).bb.intersects(&area))
                .map(|p| p.eid)
                .or_else(|| srv.mobs.list.iter().find(|m| !m.removed && m.uuid == u && m.b.bb.intersects(&area)).map(|m| m.eid));
        } else if t.has("X") && t.has("Y") && t.has("Z") {
            let pos = (t.int("X") as i32, t.int("Y") as i32, t.int("Z") as i32);
            holder = crate::hanging::knot_at(srv, pos, true);
        } else {
            cleared = true;
        }
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
            m.leash_tag = None;
            if cleared {
                // a(false, true): 떨굼만
                m.leashed = false;
                m.leash = None;
                let (x, y, z) = (m.b.pos.x, m.b.pos.y, m.b.pos.z);
                crate::entity::spawn_item(srv, x, y, z, Item::new(420, 1, 0), false);
            } else {
                m.leash = holder;
            }
        }
    }
}

/// 묶은 쪽 자리 (몹 틱 안에서, 서버 없이): 플레이어·몹은 c.ents, 매듭은 hanging
fn holder_pos(c: &crate::mob::Ctx, eid: i32) -> Option<(f64, f64, f64)> {
    if let Some(e) = c.ents.iter().find(|e| e.eid == eid) {
        return Some((e.pos.x, e.pos.y, e.pos.z));
    }
    crate::hanging::knot_pos(eid)
}

/// ps.ca() + py.ca(): tick_one 끝에서. 풀어야 하면 Fx::Unleash
pub fn tick(m: &mut Mob, c: &crate::mob::Ctx, fx: &mut Vec<crate::mob::Fx>) {
    use crate::mob::Fx;
    if m.leashed {
        // ps.ca: !ai() isEntityAlive 또는 묶은 쪽이 없음/죽음(I)
        let alive = !m.removed && m.health > 0.0;
        let hp = m.leash.and_then(|h| holder_pos(c, h));
        if !alive || hp.is_none() {
            fx.push(Fx::Unleash { eid: m.eid, send: true, drop: true });
            m.leashed = false;
            m.leash = None;
        }
    }
    if !creature(m.kind) {
        return;
    }
    let hp = if m.leashed { m.leash.and_then(|h| holder_pos(c, h)) } else { None };
    if let Some((hx, hy, hz)) = hp {
        // py.a(cj, 5) setHomeArea (자리를 int 로 자름)
        m.home = Some(((hx as i32, hy as i32, hz as i32), 5.0));
        let (dx, dy, dz) = (hx - m.b.pos.x, hy - m.b.pos.y, hz - m.b.pos.z);
        // pk.g(pk) getDistanceToEntity (float)
        let dist = ((dx * dx + dy * dy + dz * dz) as f32).sqrt();
        if let Some((_, _, true)) = tame_info(m) {
            if dist > 10.0 {
                fx.push(Fx::Unleash { eid: m.eid, send: true, drop: true });
                m.leashed = false;
                m.leash = None;
            }
            return;
        }
        if !m.leash_follow {
            // i.a(2, c): rp MoveTowardsRestriction(1.0), sv.a(false) avoidsWater 끔
            m.tasks.add(2, ai::Task::Villager(crate::mob::villager::VTask::Restrict { speed: 1.0, t: crate::mob::phys::DVec3::ZERO }));
            m.nav.flags.avoid_water = false;
            m.leash_follow = true;
        }
        // py.o(float) — 말 tp.o: 6 넘고 먹는 중(cy, 깃발 32)이면 먹기 그만(r(false))
        if m.kind == Kind::Horse && dist > 6.0 {
            if let Extra::Animal(a) = &mut m.x {
                if a.eating {
                    a.eating = false;
                    m.meta_dirty = true;
                }
            }
        }
        if dist > 4.0 {
            if let Some(t) = c.ents.iter().find(|e| Some(e.eid) == m.leash) {
                let t = t.clone();
                m.move_to_ent(c, &t, 1.0);
            } else {
                // 매듭: sw.a(pk, double) 는 엔티티(매듭) 자리·상자 아래로 길을 찾는다
                m.move_to(c, hx, hy - 0.125, hz, 1.0);
            }
        }
        if dist > 6.0 {
            let d = dist as f64;
            let (ax, ay, az) = (dx / d, dy / d, dz / d);
            m.b.vel.x += ax * ax.abs() * 0.4;
            m.b.vel.y += ay * ay.abs() * 0.4;
            m.b.vel.z += az * az.abs() * 0.4;
        }
        if dist > 10.0 {
            fx.push(Fx::Unleash { eid: m.eid, send: true, drop: true });
            m.leashed = false;
            m.leash = None;
        }
    } else if !m.leashed && m.leash_follow {
        // i.a(c) 지움, sv.a(true), cj() detachHome
        m.leash_follow = false;
        m.tasks.remove_where(|t| matches!(t, ai::Task::Villager(crate::mob::villager::VTask::Restrict { speed, .. }) if *speed == 1.0));
        m.nav.flags.avoid_water = true;
        m.home = None;
    }
}

/// ps.b(dn) 의 Leashed·Leash
pub fn write(m: &Mob, t: &mut Compound) {
    t.set("Leashed", Tag::Byte(m.leashed as i8));
    t.remove("Leash");
    if !m.leashed {
        return;
    }
    if let Some(tag) = &m.leash_tag {
        t.set("Leash", Tag::Compound(tag.clone()));
        return;
    }
    let Some(h) = m.leash else { return };
    let mut l = Compound::new();
    if let Some(p) = crate::hanging::with(|s| s.list.iter().find(|k| k.eid == h).map(|k| k.pos)) {
        l.set("X", Tag::Int(p.0));
        l.set("Y", Tag::Int(p.1));
        l.set("Z", Tag::Int(p.2));
    } else if let Some(u) = HOLDER_UUID.with(|c| c.borrow().get(&h).copied()) {
        l.set("UUIDMost", Tag::Long((u >> 64) as u64 as i64));
        l.set("UUIDLeast", Tag::Long(u as u64 as i64));
    } else {
        return;
    }
    t.set("Leash", Tag::Compound(l));
}

thread_local! {
    /// 저장 때 묶은 쪽 eid → UUID (store_all 앞에서 채움)
    static HOLDER_UUID: std::cell::RefCell<std::collections::HashMap<i32, u128>> = Default::default();
}

/// 저장 직전: 플레이어·몹 eid → UUID 표
pub fn prepare_save(srv: &Server) {
    let mut map = std::collections::HashMap::new();
    for p in &srv.players {
        map.insert(p.eid, p.uuid);
    }
    for m in &srv.mobs.list {
        map.insert(m.eid, m.uuid);
    }
    HOLDER_UUID.with(|c| *c.borrow_mut() = map);
}

/// ps.a(dn) 의 Leashed·Leash
pub fn read(m: &mut Mob, t: &Compound) {
    m.leashed = t.boolean("Leashed");
    if m.leashed {
        if let Some(l) = t.compound("Leash") {
            m.leash_tag = Some(l.clone());
        }
    }
}

/// 새로 보는 사람에게 (lh.b(lf): ps.cd() != null 이면 hl(1))
pub fn spawn_extra(m: &Mob) -> Option<Out> {
    if m.leashed {
        m.leash.map(|h| s1b(m.eid, Some(h)))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mob::{self, Kind};

    fn setup(tag: &str) -> (Server, i32) {
        let mut s = crate::randtick::tests::overworld(tag);
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5));
        s.players[0].mode = 0;
        crate::hanging::with(|t| t.list.clear());
        let e = mob::add(&mut s, Mob::new(Kind::Cow, 2.5, 4.0, 0.5, 7));
        (s, e)
    }

    #[test]
    fn leash_and_unleash_by_player() {
        let (mut s, cow) = setup("lead-1");
        s.players[0].inv.held = 0;
        s.players[0].inv.main[0] = Some(Item::new(420, 2, 0));
        assert!(interact(&mut s, 0, cow));
        let peid = s.players[0].eid;
        let m = s.mobs.list.iter().find(|m| m.eid == cow).unwrap();
        assert!(m.leashed && m.leash == Some(peid));
        assert_eq!(s.players[0].inv.main[0].as_ref().map(|i| i.count), Some(1));
        // 한 번 더 누르면 풀리고 끈 떨굼
        let before = s.entities.len();
        assert!(interact(&mut s, 0, cow));
        assert!(!s.mobs.list.iter().find(|m| m.eid == cow).unwrap().leashed);
        assert_eq!(s.entities.len(), before + 1);
        // 좀비(IMob)는 못 묶음
        let z = mob::add(&mut s, Mob::new(Kind::Zombie, 3.5, 4.0, 0.5, 8));
        assert!(!interact(&mut s, 0, z));
        crate::hanging::with(|t| t.list.clear());
    }

    #[test]
    fn fence_knot_holds_and_nbt_round_trip() {
        let (mut s, cow) = setup("lead-2");
        let peid = s.players[0].eid;
        attach(&mut s, cow, peid, false);
        crate::tick::set_block_quiet(&mut s, 1, 4, 3, 85 << 4);
        assert!(attach_to_fence(&mut s, 0, 1, 4, 3));
        let knot = crate::hanging::knot_at(&mut s, (1, 4, 3), false).expect("매듭");
        let m = s.mobs.list.iter().find(|m| m.eid == cow).unwrap();
        assert_eq!(m.leash, Some(knot));
        let mut t = Compound::new();
        write(m, &mut t);
        assert_eq!((t.int("Leashed"), t.compound("Leash").map(|l| (l.int("X"), l.int("Y"), l.int("Z")))), (1, Some((1, 4, 3))));
        // 읽기 → 다음 틱 앞에서 그 칸 매듭(이미 있음)에 묶임
        let mut m2 = Mob::new(Kind::Cow, 2.5, 4.0, 1.5, 9);
        read(&mut m2, &t);
        let e2 = mob::add(&mut s, m2);
        resolve_pending(&mut s);
        assert_eq!(s.mobs.list.iter().find(|m| m.eid == e2).unwrap().leash, Some(knot));
        // 매듭을 맨손으로 누르면 매듭이 없어지고, 다음 틱에 몹은 끈을 떨구고 풀림
        let h = crate::hanging::with(|t| t.list.iter().find(|h| h.eid == knot).cloned()).unwrap();
        let hs = s.players[0].inv.held;
        s.players[0].inv.main[hs] = None;
        knot_interact(&mut s, 0, &h);
        assert!(crate::hanging::knot_pos(knot).is_none());
        let before = s.entities.len();
        crate::mob::tick(&mut s);
        assert!(!s.mobs.list.iter().find(|m| m.eid == cow).unwrap().leashed);
        assert!(s.entities.len() >= before + 2, "두 몹 모두 끈 떨굼");
        crate::hanging::with(|t| t.list.clear());
    }

    #[test]
    fn pulled_when_far_and_breaks_beyond_ten() {
        let (mut s, cow) = setup("lead-3");
        let peid = s.players[0].eid;
        attach(&mut s, cow, peid, false);
        // 7 칸 떨어짐 → 끌기 (x 쪽 속도가 플레이어 쪽으로)
        s.mobs.list.iter_mut().find(|m| m.eid == cow).unwrap().place(7.5, 4.0, 0.5, 0.0, 0.0);
        let k = s.mobs.list.iter().position(|m| m.eid == cow).unwrap();
        let mut m = s.mobs.list.remove(k);
        let ents = crate::mob::living::snapshot(&s);
        let c = crate::mob::living::ctx(&s, &ents);
        let mut fx = Vec::new();
        let v0 = m.b.vel.x;
        tick(&mut m, &c, &mut fx);
        assert!((m.b.vel.x - v0 - (-1.0f64 * 1.0 * 0.4)).abs() < 1e-6, "dx/d=-1 → -0.4: {}", m.b.vel.x - v0);
        assert!(m.leashed && fx.is_empty() && m.home.is_some() && m.leash_follow);
        // 11 칸 → 풀림
        m.place(11.6, 4.0, 0.5, 0.0, 0.0);
        tick(&mut m, &c, &mut fx);
        assert!(!m.leashed && fx.iter().any(|f| matches!(f, crate::mob::Fx::Unleash { drop: true, .. })));
        // 다음 틱: 집·작업 정리
        tick(&mut m, &c, &mut fx);
        assert!(!m.leash_follow && m.home.is_none());
        crate::hanging::with(|t| t.list.clear());
    }
}
