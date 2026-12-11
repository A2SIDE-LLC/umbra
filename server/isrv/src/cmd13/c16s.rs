//! ---- iscmd2 ---- 1.16.5 점수판 명령: yc ScoreboardCommand · yo TeamCommand · yu TriggerCommand · yp TeamMsgCommand.
//! 점수판 자료(scoreboard.rs Scoreboard — 정품 ddn/ddk/ddm/ddl 에 해당)를 바로 바꾸고 옛 명령과 같은 S3B~S3E 를 보낸다.
//! 1.16 의 표시 이름(성분)은 1.12 와이어가 글자 32자(팀 접두·접미 16자)로만 옮기므로 글자만 남긴다 — 성분 꾸밈은 채팅 문구에만 (미확인: 클라 화면).

use super::args::{ArgT, Val};
use super::cmds::{ents, format_list, has_lit, holder1, holders, who};
use super::reader::{s, CmdErr};
use super::tree::{Ctx, Out, Tree};
use super::{name_comp, ok, tr};
use crate::scoreboard::{display_packet, objective_packet, score_packet, set_value, team_packet, team_players_packet, Objective, Team};
use crate::server::Server;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;

type R = Result<i32, CmdErr>;

thread_local! {
    /// 목표·팀의 1.16 표시 성분 (이름 → 성분). 저장 파일에는 글자만 남는다 (미확인: 다시 켜면 글자 성분)
    static OBJ16: RefCell<HashMap<String, Value>> = RefCell::new(HashMap::new());
    static TEAM16: RefCell<HashMap<String, (Value, Value, Value)>> = RefCell::new(HashMap::new());
}

/// 성분 → 글자 (Component.getString: text·translate 키·extra 를 차례로)
pub fn plain(v: &Value) -> String {
    match v {
        Value::String(t) => t.clone(),
        Value::Array(a) => a.iter().map(plain).collect(),
        Value::Object(m) => {
            let mut o = String::new();
            if let Some(Value::String(t)) = m.get("text") {
                o.push_str(t);
            } else if let Some(Value::String(t)) = m.get("translate") {
                o.push_str(t);
            } else if let Some(Value::String(t)) = m.get("keybind") {
                o.push_str(t);
            }
            if let Some(Value::Array(e)) = m.get("extra") {
                for x in e {
                    o.push_str(&plain(x));
                }
            }
            o
        }
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
    }
}

fn clip(t: &str, n: usize) -> String {
    t.chars().take(n).collect()
}

/// 성분 꼴로 (글자면 {"text"})
fn as_comp(v: &Value) -> Value {
    match v {
        Value::String(t) => json!({"text": t}),
        Value::Array(a) if !a.is_empty() => {
            let mut c = as_comp(&a[0]);
            let mut extra: Vec<Value> = c.get("extra").and_then(|e| e.as_array()).cloned().unwrap_or_default();
            extra.extend(a[1..].iter().map(as_comp));
            c["extra"] = Value::Array(extra);
            c
        }
        Value::Object(_) => v.clone(),
        other => json!({"text": plain(other)}),
    }
}

/// ddk.d() 표시 성분
fn obj_display(o: &Objective) -> Value {
    OBJ16.with(|m| m.borrow().get(&o.name).cloned()).unwrap_or_else(|| json!({"text": o.display}))
}

/// ddk.e() getFormattedDisplayName: [표시 + 호버 show_text 이름]
pub fn obj_comp(srv: &Server, name: &str) -> Value {
    let Some(o) = srv.scoreboard.objective(name) else { return json!({"text": name}) };
    let mut d = obj_display(o);
    d["hoverEvent"] = json!({"action": "show_text", "contents": {"text": name}});
    tr("chat.square_brackets", &[d])
}

fn team_display(t: &Team) -> Value {
    TEAM16.with(|m| m.borrow().get(&t.name).map(|x| x.0.clone())).unwrap_or_else(|| json!({"text": t.display}))
}

/// ---- iscmd2 ---- ddl.a(ddm, nr) PlayerTeam.formatNameForTeam: `""` + 접두 + 이름 + 접미, 팀 색(reset 아니면) — 팀 없으면 None.
/// 1.16 bfw Player.getDisplayName 이 이 꼴에 끼움·클릭·호버를 단다 (정품 1.16.5 서버 /teammsg 대조: color·extra[{"text":""},{"text":"bot"},{"text":""}]).
pub fn team_name(srv: &crate::server::Server, member: &str, name: Value) -> Option<Value> {
    let t = srv.scoreboard.teams.iter().find(|t| t.players.iter().any(|p| p == member))?;
    let (pre, suf) = TEAM16
        .with(|m| m.borrow().get(&t.name).map(|x| (x.1.clone(), x.2.clone())))
        .unwrap_or_else(|| (json!({"text": t.prefix}), json!({"text": t.suffix})));
    let mut c = json!({"text": "", "extra": [pre, name, suf]});
    if (0..16).contains(&t.color) {
        c["color"] = json!(super::args::COLORS[t.color as usize]);
    }
    Some(c)
}

/// ddl.d(): [표시 + 끼움 이름 + 호버 이름], 팀 색이 있으면 바깥에 색
pub fn team_comp(t: &Team) -> Value {
    let mut d = team_display(t);
    d["insertion"] = json!(t.name);
    d["hoverEvent"] = json!({"action": "show_text", "contents": {"text": t.name}});
    let mut c = tr("chat.square_brackets", &[d]);
    if (0..16).contains(&t.color) {
        c["color"] = json!(super::args::COLORS[t.color as usize]);
    }
    c
}

fn color_index(name: &str) -> i8 {
    super::args::COLORS.iter().position(|c| *c == name).filter(|&i| i < 16).map_or(-1, |i| i as i8)
}

/// ns.a(Collection<String>): 정렬 + 초록 글자, ", "(회색) 로
fn green_list(mut v: Vec<String>) -> Value {
    v.sort();
    format_list(v.into_iter().map(|n| json!({"text": n, "color": "green"})).collect())
}

/// dt.a(ctx, name) getObjective — 없으면 arguments.objective.notFound
fn obj(srv: &Server, ctx: &Ctx, name: &str) -> Result<String, CmdErr> {
    super::cmds::objective(srv, ctx, name, false)
}

/// dt.b getWritableObjective — 읽기 전용 기준이면 arguments.objective.readonly
fn obj_w(srv: &Server, ctx: &Ctx, name: &str) -> Result<String, CmdErr> {
    super::cmds::objective(srv, ctx, name, true)
}

/// ec.a(ctx, "team") — team.notFound
fn team_of(srv: &Server, ctx: &Ctx) -> Result<Team, CmdErr> {
    let n = ctx.get("team").str().to_string();
    srv.scoreboard.team(&n).cloned().ok_or_else(|| CmdErr::new("team.notFound", &[s(&n)]))
}

// ───────── 나무 ─────────

pub fn register(t: &mut Tree) {
    scoreboard(t);
    team(t);
    // yu trigger (권한 0)
    let k = t.lit(0, "trigger");
    let o = t.arg(k, "objective", ArgT::Objective);
    t.suggest(o, "minecraft:ask_server");
    t.exec(o, trigger);
    for l in ["add", "set"] {
        let n = t.lit(o, l);
        let v = t.arg(n, "value", ArgT::Int(i32::MIN, i32::MAX));
        t.exec(v, trigger);
    }
    // yp teammsg + tm 넘김 (권한 0)
    let k = t.lit(0, "teammsg");
    let m = t.arg(k, "message", ArgT::Message);
    t.exec(m, teammsg);
    let tm = t.lit(0, "tm");
    t.redirect(tm, k, None, false);
}

fn scoreboard(t: &mut Tree) {
    let k = t.lit(0, "scoreboard");
    t.perm(k, 2);
    let ob = t.lit(k, "objectives");
    let l = t.lit(ob, "list");
    t.exec(l, sb);
    let add = t.lit(ob, "add");
    let name = t.arg(add, "objective", ArgT::Word);
    let cr = t.arg(name, "criteria", ArgT::Criteria);
    t.exec(cr, sb);
    let dn = t.arg(cr, "displayName", ArgT::Component);
    t.exec(dn, sb);
    let m = t.lit(ob, "modify");
    let o = t.arg(m, "objective", ArgT::Objective);
    let d = t.lit(o, "displayname");
    let dn = t.arg(d, "displayName", ArgT::Component);
    t.exec(dn, sb);
    let rt = t.lit(o, "rendertype");
    for l in ["integer", "hearts"] {
        let n = t.lit(rt, l);
        t.exec(n, sb);
    }
    let rm = t.lit(ob, "remove");
    let o = t.arg(rm, "objective", ArgT::Objective);
    t.exec(o, sb);
    let sd = t.lit(ob, "setdisplay");
    let sl = t.arg(sd, "slot", ArgT::ScoreSlot);
    t.exec(sl, sb);
    let o = t.arg(sl, "objective", ArgT::Objective);
    t.exec(o, sb);

    let pl = t.lit(k, "players");
    let l = t.lit(pl, "list");
    t.exec(l, sb);
    let tg = t.arg(l, "target", ArgT::ScoreHolder(true));
    t.exec(tg, sb);
    for verb in ["set", "add", "remove"] {
        let v = t.lit(pl, verb);
        let tg = t.arg(v, "targets", ArgT::ScoreHolder(false));
        let o = t.arg(tg, "objective", ArgT::Objective);
        let sc = t.arg(o, "score", ArgT::Int(if verb == "set" { i32::MIN } else { 0 }, i32::MAX));
        t.exec(sc, sb);
    }
    let g = t.lit(pl, "get");
    let tg = t.arg(g, "target", ArgT::ScoreHolder(true));
    let o = t.arg(tg, "objective", ArgT::Objective);
    t.exec(o, sb);
    let r = t.lit(pl, "reset");
    let tg = t.arg(r, "targets", ArgT::ScoreHolder(false));
    t.exec(tg, sb);
    let o = t.arg(tg, "objective", ArgT::Objective);
    t.exec(o, sb);
    let e = t.lit(pl, "enable");
    let tg = t.arg(e, "targets", ArgT::ScoreHolder(false));
    let o = t.arg(tg, "objective", ArgT::Objective);
    t.suggest(o, "minecraft:ask_server");
    t.exec(o, sb);
    let op = t.lit(pl, "operation");
    let tg = t.arg(op, "targets", ArgT::ScoreHolder(false));
    let to = t.arg(tg, "targetObjective", ArgT::Objective);
    let o = t.arg(to, "operation", ArgT::Operation);
    let src = t.arg(o, "source", ArgT::ScoreHolder(false));
    let so = t.arg(src, "sourceObjective", ArgT::Objective);
    t.exec(so, sb);
}

fn team(t: &mut Tree) {
    let k = t.lit(0, "team");
    t.perm(k, 2);
    let l = t.lit(k, "list");
    t.exec(l, tm);
    let a = t.arg(l, "team", ArgT::Team);
    t.exec(a, tm);
    let add = t.lit(k, "add");
    let a = t.arg(add, "team", ArgT::Word);
    t.exec(a, tm);
    let d = t.arg(a, "displayName", ArgT::Component);
    t.exec(d, tm);
    for verb in ["remove", "empty"] {
        let v = t.lit(k, verb);
        let a = t.arg(v, "team", ArgT::Team);
        t.exec(a, tm);
    }
    let j = t.lit(k, "join");
    let a = t.arg(j, "team", ArgT::Team);
    t.exec(a, tm);
    let m = t.arg(a, "members", ArgT::ScoreHolder(false));
    t.exec(m, tm);
    let lv = t.lit(k, "leave");
    let m = t.arg(lv, "members", ArgT::ScoreHolder(false));
    t.exec(m, tm);
    let md = t.lit(k, "modify");
    let a = t.arg(md, "team", ArgT::Team);
    let d = t.lit(a, "displayName");
    let v = t.arg(d, "displayName", ArgT::Component);
    t.exec(v, tm);
    let c = t.lit(a, "color");
    let v = t.arg(c, "value", ArgT::Color);
    t.exec(v, tm);
    for opt in ["friendlyFire", "seeFriendlyInvisibles"] {
        let n = t.lit(a, opt);
        let v = t.arg(n, "allowed", ArgT::Bool);
        t.exec(v, tm);
    }
    for opt in ["nametagVisibility", "deathMessageVisibility"] {
        let n = t.lit(a, opt);
        for l in ["never", "hideForOtherTeams", "hideForOwnTeam", "always"] {
            let x = t.lit(n, l);
            t.exec(x, tm);
        }
    }
    let n = t.lit(a, "collisionRule");
    for l in ["never", "pushOwnTeam", "pushOtherTeams", "always"] {
        let x = t.lit(n, l);
        t.exec(x, tm);
    }
    for opt in ["prefix", "suffix"] {
        let n = t.lit(a, opt);
        let v = t.arg(n, opt, ArgT::Component);
        t.exec(v, tm);
    }
}

// ───────── scoreboard (yc) ─────────

fn json_of(ctx: &Ctx, name: &str) -> Value {
    match ctx.get(name) {
        Val::Json(v) => as_comp(v),
        _ => json!({"text": ""}),
    }
}

fn sb(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    if has_lit(ctx, "objectives") {
        return sb_objectives(srv, ctx, out);
    }
    sb_players(srv, ctx, out)
}

fn sb_objectives(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    if has_lit(ctx, "list") {
        // yc.b(db): ns.b(ddn.c(), ddk::e) — HashMap 값 차례
        let mut names: Vec<String> = srv.scoreboard.objectives.iter().map(|o| o.name.clone()).collect();
        crate::cmd_tr::java_hash_order(&mut names, |n| n.as_str());
        if names.is_empty() {
            ok(out, &ctx.src, tr("commands.scoreboard.objectives.list.empty", &[]), false);
        } else {
            let list = format_list(names.iter().map(|n| obj_comp(srv, n)).collect());
            ok(out, &ctx.src, tr("commands.scoreboard.objectives.list.success", &[s(names.len()), list]), false);
        }
        return Ok(names.len() as i32);
    }
    if has_lit(ctx, "add") {
        let name = ctx.get("objective").str().to_string();
        let crit = ctx.get("criteria").str().to_string();
        if srv.scoreboard.objective(&name).is_some() {
            return Err(CmdErr::new("commands.scoreboard.objectives.add.duplicate", &[]));
        }
        if name.chars().count() > 16 {
            // dt.a: arguments.objective.tooLong (DynamicCommandExceptionType 16)
            return Err(CmdErr::new("commands.scoreboard.objectives.add.longName", &[s(16)]));
        }
        let disp = if ctx.has("displayName") { json_of(ctx, "displayName") } else { json!({"text": name}) };
        // ddq.e(): health 류는 hearts (1.16 은 기준이 정한다)
        let render = if crit == "health" { "hearts" } else { "integer" };
        let o = Objective { name: name.clone(), criteria: crit, display: clip(&plain(&disp), 32), render: render.into() };
        srv.scoreboard.objectives.push(o.clone());
        OBJ16.with(|m| m.borrow_mut().insert(name.clone(), disp));
        srv.broadcast(objective_packet(&o, 0));
        let c = obj_comp(srv, &name);
        ok(out, &ctx.src, tr("commands.scoreboard.objectives.add.success", &[c]), true);
        return Ok(srv.scoreboard.objectives.len() as i32);
    }
    if has_lit(ctx, "modify") {
        let name = obj(srv, ctx, "objective")?;
        if has_lit(ctx, "displayname") {
            let disp = json_of(ctx, "displayName");
            let o = srv.scoreboard.objective(&name).cloned().unwrap();
            if obj_display(&o) != disp {
                let text = clip(&plain(&disp), 32);
                OBJ16.with(|m| m.borrow_mut().insert(name.clone(), disp.clone()));
                if let Some(x) = srv.scoreboard.objective_mut(&name) {
                    x.display = text;
                }
                let o = srv.scoreboard.objective(&name).cloned().unwrap();
                srv.broadcast(objective_packet(&o, 2));
                ok(out, &ctx.src, tr("commands.scoreboard.objectives.modify.displayname", &[s(&name), obj_comp(srv, &name)]), true);
            }
            return Ok(0);
        }
        let r = if has_lit(ctx, "hearts") { "hearts" } else { "integer" };
        let o = srv.scoreboard.objective(&name).cloned().unwrap();
        if o.render != r {
            if let Some(x) = srv.scoreboard.objective_mut(&name) {
                x.render = r.into();
            }
            let o = srv.scoreboard.objective(&name).cloned().unwrap();
            srv.broadcast(objective_packet(&o, 2));
            ok(out, &ctx.src, tr("commands.scoreboard.objectives.modify.rendertype", &[obj_comp(srv, &name)]), true);
        }
        return Ok(0);
    }
    if has_lit(ctx, "remove") {
        let name = obj(srv, ctx, "objective")?;
        let c = obj_comp(srv, &name);
        let shown: Vec<usize> = (0..19).filter(|&k| srv.scoreboard.display[k].as_deref() == Some(name.as_str())).collect();
        srv.scoreboard.remove_objective(&name);
        OBJ16.with(|m| m.borrow_mut().remove(&name));
        let mut p = crate::proto::Out::id(0x3B);
        p.string(&name).i8(1);
        srv.broadcast(p);
        for k in shown {
            srv.broadcast(display_packet(k, ""));
        }
        ok(out, &ctx.src, tr("commands.scoreboard.objectives.remove.success", &[c]), true);
        return Ok(srv.scoreboard.objectives.len() as i32);
    }
    // setdisplay
    let slot = ctx.get("slot").int() as usize;
    let slot_name = crate::scoreboard::slot_name(slot).unwrap_or_default();
    if ctx.has("objective") {
        let name = obj(srv, ctx, "objective")?;
        if srv.scoreboard.display[slot].as_deref() == Some(name.as_str()) {
            return Err(CmdErr::new("commands.scoreboard.objectives.display.alreadySet", &[]));
        }
        srv.scoreboard.display[slot] = Some(name.clone());
        srv.broadcast(display_packet(slot, &name));
        // 정품 yc: objective.d() (getDisplayName — 꾸밈·호버 없음). 정품 1.16.5 서버 대조 {"text":"k"}
        let c = srv.scoreboard.objective(&name).map(obj_display).unwrap_or_else(|| json!({"text": name}));
        ok(out, &ctx.src, tr("commands.scoreboard.objectives.display.set", &[s(slot_name), c]), true);
        return Ok(0);
    }
    if srv.scoreboard.display[slot].is_none() {
        return Err(CmdErr::new("commands.scoreboard.objectives.display.alreadyEmpty", &[]));
    }
    srv.scoreboard.display[slot] = None;
    srv.broadcast(display_packet(slot, ""));
    ok(out, &ctx.src, tr("commands.scoreboard.objectives.display.cleared", &[s(slot_name)]), true);
    Ok(0)
}

/// ddm 값 (없으면 만든다 — ddn.c getOrCreatePlayerScore)
fn get_or_create(srv: &mut Server, who: &str, o: &str) -> i32 {
    let fresh = srv.scoreboard.score(who, o).is_none();
    let sc = srv.scoreboard.ensure_score(who, o);
    if fresh {
        // ddm 새 점수: 잠김(g = true) — trigger 는 enable 뒤에만
        sc.locked = true;
    }
    sc.value
}

fn sb_players(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    if has_lit(ctx, "list") {
        if ctx.has("target") {
            let who = holder1(srv, ctx, "target")?;
            let list: Vec<(String, i32)> = srv.scoreboard.scores.iter().filter(|x| x.player == who).map(|x| (x.objective.clone(), x.value)).collect();
            if list.is_empty() {
                ok(out, &ctx.src, tr("commands.scoreboard.players.list.entity.empty", &[s(&who)]), false);
            } else {
                ok(out, &ctx.src, tr("commands.scoreboard.players.list.entity.success", &[s(&who), s(list.len())]), false);
                // Map<ddk, ddm> 차례 = 객체 해시 (옮길 수 없다 — 만든 차례, 미확인)
                for (o, v) in &list {
                    let c = obj_comp(srv, o);
                    ok(out, &ctx.src, tr("commands.scoreboard.players.list.entity.entry", &[c, s(v)]), false);
                }
            }
            return Ok(list.len() as i32);
        }
        let all = srv.scoreboard.players();
        if all.is_empty() {
            ok(out, &ctx.src, tr("commands.scoreboard.players.list.empty", &[]), false);
        } else {
            ok(out, &ctx.src, tr("commands.scoreboard.players.list.success", &[s(all.len()), green_list(all.clone())]), false);
        }
        return Ok(all.len() as i32);
    }
    if has_lit(ctx, "get") {
        let who = holder1(srv, ctx, "target")?;
        let o = obj(srv, ctx, "objective")?;
        let Some(v) = srv.scoreboard.score(&who, &o).map(|x| x.value) else {
            return Err(CmdErr::new("commands.scoreboard.players.get.null", &[s(&o), s(&who)]));
        };
        let c = obj_comp(srv, &o);
        ok(out, &ctx.src, tr("commands.scoreboard.players.get.success", &[s(&who), s(v), c]), false);
        return Ok(v);
    }
    if has_lit(ctx, "set") || has_lit(ctx, "add") || has_lit(ctx, "remove") {
        let names = holders(srv, ctx, "targets", true)?;
        let o = obj_w(srv, ctx, "objective")?;
        let n = ctx.get("score").int();
        let verb = if has_lit(ctx, "set") { "set" } else if has_lit(ctx, "add") { "add" } else { "remove" };
        let mut sum: i32 = 0;
        for w in &names {
            let cur = get_or_create(srv, w, &o);
            let v = match verb {
                "set" => n,
                "add" => cur.wrapping_add(n),
                _ => cur.wrapping_sub(n),
            };
            set_value(srv, w, &o, v);
            sum = sum.wrapping_add(v);
        }
        let c = obj_comp(srv, &o);
        let msg = if verb == "set" {
            if names.len() == 1 {
                tr("commands.scoreboard.players.set.success.single", &[c, s(&names[0]), s(n)])
            } else {
                tr("commands.scoreboard.players.set.success.multiple", &[c, s(names.len()), s(n)])
            }
        } else if names.len() == 1 {
            tr(&format!("commands.scoreboard.players.{verb}.success.single"), &[s(n), c, s(&names[0]), s(sum)])
        } else {
            tr(&format!("commands.scoreboard.players.{verb}.success.multiple"), &[s(n), c, s(names.len())])
        };
        ok(out, &ctx.src, msg, true);
        return Ok(if verb == "set" { n.wrapping_mul(names.len() as i32) } else { sum });
    }
    if has_lit(ctx, "reset") {
        let names = holders(srv, ctx, "targets", true)?;
        if ctx.has("objective") {
            let o = obj(srv, ctx, "objective")?;
            for w in &names {
                if srv.scoreboard.score(w, &o).is_some() {
                    srv.scoreboard.reset_scores(w, Some(&o));
                    srv.broadcast(score_packet(w, &o, 1, 0));
                }
            }
            let c = obj_comp(srv, &o);
            let msg = if names.len() == 1 {
                tr("commands.scoreboard.players.reset.specific.single", &[c, s(&names[0])])
            } else {
                tr("commands.scoreboard.players.reset.specific.multiple", &[c, s(names.len())])
            };
            ok(out, &ctx.src, msg, true);
        } else {
            for w in &names {
                let objs: Vec<String> = srv.scoreboard.scores.iter().filter(|x| x.player == *w).map(|x| x.objective.clone()).collect();
                srv.scoreboard.reset_scores(w, None);
                // ddn.d(name, null): 이름 하나로 지움 알림 (목표 빈 글)
                if !objs.is_empty() {
                    srv.broadcast(score_packet(w, "", 1, 0));
                }
            }
            let msg = if names.len() == 1 {
                tr("commands.scoreboard.players.reset.all.single", &[s(&names[0])])
            } else {
                tr("commands.scoreboard.players.reset.all.multiple", &[s(names.len())])
            };
            ok(out, &ctx.src, msg, true);
        }
        return Ok(names.len() as i32);
    }
    if has_lit(ctx, "enable") {
        let names = holders(srv, ctx, "targets", true)?;
        let o = obj(srv, ctx, "objective")?;
        if srv.scoreboard.objective(&o).is_some_and(|x| x.criteria != "trigger") {
            return Err(CmdErr::new("commands.scoreboard.players.enable.invalid", &[]));
        }
        let mut n = 0;
        for w in &names {
            get_or_create(srv, w, &o);
            let sc = srv.scoreboard.ensure_score(w, &o);
            if sc.locked {
                sc.locked = false;
                n += 1;
            }
        }
        if n == 0 {
            return Err(CmdErr::new("commands.scoreboard.players.enable.failed", &[]));
        }
        let c = obj_comp(srv, &o);
        let msg = if names.len() == 1 {
            tr("commands.scoreboard.players.enable.success.single", &[c, s(&names[0])])
        } else {
            tr("commands.scoreboard.players.enable.success.multiple", &[c, s(names.len())])
        };
        ok(out, &ctx.src, msg, true);
        return Ok(n);
    }
    // operation (dv)
    let targets = holders(srv, ctx, "targets", true)?;
    let to = obj_w(srv, ctx, "targetObjective")?;
    let op = ctx.get("operation").str().to_string();
    let sources = holders(srv, ctx, "source", true)?;
    let so = obj(srv, ctx, "sourceObjective")?;
    let mut sum: i32 = 0;
    for t in &targets {
        get_or_create(srv, t, &to);
        for sname in &sources {
            get_or_create(srv, sname, &so);
            let a = srv.scoreboard.score(t, &to).map_or(0, |x| x.value);
            let b = srv.scoreboard.score(sname, &so).map_or(0, |x| x.value);
            if op == "><" {
                set_value(srv, t, &to, b);
                set_value(srv, sname, &so, a);
                continue;
            }
            let v = match op.as_str() {
                "=" => b,
                "+=" => a.wrapping_add(b),
                "-=" => a.wrapping_sub(b),
                "*=" => a.wrapping_mul(b),
                "/=" | "%=" => {
                    if b == 0 {
                        return Err(CmdErr::new("arguments.operation.div0", &[]));
                    }
                    if op == "/=" {
                        floor_div(a, b)
                    } else {
                        a.wrapping_sub(floor_div(a, b).wrapping_mul(b))
                    }
                }
                "<" => a.min(b),
                _ => a.max(b),
            };
            set_value(srv, t, &to, v);
        }
        sum = sum.wrapping_add(srv.scoreboard.score(t, &to).map_or(0, |x| x.value));
    }
    let c = obj_comp(srv, &to);
    let msg = if targets.len() == 1 {
        tr("commands.scoreboard.players.operation.success.single", &[c, s(&targets[0]), s(sum)])
    } else {
        tr("commands.scoreboard.players.operation.success.multiple", &[c, s(targets.len())])
    };
    ok(out, &ctx.src, msg, true);
    Ok(sum)
}

/// Math.floorDiv (afm.a)
fn floor_div(a: i32, b: i32) -> i32 {
    let q = a.wrapping_div(b);
    if (a % b != 0) && ((a < 0) != (b < 0)) {
        q - 1
    } else {
        q
    }
}

// ───────── team (yo) ─────────

fn team_send(srv: &mut Server, name: &str) {
    if let Some(t) = srv.scoreboard.team(name).cloned() {
        srv.broadcast(team_packet(&t, 2));
    }
}

fn tm(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    if has_lit(ctx, "list") {
        if ctx.has("team") {
            let t = team_of(srv, ctx)?;
            if t.players.is_empty() {
                ok(out, &ctx.src, tr("commands.team.list.members.empty", &[team_comp(&t)]), false);
            } else {
                ok(out, &ctx.src, tr("commands.team.list.members.success", &[team_comp(&t), s(t.players.len()), green_list(t.players.clone())]), false);
            }
            return Ok(t.players.len() as i32);
        }
        let mut teams = srv.scoreboard.teams.clone();
        crate::cmd_tr::java_hash_order(&mut teams, |t| t.name.as_str());
        if teams.is_empty() {
            ok(out, &ctx.src, tr("commands.team.list.teams.empty", &[]), false);
        } else {
            ok(out, &ctx.src, tr("commands.team.list.teams.success", &[s(teams.len()), format_list(teams.iter().map(team_comp).collect())]), false);
        }
        return Ok(teams.len() as i32);
    }
    if has_lit(ctx, "add") {
        let name = ctx.get("team").str().to_string();
        if srv.scoreboard.team(&name).is_some() {
            return Err(CmdErr::new("commands.team.add.duplicate", &[]));
        }
        if name.chars().count() > 16 {
            return Err(CmdErr::new("commands.team.add.longName", &[s(16)]));
        }
        let disp = if ctx.has("displayName") { json_of(ctx, "displayName") } else { json!({"text": name}) };
        let mut t = Team::new(&name);
        t.display = clip(&plain(&disp), 32);
        TEAM16.with(|m| m.borrow_mut().insert(name.clone(), (disp, json!({"text": ""}), json!({"text": ""}))));
        srv.scoreboard.teams.push(t.clone());
        srv.broadcast(team_packet(&t, 0));
        ok(out, &ctx.src, tr("commands.team.add.success", &[team_comp(&t)]), true);
        return Ok(srv.scoreboard.teams.len() as i32);
    }
    if has_lit(ctx, "remove") {
        let t = team_of(srv, ctx)?;
        srv.scoreboard.teams.retain(|x| x.name != t.name);
        TEAM16.with(|m| m.borrow_mut().remove(&t.name));
        srv.broadcast(team_packet(&t, 1));
        ok(out, &ctx.src, tr("commands.team.remove.success", &[team_comp(&t)]), true);
        return Ok(srv.scoreboard.teams.len() as i32);
    }
    if has_lit(ctx, "empty") {
        let t = team_of(srv, ctx)?;
        if t.players.is_empty() {
            return Err(CmdErr::new("commands.team.empty.unchanged", &[]));
        }
        if let Some(x) = srv.scoreboard.team_mut(&t.name) {
            x.players.clear();
        }
        srv.broadcast(team_players_packet(&t.name, &t.players, 4));
        ok(out, &ctx.src, tr("commands.team.empty.success", &[s(t.players.len()), team_comp(&t)]), true);
        return Ok(t.players.len() as i32);
    }
    if has_lit(ctx, "join") {
        let t = team_of(srv, ctx)?;
        let names = if ctx.has("members") {
            holders(srv, ctx, "members", true)?
        } else {
            // dz.c 없이: 출처 엔티티 하나 (getEntityOrException)
            let e = super::cmds::entity_src(ctx)?;
            vec![who(srv, e)]
        };
        for n in &names {
            if let Some(old) = srv.scoreboard.team_leave(n) {
                srv.broadcast(team_players_packet(&old, std::slice::from_ref(n), 4));
            }
            srv.scoreboard.team_join(n, &t.name);
        }
        srv.broadcast(team_players_packet(&t.name, &names, 3));
        let c = team_comp(&t);
        let msg = if names.len() == 1 { tr("commands.team.join.success.single", &[s(&names[0]), c]) } else { tr("commands.team.join.success.multiple", &[s(names.len()), c]) };
        ok(out, &ctx.src, msg, true);
        return Ok(names.len() as i32);
    }
    if has_lit(ctx, "leave") {
        let names = holders(srv, ctx, "members", true)?;
        for n in &names {
            if let Some(old) = srv.scoreboard.team_leave(n) {
                srv.broadcast(team_players_packet(&old, std::slice::from_ref(n), 4));
            }
        }
        let msg = if names.len() == 1 { tr("commands.team.leave.success.single", &[s(&names[0])]) } else { tr("commands.team.leave.success.multiple", &[s(names.len())]) };
        ok(out, &ctx.src, msg, true);
        return Ok(names.len() as i32);
    }
    // modify
    let t = team_of(srv, ctx)?;
    let name = t.name.clone();
    let tc = team_comp(&t);
    let parts = TEAM16.with(|m| m.borrow().get(&name).cloned()).unwrap_or((json!({"text": t.display}), json!({"text": t.prefix}), json!({"text": t.suffix})));
    if has_lit(ctx, "displayName") {
        let disp = json_of(ctx, "displayName");
        if parts.0 == disp {
            return Err(CmdErr::new("commands.team.option.name.unchanged", &[]));
        }
        TEAM16.with(|m| m.borrow_mut().insert(name.clone(), (disp.clone(), parts.1, parts.2)));
        if let Some(x) = srv.scoreboard.team_mut(&name) {
            x.display = clip(&plain(&disp), 32);
        }
        team_send(srv, &name);
        let t2 = srv.scoreboard.team(&name).cloned().unwrap();
        ok(out, &ctx.src, tr("commands.team.option.name.success", &[team_comp(&t2)]), true);
        return Ok(0);
    }
    if has_lit(ctx, "color") {
        let c = ctx.get("value").str().to_string();
        let id = color_index(&c);
        if t.color == id {
            return Err(CmdErr::new("commands.team.option.color.unchanged", &[]));
        }
        if let Some(x) = srv.scoreboard.team_mut(&name) {
            x.color = id;
        }
        team_send(srv, &name);
        let t2 = srv.scoreboard.team(&name).cloned().unwrap();
        ok(out, &ctx.src, tr("commands.team.option.color.success", &[team_comp(&t2), s(&c)]), true);
        return Ok(0);
    }
    if has_lit(ctx, "friendlyFire") || has_lit(ctx, "seeFriendlyInvisibles") {
        let v = matches!(ctx.get("allowed"), Val::Bool(true));
        let ff = has_lit(ctx, "friendlyFire");
        let cur = if ff { t.friendly_fire } else { t.see_friendly_invisibles };
        let key = if ff { "friendlyfire" } else { "seeFriendlyInvisibles" };
        if cur == v {
            return Err(CmdErr::new(&format!("commands.team.option.{key}.already{}", if v { "Enabled" } else { "Disabled" }), &[]));
        }
        if let Some(x) = srv.scoreboard.team_mut(&name) {
            if ff {
                x.friendly_fire = v;
            } else {
                x.see_friendly_invisibles = v;
            }
        }
        team_send(srv, &name);
        ok(out, &ctx.src, tr(&format!("commands.team.option.{key}.{}", if v { "enabled" } else { "disabled" }), &[tc]), true);
        return Ok(0);
    }
    for (opt, which) in [("nametagVisibility", 0), ("deathMessageVisibility", 1), ("collisionRule", 2)] {
        if !has_lit(ctx, opt) {
            continue;
        }
        let vals: &[&str] = if which == 2 { &["never", "pushOwnTeam", "pushOtherTeams", "always"] } else { &["never", "hideForOtherTeams", "hideForOwnTeam", "always"] };
        let v = vals.iter().copied().find(|l| has_lit(ctx, l)).unwrap_or("always");
        let cur = match which {
            0 => t.nametag.clone(),
            1 => t.death_message.clone(),
            _ => t.collision.clone(),
        };
        if cur == v {
            return Err(CmdErr::new(&format!("commands.team.option.{opt}.unchanged"), &[]));
        }
        if let Some(x) = srv.scoreboard.team_mut(&name) {
            match which {
                0 => x.nametag = v.into(),
                1 => x.death_message = v.into(),
                _ => x.collision = v.into(),
            }
        }
        team_send(srv, &name);
        // ddp.b.b() / ddp.a.b(): 번역 성분 team.visibility.<이름> · team.collision.<이름>
        let vk = if which == 2 { format!("team.collision.{v}") } else { format!("team.visibility.{v}") };
        ok(out, &ctx.src, tr(&format!("commands.team.option.{opt}.success"), &[tc, tr(&vk, &[])]), true);
        return Ok(0);
    }
    // prefix / suffix (yo.b / yo.c: 보낸 이에게만, 1 을 돌려준다)
    let pre = has_lit(ctx, "prefix");
    let v = json_of(ctx, if pre { "prefix" } else { "suffix" });
    let text = clip(&plain(&v), 16);
    let (d, p, sfx) = parts;
    let np = if pre { (d, v.clone(), sfx) } else { (d, p, v.clone()) };
    TEAM16.with(|m| m.borrow_mut().insert(name.clone(), np));
    if let Some(x) = srv.scoreboard.team_mut(&name) {
        if pre {
            x.prefix = text;
        } else {
            x.suffix = text;
        }
    }
    team_send(srv, &name);
    ok(out, &ctx.src, tr(if pre { "commands.team.option.prefix.success" } else { "commands.team.option.suffix.success" }, &[v]), false);
    Ok(1)
}

// ───────── trigger (yu) · teammsg (yp) ─────────

fn trigger(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    // db.h() getPlayerOrException
    let Some(crate::cmd_sel::Target::Player(i)) = ctx.src.ent else { return Err(CmdErr::new("permissions.requires.player", &[])) };
    let o = obj(srv, ctx, "objective")?;
    if srv.scoreboard.objective(&o).is_some_and(|x| x.criteria != "trigger") {
        return Err(CmdErr::new("commands.trigger.failed.invalid", &[]));
    }
    let me = srv.players[i].name.clone();
    // ddn.b(name, obj) hasPlayerScore — 없거나 잠겼으면 unprimed
    match srv.scoreboard.score(&me, &o) {
        Some(x) if !x.locked => {}
        _ => return Err(CmdErr::new("commands.trigger.failed.unprimed", &[])),
    }
    if let Some(x) = srv.scoreboard.score_mut(&me, &o) {
        x.locked = true;
    }
    let cur = srv.scoreboard.score(&me, &o).map_or(0, |x| x.value);
    let c = obj_comp(srv, &o);
    if has_lit(ctx, "set") {
        let v = ctx.get("value").int();
        set_value(srv, &me, &o, v);
        ok(out, &ctx.src, tr("commands.trigger.set.success", &[c, s(v)]), true);
        return Ok(v);
    }
    let add = if has_lit(ctx, "add") { ctx.get("value").int() } else { 1 };
    let v = cur.wrapping_add(add);
    set_value(srv, &me, &o, v);
    if has_lit(ctx, "add") {
        ok(out, &ctx.src, tr("commands.trigger.add.success", &[c, s(add)]), true);
    } else {
        ok(out, &ctx.src, tr("commands.trigger.simple.success", &[c]), true);
    }
    Ok(v)
}

fn teammsg(srv: &mut Server, ctx: &Ctx, _: &mut Out) -> R {
    // db.g() getEntityOrException
    let e = super::cmds::entity_src(ctx)?;
    let me_name = who(srv, e);
    let Some(t) = srv.scoreboard.teams.iter().find(|t| t.players.iter().any(|p| *p == me_name)).cloned() else {
        return Err(CmdErr::new("commands.teammsg.failed.noteam", &[]));
    };
    let msg = super::cmds::message_comp(srv, ctx, "message");
    // ddl.d().c(a): 팀 이름 성분 + 호버 chat.type.team.hover · 클릭 /teammsg
    let mut tc = team_comp(&t);
    tc["hoverEvent"] = json!({"action": "show_text", "contents": {"translate": "chat.type.team.hover"}});
    tc["clickEvent"] = json!({"action": "suggest_command", "value": "/teammsg "});
    let src_name = super::src_name(srv, &ctx.src);
    let n = srv.players.len();
    for k in 0..n {
        if !srv.players[k].joined {
            continue;
        }
        if Some(crate::cmd_sel::Target::Player(k)) == Some(e) {
            crate::cmd::send_json(srv, k, &tr("chat.type.team.sent", &[tc.clone(), src_name.clone(), msg.clone()]).to_string());
        } else if t.players.iter().any(|p| *p == srv.players[k].name) {
            crate::cmd::send_json(srv, k, &tr("chat.type.team.text", &[tc.clone(), src_name.clone(), msg.clone()]).to_string());
        }
    }
    let _ = name_comp;
    let _ = ents;
    Ok(srv.players.iter().filter(|p| p.joined).count() as i32)
}
