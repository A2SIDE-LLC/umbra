//! 몹 단위 시험: 평지 세계에 몹 하나를 놓고 결정적 씨앗으로 틱을 돌린다 (서버 없이).

use super::living::{attack_from, tick_one, Source};
use super::rand::JRand;
use super::{player_ent, Ctx, Ent, Extra, Fx, Kind, Mob};
use super::phys::{Aabb, DVec3};
use crate::gen::FlatGen;
use crate::world::World;

fn world(tag: &str) -> World {
    let dir = crate::scratch().join(format!("mob-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut w = World::new(&dir, 0, Box::new(FlatGen::classic()));
    for cx in -3..=3 {
        for cz in -3..=3 {
            w.load_chunk(cx, cz);
        }
    }
    w
}

fn player(eid: i32, x: f64, y: f64, z: f64) -> Ent {
    Ent {
        eid,
        player: true,
        kind: None,
        pos: DVec3::new(x, y, z),
        bb: Aabb::new(x - 0.3, y, z - 0.3, x + 0.3, y + 1.8, z + 0.3),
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
    }
}

fn ctx<'a>(w: &'a World, ents: &'a [Ent], day_time: i64) -> Ctx<'a> {
    Ctx { w, ents, tick: 0, day_time, raining: false, difficulty: 2, griefing: true, mob_loot: true, cramming: 0, sky_sub: super::sky_subtracted(day_time, 0.0, 0.0) }
}

fn mob(kind: Kind, x: f64, y: f64, z: f64, seed: i64) -> Mob {
    let mut m = Mob::new(kind, x, y, z, seed);
    m.eid = 7;
    m.place(x, y, z, 0.0, 0.0);
    m
}

fn run(m: &mut Mob, c: &Ctx, n: usize) -> Vec<Fx> {
    let mut rng = JRand::new(99);
    let mut all = Vec::new();
    for _ in 0..n {
        let mut fx = Vec::new();
        tick_one(m, c, false, &mut rng, &mut fx);
        all.extend(fx);
        if m.removed {
            break;
        }
    }
    all
}

#[test]
fn falls_and_lands_on_grass() {
    let w = world("fall");
    let c = ctx(&w, &[], 18000);
    let mut m = mob(Kind::Pig, 0.5, 10.0, 0.5, 1);
    run(&mut m, &c, 60);
    assert!((m.b.pos.y - 4.0).abs() < 1e-9 && m.b.on_ground, "땅 위 y {}", m.b.pos.y);
    // 6 칸 떨어짐 → 피해 ceil(6 - 3) = 3 (돼지 10 → 7)
    assert!((m.health - 7.0).abs() < 1e-6, "낙하 피해 체력 {}", m.health);
}

#[test]
fn wander_is_deterministic_and_stays_on_ground() {
    let w = world("wander");
    // 32 칸 안에 플레이어가 없으면 entityAge 가 100 을 넘어 rz 가 멈춘다 (정품)
    let ents = vec![player(1, 20.5, 4.0, 0.5)];
    let c = ctx(&w, &ents, 18000);
    let mut a = mob(Kind::Cow, 0.5, 4.0, 0.5, 42);
    let mut b = mob(Kind::Cow, 0.5, 4.0, 0.5, 42);
    run(&mut a, &c, 600);
    run(&mut b, &c, 600);
    assert_eq!(a.b.pos, b.b.pos, "같은 씨앗 같은 결과");
    let moved = ((a.b.pos.x - 0.5).powi(2) + (a.b.pos.z - 0.5).powi(2)).sqrt();
    eprintln!("[수치] 소 600틱 배회 거리 {moved:.3}, 위치 {:?}", a.b.pos);
    assert!(moved > 1.0, "돌아다녀야 함 {moved}");
    assert!((a.b.pos.y - 4.0).abs() < 1e-9);
    let c0 = ctx(&w, &[], 18000);
    let mut lone = mob(Kind::Cow, 0.5, 4.0, 0.5, 42);
    run(&mut lone, &c0, 600);
    assert_eq!((lone.b.pos.x, lone.b.pos.z), (0.5, 0.5), "멀리 아무도 없으면 안 돌아다님");
}

#[test]
fn zombie_chases_and_hits_player() {
    let w = world("chase");
    let ents = vec![player(1, 8.5, 4.0, 0.5)];
    let c = ctx(&w, &ents, 18000);
    let mut m = mob(Kind::Zombie, 0.5, 4.0, 0.5, 3);
    let fx = run(&mut m, &c, 200);
    assert_eq!(m.attack_target, Some(1), "플레이어를 노림");
    let d = (m.b.pos.x - 8.5).abs();
    let hits = fx.iter().filter(|f| matches!(f, Fx::Attack { target: 1, .. })).count();
    eprintln!("[수치] 좀비 200틱: 남은 거리 {d:.3}, 때린 횟수 {hits}");
    assert!(d < 1.5, "다가감 {d}");
    // 근접 공격 쿨다운 20 틱
    assert!(hits >= 3, "때림 {hits}");
}

#[test]
fn creeper_swells_and_explodes() {
    let w = world("creeper");
    let ents = vec![player(1, 2.5, 4.0, 0.5)];
    let c = ctx(&w, &ents, 18000);
    let mut m = mob(Kind::Creeper, 0.5, 4.0, 0.5, 5);
    let fx = run(&mut m, &c, 200);
    let t = m.ticks;
    let ex = fx.iter().find_map(|f| match f {
        Fx::Explode { power, grief, .. } => Some((*power, *grief)),
        _ => None,
    });
    eprintln!("[수치] 크리퍼 폭발 틱 {t}, 폭발 {ex:?}");
    assert_eq!(ex, Some((3.0, true)));
    assert!(m.removed);
    // 퓨즈 30 틱 + 대상 찾기·다가가기
    assert!(t >= 30, "{t}");
    assert!(fx.iter().any(|f| matches!(f, Fx::Sound { name: "creeper.primed", .. })));
}

#[test]
fn zombie_burns_in_daylight_but_not_at_night() {
    let w = world("sun");
    let c = ctx(&w, &[], 6000);
    let mut m = mob(Kind::Zombie, 0.5, 4.0, 0.5, 11);
    run(&mut m, &c, 200);
    assert!(m.fire > 0 || m.health < 20.0, "낮엔 탄다 (불 {}, 체력 {})", m.fire, m.health);
    let c = ctx(&w, &[], 18000);
    let mut m = mob(Kind::Zombie, 0.5, 4.0, 0.5, 11);
    run(&mut m, &c, 200);
    assert!(m.fire <= 0, "밤엔 안 탐 (불 밖 i = −X) {}", m.fire);
    // 아기 좀비는 안 탄다
    let c = ctx(&w, &[], 6000);
    let mut m = mob(Kind::Zombie, 0.5, 4.0, 0.5, 11);
    if let Extra::Zombie { child, .. } = &mut m.x {
        *child = true;
    }
    run(&mut m, &c, 200);
    assert!(m.fire <= 0, "아기 좀비 {}", m.fire);
}

#[test]
fn hurt_invulnerability_knockback_and_death_drops() {
    let mut m = mob(Kind::Cow, 0.5, 4.0, 0.5, 2);
    let mut fx = Vec::new();
    let from = Some(DVec3::new(-0.5, 4.0, 0.5));
    assert!(attack_from(&mut m, Source::Player { eid: 1 }, 4.0, from, true, &mut fx));
    assert_eq!(m.health, 6.0);
    assert_eq!((m.hurt_time, m.hurt_resist, m.recently_hit), (10, 20, 100));
    assert!(m.b.vel.x > 0.39 && (m.b.vel.y - 0.4f32 as f64).abs() < 1e-9, "넉백 {:?}", m.b.vel);
    assert!(fx.iter().any(|f| matches!(f, Fx::Status { status: 2, .. })));
    // 무적 시간 안: 더 약한 피해는 막힘, 더 센 피해는 차이만
    assert!(!attack_from(&mut m, Source::Player { eid: 1 }, 3.0, from, true, &mut fx));
    assert!(attack_from(&mut m, Source::Player { eid: 1 }, 6.0, from, true, &mut fx));
    assert_eq!(m.health, 4.0);
    m.hurt_resist = 0;
    let mut fx = Vec::new();
    assert!(attack_from(&mut m, Source::Player { eid: 1 }, 10.0, from, true, &mut fx));
    assert_eq!(m.health, 0.0);
    assert!(fx.iter().any(|f| matches!(f, Fx::Status { status: 3, .. })));
    let beef = fx.iter().filter(|f| matches!(f, Fx::Drop { item, .. } if item.id == 363)).count();
    assert!((1..=3).contains(&beef), "소고기 1..3 개: {beef}");
}

#[test]
fn zombie_armor_reduces_damage() {
    let mut m = mob(Kind::Zombie, 0.5, 4.0, 0.5, 2);
    let mut fx = Vec::new();
    attack_from(&mut m, Source::Player { eid: 1 }, 5.0, None, true, &mut fx);
    // 갑옷 2 → 5 × 23/25
    assert!((m.health - (20.0 - 5.0 * 23.0 / 25.0)).abs() < 1e-5, "{}", m.health);
}

#[test]
fn save_roundtrip_keeps_unknown_tags() {
    let mut m = mob(Kind::Sheep, 3.25, 4.0, -7.5, 9);
    if let Extra::Animal(a) = &mut m.x {
        a.color = 14;
        a.sheared = true;
        a.age = -1200;
    }
    m.health = 5.5;
    m.yaw = 33.0;
    m.nbt_extra.set("Attributes", crate::nbt::Tag::List(10, vec![]));
    m.nbt_extra.set("SomethingNew", crate::nbt::Tag::Int(77));
    let t = super::store::write(&m);
    assert_eq!(t.str("id"), "Sheep");
    let r = super::store::read(&t, 1).expect("다시 읽기");
    assert_eq!(r.b.pos, m.b.pos);
    assert_eq!(r.health, 5.5);
    assert_eq!(r.uuid, m.uuid);
    assert_eq!(r.yaw, 33.0);
    match &r.x {
        Extra::Animal(a) => assert_eq!((a.color, a.sheared, a.age), (14, true, -1200)),
        _ => panic!(),
    }
    assert!(r.child());
    assert_eq!(r.nbt_extra.int("SomethingNew"), 77);
    // 정품 저장에서 온 몹 (Health 가 short, HealF 없음)
    let mut v = crate::nbt::Compound::new();
    v.set("id", crate::nbt::Tag::Str("Creeper".into()));
    v.set("Pos", crate::nbt::Tag::doubles(&[1.5, 70.0, 2.5]));
    v.set("Health", crate::nbt::Tag::Short(12));
    v.set("Fuse", crate::nbt::Tag::Short(40));
    let c = super::store::read(&v, 1).unwrap();
    assert_eq!(c.health, 12.0);
    assert!(matches!(c.x, Extra::Creeper { fuse: 40, .. }));
    assert!(super::store::read(&{
        let mut x = crate::nbt::Compound::new();
        x.set("id", crate::nbt::Tag::Str("Villager".into()));
        x
    }, 1).is_none(), "모르는 엔티티는 몹 목록에 안 들어감");
}

#[test]
fn slime_splits_on_death() {
    let w = world("slime");
    let c = ctx(&w, &[], 18000);
    let mut m = mob(Kind::Slime, 0.5, 4.0, 0.5, 4);
    m.set_slime_size(4);
    assert_eq!(m.health, 16.0);
    let mut fx = Vec::new();
    attack_from(&mut m, Source::Player { eid: 1 }, 100.0, None, true, &mut fx);
    let fx = run(&mut m, &c, 25);
    let kids: Vec<i32> = fx.iter().filter_map(|f| match f {
        Fx::Spawn(s) => Some(s.slime_size()),
        _ => None,
    }).collect();
    eprintln!("[수치] 큰 슬라임(4) 죽음 → 작은 슬라임 {kids:?}");
    assert!((2..=4).contains(&kids.len()) && kids.iter().all(|&s| s == 2));
}

#[test]
fn tracker_spawn_packet_layout() {
    let mut m = mob(Kind::Zombie, 1.5, 4.0, -2.25, 1);
    m.eid = 300;
    m.yaw = 90.0;
    m.head_yaw = 90.0;
    let o = super::track::spawn_packet(&m);
    let b = &o.0;
    // 0x0F, varint eid(300 = AC 02), type 54
    assert_eq!(&b[..4], &[0x0F, 0xAC, 0x02, 54]);
    let x = i32::from_be_bytes(b[4..8].try_into().unwrap());
    let z = i32::from_be_bytes(b[12..16].try_into().unwrap());
    assert_eq!((x, z), (48, -72));
    assert_eq!(b[16] as i8, 64, "yaw 90° = 64");
    assert_eq!(*b.last().unwrap(), 0x7F, "메타데이터 끝");
}

#[test]
fn natural_spawn_place_rules() {
    let w = world("rules");
    let c = ctx(&w, &[], 18000);
    assert!(super::spawn::can_spawn_at(&c, 0, 4, 0), "잔디 위");
    assert!(!super::spawn::can_spawn_at(&c, 0, 3, 0), "블록 속");
    assert!(!super::spawn::can_spawn_at(&c, 0, 6, 0), "공중");
    // 동물: 잔디 + 빛 > 8 (밤에도 하늘빛 15 는 뺌 없이 본다)
    let mut cow = mob(Kind::Cow, 0.5, 4.0, 0.5, 1);
    let env = super::spawn::SpawnEnv { flat: false, seed: 0 };
    assert!(super::spawn::can_spawn_here(&mut cow, &c, &env));
    // 좀비: 하늘빛 15 > rand(32) 가 자주 → 밝은 평지 한낮엔 거의 못 남
    let cd = ctx(&w, &[], 6000);
    let ok = (0..200).filter(|&s| {
        let mut z = mob(Kind::Zombie, 0.5, 4.0, 0.5, s);
        super::spawn::can_spawn_here(&mut z, &cd, &env)
    }).count();
    assert_eq!(ok, 0, "낮 평지 좀비 스폰 {ok}/200");
    assert_eq!(super::spawn::clamped_difficulty(2, 0, 0, 1.0), 0.0);
    assert!(super::spawn::clamped_difficulty(3, 2_000_000, 3_600_000, 1.0) > 0.9);
    let _ = player_ent;
}

#[test]
fn big_slime_hurts_touching_player_small_does_not() {
    let w = world("slimehit");
    let ents = vec![player(1, 1.3, 4.0, 0.5)];
    let c = ctx(&w, &ents, 18000);
    let mut big = mob(Kind::Slime, 0.5, 4.0, 0.5, 8);
    big.set_slime_size(2);
    let fx = run(&mut big, &c, 40);
    let hits: Vec<f32> = fx.iter().filter_map(|f| match f {
        Fx::Attack { target: 1, damage, .. } => Some(*damage),
        _ => None,
    }).collect();
    assert!(!hits.is_empty() && hits.iter().all(|&d| d == 2.0), "크기 2 = 피해 2: {hits:?}");
    let mut small = mob(Kind::Slime, 0.5, 4.0, 0.5, 8);
    small.set_slime_size(1);
    let fx = run(&mut small, &c, 40);
    assert!(!fx.iter().any(|f| matches!(f, Fx::Attack { .. })), "크기 1 은 안 때림");
}

/// pk.d moveEntity 끝: isFlammableWithin(불 51·용암 10/11) → f(1) inFire, 안 젖었으면 i++ 해서 0 이면 e(8)
#[test]
fn zombie_catches_fire_standing_in_fire_block() {
    let mut w = world("infire");
    let mut m = mob(Kind::Zombie, 0.5, 4.0, 0.5, 21);
    // 불 밖에서 한 틱: i ≤ 0 → −X (몹 X = 1)
    run(&mut m, &ctx(&w, &[], 18000), 1);
    eprintln!("[수치] 불 밖 1틱: fire {} (정품 −X = −1)", m.fire);
    w.set(0, 4, 0, 51 << 4);
    let c = ctx(&w, &[], 18000);
    m.meta_dirty = false;
    run(&mut m, &c, 1);
    eprintln!("[수치] 불 블록 1틱: fire {} health {} meta_dirty {}", m.fire, m.health, m.meta_dirty);
    assert_eq!(m.fire, 160, "e(8) = 8 × 20");
    assert!(m.health < 20.0, "inFire 1 피해 (갑옷 2 → 0.92) {}", m.health);
    run(&mut m, &c, 1);
    assert!(m.meta_dirty, "다음 틱 pk.K b(0, i > 0) 로 불 깃발이 나감");
    let mut o = crate::proto::Out::id(0x1C);
    super::track::write_meta(&mut o, &m);
    assert_eq!(o.0[2] & 1, 1, "메타 0 bit0 불 (id 0x1C 한 바이트 → 0 칸 머리 → 값)");
}

/// 불 블록 밖에서는 i ≤ 0 이면 −X(=1), 불에 안 타는 몹(블레이즈 ab)은 불 깃발은 서고 피해는 없음
#[test]
fn fire_immune_mob_in_fire_block_takes_no_damage() {
    let mut w = world("infire-blaze");
    let mut m = mob(Kind::Blaze, 0.5, 4.0, 0.5, 22);
    run(&mut m, &ctx(&w, &[], 18000), 1);
    w.set(0, 4, 0, 51 << 4);
    let c = ctx(&w, &[], 18000);
    run(&mut m, &c, 1);
    eprintln!("[수치] 블레이즈 불 블록 1틱: fire {} health {}", m.fire, m.health);
    assert_eq!(m.fire, 160);
    assert_eq!(m.health, m.max_health());
}

/// 틱 밖에서 붙은 불 (불 화살·화염 속성·번개) 도 다음 틱 pk.K 에서 깃발이 나간다
#[test]
fn external_set_fire_syncs_flag_next_tick() {
    let w = world("extfire");
    let c = ctx(&w, &[], 18000);
    let mut m = mob(Kind::Cow, 0.5, 4.0, 0.5, 23);
    run(&mut m, &c, 2);
    m.meta_dirty = false;
    m.fire = 99;
    run(&mut m, &c, 1);
    assert!(m.meta_dirty, "불 깃발 바뀜");
}
