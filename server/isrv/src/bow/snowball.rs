//! 던지는 것 (wy EntityThrowable): 눈덩이 wx(S0E 61) · 달걀 wz(62) · 엔더 진주 xa(65) · 경험치 병 xb(75).
//! 눈 골렘(tw.a(pr, float)) 과 플레이어 우클릭(aaw/zg/zk/zl.a(zx, adm, wn)) 이 던진다.
//! 화살 몸(Arrow)을 그대로 빌려 쓴다: 크기 0.25, 맞히기 후보·물 검사는 화살 함수 그대로, 블록은 상자 없는 것(풀·꽃)도 맞는다.
//! 저장 안 함 (정품은 청크에 남긴다 — 다른 점). 엔티티 난수(pk.V) 는 화살 난수로 대신.

use super::{destroy, entity_update, mcos, msin, pick_entity, ray_blocks_as, rng, Arrow, Target};
use crate::proto::Out;
use crate::server::Server;
use std::cell::RefCell;

/// 던지는 것 종류
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Throw {
    Snowball,
    Egg,
    Pearl,
    XpBottle,
}

impl Throw {
    /// S0E 종류 번호
    fn net(self) -> u8 {
        match self {
            Throw::Snowball => 61,
            Throw::Egg => 62,
            Throw::Pearl => 65,
            Throw::XpBottle => 75,
        }
    }
    /// wy.m getGravityVelocity (xb 0.07)
    fn gravity(self) -> f32 {
        if self == Throw::XpBottle { 0.07 } else { 0.03 }
    }
    /// wy.j getVelocity (xb 0.7) / wy.l getInaccuracy… 실은 pitch 더하기 (xb −20)
    fn speed(self) -> f32 {
        if self == Throw::XpBottle { 0.7 } else { 1.5 }
    }
    fn pitch_off(self) -> f32 {
        if self == Throw::XpBottle { -20.0 } else { 0.0 }
    }
}

pub struct Ball {
    pub a: Arrow,
    pub kind: Throw,
    /// 던진 플레이어 (진주 순간이동·경험치 병은 상관없음)
    pub player: Option<i32>,
}

thread_local! {
    static BALLS: RefCell<Vec<Ball>> = const { RefCell::new(Vec::new()) };
}

pub fn count() -> usize {
    BALLS.with(|v| v.borrow().len())
}

/// 시험용: (eid, x, y, z, vx, vy, vz)
pub fn list() -> Vec<(i32, f64, f64, f64, f64, f64, f64)> {
    BALLS.with(|v| v.borrow().iter().map(|b| (b.a.eid, b.a.x, b.a.y, b.a.z, b.a.vx, b.a.vy, b.a.vz)).collect())
}

/// wy.c(double, double, double, float, float) setThrowableHeading — 화살과 달리 부호 뒤집기 없음
fn heading(a: &mut Arrow, x: f64, y: f64, z: f64, vel: f32, inacc: f32) {
    let l = (x * x + y * y + z * z).sqrt() as f32 as f64;
    let (mut x, mut y, mut z) = (x / l, y / l, z / l);
    rng(|r| {
        x += r.next_gaussian() * 0.0075f32 as f64 * inacc as f64;
        y += r.next_gaussian() * 0.0075f32 as f64 * inacc as f64;
        z += r.next_gaussian() * 0.0075f32 as f64 * inacc as f64;
    });
    a.vx = x * vel as f64;
    a.vy = y * vel as f64;
    a.vz = z * vel as f64;
    let h = (a.vx * a.vx + a.vz * a.vz).sqrt() as f32;
    a.yaw = (a.vx.atan2(a.vz) * 180.0 / std::f64::consts::PI) as f32;
    a.pitch = (a.vy.atan2(h as f64) * 180.0 / std::f64::consts::PI) as f32;
    a.prev_yaw = a.yaw;
    a.prev_pitch = a.pitch;
    a.life = 0;
}

/// tw.a(pr, float): wx(adm, 던진 몹) → 대상 눈높이 − 1.1 쪽으로 (거리 × 0.2 위로), 1.6, 부정확 12 → random.bow
pub fn golem_throw(srv: &mut Server, by: i32, target: i32) {
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == by && !m.removed) else { return };
    // 대상 (x, y, z, 눈높이)
    let t = if let Some(p) = srv.players.iter().find(|p| p.eid == target && p.joined) {
        (p.x, p.y, p.z, if p.sneaking { 1.54f32 } else { 1.62 })
    } else if let Some(m) = srv.mobs.list.iter().find(|m| m.eid == target && !m.removed) {
        (m.b.pos.x, m.b.pos.y, m.b.pos.z, m.eye_height())
    } else {
        return;
    };
    let m = &srv.mobs.list[mi];
    let (sx, sy, sz, yaw, pitch, eye) = (m.b.pos.x, m.b.pos.y, m.b.pos.z, m.yaw, m.pitch, m.eye_height());
    // wy(adm, pr): 던진 몹 눈높이에서, 옆으로 0.16 · 아래 0.1
    let rad = yaw / 180.0 * std::f32::consts::PI;
    let x = sx - (mcos(rad) * 0.16) as f64;
    let y = sy + eye as f64 - 0.1f32 as f64;
    let z = sz - (msin(rad) * 0.16) as f64;
    let mut a = super::blank(x, y, z, yaw, pitch);
    a.w = 0.25;
    a.h = 0.25;
    a.damage = 0.0;
    a.shooter = Some(by);
    a.shooter_kind = Some(crate::mob::Kind::SnowGolem);
    let prad = pitch / 180.0 * std::f32::consts::PI;
    let f = 0.4f32;
    let (vx, vz, vy) = (-msin(rad) * mcos(prad) * f, mcos(rad) * mcos(prad) * f, -msin(prad) * f);
    heading(&mut a, vx as f64, vy as f64, vz as f64, 1.5, 1.0);
    // tw.a: d0 = 대상.t + 대상.aS() − 1.1 (눈높이 − 1.1), d2 = d0 − 눈덩이.t
    let d0 = t.1 + t.3 as f64 - 1.1f32 as f64;
    let dx = t.0 - sx;
    let dy = d0 - a.y;
    let dz = t.2 - sz;
    let f1 = ((dx * dx + dz * dz).sqrt() as f32 * 0.2) as f64;
    heading(&mut a, dx, dy + f1, dz, 1.6, 12.0);
    let m = &mut srv.mobs.list[mi];
    let pitch = 1.0 / (m.rng.next_float() * 0.4 + 0.8);
    crate::mob::sound(srv, "random.bow", sx, sy, sz, 1.0, pitch);
    let b = Ball { a, kind: Throw::Snowball, player: None };
    for o in spawn_packets(&b) {
        srv.broadcast(o);
    }
    BALLS.with(|v| v.borrow_mut().push(b));
}

/// 플레이어 우클릭 던지기: aaw 눈덩이 · zg 달걀 · zk 엔더 진주(크리에이티브면 아무 일 없음) · zl 경험치 병.
/// 하나 줄고(크리에이티브 아님) random.bow 0.5 / 0.4/(r·0.4+0.8), wy(adm, pr) 로 눈높이에서 던지고 useItem 통계
pub fn player_throw(srv: &mut Server, i: usize, kind: Throw) {
    let creative = srv.players[i].creative();
    if kind == Throw::Pearl && creative {
        return;
    }
    if !creative {
        let p = &mut srv.players[i];
        let h = p.inv.held;
        if let Some(it) = p.inv.main[h].as_mut() {
            it.count -= 1;
            if it.count <= 0 {
                p.inv.main[h] = None;
            }
        }
        srv.send_slot(i, 36 + h as i16);
    }
    let (px, py, pz, yaw, pitch, eid) = {
        let p = &srv.players[i];
        (p.x, p.y, p.z, p.yaw, p.pitch, p.eid)
    };
    let snd = rng(|r| 0.4 / (r.next_float() * 0.4 + 0.8));
    crate::mob::sound(srv, "random.bow", px, py, pz, 0.5, snd);
    // wy(adm, pr): 눈높이(wn.aS), 옆 0.16 · 아래 0.1
    let eye = (if srv.players[i].sneaking { 1.62f32 - 0.08 } else { 1.62f32 }) as f64;
    let rad = yaw / 180.0 * std::f32::consts::PI;
    let x = px - (mcos(rad) * 0.16) as f64;
    let y = py + eye - 0.1f32 as f64;
    let z = pz - (msin(rad) * 0.16) as f64;
    let mut a = super::blank(x, y, z, yaw, pitch);
    a.w = 0.25;
    a.h = 0.25;
    a.damage = 0.0;
    a.shooter = Some(eid);
    a.shooter_player = true;
    let prad = pitch / 180.0 * std::f32::consts::PI;
    let f = 0.4f32;
    let vx = -msin(rad) * mcos(prad) * f;
    let vz = mcos(rad) * mcos(prad) * f;
    let vy = -msin((pitch + kind.pitch_off()) / 180.0 * std::f32::consts::PI) * f;
    heading(&mut a, vx as f64, vy as f64, vz as f64, kind.speed(), 1.0);
    let b = Ball { a, kind, player: Some(eid) };
    for o in spawn_packets(&b) {
        srv.broadcast(o);
    }
    BALLS.with(|v| v.borrow_mut().push(b));
    let name = match kind {
        Throw::Snowball => "snowball",
        Throw::Egg => "egg",
        Throw::Pearl => "ender_pearl",
        Throw::XpBottle => "experience_bottle",
    };
    srv.add_stat(i, &format!("stat.useItem.minecraft.{name}"), 1);
}

/// 발사기 (kb 의 ka: wx/wz/xb(adm, x, y, z) → wy.c(dx, dy + 0.1, dz, 속도, 부정확)) — 쏜 쪽 없음
pub fn dispense(srv: &mut Server, kind: Throw, pos: (f64, f64, f64), dir: (f64, f64, f64), speed: f32, inacc: f32) {
    let mut a = super::blank(pos.0, pos.1, pos.2, 0.0, 0.0);
    a.w = 0.25;
    a.h = 0.25;
    a.damage = 0.0;
    heading(&mut a, dir.0, dir.1, dir.2, speed, inacc);
    let b = Ball { a, kind, player: None };
    for o in spawn_packets(&b) {
        srv.broadcast(o);
    }
    BALLS.with(|v| v.borrow_mut().push(b));
}

/// ---- bug1165 ---- /summon 눈덩이·달걀·엔더 진주·경험치 병 (정품 1.16.5 EntityType.create + load: 던진 쪽 없음, Motion 은 NBT 그대로 — 없으면 0)
pub fn summon(srv: &mut Server, kind: Throw, pos: (f64, f64, f64), v: (f64, f64, f64)) {
    let mut a = super::blank(pos.0, pos.1, pos.2, 0.0, 0.0);
    a.w = 0.25;
    a.h = 0.25;
    a.damage = 0.0;
    (a.vx, a.vy, a.vz) = v;
    let b = Ball { a, kind, player: None };
    for o in spawn_packets(&b) {
        srv.broadcast(o);
    }
    BALLS.with(|v| v.borrow_mut().push(b));
}

/// S0E (자료 0 → 속도 칸 없음) + S12 속도 (EntityTrackerEntry: 던지는 것은 속도를 보낸다)
fn spawn_packets(b: &Ball) -> Vec<Out> {
    let a = &b.a;
    let ang = |f: f32| (f * 256.0 / 360.0) as i32 as i8;
    let mut o = Out::id(0x0E);
    o.varint(a.eid).u8(b.kind.net()).i32((a.x * 32.0).floor() as i32).i32((a.y * 32.0).floor() as i32).i32((a.z * 32.0).floor() as i32).i8(ang(a.pitch)).i8(ang(a.yaw)).i32(0);
    vec![o, velocity(a)]
}

fn velocity(a: &Arrow) -> Out {
    let v = |x: f64| (x.clamp(-3.9, 3.9) * 8000.0) as i16;
    let mut o = Out::id(0x12);
    o.varint(a.eid).i16(v(a.vx)).i16(v(a.vy)).i16(v(a.vz));
    o
}

pub fn send_all_to(srv: &Server, i: usize) {
    BALLS.with(|v| {
        for b in v.borrow().iter() {
            for o in spawn_packets(b) {
                srv.players[i].conn.send(o);
            }
        }
    });
}

pub fn tick(srv: &mut Server) {
    let mut list = BALLS.with(|v| std::mem::take(&mut *v.borrow_mut()));
    for b in list.iter_mut() {
        step(srv, b);
    }
    list.retain(|b| !b.a.removed);
    BALLS.with(|v| {
        let mut v = v.borrow_mut();
        let mut newer = std::mem::take(&mut *v);
        list.append(&mut newer);
        *v = list;
    });
}

/// wy.t_ (땅에 박힘 갈래는 맞으면 늘 바로 사라지므로 없다 — 진주가 던진 사람을 맞힌 경우만 계속 남)
fn step(srv: &mut Server, b: &mut Ball) {
    let kind = b.kind;
    let player = b.player;
    let a = &mut b.a;
    if a.y < -64.0 {
        a.removed = true;
        destroy(srv, a.eid);
        return;
    }
    // pk.t_ → K: 물 (pk.Y)
    let in_water = entity_update(srv, a);
    if a.shake > 0 {
        a.shake -= 1;
    }
    a.air_ticks += 1;
    let from = (a.x, a.y, a.z);
    let mut to = (a.x + a.vx, a.y + a.vy, a.z + a.vz);
    let block = ray_blocks_as(srv, from, to, false);
    if let Some((_, q)) = block {
        to = q;
    }
    let ent = pick_entity(srv, a, from, to);
    if ent.is_some() || block.is_some() {
        // 차원문(90) 이면 정품은 setPortal — 차원 이동이 없어 그냥 맞음 처리 (다른 점)
        // 정품 a(auh) 는 엔티티를 맞히면 블록보다 그 엔티티 (wy.t_)
        let target = ent;
        // ---- bug1165 ---- cay TargetBlock.onProjectileHit (눈덩이·알·진주 등 → 8틱)
        if target.is_none() {
            if let Some((p, q)) = block {
                crate::flat::redstone::target_hit(srv, p, q, false);
            }
        }
        if impact(srv, a, kind, player, target) {
            a.removed = true;
        }
    }
    a.x += a.vx;
    a.y += a.vy;
    a.z += a.vz;
    let h = (a.vx * a.vx + a.vz * a.vz).sqrt() as f32;
    a.yaw = (a.vx.atan2(a.vz) * 180.0 / std::f64::consts::PI) as f32;
    a.pitch = (a.vy.atan2(h as f64) * 180.0 / std::f64::consts::PI) as f32;
    while a.pitch - a.prev_pitch < -180.0 {
        a.prev_pitch -= 360.0;
    }
    while a.pitch - a.prev_pitch >= 180.0 {
        a.prev_pitch += 360.0;
    }
    while a.yaw - a.prev_yaw < -180.0 {
        a.prev_yaw -= 360.0;
    }
    while a.yaw - a.prev_yaw >= 180.0 {
        a.prev_yaw += 360.0;
    }
    a.pitch = a.prev_pitch + (a.pitch - a.prev_pitch) * 0.2;
    a.yaw = a.prev_yaw + (a.yaw - a.prev_yaw) * 0.2;
    a.prev_pitch = a.pitch;
    a.prev_yaw = a.yaw;
    let drag = if in_water { 0.8f32 } else { 0.99f32 } as f64;
    a.vx *= drag;
    a.vy *= drag;
    a.vz *= drag;
    a.vy -= kind.gravity() as f64;
    if a.removed {
        destroy(srv, a.eid);
        return;
    }
    // EntityTrackerEntry (눈덩이: 갱신 10틱, 속도 보냄)
    if srv.tick % 10 == 0 {
        super::teleport(srv, a);
        srv.broadcast(velocity(a));
    }
}

/// 맞음 (wx/wz/xa/xb .a(auh)). 사라지면 참 (xa 가 던진 사람을 맞히면 거짓 — 그냥 지나감)
fn impact(srv: &mut Server, a: &Arrow, kind: Throw, player: Option<i32>, t: Option<Target>) -> bool {
    match kind {
        Throw::Snowball => {
            if let Some(t) = t {
                // wx.a: 블레이즈(vl) 면 3, 나머지 0
                hit(srv, a, t, true);
            }
        }
        Throw::Egg => {
            if let Some(t) = t {
                hit(srv, a, t, false);
            }
            // wz.a: 1/8 로 병아리 1 (그중 1/32 은 4), 나이 −24000, 달걀 자리·방향
            let n = rng(|r| if r.next_int_n(8) == 0 { if r.next_int_n(32) == 0 { 4 } else { 1 } } else { 0 });
            for _ in 0..n {
                let seed = srv.mobs.rng().next_long();
                let mut m = crate::mob::Mob::new(crate::mob::Kind::Chicken, a.x, a.y, a.z, seed);
                m.set_age(-24000);
                m.place(a.x, a.y, a.z, a.yaw, 0.0);
                crate::mob::add(srv, m);
            }
        }
        Throw::Pearl => {
            if let Some(t) = t {
                if matches!(t, Target::Player(k) if Some(srv.players[k].eid) == player) {
                    return false;
                }
                hit(srv, a, t, false);
            }
            // 던진 사람이 접속 중·같은 세계·자지 않음 → 5% 엔더마이트(doMobSpawning), 탈것 내림, 순간이동, 낙하 0, fall 5
            if let Some(i) = player.and_then(|e| srv.players.iter().position(|p| p.eid == e && p.joined && !p.dead)) {
                if !srv.players[i].sleeping {
                    let roll = rng(|r| r.next_float());
                    if roll < 0.05 && srv.level.rule_bool("doMobSpawning") {
                        let (px, py, pz, yaw, pitch) = (srv.players[i].x, srv.players[i].y, srv.players[i].z, srv.players[i].yaw, srv.players[i].pitch);
                        let seed = srv.mobs.rng().next_long();
                        let mut m = crate::mob::Mob::new(crate::mob::Kind::Endermite, px, py, pz, seed);
                        if let crate::mob::Extra::More(crate::mob::more::MoreExtra::Endermite { player_spawned, .. }) = &mut m.x {
                            *player_spawned = true;
                        }
                        m.place(px, py, pz, yaw, pitch);
                        crate::mob::add(srv, m);
                    }
                    if srv.players[i].vehicle.is_some() {
                        crate::vehicle::on_player_leave(srv, i);
                        let mut o = Out::id(0x1B);
                        o.i32(srv.players[i].eid).i32(-1).u8(0);
                        srv.broadcast(o);
                    }
                    let (yaw, pitch) = (srv.players[i].yaw, srv.players[i].pitch);
                    srv.teleport(i, Some((a.x, a.y, a.z, yaw, pitch)));
                    srv.players[i].fall = 0.0;
                    let name = srv.players[i].name.clone();
                    crate::tick::hurt(srv, i, 5.0, &format!("{{\"translate\":\"death.attack.fall\",\"with\":[\"{name}\"]}}"), false);
                }
            }
        }
        Throw::XpBottle => {
            // xb.a: S28 2002 (물약 깨짐), 경험치 3 + r(5) + r(5) (세계 난수) 를 구슬 크기(pp.a) 로 나눠
            let (bx, by, bz) = (a.x.floor() as i32, a.y.floor() as i32, a.z.floor() as i32);
            let mut o = Out::id(0x28);
            o.i32(2002).pos(bx, by, bz).i32(xp_bottle_data(crate::ver::current())).bool(false);
            srv.broadcast(o);
            let mut n = 3 + srv.mobs.rng().next_int_n(5) + srv.mobs.rng().next_int_n(5);
            while n > 0 {
                let k = crate::xp::split(n);
                n -= k;
                crate::xp::spawn_orb(srv, a.x, a.y, a.z, k);
            }
        }
    }
    true
}

/// 경험치 병 깨짐 S28 2002 의 data. 1.8.9 xb 는 물약 데미지 0 (클라 bfr 가 zx 물 색 0x385DC6 으로 바꿈),
/// 1.9+ (1.12.2 · 1.16.5 ThrownExperienceBottle) 은 data 가 RGB 색 그대로 — PotionUtils.getColor(WATER) = 0x385DC6.
/// 0 을 보내면 1.12·1.16 클라는 검은 소용돌이를 그린다
fn xp_bottle_data(v: crate::ver::SrvVer) -> i32 {
    if v.v19() { 0x385DC6 } else { 0 }
}

/// 맞은 엔티티에 ow.a(던진 것, 던진 쪽) "thrown" (간접 → 엔더맨은 순간이동). 눈덩이만 블레이즈 3
fn hit(srv: &mut Server, a: &Arrow, t: Target, snowball: bool) {
    match t {
        // wn.a(ow, float): 피해 0 이면 false — 아무 일 없음
        Target::Player(_) => {}
        Target::Mob(e) => {
            let from = a.shooter.and_then(|s| srv.mobs.list.iter().find(|m| m.eid == s)).map(|m| m.b.pos).or_else(|| a.shooter.and_then(|s| srv.players.iter().find(|p| p.eid == s)).map(|p| crate::mob::phys::DVec3::new(p.x, p.y, p.z))).unwrap_or(crate::mob::phys::DVec3::new(a.x, a.y, a.z));
            let blaze = snowball && srv.mobs.list.iter().any(|m| m.eid == e && m.kind == crate::mob::Kind::Blaze);
            let src = crate::mob::living::Source::Arrow { shooter: a.shooter, player: a.shooter_player, kind: a.shooter_kind };
            crate::mob::living::hurt_mob(srv, e, if blaze { 3.0 } else { 0.0 }, src, Some(from), None);
        }
        // 엔더 수정은 피해 0 이라도 터진다 (uf.a) — 던진 쪽이 몹이라 드래곤 조각은 안 받음
        Target::End(e) => {
            crate::end::hurt(srv, e, 0.0, crate::end::Src::Other);
        }
        // um.a(ow "thrown"): 플레이어·화살이 아니라 아무 일 없음
        Target::Stand(e) => {
            crate::armorstand::damage(srv, e, crate::armorstand::Src::Other);
        }
    }
}

/// 차원 바꿔 끼우기 (dim.rs)
#[derive(Default)]
pub struct Stash(Vec<Ball>);
pub fn swap_dim(s: &mut Stash) {
    BALLS.with(|a| std::mem::swap(&mut *a.borrow_mut(), &mut s.0));
}

#[cfg(test)]
mod throw_tests {
    use super::*;

    fn run(s: &mut Server, n: usize) {
        for _ in 0..n {
            s.tick += 1;
            tick(s);
        }
    }

    #[test]
    fn pearl_teleports_and_hurts_5() {
        let mut s = crate::randtick::tests::overworld("throw-pearl");
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5));
        s.players[0].mode = 0;
        s.players[0].yaw = 0.0;
        s.players[0].pitch = 45.0;
        s.players[0].inv.main[0] = Some(crate::proto::Item::new(368, 2, 0));
        player_throw(&mut s, 0, Throw::Pearl);
        assert_eq!(s.players[0].inv.main[0].as_ref().map(|i| i.count), Some(1));
        run(&mut s, 40);
        assert_eq!(count(), 0, "땅에 맞고 사라짐");
        assert!(s.players[0].z > 1.5, "남쪽(+z)으로 옮겨짐 z={}", s.players[0].z);
        assert_eq!(s.players[0].health, 15.0, "fall 5");
        assert_eq!(crate::stats::get(&s.players[0].stats, "stat.useItem.minecraft.ender_pearl"), 1);
    }

    #[test]
    fn creative_pearl_does_nothing_and_xp_bottle_drops_orbs() {
        let mut s = crate::randtick::tests::overworld("throw-xp");
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5));
        s.players[0].mode = 1;
        player_throw(&mut s, 0, Throw::Pearl);
        assert_eq!(count(), 0, "크리에이티브 진주는 안 던짐");
        s.players[0].pitch = 80.0;
        let before = crate::xp::orb_total();
        player_throw(&mut s, 0, Throw::XpBottle);
        run(&mut s, 40);
        let got = crate::xp::orb_total() - before;
        assert!((3..=11).contains(&got), "경험치 3..11 — {got}");
    }

    /// 경험치 병 깨짐 2002 data: 1.8.9 = 데미지 0, 1.12.2·1.16.5 = 물 색 0x385DC6 (0 이면 검정 소용돌이)
    #[test]
    fn xp_bottle_break_effect_is_water_color() {
        use crate::ver::SrvVer;
        assert_eq!(xp_bottle_data(SrvVer::V1_7_10), 0);
        assert_eq!(xp_bottle_data(SrvVer::V1_8_9), 0);
        assert_eq!(xp_bottle_data(SrvVer::V1_12_2), 0x385DC6);
        assert_eq!(xp_bottle_data(SrvVer::V1_16_5), 0x385DC6);
        assert_eq!(0x385DC6, crate::v1122::cloud::potion_color(&[]), "aki 물 색과 같음");
        // 실제 패킷: 1.12.2 서버 스레드에서 던져 깨지면 2002 data = 0x385DC6
        for (v, want) in [(SrvVer::V1_8_9, 0), (SrvVer::V1_12_2, 0x385DC6)] {
            crate::ver::set_current(v);
            let mut s = crate::randtick::tests::overworld("throw-xp-color");
            let rx = crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5);
            s.players[0].mode = 1;
            s.players[0].pitch = 80.0;
            player_throw(&mut s, 0, Throw::XpBottle);
            run(&mut s, 40);
            crate::ver::set_current(SrvVer::V1_8_9);
            let mut datas = Vec::new();
            while let Ok(m) = rx.try_recv() {
                if let crate::conn::Msg::Packet(b) = m {
                    if b[0] == 0x28 && i32::from_be_bytes([b[1], b[2], b[3], b[4]]) == 2002 {
                        datas.push(i32::from_be_bytes([b[13], b[14], b[15], b[16]]));
                    }
                }
            }
            assert_eq!(datas, vec![want], "{v:?}");
        }
    }
}
