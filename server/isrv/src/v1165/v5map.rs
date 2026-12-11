//! ---- content1165 ---- 1.16.5 와이어의 모드 v5 번호 (docs/lanes/content1165.md §2).
//!
//! 서버 속·클라 엔진 속 번호는 버전과 상관없이 세계 번호표 그대로다 (블록 `id<<4|meta`, 아이템 i16, 엔티티 32000..). 1.16.5 와이어에는
//! 숫자 id·메타가 없고 블록 상태·아이템·블록 레지스트리 번호가 정품 등록 순서라서, 접속 경계에서만 **정품 번호 끝 뒤에 이어 붙인다**
//! (포지가 정품 레지스트리 뒤에 모드 항목을 붙이는 것과 같은 꼴). 셈은 고정식이라 와이어 스레드가 세계 번호표를 몰라도 된다 —
//! 서버(`v1165::tables`·`v1165::item`)와 클라(`src/ver/v1165`)가 **이 파일 하나**를 같이 쓴다.
//!
//! | 무엇 | 정품 1.16.5 (끝 = 개수) | 모드 v5 |
//! |---|---|---|
//! | 블록 상태 (청크 팔레트·블록 바꿈·입자·레벨 이벤트) | 0..17112 (`buo.m` BLOCK_STATE_REGISTRY) | 17112 + (raw − 256·16) |
//! | 블록 레지스트리 (BlockEvent) | 0..763 (`gm.aj` BLOCK) | 763 + (id − 256) |
//! | 아이템 (슬롯) | 0..976 (`gm.am` ITEM) | 976 + (번호 − 256). 소환 알(383, 손상값 = 엔티티 번호)은 엔티티 번호로 |
//!
//! 전역 팔레트 비트: 정품은 log2 올림(17112) = 15 를 늘 쓴다(cgo.b — 보낸 비트 수를 안 본다). 모드 상태가 32768 을 넘는 섹션만 16 비트로 보내고
//! 우리 클라는 보낸 비트 수(> 15 일 때)를 읽는다. 정품 1.16.5 클라는 어차피 v5 서버에 못 들어온다(`v5.vanilla_clients = refuse`).

use super::super::v5::{BLOCK_MIN, ENT_MAX, ENT_MIN, ITEM_MAX, ITEM_MIN};

/// 정품 1.16.5 블록 상태 수 (data/blocks1165.json `states`)
pub const STATES: u32 = 17112;
/// 정품 1.16.5 블록 레지스트리 크기 (data/blocks1165.json `blocks` 길이)
pub const BLOCKS: i32 = 763;
/// 정품 1.16.5 아이템 레지스트리 크기 (data/items1165.json `item_names` 길이)
pub const ITEMS: i32 = 976;

/// 1.16.5 세계에서 v5 블록 번호의 첫 값. 클라 엔진은 1.16 새 블록(1.12 에 짝 없는 232종)을 id 256..926 에 두므로
/// (src/ver/v1165/newblocks.rs, data/newblocks1165.json `next_id`) 그 위에서 시작한다 — 새 블록이 늘 때를 생각해 1024.
pub const BLOCK_FIRST: u16 = 1024;
/// 1.16.5 세계에서 v5 블록 번호의 끝(안 듦) = 서버 확장 블록 시작 (flat::EXT_FIRST)
pub const BLOCK_END: u16 = 3072;
/// 1.16.5 세계에서 v5 아이템 번호의 끝(듦). 클라 엔진은 1.12 에 짝 없는 1.16 아이템을 30000.. 에 둔다 (src/ver/v1165/items.rs NEW_BASE)
pub const ITEM_LAST: u16 = 29999;
/// 정품 음반 (블록 번호로 안 씀)
const RECORDS: (u16, u16) = (2256, 2267);

/// 와이어로 옮길 수 있는 v5 블록 id 인가 (1.16.5 규칙)
#[inline]
pub fn is_block(id: u16) -> bool {
    (BLOCK_FIRST..BLOCK_END).contains(&id) && !(RECORDS.0..=RECORDS.1).contains(&id)
}

/// 와이어로 옮길 수 있는 v5 아이템 번호인가 (블록 아이템 = 블록 번호, 아이템 4096..=29999). 엔티티는 알로만
#[inline]
pub fn is_item(n: u16) -> bool {
    is_block(n) || (ITEM_MIN..=ITEM_LAST.min(ITEM_MAX)).contains(&n)
}

/// 서버·엔진 raw(`id<<4|meta`) → 1.16 와이어 상태. v5 블록이 아니면 None
#[inline]
pub fn state_down(raw: u16) -> Option<u32> {
    is_block(raw >> 4).then(|| STATES + (raw - (BLOCK_MIN << 4)) as u32)
}

/// 1.16 와이어 상태 → raw. 정품 범위·v5 규칙 밖이면 None
#[inline]
pub fn state_up(s: u32) -> Option<u16> {
    let r = s.checked_sub(STATES)? + ((BLOCK_MIN as u32) << 4);
    let r = u16::try_from(r).ok()?;
    is_block(r >> 4).then_some(r)
}

/// 전역 팔레트 비트 수 (가장 큰 상태가 15 비트에 들면 정품 그대로 15)
#[inline]
pub fn global_bits(max_state: u32) -> u32 {
    (u32::BITS - max_state.leading_zeros()).max(15)
}

/// 블록 id → 1.16 블록 레지스트리 번호 (BlockEvent)
#[inline]
pub fn block_down(id: u16) -> Option<i32> {
    is_block(id).then(|| BLOCKS + (id - BLOCK_MIN) as i32)
}

/// 1.16 블록 레지스트리 번호 → 블록 id
#[inline]
pub fn block_up(reg: i32) -> Option<u16> {
    let id = u16::try_from(reg.checked_sub(BLOCKS)? + BLOCK_MIN as i32).ok()?;
    is_block(id).then_some(id)
}

/// (아이템 번호, 손상값) → 1.16 아이템 번호. 소환 알 383 + 모드 엔티티 번호는 그 엔티티 번호 자리
#[inline]
pub fn item_down(id: i16, meta: i16) -> Option<i32> {
    let n = if id == 383 {
        Some(meta as u16).filter(|m| (ENT_MIN..=ENT_MAX).contains(m))?
    } else {
        Some(id as u16).filter(|&n| is_item(n))?
    };
    Some(ITEMS + (n - BLOCK_MIN) as i32)
}

/// 1.16 아이템 번호 → (아이템 번호, 손상값). 알이면 (383, 엔티티 번호)
#[inline]
pub fn item_up(id16: i32) -> Option<(i16, i16)> {
    let n = u16::try_from(id16.checked_sub(ITEMS)? + BLOCK_MIN as i32).ok()?;
    if (ENT_MIN..=ENT_MAX).contains(&n) {
        return Some((383, n as i16));
    }
    is_item(n).then_some((n as i16, 0))
}

/// 손상값을 NBT `Damage` 로 실어야 하나 — v5 아이템·블록 아이템은 와이어 스레드가 세계 정의를 모르므로 0 이 아니면 늘 싣는다 (알은 번호에 들어감)
#[inline]
pub fn carries_damage(id: i16) -> bool {
    id != 383 && is_item(id as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 정품_개수는_표와_같다() {
        let b: serde_json::Value = serde_json::from_str(include_str!("../../../../data/blocks1165.json")).unwrap();
        assert_eq!(b["states"].as_u64(), Some(STATES as u64));
        assert_eq!(b["blocks"].as_array().map(|a| a.len()), Some(BLOCKS as usize));
        let i: serde_json::Value = serde_json::from_str(include_str!("../../../../data/items1165.json")).unwrap();
        assert_eq!(i["item_names"].as_array().map(|a| a.len()), Some(ITEMS as usize));
        // 클라 1.16 새 블록 id 끝이 v5 첫 번호 아래 · 서버 확장 블록 시작과 같은 끝
        let nb: serde_json::Value = serde_json::from_str(include_str!("../../../../data/newblocks1165.json")).unwrap();
        assert!(nb["next_id"].as_u64().unwrap() <= BLOCK_FIRST as u64, "클라 새 블록 id 가 v5 번호와 겹친다");
        assert_eq!(BLOCK_END, crate::flat::EXT_FIRST);
    }

    #[test]
    fn 상태_왕복과_비트() {
        assert_eq!(state_down(1 << 4), None, "정품 돌");
        assert_eq!(state_down(512 << 4), None, "1.16.5 규칙에서 512 는 v5 블록이 아니다");
        let first = state_down(BLOCK_FIRST << 4 | 3).unwrap();
        assert_eq!(first, STATES + ((BLOCK_FIRST - 256) as u32) * 16 + 3);
        assert_eq!(state_up(first), Some(BLOCK_FIRST << 4 | 3));
        assert_eq!(state_up(STATES - 1), None);
        assert_eq!(state_up(STATES), None, "256 은 v5 아님");
        let last = state_down(((BLOCK_END - 1) << 4) | 15).unwrap();
        assert_eq!(state_up(last), Some(((BLOCK_END - 1) << 4) | 15));
        assert_eq!(state_down(BLOCK_END << 4), None, "확장 블록은 flat 몫");
        assert_eq!(state_down(2260 << 4), None, "음반 번호");
        assert_eq!(global_bits(STATES - 1), 15);
        assert_eq!(global_bits(first), 15);
        assert_eq!(global_bits(last), 16);
        assert!(last < 1 << 16);
    }

    #[test]
    fn 아이템과_알_왕복() {
        assert_eq!(item_down(1, 0), None);
        assert_eq!(item_down(383, 90), None, "정품 알은 정품 표 몫");
        for (id, meta) in [(BLOCK_FIRST as i16, 0), (3000, 0), (4096, 0), (29999, 0), (383, 32000), (383, 32767)] {
            let w = item_down(id, meta).unwrap_or_else(|| panic!("{id}:{meta}"));
            assert!(w >= ITEMS);
            assert_eq!(item_up(w), Some((id, meta)), "{id}:{meta}");
        }
        assert_eq!(item_down(30000, 0), None, "클라 1.16 새 아이템 자리");
        assert_eq!(item_down(600, 0), None);
        assert_eq!(item_up(ITEMS - 1), None);
        assert_eq!(item_up(ITEMS + (30000 - 256)), None);
        assert!(carries_damage(4096) && carries_damage(BLOCK_FIRST as i16) && !carries_damage(383) && !carries_damage(276));
        assert_eq!((block_down(BLOCK_FIRST), block_up(BLOCKS + (BLOCK_FIRST - 256) as i32)), (Some(BLOCKS + 768), Some(BLOCK_FIRST)));
        assert_eq!((block_down(5), block_up(BLOCKS - 1)), (None, None));
    }
}
