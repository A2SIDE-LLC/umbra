//! __MOD_NAME__ — 블록 모드 틀 (`mc189 mod new --template block`). 같은 wasm 이 클라와 서버(싱글 내장 서버 포함)에서 돈다.
//! 블록은 [`CONTENT`] 표에 **한 번만** 적는다 — 등록(양쪽)·모양(클라)·훅 번호가 같이 나온다.
#![no_std]
extern crate alloc;

use mc189_mod_sdk::decl::{Block, Content};
use mc189_mod_sdk::srvblock::{self, ev, Hook};
use mc189_mod_sdk::{mc189_content, mc189_mod_v5, mc189_res};

mc189_res!("glow.png" => include_bytes!("../assets/glow.png"));

/// 정의 칸은 docs/lanes/mods-v5.md §11·§12 (name 은 표의 이름이 들어간다)
const CONTENT: Content = Content::new().blocks(&[
    Block::new("glow_block", r#"{"light":15,"hardness":0.5,"sound":"glass","hooks":["use"]}"#).cube("glow.png"),
]);
mc189_content!(CONTENT);
const GLOW: u32 = CONTENT.block("glow_block");

fn common() {
    CONTENT.common();
}

fn client() {
    CONTENT.client();
}

/// 서버 훅 — 우클릭하면 소리
fn on_block(h: &Hook) -> i32 {
    if h.blk == GLOW && h.ev == ev::USE {
        srvblock::sound(h.x as f32 + 0.5, h.y as f32 + 0.5, h.z as f32 + 0.5, "note.pling", 1.0, 1.4);
        return 1;
    }
    0
}

mc189_mod_v5!(id = "__MOD_ID__", name = "__MOD_NAME__", version = "0.1.0", description = "__MOD_NAME__", authors = ["__AUTHOR__"],
    groups = ["base", "content", "server"], common = common, client = client, block_hook = on_block);
