//! (v7) 모드 소리 — 클라 import 모듈 `mc_sound` (그룹 fx). docs/lanes/mods-v7.md §5. **`mc_abi() == 7` 모드만**.
//!
//! 모드 묶음의 `.ogg` (`sounds/horn.ogg`) 를 한 번 또는 반복으로. 반복은 멈출 때까지 돈다(프레임마다 다시 부를 필요 없음),
//! 모드마다 8 칸. isrv 에서 부르면 트랩 — 서버에서 남에게 들려줄 소리는 [`crate::body::sound`].

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_sound"))]
extern "C" {
    #[link_name = "play"]
    fn s_play(np: u32, nl: u32, x: f64, y: f64, z: f64, vol: f32, pitch: f32, flags: i32) -> i32;
    #[link_name = "loop_start"]
    fn s_loop_start(np: u32, nl: u32, eid: i32, x: f64, y: f64, z: f64, vol: f32, pitch: f32) -> i32;
    #[link_name = "loop_set"]
    fn s_loop_set(h: i32, x: f64, y: f64, z: f64, vol: f32, pitch: f32) -> i32;
    #[link_name = "loop_stop"]
    fn s_loop_stop(h: i32) -> i32;
    #[link_name = "register"]
    fn s_register(np: u32, nl: u32, dp: u32, dl: u32) -> i32;
}

/// 그 자리에서 한 번
pub fn play_at(name: &str, x: f64, y: f64, z: f64, vol: f32, pitch: f32) -> bool {
    unsafe { s_play(name.as_ptr() as u32, name.len() as u32, x, y, z, vol, pitch, 0) == 0 }
}
/// 위치 없이 (UI 소리처럼)
pub fn play_ui(name: &str, vol: f32, pitch: f32) -> bool {
    unsafe { s_play(name.as_ptr() as u32, name.len() as u32, 0.0, 0.0, 0.0, vol, pitch, 1) == 0 }
}
/// (sbwengine) 그 자리에서 한 번, **꼬리 소리**로 — 반사음·잔향처럼 끊겨도 되는 것.
/// 모드 소리는 정품 28 목소리와 따로 96 칸(원본 1.20 은 ≈247)을 쓰고, 칸이 차면 꼬리 소리부터 끊긴다. 꼬리 소리는 보통 모드 소리를 밀어내지 않는다
/// (칸이 보통 소리로만 꽉 찼으면 새 꼬리 소리는 버려진다). 초당 한도(모드마다 160)는 보통 소리와 공용.
/// ```ignore
/// sound::play_at("shoot", x, y, z, 1.0, 1.0);          // 발사음 (보통)
/// sound::play_tail_at("shoot_echo", x, y, z, 0.6, 1.0); // 연사 반사음 (꼬리)
/// ```
pub fn play_tail_at(name: &str, x: f64, y: f64, z: f64, vol: f32, pitch: f32) -> bool {
    unsafe { s_play(name.as_ptr() as u32, name.len() as u32, x, y, z, vol, pitch, 2) == 0 }
}
/// (sbwengine) 위치 없이, 꼬리 소리로 ([`play_tail_at`])
pub fn play_tail_ui(name: &str, vol: f32, pitch: f32) -> bool {
    unsafe { s_play(name.as_ptr() as u32, name.len() as u32, 0.0, 0.0, 0.0, vol, pitch, 3) == 0 }
}
/// 반복 소리 핸들
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loop(pub i32);
/// 엔티티를 따라가는 반복 (없어지면 멈춤)
pub fn loop_on(name: &str, eid: i32, vol: f32, pitch: f32) -> Option<Loop> {
    let h = unsafe { s_loop_start(name.as_ptr() as u32, name.len() as u32, eid, 0.0, 0.0, 0.0, vol, pitch) };
    (h >= 0).then_some(Loop(h))
}
/// 자리에 박힌 반복
pub fn loop_at(name: &str, x: f64, y: f64, z: f64, vol: f32, pitch: f32) -> Option<Loop> {
    let h = unsafe { s_loop_start(name.as_ptr() as u32, name.len() as u32, -1, x, y, z, vol, pitch) };
    (h >= 0).then_some(Loop(h))
}
impl Loop {
    /// 자리·음량·피치 바꾸기 (엔티티를 따라가는 반복이면 자리는 무시)
    pub fn set(self, x: f64, y: f64, z: f64, vol: f32, pitch: f32) -> bool {
        unsafe { s_loop_set(self.0, x, y, z, vol, pitch) == 0 }
    }
    pub fn stop(self) -> bool {
        unsafe { s_loop_stop(self.0) == 0 }
    }
}

/// ---- rtmpack ---- 모드가 읽은 ogg 바이트를 이름 `pack/….ogg` 로 등록 (RTM 팩 소리처럼 묶음 밖 소리).
/// 그 뒤 [`play_at`]·[`loop_on`] 과 서버 소리(`body::sound`) 가 이 이름을 찾는다. 한 소리 8 MiB·모드 합 48 MiB·256 개.
/// 이름: 소문자·숫자·`_./-` 만, `.ogg` 로 끝남. 같은 이름 다시 = 바꿈
pub fn register(name: &str, ogg: &[u8]) -> bool {
    unsafe { s_register(name.as_ptr() as u32, name.len() as u32, ogg.as_ptr() as u32, ogg.len() as u32) == 0 }
}
