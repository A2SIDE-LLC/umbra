//! 블록 바뀜과 이웃 알림 (Chunk.setBlockState · afh.c onBlockAdded · afh.a onNeighborBlockChange · agp BlockFalling)

use super::*;
use crate::v1122::blocks as b12;

/// 블록을 바꾸고 이웃에 알린다 (adm.a(cj, alz, 3) → notifyNeighborsOfStateChange)
pub fn set_block(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    let old = srv.world.set(x, y, z, state);
    if old != state {
        // 정품 Chunk.setBlockState: 옛 블록의 breakBlock → 움직이는 블록(36)이면 타일을 지운다
        if old >> 4 == 36 && state >> 4 != 36 {
            crate::piston::moving_removed(srv, x, y, z);
        }
        // 철사 고리·철사: breakBlock / onBlockAdded (종류가 바뀔 때만, 이웃 알림 앞)
        crate::redstone_sensor::block_changed(srv, x, y, z, old, state);
        // ---- mods v5 3단계 ---- 옛 v5 블록 breakBlock·새 v5 블록 onBlockAdded (Chunk.setBlockState 안, 이웃 알림 앞)
        crate::v5::logic::block_changed(srv, x, y, z, old, state);
        // 통나무·잎 breakBlock (ahw.b / ahs.b): 둘레 잎 check_decay
        if old >> 4 != state >> 4 {
            crate::randtick::mark_leaves(srv, x, y, z, old >> 4);
        }
        notify_around(srv, x, y, z);
        // ---- fix12s-content ---- 1.12 amu.c(et, aow) updateObservingBlocksAt · asl.b breakBlock (켜진 관찰자가 없어지면 뒤 칸 알림)
        if b12::on() {
            crate::v1122::block_tick::observers_around(srv, x, y, z);
            if old >> 4 == b12::OBSERVER && state >> 4 != b12::OBSERVER {
                crate::v1122::block_tick::observer_removed(srv, x, y, z, old);
            }
        }
        // ---- fix12s-core ---- 1.12 aqt.a(…, aow, et): 바뀐 칸의 옛 블록이 서리 얼음이면(1.12 markAndNotifyBlock 은 옛 블록을 넘긴다)
        // 둘레 서리 얼음 중 이웃 서리 얼음이 2 개 못 되는 것은 물로
        if old >> 4 == b12::FROSTED_ICE && state >> 4 != b12::FROSTED_ICE && b12::on() {
            crate::v1122::block_tick::frosted_neighbor_gone(srv, x, y, z);
        }
        on_added(srv, x, y, z, state);
        if matches!(state >> 4, 25 | 52 | 63 | 68 | 84 | 137 | 138 | 140 | 149 | 150) || (matches!(state >> 4, 210 | 211) && crate::v1122::blocks::on()) {
            crate::tile::ensure_block_tile(srv, x, y, z, state >> 4);
        }
        let rs = |s: u16| {
            let id = s >> 4;
            crate::redstone_power::can_provide_power(id)
                || matches!(id, 23 | 25 | 28 | 29 | 33 | 34 | 36 | 46 | 54 | 61 | 62 | 70 | 72 | 84 | 92 | 93 | 94 | 117 | 131 | 132 | 137 | 146 | 147 | 148 | 149 | 150 | 151 | 154 | 158 | 178 | 210 | 211)
                || block::row(id).opaque_cube
        };
        if rs(old) || rs(state) {
            crate::redstone::update_around(srv, x, y, z);
        }
        // ---- bug1165 ---- 1.16.5 확장 블록 비교기 값(퇴비통·벌집·정박기…)이 바뀌면 updateNeighbourForOutputSignal
        if crate::flat::on() && (crate::flat::redstone::has_analog(old >> 4) || crate::flat::redstone::has_analog(state >> 4)) {
            crate::redstone_diode::notify_comparators(srv, (x, y, z));
        }
    }
}

/// 이웃에 알리지 않고 블록만 바꾼다 (정품 setBlockState flag 4 — 피스톤 doMove 중 재귀 방지)
pub fn set_block_quiet(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    let old = srv.world.set(x, y, z, state);
    if old != state && old >> 4 == 36 && state >> 4 != 36 {
        crate::piston::moving_removed(srv, x, y, z);
    }
    // ---- fix12s-content ---- 1.12: flag 16 이 아니면 관찰자는 늘 본다 (markAndNotifyBlock)
    if old != state && b12::on() {
        crate::v1122::block_tick::observers_around(srv, x, y, z);
    }
    // Chunk.setBlockState 는 flag 와 상관없이 breakBlock 을 부른다 (통나무·잎 → 둘레 잎 check_decay)
    if old >> 4 != state >> 4 {
        crate::randtick::mark_leaves(srv, x, y, z, old >> 4);
        // ---- mods v5 3단계 ---- breakBlock·onBlockAdded 도 flag 와 상관없이
        crate::v5::logic::block_changed(srv, x, y, z, old, state);
    }
}

/// 이 블록 둘레에 이웃 바뀜만 알린다 (정품 notifyNeighborsOfStateChange)
pub fn notify_block(srv: &mut Server, x: i32, y: i32, z: i32) {
    notify_around(srv, x, y, z);
}

/// ---- fix12s-core ---- 그 칸 블록 자신의 onNeighborBlockChange (정품 amu.a(et, aow, et) neighborChanged — aro.b 가 물을 놓고 스스로 부른다)
pub fn neighbor_changed_at(srv: &mut Server, x: i32, y: i32, z: i32) {
    neighbor_changed(srv, x, y, z);
}

/// adm.c(cj, afh) notifyNeighborsOfStateChange: 서·동·아래·위·북·남 여섯 칸 (자기 칸은 안 부른다 —
/// 그래서 /setblock 으로 놓은 고인 물(9)은 이웃이 바뀌기 전엔 흐르지 않는다)
pub(super) fn notify_around(srv: &mut Server, x: i32, y: i32, z: i32) {
    for (dx, dy, dz) in [(-1, 0, 0), (1, 0, 0), (0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1)] {
        neighbor_changed(srv, x + dx, y + dy, z + dz);
    }
}

/// afh.c(adm, cj, alz) onBlockAdded: 액체·모래는 예약 틱
pub(super) fn on_added(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    let id = state >> 4;
    match id {
        // agl.c (BlockDynamicLiquid): 섞이지 않았을 때만 예약 틱 / ahv.c (BlockStaticLiquid): 섞임 검사만
        8 => schedule(srv, x, y, z, 8, tick_rate(srv, 8)),
        10 => {
            if !mix(srv, x, y, z, state) {
                schedule(srv, x, y, z, 10, tick_rate(srv, 10));
            }
        }
        11 => {
            mix(srv, x, y, z, state);
        }
        // agr.c / agr.a (모래·자갈·모루 aez): tickRate 2
        12 | 13 | 145 => schedule(srv, x, y, z, id, 2),
        // 1.12 콘크리트 가루 apq.c (v1122::block_tick)
        b12::CONCRETE_POWDER => crate::v1122::block_tick::powder_update(srv, x, y, z, state),
        // ---- fix12s-content ---- asl.c 관찰자
        b12::OBSERVER if b12::on() => crate::v1122::block_tick::observer_added(srv, x, y, z, state),
        // agj.c / agj.a: 드래곤 알 — tickRate 는 afh 기본 10
        122 => schedule(srv, x, y, z, id, 10),
        86 | 91 => crate::mob::more::on_block_added(srv, x, y, z, state),
        // agv.c onBlockAdded: 포탈 시도 → 받침 검사 → 예약 틱 (fire.rs)
        51 => crate::fire::on_added(srv, x, y, z),
        // 일광 감지기만 20틱 예약을 새로 건다 (나머지는 set_block 의 이웃 알림이 처리)
        151 | 178 => crate::redstone_sensor::on_added(srv, x, y, z, state),
        27 | 28 | 66 | 157 => crate::minecart::rail_added(srv, x, y, z),
        // 검사: notify_around 가 자기 칸을 부르지 않게 된 뒤(adm.c 그대로) 자기 칸 알림에 기대던 블록들의 정품 onBlockAdded
        // ake.c (TNT): world.z(pos) isBlockPowered 이면 점화 후 공기로
        46 => {
            if crate::redstone_power::is_block_powered(srv, x, y, z) {
                crate::tnt::ignite(srv, x, y, z);
            }
        }
        // als.c (피스톤): 타일이 없으면 checkForMove (isrv 피스톤은 타일이 없다)
        29 | 33 => crate::piston::neighbor_changed(srv, x, y, z),
        // ahn.c (호퍼): updateState — enabled = !isBlockPowered, bit 8 이 꺼짐
        154 => {
            let enabled = !crate::redstone_power::is_block_powered(srv, x, y, z);
            if (state & 8 == 0) != enabled {
                set_block(srv, x, y, z, (154 << 4) | (state & 7) | if enabled { 0 } else { 8 });
            }
        }
        _ => {}
    }
}

/// 불(51)이 옆에 있으면 TNT 가 점화된다 (agv 블록 불의 특수 처리)
pub(super) fn fire_around(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)].iter().any(|(dx, dy, dz)| srv.world.get(x + dx, y + dy, z + dz) >> 4 == 51)
}

/// afh.a(adm, cj, alz, afh) onNeighborBlockChange
pub(super) fn neighbor_changed(srv: &mut Server, x: i32, y: i32, z: i32) {
    if !(0..256).contains(&y) || !srv.world.is_loaded(x >> 4, z >> 4) {
        return;
    }
    let state = srv.world.get(x, y, z);
    let id = state >> 4;
    // ---- bug1165 ---- 1.16.5 모드 확장 블록 neighborChanged (다락문·문·울타리 문·종). 받침 검사는 아래 `_` 갈래가 그대로
    if id >= crate::flat::EXT_FIRST && crate::flat::on() {
        crate::flat::redstone::neighbor(srv, x, y, z);
        crate::flat::survive16::neighbor(srv, x, y, z); // ---- blk1165 ---- 새 식물 받침
    }
    let state = srv.world.get(x, y, z);
    let id = state >> 4;
    // ---- mods v5 3단계 ---- v5 블록 onNeighborBlockChange (정품 받침 검사 갈래로 안 감)
    if id >= crate::v5::block::BLOCK_FIRST {
        crate::v5::logic::fire(srv, crate::v5::block::hook::NEIGHBOR, x, y, z, state, 0, 0);
        return;
    }
    match id {
        0 => {}
        // 고인 물/용암 → 흐르는 것으로 (aiw BlockStaticLiquid.f updateLiquid), 섞임 검사
        9 | 11 => {
            if mix(srv, x, y, z, state) {
                return;
            }
            srv.world.set(x, y, z, ((id - 1) << 4) | (state & 15));
            schedule(srv, x, y, z, id - 1, tick_rate(srv, id - 1));
        }
        // agl 은 onNeighborBlockChange 를 덮어쓰지 않는다 → ahv.a = 섞임 검사만 (예약 틱을 새로 걸지 않는다)
        8 | 10 => {
            mix(srv, x, y, z, state);
        }
        // agr.c / agr.a (모래·자갈·모루 aez): tickRate 2
        12 | 13 | 145 => schedule(srv, x, y, z, id, 2),
        // 1.12 콘크리트 가루 apq.a · 흙길 arc.a (v1122::block_tick)
        b12::CONCRETE_POWDER => crate::v1122::block_tick::powder_update(srv, x, y, z, state),
        b12::GRASS_PATH => crate::v1122::block_tick::grass_path_neighbor(srv, x, y, z),
        // ---- fix12s-content ---- apj 코러스 꽃
        b12::CHORUS_FLOWER if b12::on() => crate::v1122::block_tick::chorus_flower_neighbor(srv, x, y, z),
        // agj.c / agj.a: 드래곤 알 — tickRate 는 afh 기본 10
        122 => schedule(srv, x, y, z, id, 10),
        90 => crate::portal::neighbor_changed(srv, x, y, z, state),
        51 => crate::fire::neighbor_changed(srv, x, y, z),
        106 => crate::randtick::vine_neighbor_changed(srv, x, y, z),
        93 | 94 => crate::redstone_diode::repeater_update(srv, x, y, z),
        149 | 150 => crate::redstone_diode::comparator_update(srv, x, y, z),
        29 | 33 => crate::piston::neighbor_changed(srv, x, y, z),
        // 피스톤 머리 (alt.a): 뒤가 피스톤이 아니면 스스로 사라진다
        34 => crate::piston::head_neighbor_changed(srv, x, y, z),
        23 | 158 => crate::dispenser::neighbor_changed(srv, x, y, z),
        70 | 72 | 147 | 148 | 131 | 132 | 151 | 178 => crate::redstone_sensor::neighbor_changed(srv, x, y, z),
        27 | 28 | 66 | 157 => crate::minecart::rail_neighbor(srv, x, y, z),
        25 => crate::noteblock::neighbor_changed(srv, x, y, z),
        137 | 210 | 211 => crate::redstone::command_block_neighbor(srv, x, y, z),
        46 => {
            if crate::redstone_power::is_block_powered(srv, x, y, z) || fire_around(srv, x, y, z) {
                crate::tnt::ignite(srv, x, y, z);
            }
        }
        154 => {
            // ahn.e: enabled = !world.isBlockPowered(pos) — bit 8 이 꺼짐 표시
            let enabled = !crate::redstone_power::is_block_powered(srv, x, y, z);
            if (state & 8 == 0) != enabled {
                set_block(srv, x, y, z, (154 << 4) | (state & 7) | if enabled { 0 } else { 8 });
            }
        }
        // afm.a onNeighborBlockChange → afm.e checkAndDropBlock (종류별 f canBlockStay — 작물은 빛까지, 큰 꽃은 두 칸 함께).
        // 떨굼은 dropBlockAsItem + 공기(flag 3) 라 2001 부서짐 효과가 없다
        6 | 31 | 32 | 37 | 38 | 39 | 40 | 59 | 104 | 105 | 111 | 115 | 141 | 142 | 175 | b12::BEETROOTS => {
            crate::randtick::check_and_drop(srv, x, y, z, state);
        }
        _ => {
            if let Some((dx, dy, dz)) = place::support(state) {
                let below = srv.world.get(x + dx, y + dy, z + dz);
                if !supports(state, below) {
                    // ---- fin1165 ---- 문 위칸은 받침(아래칸)을 잃어도 떨굼 없음: 1.8 BlockDoor.onNeighborBlockChange 위칸 = setBlockToAir,
                    // 1.16 노획표 blocks/*_door = half=lower 조건 (전수 대조 — 문이 두 개 떨어졌다)
                    let door_top = matches!(state >> 4, 64 | 71 | 193..=197) && state & 8 != 0;
                    break_block(srv, x, y, z, None, !door_top);
                }
            }
        }
    }
}

/// 받침이 이 블록을 버티는지 (canBlockStay 의 간단판: 붙는 면이 꽉 찬 불투명, 식물은 흙류, 문 위쪽은 아래 반쪽)
pub(super) fn supports(state: u16, below: u16) -> bool {
    let id = state >> 4;
    let b = below >> 4;
    let r = block::row(b);
    match id {
        // 꽃·풀·묘목: 잔디·흙·농지 (마른 덤불은 모래도)
        6 | 31 | 37 | 38 | 175 => matches!(b, 2 | 3 | 60) || (id == 175 && b == 175),
        32 => matches!(b, 12 | 159 | 172 | 3 | 2),
        39 | 40 => r.opaque_cube,
        59 | 141 | 142 | 104 | 105 | b12::BEETROOTS => b == 60,
        115 => b == 88,
        83 => matches!(b, 2 | 3 | 12 | 83),
        81 => matches!(b, 12 | 81),
        64 | 71 | 193..=197 => {
            if state & 8 != 0 {
                b == id
            } else {
                r.opaque_cube || b == id
            }
        }
        78 | 171 => r.opaque_cube || b == 18 || b == 161,
        _ => r.opaque_cube || r.solid && r.blocks_move,
    }
}

/// agr BlockFalling.f (updateTick) · agj BlockDragonEgg.e: 아래(agr.e)가 공기·불·물·용암이고 y ≥ 0 이면 —
/// ±32 칸 안 청크가 다 실려 있으면 떨어지는 블록 엔티티(uy: 모래는 지금 상태, 알은 기본 상태),
/// 아니면 바로 아래로 옮긴다 (agr: 멈춘 칸 위 · agj: 멈춘 칸 자체 — 정품 그대로, 플래그 2)
pub(super) fn falling_tick(srv: &mut Server, x: i32, y: i32, z: i32) {
    let state = srv.world.get(x, y, z);
    let id = state >> 4;
    if !matches!(id, 12 | 13 | 122 | 145 | 252) || y < 0 {
        return;
    }
    let below = if y > 0 { srv.world.get(x, y - 1, z) } else { 0 };
    if !falls_through(below) {
        return;
    }
    let loaded = ((x - 32) >> 4..=(x + 32) >> 4).all(|cx| ((z - 32) >> 4..=(z + 32) >> 4).all(|cz| srv.world.is_loaded(cx, cz)));
    if loaded {
        // ---- onecmd ---- 정품 agr.f 는 칸을 비우지 않는다 — uy.t_ 첫 틱(Time 0)이 제 칸이 같은 블록이면 adm.g(cj) 로 비운다
        entity::spawn_falling(srv, x, y, z, if id == 122 { 122 << 4 } else { state });
        return;
    }
    set_block(srv, x, y, z, 0);
    let mut ty = if id == 122 { y } else { y - 1 };
    while ty > 0 && falls_through(srv.world.get(x, ty, z)) {
        ty -= 1;
    }
    if ty > 0 {
        if id == 122 {
            set_block(srv, x, ty, z, 122 << 4);
        } else {
            // agr: this.Q() 기본 상태 (붉은 모래도 모래로 — 정품 그대로). 모루 aez 기본 = 북쪽(가로 번호 2)·금 0
            set_block(srv, x, ty + 1, z, if id == 145 { (145 << 4) | 2 } else { id << 4 });
        }
    }
}

/// agp.e canFallInto: 공기·불·물·용암
pub fn falls_through(state: u16) -> bool {
    matches!(state >> 4, 0 | 51 | 8 | 9 | 10 | 11)
}
