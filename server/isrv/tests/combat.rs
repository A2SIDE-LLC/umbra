//! ---- srv-combat ---- 전투(피해·넉백) 정품 1:1 — 127.0.0.1:0 에 서버를 띄우고 두 봇이 프로토콜로 때린다.
//! 대조한 정품: wn.d(ow, float) damageEntity(칼 막기 → b 갑옷 → c 물약 → 흡수), wn.f(pk) 공격력 속성(qh.g + pb 힘·나약함),
//! zt ItemAppleGold.c, pa(흡수) 수정자, lm.a(in) 거리·시야, lf.l() S06 시점, pk.K/pr.O 공허, wn.a(ow, float) 창작 면역.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::{Buf, Item, Out};
use mc189_isrv::{start, Handle, NewWorld, Options};

fn flat(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "전투시험".into(), seed: 42, game_mode: 0, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}

fn attack(b: &mut Bot, eid: i32) {
    let mut o = Out::id(0x02);
    o.varint(eid).varint(1);
    b.send(o);
}

/// C08 face 255 (손에 든 것 쓰기 — 칼이면 막기 시작, 음식이면 먹기 시작)
fn use_held(b: &mut Bot, held: Item) {
    b.place(-1, -1, -1, 255, Some(held));
}

/// C07 5 RELEASE_USE_ITEM (막기·먹기 그만)
fn release(b: &mut Bot) {
    let mut o = Out::id(0x07);
    o.u8(5).pos(0, 0, 0).u8(255);
    b.send(o);
}

/// C09 든 칸
fn hold_slot(b: &mut Bot, s: i16) {
    let mut o = Out::id(0x09);
    o.i16(s);
    b.send(o);
}

/// 둘이 서로 보이고, lf.bQ 60틱 접속 무적이 풀릴 때까지
fn pair(tag: &str) -> (Handle, std::path::PathBuf, Bot, Bot) {
    let dir = tmp(tag);
    let h = start(flat(&dir)).unwrap();
    h.command("gamerule doMobSpawning false");
    h.command("gamerule naturalRegeneration false");
    let mut a = Bot::join(h.port, "host");
    assert!(a.until(10.0, |b| b.chunks.len() >= 49 && b.health.is_some()));
    let mut v = Bot::join(h.port, "victim");
    assert!(v.until(10.0, |b| b.chunks.len() >= 49 && b.health.is_some()));
    h.command("gamemode 0 host");
    h.command("gamemode 0 victim");
    a.moveto(0.5, 4.0, 0.5, true);
    v.moveto(2.5, 4.0, 0.5, true);
    for _ in 0..8 {
        a.pump(0.25);
        v.pump(0.25);
    }
    let veid = v.eid;
    assert!(a.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x0C && Buf::new(&p[1..]).varint().unwrap() == veid)), "공격자가 피해자를 봄");
    (h, dir, a, v)
}

fn done(h: Handle, dir: std::path::PathBuf, a: Bot, v: Bot) {
    drop(a);
    drop(v);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// 받은 마지막 S06 체력
fn hp(b: &Bot) -> f32 {
    b.health.map(|h| h.0).unwrap_or(-1.0)
}

/// 맞고 체력이 바뀔 때까지 기다린 뒤 체력
fn wait_hp(v: &mut Bot, before: f32) -> f32 {
    v.until(2.0, |b| (hp(b) - before).abs() > 1e-6);
    hp(v)
}

/// 무적 틱(Z > 10)이 풀리도록 0.8 초 (둘 다 받음)
fn cool(a: &mut Bot, v: &mut Bot) {
    for _ in 0..4 {
        a.pump(0.2);
        v.pump(0.2);
    }
}

/// S1C 에서 eid 의 DataWatcher 17 (float, 흡수) 값들
fn absorption(b: &Bot, eid: i32) -> Vec<f32> {
    let mut out = Vec::new();
    for p in b.log.iter().filter(|p| p[0] == 0x1C) {
        let mut r = Buf::new(&p[1..]);
        if r.varint().unwrap() != eid {
            continue;
        }
        loop {
            let k = r.u8().unwrap();
            if k == 0x7F {
                break;
            }
            let v = match k >> 5 {
                0 => r.i8().unwrap() as f32,
                1 => r.i16().unwrap() as f32,
                2 => r.i32().unwrap() as f32,
                3 => r.f32().unwrap(),
                _ => break,
            };
            if k & 31 == 17 && k >> 5 == 3 {
                out.push(v);
            }
        }
    }
    out
}

/// S1D (효과 id, 세기, 시간)
fn effects(b: &Bot, eid: i32) -> Vec<(i8, i8, i32)> {
    b.log
        .iter()
        .filter(|p| p[0] == 0x1D)
        .filter_map(|p| {
            let mut r = Buf::new(&p[1..]);
            (r.varint().unwrap() == eid).then(|| (r.i8().unwrap(), r.i8().unwrap(), r.varint().unwrap()))
        })
        .collect()
}

/// #1 wn.d 748-753: 칼을 들고 우클릭(C08 255) 중이면 (1 + 피해) × 0.5, C07 5 로 놓으면 다시 그대로.
/// 다이아 칼 8 → 막으면 4.5 (20 → 15.5), 놓고 다시 8 (15.5 → 7.5)
#[test]
fn sword_block_halves_damage_plus_one() {
    let (h, dir, mut a, mut v) = pair("combat-block");
    h.command("give host diamond_sword");
    h.command("give victim iron_sword");
    cool(&mut a, &mut v);
    use_held(&mut v, Item::new(267, 1, 0));
    v.pump(0.2);
    attack(&mut a, v.eid);
    let h1 = wait_hp(&mut v, 20.0);
    eprintln!("[수치] 막고 다이아 칼: 20 → {h1}");
    assert!((h1 - 15.5).abs() < 1e-5, "막기 (1+8)×0.5 = 4.5: {h1}");
    release(&mut v);
    cool(&mut a, &mut v);
    attack(&mut a, v.eid);
    let h2 = wait_hp(&mut v, h1);
    eprintln!("[수치] 놓고 다이아 칼: {h1} → {h2}");
    assert!((h2 - 7.5).abs() < 1e-5, "안 막으면 8: {h2}");
    done(h, dir, a, v);
}

/// #2 공격력 속성: 힘 II 맨손 1 × (1 + 1.3×2) = 3.6, 나약함 I 다이아 칼 (1 + 7 − 0.5) = 7.5
#[test]
fn strength_and_weakness_change_melee_damage() {
    let (h, dir, mut a, mut v) = pair("combat-str");
    h.command("effect host 5 60 1");
    cool(&mut a, &mut v);
    attack(&mut a, v.eid);
    let h1 = wait_hp(&mut v, 20.0);
    eprintln!("[수치] 힘 II 맨손: 20 → {h1}");
    assert!((h1 - (20.0f32 - 3.6f32)).abs() < 1e-5, "힘 II 맨손 3.6: {h1}");
    h.command("effect host clear");
    h.command("effect host 18 60 0");
    h.command("give host diamond_sword");
    cool(&mut a, &mut v);
    attack(&mut a, v.eid);
    let h2 = wait_hp(&mut v, h1);
    eprintln!("[수치] 나약함 I 다이아 칼: {h1} → {h2}");
    assert!((h2 - (h1 - 7.5)).abs() < 1e-5, "나약함 I 다이아 7.5: {h2}");
    done(h, dir, a, v);
}

/// #3 흡수(22) I = 4: DW17 4 → 맨손 1 은 흡수만 깎여 3 (체력 그대로) → 다이아 칼 8 은 흡수 3 다 쓰고 체력 5
#[test]
fn absorption_soaks_damage_first() {
    let (h, dir, mut a, mut v) = pair("combat-abs");
    h.command("effect victim 22 60 0");
    let ve = v.eid;
    assert!(v.until(2.0, |b| absorption(b, ve).contains(&4.0)), "DW17 4: {:?}", absorption(&v, ve));
    // 남(공격자)도 받는다 (트래커 → 주변 + 자기)
    assert!(a.until(2.0, |b| absorption(b, ve).contains(&4.0)), "공격자도 DW17 4: {:?}", absorption(&a, ve));
    cool(&mut a, &mut v);
    attack(&mut a, ve);
    assert!(v.until(2.0, |b| absorption(b, ve).last() == Some(&3.0)), "흡수 4 → 3: {:?}", absorption(&v, ve));
    v.pump(0.3);
    assert_eq!(hp(&v), 20.0, "체력은 그대로");
    h.command("give host diamond_sword");
    cool(&mut a, &mut v);
    attack(&mut a, ve);
    let h2 = wait_hp(&mut v, 20.0);
    v.until(1.0, |b| absorption(b, ve).last() == Some(&0.0));
    eprintln!("[수치] 흡수 3 + 다이아 8 → 체력 {h2}, DW17 {:?}", absorption(&v, ve));
    assert!((h2 - 15.0).abs() < 1e-5, "8 − 흡수 3 = 5: {h2}");
    assert_eq!(absorption(&v, ve).last(), Some(&0.0));
    done(h, dir, a, v);
}

/// #3 zt.c: 마법 황금 사과(1) = 흡수 2400/0 · 재생 V 600 · 저항 6000 · 화염 저항 6000, 보통(0) = 흡수 + 재생 II 100
#[test]
fn golden_apples_give_vanilla_effects() {
    let (h, dir, mut a, mut v) = pair("combat-gap");
    let ve = v.eid;
    h.command("give victim golden_apple 1 1");
    v.pump(0.3);
    use_held(&mut v, Item::new(322, 1, 1));
    assert!(v.until(3.0, |b| effects(b, ve).len() >= 4), "S1D 넷: {:?}", effects(&v, ve));
    let fx = effects(&v, ve);
    eprintln!("[수치] 마법 황금 사과 S1D {fx:?}, DW17 {:?}", absorption(&v, ve));
    assert_eq!(&fx[..4], &[(22, 0, 2400), (10, 4, 600), (11, 0, 6000), (12, 0, 6000)]);
    assert!(v.until(1.0, |b| absorption(b, ve).contains(&4.0)));
    h.command("effect victim clear");
    v.pump(0.3);
    let n = effects(&v, ve).len();
    assert_eq!(absorption(&v, ve).last(), Some(&0.0), "효과를 지우면 흡수도 0 (pa.a)");
    h.command("give victim golden_apple 1 0");
    v.pump(0.3);
    use_held(&mut v, Item::new(322, 1, 0));
    assert!(v.until(3.0, |b| effects(b, ve).len() >= n + 2), "S1D 둘: {:?}", effects(&v, ve));
    let fx = effects(&v, ve);
    eprintln!("[수치] 황금 사과 S1D {:?}", &fx[n..]);
    assert_eq!(&fx[n..n + 2], &[(22, 0, 2400), (10, 1, 100)]);
    let _ = &mut a;
    done(h, dir, a, v);
}

/// #5 lm.a(in): 보이면 거리² < 36, 벽에 막히면 < 9. 6.5 칸 → 안 들어감, 5 칸 → 들어감, 벽 너머 3.5 칸 → 안 들어감, 벽 너머 2.9 칸 → 들어감
#[test]
fn melee_reach_and_line_of_sight() {
    let (h, dir, mut a, mut v) = pair("combat-reach");
    let ve = v.eid;
    v.moveto(7.0, 4.0, 0.5, true);
    cool(&mut a, &mut v);
    attack(&mut a, ve);
    v.pump(0.5);
    assert_eq!(hp(&v), 20.0, "6.5 칸: 무시");
    v.moveto(5.5, 4.0, 0.5, true);
    cool(&mut a, &mut v);
    attack(&mut a, ve);
    let h1 = wait_hp(&mut v, 20.0);
    assert_eq!(h1, 19.0, "5 칸 보임: 들어감");
    // 벽 (x = 2, y = 4·5) — 눈(1.62)과 눈 사이를 막는다
    h.command("setblock 2 4 0 stone");
    h.command("setblock 2 5 0 stone");
    v.moveto(4.0, 4.0, 0.5, true);
    cool(&mut a, &mut v);
    attack(&mut a, ve);
    v.pump(0.5);
    assert_eq!(hp(&v), h1, "벽 너머 3.5 칸: 무시");
    v.moveto(3.4, 4.0, 0.5, true);
    cool(&mut a, &mut v);
    attack(&mut a, ve);
    let h2 = wait_hp(&mut v, h1);
    eprintln!("[수치] 사거리: 5칸 {h1}, 벽 너머 2.9칸 {h2}");
    assert_eq!(h2, h1 - 1.0, "벽 너머 2.9 칸 (거리² 8.41 < 9): 들어감");
    done(h, dir, a, v);
}

/// #5 lm.java:640-645: 아이템(uz)·자기 자신을 때리면 「Attempting to attack an invalid entity」 킥
#[test]
fn attacking_item_or_self_kicks() {
    let dir = tmp("combat-kick");
    let h = start(flat(&dir)).unwrap();
    h.command("gamerule doMobSpawning false");
    let mut a = Bot::join(h.port, "host");
    assert!(a.until(10.0, |b| b.chunks.len() >= 49 && b.health.is_some()));
    a.moveto(0.5, 4.0, 0.5, true);
    a.pump(0.3);
    let eid = a.eid;
    attack(&mut a, eid);
    assert!(a.until(2.0, |b| b.has(0x40)), "자기 자신 때리기 → S40");
    let reason = a.log.iter().find(|p| p[0] == 0x40).map(|p| Buf::new(&p[1..]).string(32767).unwrap()).unwrap();
    eprintln!("[수치] 킥 사유 {reason}");
    assert!(reason.contains("Attempting to attack an invalid entity"), "{reason}");
    drop(a);
    // 아이템
    let mut b = Bot::join(h.port, "other");
    assert!(b.until(10.0, |b| b.chunks.len() >= 49 && b.health.is_some()));
    b.moveto(0.5, 4.0, 0.5, true);
    h.command("summon Item 1.5 4 0.5 {Item:{id:\"minecraft:stone\",Count:1b},PickupDelay:32767s}");
    assert!(
        b.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x0E && { let mut r = Buf::new(&p[1..]); r.varint().unwrap(); r.u8().unwrap() == 2 })),
        "아이템 S0E"
    );
    let item = b.log.iter().find(|p| p[0] == 0x0E && { let mut r = Buf::new(&p[1..]); r.varint().unwrap(); r.u8().unwrap() == 2 }).map(|p| Buf::new(&p[1..]).varint().unwrap()).unwrap();
    attack(&mut b, item);
    assert!(b.until(2.0, |b| b.has(0x40)), "아이템 때리기 → S40");
    drop(b);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// #6 S06 은 피해 직후가 아니라 lf.l() — 맞은 사람이 받는 순서 S19 2 → S12 → S06
#[test]
fn health_packet_comes_after_velocity() {
    let (h, dir, mut a, mut v) = pair("combat-s06");
    let ve = v.eid;
    cool(&mut a, &mut v);
    let from = v.log.len();
    attack(&mut a, ve);
    wait_hp(&mut v, 20.0);
    let ids: Vec<u8> = v.log[from..].iter().map(|p| p[0]).filter(|&x| matches!(x, 0x06 | 0x12 | 0x1A)).collect();
    eprintln!("[수치] 맞은 쪽 순서 {ids:x?}");
    let p19 = ids.iter().position(|&x| x == 0x1A).expect("S19");
    let p12 = ids.iter().position(|&x| x == 0x12).expect("S12");
    let p06 = ids.iter().position(|&x| x == 0x06).expect("S06");
    assert!(p19 < p12 && p12 < p06, "S19 → S12 → S06: {ids:x?}");
    done(h, dir, a, v);
}

/// #6 wn.f 886-892: 무적 틱 안에서 더 센 타격(flag 거짓)은 G 가 안 켜져 S12 없음 — 달리기 밀치기여도
#[test]
fn stronger_hit_in_invulnerability_sends_no_velocity() {
    let (h, dir, mut a, mut v) = pair("combat-sprint");
    let ve = v.eid;
    h.command("give host diamond_sword");
    a.pump(0.3);
    // 맨손(칸 1)으로 한 대
    hold_slot(&mut a, 1);
    cool(&mut a, &mut v);
    attack(&mut a, ve);
    let h1 = wait_hp(&mut v, 20.0);
    assert_eq!(h1, 19.0);
    // 바로(무적 틱 안) 달리며 칼(칸 0)로
    hold_slot(&mut a, 0);
    let mut o = Out::id(0x0B);
    o.varint(a.eid).varint(3).varint(0);
    a.send(o);
    a.pump(0.05);
    attack(&mut a, ve);
    let h2 = wait_hp(&mut v, h1);
    v.pump(0.3);
    let s12 = v.log.iter().filter(|p| p[0] == 0x12 && Buf::new(&p[1..]).varint().unwrap() == ve).count();
    eprintln!("[수치] 무적 안 더 센 타격: 체력 {h1} → {h2}, S12 {s12}개");
    assert_eq!(h2, 12.0, "차이 7 만 (8 − 1)");
    assert_eq!(s12, 1, "S12 는 첫 타격 것 하나뿐");
    done(h, dir, a, v);
}

/// #6 wn.a(ow, float) 676: 창작도 공허(ow.j canHarmInCreative) 는 맞는다. 무적 10틱이라 4 씩 10틱마다 (예전: 매 틱 4)
#[test]
fn creative_takes_void_damage_every_ten_ticks() {
    let dir = tmp("combat-void");
    let h = start(flat(&dir)).unwrap();
    h.command("gamerule doMobSpawning false");
    let mut a = Bot::join(h.port, "host");
    assert!(a.until(10.0, |b| b.chunks.len() >= 49 && b.health.is_some()));
    h.command("gamemode 1 host");
    a.pump(3.2);
    h.command("tp host 0.5 -70 0.5");
    assert!(a.until(2.0, |b| b.pos.1 < -64.0), "순간이동");
    assert!(a.until(2.0, |b| hp(b) < 20.0), "창작인데 공허 피해");
    let t0 = std::time::Instant::now();
    let first = hp(&a);
    a.pump(0.45);
    let after = hp(&a);
    eprintln!("[수치] 창작 공허: {first} → 0.45초 뒤 {after} ({:?})", t0.elapsed());
    assert_eq!(first, 16.0, "첫 4");
    assert!(after >= 12.0, "10틱 안에는 많아야 한 번 더: {after}");
    drop(a);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
