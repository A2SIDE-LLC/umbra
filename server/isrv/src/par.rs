//! 청크 생성 작업 스레드 풀 (docs/lanes/rs-mt.md).
//!
//! 지형 생성(`ChunkGen::generate`)과 초기 빛(청크 안쪽)은 시드+좌표만 쓰는 순수 계산이라 워커 스레드에서
//! 만든다. 장식(populate)·구조물 시작점 등록·이웃 청크 경계 빛 퍼뜨리기는 정품 순서가 중요하므로
//! 서버 스레드가 설치 순서대로 한다 ([`crate::world::World::pump_generation`]).
//!
//! 작업은 넣은 순서(id 증가)대로만 설치한다 — 정품이 청크를 적재하던 순서(장식 순서에 영향)를 그대로
//! 지키기 위해서다. 완료 순서는 제각각이므로 [`World`](crate::world::World) 가 id 로 줄을 세운다.

use crate::chunk::Chunk;
use crate::gen::ChunkGen;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

/// 워커가 만들어 보내는 것: 지형·높이표·청크 안쪽 빛을 채운 청크 + 블록빛 원천(월드 좌표)
pub struct PreChunk {
    pub chunk: Chunk,
    pub seeds: Vec<(i32, i32, i32)>,
}

/// 생성기 하나로부터 청크 하나를 만든다 (서버 스레드의 `insert_generated`+`init_light` 앞부분과 같은 결과)
pub fn build(gen: &dyn ChunkGen, cx: i32, cz: i32, sky: bool) -> PreChunk {
    let g = gen.generate(cx, cz);
    let mut c = Chunk::empty(cx, cz, sky);
    for (i, &b) in g.blocks.iter().enumerate() {
        if b != 0 {
            c.set((i & 15) as i32, (i >> 8) as i32, ((i >> 4) & 15) as i32, b);
        }
    }
    c.biomes = g.biomes;
    crate::gen116::apply_extra(&mut c, &g);
    c.recalc_height();
    let seeds = c.seed_light();
    PreChunk { chunk: c, seeds }
}

type Job = (u64, i32, i32, Instant);
type Done = (u64, i32, i32, PreChunk);

pub struct GenPool {
    jobs: Option<Sender<Job>>,
    done: Receiver<Done>,
    threads: Vec<JoinHandle<()>>,
    /// 워커가 실제로 계산한 시간 합 (us) — 보고용
    busy_us: Arc<AtomicU64>,
    /// 작업이 큐에서 기다린 시간 합 (us)
    wait_us: Arc<AtomicU64>,
    /// 끝낸 작업 수
    jobs_n: Arc<AtomicU64>,
}

impl GenPool {
    /// 워커 n 개. 생성기가 독립 지형 생성기를 못 주면(네더 등) None.
    pub fn new(gen: &dyn ChunkGen, n: usize, sky: bool) -> Option<GenPool> {
        if n < 2 {
            return None;
        }
        let workers: Vec<Box<dyn ChunkGen>> = (0..n).filter_map(|_| gen.terrain_worker()).collect();
        if workers.len() < 2 {
            return None;
        }
        let (jtx, jrx) = channel::<Job>();
        let (dtx, drx) = channel::<Done>();
        let jrx = Arc::new(Mutex::new(jrx));
        let busy_us = Arc::new(AtomicU64::new(0));
        let wait_us = Arc::new(AtomicU64::new(0));
        let jobs_n = Arc::new(AtomicU64::new(0));
        let mut threads = Vec::with_capacity(workers.len());
        for (k, g) in workers.into_iter().enumerate() {
            let jrx = jrx.clone();
            let dtx = dtx.clone();
            let busy_us = busy_us.clone();
            let wait_us = wait_us.clone();
            let jobs_n = jobs_n.clone();
            let t = std::thread::Builder::new().name(format!("isrv-gen-{k}")).spawn(move || {
                loop {
                    let job = match jrx.lock() {
                        Ok(rx) => rx.recv(),
                        Err(_) => break,
                    };
                    let Ok((id, cx, cz, submitted)) = job else { break };
                    wait_us.fetch_add(submitted.elapsed().as_micros() as u64, Ordering::Relaxed);
                    let t = Instant::now();
                    let pre = build(&*g, cx, cz, sky);
                    busy_us.fetch_add(t.elapsed().as_micros() as u64, Ordering::Relaxed);
                    jobs_n.fetch_add(1, Ordering::Relaxed);
                    if dtx.send((id, cx, cz, pre)).is_err() {
                        break;
                    }
                }
            });
            match t {
                Ok(t) => threads.push(t),
                Err(_) => break,
            }
        }
        if threads.len() < 2 {
            return None;
        }
        Some(GenPool { jobs: Some(jtx), done: drx, threads, busy_us, wait_us, jobs_n })
    }

    pub fn threads(&self) -> usize {
        self.threads.len()
    }

    pub fn submit(&self, id: u64, cx: i32, cz: i32) -> bool {
        match &self.jobs {
            Some(tx) => tx.send((id, cx, cz, Instant::now())).is_ok(),
            None => false,
        }
    }

    /// (워커 수, 계산 시간 합 us, 큐 대기 합 us, 끝낸 작업 수) — 보고용
    pub fn stats(&self) -> (usize, u64, u64, u64) {
        (self.threads.len(), self.busy_us.load(Ordering::Relaxed), self.wait_us.load(Ordering::Relaxed), self.jobs_n.load(Ordering::Relaxed))
    }

    /// 완료된 것 하나 (없으면 None)
    pub fn try_take(&self) -> Option<Done> {
        self.done.try_recv().ok()
    }
}

impl Drop for GenPool {
    fn drop(&mut self) {
        // 보내는 쪽을 먼저 닫아야 워커의 recv 가 Err 로 끝난다
        self.jobs = None;
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

/// 지역 저장 압축 작업: 청크 스냅샷 → NBT 직렬화 + zlib (정품 aqn.a(amy, adm, dn) 의 압축 부분)
pub struct SavePool {
    jobs: Option<Sender<(u64, i32, i32, Chunk, i64)>>,
    done: Receiver<(u64, i32, i32, Vec<u8>)>,
    threads: Vec<JoinHandle<()>>,
}

impl SavePool {
    pub fn new(n: usize) -> Option<SavePool> {
        if n < 1 {
            return None;
        }
        let (jtx, jrx) = channel::<(u64, i32, i32, Chunk, i64)>();
        let (dtx, drx) = channel::<(u64, i32, i32, Vec<u8>)>();
        let jrx = Arc::new(Mutex::new(jrx));
        let mut threads = Vec::new();
        for k in 0..n {
            let jrx = jrx.clone();
            let dtx = dtx.clone();
            let t = std::thread::Builder::new().name(format!("isrv-save-{k}")).spawn(move || {
                loop {
                    let job = match jrx.lock() {
                        Ok(rx) => rx.recv(),
                        Err(_) => break,
                    };
                    let Ok((id, cx, cz, c, time)) = job else { break };
                    let data = match crate::region::RegionFile::compress(&c.to_nbt(time)) {
                        Ok(d) => d,
                        Err(_) => Vec::new(),
                    };
                    if dtx.send((id, cx, cz, data)).is_err() {
                        break;
                    }
                }
            });
            match t {
                Ok(t) => threads.push(t),
                Err(_) => break,
            }
        }
        if threads.is_empty() {
            return None;
        }
        Some(SavePool { jobs: Some(jtx), done: drx, threads })
    }

    pub fn submit(&self, id: u64, cx: i32, cz: i32, c: Chunk, time: i64) -> bool {
        match &self.jobs {
            Some(tx) => tx.send((id, cx, cz, c, time)).is_ok(),
            None => false,
        }
    }

    /// 완료된 것 하나. `wait` 면 최대 그만큼 기다린다
    pub fn take(&self, wait: Option<std::time::Duration>) -> Option<(u64, i32, i32, Vec<u8>)> {
        match wait {
            Some(d) => self.done.recv_timeout(d).ok(),
            None => self.done.try_recv().ok(),
        }
    }

    pub fn threads(&self) -> usize {
        self.threads.len()
    }
}

impl Drop for SavePool {
    fn drop(&mut self) {
        self.jobs = None;
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}
