//! 블록 부쉈을 때 떨어지는 것 (afh.a(alz, Random, int) getItemDropped + quantityDropped + damageDropped,
//! 곡괭이 필요 여부 = Material.isToolNotRequired / Item.canHarvestBlock). 행운·섬세한 손길은 아직 없음.

use crate::proto::Item;

fn it(id: i16, n: i8, d: i16) -> Item {
    Item::new(id, n, d)
}

/// 곡괭이 등급: 나무 0 돌 1 철 2 다이아 3 금 0 (aaa.a ToolMaterial.harvestLevel). 곡괭이가 아니면 None
fn pick_level(tool: Option<&Item>) -> Option<i32> {
    // ---- mods v5 4단계 ---- v5 곡괭이 (aag.b 는 재질 등급만 본다)
    if let Some(t) = crate::v5::item::tool(tool?.id as i32).filter(|t| t.kind == crate::v5::item::ToolKind::Pickaxe) {
        return Some(t.level as i32);
    }
    match tool?.id {
        270 | 285 => Some(0),
        274 => Some(1),
        257 => Some(2),
        278 => Some(3),
        _ => None,
    }
}

fn is_shovel(tool: Option<&Item>) -> bool {
    tool.is_some_and(|t| matches!(t.id, 256 | 269 | 273 | 277 | 284) || crate::v5::item::tool(t.id as i32).is_some_and(|t| t.kind == crate::v5::item::ToolKind::Shovel)) // ---- mods v5 4단계 ----
}

/// 곡괭이가 있어야 떨어지는 블록과 필요한 등급 (aaa / Material.rock·iron·anvil 의 requiresTool)
fn needs_pick(id: u16) -> Option<i32> {
    Some(match id {
        15 | 21 | 22 => 1,
        14 | 56 | 57 | 73 | 74 | 129 | 133 => 2,
        49 => 3,
        1 | 4 | 16 | 23 | 24 | 41 | 42 | 43 | 44 | 45 | 48 | 52 | 61 | 62 | 67 | 71 | 87 | 98 | 101 | 108 | 109 | 112 | 113 | 114 | 116 | 117 | 118 | 121 | 128 | 130 | 139 | 145 | 148 | 147 | 152 | 153 | 154 | 155 | 156 | 158 | 159 | 167 | 168 | 172 | 173 | 179 | 180 | 181 | 182 => 0,
        _ => return None,
    })
}

pub fn drops(state: u16, tool: Option<&Item>, rnd: u64) -> Vec<Item> {
    let id = state >> 4;
    // ---- mods v5 2단계 ---- 등록 데이터의 드롭 표 (캘 수 없으면 없음). 난수는 rnd 에서 이어 뽑는다
    if id >= crate::v5::BLOCK_MIN {
        let mut r = rnd;
        return crate::v5::block::with(|s| {
            Some(crate::v5::block::drops(s, id, tool.map(|t| t.id as i32), || {
                r ^= r << 13;
                r ^= r >> 7;
                r ^= r << 17;
                r
            }, |n| crate::block::item_by_name(n).map(|r| r.id as i16)))
        })
        .unwrap_or_default()
        .into_iter()
        .map(|(i, n, d)| it(i, n, d))
        .collect();
    }
    // ---- isrv12 ---- 1.12 블록 198..=255 (v1122::blocks::drops — 셜커 상자는 타일과 함께 따로)
    if let Some(v) = crate::v1122::blocks::drops(state, pick_level(tool).is_some(), rnd) {
        return v;
    }
    let m = (state & 15) as i16;
    if let Some(need) = needs_pick(id) {
        match pick_level(tool) {
            Some(l) if l >= need => {}
            _ => return vec![],
        }
    }
    let r = |n: u64| (rnd % n.max(1)) as i32;
    let one = |i: i16, d: i16| vec![it(i, 1, d)];
    match id {
        0 | 7 | 8 | 9 | 10 | 11 | 20 | 51 | 52 | 79 | 90 | 92 | 95 | 97 | 102 | 119 | 120 | 160 | 166 | 174 => vec![],
        // aki.a(alz, Random, int) → zy.F 실
        132 => one(287, 0),
        1 => one(if m == 0 { 4 } else { 1 }, m),
        2 | 60 | 110 => one(3, 0),
        3 => one(3, if m == 2 { 0 } else { m }),
        5 | 6 | 35 | 159 | 171 | 38 | 19 | 24 | 155 | 168 | 179 | 98 | 139 | 175 => one(id as i16, match id {
            6 => m & 7,
            155 => {
                if m >= 2 {
                    2
                } else {
                    m
                }
            }
            175 => m & 7,
            _ => m,
        }),
        12 => one(12, m),
        13 => {
            if r(10) == 0 {
                one(318, 0)
            } else {
                one(13, 0)
            }
        }
        16 => one(263, 0),
        21 => vec![it(351, (4 + r(5)) as i8, 4)],
        56 => one(264, 0),
        73 | 74 => vec![it(331, (4 + r(2)) as i8, 0)],
        129 => one(388, 0),
        153 => one(406, 0),
        17 | 162 => one(id as i16, m & 3),
        18 | 161 => {
            // 묘목 1/20 (정글 1/40), 참나무 사과 1/200
            let mut v = Vec::new();
            let jungle = id == 18 && m & 3 == 3;
            if r(if jungle { 40 } else { 20 }) == 0 {
                v.push(it(6, 1, if id == 161 { 4 + (m & 3) } else { m & 3 }));
            }
            if id == 18 && m & 3 == 0 && (rnd >> 20) % 200 == 0 {
                v.push(it(260, 1, 0));
            }
            v
        }
        31 => {
            if r(8) == 0 {
                one(295, 0)
            } else {
                vec![]
            }
        }
        32 => vec![],
        43 => vec![it(44, 2, m & 7)],
        125 => vec![it(126, 2, m & 7)],
        181 => vec![it(182, 2, 0)],
        44 | 126 | 182 => one(id as i16, m & 7),
        26 => {
            if m & 8 != 0 {
                vec![]
            } else {
                one(355, 0)
            }
        }
        55 => one(331, 0),
        59 => {
            let mut v = vec![it(295, 1, 0)];
            if m >= 7 {
                v.push(it(296, 1, 0));
                v[0].count += r(3) as i8;
            }
            v
        }
        63 | 68 => one(323, 0),
        64 => one(324, 0),
        71 => one(330, 0),
        193..=197 => one(427 + (id - 193) as i16, 0),
        75 | 76 => one(76, 0),
        78 => {
            if is_shovel(tool) {
                one(332, 0)
            } else {
                vec![]
            }
        }
        80 => {
            if is_shovel(tool) {
                vec![it(332, 4, 0)]
            } else {
                vec![]
            }
        }
        82 => vec![it(337, 4, 0)],
        83 => one(338, 0),
        89 => vec![it(348, (2 + r(3)) as i8, 0)],
        47 => vec![it(340, 3, 0)],
        93 | 94 => one(356, 0),
        149 | 150 => one(404, 0),
        103 => vec![it(360, (3 + r(5)) as i8, 0)],
        104 | 105 => vec![],
        115 => vec![it(372, if m >= 3 { (2 + r(3)) as i8 } else { 1 }, 0)],
        117 => one(379, 0),
        118 => one(380, 0),
        123 | 124 => one(123, 0),
        140 => one(390, 0),
        141 => vec![it(391, if m >= 7 { (1 + r(4)) as i8 } else { 1 }, 0)],
        142 => vec![it(392, if m >= 7 { (1 + r(4)) as i8 } else { 1 }, 0)],
        144 => vec![],
        62 => one(61, 0),
        99 | 100 => {
            let n = r(10) as i32 - 7;
            if n > 0 {
                vec![it(if id == 99 { 39 } else { 40 }, n as i8, 0)]
            } else {
                vec![]
            }
        }
        _ => {
            if crate::block::item(id as i32).is_some() {
                one(id as i16, 0)
            } else {
                vec![]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn basic_drops() {
        let pick = Item::new(270, 1, 0);
        assert_eq!(drops(1 << 4, Some(&pick), 0), vec![Item::new(4, 1, 0)]);
        assert!(drops(1 << 4, None, 0).is_empty(), "손으로 돌은 아무것도");
        assert!(drops(56 << 4, Some(&pick), 0).is_empty(), "나무 곡괭이로 다이아 원석은 없음");
        assert_eq!(drops(2 << 4, None, 0), vec![Item::new(3, 1, 0)]);
        assert_eq!(drops((35 << 4) | 14, None, 0), vec![Item::new(35, 1, 14)]);
        assert_eq!(drops((17 << 4) | 4 | 2, None, 0), vec![Item::new(17, 1, 2)]);
        assert!(drops(20 << 4, None, 0).is_empty());
        assert_eq!(drops((43 << 4) | 3, Some(&pick), 0), vec![Item::new(44, 2, 3)]);
    }
}
