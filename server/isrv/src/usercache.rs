//! usercache.json (정품 lt PlayerProfileCache): 접속한 사람의 이름 ↔ UUID 를 한 달 기억한다.
//! 형식: [{"name", "uuid"(하이픈), "expiresOn": "yyyy-MM-dd HH:mm:ss Z"}], 최근 쓴 순서, 최대 1000개.
//! 정품은 서버 작업 폴더에 두지만 여기선 세계 폴더(ops.json 과 같은 곳)에 둔다. 매번 파일을 읽고 쓴다(서버 객체에 칸을 늘리지 않으려고).

use crate::level::{now_ms, uuid_string};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub fn path(dir: &Path) -> PathBuf {
    dir.join("usercache.json")
}

/// 정품 Calendar.add(MONTH, 1) 대신 31일 (미확인: 달 길이 차이)
const MONTH_MS: i64 = 31 * 24 * 3600 * 1000;

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub uuid: u128,
    pub expires_ms: i64,
}

fn parse_time(s: &str) -> Option<i64> {
    // "yyyy-MM-dd HH:mm:ss Z" — perm::fmt_time 이 쓰는 +0000 형식만 정확히, 다른 시간대는 오프셋을 반영
    let (d, rest) = s.split_once(' ')?;
    let (t, z) = rest.split_once(' ')?;
    let dp: Vec<i64> = d.split('-').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let tp: Vec<i64> = t.split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    if dp.len() != 3 || tp.len() != 3 || z.len() != 5 {
        return None;
    }
    let (y, m, dd) = (dp[0], dp[1], dp[2]);
    // days_from_civil (Howard Hinnant)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + dd - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let sign = if z.starts_with('-') { -1 } else { 1 };
    let off = sign * (z[1..3].parse::<i64>().ok()? * 3600 + z[3..5].parse::<i64>().ok()? * 60);
    Some((days * 86400 + tp[0] * 3600 + tp[1] * 60 + tp[2] - off) * 1000)
}

pub fn load(dir: &Path) -> Vec<Entry> {
    let Ok(t) = std::fs::read_to_string(path(dir)) else { return Vec::new() };
    let Ok(Value::Array(a)) = serde_json::from_str::<Value>(&t) else { return Vec::new() };
    a.iter()
        .filter_map(|e| {
            let name = e["name"].as_str()?.to_string();
            let uuid = crate::online::parse_uuid(e["uuid"].as_str()?)?;
            let expires_ms = e["expiresOn"].as_str().and_then(parse_time).unwrap_or_else(|| now_ms() + MONTH_MS);
            Some(Entry { name, uuid, expires_ms })
        })
        .collect()
}

fn save(dir: &Path, v: &[Entry]) {
    let a: Vec<Value> = v.iter().take(1000).map(|e| json!({"name": e.name, "uuid": uuid_string(e.uuid), "expiresOn": crate::perm::fmt_time(e.expires_ms)})).collect();
    let _ = std::fs::write(path(dir), serde_json::to_string(&a).unwrap_or_default());
}

/// lt.a(GameProfile): 같은 UUID 는 바꿔 끼우고 맨 앞으로, 만료 = 지금 + 한 달
pub fn add(dir: &Path, uuid: u128, name: &str) {
    let mut v = load(dir);
    v.retain(|e| e.uuid != uuid && !e.name.eq_ignore_ascii_case(name));
    v.insert(0, Entry { name: name.to_string(), uuid, expires_ms: now_ms() + MONTH_MS });
    save(dir, &v);
}

/// lt.a(String): 이름(대소문자 무시)으로 찾기, 만료됐으면 없음
pub fn get(dir: &Path, name: &str) -> Option<Entry> {
    load(dir).into_iter().find(|e| e.name.eq_ignore_ascii_case(name) && now_ms() < e.expires_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_roundtrip_and_time() {
        assert_eq!(parse_time("1970-01-01 00:00:00 +0000"), Some(0));
        assert_eq!(parse_time("2026-10-26 12:34:56 +0000").map(crate::perm::fmt_time).as_deref(), Some("2026-10-26 12:34:56 +0000"));
        assert_eq!(parse_time("1970-01-01 09:00:00 +0900"), Some(0));
        let dir = crate::scratch().join(format!("isrv-ucache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        add(&dir, 1, "Alice");
        add(&dir, 2, "Bob");
        add(&dir, 1, "Alice2"); // 이름 바뀜: 같은 UUID 를 바꿔 끼움
        let v = load(&dir);
        assert_eq!(v.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Alice2", "Bob"]);
        assert_eq!(get(&dir, "bob").unwrap().uuid, 2);
        assert!(get(&dir, "Alice").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
