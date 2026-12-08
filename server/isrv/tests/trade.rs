//! 주민 거래 헤드리스 시험 (127.0.0.1:0): /summon Villager → C02 → S2D minecraft:villager + S3F MC|TrList,
//! 재료를 창 0번 칸에 넣으면 결과 칸에 에메랄드, 결과를 꺼내면 재료가 줄고 uses 가 1 이 되며,
//! 창을 다시 열면 uses 가 유지되고, 서버를 껐다 켜도 Offers NBT 로 남는다.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::{Buf, Item, Out};
use mc189_isrv::{start, NewWorld, Options};

fn flat(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "거래시험".into(), seed: 42, game_mode: 0, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}

#[derive(Clone, Debug, PartialEq)]
struct Tr {
    buy: Item,
    sell: Item,
    buy_b: Option<Item>,
    disabled: bool,
    uses: i32,
    max_uses: i32,
}

/// S0F 에서 종류가 type 인 몹 eid (마지막 것)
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

/// S2D 에서 (창 번호, gui, 칸 수)
fn opened(b: &Bot, gui: &str) -> Option<(u8, u8)> {
    let mut out = None;
    for p in b.log.iter().filter(|p| p[0] == 0x2D) {
        let mut r = Buf::new(&p[1..]);
        let id = r.u8().ok()?;
        let g = r.string(64).ok()?;
        let _title = r.string(32767).ok()?;
        let n = r.u8().ok()?;
        if g == gui {
            out = Some((id, n));
        }
    }
    out
}

/// S3F MC|TrList (마지막 것)
fn tr_list(b: &Bot) -> Option<(i32, Vec<Tr>)> {
    let mut out = None;
    for p in b.log.iter().filter(|p| p[0] == 0x3F) {
        let mut r = Buf::new(&p[1..]);
        if r.string(32).ok()? != "MC|TrList" {
            continue;
        }
        let win = r.i32().ok()?;
        let n = r.u8().ok()? as usize;
        let mut list = Vec::new();
        for _ in 0..n {
            let buy = r.slot().ok()??;
            let sell = r.slot().ok()??;
            let has_b = r.bool().ok()?;
            let buy_b = if has_b { r.slot().ok()? } else { None };
            let disabled = r.bool().ok()?;
            let uses = r.i32().ok()?;
            let max_uses = r.i32().ok()?;
            list.push(Tr { buy, sell, buy_b, disabled, uses, max_uses });
        }
        out = Some((win, list));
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

fn cursor(b: &Bot, _win: u8) -> Option<Item> {
    let mut cur = None;
    for p in b.log.iter().filter(|p| p[0] == 0x2F) {
        let mut r = Buf::new(&p[1..]);
        let w = r.i8().ok()?;
        let s = r.i16().ok()?;
        let it = r.slot().ok()?;
        if w == -1 && s == -1 {
            cur = it;
        }
    }
    cur
}

/// C0E 창 클릭. 돌려주는 action 번호로 S32 확인을 찾는다
fn click(bot: &mut Bot, win: u8, idx: i16, button: u8, action: i16, claimed: Option<&Item>) {
    let mut o = Out::id(0x0E);
    o.u8(win).i16(idx).u8(button).i16(action).u8(0).slot(claimed);
    bot.send(o);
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

fn interact(bot: &mut Bot, eid: i32) {
    let mut o = Out::id(0x02);
    o.varint(eid).varint(0);
    bot.send(o);
}

fn setup(h: &mc189_isrv::Handle) -> Bot {
    h.command("gamerule doMobSpawning false");
    let mut bot = Bot::join(h.port, "host");
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81 && b.health.is_some()));
    bot.moveto(0.5, 4.0, 0.5, true);
    bot.pump(0.2);
    bot
}

/// 주민을 소환하고 창을 연다 → (eid, 창 번호, 거래 목록)
fn open_villager(h: &mc189_isrv::Handle, bot: &mut Bot) -> (i32, u8, Vec<Tr>) {
    bot.chat("/summon Villager 0 4 2");
    assert!(bot.until(5.0, |b| mob_eid(b, 120).is_some()), "주민 S0F");
    let eid = mob_eid(bot, 120).unwrap();
    interact(bot, eid);
    assert!(bot.until(5.0, |b| opened(b, "minecraft:villager").is_some()), "S2D 주민 창");
    let (win, n) = opened(bot, "minecraft:villager").unwrap();
    assert_eq!(n, 3, "창 칸 수 = InventoryMerchant 3");
    assert!(bot.until(5.0, |b| tr_list(b).is_some_and(|(w, _)| w == win as i32)), "MC|TrList");
    let (_, list) = tr_list(bot).unwrap();
    assert!(!list.is_empty());
    let _ = h;
    (eid, win, list)
}

/// 재료를 넣고 결과(에메랄드)를 꺼낸다. 돌려주는 것 = (산 거래, 남은 재료 개수)
fn do_one_trade(h: &mc189_isrv::Handle, bot: &mut Bot, win: u8, first: &Tr) -> (Tr, i32) {
    let _ = h;
    // 첫 거래의 재료를 /give 로 받는다 (1.8 i.f 는 이름만 — 숫자 id 는 item.notFound)
    let name = mc189_isrv::block::ITEMS.iter().find(|r| r.id as i16 == first.buy.id).expect("아이템 이름").name;
    bot.chat(&format!("/give host {name} 64"));
    assert!(bot.until(5.0, |b| b.window[36].as_ref().is_some_and(|i| i.id == first.buy.id && i.count >= first.buy.count)), "재료 지급 {:?}", first.buy);
    let have = bot.window[36].clone().unwrap();
    // 핫바(주민 창 30 = 플레이어 창 36) → 재료 칸(0)
    click(bot, win, 30, 0, 1, Some(&have));
    assert!(bot.until(2.0, |b| confirm_ok(b, 1) == Some(true)), "재료 집기 확인");
    click(bot, win, 0, 0, 2, None);
    assert!(bot.until(2.0, |b| confirm_ok(b, 2) == Some(true)), "재료 놓기 확인");
    // 결과 칸 = 에메랄드 (첫 거래는 아이템→에메랄드)
    assert!(bot.until(3.0, |b| slot(b, win, 2).as_ref().is_some_and(|i| i.id == 388)), "결과 에메랄드 {:?}", slot(bot, win, 2));
    let out = slot(bot, win, 2).unwrap();
    assert_eq!(out.count, 1);
    // 결과 꺼내기 → 재료 차감·uses 1
    click(bot, win, 2, 0, 3, Some(&out));
    assert!(bot.until(2.0, |b| confirm_ok(b, 3) == Some(true)), "결과 꺼내기 확인");
    assert!(bot.until(3.0, |b| cursor(b, win).is_some_and(|i| i.id == 388)), "커서 에메랄드 {:?}", cursor(bot, win));
    let left = slot(bot, win, 0).map(|i| i.count as i32).unwrap_or(0);
    assert_eq!(left, 64 - first.buy.count as i32, "재료 차감");
    (first.clone(), left)
}

#[test]
fn villager_trade_window_click_and_reopen() {
    let dir = tmp("trade-window");
    let h = start(flat(&dir)).unwrap();
    let mut bot = setup(&h);
    let (_eid, win, list) = open_villager(&h, &mut bot);
    let first = list[0].clone();
    assert_eq!(first.max_uses, 7);
    assert!(!first.disabled);
    do_one_trade(&h, &mut bot, win, &first);
    // 창을 닫았다 다시 열면 uses = 1 이 실려 온다
    let mut o = Out::id(0x0D);
    o.u8(win);
    bot.send(o);
    bot.pump(0.2);
    let eid = mob_eid(&bot, 120).unwrap();
    let before = tr_list(&bot).unwrap().1.len();
    interact(&mut bot, eid);
    assert!(bot.until(5.0, |b| tr_list(b).is_some_and(|(_, l)| l.len() == before && l[0].uses == 1)), "다시 연 거래 uses {:?}", tr_list(&bot).map(|(_, l)| l[0].clone()));
    // 고른 거래 번호(C17 MC|TrSel) 는 0 이 아니면 그 거래만 본다 — 결과가 없으면 그대로 비어 있다
    let (win2, _) = opened(&bot, "minecraft:villager").unwrap();
    let mut p = Out::id(0x17);
    p.string("MC|TrSel").i32(1);
    bot.send(p);
    bot.pump(0.3);
    assert!(slot(&bot, win2, 2).is_none(), "재료 없는 선택 거래 결과 없음");
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// S0E 에서 종류가 ty 인 것 (eid, data)
fn objects(b: &Bot, ty: u8) -> Vec<(i32, i32)> {
    let mut v = Vec::new();
    for p in b.log.iter().filter(|p| p[0] == 0x0E) {
        let mut r = Buf::new(&p[1..]);
        let Ok(eid) = r.varint() else { continue };
        if r.u8().ok() != Some(ty) {
            continue;
        }
        let _ = (r.i32(), r.i32(), r.i32(), r.i8(), r.i8());
        let Ok(data) = r.i32() else { continue };
        v.push((eid, data));
    }
    v
}

fn destroyed(b: &Bot) -> Vec<i32> {
    let mut v = Vec::new();
    for p in b.log.iter().filter(|p| p[0] == 0x13) {
        let mut r = Buf::new(&p[1..]);
        let Ok(n) = r.varint() else { continue };
        for _ in 0..n {
            if let Ok(e) = r.varint() {
                v.push(e);
            }
        }
    }
    v
}

fn use_item(bot: &mut Bot, held: &Item) {
    let mut o = Out::id(0x08);
    o.pos(0, 0, 0).u8(255).slot(Some(held)).u8(8).u8(16).u8(8);
    bot.send(o);
}

#[test]
fn fishing_rod_throws_s0e_90_and_retrieves() {
    let dir = tmp("fishing");
    let h = start(flat(&dir)).unwrap();
    let mut bot = setup(&h);
    bot.chat("/give host fishing_rod 1");
    assert!(bot.until(5.0, |b| b.window[36].as_ref().is_some_and(|i| i.id == 346)), "낚싯대 {:?}", bot.window[36]);
    let rod = bot.window[36].clone().unwrap();
    // 던지기 → S0E 종류 90, 데이터 = 던진 사람 eid
    use_item(&mut bot, &rod);
    assert!(bot.until(3.0, |b| objects(b, 90).iter().any(|&(_, d)| d == b.eid)), "S0E 90 data={} {:?}", bot.eid, objects(&bot, 90));
    let (eid, data) = objects(&bot, 90)[0];
    assert_eq!(data, bot.eid);
    // 5틱마다 S18 자리
    assert!(bot.until(3.0, |b| b.log.iter().any(|p| p[0] == 0x18 && first_varint(p) == eid)), "S18");
    // 다시 우클릭 → l() 0 (물·입질·땅 아님) → S13, 내구도는 그대로
    use_item(&mut bot, &rod);
    assert!(bot.until(3.0, |b| destroyed(b).contains(&eid)), "S13");
    assert!(bot.window[36].as_ref().is_some_and(|i| i.id == 346 && i.damage == 0), "내구도 그대로 {:?}", bot.window[36]);
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

fn first_varint(p: &[u8]) -> i32 {
    Buf::new(&p[1..]).varint().unwrap()
}

#[test]
fn villager_offers_survive_restart() {
    let dir = tmp("trade-save");
    let h = start(flat(&dir)).unwrap();
    let mut bot = setup(&h);
    let (_eid, win, list) = open_villager(&h, &mut bot);
    let first = list[0].clone();
    let offer_count = list.len();
    do_one_trade(&h, &mut bot, win, &first);
    drop(bot);
    std::thread::sleep(std::time::Duration::from_millis(200));
    h.stop();
    // 다시 열기: Offers NBT 의 uses 가 그대로
    let h = start(flat(&dir)).unwrap();
    let mut bot = setup(&h);
    assert!(bot.until(5.0, |b| mob_eid(b, 120).is_some()), "저장된 주민 S0F");
    let eids: Vec<i32> = {
        let mut v = Vec::new();
        for p in bot.log.iter().filter(|p| p[0] == 0x0F) {
            let mut r = Buf::new(&p[1..]);
            let eid = r.varint().unwrap();
            if r.u8().unwrap() == 120 {
                v.push(eid);
            }
        }
        v
    };
    assert!(!eids.is_empty(), "저장된 주민 S0F");
    let mut found = None;
    for eid in eids {
        interact(&mut bot, eid);
        if bot.until(3.0, |b| tr_list(b).is_some()) {
            let (_, l) = tr_list(&bot).unwrap();
            if l.len() == offer_count && l[0].buy.id == first.buy.id {
                found = Some(l);
                break;
            }
        }
    }
    let list = found.expect("저장된 주민 거래 목록");
    assert_eq!(list[0].uses, 1, "uses 저장");
    assert_eq!(list[0].max_uses, 7);
    drop(bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
