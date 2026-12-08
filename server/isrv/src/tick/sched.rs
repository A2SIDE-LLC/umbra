//! 예약 틱 (adm.a(cj, afh, int) scheduleUpdate / WorldServer.tickUpdates · adw NextTickListEntry 순서)

use super::*;

#[derive(Default)]
pub struct Scheduled {
    /// (때, 우선순위, 순번) → (x,y,z, 블록 id). 정품 adw.compareTo: 때 → 우선순위(작을수록 먼저) → 넣은 순서.
    queue: BTreeMap<(u64, i32, u64), (i32, i32, i32, u16)>,
    pending: std::collections::HashSet<(i32, i32, i32, u16)>,
    seq: u64,
}

impl Scheduled {
    pub fn add(&mut self, now: u64, delay: u64, x: i32, y: i32, z: i32, id: u16, prio: i32) {
        self.add_due(now + delay, prio, x, y, z, id);
    }
    /// adm.b(cj, afh, int i, int j) scheduleBlockUpdate — 때를 그대로 받는다 (i = 때 - 세계 시각)
    pub fn add_due(&mut self, due: u64, prio: i32, x: i32, y: i32, z: i32, id: u16) {
        if self.pending.insert((x, y, z, id)) {
            self.seq += 1;
            self.queue.insert((due, prio, self.seq), (x, y, z, id));
        }
    }
    /// le.a(aqe, false) getPendingBlockUpdates 의 상자 거르개 — x/z 만 본다 (y 는 안 본다)
    pub(super) fn pending_in(&self, minx: i32, maxx: i32, minz: i32, maxz: i32) -> Vec<(u64, i32, i32, i32, i32, u16)> {
        self.queue
            .iter()
            .filter(|(_, v)| v.0 >= minx && v.0 <= maxx && v.2 >= minz && v.2 <= maxz)
            .map(|(k, v)| (k.0, k.1, v.0, v.1, v.2, v.3))
            .collect()
    }
    pub(super) fn due(&mut self, now: u64, max: usize) -> Vec<(i32, i32, i32, u16)> {
        let mut out = Vec::new();
        while out.len() < max {
            let Some((&k, _)) = self.queue.iter().next() else { break };
            if k.0 > now {
                break;
            }
            let v = self.queue.remove(&k).unwrap();
            self.pending.remove(&v);
            out.push(v);
        }
        out
    }
    pub fn len(&self) -> usize {
        self.queue.len()
    }
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}

thread_local! {
    pub(super) static SCHED: std::cell::RefCell<Scheduled> = std::cell::RefCell::new(Scheduled::default());
}

thread_local! {
    pub(super) static PACKET_PHASE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 패킷 처리 구간 표시. 정품 MinecraftServer 는 패킷(futureTaskQueue)을 le.c() 의 세계 시각 +1 **전에**
/// 처리하므로 그 안에서 건 예약 틱은 한 틱 이른 시각 기준이다(le.c: `x.b(x.f()+1)` 뒤에 tickPending).
/// isrv 는 srv.tick 을 먼저 올리고 패킷을 처리하므로, 이 구간에서는 srv.tick - 1 을 기준으로 건다.
pub fn set_packet_phase(on: bool) {
    PACKET_PHASE.with(|c| c.set(on));
}

/// adm.K() 에 해당하는 예약 틱 기준 시각
pub(super) fn sched_now(srv: &Server) -> u64 {
    if PACKET_PHASE.with(|c| c.get()) {
        srv.tick.saturating_sub(1)
    } else {
        srv.tick
    }
}

pub fn schedule(srv: &Server, x: i32, y: i32, z: i32, id: u16, delay: u64) {
    SCHED.with(|s| s.borrow_mut().add(sched_now(srv), delay, x, y, z, id, 0));
}

/// 정품 World.updateBlockTick(pos, block, delay, priority). 작을수록 먼저 (-3 < -2 < -1 < 0).
pub fn schedule_prio(srv: &Server, x: i32, y: i32, z: i32, id: u16, delay: u64, prio: i32) {
    SCHED.with(|s| s.borrow_mut().add(sched_now(srv), delay, x, y, z, id, prio));
}

pub fn scheduled_count() -> usize {
    SCHED.with(|s| s.borrow().len())
}

/// le.a(aqe, false): 상자(x/z) 안의 예약 틱 목록. (때, 우선순위, x, y, z, 블록 id)
pub fn pending_in(minx: i32, maxx: i32, minz: i32, maxz: i32) -> Vec<(u64, i32, i32, i32, i32, u16)> {
    SCHED.with(|s| s.borrow().pending_in(minx, maxx, minz, maxz))
}

/// adm.b(cj, afh, int, int): 정해진 때로 예약 틱을 넣는다 (/clone 이 옮긴 자리에 다시 넣을 때)
pub fn schedule_at(x: i32, y: i32, z: i32, id: u16, due: u64, prio: i32) {
    SCHED.with(|s| s.borrow_mut().add_due(due, prio, x, y, z, id));
}

/// 차원 바꿔 끼우기 (dim.rs): 예약 틱은 세계마다 따로 (정품 WorldServer.pendingTickListEntries)
pub fn swap_sched(s: &mut Scheduled) {
    SCHED.with(|q| std::mem::swap(&mut *q.borrow_mut(), s));
}
