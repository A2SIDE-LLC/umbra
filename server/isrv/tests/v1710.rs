//! 1.7.10 서버 (eklise-version=1.7.10) 끝에서 끝: 소켓으로 프로토콜 5 클라 흉내를 내서 붙는다.
//! 1.7 바이트는 1.7.10 패킷 클래스 순서대로 손으로 쓰고 읽는다 (docs/lanes/isrv-versions.md, 클라 레인 표 docs/lanes/v1710.md).
mod common;
use common::tmp;
use mc189_isrv::proto::{self, Buf, Out};
use mc189_isrv::{start, NewWorld, Options};
use std::io::{BufReader, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

fn opts(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "시험17".into(), seed: 42, game_mode: 0, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 3;
    o.host = Some("host".into());
    o.props.ver = mc189_isrv::ver::SrvVer::V1_7_10;
    o
}

fn hs(port: u16, proto_no: i32, next: i32) -> TcpStream {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut h = Out::id(0);
    h.varint(proto_no).string("127.0.0.1").u16(port).varint(next);
    s.write_all(&proto::frame(&h.0, -1)).unwrap();
    s
}

struct Bot17 {
    ws: TcpStream,
    rd: BufReader<TcpStream>,
    log: Vec<Vec<u8>>,
    /// (x,y,z) → id<<4|meta (청크·블록 바꿈에서)
    blocks: std::collections::HashMap<(i32, i32, i32), u16>,
    chat: Vec<String>,
    pos: Option<(f64, f64, f64)>,
}

impl Bot17 {
    fn send(&mut self, o: Out) {
        self.ws.write_all(&proto::frame(&o.0, -1)).unwrap();
    }
    fn pump(&mut self, secs: f64) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        self.rd.get_ref().set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        while Instant::now() < end {
            match proto::read_packet(&mut self.rd, -1) {
                Ok(p) => self.absorb(p),
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(e) => panic!("끊김: {e}"),
            }
        }
    }
    fn until(&mut self, secs: f64, f: impl Fn(&Bot17) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            if f(self) {
                return true;
            }
            self.pump(0.05);
        }
        f(self)
    }
    fn absorb(&mut self, p: Vec<u8>) {
        let mut b = Buf::new(&p);
        let id = b.varint().unwrap();
        match id {
            // gw: int 키 → jc int 그대로 답
            0x00 => {
                let k = b.i32().unwrap();
                let mut o = Out::id(0);
                o.i32(k);
                self.send(o);
            }
            0x02 => self.chat.push(b.string(32767).unwrap()),
            // fu: x, y(눈), z, yaw, pitch, onGround → 1.7 클라 bjb.a(fu): jf(x, minY, posY, z, yaw, pitch, og)
            0x08 => {
                let (x, y, z) = (b.f64().unwrap(), b.f64().unwrap(), b.f64().unwrap());
                let (yaw, pitch) = (b.f32().unwrap(), b.f32().unwrap());
                let og = b.bool().unwrap();
                assert_eq!(b.left(), 0, "S08 길이");
                let feet = y - 1.62f32 as f64;
                self.pos = Some((x, feet, z));
                let mut o = Out::id(0x06);
                o.f64(x).f64(feet).f64(y).f64(z).f32(yaw).f32(pitch).bool(og);
                self.send(o);
            }
            // gh: int x, ubyte y, int z, varint id, ubyte meta
            0x23 => {
                let (x, y, z) = (b.i32().unwrap(), b.u8().unwrap() as i32, b.i32().unwrap());
                let id = b.varint().unwrap() as u16;
                let m = b.u8().unwrap() as u16;
                self.blocks.insert((x, y, z), id << 4 | m);
            }
            0x21 => {
                let (cx, cz) = (b.i32().unwrap(), b.i32().unwrap());
                let full = b.bool().unwrap();
                let (mask, add) = (b.u16().unwrap(), b.u16().unwrap());
                let n = b.i32().unwrap() as usize;
                let raw = inflate(b.take(n).unwrap());
                if !(full && mask == 0) {
                    self.col(cx, cz, mask, add, true, &raw);
                }
            }
            // gz: short 수, int 길이, bool 하늘빛, zlib, (int, int, ushort, ushort)×n
            0x26 => {
                let cnt = b.i16().unwrap() as usize;
                let n = b.i32().unwrap() as usize;
                let sky = b.bool().unwrap();
                let raw = inflate(b.take(n).unwrap());
                let mut p = 0;
                for _ in 0..cnt {
                    let (cx, cz, mask, add) = (b.i32().unwrap(), b.i32().unwrap(), b.u16().unwrap(), b.u16().unwrap());
                    let k = mask.count_ones() as usize;
                    let len = 8192 * k + if sky { 2048 * k } else { 0 } + 2048 * add.count_ones() as usize + 256;
                    self.col(cx, cz, mask, add, sky, &raw[p..p + len]);
                    p += len;
                }
                assert_eq!(b.left(), 0);
            }
            _ => {}
        }
        self.log.push(p);
    }
    /// 1.7 열 (gx.a 순서) → 블록 표
    fn col(&mut self, cx: i32, cz: i32, mask: u16, _add: u16, _sky: bool, d: &[u8]) {
        let ys: Vec<i32> = (0..16).filter(|y| mask & (1 << y) != 0).collect();
        let k = ys.len();
        for (si, &sy) in ys.iter().enumerate() {
            for i in 0..4096 {
                let id = d[si * 4096 + i] as u16;
                let m = (d[k * 4096 + si * 2048 + (i >> 1)] >> ((i & 1) * 4)) as u16 & 15;
                if id != 0 {
                    self.blocks.insert((cx * 16 + (i & 15) as i32, sy * 16 + (i >> 8) as i32, cz * 16 + ((i >> 4) & 15) as i32), id << 4 | m);
                }
            }
        }
    }
    fn chat_send(&mut self, s: &str) {
        let mut o = Out::id(0x01);
        o.string(s);
        self.send(o);
    }
    fn has(&self, id: u8) -> bool {
        self.log.iter().any(|p| p[0] == id)
    }
}

fn inflate(z: &[u8]) -> Vec<u8> {
    let mut o = Vec::new();
    flate2::read::ZlibDecoder::new(z).read_to_end(&mut o).unwrap();
    o
}

#[test]
fn v1710_status_login_play() {
    let dir = tmp("v1710");
    let h = start(opts(&dir)).unwrap();
    // 상태 핑: 1.7.10 / 5
    let mut s = hs(h.port, 5, 1);
    s.write_all(&proto::frame(&Out::id(0).0, -1)).unwrap();
    let p = proto::read_packet(&mut s, -1).unwrap();
    let json = Buf::new(&p[1..]).string(32767).unwrap();
    assert!(json.contains("\"protocol\":5") && json.contains("\"name\":\"1.7.10\""), "{json}");
    // 1.8.9 클라(47) → nl.a(jp) 거절 문구
    let mut s = hs(h.port, 47, 2);
    let p = proto::read_packet(&mut s, -1).unwrap();
    assert_eq!(p[0], 0x00);
    let why = Buf::new(&p[1..]).string(32767).unwrap();
    assert!(why.contains("Outdated server! I'm still on 1.7.10"), "{why}");
    // 1.7.10 로그인: 압축 설정(S03) 없이 바로 성공(js: UUID 문자열·이름)
    let mut s = hs(h.port, 5, 2);
    let mut ls = Out::id(0);
    ls.string("host");
    s.write_all(&proto::frame(&ls.0, -1)).unwrap();
    let mut rd = BufReader::new(s.try_clone().unwrap());
    let p = proto::read_packet(&mut rd, -1).unwrap();
    let mut b = Buf::new(&p);
    assert_eq!(b.varint().unwrap(), 0x02, "로그인 성공이 첫 패킷 (S03 없음)");
    assert_eq!(b.string(36).unwrap().len(), 36);
    assert_eq!(b.string(16).unwrap(), "host");
    let mut bot = Bot17 { ws: s, rd, log: Vec::new(), blocks: Default::default(), chat: Vec::new(), pos: None };
    // 입장: hd JoinGame (끝 reducedDebugInfo 없음)
    assert!(bot.until(10.0, |b| b.has(0x01) && b.pos.is_some() && b.blocks.len() > 1000), "입장·청크·위치");
    let join = bot.log.iter().find(|p| p[0] == 0x01).unwrap();
    assert_eq!(join.len(), 1 + 4 + 1 + 1 + 1 + 1 + 1 + 4, "hd 길이: {join:?}");
    assert!(!bot.has(0x41) && !bot.has(0x44) && !bot.has(0x46), "1.8 전용 패킷 없음");
    // 평지: y0 기반암, y3 잔디
    assert_eq!(bot.blocks.get(&(5, 0, 5)), Some(&(7 << 4)));
    assert_eq!(bot.blocks.get(&(5, 3, 5)), Some(&(2 << 4)));
    let (x, y, z) = bot.pos.unwrap();
    assert!((y - 4.0).abs() < 1e-6, "스폰 발 높이 {y}");
    // 걷기 (C04: x, minY, stance, z, og) — 킥 없이
    for i in 1..=10 {
        let nx = x + i as f64 * 0.2;
        let mut o = Out::id(0x04);
        o.f64(nx).f64(y).f64(y + 1.62).f64(z).bool(true);
        bot.send(o);
        bot.pump(0.05);
    }
    // 크리에이티브·돌 놓기 (jm 슬롯 1.7 + jo 놓기)
    bot.chat_send("/gamemode 1");
    assert!(bot.until(3.0, |b| b.has(0x2B)), "게임 상태 바뀜");
    let mut o = Out::id(0x10);
    o.i16(36).i16(1).i8(64).i16(0).i16(-1);
    bot.send(o);
    bot.pump(0.3);
    let (px, pz) = ((x + 2.0).floor() as i32, z.floor() as i32 + 2);
    let mut o = Out::id(0x08);
    o.i32(px).u8(3).i32(pz).u8(1).i16(1).i8(64).i16(0).i16(-1).u8(8).u8(16).u8(8);
    bot.send(o);
    assert!(bot.until(3.0, |b| b.blocks.get(&(px, 4, pz)) == Some(&(1 << 4))), "놓은 돌이 1.7 S23 으로 옴");
    // 부수기 (크리에이티브: 시작 하나로)
    let mut o = Out::id(0x07);
    o.u8(0).i32(px).u8(4).i32(pz).u8(1);
    bot.send(o);
    assert!(bot.until(3.0, |b| b.blocks.get(&(px, 4, pz)) == Some(&0)), "부순 칸 = 공기");
    // 1.7 에 없는 명령 = 모르는 명령, 없는 몹 = 소환 실패, 없는 블록 = 이름 없음
    bot.chat_send("/title host title {\"text\":\"x\"}");
    assert!(bot.until(3.0, |b| b.chat.iter().any(|c| c.contains("commands.generic.notFound"))), "{:?}", bot.chat);
    bot.chat_send("/summon Rabbit");
    assert!(bot.until(3.0, |b| b.chat.iter().any(|c| c.contains("commands.summon.failed"))), "{:?}", bot.chat);
    bot.chat_send("/summon Pig");
    assert!(bot.until(3.0, |b| b.chat.iter().any(|c| c.contains("commands.summon.success")) && b.has(0x0F)), "{:?}", bot.chat);
    bot.chat_send("/setblock ~ ~ ~ slime");
    assert!(bot.until(3.0, |b| b.chat.iter().any(|c| c.contains("\"commands.give.notFound\""))), "{:?}", bot.chat);
    // 채팅 (위치 byte 없는 gj)
    bot.chat_send("안녕 1.7");
    assert!(bot.until(3.0, |b| b.chat.iter().any(|c| c.contains("안녕 1.7"))), "{:?}", bot.chat);
    // 오래 붙어 있기: 킵얼라이브(int) 답이 맞으면 안 끊긴다
    bot.pump(2.0);
    assert!(!bot.has(0x40), "끊김: {:?}", bot.log.iter().find(|p| p[0] == 0x40));
    h.stop();
}
