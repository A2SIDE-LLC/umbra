//! 헤드리스 시험: 명령 피드백이 정품처럼 번역 키(ChatComponentTranslation)로 가는지 (레인 c1101-cmdtr).
//! 보낸 S02 의 JSON 을 풀어 translate 키·with 인자·색을 본다. 정품 근거는 src/cmd_tr.rs 주석.
mod common;
use common::{tmp, Bot};
use mc189_isrv::{start, NewWorld, Options};
use serde_json::Value;

fn flat(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "번역".into(), seed: 42, game_mode: 0, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}

fn parsed(b: &Bot) -> Vec<Value> {
    b.chat.iter().filter_map(|c| serde_json::from_str(c).ok()).collect()
}

/// translate 키가 `key` 인 S02 성분들
fn with_key(b: &Bot, key: &str) -> Vec<Value> {
    parsed(b).into_iter().filter(|v| v["translate"] == key).collect()
}

fn args(v: &Value) -> Vec<Value> {
    v["with"].as_array().cloned().unwrap_or_default()
}

/// 명령 하나를 보내고 그 뒤에 온 S02 들만 남긴다
fn run(b: &mut Bot, cmd: &str) {
    b.chat.clear();
    b.chat(cmd);
    b.pump(0.4);
}

#[test]
fn command_feedback_is_translated() {
    let dir = tmp("cmdtr-keys");
    let h = start(flat(&dir)).unwrap();
    let mut host = Bot::join(h.port, "host");
    assert!(host.until(10.0, |b| b.chunks.len() >= 9));
    host.pump(0.3);

    // br: commands.time.set [6000] — 흰 글자(색 없음)
    run(&mut host, "/time set 6000");
    let v = with_key(&host, "commands.time.set");
    assert_eq!(v.len(), 1, "time.set: {:?}", host.chat);
    assert_eq!(args(&v[0]), vec![Value::from("6000")]);
    assert!(v[0].get("color").is_none());
    assert!(!host.chat.iter().any(|c| c.contains("Set the time")), "영어 문장 남음: {:?}", host.chat);

    // time set abc → num.invalid [abc], 빨강
    run(&mut host, "/time set abc");
    let v = with_key(&host, "commands.generic.num.invalid");
    assert_eq!(v.len(), 1, "{:?}", host.chat);
    assert_eq!(args(&v[0]), vec![Value::from("abc")]);
    assert_eq!(v[0]["color"], "red");

    // 사용법: commands.generic.usage [ {translate: commands.time.usage} ]
    run(&mut host, "/time");
    let v = with_key(&host, "commands.generic.usage");
    assert_eq!(v.len(), 1, "{:?}", host.chat);
    assert_eq!(args(&v[0])[0]["translate"], "commands.time.usage");

    // 없는 명령 → commands.generic.notFound 빨강
    run(&mut host, "/nosuchcmd");
    let v = with_key(&host, "commands.generic.notFound");
    assert_eq!(v.len(), 1, "{:?}", host.chat);
    assert_eq!(v[0]["color"], "red");

    // S10: /gamemode 9 → tooBig [9, 3] (관전 3 까지)
    run(&mut host, "/gamemode 9");
    let v = with_key(&host, "commands.generic.num.tooBig");
    assert_eq!(v.len(), 1, "{:?}", host.chat);
    assert_eq!(args(&v[0]), vec![Value::from("9"), Value::from("3")]);

    // S10: 없는 플레이어 → player.notFound, getEntity 자리의 없는 이름 → entity.invalidUuid
    run(&mut host, "/gamemode 1 nobody");
    assert_eq!(with_key(&host, "commands.generic.player.notFound").len(), 1, "{:?}", host.chat);
    run(&mut host, "/tp nobody");
    assert_eq!(with_key(&host, "commands.generic.entity.invalidUuid").len(), 1, "{:?}", host.chat);

    // S10: /give 없는 아이템 → give.item.notFound [minecraft:nosuchitem]
    run(&mut host, "/clear host nosuchitem");
    let v = with_key(&host, "commands.give.item.notFound");
    assert_eq!(v.len(), 1, "{:?}", host.chat);
    assert_eq!(args(&v[0]), vec![Value::from("minecraft:nosuchitem")]);

    // 두 번째 op 를 들여 알림(chat.type.admin)을 본다
    let mut op2 = Bot::join(h.port, "op2");
    assert!(op2.until(10.0, |b| b.chunks.len() >= 9));
    run(&mut host, "/op op2");
    op2.pump(0.3);

    // S8: /gamemode 3 (자기) — flag 1: 자신은 gameMode.changed 만, success.self 는 못 받는다.
    op2.chat.clear();
    run(&mut host, "/gamemode 3");
    assert_eq!(with_key(&host, "gameMode.changed").len(), 1, "{:?}", host.chat);
    assert!(with_key(&host, "commands.gamemode.success.self").is_empty(), "flag 1 무시: {:?}", host.chat);
    op2.pump(0.3);
    let adm = with_key(&op2, "chat.type.admin");
    assert_eq!(adm.len(), 1, "op 알림: {:?}", op2.chat);
    let a = args(&adm[0]);
    assert_eq!(a[0], "host");
    assert_eq!(a[1]["translate"], "commands.gamemode.success.self");
    assert_eq!(args(&a[1])[0]["translate"], "gameMode.spectator");
    assert_eq!(adm[0]["color"], "gray");
    assert_eq!(adm[0]["italic"], true);
    run(&mut host, "/gamemode 0");

    // S10: /kill — outOfWorld 피해로 죽는다 ("세계 밖으로 떨어졌습니다"), 성공 줄 인자는 이름 성분(f_())
    run(&mut host, "/kill");
    host.pump(0.3);
    assert!(parsed(&host).iter().any(|v| v["translate"] == "death.attack.outOfWorld"), "죽음 메시지: {:?}", host.chat);
    let v = with_key(&host, "commands.kill.successful");
    assert_eq!(v.len(), 1, "{:?}", host.chat);
    let who = &args(&v[0])[0];
    assert_eq!(who["text"], "host");
    assert_eq!(who["insertion"], "host");
    assert_eq!(who["clickEvent"]["value"], "/msg host ");
    assert_eq!(who["hoverEvent"]["action"], "show_entity");

    // 직접 보내는 것(seed·help)은 알림이 아니다 — op2 에게 안 간다
    op2.pump(0.3);
    op2.chat.clear();
    run(&mut host, "/seed");
    assert_eq!(args(&with_key(&host, "commands.seed.success")[0]), vec![Value::from("42")]);
    run(&mut host, "/help");
    let hd = with_key(&host, "commands.help.header");
    assert_eq!(hd.len(), 1, "{:?}", host.chat);
    assert_eq!(hd[0]["color"], "dark_green");
    assert_eq!(with_key(&host, "commands.help.footer").len(), 1);
    op2.pump(0.3);
    assert!(with_key(&op2, "chat.type.admin").is_empty(), "직접 메시지가 op 에게: {:?}", op2.chat);

    // sendCommandFeedback false: 알림 줄은 안 오고, 오류는 여전히 온다 (bd.a / j.a)
    run(&mut host, "/gamerule sendCommandFeedback false");
    run(&mut host, "/time set 1000");
    assert!(with_key(&host, "commands.time.set").is_empty(), "{:?}", host.chat);
    run(&mut host, "/time set -1");
    assert_eq!(with_key(&host, "commands.generic.num.tooSmall").len(), 1, "{:?}", host.chat);

    h.stop();
}
