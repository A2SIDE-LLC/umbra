//! [예제 · 서버 플러그인 · 보통] 서버 플러그인: 채팅 금지어 가리기 + 권한. 전체 표: mods-examples/README.md
//!
//! 예시 서버 플러그인 3 — 채팅 필터 + 권한 (docs/lanes/isplug.md §6).
//!
//! - CHAT PRE (priority LOW — 다른 플러그인이 보기 전에): 금지어를 `*` 로 가린다 (`set_text`). 권한 `chatfilter.bypass`(기본 false) 면 그대로.
//!   금지어만으로 된 글(가리면 별표뿐)은 아예 막는다.
//! - 같은 사람이 3 번 걸리면 `chatfilter.warn_kick`(설정, 기본 꺼짐) 이 켜져 있으면 내보낸다.
//! - `/chatfilter` (권한 `chatfilter.admin` 기본 op): `list` · `add <낱말>` · `remove <낱말>` — `plugins/chatfilter/words.txt` 에 저장.
//! - 스케줄러: 5 분(6000 틱)마다 걸린 수가 있으면 콘솔 로그 (run_timer).
#![no_std]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::sync::atomic::{AtomicU32, Ordering};
use mc189_mod_sdk::plugin::{self, Command, Sender};
use mc189_mod_sdk::srvevent::{self as se, kind, Event};
use mc189_mod_sdk::{json, mc189_plugin, srv, srvdata as sd};

const DEFAULT_WORDS: &str = "badword\n바보\n";
const DEFAULT_CONFIG: &str = "{\n  \"warn_kick\": false,\n  \"strikes\": 3\n}\n";
const TAG_REPORT: i32 = 1;

struct St {
    words: Vec<String>,
    strikes: BTreeMap<i32, u32>,
    kick: bool,
    max: u32,
}
struct One(RefCell<St>);
unsafe impl Sync for One {}
static ST: One = One(RefCell::new(St { words: Vec::new(), strikes: BTreeMap::new(), kick: false, max: 3 }));
static CAUGHT: AtomicU32 = AtomicU32::new(0);

fn load() {
    let words = match plugin::data_read("words.txt").and_then(|b| String::from_utf8(b).ok()) {
        Some(t) => t,
        None => {
            plugin::data_write("words.txt", DEFAULT_WORDS.as_bytes());
            String::from(DEFAULT_WORDS)
        }
    };
    let cfg = json::parse(&plugin::config(DEFAULT_CONFIG)).or_else(|| json::parse(DEFAULT_CONFIG)).unwrap();
    let mut st = ST.0.borrow_mut();
    st.words = words.lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()).collect();
    st.kick = matches!(cfg.get("warn_kick"), Some(json::Json::Bool(true)));
    st.max = cfg.get("strikes").and_then(|v| v.as_i32()).unwrap_or(3).max(1) as u32;
}

fn save_words() {
    let st = ST.0.borrow();
    let mut t = String::new();
    for w in &st.words {
        t.push_str(w);
        t.push('\n');
    }
    plugin::data_write("words.txt", t.as_bytes());
}

fn enable() {
    load();
    plugin::command(&Command { name: "chatfilter", description: "금지어 관리", usage: "/chatfilter <list|add|remove> [낱말]", aliases: &["cf"], permission: Some("chatfilter.admin"), permission_message: None });
    se::subscribe(kind::CHAT, se::PRE, plugin::priority::LOW);
    se::subscribe(kind::QUIT, se::POST, plugin::priority::NORMAL);
    plugin::run_timer(6000, 6000, TAG_REPORT);
}

/// 금지어를 같은 길이의 `*` 로 (대소문자 무시 — 아스키만 소문자로)
fn mask(text: &str, words: &[String]) -> Option<String> {
    let low = text.to_lowercase();
    if low.len() != text.len() {
        return None; // 소문자로 바꾸며 길이가 달라지는 글은 건너뜀 (위치가 어긋난다)
    }
    let mut out: Vec<u8> = text.as_bytes().to_vec();
    let mut hit = false;
    for w in words.iter().filter(|w| !w.is_empty()) {
        let mut from = 0;
        while let Some(k) = low[from..].find(w.as_str()) {
            let s = from + k;
            for b in &mut out[s..s + w.len()] {
                *b = b'*';
            }
            hit = true;
            from = s + w.len();
        }
    }
    if !hit {
        return None;
    }
    // 여러 바이트 글자 일부만 별표가 되지 않게 — 별표는 낱말 전체에만 들어가므로 UTF-8 이 그대로다
    String::from_utf8(out).ok()
}

fn event(e: &Event) -> bool {
    match e.kind {
        kind::CHAT if e.is_pre() => chat(e),
        kind::QUIT => {
            ST.0.borrow_mut().strikes.remove(&e.int(0));
            false
        }
        kind::CMD_RUN => {
            command(e);
            false
        }
        kind::CMD_COMPLETE => {
            let t = e.text();
            for sub in ["list", "add", "remove"] {
                let full = format!("chatfilter {sub}");
                if t.starts_with("chatfilter ") && full.starts_with(t) {
                    se::suggest(sub);
                }
            }
            false
        }
        plugin::kind::TASK => {
            if let Some((_, TAG_REPORT)) = plugin::task_of(e) {
                let n = CAUGHT.swap(0, Ordering::Relaxed);
                if n > 0 {
                    srv::log(&format!("지난 5 분 동안 가린 채팅 {n} 개"));
                }
            }
            false
        }
        _ => false,
    }
}

fn chat(e: &Event) -> bool {
    let eid = e.int(0);
    if plugin::has_permission(eid, "chatfilter.bypass") {
        return false;
    }
    let masked = {
        let st = ST.0.borrow();
        mask(e.text(), &st.words)
    };
    let Some(m) = masked else { return false };
    CAUGHT.fetch_add(1, Ordering::Relaxed);
    let (n, kick, max) = {
        let mut st = ST.0.borrow_mut();
        let n = st.strikes.entry(eid).or_insert(0);
        *n += 1;
        (*n, st.kick, st.max)
    };
    if kick && n >= max {
        plugin::kick(eid, "금지어를 너무 많이 썼다");
        return true;
    }
    sd::tell_json(eid, &format!("{{\"text\":{},\"color\":\"red\"}}", plugin::json_str(&format!("금지어는 가려진다 ({n}/{max})"))));
    if m.bytes().all(|b| b == b'*' || b == b' ') {
        return true; // 가리면 아무것도 안 남는 글은 막는다
    }
    se::set_text(&m);
    false
}

fn command(e: &Event) {
    let who = Sender::of(e);
    let args = se::args(e);
    let word = args.get(1).map(|w| w.to_lowercase());
    match (args.first().map(|s| s.as_str()), word) {
        (Some("add"), Some(w)) => {
            let added = {
                let mut st = ST.0.borrow_mut();
                let new = !st.words.contains(&w);
                if new {
                    st.words.push(w.clone());
                }
                new
            };
            save_words();
            who.reply(&if added { format!("금지어 추가: {w}") } else { format!("이미 있다: {w}") });
        }
        (Some("remove"), Some(w)) => {
            let before = ST.0.borrow().words.len();
            ST.0.borrow_mut().words.retain(|x| *x != w);
            save_words();
            who.reply(&if ST.0.borrow().words.len() < before { format!("금지어 뺌: {w}") } else { format!("없다: {w}") });
        }
        (Some("list"), _) | (None, _) => {
            let st = ST.0.borrow();
            who.reply(&format!("금지어 {} 개: {}", st.words.len(), st.words.join(", ")));
        }
        _ => {
            who.reply("사용: /chatfilter <list|add|remove> [낱말]");
        }
    }
}

mc189_plugin!(
    id = "chatfilter",
    name = "ChatFilter",
    version = "1.0.0",
    description = "채팅 금지어 가리기와 권한",
    authors = ["shino"],
    permissions = [("chatfilter.bypass", "false", "필터를 안 거침"), ("chatfilter.admin", "op", "/chatfilter")],
    enable = enable,
    event = event
);
