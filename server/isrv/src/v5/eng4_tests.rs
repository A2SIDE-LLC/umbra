//! ---- eng4 ---- SBW 포팅이 모드로 못 고치는 엔진 기능 (서버 쪽) 시험.
//! 1. 아이템 하위 종류 (정의 `"subtypes": true`, 정품 zw.k getHasSubtypes · xi.a(zx,int,int,boolean) mergeItemStack)

use super::item::{self as vi, ItemDef, ItemSet};
use crate::proto::Item;
use std::sync::Arc;

const MINE: i16 = 4200;

fn install_mine(subtypes: bool) {
    let json = format!(r#"{{"name":"sea_mine","stack":16,"subtypes":{subtypes}}}"#);
    let d = ItemDef::parse("sbw", json.as_bytes()).unwrap();
    vi::install(Some(Arc::new(ItemSet::new([(MINE as u16, d)]))));
}

#[test]
fn 하위_종류_정의_칸과_정규_바이트() {
    let a = ItemDef::parse("t", br#"{"name":"x"}"#).unwrap();
    assert!(!a.subtypes, "기본은 하위 종류 없음 (예전 그대로)");
    assert_eq!(a.canon(), ItemDef::parse("t", br#"{"name":"x","subtypes":false}"#).unwrap().canon(), "false 면 옛 정규 바이트 그대로");
    let b = ItemDef::parse("t", br#"{"name":"x","subtypes":true}"#).unwrap();
    assert!(b.subtypes);
    assert_ne!(a.canon(), b.canon(), "깃발은 등록 해시에 든다");
    assert!(ItemDef::parse("t", br#"{"name":"x","subtypes":1}"#).is_err());
    // zw.m isDamageable = maxDamage > 0 && !hasSubtypes
    let c = ItemDef::parse("t", br#"{"name":"x","durability":50,"subtypes":true}"#).unwrap();
    assert!(!c.damageable());
    assert!(ItemDef::parse("t", br#"{"name":"x","durability":50}"#).unwrap().damageable());
}

#[test]
fn 하위_종류_info_와_닳기() {
    install_mine(true);
    let i = crate::craft::info(MINE);
    assert!(i.sub && !i.damageable && !i.repairable);
    install_mine(false);
    assert!(!crate::craft::info(MINE).sub);
    vi::install(None);
}

/// 시프트 클릭: 핫바 sea_mine(0) → 주 인벤토리. 하위 종류면 sea_mine(1) 칸에 안 합치고 빈 칸으로 (정품 xi.a mergeItemStack 의
/// `!getHasSubtypes() || getMetadata() == ...` 조건)
#[test]
fn 하위_종류_시프트_옮기기는_손상값_다르면_안_합친다() {
    for sub in [true, false] {
        install_mine(sub);
        let mut s = crate::randtick::tests::overworld(&format!("eng4-sub-{sub}"));
        let _rx = crate::randtick::tests::add_player(&mut s, 5.5, 4.0, 8.5);
        let mut w = crate::container::Window::player();
        s.players[0].inv.main[9] = Some(Item::new(MINE, 1, 1));
        s.players[0].inv.main[0] = Some(Item::new(MINE, 1, 0));
        crate::container::click(&mut s, 0, &mut w, 36, 0, 1);
        let inv = &s.players[0].inv.main;
        if sub {
            assert_eq!(inv[9].as_ref().map(|i| (i.count, i.damage)), Some((1, 1)), "종류 1 은 그대로");
            assert_eq!(inv[10].as_ref().map(|i| (i.count, i.damage)), Some((1, 0)), "종류 0 은 빈 칸으로");
        } else {
            // 하위 종류 아님: 정품도 손상값을 안 보고 합친다 (예전 동작 그대로)
            assert_eq!(inv[9].as_ref().map(|i| i.count), Some(2));
            assert!(inv[10].is_none());
        }
        assert!(inv[0].is_none());
    }
    vi::install(None);
}

// ------------------------------------------------------------------ 3. 불화살 TNT 점화 (정품 ake.a(adm, cj, alz, pk) · pk.Q doBlockCollisions)

fn shoot_at_tnt(tag: &str, fire: bool) -> (crate::server::Server, i32) {
    let mut srv = crate::server::test_server(tag, 2);
    crate::tick::set_block(&mut srv, 0, 4, 2, 46 << 4);
    let a = crate::bow::spawn_test_arrow(&mut srv, (0.5, 4.3, -1.5), (0.0, 0.0, 1.5), fire);
    for _ in 0..6 {
        srv.tick += 1;
        crate::bow::tick(&mut srv);
    }
    (srv, a)
}

#[test]
fn 불화살이_TNT에_닿으면_점화한다() {
    let before = crate::tnt::count();
    let (srv, _a) = shoot_at_tnt("eng4-tnt-fire", true);
    assert_eq!(srv.world.get(0, 4, 2) >> 4, 0, "TNT 블록은 지워짐 (adm.g setBlockToAir)");
    assert_eq!(crate::tnt::count(), before + 1, "불붙은 TNT 하나");
    let p = crate::tnt::list().last().copied().unwrap();
    assert!((p.0 - 0.5).abs() < 0.1 && (p.2 - 2.5).abs() < 0.1, "칸 + 0.5 자리: {p:?}");
}

#[test]
fn 불_안_붙은_화살은_TNT를_건드리지_않는다() {
    let before = crate::tnt::count();
    let (srv, a) = shoot_at_tnt("eng4-tnt-cold", false);
    assert_eq!(srv.world.get(0, 4, 2) >> 4, 46);
    assert_eq!(crate::tnt::count(), before);
    assert!(crate::bow::list().iter().any(|x| x.0 == a && x.1), "화살은 박힘");
}

// ------------------------------------------------------------------ 6. PROJECTILE_HIT 안에서 화살 불 읽기·화살 지우기 · XPOrb Health

const EV_IMPORTS: &str = r#"
  (import "mc_srv_event" "subscribe" (func $sub (param i32 i32 i32) (result i32)))
  (import "mc_srv_event" "get" (func $get (param i32 i32) (result i32)))
  (import "mc_srv_data" "info" (func $info (param i32 i32) (result i32)))
  (import "mc_srv_data" "remove" (func $remove (param i32) (result i32)))
  (import "mc_srv_data" "set_block" (func $set_block (param i32 i32 i32 i32 i32) (result i32)))"#;

/// 사건 모드: PROJECTILE_HIT POST 에서 화살 info 의 불 칸(84)을 읽어 (0,10,0) 에 (불 > 0 이면 돌 1, 아니면 유리 20) ·
/// remove 결과를 (1,10,0) 에 (0 이면 돌, 아니면 유리) 찍는다
fn hit_mod() -> Vec<u8> {
    let body = format!(
        r#"(func (export "mc_server_init") (drop (call $sub (i32.const {k}) (i32.const {post}) (i32.const 0))))
  (func (export "mc_server_event") (param $k i32) (param $ph i32) (result i32) (local $e i32)
    (drop (call $get (i32.const 8192) (i32.const 4096)))
    (local.set $e (i32.trunc_f64_s (f64.load (i32.const 8200))))
    (drop (call $info (local.get $e) (i32.const 1024)))
    (drop (call $set_block (i32.const 0) (i32.const 10) (i32.const 0) (select (i32.const 16) (i32.const 320) (i32.gt_s (i32.load (i32.const 1108)) (i32.const 0))) (i32.const 0)))
    (drop (call $set_block (i32.const 1) (i32.const 10) (i32.const 0) (select (i32.const 16) (i32.const 320) (i32.eqz (call $remove (local.get $e)))) (i32.const 0)))
    (i32.const 0))"#,
        k = super::event::kind::PROJECTILE_HIT,
        post = super::event::POST
    );
    let t = super::testkit::T { id: "hit", imports: EV_IMPORTS, body: &body, ..Default::default() };
    wat::parse_str(super::testkit::wat(&t)).unwrap()
}

#[test]
fn 화살_사건_안에서_불이_보이고_지울_수_있다() {
    let mut srv = crate::server::test_server("eng4-hit", 2);
    let base = crate::scratch().join(format!("eng4-hit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mods = base.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::write(mods.join("hit.wasm"), hit_mod()).unwrap();
    let props = crate::props::Props::default();
    let v = super::srv::open(Some(&mods), &base.join("w"), &mut srv.level.data, &props).expect("v5 열기");
    super::block::install(Some(v.blocks.clone()));
    vi::install(Some(v.items.clone()));
    super::ent::install(Some(v.ents.clone()));
    srv.world.v5_keep = true;
    srv.v5 = Some(v);
    super::event::refresh(&mut srv);
    crate::tick::set_block(&mut srv, 0, 4, 2, 1 << 4);
    let a = crate::bow::spawn_test_arrow(&mut srv, (0.5, 4.3, -1.5), (0.0, 0.0, 1.5), true);
    for _ in 0..6 {
        srv.tick += 1;
        crate::bow::tick(&mut srv);
    }
    assert_eq!(srv.world.get(0, 10, 0) >> 4, 1, "사건 시점에 화살 불이 0 보다 크게 읽힘");
    assert_eq!(srv.world.get(1, 10, 0) >> 4, 1, "사건 안 remove 가 화살을 지움 (0)");
    assert!(!crate::bow::list().iter().any(|x| x.0 == a), "화살은 목록에서 빠짐");
    assert_eq!(srv.world.get(0, 4, 2) >> 4, 1, "돌은 그대로");
    // 사건 밖에서도 지울 수 있다 (예전엔 srv.entities 에만 찾아 -1)
    let b = crate::bow::spawn_test_arrow(&mut srv, (5.5, 8.0, 5.5), (0.0, 0.0, 0.0), false);
    assert_eq!(super::srvdata::remove_ent(&mut srv, b), 0);
    assert_eq!(super::srvdata::remove_ent(&mut srv, b), -1, "두 번째는 없음");
    crate::bow::tick(&mut srv);
    assert!(!crate::bow::list().iter().any(|x| x.0 == b));
    drop(srv);
    super::block::install(None);
    vi::install(None);
    super::ent::install(None);
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn 소환_구슬_Health_칸과_맞기() {
    let mut srv = crate::server::test_server("eng4-orb", 2);
    let mut t = crate::nbt::Compound::new();
    t.set("Pos", crate::nbt::Tag::List(6, vec![crate::nbt::Tag::Double(0.5), crate::nbt::Tag::Double(5.0), crate::nbt::Tag::Double(0.5)]));
    t.set("Value", crate::nbt::Tag::Short(3));
    t.set("Health", crate::nbt::Tag::Short(300));
    let e = crate::xp::load_tag(&mut srv, &t).unwrap();
    assert_eq!(crate::xp::health_of(e), Some(300 & 255), "pp.a(dn): Health & 255");
    // 없으면 dn.e 가 0 → 0 (정품 그대로)
    let mut t2 = t.clone();
    t2.remove("Health");
    let e2 = crate::xp::load_tag(&mut srv, &t2).unwrap();
    assert_eq!(crate::xp::health_of(e2), Some(0));
    // pp.a(ow, float): (int)(d − 피해), 0 이하면 사라짐
    crate::xp::hurt(&srv, e, 40.5);
    assert_eq!(crate::xp::health_of(e), Some(3));
    crate::xp::hurt(&srv, e, 3.0);
    assert_eq!(crate::xp::health_of(e), None, "0 이하 → setDead");
    // 새 구슬은 5
    let n0 = crate::xp::orb_count();
    crate::xp::spawn_orb(&mut srv, 0.5, 5.0, 0.5, 1);
    assert_eq!(crate::xp::orb_count(), n0 + 1);
    let last = crate::xp::orbs_brief().last().unwrap().0;
    assert_eq!(crate::xp::health_of(last), Some(5));
    assert_eq!(super::srvdata::remove_ent(&mut srv, last), 0, "구슬도 remove 로 지움");
    assert_eq!(crate::xp::health_of(last), None);
}
