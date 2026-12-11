//! 엔더맨 (vo) 시험: 쳐다보기 판정, 쳐다본 사람에게 화내기, 블록 집기·놓기, 순간이동 난수, 갑옷 무시 피해 순간이동.

use super::super::living::{attack_from, tick_one, Source};
use super::super::phys::{Aabb, DVec3};
use super::super::rand::JRand;
use super::super::{Ctx, Ent, Extra, Fx, Kind, Mob};
use super::*;
use crate::gen::FlatGen;
use crate::world::World;

fn world(tag: &str) -> World {
    let dir = crate::scratch().join(format!("ender-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut w = World::new(&dir, 0, Box::new(FlatGen::classic()));
    for cx in -3..=3 {
        for cz in -3..=3 {
            w.load_chunk(cx, cz);
        }
    }
    w
}

fn player(x: f64, y: f64, z: f64, yaw: f32, pitch: f32) -> Ent {
    Ent {
        eid: 1,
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
        yaw,
        pitch,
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

fn ctx<'a>(w: &'a World, ents: &'a [Ent]) -> Ctx<'a> {
    Ctx { w, ents, tick: 0, day_time: 18000, raining: false, difficulty: 2, griefing: true, mob_loot: true, cramming: 0, sky_sub: super::super::sky_subtracted(18000, 0.0, 0.0) }
}

fn ender(seed: i64) -> Mob {
    let mut m = Mob::new(Kind::Enderman, 0.5, 4.0, 0.5, seed);
    m.eid = 7;
    m.place(0.5, 4.0, 0.5, 0.0, 0.0);
    m
}

fn carried_of(m: &Mob) -> u16 {
    match m.x {
        Extra::Enderman { carried, .. } => carried,
        _ => 0,
    }
}

#[test]
fn stare_needs_look_and_no_pumpkin() {
    let w = world("look");
    // 남쪽 5 칸에서 북쪽(yaw 180)을 보면 엔더맨 가운데(발 + 1.45)를 본다: 1 − 0.025/5 = 0.995 보다 가깝다
    let p = player(0.5, 4.0, 5.5, 180.0, 2.0);
    let ents = [p.clone()];
    let c = ctx(&w, &ents);
    let mut m = ender(1);
    assert!(stared_at(&mut m, &c, &p), "쳐다봄");
    let mut away = p.clone();
    away.yaw = 90.0;
    assert!(!stared_at(&mut m, &c, &away), "딴 데 봄");
    let mut tilt = p.clone();
    tilt.pitch = 10.0;
    assert!(!stared_at(&mut m, &c, &tilt), "8° 넘게 빗나감 (cos 8° < 0.995)");
    let mut pk = p.clone();
    pk.pumpkin = true;
    assert!(!stared_at(&mut m, &c, &pk), "호박 투구");
}

#[test]
fn stare_angers_after_five_ticks() {
    let w = world("anger");
    let p = player(0.5, 4.0, 5.5, 180.0, 2.0);
    let ents = [p];
    let c = ctx(&w, &ents);
    let mut m = ender(3);
    let mut rng = JRand::new(5);
    let mut fx: Vec<Fx> = Vec::new();
    let mut at = None;
    for t in 0..60 {
        let mut f = Vec::new();
        tick_one(&mut m, &c, false, &mut rng, &mut f);
        let stare = f.iter().any(|e| matches!(e, Fx::Sound { name: "mob.endermen.stare", .. }));
        fx.extend(f);
        if stare {
            at = Some(t);
            break;
        }
    }
    assert!(at.is_some(), "쳐다보면 stare 소리");
    assert_eq!(m.attack_target, Some(1), "대상 = 쳐다본 사람");
    assert!(matches!(m.x, Extra::Enderman { screaming: true, bm: true, .. }), "소리침 + bm");
    // 속도 0.3 + 0.15 (Attacking speed boost, 연산 0)
    assert!((m.attrs.speed - 0.45).abs() < 1e-6, "속도 {}", m.attrs.speed);
}

#[test]
fn no_anger_without_stare() {
    let w = world("calm");
    let p = player(0.5, 4.0, 5.5, 0.0, 0.0); // 등을 돌림
    let ents = [p];
    let c = ctx(&w, &ents);
    let mut m = ender(3);
    let mut rng = JRand::new(5);
    for _ in 0..60 {
        let mut f = Vec::new();
        tick_one(&mut m, &c, false, &mut rng, &mut f);
        assert!(!f.iter().any(|e| matches!(e, Fx::Sound { name: "mob.endermen.stare", .. })));
    }
    assert_eq!(m.attack_target, None);
}

#[test]
fn take_picks_carriable_block() {
    let mut w = world("take");
    // 엔더맨 둘레 x −2..2, y 4..7, z −2..2 를 흙으로 (vo.c 는 발 높이부터 3 칸 위까지만 본다)
    for x in -2..=2 {
        for y in 4..7 {
            for z in -2..=2 {
                w.set(x, y, z, 3 << 4);
            }
        }
    }
    let c = ctx(&w, &[]);
    let mut m = ender(9);
    let mut fx = Vec::new();
    take_update(&mut m, &c, &mut fx);
    assert_eq!(carried_of(&m), 3 << 4, "흙을 듦");
    assert!(matches!(fx.as_slice(), [Fx::SetBlock { state: 0, .. }]), "그 자리는 공기");
    // 이미 들고 있으면 a() 거짓
    for _ in 0..200 {
        assert!(!take_should(&mut m, &c));
    }
    // 돌은 못 든다
    let mut w2 = world("take2");
    for x in -2..=2 {
        for y in 4..7 {
            for z in -2..=2 {
                w2.set(x, y, z, 1 << 4);
            }
        }
    }
    let c2 = ctx(&w2, &[]);
    let mut m2 = ender(9);
    let mut fx2 = Vec::new();
    take_update(&mut m2, &c2, &mut fx2);
    assert_eq!(carried_of(&m2), 0);
    assert!(fx2.is_empty());
}

#[test]
fn place_only_on_full_cube_into_air() {
    let w = world("place");
    let c = ctx(&w, &[]);
    let mut ok = 0;
    for seed in 0..80 {
        let mut m = ender(seed);
        if let Extra::Enderman { carried, .. } = &mut m.x {
            *carried = (12 << 4) | 0; // 모래
        }
        let mut fx = Vec::new();
        place_update(&mut m, &c, &mut fx);
        if let [Fx::SetBlock { y, state, .. }] = fx.as_slice() {
            // 평지 맨 위 풀은 y 3 — 놓이는 곳은 y 4 뿐 (y 5 는 아래가 공기)
            assert_eq!(*y, 4);
            assert_eq!(*state, 12 << 4);
            assert_eq!(carried_of(&m), 0);
            ok += 1;
        } else {
            assert_eq!(carried_of(&m), 12 << 4);
        }
    }
    // y 는 floor(4 + r·2): 절반쯤 4
    assert!((20..=60).contains(&ok), "놓은 수 {ok}");
}

#[test]
fn teleport_eats_particle_rand() {
    let w = world("tp");
    let c = ctx(&w, &[]);
    let mut m = ender(4);
    let mut fx = Vec::new();
    let before = m.rng.clone();
    assert!(super::super::living::teleport_to(&mut m, &c, 3.5, 4.0, 3.5, &mut fx), "평지 위는 된다");
    let mut want = before;
    for _ in 0..128 {
        for _ in 0..3 {
            want.next_float();
        }
        for _ in 0..3 {
            want.next_double();
        }
    }
    assert_eq!(m.rng.next_int_n(1 << 30), want.next_int_n(1 << 30), "입자 128 개 몫 난수");
    assert!((m.b.pos.x - 3.5).abs() < 1e-9 && (m.b.pos.y - 4.0).abs() < 1e-9);
}

#[test]
fn unblockable_damage_teleports_nine_in_ten() {
    let mut n = 0;
    for seed in 0..200 {
        let mut m = ender(seed);
        let mut fx = Vec::new();
        attack_from(&mut m, Source::Drown, 1.0, None, true, &mut fx);
        if matches!(m.x, Extra::Enderman { tp: true, .. }) {
            n += 1;
        }
        assert!(matches!(m.x, Extra::Enderman { screaming: true, bm: false, .. }), "맞으면 소리침, 물은 bm 아님");
    }
    assert!((165..=195).contains(&n), "9/10: {n}");
    // 플레이어가 직접 때리면 bm, 갑옷 무시 아니라 순간이동 없음
    let mut m = ender(1);
    let mut fx = Vec::new();
    attack_from(&mut m, Source::Player { eid: 1 }, 1.0, None, true, &mut fx);
    assert!(matches!(m.x, Extra::Enderman { bm: true, tp: false, .. }));
}
