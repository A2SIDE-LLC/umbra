//! ---- mods v6 서버 ---- 서버 상태 읽기·쓰기 — import 모듈 `mc_srv_data` (묶음 `server`). docs/lanes/mods-v6-server.md §1.
//!
//! **훅·`server_tick`·`event` 안에서만** 된다 (밖이면 실패 값). 클라에서 부르면 트랩.
//! 쓰기는 되도록 정품 명령 길(/tp·/entitydata·/blockdata·/effect·/replaceitem·/summon·/time·/weather·/gamerule·/scoreboard·/op)
//! 을 콘솔(op 4)로 돌려 정품과 같은 결과를 낸다. 아이템·타일·엔티티 자료는 **이진 NBT (루트 이름 "")** 바이트다.

use alloc::string::String;
use alloc::vec::Vec;

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_srv_data"))]
extern "C" {
    fn block(x: i32, y: i32, z: i32) -> i32;
    fn set_block(x: i32, y: i32, z: i32, state: i32, notify: i32) -> i32;
    fn tile_get(x: i32, y: i32, z: i32, p: u32, cap: u32) -> i32;
    fn tile_merge(x: i32, y: i32, z: i32, p: u32, n: u32) -> i32;
    fn near(x: f64, y: f64, z: f64, r: f64, mask: i32, p: u32, cap: u32) -> i32;
    fn info(eid: i32, p: u32) -> i32;
    fn type_name(eid: i32, p: u32, cap: u32) -> i32;
    fn nbt_get(eid: i32, p: u32, cap: u32) -> i32;
    fn nbt_merge(eid: i32, p: u32, n: u32) -> i32;
    fn spawn(np: u32, nl: u32, x: f64, y: f64, z: f64, tp: u32, tl: u32) -> i32;
    fn remove(eid: i32) -> i32;
    fn teleport(eid: i32, x: f64, y: f64, z: f64, yaw: f32, pitch: f32) -> i32;
    fn motion(eid: i32, mx: f64, my: f64, mz: f64) -> i32;
    fn damage(eid: i32, amount: f32, src: i32, by: i32) -> i32;
    fn heal(eid: i32, amount: f32) -> i32;
    fn effect(eid: i32, id: i32, secs: i32, amp: i32, hide: i32) -> i32;
    fn effect_ticks(eid: i32, id: i32, ticks: i32, amp: i32, hide: i32) -> i32;
    #[link_name = "effects"]
    fn effects_raw(eid: i32, p: u32, cap: u32) -> i32;
    fn set_name(eid: i32, p: u32, n: u32) -> i32;
    fn equip_get(eid: i32, slot: i32, p: u32, cap: u32) -> i32;
    fn equip_set(eid: i32, slot: i32, p: u32, n: u32) -> i32;
    fn players(p: u32, cap: u32) -> i32;
    fn name(eid: i32, p: u32, cap: u32) -> i32;
    fn by_name(p: u32, n: u32) -> i32;
    fn player(eid: i32, p: u32) -> i32;
    fn slot_get(eid: i32, slot: i32, p: u32, cap: u32) -> i32;
    fn slot_set(eid: i32, slot: i32, p: u32, n: u32) -> i32;
    fn xp_add(eid: i32, points: i32, levels: i32) -> i32;
    fn food(eid: i32, food: i32, sat: f32) -> i32;
    fn gamemode(eid: i32, mode: i32) -> i32;
    fn chat(eid: i32, p: u32, n: u32) -> i32;
    fn actionbar(eid: i32, p: u32, n: u32) -> i32;
    fn title(eid: i32, action: i32, p: u32, n: u32) -> i32;
    fn title_times(eid: i32, fade_in: i32, stay: i32, fade_out: i32) -> i32;
    fn score(op: u32, ol: u32, np: u32, nl: u32, value: i32, mode: i32) -> i32;
    fn team(tp: u32, tl: u32, np: u32, nl: u32, join: i32) -> i32;
    fn team_get(eid: i32, p: u32, cap: u32) -> i32;
    fn team_same(a: i32, b: i32) -> i32;
    fn op_level(eid: i32) -> i32;
    fn op_set(eid: i32, on: i32) -> i32;
    fn pdata_get(eid: i32, p: u32, cap: u32) -> i32;
    fn pdata_set(eid: i32, p: u32, n: u32) -> i32;
    fn ench_register(p: u32, n: u32, max: i32) -> i32;
    fn ench_add(eid: i32, slot: i32, p: u32, n: u32, lvl: i32) -> i32;
    fn ench_level(eid: i32, slot: i32, p: u32, n: u32) -> i32;
    fn time() -> i64;
    fn time_set(t: i64) -> i32;
    #[link_name = "weather"]
    fn weather_set(kind: i32, ticks: i32) -> i32;
    // ---- engfix ----
    fn weather_get(p: u32) -> i32;
    fn hurt_resist_reset(eid: i32) -> i32;
    fn fire_set(eid: i32, ticks: i32) -> i32;
    fn fall_set(eid: i32, d: f32) -> i32;
    fn absorb_get(eid: i32) -> f32;
    fn absorb_set(eid: i32, v: f32) -> i32;
    // ---- eng3 ----
    fn pos_lease(eid: i32, x: f64, y: f64, z: f64, r: f32) -> i32;
    fn gamerule(np: u32, nl: u32, p: u32, cap: u32) -> i32;
    fn gamerule_set(np: u32, nl: u32, vp: u32, vl: u32) -> i32;
    fn spawn_get(p: u32) -> i32;
    fn spawn_set(x: i32, y: i32, z: i32) -> i32;
    fn explode(x: f64, y: f64, z: f64, power: f32, grief: i32) -> i32;
    fn sound(eid: i32, np: u32, nl: u32, x: f64, y: f64, z: f64, vol: f32, pitch: f32) -> i32;
    fn particle(eid: i32, id: i32, x: f32, y: f32, z: f32, dx: f32, dy: f32, dz: f32, speed: f32, count: i32, long: i32) -> i32;
    fn cmd_register(p: u32, n: u32, perm: i32) -> i32;
    fn exec(p: u32, n: u32, op: u32, cap: u32) -> i32;
}

fn s(v: &str) -> (u32, u32) {
    (v.as_ptr() as u32, v.len() as u32)
}
fn b(v: &[u8]) -> (u32, u32) {
    (v.as_ptr() as u32, v.len() as u32)
}
fn ok0(r: i32) -> bool {
    r == 0
}
/// 「전체 길이」를 돌려주는 import 를 두 번 불러 다 읽기 (-1 = 없음)
fn read(first: usize, f: impl Fn(u32, u32) -> i32) -> Option<Vec<u8>> {
    let mut buf = alloc::vec![0u8; first.max(1)];
    let n = f(buf.as_mut_ptr() as u32, buf.len() as u32);
    if n < 0 {
        return None;
    }
    if n as usize > buf.len() {
        buf.resize(n as usize, 0);
        if f(buf.as_mut_ptr() as u32, buf.len() as u32) < 0 {
            return None;
        }
    }
    buf.truncate(n as usize);
    Some(buf)
}
fn text(v: Option<Vec<u8>>) -> Option<String> {
    v.and_then(|v| String::from_utf8(v).ok())
}

// ------------------------------------------------------------------ 블록
/// 블록 state (id << 4 | meta), 안 읽힌 칸 -1
pub fn block_at(x: i32, y: i32, z: i32) -> i32 {
    unsafe { block(x, y, z) }
}
/// 블록 놓기 (정품 adm.a(cj, alz, 3) setBlockState — notify 면 이웃 갱신·S23 모두)
pub fn set_block_at(x: i32, y: i32, z: i32, state: u16, notify: bool) -> bool {
    ok0(unsafe { set_block(x, y, z, state as i32, notify as i32) })
}
/// 타일 엔티티 NBT (없으면 None)
pub fn tile(x: i32, y: i32, z_: i32) -> Option<Vec<u8>> {
    read(512, |p, c| unsafe { tile_get(x, y, z_, p, c) })
}
/// /blockdata — 키를 덮어쓴다
pub fn tile_set(x: i32, y: i32, z_: i32, nbt: &[u8]) -> bool {
    let (p, n) = b(nbt);
    ok0(unsafe { tile_merge(x, y, z_, p, n) })
}

// ------------------------------------------------------------------ 엔티티
/// [`near_entities`] mask
pub mod mask {
    pub const PLAYER: i32 = 1;
    pub const MOB: i32 = 2;
    pub const OTHER: i32 = 4;
    pub const ALL: i32 = 7;
}
/// 반지름 r (512 까지) 안 eid, 가까운 순 (최대 256)
pub fn near_entities(x: f64, y: f64, z_: f64, r: f64, mask: i32) -> Vec<i32> {
    let mut v = alloc::vec![0i32; 256];
    let n = unsafe { near(x, y, z_, r, mask, v.as_mut_ptr() as u32, 256) };
    v.truncate(n.clamp(0, 256) as usize);
    v
}
/// 엔티티 정보 (96 바이트 표의 앞부분)
#[derive(Clone, Copy, Debug, Default)]
pub struct Info {
    /// 1 플레이어 2 몹 3 아이템 4 그 밖
    pub kind: i32,
    pub on_ground: bool,
    pub alive: bool,
    /// 크리에이티브·관전 (플레이어)
    pub invulnerable: bool,
    pub sneaking: bool,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub mx: f64,
    pub my: f64,
    pub mz: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub max_health: f32,
    pub width: f32,
    pub height: f32,
    pub hurt_time: i32,
    pub fire: i32,
}
pub fn entity(eid: i32) -> Option<Info> {
    let mut o = [0u8; 96];
    if unsafe { info(eid, o.as_mut_ptr() as u32) } != 0 {
        return None;
    }
    let i = |a: usize| i32::from_le_bytes(o[a..a + 4].try_into().unwrap());
    let f = |a: usize| f32::from_le_bytes(o[a..a + 4].try_into().unwrap());
    let d = |a: usize| f64::from_le_bytes(o[a..a + 8].try_into().unwrap());
    let fl = i(4);
    Some(Info {
        kind: i(0),
        on_ground: fl & 1 != 0,
        alive: fl & 2 != 0,
        invulnerable: fl & 4 != 0,
        sneaking: fl & 8 != 0,
        x: d(8),
        y: d(16),
        z: d(24),
        mx: d(32),
        my: d(40),
        mz: d(48),
        yaw: f(56),
        pitch: f(60),
        health: f(64),
        max_health: f(68),
        width: f(72),
        height: f(76),
        hurt_time: i(80),
        fire: i(84),
    })
}
/// 정품 EntityList 이름 ("Player"·"Zombie"·"Item"…), v5 몹은 `모드id:이름`
pub fn entity_type(eid: i32) -> Option<String> {
    text(read(64, |p, c| unsafe { type_name(eid, p, c) }))
}
/// 엔티티 NBT (정품 writeToNBT)
pub fn entity_nbt(eid: i32) -> Option<Vec<u8>> {
    read(2048, |p, c| unsafe { nbt_get(eid, p, c) })
}
/// /entitydata — 키를 덮어쓴다 (플레이어는 정품처럼 거절)
pub fn entity_nbt_merge(eid: i32, nbt: &[u8]) -> bool {
    let (p, n) = b(nbt);
    ok0(unsafe { nbt_merge(eid, p, n) })
}
/// /summon 이름 x y z {nbt} — 새 eid (모르면 0)
pub fn summon(kind: &str, x: f64, y: f64, z_: f64, nbt: &[u8]) -> Option<i32> {
    let (a, l) = s(kind);
    let (tp, tl) = b(nbt);
    let r = unsafe { spawn(a, l, x, y, z_, tp, tl) };
    (r >= 0).then_some(r)
}
/// setDead (플레이어 안 됨). (eng4) 화살·경험치 구슬도 (예전엔 false) — PROJECTILE_HIT 사건 안에서 그 화살을 지우면 맞힘·이동 없이 끝
pub fn kill_silent(eid: i32) -> bool {
    ok0(unsafe { remove(eid) })
}
/// /tp
pub fn teleport_to(eid: i32, x: f64, y: f64, z_: f64, yaw: f32, pitch: f32) -> bool {
    ok0(unsafe { teleport(eid, x, y, z_, yaw, pitch) })
}
/// setVelocity (플레이어 S12) — 플레이어·몹·(engfix) 떨어진 아이템·떨어지는 블록·경험치 구슬·화살 (구슬·화살은 near OTHER·entity_type "XPOrb"/"Arrow" 로 찾는다)
pub fn set_motion(eid: i32, mx: f64, my: f64, mz: f64) -> bool {
    ok0(unsafe { motion(eid, mx, my, mz) })
}
/// (engfix) 무적 시간 지우기 — 정품 `hurtResistantTime = 0` (1.20 `invulnerableTime = 0`). 바로 다음 [`hurt`] 가 무적에 안 막힌다. 플레이어·몹
pub fn reset_hurt_resist(eid: i32) -> bool {
    ok0(unsafe { hurt_resist_reset(eid) })
}
/// (engfix) 불 남은 틱을 그대로 쓴다 — 정품 `Entity.fire` (NBT `Fire`, 1.20 `setRemainingFireTicks`). 0 = 끄기, 음수 = 불 저항 대기.
/// 플레이어·몹·떨어진 아이템·(eng3) 화살 — 불붙은 화살은 맞은 대상을 5초 태운다(정품 EntityArrow). 1.20 `setSecondsOnFire(s)` 는 「지금보다 길 때만 s×20」 이니 [`entity`]`.fire` 와 견줘서 부른다
pub fn set_fire_ticks(eid: i32, ticks: i32) -> bool {
    ok0(unsafe { fire_set(eid, ticks) })
}
/// (engfix) 낙하 거리 쓰기 — 정품 `fallDistance` (0 = 1.20 `resetFallDistance`). 0..1024 로 자름. 플레이어·몹
pub fn set_fall_distance(eid: i32, d: f32) -> bool {
    ok0(unsafe { fall_set(eid, d) })
}
/// (engfix) 플레이어 흡수 체력(노란 하트) — 정품 `getAbsorptionAmount`. 플레이어가 아니면 None
pub fn absorption(eid: i32) -> Option<f32> {
    let v = unsafe { absorb_get(eid) };
    (v >= 0.0).then_some(v)
}
/// (engfix) 플레이어 흡수 체력 쓰기 — 정품 `setAbsorptionAmount` (음수 = 0, 2048 까지). 더하기는 `absorption(eid)` 에 더해서 쓴다
pub fn set_absorption(eid: i32, v: f32) -> bool {
    ok0(unsafe { absorb_set(eid, v) })
}
/// (eng3) 그 플레이어 클라에 「가운데 (x, y, z)·반지름 `r` 공 안에서는 클라 모드가 제 몸 자리를 정해도 된다」 를 연다 (r ≤ 0 = 닫음, 4 까지).
/// 클라 쪽은 [`crate::ctl::set_pos`] — 열린 공 밖이거나 허락이 없으면 엔진이 거절한다. 삼각대 거치·궤도 좌석처럼 서버가 매 틱 당기면
/// 한 틱 늦게 떨리는 것 (원본 SBW DeployedWeaponHandler clientTick applyOrbit) 대신. 내릴 때 r = 0 으로 꼭 닫는다.
/// 클라는 끊김·리스폰·차원 이동 때 스스로 닫는다. 서버의 정품 이동 검사는 그대로다. 플레이어가 아니면 false
pub fn allow_client_pos(player: i32, x: f64, y: f64, z_: f64, r: f32) -> bool {
    ok0(unsafe { pos_lease(player, x, y, z_, r) })
}
/// 정품 attackEntityFrom — 들어갔으면 true. src 는 [`crate::srvent::src`] 번호, by 는 때린 eid (-1)
pub fn hurt(eid: i32, amount: f32, src: i32, by: i32) -> bool {
    unsafe { damage(eid, amount, src, by) == 1 }
}
/// heal (최대 체력까지)
pub fn heal_entity(eid: i32, amount: f32) -> bool {
    ok0(unsafe { heal(eid, amount) })
}
/// /effect (secs 0 = 지우기)
pub fn potion(eid: i32, id: i32, secs: i32, amp: i32, hide_particles: bool) -> bool {
    ok0(unsafe { effect(eid, id, secs, amp, hide_particles as i32) })
}
/// (sbwengine 7) 물약 효과를 **틱**으로 준다 — 정품 `PotionEffect(id, duration 틱, amplifier)` 그대로 (20 틱 = 1 초).
/// [`potion`] 은 `/effect` 처럼 초 단위라 30 틱(1.5 초) 같은 원본 값을 못 준다. `ticks` 0 = 그 효과 지우기 (그 효과가 없으면 false).
/// 플레이어·몹 모두, 같은 효과가 이미 있으면 정품 `PotionEffect.combine` (세기가 크거나, 같고 더 길면 바꿈). `amp` 0 = I.
/// (옛 엔진은 이 함수가 없어 모드 로드가 실패한다 — 새 엔진 전용)
/// ```ignore
/// srvdata::potion_ticks(eid, 15, 30, 0, true);   // 원본 BLU-43: 실명 30 틱, 입자 숨김
/// srvdata::potion_ticks(eid, 2, 600, 2, true);   // 구속 III 600 틱
/// ```
pub fn potion_ticks(eid: i32, id: i32, ticks: i32, amp: i32, hide_particles: bool) -> bool {
    ok0(unsafe { effect_ticks(eid, id, ticks, amp, hide_particles as i32) })
}
/// (sbwengine 8차) [`effects`] 의 효과 하나 — 정품 PotionEffect 그대로.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effect {
    /// 정품 물약 id (1 신속 … 15 실명 … 23 포화)
    pub id: i32,
    /// 남은 시간 (틱, 20 = 1 초) — 정품 PotionEffect.duration
    pub ticks: i32,
    /// 세기 (0 = I, 1 = II …) — 정품 amplifier
    pub amp: i32,
    /// 신호기 효과 (정품 isAmbient)
    pub ambient: bool,
    /// 입자 보임 (정품 showParticles)
    pub particles: bool,
}

/// (sbwengine 8차) 걸린 물약 효과 목록 (id 순). 정품 `EntityLivingBase.getActivePotionEffects` — 플레이어·몹 다.
/// 산 것(플레이어·몹)이 아니거나 없는 eid 면 `None`, 효과가 없으면 빈 목록.
/// 남은 틱은 이번 서버 틱 시점 값이라, [`potion_ticks`] 로 30 틱을 준 바로 뒤에 읽으면 30.
/// ```ignore
/// // BLU-43 실명이 아직 걸려 있나 · 남은 틱
/// let left = srvdata::effects(eid).unwrap_or_default().iter().find(|e| e.id == 15).map(|e| e.ticks);
/// ```
pub fn effects(eid: i32) -> Option<Vec<Effect>> {
    let b = read(16 * 8, |p, c| unsafe { effects_raw(eid, p, c) })?;
    let i = |k: usize| i32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]]);
    Some(
        (0..b.len() / 16)
            .map(|n| {
                let o = n * 16;
                let f = i(o + 12);
                Effect { id: i(o), ticks: i(o + 4), amp: i(o + 8), ambient: f & 1 != 0, particles: f & 2 != 0 }
            })
            .collect(),
    )
}

/// 이름표 (빈 글 = 지우기)
pub fn custom_name(eid: i32, v: &str) -> bool {
    let (p, n) = s(v);
    ok0(unsafe { set_name(eid, p, n) })
}
/// 장비 0 손 1 발 2 다리 3 가슴 4 머리 — 아이템 NBT, 빈칸 Some(빈)
pub fn equipment(eid: i32, slot: i32) -> Option<Vec<u8>> {
    read(256, |p, c| unsafe { equip_get(eid, slot, p, c) })
}
/// /replaceitem entity (빈 바이트 = 비우기)
pub fn set_equipment(eid: i32, slot: i32, item: &[u8]) -> bool {
    let (p, n) = b(item);
    ok0(unsafe { equip_set(eid, slot, p, n) })
}

// ------------------------------------------------------------------ 플레이어
/// 이 차원 플레이어 eid
pub fn player_list() -> Vec<i32> {
    let mut v = alloc::vec![0i32; 256];
    let n = unsafe { players(v.as_mut_ptr() as u32, 256) };
    v.truncate(n.clamp(0, 256) as usize);
    v
}
pub fn player_name(eid: i32) -> Option<String> {
    text(read(16, |p, c| unsafe { name(eid, p, c) }))
}
pub fn player_by_name(n: &str) -> Option<i32> {
    let (p, l) = s(n);
    let r = unsafe { by_name(p, l) };
    (r >= 0).then_some(r)
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Player {
    pub health: f32,
    pub food: i32,
    pub saturation: f32,
    pub level: i32,
    pub xp_bar: f32,
    pub xp_total: i32,
    pub gamemode: i32,
    pub held: i32,
    /// -1 = op 아님
    pub op: i32,
    pub dim: i32,
}
pub fn player_info(eid: i32) -> Option<Player> {
    let mut o = [0u8; 48];
    if unsafe { player(eid, o.as_mut_ptr() as u32) } != 0 {
        return None;
    }
    let i = |a: usize| i32::from_le_bytes(o[a..a + 4].try_into().unwrap());
    let f = |a: usize| f32::from_le_bytes(o[a..a + 4].try_into().unwrap());
    Some(Player { health: f(0), food: i(4), saturation: f(8), level: i(12), xp_bar: f(16), xp_total: i(20), gamemode: i(24), held: i(28), op: i(32), dim: i(36) })
}
/// 창 0 칸 (1..44, -1 든 칸) 아이템 NBT (빈칸 = 빈 Vec)
pub fn slot(eid: i32, slot: i32) -> Option<Vec<u8>> {
    read(256, |p, c| unsafe { slot_get(eid, slot, p, c) })
}
pub fn set_slot(eid: i32, slot: i32, item: &[u8]) -> bool {
    let (p, n) = b(item);
    ok0(unsafe { slot_set(eid, slot, p, n) })
}
/// /xp
pub fn add_xp(eid: i32, points: i32, levels: i32) -> bool {
    ok0(unsafe { xp_add(eid, points, levels) })
}
pub fn set_food(eid: i32, f: i32, sat: f32) -> bool {
    ok0(unsafe { food(eid, f, sat) })
}
pub fn set_gamemode(eid: i32, mode: i32) -> bool {
    ok0(unsafe { gamemode(eid, mode) })
}
/// 채팅 JSON (eid -1 = 모두)
pub fn tell_json(eid: i32, json: &str) -> bool {
    let (p, n) = s(json);
    ok0(unsafe { chat(eid, p, n) })
}
/// 평문 채팅 (JSON 으로 감싸 보냄)
pub fn tell(eid: i32, msg: &str) -> bool {
    tell_json(eid, &text_json(msg))
}
/// 평문 → `{"text":"…"}` (따옴표·역빗금·제어 문자 이스케이프)
pub fn text_json(msg: &str) -> String {
    let mut o = String::from("{\"text\":\"");
    for ch in msg.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&alloc::format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push_str("\"}");
    o
}
pub fn action_bar(eid: i32, msg: &str) -> bool {
    let (p, n) = s(msg);
    ok0(unsafe { actionbar(eid, p, n) })
}
/// action 0 제목 1 부제 (JSON) · 3 지우기 4 처음으로
pub fn show_title(eid: i32, action: i32, json: &str) -> bool {
    let (p, n) = s(json);
    ok0(unsafe { title(eid, action, p, n) })
}
pub fn set_title_times(eid: i32, fade_in: i32, stay: i32, fade_out: i32) -> bool {
    ok0(unsafe { title_times(eid, fade_in, stay, fade_out) })
}
/// 점수 넣기
pub fn score_set(objective: &str, who: &str, v: i32) -> bool {
    let ((op, ol), (np, nl)) = (s(objective), s(who));
    unsafe { score(op, ol, np, nl, v, 0) >= 0 }
}
pub fn score_add(objective: &str, who: &str, v: i32) -> bool {
    let ((op, ol), (np, nl)) = (s(objective), s(who));
    unsafe { score(op, ol, np, nl, v, 1) >= 0 }
}
pub fn score_get(objective: &str, who: &str) -> Option<i32> {
    let ((op, ol), (np, nl)) = (s(objective), s(who));
    let r = unsafe { score(op, ol, np, nl, 0, 2) };
    (r >= 0).then_some(r)
}
/// /scoreboard teams join|leave
pub fn team_join(team_name: &str, who: &str, join: bool) -> bool {
    let ((tp, tl), (np, nl)) = (s(team_name), s(who));
    ok0(unsafe { team(tp, tl, np, nl, join as i32) })
}
/// (sbwengine 11) 그 엔티티의 정품 팀 이름 — 정품 `Entity.getTeam()` (플레이어 = 이름, 다른 산 것 = UUID 로 찾음). 팀 없음·없는 엔티티 = None
pub fn team_of(eid: i32) -> Option<String> {
    text(read(32, |p, c| unsafe { team_get(eid, p, c) }))
}
/// (sbwengine 11) 두 엔티티가 같은 팀인가 — 정품 `Entity.isOnSameTeam` (1.20 `isAlliedTo`, SBW SeekTool.IS_FRIENDLY).
/// 한쪽이라도 팀이 없으면 false, 없는 엔티티면 None
pub fn same_team(a: i32, b: i32) -> Option<bool> {
    match unsafe { team_same(a, b) } {
        r if r < 0 => None,
        r => Some(r == 1),
    }
}
/// op 단계 (-1 = 아님)
pub fn op(eid: i32) -> i32 {
    unsafe { op_level(eid) }
}
/// /op · /deop
pub fn set_op(eid: i32, on: bool) -> bool {
    ok0(unsafe { op_set(eid, on as i32) })
}
/// 이 모드가 플레이어에 남긴 바이트 (playerdata 에 저장됨, 16 KiB 까지)
pub fn player_data(eid: i32) -> Option<Vec<u8>> {
    read(256, |p, c| unsafe { pdata_get(eid, p, c) })
}
pub fn set_player_data(eid: i32, v: &[u8]) -> bool {
    let (p, n) = b(v);
    ok0(unsafe { pdata_set(eid, p, n) })
}

// ------------------------------------------------------------------ 마법 부여
/// 모드 마법 부여 등록 (넘기는 것은 `이름` — isrv 가 `모드id:` 를 앞에 붙인다. 사건·아이템에서는 `모드id:이름`)
pub fn register_enchant(full_name: &str, max_level: i32) -> bool {
    let (p, n) = s(full_name);
    unsafe { ench_register(p, n, max_level) >= 0 }
}
/// 칸(-1 든 칸)의 아이템에 붙이기 — `minecraft:sharpness`·`모드id:이름`
pub fn enchant(eid: i32, slot: i32, name_: &str, level: i32) -> bool {
    let (p, n) = s(name_);
    ok0(unsafe { ench_add(eid, slot, p, n, level) })
}
/// 단계 (없으면 0, 잘못이면 -1). 몹은 slot = 장비 번호
pub fn enchant_level(eid: i32, slot: i32, name_: &str) -> i32 {
    let (p, n) = s(name_);
    unsafe { ench_level(eid, slot, p, n) }
}

// ------------------------------------------------------------------ 세계
/// 하루 시각 (정품 WorldInfo DayTime — `/time` 가 바꾸고, doDaylightCycle false 면 멈춘다. 0 에 멈춘 세계도 흔하다).
/// 쿨타임·「방금 ~했나」 같은 틱 시계로 쓰지 말 것 — 늘 1씩 느는 세계 나이는 [`crate::srvblock::time`].
/// (superb_warfare 가 이것을 시계로 써서 하루 시각 0 에 멈춘 세계에서 모든 블록 부수기를 막았다 — isrv tests/dig_survival.rs)
pub fn world_time() -> i64 {
    unsafe { time() }
}
pub fn set_world_time(t: i64) -> bool {
    ok0(unsafe { time_set(t) })
}
/// 0 맑음 1 비 2 천둥, 틱
pub fn set_weather(kind: i32, ticks: i32) -> bool {
    ok0(unsafe { weather_set(kind, ticks) })
}
/// (engfix) 비·천둥 세기 `(rain, thunder)` 0..1 — 정품 `World.getRainStrength(1)`·`getThunderStrength(1)` (천둥 = 천둥 세기 × 비 세기).
/// 정품 `isRaining` = rain > 0.2, `isThundering` = thunder > 0.9. 정품 `skylightSubtracted` 의 비·천둥 몫이 이 값이다. 훅 밖이면 (0, 0)
pub fn weather() -> (f32, f32) {
    let mut o = [0f32; 2];
    if unsafe { weather_get(o.as_mut_ptr() as u32) } != 0 {
        return (0.0, 0.0);
    }
    (o[0], o[1])
}
pub fn game_rule(n: &str) -> Option<String> {
    let (np, nl) = s(n);
    text(read(16, |p, c| unsafe { gamerule(np, nl, p, c) }))
}
pub fn set_game_rule(n: &str, v: &str) -> bool {
    let ((np, nl), (vp, vl)) = (s(n), s(v));
    ok0(unsafe { gamerule_set(np, nl, vp, vl) })
}
pub fn world_spawn() -> Option<(i32, i32, i32)> {
    let mut o = [0i32; 3];
    (unsafe { spawn_get(o.as_mut_ptr() as u32) } == 0).then_some((o[0], o[1], o[2]))
}
pub fn set_world_spawn(x: i32, y: i32, z_: i32) -> bool {
    ok0(unsafe { spawn_set(x, y, z_) })
}
/// newExplosion (주인 없음)
pub fn explosion(x: f64, y: f64, z_: f64, power: f32, grief: bool) -> bool {
    ok0(unsafe { explode(x, y, z_, power, grief as i32) })
}
/// 소리 (eid -1 = 근처 모두)
pub fn play_sound(eid: i32, sound_name: &str, x: f64, y: f64, z_: f64, vol: f32, pitch: f32) -> bool {
    let (p, n) = s(sound_name);
    ok0(unsafe { sound(eid, p, n, x, y, z_, vol, pitch) })
}
/// S2A 입자 (eid -1 = 근처 모두)
#[allow(clippy::too_many_arguments)]
pub fn particles(eid: i32, id: i32, x: f32, y: f32, z_: f32, dx: f32, dy: f32, dz: f32, speed: f32, count: i32, long: bool) -> bool {
    ok0(unsafe { particle(eid, id, x, y, z_, dx, dy, dz, speed, count, long as i32) })
}

// ------------------------------------------------------------------ 명령
/// `/이름` 등록 (perm = op 단계 0..4) — 실행은 [`crate::srvevent::kind::CMD_RUN`], 탭 완성은 `CMD_COMPLETE` 사건으로 온다
pub fn register_command(n: &str, perm: i32) -> Option<i32> {
    let (p, l) = s(n);
    let r = unsafe { cmd_register(p, l, perm) };
    (r >= 0).then_some(r)
}
/// 정품 명령 하나를 콘솔(op 4)로 — Ok(출력)/Err(출력)
pub fn run_command(line: &str) -> Result<String, String> {
    let (p, n) = s(line);
    let mut buf = alloc::vec![0u8; 32 << 10];
    let r = unsafe { exec(p, n, buf.as_mut_ptr() as u32, buf.len() as u32) };
    if r == -1 {
        return Err(String::new());
    }
    let (good, len) = if r >= 0 { (true, r as usize) } else { (false, (-r - 2) as usize) };
    buf.truncate(len.min(32 << 10));
    let t = String::from_utf8(buf).unwrap_or_default();
    if good {
        Ok(t)
    } else {
        Err(t)
    }
}
