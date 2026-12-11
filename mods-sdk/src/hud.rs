//! HUD 2D 그리기 (좌표는 GUI 배율 적용 후 단위). 색은 0xAARRGGBB.
use crate::sys;

/// 글을 그리고 폭을 돌려준다.
pub fn text(x: f32, y: f32, argb: u32, shadow: bool, s: &str) -> f32 {
    unsafe { sys::hud_text(x, y, argb, shadow as u32, s.as_ptr() as u32, s.len() as u32) }
}

/// 채운 사각형.
pub fn rect(x0: f32, y0: f32, x1: f32, y1: f32, argb: u32) {
    unsafe { sys::hud_rect(x0, y0, x1, y1, argb) }
}

/// 글 폭.
pub fn text_width(s: &str) -> f32 {
    unsafe { sys::text_width(s.as_ptr() as u32, s.len() as u32) }
}

/// (v2) 정품 아이템 그리기 + 개수·내구도 막대 (RenderItem.renderItemAndEffectIntoGUI + renderItemOverlays).
pub fn item(x: i32, y: i32, it: &crate::ItemV2) {
    unsafe { sys::hud_item(x, y, it.id as i32, it.damage as i32, it.count as i32, it.ench as i32) }
}

/// (v2) PNG 를 텍스처로 (모드당 16장, `mc_ui2` 모드는 64장, 512×512 이하). 실패 `None`.
pub fn image_load(png: &[u8]) -> Option<i32> {
    let h = unsafe { sys::image_load(png.as_ptr() as u32, png.len() as u32) };
    (h >= 0).then_some(h)
}

/// [`image_load`] 로 올린 텍스처 해제 (슬롯을 비워 다음 `image_load` 가 재사용한다). 해제됐으면 `true`.
pub fn image_free(handle: i32) -> bool {
    unsafe { sys::image_free(handle) == 0 }
}

/// (v2) 텍스처 그리기. uv 는 0..1.
#[allow(clippy::too_many_arguments)]
pub fn image(handle: i32, x: i32, y: i32, w: i32, h: i32, uv: [f32; 4], argb: u32) {
    unsafe { sys::hud_image(handle, x, y, w, h, uv[0], uv[1], uv[2], uv[3], argb) }
}

/// (sbwengine 8차) 이번 프레임 정품 십자(가운데 흰 +)를 그리지 않는다. 1.12 공격 표시도 같이 (정품은 같은 그리기 안).
/// 원본 SBW `VehicleCrosshairOverlay` 가 무기 좌석이면 `RenderGuiOverlayEvent.Pre(CROSSHAIR)` 를 cancel 하는 것과 같다.
///
/// **매 프레임** 다시 불러야 유지된다. [`crate::Mod::world`] 안에서 부르면 같은 프레임에, [`crate::Mod::hud`] 안에서 부르면
/// 다음 프레임에 먹는다 (정품 십자는 모드 HUD 보다 먼저 그려지므로). 그 밖의 때(tick 등) 부르면 false.
/// 여러 모드 중 하나라도 부르면 숨김. 모드 자신의 조준점은 평소처럼 [`rect`]·[`image`] 로 그린다.
/// ```ignore
/// fn world(&mut self, _pt: f32) {
///     if in_weapon_seat() { mc189_mod_sdk::hud::hide_crosshair(); }
/// }
/// ```
pub fn hide_crosshair() -> bool {
    unsafe { sys::hide_crosshair() == 0 }
}

/// (HUD 배치 편집) 여기부터 그리는 것은 HUD 조각 `n` (0..=255) — 게임의 HUD 배치 편집기에서 따로 옮기고 크기를 바꿀 수 있는 요소가 된다.
/// 조각 이름은 [`mc189_hud_parts!`](crate::mc189_hud_parts) 로 적는다 (순서 = 번호). 첫 `part` 앞에 그린 것은 모드 전체 요소에 남는다.
///
/// 새 import 가 아니다: 투명·넓이 0 사각형 표지(`hud_rect`)라 v1 모드 그대로이고, 이 기능을 모르는 옛 게임에서는
/// 아무것도 보이지 않는다. 그리는 좌표는 지금처럼 모드가 정하고, 옮기기·크기는 게임이 그린 뒤에 씌운다.
pub fn part(n: u8) {
    const M: f32 = -32768.0;
    unsafe { sys::hud_rect(M, M, M, M, 0x006D_7000 | n as u32) }
}
