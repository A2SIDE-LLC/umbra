//! [예제 · 서버 플러그인 · 보통] 서버 플러그인: 돈 서비스를 쓰는 상점. 전체 표: mods-examples/README.md
//!
//! 예시 서버 플러그인 5 — 상점: **서비스를 쓰는 쪽** (docs/lanes/isplug.md §10).
//!
//! - 매니페스트 `uses = ["economy"]` — 경제 서비스를 내놓는 플러그인(예: `plugin_economy`)이 없으면 이 플러그인은 안 켜지고,
//!   그것이 `/plugin disable` 로 꺼지면 같이 꺼진다. 켜는 순서는 경제가 먼저.
//! - `/shop` (권한 `shop.use` true): 물건 목록과 값. `/shop buy <물건>`: `economy.withdraw` 로 돈을 빼고 정품 `/give` 길로 준다
//!   (주기에 실패하면 `economy.deposit` 으로 돌려준다). 서비스가 잠깐 없으면(다시 불러오기 실패 등) 「경제 서비스가 지금 없다」.
//! - 사건 SERVICE: 경제가 생김·사라짐·바뀜(다시 불러옴)을 콘솔에 남긴다 (`srv::log`).
//! - 물건 목록은 데이터 폴더 `config.json` (`items`: 이름·아이템·수·값).
#![no_std]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;
use mc189_mod_sdk::plugin::{self, Command, Sender, ServiceError, ServiceState};
use mc189_mod_sdk::srvevent::{self as se, kind, Event};
use mc189_mod_sdk::{json, mc189_plugin, srv, srvdata as sd};

const DEFAULT_CONFIG: &str = "{\n  \"items\": [\n    {\"name\": \"bread\", \"item\": \"bread\", \"count\": 4, \"price\": 10},\n    {\"name\": \"torch\", \"item\": \"torch\", \"count\": 16, \"price\": 5},\n    {\"name\": \"diamond\", \"item\": \"diamond\", \"count\": 1, \"price\": 90}\n  ]\n}\n";

struct Item {
    name: String,
    item: String,
    count: i32,
    price: i64,
}
struct One(RefCell<Vec<Item>>);
unsafe impl Sync for One {}
static ITEMS: One = One(RefCell::new(Vec::new()));

fn load() {
    let cfg = json::parse(&plugin::config(DEFAULT_CONFIG)).or_else(|| json::parse(DEFAULT_CONFIG)).unwrap();
    let mut v = Vec::new();
    if let Some(a) = cfg.get("items") {
        for x in a.as_arr() {
            let name = x.str_of("name").to_lowercase();
            let item = x.str_of("item");
            let count = x.get("count").and_then(|c| c.as_i32()).unwrap_or(1).clamp(1, 64);
            let price = x.get("price").and_then(|c| c.as_f64()).unwrap_or(0.0).max(0.0) as i64;
            if !name.is_empty() && !item.is_empty() {
                v.push(Item { name, item, count, price });
            }
        }
    }
    *ITEMS.0.borrow_mut() = v;
}

fn enable() {
    load();
    plugin::command(&Command { name: "shop", description: "상점", usage: "/shop [buy <물건>]", aliases: &[], permission: Some("shop.use"), permission_message: None });
}

fn why(e: &ServiceError) -> String {
    match e {
        ServiceError::Missing => "경제 서비스가 지금 없다".to_string(),
        ServiceError::Refused(w) => w.clone(),
        other => format!("경제 서비스 오류 ({other:?})"),
    }
}

fn event(e: &Event) -> bool {
    match e.kind {
        kind::CMD_RUN => command(e),
        kind::CMD_COMPLETE => {
            let t = e.text();
            if let Some(rest) = t.strip_prefix("shop buy ") {
                for it in ITEMS.0.borrow().iter().filter(|i| i.name.starts_with(rest)) {
                    se::suggest(&it.name);
                }
            } else if "shop buy".starts_with(t) && t.starts_with("shop ") {
                se::suggest("buy");
            }
        }
        plugin::kind::SERVICE => {
            if let Some((name, st)) = plugin::service_change(e) {
                let what = match st {
                    ServiceState::Up => "생김",
                    ServiceState::Down => "사라짐",
                    ServiceState::Changed => "바뀜",
                };
                srv::log(&format!("상점: 서비스 {name} {what}"));
            }
        }
        _ => {}
    }
    false
}

fn command(e: &Event) {
    let who = Sender::of(e);
    let args = se::args(e);
    let cur = plugin::call_service_str("economy", "currency", "").unwrap_or_else(|_| String::from("?"));
    match args.first().map(|s| s.as_str()) {
        None | Some("list") => {
            let items = ITEMS.0.borrow();
            let list: Vec<String> = items.iter().map(|i| format!("{} x{} = {} {cur}", i.name, i.count, i.price)).collect();
            who.reply(&format!("상점: {}", list.join(" · ")));
            if let Some(n) = who.eid().and_then(sd::player_name) {
                match plugin::call_service_str("economy", "balance", &n) {
                    Ok(b) => who.reply(&format!("가진 돈: {b} {cur}")),
                    Err(e) => who.reply(&why(&e)),
                };
            }
        }
        Some("buy") => {
            let Some(eid) = who.eid() else {
                who.reply("플레이어만 살 수 있다");
                return;
            };
            let Some(n) = sd::player_name(eid) else { return };
            let want = args.get(1).map(|s| s.to_lowercase()).unwrap_or_default();
            let items = ITEMS.0.borrow();
            let Some(it) = items.iter().find(|i| i.name == want) else {
                who.reply("그런 물건이 없다 (/shop)");
                return;
            };
            match plugin::call_service_str("economy", "withdraw", &format!("{n} {}", it.price)) {
                Ok(left) => {
                    if plugin::give(eid, &it.item, it.count, 0) {
                        who.reply(&format!("{} x{} 를 샀다 (남은 돈 {left} {cur})", it.name, it.count));
                    } else {
                        let _ = plugin::call_service_str("economy", "deposit", &format!("{n} {}", it.price));
                        who.reply("주기에 실패해 돈을 돌려줬다");
                    }
                }
                Err(e) => {
                    who.reply(&why(&e));
                }
            }
        }
        Some(_) => {
            who.reply("사용: /shop [buy <물건>]");
        }
    }
}

mc189_plugin!(
    id = "shop",
    name = "Shop",
    version = "1.0.0",
    description = "economy 서비스를 쓰는 상점",
    authors = ["shino"],
    permissions = [("shop.use", "true", "/shop")],
    uses = ["economy"],
    enable = enable,
    event = event
);
