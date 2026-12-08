//! 헤드리스 시험 (rs-cmds3): CommandResultStats(n) — 정품이 setCommandStat 을 부르는 모든 명령의
//! AffectedBlocks/Entities/Items·QueryResult·SuccessCount 를 정품 위치·값대로 적는지.
//! 소유자 세 가지: 플레이어(lf.au), 커맨드 블록(adc.g), 몹(/execute 가 감싼 sender).
mod common;
use common::{tmp, Bot};
use mc189_isrv::{start, NewWorld, Options};

fn flat(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "명령통계3".into(), seed: 42, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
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

/// 시험 준비: 목표 다섯 개를 만들고 host 의 점수를 0 으로 둔다 (정품 n 은 이미 있는 점수만 적는다)
fn setup(bot: &mut Bot) {
    for (o, disp) in [("ab", "blocks"), ("ae", "entities"), ("ai", "items"), ("qr", "query"), ("sc", "success")] {
        bot.chat(&format!("/scoreboard objectives add {o} dummy {disp}"));
        assert!(wait_chat(bot, &format!(r#"commands.scoreboard.objectives.add.success","with":["{o}"]"#)), "{:?}", bot.chat);
        bot.chat(&format!("/scoreboard players set host {o} 0"));
        assert!(wait_chat(bot, &format!(r#"commands.scoreboard.players.set.success","with":["{o}","host","0"]"#)), "{:?}", bot.chat);
    }
    // 종류별 CommandStats (정품 n.a.a: Name/Objective)
    for (kind, obj) in [("AffectedBlocks", "ab"), ("AffectedEntities", "ae"), ("AffectedItems", "ai"), ("QueryResult", "qr"), ("SuccessCount", "sc")] {
        bot.chat(&format!("/stats entity host set {kind} @p {obj}"));
        assert!(wait_chat(bot, &format!(r#"commands.stats.success","with":["{kind}","{obj}","@p"]"#)), "{:?}", bot.chat);
    }
    // 위 /stats 들이 sc·ae 를 1 로 만들었을 수 있다 — 다시 0
    bot.chat("/scoreboard players set host sc 0");
    assert!(wait_chat(bot, r#"commands.scoreboard.players.set.success","with":["sc","host","0"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard players set host ae 0");
    assert!(wait_chat(bot, r#"commands.scoreboard.players.set.success","with":["ae","host","0"]"#), "{:?}", bot.chat);
}

/// `/scoreboard players test host <obj> <v> <v>` 로 읽는다. 이 명령 자신은 sc/ae 를 1 로 덮는다.
fn score_is(bot: &mut Bot, obj: &str, v: i32) -> bool {
    bot.chat(&format!("/scoreboard players test host {obj} {v} {v}"));
    wait_chat(bot, &format!(r#"commands.scoreboard.players.test.success","with":["{v}","{v}","{v}"]"#))
}

#[test]
fn stats_affected_blocks() {
    let dir = tmp("stats3ab");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    setup(&mut bot);

    // be.java: setblock — 0 을 먼저 적고 성공하면 1
    bot.chat("/setblock 0 4 0 stone");
    assert!(wait_chat(&mut bot, "commands.setblock.success"), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ab", 1));
    // 실패해도 0 은 적힌다 (블록 이름 오류)
    bot.chat("/setblock 0 4 0 no_such_block");
    assert!(wait_chat(&mut bot, "commands.give.block.notFound"), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ab", 0));

    // af.java: fill — 성공한 블록 수
    bot.chat("/fill 0 4 1 2 4 1 stone");
    assert!(wait_chat(&mut bot, r#"{"translate":"commands.fill.success","with":["3"]}"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ab", 3));

    // u.java: clone — 복사한 블록 수
    bot.chat("/clone 0 4 1 2 4 1 0 4 3");
    assert!(wait_chat(&mut bot, r#"{"translate":"commands.clone.success","with":["3"]}"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ab", 3));

    // v.java: testforblocks — 비교한 블록 수
    bot.chat("/testforblocks 0 4 1 2 4 1 0 4 3");
    assert!(wait_chat(&mut bot, r#"commands.compare.success","with":["3"]"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ab", 3));

    // bp.java: testforblock — 0 먼저, 성공 1
    bot.chat("/testforblock 0 4 0 stone");
    assert!(wait_chat(&mut bot, r#"commands.testforblock.success","with":["0","4","0"]"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ab", 1));
    bot.chat("/testforblock 0 4 0 dirt");
    assert!(wait_chat(&mut bot, r#"commands.testforblock.failed.tile","with":["0","4","0","Stone","Dirt"]"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ab", 0));

    // s.java: blockdata — 0 먼저, 성공 1 (타일 블록)
    bot.chat("/setblock 5 4 5 command_block");
    assert!(wait_chat(&mut bot, "commands.setblock.success"), "{:?}", bot.chat);
    bot.chat("/blockdata 5 4 5 {Command:\"say hi\"}");
    assert!(wait_chat(&mut bot, "commands.blockdata.success"), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ab", 1));

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stats_items_and_query() {
    let dir = tmp("stats3ai");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    setup(&mut bot);

    // aj.java: give — 실제로 들어간 개수
    bot.chat("/give host stone 5");
    assert!(wait_chat(&mut bot, r#"commands.give.success","with":[{"color":"white","extra":[{"text":"Stone"}"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ai", 5));

    // ax.java: replaceitem — 0 먼저, 성공하면 개수
    bot.chat("/replaceitem entity host slot.hotbar.1 dirt 3");
    assert!(wait_chat(&mut bot, r#"commands.replaceitem.success","with":["1","3",{"color":"white","extra":[{"text":"Dirt"}"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ai", 3));

    // t.java: clear — 지운 개수 (0 이어도 적는다)
    bot.chat("/clear host stone");
    assert!(wait_chat(&mut bot, r#"commands.clear.success","with":["host","5"]"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ai", 5));
    bot.chat("/clear host stone");
    assert!(wait_chat(&mut bot, r#"commands.clear.failure","with":["host"]"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ai", 0));

    // ab.java: enchant — 0 먼저, 성공하면 1 (손에 든 검)
    bot.chat("/give host diamond_sword 1");
    assert!(wait_chat(&mut bot, r#"commands.give.success","with":[{"color":"white","extra":[{"text":"Diamond Sword"}"#), "{:?}", bot.chat);
    bot.chat("/enchant host sharpness 1");
    assert!(wait_chat(&mut bot, "commands.enchant.success"), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ai", 1));

    // ae.java: xp — 바꾸기 전 레벨
    bot.chat("/xp 5L");
    assert!(wait_chat(&mut bot, r#"commands.xp.success.levels","with":["5","host"]"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "qr", 0));
    bot.chat("/xp 5L");
    assert!(wait_chat(&mut bot, r#"commands.xp.success.levels","with":["5","host"]"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "qr", 5));

    // ai.java: gamerule — boolean 은 1/0, 숫자는 그 수
    bot.chat("/gamerule mobGriefing");
    assert!(wait_chat(&mut bot, r#"{"extra":[" = ","true"],"text":"mobGriefing"}"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "qr", 1));
    bot.chat("/gamerule randomTickSpeed");
    assert!(wait_chat(&mut bot, r#"{"extra":[" = ","3"],"text":"randomTickSpeed"}"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "qr", 3));

    // br.java: time query — 하루 주기를 멈춰 두고 1000
    bot.chat("/gamerule doDaylightCycle false");
    assert!(wait_chat(&mut bot, "commands.gamerule.success"), "{:?}", bot.chat);
    bot.chat("/time set 1000");
    assert!(wait_chat(&mut bot, r#"commands.time.set","with":["1000"]"#), "{:?}", bot.chat);
    bot.chat("/time query daytime");
    assert!(wait_chat(&mut bot, r#"commands.time.query","with":["1000"]"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "qr", 1000));

    // bx.java: worldborder get = floor(width + 0.5)
    bot.chat("/worldborder set 100");
    assert!(wait_chat(&mut bot, r#"commands.worldborder.set.success","with":["100.0""#), "{:?}", bot.chat);
    bot.chat("/worldborder get");
    assert!(wait_chat(&mut bot, r#"commands.worldborder.get.success","with":["100"]"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "qr", 100));

    // ao.java: list — 접속 인원
    bot.chat("/list");
    assert!(wait_chat(&mut bot, r#"{"translate":"commands.players.list","with":["1","#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "qr", 1));

    // bc.java: scoreboard players list (점수 개수)·teams list (팀 수)
    bot.chat("/scoreboard players list host");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.players.list.player.count","with":["5","host"]"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "qr", 5));
    bot.chat("/scoreboard teams add red");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teams.add.success","with":["red"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard teams list");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teams.list.count","with":["1"]"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "qr", 1));

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stats_entities_and_success() {
    let dir = tmp("stats3ae");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    setup(&mut bot);

    // 정품 j.a: 선택자 자리가 없는 명령도 AffectedEntities = 1, SuccessCount = 1
    bot.chat("/say hello");
    bot.pump(0.3);
    assert!(score_is(&mut bot, "ae", 1));
    assert!(score_is(&mut bot, "sc", 1));

    // 실패한 명령은 SuccessCount 0 (AE 는 본체 전에 1)
    bot.chat("/setblock 0 4 0 no_such_block");
    assert!(wait_chat(&mut bot, "commands.give.block.notFound"), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "sc", 0));
    assert!(score_is(&mut bot, "ae", 1));

    // bj.java: spreadplayers — 대상 수
    bot.chat("/summon Zombie 3 4 3");
    bot.pump(0.3);
    bot.chat("/spreadplayers 0 0 1 4 false @e[type=Zombie]");
    assert!(wait_chat(&mut bot, r#"commands.spreadplayers.success.players","with":["1""#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ae", 1));

    // bc.java: teams join/empty — 옮긴 인원 수
    bot.chat("/scoreboard teams add red");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teams.add.success","with":["red"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard teams join red host");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teams.join.success","with":["1","red""#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ae", 1));
    bot.chat("/scoreboard teams empty red");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teams.empty.success","with":["1","red"]"#), "{:?}", bot.chat);
    assert!(score_is(&mut bot, "ae", 1));

    // bc.b: `*` 와일드카드 — 성공한 재실행 수 (점수가 있는 이름 둘)
    bot.chat("/scoreboard objectives add wild dummy");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.objectives.add.success","with":["wild"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard players set host wild 1");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.players.set.success","with":["wild","host","1"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard players set other wild 1");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.players.set.success","with":["wild","other","1"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard players set * wild 2");
    bot.pump(0.4);
    assert!(score_is(&mut bot, "ae", 2));

    // 정품 j.a: 없는 명령은 AFFECTED_ENTITIES 를 안 적는다.
    // host 자신의 명령은 무엇이든 AE 를 덮으므로, 값 만들기는 커맨드 블록(통계 없음),
    // 읽기는 두 번째 플레이어(통계 없음)가 한다.
    let mut watcher = Bot::join(h.port, "watcher");
    assert!(watcher.until(10.0, |b| b.chunks.len() >= 81));
    bot.chat("/op watcher");
    assert!(wait_chat(&mut bot, r#"{"translate":"commands.op.success","with":["watcher"]}"#), "{:?}", bot.chat);
    bot.chat("/setblock 7 4 7 command_block");
    assert!(wait_chat(&mut bot, "commands.setblock.success"), "{:?}", bot.chat);
    bot.chat("/blockdata 7 4 7 {Command:\"scoreboard players set host ae 7\"}");
    assert!(wait_chat(&mut bot, "commands.blockdata.success"), "{:?}", bot.chat);
    bot.chat("/setblock 7 5 7 redstone_block");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.players.set.success","with":["ae","host","7"]"#), "{:?}", bot.chat);
    bot.chat("/nosuchcommand");
    assert!(wait_chat(&mut bot, "commands.generic.notFound"), "{:?}", bot.chat);
    watcher.chat("/scoreboard players test host ae 7 7");
    assert!(wait_chat(&mut watcher, r#"commands.scoreboard.players.test.success","with":["7","7","7"]"#), "{:?}", watcher.chat);
    drop(watcher);

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stats_command_block_and_execute_owner() {
    let dir = tmp("stats3blk");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    bot.chat("/scoreboard objectives add ab dummy");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.objectives.add.success","with":["ab"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard objectives add qr dummy");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.objectives.add.success","with":["qr"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard players set host ab 0");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.players.set.success","with":["ab","host","0"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard players set host qr 0");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.players.set.success","with":["qr","host","0"]"#), "{:?}", bot.chat);

    // 커맨드 블록에 AB·QR 을 걸고 redstone 으로 실행
    bot.chat("/setblock 3 4 3 command_block");
    assert!(wait_chat(&mut bot, "commands.setblock.success"), "{:?}", bot.chat);
    bot.chat("/blockdata 3 4 3 {Command:\"testforblock 3 4 3 command_block\"}");
    assert!(wait_chat(&mut bot, "commands.blockdata.success"), "{:?}", bot.chat);
    bot.chat("/stats block 3 4 3 set AffectedBlocks @p ab");
    assert!(wait_chat(&mut bot, r#"commands.stats.success","with":["AffectedBlocks","ab","@p"]"#), "{:?}", bot.chat);
    bot.chat("/stats block 3 4 3 set QueryResult @p qr");
    assert!(wait_chat(&mut bot, r#"commands.stats.success","with":["QueryResult","qr","@p"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard objectives add ae dummy");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.objectives.add.success","with":["ae"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard players set host ae 0");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.players.set.success","with":["ae","host","0"]"#), "{:?}", bot.chat);
    bot.chat("/stats block 3 4 3 set AffectedEntities @p ae");
    assert!(wait_chat(&mut bot, r#"commands.stats.success","with":["AffectedEntities","ae","@p"]"#), "{:?}", bot.chat);
    // CommandStats 가 타일 NBT 에 남는다
    // (정품 bp 는 데이터 값 자리를 건너뛰지 못해 -1 을 넣는다 — 채팅 100자 제한 때문에 둘로 나눔)
    bot.chat("/testforblock 3 4 3 command_block -1 {CommandStats:{AffectedBlocksName:\"@p\"}}");
    assert!(wait_chat(&mut bot, r#"commands.testforblock.success","with":["3","4","3"]"#), "{:?}", bot.chat);
    bot.chat.clear();
    bot.chat("/testforblock 3 4 3 command_block -1 {CommandStats:{QueryResultObjective:\"qr\"}}");
    assert!(wait_chat(&mut bot, r#"commands.testforblock.success","with":["3","4","3"]"#), "{:?}", bot.chat);
    bot.chat("/setblock 3 5 3 redstone_block");
    bot.pump(0.8);
    // testforblock 성공 → AffectedBlocks 1. QueryResult 는 이 명령이 안 내므로 0 그대로.
    // AffectedEntities 는 정품 CommandHandler 가 선택자 없이 1 로 적는다.
    assert!(score_is(&mut bot, "ab", 1));
    assert!(score_is(&mut bot, "qr", 0));
    assert!(score_is(&mut bot, "ae", 1));

    // 블록이 낸 QueryResult: 명령을 /time query 로 바꾸고 다시 실행
    bot.chat("/setblock 3 5 3 air");
    bot.pump(0.3);
    bot.chat("/gamerule doDaylightCycle false");
    assert!(wait_chat(&mut bot, "commands.gamerule.success"), "{:?}", bot.chat);
    bot.chat("/time set 500");
    assert!(wait_chat(&mut bot, r#"commands.time.set","with":["500"]"#), "{:?}", bot.chat);
    bot.chat("/blockdata 3 4 3 {Command:\"time query daytime\"}");
    assert!(wait_chat(&mut bot, "commands.blockdata.success"), "{:?}", bot.chat);
    bot.chat("/setblock 3 5 3 redstone_block");
    bot.pump(0.8);
    assert!(score_is(&mut bot, "qr", 500));

    // 몹 소유자: /execute 가 감싼 sender 는 a(n.a,int) 를 대상 엔티티로 넘긴다 (ad.java)
    bot.chat("/summon Zombie 6 4 6 {CustomName:\"statmob\"}");
    bot.pump(0.3);
    bot.chat("/stats entity @e[type=Zombie,name=statmob] set AffectedBlocks @p ab");
    assert!(wait_chat(&mut bot, r#"commands.stats.success","with":["AffectedBlocks","ab","@p"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard players set host ab 0");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.players.set.success","with":["ab","host","0"]"#), "{:?}", bot.chat);
    bot.chat("/execute @e[type=Zombie,name=statmob] ~ ~ ~ setblock 6 5 6 stone");
    assert!(wait_chat(&mut bot, "commands.setblock.success"), "{:?}", bot.chat);
    // 몹의 CommandStats 는 @p 를 몹 자리에서 푼다 → host
    assert!(score_is(&mut bot, "ab", 1));

    // 표지판도 /stats block 대상이다 (정품 aln: CommandStats 를 표지판 NBT 에 쓴다)
    bot.chat("/setblock 9 4 9 standing_sign");
    assert!(wait_chat(&mut bot, "commands.setblock.success"), "{:?}", bot.chat);
    bot.chat("/stats block 9 4 9 set SuccessCount @p sc");
    assert!(wait_chat(&mut bot, r#"commands.stats.success","with":["SuccessCount","sc","@p"]"#), "{:?}", bot.chat);
    bot.chat("/testforblock 9 4 9 standing_sign -1 {CommandStats:{SuccessCountObjective:\"sc\"}}");
    assert!(wait_chat(&mut bot, r#"commands.testforblock.success","with":["9","4","9"]"#), "{:?}", bot.chat);

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
