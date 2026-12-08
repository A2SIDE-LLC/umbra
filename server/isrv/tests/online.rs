//! rs-online: online-mode 로그인(RSA·AES-CFB8·hasJoined) 헤드리스 시험. 진짜 Mojang 대신 127.0.0.1:0 가짜 세션 서버.
//! 시험용 봇은 정품 클라 순서(bcx NetHandlerLoginClient.handleEncryptionRequest)대로 암호화 로그인을 한다.

use mc189_isrv::crypt::{server_hash, Cfb8, CryptRead, KeyPair};
use mc189_isrv::online::testing::{Account, FakeSession};
use mc189_isrv::proto::{self, Buf, Out};
use std::io::{self, BufReader, Write};
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

fn tmp(tag: &str) -> std::path::PathBuf {
    let d = mc189_isrv::scratch().join(format!("online-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn acct(name: &str, uuid: u128) -> Account {
    Account { token: format!("tok-{name}"), uuid, name: name.into(), skin_value: format!("skin-of-{name}"), skin_sig: format!("sig-of-{name}") }
}

const ALICE: u128 = 0x069a79f444e94726a5befca90e38aaf5;
const BOB: u128 = 0x853c80ef3c3749fdaa49938b674adae6;
const MALLORY: u128 = 0x11112222333344445555666677778888;

fn start(dir: &std::path::Path, fake: Option<&FakeSession>, f: impl FnOnce(&mut mc189_isrv::Options)) -> mc189_isrv::Handle {
    let mut o = mc189_isrv::Options::new(dir);
    o.view_distance = 2;
    o.create = Some(mc189_isrv::NewWorld { name: "t".into(), seed: 1, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 1 });
    if let Some(fk) = fake {
        o.online_mode = true;
        o.session_url = fk.base();
        o.profiles_url = fk.profiles();
    }
    f(&mut o);
    mc189_isrv::start(o).unwrap()
}

/// 로그인 결과
enum Login {
    Ok(EncBot),
    /// S00 사유 문자열
    Refused(String),
    /// 패킷 없이 닫힘
    Closed,
}

struct EncBot {
    ws: TcpStream,
    enc: Option<Cfb8>,
    thr: i32,
    rx: Receiver<Vec<u8>>,
    uuid: String,
    name: String,
    chat: Vec<String>,
    chunks: usize,
    /// S38 ADD_PLAYER: (uuid, 이름, 속성들)
    list: Vec<(u128, String, Vec<(String, String, Option<String>)>)>,
    kicked: Option<String>,
    closed: bool,
}

/// 클라 몫: hasJoined 전에 세션 서버에 join 알림 (YggdrasilMinecraftSessionService.joinServer)
fn join_session(fake: &FakeSession, token: &str, profile: u128, hash: &str) {
    let body = format!(r#"{{"accessToken":"{token}","selectedProfile":"{profile:032x}","serverId":"{hash}"}}"#);
    let mut s = TcpStream::connect(("127.0.0.1", fake.port)).unwrap();
    write!(s, "POST /session/minecraft/join HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut r = String::new();
    let _ = io::Read::read_to_string(&mut s, &mut r);
}

#[derive(Clone, Copy, PartialEq)]
enum Cheat {
    None,
    /// 검증 토큰을 틀리게 보냄
    BadToken,
    /// 세션 서버 join 을 안 함 (가짜 세션)
    NoJoin,
    /// join 할 때 다른 공유키로 계산한 해시를 씀
    WrongHash,
    /// Encryption Response 를 아예 안 보냄
    Silent,
}

fn login(port: u16, name: &str, fake: Option<(&FakeSession, &Account)>, cheat: Cheat) -> Login {
    let s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_nodelay(true).unwrap();
    let mut ws = s.try_clone().unwrap();
    let mut hs = Out::id(0);
    hs.varint(47).string("127.0.0.1").u16(port).varint(2);
    let mut ls = Out::id(0);
    ls.string(name);
    let mut b = proto::frame(&hs.0, -1);
    b.extend(proto::frame(&ls.0, -1));
    ws.write_all(&b).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    let mut rd = BufReader::new(CryptRead { inner: s.try_clone().unwrap(), dec: None });
    let mut enc: Option<Cfb8> = None;
    let mut thr = -1;
    let (uuid, name) = loop {
        let p = match proto::read_packet(&mut rd, thr) {
            Ok(p) => p,
            Err(_) => return Login::Closed,
        };
        let mut b = Buf::new(&p);
        match b.varint().unwrap() {
            0x00 => return Login::Refused(b.string(32767).unwrap()),
            0x01 => {
                let sid = b.string(20).unwrap();
                assert_eq!(sid, "", "서버 ID 는 빈 문자열 (lo.j)");
                let n = b.varint().unwrap() as usize;
                let der = b.take(n).unwrap().to_vec();
                let n = b.varint().unwrap() as usize;
                assert_eq!(n, 4, "검증 토큰 4바이트");
                let mut token = b.take(n).unwrap().to_vec();
                if cheat == Cheat::Silent {
                    continue; // 응답 없이 계속 읽기만
                }
                // 정품 클라: KeyGenerator("AES") 무작위 16바이트 (같은 키를 다시 쓰면 해시가 같아져 시험이 섞인다)
                let key: [u8; 16] = std::array::from_fn(|i| mc189_isrv::crypt::verify_token()[i % 4] ^ (i as u8));
                let (fk, ac) = fake.expect("online 서버인데 세션 정보 없음");
                match cheat {
                    Cheat::NoJoin => {}
                    Cheat::WrongHash => join_session(fk, &ac.token, ac.uuid, &server_hash("", &[9u8; 16], &der)),
                    _ => join_session(fk, &ac.token, ac.uuid, &server_hash(&sid, &key, &der)),
                }
                if cheat == Cheat::BadToken {
                    token[0] ^= 0xFF;
                }
                let mut o = Out::id(0x01);
                let a = KeyPair::encrypt_with_public(&der, &key).unwrap();
                o.varint(a.len() as i32).bytes(&a);
                let t = KeyPair::encrypt_with_public(&der, &token).unwrap();
                o.varint(t.len() as i32).bytes(&t);
                ws.write_all(&proto::frame(&o.0, -1)).unwrap();
                rd.get_mut().dec = Some(Cfb8::new(&key));
                enc = Some(Cfb8::new(&key));
            }
            0x03 => thr = b.varint().unwrap(),
            0x02 => break (b.string(36).unwrap(), b.string(16).unwrap()),
            x => panic!("로그인 중 모르는 패킷 {x}"),
        }
    };
    s.set_read_timeout(None).unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(p) = proto::read_packet(&mut rd, thr) {
            if tx.send(p).is_err() {
                break;
            }
        }
    });
    Login::Ok(EncBot { ws, enc, thr, rx, uuid, name, chat: Vec::new(), chunks: 0, list: Vec::new(), kicked: None, closed: false })
}

impl EncBot {
    fn send(&mut self, o: Out) {
        let mut b = proto::frame(&o.0, self.thr);
        if let Some(e) = &mut self.enc {
            e.encrypt(&mut b);
        }
        let _ = self.ws.write_all(&b);
    }
    fn absorb(&mut self, p: Vec<u8>) {
        let mut b = Buf::new(&p);
        match b.varint().unwrap() {
            0x00 => {
                let k = b.varint().unwrap();
                let mut o = Out::id(0);
                o.varint(k);
                self.send(o);
            }
            0x02 => self.chat.push(b.string(32767).unwrap()),
            0x08 => {
                let (x, y, z) = (b.f64().unwrap(), b.f64().unwrap(), b.f64().unwrap());
                let (yaw, pitch) = (b.f32().unwrap(), b.f32().unwrap());
                let mut o = Out::id(0x06);
                o.f64(x).f64(y).f64(z).f32(yaw).f32(pitch).bool(true);
                self.send(o);
            }
            0x21 => self.chunks += 1,
            0x26 => {
                let _sky = b.bool().unwrap();
                self.chunks += b.varint().unwrap() as usize;
            }
            0x38 => {
                let action = b.varint().unwrap();
                let n = b.varint().unwrap();
                if action == 0 {
                    for _ in 0..n {
                        let u = b.take(16).unwrap();
                        let u = u128::from_be_bytes(u.try_into().unwrap());
                        let nm = b.string(16).unwrap();
                        let np = b.varint().unwrap();
                        let mut props = Vec::new();
                        for _ in 0..np {
                            let (k, v) = (b.string(32767).unwrap(), b.string(32767).unwrap());
                            let sig = if b.bool().unwrap() { Some(b.string(32767).unwrap()) } else { None };
                            props.push((k, v, sig));
                        }
                        let (_gm, _ping) = (b.varint().unwrap(), b.varint().unwrap());
                        if b.bool().unwrap() {
                            b.string(32767).unwrap();
                        }
                        self.list.push((u, nm, props));
                    }
                }
            }
            0x40 => self.kicked = Some(b.string(32767).unwrap()),
            _ => {}
        }
    }
    fn until(&mut self, secs: f64, mut f: impl FnMut(&EncBot) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        loop {
            if f(self) {
                return true;
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            match self.rx.recv_timeout(left.min(Duration::from_millis(50))) {
                Ok(p) => self.absorb(p),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => {
                    self.closed = true;
                    return f(self);
                }
            }
        }
    }
    fn chat_send(&mut self, m: &str) {
        let mut o = Out::id(0x01);
        o.string(m);
        self.send(o);
    }
}

fn ok(l: Login) -> EncBot {
    match l {
        Login::Ok(b) => b,
        Login::Refused(r) => panic!("로그인 거부: {r}"),
        Login::Closed => panic!("로그인 중 닫힘"),
    }
}

fn refused(l: Login) -> String {
    match l {
        Login::Ok(b) => panic!("들어가면 안 되는데 들어감 ({})", b.name),
        Login::Refused(r) => r,
        Login::Closed => panic!("사유 없이 닫힘"),
    }
}

#[test]
fn online_login_chat_chunks_skins_and_files() {
    let fake = FakeSession::start(vec![acct("Alice", ALICE), acct("Bob", BOB)]);
    let (a, bo) = { let g = fake.state.lock().unwrap(); (g.accounts[0].clone(), g.accounts[1].clone()) };
    let dir = tmp("main");
    let h = start(&dir, Some(&fake), |_| {});
    let t0 = Instant::now();
    let mut alice = ok(login(h.port, "Alice", Some((&fake, &a)), Cheat::None));
    let login_ms = t0.elapsed().as_millis();
    // S02: 정품 UUID 하이픈 형식
    assert_eq!(alice.uuid, "069a79f4-44e9-4726-a5be-fca90e38aaf5");
    assert_eq!(alice.name, "Alice");
    assert_eq!(alice.thr, 256);
    // hasJoined 는 (보낸 이름, 서버 해시) 로 한 번
    {
        let g = fake.state.lock().unwrap();
        assert_eq!(g.checks.len(), 1);
        assert_eq!(g.checks[0].0, "Alice");
        assert_eq!(g.checks[0].1, g.joins[0].1, "서버가 계산한 해시 = 클라가 join 에 쓴 해시");
    }
    // 청크 (시야 2 → 25개) 를 암호화된 채로 받는다
    assert!(alice.until(10.0, |b| b.chunks >= 25), "청크 {}개", alice.chunks);
    // 자기 S38 에 스킨 속성 (값·서명)
    assert!(alice.until(3.0, |b| b.list.iter().any(|(u, _, _)| *u == ALICE)));
    let me = alice.list.iter().find(|(u, _, _)| *u == ALICE).unwrap();
    assert_eq!(me.2, vec![("textures".to_string(), "skin-of-Alice".to_string(), Some("sig-of-Alice".to_string()))]);
    // 채팅 왕복 (클라 → 서버 복호화, 서버 → 클라 암호화)
    alice.chat_send("hello encrypted world");
    assert!(alice.until(5.0, |b| b.chat.iter().any(|c| c.contains("hello encrypted world"))), "채팅 {:?}", alice.chat);
    // 두 번째 사람: Alice 가 Bob 의 스킨을, Bob 이 Alice 의 스킨을 받는다
    let mut bob = ok(login(h.port, "Bob", Some((&fake, &bo)), Cheat::None));
    assert!(alice.until(5.0, |b| b.list.iter().any(|(u, _, p)| *u == BOB && p.first().is_some_and(|x| x.1 == "skin-of-Bob" && x.2.as_deref() == Some("sig-of-Bob")))));
    assert!(bob.until(5.0, |b| b.list.iter().any(|(u, _, p)| *u == ALICE && p.first().is_some_and(|x| x.1 == "skin-of-Alice"))));
    bob.chat_send("hi alice");
    assert!(alice.until(5.0, |b| b.chat.iter().any(|c| c.contains("hi alice"))));
    // 같은 계정으로 또 들어오면 먼저 있던 쪽이 "You logged in from another location"
    let mut alice2 = ok(login(h.port, "Alice", Some((&fake, &a)), Cheat::None));
    assert!(alice.until(5.0, |b| b.kicked.is_some()), "중복 접속 내보내기 없음");
    assert!(alice.kicked.as_deref().unwrap().contains("You logged in from another location"));
    assert!(alice2.until(10.0, |b| b.chunks >= 25));
    // 운영 명령: 접속 안 한 이름은 usercache/프로필 검색으로 정품 UUID
    h.command("op Alice");
    h.command("whitelist add Bob");
    std::thread::sleep(Duration::from_millis(400));
    drop(alice2);
    drop(bob);
    std::thread::sleep(Duration::from_millis(400));
    h.stop();
    let ops = std::fs::read_to_string(dir.join("ops.json")).unwrap();
    assert!(ops.contains("069a79f4-44e9-4726-a5be-fca90e38aaf5"), "{ops}");
    let wl = std::fs::read_to_string(dir.join("whitelist.json")).unwrap();
    assert!(wl.contains("853c80ef-3c37-49fd-aa49-938b674adae6"), "{wl}");
    let uc = std::fs::read_to_string(dir.join("usercache.json")).unwrap();
    assert!(uc.contains("069a79f4-44e9-4726-a5be-fca90e38aaf5") && uc.contains("\"Bob\""), "{uc}");
    // playerdata 는 정품 UUID 이름
    assert!(dir.join("playerdata/069a79f4-44e9-4726-a5be-fca90e38aaf5.dat").exists());
    assert!(dir.join("playerdata/853c80ef-3c37-49fd-aa49-938b674adae6.dat").exists());
    assert!(!dir.join(format!("playerdata/{}.dat", mc189_isrv::level::uuid_string(mc189_isrv::level::offline_uuid("Alice")))).exists());
    eprintln!("[수치] 암호화 로그인(RSA 복호+hasJoined 왕복) {login_ms} ms");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn online_rejects_bad_token_fake_session_and_impersonation() {
    let fake = FakeSession::start(vec![acct("Alice", ALICE), acct("Mallory", MALLORY)]);
    let (a, m) = { let g = fake.state.lock().unwrap(); (g.accounts[0].clone(), g.accounts[1].clone()) };
    let dir = tmp("rej");
    let h = start(&dir, Some(&fake), |_| {});
    // 1) 검증 토큰이 틀림 → Invalid nonce! → 패킷 없이 닫힘
    assert!(matches!(login(h.port, "Alice", Some((&fake, &a)), Cheat::BadToken), Login::Closed));
    // 2) 세션 서버에 join 안 함 (가짜 세션) → Failed to verify username!
    assert_eq!(refused(login(h.port, "Alice", Some((&fake, &a)), Cheat::NoJoin)), r#"{"text":"Failed to verify username!"}"#);
    // 3) 다른 해시로 join
    assert!(refused(login(h.port, "Alice", Some((&fake, &a)), Cheat::WrongHash)).contains("Failed to verify username!"));
    // 4) 사칭: Mallory 의 진짜 토큰으로 join 했지만 이름은 Alice 로 로그인 → hasJoined(Alice, hash) 실패
    assert!(refused(login(h.port, "Alice", Some((&fake, &m)), Cheat::None)).contains("Failed to verify username!"));
    // 5) 엉터리 토큰(계정에 없는 accessToken) → 세션 서버가 403 → join 기록 없음 → 실패
    let mut fakeacct = a.clone();
    fakeacct.token = "stolen?".into();
    assert!(refused(login(h.port, "Alice", Some((&fake, &fakeacct)), Cheat::None)).contains("Failed to verify username!"));
    // 6) 세션 서버 고장 (500 + HTML) → Authentication servers are down
    fake.state.lock().unwrap().broken = true;
    assert!(refused(login(h.port, "Alice", Some((&fake, &a)), Cheat::None)).contains("Authentication servers are down. Please try again later, sorry!"));
    fake.state.lock().unwrap().broken = false;
    // 아무도 못 들어갔다 — 바르게 하면 들어간다
    let mut ok_bot = ok(login(h.port, "Alice", Some((&fake, &a)), Cheat::None));
    assert!(ok_bot.until(5.0, |b| b.chunks > 0));
    drop(ok_bot);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn online_session_unreachable_and_login_timeout() {
    // 세션 서버 주소에 아무도 없음 → IOException → Authentication servers are down
    let dead = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_port = dead.local_addr().unwrap().port();
    drop(dead);
    let fake = FakeSession::start(vec![acct("Alice", ALICE)]);
    let a = fake.state.lock().unwrap().accounts[0].clone();
    let dir = tmp("dead");
    let h = start(&dir, Some(&fake), |o| {
        o.session_url = format!("http://127.0.0.1:{dead_port}/session/minecraft/");
        o.login_ticks = 40; // 2초
    });
    assert!(refused(login(h.port, "Alice", Some((&fake, &a)), Cheat::None)).contains("Authentication servers are down"));
    // Encryption Response 를 안 보내면 제한 틱 뒤 "Took too long to log in"
    let t = Instant::now();
    let r = refused(login(h.port, "Alice", Some((&fake, &a)), Cheat::Silent));
    assert!(r.contains("Took too long to log in"), "{r}");
    let el = t.elapsed().as_secs_f64();
    assert!((1.8..4.5).contains(&el), "제한 {el:.2}초");
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn online_ban_by_uuid_and_unknown_profile() {
    let fake = FakeSession::start(vec![acct("Alice", ALICE), acct("Bob", BOB)]);
    let (a, bo) = { let g = fake.state.lock().unwrap(); (g.accounts[0].clone(), g.accounts[1].clone()) };
    let dir = tmp("ban");
    let h = start(&dir, Some(&fake), |_| {});
    // 접속한 적 없는 Bob 을 밴 → 프로필 검색으로 정품 UUID
    h.command("ban Bob griefing");
    // 세상에 없는 이름은 실패 (Could not ban player …) — bans.json 에 안 들어감
    h.command("ban NoSuchPlayer");
    std::thread::sleep(Duration::from_millis(400));
    let bans = std::fs::read_to_string(dir.join("banned-players.json")).unwrap();
    assert!(bans.contains("853c80ef-3c37-49fd-aa49-938b674adae6") && !bans.contains("NoSuchPlayer"), "{bans}");
    let r = refused(login(h.port, "Bob", Some((&fake, &bo)), Cheat::None));
    assert!(r.contains("You are banned from this server!") && r.contains("griefing"), "{r}");
    // 화이트리스트 켜면 목록에 없는 Alice 는 거절 (로그인 단계 S00)
    h.command("whitelist on");
    std::thread::sleep(Duration::from_millis(200));
    assert!(refused(login(h.port, "Alice", Some((&fake, &a)), Cheat::None)).contains("You are not white-listed on this server!"));
    h.command("whitelist add Alice");
    std::thread::sleep(Duration::from_millis(400));
    let mut al = ok(login(h.port, "Alice", Some((&fake, &a)), Cheat::None));
    assert!(al.until(5.0, |b| b.chunks > 0));
    drop(al);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn offline_mode_unchanged_and_compression_setting() {
    // 기본(오프라인): 암호화 요청 없이 S03(256) → S02, OfflinePlayer UUID
    let dir = tmp("off");
    let h = start(&dir, None, |_| {});
    let mut b = ok(login(h.port, "Notch", None, Cheat::None));
    assert_eq!(b.uuid, "b50ad385-829d-3141-a216-7e7d7539ba7f");
    assert!(b.enc.is_none());
    assert_eq!(b.thr, 256);
    assert!(b.until(5.0, |b| b.chunks > 0));
    drop(b);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
    // network-compression-threshold = -1 → S03 없음, 압축 없는 프레임
    let dir = tmp("nocomp");
    let h = start(&dir, None, |o| o.compression_threshold = -1);
    let mut b = ok(login(h.port, "Steve", None, Cheat::None));
    assert_eq!(b.thr, -1);
    assert!(b.until(5.0, |b| b.chunks >= 25));
    b.chat_send("plain");
    assert!(b.until(5.0, |b| b.chat.iter().any(|c| c.contains("plain"))));
    drop(b);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
    // 프로토콜이 다르면 Login Start 없이도 바로 거절 (ln)
    let dir = tmp("proto");
    let h = start(&dir, None, |_| {});
    let mut s = TcpStream::connect(("127.0.0.1", h.port)).unwrap();
    let mut hs = Out::id(0);
    hs.varint(5).string("x").u16(1).varint(2);
    s.write_all(&proto::frame(&hs.0, -1)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut rd = BufReader::new(s);
    let p = proto::read_packet(&mut rd, -1).unwrap();
    let mut bb = Buf::new(&p);
    assert_eq!(bb.varint().unwrap(), 0);
    assert!(bb.string(32767).unwrap().contains("Outdated client! Please use 1.8.9"));
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
