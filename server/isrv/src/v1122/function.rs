//! ---- isrv12c ---- 1.12.2 함수 (`/function`·`gameLoopFunction`·`/reload`).
//! 정품 대조: nt FunctionManager (h() 읽기: world/data/functions 아래 *.mcfunction, 첫 폴더 = 이름공간 · a(bm, bn) 대기열 실행 ·
//! e() 매 틱 gameLoopFunction · f() 다시 읽기 · c() maxCommandChainLength), bm FunctionObject (a(nt, List) 줄 읽기 — `#`·빈 줄 건너뜀,
//! 모르는 명령이면 함수 통째로 못 읽음 · b 명령 줄 · d 안에서 부른 함수), ci CommandFunction, da CommandReload, MinecraftServer.D()
//! (차원 틱 · connection · players 다음 commandFunctions) · aM() (다시 읽기).
//! 근사: 정품 bo 감싼 보낸 사람(권한 2·피드백 끔)은 「권한 3 이상 명령은 막고 결과 글은 버림」 으로. 운영자 알림·CommandStats 는 미확인.
//!
//! ---- isdpack ---- 1.13+ (1.16.5 서버) 도 **같은 실행 길**을 쓴다 — 함수 표만 데이터팩(`crate::datapack`)이 채운다.
//! 정품 1.16.5 대조: vx ServerFunctionManager (a(cy, db) 실행: 도는 중이면 f 목록(대기열 수 + f 수 < 최대)에 cy.d 를 넣고 0,
//! 한 칸 돌 때마다 f 를 순서대로 대기열 앞에 · d() 틱: tick 태그 함수들 → 처음/다시 읽은 뒤면 load 태그 함수들 · e() 보낸 사람 = 서버 권한 2·피드백 끔),
//! cy CommandFunction (a(): 줄마다 trim · `#`·빈 줄 건너뜀 · `/` 로 시작하면 오류 · 디스패처로 못 읽으면 함수 통째로 버림 · cy.d 펼침 = min(줄 수, 최대 − 대기열)),
//! xb FunctionCommand (`function <이름|#태그>` → success.single / success.multiple), ev FunctionArgument (arguments.function.unknown / tag.unknown).
//! 1.12 와 다른 곳: 안에서 부른 함수를 곧바로 대기열 앞에 넣지 않고 f 에 모았다가 넣는다 (한 명령이 여러 번 부르면 부른 차례 그대로).

use crate::datapack::cmd16::Pre;
use crate::server::Server;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// 줄을 돌릴 보낸 사람 (bn)
#[derive(Clone, Copy)]
pub struct Sender {
    pub me: Option<usize>,
    pub src: (f64, f64, f64),
}

#[derive(Clone)]
enum Entry {
    /// bm.b 명령 줄
    Line(String, Sender),
    /// bm.d 함수 안에서 부른 함수 (풀 때 펼침)
    Call(String, Sender),
    /// ---- isdpack2 ---- 1.13+ vx.a: 미리 읽은 줄 (함수, 줄 번호) + 출처 (cy.b)
    Line16(Arc<Vec<Pre>>, usize, crate::cmd13::Src),
    /// ---- isdpack2 ---- 1.13+ cy.d: 도는 중에 부른 함수 (풀 때 펼침)
    Call16(String, crate::cmd13::Src),
}

#[derive(Default)]
pub struct Functions {
    loaded: bool,
    /// nf 이름 → 명령 줄 (정품 HashMap)
    pub(crate) map: HashMap<String, Vec<String>>,
    /// ---- isdpack ---- 1.13+ 함수 태그 (vw.f aem) — 이름 → 함수 이름들 (넣은 차례)
    pub(crate) tags: HashMap<String, Vec<String>>,
    /// ---- isdpack2 ---- 1.13+ 미리 읽은 줄 (cmd13 ParseResults)
    pub(crate) pre16: HashMap<String, Arc<Vec<Pre>>>,
    /// ---- isdpack ---- 1.13+ 실행 방식 (vx) — 데이터팩이 표를 채웠을 때 켬
    pub(crate) v16: bool,
    /// ---- isdpack ---- vx.f: 도는 중에 부른 함수 (한 칸 돈 뒤 대기열 앞에)
    pending: Vec<Entry>,
    /// ---- isdpack ---- vx.g: #minecraft:tick 함수들 · vx.h: 다음 틱에 #minecraft:load 를 돌릴지
    pub(crate) tick_fns: Vec<String>,
    pub(crate) load_pending: bool,
    /// nt.e: 지난번 gameLoopFunction 글자 ("-" 로 시작)
    loop_name: String,
    loop_fn: Option<String>,
    queue: VecDeque<Entry>,
    running: bool,
}

/// nf(String): 콜론 없으면 minecraft:, 소문자
pub fn name(s: &str) -> String {
    let s = s.to_ascii_lowercase();
    if s.contains(':') { s } else { format!("minecraft:{s}") }
}

/// ns 아는 명령인가 (bl.b() 명령표 — 별칭 포함, 글자 그대로)
fn known_command(srv: &Server, c: &str) -> bool {
    // ---- isdpack ---- 1.13+: 정품 디스패처의 뿌리 이름 중 함수 권한(function-permission-level, 기본 2)으로 쓸 수 있는 것 (requires 가 거짓이면 「모르는 명령」)
    if srv.props.ver.datapacks() {
        return crate::datapack::command16_level(c).is_some_and(|l| l <= srv.props.function_permission_level());
    }
    (crate::cmd::COMMANDS.iter().any(|(n, _, _)| *n == c) || crate::cmd::ALIASES.iter().any(|(_, a)| *a == c)) && srv.props.ver.has_command(c)
}

/// bm.a(nt, List): trim · `#`·빈 줄 건너뜀 · 첫 낱말이 명령이 아니면 Err (함수 통째로 버림)
pub fn parse(srv: &Server, text: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for l in text.lines() {
        let l = l.trim();
        if l.starts_with('#') || l.is_empty() {
            continue;
        }
        let c = l.split(' ').next().unwrap_or("");
        if !known_command(srv, c) {
            if c.starts_with("//") {
                return Err(format!("Unknown or invalid command '{c}' (if you intended to make a comment, use '#' not '//')"));
            }
            if c.starts_with('/') && c.len() > 1 {
                return Err(format!("Unknown or invalid command '{c}' (did you mean '{}'? Do not use a preceding forwards slash.)", &c[1..]));
            }
            return Err(format!("Unknown or invalid command '{c}'"));
        }
        out.push(l.to_string());
    }
    Ok(out)
}

fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut v: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    v.sort();
    for p in v {
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|e| e == "mcfunction") {
            out.push(p);
        }
    }
}

/// nt.f()·h(): 비우고 world/data/functions 를 다시 읽는다
pub fn reload(srv: &mut Server) {
    // ---- isdpack ---- 1.13+: 함수는 데이터팩에서 (world/data/functions 는 1.12 까지)
    if srv.props.ver.datapacks() {
        crate::datapack::reload(srv);
        return;
    }
    let root = srv.level.dir.join("data").join("functions");
    let _ = std::fs::create_dir_all(&root);
    let mut files = Vec::new();
    walk(&root, &mut files);
    let mut map = HashMap::new();
    for f in files {
        let Ok(rel) = f.strip_prefix(&root) else { continue };
        let rel = rel.with_extension("");
        let rel = rel.to_string_lossy().replace('\\', "/");
        let Some((ns, path)) = rel.split_once('/') else { continue };
        let key = format!("{}:{}", ns.to_ascii_lowercase(), path.to_ascii_lowercase());
        match std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| parse(srv, &t)) {
            Ok(lines) => {
                map.insert(key, lines);
            }
            Err(e) => eprintln!("[isrv] Couldn't read custom function {key} from {}: {e}", f.display()),
        }
    }
    if !map.is_empty() {
        eprintln!("[isrv] Loaded {} custom command functions", map.len());
    }
    let fx = &mut srv.func12;
    fx.map = map;
    fx.loop_fn = None;
    fx.loop_name = "-".into();
    fx.loaded = true;
}

/// ---- isdpack ---- vx.a(vw): 데이터팩이 읽은 함수·함수 태그를 넣는다 → tick 목록 다시, 다음 틱에 load (vx.b(vw): h = true)
/// ---- isdpack2 ---- 줄은 cmd13 로 미리 읽은 것 (datapack::cmd16::parse_lines)
pub fn install16(srv: &mut Server, map: HashMap<String, Vec<Pre>>, tags: HashMap<String, Vec<String>>) {
    let fx = &mut srv.func12;
    fx.tick_fns = tags.get("minecraft:tick").cloned().unwrap_or_default();
    fx.map = map.iter().map(|(k, v)| (k.clone(), v.iter().map(|p| p.text.clone()).collect())).collect();
    fx.pre16 = map.into_iter().map(|(k, v)| (k, Arc::new(v))).collect();
    fx.tags = tags;
    fx.v16 = true;
    fx.loaded = true;
    fx.load_pending = true;
    fx.loop_fn = None;
    fx.loop_name = "-".into();
}

fn ensure(srv: &mut Server) {
    if !srv.func12.loaded && !srv.props.ver.datapacks() {
        reload(srv);
    }
}

pub fn exists(srv: &mut Server, key: &str) -> bool {
    ensure(srv);
    srv.func12.map.contains_key(key)
}

/// ---- isdpack ---- 함수 태그 (vx.b(vk) → vw.b(vk) aem.b: 없으면 None)
pub fn tag(srv: &Server, key: &str) -> Option<Vec<String>> {
    srv.func12.tags.get(key).cloned()
}

/// nt.c(): maxCommandChainLength (amr.c: 숫자 아니면 0)
fn max_chain(srv: &Server) -> usize {
    srv.level.rule("maxCommandChainLength").trim().parse::<i32>().unwrap_or(0).max(0) as usize
}

/// bm.b.a: 명령 하나 (bo 감싼 보낸 사람 — 권한 2, 결과 글 버림)
fn exec_line(srv: &mut Server, line: &str, s: Sender) {
    let c = line.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    // ---- isdpack ---- 1.13+: 읽을 때 이미 권한 2 로 걸렀다 (cy.a 의 db 권한) — 실행은 그 줄 그대로
    if srv.props.ver.datapacks() {
        let _ = crate::cmd::run_at_perm(srv, s.me, None, line, s.src);
        return;
    }
    let real = crate::cmd::ALIASES.iter().find(|(_, a)| *a == c).map(|(n, _)| *n).unwrap_or(&c);
    if crate::cmd::COMMANDS.iter().any(|(n, lvl, _)| *n == real && *lvl > 2) {
        return;
    }
    let _ = crate::cmd::run_at_perm(srv, s.me, None, line, s.src);
}

/// nt.a(bm, bn): 돌리고 돌린 명령 수 (이미 도는 중이면 대기열 앞에 넣고 0)
/// ---- isdpack ---- 1.13+ vx.a(cy, db): 도는 중이면 f(pending) 에 (대기열 + f < 최대일 때만), 한 칸 돌 때마다 f 를 차례대로 앞에
pub fn run(srv: &mut Server, key: &str, s: Sender) -> i32 {
    ensure(srv);
    // ---- isdpack2 ---- 1.13+: cmd13 출처로 (권한 2 · 피드백 끔 · @s = 보낸 플레이어)
    if srv.func12.v16 {
        let src = src16(srv, s);
        return run16(srv, key, src);
    }
    let max = max_chain(srv);
    let v16 = srv.func12.v16;
    if srv.func12.running {
        if v16 {
            if srv.func12.queue.len() + srv.func12.pending.len() < max {
                srv.func12.pending.push(Entry::Call(key.to_string(), s));
            }
        } else if srv.func12.queue.len() < max {
            srv.func12.queue.push_front(Entry::Call(key.to_string(), s));
        }
        return 0;
    }
    let Some(lines) = srv.func12.map.get(key).cloned() else { return 0 };
    srv.func12.running = true;
    for l in lines.into_iter().rev() {
        srv.func12.queue.push_front(Entry::Line(l, s));
    }
    drain(srv, max)
}

/// ---- isdpack2 ---- 1.13+ vx.a(cy, db): 미리 읽은 줄을 cmd13 출처로. 도는 중이면 f(pending) 에 (대기열 + f < 최대일 때만) 넣고 0
pub fn run16(srv: &mut Server, key: &str, src: crate::cmd13::Src) -> i32 {
    let max = max_chain(srv);
    if srv.func12.running {
        if srv.func12.queue.len() + srv.func12.pending.len() < max {
            srv.func12.pending.push(Entry::Call16(key.to_string(), src));
        }
        return 0;
    }
    let Some(f) = srv.func12.pre16.get(key).cloned() else { return 0 };
    srv.func12.running = true;
    for i in (0..f.len()).rev() {
        srv.func12.queue.push_front(Entry::Line16(f.clone(), i, src.clone()));
    }
    drain(srv, max)
}

/// ---- isdpack2 ---- 옛 보낸 사람 → 1.13 출처 (vx.e 꼴: 권한 2·피드백 끔. 플레이어면 @s·방향도)
fn src16(srv: &Server, s: Sender) -> crate::cmd13::Src {
    let rot = s.me.map_or((0.0, 0.0), |i| (srv.players[i].pitch, srv.players[i].yaw));
    crate::cmd13::Src { me: None, ent: s.me.map(crate::cmd_sel::Target::Player), pos: s.src, rot, perm: 2, eyes: false, silent: true, stores: vec![], dim: None }
}

/// 대기열을 비울 때까지 (최대 사슬 길이까지) — nt.a / vx.a 의 do-while
fn drain(srv: &mut Server, max: usize) -> i32 {
    let v16 = srv.func12.v16;
    let mut n = 0usize;
    loop {
        let Some(e) = srv.func12.queue.pop_front() else { break };
        match e {
            Entry::Line(l, s) => exec_line(srv, &l, s),
            Entry::Line16(f, i, src) => crate::datapack::cmd16::exec_pre(srv, &f[i], src),
            Entry::Call16(k, src) => {
                if let Some(f) = srv.func12.pre16.get(&k).cloned() {
                    let room = max.saturating_sub(srv.func12.queue.len());
                    let m = f.len().min(room);
                    for i in (0..m).rev() {
                        srv.func12.queue.push_front(Entry::Line16(f.clone(), i, src.clone()));
                    }
                }
            }
            Entry::Call(k, s) => {
                // bm.d.a / cy.d.a: min(줄 수, max − 대기열) 만큼 앞에
                if let Some(lines) = srv.func12.map.get(&k).cloned() {
                    let room = max.saturating_sub(srv.func12.queue.len());
                    let m = lines.len().min(room);
                    for l in lines.into_iter().take(m).rev() {
                        srv.func12.queue.push_front(Entry::Line(l, s));
                    }
                }
            }
        }
        if v16 && !srv.func12.pending.is_empty() {
            let p = std::mem::take(&mut srv.func12.pending);
            for e in p.into_iter().rev() {
                srv.func12.queue.push_front(e);
            }
        }
        n += 1;
        if n >= max {
            break;
        }
    }
    srv.func12.queue.clear();
    srv.func12.pending.clear();
    srv.func12.running = false;
    n as i32
}

/// nt.e(): 매 틱 (1.12 서버만) — gameLoopFunction 이 바뀌었으면 다시 찾고, 있으면 돌림 (보낸 사람 = 이름이 그 글자, 0,0,0)
pub fn tick(srv: &mut Server) {
    if srv.props.ver != crate::ver::SrvVer::V1_12_2 {
        return;
    }
    ensure(srv);
    let want = srv.level.rule("gameLoopFunction");
    if want != srv.func12.loop_name {
        let k = name(&want);
        srv.func12.loop_fn = srv.func12.map.contains_key(&k).then_some(k);
        srv.func12.loop_name = want;
    }
    if let Some(k) = srv.func12.loop_fn.clone() {
        run(srv, &k, Sender { me: None, src: (0.0, 0.0, 0.0) });
    }
}

/// ---- isdpack ---- vx.e(): 함수 틱·load 의 보낸 사람 = 서버(aE: 겉세계 생성 지점, 권한 4) → a(2) 권한 2 · 피드백 끔
fn server_sender(srv: &Server) -> Sender {
    let (x, y, z) = srv.level.spawn();
    Sender { me: None, src: (x as f64, y as f64, z as f64) }
}

/// ---- isdpack ---- vx.d(): 매 틱 맨 앞(MinecraftServer.b "commandFunctions") — tick 태그 함수들, 그다음 (다시) 읽은 뒤 처음이면 load 태그 함수들
pub fn tick16(srv: &mut Server) {
    if !srv.func12.v16 {
        return;
    }
    let src = server_sender(srv);
    for k in srv.func12.tick_fns.clone() {
        run(srv, &k, src);
    }
    if srv.func12.load_pending {
        srv.func12.load_pending = false;
        for k in tag(srv, "minecraft:load").unwrap_or_default() {
            run(srv, &k, src);
        }
    }
}

/// ---- isdpack ---- 1.13+ ev FunctionArgument 읽기: `#태그` 면 그 태그의 함수들, 아니면 함수 하나. 오류는 번역 키 줄
pub fn resolve16(srv: &Server, arg: &str) -> Result<Vec<String>, String> {
    use crate::cmd_tr::{err, s};
    if let Some(t) = arg.strip_prefix('#') {
        let k = crate::datapack::tags::res(t).map_err(|e| err("argument.id.invalid", &[s(e)]))?;
        return tag(srv, &k).ok_or_else(|| err("arguments.function.tag.unknown", &[s(&k)]));
    }
    let k = crate::datapack::tags::res(arg).map_err(|e| err("argument.id.invalid", &[s(e)]))?;
    if !srv.func12.map.contains_key(&k) {
        return Err(err("arguments.function.unknown", &[s(&k)]));
    }
    Ok(vec![k])
}

/// ---- isdpack ---- xb FunctionCommand (1.13+): function <이름|#태그> — 함수마다 vx.a(cy, 보낸 사람.피드백 끔.권한 최대 2) 의 합
pub fn command16(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    use crate::cmd_tr::{ok, s};
    if a.len() != 1 {
        // brigadier: 인자 수가 틀리면 command.unknown.argument / 모자라면 command.unknown.command (미확인: 정확한 글은 iscmd 디스패처 몫)
        return vec![crate::cmd_tr::err("command.unknown.argument", &[])];
    }
    let fns = match resolve16(srv, a[0]) {
        Ok(v) => v,
        Err(e) => return vec![e],
    };
    let mut n = 0;
    for k in &fns {
        n += run(srv, k, Sender { me, src });
    }
    if fns.len() == 1 {
        vec![ok("commands.function.success.single", &[s(n), s(&fns[0])])]
    } else {
        vec![ok("commands.function.success.multiple", &[s(n), s(fns.len())])]
    }
}

/// ci CommandFunction: function <name> [if|unless <selector>]
pub fn command(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    use crate::cmd_tr::{err, ok, s, usage};
    if srv.props.ver.datapacks() {
        return command16(srv, me, src, a);
    }
    if a.len() != 1 && a.len() != 3 {
        return vec![usage("commands.function.usage")];
    }
    let key = name(a[0]);
    if !exists(srv, &key) {
        return vec![err("commands.function.unknown", &[s(&key)])];
    }
    if a.len() == 3 {
        let want = match a[1] {
            "if" => true,
            "unless" => false,
            _ => return vec![usage("commands.function.usage")],
        };
        // d(server, bn, s) getEntityList: 선택자면 맞는 것 목록, 아니면 그 하나 (없으면 예외 → 거짓)
        let any = match crate::cmd_sel::parse(a[2]) {
            Ok(Some(sel)) => !crate::cmd_sel::select(srv, me, src, &sel).is_empty(),
            Ok(None) => crate::cmd_sel::one_entity(srv, me, src, a[2]).is_ok(),
            Err(_) => false,
        };
        if want != any {
            return vec![err("commands.function.skipped", &[s(&key)])];
        }
    }
    let n = run(srv, &key, Sender { me, src });
    vec![ok("commands.function.success", &[s(&key), s(n)])]
}

/// da CommandReload (권한 3): 인자 있으면 사용법. MinecraftServer.aM(): 플레이어 저장 · 노획표 · 발전 과제 · 함수 다시 읽기 · 다시 보내기
/// isrv: 노획표·발전 과제는 코드 표라 다시 읽을 것이 없다 — 함수만 다시 읽는다
pub fn reload_command(srv: &mut Server, a: &[&str]) -> Vec<String> {
    // ---- isdpack ---- 1.13+ xv ReloadCommand (권한 2): 성공 글 먼저, 그다음 팩 다시 고르고 읽기
    if srv.props.ver.datapacks() {
        return crate::datapack::reload_command(srv, a);
    }
    if !a.is_empty() {
        return vec![crate::cmd_tr::usage("commands.reload.usage")];
    }
    reload(srv);
    vec![crate::cmd_tr::ok("commands.reload.success", &[])]
}

#[cfg(test)]
#[path = "function_tests.rs"]
mod tests;
