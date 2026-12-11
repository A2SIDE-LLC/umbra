//! brigadier CommandDispatcher (1.0.17) 를 옮긴 작은 디스패처 — 노드 나무·parseNodes·execute 를 정품 순서 그대로.
//! (getRelevantNodes: 다음 낱말과 같은 이름의 글자 노드가 있으면 그것 하나, 없으면 인수 노드들 / 잠재 결과 정렬 / 넘김(redirect)·갈래(fork)·
//! RedirectModifier / ResultConsumer = 출처의 store 콜백 — MC 1.16.5 dc 가 `(ctx, ok, r) -> ctx.getSource().a(ctx, ok, r)` 로 건다)

use super::args::{ArgT, Val};
use super::reader::{s, CmdErr, Reader};
use super::Src;
use crate::server::Server;

pub type Out = Vec<String>;
pub type Exec = fn(&mut Server, &Ctx, &mut Out) -> Result<i32, CmdErr>;
pub type Modifier = fn(&mut Server, &Ctx, &mut Out) -> Result<Vec<Src>, CmdErr>;

#[derive(Clone, Debug)]
pub enum Kind {
    Root,
    Lit(&'static str),
    Arg(&'static str, ArgT),
}

#[derive(Clone)]
pub struct Node {
    pub kind: Kind,
    pub children: Vec<usize>,
    pub exec: Option<Exec>,
    pub redirect: Option<usize>,
    pub modifier: Option<Modifier>,
    pub fork: bool,
    /// requires(source.hasPermission(n))
    pub perm: i32,
    /// ---- isdpack2 ---- .suggests(…) 제안 이름 (S11 0x10 깃발 — 정품 sendCommands 는 등록 안 된 제안을 ask_server 로 바꾼다)
    pub suggest: Option<&'static str>,
    /// ---- isdpack2 ---- 옛 몸통으로 넘기는 숨은 뿌리 글자 (함수 줄·`execute … run <옛 명령>` 읽기용) — `command()`·S11 에서 빠진다
    pub hidden: bool,
}

#[derive(Clone, Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
}

impl Tree {
    pub fn new() -> Tree {
        Tree { nodes: vec![Node { kind: Kind::Root, children: vec![], exec: None, redirect: None, modifier: None, fork: false, perm: 0, suggest: None, hidden: false }] }
    }
    fn add(&mut self, parent: usize, kind: Kind) -> usize {
        // CommandNode.addChild: 같은 이름이 있으면 그 노드를 쓴다 (합치기)
        let name = match &kind {
            Kind::Lit(n) | Kind::Arg(n, _) => *n,
            Kind::Root => "",
        };
        if let Some(&c) = self.nodes[parent].children.iter().find(|&&c| matches!(&self.nodes[c].kind, Kind::Lit(n) | Kind::Arg(n, _) if *n == name)) {
            return c;
        }
        let perm = if parent == 0 { 0 } else { self.nodes[parent].perm };
        self.nodes.push(Node { kind, children: vec![], exec: None, redirect: None, modifier: None, fork: false, perm, suggest: None, hidden: false });
        let id = self.nodes.len() - 1;
        // ---- iscmd2 ---- brigadier CommandNode.addChild 은 자식을 다시 정렬한다 (compareTo: 글자 먼저, 그 안은 이름순) —
        // S11 자식 순서·/help 순서가 이것. 인자를 읽는 차례는 넣은 순서(arguments 맵) 라 relevant() 가 번호순으로 다시 고른다
        let key = |t: &Tree, c: usize| match &t.nodes[c].kind {
            Kind::Lit(n) => (false, *n),
            Kind::Arg(n, _) => (true, *n),
            Kind::Root => (false, ""),
        };
        let k = key(self, id);
        let pos = self.nodes[parent].children.iter().position(|&c| key(self, c) > k).unwrap_or(self.nodes[parent].children.len());
        self.nodes[parent].children.insert(pos, id);
        id
    }
    pub fn lit(&mut self, parent: usize, name: &'static str) -> usize {
        self.add(parent, Kind::Lit(name))
    }
    pub fn arg(&mut self, parent: usize, name: &'static str, t: ArgT) -> usize {
        self.add(parent, Kind::Arg(name, t))
    }
    pub fn exec(&mut self, id: usize, f: Exec) -> usize {
        self.nodes[id].exec = Some(f);
        id
    }
    pub fn perm(&mut self, id: usize, p: i32) -> usize {
        self.nodes[id].perm = p;
        id
    }
    /// ---- isdpack2 ---- .suggests(provider)
    pub fn suggest(&mut self, id: usize, name: &'static str) -> usize {
        self.nodes[id].suggest = Some(name);
        id
    }
    /// ---- isdpack2 ---- 숨은 뿌리 글자로 (cmd.rs dispatch·S11 은 모르는 척 — 옛 몸통 길)
    pub fn hide(&mut self, id: usize) -> usize {
        self.nodes[id].hidden = true;
        id
    }
    pub fn redirect(&mut self, id: usize, to: usize, m: Option<Modifier>, fork: bool) -> usize {
        self.nodes[id].redirect = Some(to);
        self.nodes[id].modifier = m;
        self.nodes[id].fork = fork;
        id
    }
    pub fn name(&self, id: usize) -> &'static str {
        match &self.nodes[id].kind {
            Kind::Lit(n) | Kind::Arg(n, _) => n,
            Kind::Root => "",
        }
    }
    /// 뿌리 바로 아래 글자 노드 (명령 이름)
    pub fn command(&self, name: &str) -> Option<usize> {
        self.nodes[0].children.iter().copied().find(|&c| !self.nodes[c].hidden && matches!(self.nodes[c].kind, Kind::Lit(n) if n == name))
    }
    fn relevant(&self, node: usize, r: &Reader) -> Vec<usize> {
        let ch = &self.nodes[node].children;
        let lits: Vec<usize> = ch.iter().copied().filter(|&c| matches!(self.nodes[c].kind, Kind::Lit(_))).collect();
        let mut args: Vec<usize> = ch.iter().copied().filter(|&c| matches!(self.nodes[c].kind, Kind::Arg(..))).collect();
        // 넣은 순서 (노드 번호가 곧 넣은 차례)
        args.sort_unstable();
        if !lits.is_empty() {
            let mut end = r.cursor;
            while end < r.s.len() && r.s[end] != ' ' {
                end += 1;
            }
            let text: String = r.s[r.cursor..end].iter().collect();
            if let Some(&l) = lits.iter().find(|&&l| matches!(self.nodes[l].kind, Kind::Lit(n) if n == text)) {
                return vec![l];
            }
        }
        args
    }
}

// ---- iscmd2 ---- CommandDispatcher.getSmartUsage (brigadier 1.0.17) — xf /help
impl Tree {
    fn can_use(&self, n: usize, src: &Src) -> bool {
        src.perm >= self.nodes[n].perm && !self.nodes[n].hidden
    }
    fn usage_text(&self, n: usize) -> String {
        match &self.nodes[n].kind {
            Kind::Lit(l) => l.to_string(),
            Kind::Arg(a, _) => format!("<{a}>"),
            Kind::Root => String::new(),
        }
    }
    /// getSmartUsage(node, source): 자식마다 한 줄
    pub fn smart_usage(&self, node: usize, src: &Src) -> Vec<String> {
        let optional = self.nodes[node].exec.is_some();
        self.nodes[node].children.iter().filter_map(|&c| self.smart(c, src, optional, false)).collect()
    }
    fn smart(&self, node: usize, src: &Src, optional: bool, deep: bool) -> Option<String> {
        if !self.can_use(node, src) {
            return None;
        }
        let me = if optional { format!("[{}]", self.usage_text(node)) } else { self.usage_text(node) };
        let child_opt = self.nodes[node].exec.is_some();
        let (open, close) = if child_opt { ("[", "]") } else { ("(", ")") };
        if !deep {
            if let Some(r) = self.nodes[node].redirect {
                let to = if r == 0 { "...".to_string() } else { format!("-> {}", self.usage_text(r)) };
                return Some(format!("{me} {to}"));
            }
            let kids: Vec<usize> = self.nodes[node].children.iter().copied().filter(|&c| self.can_use(c, src)).collect();
            if kids.len() == 1 {
                if let Some(u) = self.smart(kids[0], src, child_opt, child_opt) {
                    return Some(format!("{me} {u}"));
                }
            } else if kids.len() > 1 {
                let mut set: Vec<String> = Vec::new();
                for &c in &kids {
                    if let Some(u) = self.smart(c, src, child_opt, true) {
                        if !set.contains(&u) {
                            set.push(u);
                        }
                    }
                }
                if set.len() == 1 {
                    let u = &set[0];
                    return Some(format!("{me} {}", if child_opt { format!("[{u}]") } else { u.clone() }));
                } else if set.len() > 1 {
                    let names: Vec<String> = kids.iter().map(|&c| self.usage_text(c)).collect();
                    return Some(format!("{me} {open}{}{close}", names.join("|")));
                }
            }
        }
        Some(me)
    }
}

/// CommandContextBuilder / CommandContext
#[derive(Clone)]
pub struct Ctx {
    pub src: Src,
    pub args: Vec<(&'static str, Val)>,
    pub command: Option<Exec>,
    pub nodes: Vec<usize>,
    pub range: (usize, usize),
    pub child: Option<Box<Ctx>>,
    pub modifier: Option<Modifier>,
    pub forks: bool,
    pub input: String,
}

impl Ctx {
    fn new(src: Src, start: usize) -> Ctx {
        Ctx { src, args: vec![], command: None, nodes: vec![], range: (start, start), child: None, modifier: None, forks: false, input: String::new() }
    }
    fn with_node(&mut self, t: &Tree, n: usize, range: (usize, usize)) {
        self.nodes.push(n);
        self.range = (self.range.0.min(range.0), self.range.1.max(range.1));
        self.modifier = t.nodes[n].modifier;
        self.forks = t.nodes[n].fork;
    }
    pub fn get(&self, name: &str) -> &Val {
        self.args.iter().rev().find(|(n, _)| *n == name).map(|(_, v)| v).unwrap_or(&Val::None)
    }
    pub fn has(&self, name: &str) -> bool {
        self.args.iter().any(|(n, _)| *n == name)
    }
    fn copy_for(&self, src: Src) -> Ctx {
        let mut c = self.clone();
        c.src = src;
        c
    }
}

#[derive(Clone)]
pub struct Parsed {
    pub ctx: Ctx,
    pub reader: Reader,
    pub errors: Vec<CmdErr>,
}

fn parse_node(t: &Tree, srv: &Server, n: usize, r: &mut Reader, ctx: &mut Ctx) -> Result<(), CmdErr> {
    let start = r.cursor;
    match &t.nodes[n].kind {
        Kind::Lit(lit) => {
            let l: Vec<char> = lit.chars().collect();
            if r.can_read_n(l.len()) && r.s[start..start + l.len()] == l[..] {
                r.cursor = start + l.len();
                if !r.can_read() || r.peek() == ' ' {
                    ctx.with_node(t, n, (start, r.cursor));
                    return Ok(());
                }
                r.cursor = start;
            }
            Err(CmdErr::at("argument.literal.incorrect", &[s(lit)], r))
        }
        Kind::Arg(name, at) => {
            let v = super::args::parse(srv, at, r)?;
            ctx.args.push((name, v));
            ctx.with_node(t, n, (start, r.cursor));
            Ok(())
        }
        Kind::Root => Ok(()),
    }
}

/// CommandDispatcher.parseNodes
fn parse_nodes(t: &Tree, srv: &Server, node: usize, orig: &Reader, so_far: &Ctx) -> Parsed {
    let src = &so_far.src;
    let mut errors: Vec<CmdErr> = Vec::new();
    let mut potentials: Vec<Parsed> = Vec::new();
    let cursor = orig.cursor;
    for child in t.relevant(node, orig) {
        if src.perm < t.nodes[child].perm {
            continue;
        }
        let mut ctx = so_far.clone();
        let mut r = orig.clone();
        let res = parse_node(t, srv, child, &mut r, &mut ctx).and_then(|_| {
            if r.can_read() && r.peek() != ' ' {
                Err(CmdErr::at("command.expected.separator", &[], &r))
            } else {
                Ok(())
            }
        });
        if let Err(e) = res {
            errors.push(e);
            r.cursor = cursor;
            continue;
        }
        ctx.command = t.nodes[child].exec;
        let redirect = t.nodes[child].redirect;
        if r.can_read_n(if redirect.is_none() { 2 } else { 1 }) {
            r.skip();
            if let Some(to) = redirect {
                let child_ctx = Ctx::new(src.clone(), r.cursor);
                let p = parse_nodes(t, srv, to, &r, &child_ctx);
                ctx.child = Some(Box::new(p.ctx));
                return Parsed { ctx, reader: p.reader, errors: p.errors };
            }
            potentials.push(parse_nodes(t, srv, child, &r, &ctx));
        } else {
            potentials.push(Parsed { ctx, reader: r, errors: vec![] });
        }
    }
    if !potentials.is_empty() {
        // 안정 정렬: 다 읽은 것 먼저, 그다음 오류 없는 것
        potentials.sort_by_key(|p| (p.reader.can_read(), !p.errors.is_empty()));
        return potentials.swap_remove(0);
    }
    Parsed { ctx: so_far.clone(), reader: orig.clone(), errors }
}

pub fn parse(t: &Tree, srv: &Server, line: &str, src: Src) -> Parsed {
    parse_from(t, srv, Reader::new(line), src)
}

/// 이미 앞(예: '/')을 건너뛴 읽개에서
pub fn parse_from(t: &Tree, srv: &Server, r: Reader, src: Src) -> Parsed {
    let ctx = Ctx::new(src, r.cursor);
    parse_nodes(t, srv, 0, &r, &ctx)
}

/// CommandDispatcher.execute(ParseResults) — 성공 값 (갈래면 성공한 갈래 수)
pub fn execute(srv: &mut Server, p: Parsed, out: &mut Out) -> Result<i32, CmdErr> {
    if p.reader.can_read() {
        if p.errors.len() == 1 {
            return Err(p.errors.into_iter().next().unwrap());
        }
        let key = if p.ctx.range.0 == p.ctx.range.1 { "command.unknown.command" } else { "command.unknown.argument" };
        return Err(CmdErr::at(key, &[], &p.reader));
    }
    let input = p.reader.string();
    let mut original = p.ctx;
    fn set_input(c: &mut Ctx, s: &str) {
        c.input = s.to_string();
        if let Some(ch) = c.child.as_mut() {
            set_input(ch, s);
        }
    }
    set_input(&mut original, &input);
    let (mut result, mut forks_ok, mut forked, mut found) = (0i32, 0i32, false, false);
    let mut contexts = vec![original.clone()];
    while !contexts.is_empty() {
        let mut next = Vec::new();
        for ctx in &contexts {
            if let Some(child) = &ctx.child {
                forked |= ctx.forks;
                if !child.nodes.is_empty() {
                    found = true;
                    match ctx.modifier {
                        None => next.push(child.copy_for(ctx.src.clone())),
                        Some(m) => match m(srv, ctx, out) {
                            Ok(srcs) => next.extend(srcs.into_iter().map(|s| child.copy_for(s))),
                            Err(e) => {
                                super::complete(srv, &ctx.src, false, 0);
                                if !forked {
                                    return Err(e);
                                }
                            }
                        },
                    }
                }
            } else if let Some(cmd) = ctx.command {
                found = true;
                // ---- rest165 ---- 출처 세계가 다른 차원이면 (execute in) 그 차원을 끼워 돌린다 — 정품은 명령이 db.e() 세계에 쓴다.
                // 끼운 동안 srv.players 는 그 차원 것이라 보낸 이·@s 플레이어 번호는 뺀다 (권한·자리·회전은 그대로). tp 는 스스로 건넘
                let other = ctx.src.dim.filter(|&d| d != srv.world.dim && crate::dim::has_dim(srv, d) && !super::cmds::crosses_dim(cmd));
                let res = match other {
                    Some(d) => {
                        let mut c2 = ctx.clone();
                        c2.src.me = None;
                        if matches!(c2.src.ent, Some(crate::cmd_sel::Target::Player(_))) {
                            c2.src.ent = None;
                        }
                        crate::dim::with_dim(srv, d, |srv| cmd(srv, &c2, out))
                    }
                    None => cmd(srv, ctx, out),
                };
                match res {
                    Ok(v) => {
                        result = result.wrapping_add(v);
                        super::complete(srv, &ctx.src, true, v);
                        forks_ok += 1;
                    }
                    Err(e) => {
                        super::complete(srv, &ctx.src, false, 0);
                        if !forked {
                            return Err(e);
                        }
                    }
                }
            }
        }
        contexts = next;
    }
    if !found {
        super::complete(srv, &original.src, false, 0);
        return Err(CmdErr::at("command.unknown.command", &[], &p.reader));
    }
    Ok(if forked { forks_ok } else { result })
}
