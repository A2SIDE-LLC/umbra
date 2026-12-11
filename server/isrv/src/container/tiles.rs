//! 상자류 블록 엔티티의 살아 있는 내용 (정품 aky Chest, alh Furnace, alc Trap(디스펜서), ald Dropper, alj Hopper, akx Cauldron(양조대)).
//!
//! 청크 TileEntities NBT 가 원본이고, 처음 쓸 때(창 열기·호퍼·틱 도는 블록) 여기로 읽어 온다. 바뀐 것은 저장·내리기 전에
//! `flush` 가 같은 자리 NBT 를 바꿔 쓴다 (모르는 칸 Lock 등은 읽은 그대로 보존). 서버 스레드 thread_local (tick::SCHED 와 같은 방식).

use crate::nbt::{Compound, Tag};
use crate::proto::Item;
use crate::server::Server;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use crate::v1122::blocks as b12;

pub type Pos = (i32, i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TKind {
    Chest,
    Furnace,
    Dispenser,
    Dropper,
    Hopper,
    Brewing,
    Beacon,
    /// ---- isrv12 ---- 1.12 셜커 상자 awb (27칸, 16색 모두 한 종류 — 색은 블록 번호)
    Shulker,
    // ---- mods v6 컨테이너 ---- v5 블록 인벤토리 (블록 번호). 저장은 그 칸의 `gesshoku:te` 줄 Items
    V5(u16),
    /// ---- blk1165 ---- 1.16.5 모드 확장 블록: 통 ccc (27칸) · 독서대 cdb (책 1칸 + 쪽) · 모닥불 ccm (4칸 + 굽는 시간)
    Barrel,
    Lectern,
    Campfire,
}

impl TKind {
    pub fn nbt_id(self) -> &'static str {
        match self {
            TKind::Chest => "Chest",
            TKind::Furnace => "Furnace",
            TKind::Dispenser => "Trap",
            TKind::Dropper => "Dropper",
            TKind::Hopper => "Hopper",
            TKind::Brewing => "Cauldron",
            TKind::Beacon => "Beacon",
            TKind::Shulker => crate::v1122::blocks::SHULKER_TE,
            TKind::V5(_) => crate::v5::logic::TE_ID,
            TKind::Barrel => "Barrel",
            TKind::Lectern => "Lectern",
            TKind::Campfire => "Campfire",
        }
    }
    /// ---- mods v6 컨테이너 ---- v5 인벤토리 정의
    pub fn v5_inv(self) -> Option<std::sync::Arc<crate::v5::block::BlockDef>> {
        match self {
            TKind::V5(n) => crate::v5::block::def(n).filter(|d| d.inventory.is_some() && !d.missing),
            _ => None,
        }
    }
    pub fn size(self) -> usize {
        match self {
            TKind::Chest | TKind::Shulker | TKind::Barrel => 27,
            TKind::Lectern => 1,
            TKind::Campfire => 4,
            TKind::Furnace => 3,
            TKind::Dispenser | TKind::Dropper => 9,
            TKind::Hopper => 5,
            // ---- fix12s-core ---- 1.12 avk: 5칸 (4 = 블레이즈 가루 연료)
            TKind::Brewing if crate::ver::current().v19() => 5,
            TKind::Brewing => 4,
            TKind::Beacon => 1,
            TKind::V5(_) => self.v5_inv().and_then(|d| d.inventory.as_ref().map(|i| i.slots as usize)).unwrap_or(0),
        }
    }
    /// 블록 id → 블록 엔티티 종류
    pub fn of_block(id: u16) -> Option<TKind> {
        Some(match id {
            54 | 146 => TKind::Chest,
            61 | 62 => TKind::Furnace,
            23 => TKind::Dispenser,
            158 => TKind::Dropper,
            154 => TKind::Hopper,
            117 => TKind::Brewing,
            138 => TKind::Beacon,
            // ---- isflat ---- 1.16.5 모드 용광로·훈연기 (AbstractFurnaceBlockEntity — 화로 틱·칸 3개 그대로, 조합법·시간만 다름: furnace.rs)
            n if crate::flat::cook_kind(n << 4).is_some() => TKind::Furnace,
            // ---- blk1165 ----
            n if crate::flat::use16::tile_kind(n).is_some() => crate::flat::use16::tile_kind(n)?,
            // ---- isrv12 ---- 219..=234 (1.12.2 서버 세계에만 있다)
            b12::SHULKER_FIRST..=b12::SHULKER_LAST => TKind::Shulker,
            // ---- mods v6 컨테이너 ----
            n if n >= crate::v5::block::BLOCK_FIRST => {
                let t = TKind::V5(n);
                t.v5_inv()?;
                t
            }
            _ => return None,
        })
    }
    fn of_nbt(id: &str) -> Option<TKind> {
        Some(match id {
            "Chest" => TKind::Chest,
            "Furnace" => TKind::Furnace,
            "Trap" => TKind::Dispenser,
            "Dropper" => TKind::Dropper,
            "Hopper" => TKind::Hopper,
            "Cauldron" => TKind::Brewing,
            "Beacon" => TKind::Beacon,
            crate::v1122::blocks::SHULKER_TE => TKind::Shulker,
            "Barrel" => TKind::Barrel,
            "Lectern" => TKind::Lectern,
            "Campfire" => TKind::Campfire,
            _ => return None,
        })
    }
    /// 틱마다 도는 것 (km ITickable 중 우리가 다루는 것)
    pub fn ticks(self) -> bool {
        // ---- mods v6 컨테이너 ---- v5 는 정의 hooks 에 tick 이 있을 때
        matches!(self, TKind::Furnace | TKind::Hopper | TKind::Brewing | TKind::Beacon | TKind::Campfire) || self.v5_inv().is_some_and(|d| d.inventory.as_ref().is_some_and(|i| i.hooks & crate::v5::inv::ev::bit(crate::v5::inv::ev::TICK) != 0))
    }
}

pub struct Tile {
    pub kind: TKind,
    pub items: Vec<Option<Item>>,
    pub name: Option<String>,
    /// 읽은 NBT (모르는 칸 보존)
    pub nbt: Compound,
    /// 화로: i burnTime, j currentItemBurnTime, k cookTime, l totalCookTime
    pub burn: i32,
    pub burn_total: i32,
    pub cook: i32,
    pub cook_total: i32,
    /// 호퍼 g transferCooldown
    pub cooldown: i32,
    /// 양조대 h brewTime, j 넣은 재료
    pub brew: i32,
    pub brew_item: i16,
    /// ---- fix12s-core ---- 1.12 avk.m 연료 (블레이즈 가루 하나 = 20번)
    pub fuel: i32,
    /// 상자 l numPlayersUsing
    pub viewers: i32,
    /// 비컨 akv: j Levels, k Primary, l Secondary
    pub levels: i32,
    pub primary: i32,
    pub secondary: i32,
    pub dirty: bool,
    /// ---- mods v6 컨테이너 ---- 창 진행값 (모드가 `mc_container.prop` 으로 적음, S31 로 보냄 — 저장 안 함, 정품 화로도 진행값은 따로 저장)
    pub props: Vec<i32>,
    /// ---- blk1165 ---- 독서대 cdb.g 쪽 · 모닥불 ccm.b CookingTimes · ccm.c CookingTotalTimes
    pub page: i32,
    pub cf_time: [i32; 4],
    pub cf_total: [i32; 4],
}

impl Tile {
    pub fn new(kind: TKind) -> Tile {
        Tile { kind, items: vec![None; kind.size()], name: None, nbt: Compound::new(), burn: 0, burn_total: 0, cook: 0, cook_total: 0, cooldown: -1, brew: 0, brew_item: 0, fuel: 0, viewers: 0, levels: 0, primary: 0, secondary: 0, dirty: true, props: Vec::new(), page: 0, cf_time: [0; 4], cf_total: [0; 4] }
    }

    /// aky/alh/alc/alj/akx.a(dn) readFromNBT
    pub fn from_nbt(kind: TKind, c: &Compound) -> Tile {
        let mut t = Tile::new(kind);
        t.dirty = false;
        t.nbt = c.clone();
        for e in c.list("Items") {
            let Some(ec) = e.compound() else { continue };
            // 상자만 & 255 (다른 것은 byte 그대로 — 음수면 버림)
            let slot = if kind == TKind::Chest { (ec.int("Slot") & 255) as i64 } else { ec.int("Slot") };
            if slot >= 0 && (slot as usize) < t.items.len() {
                t.items[slot as usize] = Item::from_nbt(ec);
            }
        }
        if let Some(Tag::Str(n)) = c.get("CustomName") {
            t.name = Some(n.clone());
        }
        match kind {
            TKind::Furnace => {
                t.burn = c.int("BurnTime") as i32;
                t.cook = c.int("CookTime") as i32;
                t.cook_total = c.int("CookTimeTotal") as i32;
                // 정품 그대로: 불붙은 연료의 총 시간은 저장하지 않고 지금 연료 칸으로 다시 셈
                t.burn_total = crate::craft::burn_time(t.items[1].as_ref());
            }
            TKind::Hopper => t.cooldown = c.int("TransferCooldown") as i32,
            TKind::Brewing => {
                t.brew = c.int("BrewTime") as i32;
                // ---- fix12s-core ---- 1.12 avk.a(fy): Fuel byte
                t.fuel = c.int("Fuel") as i32;
            }
            TKind::Beacon => {
                t.levels = c.int("Levels") as i32;
                t.primary = c.int("Primary") as i32;
                t.secondary = c.int("Secondary") as i32;
            }
            // cdb.a(ceh, md): Book 이 있으면 그것, 쪽 = clamp(Page, 0, 쪽 수 − 1)
            TKind::Lectern => {
                t.items[0] = c.compound("Book").and_then(Item::from_nbt);
                let n = t.items[0].as_ref().map(crate::flat::use16::page_count).unwrap_or(0);
                t.page = (c.int("Page") as i32).clamp(0, (n - 1).max(0));
            }
            // ccm.a(ceh, md): CookingTimes · CookingTotalTimes (int 배열, 4 까지)
            TKind::Campfire => {
                for (key, dst) in [("CookingTimes", &mut t.cf_time), ("CookingTotalTimes", &mut t.cf_total)] {
                    if let Some(Tag::Ints(v)) = c.get(key) {
                        for (k, x) in v.iter().take(4).enumerate() {
                            dst[k] = *x;
                        }
                    }
                }
            }
            _ => {}
        }
        t
    }

    /// writeToNBT (akw.b: id x y z + 종류별)
    pub fn to_nbt(&self, p: Pos) -> Compound {
        let mut c = self.nbt.clone();
        c.set("id", Tag::Str(self.kind.nbt_id().into()));
        c.set("x", Tag::Int(p.0));
        c.set("y", Tag::Int(p.1));
        c.set("z", Tag::Int(p.2));
        match self.kind {
            TKind::Furnace => {
                c.set("BurnTime", Tag::Short(self.burn as i16));
                c.set("CookTime", Tag::Short(self.cook as i16));
                c.set("CookTimeTotal", Tag::Short(self.cook_total as i16));
            }
            TKind::Brewing => {
                c.set("BrewTime", Tag::Short(self.brew as i16));
                // ---- fix12s-core ---- 1.12 avk.b(fy): Fuel byte (1.8.9 세계엔 안 씀 — 읽은 값은 self.nbt 에 남음)
                if crate::ver::current().v19() {
                    c.set("Fuel", Tag::Byte(self.fuel as i8));
                }
            }
            TKind::Beacon => {
                c.set("Levels", Tag::Int(self.levels));
                c.set("Primary", Tag::Int(self.primary));
                c.set("Secondary", Tag::Int(self.secondary));
            }
            _ => {}
        }
        let mut list = Vec::new();
        for (k, it) in self.items.iter().enumerate() {
            if let Some(it) = it {
                list.push(Tag::Compound(it.to_nbt(Some(k as i8))));
            }
        }
        c.set("Items", Tag::List(10, list));
        match self.kind {
            // cdb.a(md): 책이 있을 때만 Book·Page (Items 는 안 씀)
            TKind::Lectern => {
                c.remove("Items");
                c.remove("Book");
                c.remove("Page");
                if let Some(b) = &self.items[0] {
                    c.set("Book", Tag::Compound(b.to_nbt(None)));
                    c.set("Page", Tag::Int(self.page));
                }
            }
            TKind::Campfire => {
                c.set("CookingTimes", Tag::Ints(self.cf_time.to_vec()));
                c.set("CookingTotalTimes", Tag::Ints(self.cf_total.to_vec()));
            }
            _ => {}
        }
        if self.kind == TKind::Hopper {
            c.set("TransferCooldown", Tag::Int(self.cooldown));
        }
        match &self.name {
            Some(n) if !n.is_empty() => c.set("CustomName", Tag::Str(n.clone())),
            _ => {
                c.remove("CustomName");
            }
        }
        c
    }

    /// e_() 이름 (사용자 이름이 없으면 번역 키)
    pub fn title_key(&self) -> &'static str {
        match self.kind {
            TKind::Chest => "container.chest",
            TKind::Furnace => "container.furnace",
            TKind::Dispenser => "container.dispenser",
            TKind::Dropper => "container.dropper",
            TKind::Hopper => "container.hopper",
            TKind::Brewing => "container.brewing",
            TKind::Beacon => "container.beacon",
            TKind::Shulker => "container.shulkerBox",
            TKind::V5(_) => "container.chest",
            TKind::Barrel => "container.barrel",
            TKind::Lectern => "container.lectern",
            TKind::Campfire => "container.campfire",
        }
    }
}

#[derive(Default)]
pub struct Tiles {
    pub map: HashMap<Pos, Tile>,
    scanned: HashSet<(i32, i32)>,
}

thread_local! {
    pub static TILES: RefCell<Tiles> = RefCell::new(Tiles::default());
    /// 이번 틱에 내용이 바뀐 타일 (akw.p_ markDirty → world.updateComparatorOutputLevel)
    static CHANGED: RefCell<Vec<Pos>> = const { RefCell::new(Vec::new()) };
}

// ---- mods v6 컨테이너 ----
/// changed 훅의 까닭: 0 창 클릭 · 1 그 밖 · 255 모드 자신의 쓰기 (훅 안 부름)
pub const CAUSE_CLICK: u8 = 0;
pub const CAUSE_OTHER: u8 = 1;
pub const CAUSE_QUIET: u8 = 255;
thread_local! {
    static CAUSE: std::cell::Cell<u8> = const { std::cell::Cell::new(CAUSE_OTHER) };
    static V5_CHANGED: RefCell<Vec<(Pos, usize, u8)>> = const { RefCell::new(Vec::new()) };
}
/// 까닭을 잠시 바꿔 f 를 부른다
pub fn with_cause<R>(c: u8, f: impl FnOnce() -> R) -> R {
    let old = CAUSE.with(|x| x.replace(c));
    let r = f();
    CAUSE.with(|x| x.set(old));
    r
}
/// 쌓인 v5 칸 바뀜 (자리, 칸, 까닭)
pub fn take_v5_changed() -> Vec<(Pos, usize, u8)> {
    V5_CHANGED.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

/// markDirty 가 부른 자리들 (비교기 이웃 갱신용)
pub fn take_changed() -> Vec<Pos> {
    CHANGED.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

/// 차원 바꿀 때 바뀐 타일 자리를 맞바꾼다 (다른 차원의 비교기를 건드리지 않게)
pub fn swap_changed(s: &mut Vec<Pos>) {
    CHANGED.with(|c| std::mem::swap(&mut *c.borrow_mut(), s));
}

pub fn with<R>(f: impl FnOnce(&mut Tiles) -> R) -> R {
    TILES.with(|t| f(&mut t.borrow_mut()))
}

fn at(t: &Tag, p: Pos) -> bool {
    t.compound().is_some_and(|c| c.int("x") == p.0 as i64 && c.int("y") == p.1 as i64 && c.int("z") == p.2 as i64)
}

/// world.getTileEntity: 그 자리 블록이 상자류면 살아 있는 타일을 (없으면 NBT 에서, 그것도 없으면 새로) 만든다
pub fn ensure(srv: &Server, p: Pos) -> Option<TKind> {
    if !(0..256).contains(&p.1) || !srv.world.is_loaded(p.0 >> 4, p.2 >> 4) {
        return None;
    }
    let kind = TKind::of_block(srv.world.get(p.0, p.1, p.2) >> 4)?;
    if let Some(k) = with(|t| t.map.get(&p).map(|x| x.kind)) {
        if k == kind {
            return Some(k);
        }
    }
    let c = &srv.world.chunks[&(p.0 >> 4, p.2 >> 4)];
    let nbt = c.extra.list("TileEntities").iter().find(|t| at(t, p)).and_then(|t| t.compound()).cloned();
    let tile = match nbt {
        Some(n) if TKind::of_nbt(n.str("id")) == Some(kind) => Tile::from_nbt(kind, &n),
        // ---- mods v6 컨테이너 ---- 그 칸 블록 이름(B)이 맞는 gesshoku:te 줄만 (다른 블록 찌꺼기는 새로)
        Some(n) if matches!(kind, TKind::V5(_)) && n.str("id") == crate::v5::logic::TE_ID && kind.v5_inv().is_some_and(|d| d.name == n.str("B")) => Tile::from_nbt(kind, &n),
        _ => Tile::new(kind),
    };
    with(|t| t.map.insert(p, tile));
    Some(kind)
}

pub fn get(p: Pos, k: usize) -> Option<Item> {
    with(|t| t.map.get(&p).and_then(|x| x.items.get(k).cloned().flatten()))
}

/// og.a(int, zx) setInventorySlotContents (화로 0번은 다른 것이 들어오면 굽기 처음으로)
pub fn set(p: Pos, k: usize, v: Option<Item>) {
    with(|t| {
        let Some(x) = t.map.get_mut(&p) else { return };
        if k >= x.items.len() {
            return;
        }
        let mut v = v;
        if let Some(it) = &mut v {
            if it.count > 64 {
                it.count = 64;
            }
        }
        if x.kind == TKind::Furnace && k == 0 {
            let same = match (&v, &x.items[0]) {
                (Some(a), Some(b)) => a.id == b.id && a.damage == b.damage && a.tag == b.tag,
                _ => false,
            };
            if !same {
                x.cook_total = 200;
                x.cook = 0;
            }
        }
        let v5 = matches!(x.kind, TKind::V5(_)) && x.items[k] != v;
        x.items[k] = v;
        x.dirty = true;
        // ---- mods v6 컨테이너 ---- 칸이 바뀐 v5 컨테이너 → changed 훅 줄 (모드 자신의 쓰기는 CAUSE 255 로 안 셈)
        if v5 {
            let cause = CAUSE.with(|c| c.get());
            if cause != CAUSE_QUIET {
                V5_CHANGED.with(|c| {
                    let mut c = c.borrow_mut();
                    if c.len() < 4096 && !c.iter().any(|e| e.0 == p && e.1 == k) {
                        c.push((p, k, cause));
                    }
                });
            }
        }
        CHANGED.with(|c| {
            let mut c = c.borrow_mut();
            if !c.contains(&p) {
                c.push(p);
            }
        });
    })
}

pub fn kind(p: Pos) -> Option<TKind> {
    with(|t| t.map.get(&p).map(|x| x.kind))
}

/// 바뀐 타일을 청크 NBT 에 써 넣기 (저장·내리기 전에)
pub fn flush(srv: &mut Server) {
    let dirty: Vec<(Pos, Compound)> = with(|t| {
        t.map.iter_mut().filter(|(_, x)| x.dirty).map(|(p, x)| {
            x.dirty = false;
            (*p, x.to_nbt(*p))
        }).collect()
    });
    for (p, c) in dirty {
        // ---- mods v6 컨테이너 ---- v5 는 같은 칸 gesshoku:te 줄(D·K·W·S·C 는 모드 쪽)에 Items·CustomName 만 넣는다
        if c.str("id") == crate::v5::logic::TE_ID {
            if let Some(t) = crate::v5::logic::te_mut(srv, p.0, p.1, p.2) {
                t.set("Items", c.get("Items").cloned().unwrap_or(Tag::List(10, vec![])));
                match c.get("CustomName") {
                    Some(n) => t.set("CustomName", n.clone()),
                    None => {
                        t.remove("CustomName");
                    }
                }
            }
            continue;
        }
        let Some(ch) = srv.world.chunks.get_mut(&(p.0 >> 4, p.2 >> 4)) else { continue };
        if !matches!(ch.extra.get("TileEntities"), Some(Tag::List(..))) {
            ch.extra.set("TileEntities", Tag::List(10, vec![]));
        }
        if let Some(Tag::List(k, v)) = ch.extra.get_mut("TileEntities") {
            *k = 10;
            match v.iter_mut().find(|t| at(t, p)) {
                Some(slot) => *slot = Tag::Compound(c),
                None => v.push(Tag::Compound(c)),
            }
        }
        ch.dirty = true;
    }
}

/// 내린 청크의 타일 잊기 (flush 뒤)
pub fn forget_unloaded(srv: &Server) {
    with(|t| {
        t.map.retain(|p, _| srv.world.is_loaded(p.0 >> 4, p.2 >> 4));
        t.scanned.retain(|c| srv.world.is_loaded(c.0, c.1));
    });
}

/// 새로 불러온 청크에서 틱 도는 타일(화로·호퍼·양조대) 찾기
pub fn scan_new_chunks(srv: &mut Server) {
    let new: Vec<(i32, i32)> = with(|t| srv.world.chunks.keys().filter(|k| !t.scanned.contains(k)).copied().collect());
    if new.is_empty() {
        return;
    }
    let mut found = Vec::new();
    for c in &new {
        for e in srv.world.chunks[c].extra.list("TileEntities") {
            if let Some(ec) = e.compound() {
                let v5 = ec.str("id") == crate::v5::logic::TE_ID && crate::v5::block::with(|s| s.num(ec.str("B"))).is_some_and(|n| TKind::V5(n).ticks());
                if v5 || TKind::of_nbt(ec.str("id")).is_some_and(|k| k.ticks()) {
                    found.push((ec.int("x") as i32, ec.int("y") as i32, ec.int("z") as i32));
                }
            }
        }
    }
    with(|t| t.scanned.extend(new));
    for p in found {
        ensure(srv, p);
    }
}

/// 블록이 부서질 때 (afs/agz/ahb … breakBlock → oi.a dropInventoryItems): 내용물 떨어뜨리고 잊기
pub fn on_break(srv: &mut Server, p: Pos) {
    // ---- mods v6 컨테이너 ---- v5 는 블록이 바뀐 뒤 removed 훅 다음에 (container::v5_removed) — 훅이 마지막 내용을 읽게
    if crate::container::is_v5_container(srv.world.get(p.0, p.1, p.2) >> 4) {
        return;
    }
    ensure(srv, p);
    let Some(t) = with(|t| t.map.remove(&p)) else { return };
    let lectern = matches!(t.kind, TKind::Lectern);
    for it in t.items.into_iter().flatten() {
        // ---- blk1165 ---- bxy.d popBook: 책은 Containers 가 아니라 독서대 앞 위에서 떨굼
        if lectern {
            crate::flat::use16::lectern_pop(srv, p, it);
            continue;
        }
        drop_stack(srv, p, it);
    }
}

/// oi.a(adm, double, double, double, zx): 칸 안 0.1..0.9 자리에 10..30 개씩 나눠 던짐
pub fn drop_stack(srv: &mut Server, p: Pos, mut it: Item) {
    // ---- blk1165 ---- 1.16.5 은 aoq Containers.dropItemStack (상자·통·모닥불 부술 때·모닥불 다 구움)
    if crate::flat::on() {
        return crate::flat::use16::drop16(srv, p, it);
    }
    let fx = srv.randf() as f64 * 0.8 + 0.1;
    let fy = srv.randf() as f64 * 0.8 + 0.1;
    let fz = srv.randf() as f64 * 0.8 + 0.1;
    while it.count > 0 {
        let n = ((srv.rand() % 21) as i8 + 10).min(it.count);
        it.count -= n;
        let mut part = it.clone();
        part.count = n;
        crate::entity::spawn_item(srv, p.0 as f64 + fx, p.1 as f64 + fy, p.2 as f64 + fz, part, false);
    }
}
