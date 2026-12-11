//! 명령 결과를 정품처럼 번역 키(ChatComponentTranslation, 난독 `fb`)로 보내기.
//!
//! 명령 함수들은 예전부터 `Vec<String>` 을 돌려준다. 그 줄 안에 표식(`\u{1}`)을 붙여
//! 정품의 세 갈래를 구분한다:
//! - `N0`/`N1` + JSON: `CommandBase.a(m, k, int flag, key, args)` notifyOperators (i.java:470 → bd.a).
//!   flag&1 == 1 이면 보낸 사람 자신에게는 안 보낸다(bd.java:101). 다른 op 에게는 회색 기울임
//!   `chat.type.admin [보낸이, 성분]`.
//! - `E` + JSON: CommandException(`bz`)/WrongUsageException(`cf`) — CommandHandler(j.java:67-78)가
//!   빨강(a.m)으로 보낸 사람에게만. 실패로 친다.
//! - `D` + JSON: 명령이 `sender.a(eu)` 로 직접 보낸 것(help·list·seed 등). 보낸 사람에게만, 항상.
//!
//! 표식 없는 줄(아직 키로 안 바꾼 명령)은 예전 처리 그대로 간다.

use crate::server::Server;
use serde_json::{json, Value};

pub const TAG: char = '\u{1}';

/// 줄 하나의 갈래
pub enum Line<'a> {
    Plain(&'a str),
    Notify { flag: i32, json: &'a str },
    Err(&'a str),
    Direct(&'a str),
}

pub fn parse(l: &str) -> Line<'_> {
    let Some(r) = l.strip_prefix(TAG) else { return Line::Plain(l) };
    if let Some(j) = r.strip_prefix("N0") {
        Line::Notify { flag: 0, json: j }
    } else if let Some(j) = r.strip_prefix("N1") {
        Line::Notify { flag: 1, json: j }
    } else if let Some(j) = r.strip_prefix('E') {
        Line::Err(j)
    } else if let Some(j) = r.strip_prefix('D') {
        Line::Direct(j)
    } else {
        Line::Plain(l)
    }
}

/// `new fb(key, args)` — 인자는 문자열(정품 String.valueOf) 또는 성분
pub fn tr(key: &str, args: &[Value]) -> Value {
    if args.is_empty() {
        json!({ "translate": key })
    } else {
        json!({ "translate": key, "with": args })
    }
}

/// 정품 인자 하나: 숫자·문자열은 String.valueOf
pub fn s(v: impl ToString) -> Value {
    Value::String(v.to_string())
}

/// notifyOperators flag 0 (i.a(m, k, key, args))
pub fn ok(key: &str, args: &[Value]) -> String {
    format!("{TAG}N0{}", tr(key, args))
}

/// notifyOperators flag 1 — 보낸 사람 자신은 못 받는다 (gamemode 등)
pub fn ok1(key: &str, args: &[Value]) -> String {
    format!("{TAG}N1{}", tr(key, args))
}

/// CommandException(bz): 빨강 번역 성분 (j.java:71-73)
pub fn err(key: &str, args: &[Value]) -> String {
    let mut c = tr(key, args);
    c["color"] = json!("red");
    format!("{TAG}E{c}")
}

/// WrongUsageException(cf): `commands.generic.usage` [ `<명령 usage 키>` ] 빨강 (j.java:67-69)
pub fn usage(key: &str) -> String {
    let c = json!({ "translate": "commands.generic.usage", "with": [tr(key, &[])], "color": "red" });
    format!("{TAG}E{c}")
}

/// sender.a(eu): 성분을 그대로 보낸 사람에게
pub fn direct(c: Value) -> String {
    format!("{TAG}D{c}")
}

// ───────── 자주 쓰는 정품 예외 (i.java / o.java) ─────────

/// i.a(m, String) getPlayer 실패 (o.a 선택자 포함): commands.generic.player.notFound
pub fn player_not_found() -> String {
    err("commands.generic.player.notFound", &[])
}

/// ---- iscmd ---- 1.12.2 bi.a(server, oq, String): en("commands.generic.player.notFound", 글자) — 1.12 는 인자가 붙는다
pub fn player_not_found_named(name: &str) -> String {
    if crate::ver::current() >= crate::ver::SrvVer::V1_12_2 {
        err("commands.generic.player.notFound", &[s(name)])
    } else {
        player_not_found()
    }
}

/// i.b(m, String) getEntity 실패: commands.generic.entity.notFound
pub fn entity_not_found() -> String {
    err("commands.generic.entity.notFound", &[])
}

/// i.a(String) parseInt: commands.generic.num.invalid [s]
pub fn num_invalid(v: &str) -> String {
    err("commands.generic.num.invalid", &[s(v)])
}

/// i.a(String,int min): commands.generic.num.tooSmall [n, min]
pub fn too_small(n: impl ToString, min: impl ToString) -> String {
    err("commands.generic.num.tooSmall", &[s(n), s(min)])
}

/// i.a(String,int,int max): commands.generic.num.tooBig [n, max]
pub fn too_big(n: impl ToString, max: impl ToString) -> String {
    err("commands.generic.num.tooBig", &[s(n), s(max)])
}

/// 정품 i.a(String, int min, int max) parseInt: 숫자가 아니면 invalid, 범위 밖이면 tooSmall/tooBig
pub fn int_in(v: &str, min: i32, max: i32) -> Result<i32, String> {
    let n: i32 = v.parse().map_err(|_| num_invalid(v))?;
    if n < min {
        return Err(too_small(n, min));
    }
    if n > max {
        return Err(too_big(n, max));
    }
    Ok(n)
}

// ───────── 이름 성분 (pk.f_() / wn.f_()) ─────────

/// pk.aQ() 의 show_entity 값: dn(HashMap) toString. 키 순서는 자바 HashMap 버킷 순서
/// (name=8, id=11, type=12 — 16칸 표) 그대로.
fn hover_nbt(uuid: &str, ty: Option<&str>, name: &str) -> String {
    let q = |v: &str| format!("\"{}\"", v.replace('"', "\\\""));
    match ty {
        Some(t) => format!("{{name:{},id:{},type:{}}}", q(name), q(uuid), q(t)),
        None => format!("{{name:{},id:{}}}", q(name), q(uuid)),
    }
}

/// wn.f_(): 팀 접두·접미(aul.a) + 이름, 클릭 = "/msg 이름 ", 호버 = 엔티티, 끼워넣기 = 이름.
/// ---- onecmd ---- 글은 aul.a(팀, 이름) = 팀 접두 + 이름 + 접미 (정품 tellraw 선택자 대조: 빨강 팀이면 "§ct§r")
pub fn player_display(srv: &Server, i: usize) -> Value {
    let p = &srv.players[i];
    let uuid = crate::level::uuid_string(p.uuid);
    json!({
        "text": srv.scoreboard.decorate(&p.name),
        "clickEvent": { "action": "suggest_command", "value": format!("/msg {} ", p.name) },
        "hoverEvent": { "action": "show_entity", "value": { "text": hover_nbt(&uuid, None, &p.name) } },
        "insertion": p.name,
    })
}

/// pk.f_(): 이름 + 호버(엔티티) + 끼워넣기(UUID 문자열)
pub fn target_display(srv: &Server, t: crate::cmd_sel::Target) -> Value {
    match t {
        crate::cmd_sel::Target::Player(i) => player_display(srv, i),
        crate::cmd_sel::Target::Mob(_) | crate::cmd_sel::Target::Other(_) => {
            let name = t.name(srv);
            let uuid = t.uuid_name(srv);
            json!({
                "text": name,
                "hoverEvent": { "action": "show_entity", "value": { "text": hover_nbt(&uuid, Some(t.type_name(srv)), &name) } },
                "insertion": uuid,
            })
        }
    }
}

/// ---- benchsys ---- 오류 줄인가 (Line::Err)
pub fn is_err(l: &str) -> bool {
    matches!(parse(l), Line::Err(_))
}

/// 로그용으로 줄을 읽을 수 있게: 번역 성분이면 `key[인자, …]`
pub fn plain(l: &str) -> String {
    match parse(l) {
        Line::Plain(p) => p.to_string(),
        Line::Notify { json, .. } | Line::Err(json) | Line::Direct(json) => {
            let v: Value = serde_json::from_str(json).unwrap_or(Value::Null);
            flat(&v)
        }
    }
}

fn flat(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Object(o) => {
            if let Some(k) = o.get("translate").and_then(|k| k.as_str()) {
                let w: Vec<String> = o.get("with").and_then(|w| w.as_array()).map(|a| a.iter().map(flat).collect()).unwrap_or_default();
                if w.is_empty() { k.to_string() } else { format!("{k}[{}]", w.join(", ")) }
            } else {
                // ---- onecmd ---- eu.c() 처럼 형제(extra)까지 이어 붙인다 (예전엔 아이템 이름 "[이름]" 이 "[" 로 잘렸다)
                let mut s = o.get("text").and_then(|t| t.as_str()).unwrap_or("").to_string();
                if let Some(ex) = o.get("extra").and_then(|e| e.as_array()) {
                    for x in ex {
                        s.push_str(&flat(x));
                    }
                }
                s
            }
        }
        _ => String::new(),
    }
}

/// 이 줄을 채팅 성분 JSON 으로 (표식 없는 줄은 글자 성분)
pub fn component(l: &str) -> String {
    match parse(l) {
        Line::Plain(p) => crate::proto::chat_json(p),
        Line::Notify { json, .. } | Line::Err(json) | Line::Direct(json) => json.to_string(),
    }
}

/// 보낸 사람(플레이어 i)에게 갈 줄인지 — bd.java:96-103 와 j.java 예외 처리.
/// `feedback` = sendCommandFeedback. `ok` = 명령 전체가 성공으로 끝났는지(표식 없는 줄의 예전 규칙).
pub fn to_sender(l: &str, feedback: bool, ok: bool) -> bool {
    match parse(l) {
        Line::Plain(_) => !ok || feedback,
        Line::Notify { flag, .. } => flag & 1 != 1 && feedback,
        Line::Err(_) | Line::Direct(_) => true,
    }
}

/// 커맨드 블록(adc)이 이 줄을 받는지: 오류·직접은 늘, 알림은 flag&1==0 && TrackOutput(adc.m()).
/// 받은 줄만 LastOutput 이 된다(adc.a(eu): TrackOutput 일 때).
pub fn to_block(l: &str, track: bool) -> bool {
    match parse(l) {
        Line::Plain(_) => track,
        Line::Notify { flag, .. } => flag & 1 != 1 && track,
        Line::Err(_) | Line::Direct(_) => true,
    }
}

/// i.a(m, Class) getEntity 실패 (i.java:150-175): 선택자도 플레이어 이름도 아니면 UUID 로 읽어 보고,
/// UUID 모양이 아니면 commands.generic.entity.invalidUuid, 모양은 맞는데 없으면 entity.notFound.
pub fn entity_err(name: &str) -> String {
    // ---- iscmd ---- 1.12.2 bi.a(…, Class): UUID.fromString 이 실패하고 split("-") 이 다섯 조각이면 invalidUuid [글자],
    // 그 밖(모양이 맞는데 없음 포함)은 ej(글자) = entity.notFound [글자]
    if crate::ver::current() >= crate::ver::SrvVer::V1_12_2 {
        let five = name.trim_end_matches('-').split('-').count() == 5;
        return if !java_uuid_ok(name) && five { err("commands.generic.entity.invalidUuid", &[s(name)]) } else { err("commands.generic.entity.notFound", &[s(name)]) };
    }
    if java_uuid_ok(name) {
        entity_not_found()
    } else {
        err("commands.generic.entity.invalidUuid", &[])
    }
}

/// java.util.UUID.fromString 이 받아들이는 모양: '-' 로 나눈 다섯 조각이 모두 16진수 (Long.parseLong(…,16))
fn java_uuid_ok(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5 && parts.iter().all(|p| !p.is_empty() && i64::from_str_radix(p, 16).is_ok())
}

/// jy(String).toString(): ':' 앞이 두 글자 이상이면 그것(소문자), 아니면 "minecraft" — jy.java a(String)
pub fn res_loc(v: &str) -> String {
    match v.find(':') {
        Some(i) if i > 1 => format!("{}:{}", v[..i].to_lowercase(), &v[i + 1..]),
        Some(i) => format!("minecraft:{}", &v[i + 1..]),
        None => format!("minecraft:{v}"),
    }
}

/// i.f(m, s) getItemByText 실패: commands.give.item.notFound [jy]
pub fn item_not_found(v: &str) -> String {
    // ---- 버전 사슬 ---- 1.7.10 CommandBase(z).f/g 는 블록·아이템 모두 commands.give.notFound (1.8 에서 둘로 나뉨)
    let key = if crate::ver::current() == crate::ver::SrvVer::V1_7_10 { "commands.give.notFound" } else { "commands.give.item.notFound" };
    err(key, &[s(res_loc(v))])
}

/// i.b(double base, String s, int min, int max, boolean center) — i.java:294-322 그대로.
/// '~' 상대, 소수점 없는 절대값이면 center 일 때 +0.5, min/max 가 둘 다 0 이 아니면 범위 검사.
pub fn coord_b(base: f64, v: &str, min: i32, max: i32, center: bool) -> Result<f64, String> {
    let rel = v.starts_with('~');
    if rel && base.is_nan() {
        return Err(num_invalid(&base.to_string()));
    }
    let mut x = if rel { base } else { 0.0 };
    if !rel || v.len() > 1 {
        let dot = v.contains('.');
        let t = if rel { &v[1..] } else { v };
        // i.c(String): Double.parseDouble, 유한하지 않으면 num.invalid
        let d: f64 = t.parse().ok().filter(|d: &f64| d.is_finite()).ok_or_else(|| num_invalid(t))?;
        x += d;
        if !dot && !rel && center {
            x += 0.5;
        }
    }
    if min != 0 || max != 0 {
        if x < min as f64 {
            return Err(err("commands.generic.double.tooSmall", &[s(crate::cmd::jnum(x)), s(min)]));
        }
        if x > max as f64 {
            return Err(err("commands.generic.double.tooBig", &[s(crate::cmd::jnum(x)), s(max)]));
        }
    }
    Ok(x)
}

/// i.a(m, String[], int i, boolean center) parseBlockPos — 기준은 보낸 사람 블록 자리(cj),
/// x·z 는 ±3천만, y 는 0..256
pub fn block_pos(base: (f64, f64, f64), a: &[&str], i: usize, center: bool) -> Result<(i32, i32, i32), String> {
    let x = coord_b(base.0, a[i], -30000000, 30000000, center)?;
    let y = coord_b(base.1, a[i + 1], 0, 256, false)?;
    let z = coord_b(base.2, a[i + 2], -30000000, 30000000, center)?;
    // new cj(double, double, double) = floor
    Ok((x.floor() as i32, y.floor() as i32, z.floor() as i32))
}

/// zx.C() getChatComponent: "[" + 이름 + "]" (이름이 붙은 것은 기울임), 호버 = show_item(zx.b(dn) 의 dn.toString()), 색 = zx.u() 희귀도.
/// dn 의 HashMap 열쇠 순서는 16칸 버킷 그대로 (id·Count·tag = 11, Damage = 12). tag 안쪽 순서는 넣은 순 (미확인).
pub fn item_display(it: &crate::proto::Item) -> Value {
    let custom = it.tag.as_ref().and_then(|t| t.get("display")).and_then(|d| d.compound()).and_then(|d| d.get("Name")).and_then(|n| n.str()).map(|s| s.to_string());
    let reg = crate::block::item(it.id as i32).map(|r| r.name).unwrap_or("air");
    // ---- mods v5 ---- 모드 아이템은 정품 이름표에 없다 → 등록 이름(`모드id:이름`)을 그대로 보인다
    let v5 = reg.contains(':');
    let name = custom.clone().unwrap_or_else(|| if v5 { reg.to_string() } else { crate::enchant::default_name(it) });
    let mut inner = json!({ "text": name });
    if custom.is_some() {
        inner["italic"] = json!(true);
    }
    let ns = if v5 { "" } else { "minecraft:" };
    let mut nbt = format!("{{id:\"{ns}{reg}\",Count:{}b,", it.count);
    if let Some(t) = &it.tag {
        nbt.push_str("tag:");
        nbt.push_str(&crate::snbt::write(t));
        nbt.push(',');
    }
    nbt.push_str(&format!("Damage:{}s}}", it.damage));
    json!({
        "text": "[",
        "extra": [inner, { "text": "]" }],
        "color": rarity_color(it),
        "hoverEvent": { "action": "show_item", "value": { "text": nbt } },
    })
}

/// zx.u() → zw.g(zx): 황금사과 zt (0 rare · 그 밖 epic), 음반 aak rare, 마법책 zi (저장 인챈트 있으면 uncommon),
/// 그 밖 zw: 인챈트(ench) 있으면 rare 아니면 common. 색은 aaj 의 a (흰·노랑·하늘·연보라)
fn rarity_color(it: &crate::proto::Item) -> &'static str {
    let list = |k: &str| it.tag.as_ref().and_then(|t| match t.get(k) {
        Some(crate::nbt::Tag::List(_, v)) => Some(v.len()),
        _ => None,
    });
    // zx.w(): tag 에 목록(9) "ench" 가 있으면 (비어도)
    let base = if list("ench").is_some() { 2 } else { 0 };
    let r = match it.id {
        322 => if it.damage == 0 { 2 } else { 3 },
        2256..=2267 => 2,
        403 if list("StoredEnchantments").unwrap_or(0) > 0 => 1,
        _ => base,
    };
    ["white", "yellow", "aqua", "light_purple"][r]
}

/// i.c(String) parseDouble: 유한하지 않거나 숫자가 아니면 commands.generic.num.invalid
pub fn dbl(v: &str) -> Result<f64, String> {
    v.trim().parse::<f64>().ok().filter(|d| d.is_finite()).ok_or_else(|| num_invalid(v))
}

/// i.a(String, double min, double max): 인자는 Double.toString
pub fn dbl_in(v: &str, min: f64, max: f64) -> Result<f64, String> {
    let d = dbl(v)?;
    if d < min {
        return Err(err("commands.generic.double.tooSmall", &[s(crate::cmd::jnum(d)), s(crate::cmd::jnum(min))]));
    }
    if d > max {
        return Err(err("commands.generic.double.tooBig", &[s(crate::cmd::jnum(d)), s(crate::cmd::jnum(max))]));
    }
    Ok(d)
}

/// CommandException(cf) 에 인자가 있는 것: `commands.generic.usage` [ fb(key, args) ] 빨강 (j.java:67-69)
pub fn usage_with(key: &str, args: &[Value]) -> String {
    let c = json!({ "translate": "commands.generic.usage", "with": [tr(key, args)], "color": "red" });
    format!("{TAG}E{c}")
}

/// 명령이 sender.a(fb) 로 바로 보내는 줄에 색을 칠한 것 (목록 머리줄 a.c = 짙은 초록 등)
pub fn direct_colored(key: &str, args: &[Value], color: &str) -> String {
    let mut c = tr(key, args);
    c["color"] = json!(color);
    direct(c)
}

/// 오류 줄(E)을 같은 성분의 직접 줄(D)로 — bc.b 와일드카드가 잡은 예외를 sender.a(빨강 fb) 로 보내는 것
pub fn err_to_direct(l: &str) -> String {
    match parse(l) {
        Line::Err(j) => format!("{TAG}D{j}"),
        _ => l.to_string(),
    }
}

/// java.lang.String.hashCode (UTF-16 단위, 31 곱 wrapping)
pub fn java_hash(s: &str) -> i32 {
    s.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32))
}

/// java.util.HashMap/HashSet (기본 용량 16, 적재율 0.75) 의 꺼내기 순서: 칸 번호 (h ^ h>>>16) & (용량-1) 오름차순,
/// 같은 칸은 넣은 순. 용량은 지금 개수로만 정한다 (지웠다 넣은 기록의 용량은 미확인).
pub fn java_hash_order<T>(v: &mut [T], key: impl Fn(&T) -> &str) {
    let mut cap = 16usize;
    while v.len() > cap * 3 / 4 {
        cap *= 2;
    }
    v.sort_by_key(|x| {
        let h = java_hash(key(x)) as u32;
        ((h ^ (h >> 16)) as usize) & (cap - 1)
    });
}

/// HashSet<String> 에 넣은 순서대로 받아 겹친 것을 빼고 꺼내기 순서로
pub fn java_hash_set(names: &[String]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for n in names {
        if !v.contains(n) {
            v.push(n.clone());
        }
    }
    java_hash_order(&mut v, |s| s.as_str());
    v
}

/// i.a(Object[]) — "a, b and c"
pub fn join_and(v: &[String]) -> String {
    match v.len() {
        0 => String::new(),
        1 => v[0].clone(),
        _ => format!("{} and {}", v[..v.len() - 1].join(", "), v[v.len() - 1]),
    }
}

/// Java String.length() (UTF-16 단위)
pub fn jlen(s: &str) -> usize {
    s.encode_utf16().count()
}
