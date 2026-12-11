//! 1.16.5 나머지 장식 — 대나무·덩굴·네더 장식(현무암·삼각주·버섯·덩굴)·큰 버섯.
//! 정품: cik Bamboo · clg Vines · cjo GlowstoneBlob · cil BasaltColumns · cim BasaltPillar · cjd Delta · ckn ReplaceBlobs ·
//! cjr HugeFungus · ckd NetherForestVegetation · cle TwistingVines · cli WeepingVines · cij/cjs/cjp HugeMushroom.

use super::deco::{uniform, P};
use super::feature::{add, provide, survives, DIRS};
use super::json::J;
use super::states::{self, S};
use super::terrain::Hm;
use super::{Ctx, R};

#[inline]
fn get(c: &Ctx, p: P) -> S {
    c.get(p.0, p.1, p.2)
}
#[inline]
fn set(c: &mut Ctx, p: P, s: S) {
    c.set(p.0, p.1, p.2, s)
}
#[inline]
fn air(c: &Ctx, p: P) -> bool {
    states::is_air(get(c, p))
}
/// afm.a(Random, min, max) nextInt
fn rint(r: &mut R, a: i32, b: i32) -> i32 {
    if a >= b {
        a
    } else {
        r.next_int(b - a + 1) + a
    }
}
fn manhattan(a: P, b: P) -> i32 {
    (a.0 - b.0).abs() + (a.1 - b.1).abs() + (a.2 - b.2).abs()
}

/// fx.a(fx, int, int, int) withinManhattan 차례
pub fn within_manhattan(p: P, xs: i32, ys: i32, zs: i32) -> Vec<P> {
    let total = xs + ys + zs;
    let mut out = Vec::new();
    let (mut depth, mut max_x, mut max_y, mut x, mut y) = (0, 0, 0, 0, 0);
    let mut cur = p;
    let mut mirror = false;
    loop {
        if mirror {
            mirror = false;
            cur.2 = p.2 - (cur.2 - p.2);
            out.push(cur);
            continue;
        }
        let mut found = None;
        while found.is_none() {
            if y > max_y {
                x += 1;
                if x > max_x {
                    depth += 1;
                    if depth > total {
                        return out;
                    }
                    max_x = xs.min(depth);
                    x = -max_x;
                }
                max_y = ys.min(depth - x.abs());
                y = -max_y;
            }
            let k = depth - x.abs() - y.abs();
            if k <= zs {
                mirror = k != 0;
                found = Some((p.0 + x, p.1 + y, p.2 + k));
            }
            y += 1;
        }
        cur = found.unwrap();
        out.push(cur);
    }
}

pub fn place(c: &mut Ctx, r: &mut R, t: &str, cf: &J, p: P) -> bool {
    match t {
        "bamboo" => bamboo(c, r, cf, p),
        "vines" => vines(c, r, p),
        "glowstone_blob" => glowstone(c, r, p),
        "basalt_columns" => basalt_columns(c, r, cf, p),
        "basalt_pillar" => basalt_pillar(c, r, p),
        "delta_feature" => delta(c, r, cf, p),
        "netherrack_replace_blobs" => replace_blobs(c, r, cf, p),
        "huge_fungus" => huge_fungus(c, r, cf, p),
        "nether_forest_vegetation" => nether_veg(c, r, cf, p),
        "twisting_vines" => twisting(c, r, p),
        "weeping_vines" => weeping(c, r, p),
        "huge_red_mushroom" | "huge_brown_mushroom" => mushroom(c, r, t == "huge_red_mushroom", cf, p),
        // fossil 은 정품 구조물 틀(jar)을 읽어야 함 — 구조물 단계에서 (미확인), 끝 차원 것은 이 레인 밖
        _ => false,
    }
}

/// cik BambooFeature
fn bamboo(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    if !air(c, p) {
        return false;
    }
    let base = states::with(states::with_i(states::with_i(states::st("bamboo"), "age", 1), "stage", 0), "leaves", "none");
    if !states::in_tag(get(c, add(p, (0, -1, 0))), "bamboo_plantable_on") {
        return true;
    }
    let large = states::with_i(states::with(base, "leaves", "large"), "stage", 1);
    let large0 = states::with(base, "leaves", "large");
    let small = states::with(base, "leaves", "small");
    let n = r.next_int(12) + 5;
    if r.next_float() < cf.get("probability").f() as f32 {
        let k = r.next_int(4) + 1;
        for x in p.0 - k..=p.0 + k {
            for z in p.2 - k..=p.2 + k {
                let (dx, dz) = (x - p.0, z - p.2);
                if dx * dx + dz * dz <= k * k {
                    let y = c.height(Hm::WorldSurface, x, z) - 1;
                    if super::feature::is_dirt(c.get(x, y, z)) {
                        c.set(x, y, z, states::st("podzol"));
                    }
                }
            }
        }
    }
    let mut q = p;
    let mut i = 0;
    while i < n && air(c, q) {
        set(c, q, base);
        q.1 += 1;
        i += 1;
    }
    if q.1 - p.1 >= 3 {
        set(c, q, large);
        q.1 -= 1;
        set(c, q, large0);
        q.1 -= 1;
        set(c, q, small);
    }
    true
}

/// clg VinesFeature — 붙을 면은 이웃 충돌 꽉참으로 본다 (cbi.a isAcceptableNeighbour, 미확인: 반블록 등)
fn vines(c: &mut Ctx, r: &mut R, p: P) -> bool {
    for y in 64..256 {
        let dx = r.next_int(4) - r.next_int(4);
        let dz = r.next_int(4) - r.next_int(4);
        let q = (p.0 + dx, y, p.2 + dz);
        if air(c, q) {
            // DOWN 빼고 UP NORTH SOUTH WEST EAST
            for (d, side) in [((0, 1, 0), "up"), ((0, 0, -1), "north"), ((0, 0, 1), "south"), ((-1, 0, 0), "west"), ((1, 0, 0), "east")] {
                if states::full_collision(get(c, add(q, d))) {
                    set(c, q, states::with_b(states::st("vine"), side, true));
                    break;
                }
            }
        }
    }
    true
}

/// cjo GlowstoneFeature
fn glowstone(c: &mut Ctx, r: &mut R, p: P) -> bool {
    if !air(c, p) {
        return false;
    }
    let up = get(c, add(p, (0, 1, 0)));
    if !(states::is(up, "netherrack") || states::is(up, "basalt") || states::is(up, "blackstone")) {
        return false;
    }
    let gs = states::st("glowstone");
    set(c, p, gs);
    for _ in 0..1500 {
        let q = add(p, (r.next_int(8) - r.next_int(8), -r.next_int(12), r.next_int(8) - r.next_int(8)));
        if air(c, q) {
            let mut n = 0;
            for d in DIRS {
                if states::is(get(c, add(q, d)), "glowstone") {
                    n += 1;
                }
                if n > 1 {
                    break;
                }
            }
            if n == 1 {
                set(c, q, gs);
            }
        }
    }
    true
}

fn basalt_blocked(s: S) -> bool {
    matches!(states::block_name(s), "lava" | "bedrock" | "magma_block" | "soul_sand" | "nether_bricks" | "nether_brick_fence" | "nether_brick_stairs" | "nether_wart" | "chest" | "spawner")
}
/// cil.a(bry, int, fx) isAirOrLavaOcean
fn air_or_lava_ocean(c: &Ctx, sea: i32, p: P) -> bool {
    let s = get(c, p);
    states::is_air(s) || states::is(s, "lava") && p.1 <= sea
}
/// cil.a(bry, int, fx.a) canPlaceAt
fn can_place_at(c: &Ctx, sea: i32, p: P) -> bool {
    if !air_or_lava_ocean(c, sea, p) {
        return false;
    }
    let b = get(c, add(p, (0, -1, 0)));
    !states::is_air(b) && !basalt_blocked(b)
}

/// cil BasaltColumnsFeature
fn basalt_columns(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let sea = c.sea();
    if !can_place_at(c, sea, p) {
        return false;
    }
    let h = uniform(cf.get("height"), r);
    let big = r.next_float() < 0.9;
    let rad = h.min(if big { 5 } else { 8 });
    let tries = if big { 50 } else { 15 };
    let mut any = false;
    let (sx, sy, sz) = (rad * 2 + 1, 1, rad * 2 + 1);
    for _ in 0..tries {
        let q = (p.0 - rad + r.next_int(sx), p.1 + r.next_int(sy), p.2 - rad + r.next_int(sz));
        let k = h - manhattan(q, p);
        if k >= 0 {
            let reach = uniform(cf.get("reach"), r);
            any |= basalt_cluster(c, sea, q, k, reach);
        }
    }
    any
}

fn basalt_cluster(c: &mut Ctx, sea: i32, p: P, h: i32, reach: i32) -> bool {
    let mut any = false;
    let basalt = states::st("basalt");
    for q in super::feature::between((p.0 - reach, p.1, p.2 - reach), (p.0 + reach, p.1, p.2 + reach)) {
        let d = manhattan(q, p);
        let found = if air_or_lava_ocean(c, sea, q) {
            // cil.a(bry, int, fx.a, int) findSurface — 아래로
            let mut m = q;
            let mut n = d;
            let mut res = None;
            while m.1 > 1 && n > 0 {
                n -= 1;
                if can_place_at(c, sea, m) {
                    res = Some(m);
                    break;
                }
                m.1 -= 1;
            }
            res
        } else {
            // cil.a(bry, fx.a, int) findAir — 위로
            let mut m = q;
            let mut n = d;
            let mut res = None;
            while m.1 < c.depth() && n > 0 {
                n -= 1;
                let s = get(c, m);
                if basalt_blocked(s) {
                    break;
                }
                if states::is_air(s) {
                    res = Some(m);
                    break;
                }
                m.1 += 1;
            }
            res
        };
        if let Some(mut m) = found {
            let mut k = h - d / 2;
            while k >= 0 {
                if air_or_lava_ocean(c, sea, m) {
                    set(c, m, basalt);
                    m.1 += 1;
                    any = true;
                } else {
                    if !states::is(get(c, m), "basalt") {
                        break;
                    }
                    m.1 += 1;
                }
                k -= 1;
            }
        }
    }
    any
}

/// cim BasaltPillarFeature
fn basalt_pillar(c: &mut Ctx, r: &mut R, p: P) -> bool {
    if !(air(c, p) && !air(c, add(p, (0, 1, 0)))) {
        return false;
    }
    let basalt = states::st("basalt");
    let mut q = p;
    let (mut n, mut s, mut w, mut e) = (true, true, true, true);
    let mut side = |c: &mut Ctx, r: &mut R, pp: P| {
        if r.next_int(10) != 0 {
            set(c, pp, basalt);
            true
        } else {
            false
        }
    };
    while air(c, q) {
        if !(0..256).contains(&q.1) {
            return true;
        }
        set(c, q, basalt);
        n = n && side(c, r, add(q, (0, 0, -1)));
        s = s && side(c, r, add(q, (0, 0, 1)));
        w = w && side(c, r, add(q, (-1, 0, 0)));
        e = e && side(c, r, add(q, (1, 0, 0)));
        q.1 -= 1;
    }
    let _ = (n, s, w, e);
    q.1 += 1;
    for d in [(0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)] {
        if r.next_bool() {
            set(c, add(q, d), basalt);
        }
    }
    q.1 -= 1;
    for a in -3i32..4 {
        for b in -3i32..4 {
            let k = a.abs() * b.abs();
            if r.next_int(10) < 10 - k {
                let mut m = add(q, (a, 0, b));
                let mut left = 3;
                while air(c, add(m, (0, -1, 0))) {
                    m.1 -= 1;
                    left -= 1;
                    if left <= 0 {
                        break;
                    }
                }
                if !air(c, add(m, (0, -1, 0))) {
                    set(c, m, basalt);
                }
            }
        }
    }
    true
}

/// cjd DeltaFeature
fn delta(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let contents = states::from_json(cf.get("contents"));
    let rim = states::from_json(cf.get("rim"));
    let mut any = false;
    let has_rim = r.next_double() < 0.9;
    let rx = if has_rim { uniform(cf.get("rim_size"), r) } else { 0 };
    let rz = if has_rim { uniform(cf.get("rim_size"), r) } else { 0 };
    let rim_ok = has_rim && rx != 0 && rz != 0;
    let sx = uniform(cf.get("size"), r);
    let sz = uniform(cf.get("size"), r);
    let m = sx.max(sz);
    let ok = |c: &Ctx, q: P| {
        let s = get(c, q);
        if states::block_of(s) == states::block_of(contents) {
            return false;
        }
        if matches!(states::block_name(s), "bedrock" | "nether_bricks" | "nether_brick_fence" | "nether_brick_stairs" | "nether_wart" | "chest" | "spawner") {
            return false;
        }
        for (i, d) in DIRS.iter().enumerate() {
            let a = air(c, add(q, *d));
            if a && i != 1 || !a && i == 1 {
                return false;
            }
        }
        true
    };
    for q in within_manhattan(p, sx, 0, sz) {
        if manhattan(q, p) > m {
            break;
        }
        if ok(c, q) {
            if rim_ok {
                any = true;
                set(c, q, rim);
            }
            let q2 = add(q, (rx, 0, rz));
            if ok(c, q2) {
                any = true;
                set(c, q2, contents);
            }
        }
    }
    any
}

/// ckn ReplaceBlobsFeature
fn replace_blobs(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let target = states::block_of(states::from_json(cf.get("target")));
    let st = states::from_json(cf.get("state"));
    let mut q = (p.0, p.1.clamp(1, c.depth() - 1), p.2);
    let found = loop {
        if q.1 <= 1 {
            break None;
        }
        if states::block_of(get(c, q)) == target {
            break Some(q);
        }
        q.1 -= 1;
    };
    let Some(o) = found else { return false };
    let k = uniform(cf.get("radius"), r);
    let mut any = false;
    for m in within_manhattan(o, k, k, k) {
        if manhattan(m, o) > k {
            break;
        }
        if states::block_of(get(c, m)) == target {
            set(c, m, st);
            any = true;
        }
    }
    any
}

/// cjr.a(bry, fx, boolean) isReplaceable
fn fungus_replaceable(c: &Ctx, p: P, plant: bool) -> bool {
    let s = get(c, p);
    states::mat_replaceable(s) || plant && states::mat(s) == "e"
}

/// cjr HugeFungusFeature (planted = 묘목에서 — 생성은 늘 false)
fn huge_fungus(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let base = states::block_of(states::from_json(cf.get("valid_base_block")));
    if states::block_of(get(c, add(p, (0, -1, 0)))) != base {
        return false;
    }
    let planted = cf.get("planted").b();
    let mut h = rint(r, 4, 13);
    if r.next_int(12) == 0 {
        h *= 2;
    }
    if !planted && p.1 + h + 1 >= c.depth() {
        return false;
    }
    let thick = !planted && r.next_float() < 0.06;
    set(c, p, 0);
    let stem = states::from_json(cf.get("stem_state"));
    let hat = states::from_json(cf.get("hat_state"));
    let decor = states::from_json(cf.get("decor_state"));
    // 줄기
    let k: i32 = if thick { 1 } else { 0 };
    for a in -k..=k {
        for b in -k..=k {
            let corner = thick && a.abs() == k && b.abs() == k;
            for y in 0..h {
                let q = add(p, (a, y, b));
                if fungus_replaceable(c, q, true) {
                    if planted {
                        set(c, q, stem);
                    } else if corner {
                        if r.next_float() < 0.1 {
                            set(c, q, stem);
                        }
                    } else {
                        set(c, q, stem);
                    }
                }
            }
        }
    }
    // 갓
    let wart = states::is(hat, "nether_wart_block");
    let cap = (r.next_int(1 + h / 3) + 5).min(h);
    let start = h - cap;
    for y in start..=h {
        let mut rad = if y < h - r.next_int(3) { 2 } else { 1 };
        if cap > 8 && y < start + 4 {
            rad = 3;
        }
        if thick {
            rad += 1;
        }
        for a in -rad..=rad {
            for b in -rad..=rad {
                let ea = a == -rad || a == rad;
                let eb = b == -rad || b == rad;
                let inner = !ea && !eb && y != h;
                let corner = ea && eb;
                let low = y < start + 3;
                let q = add(p, (a, y, b));
                if fungus_replaceable(c, q, false) {
                    if low {
                        if !inner {
                            // cjr.a(bry, Random, fx, ceh, boolean) placeHatDropBlock
                            if states::block_of(get(c, add(q, (0, -1, 0)))) == states::block_of(hat) {
                                set(c, q, hat);
                            } else if (r.next_float() as f64) < 0.15 {
                                set(c, q, hat);
                                if wart && r.next_int(11) == 0 {
                                    weeping_below(c, r, q);
                                }
                            }
                        }
                    } else if inner {
                        hat_block(c, r, q, hat, decor, 0.1, 0.2, if wart { 0.1 } else { 0.0 });
                    } else if corner {
                        hat_block(c, r, q, hat, decor, 0.01, 0.7, if wart { 0.083 } else { 0.0 });
                    } else {
                        hat_block(c, r, q, hat, decor, 5.0E-4, 0.98, if wart { 0.07 } else { 0.0 });
                    }
                }
            }
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn hat_block(c: &mut Ctx, r: &mut R, q: P, hat: S, decor: S, a: f32, b: f32, v: f32) {
    if r.next_float() < a {
        set(c, q, decor);
    } else if r.next_float() < b {
        set(c, q, hat);
        if r.next_float() < v {
            weeping_below(c, r, q);
        }
    }
}

/// cjr.a(fx, bry, Random) tryPlaceWeepingVines
fn weeping_below(c: &mut Ctx, r: &mut R, p: P) {
    let q = add(p, (0, -1, 0));
    if air(c, q) {
        let mut n = rint(r, 1, 5);
        if r.next_int(7) == 0 {
            n *= 2;
        }
        weeping_column(c, r, q, n, 23, 25);
    }
}

/// cli.a(bry, Random, fx.a, int, int, int) placeWeepingVinesColumn
fn weeping_column(c: &mut Ctx, r: &mut R, p: P, n: i32, lo: i32, hi: i32) {
    let mut q = p;
    for i in 0..=n {
        if air(c, q) {
            if i == n || !air(c, add(q, (0, -1, 0))) {
                let a = rint(r, lo, hi);
                set(c, q, states::with_i(states::st("weeping_vines"), "age", a));
                break;
            }
            set(c, q, states::st("weeping_vines_plant"));
        }
        q.1 -= 1;
    }
}

/// ckd NetherForestVegetationFeature
fn nether_veg(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let (w, h) = (8, 4);
    if !states::in_tag(get(c, add(p, (0, -1, 0))), "nylium") {
        return false;
    }
    if !(p.1 >= 1 && p.1 + 1 < 256) {
        return false;
    }
    let mut n = 0;
    for _ in 0..w * w {
        let q = add(p, (r.next_int(w) - r.next_int(w), r.next_int(h) - r.next_int(h), r.next_int(w) - r.next_int(w)));
        let s = provide(cf.get("state_provider"), r, q);
        if air(c, q) && q.1 > 0 && survives(c, s, q) {
            set(c, q, s);
            n += 1;
        }
    }
    n > 0
}

/// cle TwistingVinesFeature
fn twisting(c: &mut Ctx, r: &mut R, p: P) -> bool {
    let (a, b, cc) = (8, 4, 8);
    if tw_invalid(c, p) {
        return false;
    }
    for _ in 0..a * a {
        let mut q = add(p, (rint(r, -a, a), rint(r, -b, b), rint(r, -a, a)));
        // findFirstAirBlockAboveGround — q 를 바꾼다
        let ok = loop {
            q.1 -= 1;
            if !(0..256).contains(&q.1) {
                break false;
            }
            if !air(c, q) {
                q.1 += 1;
                break true;
            }
        };
        if ok && !tw_invalid(c, q) {
            let mut n = rint(r, 1, cc);
            if r.next_int(6) == 0 {
                n *= 2;
            }
            if r.next_int(5) == 0 {
                n = 1;
            }
            let mut m = q;
            for i in 1..=n {
                if air(c, m) {
                    if i == n || !air(c, add(m, (0, 1, 0))) {
                        let ag = rint(r, 17, 25);
                        set(c, m, states::with_i(states::st("twisting_vines"), "age", ag));
                        break;
                    }
                    set(c, m, states::st("twisting_vines_plant"));
                }
                m.1 += 1;
            }
        }
    }
    true
}
fn tw_invalid(c: &Ctx, p: P) -> bool {
    if !air(c, p) {
        return true;
    }
    let b = get(c, add(p, (0, -1, 0)));
    !states::is(b, "netherrack") && !states::is(b, "warped_nylium") && !states::is(b, "warped_wart_block")
}

/// cli WeepingVinesFeature
fn weeping(c: &mut Ctx, r: &mut R, p: P) -> bool {
    if !air(c, p) {
        return false;
    }
    let up = get(c, add(p, (0, 1, 0)));
    if !states::is(up, "netherrack") && !states::is(up, "nether_wart_block") {
        return false;
    }
    let wb = states::st("nether_wart_block");
    set(c, p, wb);
    for _ in 0..200 {
        let q = add(p, (r.next_int(6) - r.next_int(6), r.next_int(2) - r.next_int(5), r.next_int(6) - r.next_int(6)));
        if air(c, q) {
            let mut n = 0;
            for d in DIRS {
                let s = get(c, add(q, d));
                if states::is(s, "netherrack") || states::is(s, "nether_wart_block") {
                    n += 1;
                }
                if n > 1 {
                    break;
                }
            }
            if n == 1 {
                set(c, q, wb);
            }
        }
    }
    for _ in 0..100 {
        let q = add(p, (r.next_int(8) - r.next_int(8), r.next_int(2) - r.next_int(7), r.next_int(8) - r.next_int(8)));
        if air(c, q) {
            let s = get(c, add(q, (0, 1, 0)));
            if states::is(s, "netherrack") || states::is(s, "nether_wart_block") {
                let mut n = rint(r, 1, 8);
                if r.next_int(6) == 0 {
                    n *= 2;
                }
                if r.next_int(5) == 0 {
                    n = 1;
                }
                weeping_column(c, r, q, n, 17, 25);
            }
        }
    }
    true
}

/// cij AbstractHugeMushroomFeature (+ cjs 빨강 · cjp 갈색 갓)
fn mushroom(c: &mut Ctx, r: &mut R, red: bool, cf: &J, p: P) -> bool {
    let mut h = r.next_int(3) + 4;
    if r.next_int(12) == 0 {
        h *= 2;
    }
    let fr = cf.get("foliage_radius").i();
    let radius_at = |y: i32| -> i32 {
        if red {
            if y < -1 && y >= -4 || y == -1 {
                fr
            } else {
                0
            }
        } else if y <= 3 {
            0
        } else {
            fr
        }
    };
    // isValidPosition
    if !(p.1 >= 1 && p.1 + h + 1 < 256) {
        return false;
    }
    let below = get(c, add(p, (0, -1, 0)));
    if !super::feature::is_dirt(below) && !states::in_tag(below, "mushroom_grow_block") {
        return false;
    }
    for y in 0..=h {
        let k = radius_at(y);
        for a in -k..=k {
            for b in -k..=k {
                let s = get(c, add(p, (a, y, b)));
                if !states::is_air(s) && !states::in_tag(s, "leaves") {
                    return false;
                }
            }
        }
    }
    // 갓
    let capj = cf.get("cap_provider");
    if red {
        for y in h - 3..=h {
            let k = if y < h { fr } else { fr - 1 };
            let k2 = fr - 2;
            for a in -k..=k {
                for b in -k..=k {
                    let ea = a == -k || a == k;
                    let eb = b == -k || b == k;
                    if y >= h || ea != eb {
                        let q = add(p, (a, y, b));
                        if !states::solid_render(get(c, q)) {
                            let mut s = provide(capj, r, p);
                            s = states::with_b(s, "up", y >= h - 1);
                            s = states::with_b(s, "west", a < -k2);
                            s = states::with_b(s, "east", a > k2);
                            s = states::with_b(s, "north", b < -k2);
                            s = states::with_b(s, "south", b > k2);
                            set(c, q, s);
                        }
                    }
                }
            }
        }
    } else {
        let k = fr;
        for a in -k..=k {
            for b in -k..=k {
                let (w, e, n, s_) = (a == -k, a == k, b == -k, b == k);
                let ea = w || e;
                let eb = n || s_;
                if !ea || !eb {
                    let q = add(p, (a, h, b));
                    if !states::solid_render(get(c, q)) {
                        let west = w || eb && a == 1 - k;
                        let east = e || eb && a == k - 1;
                        let north = n || ea && b == 1 - k;
                        let south = s_ || ea && b == k - 1;
                        let mut s = provide(capj, r, p);
                        s = states::with_b(s, "west", west);
                        s = states::with_b(s, "east", east);
                        s = states::with_b(s, "north", north);
                        s = states::with_b(s, "south", south);
                        set(c, q, s);
                    }
                }
            }
        }
    }
    // 줄기
    for y in 0..h {
        let q = add(p, (0, y, 0));
        if !states::solid_render(get(c, q)) {
            let s = provide(cf.get("stem_provider"), r, p);
            set(c, q, s);
        }
    }
    true
}
