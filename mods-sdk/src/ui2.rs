//! (v6) 자유 그리기 — import 모듈 `mc_ui2` (권한 묶음 `ui`). docs/lanes/mods-v6-ui.md.
//!
//! 둥근 사각형(모서리마다 반지름)·테두리·선·원/호·선형/원형 그라데이션·그림자·뒤 화면 흐림을 GPU SDF 로 그린다.
//! 모드가 들고 온 TTF/OTF 글꼴(한글 됨)로 아무 크기·굵기의 글을 쓰고, 재고, 줄을 바꾸고, 자른다.
//! 자르기 스택(스크롤 목록)과 변환 스택(옮기기·늘이기·돌리기·알파), 그림 아홉 조각·물들이기, 프레임 시간.
//!
//! - **좌표는 GUI 픽셀 f32** (hud 와 같은 단위). 소수 좌표도 그대로 — 실제 창 픽셀에서 부드럽게 그린다.
//! - 색은 `0xAARRGGBB`. 그라데이션이 켜져 있으면 도형 색은 그라데이션에 곱하는 물들임이다 (`0xFFFFFFFF` = 그대로).
//! - 그리기 함수는 [`crate::Mod::hud`] 와 화면 그리기([`crate::Event::ScreenDraw`]) 안에서만 그려진다. 밖에서는 무시.
//! - 상태(변환·자르기·알파·그라데이션·글 모양·그림 거르기)는 그리기 호출마다 처음으로 돌아간다.
//! - `abi = 4` 이상 모드만 쓸 수 있다. 보이는 것만 바꾼다.
//! - 모드 화면에서 휠은 [`crate::Event::ScreenMouse`] 의 `button` 8(위)·9(아래), `down = true` 로 온다.

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_ui2"))]
extern "C" {
    fn frame_time() -> f64;
    fn frame_dt() -> f32;
    #[link_name = "save"]
    fn u_save() -> i32;
    #[link_name = "restore"]
    fn u_restore() -> i32;
    #[link_name = "translate"]
    fn u_translate(x: f32, y: f32);
    #[link_name = "scale"]
    fn u_scale(x: f32, y: f32);
    #[link_name = "rotate"]
    fn u_rotate(rad: f32);
    #[link_name = "alpha"]
    fn u_alpha(a: f32);
    fn clip_push(x: f32, y: f32, w: f32, h: f32) -> i32;
    fn clip_pop() -> i32;
    fn grad_linear(x0: f32, y0: f32, x1: f32, y1: f32, a: u32, b: u32);
    fn grad_radial(cx: f32, cy: f32, r: f32, a: u32, b: u32);
    fn grad_none();
    #[link_name = "image_filter"]
    fn u_image_filter(nearest: i32);
    #[link_name = "text_style"]
    fn u_text_style(line_mul: f32, tracking: f32);
    #[link_name = "rect"]
    fn u_rect(x: f32, y: f32, w: f32, h: f32, r0: f32, r1: f32, r2: f32, r3: f32, argb: u32) -> i32;
    #[link_name = "stroke"]
    fn u_stroke(x: f32, y: f32, w: f32, h: f32, r0: f32, r1: f32, r2: f32, r3: f32, width: f32, argb: u32) -> i32;
    #[link_name = "circle"]
    fn u_circle(cx: f32, cy: f32, r: f32, width: f32, argb: u32) -> i32;
    #[link_name = "arc"]
    fn u_arc(cx: f32, cy: f32, r: f32, width: f32, a0: f32, sweep: f32, argb: u32) -> i32;
    #[link_name = "line"]
    fn u_line(x0: f32, y0: f32, x1: f32, y1: f32, width: f32, cap: i32, argb: u32) -> i32;
    #[link_name = "shadow"]
    fn u_shadow(x: f32, y: f32, w: f32, h: f32, radius: f32, blur: f32, argb: u32) -> i32;
    #[link_name = "blur"]
    fn u_blur(x: f32, y: f32, w: f32, h: f32, r0: f32, r1: f32, r2: f32, r3: f32, strength: f32, tint: u32) -> i32;
    #[link_name = "image"]
    fn u_image(h: i32, x: f32, y: f32, w: f32, hh: f32, u0: f32, v0: f32, u1: f32, v1: f32, argb: u32) -> i32;
    #[link_name = "image_nine"]
    fn u_image_nine(h: i32, x: f32, y: f32, w: f32, hh: f32, l: f32, t: f32, r: f32, b: f32, k: f32, argb: u32) -> i32;
    fn font_load(ptr: u32, len: u32, index: u32) -> i32;
    fn font_fallback(f: i32, fb: i32) -> i32;
    fn font_metrics(f: i32, size: f32, out: u32) -> i32;
    #[link_name = "text"]
    fn u_text(f: i32, x: f32, y: f32, size: f32, weight: i32, argb: u32, ptr: u32, len: u32) -> f32;
    #[link_name = "text_box"]
    fn u_text_box(f: i32, x: f32, y: f32, w: f32, h: f32, size: f32, weight: i32, argb: u32, align: u32, ptr: u32, len: u32) -> f32;
    fn text_measure(f: i32, size: f32, weight: i32, max_w: f32, ptr: u32, len: u32, out: u32) -> i32;
    #[link_name = "hit"]
    fn u_hit(x: f32, y: f32, w: f32, h: f32) -> i32;
}

// ---------------------------------------------------------------- 시간

/// 게임 시작부터 초 (애니메이션 시계)
pub fn time() -> f64 {
    unsafe { frame_time() }
}

/// 이 모드의 지난 같은 그리기(HUD 는 HUD 끼리, 화면은 화면끼리)부터 지난 초. 첫 프레임 0, 최대 0.25
pub fn dt() -> f32 {
    unsafe { frame_dt() }
}

// ---------------------------------------------------------------- 상태

/// 지금 변환·알파를 쌓는다 (깊이 32). 넘치면 `false`
pub fn save() -> bool {
    unsafe { u_save() != 0 }
}

pub fn restore() -> bool {
    unsafe { u_restore() != 0 }
}

/// save → f → restore
pub fn saved<R>(f: impl FnOnce() -> R) -> R {
    let ok = save();
    let r = f();
    if ok {
        restore();
    }
    r
}

pub fn translate(x: f32, y: f32) {
    unsafe { u_translate(x, y) }
}

pub fn scale(sx: f32, sy: f32) {
    unsafe { u_scale(sx, sy) }
}

/// 라디안, 화면에서 시계 방향
pub fn rotate(rad: f32) {
    unsafe { u_rotate(rad) }
}

/// 알파에 곱한다 (0..1). save/restore 로 되돌린다
pub fn alpha(a: f32) {
    unsafe { u_alpha(a) }
}

/// 자르기 상자 안에서만 f 를 그린다 (지금 변환으로 옮긴 상자, 바깥 자르기와 겹침)
pub fn clip<R>(x: f32, y: f32, w: f32, h: f32, f: impl FnOnce() -> R) -> R {
    let ok = unsafe { clip_push(x, y, w, h) != 0 };
    let r = f();
    if ok {
        unsafe { clip_pop() };
    }
    r
}

/// 선형 그라데이션 (지역 좌표 (x0,y0) 에서 a, (x1,y1) 에서 b). [`no_gradient`] 까지 모든 채움에
pub fn linear_gradient(x0: f32, y0: f32, x1: f32, y1: f32, a: u32, b: u32) {
    unsafe { grad_linear(x0, y0, x1, y1, a, b) }
}

/// 원형 그라데이션 (가운데 a, 반지름 r 에서 b)
pub fn radial_gradient(cx: f32, cy: f32, r: f32, a: u32, b: u32) {
    unsafe { grad_radial(cx, cy, r, a, b) }
}

pub fn no_gradient() {
    unsafe { grad_none() }
}

/// 그림 거르기: `true` = 가장 가까운 점(픽셀 아트), 기본은 선형
pub fn image_filter(nearest: bool) {
    unsafe { u_image_filter(nearest as i32) }
}

/// 줄 간격 배율(기본 1)·자간(GUI 픽셀, 기본 0)
pub fn text_style(line_mul: f32, tracking: f32) {
    unsafe { u_text_style(line_mul, tracking) }
}

/// (모드 화면에서만) 지금 변환·자르기에서 마우스가 그 상자 안인가
pub fn hit(x: f32, y: f32, w: f32, h: f32) -> bool {
    unsafe { u_hit(x, y, w, h) != 0 }
}

// ---------------------------------------------------------------- 도형

/// 모서리 반지름 (왼위·오위·오아래·왼아래)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Radii(pub [f32; 4]);

impl Radii {
    pub const ZERO: Radii = Radii([0.0; 4]);
    pub const fn all(r: f32) -> Radii {
        Radii([r; 4])
    }
    pub const fn new(tl: f32, tr: f32, br: f32, bl: f32) -> Radii {
        Radii([tl, tr, br, bl])
    }
    /// 위 두 모서리만
    pub const fn top(r: f32) -> Radii {
        Radii([r, r, 0.0, 0.0])
    }
    pub const fn bottom(r: f32) -> Radii {
        Radii([0.0, 0.0, r, r])
    }
}

impl From<f32> for Radii {
    fn from(r: f32) -> Radii {
        Radii::all(r)
    }
}

/// 채운 둥근 사각형. 그렸으면 `true` (자르기 밖·한도면 `false`)
pub fn rect(x: f32, y: f32, w: f32, h: f32, r: impl Into<Radii>, argb: u32) -> bool {
    let [a, b, c, d] = r.into().0;
    unsafe { u_rect(x, y, w, h, a, b, c, d, argb) != 0 }
}

/// 테두리 — 상자 **안쪽**으로 `width`
pub fn stroke(x: f32, y: f32, w: f32, h: f32, r: impl Into<Radii>, width: f32, argb: u32) -> bool {
    let [a, b, c, d] = r.into().0;
    unsafe { u_stroke(x, y, w, h, a, b, c, d, width, argb) != 0 }
}

/// 채운 원
pub fn circle(cx: f32, cy: f32, r: f32, argb: u32) -> bool {
    unsafe { u_circle(cx, cy, r, 0.0, argb) != 0 }
}

/// 고리 (바깥 반지름 r, 굵기 width)
pub fn ring(cx: f32, cy: f32, r: f32, width: f32, argb: u32) -> bool {
    unsafe { u_circle(cx, cy, r, width, argb) != 0 }
}

/// 호: 시작각 a0 에서 sweep 만큼 (라디안, 0 = 오른쪽, + = 시계 방향), 바깥 반지름 r, 굵기 width, 둥근 끝
pub fn arc(cx: f32, cy: f32, r: f32, width: f32, a0: f32, sweep: f32, argb: u32) -> bool {
    unsafe { u_arc(cx, cy, r, width, a0, sweep, argb) != 0 }
}

/// 선분. `round` 면 둥근 끝, 아니면 자른 끝
pub fn line(x0: f32, y0: f32, x1: f32, y1: f32, width: f32, round: bool, argb: u32) -> bool {
    unsafe { u_line(x0, y0, x1, y1, width, round as i32, argb) != 0 }
}

/// 그림자: 둥근 상자(반지름 radius)를 blur GUI 픽셀만큼 번진 것. 보통 상자보다 조금 아래에 먼저 그린다
pub fn shadow(x: f32, y: f32, w: f32, h: f32, radius: f32, blur: f32, argb: u32) -> bool {
    unsafe { u_shadow(x, y, w, h, radius, blur, argb) != 0 }
}

/// 뒤 게임 화면을 흐려 둥근 상자 안에. strength 0..1 (반 크기 화면에서 1 이면 아주 흐림),
/// tint 의 알파만큼 그 색을 섞는다 (예 `0x60101018`). 흐림은 GUI 를 그리기 **전** 화면(월드·덮개)을 읽는다.
pub fn blur(x: f32, y: f32, w: f32, h: f32, r: impl Into<Radii>, strength: f32, tint: u32) -> bool {
    let [a, b, c, d] = r.into().0;
    unsafe { u_blur(x, y, w, h, a, b, c, d, strength, tint) != 0 }
}

/// 그림 (`hud::image_load`·`res::image` 핸들). uv 0..1, argb 로 물들임. 변환·자르기·알파가 먹는다
pub fn image(handle: i32, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], argb: u32) -> bool {
    unsafe { u_image(handle, x, y, w, h, uv[0], uv[1], uv[2], uv[3], argb) != 0 }
}

/// 아홉 조각: 그림 가장자리 `insets` (왼·위·오·아래, 그림 픽셀) 는 `k` 배 크기로 늘이지 않고 가운데만 늘인다
pub fn nine(handle: i32, x: f32, y: f32, w: f32, h: f32, insets: [f32; 4], k: f32, argb: u32) -> bool {
    unsafe { u_image_nine(handle, x, y, w, h, insets[0], insets[1], insets[2], insets[3], k, argb) != 0 }
}

// ---------------------------------------------------------------- 글

/// 글 상자 정렬 비트 ([`Font::draw_box`])
pub mod align {
    pub const LEFT: u32 = 0;
    pub const CENTER: u32 = 1;
    pub const RIGHT: u32 = 2;
    pub const TOP: u32 = 0;
    pub const MIDDLE: u32 = 4;
    pub const BOTTOM: u32 = 8;
    /// 줄을 바꾸지 않고 넘치면 「…」
    pub const ELLIPSIS: u32 = 16;
}

/// 굵기 (CSS 숫자). 가변 글꼴(wght 축)이면 그 값, 아니면 글꼴보다 굵을 때만 가짜 굵게
pub mod weight {
    pub const THIN: i32 = 100;
    pub const LIGHT: i32 = 300;
    pub const REGULAR: i32 = 400;
    pub const MEDIUM: i32 = 500;
    pub const SEMIBOLD: i32 = 600;
    pub const BOLD: i32 = 700;
    pub const BLACK: i32 = 900;
}

/// 글꼴 재기 (GUI 픽셀)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Metrics {
    pub ascent: f32,
    pub descent: f32,
    pub line_gap: f32,
    /// 지금 줄 간격 배율을 곱한 줄 높이
    pub line_height: f32,
}

/// 글 크기 재기 결과
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub w: f32,
    pub h: f32,
    pub lines: u32,
}

/// 모드가 올린 글꼴 (핸들). 모드당 8개, 한 파일 16 MiB, 합 32 MiB
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Font(pub i32);

impl Font {
    /// TTF·OTF 바이트 (예: `include_bytes!`)
    pub fn load(bytes: &[u8]) -> Option<Font> {
        Self::load_index(bytes, 0)
    }

    /// TTC 면 index 번째 글꼴
    pub fn load_index(bytes: &[u8], index: u32) -> Option<Font> {
        let h = unsafe { font_load(bytes.as_ptr() as u32, bytes.len() as u32, index) };
        (h >= 0).then_some(Font(h))
    }

    /// 이 글꼴에 없는 글자를 `other` 에서 찾는다 (사슬 최대 5)
    pub fn fallback(self, other: Font) -> bool {
        unsafe { font_fallback(self.0, other.0) == 0 }
    }

    pub fn metrics(self, size: f32) -> Option<Metrics> {
        let mut b = [0u8; 16];
        let n = unsafe { font_metrics(self.0, size, b.as_mut_ptr() as u32) };
        (n == 16).then(|| {
            let f = |i: usize| f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
            Metrics { ascent: f(0), descent: f(4), line_gap: f(8), line_height: f(12) }
        })
    }

    /// 한 줄 글 (y = 줄 상자 위, 글자는 줄 상자 가운데). `\n` 은 다음 줄. 가장 넓은 줄 폭
    pub fn draw(self, x: f32, y: f32, size: f32, weight: i32, argb: u32, s: &str) -> f32 {
        unsafe { u_text(self.0, x, y, size, weight, argb, s.as_ptr() as u32, s.len() as u32) }
    }

    /// 상자 글: 폭 w 에서 줄바꿈(공백·한자 사이), [`align`] 정렬, 상자로 자름 (h ≤ 0 이면 세로로 안 자름). 쓴 높이
    #[allow(clippy::too_many_arguments)]
    pub fn draw_box(self, x: f32, y: f32, w: f32, h: f32, size: f32, weight: i32, argb: u32, align: u32, s: &str) -> f32 {
        unsafe { u_text_box(self.0, x, y, w, h, size, weight, argb, align, s.as_ptr() as u32, s.len() as u32) }
    }

    /// 재기 (max_w ≤ 0 이면 줄바꿈 없음). 그리기 밖에서도 된다
    pub fn measure(self, size: f32, weight: i32, max_w: f32, s: &str) -> Size {
        let mut b = [0u8; 12];
        let n = unsafe { text_measure(self.0, size, weight, max_w, s.as_ptr() as u32, s.len() as u32, b.as_mut_ptr() as u32) };
        if n != 12 {
            return Size::default();
        }
        let f = |i: usize| [b[i], b[i + 1], b[i + 2], b[i + 3]];
        Size { w: f32::from_le_bytes(f(0)), h: f32::from_le_bytes(f(4)), lines: u32::from_le_bytes(f(8)) }
    }

    pub fn width(self, size: f32, weight: i32, s: &str) -> f32 {
        self.measure(size, weight, 0.0, s).w
    }
}

// ---------------------------------------------------------------- 색

/// a·b 를 t (0..1) 로 섞은 `0xAARRGGBB`
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        ((x + (y - x) * t + 0.5) as u32 & 255) << s
    };
    ch(24) | ch(16) | ch(8) | ch(0)
}

/// 알파만 곱한 색
pub fn fade(argb: u32, a: f32) -> u32 {
    let al = (((argb >> 24) as f32) * a.clamp(0.0, 1.0) + 0.5) as u32;
    (argb & 0x00FF_FFFF) | (al.min(255) << 24)
}

// ---------------------------------------------------------------- 움직임

/// 이징 함수 (t 0..1 → 0..1). `no_std` 라 삼각·지수 함수는 직접 근사한다
pub mod ease {
    use crate::pose::{cos, sin};
    const PI: f32 = core::f32::consts::PI;

    pub fn clamp01(t: f32) -> f32 {
        if t.is_nan() {
            0.0
        } else {
            t.clamp(0.0, 1.0)
        }
    }
    pub fn linear(t: f32) -> f32 {
        clamp01(t)
    }
    pub fn in_quad(t: f32) -> f32 {
        let t = clamp01(t);
        t * t
    }
    pub fn out_quad(t: f32) -> f32 {
        let t = clamp01(t);
        1.0 - (1.0 - t) * (1.0 - t)
    }
    pub fn in_out_quad(t: f32) -> f32 {
        let t = clamp01(t);
        if t < 0.5 {
            2.0 * t * t
        } else {
            1.0 - (-2.0 * t + 2.0) * (-2.0 * t + 2.0) / 2.0
        }
    }
    pub fn in_cubic(t: f32) -> f32 {
        let t = clamp01(t);
        t * t * t
    }
    pub fn out_cubic(t: f32) -> f32 {
        let u = 1.0 - clamp01(t);
        1.0 - u * u * u
    }
    pub fn in_out_cubic(t: f32) -> f32 {
        let t = clamp01(t);
        if t < 0.5 {
            4.0 * t * t * t
        } else {
            let u = -2.0 * t + 2.0;
            1.0 - u * u * u / 2.0
        }
    }
    pub fn out_quart(t: f32) -> f32 {
        let u = 1.0 - clamp01(t);
        1.0 - u * u * u * u
    }
    pub fn in_out_sine(t: f32) -> f32 {
        -(cos(PI * clamp01(t)) - 1.0) / 2.0
    }
    /// 살짝 넘었다 돌아온다
    pub fn out_back(t: f32) -> f32 {
        let (c1, c3) = (1.70158f32, 2.70158f32);
        let u = clamp01(t) - 1.0;
        1.0 + c3 * u * u * u + c1 * u * u
    }
    /// 통통 튄다 (끝에서 1)
    pub fn out_elastic(t: f32) -> f32 {
        let t = clamp01(t);
        if t == 0.0 || t == 1.0 {
            return t;
        }
        exp2(-10.0 * t) * sin((t * 10.0 - 0.75) * (2.0 * PI / 3.0)) + 1.0
    }
    pub fn smoothstep(t: f32) -> f32 {
        let t = clamp01(t);
        t * t * (3.0 - 2.0 * t)
    }

    /// 2^x (x ≤ 0 근처에서 쓰는 근사, 상대 오차 1e-4 안쪽)
    pub fn exp2(x: f32) -> f32 {
        if x.is_nan() {
            return 0.0;
        }
        let x = x.clamp(-126.0, 126.0);
        let i = if x < 0.0 && x != (x as i32) as f32 { x as i32 - 1 } else { x as i32 };
        let f = x - i as f32;
        // 2^f, f ∈ [0,1): 5차 다항식
        let p = 1.0 + f * (0.693_147_2 + f * (0.240_226_5 + f * (0.055_504_1 + f * (0.009_618_1 + f * 0.001_333_6))));
        f32::from_bits(((i + 127) as u32) << 23) * p
    }

    /// e^x
    pub fn exp(x: f32) -> f32 {
        exp2(x * core::f32::consts::LOG2_E)
    }

    /// 프레임 속도와 무관하게 target 으로 다가간다 (rate = 1초에 남은 거리가 e^-rate 로 줄어드는 속도, 예 12)
    pub fn approach(cur: f32, target: f32, rate: f32, dt: f32) -> f32 {
        let k = 1.0 - exp(-rate.max(0.0) * dt.max(0.0));
        let v = cur + (target - cur) * k;
        let d = target - v;
        if d < 1e-4 && d > -1e-4 {
            target
        } else {
            v
        }
    }
}

/// 0..1 을 오가는 애니메이션 값 (토글·호버 등). [`Anim::step`] 을 매 프레임 dt 로 부른다
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anim {
    /// 지금 진행 (0..1, 선형)
    pub t: f32,
    /// 0 → 1 에 걸리는 초
    pub secs: f32,
}

impl Anim {
    pub const fn new(secs: f32) -> Anim {
        Anim { t: 0.0, secs }
    }
    /// on 이면 1 쪽, 아니면 0 쪽으로 dt 만큼
    pub fn step(&mut self, on: bool, dt: f32) -> f32 {
        let d = if self.secs > 0.0 { dt / self.secs } else { 1.0 };
        self.t = if on { (self.t + d).min(1.0) } else { (self.t - d).max(0.0) };
        self.t
    }
    /// 이징을 먹인 값
    pub fn eased(&self, f: fn(f32) -> f32) -> f32 {
        f(self.t)
    }
}

#[cfg(test)]
mod tests {
    use super::ease::*;
    use super::*;

    #[test]
    fn 이징_끝점() {
        let fs: [fn(f32) -> f32; 12] = [linear, in_quad, out_quad, in_out_quad, in_cubic, out_cubic, in_out_cubic, out_quart, in_out_sine, out_back, out_elastic, smoothstep];
        for f in fs {
            assert!(f(0.0).abs() < 1e-3, "{}", f(0.0));
            assert!((f(1.0) - 1.0).abs() < 1e-3, "{}", f(1.0));
        }
        assert!(out_back(0.7) > 1.0, "넘침");
        assert!((in_out_cubic(0.5) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn 지수_근사() {
        for x in [-10.0f32, -3.3, -1.0, -0.25, 0.0, 0.5, 1.0, 3.7] {
            let want = 2f64.powf(x as f64) as f32;
            assert!((exp2(x) - want).abs() / want < 2e-4, "{x}: {} {want}", exp2(x));
        }
        assert!((exp(1.0) - core::f32::consts::E).abs() < 1e-3);
        // 다가가기: 30fps 30프레임과 60fps 60프레임이 거의 같다
        let (mut a, mut b) = (0.0f32, 0.0f32);
        for _ in 0..30 {
            a = approach(a, 1.0, 6.0, 1.0 / 30.0);
        }
        for _ in 0..60 {
            b = approach(b, 1.0, 6.0, 1.0 / 60.0);
        }
        assert!((a - b).abs() < 1e-3, "{a} {b}");
    }

    #[test]
    fn 색_섞기_와_애님() {
        assert_eq!(mix(0xFF000000, 0xFFFFFFFF, 0.5), 0xFF808080);
        assert_eq!(fade(0xFF123456, 0.5), 0x80123456);
        let mut a = Anim::new(0.2);
        a.step(true, 0.1);
        assert!((a.t - 0.5).abs() < 1e-6);
        a.step(true, 1.0);
        assert_eq!(a.t, 1.0);
        a.step(false, 0.05);
        assert!((a.t - 0.75).abs() < 1e-6);
    }
}
