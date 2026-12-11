//! ---- isplug ---- 플러그인 단위 시험 — WAT 플러그인을 test_server 에 올려 매니페스트·의존 순서·명령·권한·스케줄러·
//! 데이터 폴더·MONITOR·다시 불러오기·트랩 격리를 본다.

use super::*;
use crate::conn::Msg;
use crate::server::{test_server, Server};
use crate::v5::event::{self, kind, Event, PRE};
use crate::v5::testkit::{wat, T};
use std::sync::mpsc::Receiver;

const IMPORTS_WAT: &str = r#"
  (import "mc_srv_event" "subscribe" (func $sub (param i32 i32 i32) (result i32)))
  (import "mc_srv_event" "get" (func $get (param i32 i32) (result i32)))
  (import "mc_plugin" "command" (func $command (param i32 i32) (result i32)))
  (import "mc_plugin" "schedule" (func $schedule (param i32 i32 i32) (result i32)))
  (import "mc_plugin" "cancel_task" (func $cancel_task (param i32) (result i32)))
  (import "mc_plugin" "data_write" (func $dwrite (param i32 i32 i32 i32) (result i32)))
  (import "mc_plugin" "data_read" (func $dread (param i32 i32 i32 i32) (result i32)))
  (import "mc_plugin" "reply" (func $reply (param i32 i32) (result i32)))
  (import "mc_plugin" "has_perm" (func $has_perm (param i32 i32 i32) (result i32)))
  (import "mc_plugin" "svc_provide" (func $sprov (param i32 i32 i32) (result i32)))
  (import "mc_plugin" "svc_call" (func $scall (param i32 i32 i32 i32 i32 i32) (result i32)))
  (import "mc_plugin" "svc_reply" (func $sreply (param i32 i32) (result i32)))
  (import "mc_plugin" "svc_request" (func $sreq (param i32 i32 i32) (result i32)))
  (import "mc_plugin" "svc_return" (func $sret (param i32 i32) (result i32)))"#;

/// 시험 플러그인: init = mc_server_init 몸통, ev = mc_server_event 몸통 (사건 바이트 8192, 숫자 k = 8200+8k), data = 더할 data 줄
fn plug(id: &str, version: &str, plugin_json: &str, init: &str, ev: &str, data: &str) -> Vec<u8> {
    let body = format!(
        r#"{data}
  (func (export "mc_server_init") {init})
  (func (export "mc_server_event") (param $k i32) (param $ph i32) (result i32) (local $n i32)
    (drop (call $get (i32.const 8192) (i32.const 4096)))
    {ev})"#
    );
    let extra = if plugin_json.is_empty() { String::new() } else { format!(r#","plugin":{plugin_json}"#) };
    let t = T { id, version, imports: IMPORTS_WAT, body: &body, extra_json: &extra, ..Default::default() };
    wat::parse_str(wat(&t)).unwrap_or_else(|e| panic!("{id} wat: {e}"))
}

/// 빈 플러그인 (사건 없음)
fn bare(id: &str, plugin_json: &str) -> Vec<u8> {
    plug(id, "1.0.0", plugin_json, "", "(i32.const 0)", "")
}

fn wat_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

struct Env {
    srv: Server,
    base: PathBuf,
}

impl Env {
    fn new(tag: &str, files: &[(&str, Vec<u8>)]) -> Env {
        Env::with_mods(tag, files, &[])
    }
    fn with_mods(tag: &str, files: &[(&str, Vec<u8>)], mods: &[(&str, Vec<u8>)]) -> Env {
        let mut srv = test_server(&format!("plug-{tag}"), 2);
        let base = crate::scratch().join(format!("plug-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("plugins");
        let md = base.join("mods");
        std::fs::create_dir_all(&pd).unwrap();
        std::fs::create_dir_all(&md).unwrap();
        for (n, b) in files {
            std::fs::write(pd.join(n), b).unwrap();
        }
        for (n, b) in mods {
            std::fs::write(md.join(n), b).unwrap();
        }
        let props = crate::v5::testkit::roomy_props();
        let md_opt = if mods.is_empty() { None } else { Some(md.as_path()) };
        let v = crate::v5::srv::open_with(md_opt, Some(&pd), &base.join("w"), &mut srv.level.data, &props).expect("v5 열기");
        srv.v5 = Some(v);
        event::refresh(&mut srv);
        Env { srv, base }
    }
    fn st(&self) -> &State {
        self.srv.v5.as_ref().unwrap().plugins.as_ref().unwrap()
    }
    fn runner(&self) -> &Runner {
        self.srv.v5.as_ref().unwrap().runner.as_ref().unwrap()
    }
    fn alive(&self, id: &str) -> bool {
        self.runner().mods.iter().any(|m| m.manifest.id == id && m.alive())
    }
    fn order(&self) -> Vec<String> {
        self.runner().mods.iter().filter(|m| m.plugin.is_some()).map(|m| m.manifest.id.clone()).collect()
    }
    fn failed(&self, file: &str) -> Option<String> {
        self.st().failed.iter().find(|(f, _)| f == file).map(|(_, e)| e.clone())
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn add_player(srv: &mut Server, name: &str) -> (usize, Receiver<Msg>) {
    let (conn, rx) = crate::conn::Conn::test();
    let eid = 700 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, name.to_string(), eid as u128, conn);
    p.joined = true;
    p.x = 0.5;
    p.y = 4.0;
    p.z = 0.5;
    srv.players.push(p);
    (srv.players.len() - 1, rx)
}

/// 받은 채팅(S02) JSON 들
fn chats(rx: &Receiver<Msg>) -> Vec<String> {
    let mut v = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Msg::Packet(b) = m {
            if b.first() == Some(&0x02) {
                let mut r = crate::proto::Buf::new(&b[1..]);
                if let Ok(s) = r.string(32767) {
                    v.push(s);
                }
            }
        }
    }
    v
}

#[test]
fn 매니페스트_plugin_칸() {
    let body = r#"{"id":"a","authors":["x","y"],"description":"d","requires":{"lib":">=1"},"plugin":{"depend":["b@^2"],"softdepend":["c"],"loadbefore":["z"],"permissions":{"a.use":"true","a.admin":{"default":"op","description":"관리"}}}}"#.as_bytes();
    let mut req = BTreeMap::new();
    req.insert("lib".to_string(), ">=1".to_string());
    let m = meta_json(body, &req).unwrap();
    assert_eq!(m.depend.len(), 2);
    assert_eq!(m.depend["b"], "^2");
    assert_eq!(m.softdepend, vec!["c"]);
    assert_eq!(m.loadbefore, vec!["z"]);
    assert_eq!(m.authors, vec!["x", "y"]);
    assert!(m.perms.contains(&("a.use".into(), perms::Default::True, String::new())));
    assert!(m.perms.contains(&("a.admin".into(), perms::Default::Op, "관리".into())));
    assert!(meta_json(br#"{"id":"a","plugin":{"permissions":{"A":"op"}}}"#, &BTreeMap::new()).is_err());
    assert!(meta_json(br#"{"id":"a","plugin":{"permissions":{"a":"maybe"}}}"#, &BTreeMap::new()).is_err());
    assert!(meta_json(br#"{"id":"a","plugin":{"depend":["Bad"]}}"#, &BTreeMap::new()).is_err());
    assert!(meta_json(br#"{"id":"a","plugin":3}"#, &BTreeMap::new()).is_err());
}

#[test]
fn 순서_정하기() {
    let m = |dep: &[&str], soft: &[&str], before: &[&str]| Meta {
        depend: dep.iter().map(|d| (d.to_string(), String::new())).collect(),
        softdepend: soft.iter().map(|s| s.to_string()).collect(),
        loadbefore: before.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    };
    let ps = vec![("a".into(), m(&["b"], &[], &[])), ("b".into(), m(&[], &[], &[])), ("c".into(), m(&[], &["a", "nope"], &[])), ("d".into(), m(&[], &[], &["b"])), ("x".into(), m(&["y"], &[], &[])), ("y".into(), m(&["x"], &[], &[]))];
    let (ord, cyc) = order(&ps);
    assert_eq!(ord, vec!["d", "b", "a", "c"]);
    assert_eq!(cyc, vec!["x", "y"]);
}

#[test]
fn 스케줄러_셈() {
    let mut p = PlugSt::new(PathBuf::new());
    let a = p.schedule(0, 0, 1);
    let b = p.schedule(3, 0, 2);
    let c = p.schedule(2, 2, 3);
    assert_eq!(p.step(), vec![(a, 1)], "delay 0 = 다음 틱");
    assert_eq!(p.step(), vec![(c, 3)]);
    assert_eq!(p.step(), vec![(b, 2)]);
    assert_eq!(p.step(), vec![(c, 3)], "주기 2");
    assert!(p.cancel(c));
    assert!(p.step().is_empty() && p.step().is_empty());
    assert_eq!(p.schedule(-1, 0, 0), -1);
    for _ in 0..TASKS_MAX {
        assert!(p.schedule(5, 0, 0) > 0);
    }
    assert_eq!(p.schedule(5, 0, 0), -1, "상한");
    assert!(p.cancel(-1) && p.tasks.is_empty());
}

/// 의존 순서로 켜고, 없는 의존·고리·id 겹침·side client·등록 시도는 그 파일만 실패
#[test]
fn 올리기_의존과_실패() {
    let reg_block = {
        let t = T { id: "regger", blocks: &["ore"], extra_json: r#","plugin":{}"#, ..Default::default() };
        wat::parse_str(wat(&t)).unwrap()
    };
    let client = {
        let t = T { id: "clienty", extra_json: r#","side":"client""#, ..Default::default() };
        wat::parse_str(wat(&t)).unwrap()
    };
    let e = Env::new(
        "load",
        &[
            ("1.wasm", bare("top", r#"{"depend":["mid"]}"#)),
            ("2.wasm", bare("mid", r#"{"depend":["base@>=1.0"]}"#)),
            ("3.wasm", bare("base", "")),
            ("4.wasm", bare("lonely", r#"{"depend":["ghost"]}"#)),
            ("5.wasm", bare("cy1", r#"{"depend":["cy2"]}"#)),
            ("6.wasm", bare("cy2", r#"{"depend":["cy1"]}"#)),
            ("7.wasm", bare("base", "")),
            ("8.wasm", reg_block),
            ("9.wasm", client),
        ],
    );
    assert_eq!(e.order(), vec!["base", "mid", "top"]);
    assert!(e.failed("4.wasm").unwrap().contains("ghost"));
    assert!(e.failed("5.wasm").unwrap().contains("고리"));
    assert!(e.failed("7.wasm").unwrap().contains("겹친다"));
    assert!(e.failed("8.wasm").unwrap().contains("등록할 수 없다"));
    assert!(e.failed("9.wasm").unwrap().contains("client"));
    // 플러그인은 클라에 안 보인다 — 접속 절차 없음 (바닐라 클라도 들어온다)
    assert!(!e.srv.v5.as_ref().unwrap().handshake());
    assert!(e.base.join("plugins/base").is_dir(), "데이터 폴더");
    assert!(e.base.join("plugins/permissions.json").is_file(), "권한 파일 틀");
}

/// mods/ 의 모드는 mc_plugin 을 못 쓴다 (모드 실패), 플러그인은 mods/ 의 모드에 기댈 수 있다
#[test]
fn 모드와_플러그인_경계() {
    let modx = {
        let t = T { id: "modx", imports: r#"(import "mc_plugin" "reply" (func $r (param i32 i32) (result i32)))"#, ..Default::default() };
        wat::parse_str(wat(&t)).unwrap()
    };
    let lib = {
        let t = T { id: "libmod", extra_json: r#","side":"server""#, ..Default::default() };
        wat::parse_str(wat(&t)).unwrap()
    };
    let e = Env::with_mods("edge", &[("p.wasm", bare("uses_lib", r#"{"depend":["libmod"]}"#))], &[("m.wasm", modx), ("l.wasm", lib)]);
    assert!(e.runner().failed.iter().any(|(f, why)| f == "m.wasm" && why.contains("플러그인")), "{:?}", e.runner().failed);
    assert!(e.alive("libmod") && e.alive("uses_lib"));
}

/// 명령: 권한 노드가 없으면 거절(빨강), 콘솔은 언제나 — 답은 보낸이에게 (콘솔이면 콘솔 줄로)
#[test]
fn 명령_권한과_콘솔() {
    let cmd = wat_str(r#"{"name":"hello","description":"인사","usage":"/hello","aliases":["hi"],"permission":"tp.hello"}"#);
    let data = format!(r#"(data (i32.const 1000) "{cmd}") (data (i32.const 1500) "hello!")"#);
    let init = format!("(drop (call $command (i32.const 1000) (i32.const {})))", cmd.replace("\\\"", "\"").len());
    let ev = "(if (i32.eq (local.get $k) (i32.const 23)) (then (drop (call $reply (i32.const 1500) (i32.const 6))))) (i32.const 0)";
    let p = plug("hp", "1.0.0", r#"{"permissions":{"tp.hello":"false"}}"#, &init, ev, &data);
    let mut e = Env::new("cmd", &[("hp.wasm", p)]);
    let (i, rx) = add_player(&mut e.srv, "steve");
    assert!(event::on_command(&mut e.srv, i, "hello"));
    let c = chats(&rx);
    assert!(c.iter().any(|j| j.contains("commands.generic.permission")), "거절: {c:?}");
    assert!(!c.iter().any(|j| j.contains("hello!")));
    // 콘솔
    let out = super::console(&mut e.srv, "hello").expect("플러그인 명령");
    assert_eq!(out, vec!["hello!".to_string()]);
    // 권한 파일로 주기 → 별칭으로도
    std::fs::write(e.base.join("plugins/permissions.json"), br#"{"players":{"Steve":["tp.*"]}}"#).unwrap();
    assert!(super::console(&mut e.srv, "plugin reloadperms").unwrap()[0].contains("다시 읽었다"));
    assert!(event::on_command(&mut e.srv, i, "hi"));
    assert!(chats(&rx).iter().any(|j| j.contains("hello!")));
    // 탭 완성: 권한 있으면 보임
    let mut l = Vec::new();
    event::complete(&mut e.srv, i, "/he", &mut l);
    assert!(l.contains(&"/hello".to_string()), "{l:?}");
    // /plugins 는 누구나, /plugin reload 는 op (노드 umbra.plugin.admin)
    assert!(event::on_command(&mut e.srv, i, "plugins"));
    assert!(chats(&rx).iter().any(|j| j.contains("플러그인 (1): hp")));
    assert!(event::on_command(&mut e.srv, i, "plugin reload hp"));
    assert!(chats(&rx).iter().any(|j| j.contains("권한이 없다")));
}

/// 스케줄러: init 에서 건 작업이 3 틱 뒤 TASK 로 오고, 그 안에서 데이터 폴더에 쓴다. 끄면 작업도 사라진다
#[test]
fn 스케줄러와_데이터_폴더() {
    let data = r#"(data (i32.const 1000) "n.txt")"#;
    // TASK: nums[1] = 꼬리표 (f64 8208) → 정수로 바꿔 1 바이트 쓰기
    let ev = "(if (i32.eq (local.get $k) (i32.const 27)) (then (i32.store8 (i32.const 1100) (i32.trunc_f64_s (f64.load (i32.const 8208)))) (drop (call $dwrite (i32.const 1000) (i32.const 5) (i32.const 1100) (i32.const 1))))) (i32.const 0)";
    let p = plug("sched", "1.0.0", "", "(drop (call $schedule (i32.const 3) (i32.const 0) (i32.const 42))) (drop (call $schedule (i32.const 50) (i32.const 0) (i32.const 9)))", ev, data);
    let mut e = Env::new("sched", &[("s.wasm", p)]);
    let f = e.base.join("plugins/sched/n.txt");
    super::tick(&mut e.srv);
    super::tick(&mut e.srv);
    assert!(!f.exists(), "아직");
    super::tick(&mut e.srv);
    assert_eq!(std::fs::read(&f).unwrap(), vec![42]);
    let mi = e.runner().mods.iter().position(|m| m.manifest.id == "sched").unwrap();
    assert_eq!(e.runner().plugin_state(mi).unwrap().tasks.len(), 1, "남은 50틱 작업");
    assert!(super::disable(&mut e.srv, "sched").is_ok());
    assert!(e.runner().plugin_state(mi).is_none(), "끄면 작업도 없음");
}

/// 데이터 폴더 경로: `..`·절대 경로·대문자·심링크 거부
#[test]
fn 데이터_경로_탈출_금지() {
    let base = crate::scratch().join(format!("plug-path-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("p");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(base.join("outside")).unwrap();
    assert!(host::data_write(&root, "a/b.json", b"{}"));
    assert_eq!(host::data_read(&root, "a/b.json").unwrap(), b"{}");
    assert_eq!(host::data_list(&root, "").unwrap(), "a/");
    for bad in ["../x", "/etc/passwd", "a/../../x", "A.txt", "a//b", ".", ""] {
        assert!(!host::data_write(&root, bad, b"x"), "{bad}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(base.join("outside"), root.join("ln")).unwrap();
        assert!(!host::data_write(&root, "ln/x.txt", b"x"), "심링크 폴더");
        assert!(!base.join("outside/x.txt").exists());
        std::fs::write(base.join("outside/s.txt"), b"secret").unwrap();
        std::os::unix::fs::symlink(base.join("outside/s.txt"), root.join("s.txt")).unwrap();
        assert!(host::data_read(&root, "s.txt").is_none(), "심링크 파일");
        assert!(!host::data_delete(&root, "s.txt"));
    }
    assert!(host::data_delete(&root, "a/b.json"));
    let _ = std::fs::remove_dir_all(&base);
}

/// MONITOR(30000 이상) 구독자는 막지 못한다 — 같은 플러그인이 NORMAL 이면 막는다
#[test]
fn 모니터는_보기만() {
    let mon = plug("mon", "1.0.0", "", &format!("(drop (call $sub (i32.const {}) (i32.const 1) (i32.const {})))", kind::BLOCK_BREAK, prio::MONITOR), "(i32.const 1)", "");
    let mut e = Env::new("mon", &[("m.wasm", mon)]);
    let (stop, _) = event::pre(&mut e.srv, Event::pre(kind::BLOCK_BREAK, vec![1.0, 0.0, 0.0, 0.0, 1.0]));
    assert!(!stop, "MONITOR 는 못 막음");
    drop(e);
    let norm = plug("norm", "1.0.0", "", &format!("(drop (call $sub (i32.const {}) (i32.const 1) (i32.const {})))", kind::BLOCK_BREAK, prio::NORMAL), "(i32.const 1)", "");
    let mut e = Env::new("norm", &[("n.wasm", norm)]);
    let (stop, _) = event::pre(&mut e.srv, Event::pre(kind::BLOCK_BREAK, vec![1.0, 0.0, 0.0, 0.0, 1.0]));
    assert!(stop);
}

/// 다시 불러오기: 파일을 바꾸고 /plugin reload → 새 판. disable → enable. 의존한 플러그인은 같이 꺼진다
#[test]
fn 다시_불러오기() {
    let mut e = Env::new("reload", &[("a.wasm", bare("core", "")), ("b.wasm", bare("addon", r#"{"depend":["core"]}"#))]);
    let pd = e.base.join("plugins");
    std::fs::write(pd.join("a.wasm"), plug("core", "2.0.0", "", "", "(i32.const 0)", "")).unwrap();
    let r = super::console(&mut e.srv, "plugin reload core").unwrap();
    assert!(r[0].contains("2.0.0"), "{r:?}");
    assert_eq!(e.runner().mods.iter().find(|m| m.manifest.id == "core").unwrap().manifest.version, "2.0.0");
    assert!(e.alive("addon"), "다시 불러오기는 의존한 쪽을 안 끈다");
    let r = super::console(&mut e.srv, "plugin disable core").unwrap();
    assert!(r[0].contains("addon"), "{r:?}");
    assert!(!e.alive("core") && !e.alive("addon"));
    assert!(super::console(&mut e.srv, "plugin enable addon").unwrap()[0].contains("core"), "의존이 꺼져 있으면 못 켬");
    assert!(super::console(&mut e.srv, "plugin enable core").unwrap()[0].contains("올렸다"));
    assert!(super::console(&mut e.srv, "plugin enable addon").unwrap()[0].contains("올렸다"));
    // 새 파일 올리기
    std::fs::write(pd.join("c.wasm"), bare("third", "")).unwrap();
    assert!(super::console(&mut e.srv, "plugin load c").unwrap()[0].contains("올렸다"));
    assert!(e.alive("third"));
    let l = super::console(&mut e.srv, "plugins").unwrap();
    assert!(l[0].contains("(3)"), "{l:?}");
    let info = super::console(&mut e.srv, "plugin info core").unwrap();
    assert!(info.iter().any(|x| x.contains("켜짐")), "{info:?}");
}

/// 트랩 난 플러그인만 내려가고 다른 플러그인·서버는 계속
#[test]
fn 트랩은_그_플러그인만() {
    let bad = plug("bad", "1.0.0", "", "(drop (call $schedule (i32.const 1) (i32.const 0) (i32.const 0)))", "(if (i32.eq (local.get $k) (i32.const 27)) (then unreachable)) (i32.const 0)", "");
    let good = plug("good", "1.0.0", "", &format!("(drop (call $sub (i32.const {}) (i32.const 1) (i32.const 0)))", kind::CHAT), "(i32.const 1)", "");
    let mut e = Env::new("trap", &[("b.wasm", bad), ("g.wasm", good)]);
    super::tick(&mut e.srv);
    assert!(!e.alive("bad"));
    assert!(e.alive("good"));
    let (stop, _) = event::pre(&mut e.srv, Event::pre(kind::CHAT, vec![1.0]).with_data("x"));
    assert!(stop, "남은 플러그인은 그대로 동작");
    let _ = PRE;
}

// ------------------------------------------------------------------ ---- isplug2 ---- 서비스

/// 서비스 `economy` 제공자. 메서드 첫 글자: e 몸통 그대로 · w 부른 플러그인 id · i 내 id · r 거절(7, 답 "no") · t 트랩 · c 나 자신을 다시 부름(결과 i32)
fn provider(id: &str, plugin_json: &str, prio: i32) -> Vec<u8> {
    let data = format!(
        r#"(data (i32.const 1000) "economy") (data (i32.const 1100) "echo") (data (i32.const 1200) "no") (data (i32.const 1500) "{id}")
  (func (export "mc_plugin_service") (param $s i32) (result i32) (local $n i32) (local $m i32)
    (drop (call $sreq (i32.const 0) (i32.const 2000) (i32.const 64)))
    (local.set $m (i32.load8_u (i32.const 2000)))
    (if (i32.eq (local.get $m) (i32.const 116)) (then unreachable))
    (if (i32.eq (local.get $m) (i32.const 114)) (then (drop (call $sret (i32.const 1200) (i32.const 2))) (return (i32.const 7))))
    (if (i32.eq (local.get $m) (i32.const 119)) (then (local.set $n (call $sreq (i32.const 2) (i32.const 3000) (i32.const 64))) (drop (call $sret (i32.const 3000) (local.get $n))) (return (i32.const 0))))
    (if (i32.eq (local.get $m) (i32.const 105)) (then (drop (call $sret (i32.const 1500) (i32.const {idl}))) (return (i32.const 0))))
    (if (i32.eq (local.get $m) (i32.const 99)) (then (i32.store (i32.const 3000) (call $scall (i32.const 1000) (i32.const 7) (i32.const 1100) (i32.const 4) (i32.const 0) (i32.const 0))) (drop (call $sret (i32.const 3000) (i32.const 4))) (return (i32.const 0))))
    (local.set $n (call $sreq (i32.const 1) (i32.const 3000) (i32.const 4096)))
    (drop (call $sret (i32.const 3000) (local.get $n)))
    (i32.const 0))"#,
        idl = id.len()
    );
    plug(id, "1.0.0", plugin_json, &format!("(drop (call $sprov (i32.const 1000) (i32.const 7) (i32.const {prio})))"), "(i32.const 0)", &data)
}

/// 쓰는 쪽: CHAT PRE 가 오면 economy.<method>(body) 를 불러 `r.txt` = [돌려받은 i32][답]. SERVICE 사건이면 `s.txt` = [상태]
fn consumer(id: &str, plugin_json: &str, method: &str, body: &str) -> Vec<u8> {
    let data = format!(r#"(data (i32.const 1000) "economy") (data (i32.const 1100) "{method}") (data (i32.const 1200) "{body}") (data (i32.const 1600) "r.txt") (data (i32.const 1610) "s.txt")"#);
    let ev = format!(
        r#"(if (i32.eq (local.get $k) (i32.const 3)) (then
      (i32.store (i32.const 1300) (call $scall (i32.const 1000) (i32.const 7) (i32.const 1100) (i32.const {ml}) (i32.const 1200) (i32.const {bl})))
      (local.set $n (call $sreply (i32.const 1304) (i32.const 60)))
      (drop (call $dwrite (i32.const 1600) (i32.const 5) (i32.const 1300) (i32.add (i32.const 4) (local.get $n))))))
    (if (i32.eq (local.get $k) (i32.const 28)) (then
      (i32.store8 (i32.const 1400) (i32.trunc_f64_s (f64.load (i32.const 8200))))
      (drop (call $dwrite (i32.const 1610) (i32.const 5) (i32.const 1400) (i32.const 1)))))
    (i32.const 0)"#,
        ml = method.len(),
        bl = body.len()
    );
    plug(id, "1.0.0", plugin_json, &format!("(drop (call $sub (i32.const {}) (i32.const 1) (i32.const 0)))", kind::CHAT), &ev, &data)
}

/// 채팅 하나를 쏘고 쓰는 쪽 `r.txt` 를 읽는다 → (돌려받은 값, 답)
fn chat_call(e: &mut Env, user: &str) -> (i32, Vec<u8>) {
    let f = e.base.join("plugins").join(user).join("r.txt");
    let _ = std::fs::remove_file(&f);
    event::pre(&mut e.srv, Event::pre(kind::CHAT, vec![1.0]).with_data("x"));
    let b = std::fs::read(&f).unwrap_or_else(|_| panic!("{user} r.txt 없음"));
    (i32::from_le_bytes(b[..4].try_into().unwrap()), b[4..].to_vec())
}

#[test]
fn 서비스_부르기와_보낸이() {
    // 제공자 id 가 사전순으로 뒤여도 쓰는 쪽보다 먼저 켠다
    let mut e = Env::new(
        "svc",
        &[
            ("p.wasm", provider("zeco", r#"{"provides":["economy"]}"#, 0)),
            ("a.wasm", consumer("shop", r#"{"uses":["economy"]}"#, "echo", "hi")),
            ("b.wasm", consumer("who", r#"{"uses":["economy"]}"#, "whoami", "")),
            ("c.wasm", consumer("ref", r#"{"softuses":["economy"]}"#, "refuse", "")),
            ("d.wasm", consumer("cyc", r#"{"softuses":["economy"]}"#, "cycle", "")),
        ],
    );
    assert_eq!(e.order().first().map(String::as_str), Some("zeco"), "{:?}", e.order());
    assert_eq!(chat_call(&mut e, "shop"), (2, b"hi".to_vec()));
    assert_eq!(chat_call(&mut e, "who"), (3, b"who".to_vec()), "부른 플러그인 id");
    assert_eq!(chat_call(&mut e, "ref"), (svc::REFUSED, b"no".to_vec()), "거절 + 답 몸통");
    // 제공자가 자기 자신을 다시 부르면 고리
    let (r, b) = chat_call(&mut e, "cyc");
    assert_eq!(r, 4);
    assert_eq!(i32::from_le_bytes(b[..4].try_into().unwrap()), svc::CYCLE);
    assert!(e.alive("zeco"));
    // /plugin services · info
    let l = super::console(&mut e.srv, "plugin services").unwrap();
    assert!(l.iter().any(|x| x.contains("economy ← zeco") && x.contains("shop")), "{l:?}");
    let l = super::console(&mut e.srv, "plugin info zeco").unwrap();
    assert!(l.iter().any(|x| x.contains("economy(열림")), "{l:?}");
}

#[test]
fn 서비스_트랩은_제공자만() {
    let mut e = Env::new("svctrap", &[("p.wasm", provider("eco", r#"{"provides":["economy"]}"#, 0)), ("a.wasm", consumer("boom", r#"{"softuses":["economy"]}"#, "trap", ""))]);
    assert_eq!(chat_call(&mut e, "boom").0, svc::FAILED);
    assert!(!e.alive("eco") && e.alive("boom"), "트랩은 제공자만 내린다");
    assert_eq!(chat_call(&mut e, "boom").0, svc::NONE, "내려간 뒤엔 없음");
}

#[test]
fn 서비스_우선순위와_선언() {
    let mut e = Env::new(
        "svcprio",
        &[
            ("1.wasm", provider("lowp", r#"{"provides":["economy"]}"#, 0)),
            ("2.wasm", provider("highp", r#"{"provides":["economy"]}"#, 10)),
            ("3.wasm", provider("undecl", "", 99)),
            ("4.wasm", consumer("u", r#"{"uses":["economy"]}"#, "id", "")),
        ],
    );
    assert_eq!(chat_call(&mut e, "u"), (5, b"highp".to_vec()), "priority 큰 것");
    // 선언(provides) 밖 이름은 못 연다
    let mi = e.runner().mods.iter().position(|m| m.manifest.id == "undecl").unwrap();
    assert!(e.runner().plugin_state(mi).unwrap().services.is_empty());
    // 하나를 꺼도 다른 제공자가 있으면 쓰는 쪽은 그대로
    let r = super::console(&mut e.srv, "plugin disable highp").unwrap();
    assert!(!r[0].contains("함께"), "{r:?}");
    assert!(e.alive("u"));
    assert_eq!(chat_call(&mut e, "u"), (4, b"lowp".to_vec()));
    // 마지막 제공자를 끄면 uses 로 쓰던 쪽도 같이 꺼진다
    let r = super::console(&mut e.srv, "plugin disable lowp").unwrap();
    assert!(r[0].contains("u"), "{r:?}");
    assert!(!e.alive("u"));
}

#[test]
fn 서비스_없을_때와_다시_불러오기() {
    let mut e = Env::new(
        "svcmiss",
        &[("a.wasm", consumer("need", r#"{"uses":["economy"]}"#, "echo", "x")), ("b.wasm", consumer("soft", r#"{"softuses":["economy"]}"#, "echo", "x"))],
    );
    assert!(e.failed("a.wasm").unwrap().contains("economy"), "uses 는 내놓는 쪽이 있어야");
    assert!(e.alive("soft"));
    assert_eq!(chat_call(&mut e, "soft").0, svc::NONE, "softuses 는 켜지고 부르면 없음");
    // 나중에 제공자를 올리면 생김(1) 사건
    let pd = e.base.join("plugins");
    std::fs::write(pd.join("p.wasm"), provider("eco", r#"{"provides":["economy"]}"#, 0)).unwrap();
    assert!(super::console(&mut e.srv, "plugin load p").unwrap()[0].contains("올렸다"));
    let s = pd.join("soft/s.txt");
    assert_eq!(std::fs::read(&s).unwrap(), vec![svc_state::UP as u8]);
    assert_eq!(chat_call(&mut e, "soft"), (1, b"x".to_vec()));
    // 다시 불러오기: 쓰는 쪽은 안 꺼지고 바뀜(2)
    assert!(super::console(&mut e.srv, "plugin reload eco").unwrap()[0].contains("다시 올렸다"));
    assert!(e.alive("soft"));
    assert_eq!(std::fs::read(&s).unwrap(), vec![svc_state::CHANGED as u8]);
    assert_eq!(chat_call(&mut e, "soft"), (1, b"x".to_vec()), "새 인스턴스로 이어짐");
    // 끄면 사라짐(0)
    super::console(&mut e.srv, "plugin disable eco").unwrap();
    assert_eq!(std::fs::read(&s).unwrap(), vec![svc_state::DOWN as u8]);
    assert!(e.alive("soft"), "softuses 는 같이 안 꺼짐");
    assert_eq!(chat_call(&mut e, "soft").0, svc::NONE);
}

#[test]
fn 매니페스트_서비스_칸() {
    let m = meta_json(br#"{"id":"a","plugin":{"provides":["economy",""],"uses":["perm.v1"],"softuses":["chat","perm.v1"]}}"#, &BTreeMap::new()).unwrap();
    assert_eq!(m.provides, vec!["economy"]);
    assert_eq!(m.uses, vec!["perm.v1"]);
    assert_eq!(m.softuses, vec!["chat"], "uses 와 겹친 것은 뺀다");
    assert!(meta_json(br#"{"id":"a","plugin":{"provides":["Eco"]}}"#, &BTreeMap::new()).is_err());
    assert!(meta_json(br#"{"id":"a","plugin":{"uses":[1]}}"#, &BTreeMap::new()).is_err());
    assert!(svc::name_ok("economy") && svc::name_ok("vault.eco-1") && !svc::name_ok("1eco") && !svc::name_ok(""));
}

/// 콘솔 명령도 COMMAND 사건 (보낸이 -1). 플러그인이 막으면 아무것도 안 한다. 모드(mods/)에는 안 간다
#[test]
fn 콘솔_명령_사건() {
    // 'b' 로 시작하는 명령만 막는다 (data 첫 바이트: 사건 바이트 안 data 위치 대신 — nums[0] 이 -1 인지도 본다)
    let ev = "(if (i32.eq (local.get $k) (i32.const 4)) (then (i32.store8 (i32.const 1400) (i32.add (i32.const 100) (i32.trunc_f64_s (f64.load (i32.const 8200))))) (drop (call $dwrite (i32.const 1600) (i32.const 5) (i32.const 1400) (i32.const 1))) (return (i32.const 1)))) (i32.const 0)";
    let guard = plug("guard", "1.0.0", "", &format!("(drop (call $sub (i32.const {}) (i32.const 1) (i32.const 0)))", kind::COMMAND), ev, r#"(data (i32.const 1600) "c.txt")"#);
    // 모드: COMMAND PRE 를 받으면 트랩 (콘솔 사건이 모드에 가면 내려간다)
    let modt = {
        let body = format!(
            r#"(func (export "mc_server_init") (drop (call $sub (i32.const {}) (i32.const 1) (i32.const 0))))
  (func (export "mc_server_event") (param i32 i32) (result i32) unreachable)"#,
            kind::COMMAND
        );
        let t = T { id: "watcher", imports: r#"(import "mc_srv_event" "subscribe" (func $sub (param i32 i32 i32) (result i32)))"#, body: &body, extra_json: r#","side":"server""#, ..Default::default() };
        wat::parse_str(wat(&t)).unwrap()
    };
    let mut e = Env::with_mods("conscmd", &[("g.wasm", guard)], &[("w.wasm", modt)]);
    assert!(e.alive("watcher"));
    let out = super::console_line(&mut e.srv, "/plugins");
    assert!(out.is_empty(), "막힘: {out:?}");
    assert_eq!(std::fs::read(e.base.join("plugins/guard/c.txt")).unwrap(), vec![99], "보낸이 eid -1");
    assert!(e.alive("watcher"), "콘솔 COMMAND 는 모드에 안 간다");
}

/// ---- isver ---- /version·/ver·/about: 서버 줄 + 수 줄, 플러그인 이름이면 그 정보, 없으면 안내, 권한 노드·탭 완성
#[test]
fn 버전_명령() {
    let p = plug("hp", "1.2.3", r#"{"provides":["economy"]}"#, "", "(i32.const 0)", "");
    let mut e = Env::new("ver", &[("hp.wasm", p)]);
    // 콘솔
    let out = super::console(&mut e.srv, "version").expect("콘솔 /version");
    assert!(out[0].starts_with(&format!("Umbra {} (빌드 ", env!("CARGO_PKG_VERSION"))), "{out:?}");
    assert!(out[0].contains("마인크래프트 1.8.9 (프로토콜 47)"), "{out:?}");
    assert_eq!(out[1], "플러그인 1개 · 모드 0개");
    assert_eq!(super::console(&mut e.srv, "/ver").unwrap(), out);
    assert_eq!(super::console(&mut e.srv, "about").unwrap(), out);
    let one = super::console(&mut e.srv, "version hp").unwrap();
    assert!(one[0].contains("1.2.3") && one[0].contains("(hp)"), "{one:?}");
    assert!(one.iter().any(|l| l.contains("제공 서비스: economy")), "{one:?}");
    let none = super::console(&mut e.srv, "version nope").unwrap();
    assert!(none[0].contains("`nope`") && none[0].contains("/plugins"), "{none:?}");
    // 플레이어 (op 아님 — 기본 모두 허용)
    let (i, rx) = add_player(&mut e.srv, "steve");
    assert!(event::on_command(&mut e.srv, i, "version"));
    assert!(chats(&rx).iter().any(|j| j.contains("Umbra ")));
    // 권한 노드로 막기
    std::fs::write(e.base.join("plugins/permissions.json"), br#"{"players":{"steve":["-umbra.command.version"]}}"#).unwrap();
    super::console(&mut e.srv, "plugin reloadperms").unwrap();
    assert!(event::on_command(&mut e.srv, i, "ver"));
    assert!(chats(&rx).iter().any(|j| j.contains("권한이 없다")));
    // 탭 완성
    std::fs::write(e.base.join("plugins/permissions.json"), br#"{}"#).unwrap();
    super::console(&mut e.srv, "plugin reloadperms").unwrap();
    let mut l = Vec::new();
    event::complete(&mut e.srv, i, "/ve", &mut l);
    assert_eq!(l, vec!["/ver".to_string(), "/version".to_string()], "{l:?}");
    let mut l = Vec::new();
    event::complete(&mut e.srv, i, "/version h", &mut l);
    assert_eq!(l, vec!["hp".to_string()], "{l:?}");
}

/// 플러그인 폴더가 없는 서버도 /version 은 된다 (권한 표가 없으니 모두 허용)
#[test]
fn 버전_명령_플러그인_없이() {
    let mut srv = test_server("ver-none", 2);
    assert!(srv.v5.is_none());
    let out = super::console(&mut srv, "version").unwrap();
    assert!(out[0].contains("Umbra") && out[1] == "플러그인 0개 · 모드 0개", "{out:?}");
    assert!(super::console(&mut srv, "version x").unwrap()[0].contains("플러그인이 없다"));
}
