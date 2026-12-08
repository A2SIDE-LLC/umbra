//! 정품 서버의 청크 적재·장식 순서 흉내 + 스폰 지점 찾기.
//!
//! 정품 장식은 순서에 민감하다 (나무·얼음가시가 이웃 청크로 넘치고, 다음 장식이 그 높이를 읽는다).
//! 정품은 청크를 적재할 때마다 Chunk.populateChunk 규칙으로 「이웃이 다 있는」 청크를 장식하므로,
//! 같은 순서로 적재하면 같은 결과가 나온다. 서버 본체도 이 순서(스폰 찾기 → 스폰 둘레 적재)를 따르면
//! 정품 월드와 블록 단위로 같아진다. [`VanillaWorld`] 가 그 일을 한다.

use crate::blocks::*;
use crate::rand::JavaRandom;
use crate::{Generator, MemWorld, WorldAccess};
use std::collections::HashSet;

/// WorldChunkManager.getBiomesToSpawnIn — 숲·평원·타이가·타이가언덕·숲언덕·정글·정글언덕
pub const SPAWN_BIOMES: [i32; 7] = [4, 1, 5, 19, 18, 21, 22];

/// 메모리 월드 + 정품 적재 규칙. 장식 중 없는 칸을 건드리면 그 청크를 지형만 만들어 넣고,
/// 그 장식이 끝난 뒤 populateChunk 검사를 한다 (정품은 그 자리에서 중첩 장식 — 드물어 근사).
pub struct VanillaWorld {
    pub g: Generator,
    terrain: Generator,
    pub world: MemWorld,
    pub populated: HashSet<(i32, i32)>,
    /// 적재·장식 순서 기록 (진단용)
    pub log: Vec<(char, i32, i32)>,
    pub record: bool,
    /// [`VanillaWorld::restart`] 뒤: 이번 실행에서 적재된 청크 (나머지 `world` 청크는 디스크에만 있음)
    loaded: Option<HashSet<(i32, i32)>>,
}

struct Lazy<'a> {
    world: &'a mut MemWorld,
    terrain: &'a mut Generator,
    newly: &'a mut Vec<(i32, i32)>,
    loaded: &'a mut Option<HashSet<(i32, i32)>>,
    nether: bool,
    /// 네더: 새로 만든 청크의 provideChunk 가 남긴 공유 Random
    reseed: Option<JavaRandom>,
}

impl Lazy<'_> {
    fn is_loaded(&self, cx: i32, cz: i32) -> bool {
        match &*self.loaded {
            Some(l) => l.contains(&(cx, cz)),
            None => self.world.chunks.contains_key(&(cx, cz)),
        }
    }
    fn ensure(&mut self, cx: i32, cz: i32) {
        if self.is_loaded(cx, cz) {
            return;
        }
        if !self.world.chunks.contains_key(&(cx, cz)) {
            let c = self.terrain.gen_chunk(cx, cz);
            self.world.insert(cx, cz, c);
            if let Some(n) = self.terrain.as_nether() {
                self.reseed = Some(n.rand.clone());
            }
        }
        if let Some(l) = self.loaded.as_mut() {
            l.insert((cx, cz));
        }
        self.newly.push((cx, cz));
    }
}

impl WorldAccess for Lazy<'_> {
    fn get_block(&mut self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        self.ensure(x >> 4, z >> 4);
        self.world.get_block(x, y, z)
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, s: u16) {
        if !(0..256).contains(&y) {
            return;
        }
        self.ensure(x >> 4, z >> 4);
        self.world.set_block(x, y, z, s)
    }
    /// World.getHeight — 청크가 없으면 적재하지 않고 0
    fn height(&mut self, x: i32, z: i32) -> i32 {
        if !self.is_loaded(x >> 4, z >> 4) {
            return 0;
        }
        self.world.height(x, z)
    }
    /// getBiomeGenForCoords — 청크가 없으면 생성기에서 계산 (적재 안 함)
    fn biome(&mut self, x: i32, z: i32) -> u8 {
        if self.is_loaded(x >> 4, z >> 4) {
            self.world.biome(x, z)
        } else {
            self.terrain.biomes_at(x, z, 1, 1)[0]
        }
    }
    fn set_tile(&mut self, x: i32, y: i32, z: i32, t: crate::structure::Tile) {
        self.world.set_tile(x, y, z, t);
    }
    fn take_reseed(&mut self) -> Option<JavaRandom> {
        self.reseed.take()
    }
    fn nether(&self) -> bool {
        self.nether
    }
    fn area_loaded(&mut self, x0: i32, z0: i32, x1: i32, z1: i32) -> bool {
        for cx in x0 >> 4..=x1 >> 4 {
            for cz in z0 >> 4..=z1 >> 4 {
                if !self.is_loaded(cx, cz) {
                    return false;
                }
            }
        }
        true
    }
}

impl VanillaWorld {
    /// 네더: 지형용 생성기를 따로 만들어 요새 맵을 나눠 쓴다 (정품은 생성기 하나 — 공유 Random 은 take_reseed 로 맞춘다)
    pub fn nether(seed: i64, map_features: bool) -> Self {
        let g = Generator::nether(seed, map_features);
        let mut terrain = Generator::nether(seed, map_features);
        terrain.share_structures(&g);
        VanillaWorld { g, terrain, world: MemWorld::new(), populated: HashSet::new(), log: Vec::new(), record: false, loaded: None }
    }

    pub fn end(seed: i64) -> Self {
        VanillaWorld { g: Generator::end(seed), terrain: Generator::end(seed), world: MemWorld::new(), populated: HashSet::new(), log: Vec::new(), record: false, loaded: None }
    }

    pub fn new(g: Generator) -> Self {
        let mut terrain = Generator::new_ver(g.seed, g.kind.clone(), g.legacy17);
        terrain.map_features = g.map_features;
        terrain.share_structures(&g);
        VanillaWorld { g, terrain, world: MemWorld::new(), populated: HashSet::new(), log: Vec::new(), record: false, loaded: None }
    }

    /// 서버를 껐다 켠 것: 지금까지의 청크는 디스크에만 남는다 (ChunkProviderServer.chunkExists 는 적재된 것만 본다)
    pub fn restart(&mut self) {
        self.loaded = Some(HashSet::new());
    }

    fn exists(&self, cx: i32, cz: i32) -> bool {
        match &self.loaded {
            Some(l) => l.contains(&(cx, cz)),
            None => self.world.chunks.contains_key(&(cx, cz)),
        }
    }

    /// ChunkProviderServer.loadChunk — 디스크에 있으면 읽고, 없으면 지형 생성. 그다음 populateChunk 검사
    pub fn load_chunk(&mut self, cx: i32, cz: i32) {
        if self.exists(cx, cz) {
            return;
        }
        if let Some(l) = self.loaded.as_mut() {
            l.insert((cx, cz));
            if self.world.chunks.contains_key(&(cx, cz)) {
                self.populate_check(cx, cz);
                return;
            }
        }
        let c = self.terrain.gen_chunk(cx, cz);
        self.world.insert(cx, cz, c);
        if let (Some(t), Some(n)) = (self.terrain.as_nether(), self.g.as_nether()) {
            n.rand = t.rand.clone();
        }
        if self.record {
            self.log.push(('L', cx, cz));
        }
        self.populate_check(cx, cz);
    }

    /// Chunk.populateChunk
    fn populate_check(&mut self, x: i32, z: i32) {
        let e = |s: &Self, a: i32, b: i32| s.exists(a, b);
        if e(self, x + 1, z) && e(self, x, z + 1) && e(self, x + 1, z + 1) {
            self.try_populate(x, z);
        }
        if e(self, x - 1, z) && e(self, x, z + 1) && e(self, x - 1, z + 1) {
            self.try_populate(x - 1, z);
        }
        if e(self, x, z - 1) && e(self, x + 1, z) && e(self, x + 1, z - 1) {
            self.try_populate(x, z - 1);
        }
        if e(self, x - 1, z - 1) && e(self, x, z - 1) && e(self, x - 1, z) {
            self.try_populate(x - 1, z - 1);
        }
    }

    fn try_populate(&mut self, cx: i32, cz: i32) {
        if !self.populated.insert((cx, cz)) {
            return;
        }
        if self.record {
            self.log.push(('P', cx, cz));
        }
        let mut newly = Vec::new();
        {
            let nether = self.g.as_nether().is_some();
            let mut lz = Lazy { world: &mut self.world, terrain: &mut self.terrain, newly: &mut newly, loaded: &mut self.loaded, nether, reseed: None };
            self.g.populate(cx, cz, &mut lz);
        }
        for (x, z) in newly {
            if self.record {
                self.log.push(('L', x, z));
            }
            self.populate_check(x, z);
        }
    }

    /// WorldServer.createSpawnPosition — 정품과 같은 스폰 (x, y, z). 이 월드에 청크를 적재하며 찾는다.
    pub fn find_spawn(&mut self) -> (i32, i32, i32) {
        let sea = self.g.sea_level();
        let mut terrain = Generator::new_ver(self.g.seed, self.g.kind.clone(), self.g.legacy17);
        find_spawn(&mut terrain, |x, z| self.ground_above_sea(x, z, sea))
    }

    /// World.getGroundAboveSeaLevel (청크 적재함)
    fn ground_above_sea(&mut self, x: i32, z: i32, sea: i32) -> u16 {
        self.load_chunk(x >> 4, z >> 4);
        ground_above_sea(|y| self.world.get_block(x, y, z), sea)
    }

    /// MinecraftServer.initialWorldChunkLoad — 스폰 ±192 블록 (25x25 청크)
    pub fn load_spawn_area(&mut self, sx: i32, sz: i32) {
        let mut k = -192;
        while k <= 192 {
            let mut l = -192;
            while l <= 192 {
                self.load_chunk((sx + k) >> 4, (sz + l) >> 4);
                l += 16;
            }
            k += 16;
        }
    }
}

/// World.getGroundAboveSeaLevel — 해수면부터 위가 공기가 될 때까지 올라간 칸의 블록 id. `get(y)` = 그 줄의 블록
pub fn ground_above_sea(mut get: impl FnMut(i32) -> u16, sea: i32) -> u16 {
    let mut y = sea;
    while y + 1 < 256 && mat_of(get(y + 1)) != Mat::Air {
        y += 1;
    }
    id_of(get(y))
}

/// WorldServer.createSpawnPosition 본체 (서버 본체가 제 월드로 부를 수 있게 분리).
/// `ground(x, z)` = 그 줄의 getGroundAboveSeaLevel 블록 id (정품은 이때 청크를 적재·장식한다 — 순서가 장식 결과에 영향).
/// 평지는 정품 canCoordinateBeSpawn 이 풀 검사를 안 하므로 걷지 않는다. 돌려주는 y 는 정품처럼 해수면+1 (평지 4).
pub fn find_spawn(g: &mut Generator, mut ground: impl FnMut(i32, i32) -> u16) -> (i32, i32, i32) {
    let mut r = JavaRandom::new(g.seed);
    let (mut x, mut z) = g.find_biome_position(0, 0, 256, &SPAWN_BIOMES, &mut r).unwrap_or((0, 0));
    let flat = matches!(g.kind, crate::WorldType::Flat(_));
    let y = if flat { 4 } else { g.sea_level() + 1 };
    if !flat {
        let mut n = 0;
        while ground(x, z) != GRASS {
            x += r.next_int_n(64) - r.next_int_n(64);
            z += r.next_int_n(64) - r.next_int_n(64);
            n += 1;
            if n == 1000 {
                break;
            }
        }
    }
    (x, y, z)
}
