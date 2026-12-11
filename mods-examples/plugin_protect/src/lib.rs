//! [예제 · 서버 플러그인 · 쉬움] 서버 플러그인: 스폰 둘레 블록 보호. 전체 표: mods-examples/README.md
//!
//! 예시 서버 플러그인 2 — 블록 보호 구역 (docs/lanes/isplug.md §6).
//!
//! - 월드 스폰 둘레 `radius` 칸(설정, 기본 16) 안에서 BLOCK_BREAK·BLOCK_PLACE PRE 를 막는다 (권한 `protect.bypass` 기본 op 이면 통과).
//!   막힌 부수기·놓기는 Umbra 가 정품 거절 길로 되돌린다 — 부수기는 그 칸 S23(+타일 S35), 놓기는 그 칸 S23 + 손 S2F.
//! - 막을 때 액션바에 설정의 `message`.
//! - `/protect` (권한 `protect.info` 기본 true): 중심·반지름·막은 수. `/protect radius <n>` (권한 `protect.admin` 기본 op): 반지름 바꾸고 저장.
#![no_std]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use mc189_mod_sdk::plugin::{self, Command, Sender};
use mc189_mod_sdk::srvevent::{self as se, kind, Event};
use mc189_mod_sdk::{json, mc189_plugin, srvdata as sd};

const DEFAULT_CONFIG: &str = "{\n  \"radius\": 16,\n  \"message\": \"여기는 보호 구역이다\"\n}\n";

static RADIUS: AtomicI32 = AtomicI32::new(16);
static BLOCKED: AtomicU32 = AtomicU32::new(0);

struct Msg(core::cell::RefCell<String>);
unsafe impl Sync for Msg {}
static MESSAGE: Msg = Msg(core::cell::RefCell::new(String::new()));

fn load_config() {
    let text = plugin::config(DEFAULT_CONFIG);
    let j = json::parse(&text).or_else(|| json::parse(DEFAULT_CONFIG)).unwrap();
    RADIUS.store(j.get("radius").and_then(|v| v.as_i32()).unwrap_or(16).clamp(0, 10_000), Ordering::Relaxed);
    *MESSAGE.0.borrow_mut() = j.str_of("message");
}

fn save_config() {
    let msg = MESSAGE.0.borrow();
    let t = format!("{{\n  \"radius\": {},\n  \"message\": {}\n}}\n", RADIUS.load(Ordering::Relaxed), plugin::json_str(&msg));
    plugin::data_write("config.json", t.as_bytes());
}

fn enable() {
    load_config();
    plugin::command(&Command { name: "protect", description: "보호 구역 정보·반지름", usage: "/protect [radius <n>]", aliases: &[], permission: Some("protect.info"), permission_message: None });
    se::subscribe(kind::BLOCK_BREAK, se::PRE, plugin::priority::NORMAL);
    se::subscribe(kind::BLOCK_PLACE, se::PRE, plugin::priority::NORMAL);
}

/// (x, z) 가 월드 스폰 둘레 반지름 안인가
fn inside(x: i32, z: i32) -> bool {
    let Some((sx, _, sz)) = sd::world_spawn() else { return false };
    let r = RADIUS.load(Ordering::Relaxed);
    (x - sx).abs() <= r && (z - sz).abs() <= r
}

fn event(e: &Event) -> bool {
    match e.kind {
        kind::BLOCK_BREAK | kind::BLOCK_PLACE if e.is_pre() => {
            // [eid, x, y, z, …]
            let eid = e.int(0);
            if !inside(e.int(1), e.int(3)) || plugin::has_permission(eid, "protect.bypass") {
                return false;
            }
            BLOCKED.fetch_add(1, Ordering::Relaxed);
            sd::action_bar(eid, &sd::text_json(&MESSAGE.0.borrow()));
            true
        }
        kind::CMD_RUN => {
            command(e);
            false
        }
        _ => false,
    }
}

fn command(e: &Event) {
    let who = Sender::of(e);
    let args = se::args(e);
    match args.first().map(|s| s.as_str()) {
        Some("radius") => {
            if !who.has("protect.admin") {
                who.reply("반지름은 관리자만 바꿀 수 있다");
                return;
            }
            match args.get(1).and_then(|n| n.parse::<i32>().ok()).filter(|n| (0..=10_000).contains(n)) {
                Some(n) => {
                    RADIUS.store(n, Ordering::Relaxed);
                    save_config();
                    who.reply(&format!("보호 반지름 = {n}"));
                }
                None => {
                    who.reply("사용: /protect radius <0..10000>");
                }
            }
        }
        _ => {
            let (sx, sy, sz) = sd::world_spawn().unwrap_or((0, 0, 0));
            who.reply(&format!("보호 구역: 중심 {sx} {sy} {sz} · 반지름 {} · 막은 수 {}", RADIUS.load(Ordering::Relaxed), BLOCKED.load(Ordering::Relaxed)));
        }
    }
}

fn disable() {
    save_config();
}

mc189_plugin!(
    id = "protect",
    name = "Protect",
    version = "1.0.0",
    description = "월드 스폰 둘레 블록 보호",
    authors = ["shino"],
    permissions = [("protect.bypass", "op", "보호 구역에서도 부수기·놓기"), ("protect.info", "true", "/protect"), ("protect.admin", "op", "/protect radius")],
    enable = enable,
    disable = disable,
    event = event
);
