//! (abi >= 2) 지금 접속 버전 — 月蝕 호환 모드는 1.7.10·1.8.9·1.12.2… 서버에 들어간다. 접속 순간 정해지고 접속 중에는 안 바뀐다.
//! 타이틀·싱글·접속 전은 1.8.9. 버전마다 다른 정품 UI 배치·소리 이름은 직접 가르지 말고 [`crate::ev`] (ExtendVERSION) 를 쓴다.
use crate::sys;
use alloc::string::String;

/// 접속 버전
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameVersion {
    /// 프로토콜 번호 (1.7.10 = 5, 1.8.9 = 47, 1.12.2 = 340)
    pub protocol: i32,
    /// 버전 이름 ("1.8.9")
    pub name: String,
}

/// `mc.game_version` 바이트 → 버전 (4바이트 미만이면 None)
pub fn parse(b: &[u8]) -> Option<GameVersion> {
    let p: [u8; 4] = b.get(..4)?.try_into().ok()?;
    Some(GameVersion { protocol: i32::from_le_bytes(p), name: String::from(core::str::from_utf8(&b[4..]).ok()?) })
}

/// 지금 접속 버전 (호스트가 모르면 1.8.9)
pub fn game() -> GameVersion {
    let mut buf = [0u8; 40];
    let n = unsafe { sys::game_version(buf.as_mut_ptr() as u32, buf.len() as u32) } as usize;
    parse(&buf[..n.min(buf.len())]).unwrap_or(GameVersion { protocol: 47, name: String::from("1.8.9") })
}

#[cfg(test)]
mod tests {
    #[test]
    fn parse_bytes() {
        let mut b = 340i32.to_le_bytes().to_vec();
        b.extend_from_slice(b"1.12.2");
        let v = super::parse(&b).unwrap();
        assert_eq!((v.protocol, v.name.as_str()), (340, "1.12.2"));
        assert!(super::parse(&[1, 2]).is_none());
    }
}
