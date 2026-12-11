//! ---- isrv12b ---- 1.12.2 몹 단위 시험. `cargo test --release --lib m12`

use super::*;
use crate::mob::{self as mobmod, Kind};
use crate::server::{test_server, Server};
use crate::ver::{set_current, SrvVer};

fn srv12(tag: &str) -> Server {
    set_current(SrvVer::V1_12_2);
    let mut s = test_server(tag, 2);
    s.props.ver = SrvVer::V1_12_2;
    s
}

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

fn tick(srv: &mut Server) {
    srv.tick += 1;
    for p in srv.players.iter_mut() {
        if p.hurt_time > 0 {
            p.hurt_time -= 1;
        }
    }
    mobmod::tick(srv);
    crate::v1122::proj::tick(srv);
}

fn ground(srv: &Server) -> f64 {
    (0..80).rev().find(|&y| srv.world.get(0, y, 0) >> 4 != 0).map(|y| y as f64 + 1.0).unwrap()
}

#[test]
fn names_only_on_1122() {
    set_current(SrvVer::V1_8_9);
    assert_eq!(Kind::from_name("Shulker"), None, "1.8.9 서버에선 없는 몹");
    set_current(SrvVer::V1_12_2);
    assert_eq!(Kind::from_name("Shulker"), Some(Kind::Shulker));
    assert_eq!(Kind::from_save_id("VindicationIllager"), Some(Kind::Vindicator));
    set_current(SrvVer::V1_8_9);
}

#[test]
fn summon_all_new_mobs() {
    let mut s = srv12("m12sum");
    let y = ground(&s);
    for k in crate::mob::kinds::ALL12 {
        let eid = mobmod::summon(&mut s, k, 0.5, y, 0.5);
        let m = s.mobs.list.iter().find(|m| m.eid == eid).unwrap();
        assert_eq!(m.kind, k);
        assert!(!m.tasks.entries.is_empty(), "{k:?} 작업 없음");
    }
    // 변명자 철도끼 · 환술사 활 · 벡스 철칼 (onInitialSpawn)
    let held = |s: &Server, k: Kind| s.mobs.list.iter().find(|m| m.kind == k).unwrap().equipment[0].as_ref().map(|i| i.id);
    assert_eq!(held(&s, Kind::Vindicator), Some(258));
    assert_eq!(held(&s, Kind::Illusioner), Some(261));
    assert_eq!(held(&s, Kind::Vex), Some(267));
    for _ in 0..40 {
        tick(&mut s);
    }
    // 셜커는 붙은 칸 가운데에 그대로
    let sh = s.mobs.list.iter().find(|m| m.kind == Kind::Shulker).unwrap();
    assert_eq!((sh.b.pos.x, sh.b.pos.z), (0.5, 0.5));
    set_current(SrvVer::V1_8_9);
}

#[test]
fn shulker_shoots_and_levitates() {
    let mut s = srv12("m12shul");
    let y = ground(&s);
    let i = add_player(&mut s, 6.5, y, 0.5);
    let eid = mobmod::summon(&mut s, Kind::Shulker, 0.5, y, 0.5);
    let mut shot = false;
    let mut lev = false;
    for _ in 0..400 {
        tick(&mut s);
        shot |= crate::v1122::proj::count(&s) > 0;
        if crate::potion::has(&s, i, 25) {
            lev = true;
            break;
        }
    }
    let m = s.mobs.list.iter().find(|m| m.eid == eid).unwrap();
    assert!(shot, "탄을 쏘지 않음 (대상 {:?})", m.attack_target);
    assert!(lev, "공중부양(25) 이 안 걸림 — 체력 {}", s.players[i].health);
    set_current(SrvVer::V1_8_9);
}

#[test]
fn closed_shulker_armor_and_arrows() {
    let mut m = Mob::new(Kind::Shulker, 0.0, 4.0, 0.0, 3);
    assert!(shulker_closed(&m));
    assert_eq!(armor_bonus(&m), 20.0);
    assert!(blocks_hit(&m, &crate::mob::living::Source::Arrow { shooter: None, player: true, kind: None }));
    set_peek(&mut m, 100);
    assert_eq!(armor_bonus(&m), 0.0);
    assert_eq!(m.pending_sounds.last().map(|s| s.0), Some("entity.shulker.open"));
}

#[test]
fn evoker_summons_vex() {
    let mut s = srv12("m12evo");
    let y = ground(&s);
    add_player(&mut s, 5.5, y, 0.5);
    mobmod::summon(&mut s, Kind::Evoker, 0.5, y, 0.5);
    let mut vex = 0;
    let mut fangs = false;
    for _ in 0..800 {
        tick(&mut s);
        vex = vex.max(s.mobs.list.iter().filter(|m| m.kind == Kind::Vex).count());
        fangs |= s.dims.here.proj12.iter().any(|p| matches!(p.what, crate::v1122::proj::What::Fangs { .. }));
    }
    assert!(vex >= 3, "벡스 {vex}");
    assert!(fangs, "송곳니 없음");
    let v = s.mobs.list.iter().find(|m| m.kind == Kind::Vex).unwrap();
    match &v.x {
        Extra::M12(M12::Vex(x)) => assert!(x.owner.is_some() && x.life.is_some_and(|l| l <= 20 * 120)),
        _ => panic!(),
    }
    set_current(SrvVer::V1_8_9);
}

#[test]
fn loot_tables() {
    let mut fx = Vec::new();
    let mut m = Mob::new(Kind::Evoker, 0.0, 4.0, 0.0, 9);
    assert!(drop_few(&mut m, false, 0, &mut fx));
    assert!(matches!(&fx[..], [Fx::Drop { item, .. }] if item.id == 449), "토템 하나만 (플레이어 아님)");
    let mut total = 0;
    for seed in 0..200 {
        let mut fx = Vec::new();
        let mut p = Mob::new(Kind::Parrot, 0.0, 4.0, 0.0, seed);
        drop_few(&mut p, true, 0, &mut fx);
        for f in fx {
            if let Fx::Drop { item, .. } = f {
                assert_eq!(item.id, 288);
                assert!((1..=2).contains(&item.count));
                total += item.count as i32;
            }
        }
    }
    assert!(total > 200 && total < 400);
    let mut fx = Vec::new();
    let mut v = Mob::new(Kind::Vex, 0.0, 4.0, 0.0, 1);
    assert!(drop_few(&mut v, true, 3, &mut fx) && fx.is_empty());
}

#[test]
fn spawn_lists_1122() {
    use crate::mob::spawn::{list, Type};
    set_current(SrvVer::V1_12_2);
    let k = |b: u8| list(b, Type::Creature).iter().map(|e| (e.kind, e.weight)).collect::<Vec<_>>();
    assert!(!k(1).iter().any(|e| e.0 == Some(Kind::Rabbit)), "1.12 평원엔 토끼 없음");
    assert!(k(12).contains(&(Some(Kind::PolarBear), 1)));
    assert!(k(3).contains(&(Some(Kind::Llama), 5)));
    assert!(k(36).contains(&(Some(Kind::Llama), 8)));
    assert!(!k(35).iter().any(|e| e.0 == Some(Kind::Llama)));
    assert!(k(21).contains(&(Some(Kind::Parrot), 40)));
    set_current(SrvVer::V1_8_9);
    assert!(k(1).iter().any(|e| e.0 == Some(Kind::Rabbit)), "1.8.9 는 그대로");
}

#[test]
fn shulker_meta_1122() {
    use crate::v1122::meta::{convert, read_189, Kind as MK, V12};
    let mut m = Mob::new(Kind::Shulker, 2.5, 70.0, -3.5, 1);
    if let Extra::M12(M12::Shulker(s)) = &mut m.x {
        s.face = 1;
        s.attach = Some((2, 70, -4));
        s.peek = 30;
    }
    let mut o = Out::id(0x1C);
    write_meta(&mut o, &m);
    o.u8(0x7F);
    let mut b = crate::proto::Buf::new(&o.0[1..]);
    let v = read_189(&mut b).unwrap();
    let r = convert(MK::Mob(69), 69, &v);
    assert!(r.contains(&(12, V12::Facing(1))));
    assert!(r.contains(&(13, V12::OptPos(Some((2, 70, -4))))));
    assert!(r.contains(&(14, V12::Byte(30))));
    assert!(r.contains(&(15, V12::Byte(10))));
}

/// ---- fix12s-mob ---- ye EntityAIAttackRangedBow: 보인 지 20틱 + 당기기 20틱 뒤 쏘고(힘 ahg.b(20) = 1), 가까우면 옆걸음
#[test]
fn v12_skeleton_bow_draws_and_strafes() {
    let mut s = srv12("m12bow");
    s.level.data.set("Difficulty", crate::nbt::Tag::Byte(3));
    let y = ground(&s);
    let k = add_player(&mut s, 0.5, y, 8.5);
    let _ = k;
    let eid = mobmod::summon(&mut s, Kind::Skeleton, 0.5, y, 0.5);
    {
        let m = s.mobs.list.iter_mut().find(|m| m.eid == eid).unwrap();
        m.equipment[0] = Some(crate::proto::Item::new(261, 1, 0));
        crate::mob::ai::combat_task(m);
        assert!(m.tasks.entries.iter().any(|e| matches!(e.task, ai::Task::M12(M12Task::Bow12 { .. }))));
    }
    crate::bow::tests_clear();
    let (mut first_shot, mut drawing, mut strafed) = (None, false, false);
    for t in 0..200 {
        tick(&mut s);
        crate::bow::tick(&mut s);
        let m = s.mobs.list.iter().find(|m| m.eid == eid).unwrap();
        drawing |= m.use_ticks.is_some();
        strafed |= m.move_strafe.abs() > 0.4;
        if first_shot.is_none() && crate::bow::count() > 0 {
            first_shot = Some(t);
        }
    }
    eprintln!("[수치] 1.12 스켈레톤 첫 화살 {first_shot:?}틱, 당김 {drawing}, 옆걸음 {strafed}");
    assert!(drawing, "손 쓰기");
    assert!(strafed, "옆걸음 ±0.5");
    let t = first_shot.expect("쐈다");
    // ye.e 공격 틱(e)은 -1 로 시작 → 대상 잡자마자 당기기 시작, 20틱 당기면 쏨 (보기 20틱은 옆걸음 조건일 뿐)
    assert!((20..=40).contains(&t), "대상 잡기 + 당기기 20 언저리: {t}");
}

#[test]
fn parrot_spawn_sit_and_jukebox() {
    let mut s = srv12("parrot_fix");
    let y = ground(&s) as i32;
    let pi = add_player(&mut s, 0.5, y as f64, 0.5);
    let puuid = s.players[pi].uuid;

    // 1) Natural spawn: grass/leaves/logs with air & light > 8 -> true; stone -> false
    s.world.set(2, y - 1, 2, 2 << 4); // grass
    s.world.set(2, y, 2, 0);
    s.world.set(2, y + 1, 2, 0);
    s.world.set(3, y, 2, 89 << 4); // glowstone so light > 8 in test_server (dim=1, sky=false)
    let eid = mobmod::summon(&mut s, Kind::Parrot, 2.5, y as f64, 2.5);
    {
        let m_grass = s.mobs.list.iter_mut().find(|m| m.eid == eid).unwrap();
        let ctx = Ctx { w: &s.world, ents: &[], tick: 0, day_time: 6000, raining: false, difficulty: 2, griefing: true, mob_loot: true, cramming: 0, sky_sub: 0 };
        assert_eq!(can_spawn_here(m_grass, &ctx), Some(true), "parrot should spawn on grass in daylight");
    }

    s.world.set(2, y - 1, 2, 1 << 4); // stone
    {
        let m_grass = s.mobs.list.iter_mut().find(|m| m.eid == eid).unwrap();
        let ctx2 = Ctx { w: &s.world, ents: &[], tick: 0, day_time: 6000, raining: false, difficulty: 2, griefing: true, mob_loot: true, cramming: 0, sky_sub: 0 };
        assert_eq!(can_spawn_here(m_grass, &ctx2), Some(false), "parrot must not spawn on stone");
    }

    // 2) Sit toggle works with any non-taming/non-poison held item (e.g. diamond sword 276)
    {
        let m = s.mobs.list.iter_mut().find(|m| m.eid == eid).unwrap();
        if let Extra::Animal(a) = &mut m.x {
            a.tamed = true;
            a.owner = Some(puuid);
            a.sitting = false;
        }
    }
    s.players[pi].inv.main[0] = Some(crate::proto::Item::new(276, 1, 0));
    assert!(interact(&mut s, pi, eid));
    assert!(matches!(&s.mobs.list.iter().find(|m| m.eid == eid).unwrap().x, Extra::Animal(a) if a.sitting));

    // 3) Jukebox dancing near playing jukebox (84, meta 1)
    s.world.set(3, y, 2, (84 << 4) | 1);
    tick(&mut s);
    let party = matches!(&s.mobs.list.iter().find(|m| m.eid == eid).unwrap().x, Extra::Animal(a) if a.m12.party);
    assert!(party, "parrot should dance near playing jukebox");
}

#[test]
fn llama_carpet_chest_drops_and_breed() {
    let mut s = srv12("llama_fix");
    let y = ground(&s);
    let pi = add_player(&mut s, 0.5, y, 0.5);
    let puuid = s.players[pi].uuid;
    let eid = mobmod::summon(&mut s, Kind::Llama, 1.5, y, 0.5);
    {
        let m = s.mobs.list.iter_mut().find(|m| m.eid == eid).unwrap();
        if let Extra::Animal(a) = &mut m.x {
            a.tamed = true;
            a.owner = Some(puuid);
            a.age = 0;
        }
    }
    // Equip chest (54)
    s.players[pi].inv.main[0] = Some(crate::proto::Item::new(54, 1, 0));
    assert!(interact(&mut s, pi, eid));
    assert!(matches!(&s.mobs.list.iter().find(|m| m.eid == eid).unwrap().x, Extra::Animal(a) if a.chest));
    // Equip blue carpet (171, dmg 11)
    s.players[pi].inv.main[0] = Some(crate::proto::Item::new(171, 1, 11));
    assert!(interact(&mut s, pi, eid));
    assert!(matches!(&s.mobs.list.iter().find(|m| m.eid == eid).unwrap().x, Extra::Animal(a) if a.m12.decor == 11));
    // Feed hay bale (170) -> enters love mode
    s.players[pi].inv.main[0] = Some(crate::proto::Item::new(170, 1, 0));
    assert!(interact(&mut s, pi, eid));
    assert!(matches!(&s.mobs.list.iter().find(|m| m.eid == eid).unwrap().x, Extra::Animal(a) if a.in_love > 0));
    // Drop on death includes chest + carpet
    let mut fx = Vec::new();
    let m = s.mobs.list.iter_mut().find(|m| m.eid == eid).unwrap();
    drop_few(m, true, 0, &mut fx);
    assert!(fx.iter().any(|f| matches!(f, Fx::Drop { item, .. } if item.id == 54)), "chest dropped");
    assert!(fx.iter().any(|f| matches!(f, Fx::Drop { item, .. } if item.id == 171 && item.damage == 11)), "carpet dropped");
}

#[test]
fn vindicator_axe_regional_enchant() {
    let mut group = None;
    let mut enchanted = false;
    for seed in 1..40i64 {
        let mut m = Mob::new(Kind::Vindicator, 0.5, 64.0, 0.5, seed);
        initial_spawn(&mut m, 1.0, &mut group);
        let axe = m.equipment[0].as_ref().expect("vindicator iron axe");
        assert_eq!(axe.id, 258);
        if crate::enchant::is_enchanted(axe) {
            enchanted = true;
            break;
        }
    }
    assert!(enchanted, "vindicator iron axe should roll regional-difficulty enchantment");
}
