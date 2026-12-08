//! 운영자·차단·화이트리스트 (정품 lx PlayerList, ly OpList, mc BanList, me WhiteList, lz/md/mf 항목).
//! 파일은 세계 폴더에 쓴다 (정품 전용 서버는 실행 폴더): ops.json, banned-players.json, whitelist.json — 모두 정품 JSON 모양.
//! 정품과 다른 점: 화이트리스트 켜짐 상태는 파일에 저장하지 않고 서버가 살아 있는 동안만 기억한다
//! (정품은 server.properties 의 white-list). 밴 만료 시각은 읽기만 하고 지나면 풀어 주지 않는다.

use crate::level::{offline_uuid, uuid_string};
use crate::server::Server;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct OpEntry {
    pub uuid: u128,
    pub name: String,
    pub level: i32,
    pub bypass: bool,
}

#[derive(Clone, Debug)]
pub struct BanEntry {
    pub uuid: u128,
    pub name: String,
    pub created: String,
    pub source: String,
    pub expires: String,
    pub reason: String,
}

/// 정품 lv IpBanEntry (banned-ips.json)
#[derive(Clone, Debug)]
pub struct IpBanEntry {
    pub ip: String,
    pub created: String,
    pub source: String,
    pub expires: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default)]
pub struct Perms {
    pub ops: Vec<OpEntry>,
    pub bans: Vec<BanEntry>,
    pub ip_bans: Vec<IpBanEntry>,
    pub whitelist: Vec<(u128, String)>,
    pub whitelist_on: bool,
}

fn read_json(p: &Path) -> Option<Value> {
    let s = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(&s).ok()
}

fn write_json(p: &Path, v: &Value) -> std::io::Result<()> {
    std::fs::write(p, serde_json::to_string_pretty(v).unwrap_or_else(|_| "[]".into()) + "\n")
}

pub fn ops_path(dir: &Path) -> PathBuf {
    dir.join("ops.json")
}
pub fn bans_path(dir: &Path) -> PathBuf {
    dir.join("banned-players.json")
}
pub fn whitelist_path(dir: &Path) -> PathBuf {
    dir.join("whitelist.json")
}
pub fn ip_bans_path(dir: &Path) -> PathBuf {
    dir.join("banned-ips.json")
}

pub fn load(dir: &Path) -> Perms {
    let mut p = Perms::default();
    if let Some(Value::Array(v)) = read_json(&ops_path(dir)) {
        for e in v {
            let (Some(name), Some(u)) = (e["name"].as_str(), e["uuid"].as_str()) else { continue };
            let Ok(uuid) = parse_uuid(u) else { continue };
            p.ops.push(OpEntry { uuid, name: name.into(), level: e["level"].as_i64().unwrap_or(0) as i32, bypass: e["bypassesPlayerLimit"].as_bool().unwrap_or(false) });
        }
    }
    if let Some(Value::Array(v)) = read_json(&bans_path(dir)) {
        for e in v {
            let (Some(name), Some(u)) = (e["name"].as_str(), e["uuid"].as_str()) else { continue };
            let Ok(uuid) = parse_uuid(u) else { continue };
            p.bans.push(BanEntry {
                uuid,
                name: name.into(),
                created: e["created"].as_str().unwrap_or("").into(),
                source: e["source"].as_str().unwrap_or("(Unknown)").into(),
                expires: e["expires"].as_str().unwrap_or("forever").into(),
                reason: e["reason"].as_str().unwrap_or("Banned by an operator.").into(),
            });
        }
    }
    if let Some(Value::Array(v)) = read_json(&ip_bans_path(dir)) {
        for e in v {
            let Some(ip) = e["ip"].as_str() else { continue };
            p.ip_bans.push(IpBanEntry {
                ip: ip.into(),
                created: e["created"].as_str().unwrap_or("").into(),
                source: e["source"].as_str().unwrap_or("(Unknown)").into(),
                expires: e["expires"].as_str().unwrap_or("forever").into(),
                reason: e["reason"].as_str().unwrap_or("Banned by an operator.").into(),
            });
        }
    }
    if let Some(Value::Array(v)) = read_json(&whitelist_path(dir)) {
        for e in v {
            let (Some(name), Some(u)) = (e["name"].as_str(), e["uuid"].as_str()) else { continue };
            let Ok(uuid) = parse_uuid(u) else { continue };
            p.whitelist.push((uuid, name.into()));
        }
    }
    p
}

fn parse_uuid(s: &str) -> Result<u128, ()> {
    let h: String = s.chars().filter(|c| *c != '-').collect();
    if h.len() != 32 {
        return Err(());
    }
    u128::from_str_radix(&h, 16).map_err(|_| ())
}

impl Perms {
    pub fn save_ops(&self, dir: &Path) {
        let v: Vec<Value> = self
            .ops
            .iter()
            .map(|o| json!({"uuid": uuid_string(o.uuid), "name": o.name, "level": o.level, "bypassesPlayerLimit": o.bypass}))
            .collect();
        let _ = write_json(&ops_path(dir), &Value::Array(v));
    }
    pub fn save_bans(&self, dir: &Path) {
        let v: Vec<Value> = self
            .bans
            .iter()
            .map(|b| json!({"uuid": uuid_string(b.uuid), "name": b.name, "created": b.created, "source": b.source, "expires": b.expires, "reason": b.reason}))
            .collect();
        let _ = write_json(&bans_path(dir), &Value::Array(v));
    }
    pub fn save_ip_bans(&self, dir: &Path) {
        let v: Vec<Value> = self
            .ip_bans
            .iter()
            .map(|b| json!({"ip": b.ip, "created": b.created, "source": b.source, "expires": b.expires, "reason": b.reason}))
            .collect();
        let _ = write_json(&ip_bans_path(dir), &Value::Array(v));
    }
    pub fn save_whitelist(&self, dir: &Path) {
        let v: Vec<Value> = self.whitelist.iter().map(|(u, n)| json!({"uuid": uuid_string(*u), "name": n})).collect();
        let _ = write_json(&whitelist_path(dir), &Value::Array(v));
    }
    pub fn op(&self, name: &str) -> Option<&OpEntry> {
        self.ops.iter().find(|o| o.name.eq_ignore_ascii_case(name))
    }
    pub fn banned(&self, name: &str) -> Option<&BanEntry> {
        self.bans.iter().find(|b| b.name.eq_ignore_ascii_case(name))
    }
    pub fn ip_banned(&self, ip: &str) -> Option<&IpBanEntry> {
        self.ip_bans.iter().find(|b| b.ip == ip)
    }
    pub fn whitelisted(&self, name: &str) -> bool {
        self.whitelist.iter().any(|(_, n)| n.eq_ignore_ascii_case(name))
    }
}

/// 정품 MinecraftServer.aF().a(String) (lt PlayerProfileCache) → GameProfile:
/// 접속 중이면 그 프로필, 아니면 usercache.json, 그래도 없으면 online-mode 는 프로필 검색(api.mojang.com 자리, Options.profiles_url),
/// 오프라인은 OfflinePlayer:이름 UUID. online-mode 에서 못 찾으면 None (정품: "Could not op …" 류 실패)
/// (정품은 오프라인 서버도 먼저 Mojang 검색을 부르지만, 월식 오프라인 서버는 바깥에 묻지 않는다)
pub fn profile(srv: &Server, name: &str) -> Option<(u128, String)> {
    if let Some(p) = crate::dim::all_players(srv).find(|p| p.name.eq_ignore_ascii_case(name)) {
        return Some((p.uuid, p.name.clone()));
    }
    let Some(auth) = srv.auth() else { return Some((offline_uuid(name), name.to_string())) };
    if let Some(e) = crate::usercache::get(&srv.level.dir, name) {
        return Some((e.uuid, e.name));
    }
    let found = crate::online::lookup_profile(&auth.profiles, name)?;
    crate::usercache::add(&srv.level.dir, found.0, &found.1);
    Some(found)
}

impl Perms {
    /// UserList 키 = 프로필 UUID (정품 ma.a(GameProfile) → getId()). 오프라인은 예전처럼 이름(대소문자 무시)도 맞으면 같다고 본다
    pub fn op_of(&self, uuid: u128, name: &str, online: bool) -> Option<&OpEntry> {
        self.ops.iter().find(|o| o.uuid == uuid || !online && o.name.eq_ignore_ascii_case(name))
    }
    pub fn banned_of(&self, uuid: u128, name: &str, online: bool) -> Option<&BanEntry> {
        self.bans.iter().find(|b| b.uuid == uuid || !online && b.name.eq_ignore_ascii_case(name))
    }
    pub fn whitelisted_of(&self, uuid: u128, name: &str, online: bool) -> bool {
        self.whitelist.iter().any(|(u, n)| *u == uuid || !online && n.eq_ignore_ascii_case(name))
    }
}

/// yyyy-MM-dd HH:mm:ss Z (UTC) — 정품 ls.a SimpleDateFormat
pub fn fmt_time(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // civil_from_days (Howard Hinnant)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02} +0000")
}

/// 서버가 켜질 때 (server.rs start_inner)
pub fn init(srv: &mut Server) {
    srv.perms = load(&srv.level.dir);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_roundtrip() {
        let dir = crate::scratch().join(format!("isrv-perm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Perms::default();
        p.ops.push(OpEntry { uuid: offline_uuid("Notch"), name: "Notch".into(), level: 4, bypass: false });
        p.bans.push(BanEntry {
            uuid: offline_uuid("Bad"),
            name: "Bad".into(),
            created: fmt_time(0),
            source: "Server".into(),
            expires: "forever".into(),
            reason: "cheating".into(),
        });
        p.whitelist.push((offline_uuid("Friend"), "Friend".into()));
        p.save_ops(&dir);
        p.save_bans(&dir);
        p.save_whitelist(&dir);
        let q = load(&dir);
        assert_eq!(q.ops.len(), 1);
        assert_eq!(q.ops[0].name, "Notch");
        assert_eq!(q.ops[0].level, 4);
        assert_eq!(q.bans[0].reason, "cheating");
        assert_eq!(q.bans[0].created, "1970-01-01 00:00:00 +0000");
        assert!(q.whitelisted("friend"));
        assert_eq!(uuid_string(q.ops[0].uuid), "b50ad385-829d-3141-a216-7e7d7539ba7f");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
