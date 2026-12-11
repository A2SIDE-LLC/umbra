//! 1.16.5 장식 — 정품 bsv Biome.generate (단계·색인 씨앗) 와 levelgen.feature 의 장식들 (cjl Feature 아래).
//! 장식 설정은 data/wg1165.json 의 features (정품 reports 덤프 그대로) 를 읽어 그 자리에서 해석한다.

use super::biomes::{self, Biome};
use super::deco::{positions, uniform, P};
use super::json::J;
use super::states::{self, c as cs, S};
use super::terrain::Hm;
use super::{Ctx, Tile, R};

/// Direction.values() 차례: DOWN UP NORTH SOUTH WEST EAST
pub const DIRS: [(i32, i32, i32); 6] = [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)];
/// Direction.Plane.HORIZONTAL 차례: NORTH EAST SOUTH WEST
pub const HORIZ: [(i32, i32, i32); 4] = [(0, 0, -1), (1, 0, 0), (0, 0, 1), (-1, 0, 0)];
pub const HNAME: [&str; 4] = ["north", "east", "south", "west"];

#[inline]
pub fn add(p: P, d: (i32, i32, i32)) -> P {
    (p.0 + d.0, p.1 + d.1, p.2 + d.2)
}
/// HORIZ 색인 → 시계 방향
pub fn cw(i: usize) -> usize {
    (i + 1) % 4
}
pub fn ccw(i: usize) -> usize {
    (i + 3) % 4
}
pub fn opp(i: usize) -> usize {
    (i + 2) % 4
}

/// 단계마다 구조물 (정품 bsv.g structuresByStep — cla 등록 차례로 단계별 묶음, 바이옴과 무관)
const STEP_KINDS: [&[&str]; 10] = [
    &[],
    &[],
    &[],
    &["minecraft:mineshaft", "minecraft:buried_treasure"],
    &[
        "minecraft:pillager_outpost",
        "minecraft:mansion",
        "minecraft:jungle_pyramid",
        "minecraft:desert_pyramid",
        "minecraft:igloo",
        "minecraft:ruined_portal",
        "minecraft:shipwreck",
        "minecraft:swamp_hut",
        "minecraft:monument",
        "minecraft:ocean_ruin",
        "minecraft:endcity",
        "minecraft:village",
        "minecraft:bastion_remnant",
    ],
    &["minecraft:stronghold"],
    &[],
    &["minecraft:fortress", "minecraft:nether_fossil"],
    &[],
    &[],
];

/// ChunkGenerator.applyBiomeDecoration + Biome.generate
pub fn decorate(c: &mut Ctx, cx: i32, cz: i32) {
    let (x0, z0) = (cx * 16, cz * 16);
    let bid = c.t.source.noise_biome((cx << 2) + 2, 2, (cz << 2) + 2);
    let b: &Biome = biomes::get(bid);
    let mut r = R::new(0);
    let seed = r.set_decoration_seed(c.seed, x0, z0);
    let all = &biomes::data().features;
    for step in 0..10 {
        let mut k = 0;
        if c.map_features {
            for kind in STEP_KINDS[step] {
                r.set_feature_seed(seed, k, step as i32);
                super::pieces::place_in_chunk(c, &mut r, kind, cx, cz);
                k += 1;
            }
        }
        if let Some(list) = b.features.get(step) {
            for &fi in list {
                r.set_feature_seed(seed, k, step as i32);
                place(c, &mut r, &all[fi], (x0, 0, z0));
                k += 1;
            }
        }
    }
}

/// 블록 하나 놓기 (Feature.setBlock / region.setBlock 의 flag 는 생성 중엔 뜻이 없다)
#[inline]
fn set(c: &mut Ctx, p: P, s: S) {
    c.set(p.0, p.1, p.2, s)
}
#[inline]
fn get(c: &Ctx, p: P) -> S {
    c.get(p.0, p.1, p.2)
}
#[inline]
fn air(c: &Ctx, p: P) -> bool {
    states::is_air(get(c, p))
}

/// cjl.a(buo) isStone
pub fn is_stone(s: S) -> bool {
    matches!(states::block_name(s), "stone" | "granite" | "diorite" | "andesite")
}
/// cjl.b(buo) isDirt
pub fn is_dirt(s: S) -> bool {
    matches!(states::block_name(s), "dirt" | "grass_block" | "podzol" | "coarse_dirt" | "mycelium")
}

/// csu RuleTest
pub fn rule(t: &J, s: S, r: &mut R) -> bool {
    match t.get("predicate_type").id() {
        "always_true" => true,
        "tag_match" => states::in_tag(s, t.get("tag").id()),
        "block_match" => states::is(s, t.get("block").s()),
        "blockstate_match" => s == states::from_json(t.get("block_state")),
        "random_block_match" => states::is(s, t.get("block").s()) && r.next_float() < t.get("probability").f() as f32,
        "random_blockstate_match" => s == states::from_json(t.get("block_state")) && r.next_float() < t.get("probability").f() as f32,
        _ => false,
    }
}

/// cnt BlockStateProvider.getState
pub fn provide(j: &J, r: &mut R, p: P) -> S {
    match j.get("type").id() {
        "simple_state_provider" => states::from_json(j.get("state")),
        // cnx — 축 무작위
        "rotated_block_provider" => {
            let a = ["x", "y", "z"][r.next_int(3) as usize];
            states::with(states::st(j.get("state").get("Name").s()), "axis", a)
        }
        // cnz + aup WeightedList (가장 작은 −r^(1/w) 이 뽑힘)
        "weighted_state_provider" => {
            let e = j.get("entries").arr();
            let mut best = 0;
            let mut bv = f64::INFINITY;
            for (i, en) in e.iter().enumerate() {
                let w = en.get("weight").i().max(1);
                let f = r.next_float();
                let v = -(f as f64).powf((1.0f32 / w as f32) as f64);
                if v < bv {
                    bv = v;
                    best = i;
                }
            }
            states::from_json(e[best].get("data"))
        }
        // cnw
        "plain_flower_provider" => {
            let v = biomes::data().info_noise.value(p.0 as f64 / 200.0, p.2 as f64 / 200.0, false);
            if v < -0.8 {
                let l = ["orange_tulip", "red_tulip", "pink_tulip", "white_tulip"];
                states::st(l[r.next_int(4) as usize])
            } else if r.next_int(3) > 0 {
                let l = ["poppy", "azure_bluet", "oxeye_daisy", "cornflower"];
                states::st(l[r.next_int(4) as usize])
            } else {
                states::st("dandelion")
            }
        }
        // cnv
        "forest_flower_provider" => {
            let l = [
                "dandelion", "poppy", "allium", "azure_bluet", "red_tulip", "orange_tulip", "white_tulip", "pink_tulip", "oxeye_daisy", "cornflower", "lily_of_the_valley",
            ];
            let v = ((1.0 + biomes::data().info_noise.value(p.0 as f64 / 48.0, p.2 as f64 / 48.0, false)) / 2.0).clamp(0.0, 0.9999);
            states::st(l[(v * l.len() as f64) as usize])
        }
        _ => 0,
    }
}

/// 상태별 canSurvive (장식이 쓰는 블록만 — 나머지는 정품 Block 기본 true)
pub fn survives(c: &Ctx, s: S, p: P) -> bool {
    let below = get(c, add(p, (0, -1, 0)));
    let bn = states::block_name(below);
    let bush = |b: &str| matches!(b, "grass_block" | "dirt" | "coarse_dirt" | "podzol" | "farmland");
    let n = states::block_name(s);
    match n {
        "dandelion" | "poppy" | "blue_orchid" | "allium" | "azure_bluet" | "red_tulip" | "orange_tulip" | "white_tulip" | "pink_tulip" | "oxeye_daisy" | "cornflower"
        | "lily_of_the_valley" | "grass" | "fern" | "sweet_berry_bush" | "oak_sapling" => bush(bn),
        // bwd 큰 풀·꽃: 아래쪽은 덤불 규칙, 위쪽은 아래가 같은 블록 아래쪽
        "tall_grass" | "large_fern" | "sunflower" | "lilac" | "rose_bush" | "peony" => {
            if states::prop(s, "half") == Some("upper") {
                states::block_of(below) == states::block_of(s) && states::prop(below, "half") == Some("lower")
            } else {
                bush(bn)
            }
        }
        // bvw
        "dead_bush" => bn == "sand" || bn == "red_sand" || bn.ends_with("terracotta") && !bn.contains("glazed") || matches!(bn, "dirt" | "coarse_dirt" | "podzol"),
        // bzk
        "crimson_roots" | "warped_roots" | "nether_sprouts" | "crimson_fungus" | "warped_fungus" => states::in_tag(below, "nylium") || bn == "soul_soil" || bush(bn) || (n.ends_with("fungus") && bn == "mycelium"),
        // byh — 생성 중 빛은 0 으로 본다 (미확인)
        "brown_mushroom" | "red_mushroom" => states::in_tag(below, "mushroom_grow_block") || states::solid_render(below),
        // cbo
        "lily_pad" => (states::fluid(below) == 1 && states::fluid_source(below) || states::mat(below) == "G") && states::fluid(get(c, p)) == 0,
        // cas
        "sugar_cane" => {
            if bn == "sugar_cane" {
                return true;
            }
            if matches!(bn, "grass_block" | "dirt" | "coarse_dirt" | "podzol" | "sand" | "red_sand") {
                let bp = add(p, (0, -1, 0));
                for d in HORIZ {
                    let q = get(c, add(bp, d));
                    if states::is_water(q) || states::is(q, "frosted_ice") {
                        return true;
                    }
                }
            }
            false
        }
        // buw
        "cactus" => {
            for d in HORIZ {
                let q = get(c, add(p, d));
                if states::mat_solid(q) || states::is_lava(q) {
                    return false;
                }
            }
            matches!(bn, "cactus" | "sand" | "red_sand") && !states::mat_liquid(get(c, add(p, (0, 1, 0))))
        }
        // bws — 아래 위면 단단 또는 둘레에 탈 것
        "fire" => states::face_sturdy_up(below) || DIRS.iter().any(|d| flammable(get(c, add(p, *d)))),
        // cac
        "soul_fire" => states::in_tag(below, "soul_fire_base_blocks"),
        // bzr · 큰 해초 아래
        "seagrass" => states::face_sturdy_up(below) && bn != "magma_block",
        "tall_seagrass" => {
            if states::prop(s, "half") == Some("upper") {
                bn == "tall_seagrass"
            } else {
                states::face_sturdy_up(below) && bn != "magma_block"
            }
        }
        // bxt/bxu 다시마 (GrowingPlant: 아래가 마그마 아님 + 같은 식물이거나 위면 단단)
        "kelp" | "kelp_plant" => bn != "magma_block" && (bn == "kelp" || bn == "kelp_plant" || states::face_sturdy_up(below)),
        // bzq
        "sea_pickle" => states::face_sturdy_up(below) || states::full_collision(below),
        // caa
        "snow" => {
            if matches!(bn, "ice" | "packed_ice" | "barrier") {
                false
            } else if matches!(bn, "honey_block" | "soul_sand") {
                true
            } else {
                states::full_collision(below) || bn == "snow" && states::prop_i(below, "layers") == 8
            }
        }
        _ => true,
    }
}

/// bws 불붙는 블록 (igniteOdds > 0 — 물 잠긴 칸 빼고). 생성기에서 쓰는 블록만 (미확인: 전체 목록)
fn flammable(s: S) -> bool {
    if states::prop(s, "waterlogged") == Some("true") {
        return false;
    }
    let n = states::block_name(s);
    n.ends_with("_planks") && !n.starts_with("crimson") && !n.starts_with("warped")
        || n.ends_with("_log") && !n.starts_with("crimson") && !n.starts_with("warped")
        || n.ends_with("_leaves")
        || n.ends_with("_wool")
        || matches!(n, "bookshelf" | "tnt" | "grass" | "fern" | "dead_bush" | "tall_grass" | "large_fern" | "vine" | "hay_block" | "coal_block" | "dried_kelp_block" | "scaffolding" | "target" | "beehive" | "bee_nest")
}

/// 바이옴 bsv.a(brz, fx, boolean) shouldFreeze (생성 중 블록 빛 0)
pub fn should_freeze(c: &mut Ctx, b: &Biome, p: P, edge: bool) -> bool {
    if b.temperature_at(p.0, p.1, p.2) >= 0.15 {
        return false;
    }
    if !(0..256).contains(&p.1) {
        return false;
    }
    let s = get(c, p);
    if !(states::is(s, "water") && states::prop_i(s, "level") == 0) {
        return false;
    }
    if !edge {
        return true;
    }
    let w = |q: P| states::is_water(get(c, q));
    !(w(add(p, (-1, 0, 0))) && w(add(p, (1, 0, 0))) && w(add(p, (0, 0, -1))) && w(add(p, (0, 0, 1))))
}
/// bsv.b(brz, fx) shouldSnow
pub fn should_snow(c: &mut Ctx, b: &Biome, p: P) -> bool {
    if b.temperature_at(p.0, p.1, p.2) >= 0.15 {
        return false;
    }
    if !(0..256).contains(&p.1) {
        return false;
    }
    air(c, p) && survives(c, cs().snow, p)
}

/// civ ConfiguredFeature.place
pub fn place(c: &mut Ctx, r: &mut R, f: &J, p: P) -> bool {
    let cf = f.get("config");
    match f.get("type").id() {
        // cjb
        "decorated" => {
            let feat = cf.get("feature");
            let mut any = false;
            positions(c, r, cf.get("decorator"), p, &mut |c, r, q| {
                if place(c, r, feat, q) {
                    any = true;
                }
            });
            any
        }
        "no_op" => false,
        // ckm
        "random_selector" => {
            for e in cf.get("features").arr() {
                if r.next_float() < e.get("chance").f() as f32 {
                    return place(c, r, e.get("feature"), p);
                }
            }
            place(c, r, cf.get("default"), p)
        }
        // cku
        "simple_random_selector" => {
            let l = cf.get("features").arr();
            let i = r.next_int(l.len() as i32) as usize;
            place(c, r, &l[i], p)
        }
        // ckk
        "random_boolean_selector" => {
            if r.next_bool() {
                place(c, r, cf.get("feature_true"), p)
            } else {
                place(c, r, cf.get("feature_false"), p)
            }
        }
        "ore" => ore(c, r, cf, p),
        "no_surface_ore" => no_surface_ore(c, r, cf, p),
        // cko
        "emerald_ore" => {
            if states::from_json(cf.get("target")) == get(c, p) {
                set(c, p, states::from_json(cf.get("state")));
            }
            true
        }
        "simple_block" => {
            let has = |k: &str, s: S| cf.get(k).arr().iter().any(|e| states::from_json(e) == s);
            if has("place_on", get(c, add(p, (0, -1, 0)))) && has("place_in", get(c, p)) && has("place_under", get(c, add(p, (0, 1, 0)))) {
                set(c, p, states::from_json(cf.get("to_place")));
                true
            } else {
                false
            }
        }
        "random_patch" => random_patch(c, r, cf, p),
        "flower" | "no_bonemeal_flower" => flower(c, r, cf, p),
        "spring_feature" => spring(c, r, cf, p),
        "lake" => lake(c, r, cf, p),
        // cjg
        "disk" => {
            if !states::is_water(get(c, p)) {
                return false;
            }
            disk(c, r, cf, p)
        }
        // cjt
        "ice_patch" => {
            let mut q = p;
            while air(c, q) && q.1 > 2 {
                q.1 -= 1;
            }
            if !states::is(get(c, q), "snow_block") {
                return false;
            }
            disk(c, r, cf, q)
        }
        "seagrass" => seagrass(c, r, cf, p),
        "kelp" => kelp(c, r, p),
        "sea_pickle" => sea_pickle(c, r, cf, p),
        "coral_tree" | "coral_mushroom" | "coral_claw" => {
            let st = states::tag_random("coral_blocks", r);
            match f.get("type").id() {
                "coral_tree" => coral_tree(c, r, p, st),
                "coral_mushroom" => coral_mushroom(c, r, p, st),
                _ => coral_claw(c, r, p, st),
            }
        }
        "iceberg" => iceberg(c, r, cf, p),
        "blue_ice" => blue_ice(c, r, p),
        "ice_spike" => ice_spike(c, r, p),
        "freeze_top_layer" => freeze(c, p),
        "monster_room" => monster_room(c, r, p),
        "desert_well" => desert_well(c, p),
        "forest_rock" => forest_rock(c, r, cf, p),
        "tree" => super::tree::place(c, r, cf, p),
        "block_pile" => block_pile(c, r, cf, p),
        t => super::tree::place_other(c, r, t, cf, p),
    }
}

/// cki OreFeature
fn ore(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let size = cf.get("size").i();
    let ang = r.next_float() * std::f32::consts::PI;
    let f7 = size as f32 / 8.0;
    let i8 = ((size as f32 / 16.0 * 2.0 + 1.0) / 2.0).ceil() as i32;
    let (px, py, pz) = (p.0 as f64, p.1, p.2 as f64);
    let s = (ang as f64).sin() * f7 as f64;
    let co = (ang as f64).cos() * f7 as f64;
    let (d9, d11, d13, d15) = (px + s, px - s, pz + co, pz - co);
    let d18 = (py + r.next_int(3) - 2) as f64;
    let d20 = (py + r.next_int(3) - 2) as f64;
    let cf7 = f7.ceil() as i32;
    let x0 = p.0 - cf7 - i8;
    let y0 = p.1 - 2 - i8;
    let z0 = p.2 - cf7 - i8;
    let w = 2 * (cf7 + i8);
    let h = 2 * (2 + i8);
    for x in x0..=x0 + w {
        for z in z0..=z0 + w {
            if y0 <= c.height(Hm::OceanFloorWg, x, z) {
                return ore_place(c, r, cf, d9, d11, d13, d15, d18, d20, x0, y0, z0, w, h);
            }
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn ore_place(c: &mut Ctx, r: &mut R, cf: &J, x1: f64, x2: f64, z1: f64, z2: f64, y1: f64, y2: f64, x0: i32, y0: i32, z0: i32, w: i32, h: i32) -> bool {
    let n = cf.get("size").i();
    let target = cf.get("target");
    let state = states::from_json(cf.get("state"));
    let mut placed = 0;
    let mut bits = vec![false; ((w + 1) * (h + 1) * (w + 1)).max(1) as usize];
    let mut v = vec![0f64; (n * 4) as usize];
    for i in 0..n as usize {
        let t = i as f32 / n as f32;
        let x = x1 + t as f64 * (x2 - x1);
        let y = y1 + t as f64 * (y2 - y1);
        let z = z1 + t as f64 * (z2 - z1);
        let q = r.next_double() * n as f64 / 16.0;
        let rad = (((crate::mathh::sin(std::f32::consts::PI * t) + 1.0) as f64) * q + 1.0) / 2.0;
        v[i * 4] = x;
        v[i * 4 + 1] = y;
        v[i * 4 + 2] = z;
        v[i * 4 + 3] = rad;
    }
    let n = n as usize;
    for a in 0..n.saturating_sub(1) {
        if v[a * 4 + 3] <= 0.0 {
            continue;
        }
        for b in a + 1..n {
            if v[b * 4 + 3] <= 0.0 {
                continue;
            }
            let dx = v[a * 4] - v[b * 4];
            let dy = v[a * 4 + 1] - v[b * 4 + 1];
            let dz = v[a * 4 + 2] - v[b * 4 + 2];
            let dr = v[a * 4 + 3] - v[b * 4 + 3];
            if dr * dr > dx * dx + dy * dy + dz * dz {
                if dr > 0.0 {
                    v[b * 4 + 3] = -1.0;
                } else {
                    v[a * 4 + 3] = -1.0;
                }
            }
        }
    }
    let fl = super::noise::floor;
    for i in 0..n {
        let rad = v[i * 4 + 3];
        if rad < 0.0 {
            continue;
        }
        let (cx, cy, cz) = (v[i * 4], v[i * 4 + 1], v[i * 4 + 2]);
        let ax = fl(cx - rad).max(x0);
        let ay = fl(cy - rad).max(y0);
        let az = fl(cz - rad).max(z0);
        let bx = fl(cx + rad).max(ax);
        let by = fl(cy + rad).max(ay);
        let bz = fl(cz + rad).max(az);
        for x in ax..=bx {
            let ex = (x as f64 + 0.5 - cx) / rad;
            if ex * ex >= 1.0 {
                continue;
            }
            for y in ay..=by {
                let ey = (y as f64 + 0.5 - cy) / rad;
                if ex * ex + ey * ey >= 1.0 {
                    continue;
                }
                for z in az..=bz {
                    let ez = (z as f64 + 0.5 - cz) / rad;
                    if ex * ex + ey * ey + ez * ez >= 1.0 {
                        continue;
                    }
                    let k = (x - x0 + (y - y0) * w + (z - z0) * w * h) as usize;
                    if k < bits.len() && !bits[k] {
                        bits[k] = true;
                        let s = c.get(x, y, z);
                        if rule(target, s, r) {
                            c.set(x, y, z, state);
                            placed += 1;
                        }
                    }
                }
            }
        }
    }
    placed > 0
}

/// ckg NoSurfaceOreFeature
fn no_surface_ore(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let n = r.next_int(cf.get("size").i() + 1);
    let target = cf.get("target");
    let state = states::from_json(cf.get("state"));
    // Math.round(float) = floor(x + 0.5)
    let off = |r: &mut R, k: i32| ((r.next_float() - r.next_float()) * k as f32 + 0.5).floor() as i32;
    for i in 0..n {
        let k = i.min(7);
        let dx = off(r, k);
        let dy = off(r, k);
        let dz = off(r, k);
        let q = (p.0 + dx, p.1 + dy, p.2 + dz);
        if rule(target, get(c, q), r) && !DIRS.iter().any(|d| air(c, add(q, *d))) {
            set(c, q, state);
        }
    }
    true
}

/// cll BlockPlacer.place
fn block_place(c: &mut Ctx, r: &mut R, bp: &J, p: P, s: S) {
    match bp.get("type").id() {
        // clo — bwd.a(level, pos, flags): 아래쪽 + 위쪽
        "double_plant_placer" => {
            set(c, p, states::with(s, "half", "lower"));
            set(c, add(p, (0, 1, 0)), states::with(s, "half", "upper"));
        }
        // cln
        "column_placer" => {
            let n0 = r.next_int(bp.get("extra_size").i() + 1) + 1;
            let n = bp.get("min_size").i() + r.next_int(n0);
            for i in 0..n {
                set(c, (p.0, p.1 + i, p.2), s);
            }
        }
        _ => set(c, p, s),
    }
}

/// ckl RandomPatchFeature
fn random_patch(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let s = provide(cf.get("state_provider"), r, p);
    let base = if cf.get("project").b() { (p.0, c.height(Hm::WorldSurfaceWg, p.0, p.2), p.2) } else { p };
    let (xs, ys, zs) = (cf.get("xspread").i(), cf.get("yspread").i(), cf.get("zspread").i());
    let white: Vec<u16> = cf.get("whitelist").arr().iter().map(|e| states::block_of(states::from_json(e))).collect();
    let black: Vec<S> = cf.get("blacklist").arr().iter().map(states::from_json).collect();
    let (can_replace, need_water) = (cf.get("can_replace").b(), cf.get("need_water").b());
    let mut n = 0;
    for _ in 0..cf.get("tries").i() {
        let dx = r.next_int(xs + 1) - r.next_int(xs + 1);
        let dy = r.next_int(ys + 1) - r.next_int(ys + 1);
        let dz = r.next_int(zs + 1) - r.next_int(zs + 1);
        let q = add(base, (dx, dy, dz));
        let below = add(q, (0, -1, 0));
        let bs = get(c, below);
        let here = get(c, q);
        let ok = (states::is_air(here) || can_replace && states::mat_replaceable(here))
            && survives(c, s, q)
            && (white.is_empty() || white.contains(&states::block_of(bs)))
            && !black.contains(&bs)
            && (!need_water || HORIZ.iter().any(|d| states::is_water(get(c, add(below, *d)))));
        if ok {
            block_place(c, r, cf.get("block_placer"), q, s);
            n += 1;
        }
    }
    n > 0
}

/// cii/cjc DefaultFlowerFeature
fn flower(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let s = provide(cf.get("state_provider"), r, p);
    let (xs, ys, zs) = (cf.get("xspread").i(), cf.get("yspread").i(), cf.get("zspread").i());
    let black: Vec<S> = cf.get("blacklist").arr().iter().map(states::from_json).collect();
    let mut n = 0;
    for _ in 0..cf.get("tries").i() {
        let dx = r.next_int(xs) - r.next_int(xs);
        let dy = r.next_int(ys) - r.next_int(ys);
        let dz = r.next_int(zs) - r.next_int(zs);
        let q = add(p, (dx, dy, dz));
        if air(c, q) && q.1 < 255 && survives(c, s, q) && !black.contains(&get(c, q)) {
            set(c, q, s);
            n += 1;
        }
    }
    n > 0
}

/// cky SpringFeature (예약 유체 틱은 서버가 청크를 받을 때 — 미확인)
fn spring(c: &mut Ctx, _r: &mut R, cf: &J, p: P) -> bool {
    // cmw.f valid_blocks 는 블록 이름 문자열 목록 (상태 객체가 아님)
    let valid: Vec<u16> = cf.get("valid_blocks").arr().iter().filter_map(|e| states::block_index(e.s())).collect();
    let ok = |s: S| valid.contains(&states::block_of(s));
    if !ok(get(c, add(p, (0, 1, 0)))) {
        return false;
    }
    if cf.get("requires_block_below").b() && !ok(get(c, add(p, (0, -1, 0)))) {
        return false;
    }
    let here = get(c, p);
    if !states::is_air(here) && !ok(here) {
        return false;
    }
    // 차례: west east north south below
    let around = [(-1, 0, 0), (1, 0, 0), (0, 0, -1), (0, 0, 1), (0, -1, 0)];
    let rock = around.iter().filter(|d| ok(get(c, add(p, **d)))).count() as i32;
    let hole = around.iter().filter(|d| air(c, add(p, **d))).count() as i32;
    if rock == cf.get("rock_count").i() && hole == cf.get("hole_count").i() {
        let fl = cf.get("state");
        let s = if fl.get("Name").id() == "lava" { cs().lava } else { cs().water };
        set(c, p, s);
        return true;
    }
    false
}

/// cka LakeFeature (마을 구조물 참조 검사는 구조물이 들어오면 — 미확인)
fn lake(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let mut q = p;
    while q.1 > 5 && air(c, q) {
        q.1 -= 1;
    }
    if q.1 <= 4 {
        return false;
    }
    q.1 -= 4;
    let st = states::from_json(cf.get("state"));
    let idx = |x: i32, z: i32, y: i32| ((x * 16 + z) * 8 + y) as usize;
    let mut m = [false; 2048];
    let n = r.next_int(4) + 4;
    for _ in 0..n {
        let a = r.next_double() * 6.0 + 3.0;
        let b = r.next_double() * 4.0 + 2.0;
        let cc = r.next_double() * 6.0 + 3.0;
        let d = r.next_double() * (16.0 - a - 2.0) + 1.0 + a / 2.0;
        let e = r.next_double() * (8.0 - b - 4.0) + 2.0 + b / 2.0;
        let f = r.next_double() * (16.0 - cc - 2.0) + 1.0 + cc / 2.0;
        for x in 1..15 {
            for z in 1..15 {
                for y in 1..7 {
                    let dx = (x as f64 - d) / (a / 2.0);
                    let dy = (y as f64 - e) / (b / 2.0);
                    let dz = (z as f64 - f) / (cc / 2.0);
                    if dx * dx + dy * dy + dz * dz < 1.0 {
                        m[idx(x, z, y)] = true;
                    }
                }
            }
        }
    }
    let edge = |m: &[bool; 2048], x: i32, z: i32, y: i32| {
        !m[idx(x, z, y)]
            && (x < 15 && m[idx(x + 1, z, y)]
                || x > 0 && m[idx(x - 1, z, y)]
                || z < 15 && m[idx(x, z + 1, y)]
                || z > 0 && m[idx(x, z - 1, y)]
                || y < 7 && m[idx(x, z, y + 1)]
                || y > 0 && m[idx(x, z, y - 1)])
    };
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..8 {
                if edge(&m, x, z, y) {
                    let s = get(c, add(q, (x, y, z)));
                    if y >= 4 && states::mat_liquid(s) {
                        return false;
                    }
                    if y < 4 && !states::mat_solid(s) && s != st {
                        return false;
                    }
                }
            }
        }
    }
    let cave_air = cs().cave_air;
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..8 {
                if m[idx(x, z, y)] {
                    set(c, add(q, (x, y, z)), if y >= 4 { cave_air } else { st });
                }
            }
        }
    }
    // 하늘빛 > 0 이어야 흙을 잔디로 — 생성 중 빛은 0 이라 정품도 안 바꾼다 (미확인)
    let mat = states::mat(st);
    if mat == "l" {
        for x in 0..16 {
            for z in 0..16 {
                for y in 0..8 {
                    if edge(&m, x, z, y) && (y < 4 || r.next_int(2) != 0) && states::mat_solid(get(c, add(q, (x, y, z)))) {
                        set(c, add(q, (x, y, z)), cs().stone);
                    }
                }
            }
        }
    }
    if mat == "j" {
        for x in 0..16 {
            for z in 0..16 {
                let pp = add(q, (x, 4, z));
                let b = c.biome(pp.0, pp.1, pp.2);
                if should_freeze(c, b, pp, false) {
                    set(c, pp, cs().ice);
                }
            }
        }
    }
    true
}

/// cin BaseDiskFeature
fn disk(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let mut any = false;
    let rad = uniform(cf.get("radius"), r);
    let hs = cf.get("half_height").i();
    let st = states::from_json(cf.get("state"));
    let targets: Vec<u16> = cf.get("targets").arr().iter().map(|e| states::block_of(states::from_json(e))).collect();
    for x in p.0 - rad..=p.0 + rad {
        for z in p.2 - rad..=p.2 + rad {
            let (dx, dz) = (x - p.0, z - p.2);
            if dx * dx + dz * dz <= rad * rad {
                for y in p.1 - hs..=p.1 + hs {
                    let b = states::block_of(c.get(x, y, z));
                    if targets.contains(&b) {
                        c.set(x, y, z, st);
                        any = true;
                    }
                }
            }
        }
    }
    any
}

/// ckr SeagrassFeature
fn seagrass(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let dx = r.next_int(8) - r.next_int(8);
    let dz = r.next_int(8) - r.next_int(8);
    let h = c.height(Hm::OceanFloor, p.0 + dx, p.2 + dz);
    let q = (p.0 + dx, h, p.2 + dz);
    if !states::is(get(c, q), "water") {
        return false;
    }
    let tall = r.next_double() < cf.get("probability").f() as f32 as f64;
    let s = if tall { states::st("tall_seagrass") } else { states::st("seagrass") };
    if !survives(c, s, q) {
        return false;
    }
    if tall {
        let up = add(q, (0, 1, 0));
        if states::is(get(c, up), "water") {
            set(c, q, s);
            set(c, up, states::with(s, "half", "upper"));
        }
    } else {
        set(c, q, s);
    }
    true
}

/// cjz KelpFeature
fn kelp(c: &mut Ctx, r: &mut R, p: P) -> bool {
    let mut n = 0;
    let h = c.height(Hm::OceanFloor, p.0, p.2);
    let mut q = (p.0, h, p.2);
    if !states::is(get(c, q), "water") {
        return false;
    }
    let head = states::st("kelp");
    let body = states::st("kelp_plant");
    let len = 1 + r.next_int(10);
    for i in 0..=len {
        if states::is(get(c, q), "water") && states::is(get(c, add(q, (0, 1, 0))), "water") && survives(c, body, q) {
            if i == len {
                let a = r.next_int(4) + 20;
                set(c, q, states::with_i(head, "age", a));
                n += 1;
            } else {
                set(c, q, body);
            }
        } else if i > 0 {
            let d = add(q, (0, -1, 0));
            if survives(c, head, d) && !states::is(get(c, add(d, (0, -1, 0))), "kelp") {
                let a = r.next_int(4) + 20;
                set(c, d, states::with_i(head, "age", a));
                n += 1;
            }
            break;
        }
        q.1 += 1;
    }
    n > 0
}

/// ckq SeaPickleFeature
fn sea_pickle(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let mut n = 0;
    let k = uniform(cf.get("count"), r);
    for _ in 0..k {
        let dx = r.next_int(8) - r.next_int(8);
        let dz = r.next_int(8) - r.next_int(8);
        let h = c.height(Hm::OceanFloor, p.0 + dx, p.2 + dz);
        let q = (p.0 + dx, h, p.2 + dz);
        let s = states::with_i(states::st("sea_pickle"), "pickles", r.next_int(4) + 1);
        if states::is(get(c, q), "water") && survives(c, s, q) {
            set(c, q, s);
            n += 1;
        }
    }
    n > 0
}

/// ciy.b placeCoralBlock
fn coral_block(c: &mut Ctx, r: &mut R, p: P, s: S) -> bool {
    let up = add(p, (0, 1, 0));
    let here = get(c, p);
    if (states::is(here, "water") || states::in_tag(here, "corals")) && states::is(get(c, up), "water") {
        set(c, p, s);
        if r.next_float() < 0.25 {
            let t = states::tag_random("corals", r);
            set(c, up, t);
        } else if r.next_float() < 0.05 {
            let pk = states::with_i(states::st("sea_pickle"), "pickles", r.next_int(4) + 1);
            set(c, up, pk);
        }
        for (i, d) in HORIZ.iter().enumerate() {
            if r.next_float() < 0.2 {
                let q = add(p, *d);
                if states::is(get(c, q), "water") {
                    let w = states::with(states::tag_random("wall_corals", r), "facing", HNAME[i]);
                    set(c, q, w);
                }
            }
        }
        true
    } else {
        false
    }
}

/// Collections.shuffle(list, rnd)
pub fn shuffle<T>(v: &mut [T], r: &mut R) {
    for i in (1..v.len()).rev() {
        let j = r.next_int(i as i32 + 1) as usize;
        v.swap(i, j);
    }
}

/// cja CoralTreeFeature
fn coral_tree(c: &mut Ctx, r: &mut R, p: P, s: S) -> bool {
    let mut q = p;
    let n = r.next_int(3) + 1;
    for _ in 0..n {
        if !coral_block(c, r, q, s) {
            return true;
        }
        q.1 += 1;
    }
    let top = q;
    let k = r.next_int(3) + 2;
    let mut dirs = [0usize, 1, 2, 3];
    shuffle(&mut dirs, r);
    for &d in &dirs[..k as usize] {
        q = add(top, HORIZ[d]);
        let m = r.next_int(5) + 2;
        let mut run = 0;
        let mut i = 0;
        while i < m && coral_block(c, r, q, s) {
            run += 1;
            q.1 += 1;
            if i == 0 || run >= 2 && r.next_float() < 0.25 {
                q = add(q, HORIZ[d]);
                run = 0;
            }
            i += 1;
        }
    }
    true
}

/// ciz CoralMushroomFeature
fn coral_mushroom(c: &mut Ctx, r: &mut R, p: P, s: S) -> bool {
    let a = r.next_int(3) + 3;
    let b = r.next_int(3) + 3;
    let cc = r.next_int(3) + 3;
    let dn = r.next_int(3) + 1;
    for x in 0..=b {
        for y in 0..=a {
            for z in 0..=cc {
                let q = (x + p.0, y + p.1 - dn, z + p.2);
                let ok = (x != 0 && x != b || y != 0 && y != a)
                    && (z != 0 && z != cc || y != 0 && y != a)
                    && (x != 0 && x != b || z != 0 && z != cc)
                    && (x == 0 || x == b || y == 0 || y == a || z == 0 || z == cc);
                if ok && !(r.next_float() < 0.1) {
                    coral_block(c, r, q, s);
                }
            }
        }
    }
    true
}

/// cix CoralClawFeature
fn coral_claw(c: &mut Ctx, r: &mut R, p: P, s: S) -> bool {
    if !coral_block(c, r, p, s) {
        return false;
    }
    let d0 = r.next_int(4) as usize;
    let n = r.next_int(2) + 2;
    let mut l = [d0, cw(d0), ccw(d0)];
    shuffle(&mut l, r);
    for &d in &l[..n as usize] {
        let mut q = p;
        let k = r.next_int(2) + 1;
        q = add(q, HORIZ[d]);
        let (dir, m): ((i32, i32, i32), i32);
        if d == d0 {
            dir = HORIZ[d0];
            m = r.next_int(3) + 2;
        } else {
            q.1 += 1;
            let opts = [HORIZ[d], (0, 1, 0)];
            dir = opts[r.next_int(2) as usize];
            m = r.next_int(3) + 3;
        }
        let mut i = 0;
        while i < k && coral_block(c, r, q, s) {
            q = add(q, dir);
            i += 1;
        }
        q = (q.0 - dir.0, q.1 - dir.1, q.2 - dir.2);
        q.1 += 1;
        for _ in 0..m {
            q = add(q, HORIZ[d0]);
            if !coral_block(c, r, q, s) {
                break;
            }
            if r.next_float() < 0.25 {
                q.1 += 1;
            }
        }
    }
    true
}

/// cjv IcebergFeature
fn iceberg(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let p = (p.0, c.sea(), p.2);
    let snow_top = r.next_double() > 0.7;
    let st = states::from_json(cf.get("state"));
    let ang = r.next_double() * 2.0 * std::f64::consts::PI;
    let a10 = 11 - r.next_int(5);
    let a11 = 3 + r.next_int(3);
    let round = r.next_double() > 0.7;
    let mut h = if round { r.next_int(6) + 6 } else { r.next_int(15) + 3 };
    if !round && r.next_double() > 0.9 {
        h += r.next_int(19) + 7;
    }
    let depth = (h + r.next_int(11)).min(18);
    let w = (h + r.next_int(7) - r.next_int(5)).min(11);
    let rad = if round { a10 } else { 11 };
    for x in -rad..rad {
        for z in -rad..rad {
            for y in 0..h {
                let k = if round { ib_b(y, h, w) } else { ib_a(r, y, h, w) };
                if round || x < k {
                    ib_gen(c, r, p, h, x, y, z, k, rad, round, a11, ang, snow_top, st);
                }
            }
        }
    }
    ib_smooth(c, p, w, h, round, a10);
    for x in -rad..rad {
        for z in -rad..rad {
            let mut y = -1;
            while y > -depth {
                let rr = if round { (rad as f32 * (1.0 - ((y as f64).powf(2.0)) as f32 / (depth as f32 * 8.0))).ceil() as i32 } else { rad };
                let k = ib_c(r, -y, depth, w);
                if x < k {
                    ib_gen(c, r, p, depth, x, y, z, k, rr, round, a11, ang, snow_top, st);
                }
                y -= 1;
            }
        }
    }
    let cave = if round { r.next_double() > 0.1 } else { r.next_double() > 0.7 };
    if cave {
        ib_cave(c, r, w, h, p, round, a10, ang, a11);
    }
    true
}

fn ib_cave(c: &mut Ctx, r: &mut R, w: i32, h: i32, p: P, round: bool, a10: i32, ang: f64, a11: i32) {
    let sx = if r.next_bool() { -1 } else { 1 };
    let sz = if r.next_bool() { -1 } else { 1 };
    let mut ox = r.next_int((w / 2 - 2).max(1));
    if r.next_bool() {
        ox = w / 2 + 1 - r.next_int((w - w / 2 - 1).max(1));
    }
    let mut oz = r.next_int((w / 2 - 2).max(1));
    if r.next_bool() {
        oz = w / 2 + 1 - r.next_int((w - w / 2 - 1).max(1));
    }
    if round {
        ox = r.next_int((a10 - 5).max(1));
        oz = ox;
    }
    let off = (sx * ox, 0, sz * oz);
    let a = if round { ang + std::f64::consts::FRAC_PI_2 } else { r.next_double() * 2.0 * std::f64::consts::PI };
    for y in 0..h - 3 {
        let k = ib_a(r, y, h, w);
        ib_carve(c, k, y, p, false, a, off, a10, a11);
    }
    let mut y = -1;
    loop {
        let lim = -h + r.next_int(5);
        if y <= lim {
            break;
        }
        let k = ib_c(r, -y, h, w);
        ib_carve(c, k, y, p, true, a, off, a10, a11);
        y -= 1;
    }
}

#[allow(clippy::too_many_arguments)]
fn ib_carve(c: &mut Ctx, k: i32, y: i32, p: P, water: bool, ang: f64, off: P, a9: i32, a10: i32) {
    let n = k + 1 + a9 / 3;
    let m = (k - 3).min(3) + a10 / 2 - 1;
    for x in -n..n {
        for z in -n..n {
            let d = ib_ell(x, z, off, n, m, ang);
            if d < 0.0 {
                let q = add(p, (x, y, z));
                let b = states::block_name(get(c, q));
                if ib_ice(b) || b == "snow_block" {
                    if water {
                        set(c, q, cs().water);
                    } else {
                        set(c, q, 0);
                        let up = add(q, (0, 1, 0));
                        if states::is(get(c, up), "snow") {
                            set(c, up, 0);
                        }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn ib_gen(c: &mut Ctx, r: &mut R, p: P, h: i32, x: i32, y: i32, z: i32, k: i32, rad: i32, round: bool, a11: i32, ang: f64, snow_top: bool, st: S) {
    let d = if round { ib_ell(x, z, (0, 0, 0), rad, ib_d(y, h, a11), ang) } else { ib_circ(x, z, (0, 0, 0), k, r) };
    if d < 0.0 {
        let q = add(p, (x, y, z));
        let lim = if round { -0.5 } else { (-6 - r.next_int(3)) as f64 };
        if d > lim && r.next_double() > 0.9 {
            return;
        }
        ib_set(c, r, q, h - y, h, round, snow_top, st);
    }
}

#[allow(clippy::too_many_arguments)]
fn ib_set(c: &mut Ctx, r: &mut R, q: P, dist: i32, h: i32, round: bool, snow_top: bool, st: S) {
    let s = get(c, q);
    let b = states::block_name(s);
    if states::mat(s) == "a" || b == "snow_block" || b == "ice" || b == "water" {
        let ok = !round || r.next_double() > 0.05;
        let div = if round { 3 } else { 2 };
        if snow_top && b != "water" && (dist as f64) <= r.next_int((h / div).max(1)) as f64 + h as f64 * 0.6 && ok {
            set(c, q, cs().snow_block);
        } else {
            set(c, q, st);
        }
    }
}

fn ib_d(y: i32, h: i32, w: i32) -> i32 {
    if y > 0 && h - y <= 3 {
        w - (4 - (h - y))
    } else {
        w
    }
}
fn ib_circ(x: i32, z: i32, o: P, k: i32, r: &mut R) -> f64 {
    let f = 10.0 * r.next_float().clamp(0.2, 0.8) / k as f32;
    f as f64 + ((x - o.0) as f64).powf(2.0) + ((z - o.2) as f64).powf(2.0) - (k as f64).powf(2.0)
}
fn ib_ell(x: i32, z: i32, o: P, a: i32, b: i32, ang: f64) -> f64 {
    let (dx, dz) = ((x - o.0) as f64, (z - o.2) as f64);
    ((dx * ang.cos() - dz * ang.sin()) / a as f64).powf(2.0) + ((dx * ang.sin() + dz * ang.cos()) / b as f64).powf(2.0) - 1.0
}
fn ib_a(r: &mut R, y: i32, h: i32, w: i32) -> i32 {
    let f = 3.5f32 - r.next_float();
    let mut v = (1.0 - ((y as f64).powf(2.0)) as f32 / (h as f32 * f)) * w as f32;
    if h > 15 + r.next_int(5) {
        let yy = if y < 3 + r.next_int(6) { y / 2 } else { y };
        v = (1.0 - yy as f32 / (h as f32 * f * 0.4)) * w as f32;
    }
    (v / 2.0).ceil() as i32
}
fn ib_b(y: i32, h: i32, w: i32) -> i32 {
    let v = (1.0 - ((y as f64).powf(2.0)) as f32 / (h as f32 * 1.0)) * w as f32;
    (v / 2.0).ceil() as i32
}
fn ib_c(r: &mut R, y: i32, h: i32, w: i32) -> i32 {
    let f = 1.0 + r.next_float() / 2.0;
    let v = (1.0 - y as f32 / (h as f32 * f)) * w as f32;
    (v / 2.0).ceil() as i32
}
fn ib_ice(b: &str) -> bool {
    matches!(b, "packed_ice" | "snow_block" | "blue_ice")
}
fn ib_smooth(c: &mut Ctx, p: P, w: i32, h: i32, round: bool, a10: i32) {
    let k = if round { a10 } else { w / 2 };
    for x in -k..=k {
        for z in -k..=k {
            for y in 0..=h {
                let q = add(p, (x, y, z));
                let b = states::block_name(get(c, q));
                if ib_ice(b) || b == "snow" {
                    if states::mat(get(c, add(q, (0, -1, 0)))) == "a" {
                        set(c, q, 0);
                        set(c, add(q, (0, 1, 0)), 0);
                    } else if ib_ice(b) {
                        let nb = [(-1, 0, 0), (1, 0, 0), (0, 0, -1), (0, 0, 1)];
                        let cnt = nb.iter().filter(|d| !ib_ice(states::block_name(get(c, add(q, **d))))).count();
                        if cnt >= 3 {
                            set(c, q, 0);
                        }
                    }
                }
            }
        }
    }
}

/// cir BlueIceFeature
fn blue_ice(c: &mut Ctx, r: &mut R, p: P) -> bool {
    if p.1 > c.sea() - 1 {
        return false;
    }
    if !states::is(get(c, p), "water") && !states::is(get(c, add(p, (0, -1, 0))), "water") {
        return false;
    }
    if !DIRS.iter().skip(1).any(|d| states::is(get(c, add(p, *d)), "packed_ice")) {
        return false;
    }
    let bi = states::st("blue_ice");
    set(c, p, bi);
    for _ in 0..200 {
        let dy = r.next_int(5) - r.next_int(6);
        let mut k = 3;
        if dy < 2 {
            k += dy / 2;
        }
        if k >= 1 {
            let dx = r.next_int(k) - r.next_int(k);
            let dz = r.next_int(k) - r.next_int(k);
            let q = add(p, (dx, dy, dz));
            let s = get(c, q);
            if states::mat(s) == "a" || states::is(s, "water") || states::is(s, "packed_ice") || states::is(s, "ice") {
                if DIRS.iter().any(|d| states::is(get(c, add(q, *d)), "blue_ice")) {
                    set(c, q, bi);
                }
            }
        }
    }
    true
}

/// cju IceSpikeFeature
fn ice_spike(c: &mut Ctx, r: &mut R, p: P) -> bool {
    let mut p = p;
    while air(c, p) && p.1 > 2 {
        p.1 -= 1;
    }
    if !states::is(get(c, p), "snow_block") {
        return false;
    }
    p.1 += r.next_int(4);
    let n = r.next_int(4) + 7;
    let w = n / 4 + r.next_int(2);
    if w > 1 && r.next_int(60) == 0 {
        p.1 += 10 + r.next_int(30);
    }
    let pi = cs().packed_ice;
    let ok = |s: S| {
        let b = states::block_name(s);
        states::is_air(s) || is_dirt(s) || b == "snow_block" || b == "ice"
    };
    for y in 0..n {
        let f = (1.0 - y as f32 / n as f32) * w as f32;
        let k = f.ceil() as i32;
        for x in -k..=k {
            let fx = x.abs() as f32 - 0.25;
            for z in -k..=k {
                let fz = z.abs() as f32 - 0.25;
                if (x == 0 && z == 0 || !(fx * fx + fz * fz > f * f)) && (x != -k && x != k && z != -k && z != k || !(r.next_float() > 0.75)) {
                    let q = add(p, (x, y, z));
                    if ok(get(c, q)) {
                        set(c, q, pi);
                    }
                    if y != 0 && k > 1 {
                        let q = add(p, (x, -y, z));
                        if ok(get(c, q)) {
                            set(c, q, pi);
                        }
                    }
                }
            }
        }
    }
    let k = (w - 1).clamp(0, 1);
    for x in -k..=k {
        for z in -k..=k {
            let mut q = add(p, (x, -1, z));
            let mut left = 50;
            if x.abs() == 1 && z.abs() == 1 {
                left = r.next_int(5);
            }
            while q.1 > 50 {
                let s = get(c, q);
                let b = states::block_name(s);
                if !states::is_air(s) && !is_dirt(s) && b != "snow_block" && b != "ice" && b != "packed_ice" {
                    break;
                }
                set(c, q, pi);
                q.1 -= 1;
                left -= 1;
                if left <= 0 {
                    q.1 -= r.next_int(5) + 1;
                    left = r.next_int(5);
                }
            }
        }
    }
    true
}

/// ckw SnowAndFreezeFeature
fn freeze(c: &mut Ctx, p: P) -> bool {
    for dx in 0..16 {
        for dz in 0..16 {
            let (x, z) = (p.0 + dx, p.2 + dz);
            let h = c.height(Hm::MotionBlocking, x, z);
            let top = (x, h, z);
            let below = (x, h - 1, z);
            let b = c.biome(x, h, z);
            if should_freeze(c, b, below, false) {
                set(c, below, cs().ice);
            }
            if should_snow(c, b, top) {
                set(c, top, cs().snow);
                let s = get(c, below);
                if states::has_prop(s, "snowy") {
                    set(c, below, states::with_b(s, "snowy", true));
                }
            }
        }
    }
    true
}

/// ckc MonsterRoomFeature
fn monster_room(c: &mut Ctx, r: &mut R, p: P) -> bool {
    let a = r.next_int(2) + 2;
    let (x0, x1) = (-a - 1, a + 1);
    let b = r.next_int(2) + 2;
    let (z0, z1) = (-b - 1, b + 1);
    let mut holes = 0;
    for x in x0..=x1 {
        for y in -1..=4 {
            for z in z0..=z1 {
                let q = add(p, (x, y, z));
                let solid = states::mat_solid(get(c, q));
                if (y == -1 || y == 4) && !solid {
                    return false;
                }
                if (x == x0 || x == x1 || z == z0 || z == z1) && y == 0 && air(c, q) && air(c, add(q, (0, 1, 0))) {
                    holes += 1;
                }
            }
        }
    }
    if !(1..=5).contains(&holes) {
        return false;
    }
    let cave_air = cs().cave_air;
    let (cob, moss) = (states::st("cobblestone"), states::st("mossy_cobblestone"));
    for x in x0..=x1 {
        let mut y = 3;
        while y >= -1 {
            for z in z0..=z1 {
                let q = add(p, (x, y, z));
                let s = get(c, q);
                if x != x0 && y != -1 && z != z0 && x != x1 && y != 4 && z != z1 {
                    if !states::is(s, "chest") && !states::is(s, "spawner") {
                        set(c, q, cave_air);
                    }
                } else if q.1 >= 0 && !states::mat_solid(get(c, add(q, (0, -1, 0)))) {
                    set(c, q, cave_air);
                } else if states::mat_solid(s) && !states::is(s, "chest") {
                    if y == -1 && r.next_int(4) != 0 {
                        set(c, q, moss);
                    } else {
                        set(c, q, cob);
                    }
                }
            }
            y -= 1;
        }
    }
    for _ in 0..2 {
        for _ in 0..3 {
            let x = p.0 + r.next_int(a * 2 + 1) - a;
            let z = p.2 + r.next_int(b * 2 + 1) - b;
            let q = (x, p.1, z);
            if air(c, q) {
                let n = HORIZ.iter().filter(|d| states::mat_solid(get(c, add(q, **d)))).count();
                if n == 1 {
                    let chest = reorient(c, q, states::st("chest"));
                    set(c, q, chest);
                    let seed = r.next_long();
                    c.reg.add_tile(Tile { x, y: p.1, z, id: "chest", loot: Some(("minecraft:chests/simple_dungeon".into(), seed)), spawner: None });
                    break;
                }
            }
        }
    }
    set(c, p, states::st("spawner"));
    let mobs = ["minecraft:skeleton", "minecraft:zombie", "minecraft:zombie", "minecraft:spider"];
    let mob = mobs[r.next_int(4) as usize];
    c.reg.add_tile(Tile { x: p.0, y: p.1, z: p.2, id: "mob_spawner", loot: None, spawner: Some(mob) });
    true
}

/// cru.a(brc, fx, ceh) StructurePiece.reorient (상자 방향)
pub fn reorient(c: &Ctx, p: P, s: S) -> S {
    let mut found: Option<usize> = None;
    for (i, d) in HORIZ.iter().enumerate() {
        let q = get(c, add(p, *d));
        if states::is(q, "chest") {
            return s;
        }
        if states::solid_render(q) {
            if found.is_some() {
                found = None;
                break;
            }
            found = Some(i);
        }
    }
    if let Some(i) = found {
        return states::with(s, "facing", HNAME[opp(i)]);
    }
    let mut d = HNAME.iter().position(|n| Some(*n) == states::prop(s, "facing")).unwrap_or(0);
    let solid = |d: usize| states::solid_render(get(c, add(p, HORIZ[d])));
    if solid(d) {
        d = opp(d);
    }
    if solid(d) {
        d = cw(d);
    }
    if solid(d) {
        d = opp(d);
    }
    states::with(s, "facing", HNAME[d])
}

/// cjf DesertWellFeature
fn desert_well(c: &mut Ctx, p: P) -> bool {
    let mut p = add(p, (0, 1, 0));
    while air(c, p) && p.1 > 2 {
        p.1 -= 1;
    }
    if !states::is(get(c, p), "sand") {
        return false;
    }
    for x in -2..=2 {
        for z in -2..=2 {
            if air(c, add(p, (x, -1, z))) && air(c, add(p, (x, -2, z))) {
                return false;
            }
        }
    }
    let (slab, ss, w) = (states::st("sandstone_slab"), states::st("sandstone"), cs().water);
    for y in -1..=0 {
        for x in -2..=2 {
            for z in -2..=2 {
                set(c, add(p, (x, y, z)), ss);
            }
        }
    }
    set(c, p, w);
    for d in HORIZ {
        set(c, add(p, d), w);
    }
    for x in -2..=2 {
        for z in -2..=2 {
            if x == -2 || x == 2 || z == -2 || z == 2 {
                set(c, add(p, (x, 1, z)), ss);
            }
        }
    }
    for q in [(2, 1, 0), (-2, 1, 0), (0, 1, 2), (0, 1, -2)] {
        set(c, add(p, q), slab);
    }
    for x in -1..=1 {
        for z in -1..=1 {
            set(c, add(p, (x, 4, z)), if x == 0 && z == 0 { ss } else { slab });
        }
    }
    for y in 1..=3 {
        for (x, z) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
            set(c, add(p, (x, y, z)), ss);
        }
    }
    true
}

/// BlockPos.betweenClosed 차례 (x 가장 빠름, 다음 y, 다음 z)
pub fn between(a: P, b: P) -> impl Iterator<Item = P> {
    let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
    let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
    let (z0, z1) = (a.2.min(b.2), a.2.max(b.2));
    (z0..=z1).flat_map(move |z| (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| (x, y, z))))
}

/// cip BlockBlobFeature (forest_rock)
fn forest_rock(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    let mut p = p;
    while p.1 > 3 {
        let d = add(p, (0, -1, 0));
        if !air(c, d) {
            let s = get(c, d);
            if is_dirt(s) || is_stone(s) {
                break;
            }
        }
        p = d;
    }
    if p.1 <= 3 {
        return false;
    }
    let st = states::from_json(cf.get("state"));
    for _ in 0..3 {
        let a = r.next_int(2);
        let b = r.next_int(2);
        let d = r.next_int(2);
        let f = (a + b + d) as f32 * 0.333 + 0.5;
        for q in between(add(p, (-a, -b, -d)), add(p, (a, b, d))) {
            // Vec3i.distSqr(Vec3i) = 가운데(+0.5) 끼리가 아니라 이쪽만 +0.5
            let (dx, dy, dz) = ((q.0 - p.0) as f64 + 0.5, (q.1 - p.1) as f64 + 0.5, (q.2 - p.2) as f64 + 0.5);
            if dx * dx + dy * dy + dz * dz <= (f * f) as f64 {
                set(c, q, st);
            }
        }
        p = add(p, (-1 + r.next_int(2), -r.next_int(2), -1 + r.next_int(2)));
    }
    true
}


/// ciq BlockPileFeature (마을 건초더미 등)
fn block_pile(c: &mut Ctx, r: &mut R, cf: &J, p: P) -> bool {
    if p.1 < 5 {
        return false;
    }
    let n2 = 2 + r.next_int(2);
    let n3 = 2 + r.next_int(2);
    for q in between((p.0 - n2, p.1, p.2 - n3), (p.0 + n2, p.1 + 1, p.2 + n3)) {
        let (dx, dz) = (p.0 - q.0, p.2 - q.2);
        let d = (dx * dx + dz * dz) as f32;
        if d <= r.next_float() * 10.0 - r.next_float() * 6.0 {
            pile_try(c, r, cf, q);
        } else if (r.next_float() as f64) < 0.031 {
            pile_try(c, r, cf, q);
        }
    }
    true
}

/// ciq.a(bry, fx, Random, clr) tryPlaceBlock — 빈 칸이고 아래가 (길이면 반반) 위 면 튼튼
fn pile_try(c: &mut Ctx, r: &mut R, cf: &J, q: P) {
    if !c.is_air(q.0, q.1, q.2) {
        return;
    }
    let below = c.get(q.0, q.1 - 1, q.2);
    let ok = if states::is(below, "grass_path") { r.next_bool() } else { states::face_sturdy_up(below) };
    if ok {
        let s = provide(cf.get("state_provider"), r, q);
        c.set(q.0, q.1, q.2, s);
    }
}
