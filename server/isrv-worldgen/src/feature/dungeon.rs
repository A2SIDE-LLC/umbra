//! 던전 (api) + 상자 전리품 (ob/oa/ack/zi). 상자 내용물·몹 생성기 몹은 WorldAccess::set_tile 로 내보낸다.

use super::*;

/// 상자 전리품 표 (api.c) — (아이템, 데미지, 최소, 최대, 무게, 한 칸 최대). 뒤에 마법 부여 책 (zi.b → 무게 1, 1..1) 이 붙는다
const LOOT: [(&str, i16, i32, i32, i32, i32); 15] = [
    ("minecraft:saddle", 0, 1, 1, 10, 1),
    ("minecraft:iron_ingot", 0, 1, 4, 10, 64),
    ("minecraft:bread", 0, 1, 1, 10, 64),
    ("minecraft:wheat", 0, 1, 4, 10, 64),
    ("minecraft:gunpowder", 0, 1, 4, 10, 64),
    ("minecraft:string", 0, 1, 4, 10, 64),
    ("minecraft:bucket", 0, 1, 1, 10, 16),
    ("minecraft:golden_apple", 0, 1, 1, 1, 64),
    ("minecraft:redstone", 0, 1, 4, 10, 64),
    ("minecraft:record_13", 0, 1, 1, 4, 1),
    ("minecraft:record_cat", 0, 1, 1, 4, 1),
    ("minecraft:name_tag", 0, 1, 1, 10, 64),
    ("minecraft:golden_horse_armor", 0, 1, 1, 2, 1),
    ("minecraft:iron_horse_armor", 0, 1, 1, 5, 1),
    ("minecraft:diamond_horse_armor", 0, 1, 1, 1, 1),
];

/// 마법 (aci) — id, 무게, 최대 레벨, 최소/최대 enchantability 식, 종류(호환 판정)
#[derive(Clone, Copy)]
struct Ench {
    id: i32,
    weight: i32,
    max: i32,
    kind: u8,
}

const ENCH: [Ench; 25] = [
    Ench { id: 0, weight: 10, max: 4, kind: 1 },
    Ench { id: 1, weight: 5, max: 4, kind: 1 },
    Ench { id: 2, weight: 5, max: 4, kind: 1 },
    Ench { id: 3, weight: 2, max: 4, kind: 1 },
    Ench { id: 4, weight: 5, max: 4, kind: 1 },
    Ench { id: 5, weight: 2, max: 3, kind: 0 },
    Ench { id: 6, weight: 2, max: 1, kind: 0 },
    Ench { id: 7, weight: 1, max: 3, kind: 0 },
    Ench { id: 8, weight: 2, max: 3, kind: 0 },
    Ench { id: 16, weight: 10, max: 5, kind: 2 },
    Ench { id: 17, weight: 5, max: 5, kind: 2 },
    Ench { id: 18, weight: 5, max: 5, kind: 2 },
    Ench { id: 19, weight: 5, max: 2, kind: 0 },
    Ench { id: 20, weight: 2, max: 2, kind: 0 },
    Ench { id: 21, weight: 2, max: 3, kind: 3 },
    Ench { id: 32, weight: 10, max: 5, kind: 0 },
    Ench { id: 33, weight: 1, max: 1, kind: 4 },
    Ench { id: 34, weight: 5, max: 3, kind: 0 },
    Ench { id: 35, weight: 2, max: 3, kind: 3 },
    Ench { id: 48, weight: 10, max: 5, kind: 0 },
    Ench { id: 49, weight: 2, max: 2, kind: 0 },
    Ench { id: 50, weight: 2, max: 1, kind: 0 },
    Ench { id: 51, weight: 1, max: 1, kind: 0 },
    Ench { id: 61, weight: 2, max: 3, kind: 3 },
    Ench { id: 62, weight: 2, max: 3, kind: 0 },
];

fn min_ench(id: i32, l: i32) -> i32 {
    match id {
        0 => 1 + (l - 1) * 11,
        1 => 10 + (l - 1) * 8,
        2 => 5 + (l - 1) * 6,
        3 => 5 + (l - 1) * 8,
        4 => 3 + (l - 1) * 6,
        5 => 10 * l,
        6 => 1,
        7 => 10 + 20 * (l - 1),
        8 => 10 * l,
        16 => 1 + (l - 1) * 11,
        17 | 18 => 5 + (l - 1) * 8,
        19 => 5 + 20 * (l - 1),
        20 => 10 + 20 * (l - 1),
        21 | 35 | 61 | 62 => 15 + (l - 1) * 9,
        32 => 1 + 10 * (l - 1),
        33 => 15,
        34 => 5 + (l - 1) * 8,
        48 => 1 + (l - 1) * 10,
        49 => 12 + (l - 1) * 20,
        50 | 51 => 20,
        _ => 1 + l * 10,
    }
}

fn max_ench(id: i32, l: i32) -> i32 {
    let base = 1 + l * 10; // aci.a 기본
    match id {
        0 | 16 | 17 | 18 => min_ench(id, l) + 20,
        1 | 3 => min_ench(id, l) + 12,
        2 => min_ench(id, l) + 10,
        4 => min_ench(id, l) + 15,
        5 => min_ench(id, l) + 30,
        6 => min_ench(id, l) + 40,
        8 => min_ench(id, l) + 15,
        48 => min_ench(id, l) + 15,
        49 => min_ench(id, l) + 25,
        50 | 51 => 50,
        7 | 19 | 20 | 21 | 32 | 33 | 34 | 35 | 61 | 62 => base + 50,
        _ => base + 5,
    }
}

/// a.canApplyTogether(b)
fn compatible(a: &Ench, b: &Ench) -> bool {
    match a.kind {
        1 if b.kind == 1 => a.id != b.id && (a.id == 2 || b.id == 2),
        2 => b.kind != 2,
        3 => a.id != b.id && b.id != 33,
        4 => a.id != b.id && b.id != 35,
        _ => a.id != b.id,
    }
}

/// HashMap<Integer,…> 반복 순서 (용량 = 크기에 따른 2의 거듭제곱, 같은 칸은 넣은 순)
fn hash_order(entries: &mut Vec<(Ench, i32)>, cap: i32) {
    entries.sort_by_key(|(e, _)| (e.id & (cap - 1), e.id));
}

fn weighted(r: &mut R, entries: &[(Ench, i32)]) -> usize {
    let total: i32 = entries.iter().map(|(e, _)| e.weight).sum();
    let mut n = r.next_int_n(total);
    for (i, (e, _)) in entries.iter().enumerate() {
        n -= e.weight;
        if n < 0 {
            return i;
        }
    }
    entries.len() - 1
}

/// EnchantmentHelper.addRandomEnchantment(rand, book, 30) — rand 소비 + 고른 마법 (id, 레벨) — ItemEnchantedBook.addEnchantment 순서 (StoredEnchantments)
pub(crate) fn enchant_book_stored(r: &mut R) -> Vec<(i16, i16)> {
    // 책 enchantability 1 → 1/2 = 0
    let e = 0;
    let lv = 1 + r.next_int_n((e >> 1) + 1) + r.next_int_n((e >> 1) + 1);
    let k = lv + 30;
    let f = (r.next_float() + r.next_float() - 1.0) * 0.15;
    let mut level = (k as f32 * (1.0 + f) + 0.5) as i32;
    if level < 1 {
        level = 1;
    }
    let mut map: Vec<(Ench, i32)> = Vec::new();
    for en in ENCH.iter() {
        for l in 1..=en.max {
            if level >= min_ench(en.id, l) && level <= max_ench(en.id, l) {
                if let Some(x) = map.iter_mut().find(|(m, _)| m.id == en.id) {
                    x.1 = l;
                } else {
                    map.push((*en, l));
                }
            }
        }
    }
    if map.is_empty() {
        return Vec::new();
    }
    let n = map.len() as i32;
    let cap = if n <= 12 { 16 } else if n <= 24 { 32 } else { 64 };
    hash_order(&mut map, cap);
    let first = weighted(r, &map);
    let mut chosen = vec![map[first]];
    let mut l = level;
    while r.next_int_n(50) <= l {
        map.retain(|(c, _)| chosen.iter().all(|(ch, _)| compatible(ch, c)));
        if !map.is_empty() {
            let i = weighted(r, &map);
            chosen.push(map[i]);
        }
        l >>= 1;
    }
    chosen.iter().map(|(e, l)| (e.id as i16, *l as i16)).collect()
}

/// ob.a generateChestContents(rand, LOOT + 책, 상자, 8) → 타일 NBT
fn chest_loot<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) {
    use crate::structure::{enchanted_book, fill_loot, loot_list, Tile};
    let mut list = loot_list(&LOOT);
    list.push(enchanted_book(r));
    let items = fill_loot(r, &list, 27, 8);
    w.set_tile(x, y, z, Tile::Chest(items));
}

/// BlockChest.correctFacing → meta (2 북 3 남 4 서 5 동)
/// afs.c onBlockAdded — 자신과 옆(북·동·남·서) 상자에 checkForSurroundingChests(afs.e)
pub(crate) fn chest_added<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) {
    chest_surround(w, x, y, z);
    for &(dx, dz) in &HORIZ {
        if bid(w, x + dx, y, z + dz) == CHEST {
            chest_surround(w, x + dx, y, z + dz);
        }
    }
}

/// afs.e — 겹상자 방향 맞추기 (N2 S3 W4 E5)
fn chest_surround<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) {
    let full = |s: u16| is_full_block(s);
    let is = |s: u16| id_of(s) == CHEST;
    let s = w.get_block(x, y, z);
    let mut f = meta_of(s);
    let (n, so, we, ea) = (w.get_block(x, y, z - 1), w.get_block(x, y, z + 1), w.get_block(x - 1, y, z), w.get_block(x + 1, y, z));
    if !is(n) && !is(so) {
        let (nf, sf) = (full(n), full(so));
        if is(we) || is(ea) {
            let ox = if is(we) { x - 1 } else { x + 1 };
            let (a, b) = (w.get_block(ox, y, z - 1), w.get_block(ox, y, z + 1));
            f = 3;
            let other = if is(we) { meta_of(we) } else { meta_of(ea) };
            if other == 2 {
                f = 2;
            }
            if (nf || full(a)) && !sf && !full(b) {
                f = 3;
            }
            if (sf || full(b)) && !nf && !full(a) {
                f = 2;
            }
        }
    } else {
        let oz = if is(n) { z - 1 } else { z + 1 };
        let (a, b) = (w.get_block(x - 1, y, oz), w.get_block(x + 1, y, oz));
        f = 5;
        let other = if is(n) { meta_of(n) } else { meta_of(so) };
        if other == 4 {
            f = 4;
        }
        if (full(we) || full(a)) && !full(ea) && !full(b) {
            f = 5;
        }
        if (full(ea) || full(b)) && !full(we) && !full(a) {
            f = 4;
        }
    }
    w.set_block(x, y, z, st(CHEST, f));
}

pub(crate) fn chest_meta<W: WorldAccess>(w: &mut W, x: i32, y: i32, z: i32) -> u16 {
    // 정품 cq 인덱스: N2 S3 W4 E5
    const IDX: [u16; 4] = [2, 5, 3, 4]; // HORIZ 순서 N,E,S,W
    const OPP: [usize; 4] = [2, 3, 0, 1];
    let mut solid: Option<usize> = None;
    let mut many = false;
    for (i, &(dx, dz)) in HORIZ.iter().enumerate() {
        let s = w.get_block(x + dx, y, z + dz);
        if id_of(s) == CHEST {
            return 2;
        }
        if is_full_block(s) {
            if solid.is_some() {
                many = true;
                break;
            }
            solid = Some(i);
        }
    }
    if let (Some(i), false) = (solid, many) {
        return IDX[OPP[i]];
    }
    // 기본 북쪽에서 시작해 막혀 있으면 돌린다
    let full = |w: &mut W, d: usize| {
        let (dx, dz) = HORIZ[d];
        is_full_block(w.get_block(x + dx, y, z + dz))
    };
    let mut d = 0usize; // N
    if full(w, d) {
        d = OPP[d];
    }
    if full(w, d) {
        d = (d + 1) % 4; // rotateY (시계)
    }
    if full(w, d) {
        d = OPP[d];
    }
    IDX[d]
}

/// WorldGenDungeons (api)
pub fn dungeon<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, y: i32, z: i32) -> bool {
    let xr = r.next_int_n(2) + 2;
    let (x0, x1) = (-xr - 1, xr + 1);
    let zr = r.next_int_n(2) + 2;
    let (z0, z1) = (-zr - 1, zr + 1);
    let mut holes = 0;
    for dx in x0..=x1 {
        for dy in -1..=4 {
            for dz in z0..=z1 {
                let solid = mat(w, x + dx, y + dy, z + dz).is_solid();
                if dy == -1 && !solid {
                    return false;
                }
                if dy == 4 && !solid {
                    return false;
                }
                if (dx == x0 || dx == x1 || dz == z0 || dz == z1) && dy == 0 && is_air(w, x + dx, y + dy, z + dz) && is_air(w, x + dx, y + dy + 1, z + dz) {
                    holes += 1;
                }
            }
        }
    }
    if !(1..=5).contains(&holes) {
        return false;
    }
    for dx in x0..=x1 {
        for dy in (-1..=3).rev() {
            for dz in z0..=z1 {
                let (px, py, pz) = (x + dx, y + dy, z + dz);
                if dx != x0 && dy != -1 && dz != z0 && dx != x1 && dy != 4 && dz != z1 {
                    if bid(w, px, py, pz) != CHEST {
                        w.set_block(px, py, pz, AIR);
                    }
                } else if py >= 0 && !mat(w, px, py - 1, pz).is_solid() {
                    w.set_block(px, py, pz, AIR);
                } else if mat(w, px, py, pz).is_solid() && bid(w, px, py, pz) != CHEST {
                    if dy == -1 && r.next_int_n(4) != 0 {
                        w.set_block(px, py, pz, st(MOSSY_COBBLESTONE, 0));
                    } else {
                        w.set_block(px, py, pz, st(COBBLESTONE, 0));
                    }
                }
            }
        }
    }
    for _ in 0..2 {
        for _ in 0..3 {
            let cx = x + r.next_int_n(xr * 2 + 1) - xr;
            let cy = y;
            let cz = z + r.next_int_n(zr * 2 + 1) - zr;
            if is_air(w, cx, cy, cz) {
                let n = HORIZ.iter().filter(|&&(dx, dz)| mat(w, cx + dx, cy, cz + dz).is_solid()).count();
                if n == 1 {
                    let m = chest_meta(w, cx, cy, cz);
                    w.set_block(cx, cy, cz, st(CHEST, m));
                    chest_added(w, cx, cy, cz);
                    chest_loot(w, r, cx, cy, cz);
                    break;
                }
            }
        }
    }
    w.set_block(x, y, z, st(MOB_SPAWNER, 0));
    // api.a(Random) pickMobSpawner
    let mob = ["Skeleton", "Zombie", "Zombie", "Spider"][r.next_int_n(4) as usize];
    w.set_tile(x, y, z, crate::structure::Tile::Spawner(mob));
    true
}
