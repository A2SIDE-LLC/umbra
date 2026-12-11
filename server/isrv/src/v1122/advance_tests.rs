//! ---- isrv12 / isrv12b ---- 발전 과제 시험

use super::*;

fn ix(k: &str) -> usize {
    index(k).unwrap_or_else(|| panic!("{k}"))
}

#[test]
fn date_round_trip() {
    assert_eq!(fmt_date(0), "1970-01-01 00:00:00 +0000");
    let t = 1_794_000_000_000i64;
    assert_eq!(parse_date(&fmt_date(t)), Some(t));
    assert_eq!(parse_date("1970-01-01 09:00:00 +0900"), Some(0));
}

/// 표: 55개 · 탭 뿌리 5 · story 좌표는 정품 서버 0x4D 를 받은 값 (예전 표) 과 같다
#[test]
fn table_matches_vanilla_story() {
    // ---- isrv12c ---- 표시 있는 55 + 조합법 발전 과제 433 (recipes/root 와 그 아래)
    assert_eq!(ADV.len(), 488);
    assert_eq!(ADV.iter().filter(|a| a.disp.is_some()).count(), 55);
    assert_eq!(ADV.iter().filter(|a| a.parent.is_none() && a.disp.is_some()).count(), 5);
    assert!(ADV[ix("recipes/root")].disp.is_none() && ADV[ix("recipes/root")].parent.is_none());
    assert_eq!(ROOT, ix("story/root"));
    let at = |k: &str| { let d = ADV[ix(k)].disp.as_ref().unwrap(); (d.x, d.y) };
    for (k, x, y) in [
        ("story/root", 0.0, 1.25), ("story/mine_stone", 1.0, 1.25), ("story/upgrade_tools", 2.0, 1.25), ("story/smelt_iron", 3.0, 1.25),
        ("story/obtain_armor", 4.0, 0.0), ("story/lava_bucket", 4.0, 1.0), ("story/iron_tools", 4.0, 2.5), ("story/form_obsidian", 5.0, 1.0),
        ("story/mine_diamond", 5.0, 2.5), ("story/enter_the_nether", 6.0, 1.0), ("story/shiny_gear", 6.0, 2.0),
    ] {
        assert_eq!(at(k), (x, y), "{k}");
    }
    // 숨김·도전 틀·경험치 보상
    let at_ = &ADV[ix("adventure/adventuring_time")];
    assert_eq!((at_.disp.as_ref().unwrap().frame, at_.xp, at_.criteria.len()), (1, 500, 36));
    assert!(ADV[ix("nether/all_effects")].disp.as_ref().unwrap().hidden);
    // 모든 아이콘 이름을 1.12 서버 아이템 표에서 찾는다
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    for d in ADV.iter().filter_map(|a| a.disp.as_ref()) {
        assert!(crate::block::item_by_name(d.icon).is_some(), "아이콘 {}", d.icon);
    }
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}

#[test]
fn visibility_follows_np() {
    let mut p = Progress::new(None);
    assert!(p.flush().is_none(), "아무것도 안 했으면 아무것도 안 보임");
    assert_eq!(p.grant(ROOT, 0, 1000), Some(false), "뿌리는 announce_to_chat false");
    let o = p.flush().unwrap();
    assert_eq!(o.0[1], 0, "첫 틱이 지났으면 reset 아님");
    let ms = ix("story/mine_stone");
    let ut = ix("story/upgrade_tools");
    assert!(p.visible.contains(&ROOT) && p.visible.contains(&ms) && p.visible.contains(&ut));
    assert!(!p.visible.contains(&ix("story/smelt_iron")));
    assert_eq!(p.grant(ms, 0, 2000), Some(true));
    p.flush().unwrap();
    assert!(p.visible.contains(&ix("story/smelt_iron")) && !p.visible.contains(&ix("story/obtain_armor")));
    // 갑옷은 하나만 있어도 (요구 한 무리)
    let oa = ix("story/obtain_armor");
    p.grant(oa, 2, 3000);
    assert!(p.done(oa));
    let j = p.to_json();
    assert_eq!(j["minecraft:story/obtain_armor"]["done"], true);
    let back = Progress::new(Some(&j));
    assert!(back.done(ROOT) && back.done(ms) && back.done(oa) && !back.done(ut));
}

/// np.f: 숨김(hidden) 은 다 하기 전엔 부모가 다 해도 안 보인다
#[test]
fn hidden_stays_hidden() {
    let mut p = Progress::new(None);
    let root = ix("nether/root");
    let brew = ix("nether/brew_potion");
    let all = ix("nether/all_effects");
    p.grant(root, 0, 1);
    p.grant(ix("nether/find_fortress"), 0, 1);
    p.grant(ix("nether/obtain_blaze_rod"), 0, 1);
    p.grant(brew, 0, 1);
    p.flush();
    assert!(p.visible.contains(&ix("nether/all_potions")));
    assert!(!p.visible.contains(&all), "모든 효과는 숨김");
}

#[test]
fn predicates() {
    let it = |id: i16, d: i16| crate::proto::Item { id, count: 1, damage: d, tag: None };
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    assert!(item_ok(&serde_json::json!({"item": "minecraft:skull", "data": 1}), &it(397, 1)));
    assert!(!item_ok(&serde_json::json!({"item": "minecraft:skull", "data": 1}), &it(397, 0)));
    assert!(item_ok(&serde_json::json!({"item": "minecraft:totem_of_undying"}), &it(449, 0)));
    assert!(!item_ok(&serde_json::json!({"item": "minecraft:apple", "nbt": "{}"}), &it(260, 0)), "모르는 키는 거짓");
    assert!(range_ok(Some(&serde_json::json!({"min": 50})), 51.0) && !range_ok(Some(&serde_json::json!({"min": 50})), 49.0));
    assert!(range_ok(Some(&serde_json::json!(4)), 4.0));
    let d = Dmg { projectile: true, direct: Some("fireball"), ..Default::default() };
    assert!(source_ok(&serde_json::json!({"is_projectile": true, "direct_entity": {"type": "minecraft:fireball"}}), &d));
    assert!(!source_ok(&serde_json::json!({"is_projectile": true, "direct_entity": {"type": "minecraft:arrow"}}), &d));
    assert!(damage_ok(&serde_json::json!({"type": {"is_projectile": true}, "blocked": true}), &d, true, 3.0));
    assert!(!damage_ok(&serde_json::json!({"type": {"is_projectile": true}, "blocked": true}), &d, false, 3.0));
    assert_eq!(biome_id("mutated_mesa_clear_rock"), Some(167));
    assert_eq!(effect_id("levitation"), Some(25));
    let mut t = crate::nbt::Compound::new();
    t.set("id", crate::nbt::Tag::Str("Skeleton".into()));
    t.set("SkeletonType", crate::nbt::Tag::Byte(1));
    assert_eq!(super::super::names::name_of_saved(&t), Some("wither_skeleton"));
    t.set("SkeletonType", crate::nbt::Tag::Byte(0));
    assert_eq!(super::super::names::name_of_saved(&t), Some("skeleton"));
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}

#[test]
fn triggers_totem_summon_gateway_and_durability() {
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    let mut srv = crate::server::test_server("v12adv_trig", 2);
    srv.props.ver = crate::ver::SrvVer::V1_12_2;
    let (conn, rx) = crate::conn::Conn::test();
    std::mem::forget(rx);
    let mut p = crate::player::Player::new(1, "adv".into(), 1, conn);
    p.joined = true;
    p.adv12 = Progress::new(None);
    p.inv.offhand = Some(crate::proto::Item::new(super::super::shield::TOTEM, 1, 0));
    srv.players.push(p);

    // 1) used_totem via shield::totem
    assert!(super::super::shield::totem(&mut srv, 0, false));
    assert!(srv.players[0].adv12.done(ix("adventure/totem_of_undying")));

    // 2) summoned_entity: iron golem & ender dragon
    summoned(&mut srv, 0, Ent { name: Some("villager_golem"), pos: (0.0, 64.0, 0.0) });
    assert!(srv.players[0].adv12.done(ix("adventure/summon_iron_golem")));
    summoned(&mut srv, 0, Ent { name: Some("ender_dragon"), pos: (0.0, 128.0, 0.0) });
    assert!(srv.players[0].adv12.done(ix("end/respawn_dragon")));

    // 3) enter_block: end_gateway (209)
    entered_block(&mut srv, 0, isrv_worldgen::end::END_GATEWAY);
    assert!(srv.players[0].adv12.done(ix("end/enter_end_gateway")));

    // 4) item_durability_changed: breaking diamond hoe (293, max_damage 1561)
    let hoe = crate::proto::Item::new(293, 1, 1561);
    on_item_damaged(&mut srv, 0, &hoe, 1562);
    assert!(srv.players[0].adv12.done(ix("husbandry/break_diamond_hoe")));

    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}
