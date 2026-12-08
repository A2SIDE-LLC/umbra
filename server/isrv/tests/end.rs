//! 헤드리스 시험 (rs-dim 엔드): /tp 엔드 → 청크 (0,0) 장식이 세운 드래곤 (S0F 63)·엔더 수정 (S0E 51) 보임,
//! 수정 때리기 → 폭발 (S27)·사라짐, 저장·다시 켜기 → 드래곤이 청크 Entities 에서 돌아옴.
//! 엔더의 눈 던지기 (정품 생성 세계) → S0E 72 가 가장 가까운 요새 쪽으로 날아감.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::{Buf, Item, Out};
use mc189_isrv::{start, NewWorld, Options};
use std::time::Duration;

fn opts(dir: &std::path::Path, generator: &str, view: i32) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "엔드".into(), seed: 12345, game_mode: 1, hardcore: false, cheats: true, generator: generator.into(), generator_options: String::new(), map_features: true, difficulty: 2 });
    o.view_distance = view;
    o.host = Some("host".into());
    o
}

/// S0F (몹) 중 종류 t 의 (eid, x, y, z)
fn mobs_of(bot: &Bot, t: u8) -> Vec<(i32, f64, f64, f64)> {
    bot.log
        .iter()
        .filter(|p| p[0] == 0x0F)
        .filter_map(|p| {
            let mut b = Buf::new(&p[1..]);
            let eid = b.varint().unwrap();
            (b.u8().unwrap() == t).then(|| (eid, b.i32().unwrap() as f64 / 32.0, b.i32().unwrap() as f64 / 32.0, b.i32().unwrap() as f64 / 32.0))
        })
        .collect()
}

/// S0E (물체) 중 종류 t 의 (eid, x, y, z)
fn objects_of(bot: &Bot, t: u8) -> Vec<(i32, f64, f64, f64)> {
    bot.log
        .iter()
        .filter(|p| p[0] == 0x0E)
        .filter_map(|p| {
            let mut b = Buf::new(&p[1..]);
            let eid = b.varint().unwrap();
            (b.u8().unwrap() == t).then(|| (eid, b.i32().unwrap() as f64 / 32.0, b.i32().unwrap() as f64 / 32.0, b.i32().unwrap() as f64 / 32.0))
        })
        .collect()
}

/// S18 (eid 의 절대 자리)
fn teleports(bot: &Bot, eid: i32) -> Vec<(f64, f64, f64)> {
    bot.log
        .iter()
        .filter(|p| p[0] == 0x18)
        .filter_map(|p| {
            let mut b = Buf::new(&p[1..]);
            (b.varint().unwrap() == eid).then(|| (b.i32().unwrap() as f64 / 32.0, b.i32().unwrap() as f64 / 32.0, b.i32().unwrap() as f64 / 32.0))
        })
        .collect()
}

#[test]
fn end_dragon_crystals_and_save() {
    let dir = tmp("enddragon");
    let h = start(opts(&dir, "flat", 8)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 49 && b.pos != (0.0, 0.0, 0.0)), "입장");
    bot.chat("/tp 0 80 0 the_end");
    assert!(bot.until(10.0, |b| b.log.iter().any(|p| p[0] == 0x07)), "엔드로");
    bot.pump(0.5);
    let (x, y, z) = bot.pos;
    bot.moveto(x, y, z, false);
    // 청크 (0,0) 장식 → 드래곤 (0,128,0)
    assert!(bot.until(20.0, |b| !mobs_of(b, 63).is_empty()), "드래곤 S0F 63");
    let (deid, dx, dy, dz) = mobs_of(&bot, 63)[0];
    eprintln!("[수치] 드래곤 eid {deid} 처음 자리 ({dx:.1},{dy:.1},{dz:.1})");
    assert!(dx.abs() < 20.0 && dz.abs() < 20.0 && dy > 100.0, "드래곤은 (0,128,0) 둘레에서 {:?}", (dx, dy, dz));
    // 날아다님 (S18)
    assert!(bot.until(5.0, |b| teleports(b, deid).len() >= 10), "드래곤 S18");
    let tp = teleports(&bot, deid);
    let (a, b) = (tp[0], *tp.last().unwrap());
    assert!(((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2) + (a.2 - b.2).powi(2)).sqrt() > 2.0, "움직임 {a:?} → {b:?}");
    // 엔더 수정 (기둥 꼭대기)
    assert!(bot.until(10.0, |b| !objects_of(b, 51).is_empty()), "엔더 수정 S0E 51");
    let crystals = objects_of(&bot, 51);
    eprintln!("[수치] 보인 수정 {}개, 첫 수정 {:?}", crystals.len(), crystals[0]);
    let (ceid, cx, cy, cz) = crystals[0];
    // 수정 발밑 칸 = 불 (uf.t_)
    assert!(bot.until(3.0, |b| b.block(cx.floor() as i32, cy.floor() as i32, cz.floor() as i32).map(|s| s >> 4) == Some(51)), "수정 발밑 불 {:?}", bot.block(cx.floor() as i32, cy.floor() as i32, cz.floor() as i32));
    // 옆으로 가서 때리기 → 폭발 6 (S27)·사라짐
    bot.chat(&format!("/tp {} {} {}", cx, cy, cz + 2.5));
    bot.pump(0.5);
    bot.moveto(cx, cy, cz + 2.5, false);
    bot.pump(0.2);
    let mut o = Out::id(0x02);
    o.varint(ceid).varint(1);
    bot.send(o);
    assert!(bot.until(3.0, |b| b.destroyed.contains(&ceid)), "수정 사라짐");
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x27 && {
        let mut q = Buf::new(&p[1..]);
        let _ = (q.f32().unwrap(), q.f32().unwrap(), q.f32().unwrap());
        q.f32().unwrap() == 6.0
    })), "폭발 6");

    // 저장·다시 켜기 → 엔드에서 다시 드래곤 (청크 Entities "EnderDragon")
    drop(bot);
    std::thread::sleep(Duration::from_millis(300));
    h.stop();
    assert!(dir.join("DIM1/region").read_dir().unwrap().count() >= 1, "DIM1/region");
    let h = start(opts(&dir, "flat", 8)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 30 && b.pos != (0.0, 0.0, 0.0)), "다시 입장");
    let joined = bot.log.iter().find(|p| p[0] == 0x01).unwrap().clone();
    assert_eq!(joined[6] as i8, 1, "다시 켜도 엔드");
    // 드래곤이 플레이어 둘레 160칸·시야 안에 있으면 보인다 — 다가가 기다린다
    bot.chat("/tp 0 90 0");
    assert!(bot.until(20.0, |b| !mobs_of(b, 63).is_empty()), "다시 켠 뒤 드래곤");
    eprintln!("[수치] 다시 켠 뒤 드래곤 {:?}", mobs_of(&bot, 63)[0]);
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ender_eye_flies_toward_stronghold() {
    let dir = tmp("endeye");
    let h = start(opts(&dir, "default", 3)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(30.0, |b| b.chunks.len() >= 49 && b.pos != (0.0, 0.0, 0.0)), "입장");
    let (px, py, pz) = bot.pos;
    bot.creative_slot(36, Some(Item::new(381, 16, 0)));
    // 위를 보고 (틀을 안 보게) 쓰기 (C08 면 255)
    let mut o = Out::id(0x05);
    o.f32(0.0).f32(-90.0).bool(true);
    bot.send(o);
    bot.pump(0.2);
    let mut o = Out::id(0x08);
    o.pos(-1, 255, -1).u8(255).slot(Some(&Item::new(381, 16, 0))).u8(0).u8(0).u8(0);
    bot.send(o);
    assert!(bot.until(3.0, |b| !objects_of(b, 72).is_empty()), "엔더의 눈 S0E 72");
    let (eid, ex, _, ez) = objects_of(&bot, 72)[0];
    assert!(bot.until(5.0, |b| b.destroyed.contains(&eid)), "80틱 뒤 사라짐");
    let path = teleports(&bot, eid);
    let last = *path.last().unwrap();
    // 기대: 정품 aqo.b 와 같은 isrv-worldgen 의 가장 가까운 요새
    let g = isrv_worldgen::Generator::new(12345, isrv_worldgen::WorldType::Default);
    let (tx, _, tz) = g.closest_stronghold(px.floor() as i32, py.floor() as i32, pz.floor() as i32).expect("요새");
    let (wx, wz) = (tx as f64 - ex, tz as f64 - ez);
    let (gx, gz) = (last.0 - ex, last.2 - ez);
    let cos = (wx * gx + wz * gz) / ((wx * wx + wz * wz).sqrt() * (gx * gx + gz * gz).sqrt());
    eprintln!("[수치] 요새 ({tx},{tz}), 눈 출발 ({ex:.1},{ez:.1}) → 마지막 ({:.1},{:.1},{:.1}), 방향 cos {cos:.4}, 이동 {:.1}칸", last.0, last.1, last.2, (gx * gx + gz * gz).sqrt());
    assert!(cos > 0.99, "요새 쪽 cos {cos}");
    assert!((gx * gx + gz * gz).sqrt() > 5.0, "날아감");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
