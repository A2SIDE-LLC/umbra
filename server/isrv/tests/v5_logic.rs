//! mods v5 3단계 끝까지 시험 (docs/lanes/mods-v5.md §12): 진짜 서버(isrv start) + 프로토콜 47 봇이
//! 실제 플레이어 패킷(C10 창작 칸·C08 놓기/우클릭·C07 캐기)으로 v5 블록을 놓고 쓰고 캐며, `gesshoku:te` 와 저장 왕복을 본다.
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
    o.create = Some(mc189_isrv::NewWorld { name: "v5c".into(), seed: 5, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 1 });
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

/// 접속 절차를 마치고 (이름 → 번호) 표
fn enter(port: u16, name: &str) -> (Bot, std::collections::HashMap<String, u16>) {
    let mut b = Bot::join(port, name);
    assert!(b.until(5.0, |b| payloads(b).iter().any(|(c, _)| c == "gesshoku:reg")), "Hello 없음");
    let hl = payloads(&b).into_iter().find(|(c, _)| c == "gesshoku:reg").map(|(_, d)| wire::Hello::decode(&d).unwrap()).unwrap();
    let mut o = Out::id(0x17);
    o.string("REGISTER").bytes(b"gesshoku:reg\0gesshoku:modfetch");
    b.send(o);
    let hashes: Vec<(String, [u8; 32])> = hl.mods.iter().map(|m| (m.id.clone(), m.reg_hash)).collect();
    let mut o = Out::id(0x17);
    o.string("gesshoku:reg").bytes(&wire::ready(&hashes));
    b.send(o);
    assert!(b.until(8.0, |b| b.log.iter().filter(|p| matches!(p.first(), Some(&0x21) | Some(&0x26))).count() > 0), "청크 없음");
    b.pump(0.5);
    (b, hl.table.iter().map(|t| (t.name.clone(), t.num)).collect())
}

/// 받은 gesshoku:te 중 그 칸의 마지막 클라 바이트
fn te_at(b: &Bot, x: i32, y: i32, z: i32) -> Option<Vec<u8>> {
    payloads(b)
        .into_iter()
        .filter(|(c, _)| c == "gesshoku:te")
        .filter_map(|(_, d)| {
            let i = |o: usize| i32::from_be_bytes(d[o..o + 4].try_into().unwrap());
            let n = u16::from_be_bytes([d[12], d[13]]) as usize;
            ((i(0), i(4), i(8)) == (x, y, z)).then(|| d[14 + n..].to_vec())
        })
        .last()
}

fn count(v: &[u8]) -> u32 {
    u32::from_le_bytes(v[..4].try_into().unwrap())
}

#[test]
fn 플레이어_패킷으로_놓고_쓰고_캐고_저장_왕복() {
    let d = common::tmp("v5c-e2e");
    let mods = d.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::write(mods.join("blocks_logic.wasm"), example_wasm("blocks_logic")).unwrap();
    let w = d.join("w");
    let h = server(&w, &mods, 0);
    let (mut b, nums) = enter(h.port, "tester");
    let num = |n: &str| nums[&format!("blocks_logic:{n}")];
    let (px, pz) = (b.pos.0.floor() as i32, b.pos.2.floor() as i32);
    let gy = b.pos.1.floor() as i32 - 1; // 발밑 땅
    // 카운터를 C08 로 놓기 (손에 든 블록 아이템 = 블록 번호)
    let cx = px + 2;
    b.creative_slot(36, Some(Item::new(num("counter") as i16, 1, 0)));
    b.pump(0.2);
    b.place(cx, gy, pz, 1, Some(Item::new(num("counter") as i16, 1, 0)));
    assert!(b.until(3.0, |b| b.block(cx, gy + 1, pz).map(|s| s >> 4) == Some(num("counter"))), "카운터가 안 놓임: {:?}", b.block(cx, gy + 1, pz));
    // 예약 틱 20 마다 세고 gesshoku:te 로 온다
    assert!(b.until(5.0, |b| te_at(b, cx, gy + 1, pz).is_some_and(|v| count(&v) >= 2)), "카운터 te 가 안 온다");
    // 다이얼: 놓고 우클릭(C08 을 그 블록에) 두 번 → 상태 2
    let dx = px - 2;
    b.creative_slot(36, Some(Item::new(num("dial") as i16, 1, 0)));
    b.pump(0.2);
    b.place(dx, gy, pz, 1, Some(Item::new(num("dial") as i16, 1, 0)));
    assert!(b.until(3.0, |b| b.block(dx, gy + 1, pz).map(|s| s >> 4) == Some(num("dial"))));
    b.place(dx, gy + 1, pz, 1, Some(Item::new(num("dial") as i16, 1, 0)));
    b.pump(0.3);
    b.place(dx, gy + 1, pz, 1, Some(Item::new(num("dial") as i16, 1, 0)));
    assert!(b.until(3.0, |b| b.block(dx, gy + 1, pz) == Some(num("dial") << 4 | 2)), "다이얼 상태 {:?}", b.block(dx, gy + 1, pz));
    assert_ne!(b.block(dx, gy + 2, pz).map(|s| s >> 4), Some(num("dial")), "우클릭이 처리돼 위에 놓이지 않음");
    // 램프를 다이얼 옆에 놓으면 바로 켜진다 (onBlockAdded, 전력 10)
    b.creative_slot(36, Some(Item::new(num("lamp") as i16, 1, 0)));
    b.pump(0.2);
    b.place(dx, gy, pz + 1, 1, Some(Item::new(num("lamp") as i16, 1, 0)));
    assert!(b.until(3.0, |b| b.block(dx, gy + 1, pz + 1).map(|s| s >> 4) == Some(num("lamp_lit"))), "램프 {:?}", b.block(dx, gy + 1, pz + 1));
    // 서바이벌로 바꿔 램프를 C07 0 → 2 로 캔다 (단단함 0.3 맨손 9틱) → 공기 + 떨굼(램프 아이템)
    b.chat("/gamemode 0");
    b.pump(0.5);
    b.dig(0, dx, gy + 1, pz + 1);
    b.pump(0.8);
    b.dig(2, dx, gy + 1, pz + 1);
    assert!(b.until(3.0, |b| b.block(dx, gy + 1, pz + 1) == Some(0)), "램프가 안 캐짐 {:?}", b.block(dx, gy + 1, pz + 1));
    assert!(b.until(3.0, |b| !b.spawned.is_empty()), "떨군 아이템 엔티티가 안 보인다");
    let seen = count(&te_at(&b, cx, gy + 1, pz).unwrap());
    drop(b);
    h.stop();
    // 다시 열기: 블록·타일·예약 틱이 남아 청크와 함께 te 가 오고 계속 센다
    let h = server(&w, &mods, 0);
    let (mut b, nums2) = enter(h.port, "tester");
    assert_eq!(nums2["blocks_logic:counter"], num("counter"), "번호 고정");
    assert_eq!(b.block(cx, gy + 1, pz).map(|s| s >> 4), Some(num("counter")));
    assert_eq!(b.block(dx, gy + 1, pz), Some(num("dial") << 4 | 2), "다이얼 상태 보존");
    let first = te_at(&b, cx, gy + 1, pz).map(|v| count(&v)).expect("청크와 함께 te");
    assert!(first >= seen, "저장된 숫자 {first} >= 나가기 전 {seen}");
    assert!(b.until(4.0, |b| te_at(b, cx, gy + 1, pz).is_some_and(|v| count(&v) > first)), "다시 열고도 센다");
    // 창작 C07 0 = 바로 부숨
    b.chat("/gamemode 1");
    b.pump(0.5);
    b.dig(0, cx, gy + 1, pz);
    assert!(b.until(3.0, |b| b.block(cx, gy + 1, pz) == Some(0)));
    drop(b);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}
