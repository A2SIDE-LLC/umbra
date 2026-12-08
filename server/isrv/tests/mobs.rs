//! 몹 헤드리스 시험: 내장서버를 127.0.0.1:0 에 띄우고 프로토콜 클라로 붙어 스폰·이동·피격·사망·드롭·저장을 본다.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::{Buf, Item, Out};
use mc189_isrv::{start, NewWorld, Options};

fn flat(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "몹시험".into(), seed: 42, game_mode: 0, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}

/// S0F 를 읽어 (eid, 종류, x, y, z)
fn mob_spawns(b: &Bot) -> Vec<(i32, u8, f64, f64, f64)> {
    b.log
        .iter()
        .filter(|p| p[0] == 0x0F)
        .map(|p| {
            let mut r = Buf::new(&p[1..]);
            let eid = r.varint().unwrap();
            let ty = r.u8().unwrap();
            let (x, y, z) = (r.i32().unwrap(), r.i32().unwrap(), r.i32().unwrap());
            (eid, ty, x as f64 / 32.0, y as f64 / 32.0, z as f64 / 32.0)
        })
        .collect()
}

fn first_varint(p: &[u8]) -> i32 {
    Buf::new(&p[1..]).varint().unwrap()
}

/// S1A (eid i32, 상태)
fn statuses(b: &Bot, eid: i32) -> Vec<i8> {
    b.log
        .iter()
        .filter(|p| p[0] == 0x1A)
        .filter_map(|p| {
            let mut r = Buf::new(&p[1..]);
            (r.i32().unwrap() == eid).then(|| r.i8().unwrap())
        })
        .collect()
}

fn count(b: &Bot, id: u8, eid: i32) -> usize {
    b.log.iter().filter(|p| p[0] == id && first_varint(p) == eid).count()
}

fn attack(b: &mut Bot, eid: i32) {
    let mut o = Out::id(0x02);
    o.varint(eid).varint(1);
    b.send(o);
}

fn setup(h: &mc189_isrv::Handle) -> Bot {
    // 평지는 y<40 이라 슬라임 청크에서 낮에도 슬라임이 난다 (정품) → 들어가기 전에 자연 스폰을 끈다
    h.command("gamerule doMobSpawning false");
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81 && b.health.is_some()));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.chat("/time set 18000");
    bot.pump(0.3);
    bot
}

#[test]
fn pig_spawn_hit_knockback_death_drops() {
    let dir = tmp("mobs-pig");
    let h = start(flat(&dir)).unwrap();
    let mut bot = setup(&h);
    bot.chat("/gamemode 1");
    bot.creative_slot(36, Some(Item::new(276, 1, 0)));
    bot.pump(0.2);
    bot.chat("/summon Pig 2.5 4 0.5");
    assert!(bot.until(3.0, |b| mob_spawns(b).iter().any(|s| s.1 == 90)), "S0F 돼지");
    let (eid, _, x, y, z) = *mob_spawns(&bot).iter().find(|s| s.1 == 90).unwrap();
    assert_eq!((x, y, z), (2.5, 4.0, 0.5), "소환 자리");
    // S0F 다음 S1C(전체 메타데이터)·S20(속성)·S12(속도)
    assert!(bot.until(2.0, |b| count(b, 0x1C, eid) >= 1 && count(b, 0x20, eid) >= 1 && count(b, 0x12, eid) >= 1), "스폰 뒤 따라오는 패킷");
    let vel_before = count(&bot, 0x12, eid);
    // 다이아 칼 (1+7=8) 로 한 대 → 맞음(2)·속도(넉백)
    attack(&mut bot, eid);
    assert!(bot.until(2.0, |b| statuses(b, eid).contains(&2)), "맞음 상태 2");
    assert!(bot.until(1.0, |b| count(b, 0x12, eid) > vel_before), "넉백 S12");
    // 무적 시간(10틱) 지나서 한 대 더 → 죽음(3) → 20틱 뒤 S13 → 돼지고기 아이템
    bot.pump(0.7);
    attack(&mut bot, eid);
    assert!(bot.until(2.0, |b| statuses(b, eid).contains(&3)), "죽음 상태 3: {:?}", statuses(&bot, eid));
    assert!(bot.until(3.0, |b| b.destroyed.contains(&eid)), "S13 지우기");
    let drops = bot.spawned.len();
    eprintln!("[수치] 돼지 죽음: 상태 {:?}, 떨군 아이템 엔티티 {drops}", statuses(&bot, eid));
    assert!(drops >= 1, "돼지고기 1..3");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn zombie_tracks_moves_and_hurts_player_at_night() {
    let dir = tmp("mobs-zombie");
    let h = start(flat(&dir)).unwrap();
    let mut bot = setup(&h);
    bot.chat("/summon Zombie 10.5 4 0.5");
    assert!(bot.until(3.0, |b| mob_spawns(b).iter().any(|s| s.1 == 54)), "S0F 좀비");
    let eid = mob_spawns(&bot).iter().find(|s| s.1 == 54).unwrap().0;
    // 다가오며 상대 이동(S15/S17)·머리(S19)를 보내고, 닿으면 때린다 (보통 난이도 3)
    let ok = bot.until(15.0, |b| b.health.is_some_and(|h| h.0 < 20.0));
    let moves = count(&bot, 0x15, eid) + count(&bot, 0x17, eid);
    let heads = count(&bot, 0x19, eid);
    eprintln!("[수치] 좀비: 이동 패킷 {moves}, 머리 {heads}, 플레이어 체력 {:?}", bot.health);
    assert!(ok, "좀비가 때려야 함");
    assert!(moves >= 5, "이동 패킷 {moves}");
    assert!(heads >= 1);
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mobs_survive_save_and_restart() {
    let dir = tmp("mobs-save");
    let h = start(flat(&dir)).unwrap();
    let mut bot = setup(&h);
    bot.chat("/summon Sheep 4.5 4 4.5");
    bot.chat("/summon Creeper -4.5 4 -4.5");
    assert!(bot.until(3.0, |b| mob_spawns(b).len() >= 2));
    bot.pump(0.3);
    drop(bot);
    h.save();
    std::thread::sleep(std::time::Duration::from_millis(300));
    h.stop();
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    assert!(bot.until(5.0, |b| {
        let s = mob_spawns(b);
        s.iter().any(|m| m.1 == 91) && s.iter().any(|m| m.1 == 50)
    }), "다시 켠 뒤 양·크리퍼: {:?}", mob_spawns(&bot));
    // 저장을 두 번 해도 몹이 겹치지 않는다
    drop(bot);
    h.save();
    std::thread::sleep(std::time::Duration::from_millis(300));
    h.stop();
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.pump(1.5);
    let n = mob_spawns(&bot).len();
    eprintln!("[수치] 두 번 저장·재시작 뒤 몹 {n} (양+크리퍼 = 2) {:?}", mob_spawns(&bot));
    assert_eq!(n, 2);
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn natural_spawning_fills_dark_flat_world() {
    let dir = tmp("mobs-natural");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.chat("/time set 18000");
    bot.pump(6.0);
    let s = mob_spawns(&bot);
    let hostile = s.iter().filter(|m| matches!(m.1, 50..=58)).count();
    eprintln!("[수치] 평지 한밤 6초 자연 스폰 S0F {} (적대 {hostile}), 종류 {:?}", s.len(), s.iter().map(|m| m.1).collect::<Vec<_>>());
    // 평지 월드 (밤): 플레이어 24칸 밖에 몬스터가 생긴다
    assert!(hostile >= 1, "몬스터 자연 스폰");
    for m in &s {
        let d = ((m.2 - 0.5).powi(2) + (m.4 - 0.5).powi(2)).sqrt();
        assert!(d >= 23.0, "24칸 안에서 생김 {m:?}");
    }
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
