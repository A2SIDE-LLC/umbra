//! 놀이 패킷 만들기 도우미 (플레이어 보이기·장비·능력·관전) 와 1.7.10 stance 읽기

use super::*;

pub fn angle(deg: f32) -> i8 {
    ((deg * 256.0 / 360.0).floor() as i32) as i8
}

pub fn level_type(gen: &str) -> String {
    match gen.to_ascii_lowercase().as_str() {
        "flat" => "flat",
        "largebiomes" => "largeBiomes",
        "amplified" => "amplified",
        "customized" => "customized",
        "default_1_1" => "default_1_1",
        _ => "default",
    }
    .to_string()
}

pub fn abilities_packet(p: &Player) -> Out {
    let mut o = Out::id(0x39);
    o.i8(p.ability_flags()).f32(0.05).f32(0.1);
    o
}

pub(super) fn player_list_add(p: &Player) -> Out {
    let mut o = Out::id(0x38);
    o.varint(0).varint(1).uuid(p.uuid).string(&p.name);
    // gz ADD_PLAYER: 속성 수, (이름, 값, 서명 있음, [서명]) — 다른 사람 스킨 (online-mode textures)
    crate::online::write_properties(&mut o, &p.properties);
    o.varint(p.mode).varint(0).bool(false);
    o
}

/// pk.as() getInventory 순서: 0 든 것, 1 발, 2 다리, 3 몸, 4 머리 (inv.armor 는 0 머리 … 3 발)
pub(crate) fn equipment(p: &Player) -> [Option<crate::proto::Item>; 5] {
    let a = &p.inv.armor;
    [p.inv.held_item().cloned(), a[3].clone(), a[2].clone(), a[1].clone(), a[0].clone()]
}

/// ma.b(lf) 생성 뒤 장비: 빈 칸이 아닌 것만 S04
pub(crate) fn equipment_packets(p: &Player) -> Vec<Out> {
    let mut v = Vec::new();
    for (k, it) in equipment(p).iter().enumerate() {
        if let Some(it) = it {
            let mut o = Out::id(0x04);
            o.varint(p.eid).i16(k as i16).slot(Some(it));
            v.push(o);
        }
    }
    // ---- s1122 ---- 1.12.2 vl.b OFFHAND (1.8.9 은 보조손이 늘 None)
    if let Some(it) = &p.inv.offhand {
        let mut o = Out::id(0x04);
        o.varint(p.eid).i16(-1).slot(Some(it));
        v.push(o);
    }
    v
}

/// k 에게 i 를 보이게: S0C + 장비 S04
pub(crate) fn show_player(srv: &Server, to: usize, who: usize) {
    srv.players[to].conn.send(spawn_player_packet(&srv.players[who]));
    // lh.b(lf): S0C(메타 포함) 뒤 ia(id, qi.c()) — 지켜보는 속성 전부, 그다음 장비
    srv.players[to].conn.send(crate::attr_sync::spawn_packet(srv, who));
    // ---- isrvscale ---- lh.b(lf): 타고 있으면 hl(0, a, a.m) S1B, 장비 hn, 물약 효과마다 ib(S1D)
    if let Some(v) = srv.players[who].vehicle {
        let mut o = Out::id(0x1B);
        o.i32(srv.players[who].eid).i32(v).u8(0);
        srv.players[to].conn.send(o);
    }
    for o in equipment_packets(&srv.players[who]) {
        srv.players[to].conn.send(o);
    }
    for e in crate::potion::active(srv, who) {
        let mut o = Out::id(0x1D);
        o.varint(srv.players[who].eid).i8(e.id as i8).i8(e.amp as i8).varint(e.dur.min(32767)).bool(!e.particles);
        srv.players[to].conn.send(o);
    }
}

/// ma.a(): 틱마다 장비가 바뀐 칸만 남들에게 S04
pub(crate) fn sync_equipment(srv: &mut Server, i: usize) {
    let now = equipment(&srv.players[i]);
    let eid = srv.players[i].eid;
    // ---- s1122 ---- 1.12.2 보조손 (S04 칸 -1 → vl.b). 1.8.9 은 늘 None 이라 보내지 않음
    if srv.players[i].inv.offhand != srv.players[i].sent_offhand {
        let off = srv.players[i].inv.offhand.clone();
        let mut o = Out::id(0x04);
        o.varint(eid).i16(-1).slot(off.as_ref());
        crate::ptrack::send_watchers(srv, i, o);
        srv.players[i].sent_offhand = off;
    }
    if now == srv.players[i].sent_equip {
        return;
    }
    for k in 0..5 {
        if now[k] != srv.players[i].sent_equip[k] {
            let mut o = Out::id(0x04);
            o.varint(eid).i16(k as i16).slot(now[k].as_ref());
            // ---- isrvscale ---- ma.a() → lh.a(ff) 보는 사람에게 (ptrack)
            crate::ptrack::send_watchers(srv, i, o);
        }
    }
    srv.players[i].sent_equip = now;
}

pub(crate) fn spawn_player_packet(p: &Player) -> Out {
    let mut o = Out::id(0x0C);
    o.varint(p.eid).uuid(p.uuid).i32((p.x * 32.0).floor() as i32).i32((p.y * 32.0).floor() as i32).i32((p.z * 32.0).floor() as i32).i8(angle(p.yaw)).i8(angle(p.pitch)).i16(p.inv.held_item().map(|i| i.id).unwrap_or(0));
    // 메타데이터: 0 플래그, 1 숨, 6 체력(float), 10 스킨 레이어(byte, wn), 끝 0x7F
    // 0 플래그(탐·웅크림·달리기·쓰기·투명)·1 숨 (player_env::sync_meta 와 같은 값)
    o.u8(0).i8(crate::player_env::flags(p)).u8((1 << 5) | 1).i16(p.air.clamp(i16::MIN as i32, i16::MAX as i32) as i16);
    o.u8((3 << 5) | 6).f32(p.health.max(1.0));
    // wn.h(): 17 흡수 (float)
    o.u8((3 << 5) | 17).f32(p.absorption);
    // 7·8 물약 색·은은함 (sync_meta 가 마지막으로 보낸 값 — 아직 없으면 0)
    let (color, ambient) = p.sent_meta.map(|m| (m.2, m.3)).unwrap_or((0, false));
    o.u8((2 << 5) | 7).i32(color).u8(8).i8(ambient as i8);
    o.u8(10).i8(p.skin_parts as i8).u8(0x7F);
    o
}

/// lm.a(iz) handleSpectate: 관전자(lf.v())면 iz.a(le) 로 UUID 엔티티를 찾아 setSpectatingEntity(자기)·mount(null)·
/// setPositionAndUpdate(대상 자리, 지금 각도). 다른 차원의 엔티티는 isrv 가 지금 차원만 들고 있어 못 찾는다 (미확인 — 정품은 모든 le 를 훑고 차원을 옮김).
/// isrv 에는 관전 카메라(S43)가 없어 setSpectatingEntity(자기) 는 할 일이 없다.
pub fn spectate(srv: &mut Server, i: usize, u: u128) {
    if srv.players[i].mode != 3 {
        return;
    }
    let pos = if let Some(p) = srv.players.iter().find(|p| p.uuid == u) {
        Some((p.x, p.y, p.z))
    } else {
        srv.mobs.list.iter().find(|m| m.uuid == u && !m.removed).map(|m| (m.b.pos.x, m.b.pos.y, m.b.pos.z))
    };
    let Some((x, y, z)) = pos else { return };
    // mount(null)
    if let Some(v) = srv.players[i].vehicle {
        match srv.mobs.list.iter().position(|m| m.eid == v) {
            Some(mi) if crate::mob::pig::rider(&srv.mobs.list[mi]).is_some() => crate::mob::pig::dismount(srv, mi),
            Some(mi) if srv.mobs.list[mi].kind == crate::mob::Kind::Horse => crate::mob::more2::dismount_horse(srv, mi, false),
            _ => crate::vehicle::on_player_leave(srv, i),
        }
    }
    let (yaw, pitch) = (srv.players[i].yaw, srv.players[i].pitch);
    srv.teleport(i, Some((x, y, z, yaw, pitch)));
}

#[cfg(test)]
mod spectate_tests {
    /// 관전자만 옮겨 가고 각도는 그대로, 아니면 무시
    #[test]
    fn spectate_teleports_spectators_only() {
        let mut srv = crate::server::test_server("spect", 2);
        let (conn, _rx) = crate::conn::Conn::test();
        let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
        p.joined = true;
        p.yaw = 33.0;
        srv.players.push(p);
        let z = crate::mob::summon(&mut srv, crate::mob::Kind::Zombie, 10.5, 4.0, -3.5);
        let u = srv.mobs.list.iter().find(|m| m.eid == z).unwrap().uuid;
        srv.players[0].mode = 1;
        super::spectate(&mut srv, 0, u);
        assert_ne!(srv.players[0].x, 10.5, "관전자가 아니면 그대로");
        srv.players[0].mode = 3;
        super::spectate(&mut srv, 0, u);
        assert_eq!((srv.players[0].x, srv.players[0].y, srv.players[0].z), (10.5, 4.0, -3.5));
        assert_eq!(srv.players[0].yaw, 33.0);
        super::spectate(&mut srv, 0, 12345);
        assert_eq!(srv.players[0].x, 10.5, "없는 UUID 는 무시");
    }
}

/// 1.7.10 이동 패킷 꼬리 (v1710::up 이 붙인 stance − minY). 1.8.9 는 읽지 않는다 — 1.8 본문 그대로
pub(super) fn stance17(b: &mut Buf) -> Option<f64> {
    if crate::ver::current() != crate::ver::SrvVer::V1_7_10 {
        return None;
    }
    b.f64().ok().filter(|d| !d.is_nan())
}

#[cfg(test)]
mod stance17_tests {
    use crate::proto::Out;
    use crate::ver::{set_current, SrvVer};
    struct V17;
    impl Drop for V17 {
        fn drop(&mut self) {
            set_current(SrvVer::V1_8_9);
        }
    }
    fn one() -> crate::server::Server {
        let mut srv = crate::server::test_server("stance17", 2);
        let (conn, rx) = crate::conn::Conn::test();
        std::mem::forget(rx);
        let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
        p.joined = true;
        p.x = 0.5;
        p.y = 4.0;
        p.z = 0.5;
        srv.players.push(p);
        srv
    }
    fn c04_17(y: f64, stance: f64) -> Vec<u8> {
        let mut o = Out::id(0x04);
        o.f64(0.5).f64(y).f64(stance).f64(0.5).bool(true);
        crate::v1710::up(&o.0).unwrap().unwrap()
    }

    /// 1.7.10 nh.a(je): stance − minY 가 1.65 초과·0.1 미만이면 "Illegal stance" 로 끊는다. 1.62 는 통과
    #[test]
    fn illegal_stance_kicks_on_1710_only() {
        set_current(SrvVer::V1_7_10);
        let g = V17;
        let mut srv = one();
        srv.handle(0, &c04_17(4.0, 4.0 + 1.62f32 as f64)).unwrap();
        assert!(!srv.players[0].conn.is_closed(), "서 있는 stance 1.62 는 통과");
        srv.handle(0, &c04_17(4.0, 5.7)).unwrap();
        assert!(srv.players[0].conn.is_closed(), "1.7 > 1.65 → Illegal stance");
        let mut srv = one();
        srv.handle(0, &c04_17(4.0, 4.05)).unwrap();
        assert!(srv.players[0].conn.is_closed(), "1.7 < 0.1 → Illegal stance");
        let mut srv = one();
        srv.players[0].sleeping = true;
        srv.handle(0, &c04_17(4.0, 5.7)).unwrap();
        assert!(!srv.players[0].conn.is_closed(), "자는 중이면 검사 없음 (!bm())");
        drop(g);
        // 1.8.9: 같은 본문(꼬리 없음) 은 늘 그대로
        let mut srv = one();
        let mut o = Out::id(0x04);
        o.f64(0.5).f64(4.0).f64(0.5).bool(true);
        srv.handle(0, &o.0).unwrap();
        assert!(!srv.players[0].conn.is_closed());
        assert_eq!(srv.players[0].stance17, None);
    }
}
