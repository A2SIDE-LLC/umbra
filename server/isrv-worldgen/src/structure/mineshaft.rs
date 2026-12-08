//! 폐광 — MapGenMineshaft (aqf), StructureMineshaftStart (aqh), StructureMineshaftPieces (aqg: a 복도, b 교차, c 방, d 계단).

use super::*;

const MINESHAFT_LOOT: [(&str, i16, i32, i32, i32, i32); 13] = [
    loot("minecraft:iron_ingot", 0, 1, 5, 10, 64),
    loot("minecraft:gold_ingot", 0, 1, 3, 5, 64),
    loot("minecraft:redstone", 0, 4, 9, 5, 64),
    loot("minecraft:dye", 4, 4, 9, 5, 64),
    loot("minecraft:diamond", 0, 1, 2, 3, 64),
    loot("minecraft:coal", 0, 3, 8, 10, 64),
    loot("minecraft:bread", 0, 1, 3, 15, 64),
    loot("minecraft:iron_pickaxe", 0, 1, 1, 1, 1),
    loot("minecraft:rail", 0, 4, 8, 1, 64),
    loot("minecraft:melon_seeds", 0, 2, 4, 10, 64),
    loot("minecraft:pumpkin_seeds", 0, 2, 4, 10, 64),
    loot("minecraft:saddle", 0, 1, 1, 3, 1),
    loot("minecraft:iron_horse_armor", 0, 1, 1, 1, 1),
];

#[derive(Clone, Debug)]
pub enum Kind {
    /// aqg.a — hr(hasRails), sc(hasSpiders), hps(spawnerPlaced), Num(sectionCount)
    Corridor { rails: bool, spiders: bool, spawner: bool, num: i32 },
    /// aqg.b — D(corridorDirection), tf(isMultipleFloors)
    Crossing { dir: Facing, multi: bool },
    /// aqg.c — Entrances
    Room { entrances: Vec<BB> },
    /// aqg.d
    Stairs,
}

#[derive(Clone, Debug)]
pub struct P {
    pub b: Base,
    pub k: Kind,
}

impl Piece for P {
    fn base(&self) -> &Base {
        &self.b
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.b
    }
    /// aqg.c 는 입구 상자도 같이 옮긴다
    fn offset(&mut self, dx: i32, dy: i32, dz: i32) {
        self.b.bb.offset(dx, dy, dz);
        if let Kind::Room { entrances } = &mut self.k {
            for e in entrances {
                e.offset(dx, dy, dz);
            }
        }
    }
}

/// aqg.a(List, Random, x,y,z, cq, type) — 다음 조각 고르기
fn pick(list: &[P], r: &mut R, x: i32, y: i32, z: i32, f: Facing, ty: i32) -> Option<P> {
    let i = r.next_int_n(100);
    if i >= 80 {
        let bb = crossing_bb(list, r, x, y, z, f)?;
        Some(P { b: Base::new(ty, bb, None), k: Kind::Crossing { dir: f, multi: bb.ysize() > 3 } })
    } else if i >= 70 {
        let bb = stairs_bb(list, x, y, z, f)?;
        Some(P { b: Base::new(ty, bb, Some(f)), k: Kind::Stairs })
    } else {
        let bb = corridor_bb(list, r, x, y, z, f)?;
        let rails = r.next_int_n(3) == 0;
        let spiders = !rails && r.next_int_n(23) == 0;
        let num = if f != Facing::North && f != Facing::South { bb.xsize() / 5 } else { bb.zsize() / 5 };
        Some(P { b: Base::new(ty, bb, Some(f)), k: Kind::Corridor { rails, spiders, spawner: false, num } })
    }
}

/// aqg.b(aqt start, List, Random, x,y,z, cq, type) — 조각 하나 붙이고 그 조각의 buildComponent
#[allow(clippy::too_many_arguments)]
fn next(start_bb: &BB, list: &mut Vec<P>, r: &mut R, x: i32, y: i32, z: i32, f: Facing, ty: i32) -> Option<BB> {
    if ty > 8 {
        return None;
    }
    if (x - start_bb.x0).abs() > 80 || (z - start_bb.z0).abs() > 80 {
        return None;
    }
    let p = pick(list, r, x, y, z, f, ty + 1)?;
    let bb = p.b.bb;
    list.push(p);
    let idx = list.len() - 1;
    build(start_bb, list, idx, r);
    Some(bb)
}

fn corridor_bb(list: &[P], r: &mut R, x: i32, y: i32, z: i32, f: Facing) -> Option<BB> {
    let mut bb = BB::new(x, y, z, x, y + 2, z);
    let mut i = r.next_int_n(3) + 2;
    while i > 0 {
        let j = i * 5;
        match f {
            Facing::North => {
                bb.x1 = x + 2;
                bb.z0 = z - (j - 1);
            }
            Facing::South => {
                bb.x1 = x + 2;
                bb.z1 = z + (j - 1);
            }
            Facing::West => {
                bb.x0 = x - (j - 1);
                bb.z1 = z + 2;
            }
            Facing::East => {
                bb.x1 = x + (j - 1);
                bb.z1 = z + 2;
            }
        }
        if find_intersecting(list, &bb).is_none() {
            break;
        }
        i -= 1;
    }
    (i > 0).then_some(bb)
}

fn crossing_bb(list: &[P], r: &mut R, x: i32, y: i32, z: i32, f: Facing) -> Option<BB> {
    let mut bb = BB::new(x, y, z, x, y + 2, z);
    if r.next_int_n(4) == 0 {
        bb.y1 += 4;
    }
    match f {
        Facing::North => {
            bb.x0 = x - 1;
            bb.x1 = x + 3;
            bb.z0 = z - 4;
        }
        Facing::South => {
            bb.x0 = x - 1;
            bb.x1 = x + 3;
            bb.z1 = z + 4;
        }
        Facing::West => {
            bb.x0 = x - 4;
            bb.z0 = z - 1;
            bb.z1 = z + 3;
        }
        Facing::East => {
            bb.x1 = x + 4;
            bb.z0 = z - 1;
            bb.z1 = z + 3;
        }
    }
    if find_intersecting(list, &bb).is_some() {
        None
    } else {
        Some(bb)
    }
}

fn stairs_bb(list: &[P], x: i32, y: i32, z: i32, f: Facing) -> Option<BB> {
    let mut bb = BB::new(x, y - 5, z, x, y + 2, z);
    match f {
        Facing::North => {
            bb.x1 = x + 2;
            bb.z0 = z - 8;
        }
        Facing::South => {
            bb.x1 = x + 2;
            bb.z1 = z + 8;
        }
        Facing::West => {
            bb.x0 = x - 8;
            bb.z1 = z + 2;
        }
        Facing::East => {
            bb.x1 = x + 8;
            bb.z1 = z + 2;
        }
    }
    if find_intersecting(list, &bb).is_some() {
        None
    } else {
        Some(bb)
    }
}

/// buildComponent (조각마다)
fn build(start_bb: &BB, list: &mut Vec<P>, idx: usize, r: &mut R) {
    let me = list[idx].clone();
    let ty = me.b.ty;
    let bb = me.b.bb;
    match &me.k {
        Kind::Corridor { .. } => {
            let i = r.next_int_n(4);
            if let Some(f) = me.b.facing {
                match f {
                    Facing::North => {
                        if i <= 1 {
                            let y = bb.y0 - 1 + r.next_int_n(3);
                            next(start_bb, list, r, bb.x0, y, bb.z0 - 1, f, ty);
                        } else if i == 2 {
                            let y = bb.y0 - 1 + r.next_int_n(3);
                            next(start_bb, list, r, bb.x0 - 1, y, bb.z0, Facing::West, ty);
                        } else {
                            let y = bb.y0 - 1 + r.next_int_n(3);
                            next(start_bb, list, r, bb.x1 + 1, y, bb.z0, Facing::East, ty);
                        }
                    }
                    Facing::South => {
                        if i <= 1 {
                            let y = bb.y0 - 1 + r.next_int_n(3);
                            next(start_bb, list, r, bb.x0, y, bb.z1 + 1, f, ty);
                        } else if i == 2 {
                            let y = bb.y0 - 1 + r.next_int_n(3);
                            next(start_bb, list, r, bb.x0 - 1, y, bb.z1 - 3, Facing::West, ty);
                        } else {
                            let y = bb.y0 - 1 + r.next_int_n(3);
                            next(start_bb, list, r, bb.x1 + 1, y, bb.z1 - 3, Facing::East, ty);
                        }
                    }
                    Facing::West => {
                        if i <= 1 {
                            let y = bb.y0 - 1 + r.next_int_n(3);
                            next(start_bb, list, r, bb.x0 - 1, y, bb.z0, f, ty);
                        } else if i == 2 {
                            let y = bb.y0 - 1 + r.next_int_n(3);
                            next(start_bb, list, r, bb.x0, y, bb.z0 - 1, Facing::North, ty);
                        } else {
                            let y = bb.y0 - 1 + r.next_int_n(3);
                            next(start_bb, list, r, bb.x0, y, bb.z1 + 1, Facing::South, ty);
                        }
                    }
                    Facing::East => {
                        if i <= 1 {
                            let y = bb.y0 - 1 + r.next_int_n(3);
                            next(start_bb, list, r, bb.x1 + 1, y, bb.z0, f, ty);
                        } else if i == 2 {
                            let y = bb.y0 - 1 + r.next_int_n(3);
                            next(start_bb, list, r, bb.x1 - 3, y, bb.z0 - 1, Facing::North, ty);
                        } else {
                            let y = bb.y0 - 1 + r.next_int_n(3);
                            next(start_bb, list, r, bb.x1 - 3, y, bb.z1 + 1, Facing::South, ty);
                        }
                    }
                }
            }
            if ty < 8 {
                if me.b.facing != Some(Facing::North) && me.b.facing != Some(Facing::South) {
                    let mut x = bb.x0 + 3;
                    while x + 3 <= bb.x1 {
                        let k = r.next_int_n(5);
                        if k == 0 {
                            next(start_bb, list, r, x, bb.y0, bb.z0 - 1, Facing::North, ty + 1);
                        } else if k == 1 {
                            next(start_bb, list, r, x, bb.y0, bb.z1 + 1, Facing::South, ty + 1);
                        }
                        x += 5;
                    }
                } else {
                    let mut z = bb.z0 + 3;
                    while z + 3 <= bb.z1 {
                        let k = r.next_int_n(5);
                        if k == 0 {
                            next(start_bb, list, r, bb.x0 - 1, bb.y0, z, Facing::West, ty + 1);
                        } else if k == 1 {
                            next(start_bb, list, r, bb.x1 + 1, bb.y0, z, Facing::East, ty + 1);
                        }
                        z += 5;
                    }
                }
            }
        }
        Kind::Crossing { dir, multi } => {
            match dir {
                Facing::North => {
                    next(start_bb, list, r, bb.x0 + 1, bb.y0, bb.z0 - 1, Facing::North, ty);
                    next(start_bb, list, r, bb.x0 - 1, bb.y0, bb.z0 + 1, Facing::West, ty);
                    next(start_bb, list, r, bb.x1 + 1, bb.y0, bb.z0 + 1, Facing::East, ty);
                }
                Facing::South => {
                    next(start_bb, list, r, bb.x0 + 1, bb.y0, bb.z1 + 1, Facing::South, ty);
                    next(start_bb, list, r, bb.x0 - 1, bb.y0, bb.z0 + 1, Facing::West, ty);
                    next(start_bb, list, r, bb.x1 + 1, bb.y0, bb.z0 + 1, Facing::East, ty);
                }
                Facing::West => {
                    next(start_bb, list, r, bb.x0 + 1, bb.y0, bb.z0 - 1, Facing::North, ty);
                    next(start_bb, list, r, bb.x0 + 1, bb.y0, bb.z1 + 1, Facing::South, ty);
                    next(start_bb, list, r, bb.x0 - 1, bb.y0, bb.z0 + 1, Facing::West, ty);
                }
                Facing::East => {
                    next(start_bb, list, r, bb.x0 + 1, bb.y0, bb.z0 - 1, Facing::North, ty);
                    next(start_bb, list, r, bb.x0 + 1, bb.y0, bb.z1 + 1, Facing::South, ty);
                    next(start_bb, list, r, bb.x1 + 1, bb.y0, bb.z0 + 1, Facing::East, ty);
                }
            }
            if *multi {
                if r.next_bool() {
                    next(start_bb, list, r, bb.x0 + 1, bb.y0 + 3 + 1, bb.z0 - 1, Facing::North, ty);
                }
                if r.next_bool() {
                    next(start_bb, list, r, bb.x0 - 1, bb.y0 + 3 + 1, bb.z0 + 1, Facing::West, ty);
                }
                if r.next_bool() {
                    next(start_bb, list, r, bb.x1 + 1, bb.y0 + 3 + 1, bb.z0 + 1, Facing::East, ty);
                }
                if r.next_bool() {
                    next(start_bb, list, r, bb.x0 + 1, bb.y0 + 3 + 1, bb.z1 + 1, Facing::South, ty);
                }
            }
        }
        Kind::Room { .. } => {
            let mut entrances = Vec::new();
            let mut i = bb.ysize() - 3 - 1;
            if i <= 0 {
                i = 1;
            }
            let mut j = 0;
            while j < bb.xsize() {
                j += r.next_int_n(bb.xsize());
                if j + 3 > bb.xsize() {
                    break;
                }
                let y = bb.y0 + r.next_int_n(i) + 1;
                if let Some(c) = next(start_bb, list, r, bb.x0 + j, y, bb.z0 - 1, Facing::North, ty) {
                    entrances.push(BB::new(c.x0, c.y0, bb.z0, c.x1, c.y1, bb.z0 + 1));
                }
                j += 4;
            }
            j = 0;
            while j < bb.xsize() {
                j += r.next_int_n(bb.xsize());
                if j + 3 > bb.xsize() {
                    break;
                }
                let y = bb.y0 + r.next_int_n(i) + 1;
                if let Some(c) = next(start_bb, list, r, bb.x0 + j, y, bb.z1 + 1, Facing::South, ty) {
                    entrances.push(BB::new(c.x0, c.y0, bb.z1 - 1, c.x1, c.y1, bb.z1));
                }
                j += 4;
            }
            j = 0;
            while j < bb.zsize() {
                j += r.next_int_n(bb.zsize());
                if j + 3 > bb.zsize() {
                    break;
                }
                let y = bb.y0 + r.next_int_n(i) + 1;
                if let Some(c) = next(start_bb, list, r, bb.x0 - 1, y, bb.z0 + j, Facing::West, ty) {
                    entrances.push(BB::new(bb.x0, c.y0, c.z0, bb.x0 + 1, c.y1, c.z1));
                }
                j += 4;
            }
            j = 0;
            while j < bb.zsize() {
                j += r.next_int_n(bb.zsize());
                if j + 3 > bb.zsize() {
                    break;
                }
                let y = bb.y0 + r.next_int_n(i) + 1;
                if let Some(c) = next(start_bb, list, r, bb.x1 + 1, y, bb.z0 + j, Facing::East, ty) {
                    entrances.push(BB::new(bb.x1 - 1, c.y0, c.z0, bb.x1, c.y1, c.z1));
                }
                j += 4;
            }
            if let Kind::Room { entrances: e } = &mut list[idx].k {
                *e = entrances;
            }
        }
        Kind::Stairs => {
            if let Some(f) = me.b.facing {
                match f {
                    Facing::North => next(start_bb, list, r, bb.x0, bb.y0, bb.z0 - 1, Facing::North, ty),
                    Facing::South => next(start_bb, list, r, bb.x0, bb.y0, bb.z1 + 1, Facing::South, ty),
                    Facing::West => next(start_bb, list, r, bb.x0 - 1, bb.y0, bb.z0, Facing::West, ty),
                    Facing::East => next(start_bb, list, r, bb.x1 + 1, bb.y0, bb.z0, Facing::East, ty),
                };
            }
        }
    }
}

/// aqh StructureMineshaftStart
pub fn start(r: &mut R, cx: i32, cz: i32, sea: i32) -> Start<P> {
    let mut s = Start::new(cx, cz);
    // aqg.c(0, rand, x, z): 상자 (x, 50, z) .. (x+7+r6, 54+r6, z+7+r6) — 인자 왼쪽부터
    let (x, z) = ((cx << 4) + 2, (cz << 4) + 2);
    let x1 = x + 7 + r.next_int_n(6);
    let y1 = 54 + r.next_int_n(6);
    let z1 = z + 7 + r.next_int_n(6);
    let room = P { b: Base::new(0, BB::new(x, 50, z, x1, y1, z1), None), k: Kind::Room { entrances: Vec::new() } };
    let start_bb = room.b.bb;
    s.pieces.push(room);
    build(&start_bb, &mut s.pieces, 0, r);
    s.update_bb();
    s.mark_available_height(r, sea, 10);
    s
}

const PLANKS_S: u16 = st(PLANKS, 0);
const FENCE: u16 = st(85, 0);

impl P {
    /// addComponentParts
    pub fn add_parts<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, sbb: &BB) -> bool {
        let b = self.b.clone();
        if b.liquid_in(w, sbb) {
            return false;
        }
        match &mut self.k {
            Kind::Corridor { rails, spiders, spawner, num } => {
                let n = *num * 5 - 1;
                b.fill(w, sbb, 0, 0, 0, 2, 1, n, AIR, AIR, false);
                b.fill_chance(w, sbb, r, 0.8, 0, 2, 0, 2, 2, n, AIR, AIR, false);
                if *spiders {
                    b.fill_chance(w, sbb, r, 0.6, 0, 0, 0, 2, 1, n, st(WEB, 0), AIR, false);
                }
                for i in 0..*num {
                    let z = 2 + i * 5;
                    b.fill(w, sbb, 0, 0, z, 0, 1, z, FENCE, AIR, false);
                    b.fill(w, sbb, 2, 0, z, 2, 1, z, FENCE, AIR, false);
                    if r.next_int_n(4) == 0 {
                        b.fill(w, sbb, 0, 2, z, 0, 2, z, PLANKS_S, AIR, false);
                        b.fill(w, sbb, 2, 2, z, 2, 2, z, PLANKS_S, AIR, false);
                    } else {
                        b.fill(w, sbb, 0, 2, z, 2, 2, z, PLANKS_S, AIR, false);
                    }
                    b.random_place(w, sbb, r, 0.1, 0, 2, z - 1, st(WEB, 0));
                    b.random_place(w, sbb, r, 0.1, 2, 2, z - 1, st(WEB, 0));
                    b.random_place(w, sbb, r, 0.1, 0, 2, z + 1, st(WEB, 0));
                    b.random_place(w, sbb, r, 0.1, 2, 2, z + 1, st(WEB, 0));
                    b.random_place(w, sbb, r, 0.05, 0, 2, z - 2, st(WEB, 0));
                    b.random_place(w, sbb, r, 0.05, 2, 2, z - 2, st(WEB, 0));
                    b.random_place(w, sbb, r, 0.05, 0, 2, z + 2, st(WEB, 0));
                    b.random_place(w, sbb, r, 0.05, 2, 2, z + 2, st(WEB, 0));
                    // 횃불 getStateFromMeta(cq.UP.getIndex() = 1)
                    b.random_place(w, sbb, r, 0.05, 1, 2, z - 1, st(TORCH, 1));
                    b.random_place(w, sbb, r, 0.05, 1, 2, z + 1, st(TORCH, 1));
                    if r.next_int_n(100) == 0 {
                        let mut list = loot_list(&MINESHAFT_LOOT);
                        list.push(enchanted_book(r));
                        let n = 3 + r.next_int_n(4);
                        minecart_chest(&b, w, sbb, r, 2, 0, z - 1, &list, n);
                    }
                    if r.next_int_n(100) == 0 {
                        let mut list = loot_list(&MINESHAFT_LOOT);
                        list.push(enchanted_book(r));
                        let n = 3 + r.next_int_n(4);
                        minecart_chest(&b, w, sbb, r, 0, 0, z + 1, &list, n);
                    }
                    if *spiders && !*spawner {
                        let y = b.wy(0);
                        let zz = z - 1 + r.next_int_n(3);
                        let x = b.wx(1, zz);
                        let zw = b.wz(1, zz);
                        if sbb.contains(x, y, zw) {
                            *spawner = true;
                            w.set_block(x, y, zw, st(MOB_SPAWNER, 0));
                            w.set_tile(x, y, zw, Tile::Spawner("CaveSpider"));
                        }
                    }
                }
                for x in 0..=2 {
                    for z in 0..=n {
                        if b.is_air(w, x, -1, z, sbb) {
                            b.set(w, PLANKS_S, x, -1, z, sbb);
                        }
                    }
                }
                if *rails {
                    for z in 0..=n {
                        let s = b.get(w, 1, -1, z, sbb);
                        if mat_of(s) != Mat::Air && is_full_block(s) {
                            b.random_place(w, sbb, r, 0.7, 1, 0, z, st(66, b.meta(66, 0) as u16));
                        }
                    }
                }
                true
            }
            Kind::Crossing { multi, .. } => {
                let bb = b.bb;
                if *multi {
                    b.fill(w, sbb, bb.x0 + 1, bb.y0, bb.z0, bb.x1 - 1, bb.y0 + 3 - 1, bb.z1, AIR, AIR, false);
                    b.fill(w, sbb, bb.x0, bb.y0, bb.z0 + 1, bb.x1, bb.y0 + 3 - 1, bb.z1 - 1, AIR, AIR, false);
                    b.fill(w, sbb, bb.x0 + 1, bb.y1 - 2, bb.z0, bb.x1 - 1, bb.y1, bb.z1, AIR, AIR, false);
                    b.fill(w, sbb, bb.x0, bb.y1 - 2, bb.z0 + 1, bb.x1, bb.y1, bb.z1 - 1, AIR, AIR, false);
                    b.fill(w, sbb, bb.x0 + 1, bb.y0 + 3, bb.z0 + 1, bb.x1 - 1, bb.y0 + 3, bb.z1 - 1, AIR, AIR, false);
                } else {
                    b.fill(w, sbb, bb.x0 + 1, bb.y0, bb.z0, bb.x1 - 1, bb.y1, bb.z1, AIR, AIR, false);
                    b.fill(w, sbb, bb.x0, bb.y0, bb.z0 + 1, bb.x1, bb.y1, bb.z1 - 1, AIR, AIR, false);
                }
                b.fill(w, sbb, bb.x0 + 1, bb.y0, bb.z0 + 1, bb.x0 + 1, bb.y1, bb.z0 + 1, PLANKS_S, AIR, false);
                b.fill(w, sbb, bb.x0 + 1, bb.y0, bb.z1 - 1, bb.x0 + 1, bb.y1, bb.z1 - 1, PLANKS_S, AIR, false);
                b.fill(w, sbb, bb.x1 - 1, bb.y0, bb.z0 + 1, bb.x1 - 1, bb.y1, bb.z0 + 1, PLANKS_S, AIR, false);
                b.fill(w, sbb, bb.x1 - 1, bb.y0, bb.z1 - 1, bb.x1 - 1, bb.y1, bb.z1 - 1, PLANKS_S, AIR, false);
                for x in bb.x0..=bb.x1 {
                    for z in bb.z0..=bb.z1 {
                        if b.is_air(w, x, bb.y0 - 1, z, sbb) {
                            b.set(w, PLANKS_S, x, bb.y0 - 1, z, sbb);
                        }
                    }
                }
                true
            }
            Kind::Room { entrances } => {
                let bb = b.bb;
                b.fill(w, sbb, bb.x0, bb.y0, bb.z0, bb.x1, bb.y0, bb.z1, st(DIRT, 0), AIR, true);
                b.fill(w, sbb, bb.x0, bb.y0 + 1, bb.z0, bb.x1, (bb.y0 + 3).min(bb.y1), bb.z1, AIR, AIR, false);
                for e in entrances.iter() {
                    b.fill(w, sbb, e.x0, e.y1 - 2, e.z0, e.x1, e.y1, e.z1, AIR, AIR, false);
                }
                b.ellipsoid(w, sbb, bb.x0, bb.y0 + 4, bb.z0, bb.x1, bb.y1, bb.z1, AIR, false);
                true
            }
            Kind::Stairs => {
                b.fill(w, sbb, 0, 5, 0, 2, 7, 1, AIR, AIR, false);
                b.fill(w, sbb, 0, 0, 7, 2, 2, 8, AIR, AIR, false);
                for i in 0..5 {
                    b.fill(w, sbb, 0, 5 - i - if i < 4 { 1 } else { 0 }, 2 + i, 2, 7 - i, 2 + i, AIR, AIR, false);
                }
                true
            }
        }
    }
}

/// aqg.a.a(…) 복도의 상자 수레: 공기면 레일(rand 방향) + EntityMinecartChest (엔티티는 저장 안 함 — rand 만 정품과 같이)
#[allow(clippy::too_many_arguments)]
fn minecart_chest<W: WorldAccess>(b: &Base, w: &mut W, sbb: &BB, r: &mut R, x: i32, y: i32, z: i32, list: &[Loot], n: i32) -> bool {
    let (px, py, pz) = (b.wx(x, z), b.wy(y), b.wz(x, z));
    if sbb.contains(px, py, pz) && mat_of(w.get_block(px, py, pz)) == Mat::Air {
        let m = if r.next_bool() { 1 } else { 0 };
        w.set_block(px, py, pz, st(66, b.meta(66, m) as u16));
        let _items = fill_loot(r, list, 27, n);
        true
    } else {
        false
    }
}

/// MapGenMineshaft — 시작점 맵 + 장식
#[derive(Default)]
pub struct MapGen {
    pub starts: JavaMap<Start<P>>,
}

impl MapGen {
    /// aqq.a(adm, x, z, …) recursiveGenerate
    pub fn recursive(&mut self, r: &mut R, i: i32, j: i32, sea: i32) {
        let k = chunk_key(i, j);
        if self.starts.contains(k) {
            return;
        }
        r.next_int();
        // aqf.a(int,int) canSpawnStructureAtCoords: chance 0.004
        if r.next_double() < 0.004 && r.next_int_n(80) < i.abs().max(j.abs()) {
            let s = start(r, i, j, sea);
            self.starts.insert(k, s);
        }
    }

    /// aqq.a(adm, Random, adg) generateStructure
    pub fn generate<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, cx: i32, cz: i32) -> bool {
        let sbb = chunk_box(cx, cz);
        let mut any = false;
        for i in self.starts.order() {
            let s = self.starts.get_mut_at(i);
            if s.valid && s.bb.intersects_xz(sbb.x0, sbb.z0, sbb.x1, sbb.z1) {
                // aqu.a(adm, Random, aqe): 겹치는 조각 addComponentParts, 실패하면 목록에서 뺀다
                s.pieces.retain_mut(|p| !p.b.bb.intersects(&sbb) || p.add_parts(w, r, &sbb));
                any = true;
            }
        }
        any
    }
}
