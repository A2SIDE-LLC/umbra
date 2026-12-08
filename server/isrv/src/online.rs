//! 정품 로그인 확인 (online-mode). 정품 lo NetHandlerLoginServer 의 암호화 경로 +
//! authlib 1.5.21 YggdrasilMinecraftSessionService.hasJoinedServer / YggdrasilAuthenticationService.makeRequest.
//!
//! hasJoinedServer(GameProfile(null, 이름), 서버 해시):
//!   GET {세션}/hasJoined?username=<이름>&serverId=<해시> (URLEncoder.encode, 연결·읽기 15초)
//!   - 본문이 비었거나(204) JSON null → null → "Failed to verify username!"
//!   - JSON 에 error 가 있으면 AuthenticationException → null (같은 문구)
//!   - IO 실패·JSON 해석 실패 → AuthenticationUnavailableException → "Authentication servers are down. Please try again later, sorry!"
//!   - 성공: GameProfile(응답 id, **보낸 이름**) + properties (textures 값·서명 그대로)
//!
//! 진짜 Mojang 주소는 Options 기본값일 뿐이고, 시험은 [`testing::FakeSession`] (127.0.0.1:0) 만 쓴다.

use std::io;
use std::sync::OnceLock;
use std::time::Duration;

/// 정품 세션 서버 (YggdrasilMinecraftSessionService.BASE_URL)
pub const MOJANG_SESSION: &str = "https://sessionserver.mojang.com/session/minecraft/";

/// 프로필 속성 하나 (authlib Property: name, value, signature)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Property {
    pub name: String,
    pub value: String,
    pub signature: Option<String>,
}

/// 확인된 정품 프로필 (GameProfile)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub uuid: u128,
    pub name: String,
    pub properties: Vec<Property>,
}

/// 로그인 실패 종류 → lo 의 Disconnect 문구
#[derive(Debug, PartialEq, Eq)]
pub enum AuthFail {
    /// hasJoinedServer 가 null
    NotVerified,
    /// AuthenticationUnavailableException
    Unavailable(String),
}

impl AuthFail {
    pub fn message(&self) -> &'static str {
        match self {
            AuthFail::NotVerified => "Failed to verify username!",
            AuthFail::Unavailable(_) => "Authentication servers are down. Please try again later, sorry!",
        }
    }
}

/// HTTP 클라이언트: 4xx/5xx 도 본문을 읽는다 (authlib 은 getErrorStream 을 읽음), 시간 제한 15초 (createUrlConnection)
fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(15)))
            .timeout_recv_body(Some(Duration::from_secs(15)))
            .user_agent("Java/1.8.0")
            .build()
            .into()
    })
}

/// java.net.URLEncoder.encode(s, "UTF-8"): 영숫자와 `.-*_` 그대로, 공백은 '+', 나머지는 %XX (대문자)
pub fn url_encode(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'*' | b'_' => o.push(b as char),
            b' ' => o.push('+'),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

/// UUIDTypeAdapter.fromString: 하이픈 없는 32자(또는 하이픈 형식)
pub fn parse_uuid(s: &str) -> Option<u128> {
    let h: String = s.chars().filter(|c| *c != '-').collect();
    if h.len() != 32 {
        return None;
    }
    u128::from_str_radix(&h, 16).ok()
}

/// PropertyMap.Serializer.deserialize: 배열 [{name,value,signature?}] 또는 객체 {name: [value…]}
pub fn parse_properties(v: &serde_json::Value) -> Vec<Property> {
    let mut out = Vec::new();
    if let Some(a) = v.as_array() {
        for e in a {
            let (Some(name), Some(value)) = (e["name"].as_str(), e["value"].as_str()) else { continue };
            out.push(Property { name: name.into(), value: value.into(), signature: e.get("signature").and_then(|s| s.as_str()).map(String::from) });
        }
    } else if let Some(o) = v.as_object() {
        for (k, vals) in o {
            if let Some(a) = vals.as_array() {
                for e in a {
                    if let Some(value) = e.as_str() {
                        out.push(Property { name: k.clone(), value: value.into(), signature: None });
                    }
                }
            }
        }
    }
    out
}

/// hasJoined 응답 본문 → 결과 (makeRequest + hasJoinedServer 판정). HTTP 와 떼어 단위 시험한다
pub fn judge_has_joined(body: &str, sent_name: &str) -> Result<Profile, AuthFail> {
    if body.trim().is_empty() {
        return Err(AuthFail::NotVerified); // gson.fromJson("") = null
    }
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| AuthFail::Unavailable(format!("Cannot contact authentication server ({e})")))?;
    if v.is_null() {
        return Err(AuthFail::NotVerified);
    }
    if !v.is_object() {
        return Err(AuthFail::Unavailable("Cannot contact authentication server".into())); // IllegalStateException
    }
    if v["error"].as_str().is_some_and(|e| !e.trim().is_empty()) {
        return Err(AuthFail::NotVerified); // AuthenticationException → null
    }
    let Some(id) = v["id"].as_str() else { return Err(AuthFail::NotVerified) };
    let Some(uuid) = parse_uuid(id) else { return Err(AuthFail::Unavailable("Cannot contact authentication server (bad UUID)".into())) };
    Ok(Profile { uuid, name: sent_name.to_string(), properties: v.get("properties").map(parse_properties).unwrap_or_default() })
}

/// hasJoinedServer. `base` = 세션 서버 주소 (끝 '/' 포함, 기본 [`MOJANG_SESSION`])
pub fn has_joined(base: &str, username: &str, server_id: &str) -> Result<Profile, AuthFail> {
    let url = format!("{}hasJoined?username={}&serverId={}", base, url_encode(username), url_encode(server_id));
    let mut r = agent().get(&url).call().map_err(|e| AuthFail::Unavailable(format!("Cannot contact authentication server ({e})")))?;
    let body = r.body_mut().read_to_string().map_err(|e| AuthFail::Unavailable(format!("Cannot contact authentication server ({e})")))?;
    judge_has_joined(&body, username)
}

/// 정품 프로필 검색 (YggdrasilGameProfileRepository SEARCH_PAGE_URL + "minecraft")
pub const MOJANG_PROFILES: &str = "https://api.mojang.com/profiles/minecraft";

/// 접속 쪽에서 보는 online-mode 설정 (서버 시작 때 한 번 만듦)
pub struct Auth {
    pub keys: crate::crypt::KeyPair,
    /// 세션 서버 주소 (끝 '/')
    pub session: String,
    /// 이름 → 프로필 검색 주소 (/op 등에서 접속한 적 없는 이름)
    pub profiles: String,
}

impl Auth {
    pub fn new(session: &str, profiles: &str) -> io::Result<Auth> {
        let mut s = session.to_string();
        if !s.ends_with('/') {
            s.push('/');
        }
        Ok(Auth { keys: crate::crypt::KeyPair::generate()?, session: s, profiles: profiles.to_string() })
    }
}

/// 서버 시작 때 (ko DedicatedServer.i(): online-mode 읽기 → "Generating keypair" → 듣기 → 오프라인 경고)
pub fn configure(info: &mut crate::conn::Info, o: &crate::server::Options) -> io::Result<()> {
    info.compression = o.compression_threshold;
    // ---- 버전 사슬 ---- 1.7.10 은 압축 단계가 없다 (1.7 ej 파이프라인, 로그인에 S03 없음)
    info.ver = o.props.ver;
    if !info.ver.has_compression() {
        info.compression = -1;
    }
    if o.login_ticks > 0 {
        info.login_ticks = o.login_ticks;
    }
    if o.online_mode {
        eprintln!("[isrv] Generating keypair");
        info.auth = Some(std::sync::Arc::new(Auth::new(&o.session_url, &o.profiles_url)?));
    } else if o.bind != "127.0.0.1" && o.bind != "localhost" && o.bind != "::1" {
        // 루프백이 아닌데 오프라인이면 정품 경고 그대로
        eprintln!("[isrv] **** SERVER IS RUNNING IN OFFLINE/INSECURE MODE!");
        eprintln!("[isrv] The server will make no attempt to authenticate usernames. Beware.");
        eprintln!("[isrv] While this makes the game possible to play without internet access, it also opens up the ability for hackers to connect with any username they choose.");
        eprintln!("[isrv] To change this, set \"online-mode\" to \"true\" in the server.properties file.");
    }
    Ok(())
}

/// gz PlayerListItem ADD_PLAYER 의 속성 부분: varint 수, 각 (이름, 값, bool 서명 있음, [서명])
pub fn write_properties(o: &mut crate::proto::Out, props: &[Property]) {
    o.varint(props.len() as i32);
    for p in props {
        o.string(&p.name).string(&p.value);
        match &p.signature {
            Some(sig) => {
                o.bool(true).string(sig);
            }
            None => {
                o.bool(false);
            }
        }
    }
}

// ───────── 서버 스레드 쪽: 받아들이기 (lo.b() / lo.c() 상태 e) ─────────

thread_local! {
    /// S02 를 보냈지만 같은 UUID 의 기존 플레이어가 나가길 기다리는 연결 (lo 상태 e DELAY_ACCEPT)
    static PENDING: std::cell::RefCell<Vec<crate::conn::NewConn>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// lx.a(SocketAddress, GameProfile) 순서: 밴 → 화이트리스트 → (IP 밴: 미구현) → 꽉 참
pub fn login_denied(srv: &crate::server::Server, uuid: u128, name: &str, ip: &str) -> Option<String> {
    if let Some(r) = crate::cmd_perm::login_denied(srv, uuid, name, ip) {
        return Some(r);
    }
    if crate::dim::total_players(srv) >= srv.max_players() {
        return Some("The server is full!".into());
    }
    None
}

/// 새 연결 → 들어갈 준비가 된 연결. 거절이면 S00, 통과면 S03 → S02 를 보내고,
/// 같은 UUID 로 이미 들어와 있는 사람은 "You logged in from another location" 으로 내보낸 뒤 나갈 때까지 기다린다 (lx.g, lo 상태 e).
pub fn admit(srv: &mut crate::server::Server, fresh: Vec<crate::conn::NewConn>) -> Vec<crate::conn::NewConn> {
    let mut wait: Vec<crate::conn::NewConn> = PENDING.with(|p| std::mem::take(&mut *p.borrow_mut()));
    for nc in fresh {
        if let Some(reason) = login_denied(srv, nc.uuid, &nc.name, &nc.ip) {
            eprintln!("[isrv] Disconnecting {} ({}): {}", nc.name, crate::level::uuid_string(nc.uuid), reason.replace('\n', " / "));
            nc.conn.login_refuse(&reason);
            continue;
        }
        nc.conn.login_accept(nc.uuid, &nc.name);
        nc.conn.flush();
        wait.push(nc);
    }
    let mut ready = Vec::new();
    let mut still = Vec::new();
    for nc in wait {
        if nc.conn.is_closed() {
            continue;
        }
        let dups: Vec<&crate::player::Player> = crate::dim::all_players(srv).filter(|p| p.uuid == nc.uuid).collect();
        if dups.is_empty() {
            // lx.a(ek, lf): 사용자 캐시 갱신
            crate::usercache::add(&srv.level.dir, nc.uuid, &nc.name);
            ready.push(nc);
        } else {
            for p in dups {
                if !p.conn.is_closed() {
                    p.conn.kick("You logged in from another location");
                }
            }
            still.push(nc);
        }
    }
    PENDING.with(|p| p.borrow_mut().extend(still));
    ready
}

/// 이름 → 정품 프로필 (YggdrasilGameProfileRepository.findProfilesByNames): POST [이름 소문자] → [{id, name}].
/// 서버 오류는 3번까지 (750ms 쉬고) 다시. 못 찾으면 None
pub fn lookup_profile(url: &str, name: &str) -> Option<(u128, String)> {
    let body = serde_json::json!([name.to_lowercase()]);
    for attempt in 0..3 {
        let r = agent().post(url).header("Content-Type", "application/json; charset=utf-8").send_json(&body);
        let text = r.ok().and_then(|mut r| r.body_mut().read_to_string().ok());
        let v: Option<serde_json::Value> = text.as_deref().and_then(|t| serde_json::from_str(t).ok());
        match v {
            Some(serde_json::Value::Array(a)) => {
                for e in a {
                    if let (Some(id), Some(n)) = (e["id"].as_str().and_then(parse_uuid), e["name"].as_str()) {
                        if n.eq_ignore_ascii_case(name) {
                            return Some((id, n.to_string()));
                        }
                    }
                }
                return None;
            }
            // error 가 있는 JSON 객체·해석 실패 = AuthenticationException → 다시
            _ => {
                if attempt < 2 {
                    std::thread::sleep(Duration::from_millis(750));
                }
            }
        }
    }
    None
}

/// 시험용 가짜 세션 서버 (127.0.0.1:0, 진짜 Mojang 대신).
/// POST …/join {accessToken, selectedProfile, serverId} 를 받아 적고(토큰은 `accounts` 에 있어야 함),
/// GET …/hasJoined?username&serverId 는 그 이름의 계정이 같은 serverId 로 join 했을 때만 200 + 프로필(textures 서명 포함), 아니면 204.
#[doc(hidden)]
pub mod testing {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    pub struct Account {
        pub token: String,
        pub uuid: u128,
        pub name: String,
        pub skin_value: String,
        pub skin_sig: String,
    }

    #[derive(Default)]
    pub struct State {
        pub accounts: Vec<Account>,
        /// (계정 uuid, serverId)
        pub joins: Vec<(u128, String)>,
        /// 받은 hasJoined 요청 (username, serverId)
        pub checks: Vec<(String, String)>,
        /// 참이면 hasJoined 에 500 + HTML (해석 불가) — 서버 고장 흉내
        pub broken: bool,
    }

    pub struct FakeSession {
        pub port: u16,
        pub state: Arc<Mutex<State>>,
        pub requests: Arc<AtomicUsize>,
        stop: Arc<AtomicBool>,
    }

    impl FakeSession {
        /// 세션 서버 주소 (Options.session_url 에 넣는 값)
        pub fn base(&self) -> String {
            format!("http://127.0.0.1:{}/session/minecraft/", self.port)
        }
        /// 프로필 검색 주소 (Options.profiles_url)
        pub fn profiles(&self) -> String {
            format!("http://127.0.0.1:{}/profiles/minecraft", self.port)
        }
        pub fn start(accounts: Vec<Account>) -> FakeSession {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = l.local_addr().unwrap().port();
            let state = Arc::new(Mutex::new(State { accounts, ..Default::default() }));
            let requests = Arc::new(AtomicUsize::new(0));
            let stop = Arc::new(AtomicBool::new(false));
            let (st, rq, sp) = (state.clone(), requests.clone(), stop.clone());
            std::thread::spawn(move || {
                for s in l.incoming() {
                    if sp.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok(s) = s else { continue };
                    rq.fetch_add(1, Ordering::Relaxed);
                    let st = st.clone();
                    std::thread::spawn(move || {
                        let _ = handle(s, &st);
                    });
                }
            });
            FakeSession { port, state, requests, stop }
        }
    }

    impl Drop for FakeSession {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            let _ = std::net::TcpStream::connect(("127.0.0.1", self.port));
        }
    }

    fn query(q: &str) -> HashMap<String, String> {
        q.split('&')
            .filter_map(|kv| {
                let (k, v) = kv.split_once('=')?;
                Some((k.to_string(), decode(v)))
            })
            .collect()
    }

    fn decode(s: &str) -> String {
        let b = s.as_bytes();
        let mut o = Vec::new();
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'+' => o.push(b' '),
                b'%' if i + 2 < b.len() => match std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(v) => {
                        o.push(v);
                        i += 2;
                    }
                    None => o.push(b'%'),
                },
                c => o.push(c),
            }
            i += 1;
        }
        String::from_utf8_lossy(&o).into_owned()
    }

    fn reply(s: &mut std::net::TcpStream, status: &str, body: &str) -> std::io::Result<()> {
        write!(s, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())?;
        s.flush()
    }

    fn handle(mut s: std::net::TcpStream, st: &Mutex<State>) -> std::io::Result<()> {
        let mut rd = BufReader::new(s.try_clone()?);
        let mut line = String::new();
        rd.read_line(&mut line)?;
        let mut len = 0usize;
        loop {
            let mut h = String::new();
            rd.read_line(&mut h)?;
            if h.trim().is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    len = v.trim().parse().unwrap_or(0);
                }
            }
        }
        let mut body = vec![0u8; len];
        rd.read_exact(&mut body)?;
        let mut parts = line.split_whitespace();
        let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let (path, q) = target.split_once('?').unwrap_or((target, ""));
        let mut g = st.lock().unwrap();
        if method == "POST" && path.ends_with("/join") {
            let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
            let tok = v["accessToken"].as_str().unwrap_or("");
            let prof = v["selectedProfile"].as_str().and_then(super::parse_uuid);
            let sid = v["serverId"].as_str().unwrap_or("").to_string();
            match g.accounts.iter().find(|a| a.token == tok && Some(a.uuid) == prof) {
                Some(a) => {
                    let u = a.uuid;
                    g.joins.push((u, sid));
                    drop(g);
                    write!(s, "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")?;
                    s.flush()
                }
                None => {
                    drop(g);
                    reply(&mut s, "403 Forbidden", r#"{"error":"ForbiddenOperationException","errorMessage":"Invalid token."}"#)
                }
            }
        } else if method == "POST" && path.ends_with("/profiles/minecraft") {
            let names: Vec<String> = serde_json::from_slice(&body).unwrap_or_default();
            let a: Vec<serde_json::Value> = g.accounts.iter().filter(|a| names.iter().any(|n| n.eq_ignore_ascii_case(&a.name))).map(|a| serde_json::json!({"id": format!("{:032x}", a.uuid), "name": a.name})).collect();
            drop(g);
            reply(&mut s, "200 OK", &serde_json::Value::Array(a).to_string())
        } else if method == "GET" && path.ends_with("/hasJoined") {
            let q = query(q);
            let (name, sid) = (q.get("username").cloned().unwrap_or_default(), q.get("serverId").cloned().unwrap_or_default());
            g.checks.push((name.clone(), sid.clone()));
            if g.broken {
                drop(g);
                return reply(&mut s, "500 Internal Server Error", "<html>oops</html>");
            }
            let ok = g.accounts.iter().find(|a| a.name.eq_ignore_ascii_case(&name) && g.joins.iter().any(|(u, j)| *u == a.uuid && *j == sid)).cloned();
            drop(g);
            match ok {
                Some(a) => {
                    let b = serde_json::json!({
                        "id": format!("{:032x}", a.uuid),
                        "name": a.name,
                        "properties": [{"name": "textures", "value": a.skin_value, "signature": a.skin_sig}],
                    });
                    reply(&mut s, "200 OK", &b.to_string())
                }
                None => {
                    write!(s, "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")?;
                    s.flush()
                }
            }
        } else {
            drop(g);
            reply(&mut s, "404 Not Found", r#"{"error":"Not Found","errorMessage":"The server has not found anything matching the request URI"}"#)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_encode_like_java() {
        assert_eq!(url_encode("-7c9d5b0044c130109a5d7b5fb5c317c02b4e28c1"), "-7c9d5b0044c130109a5d7b5fb5c317c02b4e28c1");
        assert_eq!(url_encode("a b&c=d/é~"), "a+b%26c%3Dd%2F%C3%A9%7E");
        assert_eq!(url_encode("Notch_*."), "Notch_*.");
    }

    #[test]
    fn judge_responses() {
        let ok = r#"{"id":"069a79f444e94726a5befca90e38aaf5","name":"Notch","properties":[{"name":"textures","value":"eyJ0","signature":"c2ln"}]}"#;
        let p = judge_has_joined(ok, "notch").unwrap();
        assert_eq!(crate::level::uuid_string(p.uuid), "069a79f4-44e9-4726-a5be-fca90e38aaf5");
        // GameProfile(response.getId(), user.getName()) — 이름은 클라가 보낸 그대로
        assert_eq!(p.name, "notch");
        assert_eq!(p.properties, vec![Property { name: "textures".into(), value: "eyJ0".into(), signature: Some("c2ln".into()) }]);
        assert_eq!(judge_has_joined("", "x"), Err(AuthFail::NotVerified));
        assert_eq!(judge_has_joined("null", "x"), Err(AuthFail::NotVerified));
        assert_eq!(judge_has_joined(r#"{"error":"ForbiddenOperationException","errorMessage":"x"}"#, "x"), Err(AuthFail::NotVerified));
        assert!(matches!(judge_has_joined("<html>", "x"), Err(AuthFail::Unavailable(_))));
        // 객체 형식 PropertyMap (서명 없음)
        let p = judge_has_joined(r#"{"id":"069a79f444e94726a5befca90e38aaf5","properties":{"textures":["v1"]}}"#, "N").unwrap();
        assert_eq!(p.properties[0].signature, None);
        assert_eq!(AuthFail::NotVerified.message(), "Failed to verify username!");
    }
}
