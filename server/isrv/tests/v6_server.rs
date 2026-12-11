//! mods v6 서버 레인 E2E (docs/lanes/mods-v6-server.md): 진짜 isrv + 47 프로토콜 봇.
//! 예제 `srv_showcase` 로 `/home`·지역 TNT·흡혈 검(모드 마법 부여)·모드 패킷 왕복을 본다. 127.0.0.1, 포트 0 (OS 가 고름 — isplug2).
mod common;

use common::Bot;
use mc189_isrv::proto::{Buf, Out};
use mc189_isrv::v5::testkit::example_wasm;
use mc189_isrv::v5::wire;
use std::path::Path;

fn server(world: &Path, mods: &Path, port: u16) -> mc189_isrv::Handle {
    let mut o = mc189_isrv::Options::new(world);
    // lx.h: 치트 켜진 싱글에서 명령 권한은 주인(host)만 — 봇 이름 tester 가 주인
    o.host = Some("tester".into());
    o.create = Some(mc189_isrv::NewWorld { name: "v6s".into(), seed: 6, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 1 });
    o.port = port; // ---- isplug2 ---- 부르는 쪽이 0 (빈 포트를 OS 가 고른다 — 고정 포트 충돌)
    o.view_distance = 2;
    o.work_threads = 1;
    o.login_ticks = 200;
    o.mods_dir = Some(mods.to_path_buf());
    o.v5_register_ticks = 30;
    mc189_isrv::start(o).unwrap()
}

fn payloads(b: &Bot) -> Vec<(String, Vec<u8>)> {
    b.log
        .iter()
        .filter(|p| p.first() == Some(&0x3F))
        .map(|p| {
            let mut r = Buf::new(&p[1..]);
            let ch = r.string(32767).unwrap();
            (ch, r.rest().to_vec())
        })
        .collect()
}

/// v5 접속 절차 (Hello → REGISTER → Ready) 를 마친다
fn enter(port: u16, name: &str) -> Bot {
    let mut b = Bot::join(port, name);
    assert!(b.until(5.0, |b| payloads(b).iter().any(|(c, _)| c == "gesshoku:reg")), "Hello 없음");
    let hl = payloads(&b).into_iter().find(|(c, _)| c == "gesshoku:reg").map(|(_, d)| wire::Hello::decode(&d).unwrap()).unwrap();
    assert!(hl.mods.iter().any(|m| m.id == "srv_showcase"), "서버가 예제를 안 올림: {:?}", hl.mods.iter().map(|m| &m.id).collect::<Vec<_>>());
    let mut o = Out::id(0x17);
    o.string("REGISTER").bytes(b"gesshoku:reg\0gesshoku:modfetch");
    b.send(o);
    let hashes: Vec<(String, [u8; 32])> = hl.mods.iter().map(|m| (m.id.clone(), m.reg_hash)).collect();
    let mut o = Out::id(0x17);
    o.string("gesshoku:reg").bytes(&wire::ready(&hashes));
    b.send(o);
    assert!(b.until(8.0, |b| b.log.iter().filter(|p| matches!(p.first(), Some(&0x21) | Some(&0x26))).count() > 0), "청크 없음");
    b.pump(0.5);
    b
}

/// log[from..] 에서 마지막 S0F (몹 생성) 의 eid — 봇은 S0E 만 목록에 넣는다
fn last_mob_since(b: &Bot, from: usize) -> Option<i32> {
    b.log[from.min(b.log.len())..].iter().rev().find(|p| p.first() == Some(&0x0F)).map(|p| {
        let mut r = Buf::new(&p[1..]);
        r.varint().unwrap()
    })
}

fn tmp(tag: &str) -> std::path::PathBuf {
    let d = common::tmp(tag);
    std::fs::create_dir_all(d.join("mods")).unwrap();
    std::fs::write(d.join("mods/srv_showcase.wasm"), example_wasm("srv_showcase")).unwrap();
    d
}

/// `/home set` → 이동 → `/home` 이 정품 /tp 길로 되돌린다 (플레이어 저장 바이트에 남는다)
#[test]
fn 집_저장과_순간이동() {
    let d = tmp("v6s-home");
    let h = server(&d.join("w"), &d.join("mods"), 0);
    let mut b = enter(h.port, "tester");
    let home = b.pos;
    b.chat("/home set");
    assert!(b.until(3.0, |b| b.chat.iter().any(|c| c.contains("집 저장"))), "저장 답 없음: {:?}", b.chat);
    b.moveto(home.0 + 20.0, home.1, home.2 + 20.0, false);
    b.pump(0.6);
    assert!((b.pos.0 - (home.0 + 20.0)).abs() < 1.0, "이동이 안 됐다: {:?}", b.pos);
    b.chat("/home");
    assert!(b.until(3.0, |b| (b.pos.0 - home.0).abs() < 1.0 && (b.pos.2 - home.2).abs() < 1.0), "안 돌아옴: {:?} (처음 {home:?})", b.pos);
    b.pump(0.3);
    assert!(b.chat.iter().any(|c| c.contains("집으로")), "답: {:?}", b.chat);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}

/// 월드 스폰 ±24 안의 PrimedTnt 는 블록을 안 부순다 (바깥은 정품대로 부순다) — EXPLOSION PRE 칸 목록 줄이기
#[test]
fn 지역_TNT_는_블록을_안_부순다() {
    let d = tmp("v6s-tnt");
    let h = server(&d.join("w"), &d.join("mods"), 0);
    let mut b = enter(h.port, "tester");
    b.chat("/setworldspawn 0 4 0");
    b.chat("/tp tester 0.5 4 0.5");
    b.pump(0.5);
    let y = b.pos.1.floor() as i32;
    // TNT 블록을 불로 점화한다 (tick.rs 46 fire_around → tnt::ignite, 80틱). 안: (8,y,0)·밖: (30,y,0), 돌은 옆 칸
    b.chat(&format!("/setblock 8 {y} 0 minecraft:tnt"));
    b.chat(&format!("/setblock 8 {y} 1 minecraft:stone"));
    b.chat(&format!("/setblock 30 {y} 0 minecraft:tnt"));
    b.chat(&format!("/setblock 30 {y} 1 minecraft:stone"));
    assert!(b.until(3.0, |b| b.block(8, y, 1).map(|s| s >> 4) == Some(1) && b.block(30, y, 1).map(|s| s >> 4) == Some(1)), "돌이 안 놓임");
    b.chat(&format!("/setblock 8 {} 0 minecraft:fire", y + 1));
    b.chat(&format!("/setblock 30 {} 0 minecraft:fire", y + 1));
    b.pump(5.5);
    assert_eq!(b.block(8, y, 1).map(|s| s >> 4), Some(1), "지역 안 돌이 부서졌다");
    assert_eq!(b.block(30, y, 1).map(|s| s >> 4), Some(0), "지역 밖 돌이 안 부서졌다 (정품 폭발이 안 일어남)");
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}

/// 흡혈 검: 피해를 준 만큼(25%×단계) 때린 쪽 체력이 돌아온다 — ENTITY_DAMAGE POST + 모드 마법 부여
#[test]
fn 흡혈_검은_때린_쪽을_회복시킨다() {
    let d = tmp("v6s-leech");
    let h = server(&d.join("w"), &d.join("mods"), 0);
    let mut b = enter(h.port, "tester");
    b.pump(3.2); // 접속 무적 60틱 (lf.bQ) 을 지운다
    b.chat("/setworldspawn 0 4 0");
    b.chat("/tp tester 0.5 4 0.5");
    b.chat("/gamemode 0 tester");
    b.chat("/give tester srv_showcase:leech_blade 1");
    assert!(b.until(3.0, |b| b.window[36].as_ref().is_some_and(|it| it.id > 0)), "검이 안 들어옴: {:?}", b.window[36]);
    assert!(b.window[36].as_ref().unwrap().tag.is_none(), "붙기 전에는 모드 마법 부여가 없다");
    // 6 피해를 받아 둔다 (instant_damage) → 체력 14 근처
    b.chat("/effect tester 7 1 0");
    assert!(b.until(3.0, |b| b.health.is_some_and(|(hp, _)| hp < 16.0)), "피해가 안 들어옴: {:?}", b.health);
    let hurt = b.health.unwrap().0;
    // 2칸 앞 돼지를 검으로 때린다 (C02 use entity, mouse 1 = attack — 되받아치지 않는 몹)
    let mark = b.log.len();
    b.chat("/summon Pig 2.5 4 0.5");
    assert!(b.until(3.0, |b| last_mob_since(b, mark).is_some()), "돼지가 안 생김");
    let z = last_mob_since(&b, mark).unwrap();
    let mut o = Out::id(0x02);
    o.varint(z).varint(1);
    b.send(o);
    assert!(b.until(3.0, |b| b.health.is_some_and(|(hp, _)| hp > hurt + 0.2)), "회복 없음: {hurt:?} → {:?}", b.health);
    // 검이 든 칸 NBT 에 Gesshoku 모드 마법 부여가 붙었다
    let tag = b.window[36].as_ref().and_then(|it| it.tag.clone()).expect("모드 마법 부여 NBT");
    assert!(format!("{tag:?}").contains("srv_showcase:lifesteal"), "마법 부여 이름: {tag:?}");
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}

/// 모드 패킷: `/ping` → 서버 gesshoku:net "ping:N" → 봇이 "pong:N" → 서버 NET_RECV 가 채팅으로 왕복
#[test]
fn 모드_패킷_왕복() {
    let d = tmp("v6s-net");
    let h = server(&d.join("w"), &d.join("mods"), 0);
    let mut b = enter(h.port, "tester");
    b.chat("/ping");
    assert!(
        b.until(3.0, |b| payloads(b).iter().any(|(c, d)| c == "gesshoku:net" && d.ends_with(b"ping:1"))),
        "서버 ping 이 안 옴: {:?}",
        payloads(&b)
    );
    let mut o = Out::id(0x17);
    o.string("gesshoku:net").bytes(&mc189_isrv::v5::event::net_encode("srv_showcase", b"pong:1"));
    b.send(o);
    assert!(b.until(3.0, |b| b.chat.iter().any(|c| c.contains("모드 패킷 왕복 1"))), "되돌림이 안 옴: {:?}", b.chat);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}
