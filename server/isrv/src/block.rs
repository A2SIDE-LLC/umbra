//! 블록·아이템 표 (tools/isrv-gen-tables.py 가 data/*.json 에서 만든 tables.rs) 와 작은 도우미.

pub struct BlockRow {
    pub name: &'static str,
    /// afh.r lightValue (0..15)
    pub light: u8,
    /// afh.s lightOpacity (0..255)
    pub opacity: u8,
    /// afh.v blockHardness (-1 = 못 부숨)
    pub hardness: f32,
    /// afh.c() isOpaqueCube 이면서 꽉 찬 블록
    pub opaque_cube: bool,
    /// Material.isSolid
    pub solid: bool,
    /// Material.isLiquid
    pub liquid: bool,
    /// Material.blocksMovement
    pub blocks_move: bool,
    /// meta → 같은 상태의 정규 meta (getMetaFromState(getStateFromMeta(m))), 255 = 없는 상태
    pub metas: [u8; 16],
    pub known: bool,
}

pub struct ItemRow {
    pub id: u16,
    pub name: &'static str,
    pub stack: i32,
    /// 블록 아이템이면 블록 id
    pub block: i32,
    pub max_damage: i32,
}

include!("tables.rs");

/// 256 이상인데 이 스레드에 v5 묶음이 없거나 그 번호가 없을 때 (예전 `id & 0xFF` 는 정품 블록처럼 굴었다 — mods-v5.md §10 미확인 고침)
static UNKNOWN: BlockRow = BlockRow { name: "unknown", light: 0, opacity: 0, hardness: 0.0, opaque_cube: false, solid: false, liquid: false, blocks_move: false, metas: [255; 16], known: false };

#[inline]
pub fn row(id: u16) -> &'static BlockRow {
    if id < 256 {
        // ---- isrv12 ---- 1.12 블록 198..=255 (1.12.2 서버 세계에만 있다 — 다른 버전은 청크 읽기가 낮춘다)
        if id >= crate::v1122::blocks::FIRST {
            if let Some(r) = crate::v1122::blocks::row(id) {
                return r;
            }
        }
        return &BLOCKS[id as usize];
    }
    // ---- isflat ---- 1.16.5 모드의 확장 블록 (3072..) — 1.16 정품 값 줄 (flat/mod.rs)
    if let Some(r) = crate::flat::row(id) {
        return r;
    }
    // ---- mods v5 2단계 ---- v5 블록은 자기 줄 (빛·불투명·단단함·충돌 여부). v5 없는 세계엔 256 이상 칸이 없다 (청크 읽기가 지움)
    crate::v5::block::with(|s| s.rows(id).map(|r| r.block)).unwrap_or(&UNKNOWN)
}

pub fn item(id: i32) -> Option<&'static ItemRow> {
    match ITEMS.binary_search_by_key(&id, |r| r.id as i32) {
        Ok(i) => Some(&ITEMS[i]),
        // ---- s1122 ---- 1.12.2 서버에만 있는 아이템 (방패 442·겉날개 443·토템 449) — v5 블록 번호 범위(256..)와 겹치므로 먼저 본다.
        // 1.8.9 서버에서는 늘 None 이라 아래 갈래 그대로
        Err(_) if crate::v1122::item::row(id).is_some() => crate::v1122::item::row(id),
        // ---- isflat ---- 1.16.5 모드의 확장 아이템 (3800..)
        Err(_) if crate::flat::item_row(id).is_some() => crate::flat::item_row(id),
        // v5 블록 아이템 (id = 블록 번호)
        Err(_) if (crate::v5::BLOCK_MIN as i32..=crate::v5::BLOCK_MAX as i32).contains(&id) => crate::v5::block::with(|s| s.rows(id as u16).map(|r| r.item)),
        // ---- mods v5 4단계 ---- v5 아이템 (최대 개수·내구도 — 자리표시도 줄은 있다: 스택 보존)
        Err(_) if (crate::v5::ITEM_MIN as i32..=crate::v5::ITEM_MAX as i32).contains(&id) => crate::v5::item::row(id),
        Err(_) => None,
    }
}

pub fn item_by_name(name: &str) -> Option<&'static ItemRow> {
    if let Some((ns, _)) = name.split_once(':').filter(|(ns, _)| *ns != "minecraft") {
        let _ = ns;
        return crate::v5::block::with(|s| s.num(name).and_then(|n| s.rows(n)).map(|r| r.item))
            // ---- mods v5 4단계 ---- v5 아이템 이름
            .or_else(|| crate::v5::item::with(|s| s.num(name).and_then(|n| s.row(n))));
    }
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    // ---- 버전 사슬 ---- 1.8.9 표 → (1.12.2 서버면) 1.12.2 에만 있는 표, 그다음 그 버전 등록에 있는지 (1.7.10 adb 에 없는 아이템은
    // 이름으로 못 찾는다 — 명령 /give·/clear 등이 「그런 아이템 없음」). 버전 표 고르기는 ver.rs SrvVer::has_item 한 곳
    ITEMS.iter().find(|r| r.name == n).or_else(|| crate::v1122::item::row_by_name(n)).filter(|r| crate::ver::current().has_item(r.id as i32, 0))
        // ---- isflat ---- 1.16 새 아이템 이름 (1.16.5 모드)
        .or_else(|| crate::flat::item_by_name(n))
}

pub fn block_by_name(name: &str) -> Option<u16> {
    if name.split_once(':').is_some_and(|(ns, _)| ns != "minecraft") {
        return crate::v5::block::with(|s| s.num(name));
    }
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    // ---- 버전 사슬 ---- 1.7.10 aji 등록에 없는 블록은 이름으로 못 찾는다 (/setblock 등)
    BLOCKS.iter().position(|b| b.known && b.name == n).map(|i| i as u16)
        // ---- isrv12 ---- 1.12.2 서버면 1.12 블록 이름도 (aow 등록 이름)
        .or_else(|| crate::v1122::item::on().then(|| crate::v1122::blocks::block_by_name(n)).flatten())
        .filter(|&id| crate::ver::current().has_block(id, 0))
        // ---- isflat ---- 1.16 새 블록 이름 (1.16.5 모드)
        .or_else(|| crate::flat::block_by_name(n))
}

pub const AIR: u16 = 0;

/// Material.isReplaceable (정품 Material 의 replaceable 표시: 공기·물·용암·풀·덩굴·눈·불·고사리·마른덤불·이중식물)
pub fn replaceable(id: u16) -> bool {
    matches!(id, 0 | 8 | 9 | 10 | 11 | 31 | 32 | 51 | 78 | 106 | 175)
        // ---- isflat ---- 1.16.5 모드 확장 블록: 정품 Material.isReplaceable (해초·뒤틀린 뿌리 …)
        || (id >= crate::flat::EXT_FIRST && crate::flat::row(id).is_some() && crate::flat::st(id << 4).is_some_and(|s| s.fl & crate::flat::F_REPLACE != 0))
}

/// 이 표에 없는(1.8.9 에 없는) 블록 id 를 공기로
pub fn sanitize(state: u16) -> u16 {
    let id = state >> 4;
    // ---- isrv12 ---- 1.12 블록: 1.12.2 서버면 정품에 있는 상태만 그대로, 다른 버전 서버면 가까운 1.8.9 블록으로 (v1122::blocks::down)
    if (crate::v1122::blocks::FIRST..=crate::v1122::blocks::LAST).contains(&id) && !BLOCKS[id as usize].known {
        return if crate::v1122::item::on() {
            if crate::v1122::blocks::valid(state) { state } else { 0 }
        } else {
            crate::v1122::blocks::down(state)
        };
    }
    // ---- isflat ---- 1.16.5 모드의 확장 블록은 그대로
    if crate::flat::row(id).is_some() {
        return if crate::flat::ext(state).is_some() { state } else { 0 };
    }
    if id > 255 || !BLOCKS[id as usize].known {
        0
    } else {
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tables_are_sane() {
        assert_eq!(row(1).name, "stone");
        assert_eq!(row(89).light, 15);
        assert_eq!(row(20).opacity, 0);
        assert!(row(1).opaque_cube);
        assert_eq!(item(1).unwrap().block, 1);
        assert_eq!(item(280).unwrap().name, "stick");
        assert_eq!(item_by_name("minecraft:diamond_sword").unwrap().id, 276);
        assert!(ITEMS.windows(2).all(|w| w[0].id < w[1].id));
        assert_eq!(block_by_name("glass"), Some(20));
    }
}
