//! 헤드리스 시험: 탈것 레인 (광산 수레·보트). 127.0.0.1:0 서버 + 프로토콜 봇.
//! 레일 모양·이동, 타기 S1B, 동력/감지/작동 레일, 상자·호퍼 창, TNT 수레 폭발, 보트 저장.

mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::{Buf, Item, Out};
use mc189_isrv::{start, NewWorld, Options};

fn flat(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "탈것".into(), seed: 42, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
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

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
struct Spawn {
    eid: i32,
    ty: u8,
    data: i32,
    x: f64,
    y: f64,
    z: f64,
}

fn objects(b: &Bot) -> Vec<Spawn> {
    let mut v = Vec::new();
    for p in &b.log {
        if p[0] != 0x0E {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        let eid = q.varint().unwrap();
        let ty = q.u8().unwrap();
        let x = q.i32().unwrap() as f64 / 32.0;
        let y = q.i32().unwrap() as f64 / 32.0;
        let z = q.i32().unwrap() as f64 / 32.0;
        q.i8().unwrap();
        q.i8().unwrap();
        let data = q.i32().unwrap();
        v.push(Spawn { eid, ty, data, x, y, z });
    }
    v
}

fn attaches(b: &Bot) -> Vec<(i32, i32)> {
    let mut v = Vec::new();
    for p in &b.log {
        if p[0] != 0x1B {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        v.push((q.i32().unwrap(), q.i32().unwrap()));
    }
    v
}

/// 클라가 보는 엔티티 자리 (1/32 단위로 쌓음): S0E 생성 → S15/S17 상대 이동 · S18 텔레포트.
/// ---- c1102 ---- 정품 lh 대로 수레는 이제 상대 이동으로 간다 (예전엔 틱마다 S18 만 봤다)
fn positions(b: &Bot, eid: i32) -> Vec<(f64, f64, f64)> {
    let mut v = Vec::new();
    let mut at: Option<(i32, i32, i32)> = None;
    for p in &b.log {
        let mut q = Buf::new(p);
        q.varint().unwrap();
        match p[0] {
            0x0E | 0x18 | 0x15 | 0x17 => {}
            _ => continue,
        }
        let e = q.varint().unwrap();
        if e != eid {
            continue;
        }
        match p[0] {
            0x0E => {
                q.u8().unwrap();
                at = Some((q.i32().unwrap(), q.i32().unwrap(), q.i32().unwrap()));
            }
            0x18 => at = Some((q.i32().unwrap(), q.i32().unwrap(), q.i32().unwrap())),
            _ => {
                let (dx, dy, dz) = (q.i8().unwrap() as i32, q.i8().unwrap() as i32, q.i8().unwrap() as i32);
                if let Some(a) = at.as_mut() {
                    *a = (a.0 + dx, a.1 + dy, a.2 + dz);
                }
            }
        }
        if let Some(a) = at {
            v.push((a.0 as f64 / 32.0, a.1 as f64 / 32.0, a.2 as f64 / 32.0));
        }
    }
    v
}

/// ---- c1102 ---- 이 엔티티에 온 패킷 id 들 (S08 은 eid 가 없어 따로 셈)
fn entity_packets(b: &Bot, eid: i32) -> Vec<u8> {
    let mut v = Vec::new();
    for p in &b.log {
        if !matches!(p[0], 0x12 | 0x14 | 0x15 | 0x16 | 0x17 | 0x18) {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        if q.varint().unwrap() == eid {
            v.push(p[0]);
        }
    }
    v
}

fn velocities(b: &Bot, eid: i32) -> Vec<(f64, f64, f64)> {
    let mut v = Vec::new();
    for p in &b.log {
        if p[0] != 0x12 {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        let e = q.varint().unwrap();
        if e != eid {
            continue;
        }
        v.push((q.i16().unwrap() as f64 / 8000.0, q.i16().unwrap() as f64 / 8000.0, q.i16().unwrap() as f64 / 8000.0));
    }
    v
}

fn windows(b: &Bot) -> Vec<(u8, String, u8)> {
    let mut v = Vec::new();
    for p in &b.log {
        if p[0] != 0x2D {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        let id = q.u8().unwrap();
        let gui = q.string(32767).unwrap();
        let _title = q.string(32767).unwrap();
        let n = q.u8().unwrap();
        v.push((id, gui, n));
    }
    v
}

fn slot_sets(b: &Bot, window: u8) -> Vec<(i16, Option<Item>)> {
    let mut v = Vec::new();
    for p in &b.log {
        if p[0] != 0x2F {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        let w = q.i8().unwrap() as u8;
        if w != window {
            continue;
        }
        let s = q.i16().unwrap();
        let it = q.slot().unwrap();
        v.push((s, it));
    }
    v
}

fn window_items(b: &Bot, window: u8) -> Vec<Option<Item>> {
    for p in &b.log {
        if p[0] != 0x30 {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        let w = q.u8().unwrap();
        if w != window {
            continue;
        }
        let n = q.i16().unwrap();
        return (0..n).map(|_| q.slot().unwrap()).collect();
    }
    Vec::new()
}


fn window_title(b: &Bot, gui: &str) -> Option<String> {
    for p in &b.log {
        if p[0] != 0x2D {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        q.u8().unwrap();
        let g = q.string(32767).unwrap();
        if g != gui {
            continue;
        }
        return Some(q.string(32767).unwrap());
    }
    None
}

fn explosions(b: &Bot) -> usize {
    b.log.iter().filter(|p| p[0] == 0x27).count()
}

/// 청크 원본에서 읽기 (폭발처럼 여러 칸이 한꺼번에 바뀌면 S21 청크 재전송이 와서
/// 예전 S23 blocks 맵이 남을 수 있다)
fn chunk_block(b: &Bot, x: i32, y: i32, z: i32) -> Option<u16> {
    let c = b.chunks.get(&(x >> 4, z >> 4))?;
    Some(c[((y as usize) << 8) | (((z & 15) as usize) << 4) | (x & 15) as usize])
}

fn click(b: &mut Bot, window: u8, slot: i16, button: u8, action: i16, mode: u8, claimed: Option<&Item>) {
    let mut o = Out::id(0x0E);
    o.u8(window).i16(slot).u8(button).i16(action).u8(mode).slot(claimed);
    b.send(o);
}

fn use_entity(b: &mut Bot, target: i32, action: i32) {
    let mut o = Out::id(0x02);
    o.varint(target).varint(action);
    b.send(o);
}

fn steer(b: &mut Bot, side: f32, forward: f32, flags: u8) {
    let mut o = Out::id(0x0C);
    o.f32(side).f32(forward).u8(flags);
    b.send(o);
}

fn hold(b: &mut Bot, item: Item) {
    b.creative_slot(36, Some(item));
}

// ───────── 1. 수레 설치·타기·레일 ─────────

#[test]
fn minecart_spawn_ride_powered_detector_activator() {
    let dir = tmp("vehicle-minecart");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    // z 축 직선 레일 (meta 0 = north_south), z=1..8 동력, z=9 감지, z=12 작동
    for z in 0..=12 {
        setblock(&mut bot, 0, 4, z, "rail", None);
    }
    for z in 1..=8 {
        setblock(&mut bot, 0, 4, z, "golden_rail", None);
        setblock(&mut bot, 1, 4, z, "redstone_block", None);
    }
    setblock(&mut bot, 0, 4, 9, "detector_rail", None);
    setblock(&mut bot, -1, 4, 9, "redstone_lamp", None);
    setblock(&mut bot, 0, 4, 12, "activator_rail", None);
    setblock(&mut bot, 1, 4, 12, "redstone_block", None);
    assert!(bot.until(3.0, |b| b.block(0, 4, 1) == Some(27 << 4 | 8)), "동력 레일 켜짐: {:?}", bot.block(0, 4, 1));
    assert_eq!(bot.block(0, 4, 0), Some(66 << 4), "직선 레일 모양 0");
    assert_eq!(bot.block(0, 4, 9), Some(28 << 4), "감지 레일 꺼짐");

    // 아이템 우클릭으로 수레 설치 (aad ItemMinecart)
    hold(&mut bot, Item::new(328, 1, 0));
    bot.place(0, 4, 0, 1, Some(Item::new(328, 1, 0)));
    assert!(bot.until(3.0, |b| objects(b).iter().any(|s| s.ty == 10 && s.data == 0)), "수레 S0E: {:?}", objects(&bot));
    let cart = objects(&bot).into_iter().find(|s| s.ty == 10 && s.data == 0).unwrap().eid;

    // 타기 C02 0 → S1B
    use_entity(&mut bot, cart, 0);
    assert!(bot.until(3.0, |b| attaches(b).iter().any(|&(_, v)| v == cart)), "타기 S1B: {:?}", attaches(&bot));

    // C0C 앞으로 → +z 로 움직이고 동력 레일에서 0.4 근처
    steer(&mut bot, 0.0, 1.0, 0);
    assert!(bot.until(5.0, |b| positions(b, cart).iter().any(|p| p.2 > 2.0)), "레일 이동: {:?}", positions(&bot, cart));
    let vmax = velocities(&bot, cart).iter().map(|v| (v.0 * v.0 + v.2 * v.2).sqrt()).fold(0.0, f64::max);
    // va.a: 탄 사람이 있으면 *이번 이동량*에만 0.75 를 곱하고 m() 0.4 로 자른다 — motion 자체는 동력 레일에서 틱마다
    // +0.06·×0.997 로 계속 커진다 (정품 server.jar 실측 S12: 1277→1753→2228…/8000). ---- c1102 ---- 예전 판정 0.18..0.26 은
    // motion 을 이동량으로 덮어쓰던 isrv 버그의 값이었다
    let pos = positions(&bot, cart);
    let step = pos.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].2 - w[0].2).powi(2)).sqrt()).fold(0.0, f64::max);
    eprintln!("[수치] 동력 레일 탄 수레 S12 최고 {vmax:.4}, 자리 패킷 사이 최대 이동 {step:.4}");
    assert!(vmax > 0.4, "동력 레일 탄 수레 motion {vmax:.4} — 정품은 0.4 를 넘어 계속 커진다");
    // 감지 레일이 켜졌다가 꺼진다
    assert!(bot.until(3.0, |b| b.block(0, 4, 9) == Some(28 << 4 | 8)), "감지 레일 켜짐: {:?}", bot.block(0, 4, 9));
    assert!(bot.until(3.0, |b| b.block(-1, 4, 9) == Some(124 << 4)), "감지 레일 → 램프: {:?}", bot.block(-1, 4, 9));
    assert!(bot.until(3.0, |b| b.block(0, 4, 9) == Some(28 << 4)), "감지 레일 20틱 뒤 꺼짐: {:?}", bot.block(0, 4, 9));
    assert!(bot.until(3.0, |b| b.block(-1, 4, 9) == Some(123 << 4)), "감지 레일 → 램프 꺼짐: {:?}", bot.block(-1, 4, 9));
    // 작동 레일이 사람을 내린다
    assert!(bot.until(3.0, |b| attaches(b).iter().any(|&(_, v)| v == -1)), "작동 레일 내리기: {:?}", attaches(&bot));

    // 저장 후 다시 열기: 수레가 청크 Entities 에 남는다
    drop(bot);
    std::thread::sleep(std::time::Duration::from_millis(200));
    h.stop();
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    assert!(bot.until(5.0, |b| objects(b).iter().any(|s| s.ty == 10 && s.data == 0)), "저장된 수레: {:?}", objects(&bot));

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 1b. 화로 수레 연료 ─────────

#[test]
fn furnace_minecart_coal_pushes() {
    let dir = tmp("vehicle-furnace");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    // 수레 북쪽에 서서 남쪽(+z)으로 밀리게
    bot.moveto(0.5, 4.0, -1.5, true);
    bot.pump(0.2);
    for z in 0..=3 {
        setblock(&mut bot, 0, 4, z, "rail", None);
    }
    hold(&mut bot, Item::new(343, 1, 0));
    bot.place(0, 4, 0, 1, Some(Item::new(343, 1, 0)));
    assert!(bot.until(3.0, |b| objects(b).iter().any(|s| s.ty == 10 && s.data == 2)), "화로 수레: {:?}", objects(&bot));
    let cart = objects(&bot).into_iter().find(|s| s.ty == 10 && s.data == 2).unwrap().eid;

    // 석탄 우클릭 → 연료 3600, 플레이어 반대 방향으로 민다 (ve.e)
    hold(&mut bot, Item::new(263, 1, 0));
    use_entity(&mut bot, cart, 0);
    assert!(bot.until(4.0, |b| positions(b, cart).iter().any(|p| p.2 > 0.8)), "화로 수레 밀기: {:?}", positions(&bot, cart));

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 2. 상자·호퍼 수레 창 ─────────

#[test]
fn chest_and_hopper_minecart_windows() {
    let dir = tmp("vehicle-chest");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(2.5, 4.0, 3.5, true);
    bot.pump(0.2);
    setblock(&mut bot, 2, 4, 2, "rail", None);
    bot.pump(0.2);

    hold(&mut bot, Item::new(342, 1, 0));
    bot.place(2, 4, 2, 1, Some(Item::new(342, 1, 0)));
    assert!(bot.until(3.0, |b| objects(b).iter().any(|s| s.ty == 10 && s.data == 1)), "상자 수레: {:?}", objects(&bot));
    let cart = objects(&bot).into_iter().find(|s| s.ty == 10 && s.data == 1).unwrap().eid;

    // 우클릭 → 상자 창 (수레 27칸, 클라가 플레이어 36칸을 덧붙인다)
    use_entity(&mut bot, cart, 0);
    assert!(bot.until(3.0, |b| windows(b).iter().any(|(_, g, n)| g == "minecraft:chest" && *n == 27)), "상자 창: {:?}", windows(&bot));
    assert!(window_title(&bot, "minecraft:chest").is_some_and(|t| t.contains("container.minecart")), "상자 수레 제목: {:?}", window_title(&bot, "minecraft:chest"));
    let win = windows(&bot).iter().find(|(_, g, _)| g == "minecraft:chest").unwrap().0;

    // 플레이어 핫바 첫 칸(54) → 수레 0번 칸
    hold(&mut bot, Item::new(1, 64, 0));
    bot.pump(0.2);
    let stone = Item::new(1, 64, 0);
    click(&mut bot, win, 54, 0, 1, 0, Some(&stone));
    click(&mut bot, win, 0, 0, 2, 0, None);
    assert!(bot.until(3.0, |b| slot_sets(b, win).iter().any(|(s, it)| *s == 0 && it.as_ref() == Some(&stone))), "수레 칸에 돌: {:?}", slot_sets(&bot, win));

    // 닫았다 다시 열어도 남아 있다
    let mut o = Out::id(0x0D);
    o.u8(win);
    bot.send(o);
    bot.pump(0.2);
    use_entity(&mut bot, cart, 0);
    assert!(bot.until(3.0, |b| windows(b).iter().filter(|(_, g, _)| g == "minecraft:chest").count() >= 2), "다시 연 상자 창");
    let win2 = windows(&bot).iter().filter(|(_, g, _)| g == "minecraft:chest").last().unwrap().0;
    assert!(bot.until(3.0, |b| window_items(b, win2).first().cloned().flatten() == Some(stone.clone())), "다시 열어도 돌: {:?}", window_items(&bot, win2));

    // 호퍼 수레: 5칸
    let mut o = Out::id(0x0D);
    o.u8(win2);
    bot.send(o);
    bot.pump(0.2);
    hold(&mut bot, Item::new(408, 1, 0));
    setblock(&mut bot, 3, 4, 2, "rail", None);
    bot.place(3, 4, 2, 1, Some(Item::new(408, 1, 0)));
    assert!(bot.until(3.0, |b| objects(b).iter().any(|s| s.ty == 10 && s.data == 5)), "호퍼 수레: {:?}", objects(&bot));
    let hopper = objects(&bot).into_iter().find(|s| s.ty == 10 && s.data == 5).unwrap().eid;
    use_entity(&mut bot, hopper, 0);
    assert!(bot.until(3.0, |b| windows(b).iter().any(|(_, g, n)| g == "minecraft:hopper" && *n == 5)), "호퍼 창: {:?}", windows(&bot));

    // 위 상자에서 하나 당긴다 (vf.D → alj.a(ali))
    let winh = windows(&bot).iter().filter(|(_, g, _)| g == "minecraft:hopper").last().unwrap().0;
    let mut o = Out::id(0x0D);
    o.u8(winh);
    bot.send(o);
    setblock(&mut bot, 3, 5, 2, "chest", None);
    bot.chat("/replaceitem block 3 5 2 slot.container.0 minecraft:stone 1");
    bot.pump(1.0);
    use_entity(&mut bot, hopper, 0);
    assert!(bot.until(3.0, |b| windows(b).iter().filter(|(_, g, _)| g == "minecraft:hopper").count() >= 2), "호퍼 다시 열기");
    let winh2 = windows(&bot).iter().filter(|(_, g, _)| g == "minecraft:hopper").last().unwrap().0;
    assert!(bot.until(3.0, |b| window_items(b, winh2).first().cloned().flatten() == Some(Item::new(1, 1, 0))), "호퍼가 위 상자에서 당김: {:?}", window_items(&bot, winh2));

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 3. TNT 수레 + 작동 레일 ─────────

#[test]
fn tnt_minecart_activator_explodes() {
    let dir = tmp("vehicle-tnt");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(6.5, 4.0, 6.5, true);
    bot.pump(0.2);
    setblock(&mut bot, 4, 4, 4, "activator_rail", None);
    setblock(&mut bot, 5, 4, 4, "redstone_block", None);
    assert!(bot.until(3.0, |b| b.block(4, 4, 4) == Some(157 << 4 | 8)), "작동 레일 켜짐: {:?}", bot.block(4, 4, 4));

    hold(&mut bot, Item::new(407, 1, 0));
    bot.place(4, 4, 4, 1, Some(Item::new(407, 1, 0)));
    assert!(bot.until(3.0, |b| objects(b).iter().any(|s| s.ty == 10 && s.data == 3)), "TNT 수레: {:?}", objects(&bot));
    // 80틱 뒤 폭발 S27
    assert!(bot.until(6.0, |b| explosions(b) > 0), "TNT 수레 폭발");
    assert!(bot.until(3.0, |b| chunk_block(b, 4, 4, 4) == Some(0)), "레일이 폭발에 날아감: {:?}", chunk_block(&bot, 4, 4, 4));
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 3b. 명령 블록 수레 (vc) ─────────

#[test]
fn command_minecart_runs_on_powered_activator() {
    let dir = tmp("vehicle-cmdcart");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(6.5, 4.0, 6.5, true);
    bot.pump(0.2);
    // 꺼진 작동 레일 위에 놓고 명령을 넣는다
    setblock(&mut bot, 4, 4, 4, "activator_rail", None);
    hold(&mut bot, Item::new(422, 1, 0));
    bot.place(4, 4, 4, 1, Some(Item::new(422, 1, 0)));
    assert!(bot.until(3.0, |b| objects(b).iter().any(|s| s.ty == 10 && s.data == 6)), "명령 블록 수레: {:?}", objects(&bot));
    let eid = objects(&bot).iter().find(|s| s.ty == 10 && s.data == 6).unwrap().eid;
    // C17 MC|AdvCdm 종류 1: 엔티티 번호 + 명령 + TrackOutput
    let mut data = vec![1u8];
    data.extend_from_slice(&eid.to_be_bytes());
    let cmd = b"setblock ~ ~3 ~ gold_block";
    mc189_isrv::proto::put_varint(&mut data, cmd.len() as i32);
    data.extend_from_slice(cmd);
    data.push(1);
    let mut o = Out::id(0x17);
    o.string("MC|AdvCdm").bytes(&data);
    bot.send(o);
    // 메타 23 (문자열) 에 명령이 실려 온다, 저장 알림
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x1C && p.windows(cmd.len()).any(|w| w == cmd))), "메타 23 명령");
    assert!(bot.until(3.0, |b| b.chat.iter().any(|c| c.contains("advMode.setCommand.success"))), "저장 알림: {:?}", bot.chat);
    // 레일이 꺼져 있으면 실행 안 함
    bot.pump(0.5);
    assert_ne!(chunk_block(&bot, 4, 7, 4), Some(41 << 4), "꺼진 레일에서 실행됨");
    setblock(&mut bot, 5, 4, 4, "redstone_block", None);
    assert!(bot.until(4.0, |b| chunk_block(b, 4, 7, 4) == Some(41 << 4) || b.block(4, 7, 4) == Some(41 << 4)), "켜진 작동 레일에서 수레 자리 기준 실행: {:?}", bot.chat);
    // 출력이 메타 24 로: "[HH:mm:ss] " 가 붙은 채팅 JSON
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x1C && String::from_utf8_lossy(p).contains("\"extra\":[{\"translate\":\"commands.setblock.success\"}]"))), "메타 24 출력");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 4. 보트: 물 위 설치·타기·저장 ─────────

#[test]
fn boat_water_ride_and_save() {
    let dir = tmp("vehicle-boat");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(8.5, 4.0, 12.5, true);
    bot.pump(0.2);
    // 9×9 물 웅덩이
    for x in 6..=14 {
        for z in 6..=14 {
            setblock(&mut bot, x, 4, z, "water", None);
        }
    }
    bot.pump(0.3);
    assert!(matches!(bot.block(8, 4, 8), Some(128) | Some(144)), "물 원천: {:?}", bot.block(8, 4, 8));

    hold(&mut bot, Item::new(333, 1, 0));
    bot.place(8, 4, 8, 1, Some(Item::new(333, 1, 0)));
    assert!(bot.until(3.0, |b| objects(b).iter().any(|s| s.ty == 1)), "보트 S0E: {:?}", objects(&bot));
    let boat = objects(&bot).into_iter().find(|s| s.ty == 1).unwrap().eid;

    use_entity(&mut bot, boat, 0);
    assert!(bot.until(3.0, |b| attaches(b).iter().any(|&(_, v)| v == boat)), "보트 타기: {:?}", attaches(&bot));
    steer(&mut bot, 0.0, 1.0, 0);
    assert!(bot.until(5.0, |b| positions(b, boat).iter().any(|p| (p.0 - 8.5).abs() > 0.5 || (p.2 - 8.5).abs() > 0.5)), "보트 이동: {:?}", positions(&bot, boat));

    // Shift 로 내리기
    steer(&mut bot, 0.0, 0.0, 2);
    assert!(bot.until(3.0, |b| attaches(b).iter().any(|&(_, v)| v == -1)), "보트 내리기");

    // 저장 시험용 보트 하나 더 (안 타고 둔다). 내린 자리에서 12,4,12 는 사거리 밖이라 가까이 간다.
    // 내릴 때 S08 확인(C06)이 끝나야 다음 이동이 적용된다 (teleport_pending)
    bot.pump(0.4);
    bot.moveto(10.5, 4.0, 10.5, true);
    bot.pump(0.2);
    hold(&mut bot, Item::new(333, 1, 0));
    bot.place(12, 4, 12, 1, Some(Item::new(333, 1, 0)));
    assert!(bot.until(3.0, |b| objects(b).iter().filter(|s| s.ty == 1).count() >= 2), "보트 둘: {:?}", objects(&bot));

    // 저장 후 다시 열기: 보트가 다시 보인다 (정품 1.8.9 는 보트를 저장하지 않지만 지시서대로 저장)
    let before = objects(&bot).len();
    drop(bot);
    std::thread::sleep(std::time::Duration::from_millis(200));
    h.stop();
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    assert!(bot.until(5.0, |b| objects(b).iter().any(|s| s.ty == 1)), "저장된 보트: {:?}", objects(&bot));
    assert!(before >= 1);

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 5. 곡선·경사 레일 모양과 이동 ─────────

#[test]
fn minecart_curve_and_slope_shapes() {
    let dir = tmp("vehicle-curve");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);

    // 곡선: z 축 → x 축 (모양 9 north_east)
    for z in 0..=3 {
        setblock(&mut bot, 0, 4, z, "rail", None);
    }
    for x in 1..=3 {
        setblock(&mut bot, x, 4, 3, "rail", None);
    }
    for z in 1..=2 {
        setblock(&mut bot, 0, 4, z, "golden_rail", None);
        setblock(&mut bot, 1, 4, z, "redstone_block", None);
    }
    // 곡선 자리는 이웃이 모두 놓인 뒤 다시 계산된다
    setblock(&mut bot, 0, 4, 3, "rail", None);
    assert!(bot.until(3.0, |b| b.block(0, 4, 3) == Some(66 << 4 | 9)), "곡선 모양 9: {:?}", bot.block(0, 4, 3));
    assert_eq!(bot.block(1, 4, 3), Some(66 << 4 | 1), "동서 직선 모양 1");

    hold(&mut bot, Item::new(328, 1, 0));
    bot.place(0, 4, 0, 1, Some(Item::new(328, 1, 0)));
    assert!(bot.until(3.0, |b| objects(b).iter().any(|s| s.ty == 10 && s.data == 0)), "곡선 시험 수레");
    let cart = objects(&bot).into_iter().find(|s| s.ty == 10 && s.data == 0).unwrap().eid;
    use_entity(&mut bot, cart, 0);
    assert!(bot.until(3.0, |b| attaches(b).iter().any(|&(_, v)| v == cart)), "곡선 시험 타기");
    steer(&mut bot, 0.0, 1.0, 0);
    assert!(bot.until(6.0, |b| positions(b, cart).iter().any(|p| p.0 > 1.0)), "곡선에서 동쪽으로: {:?}", positions(&bot, cart));

    // 경사 시험은 수레에서 내려 가까이 간다
    steer(&mut bot, 0.0, 0.0, 2);
    bot.pump(0.2);
    bot.moveto(0.5, 4.0, 8.5, true);
    bot.pump(0.2);

    // 경사: 남쪽이 한 칸 높은 모양 5 (ascending_south) — 아래 레일 다음 칸이 y+1
    setblock(&mut bot, 0, 4, 8, "rail", None);
    setblock(&mut bot, 0, 4, 9, "rail", None);
    setblock(&mut bot, 0, 4, 10, "rail", None);
    setblock(&mut bot, 0, 5, 11, "rail", None);
    setblock(&mut bot, 0, 5, 12, "rail", None);
    setblock(&mut bot, 0, 4, 9, "golden_rail", None);
    setblock(&mut bot, 1, 4, 9, "redstone_block", None);
    assert!(bot.until(3.0, |b| b.block(0, 4, 10) == Some(66 << 4 | 5)), "경사 모양 5: {:?}", bot.block(0, 4, 10));
    bot.place(0, 4, 8, 1, Some(Item::new(328, 1, 0)));
    assert!(bot.until(3.0, |b| objects(b).iter().filter(|s| s.ty == 10 && s.data == 0).count() >= 2), "경사 시험 수레");
    let slope = objects(&bot).into_iter().filter(|s| s.ty == 10 && s.data == 0).last().unwrap().eid;
    use_entity(&mut bot, slope, 0);
    assert!(bot.until(3.0, |b| attaches(b).iter().any(|&(_, v)| v == slope)), "경사 시험 타기");
    steer(&mut bot, 0.0, 1.0, 0);
    assert!(bot.until(6.0, |b| positions(b, slope).iter().any(|p| p.1 > 4.5)), "경사 오르기: {:?}", positions(&bot, slope));

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── 6. 부수기: 피해 누적 40 ─────────

#[test]
fn minecart_break_accumulates_40() {
    let dir = tmp("vehicle-break");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.chat("/gamemode 0 host");
    bot.pump(0.2);
    bot.moveto(1.5, 4.0, 2.5, true);
    bot.pump(0.2);
    setblock(&mut bot, 0, 4, 0, "rail", None);
    bot.pump(0.2);
    bot.chat("/give host minecart 1");
    assert!(bot.until(3.0, |b| b.window[36].as_ref().is_some_and(|i| i.id == 328)), "수레 아이템: {:?}", bot.window[36]);
    bot.place(0, 4, 0, 1, Some(Item::new(328, 1, 0)));
    assert!(bot.until(3.0, |b| objects(b).iter().any(|s| s.ty == 10 && s.data == 0)), "부수기 시험 수레");
    let cart = objects(&bot).into_iter().find(|s| s.ty == 10 && s.data == 0).unwrap().eid;
    // 손 피해 1 → meta damage +10, 틱마다 1씩 줄어드므로 8대면 40 초과 (va.a(ow,float))
    for _ in 0..8 {
        use_entity(&mut bot, cart, 1);
        bot.pump(0.15);
    }
    assert!(bot.until(3.0, |b| b.destroyed.contains(&cart)), "수레 부서짐: {:?}", bot.destroyed);
    assert!(bot.until(3.0, |b| objects(b).iter().any(|s| s.ty == 2)), "수레 아이템 드롭: {:?}", objects(&bot));

    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

// ───────── c1102. 탄 수레 추적 패킷 (수레 버벅임) ─────────

/// 정품 server.jar 에서 탄 수레를 계측하면 클라가 받는 것은 틱마다 S15/S17 상대 이동(lh, 탄 사람의 C05 가
/// lm.java:154 에서 ai 를 세워 3틱을 안 기다림) + 바뀔 때만 S12 이고, 탄 사람에게 S08 은 없다.
/// 예전 isrv 는 틱마다 S18 텔레포트 + S12 + 탄 사람에게 S08 을 보내 클라 몸이 서버 수레 자리와
/// 클라 보간 수레 자리 사이를 오가며 한 틱 이동이 0.75 블록씩 튀었다 (수레 속도 0.18 인데).
#[test]
fn ridden_minecart_tracks_like_vanilla() {
    let dir = tmp("vehicle-cart-track");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    bot.chat("/fill 1 4 0 1 4 40 redstone_block");
    bot.chat("/fill 0 4 0 0 4 40 golden_rail");
    assert!(bot.until(3.0, |b| b.block(0, 4, 20) == Some(27 << 4 | 8)), "동력 레일: {:?}", bot.block(0, 4, 20));
    hold(&mut bot, Item::new(328, 1, 0));
    bot.place(0, 4, 0, 1, Some(Item::new(328, 1, 0)));
    assert!(bot.until(3.0, |b| objects(b).iter().any(|s| s.ty == 10 && s.data == 0)), "수레 S0E");
    let cart = objects(&bot).into_iter().find(|s| s.ty == 10 && s.data == 0).unwrap().eid;
    use_entity(&mut bot, cart, 0);
    assert!(bot.until(3.0, |b| attaches(b).iter().any(|&(_, v)| v == cart)), "타기 S1B");
    let start_pos = *positions(&bot, cart).last().unwrap();
    let mut seen = bot.log.len();
    let (mut s08, mut ticks) = (0, 0);
    // 탄 클라(bew.p)처럼 틱마다 C05 + C0C 를 보내며 1.5초 달린다
    for _ in 0..30 {
        let mut o = Out::id(0x05);
        o.f32(0.0).f32(0.0).bool(false);
        bot.send(o);
        steer(&mut bot, 0.0, 1.0, 0);
        bot.pump(0.05);
        ticks += 1;
        s08 += bot.log[seen..].iter().filter(|p| p[0] == 0x08).count();
        seen = bot.log.len();
    }
    let pk = entity_packets(&bot, cart);
    let rel = pk.iter().filter(|&&p| p == 0x15 || p == 0x17).count();
    let tp = pk.iter().filter(|&&p| p == 0x18).count();
    let vel = pk.iter().filter(|&&p| p == 0x12).count();
    let pos = positions(&bot, cart);
    let end = *pos.last().unwrap();
    let step = pos.windows(2).map(|w| (w[1].2 - w[0].2).abs()).fold(0.0, f64::max);
    eprintln!("[수치] 탄 수레 {ticks}틱: 상대이동 {rel} · S18 {tp} · S12 {vel} · 탄 사람 S08 {s08}, 간 거리 {:.2}, 패킷 사이 최대 {step:.4}", end.2 - start_pos.2);
    assert_eq!(s08, 0, "탄 사람에게 S08 (정품 pk.ak/va.al 은 안 보냄)");
    assert_eq!(tp, 0, "탄 수레를 S18 텔레포트로 보냄 (정품은 ±4 블록 안이면 S15/S17)");
    assert!(rel as f64 >= ticks as f64 * 0.6, "탄 수레 상대 이동이 틱마다 오지 않음: {rel}/{ticks}");
    assert!(end.2 - start_pos.2 > 3.0, "수레가 안 달림: {:?} → {:?}", start_pos, end);
    assert!(step <= 0.42, "패킷 하나에 {step:.4} 블록 — 틱마다(최대 0.4) 오지 않았다");
    // ---- c1102 ---- 때리기: va.a(ow, f) — 18 RollingDirection 1 → −1, 17 RollingAmplitude 10(그 틱 t_ 에서 9), ac() → S12.
    // S1C 는 추적기가 위치 패킷 뒤에 보낸다 (lh.b(), 데이터 감시가 바뀌면 3틱을 안 기다림 — lh.java:94)
    bot.chat("/gamemode 0");
    bot.pump(0.3);
    let before = metas(&bot, cart).len();
    let vel_before = velocities(&bot, cart).len();
    use_entity(&mut bot, cart, 1);
    assert!(bot.until(2.0, |b| metas(b, cart).len() > before), "때린 뒤 S1C");
    let m = &metas(&bot, cart)[before];
    eprintln!("[수치] 수레 때린 S1C {m:?}");
    assert!(m.iter().any(|&(i, v)| i == 18 && v == -1.0), "18 RollingDirection 뒤집기: {m:?}");
    assert!(m.iter().any(|&(i, v)| i == 17 && v == 9.0), "17 RollingAmplitude: {m:?}");
    assert!(velocities(&bot, cart).len() > vel_before, "ac() velocityChanged → S12");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// ---- c1102 ---- S1C(0x1C) 에서 (색인, 정수/실수) 를 읽는다 — 0 byte·1 short·2 int·3 float·4 string 만
fn metas(b: &Bot, eid: i32) -> Vec<Vec<(u8, f64)>> {
    let mut v = Vec::new();
    for p in &b.log {
        if p[0] != 0x1C {
            continue;
        }
        let mut q = Buf::new(p);
        q.varint().unwrap();
        if q.varint().unwrap() != eid {
            continue;
        }
        let mut one = Vec::new();
        loop {
            let k = q.u8().unwrap();
            if k == 0x7F {
                break;
            }
            let val = match k >> 5 {
                0 => q.i8().unwrap() as f64,
                1 => q.i16().unwrap() as f64,
                2 => q.i32().unwrap() as f64,
                3 => q.f32().unwrap() as f64,
                4 => {
                    q.string(32767).unwrap();
                    0.0
                }
                _ => break,
            };
            one.push((k & 31, val));
        }
        v.push(one);
    }
    v
}

/// 정품 server.jar 에서 탄 보트를 계측하면 클라가 받는 것은 틱마다 S15/S17 상대 이동 + 바뀔 때만 S12 이고 S18·S08 은 없다.
/// 예전 isrv 는 틱마다 S18 + S12 + 탄 사람에게 S08 을 보냈다 — 1.8.9 보트는 탄 사람 클라가 조종 물리를 돌리는데
/// S18 은 ux.a(…, true) 에서 클라 보트 자리를 덮고 motion 을 0 으로 만든다 (ux.java:110-122).
#[test]
fn ridden_boat_tracks_like_vanilla() {
    let dir = tmp("vehicle-boat-track");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.chat("/fill -6 4 -3 6 4 40 stone");
    bot.chat("/fill -5 4 -2 5 4 39 water");
    bot.pump(0.3);
    bot.moveto(-5.5, 5.0, 0.5, true);
    bot.pump(0.3);
    assert!(bot.until(3.0, |b| matches!(b.block(0, 4, 0), Some(128) | Some(144))), "물: {:?}", bot.block(0, 4, 0));
    hold(&mut bot, Item::new(333, 1, 0));
    bot.place(-3, 4, 0, 1, Some(Item::new(333, 1, 0)));
    assert!(bot.until(3.0, |b| objects(b).iter().any(|s| s.ty == 1)), "보트 S0E");
    let boat = objects(&bot).into_iter().find(|s| s.ty == 1).unwrap().eid;
    bot.pump(0.5);
    use_entity(&mut bot, boat, 0);
    assert!(bot.until(3.0, |b| attaches(b).iter().any(|&(_, v)| v == boat)), "보트 타기");
    let start_pos = *positions(&bot, boat).last().unwrap();
    let mut seen = bot.log.len();
    let (mut s08, mut ticks) = (0, 0);
    // 탄 클라(bew.p)처럼 틱마다 C05(yaw 0 = +z) + C0C 앞으로
    for _ in 0..40 {
        let mut o = Out::id(0x05);
        o.f32(0.0).f32(0.0).bool(false);
        bot.send(o);
        steer(&mut bot, 0.0, 0.98, 0);
        bot.pump(0.05);
        ticks += 1;
        s08 += bot.log[seen..].iter().filter(|p| p[0] == 0x08).count();
        seen = bot.log.len();
    }
    let pk = entity_packets(&bot, boat);
    let rel = pk.iter().filter(|&&p| p == 0x15 || p == 0x17).count();
    let tp = pk.iter().filter(|&&p| p == 0x18).count();
    let end = *positions(&bot, boat).last().unwrap();
    eprintln!("[수치] 탄 보트 {ticks}틱: 상대이동 {rel} · S18 {tp} · 탄 사람 S08 {s08}, 간 거리 z {:.2}", end.2 - start_pos.2);
    assert_eq!(s08, 0, "탄 사람에게 S08 (정품 ux.al 은 안 보냄)");
    assert_eq!(tp, 0, "탄 보트를 S18 로 보냄 — 클라 조종 물리가 지워진다");
    assert!(rel as f64 >= ticks as f64 * 0.6, "탄 보트 상대 이동이 틱마다 오지 않음: {rel}/{ticks}");
    assert!(end.2 - start_pos.2 > 2.0, "보트가 앞으로 안 감: {start_pos:?} → {end:?}");

    // 때리기: ux.a(ow, f) — 18 forwardDirection 은 1 에서 −1 로, 17 timeSinceHit 10 (같은 틱 t_ 가 9 로 줄인 뒤 추적기가 보냄)
    steer(&mut bot, 0.0, 0.0, 2);
    bot.pump(0.5);
    bot.chat("/gamemode 0");
    bot.pump(0.3);
    let before = metas(&bot, boat).len();
    use_entity(&mut bot, boat, 1);
    assert!(bot.until(2.0, |b| metas(b, boat).len() > before), "때린 뒤 S1C");
    let m = &metas(&bot, boat)[before];
    eprintln!("[수치] 보트 때린 S1C {m:?}");
    assert!(m.iter().any(|&(i, v)| i == 18 && v == -1.0), "18 forwardDirection 뒤집기 (정품 1 → −1): {m:?}");
    assert!(m.iter().any(|&(i, v)| i == 17 && v == 9.0), "17 timeSinceHit 10 → 그 틱 t_ 에서 9: {m:?}");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// ---- c1102 ---- 실제 세계(실제 세계) x=212 내리막 레일을 그대로 옮긴 코스:
/// 동력 레일 → 평지 1칸 → 내리막(모양 4) 4칸 → 평지 5칸 → 돌벽. 정품 server.jar 실측(같은 클라·같은 입력):
/// 내리막에서 서버 패킷 기준 틱당 0.41(클라 보간으로는 0.49)까지 빨라지고, 높이는 줄곧 내려가기만 하며, 벽 앞 z=87.5(여기선 10.5)에 붙어 선다. S18 없음.
/// 예전 isrv: va.a(cj,alz) 첫머리 `this.t = pos.getY()` 를 빠뜨려 경사에서 수레가 떠오르고(+0.95) 0.2 언저리로 느려지며
/// S18 이 12번 나갔고, moveEntity 간단판이 벽 0.1칸 앞에서 세웠다(10.41) — shino "멈추면 안 되는 곳에서 멈춤·공중에 뜸"
#[test]
fn minecart_downhill_real_course_like_vanilla() {
    let dir = tmp("vehicle-cart-downhill");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(0.5, 10.0, -1.5, true);
    bot.pump(0.2);
    // (212,79,77) → (0,9,0): 레일 높이 [9,9,8,7,6,5,5,5,5,5,5], 받침 돌, z=11 에 벽
    let ys = [9, 9, 8, 7, 6, 5, 5, 5, 5, 5, 5];
    for (z, &y) in ys.iter().enumerate() {
        bot.chat(&format!("/fill 0 4 {z} 0 {} {z} stone", y - 1));
    }
    bot.chat("/fill 0 4 11 0 6 11 stone");
    bot.chat("/setblock 1 9 0 redstone_block");
    bot.chat("/setblock 0 9 0 golden_rail 8");
    bot.chat("/setblock 0 9 1 rail 0");
    for z in 2..=5 {
        setblock(&mut bot, 0, ys[z], z as i32, "rail", Some(4));
    }
    for z in 6..=10 {
        setblock(&mut bot, 0, 5, z, "rail", Some(0));
    }
    assert!(bot.until(3.0, |b| b.block(0, 5, 10) == Some(66 << 4) && b.block(0, 6, 4) == Some(66 << 4 | 4)), "코스: {:?} {:?}", bot.block(0, 5, 10), bot.block(0, 6, 4));
    hold(&mut bot, Item::new(328, 1, 0));
    bot.place(0, 9, 0, 1, Some(Item::new(328, 1, 0)));
    assert!(bot.until(3.0, |b| objects(b).iter().any(|s| s.ty == 10 && s.data == 0)), "수레 S0E");
    let cart = objects(&bot).into_iter().find(|s| s.ty == 10 && s.data == 0).unwrap().eid;
    use_entity(&mut bot, cart, 0);
    assert!(bot.until(3.0, |b| attaches(b).iter().any(|&(_, v)| v == cart)), "타기 S1B");
    let first = positions(&bot, cart).len() - 1;
    // 실측과 같이 남쪽(yaw 0)을 보고 W 를 잠깐 눌렀다 뗀다 (탄 사람 밀기 0.1 → 내리막이 끌고 간다)
    for t in 0..80 {
        let mut o = Out::id(0x05);
        o.f32(0.0).f32(0.0).bool(false);
        bot.send(o);
        steer(&mut bot, 0.0, if t < 10 { 0.98 } else { 0.0 }, 0);
        bot.pump(0.05);
    }
    let pk = entity_packets(&bot, cart);
    let tp = pk.iter().filter(|&&p| p == 0x18).count();
    let pos = positions(&bot, cart)[first..].to_vec();
    let end = *pos.last().unwrap();
    let fastest = pos.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].2 - w[0].2).powi(2)).sqrt()).fold(0.0, f64::max);
    let rise = pos.windows(2).map(|w| w[1].1 - w[0].1).fold(0.0, f64::max);
    eprintln!("[수치] 내리막: 끝 {end:?} · 가장 빠른 패킷 사이 {fastest:.4} · 가장 큰 오름 {rise:.4} · S18 {tp}");
    assert_eq!(tp, 0, "S18 텔레포트 (정품 0)");
    assert!(rise < 1e-6, "수레가 떠올랐다 {rise:.4} (정품은 내려가기만)");
    assert!(fastest > 0.38, "내리막에서 덜 빨라짐 {fastest:.4} (정품 서버 패킷 S15 dz 13/32 = 0.406)");
    assert!((end.2 - 10.5).abs() < 0.02 && (end.1 - 5.0625).abs() < 0.02, "벽 앞 자리 {end:?} (정품 패킷 z 10.5, y 5.0625)");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// ---- c1102 ---- 수레 충돌 (va.i · va.t_ 끝 고리 · va.j 상자 · pr.bL). 정품 server.jar 를 실제 세계 사본 공중 레일에서 같은 장면으로 잰 값:
/// A 맞부딪히기(z+5 에서 +0.5, z+25 에서 −0.5): 지나가지 않고 튕겨 나가 끝 간격 3.69 (패킷 기준 가장 가까울 때 2.19 — 추적 3틱 지연).
/// B 붙은 세 대(z+20·21·22)에 +0.6 으로 부딪힘: 줄은 그대로(서로 상자에 막혀 0.02 밖에 못 감), 부딪힌 수레는 z 51.0 에서 튕겨 53.34 로.
/// C 플레이어가 레일 위를 틱당 0.15 로 걸어 밀기: 수레가 앞서 밀려 2.8초 뒤 6.3칸 감.
/// 예전 isrv: 수레 목록을 빼 둔 채 틱을 돌려 다른 수레를 못 보고 그냥 지나갔고, 플레이어는 수레를 못 밀었다
#[test]
fn minecart_collisions_like_vanilla() {
    let dir = tmp("vehicle-cart-collide");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    bot.moveto(-3.5, 4.0, 0.5, true);
    bot.pump(0.2);
    for x in [0, 3, 6] {
        bot.chat(&format!("/fill {x} 4 0 {x} 4 40 rail"));
    }
    assert!(bot.until(3.0, |b| b.block(6, 4, 40) == Some(66 << 4)), "레일");
    let cy = 4.0625;
    let carts_on = |b: &Bot, x: f64| -> Vec<i32> { objects(b).iter().filter(|s| s.ty == 10 && (s.x - x).abs() < 0.1).map(|s| s.eid).collect() };
    let z = |b: &Bot, e: i32| positions(b, e).last().unwrap().2;
    // A
    bot.chat(&format!("/summon MinecartRideable 0.5 {cy} 5.5 {{Motion:[0.0,0.0,0.5]}}"));
    bot.chat(&format!("/summon MinecartRideable 0.5 {cy} 25.5 {{Motion:[0.0,0.0,-0.5]}}"));
    assert!(bot.until(3.0, |b| carts_on(b, 0.5).len() == 2), "A 수레 둘");
    let a = carts_on(&bot, 0.5);
    let (a0, a1) = if positions(&bot, a[0])[0].2 < positions(&bot, a[1])[0].2 { (a[0], a[1]) } else { (a[1], a[0]) };
    let mut min_gap = f64::MAX;
    for _ in 0..80 {
        bot.pump(0.05);
        min_gap = min_gap.min(z(&bot, a1) - z(&bot, a0));
    }
    let end_gap = z(&bot, a1) - z(&bot, a0);
    eprintln!("[수치] A 가장 가까움 {min_gap:.3} · 끝 간격 {end_gap:.3} (정품 2.19 · 3.69)");
    assert!(min_gap > 0.98, "A 수레가 겹치거나 지나감 {min_gap:.3}");
    assert!(end_gap > min_gap + 0.8, "A 튕겨 나가지 않음 {min_gap:.3} → {end_gap:.3}");
    // B
    for dz in [20, 21, 22] {
        bot.chat(&format!("/summon MinecartRideable 3.5 {cy} {dz}.5"));
    }
    assert!(bot.until(3.0, |b| carts_on(b, 3.5).len() == 3), "B 줄");
    bot.chat(&format!("/summon MinecartRideable 3.5 {cy} 14.5 {{Motion:[0.0,0.0,0.6]}}"));
    assert!(bot.until(3.0, |b| carts_on(b, 3.5).len() == 4), "B 부딪는 수레");
    let b4 = carts_on(&bot, 3.5);
    let striker = *b4.iter().find(|&&e| positions(&bot, e)[0].2 < 15.0).unwrap();
    let mut far = f64::MIN;
    for _ in 0..100 {
        bot.pump(0.05);
        far = far.max(z(&bot, striker));
    }
    let row: Vec<f64> = b4.iter().filter(|&&e| e != striker).map(|&e| z(&bot, e)).collect();
    let back = z(&bot, striker);
    eprintln!("[수치] B 부딪는 수레 가장 멀리 {far:.3} → 끝 {back:.3} · 줄 {row:?} (정품 19.0 → 16.66 · 줄 그대로)");
    assert!(far < 20.5 - 0.98 + 0.05, "B 줄을 지나감 {far:.3}");
    assert!(back < far - 1.0, "B 튕겨 나가지 않음 {far:.3} → {back:.3}");
    assert!(row.iter().zip([20.5, 21.5, 22.5]).all(|(a, b)| (a - b).abs() < 0.2), "B 줄이 움직임 {row:?}");
    // C
    bot.chat(&format!("/summon MinecartRideable 6.5 {cy} 15.5"));
    assert!(bot.until(3.0, |b| carts_on(b, 6.5).len() == 1), "C 수레");
    let c = carts_on(&bot, 6.5)[0];
    let mut pz = 12.5;
    bot.moveto(6.5, 4.0, pz, true);
    bot.pump(0.5);
    for _ in 0..60 {
        pz += 0.15;
        let mut o = Out::id(0x04);
        o.f64(6.5).f64(4.0).f64(pz).bool(true);
        bot.send(o);
        bot.pump(0.05);
    }
    bot.pump(0.3);
    let cz = z(&bot, c);
    eprintln!("[수치] C 수레 {cz:.3} · 나 {pz:.3} (정품: 56틱에 6.3칸 밀림)");
    assert!(cz - 15.5 > 4.0, "C 플레이어가 수레를 못 밈 {cz:.3}");
    assert!(cz > pz, "C 수레가 플레이어 뒤에 있음 {cz:.3} < {pz:.3}");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
