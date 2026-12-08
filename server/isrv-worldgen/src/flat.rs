//! ChunkProviderFlat (anv) + FlatGeneratorInfo
use crate::primer::Primer;
use crate::WorldAccess;

pub struct Flat {
    pub seed: i64,
    pub biome: i32,
    pub sea_level: i32,
    layers: Vec<u16>,
}

impl Flat {
    pub fn new(seed: i64, _s: &str) -> Self {
        Flat { seed, biome: 1, sea_level: 4, layers: vec![] }
    }
    pub fn provide(&mut self, _cx: i32, _cz: i32) -> (Primer, [u8; 256]) {
        let mut p = Primer::new();
        for (y, &s) in self.layers.iter().enumerate() {
            if s != 0 {
                for z in 0..16 {
                    for x in 0..16 {
                        p.set(x, y as i32, z, s);
                    }
                }
            }
        }
        (p, [self.biome as u8; 256])
    }
    pub fn populate(&mut self, _cx: i32, _cz: i32, _w: &mut impl WorldAccess) {}
}
