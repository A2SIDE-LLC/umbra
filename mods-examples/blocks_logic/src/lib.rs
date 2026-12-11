//! [예제 · 판 5 · 어려움] 레드스톤 램프·타일 엔티티 블록 동작. 전체 표: mods-examples/README.md
//!
//! v5 3단계 예제 — 블록 동작·타일 엔티티·레드스톤 (docs/lanes/mods-v5.md §7 3단계·§12).
//! - `lamp`/`lamp_lit`: 레드스톤을 받으면 켜지는 램프. 정품 레드스톤 램프(ajr BlockRedstoneLight)와 같은 규칙 —
//!   켜기는 바로, 끄기는 예약 틱 4 뒤 (그 사이 전원이 돌아오면 안 꺼짐), 바꿀 때 setBlockState(…, 2).
//! - `dial`: 우클릭할 때마다 상태 0→1→2→3→0, 상태 × 5 의 약전력을 모든 면으로 (정품 피스톤·가루가 읽는다).
//! - `counter`: 타일 엔티티에 숫자를 저장하고 예약 틱 20 마다 하나씩 센다. 비교기 값 = 숫자 % 16, 우클릭 = 0 으로.
//!   클라에는 숫자를 `te_sync` 로 보낸다 (`client_te` 가 받는다).
//! - `breaker`: 기계 하나 — 정품 디스펜서(agg)처럼 전원이 올라오면 triggered 를 세우고 예약 틱 4 뒤 앞 칸 블록을 부순다(떨굼).
#![no_std]

use mc189_mod_sdk::srvblock::{self as sb, ev, face, Hook};
use mc189_mod_sdk::{block, mc189_mod_v5, mc189_res, reg};

mc189_res!(
    "lamp_off.png" => include_bytes!("lamp_off.png"),
    "lamp_on.png" => include_bytes!("lamp_on.png"),
    "dial_0.png" => include_bytes!("dial_0.png"),
    "dial_1.png" => include_bytes!("dial_1.png"),
    "dial_2.png" => include_bytes!("dial_2.png"),
    "dial_3.png" => include_bytes!("dial_3.png"),
    "counter.png" => include_bytes!("counter.png"),
    "breaker.png" => include_bytes!("breaker.png"),
);

pub const LAMP: &str = "{\"name\":\"lamp\",\"hardness\":0.3,\"tool\":\"none\",\"sound\":\"glass\",\"hooks\":[\"added\",\"neighbor\"],\"fallback\":\"minecraft:redstone_lamp\"}";
pub const LAMP_LIT: &str = "{\"name\":\"lamp_lit\",\"light\":15,\"hardness\":0.3,\"tool\":\"none\",\"sound\":\"glass\",\"hooks\":[\"added\",\"neighbor\",\"scheduled_tick\"],\"drops\":[{\"item\":\"blocks_logic:lamp\"}],\"fallback\":\"minecraft:lit_redstone_lamp\"}";
pub const DIAL: &str = "{\"name\":\"dial\",\"states\":4,\"hardness\":0.5,\"tool\":\"none\",\"sound\":\"wood\",\"hooks\":[\"added\",\"use\"],\"power_source\":true,\"fallback\":\"minecraft:planks\"}";
pub const COUNTER: &str = "{\"name\":\"counter\",\"hardness\":1.0,\"tool\":\"pickaxe\",\"sound\":\"metal\",\"hooks\":[\"added\",\"scheduled_tick\",\"use\"],\"comparator\":true,\"tile\":true,\"fallback\":\"minecraft:iron_block\"}";
pub const BREAKER: &str = "{\"name\":\"breaker\",\"states\":8,\"hardness\":3.5,\"tool\":\"pickaxe\",\"sound\":\"stone\",\"place\":\"facing4\",\"hooks\":[\"neighbor\",\"scheduled_tick\"],\"fallback\":\"minecraft:dispenser\"}";

// 등록 순번 (common 이 이 순서로 부른다)
const B_LAMP: u32 = 0;
const B_LAMP_LIT: u32 = 1;
const B_DIAL: u32 = 2;
const B_COUNTER: u32 = 3;
const B_BREAKER: u32 = 4;

fn common() {
    reg::block_def(LAMP);
    reg::block_def(LAMP_LIT);
    reg::block_def(DIAL);
    reg::block_def(COUNTER);
    reg::block_def(BREAKER);
}

fn client() {
    block::model("lamp", None, "", "lamp_off.png");
    block::model("lamp_lit", None, "", "lamp_on.png");
    block::model("dial", Some(0), "", "dial_0.png");
    block::model("dial", Some(1), "", "dial_1.png");
    block::model("dial", Some(2), "", "dial_2.png");
    block::model("dial", Some(3), "", "dial_3.png");
    block::model("counter", None, "", "counter.png");
    block::model("breaker", None, "", "breaker.png");
}

fn state(name: &str, meta: u8) -> Option<u16> {
    sb::num(name).map(|n| n << 4 | meta as u16)
}

// ---- 램프 (ajr): isOn = lamp_lit ----
fn lamp(h: &Hook, on: bool) {
    let powered = sb::powered(h.x, h.y, h.z);
    match h.ev {
        // ajr.c onBlockAdded
        ev::ADDED => {
            if on && !powered {
                if let Some(s) = state("lamp", 0) {
                    sb::set_quiet(h.x, h.y, h.z, s);
                }
            } else if !on && powered {
                if let Some(s) = state("lamp_lit", 0) {
                    sb::set_quiet(h.x, h.y, h.z, s);
                }
            }
        }
        // ajr.a onNeighborBlockChange: 끄기는 4틱 뒤, 켜기는 바로
        ev::NEIGHBOR => {
            if on && !powered {
                sb::schedule(h.x, h.y, h.z, 4, 0);
            } else if !on && powered {
                if let Some(s) = state("lamp_lit", 0) {
                    sb::set_quiet(h.x, h.y, h.z, s);
                }
            }
        }
        // ajr.b updateTick
        ev::SCHEDULED_TICK => {
            if on && !powered {
                if let Some(s) = state("lamp", 0) {
                    sb::set_quiet(h.x, h.y, h.z, s);
                }
            }
        }
        _ => {}
    }
}

// ---- 다이얼: 우클릭으로 상태가 돈다, 상태×5 약전력 ----
fn dial(h: &Hook) -> i32 {
    match h.ev {
        ev::ADDED => {
            sb::power_out(h.x, h.y, h.z, h.meta * 5, 0, face::ALL);
            0
        }
        ev::USE => {
            let m = (h.meta + 1) & 3;
            if let Some(s) = state("dial", m) {
                sb::set(h.x, h.y, h.z, s);
                sb::power_out(h.x, h.y, h.z, m * 5, 0, face::ALL);
                // 정품 레버 소리 (ahu: random.click 0.3, 켬 0.6 / 끔 0.5)
                sb::sound(h.x as f32 + 0.5, h.y as f32 + 0.5, h.z as f32 + 0.5, "random.click", 0.3, if m == 0 { 0.5 } else { 0.6 });
            }
            1
        }
        _ => 0,
    }
}

// ---- 카운터: 타일 엔티티 u32 LE ----
fn count_get(h: &Hook) -> u32 {
    let mut b = [0u8; 4];
    match sb::te_get(h.x, h.y, h.z, &mut b) {
        Some(4) => u32::from_le_bytes(b),
        _ => 0,
    }
}

fn count_put(h: &Hook, n: u32) {
    let b = n.to_le_bytes();
    sb::te_set(h.x, h.y, h.z, &b);
    sb::comparator_out(h.x, h.y, h.z, (n % 16) as u8);
    sb::te_sync(h.x, h.y, h.z, &b);
}

fn counter(h: &Hook) -> i32 {
    match h.ev {
        ev::ADDED => {
            count_put(h, 0);
            sb::schedule(h.x, h.y, h.z, 20, 0);
            0
        }
        ev::SCHEDULED_TICK => {
            let n = count_get(h).wrapping_add(1);
            count_put(h, n);
            sb::schedule(h.x, h.y, h.z, 20, 0);
            0
        }
        ev::USE => {
            count_put(h, 0);
            sb::sound(h.x as f32 + 0.5, h.y as f32 + 0.5, h.z as f32 + 0.5, "random.click", 0.3, 0.5);
            1
        }
        _ => 0,
    }
}

// ---- 깨는 기계 (agg 디스펜서의 신호 규칙): meta = 수평 방향(0 남 1 서 2 북 3 동 = 보는 쪽) | triggered(4) ----
fn breaker(h: &Hook) {
    // 앞 = 놓은 사람을 향한 쪽 (디스펜서처럼 보는 방향의 반대)
    let front = match h.meta & 3 {
        0 => face::NORTH,
        1 => face::EAST,
        2 => face::SOUTH,
        _ => face::WEST,
    };
    let triggered = h.meta & 4 != 0;
    match h.ev {
        // agg.a onNeighborBlockChange: isBlockPowered(pos) || isBlockPowered(pos.up())
        ev::NEIGHBOR => {
            let p = sb::powered(h.x, h.y, h.z) || sb::powered(h.x, h.y + 1, h.z);
            if p && !triggered {
                sb::schedule(h.x, h.y, h.z, 4, 0);
                if let Some(s) = state("breaker", h.meta | 4) {
                    sb::set_quiet(h.x, h.y, h.z, s);
                }
            } else if !p && triggered {
                if let Some(s) = state("breaker", h.meta & 3) {
                    sb::set_quiet(h.x, h.y, h.z, s);
                }
            }
        }
        ev::SCHEDULED_TICK => {
            let (dx, dy, dz) = face::OFF[front as usize];
            let (fx, fy, fz) = (h.x + dx, h.y + dy, h.z + dz);
            if sb::get(fx, fy, fz).is_some_and(|s| s >> 4 != 0) {
                sb::break_block(fx, fy, fz, true);
            }
        }
        _ => {}
    }
}

fn hook(h: &Hook) -> i32 {
    match h.blk {
        B_LAMP => {
            lamp(h, false);
            0
        }
        B_LAMP_LIT => {
            lamp(h, true);
            0
        }
        B_DIAL => dial(h),
        B_COUNTER => counter(h),
        B_BREAKER => {
            breaker(h);
            0
        }
        _ => 0,
    }
}

/// 클라: 카운터 숫자 (그리기는 아직 없음 — 받은 값만 둔다)
static mut LAST_COUNT: u32 = 0;

fn client_te(blk: u32, _x: i32, _y: i32, _z: i32, data: &[u8]) {
    if blk == B_COUNTER && data.len() == 4 {
        unsafe { LAST_COUNT = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) };
    }
}

mc189_mod_v5!(
    id = "blocks_logic",
    name = "동작하는 블록 (v5 예제)",
    version = "1.0.0",
    description = "v5 3단계: 레드스톤 램프·다이얼·카운터(타일 엔티티)·깨는 기계",
    authors = ["shino"],
    common = common,
    client = client,
    block_hook = hook,
    client_te = client_te,
);
