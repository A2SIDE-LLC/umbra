//! **isrvsec** 진짜 소켓으로 붙는 악성 클라 시험 (127.0.0.1 의 우리 시험 서버만). 연결 단계 한도·상태 핑·패킷 폭주·압축 폭탄.
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::{self, Out};
use mc189_isrv::{start, NewWorld, Options};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

fn flat(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "보안".into(), seed: 7, game_mode: 0, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 1 });
    o.view_distance = 2;
    o
}

/// 소켓이 닫혔나 (읽기가 0 바이트 또는 끊김 오류) — `secs` 안에
fn closed_within(s: &mut TcpStream, secs: f64) -> bool {
    s.set_read_timeout(Some(Duration::from_secs_f64(secs))).unwrap();
    let mut b = [0u8; 4096];
    let end = Instant::now() + Duration::from_secs_f64(secs);
    loop {
        match s.read(&mut b) {
            Ok(0) => return true,
            Ok(_) => {}
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return false,
            Err(_) => return true,
        }
        if Instant::now() > end {
            return false;
        }
    }
}

fn handshake(port: u16, next: i32) -> Vec<u8> {
    let mut hs = Out::id(0);
    hs.varint(47).string("127.0.0.1").u16(port).varint(next);
    proto::frame(&hs.0, -1)
}

/// lp.a(jv): 한 연결에서 상태 요청은 한 번 — 두 번째면 응답 없이 닫는다 (예전엔 끝없이 JSON 을 다시 줬다)
#[test]
fn status_request_only_once() {
    let dir = tmp("sec-status");
    let h = start(flat(&dir)).unwrap();
    let mut s = TcpStream::connect(("127.0.0.1", h.port)).unwrap();
    s.write_all(&handshake(h.port, 1)).unwrap();
    s.write_all(&proto::frame(&Out::id(0).0, -1)).unwrap();
    s.write_all(&proto::frame(&Out::id(0).0, -1)).unwrap();
    let mut rd = std::io::BufReader::new(s.try_clone().unwrap());
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let p = proto::read_packet(&mut rd, -1).unwrap();
    assert_eq!(p[0], 0x00);
    assert!(proto::read_packet(&mut rd, -1).is_err(), "두 번째 C00 에는 응답 없이 닫힘");
    h.stop();
}

/// 한 바이트씩 흘려 보내는 느린 연결 (slowloris): 핸드셰이크 단계 전체 마감에서 끊긴다
#[test]
fn slowloris_handshake_deadline() {
    let dir = tmp("sec-slow");
    let mut o = flat(&dir);
    o.limits.handshake_deadline = Duration::from_secs(2);
    let h = start(o).unwrap();
    let mut s = TcpStream::connect(("127.0.0.1", h.port)).unwrap();
    let hs = handshake(h.port, 2);
    let t = Instant::now();
    let mut cut = false;
    for b in hs.iter().cycle().take(40) {
        if s.write_all(&[*b]).is_err() {
            cut = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
        if t.elapsed() > Duration::from_secs(6) {
            break;
        }
    }
    let gone = cut || closed_within(&mut s, 1.0);
    assert!(gone, "느린 연결이 {:?} 넘게 살아 있음", t.elapsed());
    assert!(t.elapsed() < Duration::from_secs(6));
    h.stop();
}

/// 같은 IP 의 핸드셰이크 중 연결 수 한도 (스레드 고갈 막기). 자리가 비면 다시 받는다
#[test]
fn pending_per_ip_cap() {
    let dir = tmp("sec-pend");
    let mut o = flat(&dir);
    o.limits.exempt_loopback = false;
    o.limits.pending_per_ip = 3;
    let h = start(o).unwrap();
    let mut held: Vec<TcpStream> = (0..3).map(|_| TcpStream::connect(("127.0.0.1", h.port)).unwrap()).collect();
    std::thread::sleep(Duration::from_millis(300));
    let mut extra = TcpStream::connect(("127.0.0.1", h.port)).unwrap();
    assert!(closed_within(&mut extra, 2.0), "4번째는 바로 닫힘");
    for s in &mut held {
        assert!(!closed_within(s, 0.2), "앞의 3개는 아직 붙어 있음");
    }
    held.clear();
    std::thread::sleep(Duration::from_millis(500));
    // 비었으면 다시 들어온다 (상태 핑이 된다)
    let mut s = TcpStream::connect(("127.0.0.1", h.port)).unwrap();
    s.write_all(&handshake(h.port, 1)).unwrap();
    s.write_all(&proto::frame(&Out::id(0).0, -1)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut rd = std::io::BufReader::new(s);
    assert_eq!(proto::read_packet(&mut rd, -1).unwrap()[0], 0x00);
    h.stop();
}

/// 같은 IP 가 짧은 시간에 너무 많이 열면 (재접속 폭탄) 창이 지날 때까지 거절
#[test]
fn connect_rate_per_ip() {
    let dir = tmp("sec-rate");
    let mut o = flat(&dir);
    o.limits.exempt_loopback = false;
    o.limits.conns_per_window = 5;
    o.limits.conn_window = Duration::from_secs(2);
    let h = start(o).unwrap();
    let mut refused = 0;
    for _ in 0..10 {
        let mut s = TcpStream::connect(("127.0.0.1", h.port)).unwrap();
        s.write_all(&handshake(h.port, 1)).unwrap();
        s.write_all(&proto::frame(&Out::id(0).0, -1)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut rd = std::io::BufReader::new(s);
        if proto::read_packet(&mut rd, -1).is_err() {
            refused += 1;
        }
    }
    assert_eq!(refused, 5, "10번 중 5번 넘는 것은 거절");
    std::thread::sleep(Duration::from_millis(2200));
    assert!(common::status(h.port).contains("\"protocol\":47"), "창이 지나면 다시");
    h.stop();
}

/// 놀이 단계 패킷 폭주 → "Too many packets" 로 끊고, 서버는 다른 사람을 계속 받는다
#[test]
fn packet_flood_kicks() {
    let dir = tmp("sec-flood");
    let mut o = flat(&dir);
    o.limits.packets_per_window = 300;
    let h = start(o).unwrap();
    let mut bot = Bot::join(h.port, "flood");
    assert!(bot.until(10.0, |b| b.has(0x08)));
    let mut buf = Vec::new();
    for k in 0..2000 {
        let mut o = Out::id(0x00);
        o.varint(k);
        buf.extend(proto::frame(&o.0, 256));
    }
    let _ = bot.ws.write_all(&buf);
    assert!(bot.until(5.0, |b| b.log.iter().any(|p| p[0] == 0x40 && String::from_utf8_lossy(p).contains("Too many packets"))), "폭주 킥");
    let mut ok = Bot::join(h.port, "calm");
    assert!(ok.until(10.0, |b| b.has(0x08)), "서버는 살아 있다");
    h.stop();
}

/// 압축 폭탄 (선언 300 바이트, 풀면 64 MiB) → 그 연결만 끊기고 서버 메모리·틱은 그대로
#[test]
fn zlib_bomb_disconnects_only_sender() {
    let dir = tmp("sec-zbomb");
    let h = start(flat(&dir)).unwrap();
    let mut bot = Bot::join(h.port, "bomb");
    assert!(bot.until(10.0, |b| b.has(0x08)));
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    let zero = vec![0u8; 1 << 20];
    for _ in 0..64 {
        z.write_all(&zero).unwrap();
    }
    let comp = z.finish().unwrap();
    let mut inner = Vec::new();
    proto::put_varint(&mut inner, 300);
    inner.extend_from_slice(&comp);
    let mut f = Vec::new();
    proto::put_varint(&mut f, inner.len() as i32);
    f.extend_from_slice(&inner);
    let _ = bot.ws.write_all(&f);
    let t = Instant::now();
    assert!(closed_within(&mut bot.ws, 5.0), "폭탄을 보낸 연결은 닫힌다");
    assert!(t.elapsed() < Duration::from_secs(5));
    let ticks = h.ticks();
    std::thread::sleep(Duration::from_millis(500));
    assert!(h.ticks() > ticks + 3, "틱은 계속 돈다");
    let mut ok = Bot::join(h.port, "after");
    assert!(ok.until(10.0, |b| b.has(0x08)));
    h.stop();
}
