//! 1.16.5 장식 자리 고르기 — 정품 levelgen.placement (cqc FeatureDecorator 와 그 아래).
//! 정품은 Stream 을 forEach 로 흘리므로 난수 차례가 「자리 하나 → 장식 하나 → 다음 자리」로 섞인다.
//! 여기서는 콜백으로 같은 차례를 지킨다: 정품이 Stream.of(…) 로 바로 만든 자리는 바로, mapToObj 람다 안에서
//! 뽑는 자리는 그 원소를 흘릴 때 뽑는다. 리스트로 모아 두는 것(fire · count_multilayer)은 모은 뒤 흘린다.

use super::biomes;
use super::json::J;
use super::states::{self, S};
use super::terrain::Hm;
use super::{Ctx, R};

pub type P = (i32, i32, i32);

/// afw UniformInt (정수 또는 {base, spread})
pub fn uniform(j: &J, r: &mut R) -> i32 {
    match j {
        J::Num(n) => *n as i32,
        _ => {
            let (b, s) = (j.get("base").i(), j.get("spread").i());
            if s == 0 {
                b
            } else {
                b + r.next_int(s + 1)
            }
        }
    }
}

/// cpo ConfiguredDecorator.getPositions
pub fn positions(c: &mut Ctx, r: &mut R, d: &J, pos: P, out: &mut dyn FnMut(&mut Ctx, &mut R, P)) {
    let cf = d.get("config");
    let (x, y, z) = pos;
    match d.get("type").id() {
        // cpt — outer 자리마다 inner
        "decorated" => {
            let inner = cf.get("inner");
            positions(c, r, cf.get("outer"), pos, &mut |c, r, p| positions(c, r, inner, p, out));
        }
        "nope" => out(c, r, pos),
        // cpm
        "chance" => {
            if r.next_float() < 1.0 / cf.get("chance").i() as f32 {
                out(c, r, pos);
            }
        }
        // cpp
        "count" => {
            let n = uniform(cf.get("count"), r);
            for _ in 0..n {
                out(c, r, pos);
            }
        }
        // cpq
        "count_noise" => {
            let v = biomes::data().info_noise.value(x as f64 / 200.0, z as f64 / 200.0, false);
            let n = if v < cf.get("noise_level").f() { cf.get("below_noise").i() } else { cf.get("above_noise").i() };
            for _ in 0..n {
                out(c, r, pos);
            }
        }
        // cqk
        "count_noise_biased" => {
            let f = cf.get("noise_factor").f();
            let v = biomes::data().info_noise.value(x as f64 / f, z as f64 / f, false);
            let n = ((v + cf.get("noise_offset").f()) * cf.get("noise_to_count_ratio").i() as f64).ceil() as i32;
            for _ in 0..n {
                out(c, r, pos);
            }
        }
        // cpr
        "count_extra" => {
            let n = cf.get("count").i() + if r.next_float() < cf.get("extra_chance").f() as f32 { cf.get("extra_count").i() } else { 0 };
            for _ in 0..n {
                out(c, r, pos);
            }
        }
        // cqq
        "square" => {
            let px = r.next_int(16) + x;
            let pz = r.next_int(16) + z;
            out(c, r, (px, y, pz));
        }
        // cpi 계열: heightmap(MOTION_BLOCKING) · top_solid_heightmap(OCEAN_FLOOR_WG) · heightmap_world_surface(WORLD_SURFACE_WG)
        "heightmap" | "top_solid_heightmap" | "heightmap_world_surface" => {
            let t = match d.get("type").id() {
                "heightmap" => Hm::MotionBlocking,
                "top_solid_heightmap" => Hm::OceanFloorWg,
                _ => Hm::WorldSurfaceWg,
            };
            let h = c.height(t, x, z);
            if h > 0 {
                out(c, r, (x, h, z));
            }
        }
        // cqg
        "heightmap_spread_double" => {
            let h = c.height(Hm::MotionBlocking, x, z);
            if h != 0 {
                let py = r.next_int(h * 2);
                out(c, r, (x, py, z));
            }
        }
        // cqn · cpj · cqs
        "range" => {
            let py = r.next_int(cf.get("maximum").i() - cf.get("top_offset").i()) + cf.get("bottom_offset").i();
            out(c, r, (x, py, z));
        }
        "range_biased" => {
            let b = cf.get("bottom_offset").i();
            let a = r.next_int(cf.get("maximum").i() - cf.get("top_offset").i()) + b;
            let py = r.next_int(a);
            out(c, r, (x, py, z));
        }
        "range_very_biased" => {
            let b = cf.get("bottom_offset").i();
            let a = r.next_int(cf.get("maximum").i() - cf.get("top_offset").i()) + b;
            let a2 = r.next_int(a) + b;
            let py = r.next_int(a2);
            out(c, r, (x, py, z));
        }
        // cpx
        "depth_average" => {
            let (base, spread) = (cf.get("baseline").i(), cf.get("spread").i());
            let py = r.next_int(spread) + r.next_int(spread) - spread + base;
            out(c, r, (x, py, z));
        }
        // cqp
        "spread_32_above" => {
            let py = r.next_int(y + 32);
            out(c, r, (x, py, z));
        }
        // cpk — 가운데 청크의 깎은 칸 (색인 차례, 한 칸마다 nextFloat)
        "carving_mask" => {
            let step = if cf.get("step").s() == "liquid" { 1 } else { 0 };
            let prob = cf.get("probability").f() as f32;
            let (bx, bz) = ((x >> 4) << 4, (z >> 4) << 4);
            let mask = c.reg.center().carve_mask[step].clone();
            let len = mask.iter().enumerate().rev().find(|(_, w)| **w != 0).map(|(i, w)| i * 64 + 64 - w.leading_zeros() as usize).unwrap_or(0);
            for i in 0..len {
                if mask[i >> 6] & (1 << (i & 63)) != 0 && r.next_float() < prob {
                    let i = i as i32;
                    out(c, r, (bx + (i & 15), i >> 8, bz + ((i >> 4) & 15)));
                }
            }
        }
        // cqu — 리스트로 모은다. 반복 조건의 난수를 매번 다시 뽑는다 (정품 그대로)
        "fire" => {
            let mut v = Vec::new();
            let mut k = 0;
            loop {
                let n = uniform(cf.get("count"), r);
                let l0 = r.next_int(n) + 1;
                let lim = r.next_int(l0) + 1;
                if k >= lim {
                    break;
                }
                let px = r.next_int(16) + x;
                let pz = r.next_int(16) + z;
                let py = r.next_int(120) + 4;
                v.push((px, py, pz));
                k += 1;
            }
            for p in v {
                out(c, r, p);
            }
        }
        // cqv
        "glowstone" => {
            let n = uniform(cf.get("count"), r);
            let n0 = r.next_int(n) + 1;
            let n = r.next_int(n0);
            for _ in 0..n {
                let px = r.next_int(16) + x;
                let pz = r.next_int(16) + z;
                let py = r.next_int(120) + 4;
                out(c, r, (px, py, pz));
            }
        }
        // cqw
        "magma" => {
            let py = c.sea() - 5 + r.next_int(10);
            out(c, r, (x, py, z));
        }
        // cpz
        "emerald_ore" => {
            let n = 3 + r.next_int(6);
            for _ in 0..n {
                let px = r.next_int(16) + x;
                let pz = r.next_int(16) + z;
                let py = r.next_int(28) + 4;
                out(c, r, (px, py, pz));
            }
        }
        // cqi
        "lava_lake" => {
            let ch = cf.get("chance").i();
            if r.next_int(ch / 10) == 0 {
                let px = r.next_int(16) + x;
                let pz = r.next_int(16) + z;
                let a = r.next_int(c.depth() - 8) + 8;
                let py = r.next_int(a);
                if py < c.sea() || r.next_int(ch / 8) == 0 {
                    out(c, r, (px, py, pz));
                }
            }
        }
        // cqj
        "water_lake" => {
            if r.next_int(cf.get("chance").i()) == 0 {
                let px = r.next_int(16) + x;
                let pz = r.next_int(16) + z;
                let py = r.next_int(c.depth());
                out(c, r, (px, py, pz));
            }
        }
        // cps — 원소마다 뽑는다
        "dark_oak_tree" => {
            for i in 0..16 {
                let (a, b) = (i / 4, i % 4);
                let px = a * 4 + 1 + r.next_int(3) + x;
                let pz = b * 4 + 1 + r.next_int(3) + z;
                let py = c.height(Hm::MotionBlocking, px, pz);
                out(c, r, (px, py, pz));
            }
        }
        // cqh
        "iceberg" => {
            let px = r.next_int(8) + 4 + x;
            let pz = r.next_int(8) + 4 + z;
            out(c, r, (px, y, pz));
        }
        // cqt — 층마다 리스트로 모은다 (count 는 반복 조건에서 매번 뽑음)
        "count_multilayer" => {
            let mut v = Vec::new();
            let mut layer = 0;
            loop {
                let mut found = false;
                let mut k = 0;
                loop {
                    let n = uniform(cf.get("count"), r);
                    if k >= n {
                        break;
                    }
                    let px = r.next_int(16) + x;
                    let pz = r.next_int(16) + z;
                    let h = c.height(Hm::MotionBlocking, px, pz);
                    let py = multilayer_y(c, px, h, pz, layer);
                    if py != i32::MAX {
                        v.push((px, py, pz));
                        found = true;
                    }
                    k += 1;
                }
                layer += 1;
                if !found {
                    break;
                }
            }
            for p in v {
                out(c, r, p);
            }
        }
        // 끝 차원 (이 레인 밖)
        _ => {}
    }
}

/// cqt.a(cpv, x, y, z, layer)
fn multilayer_y(c: &Ctx, x: i32, y: i32, z: i32, layer: i32) -> i32 {
    let empty = |s: S| states::is_air(s) || states::is(s, "water") || states::is(s, "lava");
    let mut n = 0;
    let mut prev = c.get(x, y, z);
    let mut yy = y;
    while yy >= 1 {
        let s = c.get(x, yy - 1, z);
        if !empty(s) && empty(prev) && !states::is(s, "bedrock") {
            if n == layer {
                return yy - 1 + 1;
            }
            n += 1;
        }
        prev = s;
        yy -= 1;
    }
    i32::MAX
}
