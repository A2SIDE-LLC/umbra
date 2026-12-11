//! (v3) 그리기 카메라·반복 소리 — docs/lanes/mods-v3-abi.md §2 `camera_set`·`sound_loop`.
//! 카메라는 **렌더 행렬만** 바꾼다 — 조준·서버로 가는 시선(C05/C06)은 정품 그대로.
use crate::sys;

/// 카메라 모드.
pub mod mode {
    /// 정품 3인칭 기준 보정.
    pub const VANILLA: i32 = 0;
    /// 탈것 따라가기. **지금 A3 호스트는 -1 로 거절한다** (게임에 탈것 카메라가 아직 없음, mods-v3-abi.md §8).
    pub const FOLLOW: i32 = 1;
    /// 운전석. **지금 A3 호스트는 -1 로 거절한다** (FOLLOW 와 같음).
    pub const SEAT: i32 = 2;
}

/// 이번 프레임 카메라. **매 프레임 [`crate::Mod::world`] 안에서** 다시 불러야 유지된다 (`sub::WORLD` 구독 필요).
/// A3 호스트는 `mc_world` 직전에 요청을 지우고 그 뒤에 읽는다 — tick·HUD 에서 부르면 안 먹는다.
/// `offset` 은 픽셀(1/16 블록), 시점 기준 x 오른쪽 · y 위 · z 앞. `shake` 0..1 이며 1은 각 방향 최대 1픽셀이다.
/// 지금 받는 모드는 [`mode::VANILLA`] 하나 — 다른 모드면 `false`.
pub fn camera_set(mode: i32, offset: [f32; 3], shake: f32) -> bool {
    unsafe { sys::camera_set(mode, offset[0], offset[1], offset[2], shake) == 0 }
}

/// (eng4) [`camera_set_flags`] 깃발.
pub mod set {
    /// 옮긴 자리를 벽에서 멈춘다: 눈 → 옮긴 자리로 정품 3인칭 벽 광선(`EntityRenderer.orientCamera` 의 광선 8 개 ±0.1·`rayTraceBlocks`)을 쏴서
    /// 맞은 점과 눈 사이 가장 짧은 거리로 당긴다. 원본 SBW `CameraTool.getMaxZoom` 자리 (탈것 3인칭 거리 `custom3pDistance`).
    pub const CLIP: i32 = 1;
}

/// (eng4) [`camera_set`] + 깃발 ([`set::CLIP`]). 같은 칸이라 같은 프레임에 둘 다 부르면 나중 것이 이긴다. 모르는 깃발이면 `false`.
/// ```ignore
/// fn world(&mut self, _pt: f32) {
///     if riding && mc189_mod_sdk::client().third_person() {
///         // 정품 3인칭(4 칸 뒤, 벽 자르기 끝난 자리)에서 custom3pDistance 칸 더 뒤 — 벽이면 벽 앞에 선다
///         cam::camera_set_flags(cam::mode::VANILLA, [0.0, 0.0, -16.0 * self.dist], 0.0, cam::set::CLIP);
///     }
/// }
/// ```
pub fn camera_set_flags(mode: i32, offset: [f32; 3], shake: f32, flags: i32) -> bool {
    unsafe { sys::camera_set2(mode, offset[0], offset[1], offset[2], shake, flags) == 0 }
}

/// (eng4) 지난번 부른 뒤로 쌓인 게임 안 마우스 휠 (줄 수, 위로 굴림 = 양수, 읽으면 0). 화면·채팅이 열려 있지 않을 때
/// 핫바로 가던 휠만 센다 (1인칭·3인칭 상관없음). 원본 SBW `ClickEventHandler.onMouseScrolling` 의 `scrollDelta`.
pub fn wheel_take() -> f32 {
    unsafe { sys::wheel_take() }
}

/// (eng4) 이번 프레임 게임 안 휠을 핫바(·관전·줌)로 안 보낸다 — 모드만 [`wheel_take`] 로 읽는다 (원본 `event.isCanceled = true`).
/// **매 프레임 [`crate::Mod::world`] 안에서** 다시 불러야 유지. 입력에 닿아 모드 심사가 사람 심사로 올린다.
/// ```ignore
/// fn world(&mut self, _pt: f32) {
///     if riding && free_camera_key_down { cam::wheel_grab(); }   // 원본: 탈것 + 자유 시점 키
/// }
/// fn tick(&mut self) {
///     let w = cam::wheel_take();
///     if riding && free_camera_key_down { self.dist = (self.dist - w as f64).clamp(-3.0, 20.0); }
/// }
/// ```
pub fn wheel_grab() {
    unsafe {
        sys::wheel_grab();
    }
}

/// 그리기 카메라 기울기 (flags 1 = 손 제외).
/// (sbwengine) `flags` bit0 = 1인칭 손은 안 기울인다 (0 = 정품 맞은 기울기 hurtCameraEffect 처럼 손도 같이). 이번 프레임 그리기 카메라를 시선 축으로 `rad` 라디안 기울인다 (모드들 합, ±π 로 자름). 양수 = 화면 속 세상이 반시계로 돈다
/// (머리를 오른쪽 어깨로 기울인 꼴). **뷰 행렬에만** — 정품 `EntityRenderer.hurtCameraEffect` 자리(맞은 기울기·걸음 흔들림 앞)라
/// 조준·시선·서버로 가는 회전·물리는 그대로. [`camera_set`] 처럼 **매 프레임 [`crate::Mod::world`] 안에서** 다시 불러야 유지 (부른 다음 프레임 그리기에 쓰인다).
/// 같은 프레임에 여러 번 부르면 더한다. 값이 유한하지 않거나 모르는 깃발이면 false
pub fn camera_roll(rad: f32, flags: i32) -> bool {
    unsafe { sys::camera_roll(rad, flags) == 0 }
}

/// (engcli) 이번 프레임 **그리기 카메라 각에만** 더한다 (도, 정품 엔티티 각: `dyaw` 양수 = 오른쪽(시계) · `dpitch` 양수 = 아래 ·
/// `droll` 양수 = [`camera_roll`] 과 같은 쪽). 정품 Forge `EntityViewRenderEvent.CameraSetup` 이 orientCamera 의 각을 바꾸는 자리 —
/// 원본 SBW `ClientEventHandler` 화면 흔들림(ComputeCameraAngles 의 yaw·pitch·roll 만 바꿈). 걸음 흔들림·맞은 기울기·1인칭 −0.1·[`no_bob`] 은 그대로,
/// 조준·서버로 가는 시선·이름표 방향·물리도 그대로 ([`camera_abs`] 와 달리 카메라 자리는 정품 그대로). [`camera_abs`] 를 쓰는 프레임이면 그 각 위에 더한다.
/// **매 프레임 [`crate::Mod::world`] 안에서** 다시 불러야 유지 (같은 프레임 그리기에 쓰인다). 여러 번·여러 모드 = 합, 각 ±180 으로 자름.
/// 리플레이 카메라로 보는 중에는 안 더한다. 값이 유한하지 않으면 false
/// ```ignore
/// fn world(&mut self, _pt: f32) {
///     let (yaw, pitch, roll) = self.shake.angles();   // 원본 shakeAmplitude·shakeTime 식
///     cam::view_add(yaw, pitch, roll);
/// }
/// ```
pub fn view_add(dyaw: f32, dpitch: f32, droll: f32) -> bool {
    unsafe { sys::view_add(dyaw, dpitch, droll) == 0 }
}

/// (sbwengine) 이번 프레임 보기 — [`frame`] 이 돌려준다. 그리기 쪽 값이라 틱 값([`crate::player`])보다 한 틱 앞선다.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// 보간된 눈(카메라) 자리 — 정품 그리기 카메라 (1인칭 −0.1 뒤로 빼기·[`camera_abs`] 는 안 들어감)
    pub eye: [f64; 3],
    /// 보간된 발 자리 (prev_pos → pos 를 partial 로) — 걷는 중 총·몸 그리기를 카메라에 붙일 때
    pub feet: [f64; 3],
    /// 시선 (도, 정품 엔티티 각도: yaw 0 = 남쪽 +Z, pitch 양수 = 아래). 시선 다듬기까지 들어간 그리기 값
    pub yaw: f32,
    pub pitch: f32,
    /// 설정의 시야각 (도, 정품 options `fov` 30..110 — options.txt 의 정규화 값이 아님)
    pub fov_options: f32,
    /// 이번 프레임 세계 투영 세로 FOV (도) — 질주·활·물속·죽음·`ctl::set_zoom`·줌 키가 다 들어간 값
    pub fov_world: f32,
    /// 이번 프레임 1인칭 손 투영 FOV (도) — 정품 renderHand 는 70 고정(물속·죽음만 바뀜). 모드 1인칭 총을 정품 손과 같은 투영으로 그릴 때
    pub fov_hand: f32,
    /// 틱 사이 보간 값 (0..1)
    pub partial: f32,
    /// 게임이 한 번이라도 채웠나 (월드 밖·첫 프레임 전이면 false — 나머지는 0)
    pub valid: bool,
}

/// (sbwengine) 이번 프레임 보기 (`mc.frame_view`, 80 바이트 FrameV1). **[`crate::Mod::world`] 안에서** 부르면 이번 프레임 값,
/// 다른 때는 마지막 프레임 값. 모드 틱은 몸 물리보다 먼저 돌아 [`crate::player`] 가 한 틱 늦으니, 그리기에 붙는 것은 이 값을 쓴다.
/// ```ignore
/// fn world(&mut self, _pt: f32) {
///     let f = cam::frame();
///     if f.valid {
///         let k = f.fov_options / 70.0;          // 정품 시야각 비 (shino 80 → 1.14)
///         draw_gun_at(f.eye, f.yaw, f.pitch, f.fov_hand);
///     }
/// }
/// ```
pub fn frame() -> Frame {
    let mut b = [0u8; 80];
    let n = unsafe { sys::frame_view(b.as_mut_ptr() as u32, 80) };
    if n < 80 {
        return Frame::default();
    }
    let f64_at = |o: usize| f64::from_le_bytes(b[o..o + 8].try_into().unwrap());
    let f32_at = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    Frame {
        eye: [f64_at(0), f64_at(8), f64_at(16)],
        feet: [f64_at(24), f64_at(32), f64_at(40)],
        yaw: f32_at(48),
        pitch: f32_at(52),
        fov_options: f32_at(56),
        fov_world: f32_at(60),
        fov_hand: f32_at(64),
        partial: f32_at(68),
        valid: u32::from_le_bytes(b[72..76].try_into().unwrap()) & 1 != 0,
    }
}

/// (sbwengine) 조준경 렌즈 한 장 — [`lens`] 에 넘긴다. 화면 공간: 0..1 (왼위 원점), 반지름 = 화면 높이 비.
///
/// 읽는 원(`cx`·`cy`·`r`)과 그리는 영역을 따로 준다 (원본과 같은 구조):
/// - 읽는 원 = 원본 `LensCenter`·`LensRadius`. 확대 중심이고, 가장자리 감쇠·색수차가 이 원 기준이며, 이 원 밖은 안 그린다.
/// - 그리는 영역 = `dst_*` 원(있으면) ∩ `mask` 실루엣(있으면) ∩ 읽는 원. 원본은 렌즈 메시(접안 실루엣)가 래스터되는 화소에만 그린다.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    /// 읽는 중심 (= 원본 LensCenter, 렌즈 면 중심을 화면에 투영한 것)
    pub cx: f32,
    pub cy: f32,
    /// 읽는 원 반지름 (= 원본 LensRadius)
    pub r: f32,
    /// 렌즈 안 추가 배율 (1 = 확대 없음). 원본 lens_zoom_ratio 0.5: 세계 = `ctl::set_zoom(1/배율^0.5)`, 렌즈 = 배율^0.5
    pub mag: f32,
    /// 가장자리 폭 (1 = 원본 기본 감쇠)
    pub edge: f32,
    /// 색조 (0xAARRGGBB, 알파 무시)와 세기 0..1 (원본 lensTint)
    pub tint: u32,
    pub tint_strength: f32,
    /// 딱딱한 가장자리 (원본 lens_hard_edge — 화소 그대로 섞기)
    pub hard_edge: bool,
    /// (sbwengine 6) 그리는 원 중심·반지름 (접안 실루엣 근사). `dst_r` ≤ 0 = 없음 (읽는 원 전체에 그림)
    pub dst_cx: f32,
    pub dst_cy: f32,
    pub dst_r: f32,
    /// (sbwengine 6) 원천 = 세계만: 1인칭 뷰모델([`crate::draw3::flag::VIEW`] 로 그린 것)·손을 그리기 **전** 화면을 확대한다
    /// (원본 GeoGunRenderer 는 렌즈를 총 몸체보다 먼저 그려 captureScreen 에 세계만 있다). 총 몸체는 렌즈 원 밖에만 보인다.
    /// 끄면 예전처럼 손까지 다 그린 화면(HUD 전)
    pub world_only: bool,
    /// (sbwengine 6) [`crate::draw3::flag::LENS_MASK`] 로 그린 실루엣(접안 메시) 안에서만 그린다 (원본 렌즈 메시 스텐실). 실루엣이 없는 프레임은 안 그려진다
    pub mask: bool,
}

impl Default for Lens {
    fn default() -> Self {
        Lens { cx: 0.5, cy: 0.5, r: 0.25, mag: 1.0, edge: 1.0, tint: 0xFFFFFFFF, tint_strength: 0.0, hard_edge: false, dst_cx: 0.5, dst_cy: 0.5, dst_r: 0.0, world_only: false, mask: false }
    }
}

/// (sbwengine) 이번 프레임 조준경 렌즈 확대 (원본 SBW `ScopeLensShader`). 월드·손까지 다 그린 화면(HUD 전)에서
/// 원 안만 중심 기준으로 `mag` 배 확대해 다시 그린다 (EASU 업스케일 + RCAS, 가장자리 감쇠, 색수차, 색조 — 원본 셰이더 그대로).
/// 세계를 다시 그리지 않는 화면 확대라 싸다 (원본도 같다). **매 프레임 [`crate::Mod::world`] 안에서**, 모드마다·전체 4 개까지. 잘못된 값·5 개째는 false.
///
/// 렌즈 중심은 모드가 총 모델의 렌즈 자리를 화면에 투영해 준다 — [`frame`] 의 `fov_hand` 와 화면 비로 (원본 LensScreenScale 은 그 계산 몫).
/// `world_only` 를 켜고 총 몸체를 [`crate::draw3::flag::VIEW`] 로 그리면 렌즈 안에 총 부품(가늠쇠·레일)이 안 들어간다 (원본 순서).
/// 끄면 손까지 다 그린 뒤 확대한다 (예전 동작).
/// (6차부터 엔진 `mc.lens2` 를 쓴다 — 옛 엔진에서는 이 SDK 로 빌드한 모드가 로드되지 않는다. 이미 빌드된 옛 모드는 그대로 돈다)
/// ```ignore
/// fn world(&mut self, _pt: f32) {
///     if aiming {
///         let total = 4.0;                          // 4 배율 조준경
///         ctl::set_zoom(1.0 / total.sqrt());        // 세계는 2 배 (원본 lens_zoom_ratio 0.5)
///         cam::lens(&cam::Lens { cx: 0.5, cy: 0.5, r: 0.18, mag: total.sqrt(), ..Default::default() });
///     }
/// }
/// // 원본 구조 그대로: 세계만 확대 · 읽는 중심 = 렌즈 면 중심 · 그리는 곳 = 접안 메시 실루엣
/// cam::lens(&cam::Lens { cx: lc[0], cy: lc[1], r: lr, mag: total.sqrt(), world_only: true, mask: true, ..Default::default() });
/// ocular.draw(Tex::NONE, f.eye, Some(&m), 0xFFFF_FFFF, draw3::flag::LENS_MASK);  // 접안 실루엣
/// body.draw(tex, f.eye, Some(&m), 0xFFFF_FFFF, draw3::flag::VIEW);                // 총 몸체 (렌즈 원천 뒤)
/// ```
pub fn lens(l: &Lens) -> bool {
    let flags = l.hard_edge as i32 | (l.world_only as i32) << 1 | (l.mask as i32) << 2;
    unsafe { sys::lens2(l.cx, l.cy, l.r, l.mag, l.edge, l.tint as i32, l.tint_strength, flags, l.dst_cx, l.dst_cy, l.dst_r) == 0 }
}

/// (sbwengine) [`no_bob`] 깃발.
pub mod bob {
    /// 화면(카메라) 걸음 흔들림을 끈다 — 정품 `EntityRenderer.setupCameraTransform` 의 `setupViewBobbing` 만.
    pub const VIEW: i32 = 1;
    /// 1인칭 손 걸음 흔들림을 끈다 — 정품 `EntityRenderer.renderHand` 의 `setupViewBobbing` 만.
    pub const HAND: i32 = 2;
}

/// (sbwengine) 이번 프레임 정품 걸음 흔들림(view bobbing)을 끈다. `flags` = [`bob::VIEW`] (화면만) · [`bob::HAND`] (손만) · 둘 다(`VIEW | HAND`).
/// 맞은 기울기(hurtCameraEffect)·손 늦게 따라오기·걸음 소리·물리·설정의 「화면 흔들림」 값은 그대로 (설정이 꺼져 있으면 원래 안 흔들림).
/// [`camera_roll`] 처럼 **매 프레임 [`crate::Mod::world`] 안에서** 다시 불러야 유지 (부른 다음 프레임 그리기에 쓰인다). 여러 번·여러 모드 = 깃발 OR.
/// 모르는 깃발이면 false.
///
/// 원본 SBW `GameRendererMixin.bobView` 는 1인칭 + 주손에 총이면 `bobView` 를 통째로 끊는다 — 1.20 에서 `bobView` 는
/// 화면(renderLevel)과 손(renderItemInHand) 둘 다에서 불리니 원본과 똑같이 하려면 `VIEW | HAND`.
/// ```ignore
/// fn world(&mut self, _pt: f32) {
///     // 원본처럼: 1인칭 + 주손에 총이면 (정품 bobView 통째 = 화면·손 둘 다)
///     if holding_gun() && !mc189_mod_sdk::client().third_person() { cam::no_bob(cam::bob::VIEW | cam::bob::HAND); }
/// }
/// ```
pub fn no_bob(flags: i32) -> bool {
    unsafe { sys::no_bob(flags) == 0 }
}

/// (sbwengine) [`camera_abs`] 깃발.
pub mod abs {
    /// 1인칭 손을 안 그린다 (조준경 시점).
    pub const NO_HAND: i32 = 1;
    /// 내 몸도 그린다 (기본은 숨김 — 카메라가 몸 밖이라).
    pub const SHOW_SELF: i32 = 2;
}

/// (sbwengine) 그리기 카메라를 통째로: 월드 위치(블록) + 방향(도, 정품 엔티티 각도 — yaw 0 = 남쪽 +Z, pitch 양수 = 아래, roll 양수 = [`camera_roll`] 과 같은 쪽).
/// **매 프레임 [`crate::Mod::world`] 안에서**, 같은 프레임 그리기에 쓰인다. 렌더 행렬·청크 컬링·프러스텀·이름표 방향만 바뀌고,
/// 조준·서버로 가는 시선·소리 듣는 자리는 플레이어 그대로 (정품 SoundManager 는 플레이어 기준 · 원본 SBW 도 같음).
/// 걸음 흔들림·맞은 기울기는 안 붙는다 ([`camera_roll`] 은 더해짐). FOV 줌은 `ctl::set_zoom`.
/// 내 몸은 숨긴다([`abs::SHOW_SELF`] 면 그림). 여러 모드면 모드 순서상 마지막. 예: `cam::camera_abs(eye, yaw, pitch, 0.0, cam::abs::NO_HAND)`
pub fn camera_abs(pos: [f64; 3], yaw: f32, pitch: f32, roll: f32, flags: i32) -> bool {
    unsafe { sys::camera_abs(pos[0], pos[1], pos[2], yaw, pitch, roll, flags) == 0 }
}

/// (sbwengine) 이번 프레임 엔티티를 안 그린다 — 몸·그림자·이름표·든 아이템·치장·얼굴 애니 전부 (1인칭 내 손은 그대로).
/// `-1` = 내 플레이어. **매 프레임 [`crate::Mod::world`] 안에서** (원본 `HidePassenger` 좌석). 한 프레임 256 개까지
pub fn hide_ent(eid: i32) -> bool {
    unsafe { sys::hide_ent(eid) == 0 }
}

/// (sbwengine) 지난 그리기에서 숨겨졌나 (모든 모드의 [`hide_ent`] + [`camera_abs`] 의 내 몸). `-1` = 내 플레이어
pub fn ent_hidden(eid: i32) -> bool {
    unsafe { sys::ent_hidden(eid) == 1 }
}

/// 엔티티 위치에서 반복 소리 (엔진음). 이름 규칙은 v2 `ctl::sound` 와 같다. 볼륨 0..1, 피치 0.5..2 로 잘린다.
/// **매 프레임 [`crate::Mod::world`] 안에서** 다시 불러야 이어진다 (한 프레임 빠지면 멈춤). 같은 이름·엔티티는 같은 칸.
/// 모드당 최대 4개. 핸들 또는 실패 `None`.
pub fn sound_loop(name: &str, entity: i32, vol: f32, pitch: f32) -> Option<i32> {
    let h = unsafe { sys::sound_loop(name.as_ptr() as u32, name.len() as u32, entity, vol, pitch) };
    (h >= 0).then_some(h)
}

/// 반복 소리 멈춤.
pub fn sound_loop_stop(h: i32) {
    unsafe { sys::sound_loop_stop(h) }
}
