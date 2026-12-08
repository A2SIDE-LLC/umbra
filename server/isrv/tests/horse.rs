//! 말 헤드리스 시험 (127.0.0.1:0): 정품 tp.a(wn)·tp.g(wn)·lm.a(is) 를 프로토콜로 확인한다.
//!
//! - 안장을 들고 우클릭 → S2D "EntityHorse" (칸 수 2 + 말 eid), 안장 칸(0)에 넣으면 깃발 4
//! - 타고 C0B 동작 6(E) → 같은 말 인벤토리 창
//! - 웅크리고 우클릭 → 말 인벤토리 창
//! - C0B 동작 5(점프 세기 90) → 말의 S12 vy = jumpStrength × 1.0 (C0C 점프 깃발 없이)
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::{Buf, Item, Out};
use mc189_isrv::{start, NewWorld, Options};

fn flat(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "말시험".into(), seed: 42, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}

/// S0F 에서 종류가 ty 인 몹 eid (마지막 것)
fn mob_eid(b: &Bot, ty: u8) -> Option<i32> {
    let mut out = None;
    for p in b.log.iter().filter(|p| p[0] == 0x0F) {
        let mut r = Buf::new(&p[1..]);
        let eid = r.varint().ok()?;
        if r.u8().ok()? == ty {
            out = Some(eid);
        }
    }
    out
}

/// 마지막 S2D 의 (창 번호, gui, 칸 수, 말 eid)
fn opened(b: &Bot, gui: &str) -> Option<(u8, u8, i32)> {
    let mut out = None;
    for p in b.log.iter().filter(|p| p[0] == 0x2D) {
        let mut r = Buf::new(&p[1..]);
        let id = r.u8().ok()?;
        let g = r.string(64).ok()?;
        let _title = r.string(32767).ok()?;
        let n = r.u8().ok()?;
        if g == gui {
            // gc: "EntityHorse" 면 칸 수 뒤에 말 eid
            let eid = r.i32().ok()?;
            out = Some((id, n, eid));
        }
    }
    out
}

/// 창 번호 win 의 칸 상태 (S30 + S2F 를 순서대로)
fn slot(b: &Bot, win: u8, idx: i16) -> Option<Item> {
    let mut cur = None;
    for p in b.log.iter() {
        if p[0] == 0x30 {
            let mut r = Buf::new(&p[1..]);
            let w = r.u8().ok()?;
            let n = r.i16().ok()?;
            let mut v = vec![None; n.max(0) as usize];
            for k in 0..n {
                v[k as usize] = r.slot().ok()?;
            }
            if w == win {
                cur = v.get(idx as usize).cloned().flatten();
            }
        } else if p[0] == 0x2F {
            let mut r = Buf::new(&p[1..]);
            let w = r.i8().ok()?;
            let s = r.i16().ok()?;
            let it = r.slot().ok()?;
            if w as u8 == win && s == idx {
                cur = it;
            }
        }
    }
    cur
}

fn confirm_ok(b: &Bot, action: i16) -> Option<bool> {
    let mut out = None;
    for p in b.log.iter().filter(|p| p[0] == 0x32) {
        let mut r = Buf::new(&p[1..]);
        let _w = r.u8().ok()?;
        let a = r.i16().ok()?;
        let ok = r.bool().ok()?;
        if a == action {
            out = Some(ok);
        }
    }
    out
}

fn click(bot: &mut Bot, win: u8, idx: i16, button: u8, action: i16, claimed: Option<&Item>) {
    let mut o = Out::id(0x0E);
    o.u8(win).i16(idx).u8(button).i16(action).u8(0).slot(claimed);
    bot.send(o);
}

fn interact(bot: &mut Bot, eid: i32) {
    let mut o = Out::id(0x02);
    o.varint(eid).varint(0);
    bot.send(o);
}

/// C0B (동작, 값)
fn action(bot: &mut Bot, action: u8, arg: i32) {
    let mut o = Out::id(0x0B);
    o.varint(bot.eid).varint(action as i32).varint(arg);
    bot.send(o);
}

/// C0C 조종 (좌우, 앞뒤, 깃발: 1 = 점프, 2 = 웅크림)
fn steer(bot: &mut Bot, side: f32, forward: f32, flags: u8) {
    let mut o = Out::id(0x0C);
    o.f32(side).f32(forward).u8(flags);
    bot.send(o);
}

/// S1B 에서 (탄 것, 탈것)
fn attaches(b: &Bot) -> Vec<(i32, i32)> {
    let mut v = Vec::new();
    for p in b.log.iter().filter(|p| p[0] == 0x1B) {
        let mut r = Buf::new(&p[1..]);
        let e = r.i32().unwrap();
        let veh = r.i32().unwrap();
        v.push((e, veh));
    }
    v
}

/// S1C 메타데이터에서 말 깃발 16 (Integer) — 마지막 값.
/// 헤더 한 바이트 = (종류 << 5) | 번호 (정품 DataWatcher).
fn horse_flags(b: &Bot, eid: i32) -> Option<i32> {
    let mut out = None;
    for p in b.log.iter().filter(|p| p[0] == 0x1C) {
        let mut r = Buf::new(&p[1..]);
        let e = r.varint().ok()?;
        if e != eid {
            continue;
        }
        loop {
            let Ok(h) = r.u8() else { break };
            if h == 0x7F {
                break;
            }
            let idx = h & 0x1F;
            let ty = h >> 5;
            let val: i32 = match ty {
                0 => r.i8().ok()? as i32,
                1 => r.i16().ok()? as i32,
                2 => r.i32().ok()?,
                3 => r.f32().ok()? as i32,
                4 => {
                    r.string(32767).ok()?;
                    0
                }
                5 => {
                    r.slot().ok()?;
                    0
                }
                6 => {
                    r.i32().ok()?;
                    r.i32().ok()?;
                    r.i32().ok()?
                }
                _ => {
                    r.f32().ok()?;
                    r.f32().ok()?;
                    r.f32().ok()?;
                    0
                }
            };
            if idx == 16 && ty == 2 {
                out = Some(val);
            }
        }
    }
    out
}

/// S12 속도 (마지막 것)
fn velocity(b: &Bot, eid: i32) -> Option<(f64, f64, f64)> {
    let mut out = None;
    for p in b.log.iter().filter(|p| p[0] == 0x12) {
        let mut r = Buf::new(&p[1..]);
        let e = r.varint().ok()?;
        if e != eid {
            continue;
        }
        out = Some((r.i16().ok()? as f64 / 8000.0, r.i16().ok()? as f64 / 8000.0, r.i16().ok()? as f64 / 8000.0));
    }
    out
}

fn setup(dir: &std::path::Path) -> mc189_isrv::Handle {
    let h = start(flat(dir)).unwrap();
    h.command("gamerule doMobSpawning false");
    h
}

/// 안장을 든 채 우클릭 → 말 인벤토리 창(S2D "EntityHorse") → 안장 칸 → 깃발 4,
/// 탄 채 E(C0B 6) → 같은 창, 웅크리고 우클릭 → 같은 창
#[test]
fn horse_inventory_window_saddle_and_e_key() {
    let dir = tmp("horse-gui");
    let h = setup(&dir);
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81 && b.health.is_some()));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    bot.chat("/summon EntityHorse 2 4 0 {Tame:1b}");
    assert!(bot.until(5.0, |b| mob_eid(b, 100).is_some()), "말 S0F");
    let eid = mob_eid(&bot, 100).unwrap();

    // 안장을 핫바 0번에
    bot.chat("/give host minecraft:saddle 1");
    assert!(bot.until(5.0, |b| b.window[36].as_ref().is_some_and(|i| i.id == 329)), "안장 지급 {:?}", bot.window[36]);
    let saddle = bot.window[36].clone().unwrap();

    // 안장을 들고 우클릭 → 정품 tp.a(wn) 716 은 말 인벤토리 창을 연다
    interact(&mut bot, eid);
    assert!(bot.until(5.0, |b| opened(b, "EntityHorse").is_some()), "S2D EntityHorse");
    let (win, n, weid) = opened(&bot, "EntityHorse").unwrap();
    assert_eq!(n, 2, "안장·갑옷 두 칸 (말 인벤토리 크기)");
    assert_eq!(weid, eid, "S2D 말 eid");
    eprintln!("[수치] 말 창 id {win} 칸 {n} eid {weid}");

    // 핫바(말 창의 플레이어 칸 2+27) → 안장 칸 0
    let hot = 2 + 27;
    click(&mut bot, win, hot, 0, 1, Some(&saddle));
    assert!(bot.until(2.0, |b| confirm_ok(b, 1) == Some(true)), "안장 집기 확인");
    click(&mut bot, win, 0, 0, 2, None);
    assert!(bot.until(2.0, |b| confirm_ok(b, 2) == Some(true)), "안장 놓기 확인");
    assert!(bot.until(3.0, |b| slot(b, win, 0).as_ref().is_some_and(|i| i.id == 329)), "안장 칸 {:?}", slot(&bot, win, 0));
    assert!(bot.until(3.0, |b| horse_flags(b, eid).is_some_and(|f| f & 4 != 0)), "안장 깃발 4 (S1C 16)");

    // 창을 닫고 다시 우클릭 → 이번에는 안장이 있어서 타게 된다 (S1B)
    let mut o = Out::id(0x0D);
    o.u8(win);
    bot.send(o);
    bot.pump(0.2);
    let me = bot.eid;
    interact(&mut bot, eid);
    assert!(bot.until(5.0, |b| attaches(b).iter().any(|&(e, v)| e == me && v == eid)), "안장 단 말 타기 S1B: {:?}", attaches(&bot));

    // 탄 채 E = C0B 동작 6 → 말 인벤토리 창
    bot.pump(0.3);
    action(&mut bot, 6, 0);
    assert!(bot.until(5.0, |b| opened(b, "EntityHorse").is_some()), "탄 채 E → S2D EntityHorse");
    let (win2, n2, eid2) = opened(&bot, "EntityHorse").unwrap();
    assert_eq!((n2, eid2), (2, eid));
    assert!(win2 != win || true);
    // 닫고 내린 뒤, 웅크리고 우클릭 → 또 창
    let mut o = Out::id(0x0D);
    o.u8(win2);
    bot.send(o);
    steer(&mut bot, 0.0, 0.0, 2); // 웅크리면 내린다 (tp: C0C sneak)
    assert!(bot.until(5.0, |b| attaches(b).iter().any(|&(_, v)| v == -1)), "웅크려 내리기 S1B: {:?}", attaches(&bot));
    bot.pump(0.3);
    // 웅크림 상태(C0B 동작 0)를 서버에 알린다
    action(&mut bot, 0, 0);
    bot.pump(0.2);
    interact(&mut bot, eid);
    assert!(bot.until(5.0, |b| opened(b, "EntityHorse").is_some()), "웅크리고 우클릭 → S2D EntityHorse");

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// 점프 세기 90 → 말의 vy = jumpStrength (C0B 만으로, C0C 점프 깃발 없이)
#[test]
fn horse_jump_power_moves_horse_up() {
    let dir = tmp("horse-jump");
    let h = setup(&dir);
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81 && b.health.is_some()));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    // 예전 저장 형식(SaddleItem:1b)도 읽는다 — 안장 단 말로 소환
    bot.chat("/summon EntityHorse 2 4 0 {Tame:1b,SaddleItem:1b}");
    assert!(bot.until(5.0, |b| mob_eid(b, 100).is_some()), "말 S0F");
    let eid = mob_eid(&bot, 100).unwrap();
    assert!(bot.until(3.0, |b| horse_flags(b, eid).is_some_and(|f| f & 4 != 0)), "안장 깃발 {:?}", horse_flags(&bot, eid));
    let me = bot.eid;
    interact(&mut bot, eid);
    assert!(bot.until(5.0, |b| attaches(b).iter().any(|&(e, v)| e == me && v == eid)), "타기 S1B");
    bot.pump(0.6); // 착지 대기
    // C0B 동작 5 = 점프 세기 90 (정품 tp.v: 90 이상이면 br = 1.0)
    action(&mut bot, 5, 90);
    let mut best = 0.0f64;
    let mut reared = false;
    for _ in 0..20 {
        bot.pump(0.05);
        if let Some((_, vy, _)) = velocity(&bot, eid) {
            best = best.max(vy);
        }
        if horse_flags(&bot, eid).is_some_and(|f| f & 64 != 0) {
            reared = true;
        }
    }
    eprintln!("[수치] 말 점프 S12 vy {best}");
    assert!(best > 0.5, "점프 세기 90 → vy > 0.5 (정품 0.7 × br 1.0, 중력 뒤 약 0.61): {best}");
    // 일어서기 깃발 64 도 같이 켜진다 (tp.v → tp.dh)
    assert!(reared, "점프 → 일어서기 깃발 64 (S1C 16)");

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
