//! 아이템 형식 차이 (와이어에서 양쪽으로). isrv 는 1.8.9 아이템(손상값 물약)을 들고, 1.12.2 클라는 1.9 형식을 본다.
//! 물약: 정품 1.12.2 DataFixer `ta` (PotionItems, 판 102) 를 그대로 — 손상값 & 127 → `Potion` 이름 표,
//! 비트 16384 면 `minecraft:splash_potion`(438), 손상값은 0. 받을 때는 그 반대 (이름이 처음 나오는 칸 + 8192/16384).

use crate::nbt::{Compound, Tag};
use crate::proto::Item;

/// ta.a[] 128 칸 그대로 (정품 1.12.2 서버 ta.java 에서 옮김, null = None → "minecraft:water")
const POTIONS: [Option<&str>; 128] = [Some("water"), Some("regeneration"), Some("swiftness"), Some("fire_resistance"), Some("poison"), Some("healing"), Some("night_vision"), None, Some("weakness"), Some("strength"), Some("slowness"), Some("leaping"), Some("harming"), Some("water_breathing"), Some("invisibility"), None, Some("awkward"), Some("regeneration"), Some("swiftness"), Some("fire_resistance"), Some("poison"), Some("healing"), Some("night_vision"), None, Some("weakness"), Some("strength"), Some("slowness"), Some("leaping"), Some("harming"), Some("water_breathing"), Some("invisibility"), None, Some("thick"), Some("strong_regeneration"), Some("strong_swiftness"), Some("fire_resistance"), Some("strong_poison"), Some("strong_healing"), Some("night_vision"), None, Some("weakness"), Some("strong_strength"), Some("slowness"), Some("strong_leaping"), Some("strong_harming"), Some("water_breathing"), Some("invisibility"), None, None, Some("strong_regeneration"), Some("strong_swiftness"), Some("fire_resistance"), Some("strong_poison"), Some("strong_healing"), Some("night_vision"), None, Some("weakness"), Some("strong_strength"), Some("slowness"), Some("strong_leaping"), Some("strong_harming"), Some("water_breathing"), Some("invisibility"), None, Some("mundane"), Some("long_regeneration"), Some("long_swiftness"), Some("long_fire_resistance"), Some("long_poison"), Some("healing"), Some("long_night_vision"), None, Some("long_weakness"), Some("long_strength"), Some("long_slowness"), Some("long_leaping"), Some("harming"), Some("long_water_breathing"), Some("long_invisibility"), None, Some("awkward"), Some("long_regeneration"), Some("long_swiftness"), Some("long_fire_resistance"), Some("long_poison"), Some("healing"), Some("long_night_vision"), None, Some("long_weakness"), Some("long_strength"), Some("long_slowness"), Some("long_leaping"), Some("harming"), Some("long_water_breathing"), Some("long_invisibility"), None, Some("thick"), Some("regeneration"), Some("swiftness"), Some("long_fire_resistance"), Some("poison"), Some("strong_healing"), Some("long_night_vision"), None, Some("long_weakness"), Some("strength"), Some("long_slowness"), Some("leaping"), Some("strong_harming"), Some("long_water_breathing"), Some("long_invisibility"), None, None, Some("regeneration"), Some("swiftness"), Some("long_fire_resistance"), Some("poison"), Some("strong_healing"), Some("long_night_vision"), None, Some("long_weakness"), Some("strength"), Some("long_slowness"), Some("leaping"), Some("strong_harming"), Some("long_water_breathing"), Some("long_invisibility"), None];

fn potion_name(d: usize) -> Option<&'static str> {
    POTIONS[d & 127]
}

/// 1.8.9 → 1.12.2 (보낼 때)
pub fn to_1122(it: &Item) -> Item {
    // ---- isrv12b ---- 생성 알: 손상값(vi 번호) → EntityTag.id (정품 1.12 DataFixer ti SpawnEggNames 판 105)
    if it.id == 383 {
        let Some(name) = super::names::num_name(it.damage as i32) else { return it.clone() };
        let mut tag = it.tag.clone().unwrap_or_else(Compound::new);
        let mut et = tag.compound("EntityTag").cloned().unwrap_or_else(Compound::new);
        et.set("id", Tag::Str(format!("minecraft:{name}")));
        tag.set("EntityTag", Tag::Compound(et));
        return Item { id: 383, count: it.count, damage: 0, tag: Some(tag) };
    }
    if it.id != 373 {
        return it.clone();
    }
    let d = it.damage as u16 as usize;
    let mut tag = it.tag.clone().unwrap_or_else(Compound::new);
    if !tag.has("Potion") {
        let name = potion_name(d & 127).unwrap_or("water");
        tag.set("Potion", Tag::Str(format!("minecraft:{name}")));
    }
    let id = if d & 16384 == 16384 { 438 } else { 373 };
    Item { id, count: it.count, damage: 0, tag: Some(tag) }
}

/// 1.12.2 → 1.8.9 (받을 때). 물약 이름이 처음 나오는 칸 + 마실 수 있음(8192)/투척(16384)
pub fn to_189(it: &Item) -> Item {
    // ---- isrv12b ---- 생성 알: EntityTag.id → 손상값 (id 칸만 지우고 나머지 EntityTag 는 남김)
    if it.id == 383 {
        let Some(t) = &it.tag else { return it.clone() };
        let Some(n) = t.compound("EntityTag").and_then(|e| super::names::name_num(e.str("id"))) else { return it.clone() };
        let mut tag = t.clone();
        if let Some(Tag::Compound(e)) = tag.get_mut("EntityTag") {
            e.remove("id");
            if e.0.is_empty() {
                tag.remove("EntityTag");
            }
        }
        let tag = Some(tag).filter(|t| !t.0.is_empty());
        return Item { id: 383, count: it.count, damage: n as i16, tag };
    }
    if it.id != 373 && it.id != 438 {
        return it.clone();
    }
    let splash = it.id == 438;
    let name = it.tag.as_ref().map(|t| t.str("Potion").trim_start_matches("minecraft:").to_string()).unwrap_or_default();
    let mut tag = it.tag.clone();
    if let Some(t) = &mut tag {
        t.remove("Potion");
    }
    let tag = tag.filter(|t| !t.0.is_empty());
    let base = (0..128).find(|&d| potion_name(d) == Some(name.as_str())).unwrap_or(0) as i16;
    let damage = match base {
        0 => if splash { 16384 } else { 0 },
        16 | 32 | 64 => base | if splash { 16384 } else { 0 },
        b => b | if splash { 16384 } else { 8192 },
    };
    Item { id: 373, count: it.count, damage, tag }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ta_table() {
        // ta.a[] 몇 칸을 정품 표와 그대로 대조
        let want = [(0, Some("water")), (1, Some("regeneration")), (7, None), (16, Some("awkward")), (32, Some("thick")), (33, Some("strong_regeneration")), (35, Some("fire_resistance")), (37, Some("strong_healing")), (48, None), (64, Some("mundane")), (65, Some("long_regeneration")), (69, Some("healing")), (76, Some("harming")), (97, Some("regeneration")), (99, Some("long_fire_resistance")), (101, Some("strong_healing")), (105, Some("strength")), (108, Some("strong_harming")), (112, None), (117, Some("strong_healing")), (126, Some("long_invisibility")), (127, None)];
        for (d, w) in want {
            assert_eq!(potion_name(d), w, "칸 {d}");
        }
    }
    #[test]
    fn potion_both_ways() {
        let splash_heal = Item::new(373, 1, 16421); // 16384 + 37 (투척 치유 II)
        let n = to_1122(&splash_heal);
        assert_eq!((n.id, n.damage), (438, 0));
        assert_eq!(n.tag.as_ref().unwrap().str("Potion"), "minecraft:strong_healing");
        let back = to_189(&n);
        assert_eq!(back.damage, 16384 | 37);
        assert_eq!(back.tag, None);
        let regen = to_189(&to_1122(&Item::new(373, 1, 8193)));
        assert_eq!(regen.damage, 8193);
        assert_eq!(to_1122(&Item::new(276, 1, 0)), Item::new(276, 1, 0));
    }
    #[test]
    fn spawn_egg_both_ways() {
        let e = to_1122(&Item::new(383, 1, 69));
        assert_eq!((e.id, e.damage), (383, 0));
        assert_eq!(e.tag.as_ref().unwrap().compound("EntityTag").unwrap().str("id"), "minecraft:shulker");
        assert_eq!(to_189(&e), Item::new(383, 1, 69));
        let h = to_189(&to_1122(&Item::new(383, 2, 23)));
        assert_eq!((h.count, h.damage, h.tag.is_none()), (2, 23, true));
    }
}

// ───────── 1.12.2 에만 있는 아이템 (1.8.9 서버에서는 없는 번호 그대로) ─────────

/// 이 스레드의 서버가 1.12.2 인가 (버전 사슬 `ver::current()` — server::start_inner 가 적재·서버 두 스레드에 맞춤)
pub fn on() -> bool {
    crate::ver::current() == crate::ver::SrvVer::V1_12_2
}

/// 1.8.9 표에 없는 1.12.2 아이템 (방패 442·겉날개 443·토템 449 … 블록 아이템 198..=255) — 표는 v1122/tables.rs ITEMS12
/// (정품 ain.g 등록: 번호·이름·겹치기·내구도, tools/isrv-gen-1122.py)
/// block::item 이 1.8.9 표에서 못 찾았을 때 (1.12.2 서버만)
pub fn row(id: i32) -> Option<&'static crate::block::ItemRow> {
    if !on() {
        return None;
    }
    super::blocks::item_row(id)
}
pub fn row_by_name(n: &str) -> Option<&'static crate::block::ItemRow> {
    if !on() {
        return None;
    }
    super::blocks::item_by_name(n)
}
