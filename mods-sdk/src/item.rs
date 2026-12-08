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
}

/// 이 모드가 등록한 아이템 `name` 의 그림. 성공이면 true
pub fn model(name: &str, tex: &str) -> bool {
    unsafe { item_model(name.as_ptr() as u32, name.len() as u32, tex.as_ptr() as u32, tex.len() as u32) == 0 }
}
