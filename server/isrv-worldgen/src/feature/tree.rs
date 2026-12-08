//! 나무 (aoh 하위: apv 참나무/정글, aoi 큰 참나무, aoj 자작, apt 늪, aps 가문비, apk 소나무,
//! apn 짙은 참나무, app 아카시아, aov 덤불, ape 거대 정글, apf 거대 가문비)

use super::*;

const LOG_OAK: u16 = st(LOG, 0);
const LOG_SPRUCE: u16 = st(LOG, 1);
const LOG_BIRCH: u16 = st(LOG, 2);
const LOG_JUNGLE: u16 = st(LOG, 3);
const LOG_ACACIA: u16 = st(LOG2, 0);
const LOG_DARK: u16 = st(LOG2, 1);
const LEAF_OAK: u16 = st(LEAVES, 0);
const LEAF_SPRUCE: u16 = st(LEAVES, 1);
const LEAF_BIRCH: u16 = st(LEAVES, 2);
const LEAF_JUNGLE: u16 = st(LEAVES, 3);
const LEAF_ACACIA: u16 = st(LEAVES2, 0);
const LEAF_DARK: u16 = st(LEAVES2, 1);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tree {
    Oak,
    /// 큰 참나무 — 높이 상태는 바이옴 객체마다 (정품 aoi.a 가 한 번 정해지면 안 바뀌는 버그)
    BigOak,
    Birch,
    TallBirch,
    Swamp,
    Spruce,
    Pine,
    Roofed,
    Acacia,
    /// 정글 덤불 (aov: 정글 통나무 + 참나무 잎)
    Shrub,
    /// apv(false, height, 정글, 정글, 덩굴)
    Jungle(i32),
    /// 정글 묘목 (ajj.e): apv(true, 4+rand(7), 정글, 정글, 덩굴 없음)
    JungleSapling(i32),
    MegaJungle,
    /// apf: false=보통 거대 타이가(꼭대기 3), true=거대 가문비(13)
    MegaPine(bool),
}

fn can_grow_into(s: u16) -> bool {
    let m = mat_of(s);
    let b = id_of(s);
    m == Mat::Air || m == Mat::Leaves || b == GRASS || b == DIRT || b == LOG || b == LOG2 || b == SAPLING || b == VINE
}

fn set_dirt<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) {
    if bid(w, x, y, z) != DIRT {
        w.set_block(x, y, z, st(DIRT, 0));
    }
}

fn air_leaf<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) -> bool {
    let m = mat(w, x, y, z);
    m == Mat::Air || m == Mat::Leaves
}

/// 생성 (aoh.b). big_h = 이 바이옴의 큰 참나무 높이 상태
pub fn generate<W: WorldAccess>(t: Tree, w: &mut W, r: &mut R, x: i32, y: i32, z: i32, big_h: &mut i32) -> bool {
    match t {
        Tree::Oak => small(w, r, x, y, z, 4, LOG_OAK, LEAF_OAK, false, 0),
        Tree::Jungle(h) => small(w, r, x, y, z, h, LOG_JUNGLE, LEAF_JUNGLE, true, 0),
        Tree::JungleSapling(h) => small(w, r, x, y, z, h, LOG_JUNGLE, LEAF_JUNGLE, false, 0),
        Tree::Birch => birch(w, r, x, y, z, false),
        Tree::TallBirch => birch(w, r, x, y, z, true),
        Tree::Swamp => swamp(w, r, x, y, z),
        Tree::Spruce => spruce(w, r, x, y, z),
        Tree::Pine => pine(w, r, x, y, z),
        Tree::Roofed => roofed(w, r, x, y, z),
        Tree::Acacia => acacia(w, r, x, y, z),
        Tree::Shrub => shrub(w, r, x, y, z),
        Tree::MegaJungle => mega_jungle(w, r, x, y, z),
        Tree::MegaPine(sp) => mega_pine(w, r, x, y, z, sp),
        Tree::BigOak => BigTree::run(w, r, x, y, z, big_h),
    }
}

/// 성공 뒤 후처리 (aoh.a(adm,Random,cj)) — 거대 타이가만 회백토
pub fn post<W: WorldAccess>(t: Tree, w: &mut W, r: &mut R, x: i32, y: i32, z: i32) {
    if let Tree::MegaPine(_) = t {
        podzol_patch(w, x - 1, y, z - 1);
        podzol_patch(w, x + 2, y, z - 1);
        podzol_patch(w, x - 1, y, z + 2);
        podzol_patch(w, x + 2, y, z + 2);
        for _ in 0..5 {
            let n = r.next_int_n(64);
            let (i, j) = (n % 8, n / 8);
            if i == 0 || i == 7 || j == 0 || j == 7 {
                podzol_patch(w, x - 3 + i, y, z - 3 + j);
            }
        }
    }
}

fn podzol_patch<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) {
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            if dx.abs() != 2 || dz.abs() != 2 {
                for dy in (-3..=2).rev() {
                    let b = bid(w, x + dx, y + dy, z + dz);
                    if b == GRASS || b == DIRT {
                        w.set_block(x + dx, y + dy, z + dz, st(DIRT, 2));
                        break;
                    }
                    if material(b) != Mat::Air && dy < 0 {
                        break;
                    }
                }
            }
        }
    }
}

fn vine_at<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32, m: u16) {
    w.set_block(x, y, z, st(VINE, m));
}

/// 늘어진 덩굴 (apv.b / apt.a): 그 칸 + 아래로 공기인 동안 4칸
fn hanging_vine<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32, m: u16) {
    vine_at(w, x, y, z, m);
    let mut n = 4;
    let mut yy = y - 1;
    while is_air(w, x, yy, z) && n > 0 {
        vine_at(w, x, yy, z, m);
        yy -= 1;
        n -= 1;
    }
}

/// apv — 참나무 / 정글 나무
#[allow(clippy::too_many_arguments)]
fn small<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, base: i32, log: u16, leaf: u16, vines: bool, _u: i32) -> bool {
    let h = r.next_int_n(3) + base;
    if !(y >= 1 && y + h + 1 <= 256) {
        return false;
    }
    let mut ok = true;
    for yy in y..=y + 1 + h {
        let mut rad = 1;
        if yy == y {
            rad = 0;
        }
        if yy >= y + 1 + h - 2 {
            rad = 2;
        }
        let mut xx = x - rad;
        while xx <= x + rad && ok {
            let mut zz = z - rad;
            while zz <= z + rad && ok {
                if !(0..256).contains(&yy) || !can_grow_into(w.get_block(xx, yy, zz)) {
                    ok = false;
                }
                zz += 1;
            }
            xx += 1;
        }
    }
    if !ok {
        return false;
    }
    let below = bid(w, x, y - 1, z);
    if !((below == GRASS || below == DIRT || below == 60) && y < 256 - h - 1) {
        return false;
    }
    set_dirt(w, x, y - 1, z);
    for yy in y - 3 + h..=y + h {
        let i3 = yy - (y + h);
        let rad = 1 - i3 / 2;
        for xx in x - rad..=x + rad {
            let dx = xx - x;
            for zz in z - rad..=z + rad {
                let dz = zz - z;
                if dx.abs() != rad || dz.abs() != rad || (r.next_int_n(2) != 0 && i3 != 0) {
                    let m = mat(w, xx, yy, zz);
                    if m == Mat::Air || m == Mat::Leaves || m == Mat::Vine {
                        w.set_block(xx, yy, zz, leaf);
                    }
                }
            }
        }
    }
    for k in 0..h {
        let m = mat(w, x, y + k, z);
        if m == Mat::Air || m == Mat::Leaves || m == Mat::Vine {
            w.set_block(x, y + k, z, log);
            if vines && k > 0 {
                if r.next_int_n(3) > 0 && is_air(w, x - 1, y + k, z) {
                    vine_at(w, x - 1, y + k, z, VINE_EAST);
                }
                if r.next_int_n(3) > 0 && is_air(w, x + 1, y + k, z) {
                    vine_at(w, x + 1, y + k, z, VINE_WEST);
                }
                if r.next_int_n(3) > 0 && is_air(w, x, y + k, z - 1) {
                    vine_at(w, x, y + k, z - 1, VINE_SOUTH);
                }
                if r.next_int_n(3) > 0 && is_air(w, x, y + k, z + 1) {
                    vine_at(w, x, y + k, z + 1, VINE_NORTH);
                }
            }
        }
    }
    if vines {
        leaf_vines(w, r, x, y, z, h, 2);
        if r.next_int_n(5) == 0 && h > 5 {
            for i in 0..2 {
                for (d, &(dx, dz)) in HORIZ.iter().enumerate() {
                    if r.next_int_n(4 - i) == 0 {
                        let age = r.next_int_n(3) as u16;
                        // 반대 방향 쪽 칸에 이 방향을 보는 코코아
                        w.set_block(x - dx, y + h - 5 + i, z - dz, st(COCOA, HORIZ_INDEX[d] | age << 2));
                    }
                }
            }
        }
    }
    true
}

/// 잎 아래 늘어진 덩굴 (apv·apt 공통) — base_r: 정글 2, 늪 2
fn leaf_vines<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, h: i32, base_r: i32) {
    for yy in y - 3 + h..=y + h {
        let i3 = yy - (y + h);
        let rad = base_r - i3 / 2;
        for xx in x - rad..=x + rad {
            for zz in z - rad..=z + rad {
                if mat(w, xx, yy, zz) == Mat::Leaves {
                    if r.next_int_n(4) == 0 && is_air(w, xx - 1, yy, zz) {
                        hanging_vine(w, xx - 1, yy, zz, VINE_EAST);
                    }
                    if r.next_int_n(4) == 0 && is_air(w, xx + 1, yy, zz) {
                        hanging_vine(w, xx + 1, yy, zz, VINE_WEST);
                    }
                    if r.next_int_n(4) == 0 && is_air(w, xx, yy, zz - 1) {
                        hanging_vine(w, xx, yy, zz - 1, VINE_SOUTH);
                    }
                    if r.next_int_n(4) == 0 && is_air(w, xx, yy, zz + 1) {
                        hanging_vine(w, xx, yy, zz + 1, VINE_NORTH);
                    }
                }
            }
        }
    }
}

/// 공간 검사 공통 (apv/aoj/app 형): 밑동 0, 꼭대기 2칸 `top_r`, 나머지 1
fn check_space<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32, h: i32, top_r: i32) -> bool {
    let mut ok = true;
    for yy in y..=y + 1 + h {
        let mut rad = 1;
        if yy == y {
            rad = 0;
        }
        if yy >= y + 1 + h - 2 {
            rad = top_r;
        }
        let mut xx = x - rad;
        while xx <= x + rad && ok {
            let mut zz = z - rad;
            while zz <= z + rad && ok {
                if !(0..256).contains(&yy) || !can_grow_into(w.get_block(xx, yy, zz)) {
                    ok = false;
                }
                zz += 1;
            }
            xx += 1;
        }
    }
    ok
}

/// aoj — 자작
fn birch<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, tall: bool) -> bool {
    let mut h = r.next_int_n(3) + 5;
    if tall {
        h += r.next_int_n(7);
    }
    if !(y >= 1 && y + h + 1 <= 256) {
        return false;
    }
    if !check_space(w, x, y, z, h, 2) {
        return false;
    }
    let below = bid(w, x, y - 1, z);
    if !((below == GRASS || below == DIRT || below == 60) && y < 256 - h - 1) {
        return false;
    }
    set_dirt(w, x, y - 1, z);
    for yy in y - 3 + h..=y + h {
        let i3 = yy - (y + h);
        let rad = 1 - i3 / 2;
        for xx in x - rad..=x + rad {
            let dx = xx - x;
            for zz in z - rad..=z + rad {
                let dz = zz - z;
                if (dx.abs() != rad || dz.abs() != rad || (r.next_int_n(2) != 0 && i3 != 0)) && air_leaf(w, xx, yy, zz) {
                    w.set_block(xx, yy, zz, LEAF_BIRCH);
                }
            }
        }
    }
    for k in 0..h {
        if air_leaf(w, x, y + k, z) {
            w.set_block(x, y + k, z, LOG_BIRCH);
        }
    }
    true
}

/// apt — 늪 나무
fn swamp<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) -> bool {
    let h = r.next_int_n(4) + 5;
    let mut y = y;
    while mat(w, x, y - 1, z) == Mat::Water {
        y -= 1;
    }
    if !(y >= 1 && y + h + 1 <= 256) {
        return false;
    }
    let mut ok = true;
    for yy in y..=y + 1 + h {
        let mut rad = 1;
        if yy == y {
            rad = 0;
        }
        if yy >= y + 1 + h - 2 {
            rad = 3;
        }
        let mut xx = x - rad;
        while xx <= x + rad && ok {
            let mut zz = z - rad;
            while zz <= z + rad && ok {
                if (0..256).contains(&yy) {
                    let s = w.get_block(xx, yy, zz);
                    let m = mat_of(s);
                    if m != Mat::Air && m != Mat::Leaves {
                        let b = id_of(s);
                        if b != WATER && b != FLOWING_WATER {
                            ok = false;
                        } else if yy > y {
                            ok = false;
                        }
                    }
                } else {
                    ok = false;
                }
                zz += 1;
            }
            xx += 1;
        }
    }
    if !ok {
        return false;
    }
    let below = bid(w, x, y - 1, z);
    if !((below == GRASS || below == DIRT) && y < 256 - h - 1) {
        return false;
    }
    set_dirt(w, x, y - 1, z);
    for yy in y - 3 + h..=y + h {
        let i3 = yy - (y + h);
        let rad = 2 - i3 / 2;
        for xx in x - rad..=x + rad {
            let dx = xx - x;
            for zz in z - rad..=z + rad {
                let dz = zz - z;
                if (dx.abs() != rad || dz.abs() != rad || (r.next_int_n(2) != 0 && i3 != 0)) && !is_full_block(w.get_block(xx, yy, zz)) {
                    w.set_block(xx, yy, zz, LEAF_OAK);
                }
            }
        }
    }
    for k in 0..h {
        let s = w.get_block(x, y + k, z);
        let m = mat_of(s);
        if m == Mat::Air || m == Mat::Leaves || id_of(s) == FLOWING_WATER || id_of(s) == WATER {
            w.set_block(x, y + k, z, LOG_OAK);
        }
    }
    leaf_vines(w, r, x, y, z, h, 2);
    true
}

/// aps — 가문비 (타이가 1)
fn spruce<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) -> bool {
    let h = r.next_int_n(4) + 6;
    let j = 1 + r.next_int_n(2);
    let k = h - j;
    let l = 2 + r.next_int_n(2);
    if !(y >= 1 && y + h + 1 <= 256) {
        return false;
    }
    let mut ok = true;
    let mut yy = y;
    while yy <= y + 1 + h && ok {
        let rad = if yy - y < j { 0 } else { l };
        let mut xx = x - rad;
        while xx <= x + rad && ok {
            let mut zz = z - rad;
            while zz <= z + rad && ok {
                if (0..256).contains(&yy) {
                    if !air_leaf(w, xx, yy, zz) {
                        ok = false;
                    }
                } else {
                    ok = false;
                }
                zz += 1;
            }
            xx += 1;
        }
        yy += 1;
    }
    if !ok {
        return false;
    }
    let below = bid(w, x, y - 1, z);
    if !((below == GRASS || below == DIRT || below == 60) && y < 256 - h - 1) {
        return false;
    }
    set_dirt(w, x, y - 1, z);
    let mut i3 = r.next_int_n(2);
    let mut j3 = 1;
    let mut k3 = 0;
    for l3 in 0..=k {
        let yy = y + h - l3;
        for xx in x - i3..=x + i3 {
            let dx = xx - x;
            for zz in z - i3..=z + i3 {
                let dz = zz - z;
                if (dx.abs() != i3 || dz.abs() != i3 || i3 <= 0) && !is_full_block(w.get_block(xx, yy, zz)) {
                    w.set_block(xx, yy, zz, LEAF_SPRUCE);
                }
            }
        }
        if i3 >= j3 {
            i3 = k3;
            k3 = 1;
            j3 += 1;
            if j3 > l {
                j3 = l;
            }
        } else {
            i3 += 1;
        }
    }
    let t = r.next_int_n(3);
    for kk in 0..h - t {
        if air_leaf(w, x, y + kk, z) {
            w.set_block(x, y + kk, z, LOG_SPRUCE);
        }
    }
    true
}

/// apk — 소나무 (타이가 2)
fn pine<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) -> bool {
    let h = r.next_int_n(5) + 7;
    let j = h - r.next_int_n(2) - 3;
    let k = h - j;
    let l = 1 + r.next_int_n(k + 1);
    if !(y >= 1 && y + h + 1 <= 256) {
        return false;
    }
    let mut ok = true;
    let mut yy = y;
    while yy <= y + 1 + h && ok {
        let rad = if yy - y < j { 0 } else { l };
        let mut xx = x - rad;
        while xx <= x + rad && ok {
            let mut zz = z - rad;
            while zz <= z + rad && ok {
                if !(0..256).contains(&yy) || !can_grow_into(w.get_block(xx, yy, zz)) {
                    ok = false;
                }
                zz += 1;
            }
            xx += 1;
        }
        yy += 1;
    }
    if !ok {
        return false;
    }
    let below = bid(w, x, y - 1, z);
    if !((below == GRASS || below == DIRT) && y < 256 - h - 1) {
        return false;
    }
    set_dirt(w, x, y - 1, z);
    let mut i3 = 0;
    let mut yy = y + h;
    while yy >= y + j {
        for xx in x - i3..=x + i3 {
            let dx = xx - x;
            for zz in z - i3..=z + i3 {
                let dz = zz - z;
                if (dx.abs() != i3 || dz.abs() != i3 || i3 <= 0) && !is_full_block(w.get_block(xx, yy, zz)) {
                    w.set_block(xx, yy, zz, LEAF_SPRUCE);
                }
            }
        }
        if i3 >= 1 && yy == y + j + 1 {
            i3 -= 1;
        } else if i3 < l {
            i3 += 1;
        }
        yy -= 1;
    }
    for kk in 0..h - 1 {
        if air_leaf(w, x, y + kk, z) {
            w.set_block(x, y + kk, z, LOG_SPRUCE);
        }
    }
    true
}

/// apn — 짙은 참나무
fn roofed<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) -> bool {
    let h = r.next_int_n(3) + r.next_int_n(2) + 6;
    if !(y >= 1 && y + h + 1 < 256) {
        return false;
    }
    let below = bid(w, x, y - 1, z);
    if below != GRASS && below != DIRT {
        return false;
    }
    // 공간 검사
    for i in 0..=h + 1 {
        let mut rad = 1;
        if i == 0 {
            rad = 0;
        }
        if i >= h - 1 {
            rad = 2;
        }
        for dx in -rad..=rad {
            for dz in -rad..=rad {
                if !can_grow_into(w.get_block(x + dx, y + i, z + dz)) {
                    return false;
                }
            }
        }
    }
    set_dirt(w, x, y - 1, z);
    set_dirt(w, x + 1, y - 1, z);
    set_dirt(w, x, y - 1, z + 1);
    set_dirt(w, x + 1, y - 1, z + 1);
    let (ddx, ddz) = HORIZ[r.next_int_n(4) as usize];
    let bend = h - r.next_int_n(4);
    let mut len = 2 - r.next_int_n(3);
    let (mut cx, mut cz) = (x, z);
    let top = y + h - 1;
    let log_if = |w: &mut W, x: i32, y: i32, z: i32| {
        if can_grow_into(w.get_block(x, y, z)) {
            w.set_block(x, y, z, LOG_DARK);
        }
    };
    let leaf_if = |w: &mut W, x: i32, y: i32, z: i32| {
        if is_air(w, x, y, z) {
            w.set_block(x, y, z, LEAF_DARK);
        }
    };
    for k in 0..h {
        if k >= bend && len > 0 {
            cx += ddx;
            cz += ddz;
            len -= 1;
        }
        let yy = y + k;
        if air_leaf(w, cx, yy, cz) {
            log_if(w, cx, yy, cz);
            log_if(w, cx + 1, yy, cz);
            log_if(w, cx, yy, cz + 1);
            log_if(w, cx + 1, yy, cz + 1);
        }
    }
    for i in -2..=0 {
        for j in -2..=0 {
            let k = -1;
            leaf_if(w, cx + i, top + k, cz + j);
            leaf_if(w, 1 + cx - i, top + k, cz + j);
            leaf_if(w, cx + i, top + k, 1 + cz - j);
            leaf_if(w, 1 + cx - i, top + k, 1 + cz - j);
            if (i > -2 || j > -1) && (i != -1 || j != -2) {
                let k = 1;
                leaf_if(w, cx + i, top + k, cz + j);
                leaf_if(w, 1 + cx - i, top + k, cz + j);
                leaf_if(w, cx + i, top + k, 1 + cz - j);
                leaf_if(w, 1 + cx - i, top + k, 1 + cz - j);
            }
        }
    }
    if r.next_bool() {
        leaf_if(w, cx, top + 2, cz);
        leaf_if(w, cx + 1, top + 2, cz);
        leaf_if(w, cx + 1, top + 2, cz + 1);
        leaf_if(w, cx, top + 2, cz + 1);
    }
    for i in -3i32..=4 {
        for j in -3i32..=4 {
            if (i != -3 || j != -3) && (i != -3 || j != 4) && (i != 4 || j != -3) && (i != 4 || j != 4) && (i.abs() < 3 || j.abs() < 3) {
                leaf_if(w, cx + i, top, cz + j);
            }
        }
    }
    for i in -1..=2 {
        for j in -1..=2 {
            if (i < 0 || i > 1 || j < 0 || j > 1) && r.next_int_n(3) <= 0 {
                let n = r.next_int_n(3) + 2;
                for k in 0..n {
                    log_if(w, x + i, top - k - 1, z + j);
                }
                for a in -1..=1 {
                    for b in -1..=1 {
                        leaf_if(w, cx + i + a, top, cz + j + b);
                    }
                }
                for a in -2i32..=2 {
                    for b in -2i32..=2 {
                        if a.abs() != 2 || b.abs() != 2 {
                            leaf_if(w, cx + i + a, top - 1, cz + j + b);
                        }
                    }
                }
            }
        }
    }
    true
}

/// app — 아카시아
fn acacia<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) -> bool {
    let h = r.next_int_n(3) + r.next_int_n(3) + 5;
    if !(y >= 1 && y + h + 1 <= 256) {
        return false;
    }
    if !check_space(w, x, y, z, h, 2) {
        return false;
    }
    let below = bid(w, x, y - 1, z);
    if !((below == GRASS || below == DIRT) && y < 256 - h - 1) {
        return false;
    }
    set_dirt(w, x, y - 1, z);
    let d1 = r.next_int_n(4) as usize;
    let (ddx, ddz) = HORIZ[d1];
    let bend = h - r.next_int_n(4) - 1;
    let mut len = 3 - r.next_int_n(3);
    let (mut cx, mut cz) = (x, z);
    let mut top_y = 0;
    let leaf_c = |w: &mut W, x: i32, y: i32, z: i32| {
        if air_leaf(w, x, y, z) {
            w.set_block(x, y, z, LEAF_ACACIA);
        }
    };
    for k in 0..h {
        let yy = y + k;
        if k >= bend && len > 0 {
            cx += ddx;
            cz += ddz;
            len -= 1;
        }
        if air_leaf(w, cx, yy, cz) {
            w.set_block(cx, yy, cz, LOG_ACACIA);
            top_y = yy;
        }
    }
    for i in -3i32..=3 {
        for j in -3i32..=3 {
            if i.abs() != 3 || j.abs() != 3 {
                leaf_c(w, cx + i, top_y, cz + j);
            }
        }
    }
    let ty = top_y + 1;
    for i in -1..=1 {
        for j in -1..=1 {
            leaf_c(w, cx + i, ty, cz + j);
        }
    }
    leaf_c(w, cx + 2, ty, cz);
    leaf_c(w, cx - 2, ty, cz);
    leaf_c(w, cx, ty, cz + 2);
    leaf_c(w, cx, ty, cz - 2);
    let (mut cx, mut cz) = (x, z);
    let d2 = r.next_int_n(4) as usize;
    if d2 != d1 {
        let (ex, ez) = HORIZ[d2];
        let start = bend - r.next_int_n(2) - 1;
        let mut len2 = 1 + r.next_int_n(3);
        top_y = 0;
        let mut k = start;
        while k < h && len2 > 0 {
            if k >= 1 {
                let yy = y + k;
                cx += ex;
                cz += ez;
                if air_leaf(w, cx, yy, cz) {
                    w.set_block(cx, yy, cz, LOG_ACACIA);
                    top_y = yy;
                }
            }
            k += 1;
            len2 -= 1;
        }
        if top_y > 0 {
            for i in -2i32..=2 {
                for j in -2i32..=2 {
                    if i.abs() != 2 || j.abs() != 2 {
                        leaf_c(w, cx + i, top_y, cz + j);
                    }
                }
            }
            for i in -1..=1 {
                for j in -1..=1 {
                    leaf_c(w, cx + i, top_y + 1, cz + j);
                }
            }
        }
    }
    true
}

/// aov — 정글 덤불
fn shrub<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) -> bool {
    let mut y = y;
    loop {
        let m = mat(w, x, y, z);
        if !((m == Mat::Air || m == Mat::Leaves) && y > 0) {
            break;
        }
        y -= 1;
    }
    let b = bid(w, x, y, z);
    if b == DIRT || b == GRASS {
        let y = y + 1;
        w.set_block(x, y, z, LOG_JUNGLE);
        for yy in y..=y + 2 {
            let rad = 2 - (yy - y);
            for xx in x - rad..=x + rad {
                let dx = xx - x;
                for zz in z - rad..=z + rad {
                    let dz = zz - z;
                    if (dx.abs() != rad || dz.abs() != rad || r.next_int_n(2) != 0) && !is_full_block(w.get_block(xx, yy, zz)) {
                        w.set_block(xx, yy, zz, LEAF_OAK);
                    }
                }
            }
        }
    }
    true
}

// ---- apg 공통 (거대 나무)

fn mega_height(r: &mut R, base: i32, extra: i32) -> i32 {
    let mut h = r.next_int_n(3) + base;
    if extra > 1 {
        h += r.next_int_n(extra);
    }
    h
}

fn mega_check<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32, h: i32) -> bool {
    if !(y >= 1 && y + h + 1 <= 256) {
        return false;
    }
    let mut ok = true;
    for i in 0..=1 + h {
        let mut rad = 2;
        if i == 0 {
            rad = 1;
        } else if i >= 1 + h - 2 {
            rad = 2;
        }
        let mut dx = -rad;
        while dx <= rad && ok {
            let mut dz = -rad;
            while dz <= rad && ok {
                if y + i < 0 || y + i >= 256 || !can_grow_into(w.get_block(x + dx, y + i, z + dz)) {
                    ok = false;
                }
                dz += 1;
            }
            dx += 1;
        }
    }
    if !ok {
        return false;
    }
    let below = bid(w, x, y - 1, z);
    if (below == GRASS || below == DIRT) && y - 1 >= 2 {
        set_dirt(w, x, y - 1, z);
        set_dirt(w, x + 1, y - 1, z);
        set_dirt(w, x, y - 1, z + 1);
        set_dirt(w, x + 1, y - 1, z + 1);
        true
    } else {
        false
    }
}

/// apg.a — 2x2 줄기용 잎 층
fn leaves_layer2<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32, r: i32, leaf: u16) {
    let rr = r * r;
    for dx in -r..=r + 1 {
        for dz in -r..=r + 1 {
            let (ex, ez) = (dx - 1, dz - 1);
            if dx * dx + dz * dz <= rr || ex * ex + ez * ez <= rr || dx * dx + ez * ez <= rr || ex * ex + dz * dz <= rr {
                if air_leaf(w, x + dx, y, z + dz) {
                    w.set_block(x + dx, y, z + dz, leaf);
                }
            }
        }
    }
}

/// apg.b — 한 칸 중심 잎 층
fn leaves_layer1<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32, r: i32, leaf: u16) {
    let rr = r * r;
    for dx in -r..=r {
        for dz in -r..=r {
            if dx * dx + dz * dz <= rr && air_leaf(w, x + dx, y, z + dz) {
                w.set_block(x + dx, y, z + dz, leaf);
            }
        }
    }
}

/// ape — 거대 정글 나무
fn mega_jungle<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) -> bool {
    let h = mega_height(r, 10, 20);
    if !mega_check(w, x, y, z, h) {
        return false;
    }
    for i in -2..=0 {
        leaves_layer2(w, x, y + h + i, z, 2 + 1 - i, LEAF_JUNGLE);
    }
    let mut yy = y + h - 2 - r.next_int_n(4);
    while yy > y + h / 2 {
        let f = r.next_float() * std::f32::consts::PI * 2.0;
        let mut bx = x + (0.5 + cos(f) * 4.0) as i32;
        let mut bz = z + (0.5 + sin(f) * 4.0) as i32;
        for i in 0..5 {
            bx = x + (1.5 + cos(f) * i as f32) as i32;
            bz = z + (1.5 + sin(f) * i as f32) as i32;
            w.set_block(bx, yy - 3 + i / 2, bz, LOG_JUNGLE);
        }
        let n = 1 + r.next_int_n(2);
        let topb = yy;
        for k in yy - n..=topb {
            let d = k - topb;
            leaves_layer1(w, bx, k, bz, 1 - d, LEAF_JUNGLE);
        }
        yy -= 2 + r.next_int_n(4);
    }
    let vine = |w: &mut W, r: &mut R, x: i32, y: i32, z: i32, m: u16| {
        if r.next_int_n(3) > 0 && is_air(w, x, y, z) {
            vine_at(w, x, y, z, m);
        }
    };
    for k in 0..h {
        let py = y + k;
        if can_grow_into(w.get_block(x, py, z)) {
            w.set_block(x, py, z, LOG_JUNGLE);
            if k > 0 {
                vine(w, r, x - 1, py, z, VINE_EAST);
                vine(w, r, x, py, z - 1, VINE_SOUTH);
            }
        }
        if k < h - 1 {
            if can_grow_into(w.get_block(x + 1, py, z)) {
                w.set_block(x + 1, py, z, LOG_JUNGLE);
                if k > 0 {
                    vine(w, r, x + 2, py, z, VINE_WEST);
                    vine(w, r, x + 1, py, z - 1, VINE_SOUTH);
                }
            }
            if can_grow_into(w.get_block(x + 1, py, z + 1)) {
                w.set_block(x + 1, py, z + 1, LOG_JUNGLE);
                if k > 0 {
                    vine(w, r, x + 2, py, z + 1, VINE_WEST);
                    vine(w, r, x + 1, py, z + 2, VINE_NORTH);
                }
            }
            if can_grow_into(w.get_block(x, py, z + 1)) {
                w.set_block(x, py, z + 1, LOG_JUNGLE);
                if k > 0 {
                    vine(w, r, x - 1, py, z + 1, VINE_EAST);
                    vine(w, r, x, py, z + 2, VINE_NORTH);
                }
            }
        }
    }
    true
}

/// apf — 거대 타이가
fn mega_pine<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, spruce: bool) -> bool {
    let h = mega_height(r, 13, 15);
    if !mega_check(w, x, y, z, h) {
        return false;
    }
    let top = y + h;
    let n = r.next_int_n(5) + if spruce { 13 } else { 3 };
    let mut prev = 0;
    for yy in top - n..=top {
        let d = top - yy;
        let rad = crate::mathh::floor_f(d as f32 / n as f32 * 3.5);
        let extra = if d > 0 && rad == prev && (yy & 1) == 0 { 1 } else { 0 };
        leaves_layer2(w, x, yy, z, rad + extra, LEAF_SPRUCE);
        prev = rad;
    }
    for k in 0..h {
        if air_leaf(w, x, y + k, z) {
            w.set_block(x, y + k, z, LOG_SPRUCE);
        }
        if k < h - 1 {
            for (dx, dz) in [(1, 0), (1, 1), (0, 1)] {
                if air_leaf(w, x + dx, y + k, z + dz) {
                    w.set_block(x + dx, y + k, z + dz, LOG_SPRUCE);
                }
            }
        }
    }
    true
}

// ---- aoi 큰 참나무

struct BigTree {
    rng: JavaRandom,
    ox: i32,
    oy: i32,
    oz: i32,
    a: i32,
    b: i32,
    nodes: Vec<(i32, i32, i32, i32)>,
}

const LEAF_DIST: i32 = 5;

impl BigTree {
    fn run<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32, height: &mut i32) -> bool {
        let rng = JavaRandom::new(r.next_long());
        let mut t = BigTree { rng, ox: x, oy: y, oz: z, a: *height, b: 0, nodes: Vec::new() };
        if t.a == 0 {
            t.a = 5 + t.rng.next_int_n(12);
        }
        let ok = t.valid(w);
        *height = t.a;
        if !ok {
            return false;
        }
        t.leaf_nodes(w);
        for i in 0..t.nodes.len() {
            let (nx, ny, nz, _) = t.nodes[i];
            for k in 0..LEAF_DIST {
                let s = if k != 0 && k != LEAF_DIST - 1 { 3.0f32 } else { 2.0 };
                cross_section(w, nx, ny + k, nz, s);
            }
        }
        limb(w, (t.ox, t.oy, t.oz), (t.ox, t.oy + t.b, t.oz));
        for i in 0..t.nodes.len() {
            let (nx, ny, nz, base) = t.nodes[i];
            let p = (t.ox, base, t.oz);
            if p != (nx, ny, nz) && (base - t.oy) as f64 >= t.a as f64 * 0.2 {
                limb(w, p, (nx, ny, nz));
            }
        }
        true
    }

    fn valid<W: WorldAccess>(&mut self, w: &mut W) -> bool {
        let b = bid(w, self.ox, self.oy - 1, self.oz);
        if b != DIRT && b != GRASS && b != 60 {
            return false;
        }
        let v = check_line(w, (self.ox, self.oy, self.oz), (self.ox, self.oy + self.a - 1, self.oz));
        if v == -1 {
            true
        } else if v < 6 {
            false
        } else {
            self.a = v;
            true
        }
    }

    fn layer_size(&self, y: i32) -> f32 {
        if (y as f32) < self.a as f32 * 0.3 {
            return -1.0;
        }
        let f = self.a as f32 / 2.0;
        let f1 = f - y as f32;
        let mut f2 = crate::mathh::sqrt_f(f * f - f1 * f1);
        if f1 == 0.0 {
            f2 = f;
        } else if f1.abs() >= f {
            return 0.0;
        }
        f2 * 0.5
    }

    fn leaf_nodes<W: WorldAccess>(&mut self, w: &mut W) {
        self.b = (self.a as f64 * 0.618) as i32;
        if self.b >= self.a {
            self.b = self.a - 1;
        }
        let mut n = (1.382 + (1.0 * self.a as f64 / 13.0).powf(2.0)) as i32;
        if n < 1 {
            n = 1;
        }
        let trunk_top = self.oy + self.b;
        let mut k = self.a - LEAF_DIST;
        self.nodes.push((self.ox, self.oy + k, self.oz, trunk_top));
        while k >= 0 {
            let f = self.layer_size(k);
            if !(f < 0.0) {
                for _ in 0..n {
                    let d0 = 1.0 * f as f64 * (self.rng.next_float() as f64 + 0.328);
                    let d1 = (self.rng.next_float() * 2.0) as f64 * std::f64::consts::PI;
                    let d2 = d0 * d1.sin() + 0.5;
                    let d3 = d0 * d1.cos() + 0.5;
                    let p = (floor_d(self.ox as f64 + d2), floor_d(self.oy as f64 + (k - 1) as f64), floor_d(self.oz as f64 + d3));
                    let p2 = (p.0, p.1 + LEAF_DIST, p.2);
                    if check_line(w, p, p2) == -1 {
                        let dx = self.ox - p.0;
                        let dz = self.oz - p.2;
                        let d4 = p.1 as f64 - ((dx * dx + dz * dz) as f64).sqrt() * 0.381;
                        let j = if d4 > trunk_top as f64 { trunk_top } else { d4 as i32 };
                        let p3 = (self.ox, j, self.oz);
                        if check_line(w, p3, p) == -1 {
                            self.nodes.push((p.0, p.1, p.2, p3.1));
                        }
                    }
                }
            }
            k -= 1;
        }
    }
}

fn greatest(d: (i32, i32, i32)) -> i32 {
    let (x, y, z) = (d.0.abs(), d.1.abs(), d.2.abs());
    if z > x && z > y {
        z
    } else if y > x {
        y
    } else {
        x
    }
}

fn line_point(from: (i32, i32, i32), i: i32, f: (f32, f32, f32)) -> (i32, i32, i32) {
    let ax = (0.5f32 + i as f32 * f.0) as f64;
    let ay = (0.5f32 + i as f32 * f.1) as f64;
    let az = (0.5f32 + i as f32 * f.2) as f64;
    if ax == 0.0 && ay == 0.0 && az == 0.0 {
        return from;
    }
    (floor_d(from.0 as f64 + ax), floor_d(from.1 as f64 + ay), floor_d(from.2 as f64 + az))
}

/// aoi.a(cj,cj) — 막히면 그 단계, 아니면 -1
fn check_line<W: WorldAccess>(w: &mut W, from: (i32, i32, i32), to: (i32, i32, i32)) -> i32 {
    let d = (to.0 - from.0, to.1 - from.1, to.2 - from.2);
    let n = greatest(d);
    if n == 0 {
        return -1;
    }
    let f = (d.0 as f32 / n as f32, d.1 as f32 / n as f32, d.2 as f32 / n as f32);
    for i in 0..=n {
        let p = line_point(from, i, f);
        if !can_grow_into(w.get_block(p.0, p.1, p.2)) {
            return i;
        }
    }
    -1
}

fn limb<W: WorldAccess>(w: &mut W, from: (i32, i32, i32), to: (i32, i32, i32)) {
    let d = (to.0 - from.0, to.1 - from.1, to.2 - from.2);
    let n = greatest(d);
    let f = (d.0 as f32 / n as f32, d.1 as f32 / n as f32, d.2 as f32 / n as f32);
    for i in 0..=n {
        let p = line_point(from, i, f);
        let ax = (p.0 - from.0).abs();
        let az = (p.2 - from.2).abs();
        let m = ax.max(az);
        let mut axis = 0; // Y
        if m > 0 {
            if ax == m {
                axis = 4;
            } else if az == m {
                axis = 8;
            }
        }
        w.set_block(p.0, p.1, p.2, st(LOG, axis));
    }
}

fn cross_section<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32, f: f32) {
    let r = (f as f64 + 0.618) as i32;
    for dx in -r..=r {
        for dz in -r..=r {
            if ((dx.abs() as f64 + 0.5).powf(2.0) + (dz.abs() as f64 + 0.5).powf(2.0)) <= (f * f) as f64 && air_leaf(w, x + dx, y, z + dz) {
                w.set_block(x + dx, y, z + dz, LEAF_OAK);
            }
        }
    }
}
