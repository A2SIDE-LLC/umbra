//! ---- isrv12c ---- 1.12 자잘한 것: 코러스 열매(ahk)·서둘러/피로 공격 속도(uz)
use crate::proto::Item;

#[test]
fn chorus_fruit_teleports_and_cools() {
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    let mut s = crate::randtick::tests::overworld("v12-chorus");
    s.props.ver = crate::ver::SrvVer::V1_12_2;
    let _rx = crate::randtick::tests::add_player(&mut s, 8.5, 4.0, 8.5);
    s.players[0].inv.main[0] = Some(Item::new(432, 2, 0));
    s.players[0].inv.held = 0;
    s.players[0].food = 20;
    // 배불러도 먹기 시작 (늘 먹음)
    crate::items::use_item(&mut s, 0);
    assert!(s.players[0].using.is_some(), "코러스 열매는 h() 늘 먹음");
    crate::items::finish_eating(&mut s, 0);
    let p = &s.players[0];
    assert_eq!(p.inv.main[0].as_ref().map(|i| i.count), Some(1));
    assert!((p.x - 8.5).abs() <= 8.0 && (p.z - 8.5).abs() <= 8.0 && (p.x, p.z) != (8.5, 8.5), "순간이동 {} {}", p.x, p.z);
    assert_eq!(p.y, 4.0, "평지 위로 내려앉음");
    assert!(crate::v1122::combat::cooling(&s, 0, 432), "쿨다운 20");
    s.players[0].using = None;
    crate::items::use_item(&mut s, 0);
    assert!(s.players[0].using.is_none(), "쿨다운 중엔 못 먹음");
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}

/// vp.cB maxEntityCramming: 30 마리를 한 자리에 → 몇 틱 안에 6 피해 (규칙 0 이면 없음)
#[test]
fn entity_cramming_hurts() {
    for (rule, want) in [("24", true), ("0", false)] {
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut s = crate::randtick::tests::overworld(&format!("v12-cram{rule}"));
        s.props.ver = crate::ver::SrvVer::V1_12_2;
        s.level.set_rule("doMobSpawning", "false");
        s.level.set_rule("maxEntityCramming", rule);
        for _ in 0..30 {
            crate::cmd::run_at_perm(&mut s, None, None, "summon pig 8.5 4 8.5 {NoAI:1b}", (0.0, 4.0, 0.0));
        }
        assert_eq!(s.mobs.list.len(), 30);
        for _ in 0..20 {
            crate::mob::tick(&mut s);
        }
        let hurt = s.mobs.list.iter().any(|m| m.health < 10.0) || s.mobs.list.len() < 30;
        assert_eq!(hurt, want, "규칙 {rule}");
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    }
}

/// pa.a(ma) 손 1: 보조손 흙을 블록 위에 놓기 → 보조손 하나 줄고 주손은 그대로
#[test]
fn offhand_places_block() {
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    let mut s = crate::randtick::tests::overworld("v12-offplace");
    s.props.ver = crate::ver::SrvVer::V1_12_2;
    let _rx = crate::randtick::tests::add_player(&mut s, 5.5, 4.0, 8.5);
    s.players[0].inv.held = 0;
    s.players[0].inv.main[0] = Some(Item::new(276, 1, 0));
    s.players[0].inv.offhand = Some(Item::new(3, 5, 0));
    let mut o = crate::proto::Out(vec![]);
    o.pos(8, 3, 8).u8(1).slot(None).u8(8).u8(16).u8(8);
    crate::v1122::hand::use_offhand_block(&mut s, 0, &o.0);
    assert_eq!(s.world.get(8, 4, 8) >> 4, 3, "흙이 놓임");
    assert_eq!(s.players[0].inv.offhand.as_ref().map(|i| i.count), Some(4));
    assert_eq!(s.players[0].inv.main[0].as_ref().map(|i| i.id), Some(276));
    // aip.a 성공 → stat.useItem (1.12.2 qs.d 는 블록 아이템에도 등록)
    assert!(crate::stats::is_stat("stat.useItem.minecraft.dirt"));
    assert_eq!(crate::stats::get(&s.players[0].stats, "stat.useItem.minecraft.dirt"), 1);
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    assert!(!crate::stats::is_stat("stat.useItem.minecraft.dirt"), "1.8.9 는 블록 아이템 useItem 없음");
}

/// agi: 창 45 = 보조손, 시프트 클릭으로 방패는 보조손 · 겉날개는 가슴 칸
#[test]
fn player_window_offhand_slot() {
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    let mut s = crate::randtick::tests::overworld("v12-win45");
    s.props.ver = crate::ver::SrvVer::V1_12_2;
    let _rx = crate::randtick::tests::add_player(&mut s, 5.5, 4.0, 8.5);
    let mut w = crate::container::Window::player();
    assert_eq!(w.slots.len(), 46);
    s.players[0].inv.main[9] = Some(Item::new(442, 1, 0));
    s.players[0].inv.main[10] = Some(Item::new(443, 1, 0));
    crate::container::click(&mut s, 0, &mut w, 9, 0, 1);
    assert_eq!(s.players[0].inv.offhand.as_ref().map(|i| i.id), Some(442), "방패 → 보조손");
    crate::container::click(&mut s, 0, &mut w, 10, 0, 1);
    assert_eq!(s.players[0].inv.armor[2].as_ref().map(|i| i.id), Some(443), "겉날개 → 가슴 (aec 38)");
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    assert_eq!(crate::container::Window::player().slots.len(), 45, "1.8.9 는 45 칸 그대로");
}

/// bc.a type=: 1.12 등록 이름 (nf — 소문자·minecraft: 선택)
#[test]
fn selector_type_uses_112_names() {
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    let mut s = crate::randtick::tests::overworld("v12-seltype");
    s.props.ver = crate::ver::SrvVer::V1_12_2;
    s.level.set_rule("doMobSpawning", "false");
    let run = |s: &mut crate::server::Server, l: &str| crate::cmd::run_at_perm(s, None, None, l, (0.0, 4.0, 0.0));
    run(&mut s, "summon zombie 3 4 3 {NoAI:1b}");
    run(&mut s, "summon husk 5 4 5 {NoAI:1b}");
    assert!(run(&mut s, "testfor @e[type=zombie]")[0].contains("commands.testfor.success"));
    assert!(run(&mut s, "testfor @e[type=husk]")[0].contains("commands.testfor.success"));
    assert!(!run(&mut s, "testfor @e[type=pig]").iter().any(|l| l.contains("commands.testfor.success")), "돼지 없음");
    assert!(run(&mut s, "testfor @e[type=Zombie]")[0].contains("commands.testfor.success"), "nf 가 소문자로");
    assert!(run(&mut s, "testfor @e[type=PigZombie]")[0].contains("commands.generic.entity.invalidType"), "옛 이름");
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}
