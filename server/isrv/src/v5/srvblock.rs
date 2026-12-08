//! 3단계 서버 전용 import 모듈 `mc_srv_block` (isrv 만 링크 — 클라는 트랩). docs/lanes/mods-v5.md §12 표.
//!
//! 블록 훅(`mc_block_hook`)과 `mc_server_tick` 안에서만 서버를 본다 (그 밖이면 모든 함수가 -1). 서버 주소는 v5/logic.rs 가
//! 실행기를 서버에서 떼어 둔 동안만 SState.srv 에 있다 — 그래서 서버와 실행기를 같이 빌리지 않는다.
//! 좌표는 블록 칸(i32), 상태는 정품 청크 raw(`id << 4 | meta`). 세계를 바꾸는 함수는 정품 setBlockState(…, 3) 처럼 이웃에 알린다
//! (그 알림이 깨운 v5 훅은 줄에 섰다가 이 훅이 끝난 바로 뒤에 돈다).

use super::run::{mem_of, slice, SState};
use crate::server::Server;
use wasmtime::{Caller, Linker};

const M: &str = super::MOD_SRV_BLOCK;

fn server<'a>(c: &mut Caller<'_, SState>) -> Option<&'a mut Server> {
    let p = c.data().srv;
    if p == 0 {
        return None;
    }
    // 안전: logic.rs 가 &mut Server 에서 얻은 주소를 훅 호출 동안만 두고, 그동안 바깥은 서버를 만지지 않는다 (실행기도 서버 밖에 떼어 둠)
    Some(unsafe { &mut *(p as *mut Server) })
}

fn loaded(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    (0..256).contains(&y) && srv.world.is_loaded(x >> 4, z >> 4)
}

/// 놓을 수 있는 상태 raw 인가 (정품 표에 있는 상태, 또는 살아 있는 v5 블록의 상태)
pub fn valid_state(state: u16) -> bool {
    let (id, m) = (state >> 4, (state & 15) as usize);
    if id < 256 {
        let r = crate::block::row(id);
        // ---- 버전 사슬 ---- 1.7.10 서버에 없는 블록(슬라임·프리즈머린·돌 변종 …)은 모드가 놓으려 해도 거절 (-1)
        return r.known && r.metas[m] != 255 && crate::ver::current().has_block(id, m as u8);
    }
    super::block::def(id).is_some_and(|d| !d.missing && m < d.states as usize)
}

fn name_ok(n: &[u8]) -> bool {
    !n.is_empty() && n.len() <= 64 && n.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.'))
}

pub fn link(l: &mut Linker<SState>) {
    l.func_wrap(M, "get", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !loaded(srv, x, y, z) {
            return -1;
        }
        srv.world.get(x, y, z) as i32
    })
    .unwrap();
    l.func_wrap(M, "set", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, state: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !loaded(srv, x, y, z) || !(0..65536).contains(&state) || !valid_state(state as u16) {
            return -1;
        }
        crate::tick::set_block(srv, x, y, z, state as u16);
        0
    })
    .unwrap();
    // setBlockState(…, 2): 클라에는 보내고 이웃에는 안 알림 (breakBlock·onBlockAdded 는 부름 — 정품 Chunk.setBlockState)
    l.func_wrap(M, "set_quiet", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, state: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !loaded(srv, x, y, z) || !(0..65536).contains(&state) || !valid_state(state as u16) {
            return -1;
        }
        crate::tick::set_block_quiet(srv, x, y, z, state as u16);
        0
    })
    .unwrap();
    // adm.a(cj, afh, int, int) updateBlockTick: 그 칸 지금 블록으로 (때 = 지금 + delay, 우선순위 작을수록 먼저)
    l.func_wrap(M, "schedule", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, delay: i32, prio: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !loaded(srv, x, y, z) || !(0..=1_000_000).contains(&delay) {
            return -1;
        }
        let id = srv.world.get(x, y, z) >> 4;
        if id == 0 {
            return -1;
        }
        crate::tick::schedule_prio(srv, x, y, z, id, delay as u64, prio.clamp(-3, 3));
        0
    })
    .unwrap();
    // adm.z(cj) isBlockPowered
    l.func_wrap(M, "powered", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        crate::redstone_power::is_block_powered(srv, x, y, z) as i32
    })
    .unwrap();
    // adm.A(cj) isBlockIndirectlyGettingPowered: 여섯 면 getRedstonePower 의 최대 (15 면 바로)
    l.func_wrap(M, "power_in", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let mut best = 0;
        for (k, (dx, dy, dz)) in crate::redstone_power::F6.iter().enumerate() {
            best = best.max(crate::redstone_power::redstone_power(srv, x + dx, y + dy, z + dz, crate::redstone_power::opposite(k as u8)));
            if best >= 15 {
                return 15;
            }
        }
        best
    })
    .unwrap();
    // adm.c(pos.offset(side), side) getRedstonePower — side = 이 칸 → 내는 칸 방향 (정품 cq)
    l.func_wrap(M, "side_power", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, side: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !(0..6).contains(&side) {
            return -1;
        }
        let (dx, dy, dz) = crate::redstone_power::offset(side as u8);
        crate::redstone_power::redstone_power(srv, x + dx, y + dy, z + dz, crate::redstone_power::opposite(side as u8))
    })
    .unwrap();
    l.func_wrap(M, "power_out", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, weak: i32, strong: i32, mask: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !loaded(srv, x, y, z) {
            return -1;
        }
        if super::logic::power_out(srv, x, y, z, weak.clamp(0, 15) as u8, strong.clamp(0, 15) as u8, (mask & 0x3F) as u8) { 0 } else { -1 }
    })
    .unwrap();
    l.func_wrap(M, "comparator_out", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, v: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !loaded(srv, x, y, z) {
            return -1;
        }
        if super::logic::comparator_out(srv, x, y, z, v) { 0 } else { -1 }
    })
    .unwrap();
    // 타일 엔티티 모드 바이트: 돌려주는 값 = 전체 길이 (모자라면 앞부분만), 없으면 -1
    l.func_wrap(M, "te_get", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, p: i32, cap: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(d) = super::logic::te_data(srv, x, y, z) else { return -1 };
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        let (p, cap) = (p as u32 as usize, cap as u32 as usize);
        let n = d.len().min(cap);
        let Some(dst) = p.checked_add(n).and_then(|e| mem.get_mut(p..e)) else { return -1 };
        dst.copy_from_slice(&d[..n]);
        d.len() as i32
    })
    .unwrap();
    l.func_wrap(M, "te_set", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        let Some(d) = slice(mem, p, n).filter(|d| d.len() <= super::logic::TE_DATA_MAX).map(|d| d.to_vec()) else { return -1 };
        if !super::block::def(srv.world.get(x, y, z) >> 4).is_some_and(|d| d.tile) {
            return -1;
        }
        match super::logic::te_mut(srv, x, y, z) {
            Some(t) => {
                t.set("D", crate::nbt::Tag::Bytes(d));
                0
            }
            None => -1,
        }
    })
    .unwrap();
    l.func_wrap(M, "te_sync", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        let Some(d) = slice(mem, p, n).filter(|d| d.len() <= super::logic::TE_CLIENT_MAX).map(|d| d.to_vec()) else { return -1 };
        if !super::block::def(srv.world.get(x, y, z) >> 4).is_some_and(|d| d.tile) {
            return -1;
        }
        if super::logic::te_sync(srv, x, y, z, &d) { 0 } else { -1 }
    })
    .unwrap();
    // adm.a(x,y,z, 이름, vol, pitch) playSoundEffect → S29 (mob::sound)
    l.func_wrap(M, "sound", |mut c: Caller<'_, SState>, x: f32, y: f32, z: f32, np: i32, nl: i32, vol: f32, pitch: f32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        let Some(name) = slice(mem, np, nl).filter(|n| name_ok(n)).map(|n| String::from_utf8_lossy(n).into_owned()) else { return -1 };
        if ![x, y, z, vol, pitch].iter().all(|v| v.is_finite()) {
            return -1;
        }
        crate::mob::sound(srv, &name, x as f64, y as f64, z as f64, vol.clamp(0.0, 16.0), pitch.clamp(0.0, 4.0));
        0
    })
    .unwrap();
    // le.a(cy, …) spawnParticle → S2A (덧붙는 자료가 있는 iconcrack·blockcrack·blockdust(36..38)는 안 받음). 256 거리² 안 플레이어
    l.func_wrap(M, "particle", |mut c: Caller<'_, SState>, id: i32, x: f32, y: f32, z: f32, dx: f32, dy: f32, dz: f32, speed: f32, count: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !(0..=41).contains(&id) || (36..=38).contains(&id) || !(0..=1000).contains(&count) || ![x, y, z, dx, dy, dz, speed].iter().all(|v| v.is_finite()) {
            return -1;
        }
        let mut o = crate::proto::Out::id(0x2A);
        o.i32(id).bool(false).f32(x).f32(y).f32(z).f32(dx).f32(dy).f32(dz).f32(speed).i32(count);
        for p in srv.players.iter().filter(|p| p.joined) {
            let (ex, ey, ez) = (p.x - x as f64, p.y - y as f64, p.z - z as f64);
            if ex * ex + ey * ey + ez * ez <= 256.0 {
                p.conn.send_raw(o.0.clone());
            }
        }
        0
    })
    .unwrap();
    // afh.a(adm, cj, zx) spawnAsEntity
    l.func_wrap(M, "drop_item", |mut c: Caller<'_, SState>, x: f32, y: f32, z: f32, item: i32, count: i32, meta: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !(1..=64).contains(&count) || !(0..=32767).contains(&meta) || crate::block::item(item).is_none() || ![x, y, z].iter().all(|v| v.is_finite()) {
            return -1;
        }
        if !srv.level.rule_bool("doTileDrops") {
            return 0;
        }
        crate::entity::spawn_item(srv, x as f64, y as f64, z as f64, crate::proto::Item::new(item as i16, count as i8, meta as i16), true);
        0
    })
    .unwrap();
    // adm.b(cj, true) destroyBlock — 2001 효과 + 떨굼 (못 부수는 블록은 -1)
    l.func_wrap(M, "break_block", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, drop: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !loaded(srv, x, y, z) {
            return -1;
        }
        let id = srv.world.get(x, y, z) >> 4;
        if id == 0 {
            return 0;
        }
        if crate::block::row(id).hardness < 0.0 {
            return -1;
        }
        crate::tick::break_block(srv, x, y, z, None, drop != 0);
        0
    })
    .unwrap();
    // 엔티티 정보 (제한적): ptr 에 32바이트 LE = 종류 i32 (1 플레이어 2 몹 3 아이템·떨어지는 블록), 0, x·y·z f64
    l.func_wrap(M, "entity", |mut c: Caller<'_, SState>, eid: i32, p: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let found = srv
            .players
            .iter()
            .find(|q| q.joined && q.eid == eid)
            .map(|q| (1, q.x, q.y, q.z))
            .or_else(|| srv.mobs.list.iter().find(|m| m.eid == eid && !m.removed).map(|m| (2, m.b.pos.x, m.b.pos.y, m.b.pos.z)))
            .or_else(|| srv.entities.iter().find(|e| e.eid == eid && !e.removed).map(|e| (3, e.x, e.y, e.z)));
        let Some((k, x, y, z)) = found else { return -1 };
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        let p = p as u32 as usize;
        let Some(dst) = p.checked_add(32).and_then(|e| mem.get_mut(p..e)) else { return -1 };
        dst[0..4].copy_from_slice(&(k as i32).to_le_bytes());
        dst[4..8].copy_from_slice(&0i32.to_le_bytes());
        dst[8..16].copy_from_slice(&x.to_le_bytes());
        dst[16..24].copy_from_slice(&y.to_le_bytes());
        dst[24..32].copy_from_slice(&z.to_le_bytes());
        0
    })
    .unwrap();
    // 세계 난수 (정품 블록이 쓰는 World.rand 자리 — isrv 무작위 틱과 같은 난수)
    l.func_wrap(M, "rand", |mut c: Caller<'_, SState>, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if n <= 0 {
            return -1;
        }
        srv.mobs.rng().next_int_n(n)
    })
    .unwrap();
    // 이 모드 블록 이름 → 이 세계 번호 (상태 raw = 번호 << 4 | meta). 훅 밖(mc_server_init 등)에서도 된다
    l.func_wrap(M, "num", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        let Some(name) = slice(mem, p, n).and_then(|b| std::str::from_utf8(b).ok()) else { return -1 };
        let full = format!("{}:{name}", st.id);
        super::block::with(|s| s.num(&full)).map(|n| n as i32).unwrap_or(-1)
    })
    .unwrap();
    l.func_wrap(M, "time", |mut c: Caller<'_, SState>| -> i64 {
        let Some(srv) = server(&mut c) else { return -1 };
        srv.world.time as i64
    })
    .unwrap();
}
