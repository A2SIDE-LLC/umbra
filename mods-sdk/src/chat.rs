//! 채팅.
use crate::sys;

/// 내 채팅창에만 보이는 줄 (§ 색 코드 허용).
pub fn show(s: &str) {
    unsafe { sys::chat_show(s.as_ptr() as u32, s.len() as u32) }
}

/// 서버로 채팅/명령 보내기 (사람과 같은 속도 제한, 초당 1회).
pub fn send(s: &str) {
    unsafe { sys::chat_send(s.as_ptr() as u32, s.len() as u32) }
}
