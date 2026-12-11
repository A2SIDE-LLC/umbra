//! 레드스톤 전력 계산 (정품 adm World.c/y/z/b, afh Block.a/b, 각 블록의 getWeakPower/getStrongPower).
//!
//! - `redstone_power(pos, side)` = adm.c(cj, cq) getRedstonePower: 꽉 찬(정규) 블록이면 그 블록의
//!   strong power, 아니면 그 블록이 `side` 쪽으로 내는 weak power.
//! - `is_side_powered` = adm.b(cj, cq), `is_block_powered` = adm.z(cj) (여섯 면 모두).
//! - `strong_power` = adm.y(cj): 이웃 여섯이 이 칸으로 내는 strong power 의 최대.
//!
//! 대조한 정품: adm.c/y/z, afh.a/b, ahu(lever)·afn(button)·ajd(torch)·ajb(wire)·air(redstone block)·
//! afd(plate)·agc(detector rail)·akj(tripwire hook)·aga(daylight detector)·agd/ajf/afx(diode).

use crate::block;
use crate::place;
use crate::server::Server;

pub const D6: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];
/// cq 숫자 순서 (0 아래 1 위 2 북 3 남 4 서 5 동) 의 오프셋
pub const F6: [(i32, i32, i32); 6] = [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)];

pub fn opposite(f: u8) -> u8 {
    place::opposite(f)
}

pub fn offset(f: u8) -> (i32, i32, i32) {
    F6[(f & 7) as usize]
}

/// 방향 오프셋 → cq 숫자
pub fn dir_of(d: (i32, i32, i32)) -> Option<u8> {
    F6.iter().position(|&x| x == d).map(|i| i as u8)
}

/// cq.e() rotateY (시계): 북→동→남→서
pub fn rotate_y(f: u8) -> u8 {
    place::rotate_y(f)
}

/// cq.f() rotateYCCW (반시계): 북→서→남→동
pub fn rotate_yccw(f: u8) -> u8 {
    match f {
        2 => 4,
        4 => 3,
        3 => 5,
        _ => 2,
    }
}

/// 블록 id
pub fn id(srv: &Server, x: i32, y: i32, z: i32) -> u16 {
    srv.world.get(x, y, z) >> 4
}

/// afh.v() isNormalCube (꽉 찬 불투명 + 전력을 내지 않는 블록)
pub fn normal_cube(state: u16) -> bool {
    let id = state >> 4;
    block::row(id).opaque_cube && !can_provide_power(id)
}

/// afh.i() canProvidePower — 이 블록이 전력을 낼 수 있는가 (레드스톤 부품)
pub fn can_provide_power(id: u16) -> bool {
    // ---- bug1165 ---- 1.16.5 모드 확장 블록 (단추·압력판·과녁)
    if id >= crate::flat::EXT_FIRST && crate::flat::on() {
        return crate::flat::redstone::is_source_id(id);
    }
    // ---- mods v5 3단계 ---- 정의 power_source
    if id >= crate::v5::block::BLOCK_FIRST {
        return crate::v5::logic::power_source(id);
    }
    matches!(id, 28 | 55 | 69 | 70 | 72 | 75 | 76 | 77 | 93 | 94 | 131 | 143 | 147 | 148 | 149 | 150 | 151 | 152 | 178) || (id == crate::v1122::blocks::OBSERVER && crate::v1122::blocks::on())
}

/// afh.a(adq, cj, alz, cq) getWeakPower — 블록이 `side` 쪽으로 내는 약한 전력
pub fn weak_power(srv: &Server, x: i32, y: i32, z: i32, state: u16, side: u8) -> i32 {
    let id = state >> 4;
    // ---- bug1165 ---- 1.16.5 모드 확장 블록
    if let Some(v) = crate::flat::redstone::weak(state, side) {
        return v;
    }
    let m = state & 15;
    match id {
        // 레버·버튼: 켜지면 모든 면 15 (ahu/afn a)
        69 | 77 | 143 => {
            if m & 8 != 0 {
                15
            } else {
                0
            }
        }
        // 켜진 횃불: 모든 면 15 (ajd a)
        76 => 15,
        // ---- fix12s-content ---- 1.12 관찰자 asl.b
        218 if crate::v1122::blocks::on() => crate::v1122::block_tick::observer_power(state, side),
        // 레드스톤 블록 (air a)
        152 => 15,
        // 가루 (ajb.a(adq,cj,alz,cq) getWeakPower). 정품 side = 소비 블록→가루 방향 = opposite(side).
        55 => wire_weak_power(srv, x, y, z, m, side),
        // 반복기: 출력 쪽(입력 방향의 반대)으로 15 (agd a)
        93 | 94 => {
            if id == 94 && diode_output_side(m) == side {
                15
            } else {
                0
            }
        }
        // 비교기: 출력 쪽으로 저장된 출력 세기 (afx a)
        149 | 150 => {
            if id == 150 && diode_output_side(m) == side {
                crate::redstone_diode::comparator_output(srv, x, y, z)
            } else {
                0
            }
        }
        // 압력판: 모든 면 (afd a)
        70 | 72 => {
            if m & 1 != 0 {
                15
            } else {
                0
            }
        }
        // 무게 압력판: 모든 면 (akp a)
        147 | 148 => m as i32,
        // 감지 레일: 모든 면 (agc a)
        28 => {
            if m & 8 != 0 {
                15
            } else {
                0
            }
        }
        // 덫 상자 (afs O/l 는 비교기 값이지 전력은 아니다)
        // 철사 고리: 모든 면 15 (akj a)
        131 => {
            if m & 8 != 0 {
                15
            } else {
                0
            }
        }
        // 일광 감지기: 모든 면 (aga a)
        151 | 178 => m as i32,
        // ---- mods v5 3단계 ---- 모드가 power_out 으로 적은 면별 약전력
        n if n >= crate::v5::block::BLOCK_FIRST && crate::v5::logic::power_source(n) => crate::v5::logic::weak_power(srv, x, y, z, side),
        _ => 0,
    }
}

thread_local! {
    /// ajb.Q (canProvidePower) 의 반대: 가루가 자기 세기를 계산하는 동안(adm.A 호출 중) 가루는 전력을 내지 않는다.
    static WIRE_CALC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 가루 세기 계산 구간 (정품 ajb.a(adm,cj,cj,alz): `this.Q = false; adm.A(pos); this.Q = true`)
pub fn with_wire_calc<T>(f: impl FnOnce() -> T) -> T {
    WIRE_CALC.with(|c| c.set(true));
    let r = f();
    WIRE_CALC.with(|c| c.set(false));
    r
}

/// ajb.a(alz, cq) canConnectTo (`side` 는 정품 cq — None 이면 위/아래 계단 검사용)
fn wire_can_connect_to(state: u16, side: Option<u8>) -> bool {
    let id = state >> 4;
    if id == 55 {
        true
    } else if id == 93 || id == 94 {
        let f = diode_facing(state & 15);
        Some(f) == side || Some(opposite(f)) == side
    } else {
        can_provide_power(id) && side.is_some()
    }
}

/// ajb.d(adq, cj, cq) — 가루가 정품 방향 `dir` 쪽으로 이어졌는가 (getWeakPower 의 EnumSet)
fn wire_connects(srv: &Server, x: i32, y: i32, z: i32, dir: u8) -> bool {
    let (dx, dy, dz) = offset(dir);
    let (nx, ny, nz) = (x + dx, y + dy, z + dz);
    let ns = srv.world.get(nx, ny, nz);
    let n_normal = normal_cube(ns);
    let up_normal = normal_cube(srv.world.get(x, y + 1, z));
    if !up_normal && n_normal && wire_can_connect_to(srv.world.get(nx, ny + 1, nz), None) {
        return true;
    }
    if wire_can_connect_to(ns, Some(dir)) {
        return true;
    }
    if ns >> 4 == 94 && diode_facing(ns & 15) == dir {
        return true;
    }
    !n_normal && wire_can_connect_to(srv.world.get(nx, ny - 1, nz), None)
}

/// ajb.a(adq,cj,alz,cq) getWeakPower. isrv `side` = 가루→소비 방향, 정품 cq = 그 반대.
fn wire_weak_power(srv: &Server, x: i32, y: i32, z: i32, m: u16, side: u8) -> i32 {
    if WIRE_CALC.with(|c| c.get()) {
        return 0;
    }
    let p = (m & 15) as i32;
    let vside = opposite(side);
    if p == 0 {
        return 0;
    }
    if vside == 1 {
        return p;
    }
    // cq.c.a = 수평 북·동·남·서
    let set: Vec<u8> = [2u8, 5, 3, 4].into_iter().filter(|&d| wire_connects(srv, x, y, z, d)).collect();
    let horizontal = vside >= 2;
    if horizontal && set.is_empty() {
        return p;
    }
    if set.contains(&vside) && !set.contains(&rotate_yccw(vside)) && !set.contains(&rotate_y(vside)) {
        p
    } else {
        0
    }
}

/// afh.b(adq, cj, alz, cq) getStrongPower — `side` 쪽(그 방향의 블록)으로 내는 강한 전력
pub fn strong_power_from(srv: &Server, x: i32, y: i32, z: i32, state: u16, side: u8) -> i32 {
    let id = state >> 4;
    // ---- bug1165 ---- 1.16.5 모드 확장 블록
    if let Some(v) = crate::flat::redstone::strong(state, side) {
        return v;
    }
    let m = state & 15;
    match id {
        // 레버: 붙은 블록 쪽 (ahu b)
        69 => {
            if m & 8 != 0 && place::support(state).and_then(dir_of) == Some(side) {
                15
            } else {
                0
            }
        }
        // 버튼: 붙은 블록 쪽 (afn b — FACING 은 붙은 블록을 가리킨다)
        77 | 143 => {
            if m & 8 != 0 && place::support(state).and_then(dir_of) == Some(side) {
                15
            } else {
                0
            }
        }
        // ---- fix12s-content ---- 1.12 관찰자 asl.c = b
        218 if crate::v1122::blocks::on() => crate::v1122::block_tick::observer_power(state, side),
        // 횃불: 위 블록 (ajd b)
        76 => {
            if side == 1 {
                15
            } else {
                0
            }
        }
        // 압력판: 아래 블록 (afd b)
        70 | 72 => {
            if side == 0 && m & 1 != 0 {
                15
            } else {
                0
            }
        }
        // 무게 압력판: 아래 블록
        147 | 148 => {
            if side == 0 {
                m as i32
            } else {
                0
            }
        }
        // 감지 레일: 아래 블록
        28 => {
            if side == 0 && m & 8 != 0 {
                15
            } else {
                0
            }
        }
        // 철사 고리: 붙은 블록 (FACING 의 반대)
        131 => {
            if m & 8 != 0 && opposite(hook_facing(m)) == side {
                15
            } else {
                0
            }
        }
        // 가루: getStrongPower = Q ? getWeakPower : 0 (ajb.b) — 가루가 가리키는 꽉 찬 블록은 램프·피스톤 등을 켠다
        55 => weak_power(srv, x, y, z, state, side),
        // 반복기·비교기: getStrongPower 가 getWeakPower 를 그대로 부른다 (agd b)
        93 | 94 => weak_power(srv, x, y, z, state, side),
        149 | 150 => weak_power(srv, x, y, z, state, side),
        // ---- mods v5 3단계 ---- 면별 강전력
        n if n >= crate::v5::block::BLOCK_FIRST && crate::v5::logic::power_source(n) => crate::v5::logic::strong_power(srv, x, y, z, side),
        _ => 0,
    }
}

/// adm.y(cj) getStrongPower: 이웃이 이 칸으로 내는 strong power 의 최대
pub fn strong_power(srv: &Server, x: i32, y: i32, z: i32) -> i32 {
    let mut best = 0;
    for (k, (dx, dy, dz)) in F6.iter().enumerate() {
        let (nx, ny, nz) = (x + dx, y + dy, z + dz);
        let s = srv.world.get(nx, ny, nz);
        best = best.max(strong_power_from(srv, nx, ny, nz, s, opposite(k as u8)));
        if best >= 15 {
            break;
        }
    }
    best
}

/// adm.c(cj, cq) getRedstonePower
pub fn redstone_power(srv: &Server, x: i32, y: i32, z: i32, side: u8) -> i32 {
    let s = srv.world.get(x, y, z);
    if normal_cube(s) {
        strong_power(srv, x, y, z)
    } else {
        weak_power(srv, x, y, z, s, side)
    }
}

/// adm.b(cj, cq) isSidePowered
pub fn is_side_powered(srv: &Server, x: i32, y: i32, z: i32, side: u8) -> bool {
    redstone_power(srv, x, y, z, side) > 0
}

/// adm.z(cj) isBlockPowered: 여섯 면 어디서든 전력이 오는가
pub fn is_block_powered(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    is_block_powered_except(srv, x, y, z, None)
}

/// 횃불 자기 자신을 빼고 볼 때 (aju/ajd: 붙은 블록이 켜졌는가)
pub fn is_block_powered_except(srv: &Server, x: i32, y: i32, z: i32, skip: Option<(i32, i32, i32)>) -> bool {
    for (k, (dx, dy, dz)) in F6.iter().enumerate() {
        let n = (x + dx, y + dy, z + dz);
        if Some(n) == skip {
            continue;
        }
        if redstone_power(srv, n.0, n.1, n.2, opposite(k as u8)) > 0 {
            return true;
        }
    }
    false
}

// ───────── 반복기·비교기 방향 ─────────

/// 수평 index (0 남 1 서 2 북 3 동) → cq
pub fn h_index_dir(i: u16) -> u8 {
    match i & 3 {
        0 => 3,
        1 => 4,
        2 => 2,
        _ => 5,
    }
}

/// 반복기·비교기 meta 의 FACING = 입력 쪽 (정품 onBlockPlaced = placer.getHorizontalFacing().getOpposite())
pub fn diode_facing(m: u16) -> u8 {
    h_index_dir(m)
}

/// 출력 쪽 = FACING 의 반대
pub fn diode_output_side(m: u16) -> u8 {
    opposite(diode_facing(m))
}

/// 철사 고리 meta → FACING (수평 index)
fn hook_facing(m: u16) -> u8 {
    h_index_dir(m)
}
