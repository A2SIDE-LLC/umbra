//! ChunkProviderGenerate (aoa) — 밀도 잡음 5x33x5 보간 + 바이옴 표면 + 동굴/협곡.

use crate::biome::{self as bm, Biome};
use crate::blocks::*;
use crate::carve::{BiomeAt, Caves, Ravines};
use crate::layer::Layer;
use crate::mathh::{denormalize_clamp, sqrt_f};
use crate::noise::{Octaves, PerlinOctaves};
use crate::primer::Primer;
use crate::rand::JavaRandom;
use crate::settings::Settings;
use crate::surface::{gen_terrain_blocks, SurfaceState};

/// WorldChunkManager — 바이옴 레이어 두 개
pub struct Biomes {
    pub gen_layer: Layer,
    pub index: Layer,
}

impl Biomes {
    /// getBiomesForGeneration (1/4 해상도)
    pub fn for_generation(&mut self, x: i32, z: i32, w: i32, h: i32) -> Vec<&'static Biome> {
        self.gen_layer.get_ints(x, z, w, h).into_iter().map(bm::get_or_ocean).collect()
    }
    /// loadBlockGeneratorData (1:1)
    pub fn block(&mut self, x: i32, z: i32, w: i32, h: i32) -> Vec<&'static Biome> {
        self.index.get_ints(x, z, w, h).into_iter().map(bm::get_or_ocean).collect()
    }
}

pub struct Overworld {
    pub seed: i64,
    pub settings: Settings,
    pub amplified: bool,
    rand: JavaRandom,
    min_limit: Octaves,
    max_limit: Octaves,
    main: Octaves,
    surface_noise: PerlinOctaves,
    pub scale_noise: Octaves,
    depth: Octaves,
    pub forest_noise: Octaves,
    parabolic: [f32; 25],
    pub biomes: Biomes,
    pub surface: SurfaceState,
    caves: Caves,
    ravines: Ravines,
    buf_main: Vec<f64>,
    buf_min: Vec<f64>,
    buf_max: Vec<f64>,
    buf_depth: Vec<f64>,
    buf_stone: Vec<f64>,
    height: Vec<f64>,
    /// 장식 단계에서 바이옴 객체·장식기에 남는 상태
    pub deco: crate::populate::DecoState,
}

struct TopAt<'a> {
    biomes: &'a mut Biomes,
    surface: &'a SurfaceState,
    cache: Option<(i32, i32, Vec<&'static Biome>)>,
}

impl BiomeAt for TopAt<'_> {
    fn top_block(&mut self, x: i32, z: i32) -> u16 {
        let (cx, cz) = (x >> 4, z >> 4);
        let need = !matches!(&self.cache, Some((a, b, _)) if *a == cx && *b == cz);
        if need {
            let v = self.biomes.block(cx * 16, cz * 16, 16, 16);
            self.cache = Some((cx, cz, v));
        }
        let b = self.cache.as_ref().unwrap().2[((x & 15) + (z & 15) * 16) as usize];
        self.surface.top[b.id as usize]
    }
}

impl Overworld {
    pub fn new(seed: i64, settings: Settings, amplified: bool, biomes: Biomes) -> Self {
        let mut rand = JavaRandom::new(seed);
        let min_limit = Octaves::new(&mut rand, 16);
        let max_limit = Octaves::new(&mut rand, 16);
        let main = Octaves::new(&mut rand, 8);
        let surface_noise = PerlinOctaves::new(&mut rand, 4);
        let scale_noise = Octaves::new(&mut rand, 10);
        let depth = Octaves::new(&mut rand, 16);
        let forest_noise = Octaves::new(&mut rand, 8);
        let mut parabolic = [0f32; 25];
        for i in -2i32..=2 {
            for j in -2i32..=2 {
                let f = 10.0f32 / sqrt_f((i * i + j * j) as f32 + 0.2);
                parabolic[(i + 2 + (j + 2) * 5) as usize] = f;
            }
        }
        Overworld {
            seed,
            settings,
            amplified,
            rand,
            min_limit,
            max_limit,
            main,
            surface_noise,
            scale_noise,
            depth,
            forest_noise,
            parabolic,
            biomes,
            surface: SurfaceState::new(seed),
            caves: Caves::new(),
            ravines: Ravines::new(),
            buf_main: Vec::new(),
            buf_min: Vec::new(),
            buf_max: Vec::new(),
            buf_depth: Vec::new(),
            buf_stone: Vec::new(),
            height: vec![0.0; 825],
            deco: Default::default(),
        }
    }

    fn density(&mut self, gen_biomes: &[&'static Biome], x: i32, y: i32, z: i32) {
        let s = &self.settings;
        self.depth.gen2d(&mut self.buf_depth, x, z, 5, 5, s.depth_noise_scale_x as f64, s.depth_noise_scale_z as f64);
        let f = s.coordinate_scale;
        let f1 = s.height_scale;
        self.main.generate(&mut self.buf_main, x, y, z, 5, 33, 5, (f / s.main_noise_scale_x) as f64, (f1 / s.main_noise_scale_y) as f64, (f / s.main_noise_scale_z) as f64);
        self.min_limit.generate(&mut self.buf_min, x, y, z, 5, 33, 5, f as f64, f1 as f64, f as f64);
        self.max_limit.generate(&mut self.buf_max, x, y, z, 5, 33, 5, f as f64, f1 as f64, f as f64);
        let mut i = 0usize;
        let mut j = 0usize;
        for k in 0..5 {
            for l in 0..5 {
                let mut f2 = 0.0f32;
                let mut f3 = 0.0f32;
                let mut f4 = 0.0f32;
                let b0 = gen_biomes[k + 2 + (l + 2) * 10];
                for j1 in -2i32..=2 {
                    for k1 in -2i32..=2 {
                        let b1 = gen_biomes[(k as i32 + j1 + 2 + (l as i32 + k1 + 2) * 10) as usize];
                        let mut f5 = s.biome_depth_offset + b1.min_h * s.biome_depth_weight;
                        let mut f6 = s.biome_scale_offset + b1.max_h * s.biome_scale_weight;
                        if self.amplified && f5 > 0.0 {
                            f5 = 1.0 + f5 * 2.0;
                            f6 = 1.0 + f6 * 4.0;
                        }
                        let mut f7 = self.parabolic[(j1 + 2 + (k1 + 2) * 5) as usize] / (f5 + 2.0);
                        if b1.min_h > b0.min_h {
                            f7 /= 2.0;
                        }
                        f2 += f6 * f7;
                        f3 += f5 * f7;
                        f4 += f7;
                    }
                }
                f2 /= f4;
                f3 /= f4;
                f2 = f2 * 0.9 + 0.1;
                f3 = (f3 * 4.0 - 1.0) / 8.0;
                let mut d7 = self.buf_depth[j] / 8000.0;
                if d7 < 0.0 {
                    d7 = -d7 * 0.3;
                }
                d7 = d7 * 3.0 - 2.0;
                if d7 < 0.0 {
                    d7 /= 2.0;
                    if d7 < -1.0 {
                        d7 = -1.0;
                    }
                    d7 /= 1.4;
                    d7 /= 2.0;
                } else {
                    if d7 > 1.0 {
                        d7 = 1.0;
                    }
                    d7 /= 8.0;
                }
                j += 1;
                let mut d8 = f3 as f64;
                let d9 = f2 as f64;
                d8 += d7 * 0.2;
                d8 = d8 * s.base_size as f64 / 8.0;
                let d0 = s.base_size as f64 + d8 * 4.0;
                for l1 in 0..33 {
                    let mut d1 = (l1 as f64 - d0) * s.stretch_y as f64 * 128.0 / 256.0 / d9;
                    if d1 < 0.0 {
                        d1 *= 4.0;
                    }
                    let d2 = self.buf_min[i] / s.lower_limit_scale as f64;
                    let d3 = self.buf_max[i] / s.upper_limit_scale as f64;
                    let d4 = (self.buf_main[i] / 10.0 + 1.0) / 2.0;
                    let mut d5 = denormalize_clamp(d2, d3, d4) - d1;
                    if l1 > 29 {
                        let d6 = ((l1 - 29) as f32 / 3.0) as f64;
                        d5 = d5 * (1.0 - d6) + -10.0 * d6;
                    }
                    self.height[i] = d5;
                    i += 1;
                }
            }
        }
    }

    fn set_blocks(&mut self, cx: i32, cz: i32, p: &mut Primer) {
        let gb = self.biomes.for_generation(cx * 4 - 2, cz * 4 - 2, 10, 10);
        self.density(&gb, cx * 4, 0, cz * 4);
        let sea = self.settings.sea_level;
        let fluid = if self.settings.use_lava_oceans { st(LAVA, 0) } else { st(WATER, 0) };
        let h = &self.height;
        for i in 0..4usize {
            let j = i * 5;
            let k = (i + 1) * 5;
            for l in 0..4usize {
                let i1 = (j + l) * 33;
                let j1 = (j + l + 1) * 33;
                let k1 = (k + l) * 33;
                let l1 = (k + l + 1) * 33;
                for i2 in 0..32usize {
                    let d0 = 0.125;
                    let mut d1 = h[i1 + i2];
                    let mut d2 = h[j1 + i2];
                    let mut d3 = h[k1 + i2];
                    let mut d4 = h[l1 + i2];
                    let d5 = (h[i1 + i2 + 1] - d1) * d0;
                    let d6 = (h[j1 + i2 + 1] - d2) * d0;
                    let d7 = (h[k1 + i2 + 1] - d3) * d0;
                    let d8 = (h[l1 + i2 + 1] - d4) * d0;
                    for j2 in 0..8usize {
                        let d9 = 0.25;
                        let mut d10 = d1;
                        let mut d11 = d2;
                        let d12 = (d3 - d1) * d9;
                        let d13 = (d4 - d2) * d9;
                        for k2 in 0..4usize {
                            let d14 = 0.25;
                            let d16 = (d11 - d10) * d14;
                            let mut lv = d10 - d16;
                            for l2 in 0..4usize {
                                lv += d16;
                                let (x, y, z) = ((i * 4 + k2) as i32, (i2 * 8 + j2) as i32, (l * 4 + l2) as i32);
                                if lv > 0.0 {
                                    p.set(x, y, z, st(STONE, 0));
                                } else if y < sea {
                                    p.set(x, y, z, fluid);
                                }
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

    fn replace_biome_blocks(&mut self, cx: i32, cz: i32, p: &mut Primer, biomes: &[&'static Biome]) {
        let d0 = 0.03125;
        self.surface_noise.generate(&mut self.buf_stone, (cx * 16) as f64, (cz * 16) as f64, 16, 16, d0 * 2.0, d0 * 2.0, 1.0);
        let sea = self.settings.sea_level;
        for i in 0..16 {
            for j in 0..16 {
                let b = biomes[j + i * 16];
                let n = self.buf_stone[j + i * 16];
                gen_terrain_blocks(&mut self.surface, b, &mut self.rand, p, cx * 16 + i as i32, cz * 16 + j as i32, n, sea);
            }
        }
    }

    /// ---- fix12s-struct ---- aze.a(int,int,ayw) setBlocksInChunk 만 (삼림 대저택 시작점 높이)
    pub fn terrain_primer(&mut self, cx: i32, cz: i32) -> Primer {
        let mut p = Primer::new();
        self.set_blocks(cx, cz, &mut p);
        p
    }

    /// provideChunk — (블록, 바이옴 id 256개)
    pub fn provide(&mut self, cx: i32, cz: i32) -> (Primer, [u8; 256]) {
        self.rand.set_seed((cx as i64).wrapping_mul(341873128712).wrapping_add((cz as i64).wrapping_mul(132897987541)));
        let mut p = Primer::new();
        self.set_blocks(cx, cz, &mut p);
        let biomes = self.biomes.block(cx * 16, cz * 16, 16, 16);
        self.replace_biome_blocks(cx, cz, &mut p, &biomes);
        let seed = self.seed;
        if self.settings.use_caves {
            let mut ta = TopAt { biomes: &mut self.biomes, surface: &self.surface, cache: None };
            self.caves.generate(seed, cx, cz, &mut p, &mut ta);
        }
        if self.settings.use_ravines {
            let mut ta = TopAt { biomes: &mut self.biomes, surface: &self.surface, cache: None };
            self.ravines.generate(seed, cx, cz, &mut p, &mut ta);
        }
        let mut ids = [0u8; 256];
        for (i, b) in biomes.iter().enumerate() {
            ids[i] = b.id as u8;
        }
        (p, ids)
    }
}
