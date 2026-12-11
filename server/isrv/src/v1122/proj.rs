//! ---- isrv12b ---- 1.12.2 몹 투사체: 셜커 탄 aer · 라마 침 aeo · 소환사 송곳니 aej (정품 1.12.2 서버 대조).
//! 차원마다 따로 (`dim.rs Here.proj12`), 저장하지 않는다 (정품은 청크에 ShulkerBullet·LlamaSpit·EvocationFangs — 다른 점).
//! 추적 (ol EntityTracker): 탄 80칸·3틱·속도, 침 64·10·속도 없음, 송곳니 160·2·속도 없음.
//! 생성 패킷 (os.c): 탄 S0E 67 (data 0 + 속도), 침 68, 송곳니 79 — isrv 1.8.9 꼴 S0E 는 속도를 실으려 data 1, 와이어가 0 으로.

use crate::mob::phys::{Aabb, DVec3};
use crate::mob::rand::JRand;
use crate::proto::Out;
use crate::server::Server;
use std::collections::HashSet;

static NEXT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(320_000_000);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    /// aer: 목표·방향(fa 번호)·남은 걸음(d)·목표 속도(e f g)
    Bullet { target: i32, dir: Option<u8>, steps: i32, t: (f64, f64, f64) },
    Spit,
    /// aej: 늦춤(a)·보냈음(b)·남은 생애(c 22)
    Fangs { warmup: i32, sent: bool, life: i32 },
}

#[derive(Clone, Debug)]
pub struct Proj {
    pub eid: i32,
    pub what: What,
    pub owner: Option<i32>,
    pub pos: DVec3,
    pub vel: DVec3,
    pub yaw: f32,
    pub pitch: f32,
    rng: JRand,
    life: i32,
    pub dead: bool,
    watchers: HashSet<i32>,
}

impl Proj {
    fn half(&self) -> (f64, f64) {
        match self.what {
            What::Bullet { .. } => (0.3125 / 2.0, 0.3125),
            What::Spit => (0.125, 0.25),
            What::Fangs { .. } => (0.25, 0.8),
        }
    }
    pub fn bb(&self) -> Aabb {
        let (r, h) = self.half();
        Aabb::new(self.pos.x - r, self.pos.y, self.pos.z - r, self.pos.x + r, self.pos.y + h, self.pos.z + r)
    }
    fn obj_type(&self) -> u8 {
        match self.what {
            What::Bullet { .. } => 67,
            What::Spit => 68,
            What::Fangs { .. } => 79,
        }
    }
    /// (거리, 주기, 속도 보냄)
    fn track(&self) -> (f64, i32, bool) {
        match self.what {
            What::Bullet { .. } => (80.0, 3, true),
            What::Spit => (64.0, 10, false),
            What::Fangs { .. } => (160.0, 2, false),
        }
    }
}

fn new(srv: &mut Server, what: What, owner: Option<i32>, pos: DVec3, seed: i64) -> Proj {
    let _ = srv;
    Proj { eid: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed), what, owner, pos, vel: DVec3::ZERO, yaw: 0.0, pitch: 0.0, rng: JRand::new(seed), life: 0, dead: false, watchers: HashSet::new() }
}

fn ent_pos(srv: &Server, eid: i32) -> Option<(DVec3, f32, bool)> {
    if let Some(p) = srv.players.iter().find(|p| p.eid == eid && p.joined && !p.dead) {
        return Some((DVec3::new(p.x, p.y, p.z), 1.8, p.spectator()));
    }
    srv.mobs.list.iter().find(|m| m.eid == eid && m.alive()).map(|m| (m.b.pos, m.b.height, false))
}

fn air(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    srv.world.get(x, y, z) >> 4 == 0
}

/// aer(world, 셜커, 대상, 축): 셜커 칸 가운데 + 0.5 에서, 방향 위(fa.b), a(축) 으로 첫 걸음
pub fn bullet(srv: &mut Server, by: i32, target: i32, axis: u8) {
    let Some(m) = srv.mobs.list.iter().find(|m| m.eid == by) else { return };
    let p = DVec3::new(m.b.pos.x.floor() + 0.5, m.b.pos.y.floor() + 0.5, m.b.pos.z.floor() + 0.5);
    let seed = srv.mobs.rng().next_long();
    let mut b = new(srv, What::Bullet { target, dir: Some(1), steps: 0, t: (0.0, 0.0, 0.0) }, Some(by), p, seed);
    choose(srv, &mut b, Some(axis));
    srv.dims.here.proj12.push(b);
}

/// aeo(world, 라마) + aas.e(vp): 라마 앞 (너비+1)×0.5, 눈 −0.1 에서 대상 쪽 c(dx, dy + 수평×0.2, dz, 1.5, 10)
pub fn spit(srv: &mut Server, by: i32, target: i32) {
    let Some(m) = srv.mobs.list.iter().find(|m| m.eid == by) else { return };
    let (yaw, w, eye) = (m.body_yaw, m.b.width, m.eye_height());
    let r = yaw * std::f32::consts::PI / 180.0;
    let p = DVec3::new(
        m.b.pos.x - (w + 1.0) as f64 * 0.5 * crate::mob::phys::mc_sin(r) as f64,
        m.b.pos.y + eye as f64 - 0.1f32 as f64,
        m.b.pos.z + (w + 1.0) as f64 * 0.5 * crate::mob::phys::mc_cos(r) as f64,
    );
    let mpos = m.b.pos;
    let Some((tp, th, _)) = ent_pos(srv, target) else { return };
    let seed = srv.mobs.rng().next_long();
    let mut s = new(srv, What::Spit, Some(by), p, seed);
    let dx = tp.x - mpos.x;
    let dy = tp.y + (th / 3.0) as f64 - s.pos.y;
    let dz = tp.z - mpos.z;
    let f = ((dx * dx + dz * dz).sqrt() as f32) * 0.2;
    shoot(&mut s, dx, dy + f as f64, dz, 1.5, 10.0);
    crate::mob::sound(srv, "entity.llama.spit", mpos.x, mpos.y, mpos.z, 1.0, 1.0 + (s.rng.next_float() - s.rng.next_float()) * 0.2);
    // aas.bK: 막 뱉음 (aas.c 가 한 번 끊김)
    if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == by) {
        if let crate::mob::Extra::Animal(a) = &mut m.x {
            a.m12.spat = true;
        }
    }
    srv.dims.here.proj12.push(s);
}

/// aeo.c(x, y, z, 힘, 흩어짐)
fn shoot(s: &mut Proj, x: f64, y: f64, z: f64, v: f32, inacc: f32) {
    let f = ((x * x + y * y + z * z) as f32).sqrt() as f64;
    let (mut x, mut y, mut z) = (x / f, y / f, z / f);
    x += s.rng.next_gaussian() * 0.0075f32 as f64 * inacc as f64;
    y += s.rng.next_gaussian() * 0.0075f32 as f64 * inacc as f64;
    z += s.rng.next_gaussian() * 0.0075f32 as f64 * inacc as f64;
    s.vel = DVec3::new(x * v as f64, y * v as f64, z * v as f64);
    let h = ((x * x + z * z) as f32).sqrt();
    s.yaw = (x.atan2(z) * 180.0 / std::f64::consts::PI) as f32;
    s.pitch = (y.atan2(h as f64) * 180.0 / std::f64::consts::PI) as f32;
}

/// aej(world, x, y, z, 각, 늦춤, 소환사)
pub fn fangs(srv: &mut Server, by: i32, x: f64, y: f64, z: f64, yaw: f32, warmup: i32) {
    let seed = srv.mobs.rng().next_long();
    let mut f = new(srv, What::Fangs { warmup, sent: false, life: 22 }, Some(by), DVec3::new(x, y, z), seed);
    f.yaw = yaw * (180.0 / std::f32::consts::PI);
    srv.dims.here.proj12.push(f);
}

/// `/summon shulker_bullet` (주인·대상 없는 셜커 탄)
pub fn summon_bullet(srv: &mut Server, x: f64, y: f64, z: f64) {
    let seed = srv.mobs.rng().next_long();
    let b = new(srv, What::Bullet { target: 0, dir: None, steps: 0, t: (0.0, 0.0, 0.0) }, None, DVec3::new(x, y, z), seed);
    srv.dims.here.proj12.push(b);
}

/// `/summon llama_spit` (주인 없는 라마 침)
pub fn summon_spit(srv: &mut Server, x: f64, y: f64, z: f64) {
    let seed = srv.mobs.rng().next_long();
    let s = new(srv, What::Spit, None, DVec3::new(x, y, z), seed);
    srv.dims.here.proj12.push(s);
}

/// aer.a(fa.a 축): 다음 방향·목표 속도 (축 = 지난 방향의 축 — 그 축으로는 안 꺾음)
fn choose(srv: &Server, b: &mut Proj, axis: Option<u8>) {
    let What::Bullet { target, .. } = b.what else { return };
    let (tgt, half) = match ent_pos(srv, target) {
        Some((p, h, _)) => (((p.x).floor() as i32, (p.y + h as f64 * 0.5).floor() as i32, (p.z).floor() as i32), h as f64 * 0.5),
        None => (((b.pos.x).floor() as i32, (b.pos.y).floor() as i32 - 1, (b.pos.z).floor() as i32), 0.5),
    };
    let (mut tx, mut ty, mut tz) = (tgt.0 as f64 + 0.5, tgt.1 as f64 + half, tgt.2 as f64 + 0.5);
    let mut dir: Option<u8> = None;
    let here = (b.pos.x.floor() as i32, b.pos.y.floor() as i32, b.pos.z.floor() as i32);
    let dsq = {
        let (x, y, z) = (tgt.0 as f64 + 0.5 - b.pos.x, tgt.1 as f64 + 0.5 - b.pos.y, tgt.2 as f64 + 0.5 - b.pos.z);
        x * x + y * y + z * z
    };
    if dsq >= 4.0 {
        let mut c: Vec<u8> = Vec::new();
        // 축 0 X · 1 Y · 2 Z (fa.a.a/b/c)
        if axis != Some(0) {
            if here.0 < tgt.0 && air(srv, here.0 + 1, here.1, here.2) {
                c.push(5);
            } else if here.0 > tgt.0 && air(srv, here.0 - 1, here.1, here.2) {
                c.push(4);
            }
        }
        if axis != Some(1) {
            if here.1 < tgt.1 && air(srv, here.0, here.1 + 1, here.2) {
                c.push(1);
            } else if here.1 > tgt.1 && air(srv, here.0, here.1 - 1, here.2) {
                c.push(0);
            }
        }
        if axis != Some(2) {
            if here.2 < tgt.2 && air(srv, here.0, here.1, here.2 + 1) {
                c.push(3);
            } else if here.2 > tgt.2 && air(srv, here.0, here.1, here.2 - 1) {
                c.push(2);
            }
        }
        // fa.a(Random): 6 방향 중 하나
        let mut d = b.rng.next_int_n(6) as u8;
        if c.is_empty() {
            let mut k = 5;
            while k > 0 && !{
                let v = face_vec(d);
                air(srv, here.0 + v.0, here.1 + v.1, here.2 + v.2)
            } {
                d = b.rng.next_int_n(6) as u8;
                k -= 1;
            }
        } else {
            d = c[b.rng.next_int_n(c.len() as i32) as usize];
        }
        let v = face_vec(d);
        tx = b.pos.x + v.0 as f64;
        ty = b.pos.y + v.1 as f64;
        tz = b.pos.z + v.2 as f64;
        dir = Some(d);
    }
    let (dx, dy, dz) = (tx - b.pos.x, ty - b.pos.y, tz - b.pos.z);
    let len = ((dx * dx + dy * dy + dz * dz) as f32).sqrt() as f64;
    let t = if len == 0.0 { (0.0, 0.0, 0.0) } else { (dx / len * 0.15, dy / len * 0.15, dz / len * 0.15) };
    let steps = 10 + b.rng.next_int_n(5) * 10;
    b.what = What::Bullet { target, dir, steps, t };
}

fn face_vec(f: u8) -> (i32, i32, i32) {
    match f {
        0 => (0, -1, 0),
        1 => (0, 1, 0),
        2 => (0, 0, -1),
        3 => (0, 0, 1),
        4 => (-1, 0, 0),
        _ => (1, 0, 0),
    }
}

fn axis_of(f: u8) -> u8 {
    match f {
        0 | 1 => 1,
        2 | 3 => 2,
        _ => 0,
    }
}

pub fn tick(srv: &mut Server) {
    if srv.dims.here.proj12.is_empty() {
        return;
    }
    let mut list = std::mem::take(&mut srv.dims.here.proj12);
    for p in list.iter_mut() {
        step(srv, p);
        if !p.dead {
            track(srv, p);
        }
    }
    for p in list.iter().filter(|p| p.dead) {
        let mut d = Out::id(0x13);
        d.varint(1).varint(p.eid);
        for pl in &srv.players {
            if p.watchers.contains(&pl.eid) {
                pl.conn.send_raw(d.0.clone());
            }
        }
    }
    list.retain(|p| !p.dead);
    list.append(&mut srv.dims.here.proj12);
    srv.dims.here.proj12 = list;
}

#[derive(Clone, Copy)]
enum Hit {
    Player(usize),
    Mob(i32),
    Block,
}

/// 앞쪽 광선 (aeq.a(엔티티, 블록, 엔티티, 무시할 것) · aeo.a(bhe,bhe)): 블록 먼저 자른 선분에, 상자+이동+1 과 겹치는 것 중 0.3 넓힌 상자 교점이 가장 가까운 것
fn ray(srv: &Server, p: &Proj) -> Option<Hit> {
    let from = (p.pos.x, p.pos.y, p.pos.z);
    let mut to = (p.pos.x + p.vel.x, p.pos.y + p.vel.y, p.pos.z + p.vel.z);
    let block = crate::bow::ray_blocks_as(srv, from, to, true);
    if let Some((_, q)) = block {
        to = q;
    }
    let bb = p.bb().expand_towards(p.vel.x, p.vel.y, p.vel.z).grow(1.0, 1.0, 1.0);
    let mut best: Option<(Hit, f64)> = None;
    let mut consider = |h: Hit, eid: i32, b: Aabb| {
        if !b.intersects(&bb) || Some(eid) == p.owner {
            return;
        }
        let g = b.grow(0.3, 0.3, 0.3);
        if let Some(q) = crate::bow::aabb_clip((g.min.x, g.min.y, g.min.z, g.max.x, g.max.y, g.max.z), from, to) {
            let d = ((q.0 - from.0).powi(2) + (q.1 - from.1).powi(2) + (q.2 - from.2).powi(2)).sqrt();
            if best.as_ref().is_none_or(|(_, bd)| d < *bd || *bd == 0.0) {
                best = Some((h, d));
            }
        }
    };
    for (k, pl) in srv.players.iter().enumerate() {
        if pl.joined && !pl.dead && !pl.spectator() {
            consider(Hit::Player(k), pl.eid, pl.bb());
        }
    }
    for m in srv.mobs.list.iter().filter(|m| !m.removed && m.alive()) {
        consider(Hit::Mob(m.eid), m.eid, m.b.bb);
    }
    best.map(|b| b.0).or(block.map(|_| Hit::Block))
}

fn step(srv: &mut Server, p: &mut Proj) {
    p.life += 1;
    let loaded = srv.world.chunks.contains_key(&((p.pos.x.floor() as i32) >> 4, (p.pos.z.floor() as i32) >> 4));
    if !loaded || p.pos.y < -64.0 {
        p.dead = true;
        return;
    }
    match p.what {
        What::Bullet { target, dir, mut steps, t } => {
            // aer.B_: 평화로움이면 사라짐
            if srv.level.difficulty() == 0 {
                p.dead = true;
                return;
            }
            let alive = ent_pos(srv, target).is_some_and(|x| !x.2);
            if !alive {
                // 목표가 없으면 떨어짐 (aj() 물 밖이면 −0.04)
                p.vel.y -= 0.04;
            } else {
                let c = |v: f64| (v * 1.025).clamp(-1.0, 1.0);
                let nt = (c(t.0), c(t.1), c(t.2));
                p.vel.x += (nt.0 - p.vel.x) * 0.2;
                p.vel.y += (nt.1 - p.vel.y) * 0.2;
                p.vel.z += (nt.2 - p.vel.z) * 0.2;
                p.what = What::Bullet { target, dir, steps, t: nt };
            }
            if let Some(h) = ray(srv, p) {
                bullet_hit(srv, p, h);
                if p.dead {
                    return;
                }
            }
            p.pos = DVec3::new(p.pos.x + p.vel.x, p.pos.y + p.vel.y, p.pos.z + p.vel.z);
            if alive {
                if steps > 0 {
                    steps -= 1;
                    if let What::Bullet { steps: s, .. } = &mut p.what {
                        *s = steps;
                    }
                    if steps == 0 {
                        choose(srv, p, dir.map(axis_of));
                    }
                }
                if let What::Bullet { dir: Some(d), .. } = p.what {
                    let here = (p.pos.x.floor() as i32, p.pos.y.floor() as i32, p.pos.z.floor() as i32);
                    let v = face_vec(d);
                    let a = axis_of(d);
                    if !air(srv, here.0 + v.0, here.1 + v.1, here.2 + v.2) {
                        choose(srv, p, Some(a));
                    } else if let Some((tp, _, _)) = ent_pos(srv, target) {
                        let tb = (tp.x.floor() as i32, tp.y.floor() as i32, tp.z.floor() as i32);
                        if a == 0 && here.0 == tb.0 || a == 2 && here.2 == tb.2 || a == 1 && here.1 == tb.1 {
                            choose(srv, p, Some(a));
                        }
                    }
                }
            }
        }
        What::Spit => {
            if let Some(h) = ray(srv, p) {
                spit_hit(srv, p, h);
                if p.dead {
                    return;
                }
            }
            p.pos = DVec3::new(p.pos.x + p.vel.x, p.pos.y + p.vel.y, p.pos.z + p.vel.z);
            // aeo.B_: 상자가 모두 공기가 아니면 사라짐 · 물이면 사라짐, 아니면 ×0.99 · 중력 0.06
            let bb = p.bb();
            let mut all_air = true;
            for x in bb.min.x.floor() as i32..=bb.max.x.floor() as i32 {
                for y in bb.min.y.floor() as i32..=bb.max.y.floor() as i32 {
                    for z in bb.min.z.floor() as i32..=bb.max.z.floor() as i32 {
                        if !air(srv, x, y, z) {
                            all_air = false;
                        }
                    }
                }
            }
            if !all_air {
                p.dead = true;
                return;
            }
            let f = 0.99f32 as f64;
            p.vel = DVec3::new(p.vel.x * f, p.vel.y * f - 0.06f32 as f64, p.vel.z * f);
        }
        What::Fangs { mut warmup, mut sent, mut life } => {
            warmup -= 1;
            if warmup < 0 {
                if warmup == -8 {
                    fangs_bite(srv, p);
                }
                if !sent {
                    // amu.a(this, 4): S1A 상태 4 (클라 깨무는 그림)
                    let mut o = Out::id(0x1A);
                    o.i32(p.eid).i8(4);
                    for pl in &srv.players {
                        if p.watchers.contains(&pl.eid) {
                            pl.conn.send_raw(o.0.clone());
                        }
                    }
                    sent = true;
                }
                life -= 1;
                if life < 0 {
                    p.dead = true;
                }
            }
            p.what = What::Fangs { warmup, sent, life };
        }
    }
}

fn mob_name(srv: &Server, eid: Option<i32>) -> String {
    eid.and_then(|e| srv.mobs.list.iter().find(|m| m.eid == e)).map(|m| m.kind.lang()).unwrap_or_else(|| "entity.generic.name".into())
}

/// 플레이어 맞히기 (피해 → 넉백 → S12). 갑옷 = armor
fn hit_player(srv: &mut Server, k: usize, p: &Proj, dmg: f32, kind: &str, armor: bool) -> bool {
    let name = srv.players[k].name.clone();
    let by = mob_name(srv, p.owner);
    let json = format!("{{\"translate\":\"death.attack.{kind}\",\"with\":[\"{name}\",{{\"translate\":\"{by}\"}}]}}");
    let prev = srv.players[k].vel;
    crate::v1122::shield::set(crate::v1122::shield::Src { x: p.pos.x, y: p.pos.y, z: p.pos.z, attacker: p.owner.map(crate::v1122::shield::Attacker::Mob).unwrap_or(crate::v1122::shield::Attacker::None), projectile: true });
    let res = crate::tick::hurt_ex(srv, k, dmg, &json, armor);
    if let Some(true) = res {
        let pl = &srv.players[k];
        let (dx, dz) = (p.pos.x - pl.x, p.pos.z - pl.z);
        let mut r = JRand::new(p.eid as i64 ^ srv.tick as i64);
        let kb = crate::v1122::combat::player_hurt_knockback(srv, k, prev, dx, dz, &mut || r.next_double());
        srv.players[k].vel = kb;
        let c = |x: f64| (x.clamp(-3.9, 3.9) * 8000.0) as i16;
        let mut o = Out::id(0x12);
        o.varint(srv.players[k].eid).i16(c(kb.x)).i16(c(kb.y)).i16(c(kb.z));
        srv.players[k].conn.send(o);
    }
    res.is_some()
}

fn owner_kind(srv: &Server, p: &Proj) -> Option<crate::mob::Kind> {
    p.owner.and_then(|o| srv.mobs.list.iter().find(|m| m.eid == o)).map(|m| m.kind)
}

/// aer.a(bhc): 엔티티면 ur.a(탄, 셜커).b() (투사체 "mob") 4 + 공중부양(25) 200, 블록이면 소리 entity.shulker_bullet.hit
fn bullet_hit(srv: &mut Server, p: &mut Proj, h: Hit) {
    match h {
        Hit::Block => crate::mob::sound(srv, "entity.shulker_bullet.hit", p.pos.x, p.pos.y, p.pos.z, 1.0, 1.0),
        Hit::Player(k) => {
            let eid = srv.players[k].eid;
            if hit_player(srv, k, p, 4.0, "mob", true) {
                crate::mob::m12::give_effect(srv, eid, 25, 200, 0);
            }
        }
        Hit::Mob(e) => {
            let src = crate::mob::living::Source::Arrow { shooter: p.owner, player: false, kind: owner_kind(srv, p) };
            if crate::mob::living::hurt_mob(srv, e, 4.0, src, Some(p.pos), None) {
                crate::mob::m12::give_effect(srv, e, 25, 200, 0);
            }
        }
    }
    p.dead = true;
}

/// aeo.a(bhc): 엔티티면 ur.a(침, 라마).b() 1.0
fn spit_hit(srv: &mut Server, p: &mut Proj, h: Hit) {
    match h {
        Hit::Block => {}
        Hit::Player(k) => {
            hit_player(srv, k, p, 1.0, "mob", true);
        }
        Hit::Mob(e) => {
            let src = crate::mob::living::Source::Arrow { shooter: p.owner, player: false, kind: owner_kind(srv, p) };
            crate::mob::living::hurt_mob(srv, e, 1.0, src, Some(p.pos), None);
        }
    }
    p.dead = true;
}

/// aej.c(vp): 상자 (0.2, 0, 0.2) 넓힌 곳의 살아 있는 것 — 무적·주인 제외, 주인이 있으면 같은 편(r)이면 안 물림, 6 간접 마법 (주인 없으면 ur.o magic)
fn fangs_bite(srv: &mut Server, p: &Proj) {
    let bb = p.bb().grow(0.2, 0.0, 0.2);
    let owner_illager = owner_kind(srv, p).is_some_and(|k| k.illager());
    let players: Vec<usize> = srv.players.iter().enumerate().filter(|(_, pl)| pl.joined && !pl.dead && !pl.creative() && !pl.spectator() && pl.bb().intersects(&bb)).map(|(k, _)| k).collect();
    for k in players {
        hit_player(srv, k, p, 6.0, "indirectMagic", false);
    }
    let mobs: Vec<(i32, crate::mob::Kind)> = srv.mobs.list.iter().filter(|m| m.alive() && Some(m.eid) != p.owner && m.b.bb.intersects(&bb)).map(|m| (m.eid, m.kind)).collect();
    for (e, kind) in mobs {
        // acx.r: 습격자·자기 벡스는 같은 편
        if owner_illager && (kind.illager() || kind == crate::mob::Kind::Vex) {
            continue;
        }
        let src = match p.owner {
            Some(by) => crate::mob::living::Source::Magic { by },
            None => crate::mob::living::Source::PotionMagic,
        };
        crate::mob::living::hurt_mob(srv, e, 6.0, src, Some(p.pos), None);
    }
}

fn spawn_packet(p: &Proj) -> Out {
    let mut o = Out::id(0x0E);
    let ang = |v: f32| (v * 256.0 / 360.0) as i32 as i8;
    o.varint(p.eid).u8(p.obj_type());
    o.i32((p.pos.x * 32.0).floor() as i32).i32((p.pos.y * 32.0).floor() as i32).i32((p.pos.z * 32.0).floor() as i32).i8(ang(p.pitch)).i8(ang(p.yaw));
    // data 1 = 속도 실음 (와이어가 1.12 에선 0 으로)
    o.i32(1);
    let c = |v: f64| (v.clamp(-3.9, 3.9) * 8000.0) as i16;
    o.i16(c(p.vel.x)).i16(c(p.vel.y)).i16(c(p.vel.z));
    o
}

fn track(srv: &Server, p: &mut Proj) {
    let (range, every, vel) = p.track();
    let (cx, cz) = ((p.pos.x.floor() as i32) >> 4, (p.pos.z.floor() as i32) >> 4);
    let ang = |v: f32| (v * 256.0 / 360.0) as i32 as i8;
    let mut tp = Out::id(0x18);
    tp.varint(p.eid).i32((p.pos.x * 32.0).floor() as i32).i32((p.pos.y * 32.0).floor() as i32).i32((p.pos.z * 32.0).floor() as i32).i8(ang(p.yaw)).i8(ang(p.pitch)).bool(false);
    let c = |v: f64| (v.clamp(-3.9, 3.9) * 8000.0) as i16;
    let mut sv = Out::id(0x12);
    sv.varint(p.eid).i16(c(p.vel.x)).i16(c(p.vel.y)).i16(c(p.vel.z));
    for pl in &srv.players {
        let r = range.min((pl.view * 16 - 16).max(16) as f64);
        let near = pl.joined && (pl.x - p.pos.x).abs() <= r && (pl.z - p.pos.z).abs() <= r && pl.sent.contains(&(cx, cz));
        if near && p.watchers.insert(pl.eid) {
            pl.conn.send(spawn_packet(p));
        } else if near && p.life % every == 0 {
            pl.conn.send_raw(tp.0.clone());
            if vel {
                pl.conn.send_raw(sv.0.clone());
            }
        } else if !near && p.watchers.remove(&pl.eid) {
            let mut d = Out::id(0x13);
            d.varint(1).varint(p.eid);
            pl.conn.send(d);
        }
    }
}

/// 이 차원 투사체 수 (시험)
pub fn count(srv: &Server) -> usize {
    srv.dims.here.proj12.len()
}
