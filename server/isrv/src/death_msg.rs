//! 사망 메시지 `.item` 변형 (PVP-DIFF 15) — 정품 ox.b(pr) / oy.b(pr):
//! 때린 쪽(ox.q) 또는 간접 출처(oy.r — 화살·물약을 쏜 쪽)가 pr 이고 그 손 아이템(pr.bA)이 이름 붙은 것(zx.s: tag.display.Name 문자열)이며
//! `death.attack.<종류>.item` 번역이 있으면(di.c) `[맞은 쪽, 때린 쪽, zx.C()]`, 아니면 `[맞은 쪽, 때린 쪽]`.
//! en_US 에 .item 이 있는 종류: player·arrow·fireball·thrown·indirectMagic (mob 은 없음 → 몹이 이름 붙은 칼을 들어도 기본).

use crate::proto::Item;
use crate::server::Server;

/// di.c("death.attack.<k>.item") 이 참인 종류
const HAS_ITEM: [&str; 5] = ["player", "arrow", "fireball", "thrown", "indirectMagic"];

/// zx.s() hasDisplayName
pub fn has_display_name(it: &Item) -> bool {
    it.tag.as_ref().and_then(|t| t.get("display")).and_then(|d| d.compound()).and_then(|d| d.get("Name")).and_then(|n| n.str()).is_some()
}

/// pr.bA() getHeldItem — 플레이어 든 칸 / 몹 장비 0
pub fn held_of(srv: &Server, eid: i32) -> Option<Item> {
    if let Some(p) = srv.players.iter().find(|p| p.eid == eid) {
        return p.inv.held_item().cloned();
    }
    srv.mobs.list.iter().find(|m| m.eid == eid).and_then(|m| m.equipment[0].clone())
}

/// `kind` = ow.p (death.attack. 뒤), `victim`·`killer` 는 이미 JSON 값(따옴표 포함 문자열이나 객체)
pub fn json(kind: &str, victim: &str, killer: &str, held: Option<&Item>) -> String {
    match held.filter(|h| has_display_name(h) && HAS_ITEM.contains(&kind)) {
        Some(h) => format!("{{\"translate\":\"death.attack.{kind}.item\",\"with\":[{victim},{killer},{}]}}", crate::cmd_tr::item_display(h)),
        None => format!("{{\"translate\":\"death.attack.{kind}\",\"with\":[{victim},{killer}]}}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_variant_only_for_named_and_translatable() {
        use crate::nbt::{Compound, Tag};
        let plain = Item::new(276, 1, 0);
        assert_eq!(json("player", "\"a\"", "\"b\"", Some(&plain)), r#"{"translate":"death.attack.player","with":["a","b"]}"#);
        let mut named = Item::new(276, 1, 0);
        let mut d = Compound::default();
        d.set("Name", Tag::Str("엑스칼리버".into()));
        let mut t = Compound::default();
        t.set("display", Tag::Compound(d));
        named.tag = Some(t);
        let v: serde_json::Value = serde_json::from_str(&json("player", "\"a\"", "\"b\"", Some(&named))).unwrap();
        assert_eq!(v["translate"], "death.attack.player.item");
        assert_eq!(v["with"][2]["extra"][0]["text"], "엑스칼리버");
        assert_eq!(v["with"][2]["extra"][0]["italic"], true);
        // mob 은 .item 번역이 없다
        assert!(json("mob", "\"a\"", "{\"translate\":\"entity.Zombie.name\"}", Some(&named)).starts_with(r#"{"translate":"death.attack.mob","#));
        assert!(json("arrow", "\"a\"", "\"b\"", Some(&named)).contains("death.attack.arrow.item"));
    }
}
