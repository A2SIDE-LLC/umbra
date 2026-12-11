//! rs-arrow 레인 새 몹 시험 (more.rs): 소켓 없는 평지 서버 (server::test_server) 에서 몹 틱을 직접 돌린다.
//! `cargo test --release --lib mob::tests_more -- --nocapture` 로 [수치] 줄을 본다.

use super::more::MoreExtra;
use super::*;
use crate::server::{test_server, Server};

fn add_player(srv: &mut Server, x: f64, y: f64, z: f64) -> usize {
    let (conn, rx) = crate::conn::Conn::test();
    std::mem::forget(rx);
    let eid = 1 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
    p.joined = true;
    p.x = x;
    p.y = y;
    p.z = z;
    p.on_ground = true;
    srv.players.push(p);
    srv.players.len() - 1
}

fn mob(srv: &mut Server, kind: Kind, x: f64, y: f64, z: f64, ai: bool) -> i32 {
    let eid = summon(srv, kind, x, y, z);
    let m = srv.mobs.list.iter_mut().find(|m| m.eid == eid).unwrap();
    m.no_ai = !ai;
    m.equipment = Default::default();
    m.place(x, y, z, 0.0, 0.0);
    eid
}

fn get(srv: &Server, eid: i32) -> &Mob {
    srv.mobs.list.iter().find(|m| m.eid == eid).unwrap()
}

fn get_mut(srv: &mut Server, eid: i32) -> &mut Mob {
    srv.mobs.list.iter_mut().find(|m| m.eid == eid).unwrap()
}

fn tick(srv: &mut Server) {
    srv.tick += 1;
    for p in srv.players.iter_mut() {
        if p.hurt_time > 0 {
            p.hurt_time -= 1;
        }
    }
    super::tick(srv);
    crate::bow::tick(srv);
}

fn count(srv: &Server, kind: Kind) -> usize {
    srv.mobs.list.iter().filter(|m| m.kind == kind && !m.removed).count()
}

#[test]
fn cave_spider_poison_by_difficulty() {
    // vm.r: 맞으면 보통 7초 (140틱)·어려움 15초 (300틱) 독 0단계, 쉬움은 없음
    for (d, want) in [(1u8, None), (2, Some(140)), (3, Some(300))] {
        let mut srv = test_server(&format!("cave{d}"), d);
        let i = add_player(&mut srv, 0.5, 4.0, 1.5);
        let s = mob(&mut srv, Kind::CaveSpider, 0.5, 4.0, 0.5, false);
        let peid = srv.players[i].eid;
        living::apply(&mut srv, vec![Fx::Attack { by: s, target: peid, damage: 2.0, knock: 0, fire: 0 }]);
        let got = crate::potion::active(&srv, i).iter().find(|e| e.id == 19).map(|e| e.dur);
        eprintln!("[수치] 동굴 거미 난이도 {d}: 독 {got:?} 체력 {}", srv.players[i].health);
        assert_eq!(got, want);
        assert!(srv.players[i].health < 20.0);
    }
}

#[test]
fn iron_golem_hits_hard_and_throws_up() {
    // ty.r: 피해 7 + rand(15), 대상 vy += 0.4 (넉백 0.4 와 더해 0.8 쯤)
    let mut srv = test_server("golemhit", 2);
    let mut dmgs = Vec::new();
    for k in 0..12 {
        let g = mob(&mut srv, Kind::IronGolem, 0.5, 4.0, 0.5 + k as f64 * 0.0, false);
        let z = mob(&mut srv, Kind::Zombie, 0.5, 4.0, 2.5, false);
        get_mut(&mut srv, z).attrs.max_health = 100.0;
        get_mut(&mut srv, z).health = 100.0;
        living::apply(&mut srv, vec![Fx::Attack { by: g, target: z, damage: 0.0, knock: 0, fire: 0 }]);
        let zm = get(&srv, z);
        let d = 100.0 - zm.health;
        // 좀비 갑옷 2 → (25−2)/25
        dmgs.push(d);
        assert!(zm.b.vel.y > 0.79, "vy {}", zm.b.vel.y);
        get_mut(&mut srv, z).removed = true;
        get_mut(&mut srv, g).removed = true;
        srv.mobs.list.retain(|m| !m.removed);
    }
    eprintln!("[수치] 철 골렘 → 좀비 피해 (갑옷 2): {dmgs:?}");
    assert!(dmgs.iter().all(|&d| (7.0 * 23.0 / 25.0 - 0.01..=21.0 * 23.0 / 25.0 + 0.01).contains(&d)));
    let lo = dmgs.iter().cloned().fold(99.0, f32::min);
    let hi = dmgs.iter().cloned().fold(0.0, f32::max);
    assert!(hi - lo > 2.0, "피해가 흩어져야 {dmgs:?}");
}

#[test]
fn iron_golem_targets_zombie_not_creeper() {
    let mut srv = test_server("golemtarget", 2);
    let g = mob(&mut srv, Kind::IronGolem, 0.5, 4.0, 0.5, true);
    let c = mob(&mut srv, Kind::Creeper, 3.5, 4.0, 0.5, false);
    let z = mob(&mut srv, Kind::Zombie, 0.5, 4.0, 6.5, false);
    let mut got = None;
    for t in 0..400 {
        tick(&mut srv);
        if let Some(a) = get(&srv, g).attack_target {
            got = Some((t, a));
            break;
        }
    }
    eprintln!("[수치] 철 골렘 대상 {got:?} (좀비 {z}, 크리퍼 {c})");
    assert_eq!(got.map(|g| g.1), Some(z));
}

#[test]
fn snow_golem_snowball_knocks_zombie_back() {
    // tw: sa(1.25, 20, 10) → wx 눈덩이 피해 0 — 체력은 그대로, 맞은 몹은 넉백·빨간 깜빡임
    let mut srv = test_server("snowball", 2);
    let g = mob(&mut srv, Kind::SnowGolem, 0.5, 4.0, 0.5, true);
    let z = mob(&mut srv, Kind::Zombie, 0.5, 4.0, 7.5, false);
    let mut thrown = None;
    let mut hit = None;
    for t in 0..200 {
        tick(&mut srv);
        if thrown.is_none() && crate::bow::snowball::count() > 0 {
            thrown = Some((t, crate::bow::snowball::list()[0]));
        }
        if get(&srv, z).hurt_time > 0 {
            hit = Some((t, get(&srv, z).health, get(&srv, z).b.vel));
            break;
        }
    }
    eprintln!("[수치] 눈 골렘 던짐 {thrown:?} 맞음 {hit:?}");
    let (_, b) = thrown.expect("눈덩이");
    // 처음 자리 = 눈 골렘 눈높이 1.7 (tw.aS) − 0.1. 목록은 한 걸음 뒤 → 앞 속도 (vy + 0.03)/0.99 를 빼서 되돌린다
    let y0 = b.2 - (b.5 + 0.03f32 as f64) / 0.99f32 as f64;
    assert!((y0 - (4.0 + 1.7f32 as f64 - 0.1f32 as f64)).abs() < 1e-6, "높이 {y0}");
    let (_, hp, v) = hit.expect("맞음");
    assert_eq!(hp, 20.0);
    assert!(v.z > 0.1, "뒤로 밀림 {v:?}");
    // 맞은 눈덩이는 사라짐
    for _ in 0..3 {
        tick(&mut srv);
    }
    assert!(get(&srv, g).alive());
}

#[test]
fn squid_suffocates_on_land_and_swims_in_water() {
    let mut srv = test_server("squid", 2);
    let s = mob(&mut srv, Kind::Squid, 0.5, 4.0, 0.5, true);
    let mut died_at = None;
    for t in 0..400 {
        tick(&mut srv);
        if get(&srv, s).health < 10.0 {
            died_at = Some(t);
            break;
        }
    }
    // tz.K: 300 → −20 (320 틱) 에 첫 익사 2
    eprintln!("[수치] 땅 위 오징어 첫 피해 틱 {died_at:?}");
    assert!(matches!(died_at, Some(318..=322)), "{died_at:?}");
    // 돌 벽 안 물 웅덩이 (8×4×8)
    for x in 9..19 {
        for z in 9..19 {
            for y in 4..9 {
                let wall = x == 9 || x == 18 || z == 9 || z == 18;
                srv.world.set(x, y, z, if wall { 1 << 4 } else if y < 8 { 9 << 4 } else { 0 });
            }
        }
    }
    let w = mob(&mut srv, Kind::Squid, 14.0, 5.0, 14.0, true);
    let start = get(&srv, w).b.pos;
    let mut moved = 0.0f64;
    let mut min_air = 300;
    for _ in 0..200 {
        tick(&mut srv);
        let p = get(&srv, w).b.pos;
        moved = moved.max(dist_sq(p, start).sqrt());
        // 수면 가까이 올라오면 (V() 상자 −0.6 이 물 밖) 숨이 잠깐 준다 — 정품도 같음
        min_air = min_air.min(get(&srv, w).air);
    }
    eprintln!("[수치] 물속 오징어 최대 이동 {moved:.2}, 가장 낮은 숨 {min_air}");
    assert!(min_air > 200);
    assert!(moved > 0.3);
    assert_eq!(get(&srv, w).health, 10.0);
}

#[test]
fn bat_hangs_then_flies_when_player_near() {
    let mut srv = test_server("bat", 2);
    // 천장 y=10 돌
    for x in -4..5 {
        for z in -4..5 {
            srv.world.set(x, 10, z, 1 << 4);
        }
    }
    let b = mob(&mut srv, Kind::Bat, 0.5, 9.1, 0.5, true);
    let i = add_player(&mut srv, 30.5, 4.0, 30.5);
    for _ in 0..40 {
        tick(&mut srv);
    }
    let m = get(&srv, b);
    assert!(matches!(m.x, Extra::More(MoreExtra::Bat { hanging: true, .. })));
    // t_: 매달리면 y = floor(y) + 1 − 높이 0.9
    assert!((m.b.pos.y - 9.1).abs() < 1e-6, "{}", m.b.pos.y);
    srv.players[i].x = 0.5;
    srv.players[i].z = 2.5;
    srv.players[i].y = 7.0;
    for _ in 0..3 {
        tick(&mut srv);
    }
    assert!(matches!(get(&srv, b).x, Extra::More(MoreExtra::Bat { hanging: false, .. })));
    let p0 = get(&srv, b).b.pos;
    let mut d = 0.0;
    for _ in 0..200 {
        tick(&mut srv);
        d = dist_sq(get(&srv, b).b.pos, p0).sqrt();
        if d > 1.0 {
            break;
        }
    }
    eprintln!("[수치] 박쥐 날아간 거리 {d:.2}");
    assert!(d > 1.0);
    // 저장 BatFlags
    let t = store::write(get(&srv, b));
    assert!(t.has("BatFlags"));
}

#[test]
fn silverfish_wakes_friends_and_hides() {
    let mut srv = test_server("silver", 2);
    // 좀벌레 돌 (97:0) 몇 개
    for (x, z) in [(3, 0), (0, 4), (-2, -2)] {
        srv.world.set(x, 4, z, 97 << 4);
    }
    let s = mob(&mut srv, Kind::Silverfish, 0.5, 4.0, 0.5, true);
    let z = mob(&mut srv, Kind::Zombie, 5.5, 4.0, 5.5, false);
    living::hurt_mob(&mut srv, s, 1.0, living::Source::Mob { eid: z, kind: Kind::Zombie }, None, None);
    for _ in 0..22 {
        tick(&mut srv);
    }
    let woke = [(3, 0), (0, 4), (-2, -2)].iter().filter(|&&(x, z)| srv.world.get(x, 4, z) == 0).count();
    eprintln!("[수치] 좀벌레 부르기: 깨어난 돌 {woke}, 좀벌레 {}", count(&srv, Kind::Silverfish));
    assert!(woke >= 1);
    assert_eq!(count(&srv, Kind::Silverfish), 1 + woke);
    // 숨기: 돌 구덩이 속 좀벌레 (대상 없음) 는 곧 돌로 들어간다
    let mut srv = test_server("silverhide", 2);
    for x in 19..22 {
        for z in 19..22 {
            for y in 3..7 {
                if !(x == 20 && z == 20 && (4..6).contains(&y)) {
                    srv.world.set(x, y, z, 1 << 4);
                }
            }
        }
    }
    let h = mob(&mut srv, Kind::Silverfish, 20.5, 4.0, 20.5, true);
    let mut hid = None;
    for t in 0..400 {
        tick(&mut srv);
        if !srv.mobs.list.iter().any(|m| m.eid == h && !m.removed) {
            hid = Some(t);
            break;
        }
    }
    let n97 = (19..22).flat_map(|x| (19..22).flat_map(move |z| (3..7).map(move |y| (x, y, z)))).filter(|&(x, y, z)| srv.world.get(x, y, z) >> 4 == 97).count();
    eprintln!("[수치] 좀벌레 숨은 틱 {hid:?}, 좀벌레 돌 {n97}");
    assert!(hid.is_some());
    assert_eq!(n97, 1);
    // 부수면 (doTileDrops) 다시 나온다
    let (x, y, z) = (19..22).flat_map(|x| (19..22).flat_map(move |z| (3..7).map(move |y| (x, y, z)))).find(|&(x, y, z)| srv.world.get(x, y, z) >> 4 == 97).unwrap();
    crate::tick::break_block(&mut srv, x, y, z, None, true);
    assert_eq!(count(&srv, Kind::Silverfish), 1);
}

#[test]
fn golems_from_block_patterns() {
    let mut srv = test_server("build", 2);
    // 눈 골렘: 눈 블록 2 + 호박
    crate::tick::set_block(&mut srv, 0, 4, 0, 80 << 4);
    crate::tick::set_block(&mut srv, 0, 5, 0, 80 << 4);
    crate::tick::set_block(&mut srv, 0, 6, 0, 86 << 4);
    assert_eq!(count(&srv, Kind::SnowGolem), 1);
    assert_eq!((srv.world.get(0, 4, 0), srv.world.get(0, 5, 0), srv.world.get(0, 6, 0)), (0, 0, 0));
    // 철 골렘: T 자 철 블록 + 잭오랜턴 (z 축 팔)
    for (x, y, z) in [(5, 4, 5), (5, 5, 5), (5, 5, 4), (5, 5, 6)] {
        crate::tick::set_block(&mut srv, x, y, z, 42 << 4);
    }
    crate::tick::set_block(&mut srv, 5, 6, 5, 91 << 4);
    assert_eq!(count(&srv, Kind::IronGolem), 1);
    let g = srv.mobs.list.iter().find(|m| m.kind == Kind::IronGolem).unwrap();
    assert!((g.b.pos.y - 4.05).abs() < 1e-9 && (g.b.pos.x - 5.5).abs() < 1e-9);
    assert!(matches!(g.x, Extra::More(MoreExtra::Golem { player_created: true, .. })));
    let t = store::write(g);
    assert_eq!(t.int("PlayerCreated"), 1);
    // 팔 하나 빠지면 안 생김
    crate::tick::set_block(&mut srv, 10, 4, 10, 42 << 4);
    crate::tick::set_block(&mut srv, 10, 5, 10, 42 << 4);
    crate::tick::set_block(&mut srv, 11, 5, 10, 42 << 4);
    crate::tick::set_block(&mut srv, 10, 6, 10, 86 << 4);
    assert_eq!(count(&srv, Kind::IronGolem), 1);
    assert_eq!(srv.world.get(10, 6, 10) >> 4, 86);
}

#[test]
fn mooshroom_bowl_and_shears() {
    let mut srv = test_server("moosh", 2);
    let i = add_player(&mut srv, 0.5, 4.0, 2.0);
    let m = mob(&mut srv, Kind::Mooshroom, 0.5, 4.0, 0.5, false);
    srv.players[i].inv.held = 0;
    srv.players[i].inv.main[0] = Some(crate::proto::Item::new(281, 1, 0));
    living::player_interact(&mut srv, i, m);
    assert_eq!(srv.players[i].inv.main[0].as_ref().map(|it| it.id), Some(282));
    srv.players[i].inv.main[0] = Some(crate::proto::Item::new(359, 1, 0));
    let items_before = srv.entities.len();
    living::player_interact(&mut srv, i, m);
    srv.mobs.list.retain(|x| !x.removed);
    assert_eq!(count(&srv, Kind::Mooshroom), 0);
    assert_eq!(count(&srv, Kind::Cow), 1);
    assert_eq!(srv.entities.len() - items_before, 5);
    assert_eq!(srv.players[i].inv.main[0].as_ref().map(|it| it.damage), Some(1));
}

#[test]
fn drops_and_xp() {
    let mut fx = Vec::new();
    let mut tot = (0, 0);
    for s in 0..200 {
        let mut g = Mob::new(Kind::IronGolem, 0.0, 4.0, 0.0, s);
        fx.clear();
        assert!(super::more::drop_few(&mut g, true, 0, &mut fx));
        let iron = fx.iter().filter(|f| matches!(f, Fx::Drop { item, .. } if item.id == 265)).count();
        let rose = fx.iter().filter(|f| matches!(f, Fx::Drop { item, .. } if item.id == 38)).count();
        assert!((3..=5).contains(&iron) && rose <= 2, "{iron} {rose}");
        tot.0 += iron;
        tot.1 += rose;
    }
    eprintln!("[수치] 철 골렘 200 번: 철 평균 {:.2} (정품 4), 장미 평균 {:.2} (정품 1)", tot.0 as f64 / 200.0, tot.1 as f64 / 200.0);
    let mut sq = Mob::new(Kind::Squid, 0.0, 4.0, 0.0, 1);
    fx.clear();
    super::more::drop_few(&mut sq, true, 0, &mut fx);
    let ink = fx.iter().filter(|f| matches!(f, Fx::Drop { item, .. } if item.id == 351 && item.damage == 0)).count();
    assert!((1..=3).contains(&ink));
    let mut r = rand::JRand::new(5);
    assert_eq!(super::more::xp_base(&Mob::new(Kind::Endermite, 0.0, 0.0, 0.0, 1), &mut r), Some(3));
    assert_eq!(super::more::xp_base(&Mob::new(Kind::IronGolem, 0.0, 0.0, 0.0, 1), &mut r), Some(0));
}

#[test]
fn endermite_lifetime_and_villager_nbt() {
    let mut srv = test_server("mite", 2);
    let e = mob(&mut srv, Kind::Endermite, 0.5, 4.0, 0.5, false);
    if let Extra::More(MoreExtra::Endermite { lifetime, .. }) = &mut get_mut(&mut srv, e).x {
        *lifetime = 2398;
    }
    tick(&mut srv);
    assert!(srv.mobs.list.iter().any(|m| m.eid == e));
    tick(&mut srv);
    assert!(!srv.mobs.list.iter().any(|m| m.eid == e), "2400 틱이면 사라짐");
    let v = summon(&mut srv, Kind::Villager, 3.5, 4.0, 3.5);
    let t = store::write(get(&srv, v));
    assert_eq!(t.str("id"), "Villager");
    let p = t.int("Profession");
    assert!((0..5).contains(&p));
    let back = store::read(&t, 1).unwrap();
    assert!(matches!(back.x, Extra::More(MoreExtra::Villager { profession, .. }) if profession as i64 == p));
}

#[test]
fn new_mobs_in_spawn_lists() {
    use spawn::{list, type_of, Type};
    assert!(list(1, Type::Ambient).iter().any(|e| e.kind == Some(Kind::Bat) && e.weight == 10 && e.min == 8));
    assert!(list(8, Type::Ambient).is_empty());
    assert!(list(0, Type::Water).iter().any(|e| e.kind == Some(Kind::Squid) && e.max == 4));
    assert!(list(14, Type::Water).is_empty());
    assert!(list(14, Type::Creature).iter().any(|e| e.kind == Some(Kind::Mooshroom)));
    assert_eq!(type_of(Kind::Bat), Some(Type::Ambient));
    assert_eq!(type_of(Kind::Squid), Some(Type::Water));
    assert_eq!(type_of(Kind::Silverfish), Some(Type::Monster));
    assert_eq!(type_of(Kind::IronGolem), None);
    assert_eq!(type_of(Kind::Villager), None);
    for k in [Kind::CaveSpider, Kind::Silverfish, Kind::Endermite, Kind::Mooshroom, Kind::Squid, Kind::Bat, Kind::IronGolem, Kind::SnowGolem, Kind::Villager] {
        assert_eq!(Kind::from_save_id(k.name()), Some(k));
    }
}

fn wolf_animal(srv: &Server, eid: i32) -> Animal {
    match &get(srv, eid).x {
        Extra::Animal(a) => a.clone(),
        _ => panic!("늑대 아님"),
    }
}

/// 뼈를 길들 때까지 (ua.a(wn): 1/3)
fn tame(srv: &mut Server, i: usize, w: i32) -> usize {
    srv.players[i].inv.held = 0;
    for n in 1..=60 {
        srv.players[i].inv.main[0] = Some(crate::proto::Item::new(352, 1, 0));
        living::player_interact(srv, i, w);
        assert!(srv.players[i].inv.main[0].is_none(), "뼈 하나 씀");
        if wolf_animal(srv, w).tamed {
            return n;
        }
    }
    panic!("60 번 안에 안 길듦");
}

/// 앉은 늑대 일으키기 (앉기 작업이 먼저 돌아 메타가 앉음이 된 뒤에 써야 한다 — ua.a(wn) 은 !cn() 로 뒤집는다)
fn stand(srv: &mut Server, i: usize, w: i32) {
    for _ in 0..6 {
        tick(srv);
    }
    assert!(wolf_animal(srv, w).sitting);
    srv.players[i].inv.main[0] = None;
    living::player_interact(srv, i, w);
    for _ in 0..6 {
        tick(srv);
    }
    assert!(!wolf_animal(srv, w).sitting);
}

#[test]
fn wolf_tame_sit_nbt() {
    let mut srv = test_server("wolftame", 2);
    let i = add_player(&mut srv, 0.5, 4.0, 3.0);
    let w = mob(&mut srv, Kind::Wolf, 0.5, 4.0, 0.5, true);
    let mut tries = Vec::new();
    for _ in 0..30 {
        let w = mob(&mut srv, Kind::Wolf, 4.5, 4.0, 4.5, true);
        tries.push(tame(&mut srv, i, w));
        get_mut(&mut srv, w).removed = true;
    }
    let mean = tries.iter().sum::<usize>() as f64 / tries.len() as f64;
    eprintln!("[수치] 늑대 길들이기 뼈 수 평균 {mean:.2} (정품 기대 3) {tries:?}");
    assert!((1.8..=4.5).contains(&mean));
    tame(&mut srv, i, w);
    let a = wolf_animal(&srv, w);
    assert_eq!(a.owner, Some(srv.players[i].uuid));
    assert_eq!(get(&srv, w).health, 20.0);
    assert_eq!(get(&srv, w).attrs.max_health, 20.0);
    for _ in 0..6 {
        tick(&mut srv);
    }
    assert!(wolf_animal(&srv, w).sitting, "길들면 앉음");
    // 저장 → 읽기
    let t = store::write(get(&srv, w));
    assert_eq!(t.str("OwnerUUID"), more::uuid_str(srv.players[i].uuid));
    assert_eq!(t.int("Sitting"), 1);
    assert_eq!(t.int("CollarColor"), 14);
    let back = store::read(&t, 3).unwrap();
    assert!(matches!(&back.x, Extra::Animal(a) if a.tamed && a.sitting && a.owner == Some(srv.players[i].uuid)));
    assert_eq!(back.attrs.max_health, 20.0);
    // 빈손으로 쓰면 일어남
    srv.players[i].inv.main[0] = None;
    living::player_interact(&mut srv, i, w);
    for _ in 0..6 {
        tick(&mut srv);
    }
    assert!(!wolf_animal(&srv, w).sitting);
    // 고기로 치료 (날 소고기 3), 염료로 목걸이 (청금석 4 → 파랑 11)
    get_mut(&mut srv, w).health = 10.0;
    srv.players[i].inv.main[0] = Some(crate::proto::Item::new(363, 2, 0));
    living::player_interact(&mut srv, i, w);
    assert_eq!(get(&srv, w).health, 13.0);
    assert_eq!(srv.players[i].inv.main[0].as_ref().map(|it| it.count), Some(1));
    srv.players[i].inv.main[0] = Some(crate::proto::Item::new(351, 1, 4));
    living::player_interact(&mut srv, i, w);
    assert_eq!(wolf_animal(&srv, w).color, 11);
}

#[test]
fn wolf_follows_and_teleports_to_owner() {
    let mut srv = test_server("wolffollow", 2);
    let i = add_player(&mut srv, 0.5, 4.0, 3.0);
    let w = mob(&mut srv, Kind::Wolf, 0.5, 4.0, 0.5, true);
    tame(&mut srv, i, w);
    stand(&mut srv, i, w);
    // 주인이 14 칸 떨어지면 따라온다
    srv.players[i].z = 15.0;
    let mut best = 99.0f64;
    for _ in 0..80 {
        tick(&mut srv);
        let p = &srv.players[i];
        best = best.min(dist_sq(get(&srv, w).b.pos, DVec3::new(p.x, p.y, p.z)).sqrt());
    }
    eprintln!("[수치] 늑대 → 주인 가장 가까운 거리 {best:.2}");
    assert!(best < 3.5);
    // 막힌 곳 (돌 상자 안) 이면 12 칸 넘을 때 주인 둘레로 순간이동
    for x in 28..33 {
        for z in 28..33 {
            for y in 4..7 {
                srv.world.set(x, y, z, if x == 28 || x == 32 || z == 28 || z == 32 || y == 6 { 1 << 4 } else { 0 });
            }
        }
    }
    get_mut(&mut srv, w).place(30.5, 4.0, 30.5, 0.0, 0.0);
    let mut ported = None;
    for t in 0..200 {
        tick(&mut srv);
        let p = &srv.players[i];
        let d = dist_sq(get(&srv, w).b.pos, DVec3::new(p.x, p.y, p.z)).sqrt();
        if d < 4.0 {
            ported = Some((t, d));
            break;
        }
    }
    eprintln!("[수치] 늑대 순간이동 {ported:?}");
    assert!(ported.is_some());
}

#[test]
fn wolf_defends_owner() {
    let mut srv = test_server("wolfdefend", 2);
    let i = add_player(&mut srv, 0.5, 4.0, 3.0);
    let w = mob(&mut srv, Kind::Wolf, 0.5, 4.0, 0.5, true);
    tame(&mut srv, i, w);
    stand(&mut srv, i, w);
    // 좀비가 주인을 때림 → sr
    let z = mob(&mut srv, Kind::Zombie, 3.5, 4.0, 3.5, false);
    let peid = srv.players[i].eid;
    living::apply(&mut srv, vec![Fx::Attack { by: z, target: peid, damage: 3.0, knock: 0, fire: 0 }]);
    for _ in 0..4 {
        tick(&mut srv);
    }
    assert_eq!(get(&srv, w).attack_target, Some(z));
    assert!(!wolf_animal(&srv, w).angry, "길든 늑대는 화 깃발 없음");
    // 주인이 때린 돼지 → ss
    let mut srv = test_server("wolfassist", 2);
    let i = add_player(&mut srv, 0.5, 4.0, 3.0);
    let w = mob(&mut srv, Kind::Wolf, 0.5, 4.0, 0.5, true);
    tame(&mut srv, i, w);
    stand(&mut srv, i, w);
    let pig = mob(&mut srv, Kind::Pig, 2.5, 4.0, 4.5, false);
    living::player_attack(&mut srv, i, pig);
    for _ in 0..4 {
        tick(&mut srv);
    }
    assert_eq!(get(&srv, w).attack_target, Some(pig));
    // 길들지 않은 늑대는 양을 노리고 화남
    let mut srv = test_server("wolfwild", 2);
    let w = mob(&mut srv, Kind::Wolf, 0.5, 4.0, 0.5, true);
    let _s = mob(&mut srv, Kind::Sheep, 5.5, 4.0, 0.5, false);
    let mut angry = false;
    for _ in 0..200 {
        tick(&mut srv);
        if wolf_animal(&srv, w).angry {
            angry = true;
            break;
        }
    }
    assert!(angry);
}

/// aaf.a 이름표: 표시 이름이 없으면 아무 일 없음, 있으면 이름·영속·하나 줄임
#[test]
fn name_tag_names_mob_and_makes_it_persistent() {
    let mut srv = test_server("nametag", 2);
    let i = add_player(&mut srv, 0.5, 4.0, 0.5);
    srv.players[i].mode = 0;
    let eid = mob(&mut srv, Kind::Zombie, 2.5, 4.0, 0.5, false);
    srv.players[i].inv.held = 0;
    srv.players[i].inv.main[0] = Some(crate::proto::Item::new(421, 2, 0));
    living::player_interact(&mut srv, i, eid);
    assert!(get(&srv, eid).custom_name.is_empty() && !get(&srv, eid).persistent, "이름 없는 이름표");
    let mut tag = crate::nbt::Compound::new();
    let mut d = crate::nbt::Compound::new();
    d.set("Name", crate::nbt::Tag::Str("Grumm".into()));
    tag.set("display", crate::nbt::Tag::Compound(d));
    srv.players[i].inv.main[0].as_mut().unwrap().tag = Some(tag);
    living::player_interact(&mut srv, i, eid);
    assert_eq!(get(&srv, eid).custom_name, "Grumm");
    assert!(get(&srv, eid).persistent);
    assert_eq!(srv.players[i].inv.main[0].as_ref().map(|i| i.count), Some(1));
}

/// ---- bug1165 ---- 1.16.5 오징어: aqe.aD 크기 0.8 · bav.a SquidFleeGoal (때린 몹에게서 물속으로 멀어짐)
#[test]
fn squid16_size_and_flee() {
    crate::ver::set_current(crate::ver::SrvVer::V1_16_5);
    let mut srv = test_server("squid16", 2);
    // 돌 벽 안 물 웅덩이 (14×5×14)
    for x in -1..15 {
        for z in -1..15 {
            for y in 3..10 {
                let wall = x == -1 || x == 14 || z == -1 || z == 14 || y == 3;
                srv.world.set(x, y, z, if wall { 1 << 4 } else if y < 9 { 9 << 4 } else { 0 });
            }
        }
    }
    let s = mob(&mut srv, Kind::Squid, 7.0, 5.0, 7.0, true);
    let z = mob(&mut srv, Kind::Zombie, 5.0, 5.0, 7.0, false);
    let (w, h) = (get(&srv, s).b.width, get(&srv, s).b.height);
    let start = get(&srv, s).b.pos.x;
    srv.mobs.list.iter_mut().find(|m| m.eid == s).unwrap().revenge = Some(z);
    let mut far = 0.0f64;
    for _ in 0..60 {
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == s) {
            m.revenge = Some(z);
        }
        tick(&mut srv);
        far = far.max(get(&srv, s).b.pos.x - start);
    }
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    eprintln!("[수치] 1.16 오징어 크기 {w}×{h}, 좀비 반대(+x)로 최대 {far:.2}");
    assert_eq!((w, h), (0.8, 0.8));
    assert!(far > 2.0, "도망 안 감: {far}");
}
