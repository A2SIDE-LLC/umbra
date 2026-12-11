//! 세계 한 차원 (정品 adm World / le WorldServer 의 블록·청크·빛 부분).
//! 청크는 region 에서 읽고 없으면 생성기로 만든다. 빛은 하늘빛·블록빛 두 가지를 BFS 로 갱신한다 (아래 「정품과 다른 점」).

use crate::block;
use crate::chunk::Chunk;
use crate::gen::{BlockAccess, ChunkGen};
use crate::region::Regions;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::path::{Path, PathBuf};

pub struct World {
    pub dir: PathBuf,
    pub dim: i32,
    pub sky: bool,
    pub chunks: crate::fasthash::FxHashMap<(i32, i32), Chunk>,
    regions: Regions,
    pub gen: Box<dyn ChunkGen>,
    /// 이번 틱에 바뀐 칸 (플레이어에게 S23/S22 로 보냄)
    pub changed: Vec<(i32, i32, i32)>,
    /// 이번 틱에 통째로 다시 보낼 청크 (빛이 크게 바뀐 경우)
    pub resend: HashSet<(i32, i32)>,
    pub time: i64,
    light_queue: VecDeque<(i32, i32, i32)>,
    /// 세계 경계 네 변 (minX, maxX, minZ, maxZ). Server 가 매 틱 ams 기준으로 채운다.
    /// adm.a(pk, aug) getCollisionBoxes: 경계 밖 칸은 배리어로 친다.
    pub border: Option<(f64, f64, f64, f64)>,
    /// 병렬 청크 생성 풀 (None = 이 스레드에서 그대로 만든다) — docs/lanes/rs-mt.md
    pool: Option<crate::par::GenPool>,
    /// 제출했지만 아직 설치 안 한 작업 id → 청크
    jobs: HashMap<u64, (i32, i32)>,
    /// 청크 → 작업 id (같은 청크를 두 번 시키지 않게)
    job_of: HashMap<(i32, i32), u64>,
    /// 완료됐지만 아직 설치 안 한 결과
    done: HashMap<u64, crate::par::PreChunk>,
    next_job: u64,
    /// 설치할 차례 (정품 적재 순서를 지키려고 id 오름차순으로만 설치한다)
    next_install: u64,
    /// 지역 저장 압축 작업 스레드 (없으면 이 스레드에서 압축 — docs/lanes/rs-mt.md)
    save_pool: Option<crate::par::SavePool>,
    /// 아직 작업 스레드에 안 넘긴 저장 스냅샷 (창을 두어 메모리를 묶는다)
    save_queue: VecDeque<((i32, i32), Chunk)>,
    /// 넘긴 저장 작업 id → 청크
    save_jobs: HashMap<u64, (i32, i32)>,
    /// 청크 → 그 청크의 가장 새 저장 작업 id (오래된 사본이 나중에 디스크를 덮지 않게)
    save_newest: HashMap<(i32, i32), u64>,
    save_next: u64,
    /// 이번 틱에 설치(장식 포함)에 쓸 수 있는 시각. 넘으면 다음 틱으로 미룬다
    gen_deadline: Option<std::time::Instant>,
    /// 이번 틱에 설치한 수 (예산을 넘겨도 틱마다 최소 1개는 진행)
    gen_installs: u32,
    /// 틱마다 설치 예산 (ms). 0 이하면 틱마다 최소 1개만
    pub gen_budget_ms: f64,
    /// 구간 시간 계수 (ISRV_PROFILE=1) — docs/lanes/rs-mt.md
    pub prof: crate::prof::Prof,
    /// 장식이 세계에 한 get/set/ensure 횟수 (ISRV_PROFILE 보고용)
    pub pop_gets: std::cell::Cell<u64>,
    pub pop_sets: u64,
    pub pop_ensures: u64,
    /// 그중 실제로 청크를 새로 만든 횟수 (장식 중 ensure — rs-popres 조사)
    pub pop_created: u64,
    /// 내리기로 청크를 많이 놓았다 — 저장 작업이 다 끝나면 힙을 OS 로 돌려준다
    trim_wanted: bool,
    /// S21/S26 본문 캐시: (cx,cz) → 한 번 만든 (단면 표, 본문). 청크 rev 가 바뀌면 무효.
    /// 정품 gx.a(amy, boolean, int) 는 플레이어마다 새로 만든다 — 같은 청크를 여러 명에게 보낼 때
    /// 한 번만 만들도록 우리가 더한 캐시다 (내용·바이트는 정품과 같다. docs/lanes/rs-perf2.md)
    packet_cache: crate::fasthash::FxHashMap<(i32, i32), Body>,
    /// 캐시가 들고 있는 본문 바이트 합 (상한을 넘으면 오래된 것부터 버린다)
    packet_bytes: usize,
    /// 캐시 삽입 순번 (가장 오래된 것 찾기)
    packet_seq: u64,
    /// 적중/빗나감 (ISRV_PROFILE 보고용)
    packet_hits: u64,
    packet_misses: u64,
    /// 캐시 켤지 (시험에서 「바꾸기 전」을 재려고 끌 수 있다)
    pub packet_cache_on: bool,
    /// v5 번호표가 있는 세계: 청크의 256..4095 번 칸을 지우지 않는다 (mods-v5.md §2 「없는 블록」 보존). 기본 false = 예전처럼 지움
    pub v5_keep: bool,
    /// v5 옛 블록 번호 → 새 번호 (level.dat Gesshoku.Moved, v5/table.rs). `v5_keep` 일 때 청크를 읽으며 바꾼다
    pub v5_moved: Option<std::sync::Arc<std::collections::BTreeMap<u16, u16>>>,
    /// ---- mods v6 서버 ---- 구독이 있을 때만 Some: 이번에 들어온 청크 사건 (0 읽음/만듦, 1 꾸밈) · 청크 · 새로 만들었나 — 서버가 v5::event::chunks 로 비운다
    pub v6_chunks: Option<Vec<(u8, i32, i32, bool)>>,
}

/// 캐시에 담는 S26/S21 본문 하나 (전체 청크: mask 는 늘 0xFFFF 에서 나온 것)
struct Body {
    rev: u64,
    mask: u16,
    data: std::sync::Arc<Vec<u8>>,
    seq: u64,
}

#[inline]
fn key(x: i32, z: i32) -> (i32, i32) {
    (x >> 4, z >> 4)
}

const DIRS: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];

impl World {
    /// dim 0 = 월드 폴더, -1 = DIM-1, 1 = DIM1 (정품 atp/aqn 의 차원 폴더)
    pub fn new(world_dir: &Path, dim: i32, gen: Box<dyn ChunkGen>) -> World {
        let dir = match dim {
            0 => world_dir.to_path_buf(),
            d => world_dir.join(format!("DIM{d}")),
        };
        World { regions: Regions::new(&dir), dir, dim, sky: dim == 0, chunks: crate::fasthash::FxHashMap::default(), gen, changed: Vec::new(), resend: HashSet::new(), time: 0, light_queue: VecDeque::new(), border: None, pool: None, jobs: HashMap::new(), job_of: HashMap::new(), done: HashMap::new(), next_job: 0, next_install: 0, save_pool: None, save_queue: VecDeque::new(), save_jobs: HashMap::new(), save_newest: HashMap::new(), save_next: 0, gen_deadline: None, gen_installs: 0, gen_budget_ms: 20.0, prof: crate::prof::Prof::new(), pop_gets: std::cell::Cell::new(0), pop_sets: 0, pop_ensures: 0, pop_created: 0, trim_wanted: false, packet_cache: crate::fasthash::FxHashMap::default(), packet_bytes: 0, packet_seq: 0, packet_hits: 0, packet_misses: 0, packet_cache_on: true, v5_keep: false, v5_moved: None, v6_chunks: None }
    }

    pub fn is_loaded(&self, cx: i32, cz: i32) -> bool {
        self.chunks.contains_key(&(cx, cz))
    }

    /// 지역 파일(또는 아직 안 써진 저장 대기열)에 있는 청크인가 — 생성하지 않고 읽어 올 청크 (c1101 spawn)
    pub fn stored(&mut self, cx: i32, cz: i32) -> bool {
        self.save_pending((cx, cz)) || self.regions.has(cx, cz)
    }

    // ───────── 병렬 청크 생성 (docs/lanes/rs-mt.md) ─────────

    /// 워커 스레드 n 개를 띄운다. 실제로 띄운 수 (0 = 병렬 안 함)
    pub fn start_workers(&mut self, n: usize) -> usize {
        if self.pool.is_some() || n < 2 {
            return 0;
        }
        let sky = self.sky;
        match crate::par::GenPool::new(&*self.gen, n, sky) {
            Some(p) => {
                let k = p.threads();
                self.pool = Some(p);
                // 저장 압축은 자주 쓰지 않으니 적게 (코어의 절반, 최대 4)
                self.save_pool = crate::par::SavePool::new((k / 2).clamp(1, 4));
                k
            }
            None => 0,
        }
    }

    pub fn workers(&self) -> usize {
        self.pool.as_ref().map(|p| p.threads()).unwrap_or(0)
    }

    /// (워커 수, 계산 시간 합 us, 큐 대기 합 us, 작업 수) — ISRV_PROFILE 보고용
    pub fn pool_stats(&self) -> Option<(usize, u64, u64, u64)> {
        self.pool.as_ref().map(|p| p.stats())
    }

    /// 아직 설치 안 된 작업 수 (시험·보고용)
    pub fn pending_jobs(&self) -> usize {
        self.jobs.len()
    }

    /// 이번 틱 설치 예산 시작. ms <= 0 이면 틱마다 최소 1개만 설치한다
    pub fn begin_gen_budget(&mut self, ms: f64) {
        // 1시간 상한 (f64::MAX 같은 값이 Duration 을 넘지 않게)
        let ms = if ms.is_finite() { ms.clamp(0.0, 3_600_000.0) } else { 3_600_000.0 };
        self.gen_deadline = Some(std::time::Instant::now() + std::time::Duration::from_secs_f64(ms / 1000.0));
        self.gen_installs = 0;
    }

    /// 청크 생성을 작업 스레드에 맡긴다. 이미 있거나 이미 시켰으면 false
    ///
    /// 정품 `ld.c(x,z)` loadChunk 는 지역 파일을 먼저 읽고(`ld.e`) 없을 때만 생성한다. 그래서 이미 저장된
    /// 청크(또는 아직 저장 대기 중인 청크)는 작업 스레드에 새로 만들게 하지 않고 여기서 바로 불러온다 —
    /// 예전에는 새로 생성해 놓은 블록이 사라지고 다음 내리기에서 저장까지 덮어썼다 (cmp1030 S2).
    pub fn request_chunk(&mut self, cx: i32, cz: i32) -> bool {
        if self.pool.is_none() {
            return false;
        }
        if self.chunks.contains_key(&(cx, cz)) || self.job_of.contains_key(&(cx, cz)) {
            return false;
        }
        if self.save_pending((cx, cz)) || self.regions.has(cx, cz) {
            self.load_chunk(cx, cz);
            return false;
        }
        let Some(pool) = &self.pool else { return false };
        let id = self.next_job;
        if !pool.submit(id, cx, cz) {
            return false;
        }
        self.next_job += 1;
        self.jobs.insert(id, (cx, cz));
        self.job_of.insert((cx, cz), id);
        true
    }

    /// 더 이상 아무도 안 보는 청크의 생성을 그만둔다 (정품 lc.c(lf) → lf.f.remove).
    /// 이미 설치한 청크는 건드리지 않는다 — 내리기는 unload_except 몫.
    pub fn retain_jobs(&mut self, keep: &HashSet<(i32, i32)>) {
        if self.pool.is_none() {
            return;
        }
        let drop: Vec<u64> = self.jobs.iter().filter(|(_, &(x, z))| !keep.contains(&(x, z))).map(|(&id, _)| id).collect();
        for id in drop {
            if let Some((x, z)) = self.jobs.remove(&id) {
                self.job_of.remove(&(x, z));
            }
            self.done.remove(&id);
        }
    }

    /// 완료된 청크를 넣은 순서대로 설치한다 (지형은 이미 워커가 만들었다 — 여기서는 구조물 시작점 등록 →
    /// 청크 삽입 → 이웃 빛 퍼뜨리기 → 장식 검사). 예산을 넘으면 다음 틱에 이어서.
    pub fn pump_generation(&mut self) -> usize {
        if self.pool.is_none() {
            return 0;
        }
        let t = crate::prof::Mark::new();
        let mut n = 0;
        loop {
            // 완료된 것 거두기
            while let Some((id, _cx, _cz, pre)) = self.pool.as_ref().and_then(|p| p.try_take()) {
                if self.jobs.contains_key(&id) {
                    self.done.insert(id, pre);
                }
            }
            if self.next_install >= self.next_job {
                break;
            }
            // 예산을 넘었으면 다음 틱로 (틱마다 최소 1개는 설치해 진행을 보장)
            if self.gen_installs > 0 && self.gen_deadline.is_some_and(|d| std::time::Instant::now() >= d) {
                break;
            }
            let Some(&(cx, cz)) = self.jobs.get(&self.next_install) else {
                // 취소된 id — 건너뛴다
                self.next_install += 1;
                continue;
            };
            let Some(pre) = self.done.remove(&self.next_install) else { break };
            self.jobs.remove(&self.next_install);
            self.job_of.remove(&(cx, cz));
            self.next_install += 1;
            self.install(pre);
            self.gen_installs += 1;
            n += 1;
        }
        t.done(&mut self.prof, "gen.pump");
        n
    }

    /// 워커가 만든 청크 설치. 정품 ChunkProviderServer.loadChunk: 구조물 시작점(recreateStructures) →
    /// 삽입 → 빛 → populateChunk
    fn install(&mut self, pre: crate::par::PreChunk) {
        let (cx, cz) = (pre.chunk.x, pre.chunk.z);
        if self.chunks.contains_key(&(cx, cz)) {
            return; // 그 사이 이 스레드가 먼저 만들었다 (장식의 ensure)
        }
        self.gen.loaded(cx, cz);
        let mut chunk = pre.chunk;
        // ---- isflat ---- 1.16.5 모드에서 만든 청크는 1.16 형식으로 저장
        chunk.flat = crate::flat::on();
        self.chunks.insert((cx, cz), chunk);
        self.v6_note(0, cx, cz, true);
        let t = crate::prof::Mark::new();
        self.finish_light(cx, cz, &pre.seeds);
        t.done(&mut self.prof, "install.light");
        let t = crate::prof::Mark::new();
        self.populate_check(cx, cz);
        t.done(&mut self.prof, "install.populate");
    }

    /// ChunkProviderServer.loadChunk: 메모리 → region → 생성. 생성한 청크는 빛을 채우고 이웃이 있으면 꾸민다
    pub fn load_chunk(&mut self, cx: i32, cz: i32) -> &mut Chunk {
        if !self.chunks.contains_key(&(cx, cz)) {
            // 내리면서 넘긴 저장이 아직 지역 파일에 안 써졌으면 먼저 다 쓴다 (안 그러면 옛 사본·생성본을 읽는다)
            if self.save_pending((cx, cz)) {
                if let Err(e) = self.flush_saves() {
                    eprintln!("[isrv] 청크 {cx},{cz} 불러오기 전 저장 비우기 실패: {e}");
                }
            }
            let loaded = match self.regions.read(cx, cz) {
                Ok(Some(n)) => Chunk::from_nbt_v5(&n, self.sky, self.v5_keep, self.v5_moved.as_deref()).filter(|c| c.x == cx && c.z == cz),
                Ok(None) => None,
                Err(e) => {
                    eprintln!("[isrv] 청크 {cx},{cz} 읽기 실패: {e} — 새로 만든다");
                    None
                }
            };
            match loaded {
                Some(c) => {
                    let need_light = !c.light_populated;
                    // ---- raid1165 ---- 벌집 타일 틱 등록
                    crate::mob::hive::on_load(self.dim, &c.extra);
                    self.chunks.insert((cx, cz), c);
                    self.v6_note(0, cx, cz, false);
                    self.gen.loaded(cx, cz);
                    if need_light {
                        self.init_light(cx, cz);
                    }
                }
                None => {
                    let gen = std::mem::replace(&mut self.gen, Box::new(crate::gen::PlaceholderGen));
                    self.insert_generated(cx, cz, &*gen);
                    self.gen = gen;
                }
            }
            self.populate_check(cx, cz);
        }
        self.chunks.get_mut(&(cx, cz)).unwrap()
    }

    /// 생성기 지형으로 청크를 만들어 넣고 빛을 채운다 (장식 검사는 부르는 쪽 몫)
    fn insert_generated(&mut self, cx: i32, cz: i32, gen: &dyn ChunkGen) {
        let g = gen.generate(cx, cz);
        let mut c = Chunk::empty(cx, cz, self.sky);
        for (i, &b) in g.blocks.iter().enumerate() {
            if b != 0 {
                c.set((i & 15) as i32, (i >> 8) as i32, ((i >> 4) & 15) as i32, b);
            }
        }
        c.biomes = g.biomes;
        crate::gen116::apply_extra(&mut c, &g);
        c.recalc_height();
        c.flat = crate::flat::on(); // ---- isflat ----
        self.chunks.insert((cx, cz), c);
        self.v6_note(0, cx, cz, true);
        self.init_light(cx, cz);
    }

    /// ---- mods v6 서버 ---- 청크 사건 하나 적기 (구독이 없으면 아무것도 안 함)
    #[inline]
    fn v6_note(&mut self, k: u8, cx: i32, cz: i32, fresh: bool) {
        if let Some(v) = self.v6_chunks.as_mut() {
            if v.len() < 65536 {
                v.push((k, cx, cz, fresh));
            }
        }
    }

    /// 정품 amy.a(IChunkProvider, IChunkProvider, x, z) populateChunk: 이 청크가 네 귀퉁이 중 하나인 꾸미기 묶음마다
    fn populate_check(&mut self, cx: i32, cz: i32) {
        for (ox, oz) in [(0, 0), (-1, 0), (0, -1), (-1, -1)] {
            self.try_populate(cx + ox, cz + oz);
        }
    }

    fn try_populate(&mut self, cx: i32, cz: i32) {
        let ready = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().all(|(a, b)| self.chunks.contains_key(&(cx + a, cz + b)));
        if !ready || !self.gen.populates() || self.chunks[&(cx, cz)].populated {
            return;
        }
        self.chunks.get_mut(&(cx, cz)).unwrap().populated = true;
        // 장식이 처음 건드리는 청크는 진짜 생성기(지형 전용 잠금)로 적재 — Populate::ensure
        let gen = std::mem::replace(&mut self.gen, Box::new(crate::gen::PlaceholderGen));
        let mark = self.changed.len();
        let mut p = Populate { w: self, gen: &*gen, newly: Vec::new(), touched: HashSet::new() };
        let t = crate::prof::Mark::new();
        gen.populate(cx, cz, &mut p);
        let Populate { newly, touched, .. } = p;
        t.done(&mut self.prof, "populate.gen");
        self.gen = gen;
        // 장식은 칸마다 S23 대신 바뀐 청크 통째 다시 보내기 (이미 보낸 청크만, server 가 처리)
        self.changed.truncate(mark);
        self.resend.extend(touched);
        let t = crate::prof::Mark::new();
        self.flush_light();
        t.done(&mut self.prof, "populate.light");
        // ---- mods v6 서버 ---- 정품 꾸미기(amy.a populateChunk)가 끝난 이 묶음 → CHUNK_POPULATE (모드 장식 자리)
        self.v6_note(1, cx, cz, false);
        for (x, z) in newly {
            self.populate_check(x, z);
        }
    }

    pub fn get(&self, x: i32, y: i32, z: i32) -> u16 {
        match self.chunks.get(&key(x, z)) {
            Some(c) => c.get(x & 15, y, z & 15),
            None => 0,
        }
    }

    pub fn get_loading(&mut self, x: i32, y: i32, z: i32) -> u16 {
        self.load_chunk(x >> 4, z >> 4).get(x & 15, y, z & 15)
    }

    /// adm.a(cj, alz, int flags) setBlockState 의 핵심: 칸 바꾸기 + 높이·빛 + 변경 기록. 이전 값
    pub fn set(&mut self, x: i32, y: i32, z: i32, state: u16) -> u16 {
        self.set_inner(x, y, z, state, true)
    }

    /// ---- isflat ---- 칸에 1.16 상태를 (1.16.5 모드): 서버 번호(flat::up) + 그 번호로 잃는 속성(물 잠김·모양 …)은 보존 칸. 이전 서버 번호
    pub fn set16(&mut self, x: i32, y: i32, z: i32, s16: u32) -> u16 {
        let raw = crate::flat::up(s16);
        let old = self.set(x, y, z, raw);
        if crate::flat::state16(raw) != s16 && (0..256).contains(&y) {
            self.load_chunk(x >> 4, z >> 4).set_keep(x & 15, y, z & 15, s16);
            self.changed.push((x, y, z));
        }
        old
    }

    /// ---- isflat ---- 칸의 1.16 상태 (보존 칸 먼저)
    pub fn get16(&self, x: i32, y: i32, z: i32) -> u32 {
        match self.chunks.get(&key(x, z)) {
            Some(c) => c.keep_at(x & 15, y, z & 15).unwrap_or_else(|| crate::flat::state16(c.get(x & 15, y, z & 15))),
            None => 0,
        }
    }

    /// ---- isflat ---- 블록 바꿈 패킷(S23·S22)에 실을 값: 보존 칸이면 0x10000 + 1.16 상태 (v1165 와이어가 풂), 아니면 서버 번호.
    /// 1.8.9·1.7·1.12 세계엔 보존 칸이 없어 늘 서버 번호 그대로
    pub fn wire_state(&self, x: i32, y: i32, z: i32) -> i32 {
        match self.chunks.get(&key(x, z)) {
            Some(c) => match c.keep_at(x & 15, y, z & 15) {
                Some(s) => 0x10000 + s as i32,
                None => c.get(x & 15, y, z & 15) as i32,
            },
            None => 0,
        }
    }

    /// flush = false 면 빛 갱신을 쌓아만 둔다 (장식 중 — 끝나고 한 번에)
    fn set_inner(&mut self, x: i32, y: i32, z: i32, state: u16, flush: bool) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        let c = self.load_chunk(x >> 4, z >> 4);
        let old = c.set(x & 15, y, z & 15, state);
        if old == state {
            return old;
        }
        let (lx, lz) = (x & 15, z & 15);
        let hi = (lz << 4 | lx) as usize;
        let old_h = c.height[hi];
        let op = block::row(state >> 4).opacity;
        // amy.a(cj, alz) 의 높이 갱신: 위에 놓인 빛막는 블록 → 높이 올림, 높이 칸을 비움 → 다시 계산
        if op > 0 && y >= old_h {
            c.height[hi] = y + 1;
        } else if op == 0 && y == old_h - 1 {
            c.recalc_height_at(lx, lz);
        }
        let new_h = c.height[hi];
        self.changed.push((x, y, z));
        if self.sky && new_h != old_h {
            // 하늘이 보이는 경계가 바뀐 줄: 그 사이 칸들의 하늘빛 원천이 바뀐다
            let (a, b) = (old_h.min(new_h), old_h.max(new_h));
            for yy in a..b {
                self.queue_light(x, yy, z);
            }
        }
        // 빛을 막는 정도·내는 빛이 같은 블록끼리 바뀌면(돌 → 광석 등) 빛은 그대로다
        let (ro, rn) = (block::row(old >> 4), block::row(state >> 4));
        if ro.opacity != rn.opacity || ro.light != rn.light {
            self.queue_light(x, y, z);
        }
        if flush {
            self.flush_light();
        }
        old
    }

    pub fn light(&self, sky: bool, x: i32, y: i32, z: i32) -> u8 {
        match self.chunks.get(&key(x, z)) {
            Some(c) => c.light(sky, x & 15, y, z & 15),
            None => {
                if sky && self.sky {
                    15
                } else {
                    0
                }
            }
        }
    }

    fn set_light(&mut self, sky: bool, x: i32, y: i32, z: i32, v: u8) {
        if let Some(c) = self.chunks.get_mut(&key(x, z)) {
            c.set_light(sky, x & 15, y, z & 15, v);
        }
    }

    /// 이 칸이 스스로 가지는 빛 (하늘: 높이 위면 15 / 블록: 내는 빛)
    fn source(&self, sky: bool, x: i32, y: i32, z: i32) -> u8 {
        if sky {
            match self.chunks.get(&key(x, z)) {
                Some(c) if y >= c.height[((z & 15) << 4 | (x & 15)) as usize] => 15,
                Some(_) => 0,
                None => 15,
            }
        } else {
            block::row(self.get(x, y, z) >> 4).light
        }
    }

    fn opacity(&self, x: i32, y: i32, z: i32) -> u8 {
        block::row(self.get(x, y, z) >> 4).opacity
    }

    pub fn queue_light(&mut self, x: i32, y: i32, z: i32) {
        self.light_queue.push_back((x, y, z));
    }

    /// 쌓인 칸들의 빛을 다시 맞춘다 (adm.c(ads, cj) checkLightFor 와 같은 결과를 내는 BFS: 줄이기 → 다시 채우기)
    pub fn flush_light(&mut self) {
        let starts: Vec<_> = self.light_queue.drain(..).collect();
        if starts.is_empty() {
            return;
        }
        for sky in [true, false] {
            if sky && !self.sky {
                continue;
            }
            self.relight(sky, &starts);
        }
    }

    fn expected(&self, sky: bool, x: i32, y: i32, z: i32) -> u8 {
        let src = self.source(sky, x, y, z);
        if src >= 15 {
            return src;
        }
        let op = self.opacity(x, y, z).max(1);
        if op >= 15 {
            return src;
        }
        let mut best = src;
        for (dx, dy, dz) in DIRS {
            let ny = y + dy;
            if !(0..256).contains(&ny) {
                continue;
            }
            let l = self.light(sky, x + dx, ny, z + dz);
            best = best.max(l.saturating_sub(op));
        }
        best
    }

    fn relight(&mut self, sky: bool, starts: &[(i32, i32, i32)]) {
        let mut dec: VecDeque<(i32, i32, i32, u8)> = VecDeque::new();
        let mut inc: VecDeque<(i32, i32, i32)> = VecDeque::new();
        for &(x, y, z) in starts {
            if !(0..256).contains(&y) {
                continue;
            }
            let cur = self.light(sky, x, y, z);
            let want = self.expected(sky, x, y, z);
            if want < cur {
                self.set_light(sky, x, y, z, 0);
                dec.push_back((x, y, z, cur));
            } else if want > cur {
                self.set_light(sky, x, y, z, want);
                inc.push_back((x, y, z));
            }
        }
        // 줄이기: 이 칸 빛에 기대던 이웃을 0 으로, 더 밝은 이웃은 다시 퍼뜨릴 원천으로
        let mut budget = 200_000usize;
        while let Some((x, y, z, old)) = dec.pop_front() {
            budget = budget.saturating_sub(1);
            if budget == 0 {
                break;
            }
            let src = self.source(sky, x, y, z);
            if src > 0 {
                self.set_light(sky, x, y, z, src);
                inc.push_back((x, y, z));
            }
            for (dx, dy, dz) in DIRS {
                let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                if !(0..256).contains(&ny) || !self.chunks.contains_key(&key(nx, nz)) {
                    continue;
                }
                let l = self.light(sky, nx, ny, nz);
                if l == 0 {
                    continue;
                }
                if l < old && self.source(sky, nx, ny, nz) < l {
                    self.set_light(sky, nx, ny, nz, 0);
                    dec.push_back((nx, ny, nz, l));
                } else {
                    inc.push_back((nx, ny, nz));
                }
            }
        }
        // 채우기
        while let Some((x, y, z)) = inc.pop_front() {
            budget = budget.saturating_sub(1);
            if budget == 0 {
                break;
            }
            let l = self.light(sky, x, y, z);
            if l <= 1 {
                continue;
            }
            for (dx, dy, dz) in DIRS {
                let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                if !(0..256).contains(&ny) || !self.chunks.contains_key(&key(nx, nz)) {
                    continue;
                }
                let op = self.opacity(nx, ny, nz).max(1);
                let nv = l.saturating_sub(op);
                if nv > self.light(sky, nx, ny, nz) {
                    self.set_light(sky, nx, ny, nz, nv);
                    inc.push_back((nx, ny, nz));
                }
            }
        }
    }

    /// 새 청크 빛 채우기 (amy.b() generateSkylightMap + 블록빛 원천): 줄마다 하늘빛을 내려 긋고, 옆으로·이웃 청크로 퍼뜨린다
    pub fn init_light(&mut self, cx: i32, cz: i32) {
        let seeds = self.chunks.get_mut(&(cx, cz)).unwrap().seed_light();
        self.finish_light(cx, cz, &seeds);
    }

    /// 청크 안쪽 빛은 이미 심어져 있다 (`Chunk::seed_light` — 생성 스레드가 해도 되는 부분).
    /// 여기서는 이웃이 있어야 하는 부분만: 옆 줄이 더 깊은 곳 → 옆으로 퍼질 원천, 청크 경계 칸.
    fn finish_light(&mut self, cx: i32, cz: i32, seeds_block: &[(i32, i32, i32)]) {
        let sky = self.sky;
        let mut seeds_sky = Vec::new();
        if sky {
            // 하늘이 보이는 칸 중 옆 줄이 더 깊은 곳 → 옆으로 퍼질 원천. 청크 경계는 이웃의 빛도 들여온다
            let heights = self.chunks[&(cx, cz)].height;
            for z in 0..16 {
                for x in 0..16 {
                    let h = heights[(z << 4 | x) as usize];
                    let mut deepest = h;
                    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let (nx, nz) = (x + dx, z + dz);
                        let nh = if (0..16).contains(&nx) && (0..16).contains(&nz) {
                            heights[(nz << 4 | nx) as usize]
                        } else {
                            match self.chunks.get(&key(cx * 16 + nx, cz * 16 + nz)) {
                                Some(n) => n.height[((nz & 15) << 4 | (nx & 15)) as usize],
                                None => h,
                            }
                        };
                        deepest = deepest.max(nh);
                    }
                    for y in h..deepest.min(256) {
                        seeds_sky.push((cx * 16 + x, y, cz * 16 + z));
                    }
                }
            }
        }
        // 이웃 청크 경계 칸: 이웃 쪽 빛이 이 청크로 흘러들게, 그리고 이 청크 빛이 이웃으로 흘러가게
        // 하늘빛은 두 줄 높이 중 큰 것 위로는 어디나 15 라 퍼뜨릴 게 없다 → 그 아래만 본다
        let own_top = *self.chunks[&(cx, cz)].height.iter().max().unwrap_or(&0);
        let mut border = Vec::new();
        for i in 0..16 {
            for (x, z) in [(-1, i), (16, i), (i, -1), (i, 16)] {
                let (wx, wz) = (cx * 16 + x, cz * 16 + z);
                if let Some(n) = self.chunks.get(&key(wx, wz)) {
                    let nh = n.height[((wz & 15) << 4 | (wx & 15)) as usize];
                    let top = (own_top.max(nh) + 1).min(256);
                    let lit_top = n.sections.iter().rposition(|s| s.is_some()).map(|k| k as i32 * 16 + 16).unwrap_or(0);
                    for y in 0..top.max(lit_top.min(256)) {
                        border.push((wx, y, wz));
                    }
                }
            }
        }
        for (s, seeds) in [(true, seeds_sky), (false, seeds_block.to_vec())] {
            if s && !sky {
                continue;
            }
            let mut inc: VecDeque<_> = seeds.into();
            for &(x, y, z) in &border {
                if self.light(s, x, y, z) > 1 {
                    inc.push_back((x, y, z));
                }
            }
            while let Some((x, y, z)) = inc.pop_front() {
                let l = self.light(s, x, y, z);
                if l <= 1 {
                    continue;
                }
                for (dx, dy, dz) in DIRS {
                    let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                    if !(0..256).contains(&ny) || !self.chunks.contains_key(&key(nx, nz)) {
                        continue;
                    }
                    let op = self.opacity(nx, ny, nz).max(1);
                    let nv = l.saturating_sub(op);
                    if nv > self.light(s, nx, ny, nz) {
                        self.set_light(s, nx, ny, nz, nv);
                        inc.push_back((nx, ny, nz));
                    }
                }
            }
        }
    }

    /// 가장 높은 고체(액체 제외) 위 칸 y (adm.r(cj) getTopSolidOrLiquidBlock 비슷하게: 빛막는 블록 기준)
    pub fn top_y(&mut self, x: i32, z: i32) -> i32 {
        let c = self.load_chunk(x >> 4, z >> 4);
        c.height[((z & 15) << 4 | (x & 15)) as usize]
    }

    // ───────── 청크 패킷 본문 캐시 (docs/lanes/rs-perf2.md) ─────────

    /// 청크 하나의 S26/S21 본문(전체, 단면 표 0xFFFF 기준) — 정품 `gx.a(amy, true, 65535)`.
    /// 같은 청크를 여러 플레이어에게 보낼 때 이미 만든 것을 그대로 쓴다. 청크 rev 가 바뀌었으면
    /// (블록·빛이 바뀌었으면) 다시 만든다. 돌려주는 `Arc` 는 여러 연결에 같은 바이트를 보내도 된다.
    pub fn chunk_body(&mut self, cx: i32, cz: i32) -> Option<(u16, std::sync::Arc<Vec<u8>>)> {
        let k = (cx, cz);
        let c = self.chunks.get(&k)?;
        if self.packet_cache_on {
            if let Some(b) = self.packet_cache.get(&k) {
                if b.rev == c.rev {
                    self.packet_hits += 1;
                    return Some((b.mask, b.data.clone()));
                }
            }
        }
        self.packet_misses += 1;
        let rev = c.rev;
        let (mask, d) = c.encode(true, 0xFFFF);
        let d = std::sync::Arc::new(d);
        if self.packet_cache_on {
            self.packet_bytes += d.len();
            self.packet_seq += 1;
            let seq = self.packet_seq;
            if let Some(old) = self.packet_cache.insert(k, Body { rev, mask, data: d.clone(), seq }) {
                self.packet_bytes = self.packet_bytes.saturating_sub(old.data.len());
            }
            self.evict_packet_cache();
        }
        Some((mask, d))
    }

    /// 캐시 상한 (바이트). 넘으면 가장 오래전에 넣은 것부터 버린다.
    /// 10명이 같은 자리에 있을 때 441청크 × 74KB ≈ 32MiB 라 그보다 넉넉히 둔다.
    const PACKET_CACHE_MAX: usize = 48 << 20;

    fn evict_packet_cache(&mut self) {
        while self.packet_bytes > Self::PACKET_CACHE_MAX && !self.packet_cache.is_empty() {
            let Some(oldest) = self.packet_cache.iter().min_by_key(|(_, b)| b.seq).map(|(k, _)| *k) else { break };
            if let Some(b) = self.packet_cache.remove(&oldest) {
                self.packet_bytes = self.packet_bytes.saturating_sub(b.data.len());
            }
        }
    }

    /// 캐시에서 청크 하나를 뺀다 (내리기·다시 만들기)
    fn drop_packet(&mut self, k: (i32, i32)) {
        if let Some(b) = self.packet_cache.remove(&k) {
            self.packet_bytes = self.packet_bytes.saturating_sub(b.data.len());
        }
    }

    /// 캐시 상태 (시험·보고용): (칸 수, 바이트)
    pub fn packet_cache_stats(&self) -> (usize, usize) {
        (self.packet_cache.len(), self.packet_bytes)
    }

    /// 캐시 적중/빗나감 (ISRV_PROFILE 보고용)
    pub fn packet_cache_hits(&self) -> (u64, u64) {
        (self.packet_hits, self.packet_misses)
    }

    /// 청크 저장 (정품 ld.a(boolean, nu) saveChunks / aqn.a(adm, amy) saveChunk).
    /// only_dirty 면 바뀐 것만. 정품은 여기서 청크를 **목록 순서대로** NBT 로 직렬화해
    /// ThreadedAnvilChunkStorage 대기열에 넣고 File IO Thread(auc)가 디스크에 쓴다 — 이 함수는
    /// 기다리지 않는다. isrv 도 같다: 스냅샷(단면 배열은 Arc 공유라 싸다)을 대기열에 넣고,
    /// NBT 직렬화+zlib 는 `isrv-save-*` 워커가, 지역 파일 쓰기는 틱마다 [`World::poll_saves`] 가
    /// 조금씩 한다. 저장 작업이 남은 채로 세계가 바뀌어도 스냅샷은 그대로라 경쟁 조건이 없다.
    ///
    /// 정품 근거: 900틱 자동 저장은 `MinecraftServer.A()` → `a(true)` → `le.a(true,null)` →
    /// `ld.a(true,null)` 로 **상한 없이** dirty 청크 전부를 저장한다(24청크 상한은 `ld.a(false,..)`
    /// 쪽인데 정품 서버 코드가 부르지 않는다 — docs/lanes/rs-perf2.md).
    pub fn save(&mut self, only_dirty: bool) -> io::Result<usize> {
        let mut keys: Vec<_> = self.chunks.iter().filter(|(_, c)| !only_dirty || c.dirty).map(|(k, _)| *k).collect();
        // 정품은 적재 목록(this.h) 순서 — 우리는 좌표 순으로 고정한다 (순서는 결과에 영향 없음)
        keys.sort();
        let mut n = 0;
        if self.save_pool.is_none() {
            // 워커 없음 = 예전 그대로 이 스레드에서 직렬화·압축·쓰기 (성능 비교의 「바꾸기 전」)
            for k in keys {
                let nbt = self.chunks[&k].to_nbt(self.time);
                self.regions.write(k.0, k.1, &nbt)?;
                self.chunks.get_mut(&k).unwrap().dirty = false;
                n += 1;
            }
            self.regions.flush()?;
            return Ok(n);
        }
        for k in keys {
            // 정품 amy.f(false) setHasEntities(false) + saveChunk 안의 setChunkModified(false):
            // 대기열에 넣는 순간 dirty 를 지운다. 그 뒤에 바뀌면 다시 dirty 가 되어 다음 저장에 잡힌다.
            self.chunks.get_mut(&k).unwrap().dirty = false;
            let snap = self.chunks[&k].clone();
            self.save_queue.push_back((k, snap));
            n += 1;
        }
        self.pump_save_jobs()?;
        if std::env::var_os("ISRV_DEBUG_SAVE").is_some() {
            eprintln!("[save] 차원 {}: dirty 청크 {n}개를 대기열에", self.dim);
        }
        Ok(n)
    }

    /// 대기열의 스냅샷을 저장 워커에 넘긴다 (진행 중이 창을 넘지 않게 — 압축 결과가 메모리에 쌓이지 않게)
    fn pump_save_jobs(&mut self) -> io::Result<()> {
        const WINDOW: usize = 64;
        while !self.save_queue.is_empty() && self.save_jobs.len() < WINDOW {
            let (k, c) = self.save_queue.pop_front().unwrap();
            self.submit_save(k, c)?;
        }
        Ok(())
    }

    /// 저장 작업 하나를 워커에 넘기고, 이 청크의 최신 작업 id 를 적는다 (오래된 사본이 나중에
    /// 디스크에 덮어쓰지 않게 — [`World::take_save`])
    fn submit_save(&mut self, k: (i32, i32), c: Chunk) -> io::Result<()> {
        let id = self.save_next;
        self.save_next += 1;
        let ok = self.save_pool.as_ref().is_some_and(|p| p.submit(id, k.0, k.1, c, self.time));
        if !ok {
            return Err(io::Error::other("저장 작업을 넘길 수 없음"));
        }
        self.save_jobs.insert(id, k);
        self.save_newest.insert(k, id);
        Ok(())
    }

    /// 끝난 저장 작업 하나를 받아 지역 파일에 쓴다. 그 사이 같은 청크의 더 새 사본이 있으면 버린다
    fn take_save(&mut self, wait: Option<std::time::Duration>) -> io::Result<bool> {
        let got = self.save_pool.as_ref().and_then(|p| p.take(wait));
        let Some((id, cx, cz, data)) = got else { return Ok(false) };
        self.save_jobs.remove(&id);
        let k = (cx, cz);
        if self.save_newest.get(&k) == Some(&id) {
            self.save_newest.remove(&k);
            if !data.is_empty() {
                self.regions.write_z(cx, cz, &data)?;
            }
        }
        Ok(true)
    }

    /// 청크 여러 개를 지역 파일에 쓴다 (내리기 — 압축은 저장 작업 스레드가 병렬로).
    /// 여기서 기다리지 않고 넘기기만 한다: 압축이 끝난 것은 [`World::poll_saves`] 가 틱마다 받아 쓴다
    /// (정품도 unloadQueuedChunks 가 틱마다 조금씩 — 한 틱이 수백 ms 막히지 않게).
    fn write_chunks(&mut self, list: Vec<((i32, i32), Chunk)>) -> io::Result<()> {
        for (k, c) in list {
            if self.save_pool.is_none() {
                self.regions.write(k.0, k.1, &c.to_nbt(self.time))?;
                continue;
            }
            self.submit_save(k, c)?;
        }
        Ok(())
    }

    /// 저장 작업 스레드가 끝낸 것을 지역 파일에 쓴다 (틱마다). 없으면 0.
    /// 한 틱에 쓰는 청크 수를 묶어 둔다 — 정품은 File IO Thread 가 따로 쓰지만 우리는 지역 파일
    /// 핸들이 하나라 서버 스레드가 쓰므로, 틱이 길어지지 않게 나눈다.
    pub fn poll_saves(&mut self) -> io::Result<usize> {
        const WRITE_PER_TICK: usize = 64;
        self.pump_save_jobs()?;
        let mut n = 0;
        while n < WRITE_PER_TICK && self.take_save(None)? {
            n += 1;
        }
        // 내리기로 놓은 청크의 압축·기록이 다 끝났으면 이제 빈 힙을 OS 로 (할당기가 쥐고 있던 것)
        if self.trim_wanted && self.save_jobs.is_empty() && self.save_queue.is_empty() {
            self.trim_wanted = false;
            std::thread::Builder::new().name("isrv-trim".into()).spawn(trim_heap).ok();
        }
        Ok(n)
    }

    /// 남은 저장 작업이 다 끝날 때까지 받아 쓴다 (종료·`/save-all flush`·일시정지 앞).
    /// 정품 `le.n()` → `ld.c()` → `anj.b()`(대기열을 디스크로 다 비운다)와 같은 뜻.
    pub fn flush_saves(&mut self) -> io::Result<()> {
        if self.save_pool.is_none() {
            return Ok(());
        }
        let mut idle = std::time::Instant::now();
        loop {
            while let Some((k, c)) = self.save_queue.pop_front() {
                self.submit_save(k, c)?;
            }
            if self.save_jobs.is_empty() {
                break;
            }
            if !self.take_save(Some(std::time::Duration::from_millis(200)))? && idle.elapsed() > std::time::Duration::from_secs(60) {
                return Err(io::Error::other("저장 작업 스레드가 응답하지 않음"));
            }
            idle = std::time::Instant::now();
        }
        self.regions.flush()
    }

    /// 이 청크의 저장이 아직 지역 파일에 안 써졌나 (대기열 또는 작업 스레드)
    fn save_pending(&self, k: (i32, i32)) -> bool {
        self.save_newest.contains_key(&k) || self.save_queue.iter().any(|(q, _)| *q == k)
    }

    /// 저장이 아직 남았는가 (시험·보고용)
    pub fn saves_pending(&self) -> usize {
        self.save_queue.len() + self.save_jobs.len()
    }

    /// 아무 플레이어도 안 보는 청크를 저장하고 내린다 (ChunkProviderServer.unloadQueuedChunks)
    pub fn unload_except(&mut self, keep: &HashSet<(i32, i32)>) -> io::Result<()> {
        let drop: Vec<_> = self.chunks.keys().filter(|k| !keep.contains(k)).copied().collect();
        if drop.len() < 64 {
            return Ok(());
        }
        let mut list = Vec::new();
        for k in drop {
            self.drop_packet(k);
            let c = self.chunks.remove(&k).unwrap();
            if c.dirty {
                list.push((k, c));
            }
        }
        if !list.is_empty() {
            // 청크(단면 상자·NBT)를 많이 놓았다 — 압축·기록이 끝나면 poll_saves 가 힙을 OS 로 돌려준다.
            // (할당기가 빈 힙을 쥐고 있어 RSS 가 안 줄어든다 — docs/lanes/rs-mt.md 「메모리」)
            self.trim_wanted = true;
        }
        self.write_chunks(list)?;
        Ok(())
    }
}

/// glibc 빈 힙 반환 (리눅스·gnu 한정, 다른 곳은 아무것도 안 함)
pub(crate) fn trim_heap() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        // SAFETY: malloc_trim 은 glibc 가 제공하는 힙 정리 함수로, 인자 0 은 "가능한 만큼 돌려줌"
        unsafe {
            malloc_trim(0);
        }
    }
}

struct Populate<'a, 'g> {
    w: &'a mut World,
    gen: &'g dyn ChunkGen,
    /// 장식 중 새로 적재한 청크 (장식이 끝난 뒤 populateChunk 검사)
    newly: Vec<(i32, i32)>,
    touched: HashSet<(i32, i32)>,
}

impl BlockAccess for Populate<'_, '_> {
    fn get(&self, x: i32, y: i32, z: i32) -> u16 {
        if self.w.prof.on {
            self.w.pop_gets.set(self.w.pop_gets.get() + 1);
        }
        self.w.get(x, y, z)
    }
    /// 장식의 대부분 접근: 청크가 있으면 해시 조회 한 번으로 끝낸다 (정품 provideChunk 는 이미 있는 청크를 그대로 준다)
    fn get_ensuring(&mut self, x: i32, y: i32, z: i32) -> u16 {
        if self.w.prof.on {
            self.w.pop_gets.set(self.w.pop_gets.get() + 1);
        }
        if !(0..256).contains(&y) {
            return 0;
        }
        if let Some(c) = self.w.chunks.get(&key(x, z)) {
            return c.get(x & 15, y, z & 15);
        }
        self.ensure(x >> 4, z >> 4);
        self.w.get(x, y, z)
    }
    fn set_ensuring(&mut self, x: i32, y: i32, z: i32, state: u16) {
        if !(0..256).contains(&y) {
            return;
        }
        if !self.w.chunks.contains_key(&key(x, z)) {
            self.ensure(x >> 4, z >> 4);
        }
        self.set(x, y, z, state);
    }
    fn set(&mut self, x: i32, y: i32, z: i32, state: u16) {
        if self.w.prof.on {
            self.w.pop_sets += 1;
        }
        if !(0..256).contains(&y) {
            return;
        }
        self.ensure(x >> 4, z >> 4);
        if self.w.set_inner(x, y, z, state, false) != state {
            self.touched.insert((x >> 4, z >> 4));
        }
    }
    /// 정품 ChunkProviderServer.provideChunk → loadChunk: 없으면 region, 그래도 없으면 진짜 지형
    fn ensure(&mut self, cx: i32, cz: i32) {
        if self.w.prof.on {
            self.w.pop_ensures += 1;
        }
        if self.w.chunks.contains_key(&(cx, cz)) {
            return;
        }
        let loaded = self.w.regions.read(cx, cz).ok().flatten().and_then(|n| Chunk::from_nbt_v5(&n, self.w.sky, self.w.v5_keep, self.w.v5_moved.as_deref())).filter(|c| c.x == cx && c.z == cz);
        self.w.pop_created += 1;
        match loaded {
            Some(c) => {
                let need_light = !c.light_populated;
                self.w.chunks.insert((cx, cz), c);
                self.w.v6_note(0, cx, cz, false);
                self.gen.loaded(cx, cz);
                if need_light {
                    self.w.init_light(cx, cz);
                }
            }
            None => self.w.insert_generated(cx, cz, self.gen),
        }
        self.newly.push((cx, cz));
    }
    fn height(&self, x: i32, z: i32) -> i32 {
        match self.w.chunks.get(&key(x, z)) {
            Some(c) => c.height[((z & 15) << 4 | (x & 15)) as usize],
            None => 0,
        }
    }
    fn biome(&self, x: i32, z: i32) -> Option<u8> {
        self.w.chunks.get(&key(x, z)).map(|c| c.biome(x & 15, z & 15)).filter(|&b| b != 0xFF)
    }
    fn is_loaded(&self, cx: i32, cz: i32) -> bool {
        self.w.is_loaded(cx, cz)
    }
    fn set_tile(&mut self, tile: crate::nbt::Compound) {
        let (x, y, z) = (tile.int("x") as i32, tile.int("y") as i32, tile.int("z") as i32);
        let Some(c) = self.w.chunks.get_mut(&key(x, z)) else { return };
        if !matches!(c.extra.get("TileEntities"), Some(crate::nbt::Tag::List(..))) {
            c.extra.set("TileEntities", crate::nbt::Tag::List(10, vec![]));
        }
        if let Some(crate::nbt::Tag::List(_, v)) = c.extra.get_mut("TileEntities") {
            v.retain(|t| !t.compound().is_some_and(|t| t.int("x") == x as i64 && t.int("y") == y as i64 && t.int("z") == z as i64));
            v.push(crate::nbt::Tag::Compound(tile));
        }
        c.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gen::FlatGen;

    fn world(tag: &str) -> (World, PathBuf) {
        let dir = crate::scratch().join(format!("isrv-world-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (World::new(&dir, 0, Box::new(FlatGen::classic())), dir)
    }

    /// 청크 패킷 본문 캐시: 같은 청크는 한 번만 만들고(같은 Arc), 바이트는 직접 encode 한 것과 같고,
    /// 블록이 바뀌면 새로 만든다.
    #[test]
    fn chunk_body_cache_matches_encode_and_invalidates() {
        let (mut w, dir) = world("pktcache");
        for i in 0..70 {
            w.load_chunk(i, 0);
        }
        w.set(3, 70, 4, (35 << 4) | 14);
        let (m1, d1) = w.chunk_body(0, 0).unwrap();
        let (_m2, d2) = w.chunk_body(0, 0).unwrap();
        assert!(std::sync::Arc::ptr_eq(&d1, &d2), "두 번째는 캐시에서 그대로 와야 한다");
        // 직접 만든 것과 바이트가 같다 (정품 gx.a(amy,true,65535))
        let (m3, d3) = w.chunks[&(0, 0)].encode(true, 0xFFFF);
        assert_eq!((m1, &*d1), (m3, &d3), "캐시 본문 != 직접 encode");
        // 다른 청크는 다른 본문
        let (_, d4) = w.chunk_body(1, 0).unwrap();
        assert_ne!(&*d4, &*d1);
        // 블록을 바꾸면 rev 가 올라가 새로 만든다
        w.set(3, 71, 4, 1 << 4);
        let (m5, d5) = w.chunk_body(0, 0).unwrap();
        assert!(!std::sync::Arc::ptr_eq(&d1, &d5), "바뀐 청크는 캐시를 쓰면 안 된다");
        let (_, d6) = w.chunks[&(0, 0)].encode(true, 0xFFFF);
        assert_eq!(&*d5, &d6);
        assert_eq!(m5, m1, "단면 구성은 그대로");
        // 내리면 캐시에서도 빠진다 (내리기는 64청크부터 움직인다)
        assert_eq!(w.packet_cache_stats().0, 2);
        let mut keep = HashSet::new();
        keep.insert((1, 0));
        w.unload_except(&keep).unwrap();
        assert_eq!(w.packet_cache_stats().0, 1, "내린 청크의 본문이 캐시에 남았다");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// cmp1030 S2: 병렬 생성(작업 스레드)이 켜져 있어도 내렸던 청크는 지역 파일에서 불러와야 한다
    /// (정품 ld.c loadChunk: 파일 먼저, 없을 때만 생성). 저장이 아직 대기 중이어도 같다.
    #[test]
    fn request_chunk_reloads_saved_chunk_not_regenerates() {
        let (mut w, dir) = world("reload");
        assert!(w.start_workers(2) >= 2, "평지 생성기는 작업 스레드를 띄울 수 있어야 한다");
        for i in 0..70 {
            w.load_chunk(i, 0);
        }
        w.set(3, 70, 4, 41 << 4); // 금 블록 (0,0) 청크
        w.set(16 * 5 + 1, 70, 2, 57 << 4); // 다이아 블록 (5,0) 청크
        let mut keep = HashSet::new();
        keep.insert((69, 0));
        w.unload_except(&keep).unwrap();
        assert!(!w.is_loaded(0, 0));
        // 저장이 아직 작업 스레드에 있을 수 있는 채로 바로 다시 요청 (플레이어가 돌아온 것)
        assert!(!w.request_chunk(0, 0), "저장된 청크는 생성 작업으로 넘기지 않는다");
        assert!(w.is_loaded(0, 0));
        assert_eq!(w.get(3, 70, 4) >> 4, 41, "내렸다 불러온 청크의 블록이 사라졌다");
        // 저장이 다 쓰인 뒤에도
        w.flush_saves().unwrap();
        assert!(!w.request_chunk(5, 0));
        assert_eq!(w.get(16 * 5 + 1, 70, 2) >> 4, 57);
        // 파일에 없는 청크는 여전히 생성 작업으로
        assert!(w.request_chunk(200, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn torch_and_roof_light() {        let (mut w, dir) = world("light");
        for cx in -1..=1 {
            for cz in -1..=1 {
                w.load_chunk(cx, cz);
            }
        }
        assert_eq!(w.light(true, 0, 4, 0), 15);
        assert_eq!(w.light(true, 0, 3, 0), 0, "잔디 안은 하늘빛 0");
        w.set(0, 4, 0, 50 << 4 | 5);
        assert_eq!(w.light(false, 0, 4, 0), 14);
        assert_eq!(w.light(false, 3, 4, 0), 11);
        assert_eq!(w.light(false, -2, 4, -2), 10);
        // 지붕: (5..=7, 6, 5..=7) 돌 → 그 아래 (6,5,6) 은 하늘빛 15 아님, 옆에서 들어와 14 이하
        for x in 5..=7 {
            for z in 5..=7 {
                w.set(x, 6, z, 1 << 4);
            }
        }
        let under = w.light(true, 6, 5, 6);
        assert!(under < 15 && under >= 12, "지붕 밑 하늘빛 {under}");
        w.set(0, 4, 0, 0);
        assert_eq!(w.light(false, 3, 4, 0), 0, "횃불 치우면 블록빛 0");
        // 저장 → 다시 읽기
        w.save(false).unwrap();
        let mut w2 = World::new(&dir, 0, Box::new(FlatGen::classic()));
        w2.load_chunk(0, 0);
        assert_eq!(w2.get(6, 6, 6), 1 << 4);
        assert_eq!(w2.light(true, 6, 5, 6), under);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
