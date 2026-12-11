//! 엔드 — 정품 aob ChunkProviderEnd · aew BiomeEndDecorator · apq WorldGenSpikes
//!
//! 지형(섬)은 시드로 정해진다. 흑요석 기둥(apq)은 정품이 `world.rand`(시드와 무관한 세계 Random)로 놓아
//! 정품끼리도 시드가 같아도 다르다 — 여기서는 청크 좌표로 심은 Random 을 쓴다 (docs/lanes/rs-dim.md).
//! 표면 단계(aob.a(ans))는 돌(afi.b)만 바꾸는데 엔드에는 돌이 없어 아무것도 안 한다 (정품 그대로 생략).
//!
//! ---- fix12s-content ---- 1.12.2 갈래 ([`End::new_v112`], 정품 1.12.2 azf ChunkGeneratorEnd):
//! - 섬 높이 azf.a(int×4) — 가운데 섬 + 64칸(4096) 밖 바깥 섬 (bct 심플렉스 < −0.9). 생성자 난수 순서 i16·j16·k8·c10·d16·bct.
//! - 장식 azf.b(int,int): 기둥은 aoi(BiomeEndDecorator) — 세계 시드로 섞은 10개(bas.a, 반지름 2+n/3·높이 76+3n, 1·2 는 철창)를
//!   시작 청크에서 bas 로 짓는다 (시드만으로 정해져 정품과 같은 자리). 드래곤은 장식이 아니라 싸움 관리자(ayr)가 세운다.
//! - 바깥 섬: 작은 섬 azs (1/14, 섬 높이 < −20), 코러스 apj.a(…, 8) (높이 > 40 이면 0..4번), 끝 관문 azr (1/700, ExactTeleport → (100,50,0)).
//!   이 셋은 생성기 난수 azf.h 를 쓰는데 정품은 provideChunk 가 마지막으로 심은 값 그대로라(장식 순서에 따름) 정품끼리도 다를 수 있다 —
//!   여기서는 그 청크 자신의 provideChunk 씨앗(x·341873128712 + z·132897987541)으로 둔다.

use crate::blocks::*;
use crate::mathh::{clamp_d, sqrt_f};
use crate::noise::{Octaves, Simplex};
use crate::primer::Primer;
use crate::rand::JavaRandom;
use crate::WorldAccess;

/// 장식이 만든 엔티티 (서버 본체가 세운다)
#[derive(Clone, Debug, PartialEq)]
pub enum Spawn {
    /// uf EntityEnderCrystal (x, y, z, yaw)
    Crystal(f64, f64, f64, f32),
    /// ug EntityDragon (청크 0,0 장식 때 (0,128,0))
    Dragon(f64, f64, f64, f32),
    /// ---- fix12s-struct ---- 엔드 도시가 세운 엔티티 (셜커·겉날개 액자)
    Entity(crate::structure::endcity::EntSpawn),
}

pub struct End {
    pub seed: i64,
    i: Octaves,
    j: Octaves,
    k: Octaves,
    m: Vec<f64>,
    c: Vec<f64>,
    d: Vec<f64>,
    e: Vec<f64>,
    /// populate 가 세운 엔티티 — 본체가 가져간다
    pub spawned: Vec<Spawn>,
    /// ---- fix12s-content ---- 1.12.2 생성기 (azf) — 바깥 섬 심플렉스 bct
    v112: Option<Simplex>,
    /// ---- fix12s-struct ---- 1.12 엔드 도시 시작점 맵 (bbh — 지형용·장식용 생성기가 나눠 가진다)
    pub cities: Option<std::sync::Arc<std::sync::Mutex<crate::structure::endcity::EndCities>>>,
}

/// ---- fix12s-content ---- bas.a EndSpike (가운데 x·z, 반지름, 꼭대기 높이, 철창)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spike {
    pub x: i32,
    pub z: i32,
    pub r: i32,
    pub h: i32,
    pub guarded: bool,
}

impl Spike {
    /// bas.a.a(et): 이 청크(블록 좌표 청크 원점)에서 짓나
    pub fn starts_in(&self, bx: i32, bz: i32) -> bool {
        bx == ((self.x - self.r) & -16) && bz == ((self.z - self.r) & -16)
    }
}

/// java.util.Collections.shuffle(List, Random) — RandomAccess 갈래: i = n..2 에서 swap(i−1, nextInt(i))
fn java_shuffle<T>(v: &mut [T], r: &mut JavaRandom) {
    let n = v.len();
    let mut i = n;
    while i > 1 {
        let j = r.next_int_n(i as i32) as usize;
        v.swap(i - 1, j);
        i -= 1;
    }
}

/// aoi.a(amu) getSpikesForWorld: Random(세계 시드).nextLong() & 0xFFFF 로 0..9 를 섞고 고리 42칸에 둔다
pub fn spikes(seed: i64) -> [Spike; 10] {
    let key = JavaRandom::new(seed).next_long() & 65535;
    let mut order: Vec<i32> = (0..10).collect();
    java_shuffle(&mut order, &mut JavaRandom::new(key));
    let mut out = [Spike { x: 0, z: 0, r: 0, h: 0, guarded: false }; 10];
    for (i, o) in out.iter_mut().enumerate() {
        let a = 2.0 * (-std::f64::consts::PI + (std::f64::consts::PI / 10.0) * i as f64);
        let n = order[i];
        *o = Spike { x: (42.0 * a.cos()) as i32, z: (42.0 * a.sin()) as i32, r: 2 + n / 3, h: 76 + n * 3, guarded: n == 1 || n == 2 };
    }
    out
}

impl End {
    pub fn new(seed: i64) -> End {
        let mut h = JavaRandom::new(seed);
        let i = Octaves::new(&mut h, 16);
        let j = Octaves::new(&mut h, 16);
        let k = Octaves::new(&mut h, 8);
        End { seed, i, j, k, m: Vec::new(), c: Vec::new(), d: Vec::new(), e: Vec::new(), spawned: Vec::new(), v112: None, cities: None }
    }

    /// ---- fix12s-content ---- 1.12.2 azf 생성자: Random(시드) 에서 i·j(16)·k(8)·c(10)·d(16) 다음 bct
    pub fn new_v112(seed: i64) -> End {
        let mut h = JavaRandom::new(seed);
        let i = Octaves::new(&mut h, 16);
        let j = Octaves::new(&mut h, 16);
        let k = Octaves::new(&mut h, 8);
        let _c = Octaves::new(&mut h, 10);
        let _d = Octaves::new(&mut h, 16);
        let p = Simplex::new(&mut h);
        End { seed, i, j, k, m: Vec::new(), c: Vec::new(), d: Vec::new(), e: Vec::new(), spawned: Vec::new(), v112: Some(p), cities: Some(Default::default()) }
    }

    pub fn is_v112(&self) -> bool {
        self.v112.is_some()
    }

    /// azf.a(int,int,int,int) getIslandHeightValue — 청크 (cx,cz) 안 (a,b) 반 청크 칸의 섬 높이
    pub fn island_height(&self, cx: i32, cz: i32, a: i32, b: i32) -> f32 {
        let mut f = (cx * 2 + a) as f32;
        let mut f1 = (cz * 2 + b) as f32;
        let mut f2 = (100.0f32 - sqrt_f(f * f + f1 * f1) * 8.0).clamp(-100.0, 80.0);
        let Some(p) = &self.v112 else { return f2 };
        for i in -12..=12 {
            for j in -12..=12 {
                let k = (cx + i) as i64;
                let l = (cz + j) as i64;
                if k * k + l * l > 4096 && p.value(k as f64, l as f64) < (-0.9f32) as f64 {
                    let f3 = ((k as f32).abs() * 3439.0 + (l as f32).abs() * 147.0) % 13.0 + 9.0;
                    f = (a - i * 2) as f32;
                    f1 = (b - j * 2) as f32;
                    let f4 = (100.0f32 - sqrt_f(f * f + f1 * f1) * f3).clamp(-100.0, 80.0);
                    if f4 > f2 {
                        f2 = f4;
                    }
                }
            }
        }
        f2
    }

    /// azf.c(int,int) isIslandChunk — 엔드 도시 자리 검사
    pub fn is_island_chunk(&self, cx: i32, cz: i32) -> bool {
        (cx as i64) * (cx as i64) + (cz as i64) * (cz as i64) > 4096 && self.island_height(cx, cz, 1, 1) >= 0.0
    }

    /// aob.d(int,int) provideChunk (바이옴 전부 sky 9)
    pub fn provide(&mut self, cx: i32, cz: i32) -> Primer {
        let mut p = Primer::new();
        self.density(cx * 2, 0, cz * 2);
        let (ys, zs) = (33usize, 3usize);
        let m = &self.m;
        let at = |x: usize, z: usize, y: usize| m[(x * zs + z) * ys + y];
        for i in 0..2usize {
            for jj in 0..2usize {
                for k in 0..32usize {
                    let mut d1 = at(i, jj, k);
                    let mut d2 = at(i, jj + 1, k);
                    let mut d3 = at(i + 1, jj, k);
                    let mut d4 = at(i + 1, jj + 1, k);
                    let d5 = (at(i, jj, k + 1) - d1) * 0.25;
                    let d6 = (at(i, jj + 1, k + 1) - d2) * 0.25;
                    let d7 = (at(i + 1, jj, k + 1) - d3) * 0.25;
                    let d8 = (at(i + 1, jj + 1, k + 1) - d4) * 0.25;
                    for l in 0..4usize {
                        let mut d10 = d1;
                        let mut d11 = d2;
                        let d12 = (d3 - d1) * 0.125;
                        let d13 = (d4 - d2) * 0.125;
                        for mm in 0..8usize {
                            let mut d15 = d10;
                            let d16 = (d11 - d10) * 0.125;
                            for n in 0..8usize {
                                let s = if d15 > 0.0 { st(END_STONE, 0) } else { AIR };
                                p.set((mm + i * 8) as i32, (l + k * 4) as i32, (n + jj * 8) as i32, s);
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
        p
    }

    /// aob.a(double[], int×6) — 3×33×3 밀도
    fn density(&mut self, x: i32, y: i32, z: i32) {
        let (xs, ys, zs) = (3usize, 33usize, 3usize);
        let d0 = 684.412 * 2.0;
        let d1 = 684.412;
        self.k.generate(&mut self.c, x, y, z, xs, ys, zs, d0 / 80.0, d1 / 160.0, d0 / 80.0);
        self.i.generate(&mut self.d, x, y, z, xs, ys, zs, d0, d1, d0);
        self.j.generate(&mut self.e, x, y, z, xs, ys, zs, d0, d1, d0);
        self.m.clear();
        self.m.resize(xs * ys * zs, 0.0);
        let mut idx = 0;
        for a in 0..xs as i32 {
            for b in 0..zs as i32 {
                let f2 = if self.v112.is_some() {
                    // azf.a(☃/2, ☃/2, a, b) — 1.12 는 반 청크 칸 + 바깥 섬
                    self.island_height(x / 2, z / 2, a, b)
                } else {
                    let f = (a + x) as f32 / 1.0f32;
                    let f1 = (b + z) as f32 / 1.0f32;
                    let f2 = 100.0f32 - sqrt_f(f * f + f1 * f1) * 8.0;
                    f2.clamp(-100.0, 80.0)
                };
                for k in 0..ys as i32 {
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
                    d4 -= 8.0;
                    d4 += f2 as f64;
                    let i = 2;
                    if k > ys as i32 / 2 - i {
                        let t = ((k - (ys as i32 / 2 - i)) as f32 / 64.0f32) as f64;
                        let t = clamp_d(t, 0.0, 1.0);
                        d4 = d4 * (1.0 - t) + -3000.0 * t;
                    }
                    let v = 8;
                    if k < v {
                        let t = ((v - k) as f32 / (v as f32 - 1.0f32)) as f64;
                        d4 = d4 * (1.0 - t) + -30.0 * t;
                    }
                    self.m[idx] = d4;
                    idx += 1;
                }
            }
        }
    }

    /// aob.a(amv,int,int) populate → aew BiomeEndDecorator (기둥 1/5, 청크 0,0 이면 용)
    pub fn populate<W: WorldAccess>(&mut self, cx: i32, cz: i32, w: &mut W) {
        if self.v112.is_some() {
            return self.populate_v112(cx, cz, w);
        }
        // 정품: world.rand (시드 무관). 여기선 청크마다 재현되게 심는다
        let mut r = JavaRandom::new(self.seed ^ (cx as i64).wrapping_mul(341873128712) ^ (cz as i64).wrapping_mul(132897987541));
        let (bx, bz) = (cx * 16, cz * 16);
        if r.next_int_n(5) == 0 {
            let x = bx + r.next_int_n(16) + 8;
            let z = bz + r.next_int_n(16) + 8;
            let y = crate::feature::top_solid_or_liquid(w, x, z);
            spike(w, &mut r, x, y, z, &mut self.spawned);
        }
        if cx == 0 && cz == 0 {
            let yaw = r.next_float() * 360.0;
            self.spawned.push(Spawn::Dragon(0.0, 128.0, 0.0, yaw));
        }
    }
}

impl End {
    /// ---- fix12s-struct ---- azf.a(int,int) provideChunk 의 엔드 도시 generate (any.a: 둘레 ±8 청크) — 시작점 등록
    pub fn register_cities(&mut self, cx: i32, cz: i32) {
        let Some(c) = self.cities.clone() else { return };
        let mut g = c.lock().unwrap();
        let seed = self.seed;
        crate::structure::map_gen_base(seed, cx, cz, &mut |r, i, j| {
            g.recursive(r, seed, i, j, &mut |i, j| {
                // azf.c(int,int) isIslandChunk
                let d = (i as i64) * (i as i64) + (j as i64) * (j as i64);
                if d <= 4096 || self.island_height(i, j, 1, 1) < 0.0 {
                    return None;
                }
                // bbh.b: azf.a(x,z,ayw) setBlocksInChunk → ayw.a(x,z) findGroundBlockIdx
                let p = self.provide(i, j);
                let ground = |x: i32, z: i32| (0..256).rev().find(|&y| p.get(x, y, z) != AIR).unwrap_or(0);
                Some(crate::structure::endcity::height_for(i, j, &ground))
            })
        });
    }

    /// ---- fix12s-struct ---- /locate EndCity (azf.a → bbh.a → bbu.a(…, 20, 11, 10387313, 삼각, 100, false))
    pub fn locate_city(&mut self, x: i32, z: i32) -> Option<(i32, i32, i32)> {
        self.cities.as_ref()?;
        let seed = self.seed;
        crate::structure::locate_grid(seed, x, z, 20, 11, 10387313, true, &mut |i, j| {
            if !crate::structure::endcity::grid_pick(seed, i, j) {
                return false;
            }
            let d = (i as i64) * (i as i64) + (j as i64) * (j as i64);
            if d <= 4096 || self.island_height(i, j, 1, 1) < 0.0 {
                return false;
            }
            let p = self.provide(i, j);
            let ground = |x: i32, z: i32| (0..256).rev().find(|&y| p.get(x, y, z) != AIR).unwrap_or(0);
            crate::structure::endcity::height_for(i, j, &ground) >= 60
        })
    }

    /// ---- fix12s-content ---- azf.b(int,int) populate (1.12.2). 엔드 도시(bbh)는 아직 없음 — 미구현
    fn populate_v112<W: WorldAccess>(&mut self, cx: i32, cz: i32, w: &mut W) {
        let (bx, bz) = (cx * 16, cz * 16);
        // aoi.a(anh, amu, Random) — 장식기 난수는 world.rand (시드 무관). 수정 yaw 만 쓴다 → 청크로 심은 난수
        let mut wr = JavaRandom::new(self.seed ^ (cx as i64).wrapping_mul(341873128712) ^ (cz as i64).wrapping_mul(132897987541));
        for sp in spikes(self.seed) {
            if sp.starts_in(bx, bz) {
                spike12(w, &mut wr, &sp, &mut self.spawned);
            }
        }
        // azf.h — provideChunk 가 마지막으로 심은 상태 (위 모듈 설명) → 이 청크 씨앗
        let mut h = JavaRandom::new((cx as i64).wrapping_mul(341873128712).wrapping_add((cz as i64).wrapping_mul(132897987541)));
        // ---- fix12s-struct ---- azf.b: 장식보다 먼저 엔드 도시 generateStructure (같은 h)
        if let Some(c) = self.cities.clone() {
            let mut ents = Vec::new();
            c.lock().unwrap().populate(w, &mut h, cx, cz, &mut ents);
            self.spawned.extend(ents.into_iter().map(Spawn::Entity));
        }
        let dist = (cx as i64) * (cx as i64) + (cz as i64) * (cz as i64);
        if dist <= 4096 {
            return;
        }
        let f = self.island_height(cx, cz, 1, 1);
        if f < -20.0 && h.next_int_n(14) == 0 {
            let (x, y, z) = (h.next_int_n(16) + 8, 55 + h.next_int_n(16), h.next_int_n(16) + 8);
            end_island(w, &mut h, bx + x, y, bz + z);
            if h.next_int_n(4) == 0 {
                let (x, y, z) = (h.next_int_n(16) + 8, 55 + h.next_int_n(16), h.next_int_n(16) + 8);
                end_island(w, &mut h, bx + x, y, bz + z);
            }
        }
        if self.island_height(cx, cz, 1, 1) > 40.0 {
            let n = h.next_int_n(5);
            for _ in 0..n {
                let x = bx + h.next_int_n(16) + 8;
                let z = bz + h.next_int_n(16) + 8;
                let top = w.height(x, z);
                if top > 0 {
                    let y = top - 1;
                    if w.get_block(x, y + 1, z) == AIR && id_of(w.get_block(x, y, z)) == END_STONE {
                        chorus_plant(w, x, y + 1, z, &mut h, 8);
                    }
                }
            }
            if h.next_int_n(700) == 0 {
                let x = bx + h.next_int_n(16) + 8;
                let z = bz + h.next_int_n(16) + 8;
                let top = w.height(x, z);
                if top > 0 {
                    let y = top + 3 + h.next_int_n(7);
                    end_gateway(w, x, y, z);
                    // awf.b(et) — ExactTeleport, 나가는 곳 = WorldProviderEnd 스폰 (100,50,0)
                    w.set_tile(x, y, z, crate::structure::Tile::EndGateway { exit: Some((100, 50, 0)), exact: true, age: 0 });
                }
            }
        }
    }
}

/// 1.12 블록 번호
pub const CHORUS_PLANT: u16 = 199;
pub const CHORUS_FLOWER: u16 = 200;
pub const END_GATEWAY: u16 = 209;
const IRON_BARS: u16 = 101;

/// bas.b(amu, Random, et) — 1.9 흑요석 기둥 (가운데 x·z, 꼭대기 기반암, 그 위 수정; 철창 우리)
pub fn spike12<W: WorldAccess>(w: &mut W, r: &mut JavaRandom, s: &Spike, out: &mut Vec<Spawn>) {
    let rad = s.r;
    for x in s.x - rad..=s.x + rad {
        for z in s.z - rad..=s.z + rad {
            for y in 0..=s.h + 10 {
                let (dx, dz) = ((x - s.x) as f64, (z - s.z) as f64);
                if dx * dx + dz * dz <= (rad * rad + 1) as f64 && y < s.h {
                    w.set_block(x, y, z, st(OBSIDIAN, 0));
                } else if y > 65 {
                    w.set_block(x, y, z, AIR);
                }
            }
        }
    }
    if s.guarded {
        for dx in -2..=2i32 {
            for dz in -2..=2i32 {
                if dx.abs() == 2 || dz.abs() == 2 {
                    for k in 0..3 {
                        w.set_block(s.x + dx, s.h + k, s.z + dz, st(IRON_BARS, 0));
                    }
                }
                w.set_block(s.x + dx, s.h + 3, s.z + dz, st(IRON_BARS, 0));
            }
        }
    }
    let yaw = r.next_float() * 360.0;
    out.push(Spawn::Crystal((s.x as f32 + 0.5) as f64, (s.h + 1) as f64, (s.z as f32 + 0.5) as f64, yaw));
    w.set_block(s.x, s.h, s.z, st(BEDROCK, 0));
}

/// azs.b WorldGenEndIsland: 반지름 4..6 원판을 아래로 줄여 가며 (0.5..1.5 씩)
pub fn end_island<W: WorldAccess>(w: &mut W, r: &mut JavaRandom, x: i32, y: i32, z: i32) {
    let mut f = (r.next_int_n(3) + 4) as f32;
    let mut dy = 0;
    while f > 0.5 {
        for dx in crate::mathh::floor_f(-f)..=crate::mathh::ceil_f(f) {
            for dz in crate::mathh::floor_f(-f)..=crate::mathh::ceil_f(f) {
                if ((dx * dx + dz * dz) as f32) <= (f + 1.0) * (f + 1.0) {
                    w.set_block(x + dx, y + dy, z + dz, st(END_STONE, 0));
                }
            }
        }
        f = (f as f64 - (r.next_int_n(2) as f64 + 0.5)) as f32;
        dy -= 1;
    }
}

/// azr.b WorldGenEndGateway: 가운데 관문, 같은 높이 공기, 위아래 ±1 십자·±2 가운데 기반암
pub fn end_gateway<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) {
    for px in x - 1..=x + 1 {
        for py in y - 2..=y + 2 {
            for pz in z - 1..=z + 1 {
                let (sx, sy, sz) = (px == x, py == y, pz == z);
                let two = (py - y).abs() == 2;
                let s = if sx && sy && sz {
                    st(END_GATEWAY, 0)
                } else if sy {
                    AIR
                } else if two && sx && sz {
                    st(BEDROCK, 0)
                } else if (sx || sz) && !two {
                    st(BEDROCK, 0)
                } else {
                    AIR
                };
                w.set_block(px, py, pz, s);
            }
        }
    }
}

/// fa.c.a (HORIZONTAL) 순서 북·동·남·서 → (dx, dz)
const HORIZ: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// apj.a(amu, et, fa) areAllNeighborsEmpty: 빼는 면 말고 옆 네 칸이 다 공기
fn neighbors_empty<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32, except: Option<usize>) -> bool {
    for (k, (dx, dz)) in HORIZ.iter().enumerate() {
        if Some(k) != except && w.get_block(x + dx, y, z + dz) != AIR {
            return false;
        }
    }
    true
}

/// apj.a(amu, et, Random, int) generatePlant — 코러스 나무
pub fn chorus_plant<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32, r: &mut JavaRandom, max: i32) {
    w.set_block(x, y, z, st(CHORUS_PLANT, 0));
    chorus_grow(w, (x, y, z), r, (x, y, z), max, 0);
}

/// apj.a(amu, et, Random, et, int, int) growTreeRecursive
fn chorus_grow<W: WorldAccess>(w: &mut W, at: (i32, i32, i32), r: &mut JavaRandom, origin: (i32, i32, i32), max: i32, depth: i32) {
    let mut n = r.next_int_n(4) + 1;
    if depth == 0 {
        n += 1;
    }
    for j in 0..n {
        let p = (at.0, at.1 + j + 1, at.2);
        if !neighbors_empty(w, p.0, p.1, p.2, None) {
            return;
        }
        w.set_block(p.0, p.1, p.2, st(CHORUS_PLANT, 0));
    }
    let mut placed = false;
    if depth < 4 {
        let mut l = r.next_int_n(4);
        if depth == 0 {
            l += 1;
        }
        for _ in 0..l {
            let f = r.next_int_n(4) as usize;
            let (dx, dz) = HORIZ[f];
            let p = (at.0 + dx, at.1 + n, at.2 + dz);
            let opp = (f + 2) % 4;
            if (p.0 - origin.0).abs() < max
                && (p.2 - origin.2).abs() < max
                && w.get_block(p.0, p.1, p.2) == AIR
                && w.get_block(p.0, p.1 - 1, p.2) == AIR
                && neighbors_empty(w, p.0, p.1, p.2, Some(opp))
            {
                placed = true;
                w.set_block(p.0, p.1, p.2, st(CHORUS_PLANT, 0));
                chorus_grow(w, p, r, origin, max, depth + 1);
            }
        }
    }
    if !placed {
        w.set_block(at.0, at.1 + n, at.2, st(CHORUS_FLOWER, 5));
    }
}

/// apq WorldGenSpikes(end_stone)
fn spike<W: WorldAccess>(w: &mut W, r: &mut JavaRandom, x: i32, y: i32, z: i32, out: &mut Vec<Spawn>) -> bool {
    if mat_of(w.get_block(x, y, z)) != Mat::Air || id_of(w.get_block(x, y - 1, z)) != END_STONE {
        return false;
    }
    let h = r.next_int_n(32) + 6;
    let rad = r.next_int_n(4) + 1;
    for xx in x - rad..=x + rad {
        for zz in z - rad..=z + rad {
            let (dx, dz) = (xx - x, zz - z);
            if dx * dx + dz * dz <= rad * rad + 1 && id_of(w.get_block(xx, y - 1, zz)) != END_STONE {
                return false;
            }
        }
    }
    let mut yy = y;
    while yy < y + h && yy < 256 {
        for xx in x - rad..=x + rad {
            for zz in z - rad..=z + rad {
                let (dx, dz) = (xx - x, zz - z);
                if dx * dx + dz * dz <= rad * rad + 1 {
                    w.set_block(xx, yy, zz, st(OBSIDIAN, 0));
                }
            }
        }
        yy += 1;
    }
    let yaw = r.next_float() * 360.0;
    out.push(Spawn::Crystal(x as f64 + 0.5, (y + h) as f64, z as f64 + 0.5, yaw));
    w.set_block(x, y + h, z, st(BEDROCK, 0));
    true
}

#[cfg(test)]
mod v112_tests {
    use super::*;

    /// ---- fix12s-content ---- 정품 1.12.2 azf 지형·isIslandChunk·aoi 기둥과 같은가 (data/physref1122/endgen1122.txt, tools/dump/EndGen1122.java)
    #[test]
    fn end_v112_matches_vanilla() {
        let want = include_str!("../../../data/physref1122/endgen1122.txt");
        let mut seed = 0i64;
        let mut g = End::new_v112(0);
        let mut n = 0;
        for line in want.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            match f.first().copied() {
                Some("seed") => {
                    seed = f[1].parse().unwrap();
                    g = End::new_v112(seed);
                }
                Some("spike") => {
                    let i: usize = f[1].parse().unwrap();
                    let s = spikes(seed)[i];
                    let v: Vec<i32> = f[2..7].iter().map(|x| x.parse().unwrap()).collect();
                    assert_eq!((s.x, s.z, s.r, s.h, s.guarded as i32), (v[0], v[1], v[2], v[3], v[4]), "seed {seed} 기둥 {i}");
                    n += 1;
                }
                Some("chunk") => {
                    let (cx, cz): (i32, i32) = (f[1].parse().unwrap(), f[2].parse().unwrap());
                    let p = g.provide(cx, cz);
                    let mut h: u64 = 0xcbf29ce484222325;
                    let mut es = 0;
                    for y in 0..256 {
                        for z in 0..16 {
                            for x in 0..16 {
                                let v = p.get(x, y, z);
                                if id_of(v) == END_STONE {
                                    es += 1;
                                }
                                h ^= v as u64;
                                h = h.wrapping_mul(0x100000001b3);
                            }
                        }
                    }
                    assert_eq!((format!("{h:x}"), es), (f[3].to_string(), f[4].parse::<i32>().unwrap()), "seed {seed} 청크 {cx},{cz}");
                    assert_eq!(g.is_island_chunk(cx, cz) as i32, f[5].parse::<i32>().unwrap(), "seed {seed} 섬 청크 {cx},{cz}");
                    n += 1;
                }
                _ => {}
            }
        }
        assert_eq!(n, 60);
    }

    /// 1.8.9 생성기는 바깥 섬이 없다 (같은 시드 먼 청크 = 빈 청크)
    #[test]
    fn end_189_has_no_outer_islands() {
        let mut g = End::new(12345);
        let p = g.provide(-70, 10);
        assert!((0..256).all(|y| (0..16).all(|z| (0..16).all(|x| p.get(x, y, z) == AIR))));
    }
}
