//! 장식(populate) 병렬화 조사용 계측 (docs/lanes/rs-popres.md).
//!
//! 정품 `aoa.a(amv,int,int)` (ChunkProviderGenerate.populate) 를 정품 순서대로 돌리면서
//! populate 한 번이 **읽은 칸 / 쓴 칸 / 새로 적재한 청크 / areaLoaded 질의**를 전부 기록해
//! ① 순서를 바꾸면 결과가 달라지는가 ② 바이옴 객체 상태(DecoState)를 청크마다 새로 두면 달라지는가
//! ③ 앞 장식이 쓴 칸을 뒤 장식이 실제로 읽는가(의존 거리) 를 잰다.
//!
//! `VanillaWorld`(src/vanilla.rs) 와 같은 적재·장식 순서를 쓴다. 계측은 시험 크레이트 안에서만 한다.

use isrv_worldgen::structure::Tile;
use isrv_worldgen::{Generator, MemWorld, WorldAccess, WorldType};
use std::collections::{HashMap, HashSet};

const NONE: u32 = u32::MAX;

/// 블록 좌표 → u64 (x 26비트, z 26비트, y 8비트)
fn pos_key(x: i32, y: i32, z: i32) -> u64 {
    ((x as u32 as u64 & 0x3FF_FFFF) << 34) | ((z as u32 as u64 & 0x3FF_FFFF) << 8) | (y as u64 & 0xFF)
}
fn col_key(x: i32, z: i32) -> u64 {
    ((x as u32 as u64 & 0x3FF_FFFF) << 26) | (z as u32 as u64 & 0x3FF_FFFF)
}

/// 한 번의 populate 기록
#[derive(Default, Clone)]
pub struct Step {
    pub cx: i32,
    pub cz: i32,
    /// 이 장식이 바꾼 칸 수 (실제로 값이 달라진 것만)
    pub writes: usize,
    /// 읽은 칸 수
    pub reads: usize,
    /// 새로 적재한 청크 (ensure)
    pub created: Vec<(i32, i32)>,
    /// areaLoaded 질의 범위 (청크)
    pub areas: Vec<(i32, i32, i32, i32)>,
    /// 이 장식이 읽거나 쓴 칸을 마지막으로 바꾼 앞 장식의 최대 index (없으면 NONE)
    pub last_conflict: u32,
    /// 충돌한 앞 장식 index 전부
    pub conflicts: Vec<u32>,
    pub touched_chunks: usize,
    pub read_chunks: usize,
    pub write_chunks: usize,
    /// 청크 좌표 기준 읽기·쓰기 범위 (cx0,cz0,cx1,cz1)
    pub read_bb: (i32, i32, i32, i32),
    pub write_bb: (i32, i32, i32, i32),
    /// 장식 상자 기준(+8 오프셋) 블록 오프셋 범위 (xmin,zmin,xmax,zmax)
    pub read_off: (i32, i32, i32, i32),
    pub write_off: (i32, i32, i32, i32),
}

pub struct Probe {
    g: Option<Generator>,
    terrain: Generator,
    w: MemWorld,
    loaded: HashSet<(i32, i32)>,
    populated: HashSet<(i32, i32)>,
    /// 청크 → 그 청크를 처음 적재한 장식 index (적재 루프가 만든 것은 NONE)
    chunk_creator: HashMap<(i32, i32), u32>,
    last_writer: HashMap<u64, u32>,
    height_writer: HashMap<u64, u32>,
    // 현재 장식 기록
    idx: u32,
    cur_written: HashSet<u64>,
    cur_h_written: HashSet<u64>,
    cur_conflicts: HashSet<u32>,
    cur_reads: usize,
    cur_writes: usize,
    cur_created: Vec<(i32, i32)>,
    cur_areas: Vec<(i32, i32, i32, i32)>,
    cur_read_chunks: HashSet<(i32, i32)>,
    cur_write_chunks: HashSet<(i32, i32)>,
    cur_read_bb: (i32, i32, i32, i32),
    cur_write_bb: (i32, i32, i32, i32),
    cur_origin: Option<(i32, i32)>,
    cur_read_off: (i32, i32, i32, i32),
    cur_write_off: (i32, i32, i32, i32),
    pub steps: Vec<Step>,
    /// 2×2 밖에 쓴 칸 (장식 중심 cx,cz, x,y,z, 쓴 값)
    pub outside: Vec<(i32, i32, i32, i32, i32, u16)>,
    /// 장식마다 DecoState 를 비운다 (바이옴 객체 상태를 청크별로 두는 것과 같은 효과)
    pub reset_deco_each: bool,
    /// 적재 중 장식하지 않는다 (장식 순서를 직접 정하는 시험용)
    pub defer: bool,
}

impl Probe {
    pub fn new(seed: i64, kind: WorldType, map_features: bool) -> Self {
        let mut g = Generator::new(seed, kind.clone());
        g.map_features = map_features;
        let mut terrain = Generator::new(seed, kind);
        terrain.map_features = map_features;
        terrain.share_structures(&g);
        Probe {
            g: Some(g),
            terrain,
            w: MemWorld::new(),
            loaded: HashSet::new(),
            populated: HashSet::new(),
            chunk_creator: HashMap::new(),
            last_writer: HashMap::new(),
            height_writer: HashMap::new(),
            idx: 0,
            cur_written: HashSet::new(),
            cur_h_written: HashSet::new(),
            cur_conflicts: HashSet::new(),
            cur_reads: 0,
            cur_writes: 0,
            cur_created: Vec::new(),
            cur_areas: Vec::new(),
            cur_read_chunks: HashSet::new(),
            cur_write_chunks: HashSet::new(),
            cur_read_bb: (i32::MAX, i32::MAX, i32::MIN, i32::MIN),
            cur_write_bb: (i32::MAX, i32::MAX, i32::MIN, i32::MIN),
            cur_origin: None,
            cur_read_off: (i32::MAX, i32::MAX, i32::MIN, i32::MIN),
            cur_write_off: (i32::MAX, i32::MAX, i32::MIN, i32::MIN),
            steps: Vec::new(),
            outside: Vec::new(),
            reset_deco_each: false,
            defer: false,
        }
    }

    fn exists(&self, cx: i32, cz: i32) -> bool {
        self.loaded.contains(&(cx, cz))
    }

    fn ensure(&mut self, cx: i32, cz: i32) {
        if self.exists(cx, cz) {
            return;
        }
        if !self.w.chunks.contains_key(&(cx, cz)) {
            let c = self.terrain.gen_chunk(cx, cz);
            self.w.insert(cx, cz, c);
        }
        self.loaded.insert((cx, cz));
        self.chunk_creator.entry((cx, cz)).or_insert(self.idx);
        self.cur_created.push((cx, cz));
    }

    pub fn load_chunk(&mut self, cx: i32, cz: i32) {
        if self.exists(cx, cz) {
            return;
        }
        self.idx = NONE; // 적재 루프가 만드는 청크는 어느 장식 것도 아니다
        self.ensure(cx, cz);
        self.populate_check(cx, cz);
    }

    /// 장식 순서를 직접 정할 때: 적재만 하고 장식은 나중에
    pub fn load_only(&mut self, cx: i32, cz: i32) {
        if self.exists(cx, cz) {
            return;
        }
        self.idx = NONE;
        self.ensure(cx, cz);
    }

    pub fn force_populate(&mut self, cx: i32, cz: i32) {
        self.try_populate(cx, cz);
    }

    fn populate_check(&mut self, x: i32, z: i32) {
        if self.defer {
            return;
        }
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
        self.idx = self.steps.len() as u32;
        self.cur_written.clear();
        self.cur_h_written.clear();
        self.cur_conflicts.clear();
        self.cur_reads = 0;
        self.cur_writes = 0;
        self.cur_created.clear();
        self.cur_areas.clear();
        self.cur_read_chunks.clear();
        self.cur_write_chunks.clear();
        self.cur_read_bb = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        self.cur_write_bb = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        self.cur_origin = Some((cx, cz));
        self.cur_read_off = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        self.cur_write_off = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        let mut g = self.g.take().unwrap();
        if self.reset_deco_each {
            g.reset_deco_state();
        }
        g.populate(cx, cz, self);
        self.g = Some(g);

        for &p in &self.cur_written {
            self.last_writer.insert(p, self.idx);
        }
        for &c in &self.cur_h_written {
            self.height_writer.insert(c, self.idx);
        }
        let mut conflicts: Vec<u32> = self.cur_conflicts.iter().copied().collect();
        conflicts.sort_unstable();
        let last_conflict = conflicts.last().copied().unwrap_or(NONE);
        let mut touched: HashSet<(i32, i32)> = self.cur_read_chunks.clone();
        touched.extend(self.cur_write_chunks.iter().copied());
        self.steps.push(Step {
            cx,
            cz,
            writes: self.cur_writes,
            reads: self.cur_reads,
            created: self.cur_created.clone(),
            areas: self.cur_areas.clone(),
            last_conflict,
            conflicts,
            touched_chunks: touched.len(),
            read_chunks: self.cur_read_chunks.len(),
            write_chunks: self.cur_write_chunks.len(),
            read_bb: self.cur_read_bb,
            write_bb: self.cur_write_bb,
            read_off: self.cur_read_off,
            write_off: self.cur_write_off,
        });
        // 장식이 새로 적재한 청크는 끝난 뒤 populateChunk 검사 (정품 amy.a)
        let newly: Vec<_> = self.cur_created.clone();
        self.idx = NONE;
        for (x, z) in newly {
            self.populate_check(x, z);
        }
    }

    fn note_conflict(&mut self, i: u32) {
        if i != NONE {
            self.cur_conflicts.insert(i);
        }
    }

    fn note_read_chunk(&mut self, cx: i32, cz: i32) {
        self.cur_read_chunks.insert((cx, cz));
        let b = &mut self.cur_read_bb;
        b.0 = b.0.min(cx);
        b.1 = b.1.min(cz);
        b.2 = b.2.max(cx);
        b.3 = b.3.max(cz);
    }

    fn note_read_off(&mut self, x: i32, z: i32) {
        if let Some((ox, oz)) = self.cur_origin {
            let (dx, dz) = (x - (ox * 16 + 8), z - (oz * 16 + 8));
            let b = &mut self.cur_read_off;
            b.0 = b.0.min(dx);
            b.1 = b.1.min(dz);
            b.2 = b.2.max(dx);
            b.3 = b.3.max(dz);
        }
    }

    fn note_write_off(&mut self, x: i32, z: i32) {
        if let Some((ox, oz)) = self.cur_origin {
            let (dx, dz) = (x - (ox * 16 + 8), z - (oz * 16 + 8));
            let b = &mut self.cur_write_off;
            b.0 = b.0.min(dx);
            b.1 = b.1.min(dz);
            b.2 = b.2.max(dx);
            b.3 = b.3.max(dz);
        }
    }

    fn note_write_chunk(&mut self, cx: i32, cz: i32) {
        self.cur_write_chunks.insert((cx, cz));
        let b = &mut self.cur_write_bb;
        b.0 = b.0.min(cx);
        b.1 = b.1.min(cz);
        b.2 = b.2.max(cx);
        b.3 = b.3.max(cz);
    }

    pub fn world(&self) -> &MemWorld {
        &self.w
    }

    /// 지금 남아 있는 바이옴 객체 장식 상태 (큰나무 heightLimit·큰버섯 종류)
    pub fn deco_state(&self) -> Option<&isrv_worldgen::populate::DecoState> {
        self.g.as_ref().and_then(|g| g.deco_state())
    }
}

impl WorldAccess for Probe {
    fn get_block(&mut self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        self.ensure(x >> 4, z >> 4);
        let v = self.w.get_block(x, y, z);
        self.cur_reads += 1;
        let k = pos_key(x, y, z);
        self.note_read_chunk(x >> 4, z >> 4);
        self.note_read_off(x, z);
        // 이 장식이 먼저 쓴 칸이면 자기 값 → 앞 장식과 무관
        if !self.cur_written.contains(&k) {
            if let Some(&i) = self.last_writer.get(&k) {
                self.note_conflict(i);
            }
        }
        v
    }

    fn set_block(&mut self, x: i32, y: i32, z: i32, s: u16) {
        if !(0..256).contains(&y) {
            return;
        }
        self.ensure(x >> 4, z >> 4);
        let old = self.w.get_block(x, y, z);
        if old == s {
            return;
        }
        let k = pos_key(x, y, z);
        if let Some(&i) = self.last_writer.get(&k) {
            self.note_conflict(i);
        }
        let h0 = self.w.height(x, z);
        self.w.set_block(x, y, z, s);
        let h1 = self.w.height(x, z);
        self.cur_writes += 1;
        self.cur_written.insert(k);
        self.note_write_chunk(x >> 4, z >> 4);
        self.note_write_off(x, z);
        if let Some((ox, oz)) = self.cur_origin {
            if x >> 4 < ox || z >> 4 < oz || x >> 4 > ox + 1 || z >> 4 > oz + 1 {
                self.outside.push((ox, oz, x, y, z, s));
            }
        }
        if h1 != h0 {
            let ck = col_key(x, z);
            if !self.cur_h_written.contains(&ck) {
                if let Some(&i) = self.height_writer.get(&ck) {
                    self.note_conflict(i);
                }
            }
            self.cur_h_written.insert(ck);
        }
    }

    fn height(&mut self, x: i32, z: i32) -> i32 {
        if !self.exists(x >> 4, z >> 4) {
            return 0;
        }
        self.cur_reads += 1;
        self.note_read_chunk(x >> 4, z >> 4);
        self.note_read_off(x, z);
        let ck = col_key(x, z);
        if !self.cur_h_written.contains(&ck) {
            if let Some(&i) = self.height_writer.get(&ck) {
                self.note_conflict(i);
            }
        }
        self.w.height(x, z)
    }

    fn biome(&mut self, x: i32, z: i32) -> u8 {
        self.note_read_chunk(x >> 4, z >> 4);
        if self.exists(x >> 4, z >> 4) {
            self.w.biome(x, z)
        } else {
            self.terrain.biomes_at(x, z, 1, 1)[0]
        }
    }

    fn area_loaded(&mut self, x0: i32, z0: i32, x1: i32, z1: i32) -> bool {
        let r = (x0 >> 4, z0 >> 4, x1 >> 4, z1 >> 4);
        self.cur_areas.push(r);
        // 이 범위 안의 청크를 앞 장식이 (이 장식보다 먼저) 적재했는가 → 적재 시점 의존
        for cx in r.0..=r.2 {
            for cz in r.1..=r.3 {
                if let Some(&i) = self.chunk_creator.get(&(cx, cz)) {
                    self.note_conflict(i);
                }
            }
        }
        let mut ok = true;
        for cx in r.0..=r.2 {
            for cz in r.1..=r.3 {
                ok &= self.exists(cx, cz);
            }
        }
        ok
    }

    fn set_tile(&mut self, x: i32, y: i32, z: i32, t: Tile) {
        self.w.set_tile(x, y, z, t);
    }
}

/// 정품 initialWorldChunkLoad 처럼 x 바깥·z 안쪽 순서로 반경 r 청크
fn scan_order(r: i32) -> Vec<(i32, i32)> {
    let mut v = Vec::new();
    for x in -r..=r {
        for z in -r..=r {
            v.push((x, z));
        }
    }
    v
}

fn diff_worlds(a: &MemWorld, b: &MemWorld) -> (usize, Vec<String>) {
    let mut n = 0usize;
    let mut sample = Vec::new();
    let mut block_chunks = 0usize;
    let mut hmap_only = 0usize;
    let mut keys: Vec<_> = a.chunks.keys().copied().collect();
    keys.sort();
    for k in keys {
        let (Some(ca), Some(cb)) = (a.chunks.get(&k), b.chunks.get(&k)) else {
            n += 1;
            continue;
        };
        let d = ca.blocks.iter().zip(cb.blocks.iter()).filter(|(p, q)| p != q).count();
        if d > 0 {
            n += d;
            block_chunks += 1;
            if sample.len() < 5 {
                sample.push(format!("{k:?} {d}칸"));
            }
        } else if ca.heightmap != cb.heightmap {
            hmap_only += 1;
            if sample.len() < 8 {
                sample.push(format!("{k:?} 높이표만 다름"));
            }
        }
        if ca.biomes != cb.biomes {
            sample.push(format!("{k:?} 바이옴"));
        }
    }
    for k in b.chunks.keys() {
        if !a.chunks.contains_key(k) {
            n += 1;
        }
    }
    if a.tiles.len() != b.tiles.len() {
        sample.push(format!("타일 {} vs {}", a.tiles.len(), b.tiles.len()));
    }
    sample.push(format!("(블록 다른 청크 {block_chunks}, 높이표만 다른 청크 {hmap_only})"));
    (n, sample)
}

fn run(seed: i64, order: &[(i32, i32)], reset_deco_each: bool) -> Probe {
    let mut p = Probe::new(seed, WorldType::Default, true);
    p.reset_deco_each = reset_deco_each;
    for &(cx, cz) in order {
        p.load_chunk(cx, cz);
    }
    p
}

/// (1) 장식 순서를 바꾸면 최종 청크가 달라지는가 — 정품 순서 의존의 직접 증거
#[test]
fn populate_order_changes_world() {
    let r = 6;
    let seq = run(12345, &scan_order(r), false);
    let mut rev = scan_order(r);
    rev.reverse();
    let rev = run(12345, &rev, false);
    let (n, sample) = diff_worlds(seq.world(), rev.world());
    eprintln!("[순서] 같은 시드·같은 청크 집합, 적재 순서만 뒤집음 → 다른 칸 {n}개 {sample:?}");
    eprintln!("[순서] 장식 횟수 {} vs {}", seq.steps.len(), rev.steps.len());
    assert!(n > 0, "순서를 뒤집어도 같다 — 장식이 순서에 무관하다는 뜻(조사 전제가 틀림)");
}

/// (2) 이웃한 장식 한 쌍만 맞바꿔도 결과가 달라지는가 — 「의존 사슬」의 직접 증거
#[test]
fn adjacent_swap_changes_world() {
    let r = 3;
    let order = scan_order(r);
    // 먼저 정품 순서(적재하며 장식)로 장식 순서를 얻는다
    let canon = run(12345, &order, false);
    let pop_order: Vec<(i32, i32)> = canon.steps.iter().map(|s| (s.cx, s.cz)).collect();
    // 같은 청크를 모두 적재한 뒤, 장식만 순서대로 (기준선)
    let mut base = Probe::new(12345, WorldType::Default, true);
    base.defer = true;
    for &(cx, cz) in &order {
        base.load_only(cx, cz);
    }
    base.defer = false;
    for &(cx, cz) in &pop_order {
        base.force_populate(cx, cz);
    }
    let mut changed = 0;
    let mut total_diff = 0usize;
    let mut worst = (0usize, (0, 0));
    for i in 1..pop_order.len() {
        let mut o = pop_order.clone();
        o.swap(i - 1, i);
        let mut p = Probe::new(12345, WorldType::Default, true);
        p.defer = true;
        for &(cx, cz) in &order {
            p.load_only(cx, cz);
        }
        p.defer = false;
        for &(cx, cz) in &o {
            p.force_populate(cx, cz);
        }
        let (n, _) = diff_worlds(base.world(), p.world());
        if n > 0 {
            changed += 1;
            total_diff += n;
            if n > worst.0 {
                worst = (n, pop_order[i]);
            }
        }
    }
    eprintln!("[이웃 교환] 장식 {}회 중 이웃 한 쌍만 바꾼 {}가지 → 결과 달라진 것 {changed}가지", pop_order.len(), pop_order.len() - 1);
    eprintln!("[이웃 교환] 달라진 칸 합 {total_diff}, 최악 {}칸 (장식 {:?})", worst.0, worst.1);
    assert!(changed > 0, "이웃 교환이 전부 무해하다 — 장식이 사실상 교환 가능(조사 전제 수정)");
}

/// (2b) 「겹치지 않는 2색 묶음」 설계를 실제로 돌려 본다 — 색이 같으면 2×2 상자가 안 겹친다.
/// 그런데도 정품 순서와 결과가 달라지는지 (설계 (a) 의 직접 반증)
#[test]
fn two_color_wave_changes_world() {
    let r = 3;
    let order = scan_order(r);
    let canon = run(12345, &order, false);
    let pop_order: Vec<(i32, i32)> = canon.steps.iter().map(|s| (s.cx, s.cz)).collect();
    let replay = |seq: &[(i32, i32)]| {
        let mut p = Probe::new(12345, WorldType::Default, true);
        p.defer = true;
        for &(cx, cz) in &order {
            p.load_only(cx, cz);
        }
        p.defer = false;
        for &(cx, cz) in seq {
            p.force_populate(cx, cz);
        }
        p
    };
    let base = replay(&pop_order);
    // 2색: (cx+cz) 짝수 먼저, 홀수 나중. 각 색 안에서는 정품 순서 유지.
    let mut waves: Vec<(i32, i32)> = pop_order.iter().copied().filter(|&(x, z)| (x + z).rem_euclid(2) == 0).collect();
    waves.extend(pop_order.iter().copied().filter(|&(x, z)| (x + z).rem_euclid(2) != 0));
    let wave = replay(&waves);
    let (n, sample) = diff_worlds(base.world(), wave.world());
    eprintln!("[2색 묶음] 정품 순서 vs (짝수 색 먼저, 홀수 색 나중) → 다른 칸 {n}개 {sample:?}");
    assert!(n > 0, "2색 묶음 순서가 정품과 같다 — 설계 (a) 를 다시 볼 수 있다");
}

/// 큰나무(aoi)가 나오는 바이옴(정글 21·22·23)의 청크를 찾는다 (8청크 간격으로 훑음)
fn find_jungle(seed: i64) -> Option<(i32, i32)> {
    let mut g = Generator::new(seed, WorldType::Default);
    for cx in (-128..128).step_by(8) {
        for cz in (-128..128).step_by(8) {
            let b = g.biomes_at(cx * 16 + 8, cz * 16 + 8, 1, 1)[0];
            if matches!(b, 21..=23) {
                return Some((cx, cz));
            }
        }
    }
    None
}

fn deco_report(p: &Probe) -> String {
    match p.deco_state() {
        Some(d) => format!("큰나무 상태 {:?}, 큰버섯 상태 {:?}", d.big_tree, d.big_mushroom),
        None => "없음".into(),
    }
}

/// (3) 같은 순서 두 번은 같은가 (대조군) + 바이옴 DecoState 를 청크마다 비우면 달라지는가
#[test]
fn deco_state_per_chunk_changes_world() {
    let r = 8;
    let order = scan_order(r);
    let a = run(12345, &order, false);
    let b = run(12345, &order, false);
    let (n, sample) = diff_worlds(a.world(), b.world());
    assert_eq!(n, 0, "같은 순서 두 번이 다르다 — 시험 자체가 결정적이지 않음 {sample:?}");
    eprintln!("[DecoState] 같은 순서 두 번은 같다 (대조군, 장식 {}회)", a.steps.len());
    eprintln!("[DecoState] 원점 둘레 상태: {}", deco_report(&a));
    let per = run(12345, &order, true);
    let (n2, sample2) = diff_worlds(a.world(), per.world());
    eprintln!("[DecoState] 원점 둘레에서 장식마다 상태를 비우면 다른 칸 {n2}개 {sample2:?}");

    // 큰나무가 실제로 나오는 정글에서 (시드 1 — 정글 청크 (16,-8))
    let Some((jx, jz)) = find_jungle(1) else {
        eprintln!("[DecoState] 시드 1 에서 정글을 못 찾음 — 원점 결과만 보고");
        return;
    };
    let center: Vec<(i32, i32)> = scan_order(r).into_iter().map(|(x, z)| (x + jx, z + jz)).collect();
    let ja = run(1, &center, false);
    let jb = run(1, &center, false);
    let (jn, _) = diff_worlds(ja.world(), jb.world());
    assert_eq!(jn, 0, "정글에서 같은 순서 두 번이 다르다");
    eprintln!("[DecoState] 정글 ({jx},{jz}) 둘레 상태: {}", deco_report(&ja));
    let jper = run(1, &center, true);
    let (jn2, jsample) = diff_worlds(ja.world(), jper.world());
    eprintln!("[DecoState] 정글에서 장식마다 상태를 비우면 다른 칸 {jn2}개 {jsample:?}");
    // 큰나무 heightLimit 이 실제로 쓰였으면(맵이 비어 있지 않으면) 차이가 나야 한다
    let used = ja.deco_state().is_some_and(|d| !d.big_tree.is_empty());
    if used {
        assert!(jn2 > 0, "큰나무 heightLimit 이 쓰였는데 청크별 상태로 바꿔도 같다 — 조사 필요");
    } else {
        eprintln!("[DecoState] 이 정글 둘레에서 큰나무가 한 번도 안 나와 상태가 안 쓰임 — 차이 없음이 정상");
    }
}

/// (4) 장식 1회의 읽기·쓰기 범위와 의존 거리 통계
#[test]
fn populate_conflict_stats() {
    // (-22,-5) = 시드 12345 폐광 두 개가 걸친 지역 (examples/structs 로 확인)
    for (seed, cx, cz) in [(12345i64, 0i32, 0i32), (1, 16, -8), (12345, 200, 200), (12345, -300, 120), (7, 0, 0), (12345, -22, -5)] {
        stats_for(seed, cx, cz, 5);
    }
}

fn stats_for(seed: i64, bx: i32, bz: i32, r: i32) {
    let order: Vec<(i32, i32)> = scan_order(r).into_iter().map(|(x, z)| (x + bx, z + bz)).collect();
    let p = run(seed, &order, false);
    let n = p.steps.len();
    assert!(n > 0);
    let mut writes = 0usize;
    let mut reads = 0usize;
    let mut max_touched = 0usize;
    let mut max_read_span = (0i32, 0i32);
    let mut max_write_span = (0i32, 0i32);
    let mut created = 0usize;
    let mut with_create = 0usize;
    let mut gaps: HashMap<i64, usize> = HashMap::new();
    let mut chain1 = 0usize;
    let mut conflict_pairs = 0usize;
    let mut independent = 0usize;
    let mut max_chunk_dist = 0i32;
    let mut outside_write = 0usize;
    let mut roff = (0i32, 0i32, 0i32, 0i32);
    let mut woff = (0i32, 0i32, 0i32, 0i32);
    for (j, s) in p.steps.iter().enumerate() {
        roff = (roff.0.min(s.read_off.0), roff.1.min(s.read_off.1), roff.2.max(s.read_off.2), roff.3.max(s.read_off.3));
        woff = (woff.0.min(s.write_off.0), woff.1.min(s.write_off.1), woff.2.max(s.write_off.2), woff.3.max(s.write_off.3));
        writes += s.writes;
        reads += s.reads;
        max_touched = max_touched.max(s.touched_chunks);
        let rs = ((s.read_bb.2 - s.read_bb.0).max(0), (s.read_bb.3 - s.read_bb.1).max(0));
        max_read_span = (max_read_span.0.max(rs.0), max_read_span.1.max(rs.1));
        let ws = ((s.write_bb.2 - s.write_bb.0).max(0), (s.write_bb.3 - s.write_bb.1).max(0));
        max_write_span = (max_write_span.0.max(ws.0), max_write_span.1.max(ws.1));
        if s.writes > 0
            && (s.write_bb.0 < s.cx || s.write_bb.1 < s.cz || s.write_bb.2 > s.cx + 1 || s.write_bb.3 > s.cz + 1)
        {
            outside_write += 1;
        }
        created += s.created.len();
        if !s.created.is_empty() {
            with_create += 1;
        }
        let gap = if s.last_conflict == NONE {
            independent += 1;
            j as i64 + 1
        } else {
            j as i64 - s.last_conflict as i64
        };
        *gaps.entry(gap).or_insert(0) += 1;
        if s.last_conflict != NONE && s.last_conflict as usize + 1 == j {
            chain1 += 1;
        }
        for &i in &s.conflicts {
            conflict_pairs += 1;
            let o = &p.steps[i as usize];
            max_chunk_dist = max_chunk_dist.max((o.cx - s.cx).abs().max((o.cz - s.cz).abs()));
        }
    }
    let mut max_wdist = 0i32;
    let mut far = Vec::new();
    for &(ox, oz, x, y, z, st) in &p.outside {
        let d = ((x >> 4) - ox).abs().max(((z >> 4) - oz).abs());
        max_wdist = max_wdist.max(d);
        if d >= 3 {
            far.push(format!("장식({ox},{oz}) → ({x},{y},{z}) id{} meta{} 거리{d}", st >> 4, st & 15));
        }
    }
    if !far.is_empty() {
        far.sort();
        far.dedup();
        eprintln!("   먼 쓰기 {}칸: {:?}", far.len(), &far[..far.len().min(6)]);
    }
    eprintln!("== 시드 {seed} 중심 ({bx},{bz}) 반경 {r}: 장식 {n}회, 회당 읽기 {}, 쓰기 {}", reads / n, writes / n);
    eprintln!("   손댄 청크 최대 {max_touched}, 읽기 범위 최대 {max_read_span:?}, 쓰기 범위 최대 {max_write_span:?}");
    eprintln!("   상자(+8 기준) 블록 오프셋 읽기 {roff:?} 쓰기 {woff:?} (상자 = 0..15)");
    eprintln!("   ensure 로 만든 청크 {created} (장식 {with_create}회), 2×2 밖 쓰기 {outside_write}회, 최대 거리 {max_wdist}청크");
    eprintln!("   마지막 충돌 거리 분포 {gaps:?}, 앞 장식과 무관 {independent}, 충돌 쌍 {conflict_pairs}, 충돌 최대 청크 거리 {max_chunk_dist}");
    eprintln!("   바로 앞 장식과 충돌 {chain1}/{n} ({:.1}%)", 100.0 * chain1 as f64 / n as f64);
    for w in [1usize, 2, 4, 8, 16, 32] {
        let rerun = p
            .steps
            .iter()
            .enumerate()
            .filter(|(j, s)| s.last_conflict != NONE && (*j as i64 - s.last_conflict as i64) < w as i64)
            .count();
        eprintln!("   투기 창 {w}: 재실행 {rerun}/{n} ({:.1}%)", 100.0 * rerun as f64 / n as f64);
    }
    // 쓰기는 장식 상자(2×2) 안이 원칙이지만, 샘(apr)의 액체가 즉시 흐르면(GenWorld::force_tick →
    // agl 흐름) 몇 칸 넘칠 수 있다 — 낙차를 만나면 흐름이 이어져 멀리 간다. 대부분은 상자 안이어야 한다.
    let frac = (n - outside_write) as f64 / n as f64;
    eprintln!("   2×2 안에만 쓴 장식 {:.1}%", 100.0 * frac);
    assert!(frac >= 0.9, "장식 상자 밖으로 쓰는 장식이 10% 를 넘는다 ({:.1}%) — 조사 전제 수정", 100.0 * (1.0 - frac));
}
