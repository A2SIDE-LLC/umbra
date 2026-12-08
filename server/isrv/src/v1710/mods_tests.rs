//! 1.7.10 서버에서 v5/v6 서버 모드 (docs/lanes/isrv-versions.md §4): 모드 ABI 는 늘 1.8.9 번호. 1.7 에 없는 블록·아이템·몹은
//! 거절(-1)·무시되고 모드는 안 죽는다. 모드 API 가 속으로 쓰는 명령(blockdata·entitydata 등 1.7 에 없는 명령)은 그대로 돈다.
use crate::server::{test_server, Server};
use crate::v5::event::{self, kind, Event, POST};
use crate::v5::testkit::{wat, T};
use crate::ver::SrvVer;

const IMPORTS: &str = r#"
  (import "mc_srv_event" "subscribe" (func $sub (param i32 i32 i32) (result i32)))
  (import "mc_srv_event" "get" (func $get (param i32 i32) (result i32)))
  (import "mc_srv_data" "set_block" (func $sb (param i32 i32 i32 i32 i32) (result i32)))
  (import "mc_srv_data" "spawn" (func $spawn (param i32 i32 f64 f64 f64 i32 i32) (result i32)))
  (import "mc_srv_item" "give" (func $give (param i32 i32 i32 i32) (result i32)))"#;

/// 채팅 사건 하나에 시험 동작을 전부 하고, 각 결과가 기대(-1 거절 / 0 성공)와 같으면 표시 칸(양털 색 k)을 놓는다
fn test_mod() -> Vec<u8> {
    let data = r#"(data (i32.const 100) "Rabbit") (data (i32.const 120) "Pig")"#;
    // 맞으면 (10+k, 4, 10) 에 양털 meta k
    let mark = |k: i32, call: &str, want: i32| format!("(if (i32.eq {call} (i32.const {want})) (then (drop (call $sb (i32.const {}) (i32.const 4) (i32.const 10) (i32.const {}) (i32.const 1)))))", 10 + k, 35 << 4 | k);
    let eid = "(i32.trunc_f64_s (f64.load (i32.const 8200)))";
    let ev = [
        // 1.8 전용 블록: 슬라임(165)·화강암(1:1) 거절, 돌 성공
        mark(0, &format!("(call $sb (i32.const 1) (i32.const 4) (i32.const 1) (i32.const {}) (i32.const 1))", 165 << 4), -1),
        mark(1, &format!("(call $sb (i32.const 2) (i32.const 4) (i32.const 1) (i32.const {}) (i32.const 1))", 1 << 4 | 1), -1),
        mark(2, &format!("(call $sb (i32.const 3) (i32.const 4) (i32.const 1) (i32.const {}) (i32.const 1))", 1 << 4), 0),
        // 1.8 전용 아이템: 현수막(425) 거절, 다이아 검 성공
        mark(3, &format!("(call $give {eid} (i32.const 425) (i32.const 1) (i32.const 0))"), -1),
        mark(4, &format!("(call $give {eid} (i32.const 276) (i32.const 1) (i32.const 0))"), 0),
        // 1.8 전용 몹: 토끼 소환 거절, 돼지 성공(새 eid > 0 → 0 과 다름)
        mark(5, "(call $spawn (i32.const 100) (i32.const 6) (f64.const 0.5) (f64.const 4) (f64.const 0.5) (i32.const 0) (i32.const 0))", -1),
        mark(6, "(i32.gt_s (call $spawn (i32.const 120) (i32.const 3) (f64.const 0.5) (f64.const 4) (f64.const 0.5) (i32.const 0) (i32.const 0)) (i32.const 0))", 1),
    ]
    .join("\n    ");
    let body = format!(
        r#"{data}
  (func (export "mc_server_init") (drop (call $sub (i32.const {chat}) (i32.const {post}) (i32.const 0))))
  (func (export "mc_server_event") (param $k i32) (param $ph i32) (result i32)
    (drop (call $get (i32.const 8192) (i32.const 4096)))
    {ev}
    (i32.const 0))"#,
        chat = kind::CHAT,
        post = POST
    );
    let t = T { id: "v17", imports: IMPORTS, body: &body, ..Default::default() };
    wat::parse_str(wat(&t)).unwrap_or_else(|e| panic!("wat: {e}"))
}

fn server(ver: SrvVer, tag: &str) -> (Server, std::path::PathBuf) {
    crate::ver::set_current(ver);
    let mut srv = test_server(&format!("v17mod-{tag}"), 2);
    srv.props.ver = ver;
    let base = crate::scratch().join(format!("v17mod-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mods = base.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::write(mods.join("a.wasm"), test_mod()).unwrap();
    let props = crate::props::Props::default();
    let v = crate::v5::srv::open(Some(&mods), &base.join("w"), &mut srv.level.data, &props).expect("v5 열기");
    crate::v5::block::install(Some(v.blocks.clone()));
    crate::v5::item::install(Some(v.items.clone()));
    crate::v5::ent::install(Some(v.ents.clone()));
    srv.world.v5_keep = true;
    srv.v5 = Some(v);
    event::refresh(&mut srv);
    (srv, base)
}

fn run(ver: SrvVer, tag: &str) -> (Vec<bool>, bool, Vec<Option<crate::proto::Item>>) {
    let (mut srv, base) = server(ver, tag);
    let (conn, _rx) = crate::conn::Conn::test();
    let mut p = crate::player::Player::new(500, "p".into(), 500, conn);
    p.joined = true;
    p.x = 0.5;
    p.y = 4.0;
    p.z = 0.5;
    srv.players.push(p);
    event::fire(&mut srv, Event::post(kind::CHAT, vec![500.0]).with_data("x"));
    let marks = (0..7).map(|k| srv.world.get(10 + k, 4, 10) == (35 << 4 | k as u16)).collect();
    let alive = srv.v5.as_ref().unwrap().runner.as_ref().unwrap().mods.iter().all(|m| m.alive());
    let inv = srv.players[0].inv.main.to_vec();
    drop(srv);
    crate::v5::block::install(None);
    crate::v5::item::install(None);
    crate::v5::ent::install(None);
    crate::ver::set_current(SrvVer::V1_8_9);
    let _ = std::fs::remove_dir_all(base);
    (marks, alive, inv)
}

#[test]
fn mod_on_1710_refuses_18_only_and_survives() {
    let (marks, alive, inv) = run(SrvVer::V1_7_10, "a");
    assert!(alive, "모드가 죽음");
    assert_eq!(marks, vec![true; 7], "칸별 결과 (0 슬라임 거절, 1 화강암 거절, 2 돌, 3 현수막 거절, 4 검, 5 토끼 거절, 6 돼지)");
    assert!(inv.iter().flatten().any(|i| i.id == 276) && !inv.iter().flatten().any(|i| i.id == 425));
}

#[test]
fn same_mod_on_189_places_everything() {
    // 대조: 1.8.9 서버에서는 슬라임·화강암·현수막·토끼가 다 된다 → 「거절」 표시(0·1·3·5)는 안 생긴다
    let (marks, alive, _) = run(SrvVer::V1_8_9, "b");
    assert!(alive);
    assert_eq!(marks, vec![false, false, true, false, true, false, true]);
}

#[test]
fn mod_internal_commands_bypass_1710_table() {
    crate::ver::set_current(SrvVer::V1_7_10);
    let mut srv = test_server("v17mod-c", 2);
    srv.props.ver = SrvVer::V1_7_10;
    // 사람이 친 1.8 전용 명령은 모르는 명령
    let out = crate::cmd::run(&mut srv, None, "fill 0 5 0 1 5 1 stone");
    assert!(out.iter().any(|l| l.contains("commands.generic.notFound")), "{out:?}");
    assert_eq!(srv.world.get(0, 5, 0), 0);
    // 모드 API 의 속 명령(ver::internal)은 돈다
    let (good, out) = crate::v5::srvdata::console(&mut srv, "fill 0 5 0 1 5 1 stone");
    assert!(good, "{out:?}");
    assert_eq!(srv.world.get(1, 5, 1), 1 << 4);
    crate::ver::set_current(SrvVer::V1_8_9);
}
