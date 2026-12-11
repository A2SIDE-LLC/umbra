//! 몹 생기기: 자연 스폰 (adt SpawnerAnimals.a findChunksForSpawning), 새 청크 동물 (adt.a performWorldGenSpawning),
//! 스포너 블록 (add MobSpawnerBaseLogic), 처음 나올 때 장비·크기 (ps/we/wa/wb/tv onInitialSpawn), 생겨도 되는 자리 (bR/bS).

use super::blocks::{floor, table};
use super::phys::{Aabb, DVec3};
use super::rand::JRand;
use super::{Ctx, Extra, Kind, Mob, SkeletonKind, ZombieKind};
use crate::nbt::{Compound, Tag};
use crate::server::Server;

/// pt EnumCreatureType: (상한, 평화 몹, 동물)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Type {
    Monster,
    Creature,
    /// pt.c tj 박쥐 (15)
    Ambient,
    /// pt.d tz 오징어 (5, 물)
    Water,
    /// ---- mob1165 ---- 1.16 aqo.e WATER_AMBIENT (20, 물 — 물고기). 1.16.5 서버에서만 돈다
    WaterAmbient,
}

impl Type {
    fn max(self) -> i32 {
        match self {
            Type::Monster => 70,
            Type::Creature => 10,
            Type::Ambient => 15,
            Type::Water => 5,
            Type::WaterAmbient => 20,
        }
    }
}

/// 몹 분류 (pt 의 클래스: IMob / EntityAnimal / EntityAmbientCreature / EntityWaterMob). 골렘·주민은 어디에도 안 든다
pub fn type_of(k: Kind) -> Option<Type> {
    // ---- mob1165 ---- 1.16 몹은 aqe 등록 분류 그대로 (떠돌이 상인·라마는 동물 분류지만 정품은 MISC/CREATURE — m16::N16::cat)
    if let Kind::M16(n) = k {
        use super::m16::Cat;
        return Some(match n.cat()? {
            Cat::Monster => Type::Monster,
            Cat::Creature => Type::Creature,
            Cat::WaterCreature => Type::Water,
            Cat::WaterAmbient => Type::WaterAmbient,
        });
    }
    Some(if k.animal() {
        Type::Creature
    } else if k == Kind::Bat {
        Type::Ambient
    } else if k == Kind::Squid {
        Type::Water
    } else if k.imob() {
        Type::Monster
    } else {
        return None;
    })
}

/// ady.c SpawnListEntry: (종류 — 없는 몹은 None, 무게, 최소, 최대)
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub kind: Option<Kind>,
    /// ---- isrv12 ---- 1.12 갈라진 종류: 0 그대로, 1 허스크(adb), 2 스트레이(ado), 3 좀비 주민(adu)
    pub var: u8,
    pub weight: i32,
    pub min: i32,
    pub max: i32,
}

pub(crate) const fn e(kind: Option<Kind>, weight: i32, min: i32, max: i32) -> Entry {
    Entry { kind, var: 0, weight, min, max }
}

/// ---- isrv12 ---- 1.12 변종 항목
const fn ev(kind: Kind, var: u8, weight: i32, min: i32, max: i32) -> Entry {
    Entry { kind: Some(kind), var, weight, min, max }
}

pub const VAR_HUSK: u8 = 1;
pub const VAR_STRAY: u8 = 2;
pub const VAR_ZVILLAGER: u8 = 3;

/// ---- isrv12 ---- 1.12.2 anh 생성자 괴물 목록 (좀비 95 + 좀비 주민 5 가 따로) + ano 사막(좀비·좀비 주민 지우고 19·1·허스크 80)
/// + anu 눈(스켈레톤 지우고 20·스트레이 80). 동물 목록 1.12 차이(토끼 기본 목록에서 빠짐·북극곰·라마·앵무새)는 미구현
fn monsters_1122(b: u8, v: &mut Vec<Entry>) {
    use Kind::*;
    if let Some(i) = v.iter().position(|x| x.kind == Some(Zombie) && x.weight == 100) {
        v[i].weight = 95;
        v.insert(i + 1, ev(Zombie, VAR_ZVILLAGER, 5, 1, 1));
    }
    match b {
        // ano BiomeDesert: 사막·사막 언덕 (돌연변이 130 은 바탕 2)
        2 | 17 => {
            v.retain(|x| x.kind != Some(Zombie));
            v.push(e(Some(Zombie), 19, 4, 4));
            v.push(ev(Zombie, VAR_ZVILLAGER, 1, 1, 1));
            v.push(ev(Zombie, VAR_HUSK, 80, 4, 4));
        }
        // anu BiomeSnow: 얼음 평원·얼음 산 (얼음 가시 140 은 바탕 12)
        12 | 13 => {
            v.retain(|x| x.kind != Some(Skeleton));
            v.push(e(Some(Skeleton), 20, 4, 4));
            v.push(ev(Skeleton, VAR_STRAY, 80, 4, 4));
        }
        _ => {}
    }
}

/// ---- isrv12 ---- 항목의 변종을 새 몹에 (onInitialSpawn 전에)
pub fn apply_var(m: &mut Mob, var: u8) {
    match (&mut m.x, var) {
        (Extra::Zombie { kind, .. }, VAR_HUSK) => *kind = ZombieKind::Husk,
        (Extra::Zombie { kind, .. }, VAR_ZVILLAGER) => *kind = ZombieKind::Villager,
        (Extra::Skeleton { kind, .. }, VAR_STRAY) => *kind = SkeletonKind::Stray,
        _ => {}
    }
}

/// 바이옴별 스폰 목록 (ady 생성자 + 바이옴 클래스가 지우고 더한 것). 돌연변이 바이옴(+128) 은 바탕 바이옴과 같다.
/// None 은 이 서버에 아직 없는 몹 (토끼·마녀·말·오셀롯·버섯소·가스트 …) — 무게는 그대로 남겨 뽑기 확률을 정품과 같게 한다
pub fn list(biome: u8, t: Type) -> Vec<Entry> {
    let mut v = list18(biome, t);
    // ---- mob1165 ---- 1.16.5 서버: 1.16 바이옴 표의 새 몹을 더함 (m16::add_spawns)
    if crate::flat::on() {
        super::m16::add_spawns(biome, t, &mut v);
    }
    v
}

fn list18(biome: u8, t: Type) -> Vec<Entry> {
    let b = if biome >= 128 { biome - 128 } else { biome };
    use Kind::*;
    match t {
        Type::Creature => {
            let mut v = match b {
                // 바다·사막·강·얼음 평원/산·해변·돌 해변·메사 (au.clear)
                0 | 10 | 24 | 2 | 17 | 7 | 11 | 12 | 13 | 16 | 26 | 25 | 37..=39 => vec![],
                // 버섯 섬 (ael): 버섯소만
                14 | 15 => vec![e(Some(Mooshroom), 8, 4, 8)],
                // 지옥·끝
                8 | 9 => vec![],
                // ---- 버전 사슬 ---- 1.7.10 ahu 생성자에는 토끼(1.8 ady tu 10,3,3)가 없다 — 양 12·돼지 10·닭 10·소 8
                _ if crate::ver::current() == crate::ver::SrvVer::V1_7_10 => vec![e(Some(Sheep), 12, 4, 4), e(Some(Pig), 10, 4, 4), e(Some(Chicken), 10, 4, 4), e(Some(Cow), 8, 4, 4)],
                _ => vec![e(Some(Sheep), 12, 4, 4), e(Some(Rabbit), 10, 3, 3), e(Some(Pig), 10, 4, 4), e(Some(Chicken), 10, 4, 4), e(Some(Cow), 8, 4, 4)],
            };
            match b {
                1 => v.push(e(Some(Horse), 5, 2, 6)),                             // 평원 말 (aeo)
                35 | 36 => v.push(e(Some(Horse), 1, 2, 6)),                       // 사바나 말 (aer)
                4 | 18 => v.push(e(Some(Wolf), 5, 4, 4)),                         // 숲 (aeg 종류 0)
                5 | 19 | 30..=33 => v.push(e(Some(Wolf), 8, 4, 4)),               // 타이가 (aeu)
                21..=23 => v.push(e(Some(Chicken), 10, 4, 4)),                    // 정글 (aej)
                _ => {}
            }
            // ---- isrv12b ---- 1.12.2 동물 목록 (anh·anu·ano·aog·anr·anp·aod·anv)
            if crate::ver::current().v19() && !matches!(b, 8 | 9 | 14 | 15) {
                super::m12::creatures_1122(biome, &mut v);
            }
            v
        }
        // ady 생성자: 박쥐 (10, 8, 8) — 지옥·끝은 지움
        Type::Ambient => match b {
            8 | 9 => vec![],
            _ => vec![e(Some(Bat), 10, 8, 8)],
        },
        // ady 생성자: 오징어 (10, 4, 4) — 버섯 섬·지옥·끝은 지움
        Type::Water => match b {
            8 | 9 | 14 | 15 => vec![],
            _ => vec![e(Some(Squid), 10, 4, 4)],
        },
        Type::WaterAmbient => vec![],
        Type::Monster => {
            let mut v = match b {
                14 | 15 => vec![],
                // 지옥 (aeh): 가스트 50, 좀비 피그맨 100, 마그마 큐브 1
                8 => vec![e(Some(Ghast), 50, 4, 4), e(Some(PigZombie), 100, 4, 4), e(Some(LavaSlime), 1, 4, 4)],
                // 끝 (aev): 엔더맨 10
                9 => vec![e(Some(Enderman), 10, 4, 4)],
                _ => vec![
                    e(Some(Spider), 100, 4, 4),
                    e(Some(Zombie), 100, 4, 4),
                    e(Some(Skeleton), 100, 4, 4),
                    e(Some(Creeper), 100, 4, 4),
                    e(Some(Slime), 100, 4, 4),
                    e(Some(Enderman), 10, 1, 4),
                    e(Some(Witch), 5, 1, 1),
                ],
            };
            // ---- isrv12 ----
            if crate::ver::current().v19() && !matches!(b, 8 | 9 | 14 | 15) {
                monsters_1122(b, &mut v);
            }
            match b {
                6 => v.push(e(Some(Slime), 1, 1, 1)),   // 늪 (aet)
                21 | 22 => v.push(e(Some(Ocelot), 2, 1, 1)), // 정글 오셀롯 (가장자리 아님)
                _ => {}
            }
            v
        }
    }
}

/// oa.a(Random, Collection) getRandomItem
fn pick(r: &mut JRand, v: &[Entry]) -> Option<Entry> {
    let total: i32 = v.iter().map(|e| e.weight).sum();
    if total <= 0 {
        return None;
    }
    let mut i = r.next_int_n(total);
    for e in v {
        i -= e.weight;
        if i < 0 {
            return Some(*e);
        }
    }
    None
}

// ───────── 자리 검사 ─────────

/// adm.a(adq, cj) doesBlockHaveSolidTopSurface
pub fn solid_top(c: &Ctx, x: i32, y: i32, z: i32) -> bool {
    let raw = c.block(x, y, z);
    let t = table();
    let info = t.info(raw);
    let id = raw >> 4;
    let meta = raw & 15;
    if info.mopaque && info.full {
        return true;
    }
    match id {
        53 | 67 | 108 | 109 | 114 | 128 | 134..=136 | 156 | 163 | 164 | 180 => meta & 4 != 0,
        44 | 126 | 182 => meta & 8 != 0,
        154 => true,
        78 => meta == 7,
        _ => false,
    }
}

fn normal_cube(c: &Ctx, x: i32, y: i32, z: i32) -> bool {
    table().info(c.block(x, y, z)).normal
}

/// adt.a(ps.a, adm, cj) canCreatureTypeSpawnAtLocation (ON_GROUND)
pub fn can_spawn_at(c: &Ctx, x: i32, y: i32, z: i32) -> bool {
    can_spawn_at_as(c, x, y, z, false)
}

/// adt.a(ps.a, adm, cj): water = IN_WATER (pv 등록: 오징어) — 그 자리와 아래가 액체, 위는 보통 블록 아님
pub fn can_spawn_at_as(c: &Ctx, x: i32, y: i32, z: i32, water: bool) -> bool {
    if water {
        let t = table();
        return t.info(c.block(x, y, z)).mliquid && t.info(c.block(x, y - 1, z)).mliquid && !normal_cube(c, x, y + 1, z);
    }
    if !solid_top(c, x, y - 1, z) {
        return false;
    }
    let below = c.block(x, y - 1, z) >> 4;
    let t = table();
    below != 7 && below != 166 && !normal_cube(c, x, y, z) && !t.info(c.block(x, y, z)).mliquid && !normal_cube(c, x, y + 1, z)
}

/// adm.y getCurrentMoonPhaseFactor
fn moon_factor(day_time: i64) -> f32 {
    const F: [f32; 8] = [1.0, 0.75, 0.5, 0.25, 0.0, 0.25, 0.5, 0.75];
    F[((day_time / 24000) % 8).unsigned_abs() as usize]
}

/// amy.a(long) getRandomWithSeed
fn chunk_random(world_seed: i64, x: i32, z: i32, s: i64) -> JRand {
    let v = world_seed
        .wrapping_add(x.wrapping_mul(x).wrapping_mul(4987142) as i64)
        .wrapping_add(x.wrapping_mul(5947611) as i64)
        .wrapping_add((z.wrapping_mul(z) as i64).wrapping_mul(4392871))
        .wrapping_add(z.wrapping_mul(389711) as i64)
        ^ s;
    JRand::new(v)
}

/// anw.a(pt, cj) getPossibleCreatures: 네더 괴물은 요새 조각 안이거나 (요새 상자 안 && 발밑 네더 벽돌) 이면 요새 표 (aqi.b)
/// — 블레이즈 10 (2~3), 좀비 피그맨 5, 스켈레톤 10, 마그마 큐브 3 (4마리씩)
fn list_at(hooks: &crate::dimgen::Hooks, nether: bool, gen: &dyn crate::gen::ChunkGen, c: &Ctx, biome: u8, t: Type, x: i32, y: i32, z: i32) -> Vec<Entry> {
    if nether && t == Type::Monster && (hooks.in_fortress(x, y, z) || hooks.in_fortress_bounds(x, y, z) && c.block(x, y - 1, z) >> 4 == 112) {
        use Kind::*;
        return vec![e(Some(Blaze), 10, 2, 3), e(Some(PigZombie), 5, 4, 4), e(Some(Skeleton), 10, 4, 4), e(Some(LavaSlime), 3, 4, 4)];
    }
    // aoa.a(pt, cj): 해저 신전 조각 안이면 신전 표 (aqk.b — 가디언 1, 2~4)
    if !nether && t == Type::Monster && gen.inside_monument(x, y, z) {
        return vec![e(Some(Kind::Guardian), 1, 2, 4)];
    }
    // ChunkProviderGenerate.a(pt, cj): 괴물이고 마녀 오두막 안이면 aqm.b() (마녀 1, 1~1)
    if !nether && t == Type::Monster && gen.inside_hut(x, y, z) {
        return vec![e(Some(Kind::Witch), 1, 1, 1)];
    }
    // ckj PillagerOutpostFeature.getSpecialEnemies: 약탈자 전초기지 안이면 약탈자 (1, 1~1)
    if !nether && t == Type::Monster && gen.inside_outpost(x, y, z) {
        return vec![e(Some(Kind::M16(super::m16::N16::Pillager)), 1, 1, 1)];
    }
    list(biome, t)
}

pub struct SpawnEnv {
    pub flat: bool,
    pub seed: i64,
}

/// ps.bR getCanSpawnHere (몹별 덮어쓰기 포함)
pub fn can_spawn_here(m: &mut Mob, c: &Ctx, env: &SpawnEnv) -> bool {
    let (x, y, z) = (floor(m.b.pos.x), floor(m.b.bb.min.y), floor(m.b.pos.z));
    if let Some(v) = super::nether::can_spawn_here(m, c).or_else(|| super::more2::can_spawn_here(m, c)).or_else(|| super::more::can_spawn_here(m, c)).or_else(|| super::guardian::can_spawn_here(m, c)).or_else(|| super::m12::can_spawn_here(m, c)).or_else(|| super::m16::can_spawn_here(m, c)) {
        return v;
    }
    match m.kind {
        Kind::Slime => {
            if env.flat && m.rng.next_int_n(4) != 1 {
                return false;
            }
            if c.difficulty == 0 {
                return false;
            }
            let biome = c.w.chunks.get(&(x >> 4, z >> 4)).map(|ch| ch.biome(x & 15, z & 15)).unwrap_or(1);
            let py = m.b.pos.y;
            if biome == 6 && py > 50.0 && py < 70.0 && m.rng.next_float() < 0.5 && m.rng.next_float() < moon_factor(c.day_time) && c.light(x, floor(py), z) <= m.rng.next_int_n(8) {
                return true;
            }
            m.rng.next_int_n(10) == 0 && chunk_random(env.seed, x >> 4, z >> 4, 987234911).next_int_n(10) == 0 && py < 40.0
        }
        k if k.animal() => {
            // tm.bR: 아래 잔디 && 빛(뺌 없음) > 8 && py.bR (길 무게 >= 0)
            c.block(x, y - 1, z) >> 4 == super::more::spawn_block(m.kind) && c.sky_light(x, y, z).max(c.block_light(x, y, z)) > 8 && m.path_weight(c, x, y, z) >= 0.0
        }
        _ => {
            // vv.bR: 평화 아님 && n_ (빛) && py.bR
            // ---- isrv12 ---- adb.P / ado.P: 허스크·스트레이는 + 하늘이 보여야 (amu.h(et) canSeeSky)
            let sky = !matches!(m.x, Extra::Zombie { kind: crate::mob::ZombieKind::Husk, .. } | Extra::Skeleton { kind: crate::mob::SkeletonKind::Stray, .. }) || c.can_see_sky(x, floor(m.b.pos.y), z);
            c.difficulty != 0 && valid_light(m, c, x, y, z) && m.path_weight(c, x, y, z) >= 0.0 && sky
        }
    }
}

/// vv.n_ isValidLightLevel
fn valid_light(m: &mut Mob, c: &Ctx, x: i32, y: i32, z: i32) -> bool {
    if c.sky_light(x, y, z) > m.rng.next_int_n(32) {
        return false;
    }
    // 천둥이면 하늘빛 뺌 10 으로 계산 (정품) — 천둥 상태는 아직 Ctx 에 없음 (미확인)
    c.light(x, y, z) <= m.rng.next_int_n(8)
}

/// ps.bS isNotColliding: 다른 엔티티·블록 충돌 상자·액체가 없어야
pub fn not_colliding(m: &Mob, c: &Ctx) -> bool {
    let bb = m.b.bb;
    if c.ents.iter().any(|e| e.alive && e.eid != m.eid && e.bb.intersects(&bb)) {
        return false;
    }
    // tz.bS 물 몹(오징어)과 vt.bS 가디언은 엔티티 충돌만 본다 (블록·액체 무시)
    if matches!(m.kind, Kind::Squid | Kind::Guardian) || super::m16::ignore_liquid(m.kind) {
        return true;
    }
    let mut boxes = Vec::new();
    super::blocks::colliding_boxes(c.w, &bb, &mut boxes);
    boxes.is_empty() && !super::phys::any_liquid(c.w, &bb)
}

// ───────── 처음 나올 때 ─────────

/// ok DifficultyInstance.c getClampedAdditionalDifficulty
pub fn clamped_difficulty(difficulty: u8, world_time: i64, inhabited: i64, moon: f32) -> f32 {
    let d = additional_difficulty(difficulty, world_time, inhabited, moon);
    if d < 2.0 {
        0.0
    } else if d > 4.0 {
        1.0
    } else {
        (d - 2.0) / 2.0
    }
}

/// ql.a(…) / 1.12 ul.b() getAdditionalDifficulty (자르기 전 값 — 난이도 × f)
pub fn additional_difficulty(difficulty: u8, world_time: i64, inhabited: i64, moon: f32) -> f32 {
    if difficulty == 0 {
        return 0.0;
    }
    let hard = difficulty == 3;
    let mut f = 0.75f32;
    let f1 = ((world_time as f32 - 72000.0) / 1440000.0).clamp(0.0, 1.0) * 0.25;
    f += f1;
    let mut f2 = 0.0f32;
    f2 += (inhabited as f32 / 3600000.0).clamp(0.0, 1.0) * if hard { 1.0 } else { 0.75 };
    f2 += (moon * 0.25).clamp(0.0, f1);
    if difficulty == 1 {
        f2 *= 0.5;
    }
    f += f2;
    difficulty as f32 * f
}

/// ps.a(int, int) getArmorItemForSlot
fn armor_item(slot: usize, tier: i32) -> Option<i16> {
    let base: [i16; 5] = match slot {
        4 => [298, 314, 302, 306, 310],
        3 => [299, 315, 303, 307, 311],
        2 => [300, 316, 304, 308, 312],
        1 => [301, 317, 305, 309, 313],
        _ => return None,
    };
    base.get(tier as usize).copied()
}

/// ps.a(ok) setEquipmentBasedOnDifficulty (갑옷)
pub(super) fn equip_armor(m: &mut Mob, cd: f32, difficulty: u8) {
    if m.rng.next_float() < 0.15 * cd {
        let mut i = m.rng.next_int_n(2);
        let f = if difficulty == 3 { 0.1 } else { 0.25 };
        for _ in 0..3 {
            if m.rng.next_float() < 0.095 {
                i += 1;
            }
        }
        for j in (0..=3).rev() {
            if j < 3 && m.rng.next_float() < f {
                break;
            }
            if m.equipment[j + 1].is_none() {
                if let Some(id) = armor_item(j + 1, i) {
                    m.equipment[j + 1] = Some(crate::proto::Item::new(id, 1, 0));
                }
            }
        }
    }
}

/// ps.b(ok) setEnchantmentBasedOnDifficulty (무기 0.25×cd, 갑옷 칸마다 0.5×cd)
pub(super) fn enchant_equipment(m: &mut Mob, cd: f32) {
    if let Some(ref mut weapon) = m.equipment[0] {
        if m.rng.next_float() < 0.25 * cd {
            let lvl = (5.0 + cd * m.rng.next_int_n(18) as f32) as i32;
            if let Some(list) = crate::enchant::build_list(&mut m.rng, weapon, lvl) {
                for (id, l) in list {
                    crate::enchant::add(weapon, id, l);
                }
            }
        }
    }
    for j in 0..4 {
        if let Some(ref mut armor) = m.equipment[j + 1] {
            if m.rng.next_float() < 0.5 * cd {
                let lvl = (5.0 + cd * m.rng.next_int_n(18) as f32) as i32;
                if let Some(list) = crate::enchant::build_list(&mut m.rng, armor, lvl) {
                    for (id, l) in list {
                        crate::enchant::add(armor, id, l);
                    }
                }
            }
        }
    }
}

/// pu IEntityLivingData — 자연 스폰 한 무리(adt 의 세 무리 각각, 청크 생성 동물 한 무리)가 같이 쓰는 자료.
/// 첫 몹이 만들고 다음 몹은 그대로 받는다
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Group {
    /// we.a (a 아기, b 주민) — 좀비·좀비 피그맨
    Zombie { child: bool, villager: bool },
    /// wc.b (a 물약 번호, 0 = 없음) — 거미
    Spider { effect: i32 },
    /// ---- isrv12b ---- aae.b (a = true: 다음 것부터 아기) — 북극곰
    Bear,
    /// ---- isrv12b ---- aas.b (변종) — 라마
    Llama { variant: i32 },
}

/// onInitialSpawn (ps.a(ok, pu) 와 몹별 덮어쓰기), 무리 자료 없이 (null)
pub fn initial_spawn(m: &mut Mob, world_rng: &mut JRand, difficulty: u8, cd: f32) {
    let mut g = None;
    initial_spawn_group(m, world_rng, difficulty, cd, &mut g);
}

/// we.a(ok, pu): 무리 자료가 없으면 world.rand 둘로 새로 (아기·주민), 있으면 we.a 일 때만 그 값
pub(crate) fn zombie_group(group: &mut Option<Group>, world_rng: &mut JRand) -> (bool, bool) {
    if group.is_none() {
        let child = world_rng.next_float() < 0.05;
        // ---- isrv12 ---- 1.12 adt.a(ul, vq): GroupData(아기) 하나만 굴림 — 좀비 주민은 따로 된 종류(adu, 목록 항목)
        let villager = !crate::ver::current().v19() && world_rng.next_float() < 0.05;
        *group = Some(Group::Zombie { child, villager });
    }
    match group {
        Some(Group::Zombie { child, villager }) => (*child, *villager),
        _ => (false, false),
    }
}

/// onInitialSpawn (ps.a(ok, pu) 와 몹별 덮어쓰기). 마법 부여 (setEnchantmentBasedOnDifficulty) 는 아직 없음
pub fn initial_spawn_group(m: &mut Mob, world_rng: &mut JRand, difficulty: u8, cd: f32, group: &mut Option<Group>) {
    let follow_gauss = |m: &mut Mob| {
        // ps: "Random spawn bonus" 가우스 ×0.05 (곱하기 1)
        let g = m.rng.next_gaussian() * 0.05;
        g
    };
    let nether_done = super::nether::initial_spawn(m, world_rng, difficulty, cd, group);
    let m2_done = super::more2::horse_initial_spawn(m, world_rng);
    let m12_done = !nether_done && !m2_done && super::m12::initial_spawn(m, cd, group);
    // ---- mob1165 ----
    let m16_done = !nether_done && !m2_done && !m12_done && super::m16::initial_spawn(m);
    match m.kind {
        _ if nether_done || m2_done || m12_done || m16_done => {}
        Kind::Rabbit => {
            let g = follow_gauss(m);
            m.attrs.follow *= 1.0 + g;
            // tu.a(ok,pu): RabbitType rand(6)
            if let Extra::Animal(a) = &mut m.x {
                a.color = m.rng.next_int_n(6) as u8;
            }
        }
        Kind::Ocelot => {
            let g = follow_gauss(m);
            m.attrs.follow *= 1.0 + g;
        }
        Kind::Witch => {
            let g = follow_gauss(m);
            m.attrs.follow *= 1.0 + g;
        }
        // vm.a(ok, pu): super 를 안 부른다 → 따라가는 거리 덤 없음
        Kind::CaveSpider => {}
        Kind::Villager => {
            let g = follow_gauss(m);
            m.attrs.follow *= 1.0 + g;
            // ---- fix12s-mob ---- 1.12 ady.a(ua,vs,true): g(l.r.nextInt(6)) (nitwit 포함) → dw() → dx() 거래 처음 굴림
            let v19 = crate::ver::current().v19();
            super::more::set_profession(m, world_rng.next_int_n(if v19 { 6 } else { 5 }));
            // wi.cv: 농부 어른이면 rf
            super::villager::additional_tasks(m);
            if v19 {
                crate::trade::roll_at_spawn(m);
            }
        }
        Kind::Slime | Kind::LavaSlime => {
            let mut i = m.rng.next_int_n(3);
            if i < 2 && m.rng.next_float() < 0.5 * cd {
                i += 1;
            }
            m.set_slime_size(1 << i);
            let g = follow_gauss(m);
            m.attrs.follow *= 1.0 + g;
        }
        Kind::Zombie => {
            // ---- 1.12 ---- adu.a(ql, ...) onInitialSpawn: setProfession(world.rand.nextInt(6)) 를 super 보다 먼저
            if crate::v1122::item::on() {
                if let Extra::Zombie { kind: ZombieKind::Villager, profession, .. } = &mut m.x {
                    *profession = world_rng.next_int_n(6);
                }
            }
            let g = follow_gauss(m);
            m.can_pick_up = m.rng.next_float() < 0.55 * cd;
            let (child, villager) = zombie_group(group, world_rng);
            if let Extra::Zombie { child: c, kind, .. } = &mut m.x {
                *c = child;
                // 1.12 좀비 주민·허스크는 목록 항목(apply_var)이 이미 정함
                if villager && *kind == ZombieKind::Plain {
                    *kind = ZombieKind::Villager;
                }
            }
            if child {
                m.attrs.speed *= 1.5;
                m.refresh_size();
                chicken_jockey(m, world_rng, difficulty, cd);
            }
            m.nav.flags.break_doors = m.rng.next_float() < cd * 0.1;
            equip_armor(m, cd, difficulty);
            // we.a(ok): 무기
            if m.rng.next_float() < if difficulty == 3 { 0.05 } else { 0.01 } {
                let i = m.rng.next_int_n(3);
                m.equipment[0] = Some(crate::proto::Item::new(if i == 0 { 267 } else { 256 }, 1, 0));
            }
            enchant_equipment(m, cd);
            // 할로윈 호박은 날짜 의존 — 생략
            let add = m.rng.next_double() * 0.05f32 as f64;
            let mut follow = m.attrs.follow + add;
            let d0 = m.rng.next_double() * 1.5 * cd as f64;
            follow *= 1.0 + g;
            if d0 > 1.0 {
                follow *= 1.0 + d0;
            }
            m.attrs.follow = follow;
            if m.rng.next_float() < cd * 0.05 {
                // Leader zombie bonus (zombie.spawnReinforcements, 연산 0)
                m.reinforce += m.rng.next_double() * 0.25 + 0.5;
                let hp = m.rng.next_double() * 3.0 + 1.0;
                m.attrs.max_health *= 1.0 + hp;
                m.health = m.attrs.max_health as f32;
                m.nav.flags.break_doors = true;
            }
        }
        Kind::Skeleton => {
            let g = follow_gauss(m);
            m.attrs.follow *= 1.0 + g;
            equip_armor(m, cd, difficulty);
            m.equipment[0] = Some(crate::proto::Item::new(261, 1, 0));
            enchant_equipment(m, cd);
            m.can_pick_up = m.rng.next_float() < 0.55 * cd;
        }
        Kind::Spider => {
            let g = follow_gauss(m);
            m.attrs.follow *= 1.0 + g;
            // wc.a(ok, pu): 1/100 스켈레톤 기수 — 같은 자리·방향, 스켈레톤 onInitialSpawn 도 world.rand 를 이어 쓴다
            if world_rng.next_int_n(100) == 0 {
                // new wa(world) 의 엔티티 난수는 world.rand 와 따로 — 거미 UUID 에서 씨앗을 얻어 world.rand 를 안 건드린다
                let seed = (m.uuid as i64) ^ ((m.uuid >> 64) as i64) ^ 0x5B_E1E7;
                let (x, y, z, yaw) = (m.b.pos.x, m.b.pos.y, m.b.pos.z, m.yaw);
                let mut s = Mob::new(Kind::Skeleton, x, y, z, seed);
                s.place(x, y, z, yaw, 0.0);
                initial_spawn(&mut s, world_rng, difficulty, cd);
                m.pending_rider = Some(Box::new(s));
            }
            // 무리 자료(pu)가 없으면 new wc.b(): 어려움이고 rand < 0.1 × 지역 난이도면 물약 하나 (영원히).
            // 자연 스폰 무리는 첫 거미의 wc.b 를 같이 쓴다 (adt.a 의 pu)
            if group.is_none() {
                let mut effect = 0;
                if difficulty == 3 && world_rng.next_float() < 0.1 * cd {
                    effect = match world_rng.next_int_n(5) {
                        0 | 1 => 1,
                        2 => 5,
                        3 => 10,
                        _ => 14,
                    };
                }
                *group = Some(Group::Spider { effect });
            }
            if let Some(Group::Spider { effect }) = *group {
                if effect > 0 {
                    super::effects::add(m, crate::potion::Effect { id: effect, amp: 0, dur: i32::MAX, ambient: false, particles: true });
                }
            }
        }
        Kind::Sheep => {
            let g = follow_gauss(m);
            m.attrs.follow *= 1.0 + g;
            // tv.a(Random) getRandomSheepColor
            let i = world_rng.next_int_n(100);
            let color = if i < 5 {
                15
            } else if i < 10 {
                7
            } else if i < 15 {
                8
            } else if i < 18 {
                12
            } else if world_rng.next_int_n(500) == 0 {
                6
            } else {
                0
            };
            if let Extra::Animal(a) = &mut m.x {
                a.color = color;
            }
        }
        _ => {
            let g = follow_gauss(m);
            m.attrs.follow *= 1.0 + g;
        }
    }
    super::ai::combat_task(m);
    m.meta_dirty = true;
}

/// we.a(ok, pu) 아기 좀비(좀비 피그맨도 — vw 는 we 를 잇는다): world.rand < 0.05 면 둘레 닭에 (없으면 그만),
/// 아니면 world.rand < 0.05 면 새 닭 (좀비 자리·방향, 닭 onInitialSpawn(무리 자료 없음) 도 world.rand 를 이어 쓴다)
pub(crate) fn chicken_jockey(m: &mut Mob, world_rng: &mut JRand, difficulty: u8, cd: f32) {
    if world_rng.next_float() < 0.05 {
        m.pending_mount = Some(super::PendingMount::Nearby);
    } else if world_rng.next_float() < 0.05 {
        // new tn(world) 의 엔티티 난수는 world.rand 와 따로 — 좀비 UUID 에서 씨앗
        let seed = (m.uuid as i64) ^ ((m.uuid >> 64) as i64) ^ 0xC41C_E4;
        let (x, y, z, yaw) = (m.b.pos.x, m.b.pos.y, m.b.pos.z, m.yaw);
        let mut c = Mob::new(Kind::Chicken, x, y, z, seed);
        c.place(x, y, z, yaw, 0.0);
        initial_spawn(&mut c, world_rng, difficulty, cd);
        m.pending_mount = Some(super::PendingMount::New(Box::new(c)));
    }
}

/// 서버에서 부르는 처음 스폰 (명령·스포너·자연 스폰 공통)
pub fn on_initial_spawn(srv: &mut Server, m: &mut Mob) {
    super::nether::set_dim(srv.world.dim);
    let difficulty = srv.level.difficulty();
    let cd = local_difficulty(srv, m.b.pos.x, m.b.pos.z);
    let mut wr = JRand::new(srv.mobs.rng().next_long());
    initial_spawn(m, &mut wr, difficulty, cd);
    super::more2::after_initial_spawn(srv, m);
    // ---- raid1165 ---- bdr/bhc finalizeSpawn: 순찰 대장 6%·canJoinRaid
    super::raid::initial_spawn(m, false, super::raid::in_event());
}

/// ---- isrv12 ---- 그 자리 getAdditionalDifficulty (amu.D(et).b())
pub fn local_additional(srv: &Server, x: f64, z: f64) -> f32 {
    let (cx, cz) = ((x.floor() as i32) >> 4, (z.floor() as i32) >> 4);
    let inhabited = srv.world.chunks.get(&(cx, cz)).map(|c| c.extra.int("InhabitedTime")).unwrap_or(0);
    additional_difficulty(srv.level.difficulty(), srv.world.time, inhabited, moon_factor(srv.level.day_time()))
}

fn local_difficulty(srv: &Server, x: f64, z: f64) -> f32 {
    let (cx, cz) = ((x.floor() as i32) >> 4, (z.floor() as i32) >> 4);
    let inhabited = srv.world.chunks.get(&(cx, cz)).map(|c| c.extra.int("InhabitedTime")).unwrap_or(0);
    clamped_difficulty(srv.level.difficulty(), srv.world.time, inhabited, moon_factor(srv.level.day_time()))
}

// ───────── 서버 틱 ─────────

pub fn tick_spawning(srv: &mut Server) {
    let ents = super::living::snapshot(srv);
    if !srv.mobs.no_natural && srv.level.rule_bool("doMobSpawning") {
        let animals = srv.world.time % 400 == 0;
        // MinecraftServer.a(oj) → adm.a(F, G): 하드코어면 (참, 참), 싱글(통합)이면 (난이도 ≠ 평화, 참), 전용이면 (spawn-monsters, spawn-animals)
        let (hostile, peaceful) = if srv.level.data.boolean("hardcore") {
            (true, true)
        } else if !srv.props.dedicated {
            (srv.level.difficulty() != 0, true)
        } else {
            (srv.props.spawn_monsters, srv.props.spawn_animals)
        };
        natural(srv, &ents, hostile, peaceful, animals);
        // ---- mob1165 ---- ServerChunkCache.tickChunks → tickCustomSpawners: chu 팬텀 · bfq 떠돌이 상인 (1.16.5 서버만)
        super::m16::phantom_spawner(srv, hostile);
        super::trader_spawn::tick(srv);
    }
    chunk_animals(srv);
    spawners(srv);
}

fn count(srv: &Server, t: Type) -> i32 {
    srv.mobs.list.iter().filter(|m| !m.removed && type_of(m.kind) == Some(t)).count() as i32
}

/// adt.a findChunksForSpawning
fn natural(srv: &mut Server, ents: &[super::Ent], hostile: bool, peaceful: bool, animals: bool) {
    if !hostile && !peaceful {
        return;
    }
    let mut eligible: Vec<(i32, i32)> = Vec::new();
    let mut seen = crate::fasthash::FxHashSet::default(); // ---- isrvscale ---- 중복 거르기만 (순서는 Vec);
    let mut total = 0;
    for p in &srv.players {
        if !p.joined || p.spectator() {
            continue;
        }
        let (pcx, pcz) = ((p.x / 16.0).floor() as i32, (p.z / 16.0).floor() as i32);
        for dx in -8..=8 {
            for dz in -8..=8 {
                let border = dx == -8 || dx == 8 || dz == -8 || dz == 8;
                let k = (pcx + dx, pcz + dz);
                // 정품: 이미 본 청크면 (테두리로 먼저 봤어도) 다시 넣지 않는다
                // (---- isrvscale ---- 예전엔 여기서 eligible 을 선형으로 훑었다 — 하는 일 없는 갈래라 지웠다, 100명이면 틱당 수백만 비교)
                if seen.insert(k) {
                    total += 1;
                    if !border {
                        eligible.push(k);
                    }
                }
            }
        }
    }
    if eligible.is_empty() {
        return;
    }
    let hooks = srv.dims.here.hooks.clone();
    let nether = srv.world.dim == -1;
    let spawn = srv.level.spawn();
    let env = SpawnEnv { flat: srv.level.generator().eq_ignore_ascii_case("flat"), seed: srv.level.seed() };
    let mut rng = srv.mobs.rng.take().unwrap_or_else(|| JRand::new(crate::level::now_ms()));
    let mut new: Vec<Mob> = Vec::new();
    // ---- isrvscale ---- 엔티티 사본(ents + 이번에 만든 몹)을 청크마다 통째로 복사하지 않고, 새 몹이 생길 때만 뒤에 붙인다 (내용은 같다)
    let mut all: Vec<super::Ent> = ents.to_vec();
    // adm.a(x,y,z,24) 의 플레이어만 — 새로 만든 몹은 플레이어가 아니므로 이 틱 동안 바뀌지 않는다
    let players: Vec<DVec3> = ents.iter().filter(|e| e.player && e.alive).map(|e| e.pos).collect();
    for t in [Type::Monster, Type::Creature, Type::Ambient, Type::Water, Type::WaterAmbient] {
        let ok = match t {
            Type::Monster => hostile,
            Type::Creature => peaceful && animals,
            Type::Ambient | Type::Water => peaceful,
            // ---- mob1165 ---- 1.16.5 서버에서만
            Type::WaterAmbient => peaceful && crate::flat::on(),
        };
        if !ok {
            continue;
        }
        let have = count(srv, t) + new.iter().filter(|m| type_of(m.kind) == Some(t)).count() as i32;
        if have > t.max() * total / 289 {
            continue;
        }
        'chunks: for &(cx, cz) in &eligible {
            let Some(ch) = srv.world.chunks.get(&(cx, cz)) else { continue };
            // adt.a(adm, int, int) getRandomChunkPosition
            let x = cx * 16 + rng.next_int_n(16);
            let z = cz * 16 + rng.next_int_n(16);
            let h = ch.height[(((z & 15) << 4) | (x & 15)) as usize];
            let k = (h + 1 + 15) / 16 * 16;
            let top = ch.sections.iter().rposition(|s| s.is_some()).map(|i| i as i32 * 16).unwrap_or(0);
            let y = rng.next_int_n(if k > 0 { k } else { top + 16 - 1 });
            if all.len() != ents.len() + new.len() {
                let have = all.len() - ents.len();
                all.extend(new[have..].iter().map(|m| m.ent()));
            }
            let c = super::living::ctx(srv, &all);
            if normal_cube(&c, x, y, z) {
                continue;
            }
            let mut n = 0;
            for _ in 0..3 {
                // adt.a: 무리마다 pu = null 에서 시작해 몹마다 onInitialSpawn 의 결과를 이어 받는다
                let mut group: Option<Group> = None;
                let (mut px, py, mut pz) = (x, y, z);
                let mut entry: Option<Entry> = None;
                for _ in 0..4 {
                    px += rng.next_int_n(6) - rng.next_int_n(6);
                    let _ = rng.next_int_n(1) - rng.next_int_n(1);
                    pz += rng.next_int_n(6) - rng.next_int_n(6);
                    let (fx, fz) = (px as f32 + 0.5, pz as f32 + 0.5);
                    let near_player = players.iter().any(|&p| super::dist_sq(p, DVec3::new(fx as f64, py as f64, fz as f64)) < 576.0);
                    let (sx, sy, sz) = (spawn.0 as f64 - fx as f64, spawn.1 as f64 - py as f64, spawn.2 as f64 - fz as f64);
                    if near_player || sx * sx + sy * sy + sz * sz < 576.0 {
                        continue;
                    }
                    let biome = c.w.chunks.get(&(px >> 4, pz >> 4)).map(|ch| ch.biome(px & 15, pz & 15));
                    let Some(biome) = biome else { continue };
                    if entry.is_none() {
                        entry = pick(&mut rng, &list_at(&hooks, nether, &*srv.world.gen, &c, biome, t, px, py, pz));
                        if entry.is_none() {
                            break;
                        }
                    }
                    let en = entry.unwrap();
                    // adm.a(pt, ady.c, cj) canCreatureTypeSpawnHere: 그 자리 바이옴 목록에 들어 있어야
                    let here = list_at(&hooks, nether, &*srv.world.gen, &c, biome, t, px, py, pz);
                    if !here.iter().any(|h| h.kind == en.kind && h.var == en.var && h.weight == en.weight && h.min == en.min && h.max == en.max) || !can_spawn_at_as(&c, px, py, pz, matches!(en.kind, Some(Kind::Squid | Kind::Guardian)) || en.kind.is_some_and(super::m16::in_water_spawn)) {
                        continue;
                    }
                    let Some(kind) = en.kind else { continue };
                    let mut m = Mob::new(kind, fx as f64, py as f64, fz as f64, rng.next_long());
                    apply_var(&mut m, en.var);
                    let yaw = rng.next_float() * 360.0;
                    m.place(fx as f64, py as f64, fz as f64, yaw, 0.0);
                    if can_spawn_here(&mut m, &c, &env) && not_colliding(&m, &c) {
                        let cd = clamped_difficulty(c.difficulty, srv.world.time, ch.extra.int("InhabitedTime"), moon_factor(c.day_time));
                        initial_spawn_group(&mut m, &mut rng, c.difficulty, cd, &mut group);
                        if not_colliding(&m, &c) {
                            n += 1;
                            new.push(m);
                        }
                        // ps.bV getMaxSpawnedInChunk (4)
                        if n >= 4 {
                            continue 'chunks;
                        }
                    }
                }
            }
        }
    }
    srv.mobs.rng = Some(rng);
    for m in new {
        srv.mobs.stats.spawned_natural += 1;
        super::add(srv, m);
    }
}

/// 새 청크 동물 (adt.a(adm, ady, x, z, 16, 16, Random) performWorldGenSpawning — aoa ChunkProviderGenerate.populate 끝에서)
fn chunk_animals(srv: &mut Server) {
    if srv.mobs.fresh.is_empty() {
        return;
    }
    let populates = srv.world.gen.populates();
    let ready: Vec<(i32, i32)> = srv.mobs.fresh.iter().filter(|k| srv.world.chunks.get(k).is_some_and(|c| c.populated)).copied().collect();
    if !populates {
        // 꾸미지 않는 생성기 (평지·임시): 정품 평지(ChunkProviderFlat)도 동물을 뿌리지 않는다
        srv.mobs.fresh.clear();
        return;
    }
    for (cx, cz) in ready {
        srv.mobs.fresh.remove(&(cx, cz));
        // 정품은 꾸미기에 쓴 Random 을 그대로 이어 쓴다 — 그 상태는 생성기 레인 안에 있어 여기선 청크 좌표로 씨앗을 만든다 (미확인 차이)
        let mut r = chunk_random(srv.level.seed(), cx, cz, 0x5EED_A11);
        // 정품: 꾸미기 묶음 (cx,cz) 의 +8 칸 기준 16×16 (이웃 청크에 걸침)
        let (bx, bz) = (cx * 16 + 8, cz * 16 + 8);
        let biome = srv.world.chunks.get(&((bx + 8) >> 4, (bz + 8) >> 4)).map(|c| c.biome((bx + 8) & 15, (bz + 8) & 15)).unwrap_or(1);
        let lst = list(biome, Type::Creature);
        if lst.is_empty() {
            continue;
        }
        let mut new = Vec::new();
        let ents = super::living::snapshot(srv);
        // ady.g getSpawningChance 0.1
        while r.next_float() < 0.1 {
            let Some(en) = pick(&mut r, &lst) else { break };
            let n = en.min + r.next_int_n(1 + en.max - en.min);
            let mut x = bx + r.next_int_n(16);
            let mut z = bz + r.next_int_n(16);
            let (x0, z0) = (x, z);
            for _ in 0..n {
                let mut done = false;
                for _ in 0..4 {
                    if done {
                        break;
                    }
                    let y = top_solid_or_liquid(&srv.world, x, z);
                    let c = super::living::ctx(srv, &ents);
                    if can_spawn_at(&c, x, y, z) {
                        if let Some(kind) = en.kind {
                            let mut m = Mob::new(kind, x as f64 + 0.5, y as f64, z as f64 + 0.5, r.next_long());
                            let yaw = r.next_float() * 360.0;
                            m.place(x as f64 + 0.5, y as f64, z as f64 + 0.5, yaw, 0.0);
                            let cd = clamped_difficulty(c.difficulty, srv.world.time, 0, moon_factor(c.day_time));
                            initial_spawn(&mut m, &mut r, c.difficulty, cd);
                            new.push(m);
                        }
                        done = true;
                    }
                    x += r.next_int_n(5) - r.next_int_n(5);
                    z += r.next_int_n(5) - r.next_int_n(5);
                    while x < bx || x >= bx + 16 || z < bz || z >= bz + 16 {
                        x = x0 + r.next_int_n(5) - r.next_int_n(5);
                        z = z0 + r.next_int_n(5) - r.next_int_n(5);
                    }
                }
            }
        }
        for m in new {
            srv.mobs.stats.spawned_chunk += 1;
            super::add(srv, m);
        }
    }
}

/// adm.r(cj) getTopSolidOrLiquidBlock
fn top_solid_or_liquid(w: &crate::world::World, x: i32, z: i32) -> i32 {
    let Some(ch) = w.chunks.get(&(x >> 4, z >> 4)) else { return 0 };
    let top = ch.sections.iter().rposition(|s| s.is_some()).map(|i| i as i32 * 16).unwrap_or(0);
    let t = table();
    let mut y = top + 16;
    while y >= 0 {
        let below = w.get(x, y - 1, z);
        let info = t.info(below);
        // 재질 blocksMovement && 잎 아님 (잎 재질 = 18/161)
        let id = below >> 4;
        if info.mblocks && id != 18 && id != 161 {
            break;
        }
        y -= 1;
    }
    y
}

// ───────── 스포너 블록 ─────────

/// add MobSpawnerBaseLogic.c updateSpawner (TileEntities 의 MobSpawner 를 청크 NBT 에서 바로 읽고 쓴다)
fn spawners(srv: &mut Server) {
    let mut found: Vec<((i32, i32), usize, i32, i32, i32)> = Vec::new();
    for (k, c) in srv.world.chunks.iter() {
        for (idx, t) in c.extra.list("TileEntities").iter().enumerate() {
            let Some(t) = t.compound() else { continue };
            if t.str("id") == "MobSpawner" {
                found.push((*k, idx, t.int("x") as i32, t.int("y") as i32, t.int("z") as i32));
            }
        }
    }
    for (k, idx, x, y, z) in found {
        if srv.world.get(x, y, z) >> 4 != 52 {
            continue;
        }
        let Some(t) = srv.world.chunks.get(&k).and_then(|c| c.extra.list("TileEntities").get(idx)).and_then(|t| t.compound()).cloned() else { continue };
        let Some(delay) = spawner_logic(srv, &t, x, y, z) else { continue };
        if let Some(Tag::List(_, v)) = srv.world.chunks.get_mut(&k).map(|c| c.extra.get_mut("TileEntities")).flatten() {
            if let Some(Tag::Compound(tc)) = v.get_mut(idx) {
                tc.set("Delay", Tag::Short(delay as i16));
            }
        }
    }
}

/// aed MobSpawnerBaseLogic.c() updateSpawner — 블록(ali)과 스포너 수레(vd: 자리 = floor(수레 위치)) 가 같이 쓴다.
/// 플레이어가 범위 안이 아니면 None (Delay 그대로), 아니면 새 Delay
pub fn spawner_logic(srv: &mut Server, t: &Compound, x: i32, y: i32, z: i32) -> Option<i32> {
    {
        let get = |n: &str, d: i64| if t.has(n) { t.int(n) } else { d };
        // aed.f: EntityId 가 없으면 생성자 기본값 "Pig"
        let name = if t.has("EntityId") { t.str("EntityId").to_string() } else { "Pig".to_string() };
        let mut delay = get("Delay", 20) as i32;
        let min_d = get("MinSpawnDelay", 200) as i32;
        let max_d = get("MaxSpawnDelay", 800) as i32;
        let count_n = get("SpawnCount", 4) as i32;
        let max_near = get("MaxNearbyEntities", 6) as i32;
        let range_p = get("RequiredPlayerRange", 16) as f64;
        let range_s = get("SpawnRange", 4) as i32;
        let (cx, cy, cz) = (x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5);
        // isActivated: 관전 아닌 플레이어가 범위 안
        let active = srv.players.iter().any(|p| p.joined && !p.spectator() && {
            let (dx, dy, dz) = (p.x - cx, p.y - cy, p.z - cz);
            dx * dx + dy * dy + dz * dz < range_p * range_p
        });
        if !active {
            return None;
        }
        let mut rng = srv.mobs.rng.take().unwrap_or_else(|| JRand::new(crate::level::now_ms()));
        let reset = |rng: &mut JRand| if max_d <= min_d { min_d } else { min_d + rng.next_int_n(max_d - min_d) };
        let mut new = Vec::new();
        if delay == -1 {
            delay = reset(&mut rng);
        }
        if delay > 0 {
            delay -= 1;
        } else if let Some(kind) = Kind::from_save_id(&name) {
            let mut spawned = false;
            let ents = super::living::snapshot(srv);
            let area = Aabb::new(x as f64, y as f64, z as f64, x as f64 + 1.0, y as f64 + 1.0, z as f64 + 1.0).grow(range_s as f64, range_s as f64, range_s as f64);
            let mut stop = false;
            for _ in 0..count_n {
                let near = srv.mobs.list.iter().filter(|m| !m.removed && m.kind == kind && m.b.bb.intersects(&area)).count() + new.iter().filter(|m: &&Mob| m.b.bb.intersects(&area)).count();
                if near as i32 >= max_near {
                    delay = reset(&mut rng);
                    stop = true;
                    break;
                }
                let px = x as f64 + (rng.next_double() - rng.next_double()) * range_s as f64 + 0.5;
                let py = (y + rng.next_int_n(3) - 1) as f64;
                let pz = z as f64 + (rng.next_double() - rng.next_double()) * range_s as f64 + 0.5;
                let mut m = Mob::new(kind, px, py, pz, rng.next_long());
                let yaw = rng.next_float() * 360.0;
                m.place(px, py, pz, yaw, 0.0);
                let mut all = ents.clone();
                all.extend(new.iter().map(|m: &Mob| m.ent()));
                let c = super::living::ctx(srv, &all);
                let env = SpawnEnv { flat: srv.level.generator().eq_ignore_ascii_case("flat"), seed: srv.level.seed() };
                if can_spawn_here(&mut m, &c, &env) && not_colliding(&m, &c) {
                    let cd = clamped_difficulty(c.difficulty, srv.world.time, 0, moon_factor(c.day_time));
                    initial_spawn(&mut m, &mut rng, c.difficulty, cd);
                    new.push(m);
                    spawned = true;
                }
            }
            if !stop && spawned {
                delay = reset(&mut rng);
            }
            // 2004 (스포너 연기) 효과
            if spawned {
                let mut o = crate::proto::Out::id(0x28);
                o.i32(2004).pos(x, y, z).i32(0).bool(false);
                super::broadcast_near(srv, cx, cz, &o);
            }
        }
        srv.mobs.rng = Some(rng);
        for m in new {
            srv.mobs.stats.spawned_spawner += 1;
            super::add(srv, m);
        }
        Some(delay)
    }
}

#[cfg(test)]
mod jockey_tests {
    use super::*;

    /// we.a(ok, pu): 아기(world.rand < 0.05) 면 world.rand < 0.05 → 둘레 닭, 아니면 < 0.05 → 새 닭 (그 닭 onInitialSpawn 도 같은 world.rand)
    #[test]
    fn baby_zombie_chicken_jockey_rolls() {
        let (mut near, mut new, mut babies) = (0, 0, 0);
        for k in 0..20000i64 {
            let mut m = Mob::new(Kind::Zombie, 0.5, 4.0, 0.5, k);
            let mut wr = JRand::new(k);
            initial_spawn(&mut m, &mut wr, 2, 0.5);
            if !m.child() {
                assert!(m.pending_mount.is_none());
                continue;
            }
            babies += 1;
            // 정품 순서를 따로 굴려 맞춘다: 좀비 엔티티 난수 다음 world.rand 두 개(아기·주민), 그 다음 닭 둘
            let mut probe = JRand::new(k);
            let (_child, _vil) = (probe.next_float(), probe.next_float());
            let a = probe.next_float();
            match &m.pending_mount {
                Some(super::super::PendingMount::Nearby) => {
                    assert!(a < 0.05);
                    near += 1;
                }
                Some(super::super::PendingMount::New(c)) => {
                    assert!(a >= 0.05 && probe.next_float() < 0.05);
                    assert_eq!(c.kind, Kind::Chicken);
                    assert_eq!((c.b.pos.x, c.b.pos.y, c.b.pos.z), (0.5, 4.0, 0.5));
                    new += 1;
                }
                None => assert!(a >= 0.05),
            }
        }
        assert!(babies > 700 && near > 20 && new > 20, "아기 {babies} 둘레 {near} 새 {new}");
    }

    /// we.a(ow, float): 어려움 + rand < spawnReinforcements 면 7~40 칸 떨어진 어두운 자리에 새 좀비 (대상 = 때린 사람), 양쪽 −0.05.
    /// 쉬움이면 굴리지도 않는다
    #[test]
    fn zombie_reinforcements_on_hard() {
        for (diff, want) in [(3u8, true), (2, false)] {
            let mut srv = crate::server::test_server(&format!("reinforce{diff}"), diff);
            srv.level.set_time(18000, 18000);
            let (conn, rx) = crate::conn::Conn::test();
            std::mem::forget(rx);
            let mut p = crate::player::Player::new(1, "p1".into(), 1, conn);
            p.joined = true;
            p.x = 0.5;
            p.y = 4.0;
            p.z = 2.5;
            srv.players.push(p);
            let mut z = Mob::new(Kind::Zombie, 0.5, 4.0, 0.5, 11);
            z.place(0.5, 4.0, 0.5, 0.0, 0.0);
            z.reinforce = 1.0;
            let ze = super::super::add(&mut srv, z);
            let before = srv.mobs.list.len();
            super::super::living::hurt_mob(&mut srv, ze, 1.0, super::super::living::Source::Player { eid: 1 }, None, None);
            let me = srv.mobs.list.iter().find(|m| m.eid == ze).unwrap();
            if want {
                assert_eq!(srv.mobs.list.len(), before + 1, "지원군 하나");
                let n = srv.mobs.list.last().unwrap();
                assert_eq!(n.kind, Kind::Zombie);
                assert_eq!(n.attack_target, Some(1));
                let d = ((n.b.pos.x - 0.5).abs().max((n.b.pos.z - 0.5).abs())).max((n.b.pos.y - 4.0).abs());
                assert!(d >= 7.0 - 1e-9 && d <= 40.5, "거리 {d}");
                assert!((me.reinforce - 0.95).abs() < 1e-9);
                assert!(n.reinforce < 0.1 - 0.05 + 1e-9);
            } else {
                assert_eq!(srv.mobs.list.len(), before);
                assert_eq!(me.reinforce, 1.0);
            }
        }
    }

    /// add(): 새 닭은 먼저 들어가고 좀비가 탄다, 기수 닭은 IsChickenJockey·알 없음
    #[test]
    fn jockey_mounts_on_add() {
        let mut srv = crate::server::test_server("chick-jockey", 2);
        let mut z = Mob::new(Kind::Zombie, 0.5, 4.0, 0.5, 1);
        if let Extra::Zombie { child, .. } = &mut z.x {
            *child = true;
        }
        let c = Mob::new(Kind::Chicken, 0.5, 4.0, 0.5, 2);
        z.pending_mount = Some(super::super::PendingMount::New(Box::new(c)));
        let ze = super::super::add(&mut srv, z);
        let zm = srv.mobs.list.iter().find(|m| m.eid == ze).unwrap();
        let ce = zm.riding.expect("탐");
        let ci = srv.mobs.list.iter().position(|m| m.eid == ce).unwrap();
        let zi = srv.mobs.list.iter().position(|m| m.eid == ze).unwrap();
        assert!(ci < zi, "닭이 먼저");
        assert!(matches!(&srv.mobs.list[ci].x, Extra::Animal(a) if a.jockey));
        // 둘레 닭: 이미 탄 쪽이 있는 닭은 고르지 않는다
        let mut z2 = Mob::new(Kind::Zombie, 1.5, 4.0, 0.5, 3);
        z2.place(1.5, 4.0, 0.5, 0.0, 0.0);
        z2.pending_mount = Some(super::super::PendingMount::Nearby);
        let z2e = super::super::add(&mut srv, z2);
        assert_eq!(srv.mobs.list.iter().find(|m| m.eid == z2e).unwrap().riding, None, "빈 닭 없음");
        let mut free = Mob::new(Kind::Chicken, 3.5, 4.0, 3.5, 4);
        free.place(3.5, 4.0, 3.5, 0.0, 0.0);
        let fe = super::super::add(&mut srv, free);
        let mut z3 = Mob::new(Kind::Zombie, 1.5, 4.0, 0.5, 5);
        z3.place(1.5, 4.0, 0.5, 0.0, 0.0);
        z3.pending_mount = Some(super::super::PendingMount::Nearby);
        let z3e = super::super::add(&mut srv, z3);
        assert_eq!(srv.mobs.list.iter().find(|m| m.eid == z3e).unwrap().riding, Some(fe));
    }

    /// wc.a(ok, pu): world.rand.nextInt(100) == 0 이면 스켈레톤 기수, 어려움이면 0.1×지역난이도 확률로 물약 하나
    #[test]
    fn spider_jockey_and_hard_effect() {
        let mut found = false;
        for k in 0..2000i64 {
            let mut probe = JRand::new(k);
            if probe.next_int_n(100) != 0 {
                continue;
            }
            let mut m = Mob::new(Kind::Spider, 0.5, 4.0, 0.5, 9);
            let mut wr = JRand::new(k);
            initial_spawn(&mut m, &mut wr, 2, 0.5);
            let r = m.pending_rider.as_ref().expect("기수");
            assert_eq!(r.kind, Kind::Skeleton);
            assert_eq!((r.b.pos.x, r.b.pos.y, r.b.pos.z), (0.5, 4.0, 0.5));
            // 스켈레톤 onInitialSpawn: 활
            assert_eq!(r.equipment[0].as_ref().map(|i| i.id), Some(261));
            found = true;
            break;
        }
        assert!(found);
        // 동굴 거미(vm)는 super 를 안 불러 기수·물약 없음
        let mut c = Mob::new(Kind::CaveSpider, 0.5, 4.0, 0.5, 9);
        initial_spawn(&mut c, &mut JRand::new(0), 3, 1.5);
        assert!(c.pending_rider.is_none() && c.effects.is_empty());
        // 어려움·지역난이도 1.0: 0.1 확률 — 씨앗 몇 개 중에 효과가 붙는 것이 있고, 1·5·10·14 만
        let mut ids = std::collections::BTreeSet::new();
        for k in 0..500i64 {
            let mut m = Mob::new(Kind::Spider, 0.5, 4.0, 0.5, 9);
            initial_spawn(&mut m, &mut JRand::new(k), 3, 1.0);
            ids.extend(m.effects.keys().copied());
            assert!(m.effects.values().all(|e| e.dur == i32::MAX && e.amp == 0));
            // 보통 난이도는 물약 없음
            let mut n = Mob::new(Kind::Spider, 0.5, 4.0, 0.5, 9);
            initial_spawn(&mut n, &mut JRand::new(k), 2, 1.0);
            assert!(n.effects.is_empty());
        }
        assert!(!ids.is_empty() && ids.iter().all(|i| [1, 5, 10, 14].contains(i)), "{ids:?}");
    }
}

#[cfg(test)]
mod group_tests {
    use super::*;

    /// adt.a 의 pu: 무리 첫 몹이 만든 we.a / wc.b 를 다음 몹이 그대로 받는다 (world.rand 를 다시 굴리지 않는다)
    #[test]
    fn pack_shares_group_data() {
        // 거미: 첫 거미가 없으면 만들고, 둘째는 받은 물약을 그대로
        let mut g = Some(Group::Spider { effect: 5 });
        let mut wr = JRand::new(9);
        let mut probe = JRand::new(9);
        let mut s = Mob::new(Kind::Spider, 0.5, 4.0, 0.5, 1);
        initial_spawn_group(&mut s, &mut wr, 3, 1.0, &mut g);
        assert!(super::super::effects::has(&s, 5), "무리 물약 5");
        // world.rand 는 기수 rand(100) 하나만 (기수가 아닐 때)
        let jockey = probe.next_int_n(100) == 0;
        if !jockey {
            assert_eq!(wr.next_long(), probe.next_long());
        }
        // 무리 자료가 없으면 새로 만든다 (쉬움이면 물약 0)
        let mut g = None;
        let mut s = Mob::new(Kind::Spider, 0.5, 4.0, 0.5, 2);
        initial_spawn_group(&mut s, &mut JRand::new(3), 1, 1.0, &mut g);
        assert_eq!(g, Some(Group::Spider { effect: 0 }));
        // 좀비: 아기 무리면 둘째도 아기, 주민 깃발도 같이
        let mut g = Some(Group::Zombie { child: true, villager: true });
        for k in 0..5 {
            let mut z = Mob::new(Kind::Zombie, 0.5, 4.0, 0.5, k);
            initial_spawn_group(&mut z, &mut JRand::new(k), 2, 0.5, &mut g);
            assert!(z.child());
            assert!(matches!(z.x, Extra::Zombie { kind: crate::mob::ZombieKind::Villager, .. }));
        }
        let mut z = Mob::new(Kind::Zombie, 0.5, 4.0, 0.5, 7);
        let mut g = None;
        initial_spawn_group(&mut z, &mut JRand::new(7), 2, 0.5, &mut g);
        let mut p = JRand::new(7);
        let want = Group::Zombie { child: p.next_float() < 0.05, villager: p.next_float() < 0.05 };
        assert_eq!(g, Some(want), "없으면 world.rand 둘로 새로");
        // 좀비 피그맨도 we.a 를 같이 쓴다
        let mut g = Some(Group::Zombie { child: true, villager: false });
        let mut pz = Mob::new(Kind::PigZombie, 0.5, 4.0, 0.5, 3);
        initial_spawn_group(&mut pz, &mut JRand::new(3), 2, 0.5, &mut g);
        assert!(pz.child());
    }
}

#[cfg(test)]
mod v17_list_tests {
    use super::*;
    use crate::ver::{set_current, SrvVer};
    struct V17;
    impl Drop for V17 {
        fn drop(&mut self) {
            set_current(SrvVer::V1_8_9);
        }
    }
    fn w(v: &[Entry]) -> Vec<(Option<Kind>, i32, i32, i32)> {
        v.iter().map(|e| (e.kind, e.weight, e.min, e.max)).collect()
    }
    /// 1.7.10 ahu 생성자 at = 양 12·돼지 10·닭 10·소 8 (토끼 없음). 바이옴 클래스 더하기(aip 말 5, aik 닭 10, aif 늑대 5, aiw 늑대 8)는 1.8 과 같다.
    /// 괴물·물·박쥐는 ahu 와 ady 가 같으므로 버전 사이 같아야 한다.
    #[test]
    fn creature_list_1710_has_no_rabbit() {
        use Kind::*;
        let b18: Vec<_> = [0u8, 1, 4, 5, 6, 8, 9, 14, 21, 23, 35].iter().map(|&b| (w(&list(b, Type::Creature)), w(&list(b, Type::Monster)), w(&list(b, Type::Water)), w(&list(b, Type::Ambient)))).collect();
        set_current(SrvVer::V1_7_10);
        let _g = V17;
        assert_eq!(w(&list(1, Type::Creature)), vec![(Some(Sheep), 12, 4, 4), (Some(Pig), 10, 4, 4), (Some(Chicken), 10, 4, 4), (Some(Cow), 8, 4, 4), (Some(Horse), 5, 2, 6)]);
        assert_eq!(w(&list(21, Type::Creature)).iter().filter(|e| e.0 == Some(Chicken)).count(), 2);
        for (i, &b) in [0u8, 1, 4, 5, 6, 8, 9, 14, 21, 23, 35].iter().enumerate() {
            let c17 = w(&list(b, Type::Creature));
            let c18: Vec<_> = b18[i].0.iter().copied().filter(|e| e.0 != Some(Rabbit)).collect();
            assert_eq!(c17, c18, "biome {b}");
            assert_eq!(w(&list(b, Type::Monster)), b18[i].1);
            assert_eq!(w(&list(b, Type::Water)), b18[i].2);
            assert_eq!(w(&list(b, Type::Ambient)), b18[i].3);
        }
    }
}
