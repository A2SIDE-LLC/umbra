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
    #[link_name = "ent_hand"]
    fn ent_hand_raw(eid: i32, kind: i32, out: u32) -> i32;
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
    #[link_name = "arm"]
    fn arm_raw(side: i32, x: f64, y: f64, z: f64, mat: u32, rot: u32, argb: u32, flags: i32) -> i32;
    #[link_name = "skin_info"]
    fn skin_info_raw() -> i32;
    #[link_name = "block"]
    fn block_raw(id: i32, meta: i32, x: f64, y: f64, z: f64, mat: u32, bright: f32, flags: i32) -> i32;
    #[link_name = "block_ent"]
    fn block_ent_raw(eid: i32, id: i32, meta: i32, mat: u32, bright: f32, flags: i32) -> i32;
    #[link_name = "item"]
    fn item_raw(id: i32, meta: i32, x: f64, y: f64, z: f64, mat: u32, flags: i32) -> i32;
    #[link_name = "gui"]
    fn gui_raw(mesh: i32, tex: i32, x: f32, y: f32, w: f32, h: f32, mat: u32, argb: u32, flags: i32) -> i32;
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
    /// draw_ent: 3인칭 오른손(1.8)에 붙임.
    /// (sbwengine) 그 엔티티의 **3인칭 오른손**에 붙인다 — 1.8 LayerHeldItem 이 renderItem(THIRD_PERSON) 을 부르는 자리
    /// (postRenderArm · T(-1/16, 7/16, 1/16) · 웅크림 T(0, 0.203125, 0), 엔진 생동감 자세 반영). `mat` 은 그 손 틀 안의 변환.
    /// 엔진이 그 엔티티를 이번 프레임 3인칭으로 그렸고 손에 든 것이 [`crate::item::hand`] 로 「모드가 그림」 표시한 아이템일 때만 그려진다
    /// (1인칭인 나·안 보이는 엔티티·다른 것을 든 경우는 엔진이 버린다). ENT_YAW·ENT_PITCH 는 무시. 옛 엔진은 이 깃발을 -1 로 거부
    pub const HAND: i32 = 1 << 9;
    /// HAND 의 1.12 ItemInHandLayer 자리.
    /// (sbwengine) HAND 와 같되 1.12 ItemInHandLayer 자리: 웅크림 T(0,0.2,0) → postRenderArm → Rx(-90)·Ry(180)·T(1/16, 0.125, -0.625)
    /// (renderItemSide 직전). 1.12+ 원본 모드의 `thirdperson_righthand` 표시 변환을 그대로 곱하면 된다. 플레이어 아닌 엔티티는 HAND 자리
    pub const HAND12: i32 = 1 << 10;
    /// 1인칭 뷰모델(총 몸체·팔 등 화면에 붙은 3D). [`crate::cam::Lens::world_only`] 렌즈가 있는 프레임에는 렌즈가 화면을 읽은 **뒤에** 그려서
    /// 렌즈 안 확대 화면에 총 부품이 안 들어간다 (원본 GeoGunRenderer 순서). 렌즈가 없으면 평소와 같다.
    /// (engcli) F1(GUI 숨김)이면 엔진이 이 깃발 그리기와 [`super::arm`] 을 빼고 그린다 (정품 renderHand 의 `!hideGUI`, 덮개 조절 「F1 에도 손」이면 그대로).
    /// 이 깃발 없이 그리는 1인칭 그림은 모드가 [`crate::client`]`().hide_gui()` 를 보고 끈다.
    pub const VIEW: i32 = 1 << 11;
    /// 렌즈 실루엣(접안 메시): 색은 안 그리고 렌즈 마스크에만 찍는다. [`crate::cam::Lens::mask`] 렌즈는 이 실루엣 안에서만 그려진다 (원본 렌즈 메시 스텐실).
    /// 깊이 검사 없음, 텍스처 알파 0.1 이하는 버림. 예: `ocular.draw(tex, f.eye, Some(&m), 0xFFFF_FFFF, draw3::flag::LENS_MASK)`
    pub const LENS_MASK: i32 = 1 << 12;
    /// (sbwengine 7) 렌즈 위: 렌즈 확대 화면을 합성한 **다음**에 그린다 (확대·왜곡·색수차 안 걸림). 렌즈가 실제로 그린 창
    /// (읽는 원 ∩ `dst_*` ∩ `mask` 실루엣) 안에서만 보이고, 깊이 검사는 없다 (그리는 순서대로 위에 쌓임). 그 프레임에 렌즈가 없으면 안 그려진다.
    /// 원본 조준경 눈금(division) 자리 — 예: `reticle.draw(tex, f.eye, Some(&m), 0xFFFF_FFFF, draw3::flag::OVER_LENS | draw3::flag::ALPHA_BLEND)`
    pub const OVER_LENS: i32 = 1 << 13;
    /// (sbwengine 11) 열원: 열화상(`render::pass::THERMAL`)이 켜진 프레임에 이 메시도 열원(흰색)으로 찍는다 — 알파 자르기, 세계 깊이 가림.
    /// 원본은 산 것이 아닌 엔티티를 통째로 뜨겁게 했지만, 모드 탈것은 엔진·배기 부품에만 붙여 「엔진만」 밝게 할 수 있다. `arm` 에도 쓸 수 있다 (뜨거운 내 팔)
    pub const HEAT: i32 = 1 << 14;
    /// (eng3) 더하기 섞기 — 색을 화면에 더한다 (정품 대전된 크리퍼 막·1.20 `RenderType.energySwirl` = blendFunc(ONE, ONE)).
    /// 알파 방식 칸은 자르기(a ≤ 0.1 버림 등)에만 쓰이고 섞기는 이것이 정한다. 깊이는 씀, 불투명 다음에 그린다.
    /// 메시 그리기(`draw`·`draw_ent`·묶음 set) 만 — 팔·블록·아이템·gui 는 거부. 옛 엔진도 이 깃발을 거부한다(false)
    pub const ADD: i32 = 1 << 15;
    /// (eng4) 빛 더하기 — 색 × 알파를 화면에 더하고 **깊이는 안 쓴다** (검사만). 원본 SBW 총구 불꽃 `MUZZLE_FLASH_TYPE` 의
    /// `blendFuncSeparate(SRC_ALPHA, ONE, ONE, ONE)` + 색만 쓰기 (1.20 `RenderType.lightning` 도 SRC_ALPHA, ONE). 알파로 옅어지는 불꽃·섬광·레이저 빛에.
    /// [`ADD`] 보다 앞서고 알파 방식 칸은 자르기에만. 불투명 다음에 그린다. 메시 그리기(`draw`·`draw_ent`·묶음 set) 만, 옛 엔진은 거부(false)
    pub const ADD_ALPHA: i32 = 1 << 16;
}

/// 지난 프레임 3인칭 오른손 행렬 (kind 0 = HAND·1 = HAND12 자리).
/// (sbwengine) **지난 프레임** 그 엔티티의 3인칭 오른손 행렬 (엔티티 보간 위치 기준, 열 우선 — `draw_ent(.., flag::HAND)` 이 쓰는 것과 같은 틀).
/// mc_world 는 엔티티 그리기보다 먼저라 이번 프레임 것은 아직 없다 — 총구 불꽃 자리처럼 읽기만 할 때. 그리기는 [`flag::HAND`] 를 쓸 것 (같은 프레임에 붙는다).
/// 지난 프레임 3인칭으로 그렸고 「모드가 그림」 아이템을 든 엔티티만 `Some`. mc_world 안에서만
pub fn ent_hand(eid: i32, kind: i32) -> Option<Mat4> {
    let mut m: Mat4 = [0.0; 16];
    (unsafe { ent_hand_raw(eid, kind, m.as_mut_ptr() as u32) } == 0).then_some(m)
}

/// (sbwengine 10) [`arm`] 의 팔 고르기
pub mod side {
    /// 정품 renderRightArm (1.20 renderRightHand) — ModelPlayer 오른팔 + 오른 소매
    pub const RIGHT: i32 = 0;
    /// 정품 renderLeftArm (1.20 renderLeftHand)
    pub const LEFT: i32 = 1;
}

/// 이번 프레임 **내 1인칭 팔**을 이 행렬에 그린다 (sbwengine 10, mc_world 안에서만).
///
/// `pos`·`mat` = [`Mesh::draw`] 와 같은 틀 (원점 + 블록 단위 열 우선 행렬, 보통 `f.eye` + 뷰모델 행렬). `mat` 은 정품
/// `renderRightArm`/`renderLeftArm` (1.20 `PlayerRenderer.renderRightHand`/`renderLeftHand`) 을 부르는 자리의 행렬 — 원본 SBW 의
/// `lefthand_pos`·`righthand_pos` 뼈 전역 행렬. 엔진이 그 뒤에 ModelPlayer 팔 부품을 곱한다: `T(회전점/16) · Rz · Ry · Rx`, 상자는 px/16
/// (오른팔 회전점 (−5, 2, 0) · 가는 팔 (−5, 2.5, 0), 왼팔 (5, 2, 0) · (5, 2.5, 0)). 모델 틀은 정품 그대로 (+Y 아래, 팔은 회전점에서 +Y 로 12 px).
///
/// `rot` = 팔 부품 회전 (x, y, z 라디안). `None` = 정품 쉬는 자세 = setRotationAngles(0…) 의 z ±0.1 (1.20 renderHand 도 xRot 0 뒤 같은 값).
/// 원본이 팔 자세(ArmPose: BOW_AND_ARROW 등)로 yRot 을 바꾸는 총이면 그 값을 넘긴다 (xRot 은 1.20 renderHand 처럼 0).
///
/// 그림 = 내 스킨([`Tex::MY_SKIN`]), 모양 = 가는 팔(3 px)·보통(4 px) 자동, 소매(겉옷 층) = 내 스킨 설정대로. 알파 자르기 0.1 (정품 renderPlayerArm),
/// 양면 (disableCull). `flags` 는 [`flag::VIEW`]·[`flag::LENS_MASK`]·[`flag::OVER_LENS`]·[`flag::FULLBRIGHT`]·[`flag::NO_SHADE`]·알파 방식만 (그 밖 = false).
/// `argb` 0 = 흰색 (곱하는 색 — 반투명은 `flag::ALPHA_BLEND` 와 같이). 한 모드 한 프레임 8 번까지.
/// 엔진의 3D 스킨(arm.json)·내장 3D 스킨 층 1인칭 소매는 이 길에 안 들어간다 (평평한 정품 소매). 옛 엔진 = 모드 로드 실패(없는 import)
pub fn arm(side: i32, pos: [f64; 3], mat: &Mat4, rot: Option<[f32; 3]>, argb: u32, flags: i32) -> bool {
    let rp = rot.as_ref().map(|r| r.as_ptr() as u32).unwrap_or(0);
    unsafe { arm_raw(side, pos[0], pos[1], pos[2], mat.as_ptr() as u32, rp, argb, flags) == 0 }
}

/// [`skin_info`] 결과
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkinInfo {
    /// 가는 팔 (알렉스, 3 px)
    pub slim: bool,
    /// 오른 소매(겉옷 층) 보임 (스킨 설정)
    pub right_sleeve: bool,
    pub left_sleeve: bool,
    /// 64×64 가 아닌 그림 (HD)
    pub hd: bool,
}

/// 내 스킨 정보 (sbwengine 10, mc_world 안에서만). 아직 없으면 None. 그림 핸들은 [`Tex::MY_SKIN`]
pub fn skin_info() -> Option<SkinInfo> {
    let b = unsafe { skin_info_raw() };
    (b >= 0).then_some(SkinInfo { slim: b & 1 != 0, right_sleeve: b & 2 != 0, left_sleeve: b & 4 != 0, hd: b & 8 != 0 })
}

/// 정품 **블록 모델** 하나를 이 행렬에 그린다 (sbwengine 10, mc_world 안에서만) — 정품 `BlockRendererDispatcher.renderBlockBrightness(상태, 밝기)` 자리.
///
/// `mat` = renderBlockBrightness 를 부르는 자리의 행렬 (원점 기준, 블록 단위). 엔진이 정품처럼 `rotate(90°, Y)` 를 곱하고 모델(0..1 상자)을 그린다
/// — 정품 RenderTNTPrimed 처럼 가운데에 놓으려면 `mat` 에 `T(−0.5, −0.5, 0.5)` 를 먼저. 색 = 모델 색 × `bright` (색조 면은 색조 × 밝기, bgf.a),
/// `bright` 음수 = 엔진이 정품 `World.getLightBrightness(그리는 자리 칸)` 으로. 빛(lightmap)은 그리는 자리 칸. `flag::FULLBRIGHT` = 빛 15·밝기 1.
/// 모델은 그 id·meta 의 **블록 아이템 모델** (정품 블록 상태 모델과 같은 대부분 블록 — 수박·TNT·돌…; 아이템 모델이 다른 블록은 그 아이템 모양). 블록 1..4095, meta 0..15.
/// 그리는 층은 세계(본 패스) — draw3 의 VIEW·렌즈 층은 없다. 한 모드 한 프레임 1024 개
pub fn block(id: i32, meta: i32, pos: [f64; 3], mat: &Mat4, bright: f32, flags: i32) -> bool {
    unsafe { block_raw(id, meta, pos[0], pos[1], pos[2], mat.as_ptr() as u32, bright, flags) == 0 }
}

/// [`block`] 을 그 엔티티의 보간 자리에 (melon_bomb 탄 = 수박 블록이 날아감 같은 것). `flag::ENT_YAW`·`ENT_PITCH`·`ENT_NEG` 로 엔티티 각을 먼저
/// ([`Mesh::draw_ent`] 와 같음). `bright` 음수 = 정품 `Entity.getBrightness` (posX, posY + 눈높이, posZ 칸) — 정품 RenderTNTPrimed 가 넘기는 값
pub fn block_ent(eid: i32, id: i32, meta: i32, mat: &Mat4, bright: f32, flags: i32) -> bool {
    unsafe { block_ent_raw(eid, id, meta, mat.as_ptr() as u32, bright, flags) == 0 }
}

/// (engcli) 정품 **아이템** 하나를 세계에 그린다 (mc_world 안에서만) — 평면 아이템(음식·도구)은 정품 두께 있는 평면 모델, 블록 아이템은 블록 모양.
/// 정품 `RenderEntityItem` 이 `model.getItemCameraTransforms().applyTransform(GROUND)` 뒤 `RenderItem.renderItem(stack, model)` 을 부르는 자리:
/// 엔진이 GROUND 표시 변환 → S(0.5) → T(−0.5) → 모델을 그린다. `mat` 은 그 앞 행렬 (원점 기준, 블록 단위) — 정품 떨어진 아이템처럼 하려면
/// 둥실 `T(0, sin(age/10+hover)·0.1+0.1 + 0.25·GROUND 배율 y, 0)`·돌기 `Ry`·3D 모델(블록 아이템)은 `S(0.5)` 를 모드가 넣는다 (원본 1.20 renderStatic(GROUND) 는 S(0.5) 없음).
/// 8 배 음식은 `S(8)`. 빛 = 그리는 자리(`pos` + `mat` 옮김) 칸, [`flag::FULLBRIGHT`] = 빛 15. 그 밖의 깃발이면 false.
/// `id` 1..31999 (정품·모드 아이템, 블록 아이템 포함), `meta` = 손상값 0..32767. 모르는 아이템은 정품처럼 안 그려진다 (true 를 돌려도).
/// 그리는 층은 세계(본 패스). [`block`] 과 합쳐 한 모드 한 프레임 1024 개
pub fn item(id: i32, meta: i32, pos: [f64; 3], mat: &Mat4, flags: i32) -> bool {
    unsafe { item_raw(id, meta, pos[0], pos[1], pos[2], mat.as_ptr() as u32, flags) == 0 }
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
    /// (sbwengine 11) **모드 화면(·HUD) 안 3D** — 그리기 이벤트 안에서 지금 자리에 이 메시를 GUI 좌표 행렬 `mat` 로 그린다
    /// (지금까지 그린 단추 그림 위·이 뒤에 그릴 글 아래 — 원본 VehicleSkinScreen 단추 안 탈것 미리보기 순서).
    /// `rect` = (x, y, w, h) GUI 픽셀 칸, 밖은 잘린다. 정점 = `mat · pos` 가 GUI 픽셀 (x 오른쪽, y 아래, z 는 화면 앞쪽이 +, ±1000 안).
    /// 원본 미리보기 행렬 = [`gui_preview_mat`]. 늘 최대 밝기 (원본 빛 15728880), 그릴 때마다 깊이를 비운다.
    /// 깃발 = 알파 방식·`CULL`·`NORMAL_MODEL`·`NO_SHADE` 만 (행렬에 반사가 있으면 앞뒷면이 바뀌니 CULL 은 빼는 편이 안전). 한 번 그리기에 64 개
    pub fn gui(self, tex: Tex, rect: [f32; 4], mat: &Mat4, argb: u32, flags: i32) -> bool {
        unsafe { gui_raw(self.0, tex.0, rect[0], rect[1], rect[2], rect[3], mat.as_ptr() as u32, argb, flags) == 0 }
    }
}

/// (sbwengine 11) 원본 VehicleSkinScreen 단추 미리보기 행렬: `translate(cx, cy, 80) · scale(s, s, -s) · Rx(195°) · Ry(30°)`
/// (cx = 단추 가운데, cy = 단추 아래 − 20, s = 단추 폭 × 0.3 / max(상자 크기, 1)). 모델 원점(바닥 가운데)이 (cx, cy) 에 온다
pub fn gui_preview_mat(cx: f32, cy: f32, s: f32) -> Mat4 {
    let (sx, cx_) = libm_sincos(195f32.to_radians());
    let (sy, cy_) = libm_sincos(30f32.to_radians());
    // T · S · Rx · Ry (열 우선)
    let rx = [1.0, 0.0, 0.0, 0.0, 0.0, cx_, sx, 0.0, 0.0, -sx, cx_, 0.0, 0.0, 0.0, 0.0, 1.0];
    let ry = [cy_, 0.0, -sy, 0.0, 0.0, 1.0, 0.0, 0.0, sy, 0.0, cy_, 0.0, 0.0, 0.0, 0.0, 1.0];
    let ts = [s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, -s, 0.0, cx, cy, 80.0, 1.0];
    mat_mul(&mat_mul(&ts, &rx), &ry)
}

fn libm_sincos(a: f32) -> (f32, f32) {
    (crate::pose::sin(a), crate::pose::cos(a))
}

fn mat_mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut o = [0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    o
}

impl Tex {
    pub const NONE: Tex = Tex(0);
    /// (sbwengine 10) **내 스킨** — 1인칭 팔([`arm`])이 쓰는 것과 같은 그림 (모드 skin_override → cosmo HD → 받은 스킨/기본 스킨).
    /// UV 는 0..1 (64×64 배치 그대로 — HD 그림도 같은 배치면 그대로 맞는다). 가는 팔·소매 여부는 [`skin_info`].
    /// 엔진이 프레임 끝에 올리므로 모드가 켜진 첫 프레임에는 그리기가 false. 옛 엔진에서는 늘 false (없는 핸들)
    pub const MY_SKIN: Tex = Tex(0x7FFF_0001);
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

#[cfg(test)]
mod sbw_gui_tests {
    use super::*;

    fn apply(m: &Mat4, p: [f32; 3]) -> [f32; 3] {
        let mut o = [0f32; 3];
        for (r, v) in o.iter_mut().enumerate() {
            *v = m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r];
        }
        o
    }

    /// 원본 단추 미리보기: 모델 원점 → (cx, cy, 80), 모델 위(+Y) → 화면 위(작은 y, Rx 195° 로 뒤집힘), 화면 앞(+z) 으로 조금
    #[test]
    fn sbw_단추_미리보기_행렬() {
        let m = gui_preview_mat(100.0, 50.0, 10.0);
        let o = apply(&m, [0.0, 0.0, 0.0]);
        assert_eq!(o, [100.0, 50.0, 80.0]);
        let up = apply(&m, [0.0, 1.0, 0.0]);
        assert!((up[1] - (50.0 - 10.0 * 0.9659258)).abs() < 1e-3, "{up:?}");
        assert!((up[2] - (80.0 + 10.0 * 0.25881904)).abs() < 1e-3, "{up:?}");
    }
}
