//! 경험치: 구슬 엔티티 (정품 pp EntityXPOrb, S11), 줍기 (pp.d(wn) onCollideWithPlayer), 레벨 계산 (wn.u addExperience,
//! wn.a addExperienceLevel, wn.ck xpBarCap, S1F), 블록 경험치 (aim BlockOre, ajm 레드스톤 광석, 스포너), 죽을 때 (wn.b(wn) 레벨×7 최대 100).
//!
//! 몹 레인은 `spawn_xp(srv, (x, y, z), amount)` 를 부르면 된다 (eid 는 0x4000_0000 부터 따로 — entity.rs 와 겹치지 않음).
//! 구슬은 청크에 저장하지 않는다 (바닥 아이템과 같은 정품과 다른 점).

use crate::proto::Out;
use crate::server::Server;
use std::cell::RefCell;

pub struct Orb {
    pub eid: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub value: i32,
    /// pp.a xpColor(나이 틱), b xpOrbAge, c 줍기 지연, g 대상 다시 찾은 틱
    pub color: i32,
    pub age: i32,
    pub delay: i32,
    last_target: i32,
    target: Option<i32>,
    on_ground: bool,
    sent: (i32, i32, i32),
}

#[derive(Default)]
struct State {
    orbs: Vec<Orb>,
    next: i32,
    /// wn.bp xpCooldown (eid → 남은 틱)
    cooldown: std::collections::HashMap<i32, i32>,
}

thread_local! {
    static ST: RefCell<State> = RefCell::new(State { next: 0x4000_0000, ..Default::default() });
}

/// reach.rs (lm.a(in) 의 pp 거르기): 그 eid 의 구슬 자리
pub fn orb_pos(eid: i32) -> Option<(f64, f64, f64)> {
    ST.with(|st| st.borrow().orbs.iter().find(|o| o.eid == eid).map(|o| (o.x, o.y, o.z)))
}

pub fn orb_count() -> usize {
    ST.with(|s| s.borrow().orbs.len())
}
pub fn orb_total() -> i32 {
    ST.with(|s| s.borrow().orbs.iter().map(|o| o.value).sum())
}

/// pp.a(int) getXPSplit
pub fn split(v: i32) -> i32 {
    for t in [2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3] {
        if v >= t {
            return t;
        }
    }
    1
}

fn spawn_packet(o: &Orb) -> Out {
    let mut p = Out::id(0x11);
    p.varint(o.eid).i32((o.x * 32.0).floor() as i32).i32((o.y * 32.0).floor() as i32).i32((o.z * 32.0).floor() as i32).i16(o.value as i16);
    p
}

/// 구슬 하나 (pp.<init>: 속도 (rand*0.2-0.1)*2, rand*0.2*2, (rand*0.2-0.1)*2)
pub fn spawn_orb(srv: &mut Server, x: f64, y: f64, z: f64, value: i32) {
    let vx = (srv.randf() as f64 * 0.2 - 0.1) * 2.0;
    let vy = srv.randf() as f64 * 0.2 * 2.0;
    let vz = (srv.randf() as f64 * 0.2 - 0.1) * 2.0;
    let o = ST.with(|s| {
        let mut s = s.borrow_mut();
        s.next += 1;
        Orb { eid: s.next, x, y, z, vx, vy, vz, value, color: 0, age: 0, delay: 0, last_target: 0, target: None, on_ground: false, sent: (0, 0, 0) }
    });
    srv.broadcast(spawn_packet(&o));
    ST.with(|s| s.borrow_mut().orbs.push(o));
}

/// 경험치를 구슬로 나눠 뿌림 (afh.b dropXpOnBlockBreak / 몹 죽음 / 화로 결과 꺼내기). 몹 레인이 부르는 함수
pub fn spawn_xp(srv: &mut Server, pos: (f64, f64, f64), amount: i32) {
    spawn_xp_at(srv, pos.0, pos.1, pos.2, amount);
}

pub fn spawn_xp_at(srv: &mut Server, x: f64, y: f64, z: f64, mut amount: i32) {
    while amount > 0 {
        let v = split(amount);
        amount -= v;
        spawn_orb(srv, x, y, z, v);
    }
}

/// wn.ck() xpBarCap
pub fn bar_cap(level: i32) -> i32 {
    if level >= 30 {
        112 + (level - 30) * 9
    } else if level >= 15 {
        37 + (level - 15) * 5
    } else {
        7 + level * 2
    }
}

/// wn.u(int) addExperience (점수 추가는 없음)
pub fn add_xp(srv: &mut Server, i: usize, amount: i32) {
    {
        let p = &mut srv.players[i];
        let amount = amount.min(i32::MAX - p.xp_total);
        p.xp_bar += amount as f32 / bar_cap(p.xp_level) as f32;
        p.xp_total += amount;
    }
    while srv.players[i].xp_bar >= 1.0 {
        let cap = bar_cap(srv.players[i].xp_level) as f32;
        srv.players[i].xp_bar = (srv.players[i].xp_bar - 1.0) * cap;
        add_levels(srv, i, 1);
        let cap = bar_cap(srv.players[i].xp_level) as f32;
        srv.players[i].xp_bar /= cap;
    }
    srv.send_xp(i);
}

/// wn.a(int) addExperienceLevel (5 레벨마다 소리)
pub fn add_levels(srv: &mut Server, i: usize, n: i32) {
    let p = &mut srv.players[i];
    p.xp_level += n;
    if p.xp_level < 0 {
        p.xp_level = 0;
        p.xp_bar = 0.0;
        p.xp_total = 0;
    }
    if n > 0 && p.xp_level % 5 == 0 {
        let vol = if p.xp_level > 30 { 1.0 } else { p.xp_level as f32 / 30.0 };
        let mut s = Out::id(0x29);
        s.string("random.levelup").i32((p.x * 8.0) as i32).i32((p.y * 8.0) as i32).i32((p.z * 8.0) as i32).f32(vol * 0.75).u8(63);
        srv.broadcast(s);
    }
}

/// wn.b(int) removeExperienceLevel (인챈트) + 새 XpSeed
pub fn remove_levels(srv: &mut Server, i: usize, n: i32) {
    let seed = srv.rand() as i32;
    let p = &mut srv.players[i];
    p.xp_level -= n;
    if p.xp_level < 0 {
        p.xp_level = 0;
        p.xp_bar = 0.0;
        p.xp_total = 0;
    }
    p.extra.set("XpSeed", crate::nbt::Tag::Int(seed));
    srv.send_xp(i);
}

/// 부순 블록 경험치 (aim.a(adm, cj, alz, float, int) dropBlockAsItemWithChance 의 경험치 부분). 비단 손길이면 없음
pub fn on_block_broken(srv: &mut Server, x: i32, y: i32, z: i32, state: u16, held: Option<&crate::proto::Item>) {
    if crate::enchant::level(held, crate::enchant::SILK_TOUCH) > 0 {
        return;
    }
    let r = |srv: &mut Server, n: u64| (srv.rand() % n) as i32;
    let amount = match state >> 4 {
        16 => r(srv, 3),
        56 | 129 => 3 + r(srv, 5),
        21 | 153 => 2 + r(srv, 4),
        73 | 74 => 1 + r(srv, 5),
        52 => 15 + r(srv, 15) + r(srv, 15),
        _ => 0,
    };
    if amount > 0 && srv.level.rule_bool("doTileDrops") {
        spawn_xp_at(srv, x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, amount);
    }
}

/// 죽을 때 (pr.aZ onDeathUpdate → wn.b(wn) getExperiencePoints): 레벨×7 최대 100, keepInventory 면 0
pub fn on_death(srv: &mut Server, i: usize) {
    if srv.level.rule_bool("keepInventory") || srv.players[i].spectator() {
        return;
    }
    let n = (srv.players[i].xp_level * 7).min(100);
    let (x, y, z) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
    spawn_xp_at(srv, x, y, z, n);
}

pub fn send_all_to(srv: &Server, i: usize) {
    ST.with(|s| {
        for o in &s.borrow().orbs {
            srv.players[i].conn.send(spawn_packet(o));
        }
    });
}

fn solid(srv: &Server, x: f64, y: f64, z: f64) -> bool {
    let r = crate::block::row(srv.world.get(x.floor() as i32, y.floor() as i32, z.floor() as i32) >> 4);
    r.blocks_move && !r.liquid
}

/// pp.t_() onUpdate + 줍기
pub fn tick(srv: &mut Server) {
    let mut orbs = ST.with(|s| std::mem::take(&mut s.borrow_mut().orbs));
    ST.with(|s| {
        let mut s = s.borrow_mut();
        for v in s.cooldown.values_mut() {
            if *v > 0 {
                *v -= 1;
            }
        }
    });
    let mut gone = Vec::new();
    let mut pkts = Vec::new();
    for o in orbs.iter_mut() {
        if o.delay > 0 {
            o.delay -= 1;
        }
        o.vy -= 0.03;
        let feet = srv.world.get(o.x.floor() as i32, o.y.floor() as i32, o.z.floor() as i32) >> 4;
        if matches!(feet, 10 | 11) {
            o.vy = 0.2;
            o.vx = (srv.randf() - srv.randf()) as f64 * 0.2;
            o.vz = (srv.randf() - srv.randf()) as f64 * 0.2;
        }
        // 막혔으면 밀어냄 (pk.j pushOutOfBlocks 간단판)
        if solid(srv, o.x, o.y + 0.125, o.z) {
            o.y = o.y.floor() + 1.0;
        }
        // 가까운 플레이어 쪽으로 (8칸, 20틱마다 다시 찾음)
        if o.last_target < o.color - 20 + (o.eid % 100) {
            let t = o.target.and_then(|e| srv.players.iter().find(|p| p.eid == e)).filter(|p| dist2(p, o) <= 64.0);
            if t.is_none() {
                o.target = srv.players.iter().filter(|p| p.joined && !p.dead && !p.spectator()).filter(|p| dist2(p, o) <= 64.0).min_by(|a, b| dist2(a, o).total_cmp(&dist2(b, o))).map(|p| p.eid);
            }
            o.last_target = o.color;
        }
        if let Some(p) = o.target.and_then(|e| srv.players.iter().find(|p| p.eid == e)) {
            if p.spectator() {
                o.target = None;
            } else {
                let dx = (p.x - o.x) / 8.0;
                let dy = (p.y + 1.62 - o.y) / 8.0;
                let dz = (p.z - o.z) / 8.0;
                let d = (dx * dx + dy * dy + dz * dz).sqrt();
                let mut f = 1.0 - d;
                if f > 0.0 {
                    f *= f;
                    o.vx += dx / d * f * 0.1;
                    o.vy += dy / d * f * 0.1;
                    o.vz += dz / d * f * 0.1;
                }
            }
        }
        // pk.d 이동 (칸 단위 축별 충돌, 상자 0.5)
        let ny = o.y + o.vy;
        if solid(srv, o.x, ny, o.z) {
            if o.vy < 0.0 {
                o.y = ny.floor() + 1.0;
                o.on_ground = true;
            }
            o.vy = 0.0;
        } else {
            o.y = ny;
            o.on_ground = solid(srv, o.x, o.y - 0.01, o.z);
        }
        if !solid(srv, o.x + o.vx, o.y + 0.1, o.z) {
            o.x += o.vx;
        } else {
            o.vx = 0.0;
        }
        if !solid(srv, o.x, o.y + 0.1, o.z + o.vz) {
            o.z += o.vz;
        } else {
            o.vz = 0.0;
        }
        let mut f = 0.98;
        if o.on_ground {
            let b = srv.world.get(o.x.floor() as i32, (o.y - 1.0).floor() as i32, o.z.floor() as i32) >> 4;
            f = match b {
                79 | 174 => 0.98,
                165 => 0.8,
                _ => 0.6,
            } * 0.98;
        }
        o.vx *= f;
        o.vy *= 0.98;
        o.vz *= f;
        if o.on_ground {
            o.vy *= -0.9;
        }
        o.color += 1;
        o.age += 1;
        if o.age >= 6000 || o.y < -64.0 {
            gone.push(o.eid);
            continue;
        }
        // 줍기: 플레이어 상자 +(1, 0.5, 1) 와 구슬 상자(0.5) 가 겹치고, 지연 0·플레이어 xpCooldown 0
        if o.delay == 0 {
            let who = srv.players.iter().position(|p| {
                p.joined && !p.dead && !p.spectator() && {
                    let q = p.bb().grow(1.0, 0.5, 1.0);
                    o.x + 0.25 > q.min.x && o.x - 0.25 < q.max.x && o.y + 0.5 > q.min.y && o.y < q.max.y && o.z + 0.25 > q.min.z && o.z - 0.25 < q.max.z
                }
            });
            if let Some(i) = who {
                let eid = srv.players[i].eid;
                let cd = ST.with(|s| s.borrow().cooldown.get(&eid).copied().unwrap_or(0));
                if cd == 0 {
                    ST.with(|s| s.borrow_mut().cooldown.insert(eid, 2));
                    let mut c = Out::id(0x0D);
                    c.varint(o.eid).varint(eid);
                    pkts.push(c);
                    let pitch = 0.5 * ((srv.randf() - srv.randf()) * 0.7 + 1.8);
                    let mut s = Out::id(0x29);
                    s.string("random.orb").i32((o.x * 8.0) as i32).i32((o.y * 8.0) as i32).i32((o.z * 8.0) as i32).f32(0.1).u8((pitch * 63.0).clamp(0.0, 255.0) as u8);
                    pkts.push(s);
                    add_xp(srv, i, o.value);
                    gone.push(o.eid);
                    continue;
                }
            }
        }
        let pos = ((o.x * 32.0).floor() as i32, (o.y * 32.0).floor() as i32, (o.z * 32.0).floor() as i32);
        if pos != o.sent {
            o.sent = pos;
            let mut t = Out::id(0x18);
            t.varint(o.eid).i32(pos.0).i32(pos.1).i32(pos.2).i8(0).i8(0).bool(o.on_ground);
            pkts.push(t);
        }
    }
    for p in pkts {
        srv.broadcast(p);
    }
    if !gone.is_empty() {
        orbs.retain(|o| !gone.contains(&o.eid));
        let mut d = Out::id(0x13);
        d.varint(gone.len() as i32);
        for g in &gone {
            d.varint(*g);
        }
        srv.broadcast(d);
    }
    ST.with(|s| {
        let mut s = s.borrow_mut();
        let later = std::mem::take(&mut s.orbs);
        orbs.extend(later);
        s.orbs = orbs;
    });
}

fn dist2(p: &crate::player::Player, o: &Orb) -> f64 {
    (p.x - o.x).powi(2) + (p.y + 1.62 - o.y).powi(2) + (p.z - o.z).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn levels() {
        assert_eq!(split(10), 7);
        assert_eq!(split(2), 1);
        assert_eq!(split(3000), 2477);
        assert_eq!((bar_cap(0), bar_cap(15), bar_cap(30)), (7, 37, 112));
    }
}

/// 차원 바꿔 끼우기 (dim.rs): 구슬은 세계마다 따로 (eid 번호·쿨다운은 공용)
#[derive(Default)]
pub struct Stash(Vec<Orb>);
pub fn swap_dim(s: &mut Stash) {
    ST.with(|st| std::mem::swap(&mut st.borrow_mut().orbs, &mut s.0));
}
