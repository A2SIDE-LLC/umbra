//! 모드별 설정 (`~/.config/mc189rs/mods/<id>.json`).
use crate::sys;
use alloc::string::String;
use alloc::vec;

/// 값 읽기. 없으면 `None`. 값은 최대 1024바이트까지만 읽는다.
pub fn get(key: &str) -> Option<String> {
    let mut buf = vec![0u8; 1024];
    let n = unsafe {
        sys::config_get(key.as_ptr() as u32, key.len() as u32, buf.as_mut_ptr() as u32, buf.len() as u32)
    };
    if n < 0 {
        return None;
    }
    buf.truncate((n as usize).min(1024));
    String::from_utf8(buf).ok()
}

/// 값 쓰기 (저장은 호스트가 종료·모드 끄기 때 한 번).
pub fn set(key: &str, val: &str) {
    unsafe { sys::config_set(key.as_ptr() as u32, key.len() as u32, val.as_ptr() as u32, val.len() as u32) }
}
