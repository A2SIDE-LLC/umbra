//! ---- fix12s-struct ---- 1.12 엔드 도시·엔드 배 (정품 bbh MapGenEndCity · bbh.a Start · bbi StructureEndCityPieces).
//! 틀은 `endcity/*.nbt` (실행 때 정품 jar 에서 — template.rs). 틀이 하나라도 없으면 도시를 짓지 않는다.

use super::template::{self, Nbt, Place, Rot, TPiece, Template};
use super::{chunk_key, Facing, BB, R};
use crate::WorldAccess;

/// 1.12 정품 모든 구조물 시작점 맵 bbu.c (fastutil Long2ObjectOpenHashMap(1024)) — 반복 순서까지 흉내낸다 (지우기 없음)
pub struct FastMap<V> {
    entries: Vec<(i64, V)>,
    /// 열린 주소 표 (항목 색인 + 1, 0 = 빔). 키 0 은 따로 (fastutil null 키 칸 = n)
    table: Vec<u32>,
    null_key: Option<usize>,
    index: std::collections::HashMap<i64, usize>,
}

impl<V> Default for FastMap<V> {
    fn default() -> Self {
        FastMap { entries: Vec::new(), table: vec![0; 2048], null_key: None, index: Default::default() }
    }
}

/// it.unimi.dsi.fastutil.HashCommon.mix(long)
fn mix(x: i64) -> i64 {
    let h = x.wrapping_mul(-7046029254386353131);
    let h = h ^ ((h as u64) >> 32) as i64;
    h ^ ((h as u64) >> 16) as i64
}

impl<V> FastMap<V> {
    pub fn contains(&self, k: i64) -> bool {
        self.index.contains_key(&k)
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    fn put_slot(table: &mut [u32], entries: &[(i64, V)], i: usize) {
        let mask = table.len() - 1;
        let mut pos = (mix(entries[i].0) as i32 as usize) & mask;
        while table[pos] != 0 {
            pos = (pos + 1) & mask;
        }
        table[pos] = i as u32 + 1;
    }
    pub fn insert(&mut self, k: i64, v: V) {
        if let Some(&i) = self.index.get(&k) {
            self.entries[i].1 = v;
            return;
        }
        let i = self.entries.len();
        self.entries.push((k, v));
        self.index.insert(k, i);
        if k == 0 {
            self.null_key = Some(i);
        } else {
            Self::put_slot(&mut self.table, &self.entries, i);
        }
        // size++ >= maxFill(= ceil(n·0.75)) → rehash(arraySize(size+1, 0.75)): 옛 표를 높은 칸부터 새 표로
        let n = self.table.len();
        let max_fill = ((n as f64 * 0.75).ceil() as usize).min(n - 1);
        if self.entries.len() >= max_fill {
            let want = (((self.entries.len() + 1) as f64 / 0.75).ceil() as usize).next_power_of_two().max(2);
            let mut nt = vec![0u32; want];
            for p in (0..n).rev() {
                if self.table[p] != 0 {
                    Self::put_slot(&mut nt, &self.entries, (self.table[p] - 1) as usize);
                }
            }
            self.table = nt;
        }
    }
    /// values().iterator() 순서: null 키 먼저, 그다음 칸 n−1 → 0
    pub fn order(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self.null_key.into_iter().collect();
        for p in (0..self.table.len()).rev() {
            if self.table[p] != 0 {
                v.push((self.table[p] - 1) as usize);
            }
        }
        v
    }
    pub fn get_at(&self, i: usize) -> &V {
        &self.entries[i].1
    }
    pub fn get_mut_at(&mut self, i: usize) -> &mut V {
        &mut self.entries[i].1
    }
}

/// 엔드 도시 틀 이름 (bbi 가 부르는 것 전부)
pub const NAMES: [&str; 20] = [
    "base_floor", "base_roof", "bridge_end", "bridge_gentle_stairs", "bridge_piece", "bridge_steep_stairs", "fat_tower_base", "fat_tower_middle",
    "fat_tower_top", "second_floor", "second_floor_2", "second_roof", "ship", "third_floor", "third_floor_c", "third_roof", "tower_base",
    "tower_piece", "tower_top", "tower_floor",
];

pub fn templates_present() -> bool {
    // tower_floor 는 정품 bbi 가 안 쓴다
    NAMES.iter().filter(|n| **n != "tower_floor").all(|n| template::get(&format!("endcity/{n}")).is_some())
}

/// 세울 엔티티 (셜커 Sentry · 겉날개 액자 Elytra) — 1.12 등록 이름 + NBT
#[derive(Clone, Debug, PartialEq)]
pub struct EntSpawn {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub nbt: Nbt,
}

/// bbh.a Start
#[derive(Clone, Debug)]
pub struct City {
    pub cx: i32,
    pub cz: i32,
    pub pieces: Vec<TPiece>,
    pub bb: BB,
    pub valid: bool,
}

#[derive(Default)]
pub struct EndCities {
    pub starts: FastMap<City>,
}

/// bbi.a(bcg,…) 틀 조각 (`endcity/` + 이름), OVERWRITE(a) = 엔티티 무시 / INSERT(b) = + 공기 안 놓음
fn piece(name: &str, pos: (i32, i32, i32), rot: Rot, overwrite: bool) -> TPiece {
    let tpl = template::get(&format!("endcity/{name}")).unwrap_or_else(|| std::sync::Arc::new(Template::default()));
    let place = Place { rot, ignore_entities: true, replaced: if overwrite { None } else { Some(0) }, ..Default::default() };
    TPiece::new(name, tpl, pos, place)
}

/// bbi.b(bcg, a, et, String, atm, boolean) addPiece
fn add(prev: &TPiece, off: (i32, i32, i32), name: &str, rot: Rot, ow: bool) -> TPiece {
    let mut t = piece(name, prev.pos, rot, ow);
    let d = Template::connected(&prev.place, off, &t.place, (0, 0, 0));
    t.offset(d.0, d.1, d.2);
    t
}

fn push(list: &mut Vec<TPiece>, t: TPiece) -> TPiece {
    list.push(t.clone());
    t
}

#[derive(Clone, Copy)]
enum Gen {
    House,
    Tower,
    Bridge,
    Fat,
}

const TOWER_BRIDGES: [(Rot, (i32, i32, i32)); 4] = [(Rot::None, (1, -1, 0)), (Rot::Cw90, (6, -1, 1)), (Rot::Ccw90, (0, -1, 5)), (Rot::Cw180, (5, -1, 6))];
const FAT_BRIDGES: [(Rot, (i32, i32, i32)); 4] = [(Rot::None, (4, -1, 0)), (Rot::Cw90, (12, -1, 4)), (Rot::Ccw90, (0, -1, 8)), (Rot::Cw180, (8, -1, 12))];

struct Builder {
    /// bbi.f(TOWER_BRIDGE_GENERATOR).a shipCreated
    ship: bool,
}

impl Builder {
    /// bbi.b(bcg, b, int, a, et, List, Random) recursiveChildren
    fn rec(&mut self, g: Gen, counter: i32, parent: &TPiece, start: Option<(i32, i32, i32)>, list: &mut Vec<TPiece>, r: &mut R) -> bool {
        if counter > 8 {
            return false;
        }
        let mut l2 = Vec::new();
        if self.build(g, counter, parent, start, &mut l2, r) {
            let mut clash = false;
            let i = r.next_int();
            for c in l2.iter_mut() {
                c.ty = i;
                if let Some(o) = list.iter().find(|o| o.bb.intersects(&c.bb)) {
                    if o.ty != parent.ty {
                        clash = true;
                        break;
                    }
                }
            }
            if !clash {
                list.extend(l2);
                return true;
            }
        }
        false
    }

    fn build(&mut self, g: Gen, counter: i32, p: &TPiece, start: Option<(i32, i32, i32)>, c: &mut Vec<TPiece>, r: &mut R) -> bool {
        let rot = p.place.rot;
        match g {
            Gen::House => {
                if counter > 8 {
                    return false;
                }
                let mut t = push(c, add(p, start.unwrap_or((0, 0, 0)), "base_floor", rot, true));
                match r.next_int_n(3) {
                    0 => {
                        push(c, add(&t, (-1, 4, -1), "base_roof", rot, true));
                    }
                    1 => {
                        t = push(c, add(&t, (-1, 0, -1), "second_floor_2", rot, false));
                        t = push(c, add(&t, (-1, 8, -1), "second_roof", rot, false));
                        self.rec(Gen::Tower, counter + 1, &t, None, c, r);
                    }
                    _ => {
                        t = push(c, add(&t, (-1, 0, -1), "second_floor_2", rot, false));
                        t = push(c, add(&t, (-1, 4, -1), "third_floor_c", rot, false));
                        t = push(c, add(&t, (-1, 8, -1), "third_roof", rot, true));
                        self.rec(Gen::Tower, counter + 1, &t, None, c, r);
                    }
                }
                true
            }
            Gen::Tower => {
                let ox = 3 + r.next_int_n(2);
                let oz = 3 + r.next_int_n(2);
                let mut t = push(c, add(p, (ox, -3, oz), "tower_base", rot, true));
                t = push(c, add(&t, (0, 7, 0), "tower_piece", rot, true));
                let mut t1 = if r.next_int_n(3) == 0 { Some(t.clone()) } else { None };
                let n = 1 + r.next_int_n(3);
                for j in 0..n {
                    t = push(c, add(&t, (0, 4, 0), "tower_piece", rot, true));
                    if j < n - 1 && r.next_bool() {
                        t1 = Some(t.clone());
                    }
                }
                if let Some(t1) = t1 {
                    for (rr, off) in TOWER_BRIDGES {
                        if r.next_bool() {
                            let t2 = push(c, add(&t1, off, "bridge_end", rot.add(rr), true));
                            self.rec(Gen::Bridge, counter + 1, &t2, None, c, r);
                        }
                    }
                    push(c, add(&t, (-1, 4, -1), "tower_top", rot, true));
                } else {
                    if counter != 7 {
                        return self.rec(Gen::Fat, counter + 1, &t, None, c, r);
                    }
                    push(c, add(&t, (-1, 4, -1), "tower_top", rot, true));
                }
                true
            }
            Gen::Bridge => {
                let i = r.next_int_n(4) + 1;
                let mut t = add(p, (0, 0, -4), "bridge_piece", rot, true);
                t.ty = -1;
                c.push(t.clone());
                let mut j = 0;
                for _ in 0..i {
                    if r.next_bool() {
                        t = push(c, add(&t, (0, j, -4), "bridge_piece", rot, true));
                        j = 0;
                    } else {
                        if r.next_bool() {
                            t = push(c, add(&t, (0, j, -4), "bridge_steep_stairs", rot, true));
                        } else {
                            t = push(c, add(&t, (0, j, -8), "bridge_gentle_stairs", rot, true));
                        }
                        j = 4;
                    }
                }
                if !self.ship && r.next_int_n(10 - counter) == 0 {
                    let ox = -8 + r.next_int_n(8);
                    let oz = -70 + r.next_int_n(10);
                    push(c, add(&t, (ox, j, oz), "ship", rot, true));
                    self.ship = true;
                } else if !self.rec(Gen::House, counter + 1, &t, Some((-3, j + 1, -11)), c, r) {
                    return false;
                }
                let mut e = add(&t, (4, j, 0), "bridge_end", rot.add(Rot::Cw180), true);
                e.ty = -1;
                c.push(e);
                true
            }
            Gen::Fat => {
                let mut t = push(c, add(p, (-3, 4, -3), "fat_tower_base", rot, true));
                t = push(c, add(&t, (0, 4, 0), "fat_tower_middle", rot, true));
                let mut i = 0;
                while i < 2 && r.next_int_n(3) != 0 {
                    t = push(c, add(&t, (0, 8, 0), "fat_tower_middle", rot, true));
                    for (rr, off) in FAT_BRIDGES {
                        if r.next_bool() {
                            let t1 = push(c, add(&t, off, "bridge_end", rot.add(rr), true));
                            self.rec(Gen::Bridge, counter + 1, &t1, None, c, r);
                        }
                    }
                    i += 1;
                }
                push(c, add(&t, (-2, 8, -2), "fat_tower_top", rot, true));
                true
            }
        }
    }
}

/// bbi.a(bcg, et, atm, List, Random) startHouseTower
pub fn start_house_tower(pos: (i32, i32, i32), rot: Rot, list: &mut Vec<TPiece>, r: &mut R) {
    let mut b = Builder { ship: false };
    let mut t = push(list, piece("base_floor", pos, rot, true));
    t = push(list, add(&t, (-1, 0, -1), "second_floor", rot, false));
    t = push(list, add(&t, (-1, 4, -1), "third_floor", rot, false));
    t = push(list, add(&t, (-1, 8, -1), "third_roof", rot, true));
    b.rec(Gen::Tower, 1, &t, None, list, r);
}

/// bbh 의 회전 Random((int)(x + z·10387313)) 다음 nextInt(4)
fn city_rot(cx: i32, cz: i32) -> Rot {
    Rot::random(&mut R::new(cx.wrapping_add(cz.wrapping_mul(10387313)) as i64))
}

/// bbh.b(int,int,azf) getYPosForStructure — `ground(x, z)` = 그 청크 지형(setBlocksInChunk)에서 그 칸 가장 높은 비지 않은 y
pub fn height_for(cx: i32, cz: i32, ground: &dyn Fn(i32, i32) -> i32) -> i32 {
    let rot = city_rot(cx, cz);
    let (mut i, mut j) = (5, 5);
    match rot {
        Rot::Cw90 => i = -5,
        Rot::Cw180 => {
            i = -5;
            j = -5;
        }
        Rot::Ccw90 => j = -5,
        Rot::None => {}
    }
    let a = ground(7, 7);
    let b = ground(7, 7 + j);
    let c = ground(7 + i, 7);
    let d = ground(7 + i, 7 + j);
    a.min(b).min(c.min(d))
}

/// bbh.a(int,int) 의 격자 부분: 이 청크가 그 20 칸 격자의 시작 후보인가 (섬·높이 검사 앞)
pub fn grid_pick(seed: i64, cx: i32, cz: i32) -> bool {
    let (mut x, mut z) = (cx, cz);
    if x < 0 {
        x -= 19;
    }
    if z < 0 {
        z -= 19;
    }
    let (mut k, mut l) = (x / 20, z / 20);
    // amu.a(x, z, 소금) setRandomSeed
    let mut r = R::new((k as i64).wrapping_mul(341873128712).wrapping_add((l as i64).wrapping_mul(132897987541)).wrapping_add(seed).wrapping_add(10387313));
    k *= 20;
    l *= 20;
    k += (r.next_int_n(9) + r.next_int_n(9)) / 2;
    l += (r.next_int_n(9) + r.next_int_n(9)) / 2;
    cx == k && cz == l
}

impl EndCities {
    /// bbu.a(amu,int,int,int,int,ayw) recursiveGenerate (any.a 가 둘레 ±8 청크마다 rand 를 맞춰 부름).
    /// `can` = bbh.a canSpawn 의 섬·높이 부분 (격자는 여기서), `height` = 그 청크 지형 높이
    pub fn recursive(&mut self, r: &mut R, seed: i64, cx: i32, cz: i32, island: &mut dyn FnMut(i32, i32) -> Option<i32>) {
        let key = chunk_key(cx, cz);
        if self.starts.contains(key) {
            return;
        }
        r.next_int();
        if !grid_pick(seed, cx, cz) {
            return;
        }
        // isIslandChunk && 높이 ≥ 60
        let Some(h) = island(cx, cz) else { return };
        if h < 60 {
            return;
        }
        // bbh.a.a Start: Random(x + z·10387313) 회전 다시, 높이 다시 (같은 값)
        let rot = city_rot(cx, cz);
        let mut city = City { cx, cz, pieces: Vec::new(), bb: BB::empty(), valid: false };
        if templates_present() {
            start_house_tower((cx * 16 + 8, h, cz * 16 + 8), rot, &mut city.pieces, r);
            for p in &city.pieces {
                city.bb.expand(&p.bb);
            }
            city.valid = true;
        }
        self.starts.insert(key, city);
    }

    /// bbu.a(amu, Random, amn) generateStructure — 장식 상자 (cx<<4)+8 ~ +15 와 겹치는 시작점의 조각 (rand = azf.h)
    pub fn populate<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, cx: i32, cz: i32, out: &mut Vec<EntSpawn>) -> bool {
        let box_ = super::chunk_box(cx, cz);
        let mut any = false;
        for i in self.starts.order() {
            let s = self.starts.get_mut_at(i);
            if !s.valid || !s.bb.intersects_xz(box_.x0, box_.z0, box_.x1, box_.z1) {
                continue;
            }
            for p in s.pieces.iter_mut() {
                if p.bb.intersects(&box_) {
                    p.generate(w, r, &box_, &mut |pc, name, pos, w, r, sbb| data_marker(pc, name, pos, w, r, sbb, out));
                }
            }
            any = true;
        }
        any
    }

    /// bbu.b(et)/c(et) — 지어진 도시 조각 상자 안인가 (/locate 바깥 용도·발전과제 location)
    pub fn inside(&self, x: i32, y: i32, z: i32) -> bool {
        (0..self.starts.len()).any(|i| {
            let s = self.starts.get_at(i);
            s.valid && s.bb.contains(x, y, z) && s.pieces.iter().any(|p| p.bb.contains(x, y, z))
        })
    }
}

/// bbi.a.a(String, et, amu, Random, bbg) handleDataMarker
fn data_marker<W: WorldAccess>(pc: &TPiece, name: &str, pos: (i32, i32, i32), w: &mut W, r: &mut R, sbb: &BB, out: &mut Vec<EntSpawn>) {
    if name.starts_with("Chest") {
        let p = (pos.0, pos.1 - 1, pos.2);
        if sbb.contains(p.0, p.1, p.2) && w.get_block(p.0, p.1, p.2) >> 4 == 54 {
            // avl.a(nf, long) setLootTable(chests/end_city_treasure, nextLong)
            w.set_tile(p.0, p.1, p.2, loot_chest(p, "minecraft:chests/end_city_treasure", r.next_long()));
        }
    } else if name.starts_with("Sentry") {
        // adi EntityShulker: 자리 +0.5, setAttachmentPos(pos)
        let nbt = Nbt::Compound(vec![("APX".into(), Nbt::Int(pos.0)), ("APY".into(), Nbt::Int(pos.1)), ("APZ".into(), Nbt::Int(pos.2))]);
        out.push(EntSpawn { id: "minecraft:shulker".into(), x: pos.0 as f64 + 0.5, y: pos.1 as f64 + 0.5, z: pos.2 as f64 + 0.5, yaw: 0.0, pitch: 0.0, nbt });
    } else if name.starts_with("Elytra") {
        // acb EntityItemFrame(amu, et, e.a(SOUTH)) + 겉날개
        let f = pc.place.rot.facing(Facing::South);
        out.push(item_frame(pos, f, "minecraft:elytra"));
    }
}

/// 아이템 액자 (TileX/Y/Z·Facing 가로 색인·Item)
pub fn item_frame(pos: (i32, i32, i32), f: Facing, item: &str) -> EntSpawn {
    let it = Nbt::Compound(vec![("id".into(), Nbt::Str(item.into())), ("Count".into(), Nbt::Byte(1)), ("Damage".into(), Nbt::Short(0))]);
    let nbt = Nbt::Compound(vec![
        ("TileX".into(), Nbt::Int(pos.0)),
        ("TileY".into(), Nbt::Int(pos.1)),
        ("TileZ".into(), Nbt::Int(pos.2)),
        ("Facing".into(), Nbt::Byte(f.horizontal_index() as i8)),
        ("Item".into(), it),
    ]);
    EntSpawn { id: "minecraft:item_frame".into(), x: pos.0 as f64 + 0.5, y: pos.1 as f64 + 0.5, z: pos.2 as f64 + 0.5, yaw: f.horizontal_index() as f32 * 90.0, pitch: 0.0, nbt }
}

/// 노획표 상자 타일 (avl.a(nf,long): LootTable·LootTableSeed — 내용은 열 때 굴린다)
pub fn loot_chest(p: (i32, i32, i32), table: &str, seed: i64) -> super::Tile {
    super::Tile::Nbt(Nbt::Compound(vec![
        ("id".into(), Nbt::Str("minecraft:chest".into())),
        ("x".into(), Nbt::Int(p.0)),
        ("y".into(), Nbt::Int(p.1)),
        ("z".into(), Nbt::Int(p.2)),
        ("Items".into(), Nbt::List(10, vec![])),
        ("LootTable".into(), Nbt::Str(table.into())),
        ("LootTableSeed".into(), Nbt::Long(seed)),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fastmap_order_like_fastutil() {
        // 넣은 키들이 표 칸 높은 순으로 (키 0 은 맨 앞)
        let mut m = FastMap::default();
        for (i, k) in [5i64, 0, 77, 1 << 32, -3].iter().enumerate() {
            m.insert(*k, i);
        }
        let o = m.order();
        assert_eq!(*m.get_at(o[0]), 1);
        assert_eq!(o.len(), 5);
        let slot = |k: i64| (mix(k) as i32 as usize) & 2047;
        let rest: Vec<usize> = o[1..].iter().map(|&i| slot(m.entries[i].0)).collect();
        assert!(rest.windows(2).all(|w| w[0] >= w[1]));
    }

    #[test]
    fn grid_matches_formula() {
        // 격자 칸마다 정확히 한 청크
        let seed = 12345;
        let n = (0..20).flat_map(|x| (0..20).map(move |z| (x, z))).filter(|&(x, z)| grid_pick(seed, x, z)).count();
        assert_eq!(n, 1);
        let n = (-20..0).flat_map(|x| (-20..0).map(move |z| (x, z))).filter(|&(x, z)| grid_pick(seed, x, z)).count();
        assert_eq!(n, 1);
    }
}
