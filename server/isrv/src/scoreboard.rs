//! 점수판 (정품 auo Scoreboard, auk ScoreObjective, aum Score, aup ServerScoreboard).
//! 저장은 세계 폴더 `data/scoreboard.dat` (정품 aup.b(dn) 형식: Objectives/PlayerScores/Teams/DisplaySlots).
//! 정품과 다른 점: 팀(teams) 명령은 아직 없다. 기준(criteria)별 자동 점수 갱신(health·deathCount …)은 하지 않는다.

use crate::cmd_tr as tr;
use crate::nbt::{self, Compound, Tag};
use crate::proto::Out;
use crate::server::Server;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Objective {
    pub name: String,
    pub criteria: String,
    pub display: String,
    pub render: String,
}

#[derive(Clone, Debug)]
pub struct Score {
    pub player: String,
    pub objective: String,
    pub value: i32,
    /// aum.f — trigger 잠금 (aum.g()). 새 점수는 거짓
    pub locked: bool,
    /// aum.g — 새로 만든 점수: 다음 aum.c(int) 는 값이 같아도 알린다
    pub fresh: bool,
}

/// aul Team — 이름·표시 이름·접두/접미·색·친선 피해·투명 보임·이름표/사망 메시지 보임·소속
#[derive(Clone, Debug)]
pub struct Team {
    pub name: String,
    pub display: String,
    pub prefix: String,
    pub suffix: String,
    /// a(EnumChatFormatting).b() — -1 = reset
    pub color: i8,
    pub friendly_fire: bool,
    pub see_friendly_invisibles: bool,
    pub nametag: String,
    pub death_message: String,
    /// ---- isrv12c ---- 1.12 bhm.a 충돌 규칙 (always·never·pushOtherTeams·pushOwnTeam)
    pub collision: String,
    pub players: Vec<String>,
}

impl Team {
    pub fn new(name: &str) -> Team {
        Team {
            name: name.into(),
            display: name.into(),
            prefix: String::new(),
            suffix: String::new(),
            color: -1,
            friendly_fire: true,
            see_friendly_invisibles: true,
            nametag: "always".into(),
            death_message: "always".into(),
            collision: "always".into(),
            players: Vec::new(),
        }
    }
    /// aul.k(): 1 = 친선 피해, 2 = 투명 보임
    pub fn flags(&self) -> i8 {
        (self.friendly_fire as i8) | ((self.see_friendly_invisibles as i8) << 1)
    }
}

#[derive(Default, Debug, Clone)]
pub struct Scoreboard {
    pub objectives: Vec<Objective>,
    pub scores: Vec<Score>,
    pub teams: Vec<Team>,
    pub display: [Option<String>; 19],
}

/// auu 기준 이름 (1.8.9)
pub const CRITERIA: &[&str] = &[
    "dummy", "trigger", "deathCount", "playerKillCount", "totalKillCount", "health", "teamkill.black", "teamkill.dark_blue", "teamkill.dark_green", "teamkill.dark_aqua",
    "teamkill.dark_red", "teamkill.dark_purple", "teamkill.gold", "teamkill.gray", "teamkill.dark_gray", "teamkill.blue", "teamkill.green", "teamkill.aqua", "teamkill.red",
    "teamkill.light_purple", "teamkill.yellow", "teamkill.white", "killedByTeam.black", "killedByTeam.dark_blue", "killedByTeam.dark_green", "killedByTeam.dark_aqua",
    "killedByTeam.dark_red", "killedByTeam.dark_purple", "killedByTeam.gold", "killedByTeam.gray", "killedByTeam.dark_gray", "killedByTeam.blue", "killedByTeam.green",
    "killedByTeam.aqua", "killedByTeam.red", "killedByTeam.light_purple", "killedByTeam.yellow", "killedByTeam.white",
];

/// auo.h() 표시 자리 이름 (탭완성)
pub const SLOTS: &[&str] = &[
    "list", "sidebar", "belowName", "sidebar.team.black", "sidebar.team.dark_blue", "sidebar.team.dark_green", "sidebar.team.dark_aqua", "sidebar.team.dark_red",
    "sidebar.team.dark_purple", "sidebar.team.gold", "sidebar.team.gray", "sidebar.team.dark_gray", "sidebar.team.blue", "sidebar.team.green", "sidebar.team.aqua", "sidebar.team.red",
    "sidebar.team.light_purple", "sidebar.team.yellow", "sidebar.team.white",
];

const COLOR_NAMES: [&str; 16] = ["black", "dark_blue", "dark_green", "dark_aqua", "dark_red", "dark_purple", "gold", "gray", "dark_gray", "blue", "green", "aqua", "red", "light_purple", "yellow", "white"];

/// auo.b(int) 표시 자리 이름
pub fn slot_name(i: usize) -> Option<String> {
    match i {
        0 => Some("list".into()),
        1 => Some("sidebar".into()),
        2 => Some("belowName".into()),
        3..=18 => Some(format!("sidebar.team.{}", COLOR_NAMES[i - 3])),
        _ => None,
    }
}

/// EnumChatFormatting 이름 → 색 번호 (a.b(String))
fn color_id(s: &str) -> Option<i8> {
    let n = s.to_ascii_lowercase();
    COLOR_NAMES.iter().position(|c| *c == n).map(|i| i as i8)
}

/// auo.i(String) → 0..18 (모르면 -1)
pub fn slot_id(s: &str) -> Option<usize> {
    if s.eq_ignore_ascii_case("list") {
        return Some(0);
    }
    if s.eq_ignore_ascii_case("sidebar") {
        return Some(1);
    }
    if s.eq_ignore_ascii_case("belowName") {
        return Some(2);
    }
    // "sidebar.team." 은 대소문자 그대로, 색은 a.b(String) 이고 번호(b())가 0 이상인 것
    if let Some(c) = s.strip_prefix("sidebar.team.") {
        return team_color(c).filter(|i| *i >= 0).map(|i| i as usize + 3);
    }
    None
}

impl Scoreboard {
    pub fn objective(&self, name: &str) -> Option<&Objective> {
        self.objectives.iter().find(|o| o.name == name)
    }
    pub fn objective_mut(&mut self, name: &str) -> Option<&mut Objective> {
        self.objectives.iter_mut().find(|o| o.name == name)
    }
    /// auu.b() readOnly = 기준이 health (aut)
    pub fn read_only(&self, name: &str) -> bool {
        self.objective(name).is_some_and(|o| read_only_criteria(&o.criteria))
    }
    pub fn score(&self, player: &str, objective: &str) -> Option<&Score> {
        self.scores.iter().find(|s| s.player == player && s.objective == objective)
    }
    pub fn score_mut(&mut self, player: &str, objective: &str) -> Option<&mut Score> {
        self.scores.iter_mut().find(|s| s.player == player && s.objective == objective)
    }
    /// auo.c(String, auk): 없으면 만든다
    pub fn ensure_score(&mut self, player: &str, objective: &str) -> &mut Score {
        if let Some(i) = self.scores.iter().position(|s| s.player == player && s.objective == objective) {
            return &mut self.scores[i];
        }
        self.scores.push(Score { player: player.to_string(), objective: objective.to_string(), value: 0, locked: false, fresh: true });
        self.scores.last_mut().unwrap()
    }
    pub fn remove_objective(&mut self, name: &str) {
        self.objectives.retain(|o| o.name != name);
        self.scores.retain(|s| s.objective != name);
        for d in &mut self.display {
            if d.as_deref() == Some(name) {
                *d = None;
            }
        }
    }
    pub fn reset_scores(&mut self, player: &str, objective: Option<&str>) {
        self.scores.retain(|s| !(s.player == player && objective.is_none_or(|o| s.objective == o)));
    }
    pub fn team(&self, name: &str) -> Option<&Team> {
        self.teams.iter().find(|t| t.name == name)
    }
    pub fn team_mut(&mut self, name: &str) -> Option<&mut Team> {
        self.teams.iter_mut().find(|t| t.name == name)
    }
    /// aul.d(String) = 접두 + 이름 + 접미
    pub fn decorate(&self, player: &str) -> String {
        match self.teams.iter().find(|t| t.players.iter().any(|p| p == player)) {
            Some(t) => format!("{}{}{}", t.prefix, player, t.suffix),
            None => player.to_string(),
        }
    }
    /// auo.f(String): 그 사람의 팀 이름
    pub fn team_of(&self, player: &str) -> Option<&str> {
        self.teams.iter().find(|t| t.players.iter().any(|p| p == player)).map(|t| t.name.as_str())
    }
    /// auo.a(String, String) join
    pub fn team_join(&mut self, player: &str, team: &str) -> bool {
        self.team_leave_all(player);
        match self.team_mut(team) {
            Some(t) => {
                if !t.players.iter().any(|p| p == player) {
                    t.players.push(player.to_string());
                }
                true
            }
            None => false,
        }
    }
    /// auo.f(String) leave (한 팀에서만)
    pub fn team_leave(&mut self, player: &str) -> Option<String> {
        for t in &mut self.teams {
            if let Some(i) = t.players.iter().position(|p| p == player) {
                t.players.remove(i);
                return Some(t.name.clone());
            }
        }
        None
    }
    pub fn team_leave_all(&mut self, player: &str) -> Option<String> {
        self.team_leave(player)
    }

    pub fn players(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for s in &self.scores {
            if !v.contains(&s.player) {
                v.push(s.player.clone());
            }
        }
        v
    }
}

pub fn path(dir: &std::path::Path) -> PathBuf {
    dir.join("data").join("scoreboard.dat")
}

/// aup.a(dn) readFromNBT
pub fn load(dir: &std::path::Path) -> Scoreboard {
    let mut sb = Scoreboard::default();
    let Ok(bytes) = std::fs::read(path(dir)) else { return sb };
    let Ok(root) = nbt::read_gzip(&bytes) else { return sb };
    for t in root.list("Objectives") {
        let Some(c) = t.compound() else { continue };
        let name = c.str("Name").chars().take(16).collect::<String>();
        if name.is_empty() {
            continue;
        }
        let criteria = c.str("CriteriaName").to_string();
        if !is_criteria(&criteria) {
            continue;
        }
        let display = if c.has("DisplayName") { c.str("DisplayName").to_string() } else { name.clone() };
        let render = if c.has("RenderType") { c.str("RenderType").to_string() } else { "integer".into() };
        sb.objectives.push(Objective { name, criteria, display, render });
    }
    for t in root.list("PlayerScores") {
        let Some(c) = t.compound() else { continue };
        let player: String = c.str("Name").chars().take(40).collect();
        let objective = c.str("Objective").to_string();
        if sb.objective(&objective).is_none() {
            continue;
        }
        sb.scores.push(Score { player, objective, value: c.int("Score") as i32, locked: c.boolean("Locked"), fresh: false });
    }
    for t in root.list("Teams") {
        let Some(c) = t.compound() else { continue };
        let name: String = c.str("Name").chars().take(16).collect();
        if name.is_empty() {
            continue;
        }
        let mut team = Team::new(&name);
        if c.has("DisplayName") {
            team.display = c.str("DisplayName").chars().take(32).collect();
        }
        if c.has("TeamColor") {
            team.color = color_id(c.str("TeamColor")).unwrap_or(-1);
        }
        team.prefix = c.str("Prefix").to_string();
        team.suffix = c.str("Suffix").to_string();
        team.friendly_fire = c.boolean("AllowFriendlyFire");
        team.see_friendly_invisibles = c.boolean("SeeFriendlyInvisibles");
        if c.has("NameTagVisibility") {
            team.nametag = c.str("NameTagVisibility").to_string();
        }
        if c.has("DeathMessageVisibility") {
            team.death_message = c.str("DeathMessageVisibility").to_string();
        }
        // ---- isrv12c ---- bhl: CollisionRule (모르는 이름이면 그대로 always)
        if c.has("CollisionRule") && COLLISION_RULES.contains(&c.str("CollisionRule")) {
            team.collision = c.str("CollisionRule").to_string();
        }
        for p in c.list("Players") {
            if let Some(n) = p.str() {
                team.players.push(n.to_string());
            }
        }
        sb.teams.push(team);
    }
    if let Some(d) = root.compound("DisplaySlots") {
        for i in 0..19 {
            if let Some(Tag::Str(s)) = d.get(&format!("slot_{i}")) {
                if sb.objective(s).is_some() {
                    sb.display[i] = Some(s.clone());
                }
            }
        }
    }
    sb
}

/// aup.b(dn) writeToNBT
pub fn save(dir: &std::path::Path, sb: &Scoreboard) -> std::io::Result<()> {
    let mut root = Compound::new();
    let mut objs = Vec::new();
    for o in &sb.objectives {
        let mut c = Compound::new();
        c.set("Name", Tag::Str(o.name.clone()));
        c.set("CriteriaName", Tag::Str(o.criteria.clone()));
        c.set("DisplayName", Tag::Str(o.display.clone()));
        c.set("RenderType", Tag::Str(o.render.clone()));
        objs.push(Tag::Compound(c));
    }
    root.set("Objectives", Tag::List(10, objs));
    let mut scores = Vec::new();
    for s in &sb.scores {
        if sb.objective(&s.objective).is_none() {
            continue;
        }
        let mut c = Compound::new();
        c.set("Name", Tag::Str(s.player.clone()));
        c.set("Objective", Tag::Str(s.objective.clone()));
        c.set("Score", Tag::Int(s.value));
        c.set("Locked", Tag::Byte(s.locked as i8));
        scores.push(Tag::Compound(c));
    }
    root.set("PlayerScores", Tag::List(10, scores));
    let mut teams = Vec::new();
    for t in &sb.teams {
        let mut c = Compound::new();
        c.set("Name", Tag::Str(t.name.clone()));
        c.set("DisplayName", Tag::Str(t.display.clone()));
        if t.color >= 0 {
            c.set("TeamColor", Tag::Str(COLOR_NAMES[t.color as usize].to_string()));
        }
        c.set("Prefix", Tag::Str(t.prefix.clone()));
        c.set("Suffix", Tag::Str(t.suffix.clone()));
        c.set("AllowFriendlyFire", Tag::Byte(t.friendly_fire as i8));
        c.set("SeeFriendlyInvisibles", Tag::Byte(t.see_friendly_invisibles as i8));
        c.set("NameTagVisibility", Tag::Str(t.nametag.clone()));
        c.set("DeathMessageVisibility", Tag::Str(t.death_message.clone()));
        // ---- isrv12c ---- 1.12 서버만 (1.8.9 scoreboard.dat 모양 그대로)
        if crate::ver::current().v19() {
            c.set("CollisionRule", Tag::Str(t.collision.clone()));
        }
        c.set("Players", Tag::List(8, t.players.iter().map(|p| Tag::Str(p.clone())).collect()));
        teams.push(Tag::Compound(c));
    }
    root.set("Teams", Tag::List(10, teams));
    let mut d = Compound::new();
    let mut any = false;
    for i in 0..19 {
        if let Some(o) = &sb.display[i] {
            d.set(&format!("slot_{i}"), Tag::Str(o.clone()));
            any = true;
        }
    }
    if any {
        root.set("DisplaySlots", Tag::Compound(d));
    }
    let p = path(dir);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)?;
    }
    nbt::save_gzip_file(&p, &root)
}

// ───────── 패킷 (S3B/S3C/S3D) ─────────

pub fn objective_packet(o: &Objective, action: i8) -> Out {
    let mut p = Out::id(0x3B);
    p.string(&o.name).i8(action);
    if action != 1 {
        p.string(&o.display).string(&o.render);
    }
    p
}

/// S3C UpdateScore (정품 `hs.b(em)`): 이름, 동작(Enum → VarInt), 목표, 지우기가 아니면 점수 **VarInt**(`em.b(int)`).
/// 예전에는 점수를 i32 로 써서 정품 클라가 "패킷이 예상보다 길다"로 끊겼다 (cmp1030 S1).
pub fn score_packet(player: &str, objective: &str, action: i8, value: i32) -> Out {
    let mut p = Out::id(0x3C);
    p.string(player).i8(action).string(objective);
    if action != 1 {
        p.varint(value);
    }
    p
}

pub fn display_packet(slot: usize, objective: &str) -> Out {
    let mut p = Out::id(0x3D);
    p.u8(slot as u8).string(objective);
    p
}

/// 들어온 사람에게 지금 점수판 전부
pub fn send_all_to(srv: &Server, i: usize) {
    for o in &srv.scoreboard.objectives {
        srv.players[i].conn.send(objective_packet(o, 0));
    }
    for s in &srv.scoreboard.scores {
        srv.players[i].conn.send(score_packet(&s.player, &s.objective, 0, s.value));
    }
    for (k, d) in srv.scoreboard.display.iter().enumerate() {
        if let Some(o) = d {
            srv.players[i].conn.send(display_packet(k, o));
        }
    }
    for t in &srv.scoreboard.teams {
        srv.players[i].conn.send(team_packet(t, 0));
    }
}

/// hr(aul, 0|1|2) — S3E 팀 만들기/지우기/정보
pub fn team_packet(t: &Team, mode: i8) -> Out {
    let mut p = Out::id(0x3E);
    p.string(&t.name).i8(mode);
    if mode == 0 || mode == 2 {
        p.string(&t.display).string(&t.prefix).string(&t.suffix);
        p.i8(t.flags()).string(&t.nametag).i8(t.color);
    }
    if mode == 0 {
        p.varint(t.players.len() as i32);
        for pl in &t.players {
            p.string(pl);
        }
    }
    // ---- isrv12c ---- 1.12 서버: 끝에 충돌 규칙 (v1122::wire 가 kl 자리로 옮김)
    if (mode == 0 || mode == 2) && crate::ver::current().v19() {
        p.string(&t.collision);
    }
    p
}

/// ---- isrv12c ---- bhm.a 이름 (등록 순서)
pub const COLLISION_RULES: [&str; 4] = ["always", "never", "pushOtherTeams", "pushOwnTeam"];

/// hr(aul, players, 3|4) — S3E 팀에 사람 넣기/빼기
pub fn team_players_packet(name: &str, players: &[String], mode: i8) -> Out {
    let mut p = Out::id(0x3E);
    p.string(name).i8(mode);
    p.varint(players.len() as i32);
    for pl in players {
        p.string(pl);
    }
    p
}


// ───────── 명령 (/scoreboard) — 정품 bc ─────────

/// i.e(sender, text): 플레이어 하나 → 이름, 엔티티 하나 → UUID, 선택자가 아니면 글자 그대로, 맞는 게 없는 선택자는 엔티티 오류
fn take_name(srv: &Server, me: Option<usize>, src: (f64, f64, f64), text: &str) -> Result<String, String> {
    if let Ok(v) = crate::cmd_sel::players(srv, me, src, text) {
        if v.len() == 1 {
            return Ok(srv.players[v[0]].name.clone());
        }
    }
    match crate::cmd_sel::one_entity(srv, me, src, text) {
        Ok(t) => Ok(t.uuid_name(srv)),
        Err(e) if crate::cmd_sel::is_selector(text) => Err(e),
        Err(_) => Ok(text.to_string()),
    }
}

/// i.d(sender, text): 플레이어 이름, 아니면 (선택자가 아닐 때) 글자 그대로
fn take_player_name(srv: &Server, me: Option<usize>, src: (f64, f64, f64), text: &str) -> Result<String, String> {
    match crate::cmd_sel::one_player(srv, me, src, text) {
        Ok(i) => Ok(srv.players[i].name.clone()),
        Err(e) if crate::cmd_sel::is_selector(text) => Err(e),
        Err(_) => Ok(text.to_string()),
    }
}

fn eq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// bc.b(String[], int) isUsernameIndex
fn user_index(a: &[&str], i: usize) -> bool {
    if !eq(a[0], "players") {
        eq(a[0], "teams") && i == 2
    } else if a.len() > 1 && eq(a[1], "operation") {
        i == 2 || i == 5
    } else {
        i == 2
    }
}

pub fn command(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    // bc.b(m, args): 이름 자리의 `*` 하나 → 점수판의 모든 이름(auo.d())으로 바꿔 가며. 실패는 빨강 직접 줄로.
    let mut star = None;
    for i in 0..a.len() {
        if user_index(a, i) && a[i] == "*" {
            if star.is_some() {
                return vec![tr::err("commands.scoreboard.noMultiWildcard", &[])];
            }
            star = Some(i);
        }
    }
    if let Some(idx) = star {
        let names = holders(&srv.scoreboard);
        let mut ok = 0;
        let mut out = Vec::new();
        for n in names {
            let mut v: Vec<String> = a.iter().map(|s| s.to_string()).collect();
            v[idx] = n;
            let refs: Vec<&str> = v.iter().map(|s| s.as_str()).collect();
            let lines = command_inner(srv, me, src, &refs);
            if crate::cmd::failed(&lines) {
                out.extend(lines.iter().map(|l| tr::err_to_direct(l)));
            } else {
                ok += 1;
                out.extend(lines);
            }
        }
        crate::cmd::set_count(srv, 1, ok);
        if ok == 0 {
            out.push(tr::usage("commands.scoreboard.allMatchesFailed"));
        }
        return out;
    }
    command_inner(srv, me, src, a)
}

/// auo.d(): 점수가 있는 이름들 (HashMap 열쇠 순서)
fn holders(sb: &Scoreboard) -> Vec<String> {
    let mut v = sb.players();
    tr::java_hash_order(&mut v, |s| s.as_str());
    v
}

fn command_inner(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    let r = if a.is_empty() {
        Err(tr::usage("commands.scoreboard.usage"))
    } else if eq(a[0], "objectives") {
        objectives(srv, a)
    } else if eq(a[0], "players") {
        players_cmd(srv, me, src, a)
    } else if eq(a[0], "teams") {
        teams_cmd(srv, me, src, a)
    } else {
        Err(tr::usage("commands.scoreboard.usage"))
    };
    match r {
        Ok(v) => v,
        Err(e) => vec![e],
    }
}

type R = Result<Vec<String>, String>;

/// bc.a(String, boolean readOnly) — 없으면 objectiveNotFound, 읽기 전용이면 objectiveReadOnly
fn objective_checked(sb: &Scoreboard, name: &str, readonly: bool) -> Result<Objective, String> {
    let Some(o) = sb.objective(name) else { return Err(tr::err("commands.scoreboard.objectiveNotFound", &[tr::s(name)])) };
    if readonly && read_only_criteria(&o.criteria) {
        return Err(tr::err("commands.scoreboard.objectiveReadOnly", &[tr::s(name)]));
    }
    Ok(o.clone())
}

/// bc.e(String) — teamNotFound
fn team_checked(sb: &Scoreboard, name: &str) -> Result<Team, String> {
    sb.team(name).cloned().ok_or_else(|| tr::err("commands.scoreboard.teamNotFound", &[tr::s(name)]))
}

fn objectives(srv: &mut Server, a: &[&str]) -> R {
    if a.len() == 1 {
        return Err(tr::usage("commands.scoreboard.objectives.usage"));
    }
    if eq(a[1], "list") {
        // bc.d(m)
        if srv.scoreboard.objectives.is_empty() {
            return Err(tr::err("commands.scoreboard.objectives.list.empty", &[]));
        }
        let mut objs = srv.scoreboard.objectives.clone();
        tr::java_hash_order(&mut objs, |o| o.name.as_str());
        let mut out = vec![tr::direct_colored("commands.scoreboard.objectives.list.count", &[tr::s(objs.len())], "dark_green")];
        for o in &objs {
            out.push(tr::direct(tr::tr("commands.scoreboard.objectives.list.entry", &[tr::s(&o.name), tr::s(&o.display), tr::s(&o.criteria)])));
        }
        Ok(out)
    } else if eq(a[1], "add") {
        if a.len() < 4 {
            return Err(tr::usage("commands.scoreboard.objectives.add.usage"));
        }
        // bc.b(m, args, 2)
        let (name, criteria) = (a[2], a[3]);
        if !is_criteria(criteria) {
            return Err(tr::usage_with("commands.scoreboard.objectives.add.wrongType", &[tr::s(criteria)]));
        }
        if srv.scoreboard.objective(name).is_some() {
            return Err(tr::err("commands.scoreboard.objectives.add.alreadyExists", &[tr::s(name)]));
        }
        if tr::jlen(name) > 16 {
            return Err(tr::err("commands.scoreboard.objectives.add.tooLong", &[tr::s(name), tr::s(16)]));
        }
        if name.is_empty() {
            return Err(tr::usage("commands.scoreboard.objectives.add.usage"));
        }
        let mut display = name.to_string();
        if a.len() > 4 {
            let d = a[4..].join(" ");
            if tr::jlen(&d) > 32 {
                return Err(tr::err("commands.scoreboard.objectives.add.displayTooLong", &[tr::s(&d), tr::s(32)]));
            }
            if !d.is_empty() {
                display = d;
            }
        }
        let render = if criteria == "health" { "hearts" } else { "integer" };
        let o = Objective { name: name.into(), criteria: criteria.into(), display, render: render.into() };
        srv.scoreboard.objectives.push(o.clone());
        srv.broadcast(objective_packet(&o, 0));
        Ok(vec![tr::ok("commands.scoreboard.objectives.add.success", &[tr::s(name)])])
    } else if eq(a[1], "remove") {
        if a.len() != 3 {
            return Err(tr::usage("commands.scoreboard.objectives.remove.usage"));
        }
        // bc.h(m, String)
        let name = a[2];
        objective_checked(&srv.scoreboard, name, false)?;
        srv.scoreboard.remove_objective(name);
        let mut p = Out::id(0x3B);
        p.string(name).i8(1);
        srv.broadcast(p);
        for (k, d) in srv.scoreboard.display.clone().iter().enumerate() {
            if d.is_none() {
                let mut q = Out::id(0x3D);
                q.u8(k as u8).string("");
                srv.broadcast(q);
            }
        }
        Ok(vec![tr::ok("commands.scoreboard.objectives.remove.success", &[tr::s(name)])])
    } else if eq(a[1], "setdisplay") {
        if a.len() != 3 && a.len() != 4 {
            return Err(tr::usage("commands.scoreboard.objectives.setdisplay.usage"));
        }
        // bc.j: 목표 확인이 자리 확인보다 먼저
        let obj = if a.len() == 4 { Some(objective_checked(&srv.scoreboard, a[3], false)?) } else { None };
        let Some(slot) = slot_id(a[2]) else {
            return Err(tr::err("commands.scoreboard.objectives.setdisplay.invalidSlot", &[tr::s(a[2])]));
        };
        let slot_s = slot_name(slot).unwrap_or_default();
        match obj {
            Some(o) => {
                srv.scoreboard.display[slot] = Some(o.name.clone());
                srv.broadcast(display_packet(slot, &o.name));
                Ok(vec![tr::ok("commands.scoreboard.objectives.setdisplay.successSet", &[tr::s(slot_s), tr::s(&o.name)])])
            }
            None => {
                srv.scoreboard.display[slot] = None;
                let mut p = Out::id(0x3D);
                p.u8(slot as u8).string("");
                srv.broadcast(p);
                Ok(vec![tr::ok("commands.scoreboard.objectives.setdisplay.successCleared", &[tr::s(slot_s)])])
            }
        }
    } else {
        Err(tr::usage("commands.scoreboard.objectives.usage"))
    }
}

fn name_len(who: &str) -> Result<(), String> {
    if tr::jlen(who) > 40 {
        return Err(tr::err("commands.scoreboard.players.name.tooLong", &[tr::s(who), tr::s(40)]));
    }
    Ok(())
}

fn players_cmd(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> R {
    if a.len() == 1 {
        return Err(tr::usage("commands.scoreboard.players.usage"));
    }
    let sub = a[1];
    if eq(sub, "list") {
        if a.len() > 3 {
            return Err(tr::usage("commands.scoreboard.players.list.usage"));
        }
        // bc.k
        if a.len() == 3 {
            let who = take_name(srv, me, src, a[2])?;
            let list: Vec<(i32, String, String)> = srv
                .scoreboard
                .scores
                .iter()
                .filter(|s| s.player == who)
                .map(|s| {
                    let o = srv.scoreboard.objective(&s.objective);
                    (s.value, o.map(|o| o.display.clone()).unwrap_or_default(), s.objective.clone())
                })
                .collect();
            crate::cmd::set_query(srv, list.len() as i32);
            if list.is_empty() {
                return Err(tr::err("commands.scoreboard.players.list.player.empty", &[tr::s(&who)]));
            }
            let mut out = vec![tr::direct_colored("commands.scoreboard.players.list.player.count", &[tr::s(list.len()), tr::s(&who)], "dark_green")];
            // Map<auk, aum> 은 auk 객체 해시 순서라 옮길 수 없다 — 만든 순서 (미확인)
            for (v, disp, obj) in list {
                out.push(tr::direct(tr::tr("commands.scoreboard.players.list.player.entry", &[tr::s(v), tr::s(disp), tr::s(obj)])));
            }
            Ok(out)
        } else {
            let p = holders(&srv.scoreboard);
            crate::cmd::set_query(srv, p.len() as i32);
            if p.is_empty() {
                return Err(tr::err("commands.scoreboard.players.list.empty", &[]));
            }
            Ok(vec![
                tr::direct_colored("commands.scoreboard.players.list.count", &[tr::s(p.len())], "dark_green"),
                tr::direct(serde_json::json!({ "text": tr::join_and(&p) })),
            ])
        }
    } else if eq(sub, "add") || eq(sub, "remove") || eq(sub, "set") {
        if a.len() < 5 {
            let k = if eq(sub, "add") { "add" } else if eq(sub, "remove") { "remove" } else { "set" };
            return Err(tr::usage(&format!("commands.scoreboard.players.{k}.usage")));
        }
        // bc.l
        let who = take_name(srv, me, src, a[2])?;
        name_len(&who)?;
        let obj = objective_checked(&srv.scoreboard, a[3], true)?;
        let n = if eq(sub, "set") {
            a[4].parse::<i32>().map_err(|_| tr::num_invalid(a[4]))?
        } else {
            tr::int_in(a[4], 0, i32::MAX)?
        };
        if a.len() > 5 {
            // b(m, args[2]) 엔티티 → ed.a(a(m,args,5)) → dy.a(tag, 엔티티 NBT, true)
            let t = crate::cmd_sel::one_entity(srv, me, src, a[2])?;
            let want = crate::snbt::parse(&a[5..].join(" ")).map_err(|e| tr::err("commands.scoreboard.players.set.tagError", &[tr::s(e)]))?;
            let have = match t {
                crate::cmd_sel::Target::Player(i) => srv.players[i].save_nbt(srv.world.dim),
                crate::cmd_sel::Target::Mob(i) => crate::mob::store::write(&srv.mobs.list[i]),
                crate::cmd_sel::Target::Other(e) => crate::vehicle::node_for(e).unwrap_or_default(),
            };
            if !crate::cmd_run::nbt_matches(&want, &have) {
                return Err(tr::err("commands.scoreboard.players.set.tagMismatch", &[tr::s(&who)]));
            }
        }
        let cur = srv.scoreboard.score(&who, &obj.name).map(|s| s.value).unwrap_or(0);
        let value = if eq(sub, "set") {
            n
        } else if eq(sub, "add") {
            cur.wrapping_add(n)
        } else {
            cur.wrapping_sub(n)
        };
        // aum.c(int): 값만 (잠금 aum.f 는 그대로)
        set_value(srv, &who, &obj.name, value);
        Ok(vec![tr::ok("commands.scoreboard.players.set.success", &[tr::s(&obj.name), tr::s(&who), tr::s(value)])])
    } else if eq(sub, "reset") {
        if a.len() != 3 && a.len() != 4 {
            return Err(tr::usage("commands.scoreboard.players.reset.usage"));
        }
        // bc.m
        let who = take_name(srv, me, src, a[2])?;
        if a.len() == 4 {
            let obj = objective_checked(&srv.scoreboard, a[3], false)?;
            srv.scoreboard.reset_scores(&who, Some(&obj.name));
            srv.broadcast(score_packet(&who, &obj.name, 1, 0));
            Ok(vec![tr::ok("commands.scoreboard.players.resetscore.success", &[tr::s(&obj.name), tr::s(&who)])])
        } else {
            let objs: Vec<String> = srv.scoreboard.scores.iter().filter(|s| s.player == who).map(|s| s.objective.clone()).collect();
            srv.scoreboard.reset_scores(&who, None);
            for o in objs {
                srv.broadcast(score_packet(&who, &o, 1, 0));
            }
            Ok(vec![tr::ok("commands.scoreboard.players.reset.success", &[tr::s(&who)])])
        }
    } else if eq(sub, "enable") {
        if a.len() != 4 {
            return Err(tr::usage("commands.scoreboard.players.enable.usage"));
        }
        // bc.n: i.d (플레이어 이름)
        let who = take_player_name(srv, me, src, a[2])?;
        name_len(&who)?;
        let obj = objective_checked(&srv.scoreboard, a[3], false)?;
        if obj.criteria != "trigger" {
            return Err(tr::err("commands.scoreboard.players.enable.noTrigger", &[tr::s(&obj.name)]));
        }
        srv.scoreboard.ensure_score(&who, &obj.name).locked = false;
        Ok(vec![tr::ok("commands.scoreboard.players.enable.success", &[tr::s(&obj.name), tr::s(&who)])])
    } else if eq(sub, "test") {
        if a.len() != 5 && a.len() != 6 {
            return Err(tr::usage("commands.scoreboard.players.test.usage"));
        }
        // bc.o
        let who = take_name(srv, me, src, a[2])?;
        name_len(&who)?;
        let obj = objective_checked(&srv.scoreboard, a[3], false)?;
        let Some(sc) = srv.scoreboard.score(&who, &obj.name).map(|s| s.value) else {
            return Err(tr::err("commands.scoreboard.players.test.notFound", &[tr::s(&obj.name), tr::s(&who)]));
        };
        let min = if a[4] == "*" { i32::MIN } else { a[4].parse::<i32>().map_err(|_| tr::num_invalid(a[4]))? };
        let max = if a.len() > 5 && a[5] != "*" { tr::int_in(a[5], min, i32::MAX)? } else { i32::MAX };
        if sc >= min && sc <= max {
            Ok(vec![tr::ok("commands.scoreboard.players.test.success", &[tr::s(sc), tr::s(min), tr::s(max)])])
        } else {
            Err(tr::err("commands.scoreboard.players.test.failed", &[tr::s(sc), tr::s(min), tr::s(max)]))
        }
    } else if eq(sub, "operation") {
        if a.len() != 7 {
            return Err(tr::usage("commands.scoreboard.players.operation.usage"));
        }
        // bc.p: 이름·목표를 모두 읽고 나서 길이 검사
        let dst_who = take_name(srv, me, src, a[2])?;
        let dst_obj = objective_checked(&srv.scoreboard, a[3], true)?.name;
        let op = a[4];
        let src_who = take_name(srv, me, src, a[5])?;
        let src_obj = objective_checked(&srv.scoreboard, a[6], false)?.name;
        name_len(&dst_who)?;
        name_len(&src_who)?;
        // auo.c(dst) 가 먼저 — 실패해도 대상 점수는 0 으로 생긴다
        let dstv = srv.scoreboard.ensure_score(&dst_who, &dst_obj).value;
        let Some(srcv) = srv.scoreboard.score(&src_who, &src_obj).map(|s| s.value) else {
            return Err(tr::err("commands.scoreboard.players.operation.notFound", &[tr::s(&src_obj), tr::s(&src_who)]));
        };
        let v = match op {
            "+=" => dstv.wrapping_add(srcv),
            "-=" => dstv.wrapping_sub(srcv),
            "*=" => dstv.wrapping_mul(srcv),
            "/=" => {
                if srcv == 0 {
                    dstv
                } else {
                    dstv.wrapping_div(srcv)
                }
            }
            "%=" => {
                if srcv == 0 {
                    dstv
                } else {
                    dstv.wrapping_rem(srcv)
                }
            }
            "=" => srcv,
            "<" => dstv.min(srcv),
            ">" => dstv.max(srcv),
            "><" => {
                set_value(srv, &src_who, &src_obj, dstv);
                srcv
            }
            _ => return Err(tr::err("commands.scoreboard.players.operation.invalidOperation", &[tr::s(op)])),
        };
        set_value(srv, &dst_who, &dst_obj, v);
        Ok(vec![tr::ok("commands.scoreboard.players.operation.success", &[])])
    } else if eq(sub, "tag") && crate::ver::current() >= crate::ver::SrvVer::V1_12_2 {
        // ---- iscmd ---- 1.12.2 dg.a(MinecraftServer, bn, String[], int) — players tag <entity> <add|remove|list> [tag] [dataTag]
        if a.len() < 4 {
            return Err(tr::usage("commands.scoreboard.players.tag.usage"));
        }
        players_tag12(srv, me, src, a)
    } else {
        Err(tr::usage("commands.scoreboard.players.usage"))
    }
}

/// ---- iscmd ---- 1.12.2 dg.a(…, 2): f() 이름 → c() 엔티티 → list | add/remove (+ NBT 일치 검사)
fn players_tag12(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> R {
    let who = take_name(srv, me, src, a[2])?;
    let t = match crate::cmd_sel::one_entity(srv, me, src, a[2]) {
        Ok(t) => t,
        Err(e) => return Err(e),
    };
    let op = a[3];
    let tags = crate::tags::get(srv, t);
    if op == "list" {
        let mut out = Vec::new();
        if !tags.is_empty() {
            // hp(…tag.list, 이름) 진녹(a.c) + ho(i.a(Object[]) joinNiceString) — 둘 다 sender.a 직접
            out.push(tr::direct_colored("commands.scoreboard.players.tag.list", &[tr::s(&who)], "dark_green"));
            let refs: Vec<&str> = tags.iter().map(|s| s.as_str()).collect();
            out.push(tr::direct(serde_json::json!({ "text": crate::cmd::nice_join(&refs) })));
        }
        // bp.a.e QueryResult = 개수
        crate::cmd::set_query(srv, tags.len() as i32);
        return Ok(out);
    }
    if a.len() < 5 {
        return Err(tr::usage("commands.scoreboard.players.tag.usage"));
    }
    let tag = a[4];
    if a.len() > 5 {
        // gp.a(i.a(args, 5)) 와 gj.a(want, entityToNBT, true)
        let want = crate::snbt::parse(&a[5..].join(" ")).map_err(|e| tr::err("commands.scoreboard.players.tag.tagError", &[tr::s(e)]))?;
        let have = crate::cmd_run::entity_nbt(srv, t);
        if !crate::cmd_run::nbt_matches(&want, &have) {
            return Err(tr::err("commands.scoreboard.players.tag.tagMismatch", &[tr::s(&who)]));
        }
    }
    if op == "add" {
        if !crate::tags::add(srv, t, tag) {
            return Err(tr::err("commands.scoreboard.players.tag.tooMany", &[tr::s(crate::tags::MAX)]));
        }
        Ok(vec![tr::ok("commands.scoreboard.players.tag.success.add", &[tr::s(tag)])])
    } else if op == "remove" {
        if !crate::tags::remove(srv, t, tag) {
            return Err(tr::err("commands.scoreboard.players.tag.notFound", &[tr::s(tag)]));
        }
        Ok(vec![tr::ok("commands.scoreboard.players.tag.success.remove", &[tr::s(tag)])])
    } else {
        Err(tr::usage("commands.scoreboard.players.tag.usage"))
    }
}

// ───────── teams (bc.c~i) ─────────

/// bc.g/h 의 이름 모으기: `@` 로 시작하면 c(m, s) 엔티티들의 e(m, UUID), 아니면 e(m, s)
fn collect_names(srv: &Server, me: Option<usize>, src: (f64, f64, f64), toks: &[&str]) -> Result<Vec<String>, String> {
    let mut v = Vec::new();
    for tok in toks {
        if tok.starts_with('@') {
            if let Some(sel) = crate::cmd_sel::parse(tok)? {
                for t in crate::cmd_sel::select(srv, me, src, &sel) {
                    v.push(match t {
                        crate::cmd_sel::Target::Player(i) => srv.players[i].name.clone(),
                        _ => t.uuid_name(srv),
                    });
                }
            }
        } else {
            v.push(take_name(srv, me, src, tok)?);
        }
    }
    Ok(v)
}

/// a.b(String): 소문자로 바꾸고 글자 아닌 것을 뺀 이름으로 EnumChatFormatting 찾기, 꾸밈(굵게 등)은 못 씀. reset 은 -1.
fn team_color(s: &str) -> Option<i8> {
    let k: String = s.to_lowercase().chars().filter(|c| c.is_ascii_lowercase()).collect();
    if k == "reset" {
        return Some(-1);
    }
    COLOR_NAMES.iter().position(|c| c.replace('_', "") == k).map(|i| i as i8)
}

/// auq.a.a(): EnumVisible 이름 HashMap 의 열쇠 순서
/// ---- isrv12c ---- bhm.a.a(): g.keySet() (HashMap 순서)
fn collision_names() -> Vec<String> {
    let mut v: Vec<String> = COLLISION_RULES.iter().map(|s| s.to_string()).collect();
    tr::java_hash_order(&mut v, |s| s.as_str());
    v
}

fn visibility_names() -> Vec<String> {
    let mut v: Vec<String> = ["always", "never", "hideForOtherTeams", "hideForOwnTeam"].iter().map(|s| s.to_string()).collect();
    tr::java_hash_order(&mut v, |s| s.as_str());
    v
}

/// a.a(true, false): 색 16개 + reset
fn color_values() -> Vec<String> {
    let mut v: Vec<String> = COLOR_NAMES.iter().map(|s| s.to_string()).collect();
    v.push("reset".into());
    v
}

fn teams_cmd(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> R {
    if a.len() == 1 {
        return Err(tr::usage("commands.scoreboard.teams.usage"));
    }
    let sub = a[1];
    if eq(sub, "list") {
        if a.len() > 3 {
            return Err(tr::usage("commands.scoreboard.teams.list.usage"));
        }
        // bc.f
        if a.len() == 3 {
            let t = team_checked(&srv.scoreboard, a[2])?;
            crate::cmd::set_query(srv, t.players.len() as i32);
            if t.players.is_empty() {
                return Err(tr::err("commands.scoreboard.teams.list.player.empty", &[tr::s(&t.name)]));
            }
            let ps = tr::java_hash_set(&t.players);
            Ok(vec![
                tr::direct_colored("commands.scoreboard.teams.list.player.count", &[tr::s(ps.len()), tr::s(&t.name)], "dark_green"),
                tr::direct(serde_json::json!({ "text": tr::join_and(&ps) })),
            ])
        } else {
            let mut teams = srv.scoreboard.teams.clone();
            crate::cmd::set_query(srv, teams.len() as i32);
            if teams.is_empty() {
                return Err(tr::err("commands.scoreboard.teams.list.empty", &[]));
            }
            tr::java_hash_order(&mut teams, |t| t.name.as_str());
            let mut out = vec![tr::direct_colored("commands.scoreboard.teams.list.count", &[tr::s(teams.len())], "dark_green")];
            for t in &teams {
                out.push(tr::direct(tr::tr("commands.scoreboard.teams.list.entry", &[tr::s(&t.name), tr::s(&t.display), tr::s(t.players.len())])));
            }
            Ok(out)
        }
    } else if eq(sub, "add") {
        if a.len() < 3 {
            return Err(tr::usage("commands.scoreboard.teams.add.usage"));
        }
        // bc.c
        let name = a[2];
        if srv.scoreboard.team(name).is_some() {
            return Err(tr::err("commands.scoreboard.teams.add.alreadyExists", &[tr::s(name)]));
        }
        if tr::jlen(name) > 16 {
            return Err(tr::err("commands.scoreboard.teams.add.tooLong", &[tr::s(name), tr::s(16)]));
        }
        if name.is_empty() {
            return Err(tr::usage("commands.scoreboard.teams.add.usage"));
        }
        let mut t = Team::new(name);
        if a.len() > 3 {
            let d = a[3..].join(" ");
            if tr::jlen(&d) > 32 {
                return Err(tr::err("commands.scoreboard.teams.add.displayTooLong", &[tr::s(&d), tr::s(32)]));
            }
            if !d.is_empty() {
                t.display = d;
            }
        }
        srv.scoreboard.teams.push(t.clone());
        srv.broadcast(team_packet(&t, 0));
        Ok(vec![tr::ok("commands.scoreboard.teams.add.success", &[tr::s(name)])])
    } else if eq(sub, "remove") {
        if a.len() != 3 {
            return Err(tr::usage("commands.scoreboard.teams.remove.usage"));
        }
        // bc.e
        let t = team_checked(&srv.scoreboard, a[2])?;
        srv.scoreboard.teams.retain(|x| x.name != t.name);
        srv.broadcast(team_packet(&t, 1));
        Ok(vec![tr::ok("commands.scoreboard.teams.remove.success", &[tr::s(&t.name)])])
    } else if eq(sub, "empty") {
        if a.len() != 3 {
            return Err(tr::usage("commands.scoreboard.teams.empty.usage"));
        }
        // bc.i
        let t = team_checked(&srv.scoreboard, a[2])?;
        let n = t.players.len();
        crate::cmd::set_count(srv, 1, n as i32);
        if n == 0 {
            return Err(tr::err("commands.scoreboard.teams.empty.alreadyEmpty", &[tr::s(&t.name)]));
        }
        if let Some(x) = srv.scoreboard.team_mut(&t.name) {
            x.players.clear();
        }
        srv.broadcast(team_players_packet(&t.name, &t.players, 4));
        Ok(vec![tr::ok("commands.scoreboard.teams.empty.success", &[tr::s(n), tr::s(&t.name)])])
    } else if eq(sub, "join") {
        if a.len() < 4 && !(a.len() == 3 && me.is_some()) {
            return Err(tr::usage("commands.scoreboard.teams.join.usage"));
        }
        // bc.g: 팀이 없으면 auo.a(이름, 팀) 이 거짓 → 모두 실패 쪽 (teamNotFound 아님)
        let team = a[2];
        let names = if a.len() == 3 { vec![srv.players[me.unwrap()].name.clone()] } else { collect_names(srv, me, src, &a[3..])? };
        let mut ok: Vec<String> = Vec::new();
        let mut bad: Vec<String> = Vec::new();
        for n in names {
            if srv.scoreboard.team_join(&n, team) {
                ok.push(n);
            } else {
                bad.push(n);
            }
        }
        let (ok, bad) = (tr::java_hash_set(&ok), tr::java_hash_set(&bad));
        let mut out = Vec::new();
        if !ok.is_empty() {
            srv.broadcast(team_players_packet(team, &ok, 3));
            crate::cmd::set_count(srv, 1, ok.len() as i32);
            out.push(tr::ok("commands.scoreboard.teams.join.success", &[tr::s(ok.len()), tr::s(team), tr::s(tr::join_and(&ok))]));
        }
        if !bad.is_empty() {
            out.push(tr::err("commands.scoreboard.teams.join.failure", &[tr::s(bad.len()), tr::s(team), tr::s(tr::join_and(&bad))]));
        }
        Ok(out)
    } else if eq(sub, "leave") {
        if a.len() < 3 && me.is_none() {
            return Err(tr::usage("commands.scoreboard.teams.leave.usage"));
        }
        // bc.h
        let names = if a.len() == 2 { vec![srv.players[me.unwrap()].name.clone()] } else { collect_names(srv, me, src, &a[2..])? };
        let mut ok: Vec<(String, String)> = Vec::new();
        let mut bad: Vec<String> = Vec::new();
        for n in names {
            match srv.scoreboard.team_leave(&n) {
                Some(team) => ok.push((team, n)),
                None => bad.push(n),
            }
        }
        let mut out = Vec::new();
        if !ok.is_empty() {
            let mut by_team: std::collections::BTreeMap<String, Vec<String>> = Default::default();
            for (t, n) in &ok {
                by_team.entry(t.clone()).or_default().push(n.clone());
            }
            for (t, ps) in &by_team {
                srv.broadcast(team_players_packet(t, ps, 4));
            }
            let names = tr::java_hash_set(&ok.iter().map(|(_, n)| n.clone()).collect::<Vec<_>>());
            crate::cmd::set_count(srv, 1, names.len() as i32);
            out.push(tr::ok("commands.scoreboard.teams.leave.success", &[tr::s(names.len()), tr::s(tr::join_and(&names))]));
        }
        if !bad.is_empty() {
            let bad = tr::java_hash_set(&bad);
            out.push(tr::err("commands.scoreboard.teams.leave.failure", &[tr::s(bad.len()), tr::s(tr::join_and(&bad))]));
        }
        Ok(out)
    } else if eq(sub, "option") {
        if a.len() != 4 && a.len() != 5 {
            return Err(tr::usage("commands.scoreboard.teams.option.usage"));
        }
        // bc.d
        let mut t = team_checked(&srv.scoreboard, a[2])?;
        let opt = a[3].to_lowercase();
        let tf = || vec!["true".to_string(), "false".to_string()];
        let no_value = |vals: Vec<String>| tr::usage_with("commands.scoreboard.teams.option.noValue", &[tr::s(&opt), tr::s(tr::join_and(&vals))]);
        let kind = match opt.as_str() {
            "color" => 0,
            "friendlyfire" => 1,
            "seefriendlyinvisibles" => 2,
            "nametagvisibility" => 3,
            "deathmessagevisibility" => 4,
            // ---- isrv12c ---- 1.12 dg collisionRule
            "collisionrule" if srv.props.ver.v19() => 5,
            _ => return Err(tr::usage("commands.scoreboard.teams.option.usage")),
        };
        if a.len() == 4 {
            return Err(match kind {
                0 => no_value(color_values()),
                1 | 2 => no_value(tf()),
                5 => no_value(collision_names()),
                _ => no_value(visibility_names()),
            });
        }
        let val = a[4];
        match kind {
            0 => {
                let Some(id) = team_color(val) else { return Err(no_value(color_values())) };
                t.color = id;
                // aul.b(색.toString()) 접두 = §코드, aul.c(a.v.toString()) 접미 = §r
                t.prefix = if id < 0 { "§r".into() } else { format!("§{}", "0123456789abcdef".chars().nth(id as usize).unwrap()) };
                t.suffix = "§r".into();
            }
            1 | 2 => {
                if !eq(val, "true") && !eq(val, "false") {
                    return Err(no_value(tf()));
                }
                if kind == 1 {
                    t.friendly_fire = eq(val, "true");
                } else {
                    t.see_friendly_invisibles = eq(val, "true");
                }
            }
            5 => {
                if !COLLISION_RULES.contains(&val) {
                    return Err(no_value(collision_names()));
                }
                t.collision = val.to_string();
            }
            _ => {
                if !["always", "never", "hideForOtherTeams", "hideForOwnTeam"].contains(&val) {
                    return Err(no_value(visibility_names()));
                }
                if kind == 3 {
                    t.nametag = val.to_string();
                } else {
                    t.death_message = val.to_string();
                }
            }
        }
        let name = t.name.clone();
        if let Some(x) = srv.scoreboard.team_mut(&name) {
            *x = t.clone();
        }
        srv.broadcast(team_packet(&t, 2));
        Ok(vec![tr::ok("commands.scoreboard.teams.option.success", &[tr::s(&opt), tr::s(&name), tr::s(val)])])
    } else {
        Err(tr::usage("commands.scoreboard.teams.usage"))
    }
}

// ───────── 기준별 자동 점수 (auu IScoreObjectiveCriteria) ─────────

/// auu.a 의 이름표 — dummy·trigger·deathCount·playerKillCount·totalKillCount·health·
/// teamkill.<색>·killedByTeam.<색>. 통계(stat.*)는 mw 가 만든 auv 기준이라 이름이 곧 통계 id 다.
pub fn is_criteria(name: &str) -> bool {
    CRITERIA.contains(&name) || crate::stats::is_stat(name)
}

/// auu.b()/aut.b() — health 만 읽기 전용 (aum.a() 가 IllegalStateException)
pub fn read_only_criteria(name: &str) -> bool {
    name == "health"
}

/// auo.a(auu): 그 기준의 목표들
pub fn objectives_with(sb: &Scoreboard, criteria: &str) -> Vec<String> {
    sb.objectives.iter().filter(|o| o.criteria == criteria).map(|o| o.name.clone()).collect()
}

/// aum.a() = 1 더하기 (auo.c(name, auk).a())
pub fn bump(srv: &mut Server, player: &str, objective: &str, by: i32) {
    let v = srv.scoreboard.ensure_score(player, objective).value.wrapping_add(by);
    set_value(srv, player, objective, v);
}

/// aum.c(int) = 값 지정 (읽기 전용 health 도 여기로만 바뀐다)
pub fn set_value(srv: &mut Server, player: &str, objective: &str, value: i32) {
    let s = srv.scoreboard.ensure_score(player, objective);
    // aum.c(int): 값이 바뀌었거나 새 점수(g)일 때만 알리고 g 를 내린다
    if s.value == value && !s.fresh {
        return;
    }
    s.value = value;
    s.fresh = false;
    srv.broadcast(score_packet(player, objective, 0, value));
}

/// wn.b(pk, int) onKillEntity: totalKillCount 는 늘, 상대가 플레이어면 playerKillCount +
/// teamkill.<죽인 쪽 팀색> 은 죽인 쪽, killedByTeam.<죽인 쪽 팀색> 은 죽은 쪽.
pub fn on_kill(srv: &mut Server, killer: &str, victim: &str, victim_is_player: bool) {
    let total = objectives_with(&srv.scoreboard, "totalKillCount");
    let mut mine = total;
    if victim_is_player {
        mine.extend(objectives_with(&srv.scoreboard, "playerKillCount"));
        // wn.e(pk): 죽은 쪽 팀의 killedByTeam.<죽인 쪽 팀색> 을 죽은 쪽 점수로 올린다
        if let Some(kt) = srv.scoreboard.team_of(killer).and_then(|t| srv.scoreboard.team(t)).and_then(|t| (t.color >= 0).then_some(t.color)) {
            let crit = format!("killedByTeam.{}", COLOR_NAMES[kt as usize]);
            for o in objectives_with(&srv.scoreboard, &crit) {
                bump(srv, victim, &o, 1);
            }
        }
        // 죽은 쪽 팀의 teamkill.<그 색> 은 죽인 쪽 점수로
        if let Some(vt) = srv.scoreboard.team_of(victim).and_then(|t| srv.scoreboard.team(t)).and_then(|t| (t.color >= 0).then_some(t.color)) {
            let crit = format!("teamkill.{}", COLOR_NAMES[vt as usize]);
            mine.extend(objectives_with(&srv.scoreboard, &crit));
        }
    }
    for o in mine {
        bump(srv, killer, &o, 1);
    }
}

/// auu.d deathCount: wn.onDeath 의 `for (auk : scoreboard.a(auu.d)) aum.a()`
pub fn on_death(srv: &mut Server, player: &str) {
    for o in objectives_with(&srv.scoreboard, "deathCount") {
        bump(srv, player, &o, 1);
    }
}

/// auu.g health (aut): lf.a(ip) — 체력+흡수가 바뀌면 ceil(평균) 로 점수를 맞춘다 (읽기 전용)
pub fn on_health(srv: &mut Server, player: &str, health: f32, absorption: f32) {
    let objs = objectives_with(&srv.scoreboard, "health");
    if objs.is_empty() {
        return;
    }
    let v = (health + absorption).ceil() as i32;
    for o in objs {
        set_value(srv, player, &o, v);
    }
}

#[cfg(test)]
mod criteria_tests {
    use super::*;

    fn obj(name: &str, criteria: &str) -> Objective {
        Objective { name: name.into(), criteria: criteria.into(), display: name.into(), render: "integer".into() }
    }

    /// wn.b(pk, int) 465-505: totalKillCount 는 늘, 플레이어를 죽이면 playerKillCount +
    /// 죽은 쪽 팀의 killedByTeam.<죽인 쪽 팀색>(죽은 쪽 점수) + 죽인 쪽 팀의 teamkill.<죽은 쪽 팀색>(죽인 쪽 점수)
    #[test]
    fn kill_criteria_by_team() {
        let mut srv = crate::server::test_server("sb-kill", 2);
        srv.scoreboard.objectives.push(obj("total", "totalKillCount"));
        srv.scoreboard.objectives.push(obj("pk", "playerKillCount"));
        srv.scoreboard.objectives.push(obj("tk", "teamkill.blue"));
        srv.scoreboard.objectives.push(obj("kb", "killedByTeam.red"));
        let mut red = Team::new("red");
        red.color = 12; // EnumChatFormatting.RED
        red.players.push("killer".into());
        let mut blue = Team::new("blue");
        blue.color = 9; // BLUE
        blue.players.push("victim".into());
        srv.scoreboard.teams.push(red);
        srv.scoreboard.teams.push(blue);
        on_kill(&mut srv, "killer", "victim", true);
        fn v(srv: &crate::server::Server, p: &str, o: &str) -> Option<i32> {
            srv.scoreboard.score(p, o).map(|s| s.value)
        }
        assert_eq!(v(&srv, "killer", "total"), Some(1));
        assert_eq!(v(&srv, "killer", "pk"), Some(1));
        // 죽은 쪽(blue) 팀의 teamkill.blue 는 죽인 쪽 점수
        assert_eq!(v(&srv, "killer", "tk"), Some(1));
        // 죽인 쪽(red) 팀의 killedByTeam.red 는 죽은 쪽 점수
        assert_eq!(v(&srv, "victim", "kb"), Some(1));
        // 몹 처치는 totalKillCount 만
        on_kill(&mut srv, "killer", "Pig", false);
        assert_eq!(v(&srv, "killer", "total"), Some(2));
        assert_eq!(v(&srv, "killer", "pk"), Some(1));
    }

    /// deathCount (auu.d) — 죽을 때마다 +1
    #[test]
    fn death_count_criteria() {
        let mut srv = crate::server::test_server("sb-death", 2);
        srv.scoreboard.objectives.push(obj("deaths", "deathCount"));
        on_death(&mut srv, "host");
        on_death(&mut srv, "host");
        assert_eq!(srv.scoreboard.score("host", "deaths").map(|s| s.value), Some(2));
    }

    /// health (aut): ceil(체력+흡수), 읽기 전용
    #[test]
    fn health_criteria_is_ceil_and_read_only() {
        let mut srv = crate::server::test_server("sb-hp", 2);
        srv.scoreboard.objectives.push(obj("hp", "health"));
        on_health(&mut srv, "host", 14.5, 0.0);
        assert_eq!(srv.scoreboard.score("host", "hp").map(|s| s.value), Some(15));
        assert!(srv.scoreboard.read_only("hp"));
        on_health(&mut srv, "host", 20.0, 2.0);
        assert_eq!(srv.scoreboard.score("host", "hp").map(|s| s.value), Some(22));
    }
}

#[cfg(test)]
mod cmp1030_score_wire {
    /// 정품 hs.b: 점수는 VarInt — 5 는 한 바이트 05, 300 은 AC 02
    #[test]
    fn score_value_is_varint() {
        let p = super::score_packet("cmp", "k", 0, 5);
        assert_eq!(p.0, vec![0x3C, 3, b'c', b'm', b'p', 0, 1, b'k', 5]);
        let p = super::score_packet("a", "k", 0, 300);
        assert_eq!(&p.0[p.0.len() - 2..], &[0xAC, 0x02]);
        let p = super::score_packet("a", "k", 1, 7);
        assert_eq!(p.0, vec![0x3C, 1, b'a', 1, 1, b'k']);
    }
}

#[cfg(test)]
mod tr_tests {
    use crate::cmd_tr as tr;

    fn run(srv: &mut Server, line: &str) -> Vec<String> {
        crate::cmd::run_at_perm(srv, None, None, line, (0.5, 4.0, 0.5))
    }
    use crate::server::Server;

    /// java.util.HashSet 꺼내기 순서 — 값은 자바 8 (javac/java) 로 직접 뽑은 것
    #[test]
    fn java_hash_order_matches_hashset() {
        let s = |v: &[&str]| tr::java_hash_set(&v.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        assert_eq!(s(&["host", "other", "zed", "Alice", "bob", "red", "blue", "green"]), ["red", "other", "green", "bob", "blue", "Alice", "host", "zed"]);
        let many: Vec<String> = (0..30).map(|i| format!("p{i}")).collect();
        let want = "p0 p1 p2 p3 p4 p5 p6 p7 p8 p9 p10 p12 p11 p14 p13 p16 p15 p18 p17 p19 p21 p20 p23 p22 p25 p24 p27 p26 p29 p28";
        assert_eq!(tr::java_hash_set(&many).join(" "), want);
        assert_eq!(super::visibility_names(), ["always", "never", "hideForOtherTeams", "hideForOwnTeam"]);
    }

    /// bc: 키·인자 순서, 와일드카드, 팀 없는 join, 대상 점수 먼저 만들기, test 숫자 해석
    #[test]
    fn scoreboard_uses_vanilla_keys() {
        let mut srv = crate::server::test_server("sbtr", 2);
        let o = run(&mut srv, "scoreboard");
        assert!(o[0].contains("commands.scoreboard.usage"), "{o:?}");
        let o = run(&mut srv, "scoreboard objectives add x nosuch");
        assert!(o[0].contains(r#""with":[{"translate":"commands.scoreboard.objectives.add.wrongType","with":["nosuch"]}]"#), "cf 인자 {o:?}");
        let o = run(&mut srv, "scoreboard OBJECTIVES add x dummy");
        assert!(o[0].contains(r#""commands.scoreboard.objectives.add.success","with":["x"]"#), "equalsIgnoreCase {o:?}");
        let o = run(&mut srv, "scoreboard objectives add abcdefghijklmnopq dummy");
        assert!(o[0].contains(r#""commands.scoreboard.objectives.add.tooLong","with":["abcdefghijklmnopq","16"]"#), "{o:?}");
        // setdisplay: 목표 확인이 자리 확인보다 먼저
        let o = run(&mut srv, "scoreboard objectives setdisplay nowhere nope");
        assert!(o[0].contains("commands.scoreboard.objectiveNotFound"), "{o:?}");
        let o = run(&mut srv, "scoreboard objectives setdisplay sidebar.team.Dark-Red x");
        assert!(o[0].contains(r#""commands.scoreboard.objectives.setdisplay.successSet","with":["sidebar.team.dark_red","x"]"#), "{o:?}");
        let o = run(&mut srv, "scoreboard objectives setdisplay Sidebar.team.red x");
        assert!(o[0].contains("setdisplay.invalidSlot"), "접두는 startsWith (대소문자 구분) {o:?}");
        // test: 최소가 숫자가 아니면 num.invalid
        run(&mut srv, "scoreboard players set a x 5");
        let o = run(&mut srv, "scoreboard players test a x q");
        assert!(o[0].contains(r#""commands.generic.num.invalid","with":["q"]"#), "{o:?}");
        let o = run(&mut srv, "scoreboard players test a x 6 *");
        assert!(o[0].contains(r#""color":"red","translate":"commands.scoreboard.players.test.failed","with":["5","6","2147483647"]"#), "{o:?}");
        let o = run(&mut srv, "scoreboard players add a x -1");
        assert!(o[0].contains("commands.generic.num.tooSmall"), "add/remove 는 a(s, 0) {o:?}");
        // operation: 원본이 없어도 대상 점수는 먼저 생긴다
        let o = run(&mut srv, "scoreboard players operation b x += c x");
        assert!(o[0].contains(r#""commands.scoreboard.players.operation.notFound","with":["x","c"]"#), "{o:?}");
        assert_eq!(srv.scoreboard.score("b", "x").map(|s| s.value), Some(0));
        // 와일드카드: 두 개면 noMultiWildcard, 모두 실패면 allMatchesFailed
        let o = run(&mut srv, "scoreboard players operation * x += * x");
        assert!(o[0].contains("commands.scoreboard.noMultiWildcard"), "{o:?}");
        let o = run(&mut srv, "scoreboard players test * x 100");
        assert!(o.last().unwrap().contains("commands.scoreboard.allMatchesFailed"), "{o:?}");
        assert!(o[..o.len() - 1].iter().all(|l| l.contains("players.test.failed") && !matches!(tr::parse(l), tr::Line::Err(_))), "하나하나는 빨강 직접 줄 {o:?}");
        // 팀: 없는 팀 join 은 teamNotFound 가 아니라 failure
        let o = run(&mut srv, "scoreboard teams join nope a b");
        assert!(o[0].contains(r#""commands.scoreboard.teams.join.failure","with":["2","nope","a and b"]"#), "{o:?}");
        run(&mut srv, "scoreboard teams add t");
        let o = run(&mut srv, "scoreboard teams option t color");
        assert!(o[0].contains("light_purple, yellow, white and reset"), "a.a(true,false) + i.a(Collection) {o:?}");
        let o = run(&mut srv, "scoreboard teams option t color Dark-Red");
        assert!(o[0].contains(r#""commands.scoreboard.teams.option.success","with":["color","t","Dark-Red"]"#), "a.b: 글자만 소문자로 {o:?}");
        assert_eq!(srv.scoreboard.team("t").unwrap().color, 4);
        let o = run(&mut srv, "scoreboard teams option t color bold");
        assert!(o[0].contains("commands.scoreboard.teams.option.noValue"), "꾸밈은 안 됨 {o:?}");
        let o = run(&mut srv, "scoreboard teams list t");
        assert!(o[0].contains(r#""commands.scoreboard.teams.list.player.empty","with":["t"]"#), "{o:?}");
    }
}
