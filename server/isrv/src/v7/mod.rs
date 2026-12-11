//! mods v7 「몸」 (docs/lanes/mods-v7.md) — 판 번호·import 이름·좌석 채널·예산 저금. 클라·isrv 공용(순수), 서버 쪽 몸은 [`body`].
//!
//! v7 은 v5 꼴 모드(`mc_common_init` …)에 import 모듈 둘을 더한다:
//! - `mc_srv_body` (그룹 server, isrv 만 — 클라에선 트랩): 위치 직접 놓기·물리 끄기·타기·충돌·남은 예산·모드 소리
//! - `mc_sound` (그룹 fx, 클라만 — isrv 에선 트랩): 모드 묶음 .ogg 한 번·반복
//! v7 import 를 쓰는 모드는 `mc_abi() == 7` 이어야 한다.

#[cfg(feature = "mods")]
pub mod body;
/// ---- rtmpack ---- 서버 모드 팩 읽기 `mc_srv_pack`
#[cfg(feature = "mods")]
pub mod pack;
/// ---- rtmpack ---- (클라 트랩용 이름 — mods 기능 없이도)
pub const MOD_SRV_PACK: &str = "mc_srv_pack";
pub const SRV_PACK_IMPORTS: &[&str] = &["list", "open", "close", "find", "read"];
pub mod ride;
pub use ride::{after_mobs, before_mobs, every_tick, no_push, on_track_start, steer, frozen as frozen_mob};
#[cfg(all(test, feature = "mods"))]
mod tests;

/// v7 모드의 `mc_abi()`
pub const ABI_V7: u32 = 7;

/// 서버 몸 import 모듈
pub const MOD_SRV_BODY: &str = "mc_srv_body";
pub const SRV_BODY_IMPORTS: &[&str] = &["set_pos", "set_physics", "mount", "dismount", "rider", "vehicle", "seat", "input", "overlap", "push", "blocked", "budget_left_us", "sound"];
/// 클라 소리 import 모듈
pub const MOD_SOUND: &str = "mc_sound";
pub const SOUND_IMPORTS: &[&str] = &["play", "loop_start", "loop_set", "loop_stop", "register"];
/// ---- rtmpack ---- `mc_sound.register` 한도: 한 소리 바이트 · 모드 합 · 개수 (팩 ogg 를 모드가 읽어 넘긴다)
pub const SOUND_REG_MAX: usize = 8 << 20;
pub const SOUND_REG_TOTAL: usize = 48 << 20;
pub const SOUND_REG_COUNT: usize = 256;
/// 모드마다 반복 소리 칸
pub const MAX_SOUND_LOOPS: usize = 8;

/// 좌석 채널 (서버 → 클라 S3F)
pub const CH_SEAT: &str = "gesshoku:seat";
/// ---- v7a ---- 회전 채널 (서버 → 클라 S3F): `EVERY_TICK` 몹의 float yaw·pitch (ride.rs `send_rot`, 클라 src/v7_seat.rs)
pub const CH_ROT: &str = "gesshoku:rot";
/// 회전 보내는 틱 간격 (RTM VehicleTrackerEntry.updateFrequency = 3)
pub const ROT_FREQ: u64 = 3;
/// 회전이 그대로여도 이만큼(틱)마다 다시 — 클라는 [`ROT_STALE`] 틱 소식이 없으면 정품 각으로 돌아간다
pub const ROT_REFRESH: u64 = 20;
pub const ROT_STALE: u32 = 60;

/// `gesshoku:rot` = eid i32be · yaw f32be · pitch f32be (12 바이트)
pub fn rot_encode(eid: i32, yaw: f32, pitch: f32) -> Vec<u8> {
    let mut o = eid.to_be_bytes().to_vec();
    o.extend(yaw.to_be_bytes());
    o.extend(pitch.to_be_bytes());
    o
}

pub fn rot_decode(d: &[u8]) -> Option<(i32, f32, f32)> {
    if d.len() != 12 {
        return None;
    }
    let f = |a: usize| f32::from_be_bytes([d[a], d[a + 1], d[a + 2], d[a + 3]]);
    let (y, p) = (f(4), f(8));
    (y.is_finite() && p.is_finite()).then_some((i32::from_be_bytes([d[0], d[1], d[2], d[3]]), y, p))
}

/// `set_physics` 깃발
pub mod phys {
    /// 중력·이동·물 밀림·낙하·벽 끼임 피해 끔 (RTM EntityTrainBase 의 빈 moveEntity·addVelocity)
    pub const FREEZE: u8 = 1;
    /// 남이 못 밀고 남을 안 밂
    pub const NO_PUSH: u8 = 2;
    /// 추적 패킷 매 틱 (정품 몹은 3틱)
    pub const EVERY_TICK: u8 = 4;
    /// ---- v7a ---- 이 몹이 있는 청크와 둘레 한 칸을 내리지 않음 (RTM 편성 뒤 차가 사람 시야 밖 청크에 남아 레일을 못 찾고
    /// 비상 제동하던 것 — 정품은 블록을 읽으면 provideChunk 가 청크를 불러오지만 우리 srvblock.get 은 안 불러온다)
    pub const KEEP_CHUNK: u8 = 8;
    pub const ALL: u8 = 15;
}

/// `seat` 깃발
pub mod seat {
    /// 탈것이 돈 만큼 탄 사람 시선도 (RTM rider.yaw -= wrap(yaw - prevYaw))
    pub const YAW_FOLLOW: u8 = 1;
    /// 웅크려도 엔진이 내리지 않음 (모드가 input 으로 정함)
    pub const KEEP_SNEAK: u8 = 2;
    pub const ALL: u8 = 3;
}

/// 모드 몹 하나의 v7 상태 (v5 V5Mob 안, 저장 태그 `V7`)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MobV7 {
    pub phys: u8,
    pub seat: Option<Seat>,
    /// 좌석이 바뀌어 아직 안 보냄
    pub seat_dirty: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub flags: u8,
}

impl MobV7 {
    pub fn frozen(&self) -> bool {
        self.phys & phys::FREEZE != 0
    }
    pub fn no_push(&self) -> bool {
        self.phys & phys::NO_PUSH != 0
    }
    /// 저장 바이트 (없으면 빈 것): phys u8 · 좌석 있음 u8 · x y z f32 LE · flags u8
    pub fn save(&self) -> Vec<u8> {
        if *self == MobV7::default() {
            return Vec::new();
        }
        let mut o = vec![self.phys, self.seat.is_some() as u8];
        if let Some(s) = self.seat {
            for f in [s.x, s.y, s.z] {
                o.extend(f.to_le_bytes());
            }
            o.push(s.flags);
        }
        o
    }
    pub fn load(b: &[u8]) -> MobV7 {
        let mut m = MobV7 { phys: b.first().copied().unwrap_or(0) & phys::ALL & !phys::KEEP_CHUNK, ..Default::default() };
        if b.get(1) == Some(&1) && b.len() >= 15 {
            let f = |a: usize| f32::from_le_bytes([b[a], b[a + 1], b[a + 2], b[a + 3]]);
            let s = Seat { x: f(2), y: f(6), z: f(10), flags: b[14] & seat::ALL };
            if [s.x, s.y, s.z].iter().all(|v| v.is_finite()) {
                m.seat = Some(s);
            }
        }
        m
    }
}

/// `gesshoku:seat` 자리 놓기 (17 바이트, 빅엔디안) / 지우기 (4 바이트)
pub fn seat_encode(eid: i32, s: Option<Seat>) -> Vec<u8> {
    let mut o = eid.to_be_bytes().to_vec();
    if let Some(s) = s {
        for f in [s.x, s.y, s.z] {
            o.extend(f.to_be_bytes());
        }
        o.push(s.flags);
    }
    o
}

pub fn seat_decode(d: &[u8]) -> Option<(i32, Option<Seat>)> {
    let eid = i32::from_be_bytes(d.get(0..4)?.try_into().ok()?);
    match d.len() {
        4 => Some((eid, None)),
        17 => {
            let f = |a: usize| f32::from_be_bytes([d[a], d[a + 1], d[a + 2], d[a + 3]]);
            let s = Seat { x: f(4), y: f(8), z: f(12), flags: d[16] & seat::ALL };
            [s.x, s.y, s.z].iter().all(|v| v.is_finite() && v.abs() <= 64.0).then_some((eid, Some(s)))
        }
        _ => None,
    }
}

/// 좌석 자리 → 세계 자리 (탈것 발 자리 기준). RTM EntityTrainBase.updateRiderPosition 의
/// `Vec3(playerPos).rotateAroundX(pitch).rotateAroundY(yaw)` 를 정품 rotationYaw/Pitch 로 옮긴 것:
/// 앞(+z) 이 엔티티가 보는 쪽이 되게 rotX(−pitch) → rotY(−yaw). sin·cos 는 정품 MathHelper 표 (Vec3.b/c 가 쓰는 것) — `sin`·`cos` 를 받는다
pub fn seat_offset(s: &Seat, yaw: f32, pitch: f32, sin: impl Fn(f32) -> f32, cos: impl Fn(f32) -> f32) -> [f64; 3] {
    let (x, y, z) = (s.x as f64, s.y as f64, s.z as f64);
    // aui.a(float) rotateAroundX: d1 = y·cos + z·sin, d2 = z·cos − y·sin
    let a = (-pitch).to_radians();
    let (c, sn) = (cos(a) as f64, sin(a) as f64);
    let (y1, z1) = (y * c + z * sn, z * c - y * sn);
    // aui.b(float) rotateAroundY: d0 = x·cos + z·sin, d2 = z·cos − x·sin
    let b = (-yaw).to_radians();
    let (c, sn) = (cos(b) as f64, sin(b) as f64);
    [x * c + z1 * sn, y1, z1 * c - x * sn]
}

/// 예산 저금 (v7 모드만, mods-v7.md §6). 저금 상한 = 예산 × [`BANK_MULT`]
pub const BANK_MULT: u32 = 10;

/// 창 하나를 닫는다: (새 저금, 스트라이크인가). `used` = 이 창에 쓴 시간
pub fn bank_close(bank: std::time::Duration, budget: std::time::Duration, used: std::time::Duration) -> (std::time::Duration, bool) {
    let cap = budget * BANK_MULT;
    if used <= budget {
        ((bank + (budget - used)).min(cap), false)
    } else {
        let over = used - budget;
        if over <= bank {
            (bank - over, false)
        } else {
            (std::time::Duration::ZERO, true)
        }
    }
}

/// v7 import 를 abi 7 아닌 모드가 쓰면 거부 (클라 host·isrv run 공통)
pub fn check_abi<'a>(abi: u32, mut imports: impl Iterator<Item = (&'a str, &'a str)>) -> Result<(), String> {
    if abi == ABI_V7 {
        return Ok(());
    }
    if let Some((m, n)) = imports.find(|(m, _)| *m == MOD_SRV_BODY || *m == MOD_SOUND || *m == MOD_SRV_PACK) {
        return Err(format!("mc_abi = {abi} 모드가 v7 import `{m}.{n}` 를 쓴다 — mc_abi 를 7 로"));
    }
    Ok(())
}

/// 소리 이름: 묶음 안 `.ogg` 경로 (`sounds/horn.ogg`), `[a-z0-9_./-]`, `..` 없음, 96 자까지
pub fn valid_sound(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 96
        && name.ends_with(".ogg")
        && !name.starts_with('/')
        && !name.contains("..")
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'/' | b'-'))
}

/// S29 의 모드 소리 이름 `모드id:묶음경로.ogg` 를 나눈다 (정품 이름이면 None)
pub fn split_mod_sound(name: &str) -> Option<(&str, &str)> {
    let (id, n) = name.split_once(':')?;
    (id != "minecraft" && !id.is_empty() && valid_sound(n)).then_some((id, n))
}
