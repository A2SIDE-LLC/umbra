//! 정품 시드 동일 생성기(server/isrv-worldgen) 를 본체 `ChunkGen` 자리에 붙이는 어댑터.
//! docs/lanes/rsingle-gen.md 「서버 본체에 붙이는 법」 그대로:
//! - `ChunkGen` 이 `&self` 라 Generator 를 Mutex 로 감싼다.
//! - 지형 전용 Generator 를 따로 둔다 — 장식(main 잠금) 중 없는 청크를 건드리면 `generate` 가 terrain 을 잠가
//!   진짜 지형을 만든다 (예전엔 PlaceholderGen 으로 잘못 생성됐다).
//! - 스폰은 `vanilla::find_spawn` (세 번째 Generator — 바이옴 레이어만 씀).

use crate::gen::{BlockAccess, ChunkGen, GenChunk, SpawnFinder};
use crate::nbt::{Compound, Tag};
use isrv_worldgen::structure::{Slot, Tile};
use isrv_worldgen::{Generator, WorldAccess, WorldType};
use std::sync::Mutex;

pub struct VanillaGen {
    seed: i64,
    kind: WorldType,
    map_features: bool,
    /// 장식용
    main: Mutex<Generator>,
    /// 지형용 (장식 중에도 잠글 수 있게 따로)
    terrain: Mutex<Generator>,
    /// ---- 버전 사슬 ---- 1.7.10 세계
    legacy17: bool,
}

/// level.dat generatorName → WorldType
pub fn world_type(generator: &str, options: &str) -> WorldType {
    match generator.to_ascii_lowercase().as_str() {
        "flat" => WorldType::Flat(options.to_string()),
        "largebiomes" => WorldType::LargeBiomes,
        "amplified" => WorldType::Amplified,
        "customized" => WorldType::Customized(options.to_string()),
        "default_1_1" => WorldType::Default11,
        _ => WorldType::Default,
    }
}

impl VanillaGen {
    pub fn new(seed: i64, generator: &str, options: &str, map_features: bool) -> VanillaGen {
        let kind = world_type(generator, options);
        // ---- 버전 사슬 ---- 1.7.10 서버면 1.8 전용 장식(석재 변종 광맥·바다 유적)을 끈 생성기 (적재 스레드의 서버 버전)
        let legacy17 = crate::ver::current() == crate::ver::SrvVer::V1_7_10;
        // ---- fix12s-struct ---- 1.12.2 이상 서버는 1.12 구조물 (이글루·화석·삼림 대저택)
        let v112 = crate::ver::current().v19();
        crate::v1122::structgen::init();
        let mk = || {
            let mut g = Generator::new_ver2(seed, kind.clone(), legacy17, v112);
            g.map_features = map_features;
            g
        };
        let main = mk();
        let mut terrain = mk();
        // 구조물 시작점 맵은 지형(provideChunk)이 채우고 장식이 쓴다 — 정품은 생성기 하나라 같은 맵
        terrain.share_structures(&main);
        VanillaGen { seed, kind: kind.clone(), map_features, main: Mutex::new(main), terrain: Mutex::new(terrain), legacy17 }
    }
}

/// 본체 BlockAccess → 생성기 WorldAccess
struct Adapter<'a, 'b> {
    w: &'a mut dyn BlockAccess,
    terrain: &'b Mutex<Generator>,
}

impl WorldAccess for Adapter<'_, '_> {
    fn get_block(&mut self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        self.w.get_ensuring(x, y, z)
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u16) {
        if !(0..256).contains(&y) {
            return;
        }
        self.w.set_ensuring(x, y, z, state);
    }
    fn height(&mut self, x: i32, z: i32) -> i32 {
        self.w.height(x, z)
    }
    fn biome(&mut self, x: i32, z: i32) -> u8 {
        match self.w.biome(x, z) {
            Some(b) => b,
            None => self.terrain.lock().unwrap().biomes_at(x, z, 1, 1)[0],
        }
    }
    fn area_loaded(&mut self, x0: i32, z0: i32, x1: i32, z1: i32) -> bool {
        for cx in x0 >> 4..=x1 >> 4 {
            for cz in z0 >> 4..=z1 >> 4 {
                if !self.w.is_loaded(cx, cz) {
                    return false;
                }
            }
        }
        true
    }
    fn set_tile(&mut self, x: i32, y: i32, z: i32, t: Tile) {
        self.w.set_tile(tile_nbt(x, y, z, &t));
    }
}

/// 정품 TileEntityChest/Dispenser(aky/alc)·MobSpawnerBaseLogic(add) 저장 형식
pub fn tile_nbt(x: i32, y: i32, z: i32, t: &Tile) -> Compound {
    let mut c = Compound::new();
    let id = match t {
        Tile::Chest(_) => "Chest",
        Tile::Dispenser(_) => "Trap",
        Tile::Spawner(_) => "MobSpawner",
        Tile::EndGateway { .. } => "EndGateway",
        // ---- fix12s-struct ---- 1.12 틀 블록 엔티티 그대로
        Tile::Nbt(n) => {
            let mut c = crate::v1122::structgen::tile_compound(n);
            c.set("x", Tag::Int(x));
            c.set("y", Tag::Int(y));
            c.set("z", Tag::Int(z));
            return c;
        }
    };
    c.set("id", Tag::Str(id.into()));
    c.set("x", Tag::Int(x));
    c.set("y", Tag::Int(y));
    c.set("z", Tag::Int(z));
    match t {
        Tile::Chest(items) | Tile::Dispenser(items) => {
            c.set("Items", Tag::List(10, items.iter().map(|s| Tag::Compound(slot_nbt(s))).collect()));
        }
        Tile::Spawner(mob) => {
            // add.b(dn): EntityId, Delay, Min/MaxSpawnDelay, SpawnCount, MaxNearbyEntities, RequiredPlayerRange, SpawnRange
            c.set("EntityId", Tag::Str((*mob).into()));
            c.set("Delay", Tag::Short(20));
            c.set("MinSpawnDelay", Tag::Short(200));
            c.set("MaxSpawnDelay", Tag::Short(800));
            c.set("SpawnCount", Tag::Short(4));
            c.set("MaxNearbyEntities", Tag::Short(6));
            c.set("RequiredPlayerRange", Tag::Short(16));
            c.set("SpawnRange", Tag::Short(4));
        }
        // ---- fix12s-content ---- awf.b(fy)
        Tile::EndGateway { exit, exact, age } => {
            c.set("Age", Tag::Long(*age));
            if let Some((x, y, z)) = exit {
                let mut e = Compound::new();
                e.set("X", Tag::Int(*x));
                e.set("Y", Tag::Int(*y));
                e.set("Z", Tag::Int(*z));
                c.set("ExitPortal", Tag::Compound(e));
            }
            if *exact {
                c.set("ExactTeleport", Tag::Byte(1));
            }
        }
        Tile::Nbt(_) => {}
    }
    c
}

/// zx.b(dn) ItemStack.writeToNBT (+ Slot)
fn slot_nbt(s: &Slot) -> Compound {
    let mut c = Compound::new();
    c.set("Slot", Tag::Byte(s.slot as i8));
    c.set("id", Tag::Str(s.item.into()));
    c.set("Count", Tag::Byte(s.count as i8));
    c.set("Damage", Tag::Short(s.damage));
    if !s.stored.is_empty() {
        let mut tag = Compound::new();
        let list = s
            .stored
            .iter()
            .map(|&(id, lvl)| {
                let mut e = Compound::new();
                e.set("id", Tag::Short(id));
                e.set("lvl", Tag::Short(lvl));
                Tag::Compound(e)
            })
            .collect();
        tag.set("StoredEnchantments", Tag::List(10, list));
        c.set("tag", Tag::Compound(tag));
    }
    c
}

impl ChunkGen for VanillaGen {
    fn generate(&self, cx: i32, cz: i32) -> GenChunk {
        let c = self.terrain.lock().unwrap().gen_chunk(cx, cz);
        GenChunk { blocks: c.blocks.to_vec(), biomes: c.biomes, keep: Vec::new(), tiles: Vec::new() }
    }
    fn populate(&self, cx: i32, cz: i32, w: &mut dyn BlockAccess) {
        let mut g = self.main.lock().unwrap();
        g.populate(cx, cz, &mut Adapter { w, terrain: &self.terrain });
    }
    fn populates(&self) -> bool {
        true
    }
    fn loaded(&self, cx: i32, cz: i32) {
        self.terrain.lock().unwrap().recreate_structures(cx, cz);
    }
    fn stronghold(&self, x: i32, y: i32, z: i32) -> Option<(i32, i32, i32)> {
        self.terrain.lock().unwrap().closest_stronghold(x, y, z)
    }
    fn inside_stronghold(&self, x: i32, y: i32, z: i32) -> bool {
        self.terrain.lock().unwrap().inside_stronghold(x, y, z)
    }
    fn locate12(&self, name: &str, x: i32, z: i32) -> Option<(i32, i32, i32)> {
        self.terrain.lock().unwrap().locate12(name, x, z)
    }
    fn name(&self) -> &'static str {
        match self.kind {
            WorldType::LargeBiomes => "largeBiomes",
            WorldType::Amplified => "amplified",
            WorldType::Customized(_) => "customized",
            WorldType::Default11 => "default_1_1",
            WorldType::Flat(_) => "flat",
            WorldType::Default => "default",
        }
    }
    fn spawn_finder(&self) -> Option<SpawnFinder> {
        let (seed, kind, mf, l17) = (self.seed, self.kind.clone(), self.map_features, self.legacy17);
        Some(Box::new(move |ground: &mut dyn FnMut(i32, i32) -> u16| {
            let mut g = Generator::new_ver(seed, kind, l17);
            g.map_features = mf;
            isrv_worldgen::vanilla::find_spawn(&mut g, |x, z| ground(x, z))
        }))
    }
    fn take_structure_spawns(&self) -> Vec<(i32, i32, i32)> {
        // 장식용 생성기 (main) 가 신전 조각을 지으면서 남긴 엘더 자리
        self.main.lock().map(|mut g| g.take_structure_spawns()).unwrap_or_default()
    }
    fn inside_monument(&self, x: i32, y: i32, z: i32) -> bool {
        self.main.lock().map(|mut g| g.inside_monument(x, y, z)).unwrap_or(false)
    }
    fn take_entity_spawns(&self) -> Vec<isrv_worldgen::structure::endcity::EntSpawn> {
        self.main.lock().map(|mut g| g.take_entity_spawns()).unwrap_or_default()
    }
    fn locate12_mut(&self, name: &str, x: i32, z: i32) -> Option<(i32, i32, i32)> {
        self.terrain.lock().unwrap().locate12_mut(name, x, z)
    }
    fn take_hut_spawns(&self) -> Vec<(i32, i32, i32)> {
        self.main.lock().map(|mut g| g.take_hut_spawns()).unwrap_or_default()
    }
    fn inside_hut(&self, x: i32, y: i32, z: i32) -> bool {
        self.main.lock().map(|mut g| g.inside_hut(x, y, z)).unwrap_or(false)
    }
    /// 병렬 지형 생성기: 같은 시드·종류의 독립 Generator. `map_features = false` 라 지형만 만들고
    /// 구조물 시작점은 등록하지 않는다 — 그 등록은 서버 스레드가 설치 순서대로 `loaded` 로 한다
    /// (정품도 provideChunk 안에서 하므로 순서가 같다).
    fn terrain_worker(&self) -> Option<Box<dyn ChunkGen>> {
        let mut g = Generator::new_ver(self.seed, self.kind.clone(), self.legacy17);
        g.map_features = false;
        Some(Box::new(TerrainOnly { g: Mutex::new(g), kind: self.kind.clone() }))
    }
}

/// 병렬 워커용: 지형만 만드는 생성기 (장식·구조물 없음)
struct TerrainOnly {
    g: Mutex<Generator>,
    kind: WorldType,
}

impl ChunkGen for TerrainOnly {
    fn generate(&self, cx: i32, cz: i32) -> GenChunk {
        let c = self.g.lock().unwrap().gen_chunk(cx, cz);
        GenChunk { blocks: c.blocks.to_vec(), biomes: c.biomes, keep: Vec::new(), tiles: Vec::new() }
    }
    fn name(&self) -> &'static str {
        match self.kind {
            WorldType::LargeBiomes => "largeBiomes",
            WorldType::Amplified => "amplified",
            WorldType::Customized(_) => "customized",
            WorldType::Default11 => "default_1_1",
            WorldType::Flat(_) => "flat",
            WorldType::Default => "default",
        }
    }
}

#[cfg(test)]
mod tests {
    /// 본체 블록 표와 생성기 블록 표의 빛 불투명도가 같아야 높이표(장식이 읽음)가 같다
    #[test]
    fn opacity_tables_agree() {
        let mut bad = Vec::new();
        for id in 0u16..198 {
            let a = crate::block::row(id).opacity;
            let b = isrv_worldgen::blocks::opacity(id << 4);
            if (a == 0) != (b == 0) {
                bad.push((id, a, b));
            }
        }
        assert!(bad.is_empty(), "불투명도 다름 (id, 본체, 생성기): {bad:?}");
    }
}
