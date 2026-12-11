//! 서버 쪽 플레이어 속도 (정품 lm.a(ip) processPlayer → lf.l() → wn.t_ → pr.m() → wn.g(0,0)).
//!
//! 정품 서버는 이동 패킷(C03~C06)을 받을 때마다, 옛 위치에서 플레이어 한 틱 물리를 돌린다. 서버 쪽
//! 플레이어는 앞·옆 입력이 0 이라 움직임 자체는 위치를 정하지 않지만 (곧바로 옛 위치로 되돌리고
//! 클라가 보낸 차이만큼 moveEntity), 속도(v·w·x)는 중력·마찰·충돌로 계속 바뀐다. 넉백
//! pr.a(pk, float, double, double) 은 이 속도의 절반에 더하므로, 1.8 넉백 수치(땅에서 세로 0.3608 등)가
//! 이것으로 정해진다.
//!
//! 정품과 다른 점: 없음 — 웅크림 가장자리 멈춤(pk.d 의 웅크림 분기)도 mob/phys.rs 의 move_entity 가 그대로 탄다.

use crate::mob::phys::{Body, DVec3};
use crate::server::Server;

/// lm.a(ip) 의 `this.b.l(); this.b.a(o, p, q, …); … this.b.d(dx, dy, dz)` 중 속도에 닿는 부분.
/// `delta` = 클라가 보낸 위치 - 옛 위치 (위치 없는 패킷이면 0).
pub fn on_move_packet(srv: &mut Server, i: usize, delta: (f64, f64, f64)) {
    let _ = on_move_checked(srv, i, delta, None);
}

/// **isrvsec** `on_move_checked` 결과
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moved {
    /// 물리를 돌리지 않음 (관전·죽음)
    Skipped,
    /// lm.a(ip) 215: (받은 자리 − 옛 자리)² − 속도² > 한계 — moveEntity 전에 되돌린다
    TooQuick(f64, f64, f64),
    /// moveEntity 뒤 몸통 자리 (「moved wrongly」 비교용)
    To(DVec3),
}

/// lm.a(ip) 순서 그대로: l() 한 틱 물리 → **「moved too quickly」 검사(한계 Some 일 때)** → 옛 자리에서 차이만큼 moveEntity.
/// 예전엔 검사보다 moveEntity 가 먼저라, 아주 먼 자리(3E7 안)를 보내면 충돌 상자를 수천만 칸 돌며 서버 틱이 멈췄다
pub fn on_move_checked(srv: &mut Server, i: usize, delta: (f64, f64, f64), limit: Option<f64>) -> Moved {
    // ---- s1122 ---- 1.12 (pa.a(lk)) 는 패킷마다 l() 을 돌리지 않는다 — 한 틱 물리는 oq.k_ 가 틱마다 (v1122_tick)
    if crate::v1122::combat::on(srv) {
        return v1122_packet(srv, i, delta, limit);
    }
    let Some((mut b, (x, y, z), on_ground0)) = server_tick(srv, i) else { return Moved::Skipped };
    if let Some(lim) = limit {
        let d2 = delta.0 * delta.0 + delta.1 * delta.1 + delta.2 * delta.2;
        let v2 = b.vel.x * b.vel.x + b.vel.y * b.vel.y + b.vel.z * b.vel.z;
        if d2 - v2 > lim {
            srv.players[i].vel = b.vel;
            return Moved::TooQuick(delta.0, delta.1, delta.2);
        }
    }
    // this.b.a(o, p, q, …): 옛 위치로 되돌린 뒤 클라 차이만큼 moveEntity (충돌한 축은 속도 0)
    b.set_position(x, y, z);
    b.move_entity(&srv.world, delta.0, delta.1, delta.2);
    srv.players[i].vel = b.vel;
    let to = b.pos;
    // pk.d 끝: doBlockCollisions(선인장·가마솥) 와 불·용암 닿음
    crate::player_env::after_move(srv, i, &b, on_ground0);
    Moved::To(to)
}

/// ---- s1122 ---- 1.12.2 pa.a(lk) 178-187: 지금 서버 자리에서 (받은 자리 − 지난 패킷 자리) 만큼 `this.b.a(vv.b, …)` moveEntity
/// (충돌한 축 속도 0 · 블록 닿음) 뒤 `this.b.z = lk.a()` — 한 틱 물리(l())는 돌리지 않는다.
/// isrv 는 서버 자리를 틱 물리로 옮기지 않으므로(v1122_tick) 지금 자리 = 지난 패킷 자리
fn v1122_packet(srv: &mut Server, i: usize, delta: (f64, f64, f64), limit: Option<f64>) -> Moved {
    let p = &srv.players[i];
    if p.spectator() || p.dead {
        srv.players[i].vel = DVec3::ZERO;
        return Moved::Skipped;
    }
    // pa.a(lk) 323-333: d11 − d10 > 한계 (moveEntity 전)
    if let Some(lim) = limit {
        let d2 = delta.0 * delta.0 + delta.1 * delta.1 + delta.2 * delta.2;
        let v2 = p.vel.x * p.vel.x + p.vel.y * p.vel.y + p.vel.z * p.vel.z;
        if d2 - v2 > lim {
            return Moved::TooQuick(delta.0, delta.1, delta.2);
        }
    }
    let mut b = Body::new(p.x, p.y, p.z, 0.6, 1.8);
    b.step_height = 0.6;
    b.on_ground = p.on_ground;
    b.vel = p.vel;
    b.is_player = true;
    b.sneaking = p.sneaking;
    let on_ground0 = p.on_ground;
    b.move_entity(&srv.world, delta.0, delta.1, delta.2);
    srv.players[i].vel = b.vel;
    let to = b.pos;
    crate::player_env::after_move(srv, i, &b, on_ground0);
    Moved::To(to)
}

/// ---- s1122 ---- 1.12.2 pa.e() → oq.k_() → super.B_() (aed.B_ → vp.B_ → vp.n() → vp.a(0,0,0) travel → vg.a(vv, …) move):
/// 서버가 틱마다 플레이어 한 틱 물리를 돌린다. 속도(중력·마찰·충돌)와 **onGround(충돌로 정해짐)** 가 여기서 바뀐다 —
/// 그래서 클라가 텔레포트 뒤 onGround 거짓을 보내도 다음 틱엔 땅 위로 되고, 넉백 세로(vp.a(vg,float,double,double) 의
/// `if (this.z)`)·휩쓸기(aed.f 의 `this.z`) 가 그것을 본다.
/// 정품과 다른 점: 정품은 이 이동으로 서버 자리도 옮기지만(다음 패킷이 클라 자리로 덮음 — 「moved wrongly」), isrv 는 자리는
/// 패킷 것만 쓰고 속도·onGround 만 받는다. 이 틱 이동에서 생기는 블록 닿음·낙하 갱신도 아직 패킷 쪽에서만 (미구현)
pub fn v1122_tick(srv: &mut Server, i: usize) {
    let Some((b, _, _)) = server_tick(srv, i) else { return };
    let p = &mut srv.players[i];
    p.vel = b.vel;
    p.on_ground = b.on_ground;
}

/// 플레이어 한 틱 물리 (wn.t_ → pr.m() → wn.g(0,0)): 옛 위치에서 돌린 몸통, 옛 위치, 돌리기 전 onGround.
/// 관전·죽음이면 속도 0 으로 하고 None
fn server_tick(srv: &mut Server, i: usize) -> Option<(Body, (f64, f64, f64), bool)> {
    let p = &srv.players[i];
    if p.spectator() || p.dead {
        srv.players[i].vel = DVec3::ZERO;
        return None;
    }
    let (x, y, z, yaw, flying, sneaking) = (p.x, p.y, p.z, p.yaw, p.flying, p.sneaking);
    let mut b = Body::new(x, y, z, 0.6, 1.8);
    b.step_height = 0.6;
    b.on_ground = p.on_ground;
    let on_ground0 = p.on_ground;
    b.vel = p.vel;
    // pk.d 의 웅크림 모서리 멈춤은 플레이어만 (onGround && isSneaking && instanceof wn)
    b.is_player = true;
    b.sneaking = sneaking;
    // pr.m(): 0.005 보다 작으면 0
    if b.vel.x.abs() < 0.005 {
        b.vel.x = 0.0;
    }
    if b.vel.y.abs() < 0.005 {
        b.vel.y = 0.0;
    }
    if b.vel.z.abs() < 0.005 {
        b.vel.z = 0.0;
    }
    // pk.K() → W() handleWaterMovement (물 밀기·inWater)
    srv.players[i].in_water = b.handle_water_movement(&srv.world);
    // pk.K 나머지 + pr.K: 불·용암·블록 속·숨 (player_env)
    crate::player_env::base_tick(srv, i, &mut b);
    // wn.g(0, 0): 날고 있으면 세로 속도는 이전 값 × 0.6
    let y0 = b.vel.y;
    b.move_with_heading(&srv.world, yaw, 0.0, 0.0, 0.1, 0.02);
    if flying {
        b.vel.y = y0 * 0.6;
    }
    // ---- c1102 ---- pr.m() 의 "push" bL: 닿는 수레를 민다 (수레 −d, 나 +d/4). pr.m 에서 bL 은 g(aZ, ba) moveEntityWithHeading
    // 바로 뒤라, 서버 속도(앞서 받은 +d/4 포함)로 옮겨진 자리에서 잰다 (lm 은 그 뒤 a(o,p,q) 로 되돌리고 클라 차이만큼 옮긴다)
    let peid = srv.players[i].eid;
    let (ax, az) = crate::minecart::player_push_carts(peid, b.pos.x, b.pos.y, b.pos.z);
    b.vel.x += ax;
    b.vel.z += az;
    // ---- sp18 ---- wn.t_ 164: super.t_() 뒤 크리에이티브 불 끄기
    crate::player_env::extinguish_if_god(srv, i);
    Some((b, (x, y, z), on_ground0))
}

/// lm.a(ip) 탄 갈래 (lm.java:140) `this.b.l()`: 탄 채로도 onUpdateEntity 가 돈다 — 그중 pk.K·pr.K (물 밀기 판정 → 불·용암·
/// 블록 속·숨·익사). 자리는 곧바로 탈것이 다시 정하므로(a(x, y, z) → m.al()) 움직임·속도는 버린다
pub fn riding_tick(srv: &mut Server, i: usize) {
    let p = &srv.players[i];
    if p.spectator() || p.dead {
        return;
    }
    let mut b = Body::new(p.x, p.y, p.z, 0.6, 1.8);
    b.on_ground = p.on_ground;
    srv.players[i].in_water = b.handle_water_movement(&srv.world);
    crate::player_env::base_tick(srv, i, &mut b);
    // ---- sp18 ---- wn.t_ 164 (탄 채로도 l() → wn.t_)
    crate::player_env::extinguish_if_god(srv, i);
    // pr.K: 눈이 물에 잠겼고 탄 것이 살아 있는 것(pr: 돼지·말)이면 내린다 (this.a(null))
    if srv.players[i].dead || !crate::player_env::eyes_in_water(srv, i) {
        return;
    }
    let Some(v) = srv.players[i].vehicle else { return };
    if let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == v) {
        match srv.mobs.list[mi].kind {
            crate::mob::Kind::Pig => crate::mob::pig::dismount(srv, mi),
            crate::mob::Kind::Horse => crate::mob::more2::dismount_horse(srv, mi, false),
            _ => {}
        }
    }
}

/// pr.a(pk, float, double, double) knockBack: 맞기 전 속도의 절반 + 0.4 (세로는 0.4 까지).
/// (dx, dz) = 때린 쪽 위치 - 맞은 쪽 위치. 결과 속도를 돌려준다 (서버 속도는 바꾸지 않음 — 부르는 쪽이 정함)
pub fn knockback(prev: DVec3, mut dx: f64, mut dz: f64, rnd: &mut impl FnMut() -> f64) -> DVec3 {
    while dx * dx + dz * dz < 1.0e-4 {
        dx = (rnd() - rnd()) * 0.01;
        dz = (rnd() - rnd()) * 0.01;
    }
    let f = (dx * dx + dz * dz).sqrt() as f32 as f64;
    let s = 0.4f32 as f64;
    let mut v = DVec3::new(prev.x / 2.0, prev.y / 2.0, prev.z / 2.0);
    v.x -= dx / f * s;
    v.y += s;
    v.z -= dz / f * s;
    if v.y > s {
        v.y = s;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 땅에 가만히 선 플레이어: 이동 패킷 한 번 뒤 서버 세로 속도 = (0 - 0.08) × 0.98 = -0.0784
    /// → 넉백 세로 = -0.0392 + 0.4 = 0.3608 (1.8 PvP 의 그 값)
    #[test]
    fn standing_player_vertical_knockback_is_0_3608() {
        let mut srv = crate::server::test_server("pphys", 2);
        let (conn, rx) = crate::conn::Conn::test();
        std::mem::forget(rx);
        let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
        p.joined = true;
        p.x = 0.5;
        p.y = 4.0;
        p.z = 0.5;
        p.on_ground = true;
        srv.players.push(p);
        on_move_packet(&mut srv, 0, (0.0, 0.0, 0.0));
        let v = srv.players[0].vel;
        assert!((v.y - -0.0784).abs() < 1e-6, "vy {}", v.y);
        let k = knockback(v, -1.0, 0.0, &mut || 0.5);
        assert!((k.y - 0.3608).abs() < 1e-6, "kb y {}", k.y);
        assert!((k.x - 0.4f32 as f64).abs() < 1e-9);
        // 넉백 뒤 속도가 남아 있으면 다음 이동 패킷마다 마찰 0.6×0.91 로 줄어든다
        srv.players[0].vel = k;
        on_move_packet(&mut srv, 0, (0.0, 0.0, 0.0));
        let v2 = srv.players[0].vel;
        assert!((v2.x - k.x * (0.6f32 * 0.91) as f64).abs() < 1e-9, "vx {}", v2.x);
    }

    /// ---- sp18 ---- 버그 #18: 크리에이티브로 용암에 들어갔다 나오면 불 깃발이 15초 남던 것.
    /// 정품 wn.t_ 164 (`at() && bA.a → N()`) — 용암 안에서는 pk.K 끝 깃발이 참(K 때 i=300), 나온 첫 틱에 거짓.
    /// 서바이벌은 그대로 탄다 (불 300 틱 남음)
    #[test]
    fn creative_fire_flag_clears_right_after_leaving_lava() {
        let run = |tag: &str, mode: i32| {
            let mut srv = crate::server::test_server(tag, 2);
            let (conn, rx) = crate::conn::Conn::test();
            std::mem::forget(rx);
            let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
            p.joined = true;
            p.mode = mode;
            p.x = 0.5;
            p.y = 4.0;
            p.z = 0.5;
            srv.players.push(p);
            srv.world.set(0, 4, 0, 11 << 4);
            let mut in_lava = vec![];
            for _ in 0..3 {
                on_move_packet(&mut srv, 0, (0.0, 0.0, 0.0));
                in_lava.push(crate::player_env::flags(&srv.players[0]) & 1 != 0);
            }
            // 걸어 나옴 (용암 칸을 없애 같은 효과)
            srv.world.set(0, 4, 0, 0);
            let mut out = vec![];
            for _ in 0..3 {
                on_move_packet(&mut srv, 0, (0.0, 0.0, 0.0));
                out.push(crate::player_env::flags(&srv.players[0]) & 1 != 0);
            }
            (in_lava, out, srv.players[0].fire)
        };
        let (in_lava, out, fire) = run("sp18-crea", 1);
        assert_eq!(in_lava, [true, true, true], "크리에이티브도 용암 안에서는 깃발 참 (K 때 i=300, 끄기는 그 뒤)");
        assert_eq!(out, [false, false, false], "나온 첫 틱부터 거짓");
        assert!(fire <= 0, "불 {fire}");
        let (in_lava, out, fire) = run("sp18-surv", 0);
        assert_eq!(in_lava, [true, true, true]);
        assert_eq!(out, [true, true, true], "서바이벌은 계속 탐");
        assert!(fire > 290, "불 {fire}");
    }

    /// 탄 채로 (vehicle 있음) 머리가 물에 잠기면 이동 패킷마다 숨이 준다 — lm.a(ip) 탄 갈래의 this.b.l()
    #[test]
    fn riding_player_still_runs_base_tick() {
        let mut srv = crate::server::test_server("pride", 2);
        for y in 4..8 {
            srv.world.set(0, y, 0, 9 << 4);
        }
        let (conn, rx) = crate::conn::Conn::test();
        std::mem::forget(rx);
        let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
        p.joined = true;
        p.x = 0.5;
        p.y = 4.0;
        p.z = 0.5;
        p.vehicle = Some(999);
        srv.players.push(p);
        let air0 = srv.players[0].air;
        for _ in 0..10 {
            riding_tick(&mut srv, 0);
        }
        assert!(srv.players[0].air < air0, "숨 {} → {}", air0, srv.players[0].air);
    }

    /// 웅크린 플레이어는 pk.d 의 웅크림 분기를 서버 물리에서도 탄다 (mob/phys.rs 의 is_player·sneaking).
    /// 낭떠러지 끝(p.x=2.25)에 서서 바깥으로 미는 속도가 있어도 발밑에 블록이 있으면 안 나가므로
    /// 세로 속도가 「서 있는」 값(-0.0784)으로 남는다. 안 웅크리면(끝을 넘어 2.5) 걸어 나가 떨어져 -0.1552.
    #[test]
    fn sneaking_player_at_edge_does_not_walk_off() {
        let mk = |tag: &str, sneaking: bool, client_x: f64| {
            let mut srv = crate::server::test_server(tag, 2);
            // 평지 위 y=3 칸을 x>=2 에서 파서 한 칸 낭떠러지를 만든다
            for x in 2..=8 {
                for z in -2..=2 {
                    srv.world.set(x, 3, z, 0);
                }
            }
            let (conn, rx) = crate::conn::Conn::test();
            std::mem::forget(rx);
            let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
            p.joined = true;
            p.x = 2.2;
            p.y = 4.0;
            p.z = 0.5;
            p.on_ground = true;
            p.sneaking = sneaking;
            p.vel = DVec3::new(0.3, 0.0, 0.0);
            srv.players.push(p);
            on_move_packet(&mut srv, 0, (0.0, 0.0, 0.0));
            // 클라가 보고하는 위치 (정품 lm.a 는 이 값을 그대로 받아들인다 — 서버 쪽 웅크림 분기는 속도에만 남는다)
            srv.players[0].x = client_x;
            on_move_packet(&mut srv, 0, (0.0, 0.0, 0.0));
            srv.players[0].vel
        };
        let sneak = mk("pphys-sneak-edge", true, 2.25);
        assert!((sneak.y - -0.0784).abs() < 1e-6, "웅크림 vy {}", sneak.y);
        let walk = mk("pphys-walk-edge", false, 2.5);
        assert!((walk.y - -0.155232).abs() < 1e-5, "안 웅크림 vy {}", walk.y);
    }
}
