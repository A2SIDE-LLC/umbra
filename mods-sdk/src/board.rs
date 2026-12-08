//! (v2) 사이드바 스코어보드·탭 목록 (호스트가 주는 JSON 을 읽어 구조체로).
use crate::json::{self, Json};
use crate::rt::read_out;
use crate::sys;
use alloc::string::String;
use alloc::vec::Vec;

/// 사이드바. 문자열은 팀 접두/접미가 붙은 정품 표시 문자열(§ 색 코드 포함).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scoreboard {
    pub title: String,
    /// (글, 점수) — 호스트가 준 순서 그대로.
    pub lines: Vec<(String, i32)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabPlayer {
    pub name: String,
    pub display: String,
    pub ping: i32,
    pub gamemode: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tab {
    pub header: String,
    pub footer: String,
    pub players: Vec<TabPlayer>,
}

fn read_json(f: impl Fn(u32, u32) -> i32) -> Option<Json> {
    let b = read_out(1024, f)?;
    json::parse(core::str::from_utf8(&b).ok()?)
}

/// 사이드바 스코어보드. 없거나 못 읽으면 `None`.
pub fn scoreboard() -> Option<Scoreboard> {
    let j = read_json(|p, l| unsafe { sys::scoreboard(p, l) })?;
    let lines = j.get("lines")?.as_arr().iter().map(|l| (l.str_of("text"), l.get("score").and_then(Json::as_i32).unwrap_or(0))).collect();
    Some(Scoreboard { title: j.str_of("title"), lines })
}

/// 탭 목록. 못 읽으면 `None`.
pub fn tab() -> Option<Tab> {
    let j = read_json(|p, l| unsafe { sys::tab(p, l) })?;
    let players = j
        .get("players")
        .map(|a| a.as_arr())
        .unwrap_or(&[])
        .iter()
        .map(|p| TabPlayer {
            name: p.str_of("name"),
            display: p.str_of("display"),
            ping: p.get("ping").and_then(Json::as_i32).unwrap_or(-1),
            gamemode: p.get("gamemode").and_then(Json::as_i32).unwrap_or(0),
        })
        .collect();
    Some(Tab { header: j.str_of("header"), footer: j.str_of("footer"), players })
}

/// `§x` 색 코드를 뺀 글.
pub fn strip_codes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '§' {
            it.next();
        } else {
            out.push(c);
        }
    }
    out
}
