//! __MOD_NAME__ — 서버 모드 틀 (`mc189 mod new --template server`): 명령 하나 + 사건 하나. Umbra(싱글 내장 서버 포함)에서 돈다.
#![no_std]
use core::sync::atomic::{AtomicU32, Ordering};
use mc189_mod_sdk::prelude::*;
use mc189_mod_sdk::srvevent::{self as se, kind, Event as ServerEvent};

static HELLO: AtomicU32 = AtomicU32::new(u32::MAX);
static JOINS: AtomicU32 = AtomicU32::new(0);

fn server_init() {
    if let Some(n) = srvdata::register_command("hello", 0) {
        HELLO.store(n as u32, Ordering::Relaxed);
    }
    se::subscribe(kind::JOIN, se::POST, 0);
}

fn event(e: &ServerEvent) -> bool {
    match e.kind {
        kind::CMD_RUN if e.int(1) as u32 == HELLO.load(Ordering::Relaxed) => {
            let args = se::args(e);
            let who = args.first().map(|s| s.as_str()).unwrap_or("세계");
            let _ = srvdata::tell(e.int(0), &format!("안녕, {who}!"));
        }
        kind::JOIN => {
            let n = JOINS.fetch_add(1, Ordering::Relaxed) + 1;
            let _ = srvdata::tell(e.int(0), &format!("어서 와요 — 이 서버 {n} 번째 들어옴 (/hello 를 쳐 보세요)"));
        }
        _ => {}
    }
    false
}

// 서버 칸이 있으면 판은 5. 등록할 블록·아이템이 없으면 common 은 안 적어도 된다
veil_mod! {
    id: "__MOD_ID__",
    name: "__MOD_NAME__",
    version: "0.1.0",
    description: "__MOD_NAME__",
    authors: ["__AUTHOR__"],
    groups: ["base", "server"],
    server_init: server_init,
    event: event,
}
