//! 좀비 주민 (we EntityZombie): 치료(we.a(wn) 황금사과 + 나약함 → we.a(int) 치료 시작, we.t_ 남은 시간, we.cr 철창·침대 덤,
//! we.cq 주민으로), 감염(we.a(pr) onKillEntity: 보통·어려움에서 좀비가 주민을 죽이면 좀비 주민으로).

use super::{effects, Extra, Kind, Mob, ZombieKind};
use crate::potion::Effect;
use crate::proto::Out;
use crate::server::Server;

fn zombie_villager(m: &Mob) -> bool {
    matches!(m.x, Extra::Zombie { kind: crate::mob::ZombieKind::Villager, .. })
}

/// we.a(wn) interact: 손에 황금사과(322, 손상 0)·좀비 주민·나약함이면 하나 먹이고 rand(2401)+3600 틱 치료 시작
pub fn interact(srv: &mut Server, i: usize, target: i32) -> bool {
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == target) else { return false };
    let Some(held) = srv.players[i].inv.held_item().cloned() else { return false };
    let m = &srv.mobs.list[mi];
    if !(held.id == 322 && held.damage == 0 && m.kind == Kind::Zombie && zombie_villager(m) && effects::has(m, 18)) {
        return false;
    }
    if !srv.players[i].creative() {
        let p = &mut srv.players[i];
        let h = p.inv.held;
        if let Some(it) = p.inv.main[h].as_mut() {
            it.count -= 1;
            if it.count <= 0 {
                p.inv.main[h] = None;
            }
        }
        srv.send_inventory(i);
    }
    let difficulty = srv.level.difficulty() as i32;
    let m = &mut srv.mobs.list[mi];
    let t = m.rng.next_int_n(2401) + 3600;
    start(m, t, difficulty);
    // ---- isrv12b ---- adu.a(UUID, int) startConverting: conversionStarter (치료 끝에 m.? cured_zombie_villager)
    crate::v1122::advance::cure_started(target, srv.players[i].uuid);
    let mut o = Out::id(0x1A);
    o.i32(target).i8(16);
    super::broadcast_near(srv, srv.mobs.list[mi].b.pos.x, srv.mobs.list[mi].b.pos.z, &o);
    true
}

/// we.a(int) startConversion: 메타 14 = 1, 나약함 빼고 힘(min(난이도−1, 0)) t 틱 (상태 16 은 부른 쪽이 보냄)
pub fn start(m: &mut Mob, t: i32, difficulty: i32) {
    m.convert = Some(t);
    m.meta_dirty = true;
    effects::remove(m, 18);
    effects::add(m, Effect { id: 5, amp: (difficulty - 1).min(0), dur: t, ambient: false, particles: true });
}

/// we.cr getConversionTimeBoost: 1%로 둘레 8×8×8(−4..+3)에서 철창(101)·침대(26)를 14개까지 세어 하나마다 30%로 +1
pub fn boost(m: &mut Mob, block: &dyn Fn(i32, i32, i32) -> u16) -> i32 {
    let mut n = 1;
    if m.rng.next_float() < 0.01 {
        let mut found = 0;
        let (bx, by, bz) = (m.b.pos.x as i32, m.b.pos.y as i32, m.b.pos.z as i32);
        'x: for x in bx - 4..bx + 4 {
            for y in by - 4..by + 4 {
                for z in bz - 4..bz + 4 {
                    if found >= 14 {
                        break 'x;
                    }
                    if matches!(block(x, y, z) >> 4, 101 | 26) {
                        if m.rng.next_float() < 0.3 {
                            n += 1;
                        }
                        found += 1;
                    }
                }
            }
        }
    }
    n
}

/// we.t_ 앞부분: 치료 중이면 시간을 줄이고 0 이하면 true (주민으로 바꿀 차례)
pub fn tick(m: &mut Mob, block: &dyn Fn(i32, i32, i32) -> u16) -> bool {
    let Some(t) = m.convert else { return false };
    let t = t - boost(m, block);
    m.convert = Some(t);
    t <= 0
}

/// we.cq convertToVillager: 같은 자리 주민(onInitialSpawn), 아기면 −24000, 좀비 없앰, NoAI·이름 옮김, 멀미 200, 효과 1017
pub fn convert(srv: &mut Server, eid: i32) {
    if let Some(u) = crate::v1122::advance::cure_starter(eid) {
        if let Some(i) = srv.players.iter().position(|p| p.uuid == u) {
            crate::v1122::advance::cured(srv, i);
        }
    }
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == eid && !m.removed) else { return };
    let z = &srv.mobs.list[mi];
    let (pos, yaw, pitch, child, no_ai, name) = (z.b.pos, z.yaw, z.pitch, z.child(), z.no_ai, z.custom_name.clone());
    let zprof = match z.x {
        Extra::Zombie { profession, .. } => profession,
        _ => 0,
    };
    let seed = srv.mobs.rng().next_long();
    let mut v = Mob::new(Kind::Villager, pos.x, pos.y, pos.z, seed);
    v.place(pos.x, pos.y, pos.z, yaw, pitch);
    super::spawn::on_initial_spawn(srv, &mut v);
    // ---- 1.12 ---- adu.dt(): 주민 ady.g(dp()) — 좀비 주민의 직업을 넘긴다
    if crate::v1122::item::on() {
        super::more::set_profession(&mut v, zprof);
    }
    // wi.cp(): 다음 마을 찾기 때 그 마을 모든 플레이어 명성 +5
    if let Some(st) = super::villager::state_mut(&mut v) {
        st.rep_boost = true;
    }
    if child {
        super::villager::set_age(&mut v, -24000);
    }
    srv.mobs.list[mi].removed = true;
    v.no_ai = no_ai;
    v.custom_name = name;
    effects::add(&mut v, Effect { id: 9, amp: 0, dur: 200, ambient: false, particles: true });
    super::add(srv, v);
    aux(srv, 1017, pos.x as i32, pos.y as i32, pos.z as i32);
}

/// we.a(pr) onKillEntity: 보통·어려움에서 주민을 죽이면 (보통은 반반) 같은 자리에 좀비 주민, 효과 1016
pub fn infect(srv: &mut Server, zombie: i32, villager: i32) {
    let difficulty = srv.level.difficulty();
    if difficulty < 2 {
        return;
    }
    let Some(zi) = srv.mobs.list.iter().position(|m| m.eid == zombie) else { return };
    if difficulty != 3 && srv.mobs.list[zi].rng.next_bool() {
        return;
    }
    let (zpos, ..) = (srv.mobs.list[zi].b.pos, ());
    let Some(vi) = srv.mobs.list.iter().position(|m| m.eid == villager) else { return };
    let v = &srv.mobs.list[vi];
    let (pos, yaw, pitch, child, no_ai, name) = (v.b.pos, v.yaw, v.pitch, v.child(), v.no_ai, v.custom_name.clone());
    let profession = super::more::profession(v);
    let seed = srv.mobs.rng().next_long();
    let mut z = Mob::new(Kind::Zombie, pos.x, pos.y, pos.z, seed);
    z.place(pos.x, pos.y, pos.z, yaw, pitch);
    // o.e(☃) removeEntity — 죽은 주민은 그 자리에서 바로 빠진다 (떨굼·경험치 없음)
    srv.mobs.list[vi].removed = true;
    // ---- 1.12 ---- 정품은 새 adu(좀비 주민)의 onInitialSpawn — 직업 굴림(nextInt(6))이 한 번 일어난 뒤 주민 직업으로 덮인다
    if crate::v1122::item::on() {
        if let Extra::Zombie { kind, .. } = &mut z.x {
            *kind = ZombieKind::Villager;
        }
    }
    super::spawn::on_initial_spawn(srv, &mut z);
    if let Extra::Zombie { kind, child: c, profession: zp } = &mut z.x {
        *kind = ZombieKind::Villager;
        // ---- 1.12 ---- adt 감염: 새 adu.a(주민.dl()) 로 주민 직업을 옮긴다 (1.8.9 좀비 주민은 직업 없음)
        if crate::v1122::item::on() {
            *zp = profession;
        }
        if child {
            *c = true;
        }
    }
    z.refresh_size();
    z.no_ai = no_ai;
    z.custom_name = name;
    super::add(srv, z);
    aux(srv, 1016, zpos.x as i32, zpos.y as i32, zpos.z as i32);
}

fn aux(srv: &Server, id: i32, x: i32, y: i32, z: i32) {
    let mut o = Out::id(0x28);
    o.i32(id).pos(x, y, z).i32(0).bool(false);
    super::broadcast_near(srv, x as f64, z as f64, &o);
}
