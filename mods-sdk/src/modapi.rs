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
/// 거부: 부르는 쪽 권한 밖 (호스트 `call::E_PERM`, `deps::call_allowed`). 의존으로 권한을 넘겨받지 못하게
/// 「부르는 쪽 권한」 으로 판정한다 — 대상 모드가 쓰는 **사람 심사 그룹**(자동 승인 base·fx·render·ui·store 밖:
/// caps·content·server·container·gameplay·net) 가운데 하나라도 **부르는 쪽이 실제로 쓰지 않으면**(그 그룹 모듈의 import 가 없으면),
/// 또는 대상이 입력·송신 함수(`chat_send`·`channel_send`·`action`·`set_hold`·`freelook` …)를 쓰는데 부르는 쪽은 안 쓰면 이 코드다.
/// 사슬로 부르면 사슬의 모든 모드가 통과해야 한다. 게임 로그에 모자란 그룹이 한 번 적힌다
/// (`[mods] A → B 호출 거절: 부르는 쪽에 없는 권한 그룹 content, server`).
/// 대상이 [`crate::mc189_public!`] 로 공개한 함수는 이 판정을 건너뛴다 (권한 없이 부를 수 있는 유일한 길).
pub const E_PERM: u8 = 8;

/// 이름 `name` 을 다른 모드가 부를 수 있게 내놓는다. 성공하면 `true`.
/// 권한 그룹 없이 누구나 부르게 하려면 같은 이름을 [`crate::mc189_public!`] 에도 적는다 (공개 함수).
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

/// ---- bug22 ---- **공개·읽기 전용 함수** 표를 적는다 (커스텀 섹션 `mc189-public`). 예: `mc189_public!("info", "version");` — 모드에 한 번.
///
/// - 적은 이름을 [`modapi::export`](crate::modapi::export) 로도 내놓아야 불린다. 공개 함수는 **권한 그룹 없이** 누구나 부를 수 있다
///   (부르는 쪽 권한 판정 [`E_PERM`](crate::modapi::E_PERM) 을 건너뜀).
/// - 대신 그 함수가 도는 동안(이 모드의 `ModCall` 처리 / `mc_call`) 호스트가 **사람 심사 import** 를 막는다:
///   자동 승인 그룹(base·fx·render·ui·store) 밖 모듈의 함수 전부(caps·content·server·container·gameplay·net —
///   `mc_reg`·`mc_block`·`mc_item`·`mc_ent`·`mc_p4`·`mc_srv*`·`mc_net`·`mc_input`·`mc_caps` …)와 `mc` 의 입력·송신 함수
///   (`chat_send`·`channel_send`·`action`·`set_hold`·`freelook`·`stop_sprint`·`pos_set`·`wheel_grab`).
///   부르면 실행하지 않고 **트랩** → 이 모드는 꺼지고, 부른 쪽은 [`E_FAILED`](crate::modapi::E_FAILED) 를 받는다.
/// - 그러니 공개 함수에서는 이미 들고 있는 데이터를 [`reply`](crate::modapi::reply) 로 돌려주는 것만 한다.
///   공개 함수 안에서 다른 모드를 [`call`](crate::modapi::call) 하면, 그 호출은 처음 부른 모드 권한까지 사슬로 판정된다.
/// - 섹션이라 이 표를 모르는 옛 게임 판(0.46.16 까지)에서도 모드는 그대로 켜진다 — 그때는 공개 함수도 예전처럼 권한 판정을 받는다.
/// - 이름 규칙은 `export` 와 같다 (1~64바이트, 공백 없음, 32개까지). 깨진 표는 통째로 무시된다 (공개 없음).
#[macro_export]
macro_rules! mc189_public {
    ($first:literal $(, $rest:literal)* $(,)?) => {
        const _: () = {
            const JSON: &str = concat!("{\"public\":[\"", $first, "\"" $(, ",\"", $rest, "\"")*, "]}");
            #[link_section = "mc189-public"]
            static PUBLIC: [u8; JSON.len()] = $crate::__private::json_bytes::<{ JSON.len() }>(JSON);
        };
    };
}
