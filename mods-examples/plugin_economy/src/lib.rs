//! [예제 · 서버 플러그인 · 보통] 서버 플러그인: 돈 서비스 내놓기. 전체 표: mods-examples/README.md
//!
//! 예시 서버 플러그인 4 — 경제(돈) **서비스 제공자** (docs/lanes/isplug.md §10).
//!
//! - 매니페스트 `provides = ["economy"]`, `enable` 에서 `plugin::provide("economy", NORMAL)`. 다른 플러그인이
//!   `plugin::call_service("economy", 메서드, 몸통)` 으로 부른다 (버킷 Vault Economy 비슷하게).
//! - 메서드 (몸통·답 모두 평문):
//!   `balance` 이름 → 잔액 · `has` "이름 양" → `true`/`false` · `deposit` "이름 양" → 새 잔액 ·
//!   `withdraw` "이름 양" → 새 잔액 (모자라면 거절 「돈이 모자란다」) · `currency` → 돈 이름.
//!   `deposit`·`withdraw` 는 설정 `trusted`(기본 ["shop"]) 에 든 플러그인만 — 부른 쪽 id 는 Umbra 가 채운 것이라 믿을 수 있다.
//! - 명령: `/balance [이름]`(별칭 `/bal`, `economy.balance` true) · `/pay <이름> <양>`(`economy.pay` true) ·
//!   `/eco <give|take|set> <이름> <양>`(`economy.admin` op, 콘솔 가능).
//! - 저장: 데이터 폴더 `balances.txt` (한 줄 `이름 양`), 바뀔 때마다 + 끌 때. 설정 `config.json`.
#![no_std]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;
use mc189_mod_sdk::plugin::{self, Command, Sender, ServiceRequest};
use mc189_mod_sdk::srvevent::{self as se, kind, Event};
use mc189_mod_sdk::{json, mc189_plugin, srvdata as sd};

const DEFAULT_CONFIG: &str = "{\n  \"start\": 100,\n  \"currency\": \"코인\",\n  \"trusted\": [\"shop\"]\n}\n";
const CMD_BAL: i32 = 0;
const CMD_PAY: i32 = 1;
const CMD_ECO: i32 = 2;
/// 잔액 상한 (i64 넘침 막기)
const MAX: i64 = 1_000_000_000_000;

struct St {
    bal: BTreeMap<String, i64>,
    start: i64,
    currency: String,
    trusted: Vec<String>,
}
struct One(RefCell<St>);
unsafe impl Sync for One {}
static ST: One = One(RefCell::new(St { bal: BTreeMap::new(), start: 100, currency: String::new(), trusted: Vec::new() }));

fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

fn load() {
    let cfg = json::parse(&plugin::config(DEFAULT_CONFIG)).or_else(|| json::parse(DEFAULT_CONFIG)).unwrap();
    let mut st = ST.0.borrow_mut();
    st.start = cfg.get("start").and_then(|v| v.as_f64()).unwrap_or(100.0).clamp(0.0, MAX as f64) as i64;
    st.currency = cfg.get("currency").and_then(|v| v.as_str()).unwrap_or("코인").to_string();
    st.trusted = cfg.get("trusted").map(|a| a.as_arr().iter().filter_map(|x| x.as_str()).map(String::from).collect()).unwrap_or_default();
    st.bal.clear();
    if let Some(t) = plugin::data_read("balances.txt").and_then(|b| String::from_utf8(b).ok()) {
        for l in t.lines() {
            if let Some((n, v)) = l.rsplit_once(' ') {
                if let Ok(v) = v.trim().parse::<i64>() {
                    st.bal.insert(key(n), v.clamp(0, MAX));
                }
            }
        }
    }
}

fn save() {
    let st = ST.0.borrow();
    let mut t = String::new();
    for (n, v) in &st.bal {
        t.push_str(&format!("{n} {v}\n"));
    }
    plugin::data_write("balances.txt", t.as_bytes());
}

fn balance(name: &str) -> i64 {
    let st = ST.0.borrow();
    st.bal.get(&key(name)).copied().unwrap_or(st.start)
}

fn set(name: &str, v: i64) -> i64 {
    let v = v.clamp(0, MAX);
    ST.0.borrow_mut().bal.insert(key(name), v);
    save();
    v
}

/// 빼기 — 모자라면 Err
fn take(name: &str, n: i64) -> Result<i64, String> {
    let b = balance(name);
    if n < 0 || b < n {
        return Err(format!("돈이 모자란다 ({b} {})", ST.0.borrow().currency));
    }
    Ok(set(name, b - n))
}

fn name_amount(s: &str) -> Option<(String, i64)> {
    let (n, a) = s.trim().rsplit_once(' ')?;
    let a = a.parse::<i64>().ok().filter(|a| (0..=MAX).contains(a))?;
    (!n.trim().is_empty()).then(|| (n.trim().to_string(), a))
}

fn enable() {
    load();
    plugin::provide("economy", plugin::priority::NORMAL);
    plugin::command(&Command { name: "balance", description: "잔액 보기", usage: "/balance [이름]", aliases: &["bal"], permission: Some("economy.balance"), permission_message: None });
    plugin::command(&Command { name: "pay", description: "다른 플레이어에게 보내기", usage: "/pay <이름> <양>", aliases: &[], permission: Some("economy.pay"), permission_message: None });
    plugin::command(&Command { name: "eco", description: "잔액 관리", usage: "/eco <give|take|set> <이름> <양>", aliases: &[], permission: Some("economy.admin"), permission_message: Some("관리자만 쓸 수 있다") });
}

fn disable() {
    save();
}

/// 서비스 `economy` (다른 플러그인이 부름)
fn service(r: &ServiceRequest) -> Result<String, String> {
    let body = r.body_str();
    let trusted = || ST.0.borrow().trusted.iter().any(|t| *t == r.caller());
    match r.method().as_str() {
        "balance" => Ok(balance(&body).to_string()),
        "currency" => Ok(ST.0.borrow().currency.clone()),
        "has" => {
            let (n, a) = name_amount(&body).ok_or("사용: 이름 양")?;
            Ok((balance(&n) >= a).to_string())
        }
        "deposit" | "withdraw" if !trusted() => Err(format!("`{}` 는 돈을 바꿀 수 없다 (config.json trusted)", r.caller())),
        "deposit" => {
            let (n, a) = name_amount(&body).ok_or("사용: 이름 양")?;
            Ok(set(&n, balance(&n).saturating_add(a)).to_string())
        }
        "withdraw" => {
            let (n, a) = name_amount(&body).ok_or("사용: 이름 양")?;
            take(&n, a).map(|v| v.to_string())
        }
        m => Err(format!("모르는 메서드 `{m}`")),
    }
}

fn event(e: &Event) -> bool {
    if e.kind == kind::CMD_RUN {
        command(e);
    }
    false
}

fn command(e: &Event) {
    let who = Sender::of(e);
    let args = se::args(e);
    let cur = ST.0.borrow().currency.clone();
    let me = who.eid().and_then(sd::player_name);
    match e.int(1) {
        CMD_BAL => {
            let target = args.first().cloned().or(me);
            match target {
                Some(n) => {
                    who.reply(&format!("{n} 의 잔액: {} {cur}", balance(&n)));
                }
                None => {
                    who.reply("사용: /balance <이름>");
                }
            }
        }
        CMD_PAY => {
            let Some(me) = me else {
                who.reply("플레이어만 쓸 수 있다");
                return;
            };
            let Some((to, a)) = name_amount(&args.join(" ")).filter(|(_, a)| *a > 0) else {
                who.reply("사용: /pay <이름> <양>");
                return;
            };
            if key(&to) == key(&me) {
                who.reply("자기에게는 못 보낸다");
                return;
            }
            match take(&me, a) {
                Ok(left) => {
                    set(&to, balance(&to).saturating_add(a));
                    who.reply(&format!("{to} 에게 {a} {cur} 보냄 (남은 돈 {left})"));
                    if let Some(eid) = sd::player_by_name(&to) {
                        sd::tell(eid, &format!("{me} 에게서 {a} {cur} 받음"));
                    }
                }
                Err(why) => {
                    who.reply(&why);
                }
            }
        }
        CMD_ECO => {
            let (Some(op), Some((n, a))) = (args.first().map(|s| s.to_lowercase()), name_amount(&args.iter().skip(1).cloned().collect::<Vec<_>>().join(" "))) else {
                who.reply("사용: /eco <give|take|set> <이름> <양>");
                return;
            };
            let r = match op.as_str() {
                "give" => Ok(set(&n, balance(&n).saturating_add(a))),
                "take" => take(&n, a),
                "set" => Ok(set(&n, a)),
                _ => Err(String::from("give·take·set 중 하나")),
            };
            match r {
                Ok(v) => who.reply(&format!("{n} 의 잔액: {v} {cur}")),
                Err(why) => who.reply(&why),
            };
        }
        _ => {}
    }
}

mc189_plugin!(
    id = "economy",
    name = "Economy",
    version = "1.0.0",
    description = "돈 — 다른 플러그인에 economy 서비스를 내놓는다",
    authors = ["shino"],
    permissions = [("economy.balance", "true", "/balance"), ("economy.pay", "true", "/pay"), ("economy.admin", "op", "/eco")],
    provides = ["economy"],
    enable = enable,
    disable = disable,
    event = event,
    service = service
);
