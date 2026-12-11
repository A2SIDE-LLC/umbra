//! Unit tests for 1.8.9 ISRV P0 & P1 compatibility fixes.

use crate::mob::{Kind, Mob};
use crate::proto::Item;
use crate::server::{test_server, Server};

fn add_player(srv: &mut Server, name: &str, x: f64, y: f64, z: f64) -> (usize, std::sync::mpsc::Receiver<crate::conn::Msg>) {
    let (conn, rx) = crate::conn::Conn::test();
    let eid = 1 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, name.to_string(), eid as u128, conn);
    p.joined = true;
    p.x = x;
    p.y = y;
    p.z = z;
    p.on_ground = true;
    srv.players.push(p);
    (srv.players.len() - 1, rx)
}

#[test]
fn looting_increases_mob_death_drops() {
    let mut srv = test_server("p0-looting", 2);
    let (pi, _rx) = add_player(&mut srv, "looter", 0.5, 4.0, 0.5);
    let mut sword = Item::new(276, 1, 0);
    crate::enchant::add(&mut sword, crate::enchant::LOOTING, 3);
    srv.players[pi].inv.main[0] = Some(sword);
    srv.players[pi].inv.held = 0;

    let peid = srv.players[pi].eid;
    let mut max_count = 0i8;
    for s in 1..60i64 {
        srv.entities.clear();
        let mut cow = Mob::new(Kind::Cow, 2.5, 4.0, 0.5, s);
        cow.health = 1.0;
        let eid = crate::mob::add(&mut srv, cow);
        crate::mob::living::hurt_mob(&mut srv, eid, 10.0, crate::mob::living::Source::Player { eid: peid }, None, None);
        let beef: i8 = srv
            .entities
            .iter()
            .filter_map(|e| match &e.kind {
                crate::entity::Kind::Item { item, .. } if item.id == 363 => Some(item.count),
                _ => None,
            })
            .sum();
        max_count = max_count.max(beef);
    }
    // Cow drops 1..=3 raw beef without Looting; with Looting III can drop up to 6
    assert!(max_count > 3, "Looting III should raise max cow beef drop above 3, got {max_count}");
}

#[test]
fn thorns_reflects_damage_and_wears_armor() {
    let mut srv = test_server("p1-thorns", 2);
    let (v, _rv) = add_player(&mut srv, "victim", 0.5, 4.0, 0.5);
    let (a, _ra) = add_player(&mut srv, "attacker", 2.5, 4.0, 0.5);
    let mut chest = Item::new(311, 1, 0);
    crate::enchant::add(&mut chest, crate::enchant::THORNS, 3);
    srv.players[v].inv.armor[2] = Some(chest);

    let aeid = srv.players[a].eid;
    let mut reflected = false;
    for _ in 0..40 {
        srv.players[v].hurt_time = 0;
        srv.players[v].health = 20.0;
        srv.players[a].hurt_time = 0;
        srv.players[a].health = 20.0;
        crate::v5::event::set_attacker(aeid);
        crate::tick::hurt_ex(&mut srv, v, 2.0, "{\"translate\":\"death.attack.player\"}", true);
        if srv.players[a].health < 20.0 {
            reflected = true;
            break;
        }
    }
    assert!(reflected, "Thorns III should reflect damage back to attacker");
    let dmg = srv.players[v].inv.armor[2].as_ref().map(|it| it.damage).unwrap_or(0);
    assert!(dmg > 0, "Thorns armor should consume durability");
}

#[test]
fn slime_block_and_jump_boost_fall_damage() {
    let mut srv = test_server("p1-fall", 2);
    let (i, _rx) = add_player(&mut srv, "jumper", 0.5, 5.0, 0.5);

    // 1. Landing on Slime Block (165) while not sneaking negates fall damage
    srv.world.set(0, 4, 0, 165 << 4);
    srv.players[i].fall = 10.0;
    srv.players[i].sneaking = false;
    crate::tick::moved(&mut srv, i, 0.0, -1.0, 0.0, false, true);
    assert_eq!(srv.players[i].health, 20.0, "Slime block should negate fall damage when not sneaking");

    // 2. Landing on Slime Block while sneaking takes normal fall damage
    srv.players[i].fall = 6.0;
    srv.players[i].sneaking = true;
    srv.players[i].hurt_time = 0;
    crate::tick::moved(&mut srv, i, 0.0, -1.0, 0.0, false, true);
    assert_eq!(srv.players[i].health, 17.0, "Sneaking on slime block should take fall damage");

    // 3. Jump Boost II (amp = 1 -> -2 fall distance) reduces fall distance 6.0 -> 6 - 3 - 2 = 1 damage
    srv.world.set(0, 4, 0, 1 << 4);
    srv.players[i].health = 20.0;
    srv.players[i].hurt_time = 0;
    srv.players[i].sneaking = false;
    crate::potion::add(&mut srv, i, crate::potion::Effect { id: 8, amp: 1, dur: 200, ambient: false, particles: true });
    srv.players[i].fall = 6.0;
    crate::tick::moved(&mut srv, i, 0.0, -1.0, 0.0, false, true);
    assert_eq!(srv.players[i].health, 19.0, "Jump Boost II should subtract 2 from fall distance");
}

#[test]
fn command_block_notifies_comparator_in_189() {
    let mut srv = test_server("p1-cb-comp", 2);
    srv.props.command_blocks = true;
    // Command block at (5, 4, 5), unpowered comparator at (6, 4, 5) facing west (meta 1) reading (5, 4, 5)
    srv.world.set(5, 3, 5, 1 << 4);
    srv.world.set(6, 3, 5, 1 << 4);
    srv.world.set(5, 4, 5, 137 << 4);
    srv.world.set(6, 4, 5, (149 << 4) | 1);
    let mut c = crate::nbt::Compound::new();
    c.set("id", crate::nbt::Tag::Str("Control".into()));
    c.set("x", crate::nbt::Tag::Int(5));
    c.set("y", crate::nbt::Tag::Int(4));
    c.set("z", crate::nbt::Tag::Int(5));
    c.set("Command", crate::nbt::Tag::Str("say hello".into()));
    crate::tile::put_nbt(&mut srv, 5, 4, 5, c);

    crate::commandblock::run(&mut srv, 5, 4, 5);
    // Tick scheduled redstone updates (comparator has 2-tick delay)
    for _ in 0..4 {
        srv.tick += 1;
        crate::tick::world_tick(&mut srv);
    }
    assert_eq!(srv.world.get(6, 4, 5) >> 4, 150, "Comparator should power on after 1.8.9 command block success");
}

#[test]
fn natural_mob_spawn_enchants_equipment_by_difficulty() {
    let mut enchanted_any = false;
    for s in 1..80i64 {
        let mut sk = Mob::new(Kind::Skeleton, 0.5, 4.0, 0.5, s);
        let mut wr = crate::mob::rand::JRand::new(s * 31);
        crate::mob::spawn::initial_spawn(&mut sk, &mut wr, 3, 1.0);
        if sk.equipment.iter().flatten().any(crate::enchant::is_enchanted) {
            enchanted_any = true;
            break;
        }
    }
    assert!(enchanted_any, "Natural spawn at cd=1.0 should enchant skeleton equipment");
}

#[test]
fn explosion_destroys_dropped_items_and_flaming() {
    let mut srv = test_server("p1-explode-items", 2);
    for x in -4..=4 {
        for z in -4..=4 {
            srv.world.set(x, 3, z, 1 << 4);
        }
    }
    crate::entity::spawn_item(&mut srv, 0.5, 4.0, 0.5, Item::new(4, 1, 0), false);
    // Nether star (399) should survive explosions
    crate::entity::spawn_item(&mut srv, 0.5, 4.0, 0.5, Item::new(399, 1, 0), false);
    assert_eq!(srv.entities.len(), 2);

    crate::mob::explode::explode_flaming(&mut srv, None, 0.5, 4.0, 0.5, 4.0, true, true);
    let ids: Vec<i16> = srv
        .entities
        .iter()
        .filter_map(|e| match &e.kind {
            crate::entity::Kind::Item { item, .. } => Some(item.id),
            _ => None,
        })
        .collect();
    assert!(!ids.contains(&4), "Cobblestone dropped item should be destroyed by explosion");
    assert!(ids.contains(&399), "Nether Star should survive explosion");

    // Check at least one fire block (51) was placed by isFlaming
    let mut has_fire = false;
    for x in -6..=6 {
        for y in 1..=8 {
            for z in -6..=6 {
                if srv.world.get(x, y, z) >> 4 == 51 {
                    has_fire = true;
                }
            }
        }
    }
    assert!(has_fire, "isFlaming explosion should ignite air above opaque blocks");
}

#[test]
fn bane_of_arthropods_applies_slowness_iv() {
    let mut srv = test_server("p1-bane", 2);
    let (pi, _rx) = add_player(&mut srv, "slayer", 0.5, 4.0, 0.5);
    let mut sword = Item::new(268, 1, 0); // wooden sword so spider survives
    crate::enchant::add(&mut sword, crate::enchant::BANE_OF_ARTHROPODS, 2);
    srv.players[pi].inv.main[0] = Some(sword);
    srv.players[pi].inv.held = 0;

    let mut sp = Mob::new(Kind::Spider, 2.0, 4.0, 0.5, 7);
    sp.health = 50.0;
    let seid = crate::mob::add(&mut srv, sp);

    crate::mob::living::player_attack(&mut srv, pi, seid);
    let m = srv.mobs.list.iter().find(|m| m.eid == seid).unwrap();
    let slow = m.effects.get(&2).expect("Spider should receive Slowness from Bane of Arthropods");
    assert_eq!(slow.amp, 3, "Bane of Arthropods applies Slowness IV (amp=3)");
    assert!((20..40).contains(&slow.dur), "Slowness IV duration should be 20 + rng(10 * 2), got {}", slow.dur);
}

#[test]
fn wither_skull_applies_wither_ii_to_non_undead_mob() {
    let mut srv = test_server("p1-wither-mob", 2);
    let ceid = crate::mob::summon(&mut srv, Kind::Cow, 2.5, 4.0, 0.5);
    srv.mobs.list.iter_mut().find(|m| m.eid == ceid).unwrap().health = 30.0;

    let zeid = crate::mob::summon(&mut srv, Kind::Zombie, 2.5, 4.0, 5.5);
    srv.mobs.list.iter_mut().find(|m| m.eid == zeid).unwrap().health = 30.0;

    let weid = crate::mob::summon(&mut srv, Kind::Wither, -5.0, 4.0, 0.5);
    crate::mob::wither::spawn_skull(&mut srv, weid, 0, 2.0, 4.7, 0.5, (10.0, 0.0, 0.0), false);
    crate::mob::wither::spawn_skull(&mut srv, weid, 0, 2.0, 4.7, 5.5, (10.0, 0.0, 0.0), false);
    for _ in 0..15 {
        crate::mob::wither::tick(&mut srv);
    }

    let c = srv.mobs.list.iter().find(|m| m.eid == ceid).unwrap();
    let eff = c.effects.get(&20).expect("Cow should receive Wither II from Wither Skull");
    assert_eq!(eff.amp, 1);
    assert_eq!(eff.dur, 10 * 20);

    let z = srv.mobs.list.iter().find(|m| m.eid == zeid).unwrap();
    assert!(!z.effects.contains_key(&20), "Undead zombie should not receive Wither effect from Wither Skull");
}

#[test]
fn health_boost_max_health_and_expiry_clamp() {
    let mut srv = test_server("p1-health-boost", 2);
    let (i, _rx) = add_player(&mut srv, "tank", 0.5, 4.0, 0.5);
    assert_eq!(srv.players[i].max_health(), 20.0);

    // Health Boost II (amp=1) -> max health = 20 + 4 * 2 = 28.0
    crate::potion::add(&mut srv, i, crate::potion::Effect { id: 21, amp: 1, dur: 100, ambient: false, particles: true });
    assert_eq!(srv.players[i].max_health(), 28.0);
    assert_ne!(srv.players[i].attr_dirty & crate::attr_sync::MAX_HEALTH, 0);

    // Heal above 20.0 up to 28.0
    srv.players[i].health = 26.0;
    crate::tick::hurt_ex(&mut srv, i, 2.0, "{\"translate\":\"death.attack.generic\"}", false);
    assert_eq!(srv.players[i].health, 24.0, "Health should stay above 20.0 while Health Boost is active");

    // Removing Health Boost clamps health back down to 20.0 and marks MAX_HEALTH dirty
    srv.players[i].attr_dirty = 0;
    crate::potion::remove(&mut srv, i, 21);
    assert_eq!(srv.players[i].max_health(), 20.0);
    assert_eq!(srv.players[i].health, 20.0, "Health must clamp to 20.0 when Health Boost expires");
    assert_ne!(srv.players[i].attr_dirty & crate::attr_sync::MAX_HEALTH, 0);
}
