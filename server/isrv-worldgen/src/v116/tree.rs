//! 1.16.5 나무 — 정품 cld TreeFeature, cpb 줄기(trunkplacers), cnl 잎(foliageplacers), cor 꾸밈(treedecorators),
//! cnb 크기(featuresize). 정품은 통나무·잎 자리를 HashSet<BlockPos> 에 모아 높이로 정렬해 꾸밈에 넘기므로
//! (같은 높이 안에서는 해시 차례) [`JSet`] 이 java.util.HashSet 의 차례를 흉내 낸다.

use super::deco::{uniform, P};
use super::feature::{self, add, HNAME, HORIZ};
use super::json::J;
use super::states::{self, S};
use super::terrain::Hm;
use super::{Ctx, Tile, R};
use std::collections::HashSet;

/// java.util.HashSet<BlockPos> 차례 흉내 (지우기 없음 · 같은 통 8 개 넘는 나무화는 없다고 봄)
#[derive(Default)]
pub struct JSet {
    v: Vec<P>,
    has: HashSet<P>,
}
impl JSet {
    pub fn add(&mut self, p: P) {
        if self.has.insert(p) {
            self.v.push(p);
        }
    }
    pub fn contains(&self, p: &P) -> bool {
        self.has.contains(p)
    }
    pub fn is_empty(&self) -> bool {
        self.v.is_empty()
    }
    /// 정품 순회 차례
    pub fn order(&self) -> Vec<P> {
        let mut cap = 16usize;
        while self.v.len() > cap * 3 / 4 {
            cap *= 2;
        }
        let hash = |p: &P| {
            let h = (p.1.wrapping_add(p.2.wrapping_mul(31))).wrapping_mul(31).wrapping_add(p.0);
            ((h ^ ((h as u32) >> 16) as i32) as u32 as usize) & (cap - 1)
        };
        let mut v = self.v.clone();
        v.sort_by_key(hash);
        v
    }
}

/// cra BoundingBox (getUnknownBox 에서 늘림)
struct BBox {
    x0: i32,
    x1: i32,
}
impl BBox {
    fn grow(&mut self, p: P) {
        self.x0 = self.x0.min(p.0);
        self.x1 = self.x1.max(p.0);
    }
}

struct T<'a> {
    cf: &'a J,
    logs: JSet,
    leaves: JSet,
    decos: JSet,
    bb: BBox,
}

// ---- cld 판정들 ----
fn is_air_or_leaves(s: S) -> bool {
    states::is_air(s) || states::in_tag(s, "leaves")
}
/// cld.e validTreePos
fn valid_pos(c: &Ctx, p: P) -> bool {
    let s = c.get(p.0, p.1, p.2);
    is_air_or_leaves(s) || states::mat(s) == "g" || states::is(s, "water")
}
/// cld.c isFree
fn is_free(c: &Ctx, p: P) -> bool {
    valid_pos(c, p) || states::in_tag(c.get(p.0, p.1, p.2), "logs")
}
fn is_vine(c: &Ctx, p: P) -> bool {
    states::is(c.get(p.0, p.1, p.2), "vine")
}
fn is_ground(c: &Ctx, p: P) -> bool {
    let s = c.get(p.0, p.1, p.2);
    feature::is_dirt(s) || states::is(s, "farmland")
}

impl T<'_> {
    /// cpb.a(bsb, Random, fx, Set, cra, cmz) placeLog
    fn log(&mut self, c: &mut Ctx, r: &mut R, p: P) -> bool {
        if valid_pos(c, p) {
            let s = feature::provide(self.cf.get("trunk_provider"), r, p);
            c.set(p.0, p.1, p.2, s);
            self.bb.grow(p);
            self.logs.add(p);
            true
        } else {
            false
        }
    }
    fn log_with(&mut self, c: &mut Ctx, p: P, s: S) {
        c.set(p.0, p.1, p.2, s);
        self.bb.grow(p);
        self.logs.add(p);
    }
    /// placeLogIfFree
    fn log_if_free(&mut self, c: &mut Ctx, r: &mut R, p: P) {
        if is_free(c, p) {
            self.log(c, r, p);
        }
    }
    /// cpb.a(bsb, fx) setDirtAt
    fn dirt(&mut self, c: &mut Ctx, p: P) {
        let s = c.get(p.0, p.1, p.2);
        if !(feature::is_dirt(s) && !states::is(s, "grass_block") && !states::is(s, "mycelium")) {
            c.set(p.0, p.1, p.2, states::c().dirt);
        }
    }
}

/// cnl.b FoliageAttachment
#[derive(Clone, Copy)]
struct Att {
    p: P,
    r: i32,
    double: bool,
}

/// cpb 줄기 → 잎 자리들
fn trunk(t: &mut T, c: &mut Ctx, r: &mut R, h: i32, p: P) -> Vec<Att> {
    let tp = t.cf.get("trunk_placer");
    let below = add(p, (0, -1, 0));
    match tp.get("type").id() {
        "straight_trunk_placer" => {
            t.dirt(c, below);
            for i in 0..h {
                t.log(c, r, add(p, (0, i, 0)));
            }
            vec![Att { p: add(p, (0, h, 0)), r: 0, double: false }]
        }
        "forking_trunk_placer" => {
            t.dirt(c, below);
            let mut out = Vec::new();
            let d = r.next_int(4) as usize;
            let bend = h - r.next_int(4) - 1;
            let mut left = 3 - r.next_int(3);
            let (mut x, mut z) = (p.0, p.2);
            let mut top = 0;
            for i in 0..h {
                let y = p.1 + i;
                if i >= bend && left > 0 {
                    x += HORIZ[d].0;
                    z += HORIZ[d].2;
                    left -= 1;
                }
                if t.log(c, r, (x, y, z)) {
                    top = y + 1;
                }
            }
            out.push(Att { p: (x, top, z), r: 1, double: false });
            let (mut x, mut z) = (p.0, p.2);
            let d2 = r.next_int(4) as usize;
            if d2 != d {
                let start = bend - r.next_int(2) - 1;
                let mut n = 1 + r.next_int(3);
                top = 0;
                let mut i = start;
                while i < h && n > 0 {
                    if i >= 1 {
                        let y = p.1 + i;
                        x += HORIZ[d2].0;
                        z += HORIZ[d2].2;
                        if t.log(c, r, (x, y, z)) {
                            top = y + 1;
                        }
                    }
                    i += 1;
                    n -= 1;
                }
                if top > 1 {
                    out.push(Att { p: (x, top, z), r: 0, double: false });
                }
            }
            out
        }
        "giant_trunk_placer" | "mega_jungle_trunk_placer" => {
            t.dirt(c, below);
            t.dirt(c, add(below, (1, 0, 0)));
            t.dirt(c, add(below, (0, 0, 1)));
            t.dirt(c, add(below, (1, 0, 1)));
            for i in 0..h {
                t.log_if_free(c, r, add(p, (0, i, 0)));
                if i < h - 1 {
                    t.log_if_free(c, r, add(p, (1, i, 0)));
                    t.log_if_free(c, r, add(p, (1, i, 1)));
                    t.log_if_free(c, r, add(p, (0, i, 1)));
                }
            }
            let mut out = vec![Att { p: add(p, (0, h, 0)), r: 0, double: true }];
            if tp.get("type").id() == "mega_jungle_trunk_placer" {
                let mut y = h - 2 - r.next_int(4);
                while y > h / 2 {
                    let a = r.next_float() * (std::f64::consts::PI * 2.0) as f32;
                    let (mut dx, mut dz) = (0, 0);
                    for k in 0..5 {
                        dx = (1.5f32 + crate::mathh::cos(a) * k as f32) as i32;
                        dz = (1.5f32 + crate::mathh::sin(a) * k as f32) as i32;
                        t.log(c, r, add(p, (dx, y - 3 + k / 2, dz)));
                    }
                    out.push(Att { p: add(p, (dx, y, dz)), r: -2, double: false });
                    y -= 2 + r.next_int(4);
                }
            }
            out
        }
        "dark_oak_trunk_placer" => {
            let mut out = Vec::new();
            t.dirt(c, below);
            t.dirt(c, add(below, (1, 0, 0)));
            t.dirt(c, add(below, (0, 0, 1)));
            t.dirt(c, add(below, (1, 0, 1)));
            let d = r.next_int(4) as usize;
            let bend = h - r.next_int(4);
            let mut left = 2 - r.next_int(3);
            let (x0, y0, z0) = p;
            let (mut x, mut z) = (x0, z0);
            let top = y0 + h - 1;
            for i in 0..h {
                if i >= bend && left > 0 {
                    x += HORIZ[d].0;
                    z += HORIZ[d].2;
                    left -= 1;
                }
                let q = (x, y0 + i, z);
                let s = c.get(q.0, q.1, q.2);
                if states::is_air(s) || states::in_tag(s, "leaves") {
                    t.log(c, r, q);
                    t.log(c, r, add(q, (1, 0, 0)));
                    t.log(c, r, add(q, (0, 0, 1)));
                    t.log(c, r, add(q, (1, 0, 1)));
                }
            }
            out.push(Att { p: (x, top, z), r: 0, double: true });
            for a in -1..=2 {
                for b in -1..=2 {
                    if (a < 0 || a > 1 || b < 0 || b > 1) && r.next_int(3) <= 0 {
                        let n = r.next_int(3) + 2;
                        for k in 0..n {
                            t.log(c, r, (x0 + a, top - k - 1, z0 + b));
                        }
                        out.push(Att { p: (x + a, top, z + b), r: 0, double: false });
                    }
                }
            }
            out
        }
        "fancy_trunk_placer" => fancy_trunk(t, c, r, h, p),
        _ => Vec::new(),
    }
}

/// cow FancyTrunkPlacer
fn fancy_trunk(t: &mut T, c: &mut Ctx, r: &mut R, h: i32, p: P) -> Vec<Att> {
    let n = h + 2;
    let tr = (n as f64 * 0.618).floor() as i32;
    if !t.cf.get("from_sapling").b() {
        t.dirt(c, add(p, (0, -1, 0)));
    }
    let per = 1.min((1.382 + (n as f64 / 13.0).powf(2.0)).floor() as i32);
    let top = p.1 + tr;
    let mut k = n - 5;
    // (잎 자리, 가지 밑동 높이)
    let mut list: Vec<(P, i32)> = vec![(add(p, (0, k, 0)), top)];
    while k >= 0 {
        let f = fancy_shape(n, k);
        if f >= 0.0 {
            for _ in 0..per {
                let d = 1.0 * f as f64 * (r.next_float() as f64 + 0.328);
                let a = (r.next_float() * 2.0) as f64 * std::f64::consts::PI;
                let ox = d * a.sin() + 0.5;
                let oz = d * a.cos() + 0.5;
                let q = (
                    super::noise::floor(p.0 as f64 + ox),
                    super::noise::floor(p.1 as f64 + (k - 1) as f64),
                    super::noise::floor(p.2 as f64 + oz),
                );
                let q5 = add(q, (0, 5, 0));
                if fancy_line(t, c, r, q, q5, false) {
                    let (dx, dz) = (p.0 - q.0, p.2 - q.2);
                    let yy = q.1 as f64 - ((dx * dx + dz * dz) as f64).sqrt() * 0.381;
                    let by = if yy > top as f64 { top } else { yy as i32 };
                    let base = (p.0, by, p.2);
                    if fancy_line(t, c, r, base, q, false) {
                        list.push((q, base.1));
                    }
                }
            }
        }
        k -= 1;
    }
    fancy_line(t, c, r, p, add(p, (0, tr, 0)), true);
    for &(q, by) in &list {
        let b = (p.0, by, p.2);
        if b != q && (by - p.1) as f64 >= n as f64 * 0.2 {
            fancy_line(t, c, r, b, q, true);
        }
    }
    // cow.a(int, int) trimBranches — 가지 밑동 높이로 거른다
    list.iter().filter(|(_, by)| (by - p.1) as f64 >= n as f64 * 0.2).map(|(q, _)| Att { p: *q, r: 0, double: false }).collect()
}

fn fancy_shape(n: i32, k: i32) -> f32 {
    if (k as f32) < n as f32 * 0.3 {
        return -1.0;
    }
    let a = n as f32 / 2.0;
    let b = a - k as f32;
    let mut v = ((a * a - b * b) as f64).sqrt() as f32;
    if b == 0.0 {
        v = a;
    } else if b.abs() >= a {
        return 0.0;
    }
    v * 0.5
}

/// cow.a(…, fx from, fx to, boolean place, …) makeLimb
fn fancy_line(t: &mut T, c: &mut Ctx, r: &mut R, a: P, b: P, place: bool) -> bool {
    if !place && a == b {
        return true;
    }
    let d = (b.0 - a.0, b.1 - a.1, b.2 - a.2);
    let steps = d.0.abs().max(d.1.abs()).max(d.2.abs());
    let (fx, fy, fz) = (d.0 as f32 / steps as f32, d.1 as f32 / steps as f32, d.2 as f32 / steps as f32);
    for i in 0..=steps {
        let q = (
            super::noise::floor(a.0 as f64 + (0.5f32 + i as f32 * fx) as f64),
            super::noise::floor(a.1 as f64 + (0.5f32 + i as f32 * fy) as f64),
            super::noise::floor(a.2 as f64 + (0.5f32 + i as f32 * fz) as f64),
        );
        if place {
            let (ax, az) = ((q.0 - a.0).abs(), (q.2 - a.2).abs());
            let m = ax.max(az);
            let axis = if m > 0 { if ax == m { "x" } else { "z" } } else { "y" };
            let s = states::with(feature::provide(t.cf.get("trunk_provider"), r, q), "axis", axis);
            t.log_with(c, q, s);
        } else if !is_free(c, q) {
            return false;
        }
    }
    true
}

// ---- cnl 잎 ----

/// 잎 하나의 모양 판정 (cnl.a(Random, dx, y, dz, radius, double) shouldSkipLocation)
fn skip(kind: &str, r: &mut R, dx: i32, y: i32, dz: i32, rad: i32, double: bool) -> bool {
    match kind {
        "blob_foliage_placer" => dx == rad && dz == rad && (r.next_int(2) == 0 || y == 0),
        "bush_foliage_placer" => dx == rad && dz == rad && r.next_int(2) == 0,
        "fancy_foliage_placer" => (dx as f32 + 0.5) * (dx as f32 + 0.5) + (dz as f32 + 0.5) * (dz as f32 + 0.5) > (rad * rad) as f32,
        "spruce_foliage_placer" | "pine_foliage_placer" => dx == rad && dz == rad && rad > 0,
        "acacia_foliage_placer" => {
            if y == 0 {
                (dx > 1 || dz > 1) && dx != 0 && dz != 0
            } else {
                dx == rad && dz == rad && rad > 0
            }
        }
        "jungle_foliage_placer" | "mega_pine_foliage_placer" => {
            if dx + dz >= 7 {
                true
            } else {
                dx * dx + dz * dz > rad * rad
            }
        }
        "dark_oak_foliage_placer" => {
            if y == -1 && !double {
                dx == rad && dz == rad
            } else if y == 1 {
                dx + dz > rad * 2 - 2
            } else {
                false
            }
        }
        _ => false,
    }
}

/// cnl.b(…) shouldSkipLocationSigned
fn skip_signed(kind: &str, r: &mut R, dx: i32, y: i32, dz: i32, rad: i32, double: bool) -> bool {
    if kind == "dark_oak_foliage_placer" && !(y != 0 || !double || dx != -rad && dx < rad || dz != -rad && dz < rad) {
        return true;
    }
    let (a, b) = if double { (dx.abs().min((dx - 1).abs()), dz.abs().min((dz - 1).abs())) } else { (dx.abs(), dz.abs()) };
    skip(kind, r, a, y, b, rad, double)
}

/// cnl.a(bsb, Random, cmz, fx, int radius, Set, int y, boolean double, cra) placeLeavesRow
fn row(t: &mut T, c: &mut Ctx, r: &mut R, kind: &str, p: P, rad: i32, y: i32, double: bool) {
    let e = if double { 1 } else { 0 };
    for dx in -rad..=rad + e {
        for dz in -rad..=rad + e {
            if !skip_signed(kind, r, dx, y, dz, rad, double) {
                let q = add(p, (dx, y, dz));
                if valid_pos(c, q) {
                    let s = feature::provide(t.cf.get("leaves_provider"), r, q);
                    c.set(q.0, q.1, q.2, s);
                    t.bb.grow(q);
                    t.leaves.add(q);
                }
            }
        }
    }
}

/// cnl.a(…) createFoliage — offset(f) 를 뽑고 모양별 배치
#[allow(clippy::too_many_arguments)]
fn foliage(t: &mut T, c: &mut Ctx, r: &mut R, fp: &J, a: Att, fh: i32, frad: i32) {
    let kind = fp.get("type").id().to_string();
    let k = kind.as_str();
    let off = uniform(fp.get("offset"), r);
    match k {
        // cnh · cni(bush) · cnk(fancy)
        "blob_foliage_placer" | "bush_foliage_placer" | "fancy_foliage_placer" => {
            let mut y = off;
            while y >= off - fh {
                let rr = match k {
                    "blob_foliage_placer" => (frad + a.r - 1 - y / 2).max(0),
                    "bush_foliage_placer" => frad + a.r - 1 - y,
                    _ => frad + if y != off && y != off - fh { 1 } else { 0 },
                };
                row(t, c, r, k, a.p, rr, y, a.double);
                y -= 1;
            }
        }
        // cnq
        "spruce_foliage_placer" => {
            let mut rr = r.next_int(2);
            let mut lim = 1;
            let mut next = 0;
            let mut y = off;
            while y >= -fh {
                row(t, c, r, k, a.p, rr, y, a.double);
                if rr >= lim {
                    rr = next;
                    next = 1;
                    lim = (lim + 1).min(frad + a.r);
                } else {
                    rr += 1;
                }
                y -= 1;
            }
        }
        // cnp
        "pine_foliage_placer" => {
            let mut rr = 0;
            let mut y = off;
            while y >= off - fh {
                row(t, c, r, k, a.p, rr, y, a.double);
                if rr >= 1 && y == off - fh + 1 {
                    rr -= 1;
                } else if rr < frad + a.r {
                    rr += 1;
                }
                y -= 1;
            }
        }
        // cng
        "acacia_foliage_placer" => {
            let q = add(a.p, (0, off, 0));
            row(t, c, r, k, q, frad + a.r, -1 - fh, a.double);
            row(t, c, r, k, q, frad - 1, -fh, a.double);
            row(t, c, r, k, q, frad + a.r - 1, 0, a.double);
        }
        // cnj
        "dark_oak_foliage_placer" => {
            let q = add(a.p, (0, off, 0));
            if a.double {
                row(t, c, r, k, q, frad + 2, -1, true);
                row(t, c, r, k, q, frad + 3, 0, true);
                row(t, c, r, k, q, frad + 2, 1, true);
                if r.next_bool() {
                    row(t, c, r, k, q, frad, 2, true);
                }
            } else {
                row(t, c, r, k, q, frad + 2, -1, false);
                row(t, c, r, k, q, frad + 1, 0, false);
            }
        }
        // cnn
        "jungle_foliage_placer" => {
            let n = if a.double { fh } else { 1 + r.next_int(2) };
            let mut y = off;
            while y >= off - n {
                let rr = frad + a.r + 1 - y;
                row(t, c, r, k, a.p, rr, y, a.double);
                y -= 1;
            }
        }
        // cno
        "mega_pine_foliage_placer" => {
            let mut prev = 0;
            let mut y = a.p.1 - fh + off;
            while y <= a.p.1 + off {
                let d = a.p.1 - y;
                let v = frad + a.r + (d as f32 / fh as f32 * 3.5).floor() as i32;
                let rr = if d > 0 && v == prev && (y & 1) == 0 { v + 1 } else { v };
                row(t, c, r, k, (a.p.0, y, a.p.2), rr, 0, a.double);
                prev = v;
                y += 1;
            }
        }
        _ => {}
    }
}

/// cnl.a(Random, int height, cmz) foliageHeight
fn foliage_height(fp: &J, r: &mut R, h: i32) -> i32 {
    match fp.get("type").id() {
        "blob_foliage_placer" | "bush_foliage_placer" | "fancy_foliage_placer" => fp.get("height").i(),
        "spruce_foliage_placer" => 4.max(h - uniform(fp.get("trunk_height"), r)),
        "pine_foliage_placer" => uniform(fp.get("height"), r),
        "acacia_foliage_placer" => 0,
        "dark_oak_foliage_placer" => 4,
        "jungle_foliage_placer" => fp.get("height").i(),
        "mega_pine_foliage_placer" => uniform(fp.get("crown_height"), r),
        _ => 0,
    }
}
/// cnl.a(Random, int) foliageRadius
fn foliage_radius(fp: &J, r: &mut R, h: i32) -> i32 {
    let v = uniform(fp.get("radius"), r);
    if fp.get("type").id() == "pine_foliage_placer" {
        v + r.next_int(h + 1)
    } else {
        v
    }
}

/// cnb.a(int height, int y) getSizeAtHeight
fn size_at(ms: &J, h: i32, y: i32) -> i32 {
    match ms.get("type").id() {
        "three_layers_feature_size" => {
            if y < ms.get("limit").i() {
                ms.get("lower_size").i()
            } else if y >= h - ms.get("upper_limit").i() {
                ms.get("upper_size").i()
            } else {
                ms.get("middle_size").i()
            }
        }
        _ => {
            if y < ms.get("limit").i() {
                ms.get("lower_size").i()
            } else {
                ms.get("upper_size").i()
            }
        }
    }
}

/// cld.a(…) doPlace
fn do_place(t: &mut T, c: &mut Ctx, r: &mut R, p: P) -> bool {
    let cf = t.cf;
    let tp = cf.get("trunk_placer");
    let h = tp.get("base_height").i() + r.next_int(tp.get("height_rand_a").i() + 1) + r.next_int(tp.get("height_rand_b").i() + 1);
    let fp = cf.get("foliage_placer");
    let fh = foliage_height(fp, r, h);
    let frad = foliage_radius(fp, r, h - fh);
    let base = if !cf.get("from_sapling").b() {
        let of = c.height(Hm::OceanFloor, p.0, p.2);
        let ws = c.height(Hm::WorldSurface, p.0, p.2);
        if ws - of > cf.get("max_water_depth").i() {
            return false;
        }
        let y = match Hm::by_name(cf.get("heightmap").s()) {
            Hm::OceanFloor => of,
            Hm::WorldSurface => ws,
            t => c.height(t, p.0, p.2),
        };
        (p.0, y, p.2)
    } else {
        p
    };
    if base.1 < 1 || base.1 + h + 1 > 256 {
        return false;
    }
    if !is_ground(c, add(base, (0, -1, 0))) {
        return false;
    }
    let ms = cf.get("minimum_size");
    let clip = if ms.has("min_clipped_height") { Some(ms.get("min_clipped_height").i()) } else { None };
    let free = max_free(c, cf, h, base);
    if free >= h || clip.is_some_and(|m| free >= m) {
        let atts = trunk(t, c, r, free, base);
        for a in atts {
            foliage(t, c, r, fp, a, fh, frad);
        }
        true
    } else {
        false
    }
}

/// cld.a(bsc, int, fx, cmz) getMaxFreeTreeHeight
fn max_free(c: &Ctx, cf: &J, h: i32, p: P) -> i32 {
    let ms = cf.get("minimum_size");
    let iv = cf.get("ignore_vines").b();
    for y in 0..=h + 1 {
        let k = size_at(ms, h, y);
        for dx in -k..=k {
            for dz in -k..=k {
                let q = add(p, (dx, y, dz));
                if !is_free(c, q) || !iv && is_vine(c, q) {
                    return y - 2;
                }
            }
        }
    }
    h
}

/// cld TreeFeature.place
pub fn place(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let mut t = T { cf, logs: JSet::default(), leaves: JSet::default(), decos: JSet::default(), bb: BBox { x0: i32::MAX, x1: i32::MIN } };
    let ok = do_place(&mut t, c, r, p);
    if !(t.bb.x0 <= t.bb.x1 && ok && !t.logs.is_empty()) {
        return false;
    }
    let decs = cf.get("decorators").arr();
    if !decs.is_empty() {
        let mut logs = t.logs.order();
        let mut leaves = t.leaves.order();
        logs.sort_by_key(|q| q.1);
        leaves.sort_by_key(|q| q.1);
        for d in decs {
            decorate(&mut t, c, r, d, &logs, &leaves);
        }
    }
    update_leaves(&t, c);
    true
}

fn vine(t: &mut T, c: &mut Ctx, p: P, side: &str) {
    let s = states::with_b(states::st("vine"), side, true);
    c.set(p.0, p.1, p.2, s);
    t.decos.add(p);
}

/// cor TreeDecorator.place
fn decorate(t: &mut T, c: &mut Ctx, r: &mut R, d: &J, logs: &[P], leaves: &[P]) {
    match d.get("type").id() {
        // cot
        "trunk_vine" => {
            for &q in logs {
                for (off, side) in [((-1, 0, 0), "east"), ((1, 0, 0), "west"), ((0, 0, -1), "south"), ((0, 0, 1), "north")] {
                    if r.next_int(3) > 0 {
                        let v = add(q, off);
                        if c.is_air(v.0, v.1, v.2) {
                            vine(t, c, v, side);
                        }
                    }
                }
            }
        }
        // coq
        "leave_vine" => {
            for &q in leaves {
                for (off, side) in [((-1, 0, 0), "east"), ((1, 0, 0), "west"), ((0, 0, -1), "south"), ((0, 0, 1), "north")] {
                    if r.next_int(4) == 0 {
                        let v = add(q, off);
                        if c.is_air(v.0, v.1, v.2) {
                            vine(t, c, v, side);
                            let mut n = 4;
                            let mut w = add(v, (0, -1, 0));
                            while c.is_air(w.0, w.1, w.2) && n > 0 {
                                vine(t, c, w, side);
                                w = add(w, (0, -1, 0));
                                n -= 1;
                            }
                        }
                    }
                }
            }
        }
        // cop
        "cocoa" => {
            if r.next_float() >= d.get("probability").f() as f32 {
                return;
            }
            let y0 = logs[0].1;
            for &q in logs.iter().filter(|q| q.1 - y0 <= 2) {
                for (i, dir) in HORIZ.iter().enumerate() {
                    if r.next_float() <= 0.25 {
                        let o = (-dir.0, 0, -dir.2);
                        let v = add(q, o);
                        if c.is_air(v.0, v.1, v.2) {
                            let age = r.next_int(3);
                            let s = states::with(states::with_i(states::st("cocoa"), "age", age), "facing", HNAME[i]);
                            c.set(v.0, v.1, v.2, s);
                            t.decos.add(v);
                        }
                    }
                }
            }
        }
        // coo — 방향은 buk.c {서 동 남}
        "beehive" => {
            if r.next_float() >= d.get("probability").f() as f32 {
                return;
            }
            let dirs = [(-1, 0, 0), (1, 0, 0), (0, 0, 1)];
            let dir = dirs[r.next_int(3) as usize];
            let y = if !leaves.is_empty() { (leaves[0].1 - 1).max(logs[0].1) } else { (logs[0].1 + 1 + r.next_int(3)).min(logs[logs.len() - 1].1) };
            let at: Vec<P> = logs.iter().copied().filter(|q| q.1 == y).collect();
            if at.is_empty() {
                return;
            }
            let q = at[r.next_int(at.len() as i32) as usize];
            let v = add(q, dir);
            if c.is_air(v.0, v.1, v.2) && c.is_air(v.0, v.1, v.2 + 1) {
                let s = states::with(states::st("bee_nest"), "facing", "south");
                c.set(v.0, v.1, v.2, s);
                t.decos.add(v);
                let bees = 2 + r.next_int(2);
                for _ in 0..bees {
                    // 벌마다 나간 시각 nextInt(599) — 벌 엔티티 자료는 서버가 못 받음 (미확인)
                    let _ = r.next_int(599);
                }
                c.reg.add_tile(Tile { x: v.0, y: v.1, z: v.2, id: "beehive", loot: None, spawner: None });
            }
        }
        // com
        "alter_ground" => {
            let y0 = logs[0].1;
            let prov = d.get("provider");
            for &q in logs.iter().filter(|q| q.1 == y0) {
                ag_area(c, r, prov, add(q, (-1, 0, -1)));
                ag_area(c, r, prov, add(q, (2, 0, -1)));
                ag_area(c, r, prov, add(q, (-1, 0, 2)));
                ag_area(c, r, prov, add(q, (2, 0, 2)));
                for _ in 0..5 {
                    let k = r.next_int(64);
                    let (a, b) = (k % 8, k / 8);
                    if a == 0 || a == 7 || b == 0 || b == 7 {
                        ag_area(c, r, prov, add(q, (-3 + a, 0, -3 + b)));
                    }
                }
            }
        }
        _ => {}
    }
}

fn ag_area(c: &mut Ctx, r: &mut R, prov: &J, p: P) {
    for a in -2i32..=2 {
        for b in -2i32..=2 {
            if a.abs() != 2 || b.abs() != 2 {
                ag_col(c, r, prov, add(p, (a, 0, b)));
            }
        }
    }
}
fn ag_col(c: &mut Ctx, r: &mut R, prov: &J, p: P) {
    let mut k = 2;
    while k >= -3 {
        let q = add(p, (0, k, 0));
        let s = c.get(q.0, q.1, q.2);
        if feature::is_dirt(s) {
            let ns = feature::provide(prov, r, p);
            c.set(q.0, q.1, q.2, ns);
            break;
        }
        if !states::is_air(s) && k < 0 {
            break;
        }
        k -= 1;
    }
}

/// cld.a(bry, cra, Set, Set) — 잎 거리(distance) 매기기
fn update_leaves(t: &T, c: &mut Ctx) {
    let mut layers: Vec<HashSet<P>> = vec![HashSet::new(); 6];
    for &lp in &t.logs.v {
        for d in super::feature::DIRS {
            let q = add(lp, d);
            if !t.logs.contains(&q) {
                let s = c.get(q.0, q.1, q.2);
                if states::has_prop(s, "distance") {
                    layers[0].insert(q);
                    c.set(q.0, q.1, q.2, states::with_i(s, "distance", 1));
                }
            }
        }
    }
    for k in 1..6 {
        let prev: Vec<P> = layers[k - 1].iter().copied().collect();
        for q0 in prev {
            for d in super::feature::DIRS {
                let q = add(q0, d);
                if !layers[k - 1].contains(&q) && !layers[k].contains(&q) {
                    let s = c.get(q.0, q.1, q.2);
                    if states::has_prop(s, "distance") && states::prop_i(s, "distance") > k as i32 + 1 {
                        c.set(q.0, q.1, q.2, states::with_i(s, "distance", k as i32 + 1));
                        layers[k].insert(q);
                    }
                }
            }
        }
    }
}

/// 나무 밖 나머지 장식 (misc.rs)
pub fn place_other(c: &mut Ctx, r: &mut R, t: &str, cf: &J, p: P) -> bool {
    super::misc::place(c, r, t, cf, p)
}
