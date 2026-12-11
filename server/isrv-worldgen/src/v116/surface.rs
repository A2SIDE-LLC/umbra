//! 1.16.5 표면 — 정품 surfacebuilders: cth Default · ctm Mountain · ctr ShatteredSavanna · ctl GravellyMountain · ctk GiantTreeTaiga ·
//! ctw Swamp · ctj FrozenOcean · cte Badlands · ctx WoodedBadlands · cti ErodedBadlands · ctp Nether · cto NetherForest ·
//! ctn NetherCapped (cts SoulSandValley · ctf BasaltDeltas) · ctq Nope.

use super::biomes::{self, Biome};
use super::noise::{Perlin, PerlinSimplex, WRand};
use super::states::{self, st, S};
use super::terrain::{Proto, Terrain};

pub struct Badlands {
    bands: [S; 64],
    band_noise: PerlinSimplex,
    pillar: PerlinSimplex,
    pillar_roof: PerlinSimplex,
}

pub struct Capped {
    floor: Vec<(S, Perlin)>,
    ceiling: Vec<(S, Perlin)>,
    pattern: Perlin,
}

/// 시드로 미리 만든 표면 잡음 (정품 initNoise — 같은 시드면 한 번)
pub struct Builders {
    frozen_k: PerlinSimplex,
    frozen_l: PerlinSimplex,
    badlands: Badlands,
    nether: Perlin,
    nether_forest: Perlin,
    soul: Capped,
    basalt: Capped,
    seed: i64,
}

fn badlands(seed: i64) -> Badlands {
    // cte.b(long) generateBands — 그 뒤 cte.a(long) 이 c·d 를 새 chx(seed) 로
    let terracotta = st("terracotta");
    let orange = st("orange_terracotta");
    let yellow = st("yellow_terracotta");
    let brown = st("brown_terracotta");
    let red = st("red_terracotta");
    let white = st("white_terracotta");
    let lgray = st("light_gray_terracotta");
    let mut a = [terracotta; 64];
    let mut r = WRand::new(seed);
    let band_noise = PerlinSimplex::new(&mut r, &[0]);
    let mut i = 0i32;
    while i < 64 {
        i += r.next_int(5) + 1;
        if i < 64 {
            a[i as usize] = orange;
        }
        i += 1;
    }
    let mut layer = |r: &mut WRand, a: &mut [S; 64], len_extra: i32, s: S| {
        let n = r.next_int(4) + 2;
        for _ in 0..n {
            let l = r.next_int(3) + len_extra;
            let p = r.next_int(64);
            let mut k = 0;
            while p + k < 64 && k < l {
                a[(p + k) as usize] = s;
                k += 1;
            }
        }
    };
    layer(&mut r, &mut a, 1, yellow);
    layer(&mut r, &mut a, 2, brown);
    layer(&mut r, &mut a, 1, red);
    let n = r.next_int(3) + 3;
    let mut p = 0;
    for _ in 0..n {
        p += r.next_int(16) + 4;
        let mut k = 0;
        while p + k < 64 && k < 1 {
            a[(p + k) as usize] = white;
            if p + k > 1 && r.next_bool() {
                a[(p + k - 1) as usize] = lgray;
            }
            if p + k < 63 && r.next_bool() {
                a[(p + k + 1) as usize] = lgray;
            }
            k += 1;
        }
    }
    let mut r2 = WRand::new(seed);
    let pillar = PerlinSimplex::range(&mut r2, -3, 0);
    let pillar_roof = PerlinSimplex::new(&mut r2, &[0]);
    Badlands { bands: a, band_noise, pillar, pillar_roof }
}

fn capped(seed: i64, floor: &[S], ceiling: &[S]) -> Capped {
    let mut s = seed;
    let mut f = Vec::new();
    for &b in floor {
        f.push((b, Perlin::from_octaves(&mut WRand::new(s), &[-4])));
        s += 1;
    }
    let mut c = Vec::new();
    let mut s2 = seed + f.len() as i64;
    for &b in ceiling {
        c.push((b, Perlin::from_octaves(&mut WRand::new(s2), &[-4])));
        s2 += 1;
    }
    let pattern = Perlin::from_octaves(&mut WRand::new(seed + f.len() as i64 + c.len() as i64), &[0]);
    Capped { floor: f, ceiling: c, pattern }
}

impl Builders {
    pub fn new(seed: i64) -> Builders {
        let mut r = WRand::new(seed);
        let frozen_k = PerlinSimplex::range(&mut r, -3, 0);
        let frozen_l = PerlinSimplex::new(&mut r, &[0]);
        // cts: a() = b() = [soul_sand, soul_soil] · ctf: a() = [basalt, blackstone] (천장 b 쪽), b() = [basalt]
        let ss = [st("soul_sand"), st("soul_soil")];
        Builders {
            frozen_k,
            frozen_l,
            badlands: badlands(seed),
            nether: Perlin::range(&mut WRand::new(seed), -3, 0),
            nether_forest: Perlin::from_octaves(&mut WRand::new(seed), &[0]),
            soul: capped(seed, &ss, &ss),
            basalt: capped(seed, &[st("basalt"), st("blackstone")], &[st("basalt")]),
            seed,
        }
    }
}

/// ctg/ctt.apply — 바이옴 표면 종류로 나눔
#[allow(clippy::too_many_arguments)]
pub fn apply(t: &mut Terrain, r: &mut WRand, p: &mut Proto, b: &Biome, x: i32, z: i32, h: i32, noise: f64, db: S, df: S, sea: i32) {
    let (top, under, uw) = (b.top, b.under, b.underwater);
    let grass = (st("grass_block"), st("dirt"), st("gravel"));
    let stone = (st("stone"), st("stone"), st("gravel"));
    let coarse = (st("coarse_dirt"), st("dirt"), st("gravel"));
    let gravel = (st("gravel"), st("gravel"), st("gravel"));
    let podzol = (st("podzol"), st("dirt"), st("gravel"));
    let def = |cfg: (S, S, S), r: &mut WRand, p: &mut Proto| default(r, p, b, x, z, h, noise, db, df, cfg.0, cfg.1, cfg.2, sea);
    match b.surface_type.as_str() {
        "mountain" => def(if noise > 1.0 { stone } else { grass }, r, p),
        "shattered_savanna" => def(
            if noise > 1.75 {
                stone
            } else if noise > -0.5 {
                coarse
            } else {
                grass
            },
            r,
            p,
        ),
        "gravelly_mountain" => def(
            if !(-1.0..=2.0).contains(&noise) {
                gravel
            } else if noise > 1.0 {
                stone
            } else {
                grass
            },
            r,
            p,
        ),
        "giant_tree_taiga" => def(
            if noise > 1.75 {
                coarse
            } else if noise > -0.95 {
                podzol
            } else {
                grass
            },
            r,
            p,
        ),
        "swamp" => {
            let v = biomes::data().info_noise.value(x as f64 * 0.25, z as f64 * 0.25, false);
            if v > 0.0 {
                for y in (0..=h).rev() {
                    let s = p.get(x, y, z);
                    if !states::is_air(s) {
                        if y == 62 && states::block_of(s) != states::block_of(df) {
                            p.set(x, y, z, df);
                        }
                        break;
                    }
                }
            }
            def((top, under, uw), r, p)
        }
        "frozen_ocean" => frozen_ocean(&t.surf, r, p, b, x, z, h, noise, db, df, sea),
        "badlands" | "wooded_badlands" | "eroded_badlands" => badlands_apply(&t.surf.badlands, b.surface_type.as_str(), r, p, b, x, z, h, noise, db, df, sea),
        "nether" => nether(&t.surf.nether, r, p, b, x, z, noise, db, df, sea),
        "nether_forest" => nether_forest(&t.surf.nether_forest, r, p, b, x, z, noise, db, df, sea),
        "soul_sand_valley" => nether_capped(&t.surf.soul, st("gravel"), r, p, x, z, noise, db, df, sea),
        "basalt_deltas" => nether_capped(&t.surf.basalt, st("gravel"), r, p, x, z, noise, db, df, sea),
        "nope" => {}
        _ => def((top, under, uw), r, p),
    }
    let _ = t.surf.seed;
}

/// cth DefaultSurfaceBuilder.apply (안쪽)
#[allow(clippy::too_many_arguments)]
fn default(r: &mut WRand, p: &mut Proto, b: &Biome, x: i32, z: i32, h: i32, noise: f64, db: S, df: S, top: S, under: S, uw: S, sea: i32) {
    let air = 0;
    let mut t15 = top;
    let mut u16 = under;
    let mut run = -1;
    let depth = (noise / 3.0 + 3.0 + r.next_double() * 0.25) as i32;
    let dbb = states::block_of(db);
    let sand = states::block_of(st("sand"));
    let red_sand = states::block_of(st("red_sand"));
    for y in (0..=h).rev() {
        let s = p.get(x, y, z);
        if states::is_air(s) {
            run = -1;
        } else if states::block_of(s) == dbb {
            if run == -1 {
                if depth <= 0 {
                    t15 = air;
                    u16 = db;
                } else if y >= sea - 4 && y <= sea + 1 {
                    t15 = top;
                    u16 = under;
                }
                if y < sea && states::is_air(t15) {
                    if b.temperature_at(x, y, z) < 0.15 {
                        t15 = st("ice");
                    } else {
                        t15 = df;
                    }
                }
                run = depth;
                if y >= sea - 1 {
                    p.set(x, y, z, t15);
                } else if y < sea - 7 - depth {
                    t15 = air;
                    u16 = db;
                    p.set(x, y, z, uw);
                } else {
                    p.set(x, y, z, u16);
                }
            } else if run > 0 {
                run -= 1;
                p.set(x, y, z, u16);
                if run == 0 && (states::block_of(u16) == sand || states::block_of(u16) == red_sand) && depth > 1 {
                    run = r.next_int(4) + 0.max(y - 63);
                    u16 = if states::block_of(u16) == red_sand { st("red_sandstone") } else { st("sandstone") };
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn frozen_ocean(s: &Builders, r: &mut WRand, p: &mut Proto, b: &Biome, x: i32, z: i32, h: i32, noise: f64, db: S, df: S, sea: i32) {
    let packed = st("packed_ice");
    let snow = st("snow_block");
    let gravel = st("gravel");
    let ice = st("ice");
    let mut v15 = 0.0f64;
    let mut v17 = 0.0f64;
    let temp = b.temperature_at(x, 63, z);
    let v21 = noise.abs().min(s.frozen_k.value(x as f64 * 0.1, z as f64 * 0.1, false) * 15.0);
    if v21 > 1.8 {
        let v25 = s.frozen_l.value(x as f64 * 0.09765625, z as f64 * 0.09765625, false).abs();
        v15 = v21 * v21 * 1.2;
        let v27 = (v25 * 40.0).ceil() + 14.0;
        if v15 > v27 {
            v15 = v27;
        }
        if temp > 0.1 {
            v15 -= 2.0;
        }
        if v15 > 2.0 {
            v17 = sea as f64 - v15 - 7.0;
            v15 += sea as f64;
        } else {
            v15 = 0.0;
        }
    }
    let under = b.under;
    let top = b.top;
    let mut u28 = under;
    let mut t29 = top;
    let depth = (noise / 3.0 + 3.0 + r.next_double() * 0.25) as i32;
    let mut run = -1;
    let mut snow_n = 0;
    let max_snow = 2 + r.next_int(4);
    let snow_y = sea + 18 + r.next_int(10);
    let dbb = states::block_of(db);
    let sand = states::block_of(st("sand"));
    let red_sand = states::block_of(st("red_sand"));
    let mut y = h.max(v15 as i32 + 1);
    while y >= 0 {
        let s0 = p.get(x, y, z);
        if states::is_air(s0) && y < v15 as i32 && r.next_double() > 0.01 {
            p.set(x, y, z, packed);
        } else if states::mat(s0) == "j" && y > v17 as i32 && y < sea && v17 != 0.0 && r.next_double() > 0.15 {
            p.set(x, y, z, packed);
        }
        let s36 = p.get(x, y, z);
        if states::is_air(s36) {
            run = -1;
        } else if states::block_of(s36) == dbb {
            if run == -1 {
                if depth <= 0 {
                    t29 = 0;
                    u28 = db;
                } else if y >= sea - 4 && y <= sea + 1 {
                    t29 = top;
                    u28 = under;
                }
                if y < sea && states::is_air(t29) {
                    t29 = if b.temperature_at(x, y, z) < 0.15 { ice } else { df };
                }
                run = depth;
                if y >= sea - 1 {
                    p.set(x, y, z, t29);
                } else if y < sea - 7 - depth {
                    t29 = 0;
                    u28 = db;
                    p.set(x, y, z, gravel);
                } else {
                    p.set(x, y, z, u28);
                }
            } else if run > 0 {
                run -= 1;
                p.set(x, y, z, u28);
                if run == 0 && (states::block_of(u28) == sand || states::block_of(u28) == red_sand) && depth > 1 {
                    run = r.next_int(4) + 0.max(y - 63);
                    u28 = if states::block_of(u28) == red_sand { st("red_sandstone") } else { st("sandstone") };
                }
            }
        } else if s36 == packed && snow_n <= max_snow && y > snow_y {
            p.set(x, y, z, snow);
            snow_n += 1;
        }
        y -= 1;
    }
}

fn band(bl: &Badlands, x: i32, y: i32, z: i32) -> S {
    // cte.a(int,int,int) — Math.round(double) → long
    let off = super::noise::lfloor(bl.band_noise.value(x as f64 / 512.0, z as f64 / 512.0, false) * 2.0 + 0.5) as i32;
    bl.bands[((y + off + 64) % 64) as usize]
}

fn is_terracotta_color(s: S) -> bool {
    let n = states::block_name(s);
    n.ends_with("_terracotta") && !n.ends_with("glazed_terracotta")
}

#[allow(clippy::too_many_arguments)]
fn badlands_apply(bl: &Badlands, kind: &str, r: &mut WRand, p: &mut Proto, b: &Biome, x: i32, z: i32, h: i32, noise: f64, db: S, df: S, sea: i32) {
    let white = st("white_terracotta");
    let orange = st("orange_terracotta");
    let terracotta = st("terracotta");
    let dbb = states::block_of(db);
    let mut v15 = 0.0f64;
    if kind == "eroded_badlands" {
        let v17 = noise.abs().min(bl.pillar.value(x as f64 * 0.25, z as f64 * 0.25, false) * 15.0);
        if v17 > 0.0 {
            let v21 = bl.pillar_roof.value(x as f64 * 0.001953125, z as f64 * 0.001953125, false).abs();
            v15 = v17 * v17 * 2.5;
            let v23 = (v21 * 50.0).ceil() + 14.0;
            if v15 > v23 {
                v15 = v23;
            }
            v15 += 64.0;
        }
    }
    let under = b.under;
    let top = b.top;
    let mut t17 = white;
    let mut u21 = under;
    let depth = (noise / 3.0 + 3.0 + r.next_double() * 0.25) as i32;
    let cosp = (noise / 3.0 * std::f64::consts::PI).cos() > 0.0;
    let mut run = -1;
    let mut was_top = false;
    let mut count = 0;
    let start = if kind == "eroded_badlands" { h.max(v15 as i32 + 1) } else { h };
    let mut y = start;
    while y >= 0 {
        if kind == "eroded_badlands" {
            if states::is_air(p.get(x, y, z)) && y < v15 as i32 {
                p.set(x, y, z, db);
            }
        } else if count >= 15 {
            y -= 1;
            continue;
        }
        let s = p.get(x, y, z);
        if states::is_air(s) {
            run = -1;
        } else if states::block_of(s) == states::block_of(db) && states::block_of(s) == dbb {
            if run == -1 {
                was_top = false;
                if depth <= 0 {
                    t17 = 0;
                    u21 = db;
                } else if y >= sea - 4 && y <= sea + 1 {
                    t17 = white;
                    u21 = under;
                }
                if y < sea && states::is_air(t17) {
                    t17 = df;
                }
                run = depth + 0.max(y - sea);
                match kind {
                    "wooded_badlands" => {
                        if y < sea - 1 {
                            p.set(x, y, z, u21);
                            if u21 == white {
                                p.set(x, y, z, orange);
                            }
                        } else if y > 86 + depth * 2 {
                            p.set(x, y, z, if cosp { st("coarse_dirt") } else { st("grass_block") });
                        } else if y <= sea + 3 + depth {
                            p.set(x, y, z, top);
                            was_top = true;
                        } else {
                            let v = if !(64..=127).contains(&y) {
                                orange
                            } else if cosp {
                                terracotta
                            } else {
                                band(bl, x, y, z)
                            };
                            p.set(x, y, z, v);
                        }
                    }
                    "eroded_badlands" => {
                        if y >= sea - 1 {
                            if y > sea + 3 + depth {
                                let v = if !(64..=127).contains(&y) {
                                    orange
                                } else if cosp {
                                    terracotta
                                } else {
                                    band(bl, x, y, z)
                                };
                                p.set(x, y, z, v);
                            } else {
                                p.set(x, y, z, top);
                                was_top = true;
                            }
                        } else {
                            p.set(x, y, z, u21);
                            if is_terracotta_color(u21) {
                                p.set(x, y, z, orange);
                            }
                        }
                    }
                    _ => {
                        if y >= sea - 1 {
                            if y <= sea + 3 + depth {
                                p.set(x, y, z, top);
                                was_top = true;
                            } else {
                                let v = if !(64..=127).contains(&y) {
                                    orange
                                } else if cosp {
                                    terracotta
                                } else {
                                    band(bl, x, y, z)
                                };
                                p.set(x, y, z, v);
                            }
                        } else {
                            p.set(x, y, z, u21);
                            if is_terracotta_color(u21) {
                                p.set(x, y, z, orange);
                            }
                        }
                    }
                }
            } else if run > 0 {
                run -= 1;
                if was_top {
                    p.set(x, y, z, orange);
                } else {
                    p.set(x, y, z, band(bl, x, y, z));
                }
            }
            if kind != "eroded_badlands" {
                count += 1;
            }
        }
        y -= 1;
    }
}

#[allow(clippy::too_many_arguments)]
fn nether(n: &Perlin, r: &mut WRand, p: &mut Proto, b: &Biome, x: i32, z: i32, noise: f64, db: S, df: S, sea: i32) {
    let gravel = st("gravel");
    let soul = st("soul_sand");
    let v20 = n.noise3(x as f64 * 0.03125, z as f64 * 0.03125, 0.0) * 75.0 + r.next_double() > 0.0;
    let v21 = n.noise3(x as f64 * 0.03125, 109.0, z as f64 * 0.03125) * 75.0 + r.next_double() > 0.0;
    let depth = (noise / 3.0 + 3.0 + r.next_double() * 0.25) as i32;
    let mut run = -1;
    let mut t25 = b.top;
    let mut u26 = b.under;
    let dbb = states::block_of(db);
    for y in (0..=127).rev() {
        let s = p.get(x, y, z);
        if states::is_air(s) {
            run = -1;
        } else if states::block_of(s) == dbb {
            if run == -1 {
                let mut flag = false;
                if depth <= 0 {
                    flag = true;
                    u26 = b.under;
                } else if y >= sea - 4 && y <= sea + 1 {
                    t25 = b.top;
                    u26 = b.under;
                    if v21 {
                        t25 = gravel;
                        u26 = b.under;
                    }
                    if v20 {
                        t25 = soul;
                        u26 = soul;
                    }
                }
                if y < sea && flag {
                    t25 = df;
                }
                run = depth;
                if y >= sea - 1 {
                    p.set(x, y, z, t25);
                } else {
                    p.set(x, y, z, u26);
                }
            } else if run > 0 {
                run -= 1;
                p.set(x, y, z, u26);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn nether_forest(n: &Perlin, r: &mut WRand, p: &mut Proto, b: &Biome, x: i32, z: i32, noise: f64, db: S, df: S, sea: i32) {
    let v18 = n.noise3(x as f64 * 0.1, sea as f64, z as f64 * 0.1);
    let v20 = v18 > 0.15 + r.next_double() * 0.35;
    let v21 = n.noise3(x as f64 * 0.1, 109.0, z as f64 * 0.1);
    let v23 = v21 > 0.25 + r.next_double() * 0.9;
    let depth = (noise / 3.0 + 3.0 + r.next_double() * 0.25) as i32;
    let mut run = -1;
    let mut u27 = b.under;
    let dbb = states::block_of(db);
    for y in (0..=127).rev() {
        let mut t29 = b.top;
        let s = p.get(x, y, z);
        if states::is_air(s) {
            run = -1;
        } else if states::block_of(s) == dbb {
            if run == -1 {
                let mut flag = false;
                if depth <= 0 {
                    flag = true;
                    u27 = b.under;
                }
                if v20 {
                    t29 = b.under;
                } else if v23 {
                    t29 = b.underwater;
                }
                if y < sea && flag {
                    t29 = df;
                }
                run = depth;
                if y >= sea - 1 {
                    p.set(x, y, z, t29);
                } else {
                    p.set(x, y, z, u27);
                }
            } else if run > 0 {
                run -= 1;
                p.set(x, y, z, u27);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn nether_capped(c: &Capped, pattern_block: S, r: &mut WRand, p: &mut Proto, x: i32, z: i32, noise: f64, db: S, df: S, sea: i32) {
    let v15 = sea + 1;
    let d18 = (noise / 3.0 + 3.0 + r.next_double() * 0.25) as i32;
    let d19 = (noise / 3.0 + 3.0 + r.next_double() * 0.25) as i32;
    let v22 = c.pattern.noise3(x as f64 * 0.03125, 109.0, z as f64 * 0.03125) * 75.0 + r.next_double() > 0.0;
    // 정품: ImmutableMap 차례에서 잡음 값 가장 큰 것 (같으면 앞)
    let pick = |l: &[(S, Perlin)]| -> S {
        let mut best = l[0].0;
        let mut bv = f64::NEG_INFINITY;
        for (s, n) in l {
            let v = n.noise3(x as f64, sea as f64, z as f64);
            if v > bv {
                bv = v;
                best = *s;
            }
        }
        best
    };
    let ceil = pick(&c.ceiling);
    let floor = pick(&c.floor);
    let dbb = states::block_of(db);
    let mut above = p.get(x, 128, z);
    for y in (0..=127).rev() {
        let cur = p.get(x, y, z);
        if states::block_of(above) == dbb && (states::is_air(cur) || cur == df) {
            let mut yy = y;
            for _ in 0..d18 {
                yy += 1;
                if states::block_of(p.get(x, yy, z)) != dbb {
                    break;
                }
                p.set(x, yy, z, ceil);
            }
        }
        if (states::is_air(above) || above == df) && states::block_of(cur) == dbb {
            let mut yy = y;
            let mut k = 0;
            while k < d19 && states::block_of(p.get(x, yy, z)) == dbb {
                if v22 && y >= v15 - 4 && y <= v15 + 1 {
                    p.set(x, yy, z, pattern_block);
                } else {
                    p.set(x, yy, z, floor);
                }
                yy -= 1;
                k += 1;
            }
        }
        above = cur;
    }
}
