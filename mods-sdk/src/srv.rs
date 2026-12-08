//! (v5) 서버 전용 — import 모듈 `mc_srv`. isrv 에서만 링크되고, 클라에서 부르면 트랩(그 모드만 내림).
//! `mc_server_init`·`mc_server_tick` 같은 서버 경로에서만 쓸 것. 파일은 세계 폴더 `gesshoku/<모드id>/` 아래만.

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_srv"))]
extern "C" {
    #[link_name = "log"]
    fn srv_log(ptr: u32, len: u32) -> i32;
    #[link_name = "file_read"]
    fn srv_file_read(path_ptr: u32, path_len: u32, out_ptr: u32, out_len: u32) -> i32;
    #[link_name = "file_write"]
    fn srv_file_write(path_ptr: u32, path_len: u32, data_ptr: u32, data_len: u32) -> i32;
}

/// 서버 로그 한 줄 (틱마다 16줄까지)
pub fn log(s: &str) {
    unsafe { srv_log(s.as_ptr() as u32, s.len() as u32) };
}

/// `gesshoku/<모드id>/<path>` 읽기 → `out` 에 채운 바이트 수가 아니라 **파일 전체 길이** (모자라면 앞부분만 채움)
pub fn file_read(path: &str, out: &mut [u8]) -> Option<usize> {
    let r = unsafe { srv_file_read(path.as_ptr() as u32, path.len() as u32, out.as_mut_ptr() as u32, out.len() as u32) };
    (r >= 0).then_some(r as usize)
}

/// `gesshoku/<모드id>/<path>` 쓰기 (경로 칸마다 `[a-z0-9_.-]`, 깊이 4, 4 MiB 까지)
pub fn file_write(path: &str, data: &[u8]) -> Result<(), ()> {
    let r = unsafe { srv_file_write(path.as_ptr() as u32, path.len() as u32, data.as_ptr() as u32, data.len() as u32) };
    if r == 0 { Ok(()) } else { Err(()) }
}
