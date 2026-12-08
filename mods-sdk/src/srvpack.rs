//! (rtmpack, v7) 서버 모드 팩 읽기 — import 모듈 `mc_srv_pack` (그룹 `server`, isrv 만 — 클라에서 부르면 트랩).
//! 클라 [`crate::draw3::Pack`] 와 같은 일·같은 결과 규칙: `<서버 모드 폴더>/packs/<모드 id>/` 의 zip·jar 를 읽기 전용으로.
//! 이 모듈을 쓰는 모드는 `mc_abi = 7`. docs/lanes/rtm-pack.md.
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_srv_pack"))]
extern "C" {
    #[link_name = "list"]
    fn sp_list(out: u32, cap: i32) -> i32;
    #[link_name = "open"]
    fn sp_open(p: u32, n: i32) -> i32;
    #[link_name = "close"]
    fn sp_close(h: i32) -> i32;
    #[link_name = "find"]
    fn sp_find(h: i32, p: u32, n: i32, out: u32, cap: i32) -> i32;
    #[link_name = "read"]
    fn sp_read(h: i32, p: u32, n: i32, out: u32, cap: i32) -> i32;
}

fn read_grow(mut f: impl FnMut(u32, i32) -> i32) -> Option<Vec<u8>> {
    let mut cap = 4096usize;
    loop {
        let mut buf = vec![0u8; cap];
        let r = f(buf.as_mut_ptr() as u32, cap as i32);
        if r >= 0 {
            buf.truncate(r as usize);
            return Some(buf);
        }
        let need = r.unsigned_abs() as usize;
        if r == -1 || need <= cap {
            return None;
        }
        cap = need;
    }
}
fn lines(b: Option<Vec<u8>>) -> Vec<String> {
    let t = b.map(|b| String::from_utf8(b).unwrap_or_default()).unwrap_or_default();
    t.split('\n').filter(|s| !s.is_empty()).map(String::from).collect()
}

/// 서버 팩 폴더의 zip/jar 이름 (정렬)
pub fn packs() -> Vec<String> {
    lines(read_grow(|p, c| unsafe { sp_list(p, c) }))
}

/// 열린 팩 (동시에 8 개까지)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pack(pub i32);

impl Pack {
    pub fn open(name: &str) -> Option<Pack> {
        let h = unsafe { sp_open(name.as_ptr() as u32, name.len() as i32) };
        (h >= 1).then_some(Pack(h))
    }
    pub fn close(self) {
        unsafe { sp_close(self.0) };
    }
    /// prefix 로 시작하는 항목 이름
    pub fn find(self, prefix: &str) -> Vec<String> {
        lines(read_grow(|p, c| unsafe { sp_find(self.0, prefix.as_ptr() as u32, prefix.len() as i32, p, c) }))
    }
    /// 항목 바이트 (64 MiB 까지)
    pub fn read(self, path: &str) -> Option<Vec<u8>> {
        read_grow(|p, c| unsafe { sp_read(self.0, path.as_ptr() as u32, path.len() as i32, p, c) })
    }
}
