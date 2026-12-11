//! (v5 5단계) 몹 동작 — 서버 전용 import 모듈 `mc_srv_ent`. docs/lanes/mods-v5.md §14.
//!
//! isrv 는 모드 몹을 정품 몹 코드(피해·죽음·물리·길찾기)로 돌리고, AI 작업 자리에서 [`mc189_mod_v5!`](crate::mc189_mod_v5) 의
//! `ent_hook = 함수` 를 부른다 (정의 JSON `hooks` 에 적은 사건만). 여기 함수들은 **훅과 `server_tick` 안에서만** 된다 (밖이면 실패 값).
//! 움직이는 함수는 **이 모드가 등록한 몹**에만 된다. 클라에서 부르면 트랩.
//!
//! 예산·트랩 규칙은 3단계 블록 훅과 같다 (한 틱 연료 예산을 넘기면 그 틱 남은 훅을 건너뛰고, 이어서 넘기면 모드를 내린다).

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_srv_ent"))]
extern "C" {
    #[link_name = "spawn"]
    fn se_spawn(np: u32, nl: u32, x: f64, y: f64, z: f64) -> i32;
    #[link_name = "remove"]
    fn se_remove(eid: i32) -> i32;
    #[link_name = "info"]
    fn se_info(eid: i32, p: u32) -> i32;
    #[link_name = "nav_to"]
    fn se_nav_to(eid: i32, x: f64, y: f64, z: f64, speed: f64) -> i32;
    #[link_name = "nav_to_entity"]
    fn se_nav_to_entity(eid: i32, target: i32, speed: f64) -> i32;
    #[link_name = "nav_stop"]
    fn se_nav_stop(eid: i32) -> i32;
    #[link_name = "nav_idle"]
    fn se_nav_idle(eid: i32) -> i32;
    #[link_name = "move_to"]
    fn se_move_to(eid: i32, x: f64, y: f64, z: f64, speed: f64) -> i32;
    #[link_name = "look_at"]
    fn se_look_at(eid: i32, x: f64, y: f64, z: f64, dyaw: f32, dpitch: f32) -> i32;
    #[link_name = "jump"]
    fn se_jump(eid: i32) -> i32;
    #[link_name = "can_see"]
    fn se_can_see(eid: i32, target: i32) -> i32;
    #[link_name = "nearest_player"]
    fn se_nearest_player(eid: i32, range: f64) -> i32;
    #[link_name = "target"]
    fn se_target(eid: i32) -> i32;
    #[link_name = "set_target"]
    fn se_set_target(eid: i32, target: i32) -> i32;
    #[link_name = "attack"]
    fn se_attack(eid: i32, target: i32) -> i32;
    #[link_name = "swing"]
    fn se_swing(eid: i32) -> i32;
    #[link_name = "data_get"]
    fn se_data_get(eid: i32, p: u32, cap: u32) -> i32;
    #[link_name = "data_set"]
    fn se_data_set(eid: i32, p: u32, n: u32) -> i32;
    #[link_name = "heal"]
    fn se_heal(eid: i32, amount: f32) -> i32;
    #[link_name = "random_pos"]
    fn se_random_pos(eid: i32, xz: i32, y: i32, p: u32) -> i32;
}

/// 훅 사건 번호 (정의 JSON `hooks` 이름은 괄호 안)
pub mod ev {
    /// 몹 틱마다 (`tick`) — 정품 updateEntityActionState 의 AI 작업 자리
    pub const TICK: i32 = 1;
    /// 맞음 (`hurt`) — src·by·amount (알림: 피해는 이미 들어갔다)
    pub const HURT: i32 = 2;
    /// 죽음 (`death`) — src·by. 정의 drops 는 이미 떨어졌다
    pub const DEATH: i32 = 3;
    /// 세계에 처음 들어옴 (`spawn`) — [`spawn`]·/summon. 저장에서 읽을 땐 안 온다
    pub const SPAWN: i32 = 4;
}

/// 피해 원인 (훅 src)
pub mod src {
    pub const OTHER: i32 = 0;
    pub const PLAYER: i32 = 1;
    pub const MOB: i32 = 2;
    pub const ARROW: i32 = 3;
    pub const EXPLOSION: i32 = 4;
    pub const FIRE: i32 = 5;
    pub const LAVA: i32 = 6;
    pub const DROWN: i32 = 7;
    pub const FALL: i32 = 8;
    pub const VOID: i32 = 9;
    pub const MAGIC: i32 = 10;
    pub const WALL: i32 = 11;
}

/// 훅 한 번의 내용
#[derive(Clone, Copy, Debug)]
pub struct Hook {
    pub ev: i32,
    /// 이 모드가 등록한 엔티티 순번 (reg::entity_def 가 돌려준 값)
    pub ent: u32,
    /// 이 몹의 eid
    pub eid: i32,
    pub src: i32,
    /// 때린 쪽 eid (-1 없음)
    pub by: i32,
    pub amount: f32,
}

/// 엔티티 정보 (`info`)
#[derive(Clone, Copy, Debug, Default)]
pub struct Info {
    /// 1 플레이어 2 몹 3 그 밖
    pub kind: i32,
    /// 이 모드 몹이면 엔티티 순번, 아니면 -1
    pub local: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub max_health: f32,
    pub width: f32,
    pub height: f32,
    pub on_ground: bool,
    pub in_water: bool,
    pub alive: bool,
    /// 크리에이티브·관전 (플레이어)
    pub invulnerable: bool,
    pub hurt_time: i32,
}

/// 내 몹 `name`(모드 id 없이) 을 세계에 — eid
pub fn spawn(name: &str, x: f64, y: f64, z: f64) -> Option<i32> {
    let r = unsafe { se_spawn(name.as_ptr() as u32, name.len() as u32, x, y, z) };
    (r >= 0).then_some(r)
}
/// 내 몹 없애기 (setDead — 떨굼 없음)
pub fn remove(eid: i32) -> bool {
    unsafe { se_remove(eid) == 0 }
}
pub fn info(eid: i32) -> Option<Info> {
    let mut b = [0u8; 64];
    if unsafe { se_info(eid, b.as_mut_ptr() as u32) } != 0 {
        return None;
    }
    let i = |o: usize| i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let f = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let d = |o: usize| f64::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3], b[o + 4], b[o + 5], b[o + 6], b[o + 7]]);
    let fl = i(56) as u32;
    Some(Info {
        kind: i(0),
        local: i(4),
        x: d(8),
        y: d(16),
        z: d(24),
        yaw: f(32),
        pitch: f(36),
        health: f(40),
        max_health: f(44),
        width: f(48),
        height: f(52),
        on_ground: fl & 1 != 0,
        in_water: fl & 2 != 0,
        alive: fl & 4 != 0,
        invulnerable: fl & 8 != 0,
        hurt_time: i(60),
    })
}
/// PathNavigate.tryMoveToXYZ — 길을 찾았으면 true (speed = 이동 속도 배수)
pub fn nav_to(eid: i32, x: f64, y: f64, z: f64, speed: f64) -> bool {
    unsafe { se_nav_to(eid, x, y, z, speed) == 1 }
}
/// PathNavigate.tryMoveToEntityLiving
pub fn nav_to_entity(eid: i32, target: i32, speed: f64) -> bool {
    unsafe { se_nav_to_entity(eid, target, speed) == 1 }
}
/// PathNavigate.clearPathEntity
pub fn nav_stop(eid: i32) -> bool {
    unsafe { se_nav_stop(eid) == 0 }
}
/// PathNavigate.noPath — 길이 없거나 끝났으면 true
pub fn nav_idle(eid: i32) -> bool {
    unsafe { se_nav_idle(eid) == 1 }
}
/// EntityMoveHelper.setMoveTo (길찾기 없이 곧장)
pub fn move_to(eid: i32, x: f64, y: f64, z: f64, speed: f64) -> bool {
    unsafe { se_move_to(eid, x, y, z, speed) == 0 }
}
/// EntityLookHelper.setLookPosition
pub fn look_at(eid: i32, x: f64, y: f64, z: f64, dyaw: f32, dpitch: f32) -> bool {
    unsafe { se_look_at(eid, x, y, z, dyaw, dpitch) == 0 }
}
/// EntityJumpHelper.setJumping
pub fn jump(eid: i32) -> bool {
    unsafe { se_jump(eid) == 0 }
}
/// EntitySenses.canSee (틱마다 캐시)
pub fn can_see(eid: i32, target: i32) -> bool {
    unsafe { se_can_see(eid, target) == 1 }
}
/// 가장 가까운 살아 있는 서바이벌 플레이어 (range < 0 = 무한)
pub fn nearest_player(eid: i32, range: f64) -> Option<i32> {
    let r = unsafe { se_nearest_player(eid, range) };
    (r >= 0).then_some(r)
}
pub fn target(eid: i32) -> Option<i32> {
    let r = unsafe { se_target(eid) };
    (r >= 0).then_some(r)
}
/// 정품 setAttackTarget — 내 몹, (engfix) 정품 몹도 (대상은 살아 있는 플레이어·몹)
pub fn set_target(eid: i32, target: Option<i32>) -> bool {
    unsafe { se_set_target(eid, target.unwrap_or(-1)) == 0 }
}
/// attackEntityAsMob (정의 attack 값) — 거리는 부르는 쪽이 본다
pub fn attack(eid: i32, target: i32) -> bool {
    unsafe { se_attack(eid, target) == 0 }
}
/// 팔 휘두르기 동작 (S0B 0)
pub fn swing(eid: i32) -> bool {
    unsafe { se_swing(eid) == 0 }
}
/// 모드 바이트 (몹과 같이 저장, 4 KiB 까지) → 전체 길이. (engfix) 정품 몹(돼지·좀비…)에도 — 내 모드 이름공간
/// (몹 NBT `EkliseModData.<모드id>`, 세계 저장에 남음 · 포지 getPersistentData 자리). 다른 모드의 몹은 None
pub fn data_get(eid: i32, out: &mut [u8]) -> Option<usize> {
    let r = unsafe { se_data_get(eid, out.as_mut_ptr() as u32, out.len() as u32) };
    (r >= 0).then_some(r as usize)
}
/// (engfix) 정품 몹에도 (내 모드 이름공간만, 빈 바이트 = 지움)
pub fn data_set(eid: i32, data: &[u8]) -> bool {
    unsafe { se_data_set(eid, data.as_ptr() as u32, data.len() as u32) == 0 }
}
pub fn heal(eid: i32, amount: f32) -> bool {
    unsafe { se_heal(eid, amount) == 0 }
}
/// RandomPositionGenerator.findRandomTarget (EntityAIWander 가 쓰는 것)
pub fn random_pos(eid: i32, xz: i32, y: i32) -> Option<(f64, f64, f64)> {
    let mut b = [0u8; 24];
    if unsafe { se_random_pos(eid, xz, y, b.as_mut_ptr() as u32) } != 1 {
        return None;
    }
    let d = |o: usize| f64::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3], b[o + 4], b[o + 5], b[o + 6], b[o + 7]]);
    Some((d(0), d(8), d(16)))
}
