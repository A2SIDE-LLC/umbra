//! (v4-core) 이펙트 — import 모듈 `mc_fx`. docs/lanes/mods-v4-core.md §3.
//!
//! **보이는 것·들리는 것만.** 파티클·모드 묶음의 소리(.ogg)·빔(칼 궤적)·화면 색·화면 흔들림.
//! 서버로 가는 패킷, 내 위치·시선(C03~C06), 히트박스·물리에는 닿지 않는다. `abi = 4` 모드만 쓸 수 있다
//! (v1~v3 모드가 하나라도 쓰면 호스트가 로드를 거부).
//!
//! 언제 불러도 된다 (틱·월드 그리기·이벤트). 한도: 파티클 초당 2000·한 번 64개, 소리 초당 20, 빔 동시 256, 길이 200틱.
//! 넘거나 값이 틀리면 그 호출만 `Err(())` (-1).
use crate::v4::{ok, Argb, Vec3};

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_fx"))]
extern "C" {
    pub fn particle(name_ptr: u32, name_len: u32, x: f64, y: f64, z: f64, vx: f32, vy: f32, vz: f32, count: i32, speed: f32) -> i32;
    pub fn particle_ex(name_ptr: u32, name_len: u32, x: f64, y: f64, z: f64, vx: f32, vy: f32, vz: f32, argb: u32, scale: f32, life: i32) -> i32;
    pub fn sound(name_ptr: u32, name_len: u32, x: f64, y: f64, z: f64, vol: f32, pitch: f32, flags: u32) -> i32;
    pub fn beam(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64, argb: u32, width: f32, ticks: i32) -> i32;
    pub fn screen_tint(argb: u32, ticks: i32) -> i32;
    pub fn shake(strength: f32, ticks: i32) -> i32;
}

/// 정품 파티클 `count` 개 (이름은 정품 S2A 이름표: `flame`·`crit`·`magicCrit`·`reddust`·`spell`·`portal`·`heart` …).
/// `count == 1` 이면 `vel` 이 그대로 속도, `count > 1` 이면 `vel` 은 퍼짐(가우스 반경)이고 `speed` 가 무작위 속도 크기 —
/// 서버의 S2A 파티클 패킷과 같은 뜻이다. 정품처럼 16칸 밖·「파티클: 최소」 설정이면 그려지지 않는다.
pub fn particles(name: &str, at: Vec3, vel: [f32; 3], count: i32, speed: f32) -> Result<i32, ()> {
    ok(unsafe { particle(name.as_ptr() as u32, name.len() as u32, at.x, at.y, at.z, vel[0], vel[1], vel[2], count, speed) })
}

/// 파티클 하나 (속도 그대로).
pub fn particle1(name: &str, at: Vec3, vel: [f32; 3]) -> Result<(), ()> {
    particles(name, at, vel, 1, 0.0).map(|_| ())
}

/// 파티클 하나를 색·크기 배율·수명(틱)까지. 0 은 정품 값 (색 `Argb(0)`, 배율 0.0, 수명 0).
pub fn particle_tinted(name: &str, at: Vec3, vel: [f32; 3], color: Argb, scale: f32, life: i32) -> Result<(), ()> {
    ok(unsafe { particle_ex(name.as_ptr() as u32, name.len() as u32, at.x, at.y, at.z, vel[0], vel[1], vel[2], color.0, scale, life) }).map(|_| ())
}

/// 모드 묶음(`mc189-res`)의 `.ogg` 를 그 자리에서. 볼륨 0..1, 피치 0.5..2 (정품 범위로 자른다). 분류는 「플레이어」.
pub fn sound_at(res: &str, at: Vec3, vol: f32, pitch: f32) -> Result<(), ()> {
    ok(unsafe { sound(res.as_ptr() as u32, res.len() as u32, at.x, at.y, at.z, vol, pitch, 0) }).map(|_| ())
}

/// 모드 묶음의 `.ogg` 를 위치 없이 (내게만 — 버튼 소리 같은 것).
pub fn sound_ui(res: &str, vol: f32, pitch: f32) -> Result<(), ()> {
    ok(unsafe { sound(res.as_ptr() as u32, res.len() as u32, 0.0, 0.0, 0.0, vol, pitch, 1) }).map(|_| ())
}

/// 빔 한 토막: `ticks` 동안 남고 알파가 0 으로 사라진다 (깊이 검사 켬 — 벽 너머로 안 보인다). 굵기 1..10 px.
pub fn beam_line(a: Vec3, b: Vec3, color: Argb, width: f32, ticks: i32) -> Result<(), ()> {
    ok(unsafe { beam(a.x, a.y, a.z, b.x, b.y, b.z, color.0, width, ticks) }).map(|_| ())
}

/// 화면 전체 색 (번쩍임). `ticks` 동안 알파가 줄어든다. `ticks <= 0` 이면 끈다.
pub fn tint(color: Argb, ticks: i32) {
    unsafe { screen_tint(color.0, ticks) };
}

/// 그리기 카메라 흔들림 0..1 (1 = 각 방향 최대 4픽셀), `ticks` 동안 줄어든다. 조준·시선·패킷은 그대로.
pub fn camera_shake(strength: f32, ticks: i32) {
    unsafe { shake(strength, ticks) };
}

/// 칼 궤적 같은 꼬리: 점을 넣을 때마다 직전 점과 빔으로 잇는다 (`mc_fx.beam` 만 쓴다 — 새 import 없음).
#[derive(Clone, Copy, Debug)]
pub struct Trail {
    last: Option<Vec3>,
    pub color: Argb,
    pub width: f32,
    /// 한 토막이 남는 틱
    pub ticks: i32,
    /// 이보다 가까운 점은 건너뛴다 (블록)
    pub min_step: f64,
}

impl Trail {
    pub const fn new(color: Argb, width: f32, ticks: i32) -> Trail {
        Trail { last: None, color, width, ticks, min_step: 0.05 }
    }

    /// 점 하나 더하기. 빔을 하나 냈으면 true
    pub fn push(&mut self, p: Vec3) -> bool {
        match self.last {
            Some(q) if q.sub(p).length_sq() < self.min_step * self.min_step => false,
            Some(q) => {
                self.last = Some(p);
                beam_line(q, p, self.color, self.width, self.ticks).is_ok()
            }
            None => {
                self.last = Some(p);
                false
            }
        }
    }

    /// 꼬리 끊기 (다음 점부터 새로 시작)
    pub fn cut(&mut self) {
        self.last = None;
    }
}
