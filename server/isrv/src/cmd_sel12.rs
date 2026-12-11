//! ---- iscmd ---- 1.12.2 엔티티 선택자 (정품 1.12.2 bq EntitySelector) — 1.8.9 o 와 다른 곳만 여기로.
//!
//! 1.8.9 o 와 다른 점 (bq.java 대조):
//! - 정규식 `^@([pares])(?:\[([^ ]*)\])?$` — `@s`(1.11) 가 있고, 괄호 안은 빈칸만 아니면 된다.
//! - bq.d(String): `,` 로 나누고(빈 조각 버림) `=` 로 두 조각. 이름 없는 값(x,y,z,r 차례)은 **없다**.
//!   모르는 키(정해진 21개·`score_…` 밖)는 CommandException `commands.generic.selector_argument` [조각] 을 던진다.
//! - m: 숫자면 ams.a(int, NOT_SET), 아니면 이름(survival/s/creative/c/adventure/a/spectator/sp, 대소문자 구분). `!` 부정.
//! - tag (1.9): vg.T() 에 있나. `tag=` 빈 값 = 태그가 하나도 없나. `!` 부정.
//! - r/rm: 실수 거리. 기준점 bhe = (x 있으면 int+0.5, 없으면 보낸이 d().x 그대로, y 는 +0.5 없음, z 는 x 와 같이),
//!   거리² 를 max(r,1e-4)² 와 견줌 (1.8 은 블록 가운데까지 (int) 거리²).
//! - rx/ry: rk.b(int) = (-180, 180] 로 감기 (1.8 o.a(int) 와 다름), 각도는 rk.d(floor).
//! - type: @e·@r·@s 에서 본다 (1.8 은 @e 와 type 있는 @r). 그 밖 종류는 플레이어만(aed).
//! - dx/dy/dz 로 플레이어만 모을 때 발 점이 아니라 몸 상자 bw() 가 상자와 겹치는지.
//! - 정렬·개수(bq.a(list,…)): 기준점 bhe 까지 실수 거리² 순.
//! - @s: 보낸 엔티티(bn.f()) 하나 — dx 상자에 몸이 겹치고 모든 거르개를 지나야. 없으면 빈 목록.
//!
//! 같은 점: 모으기 갈래(dx → 상자, r → 상자, @a 는 살아 있음 거르개 없이, …), c 기본값, 보낸이 하나 고르기, score_ 읽기.
//! 미확인/근사(1.8 쪽과 같음): 세계는 하나만 본다(정품 bq.a(bn,map): 자리 인자가 없으면 모든 세계), @r 섞기 난수.

use crate::cmd_sel::{Sel, Target};
use crate::server::Server;
use std::collections::HashMap;

/// bq.d 정해진 키 (bq.c(String) 로 등록되는 21개)
const KEYS: &[&str] = &["r", "rm", "l", "lm", "x", "y", "z", "dx", "dy", "dz", "rx", "rxm", "ry", "rym", "c", "m", "team", "name", "type", "tag"];

thread_local! {
    /// 보낸 엔티티 bn.f() — 플레이어가 아닌 보낸이(/execute 의 몹 등). 플레이어는 `me` 가 곧 그것
    static SELF: std::cell::Cell<Option<Target>> = const { std::cell::Cell::new(None) };
}

/// /execute 처럼 엔티티를 보낸이로 감싸 부를 때 (@s 가 그 엔티티)
pub fn with_self<R>(t: Option<Target>, f: impl FnOnce() -> R) -> R {
    let old = SELF.with(|c| c.replace(t));
    let r = f();
    SELF.with(|c| c.set(old));
    r
}

/// bn.f(): 보낸 엔티티
pub fn sender_entity(me: Option<usize>) -> Option<Target> {
    SELF.with(|c| c.get()).or(me.map(Target::Player))
}

/// 정규식 a 에 맞으면 (종류, 괄호 안)
fn match_selector(s: &str) -> Option<(char, Option<&str>)> {
    let b = s.as_bytes();
    if b.len() < 2 || b[0] != b'@' || !matches!(b[1], b'p' | b'a' | b'r' | b'e' | b's') {
        return None;
    }
    let kind = b[1] as char;
    if b.len() == 2 {
        return Some((kind, None));
    }
    // (?:\[([^ ]*)\])? 다음 $ — 셋째 글자는 '[', 끝 글자는 ']', 안에 빈칸 없음
    if b[2] != b'[' || b[b.len() - 1] != b']' || b.len() < 4 {
        return None;
    }
    let body = &s[3..s.len() - 1];
    if body.contains(' ') {
        return None;
    }
    Some((kind, Some(body)))
}

/// bq.b(String): 선택자 모양인가
pub fn is_selector(s: &str) -> bool {
    match_selector(s).is_some()
}

/// bq.d(String): 인자 표. 모르는 키면 commands.generic.selector_argument [조각]
fn parse_args(body: Option<&str>) -> Result<HashMap<String, String>, String> {
    let mut map = HashMap::new();
    let Some(s) = body else { return Ok(map) };
    for part in s.split(',').filter(|p| !p.is_empty()) {
        let (k, v) = match part.split_once('=') {
            Some((k, v)) => (k, v),
            None => (part, ""),
        };
        let known = KEYS.contains(&k) || (k.len() > "score_".len() && k.starts_with("score_"));
        if !known {
            return Err(crate::cmd_tr::err("commands.generic.selector_argument", &[crate::cmd_tr::s(part)]));
        }
        map.insert(k.to_string(), v.to_string());
    }
    Ok(map)
}

/// 선택자 글자 → Sel. 정규식에 안 맞으면 Ok(None), 모르는 키면 Err(빨강 줄)
pub fn parse(text: &str) -> Result<Option<Sel>, String> {
    let Some((kind, body)) = match_selector(text) else { return Ok(None) };
    Ok(Some(Sel { kind, args: parse_args(body)? }))
}

/// bq.a(String): 선택자이고 c 가 1 이 아니면. 모르는 키면 정품은 예외 — 여기서는 펼치지 않는다(본체가 같은 오류를 낸다)
pub fn multi(text: &str) -> bool {
    let Ok(Some(sel)) = parse(text) else { return false };
    let def = if sel.kind != 'a' && sel.kind != 'e' { 1 } else { 0 };
    sel.int("c", def) != 1
}

/// rk.b(int) wrapDegrees
fn wrap(i: i32) -> i32 {
    let mut i = i % 360;
    if i >= 180 {
        i -= 360;
    }
    if i < -180 {
        i += 360;
    }
    i
}

/// rk.a(String, int): Integer.parseInt, 안 되면 기본
fn int_or(sel: &Sel, k: &str, def: i32) -> i32 {
    sel.int(k, def)
}

/// ams 게임 모드: 숫자면 번호, 아니면 이름(f)·짧은 이름(g) — 대소문자 구분. 못 찾으면 NOT_SET(-1)
fn game_type(v: &str) -> i32 {
    if let Ok(n) = v.parse::<i32>() {
        return if (0..=3).contains(&n) { n } else { -1 };
    }
    match v {
        "survival" | "s" => 0,
        "creative" | "c" => 1,
        "adventure" | "a" => 2,
        "spectator" | "sp" => 3,
        // NOT_SET 의 이름은 "" (ams.a(-1,"",""))
        "" => -1,
        _ => -1,
    }
}

fn negated(v: &str) -> (bool, &str) {
    match v.strip_prefix('!') {
        Some(r) => (true, r),
        None => (false, v),
    }
}

/// 정품 bq.b(bn, String, Class). `only_players` = Class 가 oq(EntityPlayerMP)
pub fn select(srv: &Server, me: Option<usize>, src: (f64, f64, f64), sel: &Sel, only_players: bool) -> Vec<Target> {
    // bq.b(bn,map): 잘못된 type 이면 빈 목록 (줄은 type_error 로)
    if crate::cmd_sel::type_error(sel).is_some() {
        return Vec::new();
    }
    let kind = sel.kind;
    // et = bq.a(map, bn.c()) — 정수 블록 자리
    let bb = crate::cmd::block_base(src);
    let ox = int_or(sel, "x", bb.0 as i32);
    let oy = int_or(sel, "y", bb.1 as i32);
    let oz = int_or(sel, "z", bb.2 as i32);
    // bhe = bq.b(map, bn.d()) — 실수 기준점: 있으면 rk.a(값, floor(기본)) (+0.5 x·z), 없으면 보낸이 자리 그대로
    let fx = |k: &str, def: f64, half: bool| -> f64 {
        if sel.has(k) {
            int_or(sel, k, def.floor() as i32) as f64 + if half { 0.5 } else { 0.0 }
        } else {
            def
        }
    };
    let (vx, vy, vz) = (fx("x", src.0, true), fx("y", src.1, false), fx("z", src.2, true));

    // ── 거르개 (bq.b 의 순서) ──
    let type_raw = sel.get("type");
    let type_ok = |t: Target| -> bool {
        match type_raw {
            Some(tr) if matches!(kind, 'e' | 'r' | 's') => {
                let (neg, name) = negated(tr);
                // vi.a(vg, nf) != neg
                (crate::cmd_sel::type_name12(t, srv) == crate::cmd_sel::nf12(name)) != neg
            }
            // e·s 가 아니면 aed(플레이어)만
            _ => matches!(kind, 'e' | 's') || t.is_player(),
        }
    };
    let lm = int_or(sel, "lm", -1);
    let l = int_or(sel, "l", -1);
    let level_ok = |t: Target| -> bool {
        if lm <= -1 && l <= -1 {
            return true;
        }
        match t {
            Target::Player(i) => {
                let lv = srv.players[i].xp_level;
                (lm <= -1 || lv >= lm) && (l <= -1 || lv <= l)
            }
            _ => false,
        }
    };
    let m_raw = sel.get("m").map(negated);
    let mode_ok = |t: Target| -> bool {
        let Some((neg, v)) = m_raw else { return true };
        let want = game_type(v);
        match t {
            Target::Player(i) => (srv.players[i].mode == want) != neg,
            _ => false,
        }
    };
    let team_raw = sel.get("team").map(negated);
    let team_ok = |t: Target| -> bool {
        let Some((neg, team)) = team_raw else { return true };
        let key = match t {
            Target::Player(i) => srv.players[i].name.clone(),
            Target::Mob(_) => t.uuid_name(srv),
            // vp(산 것)가 아니면 거짓
            Target::Other(_) => return false,
        };
        let own = srv.scoreboard.team_of(&key).unwrap_or("");
        (own == team) != neg
    };
    let scores: Vec<(String, i32)> = sel
        .args
        .iter()
        .filter(|(k, _)| k.starts_with("score_") && k.len() > "score_".len())
        .map(|(k, v)| (k["score_".len()..].to_string(), v.parse::<i32>().unwrap_or(1)))
        .collect();
    let score_ok = |t: Target| -> bool {
        for (key, want) in &scores {
            let (obj, min) = match key.strip_suffix("_min") {
                Some(o) if key.len() > 4 => (o, true),
                _ => (key.as_str(), false),
            };
            if srv.scoreboard.objective(obj).is_none() {
                return false;
            }
            // oq 면 h_() 이름, 아니면 bn() UUID 문자열
            let name = match t {
                Target::Player(i) => srv.players[i].name.clone(),
                _ => t.uuid_name(srv),
            };
            let Some(sc) = srv.scoreboard.score(&name, obj).map(|s| s.value) else { return false };
            if (sc < *want && min) || (sc > *want && !min) {
                return false;
            }
        }
        true
    };
    let name_raw = sel.get("name").map(negated);
    let name_ok = |t: Target| -> bool {
        let Some((neg, n)) = name_raw else { return true };
        (t.name(srv) == n) != neg
    };
    let tag_raw = sel.get("tag").map(negated);
    let tag_ok = |t: Target| -> bool {
        let Some((neg, tag)) = tag_raw else { return true };
        let tags = crate::tags::get(srv, t);
        if tag.is_empty() {
            tags.is_empty() != neg
        } else {
            tags.iter().any(|x| x == tag) != neg
        }
    };
    let rm = int_or(sel, "rm", -1) as f64;
    let r = int_or(sel, "r", -1) as f64;
    let (no_rm, no_r) = (rm < -0.5, r < -0.5);
    let (rm2, r2) = (rm.max(1e-4).powi(2), r.max(1e-4).powi(2));
    let dist2 = |t: Target| -> f64 {
        let (x, y, z) = t.pos(srv);
        (x - vx).powi(2) + (y - vy).powi(2) + (z - vz).powi(2)
    };
    let dist_ok = |t: Target| -> bool {
        if no_rm && no_r {
            return true;
        }
        let d = dist2(t);
        (no_rm || d >= rm2) && (no_r || d <= r2)
    };
    let has_ry = sel.has("rym") || sel.has("ry");
    let (ry_lo, ry_hi) = (wrap(int_or(sel, "rym", 0)), wrap(int_or(sel, "ry", 359)));
    let has_rx = sel.has("rxm") || sel.has("rx");
    let (rx_lo, rx_hi) = (wrap(int_or(sel, "rxm", 0)), wrap(int_or(sel, "rx", 359)));
    let rot_ok = |t: Target| -> bool {
        let (yaw, pitch) = match t {
            Target::Player(i) => (srv.players[i].yaw, srv.players[i].pitch),
            Target::Mob(i) => (srv.mobs.list[i].yaw, srv.mobs.list[i].pitch),
            Target::Other(e) => (crate::cmd_sel::other_yaw(srv, e), 0.0),
        };
        let inr = |a: i32, lo: i32, hi: i32| if lo > hi { a >= lo || a <= hi } else { a >= lo && a <= hi };
        if has_ry && !inr(wrap((yaw as f64).floor() as i32), ry_lo, ry_hi) {
            return false;
        }
        if has_rx && !inr(wrap((pitch as f64).floor() as i32), rx_lo, rx_hi) {
            return false;
        }
        true
    };
    let preds = |t: Target| -> bool {
        (!only_players || t.is_player())
            && type_ok(t)
            && level_ok(t)
            && mode_ok(t)
            && team_ok(t)
            && score_ok(t)
            && name_ok(t)
            && tag_ok(t)
            && dist_ok(t)
            && rot_ok(t)
    };
    let alive_preds = |t: Target| -> bool { t.alive(srv) && preds(t) };
    let has_d = sel.has("dx") || sel.has("dy") || sel.has("dz");
    let (dx, dy, dz) = (int_or(sel, "dx", 0), int_or(sel, "dy", 0), int_or(sel, "dz", 0));
    // bq.a(et, dx, dy, dz)
    let dbox = [
        (ox + dx.min(0)) as f64,
        (oy + dy.min(0)) as f64,
        (oz + dz.min(0)) as f64,
        (ox + dx.max(0) + 1) as f64,
        (oy + dy.max(0) + 1) as f64,
        (oz + dz.max(0) + 1) as f64,
    ];
    let intersects = |t: Target, b: [f64; 6]| -> bool {
        let e = t.aabb(srv);
        e[3] > b[0] && e[0] < b[3] && e[4] > b[1] && e[1] < b[4] && e[5] > b[2] && e[2] < b[5]
    };

    // @s: bn.f() 하나
    if kind == 's' {
        let Some(t) = sender_entity(me) else { return Vec::new() };
        if only_players && !t.is_player() {
            return Vec::new();
        }
        if has_d && !intersects(t, dbox) {
            return Vec::new();
        }
        // @s 는 vk.a(살아 있음) 없이 거르개만 (bq.java:124-128)
        return if preds(t) { vec![t] } else { Vec::new() };
    }

    // ── 모으기 bq.a(map, class, preds, kind, world, et) ──
    let players: Vec<Target> = srv.players.iter().enumerate().filter(|(_, p)| p.joined).map(|(i, _)| Target::Player(i)).collect();
    let others: Vec<Target> = if only_players {
        Vec::new()
    } else {
        srv.mobs
            .list
            .iter()
            .enumerate()
            .filter(|(_, m)| !m.removed)
            .map(|(i, _)| Target::Mob(i))
            .chain(crate::cmd_sel::other_eids(srv).into_iter().map(Target::Other))
            .collect()
    };
    let all = || players.iter().chain(others.iter()).copied();
    let not_e = kind != 'e';
    let r_typed = kind == 'r' && type_raw.is_some();
    let ri = int_or(sel, "r", -1);
    let mut out: Vec<Target> = Vec::new();
    if has_d {
        if not_e && !r_typed {
            // amu.b(class, pred ∧ 몸 상자가 상자와 겹침) — 플레이어 목록
            out.extend(players.iter().copied().filter(|&t| alive_preds(t) && intersects(t, dbox)));
        } else {
            out.extend(all().filter(|&t| intersects(t, dbox) && alive_preds(t)));
        }
    } else if ri >= 0 {
        let b = [(ox - ri) as f64, (oy - ri) as f64, (oz - ri) as f64, (ox + ri + 1) as f64, (oy + ri + 1) as f64, (oz + ri + 1) as f64];
        if not_e && !r_typed {
            out.extend(players.iter().copied().filter(|&t| alive_preds(t)));
        } else {
            out.extend(all().filter(|&t| intersects(t, b) && alive_preds(t)));
        }
    } else if kind == 'a' {
        out.extend(players.iter().copied().filter(|&t| preds(t)));
    } else if kind != 'p' && (kind != 'r' || r_typed) {
        out.extend(all().filter(|&t| alive_preds(t)));
    } else {
        out.extend(players.iter().copied().filter(|&t| alive_preds(t)));
    }

    // ── bq.a(list, map, bn, class, kind, bhe) ──
    let count = int_or(sel, "c", if kind != 'a' && kind != 'e' { 1 } else { 0 });
    if kind == 'p' || kind == 'a' || kind == 'e' {
        out.sort_by(|a, b| dist2(*a).partial_cmp(&dist2(*b)).unwrap_or(std::cmp::Ordering::Equal));
    } else if kind == 'r' {
        // Collections.shuffle — 서버 난수 (정품 Random 과 값이 다름, 미확인)
        let mut seed = 0x9E3779B97F4A7C15u64 ^ (srv.tick.wrapping_mul(6364136223846793005));
        for i in (1..out.len()).rev() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let j = (seed % (i as u64 + 1)) as usize;
            out.swap(i, j);
        }
    }
    if count == 1 && kind != 'r' {
        if let Some(t) = sender_entity(me) {
            if (!only_players || t.is_player()) && out.contains(&t) {
                out = vec![t];
            }
        }
    }
    if count != 0 {
        if count < 0 {
            out.reverse();
        }
        out.truncate((count.unsigned_abs() as usize).min(out.len()));
    }
    out
}

/// 1.12.2 각 명령의 b(String[], int) isUsernameIndex (dh 등록 명령 대조). 명령 이름은 별칭을 푼 뒤
pub fn user_index(cmd: &str, a: &[&str], i: usize) -> bool {
    match cmd {
        // cp ec dt cm cb cd cs dk dy bw du ea ce dr cf
        "kill" | "tp" | "teleport" | "give" | "effect" | "enchant" | "tell" | "msg" | "w" | "spawnpoint" | "testfor" | "clear" | "tellraw" | "title" | "entitydata"
        | "stopsound" | "execute" => i == 0,
        // ck cg
        "gamemode" | "xp" => i == 1,
        // cx
        "playsound" => i == 2,
        // cw
        "particle" => i == 10,
        // db dp
        "replaceitem" | "stats" => !a.is_empty() && a[0] == "entity" && i == 1,
        // dg.b (1.8 bc.b 와 같다)
        "scoreboard" => {
            if a.is_empty() {
                false
            } else if !a[0].eq_ignore_ascii_case("players") {
                a[0].eq_ignore_ascii_case("teams") && i == 2
            } else if a.len() > 1 && a[1].eq_ignore_ascii_case("operation") {
                i == 2 || i == 5
            } else {
                i == 2
            }
        }
        // br
        "advancement" => a.len() > 1 && matches!(a[0], "grant" | "revoke" | "test") && i == 1,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regex_and_keys() {
        assert!(is_selector("@s"));
        assert!(is_selector("@e[type=zombie,tag=a]"));
        assert!(!is_selector("@e[type=zombie, tag=a]"));
        assert!(!is_selector("@x"));
        let s = parse("@e[c=2,,tag=x]").unwrap().unwrap();
        assert_eq!(s.get("c"), Some("2"));
        assert_eq!(s.get("tag"), Some("x"));
        // 이름 없는 값은 키로 본다 → 모르는 키
        let e = parse("@e[1,2,3]").unwrap_err();
        assert!(e.contains("commands.generic.selector_argument") && e.contains("\"1\""), "{e}");
        assert!(parse("@e[foo=1]").is_err());
        assert!(parse("@e[score_kills_min=3]").is_ok());
        // "score_" 만은 모르는 키
        assert!(parse("@e[score_=1]").is_err());
        // = 없는 키: 값 ""
        assert_eq!(parse("@a[tag]").unwrap().unwrap().get("tag"), Some(""));
    }
    #[test]
    fn wrap_degrees() {
        assert_eq!(wrap(359), -1);
        assert_eq!(wrap(180), -180);
        assert_eq!(wrap(-180), -180);
        assert_eq!(wrap(-190), 170);
        assert_eq!(wrap(90), 90);
    }
    #[test]
    fn modes() {
        assert_eq!(game_type("1"), 1);
        assert_eq!(game_type("sp"), 3);
        assert_eq!(game_type("Creative"), -1);
        assert_eq!(game_type("7"), -1);
    }
    #[test]
    fn usernames12() {
        assert!(user_index("playsound", &[], 2) && !user_index("playsound", &[], 1));
        assert!(user_index("advancement", &["grant", "@a", "everything"], 1));
        assert!(user_index("scoreboard", &["players", "set", "@a"], 2));
        assert!(user_index("scoreboard", &["teams", "join", "@a"], 2));
    }
}

#[cfg(test)]
#[path = "cmd_sel12_tests.rs"]
mod sel12_tests;
