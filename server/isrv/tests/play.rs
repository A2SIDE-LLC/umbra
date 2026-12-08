//! 헤드리스 시험: 러스트 내장서버를 임의 포트(127.0.0.1:0)에 띄우고 프로토콜 클라로 붙는다.
mod common;
use common::{status, tmp, Bot};
use mc189_isrv::proto::Item;
use mc189_isrv::{start, NewWorld, Options};
use std::time::{Duration, Instant};

fn flat(dir: &std::path::Path, mode: i32) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "시험".into(), seed: 42, game_mode: mode, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}

#[test]
fn status_login_chunks_build_break_persist() {
    let dir = tmp("basic");
    let t0 = Instant::now();
    let h = start(flat(&dir, 0)).unwrap();
    let started = t0.elapsed();
    assert_ne!(h.port, 0);
    let s = status(h.port);
    assert!(s.contains("\"protocol\":47"), "{s}");
    let mut bot = Bot::join(h.port, "host");
    // 입장 → 청크 (시야 4 → 9×9 = 81)
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81), "청크 {}개", bot.chunks.len());
    let join_time = t0.elapsed();
    assert!(bot.has(0x01) && bot.has(0x05) && bot.has(0x08) && bot.has(0x39) && bot.has(0x30), "입장 패킷");
    // 평지: y0 기반암, y1..2 흙, y3 잔디
    assert_eq!(bot.block(5, 0, 5), Some(7 << 4));
    assert_eq!(bot.block(5, 3, 5), Some(2 << 4));
    assert_eq!(bot.block(5, 4, 5), Some(0));
    assert!((bot.pos.1 - 4.0).abs() < 1e-9, "스폰 높이 {:?}", bot.pos);
    // 크리에이티브로 바꾸고 놓기/부수기
    bot.chat("/gamemode 1");
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x2B && p.len() >= 6)));
    bot.creative_slot(36, Some(Item::new(1, 64, 0)));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    bot.place(2, 3, 2, 1, Some(Item::new(1, 64, 0)));
    assert!(bot.until(3.0, |b| b.block(2, 4, 2) == Some(1 << 4)), "돌 놓기");
    bot.place(3, 3, 2, 1, Some(Item::new(1, 64, 0)));
    assert!(bot.until(3.0, |b| b.block(3, 4, 2) == Some(1 << 4)));
    bot.dig(0, 3, 4, 2);
    assert!(bot.until(3.0, |b| b.block(3, 4, 2) == Some(0)), "크리에이티브 부수기");
    // 양털(색) 놓기: 하위 종류 손상값이 메타로
    bot.creative_slot(37, Some(Item::new(35, 1, 14)));
    let mut o = mc189_isrv::proto::Out::id(0x09);
    o.i16(1);
    bot.send(o);
    bot.pump(0.1);
    bot.place(4, 3, 4, 1, Some(Item::new(35, 1, 14)));
    assert!(bot.until(3.0, |b| b.block(4, 4, 4) == Some((35 << 4) | 14)), "빨간 양털");
    // 시간 명령
    bot.chat("/time set 6000");
    assert!(bot.until(3.0, |b| b.time.is_some_and(|(_, d)| (6000..6100).contains(&d))), "시간 {:?}", bot.time);
    // 이동하고 나가기 → 저장
    bot.moveto(1.5, 4.0, 1.5, true);
    bot.pump(0.3);
    drop(bot);
    std::thread::sleep(Duration::from_millis(200));
    h.stop();
    assert!(dir.join("level.dat").exists() && dir.join("region/r.0.0.mca").exists());
    assert!(dir.join("playerdata").read_dir().unwrap().count() == 1);
    // 다시 열기: 블록·위치·게임 모드가 남아 있어야
    let h = start(flat(&dir, 0)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81 && b.pos != (0.0, 0.0, 0.0)));
    assert_eq!(bot.block(2, 4, 2), Some(1 << 4), "저장된 돌");
    assert_eq!(bot.block(3, 4, 2), Some(0));
    assert_eq!(bot.block(4, 4, 4), Some((35 << 4) | 14));
    assert!((bot.pos.0 - 1.5).abs() < 1e-9 && (bot.pos.2 - 1.5).abs() < 1e-9, "저장된 위치 {:?}", bot.pos);
    let joined = bot.log.iter().find(|p| p[0] == 0x01).unwrap().clone();
    assert_eq!(joined[5], 1, "저장된 게임 모드 = 크리에이티브");
    assert_eq!(bot.window[37], Some(Item::new(35, 1, 14)), "저장된 인벤토리");
    eprintln!("[수치] 서버 시작 {:?}, 첫 접속~81청크 {:?}", started, join_time);
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pause_really_stops_ticks_without_catch_up() {
    let dir = tmp("pause");
    let h = start(flat(&dir, 1)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    std::thread::sleep(Duration::from_millis(300));
    let saves = h.saves();
    h.set_paused(true);
    let until = Instant::now() + Duration::from_secs(10);
    while h.saves() == saves && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(h.saves() > saves, "멈출 때 저장");
    std::thread::sleep(Duration::from_millis(60));
    let t1 = h.ticks();
    std::thread::sleep(Duration::from_millis(1000));
    let t2 = h.ticks();
    assert_eq!(t1, t2, "일시정지 중 틱 0");
    // 멈춘 동안 클라는 아무 패킷도 못 받는다 (시간·킵얼라이브 없음)
    let before = bot.log.len();
    bot.pump(0.5);
    let during: Vec<u8> = bot.log[before..].iter().map(|p| p[0]).collect();
    assert!(during.iter().all(|&id| id != 0x03 && id != 0x00), "멈춘 동안 받은 패킷 {during:?}");
    h.set_paused(false);
    std::thread::sleep(Duration::from_millis(500));
    let t3 = h.ticks();
    // 따라잡기 없음: 0.5초 = 약 10틱 (멈춘 1.5초 만큼 30틱이 더 돌면 실패)
    assert!((t3 - t2) <= 14 && (t3 - t2) >= 6, "풀린 뒤 0.5초 틱 수 {}", t3 - t2);
    eprintln!("[수치] 일시정지 1.0초 동안 틱 {} → 풀린 뒤 0.5초에 {}틱", t2 - t1, t3 - t2);
    assert!(bot.until(3.0, |b| b.log[before..].iter().any(|p| p[0] == 0x03)), "다시 시간 패킷");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn survival_dig_drops_pickup_and_inventory_click() {
    let dir = tmp("survival");
    let h = start(flat(&dir, 0)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81 && b.health.is_some()));
    assert_eq!(bot.health.map(|h| h.0), Some(20.0));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    // 서바이벌 부수기: 시작 → 끝 → 잔디가 흙 아이템으로 떨어지고 주워짐
    bot.dig(0, 1, 3, 0);
    bot.pump(0.3);
    bot.dig(2, 1, 3, 0);
    assert!(bot.until(3.0, |b| b.block(1, 3, 0) == Some(0)), "잔디 부숨");
    // 부순 칸 아래(흙 위)로 내려간다 — 정품 클라도 발밑이 비면 떨어진다 (아이템은 발 y-0.5 위만 줍는다)
    bot.moveto(1.5, 3.0, 0.5, true);
    bot.pump(0.3);
    assert!(bot.until(5.0, |b| b.window.iter().any(|s| s.as_ref().is_some_and(|i| i.id == 3))), "흙을 주웠어야");
    assert!(bot.collected >= 1 && !bot.spawned.is_empty());
    // 인벤토리 클릭: 핫바(36)의 흙을 집어 가방(9)에 놓기
    let slot = bot.window.iter().position(|s| s.as_ref().is_some_and(|i| i.id == 3)).unwrap() as i16;
    let dirt = bot.window[slot as usize].clone();
    let mut o = mc189_isrv::proto::Out::id(0x0E);
    o.u8(0).i16(slot).u8(0).i16(1).u8(0).slot(dirt.as_ref());
    bot.send(o);
    let mut o = mc189_isrv::proto::Out::id(0x0E);
    o.u8(0).i16(9).u8(0).i16(2).u8(0).slot(None);
    bot.send(o);
    assert!(bot.until(3.0, |b| b.log.iter().filter(|p| p[0] == 0x32).count() >= 2));
    let confirms: Vec<bool> = bot.log.iter().filter(|p| p[0] == 0x32).map(|p| p[4] != 0).collect();
    assert_eq!(confirms, vec![true, true], "거래 확인");
    // 서바이벌 놓기: 개수가 줄어든다
    bot.chat("/give host stone 3");
    assert!(bot.until(3.0, |b| b.window[36].as_ref().is_some_and(|i| i.id == 1 && i.count == 3)), "give → 핫바 0 {:?}", bot.window[36]);
    bot.place(0, 3, 3, 1, Some(Item::new(1, 3, 0)));
    assert!(bot.until(3.0, |b| b.block(0, 4, 3) == Some(1 << 4)));
    assert!(bot.until(3.0, |b| b.window[36].as_ref().is_some_and(|i| i.count == 2)), "{:?}", bot.window[36]);
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fall_damage_and_death_respawn() {
    let dir = tmp("fall");
    let h = start(flat(&dir, 0)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81 && b.health.is_some()));
    // lf.bP: 들어온 뒤 60틱은 피해 없음 (통합 서버는 낙하도 막힘 — lf.a(ow,float) 의 b.ae()&&cr() 갈래) — 지나가길 기다린다
    bot.pump(3.3);
    // 14→4: 착지 패킷의 dy 는 더하지 않으므로(pk.a updateFallState) 낙하 9 → 6 피해 (ceil(9-3))
    bot.moveto(0.5, 14.0, 0.5, false);
    bot.pump(0.1);
    for k in 1..=10 {
        bot.moveto(0.5, 14.0 - k as f64, 0.5, k == 10);
        bot.pump(0.06);
    }
    assert!(bot.until(3.0, |b| b.health.is_some_and(|h| h.0 == 14.0)), "체력 {:?}", bot.health);
    // 30칸 → 죽음, 리스폰
    bot.pump(1.2);
    for y in [13.0, 22.0, 31.0, 40.0, 31.0, 22.0, 13.0] {
        bot.moveto(0.5, y, 0.5, false);
        bot.pump(0.06);
    }
    bot.moveto(0.5, 4.0, 0.5, true);
    assert!(bot.until(3.0, |b| b.health.is_some_and(|h| h.0 <= 0.0)), "죽음 {:?}", bot.health);
    assert!(bot.until(3.0, |b| b.chat.iter().any(|c| c.contains("death."))), "죽음 알림");
    let mut o = mc189_isrv::proto::Out::id(0x16);
    o.varint(0);
    bot.send(o);
    assert!(bot.until(3.0, |b| b.has(0x07) && b.health.is_some_and(|h| h.0 == 20.0)), "리스폰");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// IntegratedServer.shareToLAN → lx.a(lf, null, adm): LAN 을 연 뒤 들어온 사람은 저장된 모드 대신 고른 모드(S01),
/// 치트 허용이면 lx.t(commandsAllowedForAll)로 명령을 쓸 수 있다. 열기 전엔 세계 기본 모드·명령 불가
#[test]
fn lan_share_gives_new_players_chosen_mode_and_commands() {
    let dir = tmp("lan");
    let mut o = flat(&dir, 0);
    o.create.as_mut().unwrap().cheats = false;
    let h = start(o).unwrap();
    let s01_mode = |b: &Bot| b.log.iter().find(|p| p[0] == 0x01).map(|p| p[5] & 7);
    let mut before = Bot::join(h.port, "guest1");
    assert!(before.until(5.0, |b| b.has(0x01)));
    assert_eq!(s01_mode(&before), Some(0), "LAN 전: 세계 기본 생존");
    before.chat("/time set 1000");
    before.pump(0.5);
    assert!(before.chat.iter().any(|c| c.contains("commands.generic.permission") || c.contains("permission")), "LAN 전엔 명령 불가: {:?}", before.chat);
    drop(before);
    h.set_lan(1, true);
    let mut after = Bot::join(h.port, "guest2");
    assert!(after.until(5.0, |b| b.has(0x01)));
    assert_eq!(s01_mode(&after), Some(1), "LAN 뒤: 고른 크리에이티브");
    after.chat("/time set 1000");
    assert!(after.until(3.0, |b| b.time.is_some_and(|(_, t)| t == 1000)), "치트 허용이면 명령 가능 {:?} {:?}", after.time, after.chat);
    drop(after);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
