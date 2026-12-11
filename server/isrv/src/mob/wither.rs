//! 위더 (uk EntityWither, 몹 번호 64) 와 위더 해골 (xd EntityWitherSkull, 66) — rs-boss 레인.
//!
//! 정품 대조:
//! - 크기 0.9×3.5, 속성 체력 300·속도 0.6·따라가기 40 (`uk.aX`), 경험치 50, 불 면역, 낙하 피해 없음,
//!   갑옷 4 (`uk.br()`), 물약 효과 면역 (`uk.c(pf)` 빈 메서드).
//! - 소환 `ajm BlockSkull.a(adm,cj,alo)` + `amd` 패턴: 소울샌드 T (가운데 아래 1 + 가로 3) 위에
//!   위더 스켈레톤 해골 3 (SkullType 1). 난이도 보통 이상에서만. 패턴 칸을 공기로 지우고
//!   아래 가운데 소울샌드 자리에 위더를 세운다. `uk.n()` = 무적 220틱 + 체력 최대/3.
//! - 무적 220틱: 10틱마다 10 회복, 끝나면 폭발 힘 7 + 세계 사건 1013 (`uk.E`).
//! - 머리 3개: 10+rand(10)틱마다, 보통·어려움이면 15번에 한 번 ±10/±5/±10 무작위로 파란 해골,
//!   아니면 머리 대상에게 해골. 머리 0 은 주 대상, 1·2 는 20×8×20 안 산 엔티티(언데드 제외) 중 무작위.
//! - 해골 `xd`: 8 피해(몹 피해), 쏜 위더가 있으면 맞힌 대상이 죽을 때 위더 5 회복, 살면 다시 머리 0 이 쏜다.
//!   쏜 쪽이 없으면 마법 5. 위더 효과 10초(보통)·40초(어려움) II. 폭발 힘 1. 파란 해골은 저항 0.8 이하 블록을 부순다.
//! - 체력 절반 이하(`cm()`): 화살 면역, 20틱마다 1 회복. 맞으면 20틱 뒤 3×3×4 블록을 부순다 (`bp`).
//! - 떨굼: 네더의 별 1 (약탈 무관).
//!
//! 정품과 다른 점:
//! - 머리별 대상 고르기·사격은 정품 `E()` 와 같은 숫자·순서지만, 이동은 정품 AI 작업(돌기·활 공격) 대신
//!   우리 몹 공통 이동을 쓴다. 대상이 있을 때만 정품 `m()` 처럼 위로 뜨고 대상을 향해 민다.
//! - 위더 효과는 플레이어에게만 (몹 물약 효과는 이 서버에 없음).
//! - 해골은 저장하지 않는다 (정품은 청크 `Fireball` 로 저장). 블록 부수기는 폭발 뒤 주변 저항 0.8 이하 칸을 지우는 근사.
//! - 보스바는 클라가 메타 6(체력)으로 그린다 (S1D 없음 — 1.8.9 와 같다).

use super::phys::DVec3;
use super::rand::JRand;
use super::{dist_sq, Ctx, Extra, Fx, Kind, Mob};
use crate::nbt::{Compound, Tag};
use crate::proto::Out;
use crate::server::Server;
use std::collections::HashSet;

#[derive(Clone, Debug)]
pub struct Wither {
    /// cl() 무적 틱 (220 에서 시작)
    pub invul: i32,
    /// 메타 17..19 (머리 0..2 대상 eid)
    pub heads: [i32; 3],
    /// 머리 대상 (서버)
    pub targets: [Option<i32>; 3],
    /// bn 머리별 다음 사격 틱
    pub head_timer: [i32; 3],
    /// bo 머리별 난이도 일제사격 카운터
    pub volley: [i32; 3],
    /// bp 블록 부수기 카운트다운
    pub break_timer: i32,
}

impl Default for Wither {
    fn default() -> Self {
        Wither { invul: 0, heads: [0; 3], targets: [None; 3], head_timer: [0; 3], volley: [0; 3], break_timer: 0 }
    }
}

pub fn extra_for(kind: Kind) -> Option<Extra> {
    (kind == Kind::Wither).then(|| Extra::Wither(Wither::default()))
}

/// uk 생성자 작업: 0 수영, 5 돌기(1.0), 6 플레이어 보기(8), 7 두리번. 대상은 1 맞으면·2 20×8×20 산 것
pub fn setup_tasks(m: &mut Mob) -> bool {
    if m.kind != Kind::Wither {
        return false;
    }
    use super::ai::Task;
    m.tasks.add(0, Task::Swim);
    m.tasks.add(5, Task::Wander { speed: 1.0, chance: 120, t: DVec3::ZERO, must: false });
    m.tasks.add(6, Task::Watch { range: 8.0, chance: 0.02, target: None, time: 0 });
    m.tasks.add(7, Task::LookIdle { dx: 0.0, dz: 0.0, time: 0 });
    m.nav.flags.can_swim = true;
    true
}

/// uk.n(): 무적 220 + 체력 최대/3 (소환 직후)
pub fn start_invul(m: &mut Mob) {
    if let Extra::Wither(w) = &mut m.x {
        w.invul = 220;
    }
    m.health = m.max_health() / 3.0;
    m.meta_dirty = true;
}

pub fn is_wither(m: &Mob) -> bool {
    m.kind == Kind::Wither
}

/// uk.cm(): 체력이 절반 이하 (갑옷 단계)
fn armored(m: &Mob) -> bool {
    m.health <= m.max_health() / 2.0
}

/// uk.a(ow,float) 앞부분: 무적·화살 면역·언데드 면역
pub fn immune(m: &Mob, src: &super::living::Source) -> bool {
    if m.kind != Kind::Wither {
        return false;
    }
    let invul = match &m.x {
        Extra::Wither(w) => w.invul,
        _ => 0,
    };
    if invul > 0 && !matches!(src, super::living::Source::OutOfWorld) {
        return true;
    }
    if armored(m) && matches!(src, super::living::Source::Arrow { .. }) {
        return true;
    }
    // 같은 언데드 속성 (플레이어가 아닌 산 것) 은 못 다친다
    let by_kind = match src {
        super::living::Source::Mob { kind, .. } => Some(*kind),
        super::living::Source::Arrow { kind, player: false, .. } => *kind,
        _ => None,
    };
    if by_kind.is_some_and(|k| undead(Some(k))) {
        return true;
    }
    false
}

/// uk.a(ow,float) 뒷부분: bp = 20, bo += 3
pub fn after_hurt(m: &mut Mob) {
    if let Extra::Wither(w) = &mut m.x {
        if w.break_timer <= 0 {
            w.break_timer = 20;
        }
        for i in 0..3 {
            w.volley[i] += 3;
        }
    }
}

/// 위더는 따로 이동을 덮어쓰지 않는다 (정품도 moveEntityWithHeading 을 안 덮는다)
pub fn custom_move(_m: &mut Mob, _c: &Ctx) -> bool {
    false
}

/// 위더 해골은 불에 안 타고, 떨어져도 안 다친다
pub fn fire_immune(kind: Kind) -> bool {
    kind == Kind::Wither
}
pub fn no_fall(kind: Kind) -> bool {
    kind == Kind::Wither
}

pub fn xp(m: &Mob) -> Option<i32> {
    (m.kind == Kind::Wither).then_some(50)
}

pub fn read_nbt(t: &Compound, m: &mut Mob) {
    if let Extra::Wither(w) = &mut m.x {
        w.invul = t.int("Invul") as i32;
    }
}

pub fn write_nbt(m: &Mob, t: &mut Compound) {
    if let Extra::Wither(w) = &m.x {
        t.set("Invul", Tag::Int(w.invul));
    }
}

/// 메타 17·18·19 머리 대상, 20 무적
pub fn write_meta(o: &mut Out, m: &Mob) {
    let Extra::Wither(w) = &m.x else { return };
    for i in 0..3 {
        o.u8((2 << 5) | (17 + i as u8)).i32(w.heads[i]);
    }
    o.u8((2 << 5) | 20).i32(w.invul);
}

/// uk.b(boolean,int) dropFewItems: 네더의 별 1
pub fn drop_few(m: &mut Mob, _hit: bool, _looting: i32, fx: &mut Vec<Fx>) -> bool {
    if m.kind != Kind::Wither {
        return false;
    }
    fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: crate::proto::Item::new(399, 1, 0), vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
    // uk.b: 위더 상자 + (50, 100, 50) 안 플레이어 모두 killWither
    let bb = m.b.bb.grow(50.0, 100.0, 50.0);
    fx.push(Fx::AchieveBox { min: (bb.min.x, bb.min.y, bb.min.z), max: (bb.max.x, bb.max.y, bb.max.z), name: "killWither" });
    true
}

pub fn rare_drop(_m: &mut Mob, _fx: &mut Vec<Fx>) -> bool {
    false
}

/// 대상이 될 수 있는 것: 살아 있고, 크리에이티브가 아니고, 언데드가 아니다
fn undead(kind: Option<Kind>) -> bool {
    matches!(kind, Some(Kind::Zombie | Kind::Skeleton | Kind::PigZombie | Kind::Wither))
}

fn suitable(m: &Mob, e: &super::Ent) -> bool {
    e.alive && e.eid != m.eid && !undead(e.kind) && !(e.player && e.invulnerable)
}

/// uk.m() 서버 몫: 머리 0 대상이 있으면 위로 뜨고 그쪽으로 민다 (클라/서버 공통 onLivingUpdate)
pub fn pre_living(m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) {
    if m.kind != Kind::Wither || !m.alive() {
        return;
    }
    let head = match &m.x {
        Extra::Wither(w) => w.heads[0],
        _ => return,
    };
    let Some(t) = (head > 0).then(|| c.ent(head)).flatten().cloned() else { return };
    let (dx, dz) = (t.pos.x - m.b.pos.x, t.pos.z - m.b.pos.z);
    if m.b.pos.y < t.pos.y || (!armored(m) && m.b.pos.y < t.pos.y + 5.0) {
        if m.b.vel.y < 0.0 {
            m.b.vel.y = 0.0;
        }
        m.b.vel.y += (0.5 - m.b.vel.y) * 0.6;
    }
    let d2 = dx * dx + dz * dz;
    if d2 > 9.0 {
        let d = d2.sqrt();
        m.b.vel.x += (dx / d * 0.5 - m.b.vel.x) * 0.6;
        m.b.vel.z += (dz / d * 0.5 - m.b.vel.z) * 0.6;
    }
    if m.b.vel.x * m.b.vel.x + m.b.vel.z * m.b.vel.z > 0.05 {
        m.yaw = (m.b.vel.z.atan2(m.b.vel.x) * 180.0 / std::f64::consts::PI) as f32 - 90.0;
    }
}

/// uk.E() — 서버 AI 틱 (update_ai_tasks)
pub fn update_ai_tasks(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    if m.kind != Kind::Wither || !m.alive() {
        return;
    }
    let (invul, mut timer, mut volley, mut bp) = match &m.x {
        Extra::Wither(w) => (w.invul, w.head_timer, w.volley, w.break_timer),
        _ => return,
    };
    // ── 무적 단계 ──
    if invul > 0 {
        let next = invul - 1;
        if next <= 0 {
            let (x, y, z) = (m.b.pos.x, m.b.pos.y + m.eye_height() as f64, m.b.pos.z);
            let grief = c.griefing;
            fx.push(Fx::Explode { by: m.eid, x, y, z, power: 7.0, grief });
            fx.push(Fx::Effect { id: 1013, x: x.floor() as i32, y: y.floor() as i32, z: z.floor() as i32 });
        }
        if m.ticks % 10 == 0 {
            m.health = (m.health + 10.0).min(m.max_health());
            m.meta_dirty = true;
        }
        if let Extra::Wither(w) = &mut m.x {
            w.invul = next;
        }
        m.meta_dirty = true;
        return;
    }
    // ── 머리 대상 ──
    let mut targets = match &m.x {
        Extra::Wither(w) => w.targets,
        _ => return,
    };
    let mut heads = match &m.x {
        Extra::Wither(w) => w.heads,
        _ => return,
    };
    // 머리 0: 주 대상 (플레이어 우선, 없으면 20×8×20 안 산 것)
    let mut main = m.attack_target;
    if let Some(t) = main.and_then(|e| c.ent(e)) {
        if !t.alive || dist_sq(t.pos, m.b.pos) > 900.0 || (t.player && t.invulnerable) {
            main = None;
        }
    }
    if main.is_none() {
        let bb = m.b.bb.grow(20.0, 8.0, 20.0);
        let mut best: Option<(f64, i32)> = None;
        for e in c.ents.iter().filter(|e| bb.intersects(&e.bb) && suitable(m, e)) {
            let d = m.dist_sq_ent(e);
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, e.eid));
            }
        }
        main = best.map(|b| b.1);
    }
    m.attack_target = main;
    targets[0] = main;
    // 머리 1·2: 무작위 대상
    for i in 1..3 {
        let ok = targets[i].and_then(|e| c.ent(e)).is_some_and(|t| t.alive && dist_sq(t.pos, m.b.pos) <= 900.0);
        if ok {
            continue;
        }
        let bb = m.b.bb.grow(20.0, 8.0, 20.0);
        let cands: Vec<&super::Ent> = c.ents.iter().filter(|e| bb.intersects(&e.bb) && suitable(m, e)).collect();
        let mut pick = None;
        for _ in 0..10 {
            if cands.is_empty() {
                break;
            }
            let k = m.rng.next_int_n(cands.len() as i32) as usize;
            let e = cands[k];
            if e.eid != m.eid && e.alive {
                pick = Some(e.eid);
                break;
            }
        }
        targets[i] = pick;
    }
    heads[0] = targets[0].unwrap_or(0);
    heads[1] = targets[1].unwrap_or(0);
    heads[2] = targets[2].unwrap_or(0);
    // ── 머리별 사격 (10+rand(10)틱) ──
    let hard = c.difficulty >= 2;
    let (bx, by, bz) = (m.b.pos.x, m.b.pos.y, m.b.pos.z);
    let body = m.body_yaw;
    let head_pos = |i: i32| -> (f64, f64, f64) {
        if i <= 0 {
            (bx, by + 3.0, bz)
        } else {
            let a = (body + 180.0 * (i - 1) as f32).to_radians();
            (bx + a.sin() as f64 * 1.3, by + 2.2, bz + a.cos() as f64 * 1.3)
        }
    };
    for i in 0..3 {
        if m.ticks < timer[i] {
            continue;
        }
        // 머리 0 은 정품 EntityAIArrowAttack(최대 40틱), 1·2 는 E() 의 10+rand(10)
        timer[i] = m.ticks + if i == 0 { 40 } else { 10 + m.rng.next_int_n(10) };
        if hard {
            volley[i] += 1;
        }
        if hard && i > 0 && volley[i] > 15 {
            // 난이도 일제사격: ±10/±5/±10 무작위, 파란 해골
            let tx = bx + (m.rng.next_double() - 0.5) * 20.0;
            let ty = by + (m.rng.next_double() - 0.5) * 10.0;
            let tz = bz + (m.rng.next_double() - 0.5) * 20.0;
            let (hx, hy, hz) = head_pos(i as i32 + 1);
            fx.push(Fx::Skull { by: m.eid, head: i as i32 + 1, x: hx, y: hy, z: hz, dir: (tx - hx, ty - hy, tz - hz), blue: true });
            volley[i] = 0;
            continue;
        }
        let Some(t) = targets[i].and_then(|e| c.ent(e)).cloned() else { continue };
        if dist_sq(t.pos, m.b.pos) > 900.0 || !m.can_see(c, &t) {
            targets[i] = None;
            heads[i] = 0;
            continue;
        }
        let (hx, hy, hz) = head_pos(i as i32 + 1);
        let ty = t.pos.y + t.eye * 0.5;
        let blue = i == 0 && m.rng.next_float() < 0.001;
        fx.push(Fx::Skull { by: m.eid, head: i as i32 + 1, x: hx, y: hy, z: hz, dir: (t.pos.x - hx, ty - hy, t.pos.z - hz), blue });
        timer[i] = m.ticks + 40 + m.rng.next_int_n(20);
        volley[i] = 0;
    }
    // ── bp 블록 부수기 ──
    if bp > 0 {
        bp -= 1;
        if bp == 0 && c.griefing {
            let (fx0, fy0, fz0) = (bx.floor() as i32, by.floor() as i32, bz.floor() as i32);
            let mut broke = false;
            for dx in -1..=1 {
                for dz in -1..=1 {
                    for dy in 0..=3 {
                        let (x, y, z) = (fx0 + dx, fy0 + dy, fz0 + dz);
                        let st = c.block(x, y, z);
                        let id = st >> 4;
                        if id == 0 || !wither_breakable(id) {
                            continue;
                        }
                        fx.push(Fx::SetBlock { x, y, z, state: 0, effect: true });
                        broke = true;
                    }
                }
            }
            if broke {
                fx.push(Fx::Effect { id: 1012, x: fx0, y: fy0, z: fz0 });
            }
        }
    }
    // ── 20틱마다 1 회복 ──
    if m.ticks % 20 == 0 {
        m.health = (m.health + 1.0).min(m.max_health());
        m.meta_dirty = true;
    }
    if let Extra::Wither(w) = &mut m.x {
        w.head_timer = timer;
        w.volley = volley;
        w.break_timer = bp;
        w.targets = targets;
        if w.heads != heads {
            w.heads = heads;
            m.meta_dirty = true;
        }
    }
}

/// uk.a(afh): 기반암·엔드 포탈·엔드 포탈 틀·커맨드 블록·배리어는 못 부순다
pub fn wither_breakable(id: u16) -> bool {
    !matches!(id, 7 | 119 | 120 | 137 | 166)
}

/// aat ItemSkull.onItemUse: 해골 타일(SkullType·Rot)을 만들고, 위더 스켈레톤 해골이면 소환 패턴을 본다
pub fn skull_placed(srv: &mut Server, i: usize, x: i32, y: i32, z: i32, held: &crate::proto::Item) {
    if held.id != 397 {
        return;
    }
    let state = srv.world.get(x, y, z);
    if state >> 4 != 144 {
        return;
    }
    let mut c = Compound::new();
    c.set("id", Tag::Str("Skull".into()));
    c.set("x", Tag::Int(x));
    c.set("y", Tag::Int(y));
    c.set("z", Tag::Int(z));
    c.set("SkullType", Tag::Byte(held.damage as i8));
    // 바닥 해골(meta 1)은 Rot = floor(yaw × 16 / 360 + 0.5) & 15
    let rot = if state & 7 == 1 {
        let yaw = srv.players[i].yaw;
        ((yaw * 16.0 / 360.0 + 0.5).floor() as i32 & 15) as i8
    } else {
        0
    };
    c.set("Rot", Tag::Byte(rot));
    crate::tile::put_nbt(srv, x, y, z, c);
    if held.damage == 1 {
        check_wither_spawn(srv, x, y, z);
    }
}

/// ajm BlockSkull.a(adm,cj,alo): 소울샌드 T + 해골 3 이면 위더를 세운다. 처리했으면 true
pub fn check_wither_spawn(srv: &mut Server, x: i32, y: i32, z: i32) -> bool {    if srv.level.difficulty() < 2 {
        return false;
    }
    let soul = 88u16;
    let skull = 144u16;
    let is_skull = |srv: &Server, p: (i32, i32, i32)| {
        srv.world.get(p.0, p.1, p.2) >> 4 == skull && crate::tile::get_nbt(srv, p.0, p.1, p.2).is_some_and(|c| c.int("SkullType") == 1)
    };
    let air = |srv: &Server, p: (i32, i32, i32)| srv.world.get(p.0, p.1, p.2) == 0;
    // amd.a(adm, cj): 클릭한 해골이 세 해골 중 어느 것이어도 되고, forwards 는 수평 4방향
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        for col in 0..3 {
            let ox = x - dx * col;
            let oz = z - dz * col;
            let skulls = [(ox, y, oz), (ox + dx, y, oz + dz), (ox + 2 * dx, y, oz + 2 * dz)];
            let sand_mid = [(ox, y - 1, oz), (ox + dx, y - 1, oz + dz), (ox + 2 * dx, y - 1, oz + 2 * dz)];
            let bottom = (ox + dx, y - 2, oz + dz);
            if !skulls.iter().all(|&p| is_skull(srv, p)) {
                continue;
            }
            if !sand_mid.iter().all(|&p| srv.world.get(p.0, p.1, p.2) >> 4 == soul) {
                continue;
            }
            if srv.world.get(bottom.0, bottom.1, bottom.2) >> 4 != soul {
                continue;
            }
            if !air(srv, (ox, y - 2, oz)) || !air(srv, (ox + 2 * dx, y - 2, oz + 2 * dz)) {
                continue;
            }
            // 패턴 칸을 공기로 (world.setBlockState(..., 2))
            for p in skulls.iter().chain(sand_mid.iter()).chain([bottom].iter()) {
                crate::tile::remove(srv, p.0, p.1, p.2);
                crate::tick::set_block_quiet(srv, p.0, p.1, p.2, 0);
            }
            // 위더는 아래 가운데 소울샌드 자리에 (x+0.5, y+0.55, z+0.5), 수평 패턴이면 yaw 90
            let seed = srv.mobs.rng().next_long();
            let mut m = Mob::new(Kind::Wither, bottom.0 as f64 + 0.5, bottom.1 as f64 + 0.55, bottom.2 as f64 + 0.5, seed);
            m.place(bottom.0 as f64 + 0.5, bottom.1 as f64 + 0.55, bottom.2 as f64 + 0.5, 90.0, 0.0);
            m.body_yaw = 90.0;
            m.head_yaw = 90.0;
            start_invul(&mut m);
            super::spawn::on_initial_spawn(srv, &mut m);
            start_invul(&mut m);
            // ajm.a: 세계에 넣기 전, 위더 상자 + 50 안 플레이어 모두 spawnWither
            let bb = m.b.bb.grow(50.0, 50.0, 50.0);
            crate::achievement::trigger_in_box(srv, &bb, "spawnWither");
            // ---- isrv12b ---- aqg? 위더 만들기: 상자 50 안 oq 에 m.y summoned_entity
            crate::v1122::advance::queue(crate::v1122::advance::Who::Box((bb.min.x, bb.min.y, bb.min.z), (bb.max.x, bb.max.y, bb.max.z)), crate::v1122::advance::Ev::Summoned(crate::v1122::advance::Ent::mob(&m)));
            super::add(srv, m);
            return true;
        }
    }
    false
}

// ───────── 위더 해골 (xd) ─────────

static NEXT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(320_000_000);

#[derive(Clone, Debug)]
pub struct Skull {
    pub eid: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub ax: f64,
    pub ay: f64,
    pub az: f64,
    pub shooter: Option<i32>,
    pub blue: bool,
    pub air: i32,
    pub life: i32,
    pub dead: bool,
    yaw: f32,
    pitch: f32,
    watchers: HashSet<i32>,
}

impl Skull {
    fn half(&self) -> f64 {
        0.3125 / 2.0
    }
    fn bb(&self) -> crate::mob::phys::Aabb {
        let r = self.half();
        crate::mob::phys::Aabb::new(self.x - r, self.y, self.z - r, self.x + r, self.y + 0.3125, self.z + r)
    }
}

/// uk.a(int,double,double,double,boolean) — 머리 자리에서 해골을 쏜다
pub fn spawn_skull(srv: &mut Server, by: i32, _head: i32, x: f64, y: f64, z: f64, dir: (f64, f64, f64), blue: bool) {
    let mut rng = JRand::new(srv.mobs.rng().next_long());
    // ws(adm, pr, ax, ay, az): 가우스 ×0.4 를 더하고 길이 0.1 로
    let mut ax = dir.0 + rng.next_gaussian() * 0.4;
    let mut ay = dir.1 + rng.next_gaussian() * 0.4;
    let mut az = dir.2 + rng.next_gaussian() * 0.4;
    let d = (ax * ax + ay * ay + az * az).sqrt();
    if d < 1.0e-7 {
        ax = 0.0;
        ay = 0.0;
        az = 0.0;
    } else {
        ax = ax / d * 0.1;
        ay = ay / d * 0.1;
        az = az / d * 0.1;
    }
    // uk.a(int,double,double,double,boolean): 세계 사건 1014 (위더 사격 소리)
    if let Some(m) = srv.mobs.list.iter().find(|m| m.eid == by) {
        let mut o = Out::id(0x28);
        o.i32(1014).pos(m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32).i32(0).bool(false);
        srv.broadcast(o);
    }
    let s = Skull {
        eid: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        x,
        y,
        z,
        vx: 0.0,
        vy: 0.0,
        vz: 0.0,
        ax,
        ay,
        az,
        shooter: Some(by),
        blue,
        air: 0,
        life: 0,
        dead: false,
        yaw: 0.0,
        pitch: 0.0,
        watchers: Default::default(),
    };
    srv.dims.here.skulls.push(s);
}

fn spawn_packet(s: &Skull) -> Out {
    let mut o = Out::id(0x0E);
    let ang = |v: f32| (v * 256.0 / 360.0) as i32 as i8;
    o.varint(s.eid).u8(66);
    o.i32((s.x * 32.0).floor() as i32).i32((s.y * 32.0).floor() as i32).i32((s.z * 32.0).floor() as i32).i8(ang(s.pitch)).i8(ang(s.yaw));
    o.i32(s.shooter.unwrap_or(0).max(1));
    o.i16((s.ax * 8000.0) as i16).i16((s.ay * 8000.0) as i16).i16((s.az * 8000.0) as i16);
    o
}

pub fn tick(srv: &mut Server) {
    let mut list = std::mem::take(&mut srv.dims.here.skulls);
    for s in list.iter_mut() {
        step(srv, s);
    }
    for s in list.iter().filter(|s| s.dead) {
        let mut d = Out::id(0x13);
        d.varint(1).varint(s.eid);
        for p in &srv.players {
            if s.watchers.contains(&p.eid) {
                p.conn.send_raw(d.0.clone());
            }
        }
    }
    list.retain(|s| !s.dead);
    list.append(&mut srv.dims.here.skulls);
    srv.dims.here.skulls = list;
}

#[derive(Clone, Copy, Debug)]
enum Hit {
    Player(usize),
    Mob(i32),
    Block((i32, i32, i32)),
}

fn step(srv: &mut Server, s: &mut Skull) {
    // ws.t_: 쏜 쪽이 죽었거나 청크가 없으면 사라진다
    let shooter_alive = s.shooter.is_some_and(|e| srv.players.iter().any(|p| p.eid == e && !p.dead) || srv.mobs.list.iter().any(|m| m.eid == e && !m.removed));
    let loaded = srv.world.chunks.contains_key(&((s.x.floor() as i32) >> 4, (s.z.floor() as i32) >> 4));
    if (s.shooter.is_some() && !shooter_alive) || !loaded || s.y < -64.0 {
        s.dead = true;
        return;
    }
    s.life += 1;
    s.air += 1;
    let from = (s.x, s.y, s.z);
    let mut to = (s.x + s.vx, s.y + s.vy, s.z + s.vz);
    let block = crate::bow::ray_blocks_as(srv, from, to, true);
    if let Some((_, q)) = block {
        to = q;
    }
    let bb = s.bb().expand_towards(s.vx, s.vy, s.vz).grow(1.0, 1.0, 1.0);
    let mut best: Option<(Hit, f64)> = None;
    let mut consider = |h: Hit, eid: i32, b: crate::mob::phys::Aabb| {
        if !b.intersects(&bb) || (Some(eid) == s.shooter && s.air < 25) {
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
    for (k, p) in srv.players.iter().enumerate() {
        if p.joined && !p.dead && !p.spectator() {
            consider(Hit::Player(k), p.eid, p.bb());
        }
    }
    for m in srv.mobs.list.iter().filter(|m| !m.removed) {
        consider(Hit::Mob(m.eid), m.eid, m.b.bb);
    }
    let hit = best.map(|b| b.0).or(block.map(|(p, _)| Hit::Block(p)));
    if let Some(h) = hit {
        impact(srv, s, h);
        if s.dead {
            return;
        }
    }
    s.x += s.vx;
    s.y += s.vy;
    s.z += s.vz;
    let h = (s.vx * s.vx + s.vz * s.vz).sqrt() as f32;
    let (py, pp) = (s.yaw, s.pitch);
    s.yaw = (s.vz.atan2(s.vx) * 180.0 / std::f64::consts::PI) as f32 + 90.0;
    s.pitch = ((h as f64).atan2(s.vy) * 180.0 / std::f64::consts::PI) as f32 - 90.0;
    let (mut pp, mut py) = (pp, py);
    while s.pitch - pp < -180.0 {
        pp -= 360.0;
    }
    while s.pitch - pp >= 180.0 {
        pp += 360.0;
    }
    while s.yaw - py < -180.0 {
        py -= 360.0;
    }
    while s.yaw - py >= 180.0 {
        py += 360.0;
    }
    s.pitch = pp + (s.pitch - pp) * 0.2;
    s.yaw = py + (s.yaw - py) * 0.2;
    let bx = s.x.floor() as i32;
    let by = s.y.floor() as i32;
    let bz = s.z.floor() as i32;
    let water = matches!(srv.world.get(bx, by, bz) >> 4, 8 | 9);
    // xd.j(): 파란 해골 0.73, 보통 0.95 (물 0.8)
    let fr = if water { 0.8f64 } else if s.blue { 0.73 } else { 0.95 };
    s.vx += s.ax;
    s.vy += s.ay;
    s.vz += s.az;
    s.vx *= fr;
    s.vy *= fr;
    s.vz *= fr;
    // 추적 (S0E 66, 10틱마다 S18)
    let (cx, cz) = (bx >> 4, bz >> 4);
    let mut tp = Out::id(0x18);
    let ang = |v: f32| (v * 256.0 / 360.0) as i32 as i8;
    tp.varint(s.eid).i32((s.x * 32.0).floor() as i32).i32((s.y * 32.0).floor() as i32).i32((s.z * 32.0).floor() as i32).i8(ang(s.yaw)).i8(ang(s.pitch)).bool(false);
    for p in &srv.players {
        let r = 64f64.min((p.view * 16 - 16).max(16) as f64);
        let near = p.joined && (p.x - s.x).abs() <= r && (p.z - s.z).abs() <= r && p.sent.contains(&(cx, cz));
        if near && s.watchers.insert(p.eid) {
            p.conn.send(spawn_packet(s));
            if s.blue {
                // xd.h(): DataWatcher 10 = 1 (파란 해골 — 클라 감속 0.73·텍스처)
                let mut m = Out::id(0x1C);
                m.varint(s.eid).u8(10).i8(1).u8(0x7F);
                p.conn.send(m);
            }
        } else if near && s.life % 10 == 0 {
            p.conn.send_raw(tp.0.clone());
        } else if !near && s.watchers.remove(&p.eid) {
            let mut d = Out::id(0x13);
            d.varint(1).varint(s.eid);
            p.conn.send(d);
        }
    }
}

fn shooter_pos(srv: &Server, s: &Skull) -> Option<DVec3> {
    let e = s.shooter?;
    srv.players.iter().find(|p| p.eid == e).map(|p| DVec3::new(p.x, p.y, p.z)).or_else(|| srv.mobs.list.iter().find(|m| m.eid == e).map(|m| m.b.pos))
}

/// xd.a(auh) onImpact
fn impact(srv: &mut Server, s: &mut Skull, h: Hit) {
    let from = shooter_pos(srv, s).unwrap_or(DVec3::new(s.x, s.y, s.z));
    match h {
        Hit::Player(k) => {
            let shooter = s.shooter;
            let by_wither = shooter.and_then(|e| srv.mobs.list.iter().find(|m| m.eid == e).map(|m| m.kind)).filter(|k| *k == Kind::Wither);
            let pname = srv.players[k].name.clone();
            if let Some(by_kind) = by_wither {
                let _ = by_kind;
                let json = format!("{{\"translate\":\"death.attack.mob\",\"with\":[\"{pname}\",{{\"translate\":\"entity.WitherBoss.name\"}}]}}");
                let d = 8.0;
                let before = srv.players[k].health;
                crate::tick::hurt(srv, k, d, &json, true);
                if srv.players[k].health <= 0.0 {
                    // 맞힌 대상이 죽으면 쏜 위더 5 회복
                    if let Some(by) = shooter {
                        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == by) {
                            m.health = (m.health + 5.0).min(m.max_health());
                        }
                    }
                } else if before > srv.players[k].health {
                    // 살았으면 위더가 다시 머리 0 으로 쏜다 (uk.a(pr,float) → a(0, target))
                    if let Some(by) = shooter {
                        if let Some(m) = srv.mobs.list.iter().find(|m| m.eid == by) {
                            let head = (m.b.pos.x, m.b.pos.y + 3.0, m.b.pos.z);
                            let t = (srv.players[k].x, srv.players[k].y + 1.62 * 0.5, srv.players[k].z);
                            let mut rng = JRand::new(srv.mobs.rng().next_long());
                            let mut ax = t.0 - head.0 + rng.next_gaussian() * 0.4;
                            let mut ay = t.1 - head.1 + rng.next_gaussian() * 0.4;
                            let mut az = t.2 - head.2 + rng.next_gaussian() * 0.4;
                            let d = (ax * ax + ay * ay + az * az).sqrt();
                            if d > 1.0e-7 {
                                ax = ax / d * 0.1;
                                ay = ay / d * 0.1;
                                az = az / d * 0.1;
                            }
                            let ns = Skull {
                                eid: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                                x: head.0,
                                y: head.1,
                                z: head.2,
                                vx: 0.0,
                                vy: 0.0,
                                vz: 0.0,
                                ax,
                                ay,
                                az,
                                shooter: Some(by),
                                blue: false,
                                air: 0,
                                life: 0,
                                dead: false,
                                yaw: 0.0,
                                pitch: 0.0,
                                watchers: Default::default(),
                            };
                            srv.dims.here.skulls.push(ns);
                        }
                    }
                }
                // 위더 효과: 보통 10초, 어려움 40초, II
                let secs = if srv.level.difficulty() >= 3 { 40 } else if srv.level.difficulty() >= 2 { 10 } else { 0 };
                if secs > 0 {
                    crate::potion::add(srv, k, crate::potion::Effect { id: 20, amp: 1, dur: secs * 20, ambient: false, particles: true });
                }
            } else {
                // ow.l magic 5
                let json = format!("{{\"translate\":\"death.attack.magic\",\"with\":[\"{pname}\"]}}");
                crate::tick::hurt(srv, k, 5.0, &json, false);
            }
        }
        Hit::Mob(e) => {
            let kind = s.shooter.and_then(|b| srv.mobs.list.iter().find(|m| m.eid == b).map(|m| m.kind));
            let src = crate::mob::living::Source::Arrow { shooter: s.shooter, player: false, kind };
            let dmg = if kind == Some(Kind::Wither) { 8.0 } else { 5.0 };
            let ok = crate::mob::living::hurt_mob(srv, e, dmg, src, Some(from), None);
            if ok {
                if kind == Some(Kind::Wither) {
                    // 살아 있으면 다시 머리 0 이 쏜다 (간단히 한 번 더)
                    let alive = srv.mobs.list.iter().any(|m| m.eid == e && m.alive());
                    if !alive {
                        if let Some(b) = s.shooter {
                            if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == b) {
                                m.health = (m.health + 5.0).min(m.max_health());
                            }
                        }
                    }
                }
                // 위더 효과: 보통 10초, 어려움 40초, II (언데드·위더 제외)
                let secs = if srv.level.difficulty() >= 3 { 40 } else if srv.level.difficulty() >= 2 { 10 } else { 0 };
                if secs > 0 {
                    if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == e && m.alive()) {
                        if !super::effects::undead(m.kind) && m.kind != Kind::Wither {
                            super::effects::add(m, crate::potion::Effect { id: 20, amp: 1, dur: secs * 20, ambient: false, particles: true });
                        }
                    }
                }
            }
        }
        Hit::Block(p) => {
            let grief = srv.level.rule_bool("mobGriefing");
            crate::v5::event::set_boom("WitherSkull"); // ---- mods v6 서버 ----
            let blocks = super::explode::explode(srv, Some(s.eid), s.x, s.y, s.z, 1.0, grief);
            if grief && s.blue {
                // 파란 해골: 저항 0.8 이하 블록을 부순다 (uk.a(afh) 제외)
                let (bx, by, bz) = p;
                for dx in -2..=2 {
                    for dy in -2..=2 {
                        for dz in -2..=2 {
                            let (x, y, z) = (bx + dx, by + dy, bz + dz);
                            let st = srv.world.get(x, y, z);
                            let id = st >> 4;
                            if id == 0 || !wither_breakable(id) {
                                continue;
                            }
                            if super::resist::explosion_resist(id) > 0.8 {
                                continue;
                            }
                            let _ = &blocks;
                            crate::tile::remove(srv, x, y, z);
                            crate::tick::set_block(srv, x, y, z, 0);
                        }
                    }
                }
            }
        }
    }
    s.dead = true;
}
