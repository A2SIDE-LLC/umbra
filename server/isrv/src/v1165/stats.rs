//! ---- s1165b ---- 통계 패킷 ot ClientboundAwardStatsPacket (varint 수, (varint 분류, varint 통계, varint 값)…).
//! 정품 1.16.5 는 접속 때·통계가 바뀔 때 보내지 않고 **클라가 물을 때만**(sf ServerboundClientCommandPacket REQUEST_STATS →
//! acu ServerStatsCounter.a(aah) sendStats) 보낸다. isrv 는 1.8 이름(`stat.walkOneCm`·`stat.mineBlock.minecraft.stone` …)으로 세므로
//! 여기서 1.16 번호로 옮긴다.
//! - 분류 = 등록 stat_type 차례 (aea Stats): mined 0 · crafted 1 · used 2 · broken 3 · picked_up 4 · dropped 5 · killed 6 · killed_by 7 · custom 8
//! - custom 통계 번호 = aea 의 a("…") 등록 차례 (CUSTOM 아래 표)
//! - 1.13 에서 이름이 바뀐 것: swimOneCm → walk_on_water_one_cm, diveOneCm → walk_under_water_one_cm, cakeSlicesEaten → eat_cake_slice …
//!   1.16 에 없는 것(junkFished·treasureFished·achievement.*·exploreAllBiomes)은 뺀다

use std::collections::BTreeMap;

/// aea Stats 등록 차례 (custom_stat 레지스트리 번호)
pub const CUSTOM: &[&str] = &[
    "leave_game", "play_one_minute", "time_since_death", "time_since_rest", "sneak_time", "walk_one_cm", "crouch_one_cm", "sprint_one_cm",
    "walk_on_water_one_cm", "fall_one_cm", "climb_one_cm", "fly_one_cm", "walk_under_water_one_cm", "minecart_one_cm", "boat_one_cm", "pig_one_cm",
    "horse_one_cm", "aviate_one_cm", "swim_one_cm", "strider_one_cm", "jump", "drop", "damage_dealt", "damage_dealt_absorbed", "damage_dealt_resisted",
    "damage_taken", "damage_blocked_by_shield", "damage_absorbed", "damage_resisted", "deaths", "mob_kills", "animals_bred", "player_kills", "fish_caught",
    "talked_to_villager", "traded_with_villager", "eat_cake_slice", "fill_cauldron", "use_cauldron", "clean_armor", "clean_banner", "clean_shulker_box",
    "interact_with_brewingstand", "interact_with_beacon", "inspect_dropper", "inspect_hopper", "inspect_dispenser", "play_noteblock", "tune_noteblock",
    "pot_flower", "trigger_trapped_chest", "open_enderchest", "enchant_item", "play_record", "interact_with_furnace", "interact_with_crafting_table",
    "open_chest", "sleep_in_bed", "open_shulker_box", "open_barrel", "interact_with_blast_furnace", "interact_with_smoker", "interact_with_lectern",
    "interact_with_campfire", "interact_with_cartography_table", "interact_with_loom", "interact_with_stonecutter", "bell_ring", "raid_trigger", "raid_win",
    "interact_with_anvil", "interact_with_grindstone", "target_hit", "interact_with_smithing_table",
];

/// 1.8/1.12 일반 통계 이름(stat. 뒤) → 1.16 custom 이름
fn custom16(n: &str) -> Option<&'static str> {
    Some(match n {
        "swimOneCm" => "walk_on_water_one_cm",
        "diveOneCm" => "walk_under_water_one_cm",
        "cakeSlicesEaten" => "eat_cake_slice",
        "cauldronFilled" => "fill_cauldron",
        "cauldronUsed" => "use_cauldron",
        "armorCleaned" => "clean_armor",
        "bannerCleaned" => "clean_banner",
        "brewingstandInteraction" => "interact_with_brewingstand",
        "beaconInteraction" => "interact_with_beacon",
        "dropperInspected" => "inspect_dropper",
        "hopperInspected" => "inspect_hopper",
        "dispenserInspected" => "inspect_dispenser",
        "noteblockPlayed" => "play_noteblock",
        "noteblockTuned" => "tune_noteblock",
        "flowerPotted" => "pot_flower",
        "trappedChestTriggered" => "trigger_trapped_chest",
        "enderchestOpened" => "open_enderchest",
        "itemEnchanted" => "enchant_item",
        "recordPlayed" => "play_record",
        "furnaceInteraction" => "interact_with_furnace",
        "craftingTableInteraction" => "interact_with_crafting_table",
        "chestOpened" => "open_chest",
        "shulkerBoxOpened" => "open_shulker_box",
        "aviateOneCm" => "aviate_one_cm",
        _ => {
            // 나머지는 낙타 → 뱀 (walkOneCm → walk_one_cm, sleepInBed → sleep_in_bed …)
            let mut s = String::new();
            for c in n.chars() {
                if c.is_ascii_uppercase() {
                    s.push('_');
                    s.push(c.to_ascii_lowercase());
                } else {
                    s.push(c);
                }
            }
            return CUSTOM.iter().find(|x| **x == s).copied();
        }
    })
}

/// isrv 통계 이름 하나 → (분류, 통계 번호)
pub fn stat16(k: &str) -> Option<(i32, i32)> {
    let rest = k.strip_prefix("stat.")?;
    let item = |n: &str| -> Option<i32> {
        let it = crate::block::item_by_name(n)?;
        super::tables::item16(it.id as i16, 0)
    };
    let block = |n: &str| -> Option<i32> {
        let it = crate::block::item_by_name(n)?;
        (it.block > 0).then(|| super::tables::block_reg16(it.block))
    };
    let ent = |n: &str| -> Option<i32> {
        let full = super::chat::ent_name16(n);
        super::tables::ent16(full.strip_prefix("minecraft:").unwrap_or(&full))
    };
    let (cat, id) = if let Some(n) = rest.strip_prefix("mineBlock.minecraft.") {
        (0, block(n)?)
    } else if let Some(n) = rest.strip_prefix("craftItem.minecraft.") {
        (1, item(n)?)
    } else if let Some(n) = rest.strip_prefix("useItem.minecraft.") {
        (2, item(n)?)
    } else if let Some(n) = rest.strip_prefix("breakItem.minecraft.") {
        (3, item(n)?)
    } else if let Some(n) = rest.strip_prefix("pickup.minecraft.") {
        (4, item(n)?)
    } else if let Some(n) = rest.strip_prefix("drop.minecraft.") {
        (5, item(n)?)
    } else if let Some(n) = rest.strip_prefix("killEntity.") {
        (6, ent(n)?)
    } else if let Some(n) = rest.strip_prefix("entityKilledBy.") {
        (7, ent(n)?)
    } else {
        let c = custom16(rest)?;
        (8, CUSTOM.iter().position(|x| *x == c)? as i32)
    };
    Some((cat, id))
}

/// 1.16 ot 본문 (id 0x06 포함)
pub fn packet(stats: &BTreeMap<String, i32>) -> crate::proto::Out {
    let v: Vec<(i32, i32, i32)> = stats.iter().filter_map(|(k, n)| stat16(k).map(|(c, s)| (c, s, *n))).collect();
    let mut o = crate::proto::Out::id(0x06);
    o.varint(v.len() as i32);
    for (c, s, n) in v {
        o.varint(c).varint(s).varint(n);
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(stat16("stat.walkOneCm"), Some((8, 5)));
        assert_eq!(stat16("stat.swimOneCm"), Some((8, 8)));
        assert_eq!(stat16("stat.jump"), Some((8, 20)));
        assert_eq!(stat16("stat.leaveGame"), Some((8, 0)));
        assert_eq!(stat16("stat.junkFished"), None);
        assert_eq!(stat16("achievement.openInventory"), None);
        assert_eq!(stat16("stat.mineBlock.minecraft.stone"), Some((0, 1)), "1.16 블록 stone = 1");
        assert_eq!(stat16("stat.killEntity.Zombie").map(|x| x.0), Some(6));
        assert_eq!(stat16("stat.useItem.minecraft.diamond_sword"), Some((2, 603)));
        assert_eq!(CUSTOM.len(), 74);
    }
}
