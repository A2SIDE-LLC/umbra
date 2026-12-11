//! ---- s1122 ---- 1.12.2 방패 막기 · 불사의 토템. 1.8.9 서버는 이 길로 오지 않는다 (tick::hurt_ex 가 combat::on 일 때만 부름).
//! 대조한 정품 1.12.2 서버 클래스: vp.a(ur,float) attackEntityFrom 막기 갈래 · vp.f(ur) canBlockDamageSource ·
//! vp.cO() isActiveItemStackBlocking · vp.c(vp) blockUsingShield · aed.c(vp) (도끼) · aed.m(boolean) disableShield ·
//! aed.j(float) damageShield · ajm ItemShield · vp.e(ur) checkTotemDeathProtection · vg.f(float,float) getVectorForRotation.

use crate::server::Server;
use std::cell::Cell;

pub const SHIELD: i16 = 442;
pub const TOTEM: i16 = 449;

/// 막을 수 있는 피해의 출처 (ur.v() getDamageLocation 과 ur.i() getTrueSource 일부)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Src {
    /// ur.v(): 직접 엔티티 위치 (화살이면 화살)
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub attacker: Attacker,
    /// ur.a() isProjectile — 참이면 vp.c(때린 쪽) 넉백·도끼 검사를 안 함
    pub projectile: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Attacker {
    None,
    Player(usize),
    Mob(i32),
}

thread_local! {
    static SRC: Cell<Option<Src>> = const { Cell::new(None) };
}

/// 다음 tick::hurt_ex 한 번에 쓸 출처를 둔다 (부르는 쪽: 플레이어 근접·몹 근접·화살)
pub fn set(s: Src) {
    SRC.with(|c| c.set(Some(s)));
}

/// 플레이어 i 의 근접 공격 (ur.a(aed) causePlayerDamage — 직접 엔티티 = 때린 플레이어)
pub fn set_player(srv: &Server, i: usize) {
    let p = &srv.players[i];
    set(Src { x: p.x, y: p.y, z: p.z, attacker: Attacker::Player(i), projectile: false });
}

/// hurt_ex 맨 앞에서 늘 꺼낸다 (남은 값이 다음 피해로 새지 않게)
pub fn take() -> Option<Src> {
    SRC.with(|c| c.take())
}

/// vp.cG() 쓰는 중 · vp.bo activeItemStack
pub fn active_stack(p: &crate::player::Player) -> Option<&crate::proto::Item> {
    p.using?;
    if p.v12.using_off {
        p.inv.offhand.as_ref()
    } else {
        p.inv.held_item()
    }
}

/// vp.cO(): 쓰는 것이 BLOCK 동작 (1.12 는 방패 ajm 만) 이고 e(bo) − bp >= 5 — 72000 − 남은 틱 = 쓴 틱 수 ≥ 5.
/// 미확인: 정품 bp 는 쓰기 시작한 틱의 엔티티 갱신에서 바로 1 줄어든다 — isrv srv.tick − 시작 과 한 틱 어긋날 수 있다
pub fn blocking(srv: &Server, i: usize) -> bool {
    let p = &srv.players[i];
    match (p.using, active_stack(p)) {
        (Some(start), Some(it)) if it.id == SHIELD => srv.tick.saturating_sub(start) >= 5,
        _ => false,
    }
}

/// vg.f(pitch, yaw) getVectorForRotation (rk.a sin · rk.b cos 표)
pub fn look(pitch: f32, yaw: f32) -> (f64, f64, f64) {
    use crate::mob::phys::{mc_cos, mc_sin};
    let k = std::f32::consts::PI / 180.0;
    let f = mc_cos(-yaw * k - std::f32::consts::PI);
    let f1 = mc_sin(-yaw * k - std::f32::consts::PI);
    let f2 = -mc_cos(-pitch * k);
    let f3 = mc_sin(-pitch * k);
    ((f1 * f2) as f64, f3 as f64, (f * f2) as f64)
}

/// vp.f(ur) 의 방향 검사: (맞는 쪽 − 출처) 정규화 → y 0 → 맞는 쪽 시선과 내적 < 0
pub fn facing(victim: (f64, f64, f64), pitch: f32, yaw: f32, src: (f64, f64, f64)) -> bool {
    let (dx, dy, dz) = (victim.0 - src.0, victim.1 - src.1, victim.2 - src.2);
    // bhe.a() normalize: 길이 < 1.0E-4 이면 0 벡터
    let len = (dx * dx + dy * dy + dz * dz).sqrt();
    let (nx, nz) = if len < 1.0e-4 { (0.0, 0.0) } else { (dx / len, dz / len) };
    let l = look(pitch, yaw);
    nx * l.0 + nz * l.2 < 0.0
}

/// vp.f(ur): !ur.e() (막을 수 없는 피해 아님 — isrv armor=true) && cO() && 위치 있음 && 방향
pub fn can_block(srv: &Server, i: usize, armor: bool, s: &Src) -> bool {
    if !armor || !blocking(srv, i) {
        return false;
    }
    let p = &srv.players[i];
    facing((p.x, p.y, p.z), p.pitch, p.yaw, (s.x, s.y, s.z))
}

/// 막았을 때 피해 전 효과: aed.j(피해) 방패 닳기 → (발사체 아니면) vp.c(때린 쪽) 넉백 0.5 · aed.c 도끼면 m(true)
pub fn on_block(srv: &mut Server, i: usize, dmg: f32, s: &Src) {
    damage_shield(srv, i, dmg);
    if s.projectile {
        return;
    }
    let (vx, vz) = (srv.players[i].x, srv.players[i].z);
    match s.attacker {
        Attacker::Mob(eid) => {
            // attacker.a(this, 0.5F, this.p − attacker.p, this.r − attacker.r)
            if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
                let (dx, dz) = (vx - m.b.pos.x, vz - m.b.pos.z);
                crate::mob::living::knock_back12_s(m, 0.5, dx, dz);
            }
        }
        Attacker::Player(a) => {
            // 플레이어 때린 쪽: 서버 쪽 움직임만 바뀌고 ax() 가 없어 S12 를 안 보낸다 (클라가 위치 주인) — isrv 는 아무것도 안 함
            // aed.c(vp): 때린 쪽 주손 co() 가 도끼 agy 면 m(true): 0.25 + 효율×0.05 + 0.75 ≥ 1 > nextFloat → 늘
            let axe = srv.players.get(a).and_then(|q| q.inv.held_item()).is_some_and(|h| is_axe(h.id));
            if axe {
                disable(srv, i);
            }
        }
        Attacker::None => {}
    }
}

/// agy ItemAxe: 나무 271 · 돌 275 · 철 258 · 다이아 279 · 금 286 (v5 도끼 포함)
pub fn is_axe(id: i16) -> bool {
    matches!(id, 258 | 271 | 275 | 279 | 286) || crate::v5::item::tool(id as i32).is_some_and(|t| t.kind == crate::v5::item::ToolKind::Axe)
}

/// aed.m(true) 성공 갈래: dt().a(방패, 100) · cN() resetActiveHand · 상태 30
pub fn disable(srv: &mut Server, i: usize) {
    crate::v1122::combat::set_cooldown(srv, i, SHIELD, 100);
    let p = &mut srv.players[i];
    p.using = None;
    p.v12.using_off = false;
    let mut st = crate::proto::Out::id(0x1A);
    st.i32(p.eid).i8(30);
    srv.broadcast(st);
}

/// aed.j(float): 피해 ≥ 3 이고 쓰는 것이 방패면 1 + floor(피해) 만큼 닳기 (aip.a(int, vp): 창작 아님 · 불굴).
/// 부서지면 그 손 비우기 · 깨짐 통계 · vp.b(aip) entity.item.break · item.shield.break 0.8
pub fn damage_shield(srv: &mut Server, i: usize, dmg: f32) {
    if dmg < 3.0 {
        return;
    }
    let off = srv.players[i].v12.using_off;
    let creative = srv.players[i].creative();
    let p = &mut srv.players[i];
    let held = p.inv.held;
    let slot = if off { &mut p.inv.offhand } else { &mut p.inv.main[held] };
    let Some(it) = slot.as_mut() else { return };
    if it.id != SHIELD || creative {
        return;
    }
    let n = 1 + dmg.floor() as i32;
    let before = it.clone();
    let broken = crate::enchant::with_rng(|r| crate::enchant::damage_item(it, n, false, r));
    let after_dmg = it.damage;
    let win = if off { 45 } else { 36 + held as i16 };
    if broken {
        *slot = None;
        p.using = None;
        p.v12.using_off = false;
        let (eid, x, y, z) = (p.eid, p.x, p.y, p.z);
        srv.add_stat(i, "stat.breakItem.minecraft.shield", 1);
        let r1 = crate::tick::rand_f32(srv);
        crate::mob::sound_except(srv, Some(eid), "entity.item.break", x, y, z, 0.8, 0.8 + r1 * 0.4);
        let r2 = crate::tick::rand_f32(srv);
        crate::mob::sound_except(srv, Some(eid), "item.shield.break", x, y, z, 0.8, 0.8 + r2 * 0.4);
    }
    super::advance::on_item_damaged(srv, i, &before, after_dmg);
    srv.send_slot(i, win);
}

/// vp.e(ur) checkTotemDeathProtection: ur.g() (outOfWorld) 가 아니면 주손 → 보조손 순으로 토템 찾기.
/// 찾으면 하나 줄이고 통계 · 체력 1 · bZ() 효과 다 지움 · 재생(10) 900 세기 1 · 흡수(22) 100 세기 1 · 상태 35. 썼으면 true
pub fn totem(srv: &mut Server, i: usize, void: bool) -> bool {
    if void {
        return false;
    }
    let p = &mut srv.players[i];
    let held = p.inv.held;
    let (slot, win) = if p.inv.main[held].as_ref().is_some_and(|it| it.id == TOTEM) {
        (&mut p.inv.main[held], 36 + held as i16)
    } else if p.inv.offhand.as_ref().is_some_and(|it| it.id == TOTEM) {
        (&mut p.inv.offhand, 45)
    } else {
        return false;
    };
    if let Some(it) = slot {
        it.count -= 1;
        if it.count <= 0 {
            *slot = None;
        }
    }
    p.health = 1.0;
    let eid = p.eid;
    srv.send_slot(i, win);
    // oq: b(qs.b(air.cY)) stat.useItem · m.y (USED_TOTEM 발전과제 — 미구현)
    srv.add_stat(i, "stat.useItem.minecraft.totem_of_undying", 1);
    // ---- isrv12b ---- m.? used_totem
    super::advance::used_totem(srv, i, &crate::proto::Item { id: TOTEM, count: 1, damage: 0, tag: None });
    crate::potion::clear(srv, i);
    crate::potion::add(srv, i, crate::potion::Effect { id: 10, amp: 1, dur: 900, ambient: false, particles: true });
    crate::potion::add(srv, i, crate::potion::Effect { id: 22, amp: 1, dur: 100, ambient: false, particles: true });
    let mut st = crate::proto::Out::id(0x1A);
    st.i32(eid).i8(35);
    srv.broadcast(st);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_south_is_plus_z() {
        // yaw 0 = 남쪽(+z), pitch 0
        let l = look(0.0, 0.0);
        assert!(l.0.abs() < 1e-6 && (l.2 - 1.0).abs() < 1e-6, "{l:?}");
    }

    #[test]
    fn facing_blocks_front_only() {
        // 맞는 쪽 (0,0,0) 이 남쪽(+z) 을 본다. 출처가 +z 앞이면 막고, −z 뒤면 못 막는다
        assert!(facing((0.0, 0.0, 0.0), 0.0, 0.0, (0.0, 0.0, 2.0)));
        assert!(!facing((0.0, 0.0, 0.0), 0.0, 0.0, (0.0, 0.0, -2.0)));
        // 옆 (정확히 90°) 은 내적 0 → 못 막음
        assert!(!facing((0.0, 0.0, 0.0), 0.0, 0.0, (2.0, 0.0, 0.0)));
        // 위에서 아래로 내려다봐도 y 는 버리므로 앞이면 막는다
        assert!(facing((0.0, 0.0, 0.0), 80.0, 0.0, (0.0, 3.0, 1.0)));
        // 같은 자리 (길이 < 1e-4) → 0 벡터 → 못 막음
        assert!(!facing((0.0, 0.0, 0.0), 0.0, 0.0, (0.0, 0.0, 0.0)));
    }

    #[test]
    fn axes() {
        for id in [258, 271, 275, 279, 286] {
            assert!(is_axe(id));
        }
        assert!(!is_axe(267) && !is_axe(SHIELD));
    }

    // ───── 서버 통째 시험 (test_server · eklise-version=1.12.2) ─────

    fn srv12(tag: &str) -> (Server, Vec<std::sync::mpsc::Receiver<crate::conn::Msg>>) {
        let mut srv = crate::server::test_server(tag, 2);
        srv.props.ver = crate::ver::SrvVer::V1_12_2;
        assert!(crate::v1122::combat::on(&srv));
        // server::start_inner 처럼 이 스레드의 아이템 표를 1.12.2 로 (thread_local — 다른 시험 스레드엔 안 샘)
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        (srv, Vec::new())
    }

    fn player(srv: &mut Server, rxs: &mut Vec<std::sync::mpsc::Receiver<crate::conn::Msg>>, x: f64, z: f64, yaw: f32) -> usize {
        let (conn, rx) = crate::conn::Conn::test();
        rxs.push(rx);
        let eid = 100 + srv.players.len() as i32;
        let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
        p.joined = true;
        p.x = x;
        p.y = 4.0;
        p.z = z;
        p.yaw = yaw;
        p.on_ground = true;
        p.health = 20.0;
        srv.players.push(p);
        srv.players.len() - 1
    }

    /// 받은 S19 (0x1A) 상태 번호들
    fn statuses(rx: &std::sync::mpsc::Receiver<crate::conn::Msg>, eid: i32) -> Vec<i8> {
        let mut v = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let crate::conn::Msg::Packet(b) = m {
                if b.len() == 6 && b[0] == 0x1A && i32::from_be_bytes([b[1], b[2], b[3], b[4]]) == eid {
                    v.push(b[5] as i8);
                }
            }
        }
        v
    }

    #[test]
    fn shield_blocks_front_after_warmup() {
        let (mut srv, mut rxs) = srv12("v12shield");
        // 막는 쪽 0 은 남쪽(+z, yaw 0) 을 보고, 때리는 쪽 1 은 +z 쪽 앞에 있다
        let v = player(&mut srv, &mut rxs, 0.5, 0.5, 0.0);
        let a = player(&mut srv, &mut rxs, 0.5, 2.0, 180.0);
        srv.players[v].inv.offhand = Some(crate::proto::Item::new(SHIELD, 1, 0));
        srv.tick = 1000;
        crate::v1122::hand::use_offhand(&mut srv, v);
        assert!(srv.players[v].v12.using_off && srv.players[v].using == Some(1000));
        // 4 틱째: 아직 못 막음 (vp.cO 5 틱)
        srv.tick = 1004;
        assert!(!blocking(&srv, v));
        srv.tick = 1005;
        assert!(blocking(&srv, v));
        let eid = srv.players[v].eid;
        statuses(&rxs[v], eid);
        set_player(&srv, a);
        let r = crate::tick::hurt_ex(&mut srv, v, 6.0, "death.attack.player", true);
        assert_eq!(r, None, "막으면 attackEntityFrom false");
        assert_eq!(srv.players[v].health, 20.0);
        let st = statuses(&rxs[v], eid);
        assert!(st.contains(&29) && !st.contains(&2), "{st:?}");
        // 방패 닳기: 6 ≥ 3 → 1 + 6 = 7
        assert_eq!(srv.players[v].inv.offhand.as_ref().unwrap().damage, 7);
        // 출처를 안 두면 (막을 수 없는 피해 길) 그대로 맞는다
        let r = crate::tick::hurt_ex(&mut srv, v, 2.0, "death.attack.generic", true);
        assert!(r.is_some());
        assert!(srv.players[v].health < 20.0);
    }

    #[test]
    fn shield_misses_from_behind_and_axe_disables() {
        let (mut srv, mut rxs) = srv12("v12shieldaxe");
        let v = player(&mut srv, &mut rxs, 0.5, 0.5, 0.0);
        let a = player(&mut srv, &mut rxs, 0.5, 2.0, 180.0);
        srv.players[v].inv.main[0] = Some(crate::proto::Item::new(SHIELD, 1, 0));
        srv.tick = 50;
        srv.players[v].using = Some(40);
        // 화살이 등 뒤(−z) 에서 오면 못 막는다
        set(Src { x: 0.5, y: 5.0, z: -3.0, attacker: Attacker::None, projectile: true });
        assert!(crate::tick::hurt_ex(&mut srv, v, 3.0, "death.attack.arrow", true).is_some());
        assert_eq!(srv.players[v].health, 17.0);
        // 도끼 든 플레이어가 앞에서 치면 막고 방패 100 틱 쿨다운 + 상태 30
        srv.players[v].hurt_time = 0;
        srv.players[a].inv.main[0] = Some(crate::proto::Item::new(279, 1, 0));
        let eid = srv.players[v].eid;
        statuses(&rxs[v], eid);
        set_player(&srv, a);
        assert_eq!(crate::tick::hurt_ex(&mut srv, v, 9.0, "death.attack.player", true), None);
        assert!(srv.players[v].using.is_none());
        assert!(crate::v1122::combat::cooling(&srv, v, SHIELD));
        let st = statuses(&rxs[v], eid);
        assert!(st.contains(&29) && st.contains(&30), "{st:?}");
    }

    #[test]
    fn totem_saves_but_not_from_void() {
        let (mut srv, mut rxs) = srv12("v12totem");
        let v = player(&mut srv, &mut rxs, 0.5, 0.5, 0.0);
        srv.players[v].inv.offhand = Some(crate::proto::Item::new(TOTEM, 1, 0));
        let eid = srv.players[v].eid;
        statuses(&rxs[v], eid);
        crate::tick::hurt_ex(&mut srv, v, 50.0, "death.attack.generic", true);
        assert_eq!(srv.players[v].health, 1.0);
        assert!(srv.players[v].inv.offhand.is_none());
        assert!(crate::potion::has(&srv, v, 10) && crate::potion::has(&srv, v, 22));
        assert!(statuses(&rxs[v], eid).contains(&35));
        // 토템 없이 / 공허면 죽는다
        let w = player(&mut srv, &mut rxs, 3.5, 0.5, 0.0);
        srv.players[w].inv.main[0] = Some(crate::proto::Item::new(TOTEM, 1, 0));
        crate::tick::hurt_ex(&mut srv, w, 50.0, "death.attack.outOfWorld", false);
        assert!(srv.players[w].health <= 0.0);
    }

    #[test]
    fn v189_never_blocks() {
        // 1.8.9 서버: 방패(442) 를 들고 써도 막기 길이 없다 — 비트 그대로
        let mut srv = crate::server::test_server("v189shield", 2);
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        let mut rxs = Vec::new();
        let v = player(&mut srv, &mut rxs, 0.5, 0.5, 0.0);
        let a = player(&mut srv, &mut rxs, 0.5, 2.0, 180.0);
        srv.players[v].inv.main[0] = Some(crate::proto::Item::new(SHIELD, 1, 0));
        srv.players[v].using = Some(0);
        srv.tick = 100;
        set_player(&srv, a);
        assert!(crate::tick::hurt_ex(&mut srv, v, 4.0, "death.attack.player", true).is_some());
        assert_eq!(srv.players[v].health, 16.0);
        assert_eq!(take(), None);
    }
}
