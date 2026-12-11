//! (v5) 등록 — import 모듈 `mc_reg`. docs/lanes/mods-v5.md §1·§2.
//!
//! `mc_common_init` 안에서만 부를 수 있다 (밖에서는 늘 `None`). 같은 wasm 이 클라와 서버(isrv) 양쪽에서 돌고,
//! **양쪽 등록 결과(순서·종류·이름)가 같아야** 접속된다 — 그래서 등록은 늘 같은 순서로, 조건 없이 부를 것.
//! 이름은 `[a-z0-9_./]{1,64}`, 실제 id 는 `모드id:이름`. 숫자 번호(블록 256..4095, 아이템 4096..31999)는 서버가 세계마다
//! 붙이고 접속 때 알려 준다 — 돌려받는 값은 이 모드 안의 순번(0..)일 뿐이다.
//! 2단계: `block_def(json)` 으로 정적 블록 정의(상태·충돌·선택 상자·단단함·도구·빛·소리·드롭·놓기)를 낸다.
//! JSON 칸은 docs/lanes/mods-v5.md §11 표. 정의 바이트가 등록 해시에 들어가므로 양쪽이 같은 JSON 을 내야 한다.

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_reg"))]
extern "C" {
    #[link_name = "block"]
    fn reg_block(name_ptr: u32, name_len: u32) -> i32;
    #[link_name = "item"]
    fn reg_item(name_ptr: u32, name_len: u32) -> i32;
    #[link_name = "block_def"]
    fn reg_block_def(json_ptr: u32, json_len: u32) -> i32;
    // ---- mods v5 5단계 ----
    #[link_name = "entity_def"]
    fn reg_entity_def(json_ptr: u32, json_len: u32) -> i32;
}

/// (5단계) 몹 하나를 정의 JSON 으로 등록. 번호는 서버가 세계마다 32000..32767 에서 붙인다. 성공하면 이 모드 안의 엔티티 순번.
/// JSON 칸(`name`·`width`·`height`·`health`·`speed`·`attack`·`xp`·소리·`drops`·`hooks` …)은 docs/lanes/mods-v5.md §14 표.
pub fn entity_def(json: &str) -> Option<u32> {
    let r = unsafe { reg_entity_def(json.as_ptr() as u32, json.len() as u32) };
    (r >= 0).then_some(r as u32)
}

/// 블록 하나를 정의 JSON 으로 등록 (2단계). 성공하면 이 모드 안의 순번. JSON 이 틀리면 None (호스트 로그에 까닭)
pub fn block_def(json: &str) -> Option<u32> {
    let r = unsafe { reg_block_def(json.as_ptr() as u32, json.len() as u32) };
    (r >= 0).then_some(r as u32)
}

/// 블록 하나 등록. 성공하면 이 모드 안의 순번
pub fn block(name: &str) -> Option<u32> {
    let r = unsafe { reg_block(name.as_ptr() as u32, name.len() as u32) };
    (r >= 0).then_some(r as u32)
}

/// 아이템 하나 등록. 성공하면 이 모드 안의 순번
pub fn item(name: &str) -> Option<u32> {
    let r = unsafe { reg_item(name.as_ptr() as u32, name.len() as u32) };
    (r >= 0).then_some(r as u32)
}

// ---- mods v5 4단계 ---- 아이템 정의·조합법 (docs/lanes/mods-v5.md §13 표)
#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_reg"))]
extern "C" {
    #[link_name = "item_def"]
    fn reg_item_def(json_ptr: u32, json_len: u32) -> i32;
    #[link_name = "recipe"]
    fn reg_recipe(json_ptr: u32, json_len: u32) -> i32;
}

/// 아이템 하나를 정의 JSON 으로 등록 (4단계: 최대 개수·내구도·도구·음식·훅·땔감·이름·설명). 성공하면 이 모드 안의 순번
pub fn item_def(json: &str) -> Option<u32> {
    let r = unsafe { reg_item_def(json.as_ptr() as u32, json.len() as u32) };
    (r >= 0).then_some(r as u32)
}

/// 조합법 하나 (4단계: `shaped`·`shapeless`·`smelting`, RTM-B: `repair` {tool, material} — 손상 −1). isrv 가 정품 조합·화로 표 **뒤에** 붙인다. 성공하면 조합법 순번
pub fn recipe(json: &str) -> Option<u32> {
    let r = unsafe { reg_recipe(json.as_ptr() as u32, json.len() as u32) };
    (r >= 0).then_some(r as u32)
}

// ---- ctab ---- 크리에이티브 탭 나누기 (docs/lanes/mods-v5.md §16)
#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_reg"))]
extern "C" {
    #[link_name = "creative_tab"]
    fn reg_creative_tab(json_ptr: u32, json_len: u32) -> i32;
}

/// 크리에이티브 탭 하나를 낸다 (`mc_common_init` 안). 안 부르면 isrv 가 모드마다 탭 하나를 자동으로 만든다
/// (이름 = 매니페스트 name, 아이콘 = 첫 아이템, 블록·아이템·엔티티 소환 알 전부, 등록 순서).
///
/// `{"id":"rails","title":"레일","icon":"large_rail_item","items":["marker","large_rail_item"],"hide":["large_rail"]}`
/// - `id` 필수 `[a-z0-9_./]{1,64}`, `title`·`icon` 선택. 이름은 이 모드 등록 이름·`모드id:이름`·`minecraft:이름`, 엔티티 이름은 그 소환 알.
/// - `items` 가 없으면 이 모드에서 다른 탭이 안 가져간 나머지 전부(`hide` 빼고).
/// 등록 해시에 안 들어간다(보이기만). 성공하면 이 모드 안 탭 순번.
pub fn creative_tab(json: &str) -> Option<u32> {
    let r = unsafe { reg_creative_tab(json.as_ptr() as u32, json.len() as u32) };
    (r >= 0).then_some(r as u32)
}

// ---- itemalias ---- 옛 아이템 이름 별칭 (SDK 0.5.2 에 더한 import — docs/sdk/abi.md)
#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_reg"))]
extern "C" {
    #[link_name = "item_alias"]
    fn reg_item_alias(json_ptr: u32, json_len: u32) -> i32;
}

/// 옛 아이템 이름 별칭 하나 (`mc_common_init` 안). 서버(isrv)가 세계·플레이어 데이터를 읽을 때 저장된 옛 이름을 새 이름으로 바꾸고
/// damage 를 덮는다 (상자·화로·호퍼·모드 컨테이너·떨어진 아이템·액자·갑옷 거치대·플레이어 인벤토리·엔더상자). NBT 는 그대로.
///
/// `{"from":"insulator","to":"installed_object","damage":3}`
/// - `from` 은 이 모드 이름공간만 (`이름` 또는 `모드id:이름`). 아직 등록돼 있어도 별칭이 이긴다.
/// - `to` 는 `이름`(이 모드)·`모드id:이름`·`minecraft:이름`. `damage` 를 빼면 저장된 damage 그대로.
/// - 자기 자신·사슬(to 가 다른 별칭의 from)은 거절. 등록 해시에 안 들어간다(클라는 검사만).
///
/// 이 함수를 부르는 모드는 이 import 가 없는 옛 게임·옛 서버에서 로드되지 않는다. 성공하면 이 모드 안 별칭 순번.
pub fn item_alias(json: &str) -> Option<u32> {
    let r = unsafe { reg_item_alias(json.as_ptr() as u32, json.len() as u32) };
    (r >= 0).then_some(r as u32)
}
