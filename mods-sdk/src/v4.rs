//! (v4) 공통 타입 — v4 레인(core `fx` · anim · caps)이 같이 쓰는 작은 값들. docs/lanes/mods-v4.md §2.
//!
//! - 좌표는 월드 블록 단위 `f64` (v2 `world::line` 과 같다), 색은 `0xAARRGGBB`.
//! - 시간은 클라 틱(20Hz) 단위 `i32`. 호스트가 1..=200 (10초)로 자른다.
//! - v4 import 결과 규칙: 성공 0 또는 핸들(≥0), 실패 -1 (v2/v3 와 같다) → [`ok`] 로 `Result` 로 바꿀 수 있다.

/// 월드 좌표 (블록 단위).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 0.0 };

    pub const fn new(x: f64, y: f64, z: f64) -> Vec3 {
        Vec3 { x, y, z }
    }
    pub fn add(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    pub fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    pub fn scale(self, k: f64) -> Vec3 {
        Vec3::new(self.x * k, self.y * k, self.z * k)
    }
    pub fn length_sq(self) -> f64 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }
    /// a 에서 b 로 t (0..1)
    pub fn lerp(self, b: Vec3, t: f64) -> Vec3 {
        self.add(b.sub(self).scale(t))
    }
    pub fn arr(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }
}

impl From<[f64; 3]> for Vec3 {
    fn from(a: [f64; 3]) -> Vec3 {
        Vec3::new(a[0], a[1], a[2])
    }
}

/// `0xAARRGGBB` 색.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Argb(pub u32);

impl Argb {
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Argb {
        Argb(((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32)
    }
    pub const fn alpha(self) -> u8 {
        (self.0 >> 24) as u8
    }
    /// 알파만 바꾼다
    pub const fn with_alpha(self, a: u8) -> Argb {
        Argb(((a as u32) << 24) | (self.0 & 0x00FF_FFFF))
    }
}

/// 호스트 결과 규칙: ≥ 0 이면 `Ok(값)`, -1 이면 `Err(())`.
pub fn ok(v: i32) -> Result<i32, ()> {
    if v >= 0 { Ok(v) } else { Err(()) }
}

/// 호스트가 v4 이펙트 길이를 자르는 한도 (틱).
pub const MAX_TICKS: i32 = 200;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 색과_좌표() {
        assert_eq!(Argb::rgba(0x11, 0x22, 0x33, 0x44).0, 0x4411_2233);
        assert_eq!(Argb(0xFF00_FF00).with_alpha(0x80).0, 0x8000_FF00);
        assert_eq!(Vec3::new(0.0, 0.0, 0.0).lerp(Vec3::new(2.0, 4.0, 6.0), 0.5), Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(ok(3), Ok(3));
        assert_eq!(ok(-1), Err(()));
    }
}
