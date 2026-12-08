//! (v2) 엔티티 읽기 — 우리 클라가 그리는 범위 안의 것만.
use crate::rt::read_out;
use crate::sys;
use crate::types::EntityV2;
use alloc::string::String;
use alloc::vec::Vec;

/// 엔티티 목록.
pub fn entities() -> Vec<EntityV2> {
    read_out(64 * EntityV2::SIZE, |p, l| unsafe { sys::entities(p, l) })
        .map(|b| b.chunks_exact(EntityV2::SIZE).map(EntityV2::from_bytes).collect())
        .unwrap_or_default()
}

/// 표시 이름 (플레이어 이름/이름표, § 색 코드 포함 가능). 없으면 `None`.
pub fn name(id: i32) -> Option<String> {
    let b = read_out(64, |p, l| unsafe { sys::entity_name(id, p, l) })?;
    String::from_utf8(b).ok()
}

/// 내 플레이어 엔티티 id (v3 이상 모드 — `self_id` import). 아직 입장 전이면 `None`.
/// 게임이 넘기는 `entities()` 목록에는 내가 빠져 있으므로 거기서 찾지 말 것.
pub fn self_id() -> Option<i32> {
    let id = unsafe { sys::self_id() };
    (id != -1).then_some(id)
}
