//! ---- isrv-hitfx ---- 때릴 때 공격자 클라가 받는 패킷 (정품 1.8.9 서버 계측 tools/hitfx-vanilla.sh 와 같은 기준):
//! - wn.f(pk) attackTargetEntityWithCurrentItem: 치명(O > 0 && !C …) 이면 lf.b(pk) → la.b(pk, ff) 로 S0B 4 를 공격자 자신 포함 전송.
//!   O(fallDistance) 는 pk.a(double, boolean, afh, cj) updateFallState 가 모드와 상관없이 쌓는다 → 크리에이티브도 치명이 난다.
//! - pr.a(ow, float): 맞은 플레이어의 bo() "game.player.hurt" 는 wn.a(String, float, float) → lb.a(wn, …) sendToAllNearExcept
//!   (맞은 사람 빼고 공격자에게 S29). 죽으면 bp() "game.player.die".
//! - ps.bM() = !NoAI: pr.g moveEntityWithHeading 통째로 건너뜀 → NoAI 몹은 넉백에 안 밀린다.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::{Buf, Out};
use mc189_isrv::{start, NewWorld, Options};

fn flat(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "타격시험".into(), seed: 42, game_mode: 0, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}

fn first_varint(p: &[u8]) -> i32 {
    Buf::new(&p[1..]).varint().unwrap()
}

/// 받은 S0B (eid, 동작)
fn anims(b: &Bot) -> Vec<(i32, u8)> {
    b.log
        .iter()
        .filter(|p| p[0] == 0x0B)
        .map(|p| {
            let mut r = Buf::new(&p[1..]);
            (r.varint().unwrap(), r.u8().unwrap())
        })
        .collect()
}

/// 받은 S29 소리 이름
fn sounds(b: &Bot) -> Vec<String> {
    b.log.iter().filter(|p| p[0] == 0x29).map(|p| Buf::new(&p[1..]).string(256).unwrap()).collect()
}

fn mob_eid(b: &Bot, ty: u8) -> Option<i32> {
    b.log.iter().filter(|p| p[0] == 0x0F).find_map(|p| {
        let mut r = Buf::new(&p[1..]);
        let eid = r.varint().unwrap();
        (r.u8().unwrap() == ty).then_some(eid)
    })
}

fn attack(b: &mut Bot, eid: i32) {
    let mut o = Out::id(0x02);
    o.varint(eid).varint(1);
    b.send(o);
}

/// 정품 클라가 점프해서 떨어지는 중처럼 C04 를 보낸다 (땅 → 0.42 위 → 0.3 으로 내려옴, 땅 아님)
fn jump_and_fall(b: &mut Bot, x: f64, z: f64) {
    b.moveto(x, 4.0, z, true);
    b.moveto(x, 4.42, z, false);
    b.moveto(x, 4.75, z, false);
    b.moveto(x, 4.3, z, false);
    b.pump(0.1);
}

fn setup(h: &mc189_isrv::Handle) -> Bot {
    h.command("gamerule doMobSpawning false");
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81 && b.health.is_some()));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.3);
    bot
}

/// 크리에이티브로 떨어지며 몹을 때리면 정품처럼 공격자에게 S0B 4. 땅에서는 없음. NoAI 몹은 넉백에 움직이지 않는다
#[test]
fn creative_falling_hit_sends_crit_to_attacker_and_noai_mob_stays() {
    let dir = tmp("hitfx-crit");
    let h = start(flat(&dir)).unwrap();
    let mut bot = setup(&h);
    bot.chat("/gamemode 1");
    bot.chat("/summon Zombie 0.5 4 -1.5 {NoAI:1b}");
    assert!(bot.until(3.0, |b| mob_eid(b, 54).is_some()), "S0F 좀비");
    let z = mob_eid(&bot, 54).unwrap();
    bot.pump(0.3);
    // 땅에서 한 대: 치명 없음
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.1);
    attack(&mut bot, z);
    bot.pump(0.4);
    assert!(!anims(&bot).contains(&(z, 4)), "땅에서는 치명 없음: {:?}", anims(&bot));
    let moves_before: usize = bot.log.iter().filter(|p| matches!(p[0], 0x15 | 0x17 | 0x18) && first_varint(p) == z).count();
    // 무적 틱(10) 지나고 떨어지며 한 대: 치명
    bot.pump(0.6);
    jump_and_fall(&mut bot, 0.5, 0.5);
    attack(&mut bot, z);
    assert!(bot.until(2.0, |b| anims(b).contains(&(z, 4))), "크리에이티브 낙하 치명 S0B 4: {:?}", anims(&bot));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(1.0);
    let moves_after: usize = bot.log.iter().filter(|p| matches!(p[0], 0x15 | 0x17 | 0x18) && first_varint(p) == z).count();
    eprintln!("[수치] S0B {:?}, NoAI 좀비 이동 패킷 {moves_before} → {moves_after}", anims(&bot));
    assert_eq!(moves_after, moves_before, "NoAI 좀비는 넉백에 안 밀림 (pr.g 가 bM() 안)");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// 플레이어끼리: 공격자는 S29 game.player.hurt·S0B 4 를 받고, 맞은 사람은 S29 피격 소리를 안 받는다 (sendToAllNearExcept)
#[test]
fn pvp_hit_sends_hurt_sound_to_attacker_not_victim() {
    let dir = tmp("hitfx-pvp");
    let h = start(flat(&dir)).unwrap();
    let mut a = setup(&h);
    let mut v = Bot::join(h.port, "victim");
    assert!(v.until(10.0, |b| b.chunks.len() >= 49 && b.health.is_some()));
    h.command("gamemode 0 victim");
    v.moveto(0.5, 4.0, -1.5, true);
    // lf.bQ = 60 접속 무적이 풀릴 때까지 (둘 다 받으며 기다림)
    for _ in 0..8 {
        a.pump(0.25);
        v.pump(0.25);
    }
    let veid = v.eid;
    assert!(a.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x0C && first_varint(p) == veid)), "공격자가 피해자를 봄");
    jump_and_fall(&mut a, 0.5, 0.5);
    attack(&mut a, veid);
    assert!(a.until(2.0, |b| sounds(b).iter().any(|s| s == "game.player.hurt")), "공격자 S29 game.player.hurt: {:?}", sounds(&a));
    // S0B 는 wn.f 에서 피해(pr.a — 소리) 뒤에 온다
    assert!(a.until(1.0, |b| anims(b).contains(&(veid, 4))), "PvP 치명 S0B 4: {:?}", anims(&a));
    v.pump(0.5);
    assert!(!sounds(&v).iter().any(|s| s == "game.player.hurt"), "맞은 사람은 자기 피격 S29 를 안 받음: {:?}", sounds(&v));
    let st: Vec<i8> = v
        .log
        .iter()
        .filter(|p| p[0] == 0x1A)
        .filter_map(|p| {
            let mut r = Buf::new(&p[1..]);
            (r.i32().unwrap() == veid).then(|| r.i8().unwrap())
        })
        .collect();
    assert!(st.contains(&2), "맞은 사람 자신은 S19 2 로 소리를 낸다: {st:?}");
    eprintln!("[수치] 공격자 소리 {:?}, 피해자 S19 {st:?}", sounds(&a));
    drop(a);
    drop(v);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
