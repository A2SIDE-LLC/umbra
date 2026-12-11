//! 청크 생성기 끼울 자리. 바닐라 시드 동일 지형은 별도 레인(rsingle-gen)의 server/isrv-worldgen 크레이트가
//! 이 trait 을 구현해 붙는다. 그 전까지는 평지(FlatGen, 정품 ChunkProviderFlat 기본 층)로 대신한다.

/// 생성 결과 한 청크: 블록은 (y<<8 | z<<4 | x) 순서, 값 = id<<4 | meta. 바이옴은 (z<<4 | x).
pub struct GenChunk {
    pub blocks: Vec<u16>,
    pub biomes: [u8; 256],
    /// ---- wg1165 ---- 보존 칸 (색인 y<<8|z<<4|x, 1.16 상태) — 1.16 생성기만 채운다
    pub keep: Vec<(u32, u32)>,
    /// ---- wg1165 ---- 블록 엔티티 NBT (x/y/z 포함) — 1.16 생성기만 채운다
    pub tiles: Vec<crate::nbt::Compound>,
}

impl GenChunk {
    pub fn new() -> GenChunk {
        GenChunk { blocks: vec![0; 65536], biomes: [1; 256], keep: Vec::new(), tiles: Vec::new() }
    }
    #[inline]
    pub fn set(&mut self, x: usize, y: usize, z: usize, state: u16) {
        self.blocks[(y << 8) | (z << 4) | x] = state;
    }
}

impl Default for GenChunk {
    fn default() -> Self {
        Self::new()
    }
}

/// 이웃 청크가 다 있을 때 부르는 꾸미기(populate) 단계가 쓰는 세계 접근
pub trait BlockAccess {
    fn get(&self, x: i32, y: i32, z: i32) -> u16;
    fn set(&mut self, x: i32, y: i32, z: i32, state: u16);
    /// 없으면 적재한 뒤 읽기 (정품 World.getBlockState → provideChunk). 기본은 그냥 get
    fn get_ensuring(&mut self, x: i32, y: i32, z: i32) -> u16 {
        self.get(x, y, z)
    }
    /// 없으면 적재한 뒤 쓰기. 기본은 ensure → set
    fn set_ensuring(&mut self, x: i32, y: i32, z: i32, state: u16) {
        self.ensure(x >> 4, z >> 4);
        self.set(x, y, z, state);
    }
    /// 장식이 없는 청크를 건드리기 전에 부른다 — 정품처럼 그 청크를 진짜 생성기로 적재(지형만, 장식은 이 장식이 끝난 뒤)
    fn ensure(&mut self, _cx: i32, _cz: i32) {}
    /// World.getHeight — 청크 높이표, 적재 안 된 청크는 0 (적재하지 않음)
    fn height(&self, _x: i32, _z: i32) -> i32 {
        0
    }
    /// 적재된 청크의 바이옴 (없으면 None → 생성기 바이옴)
    fn biome(&self, _x: i32, _z: i32) -> Option<u8> {
        None
    }
    fn is_loaded(&self, _cx: i32, _cz: i32) -> bool {
        true
    }
    /// 장식이 만든 블록 엔티티 (구조물·던전 상자, 몹 생성기) — 청크 TileEntities 에 넣는다 (x/y/z 포함 NBT)
    fn set_tile(&mut self, _tile: crate::nbt::Compound) {}
}

/// 스폰 찾기 (WorldServer.createSpawnPosition). 인자 = 그 줄의 getGroundAboveSeaLevel 블록 id 를 주는 함수 (청크 적재함)
pub type SpawnFinder = Box<dyn FnOnce(&mut dyn FnMut(i32, i32) -> u16) -> (i32, i32, i32)>;

pub trait ChunkGen: Send {
    /// IChunkProvider.provideChunk 의 지형 단계 (꾸미기 전)
    fn generate(&self, cx: i32, cz: i32) -> GenChunk;
    /// IChunkProvider.populate (나무·광석 …). (cx,cz),(cx+1,cz),(cx,cz+1),(cx+1,cz+1) 이 있을 때 한 번
    fn populate(&self, _cx: i32, _cz: i32, _world: &mut dyn BlockAccess) {}
    /// populate 가 뭔가 하는 생성기인가. false 면 TerrainPopulated 를 세우지 않는다
    /// (임시 생성기로 연 정품 세계의 덜 꾸민 청크를 나중에 진짜 생성기가 꾸밀 수 있게)
    fn populates(&self) -> bool {
        false
    }
    /// 스폰 찾기용 이름 (로그)
    fn name(&self) -> &'static str;
    /// region 에서 읽은 청크 (정품 ChunkProviderServer.loadChunk → recreateStructures)
    fn loaded(&self, _cx: i32, _cz: i32) {}
    /// 가장 가까운 요새 (엔더의 눈, rs-dim). 없으면 None
    fn stronghold(&self, _x: i32, _y: i32, _z: i32) -> Option<(i32, i32, i32)> {
        None
    }
    /// ---- iscmd ---- 1.12.2 /locate 의 요새 밖 구조물 (Village·Temple·Monument·Mineshaft·Fortress)
    fn locate12(&self, _name: &str, _x: i32, _z: i32) -> Option<(i32, i32, i32)> {
        None
    }
    /// ---- wg1165 ---- 1.16.5 /locate (xk: 등록 이름 소문자 "village" …) → 블록 (x, z)
    fn locate116(&self, _name: &str, _x: i32, _z: i32) -> Option<(i32, i32)> {
        None
    }
    /// ---- isrv12b ---- 요새 조각 안인가 (1.12 발전 과제 location feature "Stronghold")
    fn inside_stronghold(&self, _x: i32, _y: i32, _z: i32) -> bool {
        false
    }
    /// 정품 스폰 찾기. None 이면 서버가 (0,0) 줄 꼭대기를 쓴다
    fn spawn_finder(&self) -> Option<SpawnFinder> {
        None
    }
    /// 구조물 생성 때 세울 엔티티 자리 (해저 신전 엘더 가디언 — aql.r.a(adm, aqe, x,y,z)).
    /// 생성기는 자리만 기록하고 엔티티는 서버 몹 레인이 세운다.
    fn take_structure_spawns(&self) -> Vec<(i32, i32, i32)> {
        Vec::new()
    }
    /// ---- fix12s-struct ---- 1.12 구조물 틀·표시가 세울 엔티티 (이글루 주민·대저택 변명자·소환사 …) — v1122/structgen.rs 가 세운다
    fn take_entity_spawns(&self) -> Vec<isrv_worldgen::structure::endcity::EntSpawn> {
        Vec::new()
    }
    /// ---- fix12s-struct ---- 생성기 상태가 필요한 /locate (EndCity — 엔드 지형 계산, Mansion)
    fn locate12_mut(&self, name: &str, x: i32, z: i32) -> Option<(i32, i32, i32)> {
        self.locate12(name, x, z)
    }
    /// aqq.a(adm, cj) — 해저 신전 조각 상자 안인가 (aoa.a(pt, cj) 신전 분기)
    fn inside_monument(&self, _x: i32, _y: i32, _z: i32) -> bool {
        false
    }
    /// 마녀 오두막(aqn.d)이 세울 마녀 자리
    fn take_hut_spawns(&self) -> Vec<(i32, i32, i32)> {
        Vec::new()
    }
    /// aqm.a(cj) — 마녀 오두막 안인가 (ChunkProviderGenerate.a(pt, cj): 괴물이면 aqm.b() 마녀 표)
    fn inside_hut(&self, _x: i32, _y: i32, _z: i32) -> bool {
        false
    }
    /// ckj PillagerOutpostFeature — 약탈자 전초기지 안인가 (약탈자 특수 스폰)
    fn inside_outpost(&self, _x: i32, _y: i32, _z: i32) -> bool {
        false
    }
    /// 병렬 생성용 독립 지형 생성기 (docs/lanes/rs-mt.md). 시드·설정이 같고 구조물 시작점 맵은
    /// 비어 있는 사본을 준다 — 지형은 이웃·순서와 무관하므로 워커가 혼자 만들어도 같다.
    /// None 이면 그 생성기는 병렬로 만들 수 없다 (네더처럼 지형과 장식이 Random 하나를 나눠 쓰는 경우).
    fn terrain_worker(&self) -> Option<Box<dyn ChunkGen>> {
        None
    }
}

/// 정품 ChunkProviderFlat(ann) 의 층 쌓기. 층은 아래에서 위로 (블록 state, 두께)
pub struct FlatGen {
    pub layers: Vec<(u16, u32)>,
    pub biome: u8,
}

impl FlatGen {
    /// 정품 기본 평지 "3;minecraft:bedrock,2*minecraft:dirt,minecraft:grass;1;village"
    pub fn classic() -> FlatGen {
        FlatGen { layers: vec![(7 << 4, 1), (3 << 4, 2), (2 << 4, 1)], biome: 1 }
    }

    /// FlatGeneratorInfo.createFlatGeneratorFromString (ank.a(String)) 의 2·3판 층 부분만
    pub fn parse(options: &str) -> FlatGen {
        let parts: Vec<&str> = options.split(';').collect();
        if parts.len() < 2 {
            return Self::classic();
        }
        let ver: i32 = parts[0].parse().unwrap_or(0);
        if !(0..=3).contains(&ver) {
            return Self::classic();
        }
        let mut layers = Vec::new();
        for l in parts[1].split(',') {
            let (n, rest) = match if ver >= 3 { l.split_once('*') } else { l.split_once('x') } {
                Some((n, r)) => (n.parse::<u32>().unwrap_or(1), r),
                None => (1, l),
            };
            let mut it = rest.split(':');
            let mut name = it.next().unwrap_or("");
            let mut meta = 0u16;
            if ver >= 3 && name == "minecraft" {
                name = it.next().unwrap_or("");
            }
            if let Some(m) = it.next() {
                meta = m.parse().unwrap_or(0);
            }
            let id = name.parse::<u16>().ok().or_else(|| crate::block::block_by_name(name));
            match id {
                Some(id) => layers.push(((id << 4) | (meta & 15), n)),
                None => return Self::classic(),
            }
        }
        let biome = parts.get(2).and_then(|b| b.parse().ok()).unwrap_or(1);
        FlatGen { layers, biome }
    }
}

impl ChunkGen for FlatGen {
    fn generate(&self, _cx: i32, _cz: i32) -> GenChunk {
        let mut g = GenChunk::new();
        let mut y = 0usize;
        for &(state, n) in &self.layers {
            for _ in 0..n {
                if y >= 256 {
                    break;
                }
                for z in 0..16 {
                    for x in 0..16 {
                        g.set(x, y, z, state);
                    }
                }
                y += 1;
            }
        }
        g.biomes = [self.biome; 256];
        g
    }
    fn name(&self) -> &'static str {
        "flat"
    }
    fn terrain_worker(&self) -> Option<Box<dyn ChunkGen>> {
        Some(Box::new(FlatGen { layers: self.layers.clone(), biome: self.biome }))
    }
}

/// 바닐라 지형 생성기가 붙기 전 「default」 세계 자리: 바닥 돌 + 흙 + 잔디 (y 0..63)
pub struct PlaceholderGen;

impl ChunkGen for PlaceholderGen {
    fn generate(&self, _cx: i32, _cz: i32) -> GenChunk {
        let mut g = GenChunk::new();
        for z in 0..16 {
            for x in 0..16 {
                g.set(x, 0, z, 7 << 4);
                for y in 1..60 {
                    g.set(x, y, z, 1 << 4);
                }
                for y in 60..63 {
                    g.set(x, y, z, 3 << 4);
                }
                g.set(x, 63, z, 2 << 4);
            }
        }
        g.biomes = [1; 256];
        g
    }
    fn name(&self) -> &'static str {
        "placeholder"
    }
    fn terrain_worker(&self) -> Option<Box<dyn ChunkGen>> {
        Some(Box::new(PlaceholderGen))
    }
}

/// level.dat 의 RandomSeed/generatorName/generatorOptions/MapFeatures → 생성기.
/// 평지는 FlatGen, 나머지(default·largeBiomes·amplified·customized·default_1_1)는 정품 시드 동일 생성기 (gen_vanilla)
pub fn for_level(seed: i64, generator: &str, options: &str, map_features: bool) -> Box<dyn ChunkGen> {
    match generator.to_ascii_lowercase().as_str() {
        "flat" => Box::new(FlatGen::parse(options)),
        // ---- wg1165 ---- 1.16.5 서버는 1.16 생성기 (기본·largeBiomes·amplified). 나머지 종류는 1.8 생성기 그대로 (미확인)
        g @ ("default" | "largebiomes" | "amplified") if crate::ver::current() == crate::ver::SrvVer::V1_16_5 => {
            Box::new(crate::gen116::Gen116::overworld(seed, g == "largebiomes", g == "amplified", map_features))
        }
        _ => Box::new(crate::gen_vanilla::VanillaGen::new(seed, generator, options, map_features)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flat_parse() {
        let f = FlatGen::parse("3;minecraft:bedrock,2*minecraft:dirt,minecraft:grass;1;village");
        assert_eq!(f.layers, vec![(7 << 4, 1), (3 << 4, 2), (2 << 4, 1)]);
        let f = FlatGen::parse("2;7,3x1,52;2;");
        assert_eq!(f.layers, vec![(7 << 4, 1), (1 << 4, 3), (52 << 4, 1)]);
        assert_eq!(f.biome, 2);
        let g = FlatGen::classic().generate(0, 0);
        assert_eq!(g.blocks[(3 << 8) | 5], 2 << 4);
        assert_eq!(g.blocks[4 << 8], 0);
    }
}
