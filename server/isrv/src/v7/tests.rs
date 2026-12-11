//! mods v7 「몸」 시험 — WAT 작은 모드(mc_abi 7)를 test_server 에 올려 `mc_srv_body` 함수마다 본다 (docs/lanes/mods-v7.md §8).

use super::{bank_close, check_abi, phys, rot_decode, rot_encode, seat, seat_decode, seat_encode, seat_offset, split_mod_sound, valid_sound, MobV7, Seat};
use crate::mob::living::Source;
use crate::mob::Extra;
use crate::server::{test_server, Server};
use crate::v5::ent;
use crate::v5::testkit::{wat, T};
use std::path::PathBuf;
use std::time::Duration;

const Y: f64 = 4.0;

fn with_mods(tag: &str, files: &[(&str, Vec<u8>)]) -> (Server, PathBuf) {
    let mut srv = test_server(&format!("v7-{tag}"), 2);
    let base = crate::scratch().join(format!("v7-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mods = base.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    for (n, b) in files {
        std::fs::write(mods.join(n), b).unwrap();
    }
    let props = crate::props::Props::default();
    let v = crate::v5::srv::open(Some(&mods), &base.join("w"), &mut srv.level.data, &props).expect("v5 열기");
    crate::v5::block::install(Some(v.blocks.clone()));
    crate::v5::item::install(Some(v.items.clone()));
    ent::install(Some(v.ents.clone()));
    srv.world.v5_keep = true;
    srv.v5 = Some(v);
    (srv, base)
}

fn done(srv: Server, base: PathBuf) {
    drop(srv);
    crate::v5::block::install(None);
    crate::v5::item::install(None);
    ent::install(None);
    let _ = std::fs::remove_dir_all(base);
}

fn step(srv: &mut Server, n: u32) {
    for _ in 0..n {
        srv.tick += 1;
        srv.world.time += 1;
        crate::v5::srv::tick(srv);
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

fn i32at(d: &[u8], a: usize) -> i32 {
    i32::from_le_bytes(d[a..a + 4].try_into().unwrap())
}
fn f32at(d: &[u8], a: usize) -> f32 {
    f32::from_le_bytes(d[a..a + 4].try_into().unwrap())
}

const IMPORTS: &str = r#"(import "mc_reg" "entity_def" (func $ent_def (param i32 i32) (result i32)))
  (import "mc_srv_ent" "data_set" (func $data_set (param i32 i32 i32) (result i32)))
  (import "mc_srv_body" "set_pos" (func $set_pos (param i32 f64 f64 f64 f32 f32) (result i32)))
  (import "mc_srv_body" "set_physics" (func $set_physics (param i32 i32) (result i32)))
  (import "mc_srv_body" "mount" (func $mount (param i32 i32) (result i32)))
  (import "mc_srv_body" "dismount" (func $dismount (param i32) (result i32)))
  (import "mc_srv_body" "rider" (func $rider (param i32) (result i32)))
  (import "mc_srv_body" "vehicle" (func $vehicle (param i32) (result i32)))
  (import "mc_srv_body" "seat" (func $seat (param i32 f32 f32 f32 i32) (result i32)))
  (import "mc_srv_body" "input" (func $input (param i32 i32) (result i32)))
  (import "mc_srv_body" "overlap" (func $overlap (param f64 f64 f64 f64 f64 f64 i32 i32 i32) (result i32)))
  (import "mc_srv_body" "push" (func $push (param i32 f64 f64 f64) (result i32)))
  (import "mc_srv_body" "blocked" (func $blocked (param f64 f64 f64 f64 f64 f64) (result i32)))
  (import "mc_srv_body" "budget_left_us" (func $left (result i32)))
  (import "mc_srv_body" "sound" (func $sound (param i32 i32 f64 f64 f64 f32 f32) (result i32)))"#;

/// 엔티티 `car` (hooks tick·hurt) + 훅 몸통. abi 7
fn body_mod(id: &str, abi: u32, hook_body: &str) -> Vec<u8> {
    let json = r#"{"name":"car","width":2.0,"height":1.0,"health":200,"hooks":["tick","hurt"]}"#;
    let esc = json.replace('"', "\\\"");
    let body = format!(
        r#"(data (i32.const 2048) "{esc}")
  (data (i32.const 2400) "sounds/horn.ogg")
  (global $hr (mut i32) (i32.const 99))
  (global $dr (mut i32) (i32.const 99))
  (func (export "mc_ent_hook") (param $ev i32) (param $ent i32) (param $eid i32) (param $src i32) (param $by i32) (param $amount f32) (result i32) {hook_body})"#
    );
    let common = format!("(drop (call $ent_def (i32.const 2048) (i32.const {})))", json.len());
    let t = T { id, imports: IMPORTS, body: &body, common_extra: &common, abi, ..Default::default() };
    wat::parse_str(wat(&t)).unwrap()
}

/// 기본 시험 모드: tick 마다 물리 FREEZE|EVERY_TICK, 좌석 (0, 1.5, 1) YAW_FOLLOW, 자리 (0.5, 10, 0.5) yaw 90 으로 놓고
/// [hr, dr, input 결과, input 16, overlap 수, 남은 µs, blocked, rider, vehicle(rider), vehicle(나)] 를 data 에. hurt: 플레이어가 때리면 mount(그 사람),
/// 몹이 때리면 set_pos(그 몹) (남의 몹 → -1). 두 번째 플레이어 타격(hr 이 0 일 때)이면 dismount
const HOOK: &str = r#"
  (if (i32.eq (local.get $ev) (i32.const 2)) (then
    (if (i32.eq (local.get $src) (i32.const 1))
      (then
        (if (i32.eq (global.get $hr) (i32.const 0))
          (then (global.set $dr (call $dismount (local.get $by))))
          (else (global.set $hr (call $mount (local.get $by) (local.get $eid)))))
        (drop (call $sound (i32.const 2400) (i32.const 15) (f64.const 0.5) (f64.const 10) (f64.const 0.5) (f32.const 1) (f32.const 1))))
      (else (global.set $hr (call $set_pos (local.get $by) (f64.const 0) (f64.const 30) (f64.const 0) (f32.const 0) (f32.const 0)))))))
  (if (i32.eq (local.get $ev) (i32.const 1)) (then
    (drop (call $set_physics (local.get $eid) (i32.const 5)))
    (drop (call $seat (local.get $eid) (f32.const 0) (f32.const 1.5) (f32.const 1) (i32.const 1)))
    (drop (call $set_pos (local.get $eid) (f64.const 0.5) (f64.const 10) (f64.const 0.5) (f32.const 90) (f32.const 0)))
    (i32.store (i32.const 3000) (global.get $hr))
    (i32.store (i32.const 3004) (global.get $dr))
    (i32.store (i32.const 3008) (call $input (local.get $eid) (i32.const 3012)))
    (i32.store (i32.const 3028) (call $overlap (f64.const -2) (f64.const 9) (f64.const -2) (f64.const 3) (f64.const 13) (f64.const 3) (i32.const 1) (i32.const 3100) (i32.const 4)))
    (i32.store (i32.const 3032) (call $left))
    (i32.store (i32.const 3036) (call $blocked (f64.const 0.1) (f64.const 3.5) (f64.const 0.1) (f64.const 0.9) (f64.const 4.5) (f64.const 0.9)))
    (i32.store (i32.const 3040) (call $rider (local.get $eid)))
    (i32.store (i32.const 3044) (call $vehicle (call $rider (local.get $eid))))
    (i32.store (i32.const 3048) (call $vehicle (local.get $eid)))
    (drop (call $data_set (local.get $eid) (i32.const 3000) (i32.const 52)))))
  (i32.const 0)"#;

fn add_player(srv: &mut Server, eid: i32, x: f64, z: f64) -> (usize, std::sync::mpsc::Receiver<crate::conn::Msg>) {
    let (conn, rx) = crate::conn::Conn::test();
    let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
    p.joined = true;
    p.on_ground = true;
    p.x = x;
    p.y = Y;
    p.z = z;
    for cx in -2..=2 {
        for cz in -2..=2 {
            p.sent.insert((cx, cz));
        }
    }
    srv.players.push(p);
    (srv.players.len() - 1, rx)
}

fn spawn_car(srv: &mut Server, id: &str) -> i32 {
    let (num, def) = ent::by_name(&format!("{id}:car")).unwrap();
    ent::spawn(srv, num, def, 0.5, Y, 0.5)
}

fn packets(rx: &std::sync::mpsc::Receiver<crate::conn::Msg>) -> Vec<Vec<u8>> {
    rx.try_iter()
        .filter_map(|m| match m {
            crate::conn::Msg::Packet(b) => Some(b),
            crate::conn::Msg::PacketParts(h, _) => Some(h),
            _ => None,
        })
        .collect()
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn 얼린_몹은_중력없이_set_pos_자리_그대로() {
    let (mut srv, base) = with_mods("freeze", &[("a.wasm", body_mod("body", 7, HOOK))]);
    let eid = spawn_car(&mut srv, "body");
    step(&mut srv, 20);
    let m = mob(&srv, eid);
    assert_eq!((m.b.pos.x, m.b.pos.y, m.b.pos.z), (0.5, 10.0, 0.5), "물리 끔: 틱 사이 중력에 안 처짐");
    assert_eq!((m.yaw, m.b.vel.y), (90.0, 0.0));
    let v = match &m.x {
        Extra::V5(v) => v.v7,
        _ => unreachable!(),
    };
    assert_eq!(v.phys, phys::FREEZE | phys::EVERY_TICK);
    assert_eq!(v.seat, Some(Seat { x: 0.0, y: 1.5, z: 1.0, flags: seat::YAW_FOLLOW }));
    let d = data(&srv, eid);
    assert_eq!(i32at(&d, 8), -1, "탄 사람 없으면 input -1");
    assert_eq!(i32at(&d, 40), -1, "rider -1");
    assert_eq!(i32at(&d, 36), 1, "y 4 아래 평지(3) 와 y 3.5..4.5 상자는 막힘");
    assert!(i32at(&d, 32) > 0, "남은 예산 µs {}", i32at(&d, 32));
    assert!(srv.v5.as_ref().unwrap().runner.as_ref().unwrap().mods[0].alive());
    done(srv, base);
}

/// 같은 일을 물리를 켠 채로 하면 (set_physics 없이 한 번만 set_pos) 떨어진다 — 대조군
#[test]
fn 대조군_물리_켠_몹은_떨어진다() {
    let hook = r#"(if (i32.eq (local.get $ev) (i32.const 1)) (then
        (if (i32.eqz (global.get $dr)) (then) (else
          (drop (call $set_pos (local.get $eid) (f64.const 0.5) (f64.const 10) (f64.const 0.5) (f32.const 0) (f32.const 0)))
          (global.set $dr (i32.const 0)))))) (i32.const 0)"#;
    let (mut srv, base) = with_mods("fall", &[("a.wasm", body_mod("body", 7, hook))]);
    let eid = spawn_car(&mut srv, "body");
    step(&mut srv, 5);
    let y = mob(&srv, eid).b.pos.y;
    assert!(y < 10.0 && y > Y, "중력: {y}");
    done(srv, base);
}

#[test]
fn 남의_몹은_set_pos_못함() {
    let (mut srv, base) = with_mods("other", &[("a.wasm", body_mod("body", 7, HOOK))]);
    let eid = spawn_car(&mut srv, "body");
    let pig = crate::mob::summon(&mut srv, crate::mob::Kind::Pig, 3.5, Y, 3.5);
    step(&mut srv, 1);
    let ppos = mob(&srv, pig).b.pos;
    assert!(crate::mob::living::hurt_mob(&mut srv, eid, 1.0, Source::Mob { eid: pig, kind: crate::mob::Kind::Pig }, None, None));
    step(&mut srv, 2);
    assert_eq!(i32at(&data(&srv, eid), 0), -1, "정품 몹 set_pos → -1");
    assert!((mob(&srv, pig).b.pos.y - ppos.y).abs() < 1.0, "돼지는 그대로");
    done(srv, base);
}

#[test]
fn 타기_좌석_입력_겹침_내리기_소리() {
    let (mut srv, base) = with_mods("ride", &[("a.wasm", body_mod("body", 7, HOOK))]);
    let eid = spawn_car(&mut srv, "body");
    let (pi, rx) = add_player(&mut srv, 900, 3.5, 3.5);
    step(&mut srv, 2);
    assert!(crate::mob::living::hurt_mob(&mut srv, eid, 1.0, Source::Player { eid: 900 }, None, None));
    step(&mut srv, 2);
    let d = data(&srv, eid);
    assert_eq!(i32at(&d, 0), 0, "mount 0");
    assert_eq!(srv.players[pi].vehicle, Some(eid));
    assert_eq!(i32at(&d, 40), 900, "rider");
    assert_eq!(i32at(&d, 44), eid, "vehicle(탄 사람) = 이 차");
    assert_eq!(i32at(&d, 48), -1, "vehicle(차 자신) — 안 탐");
    // 좌석 (0, 1.5, 1) 을 yaw 90 으로: 앞(+z) → −x. 발 = 탈것 + (−1, 1.5, 0) − 0.35
    let p = &srv.players[pi];
    assert!((p.x - -0.5).abs() < 1e-6 && (p.y - (10.0 + 1.5 - 0.35)).abs() < 1e-6 && (p.z - 0.5).abs() < 1e-6, "좌석 자리 {} {} {}", p.x, p.y, p.z);
    assert_eq!(i32at(&d, 28), 1, "overlap: 좌석에 앉은 플레이어 하나");
    // 패킷: S1B(900 → eid), gesshoku:seat, S29 body:sounds/horn.ogg
    let pk = packets(&rx);
    let mut s1b = vec![0x1Bu8];
    s1b.extend(900i32.to_be_bytes());
    s1b.extend(eid.to_be_bytes());
    assert!(pk.iter().any(|b| contains(b, &s1b)), "S1B 태우기");
    assert!(!pk.iter().any(|b| contains(b, b"gesshoku:seat")), "좌석 채널은 v5 확인 마친 사람에게만 — 이 시험 플레이어는 확인 전이라 없어야");
    assert!(pk.iter().any(|b| contains(b, b"body:sounds/horn.ogg")), "S29 모드 소리");
    // C0C: 앞으로 0.98 → input
    crate::mob::more2::steer(&mut srv, pi, 0.0, 0.98, true, false);
    step(&mut srv, 1);
    let d = data(&srv, eid);
    assert_eq!(i32at(&d, 8), 0);
    assert_eq!((f32at(&d, 12), f32at(&d, 16), i32at(&d, 20)), (0.0, 0.98, 1), "strafe·forward·점프");
    assert!(i32at(&d, 24) <= 1, "age {}", i32at(&d, 24));
    // 웅크리면 내림 (KEEP_SNEAK 아님)
    crate::mob::more2::steer(&mut srv, pi, 0.0, 0.0, false, true);
    assert_eq!(srv.players[pi].vehicle, None, "웅크려 내림");
    step(&mut srv, 1);
    assert_eq!(i32at(&data(&srv, eid), 40), -1);
    assert_eq!(i32at(&data(&srv, eid), 44), -1, "vehicle(-1) → -1");
    done(srv, base);
}

#[test]
fn 좌석_패킷은_확인_마친_사람에게() {
    let (mut srv, base) = with_mods("seatpk", &[("a.wasm", body_mod("body", 7, HOOK))]);
    let (pi, rx) = add_player(&mut srv, 901, 3.5, 3.5);
    srv.players[pi].v5.st = crate::v5::srv::St::Ready;
    for cx in -1..=1 {
        for cz in -1..=1 {
            srv.players[pi].sent.insert((cx, cz));
        }
    }
    let eid = spawn_car(&mut srv, "body");
    step(&mut srv, 3);
    let pk = packets(&rx);
    let want = seat_encode(eid, Some(Seat { x: 0.0, y: 1.5, z: 1.0, flags: seat::YAW_FOLLOW }));
    assert!(pk.iter().any(|b| contains(b, b"gesshoku:seat") && contains(b, &want)), "좌석 S3F");
    done(srv, base);
}

/// ---- v7a ---- EVERY_TICK 몹은 회전을 float 로 (gesshoku:rot, 3 틱마다) — 정품 추적 바이트 회전 대신 좌석·그림이 쓰는 각
#[test]
fn 회전_패킷은_매_3틱_float() {
    let (mut srv, base) = with_mods("rotpk", &[("a.wasm", body_mod("body", 7, HOOK))]);
    let (pi, rx) = add_player(&mut srv, 902, 3.5, 3.5);
    srv.players[pi].v5.st = crate::v5::srv::St::Ready;
    for cx in -1..=1 {
        for cz in -1..=1 {
            srv.players[pi].sent.insert((cx, cz));
        }
    }
    let eid = spawn_car(&mut srv, "body");
    step(&mut srv, 4);
    let yaw = srv.mobs.list.iter().find(|m| m.eid == eid).unwrap().yaw;
    let got: Vec<(i32, f32, f32)> = packets(&rx).iter().filter(|b| contains(b, b"gesshoku:rot") && b.len() >= 12).filter_map(|b| rot_decode(&b[b.len() - 12..])).collect();
    assert!(got.iter().any(|&(e, y, _)| e == eid && y == yaw), "회전 S3F {got:?} (몹 yaw {yaw})");
    // 그대로면 20 틱 안에는 다시 안 보냄
    let _ = packets(&rx);
    step(&mut srv, 10);
    assert!(!packets(&rx).iter().any(|b| contains(b, b"gesshoku:rot") && contains(b, &rot_encode(eid, yaw, 0.0)[..4])), "안 바뀌면 안 보냄");
    assert_eq!(rot_decode(&rot_encode(5, 12.5, -5.71)), Some((5, 12.5, -5.71)));
    assert_eq!(rot_decode(&rot_encode(5, f32::NAN, 0.0)), None);
    assert_eq!(rot_decode(&[0; 11]), None);
    done(srv, base);
}

/// ---- v7a ---- KEEP_CHUNK 몹 자리 청크 ± 1 은 청크 내리기 남길 목록에 들어가고, 저장 뒤 다시 읽으면 깃발은 없어진다
/// (달리는 RTM 편성 뒤 차가 사람 시야 밖 청크에서 레일을 못 찾아 비상 제동하던 것)
#[test]
fn 청크_붙잡기_깃발() {
    let (mut srv, base) = with_mods("keepck", &[("a.wasm", body_mod("body", 7, HOOK))]);
    let eid = spawn_car(&mut srv, "body");
    step(&mut srv, 1);
    let mut keep = std::collections::HashSet::new();
    super::ride::keep_chunks(&srv, &mut keep);
    assert!(keep.is_empty(), "깃발 없으면 안 붙잡음");
    let (cx, cz) = {
        let m = srv.mobs.list.iter_mut().find(|m| m.eid == eid).unwrap();
        let Extra::V5(v) = &mut m.x else { panic!() };
        v.v7.phys |= phys::KEEP_CHUNK;
        ((m.b.pos.x.floor() as i32) >> 4, (m.b.pos.z.floor() as i32) >> 4)
    };
    super::ride::keep_chunks(&srv, &mut keep);
    assert_eq!(keep.len(), 9);
    assert!(keep.contains(&(cx - 1, cz + 1)) && keep.contains(&(cx + 1, cz - 1)));
    let saved = MobV7 { phys: phys::FREEZE | phys::KEEP_CHUNK, seat: None, seat_dirty: false }.save();
    assert_eq!(MobV7::load(&saved).phys, phys::FREEZE, "저장에서 다시 읽으면 KEEP_CHUNK 없음 (모드가 달릴 때마다 다시 켬)");
    done(srv, base);
}

#[test]
fn abi_5_모드는_v7_import_를_못_씀() {
    let base = crate::scratch().join(format!("v7-abi5-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("mods")).unwrap();
    std::fs::write(base.join("mods/a.wasm"), body_mod("old", 5, "(i32.const 0)")).unwrap();
    let r = crate::v5::run::Runner::open(&base.join("mods"), &base.join("w"), 2.0);
    assert!(r.mods.is_empty());
    assert!(r.failed.iter().any(|(_, e)| e.contains("mc_abi 를 7 로")), "{:?}", r.failed);
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn 순수_좌석식_저금_이름() {
    // rotX(-pitch)·rotY(-yaw): yaw 0 이면 앞 = +z, yaw 90 이면 앞 = −x (정품 rotationYaw: 남쪽 0, 서쪽 90)
    let s = Seat { x: 0.0, y: 0.0, z: 1.0, flags: 0 };
    let o = seat_offset(&s, 0.0, 0.0, crate::mob::phys::mc_sin, crate::mob::phys::mc_cos);
    assert!((o[2] - 1.0).abs() < 1e-6 && o[0].abs() < 1e-6);
    let o = seat_offset(&s, 90.0, 0.0, crate::mob::phys::mc_sin, crate::mob::phys::mc_cos);
    assert!((o[0] + 1.0).abs() < 1e-4 && o[2].abs() < 1e-4, "{o:?}");
    // 위를 보면(pitch −90) 앞이 위로
    let o = seat_offset(&s, 0.0, -90.0, crate::mob::phys::mc_sin, crate::mob::phys::mc_cos);
    assert!((o[1] - 1.0).abs() < 1e-4, "{o:?}");
    // 채널 왕복
    let s2 = Seat { x: 1.5, y: -0.5, z: 2.25, flags: 3 };
    assert_eq!(seat_decode(&seat_encode(7, Some(s2))), Some((7, Some(s2))));
    assert_eq!(seat_decode(&seat_encode(7, None)), Some((7, None)));
    assert_eq!(seat_decode(&[0, 0, 0]), None);
    // 저장 왕복
    let m = MobV7 { phys: 5, seat: Some(s2), seat_dirty: true };
    assert_eq!(MobV7::load(&m.save()), MobV7 { seat_dirty: false, ..m });
    assert!(MobV7::default().save().is_empty(), "기본값은 저장 바이트 없음 (v5 저장 그대로)");
    // 저금: 2 ms 예산, 1 ms 쓰면 1 ms 저금, 상한 20 ms, 넘기면 갚고 바닥나면 스트라이크
    let ms = Duration::from_millis;
    assert_eq!(bank_close(ms(0), ms(2), ms(1)), (ms(1), false));
    assert_eq!(bank_close(ms(19), ms(2), ms(0)), (ms(20), false));
    assert_eq!(bank_close(ms(10), ms(2), ms(7)), (ms(5), false));
    assert_eq!(bank_close(ms(1), ms(2), ms(7)), (ms(0), true));
    // abi 판정
    assert!(check_abi(5, [("mc_srv_body", "mount")].into_iter()).is_err());
    assert!(check_abi(5, [("mc_sound", "play")].into_iter()).is_err());
    assert!(check_abi(7, [("mc_srv_body", "mount")].into_iter()).is_ok());
    assert!(check_abi(5, [("mc_srv_ent", "spawn")].into_iter()).is_ok());
    // 소리 이름
    assert!(valid_sound("sounds/horn.ogg") && !valid_sound("../x.ogg") && !valid_sound("/a.ogg") && !valid_sound("a.wav") && !valid_sound("A.ogg"));
    assert_eq!(split_mod_sound("rtm:sounds/horn.ogg"), Some(("rtm", "sounds/horn.ogg")));
    assert_eq!(split_mod_sound("minecraft:random.click"), None);
    assert_eq!(split_mod_sound("random.click"), None);
}

/// v7 모드는 저금 덕에 창이 예산(2 ms)을 넘겨도 같은 창 뒤 훅이 건너뛰어지지 않는다 (v5 규칙은 v5/ent_tests 의 예산 시험이 그대로 본다).
/// 훅 하나는 epoch 마감(6 ms) 안이어야 하니 몹 셋이 각각 남은 µs 로 1.5 ms 를 재며 돈다 → 창 4.5 ms
#[test]
fn 저금은_v7_모드만() {
    let spin = r#"(local $s i32)
      (if (i32.eq (local.get $ev) (i32.const 1)) (then
        (local.set $s (call $left))
        (loop $l (br_if $l (i32.gt_s (call $left) (i32.sub (local.get $s) (i32.const 1500)))))
        (i32.store (i32.const 3000) (local.get $s))
        (drop (call $data_set (local.get $eid) (i32.const 3000) (i32.const 4)))))
      (i32.const 0)"#;
    let (mut srv, base) = with_mods("bank", &[("a.wasm", body_mod("body", 7, spin))]);
    // 저금 쌓기 (몹 없는 창 12 개 → 상한 20 ms)
    step(&mut srv, 12);
    let bank0 = srv.v5.as_ref().unwrap().runner.as_ref().unwrap().mods[0].bank;
    assert_eq!(bank0, Duration::from_millis(20), "저금 상한 = 예산 × 10");
    let ids: Vec<i32> = (0..3).map(|k| {
        let (num, def) = ent::by_name("body:car").unwrap();
        ent::spawn(&mut srv, num, def, 0.5 + 3.0 * k as f64, Y, 0.5)
    }).collect();
    step(&mut srv, 1);
    let m = &srv.v5.as_ref().unwrap().runner.as_ref().unwrap().mods[0];
    assert!(m.alive(), "{:?}", m.dead);
    assert_eq!(m.skipped, 0, "저금 안에서는 안 건너뜀");
    for e in &ids {
        let d = data(&srv, *e);
        assert_eq!(d.len(), 4, "몹 {e} 의 tick 훅이 돌았다");
        assert!(i32at(&d, 0) > 2000, "남은 µs 에 저금이 보인다: {}", i32at(&d, 0));
    }
    // 다음 창을 닫으면 저금에서 넘긴 몫을 갚는다
    step(&mut srv, 1);
    let bank1 = srv.v5.as_ref().unwrap().runner.as_ref().unwrap().mods[0].bank;
    assert!(bank1 < bank0, "갚음: {bank0:?} → {bank1:?}");
    done(srv, base);
}
