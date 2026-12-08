//! ---- pvp-pot ---- 팟PvP 정품 1:1 — 127.0.0.1:0 에 서버를 띄우고 봇이 프로토콜로 확인한다.
//! 대조한 정품: qi/lh.b()/ia (S20 속성), pr.d(boolean) 달리기 수정자, pe.b/pe.a 신속·구속 수정자,
//! aai.a 투척 → xc.a(auh) → pe.a(pk,pk,pr,int,double) 즉시 피해 (정수 반올림·무적 틱·던진 쪽 넉백·indirectMagic).
mod common;
use common::{tmp, Bot};
use mc189_isrv::proto::{Buf, Item, Out};
use mc189_isrv::{start, Handle, NewWorld, Options};

const SPRINT: u128 = 0x662A6B8D_DA3E_4C1C_8813_96EA6097278D;
const SPEED: u128 = 0x91AEAA56_376B_4498_935B_2F7F68070635;
const SLOW: u128 = 0x7107DE5E_7CE8_4030_940E_514C1F160890;

fn flat(dir: &std::path::Path) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "팟시험".into(), seed: 42, game_mode: 0, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}

fn pair(tag: &str) -> (Handle, std::path::PathBuf, Bot, Bot) {
    let dir = tmp(tag);
    let h = start(flat(&dir)).unwrap();
    h.command("gamerule doMobSpawning false");
    h.command("gamerule naturalRegeneration false");
    let mut a = Bot::join(h.port, "host");
    assert!(a.until(10.0, |b| b.chunks.len() >= 49 && b.health.is_some()));
    let mut v = Bot::join(h.port, "victim");
    assert!(v.until(10.0, |b| b.chunks.len() >= 49 && b.health.is_some()));
    h.command("gamemode 0 host");
    h.command("gamemode 0 victim");
    a.moveto(0.5, 4.0, 0.5, true);
    v.moveto(1.5, 4.0, 0.5, true);
    // lf.bQ 60틱 접속 무적이 풀릴 때까지
    for _ in 0..16 {
        a.pump(0.25);
        v.pump(0.25);
    }
    (h, dir, a, v)
}

fn done(h: Handle, dir: std::path::PathBuf, a: Bot, v: Bot) {
    drop(a);
    drop(v);
    h.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// S20 하나 풀기: (eid, [(이름, 기본값, [(uuid, 값, op)])])
#[allow(clippy::type_complexity)]
fn s20(p: &[u8]) -> (i32, Vec<(String, f64, Vec<(u128, f64, u8)>)>) {
    let mut r = Buf::new(&p[1..]);
    let eid = r.varint().unwrap();
    let n = r.i32().unwrap();
    let mut out = Vec::new();
    for _ in 0..n {
        let name = r.string(64).unwrap();
        let base = r.f64().unwrap();
        let m = r.varint().unwrap();
        let mut mods = Vec::new();
        for _ in 0..m {
            let hi = r.i64().unwrap() as u64 as u128;
            let lo = r.i64().unwrap() as u64 as u128;
            mods.push(((hi << 64) | lo, r.f64().unwrap(), r.u8().unwrap()));
        }
        out.push((name, base, mods));
    }
    (eid, out)
}

/// eid 의 movementSpeed S20 들 (수정자 목록)
fn speed_updates(b: &Bot, eid: i32) -> Vec<Vec<(u128, f64, u8)>> {
    b.log
        .iter()
        .filter(|p| p[0] == 0x20)
        .map(|p| s20(p))
        .filter(|(e, _)| *e == eid)
        .filter_map(|(_, a)| a.into_iter().find(|x| x.0 == "generic.movementSpeed").map(|x| {
            assert_eq!(x.1, 0.1f32 as f64, "wn.aX 기본값 0.1F");
            x.2
        }))
        .collect()
}

fn entity_action(b: &mut Bot, action: i32) {
    let mut o = Out::id(0x0B);
    o.varint(b.eid).varint(action).varint(0);
    b.send(o);
}

/// PVP-DIFF 1: 자기 S20(접속 때 기본값, 신속 II·구속·달리기 수정자), 남에게도 같은 S20, 새로 보는 사람은 S0C 뒤 전부
#[test]
fn speed_attributes_sync_with_s20() {
    let (h, dir, mut a, mut v) = pair("pvppot-s20");
    let veid = v.eid;
    // 접속 때 movementSpeed 기본값 (수정자 없음)
    assert!(!speed_updates(&v, veid).is_empty(), "접속 때 자기 S20");
    assert!(speed_updates(&v, veid).iter().all(|m| m.is_empty()));
    // host 가 victim 을 볼 때 S0C 다음 S20(최대 체력 + 이동 속도)
    let i0c = a.log.iter().position(|p| p[0] == 0x0C && Buf::new(&p[1..]).varint().unwrap() == veid).expect("S0C");
    let i20 = a.log.iter().position(|p| p[0] == 0x20 && s20(p).0 == veid).expect("S20");
    assert!(i20 > i0c);
    let (_, attrs) = s20(&a.log[i20]);
    assert!(attrs.iter().any(|x| x.0 == "generic.maxHealth" && x.1 == 20.0) && attrs.iter().any(|x| x.0 == "generic.movementSpeed"));
    v.log.clear();
    a.log.clear();
    h.command("effect victim 1 30 1");
    assert!(v.until(2.0, |b| speed_updates(b, veid).iter().any(|m| m.iter().any(|x| x.0 == SPEED))));
    let m = speed_updates(&v, veid).into_iter().find(|m| m.iter().any(|x| x.0 == SPEED)).unwrap();
    assert_eq!(m, vec![(SPEED, 0.2f32 as f64 * 2.0, 2)], "신속 II = 0.2F × 2 op2");
    assert!(a.until(2.0, |b| speed_updates(b, veid).iter().any(|m| m.iter().any(|x| x.0 == SPEED))), "남(트래커)에게도");
    // 달리기 (C0B 3): 달리기 수정자 0.3F 가 더해짐
    v.log.clear();
    entity_action(&mut v, 3);
    assert!(v.until(2.0, |b| speed_updates(b, veid).iter().any(|m| m.iter().any(|x| x.0 == SPRINT))));
    let m = speed_updates(&v, veid).into_iter().find(|m| m.iter().any(|x| x.0 == SPRINT)).unwrap();
    assert!(m.contains(&(SPRINT, 0.3f32 as f64, 2)) && m.iter().any(|x| x.0 == SPEED));
    entity_action(&mut v, 4);
    // 구속 I + 우유 대신 effect clear: 신속 빠짐
    v.log.clear();
    h.command("effect victim clear");
    h.command("effect victim 2 30 0");
    assert!(v.until(2.0, |b| speed_updates(b, veid).iter().any(|m| m.iter().any(|x| x.0 == SLOW) && !m.iter().any(|x| x.0 == SPEED))));
    let m = speed_updates(&v, veid).into_iter().rev().find(|m| m.iter().any(|x| x.0 == SLOW)).unwrap();
    assert_eq!(m, vec![(SLOW, -0.15f32 as f64, 2)]);
    v.log.clear();
    h.command("effect victim clear");
    assert!(v.until(2.0, |b| speed_updates(b, veid).iter().any(|m| m.is_empty())), "효과가 끝나면 수정자 없는 S20");
    done(h, dir, a, v);
}

/// 받은 S12 (eid 의)
fn s12(b: &Bot, eid: i32) -> Vec<(i16, i16, i16)> {
    b.log
        .iter()
        .filter(|p| p[0] == 0x12)
        .filter_map(|p| {
            let mut r = Buf::new(&p[1..]);
            (r.varint().unwrap() == eid).then(|| (r.i16().unwrap(), r.i16().unwrap(), r.i16().unwrap()))
        })
        .collect()
}

/// PVP-DIFF 2·3·4·5: host 가 발밑에 즉시 피해 투척 물약 → 옆 victim 은 정수 피해 + 던진 쪽 반대(+x)로 넉백 S12, 죽으면 indirectMagic
#[test]
fn splash_harming_rounds_knocks_back_and_names_thrower() {
    let (h, dir, mut a, mut v) = pair("pvppot-harm");
    let veid = v.eid;
    h.command("give host potion 3 16396");
    a.pump(0.5);
    // 발밑으로 (pitch 90)
    let mut o = Out::id(0x05);
    o.f32(0.0).f32(90.0).bool(true);
    a.send(o);
    a.pump(0.2);
    v.log.clear();
    let held = Item::new(373, 3, 16396);
    let mut o = Out::id(0x08);
    o.pos(-1, -1, -1).u8(255).slot(Some(&held)).u8(0).u8(0).u8(0);
    a.send(o);
    assert!(v.until(3.0, |b| b.health.is_some_and(|x| x.0 < 20.0)), "victim 이 맞음");
    let hp = v.health.unwrap().0;
    assert_eq!(hp, hp.floor(), "즉시 피해는 정수 (int)(세기×6+0.5): {hp}");
    let kb = s12(&v, veid);
    assert!(!kb.is_empty(), "새 타격이면 S12");
    assert!(kb[0].0 > 0, "던진 쪽(−x) 반대 +x 로 밀림: {:?}", kb);
    assert!(kb[0].1 > 0);
    // 무적 틱 안 두 번째 같은 세기: 차이 없음 → 체력 그대로 (PVP-DIFF 2)
    v.log.clear();
    let mut o = Out::id(0x08);
    o.pos(-1, -1, -1).u8(255).slot(Some(&Item::new(373, 2, 16396))).u8(0).u8(0).u8(0);
    a.send(o);
    v.pump(1.0);
    a.pump(0.1);
    assert!(s12(&v, veid).is_empty(), "무적 틱 안: 넉백 없음");
    done(h, dir, a, v);
}

/// PVP-DIFF 5: 투척 물약으로 죽으면 death.attack.indirectMagic [맞은 쪽, 던진 쪽] (킬 크레딧은 던진 쪽)
#[test]
fn splash_kill_message_is_indirect_magic() {
    let (h, dir, mut a, mut v) = pair("pvppot-kill");
    h.command("give host potion 1 16428");
    a.pump(0.3);
    // 체력 8 로: /effect 즉시 피해 II (12) 한 번, 무적 틱이 풀리도록 기다림
    h.command("effect victim 7 1 1");
    assert!(v.until(2.0, |b| b.health.is_some_and(|x| x.0 == 8.0)), "{:?}", v.health);
    for _ in 0..6 {
        v.pump(0.25);
        a.pump(0.25);
    }
    let mut o = Out::id(0x05);
    o.f32(0.0).f32(90.0).bool(true);
    a.send(o);
    a.pump(0.2);
    a.chat.clear();
    let mut o = Out::id(0x08);
    o.pos(-1, -1, -1).u8(255).slot(Some(&Item::new(373, 1, 16428))).u8(0).u8(0).u8(0);
    a.send(o);
    assert!(a.until(3.0, |b| b.chat.iter().any(|c| c.contains("death.attack.indirectMagic"))), "사망 메시지: {:?}", a.chat);
    let m = a.chat.iter().find(|c| c.contains("death.attack.indirectMagic")).unwrap();
    let j: serde_json::Value = serde_json::from_str(m).unwrap();
    assert_eq!(j["with"][0], "victim");
    assert_eq!(j["with"][1], "host");
    done(h, dir, a, v);
}
