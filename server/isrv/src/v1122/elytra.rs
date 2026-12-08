//! ---- s1122 ---- 1.12.2 겉날개 (엔티티 깃발 7 = vp.cP() isElytraFlying). 1.8.9 서버는 이 길로 오지 않는다.
//!
//! - 펴기: pa.a(lq) case i START_FALL_FLYING (wire ext::ELYTRA 로 들어옴)
//! - 매 틱: vp.r() (vp.n() onLivingUpdate 안) — 땅·탈것이면 접고, 가슴이 쓸 수 있는 겉날개면 20틱마다 내구도 1
//! - vp.B_ 끝: cP() 면 bq++ 아니면 0
//! 깃발은 player_env::flags 가 0x80 으로 실어 보내고, v1122::meta 가 그대로 1.12 비트 7 로 넘긴다
//! (1.8.9 깃발 0x80 은 쓰이지 않는 비트 — 1.8.9 서버에서는 fall_flying 이 늘 false).

use crate::proto::Item;
use crate::server::Server;

/// air.cS Items.ELYTRA (ain 등록 443)
pub const ELYTRA: i16 = 443;
/// 창 0 가슴 칸 (agi: 5 머리 6 가슴 7 다리 8 발) = inv.armor[2]
const CHEST_SLOT: i16 = 6;

/// ahw.d(aip) isUsable: 손상값 < 최대 − 1
pub fn usable(it: &Item) -> bool {
    let max = crate::block::item(it.id as i32).map(|r| r.max_damage).unwrap_or(0);
    (it.damage as i32) < max - 1
}

fn chest_elytra(srv: &Server, i: usize) -> bool {
    srv.players[i].inv.armor[2].as_ref().is_some_and(|c| c.id == ELYTRA && usable(c))
}

/// pa.a(lq) case i: !z(onGround) && t(motionY) < 0 && !cP() && !ao()(inWater) 이면 가슴이 쓸 수 있는 겉날개일 때만 N() (깃발 7 켬),
/// 아니면 O() — b(7, true); b(7, false): 값이 두 번 바뀌어 nb 가 더럽혀지고, 바이트 0 을 다시 보낸다
pub fn start(srv: &mut Server, i: usize) {
    let p = &srv.players[i];
    if !p.on_ground && p.vel.y < 0.0 && !p.v12.fall_flying && !p.in_water {
        if chest_elytra(srv, i) {
            srv.players[i].v12.fall_flying = true;
        }
    } else {
        let p = &mut srv.players[i];
        p.v12.fall_flying = false;
        // O(): 같은 값이어도 다시 보낸다 — 지난번 보낸 바이트를 지금과 다르게 해 둔다
        let now = crate::player_env::flags(p);
        if let Some(m) = p.sent_meta.as_mut() {
            m.0 = !now;
        }
    }
}

/// vp.r(): 깃발 7 이 켜져 있고 !z(onGround) && !aS()(isRiding) 이며 가슴이 쓸 수 있는 겉날개면 그대로 —
/// (bq + 1) % 20 == 0 이면 aip.a(1, this) 내구도 1 (창조는 닳지 않음). 아니면 끈다.
/// 그 다음 (vp.B_ 끝) cP() 면 bq++ 아니면 bq = 0.
pub fn tick(srv: &mut Server, i: usize) {
    let mut fly = srv.players[i].v12.fall_flying;
    if fly && !srv.players[i].on_ground && srv.players[i].vehicle.is_none() {
        if chest_elytra(srv, i) {
            let p = &mut srv.players[i];
            if (p.v12.fly_ticks + 1) % 20 == 0 && !p.creative() {
                // aip.a(int, vp) → attemptDamageItem: ahw 는 ItemArmor 가 아니라 내구성 60% 규칙 없음 (ail.a)
                let it = p.inv.armor[2].as_mut().unwrap();
                if crate::enchant::with_rng(|r| crate::enchant::damage_item(it, 1, false, r)) {
                    p.inv.armor[2] = None;
                }
                srv.send_slot(i, CHEST_SLOT);
            }
        } else {
            fly = false;
        }
    } else {
        fly = false;
    }
    let p = &mut srv.players[i];
    p.v12.fall_flying = fly;
    p.v12.fly_ticks = if fly { p.v12.fly_ticks + 1 } else { 0 };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mob::phys::DVec3;

    fn setup(tag: &str) -> Server {
        let mut srv = crate::server::test_server(tag, 1);
        let (conn, _rx) = crate::conn::Conn::test();
        // 1.12 아이템 표 (겉날개 최대 내구도 432) — 스레드별
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut p = crate::player::Player::new(100, "e".into(), 100, conn);
        p.joined = true;
        p.on_ground = false;
        p.vel = DVec3::new(0.0, -0.1, 0.0);
        p.inv.armor[2] = Some(Item { id: ELYTRA, count: 1, damage: 0, tag: None });
        srv.players.push(p);
        srv
    }

    #[test]
    fn start_needs_falling_elytra() {
        let mut srv = setup("ely-start");
        start(&mut srv, 0);
        assert!(srv.players[0].v12.fall_flying);
        assert_eq!(crate::player_env::flags(&srv.players[0]) as u8 & 0x80, 0x80);
        // 땅 위에서는 O() → 꺼짐
        srv.players[0].on_ground = true;
        start(&mut srv, 0);
        assert!(!srv.players[0].v12.fall_flying);
        // 오르는 중 (motionY ≥ 0) · 거의 다 닳은 겉날개 (431 = 432 − 1) 는 못 편다
        srv.players[0].on_ground = false;
        srv.players[0].vel.y = 0.0;
        start(&mut srv, 0);
        assert!(!srv.players[0].v12.fall_flying);
        srv.players[0].vel.y = -0.1;
        srv.players[0].inv.armor[2].as_mut().unwrap().damage = 431;
        start(&mut srv, 0);
        assert!(!srv.players[0].v12.fall_flying);
        srv.players[0].inv.armor[2].as_mut().unwrap().damage = 430;
        start(&mut srv, 0);
        assert!(srv.players[0].v12.fall_flying);
        let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-ely-start-{}", std::process::id())));
    }

    #[test]
    fn tick_wears_every_20_and_lands() {
        let mut srv = setup("ely-tick");
        start(&mut srv, 0);
        // bq 0..18 → 닳지 않음, bq 19 일 때 (19+1)%20 == 0 → 1
        for _ in 0..19 {
            tick(&mut srv, 0);
        }
        assert_eq!(srv.players[0].inv.armor[2].as_ref().unwrap().damage, 0);
        tick(&mut srv, 0);
        assert_eq!(srv.players[0].inv.armor[2].as_ref().unwrap().damage, 1);
        assert_eq!(srv.players[0].v12.fly_ticks, 20);
        // 땅에 닿으면 접고 bq = 0
        srv.players[0].on_ground = true;
        tick(&mut srv, 0);
        assert!(!srv.players[0].v12.fall_flying);
        assert_eq!(srv.players[0].v12.fly_ticks, 0);
        let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-ely-tick-{}", std::process::id())));
    }
}
