//! 폭죽 로켓 (wt EntityFireworkRocket, zo ItemFirework) — S0E 76, DW8 = 폭죽 아이템.
//! zo.a onItemUse: 누른 자리(블록 + 커서)에 로켓, 하나 줄임 (크리에이티브 빼고).
//! wt(adm, x, y, z, zx): 비행 = 1 + Fireworks.Flight, 속도 (가우스×0.001, 0.05, 가우스×0.001),
//! 수명 = 10×비행 + rand(6) + rand(7). t_: 가로 ×1.15, 세로 +0.04, pk.d 로 옮김, 첫 틱 fireworks.launch (3.0, 1.0),
//! 수명 넘으면 상태 17(클라가 터뜨림) 뒤 없앰. 추적 lp: 64 칸·10틱·속도 갱신. 저장 안 함 (정품은 청크에 남긴다 — 다른 점).
//! 피해 없음 (1.8 폭죽은 터져도 다치게 하지 않는다).

use crate::mob::phys::Body;
use crate::mob::rand::JRand;
use crate::proto::{Item, Out};
use crate::server::Server;

static NEXT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(330_000_000);

#[derive(Clone, Debug)]
pub struct Rocket {
    pub eid: i32,
    pub b: Body,
    pub item: Item,
    /// wt.a 지난 틱 · wt.b 수명
    pub life: i32,
    pub lifetime: i32,
    yaw: f32,
    pitch: f32,
    rng: JRand,
    pub dead: bool,
    watchers: std::collections::HashSet<i32>,
    /// ---- bug1165 ---- 1.16 bgf shotAtAngle (쇠뇌가 쏜 폭죽): 가속 없이 쏜 속도로 날고 블록에 닿으면 터짐 (메타 9)
    pub angled: bool,
    /// ---- ely165 ---- 붙은 엔티티 eid (1.12 aem.e/메타 7 BOOSTED_ENTITY_ID · 1.16 bgh.g/메타 8 OptionalInt) — 서버 안 메타 10 (int)
    pub attached: Option<i32>,
    /// 터질 때 피해 줄 주인 eid (1.16 bgh.b(owner) · 1.12 은 주인 없는 ur.t) — 붙은 로켓만 씀
    owner: Option<i32>,
}

/// zo.a(zx, wn, adm, cj, cq, float, float, float)
pub fn use_on_block(srv: &mut Server, i: usize, held: &Item, at: (f64, f64, f64)) -> bool {
    if held.id != 401 {
        return false;
    }
    let seed = srv.rand() as i64;
    launch(srv, at, held.clone(), seed);
    if !srv.players[i].creative() {
        let h = srv.players[i].inv.held;
        if let Some(it) = &mut srv.players[i].inv.main[h] {
            it.count -= 1;
            if it.count <= 0 {
                srv.players[i].inv.main[h] = None;
            }
        }
    }
    true
}

/// wt(adm, double, double, double, zx)
pub fn launch(srv: &mut Server, at: (f64, f64, f64), item: Item, seed: i64) -> i32 {
    let mut rng = JRand::new(seed);
    let mut flight = 1;
    let mut it = item;
    it.count = 1;
    if let Some(f) = it.tag.as_ref().and_then(|t| t.compound("Fireworks")) {
        flight += f.int("Flight") as i8 as i32;
    }
    let mut b = Body::new(at.0, at.1, at.2, 0.25, 0.25);
    b.vel.x = rng.next_gaussian() * 0.001;
    b.vel.z = rng.next_gaussian() * 0.001;
    b.vel.y = 0.05;
    let lifetime = 10 * flight + rng.next_int_n(6) + rng.next_int_n(7);
    let eid = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    srv.dims.here.rockets.push(Rocket { eid, b, item: it, life: 0, lifetime, yaw: 0.0, pitch: 0.0, rng, dead: false, watchers: Default::default(), angled: false, attached: None, owner: None });
    eid
}

/// ---- ely165 ---- 1.16 blm.a(brx, bfw, aot) use · 1.12 aif.a(amu, aed, ub) onItemRightClick: 활공 중(aqa.ef / vp.cP)이면
/// 서버가 new bgh(level, 든 것, 플레이어)(1.12 new aem(world, 든 것, 플레이어)) — 자리 = 플레이어 (cD, cE, cH), 메타 붙은 엔티티 = 플레이어 eid,
/// 주인 = 플레이어 — 를 넣고 창조 모드(bC.d / bO.d)가 아니면 하나 줄인다. 활공이 아니면 PASS (거짓). 1.8.9 서버는 이 길로 오지 않는다
pub fn use_in_air(srv: &mut Server, i: usize, held: &Item) -> bool {
    if held.id != 401 || !crate::v1122::combat::on(srv) || !srv.players[i].v12.fall_flying {
        return false;
    }
    let seed = srv.rand() as i64;
    let p = &srv.players[i];
    let (at, eid) = ((p.x, p.y, p.z), p.eid);
    let id = launch(srv, at, held.clone(), seed);
    if let Some(r) = srv.dims.here.rockets.iter_mut().find(|r| r.eid == id) {
        r.attached = Some(eid);
        r.owner = Some(eid);
        // ---- fw165 ---- 시험 기록: 붙은 로켓 수명 (정품 LifeTime 과 맞대기 — tools/fw165)
        if std::env::var_os("MC189_FW_TRACE").is_some() {
            eprintln!("[fwsrv] 붙은 로켓 {id} 수명 {}", r.lifetime);
        }
    }
    if !srv.players[i].creative() {
        let h = srv.players[i].inv.held;
        if let Some(it) = &mut srv.players[i].inv.main[h] {
            it.count -= 1;
            if it.count <= 0 {
                srv.players[i].inv.main[h] = None;
            }
        }
        // 정품 서버는 bic.c broadcastChanges 가 바뀐 칸을 보낸다 (1.9+ 클라는 손에서 직접 줄이지 않는다 — !isClientSide)
        srv.send_slot(i, 36 + h as i16);
    }
    true
}

/// ---- bug1165 ---- 1.16 bgh(level, 폭죽, 쏜 쪽, x, y, z, shotAtAngle=true) — 쇠뇌. 속도는 [`set_velocity`] (bgm.shoot).
/// 정품과 다른 점: 엔티티 맞힘·폭발 피해(bgf.m dealExplosionDamage) 없음 (서버 폭죽 본문이 1.8 — 터짐은 상태 17 만)
pub fn launch_angled(srv: &mut Server, at: (f64, f64, f64), item: Item, seed: i64, _owner: i32) -> i32 {
    let eid = launch(srv, at, item, seed);
    if let Some(r) = srv.dims.here.rockets.iter_mut().find(|r| r.eid == eid) {
        r.angled = true;
    }
    eid
}

/// ---- bug1165 ---- 쏜 속도와 그 방향 yRot·xRot (bgm.shoot)
pub fn set_velocity(srv: &mut Server, eid: i32, v: (f64, f64, f64)) {
    if let Some(r) = srv.dims.here.rockets.iter_mut().find(|r| r.eid == eid) {
        r.b.vel.x = v.0;
        r.b.vel.y = v.1;
        r.b.vel.z = v.2;
        let h = (v.0 * v.0 + v.2 * v.2).sqrt();
        r.yaw = (v.0.atan2(v.2) * 57.2957763671875) as f32;
        r.pitch = (v.1.atan2(h) * 57.2957763671875) as f32;
    }
}

fn spawn_packets(r: &Rocket) -> Vec<Out> {
    let ang = |v: f32| (v * 256.0 / 360.0) as i32 as i8;
    let mut o = Out::id(0x0E);
    o.varint(r.eid).u8(76);
    o.i32((r.b.pos.x * 32.0).floor() as i32).i32((r.b.pos.y * 32.0).floor() as i32).i32((r.b.pos.z * 32.0).floor() as i32).i8(ang(r.pitch)).i8(ang(r.yaw));
    o.i32(0);
    // DW8 아이템 (형 5)
    let mut m = Out::id(0x1C);
    m.varint(r.eid).u8((5 << 5) | 8).slot(Some(&r.item));
    if r.angled {
        m.u8(9).i8(1); // ---- bug1165 ---- shotAtAngle (v1122/meta.rs (76, 9))
    }
    if let Some(a) = r.attached {
        m.u8((2 << 5) | 10).i32(a); // ---- ely165 ---- 붙은 엔티티 (v1122/meta.rs (76, 10) → 1.12 7 → 1.16 8)
    }
    m.u8(0x7F);
    let mut v = Out::id(0x12);
    v.varint(r.eid).i16(vel(r.b.vel.x)).i16(vel(r.b.vel.y)).i16(vel(r.b.vel.z));
    vec![o, m, v]
}

/// ---- ely165 ---- 1.16 aqa.bh() = aqa.c(xRot, yRot) calculateViewVector · 1.12 vg.aJ() = vg.f(pitch, yaw) — 둘 다 float 삼각함수, 표 sin 은 서버 몸 판정과 같은 mc_sin
fn look_angle(pitch: f32, yaw: f32, v116: bool) -> (f64, f64, f64) {
    use crate::mob::phys::{mc_cos as cos, mc_sin as sin};
    let rad = (std::f64::consts::PI / 180.0) as f32;
    if v116 {
        // aqa.c(float, float): f = xRot·(π/180), g = −yRot·(π/180), h = cos(g), i = sin(g), j = cos(f), k = sin(f) → (i·j, −k, h·j)
        let f = pitch * rad;
        let g = -yaw * rad;
        let (h, i2, j, k) = (cos(g), sin(g), cos(f), sin(f));
        ((i2 * j) as f64, (-k) as f64, (h * j) as f64)
    } else {
        // vg.f(float, float): f = cos(−yaw·rad − π), f1 = sin(−yaw·rad − π), f2 = −cos(−pitch·rad), f3 = sin(−pitch·rad) → (f1·f2, f3, f·f2)
        let f = cos(-yaw * rad - std::f32::consts::PI);
        let f1 = sin(-yaw * rad - std::f32::consts::PI);
        let f2 = -cos(-pitch * rad);
        let f3 = sin(-pitch * rad);
        ((f1 * f2) as f64, f3 as f64, (f * f2) as f64)
    }
}

/// ---- ely165 ---- 1.16 bgh.m / 1.12 aem.k dealExplosionDamage 의 붙은 것 몫: Explosions 가 있으면 붙은 것에 5 + 2·개수 (폭죽 피해, 갑옷 적용).
/// 1.16 은 bgh(…, 플레이어) 가 주인을 넣어 「death.attack.fireworks」 [맞은 이, 주인], 1.12 ur.t 는 [맞은 이].
/// 정품과 다른 점: 둘레 5칸 다른 생물 피해(광선 확인)는 아직 없다 (우리 서버 폭죽 본문은 1.8 — 1.8 은 피해가 없다)
fn explode_hurt(srv: &mut Server, r: &Rocket) {
    let Some(a) = r.attached else { return };
    if !crate::v1122::combat::on(srv) {
        return;
    }
    let n = r.item.tag.as_ref().and_then(|t| t.compound("Fireworks")).map(|f| f.list("Explosions").len() as i32).unwrap_or(0);
    if n == 0 {
        return;
    }
    let Some(i) = srv.players.iter().position(|p| p.eid == a && p.joined) else { return };
    let name = serde_json::Value::String(srv.players[i].name.clone());
    let with = if (srv.props.ver == crate::ver::SrvVer::V1_16_5) && r.owner.is_some() { vec![name.clone(), name] } else { vec![name] };
    let json = serde_json::json!({"translate": "death.attack.fireworks", "with": with}).to_string();
    crate::tick::hurt(srv, i, (5 + n * 2) as f32, &json, true);
}

fn vel(v: f64) -> i16 {
    (v.clamp(-3.9, 3.9) * 8000.0) as i16
}

pub fn tick(srv: &mut Server) {
    let mut list = std::mem::take(&mut srv.dims.here.rockets);
    // ---- fw165 ---- 지난 틱에 터진(없어진) 로켓의 없앰 패킷은 이번 틱에. 정품 1.16 aag.tick 은 터진 엔티티를 그 틱 안에서
    // 표(y)에서 빼고 aah.c(aqa) 로 플레이어의 bK 대기열에 넣을 뿐이고, qm(RemoveEntities) 은 aah.j() (ServerPlayer.tick) 가
    // 보낸다 — 플레이어는 로켓보다 먼저 표(Int2ObjectLinkedOpenHashMap, 들어온 차례)에 있으니 다음 틱. 1.12 도 같다
    // (oq.c(vg) → bX, oq.B_() onUpdate 가 jt). 그 한 틱 동안 클라는 붙은 로켓으로 한 번 더 가속한다 (정품 기록: 상태 17 → 없앰 50ms).
    // 같은 틱에 보내면 로켓마다 가속이 하나 모자란다 (fw165 맞대기: 정품 = 수명 + 1, 고치기 전 Umbra = 수명)
    for r in list.iter().filter(|r| r.dead) {
        let mut d = Out::id(0x13);
        d.varint(1).varint(r.eid);
        for pl in &srv.players {
            if r.watchers.contains(&pl.eid) {
                pl.conn.send_raw(d.0.clone());
            }
        }
    }
    list.retain(|r| !r.dead);
    for r in list.iter_mut() {
        step(srv, r);
    }
    list.append(&mut srv.dims.here.rockets);
    srv.dims.here.rockets = list;
}

fn step(srv: &mut Server, r: &mut Rocket) {
    // pk.K: y < −64 면 없앰
    if r.b.pos.y < -64.0 {
        r.dead = true;
        return;
    }
    // 추적 (보는 사람 늘고 줄기 — 먼저 해야 첫 틱 소리와 상태 17 을 받는다)
    for pl in &srv.players {
        let d = ((pl.x - r.b.pos.x).powi(2) + (pl.z - r.b.pos.z).powi(2)).sqrt();
        let vis = d <= 64.0 && pl.joined;
        if vis && !r.watchers.contains(&pl.eid) {
            r.watchers.insert(pl.eid);
            for o in spawn_packets(r) {
                pl.conn.send(o);
            }
        } else if !vis && r.watchers.contains(&pl.eid) {
            r.watchers.remove(&pl.eid);
            let mut o = Out::id(0x13);
            o.varint(1).varint(r.eid);
            pl.conn.send(o);
        }
    }
    if let Some(a) = r.attached {
        // ---- ely165 ---- 1.16 bgh.j / 1.12 aem.B_ 붙은 갈래: 붙은 것이 활공 중(ef / cP)이면
        // v += look·0.1 + (look·1.5 − v)·0.5 (look = bh() getLookAngle / aJ()), 그 다음 자리 = 붙은 것 자리, 속도 = 붙은 것 속도. 움직이기(move) 없음.
        // 붙은 것이 없어졌으면(나감) 아무것도 안 함 — 정품도 g == null 이면 그 자리에 멈춘다
        let v116 = srv.props.ver == crate::ver::SrvVer::V1_16_5;
        if let Some(p) = srv.players.iter_mut().find(|p| p.eid == a && p.joined) {
            if p.v12.fall_flying {
                let look = look_angle(p.pitch, p.yaw, v116);
                let v = &mut p.vel;
                v.x += look.0 * 0.1 + (look.0 * 1.5 - v.x) * 0.5;
                v.y += look.1 * 0.1 + (look.1 * 1.5 - v.y) * 0.5;
                v.z += look.2 * 0.1 + (look.2 * 1.5 - v.z) * 0.5;
            }
            r.b.set_position(p.x, p.y, p.z);
            r.b.vel = p.vel;
        }
    } else {
        // ---- bug1165 ---- 1.16 bgf.j: 비스듬히 쏜 것은 가속 없음
        if !r.angled {
            r.b.vel.x *= 1.15;
            r.b.vel.z *= 1.15;
            r.b.vel.y += 0.04;
        }
        let (vx, vy, vz) = (r.b.vel.x, r.b.vel.y, r.b.vel.z);
        r.b.move_entity(&srv.world, vx, vy, vz);
    }
    // ---- bug1165 ---- bgf.a(dcj) onHitBlock → explode (블록에 막힘으로 봄)
    if r.angled && (r.b.collided_h || r.b.collided_v) {
        r.lifetime = r.life;
    }
    let h = (r.b.vel.x * r.b.vel.x + r.b.vel.z * r.b.vel.z).sqrt() as f32;
    let mut yaw = (r.b.vel.x.atan2(r.b.vel.z) * 180.0 / std::f32::consts::PI as f64) as f32;
    let mut pitch = (r.b.vel.y.atan2(h as f64) * 180.0 / std::f32::consts::PI as f64) as f32;
    while pitch - r.pitch < -180.0 {
        r.pitch -= 360.0;
    }
    while pitch - r.pitch >= 180.0 {
        r.pitch += 360.0;
    }
    while yaw - r.yaw < -180.0 {
        r.yaw -= 360.0;
    }
    while yaw - r.yaw >= 180.0 {
        r.yaw += 360.0;
    }
    pitch = r.pitch + (pitch - r.pitch) * 0.2;
    yaw = r.yaw + (yaw - r.yaw) * 0.2;
    r.pitch = pitch;
    r.yaw = yaw;
    if r.life == 0 {
        let mut o = Out::id(0x29);
        o.string("fireworks.launch").i32((r.b.pos.x * 8.0) as i32).i32((r.b.pos.y * 8.0) as i32).i32((r.b.pos.z * 8.0) as i32).f32(3.0).u8(63);
        srv.broadcast(o);
    }
    r.life += 1;
    // 클라 몫 입자 (o.D 일 때만) 의 nextGaussian 은 서버가 굴리지 않는다
    let _ = &mut r.rng;
    if r.life > r.lifetime {
        // adm.a(pk, byte 17) → S1A, 그 뒤 J()
        let mut s = Out::id(0x1A);
        s.i32(r.eid).i8(17);
        for pl in &srv.players {
            if r.watchers.contains(&pl.eid) {
                pl.conn.send_raw(s.0.clone());
            }
        }
        r.dead = true;
        if r.attached.is_some() && std::env::var_os("MC189_FW_TRACE").is_some() {
            eprintln!("[fwsrv] 터짐 {} life {} 수명 {}", r.eid, r.life, r.lifetime);
        }
        explode_hurt(srv, r);
        return;
    }
    if r.life % 10 == 0 {
        let mut o = Out::id(0x18);
        o.varint(r.eid).i32((r.b.pos.x * 32.0).floor() as i32).i32((r.b.pos.y * 32.0).floor() as i32).i32((r.b.pos.z * 32.0).floor() as i32).i8((r.yaw * 256.0 / 360.0) as i32 as i8).i8((r.pitch * 256.0 / 360.0) as i32 as i8).bool(false);
        let mut v = Out::id(0x12);
        v.varint(r.eid).i16(vel(r.b.vel.x)).i16(vel(r.b.vel.y)).i16(vel(r.b.vel.z));
        for pl in &srv.players {
            if r.watchers.contains(&pl.eid) {
                pl.conn.send_raw(o.0.clone());
                pl.conn.send_raw(v.0.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 비행 2 로켓: 수명 = 30 + rand(6) + rand(7), 그동안 위로 날다 사라진다
    #[test]
    fn rocket_flies_and_expires() {
        let mut srv = crate::server::test_server("firework", 2);
        let mut it = Item::new(401, 1, 0);
        let mut f = crate::nbt::Compound::new();
        f.set("Flight", crate::nbt::Tag::Byte(2));
        let mut t = crate::nbt::Compound::new();
        t.set("Fireworks", crate::nbt::Tag::Compound(f));
        it.tag = Some(t);
        launch(&mut srv, (0.5, 4.0, 0.5), it, 5);
        let lt = srv.dims.here.rockets[0].lifetime;
        let mut probe = JRand::new(5);
        probe.next_gaussian();
        probe.next_gaussian();
        assert_eq!(lt, 30 + probe.next_int_n(6) + probe.next_int_n(7));
        let mut ticks = 0;
        let mut top = 0.0;
        while !srv.dims.here.rockets[0].dead {
            tick(&mut srv);
            ticks += 1;
            top = srv.dims.here.rockets[0].b.pos.y;
            assert!(ticks < 100);
        }
        assert_eq!(ticks, lt + 1, "수명 + 1 틱째 상태 17");
        // ---- fw165 ---- 없앰(목록에서 빠짐·없앰 패킷)은 다음 틱 (aah.j / oq.B_)
        tick(&mut srv);
        assert!(srv.dims.here.rockets.is_empty());
        // 세로: 0.05 에서 매 틱 +0.04 → 30 틱 넘게면 수십 칸
        assert!(top > 20.0, "높이 {top}");
    }

    /// ---- ely165 ---- 1.16 blm.use · bgh.j: 활공 중 폭죽 = 플레이어에 붙은 로켓 (아이템 −1, 메타 10 = 플레이어), 매 틱 붙은 자리·속도 +
    /// look·0.1 + (look·1.5 − v)·0.5. 활공이 아니면 PASS · 1.8.9 서버는 이 길이 없다
    #[test]
    fn elytra_rocket_attaches_and_boosts() {
        for ver in [crate::ver::SrvVer::V1_16_5, crate::ver::SrvVer::V1_12_2, crate::ver::SrvVer::V1_8_9] {
            let mut srv = crate::server::test_server("fw-ely", 2);
            srv.props.ver = ver;
            let (conn, _rx) = crate::conn::Conn::test();
            let mut p = crate::player::Player::new(7, "e".into(), 7, conn);
            p.joined = true;
            p.x = 0.5;
            p.y = 10.0;
            p.z = 0.5;
            p.pitch = 0.0;
            p.yaw = 0.0; // 남쪽 (+z)
            p.vel = crate::mob::phys::DVec3::new(0.0, -0.1, 0.2);
            p.inv.main[0] = Some(Item::new(401, 3, 0));
            srv.players.push(p);
            let held = Item::new(401, 3, 0);
            // 활공 아님 → PASS
            assert!(!use_in_air(&mut srv, 0, &held));
            assert!(srv.dims.here.rockets.is_empty());
            srv.players[0].v12.fall_flying = true;
            let used = use_in_air(&mut srv, 0, &held);
            if ver == crate::ver::SrvVer::V1_8_9 {
                assert!(!used, "1.8.9 엔 겉날개가 없다");
                continue;
            }
            assert!(used);
            assert_eq!(srv.players[0].inv.main[0].as_ref().unwrap().count, 2, "하나 줄임");
            let r = &srv.dims.here.rockets[0];
            assert_eq!(r.attached, Some(7));
            assert_eq!(r.b.pos, crate::mob::phys::DVec3::new(0.5, 10.0, 0.5));
            // 보내는 메타에 붙은 엔티티 (서버 안 76·10 int 7)
            let m = &spawn_packets(r)[1].0;
            assert!(m.windows(5).any(|w| w == [(2 << 5) | 10, 0, 0, 0, 7]), "{m:?}");
            tick(&mut srv);
            // look = (0, 0, 1) (표 sin·cos 근사 오차 안) → v.z = 0.2 + 0.1 + (1.5 − 0.2)·0.5 = 0.95, v.y = −0.1 + (0 + 0.1)·0.5 = −0.05
            let v = srv.players[0].vel;
            assert!((v.z - 0.95).abs() < 1e-4 && (v.y + 0.05).abs() < 1e-4 && v.x.abs() < 1e-3, "{v:?}");
            let r = &srv.dims.here.rockets[0];
            assert_eq!(r.b.vel, v, "로켓 속도 = 붙은 것 속도");
            assert_eq!(r.b.pos, crate::mob::phys::DVec3::new(0.5, 10.0, 0.5), "자리 = 붙은 것 자리 (서버 몸은 패킷으로만 움직임)");
            // 창조 모드는 줄지 않음
            srv.players[0].mode = 1;
            assert!(use_in_air(&mut srv, 0, &held));
            assert_eq!(srv.players[0].inv.main[0].as_ref().unwrap().count, 2);
            let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-fw-ely-{}", std::process::id())));
        }
    }

    /// ---- fw165 ---- 붙은 로켓: 생김은 쓴 틱, 상태 17 은 수명 + 1 번째 틱, 없앰(0x13)은 그다음 틱 — 정품 1.16 aah.j bK·1.12 oq.B_ bX.
    /// 클라가 로켓을 보는 틱 수 = 수명 + 1 (정품 서버 기록과 같음 — tools/fw165)
    #[test]
    fn attached_rocket_destroy_next_tick() {
        for ver in [crate::ver::SrvVer::V1_16_5, crate::ver::SrvVer::V1_12_2] {
            let mut srv = crate::server::test_server("fw-gone", 2);
            srv.props.ver = ver;
            let (conn, rx) = crate::conn::Conn::test();
            let mut p = crate::player::Player::new(7, "e".into(), 7, conn);
            p.joined = true;
            p.y = 100.0;
            p.v12.fall_flying = true;
            p.inv.main[0] = Some(Item::new(401, 3, 0));
            srv.players.push(p);
            assert!(use_in_air(&mut srv, 0, &Item::new(401, 3, 0)));
            let lt = srv.dims.here.rockets[0].lifetime;
            let (mut spawn, mut st17, mut gone) = (None, None, None);
            for t in 1..100 {
                tick(&mut srv);
                srv.players[0].conn.flush();
                for m in rx.try_iter() {
                    if let crate::conn::Msg::Packet(b) = m {
                        match b.first() {
                            Some(0x0E) if spawn.is_none() => spawn = Some(t),
                            Some(0x1A) if b.get(5) == Some(&17) => st17 = Some(t),
                            Some(0x13) => gone = Some(t),
                            _ => {}
                        }
                    }
                }
                if gone.is_some() {
                    break;
                }
            }
            assert_eq!(spawn, Some(1), "{ver:?}");
            assert_eq!(st17, Some(lt + 1), "{ver:?}");
            assert_eq!(gone, Some(lt + 2), "{ver:?} 없앰은 다음 틱");
            let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-fw-gone-{}", std::process::id())));
        }
    }
}
