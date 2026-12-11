//! 네더·엔드 생성기 어댑터 (isrv-worldgen 의 정품 anw ChunkProviderHell · aob ChunkProviderEnd)
//!
//! 네더는 지형과 장식이 Random 하나(anw.j)를 같이 쓴다: 지형 생성(provideChunk)이 끝난 상태를 장식 생성기에 옮기고,
//! 장식 중 새 청크를 만들면 그 상태를 [`isrv_worldgen::WorldAccess::take_reseed`] 로 장식 쪽에 건넨다.
//! 지형용·장식용 Generator 를 나누는 까닭은 gen_vanilla.rs 와 같다 (장식 잠금 중에도 지형을 만들 수 있게).

use crate::gen::{BlockAccess, ChunkGen, GenChunk};
use isrv_worldgen::end::Spawn;
use isrv_worldgen::rand::JavaRandom;
use isrv_worldgen::structure::fortress::Fortress;
use isrv_worldgen::structure::Tile;
use isrv_worldgen::{Generator, WorldAccess};
use std::sync::{Arc, Mutex};

/// 차원 생성기가 서버 본체에 건네는 손잡이 (몹 스폰 표의 요새 판정, 엔드 수정·용 세우기)
#[derive(Default, Clone)]
pub struct Hooks {
    /// 네더 요새 시작점 맵 (aqi — 지형 쪽과 같은 맵)
    pub fortress: Option<Arc<Mutex<isrv_worldgen::structure::fortress::MapGen>>>,
    /// 엔드 장식이 세운 엔티티 (엔더 수정·엔더 드래곤) — end.rs 가 틱마다 꺼내 세운다
    pub end_spawns: Option<Arc<Mutex<Vec<Spawn>>>>,
}

impl Hooks {
    /// aqi.b(cj) / aqq.a — 요새 조각 안인가 (네더 스폰 표: 요새면 블레이즈·피그맨·위더 스켈레톤·마그마 큐브)
    pub fn in_fortress(&self, x: i32, y: i32, z: i32) -> bool {
        self.fortress.as_ref().is_some_and(|f| f.lock().map(|g| g.inside_piece(x, y, z)).unwrap_or(false))
    }
    /// aqq.a(adm, cj) isPositionInStructure — 요새 시작점 전체 상자 안인가
    pub fn in_fortress_bounds(&self, x: i32, y: i32, z: i32) -> bool {
        self.fortress.as_ref().is_some_and(|f| f.lock().map(|g| g.inside_bounds(x, y, z)).unwrap_or(false))
    }
}

pub fn for_dim(dim: i32, seed: i64, map_features: bool) -> (Box<dyn ChunkGen>, Hooks) {
    match dim {
        // ---- wg1165 ---- 1.16.5 서버의 네더는 1.16 생성기 (요새 손잡이는 아직 없음 — 미확인)
        -1 if crate::ver::current() == crate::ver::SrvVer::V1_16_5 => (Box::new(crate::gen116::Gen116::nether(seed, map_features)), Hooks::default()),
        -1 => {
            let main = Generator::nether(seed, map_features);
            let mut terrain = Generator::nether(seed, map_features);
            terrain.share_structures(&main);
            let mut main = main;
            let fortress = main.as_nether().and_then(|n| n.fortress.as_ref().map(|f: &Fortress| f.mg.clone()));
            let g = NetherGen { main: Mutex::new(main), terrain: Mutex::new(terrain), reseed: Arc::new(Mutex::new(None)) };
            (Box::new(g), Hooks { fortress, end_spawns: None })
        }
        _ => {
            let spawns = Arc::new(Mutex::new(Vec::new()));
            // ---- fix12s-content ---- 1.12.2 이상 서버는 1.9 엔드 (azf — 바깥 섬·코러스·끝 관문·1.9 기둥)
            let v112 = crate::ver::current().v19();
            let mk = move || {
                let mut g = if v112 { Generator::end_v112(seed) } else { Generator::end(seed) };
                // ---- fix12s-struct ---- azf.m mapFeatures (엔드 도시)
                g.map_features = map_features;
                g
            };
            crate::v1122::structgen::init();
            let main = mk();
            let mut terrain = mk();
            terrain.share_structures(&main);
            let g = EndGen { seed, v112, main: Mutex::new(main), terrain: Mutex::new(terrain), spawns: spawns.clone() };
            (Box::new(g), Hooks { fortress: None, end_spawns: Some(spawns) })
        }
    }
}

struct NetherGen {
    main: Mutex<Generator>,
    terrain: Mutex<Generator>,
    /// 장식 중 새 청크의 provideChunk 가 남긴 Random
    reseed: Arc<Mutex<Option<JavaRandom>>>,
}

struct EndGen {
    seed: i64,
    v112: bool,
    main: Mutex<Generator>,
    terrain: Mutex<Generator>,
    spawns: Arc<Mutex<Vec<Spawn>>>,
}

/// 본체 BlockAccess → 생성기 WorldAccess
struct Adapter<'a> {
    w: &'a mut dyn BlockAccess,
    reseed: Option<&'a Mutex<Option<JavaRandom>>>,
    nether: bool,
}

impl WorldAccess for Adapter<'_> {
    fn get_block(&mut self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        self.w.ensure(x >> 4, z >> 4);
        self.w.get(x, y, z)
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u16) {
        if !(0..256).contains(&y) {
            return;
        }
        self.w.ensure(x >> 4, z >> 4);
        self.w.set(x, y, z, state)
    }
    fn height(&mut self, x: i32, z: i32) -> i32 {
        self.w.height(x, z)
    }
    fn biome(&mut self, x: i32, z: i32) -> u8 {
        self.w.biome(x, z).unwrap_or(if self.nether { 8 } else { 9 })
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
        self.w.set_tile(crate::gen_vanilla::tile_nbt(x, y, z, &t));
    }
    fn take_reseed(&mut self) -> Option<JavaRandom> {
        self.reseed.and_then(|r| r.lock().unwrap().take())
    }
    fn nether(&self) -> bool {
        self.nether
    }
}

fn to_gen(c: isrv_worldgen::Chunk) -> GenChunk {
    GenChunk { blocks: c.blocks.to_vec(), biomes: c.biomes, keep: Vec::new(), tiles: Vec::new() }
}

impl ChunkGen for NetherGen {
    fn generate(&self, cx: i32, cz: i32) -> GenChunk {
        let mut t = self.terrain.lock().unwrap();
        let c = t.gen_chunk(cx, cz);
        let r = t.as_nether().map(|n| n.rand.clone()).unwrap();
        drop(t);
        // 정품: provideChunk 가 anw.j 를 다시 심는다 — 장식 중이면 장식 쪽이 다음 뽑기에서 가져간다
        match self.main.try_lock() {
            Ok(mut m) => {
                if let Some(n) = m.as_nether() {
                    n.rand = r;
                }
            }
            Err(_) => *self.reseed.lock().unwrap() = Some(r),
        }
        to_gen(c)
    }
    fn populate(&self, cx: i32, cz: i32, w: &mut dyn BlockAccess) {
        let mut g = self.main.lock().unwrap();
        if let Some(r) = self.reseed.lock().unwrap().take() {
            if let Some(n) = g.as_nether() {
                n.rand = r;
            }
        }
        g.populate(cx, cz, &mut Adapter { w, reseed: Some(&self.reseed), nether: true });
    }
    fn populates(&self) -> bool {
        true
    }
    fn loaded(&self, cx: i32, cz: i32) {
        self.terrain.lock().unwrap().recreate_structures(cx, cz);
    }
    fn name(&self) -> &'static str {
        "hell"
    }
}

impl ChunkGen for EndGen {
    fn generate(&self, cx: i32, cz: i32) -> GenChunk {
        to_gen(self.terrain.lock().unwrap().gen_chunk(cx, cz))
    }
    fn populate(&self, cx: i32, cz: i32, w: &mut dyn BlockAccess) {
        let mut g = self.main.lock().unwrap();
        g.populate(cx, cz, &mut Adapter { w, reseed: None, nether: false });
        if let Some(e) = g.as_end() {
            self.spawns.lock().unwrap().append(&mut e.spawned);
        }
    }
    fn populates(&self) -> bool {
        true
    }
    fn name(&self) -> &'static str {
        "end"
    }
    /// ---- fix12s-struct ---- 병렬 워커가 만든·디스크에서 읽은 청크의 엔드 도시 시작점 등록 (azf.a provideChunk 몫)
    fn loaded(&self, cx: i32, cz: i32) {
        self.terrain.lock().unwrap().recreate_structures(cx, cz);
    }
    fn locate116(&self, name: &str, x: i32, z: i32) -> Option<(i32, i32)> {
        if name == "endcity" {
            self.terrain.lock().ok()?.locate12_mut("EndCity", x, z).map(|(lx, _, lz)| (lx, lz))
        } else {
            None
        }
    }
    fn locate12_mut(&self, name: &str, x: i32, z: i32) -> Option<(i32, i32, i32)> {
        self.terrain.lock().unwrap().locate12_mut(name, x, z)
    }
    /// 엔드 지형(aob.provide)은 시드·좌표만 쓰는 순수 계산이라 병렬로 만들 수 있다.
    /// 흑요석 기둥·엔더 수정 같은 장식은 `populate`(서버 스레드) 몫 그대로.
    fn terrain_worker(&self) -> Option<Box<dyn ChunkGen>> {
        Some(Box::new(EndTerrain { g: Mutex::new(if self.v112 { Generator::end_v112(self.seed) } else { Generator::end(self.seed) }) }))
    }
}

/// 엔드 병렬 워커: 지형(aob.provide)만 만드는 생성기
struct EndTerrain {
    g: Mutex<Generator>,
}

impl ChunkGen for EndTerrain {
    fn generate(&self, cx: i32, cz: i32) -> GenChunk {
        to_gen(self.g.lock().unwrap().gen_chunk(cx, cz))
    }
    fn name(&self) -> &'static str {
        "end"
    }
}

#[cfg(test)]
mod tests {
    /// 모양만 보는 연기 시험 — 정품 블록 대조는 tools/worldgen/compare.py (docs/lanes/rs-dim.md 수치)
    #[test]
    fn nether_terrain_shape() {
        let (g, _) = super::for_dim(-1, 12345, false);
        let c = g.generate(0, 0);
        // 바닥 0 은 늘 기반암, 31 이하 빈 곳은 용암 바다
        for x in 0..16 {
            for z in 0..16 {
                assert_eq!(c.blocks[(z << 4) | x] >> 4, 7, "y=0 기반암");
                assert_eq!(c.blocks[(127 << 8) | (z << 4) | x] >> 4, 7, "y=127 기반암");
            }
        }
        let mut lava = 0;
        let mut rack = c.blocks.iter().filter(|&&s| s >> 4 == 87).count();
        for (x, z) in [(1, 0), (0, 1), (2, 2), (-3, 5), (7, -2)] {
            let c = g.generate(x, z);
            lava += c.blocks.iter().take(32 << 8).filter(|&&s| s >> 4 == 11).count();
            rack += c.blocks.iter().filter(|&&s| s >> 4 == 87).count();
        }
        assert!(lava > 0 && rack > 10000, "용암 {lava} 네더랙 {rack}");
    }

    #[test]
    fn endcity_locate116_in_end() {
        use super::*;
        let mut main = Generator::end_v112(12345);
        main.map_features = true;
        let mut terrain = Generator::end_v112(12345);
        terrain.map_features = true;
        terrain.share_structures(&main);
        let g = EndGen {
            seed: 12345,
            v112: true,
            main: Mutex::new(main),
            terrain: Mutex::new(terrain),
            spawns: Arc::new(Mutex::new(Vec::new())),
        };
        let pos = g.locate116("endcity", 0, 0).expect("엔드 도시 찾기 성공");
        let dist = ((pos.0 as f64).hypot(pos.1 as f64)) as i32;
        assert!(dist > 1000, "엔드 도시는 바깥 섬(>1000)에 있어야 한다: {pos:?}");
        assert_eq!(g.locate116("stronghold", 0, 0), None, "엔드에는 요새 없음");
        assert_eq!(g.locate116("mansion", 0, 0), None, "엔드에는 대저택 없음");
        assert_eq!(g.locate116("nether_fossil", 0, 0), None, "엔드에는 네더 화석 없음");
    }
}
