//! ---- mods v6 컨테이너 ---- 끝까지 시험 (docs/lanes/mods-v6-container.md §8): 진짜 서버(isrv start) + 프로토콜 47 봇이
//! 플레이어 패킷만으로 달빛 화로(mods-examples/moon_furnace)를 놓고 연다 —
//! gesshoku:win → S2D minecraft:chest(9칸) · C0E 클릭으로 연료 넣기 · 호퍼(정품 alj)가 위에서 광석을 넣기 · S31 진행값 ·
//! 결과 칸에 철 주괴 · 서버를 껐다 켜도 내용물이 남고 쉬프트 클릭(정품 xu.b)으로 꺼내기.
//! 127.0.0.1, 포트 0 (OS 가 고름 — isplug2).
mod common;

use common::Bot;
use mc189_isrv::proto::{Buf, Item, Out};
use mc189_isrv::v5::testkit::example_wasm;
use mc189_isrv::v5::wire;
use std::path::Path;

fn server(world: &Path, mods: &Path, port: u16) -> mc189_isrv::Handle {
    let mut o = mc189_isrv::Options::new(world);
    // lx.h: 치트 켜진 싱글에서 명령 권한은 주인(host)만 — 봇 이름 tester 가 주인
    o.host = Some("tester".into());
    o.create = Some(mc189_isrv::NewWorld { name: "v6c".into(), seed: 6, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 1 });
    o.port = port; // ---- isplug2 ---- 부르는 쪽이 0 (빈 포트를 OS 가 고른다 — 고정 포트 충돌)
    o.view_distance = 2;
    o.work_threads = 1;
    o.login_ticks = 200;
    o.mods_dir = Some(mods.to_path_buf());
    o.v5_register_ticks = 30;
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

/// v5 접속 절차 (tests/v5_logic.rs 와 같다)
fn enter(port: u16, name: &str) -> (Bot, std::collections::HashMap<String, u16>) {
    let mut b = Bot::join(port, name);
    assert!(b.until(5.0, |b| payloads(b).iter().any(|(c, _)| c == "gesshoku:reg")), "Hello 없음");
    let hl = payloads(&b).into_iter().find(|(c, _)| c == "gesshoku:reg").map(|(_, d)| wire::Hello::decode(&d).unwrap()).unwrap();
    let mut o = Out::id(0x17);
    o.string("REGISTER").bytes(b"gesshoku:reg\0gesshoku:modfetch\0gesshoku:win");
    b.send(o);
    let hashes: Vec<(String, [u8; 32])> = hl.mods.iter().map(|m| (m.id.clone(), m.reg_hash)).collect();
    let mut o = Out::id(0x17);
    o.string("gesshoku:reg").bytes(&wire::ready(&hashes));
    b.send(o);
    assert!(b.until(8.0, |b| b.log.iter().filter(|p| matches!(p.first(), Some(&0x21) | Some(&0x26))).count() > 0), "청크 없음");
    b.pump(0.5);
    (b, hl.table.iter().map(|t| (t.name.clone(), t.num)).collect())
}

/// 받은 S2D (창 번호, 종류, 칸 수) 중 마지막과 그 앞의 패킷 번호 (log 차례)
fn last_open(b: &Bot) -> Option<(usize, u8, String, u8)> {
    b.log.iter().enumerate().filter(|(_, p)| p.first() == Some(&0x2D)).last().map(|(k, p)| {
        let mut r = Buf::new(&p[1..]);
        let w = r.u8().unwrap();
        let kind = r.string(32).unwrap();
        let _title = r.string(32767).unwrap();
        (k, w, kind, r.u8().unwrap())
    })
}

/// 창 w 의 칸 상태 (S30 전체 + 그 뒤 S2F) — log 의 `from` 번째부터
fn window(b: &Bot, from: usize, w: u8, n: usize) -> Vec<Option<Item>> {
    let mut v = vec![None; n];
    for p in &b.log[from..] {
        let mut r = Buf::new(&p[1..]);
        match p[0] {
            0x30 if p[1] == w => {
                r.u8().unwrap();
                let k = r.i16().unwrap();
                for i in 0..k as usize {
                    let it = r.slot().unwrap();
                    if i < n {
                        v[i] = it;
                    }
                }
            }
            0x2F if p[1] == w => {
                r.i8().unwrap();
                let s = r.i16().unwrap() as usize;
                if s < n {
                    v[s] = r.slot().unwrap();
                }
            }
            _ => {}
        }
    }
    v
}

/// 창 w 의 진행값 (S31 마지막 값)
fn prop(b: &Bot, from: usize, w: u8, k: i16) -> Option<i16> {
    b.log[from..]
        .iter()
        .filter(|p| p.first() == Some(&0x31) && p[1] == w)
        .filter_map(|p| {
            let mut r = Buf::new(&p[2..]);
            let (kk, v) = (r.i16().unwrap(), r.i16().unwrap());
            (kk == k).then_some(v)
        })
        .last()
}

/// C0E ClickWindow
fn click(b: &mut Bot, w: u8, slot: i16, button: u8, action: i16, mode: u8, it: Option<&Item>) {
    let mut o = Out::id(0x0E);
    o.u8(w).i16(slot).u8(button).i16(action).u8(mode).slot(it);
    b.send(o);
}

fn close(b: &mut Bot, w: u8) {
    let mut o = Out::id(0x0D);
    o.u8(w);
    b.send(o);
}

fn same(a: &Option<Item>, id: i16, count: i8) -> bool {
    a.as_ref().is_some_and(|i| i.id == id && i.count == count)
}

const COAL: i16 = 263;
const IRON_ORE: i16 = 15;
const IRON_INGOT: i16 = 265;

#[test]
fn 플레이어_패킷으로_열고_넣고_호퍼로_굽고_저장_왕복() {
    let d = common::tmp("v6c-e2e");
    let mods = d.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::write(mods.join("moon_furnace.wasm"), example_wasm("moon_furnace")).unwrap();
    let w = d.join("w");
    let h = server(&w, &mods, 0);
    let (mut b, nums) = enter(h.port, "tester");
    let num = nums["moon_furnace:moon_furnace"];
    let (px, pz) = (b.pos.0.floor() as i32, b.pos.2.floor() as i32);
    let gy = b.pos.1.floor() as i32 - 1;
    let (fx, fy, fz) = (px + 2, gy + 1, pz);
    // 1. 화로 놓기 (C10 창작 칸 → C08)
    let blk = Item::new(num as i16, 1, 0);
    b.creative_slot(36, Some(blk.clone()));
    b.pump(0.2);
    b.place(fx, gy, fz, 1, Some(blk));
    assert!(b.until(3.0, |b| b.block(fx, fy, fz).map(|s| s >> 4) == Some(num)), "화로가 안 놓임 {:?}", b.block(fx, fy, fz));
    // 2. 석탄 2 개를 손에 들고 화로를 우클릭 → gesshoku:win 다음 S2D minecraft:chest 9칸
    let coal = Item::new(COAL, 2, 0);
    b.creative_slot(36, Some(coal.clone()));
    b.pump(0.2);
    b.place(fx, fy, fz, 1, Some(coal.clone()));
    assert!(b.until(3.0, |b| last_open(b).is_some()), "창이 안 열림");
    let (at, wid, kind, n) = last_open(&b).unwrap();
    assert_eq!((kind.as_str(), n), ("minecraft:chest", 9), "정품 상자 창 9칸");
    let win = payloads(&b).into_iter().filter(|(c, _)| c == "gesshoku:win").last().expect("gesshoku:win");
    assert_eq!(win.1[0], wid, "gesshoku:win 창 번호 = S2D 창 번호");
    let name_len = u16::from_be_bytes([win.1[13], win.1[14]]) as usize;
    assert_eq!(&win.1[15..15 + name_len], b"moon_furnace:moon_furnace");
    let before = b.log[..at].iter().rev().find(|p| p.first() == Some(&0x3F)).map(|p| Buf::new(&p[1..]).string(32767).unwrap());
    assert_eq!(before.as_deref(), Some("gesshoku:win"), "gesshoku:win 이 S2D 바로 앞의 0x3F");
    assert!(b.until(2.0, |b| b.log[at..].iter().any(|p| p.first() == Some(&0x30) && p[1] == wid)), "S30 없음");
    // 3. 클릭으로 넣기: 핫바 0 (창 번호 9+27 = 36) 집기 → 연료 칸 1 에 놓기
    click(&mut b, wid, 36, 0, 1, 0, Some(&coal));
    b.pump(0.2);
    click(&mut b, wid, 1, 0, 2, 0, None);
    assert!(b.until(2.0, |b| same(&window(b, at, wid, 45)[1], COAL, 2)), "연료 칸 {:?}", window(&b, at, wid, 45)[1]);
    // 결과 칸(넣기 안 됨, 정품 xv.a) 에 놓으려 하면 안 들어간다: 석탄을 다시 집어 칸 2 에 → 그대로 커서
    // (서버 판정은 단위 시험이 본다 — 여기서는 연료를 그대로 둔다)
    close(&mut b, wid);
    b.pump(0.3);
    // 4. 위에 호퍼 (/setblock, 정품 BlockHopper meta 0 = 아래로) → 광석 2 개를 호퍼 창에 클릭으로 넣기
    b.chat(&format!("/setblock {fx} {} {fz} hopper 0", fy + 1));
    assert!(b.until(3.0, |b| b.block(fx, fy + 1, fz).map(|s| s >> 4) == Some(154)), "호퍼 {:?}", b.block(fx, fy + 1, fz));
    let ore = Item::new(IRON_ORE, 2, 0);
    b.creative_slot(36, Some(ore.clone()));
    b.pump(0.2);
    b.place(fx, fy + 1, fz, 1, Some(ore.clone()));
    assert!(b.until(3.0, |b| last_open(b).is_some_and(|o| o.2 == "minecraft:hopper")), "호퍼 창 {:?}", last_open(&b));
    let (hat, hw, _, _) = last_open(&b).unwrap();
    assert!(b.until(2.0, |b| b.log[hat..].iter().any(|p| p.first() == Some(&0x30) && p[1] == hw)));
    click(&mut b, hw, 32, 0, 1, 0, Some(&ore));
    b.pump(0.2);
    click(&mut b, hw, 0, 0, 2, 0, None);
    b.pump(0.3);
    close(&mut b, hw);
    // 5. 화로를 다시 열고 (빈손) 결과가 나올 때까지 본다: 굽기 100틱 × 2 + 호퍼 쿨다운
    b.creative_slot(36, None);
    b.pump(0.2);
    b.place(fx, fy, fz, 1, None);
    assert!(b.until(3.0, |b| last_open(b).is_some_and(|o| o.2 == "minecraft:chest" && o.0 > hat)), "다시 열기");
    let (at, wid, _, _) = last_open(&b).unwrap();
    assert!(b.until(20.0, |b| same(&window(b, at, wid, 45)[2], IRON_INGOT, 2)), "결과 칸 {:?} / 입력 {:?}", window(&b, at, wid, 45)[2], window(&b, at, wid, 45)[0]);
    let v = window(&b, at, wid, 45);
    assert!(v[0].is_none(), "입력 다 씀 {:?}", v[0]);
    assert!(same(&v[1], COAL, 1), "석탄 하나 태움 (1600틱 중) {:?}", v[1]);
    assert_eq!(prop(&b, at, wid, 1), Some(1600), "진행값 1 = 정품 화로 currentItemBurnTime (석탄 1600)");
    assert_eq!(prop(&b, at, wid, 3), Some(100), "진행값 3 = 굽기 총 시간 (예제는 100)");
    assert!(prop(&b, at, wid, 0).is_some_and(|v| v > 0 && v < 1600), "남은 불 {:?}", prop(&b, at, wid, 0));
    assert_eq!(b.block(fx, fy, fz), Some(num << 4 | 1), "타는 중 = meta 1");
    close(&mut b, wid);
    b.pump(0.3);
    drop(b);
    h.stop();
    // 6. 다시 켜기: 타일 내용물·불 상태가 저장돼 있다
    let h = server(&w, &mods, 0);
    let (mut b, _) = enter(h.port, "tester");
    b.creative_slot(36, None);
    b.pump(0.2);
    b.place(fx, fy, fz, 1, None);
    assert!(b.until(3.0, |b| last_open(b).is_some_and(|o| o.2 == "minecraft:chest")), "다시 켜고 열기");
    let (at, wid, _, _) = last_open(&b).unwrap();
    assert!(b.until(2.0, |b| same(&window(b, at, wid, 45)[2], IRON_INGOT, 2)), "저장 왕복 결과 칸 {:?}", window(&b, at, wid, 45));
    assert!(same(&window(&b, at, wid, 45)[1], COAL, 1), "저장 왕복 연료 칸");
    assert!(b.until(2.0, |b| prop(b, at, wid, 1) == Some(1600)), "불 총 시간도 이어짐 {:?}", prop(&b, at, wid, 1));
    // 7. 결과 칸 쉬프트 클릭 (정품 xu.b: 칸 2 → 가방 뒤에서부터 = 핫바 8 = 창 번호 44)
    click(&mut b, wid, 2, 0, 1, 1, Some(&Item::new(IRON_INGOT, 2, 0)));
    assert!(b.until(2.0, |b| window(b, at, wid, 45)[2].is_none() && same(&window(b, at, wid, 45)[44], IRON_INGOT, 2)), "쉬프트 클릭 {:?}", window(&b, at, wid, 45));
    close(&mut b, wid);
    drop(b);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}
