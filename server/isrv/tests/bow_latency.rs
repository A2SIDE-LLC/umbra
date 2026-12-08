//! 활 놓기(C07 5) → 화살 스폰(S0E 60) 지연 — 정품 1.8.9 는 받은 패킷을 틱 첫머리(MinecraftServer.B 의
//! futureTaskQueue)에서 처리하고 응답을 그 자리에서 Netty 로 writeAndFlush 한다. 세계 틱(몹·트래커·청크)을 기다리지 않는다.
//!   cargo test --release --test bow_latency -- --nocapture
mod common;
use common::*;
use mc189_isrv::proto::{Buf, Item, Out};
use mc189_isrv::{start, NewWorld, Options};
use std::time::{Duration, Instant};

fn opts(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "활".into(), seed: 7, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 1 });
    o.view_distance = 4;
    o.host = Some("bowlat".into());
    o
}

/// log[from..] 안에 화살(S0E 형식 60) 스폰이 있나 — 새로 받은 것만 본다 (좀비가 떨군 아이템 S0E 는 형식 2)
fn arrow_since(b: &Bot, from: usize) -> bool {
    b.log[from.min(b.log.len())..].iter().any(|p| {
        let mut r = Buf::new(p);
        r.varint().ok() == Some(0x0E) && r.varint().is_ok() && r.u8().ok() == Some(60)
    })
}

/// 당기고(C08 255) 25틱 뒤 놓기(C07 5) — 놓기를 보낸 순간부터 S0E 까지 ms
fn shots(bot: &mut Bot, n: usize) -> Vec<f64> {
    let bow = Item::new(261, 1, 0);
    let mut v = Vec::new();
    for _ in 0..n {
        bot.place(-1, -1, -1, 255, Some(bow.clone()));
        bot.pump(1.25);
        // 서버 틱과 위상을 흩는다 (pump 는 서버가 틱 끝에 보낸 묶음을 받은 직후에 끝나 늘 같은 위상이 된다)
        std::thread::sleep(Duration::from_millis(rand_ms()));
        let before = bot.log.len();
        let t = Instant::now();
        let mut o = Out::id(0x07);
        o.u8(5).pos(0, 0, 0).u8(0);
        bot.send(o);
        assert!(bot.until(3.0, |b| arrow_since(b, before)), "화살이 안 나옴");
        v.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    v
}

fn rand_ms() -> u64 {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos() as u64;
    (n.wrapping_mul(6364136223846793005) >> 33) % 50
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

fn med(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    s[s.len() / 2]
}

#[test]
fn bow_release_not_held_to_tick_end() {
    let dir = tmp("bowlat");
    let h = start(opts(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "archer");
    bot.pump(1.5);
    bot.creative_slot(36, Some(Item::new(261, 1, 0)));
    bot.pump(0.3);
    h.reset_tick_stats();
    let idle = shots(&mut bot, 12);
    let (imax, iavg, _) = h.tick_stats();
    // 세계 틱을 무겁게: 30칸 떨어진 곳에 좀비 떼 (AI·길찾기·트래커)
    for k in 0..1200 {
        h.command(&format!("summon Zombie {} 4 {}", 30 + (k % 20) as i32, (k / 20) as i32 - 15));
    }
    bot.pump(3.0);
    h.reset_tick_stats();
    let busy = shots(&mut bot, 12);
    let (bmax, bavg, _) = h.tick_stats();
    eprintln!("[bowlat] 한가 (틱 평균 {iavg:.1}ms 최대 {imax:.1}ms): {idle:.0?} 평균 {:.1}ms 가운데 {:.1}ms", mean(&idle), med(&idle));
    eprintln!("[bowlat] 바쁨 (틱 평균 {bavg:.1}ms 최대 {bmax:.1}ms): {busy:.0?} 평균 {:.1}ms 가운데 {:.1}ms", mean(&busy), med(&busy));
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
    // 정품: 받은 패킷은 다음 틱 첫머리에 처리하고 그 자리에서 보낸다 → 지연 ≈ 다음 틱까지 기다림(0..50ms, 평균 25) + 패킷 처리.
    // 세계 틱(몹·트래커)을 마칠 때까지 붙잡아 두면 바쁠 때 평균이 25 + 틱 시간 으로 늘어난다
    assert!(mean(&busy) < 25.0 + bavg * 0.5 + 10.0, "바쁠 때 평균 {:.1}ms (틱 평균 {bavg:.1}ms) — 응답이 세계 틱 끝까지 붙잡혀 있다", mean(&busy));
}
