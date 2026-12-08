//! ---- ctab ---- 모드 크리에이티브 탭과 소환 알 (docs/lanes/mods-v5.md §16).
//!
//! 포지에서 모드가 아이템·블록·몹을 넣으면 크리에이티브 창에 그 모드 탭이 생기는 것과 같은 일을 isrv 가 한다:
//! - 세계를 열 때 클라에 보일 v5 모드(`side` 가 server 가 아닌 것)마다 등록 결과(블록 → 블록 아이템, 아이템, 엔티티 → 소환 알)를 모아
//!   탭을 만든다. 모드가 `mc_reg.creative_tab(json)` 을 냈으면 그 나누기대로, 안 냈으면 모드마다 탭 하나(이름 = 매니페스트 name,
//!   아이콘 = 첫 아이템, 순서 = 등록 순서).
//! - 접속 확인(Ready) 직후 `REGISTER gesshoku:content` 다음 `gesshoku:content` 0x02 TabDefs(mode 1 = 전부 바꿈)를 보낸다
//!   (형식은 docs/lanes/mods-v3-protocol.md §1 — 클라 src/content/tabs.rs 가 이미 읽고 ◀ ▶ 쪽으로 그린다).
//!   세계를 다시 열면(싱글에서 모드를 켜고 끈 뒤) 새 접속마다 새 표가 간다. 접속이 끊기면 클라가 스스로 비운다.
//! - 소환 알 = 정품 spawn_egg(383) + 손상값 = 이 세계 엔티티 번호(32000..32767). 정품 aax ItemMonsterPlacer 가 손상값을
//!   pm(EntityList) 번호로 읽는 것과 같은 자리 — 새 아이템 번호를 쓰지 않으니 등록 해시·번호표가 안 바뀐다. 쓰기는 `spawn_egg.rs`.

use super::{Kind, Manifest, Reg};
use std::collections::{HashMap, HashSet};

/// 모드 하나가 낼 수 있는 탭 나누기 수
pub const MAX_SPECS: usize = 16;
/// 탭 나누기 JSON 최대
pub const MAX_SPEC_JSON: usize = 16 << 10;
/// 클라 src/content/tabs.rs 한도와 같다
pub const MAX_TABS: usize = 64;
pub const MAX_TAB_ITEMS: usize = 2048;
/// 정품 spawn_egg (zy.bJ, aax)
pub const EGG_ITEM: i32 = 383;
pub const CH_CONTENT: &str = "gesshoku:content";
/// 한 메시지 바이트 (클라 content::MAX_MSG 32767 보다 작게)
const MSG_BUDGET: usize = 30_000;

/// `mc_reg.creative_tab` 하나
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabSpec {
    /// `[a-z0-9_./]{1,64}` — 실제 탭 id 는 `모드id:id`
    pub id: String,
    /// 탭 이름 (없으면 모드 이름)
    pub title: Option<String>,
    /// 아이콘 이름 (없으면 탭 첫 아이템)
    pub icon: Option<String>,
    /// 넣을 것 (등록 이름·`모드id:이름`·`minecraft:이름`, 엔티티 이름이면 그 소환 알). None = 이 모드의 나머지 전부
    pub items: Option<Vec<String>>,
    /// `items` 가 없을 때 빼 둘 이름 (기술 블록 등)
    pub hide: Vec<String>,
}

fn names(v: &serde_json::Value, k: &str) -> Result<Option<Vec<String>>, String> {
    match v.get(k) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Array(a)) => {
            if a.len() > MAX_TAB_ITEMS {
                return Err(format!("`{k}` 는 {MAX_TAB_ITEMS} 개까지"));
            }
            a.iter().map(|x| x.as_str().filter(|s| !s.is_empty() && s.len() <= 97).map(String::from).ok_or_else(|| format!("`{k}` 원소는 이름 문자열이어야 한다"))).collect::<Result<Vec<_>, _>>().map(Some)
        }
        Some(_) => Err(format!("`{k}` 는 이름 목록이어야 한다")),
    }
}

impl TabSpec {
    /// `{"id":"rails","title":"레일","icon":"large_rail_item","items":["marker", …],"hide":[…]}`
    pub fn parse(json: &[u8]) -> Result<TabSpec, String> {
        if json.len() > MAX_SPEC_JSON {
            return Err(format!("탭 정의가 {MAX_SPEC_JSON} 바이트를 넘는다"));
        }
        let v: serde_json::Value = serde_json::from_slice(json).map_err(|e| format!("탭 정의 JSON 오류: {e}"))?;
        if !v.is_object() {
            return Err("탭 정의는 JSON 객체여야 한다".into());
        }
        let id = v.get("id").and_then(|x| x.as_str()).ok_or("탭 정의에 `id` 가 없다")?;
        if !super::valid_name(id) {
            return Err(format!("탭 id `{id}` 가 [a-z0-9_./]{{1,64}} 가 아니다"));
        }
        let title = match v.get("title") {
            None | Some(serde_json::Value::Null) => None,
            Some(serde_json::Value::String(t)) if !t.trim().is_empty() && t.chars().count() <= 64 => Some(t.clone()),
            Some(_) => return Err("`title` 은 1..64 글자 문자열이어야 한다".into()),
        };
        let icon = match v.get("icon") {
            None | Some(serde_json::Value::Null) => None,
            Some(serde_json::Value::String(t)) if !t.is_empty() && t.len() <= 97 => Some(t.clone()),
            Some(_) => return Err("`icon` 은 이름 문자열이어야 한다".into()),
        };
        let items = names(&v, "items")?;
        let hide = names(&v, "hide")?.unwrap_or_default();
        Ok(TabSpec { id: id.to_string(), title, icon, items, hide })
    }
}

/// 보낼 탭 하나 (TabDef)
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: String,
    pub title: String,
    pub icon: (i32, u16),
    pub items: Vec<(i32, u16)>,
}

/// 등록 한 줄 → 크리에이티브 칸 (블록·아이템 = (번호, 0), 엔티티 = 소환 알 (383, 번호), 알 없는 엔티티 = None)
fn stack_of(kind: Kind, full: &str, num: u16, reg: &Reg) -> Option<(i32, u16)> {
    match kind {
        Kind::Block | Kind::Item => Some((num as i32, 0)),
        Kind::Entity => reg.ent(full).and_then(|d| d.egg).map(|_| (EGG_ITEM, num)),
    }
}

/// 탭 만들기. `mods` = 클라에 보일 모드 (매니페스트, 등록), `table` = 이 세계 번호표 (이름 → 번호), `vanilla` = `minecraft:이름` → (id, 0).
/// 돌려주는 것: (탭, 못 찾은 이름 경고)
pub fn build<'a>(mods: impl IntoIterator<Item = (&'a Manifest, &'a Reg)>, table: &HashMap<String, u16>, vanilla: &dyn Fn(&str) -> Option<(i32, u16)>) -> (Vec<Tab>, Vec<String>) {
    let mods: Vec<(&Manifest, &Reg)> = mods.into_iter().collect();
    // 모든 모드의 등록 이름 → 칸 (다른 모드 것도 탭에 넣을 수 있다 — 포지도 그렇다)
    let mut all: HashMap<&str, (i32, u16)> = HashMap::new();
    for (_, reg) in &mods {
        for (kind, full) in &reg.entries {
            if let Some(&n) = table.get(full) {
                if let Some(s) = stack_of(*kind, full, n, reg) {
                    all.insert(full.as_str(), s);
                }
            }
        }
    }
    let mut warn = Vec::new();
    let mut tabs = Vec::new();
    for (m, reg) in &mods {
        // 이 모드 것 (등록 순서)
        let own: Vec<(&str, (i32, u16))> = reg.entries.iter().filter_map(|(_, full)| all.get(full.as_str()).map(|s| (full.as_str(), *s))).collect();
        let resolve = |n: &str| -> Option<(i32, u16)> {
            let full = if n.contains(':') { n.to_string() } else { format!("{}:{n}", m.id) };
            if let Some(v) = full.strip_prefix("minecraft:") {
                return vanilla(v);
            }
            all.get(full.as_str()).copied()
        };
        let mut push = |id: String, title: String, icon: Option<(i32, u16)>, items: Vec<(i32, u16)>, warn: &mut Vec<String>| {
            if items.is_empty() {
                return;
            }
            if tabs.len() >= MAX_TABS {
                warn.push(format!("탭이 {MAX_TABS} 개를 넘어 `{id}` 를 버림"));
                return;
            }
            let mut items = items;
            if items.len() > MAX_TAB_ITEMS {
                warn.push(format!("탭 `{id}` 아이템이 {MAX_TAB_ITEMS} 개를 넘어 자름"));
                items.truncate(MAX_TAB_ITEMS);
            }
            tabs.push(Tab { id, title, icon: icon.unwrap_or(items[0]), items });
        };
        if reg.tabs.is_empty() {
            push(m.id.clone(), m.name.clone(), None, own.iter().map(|(_, s)| *s).collect(), &mut warn);
            continue;
        }
        // 나누기: 이름을 적은 탭이 먼저 가져가고, items 가 없는 탭은 남은 것 (hide 빼고)
        let mut used: HashSet<(i32, u16)> = HashSet::new();
        let mut lists: Vec<Option<Vec<(i32, u16)>>> = Vec::new();
        for t in &reg.tabs {
            lists.push(t.items.as_ref().map(|l| {
                let mut out = Vec::new();
                for n in l {
                    match resolve(n) {
                        Some(s) => {
                            used.insert(s);
                            out.push(s);
                        }
                        None => warn.push(format!("{}: 탭 `{}` 의 `{n}` 를 못 찾음", m.id, t.id)),
                    }
                }
                out
            }));
        }
        for (t, list) in reg.tabs.iter().zip(lists) {
            let items = match list {
                Some(l) => l,
                None => {
                    let hide: HashSet<(i32, u16)> = t.hide.iter().filter_map(|n| resolve(n)).collect();
                    own.iter().map(|(_, s)| *s).filter(|s| !used.contains(s) && !hide.contains(s)).collect()
                }
            };
            let icon = t.icon.as_deref().and_then(|n| {
                let r = resolve(n);
                if r.is_none() {
                    warn.push(format!("{}: 탭 `{}` 아이콘 `{n}` 를 못 찾음 — 첫 아이템", m.id, t.id));
                }
                r
            });
            push(format!("{}:{}", m.id, t.id), t.title.clone().unwrap_or_else(|| m.name.clone()), icon, items, &mut warn);
        }
    }
    (tabs, warn)
}

fn varint(o: &mut Vec<u8>, v: i32) {
    let mut v = v as u32;
    while v & !0x7F != 0 {
        o.push((v & 0x7F) as u8 | 0x80);
        v >>= 7;
    }
    o.push(v as u8);
}

fn string(o: &mut Vec<u8>, s: &str) {
    varint(o, s.len() as i32);
    o.extend_from_slice(s.as_bytes());
}

fn tab_bytes(t: &Tab) -> Vec<u8> {
    let mut o = Vec::new();
    string(&mut o, &t.id);
    string(&mut o, &t.title);
    varint(&mut o, t.icon.0);
    o.extend(t.icon.1.to_be_bytes());
    varint(&mut o, t.items.len() as i32);
    for &(id, d) in &t.items {
        varint(&mut o, id);
        o.extend(d.to_be_bytes());
    }
    o
}

/// `gesshoku:content` 0x02 TabDefs 메시지들 (첫 것 mode 1 = 전부 바꿈, 나머지 mode 0 = 더함). 탭이 없으면 빈 목록
pub fn encode(tabs: &[Tab]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut cur: Vec<Vec<u8>> = Vec::new();
    let mut size = 0;
    let flush = |cur: &mut Vec<Vec<u8>>, out: &mut Vec<Vec<u8>>| {
        let mut m = vec![0x02, if out.is_empty() { 1 } else { 0 }];
        varint(&mut m, cur.len() as i32);
        for b in cur.drain(..) {
            m.extend(b);
        }
        out.push(m);
    };
    for t in tabs {
        let b = tab_bytes(t);
        if !cur.is_empty() && size + b.len() > MSG_BUDGET {
            flush(&mut cur, &mut out);
            size = 0;
        }
        size += b.len();
        cur.push(b);
    }
    if !cur.is_empty() {
        flush(&mut cur, &mut out);
    }
    out
}

/// 세계를 열 때 (srv.rs open): 클라에 보일 모드로 메시지를 만든다
pub fn messages<'a>(mods: impl IntoIterator<Item = (&'a Manifest, &'a Reg)>, table: &HashMap<String, u16>) -> Vec<Vec<u8>> {
    let vanilla = |n: &str| crate::block::item_by_name(n).map(|r| (r.id as i32, 0u16));
    let (tabs, warn) = build(mods, table, &vanilla);
    for w in &warn {
        eprintln!("[isrv] v5 크리에이티브 탭: {w}");
    }
    if !tabs.is_empty() {
        eprintln!("[isrv] v5 크리에이티브 탭 {} 개: {}", tabs.len(), tabs.iter().map(|t| format!("{}({})", t.id, t.items.len())).collect::<Vec<_>>().join(", "));
    }
    encode(&tabs)
}

/// 이 플레이어에게 탭 표를 보낸다 (접속 확인 직후, srv.rs). 탭이 없으면 아무것도 안 보낸다
pub fn send(srv: &mut crate::server::Server, i: usize) {
    let Some(v) = srv.v5.as_ref() else { return };
    if v.tabs.is_empty() {
        return;
    }
    let mut outs = Vec::with_capacity(v.tabs.len() + 1);
    let mut reg = crate::proto::Out::id(0x3F);
    reg.string("REGISTER").bytes(CH_CONTENT.as_bytes());
    outs.push(reg);
    for m in &v.tabs {
        let mut o = crate::proto::Out::id(0x3F);
        o.string(CH_CONTENT).bytes(m);
        outs.push(o);
    }
    for o in outs {
        srv.players[i].conn.send(o);
    }
}

/// 모드 상태가 바뀌었을 때 (탭 표를 다시 만든 뒤) 확인 끝난 모든 플레이어에게 다시 보낸다
pub fn resend_all(srv: &mut crate::server::Server) {
    let ready: Vec<usize> = (0..srv.players.len()).filter(|&i| srv.players[i].v5.st == super::srv::St::Ready).collect();
    for i in ready {
        send(srv, i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(id: &str, entries: &[(Kind, &str)], tabs: &[&str]) -> (Manifest, Reg) {
        let mut r = Reg::default();
        for (k, n) in entries {
            match k {
                Kind::Entity => {
                    r.add_ent_def(id, format!(r#"{{"name":"{n}"}}"#).as_bytes()).unwrap();
                }
                _ => {
                    r.add(id, *k, n).unwrap();
                }
            }
        }
        for t in tabs {
            r.add_tab(t.as_bytes()).unwrap();
        }
        (Manifest { id: id.into(), name: format!("{id} 모드"), ..Default::default() }, r)
    }

    fn table(regs: &[&(Manifest, Reg)]) -> HashMap<String, u16> {
        let mut t = HashMap::new();
        let (mut b, mut it, mut e) = (256u16, 4096u16, 32000u16);
        for (_, r) in regs {
            for (k, n) in &r.entries {
                let c = match k {
                    Kind::Block => &mut b,
                    Kind::Item => &mut it,
                    Kind::Entity => &mut e,
                };
                t.insert(n.clone(), *c);
                *c += 1;
            }
        }
        t
    }

    fn van(n: &str) -> Option<(i32, u16)> {
        (n == "stick").then_some((280, 0))
    }

    #[test]
    fn 자동_탭은_모드마다_하나_등록_순서_알_포함() {
        let a = reg("rtm", &[(Kind::Block, "marker"), (Kind::Item, "large_rail_item"), (Kind::Entity, "car_223"), (Kind::Item, "crowbar")], &[]);
        let b = reg("other", &[(Kind::Item, "gem")], &[]);
        let t = table(&[&a, &b]);
        let (tabs, warn) = build([(&a.0, &a.1), (&b.0, &b.1)], &t, &van);
        assert!(warn.is_empty(), "{warn:?}");
        assert_eq!(tabs.len(), 2);
        assert_eq!(tabs[0].id, "rtm");
        assert_eq!(tabs[0].title, "rtm 모드");
        assert_eq!(tabs[0].items, vec![(256, 0), (4096, 0), (EGG_ITEM, 32000), (4097, 0)]);
        assert_eq!(tabs[0].icon, (256, 0), "아이콘 = 첫 아이템");
        assert_eq!(tabs[1].items, vec![(4098, 0)]);
    }

    #[test]
    fn 알_없는_엔티티와_빈_모드() {
        let mut a = reg("m", &[], &[]);
        a.1.add_ent_def("m", br#"{"name":"boss","egg":false}"#).unwrap();
        let t = table(&[&a]);
        let (tabs, _) = build([(&a.0, &a.1)], &t, &van);
        assert!(tabs.is_empty(), "알 없는 엔티티뿐이면 탭도 없다");
    }

    #[test]
    fn 나누기_탭_이름_아이콘_나머지_숨김() {
        let a = reg(
            "rtm",
            &[(Kind::Block, "marker"), (Kind::Block, "large_rail"), (Kind::Item, "large_rail_item"), (Kind::Entity, "car_223"), (Kind::Item, "crowbar")],
            &[r#"{"id":"rail","title":"레일","icon":"large_rail_item","items":["marker","large_rail_item","minecraft:stick","nope"]}"#, r#"{"id":"rest","hide":["large_rail"]}"#],
        );
        let t = table(&[&a]);
        let (tabs, warn) = build([(&a.0, &a.1)], &t, &van);
        assert_eq!(warn.len(), 1, "{warn:?}");
        assert!(warn[0].contains("nope"));
        assert_eq!(tabs.len(), 2);
        assert_eq!((tabs[0].id.as_str(), tabs[0].title.as_str(), tabs[0].icon), ("rtm:rail", "레일", (4096, 0)));
        assert_eq!(tabs[0].items, vec![(256, 0), (4096, 0), (280, 0)]);
        assert_eq!((tabs[1].id.as_str(), tabs[1].title.as_str()), ("rtm:rest", "rtm 모드"));
        assert_eq!(tabs[1].items, vec![(EGG_ITEM, 32000), (4097, 0)], "이미 쓴 것·숨긴 것 빼고 나머지");
        assert_eq!(tabs[1].icon, (EGG_ITEM, 32000));
    }

    #[test]
    fn 틀린_탭_정의() {
        assert!(TabSpec::parse(br#"{"title":"x"}"#).is_err());
        assert!(TabSpec::parse(br#"{"id":"A B"}"#).is_err());
        assert!(TabSpec::parse(br#"{"id":"a","items":"x"}"#).is_err());
        assert!(TabSpec::parse(br#"{"id":"a","title":""}"#).is_err());
        let mut r = Reg::default();
        r.add_tab(br#"{"id":"a"}"#).unwrap();
        assert!(r.add_tab(br#"{"id":"a"}"#).is_err(), "같은 id 두 번");
    }

    #[test]
    fn 탭은_등록_해시를_안_바꾼다() {
        let a = reg("m", &[(Kind::Item, "gem")], &[]);
        let b = reg("m", &[(Kind::Item, "gem")], &[r#"{"id":"x","title":"엑스"}"#]);
        assert_eq!(a.1.hash(), b.1.hash());
        // 알 색·보이는 이름도 해시 밖
        let mut c = Reg::default();
        c.add_ent_def("m", br#"{"name":"puff"}"#).unwrap();
        let mut d = Reg::default();
        d.add_ent_def("m", r##"{"name":"puff","egg":["#ff0000",255],"display":"퍼프"}"##.as_bytes()).unwrap();
        assert_eq!(c.hash(), d.hash());
        assert_eq!(d.ents[0].egg, Some([0xFF0000, 0xFF]));
        assert_eq!(d.ents[0].display, "퍼프");
        assert_eq!(c.ents[0].display, "m:puff");
        assert_eq!(c.ents[0].egg, Some(super::super::ent::default_egg("m:puff")));
        assert!(Reg::default().add_ent_def("m", br#"{"name":"p","egg":[1]}"#).is_err());
    }

    #[test]
    fn 메시지_형식은_클라_읽개와_같고_크면_나뉜다() {
        let tabs: Vec<Tab> = (0..5).map(|k| Tab { id: format!("m{k}"), title: "탭".into(), icon: (4096, 0), items: (0..2048).map(|i| (4096 + i, 0)).collect() }).collect();
        let msgs = encode(&tabs);
        assert!(msgs.len() >= 2, "2048 칸 탭 다섯은 한 메시지(30000)에 안 들어간다");
        assert!(msgs.iter().all(|m| m.len() < 32767));
        assert_eq!((msgs[0][0], msgs[0][1]), (0x02, 1), "첫 것 = 전부 바꿈");
        assert!(msgs[1..].iter().all(|m| m[1] == 0), "나머지 = 더함");
        // SDK 읽개 (클라 content/tabs.rs 와 같은 형식) 로 되읽기
        let mut got = Vec::new();
        for m in &msgs {
            match mc189_mod_sdk_read(m) {
                Some(v) => got.extend(v),
                None => panic!("읽기 실패"),
            }
        }
        assert_eq!(got.len(), 5);
        assert_eq!(got[2].1.len(), 2048);
        assert_eq!(got[0].1[5], (4101, 0));
        assert!(encode(&[]).is_empty());
    }

    /// 형식 대조용 작은 읽개 (docs/lanes/mods-v3-protocol.md §1 TabDef)
    fn mc189_mod_sdk_read(b: &[u8]) -> Option<Vec<(String, Vec<(i32, u16)>)>> {
        let mut p = 0usize;
        let u8_ = |p: &mut usize| -> Option<u8> {
            let v = *b.get(*p)?;
            *p += 1;
            Some(v)
        };
        let vi = |p: &mut usize| -> Option<i32> {
            let (mut v, mut s) = (0u32, 0);
            loop {
                let c = *b.get(*p)?;
                *p += 1;
                v |= ((c & 0x7F) as u32) << s;
                if c & 0x80 == 0 {
                    return Some(v as i32);
                }
                s += 7;
                if s > 28 {
                    return None;
                }
            }
        };
        if u8_(&mut p)? != 0x02 {
            return None;
        }
        u8_(&mut p)?;
        let n = vi(&mut p)?;
        let mut out = Vec::new();
        for _ in 0..n {
            let mut st = || -> Option<String> {
                let l = vi(&mut p)? as usize;
                let s = String::from_utf8(b.get(p..p + l)?.to_vec()).ok()?;
                p += l;
                Some(s)
            };
            let id = st()?;
            let _title = st()?;
            vi(&mut p)?;
            p += 2;
            let m = vi(&mut p)?;
            let mut items = Vec::new();
            for _ in 0..m {
                let i = vi(&mut p)?;
                let d = u16::from_be_bytes([*b.get(p)?, *b.get(p + 1)?]);
                p += 2;
                items.push((i, d));
            }
            out.push((id, items));
        }
        (p == b.len()).then_some(out)
    }
}
