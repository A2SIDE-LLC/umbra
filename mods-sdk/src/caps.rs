//! (v4) 권한 기능 — 플레이에 영향을 주는 기능 (docs/lanes/mods-v4-caps.md).
//!
//! 쓰려면 세 가지가 필요하다:
//! 1. `mc189_mod!(T, abi = 4, …)` (mc_abi = 4)
//! 2. [`mc189_caps!`] 로 쓰는 권한을 매니페스트에 적기 (적지 않은 권한의 함수는 링크되지 않는다)
//! 3. 허가: 개발 중엔 `mc189 --dev-mod 경로` 로 열고 싱글(내장 서버)에서만, 배포는 月蝕 서명 + 서버 허락.
//!    허가가 없으면 호스트가 모드를 **아예 올리지 않는다** (서명 없이 mods 폴더에 넣으면 로드 거부).
//!
//! 링크된 뒤에도 허락 안 한 서버(남의 서버)에서는 값만 받아 두고 효과는 0 이다. 함수가 돌려주는 [`Status`] 로 안다.
//! 켜져 있는 동안 화면 오른쪽 위와 F3 에 모드 이름·권한이 늘 보인다.
#![allow(clippy::missing_safety_doc)]

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_caps"))]
extern "C" {
    fn caps_state() -> u32;
    fn move_speed(mul: f32) -> i32;
    fn move_jump(mul: f32) -> i32;
    fn hitbox_grow(extra: f32) -> i32;
    fn combat_reach(dist: f32) -> i32;
}

/// 권한 비트
pub const MOVE: u8 = 1 << 0;
pub const HITBOX: u8 = 1 << 1;
pub const COMBAT: u8 = 1 << 2;
pub const WORLD: u8 = 1 << 3;

/// 값을 넘긴 결과
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// 지금 효과가 있다
    Active,
    /// 받아 뒀지만 지금은 꺼짐 (허락 없는 서버 등) — 허락이 생기면 그때 효과가 난다
    Stored,
    /// 값이 틀림 (NaN 등)
    BadValue,
    /// 권한 없음 (보통은 링크 단계에서 막혀 여기까지 오지 않는다)
    Denied,
}

fn st(r: i32) -> Status {
    match r {
        1 => Status::Active,
        0 => Status::Stored,
        -1 => Status::BadValue,
        _ => Status::Denied,
    }
}

/// (지금 켜진 권한 비트, 문 1 을 지난 권한 비트)
pub fn state() -> (u8, u8) {
    let v = unsafe { caps_state() };
    ((v & 0xFF) as u8, ((v >> 8) & 0xFF) as u8)
}

/// [`state`] 의 켜진 비트에 `cap` 이 있나
pub fn active(cap: u8) -> bool {
    state().0 & cap != 0
}

/// (move) 이동 속도 배율. 1.0 = 정품. 호스트 한도 0.1..=2.0, 서버 허락이 더 좁힐 수 있다
pub fn set_speed(mul: f32) -> Status {
    st(unsafe { move_speed(mul) })
}

/// (move) 점프 세기 배율. 1.0 = 정품. 한도 0.1..=2.0
pub fn set_jump(mul: f32) -> Status {
    st(unsafe { move_jump(mul) })
}

/// (hitbox) 내가 고르는 엔티티 상자를 넓히는 양 (블록, 정품 테두리 0.1 에 더함). 한도 0..=0.5
pub fn set_hitbox_grow(extra: f32) -> Status {
    st(unsafe { hitbox_grow(extra) })
}

/// (combat) 서바이벌 엔티티 리치 (블록). 정품 3.0, 한도 3.0..=4.5 (크리에이티브는 정품 6.0 그대로)
pub fn set_reach(dist: f32) -> Status {
    st(unsafe { combat_reach(dist) })
}

/// 매니페스트에 쓰는 권한을 적는다 (`mc189-caps` 커스텀 섹션). 예: `mc189_caps!("move");`, `mc189_caps!("move", "hitbox");`
/// 권한 이름: move · hitbox · combat · world
#[macro_export]
macro_rules! mc189_caps {
    ($first:literal $(, $rest:literal)* $(,)?) => {
        const _: () = {
            const JSON: &str = concat!("{\"caps\":[\"", $first, "\"" $(, ",\"", $rest, "\"")*, "]}");
            #[link_section = "mc189-caps"]
            static CAPS: [u8; JSON.len()] = $crate::__private::json_bytes::<{ JSON.len() }>(JSON);
        };
    };
}
