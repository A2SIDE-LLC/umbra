//! 메모리 월드 — 시험·비교 도구용 WorldAccess 구현. 없는 청크는 읽으면 공기, 쓰면 버린다
//! (정품은 그 자리에서 생성하므로, 쓰는 쪽에서 장식 범위 + 1칸 테두리까지 미리 생성해 둘 것).

use crate::blocks::*;
use crate::{Chunk, WorldAccess};
use std::collections::HashMap;

#[derive(Default)]
pub struct MemWorld {
    pub chunks: HashMap<(i32, i32), Chunk>,
    /// 블록 엔티티 (구조물 상자 등)
    pub tiles: HashMap<(i32, i32, i32), crate::structure::Tile>,
}

impl MemWorld {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn insert(&mut self, cx: i32, cz: i32, c: Chunk) {
        self.chunks.insert((cx, cz), c);
    }
}

impl WorldAccess for MemWorld {
    fn get_block(&mut self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        match self.chunks.get(&(x >> 4, z >> 4)) {
            Some(c) => c.get(x & 15, y, z & 15),
            None => 0,
        }
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, s: u16) {
        if !(0..256).contains(&y) {
            return;
        }
        let Some(c) = self.chunks.get_mut(&(x >> 4, z >> 4)) else { return };
        let (lx, lz) = (x & 15, z & 15);
        let i = ((y as usize) << 8) | ((lz as usize) << 4) | lx as usize;
        let old = c.blocks[i];
        if old == s {
            return;
        }
        c.blocks[i] = s;
        // Chunk.setBlockState 의 높이표 갱신 (relightBlock)
        let hi = (lz * 16 + lx) as usize;
        let h = c.heightmap[hi];
        if opacity(s) > 0 {
            if y >= h {
                c.heightmap[hi] = y + 1;
            }
        } else if y == h - 1 {
            let mut j = y;
            while j > 0 && opacity(c.get(lx, j - 1, lz)) == 0 {
                j -= 1;
            }
            c.heightmap[hi] = j;
        }
    }
    fn height(&mut self, x: i32, z: i32) -> i32 {
        match self.chunks.get(&(x >> 4, z >> 4)) {
            Some(c) => c.heightmap[((z & 15) * 16 + (x & 15)) as usize],
            None => 0,
        }
    }
    fn biome(&mut self, x: i32, z: i32) -> u8 {
        match self.chunks.get(&(x >> 4, z >> 4)) {
            Some(c) => c.biomes[((z & 15) * 16 + (x & 15)) as usize],
            None => 0,
        }
    }
    fn set_tile(&mut self, x: i32, y: i32, z: i32, t: crate::structure::Tile) {
        self.tiles.insert((x, y, z), t);
    }
}
