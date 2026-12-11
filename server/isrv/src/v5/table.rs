//! 세계 번호표 — `level.dat` Data 의 `Gesshoku: { Registry: { "모드id:이름": 번호(int) … } }` (mods-v5.md §2).
//!
//! - 블록 번호 256..4095(정품 아이템 id 256..=453·여유 454..=511·2256..=2267 은 건너뜀 — 블록 아이템 id = 블록 번호, 새 세계는 512 부터),
//!   아이템 4096..31999 — 범위가 겹치지 않아 이름→번호 한 표로 종류까지 안다.
//! - 옛 세계 옮기기: 예전 규칙(1.8.9 정품까지만 건너뜀)으로 432..=511 에 붙은 블록은 읽을 때 새 번호로 옮기고
//!   `Gesshoku: { Moved: { "옛번호": 새번호 } }` 에 적는다. 청크는 읽을 때마다 이 표로 바꾼다(chunk.rs) — 옛 번호는 다시는 블록 번호가
//!   되지 않으므로 두 번 바꿔도 같다. 아이템 스택·피스톤·떨어지는 블록은 이름으로 저장돼 옮길 것이 없다.
//!   ---- content1165b ---- 1.16.5 규칙 밖(30000..)의 아이템도 표 번호만 옮기고 Moved 에 적는다 (relocate).
//! - 처음 등록 때 붙인 번호는 그 세계에서 바뀌지 않는다. 모드가 빠져도 표에서 지우지 않는다(→ 「없는 블록」 자리표시,
//!   청크의 그 번호 칸은 그대로 저장된다). 다시 넣으면 같은 번호로 살아난다.
//! - 표가 비어 있고 level.dat 에 원래 없던 세계는 아무것도 쓰지 않는다 (v5 없는 세계는 비트 그대로).

use super::{Kind, Reg};
use crate::nbt::{Compound, Tag};
use std::collections::{BTreeMap, BTreeSet};

pub const KEY: &str = "Gesshoku";
pub const REGISTRY: &str = "Registry";
pub const MOVED: &str = "Moved";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    /// 이름 → 번호
    pub map: BTreeMap<String, u16>,
    /// 옛 번호 → 새 번호 (같은 종류). 블록: 옛 규칙으로 1.12 정품 아이템 번호에 붙었던 것 등 — 청크를 읽을 때 바꾼다. 아이템: 1.16.5 의 30000..
    pub moved: BTreeMap<u16, u16>,
}

/// [`Table::assign`] 결과
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Assigned {
    /// 새로 번호를 받은 이름
    pub fresh: Vec<String>,
    /// 종류가 바뀌어 옛 번호를 `이름@종류` 로 옮겨 둔 것·되찾은 것 (로그 줄)
    pub stashed: Vec<String>,
    /// 번호를 못 받은 이름 하나하나 (그 이름만 꺼짐)
    pub errors: Vec<String>,
}

/// 종류가 바뀐 이름의 옛 번호를 담아 두는 표 이름 — `모드id:이름@block` 등. `@` 는 [`super::valid_name`] 에 없어 모드가 등록할 수 없다
pub fn stash_name(name: &str, kind: Kind) -> String {
    let k = match kind {
        Kind::Block => "block",
        Kind::Item => "item",
        Kind::Entity => "entity",
    };
    format!("{name}@{k}")
}

impl Table {
    /// level.dat Data 에서 읽는다. 범위 밖 번호·겹친 번호는 버리고 경고
    pub fn from_level(data: &Compound) -> Table {
        let mut t = Table::default();
        let Some(reg) = data.compound(KEY).and_then(|g| g.compound(REGISTRY)) else { return t };
        let mut used = BTreeSet::new();
        for (name, tag) in &reg.0 {
            let Some(n) = tag.int().and_then(|n| u16::try_from(n).ok()).filter(|&n| Kind::of_num(n).is_some()) else {
                eprintln!("[v5] level.dat Gesshoku.Registry `{name}` 번호가 범위 밖 — 버림");
                continue;
            };
            if !used.insert(n) {
                eprintln!("[v5] level.dat Gesshoku.Registry `{name}` 번호 {n} 이 겹친다 — 버림");
                continue;
            }
            t.map.insert(name.clone(), n);
        }
        if let Some(m) = data.compound(KEY).and_then(|g| g.compound(MOVED)) {
            for (k, v) in &m.0 {
                let (Some(a), Some(b)) = (k.parse::<u16>().ok(), v.int().and_then(|n| u16::try_from(n).ok())) else { continue };
                // ---- content1165 ---- 옮김은 세계에 한 번 적히면 어느 버전으로 열어도 지킨다 (1.16.5 규칙에서 옮긴 512 → 1024 를
                // 1.12.2 로 다시 열 때도 — 예전엔 「지금 규칙으로 못 쓰는 번호」만 읽어 1.12 에선 버려졌다). 옛 번호가 지금 표에 살아 있으면 안 씀
                // ---- content1165b ---- 아이템 옮김(1.16.5 규칙의 30000.. → 빈 아이템 번호)도 같은 표 — 종류가 같은 짝만
                let (ka, kb) = (Kind::of_num(a), Kind::of_num(b));
                if ka == kb && matches!(ka, Some(Kind::Block | Kind::Item)) && a != b && !used.contains(&a) {
                    t.moved.insert(a, b);
                }
            }
        }
        t.relocate();
        t
    }

    /// 지금 규칙으로 쓸 수 없는 번호에 있는 블록·아이템을 같은 종류의 가장 작은 빈 번호로 옮긴다. 옮긴 수.
    /// 블록: 옛 규칙 432..=511(정품 아이템 번호)·1.16.5 의 256..1024(클라 1.16 새 블록 자리). 아이템(---- content1165b ----): 1.16.5 의
    /// 30000..(클라 1.16 새 아이템 자리 — src/ver/v1165/items.rs NEW_BASE). 아이템 스택은 이름으로 저장돼(proto.rs Item::to_nbt) 표 번호만 바꾸면 되고,
    /// Moved 에도 적어 옛 번호를 다시 주지 않는다(청크는 블록 번호 ≤ 4095 만 보므로 아이템 짝은 청크에 안 닿는다)
    pub fn relocate(&mut self) -> usize {
        let mut used: BTreeSet<u16> = self.map.values().copied().chain(self.moved.keys().copied()).collect();
        let ok = |k: Kind, n: u16| match k {
            Kind::Block => super::block::block_num_ok(n),
            Kind::Item => super::block::item_num_ok(n),
            Kind::Entity => true,
        };
        let bad: Vec<(String, u16, Kind)> =
            self.map.iter().filter_map(|(k, &n)| Kind::of_num(n).filter(|&kind| kind != Kind::Entity && !ok(kind, n)).map(|kind| (k.clone(), n, kind))).collect();
        for (name, old, kind) in &bad {
            let (lo, hi) = kind.range();
            let Some(new) = (lo..=hi).find(|n| !used.contains(n) && ok(*kind, *n)) else {
                eprintln!("[v5] {kind:?} 번호가 모자라 `{name}`({old}) 를 옮기지 못한다");
                continue;
            };
            used.insert(new);
            self.map.insert(name.clone(), new);
            // ---- content1165 ---- 예전에 이 번호로 옮겨 둔 것(432 → 512)도 새 번호로 (청크는 한 번에 끝 번호로 바뀐다)
            for v in self.moved.values_mut() {
                if *v == *old {
                    *v = new;
                }
            }
            self.moved.insert(*old, new);
            eprintln!("[v5] 옛 {kind:?} 번호 옮김: `{name}` {old} → {new} (지금 버전 규칙으로 못 쓰는 번호 — 정품 아이템 번호 또는 1.16.5 클라 새 블록·아이템 자리)");
        }
        bad.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// level.dat Data 에 쓴다 (표가 비었고 원래 키가 없으면 안 쓴다). Gesshoku 의 다른 칸은 그대로
    pub fn write_level(&self, data: &mut Compound) {
        if self.map.is_empty() && self.moved.is_empty() && !data.has(KEY) {
            return;
        }
        let mut reg = Compound::new();
        // 번호 순 (사람이 읽기 쉽게, 같은 표면 같은 바이트)
        let mut v: Vec<(&String, &u16)> = self.map.iter().collect();
        v.sort_by_key(|(_, n)| **n);
        for (name, n) in v {
            reg.set(name, Tag::Int(*n as i32));
        }
        let mut g = data.compound(KEY).cloned().unwrap_or_default();
        g.set(REGISTRY, Tag::Compound(reg));
        if !self.moved.is_empty() {
            let mut m = Compound::new();
            for (a, b) in &self.moved {
                m.set(&a.to_string(), Tag::Int(*b as i32));
            }
            g.set(MOVED, Tag::Compound(m));
        }
        data.set(KEY, Tag::Compound(g));
    }

    pub fn kind_of(&self, name: &str) -> Option<Kind> {
        self.map.get(name).and_then(|&n| Kind::of_num(n))
    }

    /// 지금 등록된 것에 번호를 붙인다. 이미 표에 있는 이름은 그 번호, 새 이름은 `hints` 번호(비었으면) 또는 범위의 가장 작은 빈 번호.
    ///
    /// 한 이름의 문제는 그 이름에서 끝난다 — 나머지 이름은 계속 번호를 받는다 (예전에는 종류 충돌 하나에 새 이름 전부가 꺼졌다).
    ///
    /// 종류가 바뀐 이름 (표에는 블록인데 이번엔 아이템으로 등록 등): 세계의 옛 번호는 그대로 두고 **이름만** `이름@옛종류`
    /// ([`stash_name`]) 로 옮긴다. `@` 는 등록 이름에 못 쓰는 글자라 어떤 모드도 그 이름을 등록하지 못하니, 옛 번호는 「빠진 모드」 와
    /// 같은 자리표시가 되어 청크·저장의 그 번호 칸이 그대로 남는다. 그리고 원래 이름은 새 종류의 번호를 받는다
    /// (`이름@새종류` 로 옮겨 둔 번호가 있으면 그 번호를 되찾는다 — 28차→29차→28차처럼 왔다 갔다 해도 처음 번호로 돌아온다).
    /// 다른 이름의 번호는 하나도 바뀌지 않는다.
    pub fn assign<'a>(&mut self, regs: impl IntoIterator<Item = (&'a Reg, &'a BTreeMap<String, u16>)>) -> Assigned {
        let mut out = Assigned::default();
        // ---- content1165 ---- 옮기고 비운 옛 번호(Moved 열쇠)는 다시 주지 않는다 — 그 번호의 저장 칸은 옮겨진 블록 것
        let mut used: BTreeSet<u16> = self.map.values().copied().chain(self.moved.keys().copied()).collect();
        // 이번에 이미 본 이름 (같은 이름을 두 번 — 다른 모드·다른 종류로 — 등록하면 뒤엣것만 뺀다)
        let mut seen: BTreeMap<String, Kind> = BTreeMap::new();
        for (reg, hints) in regs {
            for (kind, name) in &reg.entries {
                if let Some(&k0) = seen.get(name) {
                    if k0 != *kind {
                        out.errors.push(format!("`{name}` 가 이번에 {k0:?} 와 {kind:?} 로 두 번 등록됐다 — 뒤의 {kind:?} 는 번호 없이 둔다"));
                    }
                    continue;
                }
                seen.insert(name.clone(), *kind);
                if let Some(&n) = self.map.get(name) {
                    let Some(old) = Kind::of_num(n) else { continue };
                    if old == *kind {
                        continue;
                    }
                    // 종류가 바뀜: 옛 번호를 `이름@옛종류` 로 옮겨 둔다 (번호 그대로)
                    let keep = stash_name(name, old);
                    if self.map.contains_key(&keep) {
                        // 생길 일이 없지만(되찾을 때 지운다) 혹시 있으면 아무것도 덮어쓰지 않고 이 이름만 끈다
                        out.errors.push(format!("`{name}` 가 이 세계에서는 {old:?}({n}) 였는데 {kind:?} 로 등록됐고 `{keep}` 도 이미 있다 — 이 이름만 번호 없이 둔다"));
                        continue;
                    }
                    self.map.remove(name);
                    self.map.insert(keep.clone(), n);
                    out.stashed.push(format!("`{name}` {old:?}({n}) → {kind:?}: 옛 번호 {n} 은 `{keep}` 로 남겨 자리표시"));
                }
                // 예전에 옮겨 둔 이 종류의 번호가 있으면 되찾는다
                let back = stash_name(name, *kind);
                if let Some(&n) = self.map.get(&back).filter(|&&n| Kind::of_num(n) == Some(*kind)) {
                    self.map.remove(&back);
                    self.map.insert(name.clone(), n);
                    out.stashed.push(format!("`{name}` {kind:?}: `{back}` 에 남겨 둔 번호 {n} 을 되찾음"));
                    continue;
                }
                let (lo, hi) = kind.range();
                let local = name.split_once(':').map(|(_, l)| l).unwrap_or(name);
                // 블록 번호는 블록 아이템 id 와 같아서 정품 아이템 id 를 건너뛴다 (2단계, block::block_num_ok)
                let ok = |n: &u16| {
                    (lo..=hi).contains(n)
                        && !used.contains(n)
                        && match kind {
                            Kind::Block => super::block::block_num_ok(*n),
                            Kind::Item => super::block::item_num_ok(*n), // ---- content1165 ----
                            Kind::Entity => true,
                        }
                };
                let n = match hints.get(local).copied().filter(ok).or_else(|| (lo..=hi).find(ok)) {
                    Some(n) => n,
                    None => {
                        out.errors.push(format!("{kind:?} 번호가 모자란다 ({lo}..{hi}) — `{name}` 은 번호 없이 둔다"));
                        continue;
                    }
                };
                used.insert(n);
                self.map.insert(name.clone(), n);
                out.fresh.push(name.clone());
            }
        }
        out
    }

    /// 표에는 있는데 지금 등록되지 않은 이름 (모드가 빠짐 → 자리표시)
    pub fn missing<'a>(&self, regs: impl IntoIterator<Item = &'a Reg>) -> Vec<String> {
        let live: BTreeSet<&str> = regs.into_iter().flat_map(|r| r.entries.iter().map(|(_, n)| n.as_str())).collect();
        self.map.keys().filter(|k| !live.contains(k.as_str())).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(entries: &[(Kind, &str)]) -> Reg {
        Reg { entries: entries.iter().map(|(k, n)| (*k, n.to_string())).collect(), ..Default::default() }
    }

    #[test]
    fn 번호_고정과_자리표시() {
        let none = BTreeMap::new();
        let a = reg(&[(Kind::Block, "a:ore"), (Kind::Item, "a:gem")]);
        let b = reg(&[(Kind::Block, "b:x")]);
        let mut t = Table::default();
        t.assign([(&a, &none), (&b, &none)]);
        assert_eq!(t.map["a:ore"], 512);
        assert_eq!(t.map["a:gem"], 4096);
        assert_eq!(t.map["b:x"], 513);
        // 저장 왕복
        let mut d = Compound::new();
        t.write_level(&mut d);
        let t2 = Table::from_level(&d);
        assert_eq!(t, t2);
        // a 가 빠지고 b 만: a 번호는 그대로 남고(자리표시) 새 이름은 빈 번호
        let b2 = reg(&[(Kind::Block, "b:x"), (Kind::Block, "b:y")]);
        let mut t3 = t2.clone();
        t3.assign([(&b2, &none)]);
        assert_eq!(t3.map["a:ore"], 512);
        assert_eq!(t3.map["b:y"], 514);
        assert_eq!(t3.missing([&b2]), vec!["a:gem".to_string(), "a:ore".to_string()]);
        // 다시 넣으면 같은 번호
        let mut t4 = t3.clone();
        t4.assign([(&a, &none), (&b2, &none)]);
        assert_eq!(t4.map["a:ore"], 512);
        assert!(t4.missing([&a, &b2]).is_empty());
    }

    #[test]
    fn 힌트와_종류_바뀜() {
        let mut h = BTreeMap::new();
        h.insert("ore".to_string(), 600u16);
        // 정품 아이템 id(300 = 정품 아이템) 힌트는 무시된다
        let mut h2 = BTreeMap::new();
        h2.insert("ore".to_string(), 300u16);
        let mut t0 = Table::default();
        t0.assign([(&reg(&[(Kind::Block, "a:ore")]), &h2)]);
        assert_eq!(t0.map["a:ore"], 512);
        // 1.12 정품 아이템 번호(440 물약 화살) 힌트도 무시
        let mut h3 = BTreeMap::new();
        h3.insert("ore".to_string(), 440u16);
        let mut t00 = Table::default();
        t00.assign([(&reg(&[(Kind::Block, "a:ore")]), &h3)]);
        assert_eq!(t00.map["a:ore"], 512);
        let a = reg(&[(Kind::Block, "a:ore")]);
        let mut t = Table::default();
        t.assign([(&a, &h)]);
        assert_eq!(t.map["a:ore"], 600);
        let none = BTreeMap::new();
        let bad = reg(&[(Kind::Item, "a:ore")]);
        let r = t.assign([(&bad, &none)]);
        assert!(r.errors.is_empty() && r.stashed.len() == 1, "{r:?}");
        assert_eq!(t.map["a:ore@block"], 600, "옛 블록 번호는 그대로 남는다");
        assert_eq!(t.map["a:ore"], 4096);
    }

    fn roundtrip(t: &Table) -> Table {
        let mut d = Compound::new();
        t.write_level(&mut d);
        Table::from_level(&d)
    }

    /// 28차 세계(tripod = 블록)에 29차(tripod = 아이템 + tripod_block 블록)를 올림: tripod 만 옮기고 나머지 번호는 그대로, 새 이름도 번호를 받는다
    #[test]
    fn 종류_충돌_블록에서_아이템() {
        let none = BTreeMap::new();
        let v28 = reg(&[(Kind::Block, "sbw:sandbag"), (Kind::Block, "sbw:tripod"), (Kind::Item, "sbw:gun"), (Kind::Entity, "sbw:tank")]);
        let mut t = Table::default();
        assert!(t.assign([(&v28, &none)]).errors.is_empty());
        let before = t.clone();
        let t = roundtrip(&t);
        assert_eq!(t, before);
        let v29 = reg(&[
            (Kind::Block, "sbw:sandbag"),
            (Kind::Item, "sbw:tripod"),
            (Kind::Block, "sbw:tripod_block"),
            (Kind::Item, "sbw:gun"),
            (Kind::Entity, "sbw:tank"),
            (Kind::Block, "sbw:hee_block"),
            (Kind::Item, "sbw:hee"),
        ]);
        let mut t2 = t.clone();
        let r = t2.assign([(&v29, &none)]);
        assert!(r.errors.is_empty(), "{r:?}");
        assert_eq!(r.stashed.len(), 1);
        // 다른 이름 번호는 하나도 안 바뀜
        for k in ["sbw:sandbag", "sbw:gun", "sbw:tank"] {
            assert_eq!(t2.map[k], before.map[k], "{k}");
        }
        // 옛 블록 번호는 `@block` 이름으로 그대로 (청크의 그 칸은 자리표시)
        assert_eq!(t2.map["sbw:tripod@block"], before.map["sbw:tripod"]);
        assert_eq!(Kind::of_num(t2.map["sbw:tripod"]), Some(Kind::Item));
        for k in ["sbw:tripod_block", "sbw:hee_block", "sbw:hee"] {
            assert!(t2.map.contains_key(k), "새 이름 {k} 도 번호");
        }
        assert_eq!(r.fresh.len(), 4, "tripod(아이템)·tripod_block·hee_block·hee");
        assert_eq!(t2.missing([&v29]), vec!["sbw:tripod@block".to_string()]);
        // 번호 겹침 없음
        let nums: BTreeSet<u16> = t2.map.values().copied().collect();
        assert_eq!(nums.len(), t2.map.len());
        // 저장 왕복, 다시 올려도 그대로
        let t3 = roundtrip(&t2);
        assert_eq!(t3, t2);
        let mut t4 = t3.clone();
        let r = t4.assign([(&v29, &none)]);
        assert!(r.fresh.is_empty() && r.stashed.is_empty() && r.errors.is_empty(), "{r:?}");
        assert_eq!(t4, t3);
        // 28차로 되돌리면 tripod 블록은 처음 번호를 되찾는다 (29차 아이템 번호는 `@item` 으로 남음)
        let mut t5 = t4.clone();
        let r = t5.assign([(&v28, &none)]);
        assert!(r.errors.is_empty(), "{r:?}");
        assert_eq!(t5.map["sbw:tripod"], before.map["sbw:tripod"]);
        assert_eq!(t5.map["sbw:tripod@item"], t4.map["sbw:tripod"]);
        assert!(!t5.map.contains_key("sbw:tripod@block"));
        // 다시 29차 → 아이템 번호도 되찾음
        let mut t6 = roundtrip(&t5);
        t6.assign([(&v29, &none)]);
        assert_eq!(t6, t4);
    }

    /// 로그의 실제 경우: 세계에는 tripod 가 아이템인데 이번엔 블록 — tripod 만 옮기고 나머지 새 이름(82개 중 일부)은 정상 부여
    #[test]
    fn 종류_충돌_아이템에서_블록() {
        let none = BTreeMap::new();
        let old = reg(&[(Kind::Item, "sbw:tripod"), (Kind::Item, "sbw:gun"), (Kind::Block, "sbw:ore")]);
        let mut t = Table::default();
        t.assign([(&old, &none)]);
        let before = roundtrip(&t);
        let rtm = reg(&[(Kind::Block, "rtm:rail")]);
        let new = reg(&[(Kind::Item, "sbw:gun"), (Kind::Block, "sbw:ore"), (Kind::Block, "sbw:tripod"), (Kind::Block, "sbw:sandbag"), (Kind::Item, "sbw:hee"), (Kind::Item, "sbw:charm_axolotl")]);
        let mut t2 = before.clone();
        let r = t2.assign([(&rtm, &none), (&new, &none)]);
        assert!(r.errors.is_empty(), "{r:?}");
        assert_eq!(r.fresh, vec!["rtm:rail", "sbw:tripod", "sbw:sandbag", "sbw:hee", "sbw:charm_axolotl"]);
        assert_eq!(t2.map["sbw:gun"], before.map["sbw:gun"]);
        assert_eq!(t2.map["sbw:ore"], before.map["sbw:ore"]);
        assert_eq!(t2.map["sbw:tripod@item"], before.map["sbw:tripod"]);
        assert_eq!(Kind::of_num(t2.map["sbw:tripod"]), Some(Kind::Block));
        assert_eq!(roundtrip(&t2), t2);
    }

    /// 같은 이름을 이번에 두 종류로 등록: 뒤엣것만 빠지고 나머지는 계속
    #[test]
    fn 같은_이름_두_종류() {
        let none = BTreeMap::new();
        let a = reg(&[(Kind::Block, "x:a"), (Kind::Item, "x:a"), (Kind::Item, "x:b")]);
        let mut t = Table::default();
        let r = t.assign([(&a, &none)]);
        assert_eq!(r.errors.len(), 1);
        assert_eq!(Kind::of_num(t.map["x:a"]), Some(Kind::Block));
        assert!(t.map.contains_key("x:b"));
    }

    /// 옛 규칙 세계: 432·433 에 붙은 블록은 읽을 때 512·513 으로 옮기고 Moved 에 남긴다. 다시 읽어도 그대로(두 번 옮기지 않음)
    #[test]
    fn 옛_세계_번호_옮기기() {
        let mut r = Compound::new();
        r.set("rtm:rail", Tag::Int(432));
        r.set("rtm:sig", Tag::Int(433));
        r.set("rtm:ok", Tag::Int(600));
        r.set("rtm:item", Tag::Int(4096));
        let mut g = Compound::new();
        g.set(REGISTRY, Tag::Compound(r));
        let mut d = Compound::new();
        d.set(KEY, Tag::Compound(g));
        let t = Table::from_level(&d);
        assert_eq!(t.map["rtm:rail"], 512);
        assert_eq!(t.map["rtm:sig"], 513);
        assert_eq!(t.map["rtm:ok"], 600);
        assert_eq!(t.map["rtm:item"], 4096);
        assert_eq!(t.moved, BTreeMap::from([(432, 512), (433, 513)]));
        let mut d2 = d.clone();
        t.write_level(&mut d2);
        let t2 = Table::from_level(&d2);
        assert_eq!(t, t2, "Moved 왕복·다시 옮기지 않음");
        // 새 이름은 옮긴 번호 다음 빈 칸
        let mut t3 = t2.clone();
        t3.assign([(&reg(&[(Kind::Block, "rtm:new")]), &BTreeMap::new())]);
        assert_eq!(t3.map["rtm:new"], 514);
    }

    /// ---- content1165 ---- 1.16.5 로 열면 256..1024(클라 1.16 새 블록 자리)의 블록을 1024.. 로 옮기고, 옛 옮김(432 → 512)도 끝 번호로.
    /// 그 세계를 1.12.2 로 다시 열어도 옮김을 지키고 비운 번호(512)를 다시 주지 않는다. 1.16.5 에선 아이템 30000.. 도 안 준다
    #[test]
    fn 세계_1165_번호_옮기기() {
        let mut r = Compound::new();
        r.set("rtm:rail", Tag::Int(512));
        r.set("rtm:far", Tag::Int(1500));
        let mut m = Compound::new();
        m.set("432", Tag::Int(512));
        let mut g = Compound::new();
        g.set(REGISTRY, Tag::Compound(r));
        g.set(MOVED, Tag::Compound(m));
        let mut d = Compound::new();
        d.set(KEY, Tag::Compound(g));
        crate::ver::set_current(crate::ver::SrvVer::V1_16_5);
        let t = Table::from_level(&d);
        assert_eq!((t.map["rtm:rail"], t.map["rtm:far"]), (1024, 1500));
        assert_eq!(t.moved, BTreeMap::from([(432, 1024), (512, 1024)]));
        let mut t1 = t.clone();
        let mut hints = BTreeMap::new();
        hints.insert("big".to_string(), 30001u16);
        t1.assign([(&reg(&[(Kind::Item, "rtm:big"), (Kind::Block, "rtm:b2")]), &hints)]);
        assert_eq!((t1.map["rtm:big"], t1.map["rtm:b2"]), (4096, 1025), "1.16.5: 힌트 30001 무시, 블록은 1024 위");
        let mut d2 = d.clone();
        t.write_level(&mut d2);
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let t2 = Table::from_level(&d2);
        assert_eq!(t2, t, "1.12.2 로 다시 열어도 옮김 그대로");
        let mut t3 = t2.clone();
        t3.assign([(&reg(&[(Kind::Block, "rtm:new")]), &BTreeMap::new())]);
        assert_eq!(t3.map["rtm:new"], 513, "비운 512 는 다시 안 준다 (1.12 규칙은 512.. 를 쓰지만)");
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    }

    /// ---- content1165b ---- 1.16.5 로 열면 30000..(클라 1.16 새 아이템 자리)의 v5 아이템을 빈 아이템 번호로 옮기고 Moved 에 적는다.
    /// 1.12.2 로 다시 열어도 그 번호 그대로, 비운 30000 은 다시 안 준다. 블록·엔티티·4096.. 아이템은 그대로
    #[test]
    fn 세계_1165_아이템_30000_옮기기() {
        let mut r = Compound::new();
        r.set("a:gem", Tag::Int(4096));
        r.set("a:far", Tag::Int(30000));
        r.set("a:far2", Tag::Int(31999));
        r.set("a:ore", Tag::Int(1024));
        r.set("a:mob", Tag::Int(32000));
        let mut g = Compound::new();
        g.set(REGISTRY, Tag::Compound(r));
        let mut d = Compound::new();
        d.set(KEY, Tag::Compound(g));
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let t12 = Table::from_level(&d);
        assert!(t12.moved.is_empty(), "1.12.2 규칙에선 30000.. 도 아이템 번호 — 안 옮김");
        crate::ver::set_current(crate::ver::SrvVer::V1_16_5);
        let t = Table::from_level(&d);
        assert_eq!((t.map["a:gem"], t.map["a:far"], t.map["a:far2"], t.map["a:ore"], t.map["a:mob"]), (4096, 4097, 4098, 1024, 32000));
        assert_eq!(t.moved, BTreeMap::from([(30000, 4097), (31999, 4098)]));
        assert!(t.map.values().all(|&n| crate::v1165::v5map::is_item(n) || crate::v1165::v5map::is_block(n) || n >= 32000), "모두 1.16 와이어로 옮길 수 있는 번호");
        let mut d2 = d.clone();
        t.write_level(&mut d2);
        assert_eq!(Table::from_level(&d2), t, "같은 버전으로 다시 열면 그대로");
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let t2 = Table::from_level(&d2);
        assert_eq!(t2, t, "1.12.2 로 다시 열어도 옮김 그대로");
        let mut t3 = t2.clone();
        let mut hints = BTreeMap::new();
        hints.insert("new".to_string(), 30000u16);
        t3.assign([(&reg(&[(Kind::Item, "a:new")]), &hints)]);
        assert_eq!(t3.map["a:new"], 4099, "비운 30000 은 힌트로도 다시 안 준다");
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    }

    #[test]
    fn 빈_표는_안_쓴다() {
        let mut d = Compound::new();
        Table::default().write_level(&mut d);
        assert!(!d.has(KEY));
    }
}
