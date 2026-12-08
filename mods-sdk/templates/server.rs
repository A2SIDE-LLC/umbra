//! __MOD_NAME__ — 서버 모드 틀 (`mc189 mod new --template server`): 명령 하나 + 사건 하나. isrv(싱글 내장 서버 포함)에서 돈다.
#![no_std]
extern crate alloc;

use alloc::format;
use core::sync::atomic::{AtomicU32, Ordering};
use mc189_mod_sdk::srvdata as sd;
use mc189_mod_sdk::srvevent::{self as se, kind, Event};
use mc189_mod_sdk::mc189_mod_v5;

static HELLO: AtomicU32 = AtomicU32::new(u32::MAX);
static JOINS: AtomicU32 = AtomicU32::new(0);

/// 등록할 블록·아이템이 없어도 common 은 있어야 한다 (양쪽에서 같은 순서로 — 없으면 빈 함수)
fn common() {}

fn server_init() {
    if let Some(n) = sd::register_command("hello", 0) {
        HELLO.store(n as u32, Ordering::Relaxed);
    }
    se::subscribe(kind::JOIN, se::POST, 0);
}

fn event(e: &Event) -> bool {
    match e.kind {
        kind::CMD_RUN if e.int(1) as u32 == HELLO.load(Ordering::Relaxed) => {
            let args = se::args(e);
            let who = args.first().map(|s| s.as_str()).unwrap_or("세계");
            let _ = sd::tell(e.int(0), &format!("안녕, {who}!"));
        }
        kind::JOIN => {
            let n = JOINS.fetch_add(1, Ordering::Relaxed) + 1;
            let _ = sd::tell(e.int(0), &format!("어서 와요 — 이 서버 {n} 번째 들어옴 (/hello 를 쳐 보세요)"));
        }
        _ => {}
    }
    false
}

mc189_mod_v5!(id = "__MOD_ID__", name = "__MOD_NAME__", version = "0.1.0", description = "__MOD_NAME__", authors = ["__AUTHOR__"],
    groups = ["base", "server"], common = common, server_init = server_init, event = event);
