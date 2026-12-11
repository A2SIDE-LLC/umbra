//! [예제 · 판 5 · 보통] 방향 있는 반 칸·램프 등 정적 블록 두 개. 전체 표: mods-examples/README.md
//!
//! v5 2단계 예제 — 정적 블록 두 개 (docs/lanes/mods-v5.md §7 2단계·§11).
//! - `blocks_basic:ledge` — 방향 있는 반 칸 + 등받이 (상태 8 = 수평 방향 4 × 위/아래 반쪽, 비정형 충돌 상자 둘).
//!   놓을 때 보는 방향·누른 자리로 상태가 정해지고(`facing4_half`), 상태마다 ModelFileV1 모양.
//! - `blocks_basic:moon_lamp` — 빛 15 를 내는 꽉 찬 칸 (텍스처 한 장을 여섯 면에).
//! - `blocks_basic:panel3` — 면 셋을 가로로 이은 48×16 그림판 bbmodel (옆 · 위 · 아래). 정사각이 아닌 그림도 면마다 픽셀 그대로 그려지는지 보는 시험 블록.
//! 같은 wasm 이 클라·isrv 에서 돌고, 정의 JSON 바이트가 등록 해시에 들어간다.
#![no_std]

mod defs;

use mc189_mod_sdk::{block, mc189_mod_v5, mc189_res, reg};

mc189_res!(
    "ledge.png" => include_bytes!("ledge.png"),
    "lamp.png" => include_bytes!("lamp.png"),
    "panel3.png" => include_bytes!("panel3.png"),
    "panel3.bbmodel" => include_bytes!("panel3.bbmodel"),
    "ledge_0.json" => include_bytes!("ledge_0.json"),
    "ledge_1.json" => include_bytes!("ledge_1.json"),
    "ledge_2.json" => include_bytes!("ledge_2.json"),
    "ledge_3.json" => include_bytes!("ledge_3.json"),
    "ledge_4.json" => include_bytes!("ledge_4.json"),
    "ledge_5.json" => include_bytes!("ledge_5.json"),
    "ledge_6.json" => include_bytes!("ledge_6.json"),
    "ledge_7.json" => include_bytes!("ledge_7.json"),
);

const MODELS: [&str; 8] = ["ledge_0.json", "ledge_1.json", "ledge_2.json", "ledge_3.json", "ledge_4.json", "ledge_5.json", "ledge_6.json", "ledge_7.json"];

fn common() {
    // 양쪽에서 같은 순서로 (조건 없이)
    reg::block_def(defs::LEDGE);
    reg::block_def(defs::LAMP);
    reg::block_def(defs::PANEL3);
}

fn client() {
    for (m, name) in MODELS.iter().enumerate() {
        block::model("ledge", Some(m as u8), name, "ledge.png");
    }
    block::model("moon_lamp", None, "", "lamp.png");
    block::model("panel3", None, "panel3.bbmodel", "panel3.png");
}

mc189_mod_v5!(
    id = "blocks_basic",
    name = "정적 블록 (v5 예제)",
    version = "1.0.0",
    description = "v5 2단계: 방향 있는 반 칸 블록과 빛나는 블록",
    authors = ["shino"],
    // ---- mods v6 정책 ---- 쓰는 그룹 선언 (mc = base, mc_reg·mc_block = content)
    groups = ["base", "content"],
    common = common,
    client = client,
);
