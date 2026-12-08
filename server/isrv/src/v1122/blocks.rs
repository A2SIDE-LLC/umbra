//! 1.9~1.12 에 생긴 블록 198..=255 (정품 1.12.2 aow 등록) — 서버 쪽 규칙. 레인 isrv12, 지도 docs/lanes/isrv-v1122.md §7.
//!
//! - 표: `v1122/tables.rs` (tools/isrv-gen-1122.py 가 클라 레인의 정품 덤프 data/blocks1122·phys1122·items1122.json 에서 만든 것).
//! - 1.12.2 서버에서만 이 번호들이 세계에 있다: 청크 읽기(`block::sanitize`)가 1.12.2 서버면 그대로 두고,
//!   1.8.9·1.7.10 서버면 [`down`] 으로 가장 가까운 1.8.9 블록으로 낮춘다 (정품 1.8.9 는 모르는 번호를 공기로 읽는다 — 우리 안전장치).
//! - 놓기 [`placement`] 는 각 블록 클래스 getStateForPlacement `a(amu, et, fa, float, float, float, int, vp)` 를,
//!   드롭 [`drops`] 은 getItemDropped `a(awt, Random, int)`·quantityDropped `a(Random)`·dropBlockAsItemWithChance 를 옮겼다.

use super::tables::{BLOCKS12, ITEMS12};
use crate::block::{BlockRow, ItemRow};
use crate::place::{horizontal_index, opposite, Placement};
use crate::proto::Item;

pub const FIRST: u16 = 198;
pub const LAST: u16 = 255;

pub const END_ROD: u16 = 198;
pub const CHORUS_PLANT: u16 = 199;
pub const CHORUS_FLOWER: u16 = 200;
pub const PURPUR_PILLAR: u16 = 202;
pub const PURPUR_STAIRS: u16 = 203;
pub const PURPUR_DOUBLE_SLAB: u16 = 204;
pub const PURPUR_SLAB: u16 = 205;
pub const BEETROOTS: u16 = 207;
pub const GRASS_PATH: u16 = 208;
pub const FROSTED_ICE: u16 = 212;
pub const MAGMA: u16 = 213;
pub const BONE_BLOCK: u16 = 216;
pub const OBSERVER: u16 = 218;
pub const SHULKER_FIRST: u16 = 219;
pub const SHULKER_LAST: u16 = 234;
pub const GLAZED_FIRST: u16 = 235;
pub const GLAZED_LAST: u16 = 250;
pub const CONCRETE: u16 = 251;
pub const CONCRETE_POWDER: u16 = 252;

/// 이 스레드 서버가 1.12.2 인가
#[inline]
pub fn on() -> bool {
    super::item::on()
}

#[inline]
pub fn is_new(id: u16) -> bool {
    (FIRST..=LAST).contains(&id)
}

pub fn is_shulker(id: u16) -> bool {
    (SHULKER_FIRST..=SHULKER_LAST).contains(&id)
}

/// 1.12 블록 줄 (198..=255 이고 정품 등록에 있는 번호). 서버 버전과 무관 — 이 번호는 1.12.2 서버 세계에만 있다
pub fn row(id: u16) -> Option<&'static BlockRow> {
    if !is_new(id) {
        return None;
    }
    Some(&BLOCKS12[(id - FIRST) as usize]).filter(|r| r.known)
}

pub fn block_by_name(n: &str) -> Option<u16> {
    BLOCKS12.iter().position(|r| r.known && r.name == n).map(|i| i as u16 + FIRST)
}

pub fn item_row(id: i32) -> Option<&'static ItemRow> {
    ITEMS12.iter().find(|r| r.id as i32 == id)
}

pub fn item_by_name(n: &str) -> Option<&'static ItemRow> {
    ITEMS12.iter().find(|r| r.name == n)
}

/// 정품 1.12.2 에 있는 상태인가 (aow.i BLOCK_STATE_IDS — 표의 metas 가 255 면 없음 → 정품 클라는 공기로 읽음)
pub fn valid(state: u16) -> bool {
    row(state >> 4).is_some_and(|r| r.metas[(state & 15) as usize] != 255)
}

// ───────── 1.12 → 1.8.9 낮추기 (1.12 세계를 1.8.9·1.7.10 서버로 열 때) ─────────

/// 1.12 블록 상태 → 가장 가까운 1.8.9 블록 상태. **정품에 없는 경우의 우리 안전장치** (정품 1.8.9 는 공기).
/// 고른 기준: 모양(계단·반블록·기둥 축·횃불 방향)이 같은 것을 먼저, 그다음 색. 표는 docs/lanes/isrv-v1122.md §7.2
pub fn down(state: u16) -> u16 {
    let (id, m) = (state >> 4, state & 15);
    if !is_new(id) {
        return state;
    }
    // 기둥 축 aow 상태 meta: y 0, x 4, z 8 → 석영 기둥 155: 2 y, 3 x, 4 z
    let pillar = |m: u16| match m & 12 {
        4 => 3,
        8 => 4,
        _ => 2,
    };
    let (nid, nm): (u16, u16) = match id {
        // 엔드 막대 (facing 0 아래 1 위 2 북 3 남 4 서 5 동) → 횃불 (1 동 2 서 3 남 4 북 5 위)
        END_ROD => (50, match m {
            2 => 4,
            3 => 3,
            4 => 2,
            5 => 1,
            _ => 5,
        }),
        CHORUS_PLANT | CHORUS_FLOWER => (35, 10), // 보라 양털
        201 => (159, 2),                          // 보라 블록 → 자홍 굳은 점토
        PURPUR_PILLAR => (159, 2),
        PURPUR_STAIRS => (156, m & 7),            // 석영 계단 (같은 meta 꼴)
        PURPUR_DOUBLE_SLAB => (43, 7),            // 석영 겹반블록
        PURPUR_SLAB => (44, 7 | (m & 8)),         // 석영 반블록 (위/아래 유지)
        206 => (121, 0),                          // 엔드 벽돌 → 엔드 돌
        BEETROOTS => (59, [0, 2, 4, 7][(m & 3) as usize]), // 비트 나이 0..3 → 밀 0..7
        GRASS_PATH => (3, 1),                     // 흙길 → 거친 흙
        209 | 217 | 255 => (0, 0),                // 엔드 관문·구조물 공허·구조물 블록 → 공기
        210 | 211 => (137, 0),                    // 반복·연쇄 명령 블록 → 명령 블록
        FROSTED_ICE => (79, 0),                   // 서리 얼음 → 얼음
        MAGMA => (87, 0),                         // 마그마 → 네더랙
        214 => (35, 14),                          // 네더 사마귀 블록 → 빨강 양털
        215 => (112, 0),                          // 붉은 네더 벽돌 → 네더 벽돌
        BONE_BLOCK => (155, pillar(m)),           // 뼈 블록 → 석영 기둥 (축 유지)
        OBSERVER => (4, 0),                       // 관찰자 → 조약돌
        // 셜커 상자 → 상자 (방향 2..5 유지, 위/아래는 북). 내용물은 chunk.rs 가 타일 id 를 Chest 로 바꿔 지킨다
        SHULKER_FIRST..=SHULKER_LAST => (54, if (2..=5).contains(&m) { m } else { 2 }),
        GLAZED_FIRST..=GLAZED_LAST => (159, id - GLAZED_FIRST), // 유약 테라코타 → 같은 색 굳은 점토
        CONCRETE | CONCRETE_POWDER => (35, m),    // 콘크리트(가루) → 같은 색 양털
        _ => (0, 0),
    };
    nid << 4 | nm
}

// ───────── 놓기 ─────────

/// 1.12 블록 아이템을 놓을 때의 상태. `None` = 1.12 블록이 아님(1.8.9 규칙으로). `Some(None)` = 못 놓음.
/// pf = 플레이어 수평 방향 (place::player_facing). 계단(203)·반블록(205)은 place.rs 의 1.8.9 계단·반블록 규칙 표에 넣었다.
/// 관찰자·명령 블록의 위/아래 보기(fa.a(et, vp))는 눈 높이가 있어야 해서 tick.rs place 의 피스톤 갈래에서 고친다.
pub fn placement(id: u16, damage: i16, clicked_state: u16, face: u8, pf: u8) -> Option<Option<Placement>> {
    if !is_new(id) || id == PURPUR_STAIRS || id == PURPUR_SLAB {
        return None;
    }
    let dmg = damage as u16 & 15;
    let st = |m: u16| Some(Some(Placement { state: (id << 4) | (m & 15), extra: None, at_clicked: false }));
    match id {
        // aqj.a: 누른 면 쪽. 대고 놓은 칸(= 누른 칸)이 같은 쪽을 보는 엔드 막대면 반대쪽
        END_ROD => {
            let f = if clicked_state >> 4 == END_ROD && (clicked_state & 15) as u8 == face { opposite(face) } else { face };
            st(f as u16)
        }
        // atl.a (보라 기둥) · aoy(뼈 블록, atl 과 같은 BlockRotatedPillar): 축 = 누른 면 축 — meta y 0, x 4, z 8
        PURPUR_PILLAR | BONE_BLOCK => st(match face {
            0 | 1 => 0,
            4 | 5 => 4,
            _ => 8,
        }),
        // atr.a: FACING = 누른 면 (meta = facing 번호)
        SHULKER_FIRST..=SHULKER_LAST => st(face as u16),
        // aqz.a: placer.bt() 수평 방향의 반대 (meta = 수평 번호 남0 서1 북2 동3)
        GLAZED_FIRST..=GLAZED_LAST => st(horizontal_index(opposite(pf))),
        // apn·apq: 색 = 손상값
        CONCRETE | CONCRETE_POWDER => st(dmg),
        // 관찰자(asl)·명령 블록(apo)은 tick.rs 에서 facing 을 정한다 — 여기선 0
        // 그 밖(보라 블록·엔드 벽돌·마그마·네더 사마귀 블록·붉은 네더 벽돌·흙길·코러스·구조물)은 기본 상태
        _ => st(0),
    }
}

/// 받침이 필요한 1.12 블록 (아래 칸)
pub fn needs_support_below(id: u16) -> bool {
    id == BEETROOTS
}

/// 아이템 → 놓는 블록 (ItemSeeds 류: 비트 씨앗 air.cV 435 → 비트 aox.cZ 207, 경작지 위에만 — ajd.a)
pub fn item_block(item: i16) -> Option<u16> {
    match item {
        435 => Some(BEETROOTS),
        _ => None,
    }
}

// ───────── 드롭 ─────────

fn next(r: &mut u64) -> u64 {
    *r ^= *r << 13;
    *r ^= *r >> 7;
    *r ^= *r << 17;
    *r
}

/// 곡괭이가 있어야 떨어지는가 (Material rock·iron 의 isToolNotRequired 거짓 — bcz.e·f). 등급은 모두 0 (나무 곡괭이부터)
pub fn needs_pick(id: u16) -> bool {
    // phys1122 mat: e = rock, f = iron
    matches!(id, 201..=206 | 210 | 211 | 213 | 215 | 216 | 218 | 235..=251 | 255)
}

/// 1.12 블록의 드롭 (`None` = 1.12 블록이 아님). 셜커 상자는 여기서 비고, 타일과 함께 [`shulker_item`] 로 떨군다 (atr.b breakBlock).
pub fn drops(state: u16, has_pick: bool, rnd: u64) -> Option<Vec<Item>> {
    let id = state >> 4;
    if !is_new(id) {
        return None;
    }
    let m = (state & 15) as i16;
    let mut r = rnd | 1;
    if needs_pick(id) && !has_pick {
        return Some(vec![]);
    }
    let one = |i: i16, d: i16| vec![Item::new(i, 1, d)];
    Some(match id {
        // apk.a(awt, Random, int) = air.cT 코러스 열매, a(Random) = nextInt(2)
        CHORUS_PLANT => {
            if next(&mut r) % 2 == 1 {
                one(432, 0)
            } else {
                vec![]
            }
        }
        // apj: getItemDropped 공기, harvestBlock 이 자기 아이템을 하나 떨굼 (a(amu, aed, …) → a(amu, et, aip(ain.a(this))))
        CHORUS_FLOWER => one(200, 0),
        // asz: 보라 반블록 aox.cX (겹반블록은 aox.cX 2개 — arf.a(Random) = 2)
        PURPUR_DOUBLE_SLAB => vec![Item::new(205, 2, 0)],
        PURPUR_SLAB => one(205, 0),
        // aov/aps: 다 자라면(나이 3) 비트 하나 + (3 + 행운) 번 nextInt(2×3) ≤ 3 이면 씨앗, 아니면 씨앗 하나
        BEETROOTS => {
            let age = (m & 3) as u64;
            if age >= 3 {
                let mut v = vec![Item::new(434, 1, 0)];
                let mut seeds = 0;
                for _ in 0..3 {
                    if next(&mut r) % 6 <= 3 {
                        seeds += 1;
                    }
                }
                if seeds > 0 {
                    v.push(Item::new(435, seeds, 0));
                }
                v
            } else {
                one(435, 0)
            }
        }
        // arc.a: aox.d 흙 (variant dirt)
        GRASS_PATH => one(3, 0),
        // 엔드 관문(aqg a(Random)=0)·명령 블록(apo 0)·구조물 블록/공허(aul·aum)·서리 얼음(aqt, 얼음 = 0)
        209 | 210 | 211 | 212 | 217 | 255 => vec![],
        SHULKER_FIRST..=SHULKER_LAST => vec![],
        // 콘크리트·가루: d(awt) damageDropped = 색
        CONCRETE | CONCRETE_POWDER => one(id as i16, m),
        // 엔드 막대·보라 블록·기둥·계단·엔드 벽돌·마그마·네더 사마귀 블록·붉은 네더 벽돌·뼈 블록·관찰자·유약 테라코타: 자기 자신 (meta 0)
        _ => one(id as i16, 0),
    })
}

// ───────── 셜커 상자 (atr · awb TileEntityShulkerBox) ─────────

pub const SHULKER_TE: &str = "ShulkerBox";

/// atr.b breakBlock: 타일이 비워지지 않았고(r()) 떨굴 것이면(F(): 창작으로 부수지 않았거나·비지 않았거나·이름이 있으면)
/// 그 색 셜커 상자 아이템에 BlockEntityTag(= awb.f(fy): Items) 를 담아, 이름이 있으면 아이템 이름으로 옮겨 떨군다.
pub fn shulker_item(id: u16, items: &[Option<Item>], name: Option<&str>, creative: bool) -> Option<Item> {
    let empty = items.iter().all(|i| i.is_none());
    if creative && empty && name.is_none() {
        return None;
    }
    let mut it = Item::new(id as i16, 1, 0);
    let mut tag = crate::nbt::Compound::new();
    if !empty {
        let list: Vec<crate::nbt::Tag> = items.iter().enumerate().filter_map(|(k, x)| x.as_ref().map(|x| crate::nbt::Tag::Compound(x.to_nbt(Some(k as i8))))).collect();
        let mut bet = crate::nbt::Compound::new();
        bet.set("Items", crate::nbt::Tag::List(10, list));
        tag.set("BlockEntityTag", crate::nbt::Tag::Compound(bet));
    }
    if let Some(n) = name {
        let mut d = crate::nbt::Compound::new();
        d.set("Name", crate::nbt::Tag::Str(n.to_string()));
        tag.set("display", crate::nbt::Tag::Compound(d));
    }
    if !tag.0.is_empty() {
        it.tag = Some(tag);
    }
    Some(it)
}

/// 셜커 상자 아이템의 BlockEntityTag.Items (놓을 때 aip → 타일, ItemBlock.a(amu, aed, et, aip) setTileEntityNBT)
pub fn shulker_items_of(it: &Item) -> Option<Vec<Option<Item>>> {
    let bet = it.tag.as_ref()?.compound("BlockEntityTag")?;
    let mut v = vec![None; 27];
    for t in bet.list("Items") {
        if let Some(c) = t.compound() {
            let s = (c.int("Slot") & 255) as usize;
            if s < 27 {
                v[s] = Item::from_nbt(c);
            }
        }
    }
    Some(v)
}

/// awg SlotShulkerBox.a(aip): 셜커 상자 안에 셜커 상자는 못 넣는다 (aow.a(ain) instanceof atr)
pub fn shulker_slot_accepts(it: &Item) -> bool {
    !is_shulker(it.id as u16)
}

// ───────── 마그마 (arw) ─────────

/// arw.a(amu, et, vg) onEntityWalk: 불에 안 타는 몸이 아니고, 서리 걷기(alm.i)가 없으면 ur.e hotFloor 1.0
pub fn magma_hurts(fire_immune: bool, frost_walker: bool) -> bool {
    !fire_immune && !frost_walker
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table_matches_vanilla_register() {
        // aow.java 838-893 등록 줄 그대로
        assert_eq!(row(198).unwrap().name, "end_rod");
        assert_eq!(row(219).unwrap().name, "white_shulker_box");
        assert_eq!(row(234).unwrap().name, "black_shulker_box");
        assert_eq!(row(250).unwrap().name, "black_glazed_terracotta");
        assert_eq!(row(252).unwrap().name, "concrete_powder");
        assert!(row(253).is_none() && row(254).is_none());
        assert_eq!(row(213).unwrap().light, 3, "arw a(0.2F) → 빛 3");
        assert_eq!(row(251).unwrap().hardness, 1.8);
        assert_eq!(block_by_name("observer"), Some(218));
        assert_eq!(item_row(442).unwrap().max_damage, 336);
        assert_eq!(item_by_name("totem_of_undying").unwrap().id, 449);
        assert_eq!(item_by_name("white_shulker_box").unwrap().stack, 1);
        assert!(valid((200 << 4) | 5) && !valid((200 << 4) | 6), "코러스 꽃 나이 0..5");
    }
    #[test]
    fn placement_rules() {
        let s = |id, d, c, f, pf| placement(id, d, c, f, pf).unwrap().unwrap().state;
        // 엔드 막대: 동쪽 면 → 5, 동쪽 보는 엔드 막대에 대면 반대(서 4)
        assert_eq!(s(198, 0, 0, 5, 2), (198 << 4) | 5);
        assert_eq!(s(198, 0, (198 << 4) | 5, 5, 2), (198 << 4) | 4);
        // 셜커: 누른 면 (아래 면 0)
        assert_eq!(s(225, 0, 0, 0, 2), 225 << 4);
        // 유약 테라코타: 북(2) 보면 반대 남 → 수평 번호 0
        assert_eq!(s(235, 0, 0, 1, 2), 235 << 4);
        assert_eq!(s(235, 0, 0, 1, 5), (235 << 4) | 1, "동 보면 서 → 1");
        // 뼈 블록 축
        assert_eq!(s(216, 0, 0, 4, 2), (216 << 4) | 4);
        assert_eq!(s(251, 14, 0, 1, 2), (251 << 4) | 14);
        assert!(placement(203, 0, 0, 1, 2).is_none() && placement(54, 0, 0, 1, 2).is_none());
    }
    #[test]
    fn drops_and_down() {
        assert_eq!(drops(208 << 4, false, 7).unwrap(), vec![Item::new(3, 1, 0)]);
        assert_eq!(drops(251 << 4 | 3, false, 7).unwrap(), vec![], "콘크리트는 곡괭이");
        assert_eq!(drops(251 << 4 | 3, true, 7).unwrap(), vec![Item::new(251, 1, 3)]);
        assert_eq!(drops(204 << 4, true, 7).unwrap(), vec![Item::new(205, 2, 0)]);
        assert_eq!(drops(252 << 4 | 9, false, 7).unwrap(), vec![Item::new(252, 1, 9)]);
        assert_eq!(drops(207 << 4 | 1, false, 7).unwrap(), vec![Item::new(435, 1, 0)]);
        assert_eq!(drops(207 << 4 | 3, false, 7).unwrap()[0], Item::new(434, 1, 0));
        assert!(drops(5 << 4, false, 7).is_none());
        assert_eq!(down((216 << 4) | 4), (155 << 4) | 3);
        assert_eq!(down((205 << 4) | 8), (44 << 4) | 15);
        assert_eq!(down((240 << 4) | 1), (159 << 4) | 5);
        assert_eq!(down((198 << 4) | 2), (50 << 4) | 4);
        assert_eq!(down(1 << 4), 1 << 4);
        for id in FIRST..=LAST {
            for m in 0..16 {
                assert!(down(id << 4 | m) >> 4 < FIRST, "{id}:{m}");
            }
        }
    }
    #[test]
    fn shulker_item_rules() {
        let mut items = vec![None; 27];
        assert!(shulker_item(220, &items, None, true).is_none(), "창작·빈 상자·이름 없음 → 안 떨굼");
        assert_eq!(shulker_item(220, &items, None, false).unwrap(), Item::new(220, 1, 0));
        items[3] = Some(Item::new(264, 5, 0));
        let it = shulker_item(220, &items, Some("box"), true).unwrap();
        let back = shulker_items_of(&it).unwrap();
        assert_eq!(back[3], Some(Item::new(264, 5, 0)));
        assert!(!shulker_slot_accepts(&Item::new(225, 1, 0)) && shulker_slot_accepts(&Item::new(54, 1, 0)));
    }
}
