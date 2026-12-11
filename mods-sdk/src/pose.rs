//! (v3) 뼈 자세 덮어쓰기와 이모트 — docs/lanes/mods-v3-abi.md §1 PoseV3·§2·§3. **그리기에만** 쓰인다.
//!
//! `sub::POSE` 를 구독하면 사람 모양 엔티티(플레이어·ModelBiped 몹, 가까운 순 64)를 그리기 직전마다
//! [`crate::Event::Pose`] 가 온다. 그 안에서 [`set`] 으로 뼈별 회전 3·위치 3 을 덮어쓴다
//! (정품 ModelBiped.setRotationAngles 가 끝난 뒤). 정품 결과에서 시작하고 싶으면 [`biped`].
use crate::sys;

/// 뼈 번호 (abi §3). 6..=12 는 플레이어만.
pub mod bone {
    pub const HEAD: i32 = 0;
    pub const BODY: i32 = 1;
    pub const RIGHT_ARM: i32 = 2;
    pub const LEFT_ARM: i32 = 3;
    pub const RIGHT_LEG: i32 = 4;
    pub const LEFT_LEG: i32 = 5;
    pub const HEAD_OVERLAY: i32 = 6;
    pub const BODY_OVERLAY: i32 = 7;
    pub const RIGHT_ARM_OVERLAY: i32 = 8;
    pub const LEFT_ARM_OVERLAY: i32 = 9;
    pub const RIGHT_LEG_OVERLAY: i32 = 10;
    pub const LEFT_LEG_OVERLAY: i32 = 11;
    pub const CAPE: i32 = 12;
}

/// 뼈 하나의 자세: 회전(라디안, rotateAngleX/Y/Z, 정품 값을 덮어씀)·위치 `pos`.
/// **`pos` 는 정품 회전점(rotationPoint)에 더할 오프셋이다 (픽셀, 0 = 정품 회전점 그대로)** — 절대 회전점(오른팔 (-5,2,0) 같은 값)을 넣으면
/// 엔진이 정품 회전점에 한 번 더 더해 팔이 몸에서 떨어진다. 정품 회전점 자체가 궁금하면 [`biped_pivots`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bone {
    pub rot: [f32; 3],
    /// 정품 회전점에 더할 오프셋 (픽셀, 0 = 그대로)
    pub pos: [f32; 3],
}

/// `Event::Pose` 데이터 — PoseV3 (32바이트, abi §1).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub entity: i32,
    /// EntityV2 와 같음: 플레이어 0xFFFF.
    pub kind: u16,
    pub flags: u16,
    pub limb_swing: f32,
    pub limb_swing_amount: f32,
    pub age: f32,
    /// 도 (netHeadYaw).
    pub head_yaw: f32,
    /// 도 (headPitch).
    pub head_pitch: f32,
    /// swingProgress 0..1.
    pub swing: f32,
}

impl Pose {
    pub const SIZE: usize = 32;
    pub const FLAG_SNEAK: u16 = 1 << 0;
    pub const FLAG_SPRINT: u16 = 1 << 1;
    pub const FLAG_ON_GROUND: u16 = 1 << 2;
    pub const FLAG_SWINGING: u16 = 1 << 3;
    /// 활 당김·먹기·막기.
    pub const FLAG_USING: u16 = 1 << 4;
    /// 옵션 「망토」 + 그 플레이어 스킨 부위 bit 0.
    pub const FLAG_CAPE: u16 = 1 << 5;
    /// 가는 팔(알렉스) 플레이어.
    /// (sbwengine) 가는 팔(알렉스, 팔 폭 3픽셀) 모델로 그리는 플레이어 — 엔진이 고른 스킨 모델 그대로 (모드 skin_override 포함). 옛 엔진은 늘 0
    pub const FLAG_SLIM: u16 = 1 << 6;

    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        if b.len() < Self::SIZE {
            return None;
        }
        let f = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        Some(Pose {
            entity: i32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            kind: u16::from_le_bytes([b[4], b[5]]),
            flags: u16::from_le_bytes([b[6], b[7]]),
            limb_swing: f(8),
            limb_swing_amount: f(12),
            age: f(16),
            head_yaw: f(20),
            head_pitch: f(24),
            swing: f(28),
        })
    }

    pub fn has(&self, flag: u16) -> bool {
        self.flags & flag != 0
    }
    pub fn is_player(&self) -> bool {
        self.kind == 0xFFFF
    }
    /// 가는 팔인가 (FLAG_SLIM).
    pub fn slim(&self) -> bool {
        self.has(Self::FLAG_SLIM)
    }
}

/// (sanim) 엔진이 그 프레임 실제로 깐 정품 뼈 — PoseV3 꼬리 (mods-v3-abi.md §1). 정품 `setRotationAngles` 그대로라
/// [`biped`] 가 못 보는 든 아이템·칼 막기·활 조준·탄 자세·1.12 활공·1.16 웅크림/헤엄까지 들어 있다.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Engine {
    /// 뼈 0..=5 회전 (라디안)
    pub rot: [[f32; 3]; 6],
    /// 뼈 0..=5 회전점 (절대, 픽셀 — [`set`] 에 넣지 말 것)
    pub pivot: [[f32; 3]; 6],
    /// `rot` 가운데 걷기 흔들기 몫 (걷기 그대로 − 걷기 0). 생동감 애니메이션이 걸음을 맡는 동안은 0
    pub walk: [[f32; 3]; 6],
}

impl Engine {
    pub const TAIL_LEN: usize = 4 + 6 * 9 * 4;

    /// 꼬리 바이트 (PoseV3 32바이트 **뒤**) → 판이 1 이 아니거나 짧으면 None
    pub fn from_tail(b: &[u8]) -> Option<Self> {
        if b.len() < Self::TAIL_LEN || u32::from_le_bytes([b[0], b[1], b[2], b[3]]) != 1 {
            return None;
        }
        let f = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let t = |base: usize| -> [[f32; 3]; 6] { core::array::from_fn(|i| core::array::from_fn(|k| f(base + (i * 3 + k) * 4))) };
        Some(Engine { rot: t(4), pivot: t(4 + 72), walk: t(4 + 144) })
    }
}

#[cfg(not(test))]
struct TailCell(core::cell::UnsafeCell<(i32, Option<Engine>)>);
// SAFETY: wasm 모드는 한 스레드 (이벤트 하나를 읽은 그 자리에서만 쓴다 — 엔티티 번호로 짝을 맞춘다)
#[cfg(not(test))]
unsafe impl Sync for TailCell {}
#[cfg(not(test))]
static TAIL: TailCell = TailCell(core::cell::UnsafeCell::new((i32::MIN, None)));
#[cfg(not(test))]
fn tail_set(v: (i32, Option<Engine>)) {
    unsafe { *TAIL.0.get() = v };
}
#[cfg(not(test))]
fn tail_get() -> (i32, Option<Engine>) {
    unsafe { *TAIL.0.get() }
}
// 네이티브 시험은 여러 스레드로 돈다 — 스레드마다 따로
#[cfg(test)]
extern crate std;
#[cfg(test)]
std::thread_local! {
    static TAIL_T: core::cell::Cell<(i32, Option<Engine>)> = const { core::cell::Cell::new((i32::MIN, None)) };
}
#[cfg(test)]
fn tail_set(v: (i32, Option<Engine>)) {
    TAIL_T.with(|c| c.set(v));
}
#[cfg(test)]
fn tail_get() -> (i32, Option<Engine>) {
    TAIL_T.with(|c| c.get())
}

/// 이벤트 바이트(PoseV3 + 꼬리)를 받아 둔다 — `parse_event` 가 부른다
pub(crate) fn stash(data: &[u8]) {
    let id = if data.len() >= 4 { i32::from_le_bytes([data[0], data[1], data[2], data[3]]) } else { i32::MIN };
    tail_set((id, data.get(Pose::SIZE..).and_then(Engine::from_tail)));
}

/// (sanim) 이 Pose 이벤트에 엔진 뼈 꼬리가 왔으면 그것 (옛 엔진은 None — 그때는 [`biped`] 어림).
pub fn engine(p: &Pose) -> Option<Engine> {
    let (id, e) = tail_get();
    if id == p.entity { e } else { None }
}

/// (sanim) 정품 결과 6뼈 — 엔진 꼬리가 있으면 그 값(pos 0), 없으면 [`biped`]. **과장 모드는 이것에서 시작할 것**:
/// `biped` 는 손에 든 것·막기·활 자세를 몰라, 그대로 덮으면 칼 든 팔·활 당기는 팔이 정품과 달라진다.
pub fn vanilla(p: &Pose) -> [Bone; 6] {
    match engine(p) {
        Some(e) => core::array::from_fn(|i| Bone { rot: e.rot[i], pos: [0.0; 3] }),
        None => biped(p),
    }
}

/// (sanim) [`vanilla`] 의 회전점 (절대, 픽셀). 꼬리가 없으면 [`biped_pivots`].
pub fn vanilla_pivots(p: &Pose) -> [[f32; 3]; 6] {
    match engine(p) {
        Some(e) => e.pivot,
        None => biped_pivots(p),
    }
}

/// (sanim) [`vanilla`] 회전 가운데 걷기 흔들기 몫. 꼬리가 없으면 `biped(p) − biped(걷기 0)`.
pub fn walk_part(p: &Pose) -> [[f32; 3]; 6] {
    match engine(p) {
        Some(e) => e.walk,
        None => {
            let a = biped(p);
            let b = biped(&Pose { limb_swing_amount: 0.0, ..*p });
            core::array::from_fn(|i| core::array::from_fn(|k| a[i].rot[k] - b[i].rot[k]))
        }
    }
}

/// 뼈 자세 덮어쓰기. `Event::Pose` 처리 안에서만 먹는다 — 밖이거나 뼈 번호가 틀리면 `false`.
/// 회전은 덮어쓰고, `b.pos` 는 엔진이 그 프레임 깔아 둔 정품 회전점에 **더한다** (0 = 정품 자리. 절대값 아님).
pub fn set(bone: i32, b: Bone) -> bool {
    unsafe { sys::pose_set(bone, b.rot[0], b.rot[1], b.rot[2], b.pos[0], b.pos[1], b.pos[2]) == 0 }
}

/// 내 캐릭터 이모트 (`id` 0..=15). 40틱 뒤나 움직이면 호스트가 끝낸다. 모르는 id 면 `false`.
pub fn emote_play(id: i32) -> bool {
    unsafe { sys::emote_play(id) == 0 }
}

/// 정품 MathHelper.sin (ns.a): 65536 칸 표 번호 `(int)(x*10430.378F) & 65535` 까지는 정품과 같고,
/// 표 값은 표를 싣는 대신 f64 로 계산해 f32 로 자른다 (256 KiB 절약 — 시험에서 정품 표와 비트까지 같음).
pub fn sin(x: f32) -> f32 {
    table((x * 10430.378) as i32)
}

/// 정품 MathHelper.cos (ns.b).
pub fn cos(x: f32) -> f32 {
    table((x * 10430.378 + 16384.0) as i32)
}

fn table(i: i32) -> f32 {
    // 정품 표: b[i] = (float)Math.sin(i * PI * 2 / 65536)
    let i = (i & 65535) as u32;
    if i == 32768 {
        // 정품은 double PI 가 π 와 달라 sin(PI) = 1.2246467991473532E-16 이 표에 들어 있다.
        return 1.2246469e-16;
    }
    // 사분면으로 접고, π/4 넘으면 cos(π/2 - x) 로 바꿔 |x| ≤ π/4 의 f64 테일러 (오차 1e-14 안쪽).
    let (q, r) = (i >> 14, i & 16383);
    let r = if q & 1 == 1 { 16384 - r } else { r };
    let step = core::f64::consts::PI * 2.0 / 65536.0;
    let s = if r <= 8192 {
        let x = r as f64 * step;
        let x2 = x * x;
        x * (1.0 - x2 / 6.0 * (1.0 - x2 / 20.0 * (1.0 - x2 / 42.0 * (1.0 - x2 / 72.0 * (1.0 - x2 / 110.0 * (1.0 - x2 / 156.0))))))
    } else {
        let x = (16384 - r) as f64 * step;
        let x2 = x * x;
        1.0 - x2 / 2.0 * (1.0 - x2 / 12.0 * (1.0 - x2 / 30.0 * (1.0 - x2 / 56.0 * (1.0 - x2 / 90.0 * (1.0 - x2 / 132.0 * (1.0 - x2 / 182.0))))))
    };
    (if q >= 2 { -s } else { s }) as f32
}

const PI: f32 = core::f32::consts::PI;

/// 정품 ModelBiped.setRotationAngles (1.8.9 `bbj.a(float×6, pk)`) 의 결과 — head·body·rightArm·leftArm·
/// rightLeg·leftLeg. PoseV3 에 있는 것만 반영한다: 걷기·고개·휘두르기·웅크림·숨쉬기 흔들림.
/// PoseV3 에 없는 들고 있는 물건 자세(heldItemLeft/Right)·탄 자세(isRiding)·활 조준(aimedBow)은 빠진다.
/// `pos` 는 [`set`] 에 그대로 넘길 수 있게 **0** 이다 (엔진이 정품 회전점을 이미 깔아 둔다 — 옛 SDK 는 절대 회전점을 넣어
/// `set(bone, biped(p)[i])` 가 회전점을 두 번 더했다). 절대 회전점은 [`biped_pivots`].
pub fn biped(p: &Pose) -> [Bone; 6] {
    let mut b = biped_abs(p);
    for x in b.iter_mut() {
        x.pos = [0.0; 3];
    }
    b
}

/// 정품 회전점 절대값 (set 에 넣지 말 것).
/// (sbwengine) 정품 setRotationAngles 의 회전점 (절대값, 픽셀 — 오른팔 (-5,2,0)·웅크린 다리 (±1.9,9,4) …). [`set`] 에 넣지 말 것 (오프셋이 아니다)
pub fn biped_pivots(p: &Pose) -> [[f32; 3]; 6] {
    biped_abs(p).map(|b| b.pos)
}

fn biped_abs(p: &Pose) -> [Bone; 6] {
    let (ls, la, age) = (p.limb_swing, p.limb_swing_amount, p.age);
    let mut head = Bone { rot: [p.head_pitch / (180.0 / PI), p.head_yaw / (180.0 / PI), 0.0], pos: [0.0; 3] };
    let mut body = Bone::default();
    let mut ra = Bone { rot: [cos(ls * 0.6662 + PI) * 2.0 * la * 0.5, 0.0, 0.0], pos: [-5.0, 2.0, 0.0] };
    let mut la_ = Bone { rot: [cos(ls * 0.6662) * 2.0 * la * 0.5, 0.0, 0.0], pos: [5.0, 2.0, 0.0] };
    let mut rl = Bone { rot: [cos(ls * 0.6662) * 1.4 * la, 0.0, 0.0], pos: [-1.9, 12.0, 0.0] };
    let mut ll = Bone { rot: [cos(ls * 0.6662 + PI) * 1.4 * la, 0.0, 0.0], pos: [1.9, 12.0, 0.0] };

    // swingProgress (정품은 > -9990 일 때 — 0 이면 아래 식이 전부 0 이 되어 결과가 같다)
    let s = p.swing;
    body.rot[1] = sin(sqrt(s) * PI * 2.0) * 0.2;
    ra.pos[2] = sin(body.rot[1]) * 5.0;
    ra.pos[0] = -cos(body.rot[1]) * 5.0;
    la_.pos[2] = -sin(body.rot[1]) * 5.0;
    la_.pos[0] = cos(body.rot[1]) * 5.0;
    ra.rot[1] += body.rot[1];
    la_.rot[1] += body.rot[1];
    la_.rot[0] += body.rot[1];
    let mut f = 1.0 - s;
    f *= f;
    f *= f;
    f = 1.0 - f;
    let g = sin(f * PI);
    let h = sin(s * PI) * -(head.rot[0] - 0.7) * 0.75;
    ra.rot[0] = (ra.rot[0] as f64 - (g as f64 * 1.2 + h as f64)) as f32;
    ra.rot[1] += body.rot[1] * 2.0;
    ra.rot[2] += sin(s * PI) * -0.4;

    if p.has(Pose::FLAG_SNEAK) {
        body.rot[0] = 0.5;
        ra.rot[0] += 0.4;
        la_.rot[0] += 0.4;
        rl.pos[2] = 4.0;
        ll.pos[2] = 4.0;
        rl.pos[1] = 9.0;
        ll.pos[1] = 9.0;
        head.pos[1] = 1.0;
    } else {
        rl.pos[2] = 0.1;
        ll.pos[2] = 0.1;
    }
    ra.rot[2] += cos(age * 0.09) * 0.05 + 0.05;
    la_.rot[2] -= cos(age * 0.09) * 0.05 + 0.05;
    ra.rot[0] += sin(age * 0.067) * 0.05;
    la_.rot[0] -= sin(age * 0.067) * 0.05;
    [head, body, ra, la_, rl, ll]
}

/// ns.c (MathHelper.sqrt_float). 그리기 전용.
pub fn sqrt(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    // 뉴턴 몇 번 (no_std 에 sqrt 가 없다).
    let mut r = if x > 1.0 { x } else { 1.0 };
    for _ in 0..20 {
        r = 0.5 * (r + x / r);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    #[test]
    fn 자세_바이트() {
        let mut d = alloc::vec![0u8; Pose::SIZE];
        d[0..4].copy_from_slice(&42i32.to_le_bytes());
        d[4..6].copy_from_slice(&0xFFFFu16.to_le_bytes());
        d[6..8].copy_from_slice(&(Pose::FLAG_SNEAK | Pose::FLAG_CAPE).to_le_bytes());
        d[8..12].copy_from_slice(&1.5f32.to_le_bytes());
        d[20..24].copy_from_slice(&30.0f32.to_le_bytes());
        d[28..32].copy_from_slice(&0.25f32.to_le_bytes());
        let p = Pose::from_bytes(&d).unwrap();
        assert_eq!(p.entity, 42);
        assert!(p.is_player() && p.has(Pose::FLAG_SNEAK) && p.has(Pose::FLAG_CAPE) && !p.has(Pose::FLAG_SPRINT));
        assert_eq!((p.limb_swing, p.head_yaw, p.swing), (1.5, 30.0, 0.25));
        assert!(Pose::from_bytes(&d[..31]).is_none());
    }

    #[test]
    fn 정품_표와_같은_사인() {
        // 표 65536 칸 전부
        for i in 0..65536i32 {
            let want = (i as f64 * core::f64::consts::PI * 2.0 / 65536.0).sin() as f32;
            assert_eq!(table(i).to_bits(), want.to_bits(), "칸 {i}");
        }
        // 정품 표 값 = (float)Math.sin(i*PI*2/65536), 번호 = (int)(x*10430.378F) & 65535.
        for k in -2000..2000 {
            let x = k as f32 * 0.0137;
            let i = ((x * 10430.378) as i32 & 65535) as f64;
            let want = (i * core::f64::consts::PI * 2.0 / 65536.0).sin() as f32;
            assert_eq!(sin(x), want, "{x}");
            let j = (((x * 10430.378 + 16384.0) as i32) & 65535) as f64;
            assert_eq!(cos(x), (j * core::f64::consts::PI * 2.0 / 65536.0).sin() as f32, "{x}");
        }
    }

    fn tail(rot: [[f32; 3]; 6], pv: [[f32; 3]; 6], walk: [[f32; 3]; 6]) -> alloc::vec::Vec<u8> {
        let mut b = alloc::vec::Vec::new();
        b.extend_from_slice(&1u32.to_le_bytes());
        for t in [rot, pv, walk] {
            for v in t {
                for f in v {
                    b.extend_from_slice(&f.to_le_bytes());
                }
            }
        }
        b
    }

    /// (sanim) 꼬리 = 엔진 정품 뼈. 엔티티 번호가 맞을 때만, 옛 엔진(32바이트)이면 biped 어림
    #[test]
    fn 엔진_꼬리() {
        let mut ev = alloc::vec![0u8; Pose::SIZE];
        ev[0..4].copy_from_slice(&77i32.to_le_bytes());
        ev[12..16].copy_from_slice(&0.5f32.to_le_bytes());
        let mut rot = [[0.0f32; 3]; 6];
        rot[2] = [-0.9, -0.5, 0.1];
        let mut w = [[0.0f32; 3]; 6];
        w[2][0] = 0.25;
        let pv = [[0.0, 1.0, 0.0], [0.0; 3], [-5.0, 2.0, 0.0], [5.0, 2.0, 0.0], [-1.9, 9.0, 4.0], [1.9, 9.0, 4.0]];
        let t = tail(rot, pv, w);
        assert_eq!(t.len(), Engine::TAIL_LEN);
        let mut full = ev.clone();
        full.extend_from_slice(&t);
        stash(&full);
        let p = Pose::from_bytes(&full).unwrap();
        let e = engine(&p).expect("꼬리");
        assert_eq!((e.rot[2], e.pivot[4], e.walk[2][0]), ([-0.9, -0.5, 0.1], [-1.9, 9.0, 4.0], 0.25));
        assert_eq!(vanilla(&p)[2], Bone { rot: [-0.9, -0.5, 0.1], pos: [0.0; 3] });
        assert_eq!(walk_part(&p)[2][0], 0.25);
        let other = Pose { entity: 78, ..p };
        assert!(engine(&other).is_none(), "다른 엔티티 것은 안 준다");
        // 판이 다르면 안 읽는다
        let mut bad = full.clone();
        bad[32] = 2;
        stash(&bad);
        assert!(engine(&p).is_none());
        // 옛 엔진 (32바이트): biped 어림, 걷기 몫 = biped − biped(걷기 0)
        stash(&ev);
        assert!(engine(&p).is_none());
        assert_eq!(vanilla(&p), biped(&p));
        let w = walk_part(&p);
        let want = cos(0.0 * 0.6662 + PI) * 2.0 * 0.5 * 0.5;
        assert!((w[2][0] - want).abs() < 1e-6, "{}", w[2][0]);
    }

    #[test]
    fn 정품_가만히_서_있기() {
        let p = Pose::default();
        let b = biped(&p);
        let pv = biped_pivots(&p);
        // 휘두르기 0·걷기 0·age 0: 팔 Z 만 숨쉬기 0.1, 다리 Z 0.1, 회전점은 정품 생성자 값
        assert_eq!(pv[2], [-5.0, 2.0, 0.0]);
        assert_eq!(pv[3], [5.0, 2.0, 0.0]);
        assert!((b[2].rot[2] - 0.1).abs() < 1e-6 && (b[3].rot[2] + 0.1).abs() < 1e-6);
        assert_eq!(pv[4], [-1.9, 12.0, 0.1]);
        assert!(b.iter().all(|x| x.pos == [0.0; 3]), "biped 의 pos 는 set 에 넘길 오프셋 0");
        let mut s = p;
        s.flags = Pose::FLAG_SNEAK;
        let b = biped(&s);
        let pv = biped_pivots(&s);
        assert_eq!(b[1].rot[0], 0.5);
        assert_eq!(pv[4], [-1.9, 9.0, 4.0]);
        assert_eq!(pv[0][1], 1.0);
    }
}
