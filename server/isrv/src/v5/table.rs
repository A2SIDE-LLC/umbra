//! 세계 번호표 — `level.dat` Data 의 `Gesshoku: { Registry: { "모드id:이름": 번호(int) … } }` (mods-v5.md §2).
//!
//! - 블록 번호 256..4095(정품 아이템 id 256..=453·여유 454..=511·2256..=2267 은 건너뜀 — 블록 아이템 id = 블록 번호, 새 세계는 512 부터),
//!   아이템 4096..31999 — 범위가 겹치지 않아 이름→번호 한 표로 종류까지 안다.
//! - 옛 세계 옮기기: 예전 규칙(1.8.9 정품까지만 건너뜀)으로 432..=511 에 붙은 블록은 읽을 때 새 번호로 옮기고
//!   `Gesshoku: { Moved: { "옛번호": 새번호 } }` 에 적는다. 청크는 읽을 때마다 이 표로 바꾼다(chunk.rs) — 옛 번호는 다시는 블록 번호가
//!   되지 않으므로 두 번 바꿔도 같다. 아이템 스택·피스톤·떨어지는 블록은 이름으로 저장돼 옮길 것이 없다.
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
    /// 옛 블록 번호 → 새 블록 번호 (옛 규칙으로 1.12 정품 아이템 번호에 붙었던 것). 청크를 읽을 때 바꾼다
    pub moved: BTreeMap<u16, u16>,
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
                if Kind::of_num(a) == Some(Kind::Block) && !super::block::block_num_ok(a) && super::block::block_num_ok(b) {
                    t.moved.insert(a, b);
                }
            }
        }
        t.relocate();
        t
    }

    /// 지금 규칙으로 블록 번호가 될 수 없는 번호(옛 규칙 432..=511 등)에 있는 블록을 가장 작은 빈 번호로 옮긴다. 옮긴 수
    pub fn relocate(&mut self) -> usize {
        let mut used: BTreeSet<u16> = self.map.values().copied().collect();
        let bad: Vec<(String, u16)> = self.map.iter().filter(|(_, &n)| Kind::of_num(n) == Some(Kind::Block) && !super::block::block_num_ok(n)).map(|(k, &n)| (k.clone(), n)).collect();
        let (lo, hi) = Kind::Block.range();
        for (name, old) in &bad {
            let Some(new) = (lo..=hi).find(|n| !used.contains(n) && super::block::block_num_ok(*n)) else {
                eprintln!("[v5] 블록 번호가 모자라 `{name}`({old}) 를 옮기지 못한다");
                continue;
            };
            used.insert(new);
            self.map.insert(name.clone(), new);
            self.moved.insert(*old, new);
            eprintln!("[v5] 옛 블록 번호 옮김: `{name}` {old} → {new} (1.12 정품 아이템 번호와 겹침)");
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
    /// 표에 있는데 종류가 다르게 다시 등록되면 Err (블록이 아이템으로 바뀜 — 데이터가 깨진다)
    pub fn assign<'a>(&mut self, regs: impl IntoIterator<Item = (&'a Reg, &'a BTreeMap<String, u16>)>) -> Result<Vec<String>, String> {
        let mut fresh = Vec::new();
        let used: BTreeSet<u16> = self.map.values().copied().collect();
        let mut used = used;
        for (reg, hints) in regs {
            for (kind, name) in &reg.entries {
                if let Some(&n) = self.map.get(name) {
                    if Kind::of_num(n) != Some(*kind) {
                        return Err(format!("`{name}` 가 이 세계에서는 {:?} 였는데 {kind:?} 로 등록됐다", Kind::of_num(n)));
                    }
                    continue;
                }
                let (lo, hi) = kind.range();
                let local = name.split_once(':').map(|(_, l)| l).unwrap_or(name);
                // 블록 번호는 블록 아이템 id 와 같아서 정품 아이템 id 를 건너뛴다 (2단계, block::block_num_ok)
                let ok = |n: &u16| (lo..=hi).contains(n) && !used.contains(n) && (*kind != Kind::Block || super::block::block_num_ok(*n));
                let hint = hints.get(local).copied().filter(ok);
                let n = match hint {
                    Some(h) => h,
                    None => (lo..=hi).find(ok).ok_or_else(|| format!("{kind:?} 번호가 모자란다 ({lo}..{hi})"))?,
                };
                used.insert(n);
                self.map.insert(name.clone(), n);
                fresh.push(name.clone());
            }
        }
        Ok(fresh)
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
        t.assign([(&a, &none), (&b, &none)]).unwrap();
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
        t3.assign([(&b2, &none)]).unwrap();
        assert_eq!(t3.map["a:ore"], 512);
        assert_eq!(t3.map["b:y"], 514);
        assert_eq!(t3.missing([&b2]), vec!["a:gem".to_string(), "a:ore".to_string()]);
        // 다시 넣으면 같은 번호
        let mut t4 = t3.clone();
        t4.assign([(&a, &none), (&b2, &none)]).unwrap();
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
        t0.assign([(&reg(&[(Kind::Block, "a:ore")]), &h2)]).unwrap();
        assert_eq!(t0.map["a:ore"], 512);
        // 1.12 정품 아이템 번호(440 물약 화살) 힌트도 무시
        let mut h3 = BTreeMap::new();
        h3.insert("ore".to_string(), 440u16);
        let mut t00 = Table::default();
        t00.assign([(&reg(&[(Kind::Block, "a:ore")]), &h3)]).unwrap();
        assert_eq!(t00.map["a:ore"], 512);
        let a = reg(&[(Kind::Block, "a:ore")]);
        let mut t = Table::default();
        t.assign([(&a, &h)]).unwrap();
        assert_eq!(t.map["a:ore"], 600);
        let none = BTreeMap::new();
        let bad = reg(&[(Kind::Item, "a:ore")]);
        assert!(t.assign([(&bad, &none)]).is_err());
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
        t3.assign([(&reg(&[(Kind::Block, "rtm:new")]), &BTreeMap::new())]).unwrap();
        assert_eq!(t3.map["rtm:new"], 514);
    }

    #[test]
    fn 빈_표는_안_쓴다() {
        let mut d = Compound::new();
        Table::default().write_level(&mut d);
        assert!(!d.has(KEY));
    }
}
