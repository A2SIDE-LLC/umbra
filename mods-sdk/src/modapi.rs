//! (v3) 모드끼리 API — B3 protocol §7 확정표 그대로. 읽기 전용 데이터 교환.
//!
//! 내보내는 쪽: `init` 에서 [`export`], 불리면 [`crate::Event::ModCall`] (이벤트 17) 처리 안에서 [`reply`].
//! 부르는 쪽: [`call`] 은 곧바로 답을 주지 않고 티켓만 준다 — 호스트가 콜백이 끝난 뒤 대상에게 ModCall 을 보내고,
//! 답은 [`crate::Event::ModReply`] 로 온다. 순환·깊이·시간은 호스트가 막고 코드로 알려 준다.
//! 이벤트 번호 (protocol §7 호환 규칙): `mod_reply` 를 import 한 모드(= [`reply`] 를 쓰는 내보내는 쪽)는 ModCall 17 · ModReply 18,
//! 부르기만 하는 모드는 canonical 대로 ModReply 17 을 받는다. SDK 는 [`export`] 를 한 적이 있는지로 17 을 가른다.
use crate::sys;
use core::sync::atomic::{AtomicBool, Ordering};

static EXPORTED: AtomicBool = AtomicBool::new(false);

/// [`export`] 가 한 번이라도 성공했는지 (이벤트 17 을 ModCall 로 읽을지 ModReply 로 읽을지).
pub fn exported() -> bool {
    EXPORTED.load(Ordering::Relaxed)
}

#[cfg(test)]
pub(crate) fn set_exported(on: bool) {
    EXPORTED.store(on, Ordering::Relaxed);
}

/// 인자·답 데이터 최대 (B3 `call::MAX_DATA`).
pub const MAX_DATA: usize = 16 * 1024;
/// 모드 하나가 내놓을 함수 수 (`call::MAX_EXPORTS`).
pub const MAX_EXPORTS: usize = 32;
/// 함수 이름 최대 바이트 (`call::MAX_NAME`).
pub const MAX_NAME: usize = 64;
/// 호출 사슬 최대 (부른 모드 포함, `call::MAX_DEPTH`).
pub const MAX_DEPTH: usize = 4;
/// 한 pump(콜백 한 번 뒤 처리)에 낼 수 있는 호출 수 (`call::MAX_CALLS_PER_PUMP`).
pub const MAX_CALLS_PER_PUMP: usize = 16;

/// ModReply 코드 (B3 `call::OK` …). 호스트는 ModCall 을 처리하면 늘 `OK` (모드가 돌려준 값을 안 본다),
/// `E_FAILED` 는 대상 모드가 그 처리 중 죽었을 때.
pub const OK: u8 = 0;
pub const E_NO_MOD: u8 = 1;
pub const E_NO_FN: u8 = 2;
pub const E_CYCLE: u8 = 3;
pub const E_DEPTH: u8 = 4;
pub const E_BUDGET: u8 = 5;
pub const E_TOO_BIG: u8 = 6;
pub const E_FAILED: u8 = 7;

/// 이름 `name` 을 다른 모드가 부를 수 있게 내놓는다. 성공하면 `true`.
pub fn export(name: &str) -> bool {
    let ok = unsafe { sys::export_fn(name.as_ptr() as u32, name.len() as u32) == 0 };
    if ok {
        EXPORTED.store(true, Ordering::Relaxed);
    }
    ok
}

/// [`crate::Event::ModCall`] 처리 안에서 답을 둔다 (마지막 것이 쓰인다). 16 KiB 넘으면 호스트가 버리므로
/// 부르지 않고 `false` (그러면 빈 답이 간다).
pub fn reply(data: &[u8]) -> bool {
    if data.len() > MAX_DATA {
        return false;
    }
    unsafe { sys::mod_reply(data.as_ptr() as u32, data.len() as u32) };
    true
}

/// 모드 `mod_id` 의 `name` 을 `data` 로 부른다. 티켓(≥1) 또는 거부 `None`
/// (데이터 16 KiB 초과·이름 규칙 위반·한 pump 16호출 초과). 답은 같은 티켓의 [`crate::Event::ModReply`].
pub fn call(mod_id: &str, name: &str, data: &[u8]) -> Option<u32> {
    let t = unsafe {
        sys::call_mod(
            mod_id.as_ptr() as u32,
            mod_id.len() as u32,
            name.as_ptr() as u32,
            name.len() as u32,
            data.as_ptr() as u32,
            data.len() as u32,
        )
    };
    (t > 0).then_some(t as u32)
}
