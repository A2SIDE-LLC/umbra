//! ---- iscmd ---- 1.13+ 명령 (1.16.5 문법·번역 키). 정품 1.16.5 `dc` Commands 가 brigadier 디스패처에 거는 명령들을 옮긴다.
//! 어느 문법을 쓸지는 서버 버전 하나로 정한다 (정품과 같다 — 1.13 부터 Commands, 1.12 까지 CommandHandler): `SrvVer::brigadier()`.
//! 명령의 실제 효과(블록 놓기·주기·순간이동 …)는 이미 정품 대조를 거친 isrv 의 옛 명령 몸통을 속 명령(`ver::internal`)으로 불러 쓰고,
//! 문법·오류·성공 문구·돌려주는 값만 1.16.5 를 따른다. 대조한 정품 클래스는 명령마다 적었다.

pub mod args;
// ---- iscmd2 ---- 1.16.5 나머지 명령 (점수판·채팅·운영·세계)
pub mod c16c;
pub mod c16s;
pub mod c16w;
pub mod cmds;
pub mod data;
pub mod declare;
pub mod extra;
pub mod reader;
pub mod sel;
pub mod snbt;
pub mod tree;

use crate::cmd_sel::Target;
use crate::server::Server;
use reader::{s, CmdErr};
use serde_json::{json, Value};

/// CommandSource (db) 중 isrv 가 쓰는 칸
#[derive(Clone, Debug)]
pub struct Src {
    /// 보낸 플레이어 (권한·피드백을 받을 사람). execute as 로 바뀌지 않는다 — 정품도 원래 보낸 이(source)가 받는다
    pub me: Option<usize>,
    /// 실행 엔티티 (@s)
    pub ent: Option<Target>,
    pub pos: (f64, f64, f64),
    /// (x_rot 피치, y_rot 요)
    pub rot: (f32, f32),
    pub perm: i32,
    pub eyes: bool,
    pub silent: bool,
    pub stores: Vec<Store>,
    /// ---- rest165 ---- 출처 세계 (db.e getLevel — `execute in <차원>` 이 바꿈). None = 명령이 돌 때 끼워진 차원
    pub dim: Option<i32>,
}

#[derive(Clone, Debug)]
pub enum Store {
    /// (이름들, 목표, result?)
    Score(Vec<String>, String, bool),
    /// (그릇, 길, 꼴, 배율, result?)
    Data(data::Holder, data::NbtPath, &'static str, f64, bool),
    /// ---- iscmd2 ---- (보스 막대 id, max?, result?)
    Boss(String, bool, bool),
}

/// afm.g wrapDegrees
pub(crate) fn c16w_wrap(v: f32) -> f32 {
    let mut f = v % 360.0;
    if f >= 180.0 {
        f -= 360.0;
    }
    if f < -180.0 {
        f += 360.0;
    }
    f
}

impl Src {
    /// EntityAnchorArgument.Anchor.apply(source)
    pub fn anchored_pos(&self) -> (f64, f64, f64) {
        if self.eyes {
            if let Some(t) = self.ent {
                return (self.pos.0, self.pos.1 + eye_height(t), self.pos.2);
            }
        }
        self.pos
    }
}

fn eye_height(t: Target) -> f64 {
    match t {
        // 서 있는 플레이어 1.62 (웅크리기 1.27 — 미확인: isrv 1.8 플레이어는 1.54)
        Target::Player(_) => 1.62,
        _ => 0.85,
    }
}

thread_local! {
    /// 시험 전용: 1.13 이상 SrvVer 갈래가 생기기 전 brigadier 길을 켠다
    static FORCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn force<T>(f: impl FnOnce() -> T) -> T {
    let old = FORCE.with(|c| c.replace(true));
    let r = f();
    FORCE.with(|c| c.set(old));
    r
}

/// 이 서버가 brigadier 문법인가 (1.13 이상)
pub fn on(srv: &Server) -> bool {
    srv.props.ver.brigadier() || FORCE.with(|c| c.get())
}

/// ResultConsumer: 출처에 걸린 store 콜백 (wx.a storeValue / storeData)
pub fn complete(srv: &mut Server, src: &Src, ok: bool, v: i32) {
    for st in &src.stores {
        match st {
            Store::Score(names, obj, result) => {
                let val = if *result { v } else { ok as i32 };
                for n in names {
                    crate::scoreboard::set_value(srv, n, obj, val);
                }
            }
            Store::Boss(id, max, result) => {
                let val = if *result { v } else { ok as i32 };
                c16w::store_boss(srv, id, *max, val);
            }
            Store::Data(h, path, kind, scale, result) => {
                let val = if *result { v } else { ok as i32 } as f64 * scale;
                let tag = match *kind {
                    "byte" => crate::nbt::Tag::Byte(val.floor() as i64 as i8),
                    "short" => crate::nbt::Tag::Short(val.floor() as i64 as i16),
                    "int" => crate::nbt::Tag::Int(val.floor() as i64 as i32),
                    "long" => crate::nbt::Tag::Long(val.floor() as i64),
                    "float" => crate::nbt::Tag::Float(val as f32),
                    _ => crate::nbt::Tag::Double(val),
                };
                if let Ok(c) = h.get(srv) {
                    let mut root = crate::nbt::Tag::Compound(c);
                    if path.set(&mut root, &tag).is_ok() {
                        if let crate::nbt::Tag::Compound(c) = root {
                            let _ = h.set(srv, c);
                        }
                    }
                }
            }
        }
    }
}

/// Entity.getDisplayName() (1.16 aqa / bft) — 플레이어 팀 꾸밈은 iscmd2 에서 넣음, 몹의 팀 꾸밈은 미확인(빠짐)
pub fn name_comp(srv: &Server, t: Target) -> Value {
    let uuid = t.uuid_name(srv);
    match t {
        Target::Player(i) => {
            let n = &srv.players[i].name;
            // ---- iscmd2 ---- 팀이 있으면 ddl.a 꾸밈 (c16s::team_name) 위에 단다
            let mut c = c16s::team_name(srv, n, json!({"text": n})).unwrap_or_else(|| json!({"text": n}));
            c["insertion"] = json!(n);
            c["clickEvent"] = json!({"action": "suggest_command", "value": format!("/tell {n} ")});
            c["hoverEvent"] = json!({"action": "show_entity", "contents": {"type": "minecraft:player", "id": uuid, "name": {"text": n}}});
            c
        }
        _ => {
            let ty = sel::type16(srv, t);
            let custom = match t {
                Target::Mob(i) => srv.mobs.list[i].custom_name.clone(),
                _ => String::new(),
            };
            let name = if custom.is_empty() { json!({"translate": format!("entity.{}", ty.replacen(':', ".", 1))}) } else { json!({"text": custom}) };
            let mut c = name.clone();
            c["insertion"] = json!(uuid);
            c["hoverEvent"] = json!({"action": "show_entity", "contents": {"type": ty, "id": uuid, "name": name}});
            c
        }
    }
}

/// CommandSource.getDisplayName (보낸 이): 플레이어면 그 이름 성분, 콘솔이면 "Server"
pub fn src_name(srv: &Server, src: &Src) -> Value {
    match src.ent {
        Some(t) => name_comp(srv, t),
        None => json!({"text": "Server"}),
    }
}

/// sendFailure 꼴로 (dc.a performCommand 의 catch 두 갈래)
fn fail_lines(e: &CmdErr, label: &str) -> Vec<String> {
    let mut out = vec![format!("{}E{}", crate::cmd_tr::TAG, json!({"text": "", "extra": [e.msg], "color": "red"}))];
    if let Some((input, cursor)) = &e.ctx {
        let chars: Vec<char> = input.chars().collect();
        let i = (*cursor).min(chars.len());
        let mut extra: Vec<Value> = Vec::new();
        if i > 10 {
            extra.push(json!({"text": "..."}));
        }
        extra.push(json!({"text": chars[i.saturating_sub(10)..i].iter().collect::<String>()}));
        if i < chars.len() {
            extra.push(json!({"text": chars[i..].iter().collect::<String>(), "underlined": true, "color": "red"}));
        }
        extra.push(json!({"translate": "command.context.here", "italic": true, "color": "red"}));
        let c = json!({"text": "", "extra": extra, "color": "gray", "clickEvent": {"action": "suggest_command", "value": format!("/{label}")}});
        out.push(format!("{}E{}", crate::cmd_tr::TAG, json!({"text": "", "extra": [c], "color": "red"})));
    }
    out
}

pub fn src_of(srv: &Server, me: Option<usize>, pos: (f64, f64, f64)) -> Src {
    let perm = match me {
        Some(i) => crate::cmd_perm::op_level(srv, i).max(0),
        None => 4,
    };
    let rot = me.map_or((0.0, 0.0), |i| (srv.players[i].pitch, srv.players[i].yaw));
    Src { me, ent: me.map(Target::Player), pos, rot, perm, eyes: false, silent: false, stores: vec![], dim: None }
}

/// dc.a(db, String) performCommand. `line` 은 앞 '/' 를 뗀 것. 플레이어가 친 것은 정품 입력에 '/' 가 붙어 있다 (커서가 하나 밀린다)
pub fn run(srv: &mut Server, me: Option<usize>, line: &str, pos: (f64, f64, f64)) -> Vec<String> {
    let src = src_of(srv, me, pos);
    run_src(srv, line, src, me.is_some())
}

pub fn run_src(srv: &mut Server, line: &str, src: Src, slash: bool) -> Vec<String> {
    let input = if slash { format!("/{line}") } else { line.to_string() };
    let t = cmds::tree();
    let mut r = reader::Reader::new(&input);
    if slash {
        r.skip();
    }
    let p = tree::parse_from(t, srv, r, src.clone());
    let mut out = Vec::new();
    srv.stat_ran = true;
    match tree::execute(srv, p, &mut out) {
        Ok(v) => {
            srv.stat_success = Some((v > 0) as i32);
            srv.stat_query = Some(v);
        }
        Err(e) => {
            srv.stat_success = Some(0);
            if !src.silent {
                out.extend(fail_lines(&e, line));
            }
        }
    }
    out
}

/// 피드백: sendSuccess(c, true) = notify (옛 N0 길 — 다른 op 에게 chat.type.admin), false = 보낸 이에게만
pub fn ok(out: &mut Vec<String>, src: &Src, c: Value, broadcast: bool) {
    if src.silent {
        return;
    }
    if broadcast {
        out.push(format!("{}N0{}", crate::cmd_tr::TAG, c));
    } else {
        out.push(crate::cmd_tr::direct(c));
    }
}

pub fn tr(key: &str, a: &[Value]) -> Value {
    reader::tr(key, a)
}

pub fn sv(v: impl ToString) -> Value {
    s(v)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
