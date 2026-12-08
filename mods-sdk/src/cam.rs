//! (v3) 그리기 카메라·반복 소리 — docs/lanes/mods-v3-abi.md §2 `camera_set`·`sound_loop`.
//! 카메라는 **렌더 행렬만** 바꾼다 — 조준·서버로 가는 시선(C05/C06)은 정품 그대로.
use crate::sys;

/// 카메라 모드.
pub mod mode {
    /// 정품 3인칭 기준 보정.
    pub const VANILLA: i32 = 0;
    /// 탈것 따라가기. **지금 A3 호스트는 -1 로 거절한다** (게임에 탈것 카메라가 아직 없음, mods-v3-abi.md §8).
    pub const FOLLOW: i32 = 1;
    /// 운전석. **지금 A3 호스트는 -1 로 거절한다** (FOLLOW 와 같음).
    pub const SEAT: i32 = 2;
}

/// 이번 프레임 카메라. **매 프레임 [`crate::Mod::world`] 안에서** 다시 불러야 유지된다 (`sub::WORLD` 구독 필요).
/// A3 호스트는 `mc_world` 직전에 요청을 지우고 그 뒤에 읽는다 — tick·HUD 에서 부르면 안 먹는다.
/// `offset` 은 픽셀(1/16 블록), 시점 기준 x 오른쪽 · y 위 · z 앞. `shake` 0..1 이며 1은 각 방향 최대 1픽셀이다.
/// 지금 받는 모드는 [`mode::VANILLA`] 하나 — 다른 모드면 `false`.
pub fn camera_set(mode: i32, offset: [f32; 3], shake: f32) -> bool {
    unsafe { sys::camera_set(mode, offset[0], offset[1], offset[2], shake) == 0 }
}

/// 엔티티 위치에서 반복 소리 (엔진음). 이름 규칙은 v2 `ctl::sound` 와 같다. 볼륨 0..1, 피치 0.5..2 로 잘린다.
/// **매 프레임 [`crate::Mod::world`] 안에서** 다시 불러야 이어진다 (한 프레임 빠지면 멈춤). 같은 이름·엔티티는 같은 칸.
/// 모드당 최대 4개. 핸들 또는 실패 `None`.
pub fn sound_loop(name: &str, entity: i32, vol: f32, pitch: f32) -> Option<i32> {
    let h = unsafe { sys::sound_loop(name.as_ptr() as u32, name.len() as u32, entity, vol, pitch) };
    (h >= 0).then_some(h)
}

/// 반복 소리 멈춤.
pub fn sound_loop_stop(h: i32) {
    unsafe { sys::sound_loop_stop(h) }
}
