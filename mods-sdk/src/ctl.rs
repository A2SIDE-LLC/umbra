//! (v2) 조작 — Lunar 허용 수준. 공격·이동·시선 회전 API 는 없다.
use crate::sys;

/// FOV 배율 (0.1..1.0, 줌만). 매 프레임 유지되므로 끄려면 1.0.
pub fn set_zoom(mul: f32) {
    unsafe { sys::set_zoom(mul) }
}

/// 토글 대상.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Sprint = 0,
    Sneak = 1,
}

/// 그 키를 누르고 있는 것처럼 (정품 KeyBinding.pressed).
pub fn set_hold(kind: Hold, on: bool) {
    unsafe { sys::set_hold(kind as i32, on as i32) }
}

/// 카메라만 따로 돌리기 (서버로 가는 시선은 그대로).
pub fn freelook(on: bool) {
    unsafe { sys::freelook(on as i32) }
}

/// 키 한 번 = 행동 한 번.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// 핫바 칸 0..8
    Hotbar(u8),
    /// 아이템 우클릭 한 번
    UseItem,
    /// 아이템 버리기 (Q)
    Drop,
    OpenInventory,
    /// HUD 배치 편집기 열기 (月蝕 확장). 모드 화면의 단추 클릭·키 처리 중에도 받는다 — 열려 있던 모드 화면은 닫힌다
    HudEdit,
}

/// **진짜 key down 이벤트([`crate::Event::Key`] `down == true`) 처리 중에만, 그 누름에 1회** 성공한다.
/// 그 밖의 때(틱·HUD·두 번째 호출)는 호스트가 거절하고 `false`.
pub fn action(a: Action) -> bool {
    let (k, arg) = match a {
        Action::Hotbar(n) => (0, n as i32),
        Action::UseItem => (1, 0),
        Action::Drop => (2, 0),
        Action::OpenInventory => (3, 0),
        Action::HudEdit => (4, 0),
    };
    unsafe { sys::action(k, arg) == 1 }
}

/// 플러그인 채널 보내기. 서버가 REGISTER 로 알린 채널만, 초당 20회. `MC|*` 는 호스트가 막는다.
pub fn channel_send(name: &str, data: &[u8]) {
    unsafe { sys::channel_send(name.as_ptr() as u32, name.len() as u32, data.as_ptr() as u32, data.len() as u32) }
}

/// 내게만 들리는 정품 소리 (예: `"random.orb"`).
pub fn sound(name: &str, vol: f32, pitch: f32) {
    unsafe { sys::sound_play(name.as_ptr() as u32, name.len() as u32, vol, pitch) }
}
