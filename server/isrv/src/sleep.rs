//! 침대·잠 (정품 afg BlockBed.a onBlockActivated, wn.a(cj) trySleep · wn.a(boolean×3) wakeUpPlayer · wn.t_ 잠 타이머,
//! lf.a(cj)/lf.a(boolean×3) (S0A 침대 쓰기 · S0B 2 일어남 · 자리 맞춤), le.c/f/e 밤 건너뛰기, wn.a(adm,cj,boolean)
//! getBedSpawnLocation · afg.a(adm,cj,int) 침대 둘레 빈 자리, lx.a(lf,int,boolean) 리스폰 때 침대 자리 / S2B 0).
//!
//! 침대 메타: 0..1 방향(가로 번호 남 0 · 서 1 · 북 2 · 동 3), 4 누가 누움(occupied), 8 머리.

use crate::proto::Out;
use crate::server::Server;
use crate::tick;

const BED: u16 = 26;

/// cq.b(가로 번호) 의 (x, z) 한 칸 (남 0 · 서 1 · 북 2 · 동 3)
fn facing_off(meta: u16) -> (i32, i32) {
    match meta & 3 {
        0 => (0, 1),
        1 => (-1, 0),
        2 => (0, -1),
        _ => (1, 0),
    }
}

/// wn.a enum EnumStatus
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Status {
    Ok,
    NotPossibleHere,
    NotPossibleNow,
    TooFarAway,
    OtherProblem,
    NotSafe,
}

fn tell(srv: &Server, i: usize, key: &str) {
    // lf.b(eu) addChatMessage → new fy(eu) = S02 위치 1 (시스템)
    let mut o = Out::id(0x02);
    o.string(&format!("{{\"translate\":\"{key}\"}}")).i8(1);
    srv.players[i].conn.send(o);
}

/// adm.w isDaytime: 하늘빛 뺌 < 4
fn is_daytime(srv: &Server) -> bool {
    srv.dims.here.weather.sky_sub < 4
}

/// afg.a(adm, cj, alz, wn, …) onBlockActivated — 침대면 늘 참
pub fn activate(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> bool {
    let mut state = srv.world.get(x, y, z);
    let (mut x, mut z) = (x, z);
    if state & 8 == 0 {
        // 발 쪽이면 머리 쪽으로
        let (dx, dz) = facing_off(state);
        x += dx;
        z += dz;
        state = srv.world.get(x, y, z);
        if state >> 4 != BED {
            return true;
        }
    }
    // t.e() canRespawnHere (겉세계만) && 바이옴 ≠ 지옥(8)
    let biome = srv.world.chunks.get(&(x >> 4, z >> 4)).map(|c| c.biome(x & 15, z & 15)).unwrap_or(1);
    if srv.world.dim == 0 && biome != 8 {
        if state & 4 != 0 {
            if srv.players.iter().any(|p| p.sleeping && p.bed == Some((x, y, z))) {
                tell(srv, i, "tile.bed.occupied");
                return true;
            }
            state &= !4;
            tick::set_block_quiet(srv, x, y, z, state);
        }
        match try_sleep(srv, i, x, y, z) {
            Status::Ok => {
                tick::set_block_quiet(srv, x, y, z, state | 4);
            }
            Status::NotPossibleNow => tell(srv, i, "tile.bed.noSleep"),
            Status::NotSafe => tell(srv, i, "tile.bed.notSafe"),
            _ => {}
        }
        return true;
    }
    // 지옥·엔드: 침대를 지우고 힘 5 불·부숨 폭발 (adm.a(null, …, 5, true, true))
    tick::set_block(srv, x, y, z, 0);
    let (dx, dz) = facing_off(state);
    let (fx, fz) = (x - dx, z - dz);
    if srv.world.get(fx, y, fz) >> 4 == BED {
        tick::set_block(srv, fx, y, fz, 0);
    }
    let (cx, cy, cz) = (x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5);
    crate::v5::event::set_boom("Bed"); // ---- mods v6 서버 ----
    let _ = crate::mob::explode::explode_flaming(srv, None, cx, cy, cz, 5.0, true, true);
    true
}

/// wn.a(cj) trySleep + lf.a(cj) (S0A·자리 맞춤)
pub fn try_sleep(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> Status {
    {
        let p = &srv.players[i];
        if p.sleeping || p.dead || p.health <= 0.0 {
            return Status::OtherProblem;
        }
    }
    // t.d() isSurfaceWorld
    if srv.world.dim != 0 {
        return Status::NotPossibleHere;
    }
    if is_daytime(srv) {
        return Status::NotPossibleNow;
    }
    let p = &srv.players[i];
    if (p.x - x as f64).abs() > 3.0 || (p.y - y as f64).abs() > 2.0 || (p.z - z as f64).abs() > 3.0 {
        return Status::TooFarAway;
    }
    // vv EntityMob 이 침대 ±8 · ±5 · ±8 상자 안 (getEntitiesWithinAABB: 상자 겹침)
    let (x0, y0, z0, x1, y1, z1) = (x as f64 - 8.0, y as f64 - 5.0, z as f64 - 8.0, x as f64 + 8.0, y as f64 + 5.0, z as f64 + 8.0);
    let monster = srv.mobs.list.iter().any(|m| {
        if !m.kind.is_monster() || m.removed {
            return false;
        }
        let w = m.b.width as f64 / 2.0;
        m.b.pos.x + w > x0 && m.b.pos.x - w < x1 && m.b.pos.y + m.b.height as f64 > y0 && m.b.pos.y < y1 && m.b.pos.z + w > z0 && m.b.pos.z - w < z1
    });
    if monster {
        return Status::NotSafe;
    }
    // au() isRiding → a(null) 내림
    if srv.players[i].vehicle.is_some() {
        crate::vehicle::on_player_leave(srv, i);
        let mut o = Out::id(0x1B);
        o.i32(srv.players[i].eid).i32(-1).u8(0);
        srv.broadcast(o);
    }
    // 자리: 침대면 방향 쪽으로 0.1/0.9, y + 0.6875
    let state = srv.world.get(x, y, z);
    let (mut ox, mut oz) = (0.5f32, 0.5f32);
    if state >> 4 == BED {
        match state & 3 {
            0 => oz = 0.9, // 남
            2 => oz = 0.1, // 북
            1 => ox = 0.1, // 서
            _ => ox = 0.9, // 동
        }
    }
    let (px, py, pz) = (x as f64 + ox as f64, y as f64 + 0.6875f32 as f64, z as f64 + oz as f64);
    {
        let p = &mut srv.players[i];
        p.sleeping = true;
        p.sleep_timer = 0;
        p.bed = Some((x, y, z));
        p.vel = crate::mob::phys::DVec3::ZERO;
    }
    // ---- mob1165 ---- 1.16 aah.b(fx) startSleeping: time_since_rest 0
    if crate::flat::on() {
        srv.set_stat(i, "stat.timeSinceRest", 0);
    }
    // ---- isrv12b ---- oq.a(et) trySleep 성공 → m.p slept_in_bed
    crate::v1122::advance::simple(srv, i, "slept_in_bed");
    // lf.a(cj): S0A 를 주변과 자기에게, 그리고 a.a(위치) 순간이동
    let eid = srv.players[i].eid;
    let mut o = Out::id(0x0A);
    o.varint(eid).pos(x, y, z);
    srv.broadcast(o);
    let (yaw, pitch) = (srv.players[i].yaw, srv.players[i].pitch);
    srv.teleport(i, Some((px, py, pz, yaw, pitch)));
    Status::Ok
}

/// afg.e(adm, cj): 아래가 윗면이 단단하고, 그 칸과 위 칸 재질이 단단하지 않음
fn safe_spot(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    crate::randtick::solid_top(srv, x, y - 1, z) && !crate::randtick::mat_solid(crate::randtick::mat(srv.world.get(x, y, z))) && !crate::randtick::mat_solid(crate::randtick::mat(srv.world.get(x, y + 1, z)))
}

/// afg.a(adm, cj, int) getSafeExitLocation: 침대 둘레 3×3 (발 쪽으로 한 칸 더) 에서 n 번째 빈 자리
pub fn safe_exit(srv: &Server, x: i32, y: i32, z: i32, mut n: i32) -> Option<(i32, i32, i32)> {
    let (fx, fz) = facing_off(srv.world.get(x, y, z));
    for k in 0..=1 {
        let x0 = x - fx * k - 1;
        let z0 = z - fz * k - 1;
        for bx in x0..=x0 + 2 {
            for bz in z0..=z0 + 2 {
                if safe_spot(srv, bx, y, bz) {
                    if n <= 0 {
                        return Some((bx, y, bz));
                    }
                    n -= 1;
                }
            }
        }
    }
    None
}

/// wn.a(boolean immediately, boolean updateWorldFlag, boolean setSpawn) wakeUpPlayer + lf 의 S0B 2·순간이동
pub fn wake(srv: &mut Server, i: usize, immediately: bool, _update_flag: bool, set_spawn: bool) {
    let was = srv.players[i].sleeping;
    if was {
        // lf: bJ() 이면 주변(자기 빼고)에 S0B 2
        let mut o = Out::id(0x0B);
        o.varint(srv.players[i].eid).u8(2);
        srv.broadcast_except(i, &o);
    }
    let bed = srv.players[i].bed;
    let mut pos = None;
    if let Some((bx, by, bz)) = bed {
        let st = srv.world.get(bx, by, bz);
        if st >> 4 == BED {
            tick::set_block_quiet(srv, bx, by, bz, st & !4);
            let (sx, sy, sz) = safe_exit(srv, bx, by, bz, 0).unwrap_or((bx, by + 1, bz));
            pos = Some((sx as f64 + 0.5f32 as f64, sy as f64 + 0.1f32 as f64, sz as f64 + 0.5f32 as f64));
        }
    }
    {
        let p = &mut srv.players[i];
        p.sleeping = false;
        p.sleep_timer = if immediately { 0 } else { 100 };
        if set_spawn {
            // a(bx, false) setSpawnPoint
            p.spawn_point = bed;
            p.spawn_forced = false;
            p.spawn_dim = 0;
        }
    }
    let (yaw, pitch) = (srv.players[i].yaw, srv.players[i].pitch);
    let (x, y, z) = pos.unwrap_or((srv.players[i].x, srv.players[i].y, srv.players[i].z));
    srv.teleport(i, Some((x, y, z, yaw, pitch)));
}

/// wn.t_ 의 잠 부분 (플레이어 틱마다)
pub fn player_tick(srv: &mut Server, i: usize) {
    if srv.players[i].sleeping {
        let p = &mut srv.players[i];
        p.sleep_timer = (p.sleep_timer + 1).min(100);
        // p(): 침대가 아직 있나
        let in_bed = p.bed.is_some_and(|(x, y, z)| srv.world.get(x, y, z) >> 4 == BED);
        if !in_bed {
            wake(srv, i, true, true, false);
        } else if is_daytime(srv) {
            wake(srv, i, false, true, true);
        }
    } else if srv.players[i].sleep_timer > 0 {
        let p = &mut srv.players[i];
        p.sleep_timer += 1;
        if p.sleep_timer >= 110 {
            p.sleep_timer = 0;
        }
    }
}

/// le.c 의 밤 건너뛰기: 날씨(adm.p) 다음. le.f areAllPlayersAsleep → 시간 다음 날 0 으로, le.e 모두 깨우고 비·천둥 끔.
/// le.d 의 「모두 누웠나」 깃발(O) 을 정품은 눕기·일어남·들어옴에서만 다시 재지만, isrv 는 틱마다 잰다
pub fn world_tick(srv: &mut Server) {
    if srv.world.dim != 0 {
        return;
    }
    let players: Vec<usize> = (0..srv.players.len()).filter(|&i| srv.players[i].joined).collect();
    if players.is_empty() {
        return;
    }
    // le.d: 관전자 아닌 사람이 다 누움
    if !players.iter().all(|&i| srv.players[i].spectator() || srv.players[i].sleeping) {
        return;
    }
    // le.f: 관전자 아닌 사람이 다 「깊이 잠듦」(bK: 누움 && 타이머 ≥ 100)
    if !players.iter().all(|&i| srv.players[i].spectator() || (srv.players[i].sleeping && srv.players[i].sleep_timer >= 100)) {
        return;
    }
    if srv.level.rule_bool("doDaylightCycle") {
        let t = srv.level.day_time() + 24000;
        let total = srv.world.time;
        srv.level.set_time(total, t - t % 24000);
    }
    // le.e wakeAllPlayers: 누운 사람마다 wake(false, false, true), 그리고 ag() 비·천둥 시계 0·끔
    for &i in &players {
        if srv.players[i].sleeping {
            wake(srv, i, false, false, true);
        }
    }
    // ---- fix12s-core ---- 1.12 oo.f(): 날씨 끄기는 규칙 doWeatherCycle 이 참일 때만 (audit712 #32)
    if crate::ver::current().v19() && !srv.level.rule_bool("doWeatherCycle") {
        return;
    }
    let d = &mut srv.level.data;
    d.set("rainTime", crate::nbt::Tag::Int(0));
    d.set("raining", crate::nbt::Tag::Byte(0));
    d.set("thunderTime", crate::nbt::Tag::Int(0));
    d.set("thundering", crate::nbt::Tag::Byte(0));
}

/// lx.a(lf, int, boolean) 의 침대 자리: 스폰 지점이 있으면 wn.a(adm, cj, forced) — 없어졌으면 S2B 0 (tile.bed.notValid)
/// 돌려주는 값은 (x+0.5, y+0.1, z+0.5)
pub fn respawn_spot(srv: &mut Server, i: usize) -> Option<(f64, f64, f64)> {
    let (sx, sy, sz) = srv.players[i].spawn_point?;
    let forced = srv.players[i].spawn_forced;
    let spawn_dim = srv.players[i].spawn_dim;
    if spawn_dim != srv.world.dim {
        return None;
    }
    srv.world.load_chunk(sx >> 4, sz >> 4);
    // ---- isrv165 ---- 1.16.5 네더 리스폰 정박기: charges > 0 이면 1 소모하고 안전한 자리 반환
    if srv.world.dim == -1 && crate::flat::on() {
        if let Some(pos) = crate::flat::use16::anchor_respawn(srv, (sx, sy, sz)) {
            return Some(pos);
        }
        if !forced {
            srv.players[i].spawn_point = None;
            srv.players[i].spawn_dim = 0;
            let mut o = Out::id(0x2B);
            o.u8(0).f32(0.0);
            srv.players[i].conn.send(o);
            return None;
        }
    }
    let spot = if srv.world.get(sx, sy, sz) >> 4 != BED {
        if !forced {
            None
        } else {
            // afh.g: 재질이 단단하지도 액체도 아님 (그 칸과 위 칸)
            let free = |s: u16| {
                let m = crate::randtick::mat(s);
                !crate::randtick::mat_solid(m) && !crate::randtick::mat_liquid(m)
            };
            if free(srv.world.get(sx, sy, sz)) && free(srv.world.get(sx, sy + 1, sz)) {
                Some((sx, sy, sz))
            } else {
                None
            }
        }
    } else {
        safe_exit(srv, sx, sy, sz, 0)
    };
    match spot {
        Some((x, y, z)) => Some((x as f64 + 0.5f32 as f64, y as f64 + 0.1f32 as f64, z as f64 + 0.5f32 as f64)),
        None => {
            let mut o = Out::id(0x2B);
            o.u8(0).f32(0.0);
            srv.players[i].conn.send(o);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn night_world(tag: &str) -> Server {
        let mut s = crate::randtick::tests::overworld(tag);
        let t = s.world.time;
        s.level.set_time(t, 18000);
        crate::weather::tick(&mut s);
        assert!(!is_daytime(&s), "자정은 밤");
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5));
        // 머리(북쪽 z=-1)·발(z=0) 침대, 방향 북(2)
        crate::tick::set_block_quiet(&mut s, 0, 4, 0, (BED << 4) | 2);
        crate::tick::set_block_quiet(&mut s, 0, 4, -1, (BED << 4) | 2 | 8);
        s
    }

    #[test]
    fn sleep_skips_night_after_100_ticks_and_sets_spawn() {
        let mut s = night_world("sleep-night");
        assert!(activate(&mut s, 0, 0, 4, 0));
        assert!(s.players[0].sleeping);
        assert_eq!(s.players[0].bed, Some((0, 4, -1)), "머리 쪽");
        assert_eq!(s.world.get(0, 4, -1) & 4, 4, "occupied");
        assert!((s.players[0].z - (-1.0 + 0.1)).abs() < 1e-6 && (s.players[0].y - (4.0 + 0.6875)).abs() < 1e-6);
        for _ in 0..99 {
            player_tick(&mut s, 0);
            world_tick(&mut s);
        }
        assert!(s.players[0].sleeping, "99 틱은 아직");
        player_tick(&mut s, 0);
        world_tick(&mut s);
        assert!(!s.players[0].sleeping);
        assert_eq!(s.level.day_time(), 24000, "다음 날 0시");
        assert_eq!(s.players[0].spawn_point, Some((0, 4, -1)), "깨면 침대가 스폰");
        assert_eq!(s.world.get(0, 4, -1) & 4, 0, "occupied 풀림");
        assert_eq!(s.players[0].sleep_timer, 100, "immediately=false → 100");
    }

    #[test]
    fn day_and_monsters_refuse() {
        let mut s = night_world("sleep-no");
        let t = s.world.time;
        s.level.set_time(t, 6000);
        crate::weather::tick(&mut s);
        assert_eq!(try_sleep(&mut s, 0, 0, 4, -1), Status::NotPossibleNow);
        s.level.set_time(t, 18000);
        crate::weather::tick(&mut s);
        crate::mob::summon(&mut s, crate::mob::Kind::Zombie, 6.5, 4.0, 0.5);
        assert_eq!(try_sleep(&mut s, 0, 0, 4, -1), Status::NotSafe);
        s.players[0].x = 10.0;
        assert_eq!(try_sleep(&mut s, 0, 0, 4, -1), Status::TooFarAway);
    }

    #[test]
    fn respawn_uses_bed_or_sends_not_valid() {
        let mut s = night_world("sleep-respawn");
        s.players[0].spawn_point = Some((0, 4, -1));
        let p = respawn_spot(&mut s, 0).unwrap();
        // 3×3 첫 빈 칸: x −1, z −2 (북쪽 머리 둘레) — 평지 y=4 는 잔디 위 공기
        assert_eq!(p, (-1.0 + 0.5, 4.0 + 0.1f32 as f64, -2.0 + 0.5));
        crate::tick::set_block_quiet(&mut s, 0, 4, -1, 0);
        assert!(respawn_spot(&mut s, 0).is_none(), "침대가 없어지면 None (+ S2B 0)");
    }
}
