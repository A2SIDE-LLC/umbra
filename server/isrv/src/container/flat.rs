//! ---- isflat ---- 1.16.5 모드 작업 블록 창 (확장 블록): 용광로·훈연기(화로 창 틀 그대로, gui 이름만) · 대장장이 작업대.
//! 정품 1.16.5 (공식 이름): BlastFurnaceMenu·SmokerMenu (AbstractFurnaceMenu — 칸 0 재료 1 연료 2 결과, 진행값 4개 화로와 같음) ·
//! SmithingMenu (ItemCombinerMenu: 칸 0 base 1 addition 2 결과, createResult = UpgradeRecipe.assemble: 결과 아이템에 base 의 NBT 복사,
//! onTake = 두 재료 1개씩 줄이고 level event 1044 SMITHING_TABLE_USE).
//! StonecutterMenu (칸 0 재료 1 결과, DataSlot 0 = selectedRecipeIndex 처음 -1): 클라는 접속 때 받은 DeclareRecipes(0x5A, `flat::recipes_packet16`)
//! 의 절단 조합법 중 재료에 맞는 것을 **그 순서대로** 보여 주고 고른 번호를 ContainerButtonClick(1.16 0x08 → 1.8 C11)으로 보낸다 —
//! 서버 목록도 같은 순서(`datapack::active().recipes.stonecutting`)에서 걸러야 번호가 맞는다.
//! slotsChanged: 재료 종류가 바뀌면 setupRecipeList (고른 번호 -1·결과 비움) · clickMenuButton: 번호가 목록 안이면 고르고 setupResultSlot ·
//! 결과 onTake: 재료 1개 빼고, 남았으면 setupResultSlot (소리 UI_STONECUTTER_TAKE_RESULT 는 미확인 — 안 냄).

use super::{tiles, Kind, St, Window};
use crate::proto::Item;
use crate::server::Server;

/// 화로 틀 창을 그 gui 이름으로 (용광로 "minecraft:blast_furnace" · 훈연기 "minecraft:smoker")
pub fn open_cook(srv: &mut Server, i: usize, p: (i32, i32, i32), gui: &str, key: &str) -> bool {
    let Some(kind) = tiles::ensure(srv, p) else { return true };
    let name = tiles::with(|t| t.map.get(&p).and_then(|x| x.name.clone()));
    let mut w = Window::new(0, Kind::Furnace);
    w.pos = Some(p);
    let n = kind.size();
    for k in 0..n {
        w.slots.push(St::Tile(p, k));
    }
    w.add_player_slots();
    super::open(srv, i, w, gui, super::title_json(name.as_deref(), key), n as u8);
    true
}

pub fn open_smithing(srv: &mut Server, i: usize, p: (i32, i32, i32)) -> bool {
    let mut w = Window::new(0, Kind::Smithing);
    w.pos = Some(p);
    w.local = vec![None, None, None];
    for k in 0..3 {
        w.slots.push(St::Local(k));
    }
    w.add_player_slots();
    super::open(srv, i, w, "minecraft:smithing", super::title_json(None, "container.upgrade"), 0);
    true
}

/// SmithingMenu.createResult: base·addition 이 조합법에 맞으면 결과 = 조합법 결과 + base 의 NBT
pub fn smithing_update(w: &mut Window) {
    w.local[2] = None;
    let (Some(b), Some(a)) = (w.local[0].clone(), w.local[1].clone()) else { return };
    let Some(act) = crate::datapack::active() else { return };
    let m = |c: &[(i16, i16)], it: &Item| c.iter().any(|&(id, d)| id == it.id && (d == 32767 || d == it.damage));
    if let Some((_, _, _, out)) = act.recipes.smithing.iter().find(|r| m(&r.1, &b) && m(&r.2, &a)) {
        let mut o = out.clone();
        o.tag = b.tag.clone();
        // 1.13+ 내구도는 Damage 태그 — 서버 속은 손상값이라 base 의 손상값을 그대로 옮긴다
        o.damage = b.damage;
        w.local[2] = Some(o);
    }
}

/// 결과를 꺼냄 (SmithingMenu.onTake): 재료 하나씩 줄이고 1044
pub fn smithing_take(srv: &mut Server, w: &mut Window) {
    for k in 0..2 {
        match w.local[k].as_mut() {
            Some(it) if it.count > 1 => it.count -= 1,
            _ => w.local[k] = None,
        }
    }
    smithing_update(w);
    if let Some(p) = w.pos {
        let mut o = crate::proto::Out::id(0x28);
        o.i32(1044).pos(p.0, p.1, p.2).i32(0).bool(false);
        srv.broadcast(o);
    }
}

/// 이 재료에 맞는 절단 조합법 (조합법 목록 순서 그대로 — 클라 RecipeManager.getRecipesFor 와 같은 순서)
fn cutter_list(it: &Item) -> Vec<Item> {
    let Some(act) = crate::datapack::active() else { return vec![] };
    act.recipes.stonecutting.iter().filter(|r| r.1.iter().any(|&(id, d)| id == it.id && (d == 32767 || d == it.damage))).map(|r| r.2.clone()).collect()
}

/// 절단 조합법 재료인가 (quickMoveStack: RecipeManager.getRecipeFor(STONECUTTING, …).isPresent())
pub fn cutter_has(it: &Item) -> bool {
    !cutter_list(it).is_empty()
}

pub fn open_cutter(srv: &mut Server, i: usize, p: (i32, i32, i32)) -> bool {
    let mut w = Window::new(0, Kind::Stonecutter);
    w.pos = Some(p);
    w.local = vec![None, None];
    w.grid = vec![None];
    w.recipe = None;
    for k in 0..2 {
        w.slots.push(St::Local(k));
    }
    w.add_player_slots();
    super::open(srv, i, w, "minecraft:stonecutter", super::title_json(None, "container.stonecutter"), 0);
    true
}

/// slotsChanged: 재료 종류가 바뀌었으면 (grid[0] = 지난 재료) 목록 다시 · 고른 번호 -1 · 결과 비움
pub fn cutter_input_changed(w: &mut Window) {
    let cur = w.local[0].clone();
    let same = match (&cur, w.grid.first().and_then(|g| g.as_ref())) {
        (Some(a), Some(b)) => a.id == b.id && a.damage == b.damage,
        (None, None) => true,
        _ => false,
    };
    if !same {
        if w.grid.is_empty() {
            w.grid.push(None);
        }
        w.grid[0] = cur.map(|mut c| {
            c.count = 1;
            c
        });
        w.recipe = None;
        w.local[1] = None;
    }
}

fn cutter_result(w: &mut Window) {
    w.local[1] = match (&w.local[0], w.recipe) {
        (Some(it), Some(k)) => cutter_list(it).get(k).cloned(),
        _ => None,
    };
}

/// C11 (1.16 ContainerButtonClick): 석재 절단기 창이면 번호 고르기. true = 처리함
pub fn cutter_button(srv: &mut Server, i: usize, window: u8, id: i8) -> bool {
    let eid = srv.players[i].eid;
    let (mut w, open) = super::take_win(eid);
    let hit = open && w.id == window && w.kind == Kind::Stonecutter;
    if hit {
        // StonecutterMenu.clickMenuButton → isValidRecipeIndex
        let n = w.local[0].as_ref().map(|it| cutter_list(it).len()).unwrap_or(0);
        if id >= 0 && (id as usize) < n {
            w.recipe = Some(id as usize);
            cutter_result(&mut w);
        }
    }
    super::put_win(eid, w, open);
    hit
}

/// 결과를 꺼냄: 재료 1개 빼고, 남았으면 같은 번호로 다시
pub fn cutter_take(_srv: &mut Server, w: &mut Window) {
    match w.local[0].as_mut() {
        Some(it) if it.count > 1 => it.count -= 1,
        _ => w.local[0] = None,
    }
    if w.local[0].is_some() {
        cutter_result(w);
    } else {
        cutter_input_changed(w);
    }
}

// ───────── ---- blk1165 ---- 통·숫돌·베틀·지도 제작대·독서대 ─────────

/// btx BarrelBlock.use → ccc 27칸 (bij.a generic_9x3, 제목 container.barrel). 열림 상태·소리는 chest_viewers → flat::use16::barrel_opened
pub fn open_barrel(srv: &mut Server, i: usize, p: (i32, i32, i32)) -> bool {
    if srv.players[i].spectator() {
        return true;
    }
    let Some(kind) = tiles::ensure(srv, p) else { return true };
    let name = tiles::with(|t| t.map.get(&p).and_then(|x| x.name.clone()));
    let mut w = Window::new(0, Kind::Chest);
    w.pos = Some(p);
    for k in 0..kind.size() {
        w.slots.push(St::Tile(p, k));
    }
    w.add_player_slots();
    w.chests = vec![p];
    super::open(srv, i, w, "minecraft:container", super::title_json(name.as_deref(), "container.barrel"), 27);
    super::chest_viewers(srv, p, 1);
    true
}

fn open_local(srv: &mut Server, i: usize, p: (i32, i32, i32), kind: Kind, n: usize, gui: &str, key: &str) -> bool {
    let mut w = Window::new(0, kind);
    w.pos = Some(p);
    w.local = vec![None; n];
    for k in 0..n {
        w.slots.push(St::Local(k));
    }
    w.add_player_slots();
    super::open(srv, i, w, gui, super::title_json(None, key), 0);
    true
}

/// bxe GrindstoneBlock.use → biw (menu 14, 제목 container.grindstone_title)
pub fn open_grindstone(srv: &mut Server, i: usize, p: (i32, i32, i32)) -> bool {
    open_local(srv, i, p, Kind::Grindstone, 3, "minecraft:grindstone", "container.grindstone_title")
}

/// byd LoomBlock.use → bjc (menu 17, 제목 container.loom)
pub fn open_loom(srv: &mut Server, i: usize, p: (i32, i32, i32)) -> bool {
    open_local(srv, i, p, Kind::Loom, 4, "minecraft:loom", "container.loom")
}

/// bva CartographyTableBlock.use → bii (menu 22, 제목 container.cartography_table)
pub fn open_cartography(srv: &mut Server, i: usize, p: (i32, i32, i32)) -> bool {
    open_local(srv, i, p, Kind::Cartography, 3, "minecraft:cartography_table", "container.cartography_table")
}

/// bxy.a(brx, fx, bfw) openScreen → bjb LecternMenu (menu 16): 칸 하나 (책) + DataSlot 0 쪽. 가방 칸은 없다
pub fn open_lectern(srv: &mut Server, i: usize, p: (i32, i32, i32)) -> bool {
    if tiles::ensure(srv, p).is_none() {
        return true;
    }
    let mut w = Window::new(0, Kind::Lectern);
    w.pos = Some(p);
    w.slots.push(St::Tile(p, 0));
    super::open(srv, i, w, "minecraft:lectern", super::title_json(None, "container.lectern"), 1);
    true
}

/// 결과 칸인가 (통째로 꺼냄·두 번 누르기 모으기 빼기·꺼낸 뒤 onTake)
pub fn result16(w: &Window, s: usize) -> bool {
    match (w.kind, w.slots[s]) {
        (Kind::Grindstone | Kind::Cartography, St::Local(2)) => true,
        (Kind::Loom, St::Local(3)) => true,
        _ => false,
    }
}

fn name16(it: &Item) -> String {
    crate::flat::held_name16(it.id, it.damage).unwrap_or_default()
}

/// bjc 칸 0 BannerItem · 1 DyeItem · 2 BannerPatternItem / bii 칸 0 filled_map · 1 paper·map·glass_pane
pub fn input16_valid(kind: Kind, k: usize, it: &Item) -> bool {
    let n = name16(it);
    match (kind, k) {
        (Kind::Loom, 0) => n.ends_with("_banner"),
        (Kind::Loom, 1) => n.ends_with("_dye"),
        (Kind::Loom, 2) => n.ends_with("_banner_pattern"),
        (Kind::Cartography, 0) => n == "filled_map",
        (Kind::Cartography, 1) => matches!(n.as_str(), "paper" | "map" | "glass_pane"),
        _ => false,
    }
}

fn max_damage(it: &Item) -> i32 {
    crate::block::item(it.id as i32).map(|r| r.max_damage).unwrap_or(0)
}

/// bmb.e isDamageableItem (Unbreakable 태그면 아님)
fn damageable(it: &Item) -> bool {
    max_damage(it) > 0 && !it.tag.as_ref().is_some_and(|t| t.int("Unbreakable") != 0)
}

const ENCHANTED_BOOK: i16 = 403;
const BOOK: i16 = 340;

/// bmb.x isEnchanted (Enchantments 목록이 비지 않음 — 서버 꼴 ench)
fn enchanted(it: &Item) -> bool {
    it.id != ENCHANTED_BOOK && !crate::enchant::get_map(it).is_empty()
}

fn curse(id: i16) -> bool {
    crate::enchant::ench(id).is_some_and(|e| e.curse)
}

/// biw 재료 칸 bjr.a(bmb): 손상될 수 있음 · 마법이 부여된 책 · 마법 부여됨
pub fn grind_valid(it: &Item) -> bool {
    damageable(it) || it.id == ENCHANTED_BOOK || enchanted(it)
}

/// bmb.b(a, b) ItemStack.matches: 종류·개수·태그 모두 같음
fn matches(a: &Item, b: &Item) -> bool {
    a.id == b.id && a.count == b.count && a.damage == b.damage && a.tag == b.tag
}

/// biw.e() createResult
pub fn grind_update(w: &mut Window) {
    w.local[2] = grind_result(w.local[0].as_ref(), w.local[1].as_ref());
}

fn grind_result(a: Option<&Item>, b: Option<&Item>) -> Option<Item> {
    let (any, both) = (a.is_some() || b.is_some(), a.is_some() && b.is_some());
    if !any {
        return None;
    }
    let non_book = |x: Option<&Item>| x.is_some_and(|x| x.id != ENCHANTED_BOOK && !enchanted(x));
    if a.is_some_and(|x| x.count > 1) || b.is_some_and(|x| x.count > 1) || (!both && (non_book(a) || non_book(b))) {
        return None;
    }
    let mut count = 1;
    let (dmg, base) = if both {
        let (a, b) = (a.unwrap(), b.unwrap());
        if a.id != b.id {
            return None;
        }
        let max = max_damage(a);
        let ra = max - a.damage as i32;
        let rb = max - b.damage as i32;
        let total = ra + rb + max * 5 / 100;
        let dmg = (max - total).max(0);
        // biw.b(a, b): a 복사 + b 의 마법 중 저주가 아니거나 a 에 없는 것
        let mut m = a.clone();
        let mut have = crate::enchant::get_map(&m);
        for (id, l) in crate::enchant::get_map(b) {
            if !curse(id) || !have.iter().any(|e| e.0 == id) {
                match have.iter_mut().find(|e| e.0 == id) {
                    Some(e) => e.1 = l,
                    None => have.push((id, l)),
                }
            }
        }
        crate::enchant::set_map(&have, &mut m);
        if !damageable(&m) {
            if !matches(a, b) {
                return None;
            }
            count = 2;
        }
        (dmg, m)
    } else {
        let x = a.or(b).unwrap();
        (x.damage as i32, x.clone())
    };
    Some(grind_strip(&base, dmg, count))
}

/// biw.a(bmb, int, int): 마법(저주 빼고)·저장 마법 지움, 손상 = dmg, 개수 = count, 수리 비용 0 → 저주마다 ×2+1.
/// 마법이 부여된 책에 저주가 없으면 책 (이름 옮김)
fn grind_strip(src: &Item, dmg: i32, count: i8) -> Item {
    let curses: Vec<(i16, i32)> = crate::enchant::get_map(src).into_iter().filter(|e| curse(e.0)).collect();
    let mut it = src.clone();
    if let Some(t) = it.tag.as_mut() {
        t.0.retain(|(k, _)| k != "ench" && k != "StoredEnchantments");
    }
    it.damage = if dmg > 0 { dmg as i16 } else { 0 };
    it.count = count;
    crate::enchant::set_map(&curses, &mut it);
    let mut cost = 0;
    if it.id == ENCHANTED_BOOK && curses.is_empty() {
        let name = src.tag.as_ref().and_then(|t| t.compound("display")).and_then(|d| d.get("Name").cloned());
        it = Item::new(BOOK, count, 0);
        if let Some(n) = name {
            let mut d = crate::nbt::Compound::new();
            d.set("Name", n);
            let mut t = crate::nbt::Compound::new();
            t.set("display", crate::nbt::Tag::Compound(d));
            it.tag = Some(t);
        }
    }
    for _ in 0..curses.len() {
        cost = cost * 2 + 1;
    }
    it.tag.get_or_insert_with(crate::nbt::Compound::new).set("RepairCost", crate::nbt::Tag::Int(cost));
    it
}

/// biw 결과 칸 onTake: 경험치 (저주 아닌 마법 getMinCost 합 → ceil(합/2) + rand(그것)) 를 (x, y+0.5, z+0.5) 에 구슬로 · 1042 · 재료 비움
pub fn grind_take(srv: &mut Server, w: &mut Window) {
    let cost = |it: &Option<Item>| -> i32 {
        it.as_ref().map(|it| {
            crate::enchant::get_map(it).into_iter().filter(|e| !curse(e.0)).map(|(id, l)| crate::enchant::ench(id).map(|e| e.min[(l.clamp(1, 5) - 1) as usize]).unwrap_or(0)).sum::<i32>()
        }).unwrap_or(0)
    };
    let sum = cost(&w.local[0]) + cost(&w.local[1]);
    if let Some(p) = w.pos {
        if sum > 0 {
            let half = (sum as f64 / 2.0).ceil() as i32;
            let xp = half + srv.mobs.rng().next_int_n(half);
            crate::xp::spawn_xp_at(srv, p.0 as f64, p.1 as f64 + 0.5, p.2 as f64 + 0.5, xp);
        }
        let mut o = crate::proto::Out::id(0x28);
        o.i32(1042).pos(p.0, p.1, p.2).i32(0).bool(false);
        srv.broadcast(o);
    }
    w.local[0] = None;
    w.local[1] = None;
    w.local[2] = None;
}

/// C11 (1.16 ContainerButtonClick): 독서대 창이면 bjb.a(bfw, int). true = 처리함
pub fn lectern_button(srv: &mut Server, i: usize, window: u8, id: i8) -> bool {
    let eid = srv.players[i].eid;
    let (w, open) = super::take_win(eid);
    let hit = open && w.id == window && w.kind == Kind::Lectern;
    let p = w.pos;
    super::put_win(eid, w, open);
    if !hit {
        return false;
    }
    let Some(p) = p else { return true };
    // 1.16 ServerboundContainerButtonClickPacket 버튼은 byte (0..255) — i8 로 받으면 128 이상이 음수라 u8 로 되돌림
    let id = id as u8 as i32;
    let page = tiles::with(|t| t.map.get(&p).map(|x| x.page).unwrap_or(0));
    match id {
        n if n >= 100 => crate::flat::use16::lectern_set_page(srv, p, n - 100),
        1 => crate::flat::use16::lectern_set_page(srv, p, page - 1),
        2 => crate::flat::use16::lectern_set_page(srv, p, page + 1),
        // bfw.eK mayBuild (모험·관전이면 못 꺼냄)
        3 if srv.players[i].mode != 2 && !srv.players[i].spectator() => {
            if let Some(book) = crate::flat::use16::lectern_take(srv, p) {
                if let Some(left) = srv.players[i].inv.add(book) {
                    crate::entity::drop_from_player(srv, i, left, false);
                }
                srv.send_inventory(i);
            }
            super::close_screen(srv, i);
        }
        _ => {}
    }
    true
}

// ───────── ---- fin1165 ---- 베틀 bjc LoomMenu (1.16.5) ─────────
// 칸 0 깃발 · 1 염료 · 2 무늬 아이템 · 3 결과. 고른 무늬(bjc.d DataSlot) = w.recipe (0 = 없음).
// 서버 안 깃발 무늬 색은 1.16 클라가 보낸 그대로(1.16 DyeColor 번호 — 클라 item_ent::shield16_layers·tile/v16 가 그 번호로 그림)

/// ccb BannerPattern 차례 (hashname). P = 41, Q(무늬 아이템 필요) = 6, R = P − Q − 1 = 34
const LOOM_PATTERNS: [&str; 41] = [
    "b", "bl", "br", "tl", "tr", "bs", "ts", "ls", "rs", "cs", "ms", "drs", "dls", "ss", "cr", "sc", "bt", "tt", "bts", "tts", "ld", "rd", "lud", "rud", "mc", "mr", "vh", "hh", "vhr", "hhb", "bo", "cbo",
    "gra", "gru", "bri", "glb", "cre", "sku", "flo", "moj", "pig",
];
const LOOM_P: usize = 41;
const LOOM_Q: usize = 6;
const LOOM_R: usize = LOOM_P - LOOM_Q - 1;
/// bkx DyeColor 차례
const DYE16: [&str; 16] = ["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black"];

/// bkf BannerPatternItem.b() 의 ccb 번호 (bmd qT..qY)
fn pattern_item_ordinal(it: &Item) -> Option<usize> {
    Some(match name16(it).as_str() {
        "flower_banner_pattern" => 38,
        "creeper_banner_pattern" => 36,
        "skull_banner_pattern" => 37,
        "mojang_banner_pattern" => 39,
        "globe_banner_pattern" => 35,
        "piglin_banner_pattern" => 40,
        _ => return None,
    })
}

fn dye_color16(it: &Item) -> Option<i32> {
    let n = name16(it);
    let c = n.strip_suffix("_dye")?;
    DYE16.iter().position(|d| *d == c).map(|i| i as i32)
}

fn banner_patterns(it: &Item) -> usize {
    match it.tag.as_ref().and_then(|t| t.compound("BlockEntityTag")).and_then(|b| b.get("Patterns")) {
        Some(crate::nbt::Tag::List(_, l)) => l.len(),
        _ => 0,
    }
}

/// bjc.j() setupResultSlot
fn loom_result(w: &mut Window) {
    let sel = w.recipe.unwrap_or(0);
    if sel == 0 {
        return;
    }
    let mut out = None;
    if let (Some(b), Some(d)) = (w.local[0].as_ref(), w.local[1].as_ref()) {
        let mut r = b.clone();
        r.count = 1;
        let color = dye_color16(d).unwrap_or(0);
        let tag = r.tag.get_or_insert_with(crate::nbt::Compound::new);
        let mut be = tag.compound("BlockEntityTag").cloned().unwrap_or_default();
        let mut list = match be.get("Patterns") {
            Some(crate::nbt::Tag::List(_, l)) => l.clone(),
            _ => vec![],
        };
        let mut p = crate::nbt::Compound::new();
        p.set("Pattern", crate::nbt::Tag::Str(LOOM_PATTERNS[sel.min(LOOM_P - 1)].to_string()));
        p.set("Color", crate::nbt::Tag::Int(color));
        list.push(crate::nbt::Tag::Compound(p));
        be.set("Patterns", crate::nbt::Tag::List(10, list));
        tag.set("BlockEntityTag", crate::nbt::Tag::Compound(be));
        out = Some(r);
    }
    w.local[3] = out;
}

/// bjc.a(aon) slotsChanged (재료 칸이 바뀜)
pub fn loom_changed(w: &mut Window) {
    while w.local.len() < 4 {
        w.local.push(None);
    }
    let sel = w.recipe.unwrap_or(0);
    let (banner, dye, pat) = (w.local[0].clone(), w.local[1].clone(), w.local[2].clone());
    if w.local[3].is_none() || banner.is_some() && dye.is_some() && sel > 0 && (sel < LOOM_P - LOOM_Q || pat.is_some()) {
        if let Some(o) = pat.as_ref().and_then(pattern_item_ordinal) {
            // ☃.a("BlockEntityTag") 는 깃발 칸이 비었으면 빈 태그 → 가득 아님
            let full = banner.as_ref().is_some_and(|b| banner_patterns(b) >= 6);
            w.recipe = Some(if full { 0 } else { o });
        }
    } else {
        w.local[3] = None;
        w.recipe = Some(0);
    }
    loom_result(w);
}

/// bjc.a(bfw, int) clickMenuButton: 0 < id ≤ R 이면 고르고 결과. true = 처리함
pub fn loom_button(srv: &mut Server, i: usize, window: u8, id: i8) -> bool {
    let eid = srv.players[i].eid;
    let (mut w, open) = super::take_win(eid);
    let hit = open && w.id == window && w.kind == Kind::Loom;
    if hit && id > 0 && (id as usize) <= LOOM_R {
        w.recipe = Some(id as usize);
        loom_result(&mut w);
        // ServerPlayer.handleContainerButtonClick → broadcastChanges
        super::sync(srv, i, &mut w);
    }
    super::put_win(eid, w, open);
    hit
}

/// 결과 칸 onTake: 깃발·염료 하나씩 (무늬 아이템은 그대로), 둘 중 하나가 비면 고른 것 0, ui.loom.take_result (BLOCKS, 1, 1)
pub fn loom_take(srv: &mut Server, w: &mut Window) {
    for k in 0..2 {
        match w.local[k].as_mut() {
            Some(it) if it.count > 1 => it.count -= 1,
            _ => w.local[k] = None,
        }
    }
    if w.local[0].is_none() || w.local[1].is_none() {
        w.recipe = Some(0);
    }
    w.local[3] = None;
    loom_changed(w);
    if let Some(p) = w.pos {
        crate::mob::sound(srv, "ui.loom.take_result", p.0 as f64 + 0.5, p.1 as f64 + 0.5, p.2 as f64 + 0.5, 1.0, 1.0);
    }
}

/// bjc.b(bfw, int) quickMoveStack 의 칸 고르기: 결과 → 가방 거꾸로 · 깃발 → 0 · 염료 → 1 · 무늬 → 2 · 가방 ↔ 단축칸
pub fn loom_quick_target(s: usize, it: &Item) -> (usize, usize, bool) {
    let n = name16(it);
    if s == 3 {
        (4, 40, true)
    } else if s <= 2 {
        (4, 40, false)
    } else if n.ends_with("_banner") {
        (0, 1, false)
    } else if n.ends_with("_dye") {
        (1, 2, false)
    } else if pattern_item_ordinal(it).is_some() {
        (2, 3, false)
    } else if (4..31).contains(&s) {
        (31, 40, false)
    } else {
        (4, 31, false)
    }
}

// ───────── ---- fin1165 ---- 지도 제작대 bii CartographyTableMenu (1.16.5) ─────────
// 칸 0 filled_map · 1 paper(확대)·map(복제)·glass_pane(잠금) · 2 결과.
// 미완: 잠금 — 서버 지도(map.rs MapData)에 잠김 상태가 없어 결과를 만들지 않는다 (정품은 map_to_lock → FilledMapItem.lockMap)

/// bii.a(aon) slotsChanged
pub fn carto_changed(srv: &Server, w: &mut Window) {
    let (a, b) = (w.local[0].clone(), w.local[1].clone());
    if w.local[2].is_none() || a.is_some() && b.is_some() {
        if let (Some(a), Some(b)) = (a, b) {
            carto_setup(srv, w, &a, &b);
        }
    } else {
        w.local[2] = None;
    }
}

/// bii.a(bmb, bmb, bmb) setupResultSlot: 지도 자료가 있을 때만 (bmh.a(지도, 세계) != null)
fn carto_setup(srv: &Server, w: &mut Window, map: &Item, mat: &Item) {
    let Some(scale) = super::map_scale(&srv.level.dir, map.damage) else { return };
    let out = match name16(mat).as_str() {
        // 종이: 잠기지 않았고 크기 < 4 → 1장 + 늘리기 표시 (1.8 쪽 이름 map_is_scaling — map::on_created 가 꺼낼 때 새 번호)
        "paper" if scale < 4 => {
            let mut o = map.clone();
            o.count = 1;
            o.tag.get_or_insert_with(crate::nbt::Compound::new).set("map_is_scaling", crate::nbt::Tag::Byte(1));
            o
        }
        "map" => {
            let mut o = map.clone();
            o.count = 2;
            o
        }
        // 유리판(잠금)은 미완 · 크기 4 에 종이 → 결과 비움
        _ => {
            w.local[2] = None;
            return;
        }
    };
    if w.local[2].as_ref() != Some(&out) {
        w.local[2] = Some(out);
    }
}

/// 결과 칸 onTake: 재료 둘 하나씩, 꺼낸 것 onCraftedBy(늘리기면 새 번호), ui.cartography_table.take_result (BLOCKS, 1, 1)
pub fn carto_take(srv: &mut Server, i: usize, w: &mut Window, it: &Item) {
    for k in 0..2 {
        match w.local[k].as_mut() {
            Some(x) if x.count > 1 => x.count -= 1,
            _ => w.local[k] = None,
        }
    }
    w.local[2] = None;
    if let Some(id) = crate::map::on_created(srv, it) {
        let same = |x: &Item| x.id == it.id && x.damage == it.damage && x.tag == it.tag;
        let fix = |c: &mut Item| {
            c.damage = id;
            if let Some(t) = c.tag.as_mut() {
                t.0.retain(|(k, _)| k != "map_is_scaling");
                if t.0.is_empty() {
                    c.tag = None;
                }
            }
        };
        let p = &mut srv.players[i];
        if let Some(c) = p.inv.cursor.as_mut().filter(|c| same(c)) {
            fix(c);
        } else if let Some(c) = p.inv.main.iter_mut().flatten().find(|c| same(c)) {
            fix(c);
        }
        srv.send_inventory(i);
    }
    carto_changed(srv, w);
    if let Some(p) = w.pos {
        crate::mob::sound(srv, "ui.cartography_table.take_result", p.0 as f64 + 0.5, p.1 as f64 + 0.5, p.2 as f64 + 0.5, 1.0, 1.0);
    }
}

/// bii.b(bfw, int) quickMoveStack 칸 고르기
pub fn carto_quick_target(s: usize, it: &Item) -> (usize, usize, bool) {
    let n = name16(it);
    if s == 2 {
        (3, 39, true)
    } else if s <= 1 {
        (3, 39, false)
    } else if n == "filled_map" {
        (0, 1, false)
    } else if matches!(n.as_str(), "paper" | "map" | "glass_pane") {
        (1, 2, false)
    } else if (3..30).contains(&s) {
        (30, 39, false)
    } else {
        (3, 30, false)
    }
}

#[cfg(test)]
mod fin1165_tests {
    use super::*;
    use crate::ver::{set_current, SrvVer};

    fn it16(n: &str) -> Item {
        let i = crate::v1165::tables::items_named16(n).expect(n);
        let (id, d) = crate::v1165::tables::item12(i).expect(n);
        Item::new(id, 1, d)
    }

    fn pats(it: &Item) -> Vec<(String, i32)> {
        match it.tag.as_ref().and_then(|t| t.compound("BlockEntityTag")).and_then(|b| b.get("Patterns")) {
            Some(crate::nbt::Tag::List(_, l)) => l.iter().filter_map(|t| t.compound()).map(|c| (c.str("Pattern").to_string(), c.int("Color") as i32)).collect(),
            _ => vec![],
        }
    }

    /// bjc: 단추 1(bl) + 빨강 염료(DyeColor 14) → 결과 깃발 1개 · 무늬 아이템(꽃 38) 은 넣는 순간 고름 · 꺼내면 깃발·염료 하나씩
    #[test]
    fn 베틀_정품_bjc() {
        set_current(SrvVer::V1_16_5);
        let mut w = Window::new(1, Kind::Loom);
        w.local = vec![None; 4];
        let mut b = it16("white_banner");
        b.count = 3;
        w.local[0] = Some(b);
        loom_changed(&mut w);
        let mut d = it16("red_dye");
        d.count = 2;
        w.local[1] = Some(d);
        loom_changed(&mut w);
        assert!(w.local[3].is_none(), "아직 안 고름");
        w.recipe = Some(1);
        loom_result(&mut w);
        let r = w.local[3].clone().expect("결과");
        assert_eq!((r.count, pats(&r)), (1, vec![("bl".to_string(), 14)]));
        w.local[2] = Some(it16("flower_banner_pattern"));
        w.local[3] = None;
        loom_changed(&mut w);
        assert_eq!(w.recipe, Some(38));
        assert_eq!(pats(w.local[3].as_ref().unwrap()), vec![("flo".to_string(), 14)]);
        // 무늬 아이템을 빼면 (결과가 있고 sel ≥ P−Q 인데 무늬 없음) → 결과 비우고 0
        w.local[2] = None;
        loom_changed(&mut w);
        assert_eq!((w.local[3].is_none(), w.recipe), (true, Some(0)));
        assert_eq!(LOOM_R, 34);
        set_current(SrvVer::V1_8_9);
    }
}
