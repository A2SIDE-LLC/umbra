//! ---- isplug ---- 서버 플러그인 E2E (docs/lanes/isplug.md §7): 진짜 isrv + 헤드리스 봇 (1.8.9 프로토콜 47 · 1.12.2 프로토콜 340).
//! 예시 플러그인 3 개(plugin_welcome·plugin_protect·plugin_chatfilter)를 wasm 으로 빌드해 `plugins/` 에 넣고,
//! 月蝕 접속 절차 없이 들어온 봇(바닐라 클라와 같음)으로 환영·/spawn·보호 구역(막힌 부수기가 되돌아옴)·채팅 필터·권한·
//! /plugins·/plugin reload 를 본다. 포트는 OS 가 고른다 (`o.port = 0` — 고정 포트 충돌 없음).
//! ---- isplug2 ---- 서비스: plugin_economy(내놓음) + plugin_shop(uses) — 사기·콘솔 명령·다시 불러오기 뒤 이어짐·제공자 끄면 같이 꺼짐.
mod common;
mod plug12;

use common::Bot;
use mc189_isrv::proto::Buf;
use mc189_isrv::v5::testkit::example_wasm;
use plug12::Bot12;
use std::path::Path;

const PLUGINS: [&str; 3] = ["plugin_welcome", "plugin_protect", "plugin_chatfilter"];

/// 플러그인 폴더 + 보호 반지름 3 (봇 손 닿는 곳에서 안/밖을 다 본다)
fn setup(tag: &str) -> std::path::PathBuf {
    let d = common::tmp(tag);
    let p = d.join("plugins");
    std::fs::create_dir_all(p.join("protect")).unwrap();
    for n in PLUGINS {
        std::fs::write(p.join(format!("{n}.wasm")), example_wasm(n)).unwrap();
    }
    std::fs::write(p.join("protect/config.json"), "{\"radius\": 3, \"message\": \"여기는 보호 구역이다\"}").unwrap();
    d
}

fn server(d: &Path, v1122: bool) -> mc189_isrv::Handle {
    let mut o = mc189_isrv::Options::new(d.join("w"));
    o.port = 0; // ---- isplug2 ---- 빈 포트를 OS 가 고른다 (h.port)
    o.host = Some("tester".into());
    o.create = Some(mc189_isrv::NewWorld { name: "plug".into(), seed: 7, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 1 });
    o.view_distance = 3;
    o.work_threads = 1;
    o.login_ticks = 200;
    o.plugins_dir = Some(d.join("plugins"));
    // 月蝕 클라 확인 기다림을 짧게 — 플러그인만 있으면 접속 절차가 없어야 한다 (기다림을 넘겨도 안 끊김)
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

/// 「스폰으로 왔다 (x y z)」 의 x z
fn spawn_of(chat: &[String]) -> Option<(i32, i32)> {
    let c = chat.iter().rev().find(|c| c.contains("스폰으로 왔다 ("))?;
    let inner = c.split("스폰으로 왔다 (").nth(1)?.split(')').next()?;
    let v: Vec<i32> = inner.split(' ').filter_map(|x| x.parse().ok()).collect();
    Some((v[0], v[2]))
}

/// log[from..] 에 (x,y,z) S23 이 있으면 그 state
fn s23_since(b: &Bot, from: usize, pos: (i32, i32, i32)) -> Option<u16> {
    b.log[from..].iter().filter(|p| p.first() == Some(&0x23)).find_map(|p| {
        let mut r = Buf::new(&p[1..]);
        let at = r.pos().ok()?;
        let s = r.varint().ok()? as u16;
        (at == pos).then_some(s)
    })
}

#[test]
fn 플러그인_1_8_9_끝에서_끝() {
    let d = setup("plug-e2e-189");
    let h = server(&d, false);
    let mut g = Bot::join(h.port, "guest");
    // 환영: 모두에게 + 본인 + 제목 (S45). 月蝕 확인 패킷 없이 그냥 들어온다
    assert!(g.until(8.0, |b| has(&b.chat, "서버에 온 것을 환영") && b.chunks.len() >= 9), "환영 없음: {:?}", g.chat);
    assert!(has(&g.chat, "guest 님이 들어왔다"));
    assert!(g.log.iter().any(|p| p.first() == Some(&0x45)), "제목 S45 없음");
    assert!(!g.log.iter().any(|p| p.first() == Some(&0x3F) && p.windows(12).any(|w| w == b"gesshoku:reg")), "플러그인은 접속 절차를 안 만든다");
    g.pump(1.6); // v5_register_ticks(20) 을 넘겨도 안 끊긴다

    // /spawn (권한 welcome.spawn 기본 true) — 정품 /tp 길로 스폰
    g.chat("/spawn");
    assert!(g.until(4.0, |b| has(&b.chat, "스폰으로 왔다")), "/spawn 답 없음: {:?}", g.chat);
    let (sx, sz) = spawn_of(&g.chat).unwrap();
    assert!(g.until(3.0, |b| (b.pos.0 - (sx as f64 + 0.5)).abs() < 0.01 && (b.pos.2 - (sz as f64 + 0.5)).abs() < 0.01), "자리 {:?} (스폰 {sx} {sz})", g.pos);
    let y = g.pos.1.floor() as i32 - 1;

    // 보호 구역 (반지름 3): 창작 부수기(C07 0)가 막혀 그 칸이 S23 으로 되돌아온다. 밖(5 칸)은 부서진다
    let inside = (sx + 1, y, sz);
    let outside = (sx + 5, y, sz);
    let before = g.block(inside.0, inside.1, inside.2).unwrap();
    assert_ne!(before >> 4, 0, "땅이 있어야");
    let mark = g.log.len();
    g.dig(0, inside.0, inside.1, inside.2);
    assert!(g.until(3.0, |b| s23_since(b, mark, inside).is_some()), "막힌 부수기 S23 없음");
    assert_eq!(s23_since(&g, mark, inside), Some(before), "원래 블록으로 되돌아와야");
    assert!(g.until(2.0, |b| has(&b.chat, "보호 구역")), "액션바 없음");
    g.pump(0.4);
    assert_eq!(g.block(inside.0, inside.1, inside.2), Some(before));
    let mark = g.log.len();
    g.dig(0, outside.0, outside.1, outside.2);
    assert!(g.until(3.0, |b| s23_since(b, mark, outside) == Some(0)), "밖은 부서져야: {:?}", s23_since(&g, mark, outside));

    // 채팅 필터: 금지어 가리기
    g.chat("hello badword");
    assert!(g.until(3.0, |b| has(&b.chat, "hello *******")), "가린 채팅 없음: {:?}", g.chat);
    assert!(!g.chat.iter().any(|c| c.contains("badword")), "금지어가 새어 나감");
    assert!(has(&g.chat, "금지어는 가려진다 (1/3)"));
    // 권한: guest 는 chatfilter.admin(op) 없음 → 정품 「권한 없음」
    g.chat("/chatfilter list");
    assert!(g.until(3.0, |b| has(&b.chat, "commands.generic.permission")), "거절 없음");
    // /plugins 는 누구나
    g.chat("/plugins");
    assert!(g.until(3.0, |b| has(&b.chat, "플러그인 (3)")), "목록 없음: {:?}", g.chat);

    // op(주인) 이 금지어를 더하고 플러그인을 다시 불러온다
    let mut t = Bot::join(h.port, "tester");
    assert!(t.until(8.0, |b| has(&b.chat, "서버에 온 것을 환영")));
    t.chat("/chatfilter add foo");
    assert!(t.until(3.0, |b| has(&b.chat, "금지어 추가: foo")), "{:?}", t.chat);
    g.chat("foo bar");
    assert!(g.until(3.0, |b| has(&b.chat, "*** bar")), "새 금지어: {:?}", g.chat);
    t.chat("/plugin reload protect");
    assert!(t.until(4.0, |b| has(&b.chat, "다시 올렸다")), "다시 불러오기: {:?}", t.chat);
    // 다시 불러온 뒤에도 보호 (설정 파일 그대로)
    let inside2 = (sx - 1, y, sz);
    let before2 = g.block(inside2.0, inside2.1, inside2.2).unwrap();
    let mark = g.log.len();
    g.dig(0, inside2.0, inside2.1, inside2.2);
    assert!(g.until(3.0, |b| s23_since(b, mark, inside2).is_some()));
    assert_eq!(s23_since(&g, mark, inside2), Some(before2));
    // op 는 protect.bypass (기본 op) — 부서진다
    t.chat(&format!("/tp tester {} {} {}", sx as f64 + 0.5, y + 1, sz as f64 + 0.5));
    t.pump(0.6);
    let inside3 = (sx, y, sz + 1);
    let mark = t.log.len();
    t.dig(0, inside3.0, inside3.1, inside3.2);
    let bt = &mut t;
    let ok = bt.until(3.0, |b| b.log[mark..].iter().any(|p| p.first() == Some(&0x23) && {
        let mut r = Buf::new(&p[1..]);
        r.pos().ok() == Some(inside3) && r.varint().ok() == Some(0)
    }));
    assert!(ok, "op 는 보호 구역에서도 부순다");
    // 데이터 폴더에 쓴 것
    assert!(std::fs::read_to_string(d.join("plugins/chatfilter/words.txt")).unwrap().contains("foo"));
    assert!(d.join("plugins/welcome/config.json").is_file());
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn 플러그인_1_12_2_같은_api() {
    let d = setup("plug-e2e-1122");
    let h = server(&d, true);
    let addr = format!("127.0.0.1:{}", h.port);
    let mut g = Bot12::join(&addr, "guest");
    assert!(g.until(10.0, |b| has(&b.chat, "서버에 온 것을 환영") && b.chunks.len() >= 9 && !b.teleports.is_empty()), "환영 없음: {:?}", g.chat);
    g.chat("/spawn");
    assert!(g.until(4.0, |b| has(&b.chat, "스폰으로 왔다")), "/spawn 답: {:?}", g.chat);
    let (sx, sz) = spawn_of(&g.chat).unwrap();
    assert!(g.until(3.0, |b| (b.pos.0 - (sx as f64 + 0.5)).abs() < 0.01 && (b.pos.2 - (sz as f64 + 0.5)).abs() < 0.01), "자리 {:?}", g.pos);
    let y = g.pos.1.floor() as i32 - 1;
    let inside = (sx + 1, y, sz);
    let outside = (sx + 5, y, sz);
    let before = g.block(inside.0, inside.1, inside.2).unwrap();
    assert_ne!(before >> 4, 0);
    g.blocks.remove(&inside);
    g.dig(0, inside.0, inside.1, inside.2, 1);
    assert!(g.until(3.0, |b| b.blocks.contains_key(&inside)), "막힌 부수기 S0B 없음");
    assert_eq!(g.blocks[&inside], before, "원래 블록으로");
    g.blocks.remove(&outside);
    g.dig(0, outside.0, outside.1, outside.2, 1);
    assert!(g.until(3.0, |b| b.blocks.get(&outside) == Some(&0)), "밖은 부서져야");
    g.chat("hello badword");
    assert!(g.until(3.0, |b| has(&b.chat, "hello *******")), "가린 채팅: {:?}", g.chat);
    assert!(!g.chat.iter().any(|c| c.contains("badword")));
    g.chat("/plugins");
    assert!(g.until(3.0, |b| has(&b.chat, "플러그인 (3)")));
    assert!(g.kicked.is_none());
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}

/// ---- isplug2 ---- 플러그인끼리 서비스: 경제(economy) + 상점(shop, uses economy). 1.8.9·1.12.2 봇
fn setup_svc(tag: &str) -> std::path::PathBuf {
    let d = common::tmp(tag);
    let p = d.join("plugins");
    std::fs::create_dir_all(&p).unwrap();
    for n in ["plugin_economy", "plugin_shop"] {
        std::fs::write(p.join(format!("{n}.wasm")), example_wasm(n)).unwrap();
    }
    d
}

#[test]
fn 플러그인_서비스_경제와_상점_1_8_9() {
    let d = setup_svc("plug-svc-189");
    let h = server(&d, false);
    assert_ne!(h.port, 0);
    let mut g = Bot::join(h.port, "guest");
    assert!(g.until(8.0, |b| b.chunks.len() >= 9), "접속");
    g.chat("/balance");
    assert!(g.until(4.0, |b| has(&b.chat, "guest 의 잔액: 100 코인")), "잔액: {:?}", g.chat);
    // 상점이 economy.withdraw 로 돈을 빼고 정품 /give 로 준다
    g.chat("/shop buy bread");
    assert!(g.until(4.0, |b| has(&b.chat, "bread x4 를 샀다 (남은 돈 90 코인)")), "사기: {:?}", g.chat);
    g.chat("/shop buy diamond");
    assert!(g.until(4.0, |b| has(&b.chat, "diamond x1 를 샀다 (남은 돈 0 코인)")), "{:?}", g.chat);
    g.chat("/shop buy bread");
    assert!(g.until(4.0, |b| has(&b.chat, "돈이 모자란다 (0 코인)")), "모자람(거절 글이 상점까지): {:?}", g.chat);
    // 콘솔이 보낸 플러그인 명령 (보낸이 콘솔)
    h.command("eco give guest 50");
    g.pump(0.5);
    g.chat("/shop");
    assert!(g.until(4.0, |b| has(&b.chat, "가진 돈: 50 코인")), "콘솔 /eco give: {:?}", g.chat);
    // 제공자를 다시 불러와도 상점은 그대로 이어진다 (이름으로 부름, 잔액은 데이터 폴더)
    let mut t = Bot::join(h.port, "tester");
    assert!(t.until(8.0, |b| b.chunks.len() >= 9));
    t.chat("/plugin reload economy");
    assert!(t.until(4.0, |b| has(&b.chat, "다시 올렸다")), "{:?}", t.chat);
    g.chat("/shop buy torch");
    assert!(g.until(4.0, |b| has(&b.chat, "torch x16 를 샀다 (남은 돈 45 코인)")), "다시 불러온 뒤: {:?}", g.chat);
    t.chat("/plugin services");
    assert!(t.until(4.0, |b| has(&b.chat, "economy ← economy")), "{:?}", t.chat);
    // 제공자를 끄면 uses 로 쓰던 상점도 같이 꺼진다
    t.chat("/plugin disable economy");
    assert!(t.until(4.0, |b| has(&b.chat, "함께 끔: shop")), "{:?}", t.chat);
    g.chat("/plugins");
    assert!(g.until(4.0, |b| has(&b.chat, "economy(꺼짐)") && has(&b.chat, "shop(꺼짐)")), "{:?}", g.chat);
    h.stop();
    assert!(std::fs::read_to_string(d.join("plugins/economy/balances.txt")).unwrap().contains("guest 45"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn 플러그인_서비스_1_12_2() {
    let d = setup_svc("plug-svc-1122");
    let h = server(&d, true);
    let addr = format!("127.0.0.1:{}", h.port);
    let mut g = Bot12::join(&addr, "guest");
    assert!(g.until(10.0, |b| b.chunks.len() >= 9 && !b.teleports.is_empty()), "접속");
    g.chat("/shop buy bread");
    assert!(g.until(4.0, |b| has(&b.chat, "bread x4 를 샀다 (남은 돈 90 코인)")), "사기: {:?}", g.chat);
    g.chat("/balance");
    assert!(g.until(4.0, |b| has(&b.chat, "guest 의 잔액: 90 코인")), "{:?}", g.chat);
    assert!(g.kicked.is_none());
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}
