//! 몹 물약 효과(pr·pe·pd)와 좀비 주민 치료·감염(we) 시험 — 소켓 없는 평지 서버.

use super::*;
use crate::potion::Effect;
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

fn mob(srv: &mut Server, kind: Kind, x: f64, z: f64) -> i32 {
    let eid = summon(srv, kind, x, 4.0, z);
    let m = srv.mobs.list.iter_mut().find(|m| m.eid == eid).unwrap();
    m.no_ai = true;
    m.equipment = Default::default();
    m.place(x, 4.0, z, 0.0, 0.0);
    eid
}

fn get(srv: &mut Server, eid: i32) -> &mut Mob {
    srv.mobs.list.iter_mut().find(|m| m.eid == eid).unwrap()
}

fn fx(id: i32, amp: i32, dur: i32) -> Effect {
    Effect { id, amp, dur, ambient: false, particles: true }
}

/// pr.d(pf): 언데드는 재생·독, 거미는 독을 못 받는다. pd: 언데드는 즉시 회복에 다치고 즉시 피해에 낫는다
#[test]
fn potion_applicability_and_undead_inversion() {
    let mut srv = test_server("fxapp", 2);
    let z = mob(&mut srv, Kind::Zombie, 0.5, 0.5);
    let s = mob(&mut srv, Kind::Spider, 3.5, 0.5);
    let p = mob(&mut srv, Kind::Pig, 6.5, 0.5);
    for id in [10, 19] {
        effects::add(get(&mut srv, z), fx(id, 0, 100));
    }
    assert!(get(&mut srv, z).effects.is_empty(), "좀비: 재생·독 안 받음");
    effects::add(get(&mut srv, s), fx(19, 0, 100));
    effects::add(get(&mut srv, s), fx(10, 0, 100));
    assert_eq!(get(&mut srv, s).effects.keys().copied().collect::<Vec<_>>(), vec![10], "거미: 독만 안 받음");
    let zm = srv.mobs.list.iter().find(|m| m.eid == z).unwrap();
    let pm = srv.mobs.list.iter().find(|m| m.eid == p).unwrap();
    assert!(matches!(effects::instant(zm, 6, 0, 1.0), Some(effects::Act::Hurt(_, d)) if d == 6.0));
    assert!(matches!(effects::instant(zm, 7, 1, 1.0), Some(effects::Act::Heal(h)) if h == 8.0));
    assert!(matches!(effects::instant(pm, 6, 0, 0.5), Some(effects::Act::Heal(h)) if h == 2.0), "(int)(0.5·4 + 0.5) = 2");
    assert!(matches!(effects::instant(pm, 7, 0, 1.0), Some(effects::Act::Hurt(_, d)) if d == 6.0));
}

/// pf.a(pr) + pe.a(int,int): 독 0단계는 25틱마다 1, 체력 1 밑으로는 안 내려감. 끝나면 빠지고 메타 7 색이 0
#[test]
fn mob_poison_ticks_and_expires_with_color() {
    let mut srv = test_server("fxpoison", 2);
    let p = mob(&mut srv, Kind::Pig, 0.5, 0.5);
    get(&mut srv, p).health = 3.0;
    effects::add(get(&mut srv, p), fx(19, 0, 76));
    assert_eq!(effects::metadata(get(&mut srv, p)).0, 5149489, "독 하나 = 독 색 그대로");
    for _ in 0..80 {
        super::tick(&mut srv);
    }
    let m = get(&mut srv, p);
    // 76·75·50·25 에서 isReady (dur % 25 == 0 은 75·50·25) → 3번, 그러나 1 밑으로는 안 감
    assert_eq!(m.health, 1.0, "독은 1 에서 멈춤");
    assert!(m.effects.is_empty(), "끝난 효과 빠짐");
    assert_eq!(effects::metadata(m), (0, false, false));
}

/// 저항 II: (25 − 10)/25, 화염 저항이면 불 피해 없음, 힘·나약함 공격력
#[test]
fn resistance_fire_resistance_strength_weakness() {
    let mut srv = test_server("fxres", 2);
    let p = mob(&mut srv, Kind::Pig, 0.5, 0.5);
    effects::add(get(&mut srv, p), fx(11, 1, 100));
    let before = get(&mut srv, p).health;
    living::hurt_mob(&mut srv, p, 5.0, living::Source::Fall, None, None);
    assert!((before - get(&mut srv, p).health - 3.0).abs() < 1e-6, "저항 II: 5 × 15/25 = 3");
    effects::add(get(&mut srv, p), fx(12, 0, 100));
    let before = get(&mut srv, p).health;
    get(&mut srv, p).hurt_resist = 0;
    assert!(!living::hurt_mob(&mut srv, p, 4.0, living::Source::Lava, None, None));
    assert_eq!(get(&mut srv, p).health, before, "화염 저항");
    let z = mob(&mut srv, Kind::Zombie, 3.5, 0.5);
    effects::add(get(&mut srv, z), fx(18, 0, 100));
    assert!((effects::attack(get(&mut srv, z), 3.0) - 2.5).abs() < 1e-6, "나약함 I: 3 − 0.5");
    effects::add(get(&mut srv, z), fx(5, 0, 100));
    assert!((effects::attack(get(&mut srv, z), 3.0) - 2.5 * 2.3).abs() < 1e-6, "힘 I: × (1 + 1.3)");
    effects::add(get(&mut srv, z), fx(2, 1, 100));
    assert!((effects::speed_factor(get(&mut srv, z)) - (1.0 - 0.15f32 as f64 * 2.0)).abs() < 1e-9, "느림 II");
}

/// we.a(wn) → we.a(int): 나약함 좀비 주민 + 황금사과 = 3600..6000 틱 치료, 힘, 메타 14. 끝나면 we.cq: 주민 + 멀미 200
#[test]
fn golden_apple_cures_weak_zombie_villager() {
    let mut srv = test_server("cure", 2);
    let i = add_player(&mut srv, 0.5, 4.0, 2.5);
    let z = mob(&mut srv, Kind::Zombie, 0.5, 0.5);
    if let Extra::Zombie { kind, .. } = &mut get(&mut srv, z).x {
        *kind = crate::mob::ZombieKind::Villager;
    }
    srv.players[i].inv.main[0] = Some(crate::proto::Item::new(322, 2, 0));
    srv.players[i].inv.held = 0;
    // 나약함 없으면 안 됨
    living::player_interact(&mut srv, i, z);
    assert!(get(&mut srv, z).convert.is_none());
    effects::add(get(&mut srv, z), fx(18, 0, 1800));
    living::player_interact(&mut srv, i, z);
    let t = get(&mut srv, z).convert.expect("치료 시작");
    assert!((3600..=6000).contains(&t), "{t}");
    assert_eq!(srv.players[i].inv.main[0].as_ref().map(|it| it.count), Some(1), "사과 하나 먹음");
    let m = get(&mut srv, z);
    assert!(!effects::has(m, 18) && effects::amp(m, 5) == Some(0), "나약함 빠지고 힘 (보통: min(2−1, 0) = 0)");
    let mut o = crate::proto::Out::id(0);
    track::write_meta(&mut o, m);
    assert!(o.0.windows(2).any(|w| w == [14, 1]), "메타 14 = 1");
    get(&mut srv, z).convert = Some(1);
    super::tick(&mut srv);
    assert!(!srv.mobs.list.iter().any(|m| m.eid == z && !m.removed), "좀비 없어짐");
    let v = srv.mobs.list.iter().find(|m| m.kind == Kind::Villager && !m.removed).expect("주민");
    assert_eq!(effects::amp(v, 9), Some(0), "멀미");
    assert!((v.b.pos.x - 0.5).abs() < 1e-9 && (v.b.pos.z - 0.5).abs() < 1e-9);
}

/// we.a(pr): 어려움에서 좀비가 주민을 죽이면 늘 좀비 주민, 쉬움은 안 됨
#[test]
fn zombie_kill_infects_villager_on_hard() {
    for (d, want) in [(1u8, false), (3, true)] {
        let mut srv = test_server(&format!("infect{d}"), d);
        let z = mob(&mut srv, Kind::Zombie, 0.5, 0.5);
        let v = mob(&mut srv, Kind::Villager, 1.5, 0.5);
        get(&mut srv, v).health = 1.0;
        living::apply(&mut srv, vec![Fx::Attack { by: z, target: v, damage: 3.0, knock: 0, fire: 0 }]);
        let zv = srv.mobs.list.iter().filter(|m| m.kind == Kind::Zombie && m.eid != z && !m.removed && matches!(m.x, Extra::Zombie { kind: crate::mob::ZombieKind::Villager, .. })).count();
        assert_eq!(zv == 1, want, "난이도 {d}");
        if want {
            assert!(!srv.mobs.list.iter().any(|m| m.eid == v && !m.removed), "죽은 주민은 바로 빠짐");
        }
    }
}

/// aai.a: 플레이어가 투척 나약함(16456)을 던지면 xc 가 날아가 터지고, 둘레 좀비가 나약함을 받는다 (전에는 던지지도 못함)
#[test]
fn player_splash_weakness_reaches_zombie() {
    let mut srv = test_server("splash", 2);
    let i = add_player(&mut srv, 0.5, 4.0, 3.5);
    let z = mob(&mut srv, Kind::Zombie, 0.5, 0.5);
    srv.players[i].yaw = 180.0;
    srv.players[i].pitch = 45.0;
    srv.players[i].inv.main[0] = Some(crate::proto::Item::new(373, 1, 16456));
    srv.players[i].inv.held = 0;
    crate::items::use_item(&mut srv, i);
    assert!(srv.players[i].inv.main[0].is_none(), "하나 던짐");
    assert_eq!(srv.dims.here.potions.len(), 1);
    for _ in 0..60 {
        crate::potion_entity::tick(&mut srv);
    }
    assert!(srv.dims.here.potions.is_empty(), "터짐");
    let m = get(&mut srv, z);
    assert!(effects::has(m, 18), "나약함: {:?}", m.effects);
}

/// 이미 보이는 좀비에 새로 건 나약함도 S1D, 풀리면 S1E (정품은 추적 시작 때만 — shino 지시로 바뀔 때마다 보냄)
#[test]
fn effect_change_is_sent_to_watchers() {
    let mut srv = test_server("fxsync", 2);
    let (conn, rx) = crate::conn::Conn::test();
    let mut p = crate::player::Player::new(1, "p1".into(), 1, conn);
    p.joined = true;
    p.x = 0.5;
    p.y = 4.0;
    p.z = 3.5;
    p.sent.insert((0, 0));
    srv.players.push(p);
    let z = mob(&mut srv, Kind::Zombie, 0.5, 0.5);
    let ids = |rx: &std::sync::mpsc::Receiver<crate::conn::Msg>| -> Vec<u8> {
        rx.try_iter().filter_map(|m| match m { crate::conn::Msg::Packet(b) => b.first().copied(), _ => None }).collect()
    };
    super::track::tick(&mut srv);
    let first = ids(&rx);
    assert!(first.contains(&0x0F) && !first.contains(&0x1D), "{first:x?}");
    effects::add(get(&mut srv, z), fx(18, 0, 100));
    super::track::tick(&mut srv);
    assert!(ids(&rx).contains(&0x1D), "새 효과 S1D");
    super::track::tick(&mut srv);
    assert!(!ids(&rx).contains(&0x1D), "같으면 다시 안 보냄");
    effects::remove(get(&mut srv, z), 18);
    super::track::tick(&mut srv);
    assert!(ids(&rx).contains(&0x1E), "풀리면 S1E");
}

/// 실제 흐름: /summon 으로 좀비 주민 → 나약함 → 황금사과 → 6001 틱 뒤 주민
#[test]
fn summoned_zombie_villager_converts_in_time() {
    let mut srv = test_server("cureflow", 2);
    let i = add_player(&mut srv, 0.5, 4.0, 2.5);
    srv.players[i].sent.insert((0, 0));
    let out = crate::cmd::run(&mut srv, None, "summon Zombie 0.5 4 0.5 {IsVillager:1,ActiveEffects:[{Id:18,Amplifier:0,Duration:6000}]}");
    eprintln!("{out:?}");
    let z = srv.mobs.list.iter().find(|m| m.kind == Kind::Zombie).map(|m| m.eid).expect("좀비");
    assert!(effects::has(get(&mut srv, z), 18), "나약함");
    srv.players[i].inv.main[0] = Some(crate::proto::Item::new(322, 2, 0));
    srv.players[i].inv.held = 0;
    crate::tick::use_entity(&mut srv, i, z, 0);
    assert!(get(&mut srv, z).convert.is_some(), "치료 시작");
    for _ in 0..6001 {
        super::tick(&mut srv);
        srv.tick += 1;
    }
    let left: Vec<_> = srv.mobs.list.iter().filter(|m| !m.removed).map(|m| (m.kind, m.convert, m.health)).collect();
    assert!(srv.mobs.list.iter().any(|m| m.kind == Kind::Villager && !m.removed), "주민 없음: {left:?}");
}

/// 1.12 adu 직업: 감염은 주민 직업을 옮기고(adt), 치료는 주민에게 넘기며(adu.dt), NBT Profession 으로 저장된다
#[test]
fn zombie_villager_profession_1122() {
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    let mut srv = test_server("zvprof", 3);
    let z = mob(&mut srv, Kind::Zombie, 0.5, 0.5);
    let v = mob(&mut srv, Kind::Villager, 1.5, 0.5);
    more::set_profession(get(&mut srv, v), 4);
    cure::infect(&mut srv, z, v);
    let zv = srv.mobs.list.iter().find(|m| m.kind == Kind::Zombie && m.eid != z && !m.removed).map(|m| m.eid).expect("좀비 주민");
    assert!(matches!(get(&mut srv, zv).x, Extra::Zombie { kind: ZombieKind::Villager, profession: 4, .. }));
    // 저장 왕복
    let t = store::write(get(&mut srv, zv));
    assert_eq!(t.int("Profession"), 4);
    let back = store::read(&t, 1).expect("읽기");
    assert!(matches!(back.x, Extra::Zombie { kind: ZombieKind::Villager, profession: 4, .. }));
    // 치료: 주민 직업 4
    cure::convert(&mut srv, zv);
    let nv = srv.mobs.list.iter().find(|m| m.kind == Kind::Villager && !m.removed).expect("주민");
    assert_eq!(more::profession(nv), 4);
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}
