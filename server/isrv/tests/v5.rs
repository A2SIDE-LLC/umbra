//! mods v5 1단계 접속 절차·번호표 저장 왕복·샌드박스 (docs/lanes/mods-v5.md §8). 127.0.0.1, 포트 0 (OS 가 고름 — isplug2).
mod common;

use common::Bot;
use mc189_isrv::proto::{Buf, Out};
use mc189_isrv::v5::testkit::{wat, T};
use mc189_isrv::v5::wire;
use std::path::{Path, PathBuf};

fn put(dir: &Path, file: &str, t: &T) -> Vec<u8> {
    std::fs::create_dir_all(dir).unwrap();
    let b = wat::parse_str(wat(t)).unwrap();
    std::fs::write(dir.join(file), &b).unwrap();
    b
}

fn ex() -> T<'static> {
    T { id: "ex", blocks: &["ore"], items: &["gem"], ..Default::default() }
}

fn server(world: &Path, mods: Option<&Path>, port: u16) -> mc189_isrv::Handle {
    let mut o = mc189_isrv::Options::new(world);
    o.create = Some(mc189_isrv::NewWorld { name: "v5".into(), seed: 5, game_mode: 1, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 1 });
    o.port = port; // ---- isplug2 ---- 부르는 쪽이 0 (빈 포트를 OS 가 고른다 — 고정 포트 충돌)
    o.view_distance = 2;
    o.work_threads = 1;
    o.login_ticks = 200;
    o.mods_dir = mods.map(Path::to_path_buf);
    o.v5_register_ticks = 30;
    mc189_isrv::start(o).unwrap()
}

/// 받은 S3F (채널, 본문)
fn payloads(b: &Bot) -> Vec<(String, Vec<u8>)> {
    b.log
        .iter()
        .filter(|p| p.first() == Some(&0x3F))
        .map(|p| {
            let mut r = Buf::new(&p[1..]);
            let ch = r.string(32767).unwrap();
            (ch, r.rest().to_vec())
        })
        .collect()
}

fn kicked(b: &Bot) -> Option<String> {
    b.log.iter().find(|p| p.first() == Some(&0x40)).map(|p| Buf::new(&p[1..]).string(32767).unwrap())
}

fn hello(b: &Bot) -> Option<wire::Hello> {
    payloads(b).into_iter().find(|(c, _)| c == "gesshoku:reg").map(|(_, d)| wire::Hello::decode(&d).unwrap())
}

fn c17(b: &mut Bot, ch: &str, data: &[u8]) {
    let mut o = Out::id(0x17);
    o.string(ch).bytes(data);
    b.send(o);
}

fn register(b: &mut Bot) {
    c17(b, "REGISTER", b"gesshoku:reg\0gesshoku:modfetch");
}

fn chunks(b: &Bot) -> usize {
    b.log.iter().filter(|p| matches!(p.first(), Some(&0x21) | Some(&0x26))).count()
}

fn registry(world: &Path) -> Vec<(String, i64)> {
    let l = mc189_isrv::level::Level::load(world).unwrap();
    l.data.compound("Gesshoku").and_then(|g| g.compound("Registry")).map(|r| r.0.iter().map(|(k, v)| (k.clone(), v.int().unwrap())).collect()).unwrap_or_default()
}

fn base(tag: &str) -> PathBuf {
    common::tmp(&format!("v5-{tag}"))
}

#[test]
fn 빈_등록_모드로_멀티_접속하면_등록표가_청크보다_먼저() {
    let d = base("join");
    let mods = d.join("mods");
    put(&mods, "ex.wasm", &ex());
    let h = server(&d.join("w"), Some(&mods), 0);
    let mut b = Bot::join(h.port, "tester");
    assert!(b.until(5.0, |b| hello(b).is_some()), "Hello 가 안 왔다");
    let hl = hello(&b).unwrap();
    assert_eq!(hl.mods.len(), 1);
    assert_eq!(hl.mods[0].id, "ex");
    let names: Vec<(String, u16)> = hl.table.iter().map(|t| (t.name.clone(), t.num)).collect();
    assert_eq!(names, vec![("ex:ore".to_string(), 512), ("ex:gem".to_string(), 4096)]);
    // REGISTER 이 Hello 보다 먼저, Hello 는 첫 청크보다 먼저
    let pos_reg = b.log.iter().position(|p| p.first() == Some(&0x3F) && Buf::new(&p[1..]).string(100).unwrap() == "gesshoku:reg").unwrap();
    assert!(b.log[..pos_reg].iter().all(|p| !matches!(p.first(), Some(&0x21) | Some(&0x26))));
    // 확인 전에는 청크가 안 온다 (REGISTER 만 보내고 Ready 는 아직)
    register(&mut b);
    b.pump(1.5);
    assert_eq!(chunks(&b), 0, "Ready 전에 청크가 왔다");
    assert!(kicked(&b).is_none());
    let hashes: Vec<(String, [u8; 32])> = hl.mods.iter().map(|m| (m.id.clone(), m.reg_hash)).collect();
    c17(&mut b, "gesshoku:reg", &wire::ready(&hashes));
    assert!(b.until(8.0, |b| chunks(b) > 0), "Ready 뒤에 청크가 안 왔다");
    assert!(kicked(&b).is_none());
    drop(b);
    h.stop();
    assert_eq!(registry(&d.join("w")), vec![("ex:ore".to_string(), 512), ("ex:gem".to_string(), 4096)]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn 등록_해시가_다르면_끊는다() {
    let d = base("mismatch");
    let mods = d.join("mods");
    put(&mods, "ex.wasm", &ex());
    let h = server(&d.join("w"), Some(&mods), 0);
    let mut b = Bot::join(h.port, "tester");
    assert!(b.until(5.0, |b| hello(b).is_some()));
    register(&mut b);
    c17(&mut b, "gesshoku:reg", &wire::ready(&[("ex".to_string(), [0xAB; 32])]));
    assert!(b.until(5.0, |b| kicked(b).is_some()));
    let k = kicked(&b).unwrap();
    assert!(k.contains("모드 판이 서버와 다릅니다: ex"), "{k}");
    assert_eq!(chunks(&b), 0);
    drop(b);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn 바닐라_클라는_refuse_로_끊고_v5_없는_서버는_그대로() {
    let d = base("vanilla");
    let mods = d.join("mods");
    put(&mods, "ex.wasm", &ex());
    let h = server(&d.join("w"), Some(&mods), 0);
    // 바닐라 클라: MC|Brand vanilla 만 보내고 REGISTER 을 모른다
    let mut b = Bot::join(h.port, "vanilla");
    let mut brand = Out::id(0x17);
    brand.string("MC|Brand").string("vanilla");
    b.send(brand);
    assert!(b.until(6.0, |b| kicked(b).is_some()), "바닐라 클라를 안 끊었다");
    assert!(kicked(&b).unwrap().contains("이 서버는 月蝕 클라가 필요합니다"));
    assert_eq!(chunks(&b), 0);
    drop(b);
    h.stop();
    // v5 모드 없는 서버(모드 폴더에 v1~v4 만 있어도): gesshoku:reg 없음, 청크 바로
    let mods2 = d.join("mods2");
    std::fs::create_dir_all(&mods2).unwrap();
    std::fs::write(mods2.join("old.wasm"), wat::parse_str(r#"(module (memory (export "memory") 1) (func (export "mc_abi") (result i32) i32.const 1) (func (export "mc_alloc") (param i32) (result i32) i32.const 0) (func (export "mc_init")) (@custom "mc189-mod" "{\"id\":\"old\"}"))"#).unwrap()).unwrap();
    let h = server(&d.join("w2"), Some(&mods2), 0);
    let mut b = Bot::join(h.port, "vanilla");
    assert!(b.until(8.0, |b| chunks(b) > 0));
    assert!(hello(&b).is_none() && kicked(&b).is_none());
    assert!(payloads(&b).iter().all(|(c, _)| !c.starts_with("gesshoku:reg") && c != "REGISTER"));
    drop(b);
    h.stop();
    assert!(registry(&d.join("w2")).is_empty());
    assert!(!mc189_isrv::level::Level::load(&d.join("w2")).unwrap().data.has("Gesshoku"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn 서명_없는_모드_받기와_거절() {
    let d = base("fetch");
    let mods = d.join("mods");
    let bytes = put(&mods, "ex.wasm", &ex());
    let h = server(&d.join("w"), Some(&mods), 0);
    let mut b = Bot::join(h.port, "tester");
    assert!(b.until(5.0, |b| hello(b).is_some()));
    let hl = hello(&b).unwrap();
    assert!(!hl.mods[0].signed);
    register(&mut b);
    let sha = hl.mods[0].sha256;
    c17(&mut b, "gesshoku:modfetch", &wire::want(&[sha, [1; 32]]));
    let mut got: Option<Vec<u8>> = None;
    let mut gone = false;
    b.until(5.0, |b| {
        for (c, data) in payloads(b) {
            if c != "gesshoku:modfetch" {
                continue;
            }
            match wire::decode_fetch(&data).unwrap() {
                wire::Fetch::Part { sha: s, total, offset, data } if s == sha => {
                    let g = got.get_or_insert_with(|| vec![0; total as usize]);
                    g[offset as usize..offset as usize + data.len()].copy_from_slice(data);
                }
                wire::Fetch::Gone(s) if s == [1; 32] => gone = true,
                _ => {}
            }
        }
        got.is_some() && gone
    });
    let got = got.expect("모드 조각이 안 왔다");
    assert_eq!(got, bytes);
    assert_eq!(mc189_isrv::v5::sha256(&got), sha);
    assert!(gone, "없는 sha 에 Gone 이 안 왔다");
    // 거절 → 끊김
    c17(&mut b, "gesshoku:reg", &wire::refuse("사용자가 거절"));
    assert!(b.until(5.0, |b| kicked(b).is_some()));
    assert!(kicked(&b).unwrap().contains("모드 받기를 거절했습니다"));
    drop(b);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}

/// 청크 (0,0) 의 (1,100,1) 칸을 직접 읽고 쓴다 (서버를 멈춘 뒤)
fn poke(world: &Path, keep: bool, set: Option<u16>) -> u16 {
    let mut w = mc189_isrv::world::World::new(world, 0, mc189_isrv::gen::for_level(5, "flat", "", false));
    w.v5_keep = keep;
    w.load_chunk(0, 0);
    if let Some(s) = set {
        w.set(1, 100, 1, s);
        w.save(false).unwrap();
        w.flush_saves().unwrap();
    }
    w.get(1, 100, 1)
}

#[test]
fn 모드를_빼고_다시_넣어도_번호와_블록이_남는다() {
    let d = base("roundtrip");
    let (mods, empty, other, world) = (d.join("mods"), d.join("empty"), d.join("other"), d.join("w"));
    put(&mods, "ex.wasm", &ex());
    std::fs::create_dir_all(&empty).unwrap();
    put(&other, "zz.wasm", &T { id: "zz", blocks: &["x"], ..Default::default() });
    // 1) 모드 있음: 번호 붙이기
    server(&world, Some(&mods), 0).stop();
    assert_eq!(registry(&world), vec![("ex:ore".to_string(), 512), ("ex:gem".to_string(), 4096)]);
    // 세계에 ex:ore(512) 블록 하나 (meta 3)
    assert_eq!(poke(&world, true, Some(512 << 4 | 3)), 512 << 4 | 3);
    // 2) 모드 빠짐: 번호표는 그대로(자리표시), 청크의 칸도 그대로 (예전처럼 공기로 지우지 않는다)
    let h = server(&world, Some(&empty), 0);
    let mut b = Bot::join(h.port, "tester");
    // 클라에 보일 v5 모드가 없으니 접속 절차 없이 청크가 온다 — 칸은 번호 그대로
    assert!(b.until(8.0, |b| b.block(1, 100, 1).is_some()));
    assert_eq!(b.block(1, 100, 1), Some(512 << 4 | 3));
    drop(b);
    h.stop();
    assert_eq!(registry(&world), vec![("ex:ore".to_string(), 512), ("ex:gem".to_string(), 4096)]);
    assert_eq!(poke(&world, true, None), 512 << 4 | 3);
    // 3) 다른 모드만: 새 이름은 빈 번호 257, ex 번호는 지켜진다
    server(&world, Some(&other), 0).stop();
    assert_eq!(registry(&world), vec![("ex:ore".to_string(), 512), ("zz:x".to_string(), 513), ("ex:gem".to_string(), 4096)]);
    assert_eq!(poke(&world, true, None), 512 << 4 | 3);
    // 4) ex 를 다시 넣으면 같은 번호로 살아난다 (Hello 에 missing 아님)
    let h = server(&world, Some(&mods), 0);
    let mut b = Bot::join(h.port, "tester");
    assert!(b.until(5.0, |b| hello(b).is_some()));
    let hl = hello(&b).unwrap();
    let ore = hl.table.iter().find(|t| t.name == "ex:ore").unwrap();
    assert_eq!((ore.num, ore.missing), (512, false));
    assert!(hl.table.iter().find(|t| t.name == "zz:x").unwrap().missing);
    register(&mut b);
    let hashes: Vec<(String, [u8; 32])> = hl.mods.iter().map(|m| (m.id.clone(), m.reg_hash)).collect();
    c17(&mut b, "gesshoku:reg", &wire::ready(&hashes));
    assert!(b.until(8.0, |b| b.block(1, 100, 1).is_some()));
    assert_eq!(b.block(1, 100, 1), Some(512 << 4 | 3));
    drop(b);
    h.stop();
    assert_eq!(poke(&world, true, None), 512 << 4 | 3);
    // 대조: 번호표 없는 세계(예전 동작)는 512 번 칸을 공기로 지운다 — v5 없는 세계 동작이 그대로인지
    assert_eq!(poke(&world, false, None), 0);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn 트랩과_무한루프_모드가_서버를_안_멈춘다() {
    let d = base("sandbox");
    let mods = d.join("mods");
    put(&mods, "a_trap.wasm", &T { id: "a_trap", blocks: &["t"], server_tick: Some("unreachable"), ..Default::default() });
    put(&mods, "b_loop.wasm", &T { id: "b_loop", blocks: &["l"], server_tick: Some("(loop $l (br $l))"), ..Default::default() });
    put(&mods, "c_ok.wasm", &ex());
    let h = server(&d.join("w"), Some(&mods), 0);
    let t0 = h.ticks();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let n = h.ticks() - t0;
    assert!(n >= 20, "서버 틱이 멈췄다: 1.5초에 {n} 틱");
    // 내린 모드도 등록은 남아 접속 절차에 그대로 나온다 (블록 데이터 보존)
    let mut b = Bot::join(h.port, "tester");
    assert!(b.until(5.0, |b| hello(b).is_some()));
    let hl = hello(&b).unwrap();
    assert_eq!(hl.mods.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), vec!["a_trap", "b_loop", "ex"]);
    register(&mut b);
    let hashes: Vec<(String, [u8; 32])> = hl.mods.iter().map(|m| (m.id.clone(), m.reg_hash)).collect();
    c17(&mut b, "gesshoku:reg", &wire::ready(&hashes));
    assert!(b.until(8.0, |b| chunks(b) > 0));
    drop(b);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}

/// 옛 규칙 세계(모드 블록이 1.12 정품 아이템 번호 432 에 붙음 — 1.12 접속에서 후렴과로 보이던 버그)를 열면
/// 번호표가 512 로 옮겨지고(Gesshoku.Moved 432→512), 청크의 432 칸도 512 로 읽힌다. 다시 열어도 그대로 (mods-v5.md §2)
#[test]
fn 옛_규칙_세계의_432번_블록은_512로_옮겨진다() {
    let d = base("moved");
    let (mods, world) = (d.join("mods"), d.join("w"));
    put(&mods, "ex.wasm", &ex());
    server(&world, Some(&mods), 0).stop();
    // 옛 세계 흉내: 번호표를 432 로 되돌리고 청크에 432 칸
    let mut l = mc189_isrv::level::Level::load(&world).unwrap();
    let mut g = l.data.compound("Gesshoku").cloned().unwrap();
    let mut r = g.compound("Registry").cloned().unwrap();
    r.set("ex:ore", mc189_isrv::nbt::Tag::Int(432));
    g.set("Registry", mc189_isrv::nbt::Tag::Compound(r));
    l.data.set("Gesshoku", mc189_isrv::nbt::Tag::Compound(g));
    l.save(None).unwrap();
    assert_eq!(registry(&world), vec![("ex:ore".to_string(), 432), ("ex:gem".to_string(), 4096)]);
    assert_eq!(poke(&world, true, Some(432 << 4 | 3)), 432 << 4 | 3);
    // 새 서버로 열기: 접속한 클라는 512 를 받는다
    let h = server(&world, Some(&mods), 0);
    let mut b = Bot::join(h.port, "tester");
    assert!(b.until(5.0, |b| hello(b).is_some()));
    let hl = hello(&b).unwrap();
    assert_eq!(hl.table.iter().find(|t| t.name == "ex:ore").unwrap().num, 512);
    register(&mut b);
    let hashes: Vec<(String, [u8; 32])> = hl.mods.iter().map(|m| (m.id.clone(), m.reg_hash)).collect();
    c17(&mut b, "gesshoku:reg", &wire::ready(&hashes));
    assert!(b.until(8.0, |b| b.block(1, 100, 1).is_some()));
    assert_eq!(b.block(1, 100, 1), Some(512 << 4 | 3), "청크의 옛 432 칸이 512 로");
    drop(b);
    h.stop();
    assert_eq!(registry(&world), vec![("ex:ore".to_string(), 512), ("ex:gem".to_string(), 4096)]);
    let l = mc189_isrv::level::Level::load(&world).unwrap();
    let moved = l.data.compound("Gesshoku").and_then(|g| g.compound("Moved")).map(|m| m.0.iter().map(|(k, v)| (k.clone(), v.int().unwrap())).collect::<Vec<_>>());
    assert_eq!(moved, Some(vec![("432".to_string(), 512)]));
    // 저장된 청크는 이제 512 (옮김 표 없이 읽어도)
    assert_eq!(poke(&world, true, None), 512 << 4 | 3);
    // 한 번 더 열어도 번호·칸 그대로
    server(&world, Some(&mods), 0).stop();
    assert_eq!(registry(&world), vec![("ex:ore".to_string(), 512), ("ex:gem".to_string(), 4096)]);
    assert_eq!(poke(&world, true, None), 512 << 4 | 3);
    let _ = std::fs::remove_dir_all(&d);
}
