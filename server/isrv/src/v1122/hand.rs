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
        return;
    }
    let h = srv.players[i].inv.held;
    let swap = |srv: &mut Server| {
        let inv = &mut srv.players[i].inv;
        std::mem::swap(&mut inv.main[h], &mut inv.offhand);
    };
    swap(srv);
    crate::items::use_item(srv, i);
    if i < srv.players.len() {
        swap(srv);
        if srv.players[i].using.is_some() {
            srv.players[i].v12.using_off = true;
        }
        srv.send_slot(i, 36 + h as i16);
        srv.send_slot(i, 45);
    }
}

/// 1.12.2 0x0A UseEntity 보조손 (hand == 1, ext::USE_OFFHAND_ENTITY):
/// 주손과 보조손을 잠깐 바꿔 1.8.9 상호작용 경로(tick::use_entity / use_entity_at)를 실행한다.
pub fn use_offhand_entity(srv: &mut Server, i: usize, body: &[u8]) {
    let mut b = crate::proto::Buf::new(body);
    let (Ok(target), Ok(action)) = (b.varint(), b.varint()) else { return };
    let hy = if action == 2 {
        let (Ok(_hx), Ok(hy), Ok(_hz)) = (b.f32(), b.f32(), b.f32()) else { return };
        Some(hy)
    } else {
        None
    };
    let h = srv.players[i].inv.held;
    let swap = |srv: &mut Server| {
        let inv = &mut srv.players[i].inv;
        std::mem::swap(&mut inv.main[h], &mut inv.offhand);
    };
    swap(srv);
    if let Some(hy) = hy {
        crate::tick::use_entity_at(srv, i, target, hy);
    } else {
        crate::tick::use_entity(srv, i, target, action);
    }
    if i < srv.players.len() {
        swap(srv);
        srv.send_slot(i, 36 + h as i16);
        srv.send_slot(i, 45);
    }
}

/// ---- isrv12c ---- pa.a(ma) 손 1 (ext::USE_OFFHAND_BLOCK, 본문은 1.8.9 C08 꼴): or.a(aed, amu, aip, ub, et, fa, …) 를 보조손 물건으로.
/// 1.12 클라는 주손이 PASS 일 때만 보조손을 보낸다 (블록 열기는 주손 차례에 끝남). 보조손이 비었으면 PASS.
/// isrv 는 1.8.9 놓기(tick::place)를 쓰므로 든 칸과 보조손을 잠깐 바꿔 부르고 되돌린 뒤 두 칸을 다시 보낸다 (근사 — 정품은 손 enum 으로 바로).
pub fn use_offhand_block(srv: &mut Server, i: usize, body: &[u8]) {
    let mut b = crate::proto::Buf::new(body);
    let (Ok((x, y, z)), Ok(face)) = (b.pos(), b.u8()) else { return };
    let _ = b.slot();
    let (Ok(cx), Ok(cy), Ok(cz)) = (b.u8(), b.u8(), b.u8()) else { return };
    let p = &srv.players[i];
    let Some(id) = p.inv.offhand.as_ref().map(|it| it.id) else { return };
    // or.a: aed.dt().a(ain) 쿨다운 중이면 PASS
    if crate::v1122::combat::cooling(srv, i, id) {
        return;
    }
    let h = srv.players[i].inv.held;
    let swap = |srv: &mut Server| {
        let inv = &mut srv.players[i].inv;
        std::mem::swap(&mut inv.main[h], &mut inv.offhand);
    };
    swap(srv);
    crate::tick::place(srv, i, x, y, z, face, (cx as f32 / 16.0, cy as f32 / 16.0, cz as f32 / 16.0));
    if i < srv.players.len() {
        swap(srv);
        srv.send_slot(i, 36 + h as i16);
        srv.send_slot(i, 45);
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

    #[test]
    fn offhand_food_and_ender_pearl() {
        let mut srv = srv12();
        srv.players[0].food = 10;
        srv.players[0].inv.held = 0;
        srv.players[0].inv.main[0] = Some(crate::proto::Item::new(276, 1, 0));
        // Apple (260) in offhand starts eating with using_off = true
        srv.players[0].inv.offhand = Some(crate::proto::Item::new(260, 2, 0));
        srv.tick = 15;
        use_offhand(&mut srv, 0);
        assert_eq!(srv.players[0].using, Some(15));
        assert!(srv.players[0].v12.using_off);
        assert_eq!(srv.players[0].inv.main[0].as_ref().map(|i| i.id), Some(276));
        assert_eq!(srv.players[0].inv.offhand.as_ref().map(|i| i.id), Some(260));

        // Ender pearl (368) in offhand throws and decrements offhand count
        srv.players[0].using = None;
        srv.players[0].v12.using_off = false;
        srv.players[0].inv.offhand = Some(crate::proto::Item::new(368, 2, 0));
        use_offhand(&mut srv, 0);
        assert_eq!(srv.players[0].inv.offhand.as_ref().map(|i| i.count), Some(1));
        assert_eq!(srv.players[0].inv.main[0].as_ref().map(|i| i.id), Some(276));
    }

    #[test]
    fn offhand_use_entity_feeds_cow() {
        let mut srv = srv12();
        srv.players[0].x = 0.0;
        srv.players[0].y = 64.0;
        srv.players[0].z = 0.0;
        srv.players[0].inv.held = 0;
        srv.players[0].inv.main[0] = Some(crate::proto::Item::new(276, 1, 0));
        // Bucket (325) in offhand milks a cow into milk bucket (335)
        srv.players[0].inv.offhand = Some(crate::proto::Item::new(325, 1, 0));
        let eid = crate::mob::summon(&mut srv, crate::mob::Kind::Cow, 1.0, 64.0, 0.0);
        let mut o = Out(Vec::new());
        o.varint(eid).varint(0);
        use_offhand_entity(&mut srv, 0, &o.0);
        assert_eq!(srv.players[0].inv.offhand.as_ref().map(|i| i.id), Some(335), "offhand bucket should become milk bucket");
        assert_eq!(srv.players[0].inv.main[0].as_ref().map(|i| i.id), Some(276), "mainhand sword untouched");
    }
}
