//! v5 3단계 단위 시험 — 예제 `blocks_logic`(진짜 wasm, 빌드해서 씀)과 WAT 시험 모드를 test_server 에 올려
//! 정품 블록과 섞인 레드스톤·예약 틱·타일 엔티티·저장 왕복·트랩·끝없는 사슬을 본다.

use super::block::{self, hook};
use super::logic;
use super::testkit::{example_wasm, roomy_props, wat, T};
use crate::server::{test_server, Server};
use std::path::PathBuf;

const Y: i32 = 4;

/// test_server 에 모드 폴더(파일들)를 열어 붙인다
fn with_mods(tag: &str, files: &[(&str, Vec<u8>)]) -> (Server, PathBuf) {
    with_mods_props(tag, files, &crate::props::Props::default())
}

fn with_mods_props(tag: &str, files: &[(&str, Vec<u8>)], props: &crate::props::Props) -> (Server, PathBuf) {
    let mut srv = test_server(&format!("v5l-{tag}"), 2);
    let base = crate::scratch().join(format!("v5logic-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mods = base.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    for (n, b) in files {
        std::fs::write(mods.join(n), b).unwrap();
    }
    let v = super::srv::open(Some(&mods), &base.join("w"), &mut srv.level.data, props).expect("v5 열기");
    block::install(Some(v.blocks.clone()));
    srv.world.v5_keep = true;
    srv.v5 = Some(v);
    (srv, base)
}

fn logic_srv(tag: &str) -> (Server, PathBuf) {
    // 예제 동작 시험 — 예산이 넉넉한 설정 (testkit::roomy_props). WAT 트랩·무한 루프 시험은 기본 예산 그대로
    with_mods_props(tag, &[("blocks_logic.wasm", example_wasm("blocks_logic"))], &roomy_props())
}

fn num(name: &str) -> u16 {
    block::with(|s| s.num(&format!("blocks_logic:{name}"))).unwrap()
}

fn id(srv: &Server, x: i32, y: i32, z: i32) -> u16 {
    srv.world.get(x, y, z) >> 4
}

/// 진짜 서버 틱처럼 모드 틱(`srv::tick` — 훅 예산 창을 여기서 비운다)도 돌린다. 빠지면 시험 내내 한 예산 창(2 ms)에
/// 훅이 쌓여, 기계가 바쁠 때 창을 다 쓴 뒤의 훅이 조용히 건너뛰어진다 (램프 시험이 부하에 따라 91·94 줄에서 깨졌다)
fn step(srv: &mut Server, n: u32) {
    for _ in 0..n {
        srv.tick += 1;
        srv.world.time += 1;
        super::srv::tick(srv);
        crate::tick::world_tick(srv);
    }
}

fn done(srv: Server, base: PathBuf) {
    drop(srv);
    block::install(None);
    let _ = std::fs::remove_dir_all(base);
}

/// (a) 정품 레버 → v5 램프, 정품 레드스톤 램프와 같은 지연 (켜기 바로, 끄기 4틱 뒤)
#[test]
fn 램프는_정품_램프와_같은_지연으로_켜지고_꺼진다() {
    let (mut srv, base) = logic_srv("lamp");
    let (lamp, lit) = (num("lamp"), num("lamp_lit"));
    // 레버(0,Y,1) 양쪽에 v5 램프(1,Y,1)·정품 램프(-1,Y,1)
    crate::tick::set_block(&mut srv, 1, Y, 1, lamp << 4);
    crate::tick::set_block(&mut srv, -1, Y, 1, 123 << 4);
    crate::tick::set_block(&mut srv, 0, Y, 1, (69 << 4) | 5);
    assert_eq!((id(&srv, 1, Y, 1), id(&srv, -1, Y, 1)), (lamp, 123));
    // 레버 켜기 (정품 activate 와 같은 두 줄)
    crate::tick::set_block(&mut srv, 0, Y, 1, (69 << 4) | 13);
    crate::redstone::update_around(&mut srv, 0, Y, 1);
    assert_eq!(id(&srv, 1, Y, 1), lit, "켜기는 바로");
    assert_eq!(id(&srv, -1, Y, 1), 124, "정품 램프도 바로");
    srv.world.flush_light();
    assert_eq!(srv.world.light(false, 1, Y + 1, 1), 14, "켜진 v5 램프 빛 15 → 위 칸 14");
    // 끄기: 4틱 동안은 켜진 채, 4틱째에 둘 다 꺼짐
    crate::tick::set_block(&mut srv, 0, Y, 1, (69 << 4) | 5);
    crate::redstone::update_around(&mut srv, 0, Y, 1);
    let mut trace = Vec::new();
    for _ in 0..6 {
        trace.push((id(&srv, 1, Y, 1) == lit, id(&srv, -1, Y, 1) == 124));
        step(&mut srv, 1);
    }
    assert_eq!(trace, vec![(true, true), (true, true), (true, true), (true, true), (false, false), (false, false)], "v5 램프와 정품 램프 시각이 같다");
    // 끄는 중에 다시 켜면 안 꺼진다 (예약 틱이 updateTick 에서 전원을 다시 본다)
    crate::tick::set_block(&mut srv, 0, Y, 1, (69 << 4) | 13);
    crate::redstone::update_around(&mut srv, 0, Y, 1);
    crate::tick::set_block(&mut srv, 0, Y, 1, (69 << 4) | 5);
    crate::redstone::update_around(&mut srv, 0, Y, 1);
    step(&mut srv, 2);
    crate::tick::set_block(&mut srv, 0, Y, 1, (69 << 4) | 13);
    crate::redstone::update_around(&mut srv, 0, Y, 1);
    step(&mut srv, 6);
    assert_eq!((id(&srv, 1, Y, 1), id(&srv, -1, Y, 1)), (lit, 124));
    // 전원 있는 자리에 놓으면 onBlockAdded 가 바로 켠다
    crate::tick::set_block(&mut srv, 0, Y, 2, lamp << 4);
    assert_eq!(id(&srv, 0, Y, 2), lit, "레버 옆에 놓은 램프");
    done(srv, base);
}

/// (b) 우클릭으로 도는 다이얼 → 정품 가루·피스톤 (v5 → 정품 신호)
#[test]
fn 다이얼_전력이_정품_가루와_피스톤에_간다() {
    let (mut srv, base) = logic_srv("dial");
    let dial = num("dial");
    crate::tick::set_block(&mut srv, 0, Y, 0, dial << 4);
    crate::tick::set_block(&mut srv, 0, Y, 1, 55 << 4); // 가루 (남쪽)
    crate::tick::set_block(&mut srv, 1, Y, 0, (33 << 4) | 1); // 피스톤 (동쪽, 위를 봄)
    assert_eq!(srv.world.get(0, Y, 1) & 15, 0);
    let mut metas = Vec::new();
    for k in 0..5 {
        let s = srv.world.get(0, Y, 0);
        let r = logic::fire(&mut srv, hook::USE, 0, Y, 0, s, 1, 1);
        assert_eq!(r, 1, "우클릭 처리함");
        step(&mut srv, 3);
        let m = srv.world.get(0, Y, 0) & 15;
        metas.push(m);
        assert_eq!(srv.world.get(0, Y, 1) & 15, m * 5, "가루 세기 = 상태×5 (k={k})");
        let ext = srv.world.get(1, Y, 0) & 8 != 0;
        assert_eq!(ext, m > 0, "피스톤은 전력이 있으면 밀린다 (k={k}, m={m})");
    }
    assert_eq!(metas, vec![1, 2, 3, 0, 1]);
    done(srv, base);
}

/// (c) 카운터: 예약 틱마다 세고 타일 엔티티에 저장, 비교기가 값을 읽는다, 우클릭 = 0, 저장 왕복
#[test]
fn 카운터는_예약틱마다_세고_비교기로_낸다() {
    let (mut srv, base) = logic_srv("counter");
    let c = num("counter");
    crate::tick::set_block(&mut srv, 0, Y, 0, c << 4);
    // 비교기 (1,Y,0): 입력 = 서쪽(카운터). meta 1 = FACING 서
    crate::tick::set_block(&mut srv, 1, Y, 0, (149 << 4) | 1);
    crate::redstone_diode::diode_placed(&mut srv, 1, Y, 0);
    let count = |srv: &Server| logic::te_data(srv, 0, Y, 0).map(|d| u32::from_le_bytes(d[..4].try_into().unwrap()));
    assert_eq!(count(&srv), Some(0));
    step(&mut srv, 20 * 3 + 5);
    assert_eq!(count(&srv), Some(3));
    assert_eq!(logic::comparator_value(&srv, 0, Y, 0), 3);
    assert_eq!(crate::redstone_diode::comparator_output(&srv, 1, Y, 0), 3, "정품 비교기 출력");
    step(&mut srv, 20 * 14);
    assert_eq!(count(&srv), Some(17));
    assert_eq!(crate::redstone_diode::comparator_output(&srv, 1, Y, 0), 1, "17 % 16");
    // 클라 바이트
    let k = logic::te(&srv, 0, Y, 0).unwrap();
    assert_eq!(k.get("K"), Some(&crate::nbt::Tag::Bytes(17u32.to_le_bytes().to_vec())));
    let pkt = logic::te_packet(k).unwrap();
    assert_eq!(pkt.0[0], 0x3F);
    // 우클릭 = 0
    let s = srv.world.get(0, Y, 0);
    assert_eq!(logic::fire(&mut srv, hook::USE, 0, Y, 0, s, 1, 1), 1);
    assert_eq!(count(&srv), Some(0));
    step(&mut srv, 40);
    assert_eq!(count(&srv), Some(2));
    // 저장 왕복: 청크를 쓰고 비운 뒤 다시 읽기 → 블록·타일·예약 틱이 그대로, 다시 센다
    crate::tileticks::store_all(&mut srv);
    srv.world.save(false).unwrap();
    srv.world.flush_saves().unwrap();
    crate::tileticks::after_store(&mut srv);
    let mut fresh = crate::tick::Scheduled::default();
    crate::tick::swap_sched(&mut fresh);
    srv.world.chunks.remove(&(0, 0));
    srv.world.load_chunk(0, 0);
    assert_eq!(id(&srv, 0, Y, 0), c, "v5 블록 칸 보존");
    assert_eq!(count(&srv), Some(2), "타일 엔티티 D 보존");
    crate::tileticks::ingest(&mut srv);
    assert!(crate::tick::pending_in(0, 0, 0, 0).iter().any(|t| t.5 == c), "예약 틱 보존 (TileTicks 이름 blocks_logic:counter)");
    step(&mut srv, 21);
    assert_eq!(count(&srv), Some(3), "다시 읽은 뒤에도 센다");
    // 부수면 타일도 사라진다 (REMOVED 훅 뒤)
    crate::tick::break_block(&mut srv, 0, Y, 0, None, false);
    assert!(logic::te(&srv, 0, Y, 0).is_none());
    assert!(!srv.world.chunks[&(0, 0)].extra.list("TileEntities").iter().any(|t| t.compound().is_some_and(|c| c.str("id") == logic::TE_ID)));
    done(srv, base);
}

/// (d) 깨는 기계: 정품 레드스톤 블록 신호가 오르면 4틱 뒤 앞 칸을 부수고 떨군다 (디스펜서 규칙)
#[test]
fn 깨는_기계는_신호가_오르면_앞_칸을_부순다() {
    let (mut srv, base) = logic_srv("breaker");
    let b = num("breaker");
    // meta 0 = 남쪽을 보며 놓음 → 앞 = 북 (0,Y,-1)
    crate::tick::set_block(&mut srv, 0, Y, 0, b << 4);
    crate::tick::set_block(&mut srv, 0, Y, -1, 3 << 4);
    let items0 = srv.entities.len();
    crate::tick::set_block(&mut srv, 1, Y, 0, 152 << 4);
    assert_eq!(srv.world.get(0, Y, 0) & 4, 4, "triggered");
    step(&mut srv, 3);
    assert_eq!(id(&srv, 0, Y, -1), 3, "4틱 전엔 그대로");
    step(&mut srv, 1);
    assert_eq!(id(&srv, 0, Y, -1), 0, "4틱째 부숨");
    assert!(srv.entities.len() > items0, "떨굼");
    // 신호가 그대로면 다시 안 부순다, 끄면 triggered 내림
    crate::tick::set_block(&mut srv, 0, Y, -1, 1 << 4);
    step(&mut srv, 10);
    assert_eq!(id(&srv, 0, Y, -1), 1);
    crate::tick::set_block(&mut srv, 1, Y, 0, 0);
    assert_eq!(srv.world.get(0, Y, 0) & 4, 0);
    done(srv, base);
}

/// 울타리·판유리·벽은 꽉 찬 불투명 v5 블록에만 붙는다 (isrv 물리)
#[test]
fn 울타리는_꽉_찬_v5_블록에_붙는다() {
    let full = br#"{"name":"cube"}"#;
    let glassy = br#"{"name":"glassy","translucent":true}"#;
    let half = br#"{"name":"half","collision":[[0,0,0,1,0.5,1]]}"#;
    let set = block::BlockSet::new([(432, block::BlockDef::parse("t", full).unwrap()), (433, block::BlockDef::parse("t", glassy).unwrap()), (434, block::BlockDef::parse("t", half).unwrap())]);
    block::install(Some(std::sync::Arc::new(set)));
    struct W(u16, u16);
    impl crate::mob::phys::BlockAccess for W {
        fn raw(&self, x: i32, _y: i32, z: i32) -> u16 {
            match (x, z) {
                (0, 0) => self.0,
                (1, 0) => self.1,
                _ => 0,
            }
        }
    }
    let t = crate::mob::blocks::table();
    let boxes = |w: &W| {
        let mut out = Vec::new();
        let mask = crate::mob::phys::Aabb::new(-2.0, -2.0, -2.0, 3.0, 3.0, 3.0);
        crate::mob::blocks::add_boxes(w, t, 0, 1, 0, &mask, &mut out);
        out.iter().map(|b| [b.min.x, b.min.z, b.max.x, b.max.z].map(f64::to_bits)).collect::<Vec<_>>()
    };
    // 울타리 85·철창 101·조약돌 벽 139: 꽉 찬 v5 = 정품 돌과 같은 모양, 투명·반 칸 v5 = 옆이 공기일 때와 같은 모양
    for fence in [85u16, 101, 139] {
        let (stone, air) = (boxes(&W(fence << 4, 1 << 4)), boxes(&W(fence << 4, 0)));
        assert_ne!(stone, air, "{fence}: 대조군 (돌에 붙으면 모양이 다르다)");
        assert_eq!(boxes(&W(fence << 4, 432 << 4)), stone, "{fence}: 꽉 찬 v5 에 붙음");
        assert_eq!(boxes(&W(fence << 4, 433 << 4)), air, "{fence}: 투명 v5 엔 안 붙음");
        assert_eq!(boxes(&W(fence << 4, 434 << 4)), air, "{fence}: 반 칸 v5 엔 안 붙음");
    }
    block::install(None);
    // 묶음이 없으면 v5 번호는 공기처럼 (예전 그대로)
    assert_eq!(boxes(&W(85 << 4, 432 << 4)), boxes(&W(85 << 4, 0)));
}

// ------------------------------------------------------------------ WAT 시험 모드 (샌드박스·사슬)

const HOOK_IMPORTS: &str = r#"(import "mc_srv_block" "get" (func $get (param i32 i32 i32) (result i32)))
  (import "mc_srv_block" "set" (func $set (param i32 i32 i32 i32) (result i32)))"#;

fn hook_mod(id: &str, body: &str) -> Vec<u8> {
    let defs: &[&str] = &[r#"{"name":"b","states":2,"hooks":["neighbor","use"]}"#];
    let f = format!(r#"(func (export "mc_block_hook") (param $ev i32) (param $blk i32) (param $x i32) (param $y i32) (param $z i32) (param $m i32) (param $a i32) (param $b i32) (result i32) {body})"#);
    let t = T { id, defs, imports: HOOK_IMPORTS, body: &f, ..Default::default() };
    wat::parse_str(wat(&t)).unwrap()
}

/// 트랩·무한 루프 훅은 그 모드만 내리고 서버는 계속 (다른 모드 훅은 계속 돈다)
#[test]
fn 트랩과_무한루프_훅은_그_모드만_내린다() {
    let ok = hook_mod("ok", "(i32.const 1)");
    let looped = hook_mod("looper", "(loop $l (br $l)) (i32.const 0)");
    let trap = hook_mod("trapper", "unreachable");
    let (mut srv, base) = with_mods("trap", &[("a.wasm", ok), ("b.wasm", looped), ("c.wasm", trap)]);
    let n = |m: &str| block::with(|s| s.num(&format!("{m}:b"))).unwrap();
    for (k, m) in ["ok", "looper", "trapper"].iter().enumerate() {
        crate::tick::set_block(&mut srv, k as i32 * 3, Y, 0, n(m) << 4);
    }
    let t = std::time::Instant::now();
    let r: Vec<i32> = ["ok", "looper", "trapper"].iter().enumerate().map(|(k, m)| logic::fire(&mut srv, hook::USE, k as i32 * 3, Y, 0, n(m) << 4, 1, 0)).collect();
    assert!(t.elapsed() < std::time::Duration::from_millis(500), "무한 루프가 서버를 멈추지 않는다 {:?}", t.elapsed());
    assert_eq!(r, vec![1, 0, 0]);
    // ---- regfix ---- 마감에 끊긴 무한 루프는 그 호출만 실패 — 10 초 안 3 번째에 내린다 (v5/cut.rs)
    for _ in 0..2 {
        assert!(srv.v5.as_ref().unwrap().runner.as_ref().unwrap().mods.iter().find(|m| m.manifest.id == "looper").unwrap().alive());
        // 예산 창(끊긴 호출이 다 씀)은 Runner::tick 에서 닫힌다
        srv.v5.as_mut().unwrap().runner.as_mut().unwrap().tick();
        assert_eq!(logic::fire(&mut srv, hook::USE, 3, Y, 0, n("looper") << 4, 1, 0), 0);
    }
    let v = srv.v5.as_ref().unwrap();
    let dead: Vec<&str> = v.runner.as_ref().unwrap().mods.iter().filter(|m| !m.alive()).map(|m| m.manifest.id.as_str()).collect();
    assert_eq!(dead, vec!["looper", "trapper"]);
    // 내린 모드 블록은 그대로 남고 훅만 안 돈다, 살아 있는 모드는 계속
    assert_eq!(id(&srv, 3, Y, 0), n("looper"));
    assert_eq!(logic::fire(&mut srv, hook::USE, 3, Y, 0, n("looper") << 4, 1, 0), 0);
    assert_eq!(logic::fire(&mut srv, hook::USE, 0, Y, 0, n("ok") << 4, 1, 0), 1);
    step(&mut srv, 5);
    done(srv, base);
}

/// 서로 끝없이 깨우는 v5 블록 둘 (이웃이 바뀌면 자기 상태를 뒤집음) — 줄이 DRAIN_MAX 에서 끊기고 서버는 계속
#[test]
fn 끝없는_훅_사슬은_끊긴다() {
    // NEIGHBOR(4) 이면 set(x,y,z, get ^ 1)
    let flip = hook_mod("flip", "(if (i32.eq (local.get $ev) (i32.const 4)) (then (drop (call $set (local.get $x) (local.get $y) (local.get $z) (i32.xor (call $get (local.get $x) (local.get $y) (local.get $z)) (i32.const 1)))))) (i32.const 0)");
    let (mut srv, base) = with_mods("chain", &[("flip.wasm", flip)]);
    let n = block::with(|s| s.num("flip:b")).unwrap();
    srv.world.set(0, Y, 0, n << 4);
    srv.world.set(1, Y, 0, n << 4);
    let t = std::time::Instant::now();
    // 둘 옆에 돌을 놓아 첫 이웃 알림
    crate::tick::set_block(&mut srv, 0, Y + 1, 0, 1 << 4);
    assert!(t.elapsed() < std::time::Duration::from_secs(2), "{:?}", t.elapsed());
    assert!(srv.v5.as_ref().unwrap().pending.is_empty());
    assert!(!srv.v5.as_ref().unwrap().busy);
    // 사슬이 끊긴 뒤에도 세계는 돈다
    step(&mut srv, 3);
    crate::tick::set_block(&mut srv, 5, Y, 5, 1 << 4);
    assert_eq!(id(&srv, 5, Y, 5), 1);
    done(srv, base);
}

/// 훅 밖(서버 주소 없음)에서 mc_srv_block 은 -1, mc_server_init 에서 불러도 서버를 못 만진다
#[test]
fn 훅_밖에서는_서버를_못_만진다() {
    let body = r#"(func (export "mc_server_init") (if (i32.ne (call $get (i32.const 0) (i32.const 4) (i32.const 0)) (i32.const -1)) (then unreachable)))"#;
    let t = T { id: "outside", imports: HOOK_IMPORTS, body, ..Default::default() };
    let (srv, base) = with_mods("outside", &[("o.wasm", wat::parse_str(wat(&t)).unwrap())]);
    assert_eq!(srv.v5.as_ref().unwrap().runner.as_ref().unwrap().mods.len(), 1, "올라옴 (밖에서 -1 이라 트랩 안 함)");
    done(srv, base);
}
