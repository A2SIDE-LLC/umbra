//! ---- sbwengine ---- 엔티티에 붙은 모드 상자 (v5/entinv.rs) 시험: WAT 모드가 돼지에 붙인 상자를 열고,
//! 창 클릭 → changed, 멀어짐·돼지 사라짐 → 서버가 닫고 close, 가상 상자(-1)는 거리와 상관없음, NBT 저장 왕복.

use super::testkit::{wat, T};
use crate::proto::Item;
use crate::server::{test_server, Server};

fn add_player(srv: &mut Server, x: f64, y: f64, z: f64) -> usize {
    let (conn, rx) = crate::conn::Conn::test();
    std::mem::forget(rx);
    let eid = 1000 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, format!("p{}", srv.players.len()), eid as u128, conn);
    p.joined = true;
    p.x = x;
    p.y = y;
    p.z = z;
    p.on_ground = true;
    srv.players.push(p);
    srv.players.len() - 1
}

fn step(srv: &mut Server, n: u32) {
    for _ in 0..n {
        srv.tick += 1;
        super::srv::tick(srv);
        crate::container::tick(srv);
    }
}

fn ints(b: &[u8]) -> Vec<i32> {
    b.chunks(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect()
}

#[test]
fn 엔티티_상자_열기_클릭_자동닫힘_저장() {
    super::entinv::forget_all();
    let mut srv = test_server("entinv", 2);
    let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
    let pig = crate::mob::summon(&mut srv, crate::mob::Kind::Pig, 2.5, 4.0, 0.5);
    if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == pig) {
        m.no_ai = true;
    }
    let body = format!(
        r#"
  (global $n (mut i32) (i32.const 0))
  (global $h (mut i32) (i32.const 0))
  (data (i32.const 900) "r")
  (data (i32.const 902) "h")
  (data (i32.const 910) "BMP-2")
  (func $r (param $k i32) (param $v i32) (i32.store (i32.add (i32.const 1000) (i32.mul (local.get $k) (i32.const 4))) (local.get $v)))
  (func (export "mc_container_hook") (param $ev i32) (param $blk i32) (param $x i32) (param $y i32) (param $z i32) (param $a i32) (param $b i32) (result i32)
    (if (i32.ne (local.get $blk) (i32.const -1)) (then (return (i32.const 0))))
    (i32.store (i32.add (i32.const 2000) (global.get $h)) (local.get $ev))
    (i32.store (i32.add (i32.const 2004) (global.get $h)) (local.get $x))
    (i32.store (i32.add (i32.const 2008) (global.get $h)) (local.get $y))
    (i32.store (i32.add (i32.const 2012) (global.get $h)) (local.get $a))
    (global.set $h (i32.add (global.get $h) (i32.const 16)))
    (drop (call $ss (i32.const 902) (i32.const 1) (i32.const 2000) (global.get $h)))
    (i32.const 0))
  (func (export "mc_server_tick")
    (global.set $n (i32.add (global.get $n) (i32.const 1)))
    (if (i32.ne (global.get $n) (i32.const 1)) (then return))
    (call $r (i32.const 0) (call $make (i32.const 7) (i32.const 20)))
    (call $r (i32.const 1) (call $set (i32.const 7) (i32.const 3) (i32.const 264) (i32.const 5) (i32.const 0)))
    (call $r (i32.const 2) (call $open (i32.const 1000) (i32.const 7) (i32.const {pig}) (i32.const 20) (i32.const 910) (i32.const 5)))
    (call $r (i32.const 3) (call $size (i32.const 7)))
    (call $r (i32.const 4) (call $view (i32.const 7)))
    (call $r (i32.const 5) (call $set (i32.const 7) (i32.const 99) (i32.const 264) (i32.const 1) (i32.const 0)))
    (call $r (i32.const 6) (call $make (i32.const 7) (i32.const 9)))
    (call $r (i32.const 7) (call $get (i32.const 7) (i32.const 3) (i32.const 3000)))
    (call $r (i32.const 8) (i32.load16_s (i32.const 3000)))
    (call $r (i32.const 9) (call $make (i32.const 8) (i32.const 103)))
    (drop (call $ss (i32.const 900) (i32.const 1) (i32.const 1000) (i32.const 40))))"#
    );
    let imports = r#"(import "mc_container" "ent_make" (func $make (param i32 i32) (result i32)))
  (import "mc_container" "ent_open" (func $open (param i32 i32 i32 i32 i32 i32) (result i32)))
  (import "mc_container" "ent_size" (func $size (param i32) (result i32)))
  (import "mc_container" "ent_get" (func $get (param i32 i32 i32) (result i32)))
  (import "mc_container" "ent_set" (func $set (param i32 i32 i32 i32 i32) (result i32)))
  (import "mc_container" "ent_viewers" (func $view (param i32) (result i32)))
  (import "mc_store" "set" (func $ss (param i32 i32 i32 i32) (result i32)))"#;
    let w = wat::parse_str(wat(&T { id: "veh", extra_json: r#","groups":["base","content","server","container","store"]"#, imports, body: &body, ..Default::default() })).unwrap();
    let base = crate::scratch().join(format!("entinv-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mods = base.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::write(mods.join("veh.wasm"), w).unwrap();
    let dir = srv.level.dir.clone();
    let v = super::srv::open(Some(&mods), &dir, &mut srv.level.data, &crate::props::Props::default()).expect("v5 열기");
    srv.v5 = Some(v);
    let store = |srv: &Server, k: &[u8]| srv.v5.as_ref().unwrap().runner.as_ref().unwrap().store_of("veh").unwrap().get(k).map(ints);

    step(&mut srv, 1);
    let win = crate::container::open_id(&srv, pi);
    assert!(win != 0, "창이 열림");
    assert_eq!(store(&srv, b"r").unwrap(), vec![0, 0, win as i32, 20, 1, -1, 1, 0, 264, -1], "만들기·쓰기·열기·크기·연 사람·틀린 칸·다시 만들기·읽기·103칸 거절");
    assert_eq!(store(&srv, b"h").unwrap(), vec![1, 7, pig, 1000], "open 사건 (blk -1, 키, 붙은 eid, 플레이어)");

    // 칸 3(다이아 5) 집기 — 창 클릭 → changed (a = 칸)
    crate::container::on_click(&mut srv, pi, win, 3, 0, 1, 0, Some(Item::new(264, 5, 0)));
    assert_eq!(super::entinv::get(&dir, "veh", 7, 3), Some(None), "칸이 비었다");
    assert_eq!(srv.players[pi].inv.cursor.as_ref().map(|c| (c.id, c.count)), Some((264, 5)));
    assert_eq!(&store(&srv, b"h").unwrap()[4..], &[3, 7, pig, 3], "changed 칸 3");
    // 다시 놓기
    crate::container::on_click(&mut srv, pi, win, 10, 0, 2, 0, None);
    assert_eq!(super::entinv::get(&dir, "veh", 7, 10).flatten().map(|i| i.count), Some(5));

    // 8칸 안에서는 그대로, 멀어지면 다음 틱에 닫힘 + close
    srv.players[pi].x = 9.0;
    step(&mut srv, 1);
    assert_eq!(crate::container::open_id(&srv, pi), win, "거리 제곱 42 < 64 → 그대로");
    srv.players[pi].x = 12.0;
    step(&mut srv, 2);
    assert_eq!(crate::container::open_id(&srv, pi), 0, "8칸 밖 → 닫힘");
    let h = store(&srv, b"h").unwrap();
    assert_eq!(&h[h.len() - 4..], &[2, 7, pig, 1000], "close 사건");

    // 돼지가 사라지면 닫힘
    srv.players[pi].x = 0.5;
    let hd = super::entinv::handle(&dir, "veh", 7);
    let win2 = crate::container::open_ent(&mut srv, pi, hd, pig, 20, "", None);
    step(&mut srv, 1);
    assert_eq!(crate::container::open_id(&srv, pi), win2);
    srv.mobs.list.iter_mut().find(|m| m.eid == pig).unwrap().removed = true;
    step(&mut srv, 1);
    assert_eq!(crate::container::open_id(&srv, pi), 0, "붙은 엔티티가 사라짐 → 닫힘");

    // 가상 상자(-1)는 멀어도 그대로, 지우면(free 와 같은 길) 닫힘
    let win3 = crate::container::open_ent(&mut srv, pi, hd, -1, 20, "", None);
    srv.players[pi].x = 500.0;
    step(&mut srv, 1);
    assert_eq!(crate::container::open_id(&srv, pi), win3, "가상 상자는 거리 검사 없음");
    assert_eq!(crate::container::ent_viewers(&srv, hd), vec![pi]);
    assert_eq!(crate::container::close_ent(&mut srv, hd), 1);
    assert_eq!(crate::container::open_id(&srv, pi), 0);

    // NBT 태그까지 저장 왕복
    let mut sword = Item::new(276, 1, 0);
    let mut tag = crate::nbt::Compound::new();
    tag.set("RepairCost", crate::nbt::Tag::Int(3));
    sword.tag = Some(tag);
    assert!(super::entinv::set(&dir, "veh", 7, 0, Some(sword.clone())));
    super::entinv::save(&dir);
    super::entinv::forget_all();
    assert_eq!(super::entinv::size(&dir, "veh", 7), Some(20));
    assert_eq!(super::entinv::get(&dir, "veh", 7, 0), Some(Some(sword)), "태그 그대로");
    assert_eq!(super::entinv::get(&dir, "veh", 7, 10).flatten().map(|i| (i.id, i.count)), Some((264, 5)));
    assert!(super::entinv::free(&dir, "veh", 7).is_some());
    assert_eq!(super::entinv::size(&dir, "veh", 7), None);
    drop(srv);
    let _ = std::fs::remove_dir_all(base);
}

/// ---- sbwengine ---- 54 칸 넘는 상자: ent_open_def (원본 SBW Huge 6×17) → 우리 클라에 gesshoku:ewin + S2D 108 칸, 칸 넣고 빼기, 정의 틀리면 -1
#[test]
fn 엔티티_상자_정의_화면_102칸() {
    super::entinv::forget_all();
    let mut srv = test_server("entinv-def", 2);
    let (conn, rx) = crate::conn::Conn::test();
    let mut p = crate::player::Player::new(1000, "p0".into(), 1000, conn);
    p.joined = true;
    p.x = 0.5;
    p.y = 4.0;
    p.z = 0.5;
    p.v5.st = crate::v5::srv::St::Ready;
    srv.players.push(p);
    let pi = 0;
    let def = r#"{"cols":17,"rows":6,"gui":{"width":320,"height":222,"background":"huge.png","tex_w":328,"tex_h":328,"player":[80,139],"inventory_label":false}}"#;
    // ---- rtmgaps ---- rules 는 이제 받는다 → 아직 못 쓰는 `faces` 로 거절 확인
    let bad = r#"{"slots":9,"faces":{}}"#;
    let esc = |s: &str| s.replace('"', "\\\"");
    let body = format!(
        r#"
  (global $n (mut i32) (i32.const 0))
  (data (i32.const 900) "r")
  (data (i32.const 1200) "{d}")
  (data (i32.const 1800) "{b}")
  (data (i32.const 1900) "Huge")
  (func (export "mc_server_tick")
    (global.set $n (i32.add (global.get $n) (i32.const 1)))
    (if (i32.ne (global.get $n) (i32.const 1)) (then return))
    (i32.store (i32.const 1000) (call $bad_open (i32.const 1000) (i32.const 3) (i32.const -1) (i32.const 1800) (i32.const {bl}) (i32.const 0) (i32.const 0)))
    (i32.store (i32.const 1004) (call $plain (i32.const 1000) (i32.const 4) (i32.const -1) (i32.const 60) (i32.const 0) (i32.const 0)))
    (i32.store (i32.const 1008) (call $bad_open (i32.const 1000) (i32.const 9) (i32.const -1) (i32.const 1200) (i32.const {dl}) (i32.const 1900) (i32.const 4)))
    (i32.store (i32.const 1012) (call $size (i32.const 9)))
    (drop (call $ss (i32.const 900) (i32.const 1) (i32.const 1000) (i32.const 16))))"#,
        d = esc(def),
        b = esc(bad),
        dl = def.len(),
        bl = bad.len()
    );
    let imports = r#"(import "mc_container" "ent_open_def" (func $bad_open (param i32 i32 i32 i32 i32 i32 i32) (result i32)))
  (import "mc_container" "ent_open" (func $plain (param i32 i32 i32 i32 i32 i32) (result i32)))
  (import "mc_container" "ent_size" (func $size (param i32) (result i32)))
  (import "mc_store" "set" (func $ss (param i32 i32 i32 i32) (result i32)))"#;
    let w = wat::parse_str(wat(&T { id: "veh", extra_json: r#","groups":["base","content","server","container","store"]"#, imports, body: &body, ..Default::default() })).unwrap();
    let base = crate::scratch().join(format!("entinv-def-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mods = base.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::write(mods.join("veh.wasm"), w).unwrap();
    let dir = srv.level.dir.clone();
    srv.v5 = Some(super::srv::open(Some(&mods), &dir, &mut srv.level.data, &crate::props::Props::default()).expect("v5 열기"));
    while rx.try_recv().is_ok() {}
    step(&mut srv, 1);
    let r = srv.v5.as_ref().unwrap().runner.as_ref().unwrap().store_of("veh").unwrap().get(b"r").map(ints).unwrap();
    let win = crate::container::open_id(&srv, pi);
    assert_eq!(r, vec![-1, -1, win as i32, 102], "면(faces) 있는 정의 -1 · 정품 창 54 넘음 -1 · Huge 열림 · 102 칸");
    // 보낸 것: S3F gesshoku:ewin (창 번호 · 모드 id · 정의) 바로 뒤 S2D minecraft:chest 108 칸
    let pk: Vec<Vec<u8>> = rx.try_iter().filter_map(|m| match m { crate::conn::Msg::Packet(b) => Some(b), _ => None }).collect();
    let i3f = pk.iter().position(|b| b[0] == 0x3F && b.windows(13).any(|w| w == b"gesshoku:ewin")).expect("gesshoku:ewin");
    let s2d = &pk[i3f + 1];
    assert_eq!(s2d[0], 0x2D, "ewin 바로 뒤 S2D");
    assert_eq!((s2d[1], *s2d.last().unwrap()), (win, 108), "창 번호 · 칸 수 108 (u8 칸 — 정품 S2D 한도 255)");
    let ew = &pk[i3f];
    let at = ew.windows(13).position(|w| w == b"gesshoku:ewin").unwrap() + 13;
    // 0x3F 본문 = 채널 글 뒤 그대로 (1.8 은 길이 없이 끝까지)
    let d = &ew[at..];
    assert_eq!(d[0], win);
    assert_eq!(&d[3..6], b"veh");
    // 칸 넣고 빼기: 맨 끝 칸 101 에 놓고, 칸 0 에서 집기 (서버 칸 = 창 칸 0..101, 102..107 잠김, 그 뒤 가방)
    srv.players[pi].inv.main[0] = Some(Item::new(264, 7, 0));
    crate::container::on_click(&mut srv, pi, win, (108 + 27) as i16, 0, 1, 0, Some(Item::new(264, 7, 0)));
    crate::container::on_click(&mut srv, pi, win, 101, 0, 2, 0, None);
    assert_eq!(super::entinv::get(&dir, "veh", 9, 101).flatten().map(|i| (i.id, i.count)), Some((264, 7)), "칸 101 에 들어감");
    crate::container::on_click(&mut srv, pi, win, 101, 0, 3, 0, Some(Item::new(264, 7, 0)));
    assert_eq!(srv.players[pi].inv.cursor.as_ref().map(|c| c.count), Some(7), "칸 101 에서 다시 집음");
    assert_eq!(super::entinv::get(&dir, "veh", 9, 101), Some(None));
    crate::container::on_click(&mut srv, pi, win, 104, 0, 4, 0, None);
    assert_eq!(srv.players[pi].inv.cursor.as_ref().map(|c| c.count), Some(7), "잠긴 칸 104 에는 못 놓는다");
    // 다시 놓고 쉬프트 클릭: 상자 → 가방 (수레 상자 규칙)
    crate::container::on_click(&mut srv, pi, win, 101, 0, 5, 0, None);
    crate::container::on_click(&mut srv, pi, win, 101, 0, 6, 1, Some(Item::new(264, 7, 0)));
    assert_eq!(super::entinv::get(&dir, "veh", 9, 101), Some(None));
    assert_eq!(srv.players[pi].inv.main.iter().flatten().map(|i| i.count as i32).sum::<i32>(), 7, "상자 → 가방 (쉬프트)");
    drop(srv);
    let _ = std::fs::remove_dir_all(base);
}

/// ---- sbwengine 6 ---- ent_close_for: 둘이 같은 상자를 보고 있을 때 한 사람만 닫힌다 (원본 stillValid 는 사람마다).
/// 1 닫음 · 다시 부르면 0 (안 보고 있음) · 없는 사람·없는 상자 -1 · 남은 사람 창은 그대로
#[test]
fn 엔티티_상자_사람별_닫기() {
    super::entinv::forget_all();
    let mut srv = test_server("entinv-for", 2);
    let p0 = add_player(&mut srv, 0.5, 4.0, 0.5);
    let p1 = add_player(&mut srv, 1.5, 4.0, 0.5);
    let body = r#"
  (global $n (mut i32) (i32.const 0))
  (data (i32.const 900) "r")
  (func $r (param $k i32) (param $v i32) (i32.store (i32.add (i32.const 1000) (i32.mul (local.get $k) (i32.const 4))) (local.get $v)))
  (func (export "mc_server_tick")
    (global.set $n (i32.add (global.get $n) (i32.const 1)))
    (if (i32.eq (global.get $n) (i32.const 1)) (then
      (drop (call $make (i32.const 7) (i32.const 27)))
      (call $r (i32.const 0) (call $open (i32.const 1000) (i32.const 7) (i32.const -1) (i32.const 27) (i32.const 0) (i32.const 0)))
      (call $r (i32.const 1) (call $open (i32.const 1001) (i32.const 7) (i32.const -1) (i32.const 27) (i32.const 0) (i32.const 0)))
      (call $r (i32.const 2) (call $view (i32.const 7)))))
    (if (i32.eq (global.get $n) (i32.const 2)) (then
      (call $r (i32.const 3) (call $cfor (i32.const 1000) (i32.const 7)))
      (call $r (i32.const 4) (call $cfor (i32.const 1000) (i32.const 7)))
      (call $r (i32.const 5) (call $cfor (i32.const 4242) (i32.const 7)))
      (call $r (i32.const 6) (call $cfor (i32.const 1001) (i32.const 8)))
      (call $r (i32.const 7) (call $view (i32.const 7)))
      (drop (call $ss (i32.const 900) (i32.const 1) (i32.const 1000) (i32.const 32))))))"#;
    let imports = r#"(import "mc_container" "ent_make" (func $make (param i32 i32) (result i32)))
  (import "mc_container" "ent_open" (func $open (param i32 i32 i32 i32 i32 i32) (result i32)))
  (import "mc_container" "ent_viewers" (func $view (param i32) (result i32)))
  (import "mc_container" "ent_close_for" (func $cfor (param i32 i32) (result i32)))
  (import "mc_store" "set" (func $ss (param i32 i32 i32 i32) (result i32)))"#;
    let w = wat::parse_str(wat(&T { id: "vehf", extra_json: r#","groups":["base","content","server","container","store"]"#, imports, body, ..Default::default() })).unwrap();
    let base = crate::scratch().join(format!("entinv-for-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mods = base.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::write(mods.join("vehf.wasm"), w).unwrap();
    let dir = srv.level.dir.clone();
    let v = super::srv::open(Some(&mods), &dir, &mut srv.level.data, &crate::props::Props::default()).expect("v5 열기");
    srv.v5 = Some(v);
    step(&mut srv, 1);
    let (w0, w1) = (crate::container::open_id(&srv, p0), crate::container::open_id(&srv, p1));
    assert!(w0 != 0 && w1 != 0, "둘 다 열림");
    step(&mut srv, 1);
    let r = srv.v5.as_ref().unwrap().runner.as_ref().unwrap().store_of("vehf").unwrap().get(b"r").map(ints).unwrap();
    assert_eq!(&r[2..], &[2, 1, 0, -1, -1, 1], "연 사람 2 → p0 만 닫음 1 → 다시 0 → 없는 사람 -1 → 없는 상자 -1 → 남은 사람 1");
    assert_eq!(crate::container::open_id(&srv, p0), 0, "p0 닫힘");
    assert_eq!(crate::container::open_id(&srv, p1), w1, "p1 은 그대로 (close(key) 와 다름)");
    drop(srv);
    let _ = std::fs::remove_dir_all(base);
}

/// ---- sbwengine 7 ---- effect_ticks: 틱 그대로 (원본 BLU-43 실명 30 틱 — /effect 는 초라 2 초 = 40 틱이 됐다), 10 틱 뒤 20, 0 = 지우기, 없는 효과 지우기 -1
#[test]
fn 물약_효과_틱() {
    let mut srv = test_server("effect-ticks", 2);
    let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
    let eid = srv.players[pi].eid;
    assert_eq!(super::srvdata::effect_ticks(&mut srv, eid, 15, 30, 0, true), 0);
    let dur = |srv: &Server| crate::potion::active(srv, pi).iter().find(|e| e.id == 15).map(|e| (e.dur, e.particles));
    assert_eq!(dur(&srv), Some((30, false)), "30 틱 · 입자 숨김");
    for _ in 0..10 {
        srv.tick += 1;
        crate::potion::tick(&mut srv);
    }
    assert_eq!(dur(&srv).map(|d| d.0), Some(20), "틱마다 1 씩 (정품 onUpdate)");
    assert_eq!(super::srvdata::effect_ticks(&mut srv, eid, 15, 0, 0, false), 0, "지우기");
    assert_eq!(dur(&srv), None);
    assert_eq!(super::srvdata::effect_ticks(&mut srv, eid, 15, 0, 0, false), -1, "없는 효과 지우기");
    assert_eq!(super::srvdata::effect_ticks(&mut srv, eid, 99, 10, 0, false), -1, "없는 효과 번호");
    assert_eq!(super::srvdata::effect_ticks(&mut srv, 4242, 1, 10, 0, false), -1, "없는 엔티티");
    // 몹도 같은 길
    let pig = crate::mob::summon(&mut srv, crate::mob::Kind::Pig, 2.5, 4.0, 0.5);
    assert_eq!(super::srvdata::effect_ticks(&mut srv, pig, 2, 600, 2, true), 0);
    let m = srv.mobs.list.iter().find(|m| m.eid == pig).unwrap();
    assert_eq!(m.effects.get(&2).map(|e| (e.dur, e.amp)), Some((600, 2)));
}

/// ---- sbwengine 8차 ---- 걸린 효과 읽기 (정품 getActivePotionEffects): id 순 · 남은 틱 · amp · 깃발, 16 바이트씩
#[test]
fn 물약_효과_읽기() {
    use super::srvdata::{effect_ticks, effects_bytes, effects_of};
    let mut srv = test_server("effects-read", 2);
    let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
    let eid = srv.players[pi].eid;
    assert_eq!(effects_of(&srv, eid).map(|v| v.len()), Some(0), "아무것도 없으면 빈 목록");
    assert_eq!(effect_ticks(&mut srv, eid, 15, 30, 0, true), 0);
    assert_eq!(effect_ticks(&mut srv, eid, 1, 200, 1, false), 0);
    for _ in 0..5 {
        srv.tick += 1;
        crate::potion::tick(&mut srv);
    }
    let v = effects_of(&srv, eid).unwrap();
    let got: Vec<(i32, i32, i32, bool)> = v.iter().map(|e| (e.id, e.dur, e.amp, e.particles)).collect();
    assert_eq!(got, vec![(1, 195, 1, true), (15, 25, 0, false)], "id 순 · 5 틱 뒤 남은 틱");
    let b = effects_bytes(&v);
    assert_eq!(b.len(), 32);
    assert_eq!(&b[16..32], &[15, 0, 0, 0, 25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], "id·틱·amp·깃발(입자 숨김 = 0)");
    assert_eq!(i32::from_le_bytes([b[12], b[13], b[14], b[15]]), 2, "신속은 입자 보임 = 깃발 2");
    let pig = crate::mob::summon(&mut srv, crate::mob::Kind::Pig, 2.5, 4.0, 0.5);
    assert_eq!(effect_ticks(&mut srv, pig, 2, 600, 2, true), 0);
    assert_eq!(effects_of(&srv, pig).map(|v| v.iter().map(|e| (e.id, e.dur, e.amp)).collect::<Vec<_>>()), Some(vec![(2, 600, 2)]), "몹도");
    assert!(effects_of(&srv, 4242).is_none(), "없는 엔티티");
}

/// ---- sbwengine 11 ---- 팀 읽기 (정품 Entity.getTeam · isOnSameTeam — SBW SeekTool.IS_FRIENDLY):
/// 플레이어 = 이름, 몹 = UUID 문자열로 팀을 찾는다. 한쪽이라도 팀이 없으면 같은 팀 아님, 없는 엔티티 -1
#[test]
fn sbw_팀_읽기_같은_팀() {
    use super::srvdata::{same_team, team_of_eid};
    let mut srv = test_server("team-read", 2);
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    let b = add_player(&mut srv, 1.5, 4.0, 0.5);
    let c = add_player(&mut srv, 2.5, 4.0, 0.5);
    let (ea, eb, ec) = (srv.players[a].eid, srv.players[b].eid, srv.players[c].eid);
    let pig = crate::mob::summon(&mut srv, crate::mob::Kind::Pig, 3.5, 4.0, 0.5);
    assert_eq!(team_of_eid(&srv, ea), Ok(None), "팀 없음");
    assert_eq!(same_team(&srv, ea, eb), 0, "둘 다 팀 없음 = 같은 팀 아님 (정품 getTeam() != null 먼저)");
    srv.scoreboard.teams.push(crate::scoreboard::Team::new("red"));
    srv.scoreboard.teams.push(crate::scoreboard::Team::new("blue"));
    let (na, nb, nc) = (srv.players[a].name.clone(), srv.players[b].name.clone(), srv.players[c].name.clone());
    assert!(srv.scoreboard.team_join(&na, "red"));
    assert!(srv.scoreboard.team_join(&nb, "red"));
    assert!(srv.scoreboard.team_join(&nc, "blue"));
    let pig_uuid = crate::level::uuid_string(srv.mobs.list.iter().find(|m| m.eid == pig).unwrap().uuid);
    assert!(srv.scoreboard.team_join(&pig_uuid, "red"));
    assert_eq!(team_of_eid(&srv, ea), Ok(Some("red".to_string())));
    assert_eq!(team_of_eid(&srv, ec), Ok(Some("blue".to_string())));
    assert_eq!(team_of_eid(&srv, pig), Ok(Some("red".to_string())), "몹은 UUID 문자열로");
    assert_eq!(team_of_eid(&srv, 4242), Err(()), "없는 엔티티");
    assert_eq!(same_team(&srv, ea, eb), 1);
    assert_eq!(same_team(&srv, ea, ea), 1, "나 자신도 (팀이 있으면)");
    assert_eq!(same_team(&srv, ea, ec), 0);
    assert_eq!(same_team(&srv, eb, pig), 1, "플레이어와 몹");
    assert_eq!(same_team(&srv, ea, 4242), -1);
    // 팀을 옮기면 (정품 addPlayerToTeam 은 앞 팀에서 뺀다)
    assert!(srv.scoreboard.team_join(&nb, "blue"));
    assert_eq!((same_team(&srv, ea, eb), same_team(&srv, eb, ec)), (0, 1));
}

/// ---- rtmgaps ---- 엔티티 상자 정의의 칸 규칙 `rules` (RTM 화물차 칸당 1개 — 원본 EntityFreightCar.getInventoryStackLimit 1)와
/// 칸 아이템 NBT 읽기·쓰기 `ent_get_item`·`ent_set_item` (짐의 ModelName 같은 태그를 지키며).
/// 칸 0·1 = 최대 1 · 칸 2 = 다이아만 · 칸 3 = 못 집음 · 칸 4 = 규칙 없음. 쉬프트로 넣을 때 칸 최대를 넘는 개수는 가방에 남는다 (원본은 사라짐)
#[test]
fn rtmgaps_엔티티_상자_칸_규칙과_nbt() {
    super::entinv::forget_all();
    let mut srv = test_server("entinv-rules", 2);
    let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
    let def = r#"{"slots":5,"rules":[{"max":1},{"max":1},{"accept":["minecraft:diamond"],"max":1},{"take":false},{}]}"#;
    let mut cargo = Item::new(264, 3, 0);
    let mut tag = crate::nbt::Compound::new();
    tag.set("ModelName", crate::nbt::Tag::Str("kiha600".into()));
    cargo.tag = Some(tag);
    let nbt = crate::nbt::write(&cargo.to_nbt(None));
    let esc = |s: &str| s.replace('"', "\\\"");
    let hex = |b: &[u8]| b.iter().map(|x| format!("\\{x:02x}")).collect::<String>();
    let body = format!(
        r#"
  (global $n (mut i32) (i32.const 0))
  (data (i32.const 900) "r")
  (data (i32.const 902) "g")
  (data (i32.const 1200) "{d}")
  (data (i32.const 1600) "{nb}")
  (data (i32.const 1900) "junk")
  (func $r (param $k i32) (param $v i32) (i32.store (i32.add (i32.const 1000) (i32.mul (local.get $k) (i32.const 4))) (local.get $v)))
  (func (export "mc_server_tick")
    (global.set $n (i32.add (global.get $n) (i32.const 1)))
    (if (i32.ne (global.get $n) (i32.const 1)) (then return))
    (call $r (i32.const 0) (call $open (i32.const 1000) (i32.const 11) (i32.const -1) (i32.const 1200) (i32.const {dl}) (i32.const 0) (i32.const 0)))
    (call $r (i32.const 1) (call $seti (i32.const 11) (i32.const 4) (i32.const 1600) (i32.const {nl})))
    (call $r (i32.const 2) (call $geti (i32.const 11) (i32.const 4) (i32.const 3000) (i32.const 512)))
    (call $r (i32.const 3) (call $geti (i32.const 11) (i32.const 4) (i32.const 3600) (i32.const 4)))
    (call $r (i32.const 4) (call $geti (i32.const 11) (i32.const 1) (i32.const 3700) (i32.const 64)))
    (call $r (i32.const 5) (call $geti (i32.const 11) (i32.const 9) (i32.const 3700) (i32.const 64)))
    (call $r (i32.const 6) (call $geti (i32.const 99) (i32.const 0) (i32.const 3700) (i32.const 64)))
    (call $r (i32.const 7) (call $seti (i32.const 11) (i32.const 1) (i32.const 1900) (i32.const 4)))
    (call $r (i32.const 8) (call $seti (i32.const 11) (i32.const 3) (i32.const 1600) (i32.const 0)))
    (drop (call $ss (i32.const 902) (i32.const 1) (i32.const 3000) (i32.const {nl})))
    (drop (call $ss (i32.const 900) (i32.const 1) (i32.const 1000) (i32.const 36))))"#,
        d = esc(def),
        dl = def.len(),
        nb = hex(&nbt),
        nl = nbt.len()
    );
    let imports = r#"(import "mc_container" "ent_open_def" (func $open (param i32 i32 i32 i32 i32 i32 i32) (result i32)))
  (import "mc_container" "ent_get_item" (func $geti (param i32 i32 i32 i32) (result i32)))
  (import "mc_container" "ent_set_item" (func $seti (param i32 i32 i32 i32) (result i32)))
  (import "mc_store" "set" (func $ss (param i32 i32 i32 i32) (result i32)))"#;
    let w = wat::parse_str(wat(&T { id: "veh", extra_json: r#","groups":["base","content","server","container","store"]"#, imports, body: &body, ..Default::default() })).unwrap();
    let base = crate::scratch().join(format!("entinv-rules-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mods = base.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::write(mods.join("veh.wasm"), w).unwrap();
    let dir = srv.level.dir.clone();
    srv.v5 = Some(super::srv::open(Some(&mods), &dir, &mut srv.level.data, &crate::props::Props::default()).expect("v5 열기"));
    step(&mut srv, 1);
    let store = |srv: &Server, k: &[u8]| srv.v5.as_ref().unwrap().runner.as_ref().unwrap().store_of("veh").unwrap().get(k).map(|b| b.to_vec());
    let r = ints(&store(&srv, b"r").unwrap());
    let win = crate::container::open_id(&srv, pi);
    assert!(win != 0, "규칙 있는 정의로 열림 (예전엔 -1)");
    let nl = nbt.len() as i32;
    assert_eq!(r, vec![win as i32, 0, nl, nl, 0, -1, -1, -1, 0], "열기 · NBT 쓰기 · 읽기(전체 길이) · cap 4 도 전체 길이 · 빈칸 0 · 없는 칸·없는 상자 -1 · 깨진 NBT -1 · 0 바이트 = 비우기");
    assert_eq!(store(&srv, b"g").unwrap(), nbt, "읽은 바이트 = 쓴 NBT 그대로");
    assert_eq!(super::entinv::get(&dir, "veh", 11, 4), Some(Some(cargo.clone())), "태그(ModelName)까지");

    // 창 9 칸(모드 5 + 잠김 4) 뒤 가방 27 · 핫바 9 → 핫바 0 = 창 칸 36
    let hot0 = 36i16;
    let mut a = 1i16;
    let mut click = |srv: &mut Server, slot: i16, mode: u8, claimed: Option<Item>| {
        crate::container::on_click(srv, pi, win, slot, 0, a, mode, claimed);
        a += 1;
    };
    // 다이아 5 집어 칸 0(최대 1)에 놓기 → 1 개만, 손에 4
    srv.players[pi].inv.main[0] = Some(Item::new(264, 5, 0));
    click(&mut srv, hot0, 0, Some(Item::new(264, 5, 0)));
    click(&mut srv, 0, 0, None);
    assert_eq!(super::entinv::get(&dir, "veh", 11, 0).flatten().map(|i| i.count), Some(1), "칸 최대 1 (원본 getInventoryStackLimit)");
    assert_eq!(srv.players[pi].inv.cursor.as_ref().map(|c| c.count), Some(4));
    // 칸 3(못 집음)에 놓기 → 놓이지만 다시 집지 못한다
    click(&mut srv, 3, 0, None);
    assert_eq!(super::entinv::get(&dir, "veh", 11, 3).flatten().map(|i| i.count), Some(4));
    click(&mut srv, 3, 0, Some(Item::new(264, 4, 0)));
    assert!(srv.players[pi].inv.cursor.is_none(), "take:false 칸에서 못 집음");
    assert_eq!(super::entinv::get(&dir, "veh", 11, 3).flatten().map(|i| i.count), Some(4));
    // 돌 6 개: 칸 2(다이아만)에는 안 놓이고, 쉬프트 클릭은 같은 규칙 칸(0·1 — 최대 1)에 1 개만, 나머지 5 는 가방에
    srv.players[pi].inv.main[1] = Some(Item::new(4, 6, 0));
    click(&mut srv, hot0 + 1, 0, Some(Item::new(4, 6, 0)));
    click(&mut srv, 2, 0, None);
    assert_eq!(super::entinv::get(&dir, "veh", 11, 2), Some(None), "accept 목록 밖 → 안 놓임");
    assert_eq!(srv.players[pi].inv.cursor.as_ref().map(|c| (c.id, c.count)), Some((4, 6)));
    click(&mut srv, hot0 + 1, 0, None);
    assert!(srv.players[pi].inv.cursor.is_none());
    click(&mut srv, hot0 + 1, 1, Some(Item::new(4, 6, 0)));
    assert_eq!(super::entinv::get(&dir, "veh", 11, 1).flatten().map(|i| (i.id, i.count)), Some((4, 1)), "쉬프트도 칸 최대 1");
    let left: i32 = srv.players[pi].inv.main.iter().flatten().filter(|i| i.id == 4).map(|i| i.count as i32).sum();
    assert_eq!(left, 5, "넘는 개수는 사라지지 않고 가방에 (원본은 setInventorySlotContents 가 잘라 사라짐 — 의도한 차이)");
    // 정의 없는 ent_open 은 예전처럼 규칙 없음 (수레 상자)
    let hd = super::entinv::handle(&dir, "veh", 12);
    super::entinv::make(&dir, "veh", 12, 9);
    crate::container::close_ent(&mut srv, super::entinv::handle(&dir, "veh", 11));
    let w2 = crate::container::open_ent(&mut srv, pi, hd, -1, 9, "", None);
    assert!(w2 != 0);
    drop(srv);
    let _ = std::fs::remove_dir_all(base);
}

/// ---- rtmgaps2 ---- 규칙 없이 `shift_in` 만 있는 정의도 서버 창이 정의 계획을 쓴다 (예전엔 상자 틀이면 정의를 버렸다):
/// 핫바 → NPC main 0..27 만, main 이 꽉 차면 갑옷 칸(27..31)에 안 들어가고 가방에 남는다 (원본 ContainerNPC: mergeItemStack 실패 → null)
#[test]
fn rtmgaps2_엔티티_상자_쉬프트_범위() {
    super::entinv::forget_all();
    let mut srv = test_server("entinv-shiftin", 2);
    let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
    let dir = srv.level.dir.clone();
    assert_eq!(super::entinv::make(&dir, "npc", 21, 31), 0);
    let h = super::entinv::handle(&dir, "npc", 21);
    let def = crate::v5::inv::InvDef::parse_ent(&serde_json::json!({"slots": 31, "shift_in": [0, 27]})).unwrap();
    let win = crate::container::open_ent_def(&mut srv, pi, h, -1, 31, "NPC", None, Some(def));
    assert!(win != 0);
    // 창 = 모드 31 + 잠김 5 = 36, 가방 36..63, 핫바 63..72
    let hot0 = 63i16;
    srv.players[pi].inv.main[0] = Some(Item::new(264, 5, 0));
    crate::container::on_click(&mut srv, pi, win, hot0, 0, 1, 1, Some(Item::new(264, 5, 0)));
    assert_eq!(super::entinv::get(&dir, "npc", 21, 0).flatten().map(|i| (i.id, i.count)), Some((264, 5)), "핫바 → main 첫 칸");
    // main 27칸을 다른 것으로 채우고 다시 쉬프트 → 갑옷 칸에 안 들어감
    for k in 0..27 {
        super::entinv::set(&dir, "npc", 21, k, Some(Item::new(1, 64, 0)));
    }
    srv.players[pi].inv.main[1] = Some(Item::new(310, 1, 0));
    crate::container::on_click(&mut srv, pi, win, hot0 + 1, 0, 2, 1, Some(Item::new(310, 1, 0)));
    for k in 27..31 {
        assert_eq!(super::entinv::get(&dir, "npc", 21, k), Some(None), "갑옷 칸 {k} 는 비어 있다");
    }
    assert_eq!(srv.players[pi].inv.main[1].as_ref().map(|i| i.id), Some(310), "못 넣은 투구는 핫바에 그대로");
    crate::container::close_ent(&mut srv, h);
    drop(srv);
}
