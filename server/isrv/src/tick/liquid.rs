//! 물·용암 흐름 (ahv BlockDynamicLiquid · ahw BlockStaticLiquid · 섞임 ahv.e)

use super::*;

pub(super) fn is_water(id: u16) -> bool {
    id == 8 || id == 9
}

pub(super) fn is_lava(id: u16) -> bool {
    id == 10 || id == 11
}

pub(super) fn same_liquid(a: u16, b: u16) -> bool {
    (is_water(a) && is_water(b)) || (is_lava(a) && is_lava(b))
}

/// 섞임 (ahv/agk BlockLiquid.e checkForMixing): 용암이 물에 닿으면 원천은 흑요석, 4 이하 흐름은 조약돌
pub(super) fn mix(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) -> bool {
    if !is_lava(state >> 4) {
        return false;
    }
    let touch = [(0, 0, 1), (0, 0, -1), (1, 0, 0), (-1, 0, 0), (0, 1, 0)].iter().any(|(dx, dy, dz)| is_water(srv.world.get(x + dx, y + dy, z + dz) >> 4));
    if !touch {
        return false;
    }
    let level = state & 15;
    if level == 0 {
        set_block(srv, x, y, z, 49 << 4);
        mix_effects(srv, x, y, z);
        return true;
    }
    if level <= 4 {
        set_block(srv, x, y, z, 4 << 4);
        mix_effects(srv, x, y, z);
        return true;
    }
    false
}

/// ahv.e(adm, cj) triggerLavaMixEffects: random.fizz 0.5, 2.6 + (r−r)·0.8. 연기 8개는 World.spawnParticle 이라 서버에선 아무도 못 받는다
pub(super) fn mix_effects(srv: &mut Server, x: i32, y: i32, z: i32) {
    // ---- rest165 ---- 1.16 byb.a / cuz.a(LiquidBlock·LavaFluid fizz): level.levelEvent(1501, 자리, 0) — 클라 1501 이 block.lava.extinguish
    // (0.5, 2.6 + (r−r)·0.8) 와 large_smoke 8 개를 낸다. 1.8 random.fizz 는 1.16 으로 block.fire.extinguish(1009) 가 돼 이름이 달랐다.
    // levelEvent 는 64 칸 안 플레이어에게 (PlayerList.broadcast(null, x, y, z, 64, 차원, …))
    if crate::flat::on() {
        let mut o = crate::proto::Out::id(0x28);
        o.i32(1501).pos(x, y, z).i32(0).bool(false);
        let (cx, cy, cz) = (x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5);
        for p in &srv.players {
            if p.joined {
                let (dx, dy, dz) = (p.x - cx, p.y - cy, p.z - cz);
                if dx * dx + dy * dy + dz * dz < 64.0 * 64.0 {
                    p.conn.send_raw(o.0.clone());
                }
            }
        }
        return;
    }
    let pitch = crate::enchant::with_rng(|r| 2.6 + (r.next_float() - r.next_float()) * 0.8);
    crate::mob::sound(srv, "random.fizz", x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, 0.5, pitch);
}

/// ahv.a(adm) tickRate: 물 5, 용암은 하늘 없는 차원(anm.o() — 네더·엔드) 10, 겉세계 30
pub(super) fn tick_rate(srv: &Server, liquid: u16) -> u64 {
    if is_water(liquid) {
        5
    } else if srv.world.dim != 0 {
        10
    } else {
        30
    }
}

pub(super) fn liquid_level(srv: &Server, x: i32, y: i32, z: i32, liquid: u16) -> i32 {
    let s = srv.world.get(x, y, z);
    if same_liquid(s >> 4, liquid) {
        (s & 15) as i32
    } else {
        -1
    }
}

/// agl.g isBlocked: 문(agh)·선 표지판(afi.an)·사다리(au)·사탕수수(aM), Material.portal(arm.E — 네더 차원문 90·엔드 차원문 119),
/// 그 밖엔 Material.blocksMovement (벽 표지판 68 은 나무 재질이라 여기서 막힘)
pub(super) fn blocks_flow(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    let id = srv.world.get(x, y, z) >> 4;
    if matches!(id, 64 | 71 | 193..=197 | 63 | 68 | 65 | 83 | 90 | 119) {
        return true;
    }
    block::row(id).blocks_move
}

/// ahv.h canFlowInto
pub(super) fn can_flow_into(srv: &Server, x: i32, y: i32, z: i32, liquid: u16) -> bool {
    let id = srv.world.get(x, y, z) >> 4;
    !same_liquid(id, liquid) && !is_lava(id) && !blocks_flow(srv, x, y, z)
}

/// agl.a(adm, cj, alz, int) tryFlowInto: 공기가 아니면 용암은 치익 소리, 물은 dropBlockAsItem(…, 0) 만
/// (2001 부서짐 효과 없음, 사이에 공기를 두지 않고 바로 setBlockState(…, 3))
pub(super) fn try_flow_into(srv: &mut Server, x: i32, y: i32, z: i32, level: i32, liquid: u16) {
    if !can_flow_into(srv, x, y, z, liquid) {
        return;
    }
    let cur = srv.world.get(x, y, z);
    if cur >> 4 != 0 {
        if is_lava(liquid) {
            mix_effects(srv, x, y, z);
        } else {
            wash_drops(srv, x, y, z, cur);
        }
    }
    set_block(srv, x, y, z, (liquid << 4) | (level as u16 & 15));
}

/// afh.b(adm, cj, alz, int) dropBlockAsItem (행운 0) — 물에 씻긴 블록의 떨굼. 해골은 타일 SkullType 이 손상값
/// (ajm 은 떨굼을 breakBlock 에서 한다 — setBlockState 가 옛 블록 breakBlock 을 부르므로 같은 때)
pub(super) fn wash_drops(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    let id = state >> 4;
    let skull_type = if id == 144 { Some(crate::tile::get_nbt(srv, x, y, z).map(|c| c.int("SkullType") as i16).unwrap_or(0)) } else { None };
    crate::clickable::on_break(srv, x, y, z, None);
    crate::container::on_break(srv, x, y, z);
    crate::tile::remove(srv, x, y, z);
    if srv.level.rule_bool("doTileDrops") {
        let r = srv.rand();
        for it in crate::drops::drops(state, None, r) {
            entity::spawn_item(srv, x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, it, true);
        }
        if let Some(d) = skull_type {
            entity::spawn_item(srv, x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, crate::proto::Item::new(397, 1, d), true);
        }
    }
}

/// 북·남·서·동. 정품 cq.c.a(Plane.HORIZONTAL) 는 북·동·남·서 순으로 돌지만, 그 순서가 결과에 닿는 곳은
/// agl.f 의 EnumSet(서수 순 = 북·남·서·동)을 흐를 때뿐이고 나머지(가장 작은 값·처음 찾은 거리)는 순서와 무관하다
pub(super) const HORIZ: [(i32, i32); 4] = [(0, -1), (0, 1), (-1, 0), (1, 0)];

pub(super) fn slope_distance(srv: &Server, x: i32, y: i32, z: i32, dist: i32, from: usize, liquid: u16) -> i32 {
    let mut best = 1000;
    // agl.a(adm, cj, int, cq): 1.8.9 는 물·용암 모두 4 (용암 2 는 1.13 이후)
    let limit = 4;
    for (k, (dx, dz)) in HORIZ.iter().enumerate() {
        if k == from {
            continue;
        }
        let (nx, nz) = (x + dx, z + dz);
        if blocks_flow(srv, nx, y, nz) || liquid_level(srv, nx, y, nz, liquid) == 0 {
            continue;
        }
        if !blocks_flow(srv, nx, y - 1, nz) {
            return dist;
        }
        if dist < limit {
            let j = slope_distance(srv, nx, y, nz, dist + 1, k ^ 1, liquid);
            if j < best {
                best = j;
            }
        }
    }
    best
}

/// ahv.f getPossibleFlowDirections
pub(super) fn flow_dirs(srv: &Server, x: i32, y: i32, z: i32, liquid: u16) -> Vec<usize> {
    let mut best = 1000;
    let mut out = Vec::new();
    for (k, (dx, dz)) in HORIZ.iter().enumerate() {
        let (nx, nz) = (x + dx, z + dz);
        if blocks_flow(srv, nx, y, nz) || liquid_level(srv, nx, y, nz, liquid) == 0 {
            continue;
        }
        let cost = if blocks_flow(srv, nx, y - 1, nz) { slope_distance(srv, nx, y, nz, 1, k ^ 1, liquid) } else { 0 };
        if cost < best {
            out.clear();
        }
        if cost <= best {
            out.push(k);
            best = cost;
        }
    }
    out
}

/// ahv.b(adm, cj, alz, Random) updateTick (흐르는 물·용암)
/// agl 흐르는 액체 updateTick — 무작위 틱(randtick.rs)에서도 부른다 (agl.a = afh.a → b)
pub fn liquid_scheduled(srv: &mut Server, x: i32, y: i32, z: i32, liquid: u16) {
    liquid_tick(srv, x, y, z, liquid);
}

pub(super) fn liquid_tick(srv: &mut Server, x: i32, y: i32, z: i32, liquid: u16) {
    let state = srv.world.get(x, y, z);
    if state >> 4 != liquid {
        return;
    }
    let mut level = (state & 15) as i32;
    // 용암은 네더(anm.n() doesWaterVaporize — ann 만 참)가 아니면 2칸씩 줄어든다. 엔드는 2 (tickRate 는 10)
    let step = if is_lava(liquid) && srv.world.dim != -1 { 2 } else { 1 };
    let mut rate: u64 = tick_rate(srv, liquid);
    if level > 0 {
        let mut l = -100;
        let mut sources = 0;
        for (dx, dz) in HORIZ {
            let m = liquid_level(srv, x + dx, y, z + dz, liquid);
            if m < 0 {
                continue;
            }
            if m == 0 {
                sources += 1;
            }
            let m = if m >= 8 { 0 } else { m };
            l = if l >= 0 && m >= l { l } else { m };
        }
        let mut j1 = l + step;
        if j1 >= 8 || l < 0 {
            j1 = -1;
        }
        let up = liquid_level(srv, x, y + 1, z, liquid);
        if up >= 0 {
            j1 = if up >= 8 { up } else { up + 8 };
        }
        if sources >= 2 && is_water(liquid) {
            let below = srv.world.get(x, y - 1, z);
            if block::row(below >> 4).solid || (same_liquid(below >> 4, liquid) && below & 15 == 0) {
                j1 = 0;
            }
        }
        if is_lava(liquid) && level < 8 && j1 < 8 && j1 > level && srv.rand() % 4 != 0 {
            rate *= 4;
        }
        if j1 == level {
            // ahv.f placeStaticBlock
            srv.world.set(x, y, z, ((liquid + 1) << 4) | (level as u16));
        } else {
            level = j1;
            if j1 < 0 {
                set_block(srv, x, y, z, 0);
            } else {
                srv.world.set(x, y, z, (liquid << 4) | j1 as u16);
                schedule(srv, x, y, z, liquid, rate);
                notify_around(srv, x, y, z);
            }
        }
    } else {
        srv.world.set(x, y, z, ((liquid + 1) << 4) | (state & 15));
    }
    // 정품은 여기서 level < 0 (방금 공기로 바뀜)이어도 아래로 흐르기를 본다 (아래로는 level+8 = 7)
    if can_flow_into(srv, x, y - 1, z, liquid) {
        if is_lava(liquid) && is_water(srv.world.get(x, y - 1, z) >> 4) {
            set_block(srv, x, y - 1, z, 1 << 4);
            mix_effects(srv, x, y - 1, z);
            return;
        }
        try_flow_into(srv, x, y - 1, z, if level >= 8 { level } else { level + 8 }, liquid);
    } else if level >= 0 && (level == 0 || blocks_flow(srv, x, y - 1, z)) {
        let k1 = if level >= 8 { 1 } else { level + step };
        if k1 >= 8 {
            return;
        }
        for k in flow_dirs(srv, x, y, z, liquid) {
            let (dx, dz) = HORIZ[k];
            try_flow_into(srv, x + dx, y, z + dz, k1, liquid);
        }
    }
}
