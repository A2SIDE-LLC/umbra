//! [예제 · 판 5 · 보통] 새 도구·음식·조합법·화로 조합. 전체 표: mods-examples/README.md
//!
//! v5 4단계 예제 — 새 도구·새 음식 (docs/lanes/mods-v5.md §7 4단계·§13).
//! - `items_basic:moon_shard` — 재료 (화로: 발광석 가루 → 달 조각, 경험치 0.7).
//! - `items_basic:moon_pickaxe` — 곡괭이 (등급 2 = 철과 같은 캐기, 힘 7, 공격 +2, 내구도 300). 조합: 달 조각 3 + 막대기 2 (정품 곡괭이 모양).
//!   서버 훅: 조약돌에 우클릭하면 석재 벽돌로 깎고 1 닳음(use_on_block) · 때리면 맞은 자리에 마법 치명 입자(hit_entity) ·
//!   허공 우클릭은 딸랑 소리(use).
//! - `items_basic:moon_bun` — 음식 (회복 5, 포만감 배율 0.6). 조합: 빵 + 달 조각 (모양 없음).
//! 같은 wasm 이 클라·isrv 에서 돌고, 정의·조합법 JSON 바이트가 등록 해시에 들어간다. 텍스처 16×16 은 python 으로 직접 찍음.
#![no_std]

use mc189_mod_sdk::srvitem::{ev, Hook};
use mc189_mod_sdk::decl::{Content, Item};
use mc189_mod_sdk::{mc189_content, mc189_mod_v5, mc189_res, srvblock, srvitem};

mc189_res!(
    "moon_shard.png" => include_bytes!("moon_shard.png"),
    "moon_pickaxe.png" => include_bytes!("moon_pickaxe.png"),
    "moon_bun.png" => include_bytes!("moon_bun.png"),
);

const SHARD: &str = r#"{"name":"moon_shard","display":"달 조각","lore":["밤하늘에서 떨어진 조각"]}"#;
const PICK: &str = r#"{"name":"moon_pickaxe","display":"달 곡괭이","tool":{"kind":"pickaxe","level":2,"speed":7.0,"damage":2.0},"durability":300,"hooks":["use","hit_entity","use_on_block"],"lore":["조약돌을 우클릭하면 석재 벽돌로 깎는다"]}"#;
const BUN: &str = r#"{"name":"moon_bun","display":"달빵","food":{"heal":5,"saturation":0.6}}"#;

const R_PICK: &str = r#"{"type":"shaped","pattern":["SSS"," T "," T "],"key":{"S":"items_basic:moon_shard","T":"minecraft:stick"},"result":{"item":"items_basic:moon_pickaxe"}}"#;
const R_BUN: &str = r#"{"type":"shapeless","ingredients":["minecraft:bread","items_basic:moon_shard"],"result":{"item":"items_basic:moon_bun","count":1}}"#;
const R_SHARD: &str = r#"{"type":"smelting","input":"minecraft:glowstone_dust","result":"items_basic:moon_shard","xp":0.7}"#;

// ---- sdkdx ---- 아이템은 표에 한 번만 (decl): 등록(양쪽)·그림(클라)·훅 번호가 여기서 같이 나온다.
// 예전 손 등록(reg::item_def ×3 → reg::recipe ×3, item::model ×3)과 같은 순서·같은 JSON 이라 등록 해시도 같다.
const CONTENT: Content = Content::new()
    .items(&[
        Item::new("moon_shard", SHARD).texture("moon_shard.png"),
        Item::new("moon_pickaxe", PICK).texture("moon_pickaxe.png"),
        Item::new("moon_bun", BUN).texture("moon_bun.png"),
    ])
    .recipes(&[R_PICK, R_BUN, R_SHARD]);
mc189_content!(CONTENT);
/// 훅이 받는 번호 (표에 없는 이름이면 컴파일이 멈춘다)
const MOON_PICKAXE: u32 = CONTENT.item("moon_pickaxe");

fn common() {
    CONTENT.common();
}

fn client() {
    CONTENT.client();
}

/// 정품 블록 번호
const COBBLESTONE: u16 = 4;
const STONEBRICK: u16 = 98;
/// EnumParticleTypes 10 = magicCrit
const MAGIC_CRIT: i32 = 10;

fn item_hook(h: &Hook) -> i32 {
    if h.item != MOON_PICKAXE {
        return 0;
    }
    match h.ev {
        ev::USE_ON_BLOCK => {
            if srvblock::get(h.x, h.y, h.z).map(|s| s >> 4) != Some(COBBLESTONE) {
                return 0;
            }
            srvblock::set(h.x, h.y, h.z, STONEBRICK << 4);
            srvblock::sound(h.x as f32 + 0.5, h.y as f32 + 0.5, h.z as f32 + 0.5, "dig.stone", 1.0, 0.8);
            srvitem::damage_held(h.eid, 1);
            1
        }
        ev::HIT_ENTITY => {
            if let Some((_, x, y, z)) = srvblock::entity(h.c) {
                srvblock::particle(MAGIC_CRIT, x as f32, y as f32 + 1.0, z as f32, 0.3, 0.5, 0.3, 0.2, 12);
            }
            0
        }
        ev::USE => {
            if let Some((_, x, y, z)) = srvblock::entity(h.eid) {
                srvblock::sound(x as f32, y as f32, z as f32, "note.pling", 0.6, 1.6);
            }
            0
        }
        _ => 0,
    }
}

mc189_mod_v5!(
    id = "items_basic",
    name = "새 도구·음식 (v5 예제)",
    version = "1.0.0",
    description = "v5 4단계: 달 곡괭이와 달빵, 조합법·화로",
    authors = ["shino"],
    common = common,
    client = client,
    item_hook = item_hook,
);
