//! ---- mods v6 서버 ---- 모드 패킷 — import 모듈 `mc_net`. docs/lanes/mods-v6-server.md §3.
//!
//! 같은 모드의 클라 쪽 ⇄ 서버 쪽 사이 바이트 통 (플러그인 채널 `gesshoku:net`, 머리 = 모드 id).
//! 서버 쪽 묶음 `server` — [`send_to`] (클라에서 부르면 트랩). 클라 쪽 묶음 `net` — [`send`] (서버에서 부르면 트랩).
//! 받기: 서버 = `event` 함수의 [`crate::srvevent::kind::NET_RECV`] 사건, 클라 = 매크로의 `net_recv = 함수` (`fn(&[u8])`).
//! 한도: 한 통 [`MAX`] 바이트. 서버 쪽은 플레이어·모드마다 한 틱 16 통·256 KiB 까지 보내고 8 통·64 KiB 까지 받는다
//! (넘치면 버림). 클라 쪽은 1 초 20 통.

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_net"))]
extern "C" {
    #[link_name = "send_to"]
    fn net_send_to(eid: i32, p: u32, n: u32) -> i32;
    #[link_name = "send"]
    fn net_send(p: u32, n: u32) -> i32;
}

/// 한 통 최대 바이트
pub const MAX: usize = 32000;

/// (서버 쪽) eid 플레이어의 이 모드 클라 쪽으로 (-1 = v5 확인을 마친 모든 플레이어). 보낸 통 수
pub fn send_to(eid: i32, data: &[u8]) -> Option<i32> {
    let r = unsafe { net_send_to(eid, data.as_ptr() as u32, data.len() as u32) };
    (r > 0).then_some(r)
}

/// (클라 쪽) 이 모드 서버 쪽으로. 서버가 v5 확인을 안 했거나 한도를 넘으면 false
pub fn send(data: &[u8]) -> bool {
    unsafe { net_send(data.as_ptr() as u32, data.len() as u32) == 0 }
}
