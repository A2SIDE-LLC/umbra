//! 헤드리스 시험 (rs-cmds3): /entitydata 는 정품처럼 readFromNBT 만 부른다 (ac.java → pk.f(dn)).
//! NBT 칸은 다시 읽고 AI 기억(대상·길)은 그대로라, 플레이어를 쫓던 좀비가 계속 쫓는다.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::Buf;
use mc189_isrv::{start, NewWorld, Options};

fn flat(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "엔티티데이터".into(), seed: 42, game_mode: 0, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}

fn chat_has(b: &Bot, s: &str) -> bool {
    b.chat.iter().any(|c| c.contains(s))
}

fn wait_chat(b: &mut Bot, s: &str) -> bool {
    b.until(4.0, |b| chat_has(b, s))
}

fn first_varint(p: &[u8]) -> i32 {
    Buf::new(&p[1..]).varint().unwrap()
}

/// S0F 스폰 (eid, 종류)
fn mob_spawns(b: &Bot) -> Vec<(i32, u8)> {
    b.log
        .iter()
        .filter(|p| p[0] == 0x0F)
        .map(|p| {
            let mut r = Buf::new(&p[1..]);
            (r.varint().unwrap(), r.u8().unwrap())
        })
        .collect()
}

/// 그 엔티티의 상대 이동(S15)·절대 이동(S18)·머리(S19) 수
fn moves(b: &Bot, eid: i32) -> usize {
    b.log.iter().filter(|p| matches!(p[0], 0x15 | 0x18 | 0x19) && first_varint(p) == eid).count()
}

#[test]
fn entitydata_keeps_zombie_chasing() {
    let dir = tmp("entdata");
    let h = start(flat(&dir)).unwrap();
    h.command("gamerule doMobSpawning false");
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81 && b.health.is_some()));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.chat("/time set 18000");
    bot.pump(0.3);

    // 8칸 옆 좀비 — 추적 범위(16) 안
    bot.chat("/summon Zombie 8.5 4 0.5");
    assert!(bot.until(3.0, |b| mob_spawns(b).iter().any(|s| s.1 == 54)), "S0F 좀비");
    let eid = mob_spawns(&bot).iter().find(|s| s.1 == 54).unwrap().0;
    // 이미 쫓기 시작했는지 (이동 패킷)
    assert!(bot.until(10.0, |b| moves(b, eid) >= 3), "좀비가 다가와야 함: {}", moves(&bot, eid));
    let before = moves(&bot, eid);

    // /entitydata {CustomName:"x"} — 정품은 readFromNBT 만 부른다
    bot.chat("/entitydata @e[type=Zombie] {CustomName:\"x\"}");
    assert!(wait_chat(&mut bot, "commands.entitydata.success"), "{:?}", bot.chat);
    // 이름이 붙었는지 (선택자로 확인)
    bot.chat("/testfor @e[type=Zombie,name=x]");
    assert!(wait_chat(&mut bot, r#"commands.testfor.success","with":["x"]"#), "{:?}", bot.chat);

    // 계속 쫓아와 때린다 — AI 기억(대상)이 살아 있어야 한다
    let ok = bot.until(15.0, |b| b.health.is_some_and(|h| h.0 < 20.0));
    let after = moves(&bot, eid);
    eprintln!("[수치] entitydata 뒤 좀비 이동 패킷 {before} → {after}, 플레이어 체력 {:?}", bot.health);
    assert!(after > before + 3, "entitydata 뒤에도 계속 움직여야 함: {before} → {after}");
    assert!(ok, "계속 쫓아와 때려야 함: 체력 {:?}", bot.health);

    // 다른 NBT 칸도 그대로 다시 읽는다 (NoAI 는 AI 를 멈춘다)
    bot.chat("/entitydata @e[type=Zombie] {NoAI:1b}");
    assert!(wait_chat(&mut bot, "commands.entitydata.success"), "{:?}", bot.chat);
    bot.chat("/entitydata @e[type=Zombie] {}");
    assert!(wait_chat(&mut bot, "commands.entitydata.failed"), "{:?}", bot.chat);

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
