//! 1.12 블록의 틱·이웃 규칙 (1.12.2 서버 세계에만 있는 번호라 다른 버전에선 불리지 않는다).
//! 바깥(tick::update · randtick)의 블록 번호 갈래는 여기 한 줄씩만 부른다.
//!
//! | 블록 | 정품 | 언제 |
//! |---|---|---|
//! | 비트 207 | aov.b | 무작위 틱 |
//! | 마그마 213 | arw.b | 무작위 틱 |
//! | 콘크리트 가루 252 | apq.c · apq.a · apq.e | 놓임·이웃 바뀜 |
//! | 흙길 208 | arc.a → b | 이웃 바뀜 |
//! | 서리 얼음 212 | aqt.b · aqt.a · aqt.a(…, boolean) · aro.b | 예약·무작위 틱, 옆 서리 얼음이 없어짐 (---- fix12s-core ----) |
//! | (서리 걷기 마법) | alr.a(vp, amu, et, int) | 플레이어 발 칸이 바뀜 (vp.b(et)) |

use super::blocks;
use crate::randtick;
use crate::server::Server;
use crate::tick;

/// aov.b: 1/3 은 받침 검사만(e), 나머지는 aps.b (최대 나이 3)
pub fn beetroot_random(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    if srv.mobs.rng().next_int_n(3) == 0 {
        randtick::check_and_drop(srv, x, y, z, state);
    } else {
        randtick::check_and_drop(srv, x, y, z, state);
        if randtick::light_neighbors(srv, x, y + 1, z) >= 9 && state & 3 < 3 {
            let f = randtick::growth_chance(srv, blocks::BEETROOTS, x, y, z);
            if srv.mobs.rng().next_int_n((25.0 / f) as i32 + 1) == 0 {
                tick::set_block_quiet(srv, x, y, z, (state & !3) | ((state & 3) + 1));
            }
        }
    }
}

/// EnumParticleTypes.SMOKE_LARGE (fj.m = 12)
pub const PARTICLE_LARGE_SMOKE: i32 = 12;

/// 1.12.2 쉭 소리와 연기 입자(block.fire.extinguish + LARGE_SMOKE) 브로드캐스트
pub fn emit_sizzle(srv: &mut Server, x: f64, y: f64, z: f64, ox: f32, oy: f32, oz: f32, count: i32) {
    let r = srv.mobs.rng();
    let pitch = 2.6 + (r.next_float() - r.next_float()) * 0.8;
    let mut snd = crate::proto::Out::id(0x29);
    snd.string("block.fire.extinguish")
        .i32((x * 8.0) as i32)
        .i32((y * 8.0) as i32)
        .i32((z * 8.0) as i32)
        .f32(0.5)
        .u8(((pitch * 63.0) as i32).clamp(0, 255) as u8);
    srv.broadcast(snd);
    let mut pt = crate::proto::Out::id(0x2A);
    pt.i32(PARTICLE_LARGE_SMOKE)
        .bool(false)
        .f32(x as f32)
        .f32(y as f32)
        .f32(z as f32)
        .f32(ox)
        .f32(oy)
        .f32(oz)
        .f32(0.0)
        .i32(count);
    srv.broadcast(pt);
}

/// arw.b: 위가 물(aox.j 9 · aox.i 8)이면 위를 공기로 + 쉭 소리 qf.bN (0.5, 2.6 + (r−r)×0.8) + LARGE_SMOKE 8개
pub fn magma_random(srv: &mut Server, x: i32, y: i32, z: i32) {
    if matches!(srv.world.get(x, y + 1, z) >> 4, 8 | 9) {
        tick::set_block(srv, x, y + 1, z, 0);
        emit_sizzle(srv, x as f64 + 0.5, y as f64 + 1.25, z as f64 + 0.5, 0.5, 0.25, 0.5, 8);
    }
}

/// apq.c onBlockAdded · apq.a neighborChanged: 물에 닿으면 굳고, 아니면 aqm(BlockFalling) 예약 틱 2
pub fn powder_update(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    if !concrete_harden(srv, x, y, z, state) {
        tick::schedule(srv, x, y, z, blocks::CONCRETE_POWDER, 2);
    }
}

/// arc.a → b: 위 칸 재질이 단단하면(isSolid) 흙으로
pub fn grass_path_neighbor(srv: &mut Server, x: i32, y: i32, z: i32) {
    if crate::block::row(srv.world.get(x, y + 1, z) >> 4).solid {
        tick::set_block(srv, x, y, z, 3 << 4);
    }
}

/// apq.e: 아래를 뺀 다섯 면 중 물 재질(bcz.h)이 있으면 같은 색 콘크리트(aox.dR 251)로 (flag 3)
pub fn concrete_harden(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) -> bool {
    let wet = [(0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)].iter().any(|(dx, dy, dz)| matches!(srv.world.get(x + dx, y + dy, z + dz) >> 4, 8 | 9));
    if wet {
        tick::set_block(srv, x, y, z, (blocks::CONCRETE << 4) | (state & 15));
    }
    wet
}

// ───────── ---- fix12s-core ---- 서리 걷기(9) · 서리 얼음 212 (audit712 #12 · #20) ─────────

/// rk.a(Random, min, max) = min + nextInt(max − min + 1)
fn between(srv: &mut Server, a: i32, b: i32) -> u64 {
    (a + srv.mobs.rng().next_int_n(b - a + 1)) as u64
}

/// alr.a(vp, amu, et, int) freezeNearby: 땅 위면 반지름 f = min(16, 2 + 레벨) 안(블록 모서리 ↔ 엔티티 자리 거리²)의
/// 발밑 줄(y − 1) 고인 물(재질 물 + 수위 0, 위가 공기, mayPlace — 겹친 엔티티 없음)을 서리 얼음으로 + 예약 틱 60~120
pub fn frost_walk(srv: &mut Server, i: usize, level: i32) {
    let p = &srv.players[i];
    if !p.on_ground {
        return;
    }
    let (px, py, pz) = (p.x, p.y, p.z);
    let (bx, by, bz) = (px.floor() as i32, py.floor() as i32, pz.floor() as i32);
    let f = 16.min(2 + level);
    let ff = (f * f) as f64;
    let y = by - 1;
    // et.b(from, to): x 가 가장 안쪽, 그다음 y, z
    for z in bz - f..=bz + f {
        for x in bx - f..=bx + f {
            let d = (x as f64 - px).powi(2) + (y as f64 - py).powi(2) + (z as f64 - pz).powi(2);
            if d > ff || srv.world.get(x, y + 1, z) >> 4 != 0 {
                continue;
            }
            let w = srv.world.get(x, y, z);
            if !matches!(w >> 4, 8 | 9) || w & 15 != 0 || !no_entity_in(srv, x, y, z) {
                continue;
            }
            tick::set_block(srv, x, y, z, blocks::FROSTED_ICE << 4);
            let d = between(srv, 60, 120);
            tick::schedule(srv, x, y, z, blocks::FROSTED_ICE, d);
        }
    }
}

/// amu.a(aow, et, boolean, fa, vg) mayPlace 의 엔티티 검사: 그 칸 정육면체에 플레이어·몹이 겹치면 못 놓음
fn no_entity_in(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    let bb = crate::mob::phys::Aabb::new(x as f64, y as f64, z as f64, x as f64 + 1.0, y as f64 + 1.0, z as f64 + 1.0);
    !srv.players.iter().any(|p| p.joined && !p.dead && p.mode != 3 && p.bb().intersects(&bb)) && !srv.mobs.list.iter().any(|m| m.health > 0.0 && m.b.bb.intersects(&bb))
}

/// aqt.c(amu, et): 여섯 면 중 서리 얼음 개수 (4 에서 멈춤)
fn frosted_count(srv: &Server, x: i32, y: i32, z: i32) -> i32 {
    let mut n = 0;
    for (dx, dy, dz) in [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)] {
        if srv.world.get(x + dx, y + dy, z + dz) >> 4 == blocks::FROSTED_ICE {
            n += 1;
            if n >= 4 {
                return n;
            }
        }
    }
    n
}

/// aqt.b(amu, et, awt, Random) updateTick (예약 틱 · 무작위 틱 둘 다 — aro 가 a(true) tickRandomly):
/// (1/3 이거나 옆 서리 얼음 < 4) 이고 주변 빛 > 11 − 나이 − 빛막음 3 이면 조금 녹기, 아니면 다시 20~40틱 예약
pub fn frosted_tick(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    if s >> 4 != blocks::FROSTED_ICE {
        return;
    }
    let age = (s & 3) as i32;
    let roll = srv.mobs.rng().next_int_n(3) == 0;
    if (roll || frosted_count(srv, x, y, z) < 4) && randtick::light_neighbors(srv, x, y, z) > 11 - age - 3 {
        slightly_melt(srv, x, y, z, s, true);
    } else {
        let d = between(srv, 20, 40);
        tick::schedule(srv, x, y, z, blocks::FROSTED_ICE, d);
    }
}

/// aqt.a(amu, et, awt, Random, boolean) slightlyMelt: 나이 < 3 이면 나이 + 1 (flag 2) + 20~40틱, 아니면 물로 — 그때 `neighbors` 면 옆 서리 얼음도 한 번씩
fn slightly_melt(srv: &mut Server, x: i32, y: i32, z: i32, s: u16, neighbors: bool) {
    let age = s & 3;
    if age < 3 {
        tick::set_block_quiet(srv, x, y, z, (s & !3) | (age + 1));
        let d = between(srv, 20, 40);
        tick::schedule(srv, x, y, z, blocks::FROSTED_ICE, d);
        return;
    }
    turn_into_water(srv, x, y, z);
    if neighbors {
        for (dx, dy, dz) in [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)] {
            let n = srv.world.get(x + dx, y + dy, z + dz);
            if n >> 4 == blocks::FROSTED_ICE {
                slightly_melt(srv, x + dx, y + dy, z + dz, n, false);
            }
        }
    }
}

/// aro.b(amu, et) BlockIce.turnIntoWater: 물이 증발하는 차원(네더)이면 공기, 아니면 (떨굼 없음 — aqt.a 는 빈 아이템) 고인 물 + 그 칸 neighborChanged
fn turn_into_water(srv: &mut Server, x: i32, y: i32, z: i32) {
    if srv.world.dim == -1 {
        tick::set_block(srv, x, y, z, 0);
        return;
    }
    tick::set_block(srv, x, y, z, 9 << 4);
    tick::neighbor_changed_at(srv, x, y, z);
}

/// aqt.a(awt, amu, et, aow, et) neighborChanged 중 「바뀐 블록 = 서리 얼음」 인 경우: (x,y,z) 의 서리 얼음이 없어졌을 때 둘레 서리 얼음 중 옆 서리 얼음이 2 개 못 되면 물로
pub fn frosted_neighbor_gone(srv: &mut Server, x: i32, y: i32, z: i32) {
    // adm.c notifyNeighborsOfStateChange 순서: 서·동·아래·위·북·남
    for (dx, dy, dz) in [(-1, 0, 0), (1, 0, 0), (0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1)] {
        let (nx, ny, nz) = (x + dx, y + dy, z + dz);
        if srv.world.get(nx, ny, nz) >> 4 == blocks::FROSTED_ICE && frosted_count(srv, nx, ny, nz) < 2 {
            turn_into_water(srv, nx, ny, nz);
        }
    }
}

// ───────── ---- fix12s-content ---- 관찰자 218 (asl BlockObserver) ─────────
// 메타: 0..5 = 보는 쪽 (fa 번호 0 아래 1 위 2 북 3 남 4 서 5 동), 8 = 켜짐. 출력은 보는 쪽의 반대 (뒤) 한 칸.

const OBS_FACE: [(i32, i32, i32); 6] = [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)];

fn obs_is(srv: &Server, x: i32, y: i32, z: i32) -> Option<u16> {
    let s = srv.world.get(x, y, z);
    (s >> 4 == blocks::OBSERVER).then_some(s)
}

/// amu.c(et, aow) updateObservingBlocksAt: 바뀐 칸 둘레 여섯 칸의 관찰자가 그 칸을 보고 있으면 asl.b(…) observedNeighborChange → d()
pub fn observers_around(srv: &mut Server, x: i32, y: i32, z: i32) {
    if !blocks::on() {
        return;
    }
    for (dx, dy, dz) in OBS_FACE {
        let (ox, oy, oz) = (x + dx, y + dy, z + dz);
        let Some(s) = obs_is(srv, ox, oy, oz) else { continue };
        let f = OBS_FACE[((s & 7) as usize).min(5)];
        if (ox + f.0, oy + f.1, oz + f.2) == (x, y, z) {
            start_signal(srv, ox, oy, oz, s);
        }
    }
}

/// asl.d(): 꺼져 있고 아직 예약이 없으면 2틱 뒤
fn start_signal(srv: &mut Server, x: i32, y: i32, z: i32, s: u16) {
    if s & 8 != 0 {
        return;
    }
    let pending = crate::tick::pending_in(x, x, z, z).iter().any(|p| p.3 == y && p.5 == blocks::OBSERVER);
    if !pending {
        crate::tick::schedule(srv, x, y, z, blocks::OBSERVER, 2);
    }
}

/// asl.b(amu, et, awt, Random) updateTick: 켜져 있으면 끄고, 아니면 켜고 2틱 뒤 다시 → e() 뒤 칸 알림
pub fn observer_tick(srv: &mut Server, x: i32, y: i32, z: i32) {
    let Some(s) = obs_is(srv, x, y, z) else { return };
    let ns = if s & 8 != 0 {
        s & !8
    } else {
        crate::tick::schedule(srv, x, y, z, blocks::OBSERVER, 2);
        s | 8
    };
    // flag 2: 이웃 알림 없이 바꾸고 관찰자만 (amu.a(et, awt, 2) → markAndNotifyBlock)
    tick::set_block_quiet(srv, x, y, z, ns);
    output_update(srv, x, y, z, ns);
}

/// asl.e(): 뒤 칸 neighborChanged + 뒤 칸의 이웃 (관찰자 쪽 빼고)
pub fn output_update(srv: &mut Server, x: i32, y: i32, z: i32, s: u16) {
    let f = OBS_FACE[((s & 7) as usize).min(5)];
    let (bx, by, bz) = (x - f.0, y - f.1, z - f.2);
    tick::neighbor_changed_at(srv, bx, by, bz);
    for (dx, dy, dz) in OBS_FACE {
        let (nx, ny, nz) = (bx + dx, by + dy, bz + dz);
        if (nx, ny, nz) != (x, y, z) {
            tick::neighbor_changed_at(srv, nx, ny, nz);
        }
    }
    crate::redstone::update_around(srv, bx, by, bz);
}

/// asl.b/c getWeak/StrongPower: 켜졌고 묻는 쪽이 뒤면 15. isrv `side` = 이 블록 → 받는 블록 쪽 (정품 side 의 반대)
pub fn observer_power(s: u16, side: u8) -> i32 {
    let facing = (s & 7) as u8;
    if s & 8 != 0 && facing <= 5 && crate::redstone_power::opposite(facing) == side {
        15
    } else {
        0
    }
}

/// asl.c onBlockAdded: 켜진 채 놓였으면 틱 한 번 (끔), 그리고 d(state) — 넘기는 state 는 **놓인 상태 그대로**(var3)라
/// 켜진 채 놓였으면 d() 는 아무것도 안 한다 (전에는 끈 뒤 상태를 다시 읽어 펄스를 한 번 더 예약했다)
pub fn observer_added(srv: &mut Server, x: i32, y: i32, z: i32, s: u16) {
    if s & 8 != 0 {
        observer_tick(srv, x, y, z);
    }
    if obs_is(srv, x, y, z).is_some() {
        start_signal(srv, x, y, z, s);
    }
}

/// asl.b(amu, et, awt) breakBlock: 켜져 있고 isBlockTickPending(pos, this) 면 e(…, 끈 상태) — 뒤 칸 알림
pub fn observer_removed(srv: &mut Server, x: i32, y: i32, z: i32, old: u16) {
    if old & 8 != 0 && crate::tick::pending_in(x, x, z, z).iter().any(|p| p.3 == y && p.5 == blocks::OBSERVER) {
        output_update(srv, x, y, z, old & !8);
    }
}

#[cfg(test)]
mod observer_tests {
    /// asl: 보는 칸이 바뀌면 2틱 뒤 켜짐(뒤 칸 15) → 2틱 뒤 꺼짐. 1.8.9 에선 아무 일 없음
    #[test]
    fn observer_pulses_two_ticks() {
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut srv = crate::server::test_server("obs12", 1);
        let (x, y, z) = (0, 10, 0);
        // 보는 쪽 동(5) → 출력은 서쪽 (-1, 10, 0)
        crate::tick::set_block(&mut srv, x, y, z, (218 << 4) | 5);
        // 놓일 때 신호 (asl.c → d) — 한 바퀴 돌려 비운다
        for _ in 0..6 {
            srv.tick += 1;
            crate::tick::world_tick(&mut srv);
        }
        assert_eq!(srv.world.get(x, y, z) & 8, 0, "놓임 펄스 끝");
        crate::tick::set_block(&mut srv, x + 1, y, z, 1 << 4);
        srv.tick += 1;
        crate::tick::world_tick(&mut srv);
        assert_eq!(srv.world.get(x, y, z) & 8, 0, "1틱: 아직");
        srv.tick += 1;
        crate::tick::world_tick(&mut srv);
        let s = srv.world.get(x, y, z);
        assert_eq!(s & 8, 8, "2틱: 켜짐");
        assert_eq!(super::observer_power(s, 4), 15, "서쪽(뒤)으로 15");
        assert_eq!(super::observer_power(s, 5), 0);
        srv.tick += 2;
        crate::tick::world_tick(&mut srv);
        assert_eq!(srv.world.get(x, y, z) & 8, 0, "다시 2틱 뒤 꺼짐");
        // 옆(보는 쪽 아님)이 바뀌면 신호 없음
        crate::tick::set_block(&mut srv, x, y + 1, z, 1 << 4);
        for _ in 0..3 {
            srv.tick += 1;
            crate::tick::world_tick(&mut srv);
        }
        assert_eq!(srv.world.get(x, y, z) & 8, 0);
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-obs12-{}", std::process::id())));
    }
    /// asl.c: 켜진 채 놓이면 updateTick 으로 끄고, d(놓인 상태 = 켜짐) 는 아무것도 안 한다 → 예약 틱 없음, 다시 안 켜짐
    #[test]
    fn observer_placed_powered_turns_off_once() {
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut srv = crate::server::test_server("obs12p", 1);
        let (x, y, z) = (4, 10, 4);
        crate::tick::set_block(&mut srv, x, y, z, (218 << 4) | 8 | 5);
        assert_eq!(srv.world.get(x, y, z) & 8, 0, "놓자마자 끔");
        let pending = crate::tick::pending_in(x, x, z, z).iter().any(|p| p.3 == y && p.5 == 218);
        assert!(!pending, "d(켜진 상태) 는 예약 안 함");
        for _ in 0..6 {
            srv.tick += 1;
            crate::tick::world_tick(&mut srv);
            assert_eq!(srv.world.get(x, y, z) & 8, 0);
        }
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-obs12p-{}", std::process::id())));
    }
}

// ───────── ---- fix12s-content ---- 코러스 꽃 200 (apj BlockChorusFlower) ─────────

/// fa.c.a HORIZONTAL (북·동·남·서)
const HORIZ: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn air(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    srv.world.get(x, y, z) >> 4 == 0
}

/// apj.a(amu, et, fa): 가로 이웃 (빼는 쪽 말고) 이 모두 공기
fn neighbors_empty(srv: &Server, x: i32, y: i32, z: i32, except: Option<usize>) -> bool {
    HORIZ.iter().enumerate().all(|(k, (dx, dz))| Some(k) == except || air(srv, x + dx, y, z + dz))
}

/// apj.b(amu, et) canSurvive: 아래가 코러스 줄기·엔드 돌이면 참, 공기면 가로 이웃에 줄기가 딱 하나이고 나머지 공기
pub fn chorus_flower_survives(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    let below = srv.world.get(x, y - 1, z) >> 4;
    if below == blocks::CHORUS_PLANT || below == 121 {
        return true;
    }
    if below != 0 {
        return false;
    }
    let mut n = 0;
    for (dx, dz) in HORIZ {
        let id = srv.world.get(x + dx, y, z + dz) >> 4;
        if id == blocks::CHORUS_PLANT {
            n += 1;
        } else if id != 0 {
            return false;
        }
    }
    n == 1
}

fn event(srv: &Server, id: i32, x: i32, y: i32, z: i32) {
    let mut o = crate::proto::Out::id(0x28);
    o.i32(id).pos(x, y, z).i32(0).bool(false);
    for p in srv.players.iter().filter(|p| p.joined) {
        let (dx, dy, dz) = (x as f64 - p.x, y as f64 - p.y, z as f64 - p.z);
        if dx * dx + dy * dy + dz * dz < 64.0 * 64.0 {
            p.conn.send_raw(o.0.clone());
        }
    }
}

/// apj.a(amu, et, int) placeGrownFlower (이벤트 1033) · apj.c placeDeadFlower (나이 5, 1034) — flag 2
fn grown(srv: &mut Server, x: i32, y: i32, z: i32, age: u16) {
    tick::set_block(srv, x, y, z, (blocks::CHORUS_FLOWER << 4) | age);
    event(srv, 1033, x, y, z);
}

fn dead(srv: &mut Server, x: i32, y: i32, z: i32) {
    tick::set_block(srv, x, y, z, (blocks::CHORUS_FLOWER << 4) | 5);
    event(srv, 1034, x, y, z);
}

/// apj.b(amu, et, awt, Random) updateTick (무작위·예약 같음)
pub fn chorus_flower_tick(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    if s >> 4 != blocks::CHORUS_FLOWER {
        return;
    }
    if !chorus_flower_survives(srv, x, y, z) {
        // amu.b(et, true) destroyBlock: 정품 드롭은 없음 (a(awt, Random, int) = 공기)
        tick::set_block(srv, x, y, z, 0);
        return;
    }
    if !(air(srv, x, y + 1, z) && y + 1 < 256) {
        return;
    }
    let age = s & 15;
    // rand.nextInt(1) == 0 은 늘 참이지만 난수 하나를 쓴다
    if age >= 5 || srv.mobs.rng().next_int_n(1) != 0 {
        return;
    }
    let mut grow = false;
    let mut on_stone = false;
    let below = srv.world.get(x, y - 1, z) >> 4;
    if below == 121 {
        grow = true;
    } else if below == blocks::CHORUS_PLANT {
        let mut j = 1;
        for _ in 0..4 {
            let b = srv.world.get(x, y - (j + 1), z) >> 4;
            if b != blocks::CHORUS_PLANT {
                if b == 121 {
                    on_stone = true;
                }
                break;
            }
            j += 1;
        }
        let bound = if on_stone { 5 } else { 4 };
        if j < 2 || srv.mobs.rng().next_int_n(bound) >= j {
            grow = true;
        }
    } else if below == 0 {
        grow = true;
    }
    if grow && neighbors_empty(srv, x, y + 1, z, None) && air(srv, x, y + 2, z) {
        tick::set_block(srv, x, y, z, blocks::CHORUS_PLANT << 4);
        grown(srv, x, y + 1, z, age);
    } else if age < 4 {
        let mut l = srv.mobs.rng().next_int_n(4);
        if on_stone {
            l += 1;
        }
        let mut any = false;
        for _ in 0..l {
            let k = srv.mobs.rng().next_int_n(4) as usize;
            let (dx, dz) = HORIZ[k];
            let (px, pz) = (x + dx, z + dz);
            if air(srv, px, y, pz) && air(srv, px, y - 1, pz) && neighbors_empty(srv, px, y, pz, Some((k + 2) % 4)) {
                grown(srv, px, y, pz, age + 1);
                any = true;
            }
        }
        if any {
            tick::set_block(srv, x, y, z, blocks::CHORUS_PLANT << 4);
        } else {
            dead(srv, x, y, z);
        }
    } else if age == 4 {
        dead(srv, x, y, z);
    }
}

/// apj.a(awt, amu, et, aow, et) neighborChanged: 못 버티면 1틱 뒤
pub fn chorus_flower_neighbor(srv: &mut Server, x: i32, y: i32, z: i32) {
    if !chorus_flower_survives(srv, x, y, z) {
        crate::tick::schedule(srv, x, y, z, blocks::CHORUS_FLOWER, 1);
    }
}

#[cfg(test)]
mod chorus_tests {
    /// apj: 엔드 돌 위 꽃 → 줄기 + 위 꽃 (나이 그대로), 나이 5 는 안 자람, 받침이 없어지면 부서짐
    #[test]
    fn chorus_flower_grows_up_on_end_stone() {
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut srv = crate::server::test_server("chorus12", 1);
        let (x, y, z) = (5, 20, 5);
        srv.world.set(x, y - 1, z, 121 << 4);
        srv.world.set(x, y, z, 200 << 4);
        super::chorus_flower_tick(&mut srv, x, y, z);
        assert_eq!(srv.world.get(x, y, z) >> 4, 199, "줄기");
        assert_eq!(srv.world.get(x, y + 1, z), 200 << 4, "위 꽃 나이 0");
        // 나이 5 꽃은 그대로
        srv.world.set(x + 3, y - 1, z, 121 << 4);
        srv.world.set(x + 3, y, z, (200 << 4) | 5);
        super::chorus_flower_tick(&mut srv, x + 3, y, z);
        assert_eq!(srv.world.get(x + 3, y, z), (200 << 4) | 5);
        // 받침 없는 꽃은 부서짐
        srv.world.set(x + 6, y, z, 200 << 4);
        srv.world.set(x + 6, y - 1, z, 1 << 4);
        super::chorus_flower_tick(&mut srv, x + 6, y, z);
        assert_eq!(srv.world.get(x + 6, y, z), 0);
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-chorus12-{}", std::process::id())));
    }
}
