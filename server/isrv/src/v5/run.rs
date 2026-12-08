//! isrv 쪽 v5 모드 실행기 (mods-v5.md §6). 클라(src/mods/host.rs)와 같은 wasmtime 설정:
//! epoch 끊기(1 ms 타이머, 호출 마감 6틱) · 모드마다 선형 메모리 64 MiB · 인스턴스 1 · 메모리 1 · 표 4.
//!
//! - 링크: `mc_reg`(등록·블록 정의, `mc_common_init` 안에서만) · `mc_srv`(서버 전용: 로그·세계 폴더 파일) 만 진짜 함수다.
//!   클라 import 모듈(`mc`·`mc_fx`·`mc_anim`·`mc_render`·`mc_caps`)은 **링크하지 않고 부르면 트랩** — 그 모드만 내린다.
//!   그 밖의 모듈·이름은 로드 실패.
//! - 부르는 순서: `mc_abi`(=5) → `mc_common_init` → `mc_server_init`(있으면). 틱마다 `mc_server_tick`(있으면).
//! - 틱 예산: 모드마다 기본 2 ms. 넘긴 틱이 [`STRIKES_MAX`] 번 이어지면 내린다. 무한 루프는 epoch 마감(6 ms 이상)에서 끊겨 바로 내린다.
//!   트랩도 그 모드만 내린다. 서버 틱은 계속 돈다.
//! - 파일: 세계 폴더 `gesshoku/<모드id>/` 아래만 (`mc_srv.file_read`·`file_write`). 네트워크 없음.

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
    pub(super) v6: super::srvevent::ModEv,
    /// ---- mods v6 컨테이너 ---- 이 세계의 모드 키-값 저장소 (`mc_store`)
    pub(super) store: super::store::Store,
    /// ---- mods v7 몸 ---- 이 호출의 남은 예산 (`mc_srv_body.budget_left_us`)
    pub(crate) v7: crate::v7::ride::CallBudget,
    /// ---- rtmpack ---- `mc_srv_pack` 열린 팩 (docs/lanes/rtm-pack.md)
    pub(crate) packs: crate::v7::pack::Packs,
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
    // ---- mods v6 정책 ---- 이 모드의 틱 예산·epoch 마감 (기본 = Runner 것, `v6.tick_budget_ms.<id>` 로 바꿈)
    pub budget: Duration,
    hard_ticks: u64,
    /// ---- mods v7 몸 ---- mc_abi 7 모드만: 예산 저금 (mods-v7.md §6)
    pub v7: bool,
    pub bank: Duration,
}

impl SrvMod {
    pub fn alive(&self) -> bool {
        self.dead.is_none()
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
    store.epoch_deadline_trap();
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

fn trap_reason(e: &wasmtime::Error) -> String {
    match e.downcast_ref::<Trap>() {
        Some(Trap::Interrupt) => "너무 오래 걸려".into(),
        Some(t) => format!("오류({t})로"),
        None => format!("오류({e:#})로"),
    }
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
    l.func_wrap(super::MOD_REG, "block", reg_fn(Kind::Block)).unwrap();
    l.func_wrap(super::MOD_REG, "item", reg_fn(Kind::Item)).unwrap();
    // 2단계: 블록 정의 JSON (v5/block.rs) — 클라 src/mods/v5.rs 와 같은 함수(Reg::add_def)
    l.func_wrap(super::MOD_REG, "block_def", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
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
    l.func_wrap(super::MOD_SRV, "log", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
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
    l.func_wrap(super::MOD_SRV, "file_read", |mut c: Caller<'_, SState>, pp: i32, pl: i32, op: i32, ol: i32| -> i32 {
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
    l.func_wrap(super::MOD_SRV, "file_write", |mut c: Caller<'_, SState>, pp: i32, pl: i32, dp: i32, dl: i32| -> i32 {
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
    l.func_wrap(super::MOD_REG, "entity_def", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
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
    l.func_wrap(super::MOD_REG, "creative_tab", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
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
    for (name, item) in [("item_def", true), ("recipe", false)] {
        l.func_wrap(super::MOD_REG, name, move |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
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
    // ---- mods v6 컨테이너 ---- mc_container · mc_store
    super::container::link(&mut l);
    l
}

/// import 검사: 서버 모듈은 아는 이름만, 클라 모듈은 (트랩으로) 통과, 그 밖은 거부
fn check_imports(m: &Module) -> Result<(), String> {
    for i in m.imports() {
        let (md, n) = (i.module(), i.name());
        let ok = match md {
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

impl Runner {
    fn p4_scope(&mut self) -> crate::p4_runtime::Scope {
        let stores = self.mods.iter_mut().filter_map(|m| { let s=m.store.as_mut()?; let mem=s.data().memory; Some((s,m.p4.clone(),m.alloc.clone(),mem)) }).collect();
        // 호출 중 모드 벡터는 고정. 현재 모드 외의 Store는 빌리지 않는다.
        unsafe { crate::p4_runtime::Scope::new(stores) }
    }

    /// 모드 폴더의 v5 모드(서버에서 도는 것)를 모두 올린다. v1~v4 모드·`side = client` 는 건너뛴다
    pub fn open(mods_dir: &Path, world_dir: &Path, budget_ms: f64) -> Runner {
        let engine = Engine::new(&engine_config()).expect("wasmtime Engine");
        let linker = base_linker(&engine);
        let budget_ms = if budget_ms.is_finite() && budget_ms > 0.0 { budget_ms } else { DEFAULT_BUDGET_MS };
        let mut r = Runner {
            engine,
            linker,
            mods: Vec::new(),
            failed: Vec::new(),
            budget: Duration::from_secs_f64(budget_ms / 1000.0),
            hard_ticks: CALL_TICKS.max(budget_ms.ceil() as u64 * 3),
            _ticker: None,
            packs_dir: Some(mods_dir.to_path_buf()),
        };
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
        self.ensure_ticker();
        let module = Module::new(&self.engine, &wasm).map_err(|e| format!("컴파일 실패: {e}"))?;
        check_imports(&module)?;
        // ---- mods v6 정책 ---- 매니페스트 `groups` 밖 그룹의 import 는 링크 거부 (v1~v5 모드는 선언 없이 그대로)
        crate::v6::check_link(module.imports().map(|i| (i.module(), i.name())), crate::v6::wasm_groups(&wasm)?)?;
        let mut linker = self.linker.clone();
        // ---- sdkdx ---- 클라 모듈 `mc.log` 만은 서버에서도 진짜로 (SDK 패닉 핸들러가 부른다 — 트랩이면 패닉 자리가 「모르는 import」에 묻힌다)
        if module.imports().any(|i| i.module() == "mc" && i.name() == "log") {
            linker
                .func_wrap("mc", "log", |mut c: Caller<'_, SState>, p: u32, n: u32| {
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
        Ok(SrvMod { manifest, file, sha256: super::sha256(&wasm), wasm: Arc::new(wasm), sig_json, reg, store: Some(store), p4, alloc, tick, hook, item_hook, ent_hook, ev_fn, ev_used: [Duration::ZERO; 32], ev_skipped: 0, container_hook, dead_store: Default::default(), used: Duration::ZERO, skipped: 0, dead: None, strikes: 0, budget: self.budget, hard_ticks: self.hard_ticks, v7: v == crate::v7::ABI_V7, bank: Duration::ZERO })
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
                store.set_epoch_deadline(hard);
                let t = Instant::now();
                let r = f.call(&mut *store, ());
                el = t.elapsed();
                store.data_mut().srv = 0;
                if let Err(e) = r {
                    Self::kill(m, format!("mc_server_tick {}", trap_reason(&e)));
                    continue;
                }
            }
            let total = m.used + el;
            // ---- mods v7 몸 ---- v7 모드: 남은 몫은 저금, 넘긴 창은 저금으로 갚고 바닥나면 스트라이크 (v5/v6 모드는 예전 그대로)
            let over = if m.v7 {
                let (b, strike) = crate::v7::bank_close(m.bank, budget, total);
                m.bank = b;
                strike
            } else {
                total > budget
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
        store.set_epoch_deadline(hard);
        let t = Instant::now();
        let r = f.call(&mut *store, (c.ev, local, c.x, c.y, c.z, c.meta as i32, c.a, c.b));
        m.used += t.elapsed();
        store.data_mut().srv = 0;
        match r {
            Ok(v) => v,
            Err(e) => {
                Self::kill(m, format!("mc_block_hook {} {}", c.ev, trap_reason(&e)));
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
        store.set_epoch_deadline(hard);
        let t = Instant::now();
        let r = f.call(&mut *store, args);
        m.used += t.elapsed();
        store.data_mut().srv = 0;
        match r {
            Ok(v) => v,
            Err(e) => {
                Self::kill(m, format!("mc_item_hook {} {}", args.0, trap_reason(&e)));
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
        store.set_epoch_deadline(hard);
        let t = Instant::now();
        let r = f.call(&mut *store, (ev, local, eid, src, by, amount));
        m.used += t.elapsed();
        store.data_mut().srv = 0;
        match r {
            Ok(v) => v,
            Err(e) => {
                Self::kill(m, format!("mc_ent_hook {ev} {}", trap_reason(&e)));
                0
            }
        }
    }

    // ---- mods v6 서버 ---- 사건 하나를 모드 하나에 (v5/event.rs 가 부른다). 블록 훅과 같은 예산 창 + 종류마다 틱 상한
    // (event::kind_cap_us). 다 썼으면 건너뜀(0), 트랩·epoch 넘김은 그 모드만 내림
    pub fn call_event(&mut self, srv: usize, mi: usize, kind: i32, phase: i32) -> i32 {
        let _p4 = self.p4_scope();
        let (budget, hard) = (self.budget, self.hard_ticks);
        let Some(m) = self.mods.get_mut(mi) else { return 0 };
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
        store.set_epoch_deadline(hard);
        let t = Instant::now();
        let r = f.call(&mut *store, (kind, phase));
        let el = t.elapsed();
        m.used += el;
        m.ev_used[k] += el;
        store.data_mut().srv = 0;
        match r {
            Ok(v) => v,
            Err(e) => {
                Self::kill(m, format!("mc_server_event {kind}/{phase} {}", trap_reason(&e)));
                0
            }
        }
    }

    /// ---- mods v6 컨테이너 ---- 컨테이너 훅 하나 (v5/container.rs). 블록 훅과 같은 예산 창·트랩 규칙
    pub fn call_container_hook(&mut self, srv: usize, mi: usize, args: (i32, i32, i32, i32, i32, i32, i32)) -> i32 {
        let _p4 = self.p4_scope();
        let (budget, hard) = (self.budget, self.hard_ticks);
        let Some(m) = self.mods.get_mut(mi) else { return 0 };
        let (Some(f), Some(store)) = (m.container_hook.clone(), m.store.as_mut()) else { return 0 };
        if m.used > budget + m.bank {
            m.skipped += 1;
            return 0;
        }
        let room = (budget + m.bank).saturating_sub(m.used);
        store.data_mut().srv = srv;
        store.data_mut().v7.arm(room);
        store.set_epoch_deadline(hard);
        let t = Instant::now();
        let r = f.call(&mut *store, args);
        m.used += t.elapsed();
        store.data_mut().srv = 0;
        match r {
            Ok(v) => v,
            Err(e) => {
                Self::kill(m, format!("mc_container_hook {} {}", args.0, trap_reason(&e)));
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
                out.push(super::event::ModCmd { name: name.clone(), mi, local: k as i32, perm: *perm });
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
