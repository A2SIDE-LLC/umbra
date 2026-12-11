//! ---- wg1165 ---- 1.16.5 세계 생성기(isrv-worldgen v116)를 본체 `ChunkGen` 자리에 붙이는 어댑터 (1.16.5 모드 전용).
//!
//! - 생성기는 장식까지 끝난 청크를 1.16 상태 번호로 준다 → `flat::up` 으로 서버 번호, 그 번호로 잃는 속성은 보존 칸.
//! - 정품 1.16 은 장식을 청크 상태(ProtoChunk)로 미루므로 `populate` 는 하는 일이 없다 (populates = true 는 「바닐라 같은 세계」 표시).
//! - 작업 스레드(`terrain_worker`)들은 같은 창고를 나눠 쓴다 (v116::Store).
//! 자세한 것은 docs/lanes/wg1165.md.

use crate::chunk::Chunk;
use crate::gen::{ChunkGen, GenChunk};
use crate::nbt::{Compound, Tag};
use isrv_worldgen::v116::{self, Dim};
use std::sync::Mutex;

pub struct Gen116 {
    g: Mutex<v116::Gen>,
    name: &'static str,
}

impl Gen116 {
    pub fn overworld(seed: i64, large: bool, amplified: bool, map_features: bool) -> Gen116 {
        if map_features {
            crate::jar1165::install();
        }
        let name = if large {
            "largeBiomes"
        } else if amplified {
            "amplified"
        } else {
            "default"
        };
        Gen116 { g: Mutex::new(v116::Gen::new(seed, Dim::Overworld { large, amplified }, map_features)), name }
    }
    pub fn nether(seed: i64, map_features: bool) -> Gen116 {
        if map_features {
            crate::jar1165::install();
        }
        Gen116 { g: Mutex::new(v116::Gen::new(seed, Dim::Nether, map_features)), name: "nether" }
    }
}

/// 1.16 블록 엔티티 → 서버 청크 TileEntities (서버 본체는 1.8 저장 형식)
fn tile_nbt(t: &v116::Tile) -> Option<Compound> {
    let mut c = Compound::new();
    let id = match t.id {
        "chest" => "Chest",
        "mob_spawner" => "MobSpawner",
        // 벌집·통 등은 서버 1.8 본체에 블록 엔티티가 없다 (미확인)
        _ => return None,
    };
    c.set("id", Tag::Str(id.into()));
    c.set("x", Tag::Int(t.x));
    c.set("y", Tag::Int(t.y));
    c.set("z", Tag::Int(t.z));
    if id == "Chest" {
        c.set("Items", Tag::List(10, vec![]));
        // 정품 1.16 RandomizableContainerBlockEntity 저장 이름 — 서버가 열 때 채우는지는 미확인
        if let Some((table, seed)) = &t.loot {
            c.set("LootTable", Tag::Str(table.clone()));
            c.set("LootTableSeed", Tag::Long(*seed));
        }
    }
    if let Some(mob) = t.spawner {
        // 1.8 저장 이름 (add.b MobSpawnerBaseLogic)
        let n = match mob {
            "minecraft:skeleton" => "Skeleton",
            "minecraft:zombie" => "Zombie",
            "minecraft:spider" => "Spider",
            "minecraft:cave_spider" => "CaveSpider",
            "minecraft:blaze" => "Blaze",
            _ => "Pig",
        };
        c.set("EntityId", Tag::Str(n.into()));
        c.set("Delay", Tag::Short(20));
        c.set("MinSpawnDelay", Tag::Short(200));
        c.set("MaxSpawnDelay", Tag::Short(800));
        c.set("SpawnCount", Tag::Short(4));
        c.set("MaxNearbyEntities", Tag::Short(6));
        c.set("RequiredPlayerRange", Tag::Short(16));
        c.set("SpawnRange", Tag::Short(4));
    }
    Some(c)
}

fn to_gen(o: v116::Out) -> GenChunk {
    let mut blocks = Vec::with_capacity(65536);
    let mut keep = Vec::new();
    for (i, &s) in o.blocks.iter().enumerate() {
        let s16 = s as u32;
        let raw = if s == 0 { 0 } else { crate::flat::up(s16) };
        if s != 0 && crate::flat::state16(raw) != s16 {
            keep.push((i as u32, s16));
        }
        blocks.push(raw);
    }
    let tiles = o.tiles.iter().filter_map(tile_nbt).collect();
    GenChunk { blocks, biomes: o.biomes, keep, tiles }
}

/// 생성 청크에 보존 칸·블록 엔티티 넣기 (insert_generated · par::build 가 블록을 넣은 뒤 부른다)
pub fn apply_extra(c: &mut Chunk, g: &GenChunk) {
    for &(i, s16) in &g.keep {
        let i = i as i32;
        c.set_keep(i & 15, i >> 8, (i >> 4) & 15, s16);
    }
    if !g.tiles.is_empty() {
        let list = g.tiles.iter().map(|t| Tag::Compound(t.clone())).collect();
        c.extra.set("TileEntities", Tag::List(10, list));
    }
}

impl ChunkGen for Gen116 {
    fn generate(&self, cx: i32, cz: i32) -> GenChunk {
        let o = self.g.lock().unwrap().chunk(cx, cz);
        to_gen(o)
    }
    fn populates(&self) -> bool {
        true
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn stronghold(&self, x: i32, _y: i32, z: i32) -> Option<(i32, i32, i32)> {
        self.g.lock().ok()?.locate("stronghold", x, z).map(|(lx, lz)| (lx, 0, lz))
    }
    fn locate116(&self, name: &str, x: i32, z: i32) -> Option<(i32, i32)> {
        self.g.lock().ok()?.locate(name, x, z)
    }
    fn take_structure_spawns(&self) -> Vec<(i32, i32, i32)> {
        self.g.lock().map(|g| g.take_structure_spawns()).unwrap_or_default()
    }
    fn take_hut_spawns(&self) -> Vec<(i32, i32, i32)> {
        self.g.lock().map(|g| g.take_hut_spawns()).unwrap_or_default()
    }
    fn take_entity_spawns(&self) -> Vec<isrv_worldgen::structure::endcity::EntSpawn> {
        self.g.lock().map(|g| g.take_entity_spawns()).unwrap_or_default()
    }
    fn inside_monument(&self, x: i32, y: i32, z: i32) -> bool {
        self.g.lock().map(|g| g.inside_monument(x, y, z)).unwrap_or(false)
    }
    fn inside_hut(&self, x: i32, y: i32, z: i32) -> bool {
        self.g.lock().map(|g| g.inside_hut(x, y, z)).unwrap_or(false)
    }
    fn inside_outpost(&self, x: i32, y: i32, z: i32) -> bool {
        self.g.lock().map(|g| g.inside_outpost(x, y, z)).unwrap_or(false)
    }
    fn terrain_worker(&self) -> Option<Box<dyn ChunkGen>> {
        let w = self.g.lock().unwrap().worker();
        Some(Box::new(Gen116 { g: Mutex::new(w), name: self.name }))
    }
}
