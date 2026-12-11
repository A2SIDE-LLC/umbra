//! ---- mods v6 서버 ---- 단위 시험 — WAT 시험 모드를 test_server 에 올려 이벤트 버스(구독·순서·막기·고치기·예산·트랩),
//! 막은 사건이 정품 거절과 같은 상태를 남기는지, mc_srv_data 몇 가지와 모드 명령·mc_net 을 본다.

use super::event::{self, kind, Event, POST, PRE};
use super::testkit::{wat, T};
use crate::conn::Msg;
use crate::server::{test_server, Server};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

const EV_IMPORTS: &str = r#"
  (import "mc_srv_event" "subscribe" (func $sub (param i32 i32 i32) (result i32)))
  (import "mc_srv_event" "get" (func $get (param i32 i32) (result i32)))
  (import "mc_srv_event" "cancel" (func $cancel (param i32) (result i32)))
  (import "mc_srv_event" "cancelled" (func $cancelled (result i32)))
  (import "mc_srv_event" "set_num" (func $set_num (param i32 f64) (result i32)))
  (import "mc_srv_event" "set_list" (func $set_list (param i32 i32) (result i32)))
  (import "mc_srv_event" "suggest" (func $suggest (param i32 i32) (result i32)))
  (import "mc_srv_data" "block" (func $block (param i32 i32 i32) (result i32)))
  (import "mc_srv_data" "chat" (func $chat (param i32 i32 i32) (result i32)))
  (import "mc_srv_data" "cmd_register" (func $cmd (param i32 i32 i32) (result i32)))
  (import "mc_srv_data" "pdata_get" (func $pget (param i32 i32 i32) (result i32)))
  (import "mc_srv_data" "pdata_set" (func $pset (param i32 i32 i32) (result i32)))
  (import "mc_net" "send_to" (func $send_to (param i32 i32 i32) (result i32)))"#;

/// 시험 모드: mc_server_init = `init`, mc_server_event(kind, phase) = `ev` (사건 바이트는 8192 에 받아 둔다 — 숫자 k 는 8200+8k)
fn ev_mod(id: &str, init: &str, ev: &str, data: &str) -> Vec<u8> {
    let body = format!(
        r#"{data}
  (func (export "mc_server_init") {init})
  (func (export "mc_server_event") (param $k i32) (param $ph i32) (result i32) (local $n i32)
    (drop (call $get (i32.const 8192) (i32.const 4096)))
    {ev})"#
    );
    let t = T { id, imports: EV_IMPORTS, body: &body, ..Default::default() };
    wat::parse_str(wat(&t)).unwrap_or_else(|e| panic!("{id} wat: {e}"))
}

fn with_mods(tag: &str, files: &[(&str, Vec<u8>)]) -> (Server, PathBuf) {
    let mut srv = test_server(&format!("v6-{tag}"), 2);
    let base = crate::scratch().join(format!("v6ev-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mods = base.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    for (n, b) in files {
        std::fs::write(mods.join(n), b).unwrap();
    }
    let props = crate::props::Props::default();
    let v = super::srv::open(Some(&mods), &base.join("w"), &mut srv.level.data, &props).expect("v5 열기");
    super::block::install(Some(v.blocks.clone()));
    super::item::install(Some(v.items.clone()));
    super::ent::install(Some(v.ents.clone()));
    srv.world.v5_keep = true;
    srv.v5 = Some(v);
    event::refresh(&mut srv);
    (srv, base)
}

fn done(srv: Server, base: PathBuf) {
    drop(srv);
    super::block::install(None);
    super::item::install(None);
    super::ent::install(None);
    let _ = std::fs::remove_dir_all(base);
}

fn add_player(srv: &mut Server, name: &str) -> (usize, Receiver<Msg>) {
    let (conn, rx) = crate::conn::Conn::test();
    let eid = 500 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, name.to_string(), eid as u128, conn);
    p.joined = true;
    p.x = 0.5;
    p.y = 4.0;
    p.z = 0.5;
    p.on_ground = true;
    srv.players.push(p);
    (srv.players.len() - 1, rx)
}

/// 받은 패킷 (id, 본문)
fn packets(rx: &Receiver<Msg>) -> Vec<(u8, Vec<u8>)> {
    let mut v = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Msg::Packet(b) = m {
            if !b.is_empty() {
                v.push((b[0], b[1..].to_vec()));
            }
        }
    }
    v
}

fn alive(srv: &Server, id: &str) -> bool {
    srv.v5.as_ref().unwrap().runner.as_ref().unwrap().mods.iter().any(|m| m.manifest.id == id && m.alive())
}

fn sub(k: i32, phases: i32, prio: i32) -> String {
    format!("(drop (call $sub (i32.const {k}) (i32.const {phases}) (i32.const {prio})))")
}

/// 피해 PRE 를 두 모드가 고친다: priority 작은 쪽 먼저, 같으면 모드 id 사전순 (결정적). (3×2)+1 = 7, (3+1)×2 = 8
#[test]
fn 순서는_priority_다음_모드_id() {
    let dbl = "(drop (call $set_num (i32.const 4) (f64.mul (f64.load (i32.const 8232)) (f64.const 2)))) (i32.const 0)";
    let inc = "(drop (call $set_num (i32.const 4) (f64.add (f64.load (i32.const 8232)) (f64.const 1)))) (i32.const 0)";
    for (pa, pb, want) in [(0, 0, 7.0), (5, 0, 8.0), (-1, 3, 7.0)] {
        let a = ev_mod("a_dbl", &sub(kind::ENTITY_DAMAGE, PRE, pa), dbl, "");
        let b = ev_mod("b_inc", &sub(kind::ENTITY_DAMAGE, PRE, pb), inc, "");
        // 파일 이름 순서를 뒤집어도 같은 결과 (모드 id 로 줄 세움)
        let (mut srv, base) = with_mods(&format!("ord{pa}{pb}"), &[("z.wasm", a), ("a.wasm", b)]);
        let (i, _rx) = add_player(&mut srv, "p");
        let got = event::player_damage_pre(&mut srv, i, 3.0, r#"{"translate":"death.attack.generic"}"#, -1);
        assert_eq!(got, Some(want as f32), "prio a={pa} b={pb}");
        done(srv, base);
    }
}

/// 앞 모드가 막아도 뒤 모드는 받는다 (cancelled 로 보임) — 뒤에서 풀면 안 막힘. POST 는 막을 수 없다
#[test]
fn 막기와_풀기() {
    let block = ev_mod("a", &sub(kind::CHAT, PRE | POST, 0), "(i32.const 1)", "");
    // b: 이미 막혔으면 푼다 (cancel 0), POST 에서 cancel 은 -1 이어야 (아니면 트랩)
    let unblock = ev_mod(
        "b",
        &sub(kind::CHAT, PRE | POST, 1),
        "(if (i32.eq (local.get $ph) (i32.const 2)) (then (if (i32.ne (call $cancel (i32.const 1)) (i32.const -1)) (then unreachable)) (return (i32.const 0)))) (if (call $cancelled) (then (drop (call $cancel (i32.const 0))))) (i32.const 0)",
        "",
    );
    let (mut srv, base) = with_mods("cancel", &[("a.wasm", block.clone())]);
    let (stop, _) = event::pre(&mut srv, Event::pre(kind::CHAT, vec![1.0]).with_data("hi"));
    assert!(stop, "a 만 있으면 막힘");
    done(srv, base);
    let (mut srv, base) = with_mods("uncancel", &[("a.wasm", block), ("b.wasm", unblock)]);
    let (stop, _) = event::pre(&mut srv, Event::pre(kind::CHAT, vec![1.0]).with_data("hi"));
    assert!(!stop, "b 가 뒤에서 풂");
    event::fire(&mut srv, Event::post(kind::CHAT, vec![1.0]).with_data("hi"));
    assert!(alive(&srv, "b"), "POST cancel 은 -1");
    done(srv, base);
}

/// 막은 서바이벌 부수기 (lg.b tryHarvestBlock false): 블록 그대로 · 아이템 안 떨굼 · 그 칸 S23 을 다시 보냄. POST 는 안 옴
#[test]
fn 막은_부수기는_칸을_다시_보낸다() {
    let m = ev_mod("guard", &sub(kind::BLOCK_BREAK, PRE, 0), "(i32.const 1)", "");
    let (mut srv, base) = with_mods("break", &[("a.wasm", m)]);
    let (i, rx) = add_player(&mut srv, "p");
    let pos = (2, 3, 2);
    let before = srv.world.get(pos.0, pos.1, pos.2);
    assert_ne!(before >> 4, 0);
    let items = srv.entities.len();
    packets(&rx);
    assert!(!crate::dig::harvest(&mut srv, i, pos), "막힘 = false");
    assert_eq!(srv.world.get(pos.0, pos.1, pos.2), before, "블록 그대로");
    assert_eq!(srv.entities.len(), items, "떨굼 없음");
    let p = packets(&rx);
    let s23: Vec<_> = p.iter().filter(|(id, _)| *id == 0x23).collect();
    assert_eq!(s23.len(), 1, "S23 한 번");
    let mut o = crate::proto::Out::id(0x23);
    o.pos(pos.0, pos.1, pos.2).varint(before as i32);
    assert_eq!(s23[0].1, o.0[1..].to_vec(), "그 칸의 지금 블록");
    done(srv, base);
}

/// 폭발 PRE: 막으면 블록·소리·S27 모두 없음. 칸 목록을 비우면 블록은 그대로지만 S27 은 감 (엔티티 피해는 정품대로)
#[test]
fn 폭발을_막거나_칸을_뺀다() {
    let stop = ev_mod("stop", &sub(kind::EXPLOSION, PRE, 0), "(i32.const 1)", "");
    let (mut srv, base) = with_mods("boom1", &[("a.wasm", stop)]);
    let (_i, rx) = add_player(&mut srv, "p");
    let snap: Vec<u16> = (-3..=3).flat_map(|x| (1..4).map(move |y| (x, y))).map(|(x, y)| srv.world.get(x, y, 0)).collect();
    packets(&rx);
    let got = crate::mob::explode::explode(&mut srv, None, 0.5, 3.0, 0.5, 4.0, true);
    assert!(got.is_empty());
    let after: Vec<u16> = (-3..=3).flat_map(|x| (1..4).map(move |y| (x, y))).map(|(x, y)| srv.world.get(x, y, 0)).collect();
    assert_eq!(snap, after, "블록 그대로");
    assert!(!packets(&rx).iter().any(|(id, _)| *id == 0x27), "S27 없음");
    done(srv, base);

    let keep_none = ev_mod("clear", &sub(kind::EXPLOSION, PRE, 0), "(drop (call $set_list (i32.const 0) (i32.const 0))) (i32.const 0)", "");
    let (mut srv, base) = with_mods("boom2", &[("a.wasm", keep_none)]);
    let (_i, rx) = add_player(&mut srv, "p");
    packets(&rx);
    crate::mob::explode::explode(&mut srv, None, 0.5, 3.0, 0.5, 4.0, true);
    let after: Vec<u16> = (-3..=3).flat_map(|x| (1..4).map(move |y| (x, y))).map(|(x, y)| srv.world.get(x, y, 0)).collect();
    assert_eq!(snap, after, "칸 목록이 비면 블록 그대로");
    assert!(packets(&rx).iter().any(|(id, _)| *id == 0x27), "폭발 자체는 일어남 (S27)");
    done(srv, base);
}

/// 무한 루프 사건은 그 모드만 내리고, 이동 사건은 종류 상한(500 µs/틱)을 넘으면 그 틱 남은 이동 사건을 건너뛴다
#[test]
fn 트랩과_종류_상한() {
    let lp = ev_mod("looper", &sub(kind::CHAT, POST, 0), "(loop $l (br $l)) (i32.const 0)", "");
    // 약 0.3 ms 쯤 도는 이동 구독 (상한 500 µs → 한 틱에 몇 번만)
    let spin = ev_mod("spin", &sub(kind::MOVE, PRE, 0), "(local.set $n (i32.const 200000)) (loop $l (local.set $n (i32.sub (local.get $n) (i32.const 1))) (br_if $l (local.get $n))) (i32.const 0)", "");
    let (mut srv, base) = with_mods("trap", &[("a.wasm", lp), ("b.wasm", spin)]);
    let t = std::time::Instant::now();
    event::fire(&mut srv, Event::post(kind::CHAT, vec![1.0]).with_data("x"));
    assert!(t.elapsed() < std::time::Duration::from_secs(2));
    // ---- regfix ---- 한 번 끊긴 것은 그 호출만 실패, 10 초 안 3 번째에 내림 (v5/cut.rs). 예산 창이 차면 건너뛰므로 틱을 사이에 둔다
    assert!(alive(&srv, "looper"));
    for _ in 0..20 {
        if !alive(&srv, "looper") {
            break;
        }
        srv.v5.as_mut().unwrap().runner.as_mut().unwrap().tick();
        event::fire(&mut srv, Event::post(kind::CHAT, vec![1.0]).with_data("x"));
    }
    assert!(!alive(&srv, "looper"), "무한 루프 모드는 내림");
    assert!(alive(&srv, "spin"));
    for k in 0..50 {
        event::pre(&mut srv, Event::pre(kind::MOVE, vec![1.0, 0.0, 4.0, 0.0, k as f64, 4.0, 0.0, 0.0, 0.0]));
    }
    let r = srv.v5.as_ref().unwrap().runner.as_ref().unwrap();
    let m = r.mods.iter().find(|m| m.manifest.id == "spin").unwrap();
    assert!(m.ev_skipped > 0, "상한을 넘은 이동 사건은 건너뜀 ({})", m.ev_skipped);
    assert!(!srv.v5.as_ref().unwrap().busy);
    done(srv, base);
}

/// 모드 명령: 등록(정품 이름은 -1) · 실행은 그 모드에만 CMD_RUN (인수) · 탭 완성 · 사건 안에서 mc_srv_data 채팅 · 권한
#[test]
fn 모드_명령과_탭_완성() {
    let data = r#"(data (i32.const 100) "home") (data (i32.const 110) "tp") (data (i32.const 120) "boss") (data (i32.const 130) "{\"text\":\"ok\"}") (data (i32.const 150) "set")"#;
    let init = "(if (i32.ne (call $cmd (i32.const 110) (i32.const 2) (i32.const 0)) (i32.const -1)) (then unreachable)) (drop (call $cmd (i32.const 100) (i32.const 4) (i32.const 0))) (drop (call $cmd (i32.const 120) (i32.const 4) (i32.const 3)))";
    // CMD_RUN: eid(8200) 에게 {"text":"ok"} · CMD_COMPLETE: "set" 답
    let ev = "(if (i32.eq (local.get $k) (i32.const 23)) (then (drop (call $chat (i32.trunc_f64_s (f64.load (i32.const 8200))) (i32.const 130) (i32.const 13))))) (if (i32.eq (local.get $k) (i32.const 24)) (then (drop (call $suggest (i32.const 150) (i32.const 3))))) (i32.const 0)";
    let m = ev_mod("homes", init, ev, data);
    let (mut srv, base) = with_mods("cmd", &[("a.wasm", m)]);
    srv.level.data.set("allowCommands", crate::nbt::Tag::Byte(0));
    assert!(alive(&srv, "homes"), "정품 이름 등록은 -1");
    let (i, rx) = add_player(&mut srv, "p");
    packets(&rx);
    assert!(event::on_command(&mut srv, i, "home a b"));
    let p = packets(&rx);
    assert!(p.iter().any(|(id, b)| *id == 0x02 && String::from_utf8_lossy(b).contains(r#"{"text":"ok"}"#)), "모드가 채팅을 보냄");
    assert!(!event::on_command(&mut srv, i, "time set 0"), "정품 명령은 넘긴다");
    // 권한 3 명령: op 아님 → commands.generic.permission
    assert!(event::on_command(&mut srv, i, "boss"));
    assert!(packets(&rx).iter().any(|(id, b)| *id == 0x02 && String::from_utf8_lossy(b).contains("commands.generic.permission")));
    let mut list = vec![];
    event::complete(&mut srv, i, "/ho", &mut list);
    assert_eq!(list, vec!["/home".to_string()], "권한 없는 /boss 는 안 보임");
    let mut list = vec![];
    event::complete(&mut srv, i, "/home s", &mut list);
    assert_eq!(list, vec!["set".to_string()]);
    done(srv, base);
}

/// mc_net: v5 확인을 마친 플레이어에서 온 gesshoku:net 만 그 모드에 NET_RECV, 모드가 send_to 로 되돌림 (S3F). 한도 넘으면 버림
#[test]
fn 모드_패킷_왕복과_한도() {
    // NET_RECV: 받은 바이트(사건 data — nums 1 개 뒤 8208 길이, 8212 바이트)를 그대로 되돌림
    let ev = "(if (i32.eq (local.get $k) (i32.const 25)) (then (drop (call $send_to (i32.trunc_f64_s (f64.load (i32.const 8200))) (i32.const 8212) (i32.load (i32.const 8208)))))) (i32.const 0)";
    let m = ev_mod("pinger", "", ev, "");
    let (mut srv, base) = with_mods("net", &[("a.wasm", m)]);
    let (i, rx) = add_player(&mut srv, "p");
    let body = event::net_encode("pinger", b"ping7");
    assert!(event::on_net(&mut srv, i, event::CH_NET, &body), "우리 채널은 먹는다");
    assert!(packets(&rx).iter().all(|(id, _)| *id != 0x3F), "v5 확인 전이면 모드에 안 감");
    srv.players[i].v5.st = super::srv::St::Ready;
    assert!(event::on_net(&mut srv, i, event::CH_NET, &body));
    let back: Vec<Vec<u8>> = packets(&rx).into_iter().filter(|(id, _)| *id == 0x3F).map(|(_, b)| b).collect();
    assert_eq!(back.len(), 1);
    let mut want = crate::proto::Out::id(0x3F);
    want.string(event::CH_NET).bytes(&body);
    assert_eq!(back[0], want.0[1..].to_vec(), "같은 모드 id 머리 + 바이트");
    // 없는 모드 id 는 버림 (먹기는 함)
    assert!(event::on_net(&mut srv, i, event::CH_NET, &event::net_encode("nobody", b"x")));
    assert!(!event::on_net(&mut srv, i, "gesshoku:te", b""), "다른 채널은 안 먹음");
    // 한 틱 8 통 한도 (앞에서 1 통 썼다)
    for _ in 0..20 {
        event::on_net(&mut srv, i, event::CH_NET, &body);
    }
    let n = packets(&rx).into_iter().filter(|(id, _)| *id == 0x3F).count();
    assert_eq!(n as u32, event::NET_IN_PER_TICK - 1, "한 틱 받는 한도");
    assert!(srv.v5.as_ref().unwrap().v6.net_dropped > 0);
    done(srv, base);
}

/// pdata: 플레이어 저장 NBT 의 Gesshoku.<모드id> 로 남는다 (다시 읽기 왕복)
#[test]
fn 플레이어_모드_자료_왕복() {
    let data = r#"(data (i32.const 100) "HOME")"#;
    // CHAT POST 에서 저장 → 같은 사건에서 다시 읽어 길이가 4 가 아니면 트랩
    let ev = "(drop (call $pset (i32.trunc_f64_s (f64.load (i32.const 8200))) (i32.const 100) (i32.const 4))) (if (i32.ne (call $pget (i32.trunc_f64_s (f64.load (i32.const 8200))) (i32.const 200) (i32.const 16)) (i32.const 4)) (then unreachable)) (i32.const 0)";
    let m = ev_mod("pd", &sub(kind::CHAT, POST, 0), ev, data);
    let (mut srv, base) = with_mods("pdata", &[("a.wasm", m)]);
    let (i, _rx) = add_player(&mut srv, "p");
    let eid = srv.players[i].eid;
    event::fire(&mut srv, Event::post(kind::CHAT, vec![eid as f64]).with_data("x"));
    assert!(alive(&srv, "pd"));
    let nbt = srv.players[i].save_nbt(srv.world.dim);
    let g = nbt.compound("Gesshoku").expect("Gesshoku 칸");
    match g.get("pd") {
        Some(crate::nbt::Tag::Bytes(b)) => assert_eq!(b.as_slice(), b"HOME"),
        other => panic!("ByteArray 아님: {other:?}"),
    }
    done(srv, base);
}

/// 모드 사건 표가 비면 정품 길은 그대로 (구독이 없으면 사건 자체를 안 만든다)
#[test]
fn 구독이_없으면_사건이_없다() {
    let m = ev_mod("idle", "", "(i32.const 1)", "");
    let (mut srv, base) = with_mods("idle", &[("a.wasm", m)]);
    for k in 1..=kind::EXPLOSION {
        assert!(!event::wants(&srv, k, PRE | POST), "종류 {k}");
    }
    let (i, _rx) = add_player(&mut srv, "p");
    assert!(crate::dig::harvest(&mut srv, i, (1, 3, 1)), "막는 모드가 있어도 구독이 없으면 정품대로 부서짐");
    done(srv, base);
}

/// ---- EK-08 ---- WORLD_SAVE: 구독한 모드는 저장 직전 [flush] 를 받는다. 시험 모드는 flush=1 이면 트랩 → 내려감
#[test]
fn 세계_저장_알림() {
    let ev = "(if (f64.eq (f64.load (i32.const 8200)) (f64.const 1)) (then unreachable)) (i32.const 0)";
    let m = ev_mod("saver", &sub(kind::WORLD_SAVE, PRE | POST, 0), ev, "");
    let (mut srv, base) = with_mods("wsave", &[("a.wasm", m)]);
    assert!(event::wants(&srv, kind::WORLD_SAVE, POST), "구독됨");
    assert!(!event::wants(&srv, kind::WORLD_SAVE, PRE), "PRE 는 없다");
    srv.save_all();
    assert!(alive(&srv, "saver"), "flush=0 저장은 그냥 받음");
    srv.save_all_flush();
    assert!(!alive(&srv, "saver"), "flush=1 저장을 받아 트랩으로 내려감 — 사건이 갔다");
    done(srv, base);
}
