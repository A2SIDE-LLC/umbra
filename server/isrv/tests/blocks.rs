//! 블록 갱신 시험 (3단계): 물 흐름, 모래 낙하, 받침 없는 횃불, 레버 → 램프.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::Item;
use mc189_isrv::{start, NewWorld, Options};

fn server(tag: &str) -> (mc189_isrv::Handle, std::path::PathBuf) {
    let dir = tmp(tag);
    let mut o = Options::new(&dir);
    o.create = Some(NewWorld { name: "b".into(), seed: 1, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 3;
    o.host = Some("b".into());
    (start(o).unwrap(), dir)
}

fn hold(bot: &mut Bot, it: Item) {
    bot.creative_slot(36, Some(it));
    bot.pump(0.1);
}

#[test]
fn water_flows_sand_falls_torch_pops_lever_lights_lamp() {
    let (h, dir) = server("blocks");
    let mut bot = Bot::join(h.port, "b");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 49 && b.pos != (0.0, 0.0, 0.0)));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    // 물 양동이를 (3,3,0) 잔디 위에 (정품 순서: 블록 C08 은 아무 일 없고 C08 255 의 yv.a 가 놓음) → (3,4,0) 원천, 옆으로 7칸까지 흐름 (ahv: 한 칸마다 +1, 8 이면 멈춤)
    hold(&mut bot, Item::new(326, 1, 0));
    bot.use_bucket_on(3, 3, 0, Item::new(326, 1, 0));
    // 흐름이 멈춘 칸은 고인 물(9)로 바뀐다 (ahv.f placeStaticBlock) — 물 종류는 8/9 둘 다, 메타로 본다
    let water = |s: Option<u16>, m: u16| s.is_some_and(|s| (s >> 4 == 8 || s >> 4 == 9) && s & 15 == m);
    let ok = bot.until(8.0, |b| water(b.block(10, 4, 0), 7));
    assert!(ok, "물 끝 {:?}", bot.block(10, 4, 0));
    assert!(water(bot.block(4, 4, 0), 1), "원천 옆 1: {:?}", bot.block(4, 4, 0));
    assert!(water(bot.block(3, 4, 4), 4), "대각 방향 (3,4,4) 4: {:?}", bot.block(3, 4, 4));
    assert!(matches!(bot.block(3, 4, 0), Some(s) if s >> 4 == 9 || s >> 4 == 8) && bot.block(3, 4, 0).unwrap() & 15 == 0, "원천 {:?}", bot.block(3, 4, 0));
    bot.pump(1.0);
    assert_eq!(bot.block(11, 4, 0), Some(0), "8칸째는 안 감");
    // 손 닿는 거리(발+1.5 에서 6칸) 안으로
    bot.moveto(3.5, 4.0, 8.5, true);
    bot.pump(0.2);
    // 모래: 돌 위에 모래, 돌을 부수면 모래가 떨어져 그 자리에
    hold(&mut bot, Item::new(1, 64, 0));
    bot.place(0, 3, 6, 1, Some(Item::new(1, 64, 0)));
    assert!(bot.until(2.0, |b| b.block(0, 4, 6) == Some(1 << 4)));
    hold(&mut bot, Item::new(12, 64, 0));
    bot.place(0, 4, 6, 1, Some(Item::new(12, 64, 0)));
    assert!(bot.until(2.0, |b| b.block(0, 5, 6) == Some(12 << 4)));
    let spawned = bot.spawned.len();
    bot.dig(0, 0, 4, 6);
    assert!(bot.until(4.0, |b| b.block(0, 4, 6) == Some(12 << 4) && b.block(0, 5, 6) == Some(0)), "모래 낙하 {:?} {:?}", bot.block(0, 4, 6), bot.block(0, 5, 6));
    assert!(bot.spawned.len() > spawned, "떨어지는 블록 엔티티 S0E");
    // 횃불: 돌 옆면에 붙이고 돌을 부수면 횃불도 사라짐
    hold(&mut bot, Item::new(1, 64, 0));
    bot.place(6, 3, 6, 1, Some(Item::new(1, 64, 0)));
    assert!(bot.until(2.0, |b| b.block(6, 4, 6) == Some(1 << 4)));
    hold(&mut bot, Item::new(50, 64, 0));
    bot.place(6, 4, 6, 5, Some(Item::new(50, 64, 0)));
    assert!(bot.until(2.0, |b| b.block(7, 4, 6) == Some((50 << 4) | 1)), "횃불 동쪽 {:?}", bot.block(7, 4, 6));
    bot.dig(0, 6, 4, 6);
    assert!(bot.until(2.0, |b| b.block(7, 4, 6) == Some(0)), "받침 없는 횃불");
    // 레버 → 옆 램프 켜짐
    hold(&mut bot, Item::new(123, 64, 0));
    bot.place(6, 3, 10, 1, Some(Item::new(123, 64, 0)));
    assert!(bot.until(2.0, |b| b.block(6, 4, 10) == Some(123 << 4)));
    hold(&mut bot, Item::new(69, 64, 0));
    bot.place(5, 3, 10, 1, Some(Item::new(69, 64, 0)));
    assert!(bot.until(2.0, |b| b.block(5, 4, 10).is_some_and(|s| s >> 4 == 69)));
    let mut o = mc189_isrv::proto::Out::id(0x09);
    o.i16(1);
    bot.send(o);
    bot.pump(0.1);
    bot.place(5, 4, 10, 1, None);
    assert!(bot.until(2.0, |b| b.block(6, 4, 10) == Some(124 << 4)), "램프 {:?} 레버 {:?}", bot.block(6, 4, 10), bot.block(5, 4, 10));
    bot.place(5, 4, 10, 1, None);
    assert!(bot.until(2.0, |b| b.block(6, 4, 10) == Some(123 << 4)), "램프 꺼짐");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// agl.c onBlockAdded → ahv.e checkForMixing: 물 옆에 놓은 용암 원천은 곧바로 흑요석 + random.fizz (ahv.e(adm, cj))
#[test]
fn lava_placed_next_to_water_turns_obsidian_with_fizz() {
    let (h, dir) = server("lavamix");
    let mut bot = Bot::join(h.port, "b");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 49 && b.pos != (0.0, 0.0, 0.0)));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    hold(&mut bot, Item::new(326, 1, 0));
    bot.use_bucket_on(3, 3, 0, Item::new(326, 1, 0));
    assert!(bot.until(4.0, |b| b.block(5, 4, 0).is_some_and(|s| s >> 4 == 8 || s >> 4 == 9)), "물 흐름 {:?}", bot.block(5, 4, 0));
    bot.pump(1.0);
    hold(&mut bot, Item::new(327, 1, 0));
    let before = bot.log.len();
    bot.use_bucket_on(3, 3, 2, Item::new(327, 1, 0));
    assert!(bot.until(3.0, |b| b.block(3, 4, 2) == Some(49 << 4)), "흑요석 {:?}", bot.block(3, 4, 2));
    let fizz = bot.log[before..].iter().any(|p| p.first() == Some(&0x29) && p.windows(11).any(|w| w == b"random.fizz"));
    assert!(fizz, "random.fizz S29");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// 부순 사람 말고 다른 플레이어가 받는 S28 2001 의 데이터는 afh.f(상태) = 블록 id | 메타 << 12 다
/// (클라 bfr 2001: afh.c(data & 4095), data >> 12 & 0xFF). 예전엔 (id << 4 | 메타) & 0xFFF 를 보내
/// 남의 클라에서 없는 블록으로 읽혀 조각이 보라·검정(missingno)으로 나왔다.
#[test]
fn break_effect_data_is_id_plus_meta_shift_12() {
    let (h, dir) = server("breakfx");
    let mut a = Bot::join(h.port, "b");
    let mut c = Bot::join(h.port, "c");
    assert!(a.until(10.0, |b| b.chunks.len() >= 49 && b.pos != (0.0, 0.0, 0.0)));
    assert!(c.until(10.0, |b| b.chunks.len() >= 49 && b.pos != (0.0, 0.0, 0.0)));
    a.moveto(0.5, 4.0, 0.5, true);
    a.pump(0.2);
    // 빨간 양털 (35:14)
    hold(&mut a, Item::new(35, 64, 14));
    a.place(2, 3, 0, 1, Some(Item::new(35, 64, 14)));
    assert!(a.until(2.0, |b| b.block(2, 4, 0) == Some((35 << 4) | 14)), "양털 {:?}", a.block(2, 4, 0));
    c.pump(0.3);
    let before = c.log.len();
    a.dig(0, 2, 4, 0);
    assert!(a.until(2.0, |b| b.block(2, 4, 0) == Some(0)), "부숨 {:?}", a.block(2, 4, 0));
    let mut data = None;
    c.until(2.0, |b| {
        data = b.log[before..].iter().find_map(|p| {
            (p.first() == Some(&0x28) && p.len() >= 18 && i32::from_be_bytes(p[1..5].try_into().unwrap()) == 2001)
                .then(|| i32::from_be_bytes(p[13..17].try_into().unwrap()))
        });
        data.is_some()
    });
    assert_eq!(data, Some(35 | (14 << 12)), "2001 데이터");
    drop(a);
    drop(c);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
