//! genTerrainBlocks — 바이옴별 표면 (ady.b 공통 + aee/aeu/aet/aer.a/aek 재정의).
//! 정품의 x/z 뒤바뀜(primer 에 (z&15, y, x&15) 로 쓰는 것)까지 그대로 옮긴다.

use crate::biome::{self as bm, Biome, Kind};
use crate::blocks::*;
use crate::noise::PerlinOctaves;
use crate::primer::Primer;
use crate::rand::JavaRandom;

/// 정품에서 바이옴 객체의 topBlock/fillerBlock 은 표면 생성 때 바뀌고 그대로 남는다(공유 싱글턴).
/// 동굴이 「그 순간의 topBlock」 을 쓰므로 같은 상태를 들고 다닌다.
pub struct SurfaceState {
    pub top: Vec<u16>,
    pub filler: Vec<u16>,
    mesa: Option<MesaState>,
    world_seed: i64,
}

struct MesaState {
    bands: [u16; 64],
    band_noise: PerlinOctaves,
    pillar: PerlinOctaves,
    pillar_roof: PerlinOctaves,
}

impl SurfaceState {
    pub fn new(world_seed: i64) -> Self {
        let mut top = vec![0u16; 256];
        let mut filler = vec![0u16; 256];
        for i in 0..256 {
            if let Some(b) = bm::get(i) {
                top[i as usize] = b.top;
                filler[i as usize] = b.filler;
            }
        }
        SurfaceState { top, filler, mesa: None, world_seed }
    }

    fn mesa(&mut self) -> &MesaState {
        if self.mesa.is_none() {
            let seed = self.world_seed;
            let mut r = JavaRandom::new(seed);
            let mut bands = [st(HARDENED_CLAY, 0); 64];
            let band_noise = PerlinOctaves::new(&mut r, 1);
            let mut i = 0i32;
            while i < 64 {
                i += r.next_int_n(5) + 1;
                if i < 64 {
                    bands[i as usize] = st(STAINED_HARDENED_CLAY, 1);
                }
                i += 1;
            }
            let n = r.next_int_n(4) + 2;
            for _ in 0..n {
                let k = r.next_int_n(3) + 1;
                let l = r.next_int_n(64);
                let mut m = 0;
                while l + m < 64 && m < k {
                    bands[(l + m) as usize] = st(STAINED_HARDENED_CLAY, 4);
                    m += 1;
                }
            }
            let n = r.next_int_n(4) + 2;
            for _ in 0..n {
                let k = r.next_int_n(3) + 2;
                let l = r.next_int_n(64);
                let mut m = 0;
                while l + m < 64 && m < k {
                    bands[(l + m) as usize] = st(STAINED_HARDENED_CLAY, 12);
                    m += 1;
                }
            }
            let n = r.next_int_n(4) + 2;
            for _ in 0..n {
                let k = r.next_int_n(3) + 1;
                let l = r.next_int_n(64);
                let mut m = 0;
                while l + m < 64 && m < k {
                    bands[(l + m) as usize] = st(STAINED_HARDENED_CLAY, 14);
                    m += 1;
                }
            }
            let n = r.next_int_n(3) + 3;
            let mut l = 0;
            for _ in 0..n {
                let k = 1;
                l += r.next_int_n(16) + 4;
                let mut m = 0;
                while l + m < 64 && m < k {
                    bands[(l + m) as usize] = st(STAINED_HARDENED_CLAY, 0);
                    if l + m > 1 && r.next_bool() {
                        bands[(l + m - 1) as usize] = st(STAINED_HARDENED_CLAY, 8);
                    }
                    if l + m < 63 && r.next_bool() {
                        bands[(l + m + 1) as usize] = st(STAINED_HARDENED_CLAY, 8);
                    }
                    m += 1;
                }
            }
            // 정품: 기둥 잡음은 바이옴 객체의 이전 시드(새 JVM 이면 0)로 만든다 — aek 참고.
            let mut r0 = JavaRandom::new(0);
            let pillar = PerlinOctaves::new(&mut r0, 4);
            let pillar_roof = PerlinOctaves::new(&mut r0, 1);
            self.mesa = Some(MesaState { bands, band_noise, pillar, pillar_roof });
        }
        self.mesa.as_ref().unwrap()
    }
}

/// 바이옴 하나의 표면 생성. x,z 는 정품이 넘기는 값(cx*16+i, cz*16+j).
pub fn gen_terrain_blocks(ss: &mut SurfaceState, b: &Biome, rand: &mut JavaRandom, p: &mut Primer, x: i32, z: i32, noise: f64, sea: i32) {
    let id = b.id as usize;
    match b.kind {
        Kind::Hills { variant } => {
            let mut top = st(GRASS, 0);
            let mut fil = st(DIRT, 0);
            if (noise < -1.0 || noise > 2.0) && variant == 2 {
                top = st(GRAVEL, 0);
                fil = st(GRAVEL, 0);
            } else if noise > 1.0 && variant != 1 {
                top = st(STONE, 0);
                fil = st(STONE, 0);
            }
            ss.top[id] = top;
            ss.filler[id] = fil;
            generic(b, top, fil, rand, p, x, z, noise, sea);
        }
        Kind::Taiga { ty } if ty == 1 || ty == 2 => {
            let mut top = st(GRASS, 0);
            let fil = st(DIRT, 0);
            if noise > 1.75 {
                top = st(DIRT, 1);
            } else if noise > -0.95 {
                top = st(DIRT, 2);
            }
            ss.top[id] = top;
            ss.filler[id] = fil;
            generic(b, top, fil, rand, p, x, z, noise, sea);
        }
        Kind::Savanna { mutated: true } => {
            let mut top = st(GRASS, 0);
            let mut fil = st(DIRT, 0);
            if noise > 1.75 {
                top = st(STONE, 0);
                fil = st(STONE, 0);
            } else if noise > -0.5 {
                top = st(DIRT, 1);
            }
            ss.top[id] = top;
            ss.filler[id] = fil;
            generic(b, top, fil, rand, p, x, z, noise, sea);
        }
        Kind::Swamp => {
            let d0 = bm::grass_noise().value(x as f64 * 0.25, z as f64 * 0.25);
            if d0 > 0.0 {
                let i = x & 15;
                let j = z & 15;
                let mut k = 255;
                while k >= 0 {
                    if mat_of(p.get(j, k, i)) != Mat::Air {
                        if k == 62 && id_of(p.get(j, k, i)) != WATER {
                            p.set(j, k, i, st(WATER, 0));
                            if d0 < 0.12 {
                                p.set(j, k + 1, i, st(WATERLILY, 0));
                            }
                        }
                        break;
                    }
                    k -= 1;
                }
            }
            generic(b, ss.top[id], ss.filler[id], rand, p, x, z, noise, sea);
        }
        Kind::Mesa { bryce, forest } => mesa(ss, b, bryce, forest, rand, p, x, z, noise, sea),
        _ => {
            // aem 변이는 원 바이옴의 genTerrainBlocks (원본 top/filler 로)
            if let (bm::AemMode::BaseDecorator | bm::AemMode::BaseDecorate | bm::AemMode::BirchM, Some(base)) = (b.aem, b.base) {
                let bb = bm::get(base).unwrap();
                return gen_terrain_blocks(ss, bb, rand, p, x, z, noise, sea);
            }
            generic(b, ss.top[id], ss.filler[id], rand, p, x, z, noise, sea);
        }
    }
}

/// ady.b (genBiomeTerrain)
#[allow(clippy::too_many_arguments)]
fn generic(b: &Biome, top0: u16, fil0: u16, rand: &mut JavaRandom, p: &mut Primer, x: i32, z: i32, noise: f64, sea: i32) {
    let i = sea;
    let mut top: Option<u16> = Some(top0);
    let mut fil = fil0;
    let mut j: i32 = -1;
    let k = (noise / 3.0 + 3.0 + rand.next_double() * 0.25) as i32;
    let l = x & 15;
    let i1 = z & 15;
    let mut j1 = 255;
    while j1 >= 0 {
        if j1 <= rand.next_int_n(5) {
            p.set(i1, j1, l, st(BEDROCK, 0));
        } else {
            let s = p.get(i1, j1, l);
            if mat_of(s) == Mat::Air {
                j = -1;
            } else if id_of(s) == STONE {
                if j == -1 {
                    if k <= 0 {
                        top = None;
                        fil = st(STONE, 0);
                    } else if j1 >= i - 4 && j1 <= i + 1 {
                        top = Some(top0);
                        fil = fil0;
                    }
                    if j1 < i && top.map(|t| mat_of(t) == Mat::Air).unwrap_or(true) {
                        if b.float_temp(x, j1, z) < 0.15 {
                            top = Some(st(ICE, 0));
                        } else {
                            top = Some(st(WATER, 0));
                        }
                    }
                    j = k;
                    if j1 >= i - 1 {
                        p.set(i1, j1, l, top.unwrap_or(0));
                    } else if j1 < i - 7 - k {
                        top = None;
                        fil = st(STONE, 0);
                        p.set(i1, j1, l, st(GRAVEL, 0));
                    } else {
                        p.set(i1, j1, l, fil);
                    }
                } else if j > 0 {
                    j -= 1;
                    p.set(i1, j1, l, fil);
                    if j == 0 && id_of(fil) == SAND {
                        j = rand.next_int_n(4) + 0.max(j1 - 63);
                        fil = if meta_of(fil) == 1 { st(RED_SANDSTONE, 0) } else { st(SANDSTONE, 0) };
                    }
                }
            }
        }
        j1 -= 1;
    }
}

#[allow(clippy::too_many_arguments)]
fn mesa(ss: &mut SurfaceState, b: &Biome, bryce: bool, forest: bool, rand: &mut JavaRandom, p: &mut Primer, x: i32, z: i32, noise: f64, sea: i32) {
    let fil0 = ss.filler[b.id as usize];
    let top_ak = ss.top[b.id as usize];
    let m = ss.mesa();
    let mut d4 = 0.0f64;
    if bryce {
        let i = (x & -16) + (z & 15);
        let j = (z & -16) + (x & 15);
        let d1 = noise.abs().min(m.pillar.value(i as f64 * 0.25, j as f64 * 0.25));
        if d1 > 0.0 {
            let d2 = 0.001953125;
            let d3 = m.pillar_roof.value(i as f64 * d2, j as f64 * d2).abs();
            d4 = d1 * d1 * 2.5;
            let d5 = (d3 * 50.0).ceil() + 14.0;
            if d4 > d5 {
                d4 = d5;
            }
            d4 += 64.0;
        }
    }
    let k1 = x & 15;
    let l1 = z & 15;
    let i2 = sea;
    let mut top: Option<u16> = Some(st(STAINED_HARDENED_CLAY, 0));
    let mut fil = fil0;
    let k = (noise / 3.0 + 3.0 + rand.next_double() * 0.25) as i32;
    let flag = (noise / 3.0 * std::f64::consts::PI).cos() > 0.0;
    let mut l: i32 = -1;
    let mut flag1 = false;
    let band = |m: &MesaState, xx: i32, y: i32| -> u16 {
        let i = crate::mathh::java_round(m.band_noise.value(xx as f64 * 1.0 / 512.0, xx as f64 * 1.0 / 512.0) * 2.0) as i32;
        m.bands[((y + i + 64) % 64) as usize]
    };
    let mut j2 = 255;
    while j2 >= 0 {
        if mat_of(p.get(l1, j2, k1)) == Mat::Air && j2 < d4 as i32 {
            p.set(l1, j2, k1, st(STONE, 0));
        }
        if j2 <= rand.next_int_n(5) {
            p.set(l1, j2, k1, st(BEDROCK, 0));
        } else {
            let s = p.get(l1, j2, k1);
            if mat_of(s) == Mat::Air {
                l = -1;
            } else if id_of(s) == STONE {
                if l == -1 {
                    flag1 = false;
                    if k <= 0 {
                        top = None;
                        fil = st(STONE, 0);
                    } else if j2 >= i2 - 4 && j2 <= i2 + 1 {
                        top = Some(st(STAINED_HARDENED_CLAY, 0));
                        fil = fil0;
                    }
                    if j2 < i2 && top.map(|t| mat_of(t) == Mat::Air).unwrap_or(true) {
                        top = Some(st(WATER, 0));
                    }
                    l = k + 0.max(j2 - i2);
                    if j2 >= i2 - 1 {
                        if forest && j2 > 86 + k * 2 {
                            if flag {
                                p.set(l1, j2, k1, st(DIRT, 1));
                            } else {
                                p.set(l1, j2, k1, st(GRASS, 0));
                            }
                        } else if j2 > i2 + 3 + k {
                            let s2 = if j2 < 64 || j2 > 127 {
                                st(STAINED_HARDENED_CLAY, 1)
                            } else if flag {
                                st(HARDENED_CLAY, 0)
                            } else {
                                band(m, x, j2)
                            };
                            p.set(l1, j2, k1, s2);
                        } else {
                            p.set(l1, j2, k1, top_ak);
                            flag1 = true;
                        }
                    } else {
                        p.set(l1, j2, k1, fil);
                        if id_of(fil) == STAINED_HARDENED_CLAY {
                            p.set(l1, j2, k1, st(STAINED_HARDENED_CLAY, 1));
                        }
                    }
                } else if l > 0 {
                    l -= 1;
                    if flag1 {
                        p.set(l1, j2, k1, st(STAINED_HARDENED_CLAY, 1));
                    } else {
                        p.set(l1, j2, k1, band(m, x, j2));
                    }
                }
            }
        }
        j2 -= 1;
    }
    let _ = top;
}
