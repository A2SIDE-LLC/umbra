//! 검사(c1101 dig): 시작(0) 때 불 끄기 (adm.java:1550 extinguishFire, lg.java:85·107),
//! 창작+칼은 fv(S23) 없이 끝 (lg.java:163-165).
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::{Buf, Out};
use mc189_isrv::{start, NewWorld, Options};

fn opts(dir: &std::path::Path, mode: i32) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "d".into(), seed: 1, game_mode: mode, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 3;
    o.host = Some("d".into());
    o
}

fn s23_count(bot: &Bot, x: i32, y: i32, z: i32) -> usize {
    let mut want = Out::id(0x23);
    want.pos(x, y, z);
    bot.log.iter().filter(|p| p.starts_with(&want.0)).count()
}

fn event_1004(bot: &Bot, from: usize) -> usize {
    bot.log.iter().skip(from).filter(|p| p[0] == 0x28 && Buf::new(&p[1..]).i32().ok() == Some(1004)).count()
}

fn join(mode: i32, name: &str) -> (mc189_isrv::Handle, Bot) {
    let h = start(opts(&tmp(name), mode)).unwrap();
    let mut bot = Bot::join(h.port, "d");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 9 && b.pos != (0.0, 0.0, 0.0)));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.3);
    (h, bot)
}

#[test]
fn punch_puts_out_fire_survival_and_creative() {
    for mode in [0, 1] {
        let (h, mut bot) = join(mode, if mode == 0 { "dig-fire-s" } else { "dig-fire-c" });
        bot.chat("/setblock 2 4 0 fire");
        assert!(bot.until(2.0, |b| b.block(2, 4, 0).map(|s| s >> 4) == Some(51)), "불 놓기");
        let from = bot.log.len();
        // 잔디(2,3,0) 윗면(1)을 누름 → 위 칸 불이 꺼진다
        bot.dig(0, 2, 3, 0);
        assert!(bot.until(2.0, |b| b.block(2, 4, 0).map(|s| s >> 4) == Some(0)), "불이 꺼져야 (mode {mode})");
        assert_eq!(event_1004(&bot, from), 1, "효과 1004 (mode {mode})");
        // 창작은 불을 껐으면 블록을 부수지 않는다 (lg.a 85)
        bot.pump(0.3);
        assert_eq!(bot.block(2, 3, 0).map(|s| s >> 4), Some(2), "잔디는 그대로 (mode {mode})");
        h.stop();
    }
}

#[test]
fn creative_sword_start_sends_no_s23() {
    let (h, mut bot) = join(1, "dig-sword");
    bot.chat("/give d diamond_sword");
    bot.pump(0.5);
    bot.dig(0, 3, 3, 0);
    bot.pump(0.5);
    assert_eq!(s23_count(&bot, 3, 3, 0), 0, "칼이면 fv 없음");
    assert_eq!(bot.block(3, 3, 0).map(|s| s >> 4), Some(2));
    // 칼이 아니면 부수고 fv
    bot.chat("/clear d");
    bot.pump(0.5);
    bot.dig(0, 3, 3, 0);
    assert!(bot.until(2.0, |b| s23_count(b, 3, 3, 0) >= 1), "칼 없으면 fv");
    h.stop();
}
