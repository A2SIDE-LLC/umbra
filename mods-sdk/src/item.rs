//! (v5 4단계) 아이템 그림 — 클라 전용 import 모듈 `mc_item`. docs/lanes/mods-v5.md §13.
//!
//! `mc_client_init` 안에서만 (서버 isrv 에서는 이 모듈이 트랩 — `mc189_mod_v5!` 의 `client = …` 함수에서 부를 것).
//! 텍스처는 자원 묶음(`mc189_res!`)의 PNG 한 장. 클라가 **아틀라스 추가 레이어**에 올리고 정품 ItemModelGenerator(bgp)처럼
//! 앞/뒤 판 + 불투명 픽셀 테두리로 아이템 모델을 굽는다 (투명 픽셀은 구멍). 손·GUI 변환은 정품 모델을 빌린다
//! (도구 = 같은 종류 나무 도구, 그 밖 = 사과).

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_item"))]
extern "C" {
    #[link_name = "model"]
    fn item_model(name_ptr: u32, name_len: u32, tex_ptr: u32, tex_len: u32) -> i32;
    #[link_name = "model_meta"]
    fn item_model_meta(name_ptr: u32, name_len: u32, damage: i32, tex_ptr: u32, tex_len: u32) -> i32;
    #[link_name = "model_bytes"]
    fn item_model_bytes(name_ptr: u32, name_len: u32, damage: i32, png_ptr: u32, png_len: u32) -> i32;
    #[link_name = "hand"]
    fn item_hand(name_ptr: u32, name_len: u32, mode: i32) -> i32;
    #[link_name = "tooltip_hover"]
    fn item_tooltip_hover(out: u32, cap: u32) -> i32;
    #[link_name = "tooltip_image"]
    fn item_tooltip_image(cols: i32, rows: i32, cell: i32, ox: i32, oy: i32, w: i32, h: i32, argb: u32) -> i32;
}

/// hand 값 (누가 손 아이템을 그리나).
pub mod hand_mode {
    /// 엔진 (정품: 1인칭 오른쪽 아래·3인칭 LayerHeldItem). 기본
    pub const ENGINE: i32 = 0;
    /// 모드가 직접 — 엔진은 1인칭 손 아이템·3인칭 손 아이템을 안 그린다. 1인칭 팔도 안 그린다 (정품 1.8 은 든 것이 있으면 팔 없음)
    pub const MOD: i32 = 1;
    /// 모드가 직접 + 1인칭에서 엔진이 빈손 팔(정품 renderPlayerArm 자세)을 그린다
    pub const MOD_ARM: i32 = 2;
}

/// 이 아이템의 엔진 손 그림 끄기 (hand_mode).
/// (sbwengine) 이 모드가 등록한 아이템 `name` 을 손에 들었을 때 엔진 손 그림을 끈다 ([`hand_mode`]).
/// `mc_client_init` 안에서만. 3인칭 자리에는 `draw3::Mesh::draw_ent(eid, .., draw3::flag::HAND)` 로 모드가 그린다. 성공이면 true
/// (옛 엔진은 이 함수가 없어 모드 로드가 실패한다 — 새 엔진 전용)
pub fn hand(name: &str, mode: i32) -> bool {
    unsafe { item_hand(name.as_ptr() as u32, name.len() as u32, mode) == 0 }
}

/// 이 모드가 등록한 아이템 `name` 의 그림. 성공이면 true
pub fn model(name: &str, tex: &str) -> bool {
    unsafe { item_model(name.as_ptr() as u32, name.len() as u32, tex.as_ptr() as u32, tex.len() as u32) == 0 }
}

/// (0.5.2 itemvar) 종류(손상값)별 그림: `subtypes:true` 로 등록한 내 아이템 `name` 의 손상값 `damage` 그림.
/// 그 손상값 그림이 없으면 [`model`] 그림을 쓴다 (원본 포지 getIconFromDamage 자리). `mc_client_init` 안에서만. 성공이면 true.
/// 종류별 이름은 아이템 정의 `"variants":[{"damage":3,"display":"애자"}]` 로 낸다.
/// (옛 엔진(SDK 0.5.1 까지)은 이 import 가 없어 모드 로드가 실패한다 — 새 엔진 전용)
pub fn model_meta(name: &str, damage: u16, tex: &str) -> bool {
    unsafe { item_model_meta(name.as_ptr() as u32, name.len() as u32, damage as i32, tex.as_ptr() as u32, tex.len() as u32) == 0 }
}

/// (0.5.2 rtmgaps) 실행 중 PNG 바이트로 그림 — 자원 묶음 대신 모드가 읽은 바이트(예: 원본 jar 의 아이콘)를 그대로 낸다.
/// `damage` = None 이면 [`model`] 자리(기본 그림), Some 이면 [`model_meta`] 자리(subtypes 아이템만). `mc_client_init` 안에서만. 성공이면 true.
/// 검사: PNG 한 장 1 바이트..256 KiB, 한 변 1..512 px, 모드 하나의 합 16 MiB, 그림 수는 model 과 합쳐 1024. 틀리면 false + 로그.
/// 같은 (아이템, 손상값) 을 다시 부르면 덮어쓴다. (옛 엔진은 이 import 가 없어 모드 로드가 실패한다 — 새 엔진 전용)
pub fn model_bytes(name: &str, damage: Option<u16>, png: &[u8]) -> bool {
    let d = damage.map(|d| d as i32).unwrap_or(-1);
    unsafe { item_model_bytes(name.as_ptr() as u32, name.len() as u32, d, png.as_ptr() as u32, png.len() as u32) == 0 }
}

/// (sbwengine 11) 지금 인벤토리 설명(툴팁)이 뜬 아이템 — 이번 프레임 또는 지난 프레임. 없으면 None.
/// JSON `{"id":번호,"damage":값,"count":개수,"tag":NBT}` — NBT 는 JSON 으로 (수 = 수, 정수 배열 = 수 배열, 없으면 null).
/// [`crate::json::parse`] 로 읽는다. 아무 때나 (그리기 갈고리에서 매 프레임 보는 것이 보통)
pub fn tooltip_hover() -> Option<alloc::string::String> {
    let mut buf = alloc::vec![0u8; 4096];
    let mut n = unsafe { item_tooltip_hover(buf.as_mut_ptr() as u32, buf.len() as u32) };
    if n < 0 {
        return None;
    }
    if n as usize > buf.len() {
        buf.resize(n as usize, 0);
        n = unsafe { item_tooltip_hover(buf.as_mut_ptr() as u32, buf.len() as u32) };
        if n < 0 || n as usize > buf.len() {
            return None;
        }
    }
    buf.truncate(n as usize);
    alloc::string::String::from_utf8(buf).ok()
}

/// (sbwengine 11) 설명이 뜬 아이템(id·damage·NBT 가 같은 동안)에 칸 그림을 붙인다 — 원본 SBW ClientDogTagImageTooltip.
/// 글 줄 아래에 `w×h` 칸이 붙고(상자가 그만큼 커진다), 그 안 `(ox,oy)` 에서부터 `cell` px 정사각형 `cols×rows` 개를 칠한다.
/// `argb` 는 줄 순서 `[y*cols + x]`, 알파 0 = 빈칸 (다 빈칸이면 떼기와 같다). 한도: cols·rows ≤ 32, cell ≤ 16, w·h·ox·oy ≤ 256.
/// 원본 개목걸이 = `tooltip_image(16, 16, 4, 5, 5, 80, 80, &px)` (NBT `Colors.Color{x}[y]`, -1 = 빈칸). 한 프레임 늦게 뜬다.
/// 설명이 안 떠 있거나 값이 틀리면 false
pub fn tooltip_image(cols: u32, rows: u32, cell: u32, ox: u32, oy: u32, w: u32, h: u32, argb: &[u32]) -> bool {
    if argb.len() != (cols as usize) * (rows as usize) {
        return false;
    }
    unsafe { item_tooltip_image(cols as i32, rows as i32, cell as i32, ox as i32, oy as i32, w as i32, h as i32, argb.as_ptr() as u32) == 0 }
}

/// (sbwengine 11) 설명이 뜬 아이템의 칸 그림 떼기
pub fn tooltip_image_clear() -> bool {
    unsafe { item_tooltip_image(0, 0, 0, 0, 0, 0, 0, 0) == 0 }
}
