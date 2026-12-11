//! __MOD_NAME__ — 아이템 모드 틀 (`mc189 mod new --template item`). 같은 wasm 이 클라와 서버에서 돈다.
//! 아이템·조합법은 [`CONTENT`] 표에 한 번만 — 등록(양쪽)·그림(클라)·훅 번호가 같이 나온다.
#![no_std]
use mc189_mod_sdk::prelude::*;
use mc189_mod_sdk::srvitem::{ev, Hook};

/// 정의 칸·조합법 칸은 docs/sdk/guides/items.md
const CONTENT: Content = Content::new()
    .items(&[Item::new("charm", r#"{"display":"부적","stack":16,"hooks":["use"],"lore":["우클릭하면 반짝인다"]}"#).texture("charm.png")])
    .recipes(&[r#"{"type":"shapeless","ingredients":["minecraft:paper","minecraft:glowstone_dust"],"result":{"item":"__MOD_ID__:charm","count":2}}"#]);
const CHARM: u32 = CONTENT.item("charm");

/// 서버 훅 — 허공 우클릭: 둘레에 입자 (EnumParticleTypes 10 = magicCrit)
fn on_item(h: &Hook) -> i32 {
    if h.item == CHARM && h.ev == ev::USE {
        if let Some((_, x, y, z)) = srvblock::entity(h.eid) {
            srvblock::particle(10, x as f32, y as f32 + 1.0, z as f32, 0.4, 0.6, 0.4, 0.1, 16);
        }
    }
    0
}

veil_mod! {
    id: "__MOD_ID__",
    name: "__MOD_NAME__",
    version: "0.1.0",
    description: "__MOD_NAME__",
    authors: ["__AUTHOR__"],
    groups: ["base", "content", "server"],
    res: ["charm.png" => include_bytes!("../assets/charm.png")],
    content: CONTENT,
    item_hook: on_item,
}
