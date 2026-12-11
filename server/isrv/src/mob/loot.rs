//! 몹 아이템 줍기 (정품 ps.m onLivingUpdate 의 "looting" 구역 → ps.a(uz)).
//! canPickUpLoot(bY) && 살아 있음 && mobGriefing 이면 몸 상자 ±1 (y 0) 에 닿는 아이템 중 줍기 지연이 없는 것을
//! ps.c(zx) 칸에 비교해 더 좋으면 낀다. 주민(wi)은 자기 a(uz) 로 덮어써 villager::pick_up 이 맡는다.

use super::{Kind, Mob};
use crate::proto::Item;
use crate::server::Server;

/// ps.c(zx) getArmorPosition: 호박(86)·머리(397) 4, 갑옷(yj) 머리 4·몸 3·다리 2·발 1, 그 밖 0 (손)
pub fn slot_of(it: &Item) -> usize {
    if it.id == 86 || it.id == 397 {
        return 4;
    }
    if (298..=317).contains(&it.id) {
        return 4 - ((it.id - 298) % 4) as usize;
    }
    0
}

/// aay.g() 칼 공격력 (4 + 재질: 나무 0·돌 1·철 2·다이아 3·금 0)
fn sword(id: i16) -> Option<f32> {
    Some(match id {
        268 | 283 => 4.0,
        272 => 5.0,
        267 => 6.0,
        276 => 7.0,
        _ => return None,
    })
}

/// ps.a(uz) 의 바꿔 낄지 판정 (old = 그 칸에 있던 것)
pub fn better(new: &Item, old: Option<&Item>, slot: usize) -> bool {
    let Some(old) = old else { return true };
    // 같으면 내구 값(i()) 이 크거나, 새것만 태그가 있으면
    let tie = new.damage > old.damage || new.tag.is_some() && old.tag.is_none();
    if slot == 0 {
        match (sword(new.id), sword(old.id)) {
            (Some(_), None) => true,
            (Some(a), Some(b)) => {
                if a != b {
                    a > b
                } else {
                    tie
                }
            }
            // yt 활 둘
            _ if new.id == 261 && old.id == 261 => new.tag.is_some() && old.tag.is_none(),
            _ => false,
        }
    } else {
        let armor = |i: &Item| (298..=317).contains(&i.id);
        if armor(new) && !armor(old) {
            true
        } else if armor(new) && armor(old) {
            // yj.c damageReduceAmount
            let (a, b) = (crate::items::armor_points(new.id), crate::items::armor_points(old.id));
            if a != b {
                a > b
            } else {
                tie
            }
        } else {
            false
        }
    }
}

/// ps.a(zx) (we 는 덮어씀: 탄 아기 좀비는 달걀(344)을 안 줍는다)
fn can_take(m: &Mob, it: &Item) -> bool {
    !(matches!(m.kind, Kind::Zombie | Kind::PigZombie) && it.id == 344 && m.child() && m.riding.is_some())
}

/// 몹 틱 뒤 한 번에 (정품은 몹마다 onLivingUpdate 안 — 순서 차이는 같은 아이템을 두 몹이 노릴 때만)
pub fn pick_up(srv: &mut Server) {
    // ---- sp1165b ---- 판다 bal.k.d spawnAtLocation (mobGriefing 과 무관)
    for (x, y, z, it) in super::panda::take_drops() {
        crate::entity::spawn_item(srv, x, y, z, it, false);
    }
    if !srv.level.rule_bool("mobGriefing") {
        return;
    }
    for k in 0..srv.mobs.list.len() {
        // ---- sp1165b ---- 1.16 판다는 bal.b(bcv) 로 덮어씀 (생성자 p(true) — 늘 줍는다)
        if srv.mobs.list[k].kind == Kind::M16(super::m16::N16::Panda) {
            super::panda::pick_up(srv, k);
            continue;
        }
        // ---- sp1165b ---- 1.16 여우 bah.e(bmb) · bah.b(bcv) (생성자 p(true))
        if srv.mobs.list[k].kind == Kind::M16(super::m16::N16::Fox) {
            super::fox::pick_up(srv, k);
            continue;
        }
        // ---- audit1165 ---- 1.16 피글린 바닥 금괴 줍기 → 물물교환
        if srv.mobs.list[k].kind == Kind::M16(super::m16::N16::Piglin) {
            super::m16::piglin_pick_up(srv, k);
            continue;
        }
        {
            let m = &srv.mobs.list[k];
            if !m.can_pick_up || !m.alive() || m.removed || m.kind == Kind::Villager {
                continue;
            }
        }
        let bb = srv.mobs.list[k].b.bb;
        let (x0, y0, z0, x1, y1, z1) = (bb.min.x - 1.0, bb.min.y, bb.min.z - 1.0, bb.max.x + 1.0, bb.max.y, bb.max.z + 1.0);
        let mut drops = Vec::new();
        let mut took = Vec::new();
        let mut packets = Vec::new();
        for e in srv.entities.iter_mut() {
            if e.removed {
                continue;
            }
            let crate::entity::Kind::Item { item, pickup_delay, thrower } = &e.kind else { continue };
            // uz.s() 줍기 지연
            if *pickup_delay > 0 {
                continue;
            }
            // uz 상자 0.25×0.25
            if !(e.x + 0.125 > x0 && e.x - 0.125 < x1 && e.y + 0.25 > y0 && e.y < y1 && e.z + 0.125 > z0 && e.z - 0.125 < z1) {
                continue;
            }
            let m = &mut srv.mobs.list[k];
            let slot = slot_of(item);
            let old = m.equipment[slot].clone();
            if !better(item, old.as_ref(), slot) || !can_take(m, item) {
                continue;
            }
            // 원래 것은 V.nextFloat() − 0.1 < 떨굼 확률 이면 pk.a(zx, 0) 로 떨굼
            if let Some(o) = old {
                if m.rng.next_float() - 0.1 < m.drop_chances[slot] {
                    drops.push((m.b.pos.x, m.b.pos.y, m.b.pos.z, o));
                }
            }
            if item.id == 264 {
                if let Some(t) = thrower.clone() {
                    took.push(t);
                }
            }
            m.equipment[slot] = Some(item.clone());
            // bj[슬롯] = 2 (늘 떨굼), bn = 영속
            m.drop_chances[slot] = 2.0;
            m.persistent = true;
            let (eid, me) = (e.eid, m.eid);
            e.removed = true;
            // pr.a(pk, int) onItemPickup → 추적하는 모두에게 S0D
            let mut c = crate::proto::Out::id(0x0D);
            c.varint(eid).varint(me);
            packets.push((m.b.pos.x, m.b.pos.z, c));
        }
        for (x, z, c) in packets {
            super::broadcast_near(srv, x, z, &c);
        }
        for (x, y, z, it) in drops {
            crate::entity::spawn_item(srv, x, y, z, it, false);
        }
        // ps.a: 다이아몬드를 던진 사람이 있으면 그 사람이 diamondsToYou (adm.a(String) 이름으로)
        for name in took {
            if let Some(t) = srv.players.iter().position(|p| p.name == name) {
                crate::achievement::trigger(srv, t, "diamondsToYou");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_and_compare_follow_ps() {
        assert_eq!(slot_of(&Item::new(86, 1, 0)), 4);
        assert_eq!(slot_of(&Item::new(310, 1, 0)), 4);
        assert_eq!(slot_of(&Item::new(311, 1, 0)), 3);
        assert_eq!(slot_of(&Item::new(313, 1, 0)), 1);
        assert_eq!(slot_of(&Item::new(267, 1, 0)), 0);
        // 칼: 없던 손엔 무엇이든, 칼 아닌 것 → 칼은 바꿈, 더 센 칼, 같으면 내구 값 큰 것
        assert!(better(&Item::new(1, 1, 0), None, 0));
        assert!(better(&Item::new(267, 1, 0), Some(&Item::new(1, 1, 0)), 0));
        assert!(!better(&Item::new(1, 1, 0), Some(&Item::new(267, 1, 0)), 0));
        assert!(better(&Item::new(276, 1, 0), Some(&Item::new(267, 1, 0)), 0));
        assert!(!better(&Item::new(268, 1, 0), Some(&Item::new(272, 1, 0)), 0));
        assert!(better(&Item::new(267, 1, 5), Some(&Item::new(267, 1, 0)), 0));
        // 활 둘은 태그만
        assert!(!better(&Item::new(261, 1, 9), Some(&Item::new(261, 1, 0)), 0));
        // 갑옷: 방어 값, 호박 머리 위에 갑옷은 바꿈, 갑옷 위에 호박은 안 바꿈
        assert!(better(&Item::new(310, 1, 0), Some(&Item::new(306, 1, 0)), 4));
        assert!(better(&Item::new(306, 1, 0), Some(&Item::new(86, 1, 0)), 4));
        assert!(!better(&Item::new(86, 1, 0), Some(&Item::new(306, 1, 0)), 4));
    }

    #[test]
    fn zombie_picks_up_better_sword_and_drops_old() {
        let mut srv = crate::server::test_server("mobloot", 2);
        let z = crate::mob::summon(&mut srv, Kind::Zombie, 0.5, 4.0, 0.5);
        {
            let m = srv.mobs.list.iter_mut().find(|m| m.eid == z).unwrap();
            m.can_pick_up = true;
            m.equipment[0] = Some(Item::new(267, 1, 0));
            m.drop_chances[0] = 2.0;
            m.equipment[4] = None;
        }
        crate::entity::spawn_item_delay(&mut srv, 1.0, 4.0, 0.5, Item::new(276, 1, 0), 0);
        crate::entity::spawn_item_delay(&mut srv, 0.5, 4.0, 1.0, Item::new(1, 1, 0), 0);
        pick_up(&mut srv);
        let m = srv.mobs.list.iter().find(|m| m.eid == z).unwrap();
        assert_eq!(m.equipment[0].as_ref().map(|i| i.id), Some(276), "다이아 칼로 바꿈");
        assert_eq!(m.drop_chances[0], 2.0);
        assert!(m.persistent);
        let items: Vec<i16> = srv.entities.iter().filter(|e| !e.removed).filter_map(|e| if let crate::entity::Kind::Item { item, .. } = &e.kind { Some(item.id) } else { None }).collect();
        assert!(items.contains(&267), "쥐고 있던 철 칼은 떨굼 (떨굼 확률 2) {items:?}");
        assert!(items.contains(&1), "돌은 칼보다 못해 안 주움");
        assert!(!items.contains(&276));
        // mobGriefing 거짓이면 안 주움
        srv.level.set_rule("mobGriefing", "false");
        crate::entity::spawn_item_delay(&mut srv, 1.0, 4.0, 0.5, Item::new(310, 1, 0), 0);
        pick_up(&mut srv);
        assert!(srv.mobs.list.iter().find(|m| m.eid == z).unwrap().equipment[4].is_none());
    }
}

#[cfg(test)]
mod giant_tests {
    use super::*;

    /// vs EntityGiantZombie: pm 53 "Giant", 크기 3.6×10.8, 눈 10.440001, 체력 100·속도 0.5·공격 50, AI 없음, 소리 game.hostile.*
    #[test]
    fn giant_summons_with_vanilla_numbers() {
        let mut srv = crate::server::test_server("giant", 2);
        let out = crate::cmd::run_at_perm(&mut srv, None, None, "summon Giant 0.5 4 0.5", (0.5, 4.0, 0.5));
        assert!(!crate::cmd::failed(&out), "{out:?}");
        let m = srv.mobs.list.iter().find(|m| m.kind == Kind::Giant).expect("거인");
        assert_eq!(Kind::from_save_id("Giant"), Some(Kind::Giant));
        assert_eq!(Kind::Giant.net_id(), 53);
        assert_eq!(Kind::Giant.size(), (0.6 * 6.0, 1.8 * 6.0));
        assert_eq!(m.eye_height(), 10.440001);
        assert_eq!((m.attrs.max_health, m.attrs.speed, m.attrs.attack), (100.0, 0.5, 50.0));
        assert_eq!(m.health, 100.0);
        assert!(m.tasks.entries.is_empty() && m.targets.entries.is_empty(), "vs 는 AI 과제가 없다");
        assert_eq!(Kind::Giant.hurt_sound(false), "game.hostile.hurt");
        assert_eq!(Kind::Giant.living_sound(), None);
    }
}
