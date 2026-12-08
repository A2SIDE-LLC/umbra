//! 헤드리스 시험 (rs-cmds3): Riding 저장·탈것 — 정품 anj(청크 쓰기/읽기)·pk.d/e(NBT)·
//! pk.al/an/am(자리)·ux.al/va.al/tn.al/tp.al.
//!  (a) 탄 몹은 청크 목록에서 빠지고 기수 NBT 의 "Riding" 으로 저장된다 (정품 pk.d/pk.e).
//!  (b) /summon Riding 의 자식이 수레·보트여도 탄다.
//!  (c) 말·보트·수레 위 높이가 엔티티별 an()/am() 값 그대로다.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::Buf;
use mc189_isrv::{start, NewWorld, Options};

fn flat(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "라이딩".into(), seed: 42, game_mode: 0, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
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

/// S0F 스폰 (eid, 종류, x, y, z) — 1/32 칸
fn spawns(b: &Bot) -> Vec<(i32, u8, i32, i32, i32)> {
    b.log
        .iter()
        .filter(|p| p[0] == 0x0F)
        .map(|p| {
            let mut q = Buf::new(&p[1..]);
            (q.varint().unwrap(), q.u8().unwrap(), q.i32().unwrap(), q.i32().unwrap(), q.i32().unwrap())
        })
        .collect()
}

/// S0E 스폰 (수레·보트) (eid, 종류, x, y, z)
fn obj_spawns(b: &Bot) -> Vec<(i32, u8, i32, i32, i32)> {
    b.log
        .iter()
        .filter(|p| p[0] == 0x0E)
        .map(|p| {
            let mut q = Buf::new(&p[1..]);
            (q.varint().unwrap(), q.u8().unwrap(), q.i32().unwrap(), q.i32().unwrap(), q.i32().unwrap())
        })
        .collect()
}

/// S1B Attach Entity (rider, vehicle)
fn attaches(b: &Bot) -> Vec<(i32, i32)> {
    b.log
        .iter()
        .filter(|p| p[0] == 0x1B)
        .map(|p| {
            let mut q = Buf::new(&p[1..]);
            (q.i32().unwrap(), q.i32().unwrap())
        })
        .collect()
}

fn ent_y(b: &Bot, eid: i32) -> Option<i32> {
    spawns(b).iter().find(|s| s.0 == eid).map(|s| s.3)
}

#[test]
fn summon_riding_vehicle_height_and_save_format() {
    let dir = tmp("ridecart");
    let h = start(flat(&dir)).unwrap();
    h.command("gamerule doMobSpawning false");
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81 && b.health.is_some()));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    // (b) 좀비가 수레를 탄다: NBT {Riding:{id:"MinecartRideable"}} — 자식이 탈것
    bot.chat("/summon Zombie 3.5 4 3.5 {Riding:{id:\"MinecartRideable\"}}");
    assert!(wait_chat(&mut bot, "commands.summon.success"), "{:?}", bot.chat);
    assert!(bot.until(3.0, |b| spawns(b).iter().any(|s| s.1 == 54)), "S0F 좀비");
    assert!(bot.until(3.0, |b| obj_spawns(b).iter().any(|s| s.1 == 10)), "S0E 수레");
    let z = spawns(&bot).iter().find(|s| s.1 == 54).unwrap().0;
    let cart = obj_spawns(&bot).iter().find(|s| s.1 == 10).unwrap().0;
    assert!(bot.until(2.0, |b| attaches(b).contains(&(z, cart))), "S1B (좀비→수레): {:?}", attaches(&bot));
    // (c) 수레 위 좀비 y = 수레 y + va.an(0) + we.am(−0.35) = 4 − 0.35 = 3.65 → S0F 116
    assert_eq!(ent_y(&bot, z), Some(((3.65f64) * 32.0).floor() as i32), "수레 위 좀비 높이");

    // 저장 → 청크 NBT: 목록에는 기수(좀비) 하나만, 그 안에 Riding = 수레
    bot.pump(0.2);
    drop(bot);
    h.save();
    std::thread::sleep(std::time::Duration::from_millis(400));
    h.stop();
    let mut regions = mc189_isrv::region::Regions::new(&dir);
    let root = regions.read(0, 0).unwrap().expect("청크 (0,0)");
    let c = root.compound("Level").expect("Level");
    let ents = c.list("Entities");
    let ids: Vec<String> = ents.iter().filter_map(|t| t.compound().map(|e| e.str("id").to_string())).collect();
    eprintln!("[수치] 저장된 청크 Entities {ids:?}");
    assert_eq!(ids, vec!["Zombie".to_string()], "탄 탈것은 목록에서 빠진다 (정품 pk.d)");
    let root = ents[0].compound().unwrap();
    let riding = root.compound("Riding").expect("기수 NBT 의 Riding (정품 pk.e)");
    assert_eq!(riding.str("id"), "MinecartRideable");
    assert_eq!(riding.list("Pos").len(), 3);

    // 다시 켜면 탄 상태가 유지된다
    let h = start(flat(&dir)).unwrap();
    h.command("gamerule doMobSpawning false");
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81 && b.health.is_some()));
    assert!(bot.until(5.0, |b| spawns(b).iter().any(|s| s.1 == 54)), "재시작 뒤 좀비: {:?}", spawns(&bot));
    assert!(bot.until(5.0, |b| obj_spawns(b).iter().any(|s| s.1 == 10)), "재시작 뒤 수레: {:?}", obj_spawns(&bot));
    let z = spawns(&bot).iter().find(|s| s.1 == 54).unwrap().0;
    let cart = obj_spawns(&bot).iter().find(|s| s.1 == 10).unwrap().0;
    assert!(bot.until(3.0, |b| attaches(b).contains(&(z, cart))), "재시작 뒤 S1B: {:?}", attaches(&bot));
    assert_eq!(ent_y(&bot, z), Some(((3.65f64) * 32.0).floor() as i32), "재시작 뒤에도 수레 위");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn horse_skeleton_height_and_boat_rider() {
    let dir = tmp("ridehorse");
    let h = start(flat(&dir)).unwrap();
    h.command("gamerule doMobSpawning false");
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81 && b.health.is_some()));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    // (c) 말 위 스켈레톤: y = 말 y + tp.an(1.6×0.75) + wa.am(−0.35) = 4 + 1.2 − 0.35 = 4.85
    bot.chat("/summon Skeleton 5.5 4 5.5 {Riding:{id:\"EntityHorse\"}}");
    assert!(wait_chat(&mut bot, "commands.summon.success"), "{:?}", bot.chat);
    assert!(bot.until(3.0, |b| spawns(b).iter().any(|s| s.1 == 51) && spawns(b).iter().any(|s| s.1 == 100)), "S0F 스켈레톤·말: {:?}", spawns(&bot));
    let sk = spawns(&bot).iter().find(|s| s.1 == 51).unwrap().0;
    let horse = spawns(&bot).iter().find(|s| s.1 == 100).unwrap().0;
    assert!(bot.until(2.0, |b| attaches(b).contains(&(sk, horse))), "S1B (스켈레톤→말): {:?}", attaches(&bot));
    assert_eq!(ent_y(&bot, sk), Some((4.85f64 * 32.0).floor() as i32), "말 위 스켈레톤 높이");

    // (c) 보트 위 좀비: y = 보트 y + ux.an(−0.3) + we.am(−0.35) = 4 − 0.65 = 3.35
    bot.chat("/summon Zombie 8.5 4 8.5 {Riding:{id:\"Boat\"}}");
    assert!(wait_chat(&mut bot, "commands.summon.success"), "{:?}", bot.chat);
    assert!(bot.until(3.0, |b| obj_spawns(b).iter().any(|s| s.1 == 1) && spawns(b).iter().any(|s| s.1 == 54)), "S0E 보트·S0F 좀비");
    let boat = obj_spawns(&bot).iter().find(|s| s.1 == 1).unwrap().0;
    let z = spawns(&bot).iter().filter(|s| s.1 == 54).map(|s| s.0).next_back().unwrap();
    assert!(bot.until(2.0, |b| attaches(b).contains(&(z, boat))), "S1B (좀비→보트): {:?}", attaches(&bot));
    let y = ent_y(&bot, z).unwrap();
    // 보트가 아직 물에 안 떠 땅에 내려앉는 중이면 y 가 조금 다를 수 있다 — 0.05 칸 안
    assert!((y as f64 - 3.35 * 32.0).abs() <= 2.0, "보트 위 좀비 높이 {y} (기대 {})", 3.35 * 32.0);

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn player_riding_survives_reconnect() {
    let dir = tmp("rideplayer");
    let h = start(flat(&dir)).unwrap();
    h.command("gamerule doMobSpawning false");
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81 && b.health.is_some()));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    bot.chat("/summon MinecartRideable 1.5 4 1.5");
    assert!(wait_chat(&mut bot, "commands.summon.success"), "{:?}", bot.chat);
    assert!(bot.until(3.0, |b| obj_spawns(b).iter().any(|s| s.1 == 10)), "S0E 수레");
    let cart = obj_spawns(&bot).iter().find(|s| s.1 == 10).unwrap().0;
    // C02 우클릭으로 탄다
    let mut o = mc189_isrv::proto::Out::id(0x02);
    o.varint(cart).varint(0);
    bot.send(o);
    let peid = bot.eid;
    assert!(bot.until(2.0, |b| attaches(b).contains(&(peid, cart))), "S1B (플레이어→수레): {:?}", attaches(&bot));
    bot.pump(0.3);
    drop(bot);
    h.save();
    std::thread::sleep(std::time::Duration::from_millis(400));
    h.stop();

    // 정품 lx.a 98-104: playerdata 의 Riding 으로 탈것을 다시 만들어 태운다
    let h = start(flat(&dir)).unwrap();
    h.command("gamerule doMobSpawning false");
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81 && b.health.is_some()));
    assert!(bot.until(5.0, |b| obj_spawns(b).iter().any(|s| s.1 == 10)), "재접속 뒤 수레: {:?}", obj_spawns(&bot));
    let cart = obj_spawns(&bot).iter().find(|s| s.1 == 10).unwrap().0;
    let peid = bot.eid;
    assert!(bot.until(3.0, |b| attaches(b).contains(&(peid, cart))), "재접속 뒤 S1B: {:?}", attaches(&bot));
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
