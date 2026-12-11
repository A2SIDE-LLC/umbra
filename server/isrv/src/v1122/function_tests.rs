//! ---- isrv12c ---- 함수 (nt·bm·ci·da) 시험
use super::*;

fn srv12(tag: &str) -> Server {
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    let mut s = crate::randtick::tests::overworld(tag);
    s.props.ver = crate::ver::SrvVer::V1_12_2;
    s
}

fn put(s: &Server, rel: &str, text: &str) {
    let p = s.level.dir.join("data/functions").join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn score(s: &Server, who: &str) -> Option<i32> {
    s.scoreboard.score(who, "n").map(|x| x.value)
}

fn run(s: &mut Server, l: &str) -> Vec<String> {
    crate::cmd::run_at_perm(s, None, None, l, (0.0, 4.0, 0.0))
}

#[test]
fn parse_skips_comments_and_rejects_unknown() {
    let s = srv12("fn-parse");
    assert_eq!(parse(&s, "# a\n\n  say hi  \nscoreboard players add x n 1\n").unwrap(), vec!["say hi", "scoreboard players add x n 1"]);
    assert!(parse(&s, "say a\n//x\n").unwrap_err().contains("use '#' not '//'"));
    assert!(parse(&s, "/say a\n").unwrap_err().contains("did you mean 'say'"));
    assert!(parse(&s, "nope\n").is_err());
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}

#[test]
fn function_runs_counts_nested_and_chain_limit() {
    let mut s = srv12("fn-run");
    run(&mut s, "scoreboard objectives add n dummy");
    put(&s, "t/inc.mcfunction", "scoreboard players add a n 1\nscoreboard players add a n 1\n");
    // 안에서 부른 함수는 대기열 앞에 (bm.d) — 줄 3개 = 명령 3번 (inc 부르기 1 + 그 안 2)
    put(&s, "t/outer.mcfunction", "function t:inc\nscoreboard players add b n 1\n");
    put(&s, "t/bad.mcfunction", "say x\nnotacommand\n");
    reload(&mut s);
    let o = run(&mut s, "function t:inc");
    assert!(o[0].contains("commands.function.success") && o[0].contains("\"2\""), "{o:?}");
    assert_eq!(score(&s, "a"), Some(2));
    let o = run(&mut s, "function T:Outer");
    // outer 줄 2 + 펼친 inc 줄 2 + 부르기 자리 1 → 정품 nt 는 펼침 자리도 한 번으로 센다: 1(function) + 1(d 펼침) + 2 + 1 = 5
    assert!(o[0].contains("\"5\""), "{o:?}");
    assert_eq!((score(&s, "a"), score(&s, "b")), (Some(4), Some(1)));
    assert!(run(&mut s, "function t:bad")[0].contains("commands.function.unknown"));
    assert!(run(&mut s, "function t:inc if @e[type=Zombie]")[0].contains("commands.function.skipped"));
    assert!(run(&mut s, "function t:inc unless @e[type=Zombie]")[0].contains("commands.function.success"));
    assert!(run(&mut s, "function t:inc maybe x")[0].contains("commands.function.usage"));
    // maxCommandChainLength 3: 3 번에서 멈춤
    run(&mut s, "gamerule maxCommandChainLength 3");
    let o = run(&mut s, "function t:outer");
    assert!(o[0].contains("\"3\""), "{o:?}");
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}

#[test]
fn game_loop_function_and_reload() {
    let mut s = srv12("fn-loop");
    run(&mut s, "scoreboard objectives add n dummy");
    put(&s, "t/loop.mcfunction", "scoreboard players add c n 1\n");
    tick(&mut s);
    assert_eq!(score(&s, "c"), None, "gameLoopFunction \"-\" 이면 안 돎");
    assert!(run(&mut s, "reload")[0].contains("commands.reload.success"));
    assert!(run(&mut s, "reload x")[0].contains("commands.reload.usage"));
    run(&mut s, "gamerule gameLoopFunction t:loop");
    tick(&mut s);
    tick(&mut s);
    assert_eq!(score(&s, "c"), Some(2));
    run(&mut s, "gamerule gameLoopFunction -");
    tick(&mut s);
    assert_eq!(score(&s, "c"), Some(2));
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}

/// ea actionbar · dr stopsound · dt teleport (1.12 서버만)
#[test]
fn title_actionbar_stopsound_teleport() {
    let mut s = srv12("fn-cmds");
    let (conn, rx) = crate::conn::Conn::test();
    let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
    p.joined = true;
    p.x = 10.5;
    p.y = 4.0;
    p.z = 10.5;
    p.yaw = 30.0;
    s.players.push(p);
    let raws = |rx: &std::sync::mpsc::Receiver<crate::conn::Msg>| -> Vec<Vec<u8>> {
        rx.try_iter()
            .filter_map(|m| if let crate::conn::Msg::Packet(b) = m { b.starts_with(&crate::v1122::wire::raw12(crate::proto::Out(vec![])).0).then(|| b[2..].to_vec()) } else { None })
            .collect()
    };
    let _ = raws(&rx);
    assert!(run(&mut s, "title a actionbar")[0].contains("commands.title.usage.title"));
    let o = run(&mut s, "title a actionbar {\"text\":\"hi\"}");
    assert!(o[0].contains("commands.title.success"), "{o:?}");
    let r = raws(&rx);
    assert_eq!(&r[0][..2], &[0x48, 2], "kp ACTIONBAR = 2");
    assert!(run(&mut s, "stopsound a nope")[0].contains("commands.stopsound.unknownSoundSource"));
    assert!(run(&mut s, "stopsound a")[0].contains("commands.stopsound.success.all"));
    assert!(run(&mut s, "stopsound a hostile")[0].contains("commands.stopsound.success.soundSource"));
    assert!(run(&mut s, "stopsound a block block.stone.break")[0].contains("commands.stopsound.success.individualSound"));
    let r = raws(&rx);
    // iw MC|StopSound: 채널 · 분류 · 이름
    let mut want = crate::proto::Out::id(0x18);
    want.string("MC|StopSound").string("").string("");
    assert_eq!(r[0], want.0);
    // teleport: 좌표 기준 = 보낸 사람 자리 (콘솔 0,4,0), y ±4096
    assert!(run(&mut s, "teleport a 1 2")[0].contains("commands.teleport.usage"));
    assert!(run(&mut s, "teleport a 0 5000 0")[0].contains("commands.generic.double.tooBig"));
    let o = run(&mut s, "teleport a ~1 ~ ~2");
    assert!(o[0].contains("commands.teleport.success.coordinates"), "{o:?}");
    assert_eq!((s.players[0].x, s.players[0].y, s.players[0].z), (1.0, 4.0, 2.0));
    // dg collisionRule → kl 0x44 의 충돌 규칙 자리
    run(&mut s, "scoreboard teams add red");
    assert!(run(&mut s, "scoreboard teams option red collisionRule")[0].contains("commands.scoreboard.teams.option.noValue"));
    assert!(run(&mut s, "scoreboard teams option red collisionRule sideways")[0].contains("commands.scoreboard.teams.option.noValue"));
    assert!(run(&mut s, "scoreboard teams option red collisionRule pushOwnTeam")[0].contains("commands.scoreboard.teams.option.success"));
    let t = s.scoreboard.teams.iter().find(|t| t.name == "red").unwrap().clone();
    assert_eq!(t.collision, "pushOwnTeam");
    let pk = crate::scoreboard::team_packet(&t, 0);
    let w = crate::v1122::wire::S2c::playing().out(&pk.0);
    let mut want = crate::proto::Out::id(0x44);
    want.string("red").i8(0).string("red").string("").string("").i8(3).string("always").string("pushOwnTeam").i8(-1).varint(0);
    assert_eq!(w[0], want.0);
    // 1.8.9 서버에는 없는 명령
    s.props.ver = crate::ver::SrvVer::V1_8_9;
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    for c in ["teleport a 0 4 0", "stopsound a", "function t:x", "reload", "recipe give a *"] {
        assert!(run(&mut s, c)[0].contains("commands.generic.notFound"), "{c}");
    }
}
