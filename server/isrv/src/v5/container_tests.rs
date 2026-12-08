//! ---- mods v6 컨테이너 ---- 단위 시험: 예제 `moon_furnace`(진짜 wasm) + WAT 파이프 모드를 test_server 에 올려
//! 정품 호퍼·상자·화로와 섞어 본다 (docs/lanes/mods-v6-container.md §시험).

use super::block;
use super::testkit::{example_wasm, wat, T};
use crate::container::tiles::{self, TKind};
use crate::proto::Item;
use crate::server::{test_server, Server};
use std::path::PathBuf;

const Y: i32 = 4;

fn with_mods(tag: &str, files: &[(&str, Vec<u8>)]) -> (Server, PathBuf) {
    let mut srv = test_server(&format!("v6c-{tag}"), 2);
    let base = crate::scratch().join(format!("v6cont-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mods = base.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    for (n, b) in files {
        std::fs::write(mods.join(n), b).unwrap();
    }
    let props = crate::props::Props::default();
    let w = srv.level.dir.clone();
    let v = super::srv::open(Some(&mods), &w, &mut srv.level.data, &props).expect("v5 열기");
    block::install(Some(v.blocks.clone()));
    super::item::install(Some(v.items.clone()));
    srv.world.v5_keep = true;
    srv.v5 = Some(v);
    (srv, base)
}

fn done(srv: Server, base: PathBuf) {
    drop(srv);
    block::install(None);
    super::item::install(None);
    let _ = std::fs::remove_dir_all(base);
}

fn furnace_num() -> u16 {
    block::with(|s| s.num("moon_furnace:moon_furnace")).unwrap()
}

/// 서버 틱 한 번 중 컨테이너·모드에 필요한 것 (do_tick 의 차례: 모드 틱 → 세계 틱 → 컨테이너 틱)
fn step(srv: &mut Server, n: u32) {
    for _ in 0..n {
        srv.tick += 1;
        srv.world.time += 1;
        super::srv::tick(srv);
        crate::tick::world_tick(srv);
        crate::container::tick(srv);
    }
}

fn put(srv: &mut Server, p: (i32, i32, i32), k: usize, it: Option<Item>) {
    tiles::ensure(srv, p).expect("타일");
    tiles::set(p, k, it);
}

fn slot(p: (i32, i32, i32), k: usize) -> Option<(i16, i8, i16)> {
    tiles::get(p, k).map(|i| (i.id, i.count, i.damage))
}

#[test]
fn 인벤토리가_없으면_정규_바이트가_그대로() {
    let plain = r#"{"name":"box","hardness":1.0,"hooks":["use"],"tile":true}"#;
    let a = block::BlockDef::parse("m", plain.as_bytes()).unwrap();
    assert!(a.inventory.is_none());
    assert!(!a.canon().windows(6).any(|w| w == b"inv-v6"), "v1~v5 정의에는 inv-v6 칸이 안 붙는다");
    let with = r#"{"name":"box","hardness":1.0,"hooks":["use"],"tile":true,"inventory":{"slots":9}}"#;
    let b = block::BlockDef::parse("m", with.as_bytes()).unwrap();
    let (ca, cb) = (a.canon(), b.canon());
    assert!(cb.starts_with(&ca), "앞부분은 v5 정규 바이트 그대로");
    assert_eq!(&cb[ca.len()..ca.len() + 6], b"inv-v6");
    assert!(block::BlockDef::parse("m", br#"{"name":"x","inventory":{"slots":99}}"#).is_err(), "틀린 인벤토리면 모드 로드 실패 쪽");
}

/// 호퍼 셋(위 → 입력, 옆 → 연료, 아래가 결과를 빼서 상자로) + 달빛 화로 — 정품 화로와 같은 연료 규칙, 굽기 100 틱
#[test]
fn 호퍼로_넣고_굽고_빼고_저장_왕복() {
    let (mut srv, base) = with_mods("hopper", &[("moon_furnace.wasm", example_wasm("moon_furnace"))]);
    let f = furnace_num();
    let m = (0, Y + 1, 0);
    // 정품 화로를 옆에 두고 같은 연료·입력을 손으로 넣어 불 시간이 같은지 본다
    let v = (6, Y + 1, 0);
    crate::tick::set_block(&mut srv, m.0, m.1, m.2, f << 4);
    assert!(matches!(tiles::kind(m), Some(TKind::V5(_))), "놓자마자 살아 있는 타일 (틱 훅)");
    crate::tick::set_block(&mut srv, v.0, v.1, v.2, 61 << 4 | 2);
    // 호퍼: 위(아래로 향함 0), 동쪽(서쪽으로 향함 4), 아래(동쪽으로 향함 5 → 상자)
    let (top, side, below, chest) = ((0, Y + 2, 0), (1, Y + 1, 0), (0, Y, 0), (1, Y, 0));
    crate::tick::set_block(&mut srv, top.0, top.1, top.2, 154 << 4);
    crate::tick::set_block(&mut srv, side.0, side.1, side.2, 154 << 4 | 4);
    crate::tick::set_block(&mut srv, below.0, below.1, below.2, 154 << 4 | 5);
    crate::tick::set_block(&mut srv, chest.0, chest.1, chest.2, 54 << 4 | 2);
    // 아래 호퍼도 타일을 올려 둔다 (put() 은 위·옆 호퍼만 올린다 — 진짜 서버에서는 setblock·청크 읽기가 올린다)
    tiles::ensure(&mut srv, below);
    put(&mut srv, top, 0, Some(Item::new(15, 3, 0))); // 철광석 3
    put(&mut srv, side, 0, Some(Item::new(263, 1, 0))); // 석탄 1 (1600 틱)
    // 위 호퍼에 석탄을 섞어도 입력(구울 것) 칸에는 안 들어간다 (정의 규칙 = 정품 isItemValidForSlot)
    put(&mut srv, top, 1, Some(Item::new(263, 1, 0)));
    tiles::ensure(&mut srv, chest);
    tiles::ensure(&mut srv, v);
    tiles::set(v, 0, Some(Item::new(15, 3, 0)));
    tiles::set(v, 1, Some(Item::new(263, 1, 0)));
    step(&mut srv, 1);
    // 첫 틱: 호퍼가 하나씩 넣었다
    assert_eq!(slot(m, 0), Some((15, 1, 0)), "위 호퍼 → 칸 0");
    step(&mut srv, 30);
    assert_eq!(slot(top, 1), Some((263, 1, 0)), "석탄은 입력 칸에 못 들어가 위 호퍼에 남는다");
    let burn_v = tiles::with(|t| t.map.get(&v).map(|x| x.burn)).unwrap();
    let props = tiles::with(|t| t.map.get(&m).map(|x| x.props.clone())).unwrap();
    assert_eq!(props.len(), 4, "진행값 4 개 (정품 화로 getField 순서)");
    assert_eq!(props[1], 1600, "석탄 1600 틱 (정품 alh.b)");
    assert!(props[0] > 0 && props[0] <= 1600);
    // 같은 틱에 불을 붙인 게 아니므로 차이는 호퍼가 늦게 넣은 틱 수 — 줄어드는 속도가 같은지 본다
    step(&mut srv, 10);
    let props2 = tiles::with(|t| t.map.get(&m).map(|x| x.props.clone())).unwrap();
    let burn_v2 = tiles::with(|t| t.map.get(&v).map(|x| x.burn)).unwrap();
    assert_eq!(props[0] - props2[0], burn_v - burn_v2, "불이 줄어드는 속도 = 정품 화로");
    assert_eq!(srv.world.get(m.0, m.1, m.2) & 15, 1, "타는 동안 meta 1 (정품 lit_furnace 자리)");
    // 300 틱 더: 철광석 3 → 철 주괴 3 이 아래 호퍼를 거쳐 상자로
    step(&mut srv, 360);
    let ingots: i32 = (0..27).filter_map(|k| tiles::get(chest, k)).filter(|i| i.id == 265).map(|i| i.count as i32).sum();
    assert_eq!(ingots, 3, "상자에 주괴 3 — 상자 {:?}, 화로 {:?}", (0..3).map(|k| tiles::get(chest, k)).collect::<Vec<_>>(), (0..3).map(|k| slot(m, k)).collect::<Vec<_>>());
    // 정품 화로(200 틱)는 같은 시간에 둘을 넘지 못한다
    let vanilla_out = slot(v, 2).map(|s| s.1).unwrap_or(0);
    assert!(vanilla_out < 3, "정품 화로는 두 배 느리다: {vanilla_out}");
    // 연료 칸은 아래 호퍼가 못 뺀다 (정의 extract: false), 남은 석탄 없음 (하나를 다 씀)
    assert_eq!(slot(m, 1), None, "석탄 하나를 불로 씀");
    // 비교기: 비었으면 0 (calcRedstoneFromInventory) → 하나 넣으면 1 이상
    assert!(crate::redstone_diode::has_override(f));
    assert_eq!(crate::redstone_diode::override_value(&srv, m.0, m.1, m.2), 0);
    put(&mut srv, m, 1, Some(Item::new(263, 32, 0)));
    assert_eq!(crate::redstone_diode::override_value(&srv, m.0, m.1, m.2), (32.0f32 / 64.0 / 3.0 * 14.0) as i32 + 1);
    // 저장 왕복: flush → 청크 gesshoku:te 에 Items 와 모드 바이트 D 가 같이 → 타일 잊고 다시 읽기
    crate::container::before_save(&mut srv);
    let te = super::logic::te(&srv, m.0, m.1, m.2).cloned().expect("gesshoku:te 줄");
    assert_eq!(te.list("Items").len(), 1);
    assert!(matches!(te.get("D"), Some(crate::nbt::Tag::Bytes(b)) if b.len() == 20), "모드 바이트도 같은 줄에 남는다");
    tiles::with(|t| t.map.remove(&m));
    tiles::ensure(&mut srv, m);
    assert_eq!(slot(m, 1), Some((263, 32, 0)), "다시 읽은 내용");
    // 세계 저장소 (mc_store): 구운 개수 3
    let st = srv.v5.as_ref().unwrap().runner.as_ref().unwrap().store_of("moon_furnace").unwrap().get(b"smelted").map(|b| u64::from_le_bytes(b[..8].try_into().unwrap()));
    assert_eq!(st, Some(3));
    // 부수면 내용물을 떨군다 (정품 BlockFurnace.breakBlock) — 한 번만
    let before = srv.entities.len();
    crate::tick::break_block(&mut srv, m.0, m.1, m.2, None, false);
    let dropped: i32 = srv.entities[before..].iter().filter_map(|e| if let crate::entity::Kind::Item { item, .. } = &e.kind { Some(item) } else { None }).filter(|i| i.id == 263).map(|i| i.count as i32).sum();
    assert_eq!(dropped, 32, "석탄 32 를 한 번 떨굼");
    assert!(tiles::kind(m).is_none() && super::logic::te(&srv, m.0, m.1, m.2).is_none());
    done(srv, base);
}

/// 모드끼리 옮기기 약속: 「파이프」 WAT 모드가 정품 상자 → 남의 모드(달빛 화로) 로 호스트 핸들러(mc_container)를 써서 옮긴다
#[test]
fn 다른_모드가_공용_핸들러로_옮긴다() {
    let body = r#"
  (global $done (mut i32) (i32.const 0))
  (data (i32.const 900) "r")
  (data (i32.const 904) "init")
  (func (export "mc_server_init") (drop (call $ss (i32.const 904) (i32.const 4) (i32.const 904) (i32.const 4))))
  (func $r (param $k i32) (param $v i32) (i32.store (i32.add (i32.const 1000) (i32.mul (local.get $k) (i32.const 4))) (local.get $v)))
  (func (export "mc_server_tick")
    (if (global.get $done) (then return))
    (global.set $done (i32.const 1))
    ;; 0: 상자(0,5,6) → 달빛 화로(3,5,6) 위 면, 4 개까지 (철광석)
    (call $r (i32.const 0) (call $tr (i32.const 0) (i32.const 5) (i32.const 6) (i32.const -1) (i32.const 3) (i32.const 5) (i32.const 6) (i32.const 1) (i32.const 4)))
    ;; 1: 석탄을 위 면(입력)으로 → 0 (구울 것 아님)
    (call $r (i32.const 1) (call $ins (i32.const 3) (i32.const 5) (i32.const 6) (i32.const 1) (i32.const 263) (i32.const 3) (i32.const 0) (i32.const 0)))
    ;; 2: 옆 면(연료) 시늉 → 3, 3: 진짜 → 3
    (call $r (i32.const 2) (call $ins (i32.const 3) (i32.const 5) (i32.const 6) (i32.const 4) (i32.const 263) (i32.const 3) (i32.const 0) (i32.const 1)))
    (call $r (i32.const 3) (call $ins (i32.const 3) (i32.const 5) (i32.const 6) (i32.const 4) (i32.const 263) (i32.const 3) (i32.const 0) (i32.const 0)))
    ;; 4: 아래 면에서 빼기 → 결과 칸 비었고 연료 칸은 extract 금지 → 0
    (call $r (i32.const 4) (call $ex (i32.const 3) (i32.const 5) (i32.const 6) (i32.const 0) (i32.const 64) (i32.const 0) (i32.const 2000)))
    ;; 5: 남의 컨테이너 칸 직접 쓰기 → -1
    (call $r (i32.const 5) (call $set (i32.const 3) (i32.const 5) (i32.const 6) (i32.const 0) (i32.const 1) (i32.const 1) (i32.const 0)))
    ;; 6: 상자 칸 수 27
    (call $r (i32.const 6) (call $size (i32.const 0) (i32.const 5) (i32.const 6)))
    ;; 7: 태그 붙은 칼은 transfer 로 상자 → 정품 호퍼 (태그 그대로)
    (call $r (i32.const 7) (call $tr (i32.const 0) (i32.const 5) (i32.const 6) (i32.const -1) (i32.const 0) (i32.const 5) (i32.const 8) (i32.const 1) (i32.const 1)))
    ;; 8: extract 는 태그 있는 것을 건너뛴다 → 상자에 남은 철광석 6
    (call $r (i32.const 8) (call $ex (i32.const 0) (i32.const 5) (i32.const 6) (i32.const -1) (i32.const 64) (i32.const 1) (i32.const 2000)))
    (drop (call $ss (i32.const 900) (i32.const 1) (i32.const 1000) (i32.const 36))))"#;
    let imports = r#"(import "mc_container" "transfer" (func $tr (param i32 i32 i32 i32 i32 i32 i32 i32 i32) (result i32)))
  (import "mc_container" "insert" (func $ins (param i32 i32 i32 i32 i32 i32 i32 i32) (result i32)))
  (import "mc_container" "extract" (func $ex (param i32 i32 i32 i32 i32 i32 i32) (result i32)))
  (import "mc_container" "set" (func $set (param i32 i32 i32 i32 i32 i32 i32) (result i32)))
  (import "mc_container" "size" (func $size (param i32 i32 i32) (result i32)))
  (import "mc_store" "set" (func $ss (param i32 i32 i32 i32) (result i32)))"#;
    let pipe = wat::parse_str(wat(&T { id: "pipe", extra_json: r#","groups":["base","content","server","container","store"]"#, imports, body, ..Default::default() })).unwrap();
    let (mut srv, base) = with_mods("pipe", &[("moon_furnace.wasm", example_wasm("moon_furnace")), ("pipe.wasm", pipe)]);
    let (chest, mf, hop) = ((0, 5, 6), (3, 5, 6), (0, 5, 8));
    crate::tick::set_block(&mut srv, chest.0, chest.1, chest.2, 54 << 4 | 2);
    crate::tick::set_block(&mut srv, mf.0, mf.1, mf.2, furnace_num() << 4);
    crate::tick::set_block(&mut srv, hop.0, hop.1, hop.2, 154 << 4 | 5);
    let mut sword = Item::new(276, 1, 0);
    let mut tag = crate::nbt::Compound::new();
    tag.set("RepairCost", crate::nbt::Tag::Int(3));
    sword.tag = Some(tag);
    put(&mut srv, chest, 0, Some(sword.clone()));
    put(&mut srv, chest, 1, Some(Item::new(15, 10, 0)));
    tiles::ensure(&mut srv, hop);
    super::srv::tick(&mut srv);
    let r = srv.v5.as_ref().unwrap().runner.as_ref().unwrap().store_of("pipe").unwrap().get(b"r").map(|b| b.chunks(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect::<Vec<_>>()).expect("결과");
    assert_eq!(r, vec![4, 0, 3, 3, 0, -1, 27, 1, 6], "옮기기·넣기·시늉·빼기·남의 칸·칸 수·태그");
    assert_eq!(slot(mf, 0), Some((15, 4, 0)), "철광석 4 → 입력");
    assert_eq!(slot(mf, 1), Some((263, 3, 0)), "석탄 3 (시늉은 안 바꿈)");
    assert_eq!(slot(chest, 1), Some((15, 6, 0)), "시늉 extract 는 상자를 안 바꿈");
    assert_eq!(tiles::get(hop, 0), Some(sword), "태그 그대로 정품 호퍼에");
    assert_eq!(srv.v5.as_ref().unwrap().runner.as_ref().unwrap().store_of("pipe").unwrap().get(b"init"), Some(&b"init"[..]), "mc_server_init 에서도 저장소");
    // 다른 모드가 넣은 것도 달빛 화로의 changed 훅이 받는다 (호스트가 칸 바뀜을 모아 컨테이너 틱에 부름) → 굽기 시작
    step(&mut srv, 5);
    let props = tiles::with(|t| t.map.get(&mf).map(|x| x.props.clone())).unwrap();
    assert!(props[0] > 0 && props[2] > 0, "불이 붙고 굽는 중: {props:?}");
    // 세계 저장 → 저장소 파일
    srv.v5.as_mut().unwrap().runner.as_mut().unwrap().save_stores();
    let f = super::store::world_path(&srv.level.dir, "pipe");
    let s = super::store::Store::open(f);
    assert_eq!(s.get(b"init"), Some(&b"init"[..]), "파일로 남음");
    done(srv, base);
}
