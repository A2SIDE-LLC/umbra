//! 블록 엔티티: 청크 TileEntities 목록을 그대로 들고 다닌다. 지금 내용까지 다루는 것은 표지판 (aln TileEntitySign) 뿐.
//! S36 편집 열기 → C12 글 받기 → S33 모두에게, 청크 보낼 때 S33.

use crate::nbt::{Compound, Tag};
use crate::proto::{self, Out};
use crate::server::Server;

fn tiles_mut(srv: &mut Server, x: i32, z: i32) -> &mut Vec<Tag> {
    let c = srv.world.load_chunk(x >> 4, z >> 4);
    if !matches!(c.extra.get("TileEntities"), Some(Tag::List(..))) {
        c.extra.set("TileEntities", Tag::List(10, vec![]));
    }
    c.dirty = true;
    match c.extra.get_mut("TileEntities") {
        Some(Tag::List(_, v)) => v,
        _ => unreachable!(),
    }
}

fn at(t: &Tag, x: i32, y: i32, z: i32) -> bool {
    t.compound().is_some_and(|c| c.int("x") == x as i64 && c.int("y") == y as i64 && c.int("z") == z as i64)
}

pub fn remove(srv: &mut Server, x: i32, y: i32, z: i32) {
    if !srv.world.is_loaded(x >> 4, z >> 4) {
        return;
    }
    // ---- mods v5 3단계 ---- v5 타일(gesshoku:te)은 블록이 바뀐 뒤 v5::logic 이 지운다 (breakBlock 훅이 먼저 읽게)
    let v5 = |t: &Tag| t.compound().is_some_and(|c| c.str("id") == crate::v5::logic::TE_ID);
    let has = srv.world.chunks[&(x >> 4, z >> 4)].extra.list("TileEntities").iter().any(|t| at(t, x, y, z) && !v5(t));
    if has {
        tiles_mut(srv, x, z).retain(|t| !at(t, x, y, z) || v5(t));
    }
}

pub fn open_sign(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) {
    remove(srv, x, y, z);
    let mut c = Compound::new();
    c.set("id", Tag::Str("Sign".into()));
    c.set("x", Tag::Int(x));
    c.set("y", Tag::Int(y));
    c.set("z", Tag::Int(z));
    for k in 1..=4 {
        c.set(&format!("Text{k}"), Tag::Str(proto::chat_json("")));
    }
    tiles_mut(srv, x, z).push(Tag::Compound(c));
    // isrvsec lf.a(aln): aln.a(this) — 이 표지판을 고칠 수 있는 사람은 놓은 사람뿐 (lm.a(ix) 이 c() != this.b 면 거절)
    let dim = srv.world.dim;
    srv.players[i].sign_edit = Some((dim, x, y, z));
    let mut o = Out::id(0x36);
    o.pos(x, y, z);
    srv.players[i].conn.send(o);
}

/// eu.c() getUnformattedText → a.a(String) getTextWithoutFormattingCodes: JSON 성분에서 글만 (서식·clickEvent·hoverEvent 버림)
pub fn plain_line(line: &str) -> String {
    fn walk(v: &serde_json::Value, out: &mut String) {
        match v {
            serde_json::Value::String(t) => out.push_str(t),
            serde_json::Value::Array(a) => a.iter().for_each(|e| walk(e, out)),
            serde_json::Value::Object(o) => {
                if let Some(t) = o.get("text").and_then(|t| t.as_str()) {
                    out.push_str(t);
                } else if let Some(t) = o.get("translate").and_then(|t| t.as_str()) {
                    out.push_str(t);
                }
                if let Some(serde_json::Value::Array(ex)) = o.get("extra") {
                    ex.iter().for_each(|e| walk(e, out));
                }
            }
            v => out.push_str(&v.to_string()),
        }
    }
    let mut t = String::new();
    match serde_json::from_str::<serde_json::Value>(line) {
        Ok(v) => walk(&v, &mut t),
        Err(_) => t.push_str(line),
    }
    // a.a: `(?i)§[0-9A-FK-OR]` 지우기
    let mut out = String::with_capacity(t.len());
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{a7}' && it.peek().is_some_and(|n| matches!(n.to_ascii_lowercase(), '0'..='9' | 'a'..='f' | 'k'..='o' | 'r')) {
            it.next();
            continue;
        }
        out.push(c);
    }
    out
}

fn sign_packet(c: &Compound) -> Out {
    let mut o = Out::id(0x33);
    o.pos(c.int("x") as i32, c.int("y") as i32, c.int("z") as i32);
    for k in 1..=4 {
        let t = c.str(&format!("Text{k}"));
        o.string(if t.is_empty() { "{\"text\":\"\"}" } else { t });
    }
    o
}

/// lm.a(iu) processUpdateSign: 표지판이 있고 글자는 줄당 384 이하 (JSON 문자열)
pub fn update_sign(srv: &mut Server, i: usize, x: i32, y: i32, z: i32, lines: Vec<String>) {
    // isrvsec lm.a(ix) 797-823: 블록이 적재돼 있고 (le.e(cj)), 표지판 타일이고, isEditable && 편집자 == 보낸 사람 일 때만.
    // 예전엔 누구나 어느 표지판이든 바꿀 수 있었고 JSON 을 그대로 저장해, op 아닌 사람이 clickEvent run_command 를 넣으면
    // 누르는 사람이 레벨 2 명령(/give·/gamemode·/fill …)을 돌렸다 (tick.rs 표지판 누르기)
    if srv.players[i].sign_edit != Some((srv.world.dim, x, y, z)) {
        eprintln!("[isrv] Player {} just tried to change non-editable sign", srv.players[i].name);
        return;
    }
    if !srv.world.is_loaded(x >> 4, z >> 4) || !(matches!(srv.world.get(x, y, z) >> 4, 63 | 68) || crate::flat::is_sign_id(srv.world.get(x, y, z) >> 4)) {
        return;
    }
    srv.players[i].sign_edit = None;
    let list = tiles_mut(srv, x, z);
    let Some(Tag::Compound(c)) = list.iter_mut().find(|t| at(t, x, y, z)) else { return };
    for (k, l) in lines.iter().enumerate() {
        // aln.a[k] = new fa(a.a(줄.c())) — 서식 없는 글만 남긴다 (clickEvent 도 버림)
        c.set(&format!("Text{}", k + 1), Tag::Str(proto::chat_json(&plain_line(l))));
    }
    let o = sign_packet(c);
    srv.broadcast(o);
}

pub fn send_chunk_tiles(srv: &Server, i: usize, cx: i32, cz: i32) {
    let Some(c) = srv.world.chunks.get(&(cx, cz)) else { return };
    for t in c.extra.list("TileEntities") {
        if let Some(tc) = t.compound() {
            match tc.str("id") {
                "Sign" => srv.players[i].conn.send(sign_packet(tc)),
                // 정품 akz(TileEntityCommandBlock) 와 og(TileEntityMobSpawner) 는 S35 로 NBT 를 보낸다
                "Control" | "MobSpawner" | "Comparator" | "Piston" | "Music" | "RecordPlayer" | "FlowerPot" => srv.players[i].conn.send(tile_packet(tc)),
                // ---- fix12s-content ---- 1.12 awf 끝 관문 (ih 동작 8)
                "EndGateway" => srv.players[i].conn.send(tile_packet(tc)),
                // ---- fix12s-struct ---- 1.12 awe 구조물 블록 (ih 동작 7)
                "Structure" => srv.players[i].conn.send(tile_packet(tc)),
                // ---- mods v5 3단계 ---- 클라에 보낼 바이트(K)가 있는 v5 타일 → gesshoku:te (정품 getDescriptionPacket 자리)
                crate::v5::logic::TE_ID => {
                    if let Some(o) = crate::v5::logic::te_packet(tc) {
                        srv.players[i].conn.send(o);
                    }
                }
                _ => {}
            }
        }
    }
}

/// S35 Tile Entity Data (id 0x35: 위치 + 동작 0 + NBT)
pub fn tile_packet(c: &Compound) -> Out {
    let mut o = Out::id(0x35);
    o.pos(c.int("x") as i32, c.int("y") as i32, c.int("z") as i32);
    // ft 동작: 각 타일의 y_() — 1 aky 스포너, 2 akz 명령 블록, 3 akv 신호기, 4 alo 해골, 5 alg 화분, 6 aku 깃발 (그 밖은 정품이 안 보냄 — 클라가 버림)
    let action = match c.str("id") {
        "MobSpawner" => 1,
        "Control" => 2,
        "Beacon" => 3,
        "Skull" => 4,
        "FlowerPot" => 5,
        "Banner" => 6,
        "EndGateway" => 8,
        "Structure" => 7,
        _ => 0,
    };
    o.u8(action);
    // alg.y_(): Item 을 이름 대신 아이템 번호로
    let mut c = c.clone();
    if c.str("id") == "FlowerPot" {
        let n = match c.get("Item") {
            Some(Tag::Str(s)) => crate::block::item_by_name(s).map(|r| r.id as i32).unwrap_or(0),
            Some(t) => t.int().unwrap_or(0) as i32,
            None => 0,
        };
        c.set("Item", Tag::Int(n));
    }
    let mut raw = crate::nbt::write(&c);
    o.0.append(&mut raw);
    o
}

/// 청크 NBT 의 타일 엔티티 (살아 있는 상자류가 있으면 그것)
pub fn get_nbt(srv: &Server, x: i32, y: i32, z: i32) -> Option<Compound> {
    let p = (x, y, z);
    if let Some(c) = crate::container::tiles::with(|t| t.map.get(&p).map(|x| x.to_nbt(p))) {
        return Some(c);
    }
    if !srv.world.is_loaded(x >> 4, z >> 4) {
        return None;
    }
    srv.world.chunks[&(x >> 4, z >> 4)].extra.list("TileEntities").iter().find(|t| at(t, x, y, z)).and_then(|t| t.compound()).cloned()
}

/// 타일 엔티티 NBT 를 통째로 바꿔 넣는다 (없으면 만든다). 살아 있는 상자류도 같이 갱신.
pub fn put_nbt(srv: &mut Server, x: i32, y: i32, z: i32, c: Compound) {
    if !srv.world.is_loaded(x >> 4, z >> 4) {
        return;
    }
    let p = (x, y, z);
    if let Some(k) = crate::container::tiles::kind(p) {
        crate::container::tiles::with(|t| {
            t.map.insert(p, crate::container::tiles::Tile::from_nbt(k, &c));
        });
    }
    let list = tiles_mut(srv, x, z);
    match list.iter_mut().find(|t| at(t, x, y, z)) {
        Some(slot) => *slot = Tag::Compound(c),
        None => list.push(Tag::Compound(c)),
    }
}

/// ---- onecmd ---- 정품 akw.a(dn) readFromNBT 를 이미 있는 타일에 덮는다 (be setblock dataTag·af fill dataTag·uy 착지 TileEntityData).
/// 명령 블록은 adc.b(dn) 이 읽는 키만 (Command·SuccessCount 는 없으면 ""·0, CustomName·TrackOutput·LastOutput 는 있을 때만, CommandStats).
/// 그 밖의 타일은 키를 그대로 덮는다 (각 타일 클래스가 읽는 키만 남기는 것은 미확인). x·y·z 는 늘 이 자리.
/// 타일이 없으면 (기본 타일을 모르는 블록) 예전처럼 태그를 그대로 넣는다.
pub fn read_tag_into(srv: &mut Server, x: i32, y: i32, z: i32, tag: &Compound) {
    let mut cur = match get_nbt(srv, x, y, z) {
        Some(c) => c,
        None => tag.clone(),
    };
    if cur.str("id") == "Control" {
        crate::commandblock::read_tag(&mut cur, tag);
        // ---- isrv12b ---- avm.a(fy): powered·conditionMet·auto·LastExecution
        if crate::v1122::blocks::on() {
            let before = cur.boolean("auto");
            crate::commandblock::read_tag12(&mut cur, tag);
            cur.set("x", Tag::Int(x));
            cur.set("y", Tag::Int(y));
            cur.set("z", Tag::Int(z));
            crate::tile::put_nbt(srv, x, y, z, cur.clone());
            crate::commandblock::after_read12(srv, x, y, z, before);
            cur = crate::tile::get_nbt(srv, x, y, z).unwrap_or(cur);
        }
    } else {
        for (k, v) in &tag.0 {
            cur.set(k, v.clone());
        }
    }
    cur.set("x", Tag::Int(x));
    cur.set("y", Tag::Int(y));
    cur.set("z", Tag::Int(z));
    if cur.str("id") == "Sign" {
        sign_read(srv, x, y, z, &mut cur);
    }
    put_nbt(srv, x, y, z, cur);
}

/// aln.a(dn) readFromNBT 의 글 네 줄 + aln.b(dn) 이 다시 쓰는 모양:
/// eu.a.a (Gson lenient) 로 읽고 → ev.a(표지판 m, 성분, null) 로 선택자·점수를 풀고 (bz 면 푼 것 말고 읽은 것) →
/// 다시 eu.a.a(eu) 정식 JSON 으로 둔다. 못 읽으면 (JsonParseException) 원문을 글자 그대로 (new fa(원문)).
/// 표지판 m: 이름 "Sign", 자리 = 가운데, 엔티티 없음. 그래서 `{text:"a",color:red}` 같은 원커맨드 글도 정품처럼 보인다.
/// 미확인: 빈 글("" → Gson null → 정품은 null 성분) 은 빈 글자 성분으로 둔다.
fn sign_read(srv: &Server, x: i32, y: i32, z: i32, c: &mut Compound) {
    use crate::gson::Comp;
    let src = (x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5);
    for k in 1..=4 {
        let key = format!("Text{k}");
        let raw = c.str(&key).to_string();
        let comp = match crate::gson::eu_parse(&raw) {
            Err(_) => Comp::text(raw),
            Ok(None) => Comp::text(""),
            Ok(Some(read)) => crate::cmd_run::process_component(srv, None, src, &read.to_j().to_serde(), None)
                .ok()
                .and_then(|v| crate::gson::comp_from_serde(&v).ok().flatten())
                .unwrap_or(read),
        };
        c.set(&key, Tag::Str(comp.to_json()));
    }
}

/// 바뀐 타일을 모두에게 S35 로 (정품 World.notifyBlockUpdate / markBlockForUpdate)
/// 타일마다 y_() getDescriptionPacket 이 다르다: 표지판(aln) 은 S33 UpdateSign, 나머지는 S35
pub fn send_update(srv: &Server, x: i32, y: i32, z: i32) {
    let Some(c) = get_nbt(srv, x, y, z) else { return };
    if c.str("id") == "Sign" {
        srv.broadcast(sign_packet(&c));
    } else {
        srv.broadcast(tile_packet(&c));
    }
}

thread_local! {
    /// 이번 틱에 보낼 타일 갱신. 정품 PlayerInstance.b() 처럼 블록 변경(S23/S22) 뒤에 보낸다
    /// (S35 가 먼저 가면 정품 클라는 타일이 없어 버리고, 36 블록만 남아 렌더러가 null 상태를 만진다)
    static PENDING_UPDATES: std::cell::RefCell<Vec<(i32, i32, i32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn send_update_later(_srv: &Server, x: i32, y: i32, z: i32) {
    PENDING_UPDATES.with(|q| {
        let mut q = q.borrow_mut();
        if !q.contains(&(x, y, z)) {
            q.push((x, y, z));
        }
    });
}

/// 블록 변경 패킷을 다 보낸 뒤에 부른다 (server.rs flush_block_changes)
pub fn flush_updates(srv: &Server) {
    let list = PENDING_UPDATES.with(|q| std::mem::take(&mut *q.borrow_mut()));
    for (x, y, z) in list {
        send_update(srv, x, y, z);
    }
}

/// 놓은 블록이 타일 엔티티를 스스로 만드는 블록이면 기본 NBT 를 넣는다
/// (정품 akz TileEntityCommandBlock, aky TileEntityMobSpawner 의 onBlockAdded)
pub fn ensure_block_tile(srv: &mut Server, x: i32, y: i32, z: i32, id: u16) {
    if get_nbt(srv, x, y, z).is_some() {
        return;
    }
    let c = match id {
        137 | 210 | 211 => crate::commandblock::default_tile_for(id, x, y, z),
        149 | 150 => crate::redstone_diode::default_comparator_tile(x, y, z),
        25 => crate::noteblock::default_tile(x, y, z),
        140 => crate::clickable::default_pot_tile(x, y, z),
        84 => {
            let mut c = Compound::new();
            c.set("id", Tag::Str("RecordPlayer".into()));
            c.set("x", Tag::Int(x));
            c.set("y", Tag::Int(y));
            c.set("z", Tag::Int(z));
            c
        }
        138 => {
            // akv TileEntityBeacon 기본값
            let mut c = Compound::new();
            c.set("id", Tag::Str("Beacon".into()));
            c.set("x", Tag::Int(x));
            c.set("y", Tag::Int(y));
            c.set("z", Tag::Int(z));
            c.set("Levels", Tag::Int(0));
            c.set("Primary", Tag::Int(0));
            c.set("Secondary", Tag::Int(0));
            c
        }
        52 => {
            let mut c = Compound::new();
            c.set("id", Tag::Str("MobSpawner".into()));
            c.set("x", Tag::Int(x));
            c.set("y", Tag::Int(y));
            c.set("z", Tag::Int(z));
            c.set("EntityId", Tag::Str(String::new()));
            c.set("Delay", Tag::Short(20));
            c
        }
        63 | 68 => {
            let mut c = Compound::new();
            c.set("id", Tag::Str("Sign".into()));
            c.set("x", Tag::Int(x));
            c.set("y", Tag::Int(y));
            c.set("z", Tag::Int(z));
            for k in 1..=4 {
                c.set(&format!("Text{k}"), Tag::Str(crate::proto::chat_json("")));
            }
            c
        }
        _ => return,
    };
    put_nbt(srv, x, y, z, c);
}

/// aln.b(wn) executeCommand (표지판 블록 akf/aiy 의 onBlockActivated 가 부른다 — 표지판이면 늘 true):
/// 네 줄 각각 맨 위 성분 스타일의 clickEvent 가 run_command 면 그 값을 실행한다. 보낸 사람 = 누른 사람 이름·엔티티,
/// 자리 = 표지판 가운데, 권한 레벨 ≤ 2 (op 이 아니어도), 피드백 없음(u_() 거짓), 결과는 표지판의 CommandStats 로.
pub fn sign_click(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> bool {
    let Some(c) = get_nbt(srv, x, y, z) else { return true };
    for k in 1..=4 {
        let raw = c.str(&format!("Text{k}")).to_string();
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
        let Some(ev) = v.get("clickEvent") else { continue };
        if ev.get("action").and_then(|a| a.as_str()) != Some("run_command") {
            continue;
        }
        let Some(cmd) = ev.get("value").and_then(|a| a.as_str()) else { continue };
        // j.a: 앞의 "/" 는 뗀다
        let line = cmd.trim().strip_prefix('/').unwrap_or(cmd.trim()).to_string();
        let name = line.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
        // aln.b 의 m.a(int, String): 레벨 2 까지
        if crate::cmd::level_of(&name) > 2 {
            continue;
        }
        let src = (x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5);
        let _ = crate::cmd::run_at_owner(srv, Some(i), None, &line, src, Some(crate::cmd_full::Owner::Block(x, y, z)));
    }
    true
}

#[cfg(test)]
mod sign_click_tests {
    use super::*;

    /// run_command 클릭 줄은 누른 사람 권한과 무관하게 레벨 2 명령을 돈다 (op 아님), 레벨 3 (op) 은 안 돈다
    #[test]
    fn sign_runs_level2_commands() {
        let mut srv = crate::server::test_server("signclick", 2);
        let (conn, rx) = crate::conn::Conn::test();
        std::mem::forget(rx);
        let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
        p.joined = true;
        p.x = 0.5;
        p.y = 4.0;
        p.z = 0.5;
        srv.players.push(p);
        srv.level.data.set("allowCommands", Tag::Byte(0));
        assert!(!srv.is_op(0), "누른 사람은 op 아님");
        crate::tick::set_block(&mut srv, 1, 4, 1, 63 << 4);
        let mut c = get_nbt(&srv, 1, 4, 1).unwrap_or_default();
        c.set("id", Tag::Str("Sign".into()));
        c.set("x", Tag::Int(1));
        c.set("y", Tag::Int(4));
        c.set("z", Tag::Int(1));
        c.set("Text1", Tag::Str(r#"{"text":"go","clickEvent":{"action":"run_command","value":"/time set 1000"}}"#.into()));
        c.set("Text2", Tag::Str(r#"{"text":"","clickEvent":{"action":"run_command","value":"/op a"}}"#.into()));
        c.set("Text3", Tag::Str(r#"{"text":"x"}"#.into()));
        c.set("Text4", Tag::Str(r#""""#.into()));
        put_nbt(&mut srv, 1, 4, 1, c);
        assert!(sign_click(&mut srv, 0, 1, 4, 1));
        assert_eq!(srv.level.day_time() % 24000, 1000, "time set (레벨 2) 이 돌았다");
        assert!(srv.perms.op("a").is_none(), "op (레벨 3) 은 안 돈다");
    }

    /// 원커맨드(그릴) 표지판: setblock dataTag 의 따옴표 없는 성분 글을 aln.a(dn) 처럼 Gson lenient 로 읽어 정식 JSON 으로 둔다.
    /// 못 읽는 글은 글자 그대로, 클릭 줄은 그대로 돈다.
    #[test]
    fn setblock_sign_lenient_text_like_vanilla() {
        let mut srv = crate::server::test_server("signlenient", 2);
        let out = crate::cmd::run(
            &mut srv,
            None,
            r#"setblock 1 4 1 wall_sign 4 replace {Text1:"{text:\"Made by\",color:white,bold:true}",Text2:"{text:\"Get\",color:white,clickEvent:{action:\"run_command\",value:\"/time set 1000\"},bold:true}",Text3:"hello world"}"#,
        );
        let c = get_nbt(&srv, 1, 4, 1).unwrap_or_else(|| panic!("표지판 없음: {out:?}"));
        assert_eq!(c.str("Text1"), r#"{"bold":true,"color":"white","text":"Made by"}"#);
        assert_eq!(c.str("Text2"), r#"{"bold":true,"color":"white","clickEvent":{"action":"run_command","value":"/time set 1000"},"text":"Get"}"#);
        assert_eq!(c.str("Text3"), r#""hello world""#, "못 읽는 글 = new fa(원문)");
        assert_eq!(c.str("Text4"), r#""""#);
        let (conn, rx) = crate::conn::Conn::test();
        std::mem::forget(rx);
        let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
        p.joined = true;
        srv.players.push(p);
        assert!(sign_click(&mut srv, 0, 1, 4, 1));
        assert_eq!(srv.level.day_time() % 24000, 1000, "lenient 로 쓴 클릭 줄도 돈다");
    }
}

/// afh.z() hasTileEntity (ITileEntityProvider) — 정품 server.jar 에서 afh.c(i).z() 로 뽑은 27개
pub fn has_tile_block(id: u16) -> bool {
    matches!(id, 23 | 25 | 36 | 52 | 54 | 61 | 62 | 63 | 68 | 84 | 116 | 117 | 119 | 130 | 137 | 138 | 140 | 144 | 146 | 149 | 150 | 151 | 154 | 158 | 176 | 177 | 178) || crate::flat::is_sign_id(id) // ---- isflat ----
}
