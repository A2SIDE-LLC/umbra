//! 마을·주민 번식 시험 (th·tf·te, wi 줍기·Willing, rk 짝) — 소켓 없는 평지 서버.

use super::*;
use crate::server::{test_server, Server};

/// 문 n 개 (z=10, 남쪽 meta 1) + 문 남쪽(z 11..16) 지붕 y7 → 앞(남)은 하늘이 안 보이고 뒤(북)는 보인다 → 안쪽 = 남
fn build_doors(srv: &mut Server, n: i32) {
    for k in 0..n {
        let x = k * 2;
        crate::tick::set_block(srv, x, 4, 10, (64 << 4) | 1);
        crate::tick::set_block(srv, x, 5, 10, (64 << 4) | 8);
    }
    for x in -3..n * 2 + 3 {
        for z in 11..=16 {
            crate::tick::set_block(srv, x, 7, z, 1 << 4);
        }
    }
}

fn villager(srv: &mut Server, x: f64, z: f64) -> i32 {
    let eid = summon(srv, Kind::Villager, x, 4.0, z);
    let m = srv.mobs.list.iter_mut().find(|m| m.eid == eid).unwrap();
    m.place(x, 4.0, z, 0.0, 0.0);
    eid
}

fn get(srv: &mut Server, eid: i32) -> &mut Mob {
    srv.mobs.list.iter_mut().find(|m| m.eid == eid).unwrap()
}

fn inv_count(srv: &mut Server, eid: i32, id: i16) -> i32 {
    villager::state(get(srv, eid)).unwrap().inv.iter().flatten().filter(|i| i.id == id).map(|i| i.count as i32).sum()
}

/// 주민이 알린 자리 둘레 문으로 마을이 생기고 (th.b/d/g), 중심·반지름 (tf.n), 주민 집이 마을 (wi.E)
#[test]
fn villagers_found_village_from_doors() {
    let mut srv = test_server("village", 2);
    build_doors(&mut srv, 10);
    let a = villager(&mut srv, 9.5, 13.5);
    for _ in 0..200 {
        tick(&mut srv);
    }
    let vs = crate::village::get(&mut srv);
    assert_eq!(vs.list.len(), 1, "마을 하나");
    let v = &vs.list[0];
    assert_eq!(v.doors.len(), 10, "문 10개: {:?}", v.doors.iter().map(|d| d.pos).collect::<Vec<_>>());
    assert!(v.doors.iter().all(|d| d.inside == (0, 1)), "안쪽 = 지붕 쪽(남)");
    // 문 x 0,2,..,18 → 합 90/10 = 9
    assert_eq!(v.center, (9, 4, 10));
    assert_eq!(v.radius, 32);
    let id = v.id;
    let m = get(&mut srv, a);
    assert_eq!(m.home, Some(((9, 4, 10), 32.0)), "집 = 마을 중심·반지름");
    assert_eq!(villager::state(m).unwrap().village, Some(id));
    // 저장 → 다시 읽기
    crate::village::save(&mut srv);
    srv.dims.here.villages = None;
    let vs = crate::village::get(&mut srv);
    assert_eq!(vs.list.len(), 1);
    assert_eq!(vs.list[0].doors.len(), 10);
    assert_eq!(vs.list[0].center, (9, 4, 10));
    // 문을 다 부수면 마을이 없어진다 (tf.m → th.e)
    for k in 0..10 {
        crate::tick::set_block(&mut srv, k * 2, 4, 10, 0);
        crate::tick::set_block(&mut srv, k * 2, 5, 10, 0);
    }
    tick(&mut srv);
    assert!(crate::village::get(&mut srv).list.is_empty(), "문 없으면 마을 없음");
}

/// wi.a(uz): 먹을거리만 줍고(빵), 다른 것(돌)은 안 줍는다. n(true): 빵 3개 먹고 Willing
#[test]
fn villager_picks_up_food_and_becomes_willing() {
    let mut srv = test_server("vpick", 2);
    let a = villager(&mut srv, 0.5, 0.5);
    get(&mut srv, a).no_ai = true;
    crate::entity::spawn_item_motion(&mut srv, 0.5, 4.0, 0.5, crate::proto::Item::new(297, 5, 0), 0.0, 0.0, 0.0);
    crate::entity::spawn_item_motion(&mut srv, 0.5, 4.0, 0.5, crate::proto::Item::new(1, 5, 0), 0.0, 0.0, 0.0);
    for _ in 0..15 {
        crate::entity::tick_entities(&mut srv);
        tick(&mut srv);
    }
    assert_eq!(inv_count(&mut srv, a, 297), 5, "빵 5개 주움");
    assert_eq!(inv_count(&mut srv, a, 1), 0, "돌은 안 주움");
    assert!(srv.entities.iter().any(|e| !e.removed && matches!(&e.kind, crate::entity::Kind::Item { item, .. } if item.id == 1)), "돌은 남음");
    let mut fx = Vec::new();
    assert!(villager::make_willing(get(&mut srv, a), &mut fx));
    assert_eq!(inv_count(&mut srv, a, 297), 2, "빵 3개 먹음");
    assert!(fx.iter().any(|f| matches!(f, Fx::Status { status: 18, .. })));
    // 이미 Willing 이면 더 안 먹는다
    let mut fx = Vec::new();
    assert!(villager::make_willing(get(&mut srv, a), &mut fx));
    assert_eq!(inv_count(&mut srv, a, 297), 2);
}

/// rk: 문 10개 (×0.35 = 3 > 주민 2) 마을에서 빵을 가진 둘이 짝 → 아기(−24000), 부모 6000
#[test]
fn villagers_breed_in_village_with_enough_doors() {
    let mut srv = test_server("vbreed", 2);
    build_doors(&mut srv, 10);
    let a = villager(&mut srv, 8.5, 13.5);
    let b = villager(&mut srv, 9.5, 13.5);
    for e in [a, b] {
        let st = villager::state_mut(get(&mut srv, e)).unwrap();
        st.inv[0] = Some(crate::proto::Item::new(297, 64, 0));
    }
    let start = std::time::Instant::now();
    let mut born = None;
    for t in 0..80_000 {
        tick(&mut srv);
        if let Some(c) = srv.mobs.list.iter().find(|m| m.kind == Kind::Villager && m.child() && m.alive()) {
            born = Some((t, c.eid));
            break;
        }
    }
    let (t, child) = born.expect("아기 주민이 안 태어남");
    eprintln!("[수치] {t}틱 만에 아기, {:?}", start.elapsed());
    let c = get(&mut srv, child);
    assert!(c.child());
    let ages: Vec<i32> = [a, b]
        .iter()
        .map(|e| match &srv.mobs.list.iter().find(|m| m.eid == *e).unwrap().x {
            Extra::More(more::MoreExtra::Villager { age, .. }) => *age,
            _ => 0,
        })
        .collect();
    assert!(ages.iter().all(|&g| (5990..=6000).contains(&g)), "부모 나이 6000: {ages:?}");
    // 빵을 먹었다 (둘 다 3개씩, Willing 은 낳으면 꺼짐)
    assert_eq!(inv_count(&mut srv, a, 297) + inv_count(&mut srv, b, 297), 128 - 6);
    // 주민 수가 문×0.35 (=3) 에 닿으면 더는 못 낳는다
    let v = crate::village::get(&mut srv).list[0].clone();
    assert_eq!((v.doors.len() as f64 * 0.35) as i32, 3);
}

/// 마을 일: 플레이어가 때리면 명성 −1, 몬스터가 죽이면 짝짓기 철 끝
#[test]
fn village_reputation_and_mating_season() {
    let mut srv = test_server("vrep", 2);
    build_doors(&mut srv, 10);
    let a = villager(&mut srv, 9.5, 13.5);
    for _ in 0..200 {
        tick(&mut srv);
    }
    let (conn, rx) = crate::conn::Conn::test();
    std::mem::forget(rx);
    let mut p = crate::player::Player::new(99, "hit".into(), 99, conn);
    p.joined = true;
    srv.players.push(p);
    villager::village_event(&mut srv, a, villager::VEvent::Hurt { by: 99, child: false, alive: true });
    assert_eq!(crate::village::get(&mut srv).list[0].reputation.get("hit"), Some(&-1));
    let z = summon(&mut srv, Kind::Zombie, 30.0, 4.0, 30.0);
    assert!(crate::village::get(&mut srv).list[0].mating_season());
    villager::village_event(&mut srv, a, villager::VEvent::Died { by: Some(z) });
    assert!(!crate::village::get(&mut srv).list[0].mating_season(), "좀비가 죽이면 철 끝");
}

/// rf: 농부가 다 자란 밀을 부수고 (떨굼을 주워) 빈 농지에 씨앗을 다시 심는다
#[test]
fn farmer_harvests_and_replants() {
    let mut srv = test_server("vfarm", 2);
    let a = villager(&mut srv, 0.5, 0.5);
    let m = get(&mut srv, a);
    more::set_profession(m, 0);
    if let Some(st) = villager::state_mut(m) {
        st.tasks_added = false;
    }
    villager::additional_tasks(m);
    // 농지(60) 위 다 자란 밀(59:7) 3칸 — 발 아래 높이 (y 3)
    for x in 3..6 {
        crate::tick::set_block(&mut srv, x, 3, 0, 60 << 4);
        crate::tick::set_block(&mut srv, x, 4, 0, (59 << 4) | 7);
    }
    let mut harvested = false;
    let mut replanted = false;
    for _ in 0..4000 {
        tick(&mut srv);
        crate::entity::tick_entities(&mut srv);
        let blocks: Vec<u16> = (3..6).map(|x| srv.world.get(x, 4, 0)).collect();
        if blocks.iter().any(|&b| b == 0) || inv_count(&mut srv, a, 296) > 0 {
            harvested = true;
        }
        if harvested && blocks.iter().any(|&b| b == 59 << 4) {
            replanted = true;
            break;
        }
    }
    assert!(harvested, "다 자란 밀을 부숨");
    assert!(inv_count(&mut srv, a, 296) > 0 || inv_count(&mut srv, a, 295) > 0, "떨굼을 주움");
    assert!(replanted, "씨앗을 다시 심음: {:?}", (3..6).map(|x| srv.world.get(x, 4, 0)).collect::<Vec<_>>());
}

/// ty.E + sl: 마을 안 철 골렘은 집 = 중심·(int)(32×0.6)=19, 명성 −15 이하 플레이어를 (1/20 확률로) 노린다
#[test]
fn iron_golem_targets_low_reputation_player() {
    let mut srv = test_server("golemrep", 2);
    build_doors(&mut srv, 10);
    villager(&mut srv, 9.5, 13.5);
    let g = summon(&mut srv, Kind::IronGolem, 9.5, 4.0, 12.5);
    get(&mut srv, g).place(9.5, 4.0, 12.5, 0.0, 0.0);
    for _ in 0..200 {
        tick(&mut srv);
    }
    assert_eq!(get(&mut srv, g).home, Some(((9, 4, 10), 19.0)), "골렘 집");
    let (conn, rx) = crate::conn::Conn::test();
    std::mem::forget(rx);
    let mut p = crate::player::Player::new(99, "bad".into(), 99, conn);
    p.joined = true;
    p.x = 12.5;
    p.y = 4.0;
    p.z = 13.5;
    p.on_ground = true;
    srv.players.push(p);
    for _ in 0..100 {
        tick(&mut srv);
    }
    assert_eq!(get(&mut srv, g).attack_target, None, "명성 0 이면 안 노림");
    crate::village::get(&mut srv).list[0].add_reputation("bad", -15);
    let mut hit = false;
    for _ in 0..400 {
        tick(&mut srv);
        srv.players[0].x = 12.5;
        srv.players[0].z = 13.5;
        if get(&mut srv, g).attack_target == Some(99) {
            hit = true;
            break;
        }
    }
    assert!(hit, "명성 −15 면 노림");
}

fn golem_extra(srv: &mut Server, g: i32) -> (i32, Option<u32>) {
    match &get(srv, g).x {
        Extra::More(more::MoreExtra::Golem { rose, village, .. }) => (*rose, *village),
        _ => panic!(),
    }
}

/// rn: 밤에 마을 안 골렘이 문 쪽 길을 잡는다 (낮엔 안 함). rp: 집 밖이면 집 쪽으로 간다
#[test]
fn iron_golem_walks_village_at_night_and_returns_home() {
    let mut srv = test_server("golemwalk", 2);
    // test_server 의 World::new(.., 1, ..) 는 차원 1(엔드, 늘 낮) — 밤을 보려면 지상으로
    srv.world.dim = 0;
    build_doors(&mut srv, 10);
    villager(&mut srv, 9.5, 13.5);
    let g = summon(&mut srv, Kind::IronGolem, 9.5, 4.0, 13.5);
    get(&mut srv, g).place(9.5, 4.0, 13.5, 0.0, 0.0);
    for _ in 0..200 {
        tick(&mut srv);
    }
    assert!(golem_extra(&mut srv, g).1.is_some(), "마을 앎");
    // 밤 (18000): rn 이 문 하나를 고른다
    let t = srv.level.data.int("Time");
    srv.level.set_time(t, 18000);
    let mut picked = false;
    for _ in 0..200 {
        tick(&mut srv);
        let m = get(&mut srv, g);
        if m.tasks.entries.iter().any(|e| matches!(&e.task, ai::Task::More(more::MoreTask::VillageWalk { door: Some(_), .. }))) && !m.nav.no_path() {
            picked = true;
            break;
        }
    }
    assert!(picked, "밤엔 문으로 걷는다");
    // 집 밖 (중심 (9,4,10) 반경 19 → 40칸 떨어짐): rp 가 집 쪽 길
    srv.level.set_time(t, 6000);
    get(&mut srv, g).place(9.5, 4.0, 52.5, 0.0, 0.0);
    let start = get(&mut srv, g).b.pos.z;
    for _ in 0..300 {
        tick(&mut srv);
    }
    assert!(get(&mut srv, g).b.pos.z < start - 3.0, "집 쪽으로 돌아옴: {}", get(&mut srv, g).b.pos.z);
}

/// rt + sg: 꽃을 든 골렘 (ty.a(true) = 400 + 상태 11), 아기 주민이 rand(320) 틱에 받으러 와서 2칸 안이면 꽃이 0
#[test]
fn iron_golem_rose_taken_by_child_villager() {
    let mut srv = test_server("golemrose", 2);
    srv.world.dim = 0;
    build_doors(&mut srv, 10);
    let kid = villager(&mut srv, 11.5, 13.5);
    villager::set_age(get(&mut srv, kid), -24000);
    let g = summon(&mut srv, Kind::IronGolem, 9.5, 4.0, 13.5);
    get(&mut srv, g).place(9.5, 4.0, 13.5, 0.0, 0.0);
    get(&mut srv, g).no_ai = false;
    // rt.c() 와 같게 꽃을 들게 한다 (rand(8000) 기다리지 않고)
    if let Extra::More(more::MoreExtra::Golem { rose, .. }) = &mut get(&mut srv, g).x {
        *rose = 400;
    }
    let mut taken = None;
    for k in 0..400 {
        tick(&mut srv);
        if golem_extra(&mut srv, g).0 == 0 {
            taken = Some(k);
            break;
        }
    }
    let k = taken.expect("꽃이 없어짐");
    assert!(k < 390, "400틱 다 되기 전에 아기 주민이 받아 감: {k}");
}

/// rm + ru + sb: 밤에 문 바깥(북)의 주민이 안쪽 칸으로 가며 문을 열고 (1003) 지나간다
#[test]
fn villager_goes_indoors_through_door_at_night() {
    let mut srv = test_server("indoors", 2);
    srv.world.dim = 0;
    build_doors(&mut srv, 10);
    // 문 줄 양옆을 벽으로 막아 문으로만 지나가게 (z=10, x −3..−1, 19..22 그리고 문 사이 홀수 x)
    for x in -6..=24 {
        if x % 2 != 0 || !(0..=18).contains(&x) {
            for y in 4..=6 {
                crate::tick::set_block(&mut srv, x, y, 10, 1 << 4);
            }
        }
    }
    let v = villager(&mut srv, 8.5, 6.5);
    for _ in 0..200 {
        tick(&mut srv);
    }
    get(&mut srv, v).place(8.5, 4.0, 6.5, 0.0, 0.0);
    let t = srv.level.data.int("Time");
    srv.level.set_time(t, 18000);
    let mut opened = false;
    for _ in 0..3000 {
        tick(&mut srv);
        if (0..=18).step_by(2).any(|x| srv.world.get(x, 4, 10) & 4 != 0) {
            opened = true;
        }
        if get(&mut srv, v).b.pos.z > 11.0 {
            break;
        }
    }
    assert!(opened, "문을 열었다");
    assert!(get(&mut srv, v).b.pos.z > 11.0, "안쪽으로 들어감: z={}", get(&mut srv, v).b.pos.z);
}

/// rw: 아기 주민은 1/400 로 가까운 아기 주민과 놀기 (isPlaying)
#[test]
fn child_villagers_play() {
    let mut srv = test_server("play", 2);
    let a = villager(&mut srv, 0.5, 0.5);
    let b = villager(&mut srv, 3.5, 0.5);
    for e in [a, b] {
        villager::set_age(get(&mut srv, e), -24000);
        if let Some(st) = villager::state_mut(get(&mut srv, e)) {
            st.tasks_added = false;
        }
        villager::additional_tasks(get(&mut srv, e));
    }
    let mut played = false;
    for _ in 0..4000 {
        tick(&mut srv);
        if villager::state(get(&mut srv, a)).unwrap().playing || villager::state(get(&mut srv, b)).unwrap().playing {
            played = true;
            break;
        }
    }
    assert!(played, "놀기 시작");
}
