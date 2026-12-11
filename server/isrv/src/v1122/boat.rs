//! ---- s1122 ---- 1.12.2 보트: 탄 사람 클라가 보트를 몰고 서버는 받은 자리를 검사만 한다. 1.8.9 서버는 이 길로 오지 않는다.
//!
//! - afd.bI() canPassengerSteer: 서버에서는 탄 사람이 플레이어면 거짓 → afd.B_ 가 motion 을 0 으로 두고 움직이지 않는다
//!   (boat.rs tick_one 의 1.12 갈래가 `client_driven` 으로 물리를 건너뜀)
//! - 자리: pa.a(ll) VehicleMove (wire ext::VEHICLE_MOVE) — 너무 빠름(> 100) · 잘못 움직임(> 0.0625) 이면 jk(S29) 로 되돌림
//! - 노: pa.a(lm) SteerBoat → afd.a(boolean, boolean) 데이터 감시 10·11 (다른 사람에게 노 젓는 모습)
//! - 앉는 자리: afd.k(vg) — 혼자면 옆으로 0, 높이 aG() −0.1 + aed.aF() −0.35
//!
//! 1.8.9 쪽 보트 메타에는 노가 없어 isrv 안에서만 쓰는 번호 20·21 (byte) 로 실어 보내고 v1122::meta 가 10·11 (bool) 로 바꾼다.

use crate::mob::phys::Aabb;
use crate::proto::Out;
use crate::server::Server;

/// afd setSize(1.375F, 0.5625F)
pub const HALF_W: f64 = 1.375 / 2.0;
pub const HEIGHT: f64 = 0.5625;
/// isrv 안에서만 쓰는 1.8.9 메타 번호 (v1122::meta 가 afd e[0]·e[1] = 10·11 로 바꿈)
pub const META_PADDLE_L: u8 = 20;
pub const META_PADDLE_R: u8 = 21;

fn bb(x: f64, y: f64, z: f64) -> Aabb {
    Aabb::new(x - HALF_W, y, z - HALF_W, x + HALF_W, y + HEIGHT, z + HALF_W)
}

/// 1.12 서버이고 탄 사람(플레이어)이 있으면 서버 보트 물리는 돌지 않는다 (afd.bI() 거짓 갈래)
pub fn client_driven(srv: &Server, rider: Option<i32>) -> bool {
    crate::v1122::combat::on(srv) && rider.is_some_and(|r| srv.players.iter().any(|p| p.eid == r))
}

/// 탄 사람 자리 (afd.k): 혼자 탔을 때
pub fn seat(x: f64, y: f64, z: f64) -> (f64, f64, f64) {
    (x, y + (-0.1) + (-0.35), z)
}

/// 이 보트 말고 다른 보트 상자 (vg.aY() — afd 는 자기 상자, ays.a(vg, bhb) getCollisionBoxes 가 모음)
fn other_boats(eid: i32) -> Vec<Aabb> {
    crate::vehicle::with(|s| s.boats.iter().filter(|b| b.eid != eid && !b.removed).map(|b| bb(b.x, b.y, b.z)).collect())
}

/// ays.a(vg, bhb).isEmpty(): 이 상자에 블록·다른 보트 충돌이 없나
fn free(srv: &Server, bx: &Aabb, others: &[Aabb]) -> bool {
    let mut v = Vec::new();
    crate::mob::blocks::colliding_boxes(&srv.world, bx, &mut v);
    v.is_empty() && !others.iter().any(|o| o.intersects(bx))
}

/// jk SPacketMoveVehicle (1.12 0x29): 서버 자리로 되돌림
fn send_back(srv: &Server, i: usize, x: f64, y: f64, z: f64, yaw: f32) {
    let mut o = Out::id(0x29);
    o.f64(x).f64(y).f64(z).f32(yaw).f32(0.0);
    srv.players[i].conn.send(super::wire::raw12(o));
}

/// pa.e() 의 s·t·u (이번 틱 시작 때 탈것 자리) — combat::player_tick 이 틱마다 적는다
pub fn tick_start(srv: &mut Server, i: usize) {
    let v = srv.players[i].vehicle;
    let pos = v.and_then(|v| crate::vehicle::with(|s| s.boats.iter().find(|b| b.eid == v && !b.removed).map(|b| (b.x, b.y, b.z))));
    let p = &mut srv.players[i];
    p.v12.veh_start = pos;
    // afd.B_ (서버, 아무도 안 탐 → bI() 참): 탄 사람이 없으면 a(false, false)
    if let Some((eid, l, r)) = p.v12.paddles {
        if v != Some(eid) {
            p.v12.paddles = None;
            if l || r {
                broadcast_paddles(srv, eid, false, false);
            }
        }
    }
}

/// pa.a(ll) processVehicleMove
pub fn vehicle_move(srv: &mut Server, i: usize, x: f64, y: f64, z: f64, yaw: f32, pitch: f32) {
    // b(ll): 수가 아니면 끊는다
    if !(x.is_finite() && y.is_finite() && z.is_finite() && yaw.is_finite() && pitch.is_finite()) {
        srv.players[i].conn.kick("Invalid move vehicle packet received");
        return;
    }
    let peid = srv.players[i].eid;
    let Some(v) = srv.players[i].vehicle else { return };
    // ☃.bE() == this.b: 이 보트를 모는 사람이 나여야 (수레 등 다른 탈것은 미구현)
    let Some((ox, oy, oz, oyaw)) = crate::vehicle::with(|s| s.boats.iter().find(|b| b.eid == v && !b.removed && b.rider == Some(peid)).map(|b| (b.x, b.y, b.z, b.yaw))) else { return };
    let (sx, sy, sz) = srv.players[i].v12.veh_start.unwrap_or((ox, oy, oz));
    // 너무 빠름: 틱 시작 자리에서 거리² − motion² > 100 (서버 보트 motion 은 0 — afd.B_ !bI())
    let (dx, dy, dz) = (x - sx, y - sy, z - sz);
    if dx * dx + dy * dy + dz * dz > 100.0 {
        eprintln!("[isrv/1.12.2] {} 의 보트가 너무 빨리 움직임 {dx},{dy},{dz}", srv.players[i].name);
        send_back(srv, i, ox, oy, oz, oyaw);
        return;
    }
    let others = other_boats(v);
    let was_free = free(srv, &bb(ox, oy, oz).shrink(0.0625, 0.0625, 0.0625), &others);
    // ☃.a(vv.b, …): 지난번 받은 자리(v·w·x = 지금 보트 자리)에서 받은 자리까지 부딪히며 옮김 (y 는 −1.0E-6)
    let (nx, _ny, nz, _, _, _) = crate::minecart::move_clip(srv, ox, oy, oz, HALF_W, HEIGHT, x - ox, y - oy - 1.0e-6, z - oz, &others);
    // y 차이는 정품 `> -0.5 || < 0.5` (늘 참) 로 0
    let (ex, ez) = (x - nx, z - nz);
    let wrongly = ex * ex + ez * ez > 0.0625;
    if wrongly {
        eprintln!("[isrv/1.12.2] {} 의 보트가 잘못 움직임", srv.players[i].name);
    }
    let now_free = free(srv, &bb(x, y, z).shrink(0.0625, 0.0625, 0.0625), &others);
    if was_free && (wrongly || !now_free) {
        send_back(srv, i, ox, oy, oz, oyaw);
        return;
    }
    // ☃.a(x, y, z, yaw, pitch) — 보트 pitch 는 쓰지 않는다
    crate::vehicle::with(|s| {
        if let Some(b) = s.boats.iter_mut().find(|b| b.eid == v) {
            b.x = x;
            b.y = y;
            b.z = z;
            b.yaw = yaw;
        }
    });
    // ☃.d.am().d(this.b) playerChunkMap 갱신 · this.b.k(…) 통계 · D(떠 있음) 는 미구현
    let (px, py, pz) = seat(x, y, z);
    let p = &mut srv.players[i];
    p.x = px;
    p.y = py;
    p.z = pz;
}

/// pa.a(lm) processSteerBoat: 타고 있는 것이 보트면 afd.a(왼쪽, 오른쪽)
pub fn paddle(srv: &mut Server, i: usize, l: bool, r: bool) {
    let peid = srv.players[i].eid;
    let Some(v) = srv.players[i].vehicle else { return };
    if !crate::vehicle::with(|s| s.boats.iter().any(|b| b.eid == v && !b.removed)) {
        return;
    }
    let old = srv.players[i].v12.paddles.filter(|p| p.0 == v).map(|p| (p.1, p.2)).unwrap_or((false, false));
    srv.players[i].v12.paddles = Some((v, l, r));
    // nb.b: 값이 바뀐 것만 더럽혀 보낸다 — 모는 사람 클라는 자기 노를 스스로 돌리지만 정품 추적기는 탄 사람에게도 보낸다
    if old != (l, r) {
        let _ = peid;
        broadcast_paddles(srv, v, l, r);
    }
}

fn broadcast_paddles(srv: &Server, eid: i32, l: bool, r: bool) {
    let mut m = Out::id(0x1C);
    m.varint(eid);
    m.u8(META_PADDLE_L).u8(l as u8);
    m.u8(META_PADDLE_R).u8(r as u8);
    m.u8(0x7F);
    srv.broadcast(m);
}

/// ---- fix12s-content ---- ahd ItemBoat.a(amu, aed, ub) onItemRightClick: 눈에서 5칸 (액체 원천도 맞힘),
/// 맞은 점에 보트 (물·얼음 물이면 y −0.12), 방향 = 플레이어 yaw, 상자(−0.1)가 막히면 안 놓음. 6종 모두
pub fn use_item(srv: &mut Server, i: usize, item_id: i16) -> bool {
    let Some(kind) = crate::boat::item_kind(item_id) else { return false };
    let p = &srv.players[i];
    let (ex, ey, ez) = p.eye();
    let (yaw, pitch) = (p.yaw, p.pitch);
    // ahd: f3 = cos(-yaw·π/180 − π) …  (rk.b = cos, rk.a = sin)
    let r = std::f32::consts::PI / 180.0;
    let f5 = (-yaw * r - std::f32::consts::PI).cos();
    let f6 = (-yaw * r - std::f32::consts::PI).sin();
    let f7 = -(-pitch * r).cos();
    let f8 = (-pitch * r).sin();
    let (dx, dy, dz) = ((f6 * f7) as f64, f8 as f64, (f5 * f7) as f64);
    let to = (ex + dx * 5.0, ey + dy * 5.0, ez + dz * 5.0);
    let solid = crate::bow::ray_blocks_face(srv, (ex, ey, ez), to, false).map(|(b, q, _)| (b, q));
    // amu.a(vec, vec, true) stopOnLiquid: 액체 원천(메타 0)은 온 칸 상자로 맞는다
    let liquid = liquid_hit(srv, (ex, ey, ez), (dx, dy, dz));
    let hit = match (solid, liquid) {
        (Some(s), Some(l)) => {
            let ds = (s.1 .0 - ex).powi(2) + (s.1 .1 - ey).powi(2) + (s.1 .2 - ez).powi(2);
            let dl = (l.1 .0 - ex).powi(2) + (l.1 .1 - ey).powi(2) + (l.1 .2 - ez).powi(2);
            if dl <= ds { l } else { s }
        }
        (s, l) => match s.or(l) {
            Some(h) => h,
            None => return false,
        },
    };
    let (b, q) = hit;
    let id = srv.world.get(b.0, b.1, b.2) >> 4;
    let y = if matches!(id, 8 | 9) { q.1 - 0.12 } else { q.1 };
    let shrunk = Aabb::new(q.0 - HALF_W + 0.1, y + 0.1, q.2 - HALF_W + 0.1, q.0 + HALF_W - 0.1, y + HEIGHT - 0.1, q.2 + HALF_W - 0.1);
    let mut v = Vec::new();
    crate::mob::blocks::colliding_boxes(&srv.world, &shrunk, &mut v);
    if !v.is_empty() {
        return false;
    }
    crate::boat::spawn_kind_yaw(srv, q.0, y, q.2, kind, yaw);
    if !srv.players[i].creative() {
        let slot = srv.players[i].inv.held;
        if let Some(h) = &mut srv.players[i].inv.main[slot] {
            h.count -= 1;
            if h.count <= 0 {
                srv.players[i].inv.main[slot] = None;
            }
        }
        srv.send_slot(i, 36 + slot as i16);
    }
    true
}

/// 반직선이 처음 드는 액체 원천 칸과 들어간 점 (5칸 안)
fn liquid_hit(srv: &Server, e: (f64, f64, f64), d: (f64, f64, f64)) -> Option<((i32, i32, i32), (f64, f64, f64))> {
    let mut t = 0.0;
    let mut last = (i32::MIN, 0, 0);
    while t <= 5.0 {
        let p = (e.0 + d.0 * t, e.1 + d.1 * t, e.2 + d.2 * t);
        let c = (p.0.floor() as i32, p.1.floor() as i32, p.2.floor() as i32);
        if c != last {
            last = c;
            let s = srv.world.get(c.0, c.1, c.2);
            if matches!(s >> 4, 8 | 9 | 10 | 11) && s & 15 == 0 {
                // 칸 상자에 들어간 점 (판 방법)
                let mut tin = 0.0f64;
                for k in 0..3 {
                    let (o, dd, lo) = match k {
                        0 => (e.0, d.0, c.0 as f64),
                        1 => (e.1, d.1, c.1 as f64),
                        _ => (e.2, d.2, c.2 as f64),
                    };
                    if dd.abs() > 1e-9 {
                        let (a, b) = ((lo - o) / dd, (lo + 1.0 - o) / dd);
                        tin = tin.max(a.min(b));
                    }
                }
                return Some((c, (e.0 + d.0 * tin, e.1 + d.1 * tin, e.2 + d.2 * tin)));
            }
        }
        t += 0.01;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(tag: &str) -> (Server, i32) {
        let mut srv = crate::server::test_server(tag, 1);
        let (conn, _rx) = crate::conn::Conn::test();
        let mut p = crate::player::Player::new(100, "b".into(), 100, conn);
        p.joined = true;
        srv.players.push(p);
        let eid = crate::boat::spawn_at(&mut srv, 0.5, 100.0, 0.5);
        crate::vehicle::with(|s| s.boats.iter_mut().find(|b| b.eid == eid).unwrap().rider = Some(100));
        srv.players[0].vehicle = Some(eid);
        (srv, eid)
    }

    fn boat_pos(eid: i32) -> (f64, f64, f64) {
        crate::vehicle::with(|s| s.boats.iter().find(|b| b.eid == eid).map(|b| (b.x, b.y, b.z)).unwrap())
    }

    fn cleanup(tag: &str) {
        crate::vehicle::with(|s| s.boats.clear());
        let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-{tag}-{}", std::process::id())));
    }

    #[test]
    fn vehicle_move_accepts_and_rejects() {
        let (mut srv, eid) = setup("boat-mv");
        tick_start(&mut srv, 0);
        // 빈 하늘: 0.3 칸 옮김 → 받아들임, 탄 사람도 따라감
        vehicle_move(&mut srv, 0, 0.8, 100.0, 0.5, 45.0, 0.0);
        assert_eq!(boat_pos(eid), (0.8, 100.0, 0.5));
        assert_eq!(srv.players[0].x, 0.8);
        assert!((srv.players[0].y - (100.0 - 0.45)).abs() < 1e-9);
        // 틱 시작에서 11 칸 (121 > 100) → 너무 빠름, 그대로
        vehicle_move(&mut srv, 0, 11.5, 100.0, 0.5, 45.0, 0.0);
        assert_eq!(boat_pos(eid), (0.8, 100.0, 0.5));
        // 블록 안으로 → 지금은 막힘 없음 → 막힘: 되돌림
        srv.world.set(3, 100, 0, 1 << 4);
        tick_start(&mut srv, 0);
        vehicle_move(&mut srv, 0, 3.5, 100.0, 0.5, 45.0, 0.0);
        assert_eq!(boat_pos(eid), (0.8, 100.0, 0.5));
        // 수가 아님 → 끊김
        vehicle_move(&mut srv, 0, f64::NAN, 100.0, 0.5, 0.0, 0.0);
        assert!(srv.players[0].conn.is_closed());
        cleanup("boat-mv");
    }

    #[test]
    fn client_driven_only_on_1122_with_rider() {
        let (srv, _eid) = setup("boat-cd");
        assert_eq!(client_driven(&srv, Some(100)), crate::v1122::combat::on(&srv));
        assert!(!client_driven(&srv, None));
        cleanup("boat-cd");
    }

    /// ---- fix12s-content ---- ahd 보트 6종: 물 위에 놓기·종류 메타·NBT Type·부수면 그 보트
    #[test]
    fn boat_kinds_place_and_save() {
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut srv = crate::server::test_server("boat-kind", 1);
        let (conn, _rx) = crate::conn::Conn::test();
        let mut p = crate::player::Player::new(100, "b".into(), 100, conn);
        p.joined = true;
        p.mode = 0;
        srv.players.push(p);
        for x in -3..=3 {
            for z in -3..=3 {
                srv.world.set(x, 99, z, 9 << 4);
            }
        }
        srv.players[0].x = 0.5;
        srv.players[0].y = 100.0;
        srv.players[0].z = 0.5;
        srv.players[0].pitch = 90.0;
        srv.players[0].yaw = 30.0;
        srv.players[0].inv.main[0] = Some(crate::proto::Item::new(445, 1, 0));
        srv.players[0].inv.held = 0;
        assert!(use_item(&mut srv, 0, 445));
        let (eid, kind, y, yaw) = crate::vehicle::with(|s| s.boats.last().map(|b| (b.eid, b.kind, b.y, b.yaw)).unwrap());
        assert_eq!(kind, 2, "자작나무");
        assert!((y - (100.0 - 0.12)).abs() < 1e-9, "물이면 −0.12: {y}");
        assert_eq!(yaw, 30.0);
        assert!(srv.players[0].inv.main[0].is_none());
        let t = crate::vehicle::with(|s| crate::boat::write_tag(s.boats.iter().find(|b| b.eid == eid).unwrap()));
        assert_eq!(t.str("Type"), "birch");
        assert_eq!(crate::boat::kind_item(2), 445);
        assert_eq!(crate::boat::item_kind(448), Some(5));
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        assert_eq!(crate::boat::item_kind(448), None, "1.8.9 엔 없음");
        cleanup("boat-kind");
    }
}
