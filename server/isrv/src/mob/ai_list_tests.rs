//! 몹 생성자 작업 목록 대조 (c1101-mobai): 정품 생성자의 `this.i.a(p, new …)` / `this.bi.a(p, new …)` 순서·우선순위 그대로인지.
//! 표의 이름은 isrv Task 이름. 정품 클래스는 옆 주석.

use super::{Kind, Mob};

fn sig(list: &super::ai::TaskList) -> Vec<String> {
    list.entries
        .iter()
        .map(|e| {
            let d = format!("{:?}", e.task);
            // "More(Avoid { … })" → "More(Avoid", "Melee { … }" → "Melee"
            let end = d.find([' ', '{', ',', ')']).unwrap_or(d.len());
            format!("{} {}", e.pri, &d[..end])
        })
        .collect()
}

fn lists(k: Kind) -> (Vec<String>, Vec<String>) {
    let m = Mob::new(k, 0.0, 4.0, 0.0, 1);
    (sig(&m.tasks), sig(&m.targets))
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

#[test]
fn 좀비_we_작업_목록() {
    let (t, g) = lists(Kind::Zombie);
    // we: ra, rl(wn), rp, rz, ri, ry, (n) rl(wi), rl(ty), rn
    assert_eq!(t, s(&["0 Swim", "2 Melee", "5 Villager(Restrict", "7 Wander", "8 Watch", "8 LookIdle", "4 Melee", "4 Melee", "6 More(VillageWalk"]));
    // sm(vw 제외), sp(wn), sp(wi, 안 보여도), sp(ty)
    assert_eq!(g, s(&["1 HurtBy", "2 Nearest", "2 Nearest", "2 Nearest"]));
}

#[test]
fn 스켈레톤_크리퍼_거미_슬라임_목록() {
    let (t, g) = lists(Kind::Skeleton);
    // wa: ra, sc, qz, qs(ua), rz, ri, ry + setCombatTask 가 끝에 4 번
    assert_eq!(&t[..7], &s(&["1 Swim", "2 RestrictSun", "3 FleeSun", "3 More(Avoid", "4 Wander", "6 Watch", "6 LookIdle"])[..]);
    assert_eq!(g, s(&["1 HurtBy", "2 Nearest", "3 Nearest"]));
    let (t, g) = lists(Kind::Creeper);
    assert_eq!(t, s(&["1 Swim", "2 CreeperSwell", "3 More(Avoid", "4 Melee", "5 Wander", "6 Watch", "6 LookIdle"]));
    assert_eq!(g, s(&["1 Nearest", "2 HurtBy"]));
    for k in [Kind::Spider, Kind::CaveSpider] {
        let (t, g) = lists(k);
        assert_eq!(t, s(&["1 Swim", "3 Leap", "4 Melee", "4 Melee", "5 Wander", "6 Watch", "6 LookIdle"]), "{k:?}");
        assert_eq!(g, s(&["1 HurtBy", "2 Nearest", "3 Nearest"]), "{k:?}");
    }
    let (_, g) = lists(Kind::Slime);
    // wb: so, sn(ty)
    assert_eq!(g, s(&["1 NearestPlayer", "3 NearestPlayer"]));
}

#[test]
fn 토끼_유혹_세_가지() {
    let m = Mob::new(Kind::Rabbit, 0.0, 4.0, 0.0, 1);
    let items: Vec<i16> = m
        .tasks
        .entries
        .iter()
        .filter_map(|e| match e.task {
            super::ai::Task::Tempt { item, speed, .. } if e.pri == 2 && speed == 1.0 => Some(item),
            _ => None,
        })
        .collect();
    // tu: sh(carrot), sh(golden_carrot), sh(yellow_flower)
    assert_eq!(items, vec![391, 396, 37]);
}

#[test]
fn 마녀_대상은_보이는_플레이어() {
    let m = Mob::new(Kind::Witch, 0.0, 4.0, 0.0, 1);
    let sight = m.targets.entries.iter().find_map(|e| match &e.task {
        super::ai::Task::Nearest { check_sight, .. } if e.pri == 2 => Some(*check_sight),
        _ => None,
    });
    // wd: sp(wn, true)
    assert_eq!(sight, Some(true));
}

#[test]
fn 주민_10번은_몹_보기() {
    let (t, _) = lists(Kind::Villager);
    assert!(t.contains(&"10 More(WatchLiving".to_string()), "{t:?}");
}

/// 좀비가 플레이어 없이 주민만 있으면 sp(wi, false) 로 주민을 노리고 rl(wi) 로 쫓아간다 (we.n)
#[test]
fn 좀비가_주민을_노린다() {
    use super::living::tick_one;
    use super::phys::{Aabb, DVec3};
    use super::rand::JRand;
    use super::{Ctx, Ent};
    let dir = crate::scratch().join(format!("mob-zvill-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut w = crate::world::World::new(&dir, 0, Box::new(crate::gen::FlatGen::classic()));
    for cx in -2..=2 {
        for cz in -2..=2 {
            w.load_chunk(cx, cz);
        }
    }
    let (x, y, z) = (6.5, 4.0, 0.5);
    let vill = Ent {
        eid: 3,
        player: false,
        kind: Some(Kind::Villager),
        pos: DVec3::new(x, y, z),
        bb: Aabb::new(x - 0.3, y, z - 0.3, x + 0.3, y + 1.95, z + 0.3),
        eye: 1.62,
        alive: true,
        invulnerable: false,
        held: None,
        child: false,
        in_love: false,
        sneaking: false,
        yaw: 0.0,
        pitch: 0.0,
        width: 0.6,
        target: None,
        tame: None,
        rose: 0,
        color: 0,
        pumpkin: false,
        gold_armor: false,
        uuid: 0,
        player_spawned: false,
        swimming: false,
    };
    let ents = vec![vill];
    let c = Ctx { w: &w, ents: &ents, tick: 0, day_time: 18000, raining: false, difficulty: 2, griefing: true, mob_loot: true, cramming: 0, sky_sub: super::sky_subtracted(18000, 0.0, 0.0) };
    let mut m = Mob::new(Kind::Zombie, 0.5, 4.0, 0.5, 5);
    m.eid = 7;
    m.place(0.5, 4.0, 0.5, 0.0, 0.0);
    let mut rng = JRand::new(99);
    let start = m.b.pos.x;
    for _ in 0..200 {
        let mut fx = Vec::new();
        tick_one(&mut m, &c, false, &mut rng, &mut fx);
    }
    assert_eq!(m.attack_target, Some(3), "주민을 대상으로");
    assert!(m.b.pos.x > start + 3.0, "주민 쪽으로 감 x {}", m.b.pos.x);
}
