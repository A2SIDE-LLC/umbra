//! 바이옴 원천 — btj OverworldBiomeSource (레이어) · bth MultiNoiseBiomeSource NETHER 프리셋, bsx BiomeManager + bte FuzzyOffsetBiomeZoomer.

use super::layer::Layers;
use super::noise::{Normal, WRand};

pub enum Source {
    Overworld(Box<Layers>),
    Nether(Box<[Normal; 4]>),
}

/// bth.b.a NETHER 프리셋 (온도, 습도, 고도, 기묘함, 오프셋) → 바이옴
const NETHER_POINTS: [([f32; 5], i32); 5] = [
    ([0.0, 0.0, 0.0, 0.0, 0.0], 8),
    ([0.0, -0.5, 0.0, 0.0, 0.0], 170),
    ([0.4, 0.0, 0.0, 0.0, 0.0], 171),
    ([0.0, 0.5, 0.0, 0.0, 0.375], 172),
    ([-0.5, 0.0, 0.0, 0.0, 0.175], 173),
];

impl Source {
    pub fn overworld(seed: i64, large: bool) -> Source {
        Source::Overworld(Box::new(Layers::new(seed, false, if large { 6 } else { 4 }, 4)))
    }
    pub fn nether(seed: i64) -> Source {
        // bth.g 기본 잡음 (firstOctave -7, [1, 1]) · 씨앗 seed, +1, +2, +3
        let mk = |s: i64| Normal::new(&mut WRand::new(s), -7, &[1.0, 1.0]);
        Source::Nether(Box::new([mk(seed), mk(seed + 1), mk(seed + 2), mk(seed + 3)]))
    }
    /// getNoiseBiome(qx, qy, qz) — 1/4 칸 좌표
    pub fn noise_biome(&mut self, qx: i32, _qy: i32, qz: i32) -> i32 {
        match self {
            Source::Overworld(l) => l.noise_biome(qx, qz),
            Source::Nether(n) => {
                // bth.q = false → y 0
                let (x, z) = (qx as f64, qz as f64);
                let t = n[0].value(x, 0.0, z) as f32;
                let h = n[1].value(x, 0.0, z) as f32;
                let a = n[2].value(x, 0.0, z) as f32;
                let w = n[3].value(x, 0.0, z) as f32;
                let p = [t, h, a, w, 0.0f32];
                let mut best = 8;
                let mut bd = f32::INFINITY;
                for (q, id) in NETHER_POINTS {
                    let mut d = 0.0f32;
                    for k in 0..5 {
                        d += (q[k] - p[k]) * (q[k] - p[k]);
                    }
                    if d < bd {
                        bd = d;
                        best = id;
                    }
                }
                best
            }
        }
    }
    /// bsx.a(fx) getBiome — bte FuzzyOffsetBiomeZoomer
    pub fn block_biome(&mut self, hashed_seed: i64, x: i32, y: i32, z: i32) -> i32 {
        let (bx, by, bz) = (x - 2, y - 2, z - 2);
        let (qx, qy, qz) = (bx >> 2, by >> 2, bz >> 2);
        let (fx, fy, fz) = ((bx & 3) as f64 / 4.0, (by & 3) as f64 / 4.0, (bz & 3) as f64 / 4.0);
        let mut best = 0;
        let mut bd = 0.0;
        for i in 0..8 {
            let (ax, ay, az) = (i & 4 == 0, i & 2 == 0, i & 1 == 0);
            let d = fiddled(
                hashed_seed,
                if ax { qx } else { qx + 1 },
                if ay { qy } else { qy + 1 },
                if az { qz } else { qz + 1 },
                if ax { fx } else { fx - 1.0 },
                if ay { fy } else { fy - 1.0 },
                if az { fz } else { fz - 1.0 },
            );
            if i == 0 || bd > d {
                best = i;
                bd = d;
            }
        }
        let rx = if best & 4 == 0 { qx } else { qx + 1 };
        let ry = if best & 2 == 0 { qy } else { qy + 1 };
        let rz = if best & 1 == 0 { qz } else { qz + 1 };
        self.noise_biome(rx, ry, rz)
    }
}

#[inline]
fn lcg(a: i64, b: i64) -> i64 {
    a.wrapping_mul(a.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)).wrapping_add(b)
}

fn fiddled(seed: i64, x: i32, y: i32, z: i32, dx: f64, dy: f64, dz: f64) -> f64 {
    let mut l = lcg(seed, x as i64);
    l = lcg(l, y as i64);
    l = lcg(l, z as i64);
    l = lcg(l, x as i64);
    l = lcg(l, y as i64);
    l = lcg(l, z as i64);
    let a = fid(l);
    l = lcg(l, seed);
    let b = fid(l);
    l = lcg(l, seed);
    let c = fid(l);
    let sq = |v: f64| v * v;
    sq(dz + c) + sq(dy + b) + sq(dx + a)
}

fn fid(l: i64) -> f64 {
    let d = (l >> 24).rem_euclid(1024) as i32 as f64 / 1024.0;
    (d - 0.5) * 0.9
}

/// bsx.a(long) obfuscateSeed = Hashing.sha256().hashLong(seed).asLong() (작은 끝 8바이트 → 작은 끝 long)
pub fn obfuscate_seed(seed: i64) -> i64 {
    let h = sha256(&seed.to_le_bytes());
    i64::from_le_bytes(h[..8].try_into().unwrap())
}

fn sha256(msg: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut m = msg.to_vec();
    let bits = (msg.len() as u64) * 8;
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend_from_slice(&bits.to_be_bytes());
    for ch in m.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(ch[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn sha256_abc() {
        let h = super::sha256(b"abc");
        assert_eq!(h[0], 0xba);
        assert_eq!(h[31], 0xad);
    }
}
