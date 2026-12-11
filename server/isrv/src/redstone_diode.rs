//! 반복기(93/94, ajf BlockRedstoneDiode/agd)와 비교기(149/150, afx BlockRedstoneComparator).
//!
//! 방향 규칙: meta 하위 2비트 = FACING = **입력 쪽**(정품 onBlockPlaced = placer.getHorizontalFacing().getOpposite()).
//! 출력은 FACING 의 반대. 입력 세기는 입력 쪽 블록이 이쪽으로 내는 전력(`redstone_power(입력, FACING 반대)`).
//! - 반복기 지연 = 1..4 (meta bit 2-3), 예약 틱 지연 = 지연×2 (agd.d). 켜질 때 1틱 뒤, 꺼질 때 지연×2.
//! - 비교기 = 2틱 (afx.d), 비교/빼기 모드(meta bit 2), 출력 세기 타일 엔티티 OutputSignal.
//! - 잠금 = 양옆에서 들어오는 (canProvidePower 블록의) 전력 (agd.b/c, ajf.b).
//! - 예약 틱 우선순위: 앞 반복기로 출력이 들어가면 -3, 켜진 상태면 -2, 그 밖 -1 (agd.g).

use crate::container::tiles::{self, TKind};
use crate::nbt::{Compound, Tag};
use crate::redstone_power as rp;
use crate::server::Server;
use crate::tick;

pub const REPEATER_OFF: u16 = 93;
pub const REPEATER_ON: u16 = 94;
pub const COMPARATOR_OFF: u16 = 149;
pub const COMPARATOR_ON: u16 = 150;

pub fn is_diode(id: u16) -> bool {
    matches!(id, REPEATER_OFF | REPEATER_ON | COMPARATOR_OFF | COMPARATOR_ON)
}

fn state_at(srv: &Server, x: i32, y: i32, z: i32) -> u16 {
    srv.world.get(x, y, z)
}

/// 반복기 지연 1..4 (meta bit 2-3)
pub fn repeater_delay(m: u16) -> u64 {
    (((m >> 2) & 3) + 1) as u64
}

/// 입력 쪽 블록이 이 다이오드로 내는 세기 (agd.f getInputSignal)
pub fn input_signal(srv: &Server, x: i32, y: i32, z: i32, m: u16) -> i32 {
    let facing = rp::diode_facing(m);
    let (dx, dy, dz) = rp::offset(facing);
    let (bx, by, bz) = (x + dx, y + dy, z + dz);
    // 입력 블록은 다이오드 쪽(반대 방향)으로 전력을 낸다.
    rp::redstone_power(srv, bx, by, bz, rp::opposite(facing))
}

/// 양옆에서 들어오는 세기 (agd.c getPowerOnSides)
pub fn side_signal(srv: &Server, x: i32, y: i32, z: i32, m: u16) -> i32 {
    let facing = rp::diode_facing(m);
    let mut best = 0;
    for side in [rp::rotate_y(facing), rp::rotate_yccw(facing)] {
        let (dx, dy, dz) = rp::offset(side);
        let (nx, ny, nz) = (x + dx, y + dy, z + dz);
        let s = state_at(srv, nx, ny, nz);
        if !rp::can_provide_power(s >> 4) {
            continue;
        }
        // 옆 블록이 이 다이오드 쪽(반대 방향)으로 내는 전력 (agd.c: 가루는 세기, 나머지는 strong)
        // ---- bug1165 ---- 1.16 bvy DiodeBlock.getAlternateSignal: 레드스톤 블록은 15 (1.8 agd.c 는 strong 0 이라 0)
        let v = if s >> 4 == 152 && crate::flat::on() {
            15
        } else if s >> 4 == 55 {
            (s & 15) as i32
        } else {
            rp::strong_power_from(srv, nx, ny, nz, s, rp::opposite(side))
        };
        best = best.max(v);
    }
    best
}

/// 잠금: 양옆 입력이 있으면 참 (ajf.b / agd.b)
fn locked(srv: &Server, x: i32, y: i32, z: i32, m: u16) -> bool {
    side_signal(srv, x, y, z, m) > 0
}

/// 앞(출력 쪽)에 있는 다이오드가 우리 쪽으로 입력을 두고 있나 (agd.i)
fn facing_towards_repeater(srv: &Server, x: i32, y: i32, z: i32, m: u16) -> bool {
    let out = rp::diode_output_side(m);
    let (dx, dy, dz) = rp::offset(out);
    let s = state_at(srv, x + dx, y + dy, z + dz);
    is_diode(s >> 4) && rp::diode_facing(s & 15) == rp::diode_facing(m)
}

// ───────── 반복기 ─────────

/// 이웃이 바뀌었을 때 (agd.a(adm,cj,alz,afh) → g updateState)
pub fn repeater_update(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = state_at(srv, x, y, z);
    let id = s >> 4;
    if !matches!(id, REPEATER_OFF | REPEATER_ON) {
        return;
    }
    let m = s & 15;
    if locked(srv, x, y, z, m) {
        return;
    }
    let powered = input_signal(srv, x, y, z, m) > 0;
    if powered == (id == REPEATER_ON) {
        return;
    }
    let delay = repeater_delay(m) * 2;
    let prio = if facing_towards_repeater(srv, x, y, z, m) {
        -3
    } else if id == REPEATER_ON {
        -2
    } else {
        -1
    };
    tick::schedule_prio(srv, x, y, z, id, delay, prio);
}

/// 예약 틱 (agd.b updateTick). 정품은 예약한 블록과 지금 블록이 다르면 건너뛴다.
pub fn repeater_tick(srv: &mut Server, x: i32, y: i32, z: i32, expected: u16) {
    let s = state_at(srv, x, y, z);
    let id = s >> 4;
    if !matches!(id, REPEATER_OFF | REPEATER_ON) || id != expected {
        return;
    }
    let m = s & 15;
    if locked(srv, x, y, z, m) {
        return;
    }
    let powered = input_signal(srv, x, y, z, m) > 0;
    if id == REPEATER_ON && !powered {
        tick::set_block(srv, x, y, z, (REPEATER_OFF << 4) | m);
    } else if id == REPEATER_OFF {
        tick::set_block(srv, x, y, z, (REPEATER_ON << 4) | m);
        if !powered {
            // 한 틱짜리 펄스: 지연 뒤에 다시 꺼진다 (agd.b)
            tick::schedule_prio(srv, x, y, z, REPEATER_ON, repeater_delay(m) * 2, -1);
        }
    }
}

/// 놓였을 때 (agd.a(adm,cj,alz,pr,zx) onBlockPlacedBy: 입력이 있으면 1틱 뒤)
pub fn diode_placed(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = state_at(srv, x, y, z);
    match s >> 4 {
        93 | 94 => repeater_placed(srv, x, y, z),
        149 | 150 => {
            if should_be_powered(srv, x, y, z, s & 15) {
                tick::schedule_prio(srv, x, y, z, s >> 4, 1, -1);
            }
        }
        _ => {}
    }
}

pub fn repeater_placed(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = state_at(srv, x, y, z);
    if !matches!(s >> 4, REPEATER_OFF | REPEATER_ON) {
        return;
    }
    if input_signal(srv, x, y, z, s & 15) > 0 {
        tick::schedule_prio(srv, x, y, z, s >> 4, 1, -1);
    }
}

// ───────── 비교기 ─────────

/// 비교기 타일 엔티티 (ala TileEntityComparator) 의 OutputSignal
pub fn comparator_output(srv: &Server, x: i32, y: i32, z: i32) -> i32 {
    match crate::tile::get_nbt(srv, x, y, z) {
        Some(c) if c.str("id") == "Comparator" => c.int("OutputSignal") as i32,
        _ => 0,
    }
}

fn set_comparator_output(srv: &mut Server, x: i32, y: i32, z: i32, v: i32) {
    let mut c = match crate::tile::get_nbt(srv, x, y, z) {
        Some(c) if c.str("id") == "Comparator" => c,
        _ => default_comparator_tile(x, y, z),
    };
    c.set("OutputSignal", Tag::Int(v));
    crate::tile::put_nbt(srv, x, y, z, c);
    crate::tile::send_update(srv, x, y, z);
}

pub fn default_comparator_tile(x: i32, y: i32, z: i32) -> Compound {
    let mut c = Compound::new();
    c.set("id", Tag::Str("Comparator".into()));
    c.set("x", Tag::Int(x));
    c.set("y", Tag::Int(y));
    c.set("z", Tag::Int(z));
    c.set("OutputSignal", Tag::Int(0));
    c
}

/// afx.a(adq,cj,alz) getOutputSignal: 빼기 모드면 입력-옆, 아니면 입력
fn calculate_output_signal(srv: &Server, x: i32, y: i32, z: i32, m: u16) -> i32 {
    let input = comparator_input(srv, x, y, z, m);
    if m & 4 != 0 {
        (input - side_signal(srv, x, y, z, m)).max(0)
    } else {
        input
    }
}

/// afx.f getInputSignal: 뒤 입력 + (컨테이너·커맨드 블록·액자·케이크·주크박스…) 비교기 값
pub fn comparator_input(srv: &Server, x: i32, y: i32, z: i32, m: u16) -> i32 {
    let mut i = input_signal(srv, x, y, z, m);
    let facing = rp::diode_facing(m);
    let (dx, dy, dz) = rp::offset(facing);
    let (bx, by, bz) = (x + dx, y + dy, z + dz);
    let bs = state_at(srv, bx, by, bz);
    if has_override(bs >> 4) {
        i = override_value(srv, bx, by, bz);
    } else if i < 15 && rp::normal_cube(bs) {
        let (cx, cy, cz) = (bx + dx, by + dy, bz + dz);
        let cs = state_at(srv, cx, cy, cz);
        if has_override(cs >> 4) {
            i = override_value(srv, cx, cy, cz);
        } else if crate::randtick::mat(cs) == b'a' {
            // afx.a(adm, cq, cj): 방향이 비교기와 같은 액자가 꼭 하나면 uo.q()
            if let Some(v) = crate::hanging::comparator_at(cx, cy, cz, facing) {
                i = v;
            }
        }
    }
    i
}

/// afx.e shouldBePowered
fn should_be_powered(srv: &Server, x: i32, y: i32, z: i32, m: u16) -> bool {
    let i = comparator_input(srv, x, y, z, m);
    if i >= 15 {
        true
    } else if i == 0 {
        false
    } else {
        let side = side_signal(srv, x, y, z, m);
        if side == 0 {
            true
        } else {
            i >= side
        }
    }
}


/// 이웃이 바뀌었을 때 (afx.g updateState)
pub fn comparator_update(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = state_at(srv, x, y, z);
    let id = s >> 4;
    if !matches!(id, COMPARATOR_OFF | COMPARATOR_ON) {
        return;
    }
    let m = s & 15;
    let out = calculate_output_signal(srv, x, y, z, m);
    let stored = comparator_output(srv, x, y, z);
    let powered = id == COMPARATOR_ON;
    let should = should_be_powered(srv, x, y, z, m);
    if out != stored || powered != should {
        let prio = if facing_towards_repeater(srv, x, y, z, m) { -1 } else { 0 };
        tick::schedule_prio(srv, x, y, z, id, 2, prio);
    }
}

/// afx.k updateOutput
fn update_output(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = state_at(srv, x, y, z);
    let id = s >> 4;
    if !matches!(id, COMPARATOR_OFF | COMPARATOR_ON) {
        return;
    }
    let m = s & 15;
    let out = calculate_output_signal(srv, x, y, z, m);
    let stored = comparator_output(srv, x, y, z);
    if out != stored || m & 4 == 0 {
        let should = should_be_powered(srv, x, y, z, m);
        let powered = id == COMPARATOR_ON;
        // 정품 순서: 타일 OutputSignal 먼저, 그다음 깃발(flag 2 = 이웃 알림 없이), 마지막에 이웃 알림
        set_comparator_output(srv, x, y, z, out);
        if powered != should {
            let nid = if should { COMPARATOR_ON } else { COMPARATOR_OFF };
            let nmeta = (m & 7) | if should { 8 } else { 0 };
            tick::set_block_quiet(srv, x, y, z, (nid << 4) | nmeta);
        }
        let (ox, oy, oz) = {
            let (dx, dy, dz) = rp::offset(rp::diode_output_side(m));
            (x + dx, y + dy, z + dz)
        };
        tick::notify_block(srv, ox, oy, oz);
        crate::redstone::update_around(srv, x, y, z);
    }
}

/// 예약 틱 (afx.b updateTick). 예약한 블록과 다르면 건너뛴다.
pub fn comparator_tick(srv: &mut Server, x: i32, y: i32, z: i32, expected: u16) {
    let s = state_at(srv, x, y, z);
    if !matches!(s >> 4, COMPARATOR_OFF | COMPARATOR_ON) || s >> 4 != expected {
        return;
    }
    // afx.b: 켜진 비교기는 먼저 꺼진 블록 + powered meta 로 바꾼 뒤 출력 갱신
    // (우리는 update_output 이 조용히 상태를 바꾸므로 바로 갱신해도 결과가 같다)
    update_output(srv, x, y, z);
}

/// 우클릭: 비교/빼기 모드 바꾸기 (afx.a onBlockActivated)
pub fn comparator_activate(srv: &mut Server, x: i32, y: i32, z: i32) -> bool {
    let s = state_at(srv, x, y, z);
    let id = s >> 4;
    if !matches!(id, COMPARATOR_OFF | COMPARATOR_ON) {
        return false;
    }
    let m = s & 15;
    let meta = (m & !4) | if m & 4 == 0 { 4 } else { 0 };
    tick::set_block(srv, x, y, z, (id << 4) | meta);
    // random.click 소리 (0.3, 빼기 0.55 / 비교 0.5)
    let mut o = crate::proto::Out::id(0x29);
    o.string("random.click").i32((x * 8) as i32).i32((y * 8) as i32).i32((z * 8) as i32).f32(0.3)
        .u8((if meta & 4 != 0 { 0.55f32 } else { 0.5f32 } * 63.0) as u8);
    srv.broadcast(o);
    tick::schedule_prio(srv, x, y, z, id, 2, 0);
    update_output(srv, x, y, z);
    true
}

/// adm.e(cj, afh) updateComparatorOutputLevel: 이웃(또는 꽉 찬 블록 너머) 비교기를 깨운다.
/// 정품 akw.p_() markDirty 가 컨테이너 내용이 바뀔 때마다 부른다.
pub fn notify_comparators(srv: &mut Server, p: (i32, i32, i32)) {
    for f in [2u8, 5, 3, 4] {
        let (dx, dy, dz) = rp::offset(f);
        let (nx, ny, nz) = (p.0 + dx, p.1 + dy, p.2 + dz);
        let s = state_at(srv, nx, ny, nz);
        if matches!(s >> 4, COMPARATOR_OFF | COMPARATOR_ON) {
            comparator_update(srv, nx, ny, nz);
        } else if rp::normal_cube(s) {
            let (mx, my, mz) = (nx + dx, ny + dy, nz + dz);
            if matches!(state_at(srv, mx, my, mz) >> 4, COMPARATOR_OFF | COMPARATOR_ON) {
                comparator_update(srv, mx, my, mz);
            }
        }
    }
}

/// 비교기 값을 내는 블록 (afh.O hasComparatorInputOverride)
pub fn has_override(id: u16) -> bool {
    // ---- bug1165 ---- 1.16.5 모드 확장 블록 (퇴비통·벌집·리스폰 정박기·훈연기·용광로)
    if id >= crate::flat::EXT_FIRST && crate::flat::on() {
        return crate::flat::redstone::has_analog(id);
    }
    // ---- mods v5 3단계 ---- 정의 comparator
    if id >= crate::v5::block::BLOCK_FIRST {
        return crate::v5::logic::comparator_source(id);
    }
    matches!(id, 23 | 28 | 54 | 61 | 62 | 84 | 92 | 117 | 118 | 120 | 137 | 146 | 154 | 158 | 210 | 211)
}

/// afh.l getComparatorInputOverride
pub fn override_value(srv: &Server, x: i32, y: i32, z: i32) -> i32 {
    let id = state_at(srv, x, y, z) >> 4;
    // ---- bug1165 ----
    if id >= crate::flat::EXT_FIRST && crate::flat::on() {
        return crate::flat::redstone::analog(srv, x, y, z);
    }
    match id {
        // afw BlockCommandBlock: SuccessCount
        137 | 210 | 211 => crate::commandblock::comparator(srv, x, y, z),
        // afp BlockCake: (7 - 한 입 수) × 2
        92 => (7 - (state_at(srv, x, y, z) & 15) as i32) * 2,
        // ahq BlockJukebox: 레코드 아이템 번호 - 2256 + 1
        84 => match crate::clickable::jukebox_record(srv, x, y, z) {
            Some(r) => r.id as i32 + 1 - 2256,
            None => 0,
        },
        // afr.l BlockCauldron: 물 높이
        118 => (state_at(srv, x, y, z) & 3) as i32,
        // ago.l BlockEndPortalFrame: 눈이 있으면 15
        120 => {
            if state_at(srv, x, y, z) & 4 != 0 {
                15
            } else {
                0
            }
        }
        // agc.l BlockDetectorRail: 명령 블록 수레 SuccessCount · 상자/호퍼 수레 채움
        28 => crate::minecart::detector_comparator(srv, x, y, z),
        // 상자·화로·디스펜서·드로퍼·호퍼·양조대 (xi.a container fullness)
        54 | 146 | 61 | 62 | 23 | 158 | 117 | 154 => container_signal(srv, x, y, z),
        // ---- mods v5 3단계 ---- 모드가 comparator_out 으로 적은 값
        n if crate::v5::logic::comparator_source(n) => crate::v5::logic::comparator_value(srv, x, y, z),
        _ => 0,
    }
}

/// xi.a(akw) / xi.b(og) calcRedstoneFromInventory: floor(합계×14) + (하나라도 있으면 1)
pub(crate) fn container_signal(srv: &Server, x: i32, y: i32, z: i32) -> i32 {
    let p = (x, y, z);
    let Some(kind) = crate::container::tiles::kind(p) else { return 0 };
    if kind == TKind::Chest {
        // 큰 상자는 두 타일 합쳐 54칸 (afs.f)
        let parts = crate::container::chest_parts(srv, p).unwrap_or_else(|| vec![p]);
        let mut total = 0.0f32;
        let mut n = 0;
        let mut slots = 0;
        for q in parts {
            for i in 0..kind.size() {
                slots += 1;
                if let Some(it) = tiles::get(q, i) {
                    total += it.count as f32 / it.max_stack().min(64) as f32;
                    n += 1;
                }
            }
        }
        if slots == 0 {
            return 0;
        }
        return (total / slots as f32 * 14.0).floor() as i32 + if n > 0 { 1 } else { 0 };
    }
    let mut total = 0.0f32;
    let mut n = 0;
    for i in 0..kind.size() {
        if let Some(it) = tiles::get(p, i) {
            total += it.count as f32 / it.max_stack().min(64) as f32;
            n += 1;
        }
    }
    (total / kind.size() as f32 * 14.0).floor() as i32 + if n > 0 { 1 } else { 0 }
}
