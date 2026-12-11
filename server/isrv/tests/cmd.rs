//! 헤드리스 시험: 명령 레인 (스폰 에그·권한·건축·효과/아이템·선택자/실행·커맨드 블록·점수판).
//! 127.0.0.1:0 서버 + 직접 만든 프로토콜 봇. 메시지와 세계 변화를 실제로 확인한다.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::{Buf, Item, Out};
use mc189_isrv::{start, NewWorld, Options};
use std::time::{Duration, Instant};

fn flat(dir: &std::path::Path, mode: i32) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "명령".into(), seed: 42, game_mode: mode, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}

fn chat_has(b: &Bot, s: &str) -> bool {
    b.chat.iter().any(|c| c.contains(s))
}

fn spawn_types(b: &Bot) -> Vec<(i32, u8, f64, f64, f64)> {
    let mut v = Vec::new();
    for p in &b.log {
        if p[0] != 0x0F {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        let eid = q.varint().unwrap();
        let ty = q.u8().unwrap();
        let x = q.i32().unwrap() as f64 / 32.0;
        let y = q.i32().unwrap() as f64 / 32.0;
        let z = q.i32().unwrap() as f64 / 32.0;
        v.push((eid, ty, x, y, z));
    }
    v
}

/// S1A 엔티티 상태 (eid, status)
fn statuses(b: &Bot) -> Vec<(i32, i8)> {
    let mut v = Vec::new();
    for p in &b.log {
        if p[0] != 0x1A {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        v.push((q.i32().unwrap(), q.i8().unwrap()));
    }
    v
}

fn last_xp_level(b: &Bot) -> Option<i32> {
    b.log.iter().rev().find(|p| p[0] == 0x1F).map(|p| {
        let mut q = Buf::new(p);
        q.varint().unwrap();
        q.f32().unwrap();
        q.varint().unwrap()
    })
}

// ───────── 1. 스폰 에그 ─────────

#[test]
fn spawn_egg_spawns_pig_and_changes_spawner() {
    let dir = tmp("cmd-egg");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    // 크리에이티브: 개수가 줄지 않는다
    bot.chat("/give host spawn_egg 1 90");
    assert!(bot.until(3.0, |b| b.window[36].as_ref().is_some_and(|i| i.id == 383 && i.damage == 90)), "돼지 에그 {:?}", bot.window[36]);
    bot.place(1, 3, 1, 1, Some(Item::new(383, 1, 90)));
    assert!(bot.until(3.0, |b| spawn_types(b).iter().any(|(_, ty, _, _, _)| *ty == 90)), "돼지 S0F 90: {:?}", spawn_types(&bot));
    let pig = spawn_types(&bot).into_iter().find(|s| s.1 == 90).unwrap();
    assert!((pig.2 - 1.5).abs() < 0.01 && (pig.3 - 4.0).abs() < 0.01 && (pig.4 - 1.5).abs() < 0.01, "면 너머 가운데: {pig:?}");
    bot.pump(0.2);
    assert_eq!(bot.window[36].as_ref().map(|i| i.count), Some(1), "크리에이티브는 안 줄어듦");

    // 알 색이 없는 몹(거인 53 — pm.a 에 없음)은 aax 가 null: 조용히 아무 일도 안 함
    bot.chat("/clear host");
    bot.pump(0.2);
    bot.chat("/give host spawn_egg 1 53");
    assert!(bot.until(3.0, |b| b.window[36].as_ref().is_some_and(|i| i.damage == 53)));
    bot.place(1, 3, 1, 1, Some(Item::new(383, 1, 53)));
    bot.pump(0.5);
    assert!(!spawn_types(&bot).iter().any(|(_, ty, _, _, _)| *ty == 53), "없는 몹은 스폰 없음");

    // 몹 스포너에 쓰면 종류가 바뀐다
    bot.chat("/setblock 3 4 3 mob_spawner");
    assert!(bot.until(3.0, |b| b.block(3, 4, 3) == Some(52 << 4)), "스포너 놓기");
    bot.moveto(2.5, 4.0, 2.5, true);
    bot.pump(0.2);
    bot.chat("/clear host");
    bot.pump(0.2);
    bot.chat("/give host spawn_egg 1 95");
    assert!(bot.until(3.0, |b| b.window[36].as_ref().is_some_and(|i| i.damage == 95)));
    bot.place(3, 4, 3, 1, Some(Item::new(383, 1, 95)));
    bot.pump(0.5);
    bot.chat("/testforblock 3 4 3 mob_spawner 0 {EntityId:\"Wolf\"}");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.testforblock.success","with":["3","4","3"]"#)), "스포너 종류: {:?}", bot.chat);
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x35)), "S35 타일 갱신");

    // 서바이벌이면 1개 줄어든다
    bot.chat("/gamemode 0");
    bot.pump(0.2);
    bot.chat("/clear host");
    bot.pump(0.2);
    bot.chat("/give host spawn_egg 2 90");
    assert!(bot.until(3.0, |b| b.window[36].as_ref().is_some_and(|i| i.id == 383 && i.count == 2)));
    bot.place(1, 3, 1, 1, Some(Item::new(383, 2, 90)));
    assert!(bot.until(3.0, |b| b.window[36].as_ref().is_some_and(|i| i.count == 1)), "서바이벌 1개 소모 {:?}", bot.window[36]);
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 2. 건축 ─────────

#[test]
fn setblock_fill_clone() {
    let dir = tmp("cmd-build");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    bot.chat("/setblock 1 4 1 stone");
    assert!(bot.until(3.0, |b| b.block(1, 4, 1) == Some(1 << 4)), "setblock stone");
    assert!(chat_has(&bot, "commands.setblock.success"));
    bot.chat("/setblock 1 4 1 minecraft:glass");
    assert!(bot.until(3.0, |b| b.block(1, 4, 1) == Some(20 << 4)), "setblock minecraft:glass");
    bot.chat("/setblock 1 4 1 stone 0 keep");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.setblock.noChange")), "keep: {:?}", bot.chat);
    bot.chat("/setblock 1 4 1 air");
    assert!(bot.until(3.0, |b| b.block(1, 4, 1) == Some(0)), "setblock air");
    bot.chat("/setblock 1 4 1 not_a_block");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.give.block.notFound")), "없는 블록");

    // 상대 좌표
    bot.chat("/setblock ~ ~2 ~ stone");
    assert!(bot.until(3.0, |b| b.block(0, 6, 0) == Some(1 << 4)), "~ ~2 ~");

    // fill
    bot.chat("/fill 0 10 0 2 12 2 stone");
    assert!(bot.until(3.0, |b| chat_has(b, r#"{"translate":"commands.fill.success","with":["27"]}"#)), "fill 27: {:?}", bot.chat);
    assert!(bot.until(3.0, |b| b.block(2, 12, 2) == Some(1 << 4)));
    bot.chat("/fill 0 10 0 2 12 2 glass 0 hollow");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.fill.success")), "hollow");
    assert!(bot.until(3.0, |b| b.block(1, 11, 1) == Some(0) && b.block(0, 10, 0) == Some(20 << 4)), "hollow 안은 공기·겉은 유리");
    bot.chat("/fill 0 10 0 2 12 2 stone 0 outline");
    assert!(bot.until(3.0, |b| b.block(0, 10, 0) == Some(1 << 4) && b.block(1, 11, 1) == Some(0)), "outline 안은 그대로");
    bot.chat("/fill 0 20 0 32 52 32 stone");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.fill.tooManyBlocks")), "32768 제한: {:?}", bot.chat);
    // replace 거르개: 유리만 돌로
    bot.chat("/fill 0 10 0 2 12 2 glass 0 replace stone");
    assert!(bot.until(3.0, |b| b.block(0, 10, 0) == Some(20 << 4)), "replace stone→glass: {:?}", bot.chat);
    // destroy
    bot.chat("/fill 0 10 0 0 10 0 air 0 destroy");
    assert!(bot.until(3.0, |b| b.block(0, 10, 0) == Some(0)), "destroy air");

    // clone
    bot.chat("/fill 5 4 5 6 4 6 stone");
    bot.pump(0.3);
    bot.chat("/clone 5 4 5 6 4 6 8 4 8");
    assert!(bot.until(3.0, |b| chat_has(b, r#"{"translate":"commands.clone.success","with":["4"]}"#)), "clone: {:?}", bot.chat);
    assert!(bot.until(3.0, |b| b.block(8, 4, 8) == Some(1 << 4) && b.block(9, 4, 9) == Some(1 << 4)), "clone 결과");
    bot.chat("/clone 5 4 5 6 4 6 6 4 6");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.clone.noOverlap")), "겹침: {:?}", bot.chat);
    bot.chat("/clone 5 4 5 6 4 6 12 4 12 masked");
    assert!(bot.until(3.0, |b| chat_has(b, r#"{"translate":"commands.clone.success","with":["4"]}"#)), "masked");
    bot.chat("/clone 8 4 8 9 4 9 15 4 15 normal move");
    assert!(bot.until(3.0, |b| chat_has(b, r#"{"translate":"commands.clone.success","with":["4"]}"#)), "move");
    assert!(bot.until(3.0, |b| b.block(8, 4, 8) == Some(0)), "move 는 원본 지움");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 3. 효과·아이템 ─────────

#[test]
fn effect_enchant_give_summon_replaceitem() {
    let dir = tmp("cmd-item");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    // effect: S1D 재생 (10, 세기 1, 600틱)
    bot.chat("/effect host regeneration 30 1");
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| {
        let mut q = Buf::new(p);
        q.varint().unwrap() == 0x1D && {
            let _eid = q.varint().unwrap();
            q.i8().unwrap() == 10 && q.i8().unwrap() == 1 && q.varint().unwrap() == 600
        }
    })), "S1D: {:?}", bot.chat);
    assert!(bot.until(3.0, |b| chat_has(b, r#"{"translate":"commands.effect.success","with":[{"translate":"potion.regeneration"},"10","1","host","30"]}"#)), "효과 메시지: {:?}", bot.chat);
    bot.chat("/effect host clear");
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x1E)), "S1E");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.effect.success.removed.all","with":["host"]"#)), "효과 지우기: {:?}", bot.chat);
    // 정품 z: 이름이 없으면 숫자 오류를 그대로 (pe.b 가 null 이면 cb 재던짐)
    bot.chat("/effect host no_such_effect");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.generic.num.invalid","with":["no_such_effect"]"#)), "{:?}", bot.chat);
    bot.chat("/effect host 99");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.effect.notFound","with":["99"]"#)), "{:?}", bot.chat);

    // enchant: 손에 든 다이아 검에 날카로움 3
    bot.chat("/give host diamond_sword 1");
    assert!(bot.until(3.0, |b| b.window[36].as_ref().is_some_and(|i| i.id == 276)));
    bot.chat("/enchant host sharpness 3");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.enchant.success")), "enchant: {:?}", bot.chat);
    assert!(bot.until(3.0, |b| b.window[36].as_ref().and_then(|i| i.tag.clone()).is_some_and(|t| t.list("ench").iter().any(|e| e.compound().is_some_and(|c| c.int("id") == 16 && c.int("lvl") == 3)))), "ench 태그 {:?}", bot.window[36]);
    bot.chat("/enchant host efficiency 1");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.enchant.cantEnchant")), "칼에 효율: {:?}", bot.chat);

    // give NBT
    bot.chat("/give host diamond_sword 1 0 {display:{Name:\"Test Sword\"}}");
    assert!(bot.until(3.0, |b| b.window[37].as_ref().and_then(|i| i.tag.as_ref()).and_then(|t| t.compound("display")).is_some_and(|d| d.str("Name") == "Test Sword")), "give NBT {:?}", bot.window[37]);

    // summon NBT
    bot.chat("/summon Pig 5 4 5 {CustomName:\"Bob\",Health:5.0f,NoAI:1b}");
    assert!(bot.until(3.0, |b| spawn_types(b).iter().any(|(_, ty, x, _, z)| *ty == 90 && (x - 5.5).abs() < 0.01 && (z - 5.5).abs() < 0.01)), "summon: {:?}", spawn_types(&bot));
    assert!(chat_has(&bot, "commands.summon.success"));
    bot.chat("/testfor @e[type=Pig,x=5,y=4,z=5] {CustomName:\"Bob\",NoAI:1b}");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.testfor.success")), "summon NBT 확인: {:?}", bot.chat);

    // replaceitem entity / block
    bot.chat("/replaceitem entity host slot.hotbar.0 stone 2");
    assert!(bot.until(3.0, |b| b.window[36].as_ref().is_some_and(|i| i.id == 1 && i.count == 2)), "replaceitem entity {:?}", bot.window[36]);
    bot.chat("/setblock 3 4 3 chest");
    bot.pump(0.3);
    bot.chat("/replaceitem block 3 4 3 slot.container.0 apple 3");
    // 정품 ax: 성공 문구의 아이템은 zx.C() = "[표시 이름]"
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.replaceitem.success","with":["0","3",{"color":"white","extra":[{"text":"Apple"}"#)), "replaceitem block: {:?}", bot.chat);
    bot.chat("/testforblock 3 4 3 chest 0 {Items:[{Slot:0b,id:\"minecraft:apple\",Count:3b,Damage:0s}]}");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.testforblock.success","with":["3","4","3"]"#)), "상자 내용: {:?}", bot.chat);

    // xp 레벨
    bot.chat("/xp 7L");
    assert!(bot.until(3.0, |b| last_xp_level(b) == Some(7)), "xp L: {:?}", last_xp_level(&bot));

    // blockdata (커맨드 블록)
    bot.chat("/setblock 6 4 6 command_block");
    bot.pump(0.2);
    bot.chat("/blockdata 6 4 6 {Command:\"say hello\"}");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.blockdata.success")), "blockdata: {:?}", bot.chat);
    // entitydata
    bot.chat("/entitydata @e[type=Pig] {CustomName:\"Alice\"}");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.entitydata.success")), "entitydata: {:?}", bot.chat);
    bot.chat("/testfor @e[type=Pig] {CustomName:\"Alice\"}");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.testfor.success")), "entitydata 반영");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 4. 선택자·실행 계열 ─────────

#[test]
fn selectors_execute_tellraw_title_particle_sound_border() {
    let dir = tmp("cmd-run");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    let mut other = Bot::join(h.port, "other");
    assert!(other.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    other.moveto(10.5, 4.0, 0.5, true);
    bot.pump(0.3);
    other.pump(0.3);

    // @p 는 가까운 사람 (host)
    bot.chat("/execute @p ~ ~ ~ setblock ~ ~1 ~ stone");
    assert!(bot.until(3.0, |b| b.block(0, 5, 0) == Some(1 << 4)), "execute @p 상대 자리: {:?}", bot.chat);
    // 다른 사람 자리 기준
    bot.chat("/execute other ~ ~ ~ setblock ~ ~2 ~ glass");
    assert!(bot.until(3.0, |b| b.block(10, 6, 0) == Some(20 << 4)), "execute other: {:?}", bot.chat);
    // detect
    bot.chat("/execute @p ~ ~ ~ detect ~ ~1 ~ stone 0 setblock ~ ~3 ~ gold_block");
    assert!(bot.until(3.0, |b| b.block(0, 7, 0) == Some(41 << 4)), "detect 성공: {:?}", bot.chat);
    bot.chat("/execute @p ~ ~ ~ detect ~ ~1 ~ glass 0 setblock ~ ~4 ~ gold_block");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.execute.failed","with":["detect","host"]"#)), "detect 실패: {:?}", bot.chat);

    // testfor / testforblock
    bot.chat("/testfor host");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.testfor.success","with":["host"]"#)), "testfor 이름");
    // 정품 j.a: testfor 는 0번 자리가 isUsernameIndex (bq.b) 라 @a 는 대상마다 펼쳐 "Found" 가 사람 수만큼
    bot.chat("/testfor @a");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.testfor.success","with":["other"]"#)), "@a 펼치기: {:?}", bot.chat);
    let found = |b: &Bot| b.chat.iter().filter(|c| c.contains("commands.testfor.success")).count();
    let before = found(&bot);
    bot.chat("/testfor @r");
    assert!(bot.until(3.0, |b| found(b) == before + 1), "@r 한 명: {:?}", bot.chat);
    // @e: 두 플레이어 (몹 없음) → Found 두 줄 더
    bot.chat("/testfor @e");
    assert!(bot.until(3.0, |b| found(b) == before + 3), "@e 펼치기: {:?}", bot.chat);
    assert!(!chat_has(&bot, "commands.generic.entity"), "펼친 뒤 실패 줄 없음: {:?}", bot.chat);
    bot.chat("/testforblock 0 5 0 stone");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.testforblock.success","with":["0","5","0"]"#)), "testforblock");

    // tellraw / title
    bot.chat("/tellraw @p {\"text\":\"hello raw\"}");
    assert!(bot.until(3.0, |b| chat_has(b, "hello raw")), "tellraw: {:?}", bot.chat);
    bot.chat("/title @p title {\"text\":\"Big\"}");
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x45)), "S45 title");
    bot.chat("/title @p times 10 40 10");
    assert!(bot.until(3.0, |b| b.log.iter().filter(|p| p[0] == 0x45).count() >= 2), "S45 times");

    // particle / playsound
    bot.chat("/particle flame ~ ~1 ~ 0 0 0 0 3");
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x2A)), "S2A particle: {:?}", bot.chat);
    bot.chat("/particle nope ~ ~ ~ 0 0 0 0");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.particle.notFound")), "없는 입자");
    bot.chat("/playsound random.pop @p ~ ~ ~ 1 1");
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x29)), "S29 sound: {:?}", bot.chat);

    // worldborder (S44)
    bot.chat("/worldborder set 100");
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x44)), "S44: {:?}", bot.chat);
    bot.chat("/worldborder get");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.worldborder.get.success","with":["100"]"#)), "get: {:?}", bot.chat);
    bot.chat("/worldborder center 5 5");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.worldborder.center.success","with":["5.5","5.5"]"#)), "center: {:?}", bot.chat);
    bot.chat("/worldborder add 20 2");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.worldborder.setSlowly.grow.success","with":["120.0""#)), "add: {:?}", bot.chat);
    bot.chat("/worldborder damage amount 0.5");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.worldborder.damage.amount.success","with":["0.50""#)), "damage: {:?}", bot.chat);
    bot.chat("/worldborder warning distance 7");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.worldborder.warning.distance.success","with":["7""#)), "warning: {:?}", bot.chat);

    // spreadplayers (S08)
    let before = bot.log.iter().filter(|p| p[0] == 0x08).count();
    bot.chat("/spreadplayers 20 20 2 6 false @a");
    assert!(bot.until(5.0, |b| chat_has(b, r#"commands.spreadplayers.success.players","with":["2""#)), "spread: {:?}", bot.chat);
    assert!(bot.until(3.0, |b| b.log.iter().filter(|p| p[0] == 0x08).count() > before), "S08 이동");

    // 예전에 미구현이던 두 명령 (이제 정품 p·bk)
    bot.chat("/achievement give test");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.achievement.unknownAchievement","with":["test"]"#)), "achievement: {:?}", bot.chat);
    bot.chat("/stats entity host set AffectedBlocks host obj");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.stats.success","with":["AffectedBlocks","obj","host"]"#)), "stats: {:?}", bot.chat);
    drop(bot);
    drop(other);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 5. 커맨드 블록 ─────────

#[test]
fn command_block_runs_on_redstone_and_plugin_saves() {
    let dir = tmp("cmd-cb");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    bot.chat("/setblock 3 4 3 command_block");
    assert!(bot.until(3.0, |b| b.block(3, 4, 3) == Some(137 << 4)), "커맨드 블록");
    bot.chat("/blockdata 3 4 3 {Command:\"setblock ~ ~ ~-1 stone\"}");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.blockdata.success")), "명령 넣기: {:?}", bot.chat);
    // 레드스톤 블록을 위에 놓으면 신호 상승 → 1틱 뒤 실행
    bot.chat("/setblock 3 5 3 redstone_block");
    assert!(bot.until(4.0, |b| b.block(3, 4, 2) == Some(1 << 4)), "커맨드 블록 실행 (블록 자리 기준 ~): {:?}", bot.chat);
    bot.chat("/testforblock 3 4 3 command_block -1 {SuccessCount:1}");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.testforblock.success","with":["3","4","3"]"#)), "SuccessCount: {:?}", bot.chat);
    // LastOutput = "[HH:mm:ss] " + 출력 (adc.a(eu)) — 시각이 들어가므로 S35 타일 자료에서 뒷부분만 본다
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x35 && String::from_utf8_lossy(p).contains("\"extra\":[{\"translate\":\"commands.setblock.success\"}]"))), "LastOutput: {:?}", bot.chat);
    // 신호가 내려가면 깃발이 꺼진다
    bot.chat("/setblock 3 5 3 air");
    bot.pump(0.5);

    // C17 MC|AdvCdm: 창에서 보낸 것처럼 명령을 바꾼다
    let mut data = Vec::new();
    data.push(0u8);
    data.extend_from_slice(&3i32.to_be_bytes());
    data.extend_from_slice(&4i32.to_be_bytes());
    data.extend_from_slice(&3i32.to_be_bytes());
    let cmd = b"setblock ~ ~ ~2 gold_block";
    put_varint(&mut data, cmd.len() as i32);
    data.extend_from_slice(cmd);
    data.push(1);
    let mut o = Out::id(0x17);
    o.string("MC|AdvCdm").bytes(&data);
    bot.send(o);
    bot.pump(0.3);
    bot.chat("/setblock 3 5 3 redstone_block");
    assert!(bot.until(4.0, |b| b.block(3, 4, 5) == Some(41 << 4)), "C17 로 바꾼 명령 실행: {:?}", bot.chat);
    // commandBlockOutput=false 면 LastOutput 을 남기지 않는다
    bot.chat("/setblock 3 5 3 air");
    bot.chat("/gamerule commandBlockOutput false");
    bot.pump(0.3);
    bot.chat("/blockdata 3 4 3 {Command:\"setblock ~ ~ ~3 diamond_block\"}");
    bot.pump(0.3);
    bot.chat("/setblock 3 5 3 redstone_block");
    assert!(bot.until(4.0, |b| b.block(3, 4, 6) == Some(57 << 4)), "두 번째 실행");
    bot.chat("/testforblock 3 4 3 command_block -1 {SuccessCount:1}");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.testforblock.success","with":["3","4","3"]"#)), "성공 횟수 유지");
    drop(bot);
    h.stop();
    // 타일 NBT 가 저장됐는지: 다시 열어 명령이 남아 있으면 성공
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.chat("/setblock 3 5 3 air");
    bot.pump(0.2);
    bot.chat("/setblock 3 5 3 redstone_block");
    assert!(bot.until(4.0, |b| b.block(3, 4, 6) == Some(57 << 4)), "저장된 커맨드 블록이 다시 실행");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 6. 권한 ─────────

#[test]
fn op_deop_kick_ban_whitelist_tell_me() {
    let dir = tmp("cmd-perm");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    let mut other = Bot::join(h.port, "other");
    assert!(other.until(10.0, |b| b.chunks.len() >= 81));
    bot.pump(0.3);

    // op (1.8.9 는 S1A 24~28 을 보내지 않는다 — cmp1030 S12)
    bot.chat("/op other");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.op.success") && chat_has(b, "other")), "op 메시지: {:?}", bot.chat);
    other.pump(0.3);
    assert!(!statuses(&other).iter().any(|(_, s)| (24..=28).contains(s)), "op S1A 24~28 없어야: {:?}", statuses(&other));
    let ops = std::fs::read_to_string(dir.join("ops.json")).unwrap();
    assert!(ops.contains("\"name\": \"other\"") && ops.contains("\"level\": 4") && ops.contains("\"bypassesPlayerLimit\": false"), "ops.json: {ops}");
    // deop
    bot.chat("/deop other");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.deop.success")));
    other.pump(0.3);
    assert!(!statuses(&other).iter().any(|(_, s)| (24..=28).contains(s)), "deop S1A 24~28 없어야: {:?}", statuses(&other));
    assert!(!std::fs::read_to_string(dir.join("ops.json")).unwrap().contains("\"other\""));

    // list / tell / me
    bot.chat("/list");
    assert!(bot.until(3.0, |b| chat_has(b, r#"{"translate":"commands.players.list","with":["2","8"]}"#)), "list: {:?}", bot.chat);
    // 이름 줄은 둘째 메시지로 따로 온다. (예전에는 자기 입장 메시지 "host joined" 가 "host" 를 채워 줬지만
    // 정품 lx.java:79-86 처럼 들어온 사람 자신은 입장 메시지를 받지 않으므로 이름 줄 자체를 기다린다)
    assert!(bot.until(3.0, |b| b.chat.iter().any(|c| c.contains("host") && c.contains("other"))), "list 이름: {:?}", bot.chat);
    bot.chat("/tell other hello there");
    assert!(other.until(3.0, |b| chat_has(b, "commands.message.display.incoming") && chat_has(b, "hello there")), "받는 쪽: {:?}", other.chat);
    assert!(bot.until(3.0, |b| chat_has(b, "commands.message.display.outgoing") && chat_has(b, "hello there")), "보내는 쪽: {:?}", bot.chat);
    bot.chat("/me waves");
    assert!(other.until(3.0, |b| chat_has(b, "chat.type.emote")), "me: {:?}", other.chat);
    bot.chat("/w other second");
    assert!(other.until(3.0, |b| chat_has(b, "second")), "/w 별칭: {:?}", other.chat);
    bot.chat("/msg other third");
    assert!(other.until(3.0, |b| chat_has(b, "third")), "/msg 별칭: {:?}", other.chat);

    // defaultgamemode
    // y.a(adp.a): 통합 서버는 force-gamemode 가 거짓이라 접속한 사람 모드는 그대로 (S2B 3 없음)
    other.log.clear();
    bot.chat("/defaultgamemode 0");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.defaultgamemode.success") && chat_has(b, "gameMode.survival")), "defaultgamemode: {:?}", bot.chat);
    other.pump(0.3);
    assert!(!other.log.iter().any(|p| p[0] == 0x2B && p.get(1) == Some(&3)), "force-gamemode 꺼짐: S2B 게임모드 없어야");

    // kick
    bot.chat("/kick other go away");
    assert!(bot.until(3.0, |b| chat_has(b, r#"{"translate":"commands.kick.success.reason","with":["other","go away"]}"#)), "kick 메시지: {:?}", bot.chat);
    assert!(other.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x40)), "S40 kick");
    std::thread::sleep(Duration::from_millis(200));

    // ban / pardon (오프라인 이름도 오프라인 UUID 로)
    bot.chat("/ban other cheating");
    assert!(bot.until(3.0, |b| chat_has(b, r#"{"translate":"commands.ban.success","with":["other"]}"#)), "ban: {:?}", bot.chat);
    let bans = std::fs::read_to_string(dir.join("banned-players.json")).unwrap();
    assert!(bans.contains("\"name\": \"other\"") && bans.contains("\"reason\": \"cheating\"") && bans.contains("\"expires\": \"forever\""), "banned-players.json: {bans}");
    bot.chat("/banlist");
    assert!(bot.until(3.0, |b| chat_has(b, r#"{"translate":"commands.banlist.players","with":["1"]}"#) && chat_has(b, "\"other\"")), "banlist: {:?}", bot.chat);
    // 정품: 로그인 단계 S00 (S02 전에) 로 거절 — rs-online 에서 lo.b() 순서로 옮김
    let why = common::login_refused(h.port, "other");
    assert!(why.as_deref().is_some_and(|w| w.contains("You are banned from this server!") && w.contains("cheating")), "밴 접속 거부: {why:?}");
    bot.chat("/pardon other");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.unban.success")), "pardon: {:?}", bot.chat);
    assert!(!std::fs::read_to_string(dir.join("banned-players.json")).unwrap().contains("\"other\""));

    // whitelist
    bot.chat("/whitelist on");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.whitelist.enabled")));
    let why = common::login_refused(h.port, "stranger");
    assert!(why.as_deref().is_some_and(|w| w.contains("You are not white-listed on this server!")), "화이트리스트 거부: {why:?}");
    bot.chat("/whitelist add stranger");
    assert!(bot.until(3.0, |b| chat_has(b, r#"{"translate":"commands.whitelist.add.success","with":["stranger"]}"#)), "whitelist add: {:?}", bot.chat);
    assert!(std::fs::read_to_string(dir.join("whitelist.json")).unwrap().contains("\"name\": \"stranger\""));
    bot.chat("/whitelist list");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.whitelist.list") && chat_has(b, "\"stranger\"")), "whitelist list: {:?}", bot.chat);
    bot.chat("/whitelist reload");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.whitelist.reloaded")));
    let mut ok = Bot::join(h.port, "stranger");
    assert!(ok.until(5.0, |b| b.chunks.len() >= 81), "화이트리스트 통과");
    drop(ok);
    bot.chat("/whitelist off");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.whitelist.disabled")));

    // save-all / stop
    bot.chat("/save-all");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.save.success")));
    bot.chat("/stop");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.stop.start")));
    let until = Instant::now() + Duration::from_secs(10);
    while h.running() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!h.running(), "/stop 으로 서버 스레드 종료");
    drop(bot);
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 7. 점수판 ─────────

#[test]
fn scoreboard_objectives_players_and_persist() {
    let dir = tmp("cmd-score");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.chat("/scoreboard objectives add deaths dummy Deaths");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.scoreboard.objectives.add.success","with":["deaths"]"#)), "objective add: {:?}", bot.chat);
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x3B)), "S3B");
    bot.chat("/scoreboard players set host deaths 3");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.scoreboard.players.set.success","with":["deaths","host","3"]"#)), "set: {:?}", bot.chat);
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x3C)), "S3C");
    bot.chat("/scoreboard players add host deaths 2");
    assert!(bot.until(3.0, |b| chat_has(b, r#""host","5"]"#)), "add: {:?}", bot.chat);
    bot.chat("/scoreboard players operation host deaths *= host deaths");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.scoreboard.players.operation.success")), "operation: {:?}", bot.chat);
    bot.chat("/scoreboard objectives setdisplay sidebar deaths");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.scoreboard.objectives.setdisplay.successSet","with":["sidebar","deaths"]"#)), "setdisplay: {:?}", bot.chat);
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x3D)), "S3D");
    bot.chat("/scoreboard objectives list");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.scoreboard.objectives.list.entry","with":["deaths","Deaths","dummy"]"#)), "list: {:?}", bot.chat);
    bot.chat("/scoreboard players list host");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.scoreboard.players.list.player.count","with":["1","host"]"#)), "players list: {:?}", bot.chat);
    bot.chat("/scoreboard players reset host deaths");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.scoreboard.players.resetscore.success","with":["deaths","host"]"#)));
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x3C)), "S3C reset");
    bot.chat("/scoreboard players set host deaths 9");
    bot.pump(0.2);
    bot.chat("/save-all");
    bot.pump(0.3);
    assert!(dir.join("data/scoreboard.dat").exists(), "scoreboard.dat 저장");
    drop(bot);
    h.stop();
    // 다시 열면 목표·점수가 남아 있다 (S3B/S3C)
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x3B)), "재접속 S3B");
    bot.chat("/scoreboard players list host");
    // 정품 bc.k: players.list.player.entry [점수, 표시 이름, 목표 이름]
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.scoreboard.players.list.player.entry","with":["9","Deaths","deaths"]"#)), "저장된 점수: {:?}", bot.chat);
    bot.chat("/scoreboard objectives remove deaths");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.scoreboard.objectives.remove.success","with":["deaths"]"#)));
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// MC|AdvCdm 자료에 VarInt 쓰기 (proto::put_varint 는 공개)
fn put_varint(v: &mut Vec<u8>, n: i32) {
    mc189_isrv::proto::put_varint(v, n);
}

// ───────── 8. 예전 명령 + 몇 가지 빈틈 ─────────

#[test]
fn legacy_commands_and_small_gaps() {
    let dir = tmp("cmd-legacy");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    // help / seed / say
    bot.chat("/help");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.help.header")), "help: {:?}", bot.chat);
    bot.chat("/seed");
    // 정품 bi: "Seed: 42" (괄호 없음)
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.seed.success","with":["42"]"#)), "seed: {:?}", bot.chat);
    bot.chat("/say hello all");
    // ---- iscmd2 ---- 정품 1.8.9 서버: 내용은 getChatComponentFromNthArg 꼴 {"extra":["hello"," ","all"],"text":""}
    assert!(bot.until(3.0, |b| chat_has(b, "chat.type.announcement") && chat_has(b, r#"{"extra":["hello"," ","all"],"text":""}"#)), "say: {:?}", bot.chat);

    // time query / weather / toggledownfall / difficulty / gamerule
    bot.chat("/time set 1000");
    assert!(bot.until(3.0, |b| b.time.is_some_and(|(_, d)| (1000..1100).contains(&d))), "time set");
    bot.chat("/time query daytime");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.time.query")), "time query: {:?}", bot.chat);
    bot.chat("/weather rain");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.weather.rain")), "weather: {:?}", bot.chat);
    bot.chat("/toggledownfall");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.downfall.success")));
    bot.chat("/difficulty hard");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.difficulty.success","with":[{"translate":"options.difficulty.hard"}]"#)), "difficulty: {:?}", bot.chat);
    bot.chat("/gamerule keepInventory true");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.gamerule.success")));
    bot.chat("/gamerule keepInventory");
    assert!(bot.until(3.0, |b| chat_has(b, r#"{"extra":[" = ","true"],"text":"keepInventory"}"#)), "gamerule query: {:?}", bot.chat);

    // spawnpoint / setworldspawn / tp / xp
    // 정품 bh: 좌표를 주면 그 자리로 (예전 isrv 는 좌표를 무시해 (0,4,0) 이었다)
    bot.chat("/spawnpoint host 2 4 2");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.spawnpoint.success","with":["host","2","4","2"]"#)), "spawnpoint: {:?}", bot.chat);
    bot.chat("/setworldspawn 1 4 1");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.setworldspawn.success","with":["1","4","1"]"#)), "setworldspawn: {:?}", bot.chat);
    bot.chat("/tp host 4 4 4");
    assert!(bot.until(3.0, |b| (b.pos.0 - 4.5).abs() < 1e-6 && (b.pos.2 - 4.5).abs() < 1e-6), "tp (x/z +0.5): {:?}", bot.pos);
    bot.chat("/xp 3");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.xp.success","with":["3","host"]"#)), "xp: {:?}", bot.chat);

    // clear
    bot.chat("/give host stone 5");
    assert!(bot.until(3.0, |b| b.window[36].as_ref().is_some_and(|i| i.id == 1)));
    bot.chat("/clear host");
    assert!(bot.until(3.0, |b| chat_has(b, r#"commands.clear.success","with":["host","5"]"#)), "clear: {:?}", bot.chat);
    assert!(bot.until(3.0, |b| b.window[36].is_none()), "clear 후 빈 칸");

    // fill keep / clone filtered
    bot.chat("/fill 10 10 10 11 10 11 stone");
    bot.pump(0.2);
    bot.chat("/fill 10 10 10 11 10 11 glass 0 keep");
    assert!(bot.until(3.0, |b| chat_has(b, "commands.fill.failed")), "keep 는 공기만: {:?}", bot.chat);
    bot.chat("/setblock 10 10 10 air");
    bot.pump(0.2);
    bot.chat("/fill 10 10 10 11 10 11 glass 0 keep");
    assert!(bot.until(3.0, |b| chat_has(b, r#"{"translate":"commands.fill.success","with":["1"]}"#)), "keep 하나: {:?}", bot.chat);
    bot.chat("/clone 10 10 10 11 10 11 20 10 20 filtered normal glass");
    assert!(bot.until(3.0, |b| chat_has(b, r#"{"translate":"commands.clone.success","with":["1"]}"#)), "clone filtered: {:?}", bot.chat);
    assert!(bot.until(3.0, |b| b.block(20, 10, 20) == Some(20 << 4) && b.block(21, 10, 21) == Some(0)), "filtered 결과");

    // replaceitem 갑옷 칸 (머리 103 → inv.armor[3])
    bot.chat("/replaceitem entity host slot.armor.head diamond_helmet");
    assert!(bot.until(3.0, |b| b.window[5].as_ref().is_some_and(|i| i.id == 310)), "머리 갑옷 {:?}", bot.window[5]);

    // kill → 죽음 → 리스폰
    let mut o = Out::id(0x16);
    o.varint(0);
    bot.chat("/kill host");
    assert!(bot.until(3.0, |b| b.health.is_some_and(|h| h.0 <= 0.0)), "kill: {:?}", bot.health);
    bot.send(o);
    assert!(bot.until(3.0, |b| b.health.is_some_and(|h| h.0 == 20.0)), "리스폰");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
