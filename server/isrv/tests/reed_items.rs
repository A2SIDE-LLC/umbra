//! ItemReed 류(aak: 블록이 아닌 아이템이 블록을 놓는 것) 놓기 — 가마솥·양조기·화분·케이크·사탕수수·비교기·반복기
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::Item;
use mc189_isrv::{start, NewWorld, Options};

fn flat(dir: &std::path::Path, mode: i32) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "놓기".into(), seed: 42, game_mode: mode, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}

#[test]
fn 아이템으로_블록_놓기() {
    for mode in [1, 0] {
        let dir = tmp(&format!("reed{mode}"));
        let h = start(flat(&dir, mode)).unwrap();
        let mut bot = Bot::join(h.port, "host");
        assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
        bot.moveto(0.5, 4.0, 0.5, true);
        bot.pump(0.2);
        let mut bad = vec![];
        for (k, (item, name, block)) in [(380i16, "cauldron", 118u16), (379, "brewing_stand", 117), (390, "flower_pot", 140), (354, "cake", 92), (356, "repeater", 93), (404, "comparator", 149), (331, "redstone", 55)].into_iter().enumerate() {
            let it = Item::new(item, 1, 0);
            if mode == 1 {
                bot.creative_slot(36, Some(it.clone()));
            } else {
                // 정품 i.f(m, String): zw.e.a(jy) 이름으로만 찾는다 — 숫자 번호는 commands.give.item.notFound
                bot.chat(&format!("/give host {name} 1"));
            }
            bot.pump(0.3);
            let x = 2 + k as i32;
            // 정품 NetHandlerPlayServer: 누른 칸 가운데까지 거리² < 64 여야 놓는다 — 칸마다 다가간다
            bot.moveto(x as f64 - 1.5, 4.0, 0.5, true);
            bot.pump(0.1);
            bot.place(x, 3, 2, 1, Some(it));
            if !bot.until(2.0, |b| b.block(x, 4, 2).is_some_and(|s| s >> 4 == block)) {
                bad.push((item, bot.block(x, 4, 2)));
            }
            if mode == 0 {
                bot.chat("/clear host");
                bot.pump(0.2);
            }
        }
        assert!(bad.is_empty(), "모드 {mode}: 안 놓인 것 {bad:?} 채팅 {:?}", bot.chat.iter().rev().take(6).collect::<Vec<_>>());
    }
}

#[test]
fn 레드스톤_가루_혼자() {
    let dir = tmp("reed-rs");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    let it = Item::new(331, 1, 0);
    bot.creative_slot(36, Some(it.clone()));
    bot.pump(0.3);
    bot.place(3, 3, 3, 1, Some(it));
    let ok = bot.until(2.0, |b| b.block(3, 4, 3).is_some_and(|s| s >> 4 == 55));
    assert!(ok, "블록 {:?} 로그 {:?}", bot.block(3, 4, 3), bot.log.iter().rev().take(8).map(|p| p[0]).collect::<Vec<_>>());
}
