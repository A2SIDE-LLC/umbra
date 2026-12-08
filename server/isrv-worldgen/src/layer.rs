//! GenLayer 바이옴 체인 (ase 와 그 하위 클래스) — 순서·시드 섞기 정품 그대로.

use crate::biome as b;

const M: i64 = 6364136223846793005;
const A: i64 = 1442695040888963407;

#[inline]
fn mix(s: i64) -> i64 {
    s.wrapping_mul(s.wrapping_mul(M).wrapping_add(A))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EdgeMode {
    CoolWarm,
    HeatIce,
    Special,
}

#[derive(Clone, Debug)]
pub enum Kind {
    Island,
    FuzzyZoom,
    Zoom,
    AddIsland,
    RemoveTooMuchOcean,
    AddSnow,
    Edge(EdgeMode),
    AddMushroomIsland,
    DeepOcean,
    RiverInit,
    Biome { default11: bool, fixed: i32 },
    BiomeEdge,
    Hills,
    River,
    Smooth,
    RareBiome,
    Shore,
    RiverMix,
    Voronoi,
}

pub struct Layer {
    kind: Kind,
    base_seed: i64,
    world_seed: i64,
    cs: i64,
    parent: Option<Box<Layer>>,
    parent2: Option<Box<Layer>>,
}

impl Layer {
    fn new(seed: i64, kind: Kind, parent: Option<Layer>) -> Layer {
        let mut bs = seed;
        bs = mix(bs).wrapping_add(seed);
        bs = mix(bs).wrapping_add(seed);
        bs = mix(bs).wrapping_add(seed);
        Layer { kind, base_seed: bs, world_seed: 0, cs: 0, parent: parent.map(Box::new), parent2: None }
    }
    fn with2(seed: i64, kind: Kind, p1: Layer, p2: Layer) -> Layer {
        let mut l = Layer::new(seed, kind, Some(p1));
        l.parent2 = Some(Box::new(p2));
        l
    }

    fn magnify(seed: i64, mut l: Layer, n: i32) -> Layer {
        for i in 0..n {
            l = Layer::new(seed + i as i64, Kind::Zoom, Some(l));
        }
        l
    }

    pub fn init_world_seed(&mut self, seed: i64) {
        match self.kind {
            Kind::RiverMix => {
                // ask.a(long): c, d 를 먼저, 그리고 super (parent 없음)
                self.parent.as_mut().unwrap().init_world_seed(seed);
                self.parent2.as_mut().unwrap().init_world_seed(seed);
            }
            Kind::Hills => {
                self.parent.as_mut().unwrap().init_world_seed(seed);
                // 정품: GenLayerHills 의 강 레이어(zoom 2개)는 initWorldGenSeed 를 받지 않는다(worldGenSeed=0).
                // 다만 그 밑의 RiverInit 객체는 강 가지와 공유돼 있어 시드가 들어간다 — 여기선 복제본이라 직접 넣는다.
                let z1 = self.parent2.as_mut().unwrap();
                let z0 = z1.parent.as_mut().unwrap();
                z0.parent.as_mut().unwrap().init_world_seed(seed);
            }
            _ => {
                if let Some(p) = self.parent.as_mut() {
                    p.init_world_seed(seed);
                }
            }
        }
        self.world_seed = seed;
        let mut w = seed;
        w = mix(w).wrapping_add(self.base_seed);
        w = mix(w).wrapping_add(self.base_seed);
        w = mix(w).wrapping_add(self.base_seed);
        self.world_seed = w;
    }

    #[inline]
    fn init_chunk(&mut self, x: i64, z: i64) {
        let mut c = self.world_seed;
        c = mix(c).wrapping_add(x);
        c = mix(c).wrapping_add(z);
        c = mix(c).wrapping_add(x);
        c = mix(c).wrapping_add(z);
        self.cs = c;
    }

    #[inline]
    fn next_int(&mut self, n: i32) -> i32 {
        let mut r = ((self.cs >> 24) % n as i64) as i32;
        if r < 0 {
            r += n;
        }
        self.cs = mix(self.cs).wrapping_add(self.world_seed);
        r
    }

    #[inline]
    fn select(&mut self, v: &[i32]) -> i32 {
        v[self.next_int(v.len() as i32) as usize]
    }

    fn mode_or_random(&mut self, a: i32, b: i32, c: i32, d: i32) -> i32 {
        if b == c && c == d {
            b
        } else if a == b && a == c {
            a
        } else if a == b && a == d {
            a
        } else if a == c && a == d {
            a
        } else if a == b && c != d {
            a
        } else if a == c && b != d {
            a
        } else if a == d && b != c {
            a
        } else if b == c && a != d {
            b
        } else if b == d && a != c {
            b
        } else if c == d && a != b {
            c
        } else {
            self.select(&[a, b, c, d])
        }
    }

    fn p(&mut self, x: i32, z: i32, w: i32, h: i32) -> Vec<i32> {
        self.parent.as_mut().unwrap().get_ints(x, z, w, h)
    }

    pub fn get_ints(&mut self, x: i32, z: i32, w: i32, h: i32) -> Vec<i32> {
        let wu = w as usize;
        match self.kind.clone() {
            Kind::Island => {
                let mut out = vec![0; (w * h) as usize];
                for j in 0..h {
                    for i in 0..w {
                        self.init_chunk((x + i) as i64, (z + j) as i64);
                        out[(i + j * w) as usize] = if self.next_int(10) == 0 { 1 } else { 0 };
                    }
                }
                if x > -w && x <= 0 && z > -h && z <= 0 {
                    out[(-x + -z * w) as usize] = 1;
                }
                out
            }
            Kind::Zoom | Kind::FuzzyZoom => {
                let fuzzy = matches!(self.kind, Kind::FuzzyZoom);
                let px = x >> 1;
                let pz = z >> 1;
                let pw = (w >> 1) + 2;
                let ph = (h >> 1) + 2;
                let pin = self.p(px, pz, pw, ph);
                let i2 = (pw - 1) << 1;
                let j2 = (ph - 1) << 1;
                let mut tmp = vec![0; (i2 * j2) as usize];
                for i1 in 0..ph - 1 {
                    let mut l1 = ((i1 << 1) * i2) as usize;
                    let mut j = 0;
                    let mut k2 = pin[(j + i1 * pw) as usize];
                    let mut l2 = pin[(j + (i1 + 1) * pw) as usize];
                    while j < pw - 1 {
                        self.init_chunk(((j + px) << 1) as i64, ((i1 + pz) << 1) as i64);
                        let i3 = pin[(j + 1 + i1 * pw) as usize];
                        let j3 = pin[(j + 1 + (i1 + 1) * pw) as usize];
                        tmp[l1] = k2;
                        tmp[l1 + i2 as usize] = self.select(&[k2, l2]);
                        l1 += 1;
                        tmp[l1] = self.select(&[k2, i3]);
                        tmp[l1 + i2 as usize] = if fuzzy { self.select(&[k2, i3, l2, j3]) } else { self.mode_or_random(k2, i3, l2, j3) };
                        l1 += 1;
                        k2 = i3;
                        l2 = j3;
                        j += 1;
                    }
                }
                let mut out = vec![0; (w * h) as usize];
                for r in 0..h {
                    let src = ((r + (z & 1)) * i2 + (x & 1)) as usize;
                    out[(r * w) as usize..(r * w) as usize + wu].copy_from_slice(&tmp[src..src + wu]);
                }
                out
            }
            Kind::AddIsland => {
                let pw = w + 2;
                let pin = self.p(x - 1, z - 1, w + 2, h + 2);
                let mut out = vec![0; (w * h) as usize];
                for j in 0..h {
                    for i in 0..w {
                        let a = pin[(i + j * pw) as usize];
                        let bb = pin[(i + 2 + j * pw) as usize];
                        let c = pin[(i + (j + 2) * pw) as usize];
                        let d = pin[(i + 2 + (j + 2) * pw) as usize];
                        let k = pin[(i + 1 + (j + 1) * pw) as usize];
                        self.init_chunk((i + x) as i64, (j + z) as i64);
                        let o = &mut 0;
                        if k != 0 || a == 0 && bb == 0 && c == 0 && d == 0 {
                            if k > 0 && (a == 0 || bb == 0 || c == 0 || d == 0) {
                                if self.next_int(5) == 0 {
                                    *o = if k == 4 { 4 } else { 0 };
                                } else {
                                    *o = k;
                                }
                            } else {
                                *o = k;
                            }
                        } else {
                            let mut n = 1;
                            let mut v = 1;
                            if a != 0 {
                                let r = self.next_int(n);
                                n += 1;
                                if r == 0 {
                                    v = a;
                                }
                            }
                            if bb != 0 {
                                let r = self.next_int(n);
                                n += 1;
                                if r == 0 {
                                    v = bb;
                                }
                            }
                            if c != 0 {
                                let r = self.next_int(n);
                                n += 1;
                                if r == 0 {
                                    v = c;
                                }
                            }
                            if d != 0 {
                                let r = self.next_int(n);
                                if r == 0 {
                                    v = d;
                                }
                            }
                            if self.next_int(3) == 0 {
                                *o = v;
                            } else if v == 4 {
                                *o = 4;
                            } else {
                                *o = 0;
                            }
                        }
                        out[(i + j * w) as usize] = *o;
                    }
                }
                out
            }
            Kind::RemoveTooMuchOcean => {
                let pw = w + 2;
                let pin = self.p(x - 1, z - 1, w + 2, h + 2);
                let mut out = vec![0; (w * h) as usize];
                for j in 0..h {
                    for i in 0..w {
                        let n = pin[(i + 1 + j * pw) as usize];
                        let e = pin[(i + 2 + (j + 1) * pw) as usize];
                        let ww = pin[(i + (j + 1) * pw) as usize];
                        let s = pin[(i + 1 + (j + 2) * pw) as usize];
                        let k = pin[(i + 1 + (j + 1) * pw) as usize];
                        out[(i + j * w) as usize] = k;
                        self.init_chunk((i + x) as i64, (j + z) as i64);
                        if k == 0 && n == 0 && e == 0 && ww == 0 && s == 0 && self.next_int(2) == 0 {
                            out[(i + j * w) as usize] = 1;
                        }
                    }
                }
                out
            }
            Kind::AddSnow => {
                let pw = w + 2;
                let pin = self.p(x - 1, z - 1, w + 2, h + 2);
                let mut out = vec![0; (w * h) as usize];
                for j in 0..h {
                    for i in 0..w {
                        let k = pin[(i + 1 + (j + 1) * pw) as usize];
                        self.init_chunk((i + x) as i64, (j + z) as i64);
                        out[(i + j * w) as usize] = if k == 0 {
                            0
                        } else {
                            let r = self.next_int(6);
                            if r == 0 {
                                4
                            } else if r <= 1 {
                                3
                            } else {
                                1
                            }
                        };
                    }
                }
                out
            }
            Kind::Edge(mode) => match mode {
                EdgeMode::CoolWarm | EdgeMode::HeatIce => {
                    let pw = w + 2;
                    let pin = self.p(x - 1, z - 1, w + 2, h + 2);
                    let mut out = vec![0; (w * h) as usize];
                    for j in 0..h {
                        for i in 0..w {
                            if mode == EdgeMode::CoolWarm {
                                self.init_chunk((i + x) as i64, (j + z) as i64);
                            }
                            let mut k = pin[(i + 1 + (j + 1) * pw) as usize];
                            let n = pin[(i + 1 + j * pw) as usize];
                            let e = pin[(i + 2 + (j + 1) * pw) as usize];
                            let ww = pin[(i + (j + 1) * pw) as usize];
                            let s = pin[(i + 1 + (j + 2) * pw) as usize];
                            if mode == EdgeMode::CoolWarm {
                                if k == 1 && (n == 3 || e == 3 || ww == 3 || s == 3 || n == 4 || e == 4 || ww == 4 || s == 4) {
                                    k = 2;
                                }
                            } else if k == 4 && (n == 2 || e == 2 || ww == 2 || s == 2 || n == 1 || e == 1 || ww == 1 || s == 1) {
                                k = 3;
                            }
                            out[(i + j * w) as usize] = k;
                        }
                    }
                    out
                }
                EdgeMode::Special => {
                    let pin = self.p(x, z, w, h);
                    let mut out = vec![0; (w * h) as usize];
                    for j in 0..h {
                        for i in 0..w {
                            self.init_chunk((i + x) as i64, (j + z) as i64);
                            let mut k = pin[(i + j * w) as usize];
                            if k != 0 && self.next_int(13) == 0 {
                                k |= ((1 + self.next_int(15)) << 8) & 3840;
                            }
                            out[(i + j * w) as usize] = k;
                        }
                    }
                    out
                }
            },
            Kind::AddMushroomIsland => {
                let pw = w + 2;
                let pin = self.p(x - 1, z - 1, w + 2, h + 2);
                let mut out = vec![0; (w * h) as usize];
                for j in 0..h {
                    for i in 0..w {
                        let a = pin[(i + j * pw) as usize];
                        let bb = pin[(i + 2 + j * pw) as usize];
                        let c = pin[(i + (j + 2) * pw) as usize];
                        let d = pin[(i + 2 + (j + 2) * pw) as usize];
                        let k = pin[(i + 1 + (j + 1) * pw) as usize];
                        self.init_chunk((i + x) as i64, (j + z) as i64);
                        out[(i + j * w) as usize] = if k == 0 && a == 0 && bb == 0 && c == 0 && d == 0 && self.next_int(100) == 0 { b::MUSHROOM_ISLAND } else { k };
                    }
                }
                out
            }
            Kind::DeepOcean => {
                let pw = w + 2;
                let pin = self.p(x - 1, z - 1, w + 2, h + 2);
                let mut out = vec![0; (w * h) as usize];
                for j in 0..h {
                    for i in 0..w {
                        let n = pin[(i + 1 + j * pw) as usize];
                        let e = pin[(i + 2 + (j + 1) * pw) as usize];
                        let ww = pin[(i + (j + 1) * pw) as usize];
                        let s = pin[(i + 1 + (j + 2) * pw) as usize];
                        let k = pin[(i + 1 + (j + 1) * pw) as usize];
                        let c = (n == 0) as i32 + (e == 0) as i32 + (ww == 0) as i32 + (s == 0) as i32;
                        out[(i + j * w) as usize] = if k == 0 && c > 3 { b::DEEP_OCEAN } else { k };
                    }
                }
                out
            }
            Kind::RiverInit => {
                let pin = self.p(x, z, w, h);
                let mut out = vec![0; (w * h) as usize];
                for j in 0..h {
                    for i in 0..w {
                        self.init_chunk((i + x) as i64, (j + z) as i64);
                        out[(i + j * w) as usize] = if pin[(i + j * w) as usize] > 0 { self.next_int(299999) + 2 } else { 0 };
                    }
                }
                out
            }
            Kind::Biome { default11, fixed } => {
                let pin = self.p(x, z, w, h);
                let mut out = vec![0; (w * h) as usize];
                let warm: &[i32] = if default11 { &[b::DESERT, b::FOREST, b::EXTREME_HILLS, b::SWAMPLAND, b::PLAINS, b::TAIGA] } else { &[b::DESERT, b::DESERT, b::DESERT, b::SAVANNA, b::SAVANNA, b::PLAINS] };
                let medium = [b::FOREST, b::ROOFED_FOREST, b::EXTREME_HILLS, b::PLAINS, b::BIRCH_FOREST, b::SWAMPLAND];
                let cold = [b::FOREST, b::EXTREME_HILLS, b::TAIGA, b::PLAINS];
                let ice = [b::ICE_PLAINS, b::ICE_PLAINS, b::ICE_PLAINS, b::COLD_TAIGA];
                for j in 0..h {
                    for i in 0..w {
                        self.init_chunk((i + x) as i64, (j + z) as i64);
                        let mut k = pin[(i + j * w) as usize];
                        let l = (k & 3840) >> 8;
                        k &= -3841;
                        let o = if fixed >= 0 {
                            fixed
                        } else if is_oceanic(k) {
                            k
                        } else if k == b::MUSHROOM_ISLAND {
                            k
                        } else if k == 1 {
                            if l > 0 {
                                if self.next_int(3) == 0 { b::MESA_PLATEAU } else { b::MESA_PLATEAU_F }
                            } else {
                                warm[self.next_int(warm.len() as i32) as usize]
                            }
                        } else if k == 2 {
                            if l > 0 { b::JUNGLE } else { medium[self.next_int(6) as usize] }
                        } else if k == 3 {
                            if l > 0 { b::MEGA_TAIGA } else { cold[self.next_int(4) as usize] }
                        } else if k == 4 {
                            ice[self.next_int(4) as usize]
                        } else {
                            b::MUSHROOM_ISLAND
                        };
                        out[(i + j * w) as usize] = o;
                    }
                }
                out
            }
            Kind::BiomeEdge => {
                let pw = (w + 2) as usize;
                let pin = self.p(x - 1, z - 1, w + 2, h + 2);
                let mut out = vec![0; (w * h) as usize];
                for j in 0..h as usize {
                    for i in 0..w as usize {
                        self.init_chunk(i as i64 + x as i64, j as i64 + z as i64);
                        let k = pin[i + 1 + (j + 1) * pw];
                        let n = pin[i + 1 + j * pw];
                        let e = pin[i + 2 + (j + 1) * pw];
                        let ww = pin[i + (j + 1) * pw];
                        let s = pin[i + 1 + (j + 2) * pw];
                        let o = &mut out[i + j * wu];
                        if edge_if_necessary(k, [n, e, ww, s], b::EXTREME_HILLS, b::EXTREME_HILLS_EDGE, o)
                            || replace_edge(k, [n, e, ww, s], b::MESA_PLATEAU_F, b::MESA, o)
                            || replace_edge(k, [n, e, ww, s], b::MESA_PLATEAU, b::MESA, o)
                            || replace_edge(k, [n, e, ww, s], b::MEGA_TAIGA, b::TAIGA, o)
                        {
                            continue;
                        }
                        if k == b::DESERT {
                            *o = if n != b::ICE_PLAINS && e != b::ICE_PLAINS && ww != b::ICE_PLAINS && s != b::ICE_PLAINS { k } else { b::EXTREME_HILLS_PLUS };
                        } else if k == b::SWAMPLAND {
                            let any = |id: i32| n == id || e == id || ww == id || s == id;
                            if any(b::DESERT) || any(b::COLD_TAIGA) || any(b::ICE_PLAINS) {
                                *o = b::PLAINS;
                            } else if n != b::JUNGLE && s != b::JUNGLE && e != b::JUNGLE && ww != b::JUNGLE {
                                *o = k;
                            } else {
                                *o = b::JUNGLE_EDGE;
                            }
                        } else {
                            *o = k;
                        }
                    }
                }
                out
            }
            Kind::Hills => {
                let pw = (w + 2) as usize;
                let pin = self.p(x - 1, z - 1, w + 2, h + 2);
                let rin = self.parent2.as_mut().unwrap().get_ints(x - 1, z - 1, w + 2, h + 2);
                let mut out = vec![0; (w * h) as usize];
                for j in 0..h as usize {
                    for i in 0..w as usize {
                        self.init_chunk(i as i64 + x as i64, j as i64 + z as i64);
                        let k = pin[i + 1 + (j + 1) * pw];
                        let l = rin[i + 1 + (j + 1) * pw];
                        let flag = (l - 2) % 29 == 0;
                        let o: i32;
                        if k != 0 && l >= 2 && (l - 2) % 29 == 1 && k < 128 {
                            o = if b::get(k + 128).is_some() { k + 128 } else { k };
                        } else if self.next_int(3) != 0 && !flag {
                            o = k;
                        } else {
                            let mut m = k;
                            if k == b::DESERT {
                                m = b::DESERT_HILLS;
                            } else if k == b::FOREST {
                                m = b::FOREST_HILLS;
                            } else if k == b::BIRCH_FOREST {
                                m = b::BIRCH_FOREST_HILLS;
                            } else if k == b::ROOFED_FOREST {
                                m = b::PLAINS;
                            } else if k == b::TAIGA {
                                m = b::TAIGA_HILLS;
                            } else if k == b::MEGA_TAIGA {
                                m = b::MEGA_TAIGA_HILLS;
                            } else if k == b::COLD_TAIGA {
                                m = b::COLD_TAIGA_HILLS;
                            } else if k == b::PLAINS {
                                m = if self.next_int(3) == 0 { b::FOREST_HILLS } else { b::FOREST };
                            } else if k == b::ICE_PLAINS {
                                m = b::ICE_MOUNTAINS;
                            } else if k == b::JUNGLE {
                                m = b::JUNGLE_HILLS;
                            } else if k == b::OCEAN {
                                m = b::DEEP_OCEAN;
                            } else if k == b::EXTREME_HILLS {
                                m = b::EXTREME_HILLS_PLUS;
                            } else if k == b::SAVANNA {
                                m = b::SAVANNA_PLATEAU;
                            } else if equal_or_mesa_plateau(k, b::MESA_PLATEAU_F) {
                                m = b::MESA;
                            } else if k == b::DEEP_OCEAN && self.next_int(3) == 0 {
                                m = if self.next_int(2) == 0 { b::PLAINS } else { b::FOREST };
                            }
                            if flag && m != k {
                                if b::get(m + 128).is_some() {
                                    m += 128;
                                } else {
                                    m = k;
                                }
                            }
                            if m == k {
                                o = k;
                            } else {
                                let n = pin[i + 1 + j * pw];
                                let e = pin[i + 2 + (j + 1) * pw];
                                let ww = pin[i + (j + 1) * pw];
                                let s = pin[i + 1 + (j + 2) * pw];
                                let c = equal_or_mesa_plateau(n, k) as i32 + equal_or_mesa_plateau(e, k) as i32 + equal_or_mesa_plateau(ww, k) as i32 + equal_or_mesa_plateau(s, k) as i32;
                                o = if c >= 3 { m } else { k };
                            }
                        }
                        out[i + j * wu] = o;
                    }
                }
                out
            }
            Kind::River => {
                let pw = (w + 2) as usize;
                let pin = self.p(x - 1, z - 1, w + 2, h + 2);
                let f = |v: i32| if v >= 2 { 2 + (v & 1) } else { v };
                let mut out = vec![0; (w * h) as usize];
                for j in 0..h as usize {
                    for i in 0..w as usize {
                        let ww = f(pin[i + (j + 1) * pw]);
                        let e = f(pin[i + 2 + (j + 1) * pw]);
                        let n = f(pin[i + 1 + j * pw]);
                        let s = f(pin[i + 1 + (j + 2) * pw]);
                        let k = f(pin[i + 1 + (j + 1) * pw]);
                        out[i + j * wu] = if k == ww && k == n && k == e && k == s { -1 } else { b::RIVER };
                    }
                }
                out
            }
            Kind::Smooth => {
                let pw = (w + 2) as usize;
                let pin = self.p(x - 1, z - 1, w + 2, h + 2);
                let mut out = vec![0; (w * h) as usize];
                for j in 0..h as usize {
                    for i in 0..w as usize {
                        let ww = pin[i + (j + 1) * pw];
                        let e = pin[i + 2 + (j + 1) * pw];
                        let n = pin[i + 1 + j * pw];
                        let s = pin[i + 1 + (j + 2) * pw];
                        let mut k = pin[i + 1 + (j + 1) * pw];
                        if ww == e && n == s {
                            self.init_chunk(i as i64 + x as i64, j as i64 + z as i64);
                            k = if self.next_int(2) == 0 { ww } else { n };
                        } else {
                            if ww == e {
                                k = ww;
                            }
                            if n == s {
                                k = n;
                            }
                        }
                        out[i + j * wu] = k;
                    }
                }
                out
            }
            Kind::RareBiome => {
                let pw = (w + 2) as usize;
                let pin = self.p(x - 1, z - 1, w + 2, h + 2);
                let mut out = vec![0; (w * h) as usize];
                for j in 0..h as usize {
                    for i in 0..w as usize {
                        self.init_chunk(i as i64 + x as i64, j as i64 + z as i64);
                        let k = pin[i + 1 + (j + 1) * pw];
                        out[i + j * wu] = if self.next_int(57) == 0 && k == b::PLAINS { b::PLAINS + 128 } else { k };
                    }
                }
                out
            }
            Kind::Shore => {
                let pw = (w + 2) as usize;
                let pin = self.p(x - 1, z - 1, w + 2, h + 2);
                let mut out = vec![0; (w * h) as usize];
                for j in 0..h as usize {
                    for i in 0..w as usize {
                        self.init_chunk(i as i64 + x as i64, j as i64 + z as i64);
                        let k = pin[i + 1 + (j + 1) * pw];
                        let n = pin[i + 1 + j * pw];
                        let e = pin[i + 2 + (j + 1) * pw];
                        let ww = pin[i + (j + 1) * pw];
                        let s = pin[i + 1 + (j + 2) * pw];
                        let nb = [n, e, ww, s];
                        let biome = b::get(k);
                        let o = if k == b::MUSHROOM_ISLAND {
                            if nb.iter().all(|&v| v != b::OCEAN) { k } else { b::MUSHROOM_ISLAND_SHORE }
                        } else if biome.map(|bb| bb.class == b::Class::Jungle).unwrap_or(false) {
                            if !nb.iter().all(|&v| shore_jungle_ok(v)) {
                                b::JUNGLE_EDGE
                            } else if nb.iter().all(|&v| !is_oceanic(v)) {
                                k
                            } else {
                                b::BEACH
                            }
                        } else if k == b::EXTREME_HILLS || k == b::EXTREME_HILLS_PLUS || k == b::EXTREME_HILLS_EDGE {
                            shore_replace(k, nb, b::STONE_BEACH)
                        } else if biome.map(|bb| bb.snowy).unwrap_or(false) {
                            shore_replace(k, nb, b::COLD_BEACH)
                        } else if k == b::MESA || k == b::MESA_PLATEAU_F {
                            if nb.iter().any(|&v| is_oceanic(v)) {
                                k
                            } else if nb.iter().all(|&v| b::get(v).map(|bb| bb.class == b::Class::Mesa).unwrap_or(false)) {
                                k
                            } else {
                                b::DESERT
                            }
                        } else if k != b::OCEAN && k != b::DEEP_OCEAN && k != b::RIVER && k != b::SWAMPLAND {
                            if nb.iter().all(|&v| !is_oceanic(v)) { k } else { b::BEACH }
                        } else {
                            k
                        };
                        out[i + j * wu] = o;
                    }
                }
                out
            }
            Kind::RiverMix => {
                let bio = self.parent.as_mut().unwrap().get_ints(x, z, w, h);
                let riv = self.parent2.as_mut().unwrap().get_ints(x, z, w, h);
                let mut out = vec![0; (w * h) as usize];
                for i in 0..(w * h) as usize {
                    out[i] = if bio[i] == b::OCEAN || bio[i] == b::DEEP_OCEAN {
                        bio[i]
                    } else if riv[i] == b::RIVER {
                        if bio[i] == b::ICE_PLAINS {
                            b::FROZEN_RIVER
                        } else if bio[i] != b::MUSHROOM_ISLAND && bio[i] != b::MUSHROOM_ISLAND_SHORE {
                            riv[i] & 255
                        } else {
                            b::MUSHROOM_ISLAND_SHORE
                        }
                    } else {
                        bio[i]
                    };
                }
                out
            }
            Kind::Voronoi => {
                let x = x - 2;
                let z = z - 2;
                let px = x >> 2;
                let pz = z >> 2;
                let pw = (w >> 2) + 2;
                let ph = (h >> 2) + 2;
                let pin = self.p(px, pz, pw, ph);
                let i1 = (pw - 1) << 2;
                let j1 = (ph - 1) << 2;
                let mut tmp = vec![0; (i1 * j1) as usize];
                for k1 in 0..ph - 1 {
                    let mut l1 = 0;
                    let mut i2 = pin[(l1 + k1 * pw) as usize];
                    let mut j2 = pin[(l1 + (k1 + 1) * pw) as usize];
                    while l1 < pw - 1 {
                        self.init_chunk(((l1 + px) << 2) as i64, ((k1 + pz) << 2) as i64);
                        let d1 = (self.next_int(1024) as f64 / 1024.0 - 0.5) * 3.6;
                        let d2 = (self.next_int(1024) as f64 / 1024.0 - 0.5) * 3.6;
                        self.init_chunk(((l1 + px + 1) << 2) as i64, ((k1 + pz) << 2) as i64);
                        let d3 = (self.next_int(1024) as f64 / 1024.0 - 0.5) * 3.6 + 4.0;
                        let d4 = (self.next_int(1024) as f64 / 1024.0 - 0.5) * 3.6;
                        self.init_chunk(((l1 + px) << 2) as i64, ((k1 + pz + 1) << 2) as i64);
                        let d5 = (self.next_int(1024) as f64 / 1024.0 - 0.5) * 3.6;
                        let d6 = (self.next_int(1024) as f64 / 1024.0 - 0.5) * 3.6 + 4.0;
                        self.init_chunk(((l1 + px + 1) << 2) as i64, ((k1 + pz + 1) << 2) as i64);
                        let d7 = (self.next_int(1024) as f64 / 1024.0 - 0.5) * 3.6 + 4.0;
                        let d8 = (self.next_int(1024) as f64 / 1024.0 - 0.5) * 3.6 + 4.0;
                        let k2 = pin[(l1 + 1 + k1 * pw) as usize] & 255;
                        let l2 = pin[(l1 + 1 + (k1 + 1) * pw) as usize] & 255;
                        for i3 in 0..4 {
                            let mut j3 = (((k1 << 2) + i3) * i1 + (l1 << 2)) as usize;
                            for k3 in 0..4 {
                                let (fi, fk) = (i3 as f64, k3 as f64);
                                let d9 = (fi - d2) * (fi - d2) + (fk - d1) * (fk - d1);
                                let d10 = (fi - d4) * (fi - d4) + (fk - d3) * (fk - d3);
                                let d11 = (fi - d6) * (fi - d6) + (fk - d5) * (fk - d5);
                                let d12 = (fi - d8) * (fi - d8) + (fk - d7) * (fk - d7);
                                tmp[j3] = if d9 < d10 && d9 < d11 && d9 < d12 {
                                    i2
                                } else if d10 < d9 && d10 < d11 && d10 < d12 {
                                    k2
                                } else if d11 < d9 && d11 < d10 && d11 < d12 {
                                    j2
                                } else {
                                    l2
                                };
                                j3 += 1;
                            }
                        }
                        i2 = k2;
                        j2 = l2;
                        l1 += 1;
                    }
                }
                let mut out = vec![0; (w * h) as usize];
                for r in 0..h {
                    let src = ((r + (z & 3)) * i1 + (x & 3)) as usize;
                    out[(r * w) as usize..(r * w) as usize + wu].copy_from_slice(&tmp[src..src + wu]);
                }
                out
            }
        }
    }
}

fn shore_jungle_ok(v: i32) -> bool {
    if b::get(v).map(|bb| bb.class == b::Class::Jungle).unwrap_or(false) {
        return true;
    }
    v == b::JUNGLE_EDGE || v == b::JUNGLE || v == b::JUNGLE_HILLS || v == b::FOREST || v == b::TAIGA || is_oceanic(v)
}

fn shore_replace(k: i32, nb: [i32; 4], rep: i32) -> i32 {
    if is_oceanic(k) {
        k
    } else if nb.iter().all(|&v| !is_oceanic(v)) {
        k
    } else {
        rep
    }
}

pub fn is_oceanic(v: i32) -> bool {
    v == b::OCEAN || v == b::DEEP_OCEAN || v == b::FROZEN_OCEAN
}

/// GenLayer.biomesEqualOrMesaPlateau
pub fn equal_or_mesa_plateau(a: i32, bb: i32) -> bool {
    if a == bb {
        return true;
    }
    if a != b::MESA_PLATEAU_F && a != b::MESA_PLATEAU {
        match (b::get(a), b::get(bb)) {
            (Some(x), Some(y)) => x.is_equal_to(y),
            _ => false,
        }
    } else {
        bb == b::MESA_PLATEAU_F || bb == b::MESA_PLATEAU
    }
}

fn can_be_neighbors(a: i32, bb: i32) -> bool {
    if equal_or_mesa_plateau(a, bb) {
        return true;
    }
    match (b::get(a), b::get(bb)) {
        (Some(x), Some(y)) => {
            let (t1, t2) = (x.temp_category(), y.temp_category());
            t1 == t2 || t1 == b::TempCat::Medium || t2 == b::TempCat::Medium
        }
        _ => false,
    }
}

fn edge_if_necessary(k: i32, nb: [i32; 4], rep: i32, with: i32, o: &mut i32) -> bool {
    if !equal_or_mesa_plateau(k, rep) {
        return false;
    }
    *o = if nb.iter().all(|&v| can_be_neighbors(v, rep)) { k } else { with };
    true
}

fn replace_edge(k: i32, nb: [i32; 4], rep: i32, with: i32, o: &mut i32) -> bool {
    if k != rep {
        return false;
    }
    *o = if nb.iter().all(|&v| equal_or_mesa_plateau(v, rep)) { k } else { with };
    true
}

/// GenLayer.initializeAllBiomeGenerators — [rivermix(생성용 1/4), voronoi(1:1)]
pub fn build(seed: i64, kind: &crate::WorldType, biome_size: i32, river_size: i32, fixed_biome: i32) -> (Layer, Layer) {
    let mut v = Layer::new(1, Kind::Island, None);
    v = Layer::new(2000, Kind::FuzzyZoom, Some(v));
    v = Layer::new(1, Kind::AddIsland, Some(v));
    v = Layer::new(2001, Kind::Zoom, Some(v));
    v = Layer::new(2, Kind::AddIsland, Some(v));
    v = Layer::new(50, Kind::AddIsland, Some(v));
    v = Layer::new(70, Kind::AddIsland, Some(v));
    v = Layer::new(2, Kind::RemoveTooMuchOcean, Some(v));
    v = Layer::new(2, Kind::AddSnow, Some(v));
    v = Layer::new(3, Kind::AddIsland, Some(v));
    v = Layer::new(2, Kind::Edge(EdgeMode::CoolWarm), Some(v));
    v = Layer::new(2, Kind::Edge(EdgeMode::HeatIce), Some(v));
    v = Layer::new(3, Kind::Edge(EdgeMode::Special), Some(v));
    v = Layer::new(2002, Kind::Zoom, Some(v));
    v = Layer::new(2003, Kind::Zoom, Some(v));
    v = Layer::new(4, Kind::AddIsland, Some(v));
    v = Layer::new(5, Kind::AddMushroomIsland, Some(v));
    v = Layer::new(4, Kind::DeepOcean, Some(v));
    // magnify(1000, v, 0) = v. 같은 객체를 세 가지가 공유 — 여기선 상태 없는 복제로 대신 (시드는 각각 넣는다).
    let base = || {
        // 같은 체인을 다시 만든다 (결정적)
        let mut v = Layer::new(1, Kind::Island, None);
        v = Layer::new(2000, Kind::FuzzyZoom, Some(v));
        v = Layer::new(1, Kind::AddIsland, Some(v));
        v = Layer::new(2001, Kind::Zoom, Some(v));
        v = Layer::new(2, Kind::AddIsland, Some(v));
        v = Layer::new(50, Kind::AddIsland, Some(v));
        v = Layer::new(70, Kind::AddIsland, Some(v));
        v = Layer::new(2, Kind::RemoveTooMuchOcean, Some(v));
        v = Layer::new(2, Kind::AddSnow, Some(v));
        v = Layer::new(3, Kind::AddIsland, Some(v));
        v = Layer::new(2, Kind::Edge(EdgeMode::CoolWarm), Some(v));
        v = Layer::new(2, Kind::Edge(EdgeMode::HeatIce), Some(v));
        v = Layer::new(3, Kind::Edge(EdgeMode::Special), Some(v));
        v = Layer::new(2002, Kind::Zoom, Some(v));
        v = Layer::new(2003, Kind::Zoom, Some(v));
        v = Layer::new(4, Kind::AddIsland, Some(v));
        v = Layer::new(5, Kind::AddMushroomIsland, Some(v));
        Layer::new(4, Kind::DeepOcean, Some(v))
    };
    let default11 = matches!(kind, crate::WorldType::Default11);
    let biome_size = if matches!(kind, crate::WorldType::LargeBiomes) { 6 } else { biome_size };

    // 바이옴 가지
    let biome = Layer::new(200, Kind::Biome { default11, fixed: fixed_biome }, Some(v));
    let biome = Layer::magnify(1000, biome, 2);
    let biome_edge = Layer::new(1000, Kind::BiomeEdge, Some(biome));
    // 언덕용 강 (zoom 2개는 world seed 0)
    let river_init_h = Layer::new(100, Kind::RiverInit, Some(base()));
    let hills_river = Layer::magnify(1000, river_init_h, 2);
    let mut hills = Layer::with2(1000, Kind::Hills, biome_edge, hills_river);
    // 강 가지
    let river_init = Layer::new(100, Kind::RiverInit, Some(base()));
    let mut r = Layer::magnify(1000, river_init, 2);
    r = Layer::magnify(1000, r, river_size);
    let r = Layer::new(1, Kind::River, Some(r));
    let river_smooth = Layer::new(1000, Kind::Smooth, Some(r));

    hills = Layer::new(1001, Kind::RareBiome, Some(hills));
    for k in 0..biome_size {
        hills = Layer::new(1000 + k as i64, Kind::Zoom, Some(hills));
        if k == 0 {
            hills = Layer::new(3, Kind::AddIsland, Some(hills));
        }
        if k == 1 || biome_size == 1 {
            hills = Layer::new(1000, Kind::Shore, Some(hills));
        }
    }
    let smooth1 = Layer::new(1000, Kind::Smooth, Some(hills));
    let mut mix_l = Layer::with2(100, Kind::RiverMix, smooth1, river_smooth);
    mix_l.init_world_seed(seed);
    // voronoi 는 rivermix 를 부모로 갖는다 — 같은 체인을 하나 더 만든다
    let mut mix2 = {
        let biome = Layer::new(200, Kind::Biome { default11, fixed: fixed_biome }, Some(base()));
        let biome = Layer::magnify(1000, biome, 2);
        let biome_edge = Layer::new(1000, Kind::BiomeEdge, Some(biome));
        let river_init_h = Layer::new(100, Kind::RiverInit, Some(base()));
        let hills_river = Layer::magnify(1000, river_init_h, 2);
        let mut hills = Layer::with2(1000, Kind::Hills, biome_edge, hills_river);
        let river_init = Layer::new(100, Kind::RiverInit, Some(base()));
        let mut r = Layer::magnify(1000, river_init, 2);
        r = Layer::magnify(1000, r, river_size);
        let r = Layer::new(1, Kind::River, Some(r));
        let river_smooth = Layer::new(1000, Kind::Smooth, Some(r));
        hills = Layer::new(1001, Kind::RareBiome, Some(hills));
        for k in 0..biome_size {
            hills = Layer::new(1000 + k as i64, Kind::Zoom, Some(hills));
            if k == 0 {
                hills = Layer::new(3, Kind::AddIsland, Some(hills));
            }
            if k == 1 || biome_size == 1 {
                hills = Layer::new(1000, Kind::Shore, Some(hills));
            }
        }
        let smooth1 = Layer::new(1000, Kind::Smooth, Some(hills));
        Layer::with2(100, Kind::RiverMix, smooth1, river_smooth)
    };
    mix2.init_world_seed(seed);
    let mut vor = Layer::new(10, Kind::Voronoi, None);
    vor.parent = Some(Box::new(mix2));
    vor.init_world_seed(seed);
    (mix_l, vor)
}
