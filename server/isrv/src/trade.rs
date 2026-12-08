//! 주민 거래 (정품 wi EntityVillager, acz MerchantRecipe, ada MerchantRecipeList, yb ContainerMerchant,
//! ya InventoryMerchant, yc SlotMerchantResult, wg MerchantInventory, lf.a(acy) 창 열기, lm MC|TrSel).
//!
//! - 직업 5종·세부 직업·단계별 거래 표는 wi.bC 그대로 (docs/lanes/rs-trade.md 에 표).
//! - 첫 거래 창을 열 때 cw() 처럼 세부 직업을 세계/몹 난수로 고르고 careerLevel 1 거래를 붙인다.
//! - 재보급(bs 40틱) 때 잠긴 거래의 maxUses 를 rand(6)+rand(6)+2 만큼 늘리고 다음 단계 거래를 붙인다 (wi.E, cw).
//! - 창은 container::Kind::Villager (칸 0·1 재료, 2 결과 + 플레이어 36칸). 결과를 꺼내면 재료를 빼고 uses++,
//!   경험치 구슬(3+rand(4), 첫 사용/1/5 이면 +5), 소리, willing 을 정품 순서대로.
//! - 저장은 Offers NBT (ada.a(dn)/ada(dn)) 와 Riches·Career·CareerLevel·Willing.

use crate::container::{self, Window};
use crate::mob::rand::JRand;
use crate::mob::{Extra, Kind, Mob};
use crate::nbt::{Compound, Tag};
use crate::proto::{Buf, Item, Out};
use crate::server::Server;

pub const EMERALD: i16 = 388;

/// acz MerchantRecipe
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub buy: Item,
    pub buy_b: Option<Item>,
    pub sell: Item,
    /// acz.d uses
    pub uses: i32,
    /// acz.e maxUses (기본 7)
    pub max_uses: i32,
    /// acz.f rewardExp
    pub reward_exp: bool,
}

impl Offer {
    fn new(buy: Item, buy_b: Option<Item>, sell: Item) -> Offer {
        Offer { buy, buy_b, sell, uses: 0, max_uses: 7, reward_exp: true }
    }
    /// acz.h isRecipeDisabled
    pub fn disabled(&self) -> bool {
        self.uses >= self.max_uses
    }
}

/// wi 의 거래 상태 (MoreExtra::Villager 안에 들어간다 — 몹과 함께 저장·차원 이동)
#[derive(Clone, Debug, Default)]
pub struct VillagerTrades {
    /// wi.bx Career (1부터, 0 = 아직 안 고름)
    pub career: i32,
    /// wi.by CareerLevel (1부터)
    pub career_level: i32,
    /// wi.bu Willing
    pub willing: bool,
    /// wi.bv Riches
    pub riches: i32,
    /// wi.br Offers
    pub offers: Vec<Offer>,
    /// wi.bs timeUntilReset (재보급까지)
    pub resupply_timer: i32,
    /// wi.bt needsInit (재보급 때 잠금 풀기)
    pub resupply: bool,
    /// wi.bw 마지막으로 산 사람 UUID (명성용 — 마을이 없어 저장만)
    pub last_buyer: Option<u128>,
    /// Offers NBT 를 읽었거나 cw() 를 이미 불렀는가 (정품 br == null 판정)
    pub initialized: bool,
}

/// wi.E(): 잠긴 거래의 maxUses 를 rand(6)+rand(6)+2 만큼 늘린다 (잠금 해제)
pub fn resupply(offers: &mut [Offer], rng: &mut JRand) {
    for r in offers.iter_mut() {
        if r.disabled() {
            r.max_uses += rng.next_int_n(6) + rng.next_int_n(6) + 2;
        }
    }
}

impl VillagerTrades {
    /// wi.cw(): 세부 직업 고르기 / 단계 올리기 + 그 단계 거래 붙이기
    pub fn roll_or_advance(&mut self, rng: &mut JRand, profession: i32) {
        self.initialized = true;
        if self.career != 0 && self.career_level != 0 {
            self.career_level += 1;
        } else {
            self.career = rng.next_int_n(careers(profession).max(1)) + 1;
            self.career_level = 1;
        }
        for rec in table(profession, self.career, self.career_level) {
            self.offers.push(rec.build(rng));
        }
    }
}

/// wi.bC[profession].length
pub fn careers(profession: i32) -> i32 {
    match profession {
        0 => 4,
        1 => 1,
        2 => 1,
        3 => 3,
        4 => 2,
        _ => 0,
    }
}

// ───────── 거래 표 (wi.bC) ─────────

/// wi.f 의 네 구현 (a/b/c/d/e)
enum Recipe {
    /// wi.a: 아이템 N개 → 에메랄드 1
    EmeraldForItems(i16, i32, i32),
    /// wi.b: 책 1 + 에메랄드 → 마법 부여된 책
    EnchantBookForEmeralds,
    /// wi.c: 에메랄드 N개 → 마법 부여된 아이템 1
    EnchantedItemForEmeralds(i16, i32, i32),
    /// wi.d: 아이템1 N개 + 에메랄드 1 → 아이템2 M개
    ItemAndEmeraldToItem { buy: (i16, i32, i32), sell: (i16, i32, i32) },
    /// wi.e: 에메랄드 N개 → 아이템 1 (N<0 이면 에메랄드 1 → 아이템 -N개)
    EmeraldForItem(i16, i32, i32),
    /// wi.e + new zx(양털, 1, 색): 에메랄드 N개 → 그 색 양털 1
    EmeraldForItemColored(i16, i32, i32),
}

impl Recipe {
    fn build(self, rng: &mut JRand) -> Offer {
        match self {
            Recipe::EmeraldForItems(id, a, b) => {
                let n = range(rng, a, b);
                Offer::new(Item::new(id, n as i8, 0), None, Item::new(EMERALD, 1, 0))
            }
            Recipe::EnchantBookForEmeralds => {
                // aci.b[rand.nextInt(length)], ns.a(rand, e.e(), e.b())
                let list = &crate::enchant::tables().list;
                let e = &list[rng.next_int_n(list.len() as i32) as usize];
                let lvl = range(rng, e.min_level, e.max_level);
                let mut book = Item::new(403, 1, 0);
                crate::enchant::add_stored(&mut book, e.id, lvl);
                // 2 + rand(5 + lvl*10) + 3*lvl, 64 넘으면 64
                let mut price = 2 + rng.next_int_n(5 + lvl * 10) + 3 * lvl;
                if price > 64 {
                    price = 64;
                }
                // acz(new zx(zy.aL), new zx(zy.bO, ☃xxx), ☃xx): 책 1 + 에메랄드 price
                Offer::new(Item::new(340, 1, 0), Some(Item::new(EMERALD, price as i8, 0)), book)
            }
            Recipe::EnchantedItemForEmeralds(id, a, b) => {
                let price = range(rng, a, b);
                let lvl = 5 + rng.next_int_n(15);
                let it = add_random_enchantment(rng, Item::new(id, 1, 0), lvl);
                Offer::new(Item::new(EMERALD, price as i8, 0), None, it)
            }
            Recipe::ItemAndEmeraldToItem { buy, sell } => {
                let n = range(rng, buy.1, buy.2);
                let m = range(rng, sell.1, sell.2);
                Offer::new(Item::new(buy.0, n as i8, 0), Some(Item::new(EMERALD, 1, 0)), Item::new(sell.0, m as i8, 0))
            }
            Recipe::EmeraldForItem(id, a, b) => {
                let p = range(rng, a, b);
                if p < 0 {
                    Offer::new(Item::new(EMERALD, 1, 0), None, Item::new(id, (-p) as i8, 0))
                } else {
                    Offer::new(Item::new(EMERALD, p as i8, 0), None, Item::new(id, 1, 0))
                }
            }
            Recipe::EmeraldForItemColored(color, a, b) => {
                let p = range(rng, a, b);
                Offer::new(Item::new(EMERALD, p as i8, 0), None, Item::new(35, 1, color))
            }
        }
    }
}

/// wi.g.a(Random): a >= b 면 a, 아니면 a + rand(b-a+1)
fn range(rng: &mut JRand, a: i32, b: i32) -> i32 {
    if a >= b {
        a
    } else {
        a + rng.next_int_n(b - a + 1)
    }
}

/// ack.a(Random, zx, int) addRandomEnchantment: 책이면 마법 부여된 책(403)으로 바뀐다
fn add_random_enchantment(rng: &mut JRand, mut it: Item, level: i32) -> Item {
    let book = it.id == 340;
    let list = crate::enchant::build_list(rng, &it, level);
    if book {
        it.id = 403;
    }
    if let Some(list) = list {
        for (id, lvl) in list {
            if book {
                crate::enchant::add_stored(&mut it, id, lvl);
            } else {
                crate::enchant::add(&mut it, id, lvl);
            }
        }
    }
    it
}

/// wi.bC[profession][career-1][level-1] 의 wi.f 목록. 범위 밖이면 빈 목록 (정품도 붙일 게 없다)
fn table(profession: i32, career: i32, level: i32) -> Vec<Recipe> {
    use Recipe::*;
    if career < 1 || level < 1 {
        return Vec::new();
    }
    let c = (career - 1) as usize;
    let l = (level - 1) as usize;
    // 각 칸은 "한 번에 붙는 wi.f 목록" — 정품 중괄호 순서 그대로
    let mut out: Vec<Recipe> = Vec::new();
    let mut push = |rs: Vec<Recipe>| out.extend(rs);
    match profession {
        0 => match c {
            0 => match l {
                0 => push(vec![
                    EmeraldForItems(296, 18, 22), // wheat
                    EmeraldForItems(392, 15, 19), // potato
                    EmeraldForItems(391, 15, 19), // carrot
                    EmeraldForItem(297, -4, -2),  // bread
                ]),
                1 => push(vec![
                    EmeraldForItems(287, 15, 20), // string
                    EmeraldForItems(263, 16, 24), // coal
                    ItemAndEmeraldToItem { buy: (349, 6, 6), sell: (350, 6, 6) }, // fish → cooked_fish
                ]),
                2 => push(vec![EmeraldForItems(35, 16, 22), EmeraldForItem(359, 3, 4)]), // wool, shears
                3 => push(vec![EmeraldForItems(287, 15, 20), EmeraldForItem(262, -12, -8)]), // string, arrows
                _ => {}
            },
            1 => match l {
                0 => push(vec![
                    EmeraldForItems(287, 15, 20),
                    EmeraldForItems(263, 16, 24),
                    ItemAndEmeraldToItem { buy: (349, 6, 6), sell: (350, 6, 6) },
                ]),
                1 => push(vec![EnchantedItemForEmeralds(346, 7, 8)]), // fishing_rod
                _ => {}
            },
            2 => match l {
                0 => push(vec![EmeraldForItems(35, 16, 22), EmeraldForItem(359, 3, 4)]),
                1 => {
                    // 16 색 양털: 에메랄드 1~2 → 그 색 1
                    for color in 0..16 {
                        out.push(EmeraldForItemColored(color, 1, 2));
                    }
                }
                2 => push(vec![
                    EmeraldForItems(287, 15, 20),
                    EmeraldForItem(262, -12, -8),
                    EmeraldForItem(261, 2, 3), // bow
                    ItemAndEmeraldToItem { buy: (13, 10, 10), sell: (318, 6, 10) }, // gravel → flint
                ]),
                _ => {}
            },
            3 => match l {
                0 => push(vec![EmeraldForItems(287, 15, 20), EmeraldForItem(262, -12, -8)]),
                1 => push(vec![
                    EmeraldForItem(261, 2, 3),
                    ItemAndEmeraldToItem { buy: (13, 10, 10), sell: (318, 6, 10) },
                ]),
                _ => {}
            },
            _ => {}
        },
        1 => {
            if c == 0 && l == 0 {
                push(vec![
                    EmeraldForItems(339, 24, 36), // paper
                    EnchantBookForEmeralds,
                    EmeraldForItems(340, 8, 10), // book
                    EmeraldForItem(345, 10, 12), // compass
                    EmeraldForItem(47, 3, 4),    // bookshelf
                    EmeraldForItems(387, 2, 2),  // written_book
                    EmeraldForItem(347, 10, 12), // clock
                    EmeraldForItem(20, -5, -3),  // glass
                    EnchantBookForEmeralds,
                    EnchantBookForEmeralds,
                    EmeraldForItem(421, 20, 22), // name_tag
                ]);
            }
        }
        2 => {
            if c == 0 && l == 0 {
                push(vec![
                    EmeraldForItems(367, 36, 40), // rotten_flesh
                    EmeraldForItem(331, -4, -1),  // redstone
                    EmeraldForItem(381, 7, 11),  // ender_eye
                    EmeraldForItem(384, 3, 11),  // experience_bottle
                ]);
            }
        }
        3 => match c {
            0 => {
                if l == 0 {
                    push(vec![
                        EmeraldForItems(263, 16, 24),
                        EmeraldForItem(306, 4, 6), // iron_helmet
                        EmeraldForItems(265, 7, 9),
                        EmeraldForItem(307, 10, 14), // iron_chestplate
                        EmeraldForItems(264, 3, 4),
                        EnchantedItemForEmeralds(311, 16, 19), // diamond_chestplate
                        EmeraldForItem(305, 5, 7),             // chainmail_boots
                        EmeraldForItem(304, 9, 11),            // chainmail_leggings
                        EmeraldForItem(302, 5, 7),             // chainmail_helmet
                        EmeraldForItem(303, 11, 15),           // chainmail_chestplate
                    ]);
                }
            }
            1 => {
                if l == 0 {
                    push(vec![
                        EmeraldForItems(263, 16, 24),
                        EmeraldForItem(258, 6, 8), // iron_axe
                        EmeraldForItems(265, 7, 9),
                        EnchantedItemForEmeralds(267, 9, 10), // iron_sword
                        EmeraldForItems(264, 3, 4),
                        EnchantedItemForEmeralds(276, 12, 15), // diamond_sword
                        EnchantedItemForEmeralds(279, 9, 12),  // diamond_axe
                    ]);
                }
            }
            2 => {
                if l == 0 {
                    push(vec![
                        EmeraldForItems(263, 16, 24),
                        EnchantedItemForEmeralds(256, 5, 7), // iron_shovel
                        EmeraldForItems(265, 7, 9),
                        EnchantedItemForEmeralds(257, 9, 11), // iron_pickaxe
                        EmeraldForItems(264, 3, 4),
                        EnchantedItemForEmeralds(278, 12, 15), // diamond_pickaxe
                    ]);
                }
            }
            _ => {}
        },
        4 => match c {
            0 => {
                if l == 0 {
                    push(vec![
                        EmeraldForItems(319, 14, 18), // porkchop
                        EmeraldForItems(365, 14, 18), // chicken
                        EmeraldForItems(263, 16, 24),
                        EmeraldForItem(320, -7, -5), // cooked_porkchop
                        EmeraldForItem(366, -8, -6), // cooked_chicken
                    ]);
                }
            }
            1 => {
                if l == 0 {
                    push(vec![
                        EmeraldForItems(334, 9, 12), // leather
                        EmeraldForItem(300, 2, 4),   // leather_leggings
                        EnchantedItemForEmeralds(299, 7, 12), // leather_chestplate
                        EmeraldForItem(329, 8, 10),  // saddle
                    ]);
                }
            }
            _ => {}
        },
        _ => {}
    }
    out
}

// ───────── 창 열기 / 상호작용 ─────────

/// wi.f_() 의 entity.Villager.<세부 직업> 번역 키
pub fn title_key(profession: i32, career: i32) -> &'static str {
    match (profession, career) {
        (0, 1) => "entity.Villager.farmer",
        (0, 2) => "entity.Villager.fisherman",
        (0, 3) => "entity.Villager.shepherd",
        (0, 4) => "entity.Villager.fletcher",
        (1, _) => "entity.Villager.librarian",
        (2, _) => "entity.Villager.cleric",
        (3, 1) => "entity.Villager.armor",
        (3, 2) => "entity.Villager.weapon",
        (3, 3) => "entity.Villager.tool",
        (4, 1) => "entity.Villager.butcher",
        (4, 2) => "entity.Villager.leather",
        _ => "entity.Villager.name",
    }
}

fn villager_index(srv: &Server, eid: i32) -> Option<usize> {
    srv.mobs.list.iter().position(|m| m.eid == eid && m.kind == Kind::Villager)
}

fn trades(m: &Mob) -> Option<&VillagerTrades> {
    match &m.x {
        Extra::More(crate::mob::more::MoreExtra::Villager { trades, .. }) => Some(trades),
        _ => None,
    }
}

fn trades_mut(m: &mut Mob) -> Option<&mut VillagerTrades> {
    match &mut m.x {
        Extra::More(crate::mob::more::MoreExtra::Villager { trades, .. }) => Some(trades),
        _ => None,
    }
}

/// 몹의 거래 상태와 그 몹의 Random 을 같이 (정품 wi.V 와 br 를 함께 고치는 자리)
fn with_trades(m: &mut Mob) -> Option<(&mut VillagerTrades, &mut JRand)> {
    let Mob { rng, x, .. } = m;
    match x {
        Extra::More(crate::mob::more::MoreExtra::Villager { trades, .. }) => Some((trades, rng)),
        _ => None,
    }
}

/// wi.a(wn) interact: 빈손이든 아니든(막대기 제외) 거래 창. 처리했으면 true
pub fn interact(srv: &mut Server, i: usize, target: i32) -> bool {
    let Some(mi) = villager_index(srv, target) else { return false };
    if srv.players[i].spectator() || srv.players[i].dead {
        return false;
    }
    let held = srv.players[i].inv.held_item().cloned();
    // 정품: 손에 막대기(zy.bJ = spawn_egg? bJ 는 spawn_egg) 가 아니고, 살아 있고, 아기가 아니어야
    let is_spawn_egg = held.as_ref().is_some_and(|h| h.id == 383);
    if is_spawn_egg || !srv.mobs.list[mi].alive() || srv.mobs.list[mi].child() {
        return false;
    }
    let profession = match &srv.mobs.list[mi].x {
        Extra::More(crate::mob::more::MoreExtra::Villager { profession, .. }) => *profession,
        _ => 0,
    };
    {
        let m = &mut srv.mobs.list[mi];
        let Some((t, rng)) = with_trades(m) else { return false };
        // wi.b_(wn): br == null 이면 cw()
        if !t.initialized {
            t.roll_or_advance(rng, profession);
        }
        if t.offers.is_empty() {
            // 정품은 offers 가 비어 있으면 창을 열지 않는다
            return true;
        }
    }
    let (career, key) = {
        let t = trades(&srv.mobs.list[mi]).unwrap();
        (t.career, title_key(profession, t.career))
    };
    let _ = career;
    let id = container::open_villager(srv, i, target, key);
    // lf.a(acy): S2D 뒤 MC|TrList (창 번호 + 거래 목록)
    send_offers(srv, i, id, target);
    true
}

fn send_offers(srv: &Server, i: usize, window: u8, merchant: i32) {
    let Some(mi) = villager_index(srv, merchant) else { return };
    let Some(t) = trades(&srv.mobs.list[mi]) else { return };
    let mut o = Out::id(0x3F);
    o.string("MC|TrList");
    o.i32(window as i32);
    write_offers(&mut o, &t.offers);
    srv.players[i].conn.send(o);
}

/// ada.a(em): byte 개수, 각 거래 (buy, sell, buyB 유무+값, 잠김, uses, maxUses)
fn write_offers(o: &mut Out, offers: &[Offer]) {
    o.u8((offers.len() & 0xFF) as u8);
    for r in offers {
        o.slot(Some(&r.buy));
        o.slot(Some(&r.sell));
        o.bool(r.buy_b.is_some());
        if let Some(b) = &r.buy_b {
            o.slot(Some(b));
        }
        o.bool(r.disabled());
        o.i32(r.uses);
        o.i32(r.max_uses);
    }
}

/// C17 MC|TrSel: yb.d(int) — 고른 거래 번호
pub fn on_plugin(srv: &mut Server, i: usize, channel: &str, data: &[u8]) {
    if channel != "MC|TrSel" {
        return;
    }
    let mut b = Buf::new(data);
    let Ok(idx) = b.i32() else { return };
    container::select_trade(srv, i, idx);
}

// ───────── 거래 칸 계산 (ya InventoryMerchant.h / ada.a) ─────────

/// zx.c(zx, zx) areItemStacksEqual (종류·손상값·태그)
fn stack_eq(a: Option<&Item>, b: Option<&Item>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => x.id == y.id && x.damage == y.damage && x.tag == y.tag,
        _ => false,
    }
}

/// ada.a(zx, zx, int) canRecipeBeUsed: 고른 번호가 있으면 그것만, 없으면 처음 맞는 것
pub fn find(offers: &[Offer], slot0: Option<&Item>, slot1: Option<&Item>, sel: i32) -> Option<usize> {
    if sel > 0 && (sel as usize) < offers.len() {
        let k = sel as usize;
        let r = &offers[k];
        let ok = stack_eq(slot0, Some(&r.buy))
            && (slot1.is_none() && r.buy_b.is_none() || r.buy_b.as_ref().is_some_and(|bb| stack_eq(slot1, Some(bb))))
            && slot0.is_some_and(|s| s.count as i32 >= r.buy.count as i32)
            && r.buy_b.as_ref().is_none_or(|bb| slot1.is_some_and(|s| s.count as i32 >= bb.count as i32));
        return ok.then_some(k);
    }
    for (k, r) in offers.iter().enumerate() {
        let ok = stack_eq(slot0, Some(&r.buy))
            && slot0.is_some_and(|s| s.count as i32 >= r.buy.count as i32)
            && (r.buy_b.is_none() && slot1.is_none()
                || r.buy_b.as_ref().is_some_and(|bb| stack_eq(slot1, Some(bb)) && slot1.is_some_and(|s| s.count as i32 >= bb.count as i32)));
        if ok {
            return Some(k);
        }
    }
    None
}

/// ya.h(): 칸 0·1 로 결과 칸을 다시 고른다. 결과가 있으면 Some(거래 번호)
pub fn update(srv: &Server, w: &mut Window) {
    let Some(eid) = w.merchant else {
        w.local[2] = None;
        w.trade_cur = None;
        return;
    };
    let Some(mi) = villager_index(srv, eid) else {
        w.local[2] = None;
        w.trade_cur = None;
        return;
    };
    let Some(t) = trades(&srv.mobs.list[mi]) else { return };
    let a = w.local[0].clone();
    let b = w.local[1].clone();
    let (x, y) = if a.is_none() { (b, None) } else { (a, b) };
    let mut k = find(&t.offers, x.as_ref(), y.as_ref(), w.trade_sel);
    if k.is_none() && y.is_some() {
        k = find(&t.offers, y.as_ref(), x.as_ref(), w.trade_sel);
    }
    match k {
        Some(k) if !t.offers[k].disabled() => {
            w.local[2] = Some(t.offers[k].sell.clone());
            w.trade_cur = Some(k);
        }
        _ => {
            w.local[2] = None;
            w.trade_cur = None;
        }
    }
}

/// yc.a(wn, zx) onPickupFromSlot: 재료를 빼고 useRecipe. 결과를 꺼낸 뒤 부른다
pub fn take(srv: &mut Server, i: usize, w: &mut Window) {
    let Some(k) = w.trade_cur else { return };
    let Some(eid) = w.merchant else { return };
    let Some(mi) = villager_index(srv, eid) else { return };
    let (buy, buy_b) = {
        let Some(t) = trades(&srv.mobs.list[mi]) else { return };
        let Some(r) = t.offers.get(k) else { return };
        (r.buy.clone(), r.buy_b.clone())
    };
    let mut s0 = w.local[0].clone();
    let mut s1 = w.local[1].clone();
    // yc.a(acz, zx, zx): 아이템 종류만 본다 (개수·손상값·태그 안 봄)
    let mut traded = false;
    if s0.as_ref().is_some_and(|x| x.id == buy.id) {
        match &buy_b {
            Some(bb) => {
                if s1.as_ref().is_some_and(|y| y.id == bb.id) {
                    if let Some(x) = &mut s0 {
                        x.count -= buy.count;
                    }
                    if let Some(y) = &mut s1 {
                        y.count -= bb.count;
                    }
                    traded = true;
                }
            }
            None => {
                if s1.is_none() {
                    if let Some(x) = &mut s0 {
                        x.count -= buy.count;
                    }
                    traded = true;
                }
            }
        }
    }
    if traded {
        let uuid = srv.players[i].uuid;
        use_recipe(srv, mi, k, Some(uuid));
        if s0.as_ref().is_some_and(|x| x.count <= 0) {
            s0 = None;
        }
        if s1.as_ref().is_some_and(|x| x.count <= 0) {
            s1 = None;
        }
        w.local[0] = s0;
        w.local[1] = s1;
        update(srv, w);
    }
}

/// wi.a(acz) useRecipe: uses++, 소리, 첫 사용/1/5 이면 재보급 예약 + willing, 에메랄드면 riches,
/// rewardExp 면 경험치 구슬 (3+rand(4), +5)
fn use_recipe(srv: &mut Server, mi: usize, k: usize, buyer: Option<u128>) {
    let (x, y, z) = {
        let m = &srv.mobs.list[mi];
        (m.b.pos.x, m.b.pos.y, m.b.pos.z)
    };
    let xp = {
        let m = &mut srv.mobs.list[mi];
        let Some((t, rng)) = with_trades(m) else { return };
        let Some(r) = t.offers.get_mut(k) else { return };
        r.uses += 1;
        // ---- isrv12b ---- adw? useRecipe → m.? villager_trade (산 사람)
        if let Some(u) = buyer {
            crate::v1122::advance::queue(crate::v1122::advance::Who::Uuid(u), crate::v1122::advance::Ev::Simple("villager_trade"));
        }
        // if (recipe.e() == 1 || rand.nextInt(5) == 0)
        let first = r.uses == 1 || rng.next_int_n(5) == 0;
        // int i = 3 + rand.nextInt(4); ... i += 5;
        let mut xp = 3 + rng.next_int_n(4);
        if first {
            t.resupply_timer = 40;
            t.resupply = true;
            t.willing = true;
            t.last_buyer = buyer;
            xp += 5;
        }
        if r.buy.id == EMERALD {
            t.riches += r.buy.count as i32;
        }
        if r.reward_exp {
            xp
        } else {
            0
        }
    };
    if xp > 0 {
        // pp EntityXPOrb 하나 (값 그대로 — split 하지 않는다)
        crate::xp::spawn_orb(srv, x, y + 0.5, z, xp);
    }
    crate::mob::sound(srv, "mob.villager.yes", x, y, z, 1.0, 1.0);
}

/// 서버 틱: 재보급 (wi.E) — 거래 중이면 멈춘다
pub fn tick(srv: &mut Server) {
    for mi in 0..srv.mobs.list.len() {
        if srv.mobs.list[mi].kind != Kind::Villager {
            continue;
        }
        let eid = srv.mobs.list[mi].eid;
        let profession = match &srv.mobs.list[mi].x {
            Extra::More(crate::mob::more::MoreExtra::Villager { profession, .. }) => *profession,
            _ => 0,
        };
        if container::trading_with(eid) {
            continue;
        }
        let ready = {
            let Some(t) = trades(&srv.mobs.list[mi]) else { continue };
            if t.resupply_timer <= 0 {
                continue;
            }
            t.resupply_timer == 1
        };
        if !ready {
            if let Some(t) = trades_mut(&mut srv.mobs.list[mi]) {
                t.resupply_timer -= 1;
            }
            continue;
        }
        let mut thank = None;
        {
            let m = &mut srv.mobs.list[mi];
            let village = crate::mob::villager::state(m).and_then(|s| s.village);
            let Some((t, rng)) = with_trades(m) else { continue };
            t.resupply_timer = 0;
            if t.resupply {
                // for (acz : br) if (☃.h()) ☃.a(rand.nextInt(6) + rand.nextInt(6) + 2)
                resupply(&mut t.offers, rng);
                t.roll_or_advance(rng, profession);
                t.resupply = false;
                // if (bm != null && bw != null): 상태 14 (초록 입자) + 산 사람 명성 +1
                if let (Some(v), Some(b)) = (village, t.last_buyer) {
                    thank = Some((v, b));
                }
            }
            // this.c(new pf(pe.l.H, 200, 0)) 재생 10초
            crate::mob::effects::add(m, crate::potion::Effect { id: 10, amp: 0, dur: 200, ambient: false, particles: true });
        }
        if let Some((v, buyer)) = thank {
            let mut o = Out::id(0x1A);
            o.i32(eid).i8(14);
            srv.broadcast(o);
            let name = crate::dim::all_players(srv).find(|p| p.uuid == buyer).map(|p| p.name.clone());
            if let (Some(n), Some(v)) = (name, crate::village::get(srv).get_mut(v)) {
                v.add_reputation(&n, 1);
            }
        }
    }
}

// ───────── 저장 (wi.b(dn) / wi.a(dn)) ─────────

pub fn read_nbt(t: &Compound, trades: &mut VillagerTrades) {
    trades.career = t.int("Career") as i32;
    trades.career_level = t.int("CareerLevel") as i32;
    trades.willing = t.boolean("Willing");
    trades.riches = t.int("Riches") as i32;
    if let Some(offers) = t.compound("Offers") {
        trades.initialized = true;
        for r in offers.list("Recipes") {
            let Some(c) = r.compound() else { continue };
            let (Some(buy), Some(sell)) = (c.compound("buy").and_then(Item::from_nbt), c.compound("sell").and_then(Item::from_nbt)) else {
                continue;
            };
            let buy_b = c.compound("buyB").and_then(Item::from_nbt);
            let uses = c.int("uses") as i32;
            let max_uses = if c.has("maxUses") { c.int("maxUses") as i32 } else { 7 };
            let reward_exp = if c.has("rewardExp") { c.boolean("rewardExp") } else { true };
            trades.offers.push(Offer { buy, buy_b, sell, uses, max_uses, reward_exp });
        }
    }
}

pub fn write_nbt(t: &mut Compound, trades: &VillagerTrades) {
    t.set("Riches", Tag::Int(trades.riches));
    t.set("Career", Tag::Int(trades.career));
    t.set("CareerLevel", Tag::Int(trades.career_level));
    t.set("Willing", Tag::Byte(trades.willing as i8));
    if !trades.initialized {
        return;
    }
    let list: Vec<Tag> = trades
        .offers
        .iter()
        .map(|r| {
            let mut c = Compound::new();
            c.set("buy", Tag::Compound(r.buy.to_nbt(None)));
            c.set("sell", Tag::Compound(r.sell.to_nbt(None)));
            if let Some(b) = &r.buy_b {
                c.set("buyB", Tag::Compound(b.to_nbt(None)));
            }
            c.set("uses", Tag::Int(r.uses));
            c.set("maxUses", Tag::Int(r.max_uses));
            c.set("rewardExp", Tag::Byte(r.reward_exp as i8));
            Tag::Compound(c)
        })
        .collect();
    let mut offers = Compound::new();
    offers.set("Recipes", Tag::List(10, list));
    t.set("Offers", Tag::Compound(offers));
}

/// 시험용: 지금 거래 목록
pub fn offers_of(srv: &Server, eid: i32) -> Option<Vec<Offer>> {
    let mi = villager_index(srv, eid)?;
    trades(&srv.mobs.list[mi]).map(|t| t.offers.clone())
}

/// 시험용: 세부 직업·단계
pub fn career_of(srv: &Server, eid: i32) -> Option<(i32, i32)> {
    let mi = villager_index(srv, eid)?;
    trades(&srv.mobs.list[mi]).map(|t| (t.career, t.career_level))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(profession: i32, career: i32, level: i32, seed: i64) -> Vec<Offer> {
        let mut rng = JRand::new(seed);
        table(profession, career, level).into_iter().map(|r| r.build(&mut rng)).collect()
    }

    #[test]
    fn table_ranges_match_vanilla() {
        // wi.bC[0][0][0]: 밀 18..22, 감자 15..19, 당근 15..19, 빵 1→2..4
        let o = build(0, 1, 1, 1);
        assert_eq!(o.len(), 4);
        assert_eq!(o[0].buy.id, 296);
        assert!((18..=22).contains(&(o[0].buy.count as i32)));
        assert_eq!(o[0].sell.id, EMERALD);
        assert_eq!(o[3].buy.id, EMERALD);
        assert_eq!(o[3].buy.count, 1);
        assert!((2..=4).contains(&(o[3].sell.count as i32)));
        assert_eq!(o[3].sell.id, 297);
        assert_eq!(o[0].max_uses, 7);
    }

    #[test]
    fn careers_and_levels() {
        assert_eq!(careers(0), 4);
        assert_eq!(careers(3), 3);
        assert_eq!(careers(4), 2);
        // 사서: 세부 직업 1, 첫 단계 11개
        assert_eq!(build(1, 1, 1, 7).len(), 11);
        // 대장장이: 3 세부 직업 × 10/7/6
        assert_eq!((build(3, 1, 1, 7).len(), build(3, 2, 1, 7).len(), build(3, 3, 1, 7).len()), (10, 7, 6));
        assert!(build(3, 1, 2, 7).is_empty());
        // 농부 세부 직업 4종이 다 나온다
        let mut seen = [false; 5];
        for s in 0..200 {
            let mut rng = JRand::new(s * 1_000_003 + 17);
            let mut t = VillagerTrades::default();
            t.roll_or_advance(&mut rng, 0);
            seen[t.career as usize] = true;
        }
        assert!(seen[1] && seen[2] && seen[3] && seen[4]);
    }

    #[test]
    fn enchant_book_offer_uses_second_buy_slot() {
        // wi.b: 책 1 + 에메랄드 2..64 → 마법 부여된 책 (buy 칸이 책, buyB 가 에메랄드)
        let o = build(1, 1, 1, 11);
        let books: Vec<&Offer> = o.iter().filter(|r| r.sell.id == 403).collect();
        assert!(!books.is_empty());
        for r in books {
            assert_eq!(r.buy.id, 340);
            assert_eq!(r.buy.count, 1);
            let b = r.buy_b.as_ref().expect("buyB 에메랄드");
            assert_eq!(b.id, EMERALD);
            assert!((2..=64).contains(&(b.count as i32)));
            assert!(r.sell.tag.as_ref().is_some_and(|t| t.has("StoredEnchantments")));
        }
    }

    #[test]
    fn find_recipe_and_uses() {
        let mut offers = vec![
            Offer::new(Item::new(296, 20, 0), None, Item::new(EMERALD, 1, 0)),
            Offer::new(Item::new(340, 1, 0), Some(Item::new(EMERALD, 2, 0)), Item::new(403, 1, 0)),
        ];
        assert_eq!(find(&offers, Some(&Item::new(296, 20, 0)), None, 0), Some(0));
        assert_eq!(find(&offers, Some(&Item::new(296, 19, 0)), None, 0), None);
        assert_eq!(find(&offers, Some(&Item::new(340, 1, 0)), Some(&Item::new(EMERALD, 2, 0)), 0), Some(1));
        assert_eq!(find(&offers, Some(&Item::new(340, 1, 0)), None, 0), None);
        // 고른 번호(1)는 그 거래만 본다 (0번은 선택 아님)
        assert_eq!(find(&offers, Some(&Item::new(296, 20, 0)), None, 1), None);
        offers[0].uses = 7;
        assert!(offers[0].disabled());
        assert!(!offers[1].disabled());
    }

    #[test]
    fn resupply_unlocks_by_two_to_twelve() {
        let mut offers = vec![
            Offer { uses: 7, max_uses: 7, ..Offer::new(Item::new(296, 20, 0), None, Item::new(EMERALD, 1, 0)) },
            Offer { uses: 2, max_uses: 7, ..Offer::new(Item::new(287, 18, 0), None, Item::new(EMERALD, 1, 0)) },
        ];
        assert!(offers[0].disabled());
        for seed in 0..50 {
            let mut o = offers.clone();
            let mut rng = JRand::new(seed * 7919 + 3);
            resupply(&mut o, &mut rng);
            assert!((9..=19).contains(&o[0].max_uses), "maxUses {}", o[0].max_uses);
            assert!(!o[0].disabled());
            assert_eq!(o[1].max_uses, 7, "안 잠긴 거래는 그대로");
        }
    }

    #[test]
    fn nbt_round_trip() {
        let mut t = VillagerTrades { career: 2, career_level: 1, willing: true, riches: 5, initialized: true, ..Default::default() };
        t.offers.push(Offer::new(Item::new(287, 18, 0), None, Item::new(EMERALD, 1, 0)));
        t.offers.push(Offer::new(Item::new(EMERALD, 7, 0), None, Item::new(346, 1, 0)));
        let mut c = Compound::new();
        write_nbt(&mut c, &t);
        let mut back = VillagerTrades::default();
        read_nbt(&c, &mut back);
        assert_eq!(back.career, 2);
        assert!(back.willing);
        assert_eq!(back.riches, 5);
        assert_eq!(back.offers, t.offers);
    }
}
