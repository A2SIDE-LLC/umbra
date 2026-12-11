//! 양조대 틱 (정품 akx TileEntityBrewingStand.c update / n canBrew / o brewPotions). 결과 meta 는 potion.rs 의 정품 표.
//! 정품과 다른 점: 병 꽂힘 표시 (afl 블록 상태 has_bottle_0..2 = meta 1·2·4) 는 바꾸지만 미확인 (정품은 flag 2 로 이웃 갱신 없음 — 같음).

use crate::container::tiles::{self, Pos};
use crate::potion;
use crate::proto::Item;
use crate::server::Server;

/// 두 meta 의 효과 목록이 정품 비교 (List 참조 같음 || equals) 로 같은가
fn same(a: i32, b: i32) -> (bool, bool) {
    let (fa, fb) = (potion::effects_of_meta(a), potion::effects_of_meta(b));
    // 정품 aai.e 는 meta 마다 목록을 캐시하므로 "같은 참조" = 같은 meta 이거나 둘 다 null
    let same_ref = a == b || (fa.is_none() && fb.is_none());
    let equals = match (&fa, &fb) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    };
    (same_ref, equals || (fa.is_some() && fb.is_none()))
}

/// akx.n() canBrew
fn can_brew(items: &[Option<Item>]) -> bool {
    let Some(ing) = items[3].as_ref().filter(|x| x.count > 0) else { return false };
    let Some(k) = potion::ingredient(ing) else { return false };
    for s in items.iter().take(3).flatten() {
        if s.id != 373 {
            continue;
        }
        let m = s.damage as i32;
        let n = potion::brew_result(m, k);
        if !potion::is_splash(m) && potion::is_splash(n) {
            return true;
        }
        let (fa, fb) = (potion::effects_of_meta(m), potion::effects_of_meta(n));
        let same_ref = m == n || (fa.is_none() && fb.is_none());
        // (m <= 0 || a != b) && (a == null || !a.equals(b) && b != null) && m != n
        let a_eq_b = matches!((&fa, &fb), (Some(x), Some(y)) if x == y);
        if (m <= 0 || !same_ref) && (fa.is_none() || (!a_eq_b && fb.is_some())) && m != n {
            return true;
        }
    }
    false
}

/// akx.o() brewPotions
fn brew(items: &mut [Option<Item>]) {
    if !can_brew(items) {
        return;
    }
    let ing = items[3].clone().unwrap();
    let k = potion::ingredient(&ing).unwrap();
    for s in items.iter_mut().take(3) {
        let Some(p) = s.as_mut().filter(|p| p.id == 373) else { continue };
        let m = p.damage as i32;
        let n = potion::brew_result(m, k);
        let (same_ref, eq_or_null) = same(m, n);
        let fa = potion::effects_of_meta(m);
        if (m > 0 && same_ref) || (fa.is_some() && eq_or_null) {
            if !potion::is_splash(m) && potion::is_splash(n) {
                p.damage = n as i16;
            }
        } else if m != n {
            p.damage = n as i16;
        }
    }
    // zw.r() hasContainerItem → 용기 (재료 중엔 없음), 아니면 하나 줄임
    match crate::craft::container_item(ing.id) {
        Some(c) => items[3] = Some(c),
        None => {
            let g = items[3].as_mut().unwrap();
            g.count -= 1;
            if g.count <= 0 {
                items[3] = None;
            }
        }
    }
}

pub fn tick(srv: &mut Server, p: Pos) {
    // ---- fix12s-core ---- 1.9 이후 서버는 1.12 avk (연료·종류 이름 조합법)
    if crate::ver::current().v19() {
        return tick12(srv, p);
    }
    let bottles = tiles::with(|t| {
        let b = t.map.get_mut(&p)?;
        if b.brew > 0 {
            b.brew -= 1;
            if b.brew == 0 {
                brew(&mut b.items);
                b.dirty = true;
            } else if !can_brew(&b.items) {
                b.brew = 0;
                b.dirty = true;
            } else if b.items[3].as_ref().map(|x| x.id) != Some(b.brew_item) {
                b.brew = 0;
                b.dirty = true;
            }
        } else if can_brew(&b.items) {
            b.brew = 400;
            b.brew_item = b.items[3].as_ref().unwrap().id;
            b.dirty = true;
        }
        // akx.m(): 칸 0..2 에 물약이 있나
        Some((0..3).map(|k| b.items[k].is_some()).collect::<Vec<_>>())
    });
    let Some(bottles) = bottles else { return };
    let st = srv.world.get(p.0, p.1, p.2);
    if st >> 4 != 117 {
        return;
    }
    let meta = bottles.iter().enumerate().fold(0u16, |m, (k, &b)| if b { m | (1 << k) } else { m });
    if st & 7 != meta {
        crate::tick::set_block(srv, p.0, p.1, p.2, (117 << 4) | (st & 8) | meta);
    }
}

// ───────── ---- fix12s-core ---- 1.9~1.12 양조대 (audit712 #6) ─────────
// 정품 1.12.2 avk TileEntityBrewingStand (5칸: 0..2 병 · 3 재료 · 4 연료, `Fuel` byte, 창 값 0 BrewTime · 1 Fuel)
// · akh PotionHelper (조합법을 물약 종류 이름으로 — 1.8 의 손상값 비트 셈 대신) · afu ContainerBrewingStand.
// isrv 속 물약은 1.8.9 손상값이라, 종류는 와이어와 같은 정품 DataFixer 표(v1122::item::to_1122 / to_189)로 이름 ↔ 손상값을 바꿔 본다.
// 잔류 물약(441)은 1.8 에 없어 `Potion` 태그를 그대로 들고 다닌다.

/// 1.12 아이템 번호 (1.8.9 번호와 같은 자리)
pub const POTION: i16 = 373;
pub const SPLASH: i16 = 438;
pub const LINGERING: i16 = 441;
pub const GLASS_BOTTLE: i16 = 374;
pub const BLAZE_POWDER: i16 = 377;
const DRAGON_BREATH: i16 = 437;

/// akq: (아이템, 손상값 — None = 32767 아무거나)
type Ing = (i16, Option<i16>);
const fn any(id: i16) -> Ing {
    (id, None)
}

/// akh.a() 의 종류 섞기 (입력 종류, 재료, 결과 종류) — 정품 등록 순서 그대로
/// air: bT 382 반짝이는 수박 · bE 370 가스트 눈물 · bz 414 토끼발 · bO 377 블레이즈 가루 · bM 375 거미 눈 · bg 353 설탕 · bP 378 마그마 크림
///      bb 348 발광석 가루 · aF 331 레드스톤 · bG 372 네더 사마귀 · ch 396 황금 당근 · bN 376 발효된 거미 눈 · bc 349:3 복어
const MIXES: &[(&str, Ing, &str)] = &[
    ("water", any(382), "mundane"),
    ("water", any(370), "mundane"),
    ("water", any(414), "mundane"),
    ("water", any(377), "mundane"),
    ("water", any(375), "mundane"),
    ("water", any(353), "mundane"),
    ("water", any(378), "mundane"),
    ("water", any(348), "thick"),
    ("water", any(331), "mundane"),
    ("water", any(372), "awkward"),
    ("awkward", any(396), "night_vision"),
    ("night_vision", any(331), "long_night_vision"),
    ("night_vision", any(376), "invisibility"),
    ("long_night_vision", any(376), "long_invisibility"),
    ("invisibility", any(331), "long_invisibility"),
    ("awkward", any(378), "fire_resistance"),
    ("fire_resistance", any(331), "long_fire_resistance"),
    ("awkward", any(414), "leaping"),
    ("leaping", any(331), "long_leaping"),
    ("leaping", any(348), "strong_leaping"),
    ("leaping", any(376), "slowness"),
    ("long_leaping", any(376), "long_slowness"),
    ("slowness", any(331), "long_slowness"),
    ("swiftness", any(376), "slowness"),
    ("long_swiftness", any(376), "long_slowness"),
    ("awkward", any(353), "swiftness"),
    ("swiftness", any(331), "long_swiftness"),
    ("swiftness", any(348), "strong_swiftness"),
    ("awkward", (349, Some(3)), "water_breathing"),
    ("water_breathing", any(331), "long_water_breathing"),
    ("awkward", any(382), "healing"),
    ("healing", any(348), "strong_healing"),
    ("healing", any(376), "harming"),
    ("strong_healing", any(376), "strong_harming"),
    ("harming", any(348), "strong_harming"),
    ("poison", any(376), "harming"),
    ("long_poison", any(376), "harming"),
    ("strong_poison", any(376), "strong_harming"),
    ("awkward", any(375), "poison"),
    ("poison", any(331), "long_poison"),
    ("poison", any(348), "strong_poison"),
    ("awkward", any(370), "regeneration"),
    ("regeneration", any(331), "long_regeneration"),
    ("regeneration", any(348), "strong_regeneration"),
    ("awkward", any(377), "strength"),
    ("strength", any(331), "long_strength"),
    ("strength", any(348), "strong_strength"),
    ("water", any(376), "weakness"),
    ("weakness", any(331), "long_weakness"),
];

/// akh.a() 의 아이템 바꾸기 (입력 아이템, 재료, 결과 아이템): 물약+화약 → 투척, 투척+드래곤 숨 → 잔류
const CONVERSIONS: &[(i16, Ing, i16)] = &[(POTION, any(289), SPLASH), (SPLASH, any(DRAGON_BREATH), LINGERING)];

fn ing_match(g: Ing, it: &Item) -> bool {
    it.id == g.0 && g.1.is_none_or(|d| d == it.damage)
}

/// 1.12 꼴 (아이템 번호 373/438/441, 종류 이름 — 태그 없으면 aki.d 의 "empty")
fn kind12(it: &Item) -> (i16, String) {
    let i12 = if it.id == POTION { crate::v1122::item::to_1122(it) } else { it.clone() };
    let name = i12.tag.as_ref().map(|t| t.str("Potion").trim_start_matches("minecraft:").to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "empty".into());
    (i12.id, name)
}

/// aki.a(new aip(item), 종류) → isrv 속 꼴 (373 손상값 / 441 태그)
fn make12(id: i16, name: &str) -> Item {
    let mut tag = crate::nbt::Compound::new();
    tag.set("Potion", crate::nbt::Tag::Str(format!("minecraft:{name}")));
    let it = Item { id, count: 1, damage: 0, tag: Some(tag) };
    if id == LINGERING { it } else { crate::v1122::item::to_189(&it) }
}

/// akh.a(aip) isReagent — 양조대 재료 칸(3)에 들어가나
pub fn is_reagent12(it: &Item) -> bool {
    CONVERSIONS.iter().any(|c| ing_match(c.1, it)) || MIXES.iter().any(|m| ing_match(m.1, it))
}

/// akh.d predicate: 물약·투척·잔류
fn is_potion_item(id: i16) -> bool {
    matches!(id, POTION | SPLASH | LINGERING)
}

/// akh.a(aip 병, aip 재료) hasConversions
fn has_conversion(bottle: &Item, reagent: &Item) -> bool {
    if !is_potion_item(bottle.id) {
        return false;
    }
    let (id, name) = kind12(bottle);
    CONVERSIONS.iter().any(|c| c.0 == id && ing_match(c.1, reagent)) || MIXES.iter().any(|m| m.0 == name && ing_match(m.1, reagent))
}

/// akh.d(aip 재료, aip 병) doReaction
pub fn react12(reagent: &Item, bottle: &Item) -> Item {
    let (id, name) = kind12(bottle);
    if let Some(c) = CONVERSIONS.iter().find(|c| c.0 == id && ing_match(c.1, reagent)) {
        return make12(c.2, &name);
    }
    if let Some(m) = MIXES.iter().find(|m| m.0 == name && ing_match(m.1, reagent)) {
        return make12(id, m.2);
    }
    bottle.clone()
}

/// avk.b(int, aip) isItemValidForSlot (호퍼): 3 재료 · 4 블레이즈 가루 · 0..2 물약·병 (그 칸이 비었을 때)
pub fn valid12(k: usize, it: &Item, slot_empty: bool) -> bool {
    match k {
        3 => is_reagent12(it),
        4 => it.id == BLAZE_POWDER,
        _ => matches!(it.id, POTION | SPLASH | LINGERING | GLASS_BOTTLE) && slot_empty,
    }
}

/// avk.o() canBrew
fn can_brew12(items: &[Option<Item>]) -> bool {
    let Some(r) = items[3].as_ref().filter(|x| x.count > 0) else { return false };
    if !is_reagent12(r) {
        return false;
    }
    items.iter().take(3).flatten().any(|b| has_conversion(b, r))
}

/// avk.p() brewPotions. 돌려주는 값 = 재료 칸이 넘쳐 떨굴 용기 (용기 있는 재료가 남았을 때)
fn brew12(items: &mut [Option<Item>]) -> Option<Item> {
    let r = items[3].clone()?;
    for k in 0..3 {
        if let Some(b) = items[k].as_ref() {
            items[k] = Some(react12(&r, b));
        }
    }
    let mut r = r;
    r.count -= 1;
    // ain.r() hasContainerItem: 1.12 드래곤 숨(437)은 유리병을 남긴다 (ain 783줄 `.b(유리병)`)
    let container = (r.id == DRAGON_BREATH).then(|| Item::new(GLASS_BOTTLE, 1, 0));
    let mut drop = None;
    if let Some(c) = container {
        if r.count <= 0 {
            items[3] = Some(c);
            return None;
        }
        drop = Some(c);
    }
    items[3] = (r.count > 0).then_some(r);
    drop
}

/// 1.12 avk.e update
fn tick12(srv: &mut Server, p: Pos) {
    let res = tiles::with(|t| {
        let b = t.map.get_mut(&p)?;
        if b.items.len() < 5 {
            b.items.resize(5, None);
        }
        // 연료: 다 쓰면 블레이즈 가루 하나로 20
        if b.fuel <= 0 && b.items[4].as_ref().is_some_and(|x| x.id == BLAZE_POWDER) {
            b.fuel = 20;
            let f = b.items[4].as_mut().unwrap();
            f.count -= 1;
            if f.count <= 0 {
                b.items[4] = None;
            }
            b.dirty = true;
        }
        let can = can_brew12(&b.items);
        let mut done = None;
        let mut brewed = false;
        if b.brew > 0 {
            b.brew -= 1;
            if b.brew == 0 && can {
                done = brew12(&mut b.items);
                brewed = true;
                b.dirty = true;
            } else if !can {
                b.brew = 0;
                b.dirty = true;
            } else if b.items[3].as_ref().map(|x| x.id) != Some(b.brew_item) {
                b.brew = 0;
                b.dirty = true;
            }
        } else if can && b.fuel > 0 {
            b.fuel -= 1;
            b.brew = 400;
            b.brew_item = b.items[3].as_ref().unwrap().id;
            b.dirty = true;
        }
        // avk.n(): 칸 0..2 가 비지 않았나
        let bottles: Vec<bool> = (0..3).map(|k| b.items[k].is_some()).collect();
        Some((bottles, done, brewed))
    });
    let Some((bottles, drop, brewed)) = res else { return };
    if let Some(it) = drop {
        // ty.a(amu, double, double, double, aip) InventoryHelper.spawnItemStack — 칸 모서리 좌표 그대로
        crate::entity::spawn_item(srv, p.0 as f64 + 0.5, p.1 as f64 + 0.5, p.2 as f64 + 0.5, it, true);
    }
    if brewed {
        // amu.b(1035, et, 0) playEvent: block.brewing_stand.brew (1.8 엔 없는 번호 — v1122 wire effect_id 는 그대로 넘긴다)
        let mut o = crate::proto::Out::id(0x28);
        o.i32(1035).pos(p.0, p.1, p.2).i32(0).bool(false);
        let (cx, cy, cz) = (p.0 as f64, p.1 as f64, p.2 as f64);
        for pl in &srv.players {
            if pl.joined && (pl.x - cx).powi(2) + (pl.y - cy).powi(2) + (pl.z - cz).powi(2) < 64.0 * 64.0 {
                pl.conn.send_raw(o.0.clone());
            }
        }
    }
    let st = srv.world.get(p.0, p.1, p.2);
    if st >> 4 != 117 {
        return;
    }
    let meta = bottles.iter().enumerate().fold(0u16, |m, (k, &b)| if b { m | (1 << k) } else { m });
    if st & 7 != meta {
        crate::tick::set_block(srv, p.0, p.1, p.2, (117 << 4) | (st & 8) | meta);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container::tiles;

    fn srv12(tag: &str) -> Server {
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut s = crate::randtick::tests::overworld(tag);
        s.props.ver = crate::ver::SrvVer::V1_12_2;
        s
    }

    fn put(s: &mut Server, items: &[(usize, Item)]) -> Pos {
        let p = (3, 4, 3);
        crate::tick::set_block(s, p.0, p.1, p.2, 117 << 4);
        assert_eq!(tiles::ensure(s, p), Some(tiles::TKind::Brewing));
        for (k, it) in items {
            tiles::set(p, *k, Some(it.clone()));
        }
        p
    }

    fn run(s: &mut Server, p: Pos, n: usize) {
        for _ in 0..n {
            tick(s, p);
        }
    }

    #[test]
    fn v12_needs_blaze_fuel_and_uses_type_recipes() {
        let mut s = srv12("brew12-fuel");
        // 연료 없음 → 안 끓음
        let p = put(&mut s, &[(0, Item::new(373, 1, 0)), (3, Item::new(372, 2, 0))]);
        assert_eq!(tiles::with(|t| t.map[&p].items.len()), 5, "1.12 양조대 5칸");
        run(&mut s, p, 450);
        assert_eq!(tiles::get(p, 0), Some(Item::new(373, 1, 0)), "연료 없으면 그대로");
        // 블레이즈 가루 하나 → 연료 20, 400틱 뒤 이상한 물약(awkward = 16)
        tiles::set(p, 4, Some(Item::new(BLAZE_POWDER, 1, 0)));
        run(&mut s, p, 1);
        assert_eq!(tiles::with(|t| (t.map[&p].fuel, t.map[&p].brew)), (19, 400));
        assert_eq!(tiles::get(p, 4), None, "가루 하나 씀");
        run(&mut s, p, 400);
        assert_eq!(tiles::get(p, 0).map(|x| x.damage), Some(16), "물 + 네더 사마귀 → awkward");
        assert_eq!(tiles::get(p, 3).map(|x| x.count), Some(1));
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    }

    #[test]
    fn v12_splash_and_lingering_conversion() {
        let mut s = srv12("brew12-conv");
        let heal = make12(POTION, "healing");
        assert_eq!(heal.damage, 8197);
        let p = put(&mut s, &[(0, heal), (3, Item::new(289, 1, 0)), (4, Item::new(BLAZE_POWDER, 1, 0))]);
        run(&mut s, p, 402);
        let sp = tiles::get(p, 0).unwrap();
        assert_eq!((sp.id, sp.damage), (373, 5 | 16384), "화약 → 투척 치유 (isrv 속 꼴)");
        assert_eq!(kind12(&sp), (SPLASH, "healing".to_string()));
        // 투척 + 드래곤 숨 → 잔류, 재료 칸엔 유리병
        tiles::set(p, 3, Some(Item::new(437, 1, 0)));
        run(&mut s, p, 402);
        let l = tiles::get(p, 0).unwrap();
        assert_eq!(kind12(&l), (LINGERING, "healing".to_string()));
        assert_eq!(tiles::get(p, 3), Some(Item::new(GLASS_BOTTLE, 1, 0)));
        // 유리병은 재료가 아니다 → 더 안 끓음
        assert!(!is_reagent12(&Item::new(GLASS_BOTTLE, 1, 0)));
        assert!(is_reagent12(&Item::new(349, 1, 3)) && !is_reagent12(&Item::new(349, 1, 0)), "복어만");
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    }

    #[test]
    fn v189_unchanged_four_slots() {
        let mut s = crate::randtick::tests::overworld("brew189");
        let p = put(&mut s, &[(0, Item::new(373, 1, 0)), (3, Item::new(372, 1, 0))]);
        assert_eq!(tiles::with(|t| t.map[&p].items.len()), 4);
        run(&mut s, p, 401);
        assert_eq!(tiles::get(p, 0).map(|x| x.damage), Some(16), "1.8.9 는 연료 없이");
    }
}
