//! 엔드 — 정품 aob ChunkProviderEnd · aew BiomeEndDecorator · apq WorldGenSpikes
//!
//! 지형(섬)은 시드로 정해진다. 흑요석 기둥(apq)은 정품이 `world.rand`(시드와 무관한 세계 Random)로 놓아
//! 정품끼리도 시드가 같아도 다르다 — 여기서는 청크 좌표로 심은 Random 을 쓴다 (docs/lanes/rs-dim.md).
//! 표면 단계(aob.a(ans))는 돌(afi.b)만 바꾸는데 엔드에는 돌이 없어 아무것도 안 한다 (정품 그대로 생략).

use crate::blocks::*;
use crate::mathh::{clamp_d, sqrt_f};
use crate::noise::Octaves;
use crate::primer::Primer;
use crate::rand::JavaRandom;
use crate::WorldAccess;

/// 장식이 만든 엔티티 (서버 본체가 세운다)
#[derive(Clone, Debug, PartialEq)]
pub enum Spawn {
    /// uf EntityEnderCrystal (x, y, z, yaw)
    Crystal(f64, f64, f64, f32),
    /// ug EntityDragon (청크 0,0 장식 때 (0,128,0))
    Dragon(f64, f64, f64, f32),
}

pub struct End {
    pub seed: i64,
    i: Octaves,
    j: Octaves,
    k: Octaves,
    m: Vec<f64>,
    c: Vec<f64>,
    d: Vec<f64>,
    e: Vec<f64>,
    /// populate 가 세운 엔티티 — 본체가 가져간다
    pub spawned: Vec<Spawn>,
}

impl End {
    pub fn new(seed: i64) -> End {
        let mut h = JavaRandom::new(seed);
        let i = Octaves::new(&mut h, 16);
        let j = Octaves::new(&mut h, 16);
        let k = Octaves::new(&mut h, 8);
        End { seed, i, j, k, m: Vec::new(), c: Vec::new(), d: Vec::new(), e: Vec::new(), spawned: Vec::new() }
    }

    /// aob.d(int,int) provideChunk (바이옴 전부 sky 9)
    pub fn provide(&mut self, cx: i32, cz: i32) -> Primer {
        let mut p = Primer::new();
        self.density(cx * 2, 0, cz * 2);
        let (ys, zs) = (33usize, 3usize);
        let m = &self.m;
        let at = |x: usize, z: usize, y: usize| m[(x * zs + z) * ys + y];
        for i in 0..2usize {
            for jj in 0..2usize {
                for k in 0..32usize {
                    let mut d1 = at(i, jj, k);
                    let mut d2 = at(i, jj + 1, k);
                    let mut d3 = at(i + 1, jj, k);
                    let mut d4 = at(i + 1, jj + 1, k);
                    let d5 = (at(i, jj, k + 1) - d1) * 0.25;
                    let d6 = (at(i, jj + 1, k + 1) - d2) * 0.25;
                    let d7 = (at(i + 1, jj, k + 1) - d3) * 0.25;
                    let d8 = (at(i + 1, jj + 1, k + 1) - d4) * 0.25;
                    for l in 0..4usize {
                        let mut d10 = d1;
                        let mut d11 = d2;
                        let d12 = (d3 - d1) * 0.125;
                        let d13 = (d4 - d2) * 0.125;
                        for mm in 0..8usize {
                            let mut d15 = d10;
                            let d16 = (d11 - d10) * 0.125;
                            for n in 0..8usize {
                                let s = if d15 > 0.0 { st(END_STONE, 0) } else { AIR };
                                p.set((mm + i * 8) as i32, (l + k * 4) as i32, (n + jj * 8) as i32, s);
                                d15 += d16;
                            }
                            d10 += d12;
                            d11 += d13;
                        }
                        d1 += d5;
                        d2 += d6;
                        d3 += d7;
                        d4 += d8;
                    }
                }
            }
        }
        p
    }

    /// aob.a(double[], int×6) — 3×33×3 밀도
    fn density(&mut self, x: i32, y: i32, z: i32) {
        let (xs, ys, zs) = (3usize, 33usize, 3usize);
        let d0 = 684.412 * 2.0;
        let d1 = 684.412;
        self.k.generate(&mut self.c, x, y, z, xs, ys, zs, d0 / 80.0, d1 / 160.0, d0 / 80.0);
        self.i.generate(&mut self.d, x, y, z, xs, ys, zs, d0, d1, d0);
        self.j.generate(&mut self.e, x, y, z, xs, ys, zs, d0, d1, d0);
        self.m.clear();
        self.m.resize(xs * ys * zs, 0.0);
        let mut idx = 0;
        for a in 0..xs as i32 {
            for b in 0..zs as i32 {
                let f = (a + x) as f32 / 1.0f32;
                let f1 = (b + z) as f32 / 1.0f32;
                let mut f2 = 100.0f32 - sqrt_f(f * f + f1 * f1) * 8.0;
                f2 = f2.clamp(-100.0, 80.0);
                for k in 0..ys as i32 {
                    let d6 = self.d[idx] / 512.0;
                    let d7 = self.e[idx] / 512.0;
                    let d8 = (self.c[idx] / 10.0 + 1.0) / 2.0;
                    let mut d4 = if d8 < 0.0 {
                        d6
                    } else if d8 > 1.0 {
                        d7
                    } else {
                        d6 + (d7 - d6) * d8
                    };
                    d4 -= 8.0;
                    d4 += f2 as f64;
                    let i = 2;
                    if k > ys as i32 / 2 - i {
                        let t = ((k - (ys as i32 / 2 - i)) as f32 / 64.0f32) as f64;
                        let t = clamp_d(t, 0.0, 1.0);
                        d4 = d4 * (1.0 - t) + -3000.0 * t;
                    }
                    let v = 8;
                    if k < v {
                        let t = ((v - k) as f32 / (v as f32 - 1.0f32)) as f64;
                        d4 = d4 * (1.0 - t) + -30.0 * t;
                    }
                    self.m[idx] = d4;
                    idx += 1;
                }
            }
        }
    }

    /// aob.a(amv,int,int) populate → aew BiomeEndDecorator (기둥 1/5, 청크 0,0 이면 용)
    pub fn populate<W: WorldAccess>(&mut self, cx: i32, cz: i32, w: &mut W) {
        // 정품: world.rand (시드 무관). 여기선 청크마다 재현되게 심는다
        let mut r = JavaRandom::new(self.seed ^ (cx as i64).wrapping_mul(341873128712) ^ (cz as i64).wrapping_mul(132897987541));
        let (bx, bz) = (cx * 16, cz * 16);
        if r.next_int_n(5) == 0 {
            let x = bx + r.next_int_n(16) + 8;
            let z = bz + r.next_int_n(16) + 8;
            let y = crate::feature::top_solid_or_liquid(w, x, z);
            spike(w, &mut r, x, y, z, &mut self.spawned);
        }
        if cx == 0 && cz == 0 {
            let yaw = r.next_float() * 360.0;
            self.spawned.push(Spawn::Dragon(0.0, 128.0, 0.0, yaw));
        }
    }
}

/// apq WorldGenSpikes(end_stone)
fn spike<W: WorldAccess>(w: &mut W, r: &mut JavaRandom, x: i32, y: i32, z: i32, out: &mut Vec<Spawn>) -> bool {
    if mat_of(w.get_block(x, y, z)) != Mat::Air || id_of(w.get_block(x, y - 1, z)) != END_STONE {
        return false;
    }
    let h = r.next_int_n(32) + 6;
    let rad = r.next_int_n(4) + 1;
    for xx in x - rad..=x + rad {
        for zz in z - rad..=z + rad {
            let (dx, dz) = (xx - x, zz - z);
            if dx * dx + dz * dz <= rad * rad + 1 && id_of(w.get_block(xx, y - 1, zz)) != END_STONE {
                return false;
            }
        }
    }
    let mut yy = y;
    while yy < y + h && yy < 256 {
        for xx in x - rad..=x + rad {
            for zz in z - rad..=z + rad {
                let (dx, dz) = (xx - x, zz - z);
                if dx * dx + dz * dz <= rad * rad + 1 {
                    w.set_block(xx, yy, zz, st(OBSIDIAN, 0));
                }
            }
        }
        yy += 1;
    }
    let yaw = r.next_float() * 360.0;
    out.push(Spawn::Crystal(x as f64 + 0.5, (y + h) as f64, z as f64 + 0.5, yaw));
    w.set_block(x, y + h, z, st(BEDROCK, 0));
    true
}
