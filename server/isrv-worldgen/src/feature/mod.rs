//! 장식 기능 (정품 aot 하위 클래스들). 모두 `WorldAccess` 위에서 정품과 같은 순서로 rand 를 소비한다.
//!
//! 좌표는 월드 좌표. 함수 이름 옆 괄호는 디컴파일 클래스 이름.

pub mod dungeon;
pub mod tree;

use crate::blocks::*;
use crate::mathh::{cos, sin, floor_d};
use crate::rand::JavaRandom;
use crate::WorldAccess;

pub type R = JavaRandom;

/// 수평 방향 (Plane.HORIZONTAL 순서 N,E,S,W)
pub const HORIZ: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
/// HORIZ 각 방향의 horizontal index (S0 W1 N2 E3)
pub const HORIZ_INDEX: [u16; 4] = [2, 3, 0, 1];

/// 덩굴 메타 비트
pub const VINE_SOUTH: u16 = 1;
pub const VINE_WEST: u16 = 2;
pub const VINE_NORTH: u16 = 4;
pub const VINE_EAST: u16 = 8;

#[inline]
pub fn get<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) -> u16 {
    w.get_block(x, y, z)
}
#[inline]
pub fn mat<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) -> Mat {
    mat_of(w.get_block(x, y, z))
}
#[inline]
pub fn is_air<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) -> bool {
    mat(w, x, y, z) == Mat::Air
}
#[inline]
pub fn bid<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) -> u16 {
    id_of(w.get_block(x, y, z))
}

/// World.getTopSolidOrLiquidBlock 의 y (그 칸은 비어 있고 아래가 움직임을 막는 비-잎 블록)
pub fn top_solid_or_liquid<W: WorldAccess>(w: &mut W, x: i32, z: i32) -> i32 {
    let mut y = 256;
    while y >= 0 {
        let m = mat(w, x, y - 1, z);
        if m.blocks_movement() && m != Mat::Leaves {
            break;
        }
        y -= 1;
    }
    y
}

/// Chunk.getPrecipitationHeight (막는 블록·액체 바로 위, 없으면 -1)
pub fn precip_height<W: WorldAccess>(w: &mut W, x: i32, z: i32) -> i32 {
    let mut y = 255;
    while y > 0 {
        let m = mat(w, x, y, z);
        if m.blocks_movement() || m.is_liquid() {
            return y + 1;
        }
        y -= 1;
    }
    -1
}

/// 하늘빛 근사 — 정품 generateSkylightMap 처럼 위에서 곧장 내려오며 불투명도를 뺀다 (옆 번짐 무시).
pub fn sky_light<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) -> i32 {
    let h = w.height(x, z);
    if y >= h {
        return 15;
    }
    let mut k = 15;
    let mut yy = h - 1;
    while yy >= y {
        let mut o = opacity(w.get_block(x, yy, z)) as i32;
        if o == 0 && k != 15 {
            o = 1;
        }
        k -= o;
        if k <= 0 {
            return 0;
        }
        yy -= 1;
    }
    k
}

/// 바이옴 온도로 얼음/눈 판정 (World.canBlockFreeze(pos,false) — 블록빛은 0 으로 본다)
pub fn can_freeze<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) -> bool {
    let b = crate::biome::get_or_ocean(w.biome(x, z) as i32);
    if b.float_temp(x, y, z) > 0.15 {
        return false;
    }
    if !(0..256).contains(&y) {
        return false;
    }
    let s = w.get_block(x, y, z);
    (id_of(s) == WATER || id_of(s) == FLOWING_WATER) && meta_of(s) == 0
}

/// World.canSnowAt(pos, true)
pub fn can_snow<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) -> bool {
    let b = crate::biome::get_or_ocean(w.biome(x, z) as i32);
    if b.float_temp(x, y, z) > 0.15 {
        return false;
    }
    if !(0..256).contains(&y) {
        return false;
    }
    if !is_air(w, x, y, z) {
        return false;
    }
    // BlockSnow.canPlaceBlockAt
    let below = w.get_block(x, y - 1, z);
    let bi = id_of(below);
    if bi == ICE || bi == PACKED_ICE {
        return false;
    }
    if mat_of(below) == Mat::Leaves {
        return true;
    }
    if bi == SNOW_LAYER && meta_of(below) >= 6 {
        return true;
    }
    is_opaque_cube(below) && mat_of(below).blocks_movement()
}

// ---------------------------------------------------------------- 광석·원반

/// WorldGenMinable (apj). `target` 은 바꿀 수 있는 블록 id (기본 돌)
pub fn minable<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, state: u16, size: i32, target: u16) {
    let f = r.next_float() * std::f32::consts::PI;
    let sz = size as f32;
    let x0 = (x + 8) as f64 + (sin(f) * sz / 8.0) as f64;
    let x1 = (x + 8) as f64 - (sin(f) * sz / 8.0) as f64;
    let z0 = (z + 8) as f64 + (cos(f) * sz / 8.0) as f64;
    let z1 = (z + 8) as f64 - (cos(f) * sz / 8.0) as f64;
    let y0 = (y + r.next_int_n(3) - 2) as f64;
    let y1 = (y + r.next_int_n(3) - 2) as f64;
    for i in 0..size {
        let t = i as f32 / sz;
        let cx = x0 + (x1 - x0) * t as f64;
        let cy = y0 + (y1 - y0) * t as f64;
        let cz = z0 + (z1 - z0) * t as f64;
        let d = r.next_double() * size as f64 / 16.0;
        let rh = ((sin(std::f32::consts::PI * t) + 1.0) as f64) * d + 1.0;
        let rv = ((sin(std::f32::consts::PI * t) + 1.0) as f64) * d + 1.0;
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
                            if dx * dx + dy * dy + dz * dz < 1.0 && bid(w, xx, yy, zz) == target {
                                w.set_block(xx, yy, zz, state);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// ---- 버전 사슬 ---- 1.7.10 WorldGenMinable (ase.a(ahb,Random,int,int,int)). 1.8 apj 와 다른 점:
/// 마디를 `0..=size` 로 하나 더 돌고(nextDouble 하나 더), 중심은 double `(x1-x0)*i/size`, 굵기 사인은 float `i*PI/size`.
/// 정품 1.7 광맥 크기는 1.8 보다 1 작다(aia: 흙·자갈 32, 석탄 16, 철·금 8, 레드스톤·다이아 7, 청금 6 / aid 좀벌레 8).
pub fn minable17<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, state: u16, size: i32, target: u16) {
    let f = r.next_float() * std::f32::consts::PI;
    let sz = size as f32;
    let x0 = (x + 8) as f64 + (sin(f) * sz / 8.0) as f64;
    let x1 = (x + 8) as f64 - (sin(f) * sz / 8.0) as f64;
    let z0 = (z + 8) as f64 + (cos(f) * sz / 8.0) as f64;
    let z1 = (z + 8) as f64 - (cos(f) * sz / 8.0) as f64;
    let y0 = (y + r.next_int_n(3) - 2) as f64;
    let y1 = (y + r.next_int_n(3) - 2) as f64;
    for i in 0..=size {
        let cx = x0 + (x1 - x0) * i as f64 / size as f64;
        let cy = y0 + (y1 - y0) * i as f64 / size as f64;
        let cz = z0 + (z1 - z0) * i as f64 / size as f64;
        let d = r.next_double() * size as f64 / 16.0;
        let s = sin(i as f32 * std::f32::consts::PI / sz);
        let rh = ((s + 1.0) as f64) * d + 1.0;
        let rv = ((s + 1.0) as f64) * d + 1.0;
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
                            if dx * dx + dy * dy + dz * dz < 1.0 && bid(w, xx, yy, zz) == target {
                                w.set_block(xx, yy, zz, state);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// 물속 원반 (apo: 모래·자갈 — 흙/풀을 바꿈, 높이 ±2)
pub fn sand_disk<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, block: u16, radius: i32) -> bool {
    if mat(w, x, y, z) != Mat::Water {
        return false;
    }
    let rr = r.next_int_n(radius - 2) + 2;
    for xx in x - rr..=x + rr {
        for zz in z - rr..=z + rr {
            let (dx, dz) = (xx - x, zz - z);
            if dx * dx + dz * dz <= rr * rr {
                for yy in y - 2..=y + 2 {
                    let b = bid(w, xx, yy, zz);
                    if b == DIRT || b == GRASS {
                        w.set_block(xx, yy, zz, st(block, 0));
                    }
                }
            }
        }
    }
    true
}

/// 점토 원반 (aop: 흙·점토를 점토로, 높이 ±1)
pub fn clay_disk<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, radius: i32) -> bool {
    if mat(w, x, y, z) != Mat::Water {
        return false;
    }
    let rr = r.next_int_n(radius - 2) + 2;
    for xx in x - rr..=x + rr {
        for zz in z - rr..=z + rr {
            let (dx, dz) = (xx - x, zz - z);
            if dx * dx + dz * dz <= rr * rr {
                for yy in y - 1..=y + 1 {
                    let b = bid(w, xx, yy, zz);
                    if b == DIRT || b == CLAY {
                        w.set_block(xx, yy, zz, st(CLAY, 0));
                    }
                }
            }
        }
    }
    true
}

// ---------------------------------------------------------------- 호수

/// WorldGenLakes (apc). `liquid` = WATER 또는 LAVA (정지)
pub fn lake<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, liquid: u16) -> bool {
    let (x, z) = (x - 8, z - 8);
    let mut y = y;
    while y > 5 && is_air(w, x, y, z) {
        y -= 1;
    }
    if y <= 4 {
        return false;
    }
    y -= 4;
    let mut sh = [false; 2048];
    let n = r.next_int_n(4) + 4;
    for _ in 0..n {
        let a = r.next_double() * 6.0 + 3.0;
        let b = r.next_double() * 4.0 + 2.0;
        let c = r.next_double() * 6.0 + 3.0;
        let d = r.next_double() * (16.0 - a - 2.0) + 1.0 + a / 2.0;
        let e = r.next_double() * (8.0 - b - 4.0) + 2.0 + b / 2.0;
        let f = r.next_double() * (16.0 - c - 2.0) + 1.0 + c / 2.0;
        for i in 1..15 {
            for j in 1..15 {
                for k in 1..7 {
                    let dx = (i as f64 - d) / (a / 2.0);
                    let dy = (k as f64 - e) / (b / 2.0);
                    let dz = (j as f64 - f) / (c / 2.0);
                    if dx * dx + dy * dy + dz * dz < 1.0 {
                        sh[((i * 16 + j) * 8 + k) as usize] = true;
                    }
                }
            }
        }
    }
    let at = |sh: &[bool; 2048], i: i32, j: i32, k: i32| sh[((i * 16 + j) * 8 + k) as usize];
    let edge = |sh: &[bool; 2048], i: i32, j: i32, k: i32| {
        !at(sh, i, j, k)
            && (i < 15 && at(sh, i + 1, j, k)
                || i > 0 && at(sh, i - 1, j, k)
                || j < 15 && at(sh, i, j + 1, k)
                || j > 0 && at(sh, i, j - 1, k)
                || k < 7 && at(sh, i, j, k + 1)
                || k > 0 && at(sh, i, j, k - 1))
    };
    let lmat = mat_of(st(liquid, 0));
    for i in 0..16 {
        for j in 0..16 {
            for k in 0..8 {
                if edge(&sh, i, j, k) {
                    let s = w.get_block(x + i, y + k, z + j);
                    let m = mat_of(s);
                    if k >= 4 && m.is_liquid() {
                        return false;
                    }
                    if k < 4 && !m.is_solid() && id_of(s) != liquid {
                        return false;
                    }
                }
            }
        }
    }
    for i in 0..16 {
        for j in 0..16 {
            for k in 0..8 {
                if at(&sh, i, j, k) {
                    w.set_block(x + i, y + k, z + j, if k >= 4 { AIR } else { st(liquid, 0) });
                }
            }
        }
    }
    for i in 0..16 {
        for j in 0..16 {
            for k in 4..8 {
                if at(&sh, i, j, k) && bid(w, x + i, y + k - 1, z + j) == DIRT && sky_light(w, x + i, y + k, z + j) > 0 {
                    let b = crate::biome::get_or_ocean(w.biome(x + i, z + j) as i32);
                    let top = if b.top == st(MYCELIUM, 0) { MYCELIUM } else { GRASS };
                    w.set_block(x + i, y + k - 1, z + j, st(top, 0));
                }
            }
        }
    }
    if lmat == Mat::Lava {
        for i in 0..16 {
            for j in 0..16 {
                for k in 0..8 {
                    if edge(&sh, i, j, k) && (k < 4 || r.next_int_n(2) != 0) && mat(w, x + i, y + k, z + j).is_solid() {
                        w.set_block(x + i, y + k, z + j, st(STONE, 0));
                    }
                }
            }
        }
    }
    if lmat == Mat::Water {
        for i in 0..16 {
            for j in 0..16 {
                if can_freeze(w, x + i, y + 4, z + j) {
                    w.set_block(x + i, y + 4, z + j, st(ICE, 0));
                }
            }
        }
    }
    true
}

// ---------------------------------------------------------------- 풀·꽃·식물

fn bush_soil(b: u16) -> bool {
    b == GRASS || b == DIRT || b == 60
}

/// 꽃 (aou) — state = 37/38 의 상태
pub fn flowers<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, state: u16) {
    for _ in 0..64 {
        let px = x + r.next_int_n(8) - r.next_int_n(8);
        let py = y + r.next_int_n(4) - r.next_int_n(4);
        let pz = z + r.next_int_n(8) - r.next_int_n(8);
        if is_air(w, px, py, pz) && py < 255 && bush_soil(bid(w, px, py - 1, pz)) {
            w.set_block(px, py, pz, state);
        }
    }
}

/// 버섯 (aom)
pub fn mushrooms<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, block: u16) {
    for _ in 0..64 {
        let px = x + r.next_int_n(8) - r.next_int_n(8);
        let py = y + r.next_int_n(4) - r.next_int_n(4);
        let pz = z + r.next_int_n(8) - r.next_int_n(8);
        if is_air(w, px, py, pz) && py < 255 && mushroom_can_stay(w, px, py, pz) {
            w.set_block(px, py, pz, st(block, 0));
        }
    }
}

fn mushroom_can_stay<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) -> bool {
    if !(0..256).contains(&y) {
        return false;
    }
    let below = w.get_block(x, y - 1, z);
    if id_of(below) == MYCELIUM {
        return true;
    }
    if id_of(below) == DIRT && meta_of(below) == 2 {
        return true;
    }
    sky_light(w, x, y, z) < 13 && is_full_block(below)
}

/// 키 큰 풀/고사리 (apu) — meta 1 풀, 2 고사리
pub fn tall_grass<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, meta: u16) {
    let mut y = y;
    loop {
        let m = mat(w, x, y, z);
        if !((m == Mat::Air || m == Mat::Leaves) && y > 0) {
            break;
        }
        y -= 1;
    }
    for _ in 0..128 {
        let px = x + r.next_int_n(8) - r.next_int_n(8);
        let py = y + r.next_int_n(4) - r.next_int_n(4);
        let pz = z + r.next_int_n(8) - r.next_int_n(8);
        if is_air(w, px, py, pz) && bush_soil(bid(w, px, py - 1, pz)) {
            w.set_block(px, py, pz, st(TALLGRASS, meta));
        }
    }
}

/// 죽은 덤불 (aoq)
pub fn dead_bush<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) {
    let mut y = y;
    loop {
        let m = mat(w, x, y, z);
        if !((m == Mat::Air || m == Mat::Leaves) && y > 0) {
            break;
        }
        y -= 1;
    }
    for _ in 0..4 {
        let px = x + r.next_int_n(8) - r.next_int_n(8);
        let py = y + r.next_int_n(4) - r.next_int_n(4);
        let pz = z + r.next_int_n(8) - r.next_int_n(8);
        if is_air(w, px, py, pz) {
            let b = bid(w, px, py - 1, pz);
            if b == SAND || b == HARDENED_CLAY || b == STAINED_HARDENED_CLAY || b == DIRT {
                w.set_block(px, py, pz, st(DEADBUSH, 0));
            }
        }
    }
}

/// 연잎 (apx)
pub fn waterlily<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) {
    for _ in 0..10 {
        let px = x + r.next_int_n(8) - r.next_int_n(8);
        let py = y + r.next_int_n(4) - r.next_int_n(4);
        let pz = z + r.next_int_n(8) - r.next_int_n(8);
        if is_air(w, px, py, pz) && mat(w, px, py, pz).is_replaceable() && bid(w, px, py - 1, pz) == WATER {
            w.set_block(px, py, pz, st(WATERLILY, 0));
        }
    }
}

/// 사탕수수 (apm)
pub fn reeds<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) {
    for _ in 0..20 {
        let px = x + r.next_int_n(4) - r.next_int_n(4);
        let pz = z + r.next_int_n(4) - r.next_int_n(4);
        if is_air(w, px, y, pz) {
            let by = y - 1;
            let water = HORIZ.iter().any(|&(dx, dz)| mat(w, px + dx, by, pz + dz) == Mat::Water);
            // 정품 순서: 서·동·북·남 — 결과는 같다
            if water {
                let a = r.next_int_n(3) + 1;
                let n = 2 + r.next_int_n(a);
                for k in 0..n {
                    if reeds_can_stay(w, px, y, pz) {
                        w.set_block(px, y + k, pz, st(REEDS, 0));
                    }
                }
            }
        }
    }
}

fn reeds_can_stay<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) -> bool {
    let b = bid(w, x, y - 1, z);
    if b == REEDS {
        return true;
    }
    if b != GRASS && b != DIRT && b != SAND {
        return false;
    }
    HORIZ.iter().any(|&(dx, dz)| mat(w, x + dx, y - 1, z + dz) == Mat::Water)
}

/// 선인장 (aon)
pub fn cactus<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) {
    for _ in 0..10 {
        let px = x + r.next_int_n(8) - r.next_int_n(8);
        let py = y + r.next_int_n(4) - r.next_int_n(4);
        let pz = z + r.next_int_n(8) - r.next_int_n(8);
        if is_air(w, px, py, pz) {
            let a = r.next_int_n(3) + 1;
            let n = 1 + r.next_int_n(a);
            for k in 0..n {
                if cactus_can_stay(w, px, py, pz) {
                    w.set_block(px, py + k, pz, st(CACTUS, 0));
                }
            }
        }
    }
}

fn cactus_can_stay<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) -> bool {
    for &(dx, dz) in &HORIZ {
        if mat(w, x + dx, y, z + dz).is_solid() {
            return false;
        }
    }
    let b = bid(w, x, y - 1, z);
    b == CACTUS || b == SAND
}

/// 호박 (apl)
pub fn pumpkins<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) {
    for _ in 0..64 {
        let px = x + r.next_int_n(8) - r.next_int_n(8);
        let py = y + r.next_int_n(4) - r.next_int_n(4);
        let pz = z + r.next_int_n(8) - r.next_int_n(8);
        if is_air(w, px, py, pz) && bid(w, px, py - 1, pz) == GRASS {
            // aiv.canPlaceBlockAt: 대체 가능 + 아래 윗면 단단 (풀이면 참)
            let f = r.next_int_n(4) as usize;
            w.set_block(px, py, pz, st(PUMPKIN, HORIZ_INDEX[f]));
        }
    }
}

/// 수박 (aph)
pub fn melons<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) {
    for _ in 0..64 {
        let px = x + r.next_int_n(8) - r.next_int_n(8);
        let py = y + r.next_int_n(4) - r.next_int_n(4);
        let pz = z + r.next_int_n(8) - r.next_int_n(8);
        if mat(w, px, py, pz).is_replaceable() && bid(w, px, py - 1, pz) == GRASS {
            w.set_block(px, py, pz, st(MELON_BLOCK, 0));
        }
    }
}

/// 이중 식물 (aos) — 하나라도 놓으면 true. meta 0 해바라기 1 라일락 2 큰풀 3 큰고사리 4 장미 5 모란
pub fn double_plant<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, ty: u16) -> bool {
    let mut any = false;
    for _ in 0..64 {
        let px = x + r.next_int_n(8) - r.next_int_n(8);
        let py = y + r.next_int_n(4) - r.next_int_n(4);
        let pz = z + r.next_int_n(8) - r.next_int_n(8);
        if is_air(w, px, py, pz) && py < 254 && bush_soil(bid(w, px, py - 1, pz)) && is_air(w, px, py + 1, pz) {
            w.set_block(px, py, pz, st(DOUBLE_PLANT, ty));
            w.set_block(px, py + 1, pz, st(DOUBLE_PLANT, 10));
            any = true;
        }
    }
    any
}

/// 샘 (apr) — 돌 속 한 칸 빈 곳에 흐르는 물/용암. 정품은 forceBlockUpdateTick 으로 바로 흘려 보낸다 (genworld).
pub fn liquid_spring<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32, flowing: u16) -> bool {
    if bid(w, x, y + 1, z) != STONE || bid(w, x, y - 1, z) != STONE {
        return false;
    }
    let here = w.get_block(x, y, z);
    if mat_of(here) != Mat::Air && id_of(here) != STONE {
        return false;
    }
    let mut stone = 0;
    let mut air = 0;
    for &(dx, dz) in &HORIZ {
        if bid(w, x + dx, y, z + dz) == STONE {
            stone += 1;
        }
        if is_air(w, x + dx, y, z + dz) {
            air += 1;
        }
    }
    if stone == 3 && air == 1 {
        w.set_block(x, y, z, st(flowing, 0));
        w.force_update_tick(x, y, z, flowing);
    }
    true
}

/// 덩굴 (apw) — 정품 1.8.9 는 y=128 에서 시작해 `while y < 128` 이라 아무것도 하지 않는다.
pub fn vines<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) {
    let (mut x, mut y, mut z) = (x, y, z);
    while y < 128 {
        if is_air(w, x, y, z) {
            for (i, &(dx, dz)) in HORIZ.iter().enumerate() {
                // canPlaceBlockOnSide(side): side 반대쪽 블록이 꽉 찬 막는 블록
                let s = w.get_block(x - dx, y, z - dz);
                if is_full_cube(s) && mat_of(s).blocks_movement() {
                    let m = [VINE_NORTH, VINE_EAST, VINE_SOUTH, VINE_WEST][i];
                    w.set_block(x, y, z, st(VINE, m));
                    break;
                }
            }
        } else {
            x += r.next_int_n(4) - r.next_int_n(4);
            z += r.next_int_n(4) - r.next_int_n(4);
        }
        y += 1;
    }
}

/// 덩어리 (aok: 거대 타이가 이끼 돌)
pub fn block_blob<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, block: u16, radius: i32) -> bool {
    let (mut x, mut y, mut z) = (x, y, z);
    while y > 3 {
        if !is_air(w, x, y - 1, z) {
            let b = bid(w, x, y - 1, z);
            if b == GRASS || b == DIRT || b == STONE {
                break;
            }
        }
        y -= 1;
    }
    if y <= 3 {
        return false;
    }
    let mut i = 0;
    while radius >= 0 && i < 3 {
        let a = radius + r.next_int_n(2);
        let b = radius + r.next_int_n(2);
        let c = radius + r.next_int_n(2);
        let f = (a + b + c) as f32 * 0.333 + 0.5;
        let ff = (f * f) as f64;
        for zz in z - c..=z + c {
            for yy in y - b..=y + b {
                for xx in x - a..=x + a {
                    let d = ((xx - x) as f64).powi(2) + ((yy - y) as f64).powi(2) + ((zz - z) as f64).powi(2);
                    if d <= ff {
                        w.set_block(xx, yy, zz, st(block, 0));
                    }
                }
            }
        }
        let nx = -(radius + 1) + r.next_int_n(2 + radius * 2);
        let ny = -r.next_int_n(2);
        let nz = -(radius + 1) + r.next_int_n(2 + radius * 2);
        x += nx;
        y += ny;
        z += nz;
        i += 1;
    }
    true
}

/// 얼음 가시 (apb)
pub fn ice_spike<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) -> bool {
    let mut y = y;
    while is_air(w, x, y, z) && y > 2 {
        y -= 1;
    }
    if bid(w, x, y, z) != SNOW {
        return false;
    }
    y += r.next_int_n(4);
    let h = r.next_int_n(4) + 7;
    let rad = h / 4 + r.next_int_n(2);
    if rad > 1 && r.next_int_n(60) == 0 {
        y += 10 + r.next_int_n(30);
    }
    let ok = |b: u16| material(b) == Mat::Air || b == DIRT || b == SNOW || b == ICE;
    for k in 0..h {
        let f = (1.0 - k as f32 / h as f32) * rad as f32;
        let n = crate::mathh::ceil_f(f);
        for dx in -n..=n {
            let fx = dx.abs() as f32 - 0.25;
            for dz in -n..=n {
                let fz = dz.abs() as f32 - 0.25;
                if ((dx == 0 && dz == 0) || !(fx * fx + fz * fz > f * f)) && ((dx != -n && dx != n && dz != -n && dz != n) || !(r.next_float() > 0.75)) {
                    if ok(bid(w, x + dx, y + k, z + dz)) {
                        w.set_block(x + dx, y + k, z + dz, st(PACKED_ICE, 0));
                    }
                    if k != 0 && n > 1 && ok(bid(w, x + dx, y - k, z + dz)) {
                        w.set_block(x + dx, y - k, z + dz, st(PACKED_ICE, 0));
                    }
                }
            }
        }
    }
    let rr = (rad - 1).clamp(0, 1);
    for dx in -rr..=rr {
        for dz in -rr..=rr {
            let (px, mut py, pz) = (x + dx, y - 1, z + dz);
            let mut left = 50;
            if dx.abs() == 1 && dz.abs() == 1 {
                left = r.next_int_n(5);
            }
            while py > 50 {
                let b = bid(w, px, py, pz);
                if !(material(b) == Mat::Air || b == DIRT || b == SNOW || b == ICE || b == PACKED_ICE) {
                    break;
                }
                w.set_block(px, py, pz, st(PACKED_ICE, 0));
                py -= 1;
                left -= 1;
                if left <= 0 {
                    py -= r.next_int_n(5) + 1;
                    left = r.next_int_n(5);
                }
            }
        }
    }
    true
}

/// 얼음 길 (apa)
pub fn ice_path<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, radius: i32) -> bool {
    let mut y = y;
    while is_air(w, x, y, z) && y > 2 {
        y -= 1;
    }
    if bid(w, x, y, z) != SNOW {
        return false;
    }
    let rr = r.next_int_n(radius - 2) + 2;
    for xx in x - rr..=x + rr {
        for zz in z - rr..=z + rr {
            let (dx, dz) = (xx - x, zz - z);
            if dx * dx + dz * dz <= rr * rr {
                for yy in y - 1..=y + 1 {
                    let b = bid(w, xx, yy, zz);
                    if b == DIRT || b == SNOW || b == ICE {
                        w.set_block(xx, yy, zz, st(PACKED_ICE, 0));
                    }
                }
            }
        }
    }
    true
}

/// 사막 우물 (aor)
pub fn desert_well<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) -> bool {
    let mut y = y;
    while is_air(w, x, y, z) && y > 2 {
        y -= 1;
    }
    if w.get_block(x, y, z) != st(SAND, 0) {
        return false;
    }
    for dx in -2..=2 {
        for dz in -2..=2 {
            if is_air(w, x + dx, y - 1, z + dz) && is_air(w, x + dx, y - 2, z + dz) {
                return false;
            }
        }
    }
    let ss = st(SANDSTONE, 0);
    let slab = st(STONE_SLAB, 1);
    let water = st(FLOWING_WATER, 0);
    for dy in -1..=0 {
        for dx in -2..=2 {
            for dz in -2..=2 {
                w.set_block(x + dx, y + dy, z + dz, ss);
            }
        }
    }
    w.set_block(x, y, z, water);
    for &(dx, dz) in &HORIZ {
        w.set_block(x + dx, y, z + dz, water);
    }
    for dx in -2..=2 {
        for dz in -2..=2 {
            if dx == -2 || dx == 2 || dz == -2 || dz == 2 {
                w.set_block(x + dx, y + 1, z + dz, ss);
            }
        }
    }
    w.set_block(x + 2, y + 1, z, slab);
    w.set_block(x - 2, y + 1, z, slab);
    w.set_block(x, y + 1, z + 2, slab);
    w.set_block(x, y + 1, z - 2, slab);
    for dx in -1..=1 {
        for dz in -1..=1 {
            w.set_block(x + dx, y + 4, z + dz, if dx == 0 && dz == 0 { ss } else { slab });
        }
    }
    for dy in 1..=3 {
        w.set_block(x - 1, y + dy, z - 1, ss);
        w.set_block(x - 1, y + dy, z + 1, ss);
        w.set_block(x + 1, y + dy, z - 1, ss);
        w.set_block(x + 1, y + dy, z + 1, ss);
    }
    true
}

/// 큰 버섯 (aoz). `brown` = 종류 (정품은 장식기마다 첫 생성 때 정해 고정)
pub fn big_mushroom<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, brown: bool) -> bool {
    let h = r.next_int_n(3) + 4;
    if !(y >= 1 && y + h + 1 < 256) {
        return false;
    }
    let mut ok = true;
    for yy in y..=y + 1 + h {
        let rad = if yy <= y + 3 { 0 } else { 3 };
        'o: for xx in x - rad..=x + rad {
            for zz in z - rad..=z + rad {
                if !ok {
                    break 'o;
                }
                if (0..256).contains(&yy) {
                    let m = mat(w, xx, yy, zz);
                    if m != Mat::Air && m != Mat::Leaves {
                        ok = false;
                    }
                } else {
                    ok = false;
                }
            }
        }
    }
    if !ok {
        return false;
    }
    let below = bid(w, x, y - 1, z);
    if below != DIRT && below != GRASS && below != MYCELIUM {
        return false;
    }
    let block = if brown { BROWN_MUSHROOM_BLOCK } else { RED_MUSHROOM_BLOCK };
    let cap0 = if brown { y + h } else { y + h - 3 };
    for yy in cap0..=y + h {
        let mut rad = 1;
        if yy < y + h {
            rad += 1;
        }
        if brown {
            rad = 3;
        }
        let (x0, x1, z0, z1) = (x - rad, x + rad, z - rad, z + rad);
        for xx in x0..=x1 {
            for zz in z0..=z1 {
                let mut m = 5;
                if xx == x0 {
                    m -= 1;
                } else if xx == x1 {
                    m += 1;
                }
                if zz == z0 {
                    m -= 3;
                } else if zz == z1 {
                    m += 3;
                }
                if brown || yy < y + h {
                    if (xx == x0 || xx == x1) && (zz == z0 || zz == z1) {
                        continue;
                    }
                    if xx == x - (rad - 1) && zz == z0 {
                        m = 1;
                    }
                    if xx == x0 && zz == z - (rad - 1) {
                        m = 1;
                    }
                    if xx == x + (rad - 1) && zz == z0 {
                        m = 3;
                    }
                    if xx == x1 && zz == z - (rad - 1) {
                        m = 3;
                    }
                    if xx == x - (rad - 1) && zz == z1 {
                        m = 7;
                    }
                    if xx == x0 && zz == z + (rad - 1) {
                        m = 7;
                    }
                    if xx == x + (rad - 1) && zz == z1 {
                        m = 9;
                    }
                    if xx == x1 && zz == z + (rad - 1) {
                        m = 9;
                    }
                }
                if m == 5 && yy < y + h {
                    m = 0;
                }
                if m != 0 && !is_full_block(w.get_block(xx, yy, zz)) {
                    w.set_block(xx, yy, zz, st(block, m as u16));
                }
            }
        }
    }
    for k in 0..h {
        if !is_full_block(w.get_block(x, y + k, z)) {
            w.set_block(x, y + k, z, st(block, 10));
        }
    }
    true
}
