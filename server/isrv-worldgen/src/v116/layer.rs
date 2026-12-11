//! 1.16.5 바이옴 레이어 — 정품 newbiome: cvx Layers.getDefaultLayer · cvl LazyAreaContext · cvh LazyArea · 각 레이어 (아래 Op 주석),
//! btj OverworldBiomeSource (getNoiseBiome(x,y,z) = 레이어(x,z), 1/4 해상도).
//! 결과는 위치만의 순수 함수라 정품 캐시(Long2Int, 위치별)는 결과에 영향이 없다 — 여기선 칸 수 제한 HashMap.

use super::noise::{Improved, WRand};
use std::collections::HashMap;

#[inline]
fn lcg(a: i64, b: i64) -> i64 {
    // afk LinearCongruentialGenerator.next
    a.wrapping_mul(a.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)).wrapping_add(b)
}

/// cvl.b(seed, salt) mixSeed
fn mix_seed(seed: i64, salt: i64) -> i64 {
    let mut s = lcg(salt, salt);
    s = lcg(s, salt);
    s = lcg(s, salt);
    let mut l = lcg(seed, s);
    l = lcg(l, s);
    lcg(l, s)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Island,             // cvu IslandLayer (AreaTransformer0)
    Zoom,               // cwj.a ZoomLayer.NORMAL
    FuzzyZoom,          // cwj.b ZoomLayer.FUZZY
    AddIsland,          // cvp (Bishop)
    RemoveTooMuchOcean, // cwd (Castle)
    Ocean,              // cvy OceanLayer (AreaTransformer0, 컨텍스트 ImprovedNoise)
    AddSnow,            // cvr (C1)
    EdgeCoolWarm,       // cvo.a (Castle)
    EdgeHeatIce,        // cvo.b (Castle)
    EdgeSpecial,        // cvo.c (C0)
    AddDeepOcean,       // cvn (Castle)
    AddMushroomIsland,  // cvq (Bishop)
    RiverInit,          // cwe (C0)
    BiomeInit,          // cvt (C0)
    RareBiomeLarge,     // cwa (C1)
    BiomeEdge,          // cvs (Castle)
    RegionHills,        // cwc (Merger, 오프셋 1)
    River,              // cwf (Castle)
    Smooth,             // cwi (Castle)
    RareBiomeSpot,      // cwb (C1)
    Shore,              // cwh (Castle)
    RiverMixer,         // cwg (Merger, 오프셋 0)
    OceanMixer,         // cvz (Merger, 오프셋 0)
}

struct Node {
    op: Op,
    seed: i64,
    rval: i64,
    p1: usize,
    p2: usize,
    noise: Option<Box<Improved>>,
    legacy: bool,
    cache: HashMap<(i32, i32), i32>,
}

pub struct Layers {
    nodes: Vec<Node>,
    top: usize,
}

const NONE: usize = usize::MAX;

// cvx.CATEGORIES (Int2IntOpenHashMap, 없는 키 = 0)
fn category(b: i32) -> i32 {
    match b {
        16 | 26 => 9,                                         // j BEACH
        2 | 17 | 130 => 12,                                   // m DESERT
        131 | 162 | 20 | 3 | 34 => 2,                         // c EXTREME_HILLS
        27 | 28 | 29 | 157 | 132 | 4 | 155 | 156 | 18 => 10,  // k FOREST
        140 | 13 | 12 => 8,                                   // i ICY
        168 | 169 | 21 | 23 | 22 | 149 | 151 => 3,            // d JUNGLE
        37 | 165 | 167 | 166 => 4,                            // e MESA
        39 | 38 => 5,                                         // f PLATEAU
        14 | 15 => 15,                                        // p MUSHROOM
        25 => 0,                                              // a NONE
        46 | 49 | 50 | 48 | 24 | 47 | 10 | 45 | 0 | 44 => 11, // l OCEAN
        1 | 129 => 6,                                         // g PLAINS
        11 | 7 => 13,                                         // n RIVER
        35 | 36 | 163 | 164 => 7,                             // h SAVANNA
        6 | 134 => 14,                                        // o SWAMP
        160 | 161 | 32 | 33 | 30 | 31 | 158 | 5 | 19 | 133 => 1, // b TAIGA
        _ => 0,
    }
}
/// cvx.a(int,int) isSame
pub fn is_same(a: i32, b: i32) -> bool {
    a == b || category(a) == category(b)
}
/// cvx.a(int) isOcean
pub fn is_ocean(b: i32) -> bool {
    matches!(b, 44 | 45 | 0 | 46 | 10 | 47 | 48 | 24 | 49 | 50)
}
/// cvx.b(int) isShallowOcean
pub fn is_shallow_ocean(b: i32) -> bool {
    matches!(b, 44 | 45 | 0 | 46 | 10)
}

impl Layers {
    /// cvx.a(long seed, boolean legacy, int biomeSize, int riverSize)
    pub fn new(seed: i64, legacy: bool, biome_size: i32, river_size: i32) -> Layers {
        let mut l = Layers { nodes: Vec::new(), top: 0 };
        let mut n = |op: Op, salt: i64, p1: usize, p2: usize| -> usize {
            let noise = if op == Op::Ocean { Some(Box::new(Improved::new(&mut WRand::new(seed)))) } else { None };
            l.nodes.push(Node { op, seed: mix_seed(seed, salt), rval: 0, p1, p2, noise, legacy, cache: HashMap::new() });
            l.nodes.len() - 1
        };
        let zoom = |n: &mut dyn FnMut(Op, i64, usize, usize) -> usize, base: i64, mut a: usize, count: i32| {
            for i in 0..count {
                a = n(Op::Zoom, base + i as i64, a, NONE);
            }
            a
        };
        let mut a = n(Op::Island, 1, NONE, NONE);
        a = n(Op::FuzzyZoom, 2000, a, NONE);
        a = n(Op::AddIsland, 1, a, NONE);
        a = n(Op::Zoom, 2001, a, NONE);
        a = n(Op::AddIsland, 2, a, NONE);
        a = n(Op::AddIsland, 50, a, NONE);
        a = n(Op::AddIsland, 70, a, NONE);
        a = n(Op::RemoveTooMuchOcean, 2, a, NONE);
        let mut ocean = n(Op::Ocean, 2, NONE, NONE);
        ocean = zoom(&mut n, 2001, ocean, 6);
        a = n(Op::AddSnow, 2, a, NONE);
        a = n(Op::AddIsland, 3, a, NONE);
        a = n(Op::EdgeCoolWarm, 2, a, NONE);
        a = n(Op::EdgeHeatIce, 2, a, NONE);
        a = n(Op::EdgeSpecial, 3, a, NONE);
        a = n(Op::Zoom, 2002, a, NONE);
        a = n(Op::Zoom, 2003, a, NONE);
        a = n(Op::AddIsland, 4, a, NONE);
        a = n(Op::AddMushroomIsland, 5, a, NONE);
        a = n(Op::AddDeepOcean, 4, a, NONE);
        a = zoom(&mut n, 1000, a, 0);
        let mut river = zoom(&mut n, 1000, a, 0);
        river = n(Op::RiverInit, 100, river, NONE);
        let mut biomes = n(Op::BiomeInit, 200, a, NONE);
        biomes = n(Op::RareBiomeLarge, 1001, biomes, NONE);
        biomes = zoom(&mut n, 1000, biomes, 2);
        biomes = n(Op::BiomeEdge, 1000, biomes, NONE);
        let hills_river = zoom(&mut n, 1000, river, 2);
        biomes = n(Op::RegionHills, 1000, biomes, hills_river);
        river = zoom(&mut n, 1000, river, 2);
        river = zoom(&mut n, 1000, river, river_size);
        river = n(Op::River, 1, river, NONE);
        river = n(Op::Smooth, 1000, river, NONE);
        biomes = n(Op::RareBiomeSpot, 1001, biomes, NONE);
        for i in 0..biome_size {
            biomes = n(Op::Zoom, 1000 + i as i64, biomes, NONE);
            if i == 0 {
                biomes = n(Op::AddIsland, 3, biomes, NONE);
            }
            if i == 1 || biome_size == 1 {
                biomes = n(Op::Shore, 1000, biomes, NONE);
            }
        }
        biomes = n(Op::Smooth, 1000, biomes, NONE);
        biomes = n(Op::RiverMixer, 100, biomes, river);
        let top = n(Op::OceanMixer, 100, biomes, ocean);
        l.top = top;
        l
    }

    /// btj.getNoiseBiome — 1/4 칸 좌표의 바이옴 번호
    pub fn noise_biome(&mut self, qx: i32, qz: i32) -> i32 {
        let t = self.top;
        self.get(t, qx, qz)
    }

    fn get(&mut self, i: usize, x: i32, z: i32) -> i32 {
        if let Some(&v) = self.nodes[i].cache.get(&(x, z)) {
            return v;
        }
        // cwl/cwm/cwn 감싸개: 먼저 initRandom(x, z)
        self.init(i, x as i64, z as i64);
        let v = self.apply(i, x, z);
        let c = &mut self.nodes[i].cache;
        if c.len() > 1 << 16 {
            c.clear();
        }
        c.insert((x, z), v);
        v
    }

    #[inline]
    fn init(&mut self, i: usize, x: i64, z: i64) {
        let n = &mut self.nodes[i];
        let mut v = n.seed;
        v = lcg(v, x);
        v = lcg(v, z);
        v = lcg(v, x);
        v = lcg(v, z);
        n.rval = v;
    }
    /// cvl.a(int) nextRandom
    #[inline]
    fn rnd(&mut self, i: usize, bound: i32) -> i32 {
        let n = &mut self.nodes[i];
        let r = (n.rval >> 24).rem_euclid(bound as i64) as i32;
        n.rval = lcg(n.rval, n.seed);
        r
    }
    fn rnd2(&mut self, i: usize, a: i32, b: i32) -> i32 {
        if self.rnd(i, 2) == 0 { a } else { b }
    }
    fn rnd4(&mut self, i: usize, a: i32, b: i32, c: i32, d: i32) -> i32 {
        match self.rnd(i, 4) {
            0 => a,
            1 => b,
            2 => c,
            _ => d,
        }
    }

    fn apply(&mut self, i: usize, x: i32, z: i32) -> i32 {
        let op = self.nodes[i].op;
        let p = self.nodes[i].p1;
        match op {
            Op::Island => {
                if x == 0 && z == 0 {
                    1
                } else if self.rnd(i, 10) == 0 {
                    1
                } else {
                    0
                }
            }
            Op::Ocean => {
                let v = self.nodes[i].noise.as_ref().unwrap().noise(x as f64 / 8.0, z as f64 / 8.0, 0.0, 0.0, 0.0);
                if v > 0.4 {
                    44
                } else if v > 0.2 {
                    45
                } else if v < -0.4 {
                    10
                } else if v < -0.2 {
                    46
                } else {
                    0
                }
            }
            Op::Zoom | Op::FuzzyZoom => {
                let a = self.get(p, x >> 1, z >> 1);
                self.init(i, (x >> 1 << 1) as i64, (z >> 1 << 1) as i64);
                let (ox, oz) = (x & 1, z & 1);
                if ox == 0 && oz == 0 {
                    return a;
                }
                let b = self.get(p, x >> 1, (z + 1) >> 1);
                let m = self.rnd2(i, a, b);
                if ox == 0 && oz == 1 {
                    return m;
                }
                let c = self.get(p, (x + 1) >> 1, z >> 1);
                let o = self.rnd2(i, a, c);
                if ox == 1 && oz == 0 {
                    return o;
                }
                let d = self.get(p, (x + 1) >> 1, (z + 1) >> 1);
                if op == Op::FuzzyZoom {
                    self.rnd4(i, a, c, b, d)
                } else {
                    self.mode_or_random(i, a, c, b, d)
                }
            }
            Op::AddIsland | Op::AddMushroomIsland => {
                // cwo Bishop: (x-1,z+1) (x+1,z+1) (x+1,z-1) (x-1,z-1) 가운데
                let n1 = self.get(p, x - 1, z + 1);
                let n2 = self.get(p, x + 1, z + 1);
                let n3 = self.get(p, x + 1, z - 1);
                let n4 = self.get(p, x - 1, z - 1);
                let c = self.get(p, x, z);
                if op == Op::AddMushroomIsland {
                    return if is_shallow_ocean(c) && is_shallow_ocean(n4) && is_shallow_ocean(n1) && is_shallow_ocean(n3) && is_shallow_ocean(n2) && self.rnd(i, 100) == 0 { 14 } else { c };
                }
                self.add_island(i, n1, n2, n3, n4, c)
            }
            Op::AddSnow | Op::RareBiomeLarge | Op::RareBiomeSpot | Op::EdgeSpecial | Op::RiverInit | Op::BiomeInit => {
                let v = self.get(p, x, z);
                match op {
                    Op::AddSnow => {
                        if is_shallow_ocean(v) {
                            v
                        } else {
                            match self.rnd(i, 6) {
                                0 => 4,
                                1 => 3,
                                _ => 1,
                            }
                        }
                    }
                    Op::RareBiomeLarge => {
                        if self.rnd(i, 10) == 0 && v == 21 {
                            168
                        } else {
                            v
                        }
                    }
                    Op::RareBiomeSpot => {
                        if self.rnd(i, 57) == 0 && v == 1 {
                            129
                        } else {
                            v
                        }
                    }
                    Op::EdgeSpecial => {
                        let mut v = v;
                        if !is_shallow_ocean(v) && self.rnd(i, 13) == 0 {
                            v |= ((1 + self.rnd(i, 15)) << 8) & 3840;
                        }
                        v
                    }
                    Op::RiverInit => {
                        if is_shallow_ocean(v) {
                            v
                        } else {
                            self.rnd(i, 299999) + 2
                        }
                    }
                    _ => self.biome_init(i, v),
                }
            }
            Op::RemoveTooMuchOcean | Op::EdgeCoolWarm | Op::EdgeHeatIce | Op::AddDeepOcean | Op::BiomeEdge | Op::River | Op::Smooth | Op::Shore => {
                // cwr Castle: 북(x,z-1) 동(x+1,z) 남(x,z+1) 서(x-1,z) 가운데
                let n = self.get(p, x, z - 1);
                let e = self.get(p, x + 1, z);
                let s = self.get(p, x, z + 1);
                let w = self.get(p, x - 1, z);
                let c = self.get(p, x, z);
                self.castle(i, op, n, e, s, w, c)
            }
            Op::RegionHills => {
                let p2 = self.nodes[i].p2;
                let v6 = self.get(p, x, z);
                let v7 = self.get(p2, x, z);
                self.hills(i, x, z, v6, v7)
            }
            Op::RiverMixer => {
                let p2 = self.nodes[i].p2;
                let v6 = self.get(p, x, z);
                let v7 = self.get(p2, x, z);
                if is_ocean(v6) {
                    v6
                } else if v7 == 7 {
                    if v6 == 12 {
                        11
                    } else if v6 != 14 && v6 != 15 {
                        v7 & 255
                    } else {
                        15
                    }
                } else {
                    v6
                }
            }
            Op::OceanMixer => {
                let p2 = self.nodes[i].p2;
                let v6 = self.get(p, x, z);
                let v7 = self.get(p2, x, z);
                if !is_ocean(v6) {
                    return v6;
                }
                let mut dx = -8;
                while dx <= 8 {
                    let mut dz = -8;
                    while dz <= 8 {
                        let v = self.get(p, x + dx, z + dz);
                        if !is_ocean(v) {
                            if v7 == 44 {
                                return 45;
                            }
                            if v7 == 10 {
                                return 46;
                            }
                        }
                        dz += 4;
                    }
                    dx += 4;
                }
                if v6 == 24 {
                    match v7 {
                        45 => return 48,
                        0 => return 24,
                        46 => return 49,
                        10 => return 50,
                        _ => {}
                    }
                }
                v7
            }
        }
    }

    fn mode_or_random(&mut self, i: usize, a: i32, b: i32, c: i32, d: i32) -> i32 {
        // cwj.a(ctx, v5, v10, v8, v12)
        let (v2, v3, v4, v5) = (a, b, c, d);
        if v3 == v4 && v4 == v5 {
            v3
        } else if v2 == v3 && v2 == v4 {
            v2
        } else if v2 == v3 && v2 == v5 {
            v2
        } else if v2 == v4 && v2 == v5 {
            v2
        } else if v2 == v3 && v4 != v5 {
            v2
        } else if v2 == v4 && v3 != v5 {
            v2
        } else if v2 == v5 && v3 != v4 {
            v2
        } else if v3 == v4 && v2 != v5 {
            v3
        } else if v3 == v5 && v2 != v4 {
            v3
        } else if v4 == v5 && v2 != v3 {
            v4
        } else {
            self.rnd4(i, v2, v3, v4, v5)
        }
    }

    /// cvp AddIslandLayer.apply(ctx, v2=(x-1,z+1), v3=(x+1,z+1), v4=(x+1,z-1), v5=(x-1,z-1), v6=가운데)
    fn add_island(&mut self, i: usize, v2: i32, v3: i32, v4: i32, v5: i32, v6: i32) -> i32 {
        let so = is_shallow_ocean;
        if !so(v6) || so(v5) && so(v4) && so(v2) && so(v3) {
            if !so(v6) && (so(v5) || so(v2) || so(v4) || so(v3)) && self.rnd(i, 5) == 0 {
                if so(v5) {
                    return if v6 == 4 { 4 } else { v5 };
                }
                if so(v2) {
                    return if v6 == 4 { 4 } else { v2 };
                }
                if so(v4) {
                    return if v6 == 4 { 4 } else { v4 };
                }
                if so(v3) {
                    return if v6 == 4 { 4 } else { v3 };
                }
            }
            v6
        } else {
            let mut k = 1;
            let mut out = 1;
            if !so(v5) {
                let r = self.rnd(i, k);
                k += 1;
                if r == 0 {
                    out = v5;
                }
            }
            if !so(v4) {
                let r = self.rnd(i, k);
                k += 1;
                if r == 0 {
                    out = v4;
                }
            }
            if !so(v2) {
                let r = self.rnd(i, k);
                k += 1;
                if r == 0 {
                    out = v2;
                }
            }
            if !so(v3) {
                let r = self.rnd(i, k);
                if r == 0 {
                    out = v3;
                }
            }
            if self.rnd(i, 3) == 0 {
                out
            } else if out == 4 {
                4
            } else {
                v6
            }
        }
    }

    /// cvt BiomeInitLayer
    fn biome_init(&mut self, i: usize, v: i32) -> i32 {
        const LEGACY: [i32; 6] = [2, 4, 3, 6, 1, 5];
        const WARM: [i32; 6] = [2, 2, 2, 35, 35, 1];
        const MEDIUM: [i32; 6] = [4, 29, 3, 1, 27, 6];
        const COLD: [i32; 4] = [4, 3, 5, 1];
        const ICE: [i32; 4] = [12, 12, 12, 30];
        let special = (v & 3840) >> 8;
        let v = v & !3840;
        if is_ocean(v) || v == 14 {
            return v;
        }
        match v {
            1 => {
                if special > 0 {
                    return if self.rnd(i, 3) == 0 { 39 } else { 38 };
                }
                let t: &[i32] = if self.nodes[i].legacy { &LEGACY } else { &WARM };
                t[self.rnd(i, t.len() as i32) as usize]
            }
            2 => {
                if special > 0 {
                    return 21;
                }
                MEDIUM[self.rnd(i, 6) as usize]
            }
            3 => {
                if special > 0 {
                    return 32;
                }
                COLD[self.rnd(i, 4) as usize]
            }
            4 => ICE[self.rnd(i, 4) as usize],
            _ => 14,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn castle(&mut self, i: usize, op: Op, v2: i32, v3: i32, v4: i32, v5: i32, v6: i32) -> i32 {
        // v2 북 · v3 동 · v4 남 · v5 서 · v6 가운데
        match op {
            Op::RemoveTooMuchOcean => {
                let so = is_shallow_ocean;
                if so(v6) && so(v2) && so(v3) && so(v5) && so(v4) && self.rnd(i, 2) == 0 { 1 } else { v6 }
            }
            Op::EdgeCoolWarm => {
                if v6 == 1 && (v2 == 3 || v3 == 3 || v5 == 3 || v4 == 3 || v2 == 4 || v3 == 4 || v5 == 4 || v4 == 4) { 2 } else { v6 }
            }
            Op::EdgeHeatIce => {
                if v6 == 4 && (v2 == 1 || v3 == 1 || v5 == 1 || v4 == 1 || v2 == 2 || v3 == 2 || v5 == 2 || v4 == 2) { 3 } else { v6 }
            }
            Op::AddDeepOcean => {
                if is_shallow_ocean(v6) {
                    let mut n = 0;
                    for v in [v2, v3, v5, v4] {
                        if is_shallow_ocean(v) {
                            n += 1;
                        }
                    }
                    if n > 3 {
                        return match v6 {
                            44 => 47,
                            45 => 48,
                            0 => 24,
                            46 => 49,
                            10 => 50,
                            _ => 24,
                        };
                    }
                }
                v6
            }
            Op::BiomeEdge => {
                // cvs
                if is_same(v6, 3) {
                    return v6;
                }
                let strict = |want: i32, edge: i32| -> Option<i32> {
                    if v6 != want {
                        return None;
                    }
                    if is_same(v2, want) && is_same(v3, want) && is_same(v5, want) && is_same(v4, want) { Some(v6) } else { Some(edge) }
                };
                if let Some(r) = strict(38, 37).or_else(|| strict(39, 37)).or_else(|| strict(32, 5)) {
                    return r;
                }
                if v6 == 2 && (v2 == 12 || v3 == 12 || v5 == 12 || v4 == 12) {
                    return 34;
                }
                if v6 == 6 {
                    if [v2, v3, v5, v4].iter().any(|&v| v == 2 || v == 30 || v == 12) {
                        return 1;
                    }
                    if [v2, v4, v3, v5].iter().any(|&v| v == 21 || v == 168) {
                        return 23;
                    }
                }
                v6
            }
            Op::River => {
                let c = |v: i32| if v >= 2 { 2 + (v & 1) } else { v };
                let k = c(v6);
                if k == c(v5) && k == c(v2) && k == c(v3) && k == c(v4) { -1 } else { 7 }
            }
            Op::Smooth => {
                let a = v3 == v5;
                let b = v2 == v4;
                if a == b {
                    if a {
                        if self.rnd(i, 2) == 0 { v5 } else { v2 }
                    } else {
                        v6
                    }
                } else if a {
                    v5
                } else {
                    v2
                }
            }
            Op::Shore => self.shore(v2, v3, v4, v5, v6),
            _ => unreachable!(),
        }
    }

    fn shore(&self, v2: i32, v3: i32, v4: i32, v5: i32, v6: i32) -> i32 {
        let o = is_ocean;
        let jungle = |v: i32| matches!(v, 168 | 169 | 21 | 22 | 23 | 149 | 151);
        let jungle_ok = |v: i32| jungle(v) || v == 4 || v == 5 || o(v);
        let snowy = |v: i32| matches!(v, 26 | 11 | 12 | 13 | 140 | 30 | 31 | 158 | 10);
        let mesa = |v: i32| matches!(v, 37 | 38 | 39 | 165 | 166 | 167);
        let any_o = o(v2) || o(v3) || o(v4) || o(v5);
        if v6 == 14 {
            if is_shallow_ocean(v2) || is_shallow_ocean(v3) || is_shallow_ocean(v4) || is_shallow_ocean(v5) {
                return 15;
            }
        } else if jungle(v6) {
            if !jungle_ok(v2) || !jungle_ok(v3) || !jungle_ok(v4) || !jungle_ok(v5) {
                return 23;
            }
            if any_o {
                return 16;
            }
        } else if v6 != 3 && v6 != 34 && v6 != 20 {
            if snowy(v6) {
                if !o(v6) && any_o {
                    return 26;
                }
            } else if v6 != 37 && v6 != 38 {
                if !o(v6) && v6 != 7 && v6 != 6 && any_o {
                    return 16;
                }
            } else if !o(v2) && !o(v3) && !o(v4) && !o(v5) && (!mesa(v2) || !mesa(v3) || !mesa(v4) || !mesa(v5)) {
                return 2;
            }
        } else if !o(v6) && any_o {
            return 25;
        }
        v6
    }

    /// cwc RegionHillsLayer (부모 둘 다 (x,z), 이웃은 바이옴 부모의 Castle 자리)
    fn hills(&mut self, i: usize, x: i32, z: i32, v6: i32, v7: i32) -> i32 {
        let p = self.nodes[i].p1;
        let mutate = |b: i32| -> Option<i32> {
            Some(match b {
                1 => 129,
                2 => 130,
                3 => 131,
                4 => 132,
                5 => 133,
                6 => 134,
                12 => 140,
                21 => 149,
                23 => 151,
                27 => 155,
                28 => 156,
                29 => 157,
                30 => 158,
                32 => 160,
                33 => 161,
                34 => 162,
                35 => 163,
                36 => 164,
                37 => 165,
                38 => 166,
                39 => 167,
                _ => return None,
            })
        };
        let v8 = (v7 - 2) % 29;
        if !is_shallow_ocean(v6) && v7 >= 2 && v8 == 1 {
            return mutate(v6).unwrap_or(v6);
        }
        if self.rnd(i, 3) == 0 || v8 == 0 {
            let mut v9 = v6;
            if v6 == 2 {
                v9 = 17;
            } else if v6 == 4 {
                v9 = 18;
            } else if v6 == 27 {
                v9 = 28;
            } else if v6 == 29 {
                v9 = 1;
            } else if v6 == 5 {
                v9 = 19;
            } else if v6 == 32 {
                v9 = 33;
            } else if v6 == 30 {
                v9 = 31;
            } else if v6 == 1 {
                v9 = if self.rnd(i, 3) == 0 { 18 } else { 4 };
            } else if v6 == 12 {
                v9 = 13;
            } else if v6 == 21 {
                v9 = 22;
            } else if v6 == 168 {
                v9 = 169;
            } else if v6 == 0 {
                v9 = 24;
            } else if v6 == 45 {
                v9 = 48;
            } else if v6 == 46 {
                v9 = 49;
            } else if v6 == 10 {
                v9 = 50;
            } else if v6 == 3 {
                v9 = 34;
            } else if v6 == 35 {
                v9 = 36;
            } else if is_same(v6, 38) {
                v9 = 37;
            } else if (v6 == 24 || v6 == 48 || v6 == 49 || v6 == 50) && self.rnd(i, 3) == 0 {
                v9 = if self.rnd(i, 2) == 0 { 1 } else { 4 };
            }
            if v8 == 0 && v9 != v6 {
                v9 = mutate(v9).unwrap_or(v6);
            }
            if v9 != v6 {
                let mut n = 0;
                if is_same(self.get(p, x, z - 1), v6) {
                    n += 1;
                }
                if is_same(self.get(p, x + 1, z), v6) {
                    n += 1;
                }
                if is_same(self.get(p, x - 1, z), v6) {
                    n += 1;
                }
                if is_same(self.get(p, x, z + 1), v6) {
                    n += 1;
                }
                if n >= 3 {
                    return v9;
                }
            }
        }
        v6
    }
}
