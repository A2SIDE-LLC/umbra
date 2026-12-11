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
    drops_inner(state, None, tool, rnd, true)
}

/// ---- fin1165 ---- 칸의 1.16 상태(보존 칸)까지 넘김 — 노획표 block_state_property 속성 비교용. `by_player` = 부순 이가 있음(도구 검사)
pub fn drops_at(state: u16, s16: Option<u32>, tool: Option<&Item>, rnd: u64, by_player: bool) -> Vec<Item> {
    drops_inner(state, s16, tool, rnd, by_player)
}

/// ---- fin1165 ---- 플레이어 없이 부술 때 (정품 1.16 Level.destroyBlock → Block.dropResources · 1.8 adm.b(cj, true) → dropBlockAsItem):
/// 맞는 도구 검사는 Player 쪽(playerDestroy · harvestBlock)에만 있어 여기선 없다 — /setblock … destroy·/fill … destroy 에서
/// 돌·광석·벽돌 … 이 아무것도 안 떨어뜨렸다 (정품 서버 전수 대조 d 칸)
pub fn drops_any(state: u16, rnd: u64) -> Vec<Item> {
    drops_inner(state, None, None, rnd, false)
}

fn drops_inner(state: u16, s16: Option<u32>, tool: Option<&Item>, rnd: u64, check: bool) -> Vec<Item> {
    // ---- isdpack ---- 1.13+ 데이터팩 노획표 minecraft:blocks/<이름> 이 있으면 그 표 (vanilla 팩을 끄면 빈 것)
    if let Some(v) = crate::datapack::loot::block_override16(state, s16, tool, rnd) {
        return v;
    }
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
    // ---- blk1165 ---- 1.16.5 모드: 캘 수 있나 = 정품 1.16 requiresCorrectToolForDrops/isCorrectToolForDrops (flat::dig16) —
    // 1.8 곡괭이 등급표(pick_level)는 네더라이트 곡괭이를 몰라 돌·광석·콘크리트·관찰자 … 를 캐도 드롭이 없었다
    let ok16 = crate::flat::dig16::row(id).filter(|_| crate::v5::block::def(id).is_none()).map(|r| !check || crate::flat::dig16::tool(r, tool).1);
    // ---- isrv12 ---- 1.12 블록 198..=255 (v1122::blocks::drops — 셜커 상자는 타일과 함께 따로)
    if let Some(v) = crate::v1122::blocks::drops(state, ok16.unwrap_or_else(|| !check || pick_level(tool).is_some()), rnd) {
        return v;
    }
    let m = (state & 15) as i16;
    if let Some(ok) = ok16 {
        if !ok {
            return vec![];
        }
    } else if let Some(need) = needs_pick(id).filter(|_| check) {
        match pick_level(tool) {
            Some(l) if l >= need => {}
            _ => return vec![],
        }
    }
    let r = |n: u64| (rnd % n.max(1)) as i32;
    let one = |i: i16, d: i16| vec![it(i, 1, d)];
    let silk = check && crate::enchant::level(tool, crate::enchant::SILK_TOUCH) > 0;
    let fortune = if check && !silk { crate::enchant::level(tool, crate::enchant::FORTUNE).max(0) } else { 0 };
    let mut rng_state = if rnd == 0 { 0x9E37_79B9_7F4A_7C15 } else { rnd };
    fn next_int(state: &mut u64, n: i32) -> i32 {
        if n <= 1 {
            return 0;
        }
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        (*state % n as u64) as i32
    }
    fn ore_mult(state: &mut u64, base: i32, fortune: i32) -> i8 {
        if fortune <= 0 {
            base as i8
        } else {
            let bonus = (next_int(state, fortune + 2) - 1).max(0);
            (base * (bonus + 1)).min(i8::MAX as i32) as i8
        }
    }
    fn crop_bonus(state: &mut u64, fortune: i32) -> i32 {
        let mut extra = 0;
        for _ in 0..fortune {
            if next_int(state, 15) <= 7 {
                extra += 1;
            }
        }
        extra
    }
    // ---- fin1165 ---- 1.16.5 모드: 껍질 나무(17·162 메타 12..15 = oak_wood …)는 정품 노획표대로 그 나무 블록 자체 ·
    // 버섯 줄기(99·100 메타 10·15 = mushroom_stem)는 비단 손길이 없으면 아무것도 (blocks/mushroom_stem)
    if crate::flat::on() {
        if matches!(id, 17 | 162) && m & 12 == 12 {
            let n = if id == 17 { ["oak_wood", "spruce_wood", "birch_wood", "jungle_wood"][(m & 3) as usize] } else { ["acacia_wood", "dark_oak_wood", "acacia_wood", "acacia_wood"][(m & 3) as usize] };
            if let Some((i, d)) = crate::v1165::tables::item12_named(n) {
                return one(i, d);
            }
        }
        if !silk && matches!(id, 99 | 100) && matches!(m, 10 | 15) {
            return vec![];
        }
    }
    if silk {
        match id {
            20 | 79 | 102 | 174 | 2 | 110 | 16 | 21 | 56 | 129 | 153 | 89 | 169 | 130 | 47 | 103 | 30 | 82 | 13 => {
                return one(id as i16, 0);
            }
            73 | 74 => return one(73, 0),
            95 | 160 | 1 | 3 | 31 => return one(id as i16, m),
            18 | 161 => return one(id as i16, m & 3),
            99 | 100 => return one(id as i16, 0),
            78 => return if is_shovel(tool) { one(78, 0) } else { vec![] },
            80 => return if !check || is_shovel(tool) { one(80, 0) } else { vec![] },
            97 => {
                return match m {
                    0 => one(1, 0),
                    1 => one(4, 0),
                    2..=5 => one(98, m - 2),
                    _ => one(1, 0),
                };
            }
            _ => {}
        }
    }
    match id {
        0 | 7 | 8 | 9 | 10 | 11 | 20 | 51 | 52 | 79 | 90 | 92 | 95 | 97 | 102 | 119 | 120 | 160 | 166 | 174 => vec![],
        // aki.a(alz, Random, int) → zy.F 실
        132 => one(287, 0),
        // ---- fin1165 ---- 정품 대조 (setblock destroy 전수): ahp BlockWeb.getItemDropped = 실 · aiv BlockEnderChest = 흑요석 8 ·
        // ajx BlockSeaLantern = 프리즈머린 수정 2 + rand(2) · afs BlockCommandBlock.quantityDropped = 0 · afe BlockAnvil.damageDropped = meta >> 2
        30 => one(287, 0),
        130 => vec![it(49, 8, 0)],
        169 => {
            let add = if fortune > 0 { next_int(&mut rng_state, fortune + 1) } else { 0 };
            vec![it(410, (2 + r(2) + add).clamp(2, 5) as i8, 0)]
        }
        137 => vec![],
        145 => one(145, m >> 2),
        // ahd BlockDoublePlant.getItemDropped: 위 칸 없음 · 큰 풀 1/8 씨앗 · 큰 고사리 없음(1.16 노획표는 큰 고사리도 1/8 씨앗) · 그 밖 자기
        175 if m & 8 != 0 => vec![],
        175 if m & 7 == 2 || m & 7 == 3 => {
            if (m & 7 == 2 || crate::flat::on()) && r(8) == 0 {
                one(295, 0)
            } else {
                vec![]
            }
        }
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
            let denom = (10 - fortune * 3).max(1) as u64;
            if r(denom) == 0 {
                one(318, 0)
            } else {
                one(13, 0)
            }
        }
        16 => vec![it(263, ore_mult(&mut rng_state, 1, fortune), 0)],
        21 => vec![it(351, ore_mult(&mut rng_state, 4 + r(5), fortune), 4)],
        56 => vec![it(264, ore_mult(&mut rng_state, 1, fortune), 0)],
        73 | 74 => {
            let add = if fortune > 0 { next_int(&mut rng_state, fortune + 1) } else { 0 };
            vec![it(331, (4 + r(2) + add) as i8, 0)]
        }
        129 => vec![it(388, ore_mult(&mut rng_state, 1, fortune), 0)],
        153 => vec![it(406, ore_mult(&mut rng_state, 1, fortune), 0)],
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
                v[0].count += (r(3) + crop_bonus(&mut rng_state, fortune)) as i8;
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
        // 플레이어 없이 부숨(/setblock … destroy) 은 도구 검사 없이 눈덩이 4 — 정품 1.8 adm.b(cj,true)→BlockSnowBlock.dropBlockAsItem,
        // 1.16 Level.destroyBlock→dropResources (삽 조건은 플레이어 쪽 harvestBlock·requiresCorrectToolForDrops 에만)
        80 => {
            if !check || is_shovel(tool) {
                vec![it(332, 4, 0)]
            } else {
                vec![]
            }
        }
        82 => vec![it(337, 4, 0)],
        83 => one(338, 0),
        89 => {
            let add = if fortune > 0 { next_int(&mut rng_state, fortune + 1) } else { 0 };
            vec![it(348, (2 + r(3) + add).clamp(2, 4) as i8, 0)]
        }
        47 => vec![it(340, 3, 0)],
        93 | 94 => one(356, 0),
        149 | 150 => one(404, 0),
        103 => {
            let add = if fortune > 0 { next_int(&mut rng_state, fortune + 1) } else { 0 };
            vec![it(360, (3 + r(5) + add).clamp(3, 9) as i8, 0)]
        }
        104 | 105 => vec![],
        115 => vec![it(372, if m >= 3 { (2 + r(3) + crop_bonus(&mut rng_state, fortune)) as i8 } else { 1 }, 0)],
        117 => one(379, 0),
        118 => one(380, 0),
        123 | 124 => one(123, 0),
        140 => one(390, 0),
        141 => vec![it(391, if m >= 7 { (1 + r(4) + crop_bonus(&mut rng_state, fortune)) as i8 } else { 1 }, 0)],
        142 => vec![it(392, if m >= 7 { (1 + r(4) + crop_bonus(&mut rng_state, fortune)) as i8 } else { 1 }, 0)],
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

/// ---- fin1165 ---- 1.16.5 모드: 1.8 번호 하나에 1.16 블록 여럿이 걸린 것 (보존 칸 이름 `n`) — 떨굼을 그 1.16 아이템으로
pub fn fix16(id: u16, n: &str, list: &mut Vec<Item>) {
    let named = |n: &str, c: i8| crate::v1165::tables::item12_named(n).map(|(i, d)| it(i, c, d));
    match id {
        // 표지판 나무 종류 (blocks/<나무>_sign — 벽 표지판도 같은 아이템)
        63 | 68 if n.ends_with("_sign") => {
            if let Some(x) = named(&n.replace("_wall_sign", "_sign"), 1) {
                *list = vec![x];
            }
        }
        // 침대 색 (blocks/<색>_bed)
        26 if !list.is_empty() && n.ends_with("_bed") => {
            if let Some(x) = named(n, 1) {
                *list = vec![x];
            }
        }
        // 매끈한 돌·사암·석영·붉은 사암 = 1.8 겹 반 블록 (반 블록 둘) 이 1.16 에선 꽉 찬 블록 자체
        43 | 181 if n.starts_with("smooth_") => {
            if let Some(x) = named(n, 1) {
                *list = vec![x];
            }
        }
        // 1.14 돌 반 블록 (stone_slab) 은 1.8 44:0 (= smooth_stone_slab) 칸 + 보존 칸
        44 if n == "stone_slab" => {
            for x in list.iter_mut() {
                if let Some(y) = named(n, x.count) {
                    *x = y;
                }
            }
        }
        _ => {}
    }
}

/// ---- fin1165 ---- 깃발 타일 → 떨굴 깃발 (aea BlockBanner.harvestBlock·dropBlockAsItemWithChance: 손상값 = Base, BlockEntityTag = 타일 (x·y·z·id 뺌)).
/// 1.16.5 모드는 노획표 copy_nbt 처럼 Patterns 만 (색은 블록 = 손상값)
pub fn banner_item(t: &crate::nbt::Compound, v16: bool) -> Option<Item> {
    let mut b = it(425, 1, (t.int("Base") & 15) as i16);
    let mut be = crate::nbt::Compound::new();
    if let Some(p) = t.get("Patterns").filter(|p| matches!(p, crate::nbt::Tag::List(_, l) if !l.is_empty())) {
        be.set("Patterns", p.clone());
    }
    if !v16 {
        be.set("Base", crate::nbt::Tag::Int(t.int("Base") as i32));
    }
    if !be.0.is_empty() {
        let mut tag = crate::nbt::Compound::new();
        tag.set("BlockEntityTag", crate::nbt::Tag::Compound(be));
        b.tag = Some(tag);
    }
    Some(b)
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

    #[test]
    fn silk_touch_drops() {
        let mut pick = Item::new(278, 1, 0);
        crate::enchant::add(&mut pick, crate::enchant::SILK_TOUCH, 1);
        let mut shovel = Item::new(277, 1, 0);
        crate::enchant::add(&mut shovel, crate::enchant::SILK_TOUCH, 1);

        assert_eq!(drops(20 << 4, Some(&pick), 0), vec![Item::new(20, 1, 0)]);
        assert_eq!(drops(102 << 4, Some(&pick), 0), vec![Item::new(102, 1, 0)]);
        assert_eq!(drops((95 << 4) | 14, Some(&pick), 0), vec![Item::new(95, 1, 14)]);
        assert_eq!(drops((160 << 4) | 3, Some(&pick), 0), vec![Item::new(160, 1, 3)]);
        assert_eq!(drops(79 << 4, Some(&pick), 0), vec![Item::new(79, 1, 0)]);
        assert_eq!(drops(174 << 4, Some(&pick), 0), vec![Item::new(174, 1, 0)]);
        assert_eq!(drops(2 << 4, Some(&shovel), 0), vec![Item::new(2, 1, 0)]);
        assert_eq!(drops(110 << 4, Some(&shovel), 0), vec![Item::new(110, 1, 0)]);
        assert_eq!(drops((3 << 4) | 2, Some(&shovel), 0), vec![Item::new(3, 1, 2)]);
        assert_eq!(drops(1 << 4, Some(&pick), 0), vec![Item::new(1, 1, 0)]);
        assert_eq!(drops(56 << 4, Some(&pick), 0), vec![Item::new(56, 1, 0)]);
        assert_eq!(drops(74 << 4, Some(&pick), 0), vec![Item::new(73, 1, 0)]);
        assert_eq!(drops(130 << 4, Some(&pick), 0), vec![Item::new(130, 1, 0)]);
        assert_eq!(drops(89 << 4, Some(&pick), 0), vec![Item::new(89, 1, 0)]);
        assert_eq!(drops(169 << 4, Some(&pick), 0), vec![Item::new(169, 1, 0)]);
        assert_eq!(drops(47 << 4, Some(&pick), 0), vec![Item::new(47, 1, 0)]);
        assert_eq!(drops((18 << 4) | 5, Some(&pick), 0), vec![Item::new(18, 1, 1)]);
        assert_eq!(drops(99 << 4, Some(&pick), 0), vec![Item::new(99, 1, 0)]);
        assert_eq!(drops(103 << 4, Some(&pick), 0), vec![Item::new(103, 1, 0)]);
        assert_eq!(drops(30 << 4, Some(&pick), 0), vec![Item::new(30, 1, 0)]);
        assert_eq!(drops(82 << 4, Some(&shovel), 0), vec![Item::new(82, 1, 0)]);
        assert_eq!(drops(78 << 4, Some(&shovel), 0), vec![Item::new(78, 1, 0)]);
        assert_eq!(drops(80 << 4, Some(&shovel), 0), vec![Item::new(80, 1, 0)]);
    }

    #[test]
    fn fortune_drops() {
        let mut pick3 = Item::new(278, 1, 0);
        crate::enchant::add(&mut pick3, crate::enchant::FORTUNE, 3);
        let mut shovel3 = Item::new(277, 1, 0);
        crate::enchant::add(&mut shovel3, crate::enchant::FORTUNE, 3);

        // Fortune III diamond ore can yield up to 4 diamonds across seeds
        let mut max_dia = 0;
        for s in 1..200u64 {
            let d = drops(56 << 4, Some(&pick3), s);
            assert_eq!(d.len(), 1);
            assert_eq!(d[0].id, 264);
            assert!((1..=4).contains(&d[0].count));
            max_dia = max_dia.max(d[0].count);
        }
        assert!(max_dia >= 2, "Fortune III should multiply diamond drops");

        // Fortune III gravel always drops flint (318)
        for s in 0..30u64 {
            assert_eq!(drops(13 << 4, Some(&shovel3), s), vec![Item::new(318, 1, 0)]);
        }

        // Glowstone clamped to 2..=4, sea lantern clamped to 2..=5, melon clamped to 3..=9
        for s in 1..100u64 {
            let g = drops(89 << 4, Some(&pick3), s)[0].count;
            assert!((2..=4).contains(&g));
            let sl = drops(169 << 4, Some(&pick3), s)[0].count;
            assert!((2..=5).contains(&sl));
            let ml = drops(103 << 4, Some(&pick3), s)[0].count;
            assert!((3..=9).contains(&ml));
        }

        // Mature wheat (59:7) with Fortune III yields extra seeds beyond base 1..=3
        let mut max_seeds = 0;
        for s in 1..200u64 {
            let w = drops((59 << 4) | 7, Some(&pick3), s);
            assert_eq!(w[0].id, 295);
            max_seeds = max_seeds.max(w[0].count);
        }
        assert!(max_seeds > 3, "Fortune III should grant extra wheat seeds");
    }
}
