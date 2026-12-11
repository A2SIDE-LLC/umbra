//! 서버 틱 루프 (정품 MinecraftServer.run/tick + bpo IntegratedServer) 와 놀이 패킷 처리 (lm NetHandlerPlayServer).
//!
//! 같은 프로세스 스레드 하나가 20 TPS 로 돈다. 일시정지(Handle::set_paused) 중에는 틱을 아예 돌리지 않고,
//! 풀릴 때 기준 시각을 지금으로 되돌려 밀린 틱을 따라잡지 않는다 (정품 통합 서버: isGamePaused 면 틱을 건너뜀).
//!
//! 이 파일에는 설정·`Server` 구조체만 있고, 일은 하위 모듈이 나눠 맡는다 (`impl Server` 가 여러 파일에 나뉨).
//!
//! | 모듈 | 하는 일 |
//! |---|---|
//! | `boot` | 띄우기: 세계 열기·서버 스레드·감시견 (`start`), 시험용 `test_server` |
//! | `control` | 바깥에서 쥐는 손잡이 `Handle` (일시정지·명령·LAN·저장·멈춤) |
//! | `run` | 틱 고리 (`run` · `do_tick` · `dim_tick` · `shutdown`) |
//! | `play` | 놀이 패킷 갈래 (lm NetHandlerPlayServer): `handle` · 채팅 · 움직임 |
//! | `session` | 들어오기·나가기·순간이동·게임 모드 |
//! | `chunks` | 청크 보내기·블록 변경 모아 보내기·플레이어 추적 |
//! | `send` | 방송·채팅·인벤토리·체력·경험치 보내기 도우미 |
//! | `stats` | 통계 (lf addStat · mv ServerStatisticsManager) |
//! | `save` | 세계·플레이어 저장 |
//! | `info` | 서버 정보 (이름·운영자·LAN·포트·인증·난수) |
//! | `wire` | 패킷 만들기 도우미 (플레이어 보이기·장비·능력·관전·1.7.10 stance) |

use crate::conn::{self, Info, NewConn};
use crate::gen::ChunkGen;
use crate::level::Level;
use crate::player::Player;
use crate::proto::{self, Buf, Out};
use crate::world::World;
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod boot;
mod chunks;
mod control;
mod info;
mod play;
mod run;
mod save;
mod send;
mod session;
mod stats;
mod wire;
pub use boot::*;
pub(crate) use chunks::*;
pub use wire::*;

/// 새 세계 설정 (GuiCreateWorld → adp WorldSettings)
#[derive(Clone, Debug)]
pub struct NewWorld {
    pub name: String,
    pub seed: i64,
    pub game_mode: i32,
    pub hardcore: bool,
    pub cheats: bool,
    pub generator: String,
    pub generator_options: String,
    pub map_features: bool,
    pub difficulty: u8,
}

pub type GenFactory = fn(seed: i64, generator: &str, options: &str) -> Box<dyn ChunkGen>;

pub struct Options {
    pub world_dir: PathBuf,
    pub bind: String,
    /// 0 = OS 가 고름
    pub port: u16,
    /// level.dat 이 없을 때 이것으로 만든다 (없으면 기본값)
    pub create: Option<NewWorld>,
    pub view_distance: i32,
    pub max_players: usize,
    pub motd: String,
    /// 이 이름은 level.dat 의 Player 를 쓰고 op 다 (통합 서버 주인)
    pub host: Option<String>,
    /// None = gen::for_level (평지/임시)
    pub gen: Option<GenFactory>,
    /// 치트(명령) 허용 — level.dat allowCommands 를 덮어쓴다
    pub cheats: Option<bool>,
    /// 새 세계 첫 적재 진행 (0..=1000, 천분율). 로딩 화면 막대용
    pub progress: Option<Arc<std::sync::atomic::AtomicU32>>,
    /// ---- rs-online ---- online-mode: 정품 로그인 확인 + 암호화 (docs/lanes/rs-online.md). 기본 false (싱글·개인 서버 그대로)
    pub online_mode: bool,
    /// 세션 서버 주소 (기본 정품 online::MOJANG_SESSION). 시험은 가짜 세션 서버로 바꿔 끼운다
    pub session_url: String,
    /// 이름 → 정품 UUID 검색 주소 (online-mode 에서 접속한 적 없는 이름을 /op·/ban·/whitelist 할 때). 기본 online::MOJANG_PROFILES
    pub profiles_url: String,
    /// network-compression-threshold (정품 MinecraftServer.aK() = 256, -1 = 압축 안 함)
    pub compression_threshold: i32,
    /// 로그인 제한 틱 (0 = 정품 600). 시험에서 줄인다
    #[doc(hidden)]
    pub login_ticks: u32,
    /// 시험용 고정 몹·세계 난수 씨앗 (None = 정품처럼 시각). 게임 로직 자체는 바꾸지 않는다
    #[doc(hidden)]
    pub mob_seed: Option<i64>,
    /// 청크 생성 작업 스레드 수 (docs/lanes/rs-mt.md). 0 = 코어 수-1 (최소 1 = 병렬 안 함)
    pub work_threads: usize,
    /// 틱마다 청크 설치(장식 포함)에 쓸 시간 (ms). 크면 청크가 빨리 준비되고 틱이 길어진다
    pub gen_budget_ms: f64,
    /// 청크 패킷(S21/S26) 본문 캐시 — 같은 청크를 여러 명에게 보낼 때 한 번만 만든다.
    /// 기본 켬. 시험에서 끄고 비교한다 (docs/lanes/rs-perf2.md)
    #[doc(hidden)]
    pub packet_cache: bool,
    /// server.properties (기본 = 통합 서버 고정값 Props::integrated — props.rs)
    pub props: crate::props::Props,
    /// ---- mods v5 ---- 모드 폴더 (None = v5 모드 안 올림). 싱글은 클라 mods 폴더, serve 는 `--mods` (docs/lanes/mods-v5.md)
    pub mods_dir: Option<PathBuf>,
    /// ---- isplug ---- 서버 플러그인 폴더 (`plugins/`, docs/lanes/isplug.md). 안 주면 플러그인 없음 (예전 그대로)
    pub plugins_dir: Option<PathBuf>,
    /// v5 REGISTER 기다림 틱 (0 = 기본 200). 시험에서 줄인다
    #[doc(hidden)]
    pub v5_register_ticks: u64,
    /// **isrvsec** 접속·패킷 한도 (conn::Limits 기본값 — 정품에 없는 월식 추가)
    pub limits: crate::conn::Limits,
}

/// 서버·적재 스레드 스택 — 생성기 액체 흐름(genworld)이 재귀라 깊다 (문서: 8 MB 이상)
const STACK: usize = 16 << 20;

/// 틱마다 작업 스레드에 시키는 청크 요청 수 (플레이어 한 명). 넉넉히 두어 작업 스레드가 굶지 않게 한다
const REQ_PER_TICK: usize = 512;

impl Options {
    pub fn new(world_dir: impl Into<PathBuf>) -> Options {
        Options { world_dir: world_dir.into(), bind: "127.0.0.1".into(), port: 0, create: None, view_distance: 10, max_players: 8, motd: "A Minecraft Server".into(), host: None, gen: None, cheats: None, progress: None, online_mode: false, session_url: crate::online::MOJANG_SESSION.into(), profiles_url: crate::online::MOJANG_PROFILES.into(), compression_threshold: crate::proto::COMPRESSION, login_ticks: 0, mob_seed: None, work_threads: 0, gen_budget_ms: 45.0, packet_cache: true, props: crate::props::Props::integrated(), mods_dir: None, plugins_dir: None, v5_register_ticks: 0, limits: Default::default() }
    }
}

struct Shared {
    paused: AtomicBool,
    stop: AtomicBool,
    commands: Mutex<Vec<String>>,
    ticks: AtomicU64,
    saves: AtomicU64,
    /// 저장해 달라는 요청 (Handle::save)
    save_req: AtomicBool,
    /// LAN 공개 (bpo.a(adp.a, boolean)): 새로 들어오는 사람의 게임 모드(lx.s)·모두에게 명령 허용(lx.t)
    lan: Mutex<Option<(i32, bool)>>,
    /// LAN 공개로 권한이 바뀜 — 서버 스레드가 다음 틱에 모두에게 권한 사건 + 명령 나무를 다시 보낸다 (Handle::set_lan)
    lan_perm_dirty: AtomicBool,
    /// LAN 포트 (0 = 아직 공개 안 함)
    lan_port: std::sync::atomic::AtomicU16,
    /// ---- lanmods ---- LAN 공개 중 새로 들어오는 사람에게 보낼 모드 정책 (None = 안 보냄). 기본 [`crate::v6::Policy::lan_default`]
    lan_policy: Mutex<Option<crate::v6::Policy>>,
    /// 틱 길이 (us) — 성능 측정용 (docs/lanes/rs-mt.md). 최대·합계·표본 수
    tick_us_max: AtomicU64,
    tick_us_sum: AtomicU64,
    tick_us_n: AtomicU64,
    /// 적재된 청크 수 (모든 차원)
    chunks: std::sync::atomic::AtomicUsize,
    /// MinecraftServer.ab currentTime (aL) — 틱 고리 한 바퀴마다 (kp 감시가 읽는다)
    last_tick_ms: AtomicU64,
    /// ---- benchsys ---- 콘솔 명령 결과 모으기 (Some = 켬): (오류 줄인가, 글)
    cmd_log: Mutex<Option<Vec<(bool, String)>>>,
}

/// 서버 스레드 손잡이. drop 하면 저장하고 멈춘다
pub struct Handle {
    pub port: u16,
    shared: Arc<Shared>,
    info: Arc<Info>,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// ---- isrvscale ---- 틱 시작·청크 보내기 끝 시각, 보내기 뒤 시간 평균 (장식 예산용)
#[derive(Clone, Copy, Default)]
struct TickT {
    start: Option<Instant>,
    stream_end: Option<Instant>,
    post_ms: f64,
}

thread_local! {
    static TICK_T: std::cell::Cell<TickT> = std::cell::Cell::new(TickT::default());
}

pub struct Server {
    pub level: Level,
    pub world: World,
    pub players: Vec<Player>,
    incoming: Receiver<NewConn>,
    shared: Arc<Shared>,
    pub(crate) info: Arc<Info>,
    pub tick: u64,
    next_eid: i32,
    pub(crate) view: i32,
    pub(crate) host: Option<String>,
    rng: u64,
    pub entities: Vec<crate::entity::Entity>,
    /// 떠 있는 번개 (정품 uv EntityLightningBolt — 세계 엔티티 목록과 따로)
    pub bolts: Vec<crate::lightning::Bolt>,
    /// 몹 (rs-mobs 레인, mob/)
    pub mobs: crate::mob::Mobs,
    /// 운영자·차단·화이트리스트 (ops.json 등)
    pub perms: crate::perm::Perms,
    /// 점수판 (data/scoreboard.dat)
    pub scoreboard: crate::scoreboard::Scoreboard,
    /// 세계 경계
    pub border: crate::worldborder::WorldBorder,
    /// /stop
    pub stop_requested: bool,
    /// 다른 차원들 (rs-dim, dim.rs). 바깥에서는 늘 겉세계가 끼워져 있다
    pub dims: crate::dim::Dims,
    /// /save-on·/save-off — 900틱 자동 저장만 막는다 (정품 le.c disableLevelSaving)
    pub auto_save: bool,
    /// /setidletimeout (분). 0 = 끔
    pub idle_timeout: i32,
    pub props: crate::props::Props,
    /// /debug start (시작 시각 ms, 시작 틱)
    pub debug: Option<(i64, u64)>,
    /// /debug start 요청 — 다음 틱에 정품 A() 처럼 계측기를 켜고 비운다
    pub debug_pending: bool,
    /// 이번 명령이 낸 QueryResult (정품 ICommandSender.a(n.a.e, i))
    pub stat_query: Option<i32>,
    /// 이번 명령이 낸 AffectedBlocks / AffectedEntities / AffectedItems (정품 n.a.b/c/d)
    pub stat_counts: [i32; 3],
    /// 이번 명령이 그 종류를 실제로 setCommandStat 했나 (정품은 부르지 않은 종류는 점수를 건드리지 않는다)
    pub stat_set: [bool; 3],
    /// 이번 명령의 SuccessCount (정품 CommandHandler j.a 의 j — 선택자 전개면 성공한 실행 수)
    pub stat_success: Option<i32>,
    /// 이번 명령이 실제로 본체까지 갔나 (정품 j.a: 없는 명령·권한 없음이면 AFFECTED_ENTITIES 를 안 적는다)
    pub stat_ran: bool,
    /// 구간 시간 계수 (ISRV_PROFILE=1) — docs/lanes/rs-mt.md
    pub prof: crate::prof::Prof,
    /// 100ms 넘은 틱 (틱 번호, us) — 종료 때 찍는다
    pub slow_ticks: Vec<(u64, u64)>,
    /// mods v5 (v5/srv.rs): 모드 실행기·번호표·접속 절차. v5 모드도 번호표도 없으면 None (동작 그대로)
    pub v5: Option<crate::v5::srv::V5>,
    /// ---- isrv12c ---- 1.12.2 함수 (nt)
    pub func12: crate::v1122::function::Functions,
    /// ---- isdpack ---- 1.13+ 데이터팩 (datapack/)
    pub dpack: crate::datapack::DataPacks,
}

