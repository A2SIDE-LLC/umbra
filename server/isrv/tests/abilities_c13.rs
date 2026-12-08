//! C13 PlayerAbilities 받기 (정품 서버 lm.a(iq), lm.java:838-841): `bA.b = 패킷.비행 && bA.c(비행 허용)`.
//! 결과는 다음 S39 (setGameType → 능력 다시 보냄) 의 비행 깃발(2)로 본다.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::Out;
use mc189_isrv::{start, NewWorld, Options};

fn flat(dir: &std::path::Path, mode: i32) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "시험".into(), seed: 42, game_mode: mode, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 2;
    o.host = Some("host".into());
    o
}

fn c13(bot: &mut Bot, flags: u8) {
    let mut o = Out::id(0x13);
    o.u8(flags).f32(0.05).f32(0.1);
    bot.send(o);
}

/// 지금까지 받은 S39 개수와 마지막 S39 깃발
fn s39(bot: &Bot) -> (usize, Option<u8>) {
    let v: Vec<&Vec<u8>> = bot.log.iter().filter(|p| p[0] == 0x39 && p.len() == 10).collect();
    (v.len(), v.last().map(|p| p[1]))
}

fn gamemode_then_flags(bot: &mut Bot, cmd: &str) -> u8 {
    let n = s39(bot).0;
    bot.chat(cmd);
    assert!(bot.until(3.0, |b| s39(b).0 > n), "{cmd} 뒤 S39 없음");
    s39(bot).1.unwrap()
}

#[test]
fn c13_flying_needs_allow_flying_like_lm() {
    let dir = tmp("abil_c13");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| s39(b).0 > 0), "입장 S39");
    // 크리에이티브: 1 무적 · 4 허용 · 8 크리에이티브, 아직 안 남
    assert_eq!(s39(&bot).1, Some(0x0D));
    // 두 번 눌러 켬 (클라 C13 깃발 = 1|2|4|8) → 서버도 비행 중
    c13(&mut bot, 0x0F);
    bot.pump(0.2);
    assert_eq!(gamemode_then_flags(&mut bot, "/gamemode 1"), 0x0F);
    // 착지·다시 두 번 → 끔
    c13(&mut bot, 0x0D);
    bot.pump(0.2);
    assert_eq!(gamemode_then_flags(&mut bot, "/gamemode 1"), 0x0D);
    // 서바이벌(허용 없음)에서 온 비행 C13 은 받아들이지 않는다 (`&& bA.c`)
    assert_eq!(gamemode_then_flags(&mut bot, "/gamemode 0"), 0x00);
    c13(&mut bot, 0x02);
    bot.pump(0.2);
    assert_eq!(gamemode_then_flags(&mut bot, "/gamemode 1"), 0x0D);
    h.stop();
}
