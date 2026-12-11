//! 1.16.5 구조물 배치·찾기 — 정품 cla StructureFeature.a(cmy,long,chx,int,int) getPotentialFeatureChunk,
//! 각 구조물의 isFeatureChunk (cio·cit·cke·ckj·ckb·ckh), cfy ChunkGenerator.a(gn,bsn,cfw,csw,long) createStructures,
//! cla.a(brz,bsn,fx,int,boolean,long,cmy) getNearestGeneratedFeature (/locate).
//!
//! 조각(블록) 생성은 이 파일이 아니라 각 구조물 모듈 몫이다. 여기서는 「이 청크가 구조물 시작인가」와 /locate 만.

use super::biomes;
use super::noise::WRand;
use super::source::Source;

/// /locate 이름 (cla.a 등록 이름의 소문자) → 정품 구조물 종류
pub const NAMES: &[(&str, &str)] = &[
    ("pillager_outpost", "minecraft:pillager_outpost"),
    ("mineshaft", "minecraft:mineshaft"),
    ("mansion", "minecraft:mansion"),
    ("jungle_pyramid", "minecraft:jungle_pyramid"),
    ("desert_pyramid", "minecraft:desert_pyramid"),
    ("igloo", "minecraft:igloo"),
    ("ruined_portal", "minecraft:ruined_portal"),
    ("shipwreck", "minecraft:shipwreck"),
    ("swamp_hut", "minecraft:swamp_hut"),
    ("stronghold", "minecraft:stronghold"),
    ("monument", "minecraft:monument"),
    ("ocean_ruin", "minecraft:ocean_ruin"),
    ("fortress", "minecraft:fortress"),
    ("endcity", "minecraft:endcity"),
    ("buried_treasure", "minecraft:buried_treasure"),
    ("village", "minecraft:village"),
    ("nether_fossil", "minecraft:nether_fossil"),
    ("bastion_remnant", "minecraft:bastion_remnant"),
];

#[derive(Clone, Copy, Debug)]
pub struct Spacing {
    pub spacing: i32,
    pub separation: i32,
    pub salt: i32,
}

/// chv StructureSettings 기본값 (data/wg1165.json placement.structures — 오버월드 잡음 설정과 같은 것)
pub fn spacing(kind: &str) -> Option<Spacing> {
    read_spacing(biomes::data().root.get("placement").get("structures"), kind)
}

/// 그 차원 잡음 설정(chp)의 구조물 설정 — 네더는 루인드 포털 25/10 처럼 다르다
pub fn spacing_in(src: &Source, kind: &str) -> Option<Spacing> {
    let dim = match src {
        Source::Nether(_) => "nether",
        Source::Overworld(_) => "overworld",
    };
    read_spacing(biomes::data().root.get("noise").get(dim).get("structures").get("structures"), kind)
}

fn read_spacing(p: &super::json::J, kind: &str) -> Option<Spacing> {
    if !p.has(kind) {
        return None;
    }
    let s = p.get(kind);
    Some(Spacing { spacing: s.get("spacing").i(), separation: s.get("separation").i(), salt: s.get("salt").i() })
}

/// 설정 이름 → 표의 항목 (바이옴 starts 는 "village_plains" 처럼 이름공간이 빠져 있다)
fn entry(configured: &str) -> Option<&'static super::json::J> {
    let d = biomes::data().root.get("structures");
    let bare = configured.strip_prefix("minecraft:").unwrap_or(configured);
    d.obj().iter().find(|(k, _)| k.strip_prefix("minecraft:").unwrap_or(k) == bare).map(|(_, v)| v)
}

/// 설정된 구조물 이름(village_plains) → 종류(minecraft:village)
pub fn kind_of(configured: &str) -> &'static str {
    entry(configured).map(|v| v.get("type").s()).unwrap_or("")
}

/// 설정 값 (설정 이름 기준)
pub fn config(configured: &str) -> &'static super::json::J {
    match entry(configured) {
        Some(v) => v.get("config"),
        None => biomes::data().root.get("structures").get(configured),
    }
}

/// cla.b() — 고른 분포(true) / 삼각 분포(false: 해저 신전 ckh·저택 clk·엔드 도시 cjh)
fn linear(kind: &str) -> bool {
    !matches!(kind, "minecraft:monument" | "minecraft:mansion" | "minecraft:endcity")
}

/// cla.a(cmy, long, chx, int, int) getPotentialFeatureChunk — r 은 이어서 isFeatureChunk 가 쓴다
pub fn potential(kind: &str, sp: Spacing, seed: i64, r: &mut WRand, cx: i32, cz: i32) -> (i32, i32) {
    let (a, b) = (sp.spacing, sp.separation);
    let gx = cx.div_euclid(a);
    let gz = cz.div_euclid(a);
    r.set_large_feature_with_salt(seed, gx, gz, sp.salt);
    let (ox, oz) = if linear(kind) {
        let x = r.next_int(a - b);
        let z = r.next_int(a - b);
        (x, z)
    } else {
        let x0 = r.next_int(a - b);
        let x1 = r.next_int(a - b);
        let z0 = r.next_int(a - b);
        let z1 = r.next_int(a - b);
        ((x0 + x1) / 2, (z0 + z1) / 2)
    };
    (gx * a + ox, gz * a + oz)
}

/// 이 차원의 바이옴 원천이 가진 바이옴 (bsy.d possibleBiomes)
fn possible(src: &Source) -> Vec<i32> {
    match src {
        Source::Nether(_) => vec![8, 170, 171, 172, 173],
        // btj OverworldBiomeSource.e 목록 (정품 순서와 무관 — any 검사에만 쓴다)
        Source::Overworld(_) => biomes::data()
            .biomes
            .iter()
            .map(|b| b.id)
            .filter(|&id| !matches!(id, 8 | 9 | 40 | 41 | 42 | 43 | 127 | 170 | 171 | 172 | 173))
            .collect(),
    }
}

/// bsy.a(cla) canGenerateStructure
pub fn can_generate(src: &Source, kind: &str) -> bool {
    possible(src).into_iter().any(|id| biome_has(id, kind).is_some())
}

/// 바이옴 생성 설정의 이 종류 구조물 (설정 이름). 없으면 None
pub fn biome_has(biome: i32, kind: &str) -> Option<&'static str> {
    let b = biomes::get(biome);
    b.starts.iter().find(|s| kind_of(s) == kind).map(|s| s.as_str())
}

/// bsy.a(x,y,z,r) getBiomesWithin (블록 좌표·반지름) — 집합 차례는 쓰지 않는다
fn biomes_within(src: &mut Source, x: i32, y: i32, z: i32, r: i32) -> Vec<i32> {
    let (x0, y0, z0) = ((x - r) >> 2, (y - r) >> 2, (z - r) >> 2);
    let (x1, y1, z1) = ((x + r) >> 2, (y + r) >> 2, (z + r) >> 2);
    let mut v = Vec::new();
    for qz in z0..=z1 {
        for qx in x0..=x1 {
            for qy in y0..=y1 {
                let b = src.noise_biome(qx, qy, qz);
                if !v.contains(&b) {
                    v.push(b);
                }
            }
        }
    }
    v
}

/// 청크 (cx,cz) 의 구조물 시작 판정 결과
#[derive(Clone, Debug)]
pub struct StartAt {
    pub kind: &'static str,
    /// 설정 이름 (minecraft:village_plains …)
    pub configured: &'static str,
    pub cx: i32,
    pub cz: i32,
}

/// cfy.a(ciw,…) + cla.a(gn,cfy,bsy,csw,long,brd,bsv,int,chx,cmy,C) 의 판정 부분 (조각 생성 전).
/// 조각이 비는 구조물(저택 높이·네더 화석 자리)은 여기서 가려내지 못한다 — None 아닌 결과가 늘 유효하다고는 못 함.
pub fn start_at(src: &mut Source, seed: i64, sea: i32, kind: &'static str, cx: i32, cz: i32) -> Option<StartAt> {
    let sp = spacing_in(src, kind)?;
    // 격자 자리 먼저 (바이옴보다 싸다 — 결과는 같다)
    let mut r = WRand::new(0);
    let (px, pz) = potential(kind, sp, seed, &mut r, cx, cz);
    if px != cx || pz != cz {
        return None;
    }
    // cfy.a(gn,bsn,cfw,csw,long): 바이옴 = getNoiseBiome((cx<<2)+2, 0, (cz<<2)+2)
    let biome = src.noise_biome((cx << 2) + 2, 0, (cz << 2) + 2);
    let configured = biome_has(biome, kind)?;
    let ok = match kind {
        // cio BastionFeature / cke NetherFortressFeature — 같은 소금, 이어진 난수
        "minecraft:bastion_remnant" => r.next_int(5) >= 2,
        "minecraft:fortress" => r.next_int(5) < 2,
        // cit: chx.a(seed, x, z, 10387320) → nextFloat < probability
        "minecraft:buried_treasure" => {
            r.set_large_feature_with_salt(seed, cx, cz, 10387320);
            r.next_float() < config(configured).get("probability").f() as f32
        }
        // ckb: setLargeFeatureSeed → nextDouble < probability
        "minecraft:mineshaft" => {
            r.set_large_feature_seed(seed, cx, cz);
            r.next_double() < config(configured).get("probability").f()
        }
        // ckj: setSeed((cx>>4) ^ (cz>>4)<<4 ^ seed); nextInt(); nextInt(5)==0 · 둘레 10 청크에 마을 자리 없음
        "minecraft:pillager_outpost" => {
            let s = ((cx >> 4) ^ ((cz >> 4) << 4)) as i64 ^ seed;
            r.set_seed(s);
            r.next_i32();
            if r.next_int(5) != 0 {
                false
            } else {
                // ckj.a: 마을 설정이 없으면 「가까운 마을 없음」
                let mut near = false;
                let vs = spacing_in(src, "minecraft:village");
                'o: for x in cx - 10..=cx + 10 {
                    for z in cz - 10..=cz + 10 {
                        let Some(vs) = vs else { break 'o };
                        let (vx, vz) = potential("minecraft:village", vs, seed, &mut r, x, z);
                        if x == vx && z == vz {
                            near = true;
                            break 'o;
                        }
                    }
                }
                !near
            }
        }
        // ckh: 반지름 16 안 모두 해저 신전 가능, 29 안 모두 바다·강 분류
        "minecraft:monument" => {
            let (x, z) = (cx * 16 + 9, cz * 16 + 9);
            biomes_within(src, x, sea, z, 16).into_iter().all(|b| biome_has(b, kind).is_some())
                && biomes_within(src, x, sea, z, 29).into_iter().all(|b| {
                    let c = biomes::get(b).category.as_str();
                    c == "ocean" || c == "river"
                })
        }
        // clk: 반지름 32 안 모두 저택 가능 (조각 단계의 높이 검사는 여기 없음 — 미확인)
        "minecraft:mansion" => {
            let (x, z) = (cx * 16 + 9, cz * 16 + 9);
            biomes_within(src, x, sea, z, 32).into_iter().all(|b| biome_has(b, kind).is_some())
        }
        _ => true,
    };
    if !ok {
        return None;
    }
    Some(StartAt { kind, configured, cx, cz })
}

/// crv.a() getLocatePos — 묻힌 보물(cit.a)만 +9
pub fn locate_pos(s: &StartAt) -> (i32, i32) {
    if s.kind == "minecraft:buried_treasure" {
        ((s.cx << 4) + 9, (s.cz << 4) + 9)
    } else {
        (s.cx << 4, s.cz << 4)
    }
}

/// cla.a(brz,bsn,fx,int,boolean=false,long,cmy) — 고리마다 가장자리 격자칸만, 처음 찾은 것
pub fn locate(src: &mut Source, seed: i64, sea: i32, kind: &'static str, x: i32, z: i32, radius: i32) -> Option<(i32, i32)> {
    if !can_generate(src, kind) {
        return None;
    }
    let sp = spacing_in(src, kind)?;
    let a = sp.spacing;
    let (bx, bz) = (x >> 4, z >> 4);
    let mut r = WRand::new(0);
    for ring in 0..=radius {
        for i in -ring..=ring {
            let ei = i == -ring || i == ring;
            for j in -ring..=ring {
                let ej = j == -ring || j == ring;
                if ei || ej {
                    let (px, pz) = potential(kind, sp, seed, &mut r, bx + a * i, bz + a * j);
                    if let Some(s) = start_at(src, seed, sea, kind, px, pz) {
                        return Some(locate_pos(&s));
                    }
                }
                if ring == 0 {
                    break;
                }
            }
            if ring == 0 {
                break;
            }
        }
    }
    None
}

/// 청크의 모든 구조물 시작 (cfy.a: ko.k 요새 먼저, 그다음 바이옴 목록 차례)
pub fn starts_in(src: &mut Source, seed: i64, sea: i32, cx: i32, cz: i32) -> Vec<StartAt> {
    let mut out = Vec::new();
    // 요새(ko.k)는 chv 고리 배치 — 아직 없음 (미확인)
    let biome = src.noise_biome((cx << 2) + 2, 0, (cz << 2) + 2);
    for c in &biomes::get(biome).starts {
        let k = kind_of(c);
        if k == "minecraft:stronghold" {
            continue;
        }
        if let Some(s) = start_at(src, seed, sea, k, cx, cz) {
            out.push(s);
        }
    }
    out
}

/// chv StrongholdConfiguration (distance=32, spread=3, count=128)
#[derive(Clone, Copy, Debug)]
pub struct StrongholdConfig {
    pub distance: i32,
    pub spread: i32,
    pub count: i32,
}

/// 그 차원의 요새 고리 설정 (오버월드만 있음, 네더는 None)
pub fn stronghold_config(src: &Source) -> Option<StrongholdConfig> {
    if !matches!(src, Source::Overworld(_)) {
        return None;
    }
    let st = biomes::data().root.get("noise").get("overworld").get("structures");
    if st.has("stronghold") {
        let s = st.get("stronghold");
        Some(StrongholdConfig { distance: s.get("distance").i(), spread: s.get("spread").i(), count: s.get("count").i() })
    } else {
        Some(StrongholdConfig { distance: 32, spread: 3, count: 128 })
    }
}

/// bsy.a(x, y, z, radius, 1, pred, rand, false) findBiomeHorizontal (저수지 표집)
fn find_biome_horizontal<F: Fn(i32) -> bool>(src: &mut Source, x: i32, y: i32, z: i32, radius: i32, r: &mut WRand, pred: F) -> Option<(i32, i32)> {
    let q = radius >> 2;
    let (qx0, qy, qz0) = (x >> 2, y >> 2, z >> 2);
    let mut best = None;
    let mut found = 0i32;
    for dz in -q..=q {
        for dx in -q..=q {
            let (qx, qz) = (qx0 + dx, qz0 + dz);
            if pred(src.noise_biome(qx, qy, qz)) {
                if best.is_none() || r.next_int(found + 1) == 0 {
                    best = Some((qx << 2, qz << 2));
                }
                found += 1;
            }
        }
    }
    best
}

/// cfy.g() ChunkGenerator.generateStrongholds — 정품 1.16.5 동심원 128개 요새 청크 좌표
pub fn generate_strongholds(src: &mut Source, seed: i64) -> Vec<(i32, i32)> {
    let Some(cfg) = stronghold_config(src) else { return Vec::new() };
    if cfg.count <= 0 || cfg.distance <= 0 {
        return Vec::new();
    }
    let mut r = WRand::new(seed);
    let mut angle = r.next_double() * std::f64::consts::TAU;
    let mut ring_idx = 0;
    let mut ring_num = 0;
    let mut spread = cfg.spread.max(1);
    let mut out = Vec::with_capacity(cfg.count as usize);
    for i in 0..cfg.count {
        let d = (4 * cfg.distance + cfg.distance * ring_num * 6) as f64 + (r.next_double() - 0.5) * (cfg.distance as f64) * 2.5;
        let mut cx = (angle.cos() * d).round() as i32;
        let mut cz = (angle.sin() * d).round() as i32;
        if let Some((bx, bz)) = find_biome_horizontal(src, (cx << 4) + 8, 0, (cz << 4) + 8, 112, &mut r, |b| biome_has(b, "minecraft:stronghold").is_some()) {
            cx = bx >> 4;
            cz = bz >> 4;
        }
        out.push((cx, cz));
        angle += std::f64::consts::TAU / (spread as f64);
        ring_idx += 1;
        if ring_idx == spread {
            ring_num += 1;
            ring_idx = 0;
            spread += 2 * spread / (ring_num + 1);
            spread = spread.min(cfg.count - i).max(1);
            angle += r.next_double() * std::f64::consts::TAU;
        }
    }
    out
}

/// cfy.a(aag, cla, fx, int, boolean) 요새 가장 가까운 자리 → 블록 (cx<<4, cz<<4)
pub fn nearest_stronghold(list: &[(i32, i32)], x: i32, z: i32) -> Option<(i32, i32)> {
    let mut best: Option<((i32, i32), i64)> = None;
    for &(cx, cz) in list {
        let (bx, bz) = (cx << 4, cz << 4);
        let dx = (bx - x) as i64;
        let dz = (bz - z) as i64;
        let d2 = dx * dx + dz * dz;
        if best.map_or(true, |(_, bd)| d2 < bd) {
            best = Some(((bx, bz), d2));
        }
    }
    best.map(|(p, _)| p)
}

#[cfg(test)]
mod tests {
    use super::super::{Dim, Gen};

    #[test]
    fn locate_stronghold_overworld_and_not_nether() {
        let mut ow = Gen::new(12345, Dim::Overworld { large: false, amplified: false }, true);
        let pos = ow.locate("stronghold", 0, 0).expect("오버월드 요새 찾기 성공");
        // 첫 고리 반지름 = 4*32 ± 1.25*32 = 88..168 청크 (약 1408..2688 블록, 바이옴 보정 ±112)
        let dist = ((pos.0 as f64).hypot(pos.1 as f64)) as i32;
        assert!((1000..=3200).contains(&dist), "첫 고리 요새 거리 이상: pos={pos:?} dist={dist}");
        // 결정성 확인 (캐시 + 재호출 동일)
        assert_eq!(ow.locate("stronghold", 0, 0), Some(pos));

        let mut nether = Gen::new(12345, Dim::Nether, true);
        assert_eq!(nether.locate("stronghold", 0, 0), None, "네더에는 요새 없음");
    }

    #[test]
    fn locate_mansion_overworld_and_not_nether() {
        let mut ow = Gen::new(12345, Dim::Overworld { large: false, amplified: false }, true);
        let pos = ow.locate("mansion", 0, 0).expect("오버월드 대저택 찾기 성공");
        assert_eq!(pos.0 & 15, 0);
        assert_eq!(pos.1 & 15, 0);

        let mut nether = Gen::new(12345, Dim::Nether, true);
        assert_eq!(nether.locate("mansion", 0, 0), None, "네더에는 대저택 없음");
    }

    #[test]
    fn locate_nether_fossil_nether_and_not_overworld() {
        let mut nether = Gen::new(12345, Dim::Nether, true);
        let pos = nether.locate("nether_fossil", 0, 0).expect("네더 화석 찾기 성공");
        assert_eq!(pos.0 & 15, 0);
        assert_eq!(pos.1 & 15, 0);

        let mut ow = Gen::new(12345, Dim::Overworld { large: false, amplified: false }, true);
        assert_eq!(ow.locate("nether_fossil", 0, 0), None, "오버월드에는 네더 화석 없음");
    }

    #[test]
    fn locate_endcity_absent_in_overworld_and_nether() {
        let mut ow = Gen::new(12345, Dim::Overworld { large: false, amplified: false }, true);
        assert_eq!(ow.locate("endcity", 0, 0), None);
        let mut nether = Gen::new(12345, Dim::Nether, true);
        assert_eq!(nether.locate("endcity", 0, 0), None);
    }
}
