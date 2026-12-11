//! mods v5 5단계 끝까지 시험 (docs/lanes/mods-v5.md §14): 진짜 서버(isrv start) + 프로토콜 47 봇.
//! 예제 `mob_basic` 의 몹을 /summon → 봇이 `gesshoku:ent` 다음 운반 엔티티(S0E 78)를 받고, 때리고(C02), 서버를 껐다 켜도
//! 같은 번호·같은 모드 바이트로 남는지. 서버 전용 모드 몹은 정품(v5 없는) 클라도 접속해 거치대만 받는다.
//! 127.0.0.1, 포트 0 (OS 가 고름 — isplug2).
mod common;

use common::Bot;
use mc189_isrv::proto::{Buf, Out};
use mc189_isrv::v5::testkit::{example_wasm, wat, T};
use mc189_isrv::v5::wire;
use std::collections::HashMap;
use std::path::Path;

fn server(world: &Path, mods: &Path, port: u16) -> mc189_isrv::Handle {
    let mut o = mc189_isrv::Options::new(world);
    // lx.h: 치트 켜진 싱글에서 명령 권한은 주인(host)만 — 봇 이름 tester 가 주인
    o.host = Some("tester".into());
    o.create = Some(mc189_isrv::NewWorld { name: "v5e".into(), seed: 5, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 1 });
    o.port = port; // ---- isplug2 ---- 부르는 쪽이 0 (빈 포트를 OS 가 고른다 — 고정 포트 충돌)
    o.view_distance = 2;
    o.work_threads = 1;
    o.login_ticks = 200;
    o.mods_dir = Some(mods.to_path_buf());
    o.v5_register_ticks = 30;
    mc189_isrv::start(o).unwrap()
}

fn payloads(b: &Bot) -> Vec<(usize, String, Vec<u8>)> {
    b.log
        .iter()
        .enumerate()
        .filter(|(_, p)| p.first() == Some(&0x3F))
        .map(|(i, p)| {
            let mut r = Buf::new(&p[1..]);
            let ch = r.string(32767).unwrap();
            (i, ch, r.rest().to_vec())
        })
        .collect()
}

fn enter(port: u16, name: &str) -> (Bot, HashMap<String, u16>) {
    let mut b = Bot::join(port, name);
    assert!(b.until(5.0, |b| payloads(b).iter().any(|(_, c, _)| c == "gesshoku:reg")), "Hello 없음");
    let hl = payloads(&b).into_iter().find(|(_, c, _)| c == "gesshoku:reg").map(|(_, _, d)| wire::Hello::decode(&d).unwrap()).unwrap();
    let mut o = Out::id(0x17);
    o.string("REGISTER").bytes(b"gesshoku:reg\0gesshoku:modfetch");
    b.send(o);
    let hashes: Vec<(String, [u8; 32])> = hl.mods.iter().map(|m| (m.id.clone(), m.reg_hash)).collect();
    let mut o = Out::id(0x17);
    o.string("gesshoku:reg").bytes(&wire::ready(&hashes));
    b.send(o);
    assert!(b.until(8.0, |b| b.log.iter().any(|p| matches!(p.first(), Some(&0x21) | Some(&0x26)))), "청크 없음");
    b.pump(0.5);
    (b, hl.table.iter().map(|t| (t.name.clone(), t.num)).collect())
}

/// 받은 gesshoku:ent (줄 번호, eid, 번호, 이름)
fn ents(b: &Bot) -> Vec<(usize, i32, u16, String)> {
    payloads(b)
        .into_iter()
        .filter(|(_, c, _)| c == "gesshoku:ent")
        .filter_map(|(i, _, d)| mc189_isrv::v5::ent::decode_ent(&d).map(|(e, n, s)| (i, e, n, s.to_string())))
        .collect()
}

/// 받은 S0E (줄 번호, eid, 종류, x, y, z 1/32)
fn objects(b: &Bot) -> Vec<(usize, i32, u8, i32, i32, i32)> {
    b.log
        .iter()
        .enumerate()
        .filter(|(_, p)| p.first() == Some(&0x0E))
        .map(|(i, p)| {
            let mut r = Buf::new(&p[1..]);
            (i, r.varint().unwrap(), r.u8().unwrap(), r.i32().unwrap(), r.i32().unwrap(), r.i32().unwrap())
        })
        .collect()
}

fn mob_spawns(b: &Bot) -> Vec<i32> {
    b.log.iter().filter(|p| p.first() == Some(&0x0F)).map(|p| Buf::new(&p[1..]).varint().unwrap()).collect()
}

/// 세계 파일에서 (청크 -2..=2) 모드 엔티티 태그 (E, D, Pos)
fn saved(world: &Path) -> Vec<(String, Vec<u8>, Vec<f64>)> {
    let mut w = mc189_isrv::world::World::new(world, 0, mc189_isrv::gen::for_level(5, "flat", "", false));
    w.v5_keep = true;
    let mut out = Vec::new();
    for cx in -2..=2 {
        for cz in -2..=2 {
            let c = w.load_chunk(cx, cz);
            for t in c.extra.list("Entities").iter().filter_map(|t| t.compound()) {
                if t.str("id") == "gesshoku:ent" {
                    let d = match t.get("D") {
                        Some(mc189_isrv::nbt::Tag::Bytes(b)) => b.clone(),
                        _ => Vec::new(),
                    };
                    out.push((t.str("E").to_string(), d, t.list("Pos").iter().map(|v| v.float().unwrap_or(0.0)).collect()));
                }
            }
        }
    }
    out
}

#[test]
fn 예제_몹이_저장_왕복에서_살아남는다() {
    let d = common::tmp("v5e-e2e");
    let mods = d.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::write(mods.join("mob_basic.wasm"), example_wasm("mob_basic")).unwrap();
    let w = d.join("w");
    let h = server(&w, &mods, 0);
    let (mut b, nums) = enter(h.port, "tester");
    let num = nums["mob_basic:puff"];
    assert!((32000..=32767).contains(&num), "번호 {num}");
    b.chat("/summon mob_basic:puff ~2 ~ ~");
    assert!(b.until(4.0, |b| !ents(b).is_empty()), "gesshoku:ent 가 안 온다");
    let (ei, eid, n, name) = ents(&b)[0].clone();
    assert_eq!((n, name.as_str()), (num, "mob_basic:puff"));
    assert!(b.until(3.0, |b| objects(b).iter().any(|o| o.1 == eid)));
    let o = *objects(&b).iter().find(|o| o.1 == eid).unwrap();
    assert_eq!(o.2, 78, "운반 엔티티 = 갑옷 거치대");
    assert!(ei < o.0, "gesshoku:ent 가 S0E 보다 먼저");
    assert!(!mob_spawns(&b).contains(&eid), "S0F 로는 안 보낸다");
    // C02 공격 (창작 손) → hurt 훅이 모드 바이트 [2..4] 를 센다
    let mut a = Out::id(0x02);
    a.varint(eid).varint(1);
    b.send(a);
    // S1A 엔티티 상태 2 (정품 adm.a(pk, byte) — 맞음) + S29 game.neutral.hurt
    assert!(b.until(2.0, |b| b.log.iter().any(|p| p.first() == Some(&0x1A) && p.len() == 6 && Buf::new(&p[1..]).i32().ok() == Some(eid) && p[5] == 2)), "피격 상태(S1A 2)가 안 온다");
    b.pump(0.5);
    drop(b);
    h.stop();
    let s1 = saved(&w);
    assert_eq!(s1.len(), 1, "저장된 모드 몹 하나: {s1:?}");
    assert_eq!(s1[0].0, "mob_basic:puff");
    assert_eq!(s1[0].1.len(), 6);
    assert_eq!(&s1[0].1[2..4], &1u16.to_le_bytes(), "맞은 횟수 1");
    // 다시 열기: 같은 번호, 같은 모드 바이트, 다시 보인다
    let h = server(&w, &mods, 0);
    let (mut b, nums2) = enter(h.port, "tester");
    assert_eq!(nums2["mob_basic:puff"], num, "번호 고정");
    assert!(b.until(4.0, |b| !ents(b).is_empty()), "다시 연 뒤 gesshoku:ent");
    let (_, eid2, n2, _) = ents(&b)[0].clone();
    assert_eq!(n2, num);
    assert!(b.until(3.0, |b| objects(b).iter().any(|o| o.1 == eid2 && o.2 == 78)));
    b.pump(0.5);
    drop(b);
    h.stop();
    let s2 = saved(&w);
    assert_eq!(s2.len(), 1);
    assert_eq!(&s2[0].1[2..4], &1u16.to_le_bytes(), "두 번 저장해도 모드 바이트 그대로");
    // 모드를 빼고 열면: 몹은 안 나오고 태그는 청크에 그대로
    let empty = d.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let h = server(&w, &empty, 0);
    let mut b = Bot::join(h.port, "tester");
    b.pump(1.5);
    assert!(objects(&b).iter().all(|o| o.2 != 78), "모드 없으면 안 보낸다");
    drop(b);
    h.stop();
    assert_eq!(saved(&w).len(), 1, "모드가 빠져도 태그가 남는다");
    // 다시 넣으면 살아난다
    let h = server(&w, &mods, 0);
    let (mut b, _) = enter(h.port, "tester");
    assert!(b.until(4.0, |b| !ents(b).is_empty()), "모드를 다시 넣으면 살아난다");
    drop(b);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}

/// 서버 전용 모드의 몹: 정품 클라(REGISTER 없음)도 들어오고, 거치대(S0E 78)만 받는다 (gesshoku:ent 없음)
#[test]
fn 정품_클라는_운반_엔티티만_받는다() {
    let d = common::tmp("v5e-vanilla");
    let mods = d.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    let json = r#"{"name":"ghost","width":0.8,"height":1.2}"#;
    let esc = json.replace('"', "\\\"");
    let body = format!(r#"(data (i32.const 2048) "{esc}")"#);
    let common = format!("(drop (call $ent_def (i32.const 2048) (i32.const {})))", json.len());
    let t = T {
        id: "srvmob",
        extra_json: r#","side":"server""#,
        imports: r#"(import "mc_reg" "entity_def" (func $ent_def (param i32 i32) (result i32)))"#,
        body: &body,
        common_extra: &common,
        ..Default::default()
    };
    std::fs::write(mods.join("srvmob.wasm"), wat::parse_str(wat(&t)).unwrap()).unwrap();
    let w = d.join("w");
    let h = server(&w, &mods, 0);
    let mut b = Bot::join(h.port, "tester");
    assert!(b.until(8.0, |b| b.log.iter().any(|p| matches!(p.first(), Some(&0x21) | Some(&0x26)))), "정품 클라 청크");
    b.chat("/summon srvmob:ghost ~2 ~ ~");
    assert!(b.until(4.0, |b| objects(b).iter().any(|o| o.2 == 78)), "거치대가 안 온다");
    let eid = objects(&b).iter().find(|o| o.2 == 78).unwrap().1;
    // 거치대 메타에는 15 칸이 없다 (보내면 정품 클라가 끊긴다)
    b.pump(1.0);
    for p in b.log.iter().filter(|p| p.first() == Some(&0x1C)) {
        let mut r = Buf::new(&p[1..]);
        if r.varint().unwrap() != eid {
            continue;
        }
        let rest = r.rest();
        let mut i = 0;
        while i < rest.len() && rest[i] != 0x7F {
            let (ty, k) = (rest[i] >> 5, rest[i] & 31);
            assert_ne!(k, 15, "메타 15");
            i += 1;
            i += match ty {
                0 => 1,
                1 => 2,
                2 | 3 => 4,
                4 => rest[i] as usize + 1,
                _ => panic!("종류 {ty}"),
            };
        }
    }
    assert!(ents(&b).is_empty(), "정품 클라에는 gesshoku:ent 안 보냄");
    assert!(b.log.iter().all(|p| p.first() != Some(&0x40)), "안 끊겼다");
    drop(b);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}
