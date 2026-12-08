//! 새로 옮긴 명령들: testforblocks(v), trigger(bu), debug(x), save-on(ba)/save-off(az),
//! ban-ip(q)/pardon-ip(as), setidletimeout(bg), publish(aw), achievement(p), stats(bk).
//! 정품 클래스의 조건·순서·메시지 키를 그대로 옮겼고, 옮기지 못한 부분은 주석에 적었다.

use crate::nbt::{Compound, Tag};
use crate::server::Server;

pub fn command(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Option<Vec<String>> {
    let Some(&cmd) = a.first() else { return None };
    let args = &a[1..];
    Some(match cmd {
        "testforblocks" => testforblocks(srv, me, src, args),
        "trigger" => trigger(srv, me, args),
        "debug" => debug(srv, args),
        "save-on" => save_on(srv),
        "save-off" => save_off(srv),
        "ban-ip" => ban_ip(srv, me, args),
        "pardon-ip" => pardon_ip(srv, args),
        "setidletimeout" => setidletimeout(srv, args),
        "publish" => publish(srv),
        "achievement" => achievement(srv, me, src, args),
        "stats" => stats(srv, me, src, args),
        _ => return None,
    })
}

// ───────── 공통 ─────────

use crate::cmd_tr as tr;
use serde_json::Value;

/// 정품 i.a(sender, args, i, false) — 기준은 보낸 사람 블록 자리(cj = floor)
fn pos3(src: (f64, f64, f64), a: &[&str]) -> Result<(i32, i32, i32), String> {
    tr::block_pos(crate::cmd::block_base(src), a, 0, false)
}

/// 정품 q.a 정규식 `^([01]?\d\d?|2[0-4]\d|25[0-5])\.…$`
pub fn is_ip(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 4 {
        return false;
    }
    parts.iter().all(|p| {
        if p.is_empty() || p.len() > 3 {
            return false;
        }
        if !p.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        let n: u32 = p.parse().unwrap();
        if n > 255 {
            return false;
        }
        // [01]?\d\d? : 1~2 자리는 그대로, 3 자리는 100..199 만 (2xx 는 아래 가지)
        if p.len() == 3 && n < 100 {
            return false;
        }
        // 2[0-4]\d | 25[0-5]
        if p.len() == 3 && p.as_bytes()[0] == b'2' && n > 255 {
            return false;
        }
        true
    })
}

// ───────── /testforblocks (v) ─────────

fn testforblocks(srv: &mut Server, _me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.len() < 9 {
        return vec![tr::usage("commands.compare.usage")];
    }
    // 정품 v.java: ☃.a(n.a.b, 0)
    crate::cmd::set_count(srv, 0, 0);
    let (x1, y1, z1) = match pos3(src, &a[0..3]) {
        Ok(p) => p,
        Err(e) => return vec![e],
    };
    let (x2, y2, z2) = match pos3(src, &a[3..6]) {
        Ok(p) => p,
        Err(e) => return vec![e],
    };
    let (dx, dy, dz) = match pos3(src, &a[6..9]) {
        Ok(p) => p,
        Err(e) => return vec![e],
    };
    let (mnx, mxx) = (x1.min(x2), x1.max(x2));
    let (mny, mxy) = (y1.min(y2), y1.max(y2));
    let (mnz, mxz) = (z1.min(z2), z1.max(z2));
    let (ex, ey, ez) = (dx + mxx - mnx, dy + mxy - mny, dz + mxz - mnz);
    let volume = (mxx - mnx + 1) as i64 * (mxy - mny + 1) as i64 * (mxz - mnz + 1) as i64;
    if volume > 524288 {
        return vec![tr::err("commands.compare.tooManyBlocks", &[tr::s(volume), tr::s(524288)])];
    }
    if mny < 0 || mxy >= 256 || ey < 0 || ey >= 256 {
        return vec![tr::err("commands.compare.outOfWorld", &[])];
    }
    for cx in (mnx >> 4)..=(mxx >> 4) {
        for cz in (mnz >> 4)..=(mxz >> 4) {
            if !srv.world.is_loaded(cx, cz) {
                return vec![tr::err("commands.compare.outOfWorld", &[])];
            }
        }
    }
    for cx in (dx >> 4)..=(ex >> 4) {
        for cz in (dz >> 4)..=(ez >> 4) {
            if !srv.world.is_loaded(cx, cz) {
                return vec![tr::err("commands.compare.outOfWorld", &[])];
            }
        }
    }
    let masked = a.len() > 9 && a[9] == "masked";
    let ox = dx - mnx;
    let oy = dy - mny;
    let oz = dz - mnz;
    let mut n = 0i32;
    for z in mnz..=mxz {
        for y in mny..=mxy {
            for x in mnx..=mxx {
                let sa = srv.world.get(x, y, z);
                if masked && sa >> 4 == 0 {
                    continue;
                }
                let (bx, by, bz) = (x + ox, y + oy, z + oz);
                let sb = srv.world.get(bx, by, bz);
                if sa != sb {
                    return vec![tr::err("commands.compare.failed", &[])];
                }
                let ta = crate::tile::get_nbt(srv, x, y, z);
                let tb = crate::tile::get_nbt(srv, bx, by, bz);
                match (ta, tb) {
                    (Some(mut na), Some(mut nb)) => {
                        na.0.retain(|(k, _)| k != "x" && k != "y" && k != "z");
                        nb.0.retain(|(k, _)| k != "x" && k != "y" && k != "z");
                        if na != nb {
                            return vec![tr::err("commands.compare.failed", &[])];
                        }
                    }
                    (Some(_), None) => return vec![tr::err("commands.compare.failed", &[])],
                    _ => {}
                }
                n += 1;
            }
        }
    }
    crate::cmd::set_count(srv, 0, n);
    vec![tr::ok("commands.compare.success", &[tr::s(n)])]
}

// ───────── /trigger (bu) ─────────

fn trigger(srv: &mut Server, me: Option<usize>, a: &[&str]) -> Vec<String> {
    if a.len() < 3 {
        return vec![tr::usage("commands.trigger.usage")];
    }
    // lf 이거나 c.f() 가 lf 여야 한다
    let Some(i) = me else { return vec![tr::err("commands.trigger.invalidPlayer", &[])] };
    let name = srv.players[i].name.clone();
    let bad = || vec![tr::err("commands.trigger.invalidObjective", &[tr::s(a[0])])];
    // auo.b(이름) 이 있고 기준이 auu.c(trigger)
    match srv.scoreboard.objective(a[0]) {
        Some(obj) if obj.criteria == "trigger" => {}
        _ => return bad(),
    }
    // i.a(String) parseInt 가 점수 확인보다 먼저
    let v = match a[2].parse::<i32>() {
        Ok(v) => v,
        Err(_) => return vec![tr::num_invalid(a[2])],
    };
    // auo.b(name, objective) 가 거짓이면 invalidObjective
    let Some(cur) = srv.scoreboard.score(&name, a[0]) else { return bad() };
    if cur.locked {
        return vec![tr::err("commands.trigger.disabled", &[tr::s(a[0])])];
    }
    let cur = cur.value;
    let val = match a[1] {
        "set" => v,
        "add" => cur.wrapping_add(v),
        m => return vec![tr::err("commands.trigger.invalidMode", &[tr::s(m)])],
    };
    // aum.c / aum.a(int) 다음 aum.a(true) 잠금
    crate::scoreboard::set_value(srv, &name, a[0], val);
    srv.scoreboard.ensure_score(&name, a[0]).locked = true;
    if srv.level.rule_bool("sendCommandFeedback") {
        vec![tr::ok("commands.trigger.success", &[tr::s(a[0]), tr::s(a[1]), tr::s(a[2])])]
    } else {
        vec![]
    }
}

// ───────── /debug (x) ─────────

/// 정품 x(CommandDebug) 30-66: start 는 MinecraftServer.N().au()(= 다음 틱에 profiler.a=true, c.a()),
/// 시작 ms·틱을 적는다. stop 은 profiler 가 켜져 있지 않으면 commands.debug.notStarted,
/// 켜져 있으면 debug/profile-results-yyyy-MM-dd_HH.mm.ss.txt 를 쓰고 profiler.a=false.
fn debug(srv: &mut Server, a: &[&str]) -> Vec<String> {
    if a.is_empty() || a.len() != 1 {
        return vec![tr::usage("commands.debug.usage")];
    }
    match a[0] {
        "start" => {
            srv.debug = Some((crate::level::now_ms(), srv.tick));
            srv.debug_pending = true;
            vec![tr::ok("commands.debug.start", &[])]
        }
        "stop" => {
            if !srv.prof.tree.a {
                return vec![tr::err("commands.debug.notStarted", &[])];
            }
            let Some((start_ms, start_tick)) = srv.debug.take() else {
                // 계측기는 켜졌는데 시작 시각이 없다 (있을 수 없지만) — 정품은 notStarted
                return vec![tr::err("commands.debug.notStarted", &[])];
            };
            let ms = (crate::level::now_ms() - start_ms).max(0);
            let ticks = srv.tick.saturating_sub(start_tick) as i32;
            let path = write_profile(srv, ms, ticks);
            srv.prof.tree.a = false;
            if let Some(p) = &path {
                eprintln!("[isrv] 프로파일 결과: {}", p.display());
            }
            // commands.debug.stop [float 초, 틱] — Float.toString 으로 바뀌어 들어간다 (%.2f 는 클라 번역문 쪽)
            vec![tr::ok("commands.debug.stop", &[tr::s(crate::cmd::jfloat(ms as f32 / 1000.0)), tr::s(ticks)])]
        }
        _ => vec![tr::usage("commands.debug.usage")],
    }
}

/// 정품 x.b(long,int) + a(long,int): 프로파일 결과 파일 본문
fn profile_text(srv: &mut Server, ms: i64, ticks: i32) -> String {
    let mut s = String::new();
    s.push_str("---- Minecraft Profiler Results ----\n");
    s.push_str("// ");
    s.push_str(witty());
    s.push_str("\n\n");
    s.push_str(&format!("Time span: {ms} ms\n"));
    s.push_str(&format!("Tick span: {ticks} ticks\n"));
    let tps = ticks as f32 / (ms as f32 / 1000.0);
    s.push_str(&format!("// This is approximately {tps:.2} ticks per second. It should be 20 ticks per second\n\n"));
    s.push_str("--- BEGIN PROFILE DUMP ---\n\n");
    dump_section(srv, 0, "root", &mut s);
    s.push_str("--- END PROFILE DUMP ---\n\n");
    s
}

/// 정품 x.a(int, String, StringBuilder) — 재귀로 자식 구간을 찍는다
fn dump_section(srv: &mut Server, depth: usize, name: &str, s: &mut String) {
    let Some(rows) = srv.prof.tree.data(name) else { return };
    // 정품: list.size() >= 3 일 때만 찍는다 (자기 자신 + 자식 + unspecified)
    if rows.len() < 3 {
        return;
    }
    for r in rows.iter().skip(1) {
        s.push_str(&format!("[{depth:02}] "));
        for _ in 0..depth {
            s.push(' ');
        }
        s.push_str(&format!("{} - {:.2}%/{:.2}%\n", r.name, r.pct_parent, r.pct_root));
        if r.name != "unspecified" {
            let child = format!("{name}.{}", r.name);
            dump_section(srv, depth + 1, &child, s);
        }
    }
}

/// 정품 x.d() — nanoTime % 14 로 고르는 한 줄
fn witty() -> &'static str {
    const LINES: [&str; 14] = [
        "Shiny numbers!",
        "Am I not running fast enough? :(",
        "I'm working as hard as I can!",
        "Will I ever be good enough for you? :(",
        "Speedy. Zoooooom!",
        "Hello world",
        "40% better than a crash report.",
        "Now with extra numbers",
        "Now with less numbers",
        "Now with the same numbers",
        "You should add flames to things, it makes them go faster!",
        "Do you feel the need for... optimization?",
        "*cracks redstone whip*",
        "Maybe if you treated it better then it'll have more motivation to work faster! Poor server.",
    ];
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    LINES[(n % LINES.len() as u128) as usize]
}

/// 정품 x.a(long,int): `new File(MinecraftServer.N().d("debug"), "profile-results-" + yyyy-MM-dd_HH.mm.ss + ".txt")`.
/// 정품 통합 서버는 게임 폴더 아래 debug/ 에 쓴다 — isrv 는 세계 폴더 아래 debug/ 로 둔다 (docs/lanes/rs-perf2.md).
fn write_profile(srv: &mut Server, ms: i64, ticks: i32) -> Option<std::path::PathBuf> {
    let dir = srv.level.dir.join("debug");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("profile-results-{}.txt", crate::level::stamp(crate::level::now_ms())));
    let text = profile_text(srv, ms, ticks);
    match std::fs::write(&path, text) {
        Ok(()) => Some(path),
        Err(e) => {
            eprintln!("[isrv] 프로파일 결과를 쓰지 못했다 {}: {e}", path.display());
            None
        }
    }
}

// ───────── /save-on · /save-off (ba · az) ─────────

fn save_off(srv: &mut Server) -> Vec<String> {
    if !srv.auto_save {
        return vec![tr::err("commands.save-off.alreadyOff", &[])];
    }
    srv.auto_save = false;
    vec![tr::ok("commands.save.disabled", &[])]
}

fn save_on(srv: &mut Server) -> Vec<String> {
    if srv.auto_save {
        return vec![tr::err("commands.save-on.alreadyOn", &[])];
    }
    srv.auto_save = true;
    vec![tr::ok("commands.save.enabled", &[])]
}

// ───────── /ban-ip (q) · /pardon-ip (as) ─────────

fn ban_ip(srv: &mut Server, me: Option<usize>, a: &[&str]) -> Vec<String> {
    if a.is_empty() || a[0].len() <= 1 {
        return vec![tr::usage("commands.banip.usage")];
    }
    let reason = if a.len() >= 2 { a[1..].join(" ") } else { "Banned by an operator.".to_string() };
    let target = a[0];
    let (ip, players): (String, Vec<usize>) = if is_ip(target) {
        let list = srv.players.iter().enumerate().filter(|(_, p)| p.ip == target).map(|(i, _)| i).collect();
        (target.to_string(), list)
    } else {
        let Some(i) = srv.players.iter().position(|p| p.name.eq_ignore_ascii_case(target)) else {
            return vec![tr::err("commands.banip.invalid", &[])];
        };
        (srv.players[i].ip.clone(), vec![i])
    };
    if ip.is_empty() {
        return vec![tr::err("commands.banip.invalid", &[])];
    }
    // q.a(m,String,String): lw.a(lv) — 이미 있으면 같은 자리에서 새 항목으로 바꾼다 (HashMap put)
    {
        let source = me.map(|i| srv.players[i].name.clone()).unwrap_or_else(|| "Server".into());
        let e = crate::perm::IpBanEntry { ip: ip.clone(), created: crate::perm::fmt_time(crate::level::now_ms()), source, expires: "forever".into(), reason };
        match srv.perms.ip_bans.iter().position(|b| b.ip == ip) {
            Some(k) => srv.perms.ip_bans[k] = e,
            None => srv.perms.ip_bans.push(e),
        }
        let dir = srv.level.dir.clone();
        srv.perms.save_ip_bans(&dir);
    }
    let names: Vec<String> = players.iter().map(|i| srv.players[*i].name.clone()).collect();
    for i in &players {
        srv.players[*i].conn.kick("You have been IP banned.");
    }
    if names.is_empty() {
        vec![tr::ok("commands.banip.success", &[tr::s(&ip)])]
    } else {
        vec![tr::ok("commands.banip.success.players", &[tr::s(&ip), tr::s(join_and(&names))])]
    }
}

fn pardon_ip(srv: &mut Server, a: &[&str]) -> Vec<String> {
    if a.len() != 1 || a[0].len() <= 1 {
        return vec![tr::usage("commands.unbanip.usage")];
    }
    if !is_ip(a[0]) {
        return vec![tr::err("commands.unbanip.invalid", &[])];
    }
    // 정품 as.java: 정규식이 맞으면 목록에 있든 없든 지우고 성공을 알린다
    srv.perms.ip_bans.retain(|b| b.ip != a[0]);
    let dir = srv.level.dir.clone();
    srv.perms.save_ip_bans(&dir);
    vec![tr::ok("commands.unbanip.success", &[tr::s(a[0])])]
}

fn join_and(v: &[String]) -> String {
    match v.len() {
        0 => String::new(),
        1 => v[0].clone(),
        _ => format!("{} and {}", v[..v.len() - 1].join(", "), v[v.len() - 1]),
    }
}

// ───────── /setidletimeout (bg) ─────────

fn setidletimeout(srv: &mut Server, a: &[&str]) -> Vec<String> {
    if a.len() != 1 {
        return vec![tr::usage("commands.setidletimeout.usage")];
    }
    let n = match tr::int_in(a[0], 0, i32::MAX) {
        Ok(n) => n,
        Err(e) => return vec![e],
    };
    srv.idle_timeout = n;
    // ko.d(int): server.properties 의 player-idle-timeout 도 고쳐 쓴다
    srv.props.set("player-idle-timeout", &n.to_string());
    vec![tr::ok("commands.setidletimeout.success", &[tr::s(n)])]
}

// ───────── /publish (aw) ─────────

fn publish(srv: &mut Server) -> Vec<String> {
    // isrvsec: aw CommandPublishLocalServer 는 통합 서버(ServerCommandManager 의 `!MinecraftServer.ae()` 갈래)에만 있다.
    // 전용 서버면 없는 명령 — 공개 서버에서 0.0.0.0 LAN 포트를 열지 못하게
    if srv.props.dedicated {
        return vec![tr::err("commands.generic.notFound", &[])];
    }
    // 정품 aw: MinecraftServer.a(adp.a.b, false) → bpo.shareToLAN(서바이벌·치트 없음).
    // 1.8.9 통합 서버는 LAN 포트를 새로 열고 bpr(ThreadLanServerPing)만 띄운다 — UPnP 없음
    // (bpo.java 249-269). 실패하면 commands.publish.failed.
    match srv.share_lan(0, false) {
        Some(port) => vec![tr::ok("commands.publish.started", &[tr::s(port)])],
        None => vec![tr::ok("commands.publish.failed", &[])],
    }
}

// ───────── /achievement (p) ─────────

fn achievement(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.len() < 2 {
        return vec![tr::usage("commands.achievement.usage")];
    }
    let name = a[1];
    // p.java 28-31: na.a(이름) — 업적이든 일반 통계든 같은 표에서 찾는다
    enum One {
        All,
        Ach(usize),
        Stat(String),
    }
    let one = if name == "*" {
        One::All
    } else if let Some(i) = crate::achievement::lookup(name) {
        One::Ach(i)
    } else if crate::stats::is_stat(name) {
        One::Stat(name.to_string())
    } else {
        return vec![tr::err("commands.achievement.unknownAchievement", &[tr::s(name)])];
    };
    let t = if a.len() >= 3 {
        match crate::cmd_sel::one_player(srv, me, src, a[2]) {
            Ok(i) => i,
            Err(e) => return vec![e],
        }
    } else {
        match me {
            Some(i) => i,
            // i.b(m): cd("You must specify…") — 번역 키 자리에 영어 문장 그대로 (en_US 에 없어 그대로 보인다)
            None => return vec![tr::err("You must specify which player you wish to perform this action on.", &[])],
        }
    };
    let give = a[0].eq_ignore_ascii_case("give");
    let take = a[0].eq_ignore_ascii_case("take");
    if !give && !take {
        return vec![];
    }
    // lf.e_() = 이름 글자, mw.j() = 통계 성분
    let pname = srv.players[t].name.clone();
    let st = |id: &str| -> Value { crate::stats::component(id) };
    let ach = |i: usize| -> Value { crate::stats::component(&crate::achievement::key(i)) };
    match one {
        One::Stat(id) => {
            // 업적이 아닌 통계: give = lf.b(mw) (+1), take = lf.a(mw) (0)
            if give {
                srv.add_stat(t, &id, 1);
                vec![tr::ok("commands.achievement.give.success.one", &[tr::s(&pname), st(&id)])]
            } else {
                srv.set_stat(t, &id, 0);
                vec![tr::ok("commands.achievement.take.success.one", &[st(&id), tr::s(&pname)])]
            }
        }
        One::All => {
            if give {
                for i in 0..crate::achievement::ACHIEVEMENTS.len() {
                    give_one(srv, t, i, true);
                }
                vec![tr::ok("commands.achievement.give.success.all", &[tr::s(&pname)])]
            } else {
                for i in (0..crate::achievement::ACHIEVEMENTS.len()).rev() {
                    take_one(srv, t, i, true);
                }
                vec![tr::ok("commands.achievement.take.success.all", &[tr::s(&pname)])]
            }
        }
        One::Ach(i) => {
            if give {
                if crate::achievement::has(&srv.players[t].stats, i) {
                    return vec![tr::err("commands.achievement.alreadyHave", &[tr::s(&pname), ach(i)])];
                }
                let mut chain: Vec<usize> = Vec::new();
                let mut cur = crate::achievement::parent(i);
                while let Some(p) = cur {
                    if crate::achievement::has(&srv.players[t].stats, p) {
                        break;
                    }
                    chain.push(p);
                    cur = crate::achievement::parent(p);
                }
                for p in chain.into_iter().rev() {
                    give_one(srv, t, p, true);
                }
                give_one(srv, t, i, true);
                vec![tr::ok("commands.achievement.give.success.one", &[tr::s(&pname), ach(i)])]
            } else {
                if !crate::achievement::has(&srv.players[t].stats, i) {
                    return vec![tr::err("commands.achievement.dontHave", &[tr::s(&pname), ach(i)])];
                }
                // 이 업적에 (간접적으로) 걸린 업적들도 같이 뺀다 (정품 p.java list2)
                let mut remove: Vec<usize> = Vec::new();
                for j in 0..crate::achievement::ACHIEVEMENTS.len() {
                    if j == i || !crate::achievement::has(&srv.players[t].stats, j) {
                        continue;
                    }
                    let mut cur = crate::achievement::parent(j);
                    while let Some(p) = cur {
                        if p == i {
                            remove.push(j);
                            break;
                        }
                        cur = crate::achievement::parent(p);
                    }
                }
                for j in remove {
                    take_one(srv, t, j, true);
                }
                take_one(srv, t, i, true);
                vec![tr::ok("commands.achievement.take.success.one", &[ach(i), tr::s(&pname)])]
            }
        }
    }
}

/// lf.b(mw): addStat(1). 알림(chat.type.achievement)은 Server::add_stat 이 mv.a 처럼 낸다
fn give_one(srv: &mut Server, t: usize, i: usize, _announce: bool) {
    let key = crate::achievement::key(i);
    srv.add_stat(t, &key, 1);
}

/// lf.a(mw): setStat(0)
fn take_one(srv: &mut Server, t: usize, i: usize, _announce: bool) {
    let key = crate::achievement::key(i);
    srv.set_stat(t, &key, 0);
}

// ───────── /stats (bk) ─────────

/// 정품 n.a (SuccessCount, AffectedBlocks, AffectedEntities, AffectedItems, QueryResult)
pub const STAT_KINDS: &[&str] = &["SuccessCount", "AffectedBlocks", "AffectedEntities", "AffectedItems", "QueryResult"];

#[derive(Clone, Copy, Debug)]
pub enum Owner {
    Block(i32, i32, i32),
    Mob(usize),
    Player(usize),
}

fn stats(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.is_empty() {
        return vec![tr::usage("commands.stats.usage")];
    }
    let block = match a[0] {
        "entity" => false,
        "block" => true,
        _ => return vec![tr::usage("commands.stats.usage")],
    };
    let mut i;
    if block {
        if a.len() < 5 {
            return vec![tr::usage("commands.stats.block.usage")];
        }
        i = 4;
    } else {
        if a.len() < 3 {
            return vec![tr::usage("commands.stats.entity.usage")];
        }
        i = 2;
    }
    let mode = a[i];
    i += 1;
    if mode == "set" {
        if a.len() < i + 3 {
            return if block {
                vec![tr::usage("commands.stats.block.set.usage")]
            } else {
                vec![tr::usage("commands.stats.entity.set.usage")]
            };
        }
    } else if mode == "clear" {
        if a.len() < i + 1 {
            return if block {
                vec![tr::usage("commands.stats.block.clear.usage")]
            } else {
                vec![tr::usage("commands.stats.entity.clear.usage")]
            };
        }
    } else {
        return vec![tr::usage("commands.stats.usage")];
    }
    let kind = a[i];
    i += 1;
    if !STAT_KINDS.contains(&kind) {
        return vec![tr::err("commands.stats.failed", &[])];
    }
    // 대상
    let owner;
    if block {
        let (x, y, z) = match pos3(src, &a[1..4]) {
            Ok(p) => p,
            Err(e) => return vec![e],
        };
        let id = srv.world.get(x, y, z) >> 4;
        // 정품 akz 커맨드 블록(137) · aln 표지판(63, 68)
        if !matches!(id, 137 | 63 | 68) || crate::tile::get_nbt(srv, x, y, z).is_none() {
            return vec![tr::err("commands.stats.noCompatibleBlock", &[tr::s(x), tr::s(y), tr::s(z)])];
        }
        owner = Owner::Block(x, y, z);
    } else {
        let t = match crate::cmd_sel::one_entity(srv, me, src, a[1]) {
            Ok(t) => t,
            Err(e) => return vec![e],
        };
        owner = match t {
            crate::cmd_sel::Target::Player(p) => Owner::Player(p),
            crate::cmd_sel::Target::Mob(m) => Owner::Mob(m),
            // ---- c1102 ---- 수레·보트 등의 CommandStats 는 isrv 가 안 들고 있다 (미구현)
            crate::cmd_sel::Target::Other(_) => return vec![tr::entity_not_found()],
        };
    }
    if mode == "set" {
        let name = a[i];
        let obj = a[i + 1];
        if name.is_empty() || obj.is_empty() {
            return vec![tr::err("commands.stats.failed", &[])];
        }
        let mut c = owner_nbt(srv, owner);
        let mut cs = c.compound("CommandStats").cloned().unwrap_or_default();
        cs.set(&format!("{kind}Name"), Tag::Str(name.to_string()));
        cs.set(&format!("{kind}Objective"), Tag::Str(obj.to_string()));
        c.set("CommandStats", Tag::Compound(cs));
        owner_store(srv, owner, c);
        vec![tr::ok("commands.stats.success", &[tr::s(kind), tr::s(obj), tr::s(name)])]
    } else {
        let mut c = owner_nbt(srv, owner);
        let mut cs = c.compound("CommandStats").cloned().unwrap_or_default();
        let nk = format!("{kind}Name");
        let ok = format!("{kind}Objective");
        cs.0.retain(|(k, _)| *k != nk && *k != ok);
        c.set("CommandStats", Tag::Compound(cs));
        owner_store(srv, owner, c);
        vec![tr::ok("commands.stats.cleared", &[tr::s(kind)])]
    }
}

fn owner_nbt(srv: &Server, owner: Owner) -> Compound {
    match owner {
        Owner::Block(x, y, z) => crate::tile::get_nbt(srv, x, y, z).unwrap_or_default(),
        Owner::Mob(i) => srv.mobs.list[i].nbt_extra.clone(),
        Owner::Player(i) => srv.players[i].extra.clone(),
    }
}

fn owner_store(srv: &mut Server, owner: Owner, c: Compound) {
    match owner {
        Owner::Block(x, y, z) => {
            crate::tile::put_nbt(srv, x, y, z, c);
            crate::tile::send_update(srv, x, y, z);
        }
        Owner::Mob(i) => {
            srv.mobs.list[i].nbt_extra = c;
            srv.mobs.list[i].meta_dirty = true;
        }
        Owner::Player(i) => srv.players[i].extra = c,
    }
}

/// 정품 i.e(sender, s): 플레이어 이름 → 그 이름, 엔티티 → UUID 문자열, 아니면 글자 그대로
fn resolve_name(srv: &Server, me: Option<usize>, src: (f64, f64, f64), text: &str) -> String {
    if let Ok(v) = crate::cmd_sel::players(srv, me, src, text) {
        if v.len() == 1 {
            return srv.players[v[0]].name.clone();
        }
    }
    if let Ok(t) = crate::cmd_sel::one_entity(srv, me, src, text) {
        return t.uuid_name(srv);
    }
    text.to_string()
}

/// 정품 ICommandSender.a(n.a, int): CommandStats 의 이름/목표를 풀어 점수판에 적는다
pub fn record(srv: &mut Server, me: Option<usize>, _src: (f64, f64, f64), owner: Owner, kind: &str, value: i32) {
    // 정품 n.java 의 익명 sender 는 c()/d()/e() 를 원래 sender(소유자)에게 넘긴다 —
    // 그래서 @p 같은 이름은 명령을 보낸 자리가 아니라 **소유자 자리**에서 풀린다.
    let src = match owner {
        Owner::Block(x, y, z) => (x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5),
        Owner::Mob(i) => {
            let p = srv.mobs.list[i].b.pos;
            (p.x, p.y, p.z)
        }
        Owner::Player(i) => (srv.players[i].x, srv.players[i].y, srv.players[i].z),
    };
    let c = owner_nbt(srv, owner);
    let Some(cs) = c.compound("CommandStats") else { return };
    let Some(name) = cs.get(&format!("{kind}Name")).and_then(Tag::str).map(|s| s.to_string()) else { return };
    let Some(obj) = cs.get(&format!("{kind}Objective")).and_then(Tag::str).map(|s| s.to_string()) else { return };
    let who = resolve_name(srv, me, src, &name);
    // 정품 auo.b(name, objective): 이미 점수가 있는 대상만
    if srv.scoreboard.score(&who, &obj).is_none() {
        return;
    }
    // aum.c(int) — 잠금은 그대로
    crate::scoreboard::set_value(srv, &who, &obj, value);
}

#[cfg(test)]
mod tr_tests {
    fn run(srv: &mut crate::server::Server, me: Option<usize>, line: &str) -> Vec<String> {
        crate::cmd::run_at_perm(srv, me, None, line, (0.5, 4.0, 0.5))
    }

    /// v·bu·x·ba/az·q/as·bg·p·bk 의 번역 키와 인자 순서
    #[test]
    fn full_commands_use_vanilla_keys() {
        let mut srv = crate::server::test_server("fulltr", 2);
        let (conn, _rx) = crate::conn::Conn::test();
        let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
        p.joined = true;
        srv.players.push(p);
        let o = run(&mut srv, None, "testforblocks 0 4 0 0 4 0");
        assert!(o[0].contains("commands.compare.usage"), "{o:?}");
        let o = run(&mut srv, None, "testforblocks 0 0 0 100 100 100 0 0 0");
        assert!(o[0].contains(r#""commands.compare.tooManyBlocks","with":["1030301","524288"]"#), "{o:?}");
        let o = run(&mut srv, None, "testforblocks 0 4 0 0 4 0 0 300 0");
        assert!(o[0].contains("commands.generic.double.tooBig"), "y 는 a(m,args,i,false) 에서 먼저 걸린다 {o:?}");
        let o = run(&mut srv, None, "testforblocks 0 4 0 0 4 0 0 4 0");
        assert!(o[0].contains(r#""commands.compare.success","with":["1"]"#), "{o:?}");
        // trigger: 콘솔은 invalidPlayer
        let o = run(&mut srv, None, "trigger t add 1");
        assert!(o[0].contains("commands.trigger.invalidPlayer"), "{o:?}");
        // 숫자 해석이 점수 확인보다 먼저 (bu.java 39-41)
        run(&mut srv, None, "scoreboard objectives add t trigger");
        let o = run(&mut srv, Some(0), "trigger t add x");
        assert!(o[0].contains(r#""commands.generic.num.invalid","with":["x"]"#), "{o:?}");
        let o = run(&mut srv, Some(0), "trigger t add 1");
        assert!(o[0].contains(r#""commands.trigger.invalidObjective","with":["t"]"#), "{o:?}");
        // debug
        let o = run(&mut srv, None, "debug stop");
        assert!(o[0].contains("commands.debug.notStarted"), "{o:?}");
        let o = run(&mut srv, None, "debug x");
        assert!(o[0].contains("commands.debug.usage"), "{o:?}");
        // save
        assert!(run(&mut srv, None, "save-on")[0].contains("commands.save-on.alreadyOn"));
        assert!(run(&mut srv, None, "save-off")[0].contains("commands.save.disabled"));
        // ban-ip / pardon-ip
        let o = run(&mut srv, None, "ban-ip nobody");
        assert!(o[0].contains("commands.banip.invalid"), "{o:?}");
        let o = run(&mut srv, None, "ban-ip 10.0.0.1 a b");
        assert!(o[0].contains(r#""commands.banip.success","with":["10.0.0.1"]"#), "{o:?}");
        let o = run(&mut srv, None, "ban-ip 10.0.0.1 again");
        assert!(o[0].contains("commands.banip.success"), "{o:?}");
        assert_eq!(srv.perms.ip_bans.iter().filter(|b| b.ip == "10.0.0.1").count(), 1, "같은 IP 는 한 항목 (lw.a = put)");
        assert_eq!(srv.perms.ip_bans.iter().find(|b| b.ip == "10.0.0.1").unwrap().reason, "again");
        let o = run(&mut srv, None, "pardon-ip 300.0.0.1");
        assert!(o[0].contains("commands.unbanip.invalid"), "{o:?}");
        // setidletimeout
        let o = run(&mut srv, None, "setidletimeout -1");
        assert!(o[0].contains(r#""commands.generic.num.tooSmall","with":["-1","0"]"#), "{o:?}");
        // achievement: 콘솔에 대상 없음 = i.b(m) 의 영어 문장 키
        let o = run(&mut srv, None, "achievement give achievement.openInventory");
        assert!(o[0].contains("You must specify which player"), "{o:?}");
        let o = run(&mut srv, None, "achievement give achievement.nope a");
        assert!(o[0].contains(r#""commands.achievement.unknownAchievement","with":["achievement.nope"]"#), "{o:?}");
        let o = run(&mut srv, None, "achievement give achievement.ghast a");
        assert!(o[0].contains(r#""commands.achievement.give.success.one","with":["a",{"color":"dark_purple""#), "특별 업적은 짙은 보라 {o:?}");
        // stats
        let o = run(&mut srv, None, "stats block 0 4 0 set Nope a b");
        assert!(o[0].contains("commands.stats.failed"), "{o:?}");
        let o = run(&mut srv, None, "stats block 0 4 0 clear SuccessCount");
        assert!(o[0].contains(r#""commands.stats.noCompatibleBlock","with":["0","4","0"]"#), "{o:?}");
        let o = run(&mut srv, None, "stats entity a set QueryResult b c");
        assert!(o[0].contains(r#""commands.stats.success","with":["QueryResult","c","b"]"#), "{o:?}");
        let o = run(&mut srv, None, "stats entity zz-zz clear QueryResult");
        assert!(o[0].contains("commands.generic.entity.invalidUuid"), "{o:?}");
    }
}
