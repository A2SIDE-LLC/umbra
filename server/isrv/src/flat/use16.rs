//! ---- blk1165 ---- 1.16.5 모드 확장 블록 쓰기 (shino 11-28 제보: 「1.16.5 블록 대부분 기능이 작동 안 함」).
//! 정품 서버와 Umbra 에 같은 대본(int1)을 돌려 견줬을 때 Umbra 에서 아무 일도 안 일어난 블록을 정품 1.16.5 코드대로 옮긴다.
//!
//! 정품 1.16.5 대조 (난독 → 공식):
//! btx BarrelBlock · ccc BarrelBlockEntity (startOpen 소리 adq.aj BARREL_OPEN·open=true, 5틱마다 recheck → 다 닫혔으면 adq.ai BARREL_CLOSE) ·
//! bxy LecternBlock · cdb LecternBlockEntity · bjb LecternMenu (책 놓기 adq.aY BOOK_PUT, 쪽 넘김 1043 + powered 2틱, 비교기 cdb.j) ·
//! bvk ComposterBlock (확률표 bvk.c, 1500 이벤트, 7 → 20틱 뒤 8 + adq.bX READY, 8 에서 뼛가루 + adq.bU EMPTY) ·
//! bzj RespawnAnchorBlock (발광석 충전 adq.my CHARGE, 지옥이 아니면 블록 지우고 폭발 5 + 불) ·
//! cau SweetBerryBushBlock (age > 1 수확 1 + rand(2) (+1 age 3), adq.oZ PICK_BERRIES, age 1) ·
//! bkq CompassItem.useOn (자석석: LodestonePos·LodestoneDimension·LodestoneTracked, adq.hu LODESTONE_COMPASS_LOCK) ·
//! buy CampfireBlock.use · ccm CampfireBlockEntity (칸 4, 굽기 조합법 시간, 다 익으면 aoq.a 로 떨굼, 꺼지면 −2) ·
//! bxe GrindstoneBlock·byd LoomBlock·bva CartographyTableBlock.use → 창 (container/flat.rs).

use super::Blk;
use crate::container::tiles::{self, TKind};
use crate::proto::{Item, Out};
use crate::server::Server;
use crate::tick;

type Pos = (i32, i32, i32);

fn blk(srv: &Server, p: Pos) -> Option<(&'static Blk, usize)> {
    super::ext(srv.world.get(p.0, p.1, p.2))
}

fn sound_at(srv: &Server, name: &str, x: f64, y: f64, z: f64, vol: f32, pitch: f32) {
    crate::mob::sound(srv, name, x, y, z, vol, pitch);
}

/// world.playSound(null, pos, …): 칸 가운데
fn sound(srv: &Server, p: Pos, name: &str, vol: f32, pitch: f32) {
    sound_at(srv, name, p.0 as f64 + 0.5, p.1 as f64 + 0.5, p.2 as f64 + 0.5, vol, pitch);
}

fn level_event(srv: &Server, p: Pos, ev: i32, data: i32) {
    let mut o = Out::id(0x28);
    o.i32(ev).pos(p.0, p.1, p.2).i32(data).bool(false);
    srv.broadcast(o);
}

fn set(srv: &mut Server, p: Pos, b: &Blk, i: usize) {
    tick::set_block(srv, p.0, p.1, p.2, b.raw(i));
}

fn num(b: &Blk, i: usize, prop: &str) -> i32 {
    b.get(i, prop).and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn name16(it: &Item) -> String {
    super::held_name16(it.id, it.damage).unwrap_or_default()
}

/// 손에 든 것 1개 줄임 (크리에이티브면 그대로)
fn shrink_held(srv: &mut Server, i: usize) {
    if srv.players[i].creative() {
        return;
    }
    let h = srv.players[i].inv.held;
    if let Some(x) = &mut srv.players[i].inv.main[h] {
        x.count -= 1;
        if x.count <= 0 {
            srv.players[i].inv.main[h] = None;
        }
    }
    srv.send_slot(i, 36 + h as i16);
}

/// Block.popResource: 칸 가운데 ±0.25 (줍기 지연 10)
fn pop(srv: &mut Server, p: Pos, it: Item) {
    let r = |s: &mut Server| s.mobs.rng().next_float() as f64 * 0.5 + 0.25;
    let (dx, dy, dz) = (r(srv), r(srv), r(srv));
    crate::entity::spawn_item_delay(srv, p.0 as f64 + dx, p.1 as f64 + dy, p.2 as f64 + dz, it, 10);
}

/// 블록 엔티티 종류 (container::tiles::TKind::of_block 갈래) — 1.16.5 모드만
pub fn tile_kind(id: u16) -> Option<TKind> {
    if !super::on() {
        return None;
    }
    let (b, _) = super::ext(id << 4)?;
    Some(match b.local() {
        "barrel" => TKind::Barrel,
        "lectern" => TKind::Lectern,
        "campfire" | "soul_campfire" => TKind::Campfire,
        _ => return None,
    })
}

/// 블록 쓰기 (Block.use). Some(true) = 처리함 (SUCCESS·CONSUME), Some(false) = PASS, None = 여기 블록 아님
pub fn activate(srv: &mut Server, i: usize, p: Pos) -> Option<bool> {
    let (b, _) = blk(srv, p)?;
    Some(match b.local() {
        // btx.use: 관전 아니면 창 (aea.aq OPEN_BARREL 통계는 안 셈)
        "barrel" => crate::container::flat::open_barrel(srv, i, p),
        "grindstone" => crate::container::flat::open_grindstone(srv, i, p),
        "loom" => crate::container::flat::open_loom(srv, i, p),
        "cartography_table" => crate::container::flat::open_cartography(srv, i, p),
        "lectern" => lectern_use(srv, i, p),
        "composter" => composter_use(srv, i, p),
        "respawn_anchor" => anchor_use(srv, i, p),
        "sweet_berry_bush" => berry_use(srv, i, p),
        "campfire" | "soul_campfire" => campfire_use(srv, i, p),
        _ => return None,
    })
}

/// 아이템 쓰기 (Item.useOn) — 블록 쓰기가 PASS 일 때 (tick/use_block 의 items::use_on_block 앞). true = 처리함
pub fn item_on_block(srv: &mut Server, i: usize, held: &Item, p: Pos) -> bool {
    if !super::on() {
        return false;
    }
    let Some((b, k)) = blk(srv, p) else { return false };
    match (b.local(), held.id) {
        // bmh WritableBookItem / bns WrittenBookItem.useOn → bxy.a tryPlaceBook (책이 없을 때만)
        ("lectern", 386 | 387) if b.get(k, "has_book") != Some("true") => {
            place_book(srv, i, p, held);
            true
        }
        ("lodestone", 345) => {
            lodestone_lock(srv, i, p, held);
            true
        }
        _ => false,
    }
}

/// 예약 틱 (flat::redstone::scheduled 의 나머지 갈래)
pub fn scheduled(srv: &mut Server, p: Pos) {
    let Some((b, k)) = blk(srv, p) else { return };
    match b.local() {
        // bvk.tick: level 7 → 8 (cycle) + READY
        "composter" if num(b, k, "level") == 7 => {
            set(srv, p, b, b.with(k, "level", "8"));
            sound(srv, p, "block.composter.ready", 1.0, 1.0);
            crate::redstone_diode::notify_comparators(srv, p);
        }
        "barrel" => barrel_recheck(srv, p, b, k),
        _ => {
            super::survive16::scheduled(srv, p);
        }
    }
}

// ───────── 통 ─────────

/// ccc.a(ceh, adp): 소리 자리 = 가운데 + facing / 2, 0.5 · 0.9..1.0
fn barrel_sound(srv: &mut Server, p: Pos, b: &Blk, k: usize, name: &str) {
    let (dx, dy, dz) = match b.get(k, "facing") {
        Some("down") => (0, -1, 0),
        Some("up") => (0, 1, 0),
        Some("north") => (0, 0, -1),
        Some("south") => (0, 0, 1),
        Some("west") => (-1, 0, 0),
        _ => (1, 0, 0),
    };
    let pitch = srv.mobs.rng().next_float() * 0.1 + 0.9;
    sound_at(srv, name, p.0 as f64 + 0.5 + dx as f64 / 2.0, p.1 as f64 + 0.5 + dy as f64 / 2.0, p.2 as f64 + 0.5 + dz as f64 / 2.0, 0.5, pitch);
}

/// ccc.c_(bfw) startOpen (보는 사람 수는 chest_viewers 가 이미 올림): 닫혀 있었으면 소리 + open=true, 5틱 뒤 다시 보기
pub fn barrel_opened(srv: &mut Server, p: Pos) {
    let Some((b, k)) = blk(srv, p) else { return };
    if b.local() != "barrel" {
        return;
    }
    if b.get(k, "open") != Some("true") {
        barrel_sound(srv, p, b, k, "block.barrel.open");
        set(srv, p, b, b.with(k, "open", "true"));
    }
    tick::schedule(srv, p.0, p.1, p.2, b.id, 5);
}

/// ccc.h() recheckOpen: 보는 사람이 있으면 5틱 뒤 또, 없으면 열려 있을 때 소리 + open=false
fn barrel_recheck(srv: &mut Server, p: Pos, b: &Blk, k: usize) {
    let n = tiles::with(|t| t.map.get(&p).map(|x| x.viewers.max(0)).unwrap_or(0));
    if n > 0 {
        tick::schedule(srv, p.0, p.1, p.2, b.id, 5);
    } else if b.get(k, "open") == Some("true") {
        barrel_sound(srv, p, b, k, "block.barrel.close");
        set(srv, p, b, b.with(k, "open", "false"));
    }
}

// ───────── 독서대 ─────────

/// aeg.Z lectern_books 태그: 글 쓴 책 · 책과 깃펜
pub fn is_lectern_book(it: &Item) -> bool {
    matches!(it.id, 386 | 387)
}

/// bns.g(bmb) getPageCount: tag.pages 개수
pub fn page_count(it: &Item) -> i32 {
    it.tag.as_ref().map(|t| t.list("pages").len() as i32).unwrap_or(0)
}

/// afm.a(int, int, int) Mth.clamp (min > max 일 때도 정품 순서 그대로)
fn mth_clamp(v: i32, lo: i32, hi: i32) -> i32 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

fn lectern_use(srv: &mut Server, i: usize, p: Pos) -> bool {
    let Some((b, k)) = blk(srv, p) else { return false };
    if b.get(k, "has_book") == Some("true") {
        return crate::container::flat::open_lectern(srv, i, p);
    }
    // 책 아닌 것을 들었으면 CONSUME (놓기 막음), 빈손·책이면 PASS (책은 item_on_block 이 놓는다)
    srv.players[i].inv.held_item().is_some_and(|h| !is_lectern_book(h))
}

/// bxy.b(brx, fx, ceh, bmb) placeBook: 1개를 블록 엔티티에 · has_book=true (+ 아래 칸 알림) · BOOK_PUT
fn place_book(srv: &mut Server, i: usize, p: Pos, held: &Item) {
    if tiles::ensure(srv, p).is_none() {
        return;
    }
    let mut one = held.clone();
    one.count = 1;
    tiles::with(|t| {
        if let Some(x) = t.map.get_mut(&p) {
            x.items[0] = Some(one);
            x.page = 0;
            x.dirty = true;
        }
    });
    set_has_book(srv, p, true);
    sound(srv, p, "item.book.put", 1.0, 1.0);
    // ServerPlayerGameMode.useItemOn: 크리에이티브는 개수를 되돌림
    shrink_held(srv, i);
}

/// bxy.a(brx, fx, ceh, boolean) resetBookState: powered=false · has_book · 아래 칸 알림
fn set_has_book(srv: &mut Server, p: Pos, has: bool) {
    let Some((b, k)) = blk(srv, p) else { return };
    let k2 = b.with(b.with(k, "powered", "false"), "has_book", if has { "true" } else { "false" });
    set(srv, p, b, k2);
    tick::notify_block(srv, p.0, p.1 - 1, p.2);
    crate::redstone_diode::notify_comparators(srv, p);
}

/// cdb.a(int) setPage: clamp(n, 0, 쪽 수 − 1), 바뀌었으면 bxy.a(brx, fx, ceh) signalPageChange (powered 2틱 + 1043)
pub fn lectern_set_page(srv: &mut Server, p: Pos, n: i32) {
    let changed = tiles::with(|t| {
        let x = t.map.get_mut(&p)?;
        let total = x.items[0].as_ref().map(page_count).unwrap_or(0);
        let c = mth_clamp(n, 0, total - 1);
        (c != x.page).then(|| {
            x.page = c;
            x.dirty = true;
        })
    });
    if changed.is_none() {
        return;
    }
    if let Some((b, k)) = blk(srv, p) {
        set(srv, p, b, b.with(k, "powered", "true"));
        tick::notify_block(srv, p.0, p.1 - 1, p.2);
        tick::schedule(srv, p.0, p.1, p.2, b.id, 2);
    }
    level_event(srv, p, 1043, 0);
    crate::redstone_diode::notify_comparators(srv, p);
}

/// 독서대 예약 틱: powered=false + 아래 칸 알림
pub fn lectern_unpower(srv: &mut Server, p: Pos) {
    let Some((b, k)) = blk(srv, p) else { return };
    if b.get(k, "powered") == Some("true") {
        set(srv, p, b, b.with(k, "powered", "false"));
        tick::notify_block(srv, p.0, p.1 - 1, p.2);
    }
}

/// bjb 단추 3 (cdb 칸 b(0) removeItemNoUpdate): 책을 꺼내고 has_book=false
pub fn lectern_take(srv: &mut Server, p: Pos) -> Option<Item> {
    let book = tiles::with(|t| {
        let x = t.map.get_mut(&p)?;
        x.page = 0;
        x.dirty = true;
        x.items[0].take()
    })?;
    set_has_book(srv, p, false);
    Some(book)
}

/// bxy getAnalogOutputSignal: 책이 있으면 cdb.j = floor(쪽 / (쪽 수 − 1) × 14) + (독서대 책이면 1)
pub fn lectern_signal(srv: &Server, p: Pos) -> i32 {
    let Some((b, k)) = blk(srv, p) else { return 0 };
    if b.get(k, "has_book") != Some("true") {
        return 0;
    }
    tiles::with(|t| {
        let Some(x) = t.map.get(&p) else { return 0 };
        let Some(book) = x.items[0].as_ref().filter(|it| is_lectern_book(it)) else {
            return 0;
        };
        let total = page_count(book);
        let f = if total > 1 {
            mth_clamp(x.page, 0, total - 1) as f32 / (total as f32 - 1.0)
        } else {
            1.0
        };
        (f * 14.0).floor() as i32 + 1
    })
}

// ───────── 퇴비통 ─────────

/// bvk.c() 확률표 (1.16 아이템 이름 → 확률). 정품 순서 그대로
const COMPOST: &[(&str, f32)] = &[
    ("jungle_leaves", 0.3), ("oak_leaves", 0.3), ("spruce_leaves", 0.3), ("dark_oak_leaves", 0.3), ("acacia_leaves", 0.3), ("birch_leaves", 0.3),
    ("oak_sapling", 0.3), ("spruce_sapling", 0.3), ("birch_sapling", 0.3), ("jungle_sapling", 0.3), ("acacia_sapling", 0.3), ("dark_oak_sapling", 0.3),
    ("beetroot_seeds", 0.3), ("dried_kelp", 0.3), ("grass", 0.3), ("kelp", 0.3), ("melon_seeds", 0.3), ("pumpkin_seeds", 0.3), ("seagrass", 0.3),
    ("sweet_berries", 0.3), ("wheat_seeds", 0.3),
    ("dried_kelp_block", 0.5), ("tall_grass", 0.5), ("cactus", 0.5), ("sugar_cane", 0.5), ("vine", 0.5), ("nether_sprouts", 0.5), ("weeping_vines", 0.5),
    ("twisting_vines", 0.5), ("melon_slice", 0.5),
    ("sea_pickle", 0.65), ("lily_pad", 0.65), ("pumpkin", 0.65), ("carved_pumpkin", 0.65), ("melon", 0.65), ("apple", 0.65), ("beetroot", 0.65),
    ("carrot", 0.65), ("cocoa_beans", 0.65), ("potato", 0.65), ("wheat", 0.65), ("brown_mushroom", 0.65), ("red_mushroom", 0.65), ("mushroom_stem", 0.65),
    ("crimson_fungus", 0.65), ("warped_fungus", 0.65), ("nether_wart", 0.65), ("crimson_roots", 0.65), ("warped_roots", 0.65), ("shroomlight", 0.65),
    ("dandelion", 0.65), ("poppy", 0.65), ("blue_orchid", 0.65), ("allium", 0.65), ("azure_bluet", 0.65), ("red_tulip", 0.65), ("orange_tulip", 0.65),
    ("white_tulip", 0.65), ("pink_tulip", 0.65), ("oxeye_daisy", 0.65), ("cornflower", 0.65), ("lily_of_the_valley", 0.65), ("wither_rose", 0.65),
    ("fern", 0.65), ("sunflower", 0.65), ("lilac", 0.65), ("rose_bush", 0.65), ("peony", 0.65), ("large_fern", 0.65),
    ("hay_block", 0.85), ("brown_mushroom_block", 0.85), ("red_mushroom_block", 0.85), ("nether_wart_block", 0.85), ("warped_wart_block", 0.85),
    ("bread", 0.85), ("baked_potato", 0.85), ("cookie", 0.85),
    ("cake", 1.0), ("pumpkin_pie", 1.0),
];

pub fn compost_chance(name: &str) -> Option<f32> {
    COMPOST.iter().find(|c| c.0 == name).map(|c| c.1)
}

fn composter_use(srv: &mut Server, i: usize, p: Pos) -> bool {
    let Some((b, k)) = blk(srv, p) else { return false };
    let lvl = num(b, k, "level");
    let chance = srv.players[i].inv.held_item().and_then(|h| compost_chance(&name16(h)));
    if lvl < 8 {
        if let Some(c) = chance {
            if lvl < 7 {
                // bvk.b(ceh, bry, fx, bmb) addItem: (레벨 0 이고 확률 > 0) 이거나 nextDouble < 확률이면 +1 (7 이 되면 20틱 예약)
                let up = (lvl == 0 && c > 0.0) || srv.mobs.rng().next_double() < c as f64;
                if up {
                    set(srv, p, b, b.with(k, "level", &(lvl + 1).to_string()));
                    if lvl + 1 == 7 {
                        tick::schedule(srv, p.0, p.1, p.2, b.id, 20);
                    }
                    crate::redstone_diode::notify_comparators(srv, p);
                }
                level_event(srv, p, 1500, up as i32);
                shrink_held(srv, i);
            }
            return true;
        }
    }
    if lvl == 8 {
        // bvk.d(ceh, brx, fx) extractProduce: 뼛가루 (0.15..0.85, 0.66..1.36, 0.15..0.85) · 줍기 지연 10 · level 0 · EMPTY
        let f = |s: &mut Server| s.mobs.rng().next_float() as f64;
        let x = f(srv) * 0.7 + 0.15;
        let y = f(srv) * 0.7 + 0.060000002f32 as f64 + 0.6;
        let z = f(srv) * 0.7 + 0.15;
        crate::entity::spawn_item_delay(srv, p.0 as f64 + x, p.1 as f64 + y, p.2 as f64 + z, Item::new(351, 1, 15), 10);
        set(srv, p, b, b.with(k, "level", "0"));
        sound(srv, p, "block.composter.empty", 1.0, 1.0);
        crate::redstone_diode::notify_comparators(srv, p);
        return true;
    }
    false
}

// ───────── 리스폰 정박기 ─────────

fn anchor_use(srv: &mut Server, i: usize, p: Pos) -> bool {
    let Some((b, k)) = blk(srv, p) else { return false };
    let charges = num(b, k, "charges");
    let glow = srv.players[i].inv.held_item().is_some_and(|h| h.id == 89);
    if glow && charges < 4 {
        // bzj.a(brx, fx, ceh) charge: +1 (flag 3) · CHARGE
        set(srv, p, b, b.with(k, "charges", &(charges + 1).to_string()));
        sound(srv, p, "block.respawn_anchor.charge", 1.0, 1.0);
        crate::redstone_diode::notify_comparators(srv, p);
        shrink_held(srv, i);
        return true;
    }
    if charges == 0 {
        return false;
    }
    // bzj.a(brx) canSetSpawn = dimensionType.respawnAnchorWorks (지옥만)
    if srv.world.dim != -1 {
        anchor_explode(srv, p);
        return true;
    }
    // 지옥: 다시 살아날 자리 정하기 + SET_SPAWN (aah.a setRespawnPosition)
    let pl = &mut srv.players[i];
    if pl.spawn_point != Some(p) || pl.spawn_dim != srv.world.dim {
        pl.spawn_point = Some(p);
        pl.spawn_dim = srv.world.dim;
        pl.spawn_forced = false;
        sound(srv, p, "block.respawn_anchor.set_spawn", 1.0, 1.0);
    }
    true
}

/// bzj.a(aqe, brw, fx) findStandUpPosition + 리스폰 시 충전 1 소모 (charges > 0)
pub fn anchor_respawn(srv: &mut Server, p: Pos) -> Option<(f64, f64, f64)> {
    let (b, k) = blk(srv, p)?;
    if b.local() != "respawn_anchor" {
        return None;
    }
    let charges = num(b, k, "charges");
    if charges <= 0 {
        return None;
    }
    let spot = anchor_stand_up(srv, p)?;
    set(srv, p, b, b.with(k, "charges", &(charges - 1).to_string()));
    crate::redstone_diode::notify_comparators(srv, p);
    sound(srv, p, "block.respawn_anchor.deplete", 1.0, 1.0);
    Some((spot.0 as f64 + 0.5, spot.1 as f64 + 0.1, spot.2 as f64 + 0.5))
}

fn anchor_stand_up(srv: &Server, p: Pos) -> Option<Pos> {
    const RING: [(i32, i32); 8] = [(0, -1), (-1, 0), (0, 1), (1, 0), (-1, -1), (1, -1), (-1, 1), (1, 1)];
    let free = |x: i32, y: i32, z: i32| {
        let s = srv.world.get(x, y, z);
        let m = crate::randtick::mat(s);
        !crate::randtick::mat_solid(m) && !crate::randtick::mat_liquid(m)
    };
    let solid = |x: i32, y: i32, z: i32| {
        let s = srv.world.get(x, y, z);
        crate::randtick::mat_solid(crate::randtick::mat(s))
    };
    for dy in [0, -1, 1] {
        for (dx, dz) in RING {
            let (x, y, z) = (p.0 + dx, p.1 + dy, p.2 + dz);
            if y >= 1 && solid(x, y - 1, z) && free(x, y, z) && free(x, y + 1, z) {
                return Some((x, y, z));
            }
        }
    }
    // 정박기 바로 위
    if free(p.0, p.1 + 1, p.2) && free(p.0, p.1 + 2, p.2) {
        return Some((p.0, p.1 + 1, p.2));
    }
    None
}

/// bzj.d(ceh, brx, fx) explode: 블록을 지우고 가운데에서 5, 불 붙이기 (Explosion.finalizeExplosion: 지운 칸마다 1/3 확률로
/// 공기이고 아래가 단단하면 불). 정품은 물 가까이면 그 칸 저항을 물처럼 보는 계산기를 쓴다 — 미완(일반 폭발)
fn anchor_explode(srv: &mut Server, p: Pos) {
    tick::set_block(srv, p.0, p.1, p.2, 0);
    let hit = crate::mob::explode::explode(srv, None, p.0 as f64 + 0.5, p.1 as f64 + 0.5, p.2 as f64 + 0.5, 5.0, true);
    for q in hit {
        if srv.mobs.rng().next_int_n(3) == 0 && srv.world.get(q.0, q.1, q.2) == 0 && crate::block::row(srv.world.get(q.0, q.1 - 1, q.2) >> 4).opaque_cube {
            tick::set_block(srv, q.0, q.1, q.2, 51 << 4);
        }
    }
}

// ───────── 달콤한 열매 덤불 ─────────

fn berry_use(srv: &mut Server, i: usize, p: Pos) -> bool {
    let Some((b, k)) = blk(srv, p) else { return false };
    let age = num(b, k, "age");
    let bone = srv.players[i].inv.held_item().is_some_and(|h| h.id == 351 && h.damage == 15);
    if age != 3 && bone {
        return false;
    }
    if age <= 1 {
        return false;
    }
    let n = 1 + srv.mobs.rng().next_int_n(2) + (age == 3) as i32;
    if let Some(it) = super::item_named("sweet_berries") {
        pop(srv, p, Item::new(it.id as i16, n as i8, 0));
    }
    let pitch = 0.8 + srv.mobs.rng().next_float() * 0.4;
    sound(srv, p, "item.sweet_berries.pick_from_bush", 1.0, pitch);
    set(srv, p, b, b.with(k, "age", "1"));
    true
}

// ───────── 자석석 나침반 ─────────

/// bkq.a(boa) useOn: LODESTONE_COMPASS_LOCK · 한 개(서바이벌)면 그 나침반에, 아니면 새 나침반(태그 복사)을 주고 하나 줄임
fn lodestone_lock(srv: &mut Server, i: usize, p: Pos, held: &Item) {
    sound(srv, p, "item.lodestone_compass.lock", 1.0, 1.0);
    let dim = crate::v1165::tables::world_of(srv.world.dim).0;
    let tagged = |mut t: crate::nbt::Compound| {
        let mut pos = crate::nbt::Compound::new();
        pos.set("X", crate::nbt::Tag::Int(p.0));
        pos.set("Y", crate::nbt::Tag::Int(p.1));
        pos.set("Z", crate::nbt::Tag::Int(p.2));
        t.set("LodestonePos", crate::nbt::Tag::Compound(pos));
        t.set("LodestoneDimension", crate::nbt::Tag::Str(dim.to_string()));
        t.set("LodestoneTracked", crate::nbt::Tag::Byte(1));
        t
    };
    let h = srv.players[i].inv.held;
    if !srv.players[i].creative() && held.count == 1 {
        if let Some(x) = &mut srv.players[i].inv.main[h] {
            x.tag = Some(tagged(x.tag.take().unwrap_or_default()));
        }
        srv.send_slot(i, 36 + h as i16);
    } else {
        let mut c = Item::new(345, 1, 0);
        c.tag = Some(tagged(held.tag.clone().unwrap_or_default()));
        shrink_held(srv, i);
        if let Some(left) = srv.players[i].inv.add(c) {
            crate::entity::drop_from_player(srv, i, left, false);
        }
        srv.send_inventory(i);
    }
}

// ───────── 모닥불 ─────────

fn campfire_recipe(it: &Item) -> Option<(Item, i32)> {
    let act = crate::datapack::active()?;
    act.recipes.campfire.iter().find(|(s, _)| s.input.0 == it.id && (s.input.1 == 32767 || s.input.1 == it.damage)).map(|(s, t)| (s.out.clone(), *t))
}

/// buy.use: 굽는 조합법이 있는 것을 들었고 빈 칸이 있으면 올림 (크리에이티브는 복사본)
fn campfire_use(srv: &mut Server, i: usize, p: Pos) -> bool {
    let Some(held) = srv.players[i].inv.held_item().cloned() else { return false };
    if tiles::ensure(srv, p).is_none() {
        return false;
    }
    // ccm.a(bmb): 빈 칸이 없으면 조합법 없음
    let free = tiles::with(|t| t.map.get(&p).and_then(|x| x.items.iter().position(|s| s.is_none())));
    let Some(k) = free else { return false };
    let Some((_, time)) = campfire_recipe(&held) else { return false };
    let mut one = held.clone();
    one.count = 1;
    tiles::with(|t| {
        if let Some(x) = t.map.get_mut(&p) {
            x.cf_total[k] = time;
            x.cf_time[k] = 0;
            x.items[k] = Some(one);
            x.dirty = true;
        }
    });
    shrink_held(srv, i);
    campfire_send(srv, p);
    true
}

/// ccm.aj_ (서버): 켜져 있으면 칸마다 +1, 다 익으면 결과를 aoq.a 로 떨구고 비움 · 꺼져 있으면 −2 (0..총)
pub fn campfire_tick(srv: &mut Server, p: Pos) {
    let Some((b, k)) = blk(srv, p) else { return };
    let lit = b.get(k, "lit") == Some("true");
    let mut done: Vec<Item> = Vec::new();
    tiles::with(|t| {
        let Some(x) = t.map.get_mut(&p) else { return };
        for s in 0..4 {
            if x.items[s].is_none() {
                continue;
            }
            if lit {
                x.cf_time[s] += 1;
                if x.cf_time[s] >= x.cf_total[s] {
                    done.push(x.items[s].take().unwrap());
                    x.dirty = true;
                }
            } else if x.cf_time[s] > 0 {
                x.cf_time[s] = mth_clamp(x.cf_time[s] - 2, 0, x.cf_total[s]);
            }
        }
    });
    if done.is_empty() {
        return;
    }
    for it in done {
        let out = campfire_recipe(&it).map(|(o, _)| o).unwrap_or(it);
        tiles::drop_stack(srv, p, out);
    }
    campfire_send(srv, p);
}

/// bxy.d(ceh, brx, fx) popBook: (x + 0.5 + 0.25·facing.x, y + 1, z + 0.5 + 0.25·facing.z) 에 new bcv + m() (줍기 지연 10).
/// 속도는 bcv 생성자 그대로 (r·0.2 − 0.1, 0.2, r·0.2 − 0.1)
pub fn lectern_pop(srv: &mut Server, p: Pos, it: Item) {
    let (fx, fz) = match blk(srv, p).and_then(|(b, k)| b.get(k, "facing").map(str::to_string)).as_deref() {
        Some("north") => (0.0, -1.0),
        Some("south") => (0.0, 1.0),
        Some("west") => (-1.0, 0.0),
        Some("east") => (1.0, 0.0),
        _ => (0.0, 0.0),
    };
    let (x, z) = (p.0 as f64 + 0.5 + (0.25f32 * fx) as f64, p.2 as f64 + 0.5 + (0.25f32 * fz) as f64);
    crate::entity::spawn_item_delay(srv, x, (p.1 + 1) as f64, z, it, 10);
}

/// aoq.a(brx, double, double, double, bmb) Containers.dropItemStack (1.16): 아이템 너비 aqe.L 0.25 →
/// x/z = floor + r·0.75 + 0.125 · y = floor + r·0.75 · 10~30 개씩 new bcv (줍기 지연 0) 에 속도 (g·0.05, g·0.05 + 0.2, g·0.05).
/// 전에는 1.8 InventoryHelper(0.1~0.9·지연 10)를 써서, int1 J 에서 정품은 북쪽에 떨어지고 우리는 플레이어 쪽으로 굴러와 주웠다
pub fn drop16(srv: &mut Server, p: Pos, mut it: Item) {
    let r = srv.mobs.rng();
    let x = p.0 as f64 + r.next_double() * 0.75 + 0.125;
    let y = p.1 as f64 + r.next_double() * 0.75;
    let z = p.2 as f64 + r.next_double() * 0.75 + 0.125;
    while it.count > 0 {
        let r = srv.mobs.rng();
        let n = ((r.next_int_n(21) + 10) as i8).min(it.count);
        it.count -= n;
        let mut part = it.clone();
        part.count = n;
        let g = 0.05f32 as f64;
        let (vx, vy, vz) = (r.next_gaussian() * g, r.next_gaussian() * g + 0.2f32 as f64, r.next_gaussian() * g);
        crate::entity::spawn_item_motion_delay(srv, x, y, z, part, vx, vy, vz, 0);
    }
}

/// ccm.a() getUpdatePacket: ow ClientboundBlockEntityDataPacket(pos, 13, Items) — 1.16 클라 ver::v1165::campfire 가 그린다
fn campfire_send(srv: &Server, p: Pos) {
    let items = tiles::with(|t| t.map.get(&p).map(|x| x.items.clone()).unwrap_or_default());
    let mut list = Vec::new();
    for (k, it) in items.iter().enumerate() {
        let Some(it) = it else { continue };
        let Some(name) = super::held_name16(it.id, it.damage) else { continue };
        let mut c = crate::nbt::Compound::new();
        c.set("Slot", crate::nbt::Tag::Byte(k as i8));
        c.set("id", crate::nbt::Tag::Str(format!("minecraft:{name}")));
        c.set("Count", crate::nbt::Tag::Byte(it.count));
        list.push(crate::nbt::Tag::Compound(c));
    }
    let mut c = crate::nbt::Compound::new();
    c.set("Items", crate::nbt::Tag::List(10, list));
    let mut o = Out::id(0x09);
    o.i64(crate::v1165::meta::pos14(p.0, p.1, p.2)).u8(13).bytes(&crate::v1165::tables::net_nbt(&c));
    srv.broadcast(crate::v1165::wire::raw16(o));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 정품_퇴비_확률표() {
        assert_eq!(COMPOST.len(), 79);
        assert_eq!(compost_chance("pumpkin_pie"), Some(1.0));
        assert_eq!(compost_chance("wheat_seeds"), Some(0.3));
        assert_eq!(compost_chance("melon_slice"), Some(0.5));
        assert_eq!(compost_chance("hay_block"), Some(0.85));
        assert_eq!(compost_chance("stone"), None);
    }

    #[test]
    fn 독서대_쪽_고정과_비교기() {
        assert_eq!(mth_clamp(5, 0, 2), 2);
        assert_eq!(mth_clamp(-1, 0, 2), 0);
        // 쪽이 없는 책: 정품 Mth.clamp(0, 0, -1) = -1
        assert_eq!(mth_clamp(0, 0, -1), -1);
    }

    fn with16<T>(f: impl FnOnce() -> T) -> T {
        crate::ver::set_current(crate::ver::SrvVer::V1_16_5);
        let r = f();
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        r
    }

    fn raw(name: &str, props: &[(&str, &str)]) -> u16 {
        let p: Vec<(String, String)> = props.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        crate::flat::up(crate::flat::state_of(&format!("minecraft:{name}"), &p).unwrap())
    }

    fn add_player(srv: &mut Server) {
        let (conn, rx) = crate::conn::Conn::test();
        std::mem::forget(rx);
        let eid = (1 + srv.players.len()) as i32;
        let mut p = crate::player::Player::new(eid, "anchor_tester".to_string(), eid as u128, conn);
        p.joined = true;
        p.x = 0.5;
        p.y = 4.0;
        p.z = 0.5;
        p.on_ground = true;
        srv.players.push(p);
    }

    #[test]
    fn respawn_anchor_overworld_explodes() {
        with16(|| {
            let mut srv = crate::server::test_server("anchor-ow", 1);
            add_player(&mut srv);
            srv.world.dim = 0;
            let p = (0, 4, 0);
            srv.world.set(p.0, p.1, p.2, raw("respawn_anchor", &[("charges", "0")]));
            // Surround with dirt blocks so explosion damage is observable.
            srv.world.set(1, 4, 0, 3 << 4);
            srv.world.set(-1, 4, 0, 3 << 4);
            // Uncharged anchor right-click with empty hand does nothing.
            assert!(!anchor_use(&mut srv, 0, p));
            // Hold glowstone (id 89) -> charge 0 -> 1.
            let held = srv.players[0].inv.held;
            srv.players[0].inv.main[held] = Some(Item::new(89, 2, 0));
            assert!(anchor_use(&mut srv, 0, p));
            let (b, k) = blk(&srv, p).unwrap();
            assert_eq!(num(b, k, "charges"), 1);

            // Empty hand right-click on charged anchor in Overworld -> clears block and explodes.
            srv.players[0].inv.main[held] = None;
            assert!(anchor_use(&mut srv, 0, p));
            assert_eq!(srv.world.get(p.0, p.1, p.2), 0, "anchor cleared on Overworld explosion");
            assert_eq!(srv.players[0].spawn_point, None, "Overworld explosion does not set spawn");
        });
    }

    #[test]
    fn respawn_anchor_nether_spawn_and_consume() {
        with16(|| {
            let mut srv = crate::server::test_server("anchor-nether", 1);
            add_player(&mut srv);
            srv.world.dim = -1;
            let p = (0, 4, 0);
            srv.world.set(p.0, p.1, p.2, raw("respawn_anchor", &[("charges", "2")]));
            // Right-click in Nether sets spawn_point & spawn_dim = -1.
            assert!(anchor_use(&mut srv, 0, p));
            assert_eq!(srv.players[0].spawn_point, Some(p));
            assert_eq!(srv.players[0].spawn_dim, -1);

            // First respawn consumes 1 charge (2 -> 1) and returns a safe spot.
            let spot1 = crate::sleep::respawn_spot(&mut srv, 0);
            assert!(spot1.is_some(), "charged Nether anchor provides respawn spot");
            let (b, k) = blk(&srv, p).unwrap();
            assert_eq!(num(b, k, "charges"), 1, "first respawn consumes 1 charge");

            // Second respawn consumes last charge (1 -> 0).
            let spot2 = crate::sleep::respawn_spot(&mut srv, 0);
            assert!(spot2.is_some(), "anchor with 1 charge still provides respawn spot");
            let (b, k) = blk(&srv, p).unwrap();
            assert_eq!(num(b, k, "charges"), 0, "second respawn consumes last charge");

            // Third respawn fails (charges == 0) and clears spawn_point / spawn_dim.
            let spot3 = crate::sleep::respawn_spot(&mut srv, 0);
            assert!(spot3.is_none(), "depleted anchor cannot respawn");
            assert_eq!(srv.players[0].spawn_point, None);
            assert_eq!(srv.players[0].spawn_dim, 0);
        });
    }
}
