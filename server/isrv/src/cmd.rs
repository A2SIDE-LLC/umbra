//! 명령 (정품 ServerCommandManager bd + CommandHandler j + CommandBase i).
//! 결과 줄은 부른 사람 채팅(또는 로그)으로. 이 파일은 공통(좌표·권한·디스패치·탭완성·/help)과
//! 예전부터 있던 명령을 들고, 나머지는 cmd_*.rs 로 나눴다:
//! cmd_perm(운영), cmd_build(setblock/fill/clone), cmd_item(effect/enchant/give/summon/replaceitem),
//! cmd_run(execute/testfor/…), cmd_full(testforblocks/trigger/debug/save-on/off/ban-ip/pardon-ip/
//! setidletimeout/publish/achievement/stats), scoreboard, worldborder.

use crate::nbt::Tag;
use crate::proto::Out;
use crate::server::Server;

/// (이름, 권한 레벨, usage) — 정품 bd 가 등록하는 순서와 이름 그대로.
/// usage 는 en_US.lang 의 `commands.*.usage` 값을 그대로 옮긴 것 (클라가 번역하던 문자열).
pub const COMMANDS: &[(&str, i32, &str)] = &[
    ("time", 2, "/time <set|add|query> <value>"),
    ("gamemode", 2, "/gamemode <mode> [player]"),
    ("difficulty", 2, "/difficulty <new difficulty>"),
    ("defaultgamemode", 2, "/defaultgamemode <mode>"),
    ("kill", 2, "/kill [player|entity]"),
    ("toggledownfall", 2, "/toggledownfall"),
    ("weather", 2, "/weather <clear|rain|thunder> [duration in seconds]"),
    ("xp", 2, "/xp <amount> [player] OR /xp <amount>L [player]"),
    ("tp", 2, "/tp [target player] <destination player> OR /tp [target player] <x> <y> <z> [<y-rot> <x-rot>]"),
    ("give", 2, "/give <player> <item> [amount] [data] [dataTag]"),
    ("replaceitem", 2, "/replaceitem <entity|block> ..."),
    ("stats", 2, "/stats <entity|block> ..."),
    ("effect", 2, "/effect <player> <effect> [seconds] [amplifier] [hideParticles] OR /effect <player> clear"),
    ("enchant", 2, "/enchant <player> <enchantment ID> [level]"),
    ("particle", 2, "/particle <name> <x> <y> <z> <xd> <yd> <zd> <speed> [count] [mode]"),
    ("me", 0, "/me <action ...>"),
    // 정품 lf.a: 싱글(비전용)에서는 seed 를 아무나 쓸 수 있다
    ("seed", 0, "/seed"),
    ("help", 0, "/help [page|command name]"),
    ("debug", 3, "/debug <start|stop>"),
    ("tell", 0, "/tell <player> <private message ...>"),
    ("say", 1, "/say <message ...>"),
    ("spawnpoint", 2, "/spawnpoint [player] [<x> <y> <z>]"),
    ("setworldspawn", 2, "/setworldspawn [<x> <y> <z>]"),
    ("gamerule", 2, "/gamerule <rule name> [value]"),
    ("clear", 2, "/clear [player] [item] [data] [maxCount] [dataTag]"),
    ("testfor", 2, "/testfor <player> [dataTag]"),
    ("spreadplayers", 2, "/spreadplayers <x> <z> <spreadDistance> <maxRange> <respectTeams true|false> <player ...>"),
    ("playsound", 2, "/playsound <sound> <player> [x] [y] [z] [volume] [pitch] [minimumVolume]"),
    ("scoreboard", 2, "/scoreboard <objectives|players|teams> ..."),
    ("execute", 2, "/execute <entity> <x> <y> <z> <command> OR /execute <entity> <x> <y> <z> detect <x> <y> <z> <block> <data> <command>"),
    ("trigger", 0, "/trigger <objective> <add|set> <value>"),
    ("achievement", 2, "/achievement <give|take> <stat_name|*> [player]"),
    ("summon", 2, "/summon <EntityName> [x] [y] [z] [dataTag]"),
    ("setblock", 2, "/setblock <x> <y> <z> <TileName> [dataValue] [oldBlockHandling] [dataTag]"),
    ("fill", 2, "/fill <x1> <y1> <z1> <x2> <y2> <z2> <TileName> [dataValue] [oldBlockHandling] [dataTag]"),
    ("clone", 2, "/clone <x1> <y1> <z1> <x2> <y2> <z2> <x> <y> <z> [maskMode] [cloneMode]"),
    ("testforblocks", 2, "/testforblocks <x1> <y1> <z1> <x2> <y2> <z2> <x> <y> <z> [mode]"),
    ("blockdata", 2, "/blockdata <x> <y> <z> <dataTag>"),
    ("testforblock", 2, "/testforblock <x> <y> <z> <TileName> [dataValue] [dataTag]"),
    ("tellraw", 2, "/tellraw <player> <raw json message>"),
    ("worldborder", 2, "/worldborder <set|center|damage|warning|get|add> ..."),
    ("title", 2, "/title <player> <title|subtitle|clear|reset|times> ..."),
    ("entitydata", 2, "/entitydata <entity> <dataTag>"),
    // ---- isrv12 ---- 1.12.2 cr CommandLocate (1.12 서버만 — ver::COMMANDS_112_ONLY)
    ("locate", 2, "/locate <feature>"),
    // ---- isrv12b ---- 1.12.2 br CommandAdvancement
    ("advancement", 2, "/advancement <grant|revoke|test> <player> ..."),
    ("recipe", 2, "/recipe <give|take> [player] <name|*>"),
    // ---- isrv12c ---- 1.12.2 ci·da·dr·dt
    ("function", 2, "/function <name> [if <selector>|unless <selector>]"),
    ("reload", 3, "/reload"),
    // ---- isdpack ---- 1.13+ wn DataPackCommand (권한 2) — 1.13 디스패처(iscmd)가 붙기 전 임시 (ver::COMMANDS_113_ONLY)
    ("datapack", 2, "/datapack <list|enable|disable> ..."),
    ("stopsound", 2, "/stopsound <player> [source] [sound]"),
    ("teleport", 2, "/teleport <target> <x> <y> <z> [<y-rot> <x-rot>]"),
    ("op", 3, "/op <player>"),
    ("deop", 3, "/deop <player>"),
    ("stop", 4, "/stop"),
    ("save-all", 4, "/save-all"),
    ("save-off", 4, "/save-off"),
    ("save-on", 4, "/save-on"),
    ("ban-ip", 3, "/ban-ip <address|name> [reason ...]"),
    ("pardon-ip", 3, "/pardon-ip <address>"),
    ("ban", 3, "/ban <name> [reason ...]"),
    ("banlist", 3, "/banlist [ips|players]"),
    ("pardon", 3, "/pardon <name>"),
    ("kick", 3, "/kick <player> [reason ...]"),
    ("list", 0, "/list"),
    ("whitelist", 3, "/whitelist <on|off|list|add|remove|reload>"),
    ("setidletimeout", 3, "/setidletimeout <Minutes until kick>"),
    ("publish", 0, "/publish"),
];

/// 별칭 (정품 k.b(): tell→w,msg · help→?)
pub const ALIASES: &[(&str, &str)] = &[("tell", "w"), ("tell", "msg"), ("help", "?")];

/// 명령을 보낸 자리 (정품 ICommandSender.c()/d())
pub type Src = (f64, f64, f64);

thread_local! {
    /// ---- onecmd ---- 보낸 사람 블록 자리(m.c() getPosition) 가 floor(src) 와 다를 때 (엔티티 pk.c / 명령 블록 수레 vc.c = cj(x, y+0.5, z)).
    /// (그때의 src, 블록 자리) — src 가 같을 때만 쓴다 (execute 는 자기 자리 cj(x,y,z) 를 새 src 로 넘기므로 저절로 빠진다)
    static BLOCK_BASE: std::cell::Cell<Option<(Src, (f64, f64, f64))>> = const { std::cell::Cell::new(None) };
}

thread_local! {
    /// ---- onecmd ---- 플레이어가 아닌 보낸이의 m.e_() 이름 (명령 블록·수레 adc.l = CustomName 기본 "@", execute 의 대상 이름). 없으면 콘솔 "Server"
    static SENDER: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

pub fn with_sender<R>(name: &str, f: impl FnOnce() -> R) -> R {
    let old = SENDER.with(|s| s.replace(Some(name.to_string())));
    let r = f();
    SENDER.with(|s| *s.borrow_mut() = old);
    r
}

/// m.e_(): 플레이어면 이름, 아니면 with_sender 로 정한 이름, 없으면 "Server"
pub fn sender_label(srv: &Server, me: Option<usize>) -> String {
    match me {
        Some(i) => srv.players[i].name.clone(),
        None => SENDER.with(|s| s.borrow().clone()).unwrap_or_else(|| "Server".into()),
    }
}

/// 블록 좌표 명령·선택자의 기준 자리 = 보낸 사람 m.c() (기본 floor(src))
pub fn block_base(src: Src) -> (f64, f64, f64) {
    match BLOCK_BASE.with(|b| b.get()) {
        Some((s, b)) if s == src => b,
        _ => (src.0.floor(), src.1.floor(), src.2.floor()),
    }
}

/// 엔티티가 보낸 명령: 블록 기준 = cj(x, y + 0.5, z) (pk.c / vc.c / lf.c)
pub fn with_entity_base<R>(src: Src, f: impl FnOnce() -> R) -> R {
    let old = BLOCK_BASE.with(|b| b.replace(Some((src, (src.0.floor(), (src.1 + 0.5).floor(), src.2.floor())))));
    let r = f();
    BLOCK_BASE.with(|b| b.set(old));
    r
}

pub fn mode_of(s: &str) -> Option<i32> {
    // ah.h: 이름·한 글자, 그 밖엔 숫자 0..2 (관전은 이름만 — adp.a(a(s,0,values.length-2)))
    Some(match s.to_ascii_lowercase().as_str() {
        "survival" | "s" => 0,
        "creative" | "c" => 1,
        "adventure" | "a" => 2,
        "spectator" | "sp" => 3,
        // 정품 h(): 숫자는 0..2 만 (관전은 이름만)
        "0" => 0,
        "1" => 1,
        "2" => 2,
        _ => return None,
    })
}

/// 좌표 하나 (~ 상대). 정품 CommandBase.b(double, String, boolean)
pub fn coord(base: f64, s: &str, center: bool) -> Option<f64> {
    if let Some(r) = s.strip_prefix('~') {
        let d = if r.is_empty() { 0.0 } else { r.parse::<f64>().ok()? };
        Some(base + d)
    } else {
        let v: f64 = s.parse().ok()?;
        // CommandBase.parseDouble(…, centerBlock): 정수가 아니고 절대값이면 +0.5 (x/z)
        Some(if center && !s.contains('.') { v + 0.5 } else { v })
    }
}

pub fn coord_rel(base: f64, s: &str, center: bool) -> Result<f64, String> {
    coord(base, s, center).ok_or_else(|| format!("'{s}' is not a valid number"))
}

/// Java 의 Double.toString 과 같은 모양 (1.0, 0.5, 6.0E7 …). 명령 오류 문구의 %s 자리.
/// 근사: 아주 큰/작은 값의 지수 표기 자릿수는 Rust 의 최단 표현을 따른다.
pub fn jnum(v: f64) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0.0".into() } else { "0.0".into() };
    }
    let a = v.abs();
    if (1e-3..1e7).contains(&a) {
        let s = format!("{v}");
        if s.contains('.') { s } else { format!("{s}.0") }
    } else {
        // Rust: "6e7" / "1.5e-7" → Java: "6.0E7" / "1.5E-7"
        let s = format!("{v:e}");
        let (m, e) = s.split_once('e').unwrap_or((s.as_str(), "0"));
        let m = if m.contains('.') { m.to_string() } else { format!("{m}.0") };
        format!("{m}E{e}")
    }
}

/// Java Float.toString (1e-3 ≤ |v| < 1e7 는 최단 십진, 그 밖은 jnum 처럼 지수) — f32 최단 표현
pub fn jfloat(v: f32) -> String {
    let a = v.abs();
    if v.is_finite() && v != 0.0 && (1e-3..1e7).contains(&a) {
        let s = format!("{v}");
        if s.contains('.') { s } else { format!("{s}.0") }
    } else if v.is_finite() && v != 0.0 {
        let s = format!("{v:e}");
        let (m, e) = s.split_once('e').unwrap_or((s.as_str(), "0"));
        let m = if m.contains('.') { m.to_string() } else { format!("{m}.0") };
        format!("{m}E{e}")
    } else {
        jnum(v as f64)
    }
}

/// Java String.format("%.Nf", d) (자바 8 Formatter): Double.toString 의 최단 자릿수를 HALF_UP 으로 자른다
/// (예: 0.15 → "0.2", 2.5 → "3" — 이진값 반올림이 아니다). Locale 소수점은 '.' 로 본다.
pub fn jfixed(v: f64, prec: usize) -> String {
    if !v.is_finite() {
        return if v.is_nan() { "NaN".into() } else if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    let neg = v.is_sign_negative() && v != 0.0;
    // Rust Display = 최단 왕복 자릿수, 지수 없음
    let s = format!("{}", v.abs());
    let (ip, fp) = s.split_once('.').unwrap_or((s.as_str(), ""));
    let mut digits: Vec<u8> = ip.bytes().chain(fp.bytes()).map(|b| b - b'0').collect();
    let int_len = ip.len();
    let keep = int_len + prec;
    while digits.len() < keep {
        digits.push(0);
    }
    let round_up = digits.len() > keep && digits[keep] >= 5;
    digits.truncate(keep);
    let mut int_len = int_len;
    if round_up {
        let mut k = keep;
        loop {
            if k == 0 {
                digits.insert(0, 1);
                int_len += 1;
                break;
            }
            k -= 1;
            if digits[k] == 9 {
                digits[k] = 0;
            } else {
                digits[k] += 1;
                break;
            }
        }
    }
    let txt: String = digits.iter().map(|d| (d + b'0') as char).collect();
    let (i, f) = txt.split_at(int_len);
    let i = i.trim_start_matches('0');
    let i = if i.is_empty() { "0" } else { i };
    let body = if prec == 0 { i.to_string() } else { format!("{i}.{f}") };
    let zero = body.bytes().all(|b| b == b'0' || b == b'.');
    if neg && !zero { format!("-{body}") } else if neg { format!("-{body}") } else { body }
}

/// 명령을 보낸 자리: 플레이어면 그 자리, 콘솔·커맨드 블록이면 세계 스폰/블록 자리
pub fn source(srv: &Server, me: Option<usize>) -> Src {
    me.map(|i| (srv.players[i].x, srv.players[i].y, srv.players[i].z)).unwrap_or_else(|| {
        let (x, y, z) = srv.level.spawn();
        (x as f64 + 0.5, y as f64, z as f64 + 0.5)
    })
}

/// 정품 ICommandSender.a(n.a.b/c/d, int) — AffectedBlocks/Entities/Items.
/// 정품은 0 도 그대로 적으므로 "적었다" 표시를 같이 남긴다 (부르지 않은 종류는 건드리지 않는다).
pub fn set_count(srv: &mut Server, kind: usize, n: i32) {
    srv.stat_counts[kind] = n;
    srv.stat_set[kind] = true;
}

/// 정품 ICommandSender.a(n.a.e, int) — QueryResult
pub fn set_query(srv: &mut Server, n: i32) {
    srv.stat_query = Some(n);
}

/// 정품 CommandHandler(j).a 의 SUCCESS_COUNT (선택자 전개면 성공한 실행 수)
pub fn set_success(srv: &mut Server, n: i32) {
    srv.stat_success = Some(n);
}

/// 실패로 친 줄 (커맨드 블록 SuccessCount·execute 판정에만 쓴다)
pub fn failed(lines: &[String]) -> bool {
    fn bad(l: &str) -> bool {
        // 번역 키로 바꾼 줄: CommandException(빨강)만 실패 (cmd_tr)
        match crate::cmd_tr::parse(l) {
            crate::cmd_tr::Line::Err(_) => return true,
            crate::cmd_tr::Line::Notify { .. } | crate::cmd_tr::Line::Direct(_) => return false,
            crate::cmd_tr::Line::Plain(_) => {}
        }
        // 성공인데 접두어가 겹치는 것들
        if l.contains("is in range") || l.starts_with("Successfully") || l.starts_with("Storing ") || l.starts_with("Saved the world") || l.starts_with("Set ") {
            return false;
        }
        if l.starts_with("Score ") && l.contains("NOT") {
            return true;
        }
        const BAD: &[&str] = &[
            "Usage:", "§c", "That player cannot be found", "That entity cannot be found", "Invalid", "There is no such", "Cannot ", "Could not ", "No blocks", "No objective", "Failed to ",
            "All invocations failed", "Too many blocks", "Source and destination", "The block couldn", "The target", "The data tag", "Unknown effect", "You can't", "An objective",
            "The name", "The display name", "Operation", "Couldn't", "No ", "Unable to", "You have entered", "You are not", "Score ", "No team", "Team ", "Trigger ",
            "The objective", "The selected", "Player ", "Block at ", "Saving failed", "Can't stop", "Only players", "Unknown command", "Data tag parsing failed", "Missing",
        ];
        BAD.iter().any(|b| l.starts_with(b))
    }
    lines.iter().any(|l| bad(l))
}

/// 정품 i.a(m, k, key, args) → bd.a(m, k, flags, key, args) 를 부르는 명령들 (성공 메시지를
/// 다른 op 에게도 보낸다). 위 목록은 정품 클래스에서 `a(m, this,` 를 부르는 명령만 추린 것이다.
/// 여기 없는 명령(help·say·me·tell·list·banlist·seed·execute)은 정품도 직접 보낸다.
pub const NOTIFY: &[&str] = &[
    "achievement", "ban-ip", "ban", "blockdata", "clear", "clone", "debug", "defaultgamemode", "deop", "difficulty", "effect", "enchant", "entitydata", "fill", "gamemode",
    "gamerule", "give", "kick", "kill", "op", "pardon", "pardon-ip", "particle", "playsound", "publish", "replaceitem", "save-all", "save-off", "save-on", "scoreboard",
    "setblock", "setidletimeout", "setworldspawn", "spawnpoint", "spreadplayers", "stats", "stop", "summon", "testforblock", "testforblocks", "testfor", "time", "title",
    "toggledownfall", "tp", "trigger", "weather", "whitelist", "worldborder", "xp",
];

/// 채팅 한 줄을 원문 JSON 으로 한 사람에게 (색·기울임이 붙은 translate)
/// ---- iscmd2 ---- i.b(m, String[], int, boolean) getChatComponentFromNthArg 의 꼴: 빈 글 성분에 낱말과 " " 를 형제로
/// (정품 1.8.9 서버 /say hi → {"extra":["hi"],"text":""}). 선택자를 이름으로 바꾸는 갈래는 미확인(글자 그대로)
pub fn nth_arg_comp(words: &[&str]) -> serde_json::Value {
    let mut extra = Vec::new();
    for (k, w) in words.iter().enumerate() {
        if k > 0 {
            extra.push(serde_json::Value::String(" ".into()));
        }
        extra.push(serde_json::Value::String((*w).to_string()));
    }
    serde_json::json!({"text": "", "extra": extra})
}

pub fn send_json(srv: &Server, i: usize, json: &str) {
    let mut o = Out::id(0x02);
    // ---- iscmd ---- 1.16 ServerPlayerEntity.sendMessage(c, uuid) = ChatType.SYSTEM(1).
    // ---- iscmd2 ---- 1.8 lf.a(eu)·lf.b(eu) addChatMessage → new fy(eu) = fy(eu, 1) (S02 위치 1)·1.12 SPacketChat(itc) 도 1 — 정품 1.8.9·1.12.2 서버 봇 대조로 확인
    let _ = srv;
    o.string(json).i8(1);
    srv.players[i].conn.send(o);
}

/// notifyOperators: 성공 줄을 다른 op 에게 회색 기울임 "[이름: 메시지]" 로 보내고,
/// logAdminCommands 면 로그에 남긴다. 보낸 사람 메시지는 sendCommandFeedback 이 꺼져 있으면 안 보낸다.
pub fn notify_ops(srv: &mut Server, from: Option<usize>, cmd: &str, line: &str) {
    let label = match from {
        Some(i) => srv.players[i].name.clone(),
        None => "@".into(),
    };
    notify_ops_as(srv, from, &label, cmd, line);
}

/// 서버 콘솔(MinecraftServer)이 보낸 명령: bd.java:85 `☃ instanceof MinecraftServer && r()` (broadcast-console-to-ops) 일 때만,
/// 이름 "Server" (MinecraftServer.e_()), u_() = 겉세계 sendCommandFeedback
pub fn notify_ops_console(srv: &mut Server, cmd: &str, line: &str) {
    if !srv.props.broadcast_console || !srv.level.rule_bool("sendCommandFeedback") {
        return;
    }
    notify_ops_as(srv, None, "Server", cmd, line);
}

pub(crate) fn notify_ops_as(srv: &mut Server, from: Option<usize>, label: &str, cmd: &str, line: &str) {
    notify_ops_send(srv, from, label, cmd, line, true);
}

/// ---- onecmd ---- bd.a 에서 보낸이의 u_() 가 거짓(명령 블록·수레·execute 의 commandBlockOutput 꺼짐)이면 op 에게는 안 보내도
/// `m != 서버 && logAdminCommands` 면 서버 로그에는 "[이름: …]" 이 남는다 (정품 대조 tools/onecmd d)
pub(crate) fn notify_ops_send(srv: &mut Server, from: Option<usize>, label: &str, cmd: &str, line: &str, send: bool) {
    let label = label.to_string();
    // bd.a: `!m.u_()` 면 아무에게도 안 보낸다. 플레이어의 u_() = sendCommandFeedback,
    // 커맨드 블록은 commandBlockOutput (부르는 쪽이 이미 거른다).
    let feedback = srv.level.rule_bool("sendCommandFeedback");
    // ---- onecmd ---- 안 보내도 아래 로그(bd.java:94)는 남긴다
    let send = send && !(from.is_some() && !feedback);
    // 번역 키 줄: 알림(N)만 op 에게 간다 — 오류·직접 보낸 줄은 bd.a 를 지나지 않는다
    let inner: serde_json::Value = match crate::cmd_tr::parse(line) {
        crate::cmd_tr::Line::Notify { json, .. } => serde_json::from_str(json).unwrap_or(serde_json::Value::Null),
        crate::cmd_tr::Line::Err(_) | crate::cmd_tr::Line::Direct(_) => return,
        crate::cmd_tr::Line::Plain(p) => {
            if !NOTIFY.contains(&cmd) {
                return;
            }
            serde_json::Value::String(p.to_string())
        }
    };
    // ---- iscmd ---- 1.16 db.a broadcastToAdmins: 보낸 이 이름은 getDisplayName() 성분, 받는 이는 op 면 누구나 (명령 권한 안 봄)
    let v16 = srv.props.ver.brigadier();
    let label_c = match from {
        Some(i) if v16 && i < srv.players.len() => crate::cmd13::name_comp(srv, crate::cmd_sel::Target::Player(i)),
        _ if v16 => serde_json::json!({"text": label}),
        _ => serde_json::Value::String(label.clone()),
    };
    let json = serde_json::json!({"translate": "chat.type.admin", "with": [label_c, inner], "color": "gray", "italic": true}).to_string();
    for j in 0..srv.players.len() {
        if !send {
            break;
        }
        // bd.java:83: 보낸 사람이 아니고, op 이고, 그 명령을 쓸 수 있는 사람(k.a(m))
        if Some(j) == from || !srv.players[j].joined || !srv.is_op(j) || (!v16 && !can_use(srv, j, cmd)) {
            continue;
        }
        send_json(srv, j, &json);
    }
    // m != minecraftserver && logAdminCommands → 서버 로그
    if srv.level.rule_bool("logAdminCommands") {
        eprintln!("[isrv] [{label}: {}]", crate::cmd_tr::plain(line));
    }
}

/// 명령 이름 자리 완성 (정품 j.a(sender, text, pos))
pub fn complete(srv: &Server, i: usize, text: &str) -> Vec<String> {
    // ---- isdpack2 ---- 1.13+ 데이터팩: /function 함수·태그 이름, /datapack 팩 이름 (S11 ask_server)
    if let Some(v) = crate::datapack::cmd16::complete(srv, i, text) {
        return v;
    }
    let Some(rest) = text.strip_prefix('/') else {
        let last = text.rsplit(' ').next().unwrap_or("");
        return srv.players.iter().map(|p| p.name.clone()).filter(|n| n.to_lowercase().starts_with(&last.to_lowercase())).collect();
    };
    let parts: Vec<&str> = rest.split(' ').collect();
    let last = *parts.last().unwrap_or(&"");
    if parts.len() == 1 {
        // j.a: 맵의 모든 키(이름+별칭) 중 접두어
        // isrvsec j.a(m, String, cj): `k.a(sender)` 쓸 수 있는 명령만 (예전엔 op 아닌 사람에게도 전부 보였다)
        let mut v: Vec<String> = COMMANDS.iter().filter(|(n, _, _)| srv.props.ver.has_command(n) && can_use(srv, i, n)).map(|(n, _, _)| n.to_string()).collect();
        v.extend(ALIASES.iter().filter(|(n, _)| can_use(srv, i, n)).map(|(_, a)| a.to_string()));
        return v.into_iter().filter(|n| n.to_lowercase().starts_with(&last.to_lowercase())).map(|n| format!("/{n}")).collect();
    }
    let cmd = parts[0];
    // 인수 완성도 그 명령을 쓸 수 있을 때만 (j.a: `if (k != null && k.a(sender))`)
    let real = ALIASES.iter().find(|(_, a)| *a == cmd).map(|(n, _)| *n).unwrap_or(cmd);
    if !can_use(srv, i, real) {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    let idx = parts.len() - 1;
    let prev = if idx >= 1 { parts[idx - 1] } else { "" };
    match cmd {
        "gamemode" | "defaultgamemode" => {
            if idx == 1 {
                out.extend(["survival", "creative", "adventure", "spectator"].iter().map(|s| s.to_string()));
            }
        }
        "difficulty" => out.extend(["peaceful", "easy", "normal", "hard"].iter().map(|s| s.to_string())),
        "weather" => out.extend(["clear", "rain", "thunder"].iter().map(|s| s.to_string())),
        "time" => match idx {
            1 => out.extend(["set", "add", "query"].iter().map(|s| s.to_string())),
            2 if prev == "set" => out.extend(["day", "night"].iter().map(|s| s.to_string())),
            2 if prev == "query" => out.extend(["daytime", "gametime"].iter().map(|s| s.to_string())),
            _ => {}
        },
        "gamerule" => {
            if idx == 1 {
                out.extend(crate::level::DEFAULT_RULES.iter().filter(|(k, _)| srv.props.ver.has_rule(k)).map(|(k, _)| k.to_string()));
            } else if idx == 2 && crate::level::DEFAULT_RULES.iter().any(|(k, v)| *k == prev && (*v == "true" || *v == "false")) {
                out.extend(["true", "false"].iter().map(|s| s.to_string()));
            }
        }
        "setblock" => match idx {
            4 => out.extend(crate::block::BLOCKS.iter().filter(|b| b.known).map(|b| b.name.to_string())),
            6 => out.extend(["replace", "destroy", "keep"].iter().map(|s| s.to_string())),
            _ => {}
        },
        "fill" => match idx {
            7 => out.extend(crate::block::BLOCKS.iter().filter(|b| b.known).map(|b| b.name.to_string())),
            9 => out.extend(["replace", "destroy", "keep", "hollow", "outline"].iter().map(|s| s.to_string())),
            10 if prev == "replace" => out.extend(crate::block::BLOCKS.iter().filter(|b| b.known).map(|b| b.name.to_string())),
            _ => {}
        },
        "clone" => match idx {
            10 => out.extend(["replace", "masked", "filtered"].iter().map(|s| s.to_string())),
            11 => out.extend(["normal", "force", "move"].iter().map(|s| s.to_string())),
            12 if prev == "filtered" => out.extend(crate::block::BLOCKS.iter().filter(|b| b.known).map(|b| b.name.to_string())),
            _ => {}
        },
        "testforblocks" => {
            if idx == 10 {
                out.extend(["masked", "all"].iter().map(|s| s.to_string()));
            }
        }
        "give" | "clear" => {
            if idx == 2 || (cmd == "clear" && idx == 2) {
                out.extend(crate::block::ITEMS.iter().map(|r| r.name.to_string()));
            }
        }
        "replaceitem" => match (idx, prev) {
            (1, _) => out.extend(["entity", "block"].iter().map(|s| s.to_string())),
            (3, "entity") => out.extend(SLOT_NAMES.iter().map(|s| s.to_string())),
            (4, "entity") | (6, "block") => out.extend(crate::block::ITEMS.iter().map(|r| r.name.to_string())),
            _ => {}
        },
        "summon" => {
            out.extend(crate::mob::kinds::ALL.iter().map(|k| k.name().to_string()));
            out.extend(["MinecartRideable", "MinecartChest", "MinecartFurnace", "MinecartTNT", "MinecartSpawner", "MinecartHopper", "MinecartCommandBlock", "Boat", "LightningBolt"].iter().map(|s| s.to_string()));
        }
        "effect" => {
            if idx == 2 {
                out.extend(crate::cmd_item::effects().iter().map(|e| e.1.to_string()));
            } else if idx == 5 {
                out.extend(["true", "false"].iter().map(|s| s.to_string()));
            }
        }
        "enchant" => {
            if idx == 2 {
                out.extend(crate::cmd_item::ENCHANTS.iter().map(|e| e.1.to_string()));
            }
        }
        "execute" => {
            if idx == 4 {
                out.extend(["detect"].iter().map(|s| s.to_string()));
            } else if idx == 9 {
                out.extend(crate::block::BLOCKS.iter().filter(|b| b.known).map(|b| b.name.to_string()));
            }
        }
        "title" => {
            if idx == 2 {
                out.extend(["title", "subtitle", "times", "clear", "reset"].iter().map(|s| s.to_string()));
            }
        }
        "particle" => {
            if idx == 1 {
                out.extend(crate::cmd_run::PARTICLES.iter().map(|p| p.1.to_string()));
            } else if idx == 10 {
                out.extend(["normal", "force"].iter().map(|s| s.to_string()));
            }
        }
        "playsound" => {
            if idx == 2 {
                out.extend(srv.players.iter().map(|p| p.name.clone()));
            }
        }
        "scoreboard" => {
            let sub = parts.get(1).copied().unwrap_or("");
            match idx {
                1 => out.extend(["objectives", "players", "teams"].iter().map(|s| s.to_string())),
                2 => match sub {
                    "objectives" => out.extend(["list", "add", "remove", "setdisplay"].iter().map(|s| s.to_string())),
                    "players" => {
                        out.extend(["set", "add", "remove", "reset", "list", "enable", "test", "operation"].iter().map(|s| s.to_string()));
                        // ---- iscmd ---- 1.12.2 dg.a 탭 완성에 tag
                        if srv.props.ver >= crate::ver::SrvVer::V1_12_2 {
                            out.push("tag".into());
                        }
                    }
                    "teams" => out.extend(["add", "remove", "join", "leave", "empty", "list", "option"].iter().map(|s| s.to_string())),
                    _ => {}
                },
                3 if sub == "objectives" && prev == "add" => out.extend(crate::scoreboard::CRITERIA.iter().map(|s| s.to_string())),
                3 if sub == "objectives" && prev == "setdisplay" => out.extend(crate::scoreboard::SLOTS.iter().map(|s| s.to_string())),
                3 if sub == "players" => out.extend(srv.players.iter().map(|p| p.name.clone())),
                4 if sub == "players" && prev == "operation" => out.extend(["+=", "-=", "*=", "/=", "%=", "=", "<", ">", "><"].iter().map(|s| s.to_string())),
                4 if sub == "teams" && prev == "option" => {
                    out.extend(["color", "friendlyfire", "seeFriendlyInvisibles", "nametagVisibility", "deathMessageVisibility"].iter().map(|s| s.to_string()));
                    // ---- isrv12c ---- 1.12 dg
                    if srv.props.ver >= crate::ver::SrvVer::V1_12_2 {
                        out.push("collisionRule".into());
                    }
                }
                _ => {}
            }
        }
        "worldborder" => match idx {
            1 => out.extend(["set", "center", "damage", "warning", "add", "get"].iter().map(|s| s.to_string())),
            2 if prev == "damage" => out.extend(["buffer", "amount"].iter().map(|s| s.to_string())),
            2 if prev == "warning" => out.extend(["time", "distance"].iter().map(|s| s.to_string())),
            _ => {}
        },
        "whitelist" => out.extend(["on", "off", "list", "add", "remove", "reload"].iter().map(|s| s.to_string())),
        "banlist" => out.extend(["players", "ips"].iter().map(|s| s.to_string())),
        "stats" => match (idx, prev) {
            (1, _) => out.extend(["entity", "block"].iter().map(|s| s.to_string())),
            (3, "entity") | (5, "block") => out.extend(["set", "clear"].iter().map(|s| s.to_string())),
            (4, "set") | (6, "set") => out.extend(["SuccessCount", "AffectedBlocks", "AffectedEntities", "AffectedItems", "QueryResult"].iter().map(|s| s.to_string())),
            _ => {}
        },
        "achievement" => match idx {
            1 => out.extend(["give", "take"].iter().map(|s| s.to_string())),
            // p.java 121-126: na.b 전체 (일반 통계·mineBlock/craftItem/useItem/breakItem·엔티티·업적)
            2 => out.extend(crate::stats::names().iter().cloned()),
            _ => {}
        },
        "debug" => {
            if idx == 1 {
                out.extend(["start", "stop"].iter().map(|s| s.to_string()));
            }
        }
        "help" => {
            if idx == 1 {
                out.extend(COMMANDS.iter().map(|(n, _, _)| n.to_string()));
            }
        }
        _ => {}
    }
    // 좌표 자리 (정품 i.a(args, i, pos) / i.b): 보낸 사람의 블록 좌표 하나만
    if out.is_empty() {
        if let Some(v) = coord_complete(srv, i, cmd, idx) {
            return if v.starts_with(last) { vec![v] } else { vec![] };
        }
    }
    out.extend(srv.players.iter().map(|p| p.name.clone()));
    out.into_iter().filter(|n| n.to_lowercase().starts_with(&last.to_lowercase())).collect()
}

/// 좌표 자리 완성: 정품은 x/y/z 자리에 보낸 사람의 블록 좌표 정수 하나를 준다.
/// (명령, 인자 번호) → 0=x 1=y 2=z
fn coord_slot(cmd: &str, idx: usize) -> Option<usize> {
    // (우리 idx = 정품 idx + 1: 우리 parts 에는 명령 이름이 들어 있다)
    let slots: &[(usize, usize)] = match cmd {
        "setblock" | "blockdata" | "testforblock" => &[(1, 0), (2, 1), (3, 2)],
        "fill" | "clone" | "testforblocks" => &[(1, 0), (2, 1), (3, 2), (4, 0), (5, 1), (6, 2), (7, 0), (8, 1), (9, 2)],
        "execute" => &[(2, 0), (3, 1), (4, 2), (6, 0), (7, 1), (8, 2)],
        "spawnpoint" => &[(2, 0), (3, 1), (4, 2)],
        "setworldspawn" => &[(1, 0), (2, 1), (3, 2)],
        "summon" => &[(2, 0), (3, 1), (4, 2)],
        "particle" => &[(2, 0), (3, 1), (4, 2)],
        "playsound" => &[(3, 0), (4, 1), (5, 2)],
        "replaceitem" => &[(2, 0), (3, 1), (4, 2)],
        "stats" => &[(2, 0), (3, 1), (4, 2)],
        "worldborder" => &[(2, 0), (3, 2)],
        "spreadplayers" => &[(1, 0), (2, 2)],
        "tp" => &[(2, 0), (3, 1), (4, 2), (4, 0), (5, 1)],
        _ => &[],
    };
    slots.iter().find(|(k, _)| *k == idx).map(|(_, c)| *c)
}

fn coord_complete(srv: &Server, i: usize, cmd: &str, idx: usize) -> Option<String> {
    let c = coord_slot(cmd, idx)?;
    let p = srv.players.get(i)?;
    let v = match c {
        0 => p.x.floor() as i64,
        1 => p.y.floor() as i64,
        _ => p.z.floor() as i64,
    };
    Some(v.to_string())
}

const SLOT_NAMES: &[&str] = &[
    "slot.weapon", "slot.armor.head", "slot.armor.chest", "slot.armor.legs", "slot.armor.feet", "slot.horse.saddle", "slot.horse.armor", "slot.horse.chest",
];

/// 이름 자리 하나 (선택자 포함)
fn find(srv: &Server, me: Option<usize>, src: Src, name: &str) -> Option<usize> {
    if name == "@s" {
        return me;
    }
    crate::cmd_sel::one_player(srv, me, src, name).ok()
}

pub fn run(srv: &mut Server, me: Option<usize>, line: &str) -> Vec<String> {
    let src = source(srv, me);
    run_at(srv, me, line, src)
}

pub fn run_at(srv: &mut Server, me: Option<usize>, line: &str, src: Src) -> Vec<String> {
    run_at_perm(srv, me, me, line, src)
}

/// `perm` = 권한을 물을 사람 (정품 execute 는 보낸 사람 권한을 그대로 쓴다). None = 콘솔·커맨드 블록
pub fn run_at_perm(srv: &mut Server, me: Option<usize>, perm: Option<usize>, line: &str, src: Src) -> Vec<String> {
    run_at_owner(srv, me, perm, line, src, None)
}

/// `owner` = CommandStats 를 적을 대상. None 이면 보낸 사람(플레이어) — 정품 /execute 는
/// 감싼 sender 가 `a(n.a,int)` 를 대상 엔티티로 넘기므로 몹에도 적힌다 (ad.java 익명 m).
pub fn run_at_owner(srv: &mut Server, me: Option<usize>, perm: Option<usize>, line: &str, src: Src, owner: Option<crate::cmd_full::Owner>) -> Vec<String> {
    srv.stat_query = None;
    srv.stat_counts = [0; 3];
    srv.stat_set = [false; 3];
    srv.stat_success = None;
    srv.stat_ran = false;
    // ---- onecmd ---- j.a(m, String): trim 뒤 맨 앞 '/' 하나를 뗀다 (명령 블록·수레·TileEntityData 의 "/say 1" 도 돈다)
    let line = line.trim();
    let line = line.strip_prefix('/').unwrap_or(line);
    let out = dispatch(srv, me, perm, line, src);
    // 정품 j.a: 없는 명령이면 본체를 안 부르고 AFFECTED_ENTITIES 도 안 적는다
    let ran = srv.stat_ran && !out.iter().any(|l| l.contains("Unknown command") || l.contains("\"commands.generic.notFound\""));
    let counts = srv.stat_counts;
    let set = srv.stat_set;
    // 정품 CommandHandler(j).a: 명령 본체를 부르기 전에 AFFECTED_ENTITIES 를 정한다 —
    // 선택자 자리가 있으면 그 대상 수, 없으면 1. 본체가 덮어쓰면 본체 값이 남는다.
    let mut counts = counts;
    let mut set = set;
    if ran && !set[1] {
        counts[1] = 1;
        set[1] = true;
    }
    // 커맨드 블록(commandblock.rs)은 run_at_owner 를 지나온 srv.stat_* 를 읽는다 — 기본값도 남긴다
    srv.stat_counts = counts;
    srv.stat_set = set;
    // 정품 CommandHandler(j).a: 끝에 SUCCESS_COUNT = 성공한 실행 수 (선택자 전개면 그 수)
    let ok = !failed(&out);
    let success = srv.stat_success.unwrap_or(ok as i32);
    // 정품 ICommandSender.a(n.a, int) — 보낸 사람의 CommandStats 로 결과를 적는다
    let owner = owner.or_else(|| me.map(crate::cmd_full::Owner::Player));
    if let Some(owner) = owner {
        let query = srv.stat_query.take();
        crate::cmd_full::record(srv, me, src, owner, "SuccessCount", success);
        if let Some(q) = query {
            crate::cmd_full::record(srv, me, src, owner, "QueryResult", q);
        }
        for (k, kind) in ["AffectedBlocks", "AffectedEntities", "AffectedItems"].iter().enumerate() {
            if set[k] {
                crate::cmd_full::record(srv, me, src, owner, kind, counts[k]);
            }
        }
    }
    out
}

fn dispatch(srv: &mut Server, me: Option<usize>, perm: Option<usize>, line: &str, src: Src) -> Vec<String> {
    let args: Vec<&str> = line.split_whitespace().collect();
    let Some(&cmd) = args.first() else { return vec![] };
    let cmd = cmd.to_ascii_lowercase();
    // ---- iscmd ---- 1.13 이상 서버: brigadier 나무에 있는 명령은 1.16.5 문법으로 (없는 것은 아직 옛 몸통 — docs/lanes/iscmd.md 미확인)
    if crate::cmd13::on(srv) && !crate::ver::in_internal() && crate::cmd13::cmds::tree().command(&cmd).is_some() {
        return crate::cmd13::run(srv, me, line, src);
    }
    // ---- 버전 사슬 ---- 그 버전 서버에 없는 명령 (1.7.10 bl 에 없는 title·fill·execute …) = 모르는 명령
    if !srv.props.ver.has_command(&cmd) && !crate::ver::in_internal() {
        return vec![crate::cmd_tr::err("commands.generic.notFound", &[])];
    }
    if let Some(i) = perm {
        if !can_use(srv, i, &cmd) {
            // j.java:54 commands.generic.permission (빨강)
            return vec![crate::cmd_tr::err("commands.generic.permission", &[])];
        }
    }
    // 정품 j.a: 명령이 있고 권한이 있으면 본체 전에 AFFECTED_ENTITIES 를 적는다
    srv.stat_ran = true;
    // 정품 j.a: 선택자 자리(isUsernameIndex)가 여러 대상이면 대상마다 UUID 로 바꿔 다시 부른다 (cmd_sel::expand)
    if let Some(r) = crate::cmd_sel::expand(srv, me, src, &args, &mut |srv, l| dispatch_body(srv, me, l, src)) {
        return r;
    }
    dispatch_body(srv, me, line, src)
}

fn dispatch_body(srv: &mut Server, me: Option<usize>, line: &str, src: Src) -> Vec<String> {
    let args: Vec<&str> = line.split_whitespace().collect();
    let Some(&cmd) = args.first() else { return vec![] };
    let cmd = cmd.to_ascii_lowercase();
    let a = &args[1..];
    // 새 파일로 나눈 명령들
    if let Some(r) = crate::cmd_perm::command(srv, me, &args) {
        return r;
    }
    if let Some(r) = crate::cmd_build::command(srv, me, src, &args) {
        return r;
    }
    if let Some(r) = crate::cmd_item::command(srv, me, src, &args) {
        return r;
    }
    if let Some(r) = crate::cmd_run::command(srv, me, src, &args) {
        return r;
    }
    if let Some(r) = crate::cmd_full::command(srv, me, src, &args) {
        return r;
    }
    match cmd.as_str() {
        "scoreboard" => crate::scoreboard::command(srv, me, src, a),
        "worldborder" => crate::worldborder::command(srv, me, a),
        "help" | "?" => help(srv, me, a),
        // 정품 bi: sender.a(new fb("commands.seed.success", seed)) — 직접 보냄
        "seed" => vec![crate::cmd_tr::direct(crate::cmd_tr::tr("commands.seed.success", &[crate::cmd_tr::s(srv.level.seed())]))],
        "say" => {
            if a.is_empty() {
                return vec![crate::cmd_tr::usage("commands.say.usage")];
            }
            // bh: chat.type.announcement [m.f_(), …] — 명령 블록이면 "@" (정품 대조 tools/onecmd e)
            let who = match me {
                Some(i) => crate::cmd_tr::player_display(srv, i),
                None => serde_json::Value::String(sender_label(srv, None)),
            };
            // lx.a(eu) sendChatMsg: 서버 로그에 getUnformattedText 를 남긴 뒤 모두에게
            let plain_who = match &who {
                serde_json::Value::String(w) => w.clone(),
                v => v["text"].as_str().unwrap_or("").to_string(),
            };
            eprintln!("[isrv] [{plain_who}] {}", a.join(" "));
            srv.chat_all_json(&serde_json::json!({"translate": "chat.type.announcement", "with": [who, nth_arg_comp(a)]}).to_string());
            vec![]
        }
        "save-all" => {
            // 정품 ay: "Saving..." → 각 세계 le.a(true,null) → "Saved the world".
            // "flush" 인자면 le.n()(대기열을 디스크로 다 비운다)까지 — isrv 는 flush_saves.
            let flush = a.first() == Some(&"flush");
            if flush {
                srv.save_all_flush();
            } else {
                srv.save_all();
                // ---- isrvscale ---- 정품 /save-all 은 플레이어 파일을 그 자리에서 쓴다 — 명령은 다 쓴 뒤 답한다 (자동 저장만 안 기다림)
                crate::fileio::wait();
            }
            // ay.java: start·flushStart·flushEnd 는 sender.a 로 직접, 끝의 success 만 notifyOperators
            let mut out = vec![crate::cmd_tr::direct(crate::cmd_tr::tr("commands.save.start", &[]))];
            if flush {
                out.push(crate::cmd_tr::direct(crate::cmd_tr::tr("commands.save.flushStart", &[])));
                out.push(crate::cmd_tr::direct(crate::cmd_tr::tr("commands.save.flushEnd", &[])));
            }
            out.push(crate::cmd_tr::ok("commands.save.success", &[]));
            out
        }
        "gamemode" => gamemode(srv, me, src, a),
        "tp" => tp(srv, me, src, a),
        "time" => time(srv, a),
        "weather" => weather(srv, a),
        "toggledownfall" => {
            let r = srv.level.data.boolean("raining");
            crate::weather::set_raining(srv, !r);
            vec![crate::cmd_tr::ok("commands.downfall.success", &[])]
        }
        "clear" => clear(srv, me, src, a),
        "gamerule" => gamerule(srv, a),
        "kill" => kill(srv, me, src, a),
        "spawnpoint" => spawnpoint(srv, me, src, a),
        "setworldspawn" => setworldspawn(srv, src, a),
        "difficulty" => difficulty(srv, a),
        "xp" => xp(srv, me, src, a),
        // j.java:30 commands.generic.notFound (빨강)
        _ => vec![crate::cmd_tr::err("commands.generic.notFound", &[])],
    }
}

pub fn level_of(name: &str) -> i32 {
    // 1.7.10 av(kick).a()=2, aw(kill).a()=0 — 나머지는 1.8 과 같다 (y.a()=4 기본 포함)
    if crate::ver::current() == crate::ver::SrvVer::V1_7_10 {
        match name {
            "kick" => return 2,
            "kill" => return 0,
            _ => {}
        }
    }
    COMMANDS.iter().find(|(n, _, _)| *n == name).map(|(_, l, _)| *l).unwrap_or(0)
}

/// 정품 lf.a(level, cmd) (k.a(m)): 이 사람이 그 명령을 쓸 수 있나.
/// op 가 아니면 tell/help/me/trigger(레벨 0)와 싱글의 seed 만. op 이면 레벨 비교,
/// op 항목이 없으면 서버 op-permission-level(4). /help 의 목록 거르개도 이걸 쓴다 (ak.d).
pub fn can_use(srv: &Server, i: usize, name: &str) -> bool {
    let need = level_of(name);
    let lvl = crate::cmd_perm::op_level(srv, i);
    // 1.7.10 mw.a(int, String): op 가 아니면 seed·tell·help·me 만 — 레벨 0 인 kill·list 도 op 가 있어야 한다.
    // seed 는 `"seed".equals(s) && !b.X()` — X() = isDedicatedServer (bsx IntegratedServer.X() = false) → 통합(싱글·LAN)에서만, 전용 서버면 op 검사로
    if crate::ver::current() == crate::ver::SrvVer::V1_7_10 && lvl < 0 {
        return match name {
            "seed" => !srv.props.dedicated,
            n => matches!(n, "tell" | "help" | "me"),
        };
    }
    // isrvsec lf.a(int, String) (1.8.9 lf.java:744-757): op 가 아니면 seed(통합 서버만)·tell·help·me·trigger 뿐 —
    // 예전엔 「레벨 0 명령이면 누구나」 라서 list·publish(전용 서버에서 LAN 포트 0.0.0.0 을 엶) 도 op 없이 됐다
    if lvl < 0 {
        return match name {
            "seed" => !srv.props.dedicated,
            n => matches!(n, "tell" | "help" | "me" | "trigger"),
        };
    }
    lvl >= need
}

/// 정품 k.c(m) getCommandUsage 의 번역 키. 대부분 `commands.<이름>.usage`, 다른 것은 정품 클래스 그대로
/// (ban-ip=banip, list=players, pardon-ip=unbanip, pardon=unban, save-all=save, tell=message,
/// testforblocks=compare, toggledownfall=downfall).
pub fn usage_key(name: &str) -> String {
    let k = match name {
        "ban-ip" => "banip",
        "list" => "players",
        "pardon-ip" => "unbanip",
        "pardon" => "unban",
        "save-all" => "save",
        "tell" => "message",
        "testforblocks" => "compare",
        "toggledownfall" => "downfall",
        n => n,
    };
    format!("commands.{k}.usage")
}

pub fn usage_of(name: &str) -> &'static str {
    COMMANDS.iter().find(|(n, _, _)| *n == name).map(|(_, _, u)| *u).unwrap_or("")
}

/// ak: 페이지당 7개, 이름순, 각 줄은 그 명령의 usage
/// 목록은 ak.d(m) = `CommandHandler.a(sender)` — 보낸 사람이 쓸 수 있는 명령만 (k.a(m)).
fn help(srv: &Server, me: Option<usize>, a: &[&str]) -> Vec<String> {
    use crate::cmd_tr::{direct, err, s as js, usage};
    let mut list: Vec<(&str, i32, &str)> = COMMANDS.iter().copied().filter(|(n, _, _)| srv.props.ver.has_command(n) && me.is_none_or(|i| can_use(srv, i, n))).collect();
    list.sort_by(|x, y| x.0.cmp(y.0));
    let pages = (list.len().max(1) - 1) / 7;
    let mut page = 0usize;
    if let Some(arg) = a.first() {
        // ak.java: a(s, 1, pages+1) 가 실패하면 — 명령 이름이면 그 usage 로 WrongUsage,
        // 숫자면 그 예외(tooSmall/tooBig) 그대로, 아니면 ce(commands.generic.notFound)
        match crate::cmd_tr::int_in(arg, 1, pages as i32 + 1) {
            Ok(n) => page = (n - 1) as usize,
            Err(e) => {
                if let Some(name) = COMMANDS.iter().find(|(n, _, _)| *n == *arg).map(|(n, _, _)| *n).or_else(|| ALIASES.iter().find(|(_, al)| *al == *arg).map(|(n, _)| *n)) {
                    return vec![usage(&usage_key(name))];
                }
                if arg.parse::<i32>().is_ok() {
                    return vec![e];
                }
                return vec![err("commands.generic.notFound", &[])];
            }
        }
    }
    let end = ((page + 1) * 7).min(list.len());
    // 머리줄 dark_green(a.c), 각 줄 = usage 키 + 클릭 "/이름 ", 첫 쪽이고 플레이어면 꼬리 green(a.k)
    let mut out = vec![direct(serde_json::json!({"translate": "commands.help.header", "with": [js(page + 1), js(pages + 1)], "color": "dark_green"}))];
    for (n, _, _) in &list[page * 7..end] {
        out.push(direct(serde_json::json!({"translate": usage_key(n), "clickEvent": {"action": "suggest_command", "value": format!("/{n} ")}})));
    }
    if page == 0 && me.is_some() {
        out.push(direct(serde_json::json!({"translate": "commands.help.footer", "color": "green"})));
    }
    out
}

/// ah.h(m, s): 이름·한 글자, 아니면 a(s, 0, values.length-2) = 0..3 (3 = 관전, adp.a(int))
pub fn mode_arg(v: &str) -> Result<i32, String> {
    let l = v.to_ascii_lowercase();
    // ---- iscmd (audit712 #8) ---- 1.7.10 ah.h: 관전자 없음 — 이름은 s/c/a 뿐, 숫자는 0..values().length-2 = 0..2 (sp → num.invalid)
    if crate::ver::current() == crate::ver::SrvVer::V1_7_10 {
        return Ok(match l.as_str() {
            "survival" | "s" => 0,
            "creative" | "c" => 1,
            "adventure" | "a" => 2,
            _ => crate::cmd_tr::int_in(v, 0, 2)?,
        });
    }
    Ok(match l.as_str() {
        "survival" | "s" => 0,
        "creative" | "c" => 1,
        "adventure" | "a" => 2,
        "spectator" | "sp" => 3,
        _ => crate::cmd_tr::int_in(v, 0, 3)?,
    })
}

/// 보낸 사람이 플레이어여야 할 때 (i.b(m)): 아니면 cd("You must specify which player …") — 정품도 이 영어
/// 문장을 키 자리에 그대로 넣는다(번역표에 없으니 클라는 그 글자를 보인다).
pub fn need_player(me: Option<usize>) -> Result<usize, String> {
    me.ok_or_else(|| crate::cmd_tr::err("You must specify which player you wish to perform this action on.", &[]))
}

fn gamemode(srv: &mut Server, me: Option<usize>, src: Src, a: &[&str]) -> Vec<String> {
    use crate::cmd_tr::{ok1, player_not_found, tr, usage};
    // 정품 ah.java
    if a.is_empty() {
        return vec![usage("commands.gamemode.usage")];
    }
    let m = match mode_arg(a[0]) {
        Ok(m) => m,
        Err(e) => return vec![e],
    };
    let t = match a.get(1) {
        Some(n) => match find(srv, me, src, n) {
            Some(t) => t,
            None => return vec![crate::cmd_tr::player_not_found_named(n)],
        },
        None => match need_player(me) {
            Ok(t) => t,
            Err(e) => return vec![e],
        },
    };
    srv.set_mode(t, m);
    srv.players[t].fall = 0.0;
    let mode = tr(&format!("gameMode.{}", ["survival", "creative", "adventure", "spectator"][m as usize]), &[]);
    if srv.level.rule_bool("sendCommandFeedback") {
        // ---- iscmd ---- 1.12.2 ck: hp("gameMode.changed", hp("gameMode.<이름>")) — 1.12 는 모드 성분이 인자로 붙는다 (1.8 ah 는 인자 없음)
        let args = if crate::ver::current() >= crate::ver::SrvVer::V1_12_2 { vec![mode.clone()] } else { vec![] };
        send_json(srv, t, &tr("gameMode.changed", &args).to_string());
    }
    // flag 1: 보낸 사람 자신은 성공 줄을 못 받는다 (S8)
    if Some(t) != me {
        vec![ok1("commands.gamemode.success.other", &[crate::cmd_tr::s(&srv.players[t].name), mode])]
    } else {
        vec![ok1("commands.gamemode.success.self", &[mode])]
    }
}

fn tp(srv: &mut Server, me: Option<usize>, src: Src, a: &[&str]) -> Vec<String> {
    use crate::cmd_tr::{entity_err, num_invalid, ok, s as js, usage};
    // 차원 인자 (rs-dim): /tp [대상] x y z <overworld|nether|end>
    if let Some(r) = crate::dim::cmd_tp(srv, me, a) {
        return r;
    }
    if crate::ver::current() == crate::ver::SrvVer::V1_7_10 {
        return tp17(srv, me, src, a);
    }
    // 정품 bn.java
    if a.is_empty() {
        return vec![usage("commands.tp.usage")];
    }
    use crate::cmd_sel::Target;
    let mut i = 0usize;
    // bn: 인자가 2·4·6 개면 첫째가 옮길 엔티티 (i.b(m, s) getEntity — 플레이어·몹·수레·보트), 아니면 보낸 사람
    let t = if a.len() != 2 && a.len() != 4 && a.len() != 6 {
        match need_player(me) {
            Ok(t) => Target::Player(t),
            Err(e) => return vec![e],
        }
    } else {
        i = 1;
        match tp_entity(srv, me, src, a[0]) {
            Some(t) => t,
            None => return vec![entity_err(a[0])],
        }
    };
    if a.len() == 1 || a.len() == 2 {
        let last = a[a.len() - 1];
        let Some(d) = tp_entity(srv, me, src, last) else { return vec![entity_err(last)] };
        let (x, y, z) = d.pos(srv);
        let (yaw, pitch) = tp_rot(srv, d);
        // pk.a(null) 내리고, 플레이어면 lm.a(x, y, z, yaw, pitch), 아니면 pk.b(...) setLocationAndAngles
        tp_move(srv, t, x, y, z, yaw, pitch);
        return vec![ok("commands.tp.success", &[js(&t.name(srv)), js(&d.name(srv))])];
    }
    if a.len() < i + 3 {
        return vec![usage("commands.tp.usage")];
    }
    let (px, py, pz) = t.pos(srv);
    let (pyaw, ppitch) = tp_rot(srv, t);
    let x = match coord(px, a[i], true) {
        Some(v) => v,
        None => return vec![num_invalid(a[i].trim_start_matches('~'))],
    };
    let y = match coord(py, a[i + 1], false) {
        Some(v) => v,
        None => return vec![num_invalid(a[i + 1].trim_start_matches('~'))],
    };
    let z = match coord(pz, a[i + 2], true) {
        Some(v) => v,
        None => return vec![num_invalid(a[i + 2].trim_start_matches('~'))],
    };
    let j = i + 3;
    let yaw_s = a.get(j).copied().unwrap_or("~");
    let pitch_s = a.get(j + 1).copied().unwrap_or("~");
    let Some(yaw_v) = coord(pyaw as f64, yaw_s, false) else { return vec![num_invalid(yaw_s.trim_start_matches('~'))] };
    let Some(pitch_v) = coord(ppitch as f64, pitch_s, false) else { return vec![num_invalid(pitch_s.trim_start_matches('~'))] };
    let mut yaw = yaw_v as f32;
    let mut pitch = pitch_v as f32;
    if t.is_player() {
        // 플레이어는 상대(~)면 그대로, 절대면 각도를 360 으로 감는다 (ns.g)
        if !yaw_s.starts_with('~') {
            yaw = wrap_deg(yaw);
        }
        if !pitch_s.starts_with('~') {
            pitch = wrap_deg(pitch);
        }
    } else {
        // 그 밖 엔티티: 늘 ns.g (결과 값)
        yaw = wrap_deg(yaw);
        pitch = wrap_deg(pitch);
    }
    if pitch > 90.0 || pitch < -90.0 {
        pitch = wrap_deg(180.0 - pitch);
        yaw = wrap_deg(yaw + 180.0);
    }
    // 정품 bn 은 x/y/z 범위를 보지 않는다(a(d, s, 0, 0, b) = 범위 없음). 아래 x/z ±3천만 막기는
    // isrv 안전장치(정품에 없음) — 그 메시지는 정품 i.a(double,…) 의 double.tooBig/tooSmall 키를 빌린다.
    if x.abs() > 30000000.0 || z.abs() > 30000000.0 {
        let v = if x.abs() > 30000000.0 { x } else { z };
        let key = if v > 0.0 { "commands.generic.double.tooBig" } else { "commands.generic.double.tooSmall" };
        return vec![crate::cmd_tr::err(key, &[js(jnum(v)), js(jnum(30000000.0f64.copysign(v)))])];
    }
    tp_move(srv, t, x, y, z, yaw, pitch);
    // commands.tp.success.coordinates [이름, x, y, z] — Double 그대로 (String.valueOf)
    vec![ok("commands.tp.success.coordinates", &[js(&t.name(srv)), js(jnum(x)), js(jnum(y)), js(jnum(z))])]
}

/// ---- isrv12c ---- 1.12 dt CommandTeleport: teleport <대상> <x> <y> <z> [yaw] [pitch] — 좌표 기준은 **보낸 사람 자리**(bn.d()),
/// y 는 ±4096 (bi.a(double, String, int, int, boolean)), 회전 기준은 보낸 사람 엔티티(없으면 대상).
/// 플레이어: 상대 회전은 jq 상대 깃발 (isrv 는 1.8.9 S08 절대값 — 서버가 아는 회전 + 차이로 근사), 절대면 rk.g 감기.
/// 그 밖: rk.g(결과), pitch 는 −90..90 자르기.
pub fn teleport(srv: &mut Server, me: Option<usize>, src: Src, a: &[&str]) -> Vec<String> {
    use crate::cmd_tr::{entity_err, err, num_invalid, ok, s as js, usage};
    if a.len() < 4 {
        return vec![usage("commands.teleport.usage")];
    }
    let Some(t) = tp_entity(srv, me, src, a[0]) else { return vec![entity_err(a[0])] };
    let (sx, sy, sz) = src;
    let Some(x) = coord(sx, a[1], true) else { return vec![num_invalid(a[1].trim_start_matches('~'))] };
    let Some(y) = coord(sy, a[2], false) else { return vec![num_invalid(a[2].trim_start_matches('~'))] };
    if y < -4096.0 {
        return vec![err("commands.generic.double.tooSmall", &[js(jnum(y)), js("-4096")])];
    }
    if y > 4096.0 {
        return vec![err("commands.generic.double.tooBig", &[js(jnum(y)), js("4096")])];
    }
    let Some(z) = coord(sz, a[3], true) else { return vec![num_invalid(a[3].trim_start_matches('~'))] };
    let base = me.map(crate::cmd_sel::Target::Player).unwrap_or(t);
    let (byaw, bpitch) = tp_rot(srv, base);
    let yaw_s = a.get(4).copied().unwrap_or("~");
    let pitch_s = a.get(5).copied().unwrap_or("~");
    let by = if a.len() > 4 { byaw } else { tp_rot(srv, t).0 };
    let bp = if a.len() > 5 { bpitch } else { tp_rot(srv, t).1 };
    let Some(yaw_v) = coord(by as f64, yaw_s, false) else { return vec![num_invalid(yaw_s.trim_start_matches('~'))] };
    let Some(pitch_v) = coord(bp as f64, pitch_s, false) else { return vec![num_invalid(pitch_s.trim_start_matches('~'))] };
    let (yaw, pitch) = if t.is_player() {
        // 상대: 클라 회전 + 차이 (서버가 아는 대상 회전으로), 절대: rk.g(차이 = 값)
        let (ty, tpi) = tp_rot(srv, t);
        let dy = yaw_s.strip_prefix('~').map(|r| r.parse::<f64>().unwrap_or(0.0));
        let dp = pitch_s.strip_prefix('~').map(|r| r.parse::<f64>().unwrap_or(0.0));
        (dy.map_or(wrap_deg(yaw_v as f32), |d| ty + d as f32), dp.map_or(wrap_deg(pitch_v as f32), |d| tpi + d as f32))
    } else {
        (wrap_deg(yaw_v as f32), wrap_deg(pitch_v as f32).clamp(-90.0, 90.0))
    };
    tp_move(srv, t, x, y, z, yaw, pitch);
    vec![ok("commands.teleport.success.coordinates", &[js(&t.name(srv)), js(jnum(x)), js(jnum(y)), js(jnum(z))])]
}

/// 1.7.10 y.a(ac, double, String, int min, int max): `~` 상대, 절대 정수면 +0.5 (y 축도), 범위는 min/max 가 둘 다 0 이 아닐 때만.
/// 오류: num.invalid [글자], double.tooSmall/tooBig [값(Double), 한계(Integer)]
pub fn coord17(base: f64, s: &str, bound: Option<(i32, i32)>) -> Result<f64, String> {
    use crate::cmd_tr::{err, num_invalid, s as js};
    let rel = s.starts_with('~');
    if rel && base.is_nan() {
        return Err(num_invalid(&jnum(base)));
    }
    let mut v = if rel { base } else { 0.0 };
    if !rel || s.len() > 1 {
        let dot = s.contains('.');
        let t = if rel { &s[1..] } else { s };
        // y.b(ac, String): Double.parseDouble + Doubles.isFinite
        match t.parse::<f64>() {
            Ok(d) if d.is_finite() => v += d,
            _ => return Err(num_invalid(t)),
        }
        if !dot && !rel {
            v += 0.5;
        }
    }
    if let Some((lo, hi)) = bound {
        if v < lo as f64 {
            return Err(err("commands.generic.double.tooSmall", &[js(&jnum(v)), js(&lo.to_string())]));
        }
        if v > hi as f64 {
            return Err(err("commands.generic.double.tooBig", &[js(&jnum(v)), js(&hi.to_string())]));
        }
    }
    Ok(v)
}

/// 1.7.10 y.d(ac, String): ad.a (선택자가 꼭 한 명) → 이름 그대로 (ah.a(String) 은 equalsIgnoreCase) → cg (player.notFound)
pub fn player17(srv: &Server, me: Option<usize>, src: Src, text: &str) -> Result<usize, String> {
    if let Some(sel) = crate::cmd_sel::parse(text)? {
        if let Some(v) = crate::cmd_sel::select17(srv, src, &sel) {
            if v.len() == 1 {
                return Ok(v[0]);
            }
        }
    }
    let _ = me;
    srv.players.iter().position(|p| p.name.eq_ignore_ascii_case(text)).ok_or_else(crate::cmd_tr::player_not_found)
}

/// 1.7.10 bv (CommandTeleport): 플레이어만, 회전 인자 없음, y 도 정수면 +0.5
fn tp17(srv: &mut Server, me: Option<usize>, src: Src, a: &[&str]) -> Vec<String> {
    use crate::cmd_sel::Target;
    use crate::cmd_tr::{ok, s as js, usage};
    if a.is_empty() {
        return vec![usage("commands.tp.usage")];
    }
    let t = if a.len() != 2 && a.len() != 4 {
        match need_player(me) {
            Ok(t) => t,
            Err(e) => return vec![e],
        }
    } else {
        match player17(srv, me, src, a[0]) {
            Ok(t) => t,
            Err(e) => return vec![e],
        }
    };
    if a.len() == 1 || a.len() == 2 {
        let d = match player17(srv, me, src, a[a.len() - 1]) {
            Ok(d) => d,
            Err(e) => return vec![e],
        };
        // var14.o != var3.o → commands.tp.notSameDimension: isrv 는 차원마다 서버(srv.world.dim) 하나라
        // 한 srv 의 플레이어는 늘 같은 차원 — 이 갈래는 나올 수 없다
        let (x, y, z, yaw, pitch) = (srv.players[d].x, srv.players[d].y, srv.players[d].z, srv.players[d].yaw, srv.players[d].pitch);
        // var3.a(null) 내리고 var3.a.a(x, y, z, yaw, pitch)
        tp_move(srv, Target::Player(t), x, y, z, yaw, pitch);
        return vec![ok("commands.tp.success", &[js(&srv.players[t].name), js(&srv.players[d].name)])];
    }
    if a.len() != 3 && a.len() != 4 {
        // 5 개 이상: 아무것도 안 하고 끝 (정품 그대로)
        return vec![];
    }
    let i = a.len() - 3;
    let p = &srv.players[t];
    let (px, py, pz, yaw, pitch) = (p.x, p.y, p.z, p.yaw, p.pitch);
    let x = match coord17(px, a[i], Some((-30000000, 30000000))) {
        Ok(v) => v,
        Err(e) => return vec![e],
    };
    let y = match coord17(py, a[i + 1], None) {
        Ok(v) => v,
        Err(e) => return vec![e],
    };
    let z = match coord17(pz, a[i + 2], Some((-30000000, 30000000))) {
        Ok(v) => v,
        Err(e) => return vec![e],
    };
    // var3.a(null) 내리고 var3.a(x, y, z) setPositionAndUpdate — 지금 회전 그대로
    tp_move(srv, Target::Player(t), x, y, z, yaw, pitch);
    vec![ok("commands.tp.success.coordinates", &[js(&srv.players[t].name), js(&jnum(x)), js(&jnum(y)), js(&jnum(z))])]
}

/// i.b(m, s) getEntity (@s 는 보낸 사람)
fn tp_entity(srv: &Server, me: Option<usize>, src: Src, name: &str) -> Option<crate::cmd_sel::Target> {
    if name == "@s" {
        return me.map(crate::cmd_sel::Target::Player);
    }
    crate::cmd_sel::one_entity(srv, me, src, name).ok()
}

fn tp_rot(srv: &Server, t: crate::cmd_sel::Target) -> (f32, f32) {
    use crate::cmd_sel::Target;
    match t {
        Target::Player(i) => (srv.players[i].yaw, srv.players[i].pitch),
        Target::Mob(m) => (srv.mobs.list[m].yaw, srv.mobs.list[m].pitch),
        // ---- onecmd ---- 거치대·떨어지는 블록·아이템도 (cmd_sel::other_yaw)
        Target::Other(e) => (crate::cmd_sel::other_yaw(srv, e), srv.entities.iter().find(|x| x.eid == e).map_or(0.0, |x| x.pitch)),
    }
}

/// bn: 옮길 엔티티 — 플레이어는 srv.teleport (S08), 몹은 pk.b setLocationAndAngles + pk.f(yaw) 머리, 수레·보트는 자리만
fn tp_move(srv: &mut Server, t: crate::cmd_sel::Target, x: f64, y: f64, z: f64, yaw: f32, pitch: f32) {
    use crate::cmd_sel::Target;
    match t {
        Target::Player(p) => srv.teleport(p, Some((x, y, z, yaw, pitch))),
        Target::Mob(m) => {
            // pk.a(null): 탄 것에서 내린다
            let mm = &mut srv.mobs.list[m];
            let was = mm.riding.take().is_some();
            mm.place(x, y, z, yaw, pitch);
            mm.head_yaw = yaw;
            if was {
                let mut o = crate::proto::Out::id(0x1B);
                o.i32(mm.eid).i32(-1).u8(0);
                srv.broadcast(o);
            }
        }
        Target::Other(e) => {
            // ---- onecmd ---- bn: 일반 탄 쪽도 pk.a(null) 로 내린 뒤 pk.b setLocationAndAngles
            if crate::ride::riding_of(srv, e).is_some() {
                crate::ride::set_riding(srv, e, None);
                let mut o = crate::proto::Out::id(0x1B);
                o.i32(e).i32(-1).u8(0);
                srv.broadcast(o);
            }
            let moved = crate::vehicle::with(|v| {
                if let Some(c) = v.carts.iter_mut().find(|c| c.eid == e) {
                    c.x = x;
                    c.y = y;
                    c.z = z;
                    c.yaw = yaw;
                    true
                } else if let Some(b) = v.boats.iter_mut().find(|b| b.eid == e) {
                    b.x = x;
                    b.y = y;
                    b.z = z;
                    b.yaw = yaw;
                    true
                } else {
                    false
                }
            });
            if moved {
                return;
            }
            // 예전엔 거치대·떨어지는 블록·아이템은 성공 메시지만 내고 그대로 있었다 (tools/onecmd d: 거치대 tp 시계)
            if let Some(st) = srv.dims.here.stands.iter_mut().find(|s| s.eid == e && !s.removed) {
                st.b.set_position(x, y, z);
                st.b.prev = st.b.pos;
                st.yaw = yaw;
            } else if let Some(en) = srv.entities.iter_mut().find(|x| x.eid == e && !x.removed) {
                en.x = x;
                en.y = y;
                en.z = z;
                en.yaw = yaw;
                en.pitch = pitch;
            }
        }
    }
}

fn wrap_deg(v: f32) -> f32 {
    let mut r = v % 360.0;
    if r >= 180.0 {
        r -= 360.0;
    }
    if r < -180.0 {
        r += 360.0;
    }
    r
}

fn time(srv: &mut Server, a: &[&str]) -> Vec<String> {
    use crate::cmd_tr::{int_in, ok, s as js, usage};
    // 정품 br.java
    if a.len() > 1 {
        match a[0] {
            "set" => {
                let n = match a[1] {
                    "day" => 1000,
                    "night" => 13000,
                    other => match int_in(other, 0, i32::MAX) {
                        Ok(n) => n,
                        Err(e) => return vec![e],
                    },
                };
                let t = srv.world.time;
                srv.level.set_time(t, n as i64);
                let pkt = srv.time_packet();
                srv.broadcast(pkt);
                return vec![ok("commands.time.set", &[js(n)])];
            }
            "add" => {
                let n = match int_in(a[1], 0, i32::MAX) {
                    Ok(n) => n,
                    Err(e) => return vec![e],
                };
                let day = srv.level.day_time() + n as i64;
                let t = srv.world.time;
                srv.level.set_time(t, day);
                let pkt = srv.time_packet();
                srv.broadcast(pkt);
                return vec![ok("commands.time.added", &[js(n)])];
            }
            "query" => {
                if a[1] == "daytime" {
                    let v = srv.level.day_time() % 2147483647;
                    set_query(srv, v as i32);
                    return vec![ok("commands.time.query", &[js(v)])];
                }
                if a[1] == "gametime" {
                    let v = srv.world.time % 2147483647;
                    set_query(srv, v as i32);
                    return vec![ok("commands.time.query", &[js(v)])];
                }
            }
            _ => {}
        }
    }
    vec![usage("commands.time.usage")]
}

fn weather(srv: &mut Server, a: &[&str]) -> Vec<String> {
    use crate::cmd_tr::{int_in, ok, usage};
    // 정품 bv.java
    if a.is_empty() || a.len() > 2 {
        return vec![usage("commands.weather.usage")];
    }
    let mut dur = (300 + (srv.rand() % 600) as i32) * 20;
    if let Some(s) = a.get(1) {
        match int_in(s, 1, 1000000) {
            Ok(n) => dur = n * 20,
            Err(e) => return vec![e],
        }
    }
    match a[0].to_ascii_lowercase().as_str() {
        "clear" => {
            srv.level.data.set("clearWeatherTime", Tag::Int(dur));
            srv.level.data.set("rainTime", Tag::Int(0));
            srv.level.data.set("thunderTime", Tag::Int(0));
            srv.level.data.set("thundering", Tag::Byte(0));
            crate::weather::set_raining(srv, false);
            vec![ok("commands.weather.clear", &[])]
        }
        "rain" => {
            srv.level.data.set("clearWeatherTime", Tag::Int(0));
            srv.level.data.set("rainTime", Tag::Int(dur));
            srv.level.data.set("thunderTime", Tag::Int(dur));
            srv.level.data.set("thundering", Tag::Byte(0));
            crate::weather::set_raining(srv, true);
            vec![ok("commands.weather.rain", &[])]
        }
        "thunder" => {
            srv.level.data.set("clearWeatherTime", Tag::Int(0));
            srv.level.data.set("rainTime", Tag::Int(dur));
            srv.level.data.set("thunderTime", Tag::Int(dur));
            srv.level.data.set("thundering", Tag::Byte(1));
            crate::weather::set_raining(srv, true);
            vec![ok("commands.weather.thunder", &[])]
        }
        _ => vec![usage("commands.weather.usage")],
    }
}

fn clear(srv: &mut Server, me: Option<usize>, src: Src, a: &[&str]) -> Vec<String> {
    use crate::cmd_tr::{err, int_in, s as js};
    // 정품 t.java: 대상 → 아이템(f) → data(a(s,-1)) → maxCount(a(s,-1)) → dataTag
    let t = match a.first() {
        Some(n) => match find(srv, me, src, n) {
            Some(t) => t,
            None => return vec![crate::cmd_tr::player_not_found_named(n)],
        },
        None => match need_player(me) {
            Ok(t) => t,
            Err(e) => return vec![e],
        },
    };
    let name = srv.players[t].name.clone();
    // [item] [data] [maxCount] [dataTag]
    let want_item: Option<i16> = match a.get(1) {
        Some(s) => match crate::block::item_by_name(s).or_else(|| s.parse::<i32>().ok().and_then(crate::block::item)) {
            Some(r) => Some(r.id as i16),
            None => return vec![crate::cmd_tr::item_not_found(s)],
        },
        None => None,
    };
    let want_data: i32 = match a.get(2) {
        Some(v) => match int_in(v, -1, i32::MAX) {
            Ok(n) => n,
            Err(e) => return vec![e],
        },
        None => -1,
    };
    let max_count: i32 = match a.get(3) {
        Some(v) => match int_in(v, -1, i32::MAX) {
            Ok(n) => n,
            Err(e) => return vec![e],
        },
        None => -1,
    };
    let tag = match a.get(4) {
        Some(_) => match crate::snbt::parse(&a[4..].join(" ")) {
            Ok(c) => Some(c),
            Err(e) => return vec![err("commands.clear.tagError", &[js(e)])],
        },
        None => None,
    };
    // wm.a(zw, data, maxCount, dn): mainInventory(36) → armorInventory(4) → 손에 든 것.
    // maxCount < 0 이면 전부, 0 이면 세기만, > 0 이면 그 개수까지만.
    let p = &mut srv.players[t];
    let mut removed = 0i32;
    let mut full = false;
    for pass in 0..3 {
        if full {
            break;
        }
        let slots: &mut [Option<crate::proto::Item>] = match pass {
            0 => &mut p.inv.main,
            1 => &mut p.inv.armor,
            _ => continue,
        };
        for slot in slots.iter_mut() {
            let Some(it) = slot else { continue };
            if want_item.is_some_and(|id| it.id != id) {
                continue;
            }
            if want_data >= 0 && it.damage as i32 != want_data {
                continue;
            }
            if let Some(tg) = &tag {
                let empty = crate::nbt::Compound::new();
                if !crate::cmd_run::nbt_matches(tg, it.tag.as_ref().unwrap_or(&empty)) {
                    continue;
                }
            }
            let n = it.count as i32;
            let take = if max_count <= 0 { n } else { (max_count - removed).min(n) };
            if take <= 0 {
                full = true;
                break;
            }
            removed += take;
            if max_count != 0 {
                it.count -= take as i8;
                if it.count <= 0 {
                    *slot = None;
                }
            }
            if max_count > 0 && removed >= max_count {
                full = true;
                break;
            }
        }
    }
    srv.send_inventory(t);
    // 정품 t.java: ☃.a(n.a.d, ☃xxxxx) — 0 이어도 적고 나서 실패를 던진다
    set_count(srv, 2, removed);
    if removed == 0 {
        return vec![err("commands.clear.failure", &[js(&name)])];
    }
    if max_count == 0 {
        // 세기만: sender.a 로 직접 (알림 아님)
        vec![crate::cmd_tr::direct(crate::cmd_tr::tr("commands.clear.testing", &[js(&name), js(removed)]))]
    } else {
        vec![crate::cmd_tr::ok("commands.clear.success", &[js(&name), js(removed)])]
    }
}

fn gamerule(srv: &mut Server, a: &[&str]) -> Vec<String> {
    // ---- isrv12c ---- 1.12 에만 있는 규칙은 1.12 일 때만 안다 (1.7.10·1.8.9 목록은 그대로)
    let ver = srv.props.ver;
    let has = move |k: &str| !crate::ver::RULES_112_ONLY.contains(&k) || ver >= crate::ver::SrvVer::V1_12_2;
    let known = |k: &str| has(k) && crate::level::DEFAULT_RULES.iter().any(|(n, _)| *n == k);
    let is_bool = |k: &str| has(k) && crate::level::DEFAULT_RULES.iter().any(|(n, v)| *n == k && (*v == "true" || *v == "false"));
    match (a.first(), a.get(1)) {
        (Some(k), Some(_)) => {
            // ai.java default: 없는 규칙도 그대로 만든다(norule 검사는 1개일 때만)
            let v = a[1..].join(" ");
            if is_bool(k) && v != "true" && v != "false" {
                return vec![crate::cmd_tr::err("commands.generic.boolean.invalid", &[crate::cmd_tr::s(&v)])];
            }
            srv.level.set_rule(k, &v);
            if *k == "doDaylightCycle" {
                let pkt = srv.time_packet();
                srv.broadcast(pkt);
            }
            if *k == "reducedDebugInfo" {
                for p in &srv.players {
                    let mut o = Out::id(0x1A);
                    o.i32(p.eid).i8(if v == "true" { 22 } else { 23 });
                    p.conn.send_raw(o.0.clone());
                }
            }
            // ---- isrv12c ---- 1.12 cl: new Object[]{k, v} (1.8.9 는 인자 없음)
            if ver >= crate::ver::SrvVer::V1_12_2 {
                return vec![crate::cmd_tr::ok("commands.gamerule.success", &[crate::cmd_tr::s(k), crate::cmd_tr::s(&v)])];
            }
            vec![crate::cmd_tr::ok("commands.gamerule.success", &[])]
        }
        (Some(k), None) => {
            if !known(k) {
                return vec![crate::cmd_tr::err("commands.gamerule.norule", &[crate::cmd_tr::s(k)])];
            }
            // 정품 adk.c(s): boolean 이면 1/0, 숫자 문자열이면 그 수, 아니면 0 (QueryResult)
            let v = srv.level.rule(k);
            let q = if v == "true" {
                1
            } else if v == "false" {
                0
            } else {
                v.parse::<i32>().unwrap_or(0)
            };
            set_query(srv, q);
            // sender.a(new fa(k).a(" = ").a(v)) — 글자 성분 직접
            vec![crate::cmd_tr::direct(serde_json::json!({"text": k, "extra": [" = ", srv.level.rule(k)]}))]
        }
        // 규칙 이름 목록: i.a(Object[]) joinNiceString ("a, b and c"), adk.b() = TreeMap 키 순(이름순)
        _ => {
            let mut names: Vec<&str> = crate::level::DEFAULT_RULES.iter().map(|(k, _)| *k).filter(|k| has(k)).collect();
            names.sort();
            vec![crate::cmd_tr::direct(serde_json::json!({"text": nice_join(&names)}))]
        }
    }
}

/// i.a(Object[]) joinNiceString: ", " 로 잇고 마지막만 " and "
pub fn nice_join(v: &[&str]) -> String {
    let mut o = String::new();
    for (i, x) in v.iter().enumerate() {
        if i > 0 {
            o.push_str(if i == v.len() - 1 { " and " } else { ", " });
        }
        o.push_str(x);
    }
    o
}

fn kill(srv: &mut Server, me: Option<usize>, src: Src, a: &[&str]) -> Vec<String> {
    // 정품 am.java: 대상.G() onKillCommand → pr.G() = a(ow.j outOfWorld, Float.MAX_VALUE),
    // 성공 줄 commands.kill.successful [대상.f_() 이름 성분]
    // 1.7.10 aw.b: 인자를 보지 않고 y.b(sender) 를 죽인다. 성공 줄은 인자 없는 commands.kill.success
    let v17 = crate::ver::current() == crate::ver::SrvVer::V1_7_10;
    let t = if a.is_empty() || v17 {
        match need_player(me) {
            Ok(t) => crate::cmd_sel::Target::Player(t),
            Err(e) => return vec![e],
        }
    } else {
        match crate::cmd_sel::one_entity(srv, me, src, a[0]) {
            Ok(t) => t,
            Err(_) => return vec![crate::cmd_tr::entity_err(a[0])],
        }
    };
    let shown = crate::cmd_tr::target_display(srv, t);
    match t {
        crate::cmd_sel::Target::Player(i) => {
            // ow.j outOfWorld 는 m()(setDamageBypassesArmor)·k()(setDamageAllowedInCreativeMode) — 크리에이티브도 죽는다.
            // tick::hurt 가 크리에이티브·관전을 거르므로 잠깐 서바이벌로 둔다 (관전은 정품 pr.a 도 isEntityInvulnerable 로 막지 않음 — 미확인).
            let name = srv.players[i].name.clone();
            let mode = srv.players[i].mode;
            srv.players[i].mode = 0;
            srv.players[i].hurt_time = 0;
            crate::tick::hurt(srv, i, f32::MAX, &serde_json::json!({"translate": "death.attack.outOfWorld", "with": [name]}).to_string(), false);
            srv.players[i].mode = mode;
        }
        crate::cmd_sel::Target::Mob(i) => {
            let eid = srv.mobs.list[i].eid;
            crate::mob::living::hurt_mob(srv, eid, f32::MAX, crate::mob::living::Source::OutOfWorld, None, None);
        }
        // ---- c1102 ---- pk.G() = J() setDead: 수레·보트·아이템 등은 그냥 사라진다 (수레·보트 아이템은 안 떨굼)
        crate::cmd_sel::Target::Other(e) => {
            if !crate::hanging::kill(srv, e) && !crate::armorstand::kill(srv, e) {
                crate::vehicle::kill(srv, e)
            }
        }
    }
    if v17 {
        // var1.a(new fr(...)): 보낸 사람에게만 (y.a notifyOperators 아님)
        return vec![crate::cmd_tr::direct(crate::cmd_tr::tr("commands.kill.success", &[]))];
    }
    vec![crate::cmd_tr::ok("commands.kill.successful", &[shown])]
}

fn spawnpoint(srv: &mut Server, me: Option<usize>, src: Src, a: &[&str]) -> Vec<String> {
    // 정품 bh.java
    if a.len() > 1 && a.len() < 4 {
        return vec![crate::cmd_tr::usage("commands.spawnpoint.usage")];
    }
    let t = if a.is_empty() {
        match need_player(me) {
            Ok(t) => t,
            Err(e) => return vec![e],
        }
    } else {
        match find(srv, me, src, a[0]) {
            Some(t) => t,
            None => return vec![crate::cmd_tr::player_not_found_named(a[0])],
        }
    };
    let base = block_base(src);
    let pos = if a.len() > 3 {
        match crate::cmd_tr::block_pos(base, a, 1, true) {
            Ok(p) => p,
            Err(e) => return vec![e],
        }
    } else {
        let p = &srv.players[t];
        (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32)
    };
    let p = &mut srv.players[t];
    p.spawn_point = Some(pos);
    // bd: setSpawnPoint(pos, true) — 강제 스폰
    p.spawn_forced = true;
    vec![crate::cmd_tr::ok("commands.spawnpoint.success", &[crate::cmd_tr::s(&p.name), crate::cmd_tr::s(pos.0), crate::cmd_tr::s(pos.1), crate::cmd_tr::s(pos.2)])]
}

fn setworldspawn(srv: &mut Server, src: Src, a: &[&str]) -> Vec<String> {
    if a.is_empty() {
        let pos = { let b = block_base(src); (b.0 as i32, b.1 as i32, b.2 as i32) };
        srv.level.set_spawn(pos.0, pos.1, pos.2);
        let mut o = Out::id(0x05);
        o.pos(pos.0, pos.1, pos.2);
        srv.broadcast(o);
        return vec![crate::cmd_tr::ok("commands.setworldspawn.success", &[crate::cmd_tr::s(pos.0), crate::cmd_tr::s(pos.1), crate::cmd_tr::s(pos.2)])];
    }
    if a.len() != 3 {
        return vec![crate::cmd_tr::usage("commands.setworldspawn.usage")];
    }
    let base = block_base(src);
    let pos = match crate::cmd_tr::block_pos(base, a, 0, true) {
        Ok(p) => p,
        Err(e) => return vec![e],
    };
    srv.level.set_spawn(pos.0, pos.1, pos.2);
    let mut o = Out::id(0x05);
    o.pos(pos.0, pos.1, pos.2);
    srv.broadcast(o);
    vec![crate::cmd_tr::ok("commands.setworldspawn.success", &[crate::cmd_tr::s(pos.0), crate::cmd_tr::s(pos.1), crate::cmd_tr::s(pos.2)])]
}

fn difficulty(srv: &mut Server, a: &[&str]) -> Vec<String> {
    if a.is_empty() {
        return vec![crate::cmd_tr::usage("commands.difficulty.usage")];
    }
    let s = a[0].to_ascii_lowercase();
    let d = match s.as_str() {
        "peaceful" | "p" => 0,
        "easy" | "e" => 1,
        "normal" | "n" => 2,
        "hard" | "h" => 3,
        // ag.e: oj.a(a(s, 0, 3))
        _ => match crate::cmd_tr::int_in(a[0], 0, 3) {
            Ok(n) => n,
            Err(e) => return vec![e],
        },
    };
    srv.level.data.set("Difficulty", Tag::Byte(d as i8));
    let mut o = Out::id(0x41);
    o.u8(d as u8);
    srv.broadcast(o);
    // commands.difficulty.success [new fb(oj.b())] — options.difficulty.* 키 성분
    let dk = ["options.difficulty.peaceful", "options.difficulty.easy", "options.difficulty.normal", "options.difficulty.hard"][d as usize];
    vec![crate::cmd_tr::ok("commands.difficulty.success", &[crate::cmd_tr::tr(dk, &[])])]
}

fn xp(srv: &mut Server, me: Option<usize>, src: Src, a: &[&str]) -> Vec<String> {
    if a.is_empty() {
        return vec![crate::cmd_tr::usage("commands.xp.usage")];
    }
    let mut s = a[0];
    let levels = s.ends_with('l') || s.ends_with('L');
    if levels && s.len() > 1 {
        s = &s[..s.len() - 1];
    }
    let Ok(mut n) = s.parse::<i32>() else { return vec![crate::cmd_tr::num_invalid(s)] };
    let negative = n < 0;
    if negative {
        n = -n;
    }
    let t = match a.get(1) {
        Some(name) => match find(srv, me, src, name) {
            Some(t) => t,
            None => return vec![crate::cmd_tr::player_not_found_named(name)],
        },
        None => match need_player(me) {
            Ok(t) => t,
            Err(e) => return vec![e],
        },
    };
    let name = srv.players[t].name.clone();
    // 정품 ae.java: 바꾸기 전 값 — 레벨 모드면 bB(경험 레벨), 아니면 bC(총 경험치)
    set_query(srv, if levels { srv.players[t].xp_level } else { srv.players[t].xp_total });
    if levels {
        // ---- iscmd (audit712 #10) ---- 정품 ae: wn.a(int) addExperienceLevel (5 레벨마다 소리, 0 아래면 모두 0)
        if negative {
            crate::xp::add_levels(srv, t, -n);
            srv.send_xp(t);
            return vec![crate::cmd_tr::ok("commands.xp.success.negative.levels", &[crate::cmd_tr::s(n), crate::cmd_tr::s(&name)])];
        }
        crate::xp::add_levels(srv, t, n);
        srv.send_xp(t);
        return vec![crate::cmd_tr::ok("commands.xp.success.levels", &[crate::cmd_tr::s(n), crate::cmd_tr::s(&name)])];
    }
    if negative {
        // 정품 키 철자 그대로 (widthdraw)
        return vec![crate::cmd_tr::err("commands.xp.failure.widthdrawXp", &[])];
    }
    // ---- iscmd (audit712 #10) ---- 정품 ae.java:53 → wn.u(int) addExperience: 막대·레벨까지 올린다 (점수 s(int) 는 isrv 에 칸이 없음 — 미확인)
    crate::xp::add_xp(srv, t, n);
    vec![crate::cmd_tr::ok("commands.xp.success", &[crate::cmd_tr::s(n), crate::cmd_tr::s(&name)])]
}

#[cfg(test)]
mod tp_entity_tests {
    /// bn: 몹을 좌표로, 플레이어를 몹에게 (i.b getEntity 가 몹도 찾는다). 몹 각도는 늘 ns.g
    #[test]
    fn tp_moves_mobs_and_to_mobs() {
        let mut srv = crate::server::test_server("tpent", 2);
        let (conn, rx) = crate::conn::Conn::test();
        std::mem::forget(rx);
        let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
        p.joined = true;
        p.x = 0.5;
        p.y = 4.0;
        p.z = 0.5;
        srv.players.push(p);
        let z = crate::mob::summon(&mut srv, crate::mob::Kind::Zombie, 2.5, 4.0, 2.5);
        let out = super::run_at_perm(&mut srv, Some(0), None, "tp @e[type=Zombie] 10 5 12 270 0", (0.5, 4.0, 0.5));
        assert!(out.iter().any(|l| l.contains("commands.tp.success.coordinates")), "{out:?}");
        let m = srv.mobs.list.iter().find(|m| m.eid == z).unwrap();
        assert_eq!((m.b.pos.x, m.b.pos.y, m.b.pos.z), (10.5, 5.0, 12.5), "bn: x·z 는 a(.., true) 가운데 +0.5");
        assert_eq!(m.yaw, -90.0, "270 → ns.g = −90");
        let out = super::run_at_perm(&mut srv, Some(0), None, "tp a @e[type=Zombie]", (0.5, 4.0, 0.5));
        assert!(out.iter().any(|l| l.contains("commands.tp.success")), "{out:?}");
        assert_eq!(srv.players[0].x, 10.5);
        assert_eq!(srv.players[0].z, 12.5);
    }
}

#[cfg(test)]
mod v17_tests {
    use crate::ver::{set_current, SrvVer};
    struct V17;
    impl Drop for V17 {
        fn drop(&mut self) {
            set_current(SrvVer::V1_8_9);
        }
    }
    fn srv2() -> crate::server::Server {
        let mut srv = crate::server::test_server("v17cmd", 2);
        for (k, n) in ["a", "b"].iter().enumerate() {
            let (conn, rx) = crate::conn::Conn::test();
            std::mem::forget(rx);
            // isrvsec: 사람마다 다른 UUID (예전엔 둘 다 1 — op 판정이 UUID 를 보게 되자 b 도 op 로 잡혔다)
            let mut p = crate::player::Player::new(k as i32 + 1, n.to_string(), k as u128 + 1, conn);
            p.joined = true;
            p.x = 0.5 + k as f64 * 10.0;
            p.y = 4.0;
            p.z = 0.5;
            p.yaw = 30.0 + k as f32;
            p.pitch = 5.0;
            srv.players.push(p);
        }
        srv.perms.ops.push(crate::perm::OpEntry { uuid: srv.players[0].uuid, name: "a".into(), level: 4, bypass: false });
        srv
    }

    /// 1.7.10 bv: y 도 정수면 +0.5, 회전은 그대로, 6 인자 회전 없음, x·z ±30000000
    #[test]
    fn tp17_coordinates() {
        let mut srv = srv2();
        set_current(SrvVer::V1_7_10);
        let _g = V17;
        let out = super::run_at_perm(&mut srv, Some(0), Some(0), "tp 10 5 12", (0.5, 4.0, 0.5));
        assert!(out.iter().any(|l| l.contains("commands.tp.success.coordinates")), "{out:?}");
        assert_eq!((srv.players[0].x, srv.players[0].y, srv.players[0].z), (10.5, 5.5, 12.5));
        assert_eq!(srv.players[0].yaw, 30.0);
        let out = super::run_at_perm(&mut srv, Some(0), Some(0), "tp b ~1 ~ ~-2.5", (0.5, 4.0, 0.5));
        assert!(out.iter().any(|l| l.contains("commands.tp.success.coordinates")), "{out:?}");
        assert_eq!((srv.players[1].x, srv.players[1].y, srv.players[1].z), (11.5, 4.0, -2.0));
        let out = super::run_at_perm(&mut srv, Some(0), Some(0), "tp 30000001 4 0", (0.5, 4.0, 0.5));
        assert!(out.iter().any(|l| l.contains("commands.generic.double.tooBig")), "{out:?}");
        let out = super::run_at_perm(&mut srv, Some(0), Some(0), "tp 1 x 0", (0.5, 4.0, 0.5));
        assert!(out.iter().any(|l| l.contains("commands.generic.num.invalid")), "{out:?}");
        // 1.8 에선 6 인자가 회전 — 1.7 은 5 개 이상이면 아무것도 안 한다
        let before = (srv.players[0].x, srv.players[0].yaw);
        let _ = super::run_at_perm(&mut srv, Some(0), Some(0), "tp a 1 4 1 90 0", (0.5, 4.0, 0.5));
        assert_eq!((srv.players[0].x, srv.players[0].yaw), before);
    }

    /// 1.7.10 bv: 플레이어에게 — 목적지의 yaw·pitch 를 가져온다
    #[test]
    fn tp17_to_player() {
        let mut srv = srv2();
        set_current(SrvVer::V1_7_10);
        let _g = V17;
        let out = super::run_at_perm(&mut srv, Some(0), Some(0), "tp b", (0.5, 4.0, 0.5));
        assert!(out.iter().any(|l| l.contains("commands.tp.success")), "{out:?}");
        assert_eq!((srv.players[0].x, srv.players[0].yaw), (10.5, 31.0));
        let out = super::run_at_perm(&mut srv, Some(0), Some(0), "tp nobody", (0.5, 4.0, 0.5));
        assert!(out.iter().any(|l| l.contains("commands.generic.player.notFound")), "{out:?}");
    }

    /// 1.7.10 mw.a(int, String): op 아니면 tell·help·me·(싱글)seed 뿐. kill 은 레벨 0, kick 은 2
    #[test]
    fn can_use17() {
        let srv = srv2();
        set_current(SrvVer::V1_7_10);
        let _g = V17;
        assert!(super::can_use(&srv, 1, "tell"));
        assert!(super::can_use(&srv, 1, "me"));
        assert!(!super::can_use(&srv, 1, "kill"));
        assert!(!super::can_use(&srv, 1, "list"));
        assert!(super::can_use(&srv, 0, "kill"));
        // ---- wsel ---- mw.a: seed 는 통합 서버(!X())에서만 비op 허용
        assert!(!srv.props.dedicated);
        assert!(super::can_use(&srv, 1, "seed"));
        let mut srv = srv;
        srv.props.dedicated = true;
        assert!(!super::can_use(&srv, 1, "seed"), "전용 1.7.10 서버: 비op seed 거절");
        assert!(super::can_use(&srv, 1, "tell"));
        assert!(!super::can_use(&srv, 1, "tp"), "비op tp → commands.generic.permission (z.a)");
        assert_eq!(super::level_of("kill"), 0);
        assert_eq!(super::level_of("kick"), 2);
        drop(_g);
        assert_eq!(super::level_of("kill"), 2);
        assert_eq!(super::level_of("kick"), 3);
    }

    /// 1.7.10 aw: 인자는 무시하고 보낸 사람을 죽인다. 성공 줄은 보낸 사람에게만 commands.kill.success
    #[test]
    fn kill17_self_only() {
        let mut srv = srv2();
        set_current(SrvVer::V1_7_10);
        let _g = V17;
        let out = super::run_at_perm(&mut srv, Some(0), Some(0), "kill b", (0.5, 4.0, 0.5));
        assert!(out.iter().any(|l| l.contains("commands.kill.success")), "{out:?}");
        assert!(srv.players[0].health <= 0.0);
        assert!(srv.players[1].health > 0.0);
    }
}
