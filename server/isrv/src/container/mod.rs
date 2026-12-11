//! 컨테이너 창 (정품 xi Container 와 그 자식들, lf EntityPlayerMP 의 창 열기/닫기, lm NetHandlerPlayServer C0E/C0D/C0F).
//!
//! - 창 0 = 플레이어 창 (xy ContainerPlayer, 2×2 조합) — 칸 저장소는 그대로 `Inventory` (조합칸 = inv.craft).
//! - 작업대 xq, 상자 xo (큰 상자 of InventoryLargeChest), 엔더 상자, 화로 xu, 디스펜서/드로퍼 xr, 호퍼 xw, 양조대 xm,
//!   인챈트 xs (enchant.rs), 모루 xk (anvil.rs).
//! - slotClick(xi.a(int,int,int,wn)) 은 정품 7가지 모드(0 누르기·1 shift·2 숫자키·3 복제·4 버리기·5 끌기·6 두 번 누르기) 그대로 옮김.
//! - 정품과 다른 점: 조합 결과 칸도 S2F 로 보낸다 (정품 서버는 yf SlotCrafting 칸을 안 보내고 클라가 스스로 계산 — 우리 클라는 계산하지 않음).
//!   받아들인 클릭 뒤에도 바뀐 칸을 S2F 로 보낸다 (정품은 isChangingQuantityOnly 로 안 보냄; 같은 값이라 정품 클라도 문제없음).

pub mod tiles;

use crate::craft;
use crate::proto::{Item, Out};
use crate::server::Server;
use std::cell::RefCell;
use std::collections::HashMap;
use tiles::{Pos, TKind};
use crate::v1122::blocks as b12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Player,
    Workbench,
    Chest,
    Ender,
    Furnace,
    Dispenser,
    Hopper,
    Brewing,
    Enchant,
    Anvil,
    /// yb ContainerMerchant (주민 거래)
    Villager,
    /// rs-vehicle: 상자 수레 (27칸), 호퍼 수레 (5칸)
    CartChest,
    CartHopper,
    /// akv TileEntityBeacon (신호기)
    Beacon,
    /// xx ContainerHorseInventory (말 인벤토리: 안장·갑옷·상자)
    Horse,
    /// ---- mods v6 컨테이너 ---- v5 블록 인벤토리 (정품 상자 창으로 열고 칸 규칙은 정의)
    V5,
    /// ---- sbwengine ---- 엔티티(또는 모드 가상 키)에 붙은 모드 상자 (v5/entinv.rs, 정품 상자 창)
    EntInv,
    /// ---- isflat ---- 1.16 대장장이 작업대 (container/flat.rs)
    Smithing,
    /// ---- isflat ---- 1.16 석재 절단기 (container/flat.rs): local 0 재료 · 1 결과, recipe = 고른 번호
    Stonecutter,
    /// ---- blk1165 ---- 1.16 숫돌 biw GrindstoneMenu: local 0·1 재료 · 2 결과 (container/flat.rs)
    Grindstone,
    /// ---- blk1165 ---- 1.16 베틀 bjc LoomMenu: local 0 깃발 · 1 염료 · 2 무늬 · 3 결과 (결과 계산은 미완)
    Loom,
    /// ---- blk1165 ---- 1.16 지도 제작대 bii CartographyTableMenu: local 0 지도 · 1 재료 · 2 결과 (결과 계산은 미완)
    Cartography,
    /// ---- blk1165 ---- 1.16 독서대 bjb LecternMenu: 칸 하나 (Tile 0 = 책), 진행값 0 = 쪽
    Lectern,
}

/// 칸이 가리키는 저장소
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum St {
    /// wm InventoryPlayer 칸 (0..8 핫바, 9..35 가방, 36..39 갑옷 발..머리)
    Inv(usize),
    /// 조합칸 (창 0 은 inv.craft, 작업대는 창 안)
    Grid(usize),
    /// 조합 결과 (ye InventoryCraftResult)
    Result,
    Tile(Pos, usize),
    /// 창이 가진 칸 (엔더 상자 내용, 인챈트·모루 입력, 모루 결과)
    Local(usize),
    /// 탈것(상자·호퍼 수레)의 칸 — minecart.rs 저장소
    Cart(i32, usize),
    /// ---- sbwengine ---- 모드 엔티티 상자 칸 (손잡이 = v5/entinv.rs handle, 칸)
    Ent(u32, usize),
    /// ---- mods v6 컨테이너 ---- 정품 상자 창을 9 의 배수로 채우는 잠긴 빈칸 (늘 비고, 못 넣음)
    Pad,
}

pub struct Window {
    pub id: u8,
    pub kind: Kind,
    pub slots: Vec<St>,
    pub grid: Vec<Option<Item>>,
    pub result: Option<Item>,
    pub recipe: Option<usize>,
    pub local: Vec<Option<Item>>,
    /// yf.c / xv.b: 결과 칸에서 꺼낸 개수 (onCrafting 에 넘김)
    pub taken: i32,
    /// 블록 자리 (거리 검사·닫을 때 상자 뚜껑)
    pub pos: Option<Pos>,
    /// 탈것 eid (상자·호퍼 수레 창)
    pub cart: Option<i32>,
    /// ---- sbwengine ---- 모드 엔티티 상자: (손잡이, 붙은 eid — -1 이면 가상 상자)
    pub ent: Option<(u32, i32)>,
    /// ---- rtmgaps ---- 모드 엔티티 상자 정의(`ent_open_def`)의 칸 규칙 — 넣을 수 있는 것·칸 최대·집기 (원본 IInventory.getInventoryStackLimit·Slot 규칙)
    pub ent_def: Option<std::sync::Arc<crate::v5::inv::InvDef>>,
    /// xx 말 창: 말 eid (칸을 바꿀 때 말 인벤토리·깃발로 되쓴다)
    pub horse: Option<i32>,
    /// xx: 말 종류 (tp.cl) — 갑옷 칸은 종류 0 만 쓸 수 있다
    pub horse_type: i32,
    /// 상자 뚜껑 세는 타일들 (큰 상자는 둘)
    pub chests: Vec<Pos>,
    sent: Vec<Option<Item>>,
    sent_cursor: Option<Item>,
    sent_props: Vec<i32>,
    drag_stage: i32,
    drag_kind: i32,
    drag_slots: Vec<usize>,
    /// xi.i: 거절된 클릭 뒤 C0F 가 올 때까지 클릭 무시 (getCanCraft)
    can_craft: bool,
    rejected_action: Option<i16>,
    pub ench: enchant::State,
    pub anvil: anvil::State,
    /// 주민 거래: 상대 몹 eid, 고른 거래 번호(yb.e), 지금 결과의 거래 번호
    pub merchant: Option<i32>,
    pub trade_sel: i32,
    pub trade_cur: Option<usize>,
}

pub mod anvil;
pub mod enchant;
pub mod flat; // ---- isflat ----
pub mod recipe12;

impl Window {
    fn new(id: u8, kind: Kind) -> Window {
        Window {
            id,
            kind,
            slots: Vec::new(),
            grid: Vec::new(),
            result: None,
            recipe: None,
            local: Vec::new(),
            taken: 0,
            pos: None,
            cart: None,
            ent: None,
            ent_def: None,
            horse: None,
            horse_type: 0,
            chests: Vec::new(),
            sent: Vec::new(),
            sent_cursor: None,
            sent_props: Vec::new(),
            drag_stage: 0,
            drag_kind: 0,
            drag_slots: Vec::new(),
            can_craft: true,
            rejected_action: None,
            ench: Default::default(),
            anvil: Default::default(),
            merchant: None,
            trade_sel: 0,
            trade_cur: None,
        }
    }
    fn add_player_slots(&mut self) {
        for k in 9..36 {
            self.slots.push(St::Inv(k));
        }
        for k in 0..9 {
            self.slots.push(St::Inv(k));
        }
    }
    /// xy ContainerPlayer: 0 결과, 1..4 조합, 5..8 갑옷(머리부터 = wm 39..36), 9..35, 36..44
    pub fn player() -> Window {
        let mut w = Window::new(0, Kind::Player);
        w.slots.push(St::Result);
        for k in 0..4 {
            w.slots.push(St::Grid(k));
        }
        for k in 0..4 {
            w.slots.push(St::Inv(39 - k));
        }
        w.add_player_slots();
        // ---- isrv12c ---- 1.12 agi: 45 = 보조손 (aec 40)
        if crate::ver::current().v19() {
            w.slots.push(St::Inv(40));
        }
        w
    }

    /// yb ContainerMerchant: 0·1 = ya InventoryMerchant 재료, 2 = yc 결과, 3.. = 플레이어
    pub fn villager(merchant: i32) -> Window {
        let mut w = Window::new(0, Kind::Villager);
        w.merchant = Some(merchant);
        w.local = vec![None; 3];
        for k in 0..3 {
            w.slots.push(St::Local(k));
        }
        w.add_player_slots();
        w
    }

    /// xx ContainerHorseInventory: 0 = 안장, 1 = 갑옷(종류 0 만), 상자면 2..16 = 상자 15칸, 그 뒤 플레이어
    pub fn horse(eid: i32, ty: i32, items: Vec<Option<Item>>, chested: bool) -> Window {
        let mut w = Window::new(0, Kind::Horse);
        w.horse = Some(eid);
        w.horse_type = ty;
        w.local = items;
        w.slots.push(St::Local(0));
        w.slots.push(St::Local(1));
        if chested {
            for k in 2..17 {
                w.slots.push(St::Local(k));
            }
        }
        w.add_player_slots();
        w
    }
}

#[derive(Default)]
struct PlayerWins {
    inv: Option<Window>,
    open: Option<Window>,
    /// lf.bV currentWindowId
    next: u8,
}

thread_local! {
    static WINS: RefCell<HashMap<i32, PlayerWins>> = RefCell::new(HashMap::new());
}

fn take_win(eid: i32) -> (Window, bool) {
    WINS.with(|w| {
        let mut m = w.borrow_mut();
        let pw = m.entry(eid).or_default();
        match pw.open.take() {
            Some(o) => (o, true),
            None => (pw.inv.take().unwrap_or_else(Window::player), false),
        }
    })
}

/// ---- eng3 ---- 시험: 플레이어 창(2×2)의 결과 칸 다시 셈 → 결과
#[cfg(test)]
pub fn test_player_result(srv: &mut Server, i: usize) -> Option<Item> {
    let eid = srv.players[i].eid;
    let (mut w, open) = take_win(eid);
    update_result(srv, i, &mut w);
    let r = w.result.clone();
    put_win(eid, w, open);
    r
}

fn put_win(eid: i32, w: Window, open: bool) {
    WINS.with(|m| {
        let mut m = m.borrow_mut();
        let pw = m.entry(eid).or_default();
        if open {
            pw.open = Some(w);
        } else {
            pw.inv = Some(w);
        }
    })
}

/// 지금 열린 창 id (없으면 0)
pub fn open_id(srv: &Server, i: usize) -> u8 {
    let eid = srv.players[i].eid;
    WINS.with(|m| m.borrow().get(&eid).and_then(|p| p.open.as_ref().map(|w| w.id)).unwrap_or(0))
}

/// 열린 창이 kind 이면 그 블록 자리 (비컨 C17 처리용)
pub fn open_kind_pos(srv: &Server, i: usize, kind: Kind) -> Option<Pos> {
    let eid = srv.players[i].eid;
    WINS.with(|m| m.borrow().get(&eid).and_then(|p| p.open.as_ref()).filter(|w| w.kind == kind).and_then(|w| w.pos))
}

// ───────── 칸 읽기·쓰기 (yg Slot + og IInventory) ─────────

fn inv_get(srv: &Server, i: usize, k: usize) -> Option<Item> {
    let inv = &srv.players[i].inv;
    match k {
        0..=35 => inv.main[k].clone(),
        36..=39 => inv.armor[k - 36].clone(),
        40 => inv.offhand.clone(),
        _ => None,
    }
}

fn inv_set(srv: &mut Server, i: usize, k: usize, v: Option<Item>) {
    let inv = &mut srv.players[i].inv;
    match k {
        0..=35 => inv.main[k] = v,
        36..=39 => inv.armor[k - 36] = v,
        40 => inv.offhand = v,
        _ => {}
    }
}

pub fn get(srv: &Server, i: usize, w: &Window, s: usize) -> Option<Item> {
    match w.slots[s] {
        St::Inv(k) => inv_get(srv, i, k),
        St::Grid(k) => {
            if w.kind == Kind::Player {
                srv.players[i].inv.craft[k].clone()
            } else {
                w.grid[k].clone()
            }
        }
        St::Result => w.result.clone(),
        St::Tile(p, k) => tiles::get(p, k),
        St::Local(k) => w.local[k].clone(),
        St::Cart(eid, k) => crate::minecart::slot_get(eid, k),
        St::Ent(h, k) => crate::v5::entinv::slot_get(h, k),
        St::Pad => None,
    }
}

/// yg.d(zx) putStack (+ 저장소의 onInventoryChanged: 조합칸 → 결과 다시, 엔더 → 플레이어 NBT, 인챈트·모루 → 다시 계산)
pub fn set(srv: &mut Server, i: usize, w: &mut Window, s: usize, v: Option<Item>) {
    match w.slots[s] {
        St::Inv(k) => inv_set(srv, i, k, v),
        St::Grid(k) => {
            if w.kind == Kind::Player {
                srv.players[i].inv.craft[k] = v;
            } else {
                w.grid[k] = v;
            }
            update_result(srv, i, w);
        }
        St::Result => w.result = v,
        St::Tile(p, k) => tiles::set(p, k, v),
        St::Local(k) => {
            w.local[k] = v;
            local_changed(srv, i, w, k);
        }
        St::Cart(eid, k) => crate::minecart::slot_set(eid, k, v),
        St::Ent(h, k) => crate::v5::entinv::slot_set(h, k, v, w.ent.map(|e| e.1).unwrap_or(-1)),
        St::Pad => {}
    }
}

fn local_changed(srv: &mut Server, i: usize, w: &mut Window, k: usize) {
    match w.kind {
        Kind::Ender => save_ender(srv, i, w),
        Kind::Enchant => enchant::changed(srv, i, w),
        Kind::Anvil => {
            if k < 2 {
                anvil::update(srv, i, w);
            }
        }
        // ---- isflat ----
        Kind::Smithing => {
            if k < 2 {
                flat::smithing_update(w);
            }
        }
        Kind::Stonecutter => {
            if k == 0 {
                flat::cutter_input_changed(w);
            }
        }
        // ---- blk1165 ---- biw.a(aon) slotsChanged → createResult
        Kind::Grindstone => {
            if k < 2 {
                flat::grind_update(w);
            }
        }
        // ---- fin1165 ---- bii.a(aon) slotsChanged
        Kind::Cartography => {
            if k < 2 {
                flat::carto_changed(srv, w);
            }
        }
        // ---- fin1165 ---- bjc.a(aon) slotsChanged (재료 칸 0..2)
        Kind::Loom => {
            if k < 3 {
                flat::loom_changed(w);
            }
        }
        Kind::Villager => {
            if k < 2 {
                crate::trade::update(srv, w);
            }
        }
        Kind::Horse => horse_changed(srv, w),
        _ => {}
    }
}

/// xq/xy.a(og) onCraftMatrixChanged: 결과 칸 = abt.a(xp, adm)
pub fn update_result(srv: &mut Server, i: usize, w: &mut Window) {
    if !matches!(w.kind, Kind::Player | Kind::Workbench) {
        return;
    }
    let (n, grid) = if w.kind == Kind::Player { (2, srv.players[i].inv.craft.to_vec()) } else { (3, w.grid.clone()) };
    let dir = srv.level.dir.clone();
    let maps = move |id: i16| map_scale(&dir, id);
    match craft::find(&craft::Grid { slots: &grid, w: n, h: n }, &maps) {
        // ---- isrv12c ---- afr.a(...): 1.12 은 숨은 조합법(c()) 이거나 doLimitedCrafting 꺼짐 이거나 아는 조합법일 때만 결과
        Some((_, k))
            if srv.props.ver.v19()
                && !crate::v1122::recipe::hidden(k)
                && srv.level.rule_bool("doLimitedCrafting")
                && !srv.players[i].rbook.knows(k) =>
        {
            w.result = None;
            w.recipe = None;
        }
        Some((it, k)) => {
            // ---- eng3 ---- 결과가 `craft` 훅을 받는 v5 아이템이면 모드가 재료를 보고 손상값을 정한다 (없음이면 빈 결과)
            #[cfg(feature = "mods")]
            let it = crate::v5::srvitem::on_craft(srv, i, &grid, n, it);
            #[cfg(not(feature = "mods"))]
            let it = Some(it);
            w.recipe = it.as_ref().map(|_| k);
            w.result = it;
        }
        None => {
            w.result = None;
            w.recipe = None;
        }
    }
}

/// data/map_N.dat 의 scale (atg MapData)
pub fn map_scale(dir: &std::path::Path, id: i16) -> Option<i32> {
    crate::map::scale(dir, id)
}

/// ---- isrv12c ---- 1.12 vq.d(aip) getSlotForItemStack: 0 머리 1 가슴 2 다리 3 발 4 보조손, None 주손
pub fn equip_slot12(it: &Item) -> Option<usize> {
    match it.id {
        86 | 397 => Some(0),
        443 => Some(1),
        442 => Some(4),
        298..=317 => Some(((it.id - 298) % 4) as usize),
        _ => None,
    }
}

/// yg.a(zx) isItemValid
fn valid(w: &Window, s: usize, it: &Item) -> bool {
    match (w.kind, w.slots[s]) {
        (_, St::Result) => false,
        // ---- isrv12c ---- 1.12 agi 갑옷 칸: vq.d(aip) == 그 칸
        (Kind::Player, St::Inv(k @ 36..=39)) if crate::ver::current().v19() => equip_slot12(it) == Some(39 - k),
        (Kind::Player, St::Inv(k @ 36..=39)) => {
            let want = 39 - k; // 0 머리 .. 3 발 (yj.b armorType)
            if (298..=317).contains(&it.id) {
                ((it.id - 298) % 4) as usize == want
            } else {
                (it.id == 86 || it.id == 397) && want == 0
            }
        }
        // xt SlotFurnaceFuel: 연료 또는 빈 양동이, xv 결과는 못 넣음
        (Kind::Furnace, St::Tile(_, 1)) => craft::burn_time(Some(it)) > 0 || it.id == 325,
        (Kind::Furnace, St::Tile(_, 2)) => false,
        // ---- fix12s-core ---- 1.12 afu.c(병: 물약·투척·잔류·유리병)·afu.b(akh.a 재료)·afu.a(블레이즈 가루) — 창 칸은 비었나를 안 봄
        (Kind::Brewing, St::Tile(_, k)) if crate::ver::current().v19() => crate::brewing::valid12(k, it, true),
        (Kind::Brewing, St::Tile(_, k)) => brewing_valid(k, it),
        (Kind::Enchant, St::Local(k)) => enchant::valid(k, it),
        (Kind::Anvil, St::Local(2)) => false,
        (Kind::Smithing, St::Local(2)) => false,
        (Kind::Stonecutter, St::Local(1)) => false,
        // ---- blk1165 ---- biw 재료 칸: 손상될 수 있음 · 마법이 부여된 책 · 마법 부여됨. 결과 칸·독서대는 못 넣음
        (Kind::Grindstone, St::Local(k)) => k < 2 && flat::grind_valid(it),
        (Kind::Loom | Kind::Cartography, St::Local(k)) => flat::input16_valid(w.kind, k, it),
        (Kind::Lectern, _) => false,
        // yc.a(zx) isItemValid = false
        (Kind::Villager, St::Local(2)) => false,
        // akv.b(int, zx): 다이아·철·금·에메랄드만 결제 칸에
        (Kind::Beacon, St::Tile(_, 0)) => matches!(it.id, 264 | 265 | 266 | 388),
        // xx: 0 = 안장만, 1 = 말 갑옷만 (종류 0 만 쓸 수 있는 칸)
        (Kind::Horse, St::Local(0)) => it.id == 329,
        (Kind::Horse, St::Local(1)) => w.horse_type == 0 && matches!(it.id, 417 | 418 | 419),
        // ---- isrv12 ---- awg SlotShulkerBox: 셜커 상자 안엔 셜커 상자 못 넣음
        (Kind::Chest, St::Tile(p, _)) if tiles::kind(p) == Some(TKind::Shulker) => crate::v1122::blocks::shulker_slot_accepts(it),
        // ---- mods v6 컨테이너 ---- 정의 칸 규칙 (v5/inv.rs accepts)
        (_, St::Pad) => false,
        (Kind::V5, St::Tile(p, k)) => v5_inv_at(p).is_some_and(|d| d.rules.get(k).is_some_and(|r| crate::v5::inv::accepts(&r.accept, it.id, it.damage))),
        // ---- rtmgaps ---- 엔티티 상자 정의 칸 규칙 (정의 없는 ent_open 은 예전처럼 아무거나)
        (Kind::EntInv, St::Ent(_, k)) => w.ent_def.as_ref().is_none_or(|d| d.rules.get(k).is_some_and(|r| crate::v5::inv::accepts(&r.accept, it.id, it.damage))),
        _ => true,
    }
}

/// ---- mods v6 컨테이너 ---- 그 자리 v5 컨테이너 정의
fn v5_inv_at(p: Pos) -> Option<crate::v5::inv::InvDef> {
    tiles::kind(p).and_then(|k| k.v5_inv()).and_then(|d| d.inventory.as_deref().cloned())
}

/// yg.b(zx) getItemStackLimit / yg.a() getSlotStackLimit
fn limit(w: &Window, s: usize, it: &Item) -> i32 {
    match (w.kind, w.slots[s]) {
        (Kind::Player, St::Inv(36..=39)) => 1,
        (Kind::Furnace, St::Tile(_, 1)) if it.id == 325 => 1,
        (Kind::Brewing, St::Tile(_, 0..=2)) => 1,
        (Kind::Enchant, St::Local(0)) => 1,
        (Kind::Beacon, St::Tile(_, 0)) => 1,
        (Kind::Horse, St::Local(0 | 1)) => 1,
        // ---- mods v6 컨테이너 ---- 칸 규칙 max (빈 양동이 연료 칸 1)
        (Kind::V5, St::Tile(p, k)) => v5_inv_at(p).map(|d| d.limit(k, it.id, 64)).unwrap_or(64),
        // ---- rtmgaps ---- 엔티티 상자 칸 최대 (원본 EntityFreightCar.getInventoryStackLimit = 1)
        (Kind::EntInv, St::Ent(_, k)) => w.ent_def.as_ref().map(|d| d.limit(k, it.id, 64)).unwrap_or(64),
        _ => 64,
    }
}

/// 양조대 칸 (akx.b(int, zx) / xm 의 칸 종류): 3 = 재료(zw.l potionIngredient), 0..2 = 물약·유리병
fn brewing_valid(k: usize, it: &Item) -> bool {
    if k == 3 {
        crate::potion::ingredient(it).is_some()
    } else {
        it.id == 373 || it.id == 374
    }
}

fn has_sub(id: i16) -> bool {
    craft::info(id).sub
}

/// zx.a(zx) isItemEqual (종류·손상값)
fn item_eq(a: &Item, b: &Item) -> bool {
    a.id == b.id && a.damage == b.damage
}

/// yg.a(int) decrStackSize (+ 결과 칸 개수 세기)
fn decr(srv: &mut Server, i: usize, w: &mut Window, s: usize, n: i32) -> Option<Item> {
    let cur = get(srv, i, w, s)?;
    let counted = matches!(w.slots[s], St::Result) || (w.kind == Kind::Furnace && matches!(w.slots[s], St::Tile(_, 2)));
    if counted {
        w.taken += n.min(cur.count as i32);
    }
    if matches!(w.slots[s], St::Result) || (matches!(w.kind, Kind::Anvil | Kind::Smithing) && w.slots[s] == St::Local(2)) || (w.kind == Kind::Stonecutter && w.slots[s] == St::Local(1)) || flat::result16(w, s) {
        // ye.a(int,int): 결과는 통째로
        set(srv, i, w, s, None);
        return Some(cur);
    }
    if cur.count as i32 <= n {
        set(srv, i, w, s, None);
        Some(cur)
    } else {
        let mut part = cur.clone();
        part.count = n as i8;
        let mut rest = cur;
        rest.count -= n as i8;
        set(srv, i, w, s, Some(rest));
        Some(part)
    }
}

/// yg.a(zx, int) onCrafting(개수) + yg.c(zx) onCrafting
fn on_crafting(srv: &mut Server, i: usize, w: &mut Window, s: usize, it: &Item) {
    if w.kind == Kind::Furnace && matches!(w.slots[s], St::Tile(_, 2)) {
        // xv.c(zx): 굽기 경험치 = 개수 × 표, 소수는 확률
        let n = w.taken;
        w.taken = 0;
        let f = craft::tables().smelting.iter().find(|r| r.out.id == it.id && r.out.damage == it.damage).map(|r| r.xp).unwrap_or(0.0);
        let mut xp = n;
        if f == 0.0 {
            xp = 0;
        } else if f < 1.0 {
            let v = n as f32 * f;
            let mut k = v.floor() as i32;
            if k < v.ceil() as i32 && (srv.randf() as f32) < v - k as f32 {
                k += 1;
            }
            xp = k;
        }
        let p = &srv.players[i];
        let (x, y, z) = (p.x, p.y + 0.5, p.z + 0.5);
        crate::xp::spawn_xp_at(srv, x, y, z, xp);
        crate::achievement::on_smelt(srv, i, it.id);
    } else if matches!(w.slots[s], St::Result) {
        // yf.c(zx): zx.a(adm, wn, int) onCrafting → zw.d onCreated (지도 늘리기는 craft 쪽에서 표시만 — 미확인)
        // yf.a(zx, int) onCrafting: na.ac (stat.craftItem.<아이템>) += 개수
        if let Some(r) = crate::block::item(it.id as i32) {
            srv.add_stat(i, &format!("stat.craftItem.minecraft.{}", r.name), it.count as i32);
        }
        w.taken = 0;
        crate::achievement::on_craft(srv, i, it.id, it.damage);
        // ---- isrv12c ---- ago.c(aip): 쓴 조합법이 숨은 것이 아니면 배운다 (oq.a(List<akt>))
        if srv.props.ver.v19() {
            if let Some(k) = w.recipe.filter(|&k| !crate::v1122::recipe::hidden(k)) {
                crate::v1122::recipe::unlock(srv, i, &[k]);
            }
        }
        // zw.d onCreated — 지도 늘리기(aab.d): 꺼낸 그 아이템의 번호를 바꾼다 (손 커서, 없으면 가방에서 같은 것)
        if let Some(id) = crate::map::on_created(srv, it) {
            let same = |x: &Item| x.id == it.id && x.damage == it.damage && x.tag == it.tag;
            let p = &mut srv.players[i];
            if let Some(c) = p.inv.cursor.as_mut().filter(|c| same(c)) {
                c.damage = id;
            } else if let Some(c) = p.inv.main.iter_mut().flatten().find(|c| same(c)) {
                c.damage = id;
            }
            srv.send_inventory(i);
        }
    }
}

/// yg.a(zx 남은 것, zx 원래) onSlotChange
fn on_slot_change(srv: &mut Server, i: usize, w: &mut Window, s: usize, now: &Item, orig: &Item) {
    if now.id == orig.id {
        let d = orig.count as i32 - now.count as i32;
        if d > 0 {
            if matches!(w.slots[s], St::Result) || (w.kind == Kind::Furnace && matches!(w.slots[s], St::Tile(_, 2))) {
                w.taken += d;
                on_crafting(srv, i, w, s, orig);
            }
        }
    }
}

/// yg.a(wn, zx) onPickupFromSlot
fn on_pickup(srv: &mut Server, i: usize, w: &mut Window, s: usize, it: &Item) {
    match w.slots[s] {
        St::Result => {
            on_crafting(srv, i, w, s, it);
            // yf.a(wn, zx): 남는 것(abt.b) 을 먼저 구하고, 칸마다 하나씩 빼고, 남는 것을 넣거나 가방/바닥으로
            let (n, grid) = if w.kind == Kind::Player { (2, srv.players[i].inv.craft.to_vec()) } else { (3, w.grid.clone()) };
            let dir = srv.level.dir.clone();
            let maps = move |id: i16| map_scale(&dir, id);
            let g = craft::Grid { slots: &grid, w: n, h: n };
            let rem = match craft::find(&g, &maps) {
                Some((_, k)) => craft::remaining(Some(k), &g),
                None => grid.clone(),
            };
            for k in 0..grid.len() {
                let gs = 1 + k; // 조합칸 창 번호
                if grid[k].is_some() {
                    decr(srv, i, w, gs, 1);
                }
                if let Some(r) = rem[k].clone() {
                    if get(srv, i, w, gs).is_none() {
                        set(srv, i, w, gs, Some(r));
                    } else if let Some(left) = srv.players[i].inv.add(r) {
                        crate::entity::drop_from_player(srv, i, left, true);
                    }
                }
            }
        }
        St::Tile(_, 2) if w.kind == Kind::Furnace => on_crafting(srv, i, w, s, it),
        // xm.c.a(wn, zx) SlotBrewingStandPotion: 물약(zy.bz) 이고 손상값 > 0 이면 potion
        St::Tile(_, 0..=2) if w.kind == Kind::Brewing => {
            if it.id == 373 && it.damage > 0 {
                crate::achievement::trigger(srv, i, "potion");
            }
            // ---- isrv12b ---- 1.12 aga.c.a(aed, aip): m.? brewed_potion
            if it.id == 373 {
                crate::v1122::advance::brewed(srv, i);
            }
        }
        St::Local(2) if w.kind == Kind::Anvil => anvil::take(srv, i, w),
        St::Local(2) if w.kind == Kind::Smithing => flat::smithing_take(srv, w),
        St::Local(1) if w.kind == Kind::Stonecutter => flat::cutter_take(srv, w),
        St::Local(2) if w.kind == Kind::Grindstone => flat::grind_take(srv, w),
        St::Local(3) if w.kind == Kind::Loom => flat::loom_take(srv, w),
        St::Local(2) if w.kind == Kind::Cartography => flat::carto_take(srv, i, w, it),
        // yc.a(wn, zx): 재료를 빼고 useRecipe
        St::Local(2) if w.kind == Kind::Villager => crate::trade::take(srv, i, w),
        _ => {}
    }
}

/// xi.a(zx, yg) canMergeSlot (두 번 누르기 모으기): 결과 칸 빼고
fn can_merge(w: &Window, s: usize) -> bool {
    !matches!(w.slots[s], St::Result) && !(matches!(w.kind, Kind::Anvil | Kind::Smithing) && w.slots[s] == St::Local(2)) && !(w.kind == Kind::Stonecutter && w.slots[s] == St::Local(1)) || flat::result16(w, s)
}

/// yg.a(wn) canTakeStack
fn can_take(srv: &Server, i: usize, w: &Window, s: usize) -> bool {
    if w.kind == Kind::Anvil && w.slots[s] == St::Local(2) {
        return anvil::can_take(srv, i, w);
    }
    // ---- fix12s-core ---- 1.12 agi 갑옷 칸 a(aed) canTakeStack: 창작이 아니면 귀속 저주(10) 붙은 갑옷은 못 뺀다 (alm.d(aip) hasBindingCurse)
    if let (Kind::Player, St::Inv(k @ 36..=39)) = (w.kind, w.slots[s]) {
        if crate::ver::current().v19() && !srv.players[i].creative() {
            if let Some(it) = srv.players[i].inv.armor.get(k - 36).and_then(|x| x.as_ref()) {
                if crate::enchant::level(Some(it), crate::enchant::BINDING_CURSE) > 0 {
                    return false;
                }
            }
        }
    }
    // ---- rtmb ---- v5 칸 규칙 `take: false` (견본 칸)
    if let (Kind::V5, St::Tile(p, k)) = (w.kind, w.slots[s]) {
        return v5_inv_at(p).map_or(true, |d| d.rules.get(k).map_or(true, |r| r.take));
    }
    // ---- rtmgaps ---- 엔티티 상자도 같은 칸 규칙
    if let (Kind::EntInv, St::Ent(_, k)) = (w.kind, w.slots[s]) {
        return w.ent_def.as_ref().is_none_or(|d| d.rules.get(k).map_or(true, |r| r.take));
    }
    true
}

/// xi.a(yg, zx, boolean) canAddItemToSlot
fn can_add(have: Option<&Item>, it: Option<&Item>, size_matters: bool) -> bool {
    let mut ok = have.is_none();
    if let (Some(h), Some(it)) = (have, it) {
        if item_eq(it, h) && it.tag == h.tag {
            ok |= h.count as i32 + if size_matters { 0 } else { it.count as i32 } <= it.max_stack();
        }
    }
    ok
}

/// xi.a(zx, int, int, boolean) mergeItemStack
fn merge(srv: &mut Server, i: usize, w: &mut Window, it: &mut Item, start: usize, end: usize, rev: bool) -> bool {
    let order: Vec<usize> = if rev { (start..end).rev().collect() } else { (start..end).collect() };
    merge_order(srv, i, w, it, &order)
}

/// mergeItemStack 을 칸 차례 목록으로 (모드 컨테이너의 띄엄띄엄한 같은 규칙 칸들 — 범위면 merge 와 같다)
fn merge_order(srv: &mut Server, i: usize, w: &mut Window, it: &mut Item, order: &[usize]) -> bool {
    let mut moved = false;
    if it.max_stack() > 1 {
        for &k in order {
            if it.count <= 0 {
                break;
            }
            if let Some(mut h) = get(srv, i, w, k) {
                if h.id == it.id && (!has_sub(it.id) || it.damage == h.damage) && it.tag == h.tag {
                    let total = h.count as i32 + it.count as i32;
                    let max = ent_cap(w, k, it, it.max_stack());
                    if total <= max {
                        it.count = 0;
                        h.count = total as i8;
                        set(srv, i, w, k, Some(h));
                        moved = true;
                    } else if (h.count as i32) < max {
                        it.count -= (max - h.count as i32) as i8;
                        h.count = max as i8;
                        set(srv, i, w, k, Some(h));
                        moved = true;
                    }
                }
            }
        }
    }
    if it.count > 0 {
        for &k in order {
            if get(srv, i, w, k).is_none() {
                // ---- rtmgaps ---- 칸 규칙이 있는 엔티티 상자: 받는 칸만, 칸 최대만큼 넣고 남은 것은 다음 칸으로
                if is_ent_ruled(w, k) {
                    if !valid(w, k, it) {
                        continue;
                    }
                    let cap = ent_cap(w, k, it, it.max_stack());
                    if (it.count as i32) > cap {
                        let mut put = it.clone();
                        put.count = cap as i8;
                        set(srv, i, w, k, Some(put));
                        it.count -= cap as i8;
                        moved = true;
                        continue;
                    }
                }
                set(srv, i, w, k, Some(it.clone()));
                it.count = 0;
                moved = true;
                break;
            }
        }
    }
    moved
}

/// ---- rtmgaps ---- 칸 규칙이 있는 엔티티 상자 칸인가 (정품 mergeItemStack 은 칸 최대를 안 본다 — 원본 RTM 화물차는 그 뒤
/// setInventorySlotContents 가 1 로 잘라 남는 개수가 사라진다. 우리는 칸 최대만큼만 넣고 남은 것은 가방에 둔다)
fn is_ent_ruled(w: &Window, k: usize) -> bool {
    matches!((w.kind, w.slots.get(k)), (Kind::EntInv, Some(St::Ent(..)))) && w.ent_def.as_ref().is_some_and(|d| !d.chest_like())
}

/// 쉬프트 클릭 합치기의 칸 최대: 칸 규칙 엔티티 상자면 규칙 max, 아니면 아이템 최대 그대로
fn ent_cap(w: &Window, k: usize, it: &Item, item_max: i32) -> i32 {
    if is_ent_ruled(w, k) { limit(w, k, it).min(item_max) } else { item_max }
}

/// xi.b(wn, int) transferStackInSlot — 창 종류별 (xy, xq, xo, xu, xr, xw, xm, xs, xk)
fn transfer(srv: &mut Server, i: usize, w: &mut Window, s: usize) -> Option<Item> {
    let mut it = get(srv, i, w, s)?;
    let orig = it.clone();
    let n = w.slots.len();
    // (성공, onSlotChange 부를지, 개수 같으면 null + onPickup 부를지)
    let (ok, slot_change, check) = match w.kind {
        // ---- isrv12c ---- 1.12 agi.b: vq.d 장비 칸(호박·머리 → 머리, 겉날개 → 가슴, 방패 → 보조손 45)
        Kind::Player if crate::ver::current().v19() => {
            let eq = equip_slot12(&it);
            let r = if s == 0 {
                merge(srv, i, w, &mut it, 9, 45, true)
            } else if (1..9).contains(&s) {
                merge(srv, i, w, &mut it, 9, 45, false)
            } else if let Some(t) = eq.filter(|&t| t < 4 && get(srv, i, w, 5 + t).is_none()) {
                merge(srv, i, w, &mut it, 5 + t, 6 + t, false)
            } else if eq == Some(4) && get(srv, i, w, 45).is_none() {
                merge(srv, i, w, &mut it, 45, 46, false)
            } else if (9..36).contains(&s) {
                merge(srv, i, w, &mut it, 36, 45, false)
            } else if (36..45).contains(&s) {
                merge(srv, i, w, &mut it, 9, 36, false)
            } else {
                merge(srv, i, w, &mut it, 9, 45, false)
            };
            (r, s == 0, true)
        }
        Kind::Player => {
            let armor = (298..=317).contains(&it.id).then(|| ((it.id - 298) % 4) as usize);
            let r = if s == 0 {
                merge(srv, i, w, &mut it, 9, 45, true)
            } else if (1..9).contains(&s) {
                merge(srv, i, w, &mut it, 9, 45, false)
            } else if let Some(t) = armor.filter(|&t| get(srv, i, w, 5 + t).is_none()) {
                merge(srv, i, w, &mut it, 5 + t, 6 + t, false)
            } else if (9..36).contains(&s) {
                merge(srv, i, w, &mut it, 36, 45, false)
            } else if (36..45).contains(&s) {
                merge(srv, i, w, &mut it, 9, 36, false)
            } else {
                merge(srv, i, w, &mut it, 9, 45, false)
            };
            (r, s == 0, true)
        }
        Kind::Workbench => {
            let r = if s == 0 {
                merge(srv, i, w, &mut it, 10, 46, true)
            } else if (10..37).contains(&s) {
                merge(srv, i, w, &mut it, 37, 46, false)
            } else if (37..46).contains(&s) {
                merge(srv, i, w, &mut it, 10, 37, false)
            } else {
                merge(srv, i, w, &mut it, 10, 46, false)
            };
            (r, s == 0, true)
        }
        Kind::Chest | Kind::Ender | Kind::Hopper => {
            let c = n - 36;
            let r = if s < c { merge(srv, i, w, &mut it, c, n, true) } else { merge(srv, i, w, &mut it, 0, c, false) };
            (r, false, false)
        }
        // ---- rtmgaps ---- 칸 규칙이 있는 엔티티 상자: 블록 모드 창과 같은 계획 (v5/inv.rs shift_plan — 클라 예측도 같은 정의로 같은 계획)
        Kind::EntInv if w.ent_def.is_some() => {
            let Some(d) = w.ent_def.clone() else { return None };
            let (order, check) = d.shift_plan(s, n - 36, it.id, it.damage);
            let r = merge_order(srv, i, w, &mut it, &order);
            (r, false, check)
        }
        Kind::CartChest | Kind::CartHopper | Kind::EntInv => {
            let c = n - 36;
            let r = if s < c { merge(srv, i, w, &mut it, c, n, true) } else { merge(srv, i, w, &mut it, 0, c, false) };
            (r, false, false)
        }
        // xx.b(wn, int): 말 칸 → 가방, 갑옷 칸 → 1, 안장 칸 → 0, 나머지는 상자 칸
        Kind::Horse => {
            let c = w.local.len();
            let r = if s < c {
                merge(srv, i, w, &mut it, c, n, true)
            } else if valid(w, 1, &it) && get(srv, i, w, 1).is_none() {
                merge(srv, i, w, &mut it, 1, 2, false)
            } else if valid(w, 0, &it) {
                merge(srv, i, w, &mut it, 0, 1, false)
            } else if c <= 2 {
                false
            } else {
                merge(srv, i, w, &mut it, 2, c, false)
            };
            (r, false, false)
        }
        Kind::Dispenser => {
            let r = if s < 9 { merge(srv, i, w, &mut it, 9, 45, true) } else { merge(srv, i, w, &mut it, 0, 9, false) };
            (r, false, true)
        }
        Kind::Furnace => {
            let r = if s == 2 {
                merge(srv, i, w, &mut it, 3, 39, true)
            } else if s != 1 && s != 0 {
                if craft::smelt(&it).is_some() {
                    merge(srv, i, w, &mut it, 0, 1, false)
                } else if craft::burn_time(Some(&it)) > 0 {
                    merge(srv, i, w, &mut it, 1, 2, false)
                } else if (3..30).contains(&s) {
                    merge(srv, i, w, &mut it, 30, 39, false)
                } else {
                    (30..39).contains(&s) && merge(srv, i, w, &mut it, 3, 30, false)
                }
            } else {
                merge(srv, i, w, &mut it, 3, 39, false)
            };
            (r, s == 2, true)
        }
        // ---- fix12s-core ---- 1.12 afu.b: 0..2 병 · 3 재료 · 4 연료 · 5.. 가방 (재료 칸이 비었나는 안 봄, 병은 원래 개수 1 일 때만)
        Kind::Brewing if crate::ver::current().v19() => {
            let r = if s > 4 {
                if valid(w, 3, &it) {
                    merge(srv, i, w, &mut it, 3, 4, false)
                } else if matches!(it.id, 373 | 438 | 441 | 374) && orig.count == 1 {
                    merge(srv, i, w, &mut it, 0, 3, false)
                } else if it.id == crate::brewing::BLAZE_POWDER {
                    merge(srv, i, w, &mut it, 4, 5, false)
                } else if (5..32).contains(&s) {
                    merge(srv, i, w, &mut it, 32, 41, false)
                } else if (32..41).contains(&s) {
                    merge(srv, i, w, &mut it, 5, 32, false)
                } else {
                    merge(srv, i, w, &mut it, 5, 41, false)
                }
            } else {
                merge(srv, i, w, &mut it, 5, 41, true)
            };
            (r, s <= 4, true)
        }
        Kind::Brewing => {
            // xm ContainerBrewingStand: 0..2 물약, 3 재료, 4.. 가방
            let r = if s > 3 {
                if get(srv, i, w, 3).is_none() && valid(w, 3, &it) {
                    merge(srv, i, w, &mut it, 3, 4, false)
                } else if it.id == 373 || it.id == 374 {
                    merge(srv, i, w, &mut it, 0, 3, false)
                } else if (4..31).contains(&s) {
                    merge(srv, i, w, &mut it, 31, 40, false)
                } else if (31..40).contains(&s) {
                    merge(srv, i, w, &mut it, 4, 31, false)
                } else {
                    merge(srv, i, w, &mut it, 4, 40, false)
                }
            } else {
                merge(srv, i, w, &mut it, 4, 40, true)
            };
            (r, s <= 3, true)
        }
        Kind::Beacon => {
            let r = if s == 0 {
                merge(srv, i, w, &mut it, 1, 37, true)
            } else if valid(w, 0, &it) {
                merge(srv, i, w, &mut it, 0, 1, false)
            } else if (1..28).contains(&s) {
                merge(srv, i, w, &mut it, 28, 37, false)
            } else {
                merge(srv, i, w, &mut it, 1, 28, false)
            };
            (r, false, false)
        }
        Kind::Enchant => return enchant::transfer(srv, i, w, s),
        // StonecutterMenu.quickMoveStack: 결과 → 2..38 거꾸로 · 재료 → 2..38 · 절단 조합법 재료 → 0 · 2..29 ↔ 29..38
        Kind::Stonecutter => {
            let r = if s == 1 {
                merge(srv, i, w, &mut it, 2, 38, true)
            } else if s == 0 {
                merge(srv, i, w, &mut it, 2, 38, false)
            } else if flat::cutter_has(&it) {
                merge(srv, i, w, &mut it, 0, 1, false)
            } else if (2..29).contains(&s) {
                merge(srv, i, w, &mut it, 29, 38, false)
            } else {
                (29..38).contains(&s) && merge(srv, i, w, &mut it, 2, 29, false)
            };
            (r, s == 1, true)
        }
        // ---- blk1165 ---- biw.b(bfw, int) quickMoveStack: 결과 → 3..39 거꾸로 · 재료 → 3..39 · 재료 둘 다 차 있으면 가방 ↔ 단축칸, 아니면 → 0..2
        Kind::Grindstone => {
            let full = w.local[0].is_some() && w.local[1].is_some();
            let r = if s == 2 {
                merge(srv, i, w, &mut it, 3, 39, true)
            } else if s != 0 && s != 1 {
                if full {
                    if (3..30).contains(&s) {
                        merge(srv, i, w, &mut it, 30, 39, false)
                    } else {
                        (30..39).contains(&s) && merge(srv, i, w, &mut it, 3, 30, false)
                    }
                } else {
                    merge(srv, i, w, &mut it, 0, 2, false)
                }
            } else {
                merge(srv, i, w, &mut it, 3, 39, false)
            };
            (r, s == 2, true)
        }
        // ---- fin1165 ---- bjc.b(bfw, int) quickMoveStack
        Kind::Loom => {
            let (a, b, rev) = flat::loom_quick_target(s, &it);
            let r = merge(srv, i, w, &mut it, a, b, rev);
            (r, s == 3, true)
        }
        // ---- fin1165 ---- bii.b(bfw, int) quickMoveStack
        Kind::Cartography => {
            let (a, b, rev) = flat::carto_quick_target(s, &it);
            let r = merge(srv, i, w, &mut it, a, b, rev);
            (r, s == 2, true)
        }
        Kind::Lectern => return None,
        Kind::Anvil | Kind::Smithing => {
            let r = if s == 2 {
                merge(srv, i, w, &mut it, 3, 39, true)
            } else if s != 0 && s != 1 {
                (3..39).contains(&s) && merge(srv, i, w, &mut it, 0, 2, false)
            } else {
                merge(srv, i, w, &mut it, 3, 39, false)
            };
            (r, s == 2, true)
        }
        // ---- mods v6 컨테이너 ---- 정품 xo(상자 틀) 또는 xu(화로 틀)를 칸 규칙으로 (v5/inv.rs shift_plan)
        Kind::V5 => {
            let Some(d) = w.pos.and_then(v5_inv_at) else { return None };
            let (order, check) = d.shift_plan(s, n - 36, it.id, it.damage);
            let r = merge_order(srv, i, w, &mut it, &order);
            (r, false, check)
        }
        // yb ContainerMerchant.transferStackInSlot
        Kind::Villager => {
            let r = if s == 2 {
                merge(srv, i, w, &mut it, 3, 39, true)
            } else if s != 0 && s != 1 {
                if (3..30).contains(&s) {
                    merge(srv, i, w, &mut it, 30, 39, false)
                } else if (30..39).contains(&s) {
                    merge(srv, i, w, &mut it, 3, 30, false)
                } else {
                    false
                }
            } else {
                merge(srv, i, w, &mut it, 3, 39, false)
            };
            (r, s == 2, true)
        }
    };
    if !ok {
        return None;
    }
    if slot_change {
        on_slot_change(srv, i, w, s, &it, &orig);
    }
    if it.count <= 0 {
        set(srv, i, w, s, None);
    } else {
        set(srv, i, w, s, Some(it.clone()));
    }
    if check {
        if it.count == orig.count {
            return None;
        }
        on_pickup(srv, i, w, s, &it);
    }
    Some(orig)
}

/// xi.a(int slot, int button, int mode, wn) slotClick. 돌려주는 것 = 클릭 전 그 칸 복사 (클라가 보낸 값과 비교)
pub fn click(srv: &mut Server, i: usize, w: &mut Window, slot: i16, button: u8, mode: u8) -> Option<Item> {
    let creative = srv.players[i].creative();
    let n = w.slots.len();
    let in_range = |s: i16| s >= 0 && (s as usize) < n;
    let mut ret: Option<Item> = None;
    let cursor = |srv: &Server| srv.players[i].inv.cursor.clone();
    if mode == 5 {
        let prev = w.drag_stage;
        w.drag_stage = (button & 3) as i32;
        if (prev != 1 || w.drag_stage != 2) && prev != w.drag_stage {
            reset_drag(w);
        } else if cursor(srv).is_none() {
            reset_drag(w);
        } else if w.drag_stage == 0 {
            w.drag_kind = (button >> 2 & 3) as i32;
            if w.drag_kind == 0 || w.drag_kind == 1 || (w.drag_kind == 2 && creative) {
                w.drag_stage = 1;
                w.drag_slots.clear();
            } else {
                reset_drag(w);
            }
        } else if w.drag_stage == 1 {
            if in_range(slot) {
                let s = slot as usize;
                let c = cursor(srv).unwrap();
                if can_add(get(srv, i, w, s).as_ref(), Some(&c), true) && valid(w, s, &c) && c.count as usize > w.drag_slots.len() && !w.drag_slots.contains(&s) {
                    w.drag_slots.push(s);
                }
            }
        } else if w.drag_stage == 2 {
            if !w.drag_slots.is_empty() {
                let base = cursor(srv).unwrap();
                let mut left = base.count as i32;
                let size = w.drag_slots.len() as i32;
                for s in w.drag_slots.clone() {
                    let here = get(srv, i, w, s);
                    if can_add(here.as_ref(), Some(&base), true) && valid(w, s, &base) && base.count as i32 >= size {
                        let mut c = base.clone();
                        let had = here.map(|h| h.count as i32).unwrap_or(0);
                        // xi.a(Set, int, zx, int) computeStackSize
                        let mut cnt = match w.drag_kind {
                            0 => (base.count as f32 / size as f32).floor() as i32,
                            1 => 1,
                            _ => base.max_stack(),
                        } + had;
                        cnt = cnt.min(base.max_stack()).min(limit(w, s, &c));
                        left -= cnt - had;
                        c.count = cnt as i8;
                        set(srv, i, w, s, Some(c));
                    }
                }
                let mut c = base;
                c.count = left as i8;
                srv.players[i].inv.cursor = if left <= 0 { None } else { Some(c) };
            }
            reset_drag(w);
        } else {
            reset_drag(w);
        }
        return None;
    }
    if w.drag_stage != 0 {
        reset_drag(w);
        return None;
    }
    match mode {
        0 | 1 if button <= 1 => {
            if slot == -999 {
                if let Some(c) = cursor(srv) {
                    if button == 0 {
                        srv.players[i].inv.cursor = None;
                        crate::entity::drop_from_player(srv, i, c, true);
                    } else {
                        let mut one = c.clone();
                        one.count = 1;
                        let mut rest = c;
                        rest.count -= 1;
                        srv.players[i].inv.cursor = if rest.count <= 0 { None } else { Some(rest) };
                        crate::entity::drop_from_player(srv, i, one, true);
                    }
                }
            } else if mode == 1 {
                if !in_range(slot) {
                    return None;
                }
                let s = slot as usize;
                if can_take(srv, i, w, s) {
                    if let Some(moved) = transfer(srv, i, w, s) {
                        let id = moved.id;
                        ret = Some(moved);
                        // xi.a(int,int,boolean,wn) retrySlotClick: 같은 종류가 남아 있으면 되풀이 (결과 칸 일괄 조합)
                        if get(srv, i, w, s).is_some_and(|h| h.id == id) {
                            click(srv, i, w, slot, button, 1);
                        }
                    }
                }
            } else {
                if !in_range(slot) {
                    return None;
                }
                let s = slot as usize;
                let here = get(srv, i, w, s);
                let cur = cursor(srv);
                if let Some(h) = &here {
                    ret = Some(h.clone());
                }
                match (here, cur) {
                    (None, Some(mut c)) => {
                        if valid(w, s, &c) {
                            let mut k = if button == 0 { c.count as i32 } else { 1 };
                            k = k.min(limit(w, s, &c));
                            if c.count as i32 >= k {
                                let mut put = c.clone();
                                put.count = k as i8;
                                c.count -= k as i8;
                                set(srv, i, w, s, Some(put));
                            }
                            srv.players[i].inv.cursor = if c.count <= 0 { None } else { Some(c) };
                        }
                    }
                    (Some(h), None) => {
                        if can_take(srv, i, w, s) {
                            let k = if button == 0 { h.count as i32 } else { (h.count as i32 + 1) / 2 };
                            let taken = decr(srv, i, w, s, k);
                            srv.players[i].inv.cursor = taken;
                            if let Some(c) = srv.players[i].inv.cursor.clone() {
                                on_pickup(srv, i, w, s, &c);
                            }
                        }
                    }
                    (Some(mut h), Some(mut c)) => {
                        if can_take(srv, i, w, s) {
                            if valid(w, s, &c) {
                                if h.id == c.id && h.damage == c.damage && h.tag == c.tag {
                                    let mut k = if button == 0 { c.count as i32 } else { 1 };
                                    k = k.min(limit(w, s, &c) - h.count as i32).min(c.max_stack() - h.count as i32);
                                    c.count -= k as i8;
                                    h.count += k as i8;
                                    srv.players[i].inv.cursor = if c.count <= 0 { None } else { Some(c) };
                                    set(srv, i, w, s, Some(h));
                                } else if c.count as i32 <= limit(w, s, &c) {
                                    set(srv, i, w, s, Some(c));
                                    srv.players[i].inv.cursor = Some(h);
                                }
                            } else if h.id == c.id && c.max_stack() > 1 && (!has_sub(h.id) || h.damage == c.damage) && h.tag == c.tag {
                                let k = h.count as i32;
                                if k > 0 && k + c.count as i32 <= c.max_stack() {
                                    c.count += k as i8;
                                    srv.players[i].inv.cursor = Some(c.clone());
                                    decr(srv, i, w, s, k);
                                    on_pickup(srv, i, w, s, &c);
                                }
                            }
                        }
                    }
                    (None, None) => {}
                }
            }
        }
        2 if button < 9 => {
            if !in_range(slot) {
                return None;
            }
            let s = slot as usize;
            if !can_take(srv, i, w, s) {
                return None;
            }
            let b = button as usize;
            let hb = srv.players[i].inv.main[b].clone();
            let is_inv = matches!(w.slots[s], St::Inv(_));
            let mut ok = hb.is_none() || (is_inv && valid(w, s, hb.as_ref().unwrap()));
            let mut empty = -1i32;
            if !ok {
                // wm.j() getFirstEmptyStack
                empty = srv.players[i].inv.main.iter().position(|x| x.is_none()).map(|p| p as i32).unwrap_or(-1);
                ok |= empty > -1;
            }
            let here = get(srv, i, w, s);
            if let (Some(h), true) = (here.clone(), ok) {
                srv.players[i].inv.main[b] = Some(h.clone());
                let mismatch = hb.as_ref().is_some_and(|hv| !is_inv || !valid(w, s, hv));
                if mismatch {
                    if empty > -1 {
                        if let Some(left) = srv.players[i].inv.add(hb.clone().unwrap()) {
                            crate::entity::drop_from_player(srv, i, left, true);
                        }
                        decr(srv, i, w, s, h.count as i32);
                        set(srv, i, w, s, None);
                        on_pickup(srv, i, w, s, &h);
                    }
                } else {
                    decr(srv, i, w, s, h.count as i32);
                    set(srv, i, w, s, hb);
                    on_pickup(srv, i, w, s, &h);
                }
            } else if here.is_none() {
                if let Some(hv) = hb {
                    if valid(w, s, &hv) {
                        srv.players[i].inv.main[b] = None;
                        set(srv, i, w, s, Some(hv));
                    }
                }
            }
        }
        3 => {
            if creative && cursor(srv).is_none() && in_range(slot) {
                if let Some(h) = get(srv, i, w, slot as usize) {
                    let mut c = h;
                    c.count = c.max_stack() as i8;
                    srv.players[i].inv.cursor = Some(c);
                }
            }
        }
        4 => {
            if cursor(srv).is_none() && in_range(slot) {
                let s = slot as usize;
                if let Some(h) = get(srv, i, w, s) {
                    if can_take(srv, i, w, s) {
                        let k = if button == 0 { 1 } else { h.count as i32 };
                        if let Some(d) = decr(srv, i, w, s, k) {
                            on_pickup(srv, i, w, s, &d);
                            crate::entity::drop_from_player(srv, i, d, true);
                        }
                    }
                }
            }
        }
        6 => {
            if in_range(slot) {
                let s = slot as usize;
                if let Some(mut c) = cursor(srv) {
                    let here = get(srv, i, w, s);
                    if here.is_none() || !can_take(srv, i, w, s) {
                        let (start, step): (i32, i32) = if button == 0 { (0, 1) } else { (n as i32 - 1, -1) };
                        for pass in 0..2 {
                            let mut k = start;
                            while k >= 0 && (k as usize) < n && (c.count as i32) < c.max_stack() {
                                let ku = k as usize;
                                if let Some(h) = get(srv, i, w, ku) {
                                    if can_add(Some(&h), Some(&c), true) && can_take(srv, i, w, ku) && can_merge(w, ku) && (pass != 0 || h.count as i32 != h.max_stack()) {
                                        let m = (c.max_stack() - c.count as i32).min(h.count as i32);
                                        if let Some(got) = decr(srv, i, w, ku, m) {
                                            c.count += m as i8;
                                            on_pickup(srv, i, w, ku, &got);
                                        }
                                    }
                                }
                                k += step;
                            }
                        }
                        srv.players[i].inv.cursor = Some(c);
                    }
                }
            }
        }
        _ => {}
    }
    ret
}

fn reset_drag(w: &mut Window) {
    w.drag_stage = 0;
    w.drag_slots.clear();
}

// ───────── 보내기 ─────────

fn window_items(srv: &Server, i: usize, w: &Window) -> Out {
    let mut o = Out::id(0x30);
    o.u8(w.id).i16(w.slots.len() as i16);
    for s in 0..w.slots.len() {
        o.slot(get(srv, i, w, s).as_ref());
    }
    o
}

/// xi.a(xn) addCraftingToCrafters → lf.a(xi, List) : S30 + 커서 S2F(-1,-1)
fn send_all(srv: &Server, i: usize, w: &mut Window) {
    srv.players[i].conn.send(window_items(srv, i, w));
    let c = srv.players[i].inv.cursor.clone();
    let mut o = Out::id(0x2F);
    o.i8(-1).i16(-1).slot(c.as_ref());
    srv.players[i].conn.send(o);
    w.sent = (0..w.slots.len()).map(|s| get(srv, i, w, s)).collect();
    w.sent_cursor = c;
}

/// xi.b() detectAndSendChanges: 바뀐 칸 S2F, 바뀐 진행값 S31
fn sync(srv: &Server, i: usize, w: &mut Window) {
    if w.sent.len() != w.slots.len() {
        w.sent = vec![None; w.slots.len()];
    }
    for s in 0..w.slots.len() {
        let now = get(srv, i, w, s);
        if now != w.sent[s] {
            let mut o = Out::id(0x2F);
            o.i8(w.id as i8).i16(s as i16).slot(now.as_ref());
            srv.players[i].conn.send(o);
            w.sent[s] = now;
        }
    }
    let props = props(srv, i, w);
    if w.sent_props.len() != props.len() {
        w.sent_props = vec![i32::MIN; props.len()];
    }
    // xu.b(): 2, 0, 1, 3 순서 (다른 창은 0 부터)
    let order: Vec<usize> = if w.kind == Kind::Furnace { vec![2, 0, 1, 3] } else { (0..props.len()).collect() };
    for k in order {
        if props[k] != w.sent_props[k] {
            let mut o = Out::id(0x31);
            o.u8(w.id).i16(k as i16).i16(props[k] as i16);
            srv.players[i].conn.send(o);
            w.sent_props[k] = props[k];
        }
    }
}

fn send_cursor_if_changed(srv: &Server, i: usize, w: &mut Window) {
    let c = srv.players[i].inv.cursor.clone();
    if c != w.sent_cursor {
        let mut o = Out::id(0x2F);
        o.i8(-1).i16(-1).slot(c.as_ref());
        srv.players[i].conn.send(o);
        w.sent_cursor = c;
    }
}

/// og.a_(int) getField (S31 창 진행값)
fn props(srv: &Server, _i: usize, w: &Window) -> Vec<i32> {
    match w.kind {
        Kind::Furnace => {
            let p = w.pos.unwrap();
            tiles::with(|t| t.map.get(&p).map(|x| vec![x.burn, x.burn_total, x.cook, x.cook_total]).unwrap_or_default())
        }
        Kind::Brewing => {
            let p = w.pos.unwrap();
            // ---- fix12s-core ---- 1.12 avk.c(int): 0 BrewTime · 1 Fuel (afu.b 가 둘 다 보냄)
            if crate::ver::current().v19() {
                tiles::with(|t| t.map.get(&p).map(|x| vec![x.brew, x.fuel]).unwrap_or_default())
            } else {
                tiles::with(|t| t.map.get(&p).map(|x| vec![x.brew]).unwrap_or_default())
            }
        }
        Kind::Enchant => enchant::props(w),
        Kind::Anvil => vec![w.anvil.cost],
        // StonecutterMenu.selectedRecipeIndex (DataSlot 0, 처음 -1)
        Kind::Stonecutter => vec![w.recipe.map(|r| r as i32).unwrap_or(-1)],
        // ---- fin1165 ---- bjc.d selectedBannerPatternIndex (DataSlot 0, 처음 0)
        Kind::Loom => vec![w.recipe.map(|r| r as i32).unwrap_or(0)],
        // ---- blk1165 ---- cdb.b (bil) 0 = 쪽
        Kind::Lectern => {
            let p = w.pos.unwrap();
            tiles::with(|t| t.map.get(&p).map(|x| vec![x.page]).unwrap_or_default())
        }
        // ---- mods v6 컨테이너 ---- 모드가 적은 진행값 (정의 props 개수만큼, 안 적은 것은 0)
        Kind::V5 => {
            let p = w.pos.unwrap();
            let n = v5_inv_at(p).map(|d| d.props as usize).unwrap_or(0);
            tiles::with(|t| {
                let mut v = t.map.get(&p).map(|x| x.props.clone()).unwrap_or_default();
                v.resize(n, 0);
                v
            })
        }
        Kind::Beacon => {
            // akv.a_(int): 0 Levels, 1 Primary, 2 Secondary
            let p = w.pos.unwrap();
            tiles::with(|t| t.map.get(&p).map(|x| vec![x.levels, x.primary, x.secondary]).unwrap_or_default())
        }
        _ => {
            let _ = srv;
            vec![]
        }
    }
}

// ───────── 패킷 들어옴 ─────────

/// C0E 창 클릭 (lm.a(ip) processClickWindow)
pub fn on_click(srv: &mut Server, i: usize, window: u8, slot: i16, button: u8, action: i16, mode: u8, claimed: Option<Item>) {
    let eid = srv.players[i].eid;
    // ---- mods v6 서버 ---- INV_CLICK PRE: 막으면 아래 「클라가 낸 결과와 다름」 길과 같이 거절 (S32 false + 창 전체 다시 + C0F 기다림)
    let v6_stop = crate::v5::event::wants(srv, crate::v5::event::kind::INV_CLICK, crate::v5::event::PRE)
        && crate::v5::event::pre(srv, crate::v5::event::Event::pre(crate::v5::event::kind::INV_CLICK, vec![eid as f64, window as f64, slot as f64, button as f64, mode as f64, action as f64])).0;
    if i >= srv.players.len() {
        return;
    }
    let (mut w, open) = take_win(eid);
    if v6_stop && w.id == window && w.can_craft {
        let mut c = Out::id(0x32);
        c.u8(window).i16(action).bool(false);
        srv.players[i].conn.send(c);
        w.can_craft = false;
        w.rejected_action = Some(action);
        send_all(srv, i, &mut w);
        put_win(eid, w, open);
        return;
    }
    if w.id != window || !w.can_craft {
        put_win(eid, w, open);
        return;
    }
    if srv.players[i].spectator() {
        send_all(srv, i, &mut w);
        put_win(eid, w, open);
        return;
    }
    let got = tiles::with_cause(tiles::CAUSE_CLICK, || click(srv, i, &mut w, slot, button, mode));
    let ok = got == claimed;
    // ---- mods v6 컨테이너 ---- 클릭으로 바뀐 칸 → changed 훅 (보내기 전에 — 훅이 바꾼 칸도 같이 간다)
    v5_drain(srv);
    let mut c = Out::id(0x32);
    c.u8(window).i16(action).bool(ok);
    srv.players[i].conn.send(c);
    if ok {
        sync(srv, i, &mut w);
        send_cursor_if_changed(srv, i, &mut w);
    } else {
        w.can_craft = false;
        w.rejected_action = Some(action);
        send_all(srv, i, &mut w);
    }
    put_win(eid, w, open);
}

/// C0F 거래 확인 (lm.a(il)): 거절했던 번호에 대한 확인이면 다시 클릭 받음
pub fn on_confirm(srv: &mut Server, i: usize, window: u8, action: i16, accepted: bool) {
    let eid = srv.players[i].eid;
    let (mut w, open) = take_win(eid);
    if w.id == window && !w.can_craft && accepted && w.rejected_action == Some(action) {
        w.can_craft = true;
        w.rejected_action = None;
    }
    put_win(eid, w, open);
}

/// C0D 창 닫기 (lm.a(im)): openContainer.onContainerClosed, 창 0 으로
pub fn on_close(srv: &mut Server, i: usize, _window: u8) {
    let eid = srv.players[i].eid;
    let (w, open) = take_win(eid);
    if open {
        closed(srv, i, w);
        // 플레이어 창 (wn.bj) 으로 — 창 0 도 저장해 둔 그대로
    } else {
        let mut w = w;
        closed_player(srv, i, &mut w);
        put_win(eid, w, false);
    }
    // ---- sbwengine ---- 모드 엔티티 상자 close 사건
    #[cfg(feature = "mods")]
    crate::v5::entinv::drain(srv);
}

/// xi.b(wn) onContainerClosed: 커서는 던지고 (wn.a(zx,boolean)) 창 종류별 정리
fn closed(srv: &mut Server, i: usize, mut w: Window) {
    if let Some(c) = srv.players[i].inv.cursor.take() {
        crate::entity::drop_from_player(srv, i, c, true);
    }
    match w.kind {
        Kind::Workbench => {
            for k in 0..9 {
                if let Some(it) = w.grid[k].take() {
                    crate::entity::drop_from_player(srv, i, it, true);
                }
            }
        }
        Kind::Chest => {
            for p in w.chests.clone() {
                chest_viewers(srv, p, -1);
            }
        }
        Kind::Ender => save_ender(srv, i, &w),
        // ---- mods v6 컨테이너 ---- closeInventory: 보는 사람 수 −1, close 훅
        Kind::V5 => {
            if let Some(p) = w.pos {
                tiles::with(|t| {
                    if let Some(x) = t.map.get_mut(&p) {
                        x.viewers = (x.viewers - 1).max(0);
                    }
                });
                let eid = srv.players[i].eid;
                v5_event(srv, p, crate::v5::inv::ev::CLOSE, eid, w.id as i32);
            }
        }
        // ---- sbwengine ---- 모드 엔티티 상자: close 사건 (a = 플레이어 eid)
        Kind::EntInv => {
            if let Some((h, bound)) = w.ent {
                if let Some((m, key)) = crate::v5::entinv::of_handle(h) {
                    let eid = srv.players[i].eid;
                    crate::v5::entinv::push(&m, crate::v5::inv::ev::CLOSE, key, bound, eid, w.id as i32);
                }
            }
        }
        // StonecutterMenu.removed: 결과는 버리고 재료는 돌려줌 (clearContainer)
        Kind::Stonecutter => {
            if let Some(it) = w.local[0].take() {
                if let Some(left) = srv.players[i].inv.add(it) {
                    crate::entity::drop_from_player(srv, i, left, false);
                }
            }
        }
        // ---- blk1165 ---- bic.a(bfw, brx, aon) clearContainer: 살아 있으면 가방으로 (placeItemBackInInventory), 넘치면 떨굼
        Kind::Grindstone | Kind::Loom | Kind::Cartography => {
            let n = if w.kind == Kind::Grindstone { 2 } else { w.local.len() - 1 };
            for k in 0..n {
                if let Some(it) = w.local[k].take() {
                    if let Some(left) = srv.players[i].inv.add(it) {
                        crate::entity::drop_from_player(srv, i, left, false);
                    }
                }
            }
            srv.send_inventory(i);
        }
        Kind::Enchant | Kind::Anvil | Kind::Smithing => {
            for k in 0..2 {
                if let Some(it) = w.local[k].take() {
                    crate::entity::drop_from_player(srv, i, it, true);
                }
            }
        }
        // yb.b(wn): 재료 두 칸을 바닥에 떨군다 (결과 칸은 그대로)
        Kind::Villager => {
            for k in 0..2 {
                if let Some(it) = w.local[k].take() {
                    crate::entity::drop_from_player(srv, i, it, false);
                }
            }
            w.local[2] = None;
        }
        _ => {}
    }
    // 창 0 (플레이어 창) 을 다시 맞춰 둔다
    let eid = srv.players[i].eid;
    WINS.with(|m| {
        if let Some(pw) = m.borrow_mut().get_mut(&eid) {
            if let Some(inv) = &mut pw.inv {
                inv.sent.clear();
            }
        }
    });
}

/// xy.b(wn): 커서와 2×2 조합칸은 던지고 결과 비움
fn closed_player(srv: &mut Server, i: usize, w: &mut Window) {
    if let Some(c) = srv.players[i].inv.cursor.take() {
        crate::entity::drop_from_player(srv, i, c, true);
    }
    for k in 0..4 {
        if let Some(it) = srv.players[i].inv.craft[k].take() {
            crate::entity::drop_from_player(srv, i, it, true);
        }
    }
    w.result = None;
    w.recipe = None;
}

/// lf.n() closeScreen: S2E + onContainerClosed (서버가 닫음 — 거리, 블록 사라짐, 죽음)
pub fn close_screen(srv: &mut Server, i: usize) {
    let eid = srv.players[i].eid;
    let w = WINS.with(|m| m.borrow_mut().get_mut(&eid).and_then(|p| p.open.take()));
    if let Some(w) = w {
        let mut o = Out::id(0x2E);
        o.u8(w.id);
        srv.players[i].conn.send(o);
        closed(srv, i, w);
    }
}

/// 나갈 때 (wn.J setDead → inventoryContainer / openContainer.onContainerClosed)
pub fn on_leave(srv: &mut Server, i: usize) {
    let eid = srv.players[i].eid;
    let pw = WINS.with(|m| m.borrow_mut().remove(&eid));
    if let Some(pw) = pw {
        if let Some(w) = pw.open {
            closed(srv, i, w);
        }
        if let Some(mut w) = pw.inv {
            closed_player(srv, i, &mut w);
        }
    }
}

/// 크리에이티브 C10 뒤: 2×2 조합칸이 바뀌었을 수 있으니 결과 다시
pub fn after_creative(srv: &mut Server, i: usize) {
    let eid = srv.players[i].eid;
    let (mut w, open) = take_win(eid);
    if !open {
        update_result(srv, i, &mut w);
    }
    put_win(eid, w, open);
}

// ───────── 열기 ─────────

pub(crate) fn title_json(name: Option<&str>, key: &str) -> String {
    match name {
        Some(n) if !n.is_empty() => crate::proto::chat_json(n),
        _ => serde_json::json!({ "translate": key }).to_string(),
    }
}

/// lf.a(og)/lf.a(ol): 열린 창이 있으면 닫고, 새 id, S2D, 칸 전부 + 진행값
fn open(srv: &mut Server, i: usize, mut w: Window, gui: &str, title: String, slot_count: u8) -> u8 {
    close_screen(srv, i);
    let eid = srv.players[i].eid;
    let id = WINS.with(|m| {
        let mut m = m.borrow_mut();
        let pw = m.entry(eid).or_default();
        pw.next = pw.next % 100 + 1;
        pw.next
    });
    w.id = id;
    let mut o = Out::id(0x2D);
    o.u8(id).string(gui).string(&title).u8(slot_count);
    // gc: gui 가 "EntityHorse" 면 창 종류 뒤에 말 eid 를 하나 더 쓴다
    if gui == "EntityHorse" {
        o.i32(w.horse.unwrap_or(-1));
    }
    srv.players[i].conn.send(o);
    send_all(srv, i, &mut w);
    sync(srv, i, &mut w);
    put_win(eid, w, true);
    id
}

/// lf.a(acy): 주민 거래 창 (gui "minecraft:villager", 칸 수 3)
pub fn open_villager(srv: &mut Server, i: usize, merchant: i32, key: &str) -> u8 {
    let w = Window::villager(merchant);
    open(srv, i, w, "minecraft:villager", title_json(None, key), 3)
}

/// lf.a(tp, og): 말 인벤토리 창 — tp.g(wn) 이 부른다. gui "EntityHorse", 칸 수 = 말 인벤토리(2 또는 17)
pub fn open_horse(srv: &mut Server, i: usize, eid: i32) -> bool {
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == eid && m.kind == crate::mob::Kind::Horse) else { return false };
    let (items, chested, ty, name) = {
        let m = &srv.mobs.list[mi];
        let crate::mob::Extra::Animal(a) = &m.x else { return false };
        // tp.g: 길든 말만 (this.co())
        if !a.tamed {
            return false;
        }
        (a.items.clone(), a.chest, a.horse_type, m.custom_name.clone())
    };
    let n = if chested { 17 } else { 2 };
    let w = Window::horse(eid, ty, items, chested);
    // tp.e_(): 이름표가 있으면 그 이름, 없으면 종류별 번역 키
    let key = match ty {
        1 => "entity.donkey.name",
        2 => "entity.mule.name",
        3 => "entity.zombiehorse.name",
        4 => "entity.skeletonhorse.name",
        _ => "entity.horse.name",
    };
    open(srv, i, w, "EntityHorse", title_json(Some(&name), key), n);
    true
}

/// xx 칸이 바뀌면 말 인벤토리로 되쓴다 (tp.a(oq) → tp.db(): 안장 깃발 4·갑옷 메타 22)
fn horse_changed(srv: &mut Server, w: &Window) {
    let Some(eid) = w.horse else { return };
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == eid && m.kind == crate::mob::Kind::Horse) else { return };
    let items = w.local.clone();
    let m = &mut srv.mobs.list[mi];
    if let crate::mob::Extra::Animal(a) = &mut m.x {
        a.saddle = items.first().and_then(|x| x.as_ref()).is_some();
        a.armor = match items.get(1).and_then(|x| x.as_ref()).map(|it| it.id) {
            Some(417) => 1,
            Some(418) => 2,
            Some(419) => 3,
            _ => 0,
        };
        a.items = items;
    }
    m.meta_dirty = true;
}

/// yb.d(int): C17 MC|TrSel 이 고른 거래 번호
pub fn select_trade(srv: &mut Server, i: usize, idx: i32) {
    let eid = srv.players[i].eid;
    let (mut w, open) = take_win(eid);
    if open && w.kind == Kind::Villager {
        w.trade_sel = idx;
        crate::trade::update(srv, &mut w);
        sync(srv, i, &mut w);
    }
    put_win(eid, w, open);
}

/// 이 주민과 거래 중인 창이 있는가 (wi.E 의 customer != null 자리)
/// wi.v_() getCustomer: 이 주민과 거래 창을 연 플레이어 eid
pub fn customer_of(merchant: i32) -> Option<i32> {
    WINS.with(|m| m.borrow().iter().find(|(_, p)| p.open.as_ref().is_some_and(|w| w.kind == Kind::Villager && w.merchant == Some(merchant))).map(|(k, _)| *k))
}

pub fn trading_with(merchant: i32) -> bool {
    WINS.with(|m| m.borrow().values().any(|p| p.open.as_ref().is_some_and(|w| w.kind == Kind::Villager && w.merchant == Some(merchant))))
}

/// 블록을 눌러 창 열기 (tick.rs activate 에서). 처리했으면 true (놓기 막음)
pub fn open_block(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> bool {
    let id = srv.world.get(x, y, z) >> 4;
    let p = (x, y, z);
    match id {
        58 => {
            // afy.a: 작업대
            let mut w = Window::new(0, Kind::Workbench);
            w.grid = vec![None; 9];
            w.pos = Some(p);
            w.slots.push(St::Result);
            for k in 0..9 {
                w.slots.push(St::Grid(k));
            }
            w.add_player_slots();
            open(srv, i, w, "minecraft:crafting_table", title_json(None, "tile.workbench.name"), 0);
            true
        }
        54 | 146 => {
            open_chest(srv, i, p);
            true
        }
        // ---- isrv12 ---- atr.a onBlockActivated: 관전이면 안 엶, 닫힌 상자는 여는 쪽(FACING) 한 칸이 막혔으면 안 엶
        // (정품은 뚜껑 상자 awb.a(awt) 를 0.5 늘려 collidesWithAnyBlock — 여기선 그 칸이 움직임을 막는 블록인지로 근사, 미확인)
        b12::SHULKER_FIRST..=b12::SHULKER_LAST if crate::v1122::item::on() => {
            if srv.players[i].spectator() {
                return true;
            }
            let (dx, dy, dz) = crate::place::face_offset((srv.world.get(x, y, z) & 7) as u8);
            let viewers = tiles::with(|t| t.map.get(&p).map(|x| x.viewers).unwrap_or(0));
            if viewers == 0 && crate::block::row(srv.world.get(x + dx, y + dy, z + dz) >> 4).blocks_move {
                return true;
            }
            if tiles::ensure(srv, p).is_none() {
                return true;
            }
            let name = tiles::with(|t| t.map.get(&p).and_then(|x| x.name.clone()));
            let mut w = Window::new(0, Kind::Chest);
            w.pos = Some(p);
            for k in 0..27 {
                w.slots.push(St::Tile(p, k));
            }
            w.add_player_slots();
            w.chests = vec![p];
            open(srv, i, w, "minecraft:shulker_box", title_json(name.as_deref(), "container.shulkerBox"), 27);
            chest_viewers(srv, p, 1);
            true
        }
        130 => {
            // agv BlockEnderChest: 위가 막혔으면 안 열림
            if crate::block::row(srv.world.get(x, y + 1, z) >> 4).opaque_cube {
                return true;
            }
            let mut w = Window::new(0, Kind::Ender);
            w.pos = Some(p);
            w.local = load_ender(srv, i);
            for k in 0..27 {
                w.slots.push(St::Local(k));
            }
            w.add_player_slots();
            open(srv, i, w, "minecraft:container", title_json(None, "container.enderchest"), 27);
            true
        }
        61 | 62 | 23 | 158 | 154 | 117 => {
            let Some(kind) = tiles::ensure(srv, p) else { return true };
            let (name, key) = tiles::with(|t| t.map.get(&p).map(|x| (x.name.clone(), x.title_key())).unwrap());
            let (wk, gui) = match kind {
                TKind::Furnace => (Kind::Furnace, "minecraft:furnace"),
                TKind::Dispenser => (Kind::Dispenser, "minecraft:dispenser"),
                TKind::Dropper => (Kind::Dispenser, "minecraft:dropper"),
                TKind::Hopper => (Kind::Hopper, "minecraft:hopper"),
                TKind::Brewing => (Kind::Brewing, "minecraft:brewing_stand"),
                TKind::Beacon => (Kind::Beacon, "minecraft:beacon"),
                TKind::Chest | TKind::Shulker | TKind::V5(_) | TKind::Barrel | TKind::Lectern | TKind::Campfire => unreachable!(),
            };
            let mut w = Window::new(0, wk);
            w.pos = Some(p);
            let n = kind.size();
            for k in 0..n {
                w.slots.push(St::Tile(p, k));
            }
            w.add_player_slots();
            open(srv, i, w, gui, title_json(name.as_deref(), key), n as u8);
            true
        }
        116 => {
            enchant::open(srv, i, p);
            true
        }
        138 => {
            // aff BlockBeacon: 결제 칸 하나 + 플레이어 가방
            let Some(_) = tiles::ensure(srv, p) else { return true };
            let mut w = Window::new(0, Kind::Beacon);
            w.pos = Some(p);
            w.slots.push(St::Tile(p, 0));
            w.add_player_slots();
            open(srv, i, w, "minecraft:beacon", title_json(None, "container.beacon"), 1);
            true
        }
        145 => {
            anvil::open(srv, i, p);
            true
        }
        _ => false,
    }
}

// ───────── ---- mods v6 컨테이너 ---- ─────────

/// v5 컨테이너 훅 하나 (정의 hooks 에 그 사건이 있을 때만, 실행기가 없으면 아무것도 안 함)
/// ---- rtmb 버튼 ---- C11 이 열린 모드 창(Kind::V5) 것이면 그 블록의 `button` 훅 (정의에 있는 단추 id 만). true = 모드 창 것이라 처리함
pub fn v5_button(srv: &mut Server, i: usize, window: u8, id: i8) -> bool {
    let eid = srv.players[i].eid;
    let (w, open) = take_win(eid);
    let hit = open && w.id == window && w.kind == Kind::V5;
    let pos = w.pos;
    put_win(eid, w, open);
    let Some(p) = pos.filter(|_| hit) else { return false };
    if id >= 0 && v5_inv_at(p).is_some_and(|d| d.gui.buttons.iter().any(|b| b.id as i8 == id)) {
        v5_event(srv, p, crate::v5::inv::ev::BUTTON, eid, id as i32);
    }
    true
}

pub fn v5_event(srv: &mut Server, p: Pos, ev: i32, a: i32, b: i32) {
    #[cfg(feature = "mods")]
    crate::v5::container::fire(srv, p, ev, a, b);
    #[cfg(not(feature = "mods"))]
    let _ = (srv, p, ev, a, b);
}

/// 쌓인 칸 바뀜을 changed 훅으로
pub fn v5_drain(srv: &mut Server) {
    #[cfg(feature = "mods")]
    crate::v5::container::drain(srv);
    #[cfg(feature = "mods")]
    crate::v5::entinv::drain(srv);
    #[cfg(not(feature = "mods"))]
    {
        let _ = srv;
        tiles::take_v5_changed();
    }
}

/// 이 블록이 v5 컨테이너인가 (tick.rs 놓기 갈래)
pub fn is_v5_container(id: u16) -> bool {
    // ---- isflat ---- 1.16.5 확장 블록(용광로·훈연기)은 v5 가 아니다
    id >= crate::v5::block::BLOCK_FIRST && matches!(TKind::of_block(id), Some(TKind::V5(_)))
}

/// v5 컨테이너 창 열기 (정품 lf.a(og) displayGUIChest + xo/xu 생성자의 openInventory).
/// 바닐라 클라도 그릴 수 있게 S2D `minecraft:chest`, 칸 수 = 9 의 배수 (남는 칸은 잠긴 빈칸).
/// 우리 클라에는 바로 앞에 S3F `gesshoku:win` = 창 번호 u8 ‖ x·y·z i32be ‖ 블록 이름(u16be+utf8) — 모드 정의의 창 모양으로 그린다.
pub fn open_v5(srv: &mut Server, i: usize, p: Pos) -> bool {
    let Some(TKind::V5(num)) = tiles::ensure(srv, p) else { return false };
    let Some(def) = TKind::V5(num).v5_inv() else { return false };
    let inv = def.inventory.as_deref().unwrap();
    let real = inv.slots as usize;
    let c = inv.window_slots();
    let mut w = Window::new(0, Kind::V5);
    w.pos = Some(p);
    for k in 0..c {
        w.slots.push(if k < real { St::Tile(p, k) } else { St::Pad });
    }
    w.add_player_slots();
    let name = tiles::with(|t| t.map.get(&p).and_then(|x| x.name.clone()));
    let title = match name.filter(|n| !n.is_empty()) {
        Some(n) => crate::proto::chat_json(&n),
        None if !inv.title.is_empty() => crate::proto::chat_json(&inv.title),
        None => crate::proto::chat_json(&def.name),
    };
    // 창 번호는 open 이 정한다 — 다음 번호를 미리 계산해 gesshoku:win 을 S2D 바로 앞에 보낸다 (close_screen 은 번호를 안 바꿈)
    let eid = srv.players[i].eid;
    let next = WINS.with(|m| m.borrow().get(&eid).map(|pw| pw.next % 100 + 1).unwrap_or(1));
    if srv.players[i].v5.st == crate::v5::srv::St::Ready {
        let mut d = vec![next];
        for v in [p.0, p.1, p.2] {
            d.extend(v.to_be_bytes());
        }
        d.extend((def.name.len() as u16).to_be_bytes());
        d.extend(def.name.as_bytes());
        let mut o = Out::id(0x3F);
        o.string(CH_WIN).bytes(&d);
        srv.players[i].conn.send(o);
    }
    let id = open(srv, i, w, "minecraft:chest", title, c as u8);
    debug_assert_eq!(id, next);
    tiles::with(|t| {
        if let Some(x) = t.map.get_mut(&p) {
            x.viewers = x.viewers.max(0) + 1;
        }
    });
    v5_event(srv, p, crate::v5::inv::ev::OPEN, eid, id as i32);
    true
}

/// 우리 클라에 v5 컨테이너 창을 알리는 채널
pub const CH_WIN: &str = "gesshoku:win";
/// ---- sbwengine ---- 모드 정의 엔티티 상자 창 (open_ent)
pub const CH_EWIN: &str = "gesshoku:ewin";

/// v5 컨테이너가 사라질 때 (블록이 바뀐 뒤 — v5/logic.rs block_changed): 정의 drop_on_break 면 내용물 떨굼 (정품 BlockFurnace.breakBlock)
pub fn v5_removed(srv: &mut Server, p: Pos, old_num: u16) {
    let t = tiles::with(|t| t.map.remove(&p));
    let items: Vec<Item> = match t {
        Some(t) => t.items.into_iter().flatten().collect(),
        None => {
            // 아직 안 읽은 타일: 청크 줄 Items 에서
            let te = srv.world.chunks.get(&(p.0 >> 4, p.2 >> 4)).and_then(|c| {
                c.extra.list("TileEntities").iter().filter_map(|t| t.compound()).find(|c| c.str("id") == crate::v5::logic::TE_ID && c.int("x") == p.0 as i64 && c.int("y") == p.1 as i64 && c.int("z") == p.2 as i64).cloned()
            });
            te.map(|c| c.list("Items").iter().filter_map(|e| e.compound().and_then(Item::from_nbt)).collect()).unwrap_or_default()
        }
    };
    let drop = crate::v5::block::def(old_num).and_then(|d| d.inventory.as_ref().map(|i| i.drop_on_break)).unwrap_or(false);
    if drop {
        for it in items {
            tiles::drop_stack(srv, p, it);
        }
    }
    // 이 창을 연 사람은 다음 틱 still_valid 가 닫는다
}

/// afs.f(adm, cj) getLockableContainer: 위가 막혔으면 None, 옆 같은 상자와 합치기 (북·서 쪽이 앞)
pub fn chest_parts(srv: &Server, p: Pos) -> Option<Vec<Pos>> {
    let id = srv.world.get(p.0, p.1, p.2) >> 4;
    let blocked = |srv: &Server, q: Pos| crate::block::row(srv.world.get(q.0, q.1 + 1, q.2) >> 4).opaque_cube;
    if blocked(srv, p) || tiles::ensure(srv, p).is_none() {
        return None;
    }
    let mut parts = vec![p];
    // cq.c.a 순서: 북 동 남 서
    for (dx, dz, first) in [(0, -1, true), (1, 0, false), (0, 1, false), (-1, 0, true)] {
        let q = (p.0 + dx, p.1, p.2 + dz);
        if srv.world.get(q.0, q.1, q.2) >> 4 == id {
            if blocked(srv, q) {
                return None;
            }
            if tiles::ensure(srv, q).is_some() {
                if first {
                    parts.insert(0, q);
                } else {
                    parts.push(q);
                }
            }
        }
    }
    Some(parts)
}

fn open_chest(srv: &mut Server, i: usize, p: Pos) {
    let Some(parts) = chest_parts(srv, p) else { return };
    // ---- isdpack ---- 1.13+ LootTable 상자 채우기 (데이터팩 노획표)
    let luck = crate::v1122::fish12::player_luck(srv, i);
    for q in &parts {
        crate::datapack::loot::unpack_tile(*q);
        crate::v1122::loot12::unpack_tile(*q, luck); // ---- fix12s-struct ---- 1.12 노획표 상자
    }
    let names: Vec<Option<String>> = parts.iter().map(|q| tiles::with(|t| t.map.get(q).and_then(|x| x.name.clone()))).collect();
    let name = names.iter().flatten().find(|n| !n.is_empty()).cloned();
    let key = if parts.len() > 1 { "container.chestDouble" } else { "container.chest" };
    let mut w = Window::new(0, Kind::Chest);
    w.pos = Some(p);
    for q in &parts {
        for k in 0..27 {
            w.slots.push(St::Tile(*q, k));
        }
    }
    w.add_player_slots();
    w.chests = parts.clone();
    let n = (27 * parts.len()) as u8;
    open(srv, i, w, "minecraft:chest", title_json(name.as_deref(), key), n);
    for q in parts {
        chest_viewers(srv, q, 1);
    }
}

/// 상자·호퍼 수레 창 (xo ContainerChest / xw ContainerHopper). 칸은 minecart.rs 저장소
pub fn open_cart(srv: &mut Server, i: usize, eid: i32, kind: Kind, slots: usize) {
    let mut w = Window::new(0, kind);
    w.cart = Some(eid);
    for k in 0..slots {
        w.slots.push(St::Cart(eid, k));
    }
    w.add_player_slots();
    let gui = match kind {
        Kind::CartHopper => "minecraft:hopper",
        _ => "minecraft:chest",
    };
    let name = crate::minecart::custom_name(eid);
    open(srv, i, w, gui, title_json(name.as_deref(), "container.minecart"), slots as u8);
}

/// ---- sbwengine ---- 모드 엔티티 상자 창 (v5/entinv.rs): 정품 상자 창 `minecraft:chest`, 칸 수 9 의 배수 (남는 칸은 잠긴 빈칸).
/// 정품 1.12 lf.a(og) displayGUIChest 와 같은 길 (원본 SBW 는 NetworkHooks.openScreen + generic_9xN). 창 번호
/// `def` = (모드 id, 정의 JSON) 이면 우리 클라에 S2D 바로 앞 S3F `gesshoku:ewin` = 창 번호 u8 ‖ 모드 id(u16be+utf8) ‖ 정의(u16be+utf8)
/// (open_v5 의 gesshoku:win 과 같은 방법 — 우리 클라는 그 정의 화면으로, 바닐라 클라는 정품 상자 창으로 본다)
pub fn open_ent(srv: &mut Server, i: usize, h: u32, bound: i32, n: usize, title: &str, def: Option<(&str, &str)>) -> u8 {
    open_ent_def(srv, i, h, bound, n, title, def, None)
}

/// ---- rtmgaps ---- [`open_ent`] + 정의의 칸 규칙 (`ent_open_def` 가 읽은 InvDef)
#[allow(clippy::too_many_arguments)]
pub fn open_ent_def(srv: &mut Server, i: usize, h: u32, bound: i32, n: usize, title: &str, def: Option<(&str, &str)>, rules: Option<crate::v5::inv::InvDef>) -> u8 {
    let c = n.div_ceil(9) * 9;
    if let Some((m, json)) = def {
        let eid = srv.players[i].eid;
        let next = WINS.with(|w| w.borrow().get(&eid).map(|pw| pw.next % 100 + 1).unwrap_or(1));
        if srv.players[i].v5.st == crate::v5::srv::St::Ready {
            let mut d = vec![next];
            for s in [m, json] {
                d.extend((s.len() as u16).to_be_bytes());
                d.extend(s.as_bytes());
            }
            let mut o = Out::id(0x3F);
            o.string(CH_EWIN).bytes(&d);
            srv.players[i].conn.send(o);
        }
    }
    let mut w = Window::new(0, Kind::EntInv);
    w.ent = Some((h, bound));
    // ---- rtmgaps2 ---- 쉬프트 범위만 있는 정의도 (칸 규칙 없이) 정의 계획으로
    w.ent_def = rules.filter(|d| !d.plain_ent()).map(std::sync::Arc::new);
    for k in 0..c {
        w.slots.push(if k < n { St::Ent(h, k) } else { St::Pad });
    }
    w.add_player_slots();
    let t = if title.is_empty() { title_json(None, "container.chest") } else { crate::proto::chat_json(title) };
    let id = open(srv, i, w, "minecraft:chest", t, c as u8);
    if let Some((m, key)) = crate::v5::entinv::of_handle(h) {
        let eid = srv.players[i].eid;
        crate::v5::entinv::push(&m, crate::v5::inv::ev::OPEN, key, bound, eid, id as i32);
    }
    id
}

/// 이 모드 엔티티 상자 창을 연 플레이어 순번들
pub fn ent_viewers(srv: &Server, h: u32) -> Vec<usize> {
    (0..srv.players.len())
        .filter(|&i| {
            let peid = srv.players[i].eid;
            WINS.with(|m| m.borrow().get(&peid).and_then(|p| p.open.as_ref()).is_some_and(|w| w.ent.is_some_and(|e| e.0 == h)))
        })
        .collect()
}

/// 이 모드 엔티티 상자 창을 연 사람 모두 닫기 (S2E). 닫은 수
pub fn close_ent(srv: &mut Server, h: u32) -> i32 {
    let v = ent_viewers(srv, h);
    for &i in &v {
        close_screen(srv, i);
    }
    v.len() as i32
}

/// ---- sbwengine 6 ---- 이 사람이 이 모드 엔티티 상자 창을 열었으면 그 사람만 닫기 (S2E). 1 닫음 · 0 안 열었음.
/// 원본 AbstractVehicleContainerMenu.stillValid(살아 있음 && canReach(3.0)) 가 사람마다 틱에서 false 면 그 사람만 closeContainer 하는 것과 같은 범위
pub fn close_ent_for(srv: &mut Server, h: u32, i: usize) -> i32 {
    if ent_viewers(srv, h).contains(&i) {
        close_screen(srv, i);
        1
    } else {
        0
    }
}

/// 수레가 사라졌을 때 그 수레 창을 연 사람을 닫는다
pub fn close_cart(srv: &mut Server, eid: i32) {
    for i in 0..srv.players.len() {
        let peid = srv.players[i].eid;
        let open = WINS.with(|m| m.borrow().get(&peid).and_then(|p| p.open.as_ref()).is_some_and(|w| w.cart == Some(eid)));
        if open {
            close_screen(srv, i);
        }
    }
}

/// aky.b/c(wn) openInventory/closeInventory: 쓰는 사람 수 → S24 블록 동작 1 (뚜껑), 처음 열 때·다 닫을 때 소리
fn chest_viewers(srv: &mut Server, p: Pos, d: i32) {
    let id = srv.world.get(p.0, p.1, p.2) >> 4;
    let n = tiles::with(|t| {
        t.map.get_mut(&p).map(|x| {
            if x.viewers < 0 {
                x.viewers = 0;
            }
            x.viewers = (x.viewers + d).max(0);
            x.viewers
        })
    });
    let Some(n) = n else { return };
    // ---- blk1165 ---- 통 ccc: 블록 동작 없음 — 열림 상태·소리는 flat::use16 (startOpen / 5틱 recheck)
    if tiles::kind(p) == Some(TKind::Barrel) {
        if d > 0 {
            crate::flat::use16::barrel_opened(srv, p);
        }
        return;
    }
    let mut o = Out::id(0x24);
    o.pos(p.0, p.1, p.2).u8(1).u8(n as u8).varint(id as i32);
    srv.broadcast(o);
    // aky.c(): 처음 열림/다 닫힘 소리 (정품은 뚜껑 각도로 판단 — 여기선 수가 바뀌는 순간)
    if (d > 0 && n == 1) || (d < 0 && n == 0) {
        let mut s = Out::id(0x29);
        let pitch = srv.randf() * 0.1 + 0.9;
        // ---- isrv12 ---- awb.p/q: 셜커 상자는 qf.fm/fl block.shulker_box.open/close (1.12 이름 그대로 — 와이어가 그대로 넘김)
        let shulker = b12::is_shulker(id);
        s.string(match (shulker, d > 0) {
            (true, true) => "block.shulker_box.open",
            (true, false) => "block.shulker_box.close",
            (false, true) => "random.chestopen",
            (false, false) => "random.chestclosed",
        }).i32(((p.0 as f64 + 0.5) * 8.0) as i32).i32(((p.1 as f64 + 0.5) * 8.0) as i32).i32(((p.2 as f64 + 0.5) * 8.0) as i32).f32(0.5).u8((pitch * 63.0) as u8);
        srv.broadcast(s);
    }
}

fn load_ender(srv: &Server, i: usize) -> Vec<Option<Item>> {
    let mut v = vec![None; 27];
    for t in srv.players[i].extra.list("EnderItems") {
        if let Some(c) = t.compound() {
            let s = (c.int("Slot") & 255) as usize;
            if s < 27 {
                v[s] = Item::from_nbt(c);
            }
        }
    }
    v
}

/// wn.a(dn) "EnderItems" (yd InventoryEnderChest.h saveInventoryToNBT)
fn save_ender(srv: &mut Server, i: usize, w: &Window) {
    let list: Vec<crate::nbt::Tag> = w.local.iter().enumerate().filter_map(|(k, it)| it.as_ref().map(|it| crate::nbt::Tag::Compound(it.to_nbt(Some(k as i8))))).collect();
    srv.players[i].extra.set("EnderItems", crate::nbt::Tag::List(10, list));
}

// ───────── 틱 ─────────

/// 서버 틱마다: 새 청크의 타일 찾기, 화로·호퍼 틱, 플레이어마다 거리 검사·바뀐 칸 보내기
pub fn tick(srv: &mut Server) {
    tiles::scan_new_chunks(srv);
    tick_tiles(srv);
    // ---- mods v6 컨테이너 ---- 호퍼·드로퍼·명령·다른 모드가 바꾼 v5 칸 → changed 훅 (플레이어 창 보내기 전에)
    v5_drain(srv);
    // 이 레인의 다른 틱 (공유 파일 server.rs 를 덜 건드리려고 여기서)
    crate::potion::tick(srv);
    crate::bow::tick(srv);
    crate::trade::tick(srv);
    crate::fishing::tick(srv);
    for i in 0..srv.players.len() {
        if !srv.players[i].joined {
            continue;
        }
        let eid = srv.players[i].eid;
        let (mut w, open) = take_win(eid);
        if open && (srv.players[i].dead || !still_valid(srv, i, &w)) {
            put_win(eid, w, true);
            close_screen(srv, i);
            continue;
        }
        if !open && w.result.is_none() && srv.players[i].inv.craft.iter().any(|c| c.is_some()) {
            update_result(srv, i, &mut w);
        }
        sync(srv, i, &mut w);
        put_win(eid, w, open);
    }
    // 나간 사람 정리
    let alive: std::collections::HashSet<i32> = srv.players.iter().map(|p| p.eid).collect();
    WINS.with(|m| m.borrow_mut().retain(|e, _| alive.contains(e)));
}

/// xi.a(wn) canInteractWith: 블록 그대로 + 가운데에서 8칸(제곱 64) 안
fn still_valid(srv: &Server, i: usize, w: &Window) -> bool {
    // yb.a(wn): theMerchant.getCustomer() == player — 몹이 살아 있는지만 본다 (거리 검사 없음)
    if w.kind == Kind::Villager {
        return w.merchant.is_some_and(|e| {
            srv.mobs.list.iter().any(|m| m.eid == e && m.kind == crate::mob::Kind::Villager && !m.removed && m.alive())
        });
    }
    // 탈것 창: 수레가 살아 있고 8칸 안 (vd.a(wn): 거리 제곱 64)
    if let Some(eid) = w.cart {
        let Some((x, y, z)) = crate::minecart::cart_pos(eid) else { return false };
        let pl = &srv.players[i];
        let d = (pl.x - x).powi(2) + (pl.y - y).powi(2) + (pl.z - z).powi(2);
        return d <= 64.0;
    }
    // ---- sbwengine ---- 모드 엔티티 상자: 상자가 있고, 붙은 엔티티가 살아 있고 8칸 안 (정품 1.12 Entity 상자 isUsableByPlayer: getDistanceSq ≤ 64)
    if let Some((h, bound)) = w.ent {
        if !crate::v5::entinv::exists(h) {
            return false;
        }
        if bound < 0 {
            return true;
        }
        let pos = if let Some(m) = srv.mobs.list.iter().find(|m| m.eid == bound) {
            (!m.removed && m.alive()).then_some((m.b.pos.x, m.b.pos.y, m.b.pos.z))
        } else if let Some(q) = srv.players.iter().find(|q| q.joined && q.eid == bound) {
            (!q.dead).then_some((q.x, q.y, q.z))
        } else {
            srv.entities.iter().find(|e| e.eid == bound && !e.removed).map(|e| (e.x, e.y, e.z))
        };
        let Some((x, y, z)) = pos else { return false };
        let pl = &srv.players[i];
        return (pl.x - x).powi(2) + (pl.y - y).powi(2) + (pl.z - z).powi(2) <= 64.0;
    }
    let Some(p) = w.pos else { return true };
    let id = srv.world.get(p.0, p.1, p.2) >> 4;
    let ok_block = match w.kind {
        Kind::Workbench => id == 58,
        Kind::Chest => w.chests.iter().all(|q| (matches!(srv.world.get(q.0, q.1, q.2) >> 4, 54 | 146 | b12::SHULKER_FIRST..=b12::SHULKER_LAST) && tiles::kind(*q).is_some()) || (tiles::kind(*q) == Some(TKind::Barrel) && TKind::of_block(srv.world.get(q.0, q.1, q.2) >> 4) == Some(TKind::Barrel))),
        // ---- blk1165 ---- 숫돌·베틀·지도 제작대 (bic.a(bim, bfw, buo) stillValid) · 독서대 (cdb 칸 a(bfw): 그 자리 독서대 + 책)
        Kind::Grindstone | Kind::Loom | Kind::Cartography => {
            let want = match w.kind {
                Kind::Grindstone => "grindstone",
                Kind::Loom => "loom",
                _ => "cartography_table",
            };
            crate::flat::ext(srv.world.get(p.0, p.1, p.2)).is_some_and(|(b, _)| b.local() == want)
        }
        Kind::Lectern => tiles::kind(p) == Some(TKind::Lectern) && TKind::of_block(id) == Some(TKind::Lectern) && tiles::get(p, 0).is_some_and(|b| crate::flat::use16::is_lectern_book(&b)),
        Kind::Ender => id == 130,
        Kind::Enchant => id == 116,
        Kind::Anvil => id == 145,
        Kind::Smithing => crate::flat::ext(srv.world.get(p.0, p.1, p.2)).is_some_and(|(b, _)| b.local() == "smithing_table"),
        Kind::Stonecutter => crate::flat::ext(srv.world.get(p.0, p.1, p.2)).is_some_and(|(b, _)| b.local() == "stonecutter"),
        _ => tiles::kind(p).is_some() && TKind::of_block(id) == tiles::kind(p),
    };
    let pl = &srv.players[i];
    let d = (pl.x - (p.0 as f64 + 0.5)).powi(2) + (pl.y - (p.1 as f64 + 0.5)).powi(2) + (pl.z - (p.2 as f64 + 0.5)).powi(2);
    ok_block && d <= 64.0
}

fn tick_tiles(srv: &mut Server) {
    let list: Vec<(Pos, TKind)> = tiles::with(|t| t.map.iter().filter(|(_, x)| x.kind.ticks()).map(|(p, x)| (*p, x.kind)).collect());
    for (p, k) in list {
        // 블록이 사라졌으면 (다른 경로로 바뀜) 잊기
        if TKind::of_block(srv.world.get(p.0, p.1, p.2) >> 4) != Some(k) {
            tiles::with(|t| t.map.remove(&p));
            continue;
        }
        match k {
            TKind::Furnace => crate::furnace::tick(srv, p),
            TKind::Hopper => crate::hopper::tick(srv, p),
            TKind::Brewing => crate::brewing::tick(srv, p),
            TKind::Beacon => crate::beacon::tick(srv, p),
            // ---- mods v6 컨테이너 ---- ITickable.update 자리 (alh.c 처럼 청크가 올라와 있는 동안 틱마다)
            TKind::V5(_) => v5_event(srv, p, crate::v5::inv::ev::TICK, 0, 0),
            // ---- blk1165 ---- ccm.aj_ 모닥불 굽기
            TKind::Campfire => crate::flat::use16::campfire_tick(srv, p),
            _ => {}
        }
    }
}

/// 저장 전 (server.save_all) / 청크 내리기 전후
pub fn before_save(srv: &mut Server) {
    // 열린 엔더 상자 내용을 플레이어 NBT 로
    for i in 0..srv.players.len() {
        let eid = srv.players[i].eid;
        let w = WINS.with(|m| m.borrow_mut().get_mut(&eid).and_then(|p| p.open.take()));
        if let Some(w) = w {
            if w.kind == Kind::Ender {
                save_ender(srv, i, &w);
            }
            WINS.with(|m| m.borrow_mut().entry(eid).or_default().open = Some(w));
        }
    }
    tiles::flush(srv);
}

pub fn after_unload(srv: &Server) {
    tiles::forget_unloaded(srv);
}

/// tick.rs break_block 에서 (tile::remove 전에)
pub fn on_break(srv: &mut Server, x: i32, y: i32, z: i32) {
    tiles::on_break(srv, (x, y, z));
}

/// afs.d(adm, cj) canPlaceBlockAt: 옆 상자는 하나까지, 그 상자가 이미 큰 상자면 안 됨
pub fn can_place(srv: &Server, state: u16, x: i32, y: i32, z: i32) -> bool {
    let id = state >> 4;
    if !matches!(id, 54 | 146) {
        return true;
    }
    let same = |q: (i32, i32, i32)| srv.world.get(q.0, q.1, q.2) >> 4 == id;
    let double = |q: (i32, i32, i32)| same(q) && [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().any(|(dx, dz)| same((q.0 + dx, q.1, q.2 + dz)));
    let mut n = 0;
    for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        let q = (x + dx, y, z + dz);
        if same(q) {
            if double(q) {
                return false;
            }
            n += 1;
        }
    }
    n <= 1
}

/// afs.a(adm, cj, alz, pr, zx) onBlockPlacedBy: 옆 상자와 방향 맞추기 + 이름 붙은 아이템이면 CustomName
pub fn on_placed(srv: &mut Server, i: usize, x: i32, y: i32, z: i32, item: &Item) {
    let state = srv.world.get(x, y, z);
    let id = state >> 4;
    if let Some(k) = TKind::of_block(id) {
        tiles::ensure(srv, (x, y, z));
        let name = item.tag.as_ref().and_then(|t| t.compound("display")).and_then(|d| d.get("Name")).and_then(|n| n.str()).map(|s| s.to_string());
        if let Some(n) = name {
            tiles::with(|t| {
                if let Some(x) = t.map.get_mut(&(x, y, z)) {
                    x.name = Some(n);
                    x.dirty = true;
                }
            });
        }
        // ---- isrv12 ---- ItemBlock.a(…) setTileEntityNBT: 셜커 상자 아이템의 BlockEntityTag.Items → 타일
        if k == TKind::Shulker {
            if let Some(items) = crate::v1122::blocks::shulker_items_of(item) {
                tiles::with(|t| {
                    if let Some(x) = t.map.get_mut(&(x, y, z)) {
                        x.items = items;
                        x.dirty = true;
                    }
                });
            }
        }
    }
    if !matches!(id, 54 | 146) {
        return;
    }
    let facing = state & 7; // 2 북 3 남 4 서 5 동
    let same = |srv: &Server, q: (i32, i32, i32)| srv.world.get(q.0, q.1, q.2) >> 4 == id;
    let (n, s, wst, e) = ((x, y, z - 1), (x, y, z + 1), (x - 1, y, z), (x + 1, y, z));
    let (hn, hs, hw, he) = (same(srv, n), same(srv, s), same(srv, wst), same(srv, e));
    let x_axis = facing == 4 || facing == 5;
    let set = |srv: &mut Server, q: (i32, i32, i32)| crate::tick::set_block(srv, q.0, q.1, q.2, (id << 4) | facing);
    if !hn && !hs && !hw && !he {
        // 그대로
    } else if x_axis && (hn || hs) {
        set(srv, if hn { n } else { s });
        set(srv, (x, y, z));
    } else if !x_axis && (hw || he) {
        set(srv, if hw { wst } else { e });
        set(srv, (x, y, z));
    }
    let _ = i;
}

/// 차원 바꿔 끼우기 (rs-dim dim.rs): 창 상태는 차원마다 (플레이어가 차원 안에 산다 — 위 tick 의 「나간 사람 정리」가 다른 차원 사람을 지우지 않게)
#[derive(Default)]
pub struct WinStash(HashMap<i32, PlayerWins>);
pub fn swap_dim(s: &mut WinStash) {
    WINS.with(|m| std::mem::swap(&mut *m.borrow_mut(), &mut s.0));
}
/// 차원 옮기는 플레이어의 창 상태를 꺼내 새 차원에 넣기
pub struct WinEntry(PlayerWins);
pub fn take_wins(eid: i32) -> Option<WinEntry> {
    WINS.with(|m| m.borrow_mut().remove(&eid)).map(WinEntry)
}
pub fn put_wins(eid: i32, e: WinEntry) {
    WINS.with(|m| m.borrow_mut().insert(eid, e.0));
}
