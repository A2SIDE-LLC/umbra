//! 아이템 슬롯: 1.12.2 꼴(short 번호·byte 개수·short 손상값·NBT) ↔ 1.16.5 꼴(nf.a(bmb): bool 있음·varint 번호·byte 개수·NBT).
//! 클라 src/ver/v1165/items.rs 의 정확히 반대 방향 (같은 data/items1165.json 표).
//! - 손상값: 1.13 부터 NBT `Damage`(int) — 내구도 아이템만 (ItemStack bmb.b(md))
//! - 마법 부여: 1.12 `ench`[{id:short,lvl:short}] ↔ 1.13 `Enchantments`[{id:"minecraft:…",lvl:short}] (ItemStackEnchantmentNamesFix aje 표)
//! - 이름·설명: 1.13 ItemCustomNameToComponentFix — display.Name 은 json 글, 1.14 부터 Lore 도 json
//! - 생성 알: 1.12 EntityTag.id → 1.13 몹마다 다른 아이템 (표의 (383, 몹 번호) 짝)
//! 1.13~1.16 새 아이템(네더라이트·삼지창 …)은 1.12 공간에 짝이 없어 받으면 빈칸 (서버 속이 1.8.9 본문 — 미확인/다음)

use super::tables::{item12, item16};
use crate::nbt::{Compound, Tag};
use crate::proto::{put_varint, Buf, Item};
use std::io;

/// ---- bug1165 ---- 72..75 = 1.14+ 마법(1.12 에 번호 없음): 서버 안에서만 쓰는 번호 (예전엔 받으면 버려 다중 발사·빠른 장전이 서버에서 사라졌다)
const ENCH: [(i16, &str); 38] = [
    (0, "protection"), (1, "fire_protection"), (2, "feather_falling"), (3, "blast_protection"), (4, "projectile_protection"),
    (5, "respiration"), (6, "aqua_affinity"), (7, "thorns"), (8, "depth_strider"), (9, "frost_walker"), (10, "binding_curse"),
    (16, "sharpness"), (17, "smite"), (18, "bane_of_arthropods"), (19, "knockback"), (20, "fire_aspect"), (21, "looting"),
    (22, "sweeping"), (32, "efficiency"), (33, "silk_touch"), (34, "unbreaking"), (35, "fortune"), (48, "power"), (49, "punch"),
    (50, "flame"), (51, "infinity"), (61, "luck_of_the_sea"), (62, "lure"), (65, "loyalty"), (66, "impaling"), (67, "riptide"),
    (68, "channeling"), (70, "mending"), (71, "vanishing_curse"),
    (72, "multishot"), (73, "quick_charge"), (74, "piercing"), (75, "soul_speed"),
];

fn conv_ench(l: &[Tag], to16: bool) -> Vec<Tag> {
    l.iter()
        .filter_map(|e| {
            let c = e.compound()?;
            let lvl = c.get("lvl").and_then(|v| v.int()).unwrap_or(1) as i16;
            let id = if to16 {
                let n = c.get("id")?.int()? as i16;
                Tag::Str(format!("minecraft:{}", ENCH.iter().find(|x| x.0 == n)?.1))
            } else {
                let s = c.get("id")?.str()?;
                let s = s.strip_prefix("minecraft:").unwrap_or(s);
                Tag::Short(ENCH.iter().find(|x| x.1 == s)?.0)
            };
            let mut m = Compound::new();
            m.set("id", id);
            m.set("lvl", Tag::Short(lvl));
            Some(Tag::Compound(m))
        })
        .collect()
}

/// 내구도 아이템인가 (1.8.9 표 + 1.12 새 아이템 표)
fn damageable(id: i16) -> bool {
    // ---- isflat ---- 확장 아이템(네더라이트 도구 등)은 와이어 스레드(버전 1.8.9)에서도 표로
    crate::block::item(id as i32).or_else(|| crate::v1122::blocks::item_row(id as i32)).or_else(|| crate::flat::item(id as i32).map(|x| x.row)).is_some_and(|r| r.max_damage > 0)
}

/// 1.16 json 글 → § 글 (서버 속 1.8.9 본문은 이름을 그냥 글로 든다). 색·굵게 등은 § 코드로, 번역 키는 키 그대로
pub fn json_to_legacy(s: &str) -> String {
    fn walk(v: &serde_json::Value, out: &mut String) {
        match v {
            serde_json::Value::String(s) => out.push_str(s),
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            serde_json::Value::Object(m) => {
                const COLORS: [&str; 16] = ["black", "dark_blue", "dark_green", "dark_aqua", "dark_red", "dark_purple", "gold", "gray", "dark_gray", "blue", "green", "aqua", "red", "light_purple", "yellow", "white"];
                if let Some(c) = m.get("color").and_then(|c| c.as_str()).and_then(|c| COLORS.iter().position(|x| *x == c)) {
                    out.push('§');
                    out.push("0123456789abcdef".as_bytes()[c] as char);
                }
                for (k, code) in [("obfuscated", 'k'), ("bold", 'l'), ("strikethrough", 'm'), ("underlined", 'n'), ("italic", 'o')] {
                    if m.get(k).and_then(|b| b.as_bool()) == Some(true) {
                        out.push('§');
                        out.push(code);
                    }
                }
                if let Some(t) = m.get("text").and_then(|t| t.as_str()) {
                    out.push_str(t);
                } else if let Some(t) = m.get("translate").and_then(|t| t.as_str()) {
                    out.push_str(t);
                }
                if let Some(e) = m.get("extra") {
                    walk(e, out);
                }
            }
            _ => {}
        }
    }
    match serde_json::from_str::<serde_json::Value>(s) {
        Ok(v) => {
            let mut o = String::new();
            walk(&v, &mut o);
            o
        }
        Err(_) => s.to_string(),
    }
}

/// 1.12 아이템 → 1.16 슬롯 바이트. 1.16 짝을 모르면 빈칸
pub fn write16(o: &mut Vec<u8>, it: Option<&Item>) {
    let Some(it) = it.filter(|i| i.id > 0 && i.count != 0) else {
        o.push(0);
        return;
    };
    let mut tag = it.tag.clone().unwrap_or_default();
    let mut meta = it.damage;
    // 생성 알: 1.12 EntityTag.id → (383, 몹 번호) 짝
    if it.id == 383 {
        if let Some(n) = tag.compound("EntityTag").and_then(|e| crate::v1122::names::name_num(e.str("id"))) {
            meta = n as i16;
            if let Some(Tag::Compound(e)) = tag.get_mut("EntityTag") {
                e.remove("id");
                if e.0.is_empty() {
                    tag.remove("EntityTag");
                }
            }
        }
    }
    let Some(id16) = item16(it.id, meta) else {
        o.push(0);
        return;
    };
    // ---- content1165 ---- 모드 v5 아이템은 와이어가 정의를 몰라 손상값이 있으면 늘 Damage 로 (v5map::carries_damage)
    if (damageable(it.id) || super::v5map::carries_damage(it.id)) && it.damage != 0 {
        tag.set("Damage", Tag::Int(it.damage as i32));
    }
    if let Some(Tag::List(_, l)) = tag.remove("ench") {
        tag.set("Enchantments", Tag::List(10, conv_ench(&l, true)));
    }
    if let Some(Tag::List(_, l)) = tag.get("StoredEnchantments").cloned() {
        tag.set("StoredEnchantments", Tag::List(10, conv_ench(&l, true)));
    }
    if let Some(Tag::Compound(d)) = tag.get_mut("display") {
        if let Some(Tag::Str(n)) = d.get("Name").cloned() {
            d.set("Name", Tag::Str(crate::proto::chat_json(&n)));
        }
        if let Some(Tag::List(_, l)) = d.get("Lore").cloned() {
            d.set("Lore", Tag::List(8, l.iter().map(|t| Tag::Str(crate::proto::chat_json(t.str().unwrap_or("")))).collect()));
        }
    }
    o.push(1);
    put_varint(o, id16);
    o.push(it.count as u8);
    if tag.0.is_empty() {
        o.push(0);
    } else {
        o.extend(crate::nbt::write(&tag));
    }
}

/// 1.16 슬롯 읽기 → 1.12 아이템 (1.12 에 없는 아이템은 None)
pub fn read16(b: &mut Buf) -> io::Result<Option<Item>> {
    if !b.bool()? {
        return Ok(None);
    }
    let id16 = b.varint()?;
    let count = b.i8()?;
    let (nbt, n) = crate::nbt::read_net(b.rest_peek())?;
    b.take(n)?;
    let Some((id, meta)) = item12(id16) else { return Ok(None) };
    let mut damage = meta;
    let mut tag = nbt.unwrap_or_default();
    if let Some(d) = tag16_in(id, &mut tag) {
        damage = d;
    }
    Ok(Some(Item { id, count, damage, tag: if tag.0.is_empty() { None } else { Some(tag) } }))
}

/// 1.16 아이템 태그 → 서버 안 꼴 (Damage 는 떼어 돌려줌 · Enchantments → ench 숫자 번호 · display 글 JSON → 옛 글).
/// 와이어(read16)와 1.16 명령 /give·/replaceitem 의 {…} 이 같이 쓴다 (---- bug1165 ----)
pub fn tag16_in(id: i16, tag: &mut crate::nbt::Compound) -> Option<i16> {
    let mut damage = None;
    if let Some(d) = tag.remove("Damage").and_then(|v| v.int()) {
        if damageable(id) || super::v5map::carries_damage(id) {
            damage = Some(d as i16);
        }
    }
    if let Some(Tag::List(_, l)) = tag.remove("Enchantments") {
        tag.set("ench", Tag::List(10, conv_ench(&l, false)));
    }
    if let Some(Tag::List(_, l)) = tag.get("StoredEnchantments").cloned() {
        tag.set("StoredEnchantments", Tag::List(10, conv_ench(&l, false)));
    }
    if let Some(Tag::Compound(d)) = tag.get_mut("display") {
        if let Some(Tag::Str(n)) = d.get("Name").cloned() {
            d.set("Name", Tag::Str(json_to_legacy(&n)));
        }
        if let Some(Tag::List(_, l)) = d.get("Lore").cloned() {
            d.set("Lore", Tag::List(8, l.iter().map(|t| Tag::Str(json_to_legacy(t.str().unwrap_or("")))).collect()));
        }
    }
    damage
}

/// 1.12 슬롯 바이트 → 1.16 슬롯 바이트 (와이어에서 바로)
pub fn slot12_to16(b: &mut Buf, o: &mut Vec<u8>) -> io::Result<()> {
    let it = b.slot()?;
    write16(o, it.as_ref());
    Ok(())
}

/// 1.16 슬롯 바이트 → 1.12 슬롯 바이트
pub fn slot16_to12(b: &mut Buf, o: &mut crate::proto::Out) -> io::Result<()> {
    let it = read16(b)?;
    o.slot(it.as_ref());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Out;

    fn id16(name: &str) -> i32 {
        (0..2000).find(|&i| super::super::tables::item_name16(i) == Some(name)).unwrap()
    }

    #[test]
    fn plain_and_meta_items() {
        let mut o = Vec::new();
        write16(&mut o, Some(&Item::new(1, 64, 0)));
        let mut w = vec![1u8];
        put_varint(&mut w, id16("stone"));
        w.extend([64, 0]);
        assert_eq!(o, w);
        let mut o = Vec::new();
        write16(&mut o, Some(&Item::new(35, 3, 14)));
        let it = read16(&mut Buf::new(&o)).unwrap().unwrap();
        assert_eq!((it.id, it.count, it.damage), (35, 3, 14), "붉은 양털 왕복");
        let mut o = Vec::new();
        write16(&mut o, None);
        assert_eq!(o, vec![0]);
    }

    #[test]
    fn damage_and_enchant_round_trip() {
        let mut t = Compound::new();
        let mut e = Compound::new();
        e.set("id", Tag::Short(16));
        e.set("lvl", Tag::Short(3));
        t.set("ench", Tag::List(10, vec![Tag::Compound(e)]));
        let mut d = Compound::new();
        d.set("Name", Tag::Str("§cHi".into()));
        t.set("display", Tag::Compound(d));
        let sword = Item { id: 276, count: 1, damage: 7, tag: Some(t) };
        let mut o = Vec::new();
        write16(&mut o, Some(&sword));
        let mut b = Buf::new(&o);
        assert!(b.bool().unwrap());
        assert_eq!(b.varint().unwrap(), id16("diamond_sword"));
        b.i8().unwrap();
        let (n, _) = crate::nbt::read_net(b.rest_peek()).unwrap();
        let n = n.unwrap();
        assert_eq!(n.int("Damage"), 7);
        assert_eq!(n.list("Enchantments")[0].compound().unwrap().str("id"), "minecraft:sharpness");
        assert_eq!(n.compound("display").unwrap().str("Name"), r#"{"text":"§cHi"}"#);
        let back = read16(&mut Buf::new(&o)).unwrap().unwrap();
        assert_eq!((back.id, back.damage), (276, 7));
        let bt = back.tag.unwrap();
        assert_eq!(bt.list("ench")[0].compound().unwrap().int("id"), 16);
        assert_eq!(bt.compound("display").unwrap().str("Name"), "§cHi");
    }

    #[test]
    fn spawn_egg_and_potion() {
        // 1.12 꼴 생성 알 (v1122::item::to_1122 결과) → zombie_spawn_egg
        let e = crate::v1122::item::to_1122(&Item::new(383, 1, 54));
        let mut o = Vec::new();
        write16(&mut o, Some(&e));
        let mut b = Buf::new(&o);
        b.bool().unwrap();
        assert_eq!(b.varint().unwrap(), id16("zombie_spawn_egg"));
        let back = read16(&mut Buf::new(&o)).unwrap().unwrap();
        assert_eq!(crate::v1122::item::to_189(&back), Item::new(383, 1, 54));
        // 투척 치유 II
        let p = crate::v1122::item::to_1122(&Item::new(373, 1, 16421));
        let mut o = Vec::new();
        write16(&mut o, Some(&p));
        let mut b = Buf::new(&o);
        b.bool().unwrap();
        assert_eq!(b.varint().unwrap(), id16("splash_potion"));
        let back = read16(&mut Buf::new(&o)).unwrap().unwrap();
        assert_eq!(crate::v1122::item::to_189(&back).damage, 16421);
        let _ = Out::id(0);
    }

    #[test]
    fn json_names() {
        assert_eq!(json_to_legacy(r#"{"text":"Bob","color":"red","bold":true}"#), "§c§lBob");
        assert_eq!(json_to_legacy(r#"{"text":"a","extra":[{"text":"b"}]}"#), "ab");
        assert_eq!(json_to_legacy("plain"), "plain");
    }
}
