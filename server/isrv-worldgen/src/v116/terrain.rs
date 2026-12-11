//! 1.16.5 지형 — 정품 cho NoiseBasedChunkGenerator (fillFromNoise · buildSurfaceAndBedrock · setBedrock), cgp ProtoChunk 칸·높이표,
//! chn Heightmap (갱신 규칙 그대로).

use super::biomes;
use super::noise::{clamped_lerp, lerp, lerp3, Perlin, PerlinSimplex, WRand};
use super::source::Source;
use super::states::{self, c, S};
use super::surface;

/// 높이표 종류 (chn.a 차례)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hm {
    WorldSurfaceWg = 0,
    WorldSurface = 1,
    OceanFloorWg = 2,
    OceanFloor = 3,
    MotionBlocking = 4,
    MotionBlockingNoLeaves = 5,
}

impl Hm {
    pub fn test(self, s: S) -> bool {
        match self {
            Hm::WorldSurfaceWg | Hm::WorldSurface => !states::is_air(s),
            Hm::OceanFloorWg | Hm::OceanFloor => states::blocks_motion(s),
            Hm::MotionBlocking => states::blocks_motion(s) || states::fluid(s) != 0,
            Hm::MotionBlockingNoLeaves => (states::blocks_motion(s) || states::fluid(s) != 0) && !states::in_tag(s, "leaves") && !is_leaves_block(s),
        }
    }
    pub fn by_name(n: &str) -> Hm {
        match n {
            "WORLD_SURFACE_WG" => Hm::WorldSurfaceWg,
            "WORLD_SURFACE" => Hm::WorldSurface,
            "OCEAN_FLOOR_WG" => Hm::OceanFloorWg,
            "OCEAN_FLOOR" => Hm::OceanFloor,
            "MOTION_BLOCKING_NO_LEAVES" => Hm::MotionBlockingNoLeaves,
            _ => Hm::MotionBlocking,
        }
    }
}

/// bxx LeavesBlock 인스턴스 (MOTION_BLOCKING_NO_LEAVES) — 잎 블록 6종
fn is_leaves_block(s: S) -> bool {
    states::block_name(s).ends_with("_leaves")
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    /// 지형·표면·동굴까지 (≤ liquid_carvers)
    Proto,
    /// 장식 끝남 (features)
    Decorated,
}

/// cgp ProtoChunk 의 생성기 쪽
pub struct Proto {
    pub cx: i32,
    pub cz: i32,
    /// 1.16 상태, 색인 y<<8 | z<<4 | x
    pub blocks: Vec<S>,
    pub hm: [Option<Box<[i32; 256]>>; 6],
    pub status: Status,
    /// 동굴 깎은 칸 (air · liquid) — 색인 x | z<<4 | y<<8
    pub carve_mask: [Vec<u64>; 2],
    /// 블록 엔티티 (상자 등) — (x, y, z, NBT 대신 생성기 쪽 기록)
    pub tiles: Vec<super::Tile>,
    /// postprocessing 표시 칸 (세계 좌표)
    pub post: Vec<(i32, i32, i32)>,
    /// 해저 신전 엘더 가디언 초기 소환 자리
    pub elders: Vec<(i32, i32, i32)>,
    /// 마녀 오두막 마녀 초기 소환 자리
    pub huts: Vec<(i32, i32, i32)>,
    /// 구조물 초기 엔티티 (고양이·약탈자·주민·피글린 야수 등)
    pub entities: Vec<crate::structure::endcity::EntSpawn>,
}

impl Proto {
    pub fn new(cx: i32, cz: i32) -> Proto {
        Proto {
            cx,
            cz,
            blocks: vec![0; 65536],
            hm: Default::default(),
            status: Status::Proto,
            carve_mask: [vec![0; 1024], vec![0; 1024]],
            tiles: Vec::new(),
            post: Vec::new(),
            elders: Vec::new(),
            huts: Vec::new(),
            entities: Vec::new(),
        }
    }
    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> S {
        if !(0..256).contains(&y) {
            return 0;
        }
        self.blocks[((y as usize) << 8) | (((z & 15) as usize) << 4) | (x & 15) as usize]
    }
    /// cgp.setBlockState (높이표 갱신은 상태별 집합 — heightmapsAfter)
    pub fn set(&mut self, x: i32, y: i32, z: i32, s: S) -> S {
        if !(0..256).contains(&y) {
            return 0;
        }
        let (lx, lz) = (x & 15, z & 15);
        let i = ((y as usize) << 8) | ((lz as usize) << 4) | lx as usize;
        let old = self.blocks[i];
        if old == s {
            return old;
        }
        self.blocks[i] = s;
        let set: &[Hm] = match self.status {
            Status::Proto => &[Hm::OceanFloorWg, Hm::WorldSurfaceWg],
            Status::Decorated => &[Hm::OceanFloor, Hm::WorldSurface, Hm::MotionBlocking, Hm::MotionBlockingNoLeaves],
        };
        for &t in set {
            if self.hm[t as usize].is_none() {
                self.prime(&[t]);
            }
            self.hm_update(t, lx, y, lz, s);
        }
        old
    }
    /// 높이표 첫 빈 칸 (heightmap 값 = 맞는 가장 높은 칸 + 1), 없으면 만들기(prime)
    pub fn height(&mut self, t: Hm, x: i32, z: i32) -> i32 {
        if self.hm[t as usize].is_none() {
            self.prime(&[t]);
        }
        self.hm[t as usize].as_ref().unwrap()[((z & 15) * 16 + (x & 15)) as usize]
    }
    /// chn.a(cfw, Set) primeHeightmaps — 있던 표는 그대로 두고 맞는 칸만 덮어쓴다
    pub fn prime(&mut self, ts: &[Hm]) {
        for &t in ts {
            if self.hm[t as usize].is_none() {
                self.hm[t as usize] = Some(Box::new([0; 256]));
            }
        }
        for z in 0..16 {
            for x in 0..16 {
                let mut left: Vec<Hm> = ts.to_vec();
                for y in (0..256).rev() {
                    let s = self.get(x, y, z);
                    if s == 0 {
                        continue;
                    }
                    left.retain(|&t| {
                        if t.test(s) {
                            self.hm[t as usize].as_mut().unwrap()[(z * 16 + x) as usize] = y + 1;
                            false
                        } else {
                            true
                        }
                    });
                    if left.is_empty() {
                        break;
                    }
                }
            }
        }
    }
    /// chn.a(x, y, z, state) update
    fn hm_update(&mut self, t: Hm, x: i32, y: i32, z: i32, s: S) {
        let k = (z * 16 + x) as usize;
        let cur = self.hm[t as usize].as_ref().unwrap()[k];
        if y <= cur - 2 {
            return;
        }
        if t.test(s) {
            if y >= cur {
                self.hm[t as usize].as_mut().unwrap()[k] = y + 1;
            }
        } else if cur - 1 == y {
            for yy in (0..y).rev() {
                if t.test(self.get(x, yy, z)) {
                    self.hm[t as usize].as_mut().unwrap()[k] = yy + 1;
                    return;
                }
            }
            self.hm[t as usize].as_mut().unwrap()[k] = 0;
        }
    }
    pub fn mask_set(&mut self, step: usize, x: i32, y: i32, z: i32) {
        let i = (x & 15) as usize | ((z & 15) as usize) << 4 | (y as usize) << 8;
        self.carve_mask[step][i >> 6] |= 1 << (i & 63);
    }
    pub fn mask_get(&self, step: usize, x: i32, y: i32, z: i32) -> bool {
        let i = (x & 15) as usize | ((z & 15) as usize) << 4 | (y as usize) << 8;
        self.carve_mask[step][i >> 6] & (1 << (i & 63)) != 0
    }
}

/// chr NoiseSettings + chp NoiseGeneratorSettings 의 쓰는 값
#[derive(Clone)]
pub struct Settings {
    pub height: i32,
    pub xz_scale: f64,
    pub y_scale: f64,
    pub xz_factor: f64,
    pub y_factor: f64,
    pub top: (i32, i32, i32),
    pub bottom: (i32, i32, i32),
    pub size_h: i32,
    pub size_v: i32,
    pub density_factor: f64,
    pub density_offset: f64,
    pub simplex_surface: bool,
    pub random_density_offset: bool,
    pub amplified: bool,
    pub default_block: S,
    pub default_fluid: S,
    pub bedrock_roof: i32,
    pub bedrock_floor: i32,
    pub sea_level: i32,
}

impl Settings {
    pub fn load(name: &str) -> Settings {
        let n = biomes::data().root.get("noise").get(name);
        let ns = n.get("noise");
        let sl = |k: &str| {
            let s = ns.get(k);
            (s.get("target").i(), s.get("size").i(), s.get("offset").i())
        };
        let sm = ns.get("sampling");
        Settings {
            height: ns.get("height").i(),
            xz_scale: sm.get("xz_scale").f(),
            y_scale: sm.get("y_scale").f(),
            xz_factor: sm.get("xz_factor").f(),
            y_factor: sm.get("y_factor").f(),
            top: sl("top_slide"),
            bottom: sl("bottom_slide"),
            size_h: ns.get("size_horizontal").i(),
            size_v: ns.get("size_vertical").i(),
            density_factor: ns.get("density_factor").f(),
            density_offset: ns.get("density_offset").f(),
            simplex_surface: ns.get("simplex_surface_noise").b(),
            random_density_offset: ns.get("random_density_offset").b(),
            amplified: ns.get("amplified").b(),
            default_block: states::from_json(n.get("default_block")),
            default_fluid: states::from_json(n.get("default_fluid")),
            bedrock_roof: n.get("bedrock_roof_position").i(),
            bedrock_floor: n.get("bedrock_floor_position").i(),
            sea_level: n.get("sea_level").i(),
        }
    }
}

pub enum SurfaceNoise {
    Simplex(PerlinSimplex),
    Perlin(Perlin),
}

/// cho 의 잡음들
pub struct Terrain {
    pub seed: i64,
    pub set: Settings,
    pub cell_h: i32,
    pub cell_w: i32,
    pub count_x: i32,
    pub count_y: i32,
    min_limit: Perlin,
    max_limit: Perlin,
    main: Perlin,
    surface_noise: SurfaceNoise,
    depth: Perlin,
    pub source: Source,
    pub hashed_seed: i64,
    pub surf: surface::Builders,
}

static BIOME_WEIGHTS: std::sync::OnceLock<[f32; 25]> = std::sync::OnceLock::new();
fn biome_weights() -> &'static [f32; 25] {
    BIOME_WEIGHTS.get_or_init(|| {
        let mut w = [0f32; 25];
        for i in -2i32..=2 {
            for j in -2i32..=2 {
                w[(i + 2 + (j + 2) * 5) as usize] = 10.0 / ((i * i + j * j) as f32 + 0.2).sqrt();
            }
        }
        w
    })
}

impl Terrain {
    pub fn new(seed: i64, set: Settings, source: Source) -> Terrain {
        let cell_h = set.size_v * 4;
        let cell_w = set.size_h * 4;
        let count_x = 16 / cell_w;
        let count_y = set.height / cell_h;
        let mut r = WRand::new(seed);
        let min_limit = Perlin::range(&mut r, -15, 0);
        let max_limit = Perlin::range(&mut r, -15, 0);
        let main = Perlin::range(&mut r, -7, 0);
        let surface_noise = if set.simplex_surface { SurfaceNoise::Simplex(PerlinSimplex::range(&mut r, -3, 0)) } else { SurfaceNoise::Perlin(Perlin::range(&mut r, -3, 0)) };
        r.skip(2620);
        let depth = Perlin::range(&mut r, -15, 0);
        Terrain {
            seed,
            set,
            cell_h,
            cell_w,
            count_x,
            count_y,
            min_limit,
            max_limit,
            main,
            surface_noise,
            depth,
            source,
            hashed_seed: super::source::obfuscate_seed(seed),
            surf: surface::Builders::new(seed),
        }
    }

    /// cho.a(int,int,int,double×4) sampleAndClampNoise
    fn sample(&self, x: i32, y: i32, z: i32, xzs: f64, ys: f64, xzf: f64, yf: f64) -> f64 {
        let (mut a, mut b, mut m) = (0.0, 0.0, 0.0);
        let mut f = 1.0;
        for i in 0..16 {
            let wx = super::noise::wrap(x as f64 * xzs * f);
            let wy = super::noise::wrap(y as f64 * ys * f);
            let wz = super::noise::wrap(z as f64 * xzs * f);
            let yy = ys * f;
            if let Some(n) = self.min_limit.octave(i) {
                a += n.noise(wx, wy, wz, yy, y as f64 * yy) / f;
            }
            if let Some(n) = self.max_limit.octave(i) {
                b += n.noise(wx, wy, wz, yy, y as f64 * yy) / f;
            }
            if i < 8 {
                if let Some(n) = self.main.octave(i) {
                    m += n.noise(
                        super::noise::wrap(x as f64 * xzf * f),
                        super::noise::wrap(y as f64 * yf * f),
                        super::noise::wrap(z as f64 * xzf * f),
                        yf * f,
                        y as f64 * yf * f,
                    ) / f;
                }
            }
            f /= 2.0;
        }
        clamped_lerp(a / 512.0, b / 512.0, (m / 10.0 + 1.0) / 2.0)
    }

    /// cho.c(int,int) getRandomDensity
    fn random_density(&self, x: i32, z: i32) -> f64 {
        let v = self.depth.noise((x * 200) as f64, 10.0, (z * 200) as f64, 1.0, 0.0, true);
        let a = if v < 0.0 { -v * 0.3 } else { v };
        let b = a * 24.575625 - 2.0;
        if b < 0.0 { b * 0.009486607142857142 } else { b.min(1.0) * 0.006640625 }
    }

    /// cho.a(double[], int, int) fillNoiseColumn
    pub fn fill_column(&mut self, out: &mut [f64], x: i32, z: i32) {
        let sea = self.set.sea_level;
        let (v4, v6);
        {
            let (mut t, mut s, mut w) = (0f32, 0f32, 0f32);
            let center = biomes::get(self.source.noise_biome(x, sea, z)).depth;
            let weights = biome_weights();
            for i in -2..=2 {
                for j in -2..=2 {
                    let b = biomes::get(self.source.noise_biome(x + i, sea, z + j));
                    let (d, sc) = (b.depth, b.scale);
                    let (d2, s2) = if self.set.amplified && d > 0.0 { (1.0 + d * 2.0, 1.0 + sc * 4.0) } else { (d, sc) };
                    let k = if d > center { 0.5f32 } else { 1.0f32 };
                    let ww = k * weights[(i + 2 + (j + 2) * 5) as usize] / (d2 + 2.0);
                    t += s2 * ww;
                    s += d2 * ww;
                    w += ww;
                }
            }
            let dd = s / w;
            let ss = t / w;
            let d52 = (dd * 0.5 - 0.125) as f64;
            let d54 = (ss * 0.9 + 0.1) as f64;
            v4 = d52 * 0.265625;
            v6 = 96.0 / d54;
        }
        let st = &self.set;
        let xzs = 684.412 * st.xz_scale;
        let ys = 684.412 * st.y_scale;
        let xzf = xzs / st.xz_factor;
        let yf = ys / st.y_factor;
        let (tt, tsz, tof) = (st.top.0 as f64, st.top.1 as f64, st.top.2 as f64);
        let (bt, bsz, bof) = (st.bottom.0 as f64, st.bottom.1 as f64, st.bottom.2 as f64);
        let rd = if st.random_density_offset { self.random_density(x, z) } else { 0.0 };
        let (df, doff) = (st.density_factor, st.density_offset);
        let o = self.count_y;
        for y in 0..=o {
            let mut v = self.sample(x, y, z, xzs, ys, xzf, yf);
            let a = 1.0 - y as f64 * 2.0 / o as f64 + rd;
            let b = a * df + doff;
            let c = (b + v4) * v6;
            if c > 0.0 {
                v += c * 4.0;
            } else {
                v += c;
            }
            if tsz > 0.0 {
                v = clamped_lerp(tt, v, (o as f64 - y as f64 - tof) / tsz);
            }
            if bsz > 0.0 {
                v = clamped_lerp(bt, v, (y as f64 - bof) / bsz);
            }
            out[y as usize] = v;
        }
    }

    /// cho.a(double,int) generateBaseState
    fn base_state(&self, d: f64, y: i32) -> S {
        if d > 0.0 {
            self.set.default_block
        } else if y < self.set.sea_level {
            self.set.default_fluid
        } else {
            0
        }
    }

    /// cho.fillFromNoise (구조물 수염 Beardifier 는 `beard` 가 주는 값 — 없으면 0)
    pub fn fill(&mut self, p: &mut Proto, beard: &dyn Fn(i32, i32, i32) -> f64) {
        let (n, py, m, l) = (self.count_x, self.count_y, self.cell_w, self.cell_h);
        let pz = n;
        let (cx, cz) = (p.cx, p.cz);
        let (x0, z0) = (cx << 4, cz << 4);
        let mut a: Vec<Vec<f64>> = (0..=pz).map(|_| vec![0.0; (py + 1) as usize]).collect();
        let mut b: Vec<Vec<f64>> = (0..=pz).map(|_| vec![0.0; (py + 1) as usize]).collect();
        for k in 0..=pz {
            self.fill_column(&mut a[k as usize], cx * n, cz * pz + k);
        }
        for i in 0..n {
            for k in 0..=pz {
                self.fill_column(&mut b[k as usize], cx * n + i + 1, cz * pz + k);
            }
            for k in 0..pz {
                let (ku, ku1) = (k as usize, k as usize + 1);
                for j in (0..py).rev() {
                    let (ju, ju1) = (j as usize, j as usize + 1);
                    let (d22, d24, d26, d28) = (a[ku][ju], a[ku1][ju], b[ku][ju], b[ku1][ju]);
                    let (d30, d32, d34, d36) = (a[ku][ju1], a[ku1][ju1], b[ku][ju1], b[ku1][ju1]);
                    for yy in (0..l).rev() {
                        let y = j * l + yy;
                        let t = yy as f64 / l as f64;
                        let e44 = lerp(t, d22, d30);
                        let e46 = lerp(t, d26, d34);
                        let e48 = lerp(t, d24, d32);
                        let e50 = lerp(t, d28, d36);
                        for xx in 0..m {
                            let wx = x0 + i * m + xx;
                            let tx = xx as f64 / m as f64;
                            let f57 = lerp(tx, e44, e46);
                            let f59 = lerp(tx, e48, e50);
                            for zz in 0..m {
                                let wz = z0 + k * m + zz;
                                let tz = zz as f64 / m as f64;
                                let d66 = lerp(tz, f57, f59);
                                let mut d68 = (d66 / 200.0).clamp(-1.0, 1.0);
                                d68 = d68 / 2.0 - d68 * d68 * d68 / 24.0;
                                d68 += beard(wx, y, wz);
                                let s = self.base_state(d68, y);
                                if s != 0 {
                                    p.blocks[((y as usize) << 8) | (((wz & 15) as usize) << 4) | (wx & 15) as usize] = s;
                                }
                            }
                        }
                    }
                }
            }
            std::mem::swap(&mut a, &mut b);
        }
        p.prime(&[Hm::OceanFloorWg, Hm::WorldSurfaceWg]);
    }

    /// 높이 한 줄 (cho.a(int,int,…,Predicate) iterateNoiseColumn) — 구조물 배치(getBaseHeight)·스폰용
    pub fn base_height(&mut self, x: i32, z: i32, t: Hm) -> i32 {
        let m = self.cell_w;
        let (cx, cz) = (x.div_euclid(m), z.div_euclid(m));
        let (fx, fz) = (x.rem_euclid(m) as f64 / m as f64, z.rem_euclid(m) as f64 / m as f64);
        let o = self.count_y as usize;
        let mut cols = [vec![0.0; o + 1], vec![0.0; o + 1], vec![0.0; o + 1], vec![0.0; o + 1]];
        for (i, (ax, az)) in [(0, 0), (0, 1), (1, 0), (1, 1)].iter().enumerate() {
            let mut c = vec![0.0; o + 1];
            self.fill_column(&mut c, cx + ax, cz + az);
            cols[i] = c;
        }
        let l = self.cell_h;
        for j in (0..o).rev() {
            for yy in (0..l).rev() {
                let t3 = yy as f64 / l as f64;
                let d = lerp3(t3, fx, fz, cols[0][j], cols[0][j + 1], cols[2][j], cols[2][j + 1], cols[1][j], cols[1][j + 1], cols[3][j], cols[3][j + 1]);
                let y = j as i32 * l + yy;
                let s = self.base_state(d, y);
                if t.test(s) {
                    return y + 1;
                }
            }
        }
        0
    }

    /// cho.a(int,int) getBaseColumn — 잡음만의 블록 한 줄 (y 0..noiseSizeY*cellHeight, 그 위는 공기)
    pub fn base_column(&mut self, x: i32, z: i32) -> Vec<S> {
        let m = self.cell_w;
        let (cx, cz) = (x.div_euclid(m), z.div_euclid(m));
        let (fx, fz) = (x.rem_euclid(m) as f64 / m as f64, z.rem_euclid(m) as f64 / m as f64);
        let o = self.count_y as usize;
        let mut cols = [vec![0.0; o + 1], vec![0.0; o + 1], vec![0.0; o + 1], vec![0.0; o + 1]];
        for (i, (ax, az)) in [(0, 0), (0, 1), (1, 0), (1, 1)].iter().enumerate() {
            let mut c = vec![0.0; o + 1];
            self.fill_column(&mut c, cx + ax, cz + az);
            cols[i] = c;
        }
        let l = self.cell_h;
        let mut out = vec![0 as S; o * l as usize];
        for j in (0..o).rev() {
            for yy in (0..l).rev() {
                let t3 = yy as f64 / l as f64;
                let d = lerp3(t3, fx, fz, cols[0][j], cols[0][j + 1], cols[2][j], cols[2][j + 1], cols[1][j], cols[1][j + 1], cols[3][j], cols[3][j + 1]);
                let y = j as i32 * l + yy;
                out[y as usize] = self.base_state(d, y);
            }
        }
        out
    }

    /// cho.buildSurfaceAndBedrock
    pub fn surface(&mut self, p: &mut Proto) {
        let (cx, cz) = (p.cx, p.cz);
        let mut r = WRand::new(0);
        r.set_base_chunk_seed(cx, cz);
        let (x0, z0) = (cx << 4, cz << 4);
        for lx in 0..16 {
            for lz in 0..16 {
                let (x, z) = (x0 + lx, z0 + lz);
                let h = p.height(Hm::WorldSurfaceWg, lx, lz) - 1 + 1;
                let noise = match &self.surface_noise {
                    SurfaceNoise::Simplex(s) => s.surface(x as f64 * 0.0625, z as f64 * 0.0625),
                    SurfaceNoise::Perlin(s) => s.surface(x as f64 * 0.0625, z as f64 * 0.0625, 0.0625, lx as f64 * 0.0625),
                } * 15.0;
                let bid = self.source.block_biome(self.hashed_seed, x, h, z);
                let b = biomes::get(bid);
                let (db, df, sl) = (self.set.default_block, self.set.default_fluid, self.set.sea_level);
                surface::apply(self, &mut r, p, b, x, z, h, noise, db, df, sl);
            }
        }
        self.bedrock(p, &mut r);
    }

    /// cho.a(cfw, Random) setBedrock
    fn bedrock(&self, p: &mut Proto, r: &mut WRand) {
        let floor = self.set.bedrock_floor;
        let roof = self.set.height - 1 - self.set.bedrock_roof;
        let do_roof = roof + 4 >= 0 && roof < self.set.height;
        let do_floor = floor + 4 >= 0 && floor < self.set.height;
        if !(do_roof || do_floor) {
            return;
        }
        let br = c().bedrock;
        for z in 0..16 {
            for x in 0..16 {
                if do_roof {
                    for i in 0..5 {
                        if i <= r.next_int(5) {
                            p.set(x, roof - i, z, br);
                        }
                    }
                }
                if do_floor {
                    for i in (0..=4).rev() {
                        if i <= r.next_int(5) {
                            p.set(x, floor + i, z, br);
                        }
                    }
                }
            }
        }
    }
}
