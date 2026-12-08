//! 헤드리스 시험 (rs-dim): 흑요석 틀 + 부싯돌 → 네더 포탈 → 80틱 뒤 네더 → 청크 → 저장·다시 켜기 → 같은 차원·자리,
//! 포탈 쿨다운(서 있으면 안 돌아감), 다시 들어가 겉세계 귀환, 몹이 포탈로 차원 넘기, /tp 차원 인자.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::{Buf, Item};
use mc189_isrv::{start, NewWorld, Options};
use std::time::Duration;

fn flat(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "차원".into(), seed: 12345, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: true, difficulty: 0 });
    o.view_distance = 3;
    o.host = Some("host".into());
    o
}

/// S07 Respawn 들의 (log 색인, 차원)
fn respawns(bot: &Bot) -> Vec<(usize, i32)> {
    bot.log
        .iter()
        .enumerate()
        .filter(|(_, p)| p[0] == 0x07)
        .map(|(i, p)| {
            let mut b = Buf::new(&p[1..]);
            (i, b.i32().unwrap())
        })
        .collect()
}

/// 매 틱 C03 을 보내며 (정품 클라처럼 — 포탈 세기는 플레이어 갱신마다) 조건을 기다린다. 걸린 틱 수
fn walk_until(bot: &mut Bot, max_ticks: u32, mut f: impl FnMut(&Bot) -> bool) -> Option<u32> {
    for t in 0..max_ticks {
        let (x, y, z) = bot.pos;
        bot.moveto(x, y, z, true);
        bot.pump(0.05);
        if f(bot) {
            return Some(t);
        }
    }
    None
}

#[test]
fn nether_portal_travel_save_and_return() {
    let dir = tmp("dimportal");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 49 && b.pos != (0.0, 0.0, 0.0)), "입장");
    // 흑요석 틀 (X 축, z=5): 바닥 y4 x1..4, 기둥 x1·x4 y5..7, 위 y8 x1..4 → 속 2×3
    let obs = Some(Item::new(49, 64, 0));
    bot.creative_slot(36, obs.clone());
    bot.moveto(2.5, 4.0, 3.5, true);
    bot.pump(0.2);
    for x in 1..=4 {
        bot.place(x, 3, 5, 1, obs.clone());
    }
    for y in 4..=7 {
        bot.place(1, y, 5, 1, obs.clone());
        bot.place(4, y, 5, 1, obs.clone());
    }
    bot.place(1, 8, 5, 5, obs.clone());
    bot.place(2, 8, 5, 5, obs.clone());
    assert!(bot.until(3.0, |b| b.block(3, 8, 5) == Some(49 << 4) && b.block(4, 8, 5) == Some(49 << 4) && b.block(1, 4, 5) == Some(49 << 4)), "틀");
    // 부싯돌로 바닥 위에 불 → 포탈 (aip.a Size 검사, X 축 meta 1)
    let fs = Some(Item::new(259, 1, 0));
    bot.creative_slot(37, fs.clone());
    let mut o = mc189_isrv::proto::Out::id(0x09);
    o.i16(1);
    bot.send(o);
    bot.pump(0.1);
    bot.place(2, 4, 5, 1, fs);
    assert!(bot.until(3.0, |b| (5..=7).all(|y| (2..=3).all(|x| b.block(x, y, 5) == Some((90 << 4) | 1)))), "포탈 6칸 {:?}", (bot.block(2, 5, 5), bot.block(3, 7, 5)));

    // 서바이벌로 바꿔 80틱 (wn.L) 재기
    bot.chat("/gamemode 0");
    bot.pump(0.3);
    bot.moveto(2.5, 5.0, 5.5, true);
    let t0 = h.ticks();
    let n = walk_until(&mut bot, 200, |b| respawns(b).iter().any(|r| r.1 == -1));
    let waited = h.ticks() - t0;
    assert!(n.is_some(), "네더로 안 감");
    assert!((78..=95).contains(&waited), "포탈 대기 {waited}틱 (정품 80)");
    let (si, _) = *respawns(&bot).last().unwrap();
    // S07 → 위치(S08) → 청크 순서
    assert!(bot.until(10.0, |b| b.log[si..].iter().any(|p| p[0] == 0x08) && b.log[si..].iter().filter(|p| p[0] == 0x21 || p[0] == 0x26).count() >= 10), "네더 청크");
    let first_pos = bot.log[si..].iter().position(|p| p[0] == 0x08).unwrap();
    let first_chunk = bot.log[si..].iter().position(|p| p[0] == 0x21 || p[0] == 0x26).unwrap();
    assert!(first_pos < first_chunk, "S07 → S08 → 청크 ({first_pos} < {first_chunk})");
    bot.pump(1.0);
    let (nx, ny, nz) = bot.pos;
    // Teleporter: 겉 (2.5,5.5)/8 둘레 128 안에 포탈이 없으니 새로 만든다 → 발밑이 포탈 블록
    assert!(nx.abs() < 40.0 && nz.abs() < 40.0, "네더 도착 {:?}", bot.pos);
    let at = bot.block(nx.floor() as i32, ny.floor() as i32, nz.floor() as i32);
    assert_eq!(at.map(|s| s >> 4), Some(90), "도착 자리 포탈 {at:?} at {:?}", bot.pos);
    let rack = bot.chunks.get(&((nx.floor() as i32) >> 4, (nz.floor() as i32) >> 4)).map(|c| c.iter().filter(|&&s| s >> 4 == 87).count()).unwrap_or(0);
    assert!(rack > 5000, "네더랙 {rack}");
    eprintln!("[수치] 포탈 대기 {waited}틱, 네더 도착 {:?}, 그 청크 네더랙 {rack}칸", bot.pos);

    // 포탈 위에 서 있으면 쿨다운이 계속 다시 걸려 안 돌아간다 (pk.d setPortal: timeUntilPortal>0 이면 다시 cooldown)
    let before = respawns(&bot).len();
    walk_until(&mut bot, 120, |_| false);
    assert_eq!(respawns(&bot).len(), before, "서 있는데 돌아감");

    // 몹도 포탈을 지난다: 네더 포탈에 돼지 → 겉세계로 (S13 으로 사라짐)
    bot.chat(&format!("/summon Pig {} {} {}", nx, ny, nz));
    assert!(bot.until(3.0, |b| !b.spawned.is_empty() || b.log.iter().any(|p| p[0] == 0x0F)), "돼지 보임");
    let pig = bot.log.iter().rev().find(|p| p[0] == 0x0F).map(|p| Buf::new(&p[1..]).varint().unwrap()).unwrap();
    assert!(bot.until(3.0, |b| b.destroyed.contains(&pig)), "돼지가 포탈로 사라져야");

    // 저장 → 끄기 → 다시 켜기: 같은 차원(S01 dim -1)·같은 자리
    drop(bot);
    std::thread::sleep(Duration::from_millis(300));
    h.stop();
    assert!(dir.join("DIM-1/region").read_dir().unwrap().count() >= 1, "DIM-1/region 저장");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 30 && b.pos != (0.0, 0.0, 0.0)), "다시 입장");
    let joined = bot.log.iter().find(|p| p[0] == 0x01).unwrap().clone();
    assert_eq!(joined[6] as i8, -1, "다시 켜도 네더");
    assert!((bot.pos.0 - nx).abs() < 1e-6 && (bot.pos.2 - nz).abs() < 1e-6, "저장된 자리 {:?} vs {:?}", bot.pos, (nx, ny, nz));
    let at2 = bot.block(nx.floor() as i32, ny.floor() as i32, nz.floor() as i32);
    assert_eq!(at2.map(|s| s >> 4), Some(90), "저장된 네더 포탈");

    // 포탈에서 나왔다가 다시 들어가면 겉세계로 (가장 가까운 포탈 = 처음 만든 틀)
    bot.moveto(nx + 3.0, ny, nz, true);
    walk_until(&mut bot, 30, |_| false);
    bot.moveto(nx, ny, nz, true);
    let t0 = h.ticks();
    assert!(walk_until(&mut bot, 200, |b| respawns(b).iter().any(|r| r.1 == 0)).is_some(), "겉세계로 안 돌아옴");
    let back = h.ticks() - t0;
    bot.pump(1.0);
    let (ox, oy, oz) = bot.pos;
    assert!((1.0..=4.5).contains(&ox) && (5.0..=6.0).contains(&oz) && (5.0..7.0).contains(&oy), "처음 포탈로 돌아와야 {:?}", bot.pos);
    // 돼지가 겉세계 포탈 옆에 있어야
    let pig_type = |p: &Vec<u8>| p[0] == 0x0F && {
        let mut b = Buf::new(&p[1..]);
        b.varint().unwrap();
        b.u8().unwrap() == 90
    };
    assert!(bot.until(3.0, |b| b.log.iter().any(pig_type)), "겉세계에서 돼지");
    eprintln!("[수치] 귀환 대기 {back}틱, 겉세계 도착 {:?}", bot.pos);

    // /tp 차원 인자
    bot.chat("/tp 0 80 0 the_end");
    assert!(bot.until(5.0, |b| respawns(b).iter().any(|r| r.1 == 1)), "/tp 엔드");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// 몹이 살아 있으려면 평화로움이 아니어야 한다 (난이도 2)
fn flat_hard(dir: &std::path::Path) -> Options {
    let mut o = flat(dir);
    if let Some(w) = o.create.as_mut() {
        w.difficulty = 2;
    }
    o
}

/// S0F (0x0F) 스폰 패킷의 (eid, 종류)
fn spawn_types(bot: &Bot) -> Vec<(i32, u8)> {
    bot.log
        .iter()
        .filter(|p| p[0] == 0x0F)
        .map(|p| {
            let mut b = Buf::new(&p[1..]);
            (b.varint().unwrap(), b.u8().unwrap())
        })
        .collect()
}

/// S0E (0x0E) 화염구 패킷의 종류 (63 큰 것·64 작은 것)
fn fireball_types(bot: &Bot) -> Vec<u8> {
    bot.log
        .iter()
        .filter(|p| p[0] == 0x0E)
        .map(|p| {
            let mut b = Buf::new(&p[1..]);
            b.varint().unwrap();
            b.u8().unwrap()
        })
        .collect()
}

/// 네더에서 /summon 한 몹이 S0F 종류 57·56·61·62 로 보이고, 가스트·블레이즈가 S0E 63·64 를 쏜다.
#[test]
fn nether_mobs_spawn_packets_and_fireballs() {
    let dir = tmp("nethermobs");
    let h = start(flat_hard(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 49 && b.pos != (0.0, 0.0, 0.0)), "입장");
    bot.chat("/tp 0 100 0 nether");
    assert!(bot.until(5.0, |b| respawns(b).iter().any(|r| r.1 == -1)), "/tp 네더");
    bot.pump(1.0);
    // y70 에 돌판, 그 위 10칸을 공기로 비운다 (가스트가 플레이어를 봐야 화염구를 쏜다)
    bot.chat("/fill -3 70 -3 13 70 13 stone");
    bot.chat("/fill -3 71 -3 13 80 13 air");
    bot.chat("/tp 0 71 0 nether");
    bot.chat("/gamemode 0");
    bot.pump(0.5);
    for (name, x, z) in [("PigZombie", 2, 2), ("Ghast", 10, 10), ("Blaze", 9, -2), ("LavaSlime", -2, -2)] {
        bot.chat(&format!("/summon {name} {x} 71 {z}"));
    }
    let want = [57u8, 56, 61, 62];
    assert!(
        bot.until(6.0, |b| {
            let s = spawn_types(b);
            want.iter().all(|t| s.iter().any(|&(_, ty)| ty == *t))
        }),
        "네더 몹 S0F 종류 {:?}",
        spawn_types(&bot)
    );
    let s = spawn_types(&bot);
    eprintln!("[수치] 네더 /summon S0F 종류 {:?}", s.iter().map(|x| x.1).collect::<Vec<_>>());
    // 가스트는 대상 찾은 뒤 20틱, 블레이즈는 60틱 뒤에 쏜다. S0E 63(큰 화염구)·64(작은 화염구) 가 보여야.
    assert!(
        bot.until(10.0, |b| {
            let f = fireball_types(b);
            f.contains(&63) && f.contains(&64)
        }),
        "화염구 S0E 63/64 {:?} log {:?}",
        fireball_types(&bot),
        bot.log.iter().filter(|p| p[0] == 0x0E).count()
    );
    eprintln!("[수치] 화염구 S0E 종류 {:?}", fireball_types(&bot));
    // 위더 스켈레톤은 Skeleton(51) 으로 나가고 NBT SkeletonType=1 이 클라를 위더로 그린다
    bot.chat("/summon Skeleton 2 90 2");
    assert!(bot.until(3.0, |b| spawn_types(b).iter().any(|&(_, ty)| ty == 51)), "스켈레톤 S0F 51");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// 흑요석 틀 (X 축, z=5) + 부싯돌 → 포탈 x2..3 y5..7
fn build_portal(bot: &mut Bot) {
    let obs = Some(Item::new(49, 64, 0));
    bot.creative_slot(36, obs.clone());
    bot.moveto(2.5, 4.0, 3.5, true);
    bot.pump(0.2);
    for x in 1..=4 {
        bot.place(x, 3, 5, 1, obs.clone());
    }
    for y in 4..=7 {
        bot.place(1, y, 5, 1, obs.clone());
        bot.place(4, y, 5, 1, obs.clone());
    }
    bot.place(1, 8, 5, 5, obs.clone());
    bot.place(2, 8, 5, 5, obs.clone());
    assert!(bot.until(3.0, |b| b.block(3, 8, 5) == Some(49 << 4) && b.block(4, 8, 5) == Some(49 << 4) && b.block(1, 4, 5) == Some(49 << 4)), "틀");
    let fs = Some(Item::new(259, 1, 0));
    bot.creative_slot(37, fs.clone());
    let mut o = mc189_isrv::proto::Out::id(0x09);
    o.i16(1);
    bot.send(o);
    bot.pump(0.1);
    bot.place(2, 4, 5, 1, fs);
    assert!(bot.until(3.0, |b| (5..=7).all(|y| (2..=3).all(|x| b.block(x, y, 5) == Some((90 << 4) | 1)))), "포탈");
}

/// S0E 의 (eid, 종류, 데이터)
fn objects(bot: &Bot) -> Vec<(i32, u8, i32)> {
    bot.log
        .iter()
        .filter(|p| p[0] == 0x0E)
        .map(|p| {
            let mut b = Buf::new(&p[1..]);
            let eid = b.varint().unwrap();
            let ty = b.u8().unwrap();
            let _ = (b.i32(), b.i32(), b.i32(), b.u8(), b.u8());
            (eid, ty, b.i32().unwrap())
        })
        .collect()
}

#[test]
fn minecart_and_boat_cross_nether_portal() {
    let dir = tmp("dimvehicle");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 49 && b.pos != (0.0, 0.0, 0.0)), "입장");
    build_portal(&mut bot);
    // /summon 으로 수레·보트를 포탈 속에 (pk.K L() = 0: 다음 틱에 바로 넘어간다)
    bot.chat("/summon MinecartChest 2.5 5 5.5 {Items:[{Slot:0b,id:\"minecraft:diamond\",Count:3b}]}");
    assert!(bot.until(3.0, |b| objects(b).iter().any(|o| o.1 == 10 && o.2 == 1)), "상자 수레 S0E: {:?}", bot.chat);
    let cart = objects(&bot).iter().find(|o| o.1 == 10 && o.2 == 1).unwrap().0;
    assert!(bot.until(3.0, |b| b.destroyed.contains(&cart)), "수레가 포탈로 사라져야");
    bot.chat("/summon Boat 3.5 5 5.5");
    assert!(bot.until(3.0, |b| objects(b).iter().any(|o| o.1 == 1)), "보트 S0E");
    let boat = objects(&bot).iter().find(|o| o.1 == 1).unwrap().0;
    assert!(bot.until(3.0, |b| b.destroyed.contains(&boat)), "보트가 포탈로 사라져야");
    // 네더로 가면 둘 다 있고, 상자 수레는 짐을 그대로 들고 왔다 (pk.n copyDataFromOld)
    let seen = objects(&bot).len();
    bot.chat("/tp 0 80 0 the_nether");
    assert!(bot.until(5.0, |b| respawns(b).iter().any(|r| r.1 == -1)), "/tp 네더");
    assert!(bot.until(5.0, |b| {
        let o = objects(b);
        o[seen..].iter().any(|o| o.1 == 10 && o.2 == 1) && o[seen..].iter().any(|o| o.1 == 1)
    }), "네더에 수레·보트: {:?}", &objects(&bot)[seen..]);
    drop(bot);
    std::thread::sleep(Duration::from_millis(300));
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
