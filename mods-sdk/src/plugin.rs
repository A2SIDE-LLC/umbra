//! ---- isplug ---- Umbra **서버 플러그인** API (docs/lanes/isplug.md) — 버킷·스피곳 플러그인처럼 서버 주인이 `plugins/` 에 넣는 wasm.
//!
//! 플러그인은 모드와 같은 wasm·같은 SDK 다. 다른 점:
//! - 서버에만 있다 (클라에 안 보냄 — 바닐라 클라·月蝕 클라 모두 아무것도 안 깔고 들어온다).
//! - 블록·아이템·몹·조합법은 등록할 수 없다 (클라가 모르니까). 대신 이 모듈(import `mc_plugin`)을 쓸 수 있다.
//! - [`mc189_plugin!`](crate::mc189_plugin) 으로 만든다: `enable`(켤 때) · `disable`(끌 때·다시 불러오기 전) · `event`(사건·명령·작업).
//!
//! 사건은 [`crate::srvevent`] 와 같다 (구독·막기·고치기). priority 는 [`priority`] (버킷 EventPriority 순서). MONITOR 는 보기만.
//! 서버 상태·플레이어 조작은 [`crate::srvdata`] (채팅·제목·액션바·순간이동·게임 모드·점수판 = 정품 명령 길) + 여기의 [`kick`]·[`give`].
//!
//! ```ignore
//! use mc189_mod_sdk::{mc189_plugin, plugin::{self, Sender}, srvevent::{self as se, kind, Event}};
//! fn enable() { plugin::command(&plugin::Command { name: "spawn", description: "스폰으로", ..Default::default() }); }
//! fn event(e: &Event) -> bool {
//!     if e.kind == kind::CMD_RUN { Sender::of(e).reply("안녕"); }
//!     false
//! }
//! mc189_plugin!(id = "hello", name = "Hello", version = "1.0.0", description = "…", authors = ["나"], enable = enable, event = event);
//! ```

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_plugin"))]
extern "C" {
    #[link_name = "command"]
    fn p_command(p: u32, n: u32) -> i32;
    #[link_name = "has_perm"]
    fn p_has_perm(eid: i32, p: u32, n: u32) -> i32;
    #[link_name = "schedule"]
    fn p_schedule(delay: i32, period: i32, tag: i32) -> i32;
    #[link_name = "cancel_task"]
    fn p_cancel_task(id: i32) -> i32;
    #[link_name = "data_read"]
    fn p_data_read(pp: u32, pl: u32, op: u32, cap: u32) -> i32;
    #[link_name = "data_write"]
    fn p_data_write(pp: u32, pl: u32, dp: u32, dl: u32) -> i32;
    #[link_name = "data_list"]
    fn p_data_list(pp: u32, pl: u32, op: u32, cap: u32) -> i32;
    #[link_name = "data_delete"]
    fn p_data_delete(pp: u32, pl: u32) -> i32;
    #[link_name = "kick"]
    fn p_kick(eid: i32, p: u32, n: u32) -> i32;
    #[link_name = "reply"]
    fn p_reply(p: u32, n: u32) -> i32;
    // ---- isplug2 ---- 서비스
    #[link_name = "svc_provide"]
    fn p_svc_provide(p: u32, n: u32, prio: i32) -> i32;
    #[link_name = "svc_withdraw"]
    fn p_svc_withdraw(p: u32, n: u32) -> i32;
    #[link_name = "svc_has"]
    fn p_svc_has(p: u32, n: u32) -> i32;
    #[link_name = "svc_call"]
    fn p_svc_call(np: u32, nl: u32, mp: u32, ml: u32, bp: u32, bl: u32) -> i32;
    #[link_name = "svc_reply"]
    fn p_svc_reply(op: u32, cap: u32) -> i32;
    #[link_name = "svc_request"]
    fn p_svc_request(what: i32, op: u32, cap: u32) -> i32;
    #[link_name = "svc_return"]
    fn p_svc_return(p: u32, n: u32) -> i32;
}

/// 플러그인에만 오는 사건 종류 (구독 없이)
pub mod kind {
    /// 스케줄러 작업 때가 됨 — nums [작업 번호, 꼬리표]
    pub const TASK: i32 = 27;
    /// ---- isplug2 ---- 쓰는 서비스(매니페스트 `uses`·`softuses`)가 생김·사라짐·바뀜 — nums [상태 0·1·2], 글 = 서비스 이름. [`service_change`]
    pub const SERVICE: i32 = 28;
}

/// 사건 priority (작은 것 먼저 — 버킷과 같은 순서). [`crate::srvevent::subscribe`] 의 세 번째 인수
pub mod priority {
    pub const LOWEST: i32 = -20000;
    pub const LOW: i32 = -10000;
    pub const NORMAL: i32 = 0;
    pub const HIGH: i32 = 10000;
    pub const HIGHEST: i32 = 20000;
    /// 보기만 (막기·고치기 안 됨 — Umbra 가 잠근다). 다른 플러그인이 정한 결과를 기록할 때
    pub const MONITOR: i32 = 30000;
}

fn s(v: &str) -> (u32, u32) {
    (v.as_ptr() as u32, v.len() as u32)
}

/// JSON 문자열 이스케이프 (따옴표 포함)
pub fn json_str(v: &str) -> String {
    let mut o = String::from("\"");
    for ch in v.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

// ------------------------------------------------------------------ 명령

/// 명령 설명 (버킷 plugin.yml `commands:` 한 칸)
#[derive(Clone, Debug, Default)]
pub struct Command<'a> {
    /// `[a-z0-9_]{1,32}` (정품 명령 이름·`plugins`·`plugin` 금지)
    pub name: &'a str,
    pub description: &'a str,
    pub usage: &'a str,
    /// 별칭 (8 개까지)
    pub aliases: &'a [&'a str],
    /// 권한 노드 (없으면 누구나). 모자라면 정품 「권한 없음」 빨간 글 또는 `permission_message`
    pub permission: Option<&'a str>,
    pub permission_message: Option<&'a str>,
}

/// 명령 등록 → 내 명령 번호 (CMD_RUN·CMD_COMPLETE 사건의 nums[1]). `enable` 안에서 부른다
pub fn command(c: &Command) -> Option<i32> {
    let mut j = format!("{{\"name\":{},\"description\":{},\"usage\":{},\"aliases\":[", json_str(c.name), json_str(c.description), json_str(c.usage));
    for (k, a) in c.aliases.iter().enumerate() {
        if k > 0 {
            j.push(',');
        }
        j.push_str(&json_str(a));
    }
    j.push(']');
    if let Some(p) = c.permission {
        j.push_str(&format!(",\"permission\":{}", json_str(p)));
    }
    if let Some(m) = c.permission_message {
        j.push_str(&format!(",\"permission_message\":{}", json_str(m)));
    }
    j.push('}');
    let (p, n) = s(&j);
    let r = unsafe { p_command(p, n) };
    (r >= 0).then_some(r)
}

/// 명령을 보낸 이
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sender {
    Console,
    Player(i32),
}

impl Sender {
    /// CMD_RUN·CMD_COMPLETE 사건의 nums[0] (eid, 콘솔 = -1)
    pub fn of(e: &crate::srvevent::Event) -> Sender {
        match e.int(0) {
            -1 => Sender::Console,
            eid => Sender::Player(eid),
        }
    }
    pub fn is_console(self) -> bool {
        self == Sender::Console
    }
    pub fn eid(self) -> Option<i32> {
        match self {
            Sender::Player(e) => Some(e),
            Sender::Console => None,
        }
    }
    /// 이 명령의 답 한 줄 (플레이어 = 채팅, 콘솔 = 콘솔 출력). CMD_RUN 안에서만
    pub fn reply(self, msg: &str) -> bool {
        let (p, n) = s(msg);
        unsafe { p_reply(p, n) == 0 }
    }
    /// 권한 노드 (콘솔 = 언제나)
    pub fn has(self, node: &str) -> bool {
        match self {
            Sender::Console => true,
            Sender::Player(e) => has_permission(e, node),
        }
    }
}

/// 플레이어가 노드를 가졌나 (op 기본값 + `plugins/permissions.json` + 매니페스트 선언 기본값)
pub fn has_permission(eid: i32, node: &str) -> bool {
    let (p, n) = s(node);
    unsafe { p_has_perm(eid, p, n) == 1 }
}

// ------------------------------------------------------------------ 스케줄러

/// `delay` 틱 뒤 한 번 (0 = 다음 틱) → 작업 번호. 때가 되면 사건 [`kind::TASK`] [번호, tag]
pub fn run_later(delay: i32, tag: i32) -> Option<i32> {
    let r = unsafe { p_schedule(delay, 0, tag) };
    (r > 0).then_some(r)
}
/// `delay` 틱 뒤부터 `period` 틱마다 → 작업 번호
pub fn run_timer(delay: i32, period: i32, tag: i32) -> Option<i32> {
    let r = unsafe { p_schedule(delay, period.max(1), tag) };
    (r > 0).then_some(r)
}
pub fn cancel_task(id: i32) -> bool {
    unsafe { p_cancel_task(id) == 1 }
}
pub fn cancel_all_tasks() {
    unsafe { p_cancel_task(-1) };
}
/// TASK 사건이면 (작업 번호, 꼬리표)
pub fn task_of(e: &crate::srvevent::Event) -> Option<(i32, i32)> {
    (e.kind == kind::TASK).then(|| (e.int(0), e.int(1)))
}

// ------------------------------------------------------------------ 데이터 폴더 `plugins/<id>/`

/// 경로 칸마다 `[a-z0-9_.-]{1,64}`, 깊이 4, `..`·심링크 금지. 파일 4 MiB 까지
pub fn data_read(path: &str) -> Option<Vec<u8>> {
    let (pp, pl) = s(path);
    let mut buf = alloc::vec![0u8; 4096];
    let n = unsafe { p_data_read(pp, pl, buf.as_mut_ptr() as u32, buf.len() as u32) };
    if n < 0 {
        return None;
    }
    if n as usize > buf.len() {
        buf.resize(n as usize, 0);
        unsafe { p_data_read(pp, pl, buf.as_mut_ptr() as u32, buf.len() as u32) };
    }
    buf.truncate(n as usize);
    Some(buf)
}
pub fn data_write(path: &str, data: &[u8]) -> bool {
    let (pp, pl) = s(path);
    unsafe { p_data_write(pp, pl, data.as_ptr() as u32, data.len() as u32) == 0 }
}
/// 폴더 안 이름들 (폴더는 끝에 `/`). 빈 경로 = 데이터 폴더
pub fn data_list(dir: &str) -> Vec<String> {
    let (pp, pl) = s(dir);
    let mut buf = alloc::vec![0u8; 4096];
    let n = unsafe { p_data_list(pp, pl, buf.as_mut_ptr() as u32, buf.len() as u32) };
    if n < 0 {
        return Vec::new();
    }
    if n as usize > buf.len() {
        buf.resize(n as usize, 0);
        unsafe { p_data_list(pp, pl, buf.as_mut_ptr() as u32, buf.len() as u32) };
    }
    buf.truncate(n as usize);
    String::from_utf8(buf).unwrap_or_default().split('\n').filter(|x| !x.is_empty()).map(String::from).collect()
}
pub fn data_delete(path: &str) -> bool {
    let (pp, pl) = s(path);
    unsafe { p_data_delete(pp, pl) == 0 }
}
/// `config.json` 을 읽는다. 없으면 `default` 를 써 두고 그것을 준다 (서버 주인이 고칠 수 있게)
pub fn config(default: &str) -> String {
    match data_read("config.json").and_then(|b| String::from_utf8(b).ok()) {
        Some(t) => t,
        None => {
            data_write("config.json", default.as_bytes());
            String::from(default)
        }
    }
}

// ------------------------------------------------------------------ 플레이어

/// 내보내기 (평문 까닭)
pub fn kick(eid: i32, reason: &str) -> bool {
    let (p, n) = s(reason);
    unsafe { p_kick(eid, p, n) == 0 }
}
/// 아이템 주기 — 정품 `/give 이름 아이템 수 손상` 길 (콘솔 권한)
pub fn give(eid: i32, item: &str, count: i32, damage: i32) -> bool {
    match crate::srvdata::player_name(eid) {
        Some(n) => crate::srvdata::run_command(&format!("give {n} {item} {count} {damage}")).is_ok(),
        None => false,
    }
}
/// 모두에게 평문 채팅
pub fn broadcast(msg: &str) -> bool {
    crate::srvdata::tell(-1, msg)
}
/// 제목 + 부제 (평문). `fade_in`·`stay`·`fade_out` 틱
pub fn title(eid: i32, title: &str, subtitle: &str, fade_in: i32, stay: i32, fade_out: i32) -> bool {
    crate::srvdata::set_title_times(eid, fade_in, stay, fade_out);
    if !subtitle.is_empty() {
        crate::srvdata::show_title(eid, 1, &crate::srvdata::text_json(subtitle));
    }
    crate::srvdata::show_title(eid, 0, &crate::srvdata::text_json(title))
}

// ------------------------------------------------------------------ ---- isplug2 ---- 서비스 (플러그인끼리 부르기)
//
// 버킷 ServicesManager 비슷한 것. 제공자는 매니페스트 `provides = ["economy"]` + `enable` 에서 [`provide`] + 매크로 `service = 함수`.
// 쓰는 쪽은 `uses = ["economy"]`(꼭 — 없으면 못 켬, 제공자가 꺼지면 같이 꺼짐) 또는 `softuses`(있으면) 를 적고 [`call_service`].
// 이름으로 부르므로 다시 불러오기 뒤에도 그대로 이어진다. 제공자가 바뀌면 사건 [`kind::SERVICE`] 이 온다.
//
// ```ignore
// // 제공자 (economy)
// fn enable() { plugin::provide("economy", plugin::priority::NORMAL); }
// fn service(r: &plugin::ServiceRequest) -> Result<String, String> {
//     match r.method().as_str() { "balance" => Ok(format!("{}", 100)), _ => Err("모르는 메서드".into()) }
// }
// mc189_plugin!(id = "economy", …, provides = ["economy"], enable = enable, service = service);
// // 쓰는 쪽 (shop)
// match plugin::call_service_str("economy", "balance", "Steve") { Ok(v) => …, Err(plugin::ServiceError::Missing) => …, Err(e) => … }
// ```

/// 서비스 부르기 실패
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServiceError {
    /// 내놓는 플러그인이 없다 (꺼짐·다시 불러오는 중 실패·`enable` 안에서 부름)
    Missing,
    /// 같은 호출 사슬에 이미 있는 플러그인 (자기 자신 포함)
    Cycle,
    /// 제공자가 트랩·예산 다 씀 (제공자만 내려간다)
    Failed,
    /// 이름·메서드 규칙(`[a-z0-9_.-]`, 64 자)·크기(64 KiB)
    Bad,
    /// 깊이 4 · 바깥 호출 하나당 64 번 · 20 ms
    Limit,
    /// 제공자가 거절 — 그쪽이 준 글 (보통 까닭)
    Refused(String),
    Other(i32),
}

/// [`kind::SERVICE`] 의 상태
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceState {
    /// 없어짐 (제공자가 꺼짐)
    Down,
    /// 생김
    Up,
    /// 다른 제공자로 바뀜 또는 제공자를 다시 불러옴
    Changed,
}

/// 서비스 열기 (매니페스트 `provides` 의 이름만) → 서비스 번호 ([`ServiceRequest::slot`]). 같은 이름을 여럿이 열면 priority 큰 것이 쓰인다
pub fn provide(name: &str, priority: i32) -> Option<i32> {
    let (p, n) = s(name);
    let r = unsafe { p_svc_provide(p, n, priority) };
    (r >= 0).then_some(r)
}
/// 서비스 닫기
pub fn withdraw(name: &str) -> bool {
    let (p, n) = s(name);
    unsafe { p_svc_withdraw(p, n) == 1 }
}
/// 지금 부를 수 있는 제공자가 있나 (사건·명령·틱 안에서)
pub fn service_exists(name: &str) -> bool {
    let (p, n) = s(name);
    unsafe { p_svc_has(p, n) == 1 }
}

/// 서비스 부르기 (사건·명령·작업·틱 안에서 — `enable` 안에서는 [`ServiceError::Missing`]). 답 몸통
pub fn call_service(name: &str, method: &str, body: &[u8]) -> Result<Vec<u8>, ServiceError> {
    let (np, nl) = s(name);
    let (mp, ml) = s(method);
    let r = unsafe { p_svc_call(np, nl, mp, ml, body.as_ptr() as u32, body.len() as u32) };
    let read = || {
        let mut b = alloc::vec![0u8; 4096];
        let n = unsafe { p_svc_reply(b.as_mut_ptr() as u32, b.len() as u32) };
        if n > b.len() as i32 {
            b.resize(n as usize, 0);
            unsafe { p_svc_reply(b.as_mut_ptr() as u32, b.len() as u32) };
        }
        b.truncate(n.max(0) as usize);
        b
    };
    match r {
        n if n >= 0 => Ok(read()),
        -1 => Err(ServiceError::Missing),
        -2 => Err(ServiceError::Cycle),
        -3 => Err(ServiceError::Failed),
        -4 => Err(ServiceError::Bad),
        -5 => Err(ServiceError::Limit),
        -6 => Err(ServiceError::Refused(String::from_utf8_lossy(&read()).into_owned())),
        n => Err(ServiceError::Other(n)),
    }
}
/// 글로 주고받기 (보통 JSON)
pub fn call_service_str(name: &str, method: &str, body: &str) -> Result<String, ServiceError> {
    call_service(name, method, body.as_bytes()).map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// 제공자가 받은 요청 (매크로 `service = 함수` 의 인수). 그 함수 안에서만 읽힌다
pub struct ServiceRequest {
    /// [`provide`] 가 돌려준 서비스 번호
    pub slot: i32,
}

fn req_bytes(what: i32) -> Vec<u8> {
    let mut b = alloc::vec![0u8; 1024];
    let n = unsafe { p_svc_request(what, b.as_mut_ptr() as u32, b.len() as u32) };
    if n < 0 {
        return Vec::new();
    }
    if n as usize > b.len() {
        b.resize(n as usize, 0);
        unsafe { p_svc_request(what, b.as_mut_ptr() as u32, b.len() as u32) };
    }
    b.truncate(n as usize);
    b
}

impl ServiceRequest {
    /// 서비스 이름
    pub fn service(&self) -> String {
        String::from_utf8(req_bytes(3)).unwrap_or_default()
    }
    /// 메서드 (`[a-z0-9_.-]{1,64}`)
    pub fn method(&self) -> String {
        String::from_utf8(req_bytes(0)).unwrap_or_default()
    }
    pub fn body(&self) -> Vec<u8> {
        req_bytes(1)
    }
    pub fn body_str(&self) -> String {
        String::from_utf8_lossy(&req_bytes(1)).into_owned()
    }
    /// 부른 플러그인 id (믿을 수 있다 — Umbra 가 채운다)
    pub fn caller(&self) -> String {
        String::from_utf8(req_bytes(2)).unwrap_or_default()
    }
}

#[doc(hidden)]
pub fn __service_return(r: Result<String, String>) -> i32 {
    let (b, code) = match &r {
        Ok(b) => (b, 0),
        Err(b) => (b, 1),
    };
    unsafe { p_svc_return(b.as_ptr() as u32, b.len() as u32) };
    code
}

/// SERVICE 사건이면 (서비스 이름, 상태)
pub fn service_change(e: &crate::srvevent::Event) -> Option<(String, ServiceState)> {
    if e.kind != kind::SERVICE {
        return None;
    }
    let st = match e.int(0) {
        0 => ServiceState::Down,
        1 => ServiceState::Up,
        _ => ServiceState::Changed,
    };
    Some((String::from(e.text()), st))
}
