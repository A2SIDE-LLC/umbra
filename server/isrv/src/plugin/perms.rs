//! ---- isplug ---- 권한 노드 (버킷 `Permissible.hasPermission` 과 같은 뜻을 러스트로, docs/lanes/isplug.md §4).
//!
//! 판정 순서 (먼저 답이 나오면 끝):
//! 1. 콘솔은 언제나 허락.
//! 2. `permissions.json` 의 `players.<이름>` 목록 (`group:<묶음>` 은 `groups.<묶음>` 목록을 그 자리에 편다).
//! 3. `permissions.json` 의 `default` 목록 (모든 플레이어).
//! 4. 플러그인 매니페스트가 선언한 기본값 (`true`·`false`·`op`·`not_op`).
//! 5. 아무 데도 없는 노드는 op 만 (버킷과 같다).
//!
//! 목록 한 줄: `a.b.c`(그 노드) · `a.b.*`(그 아래 전부) · `*`(전부) · 앞에 `-` 면 빼기.
//! 한 목록 안에서는 **가장 구체적인 줄**이 이긴다 (정확한 이름 > 긴 `x.*` > 짧은 `x.*` > `*`), 같은 구체성이면 뒤 줄.

use std::collections::BTreeMap;
use std::path::Path;

/// 매니페스트 기본값 (버킷 PermissionDefault)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Default {
    True,
    False,
    Op,
    NotOp,
}

impl Default {
    pub fn parse(s: &str) -> Option<Default> {
        match s.trim().to_ascii_lowercase().as_str() {
            "true" | "all" | "everyone" => Some(Default::True),
            "false" | "none" | "nobody" => Some(Default::False),
            "op" | "ops" | "isop" => Some(Default::Op),
            "not_op" | "notop" | "!op" | "non_op" => Some(Default::NotOp),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Default::True => "true",
            Default::False => "false",
            Default::Op => "op",
            Default::NotOp => "not_op",
        }
    }
    pub fn allows(self, is_op: bool) -> bool {
        match self {
            Default::True => true,
            Default::False => false,
            Default::Op => is_op,
            Default::NotOp => !is_op,
        }
    }
}

/// 노드 이름 규칙: `[a-z0-9_.-]{1,96}`, 점으로 나뉜 칸이 비면 안 됨. (`*` 줄은 목록에서만)
pub fn node_ok(n: &str) -> bool {
    !n.is_empty() && n.len() <= 96 && n.split('.').all(|p| !p.is_empty()) && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-'))
}

/// `permissions.json`
#[derive(Clone, Debug, PartialEq)]
pub struct PermFile {
    pub default: Vec<String>,
    /// 이름(소문자) → 줄
    pub players: BTreeMap<String, Vec<String>>,
    pub groups: BTreeMap<String, Vec<String>>,
}

impl std::default::Default for PermFile {
    fn default() -> Self {
        PermFile { default: Vec::new(), players: BTreeMap::new(), groups: BTreeMap::new() }
    }
}

pub const FILE: &str = "permissions.json";
/// 처음 만들 때 쓰는 내용 (사람이 고치기 쉬운 모양)
pub const TEMPLATE: &str = "{\n  \"default\": [],\n  \"groups\": {\n    \"vip\": []\n  },\n  \"players\": {\n  }\n}\n";
const MAX_FILE: u64 = 1 << 20;

fn str_list(v: &serde_json::Value, what: &str) -> Result<Vec<String>, String> {
    let a = v.as_array().ok_or_else(|| format!("{what} 는 문자열 배열이어야 한다"))?;
    a.iter().map(|x| x.as_str().map(|s| s.trim().to_ascii_lowercase()).ok_or_else(|| format!("{what} 원소는 문자열이어야 한다"))).collect()
}

impl PermFile {
    pub fn parse(b: &[u8]) -> Result<PermFile, String> {
        let v: serde_json::Value = serde_json::from_slice(b).map_err(|e| format!("{FILE} JSON 오류: {e}"))?;
        let mut f = PermFile::default();
        if let Some(d) = v.get("default") {
            f.default = str_list(d, "default")?;
        }
        for (key, out) in [("players", &mut f.players), ("groups", &mut f.groups)] {
            match v.get(key) {
                None | Some(serde_json::Value::Null) => {}
                Some(serde_json::Value::Object(m)) => {
                    for (k, l) in m {
                        out.insert(k.to_ascii_lowercase(), str_list(l, &format!("{key}.{k}"))?);
                    }
                }
                Some(_) => return Err(format!("{key} 는 객체(이름 → 줄 배열)여야 한다")),
            }
        }
        Ok(f)
    }

    /// 폴더의 permissions.json (없으면 빈 파일을 만들어 두고 빈 설정). 심링크·너무 큰 파일은 거부
    pub fn load(dir: &Path) -> Result<PermFile, String> {
        let p = dir.join(FILE);
        match std::fs::symlink_metadata(&p) {
            Err(_) => {
                let _ = std::fs::write(&p, TEMPLATE);
                Ok(PermFile::default())
            }
            Ok(m) if !m.file_type().is_file() => Err(format!("{FILE} 이 일반 파일이 아니다 (심링크·폴더 금지)")),
            Ok(m) if m.len() > MAX_FILE => Err(format!("{FILE} 이 너무 크다")),
            Ok(_) => PermFile::parse(&std::fs::read(&p).map_err(|e| format!("{FILE} 읽기: {e}"))?),
        }
    }

    /// 이 플레이어 줄 (group: 을 편 것)
    fn player_lines(&self, name: &str) -> Vec<&str> {
        let mut out = Vec::new();
        if let Some(l) = self.players.get(&name.to_ascii_lowercase()) {
            for x in l {
                match x.strip_prefix("group:") {
                    Some(g) => out.extend(self.groups.get(g).into_iter().flatten().map(String::as_str)),
                    None => out.push(x.as_str()),
                }
            }
        }
        out
    }
}

/// 한 목록에서 노드 판정 (없으면 None) — 가장 구체적인 줄, 같으면 뒤 줄
pub fn lookup<'a>(lines: impl IntoIterator<Item = &'a str>, node: &str) -> Option<bool> {
    let mut best: Option<(usize, bool)> = None;
    for raw in lines {
        let (neg, pat) = match raw.strip_prefix('-') {
            Some(p) => (true, p),
            None => (false, raw),
        };
        let score = if pat == node {
            usize::MAX
        } else if pat == "*" {
            0
        } else if let Some(pre) = pat.strip_suffix(".*") {
            if node.len() > pre.len() && node.starts_with(pre) && node.as_bytes()[pre.len()] == b'.' {
                pre.len() + 1
            } else {
                continue;
            }
        } else {
            continue;
        };
        if best.is_none_or(|(s, _)| score >= s) {
            best = Some((score, !neg));
        }
    }
    best.map(|(_, v)| v)
}

/// 판정 (콘솔은 부르는 쪽이 따로 허락)
pub fn has(file: &PermFile, decls: &BTreeMap<String, Default>, name: &str, is_op: bool, node: &str) -> bool {
    let node = node.to_ascii_lowercase();
    if let Some(v) = lookup(file.player_lines(name), &node) {
        return v;
    }
    if let Some(v) = lookup(file.default.iter().map(String::as_str), &node) {
        return v;
    }
    match decls.get(&node) {
        Some(d) => d.allows(is_op),
        None => is_op,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 줄_고르기() {
        assert_eq!(lookup(["a.b"], "a.b"), Some(true));
        assert_eq!(lookup(["a.*"], "a.b.c"), Some(true));
        assert_eq!(lookup(["a.*"], "ab.c"), None, "접두사가 칸 경계여야");
        assert_eq!(lookup(["a.*"], "a"), None);
        assert_eq!(lookup(["*", "-a.b"], "a.b"), Some(false));
        assert_eq!(lookup(["-a.*", "a.b"], "a.b"), Some(true), "정확한 이름이 이긴다");
        assert_eq!(lookup(["-*", "a.*"], "a.x"), Some(true), "긴 접두사가 이긴다");
        assert_eq!(lookup(["a.b", "-a.b"], "a.b"), Some(false), "같은 구체성이면 뒤 줄");
        assert_eq!(lookup([], "a"), None);
    }

    #[test]
    fn 판정_순서() {
        let f = PermFile::parse(br#"{"default":["chat.use"],"groups":{"vip":["chat.color","-chat.use"]},"players":{"Steve":["group:vip","prot.bypass"],"Alex":["-*"]}}"#).unwrap();
        let mut d = BTreeMap::new();
        d.insert("spawn.use".to_string(), Default::True);
        d.insert("prot.bypass".to_string(), Default::Op);
        d.insert("newbie".to_string(), Default::NotOp);
        // 기본 목록
        assert!(has(&f, &d, "bob", false, "chat.use"));
        // 플레이어 목록이 기본 목록보다 먼저 (묶음에서 뺌)
        assert!(!has(&f, &d, "steve", false, "chat.use"));
        assert!(has(&f, &d, "STEVE", false, "chat.color"), "이름은 대소문자 무시");
        assert!(has(&f, &d, "steve", false, "prot.bypass"));
        // 선언 기본값
        assert!(has(&f, &d, "bob", false, "spawn.use"));
        assert!(!has(&f, &d, "bob", false, "prot.bypass"));
        assert!(has(&f, &d, "bob", true, "prot.bypass"));
        assert!(has(&f, &d, "bob", false, "newbie") && !has(&f, &d, "bob", true, "newbie"));
        // 선언 없는 노드 = op 만
        assert!(!has(&f, &d, "bob", false, "x.y") && has(&f, &d, "bob", true, "x.y"));
        // 전부 뺀 사람은 op 라도 못 씀
        assert!(!has(&f, &d, "alex", true, "spawn.use"));
    }

    #[test]
    fn 파일_형식() {
        assert!(PermFile::parse(b"{}").unwrap().default.is_empty());
        assert!(PermFile::parse(br#"{"default":"x"}"#).is_err());
        assert!(PermFile::parse(br#"{"players":[]}"#).is_err());
        assert!(PermFile::parse(TEMPLATE.as_bytes()).is_ok());
        assert!(node_ok("welcome.spawn") && node_ok("a-b_c.d1"));
        assert!(!node_ok("") && !node_ok("a..b") && !node_ok("A.b") && !node_ok("a.*"));
        assert_eq!(Default::parse("op"), Some(Default::Op));
        assert_eq!(Default::parse("not_op"), Some(Default::NotOp));
        assert_eq!(Default::parse("maybe"), None);
    }
}
