//! 연결 받기·핸드셰이크·상태 핑·로그인 (정품 nc NetworkSystem, ln NetHandlerHandshakeTCP, lp NetHandlerStatusServer,
//! lo NetHandlerLoginServer — 오프라인 경로와 online-mode 암호화 경로). 신원이 정해진 연결은 서버 스레드로 넘기고,
//! 서버 스레드가 lx.a(SocketAddress, GameProfile)(밴·화이트리스트·꽉 참) 를 본 뒤 S03 압축 → S02 성공을 보낸다 (lo.b()).
//! 연결마다 읽기·쓰기 스레드가 하나씩: 읽은 패킷은 inbox 로, 서버가 보낸 본문은 쓰기 스레드가 압축·프레임(·암호화)해 보낸다.
//! 파이프라인 순서는 정품 ek 그대로: 보낼 때 압축 → 길이 프레임 → 암호화(가장 바깥), 받을 때 그 반대.

use crate::proto::{self, Buf, Out};
use crate::crypt::{Cfb8, CryptRead};
use std::io::{self, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub enum Msg {
    Packet(Vec<u8>),
    /// 머리 + 여러 본문 조각. 쓰기 스레드가 이어 붙여 프레임한다 (S26 청크 묶음처럼 큰 본문을
    /// 서버 스레드에서 복사하지 않으려고 — docs/lanes/rs-perf2.md)
    PacketParts(Vec<u8>, Vec<Arc<Vec<u8>>>),
    /// 이 본문을 보낸 뒤 닫는다 (S40 Disconnect)
    Close(Vec<u8>),
    /// 이미 프레임한 바이트 (로그인 단계 S03/S00 — 압축 전 형식). bool = 보낸 뒤 닫기
    Framed(Vec<u8>, bool),
    /// ---- isrvscale ---- 여러 사람에게 같은 본문 (트래커 S15~S19 처럼) — 한 번 만든 바이트를 Arc 로 나눠 쓴다
    Shared(Arc<Vec<u8>>),
    /// ---- isrvscale ---- 서버 틱 하나 동안 이 연결에 쌓인 것 (순서 그대로). 채널 보내기·쓰기 스레드 깨우기를 틱당 한 번으로
    Batch(Vec<Msg>),
}

pub struct Conn {
    out: Sender<Msg>,
    pub inbox: Receiver<Vec<u8>>,
    pub closed: Arc<AtomicBool>,
    stream: Option<TcpStream>,
    /// 압축 문턱 (S03 값, -1 = 압축 안 함)
    threshold: i32,
    /// ---- isrvscale ---- 틱 동안 쌓아 두는 곳 (`flush` 가 Batch 하나로 보낸다). 소켓 없는 시험 연결은 쌓지 않고 바로 보낸다
    pending: std::sync::Mutex<Vec<Msg>>,
    /// **isrvsec** 쓰기 스레드가 아직 못 보낸 본문 바이트 (받는 쪽이 안 읽으면 늘어난다)
    queued: Arc<AtomicUsize>,
}

/// **isrvsec** 연결 하나에 쌓아 둘 수 있는 보낼 본문 상한. 넘으면 소켓을 닫는다 (정품 Netty 는 상한이 없어 안 읽는 클라에게
/// 메모리를 끝없이 쌓는다 — 월식 추가). 시야 32 첫 접속(청크 4225개, 압축 전)도 들어가는 값
pub const OUT_QUEUE_MAX: usize = 192 << 20;

impl Conn {
    /// 보낼 것 하나 (상한을 넘으면 그 연결을 끊는다 — 큐는 더 키우지 않는다. isrvsec)
    /// ---- isrvscale ---- 실제 소켓 연결이면 틱 끝 `flush` 까지 모아 두고, 시험 연결이면 바로 채널로.
    /// (예전엔 패킷마다 채널 보내기 + 쓰기 스레드 깨우기(futex) — 100명 트래커에서 틱의 절반이 이것이었다. docs/lanes/rs-isrvscale.md)
    /// `queued` 는 모아 둔 것까지 센다 (쓰기 스레드가 처리하면 뺀다)
    fn push(&self, m: Msg, len: usize) {
        if self.closed.load(Ordering::Relaxed) && self.stream.is_some() {
            return;
        }
        let q = self.queued.fetch_add(len, Ordering::Relaxed) + len;
        if q > OUT_QUEUE_MAX {
            self.queued.fetch_sub(len, Ordering::Relaxed);
            if !self.closed.swap(true, Ordering::Relaxed) {
                eprintln!("[isrv] 보낼 큐가 {} MiB 를 넘어 연결을 끊음 (클라가 받지 않음)", OUT_QUEUE_MAX >> 20);
            }
            if let Some(s) = &self.stream {
                let _ = s.shutdown(Shutdown::Both);
            }
            return;
        }
        if self.stream.is_none() {
            // 시험 연결: 받는 쪽이 Msg::Packet 으로 본다 (Shared 는 복사해 Packet 으로)
            let m = match m {
                Msg::Shared(b) => Msg::Packet((*b).clone()),
                m => m,
            };
            let _ = self.out.send(m);
            return;
        }
        if let Ok(mut g) = self.pending.lock() {
            g.push(m);
        }
    }
    /// 모아 둔 것을 한 번에 쓰기 스레드로 (서버 틱 끝·루프 한 바퀴마다 — server.rs run)
    pub fn flush(&self) {
        let v = match self.pending.lock() {
            Ok(mut g) if !g.is_empty() => std::mem::take(&mut *g),
            _ => return,
        };
        let _ = self.out.send(if v.len() == 1 { v.into_iter().next().unwrap() } else { Msg::Batch(v) });
    }
    /// 쌓인 보낼 바이트 (시험·운영 확인용)
    pub fn queued_bytes(&self) -> usize {
        self.queued.load(Ordering::Relaxed)
    }
    pub fn send(&self, o: Out) {
        let n = o.0.len();
        self.push(Msg::Packet(o.0), n);
    }
    /// 머리 + 본문 조각들 (이어 붙이기·압축은 쓰기 스레드가 — 서버 틱에서 큰 복사를 없앤다)
    pub fn send_parts(&self, head: Vec<u8>, parts: Vec<Arc<Vec<u8>>>) {
        let n = msg_len(&head, &parts);
        self.push(Msg::PacketParts(head, parts), n);
    }
    pub fn send_raw(&self, body: Vec<u8>) {
        let n = body.len();
        self.push(Msg::Packet(body), n);
    }
    /// ---- isrvscale ---- 여러 사람이 같은 본문을 받을 때 (복사 없이 Arc 하나를 나눠 쓴다)
    pub fn send_shared(&self, body: &Arc<Vec<u8>>) {
        self.push(Msg::Shared(body.clone()), body.len());
    }
    /// S40 Disconnect (JSON 사유) 후 닫기
    pub fn kick(&self, reason: &str) {
        let mut o = Out::id(0x40);
        o.string(&proto::chat_json(reason));
        self.push(Msg::Close(o.0), 0);
        self.flush();
        self.closed.store(true, Ordering::Relaxed);
    }
    /// S40 Disconnect (이미 JSON 인 사유 — 번역 키 등) 후 닫기
    pub fn kick_json(&self, json: &str) {
        let mut o = Out::id(0x40);
        o.string(json);
        // ---- isrvscale ---- 쌓인 것 뒤에 (순서 그대로)
        self.push(Msg::Close(o.0), 0);
        self.flush();
        self.closed.store(true, Ordering::Relaxed);
    }
    /// 로그인 단계 거절: S00 Disconnect (lo.a(String) → jj) 후 닫기. 압축을 켜기 전이라 압축 없는 프레임
    pub fn login_refuse(&self, reason: &str) {
        let mut o = Out::id(0x00);
        o.string(&proto::chat_json(reason));
        self.push(Msg::Framed(proto::frame(&o.0, -1), true), 0);
        self.flush();
        self.closed.store(true, Ordering::Relaxed);
    }
    /// 로그인 받아들임 (lo.b()): 문턱 ≥ 0 이면 S03 Set Compression(압축 없는 프레임) → S02 Login Success(정품 UUID 하이픈 형식, 이름)
    pub fn login_accept(&self, uuid: u128, name: &str) {
        if self.threshold >= 0 {
            let mut o = Out::id(0x03);
            o.varint(self.threshold);
            self.push(Msg::Framed(proto::frame(&o.0, -1), false), 0);
        }
        let mut o = Out::id(0x02);
        o.string(&crate::level::uuid_string(uuid)).string(name);
        self.send(o);
    }
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }
    /// 시험용: 소켓 없는 연결 (보낸 것은 받는 쪽 Receiver 로)
    pub fn test() -> (Conn, Receiver<Msg>) {
        let (tx, rx) = mpsc::channel();
        let (_itx, irx) = mpsc::channel();
        (Conn { out: tx, inbox: irx, closed: Arc::new(AtomicBool::new(false)), stream: None, threshold: proto::COMPRESSION, pending: Default::default(), queued: Arc::new(AtomicUsize::new(0)) }, rx)
    }
}

fn msg_len(head: &[u8], parts: &[Arc<Vec<u8>>]) -> usize {
    head.len() + parts.iter().map(|p| p.len()).sum::<usize>()
}

/// 쓰기 스레드가 이 메시지를 처리하면 큐에서 빼는 바이트 (push 가 더한 값과 같게)
fn queued_len(m: &Msg) -> usize {
    match m {
        Msg::Packet(b) => b.len(),
        Msg::PacketParts(h, p) => msg_len(h, p),
        Msg::Shared(b) => b.len(),
        Msg::Batch(v) => v.iter().map(queued_len).sum(),
        Msg::Close(_) | Msg::Framed(..) => 0,
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        // ---- isrvscale ---- 쌓인 것을 마저 넘긴다 (나가는 사람에게 마지막으로 보낸 것)
        self.flush();
        if let Some(s) = &self.stream {
            // 쓰기 스레드가 남은 것을 다 보내도록 잠깐 기다리지 않고, 읽기 쪽만 닫는다 (쓰기는 채널이 닫히면 끝남)
            let _ = s.shutdown(Shutdown::Read);
        }
    }
}

pub struct NewConn {
    pub name: String,
    /// 접속 IP (ban-ip·pardon-ip)
    pub ip: String,
    /// online-mode 면 세션 서버가 준 정품 UUID, 아니면 OfflinePlayer:이름 UUID
    pub uuid: u128,
    /// 프로필 속성 (online-mode 의 textures 값·서명). S38 PlayerListItem 에 실어 보낸다
    pub properties: Vec<crate::online::Property>,
    pub conn: Conn,
}

/// 상태 핑·접속 쪽이 보는 서버 정보
pub struct Info {
    pub motd: String,
    pub max_players: usize,
    pub online: AtomicUsize,
    pub stop: AtomicBool,
    /// online-mode (키쌍·세션 서버). None = 오프라인
    pub auth: Option<Arc<crate::online::Auth>>,
    /// network-compression-threshold (정품 기본 256, -1 = 압축 안 함)
    pub compression: i32,
    /// 로그인 제한 틱 (lo.c(): h++ == 600 → "Took too long to log in")
    pub login_ticks: u32,
    /// 실제로 연 포트 (/publish 가 알린다)
    pub port: std::sync::atomic::AtomicU16,
    /// ---- 버전 사슬 ---- 서버 버전 (상태 핑·핸드셰이크 거절·로그인 형식·와이어 번역기 — 모두 `SrvVer` 메서드가 고른다). 기본 1.8.9
    pub ver: crate::ver::SrvVer,
    /// **isrvsec** 접속 한도 (놀이 단계 전 연결 수·IP당·IP당 접속 빈도, 받은 패킷 속도)
    pub limits: Limits,
    gate: std::sync::Mutex<Gate>,
}

/// **isrvsec** 접속·패킷 한도. 정품 1.8.9 서버에는 없다 (Netty 이벤트 루프라 연결마다 스레드가 없고, 패킷 속도 제한도 없음) —
/// isrv 는 연결마다 스레드를 쓰므로 공개 서버에서 스레드·메모리를 지키려고 둔 월식 추가. 값은 Paper 기본(packet-limiter 7초 500/s)·
/// Bukkit connection-throttle(4초) 근처로 잡고 정품 클라 정상 동작(1.8.9·1.12.2 클라 실측 20~60 패킷/초)보다 훨씬 크게
#[derive(Clone, Debug)]
pub struct Limits {
    /// 핸드셰이크·상태·로그인 중인 연결 수 상한 (넘으면 바로 닫음)
    pub pending_max: usize,
    /// IP 하나의 핸드셰이크·로그인 중 연결 수 상한
    pub pending_per_ip: usize,
    /// IP 하나가 `conn_window` 안에 새로 열 수 있는 연결 수 (서버 목록 새로 고침·재접속은 한참 아래)
    pub conns_per_window: usize,
    pub conn_window: Duration,
    /// 상태 핑·핸드셰이크 단계 전체 제한 시간 (정품 ReadTimeoutHandler 30초 — 한 바이트씩 흘려 보내도 이 안에 끝나야 함)
    pub handshake_deadline: Duration,
    /// 로그인 전 단계 패킷 길이 상한 (핸드셰이크 ~1 KiB, 암호화 응답 ~300 B)
    pub pre_play_frame: i32,
    /// 놀이 단계 받는 패킷: 7초 창에 이 개수를 넘으면 끊음 (Paper packet-limiter 기본 500/s × 7초)
    pub packets_per_window: usize,
    /// 7초 창 받는 바이트 상한
    pub bytes_per_window: usize,
    pub packet_window: Duration,
    /// 루프백(127.0.0.1·::1)은 IP당 한도를 빼고 본다 (싱글·LAN 이어주기·같은 컴퓨터 프록시는 전부 루프백이라 한 IP 로 보인다).
    /// 전체 한도(pending_max)·패킷 속도는 그대로
    pub exempt_loopback: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            pending_max: 128,
            pending_per_ip: 8,
            conns_per_window: 30,
            conn_window: Duration::from_secs(10),
            handshake_deadline: Duration::from_secs(30),
            pre_play_frame: 32 * 1024,
            packets_per_window: 3500,
            bytes_per_window: 32 << 20,
            packet_window: Duration::from_secs(7),
            exempt_loopback: true,
        }
    }
}

#[derive(Default)]
struct Gate {
    pending: usize,
    per_ip: std::collections::HashMap<std::net::IpAddr, (usize, Instant, usize)>,
}

/// 받아 둔 놀이 전 연결 하나 (떨어질 때 한도에서 뺀다)
struct Slot {
    info: Arc<Info>,
    ip: std::net::IpAddr,
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Ok(mut g) = self.info.gate.lock() {
            g.pending = g.pending.saturating_sub(1);
            if let Some(e) = g.per_ip.get_mut(&self.ip) {
                e.0 = e.0.saturating_sub(1);
            }
        }
    }
}

impl Info {
    pub fn new(motd: String, max_players: usize) -> Info {
        Info { motd, max_players, online: AtomicUsize::new(0), stop: AtomicBool::new(false), auth: None, compression: proto::COMPRESSION, login_ticks: 600, port: std::sync::atomic::AtomicU16::new(0), ver: crate::ver::SrvVer::V1_8_9, limits: Limits::default(), gate: Default::default() }
    }
    /// 새 연결을 받아도 되나 (한도 안이면 자리를 하나 잡는다)
    fn admit(&self, ip: std::net::IpAddr) -> bool {
        let Ok(mut g) = self.gate.lock() else { return false };
        let now = Instant::now();
        let l = &self.limits;
        if g.per_ip.len() > 4096 {
            let w = l.conn_window;
            g.per_ip.retain(|_, e| e.0 > 0 || now.duration_since(e.1) < w);
        }
        if g.pending >= l.pending_max {
            return false;
        }
        let e = g.per_ip.entry(ip).or_insert((0, now, 0));
        if now.duration_since(e.1) >= l.conn_window {
            e.1 = now;
            e.2 = 0;
        }
        if !(l.exempt_loopback && ip.is_loopback()) && (e.0 >= l.pending_per_ip || e.2 >= l.conns_per_window) {
            return false;
        }
        e.0 += 1;
        e.2 += 1;
        g.pending += 1;
        true
    }
}

/// 소켓 읽기 + 마감 시각 (넘으면 TimedOut). 마감이 없으면 소켓 기본 그대로 (놀이 단계)
pub struct DeadlineRead {
    pub inner: TcpStream,
    pub deadline: Option<Instant>,
}

impl io::Read for DeadlineRead {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(d) = self.deadline {
            let left = d.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "마감 넘김"));
            }
            self.inner.set_read_timeout(Some(left))?;
        }
        self.inner.read(buf)
    }
}

/// 듣기 시작. (실제 포트, 새 연결 받는 곳)
pub fn listen(bind: &str, port: u16, info: Arc<Info>) -> io::Result<(u16, Receiver<NewConn>, TcpListener)> {
    let listener = TcpListener::bind((bind, port))?;
    let port = listener.local_addr()?.port();
    info.port.store(port, Ordering::SeqCst);
    let (tx, rx) = mpsc::channel();
    let l2 = listener.try_clone()?;
    l2.set_nonblocking(true)?;
    std::thread::Builder::new().name("isrv-accept".into()).spawn(move || {
        while !info.stop.load(Ordering::Relaxed) {
            match l2.accept() {
                Ok((s, addr)) => {
                    // isrvsec: 한도 밖이면 스레드를 만들지 않고 바로 닫는다
                    if !info.admit(addr.ip()) {
                        let _ = s.shutdown(Shutdown::Both);
                        continue;
                    }
                    let tx = tx.clone();
                    let info = info.clone();
                    let slot = Slot { info: info.clone(), ip: addr.ip() };
                    let _ = std::thread::Builder::new().name("isrv-login".into()).spawn(move || {
                        let _slot = slot;
                        let _ = s.set_nonblocking(false);
                        if let Err(e) = handshake(s, &info, &tx) {
                            if e.kind() != io::ErrorKind::UnexpectedEof {
                                eprintln!("[isrv] 접속 처리 실패: {e}");
                            }
                        }
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    })?;
    Ok((port, rx, listener))
}

/// 쓰기 스레드: 메시지 하나를 프레임해 buf 에 (Batch 는 순서대로 펼친다). 돌려주는 값 = 보낸 뒤 닫기
fn emit(m: Msg, down: &mut Option<Box<dyn crate::ver::WireDown>>, buf: &mut Vec<u8>, thr: i32) -> bool {
    let mut close = false;
    if let Msg::Batch(v) = m {
        for m in v {
            close |= emit(m, down, buf, thr);
        }
        return close;
    }
    match (m, down.as_mut()) {
        (Msg::Batch(_), _) => unreachable!(),
        (Msg::Packet(b), None) => buf.extend(proto::frame(&b, thr)),
        (Msg::Shared(b), None) => buf.extend(proto::frame(&b, thr)),
        (Msg::PacketParts(head, parts), None) => buf.extend(proto::frame_parts(&head, &parts, thr)),
        (Msg::Close(b), None) => {
            buf.extend(proto::frame(&b, thr));
            close = true;
        }
        (Msg::Packet(b), Some(d)) => d.down(&b).iter().for_each(|p| buf.extend(proto::frame(p, thr))),
        (Msg::Shared(b), Some(d)) => d.down(&b).iter().for_each(|p| buf.extend(proto::frame(p, thr))),
        (Msg::PacketParts(head, parts), Some(d)) => {
            let mut b = head;
            parts.iter().for_each(|p| b.extend_from_slice(p));
            d.down(&b).iter().for_each(|p| buf.extend(proto::frame(p, thr)));
        }
        (Msg::Close(b), Some(d)) => {
            d.down(&b).iter().for_each(|p| buf.extend(proto::frame(p, thr)));
            close = true;
        }
        (Msg::Framed(b, c), _) => {
            buf.extend(b);
            close |= c;
        }
    }
    close
}

/// 로그인 단계 쓰기 (켜졌으면 암호화)
fn put(ws: &mut TcpStream, enc: &mut Option<Cfb8>, mut bytes: Vec<u8>) -> io::Result<()> {
    if let Some(e) = enc {
        e.encrypt(&mut bytes);
    }
    ws.write_all(&bytes)
}

/// lo.a(String): S00 Disconnect (압축 없는 프레임) 후 닫기
fn refuse(ws: &mut TcpStream, enc: &mut Option<Cfb8>, why: &str) -> io::Result<()> {
    refuse_json(ws, enc, &proto::chat_json(why))
}

/// 이미 JSON 인 사유로 S00 Disconnect (1.12.2 번역 문장 등 — SrvVer::outdated)
fn refuse_json(ws: &mut TcpStream, enc: &mut Option<Cfb8>, json: &str) -> io::Result<()> {
    let mut o = Out::id(0x00);
    o.string(json);
    put(ws, enc, proto::frame(&o.0, -1))?;
    let _ = ws.flush();
    let _ = ws.shutdown(Shutdown::Both);
    Ok(())
}

const TOO_LONG: &str = "Took too long to log in";

fn timed_out(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
}

fn handshake(s: TcpStream, info: &Info, tx: &Sender<NewConn>) -> io::Result<()> {
    s.set_nodelay(true)?;
    // isrvsec: 핸드셰이크·상태 단계 전체 마감 (예전엔 읽기마다 30초라 한 바이트씩 흘리면 끝없이 붙잡혔다)
    let hs_deadline = Instant::now() + info.limits.handshake_deadline;
    let mut rd = BufReader::new(CryptRead { inner: DeadlineRead { inner: s.try_clone()?, deadline: Some(hs_deadline) }, dec: None });
    let mut ws = s.try_clone()?;
    // 쓰기도 마감 (상대가 안 읽으면 write 가 영영 막힌다)
    ws.set_write_timeout(Some(info.limits.handshake_deadline))?;
    let pre = info.limits.pre_play_frame;
    let hs = proto::read_packet_max(&mut rd, -1, pre)?;
    let mut b = Buf::new(&hs);
    if b.varint()? != 0x00 {
        return Ok(());
    }
    let protocol = b.varint()?;
    let _addr = b.string(255)?;
    let _port = b.u16()?;
    let next = b.varint()?;
    match next {
        1 => {
            // lp: C00 상태 요청 → S00 JSON, C01 핑 → S01 같은 값. 두 번째 C00 이면 lp.a(jv) `if (this.d) close("Status request has been handled.")`
            // (예전엔 C00 를 몇 번이든 다시 받아 응답했다 — 한 연결로 끝없이 JSON 을 뽑을 수 있었음)
            let mut answered = false;
            loop {
                let p = proto::read_packet_max(&mut rd, -1, pre)?;
                let mut b = Buf::new(&p);
                match b.varint()? {
                    0x00 if answered => return Ok(()),
                    0x00 => {
                        answered = true;
                        let json = serde_json::json!({
                            "version": { "name": info.ver.name(), "protocol": info.ver.protocol() },
                            "players": { "max": info.max_players, "online": info.online.load(Ordering::Relaxed), "sample": [] },
                            "description": { "text": info.motd },
                        });
                        let mut o = Out::id(0x00);
                        o.string(&json.to_string());
                        ws.write_all(&proto::frame(&o.0, -1))?;
                    }
                    0x01 => {
                        let v = b.i64()?;
                        let mut o = Out::id(0x01);
                        o.i64(v);
                        ws.write_all(&proto::frame(&o.0, -1))?;
                        return Ok(());
                    }
                    _ => return Ok(()),
                }
            }
        }
        2 => {
            let mut enc: Option<Cfb8> = None;
            // ln.a(jc): 번호가 다르면 Login Start 를 기다리지 않고 바로 Disconnect (문구·형식은 버전마다 — SrvVer::outdated)
            if let Some(why) = info.ver.outdated(protocol) {
                return refuse_json(&mut ws, &mut enc, &why);
            }
            // lo 가 만들어진 때부터 틱을 센다 (lo.c(): h++ == 600). 서버 틱 대신 같은 길이의 벽시계 (600틱 × 50ms)
            let deadline = Instant::now() + Duration::from_millis(info.login_ticks as u64 * 50);
            let left = || deadline.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            // isrvsec: 로그인 마감은 읽기 하나가 아니라 전체 (한 바이트씩 흘려도 600틱이면 끝)
            rd.get_mut().inner.deadline = Some(deadline);
            let p = match proto::read_packet_max(&mut rd, -1, pre) {
                Ok(p) => p,
                Err(e) if timed_out(&e) => return refuse(&mut ws, &mut enc, TOO_LONG),
                Err(e) => return Err(e),
            };
            let mut b = Buf::new(&p);
            // lo.a(jl): Validate.validState(… "Unexpected hello packet") — 다른 패킷이면 예외 → 그냥 닫힘
            if b.varint()? != 0x00 {
                return Ok(());
            }
            let name = b.string(16)?;
            // 정품 1.8.9 서버는 이름 글자를 검사하지 않는다. 오프라인 서버에서 이상한 이름(파일명·명령 깨짐)을 막으려 둔 월식 검사
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return refuse(&mut ws, &mut enc, "Invalid username");
            }
            let (uuid, name, properties) = match &info.auth {
                None => (crate::level::offline_uuid(&name), name, Vec::new()),
                Some(auth) => {
                    // S01 Encryption Request: 서버 ID "" (lo.j), 공개키 X.509 DER, 검증 토큰 4바이트 (jh)
                    let token = crate::crypt::verify_token();
                    // 형식은 버전마다 (1.7.10 jt: 배열 길이 short) — SrvVer::enc_request
                    let req = info.ver.enc_request("", &auth.keys.public_der, &token);
                    put(&mut ws, &mut enc, proto::frame(&req, -1))?;
                    let p = match proto::read_packet_max(&mut rd, -1, pre) {
                        Ok(p) => p,
                        Err(e) if timed_out(&e) => return refuse(&mut ws, &mut enc, TOO_LONG),
                        Err(e) => return Err(e),
                    };
                    let mut b = Buf::new(&p);
                    // lo.a(jm): Validate.validState(g == b, "Unexpected key packet")
                    if b.varint()? != 0x01 {
                        return Ok(());
                    }
                    // 1.7.10 jx: 배열 길이 short — SrvVer::enc_response
                    let (secret_ct, token_ct) = info.ver.enc_response(&mut b)?;
                    // Arrays.equals(e, ng.b(개인키, 토큰)) 아니면 IllegalStateException("Invalid nonce!") → exceptionCaught → 패킷 없이 닫힘
                    if auth.keys.decrypt(&token_ct).as_deref() != Some(&token[..]) {
                        eprintln!("[isrv] {name} 로그인 끊음: Invalid nonce!");
                        let _ = ws.shutdown(Shutdown::Both);
                        return Ok(());
                    }
                    // ng.a(PrivateKey, byte[]) → SecretKeySpec(.., "AES"). 128비트만 받는다 (정품 클라는 항상 16바이트)
                    let Some(key) = auth.keys.decrypt(&secret_ct).and_then(|k| <[u8; 16]>::try_from(k.as_slice()).ok()) else {
                        eprintln!("[isrv] {name} 로그인 끊음: 공유키를 풀 수 없음");
                        let _ = ws.shutdown(Shutdown::Both);
                        return Ok(());
                    };
                    // ek.a(SecretKey): 양방향 암호화 켜기. 클라는 응답 뒤 아무것도 보내지 않고 기다리므로 버퍼는 비어 있어야 한다
                    if !rd.buffer().is_empty() {
                        return Ok(());
                    }
                    rd.get_mut().dec = Some(Cfb8::new(&key));
                    enc = Some(Cfb8::new(&key));
                    // "User Authenticator #n" 스레드: hasJoinedServer(GameProfile(null, 이름), 서버 해시)
                    let hash = crate::crypt::server_hash("", &key, &auth.keys.public_der);
                    let (rtx, rrx) = mpsc::channel();
                    {
                        let (base, name) = (auth.session.clone(), name.clone());
                        std::thread::Builder::new().name("isrv-auth".into()).spawn(move || {
                            let _ = rtx.send(crate::online::has_joined(&base, &name, &hash));
                        })?;
                    }
                    match rrx.recv_timeout(left()) {
                        Ok(Ok(prof)) => {
                            eprintln!("[isrv] UUID of player {} is {}", prof.name, crate::level::uuid_string(prof.uuid));
                            (prof.uuid, prof.name, prof.properties)
                        }
                        Ok(Err(f)) => {
                            match &f {
                                crate::online::AuthFail::NotVerified => eprintln!("[isrv] Username '{name}' tried to join with an invalid session"),
                                crate::online::AuthFail::Unavailable(e) => eprintln!("[isrv] Couldn't verify username because servers are unavailable ({e})"),
                            }
                            return refuse(&mut ws, &mut enc, f.message());
                        }
                        Err(_) => return refuse(&mut ws, &mut enc, TOO_LONG),
                    }
                }
            };
            // 놀이 상태: 읽기 시간 제한은 서버가 직접 본다 (일시정지 중에 끊기지 않게)
            rd.get_mut().inner.deadline = None;
            s.set_read_timeout(None)?;
            // isrvsec: 쓰기 하나가 30초 넘게 막히면 (클라가 안 읽음) 끊는다 — 정품 ReadTimeoutHandler 와 같은 30초
            ws.set_write_timeout(Some(Duration::from_secs(30)))?;
            let thr = info.compression;
            // ---- 버전 사슬 ---- 1.8.9 가 아니면 놀이 패킷을 연결마다 고쳐 쓴다 (1.7.10 v1710::Down/up · 1.12.2 v1122::wire::S2c/C2s)
            let (wire_down, wire_up) = info.ver.wire().unzip();
            let closed = Arc::new(AtomicBool::new(false));
            let (otx, orx) = mpsc::channel::<Msg>();
            let (itx, irx) = mpsc::channel::<Vec<u8>>();
            let queued = Arc::new(AtomicUsize::new(0));
            {
                let closed = closed.clone();
                let queued = queued.clone();
                let mut ws = ws;
                let mut enc = enc;
                // ---- 버전 사슬 ---- 연결마다 와이어 번역기 짝 (SrvVer::wire). 1.8.9 는 None — 번역 없이 그대로
                let mut down = wire_down;
                std::thread::Builder::new().name("isrv-write".into()).spawn(move || {
                    while let Ok(m) = orx.recv() {
                        let mut buf = Vec::new();
                        let mut close = false;
                        let mut next = Some(m);
                        while let Some(m) = next.take() {
                            let n = queued_len(&m);
                            let _ = queued.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |q| Some(q.saturating_sub(n)));
                            close |= emit(m, &mut down, &mut buf, thr);
                            if !close {
                                next = orx.try_recv().ok();
                            }
                        }
                        // prepender 뒤 "encrypt" — 가장 바깥
                        if let Some(e) = &mut enc {
                            e.encrypt(&mut buf);
                        }
                        if ws.write_all(&buf).is_err() || close {
                            let _ = ws.flush();
                            let _ = ws.shutdown(Shutdown::Both);
                            closed.store(true, Ordering::Relaxed);
                            break;
                        }
                    }
                })?;
            }
            {
                let closed = closed.clone();
                let mut up = wire_up;
                let kick_tx = otx.clone();
                let lim = info.limits.clone();
                std::thread::Builder::new().name("isrv-read".into()).spawn(move || {
                    // isrvsec: 받는 패킷 속도 (7초 창). 넘으면 S40 뒤 닫는다 — 서버 틱이 1000개씩만 꺼내므로 inbox 가 끝없이 쌓이지 않게
                    let mut rate = Rate::new(lim.packet_window);
                    loop {
                        match proto::read_packet(&mut rd, thr) {
                            Ok(p) => {
                                if !rate.add(p.len(), lim.packets_per_window, lim.bytes_per_window) {
                                    eprintln!("[isrv] 패킷 폭주로 끊음 ({} 개 / {} 바이트, {:?} 창)", rate.n, rate.bytes, lim.packet_window);
                                    let mut o = Out::id(0x40);
                                    o.string(&proto::chat_json("Too many packets"));
                                    let _ = kick_tx.send(Msg::Close(o.0));
                                    break;
                                }
                                // ---- 버전 사슬 ---- 받은 그 버전 패킷 → 1.8 본문. 버림(None)은 건너뛰고, 형식이 틀리면 정품처럼 끊는다
                                let p = match up.as_mut() {
                                    Some(t) => match t.up(&p) {
                                        Ok(Some(p)) => p,
                                        Ok(None) => continue,
                                        Err(_) => break,
                                    },
                                    None => p,
                                };
                                if itx.send(p).is_err() {
                                    break;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    closed.store(true, Ordering::Relaxed);
                })?;
            }
            let ip = s.peer_addr().map(|a| a.ip().to_string()).unwrap_or_default();
            let _ = tx.send(NewConn { name, ip, uuid, properties, conn: Conn { out: otx, inbox: irx, closed, stream: Some(s), threshold: thr, pending: Default::default(), queued } });
            Ok(())
        }
        _ => Ok(()),
    }
}

/// 받은 패킷 세기 — 창 하나 (창이 끝나면 새로 센다. 창 경계에 걸친 폭주는 최대 두 배까지 통과 — 그래도 상한 있음)
struct Rate {
    start: Instant,
    window: Duration,
    n: usize,
    bytes: usize,
}

impl Rate {
    fn new(window: Duration) -> Rate {
        Rate { start: Instant::now(), window, n: 0, bytes: 0 }
    }
    /// 참 = 한도 안
    fn add(&mut self, len: usize, max_n: usize, max_bytes: usize) -> bool {
        let now = Instant::now();
        if now.duration_since(self.start) >= self.window {
            self.start = now;
            self.n = 0;
            self.bytes = 0;
        }
        self.n += 1;
        self.bytes += len;
        self.n <= max_n && self.bytes <= max_bytes
    }
}
