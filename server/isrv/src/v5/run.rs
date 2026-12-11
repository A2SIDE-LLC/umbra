//! isrv 쪽 v5 모드 실행기 (mods-v5.md §6). 클라(src/mods/host.rs)와 같은 wasmtime 설정:
//! epoch 끊기(1 ms 타이머, 호출 마감 6틱) · 모드마다 선형 메모리 64 MiB · 인스턴스 1 · 메모리 1 · 표 4.
//!
//! - 링크: `mc_reg`(등록·블록 정의, `mc_common_init` 안에서만) · `mc_srv`(서버 전용: 로그·세계 폴더 파일) 만 진짜 함수다.
//!   클라 import 모듈(`mc`·`mc_fx`·`mc_anim`·`mc_render`·`mc_caps`)은 **링크하지 않고 부르면 트랩** — 그 모드만 내린다.
//!   그 밖의 모듈·이름은 로드 실패.
//! - 부르는 순서: `mc_abi`(=5) → `mc_common_init` → `mc_server_init`(있으면). 틱마다 `mc_server_tick`(있으면).
//! - 틱 예산: 모드마다 기본 2 ms. 넘긴 틱이 [`STRIKES_MAX`] 번 이어지면 내린다. 무한 루프는 epoch 마감(6 ms 이상)에서 끊긴다 (그 호출만 실패, 몰리면 내림 — 아래 regfix).
//!   ---- sbwengine ---- 예산·마감 모두 **서버 스레드 CPU 시간** (벽시계 아님 — 부하로 밀려난 시간은 안 셈, [`arm_call`]).
//!   벽시계는 호출마다 [`CALL_WALL_MAX`] 안전 상한만. 예산 저금(v7 규칙)을 모든 v5 모드에.
//!   트랩도 그 모드만 내린다. 서버 틱은 계속 돈다.
//!   ---- regfix ---- epoch 마감에 끊긴 호출은 그 호출만 실패 — 짧은 시간에 여러 번일 때만 내린다 ([`super::cut`]: 10 초에 3 번 또는 10 분에 10 번).
//!   끊길 때마다 모드 함수·마지막 호스트 호출([`super::hosttrace`])을 로그에 남긴다.
//! - 파일: 세계 폴더 `gesshoku/<모드id>/` 아래만 (`mc_srv.file_read`·`file_write`). 네트워크 없음.

use super::hosttrace::HostLink;
use super::{Kind, Manifest, Reg};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wasmtime::{Caller, Config, Engine, Linker, Memory, Module, OptLevel, Store, StoreLimits, StoreLimitsBuilder, Trap, TypedFunc};

/// epoch 한 틱 (클라와 같다)
pub const EPOCH_TICK: Duration = Duration::from_millis(1);
/// 보통 호출의 마감 (틱) — 클라 CALL_TICKS 와 같다
pub const CALL_TICKS: u64 = 6;
/// 인스턴스·mc_abi·init 마감 (클라 INIT_TICKS 와 같다)
pub const INIT_TICKS: u64 = 100;
/// 모드마다 선형 메모리 한도 (클라 MEM_LIMIT 와 같다)
pub const MEM_LIMIT: usize = 64 << 20;
/// 기본 틱 예산 (ms)
pub const DEFAULT_BUDGET_MS: f64 = 2.0;
/// 예산을 이만큼 이어서 넘기면 내린다
pub const STRIKES_MAX: u32 = 20;
/// 파일 하나 최대
pub const FILE_MAX: usize = 4 << 20;
/// 한 틱에 모드 하나가 남길 수 있는 로그 줄
pub const LOG_PER_TICK: u32 = 16;

/// Engine 설정 (클라 host::engine_config 와 같다)
pub fn engine_config() -> Config {
    let mut c = Config::new();
    c.epoch_interruption(true);
    c.cranelift_opt_level(OptLevel::Speed);
    c
}

pub struct SState {
    pub(super) p4: crate::p4_runtime::State,
    pub(crate) id: String,
    /// ---- sdkdx ---- SDK 패닉 핸들러가 `mc.log` 로 남긴 `panic: 파일:줄:칸: 메시지` (모드를 내릴 때 까닭에 붙인다)
    pub(crate) panic: Option<String>,
    limits: StoreLimits,
    pub(super) memory: Option<Memory>,
    reg: Reg,
    in_common: bool,
    files: PathBuf,
    logs_left: u32,
    /// 3단계: 훅·`mc_server_tick` 동안만 0 이 아닌 서버 주소 (v5/logic.rs 가 실행기를 서버에서 떼어 둔 동안). 0 이면 `mc_srv_block` 은 -1
    pub(crate) srv: usize,
    // ---- mods v6 서버 ---- 구독·명령·마법 부여 (v5/srvevent.rs)
    pub(crate) v6: super::srvevent::ModEv,
    /// ---- isplug ---- 서버 플러그인이면 그 상태 (스케줄러·데이터 폴더·명령 설명 — src/plugin)
    pub(crate) plugin: Option<crate::plugin::PlugSt>,
    /// ---- mods v6 컨테이너 ---- 이 세계의 모드 키-값 저장소 (`mc_store`)
    pub(super) store: super::store::Store,
    /// ---- mods v7 몸 ---- 이 호출의 남은 예산 (`mc_srv_body.budget_left_us`)
    pub(crate) v7: crate::v7::ride::CallBudget,
    /// ---- rtmpack ---- `mc_srv_pack` 열린 팩 (docs/lanes/rtm-pack.md)
    pub(crate) packs: crate::v7::pack::Packs,
    /// ---- sbwengine ---- 지금 호출의 CPU 마감 ([`arm_call`])
    pub(crate) watch: CallWatch,
    /// ---- regfix ---- 이 호출에서 마지막으로 부른 호스트 함수 (`모듈.이름`, 없으면 "") · 부른 수 — [`arm_call`] 때 비운다
    pub(crate) host_last: &'static str,
    pub(crate) host_calls: u32,
    /// ---- ek1206 (EK-10) ---- 서버 쪽 `mc.config_get`/`config_set` 값 (`<세계>/gesshoku/<id>/config.json`, 처음 부를 때 읽음)
    pub(crate) config: Option<serde_json::Map<String, serde_json::Value>>,
}

impl super::hosttrace::HostTrace for SState {
    #[inline]
    fn host_enter(&mut self, tag: &'static str) {
        self.host_last = tag;
        self.host_calls = self.host_calls.wrapping_add(1);
    }
}

/// 훅 export 시그니처: (ev, blk, x, y, z, meta, a, b) -> i32
type HookFn = TypedFunc<(i32, i32, i32, i32, i32, i32, i32, i32), i32>;
// ---- mods v5 5단계 ---- 엔티티 훅 export `mc_ent_hook(ev, ent, eid, src, by, amount) -> i32`
type EntHookFn = TypedFunc<(i32, i32, i32, i32, i32, f32), i32>;
// ---- mods v6 컨테이너 ----
type ContainerHookFn = TypedFunc<(i32, i32, i32, i32, i32, i32, i32), i32>;

/// 서버에 올라온 v5 모드 하나
pub struct SrvMod {
    pub manifest: Manifest,
    pub file: String,
    pub sha256: [u8; 32],
    pub wasm: Arc<Vec<u8>>,
    /// 옆에 있던 서명 파일 (`<wasm>.sig` 또는 매니페스트 `sig`) — 클라가 月蝕 키로 확인한다
    pub sig_json: Option<String>,
    pub reg: Reg,
    store: Option<Store<SState>>,
    p4: Option<TypedFunc<(u32,u32,u32),u64>>,
    alloc: Option<TypedFunc<u32,u32>>,
    tick: Option<TypedFunc<(), ()>>,
    /// 3단계 `mc_block_hook` (있으면)
    hook: Option<HookFn>,
    // ---- mods v5 5단계 ---- `mc_ent_hook` (있으면)
    ent_hook: Option<EntHookFn>,
    /// ---- mods v5 4단계 ---- `mc_item_hook` (있으면, 시그니처는 블록 훅과 같은 i32×8 -> i32)
    item_hook: Option<HookFn>,
    // ---- mods v6 서버 ---- `mc_server_event(kind, phase) -> i32` (있으면) · 이번 틱 사건 종류마다 쓴 시간 · 상한으로 건너뛴 사건
    ev_fn: Option<TypedFunc<(i32, i32), i32>>,
    ev_used: [Duration; 32],
    pub ev_skipped: u64,
    /// ---- mods v6 컨테이너 ---- `mc_container_hook(ev, blk, x, y, z, a, b) -> i32` (있으면)
    container_hook: Option<ContainerHookFn>,
    /// 내린 모드의 저장소 (실행기는 버려도 세계 저장 때 쓴다)
    dead_store: super::store::Store,
    /// 이번 예산 창(지난 `mc_server_tick` 부터)에 쓴 시간
    used: Duration,
    /// 예산을 넘겨 건너뛴 훅 수 (이번 창)
    pub skipped: u64,
    /// 내린 까닭 (내려도 등록은 남는다 — 그 블록은 세계에 그대로)
    pub dead: Option<String>,
    strikes: u32,
    /// ---- regfix ---- epoch 마감에 끊긴 호출들 (v5/cut.rs — 몰릴 때만 내린다)
    cuts: super::cut::Cuts,
    /// ---- regfix ---- 마지막으로 끊긴 호출 한 줄 (모드를 내리지 않았을 때 — 로그와 같은 글)
    pub last_cut: Option<String>,
    // ---- mods v6 정책 ---- 이 모드의 틱 예산·epoch 마감 (기본 = Runner 것, `v6.tick_budget_ms.<id>` 로 바꿈)
    pub budget: Duration,
    hard_ticks: u64,
    /// ---- mods v7 몸 ---- mc_abi 7 모드만: 예산 저금 (mods-v7.md §6)
    pub v7: bool,
    pub bank: Duration,
    /// ---- isplug ---- 서버 플러그인 (`plugins/` 에서 올림, 클라에 안 보냄). 모드면 None
    pub plugin: Option<crate::plugin::Loaded>,
    /// ---- isplug ---- export `mc_plugin_disable` (있으면 — 끌 때·다시 불러오기 전에 한 번)
    disable_fn: Option<TypedFunc<(), ()>>,
    /// ---- isplug2 ---- export `mc_plugin_service(서비스 번호) -> i32` (있으면 — 다른 플러그인이 내 서비스를 부를 때, plugin/svc.rs)
    svc_fn: Option<TypedFunc<i32, i32>>,
}

impl SrvMod {
    pub fn alive(&self) -> bool {
        self.dead.is_none()
    }
    /// ---- isplug2 ---- 지금 내놓은 서비스 (이름, priority) — export `mc_plugin_service` 가 없으면 없음
    pub fn plugin_services(&self) -> Vec<(String, i32)> {
        if self.svc_fn.is_none() {
            return Vec::new();
        }
        self.store.as_ref().and_then(|s| s.data().plugin.as_ref()).map(|p| p.services.iter().filter(|(n, _)| !n.is_empty()).cloned().collect()).unwrap_or_default()
    }
}

/// ---- isplug2 ---- 서비스 요청 하나를 제공자에게 (plugin/svc.rs 가 사슬 검사 뒤 부른다). 같은 예산 창·트랩 규칙 (사건과 같다).
/// Ok((export 가 돌려준 값, 답 몸통)) · Err(svc 오류 번호)
pub(crate) fn serve_call(m: &mut SrvMod, srv: usize, req: crate::plugin::svc::Req) -> Result<(i32, Vec<u8>), i32> {
    use crate::plugin::svc;
    if !m.alive() {
        return Err(svc::NONE);
    }
    let (budget, hard) = (m.budget, m.hard_ticks);
    let (Some(f), Some(store)) = (m.svc_fn.clone(), m.store.as_mut()) else { return Err(svc::NONE) };
    let Some(slot) = store.data().plugin.as_ref().and_then(|p| p.services.iter().position(|(n, _)| *n == req.service)) else { return Err(svc::NONE) };
    if m.used > budget + m.bank {
        m.skipped += 1;
        return Err(svc::FAILED);
    }
    let room = (budget + m.bank).saturating_sub(m.used);
    let old_srv = store.data().srv;
    store.data_mut().srv = srv;
    store.data_mut().v7.arm(room);
    if let Some(p) = store.data_mut().plugin.as_mut() {
        p.svc_in = Some(req);
    }
    let t = arm_call(store, hard);
    let r = f.call(&mut *store, slot as i32);
    m.used += disarm_call(store, t);
    store.data_mut().srv = old_srv;
    let reply = store.data_mut().plugin.as_mut().and_then(|p| p.svc_in.take()).map(|q| q.reply).unwrap_or_default();
    match r {
        Ok(v) => Ok((v, reply)),
        Err(e) => {
            Runner::trapped(m, "mc_plugin_service".into(), &e);
            Err(svc::FAILED)
        }
    }
}

struct Ticker {
    stop: Arc<AtomicBool>,
    th: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Ticker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.th.take() {
            let _ = t.join();
        }
    }
}

pub struct Runner {
    engine: Engine,
    linker: Linker<SState>,
    pub mods: Vec<SrvMod>,
    /// 못 올린 파일 (파일 이름, 까닭)
    pub failed: Vec<(String, String)>,
    pub budget: Duration,
    hard_ticks: u64,
    _ticker: Option<Ticker>,
    /// ---- rtmpack ---- mc_srv_pack 의 팩 폴더 (= 이 모드 폴더). `load` 가 새 모드에 넣는다 — mc_server_init 에서도 읽힌다
    pub(crate) packs_dir: Option<std::path::PathBuf>,
}

/// ---- rtmcompat ---- 초기화 호출 (mc_common_init·mc_server_init): 마감을 벽시계가 아니라 **이 스레드 CPU 시간 − 팩 읽기 CPU** 가 [`INIT_CPU`] 를 넘었는가로 본다
/// (클라 host.rs `arm`·`watchdog` 과 같은 규칙). 예전엔 벽시계 100 ms 라, 팩 13 개를 읽는 rtm 이 실사용 환경(게임 렌더·청크 스레드와 함께)에서
/// 마감을 넘어 서버에서 빠졌다. 끝없이 잡아 두지 못하게 벽시계 [`INIT_WALL_MAX`] 는 그대로 끊는다. 끝나면 보통 마감(트랩)으로 돌린다.
/// 돌려주는 것: (결과, 팩 읽기로 뺀 CPU ns, 이 호출 전체 CPU ns)
pub(crate) fn call_init<R>(store: &mut Store<SState>, f: impl FnOnce(&mut Store<SState>) -> wasmtime::Result<R>) -> (wasmtime::Result<R>, u64, u64) {
    use crate::v7::pack::thread_cpu_ns;
    let cpu0 = thread_cpu_ns();
    let wall0 = std::time::Instant::now();
    #[allow(unused_mut)]
    let mut budget = INIT_CPU.as_nanos() as u64;
    // 시험에서만: 마감을 늘려 실제로 얼마나 걸리는지 잰다
    #[cfg(test)]
    if let Some(ms) = std::env::var("MC189_TEST_INIT_MS").ok().and_then(|v| v.parse::<u64>().ok()) {
        budget = ms * 1_000_000;
    }
    store.data_mut().packs.init_begin();
    store.epoch_deadline_callback(move |cx| {
        let used = thread_cpu_ns().saturating_sub(cpu0).saturating_sub(cx.data().packs.init_credit());
        if used >= budget || wall0.elapsed() >= INIT_WALL_MAX {
            return Ok(wasmtime::UpdateDeadline::Interrupt);
        }
        Ok(wasmtime::UpdateDeadline::Continue(1))
    });
    store.set_epoch_deadline(INIT_TICKS);
    let r = f(store);
    store.epoch_deadline_callback(call_watchdog);
    let got = store.data_mut().packs.init_end();
    (r, got, thread_cpu_ns().saturating_sub(cpu0))
}

/// ---- rtmcompat ---- 초기화 호출(mc_common_init·mc_server_init) 하나의 모드 CPU 상한 (팩 읽기 CPU 는 뺀 뒤).
/// 인스턴스·mc_abi 는 그대로 [`INIT_TICKS`]. rtm 이 팩 json 1.8 MB(2260 개)를 풀어 읽는 데만 빌드 서버에서 wasm CPU 약 100 ms 라
/// 100 ms 로는 팩을 조금만 더 넣어도 서버에서 빠졌다 — 서버 시작 때 한 번이므로 넉넉히 둔다
pub const INIT_CPU: Duration = Duration::from_millis(1000);

/// ---- rtmcompat ---- 초기화 호출 하나의 벽시계 상한 (CPU 마감과 따로 — 무거운 팩 읽기·느린 디스크도 이 안에서 끝나야 한다)
/// ---- rtmcompat ---- 30 s → 120 s: 느린 디스크·부하 환경 첫 읽기에서 팩 16 파일 init 이 벽시계 30.3 s (CPU 0.3 s) 로 끊겼다. 멈춤 막기용이라 넉넉히
pub const INIT_WALL_MAX: Duration = Duration::from_secs(120);

/// ---- sbwengine ---- 보통 호출(틱·훅·사건) 하나의 벽시계 안전 상한. 마감은 [`arm_call`] 의 **스레드 CPU 시간**으로 보고,
/// 이건 CPU 를 안 쓰고 오래 잡혀 있는 경우(있으면 안 되지만)만 끊는다. 부하 큰 빌드 서버(load 17~25)에서 서버 스레드가 밖에서
/// 몇 ms 멈추는 것은 CPU 를 안 쓴 시간이라 마감에 안 든다 (SBW 9차 tick9.txt — 대조군까지 15 배 튄 외부 멈춤에 모드가 꺼짐)
pub const CALL_WALL_MAX: Duration = Duration::from_secs(5);

/// ---- sbwengine ---- 호출 하나의 마감 상태 (SState 안)
#[derive(Clone, Copy, Debug)]
pub struct CallWatch {
    armed: bool,
    cpu0: u64,
    cap_ns: u64,
    wall_until: Option<Instant>,
}

impl Default for CallWatch {
    fn default() -> Self {
        CallWatch { armed: false, cpu0: 0, cap_ns: 0, wall_until: None }
    }
}

/// ---- sbwengine ---- 호출 마감 걸기: epoch 틱 `hard` 개 뒤에 [`call_watchdog`] 가 불리고, 이 스레드가 이 호출에서 실제로 쓴
/// CPU 가 `hard` ms 를 넘었을 때만 끊는다 (클라 host.rs `arm`·`watchdog` 과 같은 규칙). 돌려주는 것 = 시작 CPU ns ([`disarm_call`] 에 넘김)
pub(crate) fn arm_call(store: &mut Store<SState>, hard: u64) -> u64 {
    store.set_epoch_deadline(hard.max(1));
    let cpu0 = crate::v7::pack::thread_cpu_ns();
    let d = store.data_mut();
    d.watch = CallWatch { armed: true, cpu0, cap_ns: hard.max(1) * EPOCH_TICK.as_nanos() as u64, wall_until: Some(Instant::now() + CALL_WALL_MAX) };
    d.host_last = "";
    d.host_calls = 0;
    cpu0
}

/// ---- sbwengine ---- 호출 끝: 마감을 풀고 이 호출의 모드 CPU 시간을 돌려준다 (예산 창 `used` 에 더하는 값)
pub(crate) fn disarm_call(store: &mut Store<SState>, cpu0: u64) -> Duration {
    store.data_mut().watch.armed = false;
    Duration::from_nanos(crate::v7::pack::thread_cpu_ns().saturating_sub(cpu0))
}

/// ---- sbwengine ---- epoch 마감에 닿았을 때 (wasm 을 돌리던 서버 스레드에서). 무장 안 된 호출(P4 교차 호출 등)은 예전 그대로 끊는다
pub(crate) fn call_watchdog(cx: wasmtime::StoreContextMut<'_, SState>) -> wasmtime::Result<wasmtime::UpdateDeadline> {
    let w = cx.data().watch;
    if !w.armed {
        return Ok(wasmtime::UpdateDeadline::Interrupt);
    }
    let used = crate::v7::pack::thread_cpu_ns().saturating_sub(w.cpu0);
    if used >= w.cap_ns || w.wall_until.is_some_and(|t| Instant::now() >= t) {
        return Ok(wasmtime::UpdateDeadline::Interrupt);
    }
    let tick = EPOCH_TICK.as_nanos() as u64;
    Ok(wasmtime::UpdateDeadline::Continue((w.cap_ns - used).div_ceil(tick).max(1)))
}

fn trap_reason(e: &wasmtime::Error) -> String {
    match e.downcast_ref::<Trap>() {
        Some(Trap::Interrupt) => "너무 오래 걸려".into(),
        Some(t) => format!("오류({t})로"),
        None => format!("오류({e:#})로"),
    }
}

/// ---- ek1206 (EK-10) ---- 서버 쪽 모드 설정 파일 (모드 파일 폴더 `<세계>/gesshoku/<id>/` 안)
pub(crate) const SRV_CONFIG: &str = "config.json";

/// 서버 쪽 모드 설정 (처음 부를 때 파일에서 읽음 — 없거나 JSON 객체가 아니면 빈 표)
fn srv_config(st: &mut SState) -> &mut serde_json::Map<String, serde_json::Value> {
    if st.config.is_none() {
        let m = std::fs::read(st.files.join(SRV_CONFIG))
            .ok()
            .filter(|b| b.len() <= FILE_MAX)
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| match v {
                serde_json::Value::Object(m) => Some(m),
                _ => None,
            })
            .unwrap_or_default();
        st.config = Some(m);
    }
    st.config.as_mut().unwrap()
}

pub(crate) fn mem_of<'a>(c: &'a mut Caller<'_, SState>) -> Option<(&'a mut [u8], &'a mut SState)> {
    let m = c.data().memory?;
    Some(m.data_and_store_mut(c))
}

pub(crate) fn slice(mem: &[u8], p: i32, l: i32) -> Option<&[u8]> {
    let (p, l) = (p as u32 as usize, l as u32 as usize);
    mem.get(p..p.checked_add(l)?)
}

/// 세계 폴더 안 상대 경로: `/` 로 나눈 칸마다 `[a-z0-9_.-]{1,64}`, `.`·`..` 금지, 깊이 4
pub fn safe_rel(path: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = path.split('/').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let mut out = PathBuf::new();
    for p in parts {
        if p.is_empty() || p.len() > 64 || p == "." || p == ".." || !p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-')) {
            return None;
        }
        out.push(p);
    }
    Some(out)
}

fn reg_fn(kind: Kind) -> impl Fn(Caller<'_, SState>, i32, i32) -> i32 + Send + Sync + 'static {
    move |mut c: Caller<'_, SState>, p: i32, l: i32| -> i32 {
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        if !st.in_common {
            return -1;
        }
        let Some(name) = slice(mem, p, l).and_then(|b| std::str::from_utf8(b).ok()) else { return -1 };
        let name = name.to_string();
        let id = st.id.clone();
        match st.reg.add(&id, kind, &name) {
            Ok(n) => n,
            Err(e) => {
                eprintln!("[v5] {id}: {e}");
                -1
            }
        }
    }
}

fn base_linker(engine: &Engine) -> Linker<SState> {
    let mut l: Linker<SState> = Linker::new(engine);
    #[cfg(test)]
    l.host("mc_test", "sleep_ms", |_c: Caller<'_, SState>, ms: i32| std::thread::sleep(Duration::from_millis(ms.max(0) as u64))).unwrap();
    l.host(super::MOD_REG, "block", reg_fn(Kind::Block)).unwrap();
    l.host(super::MOD_REG, "item", reg_fn(Kind::Item)).unwrap();
    // 2단계: 블록 정의 JSON (v5/block.rs) — 클라 src/mods/v5.rs 와 같은 함수(Reg::add_def)
    l.host(super::MOD_REG, "block_def", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        if !st.in_common {
            return -1;
        }
        let Some(json) = slice(mem, p, n).filter(|b| b.len() <= super::block::MAX_DEF_JSON) else { return -1 };
        let json = json.to_vec();
        let id = st.id.clone();
        match st.reg.add_def(&id, &json) {
            Ok(n) => n,
            Err(e) => {
                eprintln!("[v5] {id}: {e}");
                -1
            }
        }
    })
    .unwrap();
    l.host(super::MOD_SRV, "log", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        if st.logs_left == 0 {
            return -1;
        }
        st.logs_left -= 1;
        let Some(b) = slice(mem, p, n.min(1024)) else { return -1 };
        eprintln!("[v5:{}] {}", st.id, String::from_utf8_lossy(b));
        0
    })
    .unwrap();
    l.host(super::MOD_SRV, "file_read", |mut c: Caller<'_, SState>, pp: i32, pl: i32, op: i32, ol: i32| -> i32 {
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        let Some(rel) = slice(mem, pp, pl).and_then(|b| std::str::from_utf8(b).ok()).and_then(safe_rel) else { return -1 };
        let Ok(data) = std::fs::read(st.files.join(rel)) else { return -1 };
        if data.len() > FILE_MAX {
            return -1;
        }
        let (op, ol) = (op as u32 as usize, ol as u32 as usize);
        let n = data.len().min(ol);
        let Some(dst) = op.checked_add(n).and_then(|e| mem.get_mut(op..e)) else { return -1 };
        dst.copy_from_slice(&data[..n]);
        data.len() as i32
    })
    .unwrap();
    l.host(super::MOD_SRV, "file_write", |mut c: Caller<'_, SState>, pp: i32, pl: i32, dp: i32, dl: i32| -> i32 {
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        let Some(rel) = slice(mem, pp, pl).and_then(|b| std::str::from_utf8(b).ok()).and_then(safe_rel) else { return -1 };
        let Some(data) = slice(mem, dp, dl).filter(|d| d.len() <= FILE_MAX) else { return -1 };
        let path = st.files.join(rel);
        let ok = path.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && {
            let tmp = path.with_extension("v5tmp");
            std::fs::write(&tmp, data).and_then(|_| std::fs::rename(&tmp, &path)).is_ok()
        };
        if ok { 0 } else { -1 }
    })
    .unwrap();
    super::srvblock::link(&mut l);
    super::p4::link(&mut l);
    // ---- mods v5 5단계 ---- 엔티티 정의 JSON (클라 src/mods/v5.rs 와 같은 Reg::add_ent_def) · 몹 도우미 모듈
    l.host(super::MOD_REG, "entity_def", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        if !st.in_common {
            return -1;
        }
        let Some(json) = slice(mem, p, n).filter(|b| b.len() <= super::ent::MAX_DEF_JSON) else { return -1 };
        let json = json.to_vec();
        let id = st.id.clone();
        match st.reg.add_ent_def(&id, &json) {
            Ok(n) => n,
            Err(e) => {
                eprintln!("[v5] {id}: {e}");
                -1
            }
        }
    })
    .unwrap();
    super::srvent::link(&mut l);
    // ---- ctab ---- 크리에이티브 탭 나누기 JSON (클라 src/mods/v5.rs 와 같은 Reg::add_tab, 등록 해시 밖)
    l.host(super::MOD_REG, "creative_tab", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        if !st.in_common {
            return -1;
        }
        let Some(json) = slice(mem, p, n).filter(|b| b.len() <= super::ctab::MAX_SPEC_JSON) else { return -1 };
        let json = json.to_vec();
        let id = st.id.clone();
        match st.reg.add_tab(&json) {
            Ok(n) => n,
            Err(e) => {
                eprintln!("[v5] {id}: {e}");
                -1
            }
        }
    })
    .unwrap();
    // ---- mods v5 4단계 ---- 아이템 정의·조합법 (클라 src/mods/v5.rs 와 같은 Reg::add_item_def·add_recipe), 아이템 훅 import
    // ---- itemalias ---- 옛 이름 별칭 (등록 해시 밖 — 클라 src/mods/v5.rs 도 같은 Reg::add_item_alias 로 검사만)
    l.host(super::MOD_REG, "item_alias", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        if !st.in_common {
            return -1;
        }
        let Some(json) = slice(mem, p, n).filter(|b| b.len() <= super::item::MAX_ALIAS_JSON) else { return -1 };
        let json = json.to_vec();
        let id = st.id.clone();
        match st.reg.add_item_alias(&id, &json) {
            Ok(n) => n,
            Err(e) => {
                eprintln!("[v5] {id}: {e}");
                -1
            }
        }
    })
    .unwrap();
    for (name, item) in [("item_def", true), ("recipe", false)] {
        l.host(super::MOD_REG, name, move |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
            let Some((mem, st)) = mem_of(&mut c) else { return -1 };
            if !st.in_common {
                return -1;
            }
            let max = if item { super::item::MAX_DEF_JSON } else { super::item::MAX_RECIPE_JSON };
            let Some(json) = slice(mem, p, n).filter(|b| b.len() <= max) else { return -1 };
            let json = json.to_vec();
            let id = st.id.clone();
            let r = if item { st.reg.add_item_def(&id, &json) } else { st.reg.add_recipe(&json) };
            match r {
                Ok(n) => n,
                Err(e) => {
                    eprintln!("[v5] {id}: {e}");
                    -1
                }
            }
        })
        .unwrap();
    }
    super::srvitem::link(&mut l);
    // ---- mods v6 서버 ---- mc_srv_data · mc_srv_event · mc_net(서버 쪽 send_to — 클라 쪽 send 는 트랩)
    super::srvdata::link(&mut l);
    super::srvevent::link(&mut l);
    // ---- mods v7 몸 ---- mc_srv_body
    crate::v7::body::link(&mut l);
    crate::v7::pack::link(&mut l); // ---- rtmpack ----
    crate::animlib::srv::link(&mut l); // ---- animlib ---- mc_srv_anim
    // ---- mods v6 컨테이너 ---- mc_container · mc_store
    super::container::link(&mut l);
    super::entinv::link(&mut l); // ---- sbwengine ---- mc_container.ent_*
    crate::plugin::host::link(&mut l); // ---- isplug ---- mc_plugin (플러그인만 — check_imports 가 거른다)
    l
}

/// import 검사: 서버 모듈은 아는 이름만, 클라 모듈은 (트랩으로) 통과, 그 밖은 거부
fn check_imports(m: &Module, plugin: bool) -> Result<(), String> {
    for i in m.imports() {
        let (md, n) = (i.module(), i.name());
        let ok = match md {
            // ---- isplug ---- 플러그인 전용 모듈 (모드 폴더의 모드는 못 쓴다)
            crate::plugin::MODULE if plugin => crate::plugin::IMPORTS.contains(&n),
            crate::plugin::MODULE => return Err(format!("`{md}.{n}` 은 서버 플러그인(plugins/)만 쓸 수 있다")),
            "mc_p4" => ["p4_call", "is_server"].contains(&n),
            super::MOD_REG => super::REG_IMPORTS.contains(&n),
            super::MOD_SRV => super::SRV_IMPORTS.contains(&n),
            super::MOD_SRV_BLOCK => super::SRV_BLOCK_IMPORTS.contains(&n),
            super::MOD_SRV_ENT => super::SRV_ENT_IMPORTS.contains(&n),
            super::MOD_SRV_ITEM => super::SRV_ITEM_IMPORTS.contains(&n),
            // ---- mods v6 서버 ---- (묶음 `server` — 허락 판정은 v6a 정책)
            super::MOD_SRV_DATA => super::SRV_DATA_IMPORTS.contains(&n),
            super::MOD_SRV_EVENT => super::SRV_EVENT_IMPORTS.contains(&n),
            super::MOD_NET => super::NET_IMPORTS.contains(&n),
            // ---- mods v6 컨테이너 ----
            super::MOD_CONTAINER => super::CONTAINER_IMPORTS.contains(&n),
            super::MOD_STORE => super::STORE_IMPORTS.contains(&n),
            // ---- mods v7 몸 ---- (mc_sound 는 클라 모듈 — 트랩)
            crate::v7::MOD_SRV_BODY => crate::v7::SRV_BODY_IMPORTS.contains(&n),
            crate::v7::MOD_SOUND => crate::v7::SOUND_IMPORTS.contains(&n),
            crate::v7::pack::MODULE => crate::v7::pack::IMPORTS.contains(&n), // ---- rtmpack ----
            crate::animlib::srv::MODULE => crate::animlib::srv::IMPORTS.contains(&n), // ---- animlib ----
            // ---- sbwengine ---- 시험에서만: 서버 스레드를 밖에서 멈춘 것처럼 재운다 (CPU 시간 마감 시험)
            #[cfg(test)]
            "mc_test" => n == "sleep_ms",
            x if super::CLIENT_MODULES.contains(&x) => true,
            _ => return Err(format!("모르는 import 모듈 `{md}` (`{md}.{n}`)")),
        };
        if !ok {
            return Err(format!("import `{md}.{n}` 는 호스트에 없다"));
        }
    }
    Ok(())
}

fn wasm_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "wasm") && p.is_file()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// ---- v1165fix ---- 클라와 번호를 맞춰야 하는 등록이 있는 모드 (블록·아이템·엔티티·조합법·크리에이티브 탭)
pub fn is_content(reg: &Reg) -> bool {
    !reg.entries.is_empty() || !reg.recipes.is_empty() || !reg.tabs.is_empty()
}

impl Runner {
    fn p4_scope(&mut self) -> (crate::p4_runtime::Scope, crate::plugin::svc::Scope) {
        // ---- isplug2 ---- 플러그인 서비스 범위 (같은 계약: 호출 동안 모드 벡터 고정, 사슬에 있는 모드는 다시 빌리지 않음)
        let svc = unsafe { crate::plugin::svc::Scope::new(&mut self.mods) };
        let stores = self.mods.iter_mut().filter_map(|m| { let s=m.store.as_mut()?; let mem=s.data().memory; Some((s,m.p4.clone(),m.alloc.clone(),mem)) }).collect();
        // 호출 중 모드 벡터는 고정. 현재 모드 외의 Store는 빌리지 않는다.
        (unsafe { crate::p4_runtime::Scope::new(stores) }, svc)
    }

    /// ---- isplug ---- 빈 실행기 (모드 폴더 없이 플러그인만 올릴 때도)
    pub fn empty(packs_dir: Option<PathBuf>, budget_ms: f64) -> Runner {
        let engine = Engine::new(&engine_config()).expect("wasmtime Engine");
        let linker = base_linker(&engine);
        let budget_ms = if budget_ms.is_finite() && budget_ms > 0.0 { budget_ms } else { DEFAULT_BUDGET_MS };
        Runner {
            engine,
            linker,
            mods: Vec::new(),
            failed: Vec::new(),
            budget: Duration::from_secs_f64(budget_ms / 1000.0),
            hard_ticks: CALL_TICKS.max(budget_ms.ceil() as u64 * 3),
            _ticker: None,
            packs_dir,
        }
    }

    /// 모드 폴더의 v5 모드(서버에서 도는 것)를 모두 올린다. v1~v4 모드·`side = client` 는 건너뛴다
    pub fn open(mods_dir: &Path, world_dir: &Path, budget_ms: f64) -> Runner {
        let mut r = Runner::empty(Some(mods_dir.to_path_buf()), budget_ms);
        let disabled = read_disabled(mods_dir);
        for path in wasm_files(mods_dir) {
            let file = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let Ok(wasm) = std::fs::read(&path) else { continue };
            if !super::is_v5(&wasm) {
                continue;
            }
            let manifest = match super::manifest(&wasm) {
                Ok(m) => m,
                Err(e) => {
                    r.fail(&file, e);
                    continue;
                }
            };
            if !manifest.side.on_server() || disabled.contains(&manifest.id) {
                continue;
            }
            if r.mods.iter().any(|m| m.manifest.id == manifest.id) {
                r.fail(&file, format!("id `{}` 가 다른 파일과 겹친다", manifest.id));
                continue;
            }
            let sig_json = sig_beside(&path, &wasm);
            match r.load(file.clone(), manifest, wasm, sig_json, world_dir) {
                Ok(m) => r.mods.push(m),
                Err(e) => r.fail(&file, e),
            }
        }
        r.check_requires();
        if !r.mods.is_empty() {
            eprintln!("[isrv] v5 모드 {} 개: {}", r.mods.len(), r.mods.iter().map(|m| format!("{} {}", m.manifest.id, m.manifest.version)).collect::<Vec<_>>().join(", "));
        }
        r
    }

    fn fail(&mut self, file: &str, e: String) {
        eprintln!("[isrv] v5 모드 {file}: {e}");
        self.failed.push((file.to_string(), e));
    }

    fn ensure_ticker(&mut self) {
        if self._ticker.is_some() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let (e2, s2) = (self.engine.clone(), stop.clone());
        let th = std::thread::Builder::new()
            .name("isrv-v5-epoch".into())
            .spawn(move || {
                while !s2.load(Ordering::Relaxed) {
                    std::thread::sleep(EPOCH_TICK);
                    e2.increment_epoch();
                }
            })
            .ok();
        self._ticker = Some(Ticker { stop, th });
    }

    /// 바이트로 모드 하나 올리기 (시험·폴더 공통)
    pub fn load(&mut self, file: String, manifest: Manifest, wasm: Vec<u8>, sig_json: Option<String>, world_dir: &Path) -> Result<SrvMod, String> {
        self.load_ex(file, manifest, wasm, sig_json, world_dir, None)
    }

    /// ---- isplug ---- 모드 또는 플러그인 하나 올리기 (`plugin` = (정보, 데이터 폴더))
    pub fn load_ex(&mut self, file: String, manifest: Manifest, wasm: Vec<u8>, sig_json: Option<String>, world_dir: &Path, plugin: Option<(crate::plugin::Loaded, PathBuf)>) -> Result<SrvMod, String> {
        self.ensure_ticker();
        let module = Module::new(&self.engine, &wasm).map_err(|e| format!("컴파일 실패: {e}"))?;
        check_imports(&module, plugin.is_some())?;
        let (plugin, plug_st) = match plugin {
            Some((l, dir)) => {
                let mut st = crate::plugin::PlugSt::new(dir);
                st.declared = l.meta.provides.clone(); // ---- isplug2 ----
                (Some(l), Some(st))
            }
            None => (None, None),
        };
        // ---- mods v6 정책 ---- 매니페스트 `groups` 밖 그룹의 import 는 링크 거부 (v1~v5 모드는 선언 없이 그대로)
        crate::v6::check_link(module.imports().map(|i| (i.module(), i.name())), crate::v6::wasm_groups(&wasm)?)?;
        let mut linker = self.linker.clone();
        // ---- sdkdx ---- 클라 모듈 `mc.log` 만은 서버에서도 진짜로 (SDK 패닉 핸들러가 부른다 — 트랩이면 패닉 자리가 「모르는 import」에 묻힌다)
        if module.imports().any(|i| i.module() == "mc" && i.name() == "log") {
            linker
                .host("mc", "log", |mut c: Caller<'_, SState>, p: u32, n: u32| {
                    let Some((mem, st)) = mem_of(&mut c) else { return };
                    let Some(b) = slice(mem, p as i32, (n as i32).min(1024)) else { return };
                    let s = String::from_utf8_lossy(b).into_owned();
                    if let Some(x) = s.strip_prefix("panic: ") {
                        st.panic = Some(x.chars().take(240).collect());
                    } else if st.logs_left == 0 {
                        return;
                    } else {
                        st.logs_left -= 1;
                    }
                    eprintln!("[v5:{}] {s}", st.id);
                })
                .map_err(|e| format!("링크 실패: {e}"))?;
        }
        // ---- ek1206 (EK-10) ---- 클라 `mc.config_get`·`config_set` 도 서버에서 진짜로. 한 wasm 이 클라·서버 양쪽에서 돌 때
        //   서버 훅(아이템 use_on_block 등) 안에서 SDK `config::get` 을 부르면 트랩 → 모드 전체가 내려갔다.
        //   서버 값 = 서버 주인이 두는 `<세계>/gesshoku/<id>/config.json` (없으면 get = -1 = None). set 은 그 파일에 바로 쓴다.
        if module.imports().any(|i| i.module() == "mc" && i.name() == "config_get") {
            linker
                .host("mc", "config_get", |mut c: Caller<'_, SState>, kp: u32, kl: u32, out: u32, out_len: u32| -> i32 {
                    let Some((mem, st)) = mem_of(&mut c) else { return -1 };
                    let Some(k) = slice(mem, kp as i32, kl as i32).and_then(|b| std::str::from_utf8(b).ok()).map(str::to_owned) else { return -1 };
                    let Some(v) = srv_config(st).get(&k) else { return -1 };
                    let v = match v {
                        serde_json::Value::String(s) => s.clone(),
                        other => other.to_string(),
                    };
                    let b = v.as_bytes();
                    let (o, n) = (out as usize, b.len().min(out_len as usize));
                    let Some(dst) = o.checked_add(n).and_then(|e| mem.get_mut(o..e)) else { return -1 };
                    dst.copy_from_slice(&b[..n]);
                    b.len().min(i32::MAX as usize) as i32
                })
                .map_err(|e| format!("링크 실패: {e}"))?;
        }
        if module.imports().any(|i| i.module() == "mc" && i.name() == "config_set") {
            linker
                .host("mc", "config_set", |mut c: Caller<'_, SState>, kp: u32, kl: u32, vp: u32, vl: u32| {
                    let Some((mem, st)) = mem_of(&mut c) else { return };
                    let s = |p: u32, l: u32| slice(mem, p as i32, l as i32).and_then(|b| std::str::from_utf8(b).ok()).map(str::to_owned);
                    let (Some(k), Some(v)) = (s(kp, kl), s(vp, vl)) else { return };
                    if k.len() > 256 || v.len() > 1024 {
                        return;
                    }
                    srv_config(st).insert(k, serde_json::Value::String(v));
                    let body = serde_json::to_vec_pretty(st.config.as_ref().unwrap()).unwrap_or_default();
                    if body.len() > FILE_MAX {
                        return;
                    }
                    let path = st.files.join(SRV_CONFIG);
                    let ok = path.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && {
                        let tmp = path.with_extension("v5tmp");
                        std::fs::write(&tmp, &body).and_then(|_| std::fs::rename(&tmp, &path)).is_ok()
                    };
                    if !ok {
                        eprintln!("[v5:{}] config.json 쓰기 실패", st.id);
                    }
                })
                .map_err(|e| format!("링크 실패: {e}"))?;
        }
        // 클라 import 는 링크하지 않는다: 부르면 트랩 → 이 모드만 내림
        linker.define_unknown_imports_as_traps(&module).map_err(|e| format!("링크 실패: {e}"))?;
        let st = SState {
            p4: crate::p4_runtime::State { id: manifest.id.clone(), ..Default::default() },
            id: manifest.id.clone(),
            panic: None,
            limits: StoreLimitsBuilder::new().memory_size(MEM_LIMIT).instances(1).memories(1).tables(4).table_elements(100_000).build(),
            memory: None,
            reg: Reg::default(),
            in_common: false,
            files: world_dir.join("gesshoku").join(&manifest.id),
            logs_left: LOG_PER_TICK * 4,
            srv: 0,
            v6: Default::default(),
            store: super::store::Store::open(super::store::world_path(world_dir, &manifest.id)),
            v7: Default::default(),
            packs: crate::v7::pack::Packs::new(self.packs_dir.clone()),
            watch: CallWatch::default(),
            host_last: "",
            host_calls: 0,
            config: None,
            plugin: plug_st,
        };
        let mut store = Store::new(&self.engine, st);
        store.limiter(|s| &mut s.limits);
        store.set_epoch_deadline(INIT_TICKS);
        let inst = linker.instantiate(&mut store, &module).map_err(|e| format!("인스턴스 실패: {e}"))?;
        let mem = inst.get_memory(&mut store, "memory").ok_or("export `memory` 가 없다")?;
        store.data_mut().memory = Some(mem);
        let abi = inst.get_typed_func::<(), u32>(&mut store, "mc_abi").map_err(|e| format!("export `mc_abi` () -> u32 가 없다: {e}"))?;
        let common = inst.get_typed_func::<(), ()>(&mut store, "mc_common_init").map_err(|e| format!("export `mc_common_init` () 가 없다: {e}"))?;
        fn opt(inst: &wasmtime::Instance, store: &mut Store<SState>, n: &str) -> Result<Option<TypedFunc<(), ()>>, String> {
            if inst.get_func(&mut *store, n).is_none() {
                return Ok(None);
            }
            inst.get_typed_func::<(), ()>(store, n).map(Some).map_err(|e| format!("export `{n}` 시그니처가 틀렸다: {e}"))
        }
        let p4 = inst.get_func(&mut store, "mc_p4").map(|_| inst.get_typed_func::<(u32,u32,u32),u64>(&mut store,"mc_p4")).transpose().map_err(|e|e.to_string())?;
        let alloc = inst.get_func(&mut store,"mc_alloc").map(|_|inst.get_typed_func::<u32,u32>(&mut store,"mc_alloc")).transpose().map_err(|e|e.to_string())?;
        let server_init = opt(&inst, &mut store, "mc_server_init")?;
        let disable_fn = opt(&inst, &mut store, "mc_plugin_disable")?; // ---- isplug ----
        // ---- isplug2 ---- 서비스 export (플러그인만 뜻이 있다)
        let svc_fn = match inst.get_func(&mut store, "mc_plugin_service") {
            Some(_) => Some(inst.get_typed_func::<i32, i32>(&mut store, "mc_plugin_service").map_err(|e| format!("export `mc_plugin_service` 시그니처가 틀렸다 (i32 -> i32): {e}"))?),
            None => None,
        };
        let tick = opt(&inst, &mut store, "mc_server_tick")?;
        let hook = if inst.get_func(&mut store, "mc_block_hook").is_some() {
            Some(inst.get_typed_func::<(i32, i32, i32, i32, i32, i32, i32, i32), i32>(&mut store, "mc_block_hook").map_err(|e| format!("export `mc_block_hook` 시그니처가 틀렸다 (i32×8 -> i32): {e}"))?)
        } else {
            None
        };
        // ---- mods v5 5단계 ----
        let ent_hook = if inst.get_func(&mut store, "mc_ent_hook").is_some() {
            Some(inst.get_typed_func::<(i32, i32, i32, i32, i32, f32), i32>(&mut store, "mc_ent_hook").map_err(|e| format!("export `mc_ent_hook` 시그니처가 틀렸다 (i32×5, f32 -> i32): {e}"))?)
        } else {
            None
        };
        // ---- mods v5 4단계 ----
        let item_hook = if inst.get_func(&mut store, "mc_item_hook").is_some() {
            Some(inst.get_typed_func::<(i32, i32, i32, i32, i32, i32, i32, i32), i32>(&mut store, "mc_item_hook").map_err(|e| format!("export `mc_item_hook` 시그니처가 틀렸다 (i32×8 -> i32): {e}"))?)
        } else {
            None
        };
        // ---- mods v6 서버 ----
        let ev_fn = if inst.get_func(&mut store, "mc_server_event").is_some() {
            Some(inst.get_typed_func::<(i32, i32), i32>(&mut store, "mc_server_event").map_err(|e| format!("export `mc_server_event` 시그니처가 틀렸다 (i32, i32 -> i32): {e}"))?)
        } else {
            None
        };
        // ---- mods v6 컨테이너 ----
        let container_hook = if inst.get_func(&mut store, "mc_container_hook").is_some() {
            Some(inst.get_typed_func::<(i32, i32, i32, i32, i32, i32, i32), i32>(&mut store, "mc_container_hook").map_err(|e| format!("export `mc_container_hook` 시그니처가 틀렸다 (i32×7 -> i32): {e}"))?)
        } else {
            None
        };
        store.set_epoch_deadline(INIT_TICKS);
        let v = abi.call(&mut store, ()).map_err(|e| format!("mc_abi 실패: {e}"))?;
        if v != super::ABI_V5 && v != crate::v7::ABI_V7 {
            return Err(format!("mc_common_init 이 있는 모드는 mc_abi = 5 여야 한다 (지금 {v})"));
        }
        // ---- mods v7 몸 ---- v7 import 는 mc_abi 7 만
        crate::v7::check_abi(v, module.imports().map(|i| (i.module(), i.name())))?;
        store.data_mut().in_common = true;
        let (rr, _, _) = call_init(&mut store, |s| common.call(s, ()));
        store.data_mut().in_common = false;
        rr.map_err(|e| format!("mc_common_init {} 실패", trap_reason(&e)))?;
        if let Some(f) = server_init {
            let t0 = std::time::Instant::now();
            let (r, got, cpu) = call_init(&mut store, |s| f.call(s, ()));
            // ---- rtmcompat ---- 팩을 읽은 init 은 걸린 시간을 남긴다 (환경별 차이 보기)
            if got > 0 || r.is_err() {
                eprintln!("[isrv] v5 모드 {}: mc_server_init 벽시계 {:.0} ms · CPU {:.0} ms (팩 읽기 CPU {:.0} ms 는 뺌 · 모드 CPU 마감 {} ms)", manifest.id, t0.elapsed().as_secs_f64() * 1000.0, cpu as f64 / 1e6, got as f64 / 1e6, INIT_CPU.as_millis());
            }
            r.map_err(|e| format!("mc_server_init {} 실패", trap_reason(&e)))?;
        }
        let reg = store.data().reg.clone();
        // ---- isplug ---- 플러그인은 서버에만 있다 — 클라와 맞춰야 하는 등록(블록·아이템·몹·조합법·탭)은 못 한다
        if plugin.is_some() && (!reg.entries.is_empty() || !reg.recipes.is_empty() || !reg.tabs.is_empty()) {
            return Err("서버 플러그인은 블록·아이템·엔티티·조합법·탭을 등록할 수 없다 (클라가 모르는 것) — 모드로 만들 것".into());
        }
        Ok(SrvMod { manifest, file, sha256: super::sha256(&wasm), wasm: Arc::new(wasm), sig_json, reg, store: Some(store), p4, alloc, tick, hook, item_hook, ent_hook, ev_fn, ev_used: [Duration::ZERO; 32], ev_skipped: 0, container_hook, dead_store: Default::default(), used: Duration::ZERO, skipped: 0, dead: None, strikes: 0, cuts: Default::default(), last_cut: None, budget: self.budget, hard_ticks: self.hard_ticks, v7: v == crate::v7::ABI_V7, bank: Duration::ZERO, plugin, disable_fn, svc_fn })
    }

    /// ---- mods v6 정책 ---- 서버 주인이 정한 모드별 틱 예산 (`v6.tick_budget_ms.<id>`). 없는 id 면 false.
    /// epoch 마감도 같은 식(예산×3 과 6틱 중 큰 것)으로 다시 잡는다
    pub fn set_budget(&mut self, id: &str, ms: f64) -> bool {
        let ms = ms.clamp(crate::v6::BUDGET_MIN_MS, crate::v6::BUDGET_MAX_MS);
        let Some(m) = self.mods.iter_mut().find(|m| m.manifest.id == id) else { return false };
        m.budget = Duration::from_secs_f64(ms / 1000.0);
        m.hard_ticks = CALL_TICKS.max(ms.ceil() as u64 * 3);
        true
    }

    /// requires 를 못 채운 모드를 뺀다 (뺀 뒤 다시 본다 — 사슬)
    /// ---- v1165fix ---- 콘텐츠 모드(블록·아이템·엔티티·조합법·탭을 등록한 모드)를 내린다 — 1.16.5 와이어는 v5 번호(블록 512..·아이템 4096..·
    /// 엔티티 32000..)를 1.16 상태·아이템·엔티티 번호로 옮기는 표가 아직 없다 (docs/lanes/mods-v5.md 「1.13 ~ 1.16.5 를 붙일 때」).
    /// 그 모드를 `requires` 하던 모드도 같이 내린다. 내린 모드 id (차례대로)
    pub fn drop_content(&mut self) -> Vec<String> {
        let mut off = Vec::new();
        self.mods.retain(|m| {
            let c = m.plugin.is_none() && is_content(&m.reg);
            if c {
                off.push(m.manifest.id.clone());
            }
            !c
        });
        if !off.is_empty() {
            let before: Vec<String> = self.mods.iter().map(|m| m.manifest.id.clone()).collect();
            self.check_requires();
            off.extend(before.into_iter().filter(|id| !self.mods.iter().any(|m| &m.manifest.id == id)));
        }
        off
    }

    pub fn check_requires(&mut self) {
        loop {
            let present: std::collections::BTreeMap<String, String> = self.mods.iter().map(|m| (m.manifest.id.clone(), m.manifest.version.clone())).collect();
            let Some(i) = self.mods.iter().position(|m| super::requires_problem(&m.manifest, &present).is_some()) else { return };
            let m = self.mods.remove(i);
            let why = super::requires_problem(&m.manifest, &present).unwrap_or_default();
            self.fail(&m.file, why);
        }
    }

    fn kill(m: &mut SrvMod, why: String) {
        // ---- sdkdx ---- SDK 패닉이면 자리(파일:줄:칸)를 붙인다
        let why = match m.store.as_mut().and_then(|s| s.data_mut().panic.take()) {
            Some(p) => format!("{why} — 패닉({p})"),
            None => why,
        };
        eprintln!("[isrv] v5 모드 `{}` 를 내림: {why} (서버는 계속, 이 모드 블록은 그대로)", m.manifest.id);
        m.dead = Some(why);
        // ---- mods v6 컨테이너 ---- 저장소는 남긴다 (바뀐 것도 세계 저장 때 쓴다)
        if let Some(s) = m.store.as_mut() {
            m.dead_store = std::mem::take(&mut s.data_mut().store);
        }
        m.store = None;
        m.tick = None;
        m.hook = None;
        m.ent_hook = None;
        m.item_hook = None;
        m.ev_fn = None;
        m.container_hook = None;
        m.disable_fn = None;
        m.svc_fn = None;
    }

    /// ---- regfix ---- 호출 하나가 오류로 끝났을 때. epoch 마감에 끊긴 것(무한 루프·잠깐 느린 컴)은 그 호출만 실패로 치고
    /// [`super::cut`] 규칙(10 초에 3 번 · 10 분에 10 번)에 닿을 때만 내린다. 그 밖의 트랩은 예전처럼 바로 내린다.
    /// 끊길 때마다 한 줄: 모드 함수 · 마지막 호스트 호출 · 셈
    fn trapped(m: &mut SrvMod, what: String, e: &wasmtime::Error) {
        if !super::cut::is_cut(e) {
            Self::kill(m, format!("{what} {}", trap_reason(e)));
            return;
        }
        let (last, calls) = m.store.as_ref().map(|s| (s.data().host_last, s.data().host_calls)).unwrap_or(("", 0));
        let at = format!(
            "모드 함수 {} · 마지막 호스트 호출 {} (이 호출에서 호스트 {calls} 번)",
            super::cut::mod_fn(e).as_deref().unwrap_or("(이름 없음)"),
            if last.is_empty() { "없음" } else { last }
        );
        let v = m.cuts.hit(Instant::now());
        if v.kill {
            Self::kill(m, format!("{what} 너무 오래 걸려 마감({} ms CPU)에 끊김 — {} — {at}", m.hard_ticks, v.line()));
        } else {
            let line = format!("{what} 가 마감({} ms CPU)을 넘겨 끊음 — 이 호출만 실패, 모드는 그대로 ({}) — {at}", m.hard_ticks, v.line());
            eprintln!("[isrv] v5 모드 `{}`: {line}", m.manifest.id);
            m.last_cut = Some(line);
        }
    }

    /// 서버 틱 한 번 (모드마다 `mc_server_tick`, 예산·트랩 검사) — 서버 없이 (시험)
    pub fn tick(&mut self) {
        self.tick_with(0);
    }

    /// 서버 틱 한 번. `srv` = 서버 주소 (0 = 없음, `mc_srv_block` 은 -1). 예산 창 = 지난 틱부터 이 틱까지의 훅 + 이 `mc_server_tick`.
    /// 창이 예산을 넘기면 한 번 친다(스트라이크), 이어서 [`STRIKES_MAX`] 번이면 내린다. 창 안에서 예산을 다 쓰면 그 창의 남은 훅은 건너뛴다.
    pub fn tick_with(&mut self, srv: usize) {
        for i in 0..self.mods.len() {
            let _p4 = self.p4_scope();
            let m = &mut self.mods[i];
            let (budget, hard) = (m.budget, m.hard_ticks); // ---- mods v6 정책 ---- 모드별 예산
            let Some(store) = m.store.as_mut() else { continue };
            store.data_mut().logs_left = LOG_PER_TICK;
            let mut el = Duration::ZERO;
            let room = (budget + m.bank).saturating_sub(m.used);
            if let Some(f) = m.tick.clone() {
                store.data_mut().srv = srv;
                store.data_mut().v7.arm(room);
                let t = arm_call(store, hard);
                let r = f.call(&mut *store, ());
                el = disarm_call(store, t);
                store.data_mut().srv = 0;
                if let Err(e) = r {
                    Self::trapped(m, "mc_server_tick".into(), &e);
                    if !m.alive() {
                        continue;
                    }
                }
            }
            let total = m.used + el;
            // ---- mods v7 몸 ---- v7 모드: 남은 몫은 저금, 넘긴 창은 저금으로 갚고 바닥나면 스트라이크 (v5/v6 모드는 예전 그대로)
            // ---- sbwengine ---- 저금을 v5/v6 모드에도 (더 느슨해지기만 한다 — 예전에 살던 모드가 내려가는 일은 없다)
            let over = {
                let (b, strike) = crate::v7::bank_close(m.bank, budget, total);
                m.bank = b;
                strike
            };
            if over {
                m.strikes += 1;
                if m.strikes >= STRIKES_MAX {
                    Self::kill(m, format!("틱 예산 {:.1} ms 를 {} 틱 이어서 넘김 (마지막 {:.2} ms, 건너뛴 훅 {})", budget.as_secs_f64() * 1000.0, m.strikes, total.as_secs_f64() * 1000.0, m.skipped));
                }
            } else {
                m.strikes = 0;
            }
            m.used = Duration::ZERO;
            m.skipped = 0;
            m.ev_used = [Duration::ZERO; 32];
        }
    }

    /// 3단계 블록 훅 하나 (v5/logic.rs 가 부른다). 내렸거나 훅이 없거나 이번 창 예산을 다 썼으면 0
    pub fn call_hook(&mut self, srv: usize, mi: usize, local: i32, c: &super::logic::Call) -> i32 {
        let _p4 = self.p4_scope();
        let Some(m) = self.mods.get_mut(mi) else { return 0 };
        let (budget, hard) = (m.budget, m.hard_ticks); // ---- mods v6 정책 ---- 모드별 예산
        let (Some(f), Some(store)) = (m.hook.clone(), m.store.as_mut()) else { return 0 };
        if m.used > budget + m.bank {
            m.skipped += 1;
            return 0;
        }
        let room = (budget + m.bank).saturating_sub(m.used);
        store.data_mut().srv = srv;
        store.data_mut().v7.arm(room);
        let t = arm_call(store, hard);
        let r = f.call(&mut *store, (c.ev, local, c.x, c.y, c.z, c.meta as i32, c.a, c.b));
        m.used += disarm_call(store, t);
        store.data_mut().srv = 0;
        match r {
            Ok(v) => v,
            Err(e) => {
                Self::trapped(m, format!("mc_block_hook {}", c.ev), &e);
                0
            }
        }
    }

    /// ---- mods v5 4단계 ---- 아이템 훅 하나 (v5/srvitem.rs 가 부른다). 예산·트랩 규칙은 블록 훅과 같다 (같은 예산 창).
    /// args = (ev, 아이템 순번, a..f) — 내렸거나 훅이 없거나 창 예산을 다 썼으면 0
    pub fn call_item_hook(&mut self, srv: usize, mi: usize, args: (i32, i32, i32, i32, i32, i32, i32, i32)) -> i32 {
        let _p4 = self.p4_scope();
        let Some(m) = self.mods.get_mut(mi) else { return 0 };
        let (budget, hard) = (m.budget, m.hard_ticks); // ---- mods v6 정책 ---- 모드별 예산
        let (Some(f), Some(store)) = (m.item_hook.clone(), m.store.as_mut()) else { return 0 };
        if m.used > budget + m.bank {
            m.skipped += 1;
            return 0;
        }
        let room = (budget + m.bank).saturating_sub(m.used);
        store.data_mut().srv = srv;
        store.data_mut().v7.arm(room);
        let t = arm_call(store, hard);
        let r = f.call(&mut *store, args);
        m.used += disarm_call(store, t);
        store.data_mut().srv = 0;
        match r {
            Ok(v) => v,
            Err(e) => {
                Self::trapped(m, format!("mc_item_hook {}", args.0), &e);
                0
            }
        }
    }

    // ---- mods v5 5단계 ---- 엔티티 훅 하나 (v5/ent.rs). 블록 훅과 같은 예산 창: 다 썼으면 건너뜀(0), 트랩·epoch 넘김은 그 모드만 내림
    #[allow(clippy::too_many_arguments)]
    pub fn call_ent_hook(&mut self, srv: usize, mi: usize, local: i32, ev: i32, eid: i32, src: i32, by: i32, amount: f32) -> i32 {
        let _p4 = self.p4_scope();
        let Some(m) = self.mods.get_mut(mi) else { return 0 };
        let (budget, hard) = (m.budget, m.hard_ticks); // ---- mods v6 정책 ---- 모드별 예산
        let (Some(f), Some(store)) = (m.ent_hook.clone(), m.store.as_mut()) else { return 0 };
        if m.used > budget + m.bank {
            m.skipped += 1;
            return 0;
        }
        let room = (budget + m.bank).saturating_sub(m.used);
        store.data_mut().srv = srv;
        store.data_mut().v7.arm(room);
        let t = arm_call(store, hard);
        let r = f.call(&mut *store, (ev, local, eid, src, by, amount));
        m.used += disarm_call(store, t);
        store.data_mut().srv = 0;
        match r {
            Ok(v) => v,
            Err(e) => {
                Self::trapped(m, format!("mc_ent_hook {ev}"), &e);
                0
            }
        }
    }

    // ---- mods v6 서버 ---- 사건 하나를 모드 하나에 (v5/event.rs 가 부른다). 블록 훅과 같은 예산 창 + 종류마다 틱 상한
    // (event::kind_cap_us). 다 썼으면 건너뜀(0), 트랩·epoch 넘김은 그 모드만 내림
    pub fn call_event(&mut self, srv: usize, mi: usize, kind: i32, phase: i32) -> i32 {
        let _p4 = self.p4_scope();
        let Some(m) = self.mods.get_mut(mi) else { return 0 };
        let (budget, hard) = (m.budget, m.hard_ticks); // ---- sbwengine ---- 모드별 예산 (예전엔 Runner 기본값을 봤다)
        let (Some(f), Some(store)) = (m.ev_fn.clone(), m.store.as_mut()) else { return 0 };
        let k = (kind as usize).min(31);
        let cap = super::event::kind_cap_us(kind);
        if m.used > budget + m.bank || (cap > 0 && m.ev_used[k] > Duration::from_micros(cap)) {
            m.skipped += 1;
            m.ev_skipped += 1;
            return 0;
        }
        let room = (budget + m.bank).saturating_sub(m.used);
        store.data_mut().srv = srv;
        store.data_mut().v7.arm(room);
        let t = arm_call(store, hard);
        let r = f.call(&mut *store, (kind, phase));
        let el = disarm_call(store, t);
        m.used += el;
        m.ev_used[k] += el;
        store.data_mut().srv = 0;
        match r {
            Ok(v) => v,
            Err(e) => {
                Self::trapped(m, format!("mc_server_event {kind}/{phase}"), &e);
                0
            }
        }
    }

    /// ---- mods v6 컨테이너 ---- 컨테이너 훅 하나 (v5/container.rs). 블록 훅과 같은 예산 창·트랩 규칙
    pub fn call_container_hook(&mut self, srv: usize, mi: usize, args: (i32, i32, i32, i32, i32, i32, i32)) -> i32 {
        let _p4 = self.p4_scope();
        let Some(m) = self.mods.get_mut(mi) else { return 0 };
        let (budget, hard) = (m.budget, m.hard_ticks); // ---- sbwengine ---- 모드별 예산 (예전엔 Runner 기본값을 봤다)
        let (Some(f), Some(store)) = (m.container_hook.clone(), m.store.as_mut()) else { return 0 };
        if m.used > budget + m.bank {
            m.skipped += 1;
            return 0;
        }
        let room = (budget + m.bank).saturating_sub(m.used);
        store.data_mut().srv = srv;
        store.data_mut().v7.arm(room);
        let t = arm_call(store, hard);
        let r = f.call(&mut *store, args);
        m.used += disarm_call(store, t);
        store.data_mut().srv = 0;
        match r {
            Ok(v) => v,
            Err(e) => {
                Self::trapped(m, format!("mc_container_hook {}", args.0), &e);
                0
            }
        }
    }

    /// 이 종류·단계 구독자 순서: (priority, 모드 id) — 결정적
    pub fn subscribers(&self, kind: i32, phase: i32) -> Vec<usize> {
        let mut v: Vec<(i32, &str, usize)> = Vec::new();
        for (mi, m) in self.mods.iter().enumerate() {
            let (Some(store), Some(_)) = (m.store.as_ref(), m.ev_fn.as_ref()) else { continue };
            if let Some(&(_, _, prio)) = store.data().v6.subs.iter().find(|(k, ph, _)| *k == kind && ph & phase != 0) {
                v.push((prio, m.manifest.id.as_str(), mi));
            }
        }
        v.sort();
        v.into_iter().map(|(_, _, mi)| mi).collect()
    }

    /// 종류마다 구독 단계 비트 합
    pub fn sub_mask(&self) -> [u8; 32] {
        let mut mask = [0u8; 32];
        for m in &self.mods {
            let (Some(store), Some(_)) = (m.store.as_ref(), m.ev_fn.as_ref()) else { continue };
            for &(k, ph, _) in &store.data().v6.subs {
                if (1..32).contains(&k) {
                    mask[k as usize] |= ph as u8;
                }
            }
        }
        mask
    }

    /// 살아 있는 모드의 명령 (모드 순서, 같은 이름은 먼저 올라온 모드 것 — 뒤 것은 버림)
    pub fn mod_cmds(&self) -> Vec<super::event::ModCmd> {
        let mut out: Vec<super::event::ModCmd> = Vec::new();
        for (mi, m) in self.mods.iter().enumerate() {
            let (Some(store), Some(_)) = (m.store.as_ref(), m.ev_fn.as_ref()) else { continue };
            for (k, (name, perm)) in store.data().v6.cmds.iter().enumerate() {
                if out.iter().any(|c| c.name == *name) {
                    continue;
                }
                // ---- isplug ---- 플러그인 명령: 권한 노드·별칭 (src/plugin)
                let meta = store.data().plugin.as_ref().and_then(|p| p.cmds.get(&(k as i32)));
                let node = meta.and_then(|x| x.node.clone());
                let deny = meta.and_then(|x| x.deny.clone());
                let plugin = m.plugin.is_some();
                out.push(super::event::ModCmd { name: name.clone(), mi, local: k as i32, perm: *perm, node: node.clone(), deny: deny.clone(), plugin });
                for a in meta.map(|x| x.aliases.as_slice()).unwrap_or(&[]) {
                    if !out.iter().any(|c| c.name == *a) {
                        out.push(super::event::ModCmd { name: a.clone(), mi, local: k as i32, perm: *perm, node: node.clone(), deny: deny.clone(), plugin });
                    }
                }
            }
        }
        out
    }

    /// 모든 모드의 마법 부여 이름 (내린 모드 것도 — 아이템에 남은 단계는 읽혀야 한다)
    pub fn mod_enchs(&self) -> Vec<(String, i32)> {
        self.mods.iter().filter_map(|m| m.store.as_ref()).flat_map(|s| s.data().v6.enchs.clone()).collect()
    }

    /// ---- mods v6 컨테이너 ---- 모드 키-값 저장소를 세계 폴더로 (save_all). 내린 모드의 저장소도 남긴다(내릴 때 따로 둠)
    pub fn save_stores(&mut self) {
        for m in &mut self.mods {
            let st = match m.store.as_mut() {
                Some(s) => &mut s.data_mut().store,
                None => &mut m.dead_store,
            };
            if let Err(e) = st.save() {
                eprintln!("[isrv] v6 저장소 {} 저장 실패: {e}", m.manifest.id);
            }
        }
    }

    /// 시험: 모드 저장소
    pub fn store_of(&self, id: &str) -> Option<&super::store::Store> {
        self.mods.iter().find(|m| m.manifest.id == id).and_then(|m| m.store.as_ref().map(|s| &s.data().store))
    }

    pub fn alive(&self) -> impl Iterator<Item = &SrvMod> {
        self.mods.iter().filter(|m| m.alive())
    }

    // ------------------------------------------------------------ ---- isplug ---- 서버 플러그인 (src/plugin)

    /// 플러그인 하나를 끈다: `mc_plugin_disable`(있으면, 보통 호출 마감 안에서) → 실행기를 버린다.
    /// 스케줄러 작업·구독·명령은 실행기와 함께 사라진다. 자리(순번)는 그대로 남는다 (`/plugin enable` 이 같은 자리에 다시 올린다)
    pub fn disable_plugin(&mut self, srv: usize, mi: usize, why: &str) {
        let _p4 = self.p4_scope();
        let Some(m) = self.mods.get_mut(mi) else { return };
        if !m.alive() {
            return;
        }
        let hard = m.hard_ticks;
        if let (Some(f), Some(store)) = (m.disable_fn.clone(), m.store.as_mut()) {
            store.data_mut().srv = srv;
            store.data_mut().v7.arm(m.budget);
            let t = arm_call(store, hard);
            let r = f.call(&mut *store, ());
            disarm_call(store, t);
            store.data_mut().srv = 0;
            if let Err(e) = r {
                eprintln!("[isrv] 플러그인 `{}` mc_plugin_disable {} — 그래도 끈다", m.manifest.id, trap_reason(&e));
            }
        }
        if let Some(s) = m.store.as_mut() {
            m.dead_store = std::mem::take(&mut s.data_mut().store);
        }
        m.store = None;
        m.tick = None;
        m.hook = None;
        m.ent_hook = None;
        m.item_hook = None;
        m.ev_fn = None;
        m.container_hook = None;
        m.disable_fn = None;
        m.svc_fn = None;
        m.dead = Some(why.to_string());
        eprintln!("[isrv] 플러그인 `{}` 끔: {why}", m.manifest.id);
    }

    /// 같은 자리에 새로 올린 것을 넣는다 (다시 불러오기·켜기)
    pub fn replace(&mut self, mi: usize, m: SrvMod) {
        if mi < self.mods.len() {
            self.mods[mi] = m;
        }
    }

    /// 이번 틱에 할 스케줄러 작업 (실행기 순번, 작업 번호, 꼬리표) — 셈만 하고 부르지는 않는다 (부르는 건 사건 TASK)
    pub fn due_tasks(&mut self) -> Vec<(usize, i32, i32)> {
        let mut out = Vec::new();
        for (mi, m) in self.mods.iter_mut().enumerate() {
            let Some(p) = m.store.as_mut().and_then(|s| s.data_mut().plugin.as_mut()) else { continue };
            for (id, tag) in p.step() {
                out.push((mi, id, tag));
            }
        }
        out
    }

    /// 이 구독자가 MONITOR 인가 (플러그인 + priority ≥ [`crate::plugin::prio::MONITOR`]) — 보기만, 막기·고치기 못 함
    pub fn monitor(&self, mi: usize, kind: i32) -> bool {
        let Some(m) = self.mods.get(mi) else { return false };
        if m.plugin.is_none() {
            return false;
        }
        m.store.as_ref().is_some_and(|s| s.data().v6.subs.iter().any(|&(k, _, p)| k == kind && p >= crate::plugin::prio::MONITOR))
    }

    /// 플러그인 상태 (명령 설명·작업 수 — /plugin info)
    pub fn plugin_state(&self, mi: usize) -> Option<&crate::plugin::PlugSt> {
        self.mods.get(mi)?.store.as_ref()?.data().plugin.as_ref()
    }

    /// 살아 있는 플러그인의 구독 수
    pub fn sub_count(&self, mi: usize) -> usize {
        self.mods.get(mi).and_then(|m| m.store.as_ref()).map(|s| s.data().v6.subs.len()).unwrap_or(0)
    }
}

/// 서명 파일: 매니페스트 `sig` 칸(폴더 기준 이름) 또는 `<wasm 이름>.sig`
fn sig_beside(path: &Path, wasm: &[u8]) -> Option<String> {
    let named = super::custom_section(wasm, super::SECTION)
        .ok()
        .flatten()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(b).ok())
        .and_then(|v| v.get("sig").and_then(|s| s.as_str()).filter(|s| !s.is_empty() && !s.contains('/') && !s.contains("..")).map(String::from));
    let p = match named {
        Some(n) => path.with_file_name(n),
        None => {
            let mut s = path.as_os_str().to_os_string();
            s.push(".sig");
            PathBuf::from(s)
        }
    };
    std::fs::read_to_string(p).ok().filter(|s| s.len() <= 8192)
}

/// 클라와 같은 disabled.json (모드 id 목록)
fn read_disabled(dir: &Path) -> std::collections::HashSet<String> {
    std::fs::read(dir.join("disabled.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok())
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v5::testkit::{wat, T};

    fn dirs(tag: &str) -> (PathBuf, PathBuf) {
        let base = crate::scratch().join(format!("v5run-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (m, w) = (base.join("mods"), base.join("world"));
        std::fs::create_dir_all(&m).unwrap();
        std::fs::create_dir_all(&w).unwrap();
        (m, w)
    }

    fn put(dir: &Path, file: &str, t: &T) -> Vec<u8> {
        let b = wat::parse_str(wat(t)).unwrap();
        std::fs::write(dir.join(file), &b).unwrap();
        b
    }

    #[test]
    fn 빈_등록_모드를_올린다() {
        let (m, w) = dirs("empty");
        put(&m, "ex.wasm", &T { id: "ex", blocks: &["ore"], items: &["gem"], ..Default::default() });
        // v1~v4 모드(mc_common_init 없음)·클라 전용은 건너뛴다
        std::fs::write(m.join("old.wasm"), wat::parse_str(r#"(module (memory (export "memory") 1) (func (export "mc_abi") (result i32) i32.const 4) (@custom "mc189-mod" "{\"id\":\"old\"}"))"#).unwrap()).unwrap();
        put(&m, "cl.wasm", &T { id: "cl", blocks: &["x"], extra_json: r#","side":"client""#, ..Default::default() });
        let r = Runner::open(&m, &w, 2.0);
        assert_eq!(r.mods.len(), 1, "{:?}", r.failed);
        let ex = &r.mods[0];
        assert_eq!(ex.reg.entries, vec![(Kind::Block, "ex:ore".to_string()), (Kind::Item, "ex:gem".to_string())]);
        assert!(r.failed.is_empty());
        let _ = std::fs::remove_dir_all(m.parent().unwrap());
    }

    #[test]
    fn 로드_거부() {
        let (m, w) = dirs("reject");
        put(&m, "a.wasm", &T { id: "a", abi: 4, ..Default::default() });
        put(&m, "b.wasm", &T { id: "b", imports: r#"(import "mc_zzz" "f" (func))"#, ..Default::default() });
        put(&m, "c.wasm", &T { id: "c", imports: r#"(import "mc_srv" "nope" (func))"#, ..Default::default() });
        put(&m, "d.wasm", &T { id: "d", extra_json: r#","requires":{"zz":">=1"}"#, ..Default::default() });
        // 등록은 mc_common_init 안에서만 (mc_server_init 에서 부르면 -1 → 아니면 트랩)
        put(&m, "e.wasm", &T { id: "e", body: r#"(func (export "mc_server_init") (if (i32.ne (call $reg_block (i32.const 0) (i32.const 1)) (i32.const -1)) (then unreachable)))"#, ..Default::default() });
        put(&m, "f.wasm", &T { id: "f", blocks: &["Bad"], common_extra: "", ..Default::default() });
        let r = Runner::open(&m, &w, 2.0);
        let failed: Vec<&str> = r.failed.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(failed, vec!["a.wasm", "b.wasm", "c.wasm", "d.wasm"], "{:?}", r.failed);
        assert!(r.failed[0].1.contains("mc_abi = 5"));
        // e 는 올라온다 (밖에서 부른 등록은 -1), f 의 틀린 이름은 등록 안 됨
        let ids: Vec<&str> = r.mods.iter().map(|m| m.manifest.id.as_str()).collect();
        assert_eq!(ids, vec!["e", "f"]);
        assert!(r.mods[1].reg.entries.is_empty());
        let _ = std::fs::remove_dir_all(m.parent().unwrap());
    }

    #[test]
    fn 트랩_무한루프_클라import_는_그_모드만_내린다() {
        let (m, w) = dirs("trap");
        put(&m, "a_trap.wasm", &T { id: "a_trap", server_tick: Some("unreachable"), ..Default::default() });
        put(&m, "b_loop.wasm", &T { id: "b_loop", server_tick: Some("(loop $l (br $l))"), ..Default::default() });
        put(&m, "c_client.wasm", &T { id: "c_client", imports: r#"(import "mc" "chat_show" (func $cs (param i32 i32) (result i32)))"#, server_tick: Some("(drop (call $cs (i32.const 0) (i32.const 1)))"), ..Default::default() });
        put(&m, "d_ok.wasm", &T { id: "d_ok", blocks: &["ok"], server_tick: Some(""), ..Default::default() });
        let mut r = Runner::open(&m, &w, 2.0);
        assert_eq!(r.mods.len(), 4, "{:?}", r.failed);
        let t = Instant::now();
        r.tick();
        // 무한 루프는 epoch 마감에서 끊긴다 (서버 틱을 멈추지 않는다)
        assert!(t.elapsed() < Duration::from_millis(500), "{:?}", t.elapsed());
        // ---- regfix ---- 트랩은 바로 내리고, 마감에 끊긴 무한 루프는 그 호출만 실패 → 10 초 안 3 번째에 내린다
        let dead: Vec<&str> = r.mods.iter().filter(|m| !m.alive()).map(|m| m.manifest.id.as_str()).collect();
        assert_eq!(dead, vec!["a_trap", "c_client"]);
        r.tick();
        assert!(r.mods.iter().find(|m| m.manifest.id == "b_loop").unwrap().alive());
        r.tick();
        let dead: Vec<(&str, &str)> = r.mods.iter().filter_map(|m| m.dead.as_deref().map(|d| (m.manifest.id.as_str(), d))).collect();
        assert_eq!(dead.len(), 3, "{dead:?}");
        assert!(dead.iter().any(|(id, d)| *id == "b_loop" && d.contains("너무 오래")), "{dead:?}");
        assert!(r.mods.iter().find(|m| m.manifest.id == "d_ok").unwrap().alive());
        for _ in 0..30 {
            r.tick();
        }
        assert!(r.mods.iter().find(|m| m.manifest.id == "d_ok").unwrap().alive());
        // 내린 모드도 등록은 남는다
        assert_eq!(r.mods.len(), 4);
        let _ = std::fs::remove_dir_all(m.parent().unwrap());
    }

    /// ---- ek1206 (EK-10) ---- 서버 훅에서 `mc.config_get`·`config_set` 은 트랩이 아니다 (서버 주인 config.json 을 읽고 쓴다)
    #[test]
    fn 서버에서_config_get_set_은_트랩이_아니다() {
        let (m, w) = dirs("cfg");
        let fd = w.join("gesshoku").join("cfgm");
        std::fs::create_dir_all(&fd).unwrap();
        std::fs::write(fd.join(SRV_CONFIG), r#"{"speed":"12","n":3}"#).unwrap();
        // 30000 = "speed", 30008 = "n", 30016 = "nope", 30024 = "k", 30032 = "v1" · 읽은 값은 31000 에
        let body = r#"(data (i32.const 30000) "speed") (data (i32.const 30008) "n") (data (i32.const 30016) "nope") (data (i32.const 30024) "k") (data (i32.const 30032) "v1")"#;
        let tick = "(if (i32.ne (call $cg (i32.const 30000) (i32.const 5) (i32.const 31000) (i32.const 64)) (i32.const 2)) (then unreachable))
            (if (i32.ne (i32.load16_u (i32.const 31000)) (i32.const 0x3231)) (then unreachable))
            (if (i32.ne (call $cg (i32.const 30008) (i32.const 1) (i32.const 31000) (i32.const 64)) (i32.const 1)) (then unreachable))
            (if (i32.ne (call $cg (i32.const 30016) (i32.const 4) (i32.const 31000) (i32.const 64)) (i32.const -1)) (then unreachable))
            (call $cs (i32.const 30024) (i32.const 1) (i32.const 30032) (i32.const 2))
            (if (i32.ne (call $cg (i32.const 30024) (i32.const 1) (i32.const 31000) (i32.const 64)) (i32.const 2)) (then unreachable))";
        let imports = r#"(import "mc" "config_get" (func $cg (param i32 i32 i32 i32) (result i32))) (import "mc" "config_set" (func $cs (param i32 i32 i32 i32)))"#;
        put(&m, "cfgm.wasm", &T { id: "cfgm", imports, server_tick: Some(tick), body, ..Default::default() });
        let mut r = Runner::open(&m, &w, 2.0);
        assert_eq!(r.mods.len(), 1, "{:?}", r.failed);
        r.tick();
        r.tick();
        assert!(r.mods[0].alive(), "{:?}", r.mods[0].dead);
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(fd.join(SRV_CONFIG)).unwrap()).unwrap();
        assert_eq!(v["k"], "v1");
        assert_eq!(v["speed"], "12");
        let _ = std::fs::remove_dir_all(m.parent().unwrap());
    }

    #[test]
    fn 예산을_이어서_넘기면_내린다() {
        let (m, w) = dirs("budget");
        // 약 수십만 번 도는 고리 (0.001 ms 예산은 반드시 넘긴다)
        let body = "(local $i i32) (local.set $i (i32.const 200000)) (loop $l (local.set $i (i32.sub (local.get $i) (i32.const 1))) (br_if $l (local.get $i)))";
        put(&m, "slow.wasm", &T { id: "slow", server_tick: Some(body), ..Default::default() });
        let mut r = Runner::open(&m, &w, 0.001);
        for k in 0..STRIKES_MAX {
            assert!(r.mods[0].alive(), "틱 {k} 에 벌써 내림");
            r.tick();
        }
        assert!(r.mods[0].dead.as_deref().unwrap().contains("예산"), "{:?}", r.mods[0].dead);
        let _ = std::fs::remove_dir_all(m.parent().unwrap());
    }

    #[test]
    fn 파일은_세계_gesshoku_모드id_아래만() {
        let (m, w) = dirs("files");
        let body = r#"
  (data (i32.const 200) "save/a.txt")
  (data (i32.const 220) "hello")
  (data (i32.const 240) "../x")
  (func (export "mc_server_init")
    (if (i32.ne (call $fw (i32.const 200) (i32.const 10) (i32.const 220) (i32.const 5)) (i32.const 0)) (then unreachable))
    (if (i32.ne (call $fw (i32.const 240) (i32.const 4) (i32.const 220) (i32.const 5)) (i32.const -1)) (then unreachable))
    (if (i32.ne (call $fr (i32.const 200) (i32.const 10) (i32.const 300) (i32.const 64)) (i32.const 5)) (then unreachable))
    (if (i32.ne (i32.load8_u (i32.const 300)) (i32.const 104)) (then unreachable)))"#;
        let imports = r#"(import "mc_srv" "file_write" (func $fw (param i32 i32 i32 i32) (result i32)))
  (import "mc_srv" "file_read" (func $fr (param i32 i32 i32 i32) (result i32)))"#;
        put(&m, "fs.wasm", &T { id: "fs", imports, body, ..Default::default() });
        let r = Runner::open(&m, &w, 2.0);
        assert_eq!(r.mods.len(), 1, "{:?}", r.failed);
        assert_eq!(std::fs::read_to_string(w.join("gesshoku/fs/save/a.txt")).unwrap(), "hello");
        assert!(!w.join("gesshoku/x").exists() && !w.join("x").exists());
        let _ = std::fs::remove_dir_all(m.parent().unwrap());
    }

    /// ---- rtmpack ---- mc_srv_pack: mc_server_init 안에서 `<모드폴더>/packs/<id>/` 의 zip 을 나열·열기·찾기·읽기 (클라 draw3 와 같은 결과 규칙)
    #[test]
    fn 서버_팩_읽기() {
        use std::io::Write;
        let (m, w) = dirs("srvpack");
        let pd = m.join("packs/sp");
        std::fs::create_dir_all(&pd).unwrap();
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("assets/a/ModelTrain_x.json", o).unwrap();
        z.write_all(br#"{"trainName":"x"}"#).unwrap();
        z.start_file("assets/a/b.txt", o).unwrap();
        z.write_all(b"bb").unwrap();
        std::fs::write(pd.join("p1.zip"), z.finish().unwrap().into_inner()).unwrap();
        let body = r#"
  (data (i32.const 200) "p1.zip")
  (data (i32.const 220) "assets/a/Model")
  (data (i32.const 240) "assets/a/ModelTrain_x.json")
  (data (i32.const 280) "nope.zip")
  (global $h (mut i32) (i32.const 0))
  (func (export "mc_server_init")
    (i32.store (i32.const 1000) (call $list (i32.const 1100) (i32.const 64)))
    (global.set $h (call $open (i32.const 200) (i32.const 6)))
    (i32.store (i32.const 1004) (global.get $h))
    (i32.store (i32.const 1008) (call $find (global.get $h) (i32.const 220) (i32.const 14) (i32.const 1200) (i32.const 128)))
    (i32.store (i32.const 1012) (call $read (global.get $h) (i32.const 240) (i32.const 26) (i32.const 1400) (i32.const 4)))
    (i32.store (i32.const 1016) (call $read (global.get $h) (i32.const 240) (i32.const 26) (i32.const 1400) (i32.const 64)))
    (i32.store (i32.const 1020) (call $open (i32.const 280) (i32.const 8)))
    (i32.store (i32.const 1024) (call $close (global.get $h)))
    (i32.store (i32.const 1028) (call $close (global.get $h))))"#;
        let imports = r#"(import "mc_srv_pack" "list" (func $list (param i32 i32) (result i32)))
  (import "mc_srv_pack" "open" (func $open (param i32 i32) (result i32)))
  (import "mc_srv_pack" "close" (func $close (param i32) (result i32)))
  (import "mc_srv_pack" "find" (func $find (param i32 i32 i32 i32 i32) (result i32)))
  (import "mc_srv_pack" "read" (func $read (param i32 i32 i32 i32 i32) (result i32)))"#;
        put(&m, "sp.wasm", &T { id: "sp", imports, body, abi: 7, ..Default::default() });
        let mut r = Runner::open(&m, &w, 2.0);
        assert_eq!(r.mods.len(), 1, "{:?}", r.failed);
        let st = r.mods[0].store.as_mut().unwrap();
        let mem = st.data().memory.unwrap();
        let b = mem.data(&*st);
        let at = |o: usize| i32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        assert_eq!(at(1000), 6, "list = \"p1.zip\"");
        assert_eq!(&b[1100..1106], b"p1.zip");
        assert!(at(1004) > 0, "open");
        assert_eq!(&b[1200..1200 + at(1008) as usize], b"assets/a/ModelTrain_x.json");
        assert_eq!(at(1012), -17, "자리 모자라면 −필요");
        assert_eq!(at(1016), 17);
        assert_eq!(&b[1400..1417], br#"{"trainName":"x"}"#);
        assert_eq!(at(1020), -1, "없는 팩");
        assert_eq!((at(1024), at(1028)), (0, -1), "닫기 두 번");
        // abi 5 모드는 mc_srv_pack 을 못 쓴다
        let (m2, w2) = dirs("srvpack5");
        put(&m2, "s5.wasm", &T { id: "s5", imports, abi: 5, ..Default::default() });
        let r2 = Runner::open(&m2, &w2, 2.0);
        assert!(r2.mods.is_empty() && !r2.failed.is_empty());
        let _ = std::fs::remove_dir_all(m.parent().unwrap());
        let _ = std::fs::remove_dir_all(m2.parent().unwrap());
    }

    /// ---- sbwengine ---- 서버 스레드가 밖에서 멈춘 것(재움 = CPU 안 씀)은 마감·예산에 안 든다 — 벽시계로는 6 ms 마감을 넘는 30 ms
    #[test]
    fn 재운_스레드는_안_내리고_바쁜_고리는_내린다() {
        let (m, w) = dirs("cpuwatch");
        let imp = r#"(import "mc_test" "sleep_ms" (func $sl (param i32)))"#;
        put(&m, "a_sleep.wasm", &T { id: "a_sleep", imports: imp, server_tick: Some("(call $sl (i32.const 30))"), ..Default::default() });
        put(&m, "b_spin.wasm", &T { id: "b_spin", server_tick: Some("(loop $l (br $l))"), ..Default::default() });
        let mut r = Runner::open(&m, &w, 2.0);
        assert_eq!(r.mods.len(), 2, "{:?}", r.failed);
        for _ in 0..(STRIKES_MAX + 5) {
            r.tick();
        }
        let a = r.mods.iter().find(|m| m.manifest.id == "a_sleep").unwrap();
        assert!(a.alive(), "재운 모드가 내려감: {:?}", a.dead);
        assert_eq!(a.strikes, 0, "재운 시간은 예산에 안 든다");
        let b = r.mods.iter().find(|m| m.manifest.id == "b_spin").unwrap();
        assert!(b.dead.as_deref().is_some_and(|d| d.contains("너무 오래")), "{:?}", b.dead);
        let _ = std::fs::remove_dir_all(m.parent().unwrap());
    }

    /// ---- regfix ---- 한 번 느린 호출(마감에 끊김)은 그 호출만 실패하고 모드는 산다 — 끊긴 줄에 모드 함수·마지막 호스트 호출.
    /// 계속 끝없이 도는 모드는 결국 내려간다 (10 초 안 3 번째)
    #[test]
    fn 한_번_끊긴_호출은_살고_계속_돌면_내린다() {
        let (m, w) = dirs("cutonce");
        let imp = r#"(import "mc_srv" "log" (func $log (param i32 i32) (result i32)))"#;
        // 첫 틱에만 log 를 부르고 끝없이 돈다 (컴이 잠깐 느렸던 판처럼 한 번만 마감을 넘김), 그 뒤는 바로 끝
        let once = r#"(global $n (mut i32) (i32.const 0))
  (func $spin (loop $l (br $l)))
  (func (export "mc_server_tick") (if (i32.eqz (global.get $n)) (then (global.set $n (i32.const 1)) (drop (call $log (i32.const 0) (i32.const 1))) (call $spin))))"#;
        put(&m, "a_once.wasm", &T { id: "a_once", imports: imp, body: once, ..Default::default() });
        let always = r#"(func $spin (loop $l (br $l)))
  (func (export "mc_server_tick") (drop (call $log (i32.const 0) (i32.const 1))) (call $spin))"#;
        put(&m, "b_always.wasm", &T { id: "b_always", imports: imp, body: always, ..Default::default() });
        let mut r = Runner::open(&m, &w, 2.0);
        assert_eq!(r.mods.len(), 2, "{:?}", r.failed);
        r.tick();
        let a = &r.mods[0];
        assert!(a.alive(), "{:?}", a.dead);
        let line = a.last_cut.as_deref().unwrap();
        eprintln!("한 번 끊긴 줄: {line}");
        assert!(line.contains("mc_server_tick") && line.contains("이 호출만 실패") && line.contains("1/3"), "{line}");
        assert!(line.contains("모드 함수 spin") && line.contains("마지막 호스트 호출 mc_srv.log (이 호출에서 호스트 1 번)"), "{line}");
        for _ in 0..(STRIKES_MAX + 5) {
            r.tick();
        }
        assert!(r.mods[0].alive(), "한 번 느렸던 모드가 내려감: {:?}", r.mods[0].dead);
        assert_eq!(r.mods[0].strikes, 0);
        let b = &r.mods[1];
        let d = b.dead.as_deref().expect("끝없이 도는 모드는 내려가야");
        eprintln!("내린 줄: {d}");
        assert!(d.contains("너무 오래") && d.contains("3/3") && d.contains("마지막 호스트 호출 mc_srv.log"), "{d}");
        let _ = std::fs::remove_dir_all(m.parent().unwrap());
    }

    /// ---- sbwengine ---- 예산 넘김은 「이어서」 STRIKES_MAX 번만 내린다 — 중간에 한 번 예산 안 틱이 끼면 다시 센다.
    /// 블록·엔티티·아이템·컨테이너 훅도 같은 창(m.used)에 들어가 같은 규칙
    #[test]
    fn 스트라이크는_이어질_때만() {
        let (m, w) = dirs("strikes");
        // 틱 번호 g: (g % 20 == 19) 면 쉼, 아니면 수 ms 바쁜 고리. 뒤 (g >= 60) 는 쉬지 않음
        let body = r#"(local $i i32)
      (global.set $g (i32.add (global.get $g) (i32.const 1)))
      (if (i32.or (i32.ne (i32.rem_u (global.get $g) (i32.const 20)) (i32.const 19)) (i32.ge_u (global.get $g) (i32.const 60))) (then
        (local.set $i (i32.const 20000000))
        (loop $l (local.set $i (i32.sub (local.get $i) (i32.const 1))) (br_if $l (local.get $i)))))"#;
        put(&m, "s.wasm", &T { id: "s", body: "(global $g (mut i32) (i32.const -1))", server_tick: Some(body), ..Default::default() });
        let mut r = Runner::open(&m, &w, 2.0);
        assert_eq!(r.mods.len(), 1, "{:?}", r.failed);
        r.mods[0].hard_ticks = 2000; // 바쁜 고리 하나가 마감에 안 걸리게 (예산 2 ms 는 넘긴다)
        for k in 0..60 {
            r.tick();
            assert!(r.mods[0].alive(), "틱 {k}: 19 번 넘기고 쉬었는데 내려감 {:?}", r.mods[0].dead);
        }
        for _ in 0..STRIKES_MAX {
            r.tick();
        }
        assert!(r.mods[0].dead.as_deref().is_some_and(|d| d.contains("예산")), "{:?}", r.mods[0].dead);
        let _ = std::fs::remove_dir_all(m.parent().unwrap());
    }

    #[test]
    fn 경로_검사() {
        assert!(safe_rel("a.json").is_some());
        assert!(safe_rel("d/e/f.bin").is_some());
        assert!(safe_rel("../x").is_none());
        assert!(safe_rel("/x").is_none());
        assert!(safe_rel("a//b").is_none());
        assert!(safe_rel("A").is_none());
        assert!(safe_rel("a/b/c/d/e").is_none());
    }
}
