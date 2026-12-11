//! 서바이벌 캐기 (정품 lg ItemInWorldManager): 창작으로 시작 → /gamemode 0 → 정품 클라 속도대로
//! C07 0 → (그 블록을 다 캐는 틱 뒤) C07 2. 블록이 공기로 남아야 하고 원래 블록 S23 으로 되살아나면 안 된다.
//! 창작 캐기(C07 0 하나로 바로 부서짐)도 같이 본다. 하루 시각이 0 에 멈춘 세계(doDaylightCycle false + /time set 0)도
//! 늘 같이 돌린다 — 실제 SBW 모드가 그런 세계에서 모든 부수기를 막던 회귀(DevBuild 56, 「RTM 링 3000」 세계).
//! DIG_MODS=<폴더> 를 주면 그 폴더의 *.wasm 을 싣고 같은 시험을 한다 (실제 모드와 함께 재현용).
//! 127.0.0.1, 포트 0 (OS 가 고름 — isplug2).
mod common;

use common::Bot;
use mc189_isrv::proto::{Buf, Item, Out};
use mc189_isrv::v5::wire;
use std::path::Path;

fn server(world: &Path, mods: Option<&Path>, port: u16) -> mc189_isrv::Handle {
    let mut o = mc189_isrv::Options::new(world);
    o.host = Some("tester".into());
    o.create = Some(mc189_isrv::NewWorld { name: "dig".into(), seed: 5, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 1 });
    o.port = port; // ---- isplug2 ---- 부르는 쪽이 0 (빈 포트를 OS 가 고른다 — 고정 포트 충돌)
    o.view_distance = 2;
    o.work_threads = 1;
    o.login_ticks = 200;
    if let Some(m) = mods {
        o.mods_dir = Some(m.to_path_buf());
        o.v5_register_ticks = 30;
    }
    mc189_isrv::start(o).unwrap()
}

fn payloads(b: &Bot) -> Vec<(String, Vec<u8>)> {
    b.log
        .iter()
        .filter(|p| p.first() == Some(&0x3F))
        .map(|p| {
            let mut r = Buf::new(&p[1..]);
            let ch = r.string(32767).unwrap();
            (ch, r.rest().to_vec())
        })
        .collect()
}

fn enter(port: u16, mods: bool) -> Bot {
    enter_t(port, mods).0
}

/// 접속 + (모드 이름 → 번호) 표
fn enter_t(port: u16, mods: bool) -> (Bot, std::collections::HashMap<String, u16>) {
    let mut b = Bot::join(port, "tester");
    let mut table = std::collections::HashMap::new();
    if mods {
        assert!(b.until(8.0, |b| payloads(b).iter().any(|(c, _)| c == "gesshoku:reg")), "Hello 없음");
        let hl = payloads(&b).into_iter().find(|(c, _)| c == "gesshoku:reg").map(|(_, d)| wire::Hello::decode(&d).unwrap()).unwrap();
        let mut o = Out::id(0x17);
        o.string("REGISTER").bytes(b"gesshoku:reg\0gesshoku:modfetch\0gesshoku:net");
        b.send(o);
        let hashes: Vec<(String, [u8; 32])> = hl.mods.iter().map(|m| (m.id.clone(), m.reg_hash)).collect();
        let mut o = Out::id(0x17);
        o.string("gesshoku:reg").bytes(&wire::ready(&hashes));
        b.send(o);
        table = hl.table.iter().map(|t| (t.name.clone(), t.num)).collect();
    }
    assert!(b.until(10.0, |b| b.chunks.len() >= 9 && b.pos != (0.0, 0.0, 0.0)), "청크·자리 없음");
    b.pump(0.5);
    (b, table)
}

fn s23_at(b: &Bot, from: usize, x: i32, y: i32, z: i32) -> Vec<u16> {
    let mut want = Out::id(0x23);
    want.pos(x, y, z);
    b.log[from..]
        .iter()
        .filter(|p| p.starts_with(&want.0))
        .map(|p| {
            let mut r = Buf::new(&p[want.0.len()..]);
            r.varint().unwrap() as u16
        })
        .collect()
}

/// 정품 클라처럼: C07 0, 그 블록을 다 캐는 틱(curBlockDamage ≥ 1) 만큼 기다려 C07 2. 끝나고 블록·S23 을 돌려준다
fn dig_like_client(b: &mut Bot, (x, y, z): (i32, i32, i32), ticks: u32) -> (Option<u16>, Vec<u16>) {
    // 정품 클라는 매 틱 C03 을 보낸다 (땅 위)
    let (px, py, pz) = b.pos;
    let from = b.log.len();
    b.dig(0, x, y, z);
    for _ in 0..ticks {
        b.moveto(px, py, pz, true);
        b.pump(0.05);
    }
    b.dig(2, x, y, z);
    b.pump(1.0);
    (b.block(x, y, z), s23_at(b, from, x, y, z))
}

/// C09 핫바 칸 고르기
fn hold(b: &mut Bot, slot: i16) {
    let mut o = Out::id(0x09);
    o.i16(slot);
    b.send(o);
    b.pump(0.2);
}

/// frozen: creative_run 과 같음 (하루 시각 0 에 멈춘 세계)
fn run(mods: Option<&Path>, port: u16, tag: &str, frozen: bool) -> Vec<String> {
    let d = common::tmp(tag);
    let w = d.join("w");
    let h = server(&w, mods, port);
    let mut b = enter(h.port, mods.is_some());
    if frozen {
        b.chat("/gamerule doDaylightCycle false");
        b.pump(0.2);
        b.chat("/time set 0");
        b.pump(0.4);
    }
    let (px, py, pz) = b.pos;
    b.moveto(px, py, pz, true);
    let (bx, bz) = (px.floor() as i32, pz.floor() as i32);
    let gy = py.floor() as i32 - 1; // 발밑 풀
    // 창작 때 놓아 둘 블록: 돌(1) 두 개, 원목(17) 하나
    let put = |b: &mut Bot, id: i16, x: i32, z: i32| {
        b.creative_slot(36, Some(Item::new(id, 64, 0)));
        b.pump(0.15);
        b.place(x, gy, z, 1, Some(Item::new(id, 64, 0)));
        b.pump(0.15);
    };
    put(&mut b, 1, bx + 2, bz);
    put(&mut b, 1, bx + 2, bz + 1);
    put(&mut b, 17, bx - 2, bz);
    b.pump(0.3);
    assert_eq!(b.block(bx + 2, gy + 1, bz).map(|s| s >> 4), Some(1), "돌이 안 놓임");
    // 도구는 창작일 때 핫바 2·3칸에 (서바이벌에선 C10 이 안 먹는다). 손(1칸)은 비움
    b.creative_slot(37, Some(Item::new(270, 1, 0)));
    let mut pick = Item::new(278, 1, 0);
    pick.tag = Some(mc189_isrv::snbt::parse("{ench:[{id:32s,lvl:5s}]}").unwrap());
    b.creative_slot(38, Some(pick));
    b.creative_slot(36, None);
    b.pump(0.2);
    b.chat("/gamemode 0");
    b.pump(0.6);
    let mut bad = Vec::new();
    let mut check = |b: &mut Bot, what: &str, pos: (i32, i32, i32), ticks: u32| {
        let (blk, s23) = dig_like_client(b, pos, ticks);
        let ok = blk == Some(0) && s23.iter().all(|&s| s == 0);
        eprintln!("[dig_survival {tag}] {what} {pos:?} {ticks}틱 → 블록 {blk:?} S23 {s23:?} {}", if ok { "OK" } else { "되살아남" });
        if !ok {
            bad.push(format!("{what}: 블록 {blk:?} S23 {s23:?}"));
        }
    };
    // 맨손 풀(단단함 0.6): 1/0.6/30 → 18틱. 맨손 흙(0.5) 15틱
    check(&mut b, "맨손 풀", (bx + 1, gy, bz), 18);
    check(&mut b, "맨손 흙", (bx + 1, gy - 1, bz), 15);
    // 맨손 원목(2.0): 1/2/30 → 60틱
    check(&mut b, "맨손 원목", (bx - 2, gy + 1, bz), 60);
    // 나무 곡괭이(270, 힘 2) 돌(1.5): 2/1.5/30 → 23틱
    hold(&mut b, 1);
    check(&mut b, "나무 곡괭이 돌", (bx + 2, gy + 1, bz), 23);
    // 효율 V 다이아 곡괭이(278, 힘 8 + 26) 돌: 34/1.5/30 = 0.756 → 2틱
    hold(&mut b, 2);
    check(&mut b, "효율5 다이아 곡괭이 돌", (bx + 2, gy + 1, bz + 1), 2);
    drop(b);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
    bad
}

#[test]
fn 창작에서_서바이벌로_바꾼_뒤_캐기() {
    let mut bad = run(None, 0, "dig-surv", false);
    bad.extend(run(None, 0, "dig-surv-frozen", true));
    assert!(bad.is_empty(), "되살아난 블록: {bad:?}");
}

/// 모드(v5) 블록: blocks_logic 예제 램프(단단함 0.3 · 맨손 1/0.3/30 → 9틱)를 창작으로 놓고 서바이벌로 바꿔 캔다
#[test]
fn 모드_블록_서바이벌_캐기() {
    let d = common::tmp("dig-surv-v5");
    let mods = d.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::write(mods.join("blocks_logic.wasm"), mc189_isrv::v5::testkit::example_wasm("blocks_logic")).unwrap();
    let h = server(&d.join("w"), Some(&mods), 0);
    let mut b = Bot::join(h.port, "tester");
    assert!(b.until(8.0, |b| payloads(b).iter().any(|(c, _)| c == "gesshoku:reg")), "Hello 없음");
    let hl = payloads(&b).into_iter().find(|(c, _)| c == "gesshoku:reg").map(|(_, d)| wire::Hello::decode(&d).unwrap()).unwrap();
    let mut o = Out::id(0x17);
    o.string("REGISTER").bytes(b"gesshoku:reg\0gesshoku:modfetch");
    b.send(o);
    let hashes: Vec<(String, [u8; 32])> = hl.mods.iter().map(|m| (m.id.clone(), m.reg_hash)).collect();
    let mut o = Out::id(0x17);
    o.string("gesshoku:reg").bytes(&wire::ready(&hashes));
    b.send(o);
    assert!(b.until(10.0, |b| b.chunks.len() >= 9 && b.pos != (0.0, 0.0, 0.0)), "청크·자리 없음");
    b.pump(0.5);
    let lamp = hl.table.iter().find(|t| t.name == "blocks_logic:lamp").map(|t| t.num).expect("램프 번호");
    let (px, py, pz) = b.pos;
    b.moveto(px, py, pz, true);
    let (bx, bz, gy) = (px.floor() as i32, pz.floor() as i32, py.floor() as i32 - 1);
    let mut bad = Vec::new();
    for k in 0..2 {
        let x = bx + 2 + k;
        b.chat("/gamemode 1");
        b.pump(0.4);
        b.creative_slot(36, Some(Item::new(lamp as i16, 1, 0)));
        b.pump(0.15);
        b.place(x, gy, bz, 1, Some(Item::new(lamp as i16, 1, 0)));
        assert!(b.until(3.0, |b| b.block(x, gy + 1, bz).map(|s| s >> 4) == Some(lamp)), "램프가 안 놓임 {:?}", b.block(x, gy + 1, bz));
        b.creative_slot(36, None);
        b.pump(0.15);
        // 창작 → 서바이벌 (두 번째는 서바이벌 ↔ 창작을 한 번 더 오간 뒤)
        b.chat("/gamemode 0");
        b.pump(0.5);
        let (blk, s23) = dig_like_client(&mut b, (x, gy + 1, bz), 9);
        eprintln!("[dig_survival v5] 램프 #{k} 9틱 → 블록 {blk:?} S23 {s23:?}");
        if blk != Some(0) || s23.iter().any(|&s| s != 0) {
            bad.push(format!("#{k}: 블록 {blk:?} S23 {s23:?}"));
        }
    }
    drop(b);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
    assert!(bad.is_empty(), "되살아난 모드 블록: {bad:?}");
}

/// 받은 S0E·S0F 의 eid (log[from..])
fn spawned_since(b: &Bot, from: usize) -> Vec<(u8, i32)> {
    b.log[from.min(b.log.len())..]
        .iter()
        .filter(|p| matches!(p.first(), Some(&0x0E) | Some(&0x0F)))
        .filter_map(|p| {
            let mut r = Buf::new(&p[1..]);
            r.varint().ok().map(|e| (p[0], e))
        })
        .collect()
}

/// S1B (탄 사람, 탈것) 목록 (log[from..])
fn attach_since(b: &Bot, from: usize) -> Vec<(i32, i32, u8)> {
    b.log[from.min(b.log.len())..]
        .iter()
        .filter(|p| p.first() == Some(&0x1B))
        .filter_map(|p| {
            let mut r = Buf::new(&p[1..]);
            Some((r.i32().ok()?, r.i32().ok()?, r.u8().ok()?))
        })
        .collect()
}

/// 실제 SBW 모드로: 총 들고 캐기 → 맨손으로 바꾼 뒤 캐기 (DIG_MODS 가 있을 때만, 관찰만)
#[test]
fn 실제_모드_총_내려놓은_뒤_캐기() {
    let Some(src) = std::env::var_os("DIG_MODS") else {
        eprintln!("DIG_MODS 없음 — 건너뜀");
        return;
    };
    let d = common::tmp("dig-surv-gun");
    let h = server(&d.join("w"), Some(Path::new(&src)), 0);
    let (mut b, table) = enter_t(h.port, true);
    let mut guns: Vec<(&String, &u16)> = table.iter().filter(|(n, &v)| n.starts_with("superb_warfare:") && v >= 4096 && (n.contains("ak") || n.contains("m4") || n.contains("glock") || n.contains("taser"))).collect();
    guns.sort();
    eprintln!("[dig_survival gun] 총 후보 {:?}", guns.iter().take(6).collect::<Vec<_>>());
    let Some((gname, &gnum)) = guns.first().copied() else {
        h.stop();
        panic!("총 번호를 못 찾음");
    };
    let (px, py, pz) = b.pos;
    b.moveto(px, py, pz, true);
    let (bx, bz, gy) = (px.floor() as i32, pz.floor() as i32, py.floor() as i32 - 1);
    b.creative_slot(37, Some(Item::new(gnum as i16, 1, 0)));
    b.creative_slot(36, None);
    b.pump(0.3);
    b.chat("/gamemode 0");
    b.pump(0.5);
    hold(&mut b, 1);
    b.pump(0.5);
    let (blk, s23) = dig_like_client(&mut b, (bx + 1, gy, bz), 18);
    eprintln!("[dig_survival gun] {gname} 든 채 풀 → 블록 {blk:?} S23 {s23:?}");
    hold(&mut b, 0);
    b.pump(0.5);
    for k in 0..2 {
        let pos = (bx + 1, gy, bz + 1 + k);
        let (blk, s23) = dig_like_client(&mut b, pos, 18);
        eprintln!("[dig_survival gun] 맨손으로 바꾼 뒤 풀 #{k} → 블록 {blk:?} S23 {s23:?}");
    }
    drop(b);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}

/// 실제 SBW 모드로: 탈것(wheel_chair) 타기 → 내리기(C0C 내리기 깃발) → 서바이벌 캐기. DIG_MODS 가 있을 때만
#[test]
fn 실제_모드_탈것_내린_뒤_캐기() {
    let Some(src) = std::env::var_os("DIG_MODS") else {
        eprintln!("DIG_MODS 없음 — 건너뜀");
        return;
    };
    let d = common::tmp("dig-surv-ride");
    let h = server(&d.join("w"), Some(Path::new(&src)), 0);
    let mut b = enter(h.port, true);
    let (px, py, pz) = b.pos;
    b.moveto(px, py, pz, true);
    let (bx, bz, gy) = (px.floor() as i32, pz.floor() as i32, py.floor() as i32 - 1);
    b.chat("/gamemode 0");
    b.pump(0.5);
    // 캐기 대조: 타기 전
    let (blk, s23) = dig_like_client(&mut b, (bx + 1, gy, bz), 18);
    eprintln!("[dig_survival ride] 타기 전 풀 → 블록 {blk:?} S23 {s23:?}");
    let from = b.log.len();
    b.chat(&format!("/summon superb_warfare:e_wheel_chair {} {} {}", bx - 3, gy + 1, bz));
    b.pump(1.0);
    let sp = spawned_since(&b, from);
    eprintln!("[dig_survival ride] 소환 뒤 스폰 {sp:?} 채팅 {:?}", b.chat.iter().rev().take(2).collect::<Vec<_>>());
    let Some(&(_, veh)) = sp.first() else {
        h.stop();
        panic!("탈것 스폰을 못 봄");
    };
    // C02 우클릭(1.8.9 C02 action 0 = INTERACT)
    let from = b.log.len();
    let mut o = Out::id(0x02);
    o.varint(veh).varint(0);
    b.send(o);
    b.pump(1.0);
    let at = attach_since(&b, from);
    eprintln!("[dig_survival ride] 타기 S1B {at:?}");
    // 탄 채 캐기 (SBW 는 막는다 — 의도된 동작)
    let (blk, s23) = dig_like_client(&mut b, (bx + 1, gy - 1, bz), 15);
    eprintln!("[dig_survival ride] 탄 채 흙 → 블록 {blk:?} S23 {s23:?}");
    // 내리기: C0C 깃발 2 (정품 내리기 = 웅크리기)
    let from = b.log.len();
    let mut o = Out::id(0x0C);
    o.f32(0.0).f32(0.0).u8(2);
    b.send(o);
    b.pump(0.6);
    let mut o = Out::id(0x0C);
    o.f32(0.0).f32(0.0).u8(0);
    b.send(o);
    b.pump(1.0);
    let at = attach_since(&b, from);
    eprintln!("[dig_survival ride] 내리기 S1B {at:?} 자리 {:?}", b.pos);
    let (px, py, pz) = b.pos;
    b.moveto(px, py, pz, true);
    b.pump(0.3);
    let mut res = Vec::new();
    for k in 0..3 {
        let pos = (bx + 1, gy, bz + 1 + k);
        let (blk, s23) = dig_like_client(&mut b, pos, 18);
        eprintln!("[dig_survival ride] 내린 뒤 풀 #{k} {pos:?} → 블록 {blk:?} S23 {s23:?}");
        res.push(blk == Some(0) && s23.iter().all(|&s| s == 0));
    }
    // 대조: SBW 내리기 키(원본 DISMOUNT = 왼쪽 Alt → KEYS 메시지 [1, 32]) 로 내린 뒤 캐기
    let from = b.log.len();
    for keys in [32u8, 0] {
        let mut o = Out::id(0x17);
        o.string("gesshoku:net").bytes(&mc189_isrv::v5::event::net_encode("superb_warfare", &[1, keys]));
        b.send(o);
        b.pump(0.3);
    }
    b.pump(0.5);
    let at = attach_since(&b, from);
    eprintln!("[dig_survival ride] Alt 내리기 S1B {at:?}");
    let (px, py, pz) = b.pos;
    b.moveto(px, py, pz, true);
    b.pump(0.3);
    for k in 0..2 {
        let pos = (bx + 2, gy, bz + 1 + k);
        let (blk, s23) = dig_like_client(&mut b, pos, 18);
        eprintln!("[dig_survival ride] Alt 로 내린 뒤 풀 #{k} {pos:?} → 블록 {blk:?} S23 {s23:?}");
    }
    drop(b);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
    eprintln!("[dig_survival ride] 내린 뒤 캐기 결과 {res:?} (SBW 쪽 판정 — 이 시험은 관찰만)");
}

#[test]
fn 실제_모드와_서바이벌_캐기() {
    let Some(src) = std::env::var_os("DIG_MODS") else {
        eprintln!("DIG_MODS 없음 — 건너뜀");
        return;
    };
    let mut bad = run(Some(Path::new(&src)), 0, "dig-surv-mods", false);
    bad.extend(run(Some(Path::new(&src)), 0, "dig-surv-mods-frozen", true));
    assert!(bad.is_empty(), "되살아난 블록: {bad:?}");
}

/// 창작 캐기: 정품 창작 클라는 C07 0 하나만 보낸다 (lg.a 85 → 바로 lg.b). 블록이 공기가 되고 원래 블록 S23 이 없어야 한다.
/// 돌려주는 것: 되살아난 칸 설명
fn creative_digs(b: &mut Bot, tag: &str, cells: &[(&str, (i32, i32, i32))]) -> Vec<String> {
    let mut bad = Vec::new();
    for (what, (x, y, z)) in cells.iter().copied() {
        let from = b.log.len();
        b.dig(0, x, y, z);
        b.pump(0.6);
        let (blk, s23) = (b.block(x, y, z), s23_at(b, from, x, y, z));
        let ok = blk == Some(0) && s23.iter().all(|&s| s == 0);
        eprintln!("[dig_creative {tag}] {what} {:?} → 블록 {blk:?} S23 {s23:?} {}", (x, y, z), if ok { "OK" } else { "안 부서짐" });
        if !ok {
            bad.push(format!("{what}: 블록 {blk:?} S23 {s23:?}"));
        }
    }
    bad
}

/// frozen: 정품 `/gamerule doDaylightCycle false` + `/time set 0` — 하루 시각(DayTime)이 0 에 멈춘 세계 (shino 싱글 세계가 이랬다)
fn creative_run(mods: Option<&Path>, port: u16, tag: &str, frozen: bool) -> Vec<String> {
    let d = common::tmp(tag);
    let h = server(&d.join("w"), mods, port);
    let (mut b, table) = enter_t(h.port, mods.is_some());
    if frozen {
        b.chat("/gamerule doDaylightCycle false");
        b.pump(0.2);
        b.chat("/time set 0");
        b.pump(0.4);
    }
    let (px, py, pz) = b.pos;
    b.moveto(px, py, pz, true);
    let (bx, bz, gy) = (px.floor() as i32, pz.floor() as i32, py.floor() as i32 - 1);
    b.creative_slot(36, Some(Item::new(1, 64, 0)));
    b.pump(0.15);
    b.place(bx + 2, gy, bz, 1, Some(Item::new(1, 64, 0)));
    b.pump(0.3);
    let mut cells = vec![("맨손 풀", (bx + 1, gy, bz)), ("맨손 흙", (bx + 1, gy - 1, bz)), ("돌 든 채 돌", (bx + 2, gy + 1, bz))];
    // 실은 모드의 블록 하나를 놓고 캔다 (번호가 가장 작은 블록 아닌 것은 놓기가 실패할 수 있어 놓인 뒤에만)
    let mut modblk = table.iter().filter(|(n, &v)| v >= mc189_isrv::v5::block::BLOCK_FIRST && !n.contains("item")).map(|(n, &v)| (n.clone(), v)).collect::<Vec<_>>();
    modblk.sort_by_key(|t| t.1);
    let mut placed = false;
    for (n, v) in modblk.into_iter().take(40) {
        let it = Item::new(v as i16, 1, 0);
        b.creative_slot(37, Some(it.clone()));
        hold(&mut b, 1);
        b.place(bx - 2, gy, bz, 1, Some(it));
        b.pump(0.4);
        if b.block(bx - 2, gy + 1, bz).map(|s| s >> 4) == Some(v) {
            eprintln!("[dig_creative {tag}] 모드 블록 {n} ({v}) 놓음");
            cells.push(("모드 블록", (bx - 2, gy + 1, bz)));
            placed = true;
            break;
        }
    }
    let mut bad = Vec::new();
    if mods.is_some() && !placed {
        bad.push("모드 블록을 하나도 못 놓음".to_string());
    }
    hold(&mut b, 0);
    bad.extend(creative_digs(&mut b, tag, &cells));
    drop(b);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
    bad
}

#[test]
fn 창작_캐기() {
    let mut bad = creative_run(None, 0, "dig-creative", false);
    bad.extend(creative_run(None, 0, "dig-creative-frozen", true));
    assert!(bad.is_empty(), "창작에서 안 부서진 블록: {bad:?}");
}

#[test]
fn 실제_모드와_창작_캐기() {
    let Some(src) = std::env::var_os("DIG_MODS") else {
        eprintln!("DIG_MODS 없음 — 건너뜀");
        return;
    };
    let mut bad = creative_run(Some(Path::new(&src)), 0, "dig-creative-mods", false);
    bad.extend(creative_run(Some(Path::new(&src)), 0, "dig-creative-mods-frozen", true));
    assert!(bad.is_empty(), "창작에서 안 부서진 블록: {bad:?}");
}

/// 모드(v5) 블록 창작 캐기: blocks_logic 예제를 싣고 (하루 시각이 흐르는 세계·멈춘 세계 둘 다)
#[test]
fn 모드_블록_창작_캐기() {
    let d = common::tmp("dig-creative-v5");
    let mods = d.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::write(mods.join("blocks_logic.wasm"), mc189_isrv::v5::testkit::example_wasm("blocks_logic")).unwrap();
    let mut bad = creative_run(Some(&mods), 26000, "dig-creative-v5a", false);
    bad.extend(creative_run(Some(&mods), 26000, "dig-creative-v5b", true));
    let _ = std::fs::remove_dir_all(&d);
    assert!(bad.is_empty(), "창작에서 안 부서진 블록: {bad:?}");
}
