//! /debug 프로파일러 시험 (docs/lanes/rs-perf2.md).
//!
//! 정품 x(CommandDebug) 30-121 + nt(Profiler):
//!   /debug start → 다음 틱에 profiler 켜고 비운다 (MinecraftServer.au() → A() 의 T 처리)
//!   /debug stop  → `debug/profile-results-yyyy-MM-dd_HH.mm.ss.txt` 에
//!     "---- Minecraft Profiler Results ----" … "--- BEGIN PROFILE DUMP ---" … "[00] levels - …%/…%"
//!     … "--- END PROFILE DUMP ---" 를 쓰고 profiler 를 끈다 (정품은 root 자기 줄을 찍지 않는다).
mod common;

use mc189_isrv::{start, NewWorld, Options};


fn chat_has(b: &common::Bot, s: &str) -> bool {
    b.chat.iter().any(|c| c.contains(s))
}

#[test]
fn debug_start_stop_writes_vanilla_profile() {
    let dir = common::tmp("perf2-debug");
    let mut o = Options::new(&dir);
    o.create = Some(NewWorld { name: "dbg".into(), seed: 3, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 0 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o.cheats = Some(true);
    o.work_threads = 4;
    let h = start(o).unwrap();
    let mut bot = common::Bot::join(h.port, "host");
    assert!(bot.until(20.0, |b| b.chunks.len() >= 81), "청크 {}", bot.chunks.len());

    // 시작 전 stop 은 정품처럼 notStarted
    bot.chat("/debug stop");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.debug.notStarted")), "{:?}", bot.chat);

    // start → 몇 틱 → stop
    bot.chat("/debug start");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.debug.start")), "{:?}", bot.chat);
    bot.pump(1.5); // 30틱쯤
    bot.chat("/debug stop");
    assert!(bot.until(5.0, |b| chat_has(b, "commands.debug.stop")), "{:?}", bot.chat);
    let line = bot.chat.iter().find(|c| c.contains("commands.debug.stop")).unwrap().clone();
    // 정품 x: commands.debug.stop [Float 초, 틱 수]
    let re_ok = line.contains(r#""with":[""#) && line.contains('.');
    assert!(re_ok, "정품 문구가 아니다: {line}");

    // 파일: <세계 폴더>/debug/profile-results-yyyy-MM-dd_HH.mm.ss.txt
    let dbg = dir.join("debug");
    let names: Vec<String> = std::fs::read_dir(&dbg).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    assert_eq!(names.len(), 1, "프로파일 파일이 하나가 아니다: {names:?}");
    let name = &names[0];
    assert!(name.starts_with("profile-results-") && name.ends_with(".txt"), "파일 이름: {name}");
    // yyyy-MM-dd_HH.mm.ss
    let stamp = name.trim_start_matches("profile-results-").trim_end_matches(".txt");
    let ok = stamp.len() == 19
        && stamp.as_bytes()[4] == b'-'
        && stamp.as_bytes()[7] == b'-'
        && stamp.as_bytes()[10] == b'_'
        && stamp.as_bytes()[13] == b'.'
        && stamp.as_bytes()[16] == b'.'
        && stamp.chars().enumerate().all(|(i, c)| [4, 7, 10, 13, 16].contains(&i) || c.is_ascii_digit());
    assert!(ok, "날짜 형식이 yyyy-MM-dd_HH.mm.ss 가 아니다: {stamp}");

    let text = std::fs::read_to_string(dbg.join(name)).unwrap();
    eprintln!("[수치] 프로파일 파일 {name} ({}바이트)\n{}", text.len(), text);
    assert!(text.starts_with("---- Minecraft Profiler Results ----\n// "), "{text}");
    assert!(text.contains("\n\nTime span: "), "Time span 줄: {text}");
    assert!(text.contains(" ms\nTick span: "), "Tick span 줄: {text}");
    assert!(text.contains(" ticks\n// This is approximately "), "{text}");
    assert!(text.contains(" ticks per second. It should be 20 ticks per second\n\n"), "{text}");
    assert!(text.contains("--- BEGIN PROFILE DUMP ---\n\n"), "{text}");
    assert!(text.contains("\n--- END PROFILE DUMP ---\n\n"), "{text}");
    // 정품 덤프는 root 자신의 줄을 찍지 않는다 (x.a(0,"root") 는 list[1..] 만) — 첫 줄은 root 의 첫 자식
    let dump = text.split("--- BEGIN PROFILE DUMP ---\n\n").nth(1).unwrap();
    assert!(dump.starts_with("[00] "), "덤프 첫 줄: {dump}");
    assert!(!text.contains("[00] root - "), "정품은 root 자기 줄을 찍지 않는다:\n{text}");
    assert!(dump.contains("[00] levels - "), "levels 줄이 없다:\n{text}");
    // 정품 섹션 이름들 (root 아래 levels / 차원 이름 / tick / connection / players / tracker)
    let names: Vec<String> = text
        .lines()
        .filter(|l| l.starts_with('['))
        .filter_map(|l| l.split_once("] ").map(|(_, r)| r.trim_start().split(" - ").next().unwrap_or("").to_string()))
        .collect();
    for sec in ["levels", "dbg", "tick", "connection", "players", "tracker", "chunkSource"] {
        assert!(names.iter().any(|n| n == sec), "구간 {sec} 가 덤프에 없다: {names:?}");
    }
    // 모든 줄이 "[NN] <들여쓰기><이름> - %.2f%%/%.2f%%"
    for l in text.lines().filter(|l| l.starts_with('[')) {
        let (depth, rest) = l.split_at(5);
        assert!(depth.starts_with('[') && depth.ends_with("] ") && depth[1..3].parse::<u32>().is_ok(), "깊이 표기: {l}");
        let (_, pcts) = rest.rsplit_once(" - ").expect(" - ");
        let (a, b) = pcts.trim_end_matches('%').split_once("%/").expect("%/");
        assert!(a.parse::<f64>().is_ok() && b.parse::<f64>().is_ok(), "% 표기: {l}");
    }

    // 끈 뒤에는 다시 stop 이 notStarted (정품: c.a=false)
    bot.chat("/debug stop");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.debug.notStarted")), "{:?}", bot.chat);

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn debug_usage_and_second_start_clears() {
    let dir = common::tmp("perf2-debug2");
    let mut o = Options::new(&dir);
    o.create = Some(NewWorld { name: "dbg".into(), seed: 4, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 0 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o.cheats = Some(true);
    o.work_threads = 4;
    let h = start(o).unwrap();
    let mut bot = common::Bot::join(h.port, "host");
    assert!(bot.until(20.0, |b| b.chunks.len() >= 81));
    bot.chat("/debug");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.debug.usage")), "{:?}", bot.chat);
    bot.chat("/debug nonsense");
    assert!(bot.until(3.0, |b| b.chat.iter().filter(|c| c.contains("commands.debug.usage")).count() >= 2), "{:?}", bot.chat);
    // 두 번 start 해도 마지막 것이 기준 (정품도 덮어쓴다)
    bot.chat("/debug start");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.debug.start")));
    bot.pump(0.5);
    bot.chat("/debug start");
    assert!(bot.until(3.0, |b| b.chat.iter().filter(|c| c.contains("commands.debug.start")).count() >= 2));
    bot.pump(0.5);
    bot.chat("/debug stop");
    assert!(bot.until(5.0, |b| chat_has(b, "commands.debug.stop")));
    let n = std::fs::read_dir(dir.join("debug")).unwrap().count();
    assert_eq!(n, 1, "파일이 하나여야 한다: {n}");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// /debug 를 켜 두면 틱이 느려지지 않는가 (계측기 오버헤드) — 대략만 본다
#[test]
fn debug_profiler_overhead_small() {
    let dir = common::tmp("perf2-debug3");
    let mut o = Options::new(&dir);
    o.create = Some(NewWorld { name: "dbg".into(), seed: 5, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 0 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o.cheats = Some(true);
    o.work_threads = 4;
    let h = start(o).unwrap();
    let mut bot = common::Bot::join(h.port, "host");
    assert!(bot.until(20.0, |b| b.chunks.len() >= 81));
    bot.pump(1.0);
    h.reset_tick_stats();
    bot.pump(2.0);
    let (_, off, n1) = h.tick_stats();
    bot.chat("/debug start");
    bot.pump(1.0);
    h.reset_tick_stats();
    bot.pump(2.0);
    let (_, on, n2) = h.tick_stats();
    bot.chat("/debug stop");
    bot.pump(0.5);
    eprintln!("[수치] 계측 끔 평균 틱 {off:.3}ms ({n1}틱), 켬 {on:.3}ms ({n2}틱)");
    assert!(on < off * 1.5 + 0.5, "계측 오버헤드가 너무 크다: {off:.3} → {on:.3}");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
