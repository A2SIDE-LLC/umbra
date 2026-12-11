//! v5 5단계 단위 시험 — 예제 `mob_basic`(진짜 wasm, 빌드해서 씀)과 WAT 시험 모드를 test_server 에 올려
//! 정의·해시·번호·저장 왕복·모드 빠짐·운반 패킷·훅 예산/트랩·떨굼·길찾기 도우미를 본다.

use super::ent::{self, hook, EntDef};
use super::testkit::{example_wasm, wat, T};
use crate::mob::living::Source;
use crate::mob::Extra;
use crate::nbt::Tag;
use crate::server::{test_server, Server};
use std::path::PathBuf;

const Y: f64 = 4.0;

fn with_mods(tag: &str, files: &[(&str, Vec<u8>)]) -> (Server, PathBuf) {
    let mut srv = test_server(&format!("v5e-{tag}"), 2);
    let base = crate::scratch().join(format!("v5ent-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mods = base.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    for (n, b) in files {
        std::fs::write(mods.join(n), b).unwrap();
    }
    let props = crate::props::Props::default();
    let v = super::srv::open(Some(&mods), &base.join("w"), &mut srv.level.data, &props).expect("v5 열기");
    super::block::install(Some(v.blocks.clone()));
    super::item::install(Some(v.items.clone()));
    ent::install(Some(v.ents.clone()));
    srv.world.v5_keep = true;
    srv.v5 = Some(v);
    (srv, base)
}

fn done(srv: Server, base: PathBuf) {
    drop(srv);
    super::block::install(None);
    super::item::install(None);
    ent::install(None);
    let _ = std::fs::remove_dir_all(base);
}

fn step(srv: &mut Server, n: u32) {
    for _ in 0..n {
        srv.tick += 1;
        srv.world.time += 1;
        crate::tick::world_tick(srv);
        crate::mob::tick(srv);
    }
}

fn mob<'a>(srv: &'a Server, eid: i32) -> &'a crate::mob::Mob {
    srv.mobs.list.iter().find(|m| m.eid == eid).expect("몹")
}

fn data(srv: &Server, eid: i32) -> Vec<u8> {
    match &mob(srv, eid).x {
        Extra::V5(v) => v.data.clone(),
        _ => panic!("v5 몹 아님"),
    }
}

fn puff(srv: &mut Server, x: f64, z: f64) -> i32 {
    let (num, def) = ent::by_name("mob_basic:puff").expect("puff 등록");
    ent::spawn(srv, num, def, x, Y, z)
}

#[test]
fn 정의_기본값과_틀린_정의() {
    let d = EntDef::parse("m", br#"{"name":"a"}"#).unwrap();
    // pk.<init> setSize(0.6,1.8) · aS = 높이×0.85 · pr.aX maxHealth 20 · movementSpeed 0.7 · ps followRange 16 · vv attackDamage 2
    assert_eq!((d.name.as_str(), d.width, d.height, d.health), ("m:a", 0.6, 1.8, 20.0));
    assert_eq!(d.eye, 1.8f32 * 0.85);
    assert_eq!((d.speed, d.follow, d.attack, d.kb_resist), (0.699999988079071, 16.0, 2.0, 0.0));
    // pr.bo / bp 기본 소리, ps.z null, ps.w 80
    assert_eq!((d.living_sound, d.hurt_sound, d.death_sound, d.talk), ("", "game.neutral.hurt", "game.neutral.die", 80));
    assert_eq!((d.hooks, d.fire_immune, d.despawn, d.drops.len()), (0, false, false, 0));
    let d = EntDef::parse("m", br#"{"name":"b","width":1.2,"height":0.5,"hooks":["tick","death"],"drops":[{"item":"minecraft:bone","count":[1,3],"chance":0.25}]}"#).unwrap();
    assert!(d.wants(hook::TICK) && d.wants(hook::DEATH) && !d.wants(hook::HURT));
    assert_eq!(d.eye, 0.5f32 * 0.85);
    assert_eq!((d.drops[0].min, d.drops[0].max, d.drops[0].chance), (1, 3, 0.25));
    // 정규 바이트: 같은 JSON (칸 순서만 다름) → 같은 바이트, 히트박스가 다르면 다른 바이트
    let a = EntDef::parse("m", br#"{"name":"c","width":1,"height":2}"#).unwrap().canon();
    let b = EntDef::parse("m", br#"{"height":2,"name":"c","width":1}"#).unwrap().canon();
    let c = EntDef::parse("m", br#"{"name":"c","width":1,"height":2.5}"#).unwrap().canon();
    assert_eq!(a, b);
    assert_ne!(a, c);
    for bad in [
        &br#"{"width":1}"#[..],
        br#"{"name":"Big"}"#,
        br#"{"name":"a","width":0}"#,
        br#"{"name":"a","width":9}"#,
        br#"{"name":"a","eye":3}"#,
        br#"{"name":"a","hooks":["fly"]}"#,
        br#"{"name":"a","drops":[{"item":"Other:Gem"}]}"#,
        br#"{"name":"a","drops":[{"item":"gem"}]}"#,
        br#"{"name":"a","drops":[{"item":"minecraft:bone","count":[3,1]}]}"#,
        br#"{"name":"a","hurt_sound":"Bad Sound"}"#,
        br#"[1]"#,
    ] {
        assert!(EntDef::parse("m", bad).is_err(), "{}", String::from_utf8_lossy(bad));
    }
}

/// 엔티티가 없는 모드의 등록 해시는 2단계 식 그대로 (1~3단계 모드는 해시가 안 바뀐다). 엔티티가 있으면 ents-v5 칸이 붙는다
#[test]
fn 엔티티_없는_등록_해시는_그대로() {
    use sha2::Digest;
    let mut r = super::Reg::default();
    r.add("ex", super::Kind::Block, "ore").unwrap();
    r.add("ex", super::Kind::Item, "gem").unwrap();
    r.add_def("ex", br#"{"name":"lamp","light":15}"#).unwrap();
    // 2단계 Reg::hash 식을 여기서 따로 계산
    let old = |r: &super::Reg| -> [u8; 32] {
        let mut h = sha2::Sha256::new();
        h.update(b"gesshoku-reg-v1");
        for (k, n) in &r.entries {
            h.update([*k as u8]);
            h.update((n.len() as u16).to_be_bytes());
            h.update(n.as_bytes());
        }
        h.update(b"blocks-v2");
        for d in &r.blocks {
            let c = d.canon();
            h.update((c.len() as u32).to_be_bytes());
            h.update(&c);
        }
        h.finalize().into()
    };
    assert_eq!(r.hash(), old(&r));
    let mut e = r.clone();
    assert_eq!(e.add_ent_def("ex", br#"{"name":"puff"}"#).unwrap(), 3);
    assert_eq!(e.entries.last().unwrap(), &(super::Kind::Entity, "ex:puff".to_string()));
    assert_ne!(e.hash(), old(&e));
    // 히트박스만 다른 정의 → 다른 해시 (접속 때 끊긴다)
    let mut f = r.clone();
    f.add_ent_def("ex", br#"{"name":"puff","width":0.7}"#).unwrap();
    assert_ne!(e.hash(), f.hash());
    // 번호 범위
    assert_eq!(super::Kind::of_num(32000), Some(super::Kind::Entity));
    assert_eq!(super::Kind::of_num(32767), Some(super::Kind::Entity));
    assert_eq!(super::Kind::of_num(31999), Some(super::Kind::Item));
}

/// 예제 몹: 번호 32000.., spawn 훅이 모드 바이트를 만들고 hurt 훅이 센다, 저장 태그 왕복 + 청크 저장 왕복
#[test]
fn 예제_몹_번호와_훅과_저장_왕복() {
    let (mut srv, base) = with_mods("save", &[("mob_basic.wasm", example_wasm("mob_basic"))]);
    let (num, def) = ent::by_name("mob_basic:puff").unwrap();
    assert!((super::ENT_MIN..=super::ENT_MAX).contains(&num), "번호 {num}");
    assert_eq!(srv.level.data.compound("Gesshoku").and_then(|g| g.compound("Registry")).and_then(|r| r.get("mob_basic:puff")).and_then(|t| t.int()), Some(num as i64));
    assert_eq!((def.width, def.height, def.health), (0.6, 0.9, 8.0));
    let eid = puff(&mut srv, 0.5, 0.5);
    {
        let m = mob(&srv, eid);
        assert_eq!((m.b.width, m.b.height, m.health, m.max_health()), (0.6, 0.9, 8.0, 8.0));
        assert_eq!(m.kind, crate::mob::Kind::V5);
    }
    step(&mut srv, 2);
    assert_eq!(data(&srv, eid).len(), 6, "spawn 훅 → data_set");
    // 맞히기 (틱 밖 피해) → 다음 틱 앞에 hurt 훅
    assert!(crate::mob::living::hurt_mob(&mut srv, eid, 1.0, Source::Fall, None, None));
    assert_eq!(mob(&srv, eid).health, 7.0);
    assert_eq!(mob(&srv, eid).hurt_time, 10, "pr.a: hurtTime = 10 (정품 몹 코드)");
    step(&mut srv, 1);
    assert_eq!(&data(&srv, eid)[2..4], &1u16.to_le_bytes(), "hurt 훅이 셌다");
    // 무적 틱 (pr.Z hurtResistantTime 20 중 10 넘는 동안은 같은 피해 이하 무시)
    assert!(!crate::mob::living::hurt_mob(&mut srv, eid, 1.0, Source::Fall, None, None));
    step(&mut srv, 1);
    assert_eq!(&data(&srv, eid)[2..4], &1u16.to_le_bytes(), "막힌 피해는 훅 없음");
    // 저장 태그 왕복
    let t = crate::mob::store::write(mob(&srv, eid));
    assert_eq!((t.str("id"), t.str("E")), (ent::SAVE_ID, "mob_basic:puff"));
    let r = crate::mob::store::read(&t, 1).expect("다시 읽기");
    match &r.x {
        Extra::V5(v) => assert_eq!((v.num, v.data.clone()), (num, data(&srv, eid))),
        _ => panic!(),
    }
    assert_eq!((r.health, r.b.pos, r.uuid), (7.0, mob(&srv, eid).b.pos, mob(&srv, eid).uuid));
    assert_eq!((r.b.width, r.b.height), (0.6, 0.9));
    // 청크 저장 왕복: 쓰고 몹 목록·청크를 비운 뒤 다시 읽기
    let (want_data, want_pos) = (data(&srv, eid), mob(&srv, eid).b.pos);
    let k = ((want_pos.x.floor() as i32) >> 4, (want_pos.z.floor() as i32) >> 4);
    crate::mob::store::store_all(&mut srv);
    srv.world.save(false).unwrap();
    srv.world.flush_saves().unwrap();
    crate::mob::store::after_store(&mut srv);
    srv.mobs.list.clear();
    srv.mobs.ingested.remove(&k);
    srv.world.chunks.remove(&k);
    srv.world.load_chunk(k.0, k.1);
    crate::mob::store::ingest(&mut srv);
    let back: Vec<&crate::mob::Mob> = srv.mobs.list.iter().filter(|m| m.kind == crate::mob::Kind::V5).collect();
    assert_eq!(back.len(), 1, "청크에서 다시 나온다");
    let b = back[0];
    match &b.x {
        Extra::V5(v) => assert_eq!((v.num, v.data.clone(), v.def.name.as_str()), (num, want_data, "mob_basic:puff")),
        _ => panic!(),
    }
    assert_eq!((b.b.pos, b.health), (want_pos, 7.0));
    let eid2 = b.eid;
    // 다시 읽은 몹도 훅이 돈다 (spawn 은 다시 안 옴 — 모드 바이트 그대로)
    step(&mut srv, 25);
    assert!(crate::mob::living::hurt_mob(&mut srv, eid2, 1.0, Source::Fall, None, None));
    step(&mut srv, 1);
    assert_eq!(&data(&srv, eid2)[2..4], &2u16.to_le_bytes());
    done(srv, base);
}

/// 모드가 빠진 세계: 태그를 몹으로 꺼내지 않고 청크에 그대로 둔다 (다시 넣으면 살아난다)
#[test]
fn 모드가_빠지면_태그가_청크에_남는다() {
    let mut srv = test_server("v5e-missing", 2);
    ent::install(None);
    let mut t = crate::nbt::Compound::new();
    t.set("id", Tag::Str(ent::SAVE_ID.into()));
    t.set("E", Tag::Str("gone:puff".into()));
    t.set("D", Tag::Bytes(vec![1, 2, 3]));
    t.set("Pos", Tag::doubles(&[0.5, 4.0, 0.5]));
    assert!(!ent::is_live_tag(&t));
    assert!(crate::mob::store::read(&t, 1).is_none());
    srv.mobs.ingested.remove(&(0, 0));
    let c = srv.world.chunks.get_mut(&(0, 0)).unwrap();
    c.extra.set("Entities", Tag::List(10, vec![Tag::Compound(t.clone())]));
    crate::mob::store::ingest(&mut srv);
    assert!(srv.mobs.list.is_empty());
    crate::mob::store::store_all(&mut srv);
    let kept: Vec<_> = srv.world.chunks[&(0, 0)].extra.list("Entities").iter().filter_map(|t| t.compound()).filter(|c| c.str("id") == ent::SAVE_ID).map(|c| c.str("E").to_string()).collect();
    assert_eq!(kept, vec!["gone:puff".to_string()], "저장 때도 그대로");
    // 같은 이름 모드가 생기면 몹으로
    let s = ent::EntSet::new([(32000u16, EntDef::parse("gone", br#"{"name":"puff"}"#).unwrap())]);
    ent::install(Some(std::sync::Arc::new(s)));
    assert!(ent::is_live_tag(&t));
    let m = crate::mob::store::read(&t, 1).unwrap();
    match &m.x {
        Extra::V5(v) => assert_eq!((v.num, v.data.clone()), (32000, vec![1, 2, 3])),
        _ => panic!(),
    }
    ent::install(None);
}

/// S3F gesshoku:ent 와 운반 엔티티 S0E 78 · 메타에 15 칸이 없다
#[test]
fn 운반_엔티티_패킷() {
    let p = ent::ent_packet(77, 32001, "m:puff");
    let mut r = crate::proto::Buf::new(&p.0[1..]);
    assert_eq!(p.0[0], 0x3F);
    assert_eq!(r.string(32767).unwrap(), ent::CH_ENT);
    assert_eq!(ent::decode_ent(r.rest()), Some((77, 32001, "m:puff")));
    assert_eq!(ent::decode_ent(&[0, 0, 0, 1, 0x7D, 0, 0, 5, b'a']), None, "길이가 안 맞으면 버림");
    let def = std::sync::Arc::new(EntDef::parse("m", br#"{"name":"puff","width":0.6,"height":0.9}"#).unwrap());
    let mut m = ent::new_mob(32001, def, 1.5, 4.0, -2.25, 9);
    m.eid = 77;
    m.yaw = 90.0;
    m.health = 13.0;
    let s = ent::carrier_spawn(&m);
    let mut r = crate::proto::Buf::new(&s.0[1..]);
    assert_eq!(s.0[0], 0x0E);
    assert_eq!(r.varint().unwrap(), 77);
    assert_eq!(r.u8().unwrap(), 78, "물체 78 갑옷 거치대");
    assert_eq!((r.i32().unwrap(), r.i32().unwrap(), r.i32().unwrap()), (48, 128, -72));
    assert_eq!((r.i8().unwrap(), r.i8().unwrap()), (0, 64), "pitch, yaw");
    assert_eq!(r.i32().unwrap(), 0, "물체 자료 0 (속도 없음)");
    assert!(r.rest().is_empty());
    // 메타: 칸 번호 목록
    let mut o = crate::proto::Out::id(0x1C);
    ent::carrier_meta(&mut o, &m);
    let b = &o.0[1..];
    let mut idx = Vec::new();
    let mut i = 0;
    while b[i] != 0x7F {
        let (ty, k) = (b[i] >> 5, b[i] & 31);
        idx.push(k);
        i += 1;
        i += match ty {
            0 => 1,
            1 => 2,
            2 | 3 => 4,
            4 => {
                let n = b[i] as usize; // 짧은 문자열 (varint 1바이트)
                n + 1
            }
            _ => panic!("예상 밖 종류 {ty}"),
        };
        if k == 0 {
            assert_eq!(b[i - 1] & 0x20, 0x20, "보이지 않음 깃발");
        }
        if k == 6 {
            assert_eq!(f32::from_be_bytes(b[i - 4..i].try_into().unwrap()), 13.0);
        }
    }
    assert_eq!(idx, vec![0, 1, 2, 3, 4, 6, 7, 8, 9, 10]);
    assert!(!idx.contains(&15), "um 15 = Rotations — 바이트를 보내면 정품 클라가 ClassCastException");
}

const ENT_IMPORTS: &str = r#"(import "mc_reg" "entity_def" (func $ent_def (param i32 i32) (result i32)))
  (import "mc_srv_ent" "nav_to" (func $nav_to (param i32 f64 f64 f64 f64) (result i32)))
  (import "mc_srv_ent" "nav_idle" (func $nav_idle (param i32) (result i32)))
  (import "mc_srv_ent" "nearest_player" (func $nearest (param i32 f64) (result i32)))
  (import "mc_srv_ent" "remove" (func $remove (param i32) (result i32)))"#;

/// 엔티티 하나(`b`, hooks tick·death) + 훅 몸통 (지역 $ev $ent $eid $src $by $amount)
fn ent_mod(id: &str, json_extra: &str, hook_body: &str) -> Vec<u8> {
    let json = format!(r#"{{"name":"b","hooks":["tick","death"]{json_extra}}}"#);
    let esc = json.replace('"', "\\\"");
    let body = format!(
        r#"(data (i32.const 2048) "{esc}")
  (func (export "mc_ent_hook") (param $ev i32) (param $ent i32) (param $eid i32) (param $src i32) (param $by i32) (param $amount f32) (result i32) {hook_body})"#
    );
    let common = format!("(drop (call $ent_def (i32.const 2048) (i32.const {})))", json.len());
    let t = T { id, imports: ENT_IMPORTS, body: &body, common_extra: &common, ..Default::default() };
    wat::parse_str(wat(&t)).unwrap()
}

fn spawn_of(srv: &mut Server, name: &str, x: f64, z: f64) -> i32 {
    let (num, def) = ent::by_name(name).unwrap();
    ent::spawn(srv, num, def, x, Y, z)
}

/// 트랩·무한 루프 tick 훅은 그 모드만 내리고 서버는 계속. 몹 몸은 남아 isrv 몹 코드(물리·피해)로 산다
#[test]
fn 트랩과_무한루프_몹_훅은_그_모드만_내린다() {
    let ok = ent_mod("ok", "", "(i32.const 0)");
    let looped = ent_mod("looper", "", "(loop $l (br $l)) (i32.const 0)");
    let trap = ent_mod("trapper", "", "unreachable");
    let (mut srv, base) = with_mods("trap", &[("a.wasm", ok), ("b.wasm", looped), ("c.wasm", trap)]);
    let e: Vec<i32> = ["ok:b", "looper:b", "trapper:b"].iter().enumerate().map(|(k, n)| spawn_of(&mut srv, n, k as f64 * 3.0 + 0.5, 0.5)).collect();
    let t = std::time::Instant::now();
    step(&mut srv, 3);
    assert!(t.elapsed() < std::time::Duration::from_secs(2), "무한 루프가 서버를 멈추지 않는다 {:?}", t.elapsed());
    let dead_of = |srv: &crate::server::Server| -> Vec<String> { srv.v5.as_ref().unwrap().runner.as_ref().unwrap().mods.iter().filter(|m| !m.alive()).map(|m| m.manifest.id.clone()).collect() };
    // ---- regfix ---- 트랩은 바로, 마감에 끊긴 무한 루프는 몰리면(10 초 안 3 번) 내린다 (v5/cut.rs)
    assert!(dead_of(&srv).contains(&"trapper".to_string()));
    for _ in 0..200 {
        if dead_of(&srv).len() == 2 {
            break;
        }
        // 예산 창은 서버 틱의 mc_server_tick 자리(Runner::tick)에서 닫힌다 — 이 시험 틀의 step 은 안 부른다
        srv.v5.as_mut().unwrap().runner.as_mut().unwrap().tick();
        step(&mut srv, 1);
    }
    assert_eq!(dead_of(&srv), vec!["looper", "trapper"]);
    let v = srv.v5.as_ref().unwrap();
    assert!(!v.busy);
    for &eid in &e {
        assert!(mob(&srv, eid).alive(), "몹 몸은 남는다");
    }
    assert!(crate::mob::living::hurt_mob(&mut srv, e[1], 2.0, Source::Fall, None, None), "내린 모드 몹도 정품 피해 코드");
    step(&mut srv, 30);
    done(srv, base);
}

/// tick 훅에서 길찾기(sw.a tryMoveToXYZ) → isrv 길·이동 도우미가 몹을 옮긴다. 플레이어가 없으면 nearest_player -1.
/// death 훅에서 남의 몹 remove 는 -1 (내 몹만)
#[test]
fn 길찾기_도우미가_몹을_옮긴다() {
    // tick: 길이 없으면 (6.5, 4, 0.5) 로. 플레이어가 있으면 트랩 (없어야 한다)
    let walker = ent_mod(
        "walker",
        r#","speed":0.25"#,
        "(if (i32.eq (local.get $ev) (i32.const 1)) (then
           (if (i32.ne (call $nearest (local.get $eid) (f64.const -1)) (i32.const -1)) (then unreachable))
           (if (call $nav_idle (local.get $eid)) (then (drop (call $nav_to (local.get $eid) (f64.const 6.5) (f64.const 4) (f64.const 0.5) (f64.const 1)))))))
         (i32.const 0)",
    );
    let (mut srv, base) = with_mods("nav", &[("w.wasm", walker), ("mob_basic.wasm", example_wasm("mob_basic"))]);
    let eid = spawn_of(&mut srv, "walker:b", 0.5, 0.5);
    step(&mut srv, 200);
    let p = mob(&srv, eid).b.pos;
    assert!((p.x - 6.5).abs() < 1.0 && (p.z - 0.5).abs() < 1.0 && (p.y - Y).abs() < 0.01, "길 끝에 왔다 {p:?}");
    assert!(srv.v5.as_ref().unwrap().runner.as_ref().unwrap().mods.iter().all(|m| m.alive()));
    done(srv, base);
}

/// 죽으면 정의 drops(정품 아이템)만 떨구고 death 훅, 20틱 뒤 사라진다 (pr.aZ onDeathUpdate)
#[test]
fn 죽으면_정품_아이템만_떨군다() {
    let (mut srv, base) = with_mods("drops", &[("mob_basic.wasm", example_wasm("mob_basic"))]);
    let mut seen = std::collections::BTreeSet::new();
    let mut total = 0;
    for k in 0..12 {
        let before = srv.entities.len();
        let eid = puff(&mut srv, 0.5 + k as f64, 0.5);
        step(&mut srv, 1);
        assert!(crate::mob::living::hurt_mob(&mut srv, eid, 100.0, Source::Player { eid: 999 }, None, None));
        assert!(!mob(&srv, eid).alive());
        step(&mut srv, 21);
        assert!(srv.mobs.list.iter().all(|m| m.eid != eid), "20틱 뒤 사라짐");
        for e in &srv.entities[before..] {
            if let crate::entity::Kind::Item { item, .. } = &e.kind {
                seen.insert(item.id);
                total += item.count as i32;
            }
        }
    }
    let allowed: std::collections::BTreeSet<i16> = [341, 287].into_iter().collect();
    assert!(seen.is_subset(&allowed), "슬라임볼(341)·실(287)만: {seen:?}");
    assert!(seen.len() == 2 && total > 0, "12 마리면 둘 다 나온다: {seen:?} {total}");
    done(srv, base);
}

/// (4단계와 합침) 정의 drops 에 v5 아이템 이름 — 예제 items_basic 의 달 조각이 이 세계 번호로 떨어진다
#[test]
fn 모드_아이템도_떨군다() {
    let dropper = ent_mod("dropper", r#","drops":[{"item":"items_basic:moon_shard","count":2},{"item":"nobody:thing"}]"#, "(i32.const 0)");
    let (mut srv, base) = with_mods("v5drop", &[("items_basic.wasm", example_wasm("items_basic")), ("d.wasm", dropper)]);
    let shard = super::item::with(|s| s.num("items_basic:moon_shard")).expect("달 조각 번호");
    assert!((super::ITEM_MIN..=super::ITEM_MAX).contains(&shard));
    let before = srv.entities.len();
    let eid = spawn_of(&mut srv, "dropper:b", 0.5, 0.5);
    step(&mut srv, 1);
    assert!(crate::mob::living::hurt_mob(&mut srv, eid, 100.0, Source::Fall, None, None));
    step(&mut srv, 2);
    let got: Vec<(i16, i8)> = srv.entities[before..]
        .iter()
        .filter_map(|e| match &e.kind {
            crate::entity::Kind::Item { item, .. } => Some((item.id, item.count)),
            _ => None,
        })
        .collect();
    assert_eq!(got, vec![(shard as i16, 2)], "모르는 이름(nobody:thing)은 건너뜀");
    done(srv, base);
}

/// ---- rtmgaps2 ---- 크기 하한 0.05 (RTM 원본 EntityBullet 0.05·EntityATC/TrainDetector 높이 0.0625):
/// 정의가 읽히고, 몹 상자가 그 크기이고, 공중에서 떨어져 땅(Y)에 멈춘다 (충돌). 0.05 밑은 그대로 거절
#[test]
fn rtmgaps2_작은_엔티티_크기() {
    let d = EntDef::parse("m", br#"{"name":"bullet","width":0.05,"height":0.05}"#).unwrap();
    assert_eq!((d.width, d.height), (0.05, 0.05));
    assert!((d.eye - 0.05 * 0.85).abs() < 1e-6, "눈 높이 기본 = 높이 × 0.85");
    let atc = EntDef::parse("m", br#"{"name":"atc","width":1,"height":0.0625}"#).unwrap();
    assert_eq!(atc.height, 0.0625);
    for bad in [&br#"{"name":"a","width":0.049}"#[..], br#"{"name":"a","height":0.04}"#, br#"{"name":"a","width":0.0}"#] {
        assert!(EntDef::parse("m", bad).is_err(), "{}", String::from_utf8_lossy(bad));
    }
    // 정규 바이트는 f32 비트 그대로 — 0.1 이상 정의는 예전과 같은 바이트, 작은 값은 다른 바이트
    assert_ne!(d.canon(), EntDef::parse("m", br#"{"name":"bullet","width":0.1,"height":0.1}"#).unwrap().canon());
    let m = ent::new_mob(32001, std::sync::Arc::new(atc), 0.5, 4.0, 0.5, 9);
    let bb = m.b.bb;
    assert!(((bb.max.x - bb.min.x) - 1.0).abs() < 1e-6 && ((bb.max.y - bb.min.y) - 0.0625).abs() < 1e-6, "몹 상자 = 정의 크기 {bb:?}");
    // 떨어져서 땅에 멈춤
    let bullet = ent_mod("tiny", r#","width":0.05,"height":0.05"#, "(i32.const 0)");
    let (mut srv, base) = with_mods("tiny", &[("t.wasm", bullet)]);
    let (num, def) = ent::by_name("tiny:b").unwrap();
    assert_eq!((def.width, def.height), (0.05, 0.05), "모드 등록도 0.05");
    let eid = ent::spawn(&mut srv, num, def, 0.5, Y + 3.0, 0.5);
    step(&mut srv, 60);
    let mb = mob(&srv, eid);
    assert!((mb.b.pos.y - Y).abs() < 0.01 && mb.b.on_ground, "땅에 멈춤 {:?}", mb.b.pos);
    assert!(((mb.b.bb.max.x - mb.b.bb.min.x) - 0.05).abs() < 1e-6, "스폰 뒤에도 상자 0.05");
    done(srv, base);
}
