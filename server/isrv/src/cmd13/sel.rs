//! 1.13+ 엔티티 선택자 — 정품 1.16.5 EntitySelectorParser(`fc`)·EntitySelectorOptions(`fd`)·EntitySelector(`fb`)·
//! EntityArgument(`dk`) 대조. `@p @a @r @s @e` + [name distance level x y z dx dy dz x_rotation y_rotation limit sort gamemode team type tag nbt scores],
//! 플레이어 이름(16자 이하)·UUID.
//! 미구현: advancements·predicate 옵션 (type 의 `#태그` 는 isdpack2 — 켠 데이터팩 태그) (모르는 옵션 argument.entity.options.unknown 으로 답한다 — 정품은 받는다).
//! 근사(1.12 쪽과 같음): 세계는 하나만 본다, random 섞기 난수, 엔티티 순서(플레이어 → 몹 → 그 밖)는 정품 세계 목록 순서와 다를 수 있다.

use super::args::{FRange, IRange};
use super::reader::{s, CmdErr, Reader};
use super::Src;
use crate::cmd_sel::Target;
use crate::nbt::Compound;
use crate::server::Server;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Arbitrary,
    Nearest,
    Furthest,
    Random,
}

#[derive(Clone, Debug, Default)]
pub struct Sel13 {
    pub max: usize,
    pub entities: bool,
    pub self_only: bool,
    pub world_limited: bool,
    pub order: Option<Order>,
    pub player_name: Option<String>,
    pub uuid: Option<u128>,
    pub uses_selector: bool,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub z: Option<f64>,
    pub dx: Option<f64>,
    pub dy: Option<f64>,
    pub dz: Option<f64>,
    pub distance: Option<FRange>,
    pub level: Option<IRange>,
    pub xrot: Option<FRange>,
    pub yrot: Option<FRange>,
    /// (부정, 이름)
    pub names: Vec<(bool, String)>,
    pub modes: Vec<(bool, i32)>,
    pub teams: Vec<(bool, String)>,
    /// (부정, 1.16 등록 이름 minecraft:…)
    pub types: Vec<(bool, String)>,
    pub type_player: bool,
    /// ---- isdpack2 ---- `type=#태그` (부정, 태그 id) — fe: 엔티티 종류 태그에 드나 (없는 태그 = 빈 태그)
    pub type_tags: Vec<(bool, String)>,
    pub tags: Vec<(bool, String)>,
    pub nbts: Vec<(bool, Compound)>,
    pub scores: Vec<(String, IRange)>,
    pub alive_only: bool,
    pub limited: bool,
    pub sorted: bool,
}

/// 1.12 → 1.13/1.16 엔티티 이름이 바뀐 것 (정품 DataFixer V1510·V2509 — 1.16 이름, 1.12 이름)
pub const RENAMED: &[(&str, &str)] = &[
    ("command_block_minecart", "commandblock_minecart"),
    ("end_crystal", "ender_crystal"),
    ("snow_golem", "snowman"),
    ("evoker", "evocation_illager"),
    ("evoker_fangs", "evocation_fangs"),
    ("illusioner", "illusion_illager"),
    ("vindicator", "vindication_illager"),
    ("iron_golem", "villager_golem"),
    ("experience_orb", "xp_orb"),
    ("experience_bottle", "xp_bottle"),
    ("eye_of_ender", "eye_of_ender_signal"),
    ("firework_rocket", "fireworks_rocket"),
    ("zombified_piglin", "zombie_pigman"),
];

/// 1.16 이름 → 1.12 이름 (짧은 꼴)
pub fn to12(short16: &str) -> &str {
    RENAMED.iter().find(|(a, _)| *a == short16).map(|(_, b)| *b).unwrap_or(short16)
}

/// 1.12 이름 → 1.16 이름
pub fn to16(short12: &str) -> &str {
    RENAMED.iter().find(|(_, b)| *b == short12).map(|(a, _)| *a).unwrap_or(short12)
}

/// 대상의 1.16 등록 이름 (minecraft:…)
pub fn type16(srv: &Server, t: Target) -> String {
    // ---- mob1165 ---- 1.13+ 새 몹은 1.12 이름이 없다 → 1.16 등록 이름 그대로 (예전엔 "minecraft:" 로 비었다)
    if let Target::Mob(i) = t {
        if let Some(crate::mob::Kind::M16(n)) = srv.mobs.list.get(i).map(|m| m.kind) {
            return format!("minecraft:{}", n.name());
        }
    }
    let n12 = crate::cmd_sel::type_name12(t, srv);
    let short = n12.strip_prefix("minecraft:").unwrap_or(&n12);
    format!("minecraft:{}", to16(short))
}

/// 1.16 등록표 (data/cmd1165.json entities) 에 있나
pub fn known_type(id: &str) -> bool {
    super::data::table().entities.iter().any(|e| e == id)
}

/// ResourceLocation.read (1.16 `vk.a(StringReader)`): [a-z0-9_.-:/] 를 읽고 검사 — 틀리면 argument.id.invalid
pub fn read_res(r: &mut Reader) -> Result<String, CmdErr> {
    let start = r.cursor;
    while r.can_read() && res_char(r.peek()) {
        r.skip();
    }
    let v = r.read_slice(start);
    match res_norm(&v) {
        Some(n) => Ok(n),
        None => {
            r.cursor = start;
            Err(CmdErr::at("argument.id.invalid", &[], r))
        }
    }
}

fn res_char(c: char) -> bool {
    c.is_ascii_digit() || c.is_ascii_lowercase() || matches!(c, '_' | ':' | '/' | '.' | '-')
}

/// "a:b" 검사 (이름공간 [a-z0-9_.-], 길 [a-z0-9/._-]). 콜론 없으면 minecraft:
pub fn res_norm(v: &str) -> Option<String> {
    let (ns, path) = match v.split_once(':') {
        Some((a, b)) => (if a.is_empty() { "minecraft" } else { a }, b),
        None => ("minecraft", v),
    };
    let ok_ns = ns.chars().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase() || matches!(c, '_' | '.' | '-'));
    let ok_p = path.chars().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase() || matches!(c, '_' | '/' | '.' | '-'));
    (ok_ns && ok_p).then(|| format!("{ns}:{path}"))
}

fn invert(r: &mut Reader) -> bool {
    r.skip_ws();
    if r.can_read() && r.peek() == '!' {
        r.skip();
        r.skip_ws();
        return true;
    }
    false
}

/// fc.t() parse
pub fn parse(r: &mut Reader) -> Result<Sel13, CmdErr> {
    let mut sel = Sel13 { max: usize::MAX, entities: true, ..Default::default() };
    if r.can_read() && r.peek() == '@' {
        sel.uses_selector = true;
        r.skip();
        if !r.can_read() {
            return Err(CmdErr::at("argument.entity.selector.missing", &[], r));
        }
        let c = r.read();
        match c {
            'p' => {
                sel.max = 1;
                sel.entities = false;
                sel.order = Some(Order::Nearest);
                sel.type_player = true;
            }
            'a' => {
                sel.entities = false;
                sel.order = Some(Order::Arbitrary);
                sel.type_player = true;
            }
            'r' => {
                sel.max = 1;
                sel.entities = false;
                sel.order = Some(Order::Random);
                sel.type_player = true;
            }
            's' => {
                sel.max = 1;
                sel.self_only = true;
            }
            'e' => {
                sel.alive_only = true;
            }
            _ => {
                r.cursor -= 1;
                return Err(CmdErr::at("argument.entity.selector.unknown", &[s(format!("@{c}"))], r));
            }
        }
        if r.can_read() && r.peek() == '[' {
            r.skip();
            options(r, &mut sel)?;
        }
    } else {
        // fc.e() parseNameOrUUID
        let start = r.cursor;
        let v = r.read_string()?;
        if let Some(u) = java_uuid(&v) {
            sel.uuid = Some(u);
            sel.entities = true;
        } else {
            if v.is_empty() || v.chars().count() > 16 {
                r.cursor = start;
                return Err(CmdErr::at("argument.entity.invalid", &[], r));
            }
            sel.player_name = Some(v);
            sel.max = 1;
            sel.entities = false;
        }
    }
    Ok(sel)
}

/// UUID.fromString (Java 17: 다섯 조각 16진, 전체 36자 이하)
pub fn java_uuid(v: &str) -> Option<u128> {
    if v.len() > 36 {
        return None;
    }
    crate::cmd_sel::uuid_parse(v)
}

fn options(r: &mut Reader, sel: &mut Sel13) -> Result<(), CmdErr> {
    r.skip_ws();
    while r.can_read() && r.peek() != ']' {
        r.skip_ws();
        let start = r.cursor;
        let name = r.read_string()?;
        // fd.a(fc, String, int) get: 모르면 unknown, 못 쓰면 inapplicable
        let applicable = match name.as_str() {
            "name" => !sel.names.iter().any(|(n, _)| !n),
            "distance" => sel.distance.is_none(),
            "level" => sel.level.is_none(),
            "x" => sel.x.is_none(),
            "y" => sel.y.is_none(),
            "z" => sel.z.is_none(),
            "dx" => sel.dx.is_none(),
            "dy" => sel.dy.is_none(),
            "dz" => sel.dz.is_none(),
            "x_rotation" => sel.xrot.is_none(),
            "y_rotation" => sel.yrot.is_none(),
            "limit" => !sel.self_only && !sel.limited,
            "sort" => !sel.self_only && !sel.sorted,
            "gamemode" => !sel.modes.iter().any(|(n, _)| !n),
            "team" => !sel.teams.iter().any(|(n, _)| !n),
            "type" => !sel.types.iter().any(|(n, _)| !n) && !(sel.type_player && !sel.self_only && sel.types.is_empty() && sel.uses_selector && sel.order.is_some()),
            "tag" | "nbt" => true,
            "scores" => sel.scores.is_empty(),
            _ => {
                r.cursor = start;
                return Err(CmdErr::at("argument.entity.options.unknown", &[s(&name)], r));
            }
        };
        if !applicable {
            r.cursor = start;
            return Err(CmdErr::at("argument.entity.options.inapplicable", &[s(&name)], r));
        }
        r.skip_ws();
        if !r.can_read() || r.peek() != '=' {
            r.cursor = start;
            return Err(CmdErr::at("argument.entity.options.valueless", &[s(&name)], r));
        }
        r.skip();
        r.skip_ws();
        option(r, sel, &name, start)?;
        r.skip_ws();
        if r.can_read() {
            if r.peek() == ',' {
                r.skip();
                continue;
            }
            if r.peek() != ']' {
                return Err(CmdErr::at("argument.entity.options.unterminated", &[], r));
            }
        }
    }
    if r.can_read() {
        r.skip();
        Ok(())
    } else {
        Err(CmdErr::at("argument.entity.options.unterminated", &[], r))
    }
}

fn option(r: &mut Reader, sel: &mut Sel13, name: &str, opt_start: usize) -> Result<(), CmdErr> {
    match name {
        "name" => {
            let start = r.cursor;
            let neg = invert(r);
            let v = r.read_string()?;
            if sel.names.iter().any(|(n, _)| *n) && !neg {
                r.cursor = start;
                return Err(CmdErr::at("argument.entity.options.inapplicable", &[s("name")], r));
            }
            sel.names.push((neg, v));
        }
        "distance" => {
            let start = r.cursor;
            let d = FRange::read(r)?;
            if d.min.is_some_and(|v| v < 0.0) || d.max.is_some_and(|v| v < 0.0) {
                r.cursor = start;
                return Err(CmdErr::at("argument.entity.options.distance.negative", &[], r));
            }
            sel.distance = Some(d);
            sel.world_limited = true;
        }
        "level" => {
            let start = r.cursor;
            let l = IRange::read(r)?;
            if l.min.is_some_and(|v| v < 0) || l.max.is_some_and(|v| v < 0) {
                r.cursor = start;
                return Err(CmdErr::at("argument.entity.options.level.negative", &[], r));
            }
            sel.level = Some(l);
            sel.entities = false;
        }
        "x" => {
            sel.x = Some(r.read_double()?);
            sel.world_limited = true;
        }
        "y" => {
            sel.y = Some(r.read_double()?);
            sel.world_limited = true;
        }
        "z" => {
            sel.z = Some(r.read_double()?);
            sel.world_limited = true;
        }
        "dx" => {
            sel.dx = Some(r.read_double()?);
            sel.world_limited = true;
        }
        "dy" => {
            sel.dy = Some(r.read_double()?);
            sel.world_limited = true;
        }
        "dz" => {
            sel.dz = Some(r.read_double()?);
            sel.world_limited = true;
        }
        // WrappedMinMaxBounds.a(reader, true, wrapDegrees)
        "x_rotation" => sel.xrot = Some(FRange::read_wrapped(r)?),
        "y_rotation" => sel.yrot = Some(FRange::read_wrapped(r)?),
        "limit" => {
            let start = r.cursor;
            let n = r.read_int()?;
            if n < 1 {
                r.cursor = start;
                return Err(CmdErr::at("argument.entity.options.limit.toosmall", &[], r));
            }
            sel.max = n as usize;
            sel.limited = true;
        }
        "sort" => {
            let start = r.cursor;
            let v = r.read_unquoted();
            sel.order = Some(match v.as_str() {
                "nearest" => Order::Nearest,
                "furthest" => Order::Furthest,
                "random" => Order::Random,
                "arbitrary" => Order::Arbitrary,
                _ => {
                    r.cursor = start;
                    return Err(CmdErr::at("argument.entity.options.sort.irreversible", &[s(&v)], r));
                }
            });
            sel.sorted = true;
        }
        "gamemode" => {
            let start = r.cursor;
            let neg = invert(r);
            let v = r.read_unquoted();
            let m = match v.as_str() {
                "survival" => 0,
                "creative" => 1,
                "adventure" => 2,
                "spectator" => 3,
                _ => {
                    r.cursor = start;
                    return Err(CmdErr::at("argument.entity.options.mode.invalid", &[s(&v)], r));
                }
            };
            sel.entities = false;
            sel.modes.push((neg, m));
        }
        "team" => {
            let neg = invert(r);
            let v = r.read_unquoted();
            sel.teams.push((neg, v));
        }
        "type" => {
            let start = r.cursor;
            let neg = invert(r);
            if r.can_read() && r.peek() == '#' {
                // ---- isdpack2 ---- fe type: `#` 면 태그 — 종류 한정(type_limited)은 걸지 않는다
                r.skip();
                let id = read_res(r)?;
                sel.type_tags.push((neg, id));
                return Ok(());
            }
            let id = read_res(r)?;
            if !known_type(&id) {
                r.cursor = start;
                return Err(CmdErr::at("argument.entity.options.type.invalid", &[s(&id)], r));
            }
            if id == "minecraft:player" && !neg {
                sel.entities = false;
            }
            sel.types.push((neg, id));
        }
        "tag" => {
            let neg = invert(r);
            let v = r.read_unquoted();
            sel.tags.push((neg, v));
        }
        "nbt" => {
            let neg = invert(r);
            let c = super::snbt::read_struct(r)?;
            sel.nbts.push((neg, c));
        }
        "scores" => {
            r.expect('{')?;
            r.skip_ws();
            while r.can_read() && r.peek() != '}' {
                r.skip_ws();
                let k = r.read_unquoted();
                r.skip_ws();
                r.expect('=')?;
                r.skip_ws();
                let rg = IRange::read(r)?;
                sel.scores.push((k, rg));
                r.skip_ws();
                if r.can_read() && r.peek() == ',' {
                    r.skip();
                }
            }
            r.expect('}')?;
        }
        _ => {
            r.cursor = opt_start;
            return Err(CmdErr::at("argument.entity.options.unknown", &[s(name)], r));
        }
    }
    Ok(())
}

fn rot_of(srv: &Server, t: Target) -> (f32, f32) {
    match t {
        Target::Player(i) => (srv.players[i].pitch, srv.players[i].yaw),
        Target::Mob(i) => (srv.mobs.list[i].pitch, srv.mobs.list[i].yaw),
        Target::Other(e) => (0.0, crate::cmd_sel::other_yaw(srv, e)),
    }
}

/// rk.g(float) wrapDegrees (1.16: f % 360, ≥180 이면 −360, <−180 이면 +360)
pub fn wrapf(v: f32) -> f32 {
    let mut f = v % 360.0;
    if f >= 180.0 {
        f -= 360.0;
    }
    if f < -180.0 {
        f += 360.0;
    }
    f
}

impl Sel13 {
    /// 하나만 고를 수 있나 (dk single 검사용 getMaxResults)
    pub fn single(&self) -> bool {
        self.max <= 1
    }

    fn test(&self, srv: &Server, t: Target, pos: (f64, f64, f64)) -> bool {
        if self.type_player && !t.is_player() {
            return false;
        }
        if self.alive_only && !t.alive(srv) {
            return false;
        }
        for (neg, n) in &self.names {
            if (t.name(srv) == *n) == *neg {
                return false;
            }
        }
        if let Some(l) = &self.level {
            let Target::Player(i) = t else { return false };
            if !l.matches(srv.players[i].xp_level) {
                return false;
            }
        }
        for (neg, m) in &self.modes {
            let Target::Player(i) = t else { return false };
            if (srv.players[i].mode == *m) == *neg {
                return false;
            }
        }
        for (neg, team) in &self.teams {
            let key = match t {
                Target::Player(i) => srv.players[i].name.clone(),
                Target::Mob(_) => t.uuid_name(srv),
                Target::Other(_) => t.uuid_name(srv),
            };
            let own = srv.scoreboard.team_of(&key);
            // fd team: 팀이 없으면 "" 와 견준다 (1.16 `s.isEmpty() ? team == null : team.getName().equals(s)`)
            let ok = if team.is_empty() { own.is_none() } else { own == Some(team.as_str()) };
            if ok == *neg {
                return false;
            }
        }
        for (neg, ty) in &self.types {
            if (type16(srv, t) == *ty) == *neg {
                return false;
            }
        }
        if !self.type_tags.is_empty() {
            let ty = type16(srv, t);
            let act = crate::datapack::active();
            for (neg, tag) in &self.type_tags {
                let has = act.as_ref().is_some_and(|a| a.tags.entity_has(tag, &ty));
                if has == *neg {
                    return false;
                }
            }
        }
        for (neg, tag) in &self.tags {
            let tags = crate::tags::get(srv, t);
            let has = if tag.is_empty() { tags.is_empty() } else { tags.iter().any(|x| x == tag) };
            if has == *neg {
                return false;
            }
        }
        for (neg, want) in &self.nbts {
            let have = crate::cmd_run::entity_nbt(srv, t);
            if super::data::nbt_compare(&crate::nbt::Tag::Compound(want.clone()), &crate::nbt::Tag::Compound(have), true) == *neg {
                return false;
            }
        }
        for (obj, rg) in &self.scores {
            let name = match t {
                Target::Player(i) => srv.players[i].name.clone(),
                _ => t.uuid_name(srv),
            };
            if srv.scoreboard.objective(obj).is_none() {
                return false;
            }
            match srv.scoreboard.score(&name, obj) {
                Some(sc) if rg.matches(sc.value) => {}
                _ => return false,
            }
        }
        let (xr, yr) = rot_of(srv, t);
        if let Some(rg) = &self.xrot {
            if !rg.matches_wrapped(wrapf(xr) as f64) {
                return false;
            }
        }
        if let Some(rg) = &self.yrot {
            if !rg.matches_wrapped(wrapf(yr) as f64) {
                return false;
            }
        }
        if self.dx.is_some() || self.dy.is_some() || self.dz.is_some() {
            let (dx, dy, dz) = (self.dx.unwrap_or(0.0), self.dy.unwrap_or(0.0), self.dz.unwrap_or(0.0));
            let b = [pos.0 + dx.min(0.0), pos.1 + dy.min(0.0), pos.2 + dz.min(0.0), pos.0 + dx.max(0.0) + 1.0, pos.1 + dy.max(0.0) + 1.0, pos.2 + dz.max(0.0) + 1.0];
            let e = t.aabb(srv);
            if !(e[3] > b[0] && e[0] < b[3] && e[4] > b[1] && e[1] < b[4] && e[5] > b[2] && e[2] < b[5]) {
                return false;
            }
        }
        if let Some(d) = &self.distance {
            let (x, y, z) = t.pos(srv);
            let d2 = (x - pos.0).powi(2) + (y - pos.1).powi(2) + (z - pos.2).powi(2);
            if !d.matches_sqr(d2) {
                return false;
            }
        }
        true
    }

    /// fb.b(db) findEntities (플레이어만이면 fb.d findPlayers)
    pub fn find(&self, srv: &Server, src: &Src) -> Vec<Target> {
        if let Some(n) = &self.player_name {
            return srv.players.iter().position(|p| p.joined && p.name.eq_ignore_ascii_case(n)).map(Target::Player).into_iter().collect();
        }
        if let Some(u) = self.uuid {
            if let Some(i) = srv.players.iter().position(|p| p.joined && p.uuid == u) {
                return vec![Target::Player(i)];
            }
            if !self.entities {
                return vec![];
            }
            if let Some(i) = srv.mobs.list.iter().position(|m| !m.removed && m.uuid == u) {
                return vec![Target::Mob(i)];
            }
            return crate::cmd_sel::other_eids(srv).into_iter().map(Target::Other).find(|t| t.uuid(srv) == u).into_iter().collect();
        }
        let pos = (self.x.unwrap_or(src.pos.0), self.y.unwrap_or(src.pos.1), self.z.unwrap_or(src.pos.2));
        if self.self_only {
            return match src.ent {
                Some(t) if (self.entities || t.is_player()) && self.test(srv, t, pos) => vec![t],
                _ => vec![],
            };
        }
        let mut list: Vec<Target> = srv.players.iter().enumerate().filter(|(_, p)| p.joined).map(|(i, _)| Target::Player(i)).filter(|&t| self.test(srv, t, pos)).collect();
        if self.entities {
            list.extend(srv.mobs.list.iter().enumerate().filter(|(_, m)| !m.removed).map(|(i, _)| Target::Mob(i)).filter(|&t| self.test(srv, t, pos)));
            list.extend(crate::cmd_sel::other_eids(srv).into_iter().map(Target::Other).filter(|&t| self.test(srv, t, pos)));
        }
        // fb.a(dcn, List) sortAndLimit
        if list.len() > 1 {
            let d2 = |t: &Target| {
                let (x, y, z) = t.pos(srv);
                (x - pos.0).powi(2) + (y - pos.1).powi(2) + (z - pos.2).powi(2)
            };
            match self.order.unwrap_or(Order::Arbitrary) {
                Order::Nearest => list.sort_by(|a, b| d2(a).partial_cmp(&d2(b)).unwrap_or(std::cmp::Ordering::Equal)),
                Order::Furthest => list.sort_by(|a, b| d2(b).partial_cmp(&d2(a)).unwrap_or(std::cmp::Ordering::Equal)),
                Order::Random => {
                    // Collections.shuffle — 서버 난수 (미확인)
                    let mut seed = 0x9E3779B97F4A7C15u64 ^ srv.tick.wrapping_mul(6364136223846793005);
                    for i in (1..list.len()).rev() {
                        seed ^= seed << 13;
                        seed ^= seed >> 7;
                        seed ^= seed << 17;
                        list.swap(i, (seed % (i as u64 + 1)) as usize);
                    }
                }
                Order::Arbitrary => {}
            }
        }
        list.truncate(self.max);
        list
    }
}
