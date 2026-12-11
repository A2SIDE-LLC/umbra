//! ---- engfix ---- SBW 포팅 세션이 모은 엔진 대기(서버 쪽) 시험:
//! 모드 블록 폭발 저항(정품 afh.a(pk) getExplosionResistance = blockResistance / 5)·피스톤 반응(afh.k getMobilityFlag)·
//! 폭발 주인(adi.c getExplosivePlacedBy — TNT = vj.j 점화자, 크리퍼 = 살아 있는 자신)·정품 몹 setAttackTarget·새 srvdata 함수.

use super::block::{self, BlockDef, BlockSet, Push};
use super::event::{kind, PRE};
use super::testkit::{wat, T};
use crate::mob::{Kind, Mob};
use crate::server::{test_server, Server};
use std::path::PathBuf;
use std::sync::Arc;

fn set(defs: &[(u16, &str)]) -> Arc<BlockSet> {
    Arc::new(BlockSet::new(defs.iter().map(|(n, j)| (*n, BlockDef::parse("t", j.as_bytes()).unwrap())).collect::<Vec<_>>()))
}

fn step(srv: &mut Server, n: u32) {
    for _ in 0..n {
        srv.tick += 1;
        srv.world.time += 1;
        crate::tick::world_tick(srv);
    }
}

fn add_player(srv: &mut Server, name: &str) -> usize {
    let (conn, _rx) = crate::conn::Conn::test();
    let eid = 500 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, name.to_string(), eid as u128, conn);
    p.joined = true;
    p.x = 0.5;
    p.y = 4.0;
    p.z = 0.5;
    p.on_ground = true;
    srv.players.push(p);
    std::mem::forget(_rx);
    srv.players.len() - 1
}

/// 1. 번호 256 이상 모드 블록은 정의 `resistance` / 5 로 광선을 막는다 (예전: RESIST[id & 255] = 엉뚱한 정품 줄).
/// 원본 sandbag strength(10, 20) → 1.8 값 100 → 폭발 저항 20: 힘 4 TNT 의 광선(최대 5.2)은 첫 칸에서 꺼진다
#[test]
fn 모드_블록_저항이_폭발_광선을_막는다() {
    block::install(Some(set(&[(600, r#"{"name":"sandbag","hardness":10,"resistance":100}"#), (601, r#"{"name":"paper","hardness":0,"resistance":0}"#)])));
    assert_eq!(crate::mob::resist::explosion_resist(600), 20.0);
    assert_eq!(crate::mob::resist::explosion_resist(601), 0.0);
    assert_eq!(crate::mob::resist::explosion_resist(1), 6.0, "정품 돌은 표 그대로");
    // 600 & 255 = 88 (영혼 모래 0.5) — 예전 값과 다르다는 대조
    assert_ne!(crate::mob::resist::RESIST[600 & 255], 20.0);
    for (n, shielded) in [(600u16, true), (601, false)] {
        let mut srv = test_server(&format!("engfix-res{n}"), 2);
        let (cx, cy, cz) = (0, 10, 0);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if (dx, dy, dz) != (0, 0, 0) {
                        crate::tick::set_block(&mut srv, cx + dx, cy + dy, cz + dz, n << 4);
                    }
                }
            }
        }
        let mut rng = crate::mob::rand::JRand::new(1234);
        let got = crate::mob::explode::affected(&srv.world, &mut rng, cx as f64 + 0.5, cy as f64 + 0.5, cz as f64 + 0.5, 4.0);
        let outside = got.iter().filter(|p| (p.0 - cx).abs() > 1 || (p.1 - cy).abs() > 1 || (p.2 - cz).abs() > 1).count();
        let shell = got.iter().filter(|p| **p != (cx, cy, cz) && (p.0 - cx).abs() <= 1 && (p.1 - cy).abs() <= 1 && (p.2 - cz).abs() <= 1).count();
        if shielded {
            assert_eq!((shell, outside), (0, 0), "저항 20 껍질: 껍질도 바깥도 안 부서짐 ({got:?})");
        } else {
            assert_eq!(shell, 26, "저항 0 껍질은 다 부서짐");
            assert!(outside > 0, "바깥까지 광선이 감");
        }
    }
    block::install(None);
}

/// 2. 피스톤 반응: push = block 은 안 밀림(피스톤도 안 펴짐), normal 은 밀림, destroy 는 부서짐. 기본은 normal
#[test]
fn 모드_블록_피스톤_반응() {
    let d = BlockDef::parse("t", br#"{"name":"x"}"#).unwrap();
    assert_eq!(d.push, Push::Normal, "기본 normal (정품 Material 기본)");
    assert_eq!(d.canon(), BlockDef::parse("t", br#"{"name":"x","push":"normal"}"#).unwrap().canon(), "normal 은 정규 바이트 그대로");
    assert_ne!(d.canon(), BlockDef::parse("t", br#"{"name":"x","push":"block"}"#).unwrap().canon());
    assert!(BlockDef::parse("t", br#"{"name":"x","push":"wobble"}"#).is_err());
    // 521 & 255 = 9 (물 → 부서짐) 였던 용치 자리
    block::install(Some(set(&[(521, r#"{"name":"teeth","push":"block"}"#), (522, r#"{"name":"crate"}"#), (523, r#"{"name":"glass","push":"destroy","hardness":0.3}"#)])));
    for (n, want) in [(521u16, "block"), (522, "normal"), (523, "destroy")] {
        let mut srv = test_server(&format!("engfix-push{n}"), 2);
        let y = 10;
        crate::tick::set_block(&mut srv, 0, y, 0, (33 << 4) | 5); // 피스톤, 동쪽(5)
        crate::tick::set_block(&mut srv, 1, y, 0, n << 4);
        crate::tick::set_block(&mut srv, -1, y, 0, 152 << 4); // 레드스톤 블록
        step(&mut srv, 6);
        let at = |srv: &Server, x: i32| srv.world.get(x, y, 0) >> 4;
        match want {
            "block" => {
                assert_eq!((at(&srv, 1), at(&srv, 2)), (n, 0), "안 밀림");
                assert_eq!(srv.world.get(0, y, 0) & 8, 0, "피스톤도 안 펴짐");
            }
            "normal" => assert_eq!((at(&srv, 1), at(&srv, 2)), (34, n), "한 칸 밀림 (머리 34)"),
            _ => assert_eq!((at(&srv, 1), at(&srv, 2)), (34, 0), "부서짐"),
        }
    }
    block::install(None);
}

// ------------------------------------------------------------------ 3. 폭발 주인

fn with_mods(tag: &str, files: &[(&str, Vec<u8>)]) -> (Server, PathBuf) {
    let mut srv = test_server(&format!("engfix-{tag}"), 2);
    let base = crate::scratch().join(format!("engfix-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mods = base.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    for (n, b) in files {
        std::fs::write(mods.join(n), b).unwrap();
    }
    let props = crate::props::Props::default();
    let v = super::srv::open(Some(&mods), &base.join("w"), &mut srv.level.data, &props).expect("v5 열기");
    block::install(Some(v.blocks.clone()));
    srv.world.v5_keep = true;
    srv.v5 = Some(v);
    super::event::refresh(&mut srv);
    (srv, base)
}

fn done(srv: Server, base: PathBuf) {
    drop(srv);
    block::install(None);
    let _ = std::fs::remove_dir_all(base);
}

/// EXPLOSION PRE 에서 0 번 eid 가 **지금 살아 있는** 엔티티(mc_srv_data.info 가 0)면 막는다 → 블록이 그대로면 「0 번 = 산 주인」
fn owner_mod() -> Vec<u8> {
    let imports = r#"
  (import "mc_srv_event" "subscribe" (func $sub (param i32 i32 i32) (result i32)))
  (import "mc_srv_event" "get" (func $get (param i32 i32) (result i32)))
  (import "mc_srv_data" "info" (func $info (param i32 i32) (result i32)))"#;
    let body = format!(
        r#"(func (export "mc_server_init") (drop (call $sub (i32.const {k}) (i32.const {PRE}) (i32.const 0))))
  (func (export "mc_server_event") (param $k i32) (param $ph i32) (result i32)
    (drop (call $get (i32.const 8192) (i32.const 4096)))
    (i32.eqz (call $info (i32.trunc_f64_s (f64.load (i32.const 8200))) (i32.const 16384))))"#,
        k = kind::EXPLOSION
    );
    let t = T { id: "owner", imports, body: &body, ..Default::default() };
    wat::parse_str(wat(&t)).unwrap()
}

#[test]
fn 폭발_주인은_점화자와_살아_있는_크리퍼() {
    // (a) 부싯돌로 켠 TNT: 0 번 = 플레이어 → 모드가 막음 → 땅 그대로
    let (mut srv, base) = with_mods("own-tnt", &[("a.wasm", owner_mod())]);
    let i = add_player(&mut srv, "p");
    let peid = srv.players[i].eid;
    srv.players[i].mode = 0;
    let h = srv.players[i].inv.held;
    srv.players[i].inv.main[h] = Some(crate::proto::Item::new(259, 1, 0));
    crate::tick::set_block(&mut srv, 5, 4, 5, 46 << 4);
    assert!(crate::tnt::activate(&mut srv, i, 5, 4, 5), "부싯돌로 TNT 켬 (ake.a onBlockActivated)");
    assert_eq!(srv.world.get(5, 4, 5) >> 4, 0, "블록은 지워짐");
    assert_eq!(crate::tnt::placers().iter().map(|p| p.1).collect::<Vec<_>>(), vec![Some(peid)], "점화자 = 플레이어");
    assert_eq!(srv.players[i].inv.main[h].as_ref().map(|it| it.damage), Some(1), "부싯돌 내구 1");
    for _ in 0..81 {
        crate::tnt::tick(&mut srv);
    }
    assert!(crate::tnt::placers().is_empty(), "터짐");
    assert_eq!(srv.world.get(5, 3, 5) >> 4, 2, "0 번 = 산 플레이어 → 막힘 → 잔디 그대로");
    // 대조: 레드스톤으로 켠 TNT 는 주인 없음(−1) → 안 막힘 → 땅이 패임
    crate::tick::set_block(&mut srv, 9, 4, 9, 46 << 4);
    assert!(crate::tnt::ignite(&mut srv, 9, 4, 9));
    for _ in 0..81 {
        crate::tnt::tick(&mut srv);
    }
    assert_eq!(srv.world.get(9, 3, 9) >> 4, 0, "주인 없는 TNT 는 안 막힘");
    done(srv, base);

    // (b) 크리퍼: 틱이 removed 를 세운 뒤 Fx::Explode — 폭발 동안은 살아 있다 → 막힘, 끝나면 다시 지워짐
    let (mut srv, base) = with_mods("own-creeper", &[("a.wasm", owner_mod())]);
    let cr = crate::mob::add(&mut srv, Mob::new(Kind::Creeper, 5.5, 4.0, 5.5, 3));
    srv.mobs.list.iter_mut().find(|m| m.eid == cr).unwrap().removed = true;
    crate::mob::living::apply(&mut srv, vec![crate::mob::Fx::Explode { by: cr, x: 5.5, y: 4.0, z: 5.5, power: 3.0, grief: true }]);
    assert_eq!(srv.world.get(5, 3, 5) >> 4, 2, "0 번 = 살아 있는 크리퍼 → 막힘");
    assert!(srv.mobs.list.iter().find(|m| m.eid == cr).unwrap().removed, "폭발 뒤엔 다시 지워짐 (xs setDead)");
    done(srv, base);
}

/// 연쇄: 플레이어가 켠 TNT 가 옆 TNT 블록을 터뜨리면 새 TNT 의 점화자도 그 플레이어 (ake.a(adm,cj,adi) → new vj(…, adi.c())).
/// 크리퍼 폭발도 TNT 를 잇는다 (예전엔 TNT 폭발만)
#[test]
fn 연쇄_tnt_는_주인을_물려받는다() {
    let mut srv = test_server("engfix-chain", 2);
    let i = add_player(&mut srv, "p");
    let peid = srv.players[i].eid;
    let h = srv.players[i].inv.held;
    srv.players[i].inv.main[h] = Some(crate::proto::Item::new(259, 1, 0));
    crate::tick::set_block(&mut srv, 5, 4, 5, 46 << 4);
    crate::tick::set_block(&mut srv, 6, 4, 5, 46 << 4);
    assert!(crate::tnt::activate(&mut srv, i, 5, 4, 5));
    for _ in 0..80 {
        crate::tnt::tick(&mut srv);
    }
    let p = crate::tnt::placers();
    assert_eq!(srv.world.get(6, 4, 5) >> 4, 0, "옆 TNT 블록이 불붙은 TNT 로");
    assert_eq!(p.len(), 1, "{p:?}");
    assert_eq!(p[0].1, Some(peid), "점화자 물려받음");

    let mut srv = test_server("engfix-chain2", 2);
    crate::tick::set_block(&mut srv, 6, 4, 5, 46 << 4);
    let cr = crate::mob::add(&mut srv, Mob::new(Kind::Creeper, 5.5, 4.0, 5.5, 3));
    srv.mobs.list.iter_mut().find(|m| m.eid == cr).unwrap().removed = true;
    crate::mob::living::apply(&mut srv, vec![crate::mob::Fx::Explode { by: cr, x: 5.5, y: 4.0, z: 5.5, power: 3.0, grief: true }]);
    // (TNT 목록은 스레드마다라 위 판의 TNT 가 남아 있다 — 새로 생긴 것만)
    let after = crate::tnt::placers();
    assert_eq!(after.len(), p.len() + 1, "크리퍼 폭발이 TNT 블록을 불붙은 TNT 로 잇는다 (예전엔 TNT 폭발만)");
    assert_eq!(after.last().unwrap().1, Some(cr), "점화자 = 크리퍼");
}

// ------------------------------------------------------------------ 4. 정품 몹 대상

#[test]
fn 정품_좀비_대상_바꾸기() {
    let mut srv = test_server("engfix-target", 2);
    let z = crate::mob::add(&mut srv, Mob::new(Kind::Zombie, 2.5, 4.0, 2.5, 1));
    let s = crate::mob::add(&mut srv, Mob::new(Kind::Skeleton, 6.5, 4.0, 2.5, 2));
    assert_eq!(super::srvent::set_target_of(&mut srv, "m", z, s), 0, "정품 좀비 → 스켈레톤");
    assert_eq!(super::srvent::set_target_of(&mut srv, "m", s, z), 0, "정품 스켈레톤 → 좀비");
    let tgt = |srv: &Server, e: i32| srv.mobs.list.iter().find(|m| m.eid == e).unwrap().attack_target;
    assert_eq!((tgt(&srv, z), tgt(&srv, s)), (Some(s), Some(z)));
    assert_eq!(super::srvent::set_target_of(&mut srv, "m", z, -1), 0, "비우기");
    assert_eq!(tgt(&srv, z), None);
    assert_eq!(super::srvent::set_target_of(&mut srv, "m", z, 999_999), -1, "없는 대상");
    assert_eq!(super::srvent::set_target_of(&mut srv, "m", z, z), -1, "자기 자신");
    assert_eq!(super::srvent::set_target_of(&mut srv, "m", 12345, s), -1, "없는 몹");
}

// ------------------------------------------------------------------ 5. 새 srvdata 함수

#[test]
fn 산_것_상태_함수() {
    use super::srvdata as sd;
    let mut srv = test_server("engfix-sd", 2);
    let i = add_player(&mut srv, "p");
    let pe = srv.players[i].eid;
    let z = crate::mob::add(&mut srv, Mob::new(Kind::Zombie, 2.5, 4.0, 2.5, 1));
    // 무적 시간
    srv.players[i].hurt_time = 20;
    srv.mobs.list.iter_mut().find(|m| m.eid == z).unwrap().hurt_resist = 20;
    assert_eq!((sd::hurt_resist_reset(&mut srv, pe), sd::hurt_resist_reset(&mut srv, z), sd::hurt_resist_reset(&mut srv, 99_999)), (0, 0, -1));
    assert_eq!((srv.players[i].hurt_time, srv.mobs.list.iter().find(|m| m.eid == z).unwrap().hurt_resist), (0, 0));
    // 무적이 지워졌으니 바로 다음 피해가 들어간다
    let hp = srv.players[i].health;
    assert!(crate::tick::hurt_ex(&mut srv, i, 2.0, r#"{"translate":"death.attack.generic"}"#, false).is_some());
    assert!(srv.players[i].health < hp);
    // 불 (플레이어도)
    assert_eq!(sd::fire_set(&mut srv, pe, 40), 0);
    assert_eq!(srv.players[i].fire, 40);
    assert_eq!(sd::fire_set(&mut srv, z, 2), 0);
    assert_eq!(srv.mobs.list.iter().find(|m| m.eid == z).unwrap().fire, 2);
    assert_eq!(sd::fire_set(&mut srv, pe, 1 << 20), 0);
    assert_eq!(srv.players[i].fire, i16::MAX as i32, "정품 short 로 자름");
    // 낙하 거리
    srv.players[i].fall = 9.0;
    assert_eq!(sd::fall_set(&mut srv, pe, 0.0), 0);
    assert_eq!(srv.players[i].fall, 0.0);
    assert_eq!(sd::fall_set(&mut srv, z, 3.5), 0);
    assert_eq!(srv.mobs.list.iter().find(|m| m.eid == z).unwrap().b.fall_distance, 3.5);
    assert_eq!(sd::fall_set(&mut srv, pe, f32::NAN), -1);
    // 흡수 (플레이어만)
    assert_eq!(sd::absorb_get(&srv, pe), 0.0);
    assert_eq!(sd::absorb_set(&mut srv, pe, 3.6), 0);
    assert_eq!(sd::absorb_get(&srv, pe), 3.6);
    assert_eq!(sd::absorb_set(&mut srv, pe, -5.0), 0);
    assert_eq!(sd::absorb_get(&srv, pe), 0.0, "음수 = 0 (정품 setAbsorptionAmount)");
    assert_eq!((sd::absorb_get(&srv, z), sd::absorb_set(&mut srv, z, 1.0)), (-1.0, -1), "몹은 아님");
    // 날씨
    assert_eq!(sd::weather_get(&srv), (0.0, 0.0));
    crate::weather::ensure(&mut srv);
    srv.dims.here.weather.rain = 1.0;
    srv.dims.here.weather.prev_rain = 1.0;
    srv.dims.here.weather.thunder = 1.0;
    srv.dims.here.weather.prev_thunder = 1.0;
    assert_eq!(sd::weather_get(&srv), (1.0, 1.0));
    // set_motion: 떨어진 아이템도 (예전 -1)
    crate::entity::spawn_item_motion(&mut srv, 3.5, 6.0, 3.5, crate::proto::Item::new(1, 1, 0), 0.0, 0.0, 0.0);
    let it = srv.entities.last().unwrap().eid;
    assert_eq!(sd::motion_set(&mut srv, it, 0.3, 0.2, -0.1), 0);
    let e = srv.entities.iter().find(|e| e.eid == it).unwrap();
    assert_eq!((e.vx, e.vy, e.vz), (0.3, 0.2, -0.1));
    assert_eq!(sd::fire_set(&mut srv, it, 5), 0, "아이템 불");
    assert_eq!(sd::motion_set(&mut srv, 99_999, 0.0, 0.0, 0.0), -1);
}

/// 새 import 이름이 링크·import 검사를 지나고, 훅 안에서 불러도 트랩이 없다
#[test]
fn 새_import_가_링크된다() {
    let imports = r#"
  (import "mc_srv_data" "hurt_resist_reset" (func $a (param i32) (result i32)))
  (import "mc_srv_data" "fire_set" (func $b (param i32 i32) (result i32)))
  (import "mc_srv_data" "fall_set" (func $c (param i32 f32) (result i32)))
  (import "mc_srv_data" "absorb_get" (func $d (param i32) (result f32)))
  (import "mc_srv_data" "absorb_set" (func $e (param i32 f32) (result i32)))
  (import "mc_srv_data" "weather_get" (func $f (param i32) (result i32)))"#;
    let tick = r#"(drop (call $a (i32.const 1))) (drop (call $b (i32.const 1) (i32.const 1))) (drop (call $c (i32.const 1) (f32.const 0)))
    (drop (call $d (i32.const 1))) (drop (call $e (i32.const 1) (f32.const 1))) (drop (call $f (i32.const 16384)))"#;
    let t = T { id: "newfns", imports, server_tick: Some(tick), ..Default::default() };
    let w = wat::parse_str(wat(&t)).unwrap();
    let (mut srv, base) = with_mods("link", &[("a.wasm", w)]);
    step(&mut srv, 3);
    let alive = srv.v5.as_ref().unwrap().runner.as_ref().unwrap().mods.iter().any(|m| m.manifest.id == "newfns" && m.alive());
    assert!(alive, "새 함수 모드가 살아 있음");
    done(srv, base);
}

// ------------------------------------------------------------------ 6. 모드 블록 불 성질

/// `fire_spread`·`flammability` 가 정품 agv 표 자리에 들어가고, 불은 안 타는 모드 블록 칸을 공기로 보고 덮지 않는다
/// (예전: mob/blocks 표가 v5 번호를 공기로 읽어 불이 모드 블록을 지웠다)
#[test]
fn 모드_블록_불_성질() {
    let d = BlockDef::parse("t", br#"{"name":"x"}"#).unwrap();
    assert_eq!((d.fire_spread, d.flammability), (0, 0));
    assert_eq!(d.canon(), BlockDef::parse("t", br#"{"name":"x","fire_spread":0}"#).unwrap().canon(), "0 이면 정규 바이트 그대로");
    let h = BlockDef::parse("t", br#"{"name":"x","fire_spread":15,"flammability":100,"hooks":["caught_fire"]}"#).unwrap();
    assert!(h.wants(block::hook::CAUGHT_FIRE));
    block::install(Some(set(&[(610, r#"{"name":"hee","fire_spread":15,"flammability":100}"#), (611, r#"{"name":"rock"}"#)])));
    assert_eq!((crate::fire::encouragement(610), crate::fire::flammability(610)), (15, 100), "TNT 와 같은 값");
    assert_eq!((crate::fire::encouragement(611), crate::fire::flammability(611)), (0, 0));
    let mut srv = test_server("engfix-fire", 2);
    srv.level.data.set("Difficulty", crate::nbt::Tag::Byte(3));
    // 잔디(y3) 위 hee(0,4,0), 그 위 rock(0,5,0) — rock 칸 이웃(hee)이 불을 북돋워도 rock 은 공기가 아니다
    crate::tick::set_block(&mut srv, 0, 4, 0, 610 << 4);
    crate::tick::set_block(&mut srv, 0, 5, 0, 611 << 4);
    let mut burned = false;
    for _ in 0..400 {
        if srv.world.get(1, 4, 0) >> 4 != 51 {
            crate::tick::set_block(&mut srv, 1, 4, 0, 51 << 4);
        }
        crate::fire::update_tick(&mut srv, 1, 4, 0);
        assert_eq!(srv.world.get(0, 5, 0) >> 4, 611, "안 타는 모드 블록 칸은 불이 안 덮는다");
        if srv.world.get(0, 4, 0) >> 4 != 610 {
            burned = true;
            break;
        }
    }
    assert!(burned, "flammability 100 은 옆 불에 타 없어진다");
    block::install(None);
}

/// 정품 몹 모드 데이터: 내 이름공간만 읽고 쓰고, 몹 저장 NBT 로 왕복한다 (원본 SBW catapult_shuttle 「TowedByShuttle」)
#[test]
fn 정품_몹_모드_데이터_저장_왕복() {
    use super::srvent::{data_of, set_data_of};
    let mut srv = test_server("engfix-mdata", 2);
    let pig = crate::mob::add(&mut srv, Mob::new(Kind::Pig, 2.5, 4.0, 2.5, 1));
    assert_eq!(data_of(&srv, "sbw", pig), Some(vec![]), "처음엔 빈 것");
    assert_eq!(set_data_of(&mut srv, "sbw", pig, b"shuttle-uuid".to_vec()), 0);
    assert_eq!(set_data_of(&mut srv, "other", pig, b"x".to_vec()), 0);
    assert_eq!(data_of(&srv, "sbw", pig).unwrap(), b"shuttle-uuid");
    assert_eq!(data_of(&srv, "other", pig).unwrap(), b"x", "이름공간이 따로");
    assert_eq!(set_data_of(&mut srv, "sbw", pig, vec![0; super::ent::DATA_MAX + 1]), -1, "4 KiB 넘음");
    // 저장 → 다시 읽기 (청크 저장과 같은 mob/store 길)
    let m = srv.mobs.list.iter().find(|m| m.eid == pig).unwrap();
    let t = crate::mob::store::write(m);
    let r = crate::mob::store::read(&t, 5).expect("다시 읽기");
    let back = crate::mob::add(&mut srv, r);
    assert_eq!(data_of(&srv, "sbw", back).unwrap(), b"shuttle-uuid", "저장·불러오기 뒤에도 남음");
    assert_eq!(data_of(&srv, "other", back).unwrap(), b"x");
    // 지우기
    assert_eq!(set_data_of(&mut srv, "sbw", back, vec![]), 0);
    assert_eq!(data_of(&srv, "sbw", back), Some(vec![]));
    assert_eq!(data_of(&srv, "other", back).unwrap(), b"x", "다른 이름공간은 그대로");
    assert_eq!(set_data_of(&mut srv, "other", back, vec![]), 0);
    let m = srv.mobs.list.iter().find(|m| m.eid == back).unwrap();
    assert!(m.nbt_extra.get(super::srvent::VANILLA_DATA_KEY).is_none(), "다 비면 NBT 칸도 지움");
    assert_eq!(data_of(&srv, "sbw", 99_999), None);
}

/// set_motion 이 플레이어·몹 밖의 엔티티도 받는다: 떨어진 아이템(uz)·경험치 구슬(pp)·화살(wq) 각각.
/// near(OTHER)·info·type_name 에도 구슬·화살이 나온다 (중력공 원본 attractTargets 가 셋 다 끈다)
#[test]
fn set_motion_아이템_구슬_화살() {
    use super::srvdata as sd;
    let mut srv = test_server("engfix-motion", 2);
    // 아이템 (모드 판 sc28_dv2 small_container 떨굼)
    crate::entity::spawn_item_motion(&mut srv, 3.5, 6.0, 3.5, crate::proto::Item::new(1, 1, 0), 0.0, 0.0, 0.0);
    let it = srv.entities.last().unwrap().eid;
    assert_eq!(sd::motion_set(&mut srv, it, 0.4, 0.3, 0.0), 0, "아이템");
    let e = srv.entities.iter().find(|e| e.eid == it).unwrap();
    assert_eq!((e.vx, e.vy, e.vz), (0.4, 0.3, 0.0));
    // 경험치 구슬
    crate::xp::spawn_orb(&mut srv, 5.5, 6.0, 5.5, 3);
    let orb = crate::xp::orbs_brief().last().unwrap().0;
    assert_eq!(sd::motion_set(&mut srv, orb, -0.2, 0.5, 0.1), 0, "경험치 구슬");
    assert_eq!(crate::xp::orbs_brief().iter().find(|o| o.0 == orb).unwrap().2, (-0.2, 0.5, 0.1));
    // 화살 (디스펜서 화살 — 쏜 이 없음)
    crate::bow::dispense_arrow(&mut srv, 7.5, 6.0, 7.5, 1.0, 0.0, 0.0);
    let ar = crate::bow::arrows_brief().last().unwrap().0;
    assert_eq!(sd::motion_set(&mut srv, ar, 0.0, 1.0, 0.0), 0, "화살");
    assert_eq!(crate::bow::arrows_brief().iter().find(|a| a.0 == ar).unwrap().2, (0.0, 1.0, 0.0));
    // 찾기·정보
    let near = super::srvdata::near_for_test(&srv, 5.5, 6.0, 5.5, 16.0, 4);
    for e in [it, orb, ar] {
        assert!(near.contains(&e), "near(OTHER) 에 {e}");
    }
    assert_eq!(super::srvdata::type_for_test(&srv, orb).as_deref(), Some("XPOrb"));
    assert_eq!(super::srvdata::type_for_test(&srv, ar).as_deref(), Some("Arrow"));
    assert_eq!(super::srvdata::type_for_test(&srv, it).as_deref(), Some("Item"));
}
