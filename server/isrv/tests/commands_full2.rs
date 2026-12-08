//! 헤드리스 시험 (rs-cmds2): /summon Riding 사슬·LightningBolt, /worldborder 경계 밖 피해,
//! scoreboard 기준별 자동 점수, 통계·S37, notifyOperators, /help 비op 거르개.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::Buf;
use mc189_isrv::{start, NewWorld, Options};

fn flat(dir: &std::path::Path, mode: i32) -> Options {
    flat_cheats(dir, mode, true)
}

fn flat_cheats(dir: &std::path::Path, mode: i32, cheats: bool) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "명령전체2".into(), seed: 42, game_mode: mode, hardcore: false, cheats, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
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

/// S0F Spawn Mob: eid, type, x, y, z
fn spawn_mobs(b: &Bot) -> Vec<(i32, u8, i32, i32, i32)> {
    let mut v = Vec::new();
    for p in &b.log {
        if p[0] != 0x0F {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        let eid = q.varint().unwrap();
        let ty = q.u8().unwrap();
        let x = q.i32().unwrap();
        let y = q.i32().unwrap();
        let z = q.i32().unwrap();
        v.push((eid, ty, x, y, z));
    }
    v
}

/// S1B Attach Entity: (rider, vehicle)
fn attaches(b: &Bot) -> Vec<(i32, i32)> {
    let mut v = Vec::new();
    for p in &b.log {
        if p[0] != 0x1B {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        v.push((q.i32().unwrap(), q.i32().unwrap()));
    }
    v
}

/// S2C Spawn Global Entity (0x2C): (eid, type, x, y, z) — 1/32 칸
fn globals(b: &Bot) -> Vec<(i32, u8, i32, i32, i32)> {
    let mut v = Vec::new();
    for p in &b.log {
        if p[0] != 0x2C {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        v.push((q.varint().unwrap(), q.u8().unwrap(), q.i32().unwrap(), q.i32().unwrap(), q.i32().unwrap()));
    }
    v
}

// ───────── /summon (bm) ─────────

#[test]
fn summon_lightning_bolt_and_riding_chain() {
    let dir = tmp("summon2");
    // 서바이벌이어야 벼락 피해가 들어간다 (크리에이티브는 pr.a 가 무시)
    let h = start(flat(&dir, 0)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    // lf.bP: 들어온 뒤 60틱은 낙사·공허 말고는 피해 없음 (spawn invulnerability) — 지나가길 기다린다
    bot.pump(3.3);
    bot.pump(0.3);

    // LightningBolt: uv 를 만들어 S2C 0x2C(type 1) 로 알리고, 그 자리에 불을 놓는다
    // (doFireTick 기본 true, 난이도 normal → uv.<init> 30-40행)
    bot.chat("/summon LightningBolt 0 4 0");
    assert!(wait_chat(&mut bot, "commands.summon.success"), "{:?}", bot.chat);
    assert!(bot.until(3.0, |b| globals(b).iter().any(|&(_, ty, x, y, z)| ty == 1 && x == 16 && y == 128 && z == 16)), "S2C 0x2C: {:?}", globals(&bot));
    assert!(bot.until(3.0, |b| b.block(0, 4, 0) == Some(51 << 4)), "불: {:?}", bot.block(0, 4, 0));
    // pk.a(uv): 5 피해 (갑옷 없음, 난이도 보정 없음) — 두 번째 틱은 무적 틱 안이라 안 들어간다
    assert!(bot.until(3.0, |b| b.health.is_some_and(|(hp, _)| (hp - 15.0).abs() < 0.01)), "체력: {:?}", bot.health);

    // 벼락(uv)이 살아 있는 동안(번쩍임 최대 몇 번 × ≤12 틱) 그 자리에 돼지가 생기면 좀비 피그맨이 된다(tt.a(uv)) —
    // 벼락이 사라질 때까지 기다린다
    bot.pump(2.5);
    // 벼락이 놓은 불도 끈다 (불 속 돼지가 데지 않게)
    bot.chat("/setblock 0 4 0 air");
    assert!(bot.until(3.0, |b| b.block(0, 4, 0) == Some(0)), "불 끄기: {:?}", bot.block(0, 4, 0));
    // Riding 사슬: 돼지가 닭 위에, 닭이 다시 돼지 위에 (bm 77-86)
    bot.chat("/summon Pig ~ ~ ~ {Riding:{id:\"Chicken\",Riding:{id:\"Pig\"}}}");
    assert!(wait_chat(&mut bot, "commands.summon.success"), "{:?}", bot.chat);
    assert!(
        bot.until(3.0, |b| spawn_mobs(b).iter().filter(|m| (m.2 - 16).abs() <= 4 && (m.4 - 16).abs() <= 4).count() >= 3),
        "S0F: {:?}",
        spawn_mobs(&bot)
    );
    // 자연 스폰 몹이 섞이므로 소환 자리 근처만 본다
    let near: Vec<(i32, u8, i32, i32, i32)> = spawn_mobs(&bot).into_iter().filter(|m| (m.2 - 16).abs() <= 4 && (m.4 - 16).abs() <= 4).collect();
    assert_eq!(near.len(), 3, "{near:?}");
    let mobs: Vec<i32> = near.iter().map(|m| m.0).collect();
    assert!(bot.until(3.0, |b| attaches(b).len() >= 2), "S1B: {:?}", attaches(&bot));
    let att = attaches(&bot);
    // 첫 고리는 (돼지, 닭), 둘째는 (닭, 돼지)
    assert!(mobs.contains(&att[0].0) && mobs.contains(&att[0].1) && att[0].0 != att[0].1, "{att:?} / {mobs:?}");
    assert!(att[1].0 == att[0].1, "{att:?}");
    // NBT 의 Pos 가 아니라 명령 좌표 (0.5, 4, 0.5) → 1/32 칸. 사슬 맨 위(아무도 안 탄 쪽)만 바닥에 있고
    // 나머지는 탈것 위로 올라간다 (pk.al updateRidden: y = 탈것 y + 높이×0.75)
    let top = mobs.iter().copied().find(|e| !att.iter().any(|a| a.0 == *e)).expect("사슬 맨 위");
    let top_spawn = near.iter().copied().find(|m| m.0 == top).unwrap();
    assert_eq!((top_spawn.2, top_spawn.3, top_spawn.4), (16, 128, 16), "{near:?}");
    // 닭 위에 탄 쪽은 tn.al 대로 닭 몸 방향(aI)으로 0.1 칸 밀린다 (x + 0.1 sin, z − 0.1 cos) — 1/32 칸으로 ±4 안
    assert!(near.iter().filter(|m| m.0 != top).all(|m| m.3 > 128 && (m.2 - 16).abs() <= 4 && (m.4 - 16).abs() <= 4), "{near:?}");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── /worldborder (ams/WorldBorder + pr.K) ─────────

/// ams.a(pk)/ams.a(aug): 경계 밖 피해는 pr.K 137-143 그대로 —
/// max(1, floor(-(거리 + damageBuffer) × damagePerBlock)), 피해원은 ow.e inWall.
#[test]
fn worldborder_damages_player_outside() {
    let dir = tmp("border-dmg");
    let h = start(flat(&dir, 0)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.3);
    bot.chat("/worldborder set 10");
    assert!(wait_chat(&mut bot, r#"commands.worldborder.set.success","with":["10.0""#), "{:?}", bot.chat);
    // 경계는 -5..5. 밖으로 나가면 매 틱 2 피해 (거리 -15 + 버퍼 5 = -10 → floor(10×0.2) = 2)
    bot.chat("/tp host 20 4 0");
    assert!(wait_chat(&mut bot, r#"commands.tp.success.coordinates","with":["host","20.5","4.0","0.5"]"#), "{:?}", bot.chat);
    assert!(bot.until(6.0, |b| b.health.is_some_and(|(hp, _)| hp < 20.0)), "경계 밖 체력: {:?}", bot.health);
    // 안으로 돌아오면 더 맞지 않는다
    bot.chat("/tp host 0 4 0");
    bot.pump(0.4);
    let hp = bot.health.unwrap().0;
    bot.pump(1.0);
    assert_eq!(bot.health.unwrap().0, hp, "경계 안에서는 피해 없음");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// adm.a(pk, aug) 814-880: 경계 밖 칸은 꽉 찬 배리어로 충돌한다 (밀어내기).
#[test]
fn worldborder_collision_is_barrier() {
    use mc189_isrv::mob::blocks::colliding_boxes;
    use mc189_isrv::mob::phys::Aabb;
    let dir = tmp("border-box");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut w = mc189_isrv::world::World::new(&dir, 0, Box::new(mc189_isrv::gen::FlatGen::classic()));
    for cx in -1..=1 {
        for cz in -1..=1 {
            w.load_chunk(cx, cz);
        }
    }
    w.border = Some((-5.0, 5.0, -5.0, 5.0));
    // 경계에 걸친 상자: 경계 밖(x=5) 칸은 배리어, 안쪽(x=4) 칸은 실제 블록(공기)
    let bb = Aabb::new(4.0, 4.0, 0.0, 5.6, 5.8, 0.6);
    let mut out = Vec::new();
    colliding_boxes(&w, &bb, &mut out);
    assert!(out.iter().any(|b| b.min.x == 5.0 && b.min.y == 4.0 && b.max.y == 5.0), "경계 밖 배리어: {out:?}");
    assert!(!out.iter().any(|b| b.min.x == 4.0 && b.min.y == 4.0), "경계 안은 공기: {out:?}");
    // 1칸 넘게 밖이면 모든 칸이 배리어 (그 자리에 붙잡힌다)
    let bb = Aabb::new(19.0, 4.0, 0.0, 19.6, 5.8, 0.6);
    let mut out2 = Vec::new();
    colliding_boxes(&w, &bb, &mut out2);
    assert_eq!(out2.len(), 3, "x 19 하나 · y 3..5 · z 0 하나: {out2:?}");
    // 경계가 없으면(None) 배리어 없음
    w.border = None;
    let mut out3 = Vec::new();
    colliding_boxes(&w, &bb, &mut out3);
    assert!(out3.is_empty(), "{out3:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// /scoreboard players test 결과에서 점수 읽기 (commands.scoreboard.players.test.success [점수, 최소, 최대])
fn score_of(b: &mut Bot, who: &str, obj: &str) -> Option<i32> {
    let n = b.chat.len();
    b.chat(&format!("/scoreboard players test {who} {obj} -2147483648 2147483647"));
    let mut got = None;
    b.until(3.0, |b| {
        for c in b.chat[n..].iter() {
            let key = r#"commands.scoreboard.players.test.success","with":[""#;
            if let Some(i) = c.find(key) {
                let rest = &c[i + key.len()..];
                let num: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
                got = num.parse().ok();
                return true;
            }
        }
        false
    });
    got
}

/// 통계 증가 (na StatList + lf.a(mw,int)) 와 기준별 자동 점수 (auu), S37.
#[test]
fn stats_increase_and_criteria_scores() {
    let dir = tmp("stats2");
    let h = start(flat(&dir, 0)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.3);
    // 들어올 때 S37 (통계 전부)
    assert!(bot.log.iter().any(|p| p[0] == 0x37), "S37 Statistics 가입 시");
    // 걷기: wn.k() → stat.walkOneCm, 그 기준의 목표도 같이 오른다
    bot.chat("/scoreboard objectives add walk stat.walkOneCm");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.objectives.add.success","with":["walk"]"#), "{:?}", bot.chat);
    for x in 1..6 {
        bot.moveto(0.5 + x as f64, 4.0, 0.5, true);
        bot.pump(0.1);
    }
    bot.pump(0.5);
    let walked = score_of(&mut bot, "host", "walk").expect("walk 점수");
    assert!(walked >= 100, "걷기 1칸 = 100cm 이상: {walked}");
    // 사망 → deathCount
    bot.chat("/scoreboard objectives add deaths deathCount");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.objectives.add.success","with":["deaths"]"#), "{:?}", bot.chat);
    bot.chat("/kill host");
    assert!(bot.until(3.0, |b| b.health.is_some_and(|(hp, _)| hp <= 0.0)), "죽음: {:?}", bot.health);
    assert_eq!(score_of(&mut bot, "host", "deaths"), Some(1));
    // 리스폰
    let mut r = mc189_isrv::proto::Out::id(0x16);
    r.varint(0);
    bot.send(r);
    assert!(bot.until(3.0, |b| b.health.is_some_and(|(hp, _)| hp > 0.0)), "리스폰: {:?}", bot.health);
    // 리스폰도 lf.bP = 60 (tick.rs respawn) — 뒤의 벼락 피해를 위해 지나가길 기다린다
    bot.pump(3.3);
    // 몹 처치 → totalKillCount + mobKills + killEntity.Pig
    bot.chat("/scoreboard objectives add kills totalKillCount");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.objectives.add.success","with":["kills"]"#), "{:?}", bot.chat);
    bot.chat("/scoreboard objectives add pigs stat.killEntity.Pig");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.objectives.add.success","with":["pigs"]"#), "{:?}", bot.chat);
    bot.chat("/summon Pig ~ ~ ~ {Health:1}");
    assert!(wait_chat(&mut bot, "commands.summon.success"), "{:?}", bot.chat);
    // 자연 스폰 몹이 섞이므로 소환한 돼지(플레이어 자리 근처)만 고른다
    assert!(bot.until(3.0, |b| spawn_mobs(b).iter().any(|m| (m.2 - 16).abs() <= 4 && (m.4 - 16).abs() <= 4)), "돼지 스폰: {:?}", spawn_mobs(&bot));
    let pig = spawn_mobs(&bot).into_iter().rev().find(|m| (m.2 - 16).abs() <= 4 && (m.4 - 16).abs() <= 4).unwrap().0;
    let mut atk = mc189_isrv::proto::Out::id(0x02);
    atk.varint(pig).varint(1);
    bot.send(atk);
    bot.pump(0.5);
    assert_eq!(score_of(&mut bot, "host", "kills"), Some(1));
    assert_eq!(score_of(&mut bot, "host", "pigs"), Some(1));
    // 체력 목표 (auu.g health, 읽기 전용): 벼락 5 피해 → 15
    bot.chat("/scoreboard objectives add hp health");
    assert!(wait_chat(&mut bot, r#"commands.scoreboard.objectives.add.success","with":["hp"]"#), "{:?}", bot.chat);
    // S3B: 기준 health 는 렌더 타입 "hearts" (auu.g.c() = auu.a.b)
    let mut hearts = false;
    for p in &bot.log {
        if p[0] != 0x3B {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        if q.string(32767).unwrap() == "hp" {
            q.i8().unwrap();
            let _display = q.string(32767).unwrap();
            hearts = q.string(32767).unwrap() == "hearts";
        }
    }
    assert!(hearts, "health 목표 S3B 렌더 타입 hearts");
    bot.chat("/summon LightningBolt 0 4 0");
    assert!(bot.until(4.0, |b| b.health.is_some_and(|(hp, _)| (hp - 15.0).abs() < 0.01)), "벼락: {:?}", bot.health);
    bot.pump(0.3);
    assert_eq!(score_of(&mut bot, "host", "hp"), Some(15));
    // 업적은 바로 S37 (mv.a: g → sendStats)
    let before = bot.log.iter().filter(|p| p[0] == 0x37).count();
    bot.chat("/achievement give achievement.openInventory");
    assert!(bot.until(3.0, |b| b.log.iter().filter(|p| p[0] == 0x37).count() > before), "업적 S37");
    let last = bot.log.iter().rev().find(|p| p[0] == 0x37).unwrap();
    let mut q = Buf::new(last);
    q.varint().unwrap();
    let n = q.varint().unwrap();
    let mut found = false;
    for _ in 0..n {
        let k = q.string(32767).unwrap();
        let v = q.varint().unwrap();
        if k == "achievement.openInventory" && v == 1 {
            found = true;
        }
    }
    assert!(found, "S37 에 achievement.openInventory=1");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// notifyOperators (bd.a): 성공 줄은 다른 op 에게 회색 기울임 "[이름: 메시지]",
/// sendCommandFeedback 이 꺼지면 아무도 못 받고, /help 처럼 직접 보내는 명령은 안 간다.
#[test]
fn notify_operators_and_help_filter() {
    let dir = tmp("notify");
    // lx.h: 치트(allowCommands)가 켜진 싱글에서 op 는 주인(host)뿐이다. 다른 사람은 /op 로만
    let h = start(flat_cheats(&dir, 1, true)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    let mut other = Bot::join(h.port, "other");
    assert!(other.until(10.0, |b| b.chunks.len() >= 81));
    bot.pump(0.3);
    bot.chat("/op other");
    assert!(wait_chat(&mut bot, r#"{"translate":"commands.op.success","with":["other"]}"#), "{:?}", bot.chat);
    other.pump(0.3);
    // 성공 줄이 다른 op 에게 "[host: …]" 로
    bot.chat("/time set day");
    assert!(wait_chat(&mut bot, r#"commands.time.set","with":["1000"]"#), "{:?}", bot.chat);
    assert!(
        other.until(3.0, |b| b.chat.iter().any(|c| c.contains("chat.type.admin") && c.contains(r#"commands.time.set","with":["1000"]"#) && c.contains("gray") && c.contains("italic"))),
        "op 알림: {:?}",
        other.chat
    );
    // /help 는 정품도 직접 보낸다 (bd.a 를 안 부른다)
    let n = other.chat.len();
    bot.chat("/help");
    bot.pump(0.6);
    assert!(!other.chat[n..].iter().any(|c| c.contains("chat.type.admin")), "/help 는 알림 없음: {:?}", &other.chat[n..]);
    // sendCommandFeedback false → 보낸 사람도 다른 op 도 못 받는다 (bd.a 98-106)
    bot.chat("/gamerule sendCommandFeedback false");
    bot.pump(0.3);
    let (bn, on) = (bot.chat.len(), other.chat.len());
    bot.chat("/time set night");
    bot.pump(0.6);
    assert!(!bot.chat[bn..].iter().any(|c| c.contains(r#"commands.time.set","with":["13000"]"#)), "보낸 사람: {:?}", &bot.chat[bn..]);
    assert!(!other.chat[on..].iter().any(|c| c.contains(r#"commands.time.set","with":["13000"]"#)), "다른 op: {:?}", &other.chat[on..]);
    // /help 비op 거르개: other 를 deop 하면 레벨 2 명령이 목록에서 빠진다
    bot.chat("/gamerule sendCommandFeedback true");
    bot.pump(0.2);
    bot.chat("/deop other");
    bot.pump(0.3);
    let hn = other.chat.len();
    other.chat("/help");
    other.pump(0.6);
    let help: Vec<String> = other.chat[hn..].to_vec();
    assert!(help.iter().any(|c| c.contains("commands.help.header")), "{help:?}");
    assert!(!help.iter().any(|c| c.contains("commands.time.usage")), "비op 에게 /time 이 보이면 안 된다: {help:?}");
    assert!(help.iter().any(|c| c.contains("commands.message.usage")), "레벨 0 은 보인다: {help:?}");
    drop(bot);
    drop(other);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
