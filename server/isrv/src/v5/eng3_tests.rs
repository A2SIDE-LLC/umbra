//! ---- eng3 ---- SBW 포팅이 모드로 못 고치는 엔진 기능 (서버 쪽) 시험.
//! 1. 걸이 전용 모드 엔티티 (정의 `"hanging": true`, 정품 un EntityHanging.a(ow, float)·l(pk) hitByEntity)

use super::ent::{self, hook, EntDef};
use crate::mob::living::{self, Source};
use crate::mob::Extra;
use crate::server::{test_server, Server};
use std::sync::Arc;

fn add_player(srv: &mut Server, x: f64, z: f64, mode: i32) -> usize {
    let (conn, rx) = crate::conn::Conn::test();
    let eid = 500 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
    p.joined = true;
    p.x = x;
    p.y = 4.0;
    p.z = z;
    p.on_ground = true;
    p.mode = mode;
    srv.players.push(p);
    std::mem::forget(rx);
    srv.players.len() - 1
}

fn hanging_mob(srv: &mut Server, json: &str) -> i32 {
    let def = Arc::new(EntDef::parse("t", json.as_bytes()).unwrap());
    let mut m = ent::new_mob(32000, def, 0.5, 4.0, 2.5, 7);
    m.place(0.5, 4.0, 2.5, 0.0, 0.0);
    crate::mob::add(srv, m)
}

fn mob<'a>(srv: &'a Server, eid: i32) -> &'a crate::mob::Mob {
    srv.mobs.list.iter().find(|m| m.eid == eid).expect("몹")
}

fn events(srv: &Server, eid: i32) -> Vec<ent::Ev> {
    match &mob(srv, eid).x {
        Extra::V5(v) => v.events.clone(),
        _ => panic!("v5 아님"),
    }
}

#[test]
fn 걸이_정의_칸과_정규_바이트() {
    let a = EntDef::parse("t", br#"{"name":"x"}"#).unwrap();
    assert!(!a.hanging, "기본은 산 것 (예전 그대로)");
    assert_eq!(a.canon(), EntDef::parse("t", br#"{"name":"x","hanging":false}"#).unwrap().canon(), "false 면 옛 정규 바이트 그대로");
    let h = EntDef::parse("t", br#"{"name":"x","hanging":true}"#).unwrap();
    assert!(h.hanging);
    assert_ne!(a.canon(), h.canon(), "걸이 깃발은 등록 해시에 든다 (양쪽이 같은 JSON)");
    assert!(EntDef::parse("t", br#"{"name":"x","hanging":1}"#).is_err());
    // 받는 원인 (정품 un 에 오는 것만)
    for (s, want) in [
        (Source::Player { eid: 1 }, true),
        (Source::Arrow { shooter: None, player: false, kind: None }, true),
        (Source::Explosion { by: None }, true),
        (Source::Lightning, true),
        (Source::FallingBlock, true),
        (Source::OutOfWorld, true),
        (Source::OnFire, false),
        (Source::Lava, false),
        (Source::InWall, false),
        (Source::Drown, false),
        (Source::Fall, false),
        (Source::Magic { by: 1 }, false),
        (Source::PotionMagic, false),
    ] {
        assert_eq!(ent::hanging_takes(&s), want, "{s:?}");
    }
}

/// 훅 없는 걸이: 정품 그림처럼 한 번에 부서지고(체력·hurtTime 그대로, 죽는 20 틱 없음) drops 를 떨군다. 몸 피해(불·벽 낌)는 안 받는다
#[test]
fn 걸이는_맞으면_바로_부서진다() {
    let mut srv = test_server("eng3-hang1", 2);
    let j = r#"{"name":"frame","hanging":true,"width":0.5,"height":0.5,"health":5,"drops":[{"item":"minecraft:stick"}]}"#;
    let e = hanging_mob(&mut srv, j);
    // 몸 피해: self_damage 갈래 (몹 틱의 불·벽 낌·익사)는 false, 아무 변화 없음
    let mut fx = Vec::new();
    let m = srv.mobs.list.iter_mut().find(|m| m.eid == e).unwrap();
    assert!(!living::attack_from(m, Source::InWall, 1.0, None, true, &mut fx));
    assert!(!living::attack_from(m, Source::OnFire, 1.0, None, true, &mut fx));
    assert!(fx.is_empty() && m.health == 5.0 && m.hurt_time == 0 && !m.removed);
    // 바깥 피해 중 un 에 안 오는 원인 → false
    assert!(!living::hurt_mob(&mut srv, e, 3.0, Source::Lava, None, None));
    assert!(!mob(&srv, e).removed);
    // 화살 → true, 바로 사라짐 (J), 체력·hurtTime 그대로
    let items = srv.entities.len();
    assert!(living::hurt_mob(&mut srv, e, 9.0, Source::Arrow { shooter: None, player: false, kind: None }, None, None));
    let m = mob(&srv, e);
    assert!(m.removed, "J() setDead");
    assert_eq!((m.health, m.hurt_time), (5.0, 0), "체력·hurtTime 은 안 건드린다");
    assert_eq!(srv.entities.len(), items + 1, "onBroken: 정의 drops (doEntityDrops 참)");
    // 이미 부서진 것은 다시 안 받는다 (!I)
    assert!(!living::hurt_mob(&mut srv, e, 1.0, Source::Explosion { by: None }, None, None));
}

/// 플레이어 주먹: wn.f → un.l(pk) hitByEntity → un.a(ow.a(wn), 0) — 피해 0 으로 오고 손 피해 계산은 건너뛴다.
/// 크리에이티브 플레이어가 부수면 안 떨군다 (uq.b·uo.a)
#[test]
fn 걸이를_주먹으로_부순다() {
    let mut srv = test_server("eng3-hang2", 2);
    let j = r#"{"name":"frame","hanging":true,"width":0.5,"height":0.5,"drops":[{"item":"minecraft:stick"}]}"#;
    let e = hanging_mob(&mut srv, j);
    let i = add_player(&mut srv, 0.5, 0.5, 1);
    let ex = srv.players[i].exhaustion;
    let items = srv.entities.len();
    living::player_attack(&mut srv, i, e);
    assert!(mob(&srv, e).removed, "주먹으로 부서짐");
    assert_eq!(srv.entities.len(), items, "크리에이티브는 안 떨굼");
    assert_eq!(srv.players[i].exhaustion, ex, "허기 0.3 도 없음 (hitByEntity 가 참이면 wn.f 가 끝남)");
    // 서바이벌이면 떨굼
    let e2 = hanging_mob(&mut srv, j);
    let k = add_player(&mut srv, 0.5, 1.0, 0);
    living::player_attack(&mut srv, k, e2);
    assert!(mob(&srv, e2).removed);
    assert_eq!(srv.entities.len(), items + 1);
}

/// `hurt` 훅이 있는 걸이: 부수지 않고 사건만 (원인·때린 쪽·피해) — 모드가 se::remove 로 부수거나 무시 (원본 EDDEntity.hurt)
#[test]
fn 걸이_hurt_훅은_모드가_정한다() {
    let mut srv = test_server("eng3-hang3", 2);
    let e = hanging_mob(&mut srv, r#"{"name":"edd","hanging":true,"width":0.25,"height":0.25,"health":1,"hooks":["tick","hurt"]}"#);
    let i = add_player(&mut srv, 0.5, 0.5, 0);
    let pe = srv.players[i].eid;
    living::player_attack(&mut srv, i, e);
    assert!(living::hurt_mob(&mut srv, e, 6.5, Source::Explosion { by: Some(77) }, None, None));
    assert!(!living::hurt_mob(&mut srv, e, 1.0, Source::Fall, None, None), "몸 피해는 사건도 없음");
    let m = mob(&srv, e);
    assert!(!m.removed && m.alive() && m.health == 1.0, "엔진은 안 부순다");
    let ev = events(&srv, e);
    assert_eq!(ev.len(), 2);
    assert_eq!((ev[0].ev, ev[0].src, ev[0].by, ev[0].amount), (hook::HURT, ent::src::PLAYER, pe, 0.0));
    assert_eq!((ev[1].ev, ev[1].src, ev[1].by, ev[1].amount), (hook::HURT, ent::src::EXPLOSION, 77, 6.5));
}

/// 화살이 걸이를 맞히면 true (화살은 사라짐) — 꽂힌 화살 수·불은 산 것(pr)에만
#[test]
fn 화살은_걸이에_안_꽂힌다() {
    let mut srv = test_server("eng3-hang4", 2);
    let e = hanging_mob(&mut srv, r#"{"name":"edd","hanging":true,"width":0.5,"height":0.5,"hooks":["hurt"]}"#);
    let (bx, by, bz) = (0.5, 4.25, 2.5);
    // 화살을 걸이 쪽으로 쏜다 (불붙은 화살)
    let a = crate::bow::spawn_test_arrow(&mut srv, (bx, by, bz - 3.0), (0.0, 0.0, 1.5), true);
    for _ in 0..6 {
        srv.tick += 1;
        crate::bow::tick(&mut srv);
    }
    let m = mob(&srv, e);
    assert_eq!((m.arrows, m.fire), (0, 0), "꽂힌 화살·불 없음");
    assert!(events(&srv, e).iter().any(|v| v.ev == hook::HURT && v.src == ent::src::ARROW), "화살 맞음 사건");
    assert!(!crate::bow::list().iter().any(|x| x.0 == a), "화살은 사라짐");
}

// ------------------------------------------------------------------ 5. 불화살 (set_fire_ticks 가 화살에)

#[test]
fn 화살에_불을_붙이면_맞은_몹이_탄다() {
    let mut srv = test_server("eng3-fire", 2);
    let e = hanging_mob(&mut srv, r#"{"name":"dummy","width":0.6,"height":1.8,"health":20}"#);
    let a = crate::bow::spawn_test_arrow(&mut srv, (0.5, 4.9, -0.5), (0.0, 0.0, 1.5), false);
    assert_eq!(crate::bow::fire_of(a), Some(0));
    assert_eq!(super::srvdata::fire_set(&mut srv, a, 200), 0, "화살도 불 틱을 받는다");
    assert_eq!(crate::bow::fire_of(a), Some(200));
    assert_eq!(super::srvdata::fire_set(&mut srv, 999_999, 200), -1, "없는 것은 -1");
    for _ in 0..6 {
        srv.tick += 1;
        crate::bow::tick(&mut srv);
    }
    let m = mob(&srv, e);
    // 정품 wq.t_: au()(불붙음) && 엔더맨 아님 → 맞은 대상 e(5) = 5초
    assert_eq!(m.fire, 5 * 20, "맞은 몹은 5초 탄다");
}

// ------------------------------------------------------------------ 3. 조합 훅 (craft)

fn with_mods(tag: &str, files: &[(&str, Vec<u8>)]) -> (Server, std::path::PathBuf) {
    let mut srv = test_server(&format!("eng3-{tag}"), 2);
    let base = crate::scratch().join(format!("eng3-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mods = base.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    for (n, b) in files {
        std::fs::write(mods.join(n), b).unwrap();
    }
    let props = super::testkit::roomy_props();
    let v = super::srv::open(Some(&mods), &base.join("w"), &mut srv.level.data, &props).expect("v5 열기");
    super::block::install(Some(v.blocks.clone()));
    super::item::install(Some(v.items.clone()));
    srv.world.v5_keep = true;
    srv.v5 = Some(v);
    (srv, base)
}

fn done(srv: Server, base: std::path::PathBuf) {
    drop(srv);
    super::block::install(None);
    super::item::install(None);
    let _ = std::fs::remove_dir_all(base);
}

/// 원본 SBW SeaMineUpgradeRecipe.assemble 꼴: 재료(기뢰 손상값 d + 철 주괴) → 결과 손상값을 모드가 (d + 2).
/// 훅이 0 이면 조합법 결과 그대로, 음수면 결과 없음. 훅 밖의 craft_slot 은 -1
#[test]
fn 조합_훅이_결과_손상값을_정한다() {
    use super::testkit::{wat, T};
    let imports = r#"(import "mc_srv_item" "craft_slot" (func $cs (param i32 i32) (result i32)))
  (import "mc_srv_item" "craft_nbt" (func $cn (param i32 i32 i32) (result i32)))
  (import "mc_reg" "item_def" (func $idef (param i32 i32) (result i32)))
  (import "mc_reg" "recipe" (func $rec (param i32 i32) (result i32)))"#;
    let def = r#"{"name":"mine","hooks":["craft"]}"#;
    let rec = r#"{"type":"shapeless","ingredients":[{"item":"cr:mine","meta":32767},"minecraft:iron_ingot"],"result":{"item":"cr:mine","meta":7}}"#;
    let (de, re) = (def.replace('"', "\\\""), rec.replace('"', "\\\""));
    // 훅: 손상값 2 인 기뢰면 0 (그대로), 3 이면 -1 (없음), 그 밖은 d + 2 + 1. 칸 1 (태그 있는 철) 의 태그 길이 > 0 · 칸 0 은 0 — 아니면 트랩.
    // 훅 밖(mc_server_init)의 craft_slot 이 -1 이 아니면 트랩 (모드가 내려가 아래 alive 가 깨진다)
    let body = format!(
        r#"(data (i32.const 1000) "{de}")
  (data (i32.const 1400) "{re}")
  (func (export "mc_server_init") (if (i32.ne (call $cs (i32.const 0) (i32.const 3000)) (i32.const -1)) (then unreachable)))
  (func (export "mc_item_hook") (param $ev i32) (param $it i32) (param $eid i32) (param $x i32) (param $y i32) (param $z i32) (param $c i32) (param $d i32) (result i32)
    (local $m i32)
    (if (i32.ne (local.get $ev) (i32.const 5)) (then (return (i32.const 0))))
    (if (i32.ne (local.get $d) (i32.const 7)) (then unreachable))
    (if (i32.le_s (call $cn (i32.const 1) (i32.const 0) (i32.const 0)) (i32.const 0)) (then unreachable))
    (if (i32.ne (call $cn (i32.const 0) (i32.const 0) (i32.const 0)) (i32.const 0)) (then unreachable))
    (if (i32.ne (call $cs (i32.const 0) (i32.const 3000)) (i32.const 0)) (then unreachable))
    (local.set $m (i32.load16_s (i32.const 3004)))
    (if (i32.eq (local.get $m) (i32.const 2)) (then (return (i32.const 0))))
    (if (i32.eq (local.get $m) (i32.const 3)) (then (return (i32.const -1))))
    (i32.add (local.get $m) (i32.const 3)))"#
    );
    let extra = format!("(drop (call $idef (i32.const 1000) (i32.const {}))) (drop (call $rec (i32.const 1400) (i32.const {})))", def.len(), rec.len());
    let w = wat::parse_str(wat(&T { id: "cr", imports, body: &body, common_extra: &extra, ..Default::default() })).unwrap();
    let (mut srv, base) = with_mods("craft", &[("cr.wasm", w)]);
    assert!(srv.v5.as_ref().unwrap().runner.as_ref().unwrap().failed.is_empty());
    let mine = super::item::with(|s| s.num("cr:mine")).unwrap() as i16;
    let i = add_player(&mut srv, 0.5, 0.5, 0);
    let mut tagged = crate::proto::Item::new(265, 1, 0);
    let mut t = crate::nbt::Compound::default();
    t.set("x", crate::nbt::Tag::Int(1));
    tagged.tag = Some(t);
    for (d, want) in [(0i16, Some(2i16)), (5, Some(7)), (2, Some(7)), (3, None)] {
        srv.players[i].inv.craft[0] = Some(crate::proto::Item::new(mine, 1, d));
        srv.players[i].inv.craft[1] = Some(tagged.clone());
        let got = crate::container::test_player_result(&mut srv, i);
        assert_eq!(got.as_ref().map(|g| (g.id, g.damage)), want.map(|w| (mine, w)), "재료 손상값 {d}");
    }
    assert!(srv.v5.as_ref().unwrap().runner.as_ref().unwrap().mods[0].alive(), "트랩 없음 (훅 밖 -1 · 태그 길이)");
    // 정품 조합(훅 없음)은 그대로: 나무 판자 4 = 원목 1
    srv.players[i].inv.craft = Default::default();
    srv.players[i].inv.craft[0] = Some(crate::proto::Item::new(17, 1, 0));
    assert_eq!(crate::container::test_player_result(&mut srv, i).map(|g| (g.id, g.count)), Some((5, 4)));
    // 결과 손상값 계산 규칙
    let o = crate::proto::Item::new(1, 1, 4);
    assert_eq!(crate::v5::srvitem::craft_result(o.clone(), 0).unwrap().damage, 4);
    assert_eq!(crate::v5::srvitem::craft_result(o.clone(), 1).unwrap().damage, 0);
    assert_eq!(crate::v5::srvitem::craft_result(o.clone(), 40000).unwrap().damage, 32767);
    assert!(crate::v5::srvitem::craft_result(o, -5).is_none());
    done(srv, base);
}
