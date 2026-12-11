//! 실행 계열 명령: execute, testfor, testforblock, tellraw, title, particle, playsound,
//! spreadplayers, blockdata, entitydata. (정품 ad, bq, aak, aq, bs, au, av, bj, s, ac)
//! achievement·stats 는 아직 구현하지 않았다 (정품 p, bk).

use crate::nbt::{Compound, Tag};
use crate::proto::{Out};
use crate::server::Server;
use crate::cmd_tr as tr;

pub const PARTICLES: &[(i32, &str, bool)] = &[
    (0, "explode", true),
    (1, "largeexplode", true),
    (2, "hugeexplosion", true),
    (3, "fireworksSpark", false),
    (4, "bubble", false),
    (5, "splash", false),
    (6, "wake", false),
    (7, "suspended", false),
    (8, "depthsuspend", false),
    (9, "crit", false),
    (10, "magicCrit", false),
    (11, "smoke", false),
    (12, "largesmoke", false),
    (13, "spell", false),
    (14, "instantSpell", false),
    (15, "mobSpell", false),
    (16, "mobSpellAmbient", false),
    (17, "witchMagic", false),
    (18, "dripWater", false),
    (19, "dripLava", false),
    (20, "angryVillager", false),
    (21, "happyVillager", false),
    (22, "townaura", false),
    (23, "note", false),
    (24, "portal", false),
    (25, "enchantmenttable", false),
    (26, "flame", false),
    (27, "lava", false),
    (28, "footstep", false),
    (29, "cloud", false),
    (30, "reddust", false),
    (31, "snowballpoof", false),
    (32, "snowshovel", false),
    (33, "slime", false),
    (34, "heart", false),
    (35, "barrier", false),
    (36, "iconcrack_", false),
    (37, "blockcrack_", false),
    (38, "blockdust_", false),
    (39, "droplet", false),
    (40, "take", false),
    (41, "mobappearance", true),
];

pub fn command(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Option<Vec<String>> {
    let Some(&cmd) = a.first() else { return None };
    let args = &a[1..];
    Some(match cmd {
        "execute" => execute(srv, me, src, args),
        "testfor" => testfor(srv, me, src, args),
        "testforblock" => testforblock(srv, me, src, args),
        "tellraw" => tellraw(srv, me, src, args),
        "title" => title(srv, me, src, args),
        "particle" => particle(srv, me, src, args),
        "playsound" => playsound(srv, me, src, args),
        "spreadplayers" => spreadplayers(srv, me, src, args),
        "blockdata" => blockdata(srv, me, src, args),
        "entitydata" => entitydata(srv, me, src, args),
        _ => return None,
    })
}

fn execute(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.len() < 5 {
        return vec![tr::usage("commands.execute.usage")];
    }
    let Ok(t) = crate::cmd_sel::one_entity(srv, me, src, a[0]) else {
        return vec![tr::entity_err(a[0])];
    };
    let tname = t.name(srv);
    let (ex, ey, ez) = t.pos(srv);
    // i.b(double, String, false)
    let c = |base: f64, v: &str| tr::coord_b(base, v, 0, 0, false);
    let (x, y, z) = match (c(ex, a[1]), c(ey, a[2]), c(ez, a[3])) {
        (Ok(x), Ok(y), Ok(z)) => (x, y, z),
        (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return vec![e],
    };
    let mut start = 4;
    if a[4] == "detect" && a.len() > 10 {
        let (dx, dy, dz) = match (c(x, a[5]), c(y, a[6]), c(z, a[7])) {
            (Ok(x), Ok(y), Ok(z)) => (x, y, z),
            (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return vec![e],
        };
        let (bx, by, bz) = (dx.floor() as i32, dy.floor() as i32, dz.floor() as i32);
        // i.g(m, String): commands.give.block.notFound
        let Some((bid, _)) = crate::cmd_build::block_arg(a[8]) else {
            return vec![crate::cmd_build::block_not_found(a[8])];
        };
        let want_meta = match tr::int_in(a[9], -1, 15) {
            Ok(n) => n,
            Err(e) => return vec![e],
        };
        let state = srv.world.get(bx, by, bz);
        if state >> 4 != bid || (want_meta >= 0 && (state & 15) as i32 != want_meta) {
            return vec![tr::err("commands.execute.failed", &[tr::s("detect"), tr::s(&tname)])];
        }
        start = 10;
    }
    let cmdline = a[start..].join(" ");
    let inner_src = (x, y, z);
    let inner_me = match t {
        crate::cmd_sel::Target::Player(i) => Some(i),
        _ => None,
    };
    // 정품 ad.java 의 익명 sender: a(n.a,int) 를 대상 엔티티로 넘긴다 (몹도 CommandStats 를 적는다)
    // ---- c1102 ---- 수레·보트 등(Target::Other)은 isrv 가 CommandStats 를 안 들고 있어 주인 없이 돌린다 (미구현: 그 엔티티 stats)
    let inner_owner = match t {
        crate::cmd_sel::Target::Player(i) => Some(crate::cmd_full::Owner::Player(i)),
        crate::cmd_sel::Target::Mob(i) => Some(crate::cmd_full::Owner::Mob(i)),
        crate::cmd_sel::Target::Other(_) => None,
    };
    // ad 의 익명 m: e_() = 대상 이름
    // ---- iscmd ---- 1.12 @s = 감싼 보낸이의 f() (대상 엔티티)
    let lines = crate::cmd_sel12::with_self(Some(t), || crate::cmd::with_sender(&tname, || crate::cmd::run_at_owner(srv, inner_me, me, &cmdline, inner_src, inner_owner)));
    // 안쪽 명령의 stats 는 그 엔티티가 이미 적었다 (정품 execute 의 sender = 엔티티).
    // 바깥(커맨드 블록 등)이 같은 값을 또 적지 않게 지운다.
    srv.stat_query = None;
    srv.stat_counts = [0; 3];
    srv.stat_set = [false; 3];
    srv.stat_success = None;
    if crate::cmd::failed(&lines) {
        // 정품 commands.execute.allInvocationsFailed = "All invocations failed: '%s'"
        // 정품 ad.java:103-110: allInvocationsFailed 를 던지지만 바로 catch(Throwable) 가 받아
        // commands.execute.failed [명령, 대상 이름] 으로 다시 던진다 — 보이는 것은 failed 쪽.
        return vec![crate::cmd_tr::err("commands.execute.failed", &[crate::cmd_tr::s(&cmdline), crate::cmd_tr::s(&tname)])];
    }
    // ---- onecmd ---- 안쪽 명령의 보낸이는 ad 의 익명 m: e_() = 대상 이름, u_() = commandBlockOutput, a(eu) = 바깥 보낸이에게.
    // 그래서 bd.a 의 op 알림은 "[대상: …]" 이고(바깥이 콘솔이어도 "Server" 가 아님), 바깥 보낸이는 flag 0 줄만
    // sendCommandFeedback 일 때 직접 받는다 (정품 대조 tools/onecmd c: "[Bob: Block placed]" + "Block placed")
    let name = cmdline.split_whitespace().next().unwrap_or("").trim_start_matches('/').to_ascii_lowercase();
    let mut out = Vec::new();
    for l in lines {
        let (flag, json) = match crate::cmd_tr::parse(&l) {
            crate::cmd_tr::Line::Notify { flag, json } => (flag, json.to_string()),
            _ => {
                out.push(l);
                continue;
            }
        };
        let cbo = srv.level.rule_bool("commandBlockOutput");
        crate::cmd::notify_ops_send(srv, None, &tname, &name, &l, cbo);
        if flag & 1 != 1 && srv.level.rule_bool("sendCommandFeedback") {
            out.push(crate::cmd_tr::direct(serde_json::from_str(&json).unwrap_or(serde_json::Value::Null)));
        }
    }
    out
}

/// NBT 부분 일치 (정품 dy.a(dn, dn, true))
pub fn nbt_matches(want: &Compound, have: &Compound) -> bool {
    for (k, v) in want.0.iter() {
        let Some(h) = have.get(k) else { return false };
        if !match (v, h) {
            (Tag::Compound(a), Tag::Compound(b)) => nbt_matches(a, b),
            (Tag::List(ak, a), Tag::List(bk, b)) => {
                if a.len() > b.len() {
                    false
                } else if ak != bk {
                    false
                } else {
                    a.iter().zip(b.iter()).all(|(x, y)| match (x, y) {
                        (Tag::Compound(x), Tag::Compound(y)) => nbt_matches(x, y),
                        _ => x == y,
                    })
                }
            }
            (a, b) => a == b,
        } {
            return false;
        }
    }
    true
}

/// i.a(pk) entityToNBT — 대상의 저장 NBT
pub fn entity_nbt(srv: &Server, t: crate::cmd_sel::Target) -> Compound {
    match t {
        crate::cmd_sel::Target::Player(i) => srv.players[i].save_nbt(srv.world.dim),
        crate::cmd_sel::Target::Mob(i) => crate::mob::store::write(&srv.mobs.list[i]),
        crate::cmd_sel::Target::Other(e) => crate::ride::node(srv, e).unwrap_or_default(),
    }
}

/// bq CommandTestFor
fn testfor(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.is_empty() {
        return vec![tr::usage("commands.testfor.usage")];
    }
    let Ok(t) = crate::cmd_sel::one_entity(srv, me, src, a[0]) else {
        return vec![tr::entity_err(a[0])];
    };
    let name = t.name(srv);
    if a.len() >= 2 {
        let want = match crate::snbt::parse(&a[1..].join(" ")) {
            Ok(c) => c,
            Err(e) => return vec![tr::err("commands.testfor.tagError", &[tr::s(e)])],
        };
        let have = entity_nbt(srv, t);
        if !nbt_matches(&want, &have) {
            return vec![tr::err("commands.testfor.failure", &[tr::s(&name)])];
        }
    }
    vec![tr::ok("commands.testfor.success", &[tr::s(&name)])]
}

/// bp CommandTestForBlock
fn testforblock(srv: &mut Server, _me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.len() < 4 {
        return vec![tr::usage("commands.testforblock.usage")];
    }
    // 정품 bp.java: ☃.a(n.a.b, 0)
    crate::cmd::set_count(srv, 0, 0);
    let base = crate::cmd::block_base(src);
    let (x, y, z) = match tr::block_pos(base, a, 0, false) {
        Ok(p) => p,
        Err(e) => return vec![e],
    };
    // afh.b(String): 이름, 아니면 숫자 (cb commands.setblock.notFound)
    let Some((bid, _)) = crate::cmd_build::block_or_id(a[3]) else {
        return vec![tr::err("commands.setblock.notFound", &[tr::s(a[3])])];
    };
    let want_meta = match a.get(4) {
        Some(v) => match tr::int_in(v, -1, 15) {
            Ok(n) => n,
            Err(e) => return vec![e],
        },
        None => -1,
    };
    if !(0..256).contains(&y) || !srv.world.is_loaded(x >> 4, z >> 4) {
        return vec![tr::err("commands.testforblock.outOfWorld", &[])];
    }
    // afh.z() hasTileEntity 일 때만 태그를 읽는다
    let mut want = None;
    if a.len() >= 6 && crate::tile::has_tile_block(bid) {
        match crate::snbt::parse(&a[5..].join(" ")) {
            Ok(c) => want = Some(c),
            Err(e) => return vec![tr::err("commands.setblock.tagError", &[tr::s(e)])],
        }
    }
    let state = srv.world.get(x, y, z);
    if state >> 4 != bid {
        return vec![tr::err("commands.testforblock.failed.tile", &[tr::s(x), tr::s(y), tr::s(z), tr::s(crate::block_names::name(state >> 4)), tr::s(crate::block_names::name(bid))])];
    }
    if want_meta > -1 && (state & 15) as i32 != want_meta {
        return vec![tr::err("commands.testforblock.failed.data", &[tr::s(x), tr::s(y), tr::s(z), tr::s(state & 15), tr::s(want_meta)])];
    }
    if let Some(want) = want {
        let Some(have) = crate::tile::get_nbt(srv, x, y, z) else {
            return vec![tr::err("commands.testforblock.failed.tileEntity", &[tr::s(x), tr::s(y), tr::s(z)])];
        };
        if !nbt_matches(&want, &have) {
            return vec![tr::err("commands.testforblock.failed.nbt", &[tr::s(x), tr::s(y), tr::s(z)])];
        }
    }
    crate::cmd::set_count(srv, 0, 1);
    vec![tr::ok("commands.testforblock.success", &[tr::s(x), tr::s(y), tr::s(z)])]
}

/// aq CommandMessageRaw
fn tellraw(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.len() < 2 {
        return vec![tr::usage("commands.tellraw.usage")];
    }
    let t = match crate::cmd_sel::one_player(srv, me, src, a[0]) {
        Ok(t) => t,
        Err(e) => return vec![e],
    };
    let json = a[1..].join(" ");
    // eu.a.a (Gson lenient — `{text:"a",color:red}` 도 읽는다): 실패면 cc commands.tellraw.jsonException [근본 원인 메시지] — 메시지 글은 우리 것 (미확인)
    let v = match parsed_component(&json) {
        Ok(v) => v,
        Err(e) => return vec![e],
    };
    // ---- onecmd ---- ev.a(m, eu, pk): score 의 선택자 이름·"*"·selector 성분을 푼다 (하나가 아니면 ca entity.notFound)
    let v = match process_component(srv, me, src, &v, Some(t)) {
        Ok(v) => v,
        Err(e) => return vec![e],
    };
    let mut o = Out::id(0x02);
    // ---- iscmd2 ---- tellraw: addChatMessage → 위치 1 (정품 1.8.9·1.12.2)
    o.string(&vanilla_json(&v)).i8(1);
    srv.players[t].conn.send(o);
    vec![]
}

/// eu.a.a(String) → 성분을 serde 모양으로. JsonParseException 이면 commands.tellraw.jsonException.
/// 빈 글(Gson null)은 빈 글자 성분 (정품은 null 성분 → 미확인)
fn parsed_component(json: &str) -> Result<serde_json::Value, String> {
    match crate::gson::eu_parse(json) {
        Ok(Some(c)) => Ok(c.to_j().to_serde()),
        Ok(None) => Ok(serde_json::json!({ "text": "" })),
        Err(e) => Err(tr::err("commands.tellraw.jsonException", &[tr::s(e)])),
    }
}

/// 풀린 성분 → eu.a.a(eu) 정식 JSON (Gson 직렬화 순서·이스케이프). 다시 못 읽으면 serde 글 그대로
fn vanilla_json(v: &serde_json::Value) -> String {
    match crate::gson::comp_from_serde(v) {
        Ok(Some(c)) => c.to_json(),
        _ => v.to_string(),
    }
}

/// ---- onecmd ---- ev.a(m, eu, pk) ChatComponentProcessor. eu 직렬화 모양(문자열·배열도 성분)으로 받아 성분 객체로 돌려준다.
/// - score: 이름이 선택자면 하나만(아니면 ca), 그 엔티티 e_() 로 / "*" 이고 받는 엔티티가 있으면 그 e_() — 값은 직렬화 때 ex.e() 가
///   점수판에서 다시 읽는 몫이라 여기서 바로 채운다 (점수 없으면 "")
/// - selector: o.b(m, String) 의 f_() 들을 i.a(List) 로 (", " · 마지막 앞 " and "), 없으면 빈 글자
/// - translate: with 의 성분 인자를 풀고, extra 도 차례로
pub(crate) fn process_component(srv: &Server, me: Option<usize>, src: (f64, f64, f64), v: &serde_json::Value, ent: Option<usize>) -> Result<serde_json::Value, String> {
    use serde_json::{json, Value};
    let obj = match v {
        Value::String(s) => return Ok(json!({ "text": s })),
        Value::Array(a) if !a.is_empty() => {
            let mut first = process_component(srv, me, src, &a[0], ent)?;
            let mut extra: Vec<Value> = first.get("extra").and_then(|e| e.as_array()).cloned().unwrap_or_default();
            for x in &a[1..] {
                extra.push(process_component(srv, me, src, x, ent)?);
            }
            if !extra.is_empty() {
                first["extra"] = Value::Array(extra);
            }
            return Ok(first);
        }
        Value::Object(o) => o.clone(),
        _ => return Ok(json!({ "text": "" })),
    };
    let mut out = obj.clone();
    if let Some(sc) = obj.get("score").and_then(|x| x.as_object()) {
        let mut name = sc.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let objective = sc.get("objective").and_then(|x| x.as_str()).unwrap_or("").to_string();
        if let Ok(Some(sel)) = crate::cmd_sel::parse(&name) {
            let list = crate::cmd_sel::select(srv, me, src, &sel);
            if list.len() != 1 {
                return Err(tr::err("commands.generic.entity.notFound", &[]));
            }
            name = list[0].name(srv);
        }
        if name == "*" {
            if let Some(i) = ent {
                name = srv.players[i].name.clone();
            }
        }
        let value = match sc.get("value").and_then(|x| x.as_str()) {
            Some(v) if !v.is_empty() => v.to_string(),
            _ => srv.scoreboard.score(&name, &objective).filter(|_| srv.scoreboard.objective(&objective).is_some()).map(|s| s.value.to_string()).unwrap_or_default(),
        };
        out.insert("score".into(), json!({ "name": name, "objective": objective, "value": value }));
    } else if let Some(text) = obj.get("selector").and_then(|x| x.as_str()) {
        out.remove("selector");
        let list = match crate::cmd_sel::parse(text) {
            Ok(Some(sel)) => crate::cmd_sel::select(srv, me, src, &sel),
            _ => Vec::new(),
        };
        // o.b: 없으면 null → new fa("")
        let mut parts: Vec<Value> = Vec::new();
        for (k, t) in list.iter().enumerate() {
            if k > 0 {
                parts.push(json!({ "text": if k == list.len() - 1 { " and " } else { ", " } }));
            }
            parts.push(tr::target_display(srv, *t));
        }
        out.insert("text".into(), json!(""));
        if !parts.is_empty() {
            // i.a(List) 의 fa("") 에 붙은 형제들 → 이 성분의 extra 앞쪽
            let mut extra = parts;
            if let Some(Value::Array(old)) = out.remove("extra") {
                let wrapped = json!({ "text": "", "extra": extra });
                extra = vec![wrapped];
                extra.extend(old);
            }
            out.insert("extra".into(), Value::Array(extra));
        }
    } else if obj.contains_key("translate") {
        if let Some(Value::Array(w)) = obj.get("with") {
            let mut nw = Vec::new();
            for x in w {
                // fb 의 인자는 eu 면 풀고 (Gson 이 문자열도 성분으로 읽는다)
                nw.push(process_component(srv, me, src, x, ent)?);
            }
            out.insert("with".into(), Value::Array(nw));
        }
    }
    if let Some(Value::Array(ex)) = obj.get("extra") {
        if !obj.contains_key("selector") {
            let mut ne = Vec::new();
            for x in ex {
                ne.push(process_component(srv, me, src, x, ent)?);
            }
            out.insert("extra".into(), Value::Array(ne));
        }
    }
    Ok(Value::Object(out))
}

/// bs CommandTitle
fn title(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.len() < 2 {
        return vec![tr::usage("commands.title.usage")];
    }
    if a.len() < 3 {
        // ---- isrv12c ---- 1.12 ea: actionbar 도 usage.title
        if a[1] == "title" || a[1] == "subtitle" || (a[1] == "actionbar" && srv.props.ver >= crate::ver::SrvVer::V1_12_2) {
            return vec![tr::usage("commands.title.usage.title")];
        }
        if a[1] == "times" {
            return vec![tr::usage("commands.title.usage.times")];
        }
    }
    let t = match crate::cmd_sel::one_player(srv, me, src, a[0]) {
        Ok(t) => t,
        Err(e) => return vec![e],
    };
    // hv.a.a(String): 이름 대소문자 무시, 모르는 것은 TITLE
    let v12 = srv.props.ver >= crate::ver::SrvVer::V1_12_2;
    let action = match a[1].to_ascii_lowercase().as_str() {
        "subtitle" => 1,
        // ---- isrv12c ---- 1.12 kp.a ACTIONBAR (1.8.9 에 없음 → 아래에서 1.12 본문으로 바로)
        "actionbar" if v12 => 5,
        "times" => 2,
        "clear" => 3,
        "reset" => 4,
        _ => 0,
    };
    let mut o = Out::id(0x45);
    o.varint(action);
    if action == 3 || action == 4 {
        if a.len() != 2 {
            return vec![tr::usage("commands.title.usage")];
        }
    } else if action == 2 {
        if a.len() != 5 {
            return vec![tr::usage("commands.title.usage")];
        }
        let mut v = [0; 3];
        for k in 0..3 {
            v[k] = match tr::int_in(a[2 + k], i32::MIN, i32::MAX) {
                Ok(n) => n,
                Err(e) => return vec![e],
            };
        }
        o.i32(v[0]).i32(v[1]).i32(v[2]);
    } else {
        if a.len() < 3 {
            return vec![tr::usage("commands.title.usage")];
        }
        let json = a[2..].join(" ");
        // bs: eu.a.a (Gson lenient) → ev.a(m, 성분, 받는 사람) → S45
        let v = match parsed_component(&json) {
            Ok(v) => v,
            Err(e) => return vec![e],
        };
        let v = match process_component(srv, me, src, &v, Some(t)) {
            Ok(v) => v,
            Err(e) => return vec![e],
        };
        if action == 5 {
            // kp 1.12 번호 2 = ACTIONBAR (와이어 0x45 → 0x48 번호 바꾸기를 거치지 않게 raw12)
            let mut o = Out::id(0x48);
            o.varint(2).string(&vanilla_json(&v));
            srv.players[t].conn.send(crate::v1122::wire::raw12(o));
            return vec![tr::ok("commands.title.success", &[])];
        }
        o.string(&vanilla_json(&v));
    }
    srv.players[t].conn.send(o);
    vec![tr::ok("commands.title.success", &[])]
}

/// au CommandParticle
fn particle(srv: &mut Server, _me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.len() < 8 {
        return vec![tr::usage("commands.particle.usage")];
    }
    let raw = a[0];
    let mut found: Option<(i32, bool)> = None;
    for (id, name, far) in PARTICLES {
        if name.ends_with('_') {
            if raw.starts_with(name) {
                found = Some((*id, *far));
                break;
            }
        } else if raw == *name {
            found = Some((*id, *far));
            break;
        }
    }
    let Some((id, far)) = found else { return vec![tr::err("commands.particle.notFound", &[tr::s(raw)])] };
    // (float) b(기준, s, true) — 다시 double
    let mut v = [0f64; 7];
    let base = [src.0, src.1, src.2];
    for k in 0..3 {
        v[k] = match tr::coord_b(base[k], a[1 + k], 0, 0, true) {
            Ok(d) => d as f32 as f64,
            Err(e) => return vec![e],
        };
    }
    for k in 3..7 {
        v[k] = match tr::dbl(a[1 + k]) {
            Ok(d) => d as f32 as f64,
            Err(e) => return vec![e],
        };
    }
    let [x, y, z, ox, oy, oz, speed] = v;
    let count = match a.get(8) {
        Some(s) => match tr::int_in(s, 0, i32::MAX) {
            Ok(n) => n,
            Err(e) => return vec![e],
        },
        None => 0,
    };
    let force = a.get(9).is_some_and(|s| *s == "force");
    // cy.d() 자료 수: iconcrack 2 · blockcrack/blockdust 1. 이름을 "_" 로 셋까지 나눠 차례로 (모자라면 0)
    let n = match id {
        36 => 2,
        37 | 38 => 1,
        _ => 0,
    };
    let mut data = vec![0i32; n];
    if n > 0 {
        let parts: Vec<&str> = raw.splitn(3, '_').collect();
        for (k, p) in parts.iter().enumerate().skip(1) {
            let Ok(v) = p.parse::<i32>() else { return vec![tr::err("commands.particle.notFound", &[tr::s(raw)])] };
            // 자료 칸보다 많으면 정품은 ArrayIndexOutOfBounds → j.a 의 commands.generic.exception
            if k - 1 >= n {
                return vec![tr::err("commands.generic.exception", &[])];
            }
            data[k - 1] = v;
        }
    }
    let mut o = Out::id(0x2A);
    o.i32(id).bool(far || force);
    o.f32(x as f32).f32(y as f32).f32(z as f32);
    o.f32(ox as f32).f32(oy as f32).f32(oz as f32).f32(speed as f32);
    o.i32(count);
    for d in data {
        o.varint(d);
    }
    let range = if far || force { 65536.0 } else { 256.0 };
    for p in &srv.players {
        if !p.joined {
            continue;
        }
        let (dx, dy, dz) = (p.x - x, p.y - y, p.z - z);
        if dx * dx + dy * dy + dz * dz <= range {
            p.conn.send_raw(o.0.clone());
        }
    }
    vec![tr::ok("commands.particle.success", &[tr::s(raw), tr::s(count.max(1))])]
}

/// av CommandPlaySound
fn playsound(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.len() < 2 {
        return vec![tr::usage("commands.playsound.usage")];
    }
    let sound = a[0];
    let t = match crate::cmd_sel::one_player(srv, me, src, a[1]) {
        Ok(t) => t,
        Err(e) => return vec![e],
    };
    let (mut x, mut y, mut z) = src;
    let mut volume = 1.0;
    let mut pitch = 1.0;
    let mut min_volume = 0.0;
    macro_rules! get {
        ($e:expr) => {
            match $e {
                Ok(v) => v,
                Err(e) => return vec![e],
            }
        };
    }
    if a.len() > 2 {
        x = get!(tr::coord_b(x, a[2], 0, 0, true));
    }
    if a.len() > 3 {
        y = get!(tr::coord_b(y, a[3], 0, 0, false));
    }
    if a.len() > 4 {
        z = get!(tr::coord_b(z, a[4], 0, 0, true));
    }
    if a.len() > 5 {
        volume = get!(tr::dbl_in(a[5], 0.0, f32::MAX as f64));
    }
    if a.len() > 6 {
        pitch = get!(tr::dbl_in(a[6], 0.0, 2.0));
    }
    if a.len() > 7 {
        min_volume = get!(tr::dbl_in(a[7], 0.0, 1.0));
    }
    let p = &srv.players[t];
    let (dx, dy, dz) = (x - p.x, y - p.y, z - p.z);
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    let reach = if volume > 1.0 { volume * 16.0 } else { 16.0 };
    if dist > reach {
        if min_volume <= 0.0 {
            return vec![tr::err("commands.playsound.playerTooFar", &[tr::s(&p.name)])];
        }
        if dist > 0.0 {
            x = p.x + dx / dist * 2.0;
            y = p.y + dy / dist * 2.0;
            z = p.z + dz / dist * 2.0;
        }
        volume = min_volume;
    }
    let mut o = Out::id(0x29);
    o.string(sound).i32((x * 8.0) as i32).i32((y * 8.0) as i32).i32((z * 8.0) as i32).f32(volume as f32);
    o.u8(((pitch * 63.0) as i32).clamp(0, 255) as u8);
    srv.players[t].conn.send(o);
    vec![tr::ok("commands.playsound.success", &[tr::s(sound), tr::s(&srv.players[t].name)])]
}

fn spreadplayers(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.len() < 6 {
        return vec![tr::usage("commands.spreadplayers.usage")];
    }
    macro_rules! get {
        ($e:expr) => {
            match $e {
                Ok(v) => v,
                Err(e) => return vec![e],
            }
        };
    }
    // bj: b(보낸 사람 블록 x/z, s, true), a(s, 0.0), a(s, 퍼짐 + 1), d(s)
    let cx = get!(tr::coord_b(src.0.floor(), a[0], 0, 0, true));
    let cz = get!(tr::coord_b(src.2.floor(), a[1], 0, 0, true));
    let spread = get!(tr::dbl_in(a[2], 0.0, f64::MAX));
    let max_range = get!(tr::dbl_in(a[3], spread + 1.0, f64::MAX));
    let respect = match a[4] {
        "true" | "1" => true,
        "false" | "0" => false,
        other => return vec![tr::err("commands.generic.boolean.invalid", &[tr::s(other)])],
    };
    let mut targets: Vec<crate::cmd_sel::Target> = Vec::new();
    for tok in &a[5..] {
        if crate::cmd_sel::is_selector(tok) {
            match crate::cmd_sel::parse(tok) {
                Ok(Some(sel)) => {
                    let v = crate::cmd_sel::select(srv, me, src, &sel);
                    if v.is_empty() {
                        return vec![tr::entity_not_found()];
                    }
                    targets.extend(v);
                }
                _ => {}
            }
        } else if let Some(i) = srv.players.iter().position(|p| p.joined && p.name.eq_ignore_ascii_case(tok)) {
            // MinecraftServer.ap().a(이름) — 이름만 (UUID 로 읽지 않는다), 없으면 cd()
            targets.push(crate::cmd_sel::Target::Player(i));
        } else {
            return vec![tr::player_not_found()];
        }
    }
    // 정품 bj.java: ☃.a(n.a.c, ☃xxxxxxx.size()) — 비었는지 보기 전에 적는다
    crate::cmd::set_count(srv, 1, targets.len() as i32);
    if targets.is_empty() {
        return vec![tr::entity_not_found()];
    }
    let kind = if respect { "teams" } else { "players" };
    // m.a(new fb("commands.spreadplayers.spreading.…", 수, 최대, x, z, 퍼짐)) — 보낸 사람에게만
    let mut out = vec![tr::direct(tr::tr(&format!("commands.spreadplayers.spreading.{kind}"), &[tr::s(targets.len()), tr::s(jdouble(max_range)), tr::s(jdouble(cx)), tr::s(jdouble(cz)), tr::s(jdouble(spread))]))];
    // 팀 묶음 (정품 bj.b: 팀이 없는 엔티티는 각자 null 팀 = 따로)
    let mut groups: Vec<Vec<usize>> = Vec::new();
    if respect {
        let mut keys: Vec<Option<String>> = Vec::new();
        for (k, t) in targets.iter().enumerate() {
            let team = match t {
                crate::cmd_sel::Target::Player(i) => srv.scoreboard.team_of(&srv.players[*i].name).map(|s| s.to_string()),
                crate::cmd_sel::Target::Mob(_) | crate::cmd_sel::Target::Other(_) => None,
            };
            match keys.iter().position(|x| *x == team) {
                Some(g) => groups[g].push(k),
                None => {
                    keys.push(team);
                    groups.push(vec![k]);
                }
            }
        }
    } else {
        groups = (0..targets.len()).map(|i| vec![i]).collect();
    }
    let n = groups.len();
    let (x0, z0, x1, z1) = (cx - max_range, cz - max_range, cx + max_range, cz + max_range);
    let mut pts: Vec<(f64, f64)> = (0..n).map(|_| (rand_in(srv, x0, x1), rand_in(srv, z0, z1))).collect();
    let mut iterations = 0usize;
    let mut min_dist = f64::MAX;
    let mut moved = true;
    while moved && iterations < 10000 {
        moved = false;
        min_dist = f64::MAX;
        for i in 0..n {
            let (mut ax, mut az) = (0.0, 0.0);
            let mut cnt = 0;
            for j in 0..n {
                if i == j {
                    continue;
                }
                let dx = pts[j].0 - pts[i].0;
                let dz = pts[j].1 - pts[i].1;
                let d = (dx * dx + dz * dz).sqrt();
                min_dist = min_dist.min(d);
                if d < spread {
                    cnt += 1;
                    ax += dx;
                    az += dz;
                }
            }
            if cnt > 0 {
                ax /= cnt as f64;
                az /= cnt as f64;
                let l = (ax * ax + az * az).sqrt();
                if l > 0.0 {
                    pts[i].0 += ax / l;
                    pts[i].1 += az / l;
                } else {
                    pts[i] = (rand_in(srv, x0, x1), rand_in(srv, z0, z1));
                }
                moved = true;
            }
            // 경계를 넘으면 자른다 (정품 bj$a.a(d0,d1,d2,d3) 는 다시 뽑지 않고 clamp)
            let (nx, nz) = (pts[i].0.clamp(x0, x1), pts[i].1.clamp(z0, z1));
            if nx != pts[i].0 || nz != pts[i].1 {
                pts[i] = (nx, nz);
                moved = true;
            }
        }
        if !moved {
            for i in 0..n {
                if !ground_ok(srv, pts[i].0, pts[i].1) {
                    pts[i] = (rand_in(srv, x0, x1), rand_in(srv, z0, z1));
                    moved = true;
                }
            }
        }
        iterations += 1;
    }
    if iterations >= 10000 {
        out.push(tr::err(&format!("commands.spreadplayers.failure.{kind}"), &[tr::s(n), tr::s(jdouble(cx)), tr::s(jdouble(cz)), tr::s(format!("{min_dist:.2}"))]));
        return out;
    }
    // 텔레포트 + 평균 거리
    let mut total = 0.0;
    for (g, members) in groups.iter().enumerate() {
        let (px, pz) = pts[g];
        let y = column_top(srv, px, pz);
        for &k in members {
            match targets[k] {
                crate::cmd_sel::Target::Player(i) => srv.teleport(i, Some((px.floor() + 0.5, y as f64, pz.floor() + 0.5, srv.players[i].yaw, srv.players[i].pitch))),
                crate::cmd_sel::Target::Mob(i) => {
                    let m = &mut srv.mobs.list[i];
                    let (yaw, pitch) = (m.yaw, m.pitch);
                    m.place(px.floor() + 0.5, y as f64, pz.floor() + 0.5, yaw, pitch);
                }
                // spreadplayers 는 pr.class — 그 밖 엔티티는 고르지 않는다 (선택자에서 걸러짐)
                crate::cmd_sel::Target::Other(_) => {}
            }
        }
        let mut nearest = f64::MAX;
        for j in 0..n {
            if j != g {
                let dx = pts[j].0 - pts[g].0;
                let dz = pts[j].1 - pts[g].1;
                nearest = nearest.min((dx * dx + dz * dz).sqrt());
            }
        }
        if nearest != f64::MAX {
            total += nearest;
        }
    }
    out.push(tr::ok(&format!("commands.spreadplayers.success.{kind}"), &[tr::s(n), tr::s(jdouble(cx)), tr::s(jdouble(cz))]));
    if n > 1 {
        out.push(tr::direct(tr::tr(&format!("commands.spreadplayers.info.{kind}"), &[tr::s(format!("{:.2}", total / n as f64)), tr::s(iterations)])));
    }
    out
}

/// ns.a(random, min, max) = min + random * (max - min)
fn rand_in(srv: &mut Server, min: f64, max: f64) -> f64 {
    min + srv.randf() as f64 * (max - min)
}

/// bj$a.a(adm): y=256 에서 내려가며 처음 만나는 비공기 블록의 y+1 (없으면 257)
fn column_top(srv: &Server, x: f64, z: f64) -> i32 {
    let (bx, bz) = (x.floor() as i32, z.floor() as i32);
    let mut y = 256;
    while y > 0 {
        y -= 1;
        if srv.world.get(bx, y, bz) >> 4 != 0 {
            return y + 1;
        }
    }
    257
}

/// bj$a.b(adm): 그 자리 블록이 액체도 불도 아니고 공기가 아님
fn ground_ok(srv: &Server, x: f64, z: f64) -> bool {
    let (bx, bz) = (x.floor() as i32, z.floor() as i32);
    let mut y = 256;
    while y > 0 {
        y -= 1;
        let id = srv.world.get(bx, y, bz) >> 4;
        if id != 0 {
            let row = crate::block::row(id);
            return !row.liquid && id != 51;
        }
    }
    false
}

/// Java Double.toString 과 같은 꼴 (정수면 ".0")
fn jdouble(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e7 {
        format!("{v:.1}")
    } else {
        format!("{v}")
    }
}

/// s CommandBlockData
fn blockdata(srv: &mut Server, _me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.len() < 4 {
        return vec![tr::usage("commands.blockdata.usage")];
    }
    // 정품 s.java: ☃.a(n.a.b, 0)
    crate::cmd::set_count(srv, 0, 0);
    let base = crate::cmd::block_base(src);
    let (x, y, z) = match tr::block_pos(base, a, 0, false) {
        Ok(p) => p,
        Err(e) => return vec![e],
    };
    if !(0..256).contains(&y) || !srv.world.is_loaded(x >> 4, z >> 4) {
        return vec![tr::err("commands.blockdata.outOfWorld", &[])];
    }
    let Some(mut have) = crate::tile::get_nbt(srv, x, y, z) else {
        return vec![tr::err("commands.blockdata.notValid", &[])];
    };
    let want = match crate::snbt::parse(&a[3..].join(" ")) {
        Ok(c) => c,
        Err(e) => return vec![tr::err("commands.blockdata.tagError", &[tr::s(e)])],
    };
    let before = have.clone();
    for (k, v) in want.0 {
        have.set(&k, v);
    }
    have.set("x", Tag::Int(x));
    have.set("y", Tag::Int(y));
    have.set("z", Tag::Int(z));
    if have == before {
        return vec![tr::err("commands.blockdata.failed", &[tr::s(crate::snbt::write(&have))])];
    }
    let text = crate::snbt::write(&have);
    crate::tile::put_nbt(srv, x, y, z, have);
    crate::tile::send_update(srv, x, y, z);
    crate::cmd::set_count(srv, 0, 1);
    vec![tr::ok("commands.blockdata.success", &[tr::s(text)])]
}

/// ac CommandEntityData
fn entitydata(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.len() < 2 {
        return vec![tr::usage("commands.entitydata.usage")];
    }
    let Ok(t) = crate::cmd_sel::one_entity(srv, me, src, a[0]) else {
        return vec![tr::entity_err(a[0])];
    };
    let mi = match t {
        crate::cmd_sel::Target::Mob(mi) => mi,
        // wn 이면 noPlayers [f_()]
        crate::cmd_sel::Target::Player(_) => return vec![tr::err("commands.entitydata.noPlayers", &[tr::target_display(srv, t)])],
        // 미확인: 수레·보트 등은 isrv 가 NBT 를 그 자리에서 다시 읽지 못한다 — 바뀌지 않은 것으로 답한다
        crate::cmd_sel::Target::Other(e) => {
            // ---- onecmd ---- 거치대는 합쳐서 다시 읽는다 (um 의 pk.f). 수레·보트 등은 isrv 가 그 자리에서 다시 읽지 못한다 — 바뀌지 않은 것으로 답한다 (미확인)
            if srv.dims.here.stands.iter().any(|s| s.eid == e) {
                let want = match crate::snbt::parse(&a[1..].join(" ")) {
                    Ok(c) => c,
                    Err(er) => return vec![tr::err("commands.entitydata.tagError", &[tr::s(er)])],
                };
                return match crate::armorstand::entitydata(srv, e, &want) {
                    Ok(have) => vec![tr::ok("commands.entitydata.success", &[tr::s(crate::snbt::write(&have))])],
                    Err(have) => vec![tr::err("commands.entitydata.failed", &[tr::s(crate::snbt::write(&have))])],
                };
            }
            let have = crate::ride::node(srv, e).unwrap_or_default();
            return vec![tr::err("commands.entitydata.failed", &[tr::s(crate::snbt::write(&have))])];
        }
    };
    let want = match crate::snbt::parse(&a[1..].join(" ")) {
        Ok(c) => c,
        Err(e) => return vec![tr::err("commands.entitydata.tagError", &[tr::s(e)])],
    };
    let mut have = crate::mob::store::write(&srv.mobs.list[mi]);
    // ---- onecmd ---- ac: pk.e(dn) 라 "id" 는 없다
    have.remove("id");
    let before = have.clone();
    for (k, v) in want.0 {
        if k == "UUIDMost" || k == "UUIDLeast" {
            continue;
        }
        have.set(&k, v);
    }
    if have == before {
        return vec![tr::err("commands.entitydata.failed", &[tr::s(crate::snbt::write(&have))])];
    }
    // 정품 pk.f(dn) = readEntityFromNBT: 아는 칸만 그 자리에서 다시 읽는다.
    // AI 작업·대상·길·추적 같은 비NBT 상태는 그대로다 (정품도 readFromNBT 만 부른다).
    crate::mob::store::read_into(&mut srv.mobs.list[mi], &have);
    srv.mobs.list[mi].meta_dirty = true;
    vec![tr::ok("commands.entitydata.success", &[tr::s(crate::snbt::write(&have))])]
}

#[cfg(test)]
mod tr_tests {
    /// bs: hv.a 순서 TITLE 0 · SUBTITLE 1 · TIMES 2 · CLEAR 3 · RESET 4 (S45 동작 varint), 모르는 이름은 TITLE.
    /// bp: failed.tile 인자는 afh.f() 영어 이름, 데이터 자리는 a(s, -1, 15) 라 태그를 바로 못 쓴다
    #[test]
    fn title_actions_and_testforblock_keys() {
        let mut srv = crate::server::test_server("runtr", 2);
        let (conn, rx) = crate::conn::Conn::test();
        let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
        p.joined = true;
        srv.players.push(p);
        let acts = |rx: &std::sync::mpsc::Receiver<crate::conn::Msg>| -> Vec<u8> {
            rx.try_iter().filter_map(|m| if let crate::conn::Msg::Packet(b) = m { (b[0] == 0x45).then(|| b[1]) } else { None }).collect()
        };
        let _ = acts(&rx);
        for (line, want) in [("title a times 1 2 3", 2u8), ("title a clear", 3), ("title a reset", 4), ("title a TiTlE {\"text\":\"x\"}", 0), ("title a whatever {\"text\":\"x\"}", 0), ("title a subtitle {\"text\":\"x\"}", 1)] {
            let out = crate::cmd::run_at_perm(&mut srv, None, None, line, (0.5, 4.0, 0.5));
            assert!(out[0].contains("commands.title.success"), "{line} {out:?}");
            assert_eq!(acts(&rx), vec![want], "{line}");
        }
        let out = crate::cmd::run_at_perm(&mut srv, None, None, "title a times 1 2", (0.5, 4.0, 0.5));
        assert!(out[0].contains("commands.title.usage"), "{out:?}");
        crate::tick::set_block_quiet(&mut srv, 0, 4, 0, 1 << 4);
        let out = crate::cmd::run_at_perm(&mut srv, None, None, "testforblock 0 4 0 dirt", (0.5, 4.0, 0.5));
        assert!(out[0].contains(r#""commands.testforblock.failed.tile","with":["0","4","0","Stone","Dirt"]"#), "{out:?}");
        let out = crate::cmd::run_at_perm(&mut srv, None, None, "testforblock 0 4 0 stone {}", (0.5, 4.0, 0.5));
        assert!(out[0].contains("commands.generic.num.invalid"), "{out:?}");
        let out = crate::cmd::run_at_perm(&mut srv, None, None, "particle nosuch 0 0 0 0 0 0 0", (0.5, 4.0, 0.5));
        assert!(out[0].contains(r#""commands.particle.notFound","with":["nosuch"]"#), "{out:?}");
    }
}
