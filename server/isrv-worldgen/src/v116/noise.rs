//! 1.16.5 잡음 — 정품 levelgen.synth: ctz ImprovedNoise · cub PerlinNoise · cud SimplexNoise · cuc PerlinSimplexNoise · cua NormalNoise,
//! chx WorldgenRandom, afm Mth 의 쓰는 부분. 숫자·순서 정품 그대로.

use crate::rand::JavaRandom;

/// chx WorldgenRandom (java.util.Random + 씨앗 짓기)
#[derive(Clone, Debug)]
pub struct WRand(pub JavaRandom);

impl WRand {
    pub fn new(seed: i64) -> Self {
        WRand(JavaRandom::new(seed))
    }
    pub fn set_seed(&mut self, s: i64) {
        self.0.set_seed(s)
    }
    /// chx.a(int) consumeCount
    pub fn skip(&mut self, n: i32) {
        for _ in 0..n {
            self.0.next(1);
        }
    }
    /// chx.a(int,int) setBaseChunkSeed
    pub fn set_base_chunk_seed(&mut self, x: i32, z: i32) -> i64 {
        let s = (x as i64).wrapping_mul(341873128712).wrapping_add((z as i64).wrapping_mul(132897987541));
        self.set_seed(s);
        s
    }
    /// chx.a(long,int,int) setDecorationSeed
    pub fn set_decoration_seed(&mut self, seed: i64, x: i32, z: i32) -> i64 {
        self.set_seed(seed);
        let a = self.0.next_long() | 1;
        let b = self.0.next_long() | 1;
        let s = (x as i64).wrapping_mul(a).wrapping_add((z as i64).wrapping_mul(b)) ^ seed;
        self.set_seed(s);
        s
    }
    /// chx.b(long,int,int) setFeatureSeed
    pub fn set_feature_seed(&mut self, seed: i64, index: i32, step: i32) -> i64 {
        let s = seed.wrapping_add(index as i64).wrapping_add(10000i64 * step as i64);
        self.set_seed(s);
        s
    }
    /// chx.c(long,int,int) setLargeFeatureSeed
    pub fn set_large_feature_seed(&mut self, seed: i64, x: i32, z: i32) -> i64 {
        self.set_seed(seed);
        let a = self.0.next_long();
        let b = self.0.next_long();
        let s = (x as i64).wrapping_mul(a) ^ (z as i64).wrapping_mul(b) ^ seed;
        self.set_seed(s);
        s
    }
    /// chx.a(long,int,int,int) setLargeFeatureWithSalt
    pub fn set_large_feature_with_salt(&mut self, seed: i64, x: i32, z: i32, salt: i32) -> i64 {
        let s = (x as i64)
            .wrapping_mul(341873128712)
            .wrapping_add((z as i64).wrapping_mul(132897987541))
            .wrapping_add(seed)
            .wrapping_add(salt as i64);
        self.set_seed(s);
        s
    }
    #[inline]
    pub fn next_int(&mut self, n: i32) -> i32 {
        self.0.next_int_n(n)
    }
    #[inline]
    pub fn next_i32(&mut self) -> i32 {
        self.0.next_int()
    }
    #[inline]
    pub fn next_long(&mut self) -> i64 {
        self.0.next_long()
    }
    #[inline]
    pub fn next_bool(&mut self) -> bool {
        self.0.next_bool()
    }
    #[inline]
    pub fn next_float(&mut self) -> f32 {
        self.0.next_float()
    }
    #[inline]
    pub fn next_double(&mut self) -> f64 {
        self.0.next_double()
    }
    /// java.util.Random.nextGaussian
    pub fn next_gaussian(&mut self, keep: &mut Option<f64>) -> f64 {
        if let Some(g) = keep.take() {
            return g;
        }
        loop {
            let v1 = 2.0 * self.next_double() - 1.0;
            let v2 = 2.0 * self.next_double() - 1.0;
            let s = v1 * v1 + v2 * v2;
            if s < 1.0 && s != 0.0 {
                let m = (-2.0 * s.ln() / s).sqrt();
                *keep = Some(v2 * m);
                return v1 * m;
            }
        }
    }
}

// ---- afm Mth ----
#[inline]
pub fn floor(v: f64) -> i32 {
    let i = v as i32;
    if v < i as f64 { i - 1 } else { i }
}
#[inline]
pub fn lfloor(v: f64) -> i64 {
    let i = v as i64;
    if v < i as f64 { i - 1 } else { i }
}
#[inline]
pub fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}
#[inline]
pub fn lerp2(t1: f64, t2: f64, a: f64, b: f64, c: f64, d: f64) -> f64 {
    lerp(t2, lerp(t1, a, b), lerp(t1, c, d))
}
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn lerp3(t1: f64, t2: f64, t3: f64, a: f64, b: f64, c: f64, d: f64, e: f64, f: f64, g: f64, h: f64) -> f64 {
    lerp(t3, lerp2(t1, t2, a, b, c, d), lerp2(t1, t2, e, f, g, h))
}
#[inline]
pub fn clamped_lerp(lo: f64, hi: f64, t: f64) -> f64 {
    if t < 0.0 {
        lo
    } else if t > 1.0 {
        hi
    } else {
        lerp(t, lo, hi)
    }
}
#[inline]
pub fn smoothstep(d: f64) -> f64 {
    d * d * d * (d * (d * 6.0 - 15.0) + 10.0)
}
/// afm.i(double) fastInvSqrt
pub fn fast_inv_sqrt(v: f64) -> f64 {
    let h = 0.5 * v;
    let l = 6910469410427058090i64.wrapping_sub((v.to_bits() as i64) >> 1);
    let d = f64::from_bits(l as u64);
    d * (1.5 - h * d * d)
}

const GRAD: [[i32; 3]; 16] = [
    [1, 1, 0],
    [-1, 1, 0],
    [1, -1, 0],
    [-1, -1, 0],
    [1, 0, 1],
    [-1, 0, 1],
    [1, 0, -1],
    [-1, 0, -1],
    [0, 1, 1],
    [0, -1, 1],
    [0, 1, -1],
    [0, -1, -1],
    [1, 1, 0],
    [0, -1, 1],
    [-1, 1, 0],
    [0, -1, -1],
];
#[inline]
fn dot(g: &[i32; 3], x: f64, y: f64, z: f64) -> f64 {
    g[0] as f64 * x + g[1] as f64 * y + g[2] as f64 * z
}

/// ctz ImprovedNoise
#[derive(Clone)]
pub struct Improved {
    p: [u8; 256],
    pub xo: f64,
    pub yo: f64,
    pub zo: f64,
}

impl Improved {
    pub fn new(r: &mut WRand) -> Self {
        let xo = r.next_double() * 256.0;
        let yo = r.next_double() * 256.0;
        let zo = r.next_double() * 256.0;
        let mut p = [0u8; 256];
        for (i, v) in p.iter_mut().enumerate() {
            *v = i as u8;
        }
        for i in 0..256 {
            let j = r.next_int(256 - i as i32) as usize;
            p.swap(i, i + j);
        }
        Improved { p, xo, yo, zo }
    }
    #[inline]
    fn pp(&self, i: i32) -> i32 {
        self.p[(i & 255) as usize] as i32
    }
    /// ctz.a(x,y,z,yScale,yMax)
    pub fn noise(&self, x: f64, y: f64, z: f64, ys: f64, ymax: f64) -> f64 {
        let (x, y, z) = (x + self.xo, y + self.yo, z + self.zo);
        let (i, j, k) = (floor(x), floor(y), floor(z));
        let (dx, dy, dz) = (x - i as f64, y - j as f64, z - k as f64);
        let (u, v, w) = (smoothstep(dx), smoothstep(dy), smoothstep(dz));
        let off = if ys != 0.0 { floor(ymax.min(dy) / ys) as f64 * ys } else { 0.0 };
        self.sample(i, j, k, dx, dy - off, dz, u, v, w)
    }
    #[allow(clippy::too_many_arguments)]
    fn sample(&self, x: i32, y: i32, z: i32, dx: f64, dy: f64, dz: f64, u: f64, v: f64, w: f64) -> f64 {
        let a = self.pp(x) + y;
        let aa = self.pp(a) + z;
        let ab = self.pp(a + 1) + z;
        let b = self.pp(x + 1) + y;
        let ba = self.pp(b) + z;
        let bb = self.pp(b + 1) + z;
        let g = |h: i32, x: f64, y: f64, z: f64| dot(&GRAD[(h & 15) as usize], x, y, z);
        let n000 = g(self.pp(aa), dx, dy, dz);
        let n100 = g(self.pp(ba), dx - 1.0, dy, dz);
        let n010 = g(self.pp(ab), dx, dy - 1.0, dz);
        let n110 = g(self.pp(bb), dx - 1.0, dy - 1.0, dz);
        let n001 = g(self.pp(aa + 1), dx, dy, dz - 1.0);
        let n101 = g(self.pp(ba + 1), dx - 1.0, dy, dz - 1.0);
        let n011 = g(self.pp(ab + 1), dx, dy - 1.0, dz - 1.0);
        let n111 = g(self.pp(bb + 1), dx - 1.0, dy - 1.0, dz - 1.0);
        lerp3(u, v, w, n000, n100, n010, n110, n001, n101, n011, n111)
    }
}

/// cub.a(double) wrap
#[inline]
pub fn wrap(v: f64) -> f64 {
    v - lfloor(v / 3.3554432E7 + 0.5) as f64 * 3.3554432E7
}

/// cub PerlinNoise
#[derive(Clone)]
pub struct Perlin {
    pub levels: Vec<Option<Improved>>,
    amps: Vec<f64>,
    lowest_freq_input: f64,
    lowest_freq_value: f64,
}

impl Perlin {
    /// new cub(random, IntStream.rangeClosed(lo, hi)) / 옥타브 집합
    pub fn from_octaves(r: &mut WRand, octaves: &[i32]) -> Self {
        let first = *octaves.iter().min().unwrap();
        let last = *octaves.iter().max().unwrap();
        let n = (-first + last + 1) as usize;
        let mut amps = vec![0.0; n];
        for &o in octaves {
            amps[(o - first) as usize] = 1.0;
        }
        Self::new(r, first, amps)
    }
    pub fn range(r: &mut WRand, lo: i32, hi: i32) -> Self {
        let v: Vec<i32> = (lo..=hi).collect();
        Self::from_octaves(r, &v)
    }
    /// cub.a(chx, firstOctave, amplitudes)
    pub fn new(r: &mut WRand, first: i32, amps: Vec<f64>) -> Self {
        let n = amps.len();
        let base = Improved::new(r);
        let z = -first;
        let mut levels: Vec<Option<Improved>> = vec![None; n];
        let mut base_opt = Some(base);
        if z >= 0 && (z as usize) < n && amps[z as usize] != 0.0 {
            levels[z as usize] = base_opt.clone();
        }
        for i in (0..z).rev() {
            if (i as usize) < n {
                if amps[i as usize] != 0.0 {
                    levels[i as usize] = Some(Improved::new(r));
                } else {
                    r.skip(262);
                }
            } else {
                r.skip(262);
            }
        }
        if z < n as i32 - 1 {
            let b = base_opt.take().unwrap();
            let s = (b.noise(0.0, 0.0, 0.0, 0.0, 0.0) * 9.223372036854775807E18) as i64;
            let mut r2 = WRand::new(s);
            for i in z + 1..n as i32 {
                if i >= 0 {
                    if amps[i as usize] != 0.0 {
                        levels[i as usize] = Some(Improved::new(&mut r2));
                    } else {
                        r2.skip(262);
                    }
                } else {
                    r2.skip(262);
                }
            }
        }
        let lowest_freq_input = 2f64.powi(-z);
        let lowest_freq_value = 2f64.powi(n as i32 - 1) / (2f64.powi(n as i32) - 1.0);
        Perlin { levels, amps, lowest_freq_input, lowest_freq_value }
    }
    pub fn noise3(&self, x: f64, y: f64, z: f64) -> f64 {
        self.noise(x, y, z, 0.0, 0.0, false)
    }
    pub fn noise(&self, x: f64, y: f64, z: f64, ys: f64, ymax: f64, fixy: bool) -> f64 {
        let mut v = 0.0;
        let mut f = self.lowest_freq_input;
        let mut a = self.lowest_freq_value;
        for (i, l) in self.levels.iter().enumerate() {
            if let Some(n) = l {
                v += self.amps[i] * n.noise(wrap(x * f), if fixy { -n.yo } else { wrap(y * f) }, wrap(z * f), ys * f, ymax * f) * a;
            }
            f *= 2.0;
            a /= 2.0;
        }
        v
    }
    /// cub.a(int) getOctaveNoise
    pub fn octave(&self, i: usize) -> Option<&Improved> {
        self.levels[self.levels.len() - 1 - i].as_ref()
    }
    /// cue SurfaceNoise.getSurfaceNoiseValue (cub 판)
    pub fn surface(&self, x: f64, y: f64, ys: f64, ymax: f64) -> f64 {
        self.noise(x, y, 0.0, ys, ymax, false)
    }
}

/// cud SimplexNoise
#[derive(Clone)]
pub struct Simplex {
    p: [i32; 512],
    pub xo: f64,
    pub yo: f64,
    pub zo: f64,
}

impl Simplex {
    pub fn new(r: &mut WRand) -> Self {
        let xo = r.next_double() * 256.0;
        let yo = r.next_double() * 256.0;
        let zo = r.next_double() * 256.0;
        let mut p = [0i32; 512];
        for (i, v) in p.iter_mut().take(256).enumerate() {
            *v = i as i32;
        }
        for i in 0..256 {
            let j = r.next_int(256 - i as i32) as usize;
            p.swap(i, j + i);
        }
        Simplex { p, xo, yo, zo }
    }
    #[inline]
    fn pp(&self, i: i32) -> i32 {
        self.p[(i & 255) as usize]
    }
    fn corner(h: i32, x: f64, y: f64, z: f64, base: f64) -> f64 {
        let mut t = base - x * x - y * y - z * z;
        if t < 0.0 {
            0.0
        } else {
            t *= t;
            t * t * dot(&GRAD[h as usize], x, y, z)
        }
    }
    pub fn noise2(&self, x: f64, y: f64) -> f64 {
        let f2 = 0.5 * (3f64.sqrt() - 1.0);
        let g2 = (3.0 - 3f64.sqrt()) / 6.0;
        let s = (x + y) * f2;
        let i = floor(x + s);
        let j = floor(y + s);
        let t = (i + j) as f64 * g2;
        let x0 = x - (i as f64 - t);
        let y0 = y - (j as f64 - t);
        let (i1, j1) = if x0 > y0 { (1, 0) } else { (0, 1) };
        let x1 = x0 - i1 as f64 + g2;
        let y1 = y0 - j1 as f64 + g2;
        let x2 = x0 - 1.0 + 2.0 * g2;
        let y2 = y0 - 1.0 + 2.0 * g2;
        let ii = i & 255;
        let jj = j & 255;
        let g0 = self.pp(ii + self.pp(jj)) % 12;
        let g1 = self.pp(ii + i1 + self.pp(jj + j1)) % 12;
        let g2i = self.pp(ii + 1 + self.pp(jj + 1)) % 12;
        let n0 = Self::corner(g0, x0, y0, 0.0, 0.5);
        let n1 = Self::corner(g1, x1, y1, 0.0, 0.5);
        let n2 = Self::corner(g2i, x2, y2, 0.0, 0.5);
        70.0 * (n0 + n1 + n2)
    }
    pub fn noise3(&self, x: f64, y: f64, z: f64) -> f64 {
        let s = (x + y + z) * 0.3333333333333333;
        let i = floor(x + s);
        let j = floor(y + s);
        let k = floor(z + s);
        let t = (i + j + k) as f64 * 0.16666666666666666;
        let x0 = x - (i as f64 - t);
        let y0 = y - (j as f64 - t);
        let z0 = z - (k as f64 - t);
        let (i1, j1, k1, i2, j2, k2) = if x0 >= y0 {
            if y0 >= z0 {
                (1, 0, 0, 1, 1, 0)
            } else if x0 >= z0 {
                (1, 0, 0, 1, 0, 1)
            } else {
                (0, 0, 1, 1, 0, 1)
            }
        } else if y0 < z0 {
            (0, 0, 1, 0, 1, 1)
        } else if x0 < z0 {
            (0, 1, 0, 0, 1, 1)
        } else {
            (0, 1, 0, 1, 1, 0)
        };
        let x1 = x0 - i1 as f64 + 0.16666666666666666;
        let y1 = y0 - j1 as f64 + 0.16666666666666666;
        let z1 = z0 - k1 as f64 + 0.16666666666666666;
        let x2 = x0 - i2 as f64 + 0.3333333333333333;
        let y2 = y0 - j2 as f64 + 0.3333333333333333;
        let z2 = z0 - k2 as f64 + 0.3333333333333333;
        let x3 = x0 - 1.0 + 0.5;
        let y3 = y0 - 1.0 + 0.5;
        let z3 = z0 - 1.0 + 0.5;
        let (ii, jj, kk) = (i & 255, j & 255, k & 255);
        let g0 = self.pp(ii + self.pp(jj + self.pp(kk))) % 12;
        let g1 = self.pp(ii + i1 + self.pp(jj + j1 + self.pp(kk + k1))) % 12;
        let g2 = self.pp(ii + i2 + self.pp(jj + j2 + self.pp(kk + k2))) % 12;
        let g3 = self.pp(ii + 1 + self.pp(jj + 1 + self.pp(kk + 1))) % 12;
        let n0 = Self::corner(g0, x0, y0, z0, 0.6);
        let n1 = Self::corner(g1, x1, y1, z1, 0.6);
        let n2 = Self::corner(g2, x2, y2, z2, 0.6);
        let n3 = Self::corner(g3, x3, y3, z3, 0.6);
        32.0 * (n0 + n1 + n2 + n3)
    }
}

/// cuc PerlinSimplexNoise
#[derive(Clone)]
pub struct PerlinSimplex {
    levels: Vec<Option<Simplex>>,
    hi_freq_value_factor: f64,
    hi_freq_input_factor: f64,
}

impl PerlinSimplex {
    pub fn range(r: &mut WRand, lo: i32, hi: i32) -> Self {
        let set: Vec<i32> = (lo..=hi).collect();
        Self::new(r, &set)
    }
    pub fn new(r: &mut WRand, set: &[i32]) -> Self {
        let first = -*set.iter().min().unwrap();
        let last = *set.iter().max().unwrap();
        let n = (first + last + 1) as usize;
        let has = |v: i32| set.contains(&v);
        let base = Simplex::new(r);
        let mut levels: Vec<Option<Simplex>> = vec![None; n];
        if last >= 0 && (last as usize) < n && has(0) {
            levels[last as usize] = Some(base.clone());
        }
        for i in last + 1..n as i32 {
            if i >= 0 && has(last - i) {
                levels[i as usize] = Some(Simplex::new(r));
            } else {
                r.skip(262);
            }
        }
        if last > 0 {
            let s = (base.noise3(base.xo, base.yo, base.zo) * 9.223372036854775807E18) as i64;
            let mut r2 = WRand::new(s);
            for i in (0..last).rev() {
                if (i as usize) < n && has(last - i) {
                    levels[i as usize] = Some(Simplex::new(&mut r2));
                } else {
                    r2.skip(262);
                }
            }
        }
        PerlinSimplex { levels, hi_freq_input_factor: 2f64.powi(last), hi_freq_value_factor: 1.0 / (2f64.powi(n as i32) - 1.0) }
    }
    /// 정품 cuc.a(x,y,bool): 빈 칸에서도 배율이 움직인다
    pub fn value(&self, x: f64, y: f64, offs: bool) -> f64 {
        let mut v = 0.0;
        let mut f = self.hi_freq_input_factor;
        let mut a = self.hi_freq_value_factor;
        for l in &self.levels {
            if let Some(l) = l {
                v += l.noise2(x * f + if offs { l.xo } else { 0.0 }, y * f + if offs { l.yo } else { 0.0 }) * a;
            }
            f /= 2.0;
            a *= 2.0;
        }
        v
    }
    /// cue SurfaceNoise (cuc 판): value(x, y, true) * 0.55
    pub fn surface(&self, x: f64, y: f64) -> f64 {
        self.value(x, y, true) * 0.55
    }
}

/// cua NormalNoise
#[derive(Clone)]
pub struct Normal {
    factor: f64,
    a: Perlin,
    b: Perlin,
}

impl Normal {
    pub fn new(r: &mut WRand, first: i32, amps: &[f64]) -> Self {
        let a = Perlin::new(r, first, amps.to_vec());
        let b = Perlin::new(r, first, amps.to_vec());
        let mut lo = i32::MAX;
        let mut hi = i32::MIN;
        for (i, &v) in amps.iter().enumerate() {
            if v != 0.0 {
                lo = lo.min(i as i32);
                hi = hi.max(i as i32);
            }
        }
        let expected = 0.1 * (1.0 + 1.0 / (hi - lo + 1) as f64);
        Normal { factor: 0.16666666666666666 / expected, a, b }
    }
    pub fn value(&self, x: f64, y: f64, z: f64) -> f64 {
        let k = 1.0181268882175227;
        (self.a.noise3(x, y, z) + self.b.noise3(x * k, y * k, z * k)) * self.factor
    }
}
