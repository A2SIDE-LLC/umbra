//! rs-boss 프로토콜 시험: 가디언 레이저(S1C 17 + 피해), 엘더 메타, 위더 소환(S0F 64)·해골(S0E 66),
//! 신호기(피라미드 → S1D 이동 효과). 127.0.0.1:0 + 직접 만든 봇.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::{Buf, Item, Out};
use mc189_isrv::{start, NewWorld, Options};
use std::time::Instant;

fn flat(dir: &std::path::Path, mode: i32) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "boss".into(), seed: 42, game_mode: mode, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o.mob_seed = Some(0xB055_1234);
    o
}

fn spawn_types(b: &Bot) -> Vec<(i32, u8)> {
    b.log
        .iter()
        .filter(|p| p[0] == 0x0F)
        .map(|p| {
            let mut r = Buf::new(&p[1..]);
            (r.varint().unwrap(), r.u8().unwrap())
        })
        .collect()
}

/// S1C 메타데이터에서 (eid, 인덱스) int 값
fn meta_int(b: &Bot, eid: i32, want: u8) -> Option<i32> {
    let mut out = None;
    for p in b.log.iter().filter(|p| p[0] == 0x1C) {
        let mut r = Buf::new(&p[1..]);
        if r.varint().ok()? != eid {
            continue;
        }
        loop {
            let k = r.u8().ok()?;
            if k == 0x7F {
                break;
            }
            let ty = k >> 5;
            let idx = k & 0x1F;
            match ty {
                0 => {
                    r.i8().ok()?;
                }
                1 => {
                    r.i16().ok()?;
                }
                2 => {
                    let v = r.i32().ok()?;
                    if idx == want {
                        out = Some(v);
                    }
                }
                3 => {
                    r.f32().ok()?;
                }
                4 => {
                    r.string(32767).ok()?;
                }
                _ => break,
            }
        }
    }
    out
}

/// S1D 효과 id 가 왔나
fn has_effect(b: &Bot, id: i8) -> bool {
    b.log.iter().filter(|p| p[0] == 0x1D).any(|p| {
        let mut r = Buf::new(&p[1..]);
        r.varint().unwrap();
        r.i8().unwrap() == id
    })
}

#[test]
fn guardian_laser_metadata_and_damage() {
    let dir = tmp("boss-guardian");
    let h = start(flat(&dir, 0)).unwrap();
    h.command("gamerule doMobSpawning false");
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 49 && b.health.is_some()), "입장");
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.3);
    bot.chat("/summon Guardian 12 4 0");
    assert!(bot.until(4.0, |b| spawn_types(b).iter().any(|&(_, ty)| ty == 68)), "S0F 68: {:?}", spawn_types(&bot));
    let eid = spawn_types(&bot).into_iter().find(|&(_, ty)| ty == 68).unwrap().0;
    assert!(bot.until(8.0, |b| meta_int(b, eid, 17).is_some_and(|v| v != 0)), "레이저 대상 메타 17: {:?}", meta_int(&bot, eid, 17));
    let before = bot.health.unwrap().0;
    assert!(bot.until(8.0, |b| b.health.is_some_and(|(hp, _)| hp < before)), "레이저 피해 (마법 1 + 공격 6)");
    bot.pump(0.4);
    let hp = bot.health.unwrap().0;
    eprintln!("[수치] 가디언 레이저 80틱: 체력 {before} → {hp}");
    // 마법 1(갑옷 무시) + 공격 6 이 같은 틱에 들어가 정품 무적창 규칙으로 6 (6-1=5 추가)
    assert!((before - hp - 6.0).abs() < 0.01, "보통 난이도 레이저 6 피해: {before} → {hp}");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn elder_guardian_metadata_and_size() {
    let dir = tmp("boss-elder");
    let h = start(flat(&dir, 0)).unwrap();
    h.command("gamerule doMobSpawning false");
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 49 && b.health.is_some()), "입장");
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.3);
    bot.chat("/summon Guardian 6 4 0 {Elder:1b}");
    assert!(bot.until(4.0, |b| spawn_types(b).iter().any(|&(_, ty)| ty == 68)), "S0F 68");
    let eid = spawn_types(&bot).into_iter().find(|&(_, ty)| ty == 68).unwrap().0;
    // 엘더 깃발(4) + 크기 1.9975 (S0F 는 크기를 안 보내니 메타·S20 으로 확인)
    assert!(bot.until(3.0, |b| meta_int(b, eid, 16).is_some_and(|v| v & 4 != 0)), "엘더 메타 16 bit 4");
    let s20 = |b: &Bot| {
        b.log.iter().filter(|p| p[0] == 0x20).any(|p| {
            let mut r = Buf::new(&p[1..]);
            r.varint().unwrap();
            r.i32().unwrap();
            r.string(64).unwrap() == "generic.maxHealth" && r.f64().unwrap() == 80.0
        })
    };
    assert!(bot.until(3.0, s20), "엘더 최대 체력 80");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wither_soul_sand_skulls_summon_and_shoot() {
    let dir = tmp("boss-wither");
    let h = start(flat(&dir, 0)).unwrap();
    h.command("gamerule doMobSpawning false");
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 49 && b.health.is_some()), "입장");
    // 소환 폭발(힘 7)에 플레이어가 죽으면 위더가 노릴 대상이 없어 해골을 안 쏜다.
    // 정품 갑옷 계산으로 폭발 피해를 견디게 한다 (시험 대상은 해골 S0E 66).
    for (slot, item) in [("slot.armor.head", "diamond_helmet"), ("slot.armor.chest", "diamond_chestplate"), ("slot.armor.legs", "diamond_leggings"), ("slot.armor.feet", "diamond_boots")] {
        bot.chat(&format!("/replaceitem entity host {slot} {item}"));
    }
    bot.pump(0.3);
    bot.moveto(1.5, 4.0, 4.5, true);
    bot.pump(0.3);
    // 소울샌드 T (구조물 생성과 같은 배치): 아래 가운데 1 + 가로 3
    for (x, y, z) in [(1, 4, 1), (0, 5, 1), (1, 5, 1), (2, 5, 1)] {
        bot.chat(&format!("/setblock {x} {y} {z} soul_sand"));
    }
    bot.pump(0.3);
    // 위더 스켈레톤 해골 3 (손상값 1) 을 소울샌드 위에 놓는다 → 세 번째에 소환
    bot.chat("/give host skull 3 1");
    bot.pump(0.3);
    for (x, z) in [(0, 1), (1, 1), (2, 1)] {
        bot.place(x, 5, z, 1, Some(Item::new(397, 1, 1)));
        bot.pump(0.25);
    }
    assert!(bot.until(5.0, |b| spawn_types(b).iter().any(|&(_, ty)| ty == 64)), "위더 S0F 64: {:?}", spawn_types(&bot));
    // 패턴 칸이 공기로 바뀐다
    assert!(bot.until(2.0, |b| b.block(1, 4, 1) == Some(0) && b.block(1, 6, 1) == Some(0)), "패턴 지움");
    // 소환 폭발(힘 7)을 피해 12칸 옆으로 (위더 따라가기 40 안). 한 번에 10칸 넘으면 되돌려서 나눠 간다
    for x in [5.5, 9.5, 12.5] {
        bot.moveto(x, 4.0, 1.5, true);
        bot.pump(0.25);
    }
    // 무적 220틱이 끝나면 해골을 쏜다 (S0E 66)
    let skull = |b: &Bot| {
        b.log.iter().filter(|p| p[0] == 0x0E).any(|p| {
            let mut r = Buf::new(&p[1..]);
            r.varint().unwrap();
            r.u8().unwrap() == 66
        })
    };
    let t = Instant::now();
    assert!(bot.until(20.0, skull), "위더 해골 S0E 66");
    eprintln!("[수치] 위더 소환 → 해골까지 {:.1}초", t.elapsed().as_secs_f32());
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// 마지막 S2D 창 열기 패킷의 (창 id)
fn window_id(b: &Bot) -> Option<u8> {
    b.log.iter().rev().find(|p| p[0] == 0x2D).map(|p| p[1])
}

fn click(b: &mut Bot, win: u8, slot: i16, button: u8, action: i16, claimed: Option<Item>) {
    let mut o = Out::id(0x0E);
    o.u8(win).i16(slot).u8(button).i16(action).u8(0).slot(claimed.as_ref());
    b.send(o);
}

#[test]
fn beacon_pyramid_effect_and_window() {
    let dir = tmp("boss-beacon");
    let h = start(flat(&dir, 0)).unwrap();
    h.command("gamerule doMobSpawning false");
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 49 && b.health.is_some()), "입장");
    // 4단 피라미드 (철 블록) + 신호기
    bot.chat("/fill -1 5 -1 1 5 1 iron_block");
    bot.chat("/fill -2 4 -2 2 4 2 iron_block");
    bot.chat("/fill -3 3 -3 3 3 3 iron_block");
    bot.chat("/fill -4 2 -4 4 2 4 iron_block");
    bot.chat("/setblock 0 6 0 beacon");
    bot.pump(0.6);
    bot.moveto(0.5, 7.0, 0.5, true);
    bot.pump(0.3);
    // 신호기 창 열기 (빈손 우클릭)
    bot.place(0, 6, 0, 1, None);
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x2D)), "신호기 창 S2D");
    let win = window_id(&bot).unwrap();
    // 결제 칸에 다이아몬드 1개
    bot.chat("/clear host");
    bot.chat("/give host diamond 1");
    bot.pump(0.4);
    click(&mut bot, win, 28, 0, 1, Some(Item::new(264, 1, 0)));
    bot.pump(0.3);
    click(&mut bot, win, 0, 0, 2, None);
    bot.pump(0.3);
    // MC|Beacon: 1차 이동(1), 2차 없음(0)
    let mut o = Out::id(0x17);
    o.string("MC|Beacon").i32(1).i32(0);
    bot.send(o);
    bot.pump(0.3);
    // 범위 밖으로? 4단이면 50칸 — 그대로 있어도 된다
    let t = Instant::now();
    assert!(bot.until(8.0, |b| has_effect(b, 1)), "신호기 이동 효과 S1D 1");
    eprintln!("[수치] 신호기 4단·1차 이동: S1D 1 까지 {:.1}초", t.elapsed().as_secs_f32());
    // 진행값 S31: Levels 4
    bot.pump(0.3);
    let lv = bot.log.iter().filter(|p| p[0] == 0x31).any(|p| {
        let mut r = Buf::new(&p[1..]);
        r.u8().unwrap();
        r.i16().unwrap() == 0 && r.i16().unwrap() == 4
    });
    assert!(lv, "S31 Levels = 4");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
