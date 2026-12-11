//! ---- isplug2 ---- 플러그인끼리 서비스 API (버킷 ServicesManager 비슷하게 — docs/lanes/isplug.md §10).
//!
//! - **내놓기**: 매니페스트 `plugin.provides` 에 이름을 적고, 켤 때 `mc_plugin.svc_provide(이름, priority)` 로 연다 → 서비스 번호.
//!   부르면 내 export `mc_plugin_service(서비스 번호) -> i32` 가 불린다 (0 = 됨, 그 밖 = 거절). 그 안에서
//!   `svc_request(0 메서드 · 1 몸통 · 2 부른 플러그인 id · 3 서비스 이름)` 로 읽고 `svc_return` 으로 답을 쓴다.
//! - **쓰기**: `mc_plugin.svc_call(이름, 메서드, 몸통) -> 답 길이` (답은 `svc_reply` 로 읽는다) · `svc_has(이름)`.
//!   같은 이름을 여럿이 내놓으면 priority 큰 것 → 먼저 켠 것 (버킷 ServicePriority 와 같은 뜻: 큰 것이 이김).
//! - **의존**: `plugin.uses`(꼭 — 내놓는다고 적은 플러그인이 없으면 못 켬, 그것이 꺼지면 같이 끔) · `plugin.softuses`(있으면 뒤에 켬).
//!   켜는 순서는 내놓는 쪽이 먼저.
//! - **끊김**: 이름으로 부르므로 오래된 손잡이가 없다. 내놓던 플러그인이 꺼지거나 다시 불러와지면 쓰는 쪽(uses·softuses 에 적은
//!   플러그인)에게 사건 `SERVICE`(28, 대상 하나) [상태 1 생김 · 0 사라짐 · 2 바뀜(다시 불러옴·다른 제공자)] data = 이름 이 간다.
//!   사라진 동안 `svc_call` 은 [`NONE`].
//! - **안전**: 같은 호출 사슬에 이미 있는 플러그인은 다시 못 부른다([`CYCLE`] — 같은 wasm 을 두 번 들어갈 수 없다).
//!   깊이 [`DEPTH_MAX`], 바깥 호출 하나당 [`CALLS_MAX`] 번·[`SCOPE_MS`] ms. 제공자 시간은 제공자 예산 창에 들고(모드와 같은 규칙),
//!   트랩이면 제공자만 내린다 ([`FAILED`]). 제공자 안에서는 부른 쪽의 사건이 안 보인다 (막기·고치기·reply 안 됨).
//!   `mc_server_init`(enable) 안에서는 아직 못 부른다 (사슬 범위 밖 — [`NONE`]).

use crate::v5::run::SrvMod;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// 없음 (내놓는 플러그인 없음·꺼짐·enable 안)
pub const NONE: i32 = -1;
/// 사슬에 이미 있는 플러그인 (자기 자신 포함)
pub const CYCLE: i32 = -2;
/// 제공자 트랩·예산 다 씀
pub const FAILED: i32 = -3;
/// 인수가 틀림 (이름·메서드 규칙, 크기)
pub const BAD: i32 = -4;
/// 깊이·호출 수·시간 상한
pub const LIMIT: i32 = -5;
/// 제공자가 거절 (export 가 0 아닌 값 — 답 몸통은 그대로 읽힌다)
pub const REFUSED: i32 = -6;

pub const DEPTH_MAX: usize = 4;
pub const CALLS_MAX: usize = 64;
pub const SCOPE_MS: u64 = 20;
/// 몸통·답 상한
pub const BODY_MAX: usize = 64 * 1024;
/// 플러그인 하나가 내놓을 수 있는 서비스 수
pub const PROVIDE_MAX: usize = 16;

/// 서비스 이름 `[a-z][a-z0-9_.-]{0,63}`
pub fn name_ok(n: &str) -> bool {
    (1..=64).contains(&n.len()) && n.as_bytes()[0].is_ascii_lowercase() && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-'))
}

/// 메서드 이름 `[a-z0-9_.-]{1,64}`
pub fn method_ok(n: &str) -> bool {
    (1..=64).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-'))
}

/// 제공자에게 지금 온 요청 (PlugSt.svc_in — `mc_plugin_service` 동안만)
#[derive(Clone, Debug, Default)]
pub struct Req {
    pub service: String,
    pub method: String,
    pub body: Vec<u8>,
    pub caller: String,
    pub reply: Vec<u8>,
}

struct Entry {
    id: String,
    order: usize,
    ptr: usize,
    services: Vec<(String, i32)>,
}

struct Frame {
    entries: Vec<Entry>,
    chain: Vec<String>,
    calls: usize,
    started: Option<Instant>,
}

thread_local! {
    static FRAMES: RefCell<Vec<Frame>> = const { RefCell::new(Vec::new()) };
}

/// 실행기 호출 하나(틱·훅·사건) 동안의 서비스 범위. [`crate::v5::run::Runner`] 의 p4 범위와 같이 만들고 같이 버린다
pub struct Scope(bool);

impl Scope {
    /// 안전: `mods` 는 이 Scope 를 버릴 때까지 옮기거나 지우지 않는다 (실행기 호출 하나 안). 사슬 검사로
    /// 지금 돌고 있는(빌려진) 플러그인의 SrvMod 는 다시 빌리지 않는다
    pub unsafe fn new(mods: &mut [SrvMod]) -> Scope {
        let mut entries = Vec::new();
        for (order, m) in mods.iter_mut().enumerate() {
            if m.plugin.is_none() {
                continue;
            }
            let services = m.plugin_services();
            if services.is_empty() {
                continue;
            }
            entries.push(Entry { id: m.manifest.id.clone(), order, ptr: m as *mut SrvMod as usize, services });
        }
        if entries.is_empty() {
            return Scope(false);
        }
        FRAMES.with(|f| f.borrow_mut().push(Frame { entries, chain: Vec::new(), calls: 0, started: None }));
        Scope(true)
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        if self.0 {
            FRAMES.with(|f| f.borrow_mut().pop());
        }
    }
}

/// 지금 범위에 이 서비스를 내놓은 (살아 있는) 플러그인이 있나
pub fn has(name: &str) -> bool {
    FRAMES.with(|f| f.borrow().last().is_some_and(|fr| fr.entries.iter().any(|e| e.services.iter().any(|(n, _)| n == name))))
}

/// 서비스 부르기 (부른 쪽 = `caller` id). 답 몸통 또는 오류 번호. `REFUSED` 면 답 몸통도 준다
pub fn call(caller: &str, srv: usize, service: &str, method: &str, body: &[u8]) -> (i32, Vec<u8>) {
    if !name_ok(service) || !method_ok(method) || body.len() > BODY_MAX {
        return (BAD, Vec::new());
    }
    // 고르기 (사슬·상한 검사) — 빌림은 짧게: 제공자가 다시 svc_call 을 부른다
    let picked = FRAMES.with(|f| {
        let mut f = f.borrow_mut();
        let Some(fr) = f.last_mut() else { return Err(NONE) };
        let mut cands: Vec<(i32, usize, &Entry)> = fr.entries.iter().filter_map(|e| e.services.iter().find(|(n, _)| n == service).map(|(_, p)| (*p, e.order, e))).collect();
        if cands.is_empty() {
            return Err(NONE);
        }
        cands.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let busy = |id: &str| id == caller || fr.chain.iter().any(|c| c == id);
        let Some(&(_, _, e)) = cands.iter().find(|(_, _, e)| !busy(&e.id)) else { return Err(CYCLE) };
        let (id, ptr) = (e.id.clone(), e.ptr);
        if fr.chain.len().max(1) >= DEPTH_MAX || fr.calls >= CALLS_MAX || fr.started.is_some_and(|t| t.elapsed() > Duration::from_millis(SCOPE_MS)) {
            return Err(LIMIT);
        }
        let root = fr.chain.is_empty();
        if root {
            fr.chain.push(caller.to_string());
        }
        fr.chain.push(id.clone());
        fr.calls += 1;
        fr.started.get_or_insert_with(Instant::now);
        Ok((id, ptr, root))
    });
    let (_id, ptr, root) = match picked {
        Ok(x) => x,
        Err(e) => return (e, Vec::new()),
    };
    // 부른 쪽의 사건은 제공자에게 안 보인다
    let saved = crate::v5::event::CUR.with(|c| c.borrow_mut().take());
    let req = Req { service: service.to_string(), method: method.to_string(), body: body.to_vec(), caller: caller.to_string(), reply: Vec::new() };
    // 안전: Scope 계약 + 사슬 검사 — 이 제공자는 지금 돌고 있지 않다 (바깥 호출·사슬 어디에도 없다)
    let m = unsafe { &mut *(ptr as *mut SrvMod) };
    let out = crate::v5::run::serve_call(m, srv, req);
    crate::v5::event::CUR.with(|c| *c.borrow_mut() = saved);
    FRAMES.with(|f| {
        if let Some(fr) = f.borrow_mut().last_mut() {
            fr.chain.pop();
            if root {
                fr.chain.clear();
            }
        }
    });
    match out {
        Ok((0, reply)) => (reply.len() as i32, reply),
        Ok((_, reply)) => (REFUSED, reply),
        Err(e) => (e, Vec::new()),
    }
}

/// 살아 있는 플러그인들의 서비스 → (고른 제공자 id, 그 제공자 판 세대). 사건 SERVICE 의 비교 거리
pub fn snapshot(r: &crate::v5::run::Runner) -> BTreeMap<String, (String, u64)> {
    let mut best: BTreeMap<String, (i32, usize, String, u64)> = BTreeMap::new();
    for (order, m) in r.mods.iter().enumerate() {
        if m.plugin.is_none() || !m.alive() {
            continue;
        }
        let Some(st) = r.plugin_state(order) else { continue };
        for (n, p) in st.services.iter().filter(|(n, _)| !n.is_empty()) {
            let better = match best.get(n) {
                None => true,
                Some(&(bp, bo, _, _)) => *p > bp || (*p == bp && order < bo),
            };
            if better {
                best.insert(n.clone(), (*p, order, m.manifest.id.clone(), st.gen));
            }
        }
    }
    best.into_iter().map(|(n, (_, _, id, g))| (n, (id, g))).collect()
}
