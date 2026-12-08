//! 호스트 imports (모듈 `mc`). 포인터는 wasm 선형 메모리 주소(u32).
//! 보통은 안전 래퍼를 쓴다.
#![allow(clippy::missing_safety_doc)]

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc"))]
extern "C" {
    pub fn log(ptr: u32, len: u32);
    pub fn subscribe(mask: u32);
    pub fn hud_text(x: f32, y: f32, argb: u32, shadow: u32, ptr: u32, len: u32) -> f32;
    pub fn hud_rect(x0: f32, y0: f32, x1: f32, y1: f32, argb: u32);
    pub fn text_width(ptr: u32, len: u32) -> f32;
    pub fn player(out_ptr: u32, out_len: u32) -> u32;
    pub fn client(out_ptr: u32, out_len: u32) -> u32;
    pub fn key_register(name_ptr: u32, name_len: u32, default_lwjgl: i32) -> u32;
    pub fn key_down(id: u32) -> u32;
    pub fn chat_show(ptr: u32, len: u32);
    pub fn chat_send(ptr: u32, len: u32);
    pub fn config_get(key_ptr: u32, key_len: u32, out_ptr: u32, out_len: u32) -> i32;
    pub fn config_set(key_ptr: u32, key_len: u32, val_ptr: u32, val_len: u32);
    pub fn now_ms() -> u64;
}

// ABI v2 imports (`docs/lanes/mods-v2-abi.md` 표 그대로). v2 모드(`mc_abi()==2`)만 써야 한다 —
// v1 모드가 하나라도 부르면 호스트가 로드를 거부한다. 안 쓰는 import 는 wasm 에 안 들어간다.
#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc"))]
extern "C" {
    // §2 읽기
    pub fn inventory(out_ptr: u32, out_len: u32) -> i32;
    pub fn effects(out_ptr: u32, out_len: u32) -> i32;
    pub fn scoreboard(out_ptr: u32, out_len: u32) -> i32;
    pub fn tab(out_ptr: u32, out_len: u32) -> i32;
    pub fn block(x: i32, y: i32, z: i32) -> i32;
    pub fn blocks(x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, out_ptr: u32, out_len: u32) -> i32;
    pub fn height(x: i32, z: i32) -> i32;
    pub fn entities(out_ptr: u32, out_len: u32) -> i32;
    /// (v3+) 내 엔티티 번호, 없으면 -1
    pub fn self_id() -> i32;
    pub fn entity_name(id: i32, out_ptr: u32, out_len: u32) -> i32;
    pub fn entity_equip(id: i32, out_ptr: u32, out_len: u32) -> i32;
    // §3 그리기·자원
    pub fn hud_item(x: i32, y: i32, id: i32, damage: i32, count: i32, ench: i32);
    pub fn image_load(ptr: u32, len: u32) -> i32;
    pub fn hud_image(h: i32, x: i32, y: i32, w: i32, hh: i32, u0: f32, v0: f32, u1: f32, v1: f32, argb: u32);
    pub fn world_line(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64, argb: u32, width: f32);
    pub fn world_box(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64, argb: u32);
    pub fn world_text(x: f64, y: f64, z: f64, argb: u32, ptr: u32, len: u32);
    pub fn sound_play(ptr: u32, len: u32, vol: f32, pitch: f32);
    // §4 조작
    pub fn set_zoom(mul: f32);
    pub fn set_hold(kind: i32, on: i32);
    pub fn freelook(on: i32);
    pub fn action(kind: i32, arg: i32) -> i32;
    /// 반환값 없음으로 가정 (mods-v2.md §3 표에 반환이 없다).
    pub fn channel_send(name_ptr: u32, name_len: u32, data_ptr: u32, data_len: u32);
    // §5 모드 화면 (ui_* 시그니처는 abi 표에 없어 SDK 가 정함 — handoff 참고)
    pub fn screen_open(id: u32);
    pub fn ui_button(x: i32, y: i32, w: i32, h: i32, ptr: u32, len: u32) -> i32;
    pub fn ui_slider(x: i32, y: i32, w: i32, h: i32, ptr: u32, len: u32, value: f32) -> f32;
}

// ---- modev ---- 지금 접속 버전 (읽기 전용, docs/lanes/extendversion.md §2). mc_abi >= 2.
// 쓴 바이트 수: i32 프로토콜 번호(LE) + 버전 이름 UTF-8 (예: 340 + "1.12.2")
#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc"))]
extern "C" {
    pub fn game_version(out_ptr: u32, out_len: u32) -> u32;
}

// ABI v3 imports — docs/lanes/mods-v3-abi.md §2 (A3 확정 표, b2e49ad) 그대로 11개. v3 모드(`mc_abi()==3`)만 쓴다.
// 전부 그리기 전용 — 히트박스·충돌·물리·서버로 가는 위치/시선(C03~C06)에 닿지 않고, 패킷 보내기류도 없다.
#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc"))]
extern "C" {
    pub fn pose_set(bone: i32, rx: f32, ry: f32, rz: f32, px: f32, py: f32, pz: f32) -> i32;
    pub fn model_load(ptr: u32, len: u32, tex: i32) -> i32;
    pub fn model_free(h: i32);
    pub fn attach(entity: i32, bone: i32, model: i32, ox: f32, oy: f32, oz: f32, rx: f32, ry: f32, rz: f32, scale: f32) -> i32;
    pub fn detach(h: i32);
    pub fn skin_override(kind: i32, tex: i32) -> i32;
    pub fn entity_model(kind: i32, model: i32) -> i32;
    pub fn camera_set(mode: i32, ox: f32, oy: f32, oz: f32, shake: f32) -> i32;
    pub fn sound_loop(name_ptr: u32, name_len: u32, entity: i32, vol: f32, pitch: f32) -> i32;
    pub fn sound_loop_stop(h: i32);
    pub fn emote_play(id: i32) -> i32;
    // 자원 묶음 mc189-res (A3 73cd601, abi 표 §1 — 이름은 A3 가 이 커밋에서 정함)
    pub fn res_image(name_ptr: u32, name_len: u32) -> i32;
    pub fn res_model(name_ptr: u32, name_len: u32, tex: i32) -> i32;
}

// 모드끼리 API — B3 protocol §7 확정표 (cf59fae, src/mods/host.rs). mc_abi >= 3 에서만 링크된다.
// export_fn 0 성공 · -1 거부(이름 1~64바이트·공백 없음, 32개까지). call_mod 티켓(≥1) · -1 거부, 답은 이벤트 18.
// mod_reply 는 이벤트 17(ModCall) 처리 안에서만 뜻이 있다 (16 KiB 넘으면 호스트가 버림, 돌려주는 값 없음).
#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc"))]
extern "C" {
    pub fn export_fn(name_ptr: u32, name_len: u32) -> i32;
    pub fn call_mod(mod_ptr: u32, mod_len: u32, fn_ptr: u32, fn_len: u32, data_ptr: u32, data_len: u32) -> i32;
    pub fn mod_reply(ptr: u32, len: u32);
}

// 탈것 추가 키 — B3 protocol §7 확정표. 진짜 키가 눌린 동안만 비트가 켜진다 (자동 입력 없음).
// 서버로 가는 `gesshoku:veh` Input 에 실리므로 "보이는 것만" 예제에서는 쓰지 않는다.
#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc"))]
extern "C" {
    pub fn veh_key_bind(key: u32, bit: u32) -> u32;
}
