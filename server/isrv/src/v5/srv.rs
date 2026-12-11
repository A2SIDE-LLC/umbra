//! isrv 쪽 v5 연결: 세계 열 때 모드 올리기·번호표, 접속 절차(gesshoku:reg / gesshoku:modfetch), 틱 (mods-v5.md §2·§3·§6).
//!
//! 접속 순서:
//! 1. `join` 직후 (S01·브랜드 다음, 청크보다 먼저) S3F `REGISTER gesshoku:reg\0gesshoku:modfetch` + `gesshoku:reg` Hello.
//!    이 플레이어는 [`PlayerV5::holds_chunks`] 동안 청크를 받지 않는다.
//! 2. 月蝕 클라는 C17 `REGISTER gesshoku:reg…` 로 답한다. [`Cfg::register_ticks`] 안에 안 오면 바닐라 클라로 보고
//!    `v5.vanilla_clients = refuse`(기본) 면 끊는다 — 「이 서버는 月蝕 클라가 필요합니다」.
//! 3. 클라가 모드를 갖추면(필요하면 modfetch 로 받고) Ready(모드별 등록 해시). 서버가 다시 대조해 다르면 끊고, 같으면 청크 시작.
//!
//! v5 모드가 없는(클라에 보일 모드가 0) 서버는 이 절차 자체를 안 한다 — 바닐라 클라·옛 클라 그대로.

use super::table::Table;
use super::wire;
use crate::proto::Out;
use crate::server::Server;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

pub const MSG_NEED_CLIENT: &str = "이 서버는 月蝕 클라가 필요합니다";
pub const MSG_MISMATCH: &str = "모드 판이 서버와 다릅니다";
pub const MSG_REFUSED: &str = "모드 받기를 거절했습니다";
pub const MSG_TIMEOUT: &str = "모드 확인이 시간 안에 끝나지 않았습니다";

/// 기본: REGISTER 기다림 10초, 준비(모드 받기·사람이 고르기 포함) 5분
pub const REGISTER_TICKS: u64 = 200;
pub const READY_TICKS: u64 = 6000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum St {
    /// v5 절차 없음 (v5 모드가 없는 서버)
    #[default]
    Off,
    /// Hello 를 보냈고 Ready 를 기다림 (청크 안 보냄)
    Waiting,
    Ready,
}

#[derive(Clone, Debug, Default)]
pub struct PlayerV5 {
    pub st: St,
    /// Hello 를 보낸 틱
    pub since: u64,
    /// 클라가 REGISTER gesshoku:reg 를 보냈다 (月蝕 클라)
    pub registered: bool,
}

impl PlayerV5 {
    #[inline]
    pub fn holds_chunks(&self) -> bool {
        self.st == St::Waiting
    }
}

/// 바닐라 클라 처리 (`v5.vanilla_clients`)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vanilla {
    Refuse,
    /// 블록마다 대체 블록으로 보내기 — 1단계는 자리만 (refuse 처럼 동작)
    Fallback,
}

#[derive(Clone, Debug)]
pub struct Cfg {
    pub vanilla: Vanilla,
    pub register_ticks: u64,
    pub ready_ticks: u64,
    pub budget_ms: f64,
}

impl Cfg {
    pub fn from_props(p: &crate::props::Props) -> Cfg {
        let vanilla = match p.str("v5.vanilla_clients").map(str::trim) {
            Some("fallback") => Vanilla::Fallback,
            Some("refuse") | None | Some("") => Vanilla::Refuse,
            Some(o) => {
                eprintln!("[isrv] v5.vanilla_clients = {o} 를 모른다 — refuse");
                Vanilla::Refuse
            }
        };
        let budget_ms = p.str("v5.tick_budget_ms").and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| *v > 0.0).unwrap_or(2.0);
        Cfg { vanilla, register_ticks: REGISTER_TICKS, ready_ticks: READY_TICKS, budget_ms }
    }
}

pub struct V5 {
    #[cfg(feature = "mods")]
    pub runner: Option<super::run::Runner>,
    pub table: Table,
    pub cfg: Cfg,
    /// 접속 때 보낼 Hello (세계를 열 때 한 번 만든다)
    pub hello: Vec<u8>,
    /// 클라가 맞춰야 하는 (모드 id, 등록 해시)
    pub expect: Vec<(String, [u8; 32])>,
    /// modfetch 로 보낼 수 있는 파일 (sha256 → wasm)
    pub files: HashMap<[u8; 32], Arc<Vec<u8>>>,
    /// 2단계: 이 세계의 v5 블록 (번호 → 정의, 빠진 모드는 자리표시). 서버 스레드에 [`super::block::install`] 한다
    pub blocks: Arc<super::block::BlockSet>,
    /// 3단계: 블록 번호 → (실행기 모드 순번, 그 모드 안 등록 순번) — 훅을 부를 모드
    pub owner: HashMap<u16, (usize, i32)>,
    /// 3단계: 훅 안에서 깨운 훅 (v5/logic.rs)
    pub pending: std::collections::VecDeque<super::logic::Call>,
    /// 3단계: 지금 훅이 도는 중 (실행기를 떼어 둠)
    pub busy: bool,
    // ---- mods v5 5단계 ---- 이 세계의 모드 엔티티 (번호 → 정의). 서버 스레드에 [`super::ent::install`]
    pub ents: Arc<super::ent::EntSet>,
    /// ---- mods v5 4단계 ---- 이 세계의 v5 아이템 (번호 → 정의, 빠진 모드는 자리표시) + 해석한 조합법·화로. 서버 스레드에 [`super::item::install`]
    pub items: Arc<super::item::ItemSet>,
    /// ---- mods v5 4단계 ---- 아이템 번호 → (실행기 모드 순번, 그 모드 안 등록 순번) — 아이템 훅을 부를 모드
    pub item_owner: HashMap<u16, (usize, i32)>,
    /// ---- mods v6 서버 ---- 이벤트 버스 (구독 표·줄·모드 명령·mc_net 셈) — v5/event.rs
    pub v6: super::event::Bus,
    // ---- ctab ---- 크리에이티브 탭 표 (gesshoku:content TabDefs 메시지들, v5/ctab.rs). 접속 확인 직후 보낸다
    pub tabs: Vec<Vec<u8>>,
    /// ---- isplug ---- 서버 플러그인 (플러그인 폴더를 준 서버만 — src/plugin). 실행기는 위 `runner` 를 같이 쓴다
    #[cfg(feature = "mods")]
    pub plugins: Option<crate::plugin::State>,
}

impl V5 {
    /// 접속 절차가 필요한가 (클라에 보일 v5 모드가 있다)
    pub fn handshake(&self) -> bool {
        !self.expect.is_empty()
    }
    /// 청크의 256..4095 번 칸을 지우지 않고 지킬까 (번호표가 있는 세계)
    pub fn keep_ids(&self) -> bool {
        !self.table.is_empty()
    }
}

/// 세계를 열 때. 번호표를 읽고(없으면 빈 표), 모드 폴더가 있으면 v5 모드를 올려 번호를 붙이고 level.dat 에 적는다.
/// v5 모드도 번호표도 없으면 None (서버 동작 그대로)
pub fn open(mods_dir: Option<&Path>, world_dir: &Path, level_data: &mut crate::nbt::Compound, props: &crate::props::Props) -> Option<V5> {
    open_with(mods_dir, None, world_dir, level_data, props)
}

/// ---- isplug ---- 모드 폴더 + 서버 플러그인 폴더 (`plugins/`). 플러그인 폴더를 주면 플러그인이 0 개여도 실행기를 둔다
/// (`/plugin enable` 로 나중에 올릴 수 있게). 플러그인은 클라에 안 보낸다 — 접속 절차·modfetch 에 안 들어간다
pub fn open_with(mods_dir: Option<&Path>, plugins_dir: Option<&Path>, world_dir: &Path, level_data: &mut crate::nbt::Compound, props: &crate::props::Props) -> Option<V5> {
    let mut table = Table::from_level(level_data);
    let cfg = Cfg::from_props(props);
    #[cfg(feature = "mods")]
    #[allow(unused_mut)]
    let mut runner = match (mods_dir, plugins_dir) {
        (Some(d), _) => Some(super::run::Runner::open(d, world_dir, cfg.budget_ms)),
        (None, Some(_)) => Some(super::run::Runner::empty(None, cfg.budget_ms)),
        (None, None) => None,
    };
    // `v5.content = off`: 콘텐츠 모드(블록·아이템·엔티티·조합법·탭을 등록한 모드)와 그것을 requires 하는 모드를 이 세계에서 올리지 않는다 (관리자 선택).
    // 세계 번호표는 그대로 두므로 저장된 모드 블록은 「없는 블록」 자리표시로 남는다. ---- content1165 ---- 1.16.5 도 콘텐츠 모드를 옮기므로
    // 싱글 1.16.5 가 이것을 켜던 것(v1165fix)과 전용 1.16.5 서버 경고는 걷어냈다
    let content_off = props.str("v5.content").map(str::trim) == Some("off");
    #[cfg(feature = "mods")]
    if let Some(r) = runner.as_mut() {
        if content_off {
            let off = r.drop_content();
            if !off.is_empty() {
                eprintln!("[isrv] v5 콘텐츠 모드 {} 개 끔 (v5.content = off): {}", off.len(), off.join(", "));
            }
        }
    }
    #[cfg(not(feature = "mods"))]
    let _ = content_off;
    #[cfg(feature = "mods")]
    let plugins = match (plugins_dir, runner.as_mut()) {
        (Some(d), Some(r)) => Some(crate::plugin::load_all(r, d, world_dir)),
        _ => None,
    };
    #[cfg(not(feature = "mods"))]
    let _ = plugins_dir;
    #[cfg(feature = "mods")]
    #[allow(unused_mut)]
    let mut runner = runner.filter(|r| !r.mods.is_empty() || plugins.is_some());
    // ---- mods v6 정책 ---- 서버 주인이 정한 모드별 틱 예산 (`v6.tick_budget_ms.<id>`, 기본은 v5.tick_budget_ms 그대로)
    #[cfg(feature = "mods")]
    if let Some(r) = runner.as_mut() {
        for (id, ms) in crate::v6::budget_overrides(props) {
            if r.set_budget(&id, ms) {
                eprintln!("[isrv] v6 모드 `{id}` 틱 예산 {ms} ms");
            } else {
                eprintln!("[isrv] v6.tick_budget_ms.{id}: 그런 서버 모드가 없다 — 무시");
            }
        }
    }
    #[cfg(not(feature = "mods"))]
    let _ = (mods_dir, world_dir);
    let mut expect = Vec::new();
    let mut files = HashMap::new();
    let mut mods_lines = Vec::new();
    #[cfg(feature = "mods")]
    if let Some(r) = &runner {
        let regs: Vec<_> = r.mods.iter().map(|m| (&m.reg, &m.manifest.id_hint)).collect();
        // 한 이름의 문제(종류 충돌·번호 모자람)는 그 이름에서 끝난다 — 나머지는 계속 번호를 받는다 (table.rs assign)
        let asg = table.assign(regs);
        for l in &asg.stashed {
            eprintln!("[isrv] v5 종류가 바뀐 이름: {l}");
        }
        for e in &asg.errors {
            eprintln!("[isrv] v5 번호 못 붙임 (이 이름만): {e}");
        }
        if !asg.fresh.is_empty() {
            eprintln!("[isrv] v5 새 번호 {} 개: {}", asg.fresh.len(), asg.fresh.iter().map(|n| format!("{n}={}", table.map[n])).collect::<Vec<_>>().join(", "));
        }
        for m in r.mods.iter().filter(|m| m.manifest.side.on_client()) {
            expect.push((m.manifest.id.clone(), m.reg.hash()));
            files.insert(m.sha256, m.wasm.clone());
            mods_lines.push(wire::ModLine {
                id: m.manifest.id.clone(),
                version: m.manifest.version.clone(),
                sha256: m.sha256,
                reg_hash: m.reg.hash(),
                signed: m.sig_json.is_some(),
                sig_json: m.sig_json.clone().unwrap_or_default(),
            });
        }
    }
    #[cfg(feature = "mods")]
    let live: Vec<&super::Reg> = runner.iter().flat_map(|r| r.mods.iter().map(|m| &m.reg)).collect();
    #[cfg(not(feature = "mods"))]
    let live: Vec<&super::Reg> = Vec::new();
    let missing = table.missing(live.iter().copied());
    if !missing.is_empty() {
        eprintln!("[isrv] v5 모드가 빠진 번호 {} 개 — 「없는 블록」 자리표시로 보존: {}", missing.len(), missing.join(", "));
    }
    table.write_level(level_data);
    let mut v: Vec<(&String, &u16)> = table.map.iter().collect();
    v.sort_by_key(|(_, n)| **n);
    let tlines = v.into_iter().map(|(n, &num)| wire::TableLine { name: n.clone(), num, missing: missing.contains(n) }).collect();
    let hello = wire::Hello { mods: mods_lines, table: tlines }.encode();
    #[cfg(feature = "mods")]
    let any = runner.is_some() || !table.is_empty();
    #[cfg(not(feature = "mods"))]
    let any = !table.is_empty();
    if !any {
        return None;
    }
    #[cfg(feature = "mods")]
    let blocks = super::block::BlockSet::from_table(table.map.iter(), runner.iter().flat_map(|r| r.mods.iter().map(|m| &m.reg)));
    #[cfg(not(feature = "mods"))]
    let blocks = super::block::BlockSet::from_table(table.map.iter(), std::iter::empty());
    if !blocks.is_empty() {
        let live = blocks.iter().filter(|(_, d)| !d.missing).count();
        eprintln!("[isrv] v5 블록 {} 개 (자리표시 {})", live, blocks.iter().count() - live);
    }
    let mut owner = HashMap::new();
    #[cfg(feature = "mods")]
    if let Some(r) = &runner {
        for (mi, m) in r.mods.iter().enumerate() {
            for (k, (kind, name)) in m.reg.entries.iter().enumerate() {
                // ---- mods v5 5단계 ---- 엔티티도 같은 표 (번호 범위가 안 겹친다)
                if matches!(*kind, super::Kind::Block | super::Kind::Entity) {
                    if let Some(&n) = table.map.get(name) {
                        owner.insert(n, (mi, k as i32));
                    }
                }
            }
        }
    }
    // ---- mods v5 5단계 ----
    #[cfg(feature = "mods")]
    let ents = super::ent::EntSet::from_table(table.map.iter(), runner.iter().flat_map(|r| r.mods.iter().map(|m| &m.reg)));
    #[cfg(not(feature = "mods"))]
    let ents = super::ent::EntSet::default();
    if !ents.is_empty() {
        eprintln!("[isrv] v5 엔티티 {} 개", ents.len());
    }
    // ---- mods v5 4단계 ---- 아이템 묶음·조합법 해석 (정품 이름은 isrv 표, v5 블록 이름은 위 블록 묶음)
    #[cfg(feature = "mods")]
    let regs4: Vec<&super::Reg> = runner.iter().flat_map(|r| r.mods.iter().map(|m| &m.reg)).collect();
    #[cfg(not(feature = "mods"))]
    let regs4: Vec<&super::Reg> = Vec::new();
    let vanilla = |n: &str| crate::block::item_by_name(n).map(|r| (r.id as i16, r.block >= 0));
    let items = super::item::ItemSet::from_table(table.map.iter(), regs4.iter().copied(), &vanilla, &|n: &str| blocks.num(n));
    for e in &items.bad {
        eprintln!("[isrv] v5 조합법·별칭을 못 씀: {e}");
    }
    for (f, t, d) in &items.alias_list {
        eprintln!("[isrv] v5 아이템 별칭 {f} → {t}{}", d.map(|d| format!(":{d}")).unwrap_or_default());
    }
    if !items.is_empty() {
        let live = items.iter().filter(|(_, d)| !d.missing).count();
        eprintln!("[isrv] v5 아이템 {} 개 (자리표시 {}) · 조합법 {} · 화로 {}", live, items.iter().count() - live, items.recipes.crafting.len(), items.recipes.smelting.len());
    }
    let mut item_owner = HashMap::new();
    #[cfg(feature = "mods")]
    if let Some(r) = &runner {
        for (mi, m) in r.mods.iter().enumerate() {
            for (k, (kind, name)) in m.reg.entries.iter().enumerate() {
                if *kind == super::Kind::Item {
                    if let Some(&n) = table.map.get(name) {
                        item_owner.insert(n, (mi, k as i32));
                    }
                }
            }
        }
    }
    // ---- ctab ---- 클라에 보일 모드의 등록 → 크리에이티브 탭
    #[cfg(feature = "mods")]
    let tabs = {
        let tmap: HashMap<String, u16> = table.map.iter().map(|(k, v)| (k.clone(), *v)).collect();
        super::ctab::messages(runner.iter().flat_map(|r| r.mods.iter().filter(|m| m.manifest.side.on_client()).map(|m| (&m.manifest, &m.reg))), &tmap)
    };
    #[cfg(not(feature = "mods"))]
    let tabs = Vec::new();
    if cfg.vanilla == Vanilla::Fallback && !expect.is_empty() {
        eprintln!("[isrv] v5.vanilla_clients = fallback 은 아직 자리만 있다 (1단계) — 바닐라 클라는 refuse 처럼 끊는다");
    }
    Some(V5 {
        #[cfg(feature = "mods")]
        runner,
        table,
        cfg,
        hello,
        expect,
        files,
        blocks: Arc::new(blocks),
        owner,
        pending: Default::default(),
        busy: false,
        ents: Arc::new(ents),
        items: Arc::new(items),
        item_owner,
        v6: Default::default(),
        tabs,
        #[cfg(feature = "mods")]
        plugins,
    })
}

fn plugin(channel: &str, data: &[u8]) -> Out {
    let mut o = Out::id(0x3F);
    o.string(channel).bytes(data);
    o
}

/// Server::join 끝: 접속 절차 시작 (등록표가 청크보다 먼저 간다)
pub fn on_join(srv: &mut Server, i: usize) {
    let Some(v) = srv.v5.as_ref().filter(|v| v.handshake()) else { return };
    let reg = plugin("REGISTER", format!("{}\0{}", super::CH_REG, super::CH_FETCH).as_bytes());
    let hello = plugin(super::CH_REG, &v.hello);
    let tick = srv.tick;
    let p = &mut srv.players[i];
    p.conn.send(reg);
    p.conn.send(hello);
    p.v5 = PlayerV5 { st: St::Waiting, since: tick, registered: false };
}

/// C17. v5 채널이면 true (다른 처리로 안 넘긴다)
pub fn on_plugin(srv: &mut Server, i: usize, channel: &str, data: &[u8]) -> bool {
    if srv.v5.as_ref().is_none_or(|v| !v.handshake()) {
        return false;
    }
    match channel {
        "REGISTER" => {
            if data.split(|&b| b == 0).any(|n| n == super::CH_REG.as_bytes()) {
                srv.players[i].v5.registered = true;
            }
            false
        }
        super::CH_REG => {
            if srv.players[i].v5.st != St::Waiting {
                return true;
            }
            match data.first() {
                Some(&wire::READY) => match wire::decode_ready(data) {
                    Ok(got) => {
                        let v = srv.v5.as_ref().unwrap();
                        let bad: Vec<String> = v.expect.iter().filter(|(id, h)| !got.iter().any(|(gi, gh)| gi == id && gh == h)).map(|(id, _)| id.clone()).collect();
                        if bad.is_empty() {
                            srv.players[i].v5.st = St::Ready;
                            eprintln!("[isrv] {} v5 모드 확인 끝 ({} 개) — 청크 시작", srv.players[i].name, v.expect.len());
                            // ---- ctab ---- 크리에이티브 탭 표
                            super::ctab::send(srv, i);
                        } else {
                            let msg = format!("{MSG_MISMATCH}: {}", bad.join(", "));
                            eprintln!("[isrv] {} 끊음: {msg}", srv.players[i].name);
                            srv.players[i].conn.kick(&msg);
                        }
                    }
                    Err(e) => srv.players[i].conn.kick(&format!("gesshoku:reg 형식 오류: {e}")),
                },
                Some(&wire::REFUSE) => {
                    let why = wire::decode_refuse(data).unwrap_or_default();
                    eprintln!("[isrv] {} 가 v5 접속을 그만둠 ({why}) — 끊음", srv.players[i].name);
                    srv.players[i].conn.kick(MSG_REFUSED);
                }
                _ => {}
            }
            true
        }
        // ---- ctab ---- 클라 콘텐츠 Hello (REGISTER 답) — isrv 는 받기만
        super::ctab::CH_CONTENT => true,
        super::CH_FETCH => {
            if srv.players[i].v5.st != St::Waiting {
                return true;
            }
            let Ok(want) = wire::decode_want(data) else { return true };
            let v = srv.v5.as_ref().unwrap();
            let mut outs = Vec::new();
            for sha in want {
                match v.files.get(&sha) {
                    Some(w) => outs.extend(wire::parts(&sha, w).into_iter().map(|p| plugin(super::CH_FETCH, &p))),
                    None => outs.push(plugin(super::CH_FETCH, &wire::gone(&sha))),
                }
            }
            for o in outs {
                srv.players[i].conn.send(o);
            }
            true
        }
        _ => false,
    }
}

/// 차원 틱 안 (그 차원 플레이어): 바닐라 클라 거절·시간 초과
pub fn players_tick(srv: &mut Server) {
    let Some(v) = srv.v5.as_ref().filter(|v| v.handshake()) else { return };
    let (reg_t, ready_t) = (v.cfg.register_ticks, v.cfg.ready_ticks);
    let now = srv.tick;
    for p in &mut srv.players {
        if p.v5.st != St::Waiting {
            continue;
        }
        let age = now.saturating_sub(p.v5.since);
        if !p.v5.registered && age >= reg_t {
            eprintln!("[isrv] {} 는 gesshoku:reg 를 모른다(바닐라 클라) — 끊음", p.name);
            p.conn.kick(MSG_NEED_CLIENT);
            p.v5.st = St::Off;
        } else if age >= ready_t {
            p.conn.kick(MSG_TIMEOUT);
            p.v5.st = St::Off;
        }
    }
}

/// ---- itemalias ---- 별칭 바꾼 수 로그 주기 (틱). 저장 때(server/save.rs save_here)도 한 번
pub const ALIAS_LOG_TICKS: u64 = 1200;

/// ---- itemalias ---- 지난 로그 뒤 별칭이 바꾼 아이템 수를 꺼내 0 으로 (0 이면 아무것도 안 쓴다). 꺼낸 수를 돌려준다
pub fn alias_log(srv: &Server) -> u64 {
    let Some(v) = srv.v5.as_ref() else { return 0 };
    let n = v.items.alias_hits.swap(0, std::sync::atomic::Ordering::Relaxed);
    if n > 0 {
        eprintln!("[isrv] v5 아이템 별칭: 옛 이름 아이템 {n} 개를 새 이름으로 바꿔 읽음");
    }
    n
}

/// 서버 틱 (모드 `mc_server_tick`)
pub fn tick(srv: &mut Server) {
    // ---- itemalias ---- 별칭이 바꾼 수를 1분(1200틱)마다 한 줄 (청크마다가 아니라 그동안의 합 — 적재 스레드에서 바꾼 것도 같은 묶음에 쌓인다)
    if srv.tick % ALIAS_LOG_TICKS == 0 {
        alias_log(srv);
    }
    // 모드 호출 중엔 runner 가 빠져 있어 클립 묶음을 못 읽는다 — 부르기 전에 미리
    #[cfg(feature = "mods")]
    crate::animlib::srv::prescan(srv);
    #[cfg(feature = "mods")]
    super::logic::server_tick(srv);
    #[cfg(not(feature = "mods"))]
    let _ = srv;
}
