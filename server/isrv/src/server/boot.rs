//! 서버 띄우기: 세계 열기·스레드·감시견 (le.main / MinecraftServer.startServer), 시험용 test_server

use super::*;

/// 세계를 열고 (없으면 만들고) 서버 스레드를 띄운다. 포트가 열린 뒤에 돌아온다.
/// 세계 적재(스폰 찾기·스폰 둘레 생성)는 큰 스택 스레드에서 한다
pub fn start(opts: Options) -> io::Result<Handle> {
    std::thread::Builder::new().name("isrv-load".into()).stack_size(STACK).spawn(move || start_inner(opts))?.join().map_err(|_| io::Error::other("세계 적재 스레드가 죽었다"))?
}

/// glibc 가 스레드마다 아레나를 만들어 놓고 빈 힙을 잘 안 돌려준다 (작업 스레드 23개면 수백 MiB 가 남는다).
/// 아레나 수를 묶어 두면 내리기 뒤 malloc_trim 이 더 많이 회수한다 — docs/lanes/rs-mt.md 「메모리」.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub(super) fn tune_allocator() {
    extern "C" {
        fn mallopt(param: i32, value: i32) -> i32;
    }
    // M_ARENA_MAX = -8 (glibc malloc.h). 2개면 충분하고, 경쟁은 생성 작업이 짧아 문제되지 않는다
    const M_ARENA_MAX: i32 = -8;
    // SAFETY: mallopt 는 glibc 가 제공하는 튜닝 함수로, 스레드가 많이 생기기 전에 부르면 된다
    unsafe {
        mallopt(M_ARENA_MAX, 2);
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub(super) fn tune_allocator() {}

pub(super) fn start_inner(opts: Options) -> io::Result<Handle> {
    tune_allocator();
    // ---- 버전 사슬 ---- 적재 스레드도 서버 버전으로 (새 세계 GameRules·등록표 찾기)
    let srv_ver = opts.props.ver;
    crate::ver::set_current(srv_ver);
    // ---- s1165 ---- 1.16.5 Login 의 서버 시야 (클라 청크 저장소 반지름)
    if srv_ver == crate::ver::SrvVer::V1_16_5 {
        crate::v1165::wire::set_view(opts.view_distance);
    }
    std::fs::create_dir_all(&opts.world_dir)?;
    let mut level = match Level::load(&opts.world_dir) {
        Some(l) => l,
        None => {
            let nw = opts.create.clone().unwrap_or(NewWorld { name: "world".into(), seed: 0, game_mode: 0, hardcore: false, cheats: false, generator: "default".into(), generator_options: String::new(), map_features: true, difficulty: 2 });
            let mut l = Level::create(&opts.world_dir, &nw.name, nw.seed, nw.game_mode, nw.hardcore, nw.cheats, &nw.generator, &nw.generator_options, nw.map_features);
            l.data.set("Difficulty", crate::nbt::Tag::Byte(nw.difficulty as i8));
            l
        }
    };
    if let Some(c) = opts.cheats {
        level.data.set("allowCommands", crate::nbt::Tag::Byte(c as i8));
    }
    // ---- mods v5 ---- 모드를 올리고 번호표를 level.dat 에 (v5 모드·번호표가 없으면 None — 아무것도 안 바뀐다)
    let mut v5 = crate::v5::srv::open_with(opts.mods_dir.as_deref(), opts.plugins_dir.as_deref(), &opts.world_dir, &mut level.data, &opts.props);
    // 2단계: v5 블록 묶음을 이 스레드(적재)와 서버 스레드에 (block::row·물리·캐기가 본다). v5 없으면 None — 예전 그대로
    let v5_blocks = v5.as_ref().map(|v| v.blocks.clone()).filter(|b| !b.is_empty());
    crate::v5::block::install(v5_blocks.clone());
    // ---- mods v5 4단계 ---- 아이템·조합법 묶음도 같은 두 스레드에 (block::item·조합·화로·캐기가 본다)
    let v5_items = v5.as_ref().map(|v| v.items.clone()).filter(|s| !s.is_empty());
    crate::v5::item::install(v5_items.clone());
    // ---- mods v5 5단계 ---- 모드 엔티티 묶음 (청크 적재 스레드·서버 스레드 — store.rs 가 저장 태그를 알아본다)
    let v5_ents = v5.as_ref().map(|v| v.ents.clone()).filter(|e| !e.is_empty());
    crate::v5::ent::install(v5_ents.clone());
    if let Some(v) = v5.as_mut() {
        if opts.v5_register_ticks > 0 {
            v.cfg.register_ticks = opts.v5_register_ticks;
        }
    }
    // ---- fix12s-struct ---- 1.12 구조물 틀·노획표 jar (server.properties eklise-vanilla-jar-1122) — 생성기 만들기 전에
    crate::v1122::structgen::set_prop_jar(opts.props.raw.get("eklise-vanilla-jar-1122").map(|s| s.as_str()));
    crate::v1122::structgen::init();
    let gen = match opts.gen {
        Some(f) => f(level.seed(), &level.generator(), level.data.str("generatorOptions")),
        None => crate::gen::for_level(level.seed(), &level.generator(), level.data.str("generatorOptions"), level.data.boolean("MapFeatures")),
    };
    let mut world = World::new(&opts.world_dir, 0, gen);
    world.time = level.time();
    world.v5_keep = v5.as_ref().is_some_and(|v| v.keep_ids());
    world.v5_moved = v5.as_ref().filter(|v| !v.table.moved.is_empty()).map(|v| std::sync::Arc::new(v.table.moved.clone()));
    // 청크 패킷 본문 캐시 (docs/lanes/rs-perf2.md) — 시험에서 「바꾸기 전」을 재려고 끌 수 있다
    world.packet_cache_on = opts.packet_cache;
    // 병렬 청크 생성 작업 스레드 (docs/lanes/rs-mt.md): 기본 코어 수-1, 옵션으로 조절
    let want_threads = if opts.work_threads == 0 {
        std::thread::available_parallelism().map(|n| n.get().saturating_sub(1)).unwrap_or(1)
    } else {
        opts.work_threads
    };
    world.gen_budget_ms = opts.gen_budget_ms;
    let workers = world.start_workers(want_threads);
    if want_threads > 1 {
        eprintln!("[isrv] 청크 생성 스레드 {workers} (요청 {want_threads})");
    }
    let set_progress = |v: u32| {
        if let Some(p) = &opts.progress {
            p.store(v.min(1000), Ordering::Relaxed);
        }
    };
    // 처음 여는 세계: 스폰 찾기 (WorldServer.createSpawnPosition). 정품 생성기면 vanilla::find_spawn (걷는 동안 청크 적재·장식)
    let fresh = !level.data.boolean("initialized");
    let vanilla_like = world.gen.populates();
    if fresh {
        let t0 = Instant::now();
        let (x, y, z) = match world.gen.spawn_finder() {
            Some(f) => f(&mut |x, z| {
                let sea = 63;
                isrv_worldgen::vanilla::ground_above_sea(|y| world.get_loading(x, y, z), sea)
            }),
            None => (0, world.top_y(0, 0).max(1), 0),
        };
        level.set_spawn(x, y, z);
        level.data.set("initialized", crate::nbt::Tag::Byte(1));
        if vanilla_like {
            eprintln!("[isrv] 스폰 ({x},{y},{z}) {} ms", t0.elapsed().as_millis());
        }
    }
    let (sx, _, sz) = level.spawn();
    // 정품 MinecraftServer.k() initialWorldChunkLoad: 새 세계든 이미 있는 세계든, 생성기와 상관없이 매번
    // 스폰 ±192 블록 (25×25 = 625 청크), x 바깥·z 안쪽 순서 — c1101 spawn (src/spawn_prep.rs)
    let t0 = Instant::now();
    crate::spawn_prep::initial_world_chunk_load(&mut world, sx, sz, |n| set_progress(n * 1000 / crate::spawn_prep::TOTAL));
    eprintln!("[isrv] 스폰 둘레 625 청크 {} ms (적재된 청크 {})", t0.elapsed().as_millis(), world.chunks.len());
    set_progress(1000);
    world.resend.clear();
    level.save(None)?;
    let mut info = Info::new(opts.motd.clone(), opts.max_players);
    info.limits = opts.limits.clone();
    crate::online::configure(&mut info, &opts)?;
    let info = Arc::new(info);
    let (port, incoming, _listener) = conn::listen(&opts.bind, opts.port, info.clone())?;
    let shared = Arc::new(Shared { paused: AtomicBool::new(false), stop: AtomicBool::new(false), commands: Mutex::new(Vec::new()), ticks: AtomicU64::new(0), saves: AtomicU64::new(0), save_req: AtomicBool::new(false), lan: Mutex::new(None), lan_perm_dirty: AtomicBool::new(false), lan_port: std::sync::atomic::AtomicU16::new(0), lan_policy: Mutex::new(Some(crate::v6::Policy::lan_default())), tick_us_max: AtomicU64::new(0), tick_us_sum: AtomicU64::new(0), tick_us_n: AtomicU64::new(0), chunks: std::sync::atomic::AtomicUsize::new(0), last_tick_ms: AtomicU64::new(crate::level::now_ms() as u64), cmd_log: Mutex::new(None) });
    let mut srv = Server {
        level,
        world,
        players: Vec::new(),
        incoming,
        shared: shared.clone(),
        info: info.clone(),
        tick: 0,
        next_eid: 1,
        view: opts.view_distance.clamp(2, 32),
        host: opts.host.clone(),
        rng: 0x5DEECE66D ^ (crate::level::now_ms() as u64),
        entities: Vec::new(),
        bolts: Vec::new(),
        mobs: Default::default(),
        perms: Default::default(),
        scoreboard: Default::default(),
        border: Default::default(),
        stop_requested: false,
        dims: Default::default(),
        auto_save: true,
        idle_timeout: 0,
        debug: None,
        debug_pending: false,
        stat_query: None,
        stat_counts: [0; 3],
        stat_set: [false; 3],
        stat_success: None,
        stat_ran: false,
        prof: crate::prof::Prof::new(),
        slow_ticks: Vec::new(),
        props: opts.props.clone(),
        v5,
        func12: Default::default(),
        dpack: Default::default(),
    };
    // 시험용 고정 씨앗: 몹 난수(정품은 시각 씨앗)와 세계 난수를 고정해 같은 시험을 반복 가능하게
    if let Some(seed) = opts.mob_seed {
        srv.mobs.rng = Some(crate::mob::rand::JRand::new(seed));
        srv.rng = seed as u64;
    }
    srv.perms = crate::perm::load(&srv.level.dir);
    // kn 생성자: white-list · ko.i(): player-idle-timeout · MinecraftServer.a(oj) setDifficultyForAllWorlds(ko.n())
    if let Some(w) = srv.props.white_list {
        srv.perms.whitelist_on = w;
    }
    srv.idle_timeout = srv.props.idle_timeout;
    if let Some(d) = srv.props.difficulty {
        // 하드코어면 늘 어려움 (MinecraftServer.a(oj): P().t() → oj.d)
        let d = if srv.level.data.boolean("hardcore") { 3 } else { d };
        srv.level.data.set("Difficulty", crate::nbt::Tag::Byte(d as i8));
    }
    srv.scoreboard = crate::scoreboard::load(&srv.level.dir);
    srv.border = crate::worldborder::load(&srv.level);
    // le 생성자: this.af().a(MinecraftServer.aI()) — max-world-size
    srv.border.limit = srv.props.max_world_size;
    crate::dim::open_others(&mut srv, &opts.world_dir, want_threads);
    if srv.world.v5_keep {
        for s in &mut srv.dims.parked {
            s.world.v5_keep = true;
            s.world.v5_moved = srv.world.v5_moved.clone();
        }
    }
    // 몹 죽음 경험치 → 경험치 구슬, 스켈레톤 화살 → bow.rs (rs-arrow)
    srv.mobs.hooks.drop_xp = Some(crate::xp::spawn_xp_at);
    srv.mobs.hooks.shoot_arrow = Some(crate::bow::mob_shoot);
    // ko.i(): max-tick-time > 0 이면 kp ServerHangWatchdog (전용 서버만)
    if srv.props.dedicated && srv.props.max_tick_time > 0 {
        let (sh, max, dir) = (shared.clone(), srv.props.max_tick_time as u64, srv.props.file.as_ref().and_then(|f| f.parent().map(|p| p.to_path_buf())).unwrap_or_default());
        let _ = std::thread::Builder::new().name("Server Watchdog".into()).spawn(move || watchdog(sh, max, dir));
    }
    let thread = std::thread::Builder::new().name("isrv-server".into()).stack_size(STACK).spawn(move || {
        let _keep = _listener;
        crate::ver::set_current(srv_ver);
        // ---- isdpack ---- 1.13+ 데이터팩 고르기·읽기 (서버 스레드 — 조합·노획 표를 이 스레드 thread_local 로 건다)
        crate::datapack::boot(&mut srv);
        crate::v5::block::install(v5_blocks);
        crate::v5::item::install(v5_items); // ---- mods v5 4단계 ----
        crate::v5::ent::install(v5_ents);
        srv.run();
    })?;
    Ok(Handle { port, shared, info, thread: Some(thread) })
}

/// kp.run: 마지막 틱 시작(aL)에서 max-tick-time 넘게 지나면 치명 로그 + crash-reports/crash-날짜-server.txt + System.exit(1)
pub(super) fn watchdog(sh: Arc<Shared>, max: u64, dir: PathBuf) {
    while !sh.stop.load(Ordering::SeqCst) {
        let last = sh.last_tick_ms.load(Ordering::SeqCst);
        let now = crate::level::now_ms() as u64;
        let d = now.saturating_sub(last);
        if d > max {
            eprintln!("[isrv] A single server tick took {:.2} seconds (should be max {:.2})", d as f32 / 1000.0, 0.05f32);
            eprintln!("[isrv] Considering it to be crashed, server will forcibly shutdown.");
            let cr = dir.join("crash-reports");
            // "yyyy-MM-dd_HH.mm.ss" (정품은 지역 시각 — 여기선 UTC)
            let t = crate::perm::fmt_time(now as i64);
            let name = format!("crash-{}-server.txt", t[..19].replace(' ', "_").replace(':', "."));
            let body = format!("---- Minecraft Crash Report ----\n// isrv\n\nDescription: Watching Server\n\njava.lang.Error\n\nA single server tick took {:.2} seconds\n", d as f32 / 1000.0);
            if std::fs::create_dir_all(&cr).and_then(|_| std::fs::write(cr.join(&name), body)).is_ok() {
                eprintln!("[isrv] This crash report has been saved to: {}", cr.join(&name).display());
            } else {
                eprintln!("[isrv] We were unable to save this crash report to disk.");
            }
            std::process::exit(1);
        }
        std::thread::sleep(Duration::from_millis((last + max).saturating_sub(now).max(1)));
    }
}

/// 시험용 (rs-arrow): 소켓·스레드 없이 평지 세계 서버. 틱은 부르는 쪽이 직접 (bow::tick, mob::tick …)
#[cfg(test)]
pub(crate) fn test_server(tag: &str, difficulty: u8) -> Server {
    let dir = crate::scratch().join(format!("srv-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut level = Level::create(&dir, tag, 1, 0, false, true, "flat", "", false);
    level.data.set("Difficulty", crate::nbt::Tag::Byte(difficulty as i8));
    let mut world = World::new(&dir, 1, Box::new(crate::gen::FlatGen::classic()));
    for cx in -3..=3 {
        for cz in -3..=3 {
            world.load_chunk(cx, cz);
        }
    }
    let (_tx, incoming) = std::sync::mpsc::channel();
    let shared = Arc::new(Shared { paused: AtomicBool::new(false), stop: AtomicBool::new(false), commands: Mutex::new(Vec::new()), ticks: AtomicU64::new(0), saves: AtomicU64::new(0), save_req: AtomicBool::new(false), lan: Mutex::new(None), lan_perm_dirty: AtomicBool::new(false), lan_port: std::sync::atomic::AtomicU16::new(0), lan_policy: Mutex::new(Some(crate::v6::Policy::lan_default())), tick_us_max: AtomicU64::new(0), tick_us_sum: AtomicU64::new(0), tick_us_n: AtomicU64::new(0), chunks: std::sync::atomic::AtomicUsize::new(0), last_tick_ms: AtomicU64::new(crate::level::now_ms() as u64), cmd_log: Mutex::new(None) });
    let info = Arc::new(Info::new(String::new(), 8));
    let mut srv = Server { level, world, players: Vec::new(), incoming, shared, info, tick: 0, next_eid: 1, view: 4, host: None, rng: 7, entities: Vec::new(), bolts: Vec::new(), mobs: Default::default(), perms: Default::default(), scoreboard: Default::default(), border: Default::default(), stop_requested: false, dims: Default::default(), auto_save: true, idle_timeout: 0, debug: None, debug_pending: false, stat_query: None, stat_counts: [0; 3], stat_set: [false; 3], stat_success: None, stat_ran: false, prof: crate::prof::Prof::new(), slow_ticks: Vec::new(), props: Default::default(), v5: None, func12: Default::default(), dpack: Default::default() };
    srv.mobs.hooks.shoot_arrow = Some(crate::bow::mob_shoot);
    srv.mobs.no_natural = true;
    // 몹 난수를 고정해 단위 시험을 결정적으로 (정품은 시각 씨앗이라 실행마다 다르다)
    srv.mobs.rng = Some(crate::mob::rand::JRand::new(0x5EED_1234));
    srv.rng = 0x5EED_1234;
    srv
}
