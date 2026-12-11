//! ---- mods v6 컨테이너 ---- 상자식 인벤토리 — 서버 전용 import 모듈 `mc_container` (권한 묶음 `container`).
//! docs/lanes/mods-v6-container.md.
//!
//! 블록 정의 JSON 에 `"inventory": {slots, rules, faces, props, hooks, gui …}` 를 적으면 isrv 가 칸을 갖고(청크와 저장),
//! 우클릭(`use` 훅이 0 을 돌려줄 때)에 정품 상자 창을 열고, 호퍼·드로퍼가 정품 규칙으로 넣고 뺀다.
//! 모드 쪽 코드는 [`mc189_mod_v5!`](crate::mc189_mod_v5) 의 `container_hook = 함수` 로 사건(열기·닫기·칸 바뀜·틱)을 받는다.
//!
//! **모드끼리 아이템 옮기기 약속**: 남의 기계에 넣고 뺄 때는 [`insert`]·[`extract`]·[`transfer`] 를 쓴다 — 호스트가 그 컨테이너의
//! 정품/정의 규칙(면별 칸·넣을 수 있는 것·꺼낼 수 있는 것)을 지킨다. 칸을 직접 쓰는 [`set`]·진행값 [`prop`] 은 내 블록만 된다.
//! 여기 함수는 **훅·`server_tick` 안에서만** 서버를 본다 ([`smelt`]·[`fuel`] 은 어디서나). 클라에서 부르면 트랩.

/// 컨테이너 훅 사건 (정의 `inventory.hooks` 이름은 괄호 안)
pub mod ev {
    /// 창을 열었다 (`open`) — a = 플레이어 eid, b = 창 번호
    pub const OPEN: i32 = 1;
    /// 창을 닫았다 (`close`) — a = eid
    pub const CLOSE: i32 = 2;
    /// 칸이 바뀌었다 (`changed`) — a = 칸, b = 까닭 (0 창 클릭, 1 그 밖). 내 [`super::set`] 은 안 온다
    pub const CHANGED: i32 = 3;
    /// 틱마다 (`tick`) — 정품 화로 update 자리
    pub const TICK: i32 = 4;
    /// ---- rtmb 버튼 ---- 창 단추를 눌렀다 (`button`, 정의 `gui.buttons`) — a = 플레이어 eid, b = 단추 id
    pub const BUTTON: i32 = 5;
}

impl Hook {
    /// (sbwengine) 엔티티 상자 사건이면 (키, 붙은 eid). 그때 `blk` = u32::MAX
    pub fn entity(&self) -> Option<(i32, i32)> {
        (self.blk == u32::MAX).then_some((self.x, self.y))
    }
}

/// 면 (그 블록의 어느 면으로 들어가고 나오나). [`NONE`] = 면 없이 모든 칸
pub mod side {
    pub const DOWN: i32 = 0;
    pub const UP: i32 = 1;
    pub const NORTH: i32 = 2;
    pub const SOUTH: i32 = 3;
    pub const WEST: i32 = 4;
    pub const EAST: i32 = 5;
    pub const NONE: i32 = -1;
}

/// 훅 한 번
#[derive(Clone, Copy, Debug)]
pub struct Hook {
    pub ev: i32,
    /// 이 모드의 등록 순번 (블록 훅의 blk 와 같은 값)
    pub blk: u32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub a: i32,
    pub b: i32,
}

/// 클라 창 그리기 한 번 (`container_draw = 함수`): 창 왼쪽 위(GUI 좌표)와 마우스. 블록 자리는 연 블록.
/// [`crate::hud`] 함수로 그린다. 진행값(S31)으로 그리는 막대·글은 정의 `gui.bars`·`texts` 로 — 호스트가 이 호출 앞에 그린다
#[derive(Clone, Copy, Debug)]
pub struct Draw {
    pub blk: u32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub left: i32,
    pub top: i32,
    pub mx: i32,
    pub my: i32,
}

/// 칸 하나
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    pub id: i32,
    pub count: u8,
    pub damage: i32,
    /// NBT 태그가 있다 (마법 부여·이름 등 — [`set`] 은 태그를 못 만든다, 옮길 때는 [`transfer`])
    pub tagged: bool,
}

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_container"))]
extern "C" {
    fn ent_make(key: i32, slots: i32) -> i32;
    fn ent_open(player: i32, key: i32, bound: i32, slots: i32, tp: u32, tl: u32) -> i32;
    fn ent_size(key: i32) -> i32;
    fn ent_get(key: i32, slot: i32, p: u32) -> i32;
    fn ent_set(key: i32, slot: i32, id: i32, count: i32, damage: i32) -> i32;
    fn ent_viewers(key: i32) -> i32;
    fn ent_close(key: i32) -> i32;
    fn ent_close_for(player: i32, key: i32) -> i32;
    fn ent_spill(key: i32, x: i32, y: i32, z: i32) -> i32;
    fn ent_free(key: i32) -> i32;
    fn ent_open_def(player: i32, key: i32, bound: i32, dp: u32, dl: u32, tp: u32, tl: u32) -> i32;
    fn ent_get_item(key: i32, slot: i32, p: u32, cap: u32) -> i32;
    fn ent_set_item(key: i32, slot: i32, p: u32, n: u32) -> i32;
    #[link_name = "size"]
    fn c_size(x: i32, y: i32, z: i32) -> i32;
    #[link_name = "get"]
    fn c_get(x: i32, y: i32, z: i32, slot: i32, p: u32) -> i32;
    #[link_name = "set"]
    fn c_set(x: i32, y: i32, z: i32, slot: i32, id: i32, count: i32, damage: i32) -> i32;
    #[link_name = "prop"]
    fn c_prop(x: i32, y: i32, z: i32, k: i32, v: i32) -> i32;
    #[link_name = "prop_get"]
    fn c_prop_get(x: i32, y: i32, z: i32, k: i32) -> i32;
    #[link_name = "viewers"]
    fn c_viewers(x: i32, y: i32, z: i32) -> i32;
    #[link_name = "insert"]
    fn c_insert(x: i32, y: i32, z: i32, face: i32, id: i32, count: i32, damage: i32, simulate: i32) -> i32;
    #[link_name = "extract"]
    fn c_extract(x: i32, y: i32, z: i32, face: i32, max: i32, simulate: i32, p: u32) -> i32;
    #[link_name = "transfer"]
    fn c_transfer(x1: i32, y1: i32, z1: i32, f1: i32, x2: i32, y2: i32, z2: i32, f2: i32, max: i32) -> i32;
    #[link_name = "smelt"]
    fn c_smelt(id: i32, damage: i32, p: u32) -> i32;
    #[link_name = "fuel"]
    fn c_fuel(id: i32, damage: i32) -> i32;
    #[link_name = "max_stack"]
    fn c_max_stack(id: i32) -> i32;
}

fn decode(b: &[u8; 8]) -> Option<Stack> {
    let id = i16::from_le_bytes([b[0], b[1]]);
    (id >= 0).then(|| Stack { id: id as i32, count: b[2], damage: i16::from_le_bytes([b[4], b[5]]) as i32, tagged: b[3] & 1 != 0 })
}

/// 그 자리 인벤토리 칸 수 (정품 상자·화로·호퍼… 도, 큰 상자는 54). 없으면 None
pub fn size(x: i32, y: i32, z: i32) -> Option<usize> {
    let n = unsafe { c_size(x, y, z) };
    (n >= 0).then_some(n as usize)
}

/// 칸 읽기 (빈칸 None)
pub fn get(x: i32, y: i32, z: i32, slot: usize) -> Option<Stack> {
    let mut b = [0u8; 8];
    if unsafe { c_get(x, y, z, slot as i32, b.as_mut_ptr() as u32) } != 0 {
        return None;
    }
    decode(&b)
}

/// 내 컨테이너 칸 쓰기 (None = 비움). 정의 칸 규칙은 안 본다 (모드가 정함). changed 훅은 안 온다
pub fn set(x: i32, y: i32, z: i32, slot: usize, s: Option<(i32, u8, i32)>) -> bool {
    let (id, n, d) = s.unwrap_or((-1, 0, 0));
    unsafe { c_set(x, y, z, slot as i32, id, n as i32, d) == 0 }
}

/// 창 진행값 k 를 v 로 (연 사람에게 S31 로 간다 — 정품 화로 getField 자리)
pub fn prop(x: i32, y: i32, z: i32, k: u8, v: i16) -> bool {
    unsafe { c_prop(x, y, z, k as i32, v as i32) == 0 }
}

pub fn prop_get(x: i32, y: i32, z: i32, k: u8) -> i32 {
    unsafe { c_prop_get(x, y, z, k as i32) }
}

/// 창을 연 사람 수
pub fn viewers(x: i32, y: i32, z: i32) -> i32 {
    unsafe { c_viewers(x, y, z) }
}

/// 아이템 넣기 (그 컨테이너 규칙 그대로 — 호퍼와 같은 코드). 들어간 개수. `simulate` 면 바꾸지 않고 셈만
pub fn insert(x: i32, y: i32, z: i32, face: i32, id: i32, count: u8, damage: i32, simulate: bool) -> i32 {
    unsafe { c_insert(x, y, z, face, id, count as i32, damage, simulate as i32) }
}

/// 꺼내기: 그 면에서 꺼낼 수 있는 첫 칸(태그 없는 것)에서 max 개까지
pub fn extract(x: i32, y: i32, z: i32, face: i32, max: u8, simulate: bool) -> Option<Stack> {
    let mut b = [0u8; 8];
    let n = unsafe { c_extract(x, y, z, face, max as i32, simulate as i32, b.as_mut_ptr() as u32) };
    if n <= 0 {
        return None;
    }
    decode(&b)
}

/// 옮기기 (태그 그대로): from 의 f1 면 → to 의 f2 면, max 개까지. 옮긴 개수
pub fn transfer(from: (i32, i32, i32), f1: i32, to: (i32, i32, i32), f2: i32, max: u8) -> i32 {
    unsafe { c_transfer(from.0, from.1, from.2, f1, to.0, to.1, to.2, f2, max as i32) }
}

/// 화로 결과 (정품 표 + 모드 화로 조합법)
pub fn smelt(id: i32, damage: i32) -> Option<Stack> {
    let mut b = [0u8; 8];
    if unsafe { c_smelt(id, damage, b.as_mut_ptr() as u32) } != 0 {
        return None;
    }
    decode(&b)
}

/// 아이템 최대 개수 (없는 아이템 None)
pub fn max_stack(id: i32) -> Option<i32> {
    let n = unsafe { c_max_stack(id) };
    (n > 0).then_some(n)
}

/// 연료 틱 (정품 getItemBurnTime + 모드 아이템 fuel). 연료가 아니면 0
pub fn fuel(id: i32, damage: i32) -> i32 {
    unsafe { c_fuel(id, damage) }.max(0)
}

/// (sbwengine) 엔티티(탈것)에 붙은 상자 — 키는 모드가 정한 **안정된 번호**(eid 는 재시작하면 바뀜, 몹 데이터에 적어 둘 것).
/// 칸은 호스트가 갖고 세계와 함께 저장한다 (NBT 그대로). 창은 정품 상자 창 9×N (최대 54). 사건은 `container_hook` 에
/// [`Hook::entity`] = (키, 붙은 eid) 로 온다. 붙은 엔티티가 죽거나 사라지거나 8칸 밖이면 서버가 닫는다 (bound -1 = 거리 검사 없음).
/// 예: `ent::open(player, key, vehicle_eid, 27, "BMP-2")` · 부서질 때 `ent::spill(key, x, y, z); ent::free(key);`
pub mod ent {
    /// 상자 만들기 (있으면 크기 그대로). 새로 만들었으면 true
    pub fn make(key: i32, slots: usize) -> bool {
        unsafe { super::ent_make(key, slots as i32) == 0 }
    }
    /// 플레이어에게 창 열기 (없으면 만든다). 창 번호
    pub fn open(player: i32, key: i32, bound: i32, slots: usize, title: &str) -> Option<i32> {
        let n = unsafe { super::ent_open(player, key, bound, slots as i32, title.as_ptr() as u32, title.len() as u32) };
        (n > 0).then_some(n)
    }
    /// 모드 정의 화면으로 열기 — 54 칸 넘는 상자(최대 6×17 = 102)·원본 그림. `def` 는 블록 `inventory` JSON 꼴:
    /// `{"cols":17,"rows":6,"gui":{"width":320,"height":222,"background":"huge.png","tex_w":328,"tex_h":328,"player":[80,139],
    /// "inventory_label":false,"images":[{"tex":"inv.png","x":72,"y":131,"w":176,"h":90}]}}`. 그림은 내 자원 묶음.
    /// (0.5.2 rtmgaps) 칸 규칙 `rules` 도 쓴다 — 블록 정의와 같은 꼴 `[{"accept":["rtm:item_cargo"],"max":1},…]` (넣을 수 있는 것·칸 최대·집기).
    /// 창 클릭·쉬프트 클릭에 적용 (쉬프트로 넣을 때 칸 최대를 넘는 개수는 가방에 남는다). [`set`]·[`set_item`] 은 규칙을 안 본다. 면·진행값·훅은 못 씀.
    /// 옛 게임 서버는 `rules` 가 있는 정의를 거절해 None (옛 우리 클라는 정의 화면 대신 정품 상자 창)
    /// (rtmgaps2) `"shift_in":[시작, 끝]` — 가방에서 쉬프트 클릭하면 이 칸 범위(끝은 안 들어감)로만 넣는다 (원본 ContainerNPC: 가방 → main 27칸, 갑옷 칸 제외 → `[0,27]`).
    /// 옛 게임 서버는 이 칸을 무시하고 예전 계획대로 넣는다
    /// 우리 클라는 그 화면, 바닐라 클라는 정품 상자 창. 칸 수가 이미 있는 상자와 다르면 None
    pub fn open_def(player: i32, key: i32, bound: i32, def: &str, title: &str) -> Option<i32> {
        let n = unsafe { super::ent_open_def(player, key, bound, def.as_ptr() as u32, def.len() as u32, title.as_ptr() as u32, title.len() as u32) };
        (n > 0).then_some(n)
    }
    pub fn size(key: i32) -> Option<usize> {
        let n = unsafe { super::ent_size(key) };
        (n >= 0).then_some(n as usize)
    }
    pub fn get(key: i32, slot: usize) -> Option<super::Stack> {
        let mut b = [0u8; 8];
        if unsafe { super::ent_get(key, slot as i32, b.as_mut_ptr() as u32) } != 0 {
            return None;
        }
        super::decode(&b)
    }
    /// 칸 쓰기 (None = 비움, NBT 는 없어짐, changed 사건 없음)
    pub fn set(key: i32, slot: usize, s: Option<(i32, u8, i32)>) -> bool {
        let (id, n, d) = s.unwrap_or((-1, 0, 0));
        unsafe { super::ent_set(key, slot as i32, id, n as i32, d) == 0 }
    }
    /// (0.5.2 rtmgaps) 칸 아이템 NBT 통째로 — [`crate::srvdata::slot`] 과 같은 형식 (정품 아이템 NBT `{id,Count,Damage,tag}`, 빈칸 = 빈 Vec).
    /// 화물 짐의 `ModelName` 처럼 태그를 읽을 때. 없는 상자·칸 None. (옛 엔진은 이 import 가 없어 모드 로드가 실패한다 — 새 엔진 전용)
    pub fn get_item(key: i32, slot: usize) -> Option<alloc::vec::Vec<u8>> {
        let mut buf = alloc::vec![0u8; 512];
        loop {
            let n = unsafe { super::ent_get_item(key, slot as i32, buf.as_mut_ptr() as u32, buf.len() as u32) };
            if n < 0 {
                return None;
            }
            if n as usize <= buf.len() {
                buf.truncate(n as usize);
                return Some(buf);
            }
            buf.resize(n as usize, 0);
        }
    }
    /// (0.5.2 rtmgaps) 칸 쓰기 NBT 그대로 (빈 슬라이스 = 비움, 64 KiB 까지) — 태그를 지키며 개수만 바꿀 때. 사건 없음·칸 규칙 안 봄.
    /// (옛 엔진은 이 import 가 없어 모드 로드가 실패한다 — 새 엔진 전용)
    pub fn set_item(key: i32, slot: usize, item: &[u8]) -> bool {
        unsafe { super::ent_set_item(key, slot as i32, item.as_ptr() as u32, item.len() as u32) == 0 }
    }
    pub fn viewers(key: i32) -> i32 {
        unsafe { super::ent_viewers(key) }
    }
    /// 연 사람 모두 닫기 (닫은 수)
    pub fn close(key: i32) -> i32 {
        unsafe { super::ent_close(key) }
    }
    /// (sbwengine 6) 그 사람(`player` = 엔티티 번호, [`crate::srvdata::player_list`] 값)이 이 상자 창을 열었으면 **그 사람만** 닫는다.
    /// 1 = 닫음 · 0 = 그 사람은 이 상자를 안 보고 있음 · -1 = 없는 사람·없는 상자.
    /// 원본 `AbstractVehicleContainerMenu.stillValid` (탈것 살아 있음 && `canReach(탈것, 3.0)`) 가 사람마다 false 일 때처럼 멀어진 사람만 닫을 때.
    /// (옛 엔진은 이 함수가 없어 모드 로드가 실패한다 — 새 엔진 전용)
    /// ```ignore
    /// for &p in srvdata::player_list().iter() {
    ///     if too_far(p, vehicle) { ent::close_for(p, KEY); }   // 다른 사람 창은 그대로
    /// }
    /// ```
    pub fn close_for(player: i32, key: i32) -> i32 {
        unsafe { super::ent_close_for(player, key) }
    }
    /// 내용물을 그 블록 자리에 떨구고 비움 (떨군 묶음 수)
    pub fn spill(key: i32, x: i32, y: i32, z: i32) -> i32 {
        unsafe { super::ent_spill(key, x, y, z) }
    }
    /// 상자 지우기 (창 닫힘, 내용물 없어짐)
    pub fn free(key: i32) -> bool {
        unsafe { super::ent_free(key) == 0 }
    }
}
