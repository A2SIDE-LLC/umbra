//! [예제 · 판 5 · 어려움] 달빛 화로 (칸 있는 블록 창·저장소). 전체 표: mods-examples/README.md
//!
//! v6 컨테이너 예제 — 달빛 화로 (docs/lanes/mods-v6-container.md).
//!
//! 정품 화로(alh TileEntityFurnace.update / canSmelt / smeltItem)를 모드 쪽에서 그대로 옮긴 기계. 다른 점은 하나 —
//! **굽는 시간이 100 틱**(정품 200, alh.a(zx) getCookTime). 칸·면·쉬프트 클릭·호퍼는 정의 JSON 의 규칙으로 호스트가 정품처럼 처리한다:
//! - 칸 0 입력(구울 것) · 1 연료 · 2 결과(넣기 안 됨). 위 면 → 0, 아래 면 → 2·1, 옆 면 → 1 (정품 alh 의 getSlotsForFace).
//! - 진행값 4 개 = 정품 화로 getField 순서 (0 남은 불 · 1 그 연료 총 시간 · 2 굽는 중 · 3 굽기 총 시간) — 화살표·불꽃 막대.
//! - 비교기 = 정품 calcRedstoneFromInventory. 부수면 내용물을 떨군다.
//! - 상태: meta 1 = 타는 중 (정품은 블록을 lit_furnace 로 바꾸지만, v5 는 같은 블록 meta 로 — 블록이 바뀌면 내용물이 떨어지므로).
//! - 서버 상태(불·굽기)는 타일 엔티티 바이트(te_set)에 저장 — 다시 열어도 이어진다. `mc_store` 에 세계 전체 구운 개수를 센다.
#![no_std]

use mc189_mod_sdk::container::{self as ct, ev, Hook};
use mc189_mod_sdk::srvblock as sb;
use mc189_mod_sdk::{block, mc189_mod_v5, mc189_res, reg, store};

mc189_res!(
    "moon_furnace.png" => include_bytes!("moon_furnace.png"),
    "moon_furnace_lit.png" => include_bytes!("moon_furnace_lit.png"),
    "moon_furnace_gui.png" => include_bytes!("moon_furnace_gui.png"),
);

pub const DEF: &str = concat!(
    "{\"name\":\"moon_furnace\",\"states\":2,\"hardness\":3.5,\"tool\":\"pickaxe\",\"sound\":\"stone\",\"tile\":true,\"fallback\":\"minecraft:furnace\",",
    "\"inventory\":{\"slots\":3,\"title\":\"달빛 화로\",",
    "\"rules\":[{\"accept\":\"smeltable\"},{\"accept\":\"fuel\",\"extract\":false},{\"accept\":\"none\"}],",
    "\"faces\":{\"up\":[0],\"down\":[2,1],\"side\":[1]},",
    "\"props\":4,\"hooks\":[\"tick\",\"changed\"],\"comparator\":true,",
    "\"gui\":{\"width\":176,\"height\":166,\"background\":\"moon_furnace_gui.png\",\"slots\":[[56,17],[56,53],[116,35]],",
    "\"bars\":[{\"prop\":2,\"max_prop\":3,\"x\":79,\"y\":34,\"w\":24,\"h\":17,\"dir\":\"right\",\"u\":176,\"v\":14},",
    "{\"prop\":0,\"max_prop\":1,\"x\":56,\"y\":36,\"w\":14,\"h\":14,\"dir\":\"up\",\"u\":176,\"v\":0}]}}}"
);

/// 굽는 시간 (정품 200 의 절반)
pub const COOK: i32 = 100;

fn common() {
    reg::block_def(DEF);
}

fn client() {
    block::model("moon_furnace", Some(0), "", "moon_furnace.png");
    block::model("moon_furnace", Some(1), "", "moon_furnace_lit.png");
}

/// 타일 바이트: 불 i32 · 불 총 i32 · 굽기 i32 · 굽기 총 i32 · 지난 입력 id i16 · 손상값 i16
#[derive(Clone, Copy, Default)]
struct St {
    burn: i32,
    burn_total: i32,
    cook: i32,
    cook_total: i32,
    in_id: i16,
    in_dmg: i16,
}

fn load(h: &Hook) -> St {
    let mut b = [0u8; 20];
    if sb::te_get(h.x, h.y, h.z, &mut b) != Some(20) {
        return St { cook_total: COOK, in_id: -1, ..Default::default() };
    }
    let i = |o: usize| i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    St { burn: i(0), burn_total: i(4), cook: i(8), cook_total: i(12), in_id: i16::from_le_bytes([b[16], b[17]]), in_dmg: i16::from_le_bytes([b[18], b[19]]) }
}

fn save(h: &Hook, s: &St) {
    let mut b = [0u8; 20];
    for (o, v) in [(0, s.burn), (4, s.burn_total), (8, s.cook), (12, s.cook_total)] {
        b[o..o + 4].copy_from_slice(&v.to_le_bytes());
    }
    b[16..18].copy_from_slice(&s.in_id.to_le_bytes());
    b[18..20].copy_from_slice(&s.in_dmg.to_le_bytes());
    sb::te_set(h.x, h.y, h.z, &b);
    // 정품 화로 getField 0..3
    for (k, v) in [s.burn, s.burn_total, s.cook, s.cook_total].into_iter().enumerate() {
        ct::prop(h.x, h.y, h.z, k as u8, v.clamp(i16::MIN as i32, i16::MAX as i32) as i16);
    }
}

/// alh.o canSmelt
fn can_smelt(h: &Hook) -> bool {
    let Some(input) = ct::get(h.x, h.y, h.z, 0) else { return false };
    let Some(res) = ct::smelt(input.id, input.damage) else { return false };
    match ct::get(h.x, h.y, h.z, 2) {
        None => true,
        Some(out) if out.id != res.id || out.damage != res.damage || out.tagged => false,
        Some(out) => {
            let out_max = ct::max_stack(out.id).unwrap_or(64);
            let res_max = ct::max_stack(res.id).unwrap_or(64);
            if (out.count as i32) < 64 && (out.count as i32) < out_max { true } else { (out.count as i32) < res_max }
        }
    }
}

/// alh.n smeltItem: 결과 칸에 하나(정품은 결과 개수가 아니라 +1), 입력 하나 줄임. 입력이 다 떨어졌으면 true
fn smelt_item(h: &Hook) -> bool {
    if !can_smelt(h) {
        return false;
    }
    let input = ct::get(h.x, h.y, h.z, 0).unwrap();
    let res = ct::smelt(input.id, input.damage).unwrap();
    match ct::get(h.x, h.y, h.z, 2) {
        None => {
            ct::set(h.x, h.y, h.z, 2, Some((res.id, res.count, res.damage)));
        }
        Some(out) => {
            ct::set(h.x, h.y, h.z, 2, Some((out.id, out.count + 1, out.damage)));
        }
    }
    let left = input.count - 1;
    ct::set(h.x, h.y, h.z, 0, (left > 0).then_some((input.id, left, input.damage)));
    // 세계 전체 구운 개수 (mc_store — 세계와 같이 저장)
    let n = store::get(b"smelted").and_then(|v| v.get(..8).map(|b| u64::from_le_bytes(b.try_into().unwrap()))).unwrap_or(0) + 1;
    let _ = store::set(b"smelted", &n.to_le_bytes());
    left == 0
}

/// alh.c update (ITickable)
fn tick(h: &Hook) {
    let mut s = load(h);
    let was = s.burn > 0;
    let mut dirty = false;
    if s.burn > 0 {
        s.burn -= 1;
    }
    let fuel = ct::get(h.x, h.y, h.z, 1);
    let input = ct::get(h.x, h.y, h.z, 0);
    if s.burn > 0 || (fuel.is_some() && input.is_some()) {
        if s.burn <= 0 && can_smelt(h) {
            let t = fuel.map(|f| ct::fuel(f.id, f.damage)).unwrap_or(0);
            s.burn = t;
            s.burn_total = t;
            if s.burn > 0 {
                dirty = true;
                if let Some(f) = fuel {
                    let left = f.count - 1;
                    // 다 쓰면 zw.q getContainerItem — 용암 양동이(327) → 빈 양동이(325)
                    let next = if left > 0 { Some((f.id, left, f.damage)) } else if f.id == 327 { Some((325, 1, 0)) } else { None };
                    ct::set(h.x, h.y, h.z, 1, next);
                }
            }
        }
        if s.burn > 0 && can_smelt(h) {
            s.cook += 1;
            if s.cook == s.cook_total {
                s.cook = 0;
                s.cook_total = COOK;
                // 정품은 h[0] 을 null 로 바로 바꿔 setInventorySlotContents 를 안 거친다 — 다음에 넣는 것은 「빈칸에 새로」라 굽기를 처음으로
                if smelt_item(h) {
                    s.in_id = -1;
                }
                dirty = true;
            }
        } else {
            s.cook = 0;
        }
    } else if s.burn <= 0 && s.cook > 0 {
        s.cook = (s.cook - 2).clamp(0, s.cook_total);
    }
    if was != (s.burn > 0) {
        dirty = true;
        // ahb.a(boolean) setState — 같은 블록 meta 로 (set_quiet: 클라에만, 이웃 알림 없음)
        if let Some(n) = sb::num("moon_furnace") {
            sb::set_quiet(h.x, h.y, h.z, n << 4 | (s.burn > 0) as u16);
        }
    }
    let _ = dirty; // 정품 markDirty: 비교기·저장은 호스트가 칸 바뀜으로 한다
    save(h, &s);
}

/// 입력 칸이 다른 것으로 바뀌면 굽기를 처음으로 (정품 alh.a(int, zx) setInventorySlotContents 의 칸 0 갈래: 같은 아이템·태그가 아니면).
/// 꺼내서 빈 경우는 정품 decrStackSize 라 처음으로 안 돌림 — 다음 틱 canSmelt 가 거짓이라 굽기가 0(불 있음)·−2씩(불 없음)
fn changed(h: &Hook) {
    if h.a != 0 {
        return;
    }
    let mut s = load(h);
    let now = ct::get(h.x, h.y, h.z, 0).map(|i| (i.id as i16, i.damage as i16)).unwrap_or((-1, 0));
    if now != (s.in_id, s.in_dmg) {
        s.in_id = now.0;
        s.in_dmg = now.1;
        if now.0 >= 0 {
            s.cook_total = COOK;
            s.cook = 0;
        }
        save(h, &s);
    }
}

fn hook(h: &Hook) -> i32 {
    match h.ev {
        ev::TICK => tick(h),
        ev::CHANGED => changed(h),
        _ => {}
    }
    0
}

mc189_mod_v5!(
    id = "moon_furnace",
    name = "달빛 화로 (v6 예제)",
    version = "1.0.0",
    description = "v6 컨테이너: 정품 화로 규칙을 옮긴 기계 — 연료·입력·결과 칸, 진행 화살표, 호퍼, 저장",
    authors = ["shino"],
    // ---- mods v6 정책 ---- 쓰는 그룹 (mc = base, mc_reg·mc_block = content, mc_srv_block = server, mc_container, mc_store)
    groups = ["base", "content", "server", "container", "store"],
    common = common,
    client = client,
    container_hook = hook,
);
