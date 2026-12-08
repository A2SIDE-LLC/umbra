//! v5 4단계 단위 시험 — 예제 `items_basic`(진짜 wasm, 빌드해서 씀)과 WAT 시험 모드를 test_server 에 올려
//! 아이템 표·번호 고정·조합·화로·도구 캐기(정품 공식)·먹기·훅·트랩을 본다.

use super::item::{self as vi, ToolKind};
use super::testkit::{example_wasm, wat, T};
use super::{block, Kind, Reg};
use crate::proto::Item;
use crate::server::{test_server, Server};
use std::path::PathBuf;

const Y: i32 = 4;

fn with_mods(tag: &str, files: &[(&str, Vec<u8>)], level: Option<crate::nbt::Compound>) -> (Server, PathBuf) {
    let mut srv = test_server(&format!("v5i-{tag}"), 2);
    if let Some(l) = level {
        srv.level.data = l;
    }
    let base = crate::scratch().join(format!("v5item-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(base.join("mods"));
    let mods = base.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    for (n, b) in files {
        std::fs::write(mods.join(n), b).unwrap();
    }
    let props = crate::props::Props::default();
    let v = super::srv::open(Some(&mods), &base.join("w"), &mut srv.level.data, &props).expect("v5 열기");
    block::install(Some(v.blocks.clone()));
    vi::install(Some(v.items.clone()));
    srv.world.v5_keep = true;
    srv.v5 = Some(v);
    (srv, base)
}

fn items_srv(tag: &str) -> (Server, PathBuf) {
    with_mods(tag, &[("items_basic.wasm", example_wasm("items_basic"))], None)
}

fn num(name: &str) -> i16 {
    vi::with(|s| s.num(&format!("items_basic:{name}"))).unwrap() as i16
}

fn add_player(srv: &mut Server, mode: i32) -> usize {
    let (conn, rx) = crate::conn::Conn::test();
    std::mem::forget(rx);
    let mut p = crate::player::Player::new(7, "p".into(), 7, conn);
    p.joined = true;
    p.mode = mode;
    p.on_ground = true;
    p.x = 0.5;
    p.y = Y as f64;
    p.z = 0.5;
    srv.players.push(p);
    srv.players.len() - 1
}

fn hold(srv: &mut Server, i: usize, it: Item) {
    let h = srv.players[i].inv.held;
    srv.players[i].inv.main[h] = Some(it);
}

fn done(srv: Server, base: PathBuf) {
    drop(srv);
    block::install(None);
    vi::install(None);
    let _ = std::fs::remove_dir_all(base);
}

/// 1~3단계 모드(아이템 정의·조합법 없음)의 등록 해시는 이 단계 전 공식 그대로 — `item(이름)` 만 쓴 모드도
#[test]
fn 등록_해시는_아이템이_있을_때만_바뀐다() {
    fn old_hash(r: &Reg) -> [u8; 32] {
        use sha2::Digest;
        let mut h = sha2::Sha256::new();
        h.update(b"gesshoku-reg-v1");
        for (k, n) in &r.entries {
            h.update([*k as u8]);
            h.update((n.len() as u16).to_be_bytes());
            h.update(n.as_bytes());
        }
        h.update(b"blocks-v2");
        for d in &r.blocks {
            let c = d.canon();
            h.update((c.len() as u32).to_be_bytes());
            h.update(&c);
        }
        h.finalize().into()
    }
    let mut a = Reg::default();
    a.add("ex", Kind::Block, "ore").unwrap();
    a.add("ex", Kind::Item, "gem").unwrap();
    a.add_def("ex", br#"{"name":"lamp","light":15,"hooks":["use"]}"#).unwrap();
    assert!(!a.has_items_v4());
    assert_eq!(a.hash(), old_hash(&a), "1~3단계 해시 그대로");
    let mut b = a.clone();
    b.add_item_def("ex", br#"{"name":"pick","tool":{"kind":"pickaxe"}}"#).unwrap();
    assert_ne!(b.hash(), old_hash(&b));
    let mut c = a.clone();
    c.add_recipe(br#"{"type":"smelting","input":"stick","result":"ex:gem"}"#).unwrap();
    assert_ne!(c.hash(), a.hash(), "조합법만 있어도 바뀐다");
    let mut d = b.clone();
    let last = d.items.len() - 1;
    d.items[last].durability = 9;
    assert_ne!(d.hash(), b.hash(), "정의 값이 다르면 해시가 다르다");
}

/// 예제가 올라와 번호 4096.. 를 받고, isrv 아이템 표(block::item)가 등록 데이터를 본다. 모드를 빼면 자리표시, 다시 넣으면 같은 번호
#[test]
fn 예제_아이템_표와_번호_고정() {
    let (srv, base) = items_srv("table");
    let (shard, pick, bun) = (num("moon_shard"), num("moon_pickaxe"), num("moon_bun"));
    assert_eq!((shard, pick, bun), (4096, 4097, 4098));
    let r = crate::block::item(pick as i32).unwrap();
    assert_eq!((r.stack, r.max_damage, r.name), (1, 300, "items_basic:moon_pickaxe"));
    assert_eq!(crate::block::item(bun as i32).unwrap().stack, 64);
    assert_eq!(crate::block::item_by_name("items_basic:moon_bun").unwrap().id, 4098);
    assert_eq!(Item::new(pick, 1, 0).max_stack(), 1);
    let level = srv.level.data.clone();
    done(srv, base);
    // 모드 없이 다시 열기 → 번호표 그대로, 아이템은 자리표시 (스택 보존: 표 줄은 남음)
    let (srv, base) = with_mods("table2", &[], Some(level.clone()));
    let d = vi::def(4097).unwrap();
    assert!(d.missing && vi::tool(4097).is_none(), "자리표시는 도구가 아니다");
    assert_eq!(crate::block::item(4097).unwrap().stack, 64);
    let level2 = srv.level.data.clone();
    done(srv, base);
    // 다시 넣으면 같은 번호
    let (srv, base) = with_mods("table3", &[("items_basic.wasm", example_wasm("items_basic"))], Some(level2));
    assert_eq!((num("moon_shard"), num("moon_pickaxe"), num("moon_bun")), (4096, 4097, 4098));
    assert!(!vi::def(4097).unwrap().missing);
    done(srv, base);
}

/// 모드 조합법이 정품 조합 엔진(abt.a findMatchingRecipe)에 붙고, 정품 조합법은 그대로. 화로(abo)도
#[test]
fn 조합과_화로() {
    let (mut srv, base) = items_srv("craft");
    let (shard, pick, bun) = (num("moon_shard"), num("moon_pickaxe"), num("moon_bun"));
    let it = |id: i16| Some(Item::new(id, 1, 0));
    let no_maps = |_: i16| None;
    // 곡괭이 모양 (3×3)
    let g = vec![it(shard), it(shard), it(shard), None, it(280), None, None, it(280), None];
    let (out, k) = crate::craft::find(&crate::craft::Grid { slots: &g, w: 3, h: 3 }, &no_maps).expect("곡괭이 조합");
    assert_eq!((out.id, out.count), (pick, 1));
    assert!(k >= crate::craft::tables().crafting.len(), "모드 조합법 번호는 정품 표 뒤");
    assert!(crate::craft::remaining(Some(k), &crate::craft::Grid { slots: &g, w: 3, h: 3 }).iter().all(|r| r.is_none()));
    // 정품 나무 곡괭이는 그대로 정품 (판자 meta 아무거나 + 막대기)
    let g = vec![Some(Item::new(5, 1, 2)), Some(Item::new(5, 1, 2)), Some(Item::new(5, 1, 2)), None, it(280), None, None, it(280), None];
    assert_eq!(crate::craft::find(&crate::craft::Grid { slots: &g, w: 3, h: 3 }, &no_maps).unwrap().0.id, 270);
    // 모양 없는 조합 (2×2 칸, 순서 상관없음)
    let g = vec![None, it(shard), it(297), None];
    assert_eq!(crate::craft::find(&crate::craft::Grid { slots: &g, w: 2, h: 2 }, &no_maps).unwrap().0.id, bun);
    // 재료가 하나 모자라면 없음
    let g = vec![it(shard), it(shard), None, None, it(280), None, None, it(280), None];
    assert!(crate::craft::find(&crate::craft::Grid { slots: &g, w: 3, h: 3 }, &no_maps).is_none_or(|(o, _)| o.id != pick));
    // 화로: 발광석 가루 → 달 조각 (경험치 0.7), 정품 화로 조합법 그대로
    let s = crate::craft::smelt(&Item::new(348, 1, 0)).expect("화로 조합법");
    assert_eq!((s.out.id, s.xp), (shard, 0.7));
    assert_eq!(crate::craft::smelt(&Item::new(15, 1, 0)).unwrap().out.id, 265, "철광석 → 철 주괴 그대로");
    // 화로 타일 끝까지: 석탄 + 발광석 가루 → 200틱 뒤 달 조각
    let p = (0, Y, 0);
    crate::tick::set_block(&mut srv, 0, Y, 0, 61 << 4);
    crate::container::tiles::with(|t| {
        let mut f = crate::container::tiles::Tile::new(crate::container::tiles::TKind::Furnace);
        f.items[0] = Some(Item::new(348, 2, 0));
        f.items[1] = Some(Item::new(263, 1, 0));
        f.cook_total = 200;
        t.map.insert(p, f);
    });
    for _ in 0..200 {
        crate::furnace::tick(&mut srv, p);
    }
    let out = crate::container::tiles::with(|t| t.map.get(&p).and_then(|f| f.items[2].clone()));
    assert_eq!(out.map(|o| (o.id, o.count)), Some((shard, 1)), "200틱 = 하나 구움");
    crate::container::tiles::with(|t| t.map.clear());
    done(srv, base);
}

/// 도구 캐기: 정품 aag(곡괭이) 공식 — 힘 = 효과 블록이면 재질 힘(7), 캐기 가능 = 등급 2 (철 곡괭이와 같음), 상대 단단함 = 힘/단단함/30·100
#[test]
fn 도구_캐기는_정품_공식() {
    let (mut srv, base) = items_srv("dig");
    let pick = num("moon_pickaxe");
    let i = add_player(&mut srv, 0);
    let held = Item::new(pick, 1, 0);
    for (block, want) in [(1u16, (7.0, true)), (15, (7.0, true)), (56, (7.0, true)), (49, (7.0, false)), (3, (1.0, false)), (5, (1.0, false)), (89, (1.0, false))] {
        assert_eq!(crate::dig::tool(Some(&held), block), want, "블록 {block}");
        // 같은 등급 정품(철 곡괭이 257)과 캐기 가능이 같다
        assert_eq!(crate::dig::tool(Some(&held), block).1, crate::dig::tool(Some(&Item::new(257, 1, 0)), block).1, "블록 {block}");
    }
    hold(&mut srv, i, held.clone());
    let f = crate::dig::relative_hardness(&srv, i, 1 << 4);
    assert_eq!(f, 7.0 / 1.5 / 30.0, "돌: 7 / 1.5 / 30");
    let f = crate::dig::relative_hardness(&srv, i, 49 << 4);
    assert_eq!(f, 7.0 / 50.0 / 100.0, "흑요석: 등급 2 는 못 캠 → /100");
    // 철광석 부수기 → 떨굼 (등급 2), 닳기 1 (za.a onBlockDestroyed)
    crate::tick::set_block(&mut srv, 2, Y, 2, 15 << 4);
    let before = srv.entities.len();
    crate::tick::break_block(&mut srv, 2, Y, 2, Some(i), true);
    let drops: Vec<i16> = srv.entities[before..].iter().filter_map(|e| if let crate::entity::Kind::Item { item, .. } = &e.kind { Some(item.id) } else { None }).collect();
    assert_eq!(drops, vec![15], "철광석 블록 떨굼");
    assert_eq!(srv.players[i].inv.held_item().unwrap().damage, 1);
    assert_eq!(crate::dig::tool_wear(pick, 1), Some(1));
    assert_eq!(crate::dig::tool_wear(pick, 31), None, "단단함 0 은 안 닳음");
    // 공격력 1 + 곡괭이 2 + 재질 2
    assert_eq!(crate::items::attack_damage(Some(&held)), 5.0);
    // v5 블록 캐기도 v5 도구를 안다 (block::strength → item_tool → v5::item::block_tool)
    let ore = block::BlockDef::parse("ex", br#"{"name":"ore","hardness":3,"tool":"pickaxe","harvest_level":2}"#).unwrap();
    assert_eq!(block::strength(&ore, Some(pick as i32)), (7.0, true));
    let pd = vi::tool(pick as i32).unwrap();
    assert_eq!((pd.kind, pd.level), (ToolKind::Pickaxe, 2));
    done(srv, base);
}

/// 먹기: 정품 zs — 배고프면 32틱 먹기 시작(wn.j canEat), 끝나면 회복 5·포만감 +5×0.6×2 (zr.a), 하나 줄어듦
#[test]
fn 음식_먹기() {
    let (mut srv, base) = items_srv("eat");
    let bun = num("moon_bun");
    let i = add_player(&mut srv, 0);
    hold(&mut srv, i, Item::new(bun, 3, 0));
    srv.players[i].food = 20;
    crate::items::use_item(&mut srv, i);
    assert!(srv.players[i].using.is_none(), "배부르면 못 먹음 (always 거짓)");
    srv.players[i].food = 10;
    srv.players[i].saturation = 2.0;
    crate::items::use_item(&mut srv, i);
    assert!(srv.players[i].using.is_some(), "먹기 시작");
    crate::items::finish_eating(&mut srv, i);
    assert_eq!(srv.players[i].food, 15);
    assert_eq!(srv.players[i].saturation, (2.0f32 + 5.0 * 0.6 * 2.0).min(15.0));
    assert_eq!(srv.players[i].inv.held_item().unwrap().count, 2);
    done(srv, base);
}

/// 예제 훅: 조약돌에 우클릭 → 석재 벽돌 + 1 닳음, 다른 블록은 정품 갈래로. 때리기·허공 우클릭 훅은 서버를 멈추지 않음
#[test]
fn 예제_훅() {
    let (mut srv, base) = items_srv("hook");
    let pick = num("moon_pickaxe");
    let i = add_player(&mut srv, 0);
    hold(&mut srv, i, Item::new(pick, 1, 0));
    crate::tick::set_block(&mut srv, 1, Y, 1, 4 << 4);
    let held = srv.players[i].inv.held_item().cloned().unwrap();
    assert!(crate::items::use_on_block(&mut srv, i, &held, 1, Y, 1, 1), "조약돌은 훅이 처리");
    assert_eq!(srv.world.get(1, Y, 1) >> 4, 98, "석재 벽돌로");
    assert_eq!(srv.players[i].inv.held_item().unwrap().damage, 1, "damage_held 1");
    let held = srv.players[i].inv.held_item().cloned().unwrap();
    assert!(!crate::items::use_on_block(&mut srv, i, &held, 0, 3, 0, 1), "흙은 0 → 정품 갈래 (zw.a onItemUse = false)");
    // 창작은 안 닳음
    srv.players[i].mode = 1;
    crate::tick::set_block(&mut srv, 1, Y, 2, 4 << 4);
    assert!(crate::items::use_on_block(&mut srv, i, &held, 1, Y, 2, 1));
    assert_eq!(srv.players[i].inv.held_item().unwrap().damage, 1);
    srv.players[i].mode = 0;
    crate::items::use_item(&mut srv, i);
    let me = srv.players[i].eid;
    crate::v5::srvitem::on_hit_entity(&mut srv, i, me);
    assert!(srv.v5.as_ref().unwrap().runner.as_ref().unwrap().mods[0].alive());
    done(srv, base);
}

/// WAT 시험 모드: hit_entity 훅이 mc_srv_item.give 로 맞은 eid 만큼 아이템을 주고, use 훅은 1 (정품 먹기 막음), 트랩 훅은 그 모드만 내림,
/// 훅 밖(mc_server_init)에서 mc_srv_item 은 -1
#[test]
fn 훅_전달과_트랩() {
    let imports = r#"(import "mc_srv_item" "give" (func $give (param i32 i32 i32 i32) (result i32)))
  (import "mc_srv_item" "num" (func $num (param i32 i32) (result i32)))
  (import "mc_srv_item" "held" (func $held (param i32 i32) (result i32)))
  (import "mc_reg" "item_def" (func $idef (param i32 i32) (result i32)))"#;
    let def = r#"{"name":"wand","food":{"heal":2,"always":true},"hooks":["use","hit_entity"]}"#;
    let esc = def.replace('"', "\\\"");
    let body = format!(
        r#"(data (i32.const 1000) "{esc}")
  (data (i32.const 1200) "wand")
  (func (export "mc_server_init") (if (i32.ne (call $held (i32.const 7) (i32.const 1300)) (i32.const -1)) (then unreachable)))
  (func (export "mc_item_hook") (param $ev i32) (param $it i32) (param $eid i32) (param $x i32) (param $y i32) (param $z i32) (param $c i32) (param $d i32) (result i32)
    (if (i32.ne (local.get $it) (i32.const 0)) (then unreachable))
    (if (i32.eq (local.get $ev) (i32.const 2))
      (then (drop (call $give (local.get $eid) (call $num (i32.const 1200) (i32.const 4)) (local.get $c) (i32.const 0)))))
    (if (i32.ne (call $held (local.get $eid) (i32.const 1300)) (i32.const 0)) (then unreachable))
    (i32.eq (local.get $ev) (i32.const 1)))"#
    );
    let w = wat::parse_str(wat(&T { id: "hk", imports, body: &body, common_extra: &format!("(drop (call $idef (i32.const 1000) (i32.const {})))", def.len()), ..Default::default() })).unwrap();
    let trap_def = r#"{"name":"bad","hooks":["use"]}"#;
    let tesc = trap_def.replace('"', "\\\"");
    let tbody = format!(r#"(data (i32.const 1000) "{tesc}") (func (export "mc_item_hook") (param i32 i32 i32 i32 i32 i32 i32 i32) (result i32) unreachable)"#);
    let tw = wat::parse_str(wat(&T { id: "tr", imports: r#"(import "mc_reg" "item_def" (func $idef (param i32 i32) (result i32)))"#, body: &tbody, common_extra: &format!("(drop (call $idef (i32.const 1000) (i32.const {})))", trap_def.len()), ..Default::default() })).unwrap();
    let (mut srv, base) = with_mods("wat", &[("hk.wasm", w), ("tr.wasm", tw)], None);
    let r = srv.v5.as_ref().unwrap().runner.as_ref().unwrap();
    assert_eq!(r.mods.len(), 2, "{:?}", r.failed);
    let wand = vi::with(|s| s.num("hk:wand")).unwrap() as i16;
    let bad = vi::with(|s| s.num("tr:bad")).unwrap() as i16;
    let i = add_player(&mut srv, 0);
    hold(&mut srv, i, Item::new(wand, 1, 0));
    // use 훅 1 → 정품 먹기(늘 먹음) 안 함
    crate::items::use_item(&mut srv, i);
    assert!(srv.players[i].using.is_none(), "훅이 처리하면 먹기 시작 안 함");
    // hit_entity: c = 맞은 eid (3) 만큼 지팡이를 준다
    crate::v5::srvitem::on_hit_entity(&mut srv, i, 3);
    let n: i32 = srv.players[i].inv.main.iter().flatten().filter(|s| s.id == wand).map(|s| s.count as i32).sum();
    assert_eq!(n, 1 + 3);
    // 트랩 훅 → 그 모드만 내림, 서버·다른 모드 그대로
    hold(&mut srv, i, Item::new(bad, 1, 0));
    crate::items::use_item(&mut srv, i);
    let r = srv.v5.as_ref().unwrap().runner.as_ref().unwrap();
    let dead: Vec<&str> = r.mods.iter().filter(|m| !m.alive()).map(|m| m.manifest.id.as_str()).collect();
    assert_eq!(dead, vec!["tr"]);
    // 내린 모드의 아이템은 그대로 (훅만 안 돈다)
    crate::items::use_item(&mut srv, i);
    assert_eq!(crate::block::item(bad as i32).unwrap().stack, 64);
    done(srv, base);
}
