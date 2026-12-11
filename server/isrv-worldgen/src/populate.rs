//! ChunkProviderGenerate.populate (aoa.a(amv,int,int)) + BiomeDecorator (aeb) + 바이옴별 decorate.

use crate::biome::{self, AemMode, Biome, Deco, Kind};
use crate::blocks::*;
use crate::feature::tree::{self, Tree};
use crate::feature::*;
use crate::overworld::Overworld;
use crate::rand::JavaRandom;
use crate::settings::{Ore, Settings};
use crate::WorldAccess;
use std::collections::HashMap;

/// 정품에서 바이옴 객체·장식기 인스턴스에 남는 상태 (생성 순서에 따라 달라진다)
#[derive(Default, Clone)]
pub struct DecoState {
    /// 큰 참나무(aoi) heightLimit — 바이옴 객체(aem 은 원본)별
    pub big_tree: HashMap<i32, i32>,
    /// 장식기의 큰 버섯(aoz) 종류 — 처음 한 번 nextBoolean 으로 정해짐 (true=갈색)
    pub big_mushroom: HashMap<i32, bool>,
}

pub fn populate_overworld<W: WorldAccess>(o: &mut Overworld, cx: i32, cz: i32, w: &mut W, structures: Option<&crate::SharedStructures>) {
    let w = &mut crate::genworld::GenWorld::new(w);
    let seed = o.seed;
    let x = cx * 16;
    let z = cz * 16;
    let bio = biome::get_or_ocean(w.biome(x + 16, z + 16) as i32);
    let mut r = JavaRandom::new(seed);
    let a = r.next_long() / 2 * 2 + 1;
    let b = r.next_long() / 2 * 2 + 1;
    r.set_seed((cx as i64).wrapping_mul(a).wrapping_add((cz as i64).wrapping_mul(b)) ^ seed);
    let mut s = o.settings.clone();
    s.seed = seed;
    // aoa.a(amv,int,int): 폐광·마을·요새·사원·신전 generateStructure (같은 rand)
    let village = match structures {
        Some(sh) => sh.populate(w, &mut r, cx, cz),
        None => false,
    };
    if bio.id != biome::DESERT && bio.id != biome::DESERT_HILLS && s.use_water_lakes && !village && r.next_int_n(s.water_lake_chance) == 0 {
        let px = r.next_int_n(16) + 8;
        let py = r.next_int_n(256);
        let pz = r.next_int_n(16) + 8;
        lake(w, &mut r, x + px, py, z + pz, WATER);
    }
    if !village && r.next_int_n(s.lava_lake_chance / 10) == 0 && s.use_lava_lakes {
        let px = r.next_int_n(16) + 8;
        let t = r.next_int_n(248) + 8;
        let py = r.next_int_n(t);
        let pz = r.next_int_n(16) + 8;
        if py < s.sea_level || r.next_int_n(s.lava_lake_chance / 8) == 0 {
            lake(w, &mut r, x + px, py, z + pz, LAVA);
        }
    }
    if s.use_dungeons {
        for _ in 0..s.dungeon_chance {
            let px = r.next_int_n(16) + 8;
            let py = r.next_int_n(256);
            let pz = r.next_int_n(16) + 8;
            dungeon::dungeon(w, &mut r, x + px, py, z + pz);
        }
    }
    decorate(&mut o.deco, &s, w, &mut r, bio, x, z);
    // (동물 스폰 adt.a 는 rand 를 쓰지만 뒤에 rand 쓰는 단계가 없어 생략)
    for i in 0..16 {
        for j in 0..16 {
            let (px, pz) = (x + 8 + i, z + 8 + j);
            let py = precip_height(w, px, pz);
            if can_freeze(w, px, py - 1, pz) {
                w.set_block(px, py - 1, pz, st(ICE, 0));
            }
            if can_snow(w, px, py, pz) {
                w.set_block(px, py, pz, st(SNOW_LAYER, 0));
            }
        }
    }
}

fn base_of(b: &'static Biome) -> &'static Biome {
    match (b.aem, b.base) {
        (AemMode::No, _) | (_, None) => b,
        (_, Some(id)) => biome::get_or_ocean(id),
    }
}

/// ady.a(adm,Random,cj) — 바이옴 객체의 decorate
fn decorate<W: WorldAccess>(st_: &mut DecoState, s: &Settings, w: &mut W, r: &mut R, b: &'static Biome, x: i32, z: i32) {
    match b.aem {
        AemMode::BaseDecorate => decorate(st_, s, w, r, base_of(b), x, z),
        AemMode::BaseDecorator | AemMode::BirchM => {
            if let Kind::Savanna { mutated: true } = b.kind {
                decorator(st_, s, w, r, b, b.id, b.deco, x, z);
            } else {
                let base = base_of(b);
                decorator(st_, s, w, r, b, base.id, base.deco, x, z);
                // ---- fix12s-struct ---- 1.12 늪 M(134)도 aof 객체 → 화석
                if s.v112 && matches!(base.kind, Kind::Swamp) && r.next_int_n(64) == 0 {
                    crate::structure::fossil::generate(w, s.seed, x, z);
                }
            }
        }
        AemMode::No => decorate_own(st_, s, w, r, b, x, z),
    }
}

fn height_at<W: WorldAccess>(w: &mut W, x: i32, z: i32) -> i32 {
    w.height(x, z)
}

fn decorate_own<W: WorldAccess>(st_: &mut DecoState, s: &Settings, w: &mut W, r: &mut R, b: &'static Biome, x: i32, z: i32) {
    let mut d = b.deco;
    match b.kind {
        Kind::Hills { .. } => {
            decorator(st_, s, w, r, b, b.id, d, x, z);
            let n = 3 + r.next_int_n(6);
            for _ in 0..n {
                let px = r.next_int_n(16);
                let py = r.next_int_n(28) + 4;
                let pz = r.next_int_n(16);
                if bid(w, x + px, py, z + pz) == STONE {
                    w.set_block(x + px, py, z + pz, st(EMERALD_ORE, 0));
                }
            }
            for _ in 0..7 {
                let px = r.next_int_n(16);
                let py = r.next_int_n(64);
                let pz = r.next_int_n(16);
                if s.legacy17 {
                    // 1.7.10 aid.aC = ase(ajn.aU, 8)
                    minable17(w, r, x + px, py, z + pz, st(MONSTER_EGG, 0), 8, STONE);
                } else {
                    minable(w, r, x + px, py, z + pz, st(MONSTER_EGG, 0), 9, STONE);
                }
            }
        }
        Kind::Desert => {
            decorator(st_, s, w, r, b, b.id, d, x, z);
            if r.next_int_n(1000) == 0 {
                let px = r.next_int_n(16) + 8;
                let pz = r.next_int_n(16) + 8;
                let py = height_at(w, x + px, z + pz) + 1;
                desert_well(w, x + px, py, z + pz);
            }
            // ---- fix12s-struct ---- 1.12 ano.a: nextInt(64) == 0 → azw 화석
            if s.v112 && r.next_int_n(64) == 0 {
                crate::structure::fossil::generate(w, s.seed, x, z);
            }
        }
        Kind::Forest { ty } => {
            if ty == 3 {
                for i in 0..4 {
                    for j in 0..4 {
                        let px = i * 4 + 1 + 8 + r.next_int_n(3);
                        let pz = j * 4 + 1 + 8 + r.next_int_n(3);
                        let py = height_at(w, x + px, z + pz);
                        if r.next_int_n(20) == 0 {
                            let brown = r.next_bool();
                            big_mushroom(w, r, x + px, py, z + pz, brown);
                        } else {
                            let t = pick_tree(b, r);
                            let mut bh = *st_.big_tree.get(&b.id).unwrap_or(&0);
                            if tree::generate(t, w, r, x + px, py, z + pz, &mut bh) {
                                tree::post(t, w, r, x + px, py, z + pz);
                            }
                            if t == Tree::BigOak {
                                st_.big_tree.insert(b.id, bh);
                            }
                        }
                    }
                }
            }
            let mut n = r.next_int_n(5) - 3;
            if ty == 1 {
                n += 2;
            }
            for _ in 0..n {
                let ty2 = match r.next_int_n(3) {
                    0 => 1,
                    1 => 4,
                    _ => 5,
                };
                for _ in 0..5 {
                    let px = r.next_int_n(16) + 8;
                    let pz = r.next_int_n(16) + 8;
                    let h = height_at(w, x + px, z + pz) + 32;
                    let py = r.next_int_n(h);
                    if double_plant(w, r, x + px, py, z + pz, ty2) {
                        break;
                    }
                }
            }
            decorator(st_, s, w, r, b, b.id, d, x, z);
        }
        Kind::Plains { sunflower } => {
            let v = biome::grass_noise().value((x + 8) as f64 / 200.0, (z + 8) as f64 / 200.0);
            if v < -0.8 {
                d.flowers = 15;
                d.grass = 5;
            } else {
                d.flowers = 4;
                d.grass = 10;
                for _ in 0..7 {
                    let px = r.next_int_n(16) + 8;
                    let pz = r.next_int_n(16) + 8;
                    let h = height_at(w, x + px, z + pz) + 32;
                    let py = r.next_int_n(h);
                    double_plant(w, r, x + px, py, z + pz, 2);
                }
            }
            if sunflower {
                for _ in 0..10 {
                    let px = r.next_int_n(16) + 8;
                    let pz = r.next_int_n(16) + 8;
                    let h = height_at(w, x + px, z + pz) + 32;
                    let py = r.next_int_n(h);
                    double_plant(w, r, x + px, py, z + pz, 0);
                }
            }
            decorator(st_, s, w, r, b, b.id, d, x, z);
        }
        Kind::Savanna { mutated: false } => {
            for _ in 0..7 {
                let px = r.next_int_n(16) + 8;
                let pz = r.next_int_n(16) + 8;
                let h = height_at(w, x + px, z + pz) + 32;
                let py = r.next_int_n(h);
                double_plant(w, r, x + px, py, z + pz, 2);
            }
            decorator(st_, s, w, r, b, b.id, d, x, z);
        }
        Kind::Taiga { ty } => {
            if ty == 1 || ty == 2 {
                let n = r.next_int_n(3);
                for _ in 0..n {
                    let px = r.next_int_n(16) + 8;
                    let pz = r.next_int_n(16) + 8;
                    let py = height_at(w, x + px, z + pz);
                    block_blob(w, r, x + px, py, z + pz, MOSSY_COBBLESTONE, 0);
                }
            }
            for _ in 0..7 {
                let px = r.next_int_n(16) + 8;
                let pz = r.next_int_n(16) + 8;
                let h = height_at(w, x + px, z + pz) + 32;
                let py = r.next_int_n(h);
                double_plant(w, r, x + px, py, z + pz, 3);
            }
            decorator(st_, s, w, r, b, b.id, d, x, z);
        }
        Kind::Snow { spikes } => {
            if spikes {
                for _ in 0..3 {
                    let px = r.next_int_n(16) + 8;
                    let pz = r.next_int_n(16) + 8;
                    let py = height_at(w, x + px, z + pz);
                    ice_spike(w, r, x + px, py, z + pz);
                }
                for _ in 0..2 {
                    let px = r.next_int_n(16) + 8;
                    let pz = r.next_int_n(16) + 8;
                    let py = height_at(w, x + px, z + pz);
                    ice_path(w, r, x + px, py, z + pz, 4);
                }
            }
            decorator(st_, s, w, r, b, b.id, d, x, z);
        }
        Kind::Jungle { .. } => {
            decorator(st_, s, w, r, b, b.id, d, x, z);
            let px = r.next_int_n(16) + 8;
            let pz = r.next_int_n(16) + 8;
            let h = height_at(w, x + px, z + pz) * 2;
            let py = r.next_int_n(h.max(1));
            melons(w, r, x + px, py, z + pz);
            for _ in 0..50 {
                let px = r.next_int_n(16) + 8;
                let pz = r.next_int_n(16) + 8;
                vines(w, r, x + px, 128, z + pz);
            }
        }
        // ---- fix12s-struct ---- 1.12 aof BiomeSwamp.a: super 다음 nextInt(64) == 0 → azw 화석
        Kind::Swamp if s.v112 => {
            decorator(st_, s, w, r, b, b.id, d, x, z);
            if r.next_int_n(64) == 0 {
                crate::structure::fossil::generate(w, s.seed, x, z);
            }
        }
        _ => decorator(st_, s, w, r, b, b.id, d, x, z),
    }
}

/// ady.a(Random) — 나무 고르기 (aem 은 원본, 자작 M 은 반반)
fn pick_tree(b: &'static Biome, r: &mut R) -> Tree {
    if b.aem == AemMode::BirchM {
        return if r.next_bool() { Tree::TallBirch } else { Tree::Birch };
    }
    let b = if b.aem != AemMode::No && !matches!(b.kind, Kind::Savanna { mutated: true }) { base_of(b) } else { b };
    let b = if let Kind::Savanna { mutated: true } = b.kind { base_of(b) } else { b };
    let default = |r: &mut R| if r.next_int_n(10) == 0 { Tree::BigOak } else { Tree::Oak };
    match b.kind {
        Kind::Hills { .. } => {
            if r.next_int_n(3) > 0 {
                Tree::Spruce
            } else {
                default(r)
            }
        }
        Kind::Forest { ty } => {
            if ty == 3 && r.next_int_n(3) > 0 {
                Tree::Roofed
            } else if ty != 2 && r.next_int_n(5) != 0 {
                Tree::Oak
            } else {
                Tree::Birch
            }
        }
        Kind::Taiga { ty } => {
            if (ty == 1 || ty == 2) && r.next_int_n(3) == 0 {
                if ty != 2 && r.next_int_n(13) != 0 { Tree::MegaPine(false) } else { Tree::MegaPine(true) }
            } else if r.next_int_n(3) == 0 {
                Tree::Pine
            } else {
                Tree::Spruce
            }
        }
        Kind::Swamp => Tree::Swamp,
        Kind::Snow { .. } => Tree::Spruce,
        Kind::Jungle { edge } => {
            if r.next_int_n(10) == 0 {
                Tree::BigOak
            } else if r.next_int_n(2) == 0 {
                Tree::Shrub
            } else if !edge && r.next_int_n(3) == 0 {
                Tree::MegaJungle
            } else {
                Tree::Jungle(4 + r.next_int_n(7))
            }
        }
        Kind::Savanna { .. } => {
            if r.next_int_n(5) > 0 {
                Tree::Acacia
            } else {
                Tree::Oak
            }
        }
        Kind::Mesa { .. } => Tree::Oak,
        _ => default(r),
    }
}

/// 큰 참나무 상태 키 (바이옴 객체: aem 은 원본)
fn tree_key(b: &'static Biome) -> i32 {
    if b.aem != AemMode::No { base_of(b).id } else { b.id }
}

/// ady.b(Random) — 풀 고르기 (aem 은 기본)
fn pick_grass(b: &'static Biome, r: &mut R) -> u16 {
    if b.aem != AemMode::No {
        return 1;
    }
    match b.kind {
        Kind::Jungle { .. } => {
            if r.next_int_n(4) == 0 { 2 } else { 1 }
        }
        Kind::Taiga { .. } => {
            if r.next_int_n(5) > 0 { 2 } else { 1 }
        }
        _ => 1,
    }
}

/// ady.a(Random,cj) — 꽃 고르기 → 블록 상태
pub fn pick_flower(b: &'static Biome, r: &mut R, x: i32, z: i32) -> u16 {
    // agw.a 순서: 0 민들레 1 양귀비 2 난초 3 파꽃 4 선애기별꽃 5 빨강 6 주황 7 하양 8 분홍 튤립 9 데이지
    let ty: u16 = if b.aem != AemMode::No {
        if r.next_int_n(3) > 0 { 0 } else { 1 }
    } else {
        match b.kind {
            Kind::Plains { .. } => {
                let v = biome::grass_noise().value(x as f64 / 200.0, z as f64 / 200.0);
                if v < -0.8 {
                    match r.next_int_n(4) {
                        0 => 6,
                        1 => 5,
                        2 => 8,
                        _ => 7,
                    }
                } else if r.next_int_n(3) > 0 {
                    match r.next_int_n(3) {
                        0 => 1,
                        1 => 4,
                        _ => 9,
                    }
                } else {
                    0
                }
            }
            Kind::Swamp => 2,
            Kind::Forest { ty: 1 } => {
                let v = crate::mathh::clamp_d((1.0 + biome::grass_noise().value(x as f64 / 48.0, z as f64 / 48.0)) / 2.0, 0.0, 0.9999);
                let t = (v * 10.0) as u16;
                if t == 2 { 1 } else { t }
            }
            _ => {
                if r.next_int_n(3) > 0 { 0 } else { 1 }
            }
        }
    };
    if ty == 0 { st(YELLOW_FLOWER, 0) } else { st(RED_FLOWER, ty - 1) }
}

fn ore1<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, z: i32, o: &Ore, state: u16, v17: bool) {
    let (mut min, mut max) = (o.min, o.max);
    if max < min {
        std::mem::swap(&mut min, &mut max);
    } else if max == min {
        if min < 255 {
            max += 1;
        } else {
            min -= 1;
        }
    }
    for _ in 0..o.count {
        let px = r.next_int_n(16);
        let py = r.next_int_n(max - min) + min;
        let pz = r.next_int_n(16);
        if v17 {
            minable17(w, r, x + px, py, z + pz, state, o.size, STONE);
        } else {
            minable(w, r, x + px, py, z + pz, state, o.size, STONE);
        }
    }
}

fn ore2<W: WorldAccess>(w: &mut W, r: &mut R, x: i32, z: i32, o: &Ore, state: u16, v17: bool) {
    // lapis: min = 중심, max = 폭
    for _ in 0..o.count {
        let px = r.next_int_n(16);
        let a = r.next_int_n(o.max);
        let c = r.next_int_n(o.max);
        let py = a + c + o.min - o.max;
        let pz = r.next_int_n(16);
        if v17 {
            minable17(w, r, x + px, py, z + pz, state, o.size, STONE);
        } else {
            minable(w, r, x + px, py, z + pz, state, o.size, STONE);
        }
    }
}

/// BiomeDecorator.genDecorations (aeb.a(ady)). `b` = 고르기에 쓰는 바이옴, `dk` = 장식기 주인 id
#[allow(clippy::too_many_arguments)]
fn decorator<W: WorldAccess>(st_: &mut DecoState, s: &Settings, w: &mut W, r: &mut R, b: &'static Biome, dk: i32, d: Deco, x: i32, z: i32) {
    // 광석
    ore1(w, r, x, z, &s.dirt, st(DIRT, 0), s.legacy17);
    ore1(w, r, x, z, &s.gravel, st(GRAVEL, 0), s.legacy17);
    ore1(w, r, x, z, &s.diorite, st(STONE, 3), s.legacy17);
    ore1(w, r, x, z, &s.granite, st(STONE, 1), s.legacy17);
    ore1(w, r, x, z, &s.andesite, st(STONE, 5), s.legacy17);
    ore1(w, r, x, z, &s.coal, st(COAL_ORE, 0), s.legacy17);
    ore1(w, r, x, z, &s.iron, st(IRON_ORE, 0), s.legacy17);
    ore1(w, r, x, z, &s.gold, st(GOLD_ORE, 0), s.legacy17);
    ore1(w, r, x, z, &s.redstone, st(REDSTONE_ORE, 0), s.legacy17);
    ore1(w, r, x, z, &s.diamond, st(DIAMOND_ORE, 0), s.legacy17);
    ore2(w, r, x, z, &s.lapis, st(LAPIS_ORE, 0), s.legacy17);

    for _ in 0..d.sand {
        let px = x + r.next_int_n(16) + 8;
        let pz = z + r.next_int_n(16) + 8;
        let py = top_solid_or_liquid(w, px, pz);
        sand_disk(w, r, px, py, pz, SAND, 7);
    }
    for _ in 0..d.clay {
        let px = x + r.next_int_n(16) + 8;
        let pz = z + r.next_int_n(16) + 8;
        let py = top_solid_or_liquid(w, px, pz);
        clay_disk(w, r, px, py, pz, 4);
    }
    for _ in 0..d.gravel {
        let px = x + r.next_int_n(16) + 8;
        let pz = z + r.next_int_n(16) + 8;
        let py = top_solid_or_liquid(w, px, pz);
        sand_disk(w, r, px, py, pz, GRAVEL, 6);
    }
    let mut n = d.trees;
    if r.next_int_n(10) == 0 {
        n += 1;
    }
    let key = tree_key(b);
    for _ in 0..n {
        let px = x + r.next_int_n(16) + 8;
        let pz = z + r.next_int_n(16) + 8;
        let t = pick_tree(b, r);
        let py = height_at(w, px, pz);
        let mut bh = *st_.big_tree.get(&key).unwrap_or(&0);
        if tree::generate(t, w, r, px, py, pz, &mut bh) {
            tree::post(t, w, r, px, py, pz);
        }
        if t == Tree::BigOak {
            st_.big_tree.insert(key, bh);
        }
    }
    for _ in 0..d.big_mushrooms {
        let px = x + r.next_int_n(16) + 8;
        let pz = z + r.next_int_n(16) + 8;
        let py = height_at(w, px, pz);
        let brown = match st_.big_mushroom.get(&dk) {
            Some(&v) => v,
            None => {
                let v = r.next_bool();
                st_.big_mushroom.insert(dk, v);
                v
            }
        };
        big_mushroom(w, r, px, py, pz, brown);
    }
    for _ in 0..d.flowers {
        let px = x + r.next_int_n(16) + 8;
        let pz = z + r.next_int_n(16) + 8;
        let h = height_at(w, px, pz) + 32;
        if h > 0 {
            let py = r.next_int_n(h);
            let f = pick_flower(b, r, px, pz);
            flowers(w, r, px, py, pz, f);
        }
    }
    for _ in 0..d.grass {
        let px = x + r.next_int_n(16) + 8;
        let pz = z + r.next_int_n(16) + 8;
        let h = height_at(w, px, pz) * 2;
        if h > 0 {
            let py = r.next_int_n(h);
            let g = pick_grass(b, r);
            tall_grass(w, r, px, py, pz, g);
        }
    }
    for _ in 0..d.deadbush {
        let px = x + r.next_int_n(16) + 8;
        let pz = z + r.next_int_n(16) + 8;
        let h = height_at(w, px, pz) * 2;
        if h > 0 {
            let py = r.next_int_n(h);
            dead_bush(w, r, px, py, pz);
        }
    }
    for _ in 0..d.waterlily {
        let px = x + r.next_int_n(16) + 8;
        let pz = z + r.next_int_n(16) + 8;
        let h = height_at(w, px, pz) * 2;
        if h > 0 {
            let mut py = r.next_int_n(h);
            while py > 0 && is_air(w, px, py - 1, pz) {
                py -= 1;
            }
            waterlily(w, r, px, py, pz);
        }
    }
    for _ in 0..d.mushrooms {
        if r.next_int_n(4) == 0 {
            let px = x + r.next_int_n(16) + 8;
            let pz = z + r.next_int_n(16) + 8;
            let py = height_at(w, px, pz);
            mushrooms(w, r, px, py, pz, BROWN_MUSHROOM);
        }
        if r.next_int_n(8) == 0 {
            let px = x + r.next_int_n(16) + 8;
            let pz = z + r.next_int_n(16) + 8;
            let h = height_at(w, px, pz) * 2;
            if h > 0 {
                let py = r.next_int_n(h);
                mushrooms(w, r, px, py, pz, RED_MUSHROOM);
            }
        }
    }
    if r.next_int_n(4) == 0 {
        let px = x + r.next_int_n(16) + 8;
        let pz = z + r.next_int_n(16) + 8;
        let h = height_at(w, px, pz) * 2;
        if h > 0 {
            let py = r.next_int_n(h);
            mushrooms(w, r, px, py, pz, BROWN_MUSHROOM);
        }
    }
    if r.next_int_n(8) == 0 {
        let px = x + r.next_int_n(16) + 8;
        let pz = z + r.next_int_n(16) + 8;
        let h = height_at(w, px, pz) * 2;
        if h > 0 {
            let py = r.next_int_n(h);
            mushrooms(w, r, px, py, pz, RED_MUSHROOM);
        }
    }
    for _ in 0..d.reeds + 10 {
        let px = x + r.next_int_n(16) + 8;
        let pz = z + r.next_int_n(16) + 8;
        let h = height_at(w, px, pz) * 2;
        if h > 0 {
            let py = r.next_int_n(h);
            reeds(w, r, px, py, pz);
        }
    }
    if r.next_int_n(32) == 0 {
        let px = x + r.next_int_n(16) + 8;
        let pz = z + r.next_int_n(16) + 8;
        let h = height_at(w, px, pz) * 2;
        if h > 0 {
            let py = r.next_int_n(h);
            pumpkins(w, r, px, py, pz);
        }
    }
    for _ in 0..d.cactus {
        let px = x + r.next_int_n(16) + 8;
        let pz = z + r.next_int_n(16) + 8;
        let h = height_at(w, px, pz) * 2;
        if h > 0 {
            let py = r.next_int_n(h);
            cactus(w, r, px, py, pz);
        }
    }
    if d.liquids {
        for _ in 0..50 {
            // ---- 버전 사슬 ---- 1.7.10 aia.a(ahu): x, y(nextInt(nextInt(248)+8)), z 순서 / 1.8 aeb: x, z, y
            let (px, py, pz) = if s.legacy17 {
                let px = x + r.next_int_n(16) + 8;
                let t = r.next_int_n(248) + 8;
                let py = r.next_int_n(t);
                (px, py, z + r.next_int_n(16) + 8)
            } else {
                let px = x + r.next_int_n(16) + 8;
                let pz = z + r.next_int_n(16) + 8;
                let t = r.next_int_n(248) + 8;
                (px, r.next_int_n(t), pz)
            };
            liquid_spring(w, px, py, pz, FLOWING_WATER);
        }
        for _ in 0..20 {
            let (px, py, pz) = if s.legacy17 {
                let px = x + r.next_int_n(16) + 8;
                let a = r.next_int_n(240) + 8;
                let c = r.next_int_n(a) + 8;
                let py = r.next_int_n(c);
                (px, py, z + r.next_int_n(16) + 8)
            } else {
                let px = x + r.next_int_n(16) + 8;
                let pz = z + r.next_int_n(16) + 8;
                let a = r.next_int_n(240) + 8;
                let c = r.next_int_n(a) + 8;
                (px, r.next_int_n(c), pz)
            };
            liquid_spring(w, px, py, pz, FLOWING_LAVA);
        }
    }
}
