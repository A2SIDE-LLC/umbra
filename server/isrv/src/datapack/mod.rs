//! ---- isdpack ---- 1.13+ 데이터팩 (Umbra 1.16.5 서버 모드, `SrvVer::datapacks()`). 레인 문서: docs/lanes/isdpack.md
//!
//! 정품 1.16.5 대조 (난독 이름 — 공식 이름):
//! - abw PackRepository (a() 다시 찾기 = TreeMap 이름순 · a(Collection) 고르기 · d()/e() 고른 것 · b() 있는 것), abu Pack (이름·제목·설명·위치·source),
//!   abt FolderRepositorySource (`<세계>/datapacks` 의 zip 파일과 pack.mcmeta 있는 폴더 → "file/<이름>", source = pack.source.world),
//!   abz ServerPacksSource (내장 "vanilla", pack.source.builtin), abp PackMetadataSectionSerializer (description 없으면 오류, pack_format int),
//!   abi/abh Folder·FilePackResources, brk DataPackConfig (level.dat `DataPacks{Enabled, Disabled}`, 기본 Enabled [vanilla]),
//!   MinecraftServer.a(abw, brk, boolean) configurePackRepository ("Missing data pack" · "Found new data pack …, loading it automatically" ·
//!   "No datapacks selected, forcing vanilla") · a(Collection) reloadResources · xv ReloadCommand · wn DataPackCommand.
//! - 읽는 것: 태그(tags.rs) · 함수(v1122/function.rs 의 같은 실행 길 — 표만 여기서) · 조합법(recipe.rs) · 노획표(loot.rs) · 술어(pred.rs) · 발전 과제(advance.rs).
//!
//! 서버 속은 1.8 본문이라, 팩 내용의 1.16 이름은 v1165 표(평탄화·아이템·엔티티)로 1.8/1.12 번호에 맞춘다 — 1.8 에 없는 것은 건너뛰고 기록한다.

pub mod advance;
pub mod cmd16;
pub mod loot;
pub mod pred;
pub mod recipe;
pub mod res;
pub mod tags;
pub mod zip;

use crate::cmd_tr::{direct, err, ok, s, tr};
use crate::server::Server;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

/// 1.16.5 뿌리 명령 이름 → requires 권한 (정품 dc Commands 등록 — 전용 서버). 함수 읽기는 이 표로 권한·이름만 본다
pub(crate) const COMMANDS16: &[(&str, i32)] = &[
    ("advancement", 2), ("attribute", 2), ("execute", 2), ("bossbar", 2), ("clear", 2), ("clone", 2), ("data", 2), ("datapack", 2), ("debug", 3),
    ("defaultgamemode", 2), ("difficulty", 2), ("effect", 2), ("me", 0), ("enchant", 2), ("experience", 2), ("xp", 2), ("fill", 2), ("forceload", 2),
    ("function", 2), ("gamemode", 2), ("gamerule", 2), ("give", 2), ("help", 0), ("kick", 3), ("kill", 2), ("list", 0), ("locate", 2), ("locatebiome", 2),
    ("loot", 2), ("msg", 0), ("tell", 0), ("w", 0), ("particle", 2), ("playsound", 2), ("reload", 2), ("recipe", 2), ("say", 2), ("schedule", 2),
    ("scoreboard", 2), ("seed", 2), ("setblock", 2), ("spawnpoint", 2), ("setworldspawn", 2), ("spectate", 2), ("spreadplayers", 2), ("stopsound", 2),
    ("summon", 2), ("tag", 2), ("team", 2), ("teammsg", 0), ("tm", 0), ("teleport", 2), ("tp", 2), ("tellraw", 2), ("time", 2), ("title", 2), ("trigger", 0),
    ("weather", 2), ("worldborder", 2), ("ban-ip", 3), ("banlist", 3), ("ban", 3), ("deop", 3), ("op", 3), ("pardon", 3), ("pardon-ip", 3),
    ("save-all", 4), ("save-off", 4), ("save-on", 4), ("setidletimeout", 3), ("stop", 4), ("whitelist", 3),
];

/// 1.16.5 뿌리 명령의 권한 (없는 명령이면 None)
pub fn command16_level(name: &str) -> Option<i32> {
    COMMANDS16.iter().find(|(n, _)| *n == name).map(|(_, l)| *l)
}

/// abu Pack
pub struct Pack {
    pub id: String,
    pub files: res::Files,
    /// abu.e 제목 = abj.a() (폴더·zip 파일 이름, 내장은 "Default")
    pub title: String,
    /// abo 설명 (채팅 성분 JSON)
    pub desc: Value,
    pub format: i32,
    /// abx PackSource 번역 키
    pub source: &'static str,
}

impl Pack {
    /// abu.a(boolean) getChatLink: [이름 (출처)] — 켜졌으면 초록·꺼졌으면 빨강, 끼워 넣기 = 이름, 마우스 = 제목 + "\n" + 설명
    pub fn link(&self, enabled: bool) -> Value {
        let deco = json!({"translate": "pack.nameAndSource", "with": [{"text": self.id}, {"translate": self.source}], "color": "gray"});
        json!({
            "translate": "chat.square_brackets",
            "with": [deco],
            "color": if enabled { "green" } else { "red" },
            "insertion": escape_if_required(&self.id),
            "hoverEvent": {"action": "show_text", "contents": {"text": "", "extra": [{"text": self.title}, "\n", self.desc]}},
        })
    }
}

/// StringArgumentType.escapeIfRequired: 따옴표 없이 쓸 수 있는 글자(0-9 A-Z a-z _ - . +)뿐이면 그대로, 아니면 "…" (\\ · \" 이스케이프)
pub fn escape_if_required(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+')) {
        return s.to_string();
    }
    let mut o = String::from("\"");
    for c in s.chars() {
        if c == '\\' || c == '"' {
            o.push('\\');
        }
        o.push(c);
    }
    o.push('"');
    o
}

/// abp: pack.mcmeta 의 "pack" { description (필수, 채팅 성분), pack_format (int) }
fn read_meta(files: &res::Files, origin: &str) -> Option<(Value, i32)> {
    let raw = files.root("pack.mcmeta")?;
    let j: Value = match serde_json::from_slice(&raw) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[isrv] Couldn't load pack metadata ({origin}): {e}");
            return None;
        }
    };
    let p = j.get("pack")?;
    let Some(desc) = p.get("description").filter(|d| !d.is_null()) else {
        eprintln!("[isrv] Couldn't load pack metadata ({origin}): Invalid/missing description!");
        return None;
    };
    // afd.n(json, "pack_format"): 숫자가 아니면 JsonSyntaxException
    let Some(fmt) = p.get("pack_format").and_then(|v| v.as_i64()) else {
        eprintln!("[isrv] Couldn't load pack metadata ({origin}): Missing pack_format, expected to find an int");
        return None;
    };
    // nr.a.a(JsonElement): 글자면 글 성분
    let desc = match desc {
        Value::String(t) => json!({"text": t}),
        v => v.clone(),
    };
    Some((desc, fmt as i32))
}

/// abt.a + abz.a: 있는 팩 다시 찾기 (TreeMap = 이름순)
pub fn scan(world: &std::path::Path) -> BTreeMap<String, Pack> {
    let mut out = BTreeMap::new();
    // abz: 내장 vanilla (정품 jar 의 pack.mcmeta — "The default data for Minecraft", 그 버전 pack_format)
    out.insert(
        "vanilla".to_string(),
        Pack { id: "vanilla".into(), files: res::Files::Builtin, title: "Default".into(), desc: json!({"text": "The default data for Minecraft"}), format: crate::ver::current().pack_format().max(6), source: "pack.source.builtin" },
    );
    let dir = world.join("datapacks");
    if !dir.is_dir() {
        let _ = std::fs::create_dir_all(&dir);
    }
    let Ok(rd) = std::fs::read_dir(&dir) else { return out };
    let mut ents: Vec<_> = rd.flatten().collect();
    ents.sort_by_key(|e| e.file_name());
    for e in ents {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        // abt.a FileFilter: .zip 파일 · pack.mcmeta 가 있는 폴더
        let files = if p.is_file() && name.ends_with(".zip") {
            match zip::Zip::open(&p) {
                Some(z) => res::Files::Zip(Arc::new(z)),
                None => {
                    eprintln!("[isrv] Couldn't get pack info for: {}", p.display());
                    continue;
                }
            }
        } else if p.is_dir() && p.join("pack.mcmeta").is_file() {
            res::Files::Folder(p.clone())
        } else {
            continue;
        };
        let id = format!("file/{name}");
        match read_meta(&files, &id) {
            Some((desc, format)) => {
                out.insert(id.clone(), Pack { id, files, title: name, desc, format, source: "pack.source.world" });
            }
            None => eprintln!("[isrv] Couldn't find pack meta for pack {id}"),
        }
    }
    out
}

/// brk DataPackConfig (level.dat Data.DataPacks)
pub fn read_config(data: &crate::nbt::Compound) -> (Vec<String>, Vec<String>) {
    let strs = |c: &crate::nbt::Compound, k: &str| -> Vec<String> { c.list(k).iter().filter_map(|t| if let crate::nbt::Tag::Str(s) = t { Some(s.clone()) } else { None }).collect() };
    match data.get("DataPacks") {
        Some(crate::nbt::Tag::Compound(c)) => (strs(c, "Enabled"), strs(c, "Disabled")),
        // brk.a: 없으면 Enabled [vanilla], Disabled []
        _ => (vec!["vanilla".into()], vec![]),
    }
}

fn write_config(srv: &mut Server) {
    let enabled = srv.dpack.selected.clone();
    let disabled: Vec<String> = srv.dpack.available.keys().filter(|k| !enabled.contains(k)).cloned().collect();
    let mut c = crate::nbt::Compound::new();
    c.set("Enabled", crate::nbt::Tag::List(8, enabled.into_iter().map(crate::nbt::Tag::Str).collect()));
    c.set("Disabled", crate::nbt::Tag::List(8, disabled.into_iter().map(crate::nbt::Tag::Str).collect()));
    srv.level.data.set("DataPacks", crate::nbt::Tag::Compound(c));
    srv.dpack.disabled = srv.dpack.available.keys().filter(|k| !srv.dpack.selected.contains(k)).cloned().collect();
}

/// 한 번 읽은 팩 내용 중 서버 여기저기(조합·부수기·몹 죽음)에서 보는 것 — 서버 스레드 thread_local 로도 걸어 둔다
#[derive(Default)]
pub struct Active {
    /// 내장 vanilla 팩이 켜졌나 (꺼지면 정품처럼 내장 조합법·노획물도 없다)
    pub vanilla: bool,
    pub tags: tags::Tags,
    pub recipes: recipe::Book,
    pub loot: loot::Tables,
    pub preds: pred::Preds,
}

#[derive(Default)]
pub struct DataPacks {
    pub on: bool,
    pub available: BTreeMap<String, Pack>,
    /// 고른 팩 (아래 → 위, 뒤가 이김)
    pub selected: Vec<String>,
    /// level.dat 의 Disabled (다시 읽기 때 새 팩을 자동으로 켜지 않을 목록)
    pub disabled: Vec<String>,
    pub active: Arc<Active>,
    pub adv: advance::Book,
}

thread_local! {
    static ACTIVE: std::cell::RefCell<Option<Arc<Active>>> = const { std::cell::RefCell::new(None) };
}

/// 이 스레드(서버 틱 스레드)의 켠 데이터팩 내용 (1.13 아래 서버·읽기 전이면 None)
pub fn active() -> Option<Arc<Active>> {
    ACTIVE.with(|a| a.borrow().clone())
}

/// 1.16 접속에 보낼 태그 패킷 본문 (정품 1.16.5 rd — 접속 때 v1165 와이어가 쓴다). None = 내장 vanilla 그대로 (data/tags1165.bin)
static TAGS16: Mutex<Option<Arc<Vec<u8>>>> = Mutex::new(None);

pub fn tags_packet16() -> Option<Arc<Vec<u8>>> {
    TAGS16.lock().ok().and_then(|g| g.clone())
}

/// 1.8 본문 안에서 v1165 와이어에게 「이 태그 본문을 0x5B 로 보내라」 (S3F 채널 — 바깥으로는 안 나감)
pub const TAGS_CHANNEL: &str = "isrv:tags16";

/// MinecraftServer.a(abw, brk, false) configurePackRepository
pub fn configure(available: &BTreeMap<String, Pack>, enabled: &[String], disabled: &[String]) -> Vec<String> {
    let mut set: Vec<String> = Vec::new();
    for id in enabled {
        if available.contains_key(id) {
            if !set.contains(id) {
                set.push(id.clone());
            }
        } else {
            eprintln!("[isrv] Missing data pack {id}");
        }
    }
    for id in available.keys() {
        if !disabled.contains(id) && !set.contains(id) {
            eprintln!("[isrv] Found new data pack {id}, loading it automatically");
            set.push(id.clone());
        }
    }
    if set.is_empty() {
        eprintln!("[isrv] No datapacks selected, forcing vanilla");
        set.push("vanilla".into());
    }
    set
}

/// 서버 스레드에서 처음 한 번 (boot): level.dat DataPacks → 팩 고르기 → 읽기
pub fn boot(srv: &mut Server) {
    if !srv.props.ver.datapacks() {
        return;
    }
    srv.dpack.on = true;
    srv.dpack.available = scan(&srv.level.dir);
    let (en, dis) = read_config(&srv.level.data);
    srv.dpack.selected = configure(&srv.dpack.available, &en, &dis);
    write_config(srv);
    load(srv);
}

/// abw.a(Collection) setSelected: 있는 것만, 준 차례대로 (필수 팩 없음 — 1.16.5 vanilla 는 required=false)
fn set_selected(srv: &mut Server, ids: Vec<String>) {
    let mut v = Vec::new();
    for id in ids {
        if srv.dpack.available.contains_key(&id) && !v.contains(&id) {
            v.push(id);
        }
    }
    srv.dpack.selected = v;
}

/// 켠 팩 모두를 읽어 서버에 건다 (MinecraftServer.a(Collection) 의 vz.a(…) ServerResources 읽기 + 받은 뒤 처리)
pub fn load(srv: &mut Server) {
    let t0 = std::time::Instant::now();
    for id in &srv.dpack.selected {
        if let Some(p) = srv.dpack.available.get(id) {
            let want = srv.props.ver.pack_format();
            if p.format != want && p.files.root("pack.mcmeta").is_some() {
                // 정품 1.16.5 서버는 호환 안 되는 데이터팩도 그냥 읽는다 (abv PackCompatibility 는 화면 표시만) — isrv 는 기록만 남긴다
                eprintln!("[isrv] 데이터팩 {id}: pack_format {} (이 서버 {want}) — 정품처럼 그대로 읽음", p.format);
            }
        }
    }
    let packs: Vec<(&str, &res::Files)> = srv.dpack.selected.iter().filter_map(|id| srv.dpack.available.get(id).map(|p| (id.as_str(), &p.files))).collect();
    let mgr = res::Manager { packs };
    let vanilla = srv.dpack.selected.iter().any(|s| s == "vanilla");

    // 1) 함수 (vw: functions/**.mcfunction — 위 팩 것 하나)
    // ---- isdpack2 ---- 줄은 cmd13 디스패처로 미리 읽는다 (cy.a)
    let mut fmap: HashMap<String, Vec<cmd16::Pre>> = HashMap::new();
    for (ns, path) in mgr.list("functions", ".mcfunction") {
        let key = format!("{ns}:{}", &path["functions/".len()..path.len() - ".mcfunction".len()]);
        let Some((_, raw)) = mgr.top(&ns, &path) else { continue };
        let text = String::from_utf8_lossy(&raw);
        match cmd16::parse_lines(srv, &text) {
            Ok(lines) => {
                fmap.insert(key, lines);
            }
            Err(e) => eprintln!("[isrv] Failed to load function {key}\njava.util.concurrent.CompletionException: java.lang.IllegalArgumentException: {e}"),
        }
    }
    // 2) 태그 (aes TagManager: blocks·items·fluids·entity_types + vw 의 functions)
    let mut tg = tags::Tags::default();
    let r = tags::regs();
    for (k, kind) in tags::KINDS.iter().enumerate() {
        let dir = format!("tags/{kind}");
        let mut b: HashMap<String, tags::Builder> = HashMap::new();
        for (ns, path) in mgr.list(&dir, ".json") {
            let name = format!("{ns}:{}", &path[dir.len() + 1..path.len() - 5]);
            for (pack, raw) in mgr.all(&ns, &path) {
                let j: Value = match serde_json::from_slice(&raw) {
                    Ok(v) => v,
                    Err(e) => {
                        eprintln!("[isrv] Couldn't read {} tag list {name} from {ns}:{path} in data pack {pack}: {e}", kind.trim_end_matches('s'));
                        continue;
                    }
                };
                if !j.is_object() {
                    eprintln!("[isrv] Couldn't load {} tag list {name} from {ns}:{path} in data pack {pack} as it is empty or null", kind.trim_end_matches('s'));
                    continue;
                }
                if let Err(e) = b.entry(name.clone()).or_default().add_json(&j, pack) {
                    eprintln!("[isrv] Couldn't read {} tag list {name} from {ns}:{path} in data pack {pack}: {e}", kind.trim_end_matches('s'));
                }
            }
        }
        tg.sets[k] = if *kind == "functions" { tags::resolve(kind, b, &|n| fmap.contains_key(n)) } else { tags::resolve(kind, b, &|n| r.has(kind, n)) };
    }
    // 3) 술어·노획표·조합법 (acj: 위 팩 것 하나 — "Couldn't parse data file")
    let preds = pred::load(&mgr);
    let loot = loot::load(&mgr);
    let recipes = recipe::load(&mgr, &tg);
    let adv = advance::load(&mgr);
    let ftags: HashMap<String, Vec<String>> = tg.sets[4].map.clone();
    let nf = fmap.len();
    crate::v1122::function::install16(srv, fmap, ftags);
    let act = Arc::new(Active { vanilla, tags: tg, recipes, loot, preds });
    srv.dpack.active = act.clone();
    srv.dpack.adv = adv;
    ACTIVE.with(|a| *a.borrow_mut() = Some(act.clone()));
    let pk = Arc::new(act.tags.packet());
    if let Ok(mut g) = TAGS16.lock() {
        *g = Some(pk.clone());
    }
    eprintln!(
        "[isrv] 데이터팩 {} 개 [{}] — 함수 {nf} · 태그 {} · 조합법 {} (건너뜀 {}) · 노획표 {} · 술어 {} · 발전 과제 {} ({} ms)",
        srv.dpack.selected.len(),
        srv.dpack.selected.join(", "),
        act.tags.sets.iter().map(|s| s.map.len()).sum::<usize>(),
        act.recipes.count(),
        act.recipes.skipped.len(),
        act.loot.map.len(),
        act.preds.map.len(),
        srv.dpack.adv.list.len(),
        t0.elapsed().as_millis()
    );
}

/// 접속한 1.16 플레이어에게 태그 다시 보내기 (PlayerList.t reloadResources 의 ClientboundUpdateTagsPacket)
fn resend(srv: &mut Server) {
    let Some(pk) = tags_packet16() else { return };
    for i in 0..srv.players.len() {
        if srv.players[i].joined {
            let mut o = crate::proto::Out::id(0x3F);
            o.string(TAGS_CHANNEL).bytes(&pk);
            srv.players[i].conn.send(o);
            crate::flat::send_recipes(srv, i); // ---- isflat ---- 절단 조합법도 다시 (reloadResources 의 ClientboundUpdateRecipesPacket)
        }
    }
    // PlayerList.t: 발전 과제 다시 (advance.rs — 플레이어 진행은 팩 이름으로 들고 있어 그대로)
    advance::reloaded(srv);
}

/// MinecraftServer.a(Collection) reloadResources — 고른 팩 바꾸고 다시 읽기 · level.dat 의 DataPacks 다시 쓰기
pub fn reload_with(srv: &mut Server, ids: Vec<String>) {
    if !srv.dpack.on {
        return;
    }
    // abw.a(): 다시 찾기 (고른 것은 이름으로 다시 잇는다)
    srv.dpack.available = scan(&srv.level.dir);
    set_selected(srv, ids);
    write_config(srv);
    // PlayerList.h(): 플레이어 저장 (정품 reload 는 먼저 저장한다 — isrv 는 자동 저장 길에 맡김, 미확인)
    load(srv);
    resend(srv);
}

/// v1122::function::reload 가 1.13+ 에서 부르는 것 (/reload 와 같음)
pub fn reload(srv: &mut Server) {
    let ids = reload_ids(srv);
    reload_with(srv, ids);
}

/// xv.a(abw, cyn, Collection): 다시 찾은 뒤 지금 고른 것 + Disabled 에 없는 새 팩
fn reload_ids(srv: &mut Server) -> Vec<String> {
    srv.dpack.available = scan(&srv.level.dir);
    let mut v = srv.dpack.selected.clone();
    for id in srv.dpack.available.keys() {
        if !srv.dpack.disabled.contains(id) && !v.contains(id) {
            v.push(id.clone());
        }
    }
    v
}

/// xv ReloadCommand: "commands.reload.success" (운영자 알림) → 다시 읽기
pub fn reload_command(srv: &mut Server, a: &[&str]) -> Vec<String> {
    if !a.is_empty() {
        return vec![err("command.unknown.argument", &[])];
    }
    let out = vec![ok("commands.reload.success", &[])];
    reload(srv);
    out
}

/// StringArgumentType.string(): 따옴표 글 또는 따옴표 없는 낱말 — 옛 명령 길은 빈칸으로 잘라 오므로 다시 붙여 읽는다
fn read_string(a: &[&str], i: usize) -> Option<(String, usize)> {
    let first = *a.get(i)?;
    if let Some(q) = first.chars().next().filter(|c| *c == '"' || *c == '\'') {
        let mut acc = first[1..].to_string();
        let mut j = i;
        loop {
            if acc.ends_with(q) && !acc.ends_with(&format!("\\{q}")) {
                acc.pop();
                let un = acc.replace(&format!("\\{q}"), &q.to_string()).replace("\\\\", "\\");
                return Some((un, j + 1));
            }
            j += 1;
            acc.push(' ');
            acc.push_str(a.get(j)?);
        }
    }
    Some((first.to_string(), i + 1))
}

/// wn DataPackCommand (권한 2): list [available|enabled] · enable <이름> [first|last|before <있는 것>|after <있는 것>] · disable <이름>
pub fn command(srv: &mut Server, _me: Option<usize>, a: &[&str]) -> Vec<String> {
    if !srv.dpack.on {
        return vec![err("commands.generic.notFound", &[])];
    }
    match a.first().copied() {
        Some("list") => match a.get(1).copied() {
            None => {
                let mut o = list_enabled(srv);
                o.extend(list_available(srv));
                o
            }
            Some("available") if a.len() == 2 => list_available(srv),
            Some("enabled") if a.len() == 2 => list_enabled(srv),
            _ => vec![err("command.unknown.argument", &[])],
        },
        Some("enable") => {
            let Some((name, next)) = read_string(a, 1) else { return vec![err("command.unknown.command", &[])] };
            if let Err(e) = pick(srv, &name, true) {
                return vec![e];
            }
            let mut list = srv.dpack.selected.clone();
            match a.get(next).copied() {
                // abu.b.a(list, pack, …, false): 위(TOP) 팩은 고정 팩 아래 맨 끝 — 고정 팩이 없어 끝에 붙는다
                None | Some("last") if a.len() <= next + 1 => list.push(name.clone()),
                Some("first") if a.len() == next + 1 => list.insert(0, name.clone()),
                Some(w @ ("before" | "after")) => {
                    let Some((ex, end)) = read_string(a, next + 1) else { return vec![err("command.unknown.command", &[])] };
                    if end != a.len() {
                        return vec![err("command.unknown.argument", &[])];
                    }
                    // a(var0x, "existing", false): 켜진 팩이어야
                    if let Err(e) = pick(srv, &ex, false) {
                        return vec![e];
                    }
                    let at = list.iter().position(|x| *x == ex).unwrap_or(0);
                    list.insert(if w == "after" { at + 1 } else { at }, name.clone());
                }
                _ => return vec![err("command.unknown.argument", &[])],
            }
            let link = srv.dpack.available[&name].link(true);
            let out = vec![ok("commands.datapack.modify.enable", &[link])];
            reload_with(srv, list);
            out
        }
        Some("disable") => {
            let Some((name, next)) = read_string(a, 1) else { return vec![err("command.unknown.command", &[])] };
            if next != a.len() {
                return vec![err("command.unknown.argument", &[])];
            }
            if let Err(e) = pick(srv, &name, false) {
                return vec![e];
            }
            let mut list = srv.dpack.selected.clone();
            list.retain(|x| *x != name);
            let link = srv.dpack.available[&name].link(true);
            let out = vec![ok("commands.datapack.modify.disable", &[link])];
            reload_with(srv, list);
            out
        }
        None => vec![err("command.unknown.command", &[])],
        _ => vec![err("command.unknown.argument", &[])],
    }
}

/// wn.a(ctx, name, enable): 없으면 unknown, 켜려는데 켜졌으면 enable.failed, 끄려는데 꺼졌으면 disable.failed
fn pick(srv: &Server, name: &str, enable: bool) -> Result<(), String> {
    if !srv.dpack.available.contains_key(name) {
        return Err(err("commands.datapack.unknown", &[s(name)]));
    }
    let on = srv.dpack.selected.iter().any(|x| x == name);
    if enable && on {
        return Err(err("commands.datapack.enable.failed", &[s(name)]));
    }
    if !enable && !on {
        return Err(err("commands.datapack.disable.failed", &[s(name)]));
    }
    Ok(())
}

/// ns.b(Collection, Function) formatList: 하나면 그것, 여럿이면 회색 ", " 로 잇기
fn join_links(v: Vec<Value>) -> Value {
    match v.len() {
        0 => json!({"text": ""}),
        1 => v.into_iter().next().unwrap_or(Value::Null),
        _ => {
            let mut extra = Vec::new();
            for (k, x) in v.into_iter().enumerate() {
                if k > 0 {
                    extra.push(json!({"text": ", ", "color": "gray"}));
                }
                extra.push(x);
            }
            json!({"text": "", "extra": extra})
        }
    }
}

/// wn.c(db): 다시 찾고 켠 것 — sendSuccess(…, false) (보낸 사람에게만). (성분, 수)
pub(crate) fn enabled_comp(srv: &mut Server) -> (Value, usize) {
    srv.dpack.available = scan(&srv.level.dir);
    let sel: Vec<&Pack> = srv.dpack.selected.iter().filter_map(|id| srv.dpack.available.get(id)).collect();
    if sel.is_empty() {
        return (tr("commands.datapack.list.enabled.none", &[]), 0);
    }
    let n = sel.len();
    let links = join_links(sel.iter().map(|p| p.link(true)).collect());
    (tr("commands.datapack.list.enabled.success", &[s(n), links]), n)
}

/// wn.b(db): 다시 찾고 있는 것 중 안 켠 것 (이름순)
pub(crate) fn available_comp(srv: &mut Server) -> (Value, usize) {
    srv.dpack.available = scan(&srv.level.dir);
    let rest: Vec<&Pack> = srv.dpack.available.values().filter(|p| !srv.dpack.selected.contains(&p.id)).collect();
    if rest.is_empty() {
        return (tr("commands.datapack.list.available.none", &[]), 0);
    }
    let n = rest.len();
    let links = join_links(rest.iter().map(|p| p.link(false)).collect());
    (tr("commands.datapack.list.available.success", &[s(n), links]), n)
}

fn list_enabled(srv: &mut Server) -> Vec<String> {
    vec![direct(enabled_comp(srv).0)]
}

fn list_available(srv: &mut Server) -> Vec<String> {
    vec![direct(available_comp(srv).0)]
}

/// 매 틱 (1.13+): 함수 틱(vx.d)은 v1122::function::tick16 · 발전 과제 tick/위치/인벤토리 조건 (advance.rs)
pub fn tick(srv: &mut Server) {
    if !srv.dpack.on {
        return;
    }
    loot::set_world(srv);
    crate::v1122::function::tick16(srv);
    // ---- iscmd2 ---- 오버월드 tickTime 의 TimerQueue (/schedule) — 함수 틱 다음
    if srv.world.dim == 0 {
        crate::cmd13::c16w::schedule_tick(srv);
    }
}

/// 틱 끝 쪽 (플레이어 갱신 뒤): 발전 과제
pub fn tick_players(srv: &mut Server) {
    if !srv.dpack.on {
        return;
    }
    advance::tick(srv);
}

/// 서버 API: 함수 하나(`ns:path`) 또는 태그(`#ns:path`)를 서버 권한 2 로 돌린다 — 돌린 명령 수 (플러그인·iscmd 용)
pub fn run_function(srv: &mut Server, id: &str) -> Result<i32, String> {
    let fns = crate::v1122::function::resolve16(srv, id).map_err(|e| crate::cmd_tr::plain(&e))?;
    let (x, y, z) = srv.level.spawn();
    let mut n = 0;
    for k in fns {
        n += crate::v1122::function::run(srv, &k, crate::v1122::function::Sender { me: None, src: (x as f64, y as f64, z as f64) });
    }
    Ok(n)
}

#[cfg(test)]
mod tests;
