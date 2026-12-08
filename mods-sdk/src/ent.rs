//! (v5 5단계) 몹 모양 — 클라 전용 import 모듈 `mc_ent`. docs/lanes/mods-v5.md §14.
//!
//! `mc_client_init` 안에서만 (서버 isrv 에서는 트랩). 모델은 v4 애니 모델(.bbmodel·.glb, 블록 단위·+Y 위·발 가운데 원점),
//! 텍스처는 .png — 둘 다 자원 묶음(`mc189_res!`)의 이름. 히트박스는 `reg::entity_def` 의 너비·높이 (모양은 그리기만).

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_ent"))]
extern "C" {
    #[link_name = "model"]
    fn ent_model(json_ptr: u32, json_len: u32) -> i32;
}

/// 모양 JSON 그대로: `{"entity":"이름","model":"x.bbmodel","texture":"x.png","clips"?:"x.json","idle"?,"walk"?,"death"?,"scale"?}`.
/// idle·walk 는 limbSwingAmount 로 섞고, death 가 없으면 정품처럼 옆으로 쓰러진다. 성공이면 true
pub fn model_json(json: &str) -> bool {
    unsafe { ent_model(json.as_ptr() as u32, json.len() as u32) == 0 }
}

/// 흔한 경우: 이름·모델·텍스처·쉬기/걷기 클립 (클립 이름이 빈 문자열이면 없음)
pub fn model(entity: &str, model: &str, texture: &str, idle: &str, walk: &str) -> bool {
    let mut s = alloc::string::String::new();
    let q = |s: &mut alloc::string::String, k: &str, v: &str| {
        s.push_str(if s.is_empty() { "{\"" } else { ",\"" });
        s.push_str(k);
        s.push_str("\":\"");
        s.push_str(v);
        s.push('"');
    };
    q(&mut s, "entity", entity);
    q(&mut s, "model", model);
    q(&mut s, "texture", texture);
    q(&mut s, "idle", idle);
    q(&mut s, "walk", walk);
    s.push('}');
    model_json(&s)
}
