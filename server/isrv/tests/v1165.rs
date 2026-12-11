//! ---- s1165 ---- isrv 를 1.16.5(프로토콜 754) 서버로 띄우고, 1.16.5 프로토콜 봇(아래 `Bot16`)으로 끝에서 끝 시험.
//! 봇은 정품 1.16.5 클라 패킷 형식(공식 매핑 ClientboundXxx/ServerboundXxx 등록 순서·pt 청크 팔레트·aer 비트 배열·qk 텔레포트 확인)을
//! 직접 쓴다 — isrv 의 와이어 코드(v1165::wire)를 쓰지 않는다 (같은 코드로 짜고 같은 코드로 읽으면 틀려도 통과하므로).
//! 정품 서버와의 대조는 tools/bot1165.py (같은 시험을 빌드 서버 정품 1.16.5 서버에도 붙임 — docs/lanes/isrv-v1165.md §시험).
mod common;
use common::tmp;
use mc189_isrv::proto::{self, Buf, Out};
use mc189_isrv::{start, Handle, NewWorld, Options};
use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// 정품 1.16.5 reports/blocks.json 번호 (봇이 따로 아는 값)
const STONE: u32 = 1;
const DIRT: u32 = 10;
const GRASS_BLOCK_SNOWY_FALSE: u32 = 9;
const BEDROCK: u32 = 33;
/// registries.json item 번호
const ITEM_STONE: i32 = 1;
const ITEM_DIRT: i32 = 9;

fn skip_nbt_payload(b: &mut Buf, t: u8) {
    match t {
        1 => drop(b.take(1).unwrap()),
        2 => drop(b.take(2).unwrap()),
        3 | 5 => drop(b.take(4).unwrap()),
        4 | 6 => drop(b.take(8).unwrap()),
        7 => {
            let n = b.i32().unwrap() as usize;
            b.take(n).unwrap();
        }
        8 => {
            let n = b.u16().unwrap() as usize;
            b.take(n).unwrap();
        }
        9 => {
            let et = b.u8().unwrap();
            let n = b.i32().unwrap();
            for _ in 0..n {
                skip_nbt_payload(b, et);
            }
        }
        10 => loop {
            let et = b.u8().unwrap();
            if et == 0 {
                break;
            }
            let n = b.u16().unwrap() as usize;
            b.take(n).unwrap();
            skip_nbt_payload(b, et);
        },
        11 => {
            let n = b.i32().unwrap() as usize;
            b.take(n * 4).unwrap();
        }
        12 => {
            let n = b.i32().unwrap() as usize;
            b.take(n * 8).unwrap();
        }
        t => panic!("nbt 형 {t}"),
    }
}

/// 이름 없는 뿌리 하나 건너뛰기, 건너뛴 바이트 수
fn skip_nbt(b: &mut Buf) -> usize {
    let before = b.left();
    let t = b.u8().unwrap();
    if t != 0 {
        let n = b.u16().unwrap() as usize;
        b.take(n).unwrap();
        skip_nbt_payload(b, t);
    }
    before - b.left()
}

fn pos14(x: i32, y: i32, z: i32) -> i64 {
    ((x as i64 & 0x3FF_FFFF) << 38) | ((z as i64 & 0x3FF_FFFF) << 12) | (y as i64 & 0xFFF)
}

fn unpos14(v: i64) -> (i32, i32, i32) {
    ((v >> 38) as i32, ((v << 52) >> 52) as i32, ((v << 26) >> 38) as i32)
}

/// cgo.a(nf): byte 비트 → (≤8: 팔레트) → long 배열 (aer: 경계 안 넘음)
fn read_section(b: &mut Buf) -> Vec<u32> {
    let _count = b.i16().unwrap();
    let bits = b.u8().unwrap() as usize;
    let (bits, pal) = if bits <= 8 {
        let bits = bits.max(4);
        let n = b.varint().unwrap();
        (bits, Some((0..n).map(|_| b.varint().unwrap() as u32).collect::<Vec<_>>()))
    } else {
        (bits, None)
    };
    let n = b.varint().unwrap() as usize;
    let per = 64 / bits;
    assert_eq!(n, 4096usize.div_ceil(per), "long 수 (aer)");
    let longs: Vec<u64> = (0..n).map(|_| b.i64().unwrap() as u64).collect();
    (0..4096)
        .map(|i| {
            let v = ((longs[i / per] >> ((i % per) * bits)) & ((1 << bits) - 1)) as usize;
            match &pal {
                Some(p) => p[v],
                None => v as u32,
            }
        })
        .collect()
}

pub struct Bot16 {
    ws: TcpStream,
    rx: Receiver<Vec<u8>>,
    thr: i32,
    pub eid: i32,
    pub pos: (f64, f64, f64),
    pub chunks: HashMap<(i32, i32), Vec<u32>>,
    pub lights: u32,
    pub blocks: HashMap<(i32, i32, i32), u32>,
    pub chat: Vec<String>,
    pub health: Option<f32>,
    pub teleports: Vec<i32>,
    pub slots: HashMap<i16, (i32, i8)>,
    pub mobs: Vec<(i32, i32)>,
    pub kicked: Option<String>,
    pub center: Option<(i32, i32)>,
    pub tags: bool,
    pub tree: usize,
    pub suggest: Vec<String>,
    /// ---- content1165 ---- pk CustomPayload (채널, 본문)
    pub plug: Vec<(String, Vec<u8>)>,
    /// ---- content1165 ---- AddEntity (eid, 1.16 엔티티 종류)
    pub objs: Vec<(i32, i32)>,
}

impl Bot16 {
    pub fn join(addr: &str, name: &str) -> Bot16 {
        let s = TcpStream::connect(addr).unwrap();
        s.set_nodelay(true).unwrap();
        let mut ws = s.try_clone().unwrap();
        let mut hs = Out::id(0);
        hs.varint(754).string("127.0.0.1").u16(25565).varint(2);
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
                // ua GameProfile: UUID int×4 (1.16) + 이름
                0x02 => {
                    b.take(16).unwrap();
                    assert_eq!(b.string(16).unwrap(), name);
                    assert_eq!(b.left(), 0, "UUID 는 16바이트 (대시 글 아님)");
                    break;
                }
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
        Bot16 { ws, rx, thr, eid: 0, pos: (0.0, 0.0, 0.0), chunks: HashMap::new(), lights: 0, blocks: HashMap::new(), chat: vec![], health: None, teleports: vec![], slots: HashMap::new(), mobs: vec![], kicked: None, center: None, tags: false, tree: 0, suggest: vec![], plug: vec![], objs: vec![] }
    }

    pub fn send(&mut self, o: Out) {
        let _ = self.ws.write_all(&proto::frame(&o.0, self.thr));
    }

    fn slot(b: &mut Buf) -> Option<(i32, i8)> {
        if !b.bool().unwrap() {
            return None;
        }
        let id = b.varint().unwrap();
        let c = b.i8().unwrap();
        skip_nbt(b);
        Some((id, c))
    }

    fn absorb(&mut self, p: Vec<u8>) {
        let mut b = Buf::new(&p);
        let id = b.varint().unwrap();
        match id {
            0x1F => {
                let k = b.i64().unwrap();
                let mut o = Out::id(0x10);
                o.i64(k);
                self.send(o);
            }
            // px Login
            0x24 => {
                self.eid = b.i32().unwrap();
                b.bool().unwrap();
                b.u8().unwrap();
                b.i8().unwrap();
                let n = b.varint().unwrap();
                for _ in 0..n {
                    b.string(64).unwrap();
                }
                skip_nbt(&mut b);
                skip_nbt(&mut b);
                assert_eq!(b.string(64).unwrap(), "minecraft:overworld");
                b.i64().unwrap();
                b.varint().unwrap();
                b.varint().unwrap();
                b.take(4).unwrap();
                assert_eq!(b.left(), 0, "Login 끝까지 읽음");
            }
            0x5B => self.tags = true,
            0x10 => self.tree = b.varint().unwrap() as usize,
            0x0E => self.chat.push(b.string(262144).unwrap()),
            0x49 => self.health = Some(b.f32().unwrap()),
            0x40 => self.center = Some((b.varint().unwrap(), b.varint().unwrap())),
            // qk PlayerPosition → sb 확인 + st.b
            0x34 => {
                self.pos = (b.f64().unwrap(), b.f64().unwrap(), b.f64().unwrap());
                let (yaw, pitch) = (b.f32().unwrap(), b.f32().unwrap());
                assert_eq!(b.u8().unwrap(), 0);
                let tp = b.varint().unwrap();
                self.teleports.push(tp);
                let mut o = Out::id(0x00);
                o.varint(tp);
                self.send(o);
                let mut o = Out::id(0x13);
                o.f64(self.pos.0).f64(self.pos.1).f64(self.pos.2).f32(yaw).f32(pitch).bool(false);
                self.send(o);
            }
            0x19 => self.kicked = Some(b.string(32767).unwrap()),
            0x23 => self.lights += 1,
            0x20 => {
                let (cx, cz) = (b.i32().unwrap(), b.i32().unwrap());
                let full = b.bool().unwrap();
                let mask = b.varint().unwrap();
                skip_nbt(&mut b);
                if full {
                    assert_eq!(b.varint().unwrap(), 1024, "바이옴 1024");
                    for _ in 0..1024 {
                        b.varint().unwrap();
                    }
                }
                let n = b.varint().unwrap() as usize;
                let d = b.take(n).unwrap();
                let mut c = Buf::new(d);
                let mut blocks = if full { vec![0u32; 65536] } else { self.chunks.get(&(cx, cz)).cloned().unwrap_or_else(|| vec![0u32; 65536]) };
                for s in 0..16 {
                    if mask & (1 << s) != 0 {
                        let sec = read_section(&mut c);
                        blocks[s * 4096..(s + 1) * 4096].copy_from_slice(&sec);
                    }
                }
                assert_eq!(c.left(), 0, "청크 데이터 남음 (1.16 섹션에는 빛이 없다)");
                assert_eq!(b.varint().unwrap(), 0);
                self.chunks.insert((cx, cz), blocks);
            }
            0x1C => {
                let (cx, cz) = (b.i32().unwrap(), b.i32().unwrap());
                self.chunks.remove(&(cx, cz));
            }
            0x0B => {
                let p = unpos14(b.i64().unwrap());
                let s = b.varint().unwrap() as u32;
                self.blocks.insert(p, s);
            }
            0x3B => {
                let sp = b.i64().unwrap();
                let (sx, sz, sy) = ((sp >> 42) as i32, ((sp << 22) >> 42) as i32, ((sp << 44) >> 44) as i32);
                b.bool().unwrap();
                let n = b.varint().unwrap();
                for _ in 0..n {
                    let mut v: i64 = 0;
                    let mut sh = 0;
                    loop {
                        let c = b.u8().unwrap() as i64;
                        v |= (c & 0x7F) << sh;
                        sh += 7;
                        if c & 0x80 == 0 {
                            break;
                        }
                    }
                    let (x, z, y) = (((v >> 8) & 15) as i32, ((v >> 4) & 15) as i32, (v & 15) as i32);
                    self.blocks.insert((sx * 16 + x, sy * 16 + y, sz * 16 + z), (v >> 12) as u32);
                }
            }
            0x15 => {
                let w = b.i8().unwrap();
                let s = b.i16().unwrap();
                let it = Self::slot(&mut b);
                if w == 0 {
                    match it {
                        Some(v) => self.slots.insert(s, v),
                        None => self.slots.remove(&s),
                    };
                }
            }
            0x13 => {
                let w = b.u8().unwrap();
                let n = b.i16().unwrap();
                for s in 0..n {
                    let it = Self::slot(&mut b);
                    if w == 0 {
                        match it {
                            Some(v) => self.slots.insert(s, v),
                            None => self.slots.remove(&s),
                        };
                    }
                }
            }
            0x02 => {
                let e = b.varint().unwrap();
                b.take(16).unwrap();
                self.mobs.push((e, b.varint().unwrap()));
            }
            0x17 => {
                let ch = b.string(32767).unwrap();
                self.plug.push((ch, b.rest().to_vec()));
            }
            0x00 => {
                let e = b.varint().unwrap();
                b.take(16).unwrap();
                self.objs.push((e, b.varint().unwrap()));
            }
            0x0F => {
                b.varint().unwrap();
                b.varint().unwrap();
                b.varint().unwrap();
                let n = b.varint().unwrap();
                for _ in 0..n {
                    self.suggest.push(b.string(32767).unwrap());
                    if b.bool().unwrap() {
                        b.string(32767).unwrap();
                    }
                }
            }
            _ => {}
        }
    }

    pub fn pump(&mut self, secs: f64) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match self.rx.recv_timeout(left) {
                Ok(p) => self.absorb(p),
                Err(_) => break,
            }
        }
    }

    pub fn until(&mut self, secs: f64, f: impl Fn(&Bot16) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            if f(self) {
                return true;
            }
            self.pump(0.05);
        }
        f(self)
    }

    pub fn block(&self, x: i32, y: i32, z: i32) -> Option<u32> {
        if let Some(s) = self.blocks.get(&(x, y, z)) {
            return Some(*s);
        }
        let c = self.chunks.get(&(x >> 4, z >> 4))?;
        Some(c[((y as usize) << 8) | (((z & 15) as usize) << 4) | (x & 15) as usize])
    }

    pub fn chat(&mut self, t: &str) {
        let mut o = Out::id(0x03);
        o.string(t);
        self.send(o);
    }
}

fn opts(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "s1165".into(), seed: 42, game_mode: 0, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o.props.ver = mc189_isrv::ver::SrvVer::V1_16_5;
    o
}

fn server(tag: &str) -> (Handle, String) {
    let h = start(opts(&tmp(tag))).unwrap();
    h.command("gamerule doMobSpawning false");
    let addr = format!("127.0.0.1:{}", h.port);
    (h, addr)
}

fn ready(b: &mut Bot16) {
    assert!(b.until(15.0, |b| b.chunks.len() >= 49 && b.health.is_some() && !b.teleports.is_empty()), "청크 {} 체력 {:?} 텔레포트 {:?}", b.chunks.len(), b.health, b.teleports);
}

#[test]
fn status_and_version_check() {
    let (h, addr) = server("v16_status");
    let mut s = TcpStream::connect(&addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut hs = Out::id(0);
    hs.varint(754).string("127.0.0.1").u16(25565).varint(1);
    s.write_all(&proto::frame(&hs.0, -1)).unwrap();
    s.write_all(&proto::frame(&Out::id(0).0, -1)).unwrap();
    let mut rd = BufReader::new(s.try_clone().unwrap());
    let p = proto::read_packet(&mut rd, -1).unwrap();
    let mut b = Buf::new(&p);
    assert_eq!(b.varint().unwrap(), 0);
    let j: serde_json::Value = serde_json::from_str(&b.string(32767).unwrap()).unwrap();
    assert_eq!(j["version"]["name"], "1.16.5");
    assert_eq!(j["version"]["protocol"], 754);
    let r = common::login_refused(h.port, "old").unwrap();
    assert!(r.contains("multiplayer.disconnect.outdated_client") && r.contains("1.16.5"), "{r}");
    h.stop();
}

#[test]
fn join_chunks_chat_keepalive() {
    let (h, addr) = server("v16_join");
    let mut b = Bot16::join(&addr, "host");
    ready(&mut b);
    assert!(b.eid > 0 && b.tags && b.tree > 10, "Login·태그·명령 트리");
    assert!(b.lights >= 49, "빛 패킷 (청크마다) {}", b.lights);
    let (x, z) = (b.pos.0.floor() as i32, b.pos.2.floor() as i32);
    assert_eq!(b.center, Some((x >> 4, z >> 4)), "시야 가운데 = 플레이어 청크");
    // 평지: 0 기반암 · 1,2 흙 · 3 잔디 — 1.16 평탄화 번호로
    assert_eq!(b.block(x, 0, z), Some(BEDROCK));
    assert_eq!(b.block(x, 1, z), Some(DIRT));
    assert_eq!(b.block(x, 3, z), Some(GRASS_BLOCK_SNOWY_FALSE));
    assert_eq!(b.block(x, 4, z), Some(0));
    b.chat("hello 1.16");
    assert!(b.until(5.0, |b| b.chat.iter().any(|c| c.contains("hello 1.16"))), "{:?}", b.chat);
    let long = "a".repeat(200);
    b.chat(&long);
    assert!(b.until(5.0, |b| b.chat.iter().any(|c| c.contains(&long))), "긴 채팅 (256)");
    for _ in 0..10 {
        let mut o = Out::id(0x12);
        o.f64(b.pos.0 + 0.2).f64(4.0).f64(b.pos.2).bool(true);
        b.pos.0 += 0.2;
        b.send(o);
        b.pump(0.05);
    }
    b.pump(1.0);
    assert_eq!(b.kicked, None);
    assert_eq!(b.teleports, vec![1]);
    h.stop();
}

#[test]
fn dig_place_inventory() {
    let (h, addr) = server("v16_dig");
    let mut b = Bot16::join(&addr, "host");
    ready(&mut b);
    let (x, z) = (b.pos.0.floor() as i32, b.pos.2.floor() as i32);
    // ---- iscmd ---- 1.16.5 서버 콘솔은 brigadier 문법 (정품 1.16 과 같음)
    h.command("gamemode creative host");
    b.pump(0.3);
    // sz PlayerAction 0 (창작 = 바로 깨짐)
    let mut o = Out::id(0x1B);
    o.varint(0).i64(pos14(x + 1, 3, z)).u8(1);
    b.send(o);
    assert!(b.until(5.0, |b| b.block(x + 1, 3, z) == Some(0)), "부수기 → {:?}", b.block(x + 1, 3, z));
    // tm SetCreativeModeSlot: 핫바 0 (칸 36) 에 돌 — 1.13 슬롯 꼴
    let mut o = Out::id(0x28);
    o.i16(36).bool(true).varint(ITEM_STONE).i8(64).u8(0);
    b.send(o);
    let mut o = Out::id(0x25);
    o.i16(0);
    b.send(o);
    b.pump(0.3);
    // ts UseItemOn: 주손, 위치, 면 1(위), 맞은 점, 안쪽 거짓
    let mut o = Out::id(0x2E);
    o.varint(0).i64(pos14(x + 2, 3, z)).varint(1).f32(0.5).f32(1.0).f32(0.5).bool(false);
    b.send(o);
    assert!(b.until(5.0, |b| b.block(x + 2, 4, z) == Some(STONE)), "놓기 → {:?}", b.block(x + 2, 4, z));
    // /give 흙 → 1.16 아이템 번호로 칸에
    h.command("gamemode survival host");
    h.command("give host minecraft:dirt 5");
    assert!(b.until(5.0, |b| b.slots.values().any(|s| *s == (ITEM_DIRT, 5))), "흙 5 {:?}", b.slots);
    assert_eq!(b.kicked, None);
    h.stop();
}

#[test]
fn mob_spawn_and_tab() {
    let (h, addr) = server("v16_mob");
    let mut b = Bot16::join(&addr, "host");
    ready(&mut b);
    h.command(&format!("summon minecraft:zombie {} 4 {}", b.pos.0 + 2.0, b.pos.2));
    // registries entity_type: zombie = 102
    assert!(b.until(5.0, |b| b.mobs.iter().any(|m| m.1 == 102)), "좀비 AddMob {:?}", b.mobs);
    // sh CommandSuggestion → pc
    let mut o = Out::id(0x06);
    o.varint(7).string("/gamemode ");
    b.send(o);
    assert!(b.until(5.0, |b| !b.suggest.is_empty()), "탭 완성 후보");
    assert_eq!(b.kicked, None);
    h.stop();
}

/// ---- content1165 ---- 1.16.5 와이어로 콘텐츠 모드 (예제 blocks_basic·items_basic·mob_basic — tools/sdk-check.sh 가 만드는 예제 wasm):
/// 번호 규칙(블록 1024..·아이템 ..29999), Hello·Ready·TabDefs 가 1.16 채널로, 크리에이티브 칸(1.16 아이템 번호 → 서버) → 놓기 → 받은 블록 상태 =
/// v5map 상태(정품 17112 끝 뒤), 부수기 → 공기, /give·/setblock·/summon 모드 이름, 알 → 운반 엔티티(갑옷 거치대 AddMob) + gesshoku:ent
#[test]
fn content_mods_over_1165_wire() {
    use mc189_isrv::v1165::v5map;
    use mc189_isrv::v5::{testkit::example_wasm, wire};
    let d = tmp("v16_content");
    let mods = d.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    for n in ["blocks_basic", "items_basic", "mob_basic"] {
        std::fs::write(mods.join(format!("{n}.wasm")), example_wasm(n)).unwrap();
    }
    let mut o = opts(&d.join("w"));
    o.port = 0;
    o.mods_dir = Some(mods);
    o.v5_register_ticks = 100;
    o.login_ticks = 300;
    let h = start(o).unwrap();
    h.command("gamerule doMobSpawning false");
    let addr = format!("127.0.0.1:{}", h.port);
    let mut b = Bot16::join(&addr, "host");
    assert!(b.until(8.0, |b| b.plug.iter().any(|(c, _)| c == "gesshoku:reg")), "Hello 가 1.16 채널로 안 온다: {:?}", b.plug.iter().map(|p| &p.0).collect::<Vec<_>>());
    assert!(b.plug.iter().any(|(c, d)| c == "minecraft:register" && d.split(|&x| x == 0).any(|n| n == b"gesshoku:reg")), "REGISTER → minecraft:register");
    let hl = b.plug.iter().find(|(c, _)| c == "gesshoku:reg").map(|(_, d)| wire::Hello::decode(d).unwrap()).unwrap();
    let nums: HashMap<String, u16> = hl.table.iter().map(|t| (t.name.clone(), t.num)).collect();
    eprintln!("[content1165] 번호표 {nums:?}");
    for (k, &n) in &nums {
        match mc189_isrv::v5::Kind::of_num(n) {
            Some(mc189_isrv::v5::Kind::Block) => assert!(v5map::is_block(n), "1.16.5 세계 블록 번호 {k} {n}"),
            Some(mc189_isrv::v5::Kind::Item) => assert!(v5map::is_item(n), "1.16.5 세계 아이템 번호 {k} {n}"),
            _ => {}
        }
    }
    let mut o = Out::id(0x0B);
    o.string("minecraft:register").bytes(b"gesshoku:reg\0gesshoku:modfetch");
    b.send(o);
    let hashes: Vec<(String, [u8; 32])> = hl.mods.iter().map(|m| (m.id.clone(), m.reg_hash)).collect();
    let mut o = Out::id(0x0B);
    o.string("gesshoku:reg").bytes(&wire::ready(&hashes));
    b.send(o);
    ready(&mut b);
    assert!(b.until(5.0, |b| b.plug.iter().any(|(c, _)| c == "gesshoku:content")), "TabDefs 없음");
    let (x, z) = (b.pos.0.floor() as i32, b.pos.2.floor() as i32);
    h.command("gamemode creative host");
    b.pump(0.3);
    // 크리에이티브 칸 36 ← 달 등 (1.16 아이템 번호 = 976 + 번호 − 256)
    let lamp = nums["blocks_basic:moon_lamp"];
    let lamp16 = v5map::item_down(lamp as i16, 0).unwrap();
    let mut o = Out::id(0x28);
    o.i16(36).bool(true).varint(lamp16).i8(16).u8(0);
    b.send(o);
    let mut o = Out::id(0x25);
    o.i16(0);
    b.send(o);
    b.pump(0.3);
    let mut o = Out::id(0x2E);
    o.varint(0).i64(pos14(x + 2, 3, z)).varint(1).f32(0.5).f32(1.0).f32(0.5).bool(false);
    b.send(o);
    let want = v5map::state_down(lamp << 4).unwrap();
    assert!(b.until(5.0, |b| b.block(x + 2, 4, z) == Some(want)), "놓기 → {:?} (바람 {want})", b.block(x + 2, 4, z));
    let mut o = Out::id(0x1B);
    o.varint(0).i64(pos14(x + 2, 4, z)).u8(1);
    b.send(o);
    assert!(b.until(5.0, |b| b.block(x + 2, 4, z) == Some(0)), "부수기 → {:?}", b.block(x + 2, 4, z));
    // /give 모드 아이템 (서바이벌)
    h.command("gamemode survival host");
    let shard = nums["items_basic:moon_shard"];
    h.command("give host items_basic:moon_shard 3");
    let shard16 = v5map::item_down(shard as i16, 0).unwrap();
    assert!(b.until(5.0, |b| b.slots.values().any(|s| *s == (shard16, 3))), "달 조각 3 → 1.16 번호 {shard16}: {:?}", b.slots);
    // 1.16 명령 (brigadier) 도 모드 이름: setblock · summon
    h.command(&format!("setblock {} 4 {} blocks_basic:moon_lamp", x + 3, z));
    assert!(b.until(5.0, |b| b.block(x + 3, 4, z) == Some(want)), "/setblock 모드 블록 → {:?}", b.block(x + 3, 4, z));
    // 소환 알: 383 + 엔티티 번호 → 1.16 번호 → 서버에서 알 → 운반 엔티티
    h.command("gamemode creative host");
    b.pump(0.3);
    let puff = nums["mob_basic:puff"];
    let egg16 = v5map::item_down(383, puff as i16).unwrap();
    let mut o = Out::id(0x28);
    o.i16(37).bool(true).varint(egg16).i8(2).u8(0);
    b.send(o);
    let mut o = Out::id(0x25);
    o.i16(1);
    b.send(o);
    b.pump(0.3);
    let mut o = Out::id(0x2E);
    o.varint(0).i64(pos14(x - 2, 3, z)).varint(1).f32(0.5).f32(1.0).f32(0.5).bool(false);
    b.send(o);
    let stand = 1; // registries entity_type: armor_stand = 1
    assert!(
        b.until(5.0, |b| b.plug.iter().any(|(c, d)| c == "gesshoku:ent" && mc189_isrv::v5::ent::decode_ent(d).is_some_and(|(_, _, n)| n == "mob_basic:puff"))),
        "알 → gesshoku:ent puff 없음"
    );
    let eid = b.plug.iter().filter(|(c, _)| c == "gesshoku:ent").filter_map(|(_, d)| mc189_isrv::v5::ent::decode_ent(d)).find(|e| e.2 == "mob_basic:puff").unwrap().0;
    // 갑옷 거치대는 1.16 에서 LivingEntity 라 AddMob (정품 ArmorStand.getAddEntityPacket = ClientboundAddMobPacket)
    assert!(b.until(3.0, |b| b.mobs.contains(&(eid, stand))), "운반 엔티티 AddMob(갑옷 거치대) eid {eid}: {:?} {:?}", b.mobs, b.objs);
    h.command(&format!("summon mob_basic:puff {} 4 {}", x as f64 + 0.5, z as f64 - 2.5));
    assert!(
        b.until(5.0, |b| b.plug.iter().filter(|(c, d)| c == "gesshoku:ent" && mc189_isrv::v5::ent::decode_ent(d).is_some_and(|(_, _, n)| n == "mob_basic:puff")).count() >= 2),
        "/summon 모드 몹"
    );
    assert_eq!(b.kicked, None);
    h.stop();
}
