//! MapGenBase / MapGenCaves(anx) / MapGenRavine(anr)

use crate::blocks::*;
use crate::mathh::{cos, floor_d, sin};
use crate::primer::Primer;
use crate::rand::JavaRandom;

pub trait BiomeAt {
    /// 그 칸의 「지금」 topBlock 상태 (정품: world.getBiomeGenForCoords(pos).topBlock)
    fn top_block(&mut self, x: i32, z: i32) -> u16;
}

pub struct Caves {
    rand: JavaRandom,
}

pub struct Ravines {
    rand: JavaRandom,
    rs: [f32; 1024],
}

const RANGE: i32 = 8;

fn run_base(rand: &mut JavaRandom, seed: i64, cx: i32, cz: i32, mut f: impl FnMut(&mut JavaRandom, i32, i32)) {
    rand.set_seed(seed);
    let j = rand.next_long();
    let k = rand.next_long();
    for l in cx - RANGE..=cx + RANGE {
        for i1 in cz - RANGE..=cz + RANGE {
            let j1 = (l as i64).wrapping_mul(j);
            let k1 = (i1 as i64).wrapping_mul(k);
            rand.set_seed(j1 ^ k1 ^ seed);
            f(rand, l, i1);
        }
    }
}

impl Default for Caves {
    fn default() -> Self {
        Self::new()
    }
}

impl Caves {
    pub fn new() -> Self {
        Caves { rand: JavaRandom::new(0) }
    }

    pub fn generate(&mut self, seed: i64, cx: i32, cz: i32, p: &mut Primer, bio: &mut dyn BiomeAt) {
        let mut rand = std::mem::replace(&mut self.rand, JavaRandom::new(0));
        run_base(&mut rand, seed, cx, cz, |r, x, z| Self::recursive(r, x, z, cx, cz, p, bio));
        self.rand = rand;
    }

    fn recursive(r: &mut JavaRandom, chx: i32, chz: i32, ox: i32, oz: i32, p: &mut Primer, bio: &mut dyn BiomeAt) {
        let a = r.next_int_n(15) + 1;
        let a = r.next_int_n(a) + 1;
        let mut i = r.next_int_n(a);
        if r.next_int_n(7) != 0 {
            i = 0;
        }
        for _ in 0..i {
            let d0 = (chx * 16 + r.next_int_n(16)) as f64;
            let a = r.next_int_n(120) + 8;
            let d1 = r.next_int_n(a) as f64;
            let d2 = (chz * 16 + r.next_int_n(16)) as f64;
            let mut k = 1;
            if r.next_int_n(4) == 0 {
                // func_180703_a(this.rand.nextLong(), ...) 안에서 1.0F + this.rand.nextFloat() * 6.0F
                let s = r.next_long();
                let w = 1.0 + r.next_float() * 6.0;
                Self::tunnel(s, ox, oz, p, d0, d1, d2, w, 0.0, 0.0, -1, -1, 0.5, bio);
                k += r.next_int_n(4);
            }
            for _ in 0..k {
                let f = r.next_float() * std::f32::consts::PI * 2.0;
                let f1 = (r.next_float() - 0.5) * 2.0 / 8.0;
                let mut f2 = r.next_float() * 2.0 + r.next_float();
                if r.next_int_n(10) == 0 {
                    f2 *= r.next_float() * r.next_float() * 3.0 + 1.0;
                }
                let s = r.next_long();
                Self::tunnel(s, ox, oz, p, d0, d1, d2, f2, f, f1, 0, 0, 1.0, bio);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tunnel(seed: i64, ox: i32, oz: i32, p: &mut Primer, mut x: f64, mut y: f64, mut z: f64, width: f32, mut yaw: f32, mut pitch: f32, mut start: i32, mut end: i32, hscale: f64, bio: &mut dyn BiomeAt) {
        let d0 = (ox * 16 + 8) as f64;
        let d1 = (oz * 16 + 8) as f64;
        let mut f = 0.0f32;
        let mut f1 = 0.0f32;
        let mut random = JavaRandom::new(seed);
        if end <= 0 {
            let i = RANGE * 16 - 16;
            end = i - random.next_int_n(i / 4);
        }
        let mut flag2 = false;
        if start == -1 {
            start = end / 2;
            flag2 = true;
        }
        let j = random.next_int_n(end / 2) + end / 4;
        let flag = random.next_int_n(6) == 0;
        while start < end {
            let d2 = 1.5 + (sin(start as f32 * std::f32::consts::PI / end as f32) * width * 1.0) as f64;
            let d3 = d2 * hscale;
            let f2 = cos(pitch);
            let f3 = sin(pitch);
            x += (cos(yaw) * f2) as f64;
            y += f3 as f64;
            z += (sin(yaw) * f2) as f64;
            if flag {
                pitch *= 0.92;
            } else {
                pitch *= 0.7;
            }
            pitch += f1 * 0.1;
            yaw += f * 0.1;
            f1 *= 0.9;
            f *= 0.75;
            f1 += (random.next_float() - random.next_float()) * random.next_float() * 2.0;
            f += (random.next_float() - random.next_float()) * random.next_float() * 4.0;
            if !flag2 && start == j && width > 1.0 && end > 0 {
                let s1 = random.next_long();
                let w1 = random.next_float() * 0.5 + 0.5;
                Self::tunnel(s1, ox, oz, p, x, y, z, w1, yaw - std::f32::consts::FRAC_PI_2, pitch / 3.0, start, end, 1.0, bio);
                let s2 = random.next_long();
                let w2 = random.next_float() * 0.5 + 0.5;
                Self::tunnel(s2, ox, oz, p, x, y, z, w2, yaw + std::f32::consts::FRAC_PI_2, pitch / 3.0, start, end, 1.0, bio);
                return;
            }
            if flag2 || random.next_int_n(4) != 0 {
                let d4 = x - d0;
                let d5 = z - d1;
                let d6 = (end - start) as f64;
                let d7 = (width + 2.0 + 16.0) as f64;
                if d4 * d4 + d5 * d5 - d6 * d6 > d7 * d7 {
                    return;
                }
                if x >= d0 - 16.0 - d2 * 2.0 && z >= d1 - 16.0 - d2 * 2.0 && x <= d0 + 16.0 + d2 * 2.0 && z <= d1 + 16.0 + d2 * 2.0 {
                    let mut k2 = floor_d(x - d2) - ox * 16 - 1;
                    let mut k = floor_d(x + d2) - ox * 16 + 1;
                    let mut l2 = floor_d(y - d3) - 1;
                    let mut l = floor_d(y + d3) + 1;
                    let mut i3 = floor_d(z - d2) - oz * 16 - 1;
                    let mut i1 = floor_d(z + d2) - oz * 16 + 1;
                    if k2 < 0 {
                        k2 = 0;
                    }
                    if k > 16 {
                        k = 16;
                    }
                    if l2 < 1 {
                        l2 = 1;
                    }
                    if l > 248 {
                        l = 248;
                    }
                    if i3 < 0 {
                        i3 = 0;
                    }
                    if i1 > 16 {
                        i1 = 16;
                    }
                    let mut flag3 = false;
                    let mut j1 = k2;
                    while !flag3 && j1 < k {
                        let mut k1 = i3;
                        while !flag3 && k1 < i1 {
                            let mut l1 = l + 1;
                            while !flag3 && l1 >= l2 - 1 {
                                if (0..256).contains(&l1) {
                                    let b = id_of(p.get(j1, l1, k1));
                                    if b == FLOWING_WATER || b == WATER {
                                        flag3 = true;
                                    }
                                    if l1 != l2 - 1 && j1 != k2 && j1 != k - 1 && k1 != i3 && k1 != i1 - 1 {
                                        l1 = l2;
                                    }
                                }
                                l1 -= 1;
                            }
                            k1 += 1;
                        }
                        j1 += 1;
                    }
                    if !flag3 {
                        for j3 in k2..k {
                            let d10 = ((j3 + ox * 16) as f64 + 0.5 - x) / d2;
                            for i2 in i3..i1 {
                                let d8 = ((i2 + oz * 16) as f64 + 0.5 - z) / d2;
                                let mut flag1 = false;
                                if d10 * d10 + d8 * d8 < 1.0 {
                                    let mut j2 = l;
                                    while j2 > l2 {
                                        let d9 = ((j2 - 1) as f64 + 0.5 - y) / d3;
                                        if d9 > -0.7 && d10 * d10 + d9 * d9 + d8 * d8 < 1.0 {
                                            let s1 = p.get(j3, j2, i2);
                                            let s2 = p.get(j3, j2 + 1, i2);
                                            let b1 = id_of(s1);
                                            if b1 == GRASS || b1 == MYCELIUM {
                                                flag1 = true;
                                            }
                                            if can_replace(s1, s2) {
                                                if j2 - 1 < 10 {
                                                    p.set(j3, j2, i2, st(LAVA, 0));
                                                } else {
                                                    p.set(j3, j2, i2, st(AIR, 0));
                                                    if id_of(s2) == SAND {
                                                        p.set(j3, j2 + 1, i2, if meta_of(s2) == 1 { st(RED_SANDSTONE, 0) } else { st(SANDSTONE, 0) });
                                                    }
                                                    if flag1 && id_of(p.get(j3, j2 - 1, i2)) == DIRT {
                                                        let tb = bio.top_block(j3 + ox * 16, i2 + oz * 16);
                                                        p.set(j3, j2 - 1, i2, st(id_of(tb), 0));
                                                    }
                                                }
                                            }
                                        }
                                        j2 -= 1;
                                    }
                                }
                            }
                        }
                        if flag2 {
                            break;
                        }
                    }
                }
            }
            start += 1;
        }
    }
}

fn can_replace(s: u16, above: u16) -> bool {
    let b = id_of(s);
    if matches!(b, STONE | DIRT | GRASS | HARDENED_CLAY | STAINED_HARDENED_CLAY | SANDSTONE | RED_SANDSTONE | MYCELIUM | SNOW_LAYER) {
        return true;
    }
    (b == SAND || b == GRAVEL) && mat_of(above) != Mat::Water
}

impl Default for Ravines {
    fn default() -> Self {
        Self::new()
    }
}

impl Ravines {
    pub fn new() -> Self {
        Ravines { rand: JavaRandom::new(0), rs: [0.0; 1024] }
    }

    pub fn generate(&mut self, seed: i64, cx: i32, cz: i32, p: &mut Primer, bio: &mut dyn BiomeAt) {
        let mut rand = std::mem::replace(&mut self.rand, JavaRandom::new(0));
        let rs = &mut self.rs;
        run_base(&mut rand, seed, cx, cz, |r, x, z| {
            if r.next_int_n(50) == 0 {
                let d0 = (x * 16 + r.next_int_n(16)) as f64;
                let a = r.next_int_n(40) + 8;
                let d1 = (r.next_int_n(a) + 20) as f64;
                let d2 = (z * 16 + r.next_int_n(16)) as f64;
                let f = r.next_float() * std::f32::consts::PI * 2.0;
                let f1 = (r.next_float() - 0.5) * 2.0 / 8.0;
                let f2 = (r.next_float() * 2.0 + r.next_float()) * 2.0;
                let s = r.next_long();
                ravine(rs, s, cx, cz, p, d0, d1, d2, f2, f, f1, 0, 0, 3.0, bio);
            }
        });
        self.rand = rand;
    }
}

#[allow(clippy::too_many_arguments)]
fn ravine(rs: &mut [f32; 1024], seed: i64, ox: i32, oz: i32, p: &mut Primer, mut x: f64, mut y: f64, mut z: f64, width: f32, mut yaw: f32, mut pitch: f32, mut start: i32, mut end: i32, hscale: f64, bio: &mut dyn BiomeAt) {
    let mut random = JavaRandom::new(seed);
    let d0 = (ox * 16 + 8) as f64;
    let d1 = (oz * 16 + 8) as f64;
    let mut f = 0.0f32;
    let mut f1 = 0.0f32;
    if end <= 0 {
        let i = RANGE * 16 - 16;
        end = i - random.next_int_n(i / 4);
    }
    let mut flag2 = false;
    if start == -1 {
        start = end / 2;
        flag2 = true;
    }
    let mut f2 = 1.0f32;
    for (j, v) in rs.iter_mut().enumerate().take(256) {
        if j == 0 || random.next_int_n(3) == 0 {
            f2 = 1.0 + random.next_float() * random.next_float() * 1.0;
        }
        *v = f2 * f2;
    }
    while start < end {
        let mut d9 = 1.5 + (sin(start as f32 * std::f32::consts::PI / end as f32) * width * 1.0) as f64;
        let mut d2 = d9 * hscale;
        d9 *= random.next_float() as f64 * 0.25 + 0.75;
        d2 *= random.next_float() as f64 * 0.25 + 0.75;
        let f3 = cos(pitch);
        let f4 = sin(pitch);
        x += (cos(yaw) * f3) as f64;
        y += f4 as f64;
        z += (sin(yaw) * f3) as f64;
        pitch *= 0.7;
        pitch += f1 * 0.05;
        yaw += f * 0.05;
        f1 *= 0.8;
        f *= 0.5;
        f1 += (random.next_float() - random.next_float()) * random.next_float() * 2.0;
        f += (random.next_float() - random.next_float()) * random.next_float() * 4.0;
        if flag2 || random.next_int_n(4) != 0 {
            let d3 = x - d0;
            let d4 = z - d1;
            let d5 = (end - start) as f64;
            let d6 = (width + 2.0 + 16.0) as f64;
            if d3 * d3 + d4 * d4 - d5 * d5 > d6 * d6 {
                return;
            }
            if x >= d0 - 16.0 - d9 * 2.0 && z >= d1 - 16.0 - d9 * 2.0 && x <= d0 + 16.0 + d9 * 2.0 && z <= d1 + 16.0 + d9 * 2.0 {
                let mut k2 = floor_d(x - d9) - ox * 16 - 1;
                let mut k = floor_d(x + d9) - ox * 16 + 1;
                let mut l2 = floor_d(y - d2) - 1;
                let mut l = floor_d(y + d2) + 1;
                let mut i3 = floor_d(z - d9) - oz * 16 - 1;
                let mut i1 = floor_d(z + d9) - oz * 16 + 1;
                if k2 < 0 {
                    k2 = 0;
                }
                if k > 16 {
                    k = 16;
                }
                if l2 < 1 {
                    l2 = 1;
                }
                if l > 248 {
                    l = 248;
                }
                if i3 < 0 {
                    i3 = 0;
                }
                if i1 > 16 {
                    i1 = 16;
                }
                let mut flag3 = false;
                let mut j1 = k2;
                while !flag3 && j1 < k {
                    let mut k1 = i3;
                    while !flag3 && k1 < i1 {
                        let mut l1 = l + 1;
                        while !flag3 && l1 >= l2 - 1 {
                            if (0..256).contains(&l1) {
                                let b = id_of(p.get(j1, l1, k1));
                                if b == FLOWING_WATER || b == WATER {
                                    flag3 = true;
                                }
                                if l1 != l2 - 1 && j1 != k2 && j1 != k - 1 && k1 != i3 && k1 != i1 - 1 {
                                    l1 = l2;
                                }
                            }
                            l1 -= 1;
                        }
                        k1 += 1;
                    }
                    j1 += 1;
                }
                if !flag3 {
                    for j3 in k2..k {
                        let d10 = ((j3 + ox * 16) as f64 + 0.5 - x) / d9;
                        for i2 in i3..i1 {
                            let d7 = ((i2 + oz * 16) as f64 + 0.5 - z) / d9;
                            let mut flag = false;
                            if d10 * d10 + d7 * d7 < 1.0 {
                                let mut j2 = l;
                                while j2 > l2 {
                                    let d8 = ((j2 - 1) as f64 + 0.5 - y) / d2;
                                    if (d10 * d10 + d7 * d7) * rs[(j2 - 1) as usize] as f64 + d8 * d8 / 6.0 < 1.0 {
                                        let b1 = id_of(p.get(j3, j2, i2));
                                        if b1 == GRASS {
                                            flag = true;
                                        }
                                        if b1 == STONE || b1 == DIRT || b1 == GRASS {
                                            if j2 - 1 < 10 {
                                                p.set(j3, j2, i2, st(FLOWING_LAVA, 0));
                                            } else {
                                                p.set(j3, j2, i2, st(AIR, 0));
                                                if flag && id_of(p.get(j3, j2 - 1, i2)) == DIRT {
                                                    let tb = bio.top_block(j3 + ox * 16, i2 + oz * 16);
                                                    p.set(j3, j2 - 1, i2, tb);
                                                }
                                            }
                                        }
                                    }
                                    j2 -= 1;
                                }
                            }
                        }
                    }
                    if flag2 {
                        break;
                    }
                }
            }
        }
        start += 1;
    }
}
