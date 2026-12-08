//! (v2) 내 인벤토리·물약 효과·엔티티 장비 읽기.
use crate::rt::read_out;
use crate::sys;
use crate::types::{EffectV2, ItemV2};
use alloc::vec::Vec;

/// 창 0 번호 칸 수 (0 제작 결과, 1..4 제작칸, 5..8 갑옷 투구→신발, 9..35 가방, 36..44 핫바).
pub const SLOTS: usize = 45;
/// 핫바 첫 칸 (창 0 번호).
pub const HOTBAR: usize = 36;
/// 갑옷 칸: 투구 5, 갑옷 6, 바지 7, 신발 8.
pub const ARMOR_HEAD: usize = 5;

/// 내 인벤토리 45칸 (창 0 번호 순서). 호스트가 덜 주면 나머지는 빈 칸.
pub fn inventory() -> [ItemV2; SLOTS] {
    let mut out = [ItemV2::default(); SLOTS];
    if let Some(b) = read_out(SLOTS * ItemV2::SIZE, |p, l| unsafe { sys::inventory(p, l) }) {
        for (i, c) in b.chunks_exact(ItemV2::SIZE).take(SLOTS).enumerate() {
            out[i] = ItemV2::from_bytes(c);
        }
    }
    out
}

/// 지금 걸린 물약 효과.
pub fn effects() -> Vec<EffectV2> {
    read_out(16 * EffectV2::SIZE, |p, l| unsafe { sys::effects(p, l) })
        .map(|b| b.chunks_exact(EffectV2::SIZE).map(EffectV2::from_bytes).collect())
        .unwrap_or_default()
}

/// 장비 5칸 순서.
pub mod equip_slot {
    pub const HAND: usize = 0;
    pub const BOOTS: usize = 1;
    pub const LEGS: usize = 2;
    pub const CHEST: usize = 3;
    pub const HELMET: usize = 4;
}

/// 엔티티 장비 5칸: 손, 신발, 바지, 갑옷, 투구 ([`equip_slot`]). 모르면 빈 칸.
pub fn equipment(entity_id: i32) -> [ItemV2; 5] {
    let mut out = [ItemV2::default(); 5];
    if let Some(b) = read_out(5 * ItemV2::SIZE, |p, l| unsafe { sys::entity_equip(entity_id, p, l) }) {
        for (i, c) in b.chunks_exact(ItemV2::SIZE).take(5).enumerate() {
            out[i] = ItemV2::from_bytes(c);
        }
    }
    out
}
