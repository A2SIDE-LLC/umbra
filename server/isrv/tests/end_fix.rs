//! 헤드리스 시험 (endfix): 엔드 자연 스폰(엔더맨)·저장 뒤 다시 켜기, 드래곤 부위 C02 피해,
//! 엔더 수정 파괴(S27 폭발 6·S13·random.explode 소리).
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::{Buf, Item, Out};
use mc189_isrv::{start, NewWorld, Options};
use std::time::Duration;

fn opts(dir: &std::path::Path, view: i32) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "엔드픽스".into(), seed: 12345, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: true, difficulty: 2 });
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

/// S18 의 마지막 (x, y, z, yaw 도)
fn last_pose(bot: &Bot, eid: i32) -> Option<(f64, f64, f64, f32)> {
    bot.log
        .iter()
        .filter(|p| p[0] == 0x18)
        .filter_map(|p| {
            let mut b = Buf::new(&p[1..]);
            if b.varint().ok()? != eid {
                return None;
            }
            let (x, y, z) = (b.i32().ok()? as f64 / 32.0, b.i32().ok()? as f64 / 32.0, b.i32().ok()? as f64 / 32.0);
            let yaw = b.i8().ok()? as f32 * 360.0 / 256.0;
            Some((x, y, z, yaw))
        })
        .last()
}

/// S1C 메타데이터에서 (eid, 인덱스) float 값
fn meta_float(bot: &Bot, eid: i32, want: u8) -> Option<f32> {
    let mut out = None;
    for p in bot.log.iter().filter(|p| p[0] == 0x1C) {
        let mut r = Buf::new(&p[1..]);
        if r.varint().ok()? != eid {
            continue;
        }
        loop {
            let k = r.u8().ok()?;
            if k == 0x7F {
                break;
            }
            let ty = k >> 5;
            let idx = k & 0x1F;
            match ty {
                0 => {
                    r.i8().ok()?;
                }
                1 => {
                    r.i16().ok()?;
                }
                2 => {
                    r.i32().ok()?;
                }
                3 => {
                    let v = r.f32().ok()?;
                    if idx == want {
                        out = Some(v);
                    }
                }
                4 => {
                    r.string(32767).ok()?;
                }
                5 => {
                    let (x, y, z) = (r.i32().ok()?, r.i32().ok()?, r.i32().ok()?);
                    let _ = (x, y, z);
                }
                6 => {
                    let (x, y, z) = (r.f32().ok()?, r.f32().ok()?, r.f32().ok()?);
                    let _ = (x, y, z);
                }
                _ => return out,
            }
        }
    }
    out
}

fn statuses(bot: &Bot, eid: i32) -> Vec<i8> {
    bot.log
        .iter()
        .filter(|p| p[0] == 0x1A)
        .filter_map(|p| {
            let mut r = Buf::new(&p[1..]);
            (r.i32().ok()? == eid).then(|| r.i8().ok())?
        })
        .collect()
}

fn into_end(bot: &mut Bot) {
    assert!(bot.until(10.0, |b| !b.chunks.is_empty() && b.pos != (0.0, 0.0, 0.0)), "입장");
    let joined = bot.log.iter().find(|p| p[0] == 0x01).cloned().unwrap();
    if joined[6] as i8 != 1 {
        bot.chat("/tp 0 80 0 the_end");
        assert!(bot.until(10.0, |b| b.log.iter().any(|p| p[0] == 0x07)), "엔드로");
    }
    bot.pump(1.0);
    let (x, y, z) = bot.pos;
    bot.moveto(x, y, z, false);
}

/// `at` 으로 C04 이동을 보낸 **같은 틱**에 `deid + off` 에 C02 ATTACK (드래곤이 빨라서 /tp 왕복은 놓친다).
/// 돌려주는 값 = 드래곤 체력 감소 (회복 +1 이 같은 창에 끼면 작아진다)
fn attack_part(bot: &mut Bot, deid: i32, off: i32, at: Option<(f64, f64, f64)>) -> f32 {
    let (x, y, z) = at.unwrap_or_else(|| {
        let p = last_pose(bot, deid).expect("드래곤 S18");
        (p.0, p.1, p.2)
    });
    bot.moveto(x, y, z, true);
    let before = meta_float(bot, deid, 6).unwrap_or(200.0);
    let mut o = Out::id(0x02);
    o.varint(deid + off).varint(1);
    bot.send(o);
    bot.until(1.5, |b| meta_float(b, deid, 6).is_some_and(|h| (h - before).abs() > 1e-3));
    let after = meta_float(bot, deid, 6).unwrap_or(before);
    before - after
}

#[test]
fn endermen_spawn_in_the_end() {
    let dir = tmp("endfix-spawn");
    let h = start(opts(&dir, 8)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    into_end(&mut bot);
    bot.pump(12.0);
    let e = mobs_of(&bot, 58);
    let kinds: Vec<u8> = bot
        .log
        .iter()
        .filter(|p| p[0] == 0x0F)
        .map(|p| {
            let mut b = Buf::new(&p[1..]);
            let _ = b.varint().unwrap();
            b.u8().unwrap()
        })
        .collect();
    eprintln!("[수치] 엔드 12초 자연 스폰 엔더맨 {} / 전체 종류 {:?}", e.len(), kinds);
    assert!(!e.is_empty(), "엔드에 엔더맨이 자연 스폰돼야 한다");
    // 정품 BiomeGenEnd: 엔드 자연 스폰은 엔더맨뿐 (드래곤은 생성기 장식)
    assert!(kinds.iter().all(|&k| k == 58 || k == 63), "엔드에는 엔더맨(과 드래곤)만: {kinds:?}");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn endermen_come_back_after_restart() {
    let dir = tmp("endfix-reload");
    let h = start(opts(&dir, 8)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    into_end(&mut bot);
    assert!(bot.until(15.0, |b| mobs_of(b, 58).len() >= 3), "엔더맨 스폰");
    let n = mobs_of(&bot, 58).len();
    eprintln!("[수치] 저장 전 엔더맨 {n}");
    drop(bot);
    h.save();
    std::thread::sleep(Duration::from_millis(300));
    h.stop();
    // 다시 켜고 엔드로 → 저장된 엔더맨이 청크 Entities 에서 돌아와야 한다
    let h = start(opts(&dir, 8)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    into_end(&mut bot);
    assert!(bot.until(5.0, |b| mobs_of(b, 58).len() >= 3), "다시 켠 뒤 저장된 엔더맨");
    eprintln!("[수치] 다시 켠 뒤 엔더맨 {}", mobs_of(&bot, 58).len());
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dragon_parts_take_c02_body_does_not() {
    let dir = tmp("endfix-parts");
    let h = start(opts(&dir, 8)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    into_end(&mut bot);
    // 다이아 칼 (1 + 7 = 7.0? attack_damage(276) = 7.0) — 크리에이티브라 치명타 없음
    bot.creative_slot(36, Some(Item::new(276, 1, 0)));
    bot.pump(0.2);
    assert!(bot.until(20.0, |b| !mobs_of(b, 63).is_empty()), "드래곤 S0F 63");
    let deid = mobs_of(&bot, 63)[0].0;
    assert!(bot.until(3.0, |b| last_pose(b, deid).is_some()), "드래곤 S18");

    // 1) 본체 eid (ug.ad() = false) 로 C02 → 피해·맞음 상태 없음
    let n0 = statuses(&bot, deid).len();
    let _ = attack_part(&mut bot, deid, 0, None);
    bot.pump(0.5);
    assert_eq!(statuses(&bot, deid).len(), n0, "본체는 맞지 않는다");

    // 2) 몸 부위 (드래곤 eid+2) → 피해/4+1 = 7/4+1 = 2.75. 회복(+1)이 같은 창에 끼면 값이 작아지므로
    //    깨끗한 창이 나올 때까지 몇 번 다시 잰다 (정확히 2.75 가 나와야 통과)
    let mut got = None;
    for _ in 0..6 {
        let d = attack_part(&mut bot, deid, 2, None);
        eprintln!("[수치] 몸 부위 C02 피해 {d}");
        if (d - 3.0).abs() < 1e-3 {
            got = Some(d);
            break;
        }
        bot.pump(1.5);
    }
    assert_eq!(got, Some(3.0), "몸 부위 = 피해/4+1 (다이아 칼 8 → 8/4+1)");

    // 3) 머리 부위 (드래곤 eid+1) → 피해 그대로 7. 머리는 드래곤 앞 5.5칸이라 그 쪽으로 텔레포트
    let mut got = None;
    for _ in 0..6 {
        let (x, y, z, yaw) = last_pose(&bot, deid).unwrap();
        let r = (yaw as f64).to_radians();
        let at = (x + r.sin() * 5.5, y + 1.0, z - r.cos() * 5.5);
        let d = attack_part(&mut bot, deid, 1, Some(at));
        eprintln!("[수치] 머리 부위 C02 피해 {d}");
        if (d - 8.0).abs() < 1e-3 {
            got = Some(d);
            break;
        }
        bot.pump(1.5);
    }
    assert_eq!(got, Some(8.0), "머리 부위 = 피해 그대로 (다이아 칼 8)");

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn crystal_break_sends_explosion_destroy_and_sound() {
    let dir = tmp("endfix-crystal");
    let h = start(opts(&dir, 8)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    into_end(&mut bot);
    assert!(bot.until(15.0, |b| !objects_of(b, 51).is_empty()), "엔더 수정 S0E 51");
    let (ceid, cx, cy, cz) = objects_of(&bot, 51)[0];
    // 발밑 칸은 불 (uf.t_)
    assert!(bot.until(3.0, |b| b.block(cx.floor() as i32, cy.floor() as i32, cz.floor() as i32).map(|s| s >> 4) == Some(51)), "수정 발밑 불");
    let n27 = bot.log.iter().filter(|p| p[0] == 0x27).count();
    bot.chat(&format!("/tp {} {} {}", cx, cy, cz + 2.5));
    bot.pump(0.5);
    bot.moveto(cx, cy, cz + 2.5, true);
    bot.pump(0.2);
    let mut o = Out::id(0x02);
    o.varint(ceid).varint(1);
    bot.send(o);
    assert!(bot.until(3.0, |b| b.destroyed.contains(&ceid)), "S13 수정 사라짐");
    bot.pump(0.5);
    // S27: 폭발 6.0, 부순 블록 목록이 있다 (isSmoking), 플레이어 밀기
    let boom = bot.log.iter().filter(|p| p[0] == 0x27).nth(n27).map(|p| {
        let mut q = Buf::new(&p[1..]);
        let (x, y, z) = (q.f32().unwrap(), q.f32().unwrap(), q.f32().unwrap());
        let r = q.f32().unwrap();
        let n = q.i32().unwrap();
        (x, y, z, r, n)
    });
    let (bx, by, bz, r, n) = boom.expect("S27 폭발");
    eprintln!("[수치] S27 폭발 ({bx},{by},{bz}) 반경 {r} 블록 {n}");
    assert_eq!(r, 6.0, "폭발 6.0");
    assert!(n > 0, "부순 블록 목록");
    // random.explode 소리 (S29)
    let sound = bot.log.iter().any(|p| {
        if p[0] != 0x29 {
            return false;
        }
        let mut q = Buf::new(&p[1..]);
        q.string(32767).map(|s| s == "random.explode").unwrap_or(false)
    });
    assert!(sound, "random.explode 소리");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
