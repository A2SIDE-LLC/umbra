//! ---- isplug ---- 1.12.2(프로토콜 340) 시험 봇 — tests/v1122.rs 의 `Bot12` 를 그대로 옮긴 것 (그 파일은 s1122 레인 것이라 손대지 않았다).
//! isrv 와이어 코드를 쓰지 않고 정품 1.12.2 클라 패킷 형식을 직접 쓴다.
#![allow(dead_code)]
use mc189_isrv::proto::{self, Buf, Out};
use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

pub struct Bot12 {
    ws: TcpStream,
    rx: Receiver<Vec<u8>>,
    thr: i32,
    pub log: Vec<Vec<u8>>,
    pub eid: i32,
    pub dim: i32,
    pub pos: (f64, f64, f64),
    pub chunks: HashMap<(i32, i32), Vec<u16>>,
    pub blocks: HashMap<(i32, i32, i32), u16>,
    pub chat: Vec<String>,
    pub health: Option<(f32, i32, f32)>,
    pub keepalives: u32,
    pub teleports: Vec<i32>,
    pub players: Vec<i32>,
    pub sounds: Vec<i32>,
    pub slots: HashMap<i16, (i16, i8)>,
    pub kicked: Option<String>,
    /// 엔티티 → 받은 속성 (kv): 이름 → (기본, 수정자 수)
    pub attrs: HashMap<(i32, String), (f64, usize)>,
    /// 받은 엔티티 속도 (je 0x3E EntityVelocity): (엔티티, x, y, z) 1/8000 블록/틱
    pub vels: Vec<(i32, i16, i16, i16)>,
}

fn connect(addr: &str) -> TcpStream {
    let s = TcpStream::connect(addr).unwrap();
    s.set_nodelay(true).unwrap();
    s
}

pub fn status12(addr: &str) -> String {
    let mut s = connect(addr);
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut hs = Out::id(0);
    hs.varint(340).string("127.0.0.1").u16(25565).varint(1);
    s.write_all(&proto::frame(&hs.0, -1)).unwrap();
    s.write_all(&proto::frame(&Out::id(0).0, -1)).unwrap();
    let mut rd = BufReader::new(s.try_clone().unwrap());
    let p = proto::read_packet(&mut rd, -1).unwrap();
    let mut b = Buf::new(&p);
    assert_eq!(b.varint().unwrap(), 0);
    b.string(32767).unwrap()
}

/// 1.12.2 섹션 하나 (axp.a(gy): 비트 수 → 팔레트(≤8) → long 배열, qw 로 읽기)
fn read_section(b: &mut Buf) -> Vec<u16> {
    let bits = b.u8().unwrap() as usize;
    let (bits, pal) = if bits <= 8 {
        let bits = bits.max(4);
        let n = b.varint().unwrap();
        (bits, Some((0..n).map(|_| b.varint().unwrap() as u16).collect::<Vec<_>>()))
    } else {
        assert_eq!(b.varint().unwrap(), 0, "전역 팔레트 길이 0 (axu)");
        (13, None)
    };
    let n = b.varint().unwrap() as usize;
    assert_eq!(n, 4096 * bits / 64, "long 수");
    let longs: Vec<u64> = (0..n).map(|_| b.i64().unwrap() as u64).collect();
    (0..4096)
        .map(|i| {
            let bit = i * bits;
            let (w, o) = (bit / 64, bit % 64);
            let mut v = longs[w] >> o;
            if o + bits > 64 {
                v |= longs[w + 1] << (64 - o);
            }
            let v = (v & ((1 << bits) - 1)) as usize;
            match &pal {
                Some(p) => p[v],
                None => v as u16,
            }
        })
        .collect()
}

impl Bot12 {
    pub fn join(addr: &str, name: &str) -> Bot12 {
        let s = connect(addr);
        let mut ws = s.try_clone().unwrap();
        let mut hs = Out::id(0);
        hs.varint(340).string("127.0.0.1").u16(25565).varint(2);
        ws.write_all(&proto::frame(&hs.0, -1)).unwrap();
        let mut ls = Out::id(0);
        ls.string(name);
        ws.write_all(&proto::frame(&ls.0, -1)).unwrap();
        let mut rd = BufReader::new(s.try_clone().unwrap());
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut thr = -1;
        loop {
            let p = proto::read_packet(&mut rd, thr).unwrap();
            let mut b = Buf::new(&p);
            match b.varint().unwrap() {
                0x03 => thr = b.varint().unwrap(),
                0x02 => break,
                0x00 => panic!("로그인 거부: {}", b.string(32767).unwrap()),
                x => panic!("로그인 중 모르는 패킷 {x}"),
            }
        }
        s.set_read_timeout(None).unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(p) = proto::read_packet(&mut rd, thr) {
                if tx.send(p).is_err() {
                    break;
                }
            }
        });
        Bot12 { ws, rx, thr, log: vec![], eid: 0, dim: 0, pos: (0.0, 0.0, 0.0), chunks: HashMap::new(), blocks: HashMap::new(), chat: vec![], health: None, keepalives: 0, teleports: vec![], players: vec![], sounds: vec![], slots: HashMap::new(), kicked: None, attrs: HashMap::new(), vels: vec![] }
    }

    pub fn send(&mut self, o: Out) {
        let _ = self.ws.write_all(&proto::frame(&o.0, self.thr));
    }

    fn absorb(&mut self, p: Vec<u8>) {
        let mut b = Buf::new(&p);
        let id = b.varint().unwrap();
        match id {
            // jd KeepAlive long → lj
            0x1F => {
                let k = b.i64().unwrap();
                self.keepalives += 1;
                let mut o = Out::id(0x0B);
                o.i64(k);
                self.send(o);
            }
            0x23 => {
                self.eid = b.i32().unwrap();
                b.u8().unwrap();
                self.dim = b.i32().unwrap();
            }
            0x35 => self.dim = b.i32().unwrap(),
            0x0F => self.chat.push(b.string(32767).unwrap()),
            0x41 => self.health = Some((b.f32().unwrap(), b.varint().unwrap(), b.f32().unwrap())),
            // jq PosLook → ky 확인 + lk.b (정품 bie.a(jq) 순서)
            0x2F => {
                self.pos = (b.f64().unwrap(), b.f64().unwrap(), b.f64().unwrap());
                let (yaw, pitch) = (b.f32().unwrap(), b.f32().unwrap());
                let flags = b.u8().unwrap();
                assert_eq!(flags, 0, "isrv 는 절대 좌표만");
                let tp = b.varint().unwrap();
                self.teleports.push(tp);
                let mut o = Out::id(0x00);
                o.varint(tp);
                self.send(o);
                let mut o = Out::id(0x0E);
                o.f64(self.pos.0).f64(self.pos.1).f64(self.pos.2).f32(yaw).f32(pitch).bool(false);
                self.send(o);
            }
            0x05 => self.players.push(b.varint().unwrap()),
            0x49 => self.sounds.push(b.varint().unwrap()),
            0x1A => self.kicked = Some(b.string(32767).unwrap()),
            0x20 => {
                let (cx, cz) = (b.i32().unwrap(), b.i32().unwrap());
                let full = b.bool().unwrap();
                let mask = b.varint().unwrap();
                let n = b.varint().unwrap() as usize;
                let d = b.take(n).unwrap();
                let mut c = Buf::new(d);
                let mut blocks = if full { vec![0u16; 65536] } else { self.chunks.get(&(cx, cz)).cloned().unwrap_or_else(|| vec![0u16; 65536]) };
                for s in 0..16 {
                    if mask & (1 << s) != 0 {
                        let sec = read_section(&mut c);
                        blocks[s * 4096..(s + 1) * 4096].copy_from_slice(&sec);
                        c.take(2048).unwrap();
                        if self.dim == 0 {
                            c.take(2048).unwrap();
                        }
                    }
                }
                if full {
                    c.take(256).unwrap();
                }
                assert_eq!(c.left(), 0, "청크 데이터 남음");
                let tiles = b.varint().unwrap();
                assert!(tiles >= 0);
                self.chunks.insert((cx, cz), blocks);
            }
            0x1D => {
                let (cx, cz) = (b.i32().unwrap(), b.i32().unwrap());
                self.chunks.remove(&(cx, cz));
            }
            0x0B => {
                let pos = b.pos().unwrap();
                let s = b.varint().unwrap() as u16;
                self.blocks.insert(pos, s);
            }
            0x10 => {
                let (cx, cz) = (b.i32().unwrap(), b.i32().unwrap());
                let n = b.varint().unwrap();
                for _ in 0..n {
                    let xz = b.u8().unwrap();
                    let y = b.u8().unwrap() as i32;
                    let s = b.varint().unwrap() as u16;
                    self.blocks.insert((cx * 16 + (xz >> 4) as i32, y, cz * 16 + (xz & 15) as i32), s);
                }
            }
            0x16 => {
                let w = b.i8().unwrap();
                let s = b.i16().unwrap();
                let id = b.i16().unwrap();
                let c = if id >= 0 { b.i8().unwrap() } else { 0 };
                if w == 0 {
                    self.slots.insert(s, (id, c));
                }
            }
            0x4E => {
                let e = b.varint().unwrap();
                let n = b.i32().unwrap();
                for _ in 0..n {
                    let k = b.string(64).unwrap();
                    let base = b.f64().unwrap();
                    let m = b.varint().unwrap() as usize;
                    for _ in 0..m {
                        b.take(16 + 8 + 1).unwrap();
                    }
                    self.attrs.insert((e, k), (base, m));
                }
            }
            0x3E => {
                let e = b.varint().unwrap();
                self.vels.push((e, b.i16().unwrap(), b.i16().unwrap(), b.i16().unwrap()));
            }
            _ => {}
        }
        self.log.push(p);
    }

    pub fn until(&mut self, secs: f64, mut f: impl FnMut(&Bot12) -> bool) -> bool {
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
                Err(_) => return f(self),
            }
        }
    }

    pub fn pump(&mut self, secs: f64) {
        self.until(secs, |_| false);
    }

    pub fn block(&self, x: i32, y: i32, z: i32) -> Option<u16> {
        if let Some(s) = self.blocks.get(&(x, y, z)) {
            return Some(*s);
        }
        self.chunks.get(&(x >> 4, z >> 4)).map(|c| c[(y as usize) << 8 | ((z & 15) as usize) << 4 | (x & 15) as usize])
    }

    pub fn chat(&mut self, msg: &str) {
        let mut o = Out::id(0x02);
        o.string(msg);
        self.send(o);
    }

    /// lk.a Position (0x0D)
    pub fn moveto(&mut self, x: f64, y: f64, z: f64, on_ground: bool) {
        let mut o = Out::id(0x0D);
        o.f64(x).f64(y).f64(z).bool(on_ground);
        self.send(o);
        self.pos = (x, y, z);
    }

    /// lk.b PositionRotation (0x0E)
    pub fn movelook(&mut self, x: f64, y: f64, z: f64, yaw: f32, pitch: f32, on_ground: bool) {
        let mut o = Out::id(0x0E);
        o.f64(x).f64(y).f64(z).f32(yaw).f32(pitch).bool(on_ground);
        self.send(o);
        self.pos = (x, y, z);
    }

    /// 마지막으로 받은 내 속도
    pub fn my_vel(&self) -> Option<(i16, i16, i16)> {
        self.vels.iter().rev().find(|v| v.0 == self.eid).map(|v| (v.1, v.2, v.3))
    }

    /// lp Digging (0x14): 상태 varint
    pub fn dig(&mut self, status: i32, x: i32, y: i32, z: i32, face: u8) {
        let mut o = Out::id(0x14);
        o.varint(status).pos(x, y, z).u8(face);
        self.send(o);
    }

    /// ma TryUseItemOnBlock (0x1F): pos, 면 varint, 손 varint, 커서 float
    pub fn place(&mut self, x: i32, y: i32, z: i32, face: i32) {
        let mut o = Out::id(0x1F);
        o.pos(x, y, z).varint(face).varint(0).f32(0.5).f32(1.0).f32(0.5);
        self.send(o);
    }

    /// li UseEntity 때리기 (0x0A) + ly Animation 주손 (정품 1.12 bib.aA: 때리기 먼저, 휘두르기 끝)
    pub fn attack(&mut self, eid: i32) {
        let mut o = Out::id(0x0A);
        o.varint(eid).varint(1);
        self.send(o);
        let mut o = Out::id(0x1D);
        o.varint(0);
        self.send(o);
    }

    /// lv HeldItemChange (0x1A)
    pub fn hold(&mut self, s: i16) {
        let mut o = Out::id(0x1A);
        o.i16(s);
        self.send(o);
    }

    /// lq EntityAction (0x15)
    pub fn action(&mut self, a: i32) {
        let mut o = Out::id(0x15);
        o.varint(self.eid).varint(a).varint(0);
        self.send(o);
    }

    pub fn got(&self, id: u8) -> usize {
        self.log.iter().filter(|p| p.first() == Some(&id)).count()
    }
}
