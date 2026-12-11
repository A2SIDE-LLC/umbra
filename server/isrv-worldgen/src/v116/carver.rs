//! 1.16.5 동굴·협곡 — 정품 cig WorldCarver · cia CaveWorldCarver · chy CanyonWorldCarver · cic NetherWorldCarver ·
//! cif UnderwaterCaveWorldCarver · cie UnderwaterCanyonWorldCarver, ChunkGenerator.applyCarvers.
//! 숫자·float/double 섞임·난수 차례 정품 그대로.

use super::biomes;
use super::noise::{floor, WRand};
use super::source::Source;
use super::states::{self, c, S};
use super::terrain::Proto;
use crate::mathh::{cos, sin};
use std::f64::consts::PI;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Cave,
    NetherCave,
    Canyon,
    UnderwaterCanyon,
    UnderwaterCave,
}

impl Kind {
    pub fn by_name(n: &str) -> Option<Kind> {
        Some(match n {
            "cave" => Kind::Cave,
            "nether_cave" => Kind::NetherCave,
            "canyon" => Kind::Canyon,
            "underwater_canyon" => Kind::UnderwaterCanyon,
            "underwater_cave" => Kind::UnderwaterCave,
            _ => return None,
        })
    }
    /// cig.l genHeight
    fn height(self) -> i32 {
        if self == Kind::NetherCave {
            128
        } else {
            256
        }
    }
    fn canyon(self) -> bool {
        matches!(self, Kind::Canyon | Kind::UnderwaterCanyon)
    }
    fn underwater(self) -> bool {
        matches!(self, Kind::UnderwaterCanyon | Kind::UnderwaterCave)
    }
}

const BASE: &[&str] = &[
    "stone", "granite", "diorite", "andesite", "dirt", "coarse_dirt", "podzol", "grass_block", "terracotta", "white_terracotta", "orange_terracotta",
    "magenta_terracotta", "light_blue_terracotta", "yellow_terracotta", "lime_terracotta", "pink_terracotta", "gray_terracotta", "light_gray_terracotta",
    "cyan_terracotta", "purple_terracotta", "blue_terracotta", "brown_terracotta", "green_terracotta", "red_terracotta", "black_terracotta", "sandstone",
    "red_sandstone", "mycelium", "snow",
];

struct Sets {
    /// 종류별 바꿀 수 있는 블록 (블록 번호 → bool)
    rep: [Vec<bool>; 5],
    grass: u16,
    mycelium: u16,
    dirt: u16,
    sand: u16,
    gravel: u16,
}

fn sets() -> &'static Sets {
    static T: OnceLock<Sets> = OnceLock::new();
    T.get_or_init(|| {
        let n = super::states_gen::BLOCKS.len();
        let mk = |names: &[&str]| {
            let mut v = vec![false; n];
            for nm in names {
                if let Some(i) = states::block_index(nm) {
                    v[i as usize] = true;
                }
            }
            v
        };
        let mut cave: Vec<&str> = BASE.to_vec();
        cave.push("packed_ice");
        let nether = ["stone", "granite", "diorite", "andesite", "dirt", "coarse_dirt", "podzol", "grass_block", "netherrack", "soul_sand", "soul_soil", "crimson_nylium", "warped_nylium", "nether_wart_block", "warped_wart_block", "basalt", "blackstone"];
        let mut uw_canyon: Vec<&str> = BASE.to_vec();
        uw_canyon.extend(["sand", "gravel", "water", "lava", "obsidian", "air", "cave_air"]);
        let mut uw_cave = uw_canyon.clone();
        uw_cave.push("packed_ice");
        let bi = |s: &str| states::block_index(s).unwrap();
        Sets {
            // 차례 = Kind 차례
            rep: [mk(&cave), mk(&nether), mk(&cave), mk(&uw_canyon), mk(&uw_cave)],
            grass: bi("grass_block"),
            mycelium: bi("mycelium"),
            dirt: bi("dirt"),
            sand: bi("sand"),
            gravel: bi("gravel"),
        }
    })
}

/// 원천 유체 (FluidState.getType 이 WATER / LAVA — 흐르는 물은 FLOWING_WATER 라 다름)
fn source_fluid(s: S) -> u32 {
    if states::fluid_source(s) {
        states::fluid(s)
    } else {
        0
    }
}

pub struct Carver<'a> {
    kind: Kind,
    p: &'a mut Proto,
    src: &'a mut Source,
    hashed_seed: i64,
    sea: i32,
    step: usize,
    /// chy.m (협곡 층별 폭)
    rs: [f32; 1024],
}

impl<'a> Carver<'a> {
    fn rep(&self, s: S) -> bool {
        sets().rep[self.kind as usize][states::block_of(s) as usize]
    }

    /// cig.a(ceh, ceh) canReplaceBlock
    fn can_replace(&self, s: S, above: S) -> bool {
        let b = states::block_of(s);
        self.rep(s) || ((b == sets().sand || b == sets().gravel) && !states::is_water(above))
    }

    /// cig.a(...) hasWater — 가장자리 칸만 훑는다
    fn has_water(&self, cx: i32, cz: i32, x0: i32, x1: i32, y0: i32, y1: i32, z0: i32, z1: i32) -> bool {
        if self.kind.underwater() {
            return false;
        }
        let nether = self.kind == Kind::NetherCave;
        for x in x0..x1 {
            for z in z0..z1 {
                let mut y = y0 - 1;
                while y <= y1 + 1 {
                    let f = source_fluid(self.p.get(x + cx * 16, y, z + cz * 16));
                    if f == 1 || (nether && f == 2) {
                        return true;
                    }
                    if y != y1 + 1 && !(x == x0 || x == x1 - 1 || z == z0 || z == z1 - 1) {
                        y = y1;
                    }
                    y += 1;
                }
            }
        }
        false
    }

    /// cig.a(int,int,double,double,int,int,float) canReach
    fn can_reach(cx: i32, cz: i32, x: f64, z: f64, i: i32, n: i32, th: f32) -> bool {
        let dx = x - (cx * 16 + 8) as f64;
        let dz = z - (cz * 16 + 8) as f64;
        let dy = (n - i) as f64;
        let r = (th + 2.0 + 16.0) as f64;
        dx * dx + dz * dz - dy * dy <= r * r
    }

    /// 건너뛸 칸 (cia: 바닥 −0.7 · 구 / chy: 층별 폭 타원)
    fn skip(&self, dx: f64, dy: f64, dz: f64, y: i32) -> bool {
        if self.kind.canyon() {
            (dx * dx + dz * dz) * self.rs[(y - 1) as usize] as f64 + dy * dy / 6.0 >= 1.0
        } else {
            dy <= -0.7 || dx * dx + dy * dy + dz * dz >= 1.0
        }
    }

    /// cig.a(cfw, …, long seed, sea, cx, cz, x, y, z, hr, vr, mask) carveSphere
    fn sphere(&mut self, seed: i64, cx: i32, cz: i32, x: f64, y: f64, z: f64, hr: f64, vr: f64) -> bool {
        let mut rnd = WRand::new(seed.wrapping_add(cx as i64).wrapping_add(cz as i64));
        let ccx = (cx * 16 + 8) as f64;
        let ccz = (cz * 16 + 8) as f64;
        if x < ccx - 16.0 - hr * 2.0 || z < ccz - 16.0 - hr * 2.0 || x > ccx + 16.0 + hr * 2.0 || z > ccz + 16.0 + hr * 2.0 {
            return false;
        }
        let x0 = (floor(x - hr) - cx * 16 - 1).max(0);
        let x1 = (floor(x + hr) - cx * 16 + 1).min(16);
        let y0 = (floor(y - vr) - 1).max(1);
        let y1 = (floor(y + vr) + 1).min(self.kind.height() - 8);
        let z0 = (floor(z - hr) - cz * 16 - 1).max(0);
        let z1 = (floor(z + hr) - cz * 16 + 1).min(16);
        if self.has_water(cx, cz, x0, x1, y0, y1, z0, z1) {
            return false;
        }
        let mut any = false;
        for lx in x0..x1 {
            let wx = lx + cx * 16;
            let dx = (wx as f64 + 0.5 - x) / hr;
            for lz in z0..z1 {
                let wz = lz + cz * 16;
                let dz = (wz as f64 + 0.5 - z) / hr;
                if dx * dx + dz * dz >= 1.0 {
                    continue;
                }
                let mut grass = false;
                let mut yy = y1;
                while yy > y0 {
                    let dy = (yy as f64 - 0.5 - y) / vr;
                    if !self.skip(dx, dy, dz, yy) {
                        any |= self.carve_block(&mut rnd, cx, cz, wx, wz, lx, yy, lz, &mut grass);
                    }
                    yy -= 1;
                }
            }
        }
        any
    }

    /// cig/cic/cif carveBlock
    #[allow(clippy::too_many_arguments)]
    fn carve_block(&mut self, rnd: &mut WRand, _cx: i32, _cz: i32, wx: i32, wz: i32, lx: i32, y: i32, lz: i32, grass: &mut bool) -> bool {
        let cm = c();
        if self.kind.underwater() {
            // cif.a(static)
            if y >= self.sea {
                return false;
            }
            if self.p.mask_get(self.step, lx, y, lz) {
                return false;
            }
            self.p.mask_set(self.step, lx, y, lz);
            let s = self.p.get(wx, y, wz);
            if !self.rep(s) {
                return false;
            }
            if y == 10 {
                let f = rnd.next_float();
                if (f as f64) < 0.25 {
                    self.p.set(wx, y, wz, cm.magma);
                } else {
                    self.p.set(wx, y, wz, cm.obsidian);
                }
                return true;
            }
            if y < 10 {
                self.p.set(wx, y, wz, cm.lava);
                return false;
            }
            // 둘레 네 칸 중 청크 밖·공기가 있으면 물 + 예약 틱 (예약 틱은 서버가 안 받음 — 미확인)
            self.p.set(wx, y, wz, cm.water);
            return true;
        }
        if self.p.mask_get(self.step, lx, y, lz) {
            return false;
        }
        self.p.mask_set(self.step, lx, y, lz);
        let s = self.p.get(wx, y, wz);
        if self.kind == Kind::NetherCave {
            if self.rep(s) {
                self.p.set(wx, y, wz, if y <= 31 { cm.lava } else { cm.cave_air });
                return true;
            }
            return false;
        }
        let above = self.p.get(wx, y + 1, wz);
        let b = states::block_of(s);
        if b == sets().grass || b == sets().mycelium {
            *grass = true;
        }
        if !self.can_replace(s, above) {
            return false;
        }
        if y < 11 {
            self.p.set(wx, y, wz, cm.lava);
        } else {
            self.p.set(wx, y, wz, cm.cave_air);
            if *grass && states::block_of(self.p.get(wx, y - 1, wz)) == sets().dirt {
                let bid = self.src.block_biome(self.hashed_seed, wx, y, wz);
                let top = biomes::get(bid).top;
                self.p.set(wx, y - 1, wz, top);
            }
        }
        true
    }

    /// cia.a(... float thickness, double yScale) carveRoom
    fn room(&mut self, seed: i64, cx: i32, cz: i32, x: f64, y: f64, z: f64, th: f32, ys: f64) {
        let hr = 1.5 + (sin((PI / 2.0) as f32) * th) as f64;
        let vr = hr * ys;
        self.sphere(seed, cx, cz, x + 1.0, y, z, hr, vr);
    }

    /// cia.a(...) carveTunnel
    #[allow(clippy::too_many_arguments)]
    fn tunnel(&mut self, seed: i64, cx: i32, cz: i32, mut x: f64, mut y: f64, mut z: f64, th: f32, mut yaw: f32, mut pitch: f32, start: i32, n: i32, ys: f64) {
        let mut r = WRand::new(seed);
        let branch = r.next_int(n / 2) + n / 4;
        let steep = r.next_int(6) == 0;
        let mut dyaw = 0.0f32;
        let mut dpitch = 0.0f32;
        for i in start..n {
            let hr = 1.5 + (sin(std::f32::consts::PI * i as f32 / n as f32) * th) as f64;
            let vr = hr * ys;
            let cp = cos(pitch);
            x += (cos(yaw) * cp) as f64;
            y += sin(pitch) as f64;
            z += (sin(yaw) * cp) as f64;
            pitch *= if steep { 0.92 } else { 0.7 };
            pitch += dpitch * 0.1;
            yaw += dyaw * 0.1;
            dpitch *= 0.9;
            dyaw *= 0.75;
            dpitch += (r.next_float() - r.next_float()) * r.next_float() * 2.0;
            dyaw += (r.next_float() - r.next_float()) * r.next_float() * 4.0;
            if i == branch && th > 1.0 {
                let s1 = r.next_long();
                let t1 = r.next_float() * 0.5 + 0.5;
                self.tunnel(s1, cx, cz, x, y, z, t1, yaw - (PI / 2.0) as f32, pitch / 3.0, i, n, 1.0);
                let s2 = r.next_long();
                let t2 = r.next_float() * 0.5 + 0.5;
                self.tunnel(s2, cx, cz, x, y, z, t2, yaw + (PI / 2.0) as f32, pitch / 3.0, i, n, 1.0);
                return;
            }
            if r.next_int(4) != 0 {
                if !Self::can_reach(cx, cz, x, z, i, n, th) {
                    return;
                }
                self.sphere(seed, cx, cz, x, y, z, hr, vr);
            }
        }
    }

    /// chy.a(...) 협곡 몸통
    #[allow(clippy::too_many_arguments)]
    fn canyon_body(&mut self, seed: i64, cx: i32, cz: i32, mut x: f64, mut y: f64, mut z: f64, th: f32, mut yaw: f32, mut pitch: f32, start: i32, n: i32, ys: f64) {
        let mut r = WRand::new(seed);
        let mut f = 1.0f32;
        for i in 0..256 {
            if i == 0 || r.next_int(3) == 0 {
                f = 1.0 + r.next_float() * r.next_float();
            }
            self.rs[i] = f * f;
        }
        let mut dyaw = 0.0f32;
        let mut dpitch = 0.0f32;
        for i in start..n {
            let mut hr = 1.5 + (sin(i as f32 * std::f32::consts::PI / n as f32) * th) as f64;
            let mut vr = hr * ys;
            hr *= r.next_float() as f64 * 0.25 + 0.75;
            vr *= r.next_float() as f64 * 0.25 + 0.75;
            let cp = cos(pitch);
            let sp = sin(pitch);
            x += (cos(yaw) * cp) as f64;
            y += sp as f64;
            z += (sin(yaw) * cp) as f64;
            pitch *= 0.7;
            pitch += dpitch * 0.05;
            yaw += dyaw * 0.05;
            dpitch *= 0.8;
            dyaw *= 0.5;
            dpitch += (r.next_float() - r.next_float()) * r.next_float() * 2.0;
            dyaw += (r.next_float() - r.next_float()) * r.next_float() * 4.0;
            if r.next_int(4) != 0 {
                if !Self::can_reach(cx, cz, x, z, i, n, th) {
                    return;
                }
                self.sphere(seed, cx, cz, x, y, z, hr, vr);
            }
        }
    }

    /// cia/chy.a(cfw, fn, random, sea, startX, startZ, chunkX, chunkZ, mask, cfg) carve
    fn carve(&mut self, r: &mut WRand, sx: i32, sz: i32, cx: i32, cz: i32) {
        let n = (4 * 2 - 1) * 16;
        if self.kind.canyon() {
            let x = (sx * 16 + r.next_int(16)) as f64;
            let y0 = r.next_int(40) + 8;
            let y = (r.next_int(y0) + 20) as f64;
            let z = (sz * 16 + r.next_int(16)) as f64;
            let yaw = r.next_float() * (PI * 2.0) as f32;
            let pitch = (r.next_float() - 0.5) * 2.0 / 8.0;
            let th = (r.next_float() * 2.0 + r.next_float()) * 2.0;
            let len = n - r.next_int(n / 4);
            let s = r.next_long();
            self.canyon_body(s, cx, cz, x, y, z, th, yaw, pitch, 0, len, 3.0);
            return;
        }
        let nether = self.kind == Kind::NetherCave;
        let bound = if nether { 10 } else { 15 };
        let c0 = r.next_int(bound) + 1;
        let c1 = r.next_int(c0) + 1;
        let count = r.next_int(c1);
        let ys = if nether { 5.0 } else { 1.0 };
        for _ in 0..count {
            let x = (sx * 16 + r.next_int(16)) as f64;
            let y = if nether { r.next_int(self.kind.height()) } else {
                let y0 = r.next_int(120) + 8;
                r.next_int(y0)
            } as f64;
            let z = (sz * 16 + r.next_int(16)) as f64;
            let mut tunnels = 1;
            if r.next_int(4) == 0 {
                let th = 1.0 + r.next_float() * 6.0;
                let s = r.next_long();
                self.room(s, cx, cz, x, y, z, th, 0.5);
                tunnels += r.next_int(4);
            }
            for _ in 0..tunnels {
                let yaw = r.next_float() * (PI * 2.0) as f32;
                let pitch = (r.next_float() - 0.5) / 4.0;
                let th = if nether {
                    (r.next_float() * 2.0 + r.next_float()) * 2.0
                } else {
                    let mut t = r.next_float() * 2.0 + r.next_float();
                    if r.next_int(10) == 0 {
                        t *= r.next_float() * r.next_float() * 3.0 + 1.0;
                    }
                    t
                };
                let len = n - r.next_int(n / 4);
                let s = r.next_long();
                self.tunnel(s, cx, cz, x, y, z, th, yaw, pitch, 0, len, ys);
            }
        }
    }
}

/// ChunkGenerator.applyCarvers — step 0 공기 · 1 액체. 바이옴은 이 청크 (cx<<2, 0, cz<<2) 의 잡음 바이옴.
pub fn apply(p: &mut Proto, src: &mut Source, hashed_seed: i64, seed: i64, sea: i32, step: usize) {
    let (cx, cz) = (p.cx, p.cz);
    let b = biomes::get(src.noise_biome(cx << 2, 0, cz << 2));
    let list = if step == 0 { &b.carvers_air } else { &b.carvers_liquid };
    if list.is_empty() {
        return;
    }
    let kinds: Vec<(Option<Kind>, f32)> = list.iter().map(|(n, pr)| (Kind::by_name(n), *pr)).collect();
    let mut r = WRand::new(0);
    for sx in cx - 8..=cx + 8 {
        for sz in cz - 8..=cz + 8 {
            for (j, (k, prob)) in kinds.iter().enumerate() {
                r.set_large_feature_seed(seed.wrapping_add(j as i64), sx, sz);
                // cia/chy.a(Random, int, int, cmk) isStartChunk
                if r.next_float() <= *prob {
                    if let Some(kind) = k {
                        let mut cv = Carver { kind: *kind, p: &mut *p, src: &mut *src, hashed_seed, sea, step, rs: [0.0; 1024] };
                        cv.carve(&mut r, sx, sz, cx, cz);
                    }
                }
            }
        }
    }
}
