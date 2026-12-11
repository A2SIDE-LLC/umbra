//! (v4) 렌더 — import 모듈 `mc_render`. docs/lanes/mods-v4-render.md.
//!
//! 켜는 것: 후처리 효과(블룸·비네트·LUT 색보정·안개·물 반사·동적 조명·그림자),
//! 블록 id:meta 모델 교체, 엔티티 종류 모델 교체(v3 큐브 또는 v4 anim), 동적 조명 추가.
//!
//! **전부 시각 전용**이다. 히트박스·충돌·물리·서버로 가는 패킷(C03~C06)은 그대로다.
//! `mc_abi = 4` 모드만 쓸 수 있다. 후처리는 기본이 전부 꺼짐 — 모드가 켠 것만 화면이 바뀐다.
use crate::v4::{ok, Argb, Vec3};

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_render"))]
extern "C" {
    fn post_pass(ptr: u32, len: u32, on: i32) -> i32;
    fn post_uniform(ptr: u32, len: u32, v: f32) -> i32;
    fn post_enabled() -> i32;
    #[link_name = "thermal_filter"]
    fn thermal_filter_raw(kp: u32, kn: i32, ip: u32, idn: i32) -> i32;
    fn block_model_override(id: i32, meta: i32, model_ptr: u32, model_len: u32, tex_ptr: u32, tex_len: u32) -> i32;
    fn entity_model_override(kind: i32, model_ptr: u32, model_len: u32, tex: i32) -> i32;
    fn entity_anim_override(kind: i32, anim: i32) -> i32;
    fn dyn_light(x: f64, y: f64, z: f64, argb: u32, radius: f32, ticks: i32) -> i32;
}

/// 효과 이름 (모드 import `post_pass` 와 셰이더 팩 `enable` 이 같은 이름을 쓴다)
pub mod pass {
    pub const BLOOM: &str = "bloom";
    pub const VIGNETTE: &str = "vignette";
    pub const LUT: &str = "lut";
    pub const FOG: &str = "fog";
    pub const WATER: &str = "water";
    pub const DYN_LIGHT: &str = "dyn_light";
    pub const SHADOW: &str = "shadow";
    /// (sbwengine 11) 열화상 — 원본 SBW 열화상 고글·탈것 열화상(ScopeThermalRenderer 전체 화면 + rendertype_thermal_vision):
    /// 열원(기본 = 산 것, [`super::thermal_filter`] · draw3 `flag::HEAT`)만 밝고 나머지는 어두운 흑백 16 단계 + 알갱이 + 주사선 + 비네트.
    /// 정품 손·든 것은 차갑게, 렌즈(`cam::lens`)는 열화상이 합쳐진 장면을 확대한다. 다른 효과와 따로 (블룸 등 텍스처를 만들지 않음)
    pub const THERMAL: &str = "thermal";
}

/// uniform 이름 (docs/lanes/mods-v4-render.md §3). 범위 밖 값은 호스트가 자른다.
pub mod uniform {
    pub const BLOOM_STRENGTH: &str = "bloom_strength";
    pub const BLOOM_THRESHOLD: &str = "bloom_threshold";
    pub const BLOOM_KNEE: &str = "bloom_knee";
    pub const VIGNETTE_STRENGTH: &str = "vignette_strength";
    pub const VIGNETTE_SOFTNESS: &str = "vignette_softness";
    pub const LUT_MIX: &str = "lut_mix";
    pub const SATURATION: &str = "saturation";
    pub const CONTRAST: &str = "contrast";
    pub const BRIGHTNESS: &str = "brightness";
    pub const FOG_STRENGTH: &str = "fog_strength";
    pub const FOG_START: &str = "fog_start";
    pub const FOG_END: &str = "fog_end";
    pub const WATER_STRENGTH: &str = "water_strength";
    pub const WATER_LEVEL: &str = "water_level";
    pub const WATER_RIPPLE: &str = "water_ripple";
    pub const LIGHT_STRENGTH: &str = "light_strength";
    pub const SHADOW_STRENGTH: &str = "shadow_strength";
    /// (sbwengine 11) 열화상 화소 덩어리 크기 1..16 (원본 PixelSize 1.5)
    pub const THERMAL_PIXEL: &str = "thermal_pixel";
    /// (sbwengine 11) 열화상 알갱이 0..1 (원본 NoiseStrength 0.09)
    pub const THERMAL_NOISE: &str = "thermal_noise";
    /// (sbwengine 11) 열화상 비네트 0..1 (원본 VignetteStrength 0.90)
    pub const THERMAL_VIGNETTE: &str = "thermal_vignette";
}

/// 엔티티 종류 번호. `mc_render.entity_model_override` 의 kind.
pub mod kind {
    pub const PLAYER: i32 = -1;
    /// Spawn Mob type (정품 1.8: 50 크리퍼 … 120 주민)
    pub const fn mob(t: u8) -> i32 {
        t as i32
    }
    /// Spawn Object type (2 아이템, 10 마인카트 …)
    pub const fn object(t: u8) -> i32 {
        1000 + t as i32
    }
}

/// 후처리 효과 켜기/끄기. 모르는 이름이면 `Err(())`.
pub fn set_pass(name: &str, on: bool) -> Result<(), ()> {
    ok(unsafe { post_pass(name.as_ptr() as u32, name.len() as u32, on as i32) }).map(|_| ())
}

/// (sbwengine 11) 열화상 열원 고르기. `kinds` = [`kind`] 번호 (플레이어 -1 · 몹 종류 · 물체 1000+종류), `ids` = 엔티티 번호 (투명·종류와 상관없이 늘 뜨거움).
/// 둘 다 비우면 기본 = 산 것 (플레이어·몹, 투명 제외 — 원본 capture 의 `!isAlive || isInvisible` 빼기). 각 64 개까지, 모르는 종류면 `Err(())`.
/// 모드가 그리는 탈것 몸체는 이것 대신 draw3 `flag::HEAT` 로 엔진 부품만
pub fn thermal_filter(kinds: &[i32], ids: &[i32]) -> Result<(), ()> {
    ok(unsafe { thermal_filter_raw(kinds.as_ptr() as u32, kinds.len() as i32, ids.as_ptr() as u32, ids.len() as i32) }).map(|_| ())
}

/// 후처리 uniform. 모르는 이름·NaN 이면 `Err(())`.
pub fn set_uniform(name: &str, v: f32) -> Result<(), ()> {
    ok(unsafe { post_uniform(name.as_ptr() as u32, name.len() as u32, v) }).map(|_| ())
}

/// 후처리 효과가 하나라도 켜져 있나 (모드 여럿이면 그중 하나라도).
pub fn enabled() -> bool {
    unsafe { post_enabled() != 0 }
}

/// 블록 id:meta 의 모델을 v3 ModelFileV1 JSON 으로 바꾼다. `meta = None` 이면 그 id 전체.
/// `tex` 는 아틀라스에 있는 텍스처 이름 (`blocks/stone`, `minecraft:blocks/stone`, `textures/blocks/stone.png`).
/// 히트박스·충돌·액체는 그대로 — 보이는 모델만 바뀐다. 바꾼 블록은 불러온 청크가 다시 지어진다.
pub fn block_model(id: u16, meta: Option<u8>, model_json: &[u8], tex: &str) -> Result<(), ()> {
    ok(unsafe {
        block_model_override(
            id as i32,
            meta.map_or(-1, |m| m as i32),
            model_json.as_ptr() as u32,
            model_json.len() as u32,
            tex.as_ptr() as u32,
            tex.len() as u32,
        )
    })
    .map(|_| ())
}

/// 엔티티 종류의 모델을 v3 ModelFileV1 JSON + `image_load` 핸들로 바꾼다.
pub fn entity_model(kind: i32, model_json: &[u8], image: i32) -> Result<(), ()> {
    ok(unsafe { entity_model_override(kind, model_json.as_ptr() as u32, model_json.len() as u32, image) }).map(|_| ())
}

/// 엔티티 종류의 모델을 v4 anim 모델(`anim_load` 핸들)로 바꾼다. 정지(쉬는) 자세로 그린다.
pub fn entity_anim(kind: i32, anim: i32) -> Result<(), ()> {
    ok(unsafe { entity_anim_override(kind, anim) }).map(|_| ())
}

/// 동적 조명 하나를 `ticks` 동안. 클라 라이트맵 위에 **더하기만** 한다 (서버 빛·밝기 계산은 그대로).
/// 반지름 0.1..=32 블록, ticks 1..=200. `color` 알파는 무시, `Argb(0)` 이면 흰색.
pub fn light(at: Vec3, color: Argb, radius: f32, ticks: i32) -> Result<(), ()> {
    ok(unsafe { dyn_light(at.x, at.y, at.z, color.0, radius, ticks) }).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 종류_번호() {
        assert_eq!(kind::PLAYER, -1);
        assert_eq!(kind::mob(50), 50);
        assert_eq!(kind::object(10), 1010);
    }
}
