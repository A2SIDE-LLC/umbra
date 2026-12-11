//! mods v7 「몸」 — 탈것·물리 깃발의 서버 쪽 (wasm 없이도 도는 부분). `mc_srv_body` 링크는 [`super::body`] (mods 기능).

use super::{phys, seat, MobV7, Seat};
use crate::mob::{Extra, Mob};
use crate::proto::Out;
use crate::server::Server;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// ---- sbwengine ---- 스레드 CPU 시계 (`mods` 기능이 꺼진 빌드엔 pack 이 없어 벽시계)
#[cfg(feature = "mods")]
fn cpu_ns() -> u64 {
    super::pack::thread_cpu_ns()
}
#[cfg(not(feature = "mods"))]
fn cpu_ns() -> u64 {
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_nanos() as u64
}

/// 호출 하나의 남은 예산 (Runner 가 호출 앞에 [`CallBudget::arm`])
#[derive(Clone, Copy, Debug, Default)]
pub struct CallBudget {
    /// ---- sbwengine ---- 시작 스레드 CPU ns (벽시계 대신 — 서버 스레드가 밖에서 밀려난 시간은 예산에서 안 뺀다)
    t0: Option<u64>,
    left: Duration,
}

impl CallBudget {
    pub fn arm(&mut self, left: Duration) {
        self.t0 = Some(cpu_ns());
        self.left = left;
    }
    pub fn left_us(&self) -> i32 {
        let Some(t0) = self.t0 else { return 0 };
        let el = Duration::from_nanos(cpu_ns().saturating_sub(t0));
        if el >= self.left {
            return 0;
        }
        (self.left - el).as_micros().min(i32::MAX as u128) as i32
    }
}

/// 탄 사람 입력 (C0C) — 플레이어 eid → (strafe, forward, 깃발, 받은 서버 틱)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub strafe: f32,
    pub forward: f32,
    /// 1 점프 · 2 웅크림
    pub flags: u32,
    pub tick: u64,
}

thread_local! {
    pub(super) static INPUTS: RefCell<HashMap<i32, Input>> = RefCell::new(HashMap::new());
    /// NO_PUSH 몹 (남을 안 미는 것) — 몹 틱 앞에 다시 만든다
    static NO_PUSH: RefCell<HashSet<i32>> = RefCell::new(HashSet::new());
    /// ---- v7a ---- 마지막으로 보낸 회전 (eid → yaw, pitch, 틱)
    static ROT_SENT: RefCell<HashMap<i32, (f32, f32, u64)>> = RefCell::new(HashMap::new());
}

pub(super) fn v7_of(m: &Mob) -> Option<&MobV7> {
    match &m.x {
        Extra::V5(v) => Some(&v.v7),
        _ => None,
    }
}

pub(super) fn v7_mut(m: &mut Mob) -> Option<&mut MobV7> {
    match &mut m.x {
        Extra::V5(v) => Some(&mut v.v7),
        _ => None,
    }
}

/// 몹 물리 끔 (living.rs tick_one 이 본다)
pub fn frozen(m: &Mob) -> bool {
    v7_of(m).is_some_and(|v| v.frozen())
}

/// 추적 매 틱 (mob/track.rs)
pub fn every_tick(m: &Mob) -> bool {
    v7_of(m).is_some_and(|v| v.phys & phys::EVERY_TICK != 0)
}

/// ---- v7a ---- 청크 내리기(server.rs tick 200 마다) 앞: `KEEP_CHUNK` 몹 자리 청크 ± 1 을 남길 목록에
pub fn keep_chunks(srv: &Server, keep: &mut std::collections::HashSet<(i32, i32)>) {
    for m in srv.mobs.list.iter().filter(|m| !m.removed && v7_of(m).is_some_and(|v| v.phys & phys::KEEP_CHUNK != 0)) {
        let (cx, cz) = ((m.b.pos.x.floor() as i32) >> 4, (m.b.pos.z.floor() as i32) >> 4);
        for x in cx - 1..=cx + 1 {
            for z in cz - 1..=cz + 1 {
                keep.insert((x, z));
            }
        }
    }
}

/// ---- v7a ---- `KEEP_CHUNK` 몹 둘레(± 1 청크) 중 안 불러온 청크를 부른다 (저장된 것은 바로, 없는 것은 생성 작업) —
/// 정품은 블록을 읽으면(getBlockState → provideChunk) 청크가 불려 오므로, 사람 시야 밖으로 앞서 가는 편성 앞 차도 레일을 찾는다
fn load_kept(srv: &mut Server) {
    let mut want = std::collections::HashSet::new();
    keep_chunks(srv, &mut want);
    for (cx, cz) in want {
        if !srv.world.is_loaded(cx, cz) {
            srv.world.request_chunk(cx, cz);
        }
    }
}

/// 이 eid 는 남을 밀지 않는다 (living.rs 밀기 거름)
pub fn no_push(eid: i32) -> bool {
    NO_PUSH.with(|s| s.borrow().contains(&eid))
}

/// 몹 틱 앞 (mob::tick): NO_PUSH 목록
pub fn before_mobs(srv: &Server) {
    NO_PUSH.with(|s| {
        let mut s = s.borrow_mut();
        s.clear();
        s.extend(srv.mobs.list.iter().filter(|m| !m.removed && v7_of(m).is_some_and(|v| v.no_push())).map(|m| m.eid));
    });
}

/// 플레이어 탄 사람의 좌석 자리 (발): 탈것 발 + 회전한 좌석 + 플레이어 am(−0.35). 좌석이 없으면 정품 pk.al (y + 높이×0.75 + am)
pub fn rider_pos(m: &Mob) -> (f64, f64, f64) {
    let (x, y, z) = (m.b.pos.x, m.b.pos.y, m.b.pos.z);
    match v7_of(m).and_then(|v| v.seat) {
        Some(s) => {
            let o = super::seat_offset(&s, m.yaw, m.pitch, crate::mob::phys::mc_sin, crate::mob::phys::mc_cos);
            (x + o[0], y + o[1] - 0.35, z + o[2])
        }
        None => (x, y + crate::mob::mounted_offset(m) - 0.35, z),
    }
}

/// ---- v7a ---- `EVERY_TICK` 몹(모드 탈것·RTM 열차·대차)의 회전을 float 로 3 틱마다 (바뀌었거나 [`super::ROT_REFRESH`] 틱 지났으면).
/// 원본 RTM VehicleTrackerEntry 가 3 틱마다 PacketVehicleMovement(yaw·pitch float)를 보내는 것과 같은 몫.
/// 정품 추적 회전은 바이트·4 단계(5.625°)이고, 뒤이은 이동만 S15 에 정품 클라가 보간 중 각을 목표로 다시 잡아 1/3 에서 멈춘다 →
/// 열차가 기울거나 돌 때 클라 각이 서버와 몇 도씩 달라 좌석(운전실 9 칸 앞)이 그림에서 벗어났다 (shino 「기관실에서 벗어남」)
fn send_rot(srv: &Server) {
    let t = srv.tick;
    let mut out = Vec::new();
    ROT_SENT.with(|r| {
        let mut r = r.borrow_mut();
        for m in srv.mobs.list.iter() {
            if m.removed || !every_tick(m) || t.wrapping_add(m.eid as u32 as u64) % super::ROT_FREQ != 0 {
                continue;
            }
            let fresh = r.get(&m.eid).is_some_and(|&(y, p, at)| y == m.yaw && p == m.pitch && t.saturating_sub(at) < super::ROT_REFRESH);
            if !fresh {
                r.insert(m.eid, (m.yaw, m.pitch, t));
                out.push((m.eid, m.yaw, m.pitch, m.track.watchers.clone()));
            }
        }
        if t % 200 == 0 {
            r.retain(|e, _| srv.mobs.list.iter().any(|m| m.eid == *e && !m.removed));
        }
    });
    for (eid, y, p, ws) in out {
        let mut o = Out::id(0x3F);
        o.string(super::CH_ROT).bytes(&super::rot_encode(eid, y, p));
        for pl in srv.players.iter().filter(|pl| ws.contains(&pl.eid) && pl.v5.st == crate::v5::srv::St::Ready) {
            pl.conn.send_raw(o.0.clone());
        }
    }
}

fn seat_packet(eid: i32, s: Option<Seat>) -> Out {
    let mut o = Out::id(0x3F);
    o.string(super::CH_SEAT).bytes(&super::seat_encode(eid, s));
    o
}

/// 추적 시작 (mob/track.rs — 운반 엔티티 S0E 를 처음 보낸 사람에게): 좌석이 있으면 그 사람에게
pub fn on_track_start(m: &Mob, p: &crate::player::Player) {
    if let Some(s) = v7_of(m).and_then(|v| v.seat) {
        if p.v5.st == crate::v5::srv::St::Ready {
            p.conn.send(seat_packet(m.eid, Some(s)));
        }
    }
}

/// 몹 틱 뒤 (mob::tick 끝): 바뀐 좌석 보내기 · 플레이어 탄 사람 자리 · 없어진 탈것의 탄 사람 풀기
pub fn after_mobs(srv: &mut Server) {
    let mut dirty = Vec::new();
    for m in srv.mobs.list.iter_mut() {
        let (eid, ws) = (m.eid, m.track.watchers.clone());
        if let Some(v) = v7_mut(m) {
            if v.seat_dirty {
                v.seat_dirty = false;
                dirty.push((eid, v.seat, ws));
            }
        }
    }
    for (eid, s, ws) in dirty {
        for p in srv.players.iter().filter(|p| ws.contains(&p.eid) && p.v5.st == crate::v5::srv::St::Ready) {
            p.conn.send(seat_packet(eid, s));
        }
    }
    send_rot(srv);
    load_kept(srv);
    for i in 0..srv.players.len() {
        let Some(v) = srv.players[i].vehicle else { continue };
        let Some(m) = srv.mobs.list.iter().find(|m| m.eid == v && matches!(m.x, Extra::V5(_))) else {
            // v5 몹이었는데 없어짐 → 정품 adm.h: m = null 만 (S1B 없음, 클라는 S13 으로 푼다). 다른 탈것(수레·말…)은 그쪽이 맡는다
            if INPUTS.with(|s| s.borrow().contains_key(&srv.players[i].eid)) && !crate::ride::alive_elsewhere(srv, v) {
                srv.players[i].vehicle = None;
                srv.players[i].steer = (0.0, 0.0, false);
                INPUTS.with(|s| s.borrow_mut().remove(&srv.players[i].eid));
            }
            continue;
        };
        if m.removed || !m.alive() {
            let peid = srv.players[i].eid;
            srv.players[i].vehicle = None;
            srv.players[i].steer = (0.0, 0.0, false);
            INPUTS.with(|s| s.borrow_mut().remove(&peid));
            continue;
        }
        let (x, y, z) = rider_pos(m);
        let p = &mut srv.players[i];
        p.x = x;
        p.y = y;
        p.z = z;
        p.on_ground = true;
        p.fall = 0.0;
    }
}

/// C0C (mob/more2.rs steer 맨 앞): 내가 탄 것이 v5 몹이면 입력을 적고, 웅크림이면 (KEEP_SNEAK 아니면) 내린다. 처리했으면 true
pub fn steer(srv: &mut Server, i: usize, side: f32, forward: f32, jumping: bool, sneaking: bool) -> bool {
    let Some(v) = srv.players[i].vehicle else { return false };
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == v && matches!(m.x, Extra::V5(_))) else { return false };
    let peid = srv.players[i].eid;
    let flags = jumping as u32 | (sneaking as u32) << 1;
    let tick = srv.tick;
    INPUTS.with(|s| s.borrow_mut().insert(peid, Input { strafe: side, forward, flags, tick }));
    let keep = v7_of(&srv.mobs.list[mi]).and_then(|v| v.seat).is_some_and(|s| s.flags & seat::KEEP_SNEAK != 0);
    if sneaking && !keep {
        // wn.ak 웅크림 → pr.a(null) (돼지와 같은 길)
        dismount_player(srv, i);
    }
    true
}

/// 플레이어를 v5 몹에서 내린다 — pr.a(null) → pr.q dismountEntity 자리 + S1B −1 (pig.rs dismount 와 같다)
pub(super) fn dismount_player(srv: &mut Server, pi: usize) -> bool {
    let Some(v) = srv.players[pi].vehicle else { return false };
    let Some(m) = srv.mobs.list.iter().find(|m| m.eid == v && matches!(m.x, Extra::V5(_))) else { return false };
    let (vx, vz, vmin, vh) = (m.b.pos.x, m.b.pos.z, m.b.bb.min.y, m.b.height);
    let peid = srv.players[pi].eid;
    srv.players[pi].vehicle = None;
    srv.players[pi].steer = (0.0, 0.0, false);
    INPUTS.with(|s| s.borrow_mut().remove(&peid));
    let (x, y, z) = crate::mob::pig::dismount_spot(srv, pi, vx, vmin, vh, vz);
    srv.players[pi].x = x;
    srv.players[pi].y = y;
    srv.players[pi].z = z;
    srv.teleport(pi, None);
    let mut o = Out::id(0x1B);
    o.i32(peid).i32(-1).u8(0);
    crate::mob::broadcast_near(srv, vx, vz, &o);
    true
}

/// 이 엔티티가 탄 탈것 eid — 플레이어 `vehicle`, 몹 `riding`, 그 밖(정품 일반 엔티티·수레·갑옷 거치대)은 `ride::riding_of` (pk.m)
pub(super) fn vehicle_of(srv: &Server, eid: i32) -> Option<i32> {
    if let Some(p) = srv.players.iter().find(|p| p.joined && p.eid == eid) {
        return p.vehicle;
    }
    if let Some(m) = srv.mobs.list.iter().find(|m| !m.removed && m.eid == eid) {
        return m.riding;
    }
    crate::ride::riding_of(srv, eid)
}

/// 탄 사람 eid (플레이어 먼저, 그다음 몹)
pub(super) fn rider_of(srv: &Server, vehicle: i32) -> Option<i32> {
    srv.players.iter().find(|p| p.joined && p.vehicle == Some(vehicle)).map(|p| p.eid).or_else(|| srv.mobs.list.iter().find(|m| !m.removed && m.riding == Some(vehicle)).map(|m| m.eid))
}

