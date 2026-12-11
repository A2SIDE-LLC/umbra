//! ---- fix12s-mob ---- 1.12.2 낚시 전리품: 전리품 표 gameplay/fishing (정품 jar loot_tables — 숫자만 옮김) + 행운.
//! 정품 대조: acf.j() (bft.a 행운 = 바다의 행운(aw) + 플레이어 행운 du()) · bfs.a 표 · bfq.a/b 풀(무게 max(floor(무게 + 품질×행운), 0)) ·
//! bfp 아이템 칸 (함수 순서) · bge set_damage (1 − 범위 실수) · bfy enchant_with_levels (alm.a(…, 30, 보물 true)) · aed.du() / adh.j generic.luck.
//! 1.8.9 서버는 fishing.rs 의 ur.m() 표 그대로.

use crate::mob::rand::JRand;
use crate::proto::Item;

/// 한 칸: (아이템, 데이터, 무게, 개수, set_damage 최대 비율(0 = 없음), 마법 30 보물, 물 물약 NBT)
type Entry = (i16, i16, i32, i8, f32, bool, bool);

/// gameplay/fishing/junk
const JUNK: &[Entry] = &[
    (301, 0, 10, 1, 0.9, false, false), // leather_boots set_damage 0..0.9
    (334, 0, 10, 1, 0.0, false, false), // leather
    (352, 0, 10, 1, 0.0, false, false), // bone
    (373, 0, 10, 1, 0.0, false, true),  // potion {Potion:"minecraft:water"}
    (287, 0, 5, 1, 0.0, false, false),  // string
    (346, 0, 2, 1, 0.9, false, false),  // fishing_rod set_damage 0..0.9
    (281, 0, 10, 1, 0.0, false, false), // bowl
    (280, 0, 5, 1, 0.0, false, false),  // stick
    (351, 0, 1, 10, 0.0, false, false), // dye set_data 0 · set_count 10
    (131, 0, 10, 1, 0.0, false, false), // tripwire_hook
    (367, 0, 10, 1, 0.0, false, false), // rotten_flesh
];

/// gameplay/fishing/treasure
const TREASURE: &[Entry] = &[
    (111, 0, 1, 1, 0.0, false, false), // waterlily
    (421, 0, 1, 1, 0.0, false, false), // name_tag
    (329, 0, 1, 1, 0.0, false, false), // saddle
    (261, 0, 1, 1, 0.25, true, false), // bow set_damage 0..0.25 · enchant_with_levels 30 보물
    (346, 0, 1, 1, 0.25, true, false), // fishing_rod
    (340, 0, 1, 1, 0.0, true, false),  // book → enchanted_book
];

/// gameplay/fishing/fish (fish set_data 0..3)
const FISH: &[Entry] = &[(349, 0, 60, 1, 0.0, false, false), (349, 1, 25, 1, 0.0, false, false), (349, 2, 2, 1, 0.0, false, false), (349, 3, 13, 1, 0.0, false, false)];

/// gameplay/fishing 윗 풀: (표, 무게, 품질)
const TOP: [(&[Entry], i32, i32); 3] = [(JUNK, 10, -2), (TREASURE, 5, 2), (FISH, 85, -1)];

/// bfr.a(float): max(floor(무게 + 품질 × 행운), 0)
pub fn weight(w: i32, q: i32, luck: f32) -> i32 {
    ((w as f32 + q as f32 * luck).floor() as i32).max(0)
}

/// 윗 풀의 쓰레기·보물·물고기 확률 (시험·문서용)
pub fn top_chances(luck: f32) -> [f64; 3] {
    let w: Vec<i32> = TOP.iter().map(|t| weight(t.1, t.2, luck)).collect();
    let s: i32 = w.iter().sum();
    [w[0] as f64 / s as f64, w[1] as f64 / s as f64, w[2] as f64 / s as f64]
}

/// bfq.a: 무게 0 인 칸은 빼고 nextInt(합) → 앞에서부터 뺀다. 아래 표의 칸은 품질이 없다(0)
fn pick_index(rng: &mut JRand, weights: &[i32]) -> Option<usize> {
    let total: i32 = weights.iter().filter(|w| **w > 0).sum();
    if total == 0 {
        return None;
    }
    let mut k = rng.next_int_n(total);
    for (i, w) in weights.iter().enumerate() {
        if *w <= 0 {
            continue;
        }
        k -= w;
        if k < 0 {
            return Some(i);
        }
    }
    None
}

/// bfp.a: new aip(아이템) → 함수 순서대로 (set_data·set_count 는 난수 없음, set_damage 는 bfw.b 실수, 마법은 alm.a)
fn make(rng: &mut JRand, e: &Entry) -> Item {
    let (id, data, _, count, dmg, ench, water) = *e;
    let mut it = Item::new(id, count, data);
    if water {
        let mut t = crate::nbt::Compound::new();
        t.set("Potion", crate::nbt::Tag::Str("minecraft:water".into()));
        it.tag = Some(t);
    }
    if dmg > 0.0 {
        // bge: f = 1 − (min ≥ max ? min : nextFloat × (max − min) + min) → 손상 floor(f × 최대)
        let r = rng.next_float() * dmg;
        let f = 1.0 - r;
        let max = crate::block::item(id as i32).map(|r| r.max_damage).unwrap_or(0);
        it.damage = (f * max as f32).floor() as i16;
    }
    if ench {
        // alm.a(Random, aip, 30, true): 책이면 403 + 저장 마법
        let list = crate::enchant::build_list12(rng, &it, 30, true);
        let book = it.id == 340;
        if book {
            it = Item::new(403, 1, 0);
        }
        for (eid, lvl) in list {
            if book {
                crate::enchant::add_stored(&mut it, eid, lvl);
            } else {
                crate::enchant::add(&mut it, eid, lvl);
            }
        }
    }
    it
}

/// bfs.a(rand, ctx) gameplay/fishing → 아이템 목록 (풀 하나·한 번, 칸 하나는 다른 표 하나·한 번)
pub fn loot(rng: &mut JRand, luck: f32) -> Vec<Item> {
    let top: Vec<i32> = TOP.iter().map(|t| weight(t.1, t.2, luck)).collect();
    let Some(k) = pick_index(rng, &top) else { return Vec::new() };
    let table = TOP[k].0;
    let w: Vec<i32> = table.iter().map(|e| e.2).collect();
    let Some(j) = pick_index(rng, &w) else { return Vec::new() };
    vec![make(rng, &table[j])]
}

/// 행운(26)·불운(27) 포션 세기(Option<amplifier>) → generic.luck 값
pub fn luck_from_effects(luck_amp: Option<i32>, unluck_amp: Option<i32>) -> f32 {
    luck_amp.map(|a| a + 1).unwrap_or(0) as f32 - unluck_amp.map(|a| a + 1).unwrap_or(0) as f32
}

/// aed.du() getLuck: generic.luck 값 — 기본 0 + 행운(26) (세기+1) − 불운(27) (세기+1) (uz 의 adh.j 수정자 1.0 / −1.0 ADDITION).
/// 미확인: 아이템 AttributeModifiers 로 붙은 generic.luck 은 셈하지 않음
pub fn player_luck(srv: &crate::server::Server, i: usize) -> f32 {
    let eid = srv.players[i].eid;
    luck_from_effects(crate::potion::amplifier(eid, 26), crate::potion::amplifier(eid, 27))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_luck_from_potion_effects() {
        assert_eq!(luck_from_effects(None, None), 0.0);
        assert_eq!(luck_from_effects(Some(0), None), 1.0); // Luck I
        assert_eq!(luck_from_effects(Some(2), None), 3.0); // Luck III
        assert_eq!(luck_from_effects(None, Some(1)), -2.0); // Bad Luck II
        assert_eq!(luck_from_effects(Some(1), Some(0)), 1.0); // Luck II + Bad Luck I
    }

    #[test]
    fn chances_by_luck() {
        // 행운 0: 10/100 · 5/100 · 85/100 — 1.8.9 와 같은 첫 확률
        assert_eq!(top_chances(0.0), [0.10, 0.05, 0.85]);
        // 바다의 행운 3: 쓰레기 4 · 보물 11 · 물고기 82 (합 97)
        let c = top_chances(3.0);
        assert!((c[0] - 4.0 / 97.0).abs() < 1e-12 && (c[1] - 11.0 / 97.0).abs() < 1e-12);
        // 불운 −10: 보물 무게 max(5 − 20, 0) = 0
        assert_eq!(weight(5, 2, -10.0), 0);
        assert_eq!(weight(10, -2, 0.5), 9, "floor(10 − 1)");
    }

    #[test]
    fn loot_items_are_vanilla() {
        let mut rng = JRand::new(42);
        let (mut fish, mut ench, mut total) = (0, 0, 0);
        for _ in 0..4000 {
            let v = loot(&mut rng, 100.0);
            assert_eq!(v.len(), 1);
            total += 1;
            // 행운 100: 쓰레기·물고기 무게 0 → 보물만
            let it = &v[0];
            assert!(matches!(it.id, 111 | 421 | 329 | 261 | 346 | 403), "{:?}", it.id);
            if it.id == 403 || it.tag.as_ref().is_some_and(|t| t.has("ench")) {
                ench += 1;
            }
            if it.id == 261 {
                // 활 최대 384: 1 − [0, 0.25) → 손상 288..384
                assert!((288..=384).contains(&(it.damage as i32)));
            }
            fish += (it.id == 349) as i32;
        }
        assert_eq!(fish, 0);
        assert!(ench > total / 3, "보물 셋 중 둘 이상은 마법");
        let mut rng = JRand::new(7);
        let v: Vec<Item> = (0..20000).flat_map(|_| loot(&mut rng, 0.0)).collect();
        let fishes = v.iter().filter(|i| i.id == 349).count();
        assert!((16500..=17500).contains(&fishes), "물고기 85% 언저리: {fishes}");
        let water = v.iter().find(|i| i.id == 373).expect("물병");
        assert_eq!(water.tag.as_ref().unwrap().str("Potion"), "minecraft:water");
        assert!(v.iter().any(|i| i.id == 351 && i.count == 10 && i.damage == 0));
    }
}
