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

/// 뼈 하나의 자세: 회전(라디안, rotateAngleX/Y/Z)·위치(rotationPoint, 픽셀).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bone {
    pub rot: [f32; 3],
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
}

/// 뼈 자세 덮어쓰기. `Event::Pose` 처리 안에서만 먹는다 — 밖이거나 뼈 번호가 틀리면 `false`.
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
pub fn biped(p: &Pose) -> [Bone; 6] {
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

    #[test]
    fn 정품_가만히_서_있기() {
        let p = Pose::default();
        let b = biped(&p);
        // 휘두르기 0·걷기 0·age 0: 팔 Z 만 숨쉬기 0.1, 다리 Z 0.1, 위치는 정품 생성자 값
        assert_eq!(b[2].pos, [-5.0, 2.0, 0.0]);
        assert_eq!(b[3].pos, [5.0, 2.0, 0.0]);
        assert!((b[2].rot[2] - 0.1).abs() < 1e-6 && (b[3].rot[2] + 0.1).abs() < 1e-6);
        assert_eq!(b[4].pos, [-1.9, 12.0, 0.1]);
        let mut s = p;
        s.flags = Pose::FLAG_SNEAK;
        let b = biped(&s);
        assert_eq!(b[1].rot[0], 0.5);
        assert_eq!(b[4].pos, [-1.9, 9.0, 4.0]);
        assert_eq!(b[0].pos[1], 1.0);
    }
}
