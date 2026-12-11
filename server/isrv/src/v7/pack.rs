//! ---- rtmpack ---- 서버 모드 팩 읽기 — import 모듈 `mc_srv_pack` (isrv 만 링크, 클라는 트랩). docs/lanes/rtm-pack.md §2.
//!
//! 클라 `mc_draw3` 의 `pack_list`·`pack_open`·`pack_close`·`pack_find`·`pack_read` 와 **같은 시그니처·같은 결과 규칙**.
//! 서버도 RTM 모델팩 설정(ModelTrain_*.json 의 bogiePos·maxSpeed …)을 알아야 해서 연다 — 원본 ModelPackManager 는 서버·클라가 같은 팩을 읽는다.
//! - 폴더 = `<서버 모드 폴더>/packs/<모드 id>/` (클라와 같은 규칙, [`crate::modpack`] — 심링크 거부·크기 상한·읽기 전용).
//! - 쓰기·다른 폴더·네트워크 없음. 모드가 정보를 밖으로 내보낼 길이 아니다 (읽은 바이트는 모드 메모리로만).
//! - 아무 때나 부를 수 있다 (server_init·훅·틱). 틱·훅에서는 시간이 모드 예산에 그대로 든다 — 큰 팩은 server_init 에서 한 번 읽어 두는 것이 좋다.
//! - ---- rtmcompat ---- 초기화(mc_common_init·mc_server_init) 동안은 팩 호출에 쓴 CPU 시간을 init 마감에서 뺀다
//!   (클라 RTM-A 호스트 시간 빼기와 같은 생각, v5/run.rs `call_init`). 팩 13 개·RTM jar 2 개(json 2119 개)를 훑는 데
//!   실사용 환경에서 init 100 ms 를 넘어 mc_server_init 이 끊기고 rtm 아이템 228 개가 「없는 블록」이 됐다. 뺄 수 있는 합계는 [`INIT_CREDIT_MAX_NS`] 까지.
use crate::modpack::{self, Pack};
use crate::v5::run::{mem_of, slice, SState};
use std::path::PathBuf;
use std::time::Instant;
use wasmtime::{Caller, Linker};

pub const MODULE: &str = super::MOD_SRV_PACK;
pub const IMPORTS: &[&str] = super::SRV_PACK_IMPORTS;

/// ---- rtmcompat ---- 초기화 호출 하나에서 팩 읽기로 뺄 수 있는 CPU 시간 합계 (넘으면 그대로 센다)
pub const INIT_CREDIT_MAX_NS: u64 = 20_000_000_000;

/// ---- rtmcompat ---- 이 스레드가 쓴 CPU 시간 (ns). 바쁜 PC 에서 스레드가 밀려난 시간은 세지 않는다 (클라 host.rs 와 같은 시계)
#[cfg(target_os = "linux")]
pub fn thread_cpu_ns() -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: ts 는 살아 있는 지역 변수
    if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) } != 0 {
        return wall_ns();
    }
    ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64
}
#[cfg(not(target_os = "linux"))]
pub fn thread_cpu_ns() -> u64 {
    wall_ns()
}
fn wall_ns() -> u64 {
    static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

/// 모드 하나의 팩 상태 (SState 안)
#[derive(Default)]
pub struct Packs {
    /// 서버 모드 폴더 (`Runner::open` 이 정해 두고 `load` 가 넣는다 — mc_server_init 에서도 읽힌다)
    pub mods_dir: Option<PathBuf>,
    open: Vec<Option<Pack>>,
    /// ---- rtmcompat ---- 초기화 호출 중이면 지금까지 팩 읽기로 뺀 CPU ns
    init: Option<u64>,
}

impl Packs {
    pub fn new(mods_dir: Option<PathBuf>) -> Packs {
        Packs { mods_dir, open: Vec::new(), init: None }
    }
    /// ---- rtmcompat ---- 초기화 호출 시작 (v5/run.rs `call_init`)
    pub fn init_begin(&mut self) {
        self.init = Some(0);
    }
    /// 지금까지 뺀 CPU ns (초기화 중이 아니면 0)
    pub fn init_credit(&self) -> u64 {
        self.init.unwrap_or(0)
    }
    /// 초기화 호출 끝 → 뺀 CPU ns
    pub fn init_end(&mut self) -> u64 {
        self.init.take().unwrap_or(0)
    }
    fn count(&self) -> usize {
        self.open.iter().flatten().count()
    }
    fn put(&mut self, p: Pack) -> i32 {
        if let Some(i) = self.open.iter().position(Option::is_none) {
            self.open[i] = Some(p);
            return i as i32 + 1;
        }
        self.open.push(Some(p));
        self.open.len() as i32
    }
    fn get(&mut self, h: i32) -> Option<&mut Pack> {
        self.open.get_mut((h as usize).wrapping_sub(1))?.as_mut()
    }
}

fn text(mem: &[u8], p: i32, n: i32) -> Option<String> {
    if !(0..=4096).contains(&n) {
        return None;
    }
    String::from_utf8(slice(mem, p, n)?.to_vec()).ok()
}

/// 다 들어가면 쓴 바이트, 모자라면 −(필요 바이트)이고 아무것도 안 쓴다 (클라 read_out 규칙). 메모리 밖이면 -1
fn write_out(mem: &mut [u8], out: i32, cap: i32, b: &[u8]) -> i32 {
    if (cap as i64) < b.len() as i64 {
        return -(b.len() as i32);
    }
    let p = out as u32 as usize;
    match p.checked_add(b.len()).and_then(|e| mem.get_mut(p..e)) {
        Some(d) => {
            d.copy_from_slice(b);
            b.len() as i32
        }
        None => -1,
    }
}

/// ---- rtmcompat ---- 초기화 중 팩 호출에 쓴 CPU 시간을 모드 시간에서 뺀다
fn credit(c: &mut Caller<'_, SState>, cpu0: u64) {
    if let Some(got) = c.data_mut().packs.init.as_mut() {
        *got += thread_cpu_ns().saturating_sub(cpu0).min(INIT_CREDIT_MAX_NS.saturating_sub(*got));
    }
}

pub fn link(l: &mut Linker<SState>) {
    use crate::v5::hosttrace::HostLink;
    l.host(MODULE, "list", |mut c: Caller<'_, SState>, out: i32, cap: i32| -> i32 {
        let t0 = thread_cpu_ns();
        let r = (|| -> i32 {
            let Some((mem, st)) = mem_of(&mut c) else { return -1 };
            let names = match &st.packs.mods_dir {
                Some(d) => modpack::list(d, &st.id).join("\n"),
                None => String::new(),
            };
            write_out(mem, out, cap, names.as_bytes())
        })();
        credit(&mut c, t0);
        r
    })
    .unwrap();
    l.host(MODULE, "open", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let t0 = thread_cpu_ns();
        let r = (|| -> i32 {
            let Some((mem, st)) = mem_of(&mut c) else { return -1 };
            let Some(name) = text(mem, p, n) else { return -1 };
            let Some(dir) = st.packs.mods_dir.clone() else { return -1 };
            if st.packs.count() >= modpack::MAX_OPEN {
                return -1;
            }
            match Pack::open(&dir, &st.id, &name) {
                Ok(pk) => st.packs.put(pk),
                Err(e) => {
                    eprintln!("[isrv] 모드 {} mc_srv_pack.open: {e}", st.id);
                    -1
                }
            }
        })();
        credit(&mut c, t0);
        r
    })
    .unwrap();
    l.host(MODULE, "close", |mut c: Caller<'_, SState>, h: i32| -> i32 {
        let st = c.data_mut();
        match st.packs.open.get_mut((h as usize).wrapping_sub(1)).and_then(Option::take) {
            Some(_) => 0,
            None => -1,
        }
    })
    .unwrap();
    l.host(MODULE, "find", |mut c: Caller<'_, SState>, h: i32, p: i32, n: i32, out: i32, cap: i32| -> i32 {
        let t0 = thread_cpu_ns();
        let r = (|| -> i32 {
            let Some((mem, st)) = mem_of(&mut c) else { return -1 };
            let Some(prefix) = text(mem, p, n) else { return -1 };
            let Some(pk) = st.packs.get(h) else { return -1 };
            let list = pk.find(&prefix).join("\n");
            write_out(mem, out, cap, list.as_bytes())
        })();
        credit(&mut c, t0);
        r
    })
    .unwrap();
    l.host(MODULE, "read", |mut c: Caller<'_, SState>, h: i32, p: i32, n: i32, out: i32, cap: i32| -> i32 {
        let t0 = thread_cpu_ns();
        let r = (|| -> i32 {
            let Some((mem, st)) = mem_of(&mut c) else { return -1 };
            let Some(path) = text(mem, p, n) else { return -1 };
            let Some(pk) = st.packs.get(h) else { return -1 };
            let Some(size) = pk.size(&path) else { return -1 };
            if size > modpack::MAX_ENTRY_BYTES {
                return -1;
            }
            if size as usize > usize::try_from(cap).unwrap_or(0) {
                return -(size as i32);
            }
            match pk.read(&path, size) {
                Ok(b) => write_out(mem, out, cap, &b),
                Err(_) => -1,
            }
        })();
        credit(&mut c, t0);
        r
    })
    .unwrap();
}
