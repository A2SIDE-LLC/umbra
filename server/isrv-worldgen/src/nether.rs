//! 네더 — 정품 anw ChunkProviderHell · anz MapGenCavesHell · 장식 aoy(HellLava)/aow(Fire)/apd·aox(Glowstone)/aom(Bush)/apj(Minable)
//!
//! 정품은 지형(provideChunk)과 장식(populate)이 Random 하나(`j`)를 같이 쓴다. provideChunk 가 setSeed 하고 표면 단계가
//! 뽑은 뒤의 상태로 다음 populate 가 시작되므로, 장식 결과는 청크를 만든 순서에 따라 달라진다 (정품도 그렇다).
//! 장식 중 없는 청크를 건드려 지형이 새로 생기면 정품은 그 자리에서 `j` 를 다시 setSeed 한다 —
//! [`WorldAccess::take_reseed`] 로 구현체가 알려 주면 그대로 따른다.

use crate::blocks::*;
use crate::genworld::GenWorld;
use crate::mathh::{clamp_d, cos, floor_d, sin};
use crate::noise::Octaves;
use crate::primer::Primer;
use crate::rand::JavaRandom;
use crate::WorldAccess;

pub struct Nether {
    pub seed: i64,
    /// anw.j — 지형·표면·장식이 같이 쓰는 Random
    pub rand: JavaRandom,
    o: Octaves,
    p: Octaves,
    q: Octaves,
    r: Octaves,
    s: Octaves,
    caves: JavaRandom,
    n: Vec<f64>,
    c: Vec<f64>,
    d: Vec<f64>,
    e: Vec<f64>,
    k: Vec<f64>,
    l: Vec<f64>,
    m: Vec<f64>,
    /// aqi MapGenNetherBridge (level.dat MapFeatures)
    pub fortress: Option<crate::structure::fortress::Fortress>,
}

impl Nether {
    pub fn new(seed: i64, map_features: bool) -> Nether {
        let mut j = JavaRandom::new(seed);
        let o = Octaves::new(&mut j, 16);
        let p = Octaves::new(&mut j, 16);
        let q = Octaves::new(&mut j, 8);
        let r = Octaves::new(&mut j, 4);
        let s = Octaves::new(&mut j, 4);
        // a(10)·b(16) 는 계산만 하고 안 쓰지만 Random 을 먹는다
        let _a = Octaves::new(&mut j, 10);
        let _b = Octaves::new(&mut j, 16);
        Nether {
            seed,
            rand: j,
            o,
            p,
            q,
            r,
            s,
            caves: JavaRandom::new(0),
            n: Vec::new(),
            c: Vec::new(),
            d: Vec::new(),
            e: Vec::new(),
            k: Vec::new(),
            l: Vec::new(),
            m: Vec::new(),
            fortress: if map_features { Some(crate::structure::fortress::Fortress::new(seed)) } else { None },
        }
    }

    /// anw.d(int,int) provideChunk — 블록만 (바이옴은 전부 hell 8)
    pub fn provide(&mut self, cx: i32, cz: i32) -> Primer {
        self.rand.set_seed((cx as i64).wrapping_mul(341873128712).wrapping_add((cz as i64).wrapping_mul(132897987541)));
        let mut p = Primer::new();
        self.terrain(cx, cz, &mut p);
        self.surface(cx, cz, &mut p);
        self.hell_caves(cx, cz, &mut p);
        if let Some(f) = &mut self.fortress {
            f.provide(cx, cz);
        }
        p
    }

    /// anw.a(int,int,ans)
    fn terrain(&mut self, cx: i32, cz: i32, p: &mut Primer) {
        let sea = 63 / 2 + 1; // h.F()/2+1 = 32
        self.density(cx * 4, 0, cz * 4);
        let n = &self.n;
        let at = |x: usize, z: usize, y: usize| n[(x * 5 + z) * 17 + y];
        for i in 0..4usize {
            for jj in 0..4usize {
                for k in 0..16usize {
                    let mut d1 = at(i, jj, k);
                    let mut d2 = at(i, jj + 1, k);
                    let mut d3 = at(i + 1, jj, k);
                    let mut d4 = at(i + 1, jj + 1, k);
                    let d5 = (at(i, jj, k + 1) - d1) * 0.125;
                    let d6 = (at(i, jj + 1, k + 1) - d2) * 0.125;
                    let d7 = (at(i + 1, jj, k + 1) - d3) * 0.125;
                    let d8 = (at(i + 1, jj + 1, k + 1) - d4) * 0.125;
                    for l in 0..8usize {
                        let mut d10 = d1;
                        let mut d11 = d2;
                        let d12 = (d3 - d1) * 0.25;
                        let d13 = (d4 - d2) * 0.25;
                        for m in 0..4usize {
                            let mut d15 = d10;
                            let d16 = (d11 - d10) * 0.25;
                            for nn in 0..4usize {
                                let y = (k * 8 + l) as i32;
                                let mut s = AIR;
                                if y < sea {
                                    s = st(LAVA, 0);
                                }
                                if d15 > 0.0 {
                                    s = st(NETHERRACK, 0);
                                }
                                p.set((m + i * 4) as i32, y, (nn + jj * 4) as i32, s);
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
    }

    /// anw.a(double[],int×6) — 5×17×5 밀도
    fn density(&mut self, x: i32, y: i32, z: i32) {
        let (xs, ys, zs) = (5usize, 17usize, 5usize);
        let d0 = 684.412;
        let d1 = 2053.236;
        self.q.generate(&mut self.c, x, y, z, xs, ys, zs, d0 / 80.0, d1 / 60.0, d0 / 80.0);
        self.o.generate(&mut self.d, x, y, z, xs, ys, zs, d0, d1, d0);
        self.p.generate(&mut self.e, x, y, z, xs, ys, zs, d0, d1, d0);
        let mut ad = [0.0f64; 17];
        for (i, v) in ad.iter_mut().enumerate() {
            *v = (i as f64 * std::f64::consts::PI * 6.0 / ys as f64).cos() * 2.0;
            let mut dd = i as f64;
            if i > ys / 2 {
                dd = (ys - 1 - i) as f64;
            }
            if dd < 4.0 {
                dd = 4.0 - dd;
                *v -= dd * dd * dd * 10.0;
            }
        }
        self.n.clear();
        self.n.resize(xs * ys * zs, 0.0);
        let mut idx = 0;
        for _ in 0..xs {
            for _ in 0..zs {
                let d3 = 0.0f64;
                for (k, &d5) in ad.iter().enumerate() {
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
                    d4 -= d5;
                    if k > ys - 4 {
                        let d9 = ((k - (ys - 4)) as f32 / 3.0f32) as f64;
                        d4 = d4 * (1.0 - d9) + -10.0 * d9;
                    }
                    if (k as f64) < d3 {
                        let d9 = clamp_d((d3 - k as f64) / 4.0, 0.0, 1.0);
                        d4 = d4 * (1.0 - d9) + -10.0 * d9;
                    }
                    self.n[idx] = d4;
                    idx += 1;
                }
            }
        }
    }

    /// anw.b(int,int,ans) — 소울샌드·자갈·용암 바다 가장자리·기반암
    fn surface(&mut self, cx: i32, cz: i32, p: &mut Primer) {
        let i = 63 + 1;
        let d0 = 0.03125;
        self.r.generate(&mut self.k, cx * 16, cz * 16, 0, 16, 16, 1, d0, d0, 1.0);
        self.r.generate(&mut self.l, cx * 16, 109, cz * 16, 16, 1, 16, d0, 1.0, d0);
        self.s.generate(&mut self.m, cx * 16, cz * 16, 0, 16, 16, 1, d0 * 2.0, d0 * 2.0, d0 * 2.0);
        let j = &mut self.rand;
        for a in 0..16i32 {
            for b in 0..16i32 {
                let ii = (a + b * 16) as usize;
                let soul = self.k[ii] + j.next_double() * 0.2 > 0.0;
                let gravel = self.l[ii] + j.next_double() * 0.2 > 0.0;
                let depth = (self.m[ii] / 3.0 + 3.0 + j.next_double() * 0.25) as i32;
                let mut run = -1;
                // None = null (공기로 읽힌다)
                let mut top: Option<u16> = Some(st(NETHERRACK, 0));
                let mut filler: u16 = st(NETHERRACK, 0);
                for y in (0..=127).rev() {
                    if y < 127 - j.next_int_n(5) && y > j.next_int_n(5) {
                        let cur = p.get(b, y, a);
                        if id_of(cur) == AIR {
                            run = -1;
                        } else if id_of(cur) == NETHERRACK {
                            if run == -1 {
                                if depth <= 0 {
                                    top = None;
                                    filler = st(NETHERRACK, 0);
                                } else if y >= i - 4 && y <= i + 1 {
                                    top = Some(st(NETHERRACK, 0));
                                    filler = st(NETHERRACK, 0);
                                    if gravel {
                                        top = Some(st(GRAVEL, 0));
                                        filler = st(NETHERRACK, 0);
                                    }
                                    if soul {
                                        top = Some(st(SOUL_SAND, 0));
                                        filler = st(SOUL_SAND, 0);
                                    }
                                }
                                if y < i && top.is_none_or(|t| id_of(t) == AIR) {
                                    top = Some(st(LAVA, 0));
                                }
                                run = depth;
                                if y >= i - 1 {
                                    p.set(b, y, a, top.unwrap_or(AIR));
                                } else {
                                    p.set(b, y, a, filler);
                                }
                            } else if run > 0 {
                                run -= 1;
                                p.set(b, y, a, filler);
                            }
                        }
                    } else {
                        p.set(b, y, a, st(BEDROCK, 0));
                    }
                }
            }
        }
    }

    /// anz MapGenCavesHell (any.a — 반경 8 청크)
    fn hell_caves(&mut self, cx: i32, cz: i32, p: &mut Primer) {
        let r = &mut self.caves;
        let seed = self.seed;
        r.set_seed(seed);
        let j = r.next_long();
        let k = r.next_long();
        for x in cx - 8..=cx + 8 {
            for z in cz - 8..=cz + 8 {
                r.set_seed((x as i64).wrapping_mul(j) ^ (z as i64).wrapping_mul(k) ^ seed);
                hell_recursive(r, x, z, cx, cz, p);
            }
        }
    }

    /// anw.a(amv,int,int) populate
    pub fn populate<W: WorldAccess>(&mut self, cx: i32, cz: i32, w: &mut W) {
        let r = std::mem::replace(&mut self.rand, JavaRandom::new(0));
        let mut p = Pop { w, r };
        let (bx, bz) = (cx * 16, cz * 16);
        if let Some(f) = &mut self.fortress {
            f.populate(&mut p, cx, cz);
            p.sync();
        }
        for _ in 0..8 {
            let (x, y, z) = (p.ni(16) + 8, p.ni(120) + 4, p.ni(16) + 8);
            hell_lava(&mut p, bx + x, y, bz + z, false);
        }
        let mut i = 0;
        loop {
            let a = p.ni(10) + 1;
            let a = p.ni(a) + 1;
            if i >= a {
                break;
            }
            let (x, y, z) = (p.ni(16) + 8, p.ni(120) + 4, p.ni(16) + 8);
            fire(&mut p, bx + x, y, bz + z);
            i += 1;
        }
        let mut i = 0;
        loop {
            let a = p.ni(10) + 1;
            let a = p.ni(a);
            if i >= a {
                break;
            }
            let (x, y, z) = (p.ni(16) + 8, p.ni(120) + 4, p.ni(16) + 8);
            glowstone(&mut p, bx + x, y, bz + z);
            i += 1;
        }
        for _ in 0..10 {
            let (x, y, z) = (p.ni(16) + 8, p.ni(128), p.ni(16) + 8);
            glowstone(&mut p, bx + x, y, bz + z);
        }
        if p.nb() {
            let (x, y, z) = (p.ni(16) + 8, p.ni(128), p.ni(16) + 8);
            mushroom(&mut p, bx + x, y, bz + z, BROWN_MUSHROOM);
        }
        if p.nb() {
            let (x, y, z) = (p.ni(16) + 8, p.ni(128), p.ni(16) + 8);
            mushroom(&mut p, bx + x, y, bz + z, RED_MUSHROOM);
        }
        for _ in 0..16 {
            let (x, y, z) = (p.ni(16), p.ni(108) + 10, p.ni(16));
            quartz(&mut p, bx + x, y, bz + z);
        }
        for _ in 0..16 {
            let (x, y, z) = (p.ni(16), p.ni(108) + 10, p.ni(16));
            hell_lava(&mut p, bx + x, y, bz + z, true);
        }
        p.sync();
        self.rand = p.r;
    }
}

/// anz.a(adm,int,int,int,int,ans) recursiveGenerate
fn hell_recursive(r: &mut JavaRandom, chx: i32, chz: i32, ox: i32, oz: i32, p: &mut Primer) {
    let a = r.next_int_n(10) + 1;
    let a = r.next_int_n(a) + 1;
    let mut n = r.next_int_n(a);
    if r.next_int_n(5) != 0 {
        n = 0;
    }
    for _ in 0..n {
        let d0 = (chx * 16 + r.next_int_n(16)) as f64;
        let d1 = r.next_int_n(128) as f64;
        let d2 = (chz * 16 + r.next_int_n(16)) as f64;
        let mut k = 1;
        if r.next_int_n(4) == 0 {
            let s = r.next_long();
            let w = 1.0 + r.next_float() * 6.0;
            hell_tunnel(s, ox, oz, p, d0, d1, d2, w, 0.0, 0.0, -1, -1, 0.5);
            k += r.next_int_n(4);
        }
        for _ in 0..k {
            let f = r.next_float() * std::f32::consts::PI * 2.0;
            let f1 = (r.next_float() - 0.5) * 2.0 / 8.0;
            let f2 = r.next_float() * 2.0 + r.next_float();
            let s = r.next_long();
            hell_tunnel(s, ox, oz, p, d0, d1, d2, f2 * 2.0, f, f1, 0, 0, 0.5);
        }
    }
}

/// anz.a(long,int,int,ans,double×3,float×3,int,int,double)
#[allow(clippy::too_many_arguments)]
fn hell_tunnel(seed: i64, ox: i32, oz: i32, p: &mut Primer, mut x: f64, mut y: f64, mut z: f64, width: f32, mut yaw: f32, mut pitch: f32, mut start: i32, mut end: i32, hscale: f64) {
    let d0 = (ox * 16 + 8) as f64;
    let d1 = (oz * 16 + 8) as f64;
    let mut f = 0.0f32;
    let mut f1 = 0.0f32;
    let mut random = JavaRandom::new(seed);
    if end <= 0 {
        let i = 8 * 16 - 16;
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
        if !flag2 && start == j && width > 1.0 {
            let s1 = random.next_long();
            let w1 = random.next_float() * 0.5 + 0.5;
            hell_tunnel(s1, ox, oz, p, x, y, z, w1, yaw - std::f32::consts::FRAC_PI_2, pitch / 3.0, start, end, 1.0);
            let s2 = random.next_long();
            let w2 = random.next_float() * 0.5 + 0.5;
            hell_tunnel(s2, ox, oz, p, x, y, z, w2, yaw + std::f32::consts::FRAC_PI_2, pitch / 3.0, start, end, 1.0);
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
                let k2 = (floor_d(x - d2) - ox * 16 - 1).max(0);
                let k = (floor_d(x + d2) - ox * 16 + 1).min(16);
                let l2 = (floor_d(y - d3) - 1).max(1);
                let l = (floor_d(y + d3) + 1).min(120);
                let i3 = (floor_d(z - d2) - oz * 16 - 1).max(0);
                let i1 = (floor_d(z + d2) - oz * 16 + 1).min(16);
                let mut flag3 = false;
                let mut j1 = k2;
                while !flag3 && j1 < k {
                    let mut k1 = i3;
                    while !flag3 && k1 < i1 {
                        let mut l1 = l + 1;
                        while !flag3 && l1 >= l2 - 1 {
                            if (0..128).contains(&l1) {
                                let b = id_of(p.get(j1, l1, k1));
                                if b == FLOWING_LAVA || b == LAVA {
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
                            let mut j2 = l;
                            while j2 > l2 {
                                let d9 = ((j2 - 1) as f64 + 0.5 - y) / d3;
                                if d9 > -0.7 && d10 * d10 + d9 * d9 + d8 * d8 < 1.0 {
                                    let b = id_of(p.get(j3, j2, i2));
                                    if b == NETHERRACK || b == DIRT || b == GRASS {
                                        p.set(j3, j2, i2, AIR);
                                    }
                                }
                                j2 -= 1;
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

/// 장식 중 월드 + 공유 Random. 월드가 「지형을 새로 만들어 j 를 다시 심었다」고 알리면 ([`WorldAccess::take_reseed`]) 따른다
pub struct Pop<'a, W: WorldAccess> {
    pub w: &'a mut W,
    pub r: JavaRandom,
}

impl<W: WorldAccess> Pop<'_, W> {
    /// 정품: 장식 중 생긴 청크의 provideChunk 가 j 를 setSeed + 표면 뽑기까지 한 상태
    pub fn sync(&mut self) {
        if let Some(r) = self.w.take_reseed() {
            self.r = r;
        }
    }
    pub fn ni(&mut self, n: i32) -> i32 {
        self.sync();
        self.r.next_int_n(n)
    }
    pub fn nb(&mut self) -> bool {
        self.sync();
        self.r.next_bool()
    }
    pub fn nf(&mut self) -> f32 {
        self.sync();
        self.r.next_float()
    }
    pub fn nd(&mut self) -> f64 {
        self.sync();
        self.r.next_double()
    }
    pub fn get(&mut self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        self.w.get_block(x, y, z)
    }
    pub fn set(&mut self, x: i32, y: i32, z: i32, s: u16) {
        if !(0..256).contains(&y) {
            return;
        }
        self.w.set_block(x, y, z, s)
    }
    fn air(&mut self, x: i32, y: i32, z: i32) -> bool {
        mat_of(self.get(x, y, z)) == Mat::Air
    }
}

impl<W: WorldAccess> WorldAccess for Pop<'_, W> {
    fn get_block(&mut self, x: i32, y: i32, z: i32) -> u16 {
        self.w.get_block(x, y, z)
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, s: u16) {
        self.w.set_block(x, y, z, s)
    }
    fn height(&mut self, x: i32, z: i32) -> i32 {
        self.w.height(x, z)
    }
    fn biome(&mut self, _x: i32, _z: i32) -> u8 {
        8
    }
    fn area_loaded(&mut self, x0: i32, z0: i32, x1: i32, z1: i32) -> bool {
        self.w.area_loaded(x0, z0, x1, z1)
    }
    fn set_tile(&mut self, x: i32, y: i32, z: i32, t: crate::structure::Tile) {
        self.w.set_tile(x, y, z, t)
    }
    fn take_reseed(&mut self) -> Option<JavaRandom> {
        self.w.take_reseed()
    }
    fn nether(&self) -> bool {
        true
    }
}

/// aoy WorldGenHellLava (afi.k flowing_lava) — `inside` = 정품 생성자 둘째 인자 (true: 바위 속 원천)
fn hell_lava<W: WorldAccess>(p: &mut Pop<W>, x: i32, y: i32, z: i32, inside: bool) {
    if id_of(p.get(x, y + 1, z)) != NETHERRACK {
        return;
    }
    let here = p.get(x, y, z);
    if mat_of(here) != Mat::Air && id_of(here) != NETHERRACK {
        return;
    }
    let ns = [(-1, 0, 0), (1, 0, 0), (0, 0, -1), (0, 0, 1), (0, -1, 0)];
    let mut i = 0;
    for (dx, dy, dz) in ns {
        if id_of(p.get(x + dx, y + dy, z + dz)) == NETHERRACK {
            i += 1;
        }
    }
    let mut j = 0;
    for (dx, dy, dz) in ns {
        if p.air(x + dx, y + dy, z + dz) {
            j += 1;
        }
    }
    if (!inside && i == 4 && j == 1) || i == 5 {
        let mut g = GenWorld::new(p);
        g.set_flags(x, y, z, st(FLOWING_LAVA, 0), 2);
        g.force_tick(x, y, z, FLOWING_LAVA);
    }
}

/// aow WorldGenFire
fn fire<W: WorldAccess>(p: &mut Pop<W>, x: i32, y: i32, z: i32) {
    for _ in 0..64 {
        let px = x + p.ni(8) - p.ni(8);
        let py = y + p.ni(4) - p.ni(4);
        let pz = z + p.ni(8) - p.ni(8);
        if p.air(px, py, pz) && id_of(p.get(px, py - 1, pz)) == NETHERRACK {
            p.set(px, py, pz, st(51, 0));
        }
    }
}

/// apd / aox WorldGenGlowStone1·2 (둘이 같은 코드)
fn glowstone<W: WorldAccess>(p: &mut Pop<W>, x: i32, y: i32, z: i32) {
    if !p.air(x, y, z) || id_of(p.get(x, y + 1, z)) != NETHERRACK {
        return;
    }
    p.set(x, y, z, st(GLOWSTONE, 0));
    // cq.values(): 아래 위 북 남 서 동
    const DIRS: [(i32, i32, i32); 6] = [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)];
    for _ in 0..1500 {
        let qx = x + p.ni(8) - p.ni(8);
        let qy = y - p.ni(12);
        let qz = z + p.ni(8) - p.ni(8);
        if p.air(qx, qy, qz) {
            let mut n = 0;
            for (dx, dy, dz) in DIRS {
                if id_of(p.get(qx + dx, qy + dy, qz + dz)) == GLOWSTONE {
                    n += 1;
                }
                if n > 1 {
                    break;
                }
            }
            if n == 1 {
                p.set(qx, qy, qz, st(GLOWSTONE, 0));
            }
        }
    }
}

/// aom WorldGenBush (버섯). 블록빛은 0 으로 본다 — docs/lanes/rs-dim.md 「정품과 다른 점」
fn mushroom<W: WorldAccess>(p: &mut Pop<W>, x: i32, y: i32, z: i32, block: u16) {
    for _ in 0..64 {
        let px = x + p.ni(8) - p.ni(8);
        let py = y + p.ni(4) - p.ni(4);
        let pz = z + p.ni(8) - p.ni(8);
        if p.air(px, py, pz) && py < 255 && (0..256).contains(&py) {
            let below = p.get(px, py - 1, pz);
            let ok = id_of(below) == MYCELIUM || (id_of(below) == DIRT && meta_of(below) == 2) || is_full_block(below);
            if ok {
                p.set(px, py, pz, st(block, 0));
            }
        }
    }
}

/// apj WorldGenMinable(quartz_ore, 14, netherrack)
fn quartz<W: WorldAccess>(p: &mut Pop<W>, x: i32, y: i32, z: i32) {
    let size = 14;
    let f = p.nf() * std::f32::consts::PI;
    let sz = size as f32;
    let x0 = (x + 8) as f64 + (sin(f) * sz / 8.0) as f64;
    let x1 = (x + 8) as f64 - (sin(f) * sz / 8.0) as f64;
    let z0 = (z + 8) as f64 + (cos(f) * sz / 8.0) as f64;
    let z1 = (z + 8) as f64 - (cos(f) * sz / 8.0) as f64;
    let y0 = (y + p.ni(3) - 2) as f64;
    let y1 = (y + p.ni(3) - 2) as f64;
    for i in 0..size {
        let t = i as f32 / sz;
        let cx = x0 + (x1 - x0) * t as f64;
        let cy = y0 + (y1 - y0) * t as f64;
        let cz = z0 + (z1 - z0) * t as f64;
        let d = p.nd() * size as f64 / 16.0;
        let rh = ((sin(std::f32::consts::PI * t) + 1.0) as f64) * d + 1.0;
        let rv = rh;
        let ax = floor_d(cx - rh / 2.0);
        let ay = floor_d(cy - rv / 2.0);
        let az = floor_d(cz - rh / 2.0);
        let bx = floor_d(cx + rh / 2.0);
        let by = floor_d(cy + rv / 2.0);
        let bz = floor_d(cz + rh / 2.0);
        for xx in ax..=bx {
            let dx = (xx as f64 + 0.5 - cx) / (rh / 2.0);
            if dx * dx < 1.0 {
                for yy in ay..=by {
                    let dy = (yy as f64 + 0.5 - cy) / (rv / 2.0);
                    if dx * dx + dy * dy < 1.0 {
                        for zz in az..=bz {
                            let dz = (zz as f64 + 0.5 - cz) / (rh / 2.0);
                            if dx * dx + dy * dy + dz * dz < 1.0 && id_of(p.get(xx, yy, zz)) == NETHERRACK {
                                p.set(xx, yy, zz, st(QUARTZ_ORE, 0));
                            }
                        }
                    }
                }
            }
        }
    }
}
