//! 헤드리스 시험: 조합(2x2·작업대·shift 일괄)·상자 넣고 빼기·큰 상자·화로 굽기·경험치 구슬·저장 후 다시 열기.
//! 서버는 127.0.0.1:0, 프로토콜 클라(tests/common)로만 붙는다.
mod common;
mod wins;
use common::tmp;
use mc189_isrv::proto::{Buf, Item};
use mc189_isrv::start;
use wins::{flat, it, join};

#[test]
fn crafting_2x2_workbench_shift_batch() {
    let dir = tmp("craft");
    let h = start(flat(&dir, 1)).unwrap();
    let mut t = join(h.port);
    t.bot.moveto(0.5, 4.0, 0.5, true);
    // 2x2: 참나무 원목 3개 → 판자 4개 표시, shift 로 3번 = 12개
    t.give(36, it(17, 3, 0));
    t.pump(0.2);
    assert!(t.pick(0, 36, 0), "원목 집기");
    assert_eq!(t.w.cursor, it(17, 3, 0));
    assert!(t.pick(0, 1, 0), "조합칸에 놓기");
    assert!(t.wait(2.0, |w| w.get(0, 0) == it(5, 4, 0)), "2x2 결과 판자 4: {:?}", t.w.get(0, 0));
    // xy.b(0): 결과 칸 shift — 돌려주는 값은 처음 결과 복사본
    assert!(t.click(0, 0, 0, 1, it(5, 4, 0)), "shift 조합 수락");
    t.pump(0.2);
    assert_eq!(t.w.get(0, 1), None, "원목 다 씀");
    assert_eq!(t.w.get(0, 0), None, "결과 칸 비움");
    let planks: i32 = (9..45).filter_map(|k| t.w.get(0, k)).filter(|i| i.id == 5).map(|i| i.count as i32).sum();
    assert_eq!(planks, 12, "판자 일괄 조합");
    // 작업대 놓고 열기 → 3x3 곡괭이 (판자 3 위줄 + 막대 2)
    t.give(36, it(58, 1, 0));
    t.pump(0.1);
    t.bot.place(2, 3, 2, 1, Some(Item::new(58, 1, 0)));
    assert!(t.bot.until(3.0, |b| b.block(2, 4, 2) == Some(58 << 4)), "작업대 놓기");
    t.give(36, it(4, 3, 0)); // 조약돌 3
    t.give(37, it(280, 2, 0)); // 막대 2
    t.pump(0.2);
    let (wid, n) = t.open(2, 4, 2, "minecraft:crafting_table");
    assert_eq!(n, 0, "작업대 창 칸 수는 0 (정품 S2D)");
    assert!(wid >= 1 && wid <= 100);
    // 작업대 창: 0 결과, 1..9 격자, 10..36 가방, 37..45 단축칸
    assert_eq!(t.w.get(wid, 37), it(4, 3, 0));
    assert!(t.pick(wid, 37, 0));
    for k in 1..=3 {
        assert!(t.pick(wid, k, 1), "조약돌 하나씩 (오른쪽 클릭)");
    }
    assert!(t.pick(wid, 38, 0));
    assert!(t.pick(wid, 5, 1));
    assert!(t.pick(wid, 8, 1));
    assert!(t.wait(2.0, |w| w.get(wid, 0) == it(274, 1, 0)), "돌 곡괭이 결과: {:?}", t.w.get(wid, 0));
    // 결과 집기 → 격자 소모
    assert!(t.pick(wid, 0, 0));
    assert_eq!(t.w.cursor, it(274, 1, 0));
    assert_eq!(t.w.get(wid, 1), None);
    assert_eq!(t.w.get(wid, 5), None);
    // 틀린 claimed → 거절 + S30 다시 보냄 (서버에선 곡괭이가 20칸에 놓였다)
    assert!(!t.click(wid, 20, 0, 0, it(1, 1, 0)), "틀린 claimed 는 거절");
    assert!(t.wait(2.0, |w| w.get(wid, 20) == it(274, 1, 0) && w.cursor.is_none()), "거절 후 서버 상태로 다시 맞춤");
    // 확인(C0F) 뒤에는 다시 받는다: 곡괭이 집고, 흙 하나를 격자에 두고 닫으면 둘 다 떨어진다
    assert!(t.pick(wid, 20, 0), "C0F 뒤 클릭 수락");
    assert_eq!(t.w.cursor, it(274, 1, 0));
    let spawned = t.bot.spawned.len();
    t.close(wid);
    t.give(39, it(3, 1, 0));
    let (wid, _) = t.open(2, 4, 2, "minecraft:crafting_table");
    assert!(t.pick(wid, 39 + 1, 0));
    assert!(t.pick(wid, 5, 0));
    t.close(wid);
    t.pump(0.3);
    assert!(t.bot.spawned.len() >= spawned + 2, "닫을 때 커서·격자 아이템 떨굼: {}", t.bot.spawned.len() - spawned);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn chest_put_take_double_and_persist() {
    let dir = tmp("chest");
    {
        let h = start(flat(&dir, 1)).unwrap();
        let mut t = join(h.port);
        t.bot.moveto(0.5, 4.0, 0.5, true);
        t.give(36, it(54, 2, 0));
        t.pump(0.2);
        t.bot.place(2, 3, 2, 1, Some(Item::new(54, 2, 0)));
        assert!(t.bot.until(3.0, |b| b.block(2, 4, 2).is_some_and(|s| s >> 4 == 54)), "상자 1");
        let (wid, n) = t.open(2, 4, 2, "minecraft:chest");
        assert_eq!(n, 27);
        // 다이아몬드 10개를 가방에 넣고 shift 로 상자에
        t.close(wid);
        t.give(37, it(264, 10, 0));
        t.give(38, Some(Item { id: 276, count: 1, damage: 5, tag: Some(name_tag("시험칼")) }));
        t.pump(0.2);
        let (wid, _) = t.open(2, 4, 2, "minecraft:chest");
        // 상자 창: 0..27 상자, 27..54 가방, 54..63 단축칸
        assert!(t.click(wid, 55, 0, 1, it(264, 10, 0)), "shift 넣기");
        assert_eq!(t.w.get(wid, 0), it(264, 10, 0));
        assert_eq!(t.w.get(wid, 55), None);
        let sword = t.w.get(wid, 56);
        assert!(t.click(wid, 56, 0, 1, sword.clone()));
        assert_eq!(t.w.get(wid, 1), sword, "NBT 붙은 칼");
        // 다이아 반 덜어 빼기 (오른쪽 클릭 = 5개) → 가방 빈칸에
        assert!(t.pick(wid, 0, 1));
        assert_eq!(t.w.cursor, it(264, 5, 0));
        assert_eq!(t.w.get(wid, 0), it(264, 5, 0));
        assert!(t.pick(wid, 60, 0));
        assert_eq!(t.w.get(wid, 60), it(264, 5, 0));
        t.close(wid);
        // 옆에 하나 더 → 큰 상자 (54칸). 2,4,2 가 북/서쪽 우선이 아니므로 3,4,2 는 둘째 반쪽
        t.give(36, it(54, 1, 0));
        t.pump(0.1);
        t.bot.place(3, 3, 2, 1, Some(Item::new(54, 1, 0)));
        assert!(t.bot.until(3.0, |b| b.block(3, 4, 2).is_some_and(|s| s >> 4 == 54)), "상자 2");
        // 셋째 상자는 큰 상자 옆에 못 놓는다 (afs.d canPlaceBlockAt)
        t.bot.place(4, 3, 2, 1, Some(Item::new(54, 1, 0)));
        t.pump(0.3);
        assert_eq!(t.bot.block(4, 4, 2), Some(0), "큰 상자 옆 셋째 상자 금지");
        let (wid, n) = t.open(3, 4, 2, "minecraft:chest");
        assert_eq!(n, 54, "큰 상자");
        assert_eq!(t.w.get(wid, 0), it(264, 5, 0), "서쪽(2,4,2) 반쪽이 앞");
        t.close(wid);
        // 큰 상자 뒤쪽 반(27..)에 넣기: 커서로 판자 7개
        t.give(39, it(5, 7, 0));
        let gw = t.open(3, 4, 2, "minecraft:chest").0;
        assert!(t.pick(gw, 54 + 27 + 3, 0), "단축칸 판자 집기"); // 54칸 + 가방27 + 단축 3 = 84
        assert!(t.pick(gw, 30, 0), "뒤쪽 반쪽 30칸에 놓기");
        assert_eq!(t.w.get(gw, 30), it(5, 7, 0));
        t.close(gw);
        t.bot.chat("/save-all");
        t.pump(0.5);
        h.stop();
    }
    // 다시 띄워 열기 → 그대로
    {
        let h = start(flat(&dir, 1)).unwrap();
        let mut t = join(h.port);
        t.bot.moveto(0.5, 4.0, 0.5, true);
        t.pump(0.2);
        let (wid, n) = t.open(2, 4, 2, "minecraft:chest");
        assert_eq!(n, 54);
        assert_eq!(t.w.get(wid, 0), it(264, 5, 0), "저장 후 다이아");
        let s = t.w.get(wid, 1).expect("저장 후 칼");
        assert_eq!((s.id, s.damage), (276, 5));
        assert_eq!(s.tag, Some(name_tag("시험칼")), "칼 NBT 유지");
        assert_eq!(t.w.get(wid, 30), it(5, 7, 0), "저장 후 뒤쪽 반쪽");
        t.close(wid);
        // 부수면 내용물이 떨어진다
        let before = t.bot.spawned.len();
        t.bot.dig(0, 3, 4, 2);
        assert!(t.bot.until(3.0, |b| b.block(3, 4, 2) == Some(0)));
        t.pump(0.3);
        assert!(t.bot.spawned.len() > before, "부순 상자 내용물");
        h.stop();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn name_tag(s: &str) -> mc189_isrv::nbt::Compound {
    use mc189_isrv::nbt::{Compound, Tag};
    Compound(vec![("display".to_string(), Tag::Compound(Compound(vec![("Name".to_string(), Tag::Str(s.into()))])))])
}

#[test]
fn furnace_smelt_progress_xp_and_persist() {
    let dir = tmp("furnace");
    {
        let h = start(flat(&dir, 0)).unwrap();
        let mut t = join(h.port);
        t.bot.chat("/gamemode 1");
        t.pump(0.3);
        t.bot.moveto(0.5, 4.0, 0.5, true);
        t.give(36, it(61, 1, 0));
        t.pump(0.1);
        t.bot.place(2, 3, 2, 1, Some(Item::new(61, 1, 0)));
        assert!(t.bot.until(3.0, |b| b.block(2, 4, 2).is_some_and(|s| s >> 4 == 61)), "화로 놓기");
        t.give(36, it(14, 2, 0)); // 금광석 2 (경험치 1.0)
        t.give(37, it(263, 1, 0)); // 석탄 1 (1600틱)
        t.bot.chat("/gamemode 0");
        t.pump(0.3);
        let (wid, n) = t.open(2, 4, 2, "minecraft:furnace");
        assert_eq!(n, 3);
        // 화로 창: 0 재료 1 연료 2 결과, 3..30 가방, 30..39 단축칸
        assert!(t.click(wid, 30, 0, 1, it(14, 2, 0)), "광석 shift → 재료칸");
        assert_eq!(t.w.get(wid, 0), it(14, 2, 0));
        assert!(t.click(wid, 31, 0, 1, it(263, 1, 0)), "석탄 shift → 연료칸");
        assert!(t.wait(2.0, |w| w.get(wid, 1).is_none() && w.props.get(&(wid, 1)) == Some(&1600)), "불 켜짐: {:?}", t.w.props);
        assert!(t.bot.until(2.0, |b| b.block(2, 4, 2).is_some_and(|s| s >> 4 == 62)), "불 켜진 화로 62");
        // 굽기 진행값 (2 = cookTime, 3 = 200)
        assert!(t.wait(3.0, |w| w.props.get(&(wid, 2)).is_some_and(|&c| c > 20)), "굽는 중: {:?}", t.w.props);
        assert_eq!(t.w.props.get(&(wid, 3)), Some(&200));
        assert!(t.wait(12.0, |w| w.get(wid, 2) == it(266, 1, 0)), "금괴 1 (200틱): {:?}", t.w.get(wid, 2));
        assert_eq!(t.w.get(wid, 0), it(14, 1, 0));
        // 결과 집기 → 경험치 1.0 구슬
        let orbs = t.w.orbs.len();
        assert!(t.pick(wid, 2, 0));
        assert!(t.wait(2.0, |w| w.orbs.len() > orbs), "경험치 구슬 S11");
        assert_eq!(t.w.orbs[orbs].1, 1);
        // 구슬 줍기 → S1F
        assert!(t.bot.until(4.0, |b| b.log.iter().any(|p| p[0] == 0x1F && {
            let mut q = Buf::new(p);
            q.varint().unwrap();
            q.f32().unwrap() > 0.0
        })), "경험치 바");
        t.pick(wid, 34, 0); // 커서 금괴를 가방에
        t.close(wid);
        // 굽는 중에 저장
        t.pump(1.0);
        t.bot.chat("/save-all");
        t.pump(0.5);
        h.stop();
    }
    {
        let h = start(flat(&dir, 0)).unwrap();
        let mut t = join(h.port);
        t.bot.moveto(0.5, 4.0, 0.5, true);
        t.pump(0.2);
        let (wid, _) = t.open(2, 4, 2, "minecraft:furnace");
        // 저장된 연료가 남아 계속 굽는다
        assert!(t.wait(3.0, |w| w.props.get(&(wid, 0)).is_some_and(|&b| b > 0 && b < 1600) && w.props.contains_key(&(wid, 3))), "남은 연료 불러옴: {:?}", t.w.props);
        // 정품 alh.a(dn): currentItemBurnTime = 연료칸으로 다시 셈 — 연료칸이 비어 있으니 0
        assert_eq!(t.w.props.get(&(wid, 1)), Some(&0), "연료 총량 {:?}", t.w.props);
        assert!(t.wait(12.0, |w| w.get(wid, 2) == it(266, 1, 0)), "불러온 뒤 남은 광석 굽기");
        h.stop();
    }
    let _ = std::fs::remove_dir_all(&dir);
}
