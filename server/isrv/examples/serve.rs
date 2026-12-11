//! 러스트 서버를 게임 없이 혼자 띄운다. 표준입력 한 줄 = 서버 명령, `stop` 이면 저장 후 끈다.
//! 사용: serve <폴더> [포트=25700] [seed=무작위] [주인 이름] [--bind 주소] [--online] [--compression N] [--properties 파일]
//!      [--threads N] [--gen-budget MS] [--mods 폴더] [--plugins 폴더] — 청크 생성 작업 스레드 수(기본 코어-1)와 틱마다 장식 설치 예산(기본 45ms)
//!
//! - 바인드 주소는 기본 127.0.0.1 (이 컴퓨터만). 다른 사람이 붙게 하려면 `--bind 0.0.0.0` 처럼 직접 줘야 한다 —
//!   server.properties 의 server-ip 는 읽지 않는다 (실수로 바깥에 열리지 않게).
//! - `--properties 파일` 은 정품 server.properties (ko DedicatedServer · kn · kl PropertyManager). 주면 전용 서버로 돈다 —
//!   항목 전부를 정품 기본값으로 읽고(pvp·allow-flight·spawn-protection·enable-command-block·max-build-height·…, 빠진 키는
//!   정품처럼 파일에 채워 씀), 새 세계는 level-seed·level-type·generator-settings·generate-structures·gamemode·hardcore·difficulty 로
//!   만든다. 명령줄 인수가 파일보다 우선. 폴더를 안 주면 level-name(기본 world). server-ip 는 일부러 읽지 않는다.
//!   파일을 안 주면 예전처럼 통합 서버 고정값 (비행 허용·보호 없음·명령 블록 켬 …) — 이미 돌던 서버의 동작을 바꾸지 않게.
//! - online-mode 기본은 false (정품 전용 서버 기본 true 와 다름 — 개인/싱글 동작 유지). 켜면 정품 계정만 들어온다.
//! - **isrvsec 공개 기본값**: `--bind` 가 루프백이 아니면 (바깥 공개) — online-mode 기본 true(`--offline` 으로만 끔),
//!   `--properties` 가 없어도 전용 서버 기본값(Props::dedicated: 비행 금지·스폰 보호 16·명령 블록 꺼짐·op 4), 주인 이름(4번째 인수)은
//!   op 가 아니다(전용 서버엔 주인이 없음 — ops.json 으로). 정품 전용 서버 server.properties 기본과 같다.
use std::io::BufRead;

fn main() {
    let mut pos: Vec<String> = Vec::new();
    let (mut bind, mut online, mut comp, mut props): (Option<String>, Option<bool>, Option<i32>, Option<String>) = (None, None, None, None);
    let (mut threads, mut budget): (Option<usize>, Option<f64>) = (None, None);
    // ---- mods v5 ---- v5 모드 폴더 (docs/lanes/mods-v5.md). 안 주면 v5 모드를 안 올린다 (예전 그대로)
    let mut mods: Option<String> = None;
    // ---- isplug ---- 서버 플러그인 폴더 (docs/lanes/isplug.md). 안 주면 플러그인 없음
    let mut plugins: Option<String> = None;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--bind" => bind = it.next(),
            "--online" => online = Some(true),
            "--offline" => online = Some(false),
            "--compression" => comp = it.next().map(|s| s.parse().expect("--compression 정수")),
            "--properties" => props = it.next(),
            "--threads" => threads = it.next().map(|s| s.parse().expect("--threads 정수")),
            "--gen-budget" => budget = it.next().map(|s| s.parse().expect("--gen-budget 실수(ms)")),
            "--mods" => mods = it.next(),
            "--plugins" => plugins = it.next(),
            _ => pos.push(a),
        }
    }
    let pr = props.as_deref().map(|p| mc189_isrv::props::Props::load(p).unwrap_or_else(|e| panic!("{p} 읽기 실패: {e}")));
    let file = pr.as_ref().map(|p| p.raw.clone()).unwrap_or_default();
    let dir = std::path::PathBuf::from(pos.first().cloned().or_else(|| file.get("level-name").cloned()).expect("사용: serve <폴더> [포트] [seed] [주인] [--bind 주소] [--online] [--compression N] [--properties 파일]"));
    let port: u16 = pos.get(1).map(|s| s.parse().unwrap()).or_else(|| file.get("server-port").and_then(|s| s.parse().ok())).unwrap_or(25700);
    // ko.i(): level-seed (비면 new Random().nextLong(), 숫자 아니면 hashCode)
    let random = mc189_isrv::level::now_ms() as i64;
    let seed: i64 = pos.get(2).and_then(|s| s.parse().ok()).unwrap_or_else(|| pr.as_ref().map(|p| p.seed(random)).unwrap_or(random));
    let mut o = mc189_isrv::Options::new(&dir);
    if let Some(n) = file.get("view-distance").and_then(|s| s.parse::<i32>().ok()) {
        o.view_distance = n;
    }
    o.port = port;
    o.host = pos.get(3).cloned();
    o.cheats = Some(true);
    o.motd = file.get("motd").cloned().unwrap_or_else(|| "mc189rs rust server".into());
    if let Some(n) = file.get("max-players").and_then(|s| s.parse().ok()) {
        o.max_players = n;
    }
    o.online_mode = online.or_else(|| file.get("online-mode").map(|v| v == "true")).unwrap_or(false);
    o.compression_threshold = comp.or_else(|| file.get("network-compression-threshold").and_then(|s| s.parse().ok())).unwrap_or(mc189_isrv::proto::COMPRESSION);
    if let Some(b) = bind {
        o.bind = b;
    }
    if let Some(n) = threads {
        o.work_threads = n;
    }
    if let Some(ms) = budget {
        o.gen_budget_ms = ms;
    }
    o.mods_dir = mods.map(std::path::PathBuf::from);
    o.plugins_dir = plugins.map(std::path::PathBuf::from);
    o.create = Some(match &pr {
        Some(p) => mc189_isrv::NewWorld {
            name: file.get("level-name").cloned().unwrap_or_else(|| "world".into()),
            seed,
            game_mode: p.gamemode.unwrap_or(0) as i32,
            hardcore: file.get("hardcore").is_some_and(|v| v == "true"),
            cheats: true,
            generator: p.level_type(),
            generator_options: file.get("generator-settings").cloned().unwrap_or_default(),
            map_features: file.get("generate-structures").is_none_or(|v| v == "true"),
            difficulty: p.difficulty.unwrap_or(1),
        },
        None => mc189_isrv::NewWorld { name: "serve".into(), seed, game_mode: 0, hardcore: false, cheats: true, generator: "default".into(), generator_options: String::new(), map_features: true, difficulty: 2 },
    });
    // isrvsec: 바깥 공개면 정품 전용 서버 기본값 (props 를 안 줬을 때도)
    let public = o.bind.parse::<std::net::IpAddr>().map(|a| !a.is_loopback()).unwrap_or(true);
    match pr {
        Some(p) => o.props = p,
        None if public => o.props = mc189_isrv::props::Props::dedicated(),
        None => {}
    }
    if public && online.is_none() && !file.contains_key("online-mode") {
        o.online_mode = true;
    }
    if public && !o.online_mode {
        eprintln!("[serve] 경고: 바깥 공개 + online-mode 꺼짐 — 누구나 아무 이름(op 이름 포함)으로 들어올 수 있다");
    }
    // ---- lanmods ---- 접속자 모드 정책 (server.properties `v6.policy`) — 月蝕 클라가 이 서버에서 어떤 모드를 켤지는 서버 주인이 정한다
    match mc189_isrv::v6::Policy::from_props(&o.props) {
        Ok(Some(p)) => eprintln!("[serve] 접속자 모드 정책: {}", p.label()),
        Ok(None) => eprintln!("[serve] 접속자 모드 정책 없음 — 月蝕 클라는 승인 모드만 켠다 (server.properties 에 v6.policy=allow-all 이면 모든 모드 허용, gameplay 는 v6.policy.allow=+gameplay)"),
        Err(e) => eprintln!("[serve] 접속자 모드 정책 설정 오류: {e} — 정책을 보내지 않는다"),
    }
    let (wt, gb) = (o.work_threads, o.gen_budget_ms);
    let bind_s = o.bind.clone();
    let online_s = o.online_mode;
    let comp_s = o.compression_threshold;
    let h = mc189_isrv::start(o).unwrap();
    eprintln!("[serve] {bind_s}:{} 열림 (폴더 {}, 새 세계면 seed {seed}, online-mode {online_s}, 압축 문턱 {comp_s}, 작업 스레드 {}, 장식 예산 {:.0}ms)", h.port, dir.display(), if wt == 0 { "자동(코어-1)".to_string() } else { wt.to_string() }, gb);
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let c = line.trim().trim_start_matches('/');
        if c == "stop" {
            break;
        }
        if !c.is_empty() {
            h.command(c)
        }
    }
    h.stop();
    eprintln!("[serve] 저장하고 껐다");
}
