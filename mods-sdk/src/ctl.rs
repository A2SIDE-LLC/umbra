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

/// (engcli) 다음 몸 물리 틱에 내 달리기를 끈다 — 정품 `EntityPlayerSP.setSprinting(false)` 자리 (원본 SBW 근접 총 클릭·쏘기 키를 쥔 동안·조준 중).
/// 그 틱은 달리기 키(사람이 누른 것·[`set_hold`])를 누르고 있어도 다시 켜지지 않고, 서버로는 정품처럼 STOP_SPRINTING 이 나간다.
/// 한 번 = 한 틱: 계속 끄려면 [`crate::Mod::tick`] 에서 틱마다 부른다 (틱·키·그리기 어디서 불러도 다음 물리 틱에 먹는다).
/// 입력에 닿는 기능이라 [`set_hold`] 처럼 공개 모드는 사람 심사. 옛 엔진(이 import 없음)에서는 모드가 안 올라간다
pub fn stop_sprint() {
    unsafe {
        sys::stop_sprint();
    }
}

/// (eng3) [`set_pos`] 깃발
pub mod pos_flag {
    /// 그 몸 물리 틱의 WASD·점프 입력을 0 으로 (원본 SBW 거치 중 움직임 0)
    pub const NO_INPUT: i32 = 1;
}

/// (eng3) 다음 몸 물리 틱 끝에 내 플레이어를 (x, y, z) 에 둔다 (속도 0) — 원본 SBW `DeployedWeaponHandler.clientTick` 의 applyOrbit(setPos).
/// **서버 모드가 연 허락 공 안에서만** 먹는다: 서버 쪽에서 [`crate::srvdata::allow_client_pos`] 로 연 가운데·반지름(4 까지) 안이 아니거나
/// 허락이 없으면 false (안 둠). 서버가 매 틱 당기던 것과 달리 같은 틱 시선으로 자리를 정하니 떨리지 않는다. 그 자리는 정품처럼 C04/C06 로
/// 서버에 가고, 서버의 이동 검사·되돌림(S08)이 이긴다. 한 번 = 한 틱: [`crate::Mod::tick`] 에서 틱마다 부른다.
/// 입력에 닿아 [`set_hold`] 처럼 공개 모드는 사람 심사. 옛 엔진(이 import 없음)에서는 모드가 안 올라간다
pub fn set_pos(x: f64, y: f64, z: f64, flags: i32) -> bool {
    unsafe { sys::pos_set(x, y, z, flags) == 0 }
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
