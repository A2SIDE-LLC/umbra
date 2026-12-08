//! 시험용 1.8.9 프로토콜 클라 (헤드리스). 서버 패킷을 읽어 쌓아 두고, 킵얼라이브는 자동으로 답한다.
#![allow(dead_code)]

use mc189_isrv::proto::{self, Buf, Item, Out};
use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

pub struct Bot {
    pub ws: TcpStream,
    rx: Receiver<Vec<u8>>,
    pub log: Vec<Vec<u8>>,
    pub eid: i32,
    pub pos: (f64, f64, f64),
    /// (cx,cz) → 받은 청크 블록 (y<<8|z<<4|x)
    pub chunks: HashMap<(i32, i32), Vec<u16>>,
    pub blocks: HashMap<(i32, i32, i32), u16>,
    pub chat: Vec<String>,
    pub health: Option<(f32, i32)>,
    pub time: Option<(i64, i64)>,
    pub keepalives: u32,
    pub window: Vec<Option<Item>>,
    pub spawned: Vec<i32>,
    pub destroyed: Vec<i32>,
    pub collected: u32,
}

pub fn status(port: u16) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut hs = Out::id(0);
    hs.varint(47).string("127.0.0.1").u16(port).varint(1);
    s.write_all(&proto::frame(&hs.0, -1)).unwrap();
    s.write_all(&proto::frame(&Out::id(0).0, -1)).unwrap();
    let mut rd = BufReader::new(s.try_clone().unwrap());
    let p = proto::read_packet(&mut rd, -1).unwrap();
    let mut b = Buf::new(&p);
    assert_eq!(b.varint().unwrap(), 0);
    b.string(32767).unwrap()
}

/// 로그인 단계에서 거절되면 S00 사유 (정품 lo.b() → lx.a(SocketAddress, GameProfile) — 밴·화이트리스트·꽉 참), 들어가지면 None
pub fn login_refused(port: u16, name: &str) -> Option<String> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut hs = Out::id(0);
    hs.varint(47).string("127.0.0.1").u16(port).varint(2);
    s.write_all(&proto::frame(&hs.0, -1)).unwrap();
    let mut ls = Out::id(0);
    ls.string(name);
    s.write_all(&proto::frame(&ls.0, -1)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut rd = BufReader::new(s);
    let mut thr = -1;
    loop {
        let p = proto::read_packet(&mut rd, thr).ok()?;
        let mut b = Buf::new(&p);
        match b.varint().ok()? {
            0x00 => return b.string(32767).ok(),
            0x03 => thr = b.varint().ok()?,
            _ => return None,
        }
    }
}

impl Bot {
    pub fn join(port: u16, name: &str) -> Bot {
        let s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_nodelay(true).unwrap();
        let mut ws = s.try_clone().unwrap();
        let mut hs = Out::id(0);
        hs.varint(47).string("127.0.0.1").u16(port).varint(2);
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
        assert_eq!(thr, 256);
        s.set_read_timeout(None).unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(p) = proto::read_packet(&mut rd, 256) {
                if tx.send(p).is_err() {
                    break;
                }
            }
        });
        Bot { ws, rx, log: Vec::new(), eid: 0, pos: (0.0, 0.0, 0.0), chunks: HashMap::new(), blocks: HashMap::new(), chat: Vec::new(), health: None, time: None, keepalives: 0, window: vec![None; 45], spawned: Vec::new(), destroyed: Vec::new(), collected: 0 }
    }

    pub fn send(&mut self, o: Out) {
        self.ws.write_all(&proto::frame(&o.0, 256)).unwrap();
    }

    fn absorb(&mut self, p: Vec<u8>) {
        let mut b = Buf::new(&p);
        let id = b.varint().unwrap();
        match id {
            0x00 => {
                let k = b.varint().unwrap();
                self.keepalives += 1;
                let mut o = Out::id(0);
                o.varint(k);
                self.send(o);
            }
            0x01 => self.eid = b.i32().unwrap(),
            0x02 => self.chat.push(b.string(32767).unwrap()),
            0x03 => self.time = Some((b.i64().unwrap(), b.i64().unwrap())),
            0x06 => self.health = Some((b.f32().unwrap(), b.varint().unwrap())),
            0x08 => {
                self.pos = (b.f64().unwrap(), b.f64().unwrap(), b.f64().unwrap());
                let (yaw, pitch) = (b.f32().unwrap(), b.f32().unwrap());
                // 정품 클라: 받은 자리 그대로 C06 으로 확인
                let mut o = Out::id(0x06);
                o.f64(self.pos.0).f64(self.pos.1).f64(self.pos.2).f32(yaw).f32(pitch).bool(false);
                self.send(o);
            }
            0x0D => self.collected += 1,
            0x0E => self.spawned.push(b.varint().unwrap()),
            0x13 => {
                let n = b.varint().unwrap();
                for _ in 0..n {
                    self.destroyed.push(b.varint().unwrap());
                }
            }
            0x21 => {
                let (cx, cz) = (b.i32().unwrap(), b.i32().unwrap());
                let full = b.bool().unwrap();
                let mask = b.u16().unwrap();
                let n = b.varint().unwrap() as usize;
                let d = b.take(n).unwrap();
                if full && mask == 0 {
                    self.chunks.remove(&(cx, cz));
                } else {
                    self.chunks.insert((cx, cz), decode(mask, d));
                }
            }
            0x22 => {
                let (cx, cz) = (b.i32().unwrap(), b.i32().unwrap());
                let n = b.varint().unwrap();
                for _ in 0..n {
                    let xz = b.u8().unwrap();
                    let y = b.u8().unwrap() as i32;
                    let s = b.varint().unwrap() as u16;
                    self.blocks.insert((cx * 16 + (xz >> 4) as i32, y, cz * 16 + (xz & 15) as i32), s);
                }
            }
            0x23 => {
                let pos = b.pos().unwrap();
                let s = b.varint().unwrap() as u16;
                self.blocks.insert(pos, s);
            }
            0x26 => {
                let sky = b.bool().unwrap();
                let n = b.varint().unwrap();
                let mut metas = Vec::new();
                for _ in 0..n {
                    metas.push((b.i32().unwrap(), b.i32().unwrap(), b.u16().unwrap()));
                }
                for (cx, cz, m) in metas {
                    let len = m.count_ones() as usize * if sky { 12288 } else { 10240 } + 256;
                    let d = b.take(len).unwrap();
                    self.chunks.insert((cx, cz), decode(m, d));
                }
            }
            0x2F => {
                let w = b.i8().unwrap();
                let s = b.i16().unwrap();
                let it = b.slot().unwrap();
                if w == 0 && (0..45).contains(&s) {
                    self.window[s as usize] = it;
                }
            }
            0x30 => {
                let w = b.u8().unwrap();
                let n = b.i16().unwrap();
                for k in 0..n {
                    let it = b.slot().unwrap();
                    if w == 0 && (k as usize) < 45 {
                        self.window[k as usize] = it;
                    }
                }
            }
            _ => {}
        }
        self.log.push(p);
    }

    /// 조건이 참이 될 때까지 패킷을 받는다
    pub fn until(&mut self, secs: f64, mut f: impl FnMut(&Bot) -> bool) -> bool {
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

    pub fn has(&self, id: i32) -> bool {
        self.log.iter().any(|p| p.first().copied() == Some(id as u8))
    }

    /// 받은 청크 + 이후 바뀐 칸으로 본 블록
    pub fn block(&self, x: i32, y: i32, z: i32) -> Option<u16> {
        if let Some(s) = self.blocks.get(&(x, y, z)) {
            return Some(*s);
        }
        let c = self.chunks.get(&(x >> 4, z >> 4))?;
        Some(c[((y as usize) << 8) | (((z & 15) as usize) << 4) | (x & 15) as usize])
    }

    pub fn chat(&mut self, msg: &str) {
        let mut o = Out::id(0x01);
        o.string(msg);
        self.send(o);
    }

    pub fn moveto(&mut self, x: f64, y: f64, z: f64, on_ground: bool) {
        self.pos = (x, y, z);
        let mut o = Out::id(0x04);
        o.f64(x).f64(y).f64(z).bool(on_ground);
        self.send(o);
    }

    pub fn creative_slot(&mut self, slot: i16, it: Option<Item>) {
        let mut o = Out::id(0x10);
        o.i16(slot).slot(it.as_ref());
        self.send(o);
    }

    pub fn place(&mut self, x: i32, y: i32, z: i32, face: u8, held: Option<Item>) {
        let mut o = Out::id(0x08);
        o.pos(x, y, z).u8(face).slot(held.as_ref()).u8(8).u8(16).u8(8);
        self.send(o);
    }

    /// 정품 클라 순서로 양동이 쓰기: (x, y, z) 윗면 가운데를 바라보고(C05) 블록 C08 → C08 255 (bda.a(wn, adm, zx) sendUseItem).
    /// 서버 yv.a 는 플레이어 시선 레이로 칸을 고른다
    pub fn use_bucket_on(&mut self, x: i32, y: i32, z: i32, held: Item) {
        let (px, py, pz) = self.pos;
        let (dx, dy, dz) = (x as f64 + 0.5 - px, y as f64 + 1.0 - (py + 1.62), z as f64 + 0.5 - pz);
        let yaw = (-dx).atan2(dz).to_degrees() as f32;
        let pitch = (-(dy.atan2((dx * dx + dz * dz).sqrt()))).to_degrees() as f32;
        let mut o = Out::id(0x05);
        o.f32(yaw).f32(pitch).bool(true);
        self.send(o);
        self.place(x, y, z, 1, Some(held.clone()));
        self.place(-1, -1, -1, 255, Some(held));
    }

    pub fn dig(&mut self, status: u8, x: i32, y: i32, z: i32) {
        let mut o = Out::id(0x07);
        o.u8(status).pos(x, y, z).u8(1);
        self.send(o);
    }
}

fn decode(mask: u16, d: &[u8]) -> Vec<u16> {
    let mut out = vec![0u16; 65536];
    let mut p = 0;
    for y in 0..16 {
        if mask & (1 << y) == 0 {
            continue;
        }
        for i in 0..4096 {
            out[(y << 12) + i] = u16::from_le_bytes([d[p + i * 2], d[p + i * 2 + 1]]);
        }
        p += 8192;
    }
    out
}

pub fn tmp(tag: &str) -> std::path::PathBuf {
    let d = mc189_isrv::scratch().join(format!("isrv-test-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}
