//! 1.13+ 명령 표 (data/cmd1165.json — tools/iscmd/gen_cmd1165.py, 정품 1.16.5 보고서) · NbtUtils.compareNbt(`mq.a`) ·
//! NbtPathArgument(`ei`) 길 · /data 가 읽고 쓰는 그릇(엔티티·블록 — `zb` EntityDataAccessor·`za` BlockDataAccessor).

use super::reader::{s, CmdErr, Reader};
use crate::cmd_sel::Target;
use crate::nbt::{Compound, Tag};
use crate::server::Server;
use std::sync::OnceLock;

pub struct Block {
    pub name: String,
    pub first: u32,
    pub default: u32,
    pub props: Vec<(String, Vec<String>)>,
}

pub struct Table {
    pub blocks: Vec<Block>,
    /// 1.16 아이템 이름 → (1.12 번호, 메타)
    pub items: Vec<(String, i32, i32)>,
    pub item_names: Vec<String>,
    pub entities: Vec<String>,
    pub effects: Vec<String>,
    pub enchantments: Vec<String>,
    /// 1.16 상태 번호 → 1.8 id<<4|meta (data/blocks1165.json raw)
    pub raw: Vec<u16>,
}

const JSON: &str = include_str!("../../../../data/cmd1165.json");
const RAW: &str = include_str!("../../../../data/blocks1165.json");

pub fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(JSON).expect("data/cmd1165.json");
        let strs = |k: &str| -> Vec<String> { v[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default() };
        let blocks = v["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| Block {
                name: b[0].as_str().unwrap().to_string(),
                first: b[1].as_u64().unwrap() as u32,
                default: b[2].as_u64().unwrap() as u32,
                props: b[3]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()))
                    .collect(),
            })
            .collect();
        let items = v["items"].as_object().unwrap().iter().map(|(k, x)| (k.clone(), x[0].as_i64().unwrap() as i32, x[1].as_i64().unwrap() as i32)).collect();
        let r: serde_json::Value = serde_json::from_str(RAW).expect("data/blocks1165.json");
        let raw = r["raw"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap_or(0) as u16).collect();
        Table { blocks, items, item_names: strs("item_names"), entities: strs("entities"), effects: strs("effects"), enchantments: strs("enchantments"), raw }
    })
}

impl Table {
    pub fn block(&self, name: &str) -> Option<&Block> {
        self.blocks.iter().find(|b| b.name == name)
    }
    /// 1.8 id<<4|meta → 1.16 상태 번호 (거꾸로: 같은 값을 내는 첫 상태 — 기본 상태가 맞으면 그것)
    pub fn state_of_legacy(&self, legacy: u16) -> Option<u32> {
        for b in &self.blocks {
            if self.raw.get(b.default as usize) == Some(&legacy) {
                return Some(b.default);
            }
        }
        self.raw.iter().position(|&r| r == legacy).map(|p| p as u32)
    }
    /// 상태 번호 → (블록, 속성값 번호들)
    pub fn decode(&self, state: u32) -> Option<(&Block, Vec<usize>)> {
        let b = self.blocks.iter().rev().find(|b| b.first <= state)?;
        let mut idx = (state - b.first) as usize;
        let mut vals = vec![0; b.props.len()];
        for (i, (_, v)) in b.props.iter().enumerate().rev() {
            vals[i] = idx % v.len();
            idx /= v.len();
        }
        Some((b, vals))
    }
}

impl Block {
    pub fn state(&self, vals: &[usize]) -> u32 {
        let mut idx = 0usize;
        for (i, (_, v)) in self.props.iter().enumerate() {
            idx = idx * v.len() + vals[i];
        }
        self.first + idx as u32
    }
}

/// mq.a(Tag, Tag, boolean) compareNbt — want 가 have 에 들어 있나 (부분 목록이면 원소마다 하나라도 맞으면)
pub fn nbt_compare(want: &Tag, have: &Tag, partial: bool) -> bool {
    match (want, have) {
        (Tag::Compound(a), Tag::Compound(b)) => a.0.iter().all(|(k, v)| b.get(k).is_some_and(|h| nbt_compare(v, h, partial))),
        (Tag::List(_, a), Tag::List(_, b)) if partial => {
            if a.is_empty() {
                return b.is_empty();
            }
            a.iter().all(|x| b.iter().any(|y| nbt_compare(x, y, partial)))
        }
        _ => std::mem::discriminant(want) == std::mem::discriminant(have) && want == have,
    }
}

// ───────── NbtPath (ei) ─────────

#[derive(Clone, Debug)]
pub enum PNode {
    /// 이름
    Child(String),
    /// 이름{…}
    MatchObj(String, Compound),
    /// {…} (맨 앞만)
    MatchRoot(Compound),
    /// [i]
    Index(i32),
    /// []
    All,
    /// [{…}]
    MatchElem(Compound),
}

#[derive(Clone, Debug)]
pub struct NbtPath {
    pub text: String,
    pub nodes: Vec<PNode>,
}

fn name_char(c: char) -> bool {
    !matches!(c, ' ' | '"' | '[' | ']' | '.' | '{' | '}')
}

impl NbtPath {
    /// ei.a(StringReader)
    pub fn read(r: &mut Reader) -> Result<NbtPath, CmdErr> {
        let start = r.cursor;
        let mut nodes = Vec::new();
        let mut first = true;
        while r.can_read() && r.peek() != ' ' {
            nodes.push(Self::node(r, first)?);
            first = false;
            if r.can_read() {
                let c = r.peek();
                if c != ' ' && c != '[' && c != '{' {
                    r.expect('.')?;
                }
            }
        }
        Ok(NbtPath { text: r.read_slice(start), nodes })
    }
    fn node(r: &mut Reader, first: bool) -> Result<PNode, CmdErr> {
        match r.peek() {
            '{' => {
                if !first {
                    return Err(CmdErr::at("arguments.nbtpath.node.invalid", &[], r));
                }
                Ok(PNode::MatchRoot(super::snbt::read_struct(r)?))
            }
            '[' => {
                r.skip();
                let c = if r.can_read() { r.peek() } else { ' ' };
                if c == '{' {
                    let p = super::snbt::read_struct(r)?;
                    r.expect(']')?;
                    Ok(PNode::MatchElem(p))
                } else if c == ']' {
                    r.skip();
                    Ok(PNode::All)
                } else {
                    let i = r.read_int()?;
                    r.expect(']')?;
                    Ok(PNode::Index(i))
                }
            }
            '"' => {
                let n = r.read_string()?;
                Self::obj(r, n)
            }
            _ => {
                let start = r.cursor;
                while r.can_read() && name_char(r.peek()) {
                    r.skip();
                }
                if r.cursor == start {
                    return Err(CmdErr::at("arguments.nbtpath.node.invalid", &[], r));
                }
                let n = r.read_slice(start);
                Self::obj(r, n)
            }
        }
    }
    fn obj(r: &mut Reader, name: String) -> Result<PNode, CmdErr> {
        if r.can_read() && r.peek() == '{' {
            Ok(PNode::MatchObj(name, super::snbt::read_struct(r)?))
        } else {
            Ok(PNode::Child(name))
        }
    }

    fn not_found(&self) -> CmdErr {
        CmdErr::new("arguments.nbtpath.nothing_found", &[s(&self.text)])
    }

    /// ei.g.a(Tag) get — 맞는 것들 (없으면 nothing_found)
    pub fn get<'a>(&self, root: &'a Tag) -> Result<Vec<&'a Tag>, CmdErr> {
        let mut cur: Vec<&Tag> = vec![root];
        for n in &self.nodes {
            let mut next = Vec::new();
            for t in cur {
                step(n, t, &mut next);
            }
            if next.is_empty() {
                return Err(self.not_found());
            }
            cur = next;
        }
        Ok(cur)
    }

    /// 마지막 마디 앞까지 만들며 따라간 뒤 f(부모, 마지막) — set/insert 용. 돌려준 값 = 바뀐 수
    pub fn apply_last(&self, root: &mut Tag, create: bool, f: &mut dyn FnMut(&mut Tag, &PNode) -> i32) -> Result<i32, CmdErr> {
        let Some((last, init)) = self.nodes.split_last() else { return Ok(0) };
        let mut cur: Vec<*mut Tag> = vec![root as *mut Tag];
        for (i, n) in init.iter().enumerate() {
            let mut next = Vec::new();
            for &t in &cur {
                // SAFETY: 서로 다른 하위 칸만 모은다 (같은 칸을 두 번 담지 않는다)
                step_mut(n, unsafe { &mut *t }, create, init.get(i + 1).or(Some(last)), &mut next);
            }
            if next.is_empty() {
                return Err(self.not_found());
            }
            cur = next;
        }
        let mut total = 0;
        for &t in &cur {
            total += f(unsafe { &mut *t }, last);
        }
        Ok(total)
    }

    /// ei.g.c(Tag) remove — 지운 수
    pub fn remove(&self, root: &mut Tag) -> Result<i32, CmdErr> {
        self.apply_last(root, false, &mut |p, last| match (last, p) {
            (PNode::Child(n), Tag::Compound(c)) => c.remove(n).is_some() as i32,
            (PNode::MatchObj(n, pat), Tag::Compound(c)) => {
                if c.get(n).is_some_and(|t| nbt_compare(&Tag::Compound(pat.clone()), t, true)) {
                    c.remove(n);
                    1
                } else {
                    0
                }
            }
            (PNode::Index(i), Tag::List(_, l)) => {
                let j = if *i < 0 { l.len() as i32 + i } else { *i };
                if j >= 0 && (j as usize) < l.len() {
                    l.remove(j as usize);
                    1
                } else {
                    0
                }
            }
            (PNode::All, Tag::List(_, l)) => {
                let n = l.len() as i32;
                l.clear();
                n
            }
            (PNode::MatchElem(pat), Tag::List(_, l)) => {
                let n = l.len();
                l.retain(|t| !nbt_compare(&Tag::Compound(pat.clone()), t, true));
                (n - l.len()) as i32
            }
            _ => 0,
        })
    }

    /// ei.g.b(Tag, Supplier) set — 바뀐 칸 수
    pub fn set(&self, root: &mut Tag, v: &Tag) -> Result<i32, CmdErr> {
        self.apply_last(root, true, &mut |p, last| match (last, p) {
            (PNode::Child(n), Tag::Compound(c)) => {
                let changed = c.get(n) != Some(v);
                c.set(n, v.clone());
                changed as i32
            }
            (PNode::Index(i), Tag::List(id, l)) => {
                let j = if *i < 0 { l.len() as i32 + i } else { *i };
                if j >= 0 && (j as usize) < l.len() && (l.is_empty() || *id == v.id()) {
                    let changed = l[j as usize] != *v;
                    l[j as usize] = v.clone();
                    changed as i32
                } else {
                    0
                }
            }
            (PNode::All, Tag::List(id, l)) => {
                if !l.is_empty() && *id != v.id() {
                    return 0;
                }
                let mut n = 0;
                for x in l.iter_mut() {
                    if x != v {
                        *x = v.clone();
                        n += 1;
                    }
                }
                n
            }
            _ => 0,
        })
    }
}

fn step<'a>(n: &PNode, t: &'a Tag, out: &mut Vec<&'a Tag>) {
    match (n, t) {
        (PNode::Child(k), Tag::Compound(c)) => out.extend(c.get(k)),
        (PNode::MatchObj(k, pat), Tag::Compound(c)) => {
            if let Some(x) = c.get(k) {
                if nbt_compare(&Tag::Compound(pat.clone()), x, true) {
                    out.push(x);
                }
            }
        }
        (PNode::MatchRoot(pat), _) => {
            if nbt_compare(&Tag::Compound(pat.clone()), t, true) {
                out.push(t);
            }
        }
        (PNode::Index(i), Tag::List(_, l)) => {
            let j = if *i < 0 { l.len() as i32 + i } else { *i };
            if j >= 0 && (j as usize) < l.len() {
                out.push(&l[j as usize]);
            }
        }
        (PNode::All, Tag::List(_, l)) => out.extend(l.iter()),
        (PNode::MatchElem(pat), Tag::List(_, l)) => out.extend(l.iter().filter(|x| nbt_compare(&Tag::Compound(pat.clone()), x, true))),
        _ => {}
    }
}

/// 따라가며 없는 칸은 다음 마디 꼴에 맞춰 만든다 (ei.g.a(Tag, Supplier) getOrCreate: 다음이 목록 마디면 [] 아니면 {})
fn step_mut(n: &PNode, t: &mut Tag, create: bool, next: Option<&PNode>, out: &mut Vec<*mut Tag>) {
    let fresh = || match next {
        Some(PNode::Index(_) | PNode::All | PNode::MatchElem(_)) => Tag::List(0, vec![]),
        _ => Tag::Compound(Compound::new()),
    };
    match (n, &mut *t) {
        (PNode::Child(k), Tag::Compound(c)) => {
            if c.get(k).is_none() && create {
                c.set(k, fresh());
            }
            if let Some(x) = c.get_mut(k) {
                out.push(x as *mut Tag);
            }
        }
        (PNode::MatchObj(k, pat), Tag::Compound(c)) => {
            if c.get(k).is_none() && create {
                c.set(k, Tag::Compound(pat.clone()));
            }
            if let Some(x) = c.get_mut(k) {
                if nbt_compare(&Tag::Compound(pat.clone()), x, true) {
                    out.push(x as *mut Tag);
                }
            }
        }
        (PNode::MatchRoot(pat), _) => {
            if nbt_compare(&Tag::Compound(pat.clone()), t, true) {
                out.push(t as *mut Tag);
            }
        }
        (PNode::Index(i), Tag::List(_, l)) => {
            let j = if *i < 0 { l.len() as i32 + i } else { *i };
            if j >= 0 && (j as usize) < l.len() {
                out.push(&mut l[j as usize] as *mut Tag);
            }
        }
        (PNode::All, Tag::List(_, l)) => out.extend(l.iter_mut().map(|x| x as *mut Tag)),
        (PNode::MatchElem(pat), Tag::List(_, l)) => {
            let pat = Tag::Compound(pat.clone());
            out.extend(l.iter_mut().filter(|x| nbt_compare(&pat, x, true)).map(|x| x as *mut Tag))
        }
        _ => {}
    }
}

// ───────── /data 그릇 ─────────

#[derive(Clone, Debug)]
pub enum Holder {
    Entity(Target),
    Block(i32, i32, i32),
    /// ---- iscmd2 ---- zc StorageDataAccessor (CommandStorage, 이름공간마다 data/command_storage_*.dat — 저장은 미확인: 다시 켜면 사라짐)
    Storage(String),
}

thread_local! {
    static STORAGE: std::cell::RefCell<std::collections::BTreeMap<String, Compound>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

impl Holder {
    /// zb.a() / za.a() getData
    pub fn get(&self, srv: &Server) -> Result<Compound, CmdErr> {
        match *self {
            Holder::Entity(t) => Ok(crate::cmd_run::entity_nbt(srv, t)),
            Holder::Block(x, y, z) => {
                // world.getTileEntity: 상자류는 없으면 그 자리에서 만든다
                crate::container::tiles::ensure(srv, (x, y, z));
                crate::tile::get_nbt(srv, x, y, z).ok_or_else(|| CmdErr::new("commands.data.block.invalid", &[]))
            }
            // CommandStorage.get: 없으면 빈 묶음
            Holder::Storage(ref id) => Ok(STORAGE.with(|m| m.borrow().get(id).cloned().unwrap_or_default())),
        }
    }
    /// zb.a(md) setData: 플레이어면 commands.data.entity.invalid, 아니면 UUID 를 지키고 load. za: x·y·z 를 덮어쓰고 setChanged·블록 갱신
    pub fn set(&self, srv: &mut Server, mut c: Compound) -> Result<(), CmdErr> {
        match *self {
            Holder::Entity(Target::Player(_)) => Err(CmdErr::new("commands.data.entity.invalid", &[])),
            Holder::Entity(Target::Mob(i)) => {
                c.remove("UUIDMost");
                c.remove("UUIDLeast");
                c.remove("UUID");
                crate::mob::store::read_into(&mut srv.mobs.list[i], &c);
                srv.mobs.list[i].meta_dirty = true;
                Ok(())
            }
            Holder::Entity(Target::Other(e)) => {
                if srv.dims.here.stands.iter().any(|s| s.eid == e) {
                    let _ = crate::armorstand::entitydata(srv, e, &c);
                    Ok(())
                } else {
                    // 미확인: 수레·보트·아이템은 isrv 가 그 자리에서 다시 읽지 못한다
                    Err(CmdErr::new("commands.data.merge.failed", &[]))
                }
            }
            Holder::Block(x, y, z) => {
                c.set("x", Tag::Int(x));
                c.set("y", Tag::Int(y));
                c.set("z", Tag::Int(z));
                crate::tile::put_nbt(srv, x, y, z, c);
                crate::tile::send_update(srv, x, y, z);
                Ok(())
            }
            Holder::Storage(ref id) => {
                STORAGE.with(|m| m.borrow_mut().insert(id.clone(), c));
                Ok(())
            }
        }
    }
    /// 성공 줄 성분 (zb.a() getModifiedSuccess · za)
    pub fn modified(&self, srv: &Server) -> serde_json::Value {
        match *self {
            Holder::Entity(t) => super::reader::tr("commands.data.entity.modified", &[super::name_comp(srv, t)]),
            Holder::Block(x, y, z) => super::reader::tr("commands.data.block.modified", &[s(x), s(y), s(z)]),
            Holder::Storage(ref id) => super::reader::tr("commands.data.storage.modified", &[s(id)]),
        }
    }
    pub fn query(&self, srv: &Server, v: serde_json::Value) -> serde_json::Value {
        match *self {
            Holder::Entity(t) => super::reader::tr("commands.data.entity.query", &[super::name_comp(srv, t), v]),
            Holder::Block(x, y, z) => super::reader::tr("commands.data.block.query", &[s(x), s(y), s(z), v]),
            Holder::Storage(ref id) => super::reader::tr("commands.data.storage.query", &[s(id), v]),
        }
    }
    pub fn got(&self, srv: &Server, path: &str, scale: f64, v: i32) -> serde_json::Value {
        // String.format(Locale.ROOT, "%.2f", scale) (반올림 HALF_UP 과 Rust 의 차이 — 경계값 미확인)
        let sc = format!("{scale:.2}");
        match *self {
            Holder::Entity(t) => super::reader::tr("commands.data.entity.get", &[s(path), super::name_comp(srv, t), s(sc), s(v)]),
            Holder::Block(x, y, z) => super::reader::tr("commands.data.block.get", &[s(path), s(x), s(y), s(z), s(sc), s(v)]),
            Holder::Storage(ref id) => super::reader::tr("commands.data.storage.get", &[s(path), s(id), s(sc), s(v)]),
        }
    }
}
