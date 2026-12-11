//! ---- mods v6 서버 ---- 이벤트 버스 — import 모듈 `mc_srv_event` (묶음 `server`). docs/lanes/mods-v6-server.md §2.
//!
//! [`subscribe`] 로 종류·단계를 고르면 isrv 가 [`mc189_mod_v5!`](crate::mc189_mod_v5) 의 `event = 함수` 를 부른다
//! (`fn(&Event) -> bool`, true = 막기 — [`cancel`] 과 같다). PRE 는 막기·고치기가 되고, POST 는 일어난 뒤 알림이다.
//! 모드 사이 순서: priority 작은 것 먼저, 같으면 모드 id 사전순. 한 모드가 막아도 다음 모드는 그 사건을 받는다
//! (`Event::cancelled` 로 보임 — 풀 수도 있다). 숫자 칸 뜻은 [`kind`] 쪽 설명.

use alloc::string::String;
use alloc::vec::Vec;

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_srv_event"))]
extern "C" {
    #[link_name = "subscribe"]
    fn ev_subscribe(k: i32, phases: i32, prio: i32) -> i32;
    #[link_name = "unsubscribe"]
    fn ev_unsubscribe(k: i32) -> i32;
    #[link_name = "get"]
    fn ev_get(p: u32, cap: u32) -> i32;
    #[link_name = "cancel"]
    fn ev_cancel(on: i32) -> i32;
    #[link_name = "set_num"]
    fn ev_set_num(k: i32, v: f64) -> i32;
    #[link_name = "set_data"]
    fn ev_set_data(p: u32, n: u32) -> i32;
    #[link_name = "set_list"]
    fn ev_set_list(p: u32, count: u32) -> i32;
    #[link_name = "suggest"]
    fn ev_suggest(p: u32, n: u32) -> i32;
}

pub const PRE: i32 = 1;
pub const POST: i32 = 2;

/// 사건 종류. `nums` 칸은 [] 안 순서. ✎ = PRE 에서 고칠 수 있는 칸
pub mod kind {
    /// [eid] data=이름 (POST 만)
    pub const JOIN: i32 = 1;
    /// [eid] data=이름 (POST 만)
    pub const QUIT: i32 = 2;
    /// [eid] data=글 ✎
    pub const CHAT: i32 = 3;
    /// [eid] data=명령 줄 (`/` 없이). 막으면 아무 일도 없다 (정품·모드 명령 모두)
    pub const COMMAND: i32 = 4;
    /// [eid, fx,fy,fz, tx,ty,tz, yaw, pitch] — 1/256 칸² 또는 10° 넘을 때만
    pub const MOVE: i32 = 5;
    /// [eid, x,y,z, face, 든 id, count, damage, 든 칸]
    pub const INTERACT_BLOCK: i32 = 6;
    /// [eid, target, action(0 쓰기 1 때리기 2 쓰기-자리)]
    pub const INTERACT_ENTITY: i32 = 7;
    /// [eid, x,y,z, state]
    pub const BLOCK_BREAK: i32 = 8;
    /// [eid, x,y,z, 놓을 state, 누른 면 쪽 dx,dy,dz]
    pub const BLOCK_PLACE: i32 = 9;
    /// [eid, 1 플레이어/2 몹, src, by, amount ✎, (POST) 맞은 뒤 체력]
    pub const ENTITY_DAMAGE: i32 = 10;
    /// [eid, 1/2, x,y,z] data=종류 (POST 만)
    pub const ENTITY_DEATH: i32 = 11;
    /// [eid, x,y,z] data=종류
    pub const ENTITY_SPAWN: i32 = 12;
    /// [eid, 든 칸, id, count, damage]
    pub const ITEM_USE: i32 = 13;
    /// [eid, id, count, damage, 통째(1)]
    pub const ITEM_DROP: i32 = 14;
    /// [eid, 아이템 eid, id, count, damage]
    pub const ITEM_PICKUP: i32 = 15;
    /// [eid, window, slot, button, mode, action]
    pub const INV_CLICK: i32 = 16;
    /// [cx, cz, 새로 만듦(1)] (POST 만)
    pub const CHUNK_LOAD: i32 = 17;
    /// [cx, cz] — 정품 populate(꾸미기) 뒤 (POST 만)
    pub const CHUNK_POPULATE: i32 = 18;
    /// [틱] (POST 만)
    pub const TICK_START: i32 = 19;
    /// [틱] (POST 만)
    pub const TICK_END: i32 = 20;
    /// [화살 eid, 쏜 eid, 맞은 eid(-1), bx,by,bz, 1 엔티티/2 블록]
    pub const PROJECTILE_HIT: i32 = 21;
    /// [주인 eid(TNT=점화자), x,y,z, size, 부수기 ✎(0/1), 일으킨 eid] list=부서질 칸 ✎(부분집합)
    pub const EXPLOSION: i32 = 22;
    /// (구독 없이 이 모드에만) [eid, 내 명령 번호] data=인수 줄
    pub const CMD_RUN: i32 = 23;
    /// (구독 없이 이 모드에만) [eid, 내 명령 번호] data=지금까지 친 줄 (`/` 없이, 명령 이름 포함) — [`super::suggest`]
    pub const CMD_COMPLETE: i32 = 24;
    /// (구독 없이 이 모드에만) [eid] data=클라 쪽이 보낸 바이트 (mc_net)
    pub const NET_RECV: i32 = 25;
    /// (구독 없이 클립을 튼 모드에만) [eid, 칸, 사건 시각(초), 종류 0 timeline·1 sound·2 particle] data=사건 이름 — [`crate::animlib::srv::event_of`]
    pub const ANIM_EVENT: i32 = 26;
    /// [flush 0·1] 세계 저장 직전 (POST 만). 여기서 `store` 에 쓴 값은 이번 저장에 같이 들어간다.
    /// 자동 저장(900틱)·`/save-all`·서버 끄기 때 온다. flush=1 은 디스크까지 다 쓰고 끝나는 저장(끄기·`/save-all flush`).
    /// 호스트 0.46.17 까지는 이 종류를 구독하면 -1 (EK-08)
    pub const WORLD_SAVE: i32 = 29;
}

/// 한 사건 (Umbra 가 준 바이트를 푼 것)
#[derive(Clone, Debug, Default)]
pub struct Event {
    pub kind: i32,
    pub phase: i32,
    pub cancellable: bool,
    pub cancelled: bool,
    pub nums: Vec<f64>,
    pub data: Vec<u8>,
    pub list: Vec<(i32, i32, i32)>,
}

impl Event {
    pub fn num(&self, k: usize) -> f64 {
        self.nums.get(k).copied().unwrap_or(0.0)
    }
    pub fn int(&self, k: usize) -> i32 {
        self.num(k) as i32
    }
    pub fn text(&self) -> &str {
        core::str::from_utf8(&self.data).unwrap_or("")
    }
    pub fn is_pre(&self) -> bool {
        self.phase == PRE
    }
    /// 바이트 → 사건 (event.rs Event::encode 꼴)
    pub fn decode(b: &[u8]) -> Option<Event> {
        let u16_ = |o: usize| Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?));
        let u32_ = |o: usize| Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?));
        let kind = u16_(0)? as i32;
        let phase = *b.get(2)? as i32;
        let fl = *b.get(3)?;
        let n = u16_(4)? as usize;
        let mut o = 8;
        let mut nums = Vec::with_capacity(n);
        for _ in 0..n {
            nums.push(f64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?));
            o += 8;
        }
        let dl = u32_(o)? as usize;
        o += 4;
        let data = b.get(o..o + dl)?.to_vec();
        o += dl;
        let lc = u32_(o)? as usize;
        o += 4;
        let mut list = Vec::with_capacity(lc);
        for _ in 0..lc {
            let x = u32_(o)? as i32;
            let y = u32_(o + 4)? as i32;
            let z = u32_(o + 8)? as i32;
            list.push((x, y, z));
            o += 12;
        }
        Some(Event { kind, phase, cancellable: fl & 1 != 0, cancelled: fl & 2 != 0, nums, data, list })
    }
}

/// 구독 (phases = PRE|POST 비트, PRE 가 없는 종류는 POST 만 남음). 같은 종류를 다시 부르면 바꿈
pub fn subscribe(k: i32, phases: i32, priority: i32) -> bool {
    unsafe { ev_subscribe(k, phases, priority) == 0 }
}
pub fn unsubscribe(k: i32) {
    unsafe {
        ev_unsubscribe(k);
    }
}
/// 지금 사건 (매크로가 `event` 함수에 넘겨 준다 — 직접 부를 일은 드물다)
pub fn current() -> Option<Event> {
    let mut buf = alloc::vec![0u8; 512];
    let n = unsafe { ev_get(buf.as_mut_ptr() as u32, buf.len() as u32) };
    if n < 0 {
        return None;
    }
    if n as usize > buf.len() {
        buf.resize(n as usize, 0);
        unsafe { ev_get(buf.as_mut_ptr() as u32, buf.len() as u32) };
    }
    buf.truncate(n as usize);
    Event::decode(&buf)
}
/// 막기 / 풀기 (PRE 만)
pub fn cancel(on: bool) -> bool {
    unsafe { ev_cancel(on as i32) == 0 }
}
/// ✎ 숫자 칸 고치기
pub fn set_num(k: usize, v: f64) -> bool {
    unsafe { ev_set_num(k as i32, v) == 0 }
}
/// ✎ 글 고치기 (CHAT, 256 바이트까지)
pub fn set_text(v: &str) -> bool {
    unsafe { ev_set_data(v.as_ptr() as u32, v.len() as u32) == 0 }
}
/// ✎ 칸 목록 고치기 (EXPLOSION — 주어진 것 중 남길 것만)
pub fn set_list(keep: &[(i32, i32, i32)]) -> bool {
    let mut b: Vec<u8> = Vec::with_capacity(keep.len() * 12);
    for (x, y, z) in keep {
        b.extend_from_slice(&x.to_le_bytes());
        b.extend_from_slice(&y.to_le_bytes());
        b.extend_from_slice(&z.to_le_bytes());
    }
    unsafe { ev_set_list(b.as_ptr() as u32, keep.len() as u32) == 0 }
}
/// 탭 완성 답 (CMD_COMPLETE 안에서만)
pub fn suggest(v: &str) -> bool {
    unsafe { ev_suggest(v.as_ptr() as u32, v.len() as u32) == 0 }
}

/// 내 명령 인수를 빈칸으로 나눔
pub fn args(e: &Event) -> Vec<String> {
    e.text().split(' ').filter(|s| !s.is_empty()).map(String::from).collect()
}
