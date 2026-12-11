//! 1.16.5 인수 꼴 (ArgumentType) — 이름은 정품 등록 이름(commands.json 의 parser), 읽기는 그 클래스의 parse 그대로.
//! brigadier:integer/double/bool/string · entity(ea) · score_holder(fj) · vec3(ef)/block_pos(ee)/rotation(eg)/swizzle(eh) ·
//! block_state(dd)/block_predicate(df) · item_stack(dl) · nbt_compound_tag(eh)/nbt_tag/nbt_path(ei) · objective(dz) ·
//! resource_location(dq) · time(fm) · message(dw) · mob_effect(dx) · entity_summon(dg) · int_range/float_range(bz)

use super::data::{table, NbtPath};
use super::reader::{s, CmdErr, Reader};
use super::sel::Sel13;
use crate::nbt::{Compound, Tag};
use crate::server::Server;

#[derive(Clone, Debug)]
pub enum ArgT {
    Int(i32, i32),
    Double(f64, f64),
    Float(f32, f32),
    Bool,
    Word,
    Str,
    Greedy,
    /// (하나만, 플레이어만)
    Entity(bool, bool),
    /// (하나만)
    ScoreHolder(bool),
    Vec3,
    BlockPos,
    Rotation,
    Swizzle,
    Anchor,
    Block,
    BlockPred,
    Item,
    Compound,
    NbtTag,
    NbtPath,
    Objective,
    Res,
    Time,
    Message,
    Effect,
    EntityType,
    IntRange,
    Operation,
    /// ---- isdpack2 ---- ev FunctionArgument (`ns:path` · `#ns:tag`)
    Function,
    /// ---- isdpack2 ---- ez ItemPredicateArgument (`아이템{nbt}` · `#태그{nbt}`)
    ItemPred,
    // ---- iscmd2 ---- 1.16.5 나머지 인수 꼴
    /// dg ComponentArgument (Gson lenient JSON 하나)
    Component,
    /// df ColorArgument
    Color,
    /// du ObjectiveCriteriaArgument
    Criteria,
    /// ea ScoreboardSlotArgument
    ScoreSlot,
    /// ec TeamArgument (이름만 읽고 실행 때 찾는다)
    Team,
    /// el ColumnPosArgument (정수 x z)
    ColumnPos,
    /// eq Vec2Argument (실수 x z, 가운데 맞춤)
    Vec2,
    /// ee UuidArgument
    Uuid,
    /// dn ItemEnchantmentArgument
    Enchant,
    /// de AngleArgument
    Angle,
    /// dm GameProfileArgument
    Profile,
    /// dw ParticleArgument
    Particle,
    /// eb SlotArgument
    ItemSlot,
    /// di DimensionArgument
    Dimension,
}

#[derive(Clone, Debug)]
pub enum Val {
    None,
    Int(i32),
    Double(f64),
    Float(f32),
    Bool(bool),
    Str(String),
    Entity(Sel13),
    /// None = `*`
    Holder(Option<Sel13>, String),
    Coords(Coords),
    Rot([(bool, f64); 2]),
    Swizzle([bool; 3]),
    Eyes(bool),
    /// (상태 번호, nbt) / 맞춤(블록, 지정 속성들, nbt)
    Block(u32, Option<Compound>),
    BlockPred(usize, Vec<(usize, usize)>, Option<Compound>),
    Item(String, Option<Compound>),
    Compound(Compound),
    Tag(Tag),
    Path(NbtPath),
    IRange(IRange),
    Message(String, Vec<(usize, usize, Sel13)>),
    /// ---- isdpack2 ---- (태그?, id) — 실행 때 찾는다 (ev: 없으면 arguments.function(.tag).unknown)
    Func(bool, String),
    /// ---- isdpack2 ---- 블록 태그 맞춤 (eg.c): 태그 id · 글자 속성들 · nbt — 실행 때 태그를 찾는다 (없으면 arguments.block.tag.unknown)
    BlockTag(String, Vec<(String, String)>, Option<Compound>),
    /// ---- isdpack2 ---- 아이템 맞춤 (ez.a / ez.c): (태그?, id, nbt)
    ItemPred(bool, String, Option<Compound>),
    /// ---- iscmd2 ---- 성분 JSON (serde 꼴)
    Json(serde_json::Value),
    /// ---- iscmd2 ---- 각도 (상대?, 값)
    Angle(bool, f32),
    /// ---- iscmd2 ---- 게임 프로필: 선택자 또는 이름
    Profile(Option<Sel13>, String),
    /// ---- iscmd2 ---- 입자 (1.16 id, 뒤 옵션: dust 색·크기 / block 상태 / item)
    Particle(String, ParticleOpt),
    /// ---- iscmd2 ---- UUID
    Uuid(u128),
}

/// ---- iscmd2 ---- 입자 옵션 (hf ParticleOptions 의 읽은 꼴)
#[derive(Clone, Debug)]
pub enum ParticleOpt {
    None,
    Dust(f32, f32, f32, f32),
    Block(u32),
    Item(String),
}

#[derive(Clone, Debug)]
pub enum Coords {
    /// (상대?, 값) × 3 — et WorldCoordinate
    World([(bool, f64); 3]),
    /// ^ 좌·위·앞 — ev LocalCoordinates
    Local([f64; 3]),
}

// ───────── 범위 (bz MinMaxBounds) ─────────

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IRange {
    pub min: Option<i32>,
    pub max: Option<i32>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FRange {
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// bz.a(StringReader) 숫자 하나 (`..` 앞에서 멈춘다). 비면 None
fn range_num(r: &mut Reader, int: bool) -> Result<Option<String>, CmdErr> {
    let start = r.cursor;
    while r.can_read() {
        let c = r.peek();
        let ok = c.is_ascii_digit() || c == '-' || (c == '.' && !(r.can_read_n(2) && r.peek_at(1) == '.'));
        if !ok {
            break;
        }
        r.skip();
    }
    let t = r.read_slice(start);
    if t.is_empty() {
        return Ok(None);
    }
    let bad = if int { t.parse::<i32>().is_err() } else { super::reader::java_double(&t).is_none() };
    if bad {
        r.cursor = start;
        let key = if int { "parsing.int.invalid" } else { "parsing.double.invalid" };
        return Err(CmdErr::at(key, &[s(&t)], r));
    }
    Ok(Some(t))
}

fn range_text(r: &mut Reader, int: bool) -> Result<(Option<String>, Option<String>), CmdErr> {
    if !r.can_read() {
        return Err(CmdErr::at("argument.range.empty", &[], r));
    }
    let start = r.cursor;
    let min = range_num(r, int)?;
    let max = if r.can_read_n(2) && r.peek() == '.' && r.peek_at(1) == '.' {
        r.skip();
        r.skip();
        range_num(r, int)?
    } else {
        min.clone()
    };
    if min.is_none() && max.is_none() {
        r.cursor = start;
        return Err(CmdErr::at("argument.range.empty", &[], r));
    }
    Ok((min, max))
}

impl IRange {
    pub fn read(r: &mut Reader) -> Result<IRange, CmdErr> {
        let start = r.cursor;
        let (a, b) = range_text(r, true)?;
        let g = IRange { min: a.map(|v| v.parse().unwrap()), max: b.map(|v| v.parse().unwrap()) };
        if let (Some(x), Some(y)) = (g.min, g.max) {
            if x > y {
                r.cursor = start;
                return Err(CmdErr::at("argument.range.swapped", &[], r));
            }
        }
        Ok(g)
    }
    pub fn matches(&self, v: i32) -> bool {
        self.min.is_none_or(|m| m <= v) && self.max.is_none_or(|m| v <= m)
    }
}

impl FRange {
    pub fn read(r: &mut Reader) -> Result<FRange, CmdErr> {
        Self::read_map(r, |v| v)
    }
    fn read_map(r: &mut Reader, f: fn(f64) -> f64) -> Result<FRange, CmdErr> {
        let start = r.cursor;
        let (a, b) = range_text(r, false)?;
        let g = FRange { min: a.map(|v| f(super::reader::java_double(&v).unwrap())), max: b.map(|v| f(super::reader::java_double(&v).unwrap())) };
        if let (Some(x), Some(y)) = (g.min, g.max) {
            if x > y {
                r.cursor = start;
                return Err(CmdErr::at("argument.range.swapped", &[], r));
            }
        }
        Ok(g)
    }
    /// x_rotation/y_rotation: bz.c.a(reader, MathHelper::g) — 읽은 값을 wrapDegrees (float)
    pub fn read_wrapped(r: &mut Reader) -> Result<FRange, CmdErr> {
        Self::read_map(r, |v| super::sel::wrapf(v as f32) as f64)
    }
    pub fn matches(&self, v: f64) -> bool {
        self.min.is_none_or(|m| m <= v) && self.max.is_none_or(|m| v <= m)
    }
    pub fn matches_wrapped(&self, v: f64) -> bool {
        self.matches(v)
    }
    /// bz.c.d(double) matchesSqr — 범위를 제곱해 비교
    pub fn matches_sqr(&self, d2: f64) -> bool {
        self.min.is_none_or(|m| m * m <= d2) && self.max.is_none_or(|m| d2 <= m * m)
    }
}

// ───────── 좌표 (es/et/ev) ─────────

fn world_coord(r: &mut Reader, int: bool, center: bool) -> Result<(bool, f64), CmdErr> {
    if r.can_read() && r.peek() == '^' {
        return Err(CmdErr::at("argument.pos.mixed", &[], r));
    }
    if !r.can_read() {
        let k = if int { "argument.pos.missing.int" } else { "argument.pos.missing.double" };
        return Err(CmdErr::at(k, &[], r));
    }
    if r.peek() == '~' {
        r.skip();
        let v = if r.can_read() && r.peek() != ' ' { r.read_double()? } else { 0.0 };
        return Ok((true, v));
    }
    if int {
        return Ok((false, r.read_int()? as f64));
    }
    let start = r.cursor;
    let v = r.read_double()?;
    let text = r.read_slice(start);
    // et.a(reader, center): 소수점이 없으면 +0.5
    Ok((false, if center && !text.contains('.') { v + 0.5 } else { v }))
}

fn local_coord(r: &mut Reader) -> Result<f64, CmdErr> {
    if !(r.can_read() && r.peek() == '^') {
        return Err(CmdErr::at("argument.pos.mixed", &[], r));
    }
    r.skip();
    Ok(if r.can_read() && r.peek() != ' ' { r.read_double()? } else { 0.0 })
}

fn coords(r: &mut Reader, int: bool) -> Result<Coords, CmdErr> {
    let start = r.cursor;
    if r.can_read() && r.peek() == '^' {
        let mut v = [0.0; 3];
        for (i, slot) in v.iter_mut().enumerate() {
            if i > 0 {
                if !(r.can_read() && r.peek() == ' ') {
                    r.cursor = start;
                    return Err(CmdErr::at("argument.pos3d.incomplete", &[], r));
                }
                r.skip();
            }
            *slot = local_coord(r)?;
        }
        return Ok(Coords::Local(v));
    }
    let mut v = [(false, 0.0); 3];
    for (i, slot) in v.iter_mut().enumerate() {
        if i > 0 {
            if !(r.can_read() && r.peek() == ' ') {
                r.cursor = start;
                return Err(CmdErr::at("argument.pos3d.incomplete", &[], r));
            }
            r.skip();
        }
        *slot = world_coord(r, int, !int && i != 1)?;
    }
    Ok(Coords::World(v))
}

/// MathHelper.sin/cos 표 (65536칸)
fn mcos(f: f32) -> f32 {
    crate::bow::msin(f + std::f32::consts::FRAC_PI_2)
}

impl Coords {
    /// ef/ee getPosition(source)
    pub fn pos(&self, src: &super::Src) -> (f64, f64, f64) {
        match self {
            Coords::World(v) => {
                let b = [src.pos.0, src.pos.1, src.pos.2];
                let f = |i: usize| if v[i].0 { b[i] + v[i].1 } else { v[i].1 };
                (f(0), f(1), f(2))
            }
            Coords::Local([left, up, fwd]) => {
                let (xr, yr) = src.rot;
                let rad = 0.017453292f32;
                let (f, f1) = (mcos((yr + 90.0) * rad), crate::bow::msin((yr + 90.0) * rad));
                let (f2, f3) = (mcos(-xr * rad), crate::bow::msin(-xr * rad));
                let (f4, f5) = (mcos((-xr + 90.0) * rad), crate::bow::msin((-xr + 90.0) * rad));
                let v1 = ((f * f2) as f64, f3 as f64, (f1 * f2) as f64);
                let v2 = ((f * f4) as f64, f5 as f64, (f1 * f4) as f64);
                // v1 × v2 × -1
                let v3 = (-(v1.1 * v2.2 - v1.2 * v2.1), -(v1.2 * v2.0 - v1.0 * v2.2), -(v1.0 * v2.1 - v1.1 * v2.0));
                let base = src.anchored_pos();
                (
                    base.0 + v1.0 * fwd + v2.0 * up + v3.0 * left,
                    base.1 + v1.1 * fwd + v2.1 * up + v3.1 * left,
                    base.2 + v1.2 * fwd + v2.2 * up + v3.2 * left,
                )
            }
        }
    }
    pub fn block(&self, src: &super::Src) -> (i32, i32, i32) {
        let (x, y, z) = self.pos(src);
        (x.floor() as i32, y.floor() as i32, z.floor() as i32)
    }
}

// ───────── 블록 상태 (de BlockStateParser) ─────────

fn block_props(r: &mut Reader, b: &super::data::Block, sel_only: bool) -> Result<Vec<(usize, usize)>, CmdErr> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    r.skip();
    r.skip_ws();
    while r.can_read() && r.peek() != ']' {
        r.skip_ws();
        let start = r.cursor;
        let name = r.read_string()?;
        let Some(pi) = b.props.iter().position(|(n, _)| *n == name) else {
            r.cursor = start;
            return Err(CmdErr::at("argument.block.property.unknown", &[s(&b.name), s(&name)], r));
        };
        if out.iter().any(|(p, _)| *p == pi) {
            r.cursor = start;
            return Err(CmdErr::at("argument.block.property.duplicate", &[s(&name), s(&b.name)], r));
        }
        r.skip_ws();
        if !r.can_read() || r.peek() != '=' {
            return Err(CmdErr::at("argument.block.property.novalue", &[s(&name), s(&b.name)], r));
        }
        r.skip();
        r.skip_ws();
        let vstart = r.cursor;
        let v = r.read_string()?;
        let Some(vi) = b.props[pi].1.iter().position(|x| *x == v) else {
            r.cursor = vstart;
            return Err(CmdErr::at("argument.block.property.invalid", &[s(&b.name), s(&v), s(&name)], r));
        };
        out.push((pi, vi));
        r.skip_ws();
        if r.can_read() && r.peek() == ',' {
            r.skip();
            continue;
        }
        break;
    }
    let _ = sel_only;
    if !r.can_read() || r.peek() != ']' {
        return Err(CmdErr::at("argument.block.property.unclosed", &[], r));
    }
    r.skip();
    Ok(out)
}

/// ---- isdpack2 ---- ei.f()+h(): `#태그` 와 글자 속성 (이름·값 검사 없음 — 실행 때 맞춘다)
fn block_tag(r: &mut Reader) -> Result<Val, CmdErr> {
    r.expect('#')?;
    let id = super::sel::read_res(r)?;
    let mut props: Vec<(String, String)> = Vec::new();
    if r.can_read() && r.peek() == '[' {
        r.skip();
        let mut vstart: Option<usize> = None;
        r.skip_ws();
        while r.can_read() && r.peek() != ']' {
            r.skip_ws();
            let at = r.cursor;
            let k = r.read_string()?;
            if props.iter().any(|(x, _)| *x == k) {
                r.cursor = at;
                // 정품은 블록 이름 자리에 null (태그엔 블록이 없다)
                return Err(CmdErr::at("argument.block.property.duplicate", &[s(&k), s("null")], r));
            }
            r.skip_ws();
            if !r.can_read() || r.peek() != '=' {
                r.cursor = at;
                return Err(CmdErr::at("argument.block.property.novalue", &[s(&k), s("null")], r));
            }
            r.skip();
            r.skip_ws();
            vstart = Some(r.cursor);
            let v = r.read_string()?;
            props.push((k, v));
            r.skip_ws();
            if r.can_read() {
                vstart = None;
                if r.peek() != ',' {
                    if r.peek() != ']' {
                        return Err(CmdErr::at("argument.block.property.unclosed", &[], r));
                    }
                    break;
                }
                r.skip();
            }
        }
        if r.can_read() {
            r.skip();
        } else {
            if let Some(v) = vstart {
                r.cursor = v;
            }
            return Err(CmdErr::at("argument.block.property.unclosed", &[], r));
        }
    }
    let nbt = if r.can_read() && r.peek() == '{' { Some(super::snbt::read_struct(r)?) } else { None };
    Ok(Val::BlockTag(id, props, nbt))
}

fn block_any(r: &mut Reader, pred: bool) -> Result<Val, CmdErr> {
    if pred && r.can_read() && r.peek() == '#' {
        // ---- isdpack2 ---- eg: 태그는 읽기만 하고 실행 때 찾는다
        return block_tag(r);
    }
    if !pred && r.can_read() && r.peek() == '#' {
        // ei.f(): a.create() — 문맥 없는 오류 (정품 1.16.5 서버 대조)
        return Err(CmdErr::new("argument.block.tag.disallowed", &[]));
    }
    let start = r.cursor;
    let id = super::sel::read_res(r)?;
    let full = super::sel::res_norm(&id).unwrap_or(id.clone());
    let t = table();
    // ---- content1165 ---- 모드 v5 블록 이름 (`모드id:이름`, 상태 0): 와이어 상태 번호(v5map — 정품 끝 뒤)로 싣는다 → setblock·fill 이 그 칸으로
    if !pred && !full.starts_with("minecraft:") {
        if let Some(st) = crate::v5::block::with(|s| s.num(&full)).and_then(|n| crate::v1165::v5map::state_down(n << 4)) {
            let nbt = if r.can_read() && r.peek() == '{' { Some(super::snbt::read_struct(r)?) } else { None };
            return Ok(Val::Block(st, nbt));
        }
    }
    let Some(bi) = t.blocks.iter().position(|b| b.name == full) else {
        r.cursor = start;
        return Err(CmdErr::at("argument.block.id.invalid", &[s(&full)], r));
    };
    let b = &t.blocks[bi];
    let props = if r.can_read() && r.peek() == '[' { block_props(r, b, pred)? } else { vec![] };
    let nbt = if r.can_read() && r.peek() == '{' { Some(super::snbt::read_struct(r)?) } else { None };
    if pred {
        return Ok(Val::BlockPred(bi, props, nbt));
    }
    let def = t.decode(b.default).map(|(_, v)| v).unwrap_or_default();
    let mut vals = def;
    for (p, v) in props {
        vals[p] = v;
    }
    Ok(Val::Block(b.state(&vals), nbt))
}

// ───────── 실행 ─────────

fn entity_arg(r: &mut Reader, single: bool, players: bool) -> Result<Sel13, CmdErr> {
    let sel = super::sel::parse(r)?;
    if sel.max > 1 && single {
        r.cursor = 0;
        let k = if players { "argument.player.toomany" } else { "argument.entity.toomany" };
        return Err(CmdErr::at(k, &[], r));
    }
    if sel.entities && players && !sel.self_only {
        r.cursor = 0;
        return Err(CmdErr::at("argument.player.entities", &[], r));
    }
    Ok(sel)
}

pub fn parse(srv: &Server, t: &ArgT, r: &mut Reader) -> Result<Val, CmdErr> {
    let _ = srv;
    Ok(match t {
        ArgT::Int(lo, hi) => {
            let start = r.cursor;
            let v = r.read_int()?;
            if v < *lo {
                r.cursor = start;
                return Err(CmdErr::at("argument.integer.low", &[s(lo), s(v)], r));
            }
            if v > *hi {
                r.cursor = start;
                return Err(CmdErr::at("argument.integer.big", &[s(hi), s(v)], r));
            }
            Val::Int(v)
        }
        ArgT::Double(lo, hi) => {
            let start = r.cursor;
            let v = r.read_double()?;
            if v < *lo || v > *hi {
                r.cursor = start;
                let (k, b) = if v < *lo { ("argument.double.low", *lo) } else { ("argument.double.big", *hi) };
                return Err(CmdErr::at(k, &[s(crate::cmd::jnum(b)), s(crate::cmd::jnum(v))], r));
            }
            Val::Double(v)
        }
        ArgT::Float(lo, hi) => {
            let start = r.cursor;
            let v = r.read_float()?;
            if v < *lo || v > *hi {
                r.cursor = start;
                let (k, b) = if v < *lo { ("argument.float.low", *lo) } else { ("argument.float.big", *hi) };
                return Err(CmdErr::at(k, &[s(crate::cmd::jnum(b as f64)), s(crate::cmd::jnum(v as f64))], r));
            }
            Val::Float(v)
        }
        ArgT::Bool => Val::Bool(r.read_bool()?),
        ArgT::Word => Val::Str(r.read_unquoted()),
        ArgT::Str => Val::Str(r.read_string()?),
        ArgT::Greedy => {
            let v = r.remaining();
            r.cursor = r.s.len();
            Val::Str(v)
        }
        ArgT::Entity(single, players) => Val::Entity(entity_arg(r, *single, *players)?),
        ArgT::ScoreHolder(_) => {
            if r.can_read() && r.peek() == '@' {
                let sel = super::sel::parse(r)?;
                Val::Holder(Some(sel), String::new())
            } else {
                let start = r.cursor;
                while r.can_read() && r.peek() != ' ' {
                    r.skip();
                }
                let n = r.read_slice(start);
                if n == "*" {
                    Val::Holder(None, n)
                } else {
                    Val::Holder(None, n)
                }
            }
        }
        ArgT::Vec3 => Val::Coords(coords(r, false)?),
        ArgT::BlockPos => Val::Coords(coords(r, true)?),
        ArgT::Rotation => {
            let start = r.cursor;
            let a = world_coord(r, false, false)?;
            if !(r.can_read() && r.peek() == ' ') {
                r.cursor = start;
                return Err(CmdErr::at("argument.rotation.incomplete", &[], r));
            }
            r.skip();
            let b = world_coord(r, false, false)?;
            // eg: (yaw, pitch) 순서로 적는다 — [0]=y_rot, [1]=x_rot
            Val::Rot([a, b])
        }
        ArgT::Swizzle => {
            let start = r.cursor;
            let mut f = [false; 3];
            while r.can_read() && r.peek() != ' ' {
                let c = r.read();
                let i = match c {
                    'x' => 0,
                    'y' => 1,
                    'z' => 2,
                    _ => {
                        r.cursor = start;
                        return Err(CmdErr::at("arguments.swizzle.invalid", &[], r));
                    }
                };
                if f[i] {
                    r.cursor = start;
                    return Err(CmdErr::at("arguments.swizzle.invalid", &[], r));
                }
                f[i] = true;
            }
            Val::Swizzle(f)
        }
        ArgT::Anchor => {
            let start = r.cursor;
            let v = r.read_unquoted();
            match v.as_str() {
                "eyes" => Val::Eyes(true),
                "feet" => Val::Eyes(false),
                _ => {
                    r.cursor = start;
                    return Err(CmdErr::at("argument.anchor.invalid", &[s(&v)], r));
                }
            }
        }
        ArgT::Block => block_any(r, false)?,
        ArgT::BlockPred => block_any(r, true)?,
        ArgT::Item => {
            if r.can_read() && r.peek() == '#' {
                // ey.f(): a.create() — 문맥 없음
                return Err(CmdErr::new("argument.item.tag.disallowed", &[]));
            }
            let start = r.cursor;
            let id = super::sel::read_res(r)?;
            let full = super::sel::res_norm(&id).unwrap_or(id.clone());
            // ---- content1165 ---- 모드 v5 아이템·블록 아이템 이름 (`모드id:이름`) — 1.12 옛 명령(cmd_item item_row)이 그대로 받는다
            let v5 = !full.starts_with("minecraft:") && crate::block::item_by_name(&full).is_some();
            // ---- bug1165 ---- 1.16.5 모드: 1.13 표에 없는 1.14~1.16 새 아이템 (쇠뇌·삼지창 …) — 정품 1.16.5 ey(ItemParser) 는 Registry.ITEM 전부를 받는다
            let ext = crate::flat::on() && crate::flat::item_named(&full).is_some();
            // ---- fin1165 ---- 1.16 등록 아이템 전부 (껍질 나무 oak_wood 처럼 1.13 표에 이름이 없던 것)
            let reg16 = crate::flat::on() && crate::v1165::tables::item12_named(&full).is_some();
            if !v5 && !ext && !reg16 && !table().item_names.iter().any(|n| *n == full) {
                r.cursor = start;
                return Err(CmdErr::at("argument.item.id.invalid", &[s(&full)], r));
            }
            let nbt = if r.can_read() && r.peek() == '{' { Some(super::snbt::read_struct(r)?) } else { None };
            Val::Item(full, nbt)
        }
        ArgT::Compound => Val::Compound(super::snbt::read_struct(r)?),
        ArgT::NbtTag => Val::Tag(super::snbt::read_value(r)?),
        ArgT::NbtPath => Val::Path(NbtPath::read(r)?),
        ArgT::Objective => Val::Str(r.read_unquoted()),
        ArgT::Res => {
            let id = super::sel::read_res(r)?;
            Val::Str(super::sel::res_norm(&id).unwrap_or(id))
        }
        ArgT::Time => {
            let f = r.read_float()?;
            let u = r.read_unquoted();
            let m = match u.as_str() {
                "" | "t" => 1.0,
                "s" => 20.0,
                "d" => 24000.0,
                _ => return Err(CmdErr::at("argument.time.invalid_unit", &[], r)),
            };
            let v = (f * m as f32).round() as i32;
            if v < 0 {
                return Err(CmdErr::at("argument.time.invalid_tick_count", &[], r));
            }
            Val::Int(v)
        }
        ArgT::Message => {
            // dw.a.a(reader, allowSelectors): '@' 마다 선택자를 읽어 둔다
            let start = r.cursor;
            let text = r.remaining();
            let mut sels = Vec::new();
            while r.can_read() {
                if r.peek() == '@' {
                    let at = r.cursor;
                    if r.can_read_n(2) && matches!(r.peek_at(1), 'p' | 'a' | 'r' | 's' | 'e') {
                        let sel = super::sel::parse(r)?;
                        sels.push((at - start, r.cursor - start, sel));
                        continue;
                    }
                }
                r.skip();
            }
            Val::Message(text, sels)
        }
        ArgT::Effect => {
            let start = r.cursor;
            let id = super::sel::read_res(r)?;
            let full = super::sel::res_norm(&id).unwrap_or(id.clone());
            if !table().effects.iter().any(|n| *n == full) {
                let _ = start;
                return Err(CmdErr::new("effect.effectNotFound", &[s(&full)]));
            }
            Val::Str(full)
        }
        ArgT::EntityType => {
            let start = r.cursor;
            let id = super::sel::read_res(r)?;
            let full = super::sel::res_norm(&id).unwrap_or(id.clone());
            // ---- content1165 ---- 모드 v5 몹 이름 (`모드id:이름` — 옛 summon 이 v5::ent::summon_cmd 로)
            if !super::sel::known_type(&full) && (full.starts_with("minecraft:") || crate::v5::ent::by_name(&full).is_none()) {
                let _ = start;
                return Err(CmdErr::new("entity.notFound", &[s(&full)]));
            }
            Val::Str(full)
        }
        ArgT::IntRange => Val::IRange(IRange::read(r)?),
        // ---- isdpack2 ---- ev.a(StringReader)
        ArgT::Function => {
            let tag = r.can_read() && r.peek() == '#';
            if tag {
                r.skip();
            }
            Val::Func(tag, super::sel::read_res(r)?)
        }
        // ---- isdpack2 ---- ez.a → ey(reader, true).h(): `#태그` 또는 아이템 이름, 그 뒤 {nbt}
        ArgT::ItemPred => {
            let (tag, id) = if r.can_read() && r.peek() == '#' {
                r.skip();
                (true, super::sel::read_res(r)?)
            } else {
                let start = r.cursor;
                let id = super::sel::read_res(r)?;
                if !table().item_names.iter().any(|n| *n == id) {
                    r.cursor = start;
                    return Err(CmdErr::at("argument.item.id.invalid", &[s(&id)], r));
                }
                (false, id)
            };
            let nbt = if r.can_read() && r.peek() == '{' { Some(super::snbt::read_struct(r)?) } else { None };
            Val::ItemPred(tag, id, nbt)
        }

        // ---- iscmd2 ---- dg: nr.a.a(StringReader) — Gson lenient 로 값 하나, 빈 값이면 "empty"
        ArgT::Component => {
            let rest = r.remaining();
            match json_prefix(&rest) {
                Ok((v, used)) => {
                    if let Err(m) = component_ok(&v) {
                        return Err(CmdErr::at("argument.component.invalid", &[s(m)], r));
                    }
                    // nr.a.a: 커서 += pos - lineStart + 1 (값 다음 한 글자를 더 넘긴다 — 정품 그대로)
                    r.cursor = (r.cursor + used + 1).min(r.s.len());
                    Val::Json(v)
                }
                Err(m) => return Err(CmdErr::at("argument.component.invalid", &[s(m)], r)),
            }
        }
        // df: k.b(이름) 이고 꾸밈(굵게 …)이 아닌 것 (reset 은 된다)
        ArgT::Color => {
            let v = r.read_unquoted();
            let clean: String = v.to_ascii_lowercase().chars().filter(|c| c.is_ascii_lowercase()).collect();
            match COLORS.iter().position(|c| c.replace('_', "") == clean) {
                Some(_) => Val::Str(COLORS[COLORS.iter().position(|c| c.replace('_', "") == clean).unwrap()].to_string()),
                None => return Err(CmdErr::new("argument.color.invalid", &[s(&v)])),
            }
        }
        // du: 빈칸까지 읽고 ddq.a(이름)
        ArgT::Criteria => {
            let start = r.cursor;
            while r.can_read() && r.peek() != ' ' {
                r.skip();
            }
            let v = r.read_slice(start);
            if !criteria_ok(&v) {
                r.cursor = start;
                return Err(CmdErr::new("argument.criteria.invalid", &[s(&v)]));
            }
            Val::Str(v)
        }
        // ea: readUnquotedString → ddn.j
        ArgT::ScoreSlot => {
            let v = r.read_unquoted();
            match crate::scoreboard::slot_id(&v) {
                Some(i) => Val::Int(i as i32),
                None => return Err(CmdErr::new("argument.scoreboardDisplaySlot.invalid", &[s(&v)])),
            }
        }
        ArgT::Team => Val::Str(r.read_unquoted()),
        // el / eq: 두 좌표 (y 는 상대 0)
        ArgT::ColumnPos | ArgT::Vec2 => {
            let int = matches!(t, ArgT::ColumnPos);
            let start = r.cursor;
            if !r.can_read() {
                return Err(CmdErr::at("argument.pos2d.incomplete", &[], r));
            }
            let a = world_coord(r, int, !int)?;
            if !(r.can_read() && r.peek() == ' ') {
                r.cursor = start;
                return Err(CmdErr::at("argument.pos2d.incomplete", &[], r));
            }
            r.skip();
            let b = world_coord(r, int, !int)?;
            Val::Coords(Coords::World([a, (true, 0.0), b]))
        }
        // ee: ^([-A-Fa-f0-9]+) 를 UUID.fromString
        ArgT::Uuid => {
            let start = r.cursor;
            let mut end = start;
            while end < r.s.len() && (r.s[end].is_ascii_hexdigit() || r.s[end] == '-') {
                end += 1;
            }
            let txt: String = r.s[start..end].iter().collect();
            match java_uuid_from_string(&txt) {
                Some(u) if !txt.is_empty() => {
                    r.cursor = end;
                    Val::Uuid(u)
                }
                _ => return Err(CmdErr::new("argument.uuid.invalid", &[])),
            }
        }
        // dn: 마법 등록표에 없으면 enchantment.unknown (문맥 없음)
        ArgT::Enchant => {
            let id = super::sel::read_res(r)?;
            if !table().enchantments.iter().any(|n| *n == id) {
                return Err(CmdErr::new("enchantment.unknown", &[s(&id)]));
            }
            Val::Str(id)
        }
        // de: 비면 angle.incomplete, `~` 상대
        ArgT::Angle => {
            if !r.can_read() {
                return Err(CmdErr::at("argument.angle.incomplete", &[], r));
            }
            let rel = if r.peek() == '~' {
                r.skip();
                true
            } else {
                false
            };
            let v = if r.can_read() && r.peek() != ' ' { r.read_float()? } else { 0.0 };
            Val::Angle(rel, v)
        }
        // dm: `@` 이면 선택자(플레이어만), 아니면 빈칸까지 이름
        ArgT::Profile => {
            if r.can_read() && r.peek() == '@' {
                let sel = super::sel::parse(r)?;
                if sel.entities && !sel.self_only {
                    r.cursor = 0;
                    return Err(CmdErr::at("argument.player.entities", &[], r));
                }
                Val::Profile(Some(sel), String::new())
            } else {
                let start = r.cursor;
                while r.can_read() && r.peek() != ' ' {
                    r.skip();
                }
                Val::Profile(None, r.read_slice(start))
            }
        }
        // dw: 등록표 이름 → 종류별 옵션 (hf 의 DESERIALIZER)
        ArgT::Particle => {
            let id = super::sel::read_res(r)?;
            if !PARTICLES.iter().any(|p| *p == id.trim_start_matches("minecraft:")) || !id.starts_with("minecraft:") {
                return Err(CmdErr::new("particle.notFound", &[s(&id)]));
            }
            let short = id.trim_start_matches("minecraft:");
            let opt = match short {
                "dust" => {
                    let mut v = [0f32; 4];
                    for slot in v.iter_mut() {
                        r.expect(' ')?;
                        *slot = r.read_float()?;
                    }
                    ParticleOpt::Dust(v[0], v[1], v[2], v[3])
                }
                "block" | "falling_dust" => {
                    r.expect(' ')?;
                    match block_any(r, false)? {
                        Val::Block(st, _) => ParticleOpt::Block(st),
                        _ => ParticleOpt::None,
                    }
                }
                "item" => {
                    r.expect(' ')?;
                    match parse(srv, &ArgT::Item, r)? {
                        Val::Item(n, _) => ParticleOpt::Item(n),
                        _ => ParticleOpt::None,
                    }
                }
                _ => ParticleOpt::None,
            };
            Val::Particle(id, opt)
        }
        // eb: 칸 이름 표 (문맥 없는 slot.unknown)
        ArgT::ItemSlot => {
            let v = r.read_unquoted();
            match item_slot(&v) {
                Some(n) => Val::Int(n),
                None => return Err(CmdErr::new("slot.unknown", &[s(&v)])),
            }
        }
        // di: 이름만 읽고 실행 때 찾는다
        ArgT::Dimension => Val::Str(super::sel::read_res(r)?),
        ArgT::Operation => {
            let start = r.cursor;
            while r.can_read() && r.peek() != ' ' {
                r.skip();
            }
            let op = r.read_slice(start);
            if !matches!(op.as_str(), "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "<" | ">" | "><") {
                // ---- iscmd2 ---- dv.a: b.create() — 문맥 없음
                return Err(CmdErr::new("arguments.operation.invalid", &[]));
            }
            Val::Str(op)
        }
    })
}

impl Val {
    pub fn int(&self) -> i32 {
        match self {
            Val::Int(v) => *v,
            _ => 0,
        }
    }
    pub fn str(&self) -> &str {
        match self {
            Val::Str(v) => v,
            _ => "",
        }
    }
}

// ───────── ---- iscmd2 ---- 표 ─────────

/// k ChatFormatting 의 색 (+ reset) — df 가 받는 이름
pub const COLORS: [&str; 17] =
    ["black", "dark_blue", "dark_green", "dark_aqua", "dark_red", "dark_purple", "gold", "gray", "dark_gray", "blue", "green", "aqua", "red", "light_purple", "yellow", "white", "reset"];

/// gm.V 입자 등록 이름 (정품 1.16.5 registries.json particle_type 순서)
pub const PARTICLES: &[&str] = &[
    "ambient_entity_effect", "angry_villager", "barrier", "block", "bubble", "cloud", "crit", "damage_indicator", "dragon_breath", "dripping_lava", "falling_lava",
    "landing_lava", "dripping_water", "falling_water", "dust", "effect", "elder_guardian", "enchanted_hit", "enchant", "end_rod", "entity_effect", "explosion_emitter",
    "explosion", "falling_dust", "firework", "fishing", "flame", "soul_fire_flame", "soul", "flash", "happy_villager", "composter", "heart", "instant_effect", "item",
    "item_slime", "item_snowball", "large_smoke", "lava", "mycelium", "note", "poof", "portal", "rain", "smoke", "sneeze", "spit", "squid_ink", "sweep_attack",
    "totem_of_undying", "underwater", "splash", "witch", "bubble_pop", "current_down", "bubble_column_up", "nautilus", "dolphin", "campfire_cosy_smoke",
    "campfire_signal_smoke", "dripping_honey", "falling_honey", "landing_honey", "falling_nectar", "ash", "crimson_spore", "warped_spore", "dripping_obsidian_tear",
    "falling_obsidian_tear", "landing_obsidian_tear", "reverse_portal", "white_ash",
];

/// eb SlotArgument 표 (aqf 칸 번호: feet 0 · legs 1 · chest 2 · head 3)
pub fn item_slot(n: &str) -> Option<i32> {
    let num = |p: &str, max: i32, base: i32| -> Option<i32> { n.strip_prefix(p).and_then(|v| v.parse::<i32>().ok()).filter(|v| (0..max).contains(v) && !n[p.len()..].starts_with('+')).map(|v| base + v) };
    num("container.", 54, 0)
        .or_else(|| num("hotbar.", 9, 0))
        .or_else(|| num("inventory.", 27, 9))
        .or_else(|| num("enderchest.", 27, 200))
        .or_else(|| num("villager.", 8, 300))
        .or_else(|| num("horse.", 15, 500))
        .filter(|_| {
            // 숫자 꼴은 정품 표 열쇠와 글자까지 같아야 한다 ("container.05" 없음)
            let tail = n.rsplit('.').next().unwrap_or("");
            tail == tail.parse::<i32>().map(|v| v.to_string()).unwrap_or_default()
        })
        .or(match n {
            "weapon" | "weapon.mainhand" => Some(98),
            "weapon.offhand" => Some(99),
            "armor.head" => Some(103),
            "armor.chest" => Some(102),
            "armor.legs" => Some(101),
            "armor.feet" => Some(100),
            "horse.saddle" => Some(400),
            "horse.armor" => Some(401),
            "horse.chest" => Some(499),
            _ => None,
        })
}

/// ddq.a(String) 기준 이름: 고정 이름(ddq.a 표) 또는 `<통계 종류>:<값>` (adx.a 꼴 `minecraft.used:minecraft.stone`)
pub fn criteria_ok(v: &str) -> bool {
    const FIXED: &[&str] = &["dummy", "trigger", "deathCount", "playerKillCount", "totalKillCount", "health", "food", "air", "armor", "xp", "level"];
    if FIXED.contains(&v) {
        return true;
    }
    for p in ["teamkill.", "killedByTeam."] {
        if let Some(c) = v.strip_prefix(p) {
            return COLORS[..16].contains(&c);
        }
    }
    // adx: 「종류 이름(. 으로)」:「값 이름(. 으로)」, 종류는 gm.ag 의 9개
    let Some((ty, val)) = v.split_once(':') else { return false };
    let ty = ty.replacen('.', ":", 1);
    let val = val.replacen('.', ":", 1);
    let types = ["minecraft:mined", "minecraft:crafted", "minecraft:used", "minecraft:broken", "minecraft:picked_up", "minecraft:dropped", "minecraft:killed", "minecraft:killed_by", "minecraft:custom"];
    if !types.contains(&ty.as_str()) {
        return false;
    }
    let t = table();
    match ty.as_str() {
        "minecraft:mined" => t.blocks.iter().any(|b| b.name == val),
        "minecraft:killed" | "minecraft:killed_by" => t.entities.iter().any(|e| *e == val),
        "minecraft:custom" => crate::v1165::stats::CUSTOM.iter().any(|c| format!("minecraft:{c}") == val),
        _ => t.item_names.iter().any(|n| *n == val),
    }
}

/// Java 8 UUID.fromString: '-' 로 다섯 조각, 각 조각 16진수 (길이 검사 없음 — 넘치면 높은 자리 버림)
pub fn java_uuid_from_string(t: &str) -> Option<u128> {
    let p: Vec<&str> = t.split('-').collect();
    if p.len() != 5 {
        return None;
    }
    let mut v = [0u64; 5];
    for (i, x) in p.iter().enumerate() {
        v[i] = i64::from_str_radix(x, 16).ok()? as u64;
    }
    let msb = ((v[0] & 0xffff_ffff) << 32) | ((v[1] & 0xffff) << 16) | (v[2] & 0xffff);
    let lsb = ((v[3] & 0xffff) << 48) | (v[4] & 0xffff_ffff_ffff);
    Some(((msb as u128) << 64) | lsb as u128)
}

/// nr.a.deserialize 가 받는 꼴인지 (글자·배열·text/translate/score/selector/keybind/nbt 가 있는 객체)
fn component_ok(v: &serde_json::Value) -> Result<(), String> {
    use serde_json::Value;
    match v {
        Value::String(_) => Ok(()),
        Value::Array(a) => {
            if a.is_empty() {
                return Err("Unexpected empty array of components".into());
            }
            a.iter().try_for_each(component_ok)
        }
        Value::Object(m) => {
            if ["text", "translate", "score", "selector", "keybind", "nbt"].iter().any(|k| m.contains_key(*k)) {
                if let Some(Value::Array(e)) = m.get("extra") {
                    if e.is_empty() {
                        return Err("Unexpected empty array of components".into());
                    }
                    e.iter().try_for_each(component_ok)?;
                }
                Ok(())
            } else {
                Err(format!("Don't know how to turn {} into a Component", gson_like(v)))
            }
        }
        Value::Number(_) | Value::Bool(_) => Ok(()),
        Value::Null => Err("empty".into()),
    }
}

fn gson_like(v: &serde_json::Value) -> String {
    crate::gson::J::from_serde(v).to_strict()
}

/// nr.a.a(StringReader): 엄격한(lenient=false) JsonReader 로 값 하나 — (값, 읽은 글자 수). 오류 글은 Gson 꼴로 (미확인: 모든 경우 같지는 않다)
fn json_prefix(rest: &str) -> Result<(serde_json::Value, usize), String> {
    let mut it = serde_json::Deserializer::from_str(rest).into_iter::<serde_json::Value>();
    match it.next() {
        Some(Ok(v)) => {
            let bytes = it.byte_offset();
            Ok((v, rest[..bytes].chars().count()))
        }
        None => Err(format!("End of input at line 1 column {} path $", rest.chars().count() + 1)),
        Some(Err(e)) => {
            if e.is_eof() {
                Err(format!("End of input at line 1 column {} path $", rest.chars().count() + 1))
            } else {
                Err(format!("Use JsonReader.setLenient(true) to accept malformed JSON at line {} column {} path $", e.line(), e.column()))
            }
        }
    }
}
