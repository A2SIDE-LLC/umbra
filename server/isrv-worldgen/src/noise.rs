//! NoiseGeneratorImproved(arb)·Octaves(arc)·Simplex(arg)·Perlin(ard) — 정품과 같은 순서·같은 부동소수.

use crate::rand::JavaRandom;

const GX: [f64; 16] = [1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0];
const GY: [f64; 16] = [1.0, 1.0, -1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0];
const GZ: [f64; 16] = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 0.0, 1.0, 0.0, -1.0];
const G2X: [f64; 16] = [1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0];
const G2Z: [f64; 16] = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 0.0, 1.0, 0.0, -1.0];

fn make_perm(r: &mut JavaRandom) -> [i32; 512] {
    let mut p = [0i32; 512];
    for i in 0..256 {
        p[i] = i as i32;
    }
    for i in 0..256 {
        let j = (r.next_int_n(256 - i as i32) + i as i32) as usize;
        p.swap(i, j);
        p[i + 256] = p[i];
    }
    p
}

#[derive(Clone)]
pub struct Improved {
    p: [i32; 512],
    pub xo: f64,
    pub yo: f64,
    pub zo: f64,
}

#[inline]
fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}
#[inline]
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}
#[inline]
fn grad2(h: i32, x: f64, z: f64) -> f64 {
    let i = (h & 15) as usize;
    G2X[i] * x + G2Z[i] * z
}
#[inline]
fn grad(h: i32, x: f64, y: f64, z: f64) -> f64 {
    let i = (h & 15) as usize;
    GX[i] * x + GY[i] * y + GZ[i] * z
}
#[inline]
fn floor_i(v: f64) -> i32 {
    let i = v as i32;
    if v < i as f64 { i - 1 } else { i }
}

impl Improved {
    pub fn new(r: &mut JavaRandom) -> Self {
        let xo = r.next_double() * 256.0;
        let yo = r.next_double() * 256.0;
        let zo = r.next_double() * 256.0;
        let p = make_perm(r);
        Improved { p, xo, yo, zo }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn populate(&self, out: &mut [f64], x0: f64, y0: f64, z0: f64, xs: usize, ys: usize, zs: usize, xsc: f64, ysc: f64, zsc: f64, noise_scale: f64) {
        let p = &self.p;
        let inv = 1.0 / noise_scale;
        if ys == 1 {
            let mut idx = 0;
            for i in 0..xs {
                let mut dx = x0 + i as f64 * xsc + self.xo;
                let ix = floor_i(dx);
                let xi = (ix & 255) as usize;
                dx -= ix as f64;
                let fx = fade(dx);
                for k in 0..zs {
                    let mut dz = z0 + k as f64 * zsc + self.zo;
                    let iz = floor_i(dz);
                    let zi = iz & 255;
                    dz -= iz as f64;
                    let fz = fade(dz);
                    let a = p[xi];
                    let aa = p[a as usize] + zi;
                    let b = p[xi + 1];
                    let ba = p[b as usize] + zi;
                    let l1 = lerp(fx, grad2(p[aa as usize], dx, dz), grad(p[ba as usize], dx - 1.0, 0.0, dz));
                    let l2 = lerp(fx, grad(p[aa as usize + 1], dx, 0.0, dz - 1.0), grad(p[ba as usize + 1], dx - 1.0, 0.0, dz - 1.0));
                    let v = lerp(fz, l1, l2);
                    out[idx] += v * inv;
                    idx += 1;
                }
            }
        } else {
            let mut idx = 0;
            let mut last_y = -1i32;
            let (mut l1, mut l2, mut l3, mut l4) = (0.0, 0.0, 0.0, 0.0);
            for i in 0..xs {
                let mut dx = x0 + i as f64 * xsc + self.xo;
                let ix = floor_i(dx);
                let xi = ix & 255;
                dx -= ix as f64;
                let fx = fade(dx);
                for k in 0..zs {
                    let mut dz = z0 + k as f64 * zsc + self.zo;
                    let iz = floor_i(dz);
                    let zi = iz & 255;
                    dz -= iz as f64;
                    let fz = fade(dz);
                    for j in 0..ys {
                        let mut dy = y0 + j as f64 * ysc + self.yo;
                        let iy = floor_i(dy);
                        let yi = iy & 255;
                        dy -= iy as f64;
                        let fy = fade(dy);
                        if j == 0 || yi != last_y {
                            last_y = yi;
                            let a = p[xi as usize] + yi;
                            let aa = p[a as usize] + zi;
                            let ab = p[a as usize + 1] + zi;
                            let b = p[xi as usize + 1] + yi;
                            let ba = p[b as usize] + zi;
                            let bb = p[b as usize + 1] + zi;
                            l1 = lerp(fx, grad(p[aa as usize], dx, dy, dz), grad(p[ba as usize], dx - 1.0, dy, dz));
                            l2 = lerp(fx, grad(p[ab as usize], dx, dy - 1.0, dz), grad(p[bb as usize], dx - 1.0, dy - 1.0, dz));
                            l3 = lerp(fx, grad(p[aa as usize + 1], dx, dy, dz - 1.0), grad(p[ba as usize + 1], dx - 1.0, dy, dz - 1.0));
                            l4 = lerp(fx, grad(p[ab as usize + 1], dx, dy - 1.0, dz - 1.0), grad(p[bb as usize + 1], dx - 1.0, dy - 1.0, dz - 1.0));
                        }
                        let m1 = lerp(fy, l1, l2);
                        let m2 = lerp(fy, l3, l4);
                        let v = lerp(fz, m1, m2);
                        out[idx] += v * inv;
                        idx += 1;
                    }
                }
            }
        }
    }
}

/// NoiseGeneratorOctaves (arc)
#[derive(Clone)]
pub struct Octaves {
    gens: Vec<Improved>,
}

impl Octaves {
    pub fn new(r: &mut JavaRandom, n: usize) -> Self {
        Octaves { gens: (0..n).map(|_| Improved::new(r)).collect() }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn generate(&self, out: &mut Vec<f64>, x: i32, y: i32, z: i32, xs: usize, ys: usize, zs: usize, xsc: f64, ysc: f64, zsc: f64) {
        out.clear();
        out.resize(xs * ys * zs, 0.0);
        let mut d3 = 1.0f64;
        for g in &self.gens {
            let mut d0 = x as f64 * d3 * xsc;
            let d1 = y as f64 * d3 * ysc;
            let mut d2 = z as f64 * d3 * zsc;
            let mut k = crate::mathh::floor_d_long(d0);
            let mut l = crate::mathh::floor_d_long(d2);
            d0 -= k as f64;
            d2 -= l as f64;
            k %= 16777216;
            l %= 16777216;
            d0 += k as f64;
            d2 += l as f64;
            g.populate(out, d0, d1, d2, xs, ys, zs, xsc * d3, ysc * d3, zsc * d3, d3);
            d3 /= 2.0;
        }
    }

    /// 2D 판 (y=10, ySize=1, yScale=1.0)
    pub fn gen2d(&self, out: &mut Vec<f64>, x: i32, z: i32, xs: usize, zs: usize, xsc: f64, zsc: f64) {
        self.generate(out, x, 10, z, xs, 1, zs, xsc, 1.0, zsc)
    }
}

/// NoiseGeneratorSimplex (arg)
#[derive(Clone)]
pub struct Simplex {
    p: [i32; 512],
    pub xo: f64,
    pub yo: f64,
    pub zo: f64,
}

const GRAD3: [[i32; 3]; 12] = [[1, 1, 0], [-1, 1, 0], [1, -1, 0], [-1, -1, 0], [1, 0, 1], [-1, 0, 1], [1, 0, -1], [-1, 0, -1], [0, 1, 1], [0, -1, 1], [0, 1, -1], [0, -1, -1]];

#[inline]
fn fastfloor(v: f64) -> i32 {
    if v > 0.0 { v as i32 } else { v as i32 - 1 }
}
#[inline]
fn dot(g: &[i32; 3], x: f64, y: f64) -> f64 {
    g[0] as f64 * x + g[1] as f64 * y
}

fn sqrt3() -> f64 {
    3.0f64.sqrt()
}

impl Simplex {
    pub fn new(r: &mut JavaRandom) -> Self {
        let xo = r.next_double() * 256.0;
        let yo = r.next_double() * 256.0;
        let zo = r.next_double() * 256.0;
        let p = make_perm(r);
        Simplex { p, xo, yo, zo }
    }

    #[inline]
    fn corner(&self, x: f64, y: f64, gi: i32) -> f64 {
        let mut t = 0.5 - x * x - y * y;
        if t < 0.0 {
            0.0
        } else {
            t *= t;
            t * t * dot(&GRAD3[gi as usize], x, y)
        }
    }

    pub fn value(&self, x: f64, y: f64) -> f64 {
        let s3 = sqrt3();
        let f2 = 0.5 * (s3 - 1.0);
        let s = (x + y) * f2;
        let i = fastfloor(x + s);
        let j = fastfloor(y + s);
        let g2 = (3.0 - s3) / 6.0;
        let t = (i + j) as f64 * g2;
        let x0 = x - (i as f64 - t);
        let y0 = y - (j as f64 - t);
        let (i1, j1) = if x0 > y0 { (1, 0) } else { (0, 1) };
        let x1 = x0 - i1 as f64 + g2;
        let y1 = y0 - j1 as f64 + g2;
        let x2 = x0 - 1.0 + 2.0 * g2;
        let y2 = y0 - 1.0 + 2.0 * g2;
        let ii = (i & 255) as usize;
        let jj = (j & 255) as usize;
        let p = &self.p;
        let gi0 = p[ii + p[jj] as usize] % 12;
        let gi1 = p[ii + i1 + p[jj + j1] as usize] % 12;
        let gi2 = p[ii + 1 + p[jj + 1] as usize] % 12;
        70.0 * (self.corner(x0, y0, gi0) + self.corner(x1, y1, gi1) + self.corner(x2, y2, gi2))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add(&self, out: &mut [f64], x: f64, z: f64, xs: usize, zs: usize, xsc: f64, zsc: f64, amp: f64) {
        let s3 = sqrt3();
        let f2 = 0.5 * (s3 - 1.0);
        let g2 = (3.0 - s3) / 6.0;
        let p = &self.p;
        let mut idx = 0;
        for jz in 0..zs {
            let d0 = (z + jz as f64) * zsc + self.yo;
            for kx in 0..xs {
                let d1 = (x + kx as f64) * xsc + self.xo;
                let s = (d1 + d0) * f2;
                let i = fastfloor(d1 + s);
                let j = fastfloor(d0 + s);
                let t = (i + j) as f64 * g2;
                let x0 = d1 - (i as f64 - t);
                let y0 = d0 - (j as f64 - t);
                let (i1, j1) = if x0 > y0 { (1, 0) } else { (0, 1) };
                let x1 = x0 - i1 as f64 + g2;
                let y1 = y0 - j1 as f64 + g2;
                let x2 = x0 - 1.0 + 2.0 * g2;
                let y2 = y0 - 1.0 + 2.0 * g2;
                let ii = (i & 255) as usize;
                let jj = (j & 255) as usize;
                let gi0 = p[ii + p[jj] as usize] % 12;
                let gi1 = p[ii + i1 + p[jj + j1] as usize] % 12;
                let gi2 = p[ii + 1 + p[jj + 1] as usize] % 12;
                let v = 70.0 * (self.corner(x0, y0, gi0) + self.corner(x1, y1, gi1) + self.corner(x2, y2, gi2));
                out[idx] += v * amp;
                idx += 1;
            }
        }
    }
}

/// NoiseGeneratorPerlin (ard) — 심플렉스 옥타브
#[derive(Clone)]
pub struct PerlinOctaves {
    gens: Vec<Simplex>,
}

impl PerlinOctaves {
    pub fn new(r: &mut JavaRandom, n: usize) -> Self {
        PerlinOctaves { gens: (0..n).map(|_| Simplex::new(r)).collect() }
    }
    pub fn value(&self, x: f64, z: f64) -> f64 {
        let mut d0 = 0.0;
        let mut d1 = 1.0;
        for g in &self.gens {
            d0 += g.value(x * d1, z * d1) / d1;
            d1 /= 2.0;
        }
        d0
    }
    #[allow(clippy::too_many_arguments)]
    pub fn generate(&self, out: &mut Vec<f64>, x: f64, z: f64, xs: usize, zs: usize, xsc: f64, zsc: f64, p12: f64) {
        self.gen_full(out, x, z, xs, zs, xsc, zsc, p12, 0.5)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn gen_full(&self, out: &mut Vec<f64>, x: f64, z: f64, xs: usize, zs: usize, xsc: f64, zsc: f64, p12: f64, p14: f64) {
        out.clear();
        out.resize(xs * zs, 0.0);
        let mut d1 = 1.0;
        let mut d0 = 1.0;
        for g in &self.gens {
            g.add(out, x, z, xs, zs, xsc * d0 * d1, zsc * d0 * d1, 0.55 / d1);
            d0 *= p12;
            d1 *= p14;
        }
    }
}
