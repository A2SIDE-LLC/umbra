//! ---- rest165 ---- 옛 버전(1.7.10·1.8.9·1.12.2) 그대로인지 보는 지문: 같은 장면(돌판·밤·좀비·소·서바이벌 플레이어)을
//! 400 틱 돌려 몹 자리와 플레이어에게 간 패킷 바이트를 해시로 찍는다. 기준(integ)과 고친 판의 값이 같아야 한다.
//! `cargo test --release -p mc189-isrv --lib rest165_fp -- --nocapture` → `[rest165fp] 버전 해시`
use crate::mob::{self as mobmod, Kind};
use crate::server::test_server;
use crate::ver::{set_current, SrvVer};
use std::hash::{Hash, Hasher};

fn fp(v: SrvVer) -> (u64, u64) {
    set_current(v);
    super::m16::school::clear();
    let mut s = test_server(&format!("rest165fp{v:?}"), 2);
    s.props.ver = v;
    s.world.dim = 0;
    for x in -16..=16 {
        for z in -16..=16 {
            for y in 0..=3 {
                s.world.set(x, y, z, 1 << 4);
            }
            for y in 4..=20 {
                s.world.set(x, y, z, 0);
            }
        }
    }
    s.level.set_time(18000, 18000);
    let (conn, rx) = crate::conn::Conn::test();
    let mut p = crate::player::Player::new(1, "p1".into(), 1, conn);
    p.joined = true;
    p.x = 0.5;
    p.y = 4.0;
    p.z = 0.5;
    p.mode = 0;
    s.players.push(p);
    let mut eids = Vec::new();
    for (k, x, z) in [(Kind::Zombie, 4.0, 0.0), (Kind::Zombie, -8.0, 5.0), (Kind::Cow, 6.0, -6.0), (Kind::Cow, -6.0, -9.0)] {
        let e = mobmod::summon(&mut s, k, x + 0.5, 4.0, z + 0.5);
        s.mobs.list.iter_mut().find(|m| m.eid == e).unwrap().persistent = true;
        eids.push(e);
    }
    let mut hm = std::collections::hash_map::DefaultHasher::new();
    let mut hp = std::collections::hash_map::DefaultHasher::new();
    for _ in 0..400 {
        if let Some(pl) = s.players.iter_mut().find(|q| q.eid == 1) {
            pl.health = 20.0;
            pl.hurt_time = 0;
        }
        s.tick += 1;
        mobmod::tick(&mut s);
        for &e in &eids {
            if let Some(m) = s.mobs.list.iter().find(|m| m.eid == e) {
                (m.b.pos.x.to_bits(), m.b.pos.y.to_bits(), m.b.pos.z.to_bits(), m.yaw.to_bits(), m.pitch.to_bits()).hash(&mut hm);
            }
        }
        while let Ok(msg) = rx.try_recv() {
            match msg {
                crate::conn::Msg::Packet(b) => b.hash(&mut hp),
                crate::conn::Msg::PacketParts(h, parts) => {
                    h.hash(&mut hp);
                    for q in parts {
                        q.hash(&mut hp);
                    }
                }
                crate::conn::Msg::Close(b) | crate::conn::Msg::Framed(b, _) => b.hash(&mut hp),
                #[allow(unreachable_patterns)]
                _ => {}
            }
        }
    }
    (hm.finish(), hp.finish())
}

#[test]
fn rest165_fp_old_versions() {
    for v in [SrvVer::V1_7_10, SrvVer::V1_8_9, SrvVer::V1_12_2] {
        let a = fp(v);
        let b = fp(v);
        eprintln!("[rest165fp] {v:?} 몹 {:016x} 패킷 {:016x} (두 번째 {})", a.0, a.1, if a == b { "같음" } else { "다름 — 지문이 흔들림" });
    }
}
