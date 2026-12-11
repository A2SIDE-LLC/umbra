//! ---- isdpack2 ---- 데이터팩 명령을 1.13+ brigadier 디스패처(cmd13)에 잇기. 레인 문서: docs/lanes/isdpack.md §isdpack2
//!
//! 정품 1.16.5 대조: xb FunctionCommand (`function <name>` · 제안 = 함수 태그 `#` + 함수 이름) · ev FunctionArgument (실행 때 찾기 —
//! arguments.function.unknown / .tag.unknown) · wn DataPackCommand (enable <name> [after|before <existing>|last|first] · disable <name> ·
//! list [available|enabled], 이름 제안 = 고른/안 고른 팩) · xv ReloadCommand · wl ClearInventoryCommands (clear [targets [item [maxCount]]]) ·
//! ez ItemPredicateArgument · cy CommandFunction.a (줄마다 dispatcher.parse — 읽기 실패면 함수 통째로 버림) · dd SharedSuggestionProvider.
//!
//! cmd13 나무에 아직 없는 옛 명령(tellraw·scoreboard …)은 숨은 뿌리 글자 + 탐욕 인수로 단다 — 함수 줄 미리 읽기와
//! `execute … run <옛 명령>` 이 정품처럼 읽히게. 실행은 옛 몸통(1.12 문법). cmd.rs dispatch·S11 에는 안 보인다(tree::Node.hidden).

use crate::cmd13::args::{ArgT, Val};
use crate::cmd13::reader::{s, CmdErr};
use crate::cmd13::tree::{Ctx, Out, Parsed, Tree};
use crate::cmd13::{name_comp, ok, tr, Src};
use crate::cmd_sel::Target;
use crate::server::Server;
use serde_json::{json, Value};

type R = Result<i32, CmdErr>;

const ASK: &str = "minecraft:ask_server";

/// cmd13/extra.rs EXTRA 에 건다
pub fn register(t: &mut Tree) {
    // xb function
    let k = t.lit(0, "function");
    t.perm(k, 2);
    let a = t.arg(k, "name", ArgT::Function);
    t.suggest(a, ASK);
    t.exec(a, function);

    // wn datapack
    let k = t.lit(0, "datapack");
    t.perm(k, 2);
    let en = t.lit(k, "enable");
    let name = t.arg(en, "name", ArgT::Str);
    t.suggest(name, ASK);
    t.exec(name, dp_enable);
    for l in ["after", "before"] {
        let w = t.lit(name, l);
        let ex = t.arg(w, "existing", ArgT::Str);
        t.suggest(ex, ASK);
        t.exec(ex, dp_enable);
    }
    for l in ["last", "first"] {
        let w = t.lit(name, l);
        t.exec(w, dp_enable);
    }
    let dis = t.lit(k, "disable");
    let name = t.arg(dis, "name", ArgT::Str);
    t.suggest(name, ASK);
    t.exec(name, dp_disable);
    let list = t.lit(k, "list");
    t.exec(list, dp_list);
    for l in ["available", "enabled"] {
        let w = t.lit(list, l);
        t.exec(w, dp_list);
    }

    // xv reload
    let k = t.lit(0, "reload");
    t.perm(k, 2);
    t.exec(k, reload);

    // wl clear
    let k = t.lit(0, "clear");
    t.perm(k, 2);
    t.exec(k, clear);
    let tg = t.arg(k, "targets", ArgT::Entity(false, true));
    t.exec(tg, clear);
    let it = t.arg(tg, "item", ArgT::ItemPred);
    t.exec(it, clear);
    let mc = t.arg(it, "maxCount", ArgT::Int(0, i32::MAX));
    t.exec(mc, clear);

    // 옛 명령 (나무에 없는 1.16 뿌리 이름) — 숨은 글자 + 탐욕 `args`
    for &(n, lvl) in super::COMMANDS16 {
        if t.command(n).is_some() || t.nodes[0].children.iter().any(|&c| t.name(c) == n) {
            continue;
        }
        let l = t.lit(0, n);
        t.perm(l, lvl);
        t.hide(l);
        t.exec(l, legacy_line);
        let g = t.arg(l, "args", ArgT::Greedy);
        t.exec(g, legacy_line);
    }
}

// ───────── 숨은 옛 명령 ─────────

/// 옛 몸통으로 (1.12 문법·문구). 실행 주체가 플레이어면 그 사람, 아니면 콘솔 꼴 — 몹 @s 는 미확인
fn legacy_line(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let t = crate::cmd13::cmds::tree();
    let name = ctx.nodes.first().map(|&n| t.name(n)).unwrap_or("");
    let line = match ctx.get("args") {
        Val::Str(a) => format!("{name} {a}"),
        _ => name.to_string(),
    };
    let me = match ctx.src.ent {
        Some(Target::Player(i)) => Some(i),
        _ => None,
    };
    let lines = crate::cmd::run_at_perm(srv, me, None, &line, ctx.src.pos);
    let good = !crate::cmd::failed(&lines);
    if !ctx.src.silent {
        out.extend(lines);
    }
    Ok(good as i32)
}

// ───────── function ─────────

/// ev.a(ctx, "name"): 실행 때 찾기
fn functions_of(srv: &Server, v: &Val) -> Result<Vec<String>, CmdErr> {
    match v {
        Val::Func(true, id) => crate::v1122::function::tag(srv, id).ok_or_else(|| CmdErr::new("arguments.function.tag.unknown", &[s(id)])),
        Val::Func(false, id) => {
            if srv.func12.map.contains_key(id) {
                Ok(vec![id.clone()])
            } else {
                Err(CmdErr::new("arguments.function.unknown", &[s(id)]))
            }
        }
        _ => Ok(vec![]),
    }
}

/// xb.a(db, Collection): 함수마다 vx.a(cy, 보낸 이.피드백 끔.권한 최소 2) 의 합 → success.single / .multiple (알림)
fn function(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let fns = functions_of(srv, ctx.get("name"))?;
    let run_src = Src { silent: true, perm: ctx.src.perm.max(2), ..ctx.src.clone() };
    let mut n = 0i32;
    for k in &fns {
        n = n.wrapping_add(crate::v1122::function::run16(srv, k, run_src.clone()));
    }
    let c = if fns.len() == 1 { tr("commands.function.success.single", &[s(n), s(&fns[0])]) } else { tr("commands.function.success.multiple", &[s(n), s(fns.len())]) };
    ok(out, &ctx.src, c, true);
    Ok(n)
}

// ───────── datapack ─────────

fn str_arg(ctx: &Ctx, name: &str) -> String {
    ctx.get(name).str().to_string()
}

/// wn.a(ctx, name, enable): 없으면 unknown, 켜려는데 켜졌으면 enable.failed, 끄려는데 꺼졌으면 disable.failed (실행 때 — 문맥 없음)
fn pick(srv: &Server, name: &str, enable: bool) -> Result<(), CmdErr> {
    if !srv.dpack.available.contains_key(name) {
        return Err(CmdErr::new("commands.datapack.unknown", &[s(name)]));
    }
    let on = srv.dpack.selected.iter().any(|x| x == name);
    if enable && on {
        return Err(CmdErr::new("commands.datapack.enable.failed", &[s(name)]));
    }
    if !enable && !on {
        return Err(CmdErr::new("commands.datapack.disable.failed", &[s(name)]));
    }
    Ok(())
}

fn dp_enable(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    use crate::cmd13::cmds::has_lit;
    // wn: 이름은 실행 때 다시 찾은 목록에서 (abw.a() 는 list·enable 때)
    srv.dpack.available = super::scan(&srv.level.dir);
    let name = str_arg(ctx, "name");
    pick(srv, &name, true)?;
    let mut list = srv.dpack.selected.clone();
    if has_lit(ctx, "first") {
        list.insert(0, name.clone());
    } else if has_lit(ctx, "before") || has_lit(ctx, "after") {
        let ex = str_arg(ctx, "existing");
        pick(srv, &ex, false)?;
        let at = list.iter().position(|x| *x == ex).unwrap_or(0);
        list.insert(if has_lit(ctx, "after") { at + 1 } else { at }, name.clone());
    } else {
        // last / 기본: abu.b TOP → 끝 (고정 팩 없음)
        list.push(name.clone());
    }
    let link = srv.dpack.available[&name].link(true);
    ok(out, &ctx.src, tr("commands.datapack.modify.enable", &[link]), true);
    super::reload_with(srv, list);
    Ok(srv.dpack.selected.len() as i32)
}

fn dp_disable(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    srv.dpack.available = super::scan(&srv.level.dir);
    let name = str_arg(ctx, "name");
    pick(srv, &name, false)?;
    let mut list = srv.dpack.selected.clone();
    list.retain(|x| *x != name);
    let link = srv.dpack.available[&name].link(true);
    ok(out, &ctx.src, tr("commands.datapack.modify.disable", &[link]), true);
    super::reload_with(srv, list);
    Ok(srv.dpack.selected.len() as i32)
}

/// wn.b/c: list = 켠 것 + 있는 것 (보낸 이에게만)
fn dp_list(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    use crate::cmd13::cmds::has_lit;
    let (en, av) = (has_lit(ctx, "enabled"), has_lit(ctx, "available"));
    let mut n = 0;
    if !av {
        let (c, k) = super::enabled_comp(srv);
        ok(out, &ctx.src, c, false);
        n = k;
    }
    if !en {
        let (c, k) = super::available_comp(srv);
        ok(out, &ctx.src, c, false);
        n = if av { k } else { n + k };
    }
    Ok(n as i32)
}

// ───────── reload ─────────

/// xv: commands.reload.success (알림) 먼저, 그다음 다시 고르고 읽기
fn reload(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    ok(out, &ctx.src, tr("commands.reload.success", &[]), true);
    super::reload(srv);
    Ok(0)
}

// 정품 1.16.5 는 /reload·/datapack 뒤에 명령 트리(0x10)를 다시 보내지 않는다 (2026-11-25 tools/isdpack2/compare.sh 로 확인 —
// 함수·팩 이름 제안은 ask_server 라 트리가 안 바뀐다). 그래서 isrv 도 안 보낸다.

// ───────── clear ─────────

enum ItemTest {
    Name(String, Option<crate::nbt::Compound>),
    Tag(Vec<String>, Option<crate::nbt::Compound>),
    Any,
}

impl ItemTest {
    fn test(&self, it: &crate::proto::Item) -> bool {
        let (ok_id, want) = match self {
            ItemTest::Any => return true,
            ItemTest::Name(n, w) => (super::tags::item_name16(it.id, it.damage).is_some_and(|x| x == n), w),
            ItemTest::Tag(v, w) => (super::tags::item_name16(it.id, it.damage).is_some_and(|x| v.iter().any(|y| y == x)), w),
        };
        // mp.a(want, stack.getTag(), true) — isrv 아이템 nbt 는 1.8 꼴 (미확인: 1.13+ 꼴 차이)
        ok_id
            && want.as_ref().is_none_or(|w| {
                it.tag.as_ref().is_some_and(|h| crate::cmd13::data::nbt_compare(&crate::nbt::Tag::Compound(w.clone()), &crate::nbt::Tag::Compound(h.clone()), true))
            })
    }
}

/// aoo.a(stack, pred, max, countOnly)
fn take(slot: &mut Option<crate::proto::Item>, p: &ItemTest, max: i32, count_only: bool) -> i32 {
    let Some(it) = slot.as_mut() else { return 0 };
    if it.count <= 0 || !p.test(it) {
        return 0;
    }
    let have = it.count as i32;
    if count_only {
        return have;
    }
    let n = if max < 0 { have } else { max.min(have) };
    it.count -= n as i8;
    if it.count <= 0 {
        *slot = None;
    }
    n
}

/// wl.a: 플레이어마다 bfv.a(pred, max, 조합칸) — 인벤토리(주 36 · 갑옷 4 · 왼손) → 2×2 조합칸 → 커서
fn clear(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list: Vec<Target> = if ctx.has("targets") {
        crate::cmd13::cmds::ents(srv, ctx, "targets", true, true)?
    } else {
        match ctx.src.ent {
            Some(t @ Target::Player(_)) => vec![t],
            _ => return Err(CmdErr::new("permissions.requires.player", &[])),
        }
    };
    let p = match ctx.get("item") {
        Val::ItemPred(false, id, nbt) => ItemTest::Name(id.clone(), nbt.clone()),
        Val::ItemPred(true, id, nbt) => {
            let v = super::active().and_then(|a| a.tags.get("items", id).map(|v| v.to_vec()));
            let Some(v) = v else { return Err(CmdErr::new("arguments.item.tag.unknown", &[s(id)])) };
            ItemTest::Tag(v, nbt.clone())
        }
        _ => ItemTest::Any,
    };
    let max = if ctx.has("maxCount") { ctx.get("maxCount").int() } else { -1 };
    let count_only = max == 0;
    let mut total = 0i32;
    for &t in &list {
        let Target::Player(i) = t else { continue };
        let inv = &mut srv.players[i].inv;
        let mut n = 0i32;
        let step = |slot: &mut Option<crate::proto::Item>, n: &mut i32| {
            *n += take(slot, &p, max - *n, count_only);
        };
        for k in 0..inv.main.len() {
            step(&mut inv.main[k], &mut n);
        }
        // 1.16 갑옷 칸 차례 = 발·다리·몸·머리 (isrv armor[0] = 발)
        for k in 0..inv.armor.len() {
            step(&mut inv.armor[k], &mut n);
        }
        step(&mut inv.offhand, &mut n);
        for k in 0..inv.craft.len() {
            step(&mut inv.craft[k], &mut n);
        }
        step(&mut inv.cursor, &mut n);
        srv.send_inventory(i);
        total += n;
    }
    if total == 0 {
        if list.len() == 1 {
            let nm = match list[0] {
                Target::Player(i) => json!({"text": srv.players[i].name}),
                _ => json!({"text": ""}),
            };
            return Err(CmdErr::raw(tr("clear.failed.single", &[nm])));
        }
        return Err(CmdErr::raw(tr("clear.failed.multiple", &[s(list.len())])));
    }
    let kind = if count_only { "test" } else { "success" };
    let c = if list.len() == 1 {
        tr(&format!("commands.clear.{kind}.single"), &[s(total), name_comp(srv, list[0])])
    } else {
        tr(&format!("commands.clear.{kind}.multiple"), &[s(total), s(list.len())])
    };
    ok(out, &ctx.src, c, true);
    Ok(total)
}

// ───────── 탭 완성 (ask_server) ─────────

/// dd.a(String, String) matchesSubStr: 처음 또는 '_' 뒤에서 시작하면
fn sub_match(input: &str, s: &str) -> bool {
    let mut i = 0;
    loop {
        if s[i..].starts_with(input) {
            return true;
        }
        match s[i..].find('_') {
            Some(j) => i += j + 1,
            None => return false,
        }
    }
}

/// dd.a(Iterable<vk>, builder, prefix) suggestResource
fn suggest_res(names: &[String], remaining: &str, prefix: &str, out: &mut Vec<String>) {
    let low = remaining.to_lowercase();
    let Some(input) = low.strip_prefix(prefix) else { return };
    for n in names {
        let (ns, path) = n.split_once(':').unwrap_or(("minecraft", n));
        let hit = if input.contains(':') { sub_match(input, n) } else { sub_match(input, ns) || (ns == "minecraft" && sub_match(input, path)) };
        if hit {
            out.push(format!("{prefix}{n}"));
        }
    }
}

/// cmd::complete 이 1.13+ 데이터팩 서버에서 먼저 묻는다. None = 이 명령 아님
pub fn complete(srv: &Server, i: usize, text: &str) -> Option<Vec<String>> {
    if !srv.dpack.on || !crate::cmd13::on(srv) {
        return None;
    }
    let rest = text.strip_prefix('/')?;
    let parts: Vec<&str> = rest.split(' ').collect();
    let cmd = *parts.first()?;
    if !matches!(cmd, "function" | "datapack") || parts.len() < 2 {
        return None;
    }
    if crate::cmd_perm::op_level(srv, i) < 2 {
        return Some(vec![]);
    }
    let last = *parts.last().unwrap_or(&"");
    let mut out = Vec::new();
    match (cmd, parts.len()) {
        ("function", 2) => {
            let mut tags: Vec<String> = srv.func12.tags.keys().cloned().collect();
            tags.sort();
            let mut fns: Vec<String> = srv.func12.map.keys().cloned().collect();
            fns.sort();
            suggest_res(&tags, last, "#", &mut out);
            suggest_res(&fns, last, "", &mut out);
        }
        ("datapack", 3) | ("datapack", 5) => {
            let sel = &srv.dpack.selected;
            let want_sel = match (parts[1], parts.len()) {
                ("enable", 3) => false,
                ("disable", 3) => true,
                ("enable", 5) if matches!(parts[3], "before" | "after") => true,
                _ => return Some(out),
            };
            let low = last.to_lowercase();
            for id in srv.dpack.available.keys() {
                if sel.contains(id) != want_sel {
                    continue;
                }
                let e = super::escape_if_required(id);
                if e.to_lowercase().starts_with(&low) {
                    out.push(e);
                }
            }
        }
        _ => {}
    }
    Some(out)
}

// ───────── 함수 줄 미리 읽기 (cy.a) ─────────

/// 미리 읽은 함수 줄 하나 (cy.b — ParseResults 를 들고 있다가 실행 때 출처만 바꿔 넣는다)
#[derive(Clone)]
pub struct Pre {
    pub text: String,
    pub parsed: Parsed,
}

/// 서버 로그용 영어 문장 (정품 en_us 의 몇 개 — 나머지는 번역 키 그대로, 미확인)
fn english(msg: &Value) -> String {
    let key = msg["translate"].as_str().unwrap_or("");
    let args: Vec<String> = msg["with"].as_array().map(|a| a.iter().map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).collect()).unwrap_or_default();
    let fmt = match key {
        "command.unknown.command" => "Unknown or incomplete command, see below for error",
        "command.unknown.argument" => "Incorrect argument for command",
        "command.expected.separator" => "Expected whitespace to end one argument, but found trailing data",
        "argument.id.invalid" => "Invalid ID",
        "argument.literal.incorrect" => "Expected literal %s",
        "argument.block.id.invalid" => "Unknown block type '%s'",
        "argument.item.id.invalid" => "Unknown item '%s'",
        "argument.block.tag.disallowed" => "Tags aren't allowed here, only actual blocks",
        "argument.item.tag.disallowed" => "Tags aren't allowed here, only actual items",
        "argument.entity.selector.unknown" => "Unknown selector type '%s'",
        "argument.entity.options.unknown" => "Unknown option '%s'",
        "argument.pos3d.incomplete" => "Incomplete (expected 3 coordinates)",
        "parsing.int.expected" => "Expected integer",
        "parsing.int.invalid" => "Invalid integer '%s'",
        "parsing.quote.expected.start" => "Expected quote to start a string",
        _ => return if args.is_empty() { key.to_string() } else { format!("{key} {args:?}") },
    };
    let mut o = fmt.to_string();
    for a in args {
        o = o.replacen("%s", &a, 1);
    }
    o
}

/// CommandSyntaxException.getMessage (+ " at position N: …<--[HERE]")
fn syntax_message(e: &CmdErr) -> String {
    let m = english(&e.msg);
    match &e.ctx {
        Some((input, cursor)) => {
            let chars: Vec<char> = input.chars().collect();
            let c = (*cursor).min(chars.len());
            let pre = if c > 10 { "..." } else { "" };
            let seg: String = chars[c.saturating_sub(10)..c].iter().collect();
            format!("{m} at position {c}: {pre}{seg}<--[HERE]")
        }
        None => m,
    }
}

/// cy.a(vk, dispatcher, db, List): 줄마다 trim · `#`·빈 줄 건너뜀 · `/` 로 시작하면 오류 · 디스패처로 끝까지 못 읽으면 오류 (함수 통째로 버림).
/// 읽는 출처 = 함수 권한(function-permission-level) 의 빈 출처 (vw)
pub fn parse_lines(srv: &Server, text: &str) -> Result<Vec<Pre>, String> {
    let tree = crate::cmd13::cmds::tree();
    let perm = srv.props.function_permission_level();
    let src = Src { me: None, ent: None, pos: (0.0, 0.0, 0.0), rot: (0.0, 0.0), perm, eyes: false, silent: true, stores: vec![], dim: None };
    let mut out = Vec::new();
    for (k, raw) in text.lines().enumerate() {
        let n = k + 1;
        let l = raw.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some(r) = l.strip_prefix('/') {
            if r.starts_with('/') {
                return Err(format!("Unknown or invalid command '{l}' on line {n} (if you intended to make a comment, use '#' not '//')"));
            }
            // StringReader.readUnquotedString: 0-9 A-Z a-z _ - . +
            let w: String = r.chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+')).collect();
            return Err(format!("Unknown or invalid command '{l}' on line {n} (did you mean '{w}'? Do not use a preceding forwards slash.)"));
        }
        let p = crate::cmd13::tree::parse(tree, srv, l, src.clone());
        if p.reader.can_read() {
            // dc.a(ParseResults)
            let e = if p.errors.len() == 1 {
                p.errors[0].clone()
            } else {
                let key = if p.ctx.range.0 == p.ctx.range.1 { "command.unknown.command" } else { "command.unknown.argument" };
                CmdErr::at(key, &[], &p.reader)
            };
            return Err(format!("Whilst parsing command on line {n}: {}", syntax_message(&e)));
        }
        out.push(Pre { text: l.to_string(), parsed: p });
    }
    Ok(out)
}

/// cy.b.a: dispatcher.execute(ParseResults(context.withSource(출처), …)) — 오류는 vx.a.a 가 삼킨다
pub fn exec_pre(srv: &mut Server, pre: &Pre, src: Src) {
    let mut p = pre.parsed.clone();
    p.ctx.src = src;
    let mut out = Vec::new();
    let _ = crate::cmd13::tree::execute(srv, p, &mut out);
}
