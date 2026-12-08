//! 헤드리스 시험: 인챈트 테이블 (C11), 물약 마시기 (S1D), 양조대 (400틱), 활·화살 (맞힘·박힘·줍기).
mod common;
mod wins;
use common::tmp;
use mc189_isrv::proto::{Buf, Item, Out};
use mc189_isrv::start;
use wins::{flat, it, join, join_as, T};

fn health(t: &T) -> Option<f32> {
    t.bot.health.map(|h| h.0)
}

fn xp_level(t: &T) -> Option<i32> {
    t.bot.log.iter().rev().find(|p| p[0] == 0x1F).map(|p| {
        let mut b = Buf::new(p);
        b.varint().unwrap();
        b.f32().unwrap();
        b.varint().unwrap()
    })
}

/// S0E 종류 60 (화살) 개수
fn arrow_spawns(b: &common::Bot) -> usize {
    b.log.iter().filter(|p| p[0] == 0x0E).filter(|p| {
        let mut q = Buf::new(p);
        q.varint().unwrap();
        q.varint().unwrap();
        q.u8().unwrap() == 60
    }).count()
}

fn look(t: &mut T, yaw: f32, pitch: f32) {
    let mut o = Out::id(0x05);
    o.f32(yaw).f32(pitch).bool(true);
    t.bot.send(o);
}

fn use_held(t: &mut T, held: Option<Item>) {
    let mut o = Out::id(0x08);
    o.pos(-1, -1, -1).u8(255).slot(held.as_ref()).u8(0).u8(0).u8(0);
    t.bot.send(o);
}

fn release(t: &mut T) {
    let mut o = Out::id(0x07);
    o.u8(5).pos(0, 0, 0).u8(255);
    t.bot.send(o);
}

#[test]
fn enchanting_table_and_drinking() {
    let dir = tmp("ench");
    let h = start(flat(&dir, 1)).unwrap();
    let mut t = join(h.port);
    t.bot.moveto(0.5, 4.0, 0.5, true);
    t.give(36, it(116, 1, 0));
    t.bot.place(2, 3, 2, 1, Some(Item::new(116, 1, 0)));
    assert!(t.bot.until(3.0, |b| b.block(2, 4, 2) == Some(116 << 4)), "인챈트 테이블");
    t.give(36, it(276, 1, 0));
    t.give(37, it(351, 5, 4));
    t.bot.chat("/gamemode 0");
    t.bot.chat("/xp 30L");
    assert!(t.bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x1F)), "S1F");
    t.pump(0.3);
    assert_eq!(xp_level(&t), Some(30));
    let (wid, n) = t.open(2, 4, 2, "minecraft:enchanting_table");
    assert_eq!(n, 0);
    // 창: 0 아이템 1 청금석, 2..29 가방, 29..38 단축칸
    assert!(t.click(wid, 29, 0, 1, it(276, 1, 0)), "칼 shift → 0");
    assert_eq!(t.w.get(wid, 0), it(276, 1, 0));
    assert!(t.click(wid, 30, 0, 1, it(351, 5, 4)), "청금석 shift → 1");
    assert_eq!(t.w.get(wid, 1), it(351, 5, 4));
    // 책장 없음: 0 칸은 늘 ≥1 (정품: 칸 k 는 k+1 미만이면 0), 미리보기 id ≥ 0
    assert!(t.wait(2.0, |w| (0..7).all(|k| w.props.contains_key(&(wid, k))) && w.props[&(wid, 0)] > 0 && w.props[&(wid, 4)] >= 0), "레벨 {:?}", t.w.props);
    let lv1 = t.w.props[&(wid, 0)];
    let clue = t.w.props[&(wid, 4)];
    assert!((1..=8).contains(&lv1), "책장 없으면 첫 칸 1..8: {lv1}");
    let seed1 = t.w.props.get(&(wid, 3)).copied();
    let mut o = Out::id(0x11);
    o.u8(wid).i8(0);
    t.bot.send(o);
    assert!(t.wait(3.0, |w| w.get(wid, 0).is_some_and(|s| s.tag.is_some())), "인챈트됨");
    let sword = t.w.get(wid, 0).unwrap();
    let ench = sword.tag.as_ref().unwrap().list("ench");
    assert!(!ench.is_empty());
    // 미리보기로 보인 인챈트가 실제로 붙어야 (정품: 같은 씨앗)
    let ids: Vec<(i64, i64)> = ench.iter().filter_map(|e| e.compound()).map(|c| (c.int("id"), c.int("lvl"))).collect();
    assert!(ids.contains(&((clue & 255) as i64, (clue >> 8) as i64)), "미리보기 {clue:#x} ∈ {ids:?}");
    assert!(t.wait(2.0, |w| w.get(wid, 1) == it(351, 4, 4)), "청금석 1 씀");
    assert!(t.bot.until(2.0, |_| true));
    t.pump(0.3);
    assert_eq!(xp_level(&t), Some(29), "레벨 1 씀");
    // 새 씨앗 → 미리보기 칸이 다시 계산되거나 (인챈트된 칼은 다시 못 함 → 0)
    assert!(t.wait(2.0, |w| w.props.get(&(wid, 0)) == Some(&0)), "인챈트된 것은 다시 0");
    let _ = seed1;
    t.close(wid);

    // 재생 물약 (8193) 마시기 → S1D 10, 유리병 (닫을 때 칼·청금석은 떨어져 단축칸 0 이 비었음)
    t.bot.chat("/give host potion 1 8193");
    assert!(t.wait(3.0, |w| w.get(0, 36) == it(373, 1, 8193)), "물약 받기: {:?}", t.w.get(0, 36));
    use_held(&mut t, it(373, 1, 8193));
    let eid = t.bot.eid;
    assert!(t.bot.until(4.0, |b| b.log.iter().any(|p| {
        let mut q = Buf::new(p);
        q.varint().unwrap() == 0x1D && q.varint().unwrap() == eid && q.i8().unwrap() == 10 && q.i8().unwrap() == 0 && q.varint().unwrap() > 800
    })), "S1D 재생 (10, 세기 0, 900틱)");
    assert!(t.wait(2.0, |w| w.get(0, 36) == it(374, 1, 0)), "유리병: {:?}", t.w.get(0, 36));
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn brewing_awkward_potion() {
    let dir = tmp("brew");
    let h = start(flat(&dir, 1)).unwrap();
    let mut t = join(h.port);
    t.bot.moveto(0.5, 4.0, 0.5, true);
    t.give(36, it(379, 1, 0));
    t.bot.place(2, 3, 2, 1, Some(Item::new(379, 1, 0)));
    assert!(t.bot.until(3.0, |b| b.block(2, 4, 2).is_some_and(|s| s >> 4 == 117)), "양조대 놓기: {:?}", t.bot.block(2, 4, 2));
    t.give(36, it(373, 1, 0));
    t.give(37, it(373, 1, 0));
    t.give(38, it(372, 2, 0));
    let (wid, n) = t.open(2, 4, 2, "minecraft:brewing_stand");
    assert_eq!(n, 4);
    // 창: 0..2 물약 3 재료, 4..31 가방, 31..40 단축칸
    assert!(t.click(wid, 33, 0, 1, it(372, 2, 0)), "사마귀 → 3");
    assert_eq!(t.w.get(wid, 3), it(372, 2, 0));
    assert!(t.click(wid, 31, 0, 1, it(373, 1, 0)), "물병 → 0");
    assert!(t.click(wid, 32, 0, 1, it(373, 1, 0)), "물병 → 1");
    assert!(t.wait(2.0, |w| w.props.get(&(wid, 0)).is_some_and(|&b| b > 380)), "양조 시작 {:?}", t.w.props);
    assert!(t.bot.until(2.0, |b| b.block(2, 4, 2).is_some_and(|s| s & 7 == 3)), "병 꽂힘 meta 3: {:?}", t.bot.block(2, 4, 2));
    assert!(t.wait(22.0, |w| w.get(wid, 0) == it(373, 1, 16) && w.get(wid, 1) == it(373, 1, 16)), "이상한 물약 16: {:?}", t.w.get(wid, 0));
    assert!(t.wait(2.0, |w| w.get(wid, 3) == it(372, 1, 0)), "사마귀 하나 씀");
    t.pump(0.5);
    assert_eq!(t.w.props.get(&(wid, 0)), Some(&0), "이상한 물약에 사마귀는 더 안 됨");
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bow_hits_player_and_arrow_pickup() {
    let dir = tmp("bow");
    let h = start(flat(&dir, 0)).unwrap();
    let mut a = join(h.port);
    let mut b = join_as(h.port, "target");
    a.bot.chat("/give host bow 1");
    a.bot.chat("/give host arrow 3");
    a.wait(3.0, |w| (9..45).filter_map(|k| w.get(0, k)).any(|s| s.id == 262));
    a.bot.moveto(0.5, 4.0, 0.5, true);
    b.bot.moveto(0.5, 4.0, 8.5, true);
    // lf.bP: 들어온 뒤 60틱은 피해 없음 (통합 서버는 낙하도 막힘 — lf.a(ow,float) 의 b.ae()&&cr() 갈래) — 지나가길 기다린다
    b.pump(3.3);
    let hp0 = health(&b).unwrap_or(20.0);
    assert_eq!(hp0, 20.0);
    // 활은 단축칸 0 (give 가 처음 빈칸에), 남쪽 (+z, yaw 0) 으로 수평
    look(&mut a, 0.0, 0.0);
    a.pump(0.2);
    let bow = a.w.get(0, 36);
    assert_eq!(bow.as_ref().map(|s| s.id), Some(261), "활이 단축칸 0");
    use_held(&mut a, bow.clone());
    a.pump(1.2);
    release(&mut a);
    assert!(a.bot.until(2.0, |bb| arrow_spawns(bb) == 1), "화살 S0E 60");
    // 맞으면 체력이 준다 (힘껏: 속도 3 × 2 = 6 이상)
    assert!(b.bot.until(3.0, |bb| bb.health.is_some_and(|h| h.0 < 20.0)), "맞음: {:?}", b.bot.health);
    let hp1 = health(&b).unwrap();
    assert!(hp1 <= 20.0 - 6.0 + 0.01 && hp1 >= 20.0 - 11.0, "피해 {}", 20.0 - hp1);
    assert!(a.bot.until(1.0, |bb| bb.log.iter().any(|p| p[0] == 0x2B && p.get(1) == Some(&6))), "S2B 6 맞힘 소리");
    let arrows = |t: &T| (9..45).filter_map(|k| t.w.get(0, k)).filter(|s| s.id == 262).map(|s| s.count as i32).sum::<i32>();
    a.pump(0.3);
    assert_eq!(arrows(&a), 2, "화살 하나 씀");
    let bow_now = a.w.get(0, 36).unwrap();
    assert_eq!(bow_now.damage, 1, "활 닳음");
    // 바로 앞 땅으로 쏘고 (박힘) 걸어가 줍기
    look(&mut a, 0.0, 60.0);
    a.pump(0.2);
    use_held(&mut a, Some(bow_now.clone()));
    a.pump(1.2);
    release(&mut a);
    a.pump(1.5);
    let collected = a.bot.collected;
    a.pump(1.0);
    let n = arrows(&a);
    assert!(a.bot.collected > collected || n == 2, "줍기 (S0D) 또는 이미 주움: {n}");
    assert!(a.wait(3.0, |w| (9..45).filter_map(|k| w.get(0, k)).filter(|s| s.id == 262).map(|s| s.count as i32).sum::<i32>() == 2), "주운 뒤 화살 2");
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn anvil_repair_combine_rename() {
    let dir = tmp("anvil");
    let h = start(flat(&dir, 1)).unwrap();
    let mut t = join(h.port);
    t.bot.moveto(0.5, 4.0, 0.5, true);
    t.give(36, it(145, 1, 0));
    t.bot.place(2, 3, 2, 1, Some(Item::new(145, 1, 0)));
    assert!(t.bot.until(3.0, |b| b.block(2, 4, 2).is_some_and(|s| s >> 4 == 145)), "모루");
    // 닳은 다이아 칼 (1000) + 다이아 2 → 한 개에 390 씩 (1561/4) 고침
    t.give(36, it(276, 1, 1000));
    t.give(37, it(264, 2, 0));
    t.bot.chat("/gamemode 0");
    t.bot.chat("/xp 10L");
    t.pump(0.5);
    let (wid, _) = t.open(2, 4, 2, "minecraft:anvil");
    assert!(t.pick(wid, 30, 0) && t.pick(wid, 0, 0), "칼 → 0");
    assert!(t.pick(wid, 31, 0) && t.pick(wid, 1, 0), "다이아 → 1");
    assert!(t.wait(2.0, |w| w.get(wid, 2).is_some_and(|s| s.damage == 220)), "고친 칼 1000-390-390=220: {:?}", t.w.get(wid, 2));
    assert!(t.wait(1.0, |w| w.props.get(&(wid, 0)) == Some(&2)), "비용 = 재료 2개: {:?}", t.w.props);
    let out = t.w.get(wid, 2).unwrap();
    assert!(t.pick(wid, 2, 0), "결과 집기");
    assert_eq!(t.w.cursor.as_ref().map(|c| c.damage), Some(220));
    assert_eq!(out.tag.as_ref().map(|t| t.int("RepairCost")), Some(1), "RepairCost 0*2+1");
    assert!(t.wait(2.0, |w| w.get(wid, 0).is_none() && w.get(wid, 1).is_none()), "재료 다 씀");
    assert!(t.bot.until(2.0, |b| b.log.iter().rev().find(|p| p[0] == 0x1F).is_some_and(|p| {
        let mut q = Buf::new(p);
        q.varint().unwrap();
        q.f32().unwrap();
        q.varint().unwrap() == 8
    })), "레벨 10-2=8");
    // 이름 바꾸기: 칼을 다시 0 에 → MC|ItemName "시험검" → 비용 RepairCost 1 + 1
    assert!(t.pick(wid, 0, 0), "칼 다시 0");
    let mut o = Out::id(0x17);
    o.string("MC|ItemName").string("시험검");
    t.bot.send(o);
    assert!(t.wait(2.0, |w| w.get(wid, 2).is_some_and(|s| s.tag.as_ref().and_then(|t| t.compound("display")).is_some_and(|d| d.str("Name") == "시험검"))), "이름: {:?}", t.w.get(wid, 2));
    assert!(t.wait(1.0, |w| w.props.get(&(wid, 0)) == Some(&2)), "이름 비용 1 + 전의 RepairCost 1: {:?}", t.w.props);
    // 기본 이름(en_US "Diamond Sword") 을 보내면 이름 비용 없음 → 결과 없음
    let mut o = Out::id(0x17);
    o.string("MC|ItemName").string("Diamond Sword");
    t.bot.send(o);
    assert!(t.wait(2.0, |w| w.get(wid, 2).is_none()), "바뀐 것 없으면 결과 없음");
    t.close(wid);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
