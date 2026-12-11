//! 커맨드 블록 (블록 137, 정품 afw BlockCommandBlock + akz TileEntityCommandBlock + adc CommandBlockLogic).
//! 타일 NBT: id="Control", Command, SuccessCount, CustomName, TrackOutput, LastOutput — 청크 TileEntities 에 그대로 저장.
//! 레드스톤: 신호가 올라가는 순간 이전 신호 깃발(메타 bit 0)을 세우고 1틱 뒤(정품 tickRate) 실행한다.
//! 정품과 다른 점: 비교기 블록 자체가 아직 없어서 SuccessCount 만 남긴다(comparator()). 커맨드 블록 창은
//! 클라(정품)가 직접 열고 C17 MC|AdvCdm 를 보내는 구조라 서버는 그 패킷을 받아 저장만 한다 —
//! 우리 러스트 클라에는 아직 그 창이 없다 (SHOTS-TODO). 종류 1(명령 블록 수레)은 minecart::set_command.

use crate::nbt::{Compound, Tag};
use crate::server::Server;

pub const BLOCK: u16 = 137;
/// ---- isrv12b ---- 1.12.2 반복(aox.dc)·연쇄(aox.dd) 명령 블록
pub const REPEATING: u16 = 210;
pub const CHAIN: u16 = 211;

/// 명령 블록 종류인가 (210·211 은 1.12.2 서버에만)
pub fn is_cb(id: u16) -> bool {
    id == BLOCK || (crate::v1122::blocks::on() && (id == REPEATING || id == CHAIN))
}

pub fn default_tile(x: i32, y: i32, z: i32) -> Compound {
    let mut c = Compound::new();
    c.set("id", Tag::Str("Control".into()));
    c.set("x", Tag::Int(x));
    c.set("y", Tag::Int(y));
    c.set("z", Tag::Int(z));
    c.set("Command", Tag::Str(String::new()));
    c.set("SuccessCount", Tag::Int(0));
    c.set("CustomName", Tag::Str("@".into()));
    c.set("TrackOutput", Tag::Byte(1));
    c
}

/// ---- onecmd ---- adc.b(dn) readDataFromNBT: Command = j() (없으면 ""), SuccessCount = f() (없으면 0),
/// CustomName(8)·TrackOutput(1)·LastOutput(8, TrackOutput 일 때) 는 있을 때만, CommandStats 는 n.a(dn)
pub fn read_tag(cur: &mut Compound, t: &Compound) {
    cur.set("Command", Tag::Str(t.get("Command").and_then(Tag::str).unwrap_or("").to_string()));
    cur.set("SuccessCount", Tag::Int(match t.get("SuccessCount") {
        Some(v) if !matches!(v, Tag::Str(_) | Tag::List(..) | Tag::Compound(_) | Tag::Bytes(_) | Tag::Ints(_)) => v.int().unwrap_or(0) as i32,
        _ => 0,
    }));
    if let Some(Tag::Str(n)) = t.get("CustomName") {
        cur.set("CustomName", Tag::Str(n.clone()));
    }
    if let Some(Tag::Byte(b)) = t.get("TrackOutput") {
        cur.set("TrackOutput", Tag::Byte(*b));
    }
    match t.get("LastOutput") {
        Some(Tag::Str(o)) if cur.boolean("TrackOutput") => cur.set("LastOutput", Tag::Str(o.clone())),
        _ => {}
    }
    if let Some(Tag::Compound(cs)) = t.get("CommandStats") {
        cur.set("CommandStats", Tag::Compound(cs.clone()));
    }
}

fn tile(srv: &Server, x: i32, y: i32, z: i32) -> Compound {
    match crate::tile::get_nbt(srv, x, y, z) {
        Some(c) if c.str("id") == "Control" => c,
        _ => default_tile_for(srv.world.get(x, y, z) >> 4, x, y, z),
    }
}

fn save(srv: &mut Server, x: i32, y: i32, z: i32, c: Compound) {
    crate::tile::put_nbt(srv, x, y, z, c);
    crate::tile::send_update(srv, x, y, z);
}

/// 블록을 놓았을 때 (tick::place 에서 부른다)
pub fn on_placed(srv: &mut Server, x: i32, y: i32, z: i32) {
    save(srv, x, y, z, default_tile(x, y, z));
}

/// 우클릭: 정품은 클라가 스스로 창을 연다. 우리는 타일을 최신으로 보내 준다.
pub fn activate(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> bool {
    // apo.a onBlockActivated: aed.dv() canUseCommandBlock = 크리에이티브 + op 2 (1.12). 1.8.9 afw 는 크리에이티브만
    let allowed = srv.players[i].creative() && (!crate::v1122::blocks::on() || crate::cmd_perm::op_level(srv, i) >= 2);
    if !allowed {
        return false;
    }
    let c = tile(srv, x, y, z);
    crate::tile::put_nbt(srv, x, y, z, c.clone());
    srv.players[i].conn.send(crate::tile::tile_packet(&c));
    true
}

/// afw.b(adm, cj, alz, Random) updateTick → CommandBlockLogic.trigger
pub fn run(srv: &mut Server, x: i32, y: i32, z: i32) {
    // ---- isrv12b ---- 1.12.2 는 apo.b (반복·연쇄·조건부)
    if crate::v1122::blocks::on() {
        return tick12(srv, x, y, z);
    }
    if srv.world.get(x, y, z) >> 4 != 137 {
        return;
    }
    let mut c = tile(srv, x, y, z);
    let (success, output) = execute(srv, x, y, z, &mut c);
    // ---- onecmd ---- 명령이 제 칸을 지웠으면(fill … air 정리) 타일은 이미 없다 — 정품 adc 는 사라진 타일에 써도 세계에 안 남는다
    if !is_cb(srv.world.get(x, y, z) >> 4) {
        return;
    }
    // 실행마다 S35 를 보내면 시계식 원커맨드(그릴: 명령 블록 87개가 매 틱)가 틱마다 87통을 보내 클라가 버벅였다
    if output {
        save(srv, x, y, z, c);
    } else {
        crate::tile::put_nbt(srv, x, y, z, c);
    }
    record_stats(srv, x, y, z, success);
    crate::redstone_diode::notify_comparators(srv, (x, y, z));
}

/// adc.a(adm) 의 명령 실행 부분: Command 를 돌리고 SuccessCount·LastOutput 을 c 에 적는다. (성공 수, LastOutput 바뀜)
fn execute(srv: &mut Server, x: i32, y: i32, z: i32, c: &mut Compound) -> (i32, bool) {
    let cmd = c.str("Command").to_string();
    let track = c.boolean("TrackOutput");
    let feedback = srv.level.rule_bool("commandBlockOutput");
    let mut success = 0;
    // adc.a(eu) addChatMessage 가 불렸나 — 정품은 그때만 h() = World.markBlockForUpdate (S35). 실행만으로는 안 보낸다
    let mut output = false;
    // adc.a(adm): MinecraftServer.al() (enable-command-block) 이 거짓이면 b = 0 만
    if srv.props.command_blocks && !cmd.trim().is_empty() {
        // 커맨드 블록 자리 기준 (@p 등)
        let src = (x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5);
        // adc.e_() = l (CustomName, 기본 "@")
        let label = Some(c.str("CustomName")).filter(|n| !n.is_empty()).unwrap_or("@").to_string();
        let lines = crate::cmd::with_sender(&label, || crate::cmd::run_at(srv, None, &cmd, src));
        // 정품 CommandHandler(j).a 의 반환값 = 성공한 실행 수 (선택자 전개면 그 수)
        success = srv.stat_success.unwrap_or(if crate::cmd::failed(&lines) { 0 } else { 1 });
        // adc.u_() = commandBlockOutput: 성공 줄을 op 들에게 "[@: 메시지]" 로 (bd.a)
        // ---- onecmd ---- 꺼져 있어도 logAdminCommands 면 서버 로그에는 남는다 (bd.a), 명령 이름은 앞 '/' 를 뗀다
        if success > 0 {
            let name = cmd.split_whitespace().next().unwrap_or("").trim_start_matches('/').to_ascii_lowercase();
            for l in lines.iter().filter(|l| !l.is_empty()) {
                crate::cmd::notify_ops_send(srv, None, &label, &name, l, feedback);
            }
        }
        // 번역 키 줄은 정품 adc.a(eu) 대로 TrackOutput 이면 받은 마지막 줄 (commandBlockOutput 과 무관 — cmd_tr::to_block).
        // 표식 없는 예전 줄은 예전처럼 commandBlockOutput 도 켜져 있어야 한다.
        if track {
            if let Some(last) = lines.iter().rev().find(|l| !l.is_empty() && crate::cmd_tr::to_block(l, track) && (feedback || !matches!(crate::cmd_tr::parse(l), crate::cmd_tr::Line::Plain(_)))) {
                // LastOutput 는 채팅 성분 JSON (정품 eu.a.a(eu))
                let json = stamp(&crate::cmd_tr::component(last));
                c.set("LastOutput", Tag::Str(json));
                output = true;
            }
        }
    }
    c.set("Command", Tag::Str(cmd));
    c.set("SuccessCount", Tag::Int(success));
    (success, output)
}

/// 정품 adc: 보낸 사람(커맨드 블록)의 CommandStats 로 결과를 적는다
fn record_stats(srv: &mut Server, x: i32, y: i32, z: i32, success: i32) {
    let at = (x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5);
    crate::cmd_full::record(srv, None, at, crate::cmd_full::Owner::Block(x, y, z), "SuccessCount", success);
    if let Some(q) = srv.stat_query.take() {
        crate::cmd_full::record(srv, None, at, crate::cmd_full::Owner::Block(x, y, z), "QueryResult", q);
    }
    let counts = srv.stat_counts;
    for (k, kind) in ["AffectedBlocks", "AffectedEntities", "AffectedItems"].iter().enumerate() {
        if srv.stat_set[k] {
            crate::cmd_full::record(srv, None, at, crate::cmd_full::Owner::Block(x, y, z), kind, counts[k]);
        }
    }
}

/// afw.l(adm, cj) getComparatorInputOverride → SuccessCount
pub fn comparator(srv: &Server, x: i32, y: i32, z: i32) -> i32 {
    tile(srv, x, y, z).int("SuccessCount") as i32
}

/// C17 MC|AdvCdm — 커맨드 블록 창에서 온 저장 요청
pub fn on_plugin(srv: &mut Server, i: usize, channel: &str, data: &[u8]) {
    // ---- isrv12b ---- 1.12.2 클라: pa.a(lh) 의 "MC|AdvCmd"(철자 고침)·"MC|AutoCmd"
    if crate::v1122::blocks::on() {
        if channel == "MC|AutoCmd" {
            return auto_cmd(srv, i, data);
        }
        if channel != "MC|AdvCmd" && channel != "MC|AdvCdm" {
            return;
        }
        // pa: MinecraftServer.ai() 거짓이면 advMode.notEnabled
        if !srv.props.command_blocks {
            chat_key(srv, i, "advMode.notEnabled", &[]);
            return;
        }
    } else if channel != "MC|AdvCdm" {
        return;
    } else if !srv.props.command_blocks {
        // isrvsec lm.a(im) MC|AdvCdm: `if (!this.d.al()) advMode.notEnabled` — 1.8.9 갈래에 빠져 있었다 (enable-command-block=false 여도 고쳐짐)
        chat_key(srv, i, "advMode.notEnabled", &[]);
        return;
    }
    if !srv.players[i].creative() || crate::cmd_perm::op_level(srv, i) < 2 {
        let mut o = crate::proto::Out::id(0x02);
        o.string(&crate::proto::translate_json("advMode.notAllowed", &[])).i8(1); // ---- iscmd2 ---- 위치 1
        srv.players[i].conn.send(o);
        return;
    }
    let mut b = crate::proto::Buf::new(data);
    let Ok(kind) = b.u8() else { return };
    if kind == 1 {
        // 명령 블록 수레 (vc.j() 의 adc)
        let Ok(eid) = b.i32() else { return };
        let Ok(cmd) = b.string(32767) else { return };
        let Ok(track) = b.bool() else { return };
        if crate::minecart::set_command(srv, eid, &cmd, track) {
            set_success(srv, i, &cmd);
        }
        return;
    }
    if kind != 0 {
        return;
    }
    let (Ok(x), Ok(y), Ok(z)) = (b.i32(), b.i32(), b.i32()) else { return };
    let Ok(cmd) = b.string(32767) else { return };
    let Ok(track) = b.bool() else { return };
    if !is_cb(srv.world.get(x, y, z) >> 4) {
        return;
    }
    set_success(srv, i, &cmd);
    let mut c = tile(srv, x, y, z);
    c.set("Command", Tag::Str(cmd));
    c.set("SuccessCount", Tag::Int(0));
    c.set("TrackOutput", Tag::Byte(track as i8));
    if !track {
        c.remove("LastOutput");
    }
    save(srv, x, y, z, c);
}

/// lm: 저장하면 보낸 사람에게 advMode.setCommand.success
fn set_success(srv: &Server, i: usize, cmd: &str) {
    let mut o = crate::proto::Out::id(0x02);
    o.string(&crate::proto::translate_json("advMode.setCommand.success", &[cmd])).i8(1); // ---- iscmd2 ---- addChatMessage → 위치 1
    srv.players[i].conn.send(o);
}

/// adc.a(eu) addChatMessage: LastOutput = "[HH:mm:ss] " + 출력 (서버 지역 시각, SimpleDateFormat)
pub fn stamp(json: &str) -> String {
    let t = local_secs_of_day();
    let prefix = format!("[{:02}:{:02}:{:02}] ", t / 3600, t / 60 % 60, t % 60);
    let inner: serde_json::Value = serde_json::from_str(json).unwrap_or(serde_json::Value::Null);
    serde_json::json!({ "text": prefix, "extra": [inner] }).to_string()
}

/// 지역 시간대 오프셋은 처음 한 번 `date +%z` 로 읽는다 (없으면 UTC)
fn local_secs_of_day() -> i64 {
    static OFF: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    let off = *OFF.get_or_init(|| {
        let out = std::process::Command::new("date").arg("+%z").output().ok();
        let s = out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        let (sign, d) = match s.as_bytes().first() {
            Some(b'-') => (-1, &s[1..]),
            Some(b'+') => (1, &s[1..]),
            _ => return 0,
        };
        let h: i64 = d.get(0..2).and_then(|x| x.parse().ok()).unwrap_or(0);
        let m: i64 = d.get(2..4).and_then(|x| x.parse().ok()).unwrap_or(0);
        sign * (h * 3600 + m * 60)
    });
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    (now + off).rem_euclid(86400)
}

fn chat_key(srv: &Server, i: usize, key: &str, args: &[&str]) {
    let mut o = crate::proto::Out::id(0x02);
    o.string(&crate::proto::translate_json(key, args)).i8(1); // ---- iscmd2 ---- addChatMessage → 위치 1
    srv.players[i].conn.send(o);
}

// ───────── ---- isrv12b ---- 1.12.2 (정품 apo BlockCommandBlock · avm TileEntityCommandBlock · amj CommandBlockBaseLogic) ─────────
//
// 블록 메타 = facing(0..5, fa) | conditional(8) — apo.e(awt). 1.8.9 의 bit 0 "triggered" 는 1.12 엔 없고 타일 powered 가 대신한다.
// 타일 NBT 에 더하는 키 (avm.b(fy) + amj.a(fy)): powered·conditionMet·auto (bool), UpdateLastExecution (bool), LastExecution (long).

/// avm.a 열거 — a SEQUENCE(연쇄 211) · b AUTO(반복 210) · c REDSTONE(충격 137). avm.l()
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Sequence,
    Auto,
    Redstone,
}

pub fn mode_of(id: u16) -> Mode {
    match id {
        REPEATING => Mode::Auto,
        CHAIN => Mode::Sequence,
        _ => Mode::Redstone,
    }
}

fn facing(state: u16) -> u8 {
    // apo.a(int): fa.a(meta & 7) — 6·7 은 fa.a 가 abs % 6 으로 접는다
    ((state & 7) % 6) as u8
}

fn conditional(state: u16) -> bool {
    state & 8 != 0
}

/// 1.12 기본 타일 (apo.a(amu, int) createNewTileEntity: avm.b(this == dd) — 연쇄만 auto)
pub fn default_tile12(id: u16, x: i32, y: i32, z: i32) -> Compound {
    let mut c = default_tile(x, y, z);
    c.set("UpdateLastExecution", Tag::Byte(1));
    c.set("powered", Tag::Byte(0));
    c.set("conditionMet", Tag::Byte(0));
    c.set("auto", Tag::Byte((id == CHAIN) as i8));
    c
}

/// 기본 타일 (버전별)
pub fn default_tile_for(id: u16, x: i32, y: i32, z: i32) -> Compound {
    if crate::v1122::blocks::on() {
        default_tile12(id, x, y, z)
    } else {
        default_tile(x, y, z)
    }
}

/// avm.a(fy) + amj.b(fy) 의 1.12 키. read_tag 다음에 부른다 (1.12 서버만)
pub fn read_tag12(cur: &mut Compound, t: &Compound) {
    for k in ["powered", "conditionMet", "auto"] {
        // fy.q = getBoolean: 없으면 거짓
        let v = t.get(k).and_then(Tag::int).unwrap_or(0) != 0;
        cur.set(k, Tag::Byte(v as i8));
    }
    // amj.b: e("UpdateLastExecution") 면 읽고, 아니면 그대로 (기본 true)
    if let Some(v) = t.get("UpdateLastExecution").and_then(Tag::int) {
        cur.set("UpdateLastExecution", Tag::Byte((v != 0) as i8));
    } else if cur.get("UpdateLastExecution").is_none() {
        cur.set("UpdateLastExecution", Tag::Byte(1));
    }
    match t.get("LastExecution").and_then(Tag::int) {
        Some(v) if cur.boolean("UpdateLastExecution") => cur.set("LastExecution", Tag::Long(v)),
        _ => {
            cur.remove("LastExecution");
        }
    }
}

fn update_last(c: &Compound) -> bool {
    c.get("UpdateLastExecution").and_then(Tag::int).map_or(true, |v| v != 0)
}

fn last_execution(c: &Compound) -> i64 {
    if update_last(c) {
        c.get("LastExecution").and_then(Tag::int).unwrap_or(-1)
    } else {
        -1
    }
}

/// avm.j() updateConditionMet: 조건부면 뒤 칸(facing 반대쪽)이 명령 블록이고 SuccessCount > 0 일 때만
fn update_condition(srv: &Server, x: i32, y: i32, z: i32, c: &mut Compound) -> bool {
    let state = srv.world.get(x, y, z);
    let mut met = true;
    if is_cb(state >> 4) && conditional(state) {
        let (dx, dy, dz) = crate::place::face_offset(crate::place::opposite(facing(state)));
        let (bx, by, bz) = (x + dx, y + dy, z + dz);
        met = if is_cb(srv.world.get(bx, by, bz) >> 4) {
            if (bx, by, bz) == (x, y, z) {
                c.int("SuccessCount") > 0
            } else {
                crate::tile::get_nbt(srv, bx, by, bz).is_some_and(|t| t.str("id") == "Control" && t.int("SuccessCount") > 0)
            }
        } else {
            false
        };
    }
    c.set("conditionMet", Tag::Byte(met as i8));
    met
}

/// amj.a(amu) trigger: 같은 틱에 두 번 안 돈다 (LastExecution == 세계 총 시간이면 거짓). "Searge" 는 정품 이스터 에그.
/// 돌았으면 참. c 에 SuccessCount·LastOutput·LastExecution 을 적는다. (실행함, LastOutput 바뀜)
fn trigger(srv: &mut Server, x: i32, y: i32, z: i32, c: &mut Compound) -> (bool, bool) {
    let now = srv.level.time();
    if last_execution(c) == now {
        return (false, false);
    }
    if c.str("Command").eq_ignore_ascii_case("Searge") {
        // f = new ho("#itzlipofutzli") — 시각 머리말 없이 그대로, d = 1, LastExecution 은 안 바꾼다
        c.set("LastOutput", Tag::Str(serde_json::json!({ "text": "#itzlipofutzli" }).to_string()));
        c.set("SuccessCount", Tag::Int(1));
        return (true, true);
    }
    // amj.a: 실행 전에 f = null (LastOutput 지움)
    let had = c.remove("LastOutput").is_some();
    let (_, output) = execute(srv, x, y, z, c);
    if update_last(c) {
        c.set("LastExecution", Tag::Long(now));
    } else {
        c.remove("LastExecution");
    }
    (true, output || had)
}

/// 타일을 저장 (보낼지 고르기) + 명령 블록이 아직 있을 때만
fn store12(srv: &mut Server, x: i32, y: i32, z: i32, c: Compound, send: bool) -> bool {
    if !is_cb(srv.world.get(x, y, z) >> 4) {
        return false;
    }
    if send {
        save(srv, x, y, z, c);
    } else {
        crate::tile::put_nbt(srv, x, y, z, c);
    }
    true
}

/// apo.a(awt, amu, et, amj, boolean) executeChain: 명령이 있으면 trigger, 없으면 SuccessCount 0 → 연쇄 c(…)
/// (연쇄는 처음 읽은 상태의 facing 으로 — 명령이 제 칸을 지웠어도 돈다)
fn execute_chain(srv: &mut Server, x: i32, y: i32, z: i32, c: &mut Compound) {
    let state = srv.world.get(x, y, z);
    let mut send = false;
    let mut ran = false;
    // rp.b = StringUtils.isNullOrEmpty (공백만 있는 명령도 "있음")
    if !c.str("Command").is_empty() {
        (ran, send) = trigger(srv, x, y, z, c);
    } else {
        c.set("SuccessCount", Tag::Int(0));
    }
    if store12(srv, x, y, z, c.clone(), send) && ran {
        record_stats(srv, x, y, z, c.int("SuccessCount") as i32);
    }
    chain(srv, x, y, z, facing(state));
}

/// apo.c(amu, et, fa) executeChain: facing 쪽으로 연쇄 블록을 maxCommandChainLength(기본 65536) 걸음까지
fn chain(srv: &mut Server, x: i32, y: i32, z: i32, f: u8) {
    let max: i64 = srv.level.rule("maxCommandChainLength").parse().unwrap_or(65536);
    let mut left = max;
    let (mut px, mut py, mut pz) = (x, y, z);
    let mut f = f;
    loop {
        let ok = left > 0;
        left -= 1;
        if !ok {
            break;
        }
        let (dx, dy, dz) = crate::place::face_offset(f);
        px += dx;
        py += dy;
        pz += dz;
        let st = srv.world.get(px, py, pz);
        if st >> 4 != CHAIN || !crate::v1122::blocks::on() {
            break;
        }
        let Some(mut c) = crate::tile::get_nbt(srv, px, py, pz).filter(|t| t.str("id") == "Control") else { break };
        if c.boolean("powered") || c.boolean("auto") {
            if update_condition(srv, px, py, pz, &mut c) {
                let (ran, out) = trigger(srv, px, py, pz, &mut c);
                if !ran {
                    store12(srv, px, py, pz, c, false);
                    break;
                }
                let s = c.int("SuccessCount") as i32;
                if !store12(srv, px, py, pz, c, out) {
                    break;
                }
                record_stats(srv, px, py, pz, s);
                crate::redstone_diode::notify_comparators(srv, (px, py, pz));
            } else {
                if conditional(st) {
                    c.set("SuccessCount", Tag::Int(0));
                }
                store12(srv, px, py, pz, c, false);
            }
        }
        // ☃ = ☃xxx.c(a): 이 연쇄 블록의 facing 으로 꺾는다
        f = facing(srv.world.get(px, py, pz));
    }
    if left <= 0 {
        let m = max.max(0);
        eprintln!("[isrv] Commandblock chain tried to execure more than {m} steps!");
    }
}

/// apo.b(amu, et, awt, Random) updateTick (1.12.2)
fn tick12(srv: &mut Server, x: i32, y: i32, z: i32) {
    let state = srv.world.get(x, y, z);
    if !is_cb(state >> 4) {
        return;
    }
    let mut c = tile(srv, x, y, z);
    let mode = mode_of(state >> 4);
    // ☃xxxxx = i(): j() 보다 먼저 읽은 conditionMet
    let met = c.boolean("conditionMet");
    match mode {
        Mode::Auto => {
            update_condition(srv, x, y, z, &mut c);
            if met {
                execute_chain(srv, x, y, z, &mut c);
            } else {
                if conditional(state) {
                    c.set("SuccessCount", Tag::Int(0));
                }
                if !store12(srv, x, y, z, c.clone(), false) {
                    return;
                }
            }
            // 연쇄가 이 칸 타일을 바꿨을 수 있다 — 지금 값으로 다시 본다
            let now = crate::tile::get_nbt(srv, x, y, z).unwrap_or(c);
            if now.boolean("powered") || now.boolean("auto") {
                crate::tick::schedule(srv, x, y, z, state >> 4, 1);
            }
        }
        Mode::Redstone => {
            if met {
                execute_chain(srv, x, y, z, &mut c);
            } else if conditional(state) {
                c.set("SuccessCount", Tag::Int(0));
                store12(srv, x, y, z, c, false);
            }
        }
        Mode::Sequence => {}
    }
    // ☃.d(☃, this) updateComparatorOutputLevel
    crate::redstone_diode::notify_comparators(srv, (x, y, z));
}

/// apo.a(awt, amu, et, aow, et) neighborChanged (1.12.2). powered = amu.y(et) isBlockPowered
pub fn neighbor12(srv: &mut Server, x: i32, y: i32, z: i32, powered: bool) {
    let state = srv.world.get(x, y, z);
    if !is_cb(state >> 4) {
        return;
    }
    let mut c = tile(srv, x, y, z);
    let was = c.boolean("powered");
    c.set("powered", Tag::Byte(powered as i8));
    if !was && !c.boolean("auto") && mode_of(state >> 4) != Mode::Sequence && powered {
        update_condition(srv, x, y, z, &mut c);
        crate::tick::schedule(srv, x, y, z, state >> 4, 1);
    }
    crate::tile::put_nbt(srv, x, y, z, c);
}

/// avm.b(boolean) setAuto: 꺼짐 → 켜짐 이고 powered 아니고 연쇄가 아니면 j() + 틱 예약
fn set_auto(srv: &Server, x: i32, y: i32, z: i32, c: &mut Compound, auto: bool) {
    let old = c.boolean("auto");
    c.set("auto", Tag::Byte(auto as i8));
    let id = srv.world.get(x, y, z) >> 4;
    if !old && auto && !c.boolean("powered") && is_cb(id) && mode_of(id) != Mode::Sequence {
        update_condition(srv, x, y, z, c);
        crate::tick::schedule(srv, x, y, z, id, 1);
    }
}

/// tile::read_tag_into 뒤 (avm.a(fy) 의 this.b(auto) 가 세계에 있는 타일이면 틱을 건다)
pub fn after_read12(srv: &mut Server, x: i32, y: i32, z: i32, before_auto: bool) {
    let Some(mut c) = crate::tile::get_nbt(srv, x, y, z).filter(|t| t.str("id") == "Control") else { return };
    let auto = c.boolean("auto");
    c.set("auto", Tag::Byte(before_auto as i8));
    set_auto(srv, x, y, z, &mut c, auto);
    crate::tile::put_nbt(srv, x, y, z, c);
}

/// apo.a(amu, et, awt, vp, aip) onBlockPlacedBy (1.12.2). BlockEntityTag 는 ItemBlock 이 먼저 넣는다
pub fn placed12(srv: &mut Server, x: i32, y: i32, z: i32, item: &crate::proto::Item, powered: bool) {
    let state = srv.world.get(x, y, z);
    if !is_cb(state >> 4) {
        return;
    }
    let mut c = tile(srv, x, y, z);
    // aip.t() hasDisplayName → amj.b(이름)
    if let Some(n) = item.tag.as_ref().and_then(|t| t.compound("display")).and_then(|d| d.get("Name")).and_then(|n| n.str()) {
        c.set("CustomName", Tag::Str(n.to_string()));
    }
    let has_bet = item.tag.as_ref().is_some_and(|t| t.compound("BlockEntityTag").is_some());
    if !has_bet {
        // amj.a(boolean) TrackOutput = sendCommandFeedback, avm.b(this == dd)
        c.set("TrackOutput", Tag::Byte(srv.level.rule_bool("sendCommandFeedback") as i8));
        set_auto(srv, x, y, z, &mut c, state >> 4 == CHAIN);
    }
    if mode_of(state >> 4) == Mode::Sequence {
        c.set("powered", Tag::Byte(powered as i8));
    }
    crate::tile::put_nbt(srv, x, y, z, c);
}

/// pa.a(lh) "MC|AutoCmd": x y z · 명령 · TrackOutput · 모드 이름(16) · 조건부 · 항상 켜짐
fn auto_cmd(srv: &mut Server, i: usize, data: &[u8]) {
    if !srv.props.command_blocks {
        return chat_key(srv, i, "advMode.notEnabled", &[]);
    }
    if !srv.players[i].creative() || crate::cmd_perm::op_level(srv, i) < 2 {
        return chat_key(srv, i, "advMode.notAllowed", &[]);
    }
    let mut b = crate::proto::Buf::new(data);
    let (Ok(x), Ok(y), Ok(z)) = (b.i32(), b.i32(), b.i32()) else { return };
    let Ok(cmd) = b.string(32767) else { return };
    let Ok(track) = b.bool() else { return };
    let Ok(mode) = b.string(16) else { return };
    // 정품 jar 의 열거 이름은 난독화된 a·b·c (avm.a.valueOf) — 문서에 흔한 SEQUENCE·AUTO·REDSTONE 도 받는다
    let mode = match mode.as_str() {
        "a" | "SEQUENCE" => Mode::Sequence,
        "b" | "AUTO" => Mode::Auto,
        "c" | "REDSTONE" => Mode::Redstone,
        _ => return,
    };
    let (Ok(cond), Ok(auto)) = (b.bool(), b.bool()) else { return };
    let state = srv.world.get(x, y, z);
    if !is_cb(state >> 4) {
        return;
    }
    let Some(mut c) = crate::tile::get_nbt(srv, x, y, z).filter(|t| t.str("id") == "Control") else { return };
    // 블록을 모드대로 바꾼다 (facing 유지, 조건부 = 받은 값), flag 2 — 이웃 알림 없이
    let id = match mode {
        Mode::Sequence => CHAIN,
        Mode::Auto => REPEATING,
        Mode::Redstone => BLOCK,
    };
    let ns = (id << 4) | facing(state) as u16 | if cond { 8 } else { 0 };
    srv.world.set(x, y, z, ns);
    // amj.a(String): Command, SuccessCount = 0
    c.set("Command", Tag::Str(cmd.clone()));
    c.set("SuccessCount", Tag::Int(0));
    c.set("TrackOutput", Tag::Byte(track as i8));
    if !track {
        c.remove("LastOutput");
    }
    set_auto(srv, x, y, z, &mut c, auto);
    save(srv, x, y, z, c);
    if !cmd.is_empty() {
        set_success(srv, i, &cmd);
    }
}

#[cfg(test)]
#[path = "commandblock12_tests.rs"]
mod tests12;
