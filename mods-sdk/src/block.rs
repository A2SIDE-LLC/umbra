//! (v5 2단계) 블록 모양 — 클라 전용 import 모듈 `mc_block`. docs/lanes/mods-v5.md §11.
//!
//! `mc_client_init` 안에서만 (서버 isrv 에서는 이 모듈이 트랩 — `mc189_mod_v5!` 의 `client = …` 함수에서 부를 것).
//! 텍스처·모델은 자원 묶음(`mc189_res!`)의 이름. 텍스처는 **아틀라스 추가 레이어** 한 장(그림 전체가 uv 0..1).
//! 모델: `""` = 텍스처를 여섯 면에 붙인 꽉 찬 칸, `.json` = ModelFileV1(픽셀·Y 아래·블록 가운데 원점, `from [-8,-8,-8] size [16,16,16]` 이 한 칸),
//! `.bbmodel`·`.glb` = v4 애니 모델의 쉬는 자세(블록 단위·+Y 위·바닥 가운데 원점).
//! 모양은 그리기만 바꾼다 — 충돌·선택 상자는 `reg::block_def` 의 데이터.

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_block"))]
extern "C" {
    #[link_name = "model"]
    fn block_model(name_ptr: u32, name_len: u32, meta: i32, model_ptr: u32, model_len: u32, tex_ptr: u32, tex_len: u32) -> i32;
}

/// 이 모드가 등록한 블록 `name` 의 상태 `meta`(None = 모든 상태) 모양. 성공이면 true. 모드당 1024 개까지 (클라 MAX_VIS)
pub fn model(name: &str, meta: Option<u8>, model: &str, tex: &str) -> bool {
    let m = meta.map(|m| m as i32).unwrap_or(-1);
    unsafe { block_model(name.as_ptr() as u32, name.len() as u32, m, model.as_ptr() as u32, model.len() as u32, tex.as_ptr() as u32, tex.len() as u32) == 0 }
}
