//! ---- isdpack ---- 1.16.5 서버 모드 + 데이터팩 끝에서 끝 시험. 팩 = tests/data/isdpack/isdtest (직접 만든 것).
//! 봇은 1.16.5 패킷을 직접 읽고 쓴다 (isrv 와이어 코드 안 씀 — tests/v1165.rs 와 같은 방식, 필요한 것만).
//! 정품 대조는 tools/isdpack/compare.sh (같은 팩·같은 대본을 정품 1.16.5 서버에도).
mod common;
use common::tmp;
use mc189_isrv::proto::{self, Buf, Out};
use mc189_isrv::{start, Handle, NewWorld, Options};
use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// 정품 1.16.5 registries item 번호
const DIAMOND: i32 = 578;
const DIRT: i32 = 9;
const COBBLE: i32 = 14;
const SAND: i32 = 30;
const EMERALD: i32 = 827;

struct Bot {
    ws: TcpStream,
    rx: Receiver<Vec<u8>>,
    thr: i32,
    pos: Option<(f64, f64, f64)>,
    chat: Vec<String>,
    slots: HashMap<i16, (i32, i8)>,
    tags: Vec<Vec<u8>>,
    kicked: Option<String>,
    /// ---- isdpack2 ---- 받은 명령 트리(0x10) 수 · 제안(0x0F) 글들
    trees: usize,
    sugg: Vec<Vec<String>>,
}

fn skip_nbt(b: &mut Buf) {
    fn pay(b: &mut Buf, t: u8) {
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
                for _ in 0..b.i32().unwrap() {
                    pay(b, et);
                }
            }
            10 => loop {
                let et = b.u8().unwrap();
                if et == 0 {
                    break;
                }
                let n = b.u16().unwrap() as usize;
                b.take(n).unwrap();
                pay(b, et);
            },
            11 => {
                let n = b.i32().unwrap() as usize;
                b.take(n * 4).unwrap();
            }
            12 => {
                let n = b.i32().unwrap() as usize;
                b.take(n * 8).unwrap();
            }
            t => panic!("nbt {t}"),
        }
    }
    let t = b.u8().unwrap();
    if t != 0 {
        let n = b.u16().unwrap() as usize;
        b.take(n).unwrap();
        pay(b, t);
    }
}

fn pos14(x: i32, y: i32, z: i32) -> i64 {
    ((x as i64 & 0x3FF_FFFF) << 38) | ((z as i64 & 0x3FF_FFFF) << 12) | (y as i64 & 0xFFF)
}

impl Bot {
    fn join(addr: &str, name: &str) -> Bot {
        let s = TcpStream::connect(addr).unwrap();
        let mut ws = s.try_clone().unwrap();
        let mut hs = Out::id(0);
        hs.varint(754).string("127.0.0.1").u16(25565).varint(2);
        ws.write_all(&proto::frame(&hs.0, -1)).unwrap();
        let mut ls = Out::id(0);
        ls.string(name);
        ws.write_all(&proto::frame(&ls.0, -1)).unwrap();
        let mut rd = BufReader::new(s.try_clone().unwrap());
        let mut thr = -1;
        loop {
            let p = proto::read_packet(&mut rd, thr).unwrap();
            let mut b = Buf::new(&p);
            match b.varint().unwrap() {
                0x03 => thr = b.varint().unwrap(),
                0x02 => break,
                x => panic!("로그인 중 {x}"),
            }
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(p) = proto::read_packet(&mut rd, thr) {
                if tx.send(p).is_err() {
                    break;
                }
            }
        });
        Bot { ws, rx, thr, pos: None, chat: vec![], slots: HashMap::new(), tags: vec![], kicked: None, trees: 0, sugg: vec![] }
    }
    fn send(&mut self, o: Out) {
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
        match b.varint().unwrap() {
            0x1F => {
                let k = b.i64().unwrap();
                let mut o = Out::id(0x10);
                o.i64(k);
                self.send(o);
            }
            0x5B => self.tags.push(b.rest().to_vec()),
            0x10 => self.trees += 1,
            0x0F => {
                let (_tx, _st, _ln, n) = (b.varint().unwrap(), b.varint().unwrap(), b.varint().unwrap(), b.varint().unwrap());
                let mut v = Vec::new();
                for _ in 0..n {
                    v.push(b.string(32767).unwrap());
                    if b.bool().unwrap() {
                        b.string(262144).unwrap();
                    }
                }
                self.sugg.push(v);
            }
            0x0E => self.chat.push(b.string(262144).unwrap()),
            0x19 => self.kicked = Some(b.string(32767).unwrap()),
            0x34 => {
                let p = (b.f64().unwrap(), b.f64().unwrap(), b.f64().unwrap());
                let (yaw, pitch) = (b.f32().unwrap(), b.f32().unwrap());
                b.u8().unwrap();
                let tp = b.varint().unwrap();
                self.pos = Some(p);
                let mut o = Out::id(0x00);
                o.varint(tp);
                self.send(o);
                let mut o = Out::id(0x13);
                o.f64(p.0).f64(p.1).f64(p.2).f32(yaw).f32(pitch).bool(true);
                self.send(o);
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
            _ => {}
        }
    }
    fn pump(&mut self, secs: f64) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match self.rx.recv_timeout(left) {
                Ok(p) => self.absorb(p),
                Err(_) => break,
            }
        }
    }
    fn until(&mut self, secs: f64, f: impl Fn(&Bot) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            if f(self) {
                return true;
            }
            self.pump(0.05);
        }
        f(self)
    }
    fn chat_cmd(&mut self, t: &str) {
        let mut o = Out::id(0x03);
        o.string(t);
        self.send(o);
    }
    fn saw(&self, s: &str) -> bool {
        self.chat.iter().any(|c| c.contains(s))
    }
    fn creative(&mut self, slot: i16, id: i32, n: i8) {
        let mut o = Out::id(0x28);
        o.i16(slot).bool(true).varint(id).i8(n).u8(0);
        self.send(o);
    }
}

/// 태그 패킷 안 이름들 (blocks·items·fluids·entity_types)
fn tag_names(p: &[u8]) -> Vec<Vec<String>> {
    let mut b = Buf::new(p);
    let mut out = vec![];
    for _ in 0..4 {
        let mut v = vec![];
        for _ in 0..b.varint().unwrap() {
            v.push(b.string(256).unwrap());
            for _ in 0..b.varint().unwrap() {
                b.varint().unwrap();
            }
        }
        out.push(v);
    }
    assert_eq!(b.left(), 0, "태그 패킷 끝까지");
    out
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let p = e.path();
        let t = to.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &t);
        } else {
            std::fs::copy(&p, &t).unwrap();
        }
    }
}

/// ---- isdpack2 ---- 태그 패킷 본문(datapack::TAGS16)은 프로세스에 하나 — 팩이 다른 서버를 같은 프로세스에서 동시에 띄우면 섞인다. 시험을 차례로
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn server(tag: &str) -> (Handle, String, std::path::PathBuf) {
    server_with(tag, "isdpack/isdtest", "isdtest")
}

fn server_with(tag: &str, pack: &str, as_name: &str) -> (Handle, String, std::path::PathBuf) {
    let dir = tmp(tag);
    copy_dir(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(pack), &dir.join("datapacks").join(as_name));
    let mut o = Options::new(&dir);
    o.create = Some(NewWorld { name: "isdpack".into(), seed: 42, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 3;
    o.host = Some("host".into());
    o.props.ver = mc189_isrv::ver::SrvVer::V1_16_5;
    let h = start(o).unwrap();
    h.command("gamerule doMobSpawning false");
    let addr = format!("127.0.0.1:{}", h.port);
    (h, addr, dir)
}

#[test]
fn datapack_functions_tags_commands() {
    let _g = serial();
    let (h, addr, dir) = server("isd_fn");
    let mut b = Bot::join(&addr, "host");
    assert!(b.until(15.0, |b| b.pos.is_some() && !b.tags.is_empty()), "접속");
    // 접속 태그 패킷에 팩 태그 + vanilla 태그
    let n = tag_names(&b.tags[0]);
    assert!(n[0].contains(&"isd:soft".to_string()) && n[0].contains(&"minecraft:logs".to_string()), "blocks {:?}", n[0].len());
    assert!(n[1].contains(&"isd:gems".to_string()));
    // level.dat DataPacks 는 저장 때 — 함수 태그: hello + hello2 (+ 없는 선택 원소)
    b.chat_cmd("/function #isd:greet");
    assert!(b.until(5.0, |b| b.saw("isd hello2") && b.saw("commands.function.success.multiple")), "{:?}", b.chat);
    // 함수 안 function
    b.chat.clear();
    b.chat_cmd("/function isd:hello");
    assert!(b.until(5.0, |b| b.saw("isd hello2") && b.saw("commands.function.success.single")), "{:?}", b.chat);
    // /datapack list
    b.chat_cmd("/datapack list");
    assert!(b.until(5.0, |b| b.saw("commands.datapack.list.enabled.success") && b.saw("file/isdtest")), "{:?}", b.chat);
    // 끄기 → 태그 다시 (팩 태그 없음) → 켜기 → load 함수 다시 (tellraw)
    let before = b.tags.len();
    b.chat_cmd("/datapack disable \"file/isdtest\"");
    assert!(b.until(5.0, |b| b.tags.len() > before), "태그 다시 보냄");
    assert!(!tag_names(b.tags.last().unwrap())[0].contains(&"isd:soft".to_string()));
    b.chat.clear();
    b.chat_cmd("/datapack enable \"file/isdtest\"");
    assert!(b.until(5.0, |b| b.saw("isd loaded")), "켠 뒤 load {:?}", b.chat);
    b.chat.clear();
    b.chat_cmd("/reload");
    assert!(b.until(5.0, |b| b.saw("commands.reload.success") && b.saw("isd loaded")), "{:?}", b.chat);
    // tick 함수가 돌았나 (점수)
    h.command("save-all");
    b.pump(0.5);
    assert_eq!(b.kicked, None);
    h.stop();
    // level.dat 에 DataPacks
    let lv = mc189_isrv::nbt::read_gzip(&std::fs::read(dir.join("level.dat")).unwrap()).unwrap();
    let data = lv.compound("Data").expect("Data");
    let dp = data.compound("DataPacks").expect("DataPacks");
    let en: Vec<&str> = dp.list("Enabled").iter().filter_map(|t| t.str()).collect();
    assert_eq!(en, ["vanilla", "file/isdtest"]);
}

#[test]
fn datapack_recipes_loot_advancement() {
    let _g = serial();
    let (h, addr, _dir) = server("isd_craft");
    let mut b = Bot::join(&addr, "host");
    assert!(b.until(15.0, |b| b.pos.is_some()), "접속");
    // 2×2 조합칸(1..4): 흙 + 조약돌 → 다이아 3 (팩 shapeless)
    b.creative(1, DIRT, 1);
    b.creative(2, COBBLE, 1);
    assert!(b.until(5.0, |b| b.slots.get(&0) == Some(&(DIAMOND, 3))), "결과 칸 {:?}", b.slots.get(&0));
    b.creative(1, -1, 0);
    // 모래 2×2 → 에메랄드 2 (팩 shaped)
    for s in 1..=4 {
        b.creative(s, SAND, 1);
    }
    assert!(b.until(5.0, |b| b.slots.get(&0) == Some(&(EMERALD, 2))), "결과 칸 {:?}", b.slots.get(&0));
    for s in 1..=4 {
        let mut o = Out::id(0x28);
        o.i16(s).bool(false);
        b.send(o);
    }
    // 조합칸 비우기가 먼저 닿게 (생존이면 창작 칸 패킷을 안 받는다)
    b.pump(0.5);
    // 생존 부수기: 흙 → 다이아 2 (팩 노획표 minecraft:blocks/dirt) → 주우면 발전 과제 → 보상 함수 tellraw
    let p = b.pos.unwrap();
    let (x, y, z) = (p.0.floor() as i32 + 1, p.1.floor() as i32, p.2.floor() as i32);
    h.command(&format!("setblock {x} {y} {z} minecraft:dirt"));
    // 1.16.5 서버 = brigadier 문법 (iscmd 합친 뒤 `gamemode 0` 은 안 읽힌다)
    h.command("gamemode survival host");
    b.pump(0.5);
    let mut o = Out::id(0x1B);
    o.varint(0).i64(pos14(x, y, z)).u8(1);
    b.send(o);
    b.pump(1.2);
    let mut o = Out::id(0x1B);
    o.varint(2).i64(pos14(x, y, z)).u8(1);
    b.send(o);
    assert!(b.until(8.0, |b| b.slots.values().any(|s| *s == (DIAMOND, 2))), "다이아 2 줍기 {:?} {:?}", b.slots, b.chat);
    assert!(b.until(5.0, |b| b.saw("isd reward")), "발전 과제 보상 함수 {:?}", b.chat);
    assert_eq!(b.kicked, None);
    h.stop();
}

/// ---- isdpack2 ---- cmd13 디스패처: 함수 미리 읽기·함수 안 execute/function·블록/엔티티/아이템 태그 인수·/clear·탭 제안·reload 뒤 명령 트리
#[test]
fn datapack_cmd13_isd2() {
    let _g = serial();
    let (h, addr, _dir) = server_with("isd2_c13", "isdpack2/isd2", "isd2");
    let mut b = Bot::join(&addr, "host");
    assert!(b.until(15.0, |b| b.pos.is_some() && !b.tags.is_empty() && b.trees > 0), "접속");
    // 블록 태그: execute if block #tag · fill replace #tag (axis=x 는 안 맞음)
    b.chat_cmd("/function isd2:blocks");
    assert!(b.until(5.0, |b| b.saw("isd2 log ok") && b.saw("isd2 fill ok") && b.saw("commands.function.success.single")), "{:?}", b.chat);
    assert!(!b.saw("isd2 axis wrong"));
    // 함수 안 function · execute as @s run function · 함수 태그
    b.chat.clear();
    b.chat_cmd("/function isd2:nest");
    assert!(b.until(5.0, |b| b.chat.iter().filter(|c| c.contains("isd2 me ok")).count() == 2 && b.saw("commands.function.success.single")), "{:?}", b.chat);
    // 읽기 실패한 함수는 없다
    b.chat.clear();
    b.chat_cmd("/function isd2:bad");
    assert!(b.until(5.0, |b| b.saw("arguments.function.unknown")), "{:?}", b.chat);
    // 사슬 길이
    b.chat.clear();
    b.chat_cmd("/gamerule maxCommandChainLength 3");
    b.chat_cmd("/function isd2:chain");
    assert!(b.until(5.0, |b| b.chat.iter().any(|c| c.contains("commands.function.success.single") && c.contains("\"3\""))), "{:?}", b.chat);
    b.chat_cmd("/gamerule maxCommandChainLength 65536");
    // setblock #tag 거절 · 없는 태그
    b.chat.clear();
    b.chat_cmd("/setblock ~ ~3 ~ #minecraft:logs");
    b.chat_cmd("/execute if block ~ ~-1 ~ #minecraft:nope");
    assert!(b.until(5.0, |b| b.saw("argument.block.tag.disallowed") && b.saw("arguments.block.tag.unknown")), "{:?}", b.chat);
    // 엔티티 type=#
    b.chat.clear();
    b.chat_cmd("/summon minecraft:skeleton ~3 ~ ~3 {NoAI:1b}");
    b.chat_cmd("/execute if entity @e[type=#minecraft:skeletons]");
    assert!(b.until(5.0, |b| b.saw("commands.execute.conditional.pass_count")), "{:?}", b.chat);
    // clear #tag
    b.chat.clear();
    b.chat_cmd("/give @s minecraft:oak_log 5");
    b.pump(0.5);
    b.chat_cmd("/clear @s #minecraft:logs");
    assert!(b.until(5.0, |b| b.saw("commands.clear.success.single")), "{:?}", b.chat);
    b.chat_cmd("/clear @s #minecraft:logs");
    assert!(b.until(5.0, |b| b.saw("clear.failed.single")), "{:?}", b.chat);
    // 탭 제안 (ask_server)
    let mut o = Out::id(0x06);
    o.varint(7).string("/function isd2:c");
    b.send(o);
    assert!(b.until(5.0, |b| b.sugg.iter().any(|v| v.iter().any(|x| x == "isd2:chain") && v.iter().any(|x| x == "isd2:count"))), "{:?}", b.sugg);
    // reload 뒤 load 다시. 명령 트리는 정품처럼 다시 안 보낸다 (제안은 ask_server)
    let trees = b.trees;
    b.chat.clear();
    b.chat_cmd("/reload");
    assert!(b.until(5.0, |b| b.saw("isd2 loaded")), "{:?}", b.chat);
    b.pump(0.5);
    assert_eq!(b.trees, trees, "정품 1.16.5 는 reload 뒤 0x10 을 다시 안 보낸다");
    assert_eq!(b.kicked, None);
    h.stop();
}
