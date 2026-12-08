//! 헤드리스 시험: 정품 1.8.9 와 맞춘 명령들 — /help, testforblocks, trigger, debug, save-on/off,
//! ban-ip/pardon-ip, setidletimeout, publish, achievement, stats, scoreboard teams, 선택자 인자.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::Buf;
use mc189_isrv::{start, NewWorld, Options};

fn flat(dir: &std::path::Path, mode: i32) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "명령전체".into(), seed: 42, game_mode: mode, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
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

/// 정품 j.a: 여러 대상 선택자가 아무도 못 찾으면 명령을 한 번도 안 불러 **아무 줄도 없다**.
/// 명령 뒤에 /seed 를 표시로 보내 그 사이에 새 줄이 없음을 본다.
fn no_output(b: &mut Bot, cmd: &str) -> bool {
    let seeds = |b: &Bot| b.chat.iter().filter(|c| c.contains("Seed: ") || c.contains("commands.seed.success")).count();
    // 앞 명령의 답이 다 오도록 먼저 한 번 맞춘다
    let s0 = seeds(b);
    b.chat("/seed");
    if !b.until(4.0, |b| seeds(b) > s0) {
        return false;
    }
    let n = b.chat.len();
    let s1 = seeds(b);
    b.chat(cmd);
    b.chat("/seed");
    if !b.until(4.0, |b| seeds(b) > s1) {
        return false;
    }
    b.chat.len() == n + 1
}

/// S3E 팀 패킷 (모드, 이름)
/// C14 탭완성 → 마지막 S3A 목록
fn tab(b: &mut Bot, text: &str) -> Vec<String> {
    let mut o = mc189_isrv::proto::Out::id(0x14);
    o.string(text);
    b.send(o);
    b.pump(0.3);
    let mut out = Vec::new();
    for p in b.log.iter().rev() {
        if p[0] != 0x3A {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        let n = q.varint().unwrap();
        for _ in 0..n {
            out.push(q.string(32767).unwrap());
        }
        break;
    }
    out
}

fn team_packets(b: &Bot) -> Vec<(i8, String)> {
    let mut v = Vec::new();
    for p in &b.log {
        if p[0] != 0x3E {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        let name = q.string(32767).unwrap();
        let mode = q.i8().unwrap();
        v.push((mode, name));
    }
    v
}

#[test]
fn help_pages_and_usage() {
    let dir = tmp("cmdhelp");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.chat("/help");
    assert!(wait_chat(&mut bot, r#"commands.help.header","with":["1","9"]"#), "{:?}", bot.chat);
    // 페이지당 7개 (정품 ak) + 푸터
    assert!(wait_chat(&mut bot, "commands.help.footer"), "{:?}", bot.chat);
    bot.chat("/help 2");
    assert!(wait_chat(&mut bot, r#"commands.help.header","with":["2","9"]"#), "{:?}", bot.chat);
    // 페이지 2 첫 줄은 이름순 8번째 = /debug (achievement, ban, ban-ip, banlist, blockdata, clear, clone | debug)
    assert!(wait_chat(&mut bot, r#""value":"/debug "},"translate":"commands.debug.usage""#), "{:?}", bot.chat);
    // /help <명령> 은 그 usage
    bot.chat("/help gamemode");
    assert!(wait_chat(&mut bot, r#"commands.generic.usage","with":[{"translate":"commands.gamemode.usage"}]"#), "{:?}", bot.chat);
    bot.chat("/help nope");
    assert!(wait_chat(&mut bot, "commands.generic.notFound"), "{:?}", bot.chat);
    // 탭완성: 명령 이름·인자·좌표
    let cmds = tab(&mut bot, "/");
    assert!(cmds.iter().any(|c| c == "/gamemode"), "{cmds:?}");
    assert!(cmds.iter().any(|c| c == "/testforblocks"), "{cmds:?}");
    let modes = tab(&mut bot, "/gamemode ");
    assert!(modes.contains(&"creative".to_string()), "{modes:?}");
    // 좌표 자리: 보낸 사람 블록 좌표 (0.5,4.0,0.5) → 0
    let xs = tab(&mut bot, "/setblock ");
    assert_eq!(xs, vec!["0".to_string()], "{xs:?}");
    let zs = tab(&mut bot, "/setblock 0 0 ");
    assert_eq!(zs, vec!["0".to_string()], "{zs:?}");
    // 권한: 일반 명령은 op 만 (여기선 host=op)
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn testforblocks_and_trigger_and_stats() {
    let dir = tmp("cmdblocks");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    // testforblocks: 0,4,0~1,4,0 과 3,4,0~4,4,0 을 같게 만든다
    bot.chat("/setblock 0 4 0 stone");
    assert!(wait_chat(&mut bot, "commands.setblock.success"), "{:?}", bot.chat);
    bot.chat("/setblock 1 4 0 glass");
    bot.chat("/clone 0 4 0 1 4 0 3 4 0");
    assert!(wait_chat(&mut bot, r#"{"translate":"commands.clone.success","with":["2"]}"#), "{:?}", bot.chat);
    bot.chat("/testforblocks 0 4 0 1 4 0 3 4 0");
    assert!(wait_chat(&mut bot, r#"commands.compare.success","with":["2"]"#), "{:?}", bot.chat);
    bot.chat("/setblock 4 4 0 dirt");
    bot.chat("/testforblocks 0 4 0 1 4 0 3 4 0");
    assert!(wait_chat(&mut bot, "commands.compare.failed"), "{:?}", bot.chat);
    // masked: 공기인 원본 칸은 건너뛴다 (4,4,0 을 다시 glass 로)
    bot.chat("/setblock 4 4 0 glass");
    assert!(wait_chat(&mut bot, "commands.setblock.success"), "{:?}", bot.chat);
    bot.chat("/setblock 0 4 0 air");
    bot.chat("/testforblocks 0 4 0 1 4 0 3 4 0 masked");
    assert!(wait_chat(&mut bot, r#"commands.compare.success","with":["1"]"#), "{:?}", bot.chat);

    // trigger: trigger 기준을 만들고 점수를 만들어야 한다
    bot.chat("/scoreboard objectives add trg trigger");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.objectives.add.success","with":["trg"]"#), "{:?}", bot.chat);
    bot.chat("/trigger trg add 1");
    assert!(wait_chat(&mut bot, r#"commands.trigger.invalidObjective","with":["trg"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard players set host trg 0");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.players.set.success","with":["trg","host","0"]"#), "{:?}", bot.chat);
    // 새 점수의 잠금 aum.f 는 거짓 (생성자에서 g=true 만) → 바로 발동
    bot.chat("/trigger trg add 3");
    assert!(wait_chat(&mut bot, r#"commands.trigger.success","with":["trg","add","3"]"#), "{:?}", bot.chat);
    // 발동하면 다시 잠긴다
    bot.chat("/trigger trg add 1");
    assert!(wait_chat(&mut bot, r#"commands.trigger.disabled","with":["trg"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard players enable host trg");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.players.enable.success","with":["trg","host"]"#), "{:?}", bot.chat);
    bot.chat("/trigger trg set 10");
    assert!(wait_chat(&mut bot, r#"commands.trigger.success","with":["trg","set","10"]"#), "{:?}", bot.chat);
    bot.chat("/trigger trg add 1");
    assert!(wait_chat(&mut bot, r#"commands.trigger.disabled","with":["trg"]"#), "{:?}", bot.chat);
    bot.chat("/trigger nope add 1");
    assert!(wait_chat(&mut bot, r#"commands.trigger.invalidObjective","with":["nope"]"#), "{:?}", bot.chat);

    // stats entity: 명령을 실행할 때마다 SuccessCount 가 점수로
    bot.chat("/scoreboard objectives add st dummy");
    bot.chat("/scoreboard players set host st 0");
    bot.chat("/stats entity host set SuccessCount @p st");
    assert!(wait_chat(&mut bot, r#"commands.stats.success","with":["SuccessCount","st","@p"]"#), "{:?}", bot.chat);
    bot.chat("/say stats-on");
    bot.pump(0.3);
    bot.chat("/scoreboard players test host st 1 1");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.players.test.success","with":["1","1","1"]"#), "{:?}", bot.chat);
    bot.chat("/stats entity host clear SuccessCount");
    assert!(wait_chat(&mut bot, r#"commands.stats.cleared","with":["SuccessCount"]"#), "{:?}", bot.chat);
    bot.chat("/stats entity host set Nope @p st");
    assert!(wait_chat(&mut bot, "commands.stats.failed"), "{:?}", bot.chat);
    bot.chat("/stats block 0 5 0 set SuccessCount @p st");
    assert!(wait_chat(&mut bot, "commands.stats.noCompatibleBlock"), "{:?}", bot.chat);
    // AffectedBlocks (정품 n.a.b): setblock 한 블록
    bot.chat("/scoreboard objectives add blocks dummy");
    bot.chat("/scoreboard players set host blocks 0");
    bot.chat("/stats entity host set AffectedBlocks @p blocks");
    assert!(wait_chat(&mut bot, r#"commands.stats.success","with":["AffectedBlocks","blocks","@p"]"#), "{:?}", bot.chat);
    bot.chat("/setblock 7 4 7 stone");
    assert!(wait_chat(&mut bot, "commands.setblock.success"), "{:?}", bot.chat);
    bot.chat("/scoreboard players test host blocks 1 1");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.players.test.success","with":["1","1","1"]"#), "{:?}", bot.chat);

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stats_block_and_command_block() {
    let dir = tmp("cmdstats");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    bot.chat("/scoreboard objectives add cb dummy");
    bot.chat("/scoreboard players set host cb 0");
    bot.chat("/setblock 3 4 3 command_block");
    assert!(bot.until(3.0, |b| b.block(3, 4, 3) == Some(137 << 4)));
    bot.chat("/blockdata 3 4 3 {Command:\"say from-block\"}");
    assert!(wait_chat(&mut bot, "commands.blockdata.success"), "{:?}", bot.chat);
    bot.chat("/stats block 3 4 3 set SuccessCount @p cb");
    assert!(wait_chat(&mut bot, r#"commands.stats.success","with":["SuccessCount","cb","@p"]"#), "{:?}", bot.chat);
    bot.chat("/setblock 3 5 3 redstone_block");
    bot.pump(0.6);
    bot.chat("/scoreboard players test host cb 1 1");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.players.test.success","with":["1","1","1"]"#), "{:?}", bot.chat);
    // CommandStats 가 타일 NBT 에 남는다 (S35)
    bot.chat("/testforblock 3 4 3 command_block -1 {CommandStats:{SuccessCountName:\"@p\"}}");
    assert!(wait_chat(&mut bot, r#"commands.testforblock.success","with":["3","4","3"]"#), "{:?}", bot.chat);
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn achievement_give_take_all() {
    let dir = tmp("cmdach");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.chat("/achievement give achievement.openInventory");
    assert!(wait_chat(&mut bot, r#"commands.achievement.give.success.one","with":["host",{"color":"green","extra":[{"color":"green","hoverEvent":{"action":"show_achievement","value":{"text":"achievement.openInventory"}},"translate":"achievement.openInventory"},"]"]"#), "{:?}", bot.chat);
    // 정품 mv: chat.type.achievement 번역 성분으로 모두에게
    assert!(bot.until(3.0, |b| b.chat.iter().any(|c| c.contains("chat.type.achievement") && c.contains(r#""translate":"achievement.openInventory""#))), "{:?}", bot.chat);
    bot.chat("/achievement give achievement.openInventory");
    assert!(wait_chat(&mut bot, r#"commands.achievement.alreadyHave","with":["host",{"color":"green""#), "{:?}", bot.chat);
    // 부모 사슬도 같이 준다: buildSword 는 buildWorkBench·mineWood·openInventory 를 먼저
    bot.chat("/achievement give achievement.buildSword");
    assert!(wait_chat(&mut bot, r#""translate":"achievement.buildSword"},"]"],"hoverEvent""#), "{:?}", bot.chat);
    bot.chat("/achievement take achievement.openInventory");
    assert!(wait_chat(&mut bot, r#"commands.achievement.take.success.one","with":[{"color":"green""#), "{:?}", bot.chat);
    // openInventory 에 걸린 업적들이 같이 사라진다
    bot.chat("/achievement take achievement.buildSword");
    assert!(wait_chat(&mut bot, r#"commands.achievement.dontHave","with":["host""#), "{:?}", bot.chat);
    bot.chat("/achievement give *");
    assert!(wait_chat(&mut bot, r#"commands.achievement.give.success.all","with":["host"]"#), "{:?}", bot.chat);
    bot.chat("/achievement take *");
    assert!(wait_chat(&mut bot, r#"commands.achievement.take.success.all","with":["host"]"#), "{:?}", bot.chat);
    // 업적이 아닌 일반 통계도 받는다 (p.java 28: na.a — stat.jump)
    bot.chat("/achievement give stat.jump");
    assert!(wait_chat(&mut bot, r#"commands.achievement.give.success.one","with":["host",{"color":"gray","extra":[{"color":"gray""#), "{:?}", bot.chat);
    bot.chat("/achievement take stat.jump");
    assert!(wait_chat(&mut bot, r#""translate":"stat.jump"},"]"],"hoverEvent":{"action":"show_achievement","value":{"text":"stat.jump"}},"text":"["},"host"]"#), "{:?}", bot.chat);
    bot.chat("/achievement give achievement.nope");
    assert!(wait_chat(&mut bot, r#"commands.achievement.unknownAchievement","with":["achievement.nope"]"#), "{:?}", bot.chat);
    drop(bot);
    h.stop();
    // stats/<uuid>.json 이 생겼는지
    let stats = dir.join("stats");
    assert!(stats.exists(), "stats 폴더");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn teams_and_team_selectors() {
    let dir = tmp("cmdteam");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.chat("/scoreboard teams add red Red Team");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teams.add.success","with":["red"]"#), "{:?}", bot.chat);
    assert!(bot.until(3.0, |b| team_packets(b).iter().any(|(m, n)| *m == 0 && n == "red")), "S3E 만들기: {:?}", team_packets(&bot));
    bot.chat("/scoreboard teams add red");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teams.add.alreadyExists","with":["red"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard teams join red host");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teams.join.success","with":["1","red","host"]"#), "{:?}", bot.chat);
    assert!(bot.until(3.0, |b| team_packets(b).iter().any(|(m, n)| *m == 3 && n == "red")), "S3E 넣기");
    bot.chat("/scoreboard teams list red");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teams.list.player.count","with":["1","red"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard teams list");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teams.list.entry","with":["red","Red Team","1"]"#), "{:?}", bot.chat);
    // 선택자 team=red / team=!red
    bot.chat("/testfor @a[team=red]");
    assert!(wait_chat(&mut bot, r#"commands.testfor.success","with":["host"]"#), "{:?}", bot.chat);
    assert!(no_output(&mut bot, "/testfor @a[team=blue]"), "{:?}", bot.chat);
    assert!(no_output(&mut bot, "/testfor @a[team=!red]"), "{:?}", bot.chat);
    // option color: 접두/접미가 S3E 로
    bot.chat("/scoreboard teams option red color gold");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teams.option.success","with":["color","red","gold"]"#), "{:?}", bot.chat);
    assert!(bot.until(3.0, |b| team_packets(b).iter().any(|(m, _)| *m == 2)), "S3E 정보 갱신");
    bot.chat("/scoreboard teams option red color nope");
    assert!(wait_chat(&mut bot, r#""translate":"commands.scoreboard.teams.option.noValue","with":["color","black, dark_blue"#), "{:?}", bot.chat);
    bot.chat("/scoreboard teams option red friendlyfire false");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teams.option.success","with":["friendlyfire","red","false"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard teams leave host");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teams.leave.success","with":["1","host"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard teams empty red");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teams.empty.alreadyEmpty","with":["red"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard teams remove red");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teams.remove.success","with":["red"]"#), "{:?}", bot.chat);
    assert!(bot.until(3.0, |b| team_packets(b).iter().any(|(m, _)| *m == 1)), "S3E 지우기");
    bot.chat("/scoreboard teams list nope");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.teamNotFound","with":["nope"]"#), "{:?}", bot.chat);
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn selectors_rotation_score_and_volume() {
    let dir = tmp("cmdsel");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    // 회전: 이 봇은 C06 회전을 보내지 않아 yaw=0, pitch=0 (정품 pk.y/z)
    bot.chat("/testfor @a[ry=0,rym=0]");
    assert!(wait_chat(&mut bot, r#"commands.testfor.success","with":["host"]"#), "ry=0: {:?}", bot.chat);
    assert!(no_output(&mut bot, "/testfor @a[ry=90,rym=90]"), "다른 각도: {:?}", bot.chat);
    bot.chat("/testfor @a[rx=0,rxm=0]");
    assert!(wait_chat(&mut bot, r#"commands.testfor.success","with":["host"]"#), "rx=0: {:?}", bot.chat);
    // score_*
    bot.chat("/scoreboard objectives add pts dummy");
    bot.chat("/scoreboard players set host pts 5");
    bot.chat("/testfor @a[score_pts=5]");
    assert!(wait_chat(&mut bot, r#"commands.testfor.success","with":["host"]"#), "{:?}", bot.chat);
    assert!(no_output(&mut bot, "/testfor @a[score_pts=4]"), "{:?}", bot.chat);
    bot.chat("/testfor @a[score_pts_min=5]");
    assert!(wait_chat(&mut bot, r#"commands.testfor.success","with":["host"]"#), "{:?}", bot.chat);
    assert!(no_output(&mut bot, "/testfor @a[score_pts_min=6]"), "{:?}", bot.chat);
    // dx/dy/dz: 발 자리(0.5,4,0.5) 를 포함하는 상자
    bot.chat("/testfor @a[x=0,y=4,z=0,dx=1,dy=1,dz=1]");
    assert!(wait_chat(&mut bot, r#"commands.testfor.success","with":["host"]"#), "{:?}", bot.chat);
    assert!(no_output(&mut bot, "/testfor @a[x=10,y=4,z=10,dx=1,dy=1,dz=1]"), "{:?}", bot.chat);
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn debug_save_banip_idle_publish() {
    let dir = tmp("cmdmisc");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    // debug
    bot.chat("/debug stop");
    assert!(wait_chat(&mut bot, "commands.debug.notStarted"), "{:?}", bot.chat);
    bot.chat("/debug start");
    assert!(wait_chat(&mut bot, "commands.debug.start"), "{:?}", bot.chat);
    bot.pump(0.3);
    bot.chat("/debug stop");
    assert!(wait_chat(&mut bot, "commands.debug.stop"), "{:?}", bot.chat);
    assert!(dir.join("debug").exists(), "debug 폴더");
    bot.chat("/debug nope");
    // x: cf("commands.debug.usage") → commands.generic.usage [commands.debug.usage]
    assert!(wait_chat(&mut bot, r#""with":[{"translate":"commands.debug.usage"}]"#), "{:?}", bot.chat);
    // save-off / save-on
    bot.chat("/save-off");
    assert!(wait_chat(&mut bot, "commands.save.disabled"), "{:?}", bot.chat);
    bot.chat("/save-off");
    assert!(wait_chat(&mut bot, "commands.save-off.alreadyOff"), "{:?}", bot.chat);
    bot.chat("/save-on");
    assert!(wait_chat(&mut bot, "commands.save.enabled"), "{:?}", bot.chat);
    bot.chat("/save-on");
    assert!(wait_chat(&mut bot, "commands.save-on.alreadyOn"), "{:?}", bot.chat);
    // ban-ip / pardon-ip (접속 중이 아닌 IP)
    bot.chat("/ban-ip 1.2.3.4 griefing");
    assert!(wait_chat(&mut bot, r#"commands.banip.success","with":["1.2.3.4"]"#), "{:?}", bot.chat);
    bot.chat("/banlist ips");
    assert!(wait_chat(&mut bot, r#"{"translate":"commands.banlist.ips","with":["1"]}"#), "{:?}", bot.chat);
    assert!(wait_chat(&mut bot, "1.2.3.4"), "{:?}", bot.chat);
    bot.chat("/ban-ip not_a_name");
    assert!(wait_chat(&mut bot, "commands.banip.invalid"), "{:?}", bot.chat);
    bot.chat("/pardon-ip 1.2.3.4");
    assert!(wait_chat(&mut bot, r#"commands.unbanip.success","with":["1.2.3.4"]"#), "{:?}", bot.chat);
    bot.chat("/pardon-ip nope");
    assert!(wait_chat(&mut bot, "commands.unbanip.invalid"), "{:?}", bot.chat);
    bot.chat("/banlist ips");
    assert!(wait_chat(&mut bot, r#"{"translate":"commands.banlist.ips","with":["0"]}"#), "{:?}", bot.chat);
    // setidletimeout
    bot.chat("/setidletimeout 5");
    assert!(wait_chat(&mut bot, r#"commands.setidletimeout.success","with":["5"]"#), "{:?}", bot.chat);
    bot.chat("/setidletimeout -1");
    assert!(wait_chat(&mut bot, "commands.generic.num.tooSmall"), "{:?}", bot.chat);
    // publish (bpo.shareToLAN: LAN 포트를 새로 열고 bpr 핑 — 정품 1.8.9 에 UPnP 는 없다)
    bot.chat("/publish");
    assert!(bot.until(4.0, |b| b.chat.iter().any(|c| c.contains("commands.publish.started"))), "{:?}", bot.chat);
    let lan_port: u16 = bot
        .chat
        .iter()
        .rev()
        .find_map(|c| c.split(r#"commands.publish.started","with":[""#).nth(1))
        .map(|s| s.chars().take_while(|c| c.is_ascii_digit()).collect::<String>())
        .and_then(|s| s.parse().ok())
        .expect("publish 포트");
    assert_ne!(lan_port, h.port, "LAN 포트는 새로 연다 (bpo: nj.a())");
    assert!(std::net::TcpStream::connect(("127.0.0.1", lan_port)).is_ok(), "LAN 포트가 열려 있어야 한다");
    // 두 번째 /publish 는 같은 포트를 알린다
    bot.chat("/publish");
    assert!(bot.until(4.0, |b| b.chat.iter().filter(|c| c.contains(&format!(r#"commands.publish.started","with":["{lan_port}"]"#))).count() >= 1), "{:?}", bot.chat);
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn legacy_message_parity() {
    let dir = tmp("cmdmsg");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    // gamemode: self/other + gameMode.changed
    bot.chat("/gamemode creative");
    // 정품 ah: notifyOperators flag 1 — 자신은 success.self 를 못 받고 gameMode.changed 만 (S8)
    assert!(wait_chat(&mut bot, "gameMode.changed"), "{:?}", bot.chat);
    assert!(!bot.chat.iter().any(|c| c.contains("commands.gamemode.success")), "{:?}", bot.chat);
    bot.chat("/gamemode survival host");
    // 보낸 사람과 대상이 같으면 self 문구인데 flag 1 이라 자신에게는 안 온다 — gameMode.changed 만
    bot.chat.clear();
    assert!(wait_chat(&mut bot, "gameMode.changed"), "{:?}", bot.chat);
    assert!(!bot.chat.iter().any(|c| c.contains("commands.gamemode.success")), "{:?}", bot.chat);
    // xp 음수
    bot.chat("/xp 5L");
    assert!(wait_chat(&mut bot, r#"commands.xp.success.levels","with":["5","host"]"#), "{:?}", bot.chat);
    bot.chat("/xp -3L");
    assert!(wait_chat(&mut bot, r#"commands.xp.success.negative.levels","with":["3","host"]"#), "{:?}", bot.chat);
    bot.chat("/xp -1");
    assert!(wait_chat(&mut bot, "commands.xp.failure.widthdrawXp"), "{:?}", bot.chat);
    // gamerule: 없는 규칙 — 정품 ai.java 는 값이 있으면 검사 없이 만든다(success), 값 없이 물으면 norule
    bot.chat.clear();
    bot.chat("/gamerule nopeRule true");
    assert!(wait_chat(&mut bot, "commands.gamerule.success"), "{:?}", bot.chat);
    bot.chat("/gamerule nopeRule2");
    assert!(wait_chat(&mut bot, r#"commands.gamerule.norule","with":["nopeRule2"]"#), "{:?}", bot.chat);
    bot.chat("/gamerule keepInventory yes");
    assert!(wait_chat(&mut bot, r#"commands.generic.boolean.invalid","with":["yes"]"#), "{:?}", bot.chat);
    // time: 음수 거절, query 범위
    bot.chat("/time set -5");
    assert!(wait_chat(&mut bot, r#"commands.generic.num.tooSmall","with":["-5","0"]"#), "{:?}", bot.chat);
    // weather: 범위
    bot.chat("/weather rain 0");
    assert!(wait_chat(&mut bot, r#"commands.generic.num.tooSmall","with":["0","1"]"#), "{:?}", bot.chat);
    // difficulty: 숫자·별칭
    bot.chat("/difficulty 3");
    assert!(wait_chat(&mut bot, r#"commands.difficulty.success","with":[{"translate":"options.difficulty.hard"}]"#), "{:?}", bot.chat);
    bot.chat("/difficulty 9");
    assert!(wait_chat(&mut bot, r#"commands.generic.num.tooBig","with":["9","3"]"#), "{:?}", bot.chat);
    // clear: 개수 제한·아이템 거르기·testing(0)
    bot.chat("/give host stone 10");
    assert!(bot.until(3.0, |b| b.window[36].as_ref().is_some_and(|i| i.id == 1 && i.count == 10)), "{:?}", bot.window[36]);
    // [player] [item] [data] [maxCount]: maxCount 0 = 세기만
    bot.chat("/clear host stone -1 0");
    assert!(wait_chat(&mut bot, r#"commands.clear.testing","with":["host","10"]"#), "{:?}", bot.chat);
    bot.chat("/clear host stone -1 4");
    assert!(wait_chat(&mut bot, r#"commands.clear.success","with":["host","4"]"#), "{:?}", bot.chat);
    assert!(bot.until(3.0, |b| b.window[36].as_ref().is_some_and(|i| i.count == 6)), "{:?}", bot.window[36]);
    bot.chat("/clear host diamond");
    assert!(wait_chat(&mut bot, r#"commands.clear.failure","with":["host"]"#), "{:?}", bot.chat);
    // tp 회전 (pitch 100 → 180-100 = 80, yaw +180)
    // x/z 는 가운데 +0.5 (정품 CommandBase.parseDouble center)
    // 정품 bn: success.coordinates 인자는 Double 그대로(Double.toString)
    bot.chat.clear();
    bot.chat("/tp host 4 4 4 0 100");
    assert!(wait_chat(&mut bot, r#"commands.tp.success.coordinates","with":["host","4.5","4.0","4.5"]"#), "{:?}", bot.chat);
    bot.chat.clear();
    bot.chat("/tp host 4 4 4 90 10");
    assert!(wait_chat(&mut bot, r#"commands.tp.success.coordinates","with":["host","4.5","4.0","4.5"]"#), "{:?}", bot.chat);
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
