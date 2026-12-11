//! ---- isdpack ---- 데이터팩 발전 과제 (서버 쪽만) — 정품 1.16.5 vv ServerAdvancementManager (`advancements/**.json`, 위 팩 것 하나) ·
//! y Advancement.Builder (parent · display · criteria · requirements(없으면 조건마다 한 무리) · rewards) · AdvancementRewards (experience · function · loot) ·
//! PlayerAdvancements (award: 처음 다 하면 보상 + announce_to_chat 이면 chat.type.advancement.<frame> 알림 · `<세계>/advancements/<uuid>.json` 저장 꼴).
//!
//! 트리거: minecraft:tick (매 틱) · minecraft:location (20 틱마다, location.position x/y/z · dimension 만) ·
//! minecraft:inventory_changed (매 틱 인벤토리를 봄 — 정품은 칸이 바뀔 때. items 의 item·tag·count 등 pred::item_ok) · minecraft:impossible (명령으로만 — /advancement 는 iscmd 몫, 다음).
//! 그 밖 트리거(player_killed_entity·placed_block·consume_item …)는 isrv 1.12 발전 과제가 부르는 자리(v1122::advance::trigger)에서
//! 같은 이름이면 1.12 조건 판정기를 그대로 빌려 쓴다 — 1.16 조건 꼴이 1.12 와 다른 칸(이름이 바뀐 엔티티·평탄화 블록 이름)은 미확인.
//! ---- s1165b ---- 1.16 클라 발전 과제 화면 rt ClientboundUpdateAdvancementsPacket(0x57) — 아래 「화면 패킷」. 정품 기본 발전 과제는
//! 내장 vanilla 팩이 이 PC 의 정품 jar 에서 읽는다 (res.rs vanilla_jar). 읽는 차례는 정품 z AdvancementList.a(Map) 를 그대로 흉내 —
//! 자바 HashMap 반복 차례(ResourceLocation.hashCode, 표 크기는 recipes/ 까지 센 수)로 여러 번 돌며 부모가 있는 것부터 짓는다.
//! 이 차례가 자식 차례 → ak TreeNodePosition 자리(x, y) 를 정한다.

use super::res::Manager;
use crate::server::Server;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

pub struct Adv {
    pub id: String,
    pub parent: Option<String>,
    pub display: Option<Value>,
    /// (조건 이름, 트리거, conditions)
    pub criteria: Vec<(String, String, Value)>,
    pub req: Vec<Vec<String>>,
    pub xp: i32,
    pub function: Option<String>,
    pub loot: Vec<String>,
    /// ---- sp1165b ---- AdvancementRewards.recipes (1.16.5 조합법 책 — v1165::rbook::award)
    pub recipes: Vec<String>,
}

#[derive(Default)]
pub struct Book {
    pub list: Vec<Adv>,
    /// uuid → 발전 과제 → 조건 → 날짜 글
    pub prog: HashMap<u128, BTreeMap<String, BTreeMap<String, String>>>,
    /// ---- s1165b ---- list 번호의 부모·자식 (자식 차례 = 정품 짓는 차례)
    pub parent: Vec<Option<usize>>,
    pub children: Vec<Vec<usize>>,
    /// ak TreeNodePosition 결과 (표시 있는 것만, 뿌리에 표시가 있는 나무만)
    pub pos: Vec<(f32, f32)>,
    /// ---- s1165b ---- 1.16 화면 패킷 상태 (uuid → 연결)
    pub net: HashMap<u128, Net>,
    /// ---- s1165b ---- 마지막으로 inventory_changed 를 본 인벤토리 지문
    pub inv_sig: HashMap<u128, u64>,
}

/// ---- s1165b ---- vt PlayerAdvancements 의 보이는 것·바뀐 것 (연결마다 — eid 가 바뀌면 새 연결 = 첫 패킷)
#[derive(Default)]
pub struct Net {
    pub eid: i32,
    pub visible: std::collections::BTreeSet<usize>,
    pub changed: std::collections::BTreeSet<usize>,
}

fn parse(id: &str, j: &Value) -> Result<Adv, String> {
    let o = j.as_object().ok_or("Expected advancement to be a JsonObject")?;
    let parent = match o.get("parent") {
        Some(Value::String(p)) => Some(super::tags::res(p)?),
        None => None,
        _ => return Err("Expected parent to be a string".into()),
    };
    let crit = o.get("criteria").and_then(|c| c.as_object()).ok_or("Missing criteria, expected to find a JsonObject")?;
    if crit.is_empty() {
        return Err("Advancement criteria cannot be empty".into());
    }
    let mut criteria = Vec::new();
    for (name, c) in crit {
        let t = c.get("trigger").and_then(|x| x.as_str()).ok_or("Missing trigger, expected to find a string")?;
        criteria.push((name.clone(), super::tags::res(t)?, c.get("conditions").cloned().unwrap_or(json!({}))));
    }
    let req: Vec<Vec<String>> = match o.get("requirements").and_then(|r| r.as_array()) {
        Some(a) if !a.is_empty() => a.iter().map(|g| g.as_array().map(|x| x.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default()).collect(),
        // ac.a AND: 조건마다 한 무리
        _ => criteria.iter().map(|c| vec![c.0.clone()]).collect(),
    };
    for g in &req {
        if g.is_empty() {
            return Err("Requirement entry cannot be empty".into());
        }
        for n in g {
            if !criteria.iter().any(|c| c.0 == *n) {
                return Err(format!("Unknown required criterion '{n}'"));
            }
        }
    }
    for c in &criteria {
        if !req.iter().any(|g| g.contains(&c.0)) {
            return Err(format!("Advancement completion requirements did not exist for criteria {}", c.0));
        }
    }
    let rw = o.get("rewards");
    let xp = rw.and_then(|r| r.get("experience")).and_then(|x| x.as_i64()).unwrap_or(0) as i32;
    let function = rw.and_then(|r| r.get("function")).and_then(|x| x.as_str()).and_then(|f| super::tags::res(f).ok());
    let loot = rw.and_then(|r| r.get("loot")).and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|s| s.as_str()).filter_map(|s| super::tags::res(s).ok()).collect()).unwrap_or_default();
    let recipes = rw.and_then(|r| r.get("recipes")).and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|s| s.as_str()).filter_map(|s| super::tags::res(s).ok()).collect()).unwrap_or_default();
    Ok(Adv { id: id.into(), parent, display: o.get("display").cloned(), criteria, req, xp, function, loot, recipes })
}

/// vv.a(Map): 읽기 — 부모가 없는 것은 정품 Advancement.Builder 의 "Couldn't load advancements" 처럼 버린다
pub fn load(mgr: &Manager) -> Book {
    let mut raw = Vec::new();
    for (ns, path) in mgr.list("advancements", ".json") {
        let id = format!("{ns}:{}", &path["advancements/".len()..path.len() - 5]);
        let Some((_, b)) = mgr.top(&ns, &path) else { continue };
        match serde_json::from_slice::<Value>(&b).map_err(|e| e.to_string()).and_then(|j| parse(&id, &j)) {
            Ok(a) => raw.push(a),
            Err(e) => eprintln!("[isrv] Parsing error loading custom advancement {id}: {e}"),
        }
    }
    // z AdvancementList.a(Map): 부모가 다 있을 때까지 되풀이, 끝내 없는 것은 "Couldn't load advancements".
    // ---- s1165b ---- 돌 때마다 자바 HashMap 반복 차례로 (자식 차례가 정품과 같게)
    let extra = if mgr.packs.iter().any(|(id, _)| *id == "vanilla") { super::res::vanilla_adv_total().saturating_sub(raw.len()) } else { 0 };
    let order = java_hash_order(&raw.iter().map(|a| a.id.clone()).collect::<Vec<_>>(), raw.len() + extra);
    let mut slots: Vec<Option<Adv>> = raw.into_iter().map(Some).collect();
    let mut done: Vec<Adv> = Vec::new();
    loop {
        let mut progress = false;
        for &k in &order {
            let ok = slots[k].as_ref().is_some_and(|a| a.parent.as_ref().is_none_or(|p| done.iter().any(|d| d.id == *p)));
            if ok {
                done.push(slots[k].take().unwrap());
                progress = true;
            }
        }
        if !progress || slots.iter().all(|x| x.is_none()) {
            break;
        }
    }
    let raw: Vec<Adv> = slots.into_iter().flatten().collect();
    for a in &raw {
        eprintln!("[isrv] Couldn't load advancement {} (parent {} 없음)", a.id, a.parent.clone().unwrap_or_default());
    }
    // ---- s1165b ---- 트리거마다 한 줄로 (정품 기본 발전 과제 + 조합법 열쇠는 ~1000 개라 하나씩 찍으면 시끄럽다)
    let mut borrowed: BTreeMap<&str, usize> = BTreeMap::new();
    for a in &done {
        for c in &a.criteria {
            if !matches!(c.1.as_str(), "minecraft:tick" | "minecraft:location" | "minecraft:inventory_changed" | "minecraft:impossible") {
                *borrowed.entry(c.1.as_str()).or_default() += 1;
            }
        }
    }
    for (t, n) in &borrowed {
        eprintln!("[isrv] 발전 과제 트리거 {t} ×{n} 는 1.12 판정기를 빌림 (미확인)");
    }
    let parent: Vec<Option<usize>> = done.iter().map(|a| a.parent.as_ref().and_then(|p| done.iter().position(|d| d.id == *p))).collect();
    let mut children = vec![Vec::new(); done.len()];
    for (i, p) in parent.iter().enumerate() {
        if let Some(p) = p {
            children[*p].push(i);
        }
    }
    let mut pos = vec![(0.0f32, 0.0f32); done.len()];
    for r in 0..done.len() {
        if parent[r].is_none() && done[r].display.is_some() {
            tree_pos(&done, &children, r, &mut pos);
        }
    }
    Book { list: done, prog: HashMap::new(), parent, children, pos, net: HashMap::new(), inv_sig: HashMap::new() }
}

/// ---- s1165b ---- 자바 String.hashCode (UTF-16 단위)
fn java_str_hash(s: &str) -> i32 {
    s.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32))
}

/// ---- s1165b ---- 정품 HashMap<ResourceLocation, …> 반복 차례: 표 크기 = 16 에서 0.75 넘으면 두 배, 칸 = (h ^ h>>>16) & (크기 − 1),
/// 같은 칸은 넣은 차례 (넣는 차례 = 정렬된 listResources). ResourceLocation.hashCode = 31·ns.hashCode + path.hashCode
pub fn java_hash_order(ids: &[String], total: usize) -> Vec<usize> {
    let mut cap = 16usize;
    while total as f64 > cap as f64 * 0.75 {
        cap *= 2;
    }
    let mut v: Vec<(usize, usize)> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let (ns, p) = id.split_once(':').unwrap_or(("minecraft", id));
            let h = 31i32.wrapping_mul(java_str_hash(ns)).wrapping_add(java_str_hash(p));
            let sp = (h ^ ((h as u32) >> 16) as i32) as u32 as usize;
            (sp & (cap - 1), i)
        })
        .collect();
    v.sort();
    v.into_iter().map(|(_, i)| i).collect()
}

/// ---- s1165b ---- ak TreeNodePosition (Walker/Buchheim 나무 그리기) — 정품 ak.a(y) run 을 그대로
struct Tn {
    adv: usize,
    parent: Option<usize>,
    prev: Option<usize>,
    index: i32,
    children: Vec<usize>,
    ancestor: usize,
    thread: Option<usize>,
    x: i32,
    y: f32,
    modv: f32,
    change: f32,
    shift: f32,
}

fn tree_pos(list: &[Adv], kids: &[Vec<usize>], root: usize, out: &mut [(f32, f32)]) {
    let mut t: Vec<Tn> = Vec::new();
    fn new_node(t: &mut Vec<Tn>, list: &[Adv], kids: &[Vec<usize>], adv: usize, parent: Option<usize>, prev: Option<usize>, index: i32, x: i32) -> usize {
        let me = t.len();
        t.push(Tn { adv, parent, prev, index, children: Vec::new(), ancestor: me, thread: None, x, y: -1.0, modv: 0.0, change: 0.0, shift: 0.0 });
        let mut p: Option<usize> = None;
        for &c in &kids[adv] {
            p = add_child(t, list, kids, me, c, p);
        }
        me
    }
    fn add_child(t: &mut Vec<Tn>, list: &[Adv], kids: &[Vec<usize>], me: usize, adv: usize, mut prev: Option<usize>) -> Option<usize> {
        if list[adv].display.is_some() {
            let (n, x) = (t[me].children.len() as i32 + 1, t[me].x + 1);
            let c = new_node(t, list, kids, adv, Some(me), prev, n, x);
            t[me].children.push(c);
            prev = Some(c);
        } else {
            for &c in &kids[adv] {
                prev = add_child(t, list, kids, me, c, prev);
            }
        }
        prev
    }
    fn prev_or_thread(t: &[Tn], n: usize) -> Option<usize> {
        t[n].thread.or_else(|| t[n].children.first().copied())
    }
    fn next_or_thread(t: &[Tn], n: usize) -> Option<usize> {
        t[n].thread.or_else(|| t[n].children.last().copied())
    }
    fn move_subtree(t: &mut [Tn], me: usize, wp: usize, shift: f32) {
        let sub = (t[wp].index - t[me].index) as f32;
        if sub != 0.0 {
            t[wp].change -= shift / sub;
            t[me].change += shift / sub;
        }
        t[wp].shift += shift;
        t[wp].y += shift;
        t[wp].modv += shift;
    }
    fn get_ancestor(t: &[Tn], me: usize, of: usize, other: usize) -> usize {
        let a = t[me].ancestor;
        if t[of].parent.is_some_and(|p| t[p].children.contains(&a)) {
            a
        } else {
            other
        }
    }
    fn apportion(t: &mut [Tn], me: usize, mut def: usize) -> usize {
        let (Some(prev), Some(par)) = (t[me].prev, t[me].parent) else { return def };
        let (mut vir, mut vor, mut vil, mut vol) = (me, me, prev, t[par].children[0]);
        let (mut sir, mut sor, mut sil, mut sol) = (t[me].modv, t[me].modv, t[vil].modv, t[vol].modv);
        while let (Some(nil), Some(pir)) = (next_or_thread(t, vil), prev_or_thread(t, vir)) {
            vil = nil;
            vir = pir;
            // 정품은 여기서 null 이면 NPE — 윤곽은 늘 같은 깊이라 생기지 않음. 그래도 서버를 죽이지 않게 멈춘다
            let (Some(a), Some(b)) = (prev_or_thread(t, vol), next_or_thread(t, vor)) else { break };
            vol = a;
            vor = b;
            t[vor].ancestor = me;
            let shift = t[vil].y + sil - (t[vir].y + sir) + 1.0;
            if shift > 0.0 {
                let a = get_ancestor(t, vil, me, def);
                move_subtree(t, a, me, shift);
                sir += shift;
                sor += shift;
            }
            sil += t[vil].modv;
            sir += t[vir].modv;
            sol += t[vol].modv;
            sor += t[vor].modv;
        }
        if next_or_thread(t, vil).is_some() && next_or_thread(t, vor).is_none() {
            t[vor].thread = next_or_thread(t, vil);
            t[vor].modv += sil - sor;
        } else {
            if prev_or_thread(t, vir).is_some() && prev_or_thread(t, vol).is_none() {
                t[vol].thread = prev_or_thread(t, vir);
                t[vol].modv += sir - sol;
            }
            def = me;
        }
        def
    }
    fn execute_shifts(t: &mut [Tn], me: usize) {
        let (mut shift, mut change) = (0.0f32, 0.0f32);
        for k in (0..t[me].children.len()).rev() {
            let c = t[me].children[k];
            t[c].y += shift;
            t[c].modv += shift;
            change += t[c].change;
            shift += t[c].shift + change;
        }
    }
    fn first_walk(t: &mut [Tn], me: usize) {
        if t[me].children.is_empty() {
            t[me].y = match t[me].prev {
                Some(p) => t[p].y + 1.0,
                None => 0.0,
            };
        } else {
            let mut def: Option<usize> = None;
            for k in 0..t[me].children.len() {
                let c = t[me].children[k];
                first_walk(t, c);
                def = Some(apportion(t, c, def.unwrap_or(c)));
            }
            execute_shifts(t, me);
            let mid = (t[t[me].children[0]].y + t[*t[me].children.last().unwrap()].y) / 2.0;
            match t[me].prev {
                Some(p) => {
                    t[me].y = t[p].y + 1.0;
                    t[me].modv = t[me].y - mid;
                }
                None => t[me].y = mid,
            }
        }
    }
    fn second_walk(t: &mut [Tn], me: usize, m: f32, depth: i32, mut min: f32) -> f32 {
        t[me].y += m;
        t[me].x = depth;
        if t[me].y < min {
            min = t[me].y;
        }
        for k in 0..t[me].children.len() {
            let c = t[me].children[k];
            min = second_walk(t, c, m + t[me].modv, depth + 1, min);
        }
        min
    }
    fn third_walk(t: &mut [Tn], me: usize, v: f32) {
        t[me].y += v;
        for k in 0..t[me].children.len() {
            let c = t[me].children[k];
            third_walk(t, c, v);
        }
    }
    let r = new_node(&mut t, list, kids, root, None, None, 1, 0);
    first_walk(&mut t, r);
    let y0 = t[r].y;
    let min = second_walk(&mut t, r, 0.0, 0, y0);
    if min < 0.0 {
        third_walk(&mut t, r, -min);
    }
    for n in &t {
        out[n.adv] = (n.x as f32, n.y);
    }
}

fn file(srv: &Server, uuid: u128) -> std::path::PathBuf {
    srv.level.dir.join("advancements").join(format!("{}.json", crate::level::uuid_string(uuid)))
}

fn ensure_loaded(srv: &mut Server, uuid: u128) {
    if srv.dpack.adv.prog.contains_key(&uuid) {
        return;
    }
    let mut m = BTreeMap::new();
    if let Some(j) = std::fs::read_to_string(file(srv, uuid)).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
        for (k, v) in j.as_object().into_iter().flatten() {
            if let Some(c) = v.get("criteria").and_then(|c| c.as_object()) {
                m.insert(k.clone(), c.iter().map(|(n, d)| (n.clone(), d.as_str().unwrap_or("").to_string())).collect());
            }
        }
    }
    srv.dpack.adv.prog.insert(uuid, m);
}

fn save(srv: &Server, uuid: u128) {
    let Some(m) = srv.dpack.adv.prog.get(&uuid) else { return };
    let mut o = serde_json::Map::new();
    for (k, c) in m {
        let done = srv.dpack.adv.list.iter().find(|a| a.id == *k).is_some_and(|a| is_done(a, c));
        o.insert(k.clone(), json!({"criteria": c, "done": done}));
    }
    // 정품 PlayerAdvancements.save: DataVersion (1.16.5 = 2586)
    o.insert("DataVersion".into(), json!(2586));
    let f = file(srv, uuid);
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(f, serde_json::to_string_pretty(&Value::Object(o)).unwrap_or_default());
}

fn is_done(a: &Adv, got: &BTreeMap<String, String>) -> bool {
    a.req.iter().all(|g| g.iter().any(|n| got.contains_key(n)))
}

/// 플레이어가 그 발전 과제를 다 했나 (시험·API)
pub fn done(srv: &mut Server, i: usize, id: &str) -> bool {
    let uuid = srv.players[i].uuid;
    ensure_loaded(srv, uuid);
    let Some(a) = srv.dpack.adv.list.iter().find(|a| a.id == id) else { return false };
    srv.dpack.adv.prog[&uuid].get(id).is_some_and(|c| is_done(a, c))
}

/// ---- iscmd2 ---- 진행 꺼내기 (wf 명령용): (다 했나, 한 조건들) — 처음이면 파일에서 읽는다
pub fn progress(srv: &mut Server, i: usize, ai: usize) -> (bool, Vec<String>) {
    let uuid = srv.players[i].uuid;
    ensure_loaded(srv, uuid);
    let a = &srv.dpack.adv.list[ai];
    match srv.dpack.adv.prog[&uuid].get(&a.id) {
        Some(c) => (is_done(a, c), c.keys().cloned().collect()),
        None => (false, vec![]),
    }
}

/// ---- iscmd2 ---- vt.b(adv, 조건) PlayerAdvancements.revoke: 있던 조건이면 지우고 참 (보상 되돌리기 없음 — 정품도 없음)
pub fn revoke(srv: &mut Server, i: usize, ai: usize, crit: &str) -> bool {
    let uuid = srv.players[i].uuid;
    ensure_loaded(srv, uuid);
    let id = srv.dpack.adv.list[ai].id.clone();
    let Some(ent) = srv.dpack.adv.prog.get_mut(&uuid).and_then(|m| m.get_mut(&id)) else { return false };
    if ent.remove(crit).is_none() {
        return false;
    }
    if let Some(n) = srv.dpack.adv.net.get_mut(&uuid) {
        n.changed.insert(ai);
    }
    save(srv, uuid);
    true
}

/// PlayerAdvancements.award(adv, 조건): 새로 줬으면 참. 처음 다 하면 보상·알림
pub fn award(srv: &mut Server, i: usize, ai: usize, crit: &str) -> bool {
    let uuid = srv.players[i].uuid;
    ensure_loaded(srv, uuid);
    let id = srv.dpack.adv.list[ai].id.clone();
    let was = srv.dpack.adv.prog[&uuid].get(&id).is_some_and(|c| is_done(&srv.dpack.adv.list[ai], c));
    let ent = srv.dpack.adv.prog.get_mut(&uuid).map(|m| m.entry(id.clone()).or_default());
    let Some(ent) = ent else { return false };
    if ent.contains_key(crit) {
        return false;
    }
    ent.insert(crit.to_string(), crate::v1122::advance::fmt_date(crate::level::now_ms()));
    // ---- s1165b ---- vt progressChanged
    if let Some(n) = srv.dpack.adv.net.get_mut(&uuid) {
        n.changed.insert(ai);
    }
    let now = srv.dpack.adv.prog[&uuid].get(&id).is_some_and(|c| is_done(&srv.dpack.adv.list[ai], c));
    save(srv, uuid);
    if now && !was {
        rewards(srv, i, ai);
        announce(srv, i, ai);
    }
    true
}

/// AdvancementRewards.grant: 경험치 → 노획물(주기, 안 들어가면 떨굼) → (조합법: 미확인) → 함수 (플레이어 자리·권한 2·피드백 끔)
fn rewards(srv: &mut Server, i: usize, ai: usize) {
    let (xp, loot, func, recipes) = {
        let a = &srv.dpack.adv.list[ai];
        (a.xp, a.loot.clone(), a.function.clone(), a.recipes.clone())
    };
    if xp > 0 {
        crate::xp::add_xp(srv, i, xp);
    }
    // ---- sp1165b ---- AdvancementRewards.grant: 경험치 → 노획물 → 조합법(aah.a(vk[])) → 함수. 1.16.5 조합법 책만 (1.12 는 v1122::advance)
    let do_recipes = |srv: &mut Server| {
        if !recipes.is_empty() {
            crate::v1165::rbook::award(srv, i, &recipes);
        }
    };
    if let Some(act) = super::active() {
        for t in loot {
            let ctx = super::pred::Ctx { this_kind: Some("minecraft:player".into()), ..Default::default() };
            let mut r = crate::jrand::JRandom::new(crate::level::now_ms());
            for it in super::loot::roll(&t, &ctx, &mut r, &act) {
                let (x, y, z) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
                crate::entity::spawn_item(srv, x, y, z, it, false);
            }
        }
    }
    do_recipes(srv);
    if let Some(f) = func {
        if srv.func12.map.contains_key(&f) {
            let p = &srv.players[i];
            let s = crate::v1122::function::Sender { me: Some(i), src: (p.x, p.y, p.z) };
            crate::v1122::function::run(srv, &f, s);
        }
    }
}

/// ---- iscmd2 ---- y.j() 발전 과제 채팅 성분: 표시가 있으면 [제목] (틀 색 + 제목·설명 호버), 없으면 id 글자
pub fn chat_comp(srv: &Server, ai: usize) -> Value {
    let a = &srv.dpack.adv.list[ai];
    let Some(d) = &a.display else { return json!({"text": a.id}) };
    display_comp(d)
}

/// ---- iscmd2 ---- y Advancement 생성자의 h(chatComponent): 호버 = ns.a(제목 복사, 틀 색) + "\n" + 설명,
/// 성분 = 제목 복사 + 호버, 바깥 = ns.a(…) chat.square_brackets + 틀 색 (정품 1.16.5 서버 /advancement 답 대조)
fn display_comp(d: &Value) -> Value {
    let frame = d.get("frame").and_then(|x| x.as_str()).unwrap_or("task");
    let color = if frame == "challenge" { "dark_purple" } else { "green" };
    let title = d.get("title").cloned().unwrap_or(json!(""));
    let title = if let Value::String(t) = title { json!({"text": t}) } else { title };
    let desc = d.get("description").cloned().unwrap_or(json!(""));
    let desc = if let Value::String(t) = desc { json!({"text": t}) } else { desc };
    let mut hover = title.clone();
    if hover.get("color").is_none() {
        hover["color"] = json!(color);
    }
    let mut extra = hover.get("extra").and_then(|e| e.as_array()).cloned().unwrap_or_default();
    extra.push(json!({"text": "\n"}));
    extra.push(desc);
    hover["extra"] = Value::Array(extra);
    let mut inner = title;
    inner["hoverEvent"] = json!({"action": "show_text", "contents": hover});
    json!({"translate": "chat.square_brackets", "with": [inner], "color": color})
}

/// PlayerAdvancements.award 의 알림: display.announce_to_chat(기본 참) && announceAdvancements → chat.type.advancement.<frame> [이름, [제목]]
fn announce(srv: &mut Server, i: usize, ai: usize) {
    let Some(d) = srv.dpack.adv.list[ai].display.clone() else { return };
    if !d.get("announce_to_chat").and_then(|x| x.as_bool()).unwrap_or(true) || srv.level.rule("announceAdvancements") == "false" {
        return;
    }
    let frame = d.get("frame").and_then(|x| x.as_str()).unwrap_or("task");
    // ---- iscmd2 ---- 알림도 y.h (Advancement.getChatComponent) 그대로
    let comp = display_comp(&d);
    let who = crate::cmd_tr::player_display(srv, i);
    let msg = json!({"translate": format!("chat.type.advancement.{frame}"), "with": [who, comp]});
    srv.chat_all_json(&msg.to_string());
}

/// 이 플레이어가 아직 안 받은 (발전 과제 번호, 조건 이름, 조건) 중 트리거가 trig 인 것
fn open(srv: &mut Server, i: usize, trig: &str) -> Vec<(usize, String, Value)> {
    let uuid = srv.players[i].uuid;
    ensure_loaded(srv, uuid);
    let prog = &srv.dpack.adv.prog[&uuid];
    let mut v = Vec::new();
    for (ai, a) in srv.dpack.adv.list.iter().enumerate() {
        let got = prog.get(&a.id);
        if got.is_some_and(|g| is_done(a, g)) {
            continue;
        }
        for c in &a.criteria {
            if c.1 == trig && !got.is_some_and(|g| g.contains_key(&c.0)) {
                v.push((ai, c.0.clone(), c.2.clone()));
            }
        }
    }
    v
}

fn location_ok(srv: &Server, i: usize, c: &Value) -> bool {
    let p = &srv.players[i];
    let loc = c.get("location").or_else(|| c.get("player").and_then(|x| x.get("location")));
    let Some(l) = loc else { return c.get("player").is_none_or(|x| x.as_object().is_none_or(|o| o.is_empty())) };
    if let Some(pos) = l.get("position") {
        if !super::pred::bound(pos.get("x"), p.x) || !super::pred::bound(pos.get("y"), p.y) || !super::pred::bound(pos.get("z"), p.z) {
            return false;
        }
    }
    if let Some(d) = l.get("dimension").and_then(|x| x.as_str()) {
        let want = match d.strip_prefix("minecraft:").unwrap_or(d) {
            "overworld" => 0,
            "the_nether" => -1,
            "the_end" => 1,
            _ => 99,
        };
        if srv.world.dim != want {
            return false;
        }
    }
    // biome·feature·block·fluid·light 는 미확인 — 있으면 거짓
    l.as_object().is_none_or(|o| o.keys().all(|k| k == "position" || k == "dimension"))
}

fn inventory_ok(srv: &Server, i: usize, c: &Value, act: &super::Active) -> bool {
    let inv = &srv.players[i].inv;
    let all: Vec<&crate::proto::Item> = inv.main.iter().chain(inv.armor.iter()).chain(std::iter::once(&inv.offhand)).flatten().collect();
    // ---- s1165b ---- bn.a.a(bfv,bmb,int,int,int): slots full·empty·occupied 범위 먼저 (bfv 41칸 — 1.12 al.b.a 와 같은 셈)
    if let Some(sl) = c.get("slots") {
        if !crate::v1122::advance::slots_ok(inv, sl) {
            return false;
        }
    }
    // ul InventoryChangeTrigger: items 의 술어마다 맞는 칸이 하나씩 (정품은 맞은 술어를 지워 감)
    // (술어 하나면 정품은 바뀐 칸만 본다 — 여기는 지문이 바뀐 틱에 아무 칸, 미확인 차이)
    match c.get("items").and_then(|x| x.as_array()) {
        Some(ps) => ps.iter().all(|p| all.iter().any(|it| super::pred::item_ok(p, Some(it), &act.tags))),
        None => true,
    }
}

// ───────── ---- s1165b ---- 1.16 화면 패킷 (vt PlayerAdvancements.b(aah) flushDirty → rt) ─────────

fn got_of<'a>(srv: &'a Server, uuid: u128, ai: usize) -> Option<&'a BTreeMap<String, String>> {
    srv.dpack.adv.prog.get(&uuid)?.get(&srv.dpack.adv.list[ai].id)
}

fn done_of(srv: &Server, uuid: u128, ai: usize) -> bool {
    got_of(srv, uuid, ai).is_some_and(|g| is_done(&srv.dpack.adv.list[ai], g))
}

/// vt.c(y) hasCompletedChildrenOrSelf
fn completed_down(srv: &Server, uuid: u128, ai: usize) -> bool {
    done_of(srv, uuid, ai) || srv.dpack.adv.children[ai].iter().any(|&c| completed_down(srv, uuid, c))
}

/// vt.d(y) shouldBeVisible: 자신·부모·조부모 세 칸까지 — 자식까지 다 했거나 / 표시 없으면 안 보임 / 다 했으면 보임 / 숨김이면 안 보임
fn should_show(srv: &Server, uuid: u128, ai: usize) -> bool {
    let mut a = Some(ai);
    for i in 0..=2 {
        let Some(x) = a else { break };
        if i == 0 && completed_down(srv, uuid, x) {
            return true;
        }
        let Some(d) = &srv.dpack.adv.list[x].display else { return false };
        if done_of(srv, uuid, x) {
            return true;
        }
        if d.get("hidden").and_then(|h| h.as_bool()).unwrap_or(false) {
            return false;
        }
        a = srv.dpack.adv.parent[x];
    }
    false
}

/// 1.16 아이템 번호 (이름 → 등록 번호, v1165 표)
fn item16_by_name(name: &str) -> i32 {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    (0..2000).find(|&i| crate::v1165::tables::item_name16(i) == Some(n)).unwrap_or(0)
}

/// y.a.a(nf) Advancement.Builder.serializeToNetwork (+ 앞에 id)
fn write_adv(o: &mut crate::proto::Out, b: &Book, ai: usize) {
    let a = &b.list[ai];
    o.string(&a.id);
    match &a.parent {
        Some(p) => {
            o.bool(true).string(p);
        }
        None => {
            o.bool(false);
        }
    }
    match &a.display {
        Some(d) => {
            o.bool(true);
            // ah DisplayInfo.a(nf): 제목·설명 성분, 아이콘 아이템, 틀 enum, 깃발 int (1 배경 · 2 알림 · 4 숨김), [배경], x, y
            let comp = |k: &str| crate::v1165::chat::component16(d.get(k).unwrap_or(&json!("")));
            o.string(&comp("title")).string(&comp("description"));
            let icon = d.get("icon").and_then(|i| i.get("item")).and_then(|x| x.as_str()).unwrap_or("minecraft:air");
            let id = item16_by_name(icon);
            if id == 0 {
                o.bool(false);
            } else {
                // 아이콘 nbt(SNBT 글)는 옮기지 않는다 (미확인 — 정품 기본 발전 과제엔 없음)
                o.bool(true).varint(id).i8(1).u8(0);
            }
            let frame = match d.get("frame").and_then(|x| x.as_str()).unwrap_or("task") {
                "challenge" => 1,
                "goal" => 2,
                _ => 0,
            };
            o.varint(frame);
            let bg = d.get("background").and_then(|x| x.as_str());
            let toast = d.get("show_toast").and_then(|x| x.as_bool()).unwrap_or(true);
            let hidden = d.get("hidden").and_then(|x| x.as_bool()).unwrap_or(false);
            o.i32(bg.is_some() as i32 | (toast as i32) << 1 | (hidden as i32) << 2);
            if let Some(bg) = bg {
                o.string(&super::tags::res(bg).unwrap_or_else(|_| bg.to_string()));
            }
            let (x, y) = b.pos[ai];
            o.f32(x).f32(y);
        }
        None => {
            o.bool(false);
        }
    }
    o.varint(a.criteria.len() as i32);
    for c in &a.criteria {
        o.string(&c.0);
    }
    o.varint(a.req.len() as i32);
    for g in &a.req {
        o.varint(g.len() as i32);
        for n in g {
            o.string(n);
        }
    }
}

/// 연결마다 한 번(첫 패킷 reset) + 진척이 바뀐 틱 끝마다: rt (reset, 더함, 지움, 진척)
fn flush16(srv: &mut Server, i: usize) {
    let (uuid, eid) = (srv.players[i].uuid, srv.players[i].eid);
    ensure_loaded(srv, uuid);
    let first = srv.dpack.adv.net.get(&uuid).is_none_or(|n| n.eid != eid);
    if first {
        srv.dpack.adv.net.insert(uuid, Net { eid, ..Default::default() });
    } else if srv.dpack.adv.net[&uuid].changed.is_empty() {
        return;
    }
    let now: std::collections::BTreeSet<usize> = (0..srv.dpack.adv.list.len()).filter(|&ai| should_show(srv, uuid, ai)).collect();
    let n = &srv.dpack.adv.net[&uuid];
    let added: Vec<usize> = now.difference(&n.visible).copied().collect();
    let removed: Vec<usize> = n.visible.difference(&now).copied().collect();
    let prog: Vec<usize> = now.iter().copied().filter(|a| added.contains(a) || n.changed.contains(a)).collect();
    if first || !added.is_empty() || !removed.is_empty() || !prog.is_empty() {
        let b = &srv.dpack.adv;
        let mut o = crate::proto::Out::id(0x57);
        o.bool(first).varint(added.len() as i32);
        for &a in &added {
            write_adv(&mut o, b, a);
        }
        o.varint(removed.len() as i32);
        for &a in &removed {
            o.string(&b.list[a].id);
        }
        o.varint(prog.len() as i32);
        for &a in &prog {
            let ad = &b.list[a];
            o.string(&ad.id);
            // aa AdvancementProgress.a(nf): 모든 조건 (ae CriterionProgress: 얻었나 + 날짜 ms)
            let got = b.prog.get(&uuid).and_then(|m| m.get(&ad.id));
            o.varint(ad.criteria.len() as i32);
            for c in &ad.criteria {
                o.string(&c.0);
                match got.and_then(|g| g.get(&c.0)).and_then(|d| crate::v1122::advance::parse_date(d)) {
                    Some(ms) => {
                        o.bool(true).i64(ms);
                    }
                    None => {
                        o.bool(false);
                    }
                }
            }
        }
        srv.players[i].conn.send(crate::v1165::wire::raw16(o));
    }
    if let Some(n) = srv.dpack.adv.net.get_mut(&uuid) {
        n.visible = now;
        n.changed.clear();
    }
}

/// 매 틱 (tick · location 20틱 · inventory_changed)
pub fn tick(srv: &mut Server) {
    // ---- s1165b ---- 판정 뒤 화면 패킷 (정품 aah.l() 틱 → vt.b(aah) 는 플레이어 틱마다)
    let flush = srv.props.ver == crate::ver::SrvVer::V1_16_5;
    tick_judge(srv);
    if flush {
        for i in 0..srv.players.len() {
            if srv.players[i].joined {
                flush16(srv, i);
            }
        }
    }
}

fn tick_judge(srv: &mut Server) {
    if srv.dpack.adv.list.is_empty() {
        return;
    }
    let Some(act) = super::active() else { return };
    for i in 0..srv.players.len() {
        if !srv.players[i].joined {
            continue;
        }
        for (ai, cn, _) in open(srv, i, "minecraft:tick") {
            award(srv, i, ai, &cn);
        }
        if srv.tick % 20 == 0 {
            for (ai, cn, c) in open(srv, i, "minecraft:location") {
                if location_ok(srv, i, &c) {
                    award(srv, i, ai, &cn);
                }
            }
        }
        // ---- s1165b ---- 정품 ul InventoryChangeTrigger 는 칸이 바뀔 때만 — 인벤토리 지문이 같으면 건너뜀 (기본 발전 과제 + 조합법 열쇠 ~1000개라 매 틱 다 보면 무거움)
        let sig = inv_sig(&srv.players[i]);
        let uuid = srv.players[i].uuid;
        if srv.dpack.adv.inv_sig.get(&uuid) == Some(&sig) {
            continue;
        }
        srv.dpack.adv.inv_sig.insert(uuid, sig);
        for (ai, cn, c) in open(srv, i, "minecraft:inventory_changed") {
            if inventory_ok(srv, i, &c, &act) {
                award(srv, i, ai, &cn);
            }
        }
    }
}

fn inv_sig(p: &crate::player::Player) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for it in p.inv.main.iter().chain(p.inv.armor.iter()).chain(std::iter::once(&p.inv.offhand)) {
        format!("{it:?}").hash(&mut h);
    }
    h.finish()
}

/// v1122::advance::trigger 에서: 같은 트리거 이름의 팩 조건을 1.12 판정기로
pub fn trigger(srv: &mut Server, i: usize, trig: &str, test: &dyn Fn(&Server, &Value) -> bool) {
    if !srv.dpack.on || srv.dpack.adv.list.is_empty() || i >= srv.players.len() {
        return;
    }
    let full = if trig.contains(':') { trig.to_string() } else { format!("minecraft:{trig}") };
    for (ai, cn, c) in open(srv, i, &full) {
        if test(srv, &c) {
            award(srv, i, ai, &cn);
        }
    }
}

/// 다시 읽은 뒤: 진행은 이름으로 들고 있어 그대로 (없어진 발전 과제는 저장 때 빠짐)
pub fn reloaded(_srv: &mut Server) {}
