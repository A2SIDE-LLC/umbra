//! rs-dim 6번 프로토콜 시험: 마녀가 S0E 73 (투척 물약) 을 던지고, 새 몹 4종이 S0F 로 보인다.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::Buf;
use mc189_isrv::{start, NewWorld, Options};

fn flat(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "6번".into(), seed: 7, game_mode: 0, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o.mob_seed = Some(0x7717_C412);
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

#[test]
fn witch_throws_potion_s0e_73_and_new_mobs_spawn() {
    let dir = tmp("mobs2");
    let h = start(flat(&dir)).unwrap();
    h.command("gamerule doMobSpawning false");
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 49 && b.health.is_some()), "입장");
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.3);
    for (name, x, z) in [("Witch", 9, 0), ("Ozelot", 2, 2), ("Rabbit", 3, -2), ("EntityHorse", -3, -3)] {
        bot.chat(&format!("/summon {name} {x} 4 {z}"));
    }
    let want = [66u8, 98, 101, 100];
    assert!(
        bot.until(6.0, |b| {
            let s = spawn_types(b);
            want.iter().all(|t| s.iter().any(|&(_, ty)| ty == *t))
        }),
        "S0F 종류 {:?}",
        spawn_types(&bot)
    );
    eprintln!("[수치] 6번 몹 S0F {:?}", spawn_types(&bot).iter().map(|x| x.1).collect::<Vec<_>>());
    // 마녀: 대상(플레이어) 8칸 밖 → 느림 물약 32698, 60틱 뒤 S0E 73
    let potion = |b: &Bot| {
        b.log.iter().filter(|p| p[0] == 0x0E).any(|p| {
            let mut r = Buf::new(&p[1..]);
            r.varint().unwrap();
            r.u8().unwrap() == 73
        })
    };
    assert!(bot.until(15.0, potion), "S0E 73 투척 물약");
    // 물약이 터지면 S1D 효과가 플레이어에게 (던질 때 거리로 고른다: 8칸 밖 느림 2, 가까우면 독 19·약화 18)
    let effect = |b: &Bot| {
        b.log.iter().filter(|p| p[0] == 0x1D).any(|p| {
            let mut r = Buf::new(&p[1..]);
            r.varint().unwrap();
            matches!(r.i8().unwrap(), 2 | 18 | 19)
        })
    };
    let got = bot.until(10.0, effect);
    eprintln!("[수치] 마녀 물약 효과 S1D {got}");
    assert!(got, "물약이 플레이어에게 효과를 걸어야");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
