//! (v5 4단계) 아이템 동작 — 서버 전용 import 모듈 `mc_srv_item`. docs/lanes/mods-v5.md §13.
//!
//! isrv 가 아이템 정의 JSON 의 `hooks` 에 적은 사건마다 [`mc189_mod_v5!`](crate::mc189_mod_v5) 의 `item_hook = 함수` 를 부른다
//! (정품 Item.onItemRightClick·hitEntity·onItemUse 자리). 여기 함수와 [`crate::srvblock`] 함수는 **그 훅과 `server_tick` 안에서만**
//! 서버를 본다. 클라에서 부르면 트랩.

/// 훅 사건 번호 (정의 JSON `hooks` 이름은 괄호 안)
pub mod ev {
    /// onItemRightClick 허공 우클릭 (`use`). 1 을 돌려주면 정품 쓰기(먹기·막기 등)를 안 한다
    pub const USE: i32 = 1;
    /// hitEntity 엔티티를 때린 뒤 (`hit_entity`) — target = 맞은 eid. 정품 도구 닳기는 이 훅 뒤
    pub const HIT_ENTITY: i32 = 2;
    /// onItemUse 블록에 우클릭 (`use_on_block`) — x·y·z = 누른 칸, face = 누른 면. 1 이면 처리함(블록 놓기 안 함)
    pub const USE_ON_BLOCK: i32 = 3;
    /// ---- RTM-B ---- onUsingTick (`using`) — 정의 `"using":{"action":"bow","duration":N,"needs_durability":bool}` 로
    /// 쓰는 중(당기는 중)이면 서버 틱마다. c = 줄이기 전 남은 틱 (N, N-1 … 1). 1 다음에 끝 (S1A 9)
    pub const USING: i32 = 4;
}

/// 훅 한 번의 내용
#[derive(Clone, Copy, Debug)]
pub struct Hook {
    pub ev: i32,
    /// 이 모드가 등록한 순번 (reg::item_def 가 돌려준 값)
    pub item: u32,
    /// 쓴 플레이어 eid
    pub eid: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// use_on_block = 누른 면, hit_entity = 맞은 eid, using = 남은 틱
    pub c: i32,
    /// 든 아이템 손상값
    pub damage: i32,
}

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_srv_item"))]
extern "C" {
    #[link_name = "held"]
    fn si_held(eid: i32, p: u32) -> i32;
    #[link_name = "damage_held"]
    fn si_damage_held(eid: i32, n: i32) -> i32;
    #[link_name = "consume_held"]
    fn si_consume_held(eid: i32, n: i32) -> i32;
    #[link_name = "give"]
    fn si_give(eid: i32, item: i32, count: i32, meta: i32) -> i32;
    #[link_name = "num"]
    fn si_num(p: u32, n: u32) -> i32;
}

/// 플레이어가 든 것 (아이템 번호, 개수, 손상값). 빈손이면 None
pub fn held(eid: i32) -> Option<(i32, u8, i32)> {
    let mut b = [0u8; 8];
    if unsafe { si_held(eid, b.as_mut_ptr() as u32) } != 0 {
        return None;
    }
    let id = i16::from_le_bytes([b[0], b[1]]);
    (id >= 0).then(|| (id as i32, b[2], i16::from_le_bytes([b[4], b[5]]) as i32))
}

/// 든 것을 n 만큼 닳게 (정품 damageItem — 창작은 안 닳음, 내구성 마법부여). 부서졌으면 true
pub fn damage_held(eid: i32, n: i32) -> bool {
    unsafe { si_damage_held(eid, n) == 1 }
}

/// 든 것을 n 개 줄인다 (창작은 그대로). 남은 개수
pub fn consume_held(eid: i32, n: i32) -> i32 {
    unsafe { si_consume_held(eid, n) }
}

/// 아이템 주기 (못 넣으면 발밑에 떨굼)
pub fn give(eid: i32, item: i32, count: u8, meta: i32) -> bool {
    unsafe { si_give(eid, item, count as i32, meta) == 0 }
}

/// 내 아이템 이름 → 이 세계 번호 (세계마다 다르다)
pub fn num(name: &str) -> Option<i32> {
    let r = unsafe { si_num(name.as_ptr() as u32, name.len() as u32) };
    (r >= 0).then_some(r)
}
