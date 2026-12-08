//! c1101 give 레인: /give 의 소리·가짜 아이템 (정품 aj CommandGive), 아이템 엔티티 yaw (uz).
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::Buf;
use mc189_isrv::{start, NewWorld, Options};

fn flat(dir: &std::path::Path, mode: i32) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "give".into(), seed: 42, game_mode: mode, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}

/// S0E 아이템(종류 2): (log 위치, eid, pitch, yaw)
fn item_spawns(b: &Bot) -> Vec<(usize, i32, i8, i8)> {
    let mut v = Vec::new();
    for (n, p) in b.log.iter().enumerate() {
        if p[0] != 0x0E {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        let eid = q.varint().unwrap();
        if q.u8().unwrap() != 2 {
            continue;
        }
        q.i32().unwrap();
        q.i32().unwrap();
        q.i32().unwrap();
        let pitch = q.i8().unwrap();
        let yaw = q.i8().unwrap();
        v.push((n, eid, pitch, yaw));
    }
    v
}

fn pos(b: &Bot, id: u8) -> Vec<usize> {
    b.log.iter().enumerate().filter(|(_, p)| p[0] == id).map(|(n, _)| n).collect()
}

#[test]
fn give_pop_sound_and_vanishing_fake_item() {
    let dir = tmp("give-fx");
    let h = start(flat(&dir, 0)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    let mut yaws = Vec::new();
    for _ in 0..6 {
        let before = bot.log.len();
        bot.chat("/give host dirt 1");
        assert!(bot.until(3.0, |b| !item_spawns(b).iter().all(|s| s.0 < before)), "가짜 아이템 S0E 없음");
        let sp: Vec<_> = item_spawns(&bot).into_iter().filter(|s| s.0 >= before).collect();
        assert_eq!(sp.len(), 1);
        let (n, eid, pitch, yaw) = sp[0];
        assert_eq!(pitch, 0);
        yaws.push(yaw);
        // 순서: S29(random.pop) → S2F(인벤토리) → S0E
        let snd = pos(&bot, 0x29).into_iter().filter(|&i| i >= before).collect::<Vec<_>>();
        assert_eq!(snd.len(), 1, "S29 한 번");
        let mut q = Buf::new(&bot.log[snd[0]]);
        q.varint().unwrap();
        assert_eq!(q.string(256).unwrap(), "random.pop");
        q.i32().unwrap();
        q.i32().unwrap();
        q.i32().unwrap();
        assert!((q.f32().unwrap() - 0.2).abs() < 1e-6);
        let pitch_b = q.u8().unwrap();
        // ((r-r)*0.7+1)*2 ∈ (0.6, 3.4) → ×63
        assert!((37..=215).contains(&pitch_b), "피치 바이트 {pitch_b}");
        assert!(snd[0] < n, "소리가 S0E 앞");
        // 바로 사라짐: S13 에 이 eid
        assert!(
            bot.until(3.0, |b| b.log.iter().skip(n).any(|p| {
                if p[0] != 0x13 {
                    return false;
                }
                let mut q = Buf::new(p);
                q.varint().unwrap();
                let c = q.varint().unwrap();
                (0..c).any(|_| q.varint().unwrap() == eid)
            })),
            "S13 없음"
        );
        // 인벤토리엔 들어가 있다
    }
    yaws.sort();
    yaws.dedup();
    assert!(yaws.len() >= 3, "yaw 가 무작위여야 한다: {yaws:?}");
    h.stop();
}

/// 검사: wm.a(zx) 반환값 (wm.java:265-276). 인벤토리를 흙 64×35 + 60 으로 채운 뒤 /give host dirt 10 (4개만 들어감).
/// 서바이벌: 일부만 들어가도 false → 소리 없음, 남은 몫(6)이 남는 아이템으로 떨어짐(바로 사라지지 않음).
/// 창작: true(남은 몫 버림) → 소리 + 바로 사라지는 가짜 아이템.
fn full_inventory_case(mode: i32) -> (usize, Vec<(usize, i32, i8, i8)>, bool) {
    let dir = tmp(if mode == 0 { "give-full-s" } else { "give-full-c" });
    let h = start(flat(&dir, mode)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    for _ in 0..35 {
        bot.chat("/give host dirt 64");
    }
    bot.chat("/give host dirt 60");
    bot.pump(1.5);
    // 부하가 크면 앞 /give 들의 S29 가 늦게 온다 — 더 오지 않을 때까지 기다린 뒤 센다
    loop {
        let n = pos(&bot, 0x29).len();
        bot.pump(0.5);
        if pos(&bot, 0x29).len() == n {
            break;
        }
    }
    let before = bot.log.len();
    bot.chat("/give host dirt 10");
    assert!(bot.until(3.0, |b| item_spawns(b).iter().any(|s| s.0 >= before)), "아이템 S0E 없음");
    let sp: Vec<_> = item_spawns(&bot).into_iter().filter(|s| s.0 >= before).collect();
    let eid = sp[0].1;
    bot.pump(1.0);
    let gone = bot.log.iter().skip(before).any(|p| {
        if p[0] != 0x13 {
            return false;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        let c = q.varint().unwrap();
        (0..c).any(|_| q.varint().unwrap() == eid)
    });
    let snd = pos(&bot, 0x29).into_iter().filter(|&i| i >= before).count();
    h.stop();
    (snd, sp, gone)
}

#[test]
fn give_partial_survival_drops_rest_without_sound() {
    let (snd, sp, gone) = full_inventory_case(0);
    assert_eq!(snd, 0, "서바이벌에서 일부만 들어가면 random.pop 없음");
    assert_eq!(sp.len(), 1);
    assert!(!gone, "남은 몫은 남아 있어야 한다");
}

#[test]
fn give_partial_creative_fake_item() {
    let (snd, sp, gone) = full_inventory_case(1);
    assert_eq!(snd, 1, "창작은 wm.a 가 true → random.pop");
    assert_eq!(sp.len(), 1, "남은 몫은 버리고 가짜 아이템 하나만");
    assert!(gone, "가짜 아이템은 바로 사라진다");
}
