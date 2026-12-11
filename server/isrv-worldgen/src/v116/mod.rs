//! 1.16.5 세계 생성 (isrv 1.16.5 모드 전용) — 정품 cho NoiseBasedChunkGenerator 의 단계
//! structure_starts → biomes → noise → surface → carvers → liquid_carvers → features 를 그대로 옮긴다.
//!
//! - 생성기 안에서는 1.16 블록 상태 번호(0..17111)로 일한다. 서버 번호로 바꾸는 건 isrv 쪽(gen116.rs).
//! - 정품은 청크마다 상태(ProtoChunk status)를 두고 장식(features)이 3×3 청크(WorldGenRegion)에 쓴다.
//!   여기서는 [`Gen::chunk`] 가 한 번에 장식까지 끝난 청크를 준다: 둘레 5×5 를 carvers 까지 만들고
//!   3×3 을 장식한 뒤 가운데를 내보낸다. 같은 [`Store`] 를 여러 작업 스레드가 나눠 쓴다.
//! - 자세한 것·정품과 다른 점은 docs/lanes/wg1165.md.

pub mod biomes;
pub mod carver;
pub mod deco;
pub mod feature;
pub mod fortress;
pub mod jigsaw;
pub mod json;
pub mod layer;
pub mod misc;
pub mod mineshaft;
pub mod monument;
pub mod noise;
pub mod piece;
pub mod ruined;
pub mod pieces;
pub mod source;
pub mod states;
pub(crate) mod states_gen;
pub mod struct_mobs;
pub mod structure;
pub mod surface;
pub mod temple;
pub mod template;
pub mod terrain;
pub mod tree;

use noise::WRand;
use source::Source;
use states::S;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use terrain::{Hm, Proto, Settings, Status, Terrain};

/// 생성기가 만든 블록 엔티티 (생성기 쪽 기록 — NBT 는 서버가 짓는다)
#[derive(Clone, Debug)]
pub struct Tile {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// 1.16 블록 엔티티 이름 (chest, mob_spawner, barrel, beehive …)
    pub id: &'static str,
    /// RandomizableContainerBlockEntity.setLootTable (표 이름, 씨앗)
    pub loot: Option<(String, i64)>,
    /// 몹 생성기 엔티티 (minecraft:zombie …)
    pub spawner: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dim {
    Overworld { large: bool, amplified: bool },
    Nether,
}

/// 내보내는 청크 하나
pub struct Out {
    /// 1.16 상태 번호, 색인 y<<8 | z<<4 | x
    pub blocks: Vec<S>,
    /// 2D 바이옴 (4×4 칸마다 그 칸의 잡음 바이옴 — 1.16 클라 1024 칸 바이옴과 같은 값)
    pub biomes: [u8; 256],
    pub tiles: Vec<Tile>,
}

/// 작업 스레드가 같이 쓰는 청크 창고
#[derive(Default)]
pub struct Store {
    /// carvers 까지 끝났거나 장식된 청크
    protos: HashMap<(i32, i32), Box<Proto>>,
    /// 장식(features)이 끝난 청크
    decorated: HashSet<(i32, i32)>,
    /// 내보낸 청크 (자료는 버렸다 — 이웃이 다 장식돼 더는 안 바뀜)
    emitted: HashSet<(i32, i32)>,
}

pub struct Shared {
    pub seed: i64,
    pub dim: Dim,
    pub map_features: bool,
    store: Mutex<Store>,
    /// 구조물 시작 (폐광·지그소·신전·해저 신전) — 정품 청크 NBT 의 Starts 몫
    pub starts: piece::Starts,
    /// 요새 128개 청크 좌표 캐시 (오버월드만 채움)
    strongholds: Mutex<Option<Vec<(i32, i32)>>>,
    /// 내보낸 청크의 구조물 초기 몹 (서버 틱에서 꺼내 세움)
    elders: Mutex<Vec<(i32, i32, i32)>>,
    huts: Mutex<Vec<(i32, i32, i32)>>,
    entities: Mutex<Vec<crate::structure::endcity::EntSpawn>>,
}

/// 스레드 하나의 생성기 (잡음·바이옴 캐시는 스레드마다, 창고는 같이)
pub struct Gen {
    pub sh: Arc<Shared>,
    pub t: Terrain,
}

fn terrain_for(seed: i64, dim: Dim) -> Terrain {
    match dim {
        Dim::Overworld { large, amplified } => {
            let mut set = Settings::load(if amplified { "amplified" } else { "overworld" });
            if amplified && !set.amplified {
                set.amplified = true;
            }
            Terrain::new(seed, set, Source::overworld(seed, large))
        }
        Dim::Nether => Terrain::new(seed, Settings::load("nether"), Source::nether(seed)),
    }
}

impl Gen {
    pub fn new(seed: i64, dim: Dim, map_features: bool) -> Gen {
        let sh = Arc::new(Shared {
            seed,
            dim,
            map_features,
            store: Mutex::new(Store::default()),
            starts: piece::Starts::default(),
            strongholds: Mutex::new(None),
            elders: Mutex::new(Vec::new()),
            huts: Mutex::new(Vec::new()),
            entities: Mutex::new(Vec::new()),
        });
        Gen { t: terrain_for(seed, dim), sh }
    }
    /// 같은 창고를 쓰는 다른 스레드용
    pub fn worker(&self) -> Gen {
        Gen { sh: self.sh.clone(), t: terrain_for(self.sh.seed, self.sh.dim) }
    }

    /// 잡음 바이옴 (1/4 칸 좌표)
    pub fn noise_biome(&mut self, qx: i32, qy: i32, qz: i32) -> i32 {
        self.t.source.noise_biome(qx, qy, qz)
    }

    /// 1.16.5 요새 고리 128개 청크 좌표 (처음 한 번만 계산해 공유 캐시)
    fn stronghold_positions(&mut self) -> Vec<(i32, i32)> {
        if let Ok(g) = self.sh.strongholds.lock() {
            if let Some(ref v) = *g {
                return v.clone();
            }
        }
        let v = structure::generate_strongholds(&mut self.t.source, self.sh.seed);
        if let Ok(mut g) = self.sh.strongholds.lock() {
            *g = Some(v.clone());
        }
        v
    }

    /// /locate (xk → aag.a(cla, fx, 100, false)). name = 1.16 등록 이름 소문자 ("village" …).
    /// 세계 구조물 꺼짐·이 차원에 없는 구조물·모르는 이름이면 None.
    pub fn locate(&mut self, name: &str, x: i32, z: i32) -> Option<(i32, i32)> {
        if !self.sh.map_features {
            return None;
        }
        let kind = structure::NAMES.iter().find(|(n, _)| *n == name)?.1;
        if kind == "minecraft:stronghold" {
            let list = self.stronghold_positions();
            return structure::nearest_stronghold(&list, x, z);
        }
        let (seed, sea) = (self.sh.seed, self.t.set.sea_level);
        structure::locate(&mut self.t.source, seed, sea, kind, x, z, 100)
    }

    /// 해저 신전 엘더 가디언 초기 소환 자리 꺼내기
    pub fn take_structure_spawns(&self) -> Vec<(i32, i32, i32)> {
        self.sh.elders.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
    }

    /// 마녀 오두막 마녀 초기 소환 자리 꺼내기
    pub fn take_hut_spawns(&self) -> Vec<(i32, i32, i32)> {
        self.sh.huts.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
    }

    /// 구조물 초기 엔티티(고양이·약탈자·주민·피글린 야수 등) 꺼내기
    pub fn take_entity_spawns(&self) -> Vec<crate::structure::endcity::EntSpawn> {
        self.sh.entities.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
    }

    pub fn inside_monument(&self, x: i32, y: i32, z: i32) -> bool {
        self.sh.map_features && self.sh.starts.inside("minecraft:monument", x, y, z)
    }

    pub fn inside_hut(&self, x: i32, y: i32, z: i32) -> bool {
        self.sh.map_features && self.sh.starts.inside("minecraft:swamp_hut", x, y, z)
    }

    pub fn inside_outpost(&self, x: i32, y: i32, z: i32) -> bool {
        self.sh.map_features && self.sh.starts.inside("minecraft:pillager_outpost", x, y, z)
    }

    /// 시험용: 이 청크가 그 종류 구조물 시작이면 설정 이름 (minecraft:village_plains …)
    pub fn start_info(&mut self, kind: &str, cx: i32, cz: i32) -> Option<&'static str> {
        let kind = structure::NAMES.iter().find(|(_, k)| *k == kind)?.1;
        let (seed, sea) = (self.sh.seed, self.t.set.sea_level);
        structure::start_at(&mut self.t.source, seed, sea, kind, cx, cz).map(|s| s.configured)
    }

    /// noise → surface → carvers → liquid_carvers 까지 (정품 ChunkStatus 차례)
    fn carved(&mut self, cx: i32, cz: i32) -> Box<Proto> {
        let mut p = Box::new(Proto::new(cx, cz));
        // cho.fillFromNoise 의 수염: 오버월드에서 구조물 켬일 때 마을·약탈자 전초기지 조각 (네더 화석은 아직 없음)
        let b = if self.sh.map_features && matches!(self.sh.dim, Dim::Overworld { .. }) {
            let sh = self.sh.clone();
            jigsaw::beard_for(&sh.starts, &mut self.t, sh.seed, cx, cz)
        } else {
            jigsaw::Beard::default()
        };
        let beard = |x: i32, y: i32, z: i32| if b.is_empty() { 0.0 } else { b.value(x, y, z) };
        self.t.fill(&mut p, &beard);
        self.t.surface(&mut p);
        let (hs, seed, sea) = (self.t.hashed_seed, self.sh.seed, self.t.set.sea_level);
        carver::apply(&mut p, &mut self.t.source, hs, seed, sea, 0);
        carver::apply(&mut p, &mut self.t.source, hs, seed, sea, 1);
        p
    }

    /// 시험용: carvers 단계까지만 (정품 region 의 Status "liquid_carvers" 청크와 대조)
    pub fn carved_out(&mut self, cx: i32, cz: i32) -> Out {
        let p = self.carved(cx, cz);
        self.out(*p)
    }

    /// 장식까지 끝난 청크 하나
    pub fn chunk(&mut self, cx: i32, cz: i32) -> Out {
        {
            let mut st = self.sh.store.lock().unwrap();
            if st.emitted.remove(&(cx, cz)) {
                // 다시 달라는 청크 (서버가 저장 없이 버렸다) — 새로 만든다. 이웃이 넘겨준 장식은 잃는다 (미확인)
                st.decorated.remove(&(cx, cz));
            }
        }
        // 1) 3×3 중 장식 안 된 청크의 3×3 = 최대 5×5 를 carvers 까지
        let mut need = Vec::new();
        {
            let st = self.sh.store.lock().unwrap();
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let m = (cx + dx, cz + dz);
                    if st.decorated.contains(&m) {
                        continue;
                    }
                    for ez in -1..=1 {
                        for ex in -1..=1 {
                            let k = (m.0 + ex, m.1 + ez);
                            if !st.protos.contains_key(&k) && !st.decorated.contains(&k) && !need.contains(&k) {
                                need.push(k);
                            }
                        }
                    }
                }
            }
        }
        let mut made = Vec::with_capacity(need.len());
        for &(x, z) in &need {
            made.push(((x, z), self.carved(x, z)));
        }
        let sh = self.sh.clone();
        let mut st = sh.store.lock().unwrap();
        for (k, p) in made {
            st.protos.entry(k).or_insert(p);
        }
        // 2) 3×3 장식 (차례: z 다음 x — 정품은 적재 차례에 따름, 미확인)
        for dz in -1..=1 {
            for dx in -1..=1 {
                let m = (cx + dx, cz + dz);
                if st.decorated.contains(&m) || !st.protos.contains_key(&m) {
                    continue;
                }
                self.decorate(&mut st, m.0, m.1);
            }
        }
        // 3) 가운데 내보내기
        let p = match st.protos.remove(&(cx, cz)) {
            Some(p) => p,
            None => {
                drop(st);
                // 이미 내보내고 버린 청크인데 창고 표시가 어긋남 — 장식 없이 지형만
                let mut p = self.carved(cx, cz);
                p.status = Status::Decorated;
                return self.out(*p);
            }
        };
        st.emitted.insert((cx, cz));
        let mut p = p;
        postprocess(&st, &mut p);
        drop(st);
        self.out(*p)
    }

    fn out(&mut self, p: Proto) -> Out {
        let mut biomes = [1u8; 256];
        for qz in 0..4 {
            for qx in 0..4 {
                let b = self.t.source.noise_biome((p.cx << 2) + qx, 0, (p.cz << 2) + qz) as u8;
                for z in 0..4 {
                    for x in 0..4 {
                        biomes[((qz * 4 + z) * 16 + qx * 4 + x) as usize] = b;
                    }
                }
            }
        }
        if !p.elders.is_empty() {
            if let Ok(mut g) = self.sh.elders.lock() {
                g.extend(p.elders);
            }
        }
        if !p.huts.is_empty() {
            if let Ok(mut g) = self.sh.huts.lock() {
                g.extend(p.huts);
            }
        }
        if !p.entities.is_empty() {
            if let Ok(mut g) = self.sh.entities.lock() {
                g.extend(p.entities);
            }
        }
        Out { blocks: p.blocks, biomes, tiles: p.tiles }
    }

    /// FEATURES 단계 (ChunkStatus.FEATURES): 높이표 넷을 채우고 장식, 끝나면 상태를 바꾼다
    fn decorate(&mut self, st: &mut Store, cx: i32, cz: i32) {
        let mut chunks: Vec<Option<Box<Proto>>> = Vec::with_capacity(9);
        for dz in -1..=1 {
            for dx in -1..=1 {
                chunks.push(st.protos.remove(&(cx + dx, cz + dz)));
            }
        }
        {
            let c = chunks[4].as_mut().unwrap();
            c.prime(&[Hm::MotionBlocking, Hm::MotionBlockingNoLeaves, Hm::OceanFloor, Hm::WorldSurface]);
        }
        let mut reg = Region { cx, cz, chunks };
        let seed = self.sh.seed;
        let mf = self.sh.map_features;
        let sh = self.sh.clone();
        feature::decorate(&mut Ctx { reg: &mut reg, t: &mut self.t, seed, map_features: mf, starts: &sh.starts }, cx, cz);
        let Region { mut chunks, .. } = reg;
        chunks[4].as_mut().unwrap().status = Status::Decorated;
        let mut i = 0;
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some(p) = chunks[i].take() {
                    st.protos.insert((cx + dx, cz + dz), p);
                }
                i += 1;
            }
        }
        st.decorated.insert((cx, cz));
    }
}

/// cgr LevelChunk.postProcessGeneration — 표시된 칸마다 Block.updateFromNeighbourShapes (이웃은 창고의 청크, 이미 내보낸 청크는 공기로 봄 — 미확인)
fn postprocess(st: &Store, p: &mut Proto) {
    if p.post.is_empty() {
        return;
    }
    let list = std::mem::take(&mut p.post);
    for (x, y, z) in list {
        let s = p.get(x, y, z);
        let n = {
            let pr: &Proto = p;
            let get = |gx: i32, gy: i32, gz: i32| -> S {
                let (ccx, ccz) = (gx >> 4, gz >> 4);
                if ccx == pr.cx && ccz == pr.cz {
                    pr.get(gx, gy, gz)
                } else {
                    st.protos.get(&(ccx, ccz)).map(|o| o.get(gx, gy, gz)).unwrap_or(0)
                }
            };
            piece::update_shape(s, (x, y, z), &get)
        };
        if n != s {
            p.set(x, y, z, n);
        }
    }
}

/// bsr/aay WorldGenRegion — 가운데와 둘레 8 청크
pub struct Region {
    pub cx: i32,
    pub cz: i32,
    chunks: Vec<Option<Box<Proto>>>,
}

impl Region {
    #[inline]
    fn idx(&self, x: i32, z: i32) -> Option<usize> {
        let (dx, dz) = ((x >> 4) - self.cx + 1, (z >> 4) - self.cz + 1);
        if (0..3).contains(&dx) && (0..3).contains(&dz) {
            Some((dz * 3 + dx) as usize)
        } else {
            None
        }
    }
    pub fn get(&self, x: i32, y: i32, z: i32) -> S {
        match self.idx(x, z).and_then(|i| self.chunks[i].as_ref()) {
            Some(c) => c.get(x, y, z),
            None => 0,
        }
    }
    /// aay.a(fx, ceh, int, int) setBlock — 정품은 영역 밖이면 예외 (여기서는 버림)
    pub fn set(&mut self, x: i32, y: i32, z: i32, s: S) {
        if let Some(c) = self.idx(x, z).and_then(|i| self.chunks[i].as_mut()) {
            let old = c.set(x, y, z, s);
            // 블록 엔티티 블록이 없어지면 기록도 지운다
            if old != s && !c.tiles.is_empty() {
                c.tiles.retain(|t| !(t.x == x && t.y == y && t.z == z));
            }
        }
    }
    /// aay.a(chn.a, x, z) getHeight — 그 청크 높이표 (첫 빈 칸)
    pub fn height(&mut self, t: Hm, x: i32, z: i32) -> i32 {
        match self.idx(x, z).and_then(|i| self.chunks[i].as_mut()) {
            Some(c) => c.height(t, x, z),
            None => 0,
        }
    }
    pub fn add_tile(&mut self, t: Tile) {
        if let Some(c) = self.idx(t.x, t.z).and_then(|i| self.chunks[i].as_mut()) {
            c.tiles.retain(|o| !(o.x == t.x && o.y == t.y && o.z == t.z));
            c.tiles.push(t);
        }
    }
    /// 해저 신전 엘더 가디언 초기 소환 자리 기록 (해당 청크에 저장)
    pub fn add_elder(&mut self, x: i32, y: i32, z: i32) {
        if let Some(c) = self.idx(x, z).and_then(|i| self.chunks[i].as_mut()) {
            c.elders.push((x, y, z));
        }
    }
    /// 마녀 오두막 마녀 초기 소환 자리 기록 (해당 청크에 저장)
    pub fn add_hut(&mut self, x: i32, y: i32, z: i32) {
        if let Some(c) = self.idx(x, z).and_then(|i| self.chunks[i].as_mut()) {
            c.huts.push((x, y, z));
        }
    }
    /// 구조물 초기 엔티티 기록 (해당 청크에 저장)
    pub fn add_entity(&mut self, e: crate::structure::endcity::EntSpawn) {
        let (x, z) = (e.x.floor() as i32, e.z.floor() as i32);
        if let Some(c) = self.idx(x, z).and_then(|i| self.chunks[i].as_mut()) {
            c.entities.push(e);
        }
    }
    /// 그 자리 블록 엔티티 기록 (getBlockEntity)
    pub fn tile_mut(&mut self, x: i32, y: i32, z: i32) -> Option<&mut Tile> {
        let i = self.idx(x, z)?;
        self.chunks[i].as_mut()?.tiles.iter_mut().find(|t| t.x == x && t.y == y && t.z == z)
    }
    /// cfw.e(fx) markPosForPostprocessing — 그 청크가 내보낼 때 모양을 고친다
    pub fn mark_post(&mut self, x: i32, y: i32, z: i32) {
        if let Some(c) = self.idx(x, z).and_then(|i| self.chunks[i].as_mut()) {
            c.post.push((x, y, z));
        }
    }
    pub fn center(&self) -> &Proto {
        self.chunks[4].as_ref().unwrap()
    }
    pub fn in_region(&self, x: i32, z: i32) -> bool {
        self.idx(x, z).is_some()
    }
}

/// 장식 단계 문맥 (영역 + 이 스레드의 잡음/바이옴)
pub struct Ctx<'a> {
    pub reg: &'a mut Region,
    pub t: &'a mut Terrain,
    pub seed: i64,
    pub map_features: bool,
    pub starts: &'a piece::Starts,
}

impl Ctx<'_> {
    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> S {
        self.reg.get(x, y, z)
    }
    #[inline]
    pub fn set(&mut self, x: i32, y: i32, z: i32, s: S) {
        self.reg.set(x, y, z, s)
    }
    pub fn height(&mut self, t: Hm, x: i32, z: i32) -> i32 {
        self.reg.height(t, x, z)
    }
    /// 블록 자리 바이옴 (BiomeManager 흐린 확대)
    pub fn biome(&mut self, x: i32, y: i32, z: i32) -> &'static biomes::Biome {
        let hs = self.t.hashed_seed;
        biomes::get(self.t.source.block_biome(hs, x, y, z))
    }
    pub fn sea(&self) -> i32 {
        self.t.set.sea_level
    }
    /// cfy.e getGenDepth
    pub fn depth(&self) -> i32 {
        self.t.set.height
    }
    /// bsc.a(fx, Predicate) isStateAtPosition
    pub fn is_air(&self, x: i32, y: i32, z: i32) -> bool {
        states::is_air(self.get(x, y, z))
    }
}

/// 장식 단계의 난수 (WorldgenRandom)
pub type R = WRand;
