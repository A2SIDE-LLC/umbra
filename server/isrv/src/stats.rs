//! 플레이어 통계·업적 파일 (정품 mv ServerStatisticsManager extends nb StatFileWriter).
//! 정품은 세계 폴더 `stats/<uuid>.json` 에 `{"stat.jump": 3, "achievement.openInventory": 1}` 모양으로 쓴다.
//! 여기서는 그 파일을 읽고 쓰고, `na(StatList)` 의 통계 이름표(탭완성·/achievement 조회)와
//! 표시 이름(`mw.j()` = "[…]")을 만든다.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub fn path(dir: &Path, uuid: u128) -> PathBuf {
    dir.join("stats").join(format!("{}.json", crate::level::uuid_string(uuid)))
}

pub fn load(dir: &Path, uuid: u128) -> BTreeMap<String, i32> {
    crate::fileio::wait();
    let mut m = BTreeMap::new();
    let Ok(s) = std::fs::read_to_string(path(dir, uuid)) else { return m };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) else { return m };
    let Some(o) = v.as_object() else { return m };
    for (k, val) in o {
        if let Some(n) = val.as_i64() {
            m.insert(k.clone(), n as i32);
        } else if let Some(n) = val.get("value").and_then(|x| x.as_i64()) {
            // mv.a(String): {"value": n, "progress": …}
            m.insert(k.clone(), n as i32);
        }
    }
    m
}

/// mv.a(String): 값이 {"value": n, "progress": [...]} 인 칸 (exploreAllBiomes 의 nc) 의 진행 목록
pub fn load_progress(dir: &Path, uuid: u128, key: &str) -> Vec<String> {
    crate::fileio::wait();
    let Ok(s) = std::fs::read_to_string(path(dir, uuid)) else { return Vec::new() };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) else { return Vec::new() };
    v.get(key).and_then(|o| o.get("progress")).and_then(|p| p.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

pub const EXPLORE: &str = "achievement.exploreAllBiomes";

pub fn save(dir: &Path, uuid: u128, m: &BTreeMap<String, i32>, explored: &[String]) {
    crate::fileio::wait();
    let p = path(dir, uuid);
    if let Some(s) = json(m, explored) {
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(p, s);
    }
}

/// ---- isrvscale ---- 자동 저장용: JSON 만들기·기록을 쓰기 스레드에서 (fileio.rs). 값은 지금 떠 간다
pub fn save_async(dir: &Path, uuid: u128, m: &BTreeMap<String, i32>, explored: &[String]) {
    let (m, explored) = (m.clone(), explored.to_vec());
    crate::fileio::write(path(dir, uuid), false, move || json(&m, &explored).map(String::into_bytes).ok_or_else(|| std::io::Error::other("stats json")));
}

fn json(m: &BTreeMap<String, i32>, explored: &[String]) -> Option<String> {
    let mut v: serde_json::Map<String, serde_json::Value> = m.iter().map(|(k, n)| (k.clone(), serde_json::json!(n))).collect();
    // mv.a(Map): b() (진행 붙이개) 가 있는 통계는 {"value", "progress"} — 정품은 진행이 있으면 값이 0 이어도 쓴다
    if !explored.is_empty() {
        v.insert(EXPLORE.into(), serde_json::json!({"value": get(m, EXPLORE), "progress": explored}));
    }
    serde_json::to_string(&serde_json::Value::Object(v)).ok()
}

/// nb.a(StatBase) — 없으면 0
pub fn get(m: &BTreeMap<String, i32>, k: &str) -> i32 {
    m.get(k).copied().unwrap_or(0)
}

/// nb.a(wn, stat, amount) + achievement 알림 판단용: (이전 값, 이후 값)
pub fn add(m: &mut BTreeMap<String, i32>, k: &str, n: i32) -> (i32, i32) {
    let before = get(m, k);
    let after = before + n;
    m.insert(k.to_string(), after);
    (before, after)
}

/// fr(S37 Statistics) — 들어온 사람에게 지금 통계 전부 (mv.b 가 업적만 보내는 것과 달리 전부)
pub fn send_all(srv: &crate::server::Server, i: usize) {
    let p = &srv.players[i];
    let mut o = crate::proto::Out::id(0x37);
    o.varint(p.stats.len() as i32);
    for (k, v) in &p.stats {
        o.string(k).varint(*v);
    }
    p.conn.send(o);
}

// ───────── na StatList ─────────

/// na.f … na.aa — 일반 통계 44개 (이름은 정품 StatBase id 그대로)
pub const GENERAL: &[&str] = &[
    "stat.leaveGame",
    "stat.playOneMinute",
    "stat.timeSinceDeath",
    "stat.walkOneCm",
    "stat.crouchOneCm",
    "stat.sprintOneCm",
    "stat.swimOneCm",
    "stat.fallOneCm",
    "stat.climbOneCm",
    "stat.flyOneCm",
    "stat.diveOneCm",
    "stat.minecartOneCm",
    "stat.boatOneCm",
    "stat.pigOneCm",
    "stat.horseOneCm",
    "stat.jump",
    "stat.drop",
    "stat.damageDealt",
    "stat.damageTaken",
    "stat.deaths",
    "stat.mobKills",
    "stat.animalsBred",
    "stat.playerKills",
    "stat.fishCaught",
    "stat.junkFished",
    "stat.treasureFished",
    "stat.talkedToVillager",
    "stat.tradedWithVillager",
    "stat.cakeSlicesEaten",
    "stat.cauldronFilled",
    "stat.cauldronUsed",
    "stat.armorCleaned",
    "stat.bannerCleaned",
    "stat.brewingstandInteraction",
    "stat.beaconInteraction",
    "stat.dropperInspected",
    "stat.hopperInspected",
    "stat.dispenserInspected",
    "stat.noteblockPlayed",
    "stat.noteblockTuned",
    "stat.flowerPotted",
    "stat.trappedChestTriggered",
    "stat.enderchestOpened",
    "stat.itemEnchanted",
    "stat.recordPlayed",
    "stat.furnaceInteraction",
    "stat.craftingTableInteraction",
    "stat.chestOpened",
];

/// na.b — 정품 등록 순서: 일반 → mineBlock(ab) → useItem(ad) → breakItem(ae) → craftItem(ac)
/// → 업적(mr) → 엔티티별(killEntity/entityKilledBy, 정품은 처음 죽일 때 만들어지지만 여기선 미리 넣는다).
/// craftItem 은 정품이 조합법에 있는 것만 넣는다 — 여기선 이름 있는 모든 아이템 (근사).
pub fn names() -> &'static Vec<String> {
    static N: OnceLock<Vec<String>> = OnceLock::new();
    N.get_or_init(|| {
        let mut v: Vec<String> = GENERAL.iter().map(|s| s.to_string()).collect();
        // stat.mineBlock.<아이템 이름>: 블록마다 그 블록 아이템의 레지스트리 이름 (jy.toString().replace(':','.'))
        for (bid, b) in crate::block::BLOCKS.iter().enumerate() {
            if !b.known || b.name.is_empty() {
                continue;
            }
            let Some(it) = crate::block::ITEMS.iter().find(|r| r.block == bid as i32) else { continue };
            v.push(format!("stat.mineBlock.minecraft.{}", it.name));
        }
        for it in crate::block::ITEMS.iter() {
            if it.name.is_empty() {
                continue;
            }
            // useItem: 블록 아이템이 아닌 것 (정품 !(zw instanceof yo))
            if it.block < 0 {
                v.push(format!("stat.useItem.minecraft.{}", it.name));
            }
            // breakItem: zw.m() 내구도 있는 것
            if it.max_damage > 0 {
                v.push(format!("stat.breakItem.minecraft.{}", it.name));
            }
        }
        for it in crate::block::ITEMS.iter() {
            if !it.name.is_empty() {
                v.push(format!("stat.craftItem.minecraft.{}", it.name));
            }
        }
        v.extend(crate::achievement::names());
        for k in crate::mob::kinds::ALL.iter() {
            v.push(format!("stat.killEntity.{}", k.name()));
            v.push(format!("stat.entityKilledBy.{}", k.name()));
        }
        v
    })
}

/// na.a(String) — 이 이름의 통계가 있나
pub fn is_stat(id: &str) -> bool {
    // ---- isrv12b ---- 1.12.2 qs.d(): af[id] = qk("stat.useItem.", 아이템) 를 ain.g 의 모든 아이템(블록 아이템 ahb 포함)에 등록.
    // 1.8.9 표(names, 블록 아이템 뺌)는 그대로 두고 1.12.2 서버에서만 모든 아이템의 useItem 을 받는다
    if crate::v1122::item::on() {
        if let Some(r) = id.strip_prefix("stat.useItem.minecraft.") {
            if crate::block::item_by_name(r).is_some() {
                return true;
            }
        }
    }
    names().iter().any(|n| n == id)
}

/// en_US.lang 의 `stat.*` 값 (없으면 키 그대로 — StatCollector 와 같다)
fn lang(key: &str) -> String {
    static M: OnceLock<std::collections::HashMap<String, String>> = OnceLock::new();
    let m = M.get_or_init(|| {
        let mut m = std::collections::HashMap::new();
        // 모장 언어 파일은 저장소에 없다. ISRV_LANG_FILE 또는 ./vanilla/en_US.lang 이 있으면 읽고, 없으면 키 그대로 쓴다
        let path = std::env::var_os("ISRV_LANG_FILE").map(std::path::PathBuf::from).unwrap_or_else(|| "vanilla/en_US.lang".into());
        if let Ok(text) = std::fs::read_to_string(path) {
            for line in text.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    m.insert(k.to_string(), v.to_string());
                }
            }
        }
        m
    });
    m.get(key).cloned().unwrap_or_else(|| key.to_string())
}

/// mw.j() = "[" + e() + "]". `e()` 는 통계 종류별 번역 키.
pub fn display(id: &str) -> String {
    let inner = if let Some(rest) = id.strip_prefix("stat.mineBlock.minecraft.") {
        format!("{} Mined", item_name(rest))
    } else if let Some(rest) = id.strip_prefix("stat.craftItem.minecraft.") {
        format!("{} Crafted", item_name(rest))
    } else if let Some(rest) = id.strip_prefix("stat.useItem.minecraft.") {
        format!("{} Used", item_name(rest))
    } else if let Some(rest) = id.strip_prefix("stat.breakItem.minecraft.") {
        format!("{} Depleted", item_name(rest))
    } else if let Some(rest) = id.strip_prefix("stat.killEntity.") {
        // 정품 키는 "stat.entityKill" (en_US.lang 에 없다 — StatCollector 는 키를 그대로 보여 준다)
        format!("{} {}", lang("stat.entityKill"), entity_name(rest))
    } else if let Some(rest) = id.strip_prefix("stat.entityKilledBy.") {
        format!("{} {}", entity_name(rest), lang("stat.entityKilledBy"))
    } else if id.starts_with("achievement.") {
        crate::achievement::display_of(id)
    } else {
        lang(id)
    };
    format!("[{inner}]")
}

/// mq.g() 특별 업적 (mr 에서 .b() 를 부른 것) — 이름 색이 짙은 보라(a.f), 나머지 업적은 초록(a.k)
const SPECIAL: &[&str] = &["onARail", "flyPig", "snipeSkeleton", "ghast", "theEnd", "theEnd2", "overkill", "fullBeacon", "exploreAllBiomes", "overpowered"];

/// mw.j(): `"[" + e() + "]"`, 바깥 성분이 e() 의 꾸밈(ChatStyle)을 그대로 함께 쓴다.
/// e() = 이름 성분 복사 + 회색(a.h) + 호버 show_achievement(fa(통계 id)); 업적(mq.e)은 색을 초록/짙은 보라로 덮어씀.
/// 이름 성분은 na: 일반 = fb(id), mineBlock·craftItem·useItem·breakItem = fb("stat.X", zx(아이템).C()),
/// killEntity = fb("stat.entityKill", fb("entity.<id>.name")), entityKilledBy 도 같은 꼴, 업적 = fb("achievement.<짧은 이름>").
pub fn component(id: &str) -> serde_json::Value {
    use serde_json::json;
    let item = |kind: &str, reg: &str| {
        let it = crate::block::item_by_name(reg).map(|r| crate::proto::Item::new(r.id as i16, 1, 0));
        match it {
            Some(it) => json!({ "translate": format!("stat.{kind}"), "with": [crate::cmd_tr::item_display(&it)] }),
            None => json!({ "translate": format!("stat.{kind}") }),
        }
    };
    let mut color = "gray";
    let mut name = if let Some(r) = id.strip_prefix("stat.mineBlock.minecraft.") {
        item("mineBlock", r)
    } else if let Some(r) = id.strip_prefix("stat.craftItem.minecraft.") {
        item("craftItem", r)
    } else if let Some(r) = id.strip_prefix("stat.useItem.minecraft.") {
        item("useItem", r)
    } else if let Some(r) = id.strip_prefix("stat.breakItem.minecraft.") {
        item("breakItem", r)
    } else if let Some(r) = id.strip_prefix("stat.killEntity.") {
        json!({ "translate": "stat.entityKill", "with": [{ "translate": format!("entity.{r}.name") }] })
    } else if let Some(r) = id.strip_prefix("stat.entityKilledBy.") {
        json!({ "translate": "stat.entityKilledBy", "with": [{ "translate": format!("entity.{r}.name") }] })
    } else if let Some(r) = id.strip_prefix("achievement.") {
        color = if SPECIAL.contains(&r) { "dark_purple" } else { "green" };
        json!({ "translate": id })
    } else {
        json!({ "translate": id })
    };
    let hover = json!({ "action": "show_achievement", "value": { "text": id } });
    name["color"] = json!(color);
    name["hoverEvent"] = hover.clone();
    json!({ "text": "[", "extra": [name, "]"], "color": color, "hoverEvent": hover })
}

fn item_name(reg: &str) -> String {
    // 레지스트리 이름 → 아이템 표시 이름 (magic189.json 의 names, zx.C() 와 같은 값)
    if let Some(r) = crate::block::item_by_name(reg) {
        let n = crate::enchant::default_name(&crate::proto::Item::new(r.id as i16, 1, 0));
        if !n.is_empty() {
            return n;
        }
    }
    for key in [format!("item.{reg}.name"), format!("tile.{reg}.name")] {
        let v = lang(&key);
        if v != key {
            return v;
        }
    }
    reg.replace('_', " ")
}

fn entity_name(save_id: &str) -> String {
    let key = format!("entity.{save_id}.name");
    let v = lang(&key);
    if v == key { save_id.to_string() } else { v }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_json_roundtrip() {
        let dir = crate::scratch().join(format!("isrv-stats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut m = BTreeMap::new();
        add(&mut m, "achievement.openInventory", 1);
        add(&mut m, "stat.jump", 7);
        save(&dir, 0x1234, &m, &[]);
        let q = load(&dir, 0x1234);
        assert_eq!(get(&q, "achievement.openInventory"), 1);
        assert_eq!(get(&q, "stat.jump"), 7);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// mw.j(): 회색 + show_achievement, 아이템 통계는 fb("stat.mineBlock", zx.C()), 엔티티는 fb("stat.entityKill", fb("entity.X.name"))
    #[test]
    fn stat_component_follows_mw_j() {
        let c = component("stat.jump").to_string();
        assert_eq!(c, r#"{"color":"gray","extra":[{"color":"gray","hoverEvent":{"action":"show_achievement","value":{"text":"stat.jump"}},"translate":"stat.jump"},"]"],"hoverEvent":{"action":"show_achievement","value":{"text":"stat.jump"}},"text":"["}"#);
        assert!(component("achievement.openInventory").to_string().starts_with(r#"{"color":"green""#));
        assert!(component("achievement.theEnd2").to_string().starts_with(r#"{"color":"dark_purple""#));
        let k = component("stat.killEntity.Zombie").to_string();
        assert!(k.contains(r#""translate":"stat.entityKill","with":[{"translate":"entity.Zombie.name"}]"#), "{k}");
        let m = component("stat.mineBlock.minecraft.stone").to_string();
        assert!(m.contains(r#""translate":"stat.mineBlock","with":[{"#) && m.contains("show_item"), "{m}");
    }

    /// na.b 이름표: 일반·mineBlock·useItem·breakItem·craftItem·업적·엔티티
    #[test]
    fn stat_names_cover_vanilla_table() {
        assert!(is_stat("stat.jump"));
        assert!(is_stat("stat.mineBlock.minecraft.stone"));
        assert!(is_stat("stat.useItem.minecraft.apple"));
        assert!(is_stat("stat.breakItem.minecraft.diamond_pickaxe"));
        assert!(is_stat("stat.craftItem.minecraft.stone_pickaxe"));
        assert!(is_stat("stat.killEntity.Pig"));
        assert!(is_stat("stat.entityKilledBy.Pig"));
        assert!(is_stat("achievement.openInventory"));
        assert!(!is_stat("stat.nonsense"));
        // 블록 아이템은 useItem 목록에 없다 (정품 !(zw instanceof yo))
        assert!(!is_stat("stat.useItem.minecraft.stone"));
        // 표시 이름은 모장 언어 파일이 있을 때만 검사한다 (ISRV_LANG_FILE 또는 ./vanilla/en_US.lang — 저장소에 없다)
        let lang_path = std::env::var_os("ISRV_LANG_FILE").map(std::path::PathBuf::from).unwrap_or_else(|| "vanilla/en_US.lang".into());
        if !lang_path.exists() {
            return;
        }
        assert_eq!(display("stat.jump"), "[Jumps]");
        assert_eq!(display("stat.mineBlock.minecraft.stone"), "[Stone Mined]");
        assert_eq!(display("stat.craftItem.minecraft.stone_pickaxe"), "[Stone Pickaxe Crafted]");
        assert_eq!(display("achievement.openInventory"), "[Taking Inventory]");
    }
}
