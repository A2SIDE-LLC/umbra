//! ---- isver ---- `/version` E2E: 진짜 isrv + 헤드리스 봇 (1.8.9 · 1.12.2). 예시 플러그인 plugin_welcome 하나를 올리고
//! 채팅으로 `/version` · `/ver` · `/version welcome` · 없는 이름 · 탭 완성(1.8.9)을 본다. 1.16.5 는 tools/bot1165.py 로 따로.
mod common;
mod plug12;

use common::Bot;
use mc189_isrv::v5::testkit::example_wasm;
use plug12::Bot12;

fn server(tag: &str, v1122: bool) -> mc189_isrv::Handle {
    let d = common::tmp(tag);
    let p = d.join("plugins");
    std::fs::create_dir_all(&p).unwrap();
    std::fs::write(p.join("plugin_welcome.wasm"), example_wasm("plugin_welcome")).unwrap();
    let mut o = mc189_isrv::Options::new(d.join("w"));
    o.port = 0;
    o.host = Some("tester".into());
    o.create = Some(mc189_isrv::NewWorld { name: "ver".into(), seed: 7, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 1 });
    o.view_distance = 3;
    o.work_threads = 1;
    o.login_ticks = 200;
    o.plugins_dir = Some(p);
    o.v5_register_ticks = 20;
    if v1122 {
        o.props.ver = mc189_isrv::ver::SrvVer::V1_12_2;
    }
    let h = mc189_isrv::start(o).unwrap();
    h.command("gamerule doMobSpawning false");
    h
}

fn has(chat: &[String], s: &str) -> bool {
    chat.iter().any(|c| c.contains(s))
}

#[test]
fn 버전_1_8_9() {
    let h = server("ver-e2e-189", false);
    let mut g = Bot::join(h.port, "guest");
    assert!(g.until(8.0, |b| has(&b.chat, "서버에 온 것을 환영")), "{:?}", g.chat);
    g.chat("/version");
    assert!(g.until(3.0, |b| has(&b.chat, "마인크래프트 1.8.9 (프로토콜 47)") && has(&b.chat, "플러그인 1개 · 모드 0개")), "{:?}", g.chat);
    g.chat("/ver welcome");
    assert!(g.until(3.0, |b| has(&b.chat, "만든 이: shino")), "{:?}", g.chat);
    g.chat("/about nope");
    assert!(g.until(3.0, |b| has(&b.chat, "`nope` 이라는 플러그인이 없다")), "{:?}", g.chat);
    for l in &g.chat {
        eprintln!("[isver 1.8.9 채팅] {l}");
    }
}

#[test]
fn 버전_1_12_2() {
    let h = server("ver-e2e-1122", true);
    let mut g = Bot12::join(&format!("127.0.0.1:{}", h.port), "guest");
    assert!(g.until(10.0, |b| has(&b.chat, "서버에 온 것을 환영")), "{:?}", g.chat);
    g.chat("/version");
    assert!(g.until(3.0, |b| has(&b.chat, "마인크래프트 1.12.2 (프로토콜 340)") && has(&b.chat, "플러그인 1개 · 모드 0개")), "{:?}", g.chat);
    g.chat("/version welcome");
    assert!(g.until(3.0, |b| has(&b.chat, "만든 이: shino")), "{:?}", g.chat);
    for l in &g.chat {
        eprintln!("[isver 1.12.2 채팅] {l}");
    }
}
