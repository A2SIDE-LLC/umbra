//! mods v6 정책 공용 부분 시험 (그룹 표·링크 판정·정적 심사·정책 바이트·설정)
use super::*;
use crate::props::Props;
use std::collections::HashMap;

fn props(kv: &[(&str, &str)]) -> Props {
    Props::from_map(kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<HashMap<_, _>>())
}

#[test]
fn 그룹_표는_겹치지_않고_비트가_고정이다() {
    for (i, (a, _, _)) in MODULES.iter().enumerate() {
        assert!(a.starts_with("mc"), "{a}");
        for (b, _, _) in &MODULES[i + 1..] {
            assert_ne!(a, b);
        }
    }
    // 비트 번호는 판 사이에 바뀌면 안 된다 (정책 바이트에 들어간다)
    let want = [("base", 0), ("fx", 1), ("render", 2), ("caps", 3), ("content", 4), ("server", 5), ("ui", 6), ("container", 7), ("store", 8), ("gameplay", 9), ("net", 10)];
    for (n, b) in want {
        assert_eq!(Group::parse(n).unwrap() as u8, b, "{n}");
    }
    assert_eq!(GroupSet::ALL.groups().len(), ALL_GROUPS.len());
    // 지시된 매핑
    assert_eq!(group_of("mc_ui2"), Some(Group::Ui));
    assert_eq!(group_of("mc_container"), Some(Group::Container));
    assert_eq!(group_of("mc_store"), Some(Group::Store));
    assert_eq!(group_of("mc_input"), Some(Group::Gameplay));
    assert_eq!(group_of("mc_http"), Some(Group::Net));
    assert_eq!(group_of("mc_zzz"), None);
    // ---- modgroups ---- v6 서버 레인 모듈도 묶음표에 (전에는 없어서 「쓰는 것」·심사에서 빠졌다)
    for m in ["mc_srv_data", "mc_srv_event", "mc_net"] {
        assert_eq!(group_of(m), Some(Group::Server), "{m}");
    }
    // v5 의 서버·클라 모듈 목록이 모두 그룹을 가진다
    for m in crate::v5::CLIENT_MODULES.iter().chain([crate::v5::MOD_REG, crate::v5::MOD_SRV, crate::v5::MOD_SRV_BLOCK, crate::v5::MOD_SRV_ENT, crate::v5::MOD_SRV_ITEM].iter()) {
        assert!(group_of(m).is_some(), "{m}");
    }
}

#[test]
fn 선언_안_한_그룹은_링크_거부() {
    let imp = [("mc", "log"), ("mc_render", "post_pass")];
    // 선언한 그룹 안
    let d = GroupSet::of(&[Group::Base, Group::Render]);
    assert_eq!(check_link(imp.iter().copied(), Some(d)).unwrap(), d);
    // render 를 안 적음
    let e = check_link(imp.iter().copied(), Some(GroupSet::of(&[Group::Base]))).unwrap_err();
    assert!(e.contains("mc_render.post_pass") && e.contains("render"), "{e}");
    // 거짓 선언: ui 만 적고 gameplay 를 씀
    let e = check_link([("mc_input", "key")].into_iter(), Some(GroupSet::of(&[Group::Ui]))).unwrap_err();
    assert!(e.contains("gameplay"), "{e}");
    // v1~v5 모드 (선언 없음): 1~5단계 그룹은 통과
    let old = [("mc", "hud_text"), ("mc_fx", "particle"), ("mc_caps", "caps_state"), ("mc_reg", "block"), ("mc_srv", "log")];
    assert!(check_link(old.iter().copied(), None).is_ok());
    // 선언 없이 v6 그룹은 거부
    for m in ["mc_ui2", "mc_container", "mc_store", "mc_input", "mc_http"] {
        let e = check_link([(m, "x")].into_iter(), None).unwrap_err();
        assert!(e.contains("groups"), "{m}: {e}");
    }
    // 모르는 모듈은 이 판정이 아니라 링커가 거부 (메시지 그대로 두려고)
    assert!(check_link([("mc_zzz", "x")].into_iter(), Some(GroupSet::NONE)).is_ok());
}

#[test]
fn 매니페스트_groups_읽기() {
    assert_eq!(manifest_groups(br#"{"id":"a"}"#).unwrap(), None);
    assert_eq!(manifest_groups(br#"{"id":"a","groups":["base","ui"]}"#).unwrap(), Some(GroupSet::of(&[Group::Base, Group::Ui])));
    assert!(manifest_groups(br#"{"id":"a","groups":["base","wallhack"]}"#).unwrap_err().contains("wallhack"));
    assert!(manifest_groups(br#"{"id":"a","groups":"base"}"#).is_err());
}

#[test]
fn 정적_심사_자동과_사람() {
    let hud = [("mc", "hud_text"), ("mc", "player"), ("mc_render", "post_pass")];
    let r = review(hud.iter().copied(), None).unwrap();
    assert!(r.auto(), "{r:?}");
    // 입력·송신 import 는 base 여도 사람 심사
    let r = review([("mc", "hud_text"), ("mc", "action"), ("mc", "chat_send"), ("mc", "action")].into_iter(), None).unwrap();
    assert!(!r.auto());
    assert_eq!(r.flags.len(), 2, "{r:?}");
    // gameplay·net·caps 는 사람 심사
    for (m, g) in [("mc_input", Group::Gameplay), ("mc_http", Group::Net), ("mc_caps", Group::Caps)] {
        let r = review([(m, "x")].into_iter(), Some(GroupSet::of(&[g]))).unwrap();
        assert!(!r.auto() && r.flags[0].contains(g.name()), "{m} {r:?}");
    }
    // ui·store 는 자동
    assert!(review([("mc_ui2", "x"), ("mc_store", "y")].into_iter(), Some(GroupSet::of(&[Group::Ui, Group::Store]))).unwrap().auto());
    // 선언이 틀리면 심사 전에 거부
    assert!(review([("mc_input", "x")].into_iter(), Some(GroupSet::of(&[Group::Ui]))).is_err());
}

#[test]
fn 정책_바이트_고정() {
    let p = Policy { mode: Mode::Allowlist, approved_too: false, groups: GroupSet::of(&[Group::Base, Group::Gameplay]), list: vec![[0xAB; 32]] };
    let b = p.encode();
    let mut want = vec![0x01, 0x01, 0x02, 0x00, 0x00, 0x00, 0x02, 0x01, 0x01];
    want.extend_from_slice(&[0xAB; 32]);
    assert_eq!(b, want);
    assert_eq!(Policy::decode(&b).unwrap(), Some(p));
    // 기본(정책 없음)
    let d = Policy::remote_default();
    assert_eq!(d.encode(), vec![0x01, 0x01, 0x00, 0x01, 0x00, 0x00, 0x05, 0xFF, 0x00]);
    assert!(!d.groups.has(Group::Gameplay) && d.groups.has(Group::Net));
    assert_eq!(Policy::allow_all().encode(), vec![0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x07, 0xFF, 0x00]);
    assert_eq!(Policy::decode(&[0x02]).unwrap(), None);
    // 모르는 그룹 비트는 버린다
    let mut x = d.encode();
    x[4] = 0x80;
    assert_eq!(Policy::decode(&x).unwrap().unwrap().groups, d.groups);
    // 깨진 것
    assert!(Policy::decode(&[0x01, 0x02, 0, 0, 0, 0, 0, 0, 0]).unwrap_err().contains("판"));
    assert!(Policy::decode(&[0x01, 0x01, 0x07, 0, 0, 0, 0, 0, 0]).is_err());
    assert!(Policy::decode(&b[..b.len() - 1]).is_err());
    let mut tail = b.clone();
    tail.push(0);
    assert!(Policy::decode(&tail).is_err());
}

#[test]
fn 정책_설정_읽기() {
    assert_eq!(Policy::from_props(&props(&[])).unwrap(), None, "적지 않으면 안 보낸다 = 승인 모드만");
    let p = Policy::from_props(&props(&[("v6.policy", "allow-all")])).unwrap().unwrap();
    assert_eq!(p.mode, Mode::AllowAll);
    assert!(!p.groups.has(Group::Gameplay), "allow-all 이어도 gameplay 는 따로 허락");
    let p = Policy::from_props(&props(&[("v6.policy", "approved-only"), ("v6.policy.allow", "+gameplay,-net")])).unwrap().unwrap();
    assert!(p.groups.has(Group::Gameplay) && !p.groups.has(Group::Net));
    let p = Policy::from_props(&props(&[("v6.policy", "allow-all"), ("v6.policy.groups", "all")])).unwrap().unwrap();
    assert_eq!(p.groups, GroupSet::ALL);
    let h = "ab".repeat(32);
    let p = Policy::from_props(&props(&[("v6.policy", "allowlist"), ("v6.policy.allowlist", &format!("{h}, {h}")), ("v6.policy.allowlist_approved", "false")])).unwrap().unwrap();
    assert_eq!((p.mode, p.approved_too, p.list.len()), (Mode::Allowlist, false, 2));
    assert!(Policy::from_props(&props(&[("v6.policy", "open")])).is_err());
    assert!(Policy::from_props(&props(&[("v6.policy", "allowlist"), ("v6.policy.allowlist", "zz")])).is_err());
    assert!(Policy::from_props(&props(&[("v6.policy", "allow-all"), ("v6.policy.allow", "+fly")])).is_err());
}

/// ---- lanmods ---- LAN 열기 정책: 기본 = 모두 허용·gameplay 뺌, 끄면 안 보냄, gameplay 고르면 더함. `none` = 설정 없음
#[test]
fn lan_정책_기본과_고름() {
    let d = Policy::lan_default();
    assert_eq!((d.mode, d.groups, d.list.len()), (Mode::AllowAll, DEFAULT_REMOTE_GROUPS, 0));
    assert_eq!(Policy::lan(true, false), Some(d.clone()));
    assert_eq!(Policy::lan(false, true), None);
    assert_eq!(Policy::lan(true, true).unwrap().groups, GroupSet::ALL);
    // v6.policy=allow-all (그룹 안 줌) 과 같은 뜻
    assert_eq!(Policy::from_props(&props(&[("v6.policy", "allow-all")])).unwrap(), Some(d));
    assert_eq!(Policy::from_props(&props(&[("v6.policy", "none")])).unwrap(), None);
    assert_eq!(Policy::from_props(&props(&[("v6.policy", " ")])).unwrap(), None);
    // 바이트 왕복
    let b = Policy::lan(true, true).unwrap().encode();
    assert_eq!(Policy::decode(&b).unwrap(), Policy::lan(true, true));
}

/// ---- lanmods ---- 접속자에게 보낼 정책 순서: 설정(v6.policy) > LAN 고름 > 안 보냄. LAN 을 안 열었으면 LAN 고름은 안 쓴다
#[test]
fn join_정책_순서() {
    let mut srv = crate::server::test_server("v6-lanjoin", 2);
    // 혼자 노는 싱글 (LAN 안 염) — 안 보냄 (주인 클라는 싱글 문이라 상관없다)
    assert_eq!(join_policy(&srv), None);
    // LAN 염 (기본 정책)
    srv.test_lan(Some((0, false)), Some(Policy::lan_default()));
    assert_eq!(join_policy(&srv), Some(Policy::lan_default()));
    // LAN 화면에서 「접속자 모드 허용」 끔
    srv.test_lan(Some((0, false)), None);
    assert_eq!(join_policy(&srv), None);
    // LAN 고름이 있어도 LAN 을 닫았으면 안 쓴다
    srv.test_lan(None, Some(Policy::lan_default()));
    assert_eq!(join_policy(&srv), None);
    // 서버 설정이 있으면 그쪽이 이긴다
    srv.test_lan(Some((0, false)), Policy::lan(true, true));
    srv.props.raw.insert("v6.policy".into(), "approved-only".into());
    assert_eq!(join_policy(&srv), Some(Policy::remote_default()));
    // `none` = 설정 없음 → LAN 고름
    srv.props.raw.insert("v6.policy".into(), "none".into());
    assert_eq!(join_policy(&srv), Policy::lan(true, true));
    // 설정이 틀리면 LAN 고름으로 메우지 않고 안 보낸다 (가장 좁은 기본)
    srv.props.raw.insert("v6.policy".into(), "open".into());
    assert_eq!(join_policy(&srv), None);
}

#[test]
fn 모드별_예산_설정() {
    let p = props(&[("v6.tick_budget_ms.big", "8"), ("v6.tick_budget_ms.tiny", "0.5"), ("v6.tick_budget_ms.huge", "999"), ("v6.tick_budget_ms.bad", "x"), ("v5.tick_budget_ms", "3")]);
    assert_eq!(budget_overrides(&p), vec![("big".to_string(), 8.0), ("huge".to_string(), BUDGET_MAX_MS), ("tiny".to_string(), 0.5)]);
    assert!(budget_overrides(&props(&[])).is_empty());
}

// ------------------------------------------------------------------ isrv 실행기 (feature mods)

#[cfg(feature = "mods")]
mod runner {
    use crate::v5::run::Runner;
    use crate::v5::testkit::{wat, T};
    use std::path::{Path, PathBuf};

    fn dirs(tag: &str) -> (PathBuf, PathBuf) {
        let base = crate::scratch().join(format!("v6run-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (m, w) = (base.join("mods"), base.join("world"));
        std::fs::create_dir_all(&m).unwrap();
        std::fs::create_dir_all(&w).unwrap();
        (m, w)
    }
    fn put(dir: &Path, file: &str, t: &T) {
        std::fs::write(dir.join(file), wat::parse_str(wat(t)).unwrap()).unwrap();
    }
    const SLOW: &str = "(local $i i32) (local.set $i (i32.const 2000000)) (loop $l (local.set $i (i32.sub (local.get $i) (i32.const 1))) (br_if $l (local.get $i)))";

    #[test]
    fn 서버_주인이_모드별_예산을_올리고_내린다() {
        let (m, w) = dirs("budget");
        put(&m, "a.wasm", &T { id: "a_slow", server_tick: Some(SLOW), ..Default::default() });
        put(&m, "b.wasm", &T { id: "b_slow", server_tick: Some(SLOW), ..Default::default() });
        // 기본 0.001 ms (반드시 넘김) — a 만 50 ms 로 올린다
        let mut r = Runner::open(&m, &w, 0.001);
        assert!(r.set_budget("a_slow", 50.0));
        assert!(!r.set_budget("nope", 5.0));
        for _ in 0..crate::v5::run::STRIKES_MAX + 2 {
            r.tick();
        }
        let a = r.mods.iter().find(|x| x.manifest.id == "a_slow").unwrap();
        let b = r.mods.iter().find(|x| x.manifest.id == "b_slow").unwrap();
        assert!(a.alive(), "올린 예산이면 산다: {:?}", a.dead);
        assert!(b.dead.as_deref().unwrap_or("").contains("예산"), "기본 예산 그대로면 내림: {:?}", b.dead);
        assert_eq!(a.budget, std::time::Duration::from_millis(50));
        // 내리기: 넉넉한 기본(50 ms)에서 한 모드만 0.05 ms 로
        let mut r = Runner::open(&m, &w, 50.0);
        assert!(r.set_budget("b_slow", 0.0001), "하한으로 잘린다");
        for _ in 0..crate::v5::run::STRIKES_MAX + 2 {
            r.tick();
        }
        assert!(r.mods.iter().find(|x| x.manifest.id == "a_slow").unwrap().alive());
        assert!(r.mods.iter().find(|x| x.manifest.id == "b_slow").unwrap().dead.is_some());
        let _ = std::fs::remove_dir_all(m.parent().unwrap());
    }

    #[test]
    fn 기본_예산은_그대로() {
        let (m, w) = dirs("budget-default");
        put(&m, "a.wasm", &T { id: "a", ..Default::default() });
        let r = Runner::open(&m, &w, 2.0);
        assert_eq!(r.mods[0].budget, std::time::Duration::from_millis(2));
        let _ = std::fs::remove_dir_all(m.parent().unwrap());
    }

    #[test]
    fn isrv_도_선언_안_한_그룹은_거부() {
        let (m, w) = dirs("groups");
        // content(mc_reg) 를 쓰는데 groups 에 server 만 적음 → 거부
        put(&m, "bad.wasm", &T { id: "bad", extra_json: r#","groups":["server"]"#, ..Default::default() });
        put(&m, "good.wasm", &T { id: "good", extra_json: r#","groups":["content"]"#, ..Default::default() });
        put(&m, "old.wasm", &T { id: "old", ..Default::default() });
        let r = Runner::open(&m, &w, 2.0);
        let ids: Vec<&str> = r.mods.iter().map(|x| x.manifest.id.as_str()).collect();
        assert_eq!(ids, ["good", "old"], "{:?}", r.failed);
        assert!(r.failed.iter().any(|(f, e)| f == "bad.wasm" && e.contains("groups")), "{:?}", r.failed);
        let _ = std::fs::remove_dir_all(m.parent().unwrap());
    }
}

/// 제출 심사용 바이트 파서 (`wasm_imports`·`review_wasm`) — 함수·메모리·표·전역 import 가 섞여도 순서·이름이 맞다
#[test]
fn 바이트만으로_import_와_심사() {
    let w = wat::parse_str(
        r#"(module
            (@custom "mc189-mod" "{\"id\":\"hud_t\",\"version\":\"1.2\",\"groups\":[\"base\",\"render\"]}")
            (import "mc" "hud_text" (func (param i32 i32)))
            (import "env" "memory" (memory 1 4))
            (import "mc_render" "post_pass" (func (result i32)))
            (import "env" "tbl" (table 2 funcref))
            (import "env" "g" (global (mut i32)))
            (import "mc" "player" (func)))"#,
    )
    .unwrap();
    let im = wasm_imports(&w).unwrap();
    let names: Vec<String> = im.iter().map(|(a, b)| format!("{a}.{b}")).collect();
    assert_eq!(names, ["mc.hud_text", "env.memory", "mc_render.post_pass", "env.tbl", "env.g", "mc.player"]);
    let (man, r) = review_wasm(&w).unwrap();
    assert_eq!((man.id.as_str(), man.version.as_str()), ("hud_t", "1.2"));
    assert!(r.auto(), "{r:?}");
    assert_eq!(r.used, GroupSet::of(&[Group::Base, Group::Render]));
    // 입력 import → 사람 심사, 선언 밖 그룹 → 거부, 매니페스트 없음 → 거부
    let w2 = wat::parse_str(r#"(module (@custom "mc189-mod" "{\"id\":\"x\"}") (import "mc" "action" (func)))"#).unwrap();
    assert!(!review_wasm(&w2).unwrap().1.auto());
    let w3 = wat::parse_str(r#"(module (@custom "mc189-mod" "{\"id\":\"x\",\"groups\":[\"base\"]}") (import "mc_input" "available" (func (result i32))))"#).unwrap();
    assert!(review_wasm(&w3).is_err());
    let w4 = wat::parse_str(r#"(module (import "mc" "player" (func)))"#).unwrap();
    assert!(review_wasm(&w4).unwrap_err().contains("mc189-mod"));
    // 깨진 바이트
    let mut bad = w.clone();
    bad.truncate(w.len() - 3);
    assert!(wasm_imports(&bad).is_err() || review_wasm(&bad).is_err());
    assert!(wasm_imports(b"not wasm").is_err());
}

/// ---- modgroups ---- `mc_srv_data`(명령 실행·op·폭발)·`mc_srv_event`·`mc_net` 을 쓰면 server 묶음 → 자동 승인 아님 (사람 심사).
/// groups 없는 옛 모드·`server` 를 적은 모드는 그대로 링크, `server` 를 안 적었으면 다른 server 모듈처럼 링크 거부
#[test]
fn 서버_레인_import_는_사람_심사() {
    for (m, n) in [("mc_srv_data", "exec"), ("mc_srv_data", "op_set"), ("mc_srv_data", "explode"), ("mc_srv_data", "block"), ("mc_srv_event", "subscribe"), ("mc_net", "send"), ("mc_net", "send_to")] {
        let imp = [("mc", "log"), (m, n)];
        let r = review(imp.iter().copied(), Some(GroupSet::of(&[Group::Base, Group::Server]))).unwrap();
        assert_eq!(r.used, GroupSet::of(&[Group::Base, Group::Server]), "{m}.{n}");
        assert!(!r.auto() && r.flags.iter().any(|f| f.contains("server")), "{m}.{n}: {:?}", r.flags);
        let old = review(imp.iter().copied(), None).unwrap();
        assert!(!old.auto(), "{m}.{n}: groups 없는 옛 모드도 사람 심사");
        let e = check_link(imp.iter().copied(), Some(GroupSet::of(&[Group::Base]))).unwrap_err();
        assert!(e.contains(m) && e.contains("server"), "{e}");
    }
    // 대조: base 만 쓰는 모드는 그대로 자동 승인
    assert!(review([("mc", "log")].into_iter(), Some(GroupSet::of(&[Group::Base]))).unwrap().auto());
}
