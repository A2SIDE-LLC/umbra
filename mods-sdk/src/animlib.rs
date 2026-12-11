//! 키프레임 애니메이션 라이브러리 — 클라 `mc_anim` (묶음 base, **모든 mc_abi**) · 서버 `mc_srv_anim` (묶음 server, v5/v7).
//! 엔진 문서 docs/lanes/animlib.md. 전부 **보이는 것만** — 판정·히트박스·이동·서버 패킷과 무관하다.
//!
//! 클립은 모드 묶음(`res/`)의 `*.animation.json` (Bedrock · Emotecraft `bend`/`axis` · GeckoLib 이징) 이나
//! `*.bbmodel` (Blockbench 애니메이션) 이다. 이름은 파일 안 애니메이션 이름 그대로 (`animation.knight.slash`),
//! 다른 모드 것은 `모드id:이름`. 대상은 내 몸(-1) · 남의 플레이어 · 정품 몹(주민·좀비 피그맨·철 골렘·네발…) 의 엔티티 id.
//!
//! ```ignore
//! use mc189_mod_sdk::animlib::{self, Play};
//! // 내 몸에 공격 모션 (오른손 기준 클립을 왼손으로 하려면 .mirror())
//! Play::new("animation.knight.slash").slot(0).prio(10).fade(0.08, 0.15).on(-1);
//! // 몹 하나에 반복 자세, 다리만 반쯤
//! Play::new("animation.guard.idle").looped().on(eid);
//! animlib::set_mask(eid, 0, "right_leg,left_leg:0.5,*:1");
//! // 키프레임 사건 (timeline · sound_effects · particle_effects). 소리 사건은 엔진이 묶음의 같은 이름 .ogg 를 알아서 낸다
//! for e in animlib::events() { if e.name == "hit" { /* 효과 */ } }
//! // 서버에서 (모두에게 동기화 — 늦게 본 사람도 진행 중 위치부터)
//! animlib::srv::play(&Play::new("animation.knight.slash").fade(0.1, 0.2), eid);
//! ```
#![allow(clippy::missing_safety_doc)]

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// 재생 깃발 (엔진 mc189_isrv::animlib::flag 와 같은 값)
pub mod flag {
    /// 덮지 않고 더한다
    pub const ADDITIVE: i32 = 1 << 0;
    /// 좌우 반전 (right_ ↔ left_, 회전 y·z · 위치 x 부호)
    pub const MIRROR: i32 = 1 << 1;
    /// 1인칭에서도 (내 몸)
    pub const FIRST_PERSON: i32 = 1 << 2;
    /// 생동감 애니메이션(liveanim)을 이 층 가중치만큼 끈다
    pub const NO_LIVE: i32 = 1 << 3;
    /// (예약) 서버 동기 표시
    pub const SYNC: i32 = 1 << 4;
    /// 같은 칸·같은 클립이어도 처음부터
    pub const RESTART: i32 = 1 << 5;
    /// 파일 설정과 상관없이 반복
    pub const LOOP: i32 = 1 << 6;
    /// 끝 자세로 멈춤 (stop 까지)
    pub const HOLD: i32 = 1 << 7;
}

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_anim"))]
extern "C" {
    #[link_name = "load"]
    fn a_load(fp: u32, fl: u32, op: u32, ol: u32) -> i32;
    #[link_name = "load_bytes"]
    fn a_load_bytes(dp: u32, dl: u32, op: u32, ol: u32) -> i32;
    #[link_name = "length"]
    fn a_length(np: u32, nl: u32) -> f32;
    #[link_name = "play"]
    fn a_play(eid: i32, np: u32, nl: u32, slot: i32, prio: i32, flags: i32, fi: f32, fo: f32, sp: f32, w: f32, start: f32) -> f32;
    #[link_name = "stop"]
    fn a_stop(eid: i32, slot: i32, fade: f32) -> i32;
    #[link_name = "time"]
    fn a_time(eid: i32, slot: i32) -> f32;
    #[link_name = "server"]
    fn a_server(eid: i32, slot: i32) -> f32;
    #[link_name = "set"]
    fn a_set(eid: i32, slot: i32, w: f32, sp: f32) -> i32;
    #[link_name = "set_mask"]
    fn a_set_mask(eid: i32, slot: i32, p: u32, n: u32) -> i32;
    #[link_name = "event"]
    fn a_event(buf: u32, cap: u32) -> i32;
}

/// 재생 하나 (만들고 `.on(eid)` / `srv::play`)
#[derive(Clone, Debug, PartialEq)]
pub struct Play<'a> {
    pub clip: &'a str,
    /// 칸 0..=15 — 같은 칸에 새로 틀면 바꾼다
    pub slot: i32,
    /// 높을수록 위 (-128..=127)
    pub prio: i32,
    pub flags: i32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub speed: f32,
    pub weight: f32,
    /// 시작 시각 (초)
    pub start: f32,
}

impl<'a> Play<'a> {
    pub fn new(clip: &'a str) -> Self {
        Play { clip, slot: 0, prio: 0, flags: 0, fade_in: 0.1, fade_out: 0.1, speed: 1.0, weight: 1.0, start: 0.0 }
    }
    pub fn slot(mut self, s: i32) -> Self {
        self.slot = s;
        self
    }
    pub fn prio(mut self, p: i32) -> Self {
        self.prio = p;
        self
    }
    pub fn fade(mut self, fade_in: f32, fade_out: f32) -> Self {
        self.fade_in = fade_in;
        self.fade_out = fade_out;
        self
    }
    pub fn speed(mut self, s: f32) -> Self {
        self.speed = s;
        self
    }
    pub fn weight(mut self, w: f32) -> Self {
        self.weight = w;
        self
    }
    pub fn start(mut self, t: f32) -> Self {
        self.start = t;
        self
    }
    pub fn flags(mut self, f: i32) -> Self {
        self.flags |= f;
        self
    }
    pub fn mirror(self) -> Self {
        self.flags(flag::MIRROR)
    }
    pub fn additive(self) -> Self {
        self.flags(flag::ADDITIVE)
    }
    pub fn looped(self) -> Self {
        self.flags(flag::LOOP)
    }
    pub fn hold(self) -> Self {
        self.flags(flag::HOLD)
    }
    pub fn first_person(self) -> Self {
        self.flags(flag::FIRST_PERSON)
    }
    pub fn no_live(self) -> Self {
        self.flags(flag::NO_LIVE)
    }
    pub fn restart(self) -> Self {
        self.flags(flag::RESTART)
    }
    /// 이 클라에서만 튼다 (eid -1 = 나). 클립 길이(초) · 못 틀면 -1
    pub fn on(&self, eid: i32) -> f32 {
        unsafe { a_play(eid, self.clip.as_ptr() as u32, self.clip.len() as u32, self.slot, self.prio, self.flags, self.fade_in, self.fade_out, self.speed, self.weight, self.start) }
    }
}

/// 묶음 파일 하나를 옵션과 읽기. opts 예: `{"map":{"arm_r":"right_arm"},"space":"vanilla","names":"playeranimator"}` (빈 글 = 기본). 클립 수 · -1
pub fn load(file: &str, opts: &str) -> i32 {
    unsafe { a_load(file.as_ptr() as u32, file.len() as u32, opts.as_ptr() as u32, opts.len() as u32) }
}
/// 바이트(팩에서 읽은 것 등)를 내 모드 클립으로. 클립 수 · -1
pub fn load_bytes(data: &[u8], opts: &str) -> i32 {
    unsafe { a_load_bytes(data.as_ptr() as u32, data.len() as u32, opts.as_ptr() as u32, opts.len() as u32) }
}
/// 클립 길이 (초) · 모르면 -1
pub fn length(clip: &str) -> f32 {
    unsafe { a_length(clip.as_ptr() as u32, clip.len() as u32) }
}
/// 칸 하나 멈춤 (fade 초에 걸쳐 내려감). 멈춘 층 수
pub fn stop(eid: i32, slot: i32, fade: f32) -> i32 {
    unsafe { a_stop(eid, slot, fade) }
}
/// 이 모드가 그 엔티티에 튼 칸 전부
pub fn stop_all(eid: i32, fade: f32) -> i32 {
    unsafe { a_stop(eid, -1, fade) }
}
/// 재생 시간 (초) · 없으면 -1
pub fn time(eid: i32, slot: i32) -> f32 {
    unsafe { a_time(eid, slot) }
}
/// 서버가 (같은 모드 id 로) 튼 칸의 재생 시간 · 없으면 -1
pub fn server_time(eid: i32, slot: i32) -> f32 {
    unsafe { a_server(eid, slot) }
}
/// 가중치·속도 바로 바꾸기 (`f32::NAN` = 그대로)
pub fn set(eid: i32, slot: i32, weight: f32, speed: f32) -> bool {
    unsafe { a_set(eid, slot, weight, speed) == 0 }
}
/// 뼈 가림 `"right_arm,left_arm:0.5,*:0"` (적은 이름 > `*` > 1)
pub fn set_mask(eid: i32, slot: i32, mask: &str) -> bool {
    unsafe { a_set_mask(eid, slot, mask.as_ptr() as u32, mask.len() as u32) == 0 }
}

/// 사건 종류
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Timeline,
    Sound,
    Particle,
}

/// 키프레임 사건 하나
#[derive(Clone, Debug, PartialEq)]
pub struct AnimEvent {
    pub eid: i32,
    pub slot: i32,
    pub kind: Kind,
    /// 서버가 튼 층에서 (같은 모드 id)
    pub server: bool,
    /// 사건 시각 (재생 시간, 초)
    pub t: f32,
    pub name: String,
    pub clip: String,
    pub locator: String,
}

/// 엔진이 준 바이트 한 개 → 사건 (꼴은 src/mods/animlib.rs 설명)
pub fn decode_event(b: &[u8]) -> Option<AnimEvent> {
    if b.len() < 12 {
        return None;
    }
    let eid = i32::from_le_bytes(b[0..4].try_into().ok()?);
    let kind = match b[5] {
        0 => Kind::Timeline,
        1 => Kind::Sound,
        2 => Kind::Particle,
        _ => return None,
    };
    let t = f32::from_le_bytes(b[8..12].try_into().ok()?);
    let mut at = 12;
    let mut s = || -> Option<String> {
        let n = u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize;
        let v = String::from_utf8_lossy(b.get(at + 2..at + 2 + n)?).into_owned();
        at += 2 + n;
        Some(v)
    };
    let (name, clip, locator) = (s()?, s()?, s()?);
    Some(AnimEvent { eid, slot: b[4] as i32, kind, server: b[6] != 0, t, name, clip, locator })
}

/// 쌓인 사건을 모두 꺼낸다 (프레임·틱마다 부르면 된다 — 모드마다 64 개까지 쌓인다)
pub fn events() -> Vec<AnimEvent> {
    let mut out = Vec::new();
    let mut buf = vec![0u8; 512];
    loop {
        let n = unsafe { a_event(buf.as_mut_ptr() as u32, buf.len() as u32) };
        if n == 0 {
            break;
        }
        if n < 0 {
            if buf.len() >= 1 << 18 {
                break;
            }
            buf.resize(buf.len() * 4, 0);
            continue;
        }
        if let Some(e) = decode_event(&buf[..n as usize]) {
            out.push(e);
        }
    }
    out
}

/// 서버 쪽 (`mc_srv_anim`, 묶음 server). 클라에서 부르면 트랩. 클립은 같은 모드 묶음에서 찾는다 — 클라에도 같은 모드가 있어야 보인다.
pub mod srv {
    use super::Play;
    use alloc::string::String;

    #[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_srv_anim"))]
    extern "C" {
        #[link_name = "play"]
        fn s_play(eid: i32, np: u32, nl: u32, slot: i32, prio: i32, flags: i32, fi: f32, fo: f32, sp: f32, w: f32, start: f32) -> f32;
        #[link_name = "stop"]
        fn s_stop(eid: i32, slot: i32, fade: f32) -> i32;
        #[link_name = "length"]
        fn s_length(np: u32, nl: u32) -> f32;
        #[link_name = "time"]
        fn s_time(eid: i32, slot: i32) -> f32;
        #[link_name = "set_mask"]
        fn s_set_mask(eid: i32, slot: i32, p: u32, n: u32) -> i32;
    }

    /// 보는 月蝕 클라 모두에게 (늦게 보게 된 사람에게도 진행 중 위치부터). 클립 길이 · 엔티티가 없거나 틀리면 -1 (모르는 클립 0)
    pub fn play(p: &Play, eid: i32) -> f32 {
        unsafe { s_play(eid, p.clip.as_ptr() as u32, p.clip.len() as u32, p.slot, p.prio, p.flags, p.fade_in, p.fade_out, p.speed, p.weight, p.start) }
    }
    pub fn stop(eid: i32, slot: i32, fade: f32) -> i32 {
        unsafe { s_stop(eid, slot, fade) }
    }
    pub fn stop_all(eid: i32, fade: f32) -> i32 {
        unsafe { s_stop(eid, -1, fade) }
    }
    pub fn length(clip: &str) -> f32 {
        unsafe { s_length(clip.as_ptr() as u32, clip.len() as u32) }
    }
    pub fn time(eid: i32, slot: i32) -> f32 {
        unsafe { s_time(eid, slot) }
    }
    pub fn set_mask(eid: i32, slot: i32, mask: &str) -> bool {
        unsafe { s_set_mask(eid, slot, mask.as_ptr() as u32, mask.len() as u32) == 0 }
    }

    /// 서버 사건 시각 알림 (`srvevent::kind::ANIM_EVENT`, 구독 없이 튼 모드에만)
    #[derive(Clone, Debug, PartialEq)]
    pub struct SrvAnimEvent {
        pub eid: i32,
        pub slot: i32,
        pub t: f32,
        pub kind: super::Kind,
        pub name: String,
    }

    /// [`crate::srvevent::Event`] 가 ANIM_EVENT 면 풀기
    pub fn event_of(e: &crate::srvevent::Event) -> Option<SrvAnimEvent> {
        if e.kind != crate::srvevent::kind::ANIM_EVENT || e.nums.len() < 4 {
            return None;
        }
        let kind = match e.nums[3] as i32 {
            1 => super::Kind::Sound,
            2 => super::Kind::Particle,
            _ => super::Kind::Timeline,
        };
        Some(SrvAnimEvent { eid: e.nums[0] as i32, slot: e.nums[1] as i32, t: e.nums[2] as f32, kind, name: String::from_utf8_lossy(&e.data).into_owned() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn 사건_바이트_풀기() {
        // 엔진 src/animlib/tests.rs 사건_바이트_꼴 과 같은 바이트
        let b = [255, 255, 255, 255, 2, 1, 1, 0, 0, 0, 0, 63, 2, 0, b'a', b'b', 3, 0, b'm', b':', b'c', 0, 0];
        let e = decode_event(&b).unwrap();
        assert_eq!(e, AnimEvent { eid: -1, slot: 2, kind: Kind::Sound, server: true, t: 0.5, name: "ab".into(), clip: "m:c".into(), locator: String::new() });
        assert!(decode_event(&b[..13]).is_none());
    }

    #[test]
    fn 서버_사건_풀기() {
        let e = crate::srvevent::Event { kind: crate::srvevent::kind::ANIM_EVENT, nums: vec![7.0, 1.0, 0.25, 0.0], data: b"hit".to_vec(), ..Default::default() };
        let s = srv::event_of(&e).unwrap();
        assert_eq!((s.eid, s.slot, s.kind, s.name.as_str()), (7, 1, Kind::Timeline, "hit"));
        assert!((s.t - 0.25).abs() < 1e-6);
    }

    #[test]
    fn 재생_만들기() {
        let p = Play::new("x").slot(3).mirror().looped().fade(0.2, 0.3);
        assert_eq!((p.slot, p.flags, p.fade_in, p.fade_out), (3, flag::MIRROR | flag::LOOP, 0.2, 0.3));
    }
}
