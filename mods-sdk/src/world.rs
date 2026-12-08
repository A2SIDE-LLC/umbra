//! (v2) 블록 읽기와 월드 공간 그리기. 월드 그리기는 호스트가 **항상 깊이 검사**한다(벽 너머로 안 보임).
//! 그리기 함수는 [`crate::Mod::world`] (`mc_world`) 안에서만 부른다.
use crate::rt::read_out;
use crate::sys;
use alloc::vec::Vec;

/// 블록 상태 `id<<4 | meta`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockState(pub u16);

impl BlockState {
    pub fn id(self) -> u16 {
        self.0 >> 4
    }
    pub fn meta(self) -> u8 {
        (self.0 & 15) as u8
    }
}

/// 한 블록. 청크를 안 불러왔으면 `None`.
pub fn block(x: i32, y: i32, z: i32) -> Option<BlockState> {
    let v = unsafe { sys::block(x, y, z) };
    (v >= 0).then_some(BlockState(v as u16))
}

/// 상자 영역 (끝 좌표 포함). 순서: y 바깥, z 가운데, x 안쪽.
/// 한 변 64·높이 256 을 넘거나 호스트가 거절하면 `None`.
pub fn blocks(x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) -> Option<Vec<u16>> {
    let (nx, ny, nz) = ((x1 - x0 + 1) as i64, (y1 - y0 + 1) as i64, (z1 - z0 + 1) as i64);
    if nx < 1 || ny < 1 || nz < 1 || nx > 64 || nz > 64 || ny > 256 {
        return None;
    }
    let cells = (nx * ny * nz) as usize;
    let b = read_out(cells * 2, |p, l| unsafe { sys::blocks(x0, y0, z0, x1, y1, z1, p, l) })?;
    if b.len() < cells * 2 {
        return None;
    }
    Some(b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect())
}

/// 그 기둥에서 가장 높은 불투명 블록 y. 없거나 안 불러왔으면 `None`.
pub fn height(x: i32, z: i32) -> Option<i32> {
    let v = unsafe { sys::height(x, z) };
    (v >= 0).then_some(v)
}

/// 월드 선 (깊이 검사 켜짐).
pub fn line(a: [f64; 3], b: [f64; 3], argb: u32, width: f32) {
    unsafe { sys::world_line(a[0], a[1], a[2], b[0], b[1], b[2], argb, width) }
}

/// 월드 상자 테두리 (깊이 검사 켜짐).
pub fn bbox(min: [f64; 3], max: [f64; 3], argb: u32) {
    unsafe { sys::world_box(min[0], min[1], min[2], max[0], max[1], max[2], argb) }
}

/// 월드 이름표식 글자 (깊이 검사 켜짐).
pub fn text(x: f64, y: f64, z: f64, argb: u32, s: &str) {
    unsafe { sys::world_text(x, y, z, argb, s.as_ptr() as u32, s.len() as u32) }
}
