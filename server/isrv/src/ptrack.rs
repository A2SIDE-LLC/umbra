//! ---- isrvscale ---- 플레이어 엔티티 추적 = 정품 `la` EntityTracker 의 `lf`(EntityPlayerMP) 몫 + `lh` EntityTrackerEntry.
//! (예전 `Server::track_players` 는 매 틱 모든 쌍에 S18+S19 를 보냈다 — 100명에서 틱의 58%. docs/lanes/rs-isrvscale.md)
//!
//! 정품 근거 (re/src 1.8.9):
//! - `la.a(pk)` : `lf` 면 `a(pk, 512, 2)` → 범위 512 를 `la.e` = `lx.d()` = `lc.b(view)` = view×16−16 로 자른다, 주기 c = 2,
//!   속도 보냄 u = false. 새 항목은 `lh.b(세계 플레이어 목록)`, 그리고 다른 모든 항목이 이 사람을 다시 본다 (`☃x.b(lf)`).
//! - `la.a()` updateTrackedEntities: 항목마다 `lh.a(List)` → 이번에 4칸 넘게 움직인(`n`) 플레이어마다 다른 모든 항목이 `b(lf)`.
//! - `la.a(lf, amy)` : 청크를 보낸 직후 그 청크에 있는 엔티티 항목이 `b(lf)` (lf.l() 청크 보내기 뒤).
//! - `la.b(pk)` : 빠지는 플레이어는 모든 항목의 보는 사람에서 빠지고(`lh.a(lf)`), 자기 항목은 보던 사람에게 S13 (`lh.a()`).
//! - `lh.b(lf)` : `c(lf)` (보낸 자리 d/32·f/32 기준 x·z 가 ±범위, `pk.a(lf)` 관전 규칙) 면 — 아직 안 보고 `e(lf)`(그 청크를 받았음)
//!   이면 붙이고 생성 패킷들; `c` 가 거짓인데 보고 있었으면 떼고 S13 (`lf.d(pk)` — 플레이어는 바로 hb).
//! - `lh.a(List)` : 첫 번째이거나 마지막 갱신 자리에서 거리² > 16 이면 보는 사람 다시 고르기(`n = true`) →
//!   탈것 S1B(바뀌었거나 타는 중 60틱마다) → `m % c == 0 || ai || 메타 바뀜` 이면 위치(S15/S16/S17, ±128 밖·v>400·탐·onGround 바뀜이면
//!   S18) → 머리 S19 (4 넘게 바뀔 때만) → `m++`.
//!
//! 같은 본문은 한 번만 만들어 `Arc` 로 보는 사람에게 나눠 준다 (`Conn::send_shared`).

use crate::fasthash::FxHashSet;
use crate::proto::Out;
use crate::server::Server;
use std::sync::Arc;

/// lh 의 필드 (플레이어 하나). d/e/f = 보낸 1/32 자리, g/h = yaw/pitch (1/256), i = 머리, m = updateCounter,
/// v = 마지막 S18 뒤 갱신 수, x = 지난번에 타고 있었음, y = 마지막 onGround, w = 지난 탈것, t/q/r/s = 보는 사람 고른 자리
#[derive(Default, Debug, Clone)]
pub struct PTrack {
    /// 항목이 있음 (la.a(pk) 로 넣음). false 면 아무에게도 안 보인다 (차원 이동 중·나감)
    pub on: bool,
    d: i32,
    e: i32,
    f: i32,
    g: i32,
    h: i32,
    i: i32,
    m: u32,
    v: i32,
    x: bool,
    y: bool,
    w: Option<i32>,
    t: bool,
    q: f64,
    r: f64,
    s: f64,
    /// lh.n — 이번 틱에 보는 사람을 다시 골랐다 (la.a() 가 이 사람 쪽에서도 다시 본다)
    n: bool,
    /// lh.o — 이 플레이어를 보고 있는 사람 (eid)
    pub watchers: FxHashSet<i32>,
    /// pk.ai isAirBorne (넉백이 세운다 — 다음 추적에서 주기와 상관없이 위치를 보낸다)
    pub airborne: bool,
    /// 이번 틱 DataWatcher 가 바뀜 (H().a() — player_env::sync_meta 가 세운다)
    pub meta: bool,
}

/// ns.c(double) floor
fn fl(v: f64) -> i32 {
    v.floor() as i32
}

/// ns.d(float) floor
fn flf(v: f32) -> i32 {
    v.floor() as i32
}

fn ang(deg: f32) -> i32 {
    flf(deg * 256.0 / 360.0)
}

/// la.e: lx.d() = lc.b(view distance) = view×16−16, 플레이어 512 를 이 값으로 자른다
pub fn range(srv: &Server) -> i32 {
    512.min(srv.view * 16 - 16)
}

/// 플레이어 항목 주기 c (la.a(pk, 512, 2))
const PERIOD: u32 = 2;

/// lh.c(lf) + pk.a(lf): 보낸 자리(d/32, f/32 — 정수 나눗셈) 기준 ±범위 안이고 관전 규칙을 통과
fn in_range(srv: &Server, t: usize, k: usize, b: i32) -> bool {
    let tr = &srv.players[t];
    let viewer = &srv.players[k];
    let dx = viewer.x - (tr.trk.d / 32) as f64;
    let dz = viewer.z - (tr.trk.f / 32) as f64;
    let b = b as f64;
    if !(dx >= -b && dx <= b && dz >= -b && dz <= b) {
        return false;
    }
    // lf.a(lf): 보는 사람이 관전이면 (관전 대상 없음 = 자기 자신을 보는 중) 보이고, 아니면 대상이 관전일 때 안 보인다
    if viewer.mode == 3 {
        true
    } else {
        tr.mode != 3
    }
}

/// lh.e(lf): 보는 사람이 대상이 있는 청크(ae/ag)를 받았다 (lc.a(lf,x,z))
fn watching_chunk(srv: &Server, t: usize, k: usize) -> bool {
    srv.players[k].sent.contains(&srv.players[t].chunk())
}

/// lh.b(lf) updatePlayerEntity: t 를 k 가 볼지 다시 정한다
pub fn update_viewer(srv: &mut Server, t: usize, k: usize) {
    if t == k || !srv.players[t].trk.on || !srv.players[k].joined {
        return;
    }
    let keid = srv.players[k].eid;
    if in_range(srv, t, k, range(srv)) {
        if !srv.players[t].trk.watchers.contains(&keid) && watching_chunk(srv, t, k) {
            srv.players[t].trk.watchers.insert(keid);
            crate::server::show_player(srv, k, t);
        }
    } else if srv.players[t].trk.watchers.remove(&keid) {
        destroy_for(srv, k, srv.players[t].eid);
    }
}

/// lf.d(pk): 플레이어(wn)는 모아 두지 않고 바로 hb(S13)
fn destroy_for(srv: &Server, k: usize, eid: i32) {
    let mut d = Out::id(0x13);
    d.varint(1).varint(eid);
    srv.players[k].conn.send(d);
}

/// la.a(pk) 의 lf 갈래: 항목을 새로 만들고(생성 때 자리로 d/e/f…) 모든 플레이어를 보는 사람 후보로,
/// 그리고 다른 모든 항목이 이 사람을 다시 본다. 접속·리스폰·차원 도착에서 부른다.
pub fn add(srv: &mut Server, i: usize) {
    let p = &srv.players[i];
    let trk = PTrack {
        on: true,
        d: fl(p.x * 32.0),
        e: fl(p.y * 32.0),
        f: fl(p.z * 32.0),
        g: ang(p.yaw),
        h: ang(p.pitch),
        // pr.aC() rotationYawHead — 플레이어는 wn.bK() 가 aK = y 로 둔다
        i: ang(p.yaw),
        y: p.on_ground,
        ..Default::default()
    };
    srv.players[i].trk = trk;
    // ☃.b(this.b.j): 세계의 모든 플레이어
    for k in 0..srv.players.len() {
        update_viewer(srv, i, k);
    }
    // for (lh ☃x : this.c) if (☃x.a != ☃) ☃x.b(☃)
    for j in 0..srv.players.len() {
        if j != i {
            update_viewer(srv, j, i);
        }
    }
}

/// la.b(pk) 의 lf 갈래: 다른 항목들의 보는 사람에서 빼고(lh.a(lf) — 나가는 사람에게 S13), 자기 항목은 보던 사람에게 S13 (lh.a()).
pub fn remove(srv: &mut Server, i: usize) {
    let eid = srv.players[i].eid;
    for j in 0..srv.players.len() {
        if j != i && srv.players[j].trk.watchers.remove(&eid) {
            destroy_for(srv, i, srv.players[j].eid);
        }
    }
    let watchers = std::mem::take(&mut srv.players[i].trk.watchers);
    srv.players[i].trk.on = false;
    for k in 0..srv.players.len() {
        if k != i && watchers.contains(&srv.players[k].eid) {
            destroy_for(srv, k, eid);
        }
    }
}

/// la.a(lf, amy): k 에게 청크 (cx,cz) 를 보낸 직후 — 그 청크에 있는 다른 플레이어 항목이 k 를 다시 본다
pub fn chunk_sent(srv: &mut Server, k: usize, chunks: &[(i32, i32)]) {
    if srv.players.len() < 2 {
        return;
    }
    for j in 0..srv.players.len() {
        if j != k && srv.players[j].trk.on && chunks.contains(&srv.players[j].chunk()) {
            update_viewer(srv, j, k);
        }
    }
}

/// lh.a(ff): 보는 사람에게만 (자기 자신 빼고)
pub fn send_watchers(srv: &Server, i: usize, o: Out) {
    let w = &srv.players[i].trk.watchers;
    if w.is_empty() {
        return;
    }
    let body = Arc::new(o.0);
    for p in &srv.players {
        if w.contains(&p.eid) {
            p.conn.send_shared(&body);
        }
    }
}

/// lh.b(ff): 보는 사람 + 자기 자신 (lf 면)
pub fn send_watchers_and_self(srv: &Server, i: usize, o: Out) {
    let w = &srv.players[i].trk.watchers;
    let body = Arc::new(o.0);
    for (k, p) in srv.players.iter().enumerate() {
        if k == i || w.contains(&p.eid) {
            p.conn.send_shared(&body);
        }
    }
}

/// 보는 사람 수 (시험·진단용)
pub fn watcher_count(srv: &Server, i: usize) -> usize {
    srv.players[i].trk.watchers.len()
}

/// la.a(): 플레이어 항목마다 lh.a(List), 그다음 이번에 보는 사람을 다시 고른 플레이어 쪽에서 모든 항목 b(lf)
pub fn tick(srv: &mut Server) {
    let n = srv.players.len();
    for i in 0..n {
        entry_tick(srv, i);
    }
    let moved: Vec<usize> = (0..n).filter(|&i| srv.players[i].trk.on && srv.players[i].trk.n).collect();
    for &k in &moved {
        for j in 0..n {
            if j != k {
                update_viewer(srv, j, k);
            }
        }
    }
}

/// lh.a(List) 한 번 (대상 = 플레이어 i)
fn entry_tick(srv: &mut Server, i: usize) {
    if !srv.players[i].trk.on {
        return;
    }
    srv.players[i].trk.n = false;
    let (px, py, pz) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
    {
        let t = &srv.players[i].trk;
        let (ex, ey, ez) = (px - t.q, py - t.r, pz - t.s);
        if !t.t || ex * ex + ey * ey + ez * ez > 16.0 {
            let t = &mut srv.players[i].trk;
            t.q = px;
            t.r = py;
            t.s = pz;
            t.t = true;
            t.n = true;
            for k in 0..srv.players.len() {
                update_viewer(srv, i, k);
            }
        }
    }
    let eid = srv.players[i].eid;
    let vehicle = srv.players[i].vehicle;
    // if (this.w != this.a.m || this.a.m != null && this.m % 60 == 0) → hl(0, a, a.m) S1B
    let (w, m) = (srv.players[i].trk.w, srv.players[i].trk.m);
    if w != vehicle || vehicle.is_some() && m % 60 == 0 {
        srv.players[i].trk.w = vehicle;
        let mut o = Out::id(0x1B);
        o.i32(eid).i32(vehicle.unwrap_or(-1)).u8(0);
        send_watchers(srv, i, o);
    }
    let airborne = srv.players[i].trk.airborne;
    // 메타(S1C) 자체는 player_env::sync_meta 가 보낸다 — 여기서는 「바뀐 틱이면 위치도 돈다」만
    let meta = std::mem::take(&mut srv.players[i].trk.meta);
    if m % PERIOD == 0 || airborne || meta {
        let p = &srv.players[i];
        let og = p.on_ground;
        let yaw = ang(p.yaw);
        let pitch = ang(p.pitch);
        if vehicle.is_none() {
            let (x, y, z) = (fl(px * 32.0), fl(py * 32.0), fl(pz * 32.0));
            let t = &mut srv.players[i].trk;
            t.v += 1;
            let (dx, dy, dz) = (x - t.d, y - t.e, z - t.f);
            let moved = dx.abs() >= 4 || dy.abs() >= 4 || dz.abs() >= 4 || t.m % 60 == 0;
            let rot = (yaw - t.g).abs() >= 4 || (pitch - t.h).abs() >= 4;
            let mut pkt: Option<Out> = None;
            if t.m > 0 {
                if (-128..128).contains(&dx) && (-128..128).contains(&dy) && (-128..128).contains(&dz) && t.v <= 400 && !t.x && t.y == og {
                    if !moved || !rot {
                        if moved {
                            let mut o = Out::id(0x15);
                            o.varint(eid).i8(dx as i8).i8(dy as i8).i8(dz as i8).bool(og);
                            pkt = Some(o);
                        } else if rot {
                            let mut o = Out::id(0x16);
                            o.varint(eid).i8(yaw as i8).i8(pitch as i8).bool(og);
                            pkt = Some(o);
                        }
                    } else {
                        let mut o = Out::id(0x17);
                        o.varint(eid).i8(dx as i8).i8(dy as i8).i8(dz as i8).i8(yaw as i8).i8(pitch as i8).bool(og);
                        pkt = Some(o);
                    }
                } else {
                    t.y = og;
                    t.v = 0;
                    let mut o = Out::id(0x18);
                    o.varint(eid).i32(x).i32(y).i32(z).i8(yaw as i8).i8(pitch as i8).bool(og);
                    pkt = Some(o);
                }
            }
            // u = false (플레이어는 속도를 주기로 보내지 않는다)
            if moved {
                t.d = x;
                t.e = y;
                t.f = z;
            }
            if rot {
                t.g = yaw;
                t.h = pitch;
            }
            t.x = false;
            if let Some(o) = pkt {
                send_watchers(srv, i, o);
            }
        } else {
            // 타는 중: 회전만 S16, 자리는 그대로 따라감
            let t = &mut srv.players[i].trk;
            let rot = (yaw - t.g).abs() >= 4 || (pitch - t.h).abs() >= 4;
            if rot {
                t.g = yaw;
                t.h = pitch;
            }
            t.d = fl(px * 32.0);
            t.e = fl(py * 32.0);
            t.f = fl(pz * 32.0);
            t.x = true;
            if rot {
                let mut o = Out::id(0x16);
                o.varint(eid).i8(yaw as i8).i8(pitch as i8).bool(og);
                send_watchers(srv, i, o);
            }
        }
        // 머리 hf(S19): 4 넘게 바뀔 때만
        let head = ang(srv.players[i].yaw);
        if (head - srv.players[i].trk.i).abs() >= 4 {
            srv.players[i].trk.i = head;
            let mut o = Out::id(0x19);
            o.varint(eid).i8(head as i8);
            send_watchers(srv, i, o);
        }
        srv.players[i].trk.airborne = false;
    }
    srv.players[i].trk.m += 1;
}

#[cfg(test)]
mod tests {
    use crate::conn::Msg;
    use std::sync::mpsc::Receiver;

    fn ids(rx: &Receiver<Msg>) -> Vec<Vec<u8>> {
        rx.try_iter().filter_map(|m| if let Msg::Packet(b) = m { Some(b) } else { None }).collect()
    }

    fn two() -> (crate::server::Server, Receiver<Msg>, Receiver<Msg>) {
        let mut srv = crate::server::test_server("ptrack", 1);
        let mut rxs = Vec::new();
        for k in 0..2 {
            let (conn, rx) = crate::conn::Conn::test();
            let mut p = crate::player::Player::new(10 + k, format!("p{k}"), 100 + k as u128, conn);
            p.joined = true;
            p.x = 0.5;
            p.y = 4.0;
            p.z = 0.5 + k as f64 * 3.0;
            for cx in -3..=3 {
                for cz in -3..=3 {
                    p.sent.insert((cx, cz));
                }
            }
            srv.players.push(p);
            rxs.push(rx);
        }
        let b = rxs.pop().unwrap();
        let a = rxs.pop().unwrap();
        (srv, a, b)
    }

    /// la.a(pk): 범위 안·청크 받음이면 서로 S0C. 이후 lh.a: 2틱마다 상대 이동 S15, 머리는 바뀔 때만 S19, 멀어지면 S13
    #[test]
    fn player_tracker_vanilla_rules() {
        let (mut srv, a, b) = two();
        assert_eq!(super::range(&srv), 48); // view 4 → 4×16−16
        super::add(&mut srv, 0);
        super::add(&mut srv, 1);
        let pa = ids(&a);
        let pb = ids(&b);
        assert!(pa.iter().any(|p| p[0] == 0x0C && p[1] == 11), "a 가 b 를 봄");
        assert!(pb.iter().any(|p| p[0] == 0x0C && p[1] == 10), "b 가 a 를 봄");
        // 가만히: 첫 틱(m=0)은 위치 패킷 없음, 그 뒤 59틱 동안도 없음 (m%60 강제 갱신 전)
        for _ in 0..59 {
            super::tick(&mut srv);
        }
        assert!(ids(&a).iter().all(|p| !matches!(p[0], 0x15..=0x19)), "가만히 있으면 위치·머리 패킷 없음");
        // b 가 0.5칸 움직임 → 다음 주기 틱에 S15 (dz = 16 = 0.5×32)
        srv.players[1].z += 0.5;
        super::tick(&mut srv); // m=59 (주기 아님)
        super::tick(&mut srv); // m=60 (주기·강제 갱신)
        let pa = ids(&a);
        let rel: Vec<_> = pa.iter().filter(|p| p[0] == 0x15).collect();
        assert_eq!(rel.len(), 1, "S15 한 번: {pa:?}");
        assert_eq!(rel[0][4] as i8, 16);
        assert!(pa.iter().all(|p| p[0] != 0x18 && p[0] != 0x19));
        // 머리를 돌리면 S16 + S19 (같은 주기 틱)
        srv.players[1].yaw = 90.0;
        super::tick(&mut srv);
        super::tick(&mut srv);
        let pa = ids(&a);
        assert!(pa.iter().any(|p| p[0] == 0x16), "{pa:?}");
        assert!(pa.iter().any(|p| p[0] == 0x19), "{pa:?}");
        // 범위(48) 밖으로: 정품 lh.c 는 「보낸 자리」(d/32·f/32) 로 재므로 같은 틱의 다시 고르기는 아직 안쪽으로 본다.
        // 위치가 보내진 뒤 다음 4칸 넘는 움직임에서 S13
        srv.players[1].z += 100.0;
        super::tick(&mut srv);
        super::tick(&mut srv);
        assert_eq!(super::watcher_count(&srv, 1), 1, "정품처럼 아직 붙어 있음");
        srv.players[1].z += 5.0;
        super::tick(&mut srv);
        let pa = ids(&a);
        assert!(pa.iter().any(|p| p[0] == 0x13 && p[2] == 11), "{pa:?}");
        assert_eq!(super::watcher_count(&srv, 1), 0);
        // 다시 들어오면: 청크(6)를 a 가 안 받았으니 아직 안 보임 → 청크를 보낸 뒤(la.a(lf, amy)) 보임
        srv.players[0].sent.clear();
        srv.players[1].z = 30.5;
        super::tick(&mut srv);
        assert_eq!(super::watcher_count(&srv, 1), 0, "청크를 안 받았으면 안 붙는다 (lh.e)");
        let c = srv.players[1].chunk();
        srv.players[0].sent.insert(c);
        super::chunk_sent(&mut srv, 0, &[c]);
        assert_eq!(super::watcher_count(&srv, 1), 1);
        assert!(ids(&a).iter().any(|p| p[0] == 0x0C && p[1] == 11));
        drop(b);
    }

    /// lh.a(List): 400번 갱신마다 S18, 한 번에 4칸(128/32) 넘게면 S18
    #[test]
    fn teleport_and_forced_resync() {
        let (mut srv, a, _b) = two();
        super::add(&mut srv, 0);
        super::add(&mut srv, 1);
        ids(&a);
        super::tick(&mut srv);
        srv.players[1].z += 3.0; // 96/32 — 안쪽
        super::tick(&mut srv);
        super::tick(&mut srv);
        assert!(ids(&a).iter().any(|p| p[0] == 0x15));
        srv.players[1].z -= 4.5; // −144 → ±128 밖 → S18
        super::tick(&mut srv);
        super::tick(&mut srv);
        assert!(ids(&a).iter().any(|p| p[0] == 0x18));
    }
}
