//! ChunkPrimer — 청크 하나의 블록 상태(u16 = id<<4|meta). 색인 = y<<8 | z<<4 | x.

#[derive(Clone)]
pub struct Primer {
    pub data: Box<[u16; 65536]>,
}

impl Default for Primer {
    fn default() -> Self {
        Self::new()
    }
}

impl Primer {
    pub fn new() -> Self {
        Primer { data: vec![0u16; 65536].into_boxed_slice().try_into().unwrap() }
    }
    #[inline]
    pub fn idx(x: i32, y: i32, z: i32) -> usize {
        ((y as usize) << 8) | ((z as usize) << 4) | x as usize
    }
    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        self.data[Self::idx(x, y, z)]
    }
    #[inline]
    pub fn set(&mut self, x: i32, y: i32, z: i32, s: u16) {
        if !(0..256).contains(&y) {
            return;
        }
        self.data[Self::idx(x, y, z)] = s;
    }
}
