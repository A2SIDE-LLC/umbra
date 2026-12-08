//! (v4) 뼈대 애니메이션 — docs/lanes/mods-v4-anim.md §3 표. `mc189_mod!(T, abi = 4, …)` 모드만 쓸 수 있다.
//!
//! 흐름: [`Model::load`] (glTF .glb 또는 Blockbench .bbmodel 바이트 + `hud::image_load` 그림) → [`Model::add_clips`]
//! (Bedrock .animation.json 등을 뼈 이름으로 붙임) → [`Actor::new`] → [`Actor::play`] (크로스페이드) 또는 [`Actor::layer`]
//! (가중치 2~4개 직접 섞기) → [`Actor::attach`] (플레이어 뼈) / [`Actor::body`] (엔티티 몸 자리, 1인칭 몸 선택).
//! 시간은 호스트가 프레임마다 흘린다. 전부 **그리기 전용** — 히트박스·이동·서버 패킷은 그대로다.
#![allow(clippy::missing_safety_doc)]

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc"))]
extern "C" {
    pub fn anim_load(ptr: u32, len: u32, tex: i32) -> i32;
    pub fn res_anim(name_ptr: u32, name_len: u32, tex: i32) -> i32;
    pub fn anim_free(h: i32);
    pub fn anim_clips_add(h: i32, ptr: u32, len: u32) -> i32;
    pub fn anim_clip_find(h: i32, name_ptr: u32, name_len: u32) -> i32;
    pub fn anim_clip_len(h: i32, clip: i32) -> f32;
    pub fn anim_bone_find(h: i32, name_ptr: u32, name_len: u32) -> i32;
    pub fn actor_new(h: i32) -> i32;
    pub fn actor_free(a: i32);
    pub fn actor_layer(a: i32, slot: i32, clip: i32, time: f32, weight: f32, speed: f32) -> i32;
    pub fn actor_play(a: i32, clip: i32, fade: f32, flags: i32) -> i32;
    pub fn actor_time(a: i32, slot: i32) -> f32;
    pub fn actor_bone(a: i32, bone: i32, rx: f32, ry: f32, rz: f32, px: f32, py: f32, pz: f32) -> i32;
    pub fn actor_attach(a: i32, entity: i32, bone: i32, ox: f32, oy: f32, oz: f32, rx: f32, ry: f32, rz: f32, scale: f32) -> i32;
    pub fn actor_body(a: i32, entity: i32, flags: i32) -> i32;
    pub fn actor_fp_hide(a: i32, bone: i32, on: i32) -> i32;
    pub fn actor_detach(a: i32);
}

/// 섞는 층 수 (배우 하나)
pub const LAYERS: i32 = 4;

/// [`Actor::body`] flags
pub mod body {
    /// 정품 몸(겹층·갑옷·손 아이템 포함)을 그리지 않는다
    pub const HIDE_VANILLA: i32 = 1;
    /// 내 플레이어면 1인칭에서도 그린다 (머리 뼈는 [`super::Actor::fp_hide`] 로 숨겨라)
    pub const FIRST_PERSON: i32 = 2;
}

/// 애니 모델 핸들
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Model(pub i32);

/// 클립 번호 (모델 안)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clip(pub i32);

impl Model {
    /// .glb (머리 `glTF`) 또는 .bbmodel JSON 바이트를 올린다. 실패(형식·한도·그림 핸들)면 `None`.
    pub fn load(bytes: &[u8], tex: i32) -> Option<Model> {
        let h = unsafe { anim_load(bytes.as_ptr() as u32, bytes.len() as u32, tex) };
        (h >= 0).then_some(Model(h))
    }

    /// 자원 묶음(mc189-res)의 `.glb`·`.bbmodel` 을 올린다.
    pub fn res(name: &str, tex: i32) -> Option<Model> {
        let h = unsafe { res_anim(name.as_ptr() as u32, name.len() as u32, tex) };
        (h >= 0).then_some(Model(h))
    }

    /// 다른 파일(Bedrock .animation.json · .bbmodel · .glb)의 클립을 뼈 이름으로 붙인다. 붙인 수.
    pub fn add_clips(self, bytes: &[u8]) -> Option<u32> {
        let n = unsafe { anim_clips_add(self.0, bytes.as_ptr() as u32, bytes.len() as u32) };
        (n >= 0).then_some(n as u32)
    }

    pub fn clip(self, name: &str) -> Option<Clip> {
        let c = unsafe { anim_clip_find(self.0, name.as_ptr() as u32, name.len() as u32) };
        (c >= 0).then_some(Clip(c))
    }

    /// 클립 길이 (초)
    pub fn clip_len(self, c: Clip) -> Option<f32> {
        let l = unsafe { anim_clip_len(self.0, c.0) };
        (l >= 0.0).then_some(l)
    }

    pub fn bone(self, name: &str) -> Option<i32> {
        let b = unsafe { anim_bone_find(self.0, name.as_ptr() as u32, name.len() as u32) };
        (b >= 0).then_some(b)
    }

    /// 해제 (이 모델의 배우도 사라진다)
    pub fn free(self) {
        unsafe { anim_free(self.0) }
    }
}

/// 배우 = 모델 하나 + 섞는 층 4개 + 놓을 자리
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Actor(pub i32);

impl Actor {
    pub fn new(m: Model) -> Option<Actor> {
        let a = unsafe { actor_new(m.0) };
        (a >= 0).then_some(Actor(a))
    }

    /// 크로스페이드 재생 (`fade` 초, 0 = 바로). 같은 클립이 이미 켜지는 중이면 그대로 (`restart` 면 처음부터). 쓴 층 번호.
    pub fn play(self, c: Clip, fade: f32, restart: bool) -> Option<i32> {
        let s = unsafe { actor_play(self.0, c.0, fade, restart as i32) };
        (s >= 0).then_some(s)
    }

    /// 층 직접 쓰기: 시간(초)·가중치 0..=1·배속(0 = 시간 고정). `None` = 층 비우기.
    pub fn layer(self, slot: i32, c: Option<Clip>, time: f32, weight: f32, speed: f32) -> bool {
        unsafe { actor_layer(self.0, slot, c.map_or(-1, |c| c.0), time, weight, speed) == 0 }
    }

    /// 층의 지금 시간 (초)
    pub fn time(self, slot: i32) -> Option<f32> {
        let t = unsafe { actor_time(self.0, slot) };
        (t >= 0.0).then_some(t)
    }

    /// 뼈 덧붙임: 클립 위에 회전(라디안, Z·Y·X)·위치(픽셀)를 더한다. 모두 0 이면 지운다.
    pub fn bone_offset(self, bone: i32, rot: [f32; 3], pos: [f32; 3]) -> bool {
        unsafe { actor_bone(self.0, bone, rot[0], rot[1], rot[2], pos[0], pos[1], pos[2]) == 0 }
    }

    /// 플레이어 정품 뼈(`pose::bone::*`, 0..=11)에 붙인다. 위치 픽셀·회전 도·배율 0.1..=4 (v3 `model::attach` 와 같은 규약).
    pub fn attach(self, entity: i32, bone: i32, at: crate::model::Place) -> bool {
        let [ox, oy, oz] = at.offset;
        let [rx, ry, rz] = at.rot;
        unsafe { actor_attach(self.0, entity, bone, ox, oy, oz, rx, ry, rz, at.scale) == 0 }
    }

    /// 엔티티 몸 자리(발·몸 방향)에 놓는다. flags = [`body`] 비트.
    pub fn body(self, entity: i32, flags: i32) -> bool {
        unsafe { actor_body(self.0, entity, flags) == 0 }
    }

    /// 1인칭에서 이 뼈와 그 아래를 숨긴다 (머리 등)
    pub fn fp_hide(self, bone: i32, on: bool) -> bool {
        unsafe { actor_fp_hide(self.0, bone, on as i32) == 0 }
    }

    pub fn detach(self) {
        unsafe { actor_detach(self.0) }
    }

    pub fn free(self) {
        unsafe { actor_free(self.0) }
    }
}
