//! isrv-worldgen — 마인크래프트 1.8.9 정품과 같은 시드 → 같은 결과를 내는 월드 생성기.
//!
//! - [`Generator::gen_chunk`]: 지형(밀도 잡음·바이옴 표면·동굴·협곡). 이웃 없이 청크 하나로 끝난다.
//! - [`Generator::populate`]: 장식(광석·호수·던전·나무·꽃·풀·눈…). 정품처럼 (cx,cz)~(cx+1,cz+1) 네 청크에 걸쳐
//!   쓰므로 [`WorldAccess`] 로 월드를 빌려 받는다.
//!
//! 블록 상태는 `id << 4 | meta` (u16), 청크 배열 색인은 `y << 8 | z << 4 | x`.
//! 자세한 내용·정품과 다른 점은 docs/lanes/rsingle-gen.md.

pub mod biome;
pub mod blocks;
mod blocks_table;
pub mod carve;
pub mod feature;
pub mod flat;
pub mod genworld;
pub mod layer;
pub mod end;
pub mod mathh;
pub mod memworld;
pub mod nether;
pub mod noise;
pub mod overworld;
pub mod populate;
pub mod primer;
pub mod rand;
pub mod settings;
pub mod structure;
pub mod surface;
pub mod vanilla;
/// 1.16.5 세계 생성 (레인 wg1165 — isrv 1.16.5 모드 전용)
pub mod v116;

pub use memworld::MemWorld;
pub use settings::Settings;

/// 월드 종류 (level-type)
#[derive(Clone, Debug, PartialEq)]
pub enum WorldType {
    Default,
    /// 평지 — 정품 generator-settings 문자열 (예: "3;minecraft:bedrock,2*minecraft:dirt,minecraft:grass;1;village")
    Flat(String),
    LargeBiomes,
    Amplified,
    /// default_1_1
    Default11,
    /// customized — JSON 설정 문자열
    Customized(String),
}

/// 청크 하나의 결과
#[derive(Clone)]
pub struct Chunk {
    /// id<<4|meta, 색인 y<<8 | z<<4 | x
    pub blocks: Box<[u16; 16 * 256 * 16]>,
    /// 바이옴 id, 색인 z<<4 | x
    pub biomes: [u8; 256],
    /// 정품 heightMap (빛 불투명도 != 0 인 가장 높은 블록 y + 1), 색인 z<<4 | x
    pub heightmap: [i32; 256],
}

impl Chunk {
    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        self.blocks[((y as usize) << 8) | ((z as usize) << 4) | x as usize]
    }
    pub fn recompute_heightmap(&mut self) {
        for z in 0..16 {
            for x in 0..16 {
                let mut h = 0;
                for y in (0..256).rev() {
                    if blocks::opacity(self.get(x, y, z)) != 0 {
                        h = y + 1;
                        break;
                    }
                }
                self.heightmap[(z * 16 + x) as usize] = h;
            }
        }
    }
}

/// 장식 단계가 월드를 읽고 쓰는 창구. 정품 World 의 필요한 부분만.
///
/// 좌표는 월드 좌표. 장식은 (cx,cz) 청크의 +8 오프셋 기준으로 대부분 (cx..cx+1, cz..cz+1) 네 청크 안을 건드리지만
/// 큰 나무 등은 조금 넘칠 수 있다 — 정품은 없는 청크를 그 자리에서 생성(장식 없이)한다. 구현체도 그렇게 하면 된다.
pub trait WorldAccess {
    fn get_block(&mut self, x: i32, y: i32, z: i32) -> u16;
    /// 정품 setBlockState(…, flag 2) — 높이표 갱신은 구현체 몫 (MemWorld 참고)
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u16);
    /// heightMap 값 (World.getHeight)
    fn height(&mut self, x: i32, z: i32) -> i32;
    /// 그 칸 바이옴 id (청크가 있으면 청크 바이옴 배열)
    fn biome(&mut self, x: i32, z: i32) -> u8;
    /// 하늘빛 > 0 인가 (호수 바닥 풀 바꾸기에서만 씀). 기본: 그 칸이 높이표 이상
    fn sky_visible(&mut self, x: i32, y: i32, z: i32) -> bool {
        y >= self.height(x, z)
    }
    /// World.isAreaLoaded (블록 좌표, 양끝 포함) — 잎 check_decay 표시에서만 씀. 기본: 늘 적재됨
    fn area_loaded(&mut self, _x0: i32, _z0: i32, _x1: i32, _z1: i32) -> bool {
        true
    }
    /// 블록 엔티티 내용 (구조물·던전 상자 전리품, 몹 생성기). 기본: 버림
    fn set_tile(&mut self, _x: i32, _y: i32, _z: i32, _tile: structure::Tile) {}
    /// World.forceBlockUpdateTick — 장식 내부용 ([`genworld::GenWorld`] 가 구현). 구현체는 비워 두면 된다
    fn force_update_tick(&mut self, _x: i32, _y: i32, _z: i32, _block: u16) {}
    /// 네더 장식 중 없는 청크의 지형을 새로 만들었으면 그 provideChunk 가 남긴 공유 Random (정품 anw.j 다시 심기). 기본: 없음
    fn take_reseed(&mut self) -> Option<rand::JavaRandom> {
        None
    }
    /// 네더(WorldProvider.doesWaterVaporize) — 용암이 한 칸씩 흐른다 (agl: 겉세계 2). 기본: 아님
    fn nether(&self) -> bool {
        false
    }
}

pub struct Generator {
    pub seed: i64,
    pub kind: WorldType,
    inner: Inner,
    /// 구조물 생성 (level.dat MapFeatures). 지금은 폐광만 — docs 참고
    pub map_features: bool,
    /// 구조물 시작점 맵 — 지형(provideChunk)이 채우고 장식이 쓴다. 지형용·장식용 Generator 가 나눠 가진다 ([`Generator::share_structures`])
    structures: std::sync::Arc<SharedStructures>,
    /// 1.7.10 세계 ([`Generator::new_ver`]) — 같은 세계의 지형용 Generator 를 새로 만들 때 이어받는다
    pub legacy17: bool,
}

/// 장식(구조물 짓기) 중에 지형 생성이 끼어들면 맵을 잠근 채라 시작점 등록을 미뤄 둔다
pub struct SharedStructures {
    s: std::sync::Mutex<structure::Structures>,
    pending: std::sync::Mutex<Vec<(i32, i32)>>,
}

enum Inner {
    Overworld(Box<overworld::Overworld>),
    Flat(Box<flat::Flat>),
    /// 정품 anw ChunkProviderHell
    Nether(Box<nether::Nether>),
    /// 정품 anu ChunkProviderEnd
    End(Box<end::End>),
}

impl Generator {
    pub fn new(seed: i64, kind: WorldType) -> Self {
        Self::new_ver(seed, kind, false)
    }

    /// `legacy17` = 1.7.10 세계 (isrv 버전 사슬, docs/lanes/isrv-versions.md §5.6): 1.8 에만 있는 장식을 끈다 —
    /// 1.8 BiomeDecorator(ady 장식기)의 화강암·섬록암·안산암 광맥 단계(1.7.10 aez.a 에는 그 호출이 없다 → 개수 0 이면 난수도 안 씀)와
    /// 바다 유적(1.8 StructureOceanMonument — 1.7 에 없음). 나머지 지형 설정 기본값은 1.7 상수와 같다.
    pub fn new_ver(seed: i64, kind: WorldType, legacy17: bool) -> Self {
        Self::new_ver2(seed, kind, legacy17, false)
    }

    /// ---- fix12s-struct ---- `v112` = 1.12.2 세계: 사원 목록에 이글루(얼음 평원·차가운 타이가), 삼림 대저택, 사막·늪 화석
    pub fn new_ver2(seed: i64, kind: WorldType, legacy17: bool, v112: bool) -> Self {
        let mut settings = match &kind {
            WorldType::Customized(s) => Settings::from_json(s),
            _ => Settings::default(),
        };
        if legacy17 {
            settings.granite.count = 0;
            settings.diorite.count = 0;
            settings.andesite.count = 0;
            settings.use_monuments = false;
            settings.legacy17 = true;
            // 1.7.10 aia 광맥 (ase 크기, 개수): 흙 (32,20)·자갈 (32,10)·석탄 16·철 8·금 8·레드스톤 7·다이아 7·청금 6.
            // 맞춤 세계(Customized)는 1.7 에 없어서 기본 세계만 바꾼다.
            if !matches!(kind, WorldType::Customized(_)) {
                settings.dirt.size = 32;
                settings.dirt.count = 20;
                settings.gravel.size = 32;
                settings.gravel.count = 10;
                settings.coal.size = 16;
                settings.iron.size = 8;
                settings.gold.size = 8;
                settings.redstone.size = 7;
                settings.diamond.size = 7;
                settings.lapis.size = 6;
            }
        }
        settings.v112 = v112;
        let inner = match &kind {
            WorldType::Flat(s) => Inner::Flat(Box::new(flat::Flat::new(seed, s))),
            _ => {
                let (bs, rs) = match &kind {
                    WorldType::Customized(_) => (settings.biome_size, settings.river_size),
                    _ => (4, 4),
                };
                let fixed = match &kind {
                    WorldType::Customized(_) => settings.fixed_biome,
                    _ => -1,
                };
                let (g, i) = layer::build(seed, &kind, bs, rs, fixed);
                let biomes = overworld::Biomes { gen_layer: g, index: i };
                Inner::Overworld(Box::new(overworld::Overworld::new(seed, settings.clone(), kind == WorldType::Amplified, biomes)))
            }
        };
        // 구조물 쪽 바이옴 레이어 (평지는 구조물을 아직 안 만든다)
        let sbiomes = match &kind {
            WorldType::Flat(_) => None,
            _ => {
                let (bs, rs, fixed) = match &kind {
                    WorldType::Customized(_) => (settings.biome_size, settings.river_size, settings.fixed_biome),
                    _ => (4, 4, -1),
                };
                let (g, i) = layer::build(seed, &kind, bs, rs, fixed);
                Some(overworld::Biomes { gen_layer: g, index: i })
            }
        };
        let mut st = structure::Structures::new(seed, &settings, sbiomes);
        // ---- fix12s-struct ---- 1.12 삼림 대저택: 시작점이 그 청크 지형(setBlocksInChunk)을 따로 만든다 — 같은 시드로 지형 생성기 하나 더
        if st.use_mansions && !matches!(kind, WorldType::Flat(_)) {
            let (bs, rs, fixed) = match &kind {
                WorldType::Customized(_) => (settings.biome_size, settings.river_size, settings.fixed_biome),
                _ => (4, 4, -1),
            };
            let (g, i) = layer::build(seed, &kind, bs, rs, fixed);
            st.set_terrain(overworld::Overworld::new(seed, settings.clone(), kind == WorldType::Amplified, overworld::Biomes { gen_layer: g, index: i }));
        }
        let structures = std::sync::Arc::new(SharedStructures { s: std::sync::Mutex::new(st), pending: Default::default() });
        Generator { seed, kind, inner, map_features: true, structures, legacy17 }
    }

    /// 네더 (DIM-1) — 정품 anw ChunkProviderHell(world, mapFeatures, seed)
    pub fn nether(seed: i64, map_features: bool) -> Self {
        let mut g = Generator::new_flatless(seed);
        g.inner = Inner::Nether(Box::new(nether::Nether::new(seed, map_features)));
        g.map_features = map_features;
        g
    }
    /// 엔드 (DIM1) — 정품 anu ChunkProviderEnd(world, seed)
    pub fn end(seed: i64) -> Self {
        let mut g = Generator::new_flatless(seed);
        g.inner = Inner::End(Box::new(end::End::new(seed)));
        g
    }
    /// ---- fix12s-content ---- 1.12.2 엔드 (azf ChunkGeneratorEnd — 바깥 섬·코러스·끝 관문·1.9 기둥)
    pub fn end_v112(seed: i64) -> Self {
        let mut g = Generator::new_flatless(seed);
        g.inner = Inner::End(Box::new(end::End::new_v112(seed)));
        g
    }
    fn new_flatless(seed: i64) -> Self {
        let structures = std::sync::Arc::new(SharedStructures { s: std::sync::Mutex::new(structure::Structures::new(seed, &Settings::default(), None)), pending: Default::default() });
        Generator { seed, kind: WorldType::Default, inner: Inner::Flat(Box::new(flat::Flat::new(seed, ""))), map_features: false, structures, legacy17: false }
    }
    /// 네더 생성기 (공유 Random·요새 맵을 직접 다룰 때)
    pub fn as_nether(&mut self) -> Option<&mut nether::Nether> {
        match &mut self.inner {
            Inner::Nether(n) => Some(n),
            _ => None,
        }
    }
    pub fn as_end(&mut self) -> Option<&mut end::End> {
        match &mut self.inner {
            Inner::End(n) => Some(n),
            _ => None,
        }
    }

    /// 다른 Generator 와 구조물 시작점 맵을 나눠 쓴다 (정품은 생성기 하나 — 지형용/장식용으로 나눈 쪽이 부른다)
    pub fn share_structures(&mut self, other: &Generator) {
        self.structures = other.structures.clone();
        // ---- fix12s-struct ---- 엔드 도시 시작점 맵
        if let (Inner::End(a), Inner::End(b)) = (&mut self.inner, &other.inner) {
            if b.cities.is_some() {
                a.cities = b.cities.clone();
            }
        }
        if let (Inner::Nether(a), Inner::Nether(b)) = (&mut self.inner, &other.inner) {
            if let (Some(fa), Some(fb)) = (&mut a.fortress, &b.fortress) {
                fa.share(fb);
            }
        }
    }

    /// 진단용: 바이옴 객체에 남는 장식 상태(큰나무 heightLimit·큰버섯 종류)를 비운다.
    /// 정품은 월드 생성기 하나가 이 값을 계속 들고 있다(`ady.aB`/`aeb.v` 필드) — 장식 병렬화 조사에서
    /// 청크마다 상태를 새로 두면 결과가 달라지는지 재는 데 쓴다 (docs/lanes/rs-popres.md).
    pub fn reset_deco_state(&mut self) {
        if let Inner::Overworld(o) = &mut self.inner {
            o.deco = Default::default();
        }
    }

    /// 진단용: 지금 남아 있는 바이옴 객체 장식 상태 (docs/lanes/rs-popres.md)
    pub fn deco_state(&self) -> Option<&crate::populate::DecoState> {
        match &self.inner {
            Inner::Overworld(o) => Some(&o.deco),
            _ => None,
        }
    }

    /// aoa.a(amy,int,int) recreateStructures — 저장된 청크를 읽었을 때 둘레 시작점 등록 (지형은 안 만듦)
    pub fn recreate_structures(&mut self, cx: i32, cz: i32) {
        if let Inner::End(e) = &mut self.inner {
            if self.map_features {
                e.register_cities(cx, cz);
            }
            return;
        }
        if let Inner::Nether(n) = &mut self.inner {
            if let Some(f) = &mut n.fortress {
                f.provide(cx, cz);
            }
            return;
        }
        if self.map_features && matches!(self.inner, Inner::Overworld(_)) {
            match self.lock_structures() {
                Some(mut g) => g.provide(cx, cz),
                None => self.structures.pending.lock().unwrap().push((cx, cz)),
            }
        }
    }

    fn lock_structures(&self) -> Option<std::sync::MutexGuard<'_, structure::Structures>> {
        let mut g = self.structures.s.try_lock().ok()?;
        let pend: Vec<_> = std::mem::take(&mut *self.structures.pending.lock().unwrap());
        for (x, z) in pend {
            g.provide(x, z);
        }
        g.mansions.last_new = None;
        Some(g)
    }

    /// 지형만 (정품 provideChunk 의 블록 부분)
    pub fn gen_chunk(&mut self, cx: i32, cz: i32) -> Chunk {
        let (p, biomes) = match &mut self.inner {
            Inner::Overworld(o) => o.provide(cx, cz),
            Inner::Flat(f) => f.provide(cx, cz),
            Inner::Nether(n) => (n.provide(cx, cz), [8; 256]),
            Inner::End(e) => (e.provide(cx, cz), [9; 256]),
        };
        let mut c = Chunk { blocks: p.data, biomes, heightmap: [0; 256] };
        c.recompute_heightmap();
        let mut mansion_new = None;
        // ---- fix12s-struct ---- azf.a provideChunk: 지형 뒤 엔드 도시 generate (시작점 등록)
        if self.map_features {
            if let Inner::End(e) = &mut self.inner {
                e.register_cities(cx, cz);
            }
        }
        if self.map_features && matches!(self.inner, Inner::Overworld(_)) {
            match self.lock_structures() {
                Some(mut g) => {
                    g.provide(cx, cz);
                    mansion_new = g.mansions.last_new.take();
                }
                None => self.structures.pending.lock().unwrap().push((cx, cz)),
            }
        }
        // ---- fix12s-struct ---- 정품 1.12 aze.a(int,int): 청크 바이옴 바이트는 마지막에 this.D 에서 — 그 사이 대저택 시작점이
        // setBlocksInChunk 로 this.D 를 그 청크의 생성 레이어 10×10 으로 덮어쓰므로 앞 100 칸이 바뀐다 (정품 그대로 옮김)
        if let (Some((mx, mz)), Inner::Overworld(o)) = (mansion_new, &mut self.inner) {
            for (k, b) in o.biomes.for_generation(mx * 4 - 2, mz * 4 - 2, 10, 10).iter().enumerate() {
                c.biomes[k] = b.id as u8;
            }
        }
        c
    }

    /// ---- isrv12b ---- 요새 조각 안인가 (1.12 발전 과제 follow_ender_eye)
    pub fn inside_stronghold(&self, x: i32, y: i32, z: i32) -> bool {
        if !self.map_features || !matches!(self.inner, Inner::Overworld(_)) {
            return false;
        }
        self.structures.s.lock().is_ok_and(|g| g.inside_stronghold(x, y, z))
    }

    /// ChunkProviderGenerate.getStrongholdGen("Stronghold") — 엔더의 눈 (겉세계·구조물 켬일 때만)
    pub fn closest_stronghold(&self, x: i32, y: i32, z: i32) -> Option<(i32, i32, i32)> {
        if !self.map_features || !matches!(self.inner, Inner::Overworld(_)) {
            return None;
        }
        let mut g = self.structures.s.lock().ok()?;
        let pend: Vec<_> = std::mem::take(&mut *self.structures.pending.lock().unwrap());
        for (px, pz) in pend {
            g.provide(px, pz);
        }
        g.closest_stronghold(x, y, z)
    }

    /// ---- iscmd ---- 1.12.2 /locate: 겉세계 aym.a(amu,String,et,boolean) — Village·Temple·Monument·Mineshaft (Stronghold 는 closest_stronghold),
    /// 네더 ayt.a — Fortress. 구조물 꺼짐·다른 차원·모르는 이름이면 None (정품 commands.locate.failure)
    pub fn locate12(&self, name: &str, x: i32, z: i32) -> Option<(i32, i32, i32)> {
        if !self.map_features {
            return None;
        }
        match (&self.inner, name) {
            // ---- fix12s-struct ---- 엔드 azf.a(…"EndCity"…) — &mut 가 필요해 locate12_mut 로
            (Inner::End(_), "EndCity") => None,
            (Inner::Nether(_), "Fortress") => structure::spiral1000(x, z, |i, j| structure::fortress_at12(self.seed, i, j)),
            (Inner::Overworld(_), "Mineshaft") => self.structures.s.lock().ok()?.locate_mineshaft12(x, z),
            (Inner::Overworld(_), "Village" | "Temple" | "Monument") => self.structures.s.lock().ok()?.locate12(name, x, z),
            _ => None,
        }
    }

    /// ---- fix12s-struct ---- /locate 중 생성기 상태를 쓰는 것 (EndCity: 지형 계산 버퍼)
    pub fn locate12_mut(&mut self, name: &str, x: i32, z: i32) -> Option<(i32, i32, i32)> {
        if !self.map_features {
            return None;
        }
        match (&mut self.inner, name) {
            (Inner::End(e), "EndCity") => e.locate_city(x, z),
            (Inner::Overworld(_), "Mansion") => self.structures.s.lock().ok()?.locate_mansion(x, z),
            _ => self.locate12(name, x, z),
        }
    }

    /// 1:1 바이옴 (정품 getBiomeGenAt / voronoi 레이어)
    pub fn biomes_at(&mut self, x: i32, z: i32, w: i32, h: i32) -> Vec<u8> {
        match &mut self.inner {
            Inner::Overworld(o) => o.biomes.block(x, z, w, h).iter().map(|b| b.id as u8).collect(),
            Inner::Flat(f) => vec![f.biome as u8; (w * h) as usize],
            Inner::Nether(_) => vec![8; (w * h) as usize],
            Inner::End(_) => vec![9; (w * h) as usize],
        }
    }

    /// 장식 단계 (정품 populate(cx,cz)). 정품은 (cx,cz),(cx+1,cz),(cx,cz+1),(cx+1,cz+1) 이 모두 생성돼 있을 때 부른다.
    pub fn populate(&mut self, cx: i32, cz: i32, world: &mut impl WorldAccess) {
        match &mut self.inner {
            Inner::Overworld(o) => {
                let st = if self.map_features { Some(self.structures.clone()) } else { None };
                populate::populate_overworld(o, cx, cz, world, st.as_deref())
            }
            Inner::Flat(f) => f.populate(cx, cz, world),
            Inner::Nether(n) => n.populate(cx, cz, world),
            Inner::End(e) => e.populate(cx, cz, world),
        }
    }

    /// WorldChunkManager.findBiomePosition — 1/4 해상도 바이옴 중 `ids` 에 드는 칸을 rand 로 하나 고름
    pub fn find_biome_position(&mut self, x: i32, z: i32, range: i32, ids: &[i32], r: &mut rand::JavaRandom) -> Option<(i32, i32)> {
        let Inner::Overworld(o) = &mut self.inner else { return None };
        let (i, j, k, l) = ((x - range) >> 2, (z - range) >> 2, (x + range) >> 2, (z + range) >> 2);
        let (w, h) = (k - i + 1, l - j + 1);
        let a = o.biomes.gen_layer.get_ints(i, j, w, h);
        let mut pos = None;
        let mut n = 0;
        for (m, &b) in a.iter().enumerate() {
            let m = m as i32;
            let (px, pz) = ((i + m % w) << 2, (j + m / w) << 2);
            if ids.contains(&b) && (pos.is_none() || r.next_int_n(n + 1) == 0) {
                pos = Some((px, pz));
                n += 1;
            }
        }
        pos
    }

    pub fn sea_level(&self) -> i32 {
        match &self.inner {
            Inner::Overworld(o) => o.settings.sea_level,
            Inner::Flat(f) => f.sea_level,
            Inner::Nether(_) => 63,
            Inner::End(_) => 63,
        }
    }

    /// 해저 신전 조각이 남긴 엘더 자리 (서버 몹 레인이 가져간다)
    pub fn take_structure_spawns(&mut self) -> Vec<(i32, i32, i32)> {
        match self.structures.s.lock() {
            Ok(mut s) => s.take_monument_spawns(),
            Err(_) => Vec::new(),
        }
    }

    /// ---- fix12s-struct ---- 1.12 구조물 틀이 세울 엔티티 (이글루·대저택)
    pub fn take_entity_spawns(&mut self) -> Vec<structure::endcity::EntSpawn> {
        match self.structures.s.lock() {
            Ok(mut s) => std::mem::take(&mut s.entity_spawns),
            Err(_) => Vec::new(),
        }
    }

    /// 마녀 오두막이 세운 마녀 자리 (서버 몹 레인이 가져간다)
    pub fn take_hut_spawns(&mut self) -> Vec<(i32, i32, i32)> {
        match self.structures.s.lock() {
            Ok(mut s) => s.take_hut_spawns(),
            Err(_) => Vec::new(),
        }
    }

    /// aqm.a(cj) — 마녀 오두막 안인가 (몹 스폰 표)
    pub fn inside_hut(&mut self, x: i32, y: i32, z: i32) -> bool {
        match self.structures.s.lock() {
            Ok(s) => s.inside_hut(x, y, z),
            Err(_) => false,
        }
    }

    /// aqq.a(adm, cj) isPositionInStructure — 해저 신전 조각 상자 안인가 (몹 스폰 표)
    pub fn inside_monument(&mut self, x: i32, y: i32, z: i32) -> bool {
        match self.structures.s.lock() {
            Ok(s) => s.inside_monument(x, y, z),
            Err(_) => false,
        }
    }
}

impl SharedStructures {
    fn populate<W: WorldAccess>(&self, w: &mut W, r: &mut rand::JavaRandom, cx: i32, cz: i32) -> bool {
        let mut g = self.s.lock().unwrap();
        let pend: Vec<_> = std::mem::take(&mut *self.pending.lock().unwrap());
        for (x, z) in pend {
            g.provide(x, z);
        }
        g.populate(w, r, cx, cz)
    }
}
