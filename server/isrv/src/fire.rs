//! 불 블록 51 (정품 agv BlockFire): 예약 틱·무작위 틱 공통 updateTick(b), onBlockAdded(c), onNeighborBlockChange(a).
//! 불붙는 정도(encouragement, agv.T)·타는 정도(flammability, agv.U) 표는 정품 jar 에서 agv.l() init 뒤 두 Map 을 직접 읽은 값.
//!
//! 정품 그대로 옮긴 버릇: (1) canPlaceBlockAt 이 거짓이라 공기로 바꾼 뒤에도 같은 틱 안에서 나이를 올리며 flag 4 로
//! 다시 불을 놓는다(agv.b 첫 줄 뒤 return 이 없다). (2) 나이·확률은 그 틱 처음 읽은 나이(☃xx)로 계산한다.

use crate::randtick::{can_rain_at, solid_top};
use crate::server::Server;
use crate::tick;

const FIRE: u16 = 51;

/// (블록 id, encouragement T, flammability U) — agv.l()
const TABLE: &[(u16, i32, i32)] = &[
    (5, 5, 20), (17, 5, 5), (18, 30, 60), (31, 60, 100), (32, 60, 100), (35, 30, 60), (37, 60, 100), (38, 60, 100), (46, 15, 100), (47, 30, 20),
    (53, 5, 20), (85, 5, 20), (106, 15, 100), (107, 5, 20), (125, 5, 20), (126, 5, 20), (134, 5, 20), (135, 5, 20), (136, 5, 20), (161, 30, 60),
    (162, 5, 5), (170, 60, 20), (171, 60, 20), (173, 5, 5), (175, 60, 100), (183, 5, 20), (184, 5, 20), (185, 5, 20), (186, 5, 20), (187, 5, 20),
    (188, 5, 20), (189, 5, 20), (190, 5, 20), (191, 5, 20), (192, 5, 20),
];

/// agv.d(afh) encouragement (---- engfix ---- v5 모드 블록 = 정의 `fire_spread`)
pub fn encouragement(id: u16) -> i32 {
    if id >= crate::v5::BLOCK_MIN {
        return crate::v5::block::def(id).filter(|d| !d.missing).map(|d| d.fire_spread).unwrap_or(0);
    }
    TABLE.iter().find(|r| r.0 == id).map(|r| r.1).unwrap_or(0)
}

/// agv.c(afh) flammability (---- engfix ---- v5 모드 블록 = 정의 `flammability`)
pub fn flammability(id: u16) -> i32 {
    if id >= crate::v5::BLOCK_MIN {
        return crate::v5::block::def(id).filter(|d| !d.missing).map(|d| d.flammability).unwrap_or(0);
    }
    TABLE.iter().find(|r| r.0 == id).map(|r| r.2).unwrap_or(0)
}

/// ---- engfix ---- getMaterial() == air: mob/blocks 표는 v5 번호를 공기(0)로 읽어 불이 모드 블록 칸에 번져 덮었다
fn is_air_cell(state: u16) -> bool {
    crate::randtick::mat_cell(state) == b'a'
}

fn id_at(srv: &Server, x: i32, y: i32, z: i32) -> u16 {
    srv.world.get(x, y, z) >> 4
}

/// agv.e(adq, cj) — 그 칸 블록이 불을 북돋우나
fn catches(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    encouragement(id_at(srv, x, y, z)) > 0
}

/// cq.values() 순서: 아래·위·북·남·서·동
const FACES: [(i32, i32, i32); 6] = [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)];

/// agv.f(adm, cj) canNeighborCatchFire
fn neighbor_catches(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    FACES.iter().any(|&(dx, dy, dz)| catches(srv, x + dx, y + dy, z + dz))
}

/// agv.m(adm, cj) getNeighborEncouragement (공기 칸만)
fn neighbor_encouragement(srv: &Server, x: i32, y: i32, z: i32) -> i32 {
    if !is_air_cell(srv.world.get(x, y, z)) {
        return 0;
    }
    FACES.iter().map(|&(dx, dy, dz)| encouragement(id_at(srv, x + dx, y + dy, z + dz))).max().unwrap_or(0)
}

/// agv.d(adm, cj) canPlaceBlockAt
pub fn can_place(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    solid_top(srv, x, y - 1, z) || neighbor_catches(srv, x, y, z)
}

/// agv.e(adm, cj) canDie: 이 칸이나 서·동·북·남에 비
fn rained_on(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    can_rain_at(srv, x, y, z) || can_rain_at(srv, x - 1, y, z) || can_rain_at(srv, x + 1, y, z) || can_rain_at(srv, x, y, z - 1) || can_rain_at(srv, x, y, z + 1)
}

/// agv.a(adm) tickRate = 30
fn schedule(srv: &mut Server, x: i32, y: i32, z: i32) {
    let d = 30 + srv.mobs.rng().next_int_n(10);
    tick::schedule(srv, x, y, z, FIRE, d as u64);
}

/// agv.c(adm, cj, alz) onBlockAdded — 포탈을 먼저 시도 (엔드가 아니면), 안 되면 받침 검사 후 예약 틱
pub fn on_added(srv: &mut Server, x: i32, y: i32, z: i32) {
    if srv.world.dim > 0 || !crate::portal::try_spawn_fire(srv, x, y, z) {
        if !solid_top(srv, x, y - 1, z) && !neighbor_catches(srv, x, y, z) {
            tick::set_block(srv, x, y, z, 0);
        } else {
            schedule(srv, x, y, z);
        }
    }
}

/// agv.a(adm, cj, alz, afh) onNeighborBlockChange
pub fn neighbor_changed(srv: &mut Server, x: i32, y: i32, z: i32) {
    if !solid_top(srv, x, y - 1, z) && !neighbor_catches(srv, x, y, z) {
        tick::set_block(srv, x, y, z, 0);
    }
}

/// agv.b(adm, cj, alz, Random) updateTick (예약 틱 · 무작위 틱 둘 다)
pub fn update_tick(srv: &mut Server, x: i32, y: i32, z: i32) {
    let state = srv.world.get(x, y, z);
    if state >> 4 != FIRE {
        return;
    }
    if !srv.level.rule_bool("doFireTick") {
        return;
    }
    if !can_place(srv, x, y, z) {
        tick::set_block(srv, x, y, z, 0);
    }
    let below = id_at(srv, x, y - 1, z);
    // 지옥돌 위 / 엔드의 기반암 위 = 영원히 탐
    let forever = below == 87 || (srv.world.dim == 1 && below == 7);
    if !forever && crate::weather::is_raining(srv) && rained_on(srv, x, y, z) {
        tick::set_block(srv, x, y, z, 0);
        return;
    }
    let age = (state & 15) as i32;
    if age < 15 {
        let n = age + srv.mobs.rng().next_int_n(3) / 2;
        // flag 4: 이웃 알림 없음
        tick::set_block_quiet(srv, x, y, z, (FIRE << 4) | n as u16);
    }
    schedule(srv, x, y, z);
    if !forever {
        if !neighbor_catches(srv, x, y, z) {
            if !solid_top(srv, x, y - 1, z) || age > 3 {
                tick::set_block(srv, x, y, z, 0);
            }
            return;
        }
        if !catches(srv, x, y - 1, z) && age == 15 && srv.mobs.rng().next_int_n(4) == 0 {
            tick::set_block(srv, x, y, z, 0);
            return;
        }
    }
    // D(cj) isBlockinHighHumidity: 바이옴 강수 > 0.85
    let humid = {
        let b = srv.world.chunks.get(&(x >> 4, z >> 4)).map(|c| c.biome(x & 15, z & 15)).unwrap_or(1);
        isrv_worldgen::biome::get_or_ocean(if b == 0xFF { 1 } else { b as i32 }).rain > 0.85
    };
    let k = if humid { -50 } else { 0 };
    // 동·서·아래·위·북·남
    catch_fire(srv, x + 1, y, z, 300 + k, age);
    catch_fire(srv, x - 1, y, z, 300 + k, age);
    catch_fire(srv, x, y - 1, z, 250 + k, age);
    catch_fire(srv, x, y + 1, z, 250 + k, age);
    catch_fire(srv, x, y, z - 1, 300 + k, age);
    catch_fire(srv, x, y, z + 1, 300 + k, age);
    let diff = srv.level.difficulty() as i32;
    for dx in -1..=1 {
        for dz in -1..=1 {
            for dy in -1..=4 {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                let mut chance = 100;
                if dy > 1 {
                    chance += (dy - 1) * 100;
                }
                let (tx, ty, tz) = (x + dx, y + dy, z + dz);
                let enc = neighbor_encouragement(srv, tx, ty, tz);
                if enc > 0 {
                    let mut c = (enc + 40 + diff * 7) / (age + 30);
                    if humid {
                        c /= 2;
                    }
                    if c > 0 && srv.mobs.rng().next_int_n(chance) <= c && (!crate::weather::is_raining(srv) || !rained_on(srv, tx, ty, tz)) {
                        let n = (age + srv.mobs.rng().next_int_n(5) / 4).min(15);
                        tick::set_block(srv, tx, ty, tz, (FIRE << 4) | n as u16);
                    }
                }
            }
        }
    }
}

/// agv.a(adm, cj, int, Random, int) catchOnFire
fn catch_fire(srv: &mut Server, x: i32, y: i32, z: i32, chance: i32, age: i32) {
    let old = srv.world.get(x, y, z);
    let f = flammability(old >> 4);
    if srv.mobs.rng().next_int_n(chance) < f {
        if srv.mobs.rng().next_int_n(age + 10) < 5 && !can_rain_at(srv, x, y, z) {
            let n = (age + srv.mobs.rng().next_int_n(5) / 4).min(15);
            tick::set_block(srv, x, y, z, (FIRE << 4) | n as u16);
        } else {
            tick::set_block(srv, x, y, z, 0);
        }
        // ake.d(adm, cj, alz(explode=true)) onBlockDestroyedByPlayer → 불붙은 TNT
        if old >> 4 == 46 {
            crate::tnt::prime_at(srv, x, y, z);
        }
        // ---- engfix ---- v5 모드 블록의 「불이 붙음」 훅 (TNT 자리를 모드가 채운다)
        crate::v5::logic::fire(srv, crate::v5::block::hook::CAUGHT_FIRE, x, y, z, old, 0, 0);
    }
}
