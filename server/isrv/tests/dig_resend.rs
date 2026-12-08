//! cmp1030 S11·S12: 파기 취소 때 그 칸 S23 재전송 (lm.java:367-382), 접속 때 S1A 24~28 안 보냄.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::Out;
use mc189_isrv::{start, NewWorld, Options};

fn s23_count(bot: &Bot, x: i32, y: i32, z: i32) -> usize {
    let mut want = Out::id(0x23);
    want.pos(x, y, z);
    bot.log.iter().filter(|p| p.starts_with(&want.0)).count()
}

#[test]
fn dig_abort_resends_block_and_join_has_no_op_status() {
    let dir = tmp("dig_resend");
    let mut o = Options::new(&dir);
    o.create = Some(NewWorld { name: "d".into(), seed: 1, game_mode: 0, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 3;
    o.host = Some("d".into());
    let h = start(o).unwrap();
    let mut bot = Bot::join(h.port, "d");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 9 && b.pos != (0.0, 0.0, 0.0)));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.3);
    // S12: 접속 직후 S1A 상태 24~28 없음
    for p in &bot.log {
        if p[0] == 0x1A {
            let st = p[5] as i8;
            assert!(!(24..=28).contains(&st), "1.8.9 에 없는 S1A 상태 {st}");
        }
    }
    // 잔디 (3,3,0): 시작(0) → 취소(1) → 그 칸 S23, 블록은 그대로
    assert_eq!(s23_count(&bot, 3, 3, 0), 0);
    bot.dig(0, 3, 3, 0);
    bot.pump(0.3);
    assert_eq!(s23_count(&bot, 3, 3, 0), 0, "시작은 S23 안 보냄");
    bot.dig(1, 3, 3, 0);
    assert!(bot.until(2.0, |b| s23_count(b, 3, 3, 0) == 1), "취소 뒤 S23");
    // 높이 한계 위 (검사: y=300 은 어차피 공기라 y>=256 검사 유무를 S23 으로는 가를 수 없다 — 패킷 처리 후 이상 없음만 확인)
    bot.dig(1, 3, 300, 0);
    bot.pump(0.3);
    assert_eq!(s23_count(&bot, 3, 3, 0), 1);
    // 공기 칸은 안 보냄
    bot.dig(1, 3, 6, 0);
    bot.pump(0.3);
    assert_eq!(s23_count(&bot, 3, 6, 0), 0);
    assert_eq!(bot.block(3, 3, 0).map(|s| s >> 4), Some(2));
    h.stop();
}
