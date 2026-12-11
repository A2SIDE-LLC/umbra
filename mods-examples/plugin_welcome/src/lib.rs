//! [예제 · 서버 플러그인 · 쉬움] 서버 플러그인: 접속 환영 + /spawn. 전체 표: mods-examples/README.md
//!
//! 예시 서버 플러그인 1 — 접속 환영 + `/spawn` (docs/lanes/isplug.md §6).
//!
//! - JOIN POST: 환영 채팅(모두에게 「○○ 님이 들어왔다」, 본인에게 설정의 `welcome`) + 제목·부제.
//! - `/spawn` (별칭 `/hub`, 권한 `welcome.spawn` 기본 true): 월드 스폰으로 정품 `/tp` 길. 콘솔은 「플레이어만」.
//! - `/welcome reload` (권한 `welcome.admin` 기본 op): `plugins/welcome/config.json` 다시 읽기.
//! - 설정은 데이터 폴더 `config.json` — 없으면 기본값을 써 둔다.
#![no_std]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use core::cell::RefCell;
use mc189_mod_sdk::plugin::{self, Command, Sender};
use mc189_mod_sdk::srvevent::{self as se, kind, Event};
use mc189_mod_sdk::{json, mc189_plugin, srvdata as sd};

const DEFAULT_CONFIG: &str = "{\n  \"welcome\": \"서버에 온 것을 환영한다! /spawn 으로 스폰에 갈 수 있다\",\n  \"title\": \"어서 와\",\n  \"broadcast\": true\n}\n";

const CMD_SPAWN: i32 = 0;
const CMD_WELCOME: i32 = 1;

struct Cfg {
    welcome: String,
    title: String,
    broadcast: bool,
}

/// wasm 은 스레드가 하나라 RefCell 로 충분하다
struct One(RefCell<Option<Cfg>>);
unsafe impl Sync for One {}
static CFG: One = One(RefCell::new(None));

fn load_config() {
    let text = plugin::config(DEFAULT_CONFIG);
    let j = json::parse(&text).or_else(|| json::parse(DEFAULT_CONFIG)).unwrap();
    let broadcast = !matches!(j.get("broadcast"), Some(json::Json::Bool(false)));
    *CFG.0.borrow_mut() = Some(Cfg { welcome: j.str_of("welcome"), title: j.str_of("title"), broadcast });
}

fn enable() {
    load_config();
    // 등록 순서 = 명령 번호 (CMD_RUN nums[1])
    plugin::command(&Command { name: "spawn", description: "월드 스폰으로 간다", usage: "/spawn", aliases: &["hub"], permission: Some("welcome.spawn"), permission_message: None });
    plugin::command(&Command { name: "welcome", description: "환영 설정 다시 읽기", usage: "/welcome reload", aliases: &[], permission: Some("welcome.admin"), permission_message: Some("관리자만 쓸 수 있다") });
    se::subscribe(kind::JOIN, se::POST, plugin::priority::NORMAL);
}

fn event(e: &Event) -> bool {
    match e.kind {
        kind::JOIN => join(e.int(0), e.text()),
        kind::CMD_RUN => command(e),
        kind::CMD_COMPLETE => {
            if e.text().starts_with("welcome ") && "welcome reload".starts_with(e.text()) {
                se::suggest("reload");
            }
        }
        _ => {}
    }
    false
}

fn join(eid: i32, name: &str) {
    let cfg = CFG.0.borrow();
    let Some(c) = cfg.as_ref() else { return };
    if c.broadcast {
        sd::tell_json(-1, &format!("{{\"text\":{},\"color\":\"yellow\"}}", plugin::json_str(&format!("{name} 님이 들어왔다"))));
    }
    sd::tell(eid, &c.welcome);
    plugin::title(eid, &c.title, name, 10, 60, 20);
}

fn command(e: &Event) {
    let who = Sender::of(e);
    match e.int(1) {
        CMD_SPAWN => {
            let Some(eid) = who.eid() else {
                who.reply("플레이어만 쓸 수 있다");
                return;
            };
            let Some((x, y, z)) = sd::world_spawn() else { return };
            let (yaw, pitch) = sd::entity(eid).map(|i| (i.yaw, i.pitch)).unwrap_or((0.0, 0.0));
            if sd::teleport_to(eid, x as f64 + 0.5, y as f64, z as f64 + 0.5, yaw, pitch) {
                who.reply(&format!("스폰으로 왔다 ({x} {y} {z})"));
            }
        }
        CMD_WELCOME => {
            if e.text().trim() == "reload" {
                load_config();
                who.reply("환영 설정을 다시 읽었다");
            } else {
                who.reply("사용: /welcome reload");
            }
        }
        _ => {}
    }
}

mc189_plugin!(
    id = "welcome",
    name = "Welcome",
    version = "1.0.0",
    description = "접속 환영 메시지와 /spawn",
    authors = ["shino"],
    permissions = [("welcome.spawn", "true", "/spawn 쓰기"), ("welcome.admin", "op", "/welcome reload")],
    enable = enable,
    event = event
);
