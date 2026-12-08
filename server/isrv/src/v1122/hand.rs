//! ---- s1122 ---- 1.12.2 보조손 동작 (wire.rs ext 로 들어온 것). 1.8.9 서버는 이 길로 오지 않는다.

use crate::proto::Out;
use crate::server::Server;

/// 정품 1.12.2 pa.a(lp) case g SWAP_HELD_ITEMS: 관전자(oq.y) 아니면 보조손 ↔ 주손.
/// 바뀐 칸은 afr.b() detectAndSendChanges 가 S2F(창 0, 36+든 칸 / 45) 로 보낸다.
/// 쓰던 손의 물건이 바뀌므로 vp.cP() 가 resetActiveHand → isrv using 지움.
pub fn swap(srv: &mut Server, i: usize) {
    let p = &mut srv.players[i];
    if p.mode == 3 {
        return;
    }
    let held = p.inv.held;
    std::mem::swap(&mut p.inv.main[held], &mut p.inv.offhand);
    p.using = None;
    p.v12.using_off = false;
    srv.send_slot(i, 36 + held as i16);
    srv.send_slot(i, 45);
}

/// 1.8.9 S0B 동작 번호에 없는 표시: 와이어가 1.12.2 id 동작 3 (보조손 휘두르기) 로 바꾼다
pub const ANIM_SWING_OFFHAND: u8 = 0x83;

/// 정품 1.12.2 pa.a(ly) → oq.a(ub): vp.a(ub) 가 둘레에 id(엔티티, 보조손 ? 3 : 0) 을 보내고 oq 는 ds() 쿨다운 초기화
pub fn swing_offhand(srv: &mut Server, i: usize) {
    crate::v1122::combat::on_swing(srv, i);
    let mut o = Out::id(0x0B);
    o.varint(srv.players[i].eid).u8(ANIM_SWING_OFFHAND);
    srv.broadcast_except(i, &o);
}

/// 정품 1.12.2 pa.a(mb) → or.a(aed, amu, aip, OFF_HAND) tryUseItem 보조손. 클라는 주손이 PASS 일 때만 보낸다 (bib.aB rightClickMouse).
/// 지금은 방패(ain.a setActiveHand)만 — 다른 보조손 쓰기(음식·활·던지기 등)는 미확인으로 남김
pub fn use_offhand(srv: &mut Server, i: usize) {
    let p = &srv.players[i];
    if p.mode == 3 || p.using.is_some() {
        return;
    }
    let Some(id) = p.inv.offhand.as_ref().map(|it| it.id) else { return };
    if crate::v1122::combat::cooling(srv, i, id) {
        return;
    }
    if id == crate::v1122::shield::SHIELD {
        let t = srv.tick;
        let p = &mut srv.players[i];
        p.using = Some(t);
        p.v12.using_off = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn srv12() -> Server {
        let mut srv = crate::server::test_server("v12hand", 2);
        srv.props.ver = crate::ver::SrvVer::V1_12_2;
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let (conn, rx) = crate::conn::Conn::test();
        std::mem::forget(rx);
        let mut p = crate::player::Player::new(7, "h".into(), 7, conn);
        p.joined = true;
        srv.players.push(p);
        srv
    }

    #[test]
    fn swap_and_offhand_shield() {
        let mut srv = srv12();
        srv.players[0].inv.held = 2;
        srv.players[0].inv.main[2] = Some(crate::proto::Item::new(crate::v1122::shield::SHIELD, 1, 0));
        srv.players[0].inv.offhand = Some(crate::proto::Item::new(276, 1, 0));
        srv.players[0].using = Some(3);
        swap(&mut srv, 0);
        let p = &srv.players[0];
        assert_eq!(p.inv.main[2].as_ref().map(|i| i.id), Some(276));
        assert_eq!(p.inv.offhand.as_ref().map(|i| i.id), Some(crate::v1122::shield::SHIELD));
        assert!(p.using.is_none(), "손 바뀌면 resetActiveHand");
        srv.tick = 9;
        use_offhand(&mut srv, 0);
        assert_eq!(srv.players[0].using, Some(9));
        assert!(srv.players[0].v12.using_off);
        // 관전자는 바꾸지 못한다
        srv.players[0].using = None;
        srv.players[0].mode = 3;
        swap(&mut srv, 0);
        assert_eq!(srv.players[0].inv.main[2].as_ref().map(|i| i.id), Some(276));
        // 쿨다운 중인 방패는 들지 못한다 (aio CooldownTracker)
        srv.players[0].mode = 0;
        crate::v1122::combat::set_cooldown(&mut srv, 0, crate::v1122::shield::SHIELD, 100);
        use_offhand(&mut srv, 0);
        assert!(srv.players[0].using.is_none());
    }
}
