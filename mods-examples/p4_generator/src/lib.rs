//! [예제 · 판 5 · 보통] 에너지 생산 블록 (p4). 전체 표: mods-examples/README.md
//!
//! 1틱마다 10 EK 생산, 동쪽 이웃의 서쪽 면에 동기 offer. 남은 에너지는 타일에 보존.
#![no_std]
use mc189_mod_sdk::{
    mc189_mod_v5,
    p4::{self, Pos, Side},
    reg, srvblock as sb,
};
fn common() {
    reg::block_def(
        r#"{"name":"generator","hardness":2.0,"tile":true,"hooks":["added","scheduled_tick"],"fallback":"minecraft:iron_block"}"#,
    );
}
fn hook(h: &sb::Hook) -> i32 {
    if h.ev == sb::ev::ADDED || h.ev == sb::ev::SCHEDULED_TICK {
        if h.ev == sb::ev::SCHEDULED_TICK {
            let mut b = [0; 8];
            let stored = if sb::te_get(h.x, h.y, h.z, &mut b) == Some(8) {
                u64::from_le_bytes(b)
            } else {
                0
            };
            let available = stored.saturating_add(10);
            let n =
                h.x.checked_add(1)
                    .and_then(|x| {
                        p4::energy::offer(Pos { x, y: h.y, z: h.z }, Side::West, available).ok()
                    })
                    .unwrap_or(0)
                    .min(available);
            sb::te_set(h.x, h.y, h.z, &(available - n).to_le_bytes());
        }
        sb::schedule(h.x, h.y, h.z, 1, 0);
    }
    0
}
mc189_mod_v5!(
    id = "p4_generator",
    name = "P4 발전기",
    version = "1.0.0",
    description = "틱마다 10 EK를 동쪽에 전송",
    authors = ["shino"],
    groups = ["base", "content", "server"],
    common = common,
    block_hook = hook
);
