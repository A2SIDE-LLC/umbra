//! 마을 — MapGenVillage (aqv), 시작점 aqv.a, 조각 aqw (StructureVillagePieces).
//! a 집1(ViBH) · b 큰 밭(ViDF) · c 밭(ViF) · d 횃불(ViL) · f 홀(ViPH) · g 작은 집(ViSH) · h 오두막(ViSmH)
//! · i 교회(ViST) · j 대장간(ViS) · k 시작(ViStart, 우물) · l 길(ViSR) · m 집3(ViTRH) · p 우물(ViW).
//! 주민(wi)은 소환하지 않는다 (정품도 구조물 rand 는 안 씀 — VCount 칸 표시만 맞춘다).

use super::*;
use crate::overworld::Biomes;

/// aqw.j.a — 대장간 상자
const SMITH_LOOT: [(&str, i16, i32, i32, i32, i32); 17] = [
    loot("minecraft:diamond", 0, 1, 3, 3, 64),
    loot("minecraft:iron_ingot", 0, 1, 5, 10, 64),
    loot("minecraft:gold_ingot", 0, 1, 3, 5, 64),
    loot("minecraft:bread", 0, 1, 3, 15, 64),
    loot("minecraft:apple", 0, 1, 3, 15, 64),
    loot("minecraft:iron_pickaxe", 0, 1, 1, 5, 1),
    loot("minecraft:iron_sword", 0, 1, 1, 5, 1),
    loot("minecraft:iron_chestplate", 0, 1, 1, 5, 1),
    loot("minecraft:iron_helmet", 0, 1, 1, 5, 1),
    loot("minecraft:iron_leggings", 0, 1, 1, 5, 1),
    loot("minecraft:iron_boots", 0, 1, 1, 5, 1),
    loot("minecraft:obsidian", 0, 3, 7, 5, 64),
    loot("minecraft:sapling", 0, 3, 7, 5, 64),
    loot("minecraft:saddle", 0, 1, 1, 3, 1),
    loot("minecraft:iron_horse_armor", 0, 1, 1, 1, 1),
    loot("minecraft:golden_horse_armor", 0, 1, 1, 1, 1),
    loot("minecraft:diamond_horse_armor", 0, 1, 1, 1, 1),
];

/// aqv.d — 평원 1, 사막 2, 사바나 35
const BIOMES: [i32; 3] = [1, 2, 35];

/// ns.a(Random, min, max) getRandomIntegerInRange
fn range(r: &mut R, min: i32, max: i32) -> i32 {
    if min >= max {
        min
    } else {
        r.next_int_n(max - min + 1) + min
    }
}

/// akf 횃불 FACING → 메타 (동 1, 서 2, 남 3, 북 4)
fn torch_meta(f: Facing) -> u16 {
    match f {
        Facing::East => 1,
        Facing::West => 2,
        Facing::South => 3,
        Facing::North => 4,
    }
}

/// aqw.b.a / aqw.c.a — 작물 (당근, 감자, 아니면 밀)
fn crop(r: &mut R) -> u16 {
    match r.next_int_n(5) {
        0 => 141,
        1 => 142,
        _ => 59,
    }
}

/// aqw.n.a(adm, aqe, x, y, z, n) spawnVillagers — 주민 대신 수만 센다
#[allow(clippy::too_many_arguments)]
fn villagers(b: &Base, vcount: &mut i32, sbb: &BB, x: i32, y: i32, z: i32, n: i32) {
    while *vcount < n {
        let i1 = *vcount;
        if !sbb.contains(b.wx(x + i1, z), b.wy(y), b.wz(x + i1, z)) {
            break;
        }
        *vcount += 1;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum House {
    House4Garden,
    Church,
    House1,
    WoodHut,
    Hall,
    Field1,
    Field2,
    House2,
    House3,
}

#[derive(Clone, Debug)]
pub enum Kind {
    /// 우물 (시작 조각도 우물)
    Well,
    Road { length: i32 },
    Torch,
    House1,
    Field1 { crops: [u16; 4] },
    Field2 { crops: [u16; 2] },
    Hall,
    House4Garden { terrace: bool },
    WoodHut { tall: bool, table: i32 },
    Church,
    House2 { chest: bool },
    House3,
}

#[derive(Clone, Debug)]
pub struct P {
    pub b: Base,
    /// aqw.n HPos / VCount
    pub hpos: i32,
    pub vcount: i32,
    pub k: Kind,
}

impl Piece for P {
    fn base(&self) -> &Base {
        &self.b
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.b
    }
}

/// aqw.e PieceWeight
#[derive(Clone, Debug)]
struct Weight {
    house: House,
    weight: i32,
    count: i32,
    limit: i32,
}

impl Weight {
    fn has_room(&self) -> bool {
        self.limit == 0 || self.count < self.limit
    }
}

/// aqw.k 시작 조각이 들고 있는 생성 상태
struct Build<'a> {
    biomes: &'a mut Biomes,
    desert: bool,
    /// aqw.k.c terrainType (마을 크기)
    size: i32,
    last: Option<House>,
    weights: Vec<Weight>,
    /// aqw.k.f / g — buildComponent 를 기다리는 집·길 (pieces 색인)
    houses: Vec<usize>,
    roads: Vec<usize>,
    start_bb: BB,
}

/// aqw.a(Random, int) getStructureVillageWeightedPieceList
fn weights(r: &mut R, i: i32) -> Vec<Weight> {
    let mut v = Vec::new();
    let mut add = |r: &mut R, house, weight, lo, hi| {
        let limit = range(r, lo, hi);
        v.push(Weight { house, weight, count: 0, limit });
    };
    add(r, House::House4Garden, 4, 2 + i, 4 + i * 2);
    add(r, House::Church, 20, i, 1 + i);
    add(r, House::House1, 20, i, 2 + i);
    add(r, House::WoodHut, 3, 2 + i, 5 + i * 3);
    add(r, House::Hall, 15, i, 2 + i);
    add(r, House::Field1, 3, 1 + i, 4 + i);
    add(r, House::Field2, 3, 2 + i, 4 + i * 2);
    add(r, House::House2, 15, 0, 1 + i);
    add(r, House::House3, 8, i, 3 + i * 2);
    v.retain(|w| w.limit != 0);
    v
}

/// aqw.n.a(aqe) — 상자가 있고 바닥이 y 10 보다 위
fn ok(bb: &BB) -> bool {
    bb.y0 > 10
}

impl Build<'_> {
    /// WorldChunkManager.areBiomesViable (1/4 해상도 레이어)
    fn viable(&mut self, x: i32, z: i32, radius: i32) -> bool {
        let (i, j, k, l) = ((x - radius) >> 2, (z - radius) >> 2, (x + radius) >> 2, (z + radius) >> 2);
        self.biomes.gen_layer.get_ints(i, j, k - i + 1, l - j + 1).iter().all(|b| BIOMES.contains(b))
    }

    fn piece(&self, depth: i32, bb: BB, f: Facing, k: Kind) -> P {
        let mut b = Base::new(depth, bb, Some(f));
        b.desert = self.desert;
        P { b, hpos: -1, vcount: 0, k }
    }

    /// aqw.a(aqw.k, aqw.e, …) — 집 종류별 정적 생성 (상자·겹침 검사 뒤 생성자)
    #[allow(clippy::too_many_arguments)]
    fn make(&mut self, h: House, list: &[P], r: &mut R, x: i32, y: i32, z: i32, f: Facing, depth: i32) -> Option<P> {
        let (w, hh, d) = match h {
            House::House4Garden => (5, 6, 5),
            House::Church => (5, 12, 9),
            House::House1 => (9, 9, 6),
            House::WoodHut => (4, 6, 5),
            House::Hall => (9, 7, 11),
            House::Field1 => (13, 4, 9),
            House::Field2 => (7, 4, 9),
            House::House2 => (10, 6, 7),
            House::House3 => (9, 7, 12),
        };
        let bb = BB::component(x, y, z, 0, 0, 0, w, hh, d, f);
        if !ok(&bb) || find_intersecting(list, &bb).is_some() {
            return None;
        }
        let k = match h {
            House::House4Garden => Kind::House4Garden { terrace: r.next_bool() },
            House::Church => Kind::Church,
            House::House1 => Kind::House1,
            House::WoodHut => {
                let tall = r.next_bool();
                Kind::WoodHut { tall, table: r.next_int_n(3) }
            }
            House::Hall => Kind::Hall,
            House::Field1 => Kind::Field1 { crops: [crop(r), crop(r), crop(r), crop(r)] },
            House::Field2 => Kind::Field2 { crops: [crop(r), crop(r)] },
            House::House2 => Kind::House2 { chest: false },
            House::House3 => Kind::House3,
        };
        Some(self.piece(depth, bb, f, k))
    }

    /// aqw.c — 무게로 집 하나 (다섯 번 시도, 안 되면 횃불)
    #[allow(clippy::too_many_arguments)]
    fn next_house(&mut self, list: &[P], r: &mut R, x: i32, y: i32, z: i32, f: Facing, depth: i32) -> Option<P> {
        // aqw.a(List) — 자리 남은 게 하나라도 있으면 무게 합, 없으면 -1
        let room = self.weights.iter().any(|w| w.limit > 0 && w.count < w.limit);
        let total: i32 = self.weights.iter().map(|w| w.weight).sum();
        let i1 = if room { total } else { -1 };
        if i1 <= 0 {
            return None;
        }
        for _ in 0..5 {
            let mut k1 = r.next_int_n(i1);
            let mut idx = 0;
            while idx < self.weights.len() {
                k1 -= self.weights[idx].weight;
                if k1 < 0 {
                    let wgt = self.weights[idx].clone();
                    if !wgt.has_room() || (Some(wgt.house) == self.last && self.weights.len() > 1) {
                        break;
                    }
                    if let Some(p) = self.make(wgt.house, list, r, x, y, z, f, depth) {
                        self.weights[idx].count += 1;
                        self.last = Some(wgt.house);
                        if !self.weights[idx].has_room() {
                            self.weights.remove(idx);
                        }
                        return Some(p);
                    }
                }
                idx += 1;
            }
        }
        // aqw.d.a — 횃불 (3×4×2)
        let bb = BB::component(x, y, z, 0, 0, 0, 3, 4, 2, f);
        if find_intersecting(list, &bb).is_some() {
            return None;
        }
        Some(self.piece(depth, bb, f, Kind::Torch))
    }

    /// aqw.d — 집 (깊이 50, 시작에서 112 블록 안, 바이옴)
    #[allow(clippy::too_many_arguments)]
    fn house(&mut self, list: &mut Vec<P>, r: &mut R, x: i32, y: i32, z: i32, f: Facing, depth: i32) -> Option<BB> {
        if depth > 50 || (x - self.start_bb.x0).abs() > 112 || (z - self.start_bb.z0).abs() > 112 {
            return None;
        }
        let p = self.next_house(list, r, x, y, z, f, depth + 1)?;
        let bb = p.b.bb;
        let (cx, cz) = ((bb.x0 + bb.x1) / 2, (bb.z0 + bb.z1) / 2);
        let (k1, l1) = (bb.x1 - bb.x0, bb.z1 - bb.z0);
        let i2 = k1.max(l1);
        if self.viable(cx, cz, i2 / 2 + 4) {
            list.push(p);
            self.houses.push(list.len() - 1);
            return Some(bb);
        }
        None
    }

    /// aqw.e — 길 (깊이 3 + 크기)
    #[allow(clippy::too_many_arguments)]
    fn road(&mut self, list: &mut Vec<P>, r: &mut R, x: i32, y: i32, z: i32, f: Facing, depth: i32) -> Option<BB> {
        if depth > 3 + self.size || (x - self.start_bb.x0).abs() > 112 || (z - self.start_bb.z0).abs() > 112 {
            return None;
        }
        // aqw.l.a — 길이 7×(3..5) 부터 7씩 줄이며 안 겹치는 것
        let mut found = None;
        let mut l = 7 * range(r, 3, 5);
        while l >= 7 {
            let bb = BB::component(x, y, z, 0, 0, 0, 3, 3, l, f);
            if find_intersecting(list, &bb).is_none() {
                found = Some(bb);
                break;
            }
            l -= 7;
        }
        let bb = found?;
        if bb.y0 <= 10 {
            return None;
        }
        let length = bb.xsize().max(bb.zsize());
        let p = self.piece(depth, bb, f, Kind::Road { length });
        let (cx, cz) = ((bb.x0 + bb.x1) / 2, (bb.z0 + bb.z1) / 2);
        let i2 = (bb.x1 - bb.x0).max(bb.z1 - bb.z0);
        if self.viable(cx, cz, i2 / 2 + 4) {
            list.push(p);
            self.roads.push(list.len() - 1);
            return Some(bb);
        }
        None
    }

    /// 조각 buildComponent (우물·길만 자식이 있다)
    fn build(&mut self, list: &mut Vec<P>, r: &mut R, i: usize) {
        let (bb, f, depth) = (list[i].b.bb, list[i].b.facing.unwrap(), list[i].b.ty);
        match list[i].k {
            Kind::Well => {
                // aqw.p.a
                self.road(list, r, bb.x0 - 1, bb.y1 - 4, bb.z0 + 1, Facing::West, depth);
                self.road(list, r, bb.x1 + 1, bb.y1 - 4, bb.z0 + 1, Facing::East, depth);
                self.road(list, r, bb.x0 + 1, bb.y1 - 4, bb.z0 - 1, Facing::North, depth);
                self.road(list, r, bb.x0 + 1, bb.y1 - 4, bb.z1 + 1, Facing::South, depth);
            }
            Kind::Road { length } => {
                // aqw.l.a — 왼쪽(aqw.n.a), 오른쪽(aqw.n.b) 집, 그다음 끝 갈림길
                let mut flag = false;
                let mut i = r.next_int_n(5);
                while i < length - 8 {
                    let (x, y, z, hf) = match f {
                        Facing::North | Facing::South => (bb.x0 - 1, bb.y0, bb.z0 + i, Facing::West),
                        _ => (bb.x0 + i, bb.y0, bb.z0 - 1, Facing::North),
                    };
                    if let Some(h) = self.house(list, r, x, y, z, hf, depth) {
                        i += h.xsize().max(h.zsize());
                        flag = true;
                    }
                    i += 2 + r.next_int_n(5);
                }
                let mut j = r.next_int_n(5);
                while j < length - 8 {
                    let (x, y, z, hf) = match f {
                        Facing::North | Facing::South => (bb.x1 + 1, bb.y0, bb.z0 + j, Facing::East),
                        _ => (bb.x0 + j, bb.y0, bb.z1 + 1, Facing::South),
                    };
                    if let Some(h) = self.house(list, r, x, y, z, hf, depth) {
                        j += h.xsize().max(h.zsize());
                        flag = true;
                    }
                    j += 2 + r.next_int_n(5);
                }
                if flag && r.next_int_n(3) > 0 {
                    let (x, z, rf) = match f {
                        Facing::North => (bb.x0 - 1, bb.z0, Facing::West),
                        Facing::South => (bb.x0 - 1, bb.z1 - 2, Facing::West),
                        Facing::West => (bb.x0, bb.z0 - 1, Facing::North),
                        Facing::East => (bb.x1 - 2, bb.z0 - 1, Facing::North),
                    };
                    self.road(list, r, x, bb.y0, z, rf, depth);
                }
                if flag && r.next_int_n(3) > 0 {
                    let (x, z, rf) = match f {
                        Facing::North => (bb.x1 + 1, bb.z0, Facing::East),
                        Facing::South => (bb.x1 + 1, bb.z1 - 2, Facing::East),
                        Facing::West => (bb.x0, bb.z1 + 1, Facing::South),
                        Facing::East => (bb.x1 - 2, bb.z1 + 1, Facing::South),
                    };
                    self.road(list, r, x, bb.y0, z, rf, depth);
                }
            }
            _ => {}
        }
    }
}

/// aqv.a 시작점 (aqw.k 우물 + 길·집 펼치기, 길 아닌 조각이 2개 넘어야 Valid)
pub fn start(r: &mut R, biomes: &mut Biomes, cx: i32, cz: i32, size: i32) -> Start<P> {
    let mut s = Start::new(cx, cz);
    let w = weights(r, size);
    let (x, z) = ((cx << 4) + 2, (cz << 4) + 2);
    // aqw.p(null, 0, random, x, z): 가로 방향 무작위, 상자 (x,64,z)~(x+5,78,z+5)
    let f = Facing::random(r);
    let bb = BB::new(x, 64, z, x + 5, 78, z + 5);
    // aqw.k: 그 칸 1:1 바이옴이 사막·사막 언덕이면 사막 마을
    let b0 = biomes.block(x, z, 1, 1)[0].id;
    let desert = b0 == 2 || b0 == 17;
    let mut base = Base::new(0, bb, Some(f));
    base.desert = desert;
    let mut list = vec![P { b: base, hpos: -1, vcount: 0, k: Kind::Well }];
    let mut bld = Build { biomes, desert, size, last: None, weights: w, houses: Vec::new(), roads: Vec::new(), start_bb: bb };
    bld.build(&mut list, r, 0);
    while !bld.roads.is_empty() || !bld.houses.is_empty() {
        let i = if bld.roads.is_empty() {
            let n = r.next_int_n(bld.houses.len() as i32) as usize;
            bld.houses.remove(n)
        } else {
            let n = r.next_int_n(bld.roads.len() as i32) as usize;
            bld.roads.remove(n)
        };
        bld.build(&mut list, r, i);
    }
    s.pieces = list;
    s.update_bb();
    let n = s.pieces.iter().filter(|p| !matches!(p.k, Kind::Road { .. })).count();
    s.valid = n > 2;
    s
}

impl P {
    /// aqw.n.b(adm, aqe) — 상자 안 y=64 칸들의 평균 지면 (없으면 -1)
    fn avg_ground<W: WorldAccess>(&self, w: &mut W, sbb: &BB) -> i32 {
        let (mut i, mut j) = (0, 0);
        for z in self.b.bb.z0..=self.b.bb.z1 {
            for x in self.b.bb.x0..=self.b.bb.x1 {
                if sbb.contains(x, 64, z) {
                    i += crate::feature::top_solid_or_liquid(w, x, z).max(64);
                    j += 1;
                }
            }
        }
        if j == 0 {
            -1
        } else {
            i / j
        }
    }

    pub fn add_parts<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, sbb: &BB) -> bool {
        // 길 말고는 처음 지을 때 평균 지면으로 올린다: HPos - 상자 꼭대기 + 높이 - 1
        let h = match self.k {
            Kind::Road { .. } => None,
            Kind::Well => Some(3),
            Kind::Torch => Some(4 - 1),
            Kind::House1 => Some(9 - 1),
            Kind::Field1 { .. } => Some(4 - 1),
            Kind::Field2 { .. } => Some(4 - 1),
            Kind::Hall => Some(7 - 1),
            Kind::House4Garden { .. } => Some(6 - 1),
            Kind::WoodHut { .. } => Some(6 - 1),
            Kind::Church => Some(12 - 1),
            Kind::House2 { .. } => Some(6 - 1),
            Kind::House3 => Some(7 - 1),
        };
        if let Some(h) = h {
            if self.hpos < 0 {
                self.hpos = self.avg_ground(w, sbb);
                if self.hpos < 0 {
                    return true;
                }
                let dy = self.hpos - self.b.bb.y1 + h;
                self.b.bb.offset(0, dy, 0);
            }
        }
        let b = self.b.clone();
        let f = b.facing.unwrap();
        let vcount = &mut self.vcount;
        let _ = (&f, &vcount);
        match &mut self.k {
            Kind::Road { .. } => {
                // aqw.l.a — (x,64,z) 마다 꼭대기 아래 칸을 자갈, 그 아래를 조약돌로 (사막이면 사암)
                let top = b.village_block(st(13, 0));
                let below = b.village_block(st(4, 0));
                for x in b.bb.x0..=b.bb.x1 {
                    for z in b.bb.z0..=b.bb.z1 {
                        if sbb.contains(x, 64, z) {
                            let y = crate::feature::top_solid_or_liquid(w, x, z) - 1;
                            w.set_block(x, y, z, top);
                            w.set_block(x, y - 1, z, below);
                        }
                    }
                }
                true
            }
            Kind::Well => {
            
            b.fill(w, sbb, 1, 0, 1, 4, 12, 4, st(4, 0), st(8, 0), false);
            b.set(w, st(0, 0), 2, 12, 2, sbb);
            b.set(w, st(0, 0), 3, 12, 2, sbb);
            b.set(w, st(0, 0), 2, 12, 3, sbb);
            b.set(w, st(0, 0), 3, 12, 3, sbb);
            b.set(w, st(85, 0), 1, 13, 1, sbb);
            b.set(w, st(85, 0), 1, 14, 1, sbb);
            b.set(w, st(85, 0), 4, 13, 1, sbb);
            b.set(w, st(85, 0), 4, 14, 1, sbb);
            b.set(w, st(85, 0), 1, 13, 4, sbb);
            b.set(w, st(85, 0), 1, 14, 4, sbb);
            b.set(w, st(85, 0), 4, 13, 4, sbb);
            b.set(w, st(85, 0), 4, 14, 4, sbb);
            b.fill(w, sbb, 1, 15, 1, 4, 15, 4, st(4, 0), st(4, 0), false);

            for i in 0..=5 {
                for j in 0..=5 {
                    if j == 0 || j == 5 || i == 0 || i == 5 {
                        b.set(w, st(13, 0), j, 11, i, sbb);
                        b.clear_up(w, j, 12, i, sbb);
                    }
                }
            }

            return true;
            }
            Kind::Torch => {
            
            b.fill(w, sbb, 0, 0, 0, 2, 3, 1, st(0, 0), st(0, 0), false);
            b.set(w, st(85, 0), 1, 0, 0, sbb);
            b.set(w, st(85, 0), 1, 1, 0, sbb);
            b.set(w, st(85, 0), 1, 2, 0, sbb);
            b.set(w, st(35, 15), 1, 3, 0, sbb);
            let flag = f == Facing::East || f == Facing::North;
            b.set(w, st(50, torch_meta(f.rotate_y())), if flag { 2 } else { 0 }, 3, 0, sbb);
            b.set(w, st(50, torch_meta(f)), 1, 3, 1, sbb);
            b.set(w, st(50, torch_meta(f.rotate_ccw())), if flag { 0 } else { 2 }, 3, 0, sbb);
            b.set(w, st(50, torch_meta(f.opposite())), 1, 3, -1, sbb);
            return true;
            }
            Kind::House1 => {
            
            b.fill(w, sbb, 1, 1, 1, 7, 5, 4, st(0, 0), st(0, 0), false);
            b.fill(w, sbb, 0, 0, 0, 8, 0, 5, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 0, 5, 0, 8, 5, 5, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 0, 6, 1, 8, 6, 4, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 0, 7, 2, 8, 7, 3, st(4, 0), st(4, 0), false);
            let i = b.meta(53, 3);
            let j = b.meta(53, 2);

            for k in -1..=2 {
                for l in 0..=8 {
                    b.set(w, st(53, (i) as u16), l, 6 + k, k, sbb);
                    b.set(w, st(53, (j) as u16), l, 6 + k, 5 - k, sbb);
                }
            }

            b.fill(w, sbb, 0, 1, 0, 0, 1, 5, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 1, 1, 5, 8, 1, 5, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 8, 1, 0, 8, 1, 4, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 2, 1, 0, 7, 1, 0, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 0, 2, 0, 0, 4, 0, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 0, 2, 5, 0, 4, 5, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 8, 2, 5, 8, 4, 5, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 8, 2, 0, 8, 4, 0, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 0, 2, 1, 0, 4, 4, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 1, 2, 5, 7, 4, 5, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 8, 2, 1, 8, 4, 4, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 1, 2, 0, 7, 4, 0, st(5, 0), st(5, 0), false);
            b.set(w, st(102, 0), 4, 2, 0, sbb);
            b.set(w, st(102, 0), 5, 2, 0, sbb);
            b.set(w, st(102, 0), 6, 2, 0, sbb);
            b.set(w, st(102, 0), 4, 3, 0, sbb);
            b.set(w, st(102, 0), 5, 3, 0, sbb);
            b.set(w, st(102, 0), 6, 3, 0, sbb);
            b.set(w, st(102, 0), 0, 2, 2, sbb);
            b.set(w, st(102, 0), 0, 2, 3, sbb);
            b.set(w, st(102, 0), 0, 3, 2, sbb);
            b.set(w, st(102, 0), 0, 3, 3, sbb);
            b.set(w, st(102, 0), 8, 2, 2, sbb);
            b.set(w, st(102, 0), 8, 2, 3, sbb);
            b.set(w, st(102, 0), 8, 3, 2, sbb);
            b.set(w, st(102, 0), 8, 3, 3, sbb);
            b.set(w, st(102, 0), 2, 2, 5, sbb);
            b.set(w, st(102, 0), 3, 2, 5, sbb);
            b.set(w, st(102, 0), 5, 2, 5, sbb);
            b.set(w, st(102, 0), 6, 2, 5, sbb);
            b.fill(w, sbb, 1, 4, 1, 7, 4, 1, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 1, 4, 4, 7, 4, 4, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 1, 3, 4, 7, 3, 4, st(47, 0), st(47, 0), false);
            b.set(w, st(5, 0), 7, 1, 4, sbb);
            b.set(w, st(53, (b.meta(53, 0)) as u16), 7, 1, 3, sbb);
            let j1 = b.meta(53, 3);
            b.set(w, st(53, (j1) as u16), 6, 1, 4, sbb);
            b.set(w, st(53, (j1) as u16), 5, 1, 4, sbb);
            b.set(w, st(53, (j1) as u16), 4, 1, 4, sbb);
            b.set(w, st(53, (j1) as u16), 3, 1, 4, sbb);
            b.set(w, st(85, 0), 6, 1, 3, sbb);
            b.set(w, st(72, 0), 6, 2, 3, sbb);
            b.set(w, st(85, 0), 4, 1, 3, sbb);
            b.set(w, st(72, 0), 4, 2, 3, sbb);
            b.set(w, st(58, 0), 7, 1, 1, sbb);
            b.set(w, st(0, 0), 1, 1, 0, sbb);
            b.set(w, st(0, 0), 1, 2, 0, sbb);
            b.door(w, sbb, 1, 1, 0, Facing::from_horizontal(b.meta(64, 1)));
            if b.is_air(w, 1, 0, -1, sbb) && !b.is_air(w, 1, -1, -1, sbb) {
                b.set(w, st(67, (b.meta(67, 3)) as u16), 1, 0, -1, sbb);
            }

            for k1 in 0..6 {
                for i1 in 0..9 {
                    b.clear_up(w, i1, 9, k1, sbb);
                    b.fill_down(w, st(4, 0), i1, -1, k1, sbb);
                }
            }

            villagers(&b, vcount, sbb, 2, 1, 2, 1);
            return true;
            }
            Kind::Field1 { crops } => {
            
            b.fill(w, sbb, 0, 1, 0, 12, 4, 8, st(0, 0), st(0, 0), false);
            b.fill(w, sbb, 1, 0, 1, 2, 0, 7, st(60, 0), st(60, 0), false);
            b.fill(w, sbb, 4, 0, 1, 5, 0, 7, st(60, 0), st(60, 0), false);
            b.fill(w, sbb, 7, 0, 1, 8, 0, 7, st(60, 0), st(60, 0), false);
            b.fill(w, sbb, 10, 0, 1, 11, 0, 7, st(60, 0), st(60, 0), false);
            b.fill(w, sbb, 0, 0, 0, 0, 0, 8, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 6, 0, 0, 6, 0, 8, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 12, 0, 0, 12, 0, 8, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 1, 0, 0, 11, 0, 0, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 1, 0, 8, 11, 0, 8, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 3, 0, 1, 3, 0, 7, st(9, 0), st(9, 0), false);
            b.fill(w, sbb, 9, 0, 1, 9, 0, 7, st(9, 0), st(9, 0), false);

            for i in 1..=7 {
                b.set(w, st(crops[0], range(r, 2, 7) as u16), 1, 1, i, sbb);
                b.set(w, st(crops[0], range(r, 2, 7) as u16), 2, 1, i, sbb);
                b.set(w, st(crops[1], range(r, 2, 7) as u16), 4, 1, i, sbb);
                b.set(w, st(crops[1], range(r, 2, 7) as u16), 5, 1, i, sbb);
                b.set(w, st(crops[2], range(r, 2, 7) as u16), 7, 1, i, sbb);
                b.set(w, st(crops[2], range(r, 2, 7) as u16), 8, 1, i, sbb);
                b.set(w, st(crops[3], range(r, 2, 7) as u16), 10, 1, i, sbb);
                b.set(w, st(crops[3], range(r, 2, 7) as u16), 11, 1, i, sbb);
            }

            for k in 0..9 {
                for j in 0..13 {
                    b.clear_up(w, j, 4, k, sbb);
                    b.fill_down(w, st(3, 0), j, -1, k, sbb);
                }
            }

            return true;
            }
            Kind::Field2 { crops } => {
            
            b.fill(w, sbb, 0, 1, 0, 6, 4, 8, st(0, 0), st(0, 0), false);
            b.fill(w, sbb, 1, 0, 1, 2, 0, 7, st(60, 0), st(60, 0), false);
            b.fill(w, sbb, 4, 0, 1, 5, 0, 7, st(60, 0), st(60, 0), false);
            b.fill(w, sbb, 0, 0, 0, 0, 0, 8, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 6, 0, 0, 6, 0, 8, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 1, 0, 0, 5, 0, 0, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 1, 0, 8, 5, 0, 8, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 3, 0, 1, 3, 0, 7, st(9, 0), st(9, 0), false);

            for i in 1..=7 {
                b.set(w, st(crops[0], range(r, 2, 7) as u16), 1, 1, i, sbb);
                b.set(w, st(crops[0], range(r, 2, 7) as u16), 2, 1, i, sbb);
                b.set(w, st(crops[1], range(r, 2, 7) as u16), 4, 1, i, sbb);
                b.set(w, st(crops[1], range(r, 2, 7) as u16), 5, 1, i, sbb);
            }

            for k in 0..9 {
                for j in 0..7 {
                    b.clear_up(w, j, 4, k, sbb);
                    b.fill_down(w, st(3, 0), j, -1, k, sbb);
                }
            }

            return true;
            }
            Kind::Hall => {
            
            b.fill(w, sbb, 1, 1, 1, 7, 4, 4, st(0, 0), st(0, 0), false);
            b.fill(w, sbb, 2, 1, 6, 8, 4, 10, st(0, 0), st(0, 0), false);
            b.fill(w, sbb, 2, 0, 6, 8, 0, 10, st(3, 0), st(3, 0), false);
            b.set(w, st(4, 0), 6, 0, 6, sbb);
            b.fill(w, sbb, 2, 1, 6, 2, 1, 10, st(85, 0), st(85, 0), false);
            b.fill(w, sbb, 8, 1, 6, 8, 1, 10, st(85, 0), st(85, 0), false);
            b.fill(w, sbb, 3, 1, 10, 7, 1, 10, st(85, 0), st(85, 0), false);
            b.fill(w, sbb, 1, 0, 1, 7, 0, 4, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 0, 0, 0, 0, 3, 5, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 8, 0, 0, 8, 3, 5, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 1, 0, 0, 7, 1, 0, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 1, 0, 5, 7, 1, 5, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 1, 2, 0, 7, 3, 0, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 1, 2, 5, 7, 3, 5, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 0, 4, 1, 8, 4, 1, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 0, 4, 4, 8, 4, 4, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 0, 5, 2, 8, 5, 3, st(5, 0), st(5, 0), false);
            b.set(w, st(5, 0), 0, 4, 2, sbb);
            b.set(w, st(5, 0), 0, 4, 3, sbb);
            b.set(w, st(5, 0), 8, 4, 2, sbb);
            b.set(w, st(5, 0), 8, 4, 3, sbb);
            let i = b.meta(53, 3);
            let j = b.meta(53, 2);

            for k in -1..=2 {
                for l in 0..=8 {
                    b.set(w, st(53, (i) as u16), l, 4 + k, k, sbb);
                    b.set(w, st(53, (j) as u16), l, 4 + k, 5 - k, sbb);
                }
            }

            b.set(w, st(17, 0), 0, 2, 1, sbb);
            b.set(w, st(17, 0), 0, 2, 4, sbb);
            b.set(w, st(17, 0), 8, 2, 1, sbb);
            b.set(w, st(17, 0), 8, 2, 4, sbb);
            b.set(w, st(102, 0), 0, 2, 2, sbb);
            b.set(w, st(102, 0), 0, 2, 3, sbb);
            b.set(w, st(102, 0), 8, 2, 2, sbb);
            b.set(w, st(102, 0), 8, 2, 3, sbb);
            b.set(w, st(102, 0), 2, 2, 5, sbb);
            b.set(w, st(102, 0), 3, 2, 5, sbb);
            b.set(w, st(102, 0), 5, 2, 0, sbb);
            b.set(w, st(102, 0), 6, 2, 5, sbb);
            b.set(w, st(85, 0), 2, 1, 3, sbb);
            b.set(w, st(72, 0), 2, 2, 3, sbb);
            b.set(w, st(5, 0), 1, 1, 4, sbb);
            b.set(w, st(53, (b.meta(53, 3)) as u16), 2, 1, 4, sbb);
            b.set(w, st(53, (b.meta(53, 1)) as u16), 1, 1, 3, sbb);
            b.fill(w, sbb, 5, 0, 1, 7, 0, 3, st(43, 0), st(43, 0), false);
            b.set(w, st(43, 0), 6, 1, 1, sbb);
            b.set(w, st(43, 0), 6, 1, 2, sbb);
            b.set(w, st(0, 0), 2, 1, 0, sbb);
            b.set(w, st(0, 0), 2, 2, 0, sbb);
            b.set(w, st(50, torch_meta(f)), 2, 3, 1, sbb);
            b.door(w, sbb, 2, 1, 0, Facing::from_horizontal(b.meta(64, 1)));
            if b.is_air(w, 2, 0, -1, sbb) && !b.is_air(w, 2, -1, -1, sbb) {
                b.set(w, st(67, (b.meta(67, 3)) as u16), 2, 0, -1, sbb);
            }

            b.set(w, st(0, 0), 6, 1, 5, sbb);
            b.set(w, st(0, 0), 6, 2, 5, sbb);
            b.set(w, st(50, torch_meta(f.opposite())), 6, 3, 4, sbb);
            b.door(w, sbb, 6, 1, 5, Facing::from_horizontal(b.meta(64, 1)));

            for i1 in 0..5 {
                for j1 in 0..9 {
                    b.clear_up(w, j1, 7, i1, sbb);
                    b.fill_down(w, st(4, 0), j1, -1, i1, sbb);
                }
            }

            villagers(&b, vcount, sbb, 4, 1, 2, 2);
            return true;
            }
            Kind::House4Garden { terrace } => {
            
            b.fill(w, sbb, 0, 0, 0, 4, 0, 4, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 0, 4, 0, 4, 4, 4, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 1, 4, 1, 3, 4, 3, st(5, 0), st(5, 0), false);
            b.set(w, st(4, 0), 0, 1, 0, sbb);
            b.set(w, st(4, 0), 0, 2, 0, sbb);
            b.set(w, st(4, 0), 0, 3, 0, sbb);
            b.set(w, st(4, 0), 4, 1, 0, sbb);
            b.set(w, st(4, 0), 4, 2, 0, sbb);
            b.set(w, st(4, 0), 4, 3, 0, sbb);
            b.set(w, st(4, 0), 0, 1, 4, sbb);
            b.set(w, st(4, 0), 0, 2, 4, sbb);
            b.set(w, st(4, 0), 0, 3, 4, sbb);
            b.set(w, st(4, 0), 4, 1, 4, sbb);
            b.set(w, st(4, 0), 4, 2, 4, sbb);
            b.set(w, st(4, 0), 4, 3, 4, sbb);
            b.fill(w, sbb, 0, 1, 1, 0, 3, 3, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 4, 1, 1, 4, 3, 3, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 1, 1, 4, 3, 3, 4, st(5, 0), st(5, 0), false);
            b.set(w, st(102, 0), 0, 2, 2, sbb);
            b.set(w, st(102, 0), 2, 2, 4, sbb);
            b.set(w, st(102, 0), 4, 2, 2, sbb);
            b.set(w, st(5, 0), 1, 1, 0, sbb);
            b.set(w, st(5, 0), 1, 2, 0, sbb);
            b.set(w, st(5, 0), 1, 3, 0, sbb);
            b.set(w, st(5, 0), 2, 3, 0, sbb);
            b.set(w, st(5, 0), 3, 3, 0, sbb);
            b.set(w, st(5, 0), 3, 2, 0, sbb);
            b.set(w, st(5, 0), 3, 1, 0, sbb);
            if b.is_air(w, 2, 0, -1, sbb) && !b.is_air(w, 2, -1, -1, sbb) {
                b.set(w, st(67, (b.meta(67, 3)) as u16), 2, 0, -1, sbb);
            }

            b.fill(w, sbb, 1, 1, 1, 3, 3, 3, st(0, 0), st(0, 0), false);
            if *terrace {
                b.set(w, st(85, 0), 0, 5, 0, sbb);
                b.set(w, st(85, 0), 1, 5, 0, sbb);
                b.set(w, st(85, 0), 2, 5, 0, sbb);
                b.set(w, st(85, 0), 3, 5, 0, sbb);
                b.set(w, st(85, 0), 4, 5, 0, sbb);
                b.set(w, st(85, 0), 0, 5, 4, sbb);
                b.set(w, st(85, 0), 1, 5, 4, sbb);
                b.set(w, st(85, 0), 2, 5, 4, sbb);
                b.set(w, st(85, 0), 3, 5, 4, sbb);
                b.set(w, st(85, 0), 4, 5, 4, sbb);
                b.set(w, st(85, 0), 4, 5, 1, sbb);
                b.set(w, st(85, 0), 4, 5, 2, sbb);
                b.set(w, st(85, 0), 4, 5, 3, sbb);
                b.set(w, st(85, 0), 0, 5, 1, sbb);
                b.set(w, st(85, 0), 0, 5, 2, sbb);
                b.set(w, st(85, 0), 0, 5, 3, sbb);
            }

            if *terrace {
                let i = b.meta(65, 3);
                b.set(w, st(65, (i) as u16), 3, 1, 3, sbb);
                b.set(w, st(65, (i) as u16), 3, 2, 3, sbb);
                b.set(w, st(65, (i) as u16), 3, 3, 3, sbb);
                b.set(w, st(65, (i) as u16), 3, 4, 3, sbb);
            }

            b.set(w, st(50, torch_meta(f)), 2, 3, 1, sbb);

            for k in 0..5 {
                for j in 0..5 {
                    b.clear_up(w, j, 6, k, sbb);
                    b.fill_down(w, st(4, 0), j, -1, k, sbb);
                }
            }

            villagers(&b, vcount, sbb, 1, 1, 2, 1);
            return true;
            }
            Kind::WoodHut { tall, table } => {
            
            b.fill(w, sbb, 1, 1, 1, 3, 5, 4, st(0, 0), st(0, 0), false);
            b.fill(w, sbb, 0, 0, 0, 3, 0, 4, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 1, 0, 1, 2, 0, 3, st(3, 0), st(3, 0), false);
            if *tall {
                b.fill(w, sbb, 1, 4, 1, 2, 4, 3, st(17, 0), st(17, 0), false);
            } else {
                b.fill(w, sbb, 1, 5, 1, 2, 5, 3, st(17, 0), st(17, 0), false);
            }

            b.set(w, st(17, 0), 1, 4, 0, sbb);
            b.set(w, st(17, 0), 2, 4, 0, sbb);
            b.set(w, st(17, 0), 1, 4, 4, sbb);
            b.set(w, st(17, 0), 2, 4, 4, sbb);
            b.set(w, st(17, 0), 0, 4, 1, sbb);
            b.set(w, st(17, 0), 0, 4, 2, sbb);
            b.set(w, st(17, 0), 0, 4, 3, sbb);
            b.set(w, st(17, 0), 3, 4, 1, sbb);
            b.set(w, st(17, 0), 3, 4, 2, sbb);
            b.set(w, st(17, 0), 3, 4, 3, sbb);
            b.fill(w, sbb, 0, 1, 0, 0, 3, 0, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 3, 1, 0, 3, 3, 0, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 0, 1, 4, 0, 3, 4, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 3, 1, 4, 3, 3, 4, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 0, 1, 1, 0, 3, 3, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 3, 1, 1, 3, 3, 3, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 1, 1, 0, 2, 3, 0, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 1, 1, 4, 2, 3, 4, st(5, 0), st(5, 0), false);
            b.set(w, st(102, 0), 0, 2, 2, sbb);
            b.set(w, st(102, 0), 3, 2, 2, sbb);
            if *table > 0 {
                b.set(w, st(85, 0), *table, 1, 3, sbb);
                b.set(w, st(72, 0), *table, 2, 3, sbb);
            }

            b.set(w, st(0, 0), 1, 1, 0, sbb);
            b.set(w, st(0, 0), 1, 2, 0, sbb);
            b.door(w, sbb, 1, 1, 0, Facing::from_horizontal(b.meta(64, 1)));
            if b.is_air(w, 1, 0, -1, sbb) && !b.is_air(w, 1, -1, -1, sbb) {
                b.set(w, st(67, (b.meta(67, 3)) as u16), 1, 0, -1, sbb);
            }

            for i in 0..5 {
                for j in 0..4 {
                    b.clear_up(w, j, 6, i, sbb);
                    b.fill_down(w, st(4, 0), j, -1, i, sbb);
                }
            }

            villagers(&b, vcount, sbb, 1, 1, 2, 1);
            return true;
            }
            Kind::Church => {
            
            b.fill(w, sbb, 1, 1, 1, 3, 3, 7, st(0, 0), st(0, 0), false);
            b.fill(w, sbb, 1, 5, 1, 3, 9, 3, st(0, 0), st(0, 0), false);
            b.fill(w, sbb, 1, 0, 0, 3, 0, 8, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 1, 1, 0, 3, 10, 0, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 0, 1, 1, 0, 10, 3, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 4, 1, 1, 4, 10, 3, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 0, 0, 4, 0, 4, 7, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 4, 0, 4, 4, 4, 7, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 1, 1, 8, 3, 4, 8, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 1, 5, 4, 3, 10, 4, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 1, 5, 5, 3, 5, 7, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 0, 9, 0, 4, 9, 4, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 0, 4, 0, 4, 4, 4, st(4, 0), st(4, 0), false);
            b.set(w, st(4, 0), 0, 11, 2, sbb);
            b.set(w, st(4, 0), 4, 11, 2, sbb);
            b.set(w, st(4, 0), 2, 11, 0, sbb);
            b.set(w, st(4, 0), 2, 11, 4, sbb);
            b.set(w, st(4, 0), 1, 1, 6, sbb);
            b.set(w, st(4, 0), 1, 1, 7, sbb);
            b.set(w, st(4, 0), 2, 1, 7, sbb);
            b.set(w, st(4, 0), 3, 1, 6, sbb);
            b.set(w, st(4, 0), 3, 1, 7, sbb);
            b.set(w, st(67, (b.meta(67, 3)) as u16), 1, 1, 5, sbb);
            b.set(w, st(67, (b.meta(67, 3)) as u16), 2, 1, 6, sbb);
            b.set(w, st(67, (b.meta(67, 3)) as u16), 3, 1, 5, sbb);
            b.set(w, st(67, (b.meta(67, 1)) as u16), 1, 2, 7, sbb);
            b.set(w, st(67, (b.meta(67, 0)) as u16), 3, 2, 7, sbb);
            b.set(w, st(102, 0), 0, 2, 2, sbb);
            b.set(w, st(102, 0), 0, 3, 2, sbb);
            b.set(w, st(102, 0), 4, 2, 2, sbb);
            b.set(w, st(102, 0), 4, 3, 2, sbb);
            b.set(w, st(102, 0), 0, 6, 2, sbb);
            b.set(w, st(102, 0), 0, 7, 2, sbb);
            b.set(w, st(102, 0), 4, 6, 2, sbb);
            b.set(w, st(102, 0), 4, 7, 2, sbb);
            b.set(w, st(102, 0), 2, 6, 0, sbb);
            b.set(w, st(102, 0), 2, 7, 0, sbb);
            b.set(w, st(102, 0), 2, 6, 4, sbb);
            b.set(w, st(102, 0), 2, 7, 4, sbb);
            b.set(w, st(102, 0), 0, 3, 6, sbb);
            b.set(w, st(102, 0), 4, 3, 6, sbb);
            b.set(w, st(102, 0), 2, 3, 8, sbb);
            b.set(w, st(50, torch_meta(f.opposite())), 2, 4, 7, sbb);
            b.set(w, st(50, torch_meta(f.rotate_y())), 1, 4, 6, sbb);
            b.set(w, st(50, torch_meta(f.rotate_ccw())), 3, 4, 6, sbb);
            b.set(w, st(50, torch_meta(f)), 2, 4, 5, sbb);
            let i = b.meta(65, 4);

            for j in 1..=9 {
                b.set(w, st(65, (i) as u16), 3, j, 3, sbb);
            }

            b.set(w, st(0, 0), 2, 1, 0, sbb);
            b.set(w, st(0, 0), 2, 2, 0, sbb);
            b.door(w, sbb, 2, 1, 0, Facing::from_horizontal(b.meta(64, 1)));
            if b.is_air(w, 2, 0, -1, sbb) && !b.is_air(w, 2, -1, -1, sbb) {
                b.set(w, st(67, (b.meta(67, 3)) as u16), 2, 0, -1, sbb);
            }

            for l in 0..9 {
                for k in 0..5 {
                    b.clear_up(w, k, 12, l, sbb);
                    b.fill_down(w, st(4, 0), k, -1, l, sbb);
                }
            }

            villagers(&b, vcount, sbb, 2, 1, 2, 1);
            return true;
            }
            Kind::House2 { chest } => {
            
            b.fill(w, sbb, 0, 1, 0, 9, 4, 6, st(0, 0), st(0, 0), false);
            b.fill(w, sbb, 0, 0, 0, 9, 0, 6, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 0, 4, 0, 9, 4, 6, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 0, 5, 0, 9, 5, 6, st(44, 0), st(44, 0), false);
            b.fill(w, sbb, 1, 5, 1, 8, 5, 5, st(0, 0), st(0, 0), false);
            b.fill(w, sbb, 1, 1, 0, 2, 3, 0, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 0, 1, 0, 0, 4, 0, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 3, 1, 0, 3, 4, 0, st(17, 0), st(17, 0), false);
            b.fill(w, sbb, 0, 1, 6, 0, 4, 6, st(17, 0), st(17, 0), false);
            b.set(w, st(5, 0), 3, 3, 1, sbb);
            b.fill(w, sbb, 3, 1, 2, 3, 3, 2, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 4, 1, 3, 5, 3, 3, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 0, 1, 1, 0, 3, 5, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 1, 1, 6, 5, 3, 6, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 5, 1, 0, 5, 3, 0, st(85, 0), st(85, 0), false);
            b.fill(w, sbb, 9, 1, 0, 9, 3, 0, st(85, 0), st(85, 0), false);
            b.fill(w, sbb, 6, 1, 4, 9, 4, 6, st(4, 0), st(4, 0), false);
            b.set(w, st(10, 0), 7, 1, 5, sbb);
            b.set(w, st(10, 0), 8, 1, 5, sbb);
            b.set(w, st(101, 0), 9, 2, 5, sbb);
            b.set(w, st(101, 0), 9, 2, 4, sbb);
            b.fill(w, sbb, 7, 2, 4, 8, 2, 5, st(0, 0), st(0, 0), false);
            b.set(w, st(4, 0), 6, 1, 3, sbb);
            b.set(w, st(61, 2), 6, 2, 3, sbb);
            b.set(w, st(61, 2), 6, 3, 3, sbb);
            b.set(w, st(43, 0), 8, 1, 1, sbb);
            b.set(w, st(102, 0), 0, 2, 2, sbb);
            b.set(w, st(102, 0), 0, 2, 4, sbb);
            b.set(w, st(102, 0), 2, 2, 6, sbb);
            b.set(w, st(102, 0), 4, 2, 6, sbb);
            b.set(w, st(85, 0), 2, 1, 4, sbb);
            b.set(w, st(72, 0), 2, 2, 4, sbb);
            b.set(w, st(5, 0), 1, 1, 5, sbb);
            b.set(w, st(53, (b.meta(53, 3)) as u16), 2, 1, 5, sbb);
            b.set(w, st(53, (b.meta(53, 1)) as u16), 1, 1, 4, sbb);
            if !*chest && sbb.contains(b.wx(5, 5), b.wy(1), b.wz(5, 5)) {
                *chest = true;
                let loot = loot_list(&SMITH_LOOT);
                let n = 3 + r.next_int_n(6);
                b.chest(w, sbb, r, 5, 1, 5, &loot, n);
            }

            for i in 6..=8 {
                if b.is_air(w, i, 0, -1, sbb) && !b.is_air(w, i, -1, -1, sbb) {
                    b.set(w, st(67, (b.meta(67, 3)) as u16), i, 0, -1, sbb);
                }
            }

            for k in 0..7 {
                for j in 0..10 {
                    b.clear_up(w, j, 6, k, sbb);
                    b.fill_down(w, st(4, 0), j, -1, k, sbb);
                }
            }

            villagers(&b, vcount, sbb, 7, 1, 1, 1);
            return true;
            }
            Kind::House3 => {
            
            b.fill(w, sbb, 1, 1, 1, 7, 4, 4, st(0, 0), st(0, 0), false);
            b.fill(w, sbb, 2, 1, 6, 8, 4, 10, st(0, 0), st(0, 0), false);
            b.fill(w, sbb, 2, 0, 5, 8, 0, 10, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 1, 0, 1, 7, 0, 4, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 0, 0, 0, 0, 3, 5, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 8, 0, 0, 8, 3, 10, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 1, 0, 0, 7, 2, 0, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 1, 0, 5, 2, 1, 5, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 2, 0, 6, 2, 3, 10, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 3, 0, 10, 7, 3, 10, st(4, 0), st(4, 0), false);
            b.fill(w, sbb, 1, 2, 0, 7, 3, 0, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 1, 2, 5, 2, 3, 5, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 0, 4, 1, 8, 4, 1, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 0, 4, 4, 3, 4, 4, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 0, 5, 2, 8, 5, 3, st(5, 0), st(5, 0), false);
            b.set(w, st(5, 0), 0, 4, 2, sbb);
            b.set(w, st(5, 0), 0, 4, 3, sbb);
            b.set(w, st(5, 0), 8, 4, 2, sbb);
            b.set(w, st(5, 0), 8, 4, 3, sbb);
            b.set(w, st(5, 0), 8, 4, 4, sbb);
            let i = b.meta(53, 3);
            let j = b.meta(53, 2);

            for k in -1..=2 {
                for l in 0..=8 {
                    b.set(w, st(53, (i) as u16), l, 4 + k, k, sbb);
                    if (k > -1 || l <= 1) && (k > 0 || l <= 3) && (k > 1 || l <= 4 || l >= 6) {
                        b.set(w, st(53, (j) as u16), l, 4 + k, 5 - k, sbb);
                    }
                }
            }

            b.fill(w, sbb, 3, 4, 5, 3, 4, 10, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 7, 4, 2, 7, 4, 10, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 4, 5, 4, 4, 5, 10, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 6, 5, 4, 6, 5, 10, st(5, 0), st(5, 0), false);
            b.fill(w, sbb, 5, 6, 3, 5, 6, 10, st(5, 0), st(5, 0), false);
            let k1 = b.meta(53, 0);

            for l1 in (1..=4).rev() {
                b.set(w, st(5, 0), l1, 2 + l1, 7 - l1, sbb);

                for i1 in 8 - l1..=10 {
                    b.set(w, st(53, (k1) as u16), l1, 2 + l1, i1, sbb);
                }
            }

            let i2 = b.meta(53, 1);
            b.set(w, st(5, 0), 6, 6, 3, sbb);
            b.set(w, st(5, 0), 7, 5, 4, sbb);
            b.set(w, st(53, (i2) as u16), 6, 6, 4, sbb);

            for j2 in 6..=8 {
                for j1 in 5..=10 {
                    b.set(w, st(53, (i2) as u16), j2, 12 - j2, j1, sbb);
                }
            }

            b.set(w, st(17, 0), 0, 2, 1, sbb);
            b.set(w, st(17, 0), 0, 2, 4, sbb);
            b.set(w, st(102, 0), 0, 2, 2, sbb);
            b.set(w, st(102, 0), 0, 2, 3, sbb);
            b.set(w, st(17, 0), 4, 2, 0, sbb);
            b.set(w, st(102, 0), 5, 2, 0, sbb);
            b.set(w, st(17, 0), 6, 2, 0, sbb);
            b.set(w, st(17, 0), 8, 2, 1, sbb);
            b.set(w, st(102, 0), 8, 2, 2, sbb);
            b.set(w, st(102, 0), 8, 2, 3, sbb);
            b.set(w, st(17, 0), 8, 2, 4, sbb);
            b.set(w, st(5, 0), 8, 2, 5, sbb);
            b.set(w, st(17, 0), 8, 2, 6, sbb);
            b.set(w, st(102, 0), 8, 2, 7, sbb);
            b.set(w, st(102, 0), 8, 2, 8, sbb);
            b.set(w, st(17, 0), 8, 2, 9, sbb);
            b.set(w, st(17, 0), 2, 2, 6, sbb);
            b.set(w, st(102, 0), 2, 2, 7, sbb);
            b.set(w, st(102, 0), 2, 2, 8, sbb);
            b.set(w, st(17, 0), 2, 2, 9, sbb);
            b.set(w, st(17, 0), 4, 4, 10, sbb);
            b.set(w, st(102, 0), 5, 4, 10, sbb);
            b.set(w, st(17, 0), 6, 4, 10, sbb);
            b.set(w, st(5, 0), 5, 5, 10, sbb);
            b.set(w, st(0, 0), 2, 1, 0, sbb);
            b.set(w, st(0, 0), 2, 2, 0, sbb);
            b.set(w, st(50, torch_meta(f)), 2, 3, 1, sbb);
            b.door(w, sbb, 2, 1, 0, Facing::from_horizontal(b.meta(64, 1)));
            b.fill(w, sbb, 1, 0, -1, 3, 2, -1, st(0, 0), st(0, 0), false);
            if b.is_air(w, 2, 0, -1, sbb) && !b.is_air(w, 2, -1, -1, sbb) {
                b.set(w, st(67, (b.meta(67, 3)) as u16), 2, 0, -1, sbb);
            }

            for k2 in 0..5 {
                for i3 in 0..9 {
                    b.clear_up(w, i3, 7, k2, sbb);
                    b.fill_down(w, st(4, 0), i3, -1, k2, sbb);
                }
            }

            for l2 in 5..11 {
                for j3 in 2..9 {
                    b.clear_up(w, j3, 7, l2, sbb);
                    b.fill_down(w, st(4, 0), j3, -1, l2, sbb);
                }
            }

            villagers(&b, vcount, sbb, 4, 1, 2, 2);
            return true;
            }
        }
    }
}

/// aqv MapGenVillage — 거리 32, 간격 8, 크기 0
pub struct MapGen {
    pub starts: JavaMap<Start<P>>,
    pub size: i32,
    pub distance: i32,
    pub min_spacing: i32,
}

impl Default for MapGen {
    fn default() -> Self {
        MapGen { starts: JavaMap::default(), size: 0, distance: 32, min_spacing: 8 }
    }
}

impl MapGen {
    /// aqv.a(int,int) canSpawnStructureAtCoords
    pub(crate) fn can_spawn(&self, seed: i64, biomes: &mut Biomes, i: i32, j: i32) -> bool {
        let (k, l) = (i, j);
        let (mut i, mut j) = (i, j);
        if i < 0 {
            i -= self.distance - 1;
        }
        if j < 0 {
            j -= self.distance - 1;
        }
        let mut i1 = i / self.distance;
        let mut j1 = j / self.distance;
        let mut r = R::new((i1 as i64).wrapping_mul(341873128712).wrapping_add((j1 as i64).wrapping_mul(132897987541)).wrapping_add(seed).wrapping_add(10387312));
        i1 *= self.distance;
        j1 *= self.distance;
        i1 += r.next_int_n(self.distance - self.min_spacing);
        j1 += r.next_int_n(self.distance - self.min_spacing);
        if k == i1 && l == j1 {
            // areBiomesViable(k*16+8, l*16+8, 0, …)
            let (x, z) = ((k * 16 + 8) >> 2, (l * 16 + 8) >> 2);
            return biomes.gen_layer.get_ints(x, z, 1, 1).iter().all(|b| BIOMES.contains(b));
        }
        false
    }

    /// aqq.a recursiveGenerate
    pub fn recursive(&mut self, r: &mut R, seed: i64, biomes: &mut Biomes, i: i32, j: i32) {
        let key = chunk_key(i, j);
        if self.starts.contains(key) {
            return;
        }
        r.next_int();
        if self.can_spawn(seed, biomes, i, j) {
            let s = start(r, biomes, i, j, self.size);
            self.starts.insert(key, s);
        }
    }

    /// aqq.a(adm, Random, adg) generateStructure — 지은 게 있으면 true
    pub fn generate<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, cx: i32, cz: i32) -> bool {
        let sbb = chunk_box(cx, cz);
        let mut any = false;
        for i in self.starts.order() {
            let s = self.starts.get_mut_at(i);
            if s.valid && s.bb.intersects_xz(sbb.x0, sbb.z0, sbb.x1, sbb.z1) {
                s.pieces.retain_mut(|p| !p.b.bb.intersects(&sbb) || p.add_parts(w, r, &sbb));
                any = true;
            }
        }
        any
    }
}
