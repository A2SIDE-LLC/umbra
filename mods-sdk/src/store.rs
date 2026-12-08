//! ---- mods v6 컨테이너 ---- 모드 키-값 저장소 — import 모듈 `mc_store` (권한 묶음 `store`).
//!
//! - 서버(isrv)에서 부르면 **세계마다**: `<세계>/gesshoku-store/<모드id>.kv`, 세계를 저장할 때 같이 저장된다 (디스크·퀘스트 상태).
//! - 클라에서 부르면 **이 컴퓨터에서 모드마다**: `~/.config/mc189rs/mods/<모드id>.kv` (설정 `config` 는 글자 1 KiB 값용).
//! - 한도: 키 1..128 바이트, 값 256 KiB, 합 4 MiB, 키 16384 개. 넘는 쓰기는 `Err` 이고 아무것도 안 바뀐다.
use alloc::vec;
use alloc::vec::Vec;

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_store"))]
extern "C" {
    #[link_name = "get"]
    fn s_get(kp: u32, kl: u32, out: u32, cap: u32) -> i32;
    #[link_name = "set"]
    fn s_set(kp: u32, kl: u32, vp: u32, vl: u32) -> i32;
    #[link_name = "del"]
    fn s_del(kp: u32, kl: u32) -> i32;
    #[link_name = "keys"]
    fn s_keys(pp: u32, pl: u32, out: u32, cap: u32) -> i32;
    #[link_name = "used"]
    fn s_used() -> i32;
    #[link_name = "quota"]
    fn s_quota() -> i32;
}

/// 값 읽기 (없으면 None)
pub fn get(key: &[u8]) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; 256];
    let n = unsafe { s_get(key.as_ptr() as u32, key.len() as u32, buf.as_mut_ptr() as u32, buf.len() as u32) };
    if n < 0 {
        return None;
    }
    if n as usize > buf.len() {
        buf = vec![0u8; n as usize];
        unsafe { s_get(key.as_ptr() as u32, key.len() as u32, buf.as_mut_ptr() as u32, buf.len() as u32) };
    }
    buf.truncate(n as usize);
    Some(buf)
}

/// 값 쓰기
pub fn set(key: &[u8], val: &[u8]) -> Result<(), ()> {
    if unsafe { s_set(key.as_ptr() as u32, key.len() as u32, val.as_ptr() as u32, val.len() as u32) } == 0 { Ok(()) } else { Err(()) }
}

/// 지우기 (없던 키면 false)
pub fn del(key: &[u8]) -> bool {
    unsafe { s_del(key.as_ptr() as u32, key.len() as u32) == 0 }
}

/// 접두사로 시작하는 키 (정렬 순서)
pub fn keys(prefix: &[u8]) -> Vec<Vec<u8>> {
    let mut buf = vec![0u8; 1024];
    let mut n = unsafe { s_keys(prefix.as_ptr() as u32, prefix.len() as u32, buf.as_mut_ptr() as u32, buf.len() as u32) };
    if n < 0 {
        return Vec::new();
    }
    if n as usize > buf.len() {
        buf = vec![0u8; n as usize];
        n = unsafe { s_keys(prefix.as_ptr() as u32, prefix.len() as u32, buf.as_mut_ptr() as u32, buf.len() as u32) };
    }
    let b = &buf[..(n.max(0) as usize).min(buf.len())];
    let mut out = Vec::new();
    let mut p = 0;
    while p + 2 <= b.len() {
        let l = u16::from_le_bytes([b[p], b[p + 1]]) as usize;
        p += 2;
        if p + l > b.len() {
            break;
        }
        out.push(b[p..p + l].to_vec());
        p += l;
    }
    out
}

/// 쓴 바이트 (키+값 합)
pub fn used() -> usize {
    unsafe { s_used() }.max(0) as usize
}

/// 한도 (바이트)
pub fn quota() -> usize {
    unsafe { s_quota() }.max(0) as usize
}
