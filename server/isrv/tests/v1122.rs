//! ---- s1122 ---- isrv 를 1.12.2(프로토콜 340) 서버로 띄우고, 1.12.2 프로토콜 봇(아래 `Bot12`)으로 끝에서 끝 시험.
//! 봇은 정품 1.12.2 클라 패킷 형식(gx 등록 순서·je 청크 팔레트·jq 텔레포트 확인)을 직접 쓴다 — isrv 의 와이어 코드를 쓰지 않는다
//! (같은 코드로 짜고 같은 코드로 읽으면 틀려도 통과하므로). 청크 해석은 정품 axp.a(gy)·qw 그대로 따로 짰다.
//! `V1122_REMOTE=주소:포트` 를 주면 같은 봇을 그 서버(정품 Paper 1.12.2)에 붙여 대조한다 (`remote_*` 시험, 기본은 건너뜀).
mod common;
use common::tmp;
use mc189_isrv::proto::{self, Buf, Out};
use mc189_isrv::{start, Handle, NewWorld, Options};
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

fn opts(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "s1122".into(), seed: 42, game_mode: 0, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o.props.ver = mc189_isrv::ver::SrvVer::V1_12_2;
    o
}

fn server(tag: &str) -> (Handle, String) {
    let h = start(opts(&tmp(tag))).unwrap();
    h.command("gamerule doMobSpawning false");
    let addr = format!("127.0.0.1:{}", h.port);
    (h, addr)
}

fn ready(b: &mut Bot12) {
    assert!(b.until(15.0, |b| b.chunks.len() >= 49 && b.health.is_some() && !b.teleports.is_empty()), "청크 {} 체력 {:?} 텔레포트 {:?}", b.chunks.len(), b.health, b.teleports);
}

#[test]
fn status_and_version_check() {
    let (h, addr) = server("v12_status");
    let s = status12(&addr);
    let j: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(j["version"]["name"], "1.12.2");
    assert_eq!(j["version"]["protocol"], 340);
    // 1.8.9(47) 클라는 pb.a(jc) 의 outdated_client 번역 문장으로 거절
    let r = common::login_refused(h.port, "old").unwrap();
    assert!(r.contains("multiplayer.disconnect.outdated_client") && r.contains("1.12.2"), "{r}");
    h.stop();
}

#[test]
fn join_chunks_chat_keepalive() {
    let (h, addr) = server("v12_join");
    let mut b = Bot12::join(&addr, "host");
    ready(&mut b);
    assert!(b.eid > 0);
    assert_eq!(b.dim, 0);
    // 평지: 0 기반암 · 1,2 흙 · 3 잔디 (1.8.9 flat 기본) — 1.12 팔레트로 읽어도 같은 상태 번호
    let (x, z) = (b.pos.0.floor() as i32, b.pos.2.floor() as i32);
    assert_eq!(b.block(x, 0, z), Some(7 << 4));
    assert_eq!(b.block(x, 3, z), Some(2 << 4));
    assert_eq!(b.block(x, 4, z), Some(0));
    b.chat("hello 1.12");
    assert!(b.until(5.0, |b| b.chat.iter().any(|c| c.contains("hello 1.12"))), "{:?}", b.chat);
    // 256 자 채팅 (1.12 la — 1.8.9 는 100)
    let long = "a".repeat(200);
    b.chat(&long);
    assert!(b.until(5.0, |b| b.chat.iter().any(|c| c.contains(&long))), "긴 채팅");
    // 킵얼라이브 (15초 간격) 를 기다리지 않고: 킥 없이 걷기 몇 번
    for k in 0..10 {
        b.moveto(b.pos.0 + 0.2, 4.0, b.pos.2, true);
        b.pump(0.05);
        let _ = k;
    }
    b.pump(1.0);
    assert_eq!(b.kicked, None);
    assert_eq!(b.teleports, vec![1], "처음 텔레포트 하나, 걷기는 되돌림 없음");
    h.stop();
}

#[test]
fn dig_place_and_items() {
    let (h, addr) = server("v12_dig");
    let mut b = Bot12::join(&addr, "host");
    ready(&mut b);
    let (x, z) = (b.pos.0.floor() as i32, b.pos.2.floor() as i32);
    // 창작에서 부수기 시작(0) = 바로 깨짐
    h.command("gamemode 1 host");
    b.pump(0.3);
    b.dig(0, x + 1, 3, z, 1);
    assert!(b.until(5.0, |b| b.block(x + 1, 3, z) == Some(0)), "부수기 → {:?}", b.block(x + 1, 3, z));
    // 흙 주고 놓기 (주손)
    h.command("gamemode 0 host");
    h.command("give host dirt 5");
    assert!(b.until(5.0, |b| b.slots.get(&36).is_some_and(|s| s.0 == 3)), "핫바 0 에 흙 {:?}", b.slots);
    b.hold(0);
    b.place(x + 2, 3, z, 1);
    assert!(b.until(5.0, |b| b.block(x + 2, 4, z) == Some(3 << 4)), "놓기 → {:?}", b.block(x + 2, 4, z));
    // 물약 아이템은 1.9 형식(438 + Potion 태그)으로 와야 한다
    h.command("give host potion 1 16421");
    assert!(b.until(5.0, |b| b.slots.values().any(|s| s.0 == 438)), "투척 물약 438 {:?}", b.slots);
    assert_eq!(b.kicked, None);
    h.stop();
}

/// ---- isrv12 ---- 1.12 블록 아이템을 /give 1.12 이름으로 받아 놓기 → 1.12 클라에 정품 id/meta 로 보임, 부수면 드롭
#[test]
fn new_112_blocks_place_and_drop() {
    let (h, addr) = server("v12_newblocks");
    let mut b = Bot12::join(&addr, "host");
    ready(&mut b);
    let (x, z) = (b.pos.0.floor() as i32, b.pos.2.floor() as i32);
    h.command("give host concrete 3 14");
    assert!(b.until(5.0, |b| b.slots.get(&36).is_some_and(|s| s.0 == 251)), "핫바 0 에 콘크리트 {:?}", b.slots);
    b.hold(0);
    b.place(x + 2, 3, z, 1);
    assert!(b.until(5.0, |b| b.block(x + 2, 4, z) == Some((251 << 4) | 14)), "빨강 콘크리트 → {:?}", b.block(x + 2, 4, z));
    h.command("give host magenta_glazed_terracotta 1");
    h.command("give host white_shulker_box 1");
    assert!(b.until(5.0, |b| b.slots.values().any(|s| s.0 == 237) && b.slots.values().any(|s| s.0 == 219)), "{:?}", b.slots);
    let slot = |b: &Bot12, id: i16| *b.slots.iter().find(|(_, v)| v.0 == id).unwrap().0;
    b.hold(slot(&b, 237) - 36);
    b.place(x - 2, 3, z, 1);
    assert!(b.until(5.0, |b| b.block(x - 2, 4, z).is_some_and(|s| s >> 4 == 237)), "테라코타 → {:?}", b.block(x - 2, 4, z));
    b.hold(slot(&b, 219) - 36);
    b.place(x, 3, z + 2, 1);
    assert!(b.until(5.0, |b| b.block(x, 4, z + 2) == Some((219 << 4) | 1)), "셜커 위쪽 → {:?}", b.block(x, 4, z + 2));
    // 생존 부수기: 곡괭이 없이 콘크리트는 안 떨어지고(rock), 콘크리트 가루·흙길은 /setblock 1.12 이름
    h.command(&format!("setblock {} 4 {} concrete_powder 4", x + 3, z + 3));
    h.command(&format!("setblock {} 3 {} grass_path", x + 4, z + 4));
    assert!(b.until(5.0, |b| b.block(x + 3, 4, z + 3) == Some((252 << 4) | 4) && b.block(x + 4, 3, z + 4) == Some(208 << 4)), "setblock 1.12 이름 → {:?} {:?}", b.block(x + 3, 4, z + 3), b.block(x + 4, 3, z + 4));
    assert_eq!(b.kicked, None);
    h.stop();
}

/// ---- isrv12 ---- /summon 1.12 이름 (vi): husk → 1.12 클라엔 몹 종류 23, stray → 6, zombie_pigman → 57, 옛 이름 PigZombie 는 실패
#[test]
fn summon_112_names() {
    let (h, addr) = server("v12_summon");
    let mut b = Bot12::join(&addr, "host");
    ready(&mut b);
    let (x, y, z) = b.pos;
    let types = |b: &Bot12| -> Vec<i32> {
        b.log
            .iter()
            .filter(|p| p.first() == Some(&0x03))
            .map(|p| {
                let mut r = Buf::new(&p[1..]);
                r.varint().unwrap();
                r.take(16).unwrap();
                r.varint().unwrap()
            })
            .collect()
    };
    for n in ["minecraft:husk", "stray", "zombie_pigman", "PigZombie", "wither_skeleton", "elder_guardian", "shulker"] {
        h.command(&format!("summon {n} {} {} {}", x + 2.0, y, z + 2.0));
    }
    // 1.12 메타 변환 (v1122/meta.rs mob_kind_1122): 허스크 23·스트레이 6·좀비 피그맨 57·위더 스켈레톤 5·엘더 가디언 4
    assert!(b.until(5.0, |b| { let t = types(b); [23, 6, 57, 5, 4].iter().all(|k| t.contains(k)) }), "몹 종류 {:?}", types(&b));
    b.pump(0.5);
    // ---- isrv12b ---- 셜커(69)는 이제 소환된다. PigZombie(옛 이름)만 실패
    assert!(b.until(5.0, |b| types(b).contains(&69)), "셜커 {:?}", types(&b));
    assert_eq!(types(&b).len(), 6, "PigZombie 는 소환 실패 {:?}", types(&b));
    // /locate (cr): 평지 세계는 요새가 없다 → failure, 인수 없으면 usage
    b.chat("/locate Stronghold");
    b.chat("/locate");
    assert!(b.until(5.0, |b| b.chat.iter().any(|c| c.contains("commands.locate.failure")) && b.chat.iter().any(|c| c.contains("commands.locate.usage"))), "{:?}", b.chat);
    assert_eq!(b.kicked, None);
    h.stop();
}

/// ---- isrv12c ---- 조합법 책 (qm·js 0x31): 접속 처음 보내기, 판자 → 조합법 발전 과제 보상, /recipe, 0x12 놓기 (Paper 1.12.2 에서 받은 바이트와 대조)
#[test]
fn recipe_book() {
    let (h, addr) = server("v12_recipe");
    let mut b = Bot12::join(&addr, "host");
    ready(&mut b);
    let books = |b: &Bot12| b.log.iter().filter(|p| p.first() == Some(&0x31)).cloned().collect::<Vec<_>>();
    // Paper: 31 00 00 00 00 00 (처음 · 닫힘 · 거르기 끔 · 0 · 0)
    assert_eq!(books(&b).first().map(|p| p[1..].to_vec()), Some(vec![0, 0, 0, 0, 0]));
    let n0 = books(&b).len();
    h.command("give host planks 4");
    assert!(b.until(5.0, |b| books(b).len() >= n0 + 5), "판자 → 조합법 여러 개");
    b.pump(0.5);
    let adds: Vec<Vec<u8>> = books(&b)[n0..].iter().map(|p| p[1..].to_vec()).collect();
    assert!(adds.iter().all(|p| p[0] == 1 && p[3] == 1), "하나씩 더함 {adds:?}");
    // 작업대 360 = e8 02
    assert!(adds.contains(&vec![1, 0, 0, 1, 0xE8, 0x02]), "작업대 {adds:?}");
    // Paper /recipe give: 보상 안에서 빈 더함이 먼저, 그다음 [329]
    let n1 = books(&b).len();
    h.command("recipe give host diamond_sword");
    assert!(b.until(5.0, |b| books(b).len() >= n1 + 2));
    let two: Vec<Vec<u8>> = books(&b)[n1..n1 + 2].iter().map(|p| p[1..].to_vec()).collect();
    assert_eq!(two, vec![vec![1, 0, 0, 0], vec![1, 0, 0, 1, 0xC9, 0x02]]);
    // 0x12 놓기: 플레이어 창 0, 작업대 → 결과 칸 0 에 작업대
    let mut o = Out::id(0x12);
    o.i8(0).varint(360).bool(false);
    b.send(o);
    assert!(b.until(5.0, |b| b.slots.get(&0).is_some_and(|s| s.0 == 58)), "결과 칸 {:?}", b.slots.get(&0));
    assert_eq!(b.kicked, None);
    h.stop();
}

/// ---- isrv12 ---- 발전 과제 (np·ku 0x4D): 작업대 → 뿌리 (알림 없음), 조약돌 → 「석기 시대」 채팅 알림
#[test]
fn advancements_story() {
    let (h, addr) = server("v12_adv");
    let mut b = Bot12::join(&addr, "host");
    ready(&mut b);
    b.pump(0.5);
    assert_eq!(b.got(0x4D), 0, "아무것도 안 했으면 ku 없음");
    h.command("give host crafting_table 1");
    assert!(b.until(5.0, |b| b.got(0x4D) == 1), "작업대 → ku");
    let first = b.log.iter().find(|p| p.first() == Some(&0x4D)).unwrap().clone();
    assert_eq!(first[1], 0, "np.b 가 첫 틱 끝에 l = false — 나중 ku 는 reset 아님");
    assert!(String::from_utf8_lossy(&first).contains("minecraft:story/upgrade_tools"), "두 대 아래까지 보임");
    h.command("give host cobblestone 1");
    assert!(b.until(5.0, |b| b.chat.iter().any(|c| c.contains("chat.type.advancement.task") && c.contains("advancements.story.mine_stone.title"))), "알림 {:?}", b.chat);
    assert!(!b.chat.iter().any(|c| c.contains("story.root.title")), "뿌리는 announce_to_chat false");
    assert_eq!(b.kicked, None);
    h.stop();
}

#[test]
fn two_players_see_and_hit() {
    let (h, addr) = server("v12_pvp");
    let mut a = Bot12::join(&addr, "host");
    ready(&mut a);
    let mut v = Bot12::join(&addr, "victim");
    ready(&mut v);
    a.moveto(0.5, 4.0, 0.5, true);
    v.moveto(2.0, 4.0, 0.5, true);
    for _ in 0..8 {
        a.pump(0.25);
        v.pump(0.25);
    }
    assert!(a.players.contains(&v.eid), "상대 SpawnPlayer(0x05) {:?}", a.players);
    let hp0 = v.health.unwrap().0;
    a.attack(v.eid);
    assert!(v.until(5.0, |b| b.health.is_some_and(|h| h.0 < hp0)), "맞아야 함 {:?}", v.health);
    assert_eq!(a.kicked, None);
    assert_eq!(v.kicked, None);
    h.stop();
}

/// 정품 서버(Paper 1.12.2)에 같은 봇: V1122_REMOTE=주소:포트 (봇 이름 s1122bot)
#[test]
fn remote_join_chat_move() {
    let Ok(addr) = std::env::var("V1122_REMOTE") else {
        eprintln!("V1122_REMOTE 없음 — 건너뜀");
        return;
    };
    let s = status12(&addr);
    assert!(s.contains("340"), "{s}");
    let mut b = Bot12::join(&addr, "s1122bot");
    ready(&mut b);
    eprintln!("[remote] eid {} dim {} pos {:?} 청크 {} 체력 {:?} 텔레포트 {:?}", b.eid, b.dim, b.pos, b.chunks.len(), b.health, b.teleports);
    b.chat("hello from s1122 bot");
    assert!(b.until(5.0, |b| b.chat.iter().any(|c| c.contains("hello from s1122 bot"))), "{:?}", b.chat);
    let (x, y, z) = b.pos;
    for k in 1..=10 {
        b.moveto(x + 0.2 * k as f64, y, z, true);
        b.pump(0.05);
    }
    b.pump(1.0);
    eprintln!("[remote] 걷고 난 텔레포트 {:?} 킥 {:?}", b.teleports, b.kicked);
    assert_eq!(b.kicked, None);
    assert_eq!(b.teleports.len(), 1, "걷기 되돌림 없음");
}

/// 1.9 쿨다운 전투 (aed.f): 다이아 검 공격력 7(1.8.9 는 8), 쿨다운 12.5 틱. 다 차면 정확히 7, 바꾸자마자 치면 약하다.
/// 공격 속도 속성(kv generic.attackSpeed 기본 4 + 수정자 -2.4)도 1.12 클라에 보낸다
#[test]
fn cooldown_combat() {
    let (h, addr) = server("v12_cool");
    h.command("gamerule naturalRegeneration false");
    let mut a = Bot12::join(&addr, "host");
    ready(&mut a);
    let mut v = Bot12::join(&addr, "victim");
    ready(&mut v);
    h.command("gamemode 0 host");
    h.command("gamemode 0 victim");
    a.moveto(0.5, 4.0, 0.5, true);
    v.moveto(2.0, 4.0, 0.5, true);
    h.command("give host diamond_sword");
    for _ in 0..8 {
        a.pump(0.25);
        v.pump(0.25);
    }
    assert!(a.slots.get(&36).is_some_and(|s| s.0 == 276), "{:?}", a.slots);
    // 속성: 공격 속도 기본 4, 수정자 1 (검)
    assert!(a.until(3.0, |b| b.attrs.get(&(b.eid, "generic.attackSpeed".into())) == Some(&(4.0, 1))), "{:?}", a.attrs);
    // 다 찬 세기 (2초 넘게 기다림) → 정확히 7
    a.attack(v.eid);
    assert!(v.until(5.0, |b| b.health.is_some_and(|h| h.0 < 20.0)));
    v.pump(0.3);
    assert_eq!(v.health.unwrap().0, 13.0, "다 찬 다이아 검 = 7");
    // 무적(10틱)이 풀리게 0.75초 → 그동안 맨손으로 바꿨다가 검으로 (주손 바뀜 = 다음 틱 ds())
    a.hold(1);
    a.pump(0.3);
    a.hold(0);
    a.pump(0.5);
    let hp = v.health.unwrap().0;
    a.attack(v.eid);
    assert!(v.until(5.0, |b| b.health.is_some_and(|h| h.0 < hp)));
    v.pump(0.3);
    let d = hp - v.health.unwrap().0;
    // 바꾼 뒤 약 10 틱(0.5초) → 세기 (10±2 + 0.5)/12.5 → 피해 7×(0.2+s²×0.8) ≈ 2.6~5.4 (다 찬 7 보다 작아야)
    assert!(d > 1.4 && d < 6.5, "쿨다운 덜 찬 피해 {d}");
    assert_eq!(a.kicked, None);
    h.stop();
}

/// 전투 숫자 한 판 — 같은 봇·같은 순서로 isrv 와 정품 Paper 1.12.2 에 돌려 맞대어 본다.
/// 공격자 a 는 동쪽(yaw -90)을 보고, 피해자 v 는 1.5 블록 동쪽, 구경꾼 w 는 v 옆 (휩쓸기 범위 aed.f: v 상자 ±1, a 와 거리² < 9).
#[derive(Debug, PartialEq)]
pub struct Fight {
    /// 다 찬 다이아 검 (서서) → v 피해·v 가 받은 속도
    pub full: f32,
    pub full_vel: Option<(i16, i16, i16)>,
    /// 같은 때 휩쓸기로 w 가 받은 피해·속도
    pub sweep: f32,
    pub sweep_vel: Option<(i16, i16, i16)>,
    /// 질주 + 다 찬 (넉백 +1, 휩쓸기 없음)
    pub sprint: f32,
    pub sprint_vel: Option<(i16, i16, i16)>,
    pub sprint_sweep: f32,
    /// 떨어지는 중 다 찬 (치명 ×1.5, 휩쓸기 없음)
    pub crit: f32,
    pub crit_sweep: f32,
}

fn hp(b: &Bot12) -> f32 {
    b.health.map(|h| h.0).unwrap_or(-1.0)
}

fn pump3(bs: &mut [&mut Bot12], secs: f64) {
    let end = Instant::now() + Duration::from_secs_f64(secs);
    while Instant::now() < end {
        for b in bs.iter_mut() {
            b.pump(0.02);
        }
    }
}

/// `cmd` = 서버 콘솔 명령. 돌려주는 둘째 값 = 손 바꾸자마자 친 피해 (시각에 따라 조금 흔들림 — 대조에서 뺌)
pub fn fight(addr: &str, cmd: &dyn Fn(&str), names: [&str; 3]) -> (Fight, f32) {
    let mut a = Bot12::join(addr, names[0]);
    ready(&mut a);
    let mut v = Bot12::join(addr, names[1]);
    ready(&mut v);
    let mut w = Bot12::join(addr, names[2]);
    ready(&mut w);
    for n in names {
        cmd(&format!("gamemode 0 {n}"));
        cmd(&format!("clear {n}"));
    }
    cmd(&format!("give {} diamond_sword", names[0]));
    let (x, y, z) = (a.pos.0.floor(), a.pos.1, a.pos.2.floor());
    cmd(&format!("tp {} {} {} {} -90 0", names[0], x + 0.5, y, z + 0.5));
    cmd(&format!("tp {} {} {} {} 90 0", names[1], x + 2.0, y, z + 0.5));
    cmd(&format!("tp {} {} {} {} 90 0", names[2], x + 2.0, y, z + 1.6));
    pump3(&mut [&mut a, &mut v, &mut w], 2.5);
    assert!(a.slots.get(&36).is_some_and(|s| s.0 == 276), "검 {:?}", a.slots);
    assert!(a.players.contains(&v.eid) && a.players.contains(&w.eid), "상대가 보여야 {:?}", a.players);
    let heal = |bs: &mut [&mut Bot12]| {
        cmd(&format!("effect {} 6 1 5", names[1]));
        cmd(&format!("effect {} 6 1 5", names[2]));
        for b in bs.iter_mut() {
            assert!(b.until(5.0, |b| hp(b) == 20.0), "회복 {:?}", b.health);
            b.vels.clear();
        }
    };
    // 한 번 치고 결과 기다리기 → (v 피해, w 피해)
    let hit = |a: &mut Bot12, v: &mut Bot12, w: &mut Bot12| {
        let (hv, hw) = (hp(v), hp(w));
        a.attack(v.eid);
        assert!(v.until(5.0, |b| hp(b) < hv), "맞아야 {:?}", v.health);
        pump3(&mut [a, v, w], 0.6);
        (hv - hp(v), hw - hp(w))
    };
    // 1) 서서 다 찬 세기 (2초 넘게 지남)
    heal(&mut [&mut v, &mut w]);
    pump3(&mut [&mut a, &mut v, &mut w], 1.0);
    let (full, sweep) = hit(&mut a, &mut v, &mut w);
    let (full_vel, sweep_vel) = (v.my_vel(), w.my_vel());
    // 2) 질주 (lq START_SPRINTING=3)
    heal(&mut [&mut v, &mut w]);
    pump3(&mut [&mut a, &mut v, &mut w], 1.0);
    a.action(3);
    pump3(&mut [&mut a, &mut v, &mut w], 0.1);
    let (sprint, sprint_sweep) = hit(&mut a, &mut v, &mut w);
    let sprint_vel = v.my_vel();
    a.action(4);
    // 3) 뛰어올랐다 떨어지는 중 (onGround 거짓, fallDistance > 0)
    heal(&mut [&mut v, &mut w]);
    pump3(&mut [&mut a, &mut v, &mut w], 1.0);
    let (ax, ay, az) = a.pos;
    a.moveto(ax, ay + 0.42, az, false);
    pump3(&mut [&mut a, &mut v, &mut w], 0.06);
    a.moveto(ax, ay + 0.33, az, false);
    pump3(&mut [&mut a, &mut v, &mut w], 0.06);
    let (crit, crit_sweep) = hit(&mut a, &mut v, &mut w);
    a.moveto(ax, ay, az, true);
    // 4) 손 바꾸자마자 (세기 거의 0 → 7×0.2 근처)
    heal(&mut [&mut v, &mut w]);
    pump3(&mut [&mut a, &mut v, &mut w], 1.0);
    a.hold(1);
    pump3(&mut [&mut a, &mut v, &mut w], 0.2);
    a.hold(0);
    pump3(&mut [&mut a, &mut v, &mut w], 0.06);
    let (weak, _) = hit(&mut a, &mut v, &mut w);
    for b in [&a, &v, &w] {
        assert_eq!(b.kicked, None);
    }
    (Fight { full, full_vel, sweep, sweep_vel, sprint, sprint_vel, sprint_sweep, crit, crit_sweep }, weak)
}

/// isrv 혼자: 1.12 공식으로 나와야 할 숫자 (aed.f — 다이아 검 7, 휩쓸기 1, 치명 ×1.5, 질주는 휩쓸기 없음)
#[test]
fn combat_numbers() {
    let (h, addr) = server("v12_fight");
    h.command("gamerule naturalRegeneration false");
    let (f, weak) = fight(&addr, &|c| h.command(c), ["s12a", "s12v", "s12w"]);
    eprintln!("[isrv] {f:?} 약한 {weak}");
    assert_eq!(f.full, 7.0);
    assert_eq!(f.sweep, 1.0);
    assert_eq!(f.sprint, 7.0);
    assert_eq!(f.sprint_sweep, 0.0);
    assert_eq!(f.crit, 10.5);
    assert_eq!(f.crit_sweep, 0.0);
    assert!(weak > 1.3 && weak < 2.5, "약한 {weak}");
    // 넉백 (vp.a(vg,float,double,double), ×8000): 맞은 쪽이 땅 위 → 세로 (−0.0784/2 + 0.4)
    assert_eq!(f.full_vel, Some((3200, 2886, 0)));
    assert_eq!(f.sprint_vel, Some((5600, 3200, 0)));
    // 휩쓸기: 정품 aed.f 917-920 은 a(this,0.4,sin,−cos) 먼저, 그다음 a(ur,…) 피해 넉백
    assert_eq!(f.sweep_vel, Some((4403, 3200, 1542)));
    h.stop();
}

/// 정품 Paper 1.12.2 와 맞대기: V1122_REMOTE=주소:포트, V1122_REMOTE_CONSOLE=Paper 콘솔에 이어붙일 파일
/// (Paper 를 `tail -f 파일 | java -jar paper.jar` 로 띄운다. gamerule naturalRegeneration false 는 미리)
#[test]
fn remote_combat_compare() {
    let (Ok(raddr), Ok(console)) = (std::env::var("V1122_REMOTE"), std::env::var("V1122_REMOTE_CONSOLE")) else {
        eprintln!("V1122_REMOTE·V1122_REMOTE_CONSOLE 없음 — 건너뜀");
        return;
    };
    let rcmd = |c: &str| {
        let mut f = std::fs::OpenOptions::new().append(true).open(&console).unwrap();
        writeln!(f, "{c}").unwrap();
    };
    rcmd("gamerule naturalRegeneration false");
    let (pf, pweak) = fight(&raddr, &rcmd, ["s12a", "s12v", "s12w"]);
    eprintln!("[paper] {pf:?} 약한 {pweak}");
    let (h, addr) = server("v12_fight_cmp");
    h.command("gamerule naturalRegeneration false");
    let (f, weak) = fight(&addr, &|c| h.command(c), ["s12a", "s12v", "s12w"]);
    eprintln!("[isrv ] {f:?} 약한 {weak}");
    h.stop();
    // 휩쓸기 넉백 순서만 다르다: CraftBukkit 은 EntityHuman.attack 에서 "피해가 들어가면 넉백" 으로
    // 피해 넉백을 먼저, 시선 넉백을 나중에 한다. 정품(aed.f 917-920)은 시선 넉백 먼저.
    // isrv (X, Z) = (0.2 + h_x, h_z) → CraftBukkit 순서 (h_x/2 + 0.4, h_z/2) (×8000, 반올림 ±1)
    let (Some((ix, iy, iz)), Some((px, py, pz))) = (f.sweep_vel, pf.sweep_vel) else { panic!("휩쓸기 속도 없음 {f:?} {pf:?}") };
    let (cx, cz) = ((ix - 1600) as f64 / 2.0 + 3200.0, iz as f64 / 2.0);
    assert!(iy == py && (cx - px as f64).abs() <= 1.0 && (cz - pz as f64).abs() <= 1.0, "휩쓸기 넉백 isrv {:?} → CB 순서 ({cx},{cz}) vs Paper {:?}", f.sweep_vel, pf.sweep_vel);
    let mut pf = pf;
    pf.sweep_vel = f.sweep_vel;
    assert_eq!(f, pf, "isrv ↔ Paper 전투 숫자");
}
