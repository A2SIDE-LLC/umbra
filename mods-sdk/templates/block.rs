//! __MOD_NAME__ — 블록 모드 틀 (`mc189 mod new --template block`). 같은 wasm 이 클라와 서버(싱글 내장 서버 포함)에서 돈다.
//! 블록은 [`CONTENT`] 표에 **한 번만** 적는다 — 등록(양쪽)·모양(클라)·훅 번호가 같이 나온다.
#![no_std]
use mc189_mod_sdk::prelude::*;
use mc189_mod_sdk::srvblock::{ev, Hook};

/// 정의 칸은 docs/sdk/guides/blocks.md (name 은 표의 이름이 들어간다)
const CONTENT: Content = Content::new().blocks(&[
    Block::new("glow_block", r#"{"light":15,"hardness":0.5,"sound":"glass","hooks":["use"]}"#).cube("glow.png"),
]);
const GLOW: u32 = CONTENT.block("glow_block");

/// 서버 훅 — 우클릭하면 소리
fn on_block(h: &Hook) -> i32 {
    if h.blk == GLOW && h.ev == ev::USE {
        srvblock::sound(h.x as f32 + 0.5, h.y as f32 + 0.5, h.z as f32 + 0.5, "note.pling", 1.0, 1.4);
        return 1;
    }
    0
}

// content 가 있으면 판은 5 (클라+서버). 클라 HUD 도 넣고 싶으면 `main: 타입` 을 더한다
veil_mod! {
    id: "__MOD_ID__",
    name: "__MOD_NAME__",
    version: "0.1.0",
    description: "__MOD_NAME__",
    authors: ["__AUTHOR__"],
    groups: ["base", "content", "server"],
    res: ["glow.png" => include_bytes!("../assets/glow.png")],
    content: CONTENT,
    block_hook: on_block,
}
