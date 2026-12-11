//! ---- regfix ---- 호출 마감(epoch watchdog, 6 ms CPU)에 끊긴 호출을 세는 규칙 — 서버(v5/run.rs)·클라(src/mods/host.rs) 같이 쓴다.
//!
//! 예전에는 한 번 끊기면 모드를 바로 내렸다. 컴이 잠깐 느렸던 판(한 호출만 CPU 를 세 배 넘게 씀)에서 SBW 가 통째로 내려갔다.
//! 이제 끊긴 호출은 **그 호출만 실패**로 치고, 짧은 시간에 여러 번일 때만 내린다:
//! - [`BURST_MAX`] 번이 [`BURST_WIN`] 안에 — 진짜 무한 루프(틱마다 걸림)는 3 틱 만에, 낭비 18 ms 정도로 내려간다.
//! - [`LONG_MAX`] 번이 [`LONG_WIN`] 안에 — 가끔만 불리는 훅이 부를 때마다 끝없이 도는 경우도 결국 내려간다.
//!
//! 트랩(패닉·메모리 밖 등)은 이 규칙과 상관없이 예전처럼 바로 내린다.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const BURST_MAX: usize = 3;
pub const BURST_WIN: Duration = Duration::from_secs(10);
pub const LONG_MAX: usize = 10;
pub const LONG_WIN: Duration = Duration::from_secs(600);

/// 끊긴 시각들 (최근 [`LONG_WIN`] 안 것만)
#[derive(Clone, Debug, Default)]
pub struct Cuts {
    at: VecDeque<Instant>,
}

/// 하나 센 결과
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// 최근 [`BURST_WIN`] 안 끊긴 수 (이번 것 포함)
    pub burst: usize,
    /// 최근 [`LONG_WIN`] 안 끊긴 수 (이번 것 포함)
    pub long: usize,
    /// 내린다
    pub kill: bool,
}

impl Verdict {
    /// 로그에 붙일 셈 한 줄 — `10 초 안 2/3 번 · 10 분 안 2/10 번`
    pub fn line(&self) -> String {
        format!("{} 초 안 {}/{BURST_MAX} 번 · {} 분 안 {}/{LONG_MAX} 번", BURST_WIN.as_secs(), self.burst, LONG_WIN.as_secs() / 60, self.long)
    }
}

impl Cuts {
    pub fn hit(&mut self, now: Instant) -> Verdict {
        while self.at.front().is_some_and(|t| now.saturating_duration_since(*t) >= LONG_WIN) {
            self.at.pop_front();
        }
        self.at.push_back(now);
        let burst = self.at.iter().filter(|t| now.saturating_duration_since(**t) < BURST_WIN).count();
        let long = self.at.len();
        Verdict { burst, long, kill: burst >= BURST_MAX || long >= LONG_MAX }
    }
}

/// 이 오류가 epoch 마감에 끊긴 것인가 (그 밖의 트랩은 바로 내린다)
#[cfg(feature = "mods")]
pub fn is_cut(e: &wasmtime::Error) -> bool {
    e.downcast_ref::<wasmtime::Trap>() == Some(&wasmtime::Trap::Interrupt)
}

/// 끊긴 자리의 가장 안쪽 모드 함수 (wasm 이름 섹션이 있을 때만) — `mc189_mod_sdk::foo::bar` 꼴로 줄인다
#[cfg(feature = "mods")]
pub fn mod_fn(e: &wasmtime::Error) -> Option<String> {
    let bt = e.downcast_ref::<wasmtime::WasmBacktrace>()?;
    let raw = bt.frames().iter().find_map(|f| f.func_name())?;
    let mut s = format!("{:#}", rustc_demangle::demangle(raw));
    if s.len() > 120 {
        let cut = (0..=120).rev().find(|&i| s.is_char_boundary(i)).unwrap_or(0);
        s.truncate(cut);
        s.push('…');
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 한_번은_살고_몰리면_내린다() {
        let t0 = Instant::now();
        let mut c = Cuts::default();
        assert!(!c.hit(t0).kill);
        // 1 분 뒤 한 번 더: 짧은 창에는 1 번
        let v = c.hit(t0 + Duration::from_secs(60));
        assert_eq!((v.burst, v.long, v.kill), (1, 2, false));
        // 틱마다 걸리는 무한 루프: 3 번째(100 ms 뒤)에 내림
        let t1 = t0 + Duration::from_secs(120);
        assert!(!c.hit(t1).kill);
        assert!(!c.hit(t1 + Duration::from_millis(50)).kill);
        assert!(c.hit(t1 + Duration::from_millis(100)).kill);
    }

    #[test]
    fn 가끔_걸려도_10분에_10번이면_내린다() {
        let t0 = Instant::now();
        let mut c = Cuts::default();
        for k in 0..9 {
            assert!(!c.hit(t0 + Duration::from_secs(30 * k)).kill, "{k}");
        }
        assert!(c.hit(t0 + Duration::from_secs(270)).kill);
        // 오래된 것은 빠진다
        let mut c = Cuts::default();
        for k in 0..30 {
            assert!(!c.hit(t0 + Duration::from_secs(70 * k)).kill, "{k}");
        }
    }
}
