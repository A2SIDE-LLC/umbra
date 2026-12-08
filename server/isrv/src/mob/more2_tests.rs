//! rs-dim 6번 단위 시험: 마녀(wd)·오셀롯(ts)·토끼(tu)·말(tp).
//! `cargo test --release --lib more2 -- --nocapture`

use super::more2::*;
use super::{Extra, Mob};
use crate::proto::Item;
use crate::mob::living;
use crate::mob::{self as mobmod, Kind};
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

fn tick(srv: &mut Server) {
    srv.tick += 1;
    for p in srv.players.iter_mut() {
        if p.hurt_time > 0 {
            p.hurt_time -= 1;
        }
    }
    mobmod::tick(srv);
    crate::potion_entity::tick(srv);
}

fn mob_of(srv: &Server, eid: i32) -> Option<&Mob> {
    srv.mobs.list.iter().find(|m| m.eid == eid)
}

fn mob_mut<'a>(srv: &'a mut Server, eid: i32) -> Option<&'a mut Mob> {
    srv.mobs.list.iter_mut().find(|m| m.eid == eid)
}

fn horse_mob(seed: i64) -> Mob {
    let mut m = Mob::new(Kind::Horse, 0.0, 64.0, 0.0, seed);
    m.eid = 9;
    m
}

fn animal_of<'a>(srv: &'a Server, eid: i32) -> &'a super::Animal {
    match &mob_of(srv, eid).unwrap().x {
        Extra::Animal(a) => a,
        _ => panic!("말이 Animal 이 아님"),
    }
}

/// tp.a(wn) 680-693: 아기 말에게 먹이를 주면 나이가 값×20틱 오른다 (ph.a(int)).
/// 다 자란 말은 나이가 안 오르고, 체력이 가득이면 아이템도 안 줄어든다.
#[test]
fn horse_food_grows_only_foals() {
    let mut srv = test_server("horse-food", 2);
    let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
    let e = mobmod::summon(&mut srv, Kind::Horse, 2.5, 4.0, 2.5);
    let h = srv.players[pi].inv.held;
    {
        let m = mob_mut(&mut srv, e).unwrap();
        m.set_age(-24000);
        if let Extra::Animal(a) = &mut m.x {
            a.tamed = true;
            a.age = -24000;
        }
    }
    srv.players[pi].inv.main[h] = Some(Item::new(260, 2, 0)); // 사과 ×2
    assert!(super::more2::horse_interact(&mut srv, pi, e), "아기 말 사과");
    assert_eq!(animal_of(&srv, e).age, -24000 + 20 * 20, "사과 = 20×20틱 (ph.a)");
    // 다 자란 말: 체력이 가득이면 사과를 먹지 않는다 (정품 flag=false → super/타기)
    let e2 = mobmod::summon(&mut srv, Kind::Horse, 4.5, 4.0, 2.5);
    {
        let m = mob_mut(&mut srv, e2).unwrap();
        m.set_age(0);
        if let Extra::Animal(a) = &mut m.x {
            a.tamed = true;
            a.age = 0;
        }
    }
    let before = srv.players[pi].inv.main[h].as_ref().map(|i| i.count).unwrap_or(0);
    super::more2::horse_interact(&mut srv, pi, e2);
    let after = srv.players[pi].inv.main[h].as_ref().map(|i| i.count).unwrap_or(0);
    assert_eq!(before, after, "성체·만피면 사과가 안 줄어든다");
    assert_eq!(animal_of(&srv, e2).age, 0);
}

/// tp.a(wn) 614·622: 웅크리고 우클릭 / 말 갑옷을 들고 우클릭 → 말 인벤토리 창.
/// 길들지 않은 말에 갑옷을 대면 창이 아니라 일어서며 화낸다.
#[test]
fn horse_armor_and_sneak_open_window() {
    let mut srv = test_server("horse-window", 2);
    let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
    let e = mobmod::summon(&mut srv, Kind::Horse, 2.5, 4.0, 2.5);
    let h = srv.players[pi].inv.held;
    {
        let m = mob_mut(&mut srv, e).unwrap();
        m.set_age(0);
        if let Extra::Animal(a) = &mut m.x {
            a.tamed = true;
            a.horse_type = 0;
        }
    }
    // 말 갑옷을 들고 우클릭 → 창 (칸 2)
    srv.players[pi].inv.main[h] = Some(Item::new(419, 1, 0));
    assert!(super::more2::horse_interact(&mut srv, pi, e), "갑옷 → 창");
    let win = crate::container::open_id(&srv, pi);
    assert!(win != 0, "창 id");
    assert!(matches!(&mob_of(&srv, e).unwrap().x, Extra::Animal(a) if a.armor == 0), "바로 입히지 않는다");
    // 닫고 웅크린 채 우클릭 → 창
    crate::container::on_close(&mut srv, pi, win);
    assert_eq!(crate::container::open_id(&srv, pi), 0);
    srv.players[pi].sneaking = true;
    assert!(super::more2::horse_interact(&mut srv, pi, e), "웅크리고 우클릭 → 창");
    assert!(crate::container::open_id(&srv, pi) != 0);
    srv.players[pi].sneaking = false;
    let win = crate::container::open_id(&srv, pi);
    crate::container::on_close(&mut srv, pi, win);
    // 길들지 않은 말 + 갑옷 → 창이 아니라 일어서며 화냄
    let e2 = mobmod::summon(&mut srv, Kind::Horse, 4.5, 4.0, 2.5);
    {
        let m = mob_mut(&mut srv, e2).unwrap();
        m.set_age(0);
        if let Extra::Animal(a) = &mut m.x {
            a.tamed = false;
            a.horse_type = 0;
        }
    }
    srv.players[pi].inv.main[h] = Some(Item::new(417, 1, 0));
    assert!(super::more2::horse_interact(&mut srv, pi, e2), "길들지 않은 말 + 갑옷");
    assert_eq!(crate::container::open_id(&srv, pi), 0, "창은 안 열린다");
    assert!(horse_flags(animal_of(&srv, e2)) & 64 != 0, "대신 일어선다 (tp.cW)");
}

/// 나귀에 상자 블록 → 상자·인벤토리 17칸, 창 칸 수 17 (xx: 상자면 2..16)
#[test]
fn horse_donkey_chest_extends_inventory() {
    let mut srv = test_server("horse-chest", 2);
    let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
    let e = mobmod::summon(&mut srv, Kind::Horse, 2.5, 4.0, 2.5);
    let h = srv.players[pi].inv.held;
    {
        let m = mob_mut(&mut srv, e).unwrap();
        m.set_age(0);
        if let Extra::Animal(a) = &mut m.x {
            a.tamed = true;
            a.horse_type = 1; // 나귀
        }
    }
    srv.players[pi].inv.main[h] = Some(Item::new(54, 1, 0)); // 상자 블록
    assert!(super::more2::horse_interact(&mut srv, pi, e), "나귀 + 상자");
    let a = animal_of(&srv, e);
    assert!(a.chest, "상자 달림");
    assert_eq!(a.items.len(), 17, "인벤토리 17칸");
    // 창을 열면 칸 수 17
    srv.players[pi].inv.main[h] = None;
    assert!(crate::container::open_horse(&mut srv, pi, e));
    assert!(crate::container::open_id(&srv, pi) != 0);
}

/// 저장: SaddleItem·ArmorItem 은 아이템 태그, 상자면 Items 목록 (tp.b(dn)/tp.a(dn) 왕복)
#[test]
fn horse_inventory_nbt_roundtrip() {
    let mut m = horse_mob(11);
    m.set_age(0);
    if let Extra::Animal(a) = &mut m.x {
        a.chest = true;
        a.items = vec![None; 17];
        a.items[0] = Some(Item::new(329, 1, 0));
        a.items[1] = Some(Item::new(419, 1, 0));
        a.items[3] = Some(Item::new(264, 5, 0));
        a.saddle = true;
        a.armor = 3;
    }
    let mut t = crate::nbt::Compound::new();
    super::more2::write_nbt(&m, &mut t);
    assert!(t.compound("SaddleItem").is_some(), "안장은 아이템 태그");
    assert!(t.compound("ArmorItem").is_some(), "갑옷은 아이템 태그");
    assert_eq!(t.list("Items").len(), 1, "상자 2.. 만 Items 목록");
    let mut m2 = horse_mob(12);
    super::more2::read_nbt(&t, &mut m2);
    let a = match &m2.x {
        Extra::Animal(a) => a,
        _ => panic!(),
    };
    assert_eq!(a.items.len(), 17);
    assert_eq!(a.items[0].as_ref().map(|i| i.id), Some(329));
    assert_eq!(a.items[1].as_ref().map(|i| i.id), Some(419));
    assert_eq!(a.items[3].as_ref().map(|i| (i.id, i.count)), Some((264, 5)), "상자 칸 3");
    assert!(a.saddle && a.armor == 3);
    // 예전 저장(SaddleItem:1b·ArmorItem:2)도 읽는다
    let mut old = crate::nbt::Compound::new();
    old.set("Tame", crate::nbt::Tag::Byte(1));
    old.set("SaddleItem", crate::nbt::Tag::Byte(1));
    old.set("ArmorItem", crate::nbt::Tag::Int(2));
    let mut m3 = horse_mob(13);
    super::more2::read_nbt(&old, &mut m3);
    let a = match &m3.x {
        Extra::Animal(a) => a,
        _ => panic!(),
    };
    assert_eq!(a.items[0].as_ref().map(|i| i.id), Some(329));
    assert_eq!(a.items[1].as_ref().map(|i| i.id), Some(418), "금 갑옷");
    assert!(a.saddle && a.armor == 2);
}

fn witch(srv: &mut Server, eid: i32) -> &mut Witch {
    match &mut mob_mut(srv, eid).unwrap().x {
        Extra::More(super::more::MoreExtra::Witch(w)) => w,
        _ => panic!("마녀가 아님"),
    }
}

#[test]
fn witch_drinks_healing_and_speed_penalty() {
    let mut srv = test_server("witch-drink", 2);
    add_player(&mut srv, 0.5, 4.0, 0.5);
    let e = mobmod::summon(&mut srv, Kind::Witch, 4.5, 4.0, 4.5);
    {
        let m = mob_mut(&mut srv, e).unwrap();
        assert!((m.attrs.max_health - 26.0).abs() < 1e-6 && (m.attrs.speed - 0.25).abs() < 1e-6, "wd.aX");
        m.health = 10.0;
    }
    let mut drank = 0;
    for _ in 0..2000 {
        tick(&mut srv);
        if witch(&mut srv, e).drinking > 0 {
            drank = witch(&mut srv, e).drinking;
            break;
        }
    }
    assert!(drank > 0, "즉시 치유를 마셔야");
    assert!((mob_of(&srv, e).unwrap().attrs.speed - 0.0).abs() < 1e-6, "마시는 동안 속도 −0.25");
    let hp = mob_of(&srv, e).unwrap().health;
    for _ in 0..drank {
        tick(&mut srv);
    }
    let hp2 = mob_of(&srv, e).unwrap().health;
    eprintln!("[수치] 마녀 치유 {hp} → {hp2}, 손 {:?}", mob_of(&srv, e).unwrap().equipment[0]);
    assert!((hp2 - (hp + 4.0)).abs() < 1e-4, "즉시 치유 4");
    assert!((mob_of(&srv, e).unwrap().attrs.speed - 0.25).abs() < 1e-6, "마시고 나면 속도 원복");
}

#[test]
fn witch_potion_choice_and_splash_damage() {
    let mut srv = test_server("witch-potion", 2);
    let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
    let pe = srv.players[pi].eid;
    let e = mobmod::summon(&mut srv, Kind::Witch, 10.5, 4.0, 0.5);
    // 8칸 밖 → 느림 물약 32698, 3칸 안 → 즉시 피해 32732
    super::more2::witch_attack(&mut srv, e, pe);
    assert_eq!(srv.dims.here.potions.last().map(|p| p.meta), Some(32698));
    srv.dims.here.potions.clear();
    // 체력 8 미만 + 약화가 걸려 있으면 8칸 안에서 즉시 피해를 고른다. 정품 wd.a 는 눈높이(발+1.52)에서 던지고
    // 조준은 마녀 발 기준이라 2칸처럼 아주 가까우면 머리 위로 넘어간다 — 5칸에서 맞힌다
    srv.players[pi].health = 7.0;
    crate::potion::add(&mut srv, pi, crate::potion::Effect { id: 18, amp: 0, dur: 200, ambient: false, particles: true });
    mob_mut(&mut srv, e).unwrap().place(5.5, 4.0, 0.5, 90.0, 0.0);
    super::more2::witch_attack(&mut srv, e, pe);
    assert_eq!(srv.dims.here.potions.last().map(|p| p.meta), Some(32732));
    // 날아가 플레이어에 맞으면 즉시 피해 6 (물약 I)
    let hp = srv.players[pi].health;
    for _ in 0..40 {
        tick(&mut srv);
        if srv.players[pi].health < hp {
            break;
        }
    }
    eprintln!("[수치] 마녀 물약 맞음 체력 {hp} → {}", srv.players[pi].health);
    assert!(srv.players[pi].health <= hp - 3.0, "즉시 피해 (거리 계수 포함)");
}

#[test]
fn ocelot_tame_type_and_sit() {
    let mut srv = test_server("ocelot", 2);
    let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
    let e = mobmod::summon(&mut srv, Kind::Ocelot, 2.5, 4.0, 0.5);
    let h = srv.players[pi].inv.held;
    srv.players[pi].inv.main[h] = Some(Item::new(349, 64, 0));
    let mut tamed = false;
    for _ in 0..64 {
        if super::more2::ocelot_interact(&mut srv, pi, e, Some(&Item::new(349, 1, 0))) {
            if let Extra::Animal(a) = &mob_of(&srv, e).unwrap().x {
                if a.tamed {
                    tamed = true;
                    break;
                }
            }
        }
    }
    assert!(tamed, "생선 1/3 로 길들여야");
    let m = mob_of(&srv, e).unwrap();
    let Extra::Animal(a) = &m.x else { panic!() };
    assert!((1..=3).contains(&a.color), "고양이 종류 1~3 ({})", a.color);
    assert!(a.sitting, "길들면 앉는다");
    assert_eq!(a.owner, Some(srv.players[pi].uuid));
    // 주인이 빈손으로 다시 쓰면 앉기 토글
    super::more2::ocelot_interact(&mut srv, pi, e, None);
    assert!(matches!(&mob_of(&srv, e).unwrap().x, Extra::Animal(a) if !a.sitting), "앉기 풀림");
}

#[test]
fn rabbit_types_and_carrot_eating() {
    let mut srv = test_server("rabbit", 2);
    add_player(&mut srv, 0.5, 4.0, 0.5);
    let mut seen = [0u32; 6];
    for k in 0..60 {
        let e = mobmod::summon(&mut srv, Kind::Rabbit, (k % 10) as f64 + 2.0, 4.0, (k / 10) as f64 + 2.0);
        let m = mob_of(&srv, e).unwrap();
        let Extra::Animal(a) = &m.x else { panic!() };
        assert!((0..=5).contains(&a.color), "토끼 종류 {}", a.color);
        seen[a.color as usize] += 1;
    }
    eprintln!("[수치] 토끼 종류 분포 {seen:?}");
    assert!(seen.iter().filter(|&&n| n > 0).count() >= 5, "여섯 종류가 고루");
    // 당근 다 자란 것 (141:7) 먹기
    let e = mobmod::summon(&mut srv, Kind::Rabbit, 5.5, 4.0, 0.5);
    srv.world.set(5, 4, 0, (141 << 4) | 7);
    let mut target = None;
    {
        let mut list = std::mem::take(&mut srv.mobs.list);
        let ok = {
            let ents = living::snapshot(&srv);
            let c = living::ctx(&srv, &ents);
            let mi = list.iter().position(|m| m.eid == e).unwrap();
            super::more2::rabbit_eat_should(&mut list[mi], &c, &mut target)
        };
        srv.mobs.list = list;
        assert!(ok, "당근 찾기");
    }
    assert_eq!(target, Some((5, 4, 0)));
    let mut fx = Vec::new();
    {
        let mut list = std::mem::take(&mut srv.mobs.list);
        {
            let ents = living::snapshot(&srv);
            let c = living::ctx(&srv, &ents);
            let mi = list.iter().position(|m| m.eid == e).unwrap();
            super::more2::rabbit_eat_update(&mut list[mi], &c, target, &mut fx);
        }
        srv.mobs.list = list;
    }
    living::apply(&mut srv, fx);
    assert_eq!(srv.world.get(5, 4, 0) >> 4, 3, "당근 → 흙");
    assert_eq!(match &mob_of(&srv, e).unwrap().x { Extra::Animal(a) => a.eat_timer, _ => 0 }, 100, "MoreCarrotTicks 100");
}

#[test]
fn horse_types_attributes_saddle_and_steering() {
    let mut srv = test_server("horse", 2);
    let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
    let pe = srv.players[pi].eid;
    let mut donkeys = 0;
    let mut variant_hi = 0;
    for k in 0..200 {
        let e = mobmod::summon(&mut srv, Kind::Horse, (k % 10) as f64 + 2.0, 4.0, (k / 10) as f64 + 2.0);
        let m = mob_of(&srv, e).unwrap();
        let Extra::Animal(a) = &m.x else { panic!() };
        if a.horse_type == 1 {
            donkeys += 1;
        } else {
            assert_eq!(a.horse_type, 0);
            assert!((0..7).contains(&(a.horse_variant & 0xFF)), "색 {}", a.horse_variant & 0xFF);
            assert!((0..5).contains(&(a.horse_variant >> 8)), "무늬 {}", a.horse_variant >> 8);
            variant_hi += 1;
        }
        assert!((15.0..=31.0).contains(&m.attrs.max_health), "체력 {}", m.attrs.max_health);
        assert!((0.4..=1.0).contains(&a.jump_strength), "점프 {}", a.jump_strength);
    }
    eprintln!("[수치] 말 200마리 중 나귀 {donkeys} (기대 1/10), 변종 있는 말 {variant_hi}");
    assert!((5..=35).contains(&donkeys), "나귀 비율 {donkeys}/200");
    // 길들이기: temper 100 이면 50틱에 반드시 길든다
    let e = mobmod::summon(&mut srv, Kind::Horse, 2.5, 4.0, 2.5);
    {
        let m = mob_mut(&mut srv, e).unwrap();
        m.set_age(0);
        if let Extra::Animal(a) = &mut m.x {
            a.temper = 100;
        }
    }
    let mi = srv.mobs.list.iter().position(|m| m.eid == e).unwrap();
    super::more2::mount_horse(&mut srv, mi, pi, pe);
    for _ in 0..60 {
        tick(&mut srv);
        if matches!(&mob_of(&srv, e).unwrap().x, Extra::Animal(a) if a.tamed) {
            break;
        }
    }
    assert!(matches!(&mob_of(&srv, e).unwrap().x, Extra::Animal(a) if a.tamed), "temper 100 → 길듦");
    // 안장을 들고 우클릭 → 정품 tp.a(wn) 716 은 바로 입히지 않고 말 인벤토리 창(tp.g)을 연다
    // (탄 채로는 super 로 넘어가므로 먼저 내린다 — tp.a(wn) 617)
    super::more2::dismount_horse(&mut srv, mi, false);
    let h = srv.players[pi].inv.held;
    srv.players[pi].inv.main[h] = Some(Item::new(329, 1, 0));
    assert!(super::more2::horse_interact(&mut srv, pi, e), "안장 들고 우클릭 → 말 창");
    assert!(matches!(&mob_of(&srv, e).unwrap().x, Extra::Animal(a) if !a.saddle), "창을 열 뿐 바로 입히지 않는다");
    let win = crate::container::open_id(&srv, pi);
    assert!(win != 0, "말 인벤토리 창 id");
    // 창에서 안장 칸(0)에 넣는다: 핫바 칸(말 창의 플레이어 칸은 2 + 27 + 핫바)에서 집기 → 0번 칸에 놓기
    let held_slot = 2 + 27 + h as i16;
    let saddle = Item::new(329, 1, 0);
    crate::container::on_click(&mut srv, pi, win, held_slot, 0, 1, 0, Some(saddle));
    crate::container::on_click(&mut srv, pi, win, 0, 0, 2, 0, None);
    assert!(matches!(&mob_of(&srv, e).unwrap().x, Extra::Animal(a) if a.saddle), "안장 칸 → 깃발 4");
    assert!(horse_flags(animal_of(&srv, e)) & 4 != 0, "안장 깃발이 메타에");
    // 다시 타고 C0C 앞으로 → 말이 움직인다
    super::more2::mount_horse(&mut srv, mi, pi, pe);
    let before = mob_of(&srv, e).unwrap().b.pos;
    super::more2::steer(&mut srv, pi, 0.0, 1.0, false, false);
    for _ in 0..40 {
        tick(&mut srv);
    }
    let after = mob_of(&srv, e).unwrap().b.pos;
    let moved = ((after.x - before.x).powi(2) + (after.z - before.z).powi(2)).sqrt();
    eprintln!("[수치] 안장 말 40틱 이동 {moved:.3}칸");
    assert!(moved > 0.5, "C0C 앞으로 → 말 이동 {moved}");
    // 점프: tp.g 는 C0B 로 받은 세기(br)만 보고 뛴다 (C0C jump 깃발이 아니다)
    let js = animal_of(&srv, e).jump_strength as f64;
    mob_mut(&mut srv, e).unwrap().b.on_ground = true;
    mob_mut(&mut srv, e).unwrap().b.vel.y = 0.0;
    super::more2::jump_power(&mut srv, pi, 90);
    tick(&mut srv);
    let vy = mob_of(&srv, e).unwrap().b.vel.y;
    // tp.g: motionY = jumpStrength × br, 그 틱의 중력(−0.08)과 ×0.98 이 지난 값이 남는다
    let want = (js - 0.08) * 0.98;
    eprintln!("[수치] 말 점프 vy {vy} (기대 {want} = ({js} − 0.08) × 0.98)");
    assert!((vy - want).abs() < 1e-4, "tp.g: motionY = jumpStrength × br {vy} vs {want}");
    assert!(matches!(&mob_of(&srv, e).unwrap().x, Extra::Animal(a) if a.jump_power == 0.0), "br 소비");
    // 점프 강화(pe.j)가 있으면 (단계+1)×0.1 더한다
    mob_mut(&mut srv, e).unwrap().b.on_ground = true;
    mob_mut(&mut srv, e).unwrap().b.vel.y = 0.0;
    crate::potion::add(&mut srv, pi, crate::potion::Effect { id: 8, amp: 1, dur: 200, ambient: false, particles: true });
    super::more2::jump_power(&mut srv, pi, 90);
    tick(&mut srv);
    let vy2 = mob_of(&srv, e).unwrap().b.vel.y;
    let want2 = (js + 0.2 - 0.08) * 0.98;
    eprintln!("[수치] 점프 강화 II vy {vy2} (기대 {want2})");
    assert!((vy2 - want2).abs() < 1e-4, "점프 강화 II = (단계+1)×0.1 ({vy2})");
}

/// ---- c1102 ---- 탄 말이 죽어 세계에서 빠지면 정품 World.updateEntities (adm.java:1130-1139) 처럼 기수의 탈것을 말없이 푼다.
/// 전에는 player.vehicle 이 남아 이동 패킷을 계속 무시했다.
#[test]
fn rider_released_when_horse_dies() {
    let mut srv = test_server("horse_die", 3);
    let pi = add_player(&mut srv, 0.5, 4.0, 0.5);
    let pe = srv.players[pi].eid;
    let e = mobmod::summon(&mut srv, Kind::Horse, 2.5, 4.0, 2.5);
    {
        let m = mob_mut(&mut srv, e).unwrap();
        m.set_age(0);
        if let Extra::Animal(a) = &mut m.x {
            a.tamed = true; // 안 길든 말은 50틱마다 떨군다(sd) — 이 시험과 무관하게
        }
    }
    let mi = srv.mobs.list.iter().position(|m| m.eid == e).unwrap();
    super::more2::mount_horse(&mut srv, mi, pi, pe);
    crate::vehicle::tick(&mut srv);
    assert_eq!(srv.players[pi].vehicle, Some(e), "살아 있는 말이면 그대로 탄 상태");
    mob_mut(&mut srv, e).unwrap().health = 0.0;
    let mut gone_at = None;
    for t in 0..40 {
        tick(&mut srv);
        crate::vehicle::tick(&mut srv);
        if mob_of(&srv, e).is_none_or(|m| m.removed) {
            gone_at.get_or_insert(t);
        }
        if gone_at.is_none() {
            let m = mob_of(&srv, e).unwrap();
            assert_eq!(srv.players[pi].vehicle, Some(e), "t={t} death_time={} rider={:?} 죽는 중(deathTime < 20)에는 아직 탄 상태 (정품 isDead 는 20틱 뒤)", m.death_time, match &m.x { Extra::Animal(a) => a.rider, _ => None });
        }
    }
    eprintln!("[수치] 말 빠진 틱 {gone_at:?}");
    assert!(gone_at.is_some(), "죽은 말이 세계에서 빠짐");
    assert_eq!(srv.players[pi].vehicle, None, "말이 빠진 뒤 기수의 탈것이 풀림");
}
