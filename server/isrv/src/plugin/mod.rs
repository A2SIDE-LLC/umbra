//! ---- isplug ---- Umbra 서버 플러그인 (docs/lanes/isplug.md). 버킷·스피곳 플러그인이 하던 일을 wasm(Veil 모드와 같은 도구·SDK)으로.
//!
//! - **어디서**: 서버 주인이 `plugins/<이름>.wasm` 을 넣는다 (serve `--plugins 폴더`, [`crate::Options::plugins_dir`]).
//!   모드(`mods/`)와 같은 실행기([`crate::v5::run::Runner`])·같은 예산·같은 사건 버스(mc_srv_event)·같은 서버 API(mc_srv_data)를 쓴다.
//!   다른 점: 플러그인은 **서버에만** 있다 — 접속 절차(`gesshoku:reg`)·modfetch 에 안 들어가 바닐라 클라·月蝕 클라 모두 그냥 들어온다.
//!   그래서 클라와 맞춰야 하는 등록(블록·아이템·몹·조합법·탭)은 못 하고, 플러그인 전용 import 모듈 [`MODULE`](`mc_plugin`)을 더 쓴다.
//! - **매니페스트**: 모드와 같은 커스텀 섹션 `mc189-mod` JSON + `plugin` 칸 ([`Meta`]): 의존(`depend`, 판 범위)·부드러운 의존(`softdepend`)·
//!   먼저 켜기(`loadbefore`)·권한 노드 선언(`permissions`). 켜는 순서 = 의존 순서(위상 정렬, 같은 층은 id 사전순), 끄는 순서는 거꾸로.
//! - **명령**: `/plugins` · `/plugin list|info|reload|enable|disable|load|reloadperms` ([`builtin`]) — 서버를 끄지 않고 다시 불러온다.
//! - **권한**: [`perms`] (op 기본값 + `plugins/permissions.json`).
//! - **스케줄러**: `mc_plugin.schedule(delay, period, tag)` → 때가 되면 사건 `TASK`(27, 이 플러그인에만). 끄면 실행기와 함께 사라진다.
//! - **데이터 폴더**: `plugins/<id>/` 만 (`mc_plugin.data_*`, 경로 칸 규칙 + 심링크 거부).

pub mod host;
pub mod perms;
pub mod svc;
#[cfg(test)]
mod tests;

use crate::server::Server;
use crate::v5::run::{Runner, SrvMod};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// 플러그인 전용 import 모듈
pub const MODULE: &str = "mc_plugin";
/// `mc_plugin` 함수 이름 (서명은 host.rs)
pub const IMPORTS: &[&str] = &[
    "command", "has_perm", "schedule", "cancel_task", "data_read", "data_write", "data_list", "data_delete", "kick", "reply",
    // ---- isplug2 ---- 서비스 (svc.rs)
    "svc_provide", "svc_withdraw", "svc_has", "svc_call", "svc_reply", "svc_request", "svc_return",
];

/// 사건 priority (버킷 EventPriority 와 같은 순서 — 작은 것 먼저). MONITOR 이상은 보기만 (막기·고치기 잠금)
pub mod prio {
    pub const LOWEST: i32 = -20000;
    pub const LOW: i32 = -10000;
    pub const NORMAL: i32 = 0;
    pub const HIGH: i32 = 10000;
    pub const HIGHEST: i32 = 20000;
    pub const MONITOR: i32 = 30000;
}

/// 플러그인 하나가 가질 수 있는 스케줄러 작업 수
pub const TASKS_MAX: usize = 256;
/// 작업 지연·주기 상한 (틱, 약 6 일)
pub const TASK_TICKS_MAX: i64 = 10_000_000;
/// 플러그인 명령 권한 노드 (내장 명령)
pub const NODE_LIST: &str = "umbra.plugins";
pub const NODE_ADMIN: &str = "umbra.plugin.admin";
/// ---- isver ---- `/version` (기본 모두 허용 — 버킷과 같게)
pub const NODE_VERSION: &str = "umbra.command.version";
/// `/version` 이름들 (버킷: version · ver · about)
pub const VERSION_NAMES: [&str; 3] = ["version", "ver", "about"];

// ------------------------------------------------------------------ 매니페스트

/// 매니페스트 `plugin` 칸 (+ 모드와 같은 `description`·`authors`·`requires`)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    pub description: String,
    pub authors: Vec<String>,
    pub website: String,
    /// 꼭 있어야 하는 플러그인(또는 모드) id → 판 범위 (`requires` 와 `plugin.depend` 를 합친 것)
    pub depend: BTreeMap<String, String>,
    /// 있으면 그것 뒤에 켠다
    pub softdepend: Vec<String>,
    /// 이것들보다 먼저 켠다
    pub loadbefore: Vec<String>,
    /// 선언한 권한 노드 (노드, 기본값, 설명)
    pub perms: Vec<(String, perms::Default, String)>,
    /// ---- isplug2 ---- 내놓는 서비스 이름 (svc_provide 는 이 안의 이름만)
    pub provides: Vec<String>,
    /// ---- isplug2 ---- 꼭 쓰는 서비스 (내놓는다고 적은 플러그인이 없으면 못 켬, 내놓는 쪽이 꺼지면 같이 끔)
    pub uses: Vec<String>,
    /// ---- isplug2 ---- 있으면 쓰는 서비스 (내놓는 쪽 뒤에 켬)
    pub softuses: Vec<String>,
}

/// ---- isplug2 ---- 서비스 이름 목록 칸
fn svc_list(v: Option<&serde_json::Value>, what: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    match v {
        None | Some(serde_json::Value::Null) => {}
        Some(serde_json::Value::Array(a)) => {
            for x in a {
                let x = x.as_str().ok_or_else(|| format!("plugin.{what} 원소는 문자열이어야 한다"))?;
                if x.is_empty() {
                    continue; // SDK 매크로 끝 칸
                }
                if !svc::name_ok(x) {
                    return Err(format!("plugin.{what} 의 서비스 이름 `{x}` 가 [a-z][a-z0-9_.-]{{0,63}} 가 아니다"));
                }
                if !out.iter().any(|o| o == x) {
                    out.push(x.to_string());
                }
            }
        }
        Some(_) => return Err(format!("plugin.{what} 는 배열이어야 한다")),
    }
    if out.len() > svc::PROVIDE_MAX * 4 {
        return Err(format!("plugin.{what} 가 너무 많다"));
    }
    Ok(out)
}

fn id_list(v: Option<&serde_json::Value>, what: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    match v {
        None | Some(serde_json::Value::Null) => {}
        Some(serde_json::Value::Array(a)) => {
            for x in a {
                let x = x.as_str().ok_or_else(|| format!("plugin.{what} 원소는 문자열이어야 한다"))?;
                // SDK 매크로가 끝에 붙이는 빈 칸 (쉼표 맞추기)
                if x.is_empty() {
                    continue;
                }
                let (k, r) = x.split_once('@').unwrap_or((x, ""));
                if !crate::v5::valid_id(k) {
                    return Err(format!("plugin.{what} 의 id `{k}` 가 [a-z0-9_]{{1,32}} 가 아니다"));
                }
                crate::v5::parse_range(r)?;
                out.push((k.to_string(), r.to_string()));
            }
        }
        Some(serde_json::Value::Object(m)) => {
            for (k, r) in m {
                if !crate::v5::valid_id(k) {
                    return Err(format!("plugin.{what} 의 id `{k}` 가 틀렸다"));
                }
                let r = r.as_str().ok_or_else(|| format!("plugin.{what} 값은 판 범위 문자열"))?;
                crate::v5::parse_range(r)?;
                out.push((k.clone(), r.to_string()));
            }
        }
        Some(_) => return Err(format!("plugin.{what} 는 배열이어야 한다")),
    }
    Ok(out)
}

/// `mc189-mod` JSON → [`Meta`] (`requires` 는 이미 읽은 매니페스트에서 받는다)
pub fn meta_json(body: &[u8], requires: &BTreeMap<String, String>) -> Result<Meta, String> {
    let v: serde_json::Value = serde_json::from_slice(body).map_err(|e| format!("`mc189-mod` JSON 오류: {e}"))?;
    let s = |o: &serde_json::Value, k: &str| o.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let mut m = Meta { description: s(&v, "description"), website: s(&v, "website"), depend: requires.clone(), ..Default::default() };
    if let Some(a) = v.get("authors").and_then(|a| a.as_array()) {
        m.authors = a.iter().filter_map(|x| x.as_str()).map(String::from).collect();
    }
    let empty = serde_json::Value::Null;
    let p = v.get("plugin").unwrap_or(&empty);
    if !p.is_null() && !p.is_object() {
        return Err("`plugin` 칸은 객체여야 한다".into());
    }
    for (k, r) in id_list(p.get("depend"), "depend")? {
        m.depend.insert(k, r);
    }
    m.softdepend = id_list(p.get("softdepend"), "softdepend")?.into_iter().map(|(k, _)| k).collect();
    m.loadbefore = id_list(p.get("loadbefore"), "loadbefore")?.into_iter().map(|(k, _)| k).collect();
    match p.get("permissions") {
        None | Some(serde_json::Value::Null) => {}
        Some(serde_json::Value::Object(o)) => {
            for (node, d) in o {
                if node.is_empty() && d.is_null() {
                    continue; // SDK 매크로 끝 칸
                }
                if !perms::node_ok(node) {
                    return Err(format!("권한 노드 `{node}` 가 [a-z0-9_.-] 규칙에 안 맞는다"));
                }
                let (def, desc) = match d {
                    serde_json::Value::String(x) => (x.clone(), String::new()),
                    serde_json::Value::Object(_) => (s(d, "default"), s(d, "description")),
                    _ => return Err(format!("권한 `{node}` 는 문자열(기본값)이나 객체여야 한다")),
                };
                let def = if def.is_empty() { "op".into() } else { def };
                let def = perms::Default::parse(&def).ok_or_else(|| format!("권한 `{node}` 기본값 `{def}` 를 모른다 (true·false·op·not_op)"))?;
                m.perms.push((node.clone(), def, desc));
            }
        }
        Some(_) => return Err("plugin.permissions 는 객체(노드 → 기본값)여야 한다".into()),
    }
    m.provides = svc_list(p.get("provides"), "provides")?;
    if m.provides.len() > svc::PROVIDE_MAX {
        return Err(format!("plugin.provides 는 {} 개까지", svc::PROVIDE_MAX));
    }
    m.uses = svc_list(p.get("uses"), "uses")?;
    m.softuses = svc_list(p.get("softuses"), "softuses")?.into_iter().filter(|x| !m.uses.contains(x)).collect();
    if m.perms.len() > 512 {
        return Err("권한 노드가 512 개를 넘는다".into());
    }
    Ok(m)
}

/// 실행기에 올라간 플러그인의 바깥 정보 (SrvMod.plugin)
#[derive(Clone, Debug)]
pub struct Loaded {
    pub meta: Meta,
    /// 읽은 파일 (다시 불러오기)
    pub path: PathBuf,
}

/// 플러그인 명령 설명 (`mc_plugin.command`)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CmdMeta {
    pub description: String,
    pub usage: String,
    pub aliases: Vec<String>,
    pub node: Option<String>,
    pub deny: Option<String>,
}

/// 스케줄러 작업
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub id: i32,
    pub left: i64,
    /// 0 = 한 번
    pub period: i64,
    pub tag: i32,
}

/// 실행기 안 플러그인 상태 (SState.plugin) — 실행기를 버리면 같이 사라진다 (작업 자동 취소)
#[derive(Clone, Debug)]
pub struct PlugSt {
    pub data_dir: PathBuf,
    pub tasks: Vec<Task>,
    pub next_task: i32,
    /// 명령 번호 → 설명
    pub cmds: BTreeMap<i32, CmdMeta>,
    /// ---- isplug2 ---- 매니페스트 `provides` (svc_provide 가 이 이름만 받는다)
    pub declared: Vec<String>,
    /// ---- isplug2 ---- 지금 내놓은 서비스 (이름, priority) — 순번 = 서비스 번호
    pub services: Vec<(String, i32)>,
    /// ---- isplug2 ---- 올린 세대 (다시 불러오면 바뀐다 — 사건 SERVICE 「바뀜」)
    pub gen: u64,
    /// ---- isplug2 ---- 제공자로서 지금 받은 요청 (`mc_plugin_service` 동안만)
    pub svc_in: Option<svc::Req>,
    /// ---- isplug2 ---- 쓰는 쪽으로서 마지막 svc_call 의 답
    pub svc_reply: Vec<u8>,
}

static GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl PlugSt {
    pub fn new(data_dir: PathBuf) -> PlugSt {
        let gen = GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        PlugSt { data_dir, tasks: Vec::new(), next_task: 1, cmds: BTreeMap::new(), declared: Vec::new(), services: Vec::new(), gen, svc_in: None, svc_reply: Vec::new() }
    }

    /// ---- isplug2 ---- 서비스 열기 → 서비스 번호 (같은 이름이면 priority 만 바꿈). 선언 밖·이름 틀림·넘침 = -1
    pub fn provide(&mut self, name: &str, prio: i32) -> i32 {
        if !svc::name_ok(name) || !self.declared.iter().any(|d| d == name) {
            return -1;
        }
        if let Some(k) = self.services.iter().position(|(n, _)| n == name) {
            self.services[k].1 = prio;
            return k as i32;
        }
        if self.services.len() >= svc::PROVIDE_MAX {
            return -1;
        }
        self.services.push((name.to_string(), prio));
        self.services.len() as i32 - 1
    }

    /// 작업 하나 (delay 0 = 다음 틱). 번호, 넘치면 -1
    pub fn schedule(&mut self, delay: i64, period: i64, tag: i32) -> i32 {
        if self.tasks.len() >= TASKS_MAX || !(0..=TASK_TICKS_MAX).contains(&delay) || !(0..=TASK_TICKS_MAX).contains(&period) {
            return -1;
        }
        let id = self.next_task;
        self.next_task = self.next_task.wrapping_add(1).max(1);
        self.tasks.push(Task { id, left: delay.max(1), period, tag });
        id
    }

    pub fn cancel(&mut self, id: i32) -> bool {
        let n = self.tasks.len();
        if id == -1 {
            self.tasks.clear();
            return n > 0;
        }
        self.tasks.retain(|t| t.id != id);
        self.tasks.len() != n
    }

    /// 한 틱 지나기: 때가 된 (번호, 꼬리표). 한 번짜리는 빼고, 반복은 다시 건다 (작업 번호 순서)
    pub fn step(&mut self) -> Vec<(i32, i32)> {
        let mut due = Vec::new();
        for t in &mut self.tasks {
            t.left -= 1;
            if t.left <= 0 {
                due.push((t.id, t.tag));
                t.left = t.period;
            }
        }
        self.tasks.retain(|t| t.left > 0);
        due
    }
}

// ------------------------------------------------------------------ 서버 쪽 상태

/// V5.plugins
#[derive(Clone, Debug)]
pub struct State {
    pub dir: PathBuf,
    pub world_dir: PathBuf,
    pub perms: perms::PermFile,
    pub perm_err: Option<String>,
    /// 살아 있는 플러그인이 선언한 노드 기본값
    pub decls: BTreeMap<String, perms::Default>,
    /// 못 올린 파일 (파일 이름, 까닭)
    pub failed: Vec<(String, String)>,
    /// ---- isplug2 ---- 지난번 본 서비스 → (제공자 id, 세대) — 바뀌면 사건 SERVICE ([`svc_sync`])
    pub svc_seen: BTreeMap<String, (String, u64)>,
}

/// 폴더의 일반 파일 *.wasm (심링크 안 따라감, 이름순)
fn wasm_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| rd.filter_map(|e| e.ok()).filter(|e| e.file_type().is_ok_and(|t| t.is_file())).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "wasm")).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// 파일 하나 읽어 매니페스트까지 (아직 안 올림)
pub struct Prepared {
    pub file: String,
    pub path: PathBuf,
    pub manifest: crate::v5::Manifest,
    pub meta: Meta,
    pub wasm: Vec<u8>,
}

pub fn prepare(path: &Path) -> Result<Prepared, String> {
    let file = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let lm = std::fs::symlink_metadata(path).map_err(|e| format!("{e}"))?;
    if !lm.file_type().is_file() {
        return Err("일반 파일이 아니다 (심링크·폴더 금지)".into());
    }
    let wasm = std::fs::read(path).map_err(|e| format!("읽기: {e}"))?;
    if !crate::v5::is_v5(&wasm) {
        return Err("Veil v5 모듈이 아니다 (export `mc_common_init` 이 없다 — SDK `mc189_plugin!` 으로 만들 것)".into());
    }
    let mut manifest = crate::v5::manifest(&wasm)?;
    if manifest.side == crate::v5::Side::Client {
        return Err("side = client 는 플러그인이 될 수 없다".into());
    }
    manifest.side = crate::v5::Side::Server;
    let body = crate::v5::custom_section(&wasm, crate::v5::SECTION)?.unwrap_or_default();
    let meta = meta_json(body, &manifest.requires)?;
    Ok(Prepared { file, path: path.to_path_buf(), manifest, meta, wasm })
}

/// 켜는 순서 (위상 정렬: depend·softdepend 는 앞에, loadbefore 는 뒤에. 같은 층은 id 사전순). 고리에 걸린 것은 Err 목록
pub fn order(ps: &[(String, Meta)]) -> (Vec<String>, Vec<String>) {
    let ids: BTreeSet<&str> = ps.iter().map(|(i, _)| i.as_str()).collect();
    let mut need: BTreeMap<&str, BTreeSet<&str>> = ids.iter().map(|i| (*i, BTreeSet::new())).collect();
    for (id, m) in ps {
        for d in m.depend.keys().map(String::as_str).chain(m.softdepend.iter().map(String::as_str)) {
            if ids.contains(d) && d != id {
                need.get_mut(id.as_str()).unwrap().insert(d);
            }
        }
        for b in &m.loadbefore {
            if ids.contains(b.as_str()) && b != id {
                need.get_mut(b.as_str()).unwrap().insert(id.as_str());
            }
        }
        // ---- isplug2 ---- 쓰는 서비스를 내놓는 플러그인이 먼저
        for u in m.uses.iter().chain(m.softuses.iter()) {
            for (pid, pm) in ps {
                if pid != id && pm.provides.contains(u) {
                    need.get_mut(id.as_str()).unwrap().insert(pid.as_str());
                }
            }
        }
    }
    let mut out = Vec::new();
    loop {
        let Some(next) = need.iter().find(|(_, n)| n.is_empty()).map(|(k, _)| *k) else { break };
        need.remove(next);
        for n in need.values_mut() {
            n.remove(next);
        }
        out.push(next.to_string());
    }
    (out, need.keys().map(|k| k.to_string()).collect())
}

/// 살아 있는 플러그인·모드 (id → 판)
fn present(r: &Runner) -> BTreeMap<String, String> {
    r.mods.iter().filter(|m| m.alive()).map(|m| (m.manifest.id.clone(), m.manifest.version.clone())).collect()
}

/// 하나 올리기 (의존 검사 → 데이터 폴더 → 실행기)
fn load_one(r: &mut Runner, p: Prepared, plugins_dir: &Path, world_dir: &Path) -> Result<SrvMod, String> {
    if let Some(why) = crate::v5::requires_problem(&crate::v5::Manifest { requires: p.meta.depend.clone(), ..p.manifest.clone() }, &present(r)) {
        return Err(why.replace("모드", "플러그인(또는 모드)"));
    }
    // ---- isplug2 ---- 꼭 쓰는 서비스: 내놓는다고 적은 살아 있는 플러그인이 있어야 한다
    for u in &p.meta.uses {
        if !r.mods.iter().any(|m| m.alive() && m.plugin.as_ref().is_some_and(|q| q.meta.provides.contains(u))) {
            return Err(format!("서비스 `{u}` 를 내놓는 플러그인이 없다 (plugin.uses)"));
        }
    }
    let data = plugins_dir.join(&p.manifest.id);
    match std::fs::symlink_metadata(&data) {
        Ok(m) if !m.file_type().is_dir() => return Err(format!("데이터 폴더 `{}` 가 폴더가 아니다 (심링크 금지)", p.manifest.id)),
        Ok(_) => {}
        Err(_) => std::fs::create_dir_all(&data).map_err(|e| format!("데이터 폴더 만들기: {e}"))?,
    }
    let loaded = Loaded { meta: p.meta, path: p.path };
    r.load_ex(p.file, p.manifest, p.wasm, None, world_dir, Some((loaded, data)))
}

/// 세계를 열 때: 플러그인 폴더(없으면 만든다)의 플러그인을 의존 순서로 켠다
pub fn load_all(r: &mut Runner, dir: &Path, world_dir: &Path) -> State {
    let _ = std::fs::create_dir_all(dir);
    let mut failed = Vec::new();
    let mut ready: Vec<Prepared> = Vec::new();
    for path in wasm_files(dir) {
        match prepare(&path) {
            Ok(p) if r.mods.iter().any(|m| m.manifest.id == p.manifest.id) || ready.iter().any(|q| q.manifest.id == p.manifest.id) => {
                failed.push((p.file, format!("id `{}` 가 다른 플러그인·모드와 겹친다", p.manifest.id)));
            }
            Ok(p) => ready.push(p),
            Err(e) => failed.push((path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), e)),
        }
    }
    let (ord, cyc) = order(&ready.iter().map(|p| (p.manifest.id.clone(), p.meta.clone())).collect::<Vec<_>>());
    for id in cyc {
        if let Some(k) = ready.iter().position(|p| p.manifest.id == id) {
            let p = ready.remove(k);
            failed.push((p.file, "의존이 고리를 이룬다 (depend·softdepend·loadbefore)".into()));
        }
    }
    for id in ord {
        let Some(k) = ready.iter().position(|p| p.manifest.id == id) else { continue };
        let p = ready.remove(k);
        let file = p.file.clone();
        match load_one(r, p, dir, world_dir) {
            Ok(m) => r.mods.push(m),
            Err(e) => failed.push((file, e)),
        }
    }
    for (f, e) in &failed {
        eprintln!("[isrv] 플러그인 {f}: {e}");
    }
    let (perms, perm_err) = match perms::PermFile::load(dir) {
        Ok(p) => (p, None),
        Err(e) => {
            eprintln!("[isrv] 플러그인 권한 파일: {e} — 빈 설정으로");
            (perms::PermFile::default(), Some(e))
        }
    };
    let mut st = State { dir: dir.to_path_buf(), world_dir: world_dir.to_path_buf(), perms, perm_err, decls: BTreeMap::new(), failed, svc_seen: BTreeMap::new() };
    st.decls = decls(r);
    let names: Vec<String> = r.mods.iter().filter(|m| m.plugin.is_some()).map(|m| format!("{} {}", m.manifest.id, m.manifest.version)).collect();
    eprintln!("[isrv] 플러그인 {} 개 켬 ({}): {}", names.len(), dir.display(), names.join(", "));
    st
}

fn decls(r: &Runner) -> BTreeMap<String, perms::Default> {
    let mut d = BTreeMap::new();
    // 내장 명령: 목록은 누구나, 관리는 op (permissions.json 으로 바꿀 수 있다)
    d.insert(NODE_LIST.to_string(), perms::Default::True);
    d.insert(NODE_ADMIN.to_string(), perms::Default::Op);
    d.insert(NODE_VERSION.to_string(), perms::Default::True);
    for m in r.mods.iter().filter(|m| m.alive()) {
        for (n, v, _) in m.plugin.iter().flat_map(|p| p.meta.perms.iter()) {
            d.entry(n.clone()).or_insert(*v);
        }
    }
    d
}

// ------------------------------------------------------------------ 권한

/// 보낸이가 노드를 가졌나 (None = 콘솔 = 언제나)
pub fn has_perm(srv: &Server, sender: Option<usize>, node: &str) -> bool {
    let Some(i) = sender else { return true };
    let Some(p) = srv.players.get(i) else { return false };
    let is_op = srv.is_op(i);
    match srv.v5.as_ref().and_then(|v| v.plugins.as_ref()) {
        Some(st) => perms::has(&st.perms, &st.decls, &p.name, is_op, node),
        None => is_op,
    }
}

// ------------------------------------------------------------------ 실행기 빌리기

/// 실행기를 서버에서 떼어 `f` 를 부른다 (모드 호출 중이면 None). 끝나면 돌려놓고 선언·구독 표를 다시 읽는다
fn with_runner<R>(srv: &mut Server, f: impl FnOnce(&mut Runner, usize) -> R) -> Option<R> {
    let v = srv.v5.as_mut()?;
    if v.busy || v.plugins.is_none() {
        return None;
    }
    let mut r = v.runner.take()?;
    v.busy = true;
    let ptr = srv as *mut Server as usize;
    let out = f(&mut r, ptr);
    let d = decls(&r);
    if let Some(v) = srv.v5.as_mut() {
        v.runner = Some(r);
        v.busy = false;
        if let Some(st) = v.plugins.as_mut() {
            st.decls = d;
        }
    }
    crate::v5::event::refresh(srv);
    crate::v5::event::drain(srv);
    svc_sync(srv);
    Some(out)
}

fn find(r: &Runner, name: &str) -> Option<usize> {
    let n = name.trim().to_ascii_lowercase();
    let stem = |m: &SrvMod| m.file.strip_suffix(".wasm").unwrap_or(&m.file).to_ascii_lowercase();
    r.mods.iter().position(|m| m.plugin.is_some() && (m.manifest.id == n || stem(m) == n))
}

/// 이 플러그인에 꼭 기대는 살아 있는 플러그인들 (사슬, 끄는 순서 = 기대는 쪽 먼저).
/// ---- isplug2 ---- `uses` 로 쓰는 서비스를 끄는 플러그인들만 내놓고 있었으면 (다른 제공자가 없으면) 그 쪽도
fn dependents(r: &Runner, mi: usize) -> Vec<usize> {
    let mut gone: Vec<usize> = vec![mi];
    let mut out: Vec<usize> = Vec::new();
    loop {
        let gone_ids: Vec<&str> = gone.iter().map(|&k| r.mods[k].manifest.id.as_str()).collect();
        let next = r.mods.iter().enumerate().find(|(k, m)| {
            if gone.contains(k) || !m.alive() {
                return false;
            }
            let Some(p) = m.plugin.as_ref() else { return false };
            p.meta.depend.keys().any(|d| gone_ids.contains(&d.as_str()))
                || p.meta.uses.iter().any(|u| {
                    !r.mods.iter().enumerate().any(|(j, q)| !gone.contains(&j) && j != *k && q.alive() && q.plugin.as_ref().is_some_and(|x| x.meta.provides.contains(u)))
                })
        });
        match next {
            Some((k, _)) => {
                gone.push(k);
                out.push(k);
            }
            None => break,
        }
    }
    out.reverse();
    out
}

/// `/plugin disable` (기대는 플러그인도 같이)
pub fn disable(srv: &mut Server, name: &str) -> Result<String, String> {
    with_runner(srv, |r, ptr| {
        let mi = find(r, name).ok_or_else(|| format!("플러그인 `{name}` 이 없다"))?;
        if !r.mods[mi].alive() {
            return Err(format!("`{}` 는 이미 꺼져 있다", r.mods[mi].manifest.id));
        }
        let deps = dependents(r, mi);
        let id = r.mods[mi].manifest.id.clone();
        for &k in deps.iter().rev() {
            r.disable_plugin(ptr, k, &format!("기대는 `{id}` 를 끔"));
        }
        r.disable_plugin(ptr, mi, "/plugin disable");
        let extra = if deps.is_empty() { String::new() } else { format!(" (함께 끔: {})", deps.iter().map(|&k| r.mods[k].manifest.id.clone()).collect::<Vec<_>>().join(", ")) };
        Ok(format!("`{id}` 를 껐다{extra}"))
    })
    .unwrap_or_else(|| Err("지금은 할 수 없다 (플러그인 없음 또는 모드 호출 중)".into()))
}

/// 파일을 다시 읽어 같은 자리에 올린다 (켜져 있으면 먼저 끈다)
fn reload_at(r: &mut Runner, ptr: usize, mi: usize, dir: &Path, world_dir: &Path, why: &str) -> Result<String, String> {
    let old_id = r.mods[mi].manifest.id.clone();
    let path = r.mods[mi].plugin.as_ref().map(|p| p.path.clone()).ok_or("플러그인이 아니다")?;
    r.disable_plugin(ptr, mi, why);
    let p = prepare(&path).map_err(|e| {
        r.mods[mi].dead = Some(format!("다시 읽기 실패: {e}"));
        format!("`{old_id}` 다시 읽기 실패: {e}")
    })?;
    if p.manifest.id != old_id {
        r.mods[mi].dead = Some(format!("파일의 id 가 `{}` 로 바뀜", p.manifest.id));
        return Err(format!("파일의 id 가 `{old_id}` → `{}` 로 바뀌었다 — /plugin load 로 새로 올릴 것", p.manifest.id));
    }
    let ver = p.manifest.version.clone();
    match load_one(r, p, dir, world_dir) {
        Ok(m) => {
            r.replace(mi, m);
            Ok(format!("`{old_id}` {ver} 를 다시 올렸다"))
        }
        Err(e) => {
            r.mods[mi].dead = Some(e.clone());
            Err(format!("`{old_id}` 올리기 실패: {e}"))
        }
    }
}

fn dirs(srv: &Server) -> Option<(PathBuf, PathBuf)> {
    srv.v5.as_ref()?.plugins.as_ref().map(|s| (s.dir.clone(), s.world_dir.clone()))
}

/// `/plugin reload <이름>` — 끄고(mc_plugin_disable) 파일을 다시 읽어 켠다. 서버는 계속
pub fn reload(srv: &mut Server, name: &str) -> Result<String, String> {
    let (dir, wd) = dirs(srv).ok_or("플러그인 폴더가 없다")?;
    with_runner(srv, |r, ptr| {
        let mi = find(r, name).ok_or_else(|| format!("플러그인 `{name}` 이 없다"))?;
        reload_at(r, ptr, mi, &dir, &wd, "다시 불러오기")
    })
    .unwrap_or_else(|| Err("지금은 할 수 없다 (모드 호출 중)".into()))
}

/// `/plugin enable <이름>` — 꺼진 플러그인을 파일에서 다시 켠다
pub fn enable(srv: &mut Server, name: &str) -> Result<String, String> {
    let (dir, wd) = dirs(srv).ok_or("플러그인 폴더가 없다")?;
    with_runner(srv, |r, ptr| {
        let mi = find(r, name).ok_or_else(|| format!("플러그인 `{name}` 이 없다 (새 파일은 /plugin load)"))?;
        if r.mods[mi].alive() {
            return Err(format!("`{}` 는 이미 켜져 있다", r.mods[mi].manifest.id));
        }
        reload_at(r, ptr, mi, &dir, &wd, "켜기")
    })
    .unwrap_or_else(|| Err("지금은 할 수 없다 (모드 호출 중)".into()))
}

/// `/plugin load <파일>` — 폴더에 새로 넣은 파일을 올린다
pub fn load_new(srv: &mut Server, file: &str) -> Result<String, String> {
    let (dir, wd) = dirs(srv).ok_or("플러그인 폴더가 없다")?;
    let file = if file.ends_with(".wasm") { file.to_string() } else { format!("{file}.wasm") };
    if file.contains(['/', '\\', '\0']) || file.starts_with('.') {
        return Err("파일 이름 하나만 (경로 금지)".into());
    }
    with_runner(srv, |r, _| {
        let p = prepare(&dir.join(&file)).map_err(|e| format!("{file}: {e}"))?;
        if r.mods.iter().any(|m| m.manifest.id == p.manifest.id) {
            return Err(format!("id `{}` 는 이미 있다 — /plugin reload·enable", p.manifest.id));
        }
        let (id, ver) = (p.manifest.id.clone(), p.manifest.version.clone());
        let m = load_one(r, p, &dir, &wd)?;
        r.mods.push(m);
        Ok(format!("`{id}` {ver} 를 올렸다"))
    })
    .unwrap_or_else(|| Err("지금은 할 수 없다 (모드 호출 중)".into()))
}

/// `/plugin reloadperms`
pub fn reload_perms(srv: &mut Server) -> Result<String, String> {
    let st = srv.v5.as_mut().and_then(|v| v.plugins.as_mut()).ok_or("플러그인 폴더가 없다")?;
    match perms::PermFile::load(&st.dir) {
        Ok(p) => {
            st.perms = p;
            st.perm_err = None;
            Ok(format!("{} 를 다시 읽었다 (플레이어 {} · 묶음 {})", perms::FILE, st.perms.players.len(), st.perms.groups.len()))
        }
        Err(e) => {
            st.perm_err = Some(e.clone());
            Err(format!("{e} — 예전 설정 그대로"))
        }
    }
}

// ------------------------------------------------------------------ 스케줄러

/// 서버 틱마다 (모드 mc_server_tick 뒤): 때가 된 작업을 그 플러그인에 TASK 사건으로
pub fn tick(srv: &mut Server) {
    svc_sync(srv);
    let due = match srv.v5.as_mut() {
        Some(v) if !v.busy && v.plugins.is_some() => match v.runner.as_mut() {
            Some(r) => r.due_tasks(),
            None => return,
        },
        _ => return,
    };
    for (mi, id, tag) in due {
        let mut ev = crate::v5::event::Event::new(crate::v5::event::kind::TASK, crate::v5::event::POST, vec![id as f64, tag as f64]);
        ev.target = Some(mi);
        crate::v5::event::fire(srv, ev);
    }
}

// ------------------------------------------------------------------ ---- isplug2 ---- 서비스 바뀜 알리기

/// 사건 SERVICE 상태
pub mod svc_state {
    pub const DOWN: i32 = 0;
    pub const UP: i32 = 1;
    pub const CHANGED: i32 = 2;
}

/// 서비스 표가 지난번과 다르면 그 서비스를 `uses`·`softuses` 에 적은 살아 있는 플러그인에게 SERVICE 사건 (대상 하나씩).
/// 서버 틱마다(스케줄러 앞)·/plugin 명령 뒤에 부른다
pub fn svc_sync(srv: &mut Server) {
    let (now, users) = match srv.v5.as_ref() {
        Some(v) if !v.busy && v.plugins.is_some() => match v.runner.as_ref() {
            Some(r) => {
                let now = svc::snapshot(r);
                let users: Vec<(usize, String, Vec<String>)> = r
                    .mods
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| m.alive())
                    .filter_map(|(k, m)| m.plugin.as_ref().map(|p| (k, m.manifest.id.clone(), p.meta.uses.iter().chain(p.meta.softuses.iter()).cloned().collect())))
                    .collect();
                (now, users)
            }
            None => return,
        },
        _ => return,
    };
    let Some(st) = srv.v5.as_mut().and_then(|v| v.plugins.as_mut()) else { return };
    if st.svc_seen == now {
        return;
    }
    let old = std::mem::replace(&mut st.svc_seen, now.clone());
    let mut changes: Vec<(String, i32)> = Vec::new();
    for (n, was) in &old {
        match now.get(n) {
            None => changes.push((n.clone(), svc_state::DOWN)),
            Some(x) if x != was => changes.push((n.clone(), svc_state::CHANGED)),
            _ => {}
        }
    }
    for n in now.keys().filter(|n| !old.contains_key(*n)) {
        changes.push((n.clone(), svc_state::UP));
    }
    for (name, state) in changes {
        let provider = now.get(&name).or_else(|| old.get(&name)).map(|x| x.0.clone()).unwrap_or_default();
        eprintln!("[isrv] 플러그인 서비스 `{name}` {} ({provider})", ["사라짐", "생김", "바뀜"][state as usize]);
        for (mi, id, uses) in &users {
            if *id != provider && uses.contains(&name) {
                let mut ev = crate::v5::event::Event::new(crate::v5::event::kind::SERVICE, crate::v5::event::POST, vec![state as f64]).with_data(name.clone());
                ev.target = Some(*mi);
                crate::v5::event::fire(srv, ev);
            }
        }
    }
}

// ------------------------------------------------------------------ 내장 명령·콘솔

thread_local! {
    /// 콘솔이 보낸 플러그인 명령의 답 (`mc_plugin.reply` — 보낸이 eid -1)
    static CONSOLE: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn console_push(s: String) {
    CONSOLE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() < 256 {
            c.push(s);
        }
    });
}

/// 답 한 줄 (색 이름은 정품 ChatFormatting 이름)
type Line = (String, &'static str);

fn list_lines(srv: &Server) -> Vec<Line> {
    let Some(v) = srv.v5.as_ref() else { return Vec::new() };
    let mut names = Vec::new();
    if let Some(r) = v.runner.as_ref() {
        for m in r.mods.iter().filter(|m| m.plugin.is_some()) {
            names.push((m.manifest.id.clone(), m.alive()));
        }
    }
    let mut out = vec![(format!("플러그인 ({}): {}", names.len(), names.iter().map(|(n, a)| if *a { n.clone() } else { format!("{n}(꺼짐)") }).collect::<Vec<_>>().join(", ")), "green")];
    if let Some(st) = v.plugins.as_ref() {
        for (f, e) in &st.failed {
            out.push((format!("못 올림 {f}: {e}"), "red"));
        }
    }
    out
}

fn info_lines(srv: &Server, name: &str) -> Vec<Line> {
    let Some(r) = srv.v5.as_ref().and_then(|v| v.runner.as_ref()) else { return vec![("플러그인 없음".into(), "red")] };
    let Some(mi) = find(r, name) else { return vec![(format!("플러그인 `{name}` 이 없다"), "red")] };
    let m = &r.mods[mi];
    let p = m.plugin.as_ref().unwrap();
    let mut out: Vec<Line> = vec![(format!("{} {} ({})", m.manifest.name, m.manifest.version, m.manifest.id), "gold")];
    if !p.meta.description.is_empty() {
        out.push((p.meta.description.clone(), "white"));
    }
    if !p.meta.authors.is_empty() {
        out.push((format!("만든 이: {}", p.meta.authors.join(", ")), "gray"));
    }
    if !p.meta.depend.is_empty() || !p.meta.softdepend.is_empty() {
        out.push((format!("의존: {} · 부드러운 의존: {}", p.meta.depend.keys().cloned().collect::<Vec<_>>().join(", "), p.meta.softdepend.join(", ")), "gray"));
    }
    match &m.dead {
        Some(why) => out.push((format!("상태: 꺼짐 — {why}"), "red")),
        None => out.push((format!("상태: 켜짐 · 구독 {} · 작업 {}", r.sub_count(mi), r.plugin_state(mi).map(|s| s.tasks.len()).unwrap_or(0)), "green")),
    }
    let cmds = srv.v5.as_ref().map(|v| v.v6.cmds.iter().filter(|c| c.mi == mi).cloned().collect::<Vec<_>>()).unwrap_or_default();
    for c in cmds {
        let meta = r.plugin_state(mi).and_then(|s| s.cmds.get(&c.local));
        let desc = meta.map(|x| x.description.clone()).unwrap_or_default();
        out.push((format!("/{} — {desc}", c.name), "yellow"));
    }
    for (n, d, desc) in &p.meta.perms {
        out.push((format!("권한 {n} (기본 {}) {desc}", d.name()), "gray"));
    }
    // ---- isplug2 ---- 서비스
    if !p.meta.provides.is_empty() {
        let open = m.plugin_services();
        out.push((format!("서비스 내놓음: {}", p.meta.provides.iter().map(|n| match open.iter().find(|(x, _)| x == n) { Some((_, pr)) => format!("{n}(열림, 우선 {pr})"), None => format!("{n}(닫힘)") }).collect::<Vec<_>>().join(", ")), "aqua"));
    }
    if !p.meta.uses.is_empty() || !p.meta.softuses.is_empty() {
        out.push((format!("서비스 씀: {} · 있으면: {}", p.meta.uses.join(", "), p.meta.softuses.join(", ")), "aqua"));
    }
    out
}

/// ---- isplug2 ---- `/plugin services` — 서비스마다 고른 제공자 (그 밖 제공자는 괄호)
fn services_lines(srv: &Server) -> Vec<Line> {
    let Some(r) = srv.v5.as_ref().and_then(|v| v.runner.as_ref()) else { return vec![("플러그인 없음".into(), "red")] };
    let best = svc::snapshot(r);
    if best.is_empty() {
        return vec![("열린 서비스가 없다".into(), "gray")];
    }
    let mut out: Vec<Line> = vec![(format!("서비스 ({})", best.len()), "green")];
    for (n, (id, _)) in &best {
        let others: Vec<String> = r.mods.iter().filter(|m| m.alive() && m.manifest.id != *id && m.plugin_services().iter().any(|(x, _)| x == n)).map(|m| m.manifest.id.clone()).collect();
        let users: Vec<String> = r.mods.iter().filter(|m| m.alive() && m.plugin.as_ref().is_some_and(|p| p.meta.uses.contains(n) || p.meta.softuses.contains(n))).map(|m| m.manifest.id.clone()).collect();
        let o = if others.is_empty() { String::new() } else { format!(" ({})", others.join(", ")) };
        out.push((format!("{n} ← {id}{o} · 쓰는 쪽: {}", if users.is_empty() { "-".into() } else { users.join(", ") }), "aqua"));
    }
    out
}

/// ---- isver ---- `/version` 권한: 플러그인 폴더가 없는 서버는 권한 표가 없으니 모두 허용 (기본값이 True)
fn version_allowed(srv: &Server, sender: Option<usize>) -> bool {
    match srv.v5.as_ref().and_then(|v| v.plugins.as_ref()) {
        Some(_) => has_perm(srv, sender, NODE_VERSION),
        None => true,
    }
}

/// ---- isver ---- 서버 소프트웨어 줄: `Umbra <크레이트 버전> (빌드 <sha>) · 마인크래프트 <버전> (프로토콜 N)`
fn server_version_line() -> String {
    let build = match option_env!("UMBRA_BUILD") {
        Some(b) if !b.is_empty() => b,
        _ => "알 수 없음",
    };
    let v = crate::ver::current();
    format!("Umbra {} (빌드 {build}) · 마인크래프트 {} (프로토콜 {})", env!("CARGO_PKG_VERSION"), v.name(), v.protocol())
}

/// ---- isver ---- `/version [플러그인]` — 이름 하나를 못 찾으면 버킷처럼 안내
fn version_lines(srv: &Server, arg: Option<&str>) -> Vec<Line> {
    let r = srv.v5.as_ref().and_then(|v| v.runner.as_ref());
    let Some(name) = arg.filter(|a| !a.is_empty()) else {
        let (pl, md) = r.map(|r| (r.mods.iter().filter(|m| m.plugin.is_some()).count(), r.mods.iter().filter(|m| m.plugin.is_none()).count())).unwrap_or((0, 0));
        return vec![(server_version_line(), "gold"), (format!("플러그인 {pl}개 · 모드 {md}개"), "gray")];
    };
    let low = name.to_ascii_lowercase();
    let found = r.and_then(|r| {
        find(r, name).or_else(|| r.mods.iter().position(|m| m.plugin.is_some() && (m.manifest.id.starts_with(&low) || m.manifest.name.to_ascii_lowercase() == low)))
    });
    let (Some(r), Some(mi)) = (r, found) else {
        return vec![(format!("이 서버에는 `{name}` 이라는 플러그인이 없다. /plugins 로 목록을 볼 수 있다"), "red")];
    };
    let m = &r.mods[mi];
    let p = m.plugin.as_ref().unwrap();
    let mut out: Vec<Line> = vec![(format!("{} 버전 {} ({})", m.manifest.name, m.manifest.version, m.manifest.id), "gold")];
    if !p.meta.description.is_empty() {
        out.push((p.meta.description.clone(), "white"));
    }
    if !p.meta.authors.is_empty() {
        out.push((format!("만든 이: {}", p.meta.authors.join(", ")), "gray"));
    }
    if !p.meta.provides.is_empty() {
        out.push((format!("제공 서비스: {}", p.meta.provides.join(", ")), "aqua"));
    }
    if !p.meta.uses.is_empty() || !p.meta.softuses.is_empty() {
        out.push((format!("사용 서비스: {} · 있으면: {}", p.meta.uses.join(", "), p.meta.softuses.join(", ")), "aqua"));
    }
    if let Some(why) = &m.dead {
        out.push((format!("상태: 꺼짐 — {why}"), "red"));
    }
    out
}

/// `/plugins` · `/plugin …` 를 처리해 답 줄을 준다. 이 서버에 플러그인 폴더가 없거나 다른 명령이면 None
fn run_builtin(srv: &mut Server, sender: Option<usize>, line: &str) -> Option<Vec<Line>> {
    let line = line.trim().trim_start_matches('/');
    let mut it = line.split_whitespace();
    let name = it.next()?.to_ascii_lowercase();
    let args: Vec<&str> = it.collect();
    // ---- isver ---- /version · /ver · /about (플러그인 폴더가 없는 서버도 됨)
    if VERSION_NAMES.contains(&name.as_str()) {
        if !version_allowed(srv, sender) {
            return Some(vec![("이 명령을 쓸 권한이 없다".to_string(), "red")]);
        }
        let rest = args.join(" ");
        return Some(version_lines(srv, Some(rest.as_str())));
    }
    srv.v5.as_ref()?.plugins.as_ref()?;
    let sub = match name.as_str() {
        "plugins" | "pl" => "list".to_string(),
        "plugin" => args.first().map(|s| s.to_ascii_lowercase()).unwrap_or_else(|| "list".into()),
        _ => return None,
    };
    let denied = || vec![("이 명령을 쓸 권한이 없다".to_string(), "red")];
    if sub == "list" {
        return Some(if has_perm(srv, sender, NODE_LIST) { list_lines(srv) } else { denied() });
    }
    if !has_perm(srv, sender, NODE_ADMIN) {
        return Some(denied());
    }
    let arg = if name == "plugin" { args.get(1).copied() } else { None };
    let res = match (sub.as_str(), arg) {
        ("info", Some(a)) => return Some(info_lines(srv, a)),
        ("services", _) => return Some(services_lines(srv)),
        ("reload", Some(a)) => reload(srv, a),
        ("enable", Some(a)) => enable(srv, a),
        ("disable", Some(a)) => disable(srv, a),
        ("load", Some(a)) => load_new(srv, a),
        ("reloadperms", _) => reload_perms(srv),
        _ => Err("사용: /plugin <list|info|reload|enable|disable|load> <이름> · /plugin reloadperms · /plugin services".into()),
    };
    Some(vec![match res {
        Ok(s) => (s, "green"),
        Err(e) => (e, "red"),
    }])
}

/// 플레이어가 친 명령 (COMMAND PRE 뒤). 처리했으면 true
pub fn builtin(srv: &mut Server, i: Option<usize>, line: &str) -> bool {
    let Some(lines) = run_builtin(srv, i, line) else { return false };
    if let Some(i) = i {
        for (t, c) in lines {
            if i < srv.players.len() {
                crate::cmd::send_json(srv, i, &serde_json::json!({ "text": t, "color": c }).to_string());
            }
        }
    }
    true
}

/// 콘솔 줄: 내장 명령 → 플러그인 명령(보낸이 eid -1). 처리했으면 답 줄 (평문), 아니면 None (정품 명령으로)
pub fn console(srv: &mut Server, line: &str) -> Option<Vec<String>> {
    if let Some(l) = run_builtin(srv, None, line) {
        return Some(l.into_iter().map(|(t, _)| t).collect());
    }
    let line = line.trim().trim_start_matches('/');
    let name = line.split_whitespace().next()?.to_ascii_lowercase();
    let c = srv.v5.as_ref()?.v6.cmds.iter().find(|c| c.plugin && c.name == name).cloned()?;
    let args = line.split_once(' ').map(|(_, r)| r.trim()).unwrap_or("").to_string();
    CONSOLE.with(|b| b.borrow_mut().clear());
    let mut ev = crate::v5::event::Event::new(crate::v5::event::kind::CMD_RUN, crate::v5::event::POST, vec![-1.0, c.local as f64]).with_data(args);
    ev.target = Some(c.mi);
    crate::v5::event::fire(srv, ev);
    Some(CONSOLE.with(|b| std::mem::take(&mut *b.borrow_mut())))
}

/// ---- isplug2 ---- 서버 콘솔 한 줄 전부: COMMAND PRE(보낸이 eid -1, 플러그인 구독자만 — 막으면 아무것도 안 함) →
/// 내장·플러그인 명령([`console`]) → 아니면 정품 명령 → COMMAND POST. 답 줄 (정품 줄은 cmd_tr 형식 그대로)
pub fn console_line(srv: &mut Server, line: &str) -> Vec<String> {
    use crate::v5::event::{self, kind, Event};
    let bare = line.trim().trim_start_matches('/').to_string();
    if event::wants(srv, kind::COMMAND, event::PRE) {
        let mut ev = Event::pre(kind::COMMAND, vec![-1.0]).with_data(bare.clone());
        ev.plugins_only = true;
        let (stop, _) = event::pre(srv, ev);
        if stop {
            eprintln!("[isrv] 콘솔 명령을 플러그인이 막음: {bare}");
            return Vec::new();
        }
    }
    let out = match console(srv, &bare) {
        Some(o) => o,
        None => crate::cmd::run(srv, None, line),
    };
    if event::wants(srv, kind::COMMAND, event::POST) {
        let mut ev = Event::post(kind::COMMAND, vec![-1.0]).with_data(bare);
        ev.plugins_only = true;
        event::fire(srv, ev);
    }
    out
}

/// 탭 완성 (C14). 다 정했으면 true (뒤 모드 명령 완성 안 함)
pub fn complete(srv: &mut Server, i: usize, rest: &str, list: &mut Vec<String>) -> bool {
    let parts: Vec<&str> = rest.split(' ').collect();
    // ---- isver ---- /version 이름·플러그인 이름 (플러그인 폴더가 없어도 이름은 완성)
    let low0 = parts[0].to_ascii_lowercase();
    if parts.len() == 1 && version_allowed(srv, Some(i)) {
        for n in VERSION_NAMES {
            if n.starts_with(&low0) && !list.iter().any(|x| x == &format!("/{n}")) {
                list.push(format!("/{n}"));
            }
        }
        list.sort();
    }
    if parts.len() == 2 && VERSION_NAMES.contains(&low0.as_str()) {
        let part = parts[1].to_ascii_lowercase();
        *list = match srv.v5.as_ref().and_then(|v| v.runner.as_ref()) {
            Some(r) if version_allowed(srv, Some(i)) => r.mods.iter().filter(|m| m.plugin.is_some() && m.manifest.id.starts_with(&part)).map(|m| m.manifest.id.clone()).collect(),
            _ => Vec::new(),
        };
        return true;
    }
    let Some(v) = srv.v5.as_ref() else { return false };
    if v.plugins.is_none() {
        return false;
    }
    match parts.as_slice() {
        [first] => {
            let low = first.to_ascii_lowercase();
            for n in ["plugins", "plugin"] {
                if n.starts_with(&low) && !list.iter().any(|x| x == &format!("/{n}")) {
                    list.push(format!("/{n}"));
                }
            }
            list.sort();
            false
        }
        [cmd, sub] if cmd.eq_ignore_ascii_case("plugin") => {
            *list = if has_perm(srv, Some(i), NODE_ADMIN) {
                ["list", "info", "reload", "enable", "disable", "load", "reloadperms", "services"].iter().filter(|s| s.starts_with(&sub.to_ascii_lowercase())).map(|s| s.to_string()).collect()
            } else {
                Vec::new()
            };
            true
        }
        [cmd, sub, part] if cmd.eq_ignore_ascii_case("plugin") && ["info", "reload", "enable", "disable"].contains(&sub.to_ascii_lowercase().as_str()) => {
            *list = match v.runner.as_ref() {
                Some(r) if has_perm(srv, Some(i), NODE_ADMIN) => r.mods.iter().filter(|m| m.plugin.is_some() && m.manifest.id.starts_with(&part.to_ascii_lowercase())).map(|m| m.manifest.id.clone()).collect(),
                _ => Vec::new(),
            };
            true
        }
        [cmd, ..] if cmd.eq_ignore_ascii_case("plugin") || cmd.eq_ignore_ascii_case("plugins") => {
            list.clear();
            true
        }
        _ => false,
    }
}
