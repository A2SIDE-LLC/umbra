//! 조작 설정 「모드」 분류에 키 추가.
use crate::sys;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyId(pub u32);

/// 키 등록. `default_lwjgl` 은 LWJGL 키 코드 (0 = 없음).
pub fn register(name: &str, default_lwjgl: i32) -> KeyId {
    KeyId(unsafe { sys::key_register(name.as_ptr() as u32, name.len() as u32, default_lwjgl) })
}

/// 지금 눌려 있나.
pub fn is_down(id: KeyId) -> bool {
    unsafe { sys::key_down(id.0) != 0 }
}

/// 자주 쓰는 LWJGL 키 코드.
pub mod code {
    pub const W: i32 = 17;
    pub const A: i32 = 30;
    pub const S: i32 = 31;
    pub const D: i32 = 32;
    pub const SPACE: i32 = 57;
    /// 정품 키바인드 관례: 마우스 버튼 n 은 `-100 + n` (왼쪽 -100, 오른쪽 -99).
    pub const MOUSE_LEFT: i32 = -100;
    pub const MOUSE_RIGHT: i32 = -99;
}
