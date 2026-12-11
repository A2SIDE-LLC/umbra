//! (v5 3단계) 블록 동작 — 서버 전용 import 모듈 `mc_srv_block`. docs/lanes/mods-v5.md §12.
//!
//! isrv 가 블록 정의 JSON 의 `hooks` 에 적은 사건마다 [`mc189_mod_v5!`](crate::mc189_mod_v5) 의 `block_hook = 함수` 를 부른다
//! (정품 블록 코드가 onNeighborBlockChange·updateTick 등을 부르는 바로 그 자리, 그 순서). 여기 함수들은 **그 훅과 `server_tick`
//! 안에서만** 서버를 본다 (그 밖에선 실패 값). 클라에서 부르면 트랩 — 클라 코드 경로(`client = …`)에서 부르지 말 것.
//!
//! - 상태 raw = 블록 번호 << 4 | meta. 내 블록 번호는 [`num`] (세계마다 다르다).
//! - 레드스톤 출력은 값을 적어 두는 방식: [`power_out`]·[`comparator_out`]. 정품 가루·반복기·피스톤이 그 값을 읽는다.
//! - 타일 엔티티: 정의에 `"tile": true`. [`te_get`]/[`te_set`] = 서버 바이트(청크와 같이 저장), [`te_sync`] = 클라에 보낼 바이트
//!   (`client_te = 함수` 가 받는다 — 청크를 받을 때도 다시 온다).

/// 훅 사건 번호 (정의 JSON `hooks` 이름은 괄호 안)
pub mod ev {
    /// onBlockAdded (`added`) — a = 옛 상태
    pub const ADDED: i32 = 1;
    /// breakBlock (`removed`) — a = 새 상태. 타일 엔티티는 이 훅 뒤에 지워진다
    pub const REMOVED: i32 = 2;
    /// onBlockActivated 우클릭 (`use`) — a = 플레이어 eid, b = 누른 면. 1 을 돌려주면 손에 든 블록을 안 놓는다
    pub const USE: i32 = 3;
    /// onNeighborBlockChange (`neighbor`)
    pub const NEIGHBOR: i32 = 4;
    /// randomTick (`random_tick`)
    pub const RANDOM_TICK: i32 = 5;
    /// updateTick 예약 틱 (`scheduled_tick`)
    pub const SCHEDULED_TICK: i32 = 6;
    /// onEntityCollidedWithBlock (`entity_inside`) — a = eid (지금은 플레이어만)
    pub const ENTITY_INSIDE: i32 = 7;
    /// onBlockPlacedBy (`placed_by`) — a = eid, b = 누른 면
    pub const PLACED_BY: i32 = 8;
    /// onBlockHarvested (`harvested`) — a = eid
    pub const HARVESTED: i32 = 9;
    /// (engfix) 불이 이 블록을 태워 없앰 (`caught_fire`, 정품 TNT 의 불 점화 자리 — 용암 불 포함). 칸은 이미 불·공기, 상태 = 옛 상태
    pub const CAUGHT_FIRE: i32 = 10;
}

/// 면 번호 (정품 EnumFacing): 0 아래 1 위 2 북 3 남 4 서 5 동
pub mod face {
    pub const DOWN: u8 = 0;
    pub const UP: u8 = 1;
    pub const NORTH: u8 = 2;
    pub const SOUTH: u8 = 3;
    pub const WEST: u8 = 4;
    pub const EAST: u8 = 5;
    /// 면 쪽 칸 오프셋
    pub const OFF: [(i32, i32, i32); 6] = [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)];
    /// 모든 면 (power_out mask)
    pub const ALL: u8 = 0x3F;
}

/// 훅 한 번의 내용
#[derive(Clone, Copy, Debug)]
pub struct Hook {
    pub ev: i32,
    /// 이 모드가 등록한 순번 (reg::block_def 가 돌려준 값)
    pub blk: u32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub meta: u8,
    pub a: i32,
    pub b: i32,
}

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_srv_block"))]
extern "C" {
    #[link_name = "get"]
    fn sb_get(x: i32, y: i32, z: i32) -> i32;
    #[link_name = "set"]
    fn sb_set(x: i32, y: i32, z: i32, state: i32) -> i32;
    #[link_name = "set_quiet"]
    fn sb_set_quiet(x: i32, y: i32, z: i32, state: i32) -> i32;
    #[link_name = "schedule"]
    fn sb_schedule(x: i32, y: i32, z: i32, delay: i32, prio: i32) -> i32;
    #[link_name = "powered"]
    fn sb_powered(x: i32, y: i32, z: i32) -> i32;
    #[link_name = "power_in"]
    fn sb_power_in(x: i32, y: i32, z: i32) -> i32;
    #[link_name = "side_power"]
    fn sb_side_power(x: i32, y: i32, z: i32, side: i32) -> i32;
    #[link_name = "power_out"]
    fn sb_power_out(x: i32, y: i32, z: i32, weak: i32, strong: i32, mask: i32) -> i32;
    #[link_name = "comparator_out"]
    fn sb_comparator_out(x: i32, y: i32, z: i32, v: i32) -> i32;
    #[link_name = "te_get"]
    fn sb_te_get(x: i32, y: i32, z: i32, p: u32, cap: u32) -> i32;
    #[link_name = "te_set"]
    fn sb_te_set(x: i32, y: i32, z: i32, p: u32, n: u32) -> i32;
    #[link_name = "te_sync"]
    fn sb_te_sync(x: i32, y: i32, z: i32, p: u32, n: u32) -> i32;
    #[link_name = "sound"]
    fn sb_sound(x: f32, y: f32, z: f32, np: u32, nl: u32, vol: f32, pitch: f32) -> i32;
    #[link_name = "particle"]
    fn sb_particle(id: i32, x: f32, y: f32, z: f32, dx: f32, dy: f32, dz: f32, speed: f32, count: i32) -> i32;
    #[link_name = "drop_item"]
    fn sb_drop_item(x: f32, y: f32, z: f32, item: i32, count: i32, meta: i32) -> i32;
    #[link_name = "break_block"]
    fn sb_break_block(x: i32, y: i32, z: i32, drop: i32) -> i32;
    #[link_name = "entity"]
    fn sb_entity(eid: i32, p: u32) -> i32;
    #[link_name = "rand"]
    fn sb_rand(n: i32) -> i32;
    #[link_name = "time"]
    fn sb_time() -> i64;
    #[link_name = "num"]
    fn sb_num(p: u32, n: u32) -> i32;
}

/// 그 칸 상태 raw (불러오지 않은 칸 None)
pub fn get(x: i32, y: i32, z: i32) -> Option<u16> {
    let r = unsafe { sb_get(x, y, z) };
    (r >= 0).then_some(r as u16)
}
/// 블록 바꾸기 (정품 setBlockState 3 — 이웃 알림). 정품 표나 살아 있는 v5 블록의 상태만
pub fn set(x: i32, y: i32, z: i32, state: u16) -> bool {
    unsafe { sb_set(x, y, z, state as i32) == 0 }
}
/// 블록 바꾸기, 이웃에 안 알림 (정품 setBlockState 2 — 레드스톤 램프 켜고 끄기가 이것)
pub fn set_quiet(x: i32, y: i32, z: i32, state: u16) -> bool {
    unsafe { sb_set_quiet(x, y, z, state as i32) == 0 }
}
/// 그 칸 지금 블록에 예약 틱 (delay 틱 뒤, prio 작을수록 먼저 −3..3). 같은 (칸, 블록)이 이미 있으면 안 겹친다
pub fn schedule(x: i32, y: i32, z: i32, delay: u32, prio: i32) -> bool {
    unsafe { sb_schedule(x, y, z, delay as i32, prio) == 0 }
}
/// 정품 isBlockPowered (여섯 면 중 어디서든 전력)
pub fn powered(x: i32, y: i32, z: i32) -> bool {
    unsafe { sb_powered(x, y, z) == 1 }
}
/// 정품 isBlockIndirectlyGettingPowered (여섯 면 전력 최대 0..15)
pub fn power_in(x: i32, y: i32, z: i32) -> u8 {
    unsafe { sb_power_in(x, y, z) }.clamp(0, 15) as u8
}
/// 정품 getRedstonePower(pos.offset(side), side): `side` 쪽 칸이 이 칸으로 내는 전력
pub fn side_power(x: i32, y: i32, z: i32, side: u8) -> u8 {
    unsafe { sb_side_power(x, y, z, side as i32) }.clamp(0, 15) as u8
}
/// 이 칸(정의 `"power_source": true`)이 낼 전력: `mask` 비트 k 면 그 면 쪽 칸으로 weak(약)·strong(강). 나머지 면 0
pub fn power_out(x: i32, y: i32, z: i32, weak: u8, strong: u8, mask: u8) -> bool {
    unsafe { sb_power_out(x, y, z, weak as i32, strong as i32, mask as i32) == 0 }
}
/// 비교기가 읽을 값 0..15 (정의 `"comparator": true`)
pub fn comparator_out(x: i32, y: i32, z: i32, v: u8) -> bool {
    unsafe { sb_comparator_out(x, y, z, v as i32) == 0 }
}
/// 타일 서버 바이트 읽기 → 전체 길이 (없으면 None)
pub fn te_get(x: i32, y: i32, z: i32, out: &mut [u8]) -> Option<usize> {
    let r = unsafe { sb_te_get(x, y, z, out.as_mut_ptr() as u32, out.len() as u32) };
    (r >= 0).then_some(r as usize)
}
/// 타일 서버 바이트 쓰기 (64 KiB 까지, 청크와 같이 저장)
pub fn te_set(x: i32, y: i32, z: i32, data: &[u8]) -> bool {
    unsafe { sb_te_set(x, y, z, data.as_ptr() as u32, data.len() as u32) == 0 }
}
/// 클라에 보낼 바이트 (30 KiB 까지) — 지금 보고 있는 클라에 바로, 청크를 새로 받는 클라엔 청크와 같이
pub fn te_sync(x: i32, y: i32, z: i32, data: &[u8]) -> bool {
    unsafe { sb_te_sync(x, y, z, data.as_ptr() as u32, data.len() as u32) == 0 }
}
/// 정품 소리 이름 (`random.click` 등)
pub fn sound(x: f32, y: f32, z: f32, name: &str, vol: f32, pitch: f32) -> bool {
    unsafe { sb_sound(x, y, z, name.as_ptr() as u32, name.len() as u32, vol, pitch) == 0 }
}
/// 정품 입자 번호(EnumParticleTypes 0..41, 36..38 제외)
pub fn particle(id: i32, x: f32, y: f32, z: f32, dx: f32, dy: f32, dz: f32, speed: f32, count: i32) -> bool {
    unsafe { sb_particle(id, x, y, z, dx, dy, dz, speed, count) == 0 }
}
/// 아이템 떨구기 (정품 아이템 id 또는 v5 블록 번호)
pub fn drop_item(x: f32, y: f32, z: f32, item: i32, count: u8, meta: i16) -> bool {
    unsafe { sb_drop_item(x, y, z, item, count as i32, meta as i32) == 0 }
}
/// 블록 부수기 (부서짐 효과·떨굼). 못 부수는 블록(기반암 등)은 false
pub fn break_block(x: i32, y: i32, z: i32, drop: bool) -> bool {
    unsafe { sb_break_block(x, y, z, drop as i32) == 0 }
}
/// 엔티티 (종류 1 플레이어 2 몹 3 아이템 등, 위치)
pub fn entity(eid: i32) -> Option<(i32, f64, f64, f64)> {
    let mut b = [0u8; 32];
    if unsafe { sb_entity(eid, b.as_mut_ptr() as u32) } != 0 {
        return None;
    }
    let f = |o: usize| f64::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3], b[o + 4], b[o + 5], b[o + 6], b[o + 7]]);
    Some((i32::from_le_bytes([b[0], b[1], b[2], b[3]]), f(8), f(16), f(24)))
}
/// 세계 난수 0..n
pub fn rand(n: i32) -> i32 {
    unsafe { sb_rand(n) }
}
/// 세계 나이 (틱, 정품 WorldInfo Time — 매 틱 1씩 늘고 `/time`·doDaylightCycle 과 무관). 모드의 틱 시계는 이것으로
pub fn time() -> i64 {
    unsafe { sb_time() }
}
/// 이 모드 블록 이름 → 이 세계 번호
pub fn num(name: &str) -> Option<u16> {
    let r = unsafe { sb_num(name.as_ptr() as u32, name.len() as u32) };
    (r >= 0).then_some(r as u16)
}
