//! ---- iscmd2 ---- 1.16.5 채팅·운영 명령: yr tellraw · yt title · xm msg/tell/w · wv me · xi list · yd seed · xf help · xg kick ·
//! wj ban · wh ban-ip · wi banlist · xn op · wo deop · xo pardon · xp pardon-ip · yw whitelist · xx save-all · xy save-off · xz save-on ·
//! yk stop · yf setidletimeout · wp debug · wt difficulty · ws defaultgamemode · yi spectate.
//! 효과(op 목록·밴 목록 파일, 저장, 종료 …)는 isrv 옛 몸통과 같은 자료를 바꾸고, 문구·돌려주는 값은 1.16.5 를 따른다.

use super::args::{ArgT, Val};
use super::cmds::{ents, format_list, has_lit, message_comp};
use super::reader::{s, CmdErr};
use super::tree::{Ctx, Out, Tree};
use super::{name_comp, ok, tr};
use crate::cmd_sel::Target;
use crate::server::Server;
use serde_json::{json, Value};

type R = Result<i32, CmdErr>;

pub fn register(t: &mut Tree) {
    // yr tellraw
    let k = t.lit(0, "tellraw");
    t.perm(k, 2);
    let tg = t.arg(k, "targets", ArgT::Entity(false, true));
    let m = t.arg(tg, "message", ArgT::Component);
    t.exec(m, tellraw);
    // yt title
    let k = t.lit(0, "title");
    t.perm(k, 2);
    let tg = t.arg(k, "targets", ArgT::Entity(false, true));
    for l in ["clear", "reset"] {
        let n = t.lit(tg, l);
        t.exec(n, title);
    }
    for l in ["title", "subtitle", "actionbar"] {
        let n = t.lit(tg, l);
        let c = t.arg(n, "title", ArgT::Component);
        t.exec(c, title);
    }
    let n = t.lit(tg, "times");
    let a = t.arg(n, "fadeIn", ArgT::Int(0, i32::MAX));
    let b = t.arg(a, "stay", ArgT::Int(0, i32::MAX));
    let c = t.arg(b, "fadeOut", ArgT::Int(0, i32::MAX));
    t.exec(c, title);
    // xm msg + tell·w 넘김 (권한 0)
    let k = t.lit(0, "msg");
    let tg = t.arg(k, "targets", ArgT::Entity(false, true));
    let m = t.arg(tg, "message", ArgT::Message);
    t.exec(m, msg);
    for l in ["tell", "w"] {
        let n = t.lit(0, l);
        t.redirect(n, k, None, false);
    }
    // wv me
    let k = t.lit(0, "me");
    let a = t.arg(k, "action", ArgT::Greedy);
    t.exec(a, me);
    // xi list
    let k = t.lit(0, "list");
    t.exec(k, list);
    let u = t.lit(k, "uuids");
    t.exec(u, list);
    // yd seed (전용 서버: 권한 2)
    let k = t.lit(0, "seed");
    t.perm(k, 2);
    t.exec(k, seed);
    // xf help
    let k = t.lit(0, "help");
    t.exec(k, help);
    let c = t.arg(k, "command", ArgT::Greedy);
    t.exec(c, help);
    // xg kick
    let k = t.lit(0, "kick");
    t.perm(k, 3);
    let tg = t.arg(k, "targets", ArgT::Entity(false, true));
    t.exec(tg, kick);
    let r = t.arg(tg, "reason", ArgT::Message);
    t.exec(r, kick);
    // wj ban
    let k = t.lit(0, "ban");
    t.perm(k, 3);
    let tg = t.arg(k, "targets", ArgT::Profile);
    t.exec(tg, ban);
    let r = t.arg(tg, "reason", ArgT::Message);
    t.exec(r, ban);
    // wh ban-ip
    let k = t.lit(0, "ban-ip");
    t.perm(k, 3);
    let tg = t.arg(k, "target", ArgT::Word);
    t.exec(tg, ban_ip);
    let r = t.arg(tg, "reason", ArgT::Message);
    t.exec(r, ban_ip);
    // wi banlist
    let k = t.lit(0, "banlist");
    t.perm(k, 3);
    t.exec(k, banlist);
    for l in ["ips", "players"] {
        let n = t.lit(k, l);
        t.exec(n, banlist);
    }
    // xn op · wo deop · xo pardon
    for (name, f) in [("op", op as super::tree::Exec), ("deop", deop), ("pardon", pardon)] {
        let k = t.lit(0, name);
        t.perm(k, 3);
        let tg = t.arg(k, "targets", ArgT::Profile);
        t.suggest(tg, "minecraft:ask_server");
        t.exec(tg, f);
    }
    // xp pardon-ip
    let k = t.lit(0, "pardon-ip");
    t.perm(k, 3);
    let tg = t.arg(k, "target", ArgT::Word);
    t.suggest(tg, "minecraft:ask_server");
    t.exec(tg, pardon_ip);
    // yw whitelist
    let k = t.lit(0, "whitelist");
    t.perm(k, 3);
    for l in ["on", "off", "list", "reload"] {
        let n = t.lit(k, l);
        t.exec(n, whitelist);
    }
    for l in ["add", "remove"] {
        let n = t.lit(k, l);
        let tg = t.arg(n, "targets", ArgT::Profile);
        t.suggest(tg, "minecraft:ask_server");
        t.exec(tg, whitelist);
    }
    // xx save-all · xy save-off · xz save-on · yk stop (권한 4)
    let k = t.lit(0, "save-all");
    t.perm(k, 4);
    t.exec(k, save_all);
    let f = t.lit(k, "flush");
    t.exec(f, save_all);
    for (name, f) in [("save-off", save_toggle as super::tree::Exec), ("save-on", save_toggle), ("stop", stop)] {
        let k = t.lit(0, name);
        t.perm(k, 4);
        t.exec(k, f);
    }
    // yf setidletimeout
    let k = t.lit(0, "setidletimeout");
    t.perm(k, 3);
    let m = t.arg(k, "minutes", ArgT::Int(0, i32::MAX));
    t.exec(m, setidletimeout);
    // wp debug (권한 3)
    let k = t.lit(0, "debug");
    t.perm(k, 3);
    for l in ["start", "stop", "report"] {
        let n = t.lit(k, l);
        t.exec(n, debug);
    }
    // wt difficulty
    let k = t.lit(0, "difficulty");
    t.perm(k, 2);
    t.exec(k, difficulty);
    for l in DIFF {
        let n = t.lit(k, l);
        t.exec(n, difficulty);
    }
    // ws defaultgamemode
    let k = t.lit(0, "defaultgamemode");
    t.perm(k, 2);
    for l in MODES {
        let n = t.lit(k, l);
        t.exec(n, defaultgamemode);
    }
    // yi spectate
    let k = t.lit(0, "spectate");
    t.perm(k, 2);
    t.exec(k, spectate);
    let tg = t.arg(k, "target", ArgT::Entity(true, false));
    t.exec(tg, spectate);
    let p = t.arg(tg, "player", ArgT::Entity(true, true));
    t.exec(p, spectate);
}

const DIFF: [&str; 4] = ["peaceful", "easy", "normal", "hard"];
const MODES: [&str; 4] = ["survival", "creative", "adventure", "spectator"];

/// dk.f getPlayers — 플레이어 번호들
fn players(srv: &Server, ctx: &Ctx, name: &str) -> Result<Vec<usize>, CmdErr> {
    Ok(ents(srv, ctx, name, true, true)?.into_iter().filter_map(|t| if let Target::Player(i) = t { Some(i) } else { None }).collect())
}

fn json_of(ctx: &Ctx, name: &str) -> Value {
    match ctx.get(name) {
        Val::Json(v) => v.clone(),
        _ => json!(""),
    }
}

/// ns.a(db, 성분, 엔티티, 0): score·selector 성분 풀기 (옛 몸통 process_component — 1.12 선택자 뜻, 미확인: 1.13 선택자 옵션)
fn resolve(srv: &Server, ctx: &Ctx, v: &Value, to: usize) -> Result<Value, CmdErr> {
    let src = ctx.src.pos;
    // 옛 몸통 오류(1.12 키)는 1.16 선택자 오류로 (미확인: 어느 선택자 오류인지 가리지 않음)
    crate::cmd_run::process_component(srv, ctx.src.me, src, v, Some(to)).map_err(|_| CmdErr::new("argument.entity.notfound.entity", &[]))
}

fn tellraw(srv: &mut Server, ctx: &Ctx, _: &mut Out) -> R {
    let list = players(srv, ctx, "targets")?;
    let v = json_of(ctx, "message");
    let mut n = 0;
    for i in list {
        let c = resolve(srv, ctx, &v, i)?;
        // ServerPlayerEntity.sendMessage(c, NIL_UUID) — SYSTEM
        crate::cmd::send_json(srv, i, &c.to_string());
        n += 1;
    }
    Ok(n)
}

/// 1.8 S45 Title (v1122/v1165 와이어가 1.16 꼴로) — 동작 0 title · 1 subtitle · 2 times · 3 clear · 4 reset · 5 actionbar(1.12+)
fn title(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = players(srv, ctx, "targets")?;
    let names: Vec<Value> = list.iter().map(|&i| name_comp(srv, Target::Player(i))).collect();
    let one = |key: &str| -> Value {
        if list.len() == 1 {
            tr(&format!("{key}.single"), &[names[0].clone()])
        } else {
            tr(&format!("{key}.multiple"), &[s(list.len())])
        }
    };
    if has_lit(ctx, "clear") || has_lit(ctx, "reset") {
        let (act, key) = if has_lit(ctx, "clear") { (3, "commands.title.cleared") } else { (4, "commands.title.reset") };
        for &i in &list {
            let mut o = crate::proto::Out::id(0x45);
            o.varint(act);
            srv.players[i].conn.send(o);
        }
        ok(out, &ctx.src, one(key), true);
        return Ok(list.len() as i32);
    }
    if has_lit(ctx, "times") {
        let (a, b, c) = (ctx.get("fadeIn").int(), ctx.get("stay").int(), ctx.get("fadeOut").int());
        for &i in &list {
            let mut o = crate::proto::Out::id(0x45);
            o.varint(2).i32(a).i32(b).i32(c);
            srv.players[i].conn.send(o);
        }
        ok(out, &ctx.src, one("commands.title.times"), true);
        return Ok(list.len() as i32);
    }
    let (act, kind) = if has_lit(ctx, "subtitle") {
        (1, "subtitle")
    } else if has_lit(ctx, "actionbar") {
        (5, "actionbar")
    } else {
        (0, "title")
    };
    let v = json_of(ctx, "title");
    for &i in &list {
        let c = resolve(srv, ctx, &v, i)?;
        let mut o = crate::proto::Out::id(0x45);
        o.varint(act).string(&c.to_string());
        srv.players[i].conn.send(o);
    }
    ok(out, &ctx.src, one(&format!("commands.title.show.{kind}")), true);
    Ok(list.len() as i32)
}

fn gray_italic(mut c: Value) -> Value {
    c["color"] = json!("gray");
    c["italic"] = json!(true);
    c
}

fn msg(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = players(srv, ctx, "targets")?;
    let m = message_comp(srv, ctx, "message");
    let from = super::src_name(srv, &ctx.src);
    for &i in &list {
        let to = name_comp(srv, Target::Player(i));
        let outgoing = gray_italic(tr("commands.message.display.outgoing", &[to, m.clone()]));
        match ctx.src.ent {
            Some(Target::Player(me)) => crate::cmd::send_json(srv, me, &outgoing.to_string()),
            _ => ok(out, &ctx.src, outgoing, false),
        }
        let incoming = gray_italic(tr("commands.message.display.incoming", &[from.clone(), m.clone()]));
        crate::cmd::send_json(srv, i, &incoming.to_string());
    }
    Ok(list.len() as i32)
}

fn me(srv: &mut Server, ctx: &Ctx, _: &mut Out) -> R {
    let text = ctx.get("action").str().to_string();
    let who = super::src_name(srv, &ctx.src);
    eprintln!("[isrv] * {} {text}", who["text"].as_str().unwrap_or("?"));
    // PlayerList.broadcastMessage(c, CHAT|SYSTEM, uuid) — 엔티티가 보내면 CHAT(0), 없으면 SYSTEM(1)
    let c = tr("chat.type.emote", &[who, s(&text)]).to_string();
    if ctx.src.ent.is_some() {
        srv.chat_all_json(&c);
    } else {
        for i in 0..srv.players.len() {
            if srv.players[i].joined {
                crate::cmd::send_json(srv, i, &c);
            }
        }
    }
    Ok(1)
}

fn list(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let uuids = has_lit(ctx, "uuids");
    let idx: Vec<usize> = (0..srv.players.len()).filter(|&i| srv.players[i].joined).collect();
    let items: Vec<Value> = idx
        .iter()
        .map(|&i| {
            if uuids {
                tr("commands.list.nameAndId", &[json!({"text": srv.players[i].name}), s(crate::level::uuid_string(srv.players[i].uuid))])
            } else {
                name_comp(srv, Target::Player(i))
            }
        })
        .collect();
    let l = format_list(items);
    ok(out, &ctx.src, tr("commands.list.players", &[s(idx.len()), s(srv.max_players()), l]), false);
    Ok(idx.len() as i32)
}

fn seed(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let v = srv.level.seed();
    let t = v.to_string();
    let c = json!({"text": t, "color": "green", "insertion": t,
        "clickEvent": {"action": "copy_to_clipboard", "value": t},
        "hoverEvent": {"action": "show_text", "contents": {"translate": "chat.copy.click"}}});
    ok(out, &ctx.src, tr("commands.seed.success", &[tr("chat.square_brackets", &[c])]), false);
    Ok(v as i32)
}

fn help(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let t = super::cmds::tree();
    if ctx.has("command") {
        let line = ctx.get("command").str().to_string();
        let p = super::tree::parse(t, srv, &line, ctx.src.clone());
        let Some(&last) = p.ctx.nodes.last() else { return Err(CmdErr::new("commands.help.failed", &[])) };
        let read = p.reader.string();
        let u = t.smart_usage(last, &ctx.src);
        for x in &u {
            ok(out, &ctx.src, json!({"text": format!("/{read} {x}")}), false);
        }
        return Ok(u.len() as i32);
    }
    let u = t.smart_usage(0, &ctx.src);
    for x in &u {
        ok(out, &ctx.src, json!({"text": format!("/{x}")}), false);
    }
    Ok(u.len() as i32)
}

fn reason_of(srv: &Server, ctx: &Ctx) -> Option<Value> {
    ctx.has("reason").then(|| message_comp(srv, ctx, "reason"))
}

fn kick(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = players(srv, ctx, "targets")?;
    let reason = reason_of(srv, ctx).unwrap_or_else(|| tr("multiplayer.disconnect.kicked", &[]));
    for &i in &list {
        let n = name_comp(srv, Target::Player(i));
        srv.players[i].conn.kick_json(&reason.to_string());
        ok(out, &ctx.src, tr("commands.kick.success", &[n, reason.clone()]), true);
    }
    Ok(list.len() as i32)
}

/// dm GameProfileArgument.getNames: 선택자면 플레이어 프로필들(없으면 argument.entity.notfound.player), 이름이면 프로필 캐시
fn profiles(srv: &Server, ctx: &Ctx) -> Result<Vec<(u128, String)>, CmdErr> {
    match ctx.get("targets") {
        Val::Profile(Some(sel), _) => {
            if sel.uses_selector && ctx.src.perm < 2 {
                return Err(CmdErr::new("argument.entity.selector.not_allowed", &[]));
            }
            let v: Vec<(u128, String)> = sel
                .find(srv, &ctx.src)
                .into_iter()
                .filter_map(|t| if let Target::Player(i) = t { Some((srv.players[i].uuid, srv.players[i].name.clone())) } else { None })
                .collect();
            if v.is_empty() {
                return Err(CmdErr::new("argument.entity.notfound.player", &[]));
            }
            Ok(v)
        }
        Val::Profile(None, name) => match crate::perm::profile(srv, name) {
            Some(p) => Ok(vec![p]),
            None => Err(CmdErr::new("argument.player.unknown", &[])),
        },
        _ => Ok(vec![]),
    }
}

fn src_label(srv: &Server, ctx: &Ctx) -> String {
    match ctx.src.ent {
        Some(Target::Player(i)) => srv.players[i].name.clone(),
        _ => "Server".into(),
    }
}

fn ban(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = profiles(srv, ctx)?;
    let reason = reason_of(srv, ctx).map(|r| super::c16s::plain(&r)).unwrap_or_else(|| "Banned by an operator.".into());
    let source = src_label(srv, ctx);
    let mut n = 0;
    for (uuid, name) in list {
        if srv.perms.bans.iter().any(|b| b.name.eq_ignore_ascii_case(&name)) {
            continue;
        }
        srv.perms.bans.push(crate::perm::BanEntry { uuid, name: name.clone(), created: crate::perm::fmt_time(crate::level::now_ms()), source: source.clone(), expires: "forever".into(), reason: reason.clone() });
        n += 1;
        ok(out, &ctx.src, tr("commands.ban.success", &[json!({"text": name}), s(&reason)]), true);
        if let Some(i) = srv.players.iter().position(|p| p.name.eq_ignore_ascii_case(&name)) {
            srv.players[i].conn.kick_json(&tr("multiplayer.disconnect.banned", &[]).to_string());
        }
    }
    let dir = srv.level.dir.clone();
    srv.perms.save_bans(&dir);
    if n == 0 {
        return Err(CmdErr::new("commands.ban.failed", &[]));
    }
    Ok(n)
}

fn ban_ip(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let target = ctx.get("target").str().to_string();
    let ip = if crate::cmd_full::is_ip(&target) {
        target.clone()
    } else {
        // PlayerList.getPlayerByName (대소문자 무시)
        match srv.players.iter().find(|p| p.name.eq_ignore_ascii_case(&target)) {
            Some(p) => p.ip.clone(),
            None => return Err(CmdErr::new("commands.banip.invalid", &[])),
        }
    };
    if srv.perms.ip_bans.iter().any(|b| b.ip == ip) {
        return Err(CmdErr::new("commands.banip.failed", &[]));
    }
    let reason = reason_of(srv, ctx).map(|r| super::c16s::plain(&r)).unwrap_or_else(|| "Banned by an operator.".into());
    let hit: Vec<usize> = (0..srv.players.len()).filter(|&i| srv.players[i].ip == ip).collect();
    let source = src_label(srv, ctx);
    srv.perms.ip_bans.push(crate::perm::IpBanEntry { ip: ip.clone(), created: crate::perm::fmt_time(crate::level::now_ms()), source, expires: "forever".into(), reason: reason.clone() });
    let dir = srv.level.dir.clone();
    srv.perms.save_ip_bans(&dir);
    ok(out, &ctx.src, tr("commands.banip.success", &[s(&ip), s(&reason)]), true);
    if !hit.is_empty() {
        let names = format_list(hit.iter().map(|&i| name_comp(srv, Target::Player(i))).collect());
        ok(out, &ctx.src, tr("commands.banip.info", &[s(hit.len()), names]), true);
    }
    for &i in &hit {
        srv.players[i].conn.kick_json(&tr("multiplayer.disconnect.ip_banned", &[]).to_string());
    }
    Ok(hit.len() as i32)
}

fn banlist(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let mut rows: Vec<(String, String, String)> = Vec::new();
    if !has_lit(ctx, "ips") {
        rows.extend(srv.perms.bans.iter().map(|b| (b.name.clone(), b.source.clone(), b.reason.clone())));
    }
    if !has_lit(ctx, "players") {
        rows.extend(srv.perms.ip_bans.iter().map(|b| (b.ip.clone(), b.source.clone(), b.reason.clone())));
    }
    if rows.is_empty() {
        ok(out, &ctx.src, tr("commands.banlist.none", &[]), false);
    } else {
        ok(out, &ctx.src, tr("commands.banlist.list", &[s(rows.len())]), false);
        for (a, b, c) in &rows {
            ok(out, &ctx.src, tr("commands.banlist.entry", &[json!({"text": a}), s(b), s(c)]), false);
        }
    }
    Ok(rows.len() as i32)
}

/// PlayerList.sendPlayerPermissionLevel: 권한이 바뀐 사람에게 엔티티 사건(24+단계) + 명령 나무 다시
fn perm_changed(srv: &mut Server, name: &str) {
    if let Some(i) = srv.players.iter().position(|p| p.joined && p.name.eq_ignore_ascii_case(name)) {
        super::declare::send_perm(srv, i);
    }
}

fn op(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = profiles(srv, ctx)?;
    let mut n = 0;
    for (uuid, name) in &list {
        if srv.perms.ops.iter().any(|o| o.name.eq_ignore_ascii_case(name)) {
            continue;
        }
        let level = srv.props.op_level;
        srv.perms.ops.push(crate::perm::OpEntry { uuid: *uuid, name: name.clone(), level, bypass: false });
        n += 1;
        // xn: 성공 인자는 목록 첫 프로필 이름 (정품 그대로)
        ok(out, &ctx.src, tr("commands.op.success", &[s(&list[0].1)]), true);
        perm_changed(srv, name);
    }
    let dir = srv.level.dir.clone();
    srv.perms.save_ops(&dir);
    if n == 0 {
        return Err(CmdErr::new("commands.op.failed", &[]));
    }
    Ok(n)
}

fn deop(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = profiles(srv, ctx)?;
    let mut n = 0;
    for (_, name) in &list {
        let Some(k) = srv.perms.ops.iter().position(|o| o.name.eq_ignore_ascii_case(name)) else { continue };
        srv.perms.ops.remove(k);
        n += 1;
        ok(out, &ctx.src, tr("commands.deop.success", &[s(&list[0].1)]), true);
        perm_changed(srv, name);
    }
    let dir = srv.level.dir.clone();
    srv.perms.save_ops(&dir);
    if n == 0 {
        return Err(CmdErr::new("commands.deop.failed", &[]));
    }
    Ok(n)
}

fn pardon(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = profiles(srv, ctx)?;
    let mut n = 0;
    for (_, name) in &list {
        let Some(k) = srv.perms.bans.iter().position(|b| b.name.eq_ignore_ascii_case(name)) else { continue };
        srv.perms.bans.remove(k);
        n += 1;
        ok(out, &ctx.src, tr("commands.pardon.success", &[json!({"text": name})]), true);
    }
    let dir = srv.level.dir.clone();
    srv.perms.save_bans(&dir);
    if n == 0 {
        return Err(CmdErr::new("commands.pardon.failed", &[]));
    }
    Ok(n)
}

fn pardon_ip(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let ip = ctx.get("target").str().to_string();
    if !crate::cmd_full::is_ip(&ip) {
        return Err(CmdErr::new("commands.pardonip.invalid", &[]));
    }
    let Some(k) = srv.perms.ip_bans.iter().position(|b| b.ip == ip) else { return Err(CmdErr::new("commands.pardonip.failed", &[])) };
    srv.perms.ip_bans.remove(k);
    let dir = srv.level.dir.clone();
    srv.perms.save_ip_bans(&dir);
    ok(out, &ctx.src, tr("commands.pardonip.success", &[s(&ip)]), true);
    Ok(1)
}

fn whitelist(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let dir = srv.level.dir.clone();
    if has_lit(ctx, "on") || has_lit(ctx, "off") {
        let on = has_lit(ctx, "on");
        if srv.perms.whitelist_on == on {
            return Err(CmdErr::new(if on { "commands.whitelist.alreadyOn" } else { "commands.whitelist.alreadyOff" }, &[]));
        }
        srv.perms.whitelist_on = on;
        srv.props.set("white-list", if on { "true" } else { "false" });
        ok(out, &ctx.src, tr(if on { "commands.whitelist.enabled" } else { "commands.whitelist.disabled" }, &[]), true);
        return Ok(1);
    }
    if has_lit(ctx, "list") {
        let names: Vec<String> = srv.perms.whitelist.iter().map(|(_, n)| n.clone()).collect();
        if names.is_empty() {
            ok(out, &ctx.src, tr("commands.whitelist.none", &[]), false);
        } else {
            ok(out, &ctx.src, tr("commands.whitelist.list", &[s(names.len()), s(names.join(", "))]), false);
        }
        return Ok(names.len() as i32);
    }
    if has_lit(ctx, "reload") {
        let p = crate::perm::load(&dir);
        srv.perms.whitelist = p.whitelist;
        ok(out, &ctx.src, tr("commands.whitelist.reloaded", &[]), true);
        return Ok(1);
    }
    let add = has_lit(ctx, "add");
    let list = profiles(srv, ctx)?;
    let mut n = 0;
    for (uuid, name) in list {
        let has = srv.perms.whitelisted(&name);
        if add && !has {
            srv.perms.whitelist.push((uuid, name.clone()));
        } else if !add && has {
            srv.perms.whitelist.retain(|(_, x)| !x.eq_ignore_ascii_case(&name));
        } else {
            continue;
        }
        n += 1;
        ok(out, &ctx.src, tr(if add { "commands.whitelist.add.success" } else { "commands.whitelist.remove.success" }, &[json!({"text": name})]), true);
    }
    srv.perms.save_whitelist(&dir);
    if n == 0 {
        return Err(CmdErr::new(if add { "commands.whitelist.add.failed" } else { "commands.whitelist.remove.failed" }, &[]));
    }
    Ok(n)
}

fn save_all(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    ok(out, &ctx.src, tr("commands.save.saving", &[]), false);
    if has_lit(ctx, "flush") {
        srv.save_all_flush();
    } else {
        srv.save_all();
        crate::fileio::wait();
    }
    ok(out, &ctx.src, tr("commands.save.success", &[]), true);
    Ok(1)
}

fn save_toggle(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let on = has_lit(ctx, "save-on");
    if srv.auto_save == on {
        return Err(CmdErr::new(if on { "commands.save.alreadyOn" } else { "commands.save.alreadyOff" }, &[]));
    }
    srv.auto_save = on;
    ok(out, &ctx.src, tr(if on { "commands.save.enabled" } else { "commands.save.disabled" }, &[]), true);
    Ok(1)
}

fn stop(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    ok(out, &ctx.src, tr("commands.stop.stopping", &[]), true);
    srv.stop_requested = true;
    Ok(1)
}

fn setidletimeout(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let n = ctx.get("minutes").int();
    srv.idle_timeout = n;
    srv.props.set("player-idle-timeout", &n.to_string());
    ok(out, &ctx.src, tr("commands.setidletimeout.success", &[s(n)]), true);
    Ok(n)
}

fn debug(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    if has_lit(ctx, "start") {
        if srv.debug.is_some() {
            return Err(CmdErr::new("commands.debug.alreadyRunning", &[]));
        }
        // 계측 시작은 옛 몸통 그대로 (debug 시각·틱, 다음 틱부터 nt 켜기)
        super::cmds::legacy(srv, &ctx.src, "debug start");
        ok(out, &ctx.src, tr("commands.debug.started", &[s("Started the debug profiler. Type '/debug stop' to stop it.")]), true);
        return Ok(0);
    }
    if has_lit(ctx, "stop") {
        let Some((t0, k0)) = srv.debug else { return Err(CmdErr::new("commands.debug.notRunning", &[])) };
        let secs = ((crate::level::now_ms() - t0).max(0) as f32) / 1000.0;
        let ticks = srv.tick.saturating_sub(k0) as i32;
        // 결과 파일 쓰기·계측 끄기는 옛 몸통 (wp: 결과 파일은 debug/profile-results-*.txt — 옛 몸통 경로, 미확인)
        super::cmds::legacy(srv, &ctx.src, "debug stop");
        srv.debug = None;
        srv.prof.tree.a = false;
        let tps = if secs > 0.0 { ticks as f32 / secs } else { 0.0 };
        ok(out, &ctx.src, tr("commands.debug.stopped", &[s(format!("{secs:.2}")), s(ticks), s(format!("{tps:.2}"))]), true);
        return Ok(tps as i32);
    }
    // report: 서버 상태 묶음 파일 (isrv 에 없음 — 정품 실패 문구, 미확인)
    Err(CmdErr::new("commands.debug.reportFailed", &[]))
}

fn difficulty(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let Some(d) = DIFF.iter().position(|l| has_lit(ctx, l)) else {
        let cur = srv.level.difficulty() as usize;
        ok(out, &ctx.src, tr("commands.difficulty.query", &[tr(&format!("options.difficulty.{}", DIFF[cur.min(3)]), &[])]), false);
        return Ok(cur as i32);
    };
    if srv.level.difficulty() as usize == d {
        return Err(CmdErr::new("commands.difficulty.failure", &[s(DIFF[d])]));
    }
    super::cmds::legacy(srv, &ctx.src, &format!("difficulty {d}"));
    ok(out, &ctx.src, tr("commands.difficulty.success", &[tr(&format!("options.difficulty.{}", DIFF[d]), &[])]), true);
    Ok(0)
}

fn defaultgamemode(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let m = MODES.iter().position(|l| has_lit(ctx, l)).unwrap_or(0) as i32;
    srv.level.data.set("GameType", crate::nbt::Tag::Int(m));
    let mut n = 0;
    if srv.props.force_gamemode {
        for i in 0..srv.players.len() {
            if srv.players[i].joined && srv.players[i].mode != m {
                srv.set_mode(i, m);
                srv.players[i].fall = 0.0;
                n += 1;
            }
        }
    }
    ok(out, &ctx.src, tr("commands.defaultgamemode.success", &[tr(&format!("gameMode.{}", MODES[m as usize]), &[])]), true);
    Ok(n)
}

fn spectate(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let target = if ctx.has("target") { Some(super::cmds::one(srv, ctx, "target")?) } else { None };
    let p = if ctx.has("player") {
        match super::cmds::one(srv, ctx, "player")? {
            Target::Player(i) => i,
            _ => return Err(CmdErr::new("permissions.requires.player", &[])),
        }
    } else {
        match ctx.src.ent {
            Some(Target::Player(i)) => i,
            _ => return Err(CmdErr::new("permissions.requires.player", &[])),
        }
    };
    if target == Some(Target::Player(p)) {
        return Err(CmdErr::new("commands.spectate.self", &[]));
    }
    if srv.players[p].mode != 3 {
        return Err(CmdErr::new("commands.spectate.not_spectator", &[name_comp(srv, Target::Player(p))]));
    }
    // aah.e(엔티티) setCamera → S43 Camera
    crate::tick::set_spectating(srv, p, target.map(|t| t.eid(srv)));
    match target {
        Some(t) => ok(out, &ctx.src, tr("commands.spectate.success.started", &[name_comp(srv, t)]), false),
        None => ok(out, &ctx.src, tr("commands.spectate.success.stopped", &[]), false),
    }
    Ok(1)
}
