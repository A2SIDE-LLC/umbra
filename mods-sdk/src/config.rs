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

// ---- sdkfriendly ---- 타입 있는 읽기 도우미. 허브 설정 화면에 보일 값이면 [`crate::settings`] 표(Check·Slider·Color …)가 기본 길이다 —
// 이 함수들은 표 밖의 내 값(마지막 위치·횟수 같은 것)을 문자열 파싱 없이 읽고 쓸 때.

/// 켜기/끄기: `"1"`·`"true"`·`"on"`·`"yes"` 면 true, `"0"`·`"false"`·`"off"`·`"no"` 면 false, 없거나 모르는 값이면 `default`
pub fn get_bool(key: &str, default: bool) -> bool {
    match get(key).as_deref().map(str::trim) {
        Some("1" | "true" | "on" | "yes") => true,
        Some("0" | "false" | "off" | "no") => false,
        _ => default,
    }
}

/// 0 이상 정수. 없거나 못 읽으면 `default`
pub fn get_u32(key: &str, default: u32) -> u32 {
    get(key).and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

/// 정수. 없거나 못 읽으면 `default`
pub fn get_i32(key: &str, default: i32) -> i32 {
    get(key).and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

/// 실수 (유한한 값만). 없거나 못 읽으면 `default`
pub fn get_f32(key: &str, default: f32) -> f32 {
    get(key).and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(default)
}

/// 색: `"#rrggbb"`·`"rrggbb"`·`"0xrrggbb"` → 0xRRGGBB, `"#aarrggbb"` → 0xAARRGGBB. 없거나 못 읽으면 `default`
pub fn get_color(key: &str, default: u32) -> u32 {
    get(key).and_then(|v| parse_color(&v)).unwrap_or(default)
}

/// 글 (없으면 `default`)
pub fn get_or(key: &str, default: &str) -> String {
    get(key).unwrap_or_else(|| String::from(default))
}

/// 정수 쓰기
pub fn set_i32(key: &str, v: i32) {
    set(key, &alloc::format!("{v}"));
}

/// 켜기/끄기 쓰기 (`"1"`/`"0"`, 허브 설정의 check 와 같은 꼴)
pub fn set_bool(key: &str, on: bool) {
    set(key, if on { "1" } else { "0" });
}

/// 색 글 읽기 (get_color 가 쓴다)
pub fn parse_color(s: &str) -> Option<u32> {
    let t = s.trim();
    let h = t.strip_prefix('#').or_else(|| t.strip_prefix("0x")).or_else(|| t.strip_prefix("0X")).unwrap_or(t);
    if !(h.len() == 6 || h.len() == 8) || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(h, 16).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn 색_읽기() {
        assert_eq!(super::parse_color("#ff8800"), Some(0xFF8800));
        assert_eq!(super::parse_color(" 0x00ff00 "), Some(0x00FF00));
        assert_eq!(super::parse_color("80ffffff"), Some(0x80FF_FFFF));
        assert_eq!(super::parse_color("#fff"), None);
        assert_eq!(super::parse_color("#gggggg"), None);
    }
}
