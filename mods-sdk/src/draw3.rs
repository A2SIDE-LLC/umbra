//! (v7) 3D 메시 그리기·모델팩 — import 모듈 `mc_draw3` (그룹 `render`). docs/lanes/mods-v7-render.md.
//!
//! - 메시·텍스처는 한 번 만들어 두고(핸들), 매 프레임은 `draw`/`draw_ent`(mc_world 안에서만)로 그리기 명령만.
//! - 안 움직이는 것은 [`Set::new`] 고정 묶음 — 엔진이 매 프레임 그린다(모드가 안 불러도 됨).
//! - 모델팩: 사용자가 `<모드 폴더>/packs/<모드 id>/` 에 넣은 zip/jar 를 읽기 전용으로. obj/mqo/mqoz 는 엔진이 읽어 메시로.
//! - 전부 시각 전용 (깊이 검사 늘 켬). `mc_abi >= 4` 모드만 링크된다.
//!
//! 좌표: 블록 단위, +Y 위. 행렬은 열 우선 4×4 (`m[12..15]` = 이동).
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_draw3"))]
extern "C" {
    fn mesh_new(vp: u32, vn: i32, ip: u32, inn: i32) -> i32;
    fn mesh_free(h: i32) -> i32;
    fn mesh_info(h: i32, out: u32) -> i32;
    fn tex_new(p: u32, n: i32, flags: i32) -> i32;
    fn tex_pack(pack: i32, p: u32, n: i32, flags: i32) -> i32;
    fn tex_free(h: i32) -> i32;
    fn draw(mesh: i32, tex: i32, x: f64, y: f64, z: f64, mat: u32, argb: u32, flags: i32) -> i32;
    fn draw_ent(eid: i32, mesh: i32, tex: i32, mat: u32, argb: u32, flags: i32) -> i32;
    #[link_name = "ent_name"]
    fn ent_name_raw(eid: i32, out: u32, cap: i32) -> i32;
    fn set_new(mesh: i32, tex: i32, x: f64, y: f64, z: f64, inst: u32, n: i32, flags: i32) -> i32;
    fn set_free(h: i32) -> i32;
    fn set_visible(h: i32, on: i32) -> i32;
    fn pack_list(out: u32, cap: i32) -> i32;
    fn pack_open(p: u32, n: i32) -> i32;
    fn pack_close(h: i32) -> i32;
    fn pack_find(h: i32, p: u32, n: i32, out: u32, cap: i32) -> i32;
    fn pack_read(h: i32, p: u32, n: i32, out: u32, cap: i32) -> i32;
    fn pack_thumb(h: i32, p: u32, n: i32, fx: i32, fy: i32, den: i32, dw: i32, dh: i32, out: u32, cap: i32) -> i32;
    fn model_load(h: i32, p: u32, n: i32, flags: i32) -> i32;
    fn model_parts(h: i32, out: u32, cap: i32) -> i32;
    fn model_materials(h: i32, out: u32, cap: i32) -> i32;
    fn model_mesh(h: i32, p: u32, n: i32, mat: i32) -> i32;
    fn model_free(h: i32) -> i32;
    fn model_load_async(h: i32, p: u32, n: i32, flags: i32) -> i32;
    #[link_name = "model_poll"]
    fn model_poll_ext(t: i32) -> i32;
    fn tex_load_async(h: i32, p: u32, n: i32, flags: i32) -> i32;
    #[link_name = "tex_poll"]
    fn tex_poll_ext(t: i32) -> i32;
    fn script_run(pack: i32, p: u32, n: i32, ap: u32, an: i32, out: u32, cap: i32) -> i32;
}

/// 4×4 행렬 (열 우선)
pub type Mat4 = [f32; 16];
pub const IDENTITY: Mat4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// 그리기 flags (docs §3.5)
pub mod flag {
    /// 알파 자르기 a > 0.1 (정품 기본)
    pub const ALPHA_CUT: i32 = 0;
    /// 불투명 픽셀만 (a == 1, RTM 차량 1패스)
    pub const ALPHA_OPAQUE: i32 = 1;
    /// 섞기, a < 1 픽셀만 (RTM AlphaBlend 패스)
    pub const ALPHA_BLEND_ONLY: i32 = 2;
    /// 섞기 전부
    pub const ALPHA_BLEND: i32 = 3;
    pub const CULL: i32 = 1 << 2;
    pub const NORMAL_MODEL: i32 = 1 << 3;
    pub const ENT_YAW: i32 = 1 << 4;
    pub const ENT_PITCH: i32 = 1 << 5;
    pub const FULLBRIGHT: i32 = 1 << 6;
    pub const NO_SHADE: i32 = 1 << 7;
    /// draw_ent: 엔티티 yaw·pitch 를 뒤집어 쓴다 (모드가 정품 엔티티에 −각을 보내는 경우, 예: RTM 열차)
    pub const ENT_NEG: i32 = 1 << 8;
}

/// 정점: 위치·UV·법선
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub normal: [f32; 3],
}

/// 메시 핸들
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mesh(pub i32);
/// 텍스처 핸들 (`Tex::NONE` = 흰색)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tex(pub i32);
/// 고정 묶음 핸들
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Set(pub i32);
/// 열린 모델팩
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pack(pub i32);
/// 읽은 모델 (obj/mqo)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Model(pub i32);

fn h(v: i32) -> Option<i32> {
    (v >= 1).then_some(v)
}
fn mat_ptr(m: Option<&Mat4>) -> u32 {
    m.map(|m| m.as_ptr() as u32).unwrap_or(0)
}

/// 크기를 모르는 읽기: 넉넉히 잡아 보고 모자라면(-필요) 다시
fn read_grow(mut f: impl FnMut(u32, i32) -> i32) -> Option<Vec<u8>> {
    let mut cap = 4096usize;
    loop {
        let mut buf = vec![0u8; cap];
        let r = f(buf.as_mut_ptr() as u32, cap as i32);
        if r >= 0 {
            buf.truncate(r as usize);
            return Some(buf);
        }
        let need = r.unsigned_abs() as usize;
        if r == -1 || need <= cap {
            return None;
        }
        cap = need;
    }
}
fn text(b: Vec<u8>) -> String {
    String::from_utf8(b).unwrap_or_default()
}

impl Mesh {
    /// 삼각형 목록. `idx` 가 비면 정점 순서대로
    pub fn new(verts: &[Vertex], idx: &[u32]) -> Option<Mesh> {
        h(unsafe { mesh_new(verts.as_ptr() as u32, verts.len() as i32, idx.as_ptr() as u32, idx.len() as i32) }).map(Mesh)
    }
    pub fn free(self) {
        unsafe { mesh_free(self.0) };
    }
    /// (경계 min·max, 정점 수, 삼각형 수)
    pub fn info(self) -> Option<([f32; 6], u32, u32)> {
        let mut b = [0u8; 32];
        if unsafe { mesh_info(self.0, b.as_mut_ptr() as u32) } < 0 {
            return None;
        }
        let f = |i: usize| f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let u = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        Some(([f(0), f(4), f(8), f(12), f(16), f(20)], u(24), u(28)))
    }
    /// 이번 프레임 그리기 (mc_world 안에서만). mat = None 이면 단위 행렬. argb 0 = 흰색
    pub fn draw(self, tex: Tex, pos: [f64; 3], mat: Option<&Mat4>, argb: u32, flags: i32) -> bool {
        unsafe { draw(self.0, tex.0, pos[0], pos[1], pos[2], mat_ptr(mat), argb, flags) == 0 }
    }
    /// 엔티티의 보간된 그리기 위치에 (flag::ENT_YAW·ENT_PITCH 로 엔티티 회전을 먼저)
    pub fn draw_ent(self, eid: i32, tex: Tex, mat: Option<&Mat4>, argb: u32, flags: i32) -> bool {
        unsafe { draw_ent(eid, self.0, tex.0, mat_ptr(mat), argb, flags) == 0 }
    }
}

impl Tex {
    pub const NONE: Tex = Tex(0);
    /// PNG (한 변 4096 까지). smooth = 선형+밉맵
    pub fn png(bytes: &[u8], smooth: bool) -> Option<Tex> {
        h(unsafe { tex_new(bytes.as_ptr() as u32, bytes.len() as i32, smooth as i32) }).map(Tex)
    }
    pub fn free(self) {
        unsafe { tex_free(self.0) };
    }
}

impl Set {
    /// 고정 묶음: 원점 + 인스턴스 행렬들 (엔진이 매 프레임 그린다, 밝기도 엔진이 읽는다)
    pub fn new(mesh: Mesh, tex: Tex, origin: [f64; 3], inst: &[Mat4], flags: i32) -> Option<Set> {
        h(unsafe { set_new(mesh.0, tex.0, origin[0], origin[1], origin[2], inst.as_ptr() as u32, inst.len() as i32, flags) }).map(Set)
    }
    pub fn free(self) {
        unsafe { set_free(self.0) };
    }
    pub fn visible(self, on: bool) {
        unsafe { set_visible(self.0, on as i32) };
    }
}

/// 내 모드 엔티티면 등록 이름 (`모드id:이름`), 아니면 None
pub fn ent_name(eid: i32) -> Option<String> {
    let mut b = [0u8; 128];
    let n = unsafe { ent_name_raw(eid, b.as_mut_ptr() as u32, b.len() as i32) };
    (n >= 0).then(|| String::from_utf8_lossy(&b[..n as usize]).into_owned())
}

/// 모드 팩 폴더의 zip/jar 이름들
pub fn packs() -> Vec<String> {
    let t = read_grow(|p, c| unsafe { pack_list(p, c) }).map(text).unwrap_or_default();
    t.split('\n').filter(|s| !s.is_empty()).map(String::from).collect()
}

impl Pack {
    pub fn open(name: &str) -> Option<Pack> {
        h(unsafe { pack_open(name.as_ptr() as u32, name.len() as i32) }).map(Pack)
    }
    pub fn close(self) {
        unsafe { pack_close(self.0) };
    }
    /// prefix 로 시작하는 항목 이름
    pub fn find(self, prefix: &str) -> Vec<String> {
        let t = read_grow(|p, c| unsafe { pack_find(self.0, prefix.as_ptr() as u32, prefix.len() as i32, p, c) }).map(text).unwrap_or_default();
        t.split('\n').filter(|s| !s.is_empty()).map(String::from).collect()
    }
    /// 항목 바이트 (64 MiB 까지)
    pub fn read(self, path: &str) -> Option<Vec<u8>> {
        read_grow(|p, c| unsafe { pack_read(self.0, path.as_ptr() as u32, path.len() as i32, p, c) })
    }
    /// ---- rtmcompat ---- 팩 안 PNG 의 왼쪽 위 (가로 fx/den · 세로 fy/den) 를 dw×dh RGBA 로 줄여서 (호스트가 위 줄만 푼다).
    /// 큰 그림을 wasm 안에서 풀지 않는다 — 모드 CPU 를 안 쓴다
    pub fn thumb(self, path: &str, fx: u32, fy: u32, den: u32, dw: u32, dh: u32) -> Option<Vec<u8>> {
        let cap = (dw * dh * 4) as usize;
        let mut buf = vec![0u8; cap];
        let r = unsafe { pack_thumb(self.0, path.as_ptr() as u32, path.len() as i32, fx as i32, fy as i32, den as i32, dw as i32, dh as i32, buf.as_mut_ptr() as u32, cap as i32) };
        (r as usize == cap && r > 0).then_some(buf)
    }
    /// 팩 안 PNG 를 바로 텍스처로
    pub fn tex(self, path: &str, smooth: bool) -> Option<Tex> {
        h(unsafe { tex_pack(self.0, path.as_ptr() as u32, path.len() as i32, smooth as i32) }).map(Tex)
    }
    /// ---- rtmcompat ---- [`Pack::model`] 을 엔진 뒤 스레드에서 (큰 팩 모델 8~32 MB). 표를 [`model_poll`] 로 틱마다 본다
    pub fn model_async(self, path: &str, low: bool, smooth: bool) -> Option<i32> {
        h(unsafe { model_load_async(self.0, path.as_ptr() as u32, path.len() as i32, low as i32 | (smooth as i32) << 1) })
    }
    /// ---- rtmcompat ---- [`Pack::tex`] 를 엔진 뒤 스레드에서 풀기 (큰 PNG). 표를 [`tex_poll`] 로 틱마다 본다
    pub fn tex_async(self, path: &str, smooth: bool) -> Option<i32> {
        h(unsafe { tex_load_async(self.0, path.as_ptr() as u32, path.len() as i32, smooth as i32) })
    }
    /// ---- rtmcompat ---- 팩 렌더 스크립트(`scripts/….js`, 도메인 없으면 minecraft) 를 엔진이 돌린 결과 JSON
    /// (`{cls, parts:[[그룹…]…], draws:[[부품, 재질, 패스, 밝기, 행렬16]…], err, warn}`). args = `{name, cfg, combos:[[재질,패스]…], state:{…}}`
    pub fn script(self, path: &str, args: &str) -> Option<String> {
        read_grow(|p, c| unsafe { script_run(self.0, path.as_ptr() as u32, path.len() as i32, args.as_ptr() as u32, args.len() as i32, p, c) }).map(text)
    }
    /// obj/mqo/mqoz → 모델. low = VecAccuracy.LOW, smooth = 매끈한 법선
    pub fn model(self, path: &str, low: bool, smooth: bool) -> Option<Model> {
        h(unsafe { model_load(self.0, path.as_ptr() as u32, path.len() as i32, low as i32 | (smooth as i32) << 1) }).map(Model)
    }
}

impl Model {
    /// (그룹 이름, 면 수) 파일 순서
    pub fn parts(self) -> Vec<(String, u32)> {
        let t = read_grow(|p, c| unsafe { model_parts(self.0, p, c) }).map(text).unwrap_or_default();
        t.split('\n')
            .filter(|s| !s.is_empty())
            .map(|l| match l.split_once('\t') {
                Some((n, c)) => (String::from(n), c.parse().unwrap_or(0)),
                None => (String::from(l), 0),
            })
            .collect()
    }
    /// 재질 이름 (번호 = 자리)
    pub fn materials(self) -> Vec<String> {
        let t = read_grow(|p, c| unsafe { model_materials(self.0, p, c) }).map(text).unwrap_or_default();
        if t.is_empty() {
            return Vec::new();
        }
        t.split('\n').map(String::from).collect()
    }
    /// 그룹 이름들(정확히 같은 이름, 비면 전부)·재질(None = 전부) 의 메시
    pub fn mesh(self, names: &[&str], mat: Option<u8>) -> Option<Mesh> {
        let joined = names.join(",");
        h(unsafe { model_mesh(self.0, joined.as_ptr() as u32, joined.len() as i32, mat.map(|m| m as i32).unwrap_or(-1)) }).map(Mesh)
    }
    pub fn free(self) {
        unsafe { model_free(self.0) };
    }
}

/// ---- rtmcompat ---- 뒤에서 읽는 모델: Ok(Some) 다 됨 · Ok(None) 아직 · Err 실패 (표는 다 되거나 실패하면 없어진다)
pub fn model_poll(ticket: i32) -> Result<Option<Model>, ()> {
    match unsafe { model_poll_raw(ticket) } {
        0 => Ok(None),
        v if v >= 1 => Ok(Some(Model(v))),
        _ => Err(()),
    }
}
unsafe fn model_poll_raw(t: i32) -> i32 {
    unsafe { model_poll_ext(t) }
}

/// ---- rtmcompat ---- [`Pack::tex_async`] 표: Ok(None) 아직 · Ok(Some) 그림 · Err 실패 (표는 끝남)
pub fn tex_poll(ticket: i32) -> Result<Option<Tex>, ()> {
    match unsafe { tex_poll_ext(ticket) } {
        0 => Ok(None),
        v if v >= 1 => Ok(Some(Tex(v))),
        _ => Err(()),
    }
}

/// 열 우선 행렬 곱 a·b
pub fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut o = [0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[k * 4 + r] * b[c * 4 + k];
            }
            o[c * 4 + r] = s;
        }
    }
    o
}

/// 이동 행렬
pub fn translate(x: f32, y: f32, z: f32) -> Mat4 {
    let mut m = IDENTITY;
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}
