//! rs-boss 단위 시험: 가디언·엘더(레이저·가시·저주·떨굼), 위더(무적 폭발·면역·머리 사격·블록 부수기).

use super::living::{attack_from, Source};
use super::phys::{Aabb, DVec3};
use super::rand::JRand;
use super::{Ctx, Ent, Extra, Fx, Kind, Mob};
use crate::gen::FlatGen;
use crate::world::World;

fn world(tag: &str) -> World {
    let dir = crate::scratch().join(format!("boss-{tag}-{}", std::process::id()));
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

fn ctx<'a>(w: &'a World, ents: &'a [Ent], difficulty: u8) -> Ctx<'a> {
    Ctx { w, ents, tick: 0, day_time: 1000, raining: false, difficulty, griefing: true, mob_loot: true, cramming: 0, sky_sub: super::sky_subtracted(1000, 0.0, 0.0) }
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
        super::living::tick_one(m, c, false, &mut rng, &mut fx);
        all.extend(fx);
        if m.removed {
            break;
        }
    }
    all
}

fn drops(fx: &[Fx]) -> Vec<(i16, i16)> {
    fx.iter().filter_map(|f| match f { Fx::Drop { item, .. } => Some((item.id, item.damage)), _ => None }).collect()
}

#[test]
fn elder_attributes_size_and_store() {
    let mut m = mob(Kind::Guardian, 0.0, 4.0, 0.0, 1);
    assert_eq!(m.attrs.max_health, 30.0);
    assert_eq!(m.attrs.attack, 6.0);
    super::guardian::set_elder(&mut m, true);
    assert_eq!(m.attrs.max_health, 80.0);
    assert_eq!(m.attrs.attack, 8.0);
    assert!((m.attrs.speed - 0.3).abs() < 1e-6);
    assert!((m.b.width - 1.9975).abs() < 1e-4 && (m.b.height - 1.9975).abs() < 1e-4);
    assert!((m.eye_height() - 1.9975 * 0.5).abs() < 1e-4);
    let t = super::store::write(&m);
    let back = super::store::read(&t, 5).unwrap();
    assert!(matches!(&back.x, Extra::Guardian(g) if g.elder));
    // 메타 16 = 4 (엘더 깃발)
    let mut o = crate::proto::Out::id(0x1C);
    super::track::write_meta(&mut o, &m);
    let mut b = crate::proto::Buf::new(&o.0[1..]);
    b.varint().unwrap();
    let mut flags = None;
    loop {
        let k = b.u8().unwrap();
        if k == 0x7F {
            break;
        }
        let ty = k >> 5;
        let idx = k & 0x1F;
        match ty {
            2 => {
                let v = b.i32().unwrap();
                if idx == 16 {
                    flags = Some(v);
                }
            }
            3 => {
                b.f32().unwrap();
            }
            0 => {
                b.i8().unwrap();
            }
            1 => {
                b.i16().unwrap();
            }
            4 => {
                b.string(32767).unwrap();
            }
            _ => {}
        }
    }
    assert_eq!(flags, Some(4), "메타 16 엘더 깃발");
}

#[test]
fn guardian_laser_80_ticks_and_elder_60() {
    let w = world("laser");
    let ents = vec![player(1, 0.0, 4.0, 0.0)];
    let c = ctx(&w, &ents, 2);
    let mut m = mob(Kind::Guardian, 12.0, 4.0, 0.0, 2);
    let fx = run(&mut m, &c, 260);
    let beam = fx.iter().find_map(|f| match f {
        Fx::GuardianBeam { magic, melee, .. } => Some((*magic, *melee)),
        _ => None,
    });
    assert_eq!(beam, Some((1.0, 6.0)), "보통 난이도 가디언 레이저 = 마법 1 + 공격 6");
    // 엘더: 60틱, 어려움 +2, 엘더 +2 → 마법 5 + 공격 8
    let ents = vec![player(1, 0.0, 4.0, 0.0)];
    let c = ctx(&w, &ents, 3);
    let mut m = mob(Kind::Guardian, 12.0, 4.0, 0.0, 3);
    super::guardian::set_elder(&mut m, true);
    let fx = run(&mut m, &c, 200);
    let beam = fx.iter().find_map(|f| match f {
        Fx::GuardianBeam { magic, melee, .. } => Some((*magic, *melee)),
        _ => None,
    });
    assert_eq!(beam, Some((5.0, 8.0)), "어려움 엘더 레이저 = 마법 5 + 공격 8");
}

#[test]
fn guardian_thorns_and_curse() {
    let w = world("thorns");
    let ents = vec![player(1, 0.0, 4.0, 0.0)];
    let mut m = mob(Kind::Guardian, 3.0, 4.0, 0.0, 4);
    let mut fx = Vec::new();
    let ok = attack_from(&mut m, Source::Player { eid: 1 }, 1.0, Some(DVec3::new(0.0, 4.0, 0.0)), true, &mut fx);
    assert!(ok);
    assert!(fx.iter().any(|f| matches!(f, Fx::Thorns { damage, target: 1, .. } if (*damage - 2.0).abs() < 1e-6)), "가시 반사 2");
    // 가시가 접혔으면 (수영 중) 반사 없음
    let mut m = mob(Kind::Guardian, 3.0, 4.0, 0.0, 4);
    if let Extra::Guardian(g) = &mut m.x {
        g.retract = true;
    }
    let mut fx = Vec::new();
    attack_from(&mut m, Source::Player { eid: 1 }, 1.0, Some(DVec3::new(0.0, 4.0, 0.0)), true, &mut fx);
    assert!(!fx.iter().any(|f| matches!(f, Fx::Thorns { .. })));
    // 엘더 저주: 1200틱마다 (타이머를 1199 로 두고 한 틱)
    let mut m = mob(Kind::Guardian, 0.0, 4.0, 0.0, 5);
    super::guardian::set_elder(&mut m, true);
    // tick_one 이 ticks 를 먼저 +1 하므로 (ticks+1+eid) % 1200 == 0 이 되게
    m.ticks = 1200 - 1 - m.eid;
    let ents = vec![player(1, 10.0, 4.0, 0.0)];
    let c = ctx(&w, &ents, 2);
    let fx = run(&mut m, &c, 1);
    assert!(fx.iter().any(|f| matches!(f, Fx::ElderCurse { .. })), "엘더 저주");
}

#[test]
fn guardian_drops_and_xp() {
    let mut m = mob(Kind::Guardian, 0.0, 4.0, 0.0, 6);
    let mut fx = Vec::new();
    attack_from(&mut m, Source::Player { eid: 1 }, 100.0, None, true, &mut fx);
    let items = drops(&fx);
    assert!(items.iter().any(|i| i.0 == 409), "프리즈머린 조각: {items:?}");
    assert!(!items.iter().any(|i| i.0 == 19), "보통 가디언은 스펀지 없음");
    assert_eq!(super::guardian::xp(&m), Some(10));
    // 엘더는 조각이 하나라도 있으면 젖은 스펀지(19:1)
    let mut m = mob(Kind::Guardian, 0.0, 4.0, 0.0, 7);
    super::guardian::set_elder(&mut m, true);
    let mut fx = Vec::new();
    attack_from(&mut m, Source::Player { eid: 1 }, 100.0, None, true, &mut fx);
    let items = drops(&fx);
    assert!(items.iter().any(|i| *i == (19, 1)), "엘더 젖은 스펀지: {items:?}");
}

#[test]
fn wither_invul_explosion_heal_and_immunities() {
    let w = world("wither");
    let ents = vec![player(1, 10.0, 4.0, 0.0)];
    let c = ctx(&w, &ents, 2);
    let mut m = mob(Kind::Wither, 0.0, 4.0, 0.0, 8);
    assert_eq!(m.attrs.max_health, 300.0);
    super::wither::start_invul(&mut m);
    assert_eq!(m.health, 100.0);
    if let Extra::Wither(x) = &mut m.x {
        assert_eq!(x.invul, 220);
        x.invul = 1;
    }
    let fx = run(&mut m, &c, 1);
    assert!(fx.iter().any(|f| matches!(f, Fx::Explode { power, .. } if (*power - 7.0).abs() < 1e-6)), "소환 폭발 7");
    assert!(fx.iter().any(|f| matches!(f, Fx::Effect { id: 1013, .. })));
    // 무적 중 회복: 10틱마다 10
    let mut m = mob(Kind::Wither, 0.0, 4.0, 0.0, 9);
    m.health = 100.0;
    m.ticks = 9;
    if let Extra::Wither(x) = &mut m.x {
        x.invul = 100;
    }
    run(&mut m, &c, 1);
    assert_eq!(m.health, 110.0);
    // 면역: 무적 / 화살(체력 절반 이하) / 같은 언데드
    let mut m = mob(Kind::Wither, 0.0, 4.0, 0.0, 10);
    if let Extra::Wither(x) = &mut m.x {
        x.invul = 5;
    }
    let mut fx = Vec::new();
    assert!(!attack_from(&mut m, Source::Player { eid: 1 }, 10.0, None, true, &mut fx), "무적");
    if let Extra::Wither(x) = &mut m.x {
        x.invul = 0;
    }
    m.health = 100.0;
    let mut fx = Vec::new();
    assert!(!attack_from(&mut m, Source::Arrow { shooter: Some(1), player: true, kind: None }, 10.0, None, true, &mut fx), "갑옷 단계 화살 면역");
    let mut fx = Vec::new();
    assert!(!attack_from(&mut m, Source::Mob { eid: 2, kind: Kind::Zombie }, 10.0, None, true, &mut fx), "언데드 면역");
    let mut fx = Vec::new();
    assert!(attack_from(&mut m, Source::Player { eid: 1 }, 10.0, None, true, &mut fx), "플레이어 피해는 들어간다");
}

#[test]
fn wither_heads_shoot_skull_and_break_blocks() {
    let mut w = world("wither2");
    w.set(1, 4, 0, 1 << 4);
    w.set(1, 5, 0, 1 << 4);
    let ents = vec![player(1, 10.0, 4.0, 0.0)];
    let c = ctx(&w, &ents, 2);
    let mut m = mob(Kind::Wither, 0.0, 4.0, 0.0, 11);
    let fx = run(&mut m, &c, 3);
    let skull = fx.iter().find_map(|f| match f {
        Fx::Skull { x, y, z, dir, .. } => Some((*x, *y, *z, *dir)),
        _ => None,
    });
    let (sx, sy, sz, dir) = skull.expect("해골 발사");
    assert!(dir.0 > 0.0, "플레이어 쪽(+x)으로: {dir:?}");
    assert!((sx - 0.0).abs() < 0.01 && sy >= 6.0 && sz.abs() < 1.4, "머리 자리: {sx},{sy},{sz}");
    // 머리 메타 17 = 플레이어 eid
    let mut o = crate::proto::Out::id(0x1C);
    super::track::write_meta(&mut o, &m);
    let mut b = crate::proto::Buf::new(&o.0[1..]);
    b.varint().unwrap();
    let mut heads = [0i32; 3];
    loop {
        let k = b.u8().unwrap();
        if k == 0x7F {
            break;
        }
        let ty = k >> 5;
        let idx = (k & 0x1F) as usize;
        match ty {
            2 => {
                let v = b.i32().unwrap();
                if (17..20).contains(&idx) {
                    heads[idx - 17] = v;
                }
            }
            3 => {
                b.f32().unwrap();
            }
            0 => {
                b.i8().unwrap();
            }
            1 => {
                b.i16().unwrap();
            }
            4 => {
                b.string(32767).unwrap();
            }
            _ => {}
        }
    }
    assert_eq!(heads[0], 1, "머리 0 대상");
    // 블록 부수기: 옆 돌을 두고 break_timer 1
    let mut m = mob(Kind::Wither, 0.0, 4.0, 0.0, 12);
    if let Extra::Wither(x) = &mut m.x {
        x.break_timer = 1;
    }
    let fx = run(&mut m, &c, 1);
    assert!(fx.iter().any(|f| matches!(f, Fx::SetBlock { state: 0, .. })), "블록 부수기");
    assert!(fx.iter().any(|f| matches!(f, Fx::Effect { id: 1012, .. })));
    // 떨굼: 네더의 별
    let mut m = mob(Kind::Wither, 0.0, 4.0, 0.0, 13);
    let mut fx = Vec::new();
    attack_from(&mut m, Source::Player { eid: 1 }, 400.0, None, true, &mut fx);
    assert!(drops(&fx).iter().any(|i| i.0 == 399), "네더의 별");
    assert_eq!(super::wither::xp(&m), Some(50));
}
