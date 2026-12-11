//! mods v5 (docs/lanes/mods-v5.md) — 같은 wasm 모드가 클라(mc189)와 서버(isrv) 양쪽에서 돈다.
//!
//! 이 모듈은 **양쪽이 함께 쓰는** 부분이다 (클라는 `mc189_isrv::v5` 로 가져다 쓴다):
//! - 매니페스트(`mc189-mod` 섹션)의 v5 칸 `side`·`requires`·`id_hint` 읽기
//! - 등록 결과(`mc_common_init` 이 부른 `mc_reg.*`)와 그 해시
//! - 세계 번호표(`level.dat` `Gesshoku.Registry`, [`table`])
//! - 접속 절차 메시지(`gesshoku:reg`·`gesshoku:modfetch`, [`wire`])
//!
//! 서버 쪽 wasmtime 실행기는 [`run`](feature `mods`), 서버 연결은 [`srv`].
//! v5 모드가 하나도 없는 서버·세계에서는 이 모듈이 아무것도 바꾸지 않는다 (add-only).

pub mod block;
// ---- regfix ---- 마감에 끊긴 호출 세기 · 마지막 호스트 호출 남기기
pub mod cut;
#[cfg(feature = "mods")]
pub mod hosttrace;
pub mod table;
pub mod wire;
#[cfg(feature = "mods")]
pub mod run;
pub mod srv;
pub mod logic;
#[cfg(feature = "mods")]
pub mod srvblock;
// ---- mods v5 4단계 ---- 아이템·조합법·화로 (v5/item.rs), 아이템 훅 import (v5/srvitem.rs)
pub mod item;
#[cfg(feature = "mods")]
pub mod srvitem;
#[cfg(all(test, feature = "mods"))]
mod item_tests;
#[cfg(all(test, feature = "mods"))]
mod logic_tests;
#[doc(hidden)]
pub mod testkit;
// ---- mods v5 5단계 ---- 몹 (운반 엔티티·훅·저장)
pub mod ent;
#[cfg(feature = "mods")]
pub mod srvent;
#[cfg(all(test, feature = "mods"))]
mod ent_tests;
// ---- mods v6 서버 ---- 이벤트 버스·서버 상태 import·모드 패킷 (docs/lanes/mods-v6-server.md)
pub mod event;
// ---- eng3 ---- 클라 자리 허락 (서버 모드 → 클라 mc.pos_set)
pub mod poslease;
#[cfg(feature = "mods")]
pub mod srvdata;
#[cfg(feature = "mods")]
pub mod srvevent;
#[cfg(all(test, feature = "mods"))]
mod v6_tests;
// ---- engfix ---- SBW 포팅 엔진 대기 (모드 블록 폭발 저항·피스톤 반응·폭발 주인·정품 몹 대상·산 것 상태 sd 함수)
#[cfg(all(test, feature = "mods"))]
mod engfix_tests;
// ---- eng3 ---- SBW 포팅 엔진 기능 (걸이 엔티티·클라 자리 허락·조합 훅·불화살)
#[cfg(all(test, feature = "mods"))]
mod eng3_tests;
// ---- eng4 ---- SBW 포팅 엔진 기능 (아이템 하위 종류·TNT 불화살·화살 사건 값·화살 지우기·XPOrb Health)
#[cfg(all(test, feature = "mods"))]
mod eng4_tests;
// ---- mods v6 컨테이너 ---- 상자식 인벤토리 정의(양쪽)·창/호퍼 연결·import mc_container·mc_store
pub mod inv;
// ---- ctab ---- 크리에이티브 탭 (모드 등록 → gesshoku:content TabDefs) · 소환 알
pub mod ctab;
pub mod store;
// ---- sbwengine ---- 엔티티에 붙은 모드 상자 (mc_container.ent_*)
pub mod entinv;
#[cfg(all(test, feature = "mods"))]
mod entinv_tests;
#[cfg(feature = "mods")]
pub mod container;
#[cfg(all(test, feature = "mods"))]
mod container_tests;

use std::collections::BTreeMap;

/// v5 모드의 `mc_abi()`
pub const ABI_V5: u32 = 5;
/// 접속 절차 채널 (등록표·모드 목록)
pub const CH_REG: &str = "gesshoku:reg";
/// 서명 없는 모드 받기 채널
pub const CH_FETCH: &str = "gesshoku:modfetch";
/// 매니페스트 커스텀 섹션 (v1~v4 와 같은 섹션, 칸만 더함)
pub const SECTION: &str = "mc189-mod";

/// v5 블록 번호 범위 (프로토콜 47 청크 칸 = id<<4|meta, id 0..4095). 정품 0..197, 빈자리 198..255 는 안 씀
pub const BLOCK_MIN: u16 = 256;
pub const BLOCK_MAX: u16 = 4095;
/// v5 아이템 번호 범위 (정품 아이템 id i16 의 빈 범위)
pub const ITEM_MIN: u16 = 4096;
pub const ITEM_MAX: u16 = 31999;
// ---- mods v5 5단계 ---- 엔티티 번호 범위 (번호표에만 쓰인다 — 프로토콜에는 운반 엔티티로 나간다, docs/lanes/mods-v5.md §14)
pub const ENT_MIN: u16 = 32000;
pub const ENT_MAX: u16 = 32767;

/// 등록 import 모듈 (양쪽, `mc_common_init` 안에서만)
pub const MOD_REG: &str = "mc_reg";
/// 서버 전용 import 모듈 (isrv 만 링크, 클라에서 부르면 트랩)
pub const MOD_SRV: &str = "mc_srv";
/// `mc_reg` 함수 이름 (시그니처는 모두 (i32 ptr, i32 len) -> i32)
pub const REG_IMPORTS: &[&str] = &["block", "item", "block_def", /* ---- mods v5 4단계 ---- */ "item_def", "recipe", /* ---- mods v5 5단계 ---- */ "entity_def", /* ---- ctab ---- */ "creative_tab", /* ---- itemalias ---- */ "item_alias"];
/// `mc_srv` 함수 이름
pub const SRV_IMPORTS: &[&str] = &["log", "file_read", "file_write"];
/// 3단계 서버 전용 블록 동작 import 모듈 (isrv 만, 클라는 트랩) — v5/srvblock.rs
pub const MOD_SRV_BLOCK: &str = "mc_srv_block";
/// `mc_srv_block` 함수 이름
pub const SRV_BLOCK_IMPORTS: &[&str] = &[
    "get", "set", "set_quiet", "schedule", "powered", "power_in", "side_power", "power_out", "comparator_out", "te_get", "te_set", "te_sync", "sound", "particle", "drop_item", "break_block", "entity", "rand", "time", "num",
];
// ---- mods v5 5단계 ---- 서버 전용 몹 import 모듈 (isrv 만, 클라는 트랩) — v5/srvent.rs
pub const MOD_SRV_ENT: &str = "mc_srv_ent";
/// `mc_srv_ent` 함수 이름
pub const SRV_ENT_IMPORTS: &[&str] = &[
    "spawn", "remove", "info", "nav_to", "nav_to_entity", "nav_stop", "nav_idle", "move_to", "look_at", "jump", "can_see", "nearest_player", "target", "set_target", "attack", "swing", "data_get", "data_set", "heal", "random_pos",
];
/// ---- mods v5 4단계 ---- 서버 전용 아이템 훅 import 모듈 (isrv 만, 클라는 트랩) — v5/srvitem.rs
pub const MOD_SRV_ITEM: &str = "mc_srv_item";
/// `mc_srv_item` 함수 이름
pub const SRV_ITEM_IMPORTS: &[&str] = &["damage_held", "consume_held", "give", "num", "held", /* ---- eng3 ---- */ "craft_slot", "craft_nbt"];
// ---- mods v6 서버 ---- 서버 상태·사건·모드 패킷 (묶음 `server`, docs/lanes/mods-v6-server.md). isrv 만 — 클라는 mc_srv_* 트랩
pub const MOD_SRV_DATA: &str = "mc_srv_data";
pub const SRV_DATA_IMPORTS: &[&str] = &[
    "block", "set_block", "tile_get", "tile_merge", "near", "info", "type_name", "nbt_get", "nbt_merge", "spawn", "remove", "teleport", "motion", "damage", "heal", "effect", /* ---- sbwengine 7 ---- */ "effect_ticks", /* ---- sbwengine 8 ---- */ "effects", "set_name", "equip_get", "equip_set",
    "players", "name", "by_name", "player", "slot_get", "slot_set", "xp_add", "food", "gamemode", "chat", "actionbar", "title", "title_times", "score", "team", /* ---- sbwengine 11 ---- */ "team_get", "team_same", "op_level", "op_set", "pdata_get", "pdata_set",
    "ench_register", "ench_add", "ench_level", "time", "time_set", "weather", "gamerule", "gamerule_set", "spawn_get", "spawn_set", "explode", "sound", "particle", "cmd_register", "exec",
    /* ---- engfix ---- */ "hurt_resist_reset", "fire_set", "fall_set", "absorb_get", "absorb_set", "weather_get",
    /* ---- eng3 ---- */ "pos_lease",
];
pub const MOD_SRV_EVENT: &str = "mc_srv_event";
pub const SRV_EVENT_IMPORTS: &[&str] = &["subscribe", "unsubscribe", "get", "cancel", "cancelled", "set_num", "set_data", "set_list", "suggest"];
/// 모드 패킷 — 서버 쪽 `send_to(eid, ptr, len)`, 클라 쪽 `send(ptr, len)` (반대쪽 함수는 트랩)
pub const MOD_NET: &str = "mc_net";
pub const NET_IMPORTS: &[&str] = &["send_to", "send"];
/// 클라 쪽 `mc_net` 이 들어갈 묶음 이름 (v6a 정책과 맞춘 이름 — 서버 쪽은 `server`)
pub const NET_CLIENT_GROUP: &str = "net";
// ---- mods v6 컨테이너 ---- 서버 전용 컨테이너 모듈 (묶음 `container`, isrv 만 — 클라는 트랩) — v5/container.rs
pub const MOD_CONTAINER: &str = "mc_container";
pub const CONTAINER_IMPORTS: &[&str] = &["size", "get", "set", "prop", "prop_get", "viewers", "insert", "extract", "transfer", "smelt", "fuel", "max_stack", /* ---- sbwengine ---- 엔티티 상자 (v5/entinv.rs) */ "ent_make", "ent_open", "ent_size", "ent_get", "ent_set", "ent_viewers", "ent_close", "ent_spill", "ent_free", "ent_open_def", /* ---- sbwengine 6 ---- */ "ent_close_for", /* ---- rtmgaps ---- 칸 NBT 읽기·쓰기 */ "ent_get_item", "ent_set_item"];
/// 모드마다 키-값 저장소 (묶음 `store`) — isrv 는 세계마다, 클라는 이 컴퓨터에서 모드마다 (v5/store.rs)
pub const MOD_STORE: &str = "mc_store";
pub const STORE_IMPORTS: &[&str] = &["get", "set", "del", "keys", "used", "quota"];

/// 클라 전용 import 모듈 (서버에서는 링크 없음 → 부르면 트랩). v1~v4 의 모든 클라 모듈 (+ 4단계 `mc_item` 아이템 그림)
pub const CLIENT_MODULES: &[&str] = &["mc", "mc_fx", "mc_anim", "mc_render", "mc_caps", "mc_block", "mc_item", /* ---- mods v5 5단계 ---- */ "mc_ent", /* ---- mods v7b ---- 3D 메시 (클라 전용) */ "mc_draw3", /* ---- rtmhud ---- v6 자유 그리기 (클라 전용, rtm 계기판 바늘) */ "mc_ui2"];

/// 매니페스트 `side`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Both,
    Client,
    Server,
}

impl Side {
    pub fn parse(s: &str) -> Result<Side, String> {
        match s {
            "" | "both" => Ok(Side::Both),
            "client" => Ok(Side::Client),
            "server" => Ok(Side::Server),
            o => Err(format!("side `{o}` 를 모른다 (both·client·server)")),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Side::Both => "both",
            Side::Client => "client",
            Side::Server => "server",
        }
    }
    /// 서버(isrv)에서 도나
    pub fn on_server(self) -> bool {
        self != Side::Client
    }
    /// 클라에서 도나
    pub fn on_client(self) -> bool {
        self != Side::Server
    }
}

/// 매니페스트에서 v5 가 읽는 칸 (v1~v4 칸은 클라 meta.rs 가 읽는다)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub side: Side,
    /// 다른 모드 id → 판 범위 (`">=1.0,<2"`, 비거나 `*` 면 아무 판)
    pub requires: BTreeMap<String, String>,
    /// 처음 번호를 붙일 때 바라는 번호 (`이름` → 번호). 비었거나 이미 쓰였으면 무시
    pub id_hint: BTreeMap<String, u16>,
}

/// `[a-z0-9_]{1,32}` (meta.rs valid_id 와 같다)
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// 등록 이름 (모드 id 를 뺀 부분) `[a-z0-9_./]{1,64}`
pub fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 64 && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'/'))
}

pub(crate) fn leb_u32(b: &[u8], pos: &mut usize) -> Option<u32> {
    let mut v: u32 = 0;
    for i in 0..5 {
        let c = *b.get(*pos)?;
        *pos += 1;
        v |= ((c & 0x7F) as u32) << (7 * i);
        if c & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// wasm 섹션 훑기: (id, 내용) — 깨졌으면 Err
pub(crate) fn sections(wasm: &[u8]) -> Result<Vec<(u8, &[u8])>, String> {
    if wasm.len() < 8 || &wasm[0..4] != b"\0asm" {
        return Err("wasm 파일이 아니다".into());
    }
    if wasm[4..8] != [1, 0, 0, 0] {
        return Err("wasm 판이 1 이 아니다 (컴포넌트는 안 받는다)".into());
    }
    let mut out = Vec::new();
    let mut pos = 8;
    while pos < wasm.len() {
        let id = wasm[pos];
        pos += 1;
        let size = leb_u32(wasm, &mut pos).ok_or("섹션 길이가 깨졌다")? as usize;
        let end = pos.checked_add(size).filter(|&e| e <= wasm.len()).ok_or("섹션이 파일 끝을 넘는다")?;
        out.push((id, &wasm[pos..end]));
        pos = end;
    }
    Ok(out)
}

/// 이름이 `name` 인 커스텀 섹션 (첫 번째)
pub fn custom_section<'a>(wasm: &'a [u8], name: &str) -> Result<Option<&'a [u8]>, String> {
    for (id, body) in sections(wasm)? {
        if id != 0 {
            continue;
        }
        let mut p = 0;
        let nlen = leb_u32(body, &mut p).ok_or("커스텀 섹션 이름이 깨졌다")? as usize;
        let nend = p.checked_add(nlen).filter(|&e| e <= body.len()).ok_or("커스텀 섹션 이름이 깨졌다")?;
        if &body[p..nend] == name.as_bytes() {
            return Ok(Some(&body[nend..]));
        }
    }
    Ok(None)
}

/// export 이름들 (섹션 7) — 컴파일 전에 v5 모드인지(`mc_common_init`) 보려고
pub fn export_names(wasm: &[u8]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for (id, body) in sections(wasm)? {
        if id != 7 {
            continue;
        }
        let mut p = 0;
        let n = leb_u32(body, &mut p).ok_or("export 섹션이 깨졌다")?;
        for _ in 0..n {
            let l = leb_u32(body, &mut p).ok_or("export 이름이 깨졌다")? as usize;
            let e = p.checked_add(l).filter(|&e| e <= body.len()).ok_or("export 이름이 깨졌다")?;
            out.push(String::from_utf8_lossy(&body[p..e]).into_owned());
            p = e;
            p += 1; // 종류
            leb_u32(body, &mut p).ok_or("export 번호가 깨졌다")?;
        }
    }
    Ok(out)
}

/// v5 모드인가 (`mc_common_init` export 가 있다). 깨진 파일은 false
pub fn is_v5(wasm: &[u8]) -> bool {
    export_names(wasm).is_ok_and(|e| e.iter().any(|n| n == "mc_common_init"))
}

/// 매니페스트 JSON → v5 칸. v1~v4 매니페스트(칸 없음)도 기본값으로 읽힌다
pub fn manifest_json(body: &[u8]) -> Result<Manifest, String> {
    let v: serde_json::Value = serde_json::from_slice(body).map_err(|e| format!("`{SECTION}` JSON 오류: {e}"))?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let id = s("id");
    if !valid_id(&id) {
        return Err(format!("id `{id}` 가 [a-z0-9_]{{1,32}} 가 아니다"));
    }
    let side = match v.get("side") {
        None | Some(serde_json::Value::Null) => Side::Both,
        Some(serde_json::Value::String(x)) => Side::parse(x)?,
        Some(_) => return Err("side 는 문자열이어야 한다".into()),
    };
    let mut requires = BTreeMap::new();
    match v.get("requires") {
        None | Some(serde_json::Value::Null) => {}
        Some(serde_json::Value::Object(m)) => {
            for (k, r) in m {
                if !valid_id(k) {
                    return Err(format!("requires 의 모드 id `{k}` 가 틀렸다"));
                }
                let r = r.as_str().ok_or("requires 값은 판 범위 문자열이어야 한다")?;
                parse_range(r)?;
                requires.insert(k.clone(), r.to_string());
            }
        }
        // ["a", "b@>=1.0"] 꼴도 받는다
        Some(serde_json::Value::Array(a)) => {
            for x in a {
                let x = x.as_str().ok_or("requires 원소는 문자열이어야 한다")?;
                let (k, r) = x.split_once('@').unwrap_or((x, ""));
                if !valid_id(k) {
                    return Err(format!("requires 의 모드 id `{k}` 가 틀렸다"));
                }
                parse_range(r)?;
                requires.insert(k.to_string(), r.to_string());
            }
        }
        Some(_) => return Err("requires 는 객체(id → 판 범위)나 배열이어야 한다".into()),
    }
    let mut id_hint = BTreeMap::new();
    match v.get("id_hint") {
        None | Some(serde_json::Value::Null) => {}
        Some(serde_json::Value::Object(m)) => {
            for (k, n) in m {
                // ---- mods v5 5단계 ---- 엔티티 번호(32000..32767)까지
                let n = n.as_u64().filter(|&n| (BLOCK_MIN as u64..=ENT_MAX as u64).contains(&n)).ok_or_else(|| format!("id_hint `{k}` 번호가 256..32767 밖이다"))?;
                id_hint.insert(k.clone(), n as u16);
            }
        }
        Some(_) => return Err("id_hint 는 객체(이름 → 번호)여야 한다".into()),
    }
    let mut name = s("name");
    if name.trim().is_empty() {
        name = id.clone();
    }
    Ok(Manifest { id, name, version: s("version"), side, requires, id_hint })
}

/// wasm → v5 매니페스트
pub fn manifest(wasm: &[u8]) -> Result<Manifest, String> {
    let body = custom_section(wasm, SECTION)?.ok_or_else(|| format!("커스텀 섹션 `{SECTION}` 이 없다"))?;
    manifest_json(body)
}

pub fn sha256(b: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(b).into()
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

// ------------------------------------------------------------------ 판 범위

fn ver_parts(v: &str) -> Vec<u64> {
    v.trim().split(['.', '-', '+']).map(|p| p.parse::<u64>().unwrap_or(0)).collect()
}

fn ver_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (x, y) = (ver_parts(a), ver_parts(b));
    let n = x.len().max(y.len());
    for i in 0..n {
        let c = x.get(i).copied().unwrap_or(0).cmp(&y.get(i).copied().unwrap_or(0));
        if c != std::cmp::Ordering::Equal {
            return c;
        }
    }
    std::cmp::Ordering::Equal
}

/// `">=1.0,<2"` → [(연산, 판)]. 빈 문자열·`*` = 아무 판
pub fn parse_range(r: &str) -> Result<Vec<(&'static str, String)>, String> {
    let mut out = Vec::new();
    for part in r.split(',').map(str::trim).filter(|p| !p.is_empty() && *p != "*") {
        let (op, v) = [">=", "<=", ">", "<", "=", "^"]
            .iter()
            .find_map(|op| part.strip_prefix(op).map(|v| (*op, v)))
            .unwrap_or(("=", part));
        let v = v.trim();
        if v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+')) {
            return Err(format!("판 범위 `{r}` 를 못 읽는다"));
        }
        out.push((op, v.to_string()));
    }
    Ok(out)
}

/// 판 `v` 가 범위 `r` 안인가 (`^1.2` = 1.2 이상 2 미만)
pub fn version_ok(v: &str, r: &str) -> bool {
    use std::cmp::Ordering::*;
    let Ok(parts) = parse_range(r) else { return false };
    parts.iter().all(|(op, want)| {
        let c = ver_cmp(v, want);
        match *op {
            ">=" => c != Less,
            "<=" => c != Greater,
            ">" => c == Greater,
            "<" => c == Less,
            "^" => c != Less && ver_parts(v).first() == ver_parts(want).first(),
            _ => c == Equal,
        }
    })
}

/// requires 검사: 빠진 모드·판이 안 맞는 모드를 사람이 읽는 말로 (없으면 None)
pub fn requires_problem(m: &Manifest, present: &BTreeMap<String, String>) -> Option<String> {
    for (id, r) in &m.requires {
        match present.get(id) {
            None => return Some(format!("필요한 모드 `{id}` 가 없다")),
            Some(v) if !version_ok(v, r) => return Some(format!("필요한 모드 `{id}` 판 {v} 가 범위 `{r}` 밖이다")),
            _ => {}
        }
    }
    None
}

// ------------------------------------------------------------------ 등록 결과

/// 등록 종류
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Block = 0,
    Item = 1,
    // ---- mods v5 5단계 ----
    Entity = 2,
}

impl Kind {
    pub fn range(self) -> (u16, u16) {
        match self {
            Kind::Block => (BLOCK_MIN, BLOCK_MAX),
            Kind::Item => (ITEM_MIN, ITEM_MAX),
            Kind::Entity => (ENT_MIN, ENT_MAX),
        }
    }
    /// 번호가 어느 종류 범위인가
    pub fn of_num(n: u16) -> Option<Kind> {
        if (BLOCK_MIN..=BLOCK_MAX).contains(&n) {
            Some(Kind::Block)
        } else if (ITEM_MIN..=ITEM_MAX).contains(&n) {
            Some(Kind::Item)
        } else if (ENT_MIN..=ENT_MAX).contains(&n) {
            Some(Kind::Entity)
        } else {
            None
        }
    }
}

/// 모드 하나의 `mc_common_init` 등록 결과 (부른 순서 그대로)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reg {
    /// (종류, `모드id:이름`)
    pub entries: Vec<(Kind, String)>,
    /// 블록 정의 (블록 등록 순서 그대로 — `block(이름)` 은 [`block::BlockDef::basic`])
    pub blocks: Vec<block::BlockDef>,
    // ---- mods v5 5단계 ---- 엔티티 정의 (등록 순서 그대로)
    pub ents: Vec<ent::EntDef>,
    /// ---- mods v5 4단계 ---- 아이템 정의 (아이템 등록 순서 그대로 — `item(이름)` 은 [`item::ItemDef::basic`])
    pub items: Vec<item::ItemDef>,
    /// ---- mods v5 4단계 ---- 조합법·화로 조합법 (낸 순서 그대로, 이름은 세계마다 번호로)
    pub recipes: Vec<item::RecipeDef>,
    // ---- ctab ---- `mc_reg.creative_tab(json)` 으로 낸 탭 나누기 (없으면 모드마다 탭 하나 자동). 등록 해시에 안 넣는다 (보이기뿐)
    pub tabs: Vec<ctab::TabSpec>,
    // ---- itemalias ---- `mc_reg.item_alias(json)` 로 낸 옛 이름 별칭. 등록 해시에 안 넣는다 (isrv 가 세계를 읽을 때만 쓴다)
    pub aliases: Vec<item::AliasDef>,
}

/// 모드 하나가 등록할 수 있는 수 (블록·아이템 합)
pub const MAX_ENTRIES: usize = 4096;

impl Reg {
    /// `mc_reg.block/item` 한 번. 성공하면 이 모드 안의 순번(0..), 틀린 이름·겹침·초과는 Err
    pub fn add(&mut self, mod_id: &str, kind: Kind, name: &str) -> Result<i32, String> {
        if !valid_name(name) {
            return Err(format!("등록 이름 `{name}` 이 [a-z0-9_./]{{1,64}} 가 아니다"));
        }
        let full = format!("{mod_id}:{name}");
        if self.entries.iter().any(|(_, n)| *n == full) {
            return Err(format!("`{full}` 를 두 번 등록했다"));
        }
        if self.entries.len() >= MAX_ENTRIES {
            return Err(format!("등록이 {MAX_ENTRIES} 개를 넘는다"));
        }
        if kind == Kind::Block {
            self.blocks.push(block::BlockDef::basic(&full));
        }
        // ---- mods v5 4단계 ----
        if kind == Kind::Item {
            self.items.push(item::ItemDef::basic(&full));
        }
        self.entries.push((kind, full));
        Ok(self.entries.len() as i32 - 1)
    }

    /// `mc_reg.block_def(json)` 한 번 (2단계): 정의를 읽어 블록으로 등록. 돌려주는 값은 `add` 와 같다
    pub fn add_def(&mut self, mod_id: &str, json: &[u8]) -> Result<i32, String> {
        let d = block::BlockDef::parse(mod_id, json)?;
        let local = d.name.split_once(':').map(|(_, l)| l.to_string()).unwrap_or_default();
        let n = self.add(mod_id, Kind::Block, &local)?;
        *self.blocks.last_mut().expect("방금 넣은 블록") = d;
        Ok(n)
    }

    // ---- mods v5 5단계 ---- `mc_reg.entity_def(json)`: 엔티티 정의를 읽어 등록. 돌려주는 값은 `add` 와 같다 (이 모드 안 순번)
    pub fn add_ent_def(&mut self, mod_id: &str, json: &[u8]) -> Result<i32, String> {
        let d = ent::EntDef::parse(mod_id, json)?;
        let local = d.name.split_once(':').map(|(_, l)| l.to_string()).unwrap_or_default();
        let n = self.add(mod_id, Kind::Entity, &local)?;
        self.ents.push(d);
        Ok(n)
    }

    pub fn ent(&self, full: &str) -> Option<&ent::EntDef> {
        self.ents.iter().find(|d| d.name == full)
    }

    /// ---- mods v5 4단계 ---- `mc_reg.item_def(json)`: 정의를 읽어 아이템으로 등록. 돌려주는 값은 `add` 와 같다
    pub fn add_item_def(&mut self, mod_id: &str, json: &[u8]) -> Result<i32, String> {
        let d = item::ItemDef::parse(mod_id, json)?;
        let local = d.name.split_once(':').map(|(_, l)| l.to_string()).unwrap_or_default();
        let n = self.add(mod_id, Kind::Item, &local)?;
        *self.items.last_mut().expect("방금 넣은 아이템") = d;
        Ok(n)
    }

    /// ---- mods v5 4단계 ---- `mc_reg.recipe(json)`: 조합법 하나. 돌려주는 값 = 이 모드 안 조합법 순번
    pub fn add_recipe(&mut self, json: &[u8]) -> Result<i32, String> {
        if self.recipes.len() >= item::MAX_RECIPES {
            return Err(format!("조합법이 {} 개를 넘는다", item::MAX_RECIPES));
        }
        self.recipes.push(item::RecipeDef::parse(json)?);
        Ok(self.recipes.len() as i32 - 1)
    }

    // ---- ctab ---- `mc_reg.creative_tab(json)`: 탭 하나. 돌려주는 값 = 이 모드 안 탭 순번
    pub fn add_tab(&mut self, json: &[u8]) -> Result<i32, String> {
        if self.tabs.len() >= ctab::MAX_SPECS {
            return Err(format!("크리에이티브 탭이 {} 개를 넘는다", ctab::MAX_SPECS));
        }
        let t = ctab::TabSpec::parse(json)?;
        if self.tabs.iter().any(|x| x.id == t.id) {
            return Err(format!("크리에이티브 탭 `{}` 를 두 번 냈다", t.id));
        }
        self.tabs.push(t);
        Ok(self.tabs.len() as i32 - 1)
    }

    // ---- itemalias ---- `mc_reg.item_alias(json)`: 옛 이름 별칭 하나. 돌려주는 값 = 이 모드 안 별칭 순번
    pub fn add_item_alias(&mut self, mod_id: &str, json: &[u8]) -> Result<i32, String> {
        if self.aliases.len() >= item::MAX_ALIASES {
            return Err(format!("아이템 별칭이 {} 개를 넘는다", item::MAX_ALIASES));
        }
        let a = item::AliasDef::parse(mod_id, json)?;
        if let Some(e) = item::alias_conflict(&self.aliases, &a) {
            return Err(e);
        }
        self.aliases.push(a);
        Ok(self.aliases.len() as i32 - 1)
    }

    pub fn item(&self, full: &str) -> Option<&item::ItemDef> {
        self.items.iter().find(|d| d.name == full)
    }

    /// 4단계 칸(아이템 정의·조합법)을 쓰나 — 안 쓰면 등록 해시가 1~3단계와 같다
    pub fn has_items_v4(&self) -> bool {
        self.items.iter().any(|d| d.explicit) || !self.recipes.is_empty()
    }

    pub fn block(&self, full: &str) -> Option<&block::BlockDef> {
        self.blocks.iter().find(|d| d.name == full)
    }

    /// 등록 결과 해시 (양쪽이 같아야 한다). sha256("gesshoku-reg-v1" ‖ (종류 u8 ‖ 이름 길이 u16be ‖ 이름)… ‖ "blocks-v2" ‖ (정의 길이 u32be ‖ 정규 바이트)…)
    pub fn hash(&self) -> [u8; 32] {
        use sha2::Digest;
        let mut h = sha2::Sha256::new();
        h.update(b"gesshoku-reg-v1");
        for (k, n) in &self.entries {
            h.update([*k as u8]);
            h.update((n.len() as u16).to_be_bytes());
            h.update(n.as_bytes());
        }
        // 2단계: 블록 정의의 정규 바이트 (충돌·빛·단단함이 다르면 해시가 다르다)
        h.update(b"blocks-v2");
        for d in &self.blocks {
            let c = d.canon();
            h.update((c.len() as u32).to_be_bytes());
            h.update(&c);
        }
        // ---- mods v5 4단계 ---- 아이템 정의·조합법이 있을 때만 (1~3단계 모드 해시 그대로)
        if self.has_items_v4() {
            h.update(b"items-v4");
            for d in &self.items {
                let c = d.canon();
                h.update((c.len() as u32).to_be_bytes());
                h.update(&c);
            }
            h.update(b"recipes-v4");
            for r in &self.recipes {
                let c = r.canon();
                h.update((c.len() as u32).to_be_bytes());
                h.update(&c);
            }
        }
        // ---- mods v5 5단계 ---- 엔티티가 있을 때만 (1~4단계 모드 해시는 그대로). 히트박스·체력 등이 다르면 해시가 다르다
        if !self.ents.is_empty() {
            h.update(b"ents-v5");
            for d in &self.ents {
                let c = d.canon();
                h.update((c.len() as u32).to_be_bytes());
                h.update(&c);
            }
        }
        h.finalize().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 매니페스트_v5_칸() {
        let m = manifest_json(br#"{"id":"ex","version":"1.2.0","side":"server","requires":{"lib":">=1.0,<2"},"id_hint":{"ore":300}}"#).unwrap();
        assert_eq!(m.side, Side::Server);
        assert_eq!(m.requires.get("lib").unwrap(), ">=1.0,<2");
        assert_eq!(m.id_hint.get("ore"), Some(&300));
        // v1~v4 매니페스트 (칸 없음) 는 기본값
        let m = manifest_json(br#"{"id":"old","name":"Old","version":"1","authors":["a"],"caps":[]}"#).unwrap();
        assert_eq!((m.side, m.requires.len(), m.id_hint.len()), (Side::Both, 0, 0));
        assert!(manifest_json(br#"{"id":"x","side":"moon"}"#).is_err());
        assert!(manifest_json(br#"{"id":"x","id_hint":{"a":5}}"#).is_err());
        let m = manifest_json(br#"{"id":"x","requires":["lib","b@^2.1"]}"#).unwrap();
        assert_eq!(m.requires.get("b").unwrap(), "^2.1");
    }

    #[test]
    fn 판_범위() {
        assert!(version_ok("1.5", ">=1.0,<2"));
        assert!(!version_ok("2.0", ">=1.0,<2"));
        assert!(version_ok("9", ""));
        assert!(version_ok("2.3.1", "^2.1"));
        assert!(!version_ok("3.0", "^2.1"));
        assert!(version_ok("1.0.0", "=1.0"));
        let mut have = BTreeMap::new();
        let m = manifest_json(br#"{"id":"x","requires":{"lib":">=1.0"}}"#).unwrap();
        assert!(requires_problem(&m, &have).unwrap().contains("없다"));
        have.insert("lib".to_string(), "0.9".to_string());
        assert!(requires_problem(&m, &have).unwrap().contains("범위"));
        have.insert("lib".to_string(), "1.1".to_string());
        assert!(requires_problem(&m, &have).is_none());
    }

    #[test]
    fn 등록_해시는_순서와_종류를_본다() {
        let mut a = Reg::default();
        assert_eq!(a.add("ex", Kind::Block, "ore").unwrap(), 0);
        assert_eq!(a.add("ex", Kind::Item, "gem").unwrap(), 1);
        assert!(a.add("ex", Kind::Item, "gem").is_err());
        assert!(a.add("ex", Kind::Item, "Bad").is_err());
        let mut b = Reg::default();
        b.add("ex", Kind::Item, "gem").unwrap();
        b.add("ex", Kind::Block, "ore").unwrap();
        assert_ne!(a.hash(), b.hash());
        let mut c = Reg::default();
        c.add("ex", Kind::Block, "ore").unwrap();
        c.add("ex", Kind::Item, "gem").unwrap();
        assert_eq!(a.hash(), c.hash());
    }

    #[test]
    fn export_훑기() {
        // (module (func (export "mc_common_init")) (memory (export "memory") 1))
        let wasm = [
            0, 0x61, 0x73, 0x6d, 1, 0, 0, 0, // 머리
            1, 4, 1, 0x60, 0, 0, // type
            3, 2, 1, 0, // func
            5, 3, 1, 0, 1, // memory
            7, 0x1d, 2, 14, b'm', b'c', b'_', b'c', b'o', b'm', b'm', b'o', b'n', b'_', b'i', b'n', b'i', b't', 0, 0, 6, b'm', b'e', b'm', b'o', b'r', b'y', 2, 0, // export
            10, 4, 1, 2, 0, 0x0b, // code
        ];
        assert_eq!(export_names(&wasm).unwrap(), vec!["mc_common_init".to_string(), "memory".to_string()]);
        assert!(is_v5(&wasm));
    }
}

#[cfg(feature = "mods")]
mod p4;
#[cfg(all(test, feature = "mods"))]
mod p4_tests;
