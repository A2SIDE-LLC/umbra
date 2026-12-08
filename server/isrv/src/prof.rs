//! 구간 계측 — 정품 `nt`(Profiler) 1:1 과, ISRV_PROFILE 진단용 평평한 계수.
//!
//! - [`Profiler`] 는 정품 `nt` 를 그대로 옮긴 트리 계측기다. `/debug start`(정품 x.CommandDebug)가
//!   켜고 `/debug stop` 이 `debug/profile-results-*.txt` 로 덤프한다 (`Profiler::data` → x.b(int,String)).
//! - [`Prof`] 는 서버가 들고 다니는 것: `ISRV_PROFILE=1` 이면 예전처럼 이름별 합계를 찍고
//!   (`docs/lanes/rs-mt.md`), 트리 계측기가 켜져 있으면 `Mark::done` 이 그 구간을 트리에도 넣는다.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

// ───────── 정품 nt (Profiler) ─────────

/// 정품 `nt.a` — 덤프 한 줄 (이름, 부모 대비 %, root 대비 %)
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: String,
    pub pct_parent: f64,
    pub pct_root: f64,
}

/// 정품 `nt` (Profiler) 1:1. 구간 이름은 점으로 이어 붙인 경로(`root.levels.world.tick`)로 센다.
pub struct Profiler {
    /// 정품 `nt.a` — 계측 중인가
    pub a: bool,
    /// 정품 `nt.c` — 지금 열려 있는 구간 경로들 (스택)
    sections: Vec<String>,
    /// 정품 `nt.d` — 각 구간의 시작 시각 (nano)
    starts: Vec<u64>,
    /// 정품 `nt.e` — 지금 경로
    path: String,
    /// 정품 `nt.f` — 경로 → 누적 nano
    times: HashMap<String, u64>,
}

impl Default for Profiler {
    fn default() -> Self {
        Self::new()
    }
}

fn nanos() -> u64 {
    // 정품 System.nanoTime() 자리. 값 자체는 의미 없고 차이만 쓴다
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

impl Profiler {
    pub fn new() -> Profiler {
        Profiler { a: false, sections: Vec::new(), starts: Vec::new(), path: String::new(), times: HashMap::new() }
    }

    /// 정품 `nt.a()` — 비우기 (`/debug start` 가 다음 틱에 부른다)
    pub fn clear(&mut self) {
        self.times.clear();
        self.path.clear();
        self.sections.clear();
        self.starts.clear();
    }

    /// 정품 `nt.a(String)` startSection
    pub fn start_section(&mut self, name: &str) {
        if !self.a {
            return;
        }
        if !self.path.is_empty() {
            self.path.push('.');
        }
        self.path.push_str(name);
        self.sections.push(self.path.clone());
        self.starts.push(nanos());
    }

    /// 정품 `nt.b()` endSection
    pub fn end_section(&mut self) {
        if !self.a {
            return;
        }
        let Some(start) = self.starts.pop() else { return };
        self.sections.pop();
        let k = nanos().saturating_sub(start);
        *self.times.entry(self.path.clone()).or_insert(0) += k;
        self.path = self.sections.last().cloned().unwrap_or_default();
    }

    /// 정품 `nt.c(String)` endStartSection — 지금 구간을 닫고 같은 부모 아래 다음 구간을 연다
    pub fn end_start_section(&mut self, name: &str) {
        self.end_section();
        self.start_section(name);
    }

    /// 정품 `nt.c()` getCurrentSectionName
    pub fn current(&self) -> &str {
        self.sections.last().map(|s| s.as_str()).unwrap_or("[UNKNOWN]")
    }

    /// 계측기가 재지 않은 시간을 이름 하나로 넣는다 (`Mark::done` 이 쓰는 길).
    /// 지금 열린 구간이 `…tick` 이고 이름이 `tick.mob` 이면 `…tick.mob` 으로 접어 넣는다
    /// (정품에는 없는 길이지만, 이름이 겹쳐 `tick.tick.mob` 처럼 보이지 않게).
    pub fn add_leaf(&mut self, name: &str, d: Duration) {
        if !self.a {
            return;
        }
        let short = match self.sections.last() {
            Some(cur) => {
                let last = cur.rsplit('.').next().unwrap_or("");
                name.strip_prefix(last).and_then(|r| r.strip_prefix('.')).unwrap_or(name)
            }
            None => name,
        };
        let path = if self.path.is_empty() { short.to_string() } else { format!("{}.{}", self.path, short) };
        *self.times.entry(path).or_insert(0) += d.as_nanos() as u64;
    }

    /// 정품 `nt.b(String)` getProfilingData — 그 구간의 바로 아래 자식들.
    /// 첫 줄은 자기 자신(100%, root 대비), 나머지는 부모 대비 % 큰 순, 이름 순. 합이 부모보다 작으면
    /// "unspecified" 를 넣는다. 부를 때마다 모든 누적값에 999/1000 을 곱한다 (정품 그대로).
    pub fn data(&mut self, section: &str) -> Option<Vec<Row>> {
        if !self.a {
            return None;
        }
        let root = *self.times.get("root").unwrap_or(&0) as f64;
        let own = self.times.get(section).map(|v| *v as f64).unwrap_or(-1.0);
        let prefix = if section.is_empty() { String::new() } else { format!("{section}.") };
        // 바로 아래 자식인가: 접두사로 시작하고 그 뒤에 점이 더 없어야 한다
        let is_child = |k: &str| k.len() > prefix.len() && k.starts_with(&prefix) && !k[prefix.len()..].contains('.');
        let mut sum = 0u64;
        for (k, v) in &self.times {
            if is_child(k) {
                sum += *v;
            }
        }
        let before = sum as f64;
        let k = (sum as f64).max(own);
        let root = root.max(k);
        let mut list = Vec::new();
        for (name, v) in &self.times {
            if is_child(name) {
                let l = *v as f64;
                list.push(Row { name: name[prefix.len()..].to_string(), pct_parent: l * 100.0 / k, pct_root: l * 100.0 / root });
            }
        }
        // 정품: 모든 누적값을 999/1000 으로 줄인다 (덤프를 여러 번 하면 조금씩 줄어든다)
        for v in self.times.values_mut() {
            *v = *v * 999 / 1000;
        }
        if k > before {
            list.push(Row { name: "unspecified".into(), pct_parent: (k - before) * 100.0 / k, pct_root: (k - before) * 100.0 / root });
        }
        // 정품 nt.a.compareTo: 부모 대비 % 내림차순, 같으면 이름 오름차순
        list.sort_by(|x, y| y.pct_parent.total_cmp(&x.pct_parent).then_with(|| x.name.cmp(&y.name)));
        list.insert(0, Row { name: section.to_string(), pct_parent: 100.0, pct_root: k * 100.0 / root });
        Some(list)
    }

    /// 계측 중인 구간 이름들 (시험·보고용)
    pub fn section_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.times.keys().cloned().collect();
        v.sort();
        v
    }
}

// ───────── 서버가 들고 다니는 계측기 ─────────

pub struct Prof {
    /// `ISRV_PROFILE=1` — 예전 평평한 계수 (docs/lanes/rs-mt.md)
    pub on: bool,
    us: BTreeMap<&'static str, u64>,
    n: BTreeMap<&'static str, u64>,
    /// 정품 nt — `/debug start`~`stop`
    pub tree: Profiler,
}

impl Default for Prof {
    fn default() -> Self {
        Self::new()
    }
}

impl Prof {
    pub fn new() -> Prof {
        Prof { on: std::env::var_os("ISRV_PROFILE").is_some(), us: BTreeMap::new(), n: BTreeMap::new(), tree: Profiler::new() }
    }

    #[inline]
    pub fn add(&mut self, k: &'static str, d: Duration) {
        if self.on {
            *self.us.entry(k).or_insert(0) += d.as_micros() as u64;
            *self.n.entry(k).or_insert(0) += 1;
        }
        self.tree.add_leaf(k, d);
    }

    /// 정품 `nt.a(String)` — `/debug` 트리용
    #[inline]
    pub fn start(&mut self, name: &str) {
        self.tree.start_section(name);
    }
    #[inline]
    pub fn end(&mut self) {
        self.tree.end_section();
    }
    #[inline]
    pub fn end_start(&mut self, name: &str) {
        self.tree.end_start_section(name);
    }

    /// 지금까지 모은 것을 (이름, 합계 us, 횟수) 로 꺼내고 비운다
    pub fn take(&mut self) -> Vec<(&'static str, u64, u64)> {
        let us = std::mem::take(&mut self.us);
        let n = std::mem::take(&mut self.n);
        us.into_iter().map(|(k, v)| (k, v, n.get(k).copied().unwrap_or(0))).collect()
    }

    /// 표로 찍는다 (이름 사전순)
    pub fn report(&mut self, title: &str) {
        if !self.on {
            return;
        }
        let rows = self.take();
        if rows.is_empty() {
            return;
        }
        eprintln!("[prof] ── {title} ──");
        for (k, us, n) in rows {
            eprintln!("[prof] {k:<28} {:>10.1} ms  ({n}회, 회당 {:.3} ms)", us as f64 / 1000.0, if n > 0 { us as f64 / 1000.0 / n as f64 } else { 0.0 });
        }
    }
}

/// `let t = Instant::now(); …; p.add(k, t.elapsed())` 를 짧게 쓰는 도우미
pub struct Mark(Instant);

impl Mark {
    #[inline]
    pub fn new() -> Mark {
        Mark(Instant::now())
    }
    #[inline]
    pub fn done(self, p: &mut Prof, k: &'static str) {
        p.add(k, self.0.elapsed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 정품 nt 의 트리 모양·%·unspecified·정렬을 그대로 옮겼는가
    #[test]
    fn profiler_tree_percentages() {
        let mut p = Profiler::new();
        p.a = true;
        p.start_section("root");
        p.start_section("levels");
        p.start_section("world");
        p.start_section("tick");
        // tick 에 10ms 를 인위적으로 넣는다 (실제 시간 대신)
        p.starts.pop();
        p.sections.pop();
        p.path = "root.levels.world.tick".into();
        p.times.insert("root.levels.world.tick".into(), 10_000_000);
        p.sections.push("root.levels.world".into());
        p.path = "root.levels.world".into();
        p.times.insert("root.levels.world".into(), 12_000_000);
        p.sections.pop();
        p.sections.push("root.levels".into());
        p.path = "root.levels".into();
        p.times.insert("root.levels".into(), 12_000_000);
        p.sections.pop();
        p.path = "root".into();
        p.times.insert("root".into(), 20_000_000);
        let rows = p.data("root").unwrap();
        // [0] 은 자기 자신
        assert_eq!(rows[0].name, "root");
        assert_eq!((rows[0].pct_parent, rows[0].pct_root), (100.0, 100.0));
        // levels 60% (12/20), unspecified 40%
        assert_eq!(rows[1].name, "levels");
        assert!((rows[1].pct_parent - 60.0).abs() < 1e-9, "{:?}", rows[1]);
        assert_eq!(rows[2].name, "unspecified");
        assert!((rows[2].pct_parent - 40.0).abs() < 1e-9);
        // world 안: tick 10/12
        let rows = p.data("root.levels.world").unwrap();
        assert_eq!(rows[0].name, "root.levels.world");
        assert_eq!(rows[1].name, "tick");
        assert!((rows[1].pct_parent - 100.0 * 10.0 / 12.0).abs() < 1e-6, "{:?}", rows[1]);
    }

    #[test]
    fn profiler_ignores_when_off_and_clears() {
        let mut p = Profiler::new();
        p.start_section("root");
        p.end_section();
        assert!(p.data("root").is_none(), "꺼져 있으면 null (정품)");
        p.a = true;
        p.start_section("root");
        p.start_section("x");
        p.end_section();
        p.end_section();
        assert!(p.times.contains_key("root.x"));
        assert_eq!(p.current(), "[UNKNOWN]");
        p.clear();
        assert!(p.times.is_empty() && p.sections.is_empty() && p.path.is_empty());
    }

    /// add_leaf 는 지금 구간 이름과 겹치는 접두사를 접는다 (tick.tick.mob 방지)
    #[test]
    fn leaf_names_fold_into_open_section() {
        let mut p = Profiler::new();
        p.a = true;
        p.start_section("root");
        p.start_section("tick");
        p.add_leaf("tick.mob", Duration::from_millis(3));
        p.add_leaf("gen.pump", Duration::from_millis(1));
        p.end_section();
        p.end_section();
        assert!(p.times.contains_key("root.tick.mob"), "{:?}", p.section_names());
        assert!(p.times.contains_key("root.tick.gen.pump"), "{:?}", p.section_names());
    }
}
