//! 1.16.5 구조물 조각 놓기 — 정품 bsv.a Biome.generate 의 구조물 부분 (startsForFeature → crv.a placeInChunk).
//!
//! 지금 있는 것: 묻힌 보물 (crb BuriedTreasurePieces). 나머지 구조물은 색인만 세고 놓지 않는다 (docs/lanes/wg1165.md 「미확인」).
//! 묻힌 보물 조각의 상자는 (x+9, 90, z+9) 한 칸 상자라 자기 청크만 참조한다 (cfy.a(bsr,bsn,cfw) createReferences).

use super::deco::P;
use super::feature::{reorient, DIRS};
use super::states::{self, S};
use super::structure;
use super::terrain::Hm;
use super::{Ctx, Tile, R};

fn get(c: &Ctx, p: P) -> S {
    c.get(p.0, p.1, p.2)
}

/// crv.a(bsr,bsn,cfy,Random,cra,brd) — 이 청크를 참조하는 시작들의 조각 중 청크 상자와 겹치는 것
pub fn place_in_chunk(c: &mut Ctx, r: &mut R, kind: &'static str, cx: i32, cz: i32) {
    if super::piece::uses_starts(kind) {
        super::piece::place_kind(c, r, kind, cx, cz);
    } else if kind == "minecraft:buried_treasure" {
        let sea = c.t.set.sea_level;
        let seed = c.seed;
        if structure::start_at(&mut c.t.source, seed, sea, "minecraft:buried_treasure", cx, cz).is_some() {
            buried_treasure(c, r, (cx * 16 + 9, 90, cz * 16 + 9), cx, cz);
        }
    } else if kind == "minecraft:shipwreck" {
        shipwrecks(c, r, cx, cz);
    } else if kind == "minecraft:ocean_ruin" {
        ocean_ruins(c, r, cx, cz);
    } else if kind == "minecraft:igloo" {
        igloos(c, r, cx, cz);
    } else if kind == "minecraft:ruined_portal" {
        super::ruined::place_in_chunk(c, r, cx, cz);
    }
}

/// crr ShipwreckPieces — 틀 이름 (b: 해변 · c: 바다)
const WRECK_BEACHED: [&str; 11] = [
    "shipwreck/with_mast",
    "shipwreck/sideways_full",
    "shipwreck/sideways_fronthalf",
    "shipwreck/sideways_backhalf",
    "shipwreck/rightsideup_full",
    "shipwreck/rightsideup_fronthalf",
    "shipwreck/rightsideup_backhalf",
    "shipwreck/with_mast_degraded",
    "shipwreck/rightsideup_full_degraded",
    "shipwreck/rightsideup_fronthalf_degraded",
    "shipwreck/rightsideup_backhalf_degraded",
];
const WRECK_OCEAN: [&str; 20] = [
    "shipwreck/with_mast",
    "shipwreck/upsidedown_full",
    "shipwreck/upsidedown_fronthalf",
    "shipwreck/upsidedown_backhalf",
    "shipwreck/sideways_full",
    "shipwreck/sideways_fronthalf",
    "shipwreck/sideways_backhalf",
    "shipwreck/rightsideup_full",
    "shipwreck/rightsideup_fronthalf",
    "shipwreck/rightsideup_backhalf",
    "shipwreck/with_mast_degraded",
    "shipwreck/upsidedown_full_degraded",
    "shipwreck/upsidedown_fronthalf_degraded",
    "shipwreck/upsidedown_backhalf_degraded",
    "shipwreck/sideways_full_degraded",
    "shipwreck/sideways_fronthalf_degraded",
    "shipwreck/sideways_backhalf_degraded",
    "shipwreck/rightsideup_full_degraded",
    "shipwreck/rightsideup_fronthalf_degraded",
    "shipwreck/rightsideup_backhalf_degraded",
];

/// 둘레 8 청크의 난파선 시작 중 이 청크 상자와 겹치는 것 (참조 차례 = x, z 차례 — 정품 LongOpenHashSet 차례는 미확인)
fn shipwrecks(c: &mut Ctx, r: &mut R, cx: i32, cz: i32) {
    use super::template::{self as tp, Mirror, Rot, Settings};
    if !tp::available() {
        return;
    }
    let (seed, sea) = (c.seed, c.t.set.sea_level);
    let chunk_bb = (cx * 16, 1, cz * 16, cx * 16 + 15, 512, cz * 16 + 15);
    for sx in cx - 8..=cx + 8 {
        for sz in cz - 8..=cz + 8 {
            let Some(st) = structure::start_at(&mut c.t.source, seed, sea, "minecraft:shipwreck", sx, sz) else { continue };
            let beached = structure::config(st.configured).get("is_beached").b();
            // crv: 시작 난수 = setLargeFeatureSeed(seed, sx, sz) · cks.a: bzm.a(random) → crr.a: x.a(목록, random)
            let mut sr = R::new(0);
            sr.set_large_feature_seed(seed, sx, sz);
            let rot = Rot::from(sr.next_int(4));
            let names: &[&str] = if beached { &WRECK_BEACHED } else { &WRECK_OCEAN };
            let name = names[sr.next_int(names.len() as i32) as usize];
            let Some(t) = tp::get(name) else { continue };
            let pivot = (4, 0, 15);
            let pos0 = (sx * 16, 90, sz * 16);
            let bb = tp::bbox(&t, pos0, rot, pivot, Mirror::None);
            if bb.3 < chunk_bb.0 || bb.0 > chunk_bb.3 || bb.5 < chunk_bb.2 || bb.2 > chunk_bb.5 {
                continue;
            }
            // crr.a.a: 틀 크기(회전 전) 바닥의 높이 평균(바다) / 최소 - 높이/2 - nextInt(3) (해변)
            let hm = if beached { Hm::WorldSurfaceWg } else { Hm::OceanFloorWg };
            let (w, d) = (t.size.0, t.size.2);
            let (mut sum, mut min) = (0, 256);
            let n = w * d;
            let y = if n == 0 {
                c.height(hm, pos0.0, pos0.2)
            } else {
                for z in pos0.2..pos0.2 + d {
                    for x in pos0.0..pos0.0 + w {
                        let h = c.height(hm, x, z);
                        sum += h;
                        min = min.min(h);
                    }
                }
                sum / n
            };
            let y = if beached { min - t.size.1 / 2 - r.next_int(3) } else { y };
            let pos = (pos0.0, y, pos0.2);
            let set = Settings { rot, mirror: Mirror::None, pivot, bb: chunk_bb, ignore: &["air", "structure_block"], integrity: 1.0 };
            let Some(placed) = tp::place(c, r, &t, pos, &set) else { continue };
            for (p, meta) in placed.data {
                let loot = match meta.as_str() {
                    "map_chest" => "minecraft:chests/shipwreck_map",
                    "treasure_chest" => "minecraft:chests/shipwreck_treasure",
                    "supply_chest" => "minecraft:chests/shipwreck_supply",
                    _ => continue,
                };
                // cdd.a(level, random, pos.below, loot) — 그 자리 상자에만
                if let Some(tile) = c.reg.tile_mut(p.0, p.1 - 1, p.2) {
                    let s = r.next_long();
                    tile.loot = Some((loot.into(), s));
                }
            }
        }
    }
}

/// crb.a.a — 바다 바닥 높이에서 내려가며 사암·돌·안산암·화강암·섬록암 위 첫 칸에 상자
fn buried_treasure(c: &mut Ctx, r: &mut R, p: P, cx: i32, cz: i32) -> bool {
    let h = c.height(Hm::OceanFloorWg, p.0, p.2);
    let mut q = (p.0, h, p.2);
    // crb.a.a(ceh): 물·용암 기본 상태와 같은가 (흐르는 물은 아님)
    let (w, l) = (states::st("water"), states::st("lava"));
    let liquid = |s: S| s == w || s == l;
    let base = ["sandstone", "stone", "andesite", "granite", "diorite"];
    while q.1 > 0 {
        let here = get(c, q);
        let below = get(c, (q.0, q.1 - 1, q.2));
        if base.iter().any(|n| below == states::st(n)) {
            let fill = if !states::is_air(here) && !liquid(here) { here } else { states::st("sand") };
            for (i, d) in DIRS.iter().enumerate() {
                let n = (q.0 + d.0, q.1 + d.1, q.2 + d.2);
                let ns = get(c, n);
                if states::is_air(ns) || liquid(ns) {
                    let nb = get(c, (n.0, n.1 - 1, n.2));
                    // gc.b = UP
                    if (states::is_air(nb) || liquid(nb)) && i != 1 {
                        c.set(n.0, n.1, n.2, below);
                    } else {
                        c.set(n.0, n.1, n.2, fill);
                    }
                }
            }
            return create_chest(c, r, q, cx, cz, "minecraft:chests/buried_treasure");
        }
        q.1 -= 1;
    }
    false
}

/// cru.a(bsk,cra,Random,fx,vk,null) createChest — 청크 상자 안이고 이미 상자가 아니면
pub fn create_chest(c: &mut Ctx, r: &mut R, p: P, cx: i32, cz: i32, loot: &str) -> bool {
    let inside = p.0 >> 4 == cx && p.2 >> 4 == cz;
    if inside && !states::is(get(c, p), "chest") {
        let s = reorient(c, p, states::st("chest"));
        c.set(p.0, p.1, p.2, s);
        let seed = r.next_long();
        c.reg.add_tile(Tile { x: p.0, y: p.1, z: p.2, id: "chest", loot: Some((loot.into(), seed)), spawner: None });
        true
    } else {
        false
    }
}

// ───────── 바다 유적 (crm OceanRuinFeature · crn OceanRuinPieces) ─────────

fn names(prefix: &str, ids: &[i32]) -> Vec<String> {
    ids.iter().map(|i| format!("underwater_ruin/{prefix}_{i}")).collect()
}

struct Ruin {
    name: String,
    pos: P,
    rot: super::template::Rot,
    integrity: f32,
    large: bool,
}

/// afm.a(Random, min, max) nextInt 닫힌 범위
fn rint(r: &mut R, a: i32, b: i32) -> i32 {
    if a >= b { a } else { r.next_int(b - a + 1) + a }
}

/// crn.a(…, boolean, float) — 따뜻함은 하나, 차가움은 벽돌·금 간·이끼 세 겹
fn ruin_piece(out: &mut Vec<Ruin>, r: &mut R, warm: bool, pos: P, rot: super::template::Rot, large: bool, integ: f32) {
    if warm {
        let v = if large { names("big_warm", &[4, 5, 6, 7]) } else { names("warm", &[1, 2, 3, 4, 5, 6, 7, 8]) };
        let n = v[r.next_int(v.len() as i32) as usize].clone();
        out.push(Ruin { name: n, pos, rot, integrity: integ, large });
    } else {
        let ids: &[i32] = if large { &[1, 2, 3, 8] } else { &[1, 2, 3, 4, 5, 6, 7, 8] };
        let i = r.next_int(ids.len() as i32) as usize;
        let pre = if large { "big_" } else { "" };
        out.push(Ruin { name: format!("underwater_ruin/{pre}brick_{}", ids[i]), pos, rot, integrity: integ, large });
        out.push(Ruin { name: format!("underwater_ruin/{pre}cracked_{}", ids[i]), pos, rot, integrity: 0.7, large });
        out.push(Ruin { name: format!("underwater_ruin/{pre}mossy_{}", ids[i]), pos, rot, integrity: 0.5, large });
    }
}

fn bb2(a: (i32, i32), b: (i32, i32)) -> (i32, i32, i32, i32) {
    (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
}

/// crm.a.a + crn.a — 시작 난수로 조각 목록
fn ruin_start(seed: i64, sx: i32, sz: i32, warm: bool, large_p: f32, cluster_p: f32) -> Vec<Ruin> {
    use super::template::{transform, Mirror, Rot};
    let mut r = R::new(0);
    r.set_large_feature_seed(seed, sx, sz);
    let pos = (sx * 16, 90, sz * 16);
    let rot = Rot::from(r.next_int(4));
    let mut out = Vec::new();
    let large = r.next_float() <= large_p;
    let integ = if large { 0.9 } else { 0.8 };
    ruin_piece(&mut out, &mut r, warm, pos, rot, large, integ);
    if large && r.next_float() <= cluster_p {
        let (x, z) = (pos.0, pos.2);
        let e = transform((15, 0, 15), Mirror::None, rot, (0, 0, 0));
        let e = (e.0 + x, e.2 + z);
        let big = bb2((x, z), e);
        let (mx, mz) = (x.min(e.0), z.min(e.1));
        let mut list = vec![
            (mx - 16 + rint(&mut r, 1, 8), mz + 16 + rint(&mut r, 1, 7)),
            (mx - 16 + rint(&mut r, 1, 8), mz + rint(&mut r, 1, 7)),
            (mx - 16 + rint(&mut r, 1, 8), mz - 16 + rint(&mut r, 4, 8)),
            (mx + rint(&mut r, 1, 7), mz + 16 + rint(&mut r, 1, 7)),
            (mx + rint(&mut r, 1, 7), mz - 16 + rint(&mut r, 4, 6)),
            (mx + 16 + rint(&mut r, 1, 7), mz + 16 + rint(&mut r, 3, 8)),
            (mx + 16 + rint(&mut r, 1, 7), mz + rint(&mut r, 1, 7)),
            (mx + 16 + rint(&mut r, 1, 7), mz - 16 + rint(&mut r, 4, 8)),
        ];
        let n = rint(&mut r, 4, 8);
        for _ in 0..n {
            if list.is_empty() {
                continue;
            }
            let i = r.next_int(list.len() as i32) as usize;
            let p = list.remove(i);
            let rot2 = Rot::from(r.next_int(4));
            let q = transform((5, 0, 6), Mirror::None, rot2, (0, 0, 0));
            let small = bb2(p, (q.0 + p.0, q.2 + p.1));
            let hit = small.0 <= big.2 && small.2 >= big.0 && small.1 <= big.3 && small.3 >= big.1;
            if !hit {
                ruin_piece(&mut out, &mut r, warm, (p.0, 90, p.1), rot2, false, 0.8);
            }
        }
    }
    out
}

fn ocean_ruins(c: &mut Ctx, r: &mut R, cx: i32, cz: i32) {
    use super::template::{self as tp, transform, Mirror, Settings};
    if !tp::available() {
        return;
    }
    let (seed, sea) = (c.seed, c.t.set.sea_level);
    let chunk_bb = (cx * 16, 1, cz * 16, cx * 16 + 15, 512, cz * 16 + 15);
    for sx in cx - 8..=cx + 8 {
        for sz in cz - 8..=cz + 8 {
            let Some(st) = structure::start_at(&mut c.t.source, seed, sea, "minecraft:ocean_ruin", sx, sz) else { continue };
            let cf = structure::config(st.configured);
            let warm = cf.get("biome_temp").s() == "warm";
            let ruins = ruin_start(seed, sx, sz, warm, cf.get("large_probability").f() as f32, cf.get("cluster_probability").f() as f32);
            // 조각 상자 (y 90 기준) — 하나라도 청크와 겹치면 그 조각만 놓는다
            for ru in ruins {
                let Some(t) = tp::get(&ru.name) else { continue };
                let bb = tp::bbox(&t, ru.pos, ru.rot, (0, 0, 0), Mirror::None);
                if bb.3 < chunk_bb.0 || bb.0 > chunk_bb.3 || bb.5 < chunk_bb.2 || bb.2 > chunk_bb.5 {
                    continue;
                }
                // crn.a.a: 바다 바닥 높이 → 바닥 고르기
                let y0 = c.height(Hm::OceanFloorWg, ru.pos.0, ru.pos.2);
                let p0 = (ru.pos.0, y0, ru.pos.2);
                let e = transform((t.size.0 - 1, 0, t.size.2 - 1), Mirror::None, ru.rot, (0, 0, 0));
                let e = (e.0 + p0.0, p0.1, e.2 + p0.2);
                let y = ruin_floor(c, p0, e);
                let pos = (p0.0, y, p0.2);
                let set = Settings { rot: ru.rot, mirror: Mirror::None, pivot: (0, 0, 0), bb: chunk_bb, ignore: &["air", "structure_block"], integrity: ru.integrity };
                let Some(placed) = tp::place(c, r, &t, pos, &set) else { continue };
                for (p, meta) in placed.data {
                    if meta == "chest" {
                        let water = states::is_water(get(c, p));
                        let s = states::with_b(states::st("chest"), "waterlogged", water);
                        c.set(p.0, p.1, p.2, s);
                        let loot = if ru.large { "minecraft:chests/underwater_ruin_big" } else { "minecraft:chests/underwater_ruin_small" };
                        let ls = r.next_long();
                        c.reg.add_tile(Tile { x: p.0, y: p.1, z: p.2, id: "chest", loot: Some((loot.into(), ls)), spawner: None });
                    } else if meta == "drowned" {
                        // 물에 빠진 좀비는 몹 레인 몫 (미확인) — 블록만
                        let s = if p.1 > sea { states::st("air") } else { states::st("water") };
                        c.set(p.0, p.1, p.2, s);
                    }
                }
            }
        }
    }
}

/// crn.a.a(fx, brc, fx) — 바닥 칸들 중 낮은 곳이 많으면 가장 낮은 곳 +1
fn ruin_floor(c: &Ctx, a: P, b: P) -> i32 {
    let y = a.1;
    let mut low = 512;
    let top = y - 1;
    let mut n = 0;
    let (x0, x1, z0, z1) = (a.0.min(b.0), a.0.max(b.0), a.2.min(b.2), a.2.max(b.2));
    for z in z0..=z1 {
        for x in x0..=x1 {
            let mut yy = y - 1;
            loop {
                let s = get(c, (x, yy, z));
                let go = states::is_air(s) || states::is_water(s) || states::in_tag(s, "ice");
                if !(go && yy > 1) {
                    break;
                }
                yy -= 1;
            }
            low = low.min(yy);
            if yy < top - 2 {
                n += 1;
            }
        }
    }
    let w = (a.0 - b.0).abs();
    if top - low > 2 && n > w - 2 {
        low + 1
    } else {
        y
    }
}

/// cre IglooPieces — (틀, 피벗 d, 시작에서 떨어진 칸 e)
const IGLOO: [(&str, P, P); 3] = [("igloo/top", (3, 5, 5), (0, 0, 0)), ("igloo/middle", (1, 3, 1), (2, -3, 4)), ("igloo/bottom", (3, 6, 7), (0, -3, -2))];

/// cjw IglooFeature 시작(자리 (x*16, 90, z*16), bzm.a(random)) → cre.a 조각 목록, cre.a.a 놓기
fn igloos(c: &mut Ctx, r: &mut R, cx: i32, cz: i32) {
    use super::template::{self as tp, Mirror, Rot, Settings};
    if !tp::available() {
        return;
    }
    let (seed, sea) = (c.seed, c.t.set.sea_level);
    let chunk_bb = (cx * 16, 1, cz * 16, cx * 16 + 15, 512, cz * 16 + 15);
    for sx in cx - 2..=cx + 2 {
        for sz in cz - 2..=cz + 2 {
            if structure::start_at(&mut c.t.source, seed, sea, "minecraft:igloo", sx, sz).is_none() {
                continue;
            }
            let mut sr = R::new(0);
            sr.set_large_feature_seed(seed, sx, sz);
            let rot = Rot::from(sr.next_int(4));
            let base = (sx * 16, 90, sz * 16);
            // (틀 색인, 아래로 내린 칸) — 지하실이면 바닥 1 + 사다리 n-1, 그다음 위
            let mut list: Vec<(usize, i32)> = Vec::new();
            if sr.next_double() < 0.5 {
                let n = sr.next_int(8) + 4;
                list.push((2, n * 3));
                for i in 0..n - 1 {
                    list.push((1, i * 3));
                }
            }
            list.push((0, 0));
            for (ti, down) in list {
                let (name, pivot, off) = IGLOO[ti];
                let Some(t) = tp::get(name) else { continue };
                let pos = (base.0 + off.0, base.1 + off.1 - down, base.2 + off.2);
                let bb = tp::bbox(&t, pos, rot, pivot, Mirror::None);
                if bb.3 < chunk_bb.0 || bb.0 > chunk_bb.3 || bb.5 < chunk_bb.2 || bb.2 > chunk_bb.5 {
                    continue;
                }
                // cre.a.a: 높이 = WORLD_SURFACE_WG at c + transform((3 - e.x, 0, -e.z)), c 를 (높이 - 90 - 1) 만큼 옮겨 놓고 되돌림
                let q = tp::transform((3 - off.0, 0, -off.2), Mirror::None, rot, pivot);
                let h = c.height(Hm::WorldSurfaceWg, pos.0 + q.0, pos.2 + q.2);
                let p2 = (pos.0, pos.1 + h - 90 - 1, pos.2);
                let set = Settings { rot, mirror: Mirror::None, pivot, bb: chunk_bb, ignore: &["structure_block"], integrity: 1.0 };
                let Some(placed) = tp::place(c, r, &t, p2, &set) else { continue };
                for (p, meta) in placed.data {
                    if meta == "chest" {
                        // 표시 자리는 공기, 아래 상자에 노획표
                        c.set(p.0, p.1, p.2, states::st("air"));
                        if let Some(tile) = c.reg.tile_mut(p.0, p.1 - 1, p.2) {
                            let s = r.next_long();
                            tile.loot = Some(("minecraft:chests/igloo_chest".into(), s));
                        }
                    }
                }
                if ti == 0 {
                    // 위 틀: (3,0,5) 아래가 공기·사다리가 아니면 눈 블록 (청크 상자로 거르지 않음)
                    let q = tp::transform((3, 0, 5), Mirror::None, rot, pivot);
                    let f3 = (p2.0 + q.0, p2.1 + q.1, p2.2 + q.2);
                    let below = get(c, (f3.0, f3.1 - 1, f3.2));
                    if !states::is_air(below) && !states::is(below, "ladder") {
                        c.set(f3.0, f3.1, f3.2, states::st("snow_block"));
                    }
                }
            }
        }
    }
}
