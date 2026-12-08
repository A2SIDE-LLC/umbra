//! (v2) 모드 설정 화면. [`open`] 뒤 화면이 열린 동안 [`crate::Event::ScreenDraw`] 안에서
//! `hud::*`·[`button`]·[`slider`] 로 그리고, [`crate::Event::ScreenMouse`] 로 누름을 받는다.
//! Esc 는 호스트가 닫고 [`crate::Event::ScreenClose`].
use crate::sys;

/// 모드 화면 열기 (`id` 는 모드가 정한 화면 번호).
pub fn open(id: u32) {
    unsafe { sys::screen_open(id) }
}

/// 이 모드가 연 화면을 닫는다 (Esc 와 같음 → [`crate::Event::ScreenClose`]). [`open`] 과 같이 사람 입력 처리 중(키 누름·모드 화면 안 입력)에만 받는다.
/// 새 import 가 아니라 `screen_open(u32::MAX)` 이다 — 이것을 모르는 옛 게임에서는 화면이 닫히지 않는다.
pub fn close() {
    unsafe { sys::screen_open(u32::MAX) }
}

/// 정품 GuiButton 모양 버튼. 마우스가 올라가 있으면 `true` — 클릭 판정은 모드가 마우스 이벤트에서 한다.
pub fn button(x: i32, y: i32, w: i32, h: i32, label: &str) -> bool {
    unsafe { sys::ui_button(x, y, w, h, label.as_ptr() as u32, label.len() as u32) != 0 }
}

/// 정품 GuiSlider 모양 슬라이더. `value` 는 0..1, 끌고 있으면 호스트가 새 값을 돌려준다.
pub fn slider(x: i32, y: i32, w: i32, h: i32, label: &str, value: f32) -> f32 {
    unsafe { sys::ui_slider(x, y, w, h, label.as_ptr() as u32, label.len() as u32, value) }
}
