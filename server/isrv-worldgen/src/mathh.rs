//! MathHelper (ns) — 사인표·floor 등 정품과 같은 근사.

use std::sync::OnceLock;

fn sin_table() -> &'static [f32; 65536] {
    static T: OnceLock<Box<[f32; 65536]>> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = Box::new([0f32; 65536]);
        for (i, v) in t.iter_mut().enumerate() {
            *v = (i as f64 * std::f64::consts::PI * 2.0 / 65536.0).sin() as f32;
        }
        t
    })
}

#[inline]
pub fn sin(v: f32) -> f32 {
    sin_table()[((v * 10430.378f32) as i32 & 65535) as usize]
}
#[inline]
pub fn cos(v: f32) -> f32 {
    sin_table()[((v * 10430.378f32 + 16384.0f32) as i32 & 65535) as usize]
}
#[inline]
pub fn sqrt_f(v: f32) -> f32 {
    (v as f64).sqrt() as f32
}
#[inline]
pub fn floor_d(v: f64) -> i32 {
    let i = v as i32;
    if v < i as f64 { i - 1 } else { i }
}
#[inline]
pub fn floor_d_long(v: f64) -> i64 {
    let i = v as i64;
    if v < i as f64 { i - 1 } else { i }
}
#[inline]
pub fn floor_f(v: f32) -> i32 {
    let i = v as i32;
    if v < i as f32 { i - 1 } else { i }
}
#[inline]
pub fn clamp_d(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo { lo } else if v > hi { hi } else { v }
}
#[inline]
pub fn clamp_f(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo { lo } else if v > hi { hi } else { v }
}
#[inline]
pub fn denormalize_clamp(lo: f64, hi: f64, s: f64) -> f64 {
    if s < 0.0 { lo } else if s > 1.0 { hi } else { lo + (hi - lo) * s }
}
/// java Math.round(double) (JDK 7+): floor(x + 0.5), 0.49999999999999994 예외 포함.
#[inline]
pub fn java_round(v: f64) -> i64 {
    if v != v { return 0; }
    let r = (v + 0.5).floor();
    // JDK 17 은 0.49999999999999994 → 0 (정확 반올림). floor(x+0.5) 가 1 을 주는 경계만 보정.
    if r - v > 0.5 { (r - 1.0) as i64 } else { r as i64 }
}

/// MathHelper.ceiling_float_int
#[inline]
pub fn ceil_f(v: f32) -> i32 {
    let i = v as i32;
    if v > i as f32 { i + 1 } else { i }
}
