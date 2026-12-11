//! ---- isrv12c ---- 1.12.2 조합법 책 (서버 쪽).
//! 정품 대조: ql RecipeBook (a 아는 것 BitSet · b 보여 줄 것 · c 책 열림 · d 만들 수 있는 것만) · qm RecipeBookServer (a(List,oq) 열기 · b(List,oq) 닫기 ·
//! c()/a(fy) NBT "recipeBook" · a(oq) 처음 보내기) · js SPacketRecipeBook 0x31 (a 처음 · b 더함 · c 뺌) · jm SPacketPlaceGhostRecipe 0x2B ·
//! ln CPacketPlaceRecipe 0x12 (pa.a(ln) → ne ServerRecipeBookHelper) · ls CPacketRecipeInfo 0x17 (pa.a(ls)) · cz CommandRecipe ·
//! aef RecipeItemHelper (아래 [`Stacked`] — 정품 이분 매칭을 그대로, 빈 재료 칸 번호가 밀리는 정품 버릇까지) · ay RecipeUnlockedTrigger.
//! 조합법 번호 = `craft::tables()` 칸 번호 = 정품 aku.a 등록 번호 (data/recipes1122.json, Paper 1.12.2 에서 막대 60·다이아 검 329·작업대 360·노랑 양털 11 확인).

use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use crate::server::Server;
use std::collections::HashMap;

/// ql/qm 한 플레이어 (1.12 서버만 씀 — `on`)
#[derive(Default, Clone)]
pub struct Book {
    pub known: Vec<bool>,
    pub shown: Vec<bool>,
    pub gui_open: bool,
    pub filter: bool,
    pub on: bool,
}

fn table() -> &'static [crate::craft::BookEntry] {
    &crate::craft::tables().book
}

/// nf 이름 → 번호 (nf: 콜론 없으면 minecraft:, 소문자)
pub fn id_of(name: &str) -> Option<usize> {
    let n = name.to_ascii_lowercase();
    let full = if n.contains(':') { n } else { format!("minecraft:{n}") };
    table().iter().position(|e| e.name == full)
}

pub fn name_of(k: usize) -> &'static str {
    table().get(k).map(|e| e.name.as_str()).unwrap_or("")
}

pub fn hidden(k: usize) -> bool {
    table().get(k).is_none_or(|e| e.hidden)
}

impl Book {
    pub fn new() -> Book {
        let n = table().len();
        Book { known: vec![false; n], shown: vec![false; n], on: true, ..Default::default() }
    }

    /// qm.a(fy): isGuiOpen · isFilteringCraftable · recipes(ql.a — 숨김은 안 넣음) · toBeDisplayed(ql.g). 모르는 이름은 버림
    pub fn from_nbt(c: Option<&Compound>) -> Book {
        let mut b = Book::new();
        let Some(c) = c else { return b };
        b.gui_open = c.boolean("isGuiOpen");
        b.filter = c.boolean("isFilteringCraftable");
        for t in c.list("recipes") {
            if let Some(k) = t.str().and_then(id_of) {
                b.add(k);
            }
        }
        for t in c.list("toBeDisplayed") {
            if let Some(k) = t.str().and_then(id_of) {
                b.shown[k] = true;
            }
        }
        b
    }

    /// qm.c(): 번호 순서 (BitSet.nextSetBit)
    pub fn to_nbt(&self) -> Compound {
        let mut c = Compound::new();
        c.set("isGuiOpen", Tag::Byte(self.gui_open as i8));
        c.set("isFilteringCraftable", Tag::Byte(self.filter as i8));
        let names = |v: &[bool]| Tag::List(8, v.iter().enumerate().filter(|x| *x.1).map(|(k, _)| Tag::Str(name_of(k).to_string())).collect());
        c.set("recipes", names(&self.known));
        c.set("toBeDisplayed", names(&self.shown));
        c
    }

    /// ql.b(akt)
    pub fn knows(&self, k: usize) -> bool {
        self.known.get(k).copied().unwrap_or(false)
    }

    /// ql.a(akt): 숨김(akt.c)은 안 넣음
    fn add(&mut self, k: usize) {
        if !hidden(k) && k < self.known.len() {
            self.known[k] = true;
        }
    }

    /// js 본문: 동작 · 책 열림 · 거르기 · 목록 (처음이면 보여 줄 것 목록도)
    fn packet(&self, action: i32, list: &[usize], shown: Option<&[usize]>) -> Out {
        let mut o = Out::id(0x31);
        o.varint(action).bool(self.gui_open).bool(self.filter);
        o.varint(list.len() as i32);
        for &k in list {
            o.varint(k as i32);
        }
        if let Some(s) = shown {
            o.varint(s.len() as i32);
            for &k in s {
                o.varint(k as i32);
            }
        }
        o
    }

    /// qm.a(oq): js(a, d(), e(), c, d)
    pub fn init_packet(&self) -> Out {
        let k: Vec<usize> = (0..self.known.len()).filter(|&k| self.known[k]).collect();
        let s: Vec<usize> = (0..self.shown.len()).filter(|&k| self.shown[k]).collect();
        self.packet(0, &k, Some(&s))
    }
}

/// qm.a(List, oq) — oq.a(List): 모르고 숨김 아닌 것만 a·g, 더할 때마다 m.f(recipe_unlocked), 끝에 js(b, 더한 것) (비어도 보낸다)
pub fn unlock(srv: &mut Server, i: usize, ks: &[usize]) {
    if i >= srv.players.len() || !srv.players[i].rbook.on {
        return;
    }
    let mut added = Vec::new();
    for &k in ks {
        if !srv.players[i].rbook.knows(k) && !hidden(k) {
            let b = &mut srv.players[i].rbook;
            b.add(k);
            b.shown[k] = true;
            added.push(k);
            let name = name_of(k);
            super::advance::trigger(srv, i, "recipe_unlocked", |_, c| c.get("recipe").and_then(|r| r.as_str()).is_some_and(|r| {
                let r = r.to_ascii_lowercase();
                (if r.contains(':') { r } else { format!("minecraft:{r}") }) == name
            }));
        }
    }
    if i < srv.players.len() {
        let o = srv.players[i].rbook.packet(1, &added, None);
        srv.players[i].conn.send(super::wire::raw12(o));
    }
}

/// oq.a(nf[]) (발전 과제 보상 l.a): 이름 → 조합법 (모르는 이름은 정품 aku.a 가 null — 목록에 null 이 들어가 qm.a 에서 d(null) = -1 → 버림)
pub fn unlock_names(srv: &mut Server, i: usize, names: &[&str]) {
    let ks: Vec<usize> = names.iter().filter_map(|n| id_of(n)).collect();
    unlock(srv, i, &ks);
}

/// qm.b(List, oq): 아는 것만 ql.c (아는 것·보여 줄 것 지움), js(c, 뺀 것)
pub fn lock(srv: &mut Server, i: usize, ks: &[usize]) {
    if !srv.players[i].rbook.on {
        return;
    }
    let b = &mut srv.players[i].rbook;
    let mut gone = Vec::new();
    for &k in ks {
        if b.knows(k) {
            b.known[k] = false;
            b.shown[k] = false;
            gone.push(k);
        }
    }
    let o = b.packet(2, &gone, None);
    srv.players[i].conn.send(super::wire::raw12(o));
}

/// pa.a(ls) (ext::RECIPE_INFO): 0 = 본 조합법(ql.f: 보여 줄 것에서 뺌), 1 = 책 열림·거르기
pub fn info(srv: &mut Server, i: usize, body: &[u8]) {
    let mut b = crate::proto::Buf::new(body);
    let Ok(kind) = b.varint() else { return };
    let rb = &mut srv.players[i].rbook;
    match kind {
        0 => {
            // aku.a(int): 없는 번호는 null → BitSet.clear(-1) 에서 예외 (주 스레드 작업이라 끊지는 않음) → 무시
            if let Ok(k) = b.i32() {
                if k >= 0 && (k as usize) < rb.shown.len() {
                    rb.shown[k as usize] = false;
                }
            }
        }
        1 => {
            if let (Ok(open), Ok(filter)) = (b.bool(), b.bool()) {
                rb.gui_open = open;
                rb.filter = filter;
            }
        }
        _ => {}
    }
}

/// cz CommandRecipe: recipe <give|take> <player> <name|*>
pub fn command(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    use crate::cmd_tr::{err, ok, s, usage};
    if a.len() < 2 {
        return vec![usage("commands.recipe.usage")];
    }
    let give = a[0].eq_ignore_ascii_case("give");
    let take = a[0].eq_ignore_ascii_case("take");
    if !give && !take {
        return vec![usage("commands.recipe.usage")];
    }
    let targets = match crate::cmd_sel::players(srv, me, src, a[1]) {
        Ok(t) => t,
        Err(e) => return vec![e],
    };
    let mut out = Vec::new();
    for t in targets {
        // 정품은 ☃[2] 를 그냥 읽는다 → 인수가 둘이면 ArrayIndexOutOfBounds → j.a 가 commands.generic.exception
        let Some(&what) = a.get(2) else {
            out.push(err("commands.generic.exception", &[]));
            return out;
        };
        let name = srv.players[t].name.clone();
        if what == "*" {
            let all: Vec<usize> = (0..table().len()).collect();
            if give {
                unlock(srv, t, &all);
                out.push(ok("commands.recipe.give.success.all", &[s(&name)]));
            } else {
                lock(srv, t, &all);
                out.push(ok("commands.recipe.take.success.all", &[s(&name)]));
            }
            continue;
        }
        let Some(k) = id_of(what) else {
            out.push(err("commands.recipe.unknownrecipe", &[s(what)]));
            return out;
        };
        if hidden(k) {
            out.push(err("commands.recipe.unsupported", &[s(what)]));
            return out;
        }
        // akt.b().r() getDisplayName — 1.12 에 새로 생긴 아이템은 isrv 에 영어 이름표가 없어 빈 글 (미확인)
        let item = match &crate::craft::tables().crafting[k] {
            crate::craft::Recipe::Shaped12 { out, .. } | crate::craft::Recipe::Shapeless12 { out, .. } => crate::enchant::default_name(out),
            _ => String::new(),
        };
        if give == srv.players[t].rbook.knows(k) {
            let key = if give { "commands.recipe.alreadyHave" } else { "commands.recipe.dontHave" };
            out.push(err(key, &[s(&name), s(&item)]));
            return out;
        }
        if give {
            unlock(srv, t, &[k]);
            out.push(ok("commands.recipe.give.success.one", &[s(&name), s(&item)]));
        } else {
            lock(srv, t, &[k]);
            out.push(ok("commands.recipe.take.success.one", &[s(&item), s(&name)]));
        }
    }
    out
}

// ───────── aef RecipeItemHelper ─────────

/// aef.b(aip): (아이템 번호 << 16) | (하위 종류가 있으면 메타, 아니면 0)
pub fn key(id: i16, damage: i16) -> i32 {
    let sub = crate::craft::info(id).sub;
    (id as i32) << 16 | if sub { damage as i32 & 0xFFFF } else { 0 }
}

/// aef.b(int) → 아이템 하나 (0 = 빈 것)
pub fn stack_of(k: i32) -> Option<Item> {
    (k != 0).then(|| Item::new((k >> 16 & 0xFFFF) as i16, 1, (k & 0xFFFF) as i16))
}

/// aip.h() isItemDamaged
pub fn damaged(it: &Item) -> bool {
    crate::block::item(it.id as i32).is_some_and(|r| r.max_damage > 0) && it.damage > 0
}

/// aip.x() isItemEnchanted: 태그에 비지 않은 ench 목록
pub fn enchanted(it: &Item) -> bool {
    matches!(it.tag.as_ref().and_then(|t| t.get("ench")), Some(Tag::List(_, v)) if !v.is_empty())
}

/// aip.t() hasDisplayName
pub fn named(it: &Item) -> bool {
    matches!(it.tag.as_ref().and_then(|t| t.compound("display")).and_then(|d| d.get("Name")), Some(Tag::Str(_)))
}

/// 조합법 재료 목록 (akt.d(): 모양 = w×h 칸 그대로(빈 칸 포함), 모양 없음 = 목록, 특수 = 빈 목록). 칸마다 후보 키(akq.b — 정렬)
pub fn ingredients(k: usize) -> Vec<Option<Vec<i32>>> {
    let conv = |c: &Vec<(i16, i16)>| {
        let mut v: Vec<i32> = c.iter().map(|&(id, m)| key(id, m)).collect();
        v.sort();
        v
    };
    match &crate::craft::tables().crafting[k] {
        crate::craft::Recipe::Shaped12 { input, .. } => input.iter().map(|c| c.as_ref().map(conv)).collect(),
        crate::craft::Recipe::Shapeless12 { input, .. } => input.iter().map(|c| Some(conv(c))).collect(),
        _ => vec![],
    }
}

/// aef: 키 → 개수 (Int2IntOpenHashMap, 없으면 0)
#[derive(Default)]
pub struct Stacked {
    pub map: HashMap<i32, i32>,
}

impl Stacked {
    fn get(&self, k: i32) -> i32 {
        self.map.get(&k).copied().unwrap_or(0)
    }
    /// aef.a(aip): 빈 것·닳은 것·인챈트·이름 붙은 것은 안 셈
    pub fn account(&mut self, it: &Item) {
        if it.count > 0 && !damaged(it) && !enchanted(it) && !named(it) {
            *self.map.entry(key(it.id, it.damage)).or_insert(0) += it.count as i32;
        }
    }
    /// aef.a(int, int): 넉넉하면 빼고 뺀 수, 아니면 0
    fn take(&mut self, k: i32, n: i32) -> i32 {
        let c = self.get(k);
        if c >= n {
            self.map.insert(k, c - n);
            n
        } else {
            0
        }
    }
    fn give(&mut self, k: i32, n: i32) {
        let c = self.get(k);
        self.map.insert(k, c + n);
    }
    /// aef.a(akt, IntList) = a(akt, IntList, 1)
    pub fn can_craft(&mut self, all: &[Option<Vec<i32>>], out: Option<&mut Vec<i32>>) -> bool {
        self.craft(all, out, 1)
    }
    /// aef.a(akt, IntList, int) = new aef.a(akt).a(int, IntList)
    pub fn craft(&mut self, all: &[Option<Vec<i32>>], out: Option<&mut Vec<i32>>, n: i32) -> bool {
        Matcher::new(self, all).try_pick(n, out)
    }
    /// aef.b(akt, IntList) = new aef.a(akt).b(Integer.MAX_VALUE, IntList)
    pub fn biggest(&mut self, all: &[Option<Vec<i32>>], out: Option<&mut Vec<i32>>) -> i32 {
        Matcher::new(self, all).max(i32::MAX, out)
    }
}

/// aef.a (안쪽 클래스): 재료 d 개 ↔ 가진 아이템 f 개 이분 매칭. 칸(g BitSet): [0,d) 재료 방문 · [d,d+f) 아이템 방문 ·
/// [d+f, d+f+d) 재료 채워짐 · 그 뒤 (아이템, 재료) 짝마다 2칸 (있음 · 짝지어짐)
struct Matcher<'a> {
    st: &'a mut Stacked,
    all: &'a [Option<Vec<i32>>],
    ings: Vec<&'a Vec<i32>>,
    d: usize,
    e: Vec<i32>,
    f: usize,
    g: Vec<bool>,
    h: Vec<usize>,
}

impl<'a> Matcher<'a> {
    fn new(st: &'a mut Stacked, all: &'a [Option<Vec<i32>>]) -> Matcher<'a> {
        let ings: Vec<&Vec<i32>> = all.iter().flatten().collect();
        let d = ings.len();
        // a(): 재료 후보 합집합 (IntAVLTreeSet = 정렬), 개수 0 인 것 빼기
        let mut e: Vec<i32> = ings.iter().flat_map(|c| c.iter().copied()).collect();
        e.sort();
        e.dedup();
        e.retain(|&k| st.get(k) > 0);
        let f = e.len();
        let mut m = Matcher { st, all, ings, d, e, f, g: Vec::new(), h: Vec::new() };
        for i in 0..d {
            for j in 0..f {
                if m.ings[i].contains(&m.e[j]) {
                    let x = m.edge(true, j, i);
                    m.set(x, true);
                }
            }
        }
        m
    }
    fn bit(&self, x: usize) -> bool {
        self.g.get(x).copied().unwrap_or(false)
    }
    fn set(&mut self, x: usize, v: bool) {
        if x >= self.g.len() {
            if !v {
                return;
            }
            self.g.resize(x + 1, false);
        }
        self.g[x] = v;
    }
    fn clear(&mut self, n: usize) {
        for x in 0..n.min(self.g.len()) {
            self.g[x] = false;
        }
    }
    /// d(boolean, int, int): 참이면 (아이템 a, 재료 b), 거짓이면 (재료 a, 아이템 b) → 같은 짝 칸
    fn edge(&self, flag: bool, a: usize, b: usize) -> usize {
        let k = if flag { a * self.d + b } else { b * self.d + a };
        self.d + self.f + self.d + 2 * k
    }
    /// a(boolean, int, int) 짝 있음
    fn has(&self, flag: bool, a: usize, b: usize) -> bool {
        self.bit(self.edge(flag, a, b))
    }
    /// b(boolean, int, int): flag != 짝지어짐
    fn free(&self, flag: bool, a: usize, b: usize) -> bool {
        flag != self.bit(1 + self.edge(flag, a, b))
    }
    /// c(boolean, int, int) 짝지어짐 뒤집기
    fn flip(&mut self, flag: bool, a: usize, b: usize) {
        let x = 1 + self.edge(flag, a, b);
        let v = !self.bit(x);
        self.set(x, v);
    }
    /// c(boolean, int): 참 = 재료 방문 칸, 거짓 = 아이템 방문 칸
    fn vis(&self, flag: bool, x: usize) -> usize {
        (if flag { 0 } else { self.d }) + x
    }
    fn visit(&mut self, flag: bool, x: usize) {
        let v = self.vis(flag, x);
        self.set(v, true);
        self.h.push(x);
    }
    fn visited(&self, flag: bool, x: usize) -> bool {
        self.bit(self.vis(flag, x))
    }
    fn done(&self, x: usize) -> bool {
        self.bit(self.d + self.f + x)
    }
    fn mark_done(&mut self, x: usize) {
        let v = self.d + self.f + x;
        self.set(v, true);
    }

    /// a(int): 늘림 길 찾기
    fn path(&mut self, n: i32) -> bool {
        let f = self.f;
        for x in 0..f {
            if self.st.get(self.e[x]) >= n {
                self.visit(false, x);
                while !self.h.is_empty() {
                    let sz = self.h.len();
                    let item = sz & 1 == 1;
                    let last = self.h[sz - 1];
                    if !item && !self.done(last) {
                        break;
                    }
                    let lim = if item { self.d } else { f };
                    let mut y = 0;
                    loop {
                        if y < lim {
                            if self.visited(item, y) || !self.has(item, last, y) || !self.free(item, last, y) {
                                y += 1;
                                continue;
                            }
                            self.visit(item, y);
                        }
                        if self.h.len() == sz {
                            self.h.pop();
                        }
                        break;
                    }
                }
                if !self.h.is_empty() {
                    return true;
                }
            }
        }
        false
    }

    /// a(int, IntList): n 벌 만들 수 있나 (채우면 칸마다 고른 키, 빈 칸 0)
    fn try_pick(&mut self, n: i32, mut out: Option<&mut Vec<i32>>) -> bool {
        if n <= 0 {
            return true;
        }
        let mut got = 0;
        while self.path(n) {
            let k0 = self.e[self.h[0]];
            self.st.take(k0, n);
            let last = self.h.len() - 1;
            self.mark_done(self.h[last]);
            for k in 0..last {
                let (a, b) = (self.h[k], self.h[k + 1]);
                self.flip(k & 1 == 0, a, b);
            }
            self.h.clear();
            self.clear(self.d + self.f);
            got += 1;
        }
        let ok = got == self.d;
        let fill = ok && out.is_some();
        if fill {
            out.as_mut().unwrap().clear();
        }
        self.clear(self.d + self.f + self.d);
        // 정품 그대로: 채우지 않을 때는 빈 칸도 재료 번호를 하나 먹는다 (그 뒤 재료는 엉뚱한 짝을 본다)
        let mut ii = 0;
        let all = self.all;
        for slot in all {
            if fill && slot.is_none() {
                out.as_mut().unwrap().push(0);
            } else {
                for j in 0..self.f {
                    if self.free(false, ii, j) {
                        self.flip(true, j, ii);
                        self.st.give(self.e[j], n);
                        if fill {
                            out.as_mut().unwrap().push(self.e[j]);
                        }
                    }
                }
                ii += 1;
            }
        }
        ok
    }

    /// b(): 재료마다 가진 후보 중 가장 많은 개수, 그 최솟값 (정품: 결과가 0 이 되면 더 안 줄임)
    fn min_count(&self) -> i32 {
        let mut r = i32::MAX;
        for c in &self.ings {
            let mut m = 0;
            for &k in c.iter() {
                m = m.max(self.st.get(k));
            }
            if r > 0 {
                r = r.min(m);
            }
        }
        r
    }

    /// b(int, IntList): 둘로 나눠 찾기
    fn max(&mut self, limit: i32, out: Option<&mut Vec<i32>>) -> i32 {
        let mut lo: i64 = 0;
        let mut hi: i64 = (limit.min(self.min_count())) as i64 + 1;
        loop {
            let mid = (lo + hi) / 2;
            if self.try_pick(mid as i32, None) {
                if hi - lo <= 1 {
                    if mid > 0 {
                        self.try_pick(mid as i32, out);
                    }
                    return mid as i32;
                }
                lo = mid;
            } else {
                hi = mid;
            }
        }
    }
}

#[cfg(test)]
#[path = "recipe_tests.rs"]
mod tests;
