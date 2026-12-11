//! [예제 · 판 5 · 보통] 에너지 저장 블록 (p4). 전체 표: mods-examples/README.md
//!
//! 같은 제공자 코드가 서버 타일과 클라 동기화 사본을 조회한다. 용량 1000 EK.
#![no_std]
extern crate alloc;
use alloc::{collections::BTreeMap, format};
use core::cell::UnsafeCell;
use mc189_mod_sdk::{
    hud, mc189_mod_v5,
    p4::{self, EnergyStorage, ItemSlots, Target},
    p4_provider, reg, srvblock as sb, sub, subscribe,
};
struct Mirror(UnsafeCell<BTreeMap<(i32, i32, i32), u64>>);
unsafe impl Sync for Mirror {}
static MIRROR: Mirror = Mirror(UnsafeCell::new(BTreeMap::new()));
struct Battery;
impl EnergyStorage for Battery {
    fn stored(&self, t: Target) -> u64 {
        let p = t.pos;
        if p4::is_server() {
            let mut b = [0; 8];
            if sb::te_get(p.x, p.y, p.z, &mut b) == Some(8) {
                u64::from_le_bytes(b)
            } else {
                0
            }
        } else {
            unsafe {
                (*MIRROR.0.get())
                    .get(&(p.x, p.y, p.z))
                    .copied()
                    .unwrap_or(0)
            }
        }
    }
    fn capacity(&self, _: Target) -> u64 {
        1000
    }
    fn set_energy(&mut self, t: Target, n: u64) -> bool {
        if !p4::is_server() {
            return false;
        }
        let p = t.pos;
        let b = n.to_le_bytes();
        if !sb::te_set(p.x, p.y, p.z, &b) {
            return false;
        }
        sb::te_sync(p.x, p.y, p.z, &b);
        true
    }
}
impl ItemSlots for Battery {}
p4_provider!(Battery);
fn common() {
    reg::block_def(
        r#"{"name":"battery","hardness":2.0,"tile":true,"fallback":"minecraft:gold_block"}"#,
    );
}
fn client() {
    subscribe(sub::HUD);
}
fn client_te(_: u32, x: i32, y: i32, z: i32, b: &[u8]) {
    if let Ok(b) = b.try_into() {
        unsafe {
            (*MIRROR.0.get()).insert((x, y, z), u64::from_le_bytes(b));
        }
    }
}
#[no_mangle]
pub extern "C" fn mc_hud(_: f32, _: u32, _: u32) {
    let line = unsafe {
        (*MIRROR.0.get())
            .iter()
            .next()
            .map(|(p, n)| format!("P4 배터리 {},{},{}: {} / 1000 EK", p.0, p.1, p.2, n))
    };
    if let Some(s) = line {
        hud::text(8.0, 8.0, 0xffd8d8d8, false, &s);
    }
}
mc189_mod_v5!(
    id = "p4_battery",
    name = "P4 배터리",
    version = "1.0.0",
    description = "1000 EK 저장소와 동기화 HUD",
    authors = ["shino"],
    groups = ["base", "content", "server"],
    common = common,
    client = client,
    client_te = client_te
);
