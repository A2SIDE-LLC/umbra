//! rs-dim 레인 6번: 마녀(wd)·오셀롯(ts)·토끼(tu)·말(tp).
//! 기존 몹 코드(more.rs)의 끼움 자리에서 부른다. 상태는 Animal(오셀롯·토끼·말)과
//! MoreExtra::Witch(마녀)에 둔다 — 새 Extra 를 만들지 않아 저장·추적 갈래를 덜 건드린다.


use super::blocks::floor;
use super::phys::DVec3;
use super::rand::JRand;
use super::{dist_sq, Ctx, Extra, Fx, Kind, Mob};
use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use crate::server::Server;

// ───────── 마녀 ─────────

/// wd: bm 마시는 틱, bn (쓰지 않음), pe.n·pe.o·pe.c 효과 틱
#[derive(Clone, Debug)]
pub struct Witch {
    pub drinking: i32,
    pub fire_res: i32,
    pub water_breath: i32,
    pub speed: i32,
}

impl Default for Witch {
    fn default() -> Self {
        Witch { drinking: 0, fire_res: 0, water_breath: 0, speed: 0 }
    }
}

/// wd.m() (onLivingUpdate 안). 마시기·마실 물약 고르기·자기 효과
pub fn witch_living(m: &mut Mob, _c: &Ctx, fx: &mut Vec<Fx>) {
    if m.kind != Kind::Witch {
        return;
    }
    let Extra::More(super::more::MoreExtra::Witch(w)) = &mut m.x else { return };
    // 효과 타이머 (pe.n·pe.o·pe.c)
    if w.fire_res > 0 {
        w.fire_res -= 1;
    }
    if w.water_breath > 0 {
        w.water_breath -= 1;
    }
    if w.speed > 0 {
        w.speed -= 1;
    }
    let drinking = w.drinking;
    let (fire_res, water_breath, speed) = (w.fire_res, w.water_breath, w.speed);
    // wd.m: 마시는 중이면 bm--, 0 이 되면 손의 물약 효과를 자기에
    if drinking > 0 {
        if let Extra::More(super::more::MoreExtra::Witch(w)) = &mut m.x {
            w.drinking -= 1;
            if w.drinking == 0 {
                let meta = m.equipment[0].as_ref().filter(|i| i.id == 373).map(|i| i.damage as i32).unwrap_or(0);
                m.equipment[0] = None;
                m.meta_dirty = true;
                apply_self(m, meta);
            }
        }
    } else {
        // wd.m: nextFloat 를 조건마다 새로 뽑는다 (else-if 사슬)
        let mut meta = -1;
        let target_far = m.attack_target.and_then(|e| _c.ent(e)).is_some_and(|t| dist_sq(t.pos, m.b.pos) > 121.0);
        if m.rng.next_float() < 0.15 && m.b.in_water && water_breath <= 0 {
            meta = 8237; // 물 호흡 45초
        } else if m.rng.next_float() < 0.15 && m.fire > 0 && fire_res <= 0 {
            meta = 16307; // 화염 저항 45초
        } else if m.rng.next_float() < 0.05 && m.health < m.max_health() {
            meta = 16341; // 즉시 치유
        } else if m.rng.next_float() < 0.25 && target_far && speed <= 0 {
            meta = 16274; // 신속 45초
        }
        if meta > -1 {
            m.equipment[0] = Some(Item::new(373, 1, meta as i16));
            if let Extra::More(super::more::MoreExtra::Witch(w)) = &mut m.x {
                w.drinking = 32; // aai.d(zx) = 32
            }
            m.meta_dirty = true;
        }
    }
    // 마시는 동안 속도 −0.25 (wd.b "Drinking speed penalty"), 신속은 +0.05 (0.25 의 20%)
    let drinking_now = match &m.x {
        Extra::More(super::more::MoreExtra::Witch(w)) => w.drinking,
        _ => 0,
    };
    m.attrs.speed = 0.25 + if speed > 0 { 0.05 } else { 0.0 } - if drinking_now > 0 { 0.25 } else { 0.0 };
    // wd.m 끝: 7.5e-4 로 상태 15 (마녀 입자)
    if m.rng.next_float() < 7.5e-4 {
        fx.push(Fx::Status { eid: m.eid, status: 15 });
    }
}

/// 마신 물약의 효과를 자기에게 (wd.m: zy.bz.h(zx) → this.c(pf))
fn apply_self(m: &mut Mob, meta: i32) {
    for (id, amp, _dur) in crate::potion_entity::effects(meta) {
        match id {
            6 => m.health = (m.health + (4 << amp) as f32).min(m.max_health()),
            7 => m.health -= (6 << amp) as f32,
            12 => {
                if let Extra::More(super::more::MoreExtra::Witch(w)) = &mut m.x {
                    w.fire_res = 3600;
                }
            }
            13 => {
                if let Extra::More(super::more::MoreExtra::Witch(w)) = &mut m.x {
                    w.water_breath = 3600;
                }
            }
            1 => {
                if let Extra::More(super::more::MoreExtra::Witch(w)) = &mut m.x {
                    w.speed = 3600;
                }
            }
            _ => {}
        }
    }
}

/// wd.a(pr, float): 물약을 던진다. 정품 32732/32698/32660/32696 (abe.b 로 푼 효과는 docs 참고)
pub fn witch_attack(srv: &mut Server, by: i32, target: i32) {
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == by && m.kind == Kind::Witch) else { return };
    if matches!(srv.mobs.list[mi].x, Extra::More(super::more::MoreExtra::Witch(Witch { drinking, .. })) if drinking > 0) {
        return; // 마시는 중엔 못 던진다 (wd.a: !this.n())
    }
    let m = &srv.mobs.list[mi];
    // wy(adm, pr) 생성자: 던진 쪽 발 + 눈높이(wd.aS 1.62F) 에서 x −= cos(yaw)·0.16F, y −= 0.1, z −= sin(yaw)·0.16F
    let r = (m.yaw / 180.0 * std::f32::consts::PI) as f32;
    let (sx, sy, sz) = (
        m.b.pos.x - (crate::mob::phys::mc_cos(r) * 0.16) as f64,
        m.b.pos.y + 1.62f32 as f64 - 0.1,
        m.b.pos.z - (crate::mob::phys::mc_sin(r) * 0.16) as f64,
    );
    // wd.a: 조준은 마녀 발(this.s/t/u) 기준 — dx = 대상.s + 대상.v − s, dy = 대상.t + 대상.aS() − 1.1F − t, dz = 대상.u + 대상.x − u
    let (tp, tv, teye) = if let Some(p) = srv.players.iter().find(|p| p.eid == target) {
        ((p.x, p.y, p.z), (p.vel.x, p.vel.z), if p.sneaking { 1.62f32 - 0.08 } else { 1.62f32 })
    } else if let Some(t) = srv.mobs.list.iter().find(|t| t.eid == target) {
        ((t.b.pos.x, t.b.pos.y, t.b.pos.z), (t.b.vel.x, t.b.vel.z), t.eye_height())
    } else {
        return;
    };
    let dx = tp.0 + tv.0 - m.b.pos.x;
    let dy = tp.1 + teye as f64 - 1.1f32 as f64 - m.b.pos.y;
    let dz = tp.2 + tv.1 - m.b.pos.z;
    let d = ((dx * dx + dz * dz).sqrt()) as f32;
    let mut meta = 32732; // 투척 즉시 피해
    let player = srv.players.iter().find(|p| p.eid == target);
    let has = |id: i32| crate::potion::amplifier(target, id).is_some();
    if d >= 8.0 && !has(2) {
        meta = 32698; // 느림 33.8초
    } else if player.is_some_and(|p| p.health >= 8.0) && !has(19) {
        meta = 32660; // 독 II 16.9초
    } else if d <= 3.0 && !has(18) && srv.mobs.list[mi].rng.next_float() < 0.25 {
        meta = 32696; // 약화 II 33.8초
    }
    // wy.c 의 가우스는 물약 엔티티 자신의 V 다 — 여기서는 마녀 난수로 대신 뽑는다 (값 분포는 같고 순서만 다름, 미확인 수준)
    let gauss = {
        let m = &mut srv.mobs.list[mi];
        (m.rng.next_gaussian(), m.rng.next_gaussian(), m.rng.next_gaussian())
    };
    crate::potion_entity::throw(srv, by, meta, (sx, sy, sz), (dx, dy + (d * 0.2f32) as f64, dz), gauss);
}

// ───────── 오셀롯 ─────────

/// ts.a(wn): 생선으로 길들이기 (1/3), 주인이면 앉기 토글. 처리했으면 true
pub fn ocelot_interact(srv: &mut Server, i: usize, target: i32, held: Option<&Item>) -> bool {
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == target && m.kind == Kind::Ocelot) else { return false };
    let puuid = srv.players[i].uuid;
    let creative = srv.players[i].creative();
    let h = srv.players[i].inv.held;
    let consume = |srv: &mut Server| {
        if !creative {
            let p = &mut srv.players[i];
            if let Some(it) = &mut p.inv.main[h] {
                it.count -= 1;
                if it.count <= 0 {
                    p.inv.main[h] = None;
                }
            }
            srv.send_slot(i, 36 + h as i16);
        }
    };
    let m = &mut srv.mobs.list[mi];
    let Extra::Animal(a) = &mut m.x else { return false };
    if a.tamed {
        if a.owner == Some(puuid) && !held.is_some_and(|it| it.id == 349) {
            a.sitting = !a.sitting;
            m.nav.clear();
            m.attack_target = None;
            m.meta_dirty = true;
            return true;
        }
        return false;
    }
    let near = {
        let p = &srv.players[i];
        let m = &srv.mobs.list[mi];
        dist_sq(DVec3::new(p.x, p.y, p.z), m.b.pos) < 9.0
    };
    if held.is_some_and(|it| it.id == 349) && near {
        consume(srv);
        let m = &mut srv.mobs.list[mi];
        let ok = m.rng.next_int_n(3) == 0;
        if ok {
            if let Extra::Animal(a) = &mut m.x {
                a.tamed = true;
                a.owner = Some(puuid);
                a.sitting = true;
                a.color = (1 + m.rng.next_int_n(3)) as u8; // 1~3
            }
            // ---- isrv12b ---- m.x tame_animal
            if crate::v1122::blocks::on() {
                crate::v1122::advance::queue(crate::v1122::advance::Who::Uuid(puuid), crate::v1122::advance::Ev::Tamed(crate::v1122::advance::Ent::mob(m)));
            }
            m.nav.clear();
            m.attack_target = None;
            m.meta_dirty = true;
        }
        let eid = m.eid;
        let mut o = Out::id(0x1A);
        o.i32(eid).i8(if ok { 7 } else { 6 });
        super::broadcast_near(srv, srv.mobs.list[mi].b.pos.x, srv.mobs.list[mi].b.pos.z, &o);
        return true;
    }
    false
}

// ───────── 토끼 ─────────

/// tu.h (ro MoveToBlock carrot): 당근 다 자란 것(141:7)을 찾아 가서 먹고 흙으로. mobGriefing 필요
pub fn rabbit_eat_should(m: &mut Mob, c: &Ctx, target: &mut Option<(i32, i32, i32)>) -> bool {
    if m.kind != Kind::Rabbit || !c.griefing {
        return false;
    }
    // MoreCarrotTicks 가 0 일 때만 (tu.cx)
    let more = match &m.x {
        Extra::Animal(a) => a.eat_timer,
        _ => return false,
    };
    if more != 0 {
        return false;
    }
    let (x, y, z) = (floor(m.b.pos.x), floor(m.b.pos.y + 0.5), floor(m.b.pos.z));
    let mut best: Option<((i32, i32, i32), f64)> = None;
    for dy in -1..=1 {
        for dx in -16..=16 {
            for dz in -16..=16 {
                let (bx, by, bz) = (x + dx, y + dy, z + dz);
                if c.block(bx, by, bz) == (141 << 4) | 7 {
                    let d = ((bx as f64 - m.b.pos.x).powi(2) + (by as f64 - m.b.pos.y).powi(2) + (bz as f64 - m.b.pos.z).powi(2)) as f64;
                    if best.is_none_or(|(_, b)| d < b) {
                        best = Some(((bx, by, bz), d));
                    }
                }
            }
        }
    }
    match best {
        Some((p, _)) => {
            *target = Some(p);
            true
        }
        None => false,
    }
}

pub fn rabbit_eat_update(m: &mut Mob, c: &Ctx, target: Option<(i32, i32, i32)>, fx: &mut Vec<Fx>) {
    let Some((bx, by, bz)) = target else { return };
    let d = dist_sq(m.b.pos, DVec3::new(bx as f64 + 0.5, by as f64, bz as f64 + 0.5));
    if d > 2.25 {
        m.move_to(c, bx as f64 + 0.5, by as f64, bz as f64 + 0.5, 1.0);
        return;
    }
    // ro.e: 다 자란 당근이면 흙으로 바꾸고 cp (MoreCarrotTicks=100)
    if c.block(bx, by, bz) == (141 << 4) | 7 {
        fx.push(Fx::SetBlock { x: bx, y: by, z: bz, state: 3 << 4, effect: true });
        if let Extra::Animal(a) = &mut m.x {
            a.eat_timer = 100;
        }
    }
}

// ───────── 말 ─────────

/// 말 종류 (tp.cl) 0 말, 1 나귀, 2 노새, 3 좀비말, 4 스켈레톤말
pub fn horse_type(m: &Mob) -> i32 {
    match &m.x {
        Extra::Animal(a) => a.horse_type,
        _ => 0,
    }
}

fn horse_mut(m: &mut Mob) -> Option<&mut super::Animal> {
    match &mut m.x {
        Extra::Animal(a) if m.kind == Kind::Horse => Some(a),
        _ => None,
    }
}

fn horse_ref(m: &Mob) -> Option<&super::Animal> {
    match &m.x {
        Extra::Animal(a) if m.kind == Kind::Horse => Some(a),
        _ => None,
    }
}

/// tp.df(): 입 벌림 (bC = 1 → 깃발 128, 30틱)
fn set_mouth(m: &mut Mob) {
    if let Some(a) = horse_mut(m) {
        a.mouth_timer = 1;
    }
}

/// tp.dh(): 일어서기 (bD = 1 → 깃발 64, 20틱). tp.s(true) 는 먹기를 끈다
fn set_rear(m: &mut Mob) {
    let changed = if let Some(a) = horse_mut(m) {
        let was = a.rear_timer == 0;
        a.rear_timer = 1;
        a.eating = false;
        was
    } else {
        false
    };
    if changed {
        m.meta_dirty = true;
    }
}

/// tp.bo() getHurtSound: 입을 벌리고 1/3 확률로 일어선다
pub fn horse_on_hurt(m: &mut Mob) {
    if m.kind != Kind::Horse {
        return;
    }
    set_mouth(m);
    if m.rng.next_int_n(3) == 0 {
        set_rear(m);
    }
}

/// tp.bp() getDeathSound: 입을 벌린다
pub fn horse_on_death(m: &mut Mob) {
    if m.kind == Kind::Horse {
        set_mouth(m);
    }
}

/// tp.z() getLivingSound: 입을 벌리고 1/10 확률로 일어선다
pub fn horse_on_living(m: &mut Mob) {
    if m.kind != Kind::Horse {
        return;
    }
    set_mouth(m);
    if m.rng.next_int_n(10) == 0 {
        set_rear(m);
    }
}

/// tp.t_ 의 bC·bD 타이머 (입 30틱·일어서기 20틱). 바뀌면 true
pub fn horse_timers(m: &mut Mob) -> bool {
    let mut dirty = false;
    if let Some(a) = horse_mut(m) {
        if a.mouth_timer > 0 {
            a.mouth_timer += 1;
            if a.mouth_timer > 30 {
                a.mouth_timer = 0;
                dirty = true;
            }
        }
        if a.rear_timer > 0 {
            a.rear_timer += 1;
            if a.rear_timer > 20 {
                a.rear_timer = 0;
                dirty = true;
            }
        }
    }
    dirty
}

/// tp.t_ 의 bC·bD 타이머 + tp.m() 의 건초 먹기(32).
/// 깃발이 바뀔 때만 메타를 다시 보낸다.
pub fn horse_tick(m: &mut Mob, c: &Ctx) {
    if m.kind != Kind::Horse {
        return;
    }
    let mut dirty = horse_timers(m);
    let (eating, rider) = match horse_ref(m) {
        Some(a) => (a.eating, a.rider),
        None => return,
    };
    // tp.t_ 의 bJ·bK (일어서기 보간). bK = bJ 였다가 깃발 64 면 차오르고 아니면 주저앉는다
    let rearing = match horse_ref(m) {
        Some(a) => a.rear_timer > 0,
        None => false,
    };
    if let Some(a) = horse_mut(m) {
        a.prev_rear = a.rear;
        if rearing {
            a.rear += (1.0 - a.rear) * 0.4 + 0.05;
            if a.rear > 1.0 {
                a.rear = 1.0;
            }
        } else {
            a.rear += (0.8 * a.rear * a.rear * a.rear - a.rear) * 0.6 - 0.05;
            if a.rear < 0.0 {
                a.rear = 0.0;
            }
        }
    }
    if !eating && rider.is_none() {
        // tp.m(): 1/300 로 발밑 잔디(2) 위에서 건초를 먹는다
        if m.rng.next_int_n(300) == 0 {
            let (x, y, z) = (floor(m.b.pos.x), floor(m.b.pos.y), floor(m.b.pos.z));
            if c.block(x, y - 1, z) >> 4 == 2 {
                if let Some(a) = horse_mut(m) {
                    a.eating = true;
                    a.eat_ticks = 0;
                }
                dirty = true;
            }
        }
    } else if eating {
        // tp.m(): cy() 이면 bB++ > 50 에서 멈춘다
        let done = if let Some(a) = horse_mut(m) {
            a.eat_ticks += 1;
            if a.eat_ticks > 50 {
                a.eating = false;
                a.eat_ticks = 0;
                true
            } else {
                false
            }
        } else {
            false
        };
        if done {
            dirty = true;
        }
    }
    if dirty {
        m.meta_dirty = true;
    }
}

/// tp.c(int,boolean) 깃발 16 — write_meta 와 단위 시험이 같이 쓴다
pub fn horse_flags(a: &super::Animal) -> i32 {
    (a.tamed as i32) << 1
        | (a.saddle as i32) << 2
        | (a.chest as i32) << 3
        | (a.bred as i32) << 4
        | (a.eating as i32) << 5
        | ((a.rear_timer > 0) as i32) << 6
        | ((a.mouth_timer > 0) as i32) << 7
}

/// tp.a(ok, pu): 종류·변종·능력치. 처리했으면 true
pub fn horse_initial_spawn(m: &mut Mob, world_rng: &mut JRand) -> bool {
    if m.kind != Kind::Horse {
        return false;
    }
    let (ty, variant) = if m.rng.next_int_n(10) == 0 {
        (1, 0) // 나귀
    } else {
        (0, m.rng.next_int_n(7) | (m.rng.next_int_n(5) << 8))
    };
    let health = if ty == 3 || ty == 4 { 15.0 } else { (15 + m.rng.next_int_n(8) + m.rng.next_int_n(9)) as f64 };
    let jump = if ty == 1 || ty == 2 {
        0.5
    } else {
        0.4 + m.rng.next_double() * 0.2 + m.rng.next_double() * 0.2 + m.rng.next_double() * 0.2
    };
    let speed = if ty == 3 || ty == 4 {
        0.2
    } else if ty == 1 || ty == 2 {
        0.175
    } else {
        ((0.45 + m.rng.next_double() * 0.3 + m.rng.next_double() * 0.3 + m.rng.next_double() * 0.3) * 0.25) as f32 as f64
    };
    let baby = m.rng.next_int_n(5) == 0;
    if let Some(a) = horse_mut(m) {
        a.horse_type = ty;
        a.horse_variant = variant;
        a.jump_strength = jump;
        a.age = if baby { -24000 } else { 0 };
        // tp.da(): 말 인벤토리 = InventoryBasic("HorseChest", 2)
        a.items = vec![None; 2];
    }
    m.attrs.max_health = health;
    m.health = health as f32;
    m.attrs.speed = speed;
    // ps.a(ok,pu): 따라가는 거리 가우스 덤
    m.attrs.follow *= 1.0 + m.rng.next_gaussian() * 0.05;
    let _ = world_rng;
    m.refresh_size();
    m.meta_dirty = true;
    true
}

/// ---- isrv12 ---- 1.12 는 말 종류가 클래스별 (aah 말·aai 나귀·aak 노새·aam 좀비말·aal 스켈레톤말) — /summon 이 종류를 고정한다.
/// 능력치 식은 1.8.9 tp 와 같은 것으로 다시 굴림 (말은 1/10 나귀 굴림 없음). 1.12 새끼 굴림 유무는 미확인 — 1.8.9 굴림 결과를 둔다
pub fn horse_retype(m: &mut Mob, ty: i32) {
    if m.kind != Kind::Horse {
        return;
    }
    let variant = if ty == 0 { m.rng.next_int_n(7) | (m.rng.next_int_n(5) << 8) } else { 0 };
    let health = if ty == 3 || ty == 4 { 15.0 } else { (15 + m.rng.next_int_n(8) + m.rng.next_int_n(9)) as f64 };
    let jump = if ty == 1 || ty == 2 {
        0.5
    } else {
        0.4 + m.rng.next_double() * 0.2 + m.rng.next_double() * 0.2 + m.rng.next_double() * 0.2
    };
    let speed = if ty == 3 || ty == 4 {
        0.2
    } else if ty == 1 || ty == 2 {
        0.175
    } else {
        ((0.45 + m.rng.next_double() * 0.3 + m.rng.next_double() * 0.3 + m.rng.next_double() * 0.3) * 0.25) as f32 as f64
    };
    if let Some(a) = horse_mut(m) {
        a.horse_type = ty;
        a.horse_variant = variant;
        a.jump_strength = jump;
    }
    m.attrs.max_health = health;
    m.health = health as f32;
    m.attrs.speed = speed;
    m.refresh_size();
    m.meta_dirty = true;
}

/// tp.a(wn): 안장·갑옷·먹이·타기. 처리했으면 true
pub fn horse_interact(srv: &mut Server, i: usize, target: i32) -> bool {
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == target && m.kind == Kind::Horse) else { return false };
    let held = srv.players[i].inv.held_item().cloned();
    let puuid = srv.players[i].uuid;
    let peid = srv.players[i].eid;
    let creative = srv.players[i].creative();
    let h = srv.players[i].inv.held;
    let (ty, tamed, rider, adult) = {
        let m = &srv.mobs.list[mi];
        let a = horse_ref(m).unwrap();
        (a.horse_type, a.tamed, a.rider, a.age >= 0)
    };
    // 좀비말·스켈레톤말은 못 탄다 (tp.cR) — 아이템 상호작용은 super 로
    if ty == 3 || ty == 4 {
        return false;
    }
    // 안장·갑옷·먹이: 몹 고치기와 소리·아이템 소모를 번갈아 (빌림을 짧게)
    if let Some(it) = &held {
        let id = it.id;
        let sneaking = srv.players[i].sneaking;
        // tp.a(wn) 614: 길든 다 자란 말을 웅크리고 우클릭 → 말 인벤토리 (tp.g)
        if tamed && adult && sneaking {
            return crate::container::open_horse(srv, i, target);
        }
        // tp.a(wn) 617: 다 자란 말 위에 타고 있으면 super
        if adult && rider.is_some() {
            return false;
        }
        // tp.a(wn) 622-640: 종류 0 에 말 갑옷을 들고 우클릭 — 길들지 않았으면 일어서며 화내고,
        // 길들었으면 말 인벤토리 창을 연다 (정품은 갑옷을 바로 입히지 않는다)
        if ty == 0 && matches!(id, 417 | 418 | 419) {
            if !tamed {
                rear_with_sound(srv, mi);
                return true;
            }
            return crate::container::open_horse(srv, i, target);
        }
        // 먹이 (tp.a: 사과·설탕·건초·밀·황금 당근·황금 사과)
        let (heal, grow, temper) = match id {
            260 => (2.0, 20, 3),
            353 => (1.0, 30, 3),
            170 => (20.0, 180, 0),
            296 => (3.0, 60, 3),
            396 => (4.0, 60, 5),
            322 => (10.0, 240, 10),
            _ => (0.0, 0, 0),
        };
        if heal > 0.0 {
            let (pos, did, pitch) = {
                let m = &mut srv.mobs.list[mi];
                let pos = m.b.pos;
                let mut did = false;
                if m.health < m.max_health() {
                    m.health = (m.health + heal).min(m.max_health());
                    m.meta_dirty = true;
                    did = true;
                }
                // ph.a(int): 나이 += 값×20틱. 아기만 (tp.a(wn) 685: !cn() = isChild)
                if m.child() && grow > 0 {
                    if let Some(a) = horse_mut(m) {
                        a.age = (a.age + grow * 20).min(0);
                    }
                    m.refresh_size();
                    did = true;
                }
                if let Some(a) = horse_mut(m) {
                    a.temper = (a.temper + temper).min(100);
                    // tp.a(wn) 666-677: 길든 말 나이 0 이면 황금 당근·황금 사과는 번식 모드 (flag = true)
                    if a.tamed && (id == 396 || id == 322) && a.in_love == 0 {
                        a.in_love = 600;
                        a.love_cause = Some(puuid);
                        did = true;
                    }
                }
                let pitch = 1.0 + (m.rng.next_float() - m.rng.next_float()) * 0.2;
                (pos, did, pitch)
            };
            if did {
                // tp.cY(): 먹이를 먹으면 입을 벌린다
                set_mouth(&mut srv.mobs.list[mi]);
                super::sound(srv, "eating", pos.x, pos.y, pos.z, 1.0, pitch);
                consume_horse(srv, i, h, creative);
                return true;
            }
        }
        // tp.a(wn) 700: 길들지 않은 말에 아무 아이템 → 일어서며 화낸다
        if !tamed {
            rear_with_sound(srv, mi);
            return true;
        }
        // tp.a(wn) 709: 나귀·노새에 상자 블록 → 상자 단다 (tp.o(true) + tp.da())
        if (ty == 1 || ty == 2) && !chest_of(&srv.mobs.list[mi]) && id == 54 {
            let pos = srv.mobs.list[mi].b.pos;
            if let Some(a) = horse_mut(&mut srv.mobs.list[mi]) {
                a.chest = true;
                a.items.resize(17, None);
            }
            srv.mobs.list[mi].meta_dirty = true;
            super::sound(srv, "mob.chickenplop", pos.x, pos.y, pos.z, 1.0, 1.0);
            consume_horse(srv, i, h, creative);
            return true;
        }
        // tp.a(wn) 716: 다 자란 말에 안장을 들고 (아직 안장이 없을 때) → 말 인벤토리 창
        if adult && !saddle_of(&srv.mobs.list[mi]) && id == 329 {
            return crate::container::open_horse(srv, i, target);
        }
    }
    // 타기: 안장 없이도 탈 수 있다. 안장 있어야 조종 (tp.cG). 아기면 super
    if adult && rider.is_none() {
        mount_horse(srv, mi, i, peid);
        return true;
    }
    false
}

fn saddle_of(m: &Mob) -> bool {
    horse_ref(m).is_some_and(|a| a.saddle)
}

fn chest_of(m: &Mob) -> bool {
    horse_ref(m).is_some_and(|a| a.chest)
}

/// tp.cW() makeHorseRearWithSound: tp.dh() (깃발 64) + "mob.horse.angry"
fn rear_with_sound(srv: &mut Server, mi: usize) {
    set_rear(&mut srv.mobs.list[mi]);
    let m = &srv.mobs.list[mi];
    let (x, y, z, ty) = (m.b.pos.x, m.b.pos.y, m.b.pos.z, horse_type(m));
    srv.mobs.list[mi].meta_dirty = true;
    if ty != 3 && ty != 4 {
        super::sound(srv, "mob.horse.angry", x, y, z, 0.8, 1.0);
    }
}

fn consume_horse(srv: &mut Server, i: usize, h: usize, creative: bool) {
    if creative {
        return;
    }
    let p = &mut srv.players[i];
    if let Some(it) = &mut p.inv.main[h] {
        it.count -= 1;
        if it.count <= 0 {
            p.inv.main[h] = None;
        }
    }
    srv.send_slot(i, 36 + h as i16);
}

/// 말에 타기 (tp.i / wn.a(pk))
pub fn mount_horse(srv: &mut Server, mi: usize, i: usize, peid: i32) {
    let horse_eid = srv.mobs.list[mi].eid;
    if let Some(a) = horse_mut(&mut srv.mobs.list[mi]) {
        a.rider = Some(peid);
        a.buck_timer = 0;
        // tp.i(wn): r(false)·s(false) — 타면 먹기·일어서기를 끈다
        a.eating = false;
        a.rear_timer = 0;
    }
    srv.mobs.list[mi].meta_dirty = true;
    srv.players[i].vehicle = Some(horse_eid);
    srv.players[i].steer = (0.0, 0.0, false);
    let mut o = Out::id(0x1B);
    o.i32(peid).i32(horse_eid).u8(0);
    super::broadcast_near(srv, srv.mobs.list[mi].b.pos.x, srv.mobs.list[mi].b.pos.z, &o);
    let mut s = Out::id(0x1A);
    s.i32(horse_eid).i8(7);
    super::broadcast_near(srv, srv.mobs.list[mi].b.pos.x, srv.mobs.list[mi].b.pos.z, &s);
}

/// 말에서 내리기
pub fn dismount_horse(srv: &mut Server, mi: usize, buck: bool) {
    let horse_eid = srv.mobs.list[mi].eid;
    let Some(rider) = horse_ref(&srv.mobs.list[mi]).and_then(|a| a.rider) else { return };
    if let Some(a) = horse_mut(&mut srv.mobs.list[mi]) {
        a.rider = None;
        a.steer = (0.0, 0.0, false);
    }
    if let Some(pi) = srv.players.iter().position(|p| p.eid == rider) {
        srv.players[pi].vehicle = None;
        srv.players[pi].steer = (0.0, 0.0, false);
        // 말 옆으로 내린다
        let (hx, hy, hz, yaw) = (srv.mobs.list[mi].b.pos.x, srv.mobs.list[mi].b.pos.y, srv.mobs.list[mi].b.pos.z, srv.mobs.list[mi].yaw);
        let (ox, oz) = ((yaw.to_radians()).sin() as f64, (yaw.to_radians()).cos() as f64);
        srv.players[pi].x = hx + ox * 1.2;
        srv.players[pi].y = hy;
        srv.players[pi].z = hz + oz * 1.2;
        srv.teleport(pi, None);
    }
    let mut o = Out::id(0x1B);
    o.i32(rider).i32(-1).u8(0);
    super::broadcast_near(srv, srv.mobs.list[mi].b.pos.x, srv.mobs.list[mi].b.pos.z, &o);
    if buck {
        // tp.cW() makeHorseRear: 떨굴 때 일어선다 (그 뒤 tp.i 가 깃발을 내린다)
        set_rear(&mut srv.mobs.list[mi]);
        let mut s = Out::id(0x1A);
        s.i32(horse_eid).i8(6);
        super::broadcast_near(srv, srv.mobs.list[mi].b.pos.x, srv.mobs.list[mi].b.pos.z, &s);
        super::sound(srv, "mob.horse.angry", srv.mobs.list[mi].b.pos.x, srv.mobs.list[mi].b.pos.y, srv.mobs.list[mi].b.pos.z, 0.8, 1.0);
    }
}

/// sd EntityAIHorseTame: 안 탄 말이 50틱마다 100분의 temper 로 길들거나 buck
pub fn horse_needs_taming(m: &Mob) -> bool {
    horse_ref(m).is_some_and(|a| !a.tamed && a.rider.is_some())
}

pub fn horse_tame_tick(m: &mut Mob, fx: &mut Vec<Fx>) {
    if m.kind != Kind::Horse {
        return;
    }
    let (tamed, rider, temper) = match horse_ref(m) {
        Some(a) => (a.tamed, a.rider, a.temper),
        None => return,
    };
    if tamed || rider.is_none() {
        return;
    }
    let tick = m.ticks;
    if tick % 50 != 0 {
        return;
    }
    if m.rng.next_int_n(100) < temper {
        if let Some(a) = horse_mut(m) {
            a.tamed = true;
        }
        // ---- isrv12b ---- sd: 탄 사람이 플레이어면 m.x tame_animal
        if crate::v1122::blocks::on() {
            if let Some(r) = rider {
                crate::v1122::advance::queue(crate::v1122::advance::Who::Eid(r), crate::v1122::advance::Ev::Tamed(crate::v1122::advance::Ent::mob(m)));
            }
        }
        m.meta_dirty = true;
        fx.push(Fx::Status { eid: m.eid, status: 7 });
    } else {
        if let Some(a) = horse_mut(m) {
            a.temper = (a.temper + 5).min(100);
        }
        // tp.cW(): 길들이기 실패로 떨굴 때 일어선다
        set_rear(m);
        fx.push(Fx::Dismount { eid: m.eid });
    }
}

/// 말 탄 채 이동 (tp.g). true 면 기본 이동을 건너뛴다
pub fn custom_move(m: &mut Mob, c: &Ctx) -> bool {
    if m.kind != Kind::Horse {
        return false;
    }
    let (rider, saddle, jump_strength, steer, jump_power) = match horse_ref(m) {
        Some(a) => (a.rider, a.saddle, a.jump_strength, a.steer, a.jump_power),
        None => return false,
    };
    let Some(rider) = rider else { return false };
    let Some(r) = c.ent(rider) else { return false };
    if !saddle {
        return false;
    }
    let ryaw = r.yaw;
    m.yaw = ryaw;
    m.head_yaw = ryaw;
    // tp.g: this.aK = this.aI = this.y (rotationYawHead·renderYawOffset ← 탄 사람 yaw)
    m.body_yaw = ryaw;
    // tp.g: strafe = 탄 사람 moveStrafing × 0.5, forward = 탄 사람 moveForward (0 이하면 ×0.25)
    let (side, forward, _jumping) = steer;
    let mut f = forward;
    let s = side * 0.5;
    if f <= 0.0 {
        f *= 0.25;
    }
    // 점프 (tp.g: this.br > 0 && !cv() && this.C — C0B 로 받은 세기만 본다. C0C 의 jump 깃발 아님)
    let power = jump_power;
    // cv() = isInWater 만 (용암은 정품도 이 갈래를 막지 않는다)
    if power > 0.0 && !m.b.in_water && m.b.on_ground {
        m.b.vel.y = jump_strength * power as f64;
        // pe.j 점프 강화: (단계 + 1) × 0.1
        if let Some(amp) = crate::potion::amplifier(rider, 8) {
            m.b.vel.y += (amp + 1) as f64 * 0.1;
        }
        m.b.air_borne = true;
        m.track.air_borne = true;
        if f > 0.0 {
            let rad = (ryaw as f64).to_radians();
            m.b.vel.x += -0.4 * rad.sin() * power as f64;
            m.b.vel.z += 0.4 * rad.cos() * power as f64;
            m.pending_sounds.push(("mob.horse.jump", 0.4, 1.0));
        }
        if let Some(a) = horse_mut(m) {
            a.jump_power = 0.0;
        }
    }
    m.ai_speed = m.attrs.speed as f32;
    m.move_forward = f;
    m.move_strafe = s;
    let (yaw, sp) = (m.yaw, m.attrs.speed as f32);
    // tp.g: jumpMovementFactor = getAIMoveSpeed() × 0.1
    m.b.move_with_heading(c.w, yaw, s, f, sp, sp * 0.1);
    // tp.g 끝: this.C(땅) 이면 br = 0 — 공중에서 받은 세기는 착지 틱에 버린다
    if m.b.on_ground {
        if let Some(a) = horse_mut(m) {
            a.jump_power = 0.0;
        }
    }
    true
}

/// 말 위 탑승자의 자리를 말에 맞춘다 (tp.al updateRidden). mob::tick 끝에서 부른다
pub fn after_mobs(srv: &mut Server) {
    for mi in 0..srv.mobs.list.len() {
        if srv.mobs.list[mi].kind != Kind::Horse || srv.mobs.list[mi].removed {
            continue;
        }
        let Some(rider) = horse_ref(&srv.mobs.list[mi]).and_then(|a| a.rider) else { continue };
        let Some(pi) = srv.players.iter().position(|p| p.eid == rider) else { continue };
        let (hx, hy, hz, yaw, dead, height, rear) = {
            let m = &srv.mobs.list[mi];
            let rear = horse_ref(m).map(|a| a.prev_rear).unwrap_or(0.0);
            (m.b.pos.x, m.b.pos.y, m.b.pos.z, m.body_yaw, !m.alive(), m.b.height, rear)
        };
        // ---- c1102 ---- 죽는 중(deathTime < 20)인 말도 정품은 isDead(I) 가 아니라 pk.ak updateRidden 이 계속 기수를 태운다
        // (pk.java:1207-1215). 예전에는 체력 0 이 되자마자 dismount_horse(S1B −1 + 옆으로 S08) 했다 — 정품에는 없는 내리기.
        let _ = dead;
        let p = &mut srv.players[pi];
        // tp.al updateRiderPosition: pk.al 이 (s, t + an() + am(), u) 에 놓고,
        // 일어서기(bK > 0)면 앞으로 0.7F·bK·sin/cos(renderYawOffset), 위로 0.15F·bK.
        // an() = 높이 × 0.75 (말 1.6 → 1.2), wn.am() = −0.35 → 설 때 발 높이 +0.85.
        let rad = (yaw as f64).to_radians();
        let fwd = 0.7 * rear as f64;
        let up = 0.15 * rear as f64;
        let (nx, ny, nz) = (
            hx + fwd * rad.sin(),
            hy + height as f64 * 0.75 - 0.35 + up,
            hz - fwd * rad.cos(),
        );
        let jump = (p.x - nx).abs() > 4.0 || (p.y - ny).abs() > 4.0 || (p.z - nz).abs() > 4.0;
        p.x = nx;
        p.y = ny;
        p.z = nz;
        // 탄 사람의 yaw·pitch 는 건드리지 않는다 (정품 tp.al 은 탄 사람의 renderYawOffset 만
        // 말 것을 따라가게 한다). 매 틱 S08 을 보내면 클라가 카메라를 그 각도로 되돌려
        // 말 타고 움직이는 동안 시점이 고정된다 — 큰 이동(텔레포트)만 알린다.
        p.on_ground = true;
        if jump {
            let mut o = Out::id(0x08);
            o.f64(nx).f64(ny).f64(nz).f32(p.yaw).f32(p.pitch).u8(0);
            p.conn.send(o);
        }
        // 달리기/웅크림 입력은 말에 (tp.g: aZ/ba)
        let steer = p.steer;
        if let Some(a) = horse_mut(&mut srv.mobs.list[mi]) {
            a.steer = (steer.0, steer.1, steer.2);
        }
    }
    // 말이 세계에서 빠졌는데(정품 isDead) 기수만 남으면 푼다 — 정품 World.updateEntities (adm.java:1130-1139):
    // `if (m.I || m.l != this) { m.l = null; m = null; }` 뿐, dismountEntity·S1B·S08 없음. 클라는 S13 의 removeEntity →
    // pr.a(null) 로 스스로 푼다. ---- c1102 ---- 예전엔 S1B −1 을 보냈다(정품에 없는 패킷) → 뺌.
    // 수레·보트는 여기서 건드리지 않는다 (vehicle.rs riders 가 맡는다).
    let gone: Vec<i32> = srv
        .players
        .iter()
        .filter_map(|p| p.vehicle)
        .filter(|v| {
            let cart_or_boat = crate::vehicle::with(|s| {
                s.carts.iter().any(|c| c.eid == *v && !c.removed) || s.boats.iter().any(|b| b.eid == *v && !b.removed)
            });
            // ---- mods v7 몸 ---- 모드 몹(V5) 탈것은 v7::after_mobs 가 맡는다
            !cart_or_boat && !srv.mobs.list.iter().any(|m| m.eid == *v && matches!(m.kind, Kind::Horse | Kind::Pig | Kind::V5) && !m.removed)
        })
        .collect();
    for v in gone {
        if let Some(pi) = srv.players.iter().position(|p| p.vehicle == Some(v)) {
            srv.players[pi].vehicle = None;
            srv.players[pi].steer = (0.0, 0.0, false);
        }
    }
}

/// C0C SteerVehicle (lf.a(float,float,boolean,boolean))
pub fn steer(srv: &mut Server, i: usize, side: f32, forward: f32, jumping: bool, sneaking: bool) {
    if !(-1.0..=1.0).contains(&side) || !(-1.0..=1.0).contains(&forward) {
        return;
    }
    let p = &mut srv.players[i];
    p.steer = (side, forward, jumping);
    p.sneaking = sneaking;
    let Some(v) = p.vehicle else { return };
    // ---- mods v7 몸 ---- 모드 몹 탈것: 입력 기록·웅크려 내리기
    if crate::v7::steer(srv, i, side, forward, jumping, sneaking) {
        return;
    }
    // 수레·보트 조종 (rs-vehicle)
    if crate::vehicle::steer(srv, i, side, forward, jumping, sneaking) {
        return;
    }
    if sneaking {
        // 웅크리면 내린다
        if let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == v && m.kind == Kind::Horse) {
            dismount_horse(srv, mi, false);
        }
        // 돼지: wn.ak 웅크림 → pr.a(null) (pig.rs)
        if let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == v && m.kind == Kind::Pig) {
            super::pig::dismount(srv, mi);
        }
        return;
    }
    if let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == v && m.kind == Kind::Horse) {
        if let Some(a) = horse_mut(&mut srv.mobs.list[mi]) {
            a.steer = (side, forward, jumping);
        }
    }
}

/// 0x0B 동작 5 (말 점프 세기 int 0..100) → tp.v(int)
pub fn jump_power(srv: &mut Server, i: usize, power: i32) {
    let Some(v) = srv.players[i].vehicle else { return };
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == v && m.kind == Kind::Horse) else { return };
    let mut saddled = false;
    if let Some(a) = horse_mut(&mut srv.mobs.list[mi]) {
        if a.saddle {
            saddled = true;
            a.jump_charge = power.clamp(0, 100);
            a.jump_power = if power >= 90 { 1.0 } else { 0.4 + 0.4 * power as f32 / 90.0 };
        }
    }
    // tp.v(int): 안장이 있으면 bG = true, dh() → 일어서기
    if saddled {
        set_rear(&mut srv.mobs.list[mi]);
    }
}

/// 1.12.2 0x15 동작 6 (STOP_JUMP_WITH_HORSE): 말 점프 충전/일어서기 해제
pub fn stop_jump(srv: &mut Server, i: usize) {
    let Some(v) = srv.players[i].vehicle else { return };
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == v && m.kind == Kind::Horse) else { return };
    let mut changed = false;
    if let Some(a) = horse_mut(&mut srv.mobs.list[mi]) {
        if a.jump_charge != 0 || a.jump_power != 0.0 || a.rear_timer != 0 {
            a.jump_charge = 0;
            a.jump_power = 0.0;
            a.rear_timer = 0;
            changed = true;
        }
    }
    if changed {
        srv.mobs.list[mi].meta_dirty = true;
    }
}

/// 아기 말은 부모의 종류·변종을 물려받는다 (tp.a(ph): 9/10 확률로 색, 5/5 확률로 무늬)
pub fn horse_child(parent: &Mob, baby: &mut Mob) {
    if parent.kind != Kind::Horse {
        return;
    }
    let (ty, variant, jump, speed, health) = match horse_ref(parent) {
        Some(a) => (a.horse_type, a.horse_variant, a.jump_strength, parent.attrs.speed, parent.attrs.max_health),
        None => return,
    };
    if let Some(a) = horse_mut(baby) {
        a.horse_type = ty;
        a.horse_variant = variant;
        a.jump_strength = jump;
    }
    baby.attrs.speed = speed;
    baby.attrs.max_health = health;
    baby.health = health as f32;
}

// ───────── 저장·메타 ─────────

pub fn read_nbt(t: &Compound, m: &mut Mob) {
    if m.kind == Kind::Witch {
        return;
    }
    if let Some(a) = horse_mut(m) {
        a.horse_type = t.int("Type") as i32;
        a.horse_variant = t.int("Variant") as i32;
        a.tamed = t.boolean("Tame");
        a.chest = t.boolean("ChestedHorse");
        a.temper = t.int("Temper") as i32;
        a.eating = t.boolean("EatingHaystack");
        a.bred = t.boolean("Bred");
        a.age = t.int("Age") as i32;
        a.in_love = t.int("InLove") as i32;
        // tp.a(dn): SaddleItem·ArmorItem 은 아이템 태그, 상자면 Items 목록 (Slot 2..16)
        let old_saddle = t.boolean("SaddleItem") || t.boolean("Saddle");
        let old_armor = t.int("ArmorItem") as i32;
        a.items = vec![None; if a.chest { 17 } else { 2 }];
        if let Some(s) = t.compound("SaddleItem") {
            a.items[0] = Item::from_nbt(s);
        }
        if let Some(s) = t.compound("ArmorItem") {
            a.items[1] = Item::from_nbt(s);
        }
        for tag in t.list("Items") {
            let Some(it) = tag.compound() else { continue };
            let slot = (it.int("Slot") & 255) as usize;
            if slot < a.items.len() {
                a.items[slot] = Item::from_nbt(it);
            }
        }
        // 예전 저장(안장·갑옷을 Byte/Int 로만 적던 것)도 읽는다
        if a.items[0].is_none() && old_saddle {
            a.items[0] = Some(Item::new(329, 1, 0));
        }
        if a.items[1].is_none() && (1..=3).contains(&old_armor) {
            a.items[1] = Some(Item::new([0, 417, 418, 419][old_armor as usize], 1, 0));
        }
        a.saddle = a.items[0].is_some();
        a.armor = match a.items[1].as_ref().map(|it| it.id) {
            Some(417) => 1,
            Some(418) => 2,
            Some(419) => 3,
            _ => 0,
        };
    }
    if m.kind == Kind::Ocelot {
        if let Extra::Animal(a) = &mut m.x {
            a.color = (t.int("CatType") & 3) as u8;
            a.tamed = t.boolean("Tame");
            a.sitting = t.boolean("Sitting");
            a.owner = super::more::parse_uuid(t.str("OwnerUUID"));
        }
    }
    if m.kind == Kind::Rabbit {
        if let Extra::Animal(a) = &mut m.x {
            a.color = (t.int("RabbitType") & 255) as u8;
            a.eat_timer = t.int("MoreCarrotTicks") as i32;
        }
    }
}

pub fn write_nbt(m: &Mob, t: &mut Compound) {
    if m.kind == Kind::Witch {
        return;
    }
    if let Some(a) = horse_ref(m) {
        t.set("Type", Tag::Int(a.horse_type));
        t.set("Variant", Tag::Int(a.horse_variant));
        t.set("Tame", Tag::Byte(a.tamed as i8));
        t.set("ChestedHorse", Tag::Byte(a.chest as i8));
        t.set("EatingHaystack", Tag::Byte(a.eating as i8));
        t.set("Bred", Tag::Byte(a.bred as i8));
        t.set("Temper", Tag::Int(a.temper));
        // tp.b(dn): 안장·갑옷은 아이템 태그, 상자면 Items 목록
        if let Some(it) = a.items.first().and_then(|x| x.as_ref()) {
            t.set("SaddleItem", Tag::Compound(it.to_nbt(None)));
        }
        if let Some(it) = a.items.get(1).and_then(|x| x.as_ref()) {
            t.set("ArmorItem", Tag::Compound(it.to_nbt(None)));
        }
        if a.chest {
            let list: Vec<Tag> = a
                .items
                .iter()
                .enumerate()
                .skip(2)
                .filter_map(|(k, it)| it.as_ref().map(|it| Tag::Compound(it.to_nbt(Some(k as i8)))))
                .collect();
            t.set("Items", Tag::List(10, list));
        }
        t.set("Age", Tag::Int(a.age));
        t.set("InLove", Tag::Int(a.in_love));
    }
    if m.kind == Kind::Ocelot {
        if let Extra::Animal(a) = &m.x {
            t.set("CatType", Tag::Int(a.color as i32));
            t.set("Tame", Tag::Byte(a.tamed as i8));
            t.set("Sitting", Tag::Byte(a.sitting as i8));
            t.set("OwnerUUID", Tag::Str(a.owner.map(super::more::uuid_str).unwrap_or_default()));
        }
    }
    if m.kind == Kind::Rabbit {
        if let Extra::Animal(a) = &m.x {
            t.set("RabbitType", Tag::Int(a.color as i32));
            t.set("MoreCarrotTicks", Tag::Int(a.eat_timer));
        }
    }
}

/// DataWatcher (마녀 21 마시는 중, 말 16 깃발·19 종류·20 변종·22 갑옷)
pub fn write_meta(o: &mut Out, m: &Mob) {
    match &m.x {
        Extra::More(super::more::MoreExtra::Witch(w)) => {
            o.u8(21).i8((w.drinking > 0) as i8);
        }
        Extra::Animal(a) if m.kind == Kind::Horse => {
            // tp.c(int,bool): 2 길듦, 4 안장, 8 상자, 16 번식됨, 32 건초 먹기,
            // 64 일어서기(bD), 128 입 벌림(bC)
            // 키 = (형식 << 5) | 번호. int 는 형식 2 — byte 로 쓰면 정품 클라가 DataWatcher 를 잘못 읽고
            // "readerIndex … exceeds writerIndex" 로 끊긴다
            // tp.h: 16 Integer·19 Byte·20 Integer·22 Integer — 헤더에 종류를 꼭 넣는다
            o.u8((2 << 5) | 16).i32(horse_flags(a));
            o.u8(19).i8(a.horse_type as i8);
            o.u8((2 << 5) | 20).i32(a.horse_variant);
            o.u8((2 << 5) | 22).i32(a.armor);
        }
        Extra::Animal(a) if m.kind == Kind::Ocelot => {
            // ts.h: 16 Byte(앉음·길듦), 17 String(주인), 18 Byte(종류)
            o.u8(16).i8((a.sitting as i8) | if a.tamed { 4 } else { 0 });
            o.u8((4 << 5) | 17).string(&a.owner.map(super::more::uuid_str).unwrap_or_default());
            o.u8(18).i8(a.color as i8);
        }
        Extra::Animal(a) if m.kind == Kind::Rabbit => {
            o.u8(18).i8(a.color as i8);
        }
        _ => {}
    }
}

// ───────── 스폰·소리·떨굼 ─────────

/// ts.a(ok, pu): 1/7 로 아기 두 마리를 같은 자리에 (나이 -24000)
pub fn after_initial_spawn(srv: &mut Server, m: &mut Mob) {
    if m.kind != Kind::Ocelot || m.rng.next_int_n(7) != 0 {
        return;
    }
    let (x, y, z, yaw) = (m.b.pos.x, m.b.pos.y, m.b.pos.z, m.yaw);
    for _ in 0..2 {
        let seed = srv.mobs.rng().next_long();
        let mut baby = Mob::new(Kind::Ocelot, x, y, z, seed);
        baby.place(x, y, z, yaw, 0.0);
        baby.set_age(-24000);
        super::add(srv, baby);
    }
}

/// ts.C canDespawn: 길들지 않은 오셀롯은 2400틱 넘으면 사라진다
pub fn can_despawn(m: &Mob) -> bool {
    m.kind == Kind::Ocelot && !matches!(&m.x, Extra::Animal(a) if a.tamed) && m.ticks > 2400
}

/// ts.bR: 2/3, ts.bS: 바다 높이 위 + 발밑 풀/나뭇잎
pub fn can_spawn_here(m: &mut Mob, c: &Ctx) -> Option<bool> {
    match m.kind {
        Kind::Ocelot => {
            if m.rng.next_int_n(3) == 0 {
                return Some(false);
            }
            let (x, y, z) = (floor(m.b.pos.x), floor(m.b.bb.min.y), floor(m.b.pos.z));
            let below = c.block(x, y - 1, z) >> 4;
            Some(y >= 63 && (below == 2 || below == 18))
        }
        _ => None,
    }
}

/// 마녀는 소리가 전부 null (wd.z/bo/bp)
pub fn living_sound(m: &mut Mob) -> Option<&'static str> {
    match m.kind {
        Kind::Witch => None,
        Kind::Ocelot => {
            if let Extra::Animal(a) = &m.x {
                if a.tamed {
                    if a.sitting && m.rng.next_int_n(4) != 0 {
                        return Some("mob.cat.purr");
                    }
                    return Some(if m.rng.next_int_n(4) == 0 { "mob.cat.purreow" } else { "mob.cat.meow" });
                }
            }
            Some("")
        }
        _ => None,
    }
}

/// wd.b(boolean, int) 마녀 떨굼: glowstone·sugar·redstone·spider eye·glass bottle·gunpowder·stick
pub fn drop_few(m: &mut Mob, _hit: bool, looting: i32, fx: &mut Vec<Fx>) -> bool {
    if m.kind != Kind::Witch {
        return false;
    }
    const ITEMS: [i16; 8] = [348, 353, 331, 375, 374, 289, 280, 280];
    let n = m.rng.next_int_n(3) + 1;
    for _ in 0..n {
        let mut k = m.rng.next_int_n(3);
        let it = ITEMS[m.rng.next_int_n(ITEMS.len() as i32) as usize];
        if looting > 0 {
            k += m.rng.next_int_n(looting + 1);
        }
        for _ in 0..k {
            fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: Item::new(it, 1, 0), vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
        }
    }
    true
}

/// 말 떨굼 (tp.A = 가죽 0~2, cX = 안장·갑옷)
pub fn horse_drop(m: &mut Mob, looting: i32, fx: &mut Vec<Fx>) -> bool {
    if m.kind != Kind::Horse {
        return false;
    }
    let n = m.rng.next_int_n(3) + m.rng.next_int_n(1 + looting);
    for _ in 0..n {
        fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: Item::new(334, 1, 0), vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
    }
    // tp.cX(): 말 인벤토리(안장·갑옷·상자)를 전부 떨군다
    let items: Vec<Item> = match &mut m.x {
        Extra::Animal(a) => a.items.drain(..).flatten().collect(),
        _ => Vec::new(),
    };
    for it in items {
        fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: it, vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
    }
    true
}

/// 토끼 떨굼 (tu.b): 가죽 0~1+looting, 익힌/날 토끼고기 0~1
pub fn rabbit_drop(m: &mut Mob, looting: i32, fx: &mut Vec<Fx>) -> bool {
    if m.kind != Kind::Rabbit {
        return false;
    }
    let n = m.rng.next_int_n(2) + m.rng.next_int_n(1 + looting);
    for _ in 0..n {
        fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: Item::new(415, 1, 0), vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
    }
    let n = m.rng.next_int_n(2);
    let cooked = m.fire > 0;
    for _ in 0..n {
        fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: Item::new(if cooked { 412 } else { 411 }, 1, 0), vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
    }
    true
}

/// 토끼 경험치 (tu.br: 킬러 8, 아니면 기본)
pub fn xp(m: &Mob) -> Option<i32> {
    (m.kind == Kind::Rabbit).then(|| {
        if let Extra::Animal(a) = &m.x {
            if a.color == 99 {
                return 8;
            }
        }
        1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn horse(seed: i64) -> Mob {
        let mut m = Mob::new(Kind::Horse, 0.0, 64.0, 0.0, seed);
        m.eid = 9;
        m
    }

    fn animal(m: &Mob) -> &super::super::Animal {
        match &m.x {
            Extra::Animal(a) => a,
            _ => panic!("말이 Animal 이 아님"),
        }
    }

    /// tp.c(int,boolean) 깃발 16 비트 — write_meta 와 같은 함수
    #[test]
    fn horse_flag_bits_match_vanilla() {
        let mut a = super::super::Animal::default();
        assert_eq!(horse_flags(&a), 0);
        a.tamed = true;
        assert_eq!(horse_flags(&a), 2);
        a.saddle = true;
        assert_eq!(horse_flags(&a), 2 | 4);
        a.chest = true;
        assert_eq!(horse_flags(&a), 2 | 4 | 8);
        a.bred = true;
        assert_eq!(horse_flags(&a), 2 | 4 | 8 | 16);
        a.eating = true;
        assert_eq!(horse_flags(&a), 2 | 4 | 8 | 16 | 32);
        a.rear_timer = 1;
        assert_eq!(horse_flags(&a), 2 | 4 | 8 | 16 | 32 | 64);
        a.mouth_timer = 1;
        assert_eq!(horse_flags(&a), 254);
        // 비트 7 은 i8 이 아니라 i32 로 계산한다 (128 이 음수로 새지 않게)
        assert!(horse_flags(&a) & 128 != 0);
    }

    /// tp.t_: 입은 30틱, 일어서기는 20틱 뒤에 내려간다
    #[test]
    fn horse_timers_expire() {
        let mut m = horse(1);
        set_mouth(&mut m);
        set_rear(&mut m);
        assert_eq!(horse_flags(animal(&m)) & 192, 192);
        for _ in 0..19 {
            assert!(!horse_timers(&mut m));
        }
        assert!(horse_timers(&mut m), "20번째 틱에 일어서기 꺼짐");
        assert_eq!(horse_flags(animal(&m)) & 64, 0, "20틱 뒤 일어서기 꺼짐");
        assert_eq!(horse_flags(animal(&m)) & 128, 128);
        for _ in 0..9 {
            assert!(!horse_timers(&mut m));
        }
        assert!(horse_timers(&mut m), "30번째 틱에 입 닫힘");
        assert_eq!(horse_flags(animal(&m)) & 128, 0, "30틱 뒤 입 닫힘");
    }

    /// tp.dh() 는 일어서면서 먹기를 끈다 (tp.s(true) → r(false))
    #[test]
    fn horse_rear_stops_eating() {
        let mut m = horse(2);
        if let Some(a) = horse_mut(&mut m) {
            a.eating = true;
        }
        assert_eq!(horse_flags(animal(&m)) & 32, 32);
        set_rear(&mut m);
        assert_eq!(horse_flags(animal(&m)) & 32, 0);
        assert_eq!(horse_flags(animal(&m)) & 64, 64);
    }

    /// tp.bo(): 맞으면 입을 벌리고 1/3 확률로 일어선다
    #[test]
    fn horse_hurt_sets_mouth_and_sometimes_rear() {
        let mut mouth = 0;
        let mut rear = 0;
        for seed in 0..40 {
            let mut m = horse(seed);
            horse_on_hurt(&mut m);
            if horse_flags(animal(&m)) & 128 != 0 {
                mouth += 1;
            }
            if horse_flags(animal(&m)) & 64 != 0 {
                rear += 1;
            }
        }
        assert_eq!(mouth, 40, "맞으면 항상 입을 벌린다");
        assert!(rear > 0 && rear < 40, "1/3 확률이라 0 도 40 도 아니어야: {rear}");
    }

    /// tp.z(): 우는 소리에서 1/10 확률로 일어선다
    #[test]
    fn horse_living_sometimes_rears() {
        let mut rear = 0;
        for seed in 0..80 {
            let mut m = horse(seed);
            horse_on_living(&mut m);
            if horse_flags(animal(&m)) & 64 != 0 {
                rear += 1;
            }
        }
        assert!(rear > 0 && rear < 80, "1/10 확률: {rear}");
    }
}

#[cfg(test)]
mod meta_key_tests {
    /// DataWatcher 목록을 정품 xf.b(em) 처럼 읽는다: 키 바이트의 형식에 맞는 크기만큼 건너뛴다.
    /// 형식이 틀리면 끝(0x7F)에 정확히 닿지 않는다.
    fn walk(b: &[u8]) -> Result<Vec<(u8, u8)>, String> {
        let mut i = 0;
        let mut out = Vec::new();
        loop {
            let k = *b.get(i).ok_or("끝 없음")?;
            i += 1;
            if k == 0x7F {
                return if i == b.len() { Ok(out) } else { Err(format!("0x7F 뒤 {} 바이트 남음", b.len() - i)) };
            }
            let (t, n) = (k >> 5, k & 31);
            i += match t {
                0 => 1,
                1 => 2,
                2 | 3 => 4,
                4 => {
                    let (mut v, mut s) = (0usize, 0);
                    loop {
                        let x = *b.get(i).ok_or("문자열 길이")?;
                        i += 1;
                        v |= ((x & 0x7F) as usize) << s;
                        s += 7;
                        if x & 0x80 == 0 {
                            break;
                        }
                    }
                    v
                }
                6 | 7 => 12,
                _ => return Err(format!("형식 {t}")),
            };
            if i > b.len() {
                return Err(format!("칸 {n} 이 끝을 넘음"));
            }
            out.push((n, t));
        }
    }

    #[test]
    fn horse_and_ocelot_meta_types_match_vanilla() {
        for kind in [super::Kind::Horse, super::Kind::Ocelot] {
            let m = crate::mob::Mob::new(kind, 0.0, 64.0, 0.0, 1);
            let mut o = crate::proto::Out::default();
            crate::mob::track::write_meta(&mut o, &m);
            let got = walk(&o.0).unwrap_or_else(|e| panic!("{kind:?}: {e}"));
            let ty = |n: u8| got.iter().find(|x| x.0 == n).map(|x| x.1);
            if kind == super::Kind::Horse {
                // tp.h(): 16 int, 19 byte, 20 int, 22 int
                assert_eq!((ty(16), ty(19), ty(20), ty(22)), (Some(2), Some(0), Some(2), Some(2)));
            } else {
                // ts.h(): 16 byte, 17 string, 18 byte
                assert_eq!((ty(16), ty(17), ty(18)), (Some(0), Some(4), Some(0)));
            }
        }
    }
}
