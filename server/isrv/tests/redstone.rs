//! 헤드리스 시험: 레드스톤 레인 (반복기·비교기·피스톤·압력판·디스펜서·TNT).
//! 127.0.0.1:0 서버 + 프로토콜 봇. 틱 수와 블록 상태를 실제로 확인한다.

mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::Buf;
use mc189_isrv::{start, NewWorld, Options};

fn flat(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "레드스톤".into(), seed: 42, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}


fn setblock(b: &mut Bot, x: i32, y: i32, z: i32, name: &str, meta: Option<i32>) {
    match meta {
        Some(m) => b.chat(&format!("/setblock {x} {y} {z} {name} {m}")),
        None => b.chat(&format!("/setblock {x} {y} {z} {name}")),
    }
}

/// S0E 종류 목록
fn object_types(b: &Bot) -> Vec<u8> {
    let mut v = Vec::new();
    for p in &b.log {
        if p[0] != 0x0E {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        q.varint().unwrap();
        v.push(q.u8().unwrap());
    }
    v
}

/// 받은 청크 원본 (blocks 맵은 예전 S23 이 남아 있을 수 있다)
fn chunk_block(b: &Bot, x: i32, y: i32, z: i32) -> Option<u16> {
    let c = b.chunks.get(&(x >> 4, z >> 4))?;
    Some(c[((y as usize) << 8) | (((z & 15) as usize) << 4) | (x & 15) as usize])
}

/// 조건이 참이 될 때까지 기다린 뒤 걸린 틱 수
fn ticks_until(h: &mc189_isrv::Handle, b: &mut Bot, secs: f64, f: impl FnMut(&Bot) -> bool) -> Option<u64> {
    let t0 = h.ticks();
    if !b.until(secs, f) {
        return None;
    }
    Some(h.ticks() - t0)
}

// ───────── 1. 반복기 ─────────

#[test]
fn repeater_delay_lock_and_right_click() {
    let dir = tmp("rs-repeater");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    // 지연 1 (meta 1 = 입력 서쪽, 출력 동쪽), 출력에 램프
    setblock(&mut bot, 2, 4, 2, "unpowered_repeater", Some(1));
    setblock(&mut bot, 3, 4, 2, "redstone_lamp", None);
    assert!(bot.until(3.0, |b| b.block(2, 4, 2) == Some(93 << 4 | 1) && b.block(3, 4, 2) == Some(123 << 4)), "설치 {:?} {:?}", bot.block(2, 4, 2), bot.block(3, 4, 2));
    bot.pump(0.3);

    // 입력에 레드스톤 블록 → 지연 1 = 2틱
    setblock(&mut bot, 1, 4, 2, "redstone_block", None);
    assert!(bot.until(3.0, |b| b.block(1, 4, 2) == Some(152 << 4)), "입력 설치 {:?} {:?}", bot.block(1, 4, 2), bot.chat);
    let n = ticks_until(&h, &mut bot, 3.0, |b| b.block(3, 4, 2) == Some(124 << 4)).expect("지연 1 켜짐");
    assert!((1..=4).contains(&n), "지연 1: {n}틱 (2틱 근처)");
    setblock(&mut bot, 1, 4, 2, "air", None);
    // 램프는 전원을 잃고 4틱 뒤에 꺼진다 (ajr: scheduleUpdate 4) → 반복기 2틱 + 4틱 (정품 server.jar 캡처 c1101-redcmp rep_off)
    let n = ticks_until(&h, &mut bot, 3.0, |b| b.block(3, 4, 2) == Some(123 << 4)).expect("지연 1 꺼짐");
    assert!((5..=8).contains(&n), "지연 1 꺼짐: {n}틱");

    // 지연 4 (meta 13 = 1 | 3<<2) → 8틱
    setblock(&mut bot, 2, 4, 2, "unpowered_repeater", Some(13));
    bot.pump(0.3);
    setblock(&mut bot, 1, 4, 2, "redstone_block", None);
    let n = ticks_until(&h, &mut bot, 3.0, |b| b.block(3, 4, 2) == Some(124 << 4)).expect("지연 4 켜짐");
    assert!((6..=10).contains(&n), "지연 4: {n}틱 (8틱 근처)");
    setblock(&mut bot, 1, 4, 2, "air", None);
    let n = ticks_until(&h, &mut bot, 3.0, |b| b.block(3, 4, 2) == Some(123 << 4)).expect("지연 4 꺼짐");
    assert!((10..=14).contains(&n), "지연 4 꺼짐: {n}틱 (8 + 램프 4)");

    // 우클릭으로 지연 바꾸기: meta 1 → 5 (지연 2)
    setblock(&mut bot, 2, 4, 2, "unpowered_repeater", Some(1));
    bot.moveto(2.5, 4.0, 3.5, true);
    bot.pump(0.2);
    bot.place(2, 4, 2, 1, None);
    assert!(bot.until(3.0, |b| b.block(2, 4, 2) == Some(93 << 4 | 5)), "우클릭 지연: {:?}", bot.block(2, 4, 2));

    // 잠금: 남쪽 반복기 B 가 북쪽(출력)으로 A 의 옆을 잠근다
    setblock(&mut bot, 2, 4, 2, "unpowered_repeater", Some(1));
    setblock(&mut bot, 3, 4, 2, "redstone_lamp", None);
    setblock(&mut bot, 2, 4, 3, "unpowered_repeater", Some(0));
    bot.pump(0.3);
    setblock(&mut bot, 2, 4, 4, "redstone_block", None);
    assert!(bot.until(3.0, |b| b.block(2, 4, 3) == Some(94 << 4 | 0)), "B 켜짐: {:?}", bot.block(2, 4, 3));
    bot.pump(0.3);
    setblock(&mut bot, 1, 4, 2, "redstone_block", None);
    bot.pump(0.6);
    assert_eq!(bot.block(3, 4, 2), Some(123 << 4), "잠긴 A 는 안 켜져야");
    // 잠금 풀기 → A 켜짐
    setblock(&mut bot, 2, 4, 4, "air", None);
    assert!(bot.until(3.0, |b| b.block(3, 4, 2) == Some(124 << 4)), "잠금 풀린 A: {:?}", bot.block(3, 4, 2));

    // 반복기 두 개 잇기: A 출력 → B 입력, B 출력 → 램프
    setblock(&mut bot, 1, 4, 2, "air", None);
    setblock(&mut bot, 2, 4, 2, "unpowered_repeater", Some(1));
    setblock(&mut bot, 3, 4, 2, "unpowered_repeater", Some(1));
    setblock(&mut bot, 4, 4, 2, "redstone_lamp", None);
    bot.pump(0.3);
    setblock(&mut bot, 1, 4, 2, "redstone_block", None);
    assert!(bot.until(3.0, |b| b.block(4, 4, 2) == Some(124 << 4)), "반복기 사슬: {:?} {:?}", bot.block(2, 4, 2), bot.block(3, 4, 2));

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 2. 비교기 ─────────

#[test]
fn comparator_container_signal_and_mode() {
    let dir = tmp("rs-comparator");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    setblock(&mut bot, 2, 4, 2, "chest", Some(2));
    setblock(&mut bot, 3, 4, 2, "unpowered_comparator", Some(1));
    setblock(&mut bot, 4, 4, 2, "redstone_wire", None);
    assert!(bot.until(3.0, |b| b.block(3, 4, 2) == Some(149 << 4 | 1)), "비교기 설치 {:?}", bot.block(3, 4, 2));
    bot.pump(0.3);

    // 한 칸 가득 → floor(1/27*14)+1 = 1
    bot.chat("/replaceitem block 2 4 2 slot.container.0 minecraft:stone 64");
    let n = ticks_until(&h, &mut bot, 3.0, |b| b.block(4, 4, 2) == Some(55 << 4 | 1)).expect("신호 1");
    assert!((1..=5).contains(&n), "비교기 2틱 지연: {n}틱");

    // 27칸 가득 → 15
    for k in 1..27 {
        bot.chat(&format!("/replaceitem block 2 4 2 slot.container.{k} minecraft:stone 64"));
    }
    assert!(bot.until(3.0, |b| b.block(4, 4, 2) == Some(55 << 4 | 15)), "가득: {:?}", bot.block(4, 4, 2));
    // 한 칸 비움 → floor(26/27*14)+1 = 14
    bot.chat("/replaceitem block 2 4 2 slot.container.0 air");
    assert!(bot.until(3.0, |b| b.block(4, 4, 2) == Some(55 << 4 | 14)), "26칸: {:?}", bot.block(4, 4, 2));

    // 우클릭으로 빼기 모드 (meta bit 2)
    bot.moveto(2.5, 4.0, 3.5, true);
    bot.pump(0.2);
    bot.place(3, 4, 2, 1, None);
    assert!(bot.until(3.0, |b| b.block(3, 4, 2).is_some_and(|s| s & 4 != 0 && s & 3 == 1)), "빼기 모드: {:?}", bot.block(3, 4, 2));

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 3. 피스톤 ─────────

#[test]
fn piston_push_limit_and_sticky_pull() {
    let dir = tmp("rs-piston");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    // 12개 밀기: 피스톤 (5,4,5) 동쪽, 블록 6..17
    setblock(&mut bot, 5, 4, 5, "piston", Some(5));
    for x in 6..=17 {
        setblock(&mut bot, x, 4, 5, "stone", None);
    }
    assert!(bot.until(3.0, |b| b.block(17, 4, 5) == Some(1 << 4)), "12개 준비");
    setblock(&mut bot, 4, 4, 5, "redstone_block", None);
    assert!(bot.until(4.0, |b| b.block(18, 4, 5) == Some(1 << 4)), "12개 밀기: {:?}", bot.block(18, 4, 5));
    assert!(bot.until(2.0, |b| b.block(6, 4, 5) == Some(34 << 4 | 5)), "머리 34: {:?}", bot.block(6, 4, 5));
    // 수축: 머리 사라지고 블록은 그대로
    setblock(&mut bot, 4, 4, 5, "air", None);
    assert!(bot.until(4.0, |b| b.block(6, 4, 5) == Some(0)), "수축 머리 제거: {:?}", bot.block(6, 4, 5));
    assert_eq!(bot.block(7, 4, 5), Some(1 << 4), "일반 피스톤은 안 당김");

    // 13개는 못 민다: 피스톤 (5,4,9) 동쪽, 블록 6..18, 19는 공기
    setblock(&mut bot, 5, 4, 9, "piston", Some(5));
    for x in 6..=18 {
        setblock(&mut bot, x, 4, 9, "stone", None);
    }
    assert!(bot.until(3.0, |b| b.block(18, 4, 9) == Some(1 << 4)), "13개 준비");
    setblock(&mut bot, 4, 4, 9, "redstone_block", None);
    bot.pump(1.0);
    assert_eq!(bot.block(5, 4, 9), Some(33 << 4 | 5), "13개는 확장 안 함: {:?}", bot.block(5, 4, 9));
    assert_eq!(bot.block(6, 4, 9), Some(1 << 4), "앞 블록 그대로");
    setblock(&mut bot, 4, 4, 9, "air", None);

    // 끈끈이 당기기: (5,4,13) 동쪽, 확장 뒤 (7)의 돌을 수축 때 (6)으로
    setblock(&mut bot, 5, 4, 13, "sticky_piston", Some(5));
    setblock(&mut bot, 7, 4, 13, "stone", None);
    bot.pump(0.3);
    setblock(&mut bot, 4, 4, 13, "redstone_block", None);
    assert!(bot.until(4.0, |b| b.block(6, 4, 13) == Some(34 << 4 | 5 | 8)), "끈끈이 머리: {:?}", bot.block(6, 4, 13));
    setblock(&mut bot, 4, 4, 13, "air", None);
    assert!(bot.until(4.0, |b| b.block(6, 4, 13) == Some(1 << 4)), "끈끈이 당김: {:?}", bot.block(6, 4, 13));
    assert_eq!(bot.block(7, 4, 13), Some(0), "원래 자리 비움");

    // 끈끈이 + 앞에 아무것도 없음: 확장/수축 뒤 머리가 남지 않는다
    setblock(&mut bot, 5, 4, 17, "sticky_piston", Some(5));
    bot.pump(0.3);
    setblock(&mut bot, 4, 4, 17, "redstone_block", None);
    assert!(bot.until(4.0, |b| b.block(6, 4, 17) == Some(34 << 4 | 13)), "빈 끈끈이 머리: {:?}", bot.block(6, 4, 17));
    setblock(&mut bot, 4, 4, 17, "air", None);
    assert!(bot.until(4.0, |b| b.block(6, 4, 17) == Some(0) && b.block(5, 4, 17) == Some(29 << 4 | 5)), "빈 끈끈이 수축: {:?} {:?}", bot.block(6, 4, 17), bot.block(5, 4, 17));

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 4. 피스톤 규칙 (흑요석·슬라임·준연결·0틱) ─────────

#[test]
fn piston_rules_obsidian_slime_qc_zero_tick() {
    let dir = tmp("rs-piston-rules");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    // 흑요석은 못 민다 (als.a canPush 첫 줄: afi.Z = obsidian)
    setblock(&mut bot, 5, 4, 5, "piston", Some(5));
    setblock(&mut bot, 6, 4, 5, "obsidian", None);
    bot.pump(0.4);
    setblock(&mut bot, 4, 4, 5, "redstone_block", None);
    bot.pump(1.0);
    assert_eq!(bot.block(5, 4, 5), Some(33 << 4 | 5), "흑요석 앞에서는 확장 안 함");
    assert_eq!(bot.block(6, 4, 5), Some(49 << 4), "흑요석 그대로");
    setblock(&mut bot, 4, 4, 5, "air", None);
    bot.pump(0.3);

    // 슬라임에 붙은 블록도 같이 밀린다 (alw.a 의 canAddBlockLine). 공중에서 (바닥에 붙으면 바닥까지 끌린다)
    setblock(&mut bot, 5, 6, 5, "piston", Some(5));
    setblock(&mut bot, 6, 6, 5, "slime", None);
    setblock(&mut bot, 6, 6, 6, "stone", None);
    bot.pump(0.4);
    setblock(&mut bot, 4, 6, 5, "redstone_block", None);
    assert!(bot.until(4.0, |b| b.block(7, 6, 5) == Some(165 << 4)), "슬라임 밀기: {:?}", bot.block(7, 6, 5));
    assert!(bot.until(2.0, |b| b.block(7, 6, 6) == Some(1 << 4)), "슬라임에 붙은 돌: {:?}", bot.block(7, 6, 6));
    assert_eq!(bot.block(6, 6, 6), Some(0), "원래 자리 비움");
    setblock(&mut bot, 4, 6, 5, "air", None);
    bot.pump(1.0);

    // 준연결: 피스톤 위 칸의 옆면 전원 (als.a(adm,cj,cq) 두 번째 갈래)
    setblock(&mut bot, 5, 4, 9, "piston", Some(5));
    setblock(&mut bot, 5, 5, 9, "stone", None);
    setblock(&mut bot, 5, 5, 10, "redstone_block", None);
    assert!(bot.until(4.0, |b| b.block(5, 4, 9) == Some(33 << 4 | 13)), "준연결 확장: {:?}", bot.block(5, 4, 9));
    assert!(bot.until(2.0, |b| b.block(6, 4, 9) == Some(34 << 4 | 5)), "준연결 머리");
    setblock(&mut bot, 5, 5, 10, "air", None);
    bot.pump(1.0);

    // 0틱 펄스: 같은 틱에 켜고 끄면 정품은 아예 움직이지 않는다 — 블록 이벤트(le.ak)가 틱 끝에 전원을
    // 다시 보고 버린다 (als.a(adm,cj,alz,int,int)). 정품 server.jar 캡처 c1101-redcmp sp_0tick.
    setblock(&mut bot, 5, 4, 13, "sticky_piston", Some(5));
    setblock(&mut bot, 6, 4, 13, "stone", None);
    bot.pump(0.4);
    setblock(&mut bot, 4, 4, 13, "redstone_block", None);
    setblock(&mut bot, 4, 4, 13, "air", None);
    bot.pump(1.2);
    assert_eq!(bot.block(5, 4, 13), Some(29 << 4 | 5), "0틱 뒤 수축: {:?}", bot.block(5, 4, 13));
    assert_eq!(bot.block(6, 4, 13), Some(1 << 4), "돌 그대로");
    assert_eq!(bot.block(7, 4, 13), Some(0), "0틱 펄스는 밀지 않는다");

    // 머리를 부수면 뒤의 확장된 피스톤도 사라진다 (alt.b breakBlock)
    setblock(&mut bot, 5, 4, 17, "piston", Some(5));
    setblock(&mut bot, 4, 4, 17, "redstone_block", None);
    assert!(bot.until(3.0, |b| b.block(6, 4, 17) == Some(34 << 4 | 5)), "머리 설치");
    bot.moveto(6.5, 4.0, 18.5, true);
    bot.pump(0.2);
    bot.dig(0, 6, 4, 17);
    bot.dig(2, 6, 4, 17);
    assert!(bot.until(3.0, |b| b.block(6, 4, 17) == Some(0) && b.block(5, 4, 17) == Some(0)), "머리+피스톤: {:?} {:?}", bot.block(6, 4, 17), bot.block(5, 4, 17));

    // 피스톤 본체를 부수면 머리도 사라진다 (alt.a onNeighborBlockChange)
    setblock(&mut bot, 5, 4, 21, "piston", Some(5));
    setblock(&mut bot, 4, 4, 21, "redstone_block", None);
    assert!(bot.until(3.0, |b| b.block(6, 4, 21) == Some(34 << 4 | 5)), "머리 설치 2");
    bot.moveto(5.5, 4.0, 22.5, true);
    bot.pump(0.2);
    bot.dig(0, 5, 4, 21);
    bot.dig(2, 5, 4, 21);
    assert!(bot.until(3.0, |b| b.block(5, 4, 21) == Some(0) && b.block(6, 4, 21) == Some(0)), "본체+머리: {:?} {:?}", bot.block(5, 4, 21), bot.block(6, 4, 21));

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 5. 피스톤 패킷 순서·엔티티 밀기 ─────────

#[test]
fn piston_packet_order_and_entity_push() {
    let dir = tmp("rs-piston-pkt");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    setblock(&mut bot, 5, 4, 5, "piston", Some(5));
    bot.pump(0.4);
    // 플레이어를 머리 자리(6)에 세운다
    bot.moveto(6.5, 4.0, 5.5, true);
    bot.pump(0.3);
    let before = bot.pos;
    setblock(&mut bot, 4, 4, 5, "redstone_block", None);
    assert!(bot.until(4.0, |b| b.block(6, 4, 5) == Some(34 << 4 | 5)), "확장: {:?}", bot.block(6, 4, 5));
    // 엔티티 밀기 (alu.a updatePushedObjects)
    assert!(bot.pos.0 > before.0 + 0.5, "피스톤이 플레이어를 민다: {:?} → {:?}", before, bot.pos);

    // S24 가 먼저, 그 뒤에 S23/S22 (정품 WorldServer.tick: ak() 가 chunkMap.b() 다음 틱보다 먼저)
    let mut s24 = None;
    let mut s23 = None;
    for (k, p) in bot.log.iter().enumerate() {
        let mut q = Buf::new(p);
        match q.varint().unwrap() {
            0x24 => {
                if s24.is_none() && q.pos().ok() == Some((5, 4, 5)) {
                    let ev = q.u8().unwrap_or(9);
                    let _ = q.u8();
                    let blk = q.varint().unwrap_or(0);
                    if ev == 0 && blk == 33 {
                        s24 = Some(k);
                    }
                }
            }
            0x23 => {
                if s23.is_none() && q.pos().ok() == Some((5, 4, 5)) && q.varint().ok() == Some(33 << 4 | 13) {
                    s23 = Some(k);
                }
            }
            0x22 => {
                let _cx = q.i32().unwrap_or(0);
                let _cz = q.i32().unwrap_or(0);
                let n = q.varint().unwrap_or(0);
                for _ in 0..n {
                    let xz = q.u8().unwrap_or(0);
                    let y = q.u8().unwrap_or(0);
                    let st = q.varint().unwrap_or(0);
                    if s23.is_none() && y == 4 && (xz >> 4) as i32 == 5 && (xz & 15) as i32 == 5 && st == 33 << 4 | 13 {
                        s23 = Some(k);
                    }
                }
            }
            _ => {}
        }
    }
    let (a, b) = (s24.expect("S24 확장"), s23.expect("S23/S22 확장 상태"));
    assert!(a < b, "S24({a}) 가 S23({b}) 보다 먼저여야 한다");

    // 움직이는 머리: 1틱 뒤 36 + Piston 타일(S35 progress), 2틱 뒤 실제 머리 블록
    let mut s35 = false;
    for p in &bot.log {
        let mut q = Buf::new(p);
        if q.varint().ok() != Some(0x35) {
            continue;
        }
        if q.pos().ok() != Some((6, 4, 5)) {
            continue;
        }
        let _ = q.u8();
        if p.windows(6).any(|w| w == b"Piston") {
            s35 = true;
        }
    }
    assert!(s35, "움직이는 블록 타일 S35(Piston)");

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 6. 압력판·디스펜서·TNT ─────────

#[test]
fn pressure_plate_dispenser_and_tnt() {
    let dir = tmp("rs-sensor");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    // 돌 압력판 (2,4,2) + 램프 (3,4,2)
    setblock(&mut bot, 2, 4, 2, "stone_pressure_plate", None);
    setblock(&mut bot, 3, 4, 2, "redstone_lamp", None);
    assert!(bot.until(3.0, |b| b.block(2, 4, 2) == Some(70 << 4)), "압력판 설치");
    bot.moveto(2.5, 4.0625, 2.5, true);
    assert!(bot.until(3.0, |b| b.block(3, 4, 2) == Some(124 << 4)), "밟으면 램프: {:?}", bot.block(3, 4, 2));
    bot.moveto(2.5, 4.0, 4.5, true);
    assert!(bot.until(3.0, |b| b.block(3, 4, 2) == Some(123 << 4)), "떠나면 꺼짐");

    // 음 블록: 전원이 들어오면 S24 (블록 25, 동작 0)
    setblock(&mut bot, 3, 4, 4, "noteblock", None);
    assert!(bot.until(3.0, |b| b.block(3, 4, 4) == Some(25 << 4)), "음 블록 설치");
    setblock(&mut bot, 2, 4, 4, "redstone_block", None);
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| {
        if p[0] != 0x24 { return false; }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        if q.pos().ok() != Some((3, 4, 4)) { return false; }
        let ev = q.u8().unwrap_or(9);
        let _note = q.u8().unwrap_or(0);
        ev == 0 && q.varint().ok() == Some(25)
    })), "음 블록 S24");
    setblock(&mut bot, 2, 4, 4, "air", None);

    // 디스펜서 화살: (5,4,5) 동쪽
    setblock(&mut bot, 5, 4, 5, "dispenser", Some(5));
    // 64개 넣고 한 번 켜면 정확히 한 발 (agg.f: 동작이 더미에서 하나만 뗀다), 다시 켜면 한 발 더
    bot.chat("/replaceitem block 5 4 5 slot.container.0 minecraft:arrow 64");
    bot.pump(0.3);
    let arrows = |b: &Bot| object_types(b).iter().filter(|&&t| t == 60).count();
    setblock(&mut bot, 4, 4, 5, "redstone_block", None);
    assert!(bot.until(4.0, |b| arrows(b) >= 1), "화살 S0E 60: {:?}", object_types(&bot));
    bot.pump(1.0);
    assert_eq!(arrows(&bot), 1, "한 번 켜면 한 발만");
    setblock(&mut bot, 4, 4, 5, "air", None);
    bot.pump(0.5);
    setblock(&mut bot, 4, 4, 5, "redstone_block", None);
    assert!(bot.until(4.0, |b| arrows(b) >= 2), "두 번째 펄스 한 발");
    bot.pump(1.0);
    assert_eq!(arrows(&bot), 2, "두 번 켜면 두 발");
    setblock(&mut bot, 4, 4, 5, "air", None);

    // 디스펜서 물 양동이: (5,4,7) 동쪽
    setblock(&mut bot, 5, 4, 7, "dispenser", Some(5));
    bot.chat("/replaceitem block 5 4 7 slot.container.0 minecraft:water_bucket 1");
    bot.pump(0.3);
    setblock(&mut bot, 4, 4, 7, "redstone_block", None);
    assert!(bot.until(4.0, |b| b.block(6, 4, 7) == Some(8 << 4)), "물 붓기: {:?}", bot.block(6, 4, 7));
    setblock(&mut bot, 4, 4, 7, "air", None);

    // TNT: (10,4,10) 옆 돌, 전원 → 80틱 뒤 폭발
    setblock(&mut bot, 20, 4, 20, "tnt", None);
    setblock(&mut bot, 21, 4, 20, "stone", None);
    setblock(&mut bot, 19, 4, 20, "redstone_block", None);
    assert!(bot.until(8.0, |b| b.has(0x27)), "S27 폭발");
    bot.pump(0.6);
    // 64칸 넘게 바뀌면 서버가 청크를 통째로 다시 보낸다 → blocks 맵이 아니라 chunks 로 확인
    assert_ne!(chunk_block(&bot, 20, 4, 20).map(|s| s >> 4), Some(46), "TNT 자리 폭발");
    assert_ne!(chunk_block(&bot, 21, 4, 20).map(|s| s >> 4), Some(1), "옆 돌 부서짐");

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
