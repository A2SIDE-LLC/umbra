//! (v7) 몸 — 서버 전용 import 모듈 `mc_srv_body`. docs/lanes/mods-v7.md §3. **`mc_abi() == 7` 모드만** ([`mc189_mod_v5!`](crate::mc189_mod_v5) 에 `abi = 7`).
//!
//! 내 몹 위치를 물리 없이 바로 놓기·물리 끄기·타기·좌석·탄 사람 입력·상자 겹침·남은 예산·모드 소리.
//! 훅·`server_tick` 안에서만 된다(밖이면 실패 값). 움직이는 함수는 이 모드가 등록한 몹에만. 클라에서 부르면 트랩.

use alloc::vec;
use alloc::vec::Vec;

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_srv_body"))]
extern "C" {
    #[link_name = "set_pos"]
    fn b_set_pos(eid: i32, x: f64, y: f64, z: f64, yaw: f32, pitch: f32) -> i32;
    #[link_name = "set_physics"]
    fn b_set_physics(eid: i32, flags: i32) -> i32;
    #[link_name = "mount"]
    fn b_mount(rider: i32, vehicle: i32) -> i32;
    #[link_name = "dismount"]
    fn b_dismount(rider: i32) -> i32;
    #[link_name = "rider"]
    fn b_rider(vehicle: i32) -> i32;
    #[link_name = "vehicle"]
    fn b_vehicle(eid: i32) -> i32;
    #[link_name = "seat"]
    fn b_seat(vehicle: i32, x: f32, y: f32, z: f32, flags: i32) -> i32;
    #[link_name = "input"]
    fn b_input(vehicle: i32, p: u32) -> i32;
    #[link_name = "overlap"]
    fn b_overlap(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64, mask: i32, p: u32, cap: i32) -> i32;
    #[link_name = "push"]
    fn b_push(eid: i32, dx: f64, dy: f64, dz: f64) -> i32;
    #[link_name = "blocked"]
    fn b_blocked(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> i32;
    #[link_name = "budget_left_us"]
    fn b_left() -> i32;
    #[link_name = "sound"]
    fn b_sound(np: u32, nl: u32, x: f64, y: f64, z: f64, vol: f32, pitch: f32) -> i32;
}

/// `set_physics` 깃발
pub mod phys {
    /// 중력·이동·물 밀림·낙하·벽 끼임 피해 끔
    pub const FREEZE: i32 = 1;
    /// 남이 못 밀고 남을 안 밂
    pub const NO_PUSH: i32 = 2;
    /// 추적 패킷 매 틱
    pub const EVERY_TICK: i32 = 4;
    /// 이 몹 자리 청크와 둘레 한 칸을 사람이 안 봐도 내리지 않음 (달리는 열차 편성 — 뒤 차가 내려간 청크에 남지 않게)
    pub const KEEP_CHUNK: i32 = 8;
}
/// `seat` 깃발
pub mod seat {
    /// 탈것이 돈 만큼 탄 사람 시선도
    pub const YAW_FOLLOW: i32 = 1;
    /// 웅크려도 엔진이 내리지 않음
    pub const KEEP_SNEAK: i32 = 2;
}
/// `overlap` mask
pub mod mask {
    pub const PLAYER: i32 = 1;
    pub const MOB: i32 = 2;
    pub const OTHER: i32 = 4;
    pub const ALL: i32 = 7;
}

/// 탄 사람 입력 (C0C)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub strafe: f32,
    pub forward: f32,
    pub jump: bool,
    pub sneak: bool,
    /// 마지막 C0C 뒤 틱
    pub age: u32,
}

/// 물리 없이 바로 그 자리로 (prev 도 새 자리 — 클라가 보간)
pub fn set_pos(eid: i32, x: f64, y: f64, z: f64, yaw: f32, pitch: f32) -> bool {
    unsafe { b_set_pos(eid, x, y, z, yaw, pitch) == 0 }
}
pub fn set_physics(eid: i32, flags: i32) -> bool {
    unsafe { b_set_physics(eid, flags) == 0 }
}
/// 0 성공 / -1 잘못 / -2 다른 사람이 탐
pub fn mount(rider: i32, vehicle: i32) -> i32 {
    unsafe { b_mount(rider, vehicle) }
}
pub fn dismount(rider: i32) -> bool {
    unsafe { b_dismount(rider) == 0 }
}
pub fn rider(vehicle: i32) -> Option<i32> {
    let r = unsafe { b_rider(vehicle) };
    (r >= 0).then_some(r)
}
/// 이 엔티티(플레이어·몹·정품 엔티티)가 탄 탈것 eid. 안 탔거나 없는 eid 면 `None`. 어느 엔티티든 읽을 수 있다 (EK-01)
///
/// 호스트 0.46.17 까지는 이 import 가 없다 — 이 함수를 부르는 모드는 옛 호스트에서 링크되지 않는다.
pub fn vehicle(eid: i32) -> Option<i32> {
    let r = unsafe { b_vehicle(eid) };
    (r >= 0).then_some(r)
}
/// 좌석 자리 (탈것 기준, RTM playerPos 와 같은 뜻 — +z 가 탈것 앞)
pub fn set_seat(vehicle: i32, x: f32, y: f32, z: f32, flags: i32) -> bool {
    unsafe { b_seat(vehicle, x, y, z, flags) == 0 }
}
pub fn input(vehicle: i32) -> Option<Input> {
    let mut o = [0u8; 16];
    if unsafe { b_input(vehicle, o.as_mut_ptr() as u32) } != 0 {
        return None;
    }
    let f = |a: usize| f32::from_le_bytes(o[a..a + 4].try_into().unwrap());
    let u = |a: usize| u32::from_le_bytes(o[a..a + 4].try_into().unwrap());
    Some(Input { strafe: f(0), forward: f(4), jump: u(8) & 1 != 0, sneak: u(8) & 2 != 0, age: u(12) })
}
/// 상자에 걸친 엔티티 (최대 `cap`)
pub fn overlap(min: [f64; 3], max: [f64; 3], mask: i32, cap: usize) -> Vec<i32> {
    let mut o = vec![0i32; cap];
    let n = unsafe { b_overlap(min[0], min[1], min[2], max[0], max[1], max[2], mask, o.as_mut_ptr() as u32, cap as i32) };
    o.truncate(n.clamp(0, cap as i32) as usize);
    o
}
pub fn push(eid: i32, dx: f64, dy: f64, dz: f64) -> bool {
    unsafe { b_push(eid, dx, dy, dz) == 0 }
}
pub fn blocked(min: [f64; 3], max: [f64; 3]) -> bool {
    unsafe { b_blocked(min[0], min[1], min[2], max[0], max[1], max[2]) == 1 }
}
/// 이번 예산 창에 남은 µs (저금 포함)
pub fn budget_left_us() -> i32 {
    unsafe { b_left() }
}
/// 내 묶음의 `.ogg` 를 그 자리에 (정품 playSoundEffect 거리)
pub fn sound(name: &str, x: f64, y: f64, z: f64, vol: f32, pitch: f32) -> bool {
    unsafe { b_sound(name.as_ptr() as u32, name.len() as u32, x, y, z, vol, pitch) == 0 }
}

/// 긴 작업을 여러 틱에 나눠 돌리는 도우미. `step` 이 `false` 를 돌려주면 끝.
/// 남은 예산이 `margin_us` 아래면 이번 창은 멈추고 다음 틱에 이어 간다.
pub struct Jobs<T> {
    pub queue: Vec<T>,
    pub margin_us: i32,
}
impl<T> Default for Jobs<T> {
    fn default() -> Self {
        Jobs { queue: Vec::new(), margin_us: 300 }
    }
}
impl<T> Jobs<T> {
    pub fn push(&mut self, t: T) {
        self.queue.push(t);
    }
    /// 예산 안에서 맨 앞 일부터 `step` 을 부른다. 돌린 횟수를 돌려준다
    pub fn run(&mut self, mut step: impl FnMut(&mut T) -> bool) -> u32 {
        let mut n = 0;
        while !self.queue.is_empty() && budget_left_us() > self.margin_us {
            n += 1;
            if !step(&mut self.queue[0]) {
                self.queue.remove(0);
            }
        }
        n
    }
}
