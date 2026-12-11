//! ---- isrv12 / isrv12b ---- 1.12.2 발전 과제: 표시 있는 55개 (story 16·nether 13·end 9·adventure 10·husbandry 7, 뿌리 포함).
//! 정품 대조: np PlayerAdvancements (보이기 e/f/g·보내기 b(oq)·달성 a(i,String)·회수 b(i,String)·저장 c()), ku SPacketAdvancementInfo 0x4D,
//! i Advancement (채팅 문구 h)·i.a.a(gy) (부모·표시·조건·요구), r DisplayInfo.a(gy) (깃발 1 배경·2 토스트·4 숨김), k AdvancementProgress.a/isDone,
//! o CriterionProgress.a(gy), jy SPacketSelectAdvancementsTab 0x37, lu? CPacketSeenAdvancements 0x19 (C2S), l AdvancementRewards (경험치),
//! t AdvancementTreeNode (좌표 — tools/isrv-gen-adv1122.py 가 옮겨 계산, story 11개는 정품 서버 0x4D 와 같음), m CriteriaTriggers 의 조건들.
//! 표: `adv_table.rs` (만든 것). 조건 JSON 은 정품 그대로 들고 다니며 [`trigger`] 에서 맞춰 본다.
//! 조건 판정 구현: inventory_changed(items: item·data·count) · changed_dimension(to·from) · location(biome·feature Fortress/Stronghold·dimension, 20틱마다)
//! · player_killed_entity / entity_killed_player(entity type·distance·location.dimension, killing_blow is_projectile·direct_entity) · player_hurt_entity
//! · entity_hurt_player(damage.type.is_projectile·blocked) · slept_in_bed · summoned_entity · used_totem · villager_trade · consume_item · bred_animals(parent)
//! · tame_animal · placed_block(block) · enchanted_item · brewed_potion · construct_beacon(level) · effects_changed(effects 이름 집합) · nether_travel(distance.horizontal)
//! · levitation(distance.y) · item_durability_changed(item·durability) · cured_zombie_villager · enter_block(block). 못 맞추는 조건 키는 거짓 (미구현은 미확인으로 남김).
//! ---- isrv12c ---- 조합법 발전 과제 433개(recipes/root + recipes/…, 표시 없음 — 정품 np.f: 0 대에서 다 했으면 보임, 표시 없으면 거기서 거짓) +
//! 보상 recipes(l.a → oq.a(nf[]) → v1122::recipe::unlock) + recipe_unlocked(ay) · inventory_changed 의 slots(occupied·full·empty, al.b.a(aec)).
//! 못함: 보상 loot·function, 위치 predicate 의 EndCity·position.

use crate::proto::Out;
use crate::server::Server;
use serde_json::Value;
use std::collections::BTreeSet;

/// r DisplayInfo
pub struct Disp {
    /// 아이콘 아이템 이름 (minecraft: 뺀 것)·손상값
    pub icon: &'static str,
    pub icon_data: i16,
    /// 제목·설명 채팅 성분 JSON
    pub title: &'static str,
    pub desc: &'static str,
    /// s AdvancementFrameType: 0 task · 1 challenge · 2 goal
    pub frame: i32,
    pub toast: bool,
    pub announce: bool,
    pub hidden: bool,
    pub bg: Option<&'static str>,
    pub x: f32,
    pub y: f32,
}

pub struct Adv {
    pub key: &'static str,
    pub parent: Option<usize>,
    /// ---- isrv12c ---- 표시 없음(None) = 조합법 발전 과제 (i.c() == null)
    pub disp: Option<Disp>,
    /// (조건 이름, 트리거, 조건 JSON)
    pub criteria: &'static [(&'static str, &'static str, &'static str)],
    /// 요구 String[][] (없으면 조건마다 한 무리)
    pub req: &'static [&'static [&'static str]],
    /// l.b 경험치 보상
    pub xp: i32,
    /// ---- isrv12c ---- l.d 조합법 보상 (nf 이름)
    pub recipes: &'static [&'static str],
}

pub use super::adv_table::ADV;

pub const ROOT: usize = 0;

pub fn index(key: &str) -> Option<usize> {
    let k = key.strip_prefix("minecraft:").unwrap_or(key);
    ADV.iter().position(|a| a.key == k)
}

fn crit_index(ai: usize, name: &str) -> Option<usize> {
    ADV[ai].criteria.iter().position(|c| c.0 == name)
}

/// 조건 JSON 을 한 번만 푼다
fn conds() -> &'static Vec<Vec<Value>> {
    static C: std::sync::OnceLock<Vec<Vec<Value>>> = std::sync::OnceLock::new();
    C.get_or_init(|| ADV.iter().map(|a| a.criteria.iter().map(|c| serde_json::from_str(c.2).unwrap_or(Value::Null)).collect()).collect())
}

/// 플레이어 하나의 np
#[derive(Default)]
pub struct Progress {
    /// ADV 마다 조건마다 달성 시각 (ms, o.c Date)
    pub got: Vec<Vec<Option<i64>>>,
    /// np.g 보이는 것
    visible: BTreeSet<usize>,
    /// np.h 보이기가 바뀐 것
    vis_changed: BTreeSet<usize>,
    /// np.i 진행이 바뀐 것
    prog_changed: BTreeSet<usize>,
    /// np.l 첫 보내기 (ku.a reset)
    reset: bool,
    /// np.k 고른 탭
    tab: Option<usize>,
    /// 인벤토리 바뀜 감지 (정품은 ContainerPlayer 칸 바뀜 알림 oq.a(afr,int,aip) 때 zp 를 부른다)
    inv_sig: Option<u64>,
    last_dim: Option<i32>,
    /// 효과 바뀜 감지 (정품 oq.a(va)/b(va)/c(va) onNewPotionEffect·onChangedPotionEffect·onFinishedPotionEffect → m.z)
    eff_sig: Option<u64>,
    /// oq.cr: 네더에 들어갈 때의 겉세계 자리 (nether_travel)
    nether_from: Option<(f64, f64, f64)>,
    /// oq.cs·ct: 공중부양이 걸린 자리·틱 (levitation)
    lev_start: Option<(f64, f64, f64)>,
    pub on: bool,
}

fn children(i: usize) -> impl Iterator<Item = usize> {
    (0..ADV.len()).filter(move |&c| ADV[c].parent == Some(i))
}

impl Progress {
    /// np 생성자 → g(): 파일 읽기, f() (조건 없는 것 — 없음), e(): 다 한 것은 i 에 넣고 보이기 맞춤
    pub fn new(saved: Option<&Value>) -> Progress {
        let mut p = Progress { got: ADV.iter().map(|a| vec![None; a.criteria.len()]).collect(), reset: true, on: true, ..Default::default() };
        if let Some(v) = saved {
            for (ai, ad) in ADV.iter().enumerate() {
                let Some(c) = v.get(format!("minecraft:{}", ad.key)).and_then(|e| e.get("criteria")) else { continue };
                for (ci, (name, _, _)) in ad.criteria.iter().enumerate() {
                    if let Some(t) = c.get(*name).and_then(|t| t.as_str()) {
                        p.got[ai][ci] = Some(parse_date(t).unwrap_or(0));
                    }
                }
            }
        }
        for ai in 0..ADV.len() {
            if p.done(ai) {
                p.prog_changed.insert(ai);
                p.update_vis(ai);
            }
        }
        p
    }

    /// k.a() isDone: 요구가 비었으면 거짓, 무리마다 하나 이상
    pub fn done(&self, ai: usize) -> bool {
        let req = ADV[ai].req;
        !req.is_empty() && req.iter().all(|g| g.iter().any(|n| crit_index(ai, n).is_some_and(|c| self.got[ai][c].is_some())))
    }

    /// k.b() hasProgress
    fn any(&self, ai: usize) -> bool {
        self.got[ai].iter().any(|t| t.is_some())
    }

    /// np.a(i, String) grantCriterion — 처음 다 했으면 Some(채팅 알림을 낼지)
    pub fn grant(&mut self, ai: usize, ci: usize, now: i64) -> Option<bool> {
        let mut first = None;
        if self.got[ai][ci].is_none() {
            let was = self.done(ai);
            self.got[ai][ci] = Some(now);
            self.prog_changed.insert(ai);
            if !was && self.done(ai) {
                first = Some(ADV[ai].disp.as_ref().is_some_and(|d| d.announce));
            }
        }
        if self.done(ai) {
            self.update_vis(ai);
        }
        first
    }

    /// np.b(i, String) revokeCriterion — 회수했으면 참
    pub fn revoke(&mut self, ai: usize, ci: usize) -> bool {
        let did = self.got[ai][ci].take().is_some();
        if did {
            self.prog_changed.insert(ai);
        }
        if !self.any(ai) {
            self.update_vis(ai);
        }
        did
    }

    /// np.e(i)
    fn update_vis(&mut self, ai: usize) {
        let should = self.should_show(ai);
        let is = self.visible.contains(&ai);
        if should && !is {
            self.visible.insert(ai);
            self.vis_changed.insert(ai);
            // f.containsKey: 등록된 발전 과제는 늘 진행이 있다 (d() → b(i))
            self.prog_changed.insert(ai);
        } else if !should && is {
            self.visible.remove(&ai);
            self.vis_changed.insert(ai);
        }
        if should != is {
            if let Some(par) = ADV[ai].parent {
                self.update_vis(par);
            }
        }
        for c in children(ai) {
            self.update_vis(c);
        }
    }

    /// np.f(i): 두 대 위까지 — 0 대는 자손 중 다 한 것이 있으면, 다 했으면 참, 숨김(r.j)이면 거짓
    fn should_show(&self, ai: usize) -> bool {
        let mut cur = Some(ai);
        let mut depth = 0;
        while let (Some(c), true) = (cur, depth <= 2) {
            if depth == 0 && self.has_done_child(c) {
                return true;
            }
            // np.f: i.c() == null 이면 거짓 (조합법 발전 과제는 0 대에서 다 했을 때만 보임)
            let Some(d) = ADV[c].disp.as_ref() else { return false };
            if self.done(c) {
                return true;
            }
            if d.hidden {
                return false;
            }
            cur = ADV[c].parent;
            depth += 1;
        }
        false
    }

    /// np.g(i)
    fn has_done_child(&self, ai: usize) -> bool {
        self.done(ai) || children(ai).any(|c| self.has_done_child(c))
    }

    /// np.b(oq): 바뀐 것이 있으면 ku 하나
    pub fn flush(&mut self) -> Option<Out> {
        let mut out = None;
        if !self.vis_changed.is_empty() || !self.prog_changed.is_empty() {
            let prog: Vec<usize> = self.prog_changed.iter().copied().filter(|a| self.visible.contains(a)).collect();
            let add: Vec<usize> = self.vis_changed.iter().copied().filter(|a| self.visible.contains(a)).collect();
            let rem: Vec<usize> = self.vis_changed.iter().copied().filter(|a| !self.visible.contains(a)).collect();
            if !prog.is_empty() || !add.is_empty() || !rem.is_empty() {
                out = Some(self.packet(&add, &rem, &prog));
                self.vis_changed.clear();
                self.prog_changed.clear();
            }
        }
        self.reset = false;
        out
    }

    /// ku.b(gy)
    fn packet(&self, add: &[usize], rem: &[usize], prog: &[usize]) -> Out {
        let mut o = Out::id(0x4D);
        o.bool(self.reset);
        o.varint(add.len() as i32);
        for &ai in add {
            let ad = &ADV[ai];
            o.string(&format!("minecraft:{}", ad.key));
            // i.a.a(gy): 부모
            match ad.parent {
                Some(p) => {
                    o.bool(true);
                    o.string(&format!("minecraft:{}", ADV[p].key));
                }
                None => {
                    o.bool(false);
                }
            }
            // r.a(gy): 제목·설명 (hp json), 아이콘 (1.12 칸: id·개수·손상·NBT 없음 0), 틀, 깃발, 배경, x, y
            // ---- isrv12c ---- 표시 없음: bool false 만
            match &ad.disp {
                None => {
                    o.bool(false);
                }
                Some(d) => {
            o.bool(true);
            o.string(d.title);
            o.string(d.desc);
            let icon = crate::block::item_by_name(d.icon).map(|r| r.id as i16).unwrap_or(1);
            o.i16(icon).i8(1).i16(d.icon_data).i8(0);
            o.varint(d.frame);
            o.i32(d.bg.is_some() as i32 | (d.toast as i32) << 1 | (d.hidden as i32) << 2);
            if let Some(bg) = d.bg {
                o.string(bg);
            }
            o.f32(d.x).f32(d.y);
                }
            }
            // n.a(Map, gy): 조건 이름 (조건 본문은 보내지 않음)
            o.varint(ad.criteria.len() as i32);
            for c in ad.criteria {
                o.string(c.0);
            }
            // 요구 String[][]
            o.varint(ad.req.len() as i32);
            for g in ad.req {
                o.varint(g.len() as i32);
                for c in *g {
                    o.string(c);
                }
            }
        }
        o.varint(rem.len() as i32);
        for &ai in rem {
            o.string(&format!("minecraft:{}", ADV[ai].key));
        }
        o.varint(prog.len() as i32);
        for &ai in prog {
            o.string(&format!("minecraft:{}", ADV[ai].key));
            // k.a(gy) → o.a(gy): 이름 + 있음 + Date (gy.a(Date) = long ms)
            o.varint(ADV[ai].criteria.len() as i32);
            for (ci, c) in ADV[ai].criteria.iter().enumerate() {
                o.string(c.0);
                match self.got[ai][ci] {
                    Some(t) => {
                        o.bool(true);
                        o.i64(t);
                    }
                    None => {
                        o.bool(false);
                    }
                }
            }
        }
        o
    }

    /// np.c(): 진행이 있는 것만 `minecraft:키 → {criteria: {이름: 날짜}, done}` (Gson 예쁘게)
    pub fn to_json(&self) -> Value {
        let mut m = serde_json::Map::new();
        for (ai, ad) in ADV.iter().enumerate() {
            if !self.any(ai) {
                continue;
            }
            let mut c = serde_json::Map::new();
            for (ci, (name, _, _)) in ad.criteria.iter().enumerate() {
                if let Some(t) = self.got[ai][ci] {
                    c.insert(name.to_string(), Value::String(fmt_date(t)));
                }
            }
            m.insert(format!("minecraft:{}", ad.key), serde_json::json!({"criteria": c, "done": self.done(ai)}));
        }
        Value::Object(m)
    }

    /// np.a(i) setSelectedTab: 뿌리이고 표시가 있으면, 바뀌면 jy
    pub fn select_tab(&mut self, key: Option<&str>) -> Option<Out> {
        let old = self.tab;
        self.tab = key.and_then(index).filter(|&i| ADV[i].parent.is_none() && ADV[i].disp.is_some());
        (old != self.tab).then(|| {
            let mut o = Out::id(0x37);
            match self.tab {
                Some(i) => {
                    o.bool(true);
                    o.string(&format!("minecraft:{}", ADV[i].key));
                }
                None => {
                    o.bool(false);
                }
            }
            o
        })
    }
}

/// k.a "yyyy-MM-dd HH:mm:ss Z" — 서버 시간대는 UTC 로 쓴다 (정품은 JVM 기본 시간대 — 미확인)
pub fn fmt_date(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    // 그레고리력 (Howard Hinnant civil_from_days)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} +0000", rem / 3600, rem / 60 % 60, rem % 60)
}

pub fn parse_date(s: &str) -> Option<i64> {
    let (date, rest) = s.split_once(' ')?;
    let (time, zone) = rest.split_once(' ')?;
    let mut d = date.split('-').map(|x| x.parse::<i64>());
    let (y, m, dd) = (d.next()?.ok()?, d.next()?.ok()?, d.next()?.ok()?);
    let mut t = time.split(':').map(|x| x.parse::<i64>());
    let (h, mi, se) = (t.next()?.ok()?, t.next()?.ok()?, t.next()?.ok()?);
    let sign = if zone.starts_with('-') { -1 } else { 1 };
    let zn: i64 = zone.trim_start_matches(['+', '-']).parse().ok()?;
    let off = sign * ((zn / 100) * 3600 + (zn % 100) * 60);
    let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + dd - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some((days * 86400 + h * 3600 + mi * 60 + se - off) * 1000)
}

fn path(dir: &std::path::Path, uuid: u128) -> std::path::PathBuf {
    dir.join("advancements").join(format!("{}.json", crate::level::uuid_string(uuid)))
}

/// 접속 때 (lx playerLoggedIn → oq.bY = np): 1.12 서버만
pub fn load(srv: &Server, uuid: u128) -> Progress {
    let saved = std::fs::read_to_string(path(&srv.level.dir, uuid)).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
    Progress::new(saved.as_ref())
}

/// 플레이어 저장 때 (np.c)
pub fn save(dir: &std::path::Path, p: &crate::player::Player) {
    if !p.adv12.on {
        return;
    }
    let f = path(dir, p.uuid);
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(f, serde_json::to_string_pretty(&p.adv12.to_json()).unwrap_or_default());
}


// ───────── 달성 (np.a + l.a 보상 + 채팅) ─────────

/// np.a(i, String): 조건 하나 주기 → 처음 다 했으면 l.a(oq) 보상(경험치) + 채팅 알림. 새로 준 조건이면 참
pub fn award(srv: &mut Server, i: usize, ai: usize, ci: usize) -> bool {
    let now = crate::level::now_ms();
    let had = srv.players[i].adv12.got[ai][ci].is_some();
    let first = srv.players[i].adv12.grant(ai, ci, now);
    if let Some(ann) = first {
        if ADV[ai].xp > 0 {
            crate::xp::add_xp(srv, i, ADV[ai].xp);
        }
        // ---- isrv12c ---- l.a(oq): 경험치 → (loot) → 조합법 oq.a(nf[]) → (function)
        if !ADV[ai].recipes.is_empty() {
            super::recipe::unlock_names(srv, i, ADV[ai].recipes);
        }
        if ann && srv.level.rule("announceAdvancements") != "false" {
            let msg = announce_json(srv, i, ai);
            srv.chat_all_json(&msg);
        }
    }
    !had
}

pub fn on(srv: &Server) -> bool {
    super::combat::on(srv)
}

/// m.X.a(oq, …) 공통: 아직 안 한 발전 과제의 그 트리거 조건 중 `test` 가 참인 것을 준다
pub fn trigger(srv: &mut Server, i: usize, trig: &str, test: impl Fn(&Server, &Value) -> bool) {
    // ---- isdpack ---- 1.13+ 데이터팩 발전 과제의 같은 트리거 (1.12 판정기를 빌림)
    crate::datapack::advance::trigger(srv, i, trig, &test);
    if !on(srv) || i >= srv.players.len() || !srv.players[i].adv12.on {
        return;
    }
    let mut hits = Vec::new();
    for (ai, ad) in ADV.iter().enumerate() {
        // np.c(i): 다 한 발전 과제는 듣지 않는다
        if srv.players[i].adv12.done(ai) {
            continue;
        }
        for (ci, c) in ad.criteria.iter().enumerate() {
            if c.1 == trig && srv.players[i].adv12.got[ai][ci].is_none() && test(srv, &conds()[ai][ci]) {
                hits.push((ai, ci));
            }
        }
    }
    for (ai, ci) in hits {
        award(srv, i, ai, ci);
    }
}

// ───────── 조건 판정 (정품 조건 클래스의 a(…) 를 쓰는 키만) ─────────

/// ae MinMaxBounds: 숫자 = 그 값, {min, max}
fn range_ok(v: Option<&Value>, x: f64) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|n| (n - x).abs() < 1e-9),
        Some(Value::Object(o)) => o.get("min").and_then(Value::as_f64).is_none_or(|m| x >= m) && o.get("max").and_then(Value::as_f64).is_none_or(|m| x <= m),
        _ => false,
    }
}

fn strip(s: &str) -> &str {
    s.strip_prefix("minecraft:").unwrap_or(s)
}

/// 아는 키만 있는가 (모르는 키가 있으면 판정 못 함 → 거짓)
fn only(o: &Value, keys: &[&str]) -> bool {
    o.as_object().is_none_or(|m| m.keys().all(|k| keys.contains(&k.as_str())))
}

/// bp ItemPredicate.a(aip): item · data · count · durability
pub fn item_ok(c: &Value, it: &crate::proto::Item) -> bool {
    if !only(c, &["item", "data", "count", "durability"]) {
        return false;
    }
    if let Some(n) = c.get("item").and_then(Value::as_str) {
        let Some(r) = crate::block::item_by_name(strip(n)) else { return false };
        if r.id as i16 != it.id {
            return false;
        }
    }
    if let Some(d) = c.get("data").and_then(Value::as_i64) {
        if d != it.damage as i64 {
            return false;
        }
    }
    if !range_ok(c.get("count"), it.count as f64) {
        return false;
    }
    if c.get("durability").is_some() {
        let max = crate::block::item(it.id as i32).map(|r| r.max_damage as i32).unwrap_or(0);
        if !range_ok(c.get("durability"), (max - it.damage as i32) as f64) {
            return false;
        }
    }
    true
}

/// 조건에 맞춰 볼 엔티티 (1.12 등록 이름 + 자리 + 차원)
#[derive(Clone)]
pub struct Ent {
    pub name: Option<&'static str>,
    pub pos: (f64, f64, f64),
}

impl Ent {
    pub fn mob(m: &crate::mob::Mob) -> Ent {
        Ent { name: super::names::name_of_saved(&crate::mob::store::write(m)), pos: (m.b.pos.x, m.b.pos.y, m.b.pos.z) }
    }
}

/// bd? 1.12 bf DistancePredicate: x·y·z·horizontal·absolute
fn distance_ok(c: &Value, a: (f64, f64, f64), b: (f64, f64, f64)) -> bool {
    let (dx, dy, dz) = (a.0 - b.0, a.1 - b.1, a.2 - b.2);
    range_ok(c.get("x"), dx.abs())
        && range_ok(c.get("y"), dy.abs())
        && range_ok(c.get("z"), dz.abs())
        && range_ok(c.get("horizontal"), (dx * dx + dz * dz).sqrt())
        && range_ok(c.get("absolute"), (dx * dx + dy * dy + dz * dz).sqrt())
}

fn dim_name(d: i32) -> &'static str {
    match d {
        -1 => "the_nether",
        1 => "the_end",
        _ => "overworld",
    }
}

/// bg LocationPredicate.a(world, x, y, z): biome · feature · dimension
fn location_ok(srv: &Server, c: &Value, p: (f64, f64, f64)) -> bool {
    if !only(c, &["biome", "feature", "dimension"]) {
        return false;
    }
    if let Some(d) = c.get("dimension").and_then(Value::as_str) {
        if strip(d) != dim_name(srv.world.dim) {
            return false;
        }
    }
    let (x, y, z) = (p.0.floor() as i32, p.1.floor() as i32, p.2.floor() as i32);
    if let Some(b) = c.get("biome").and_then(Value::as_str) {
        let Some(id) = biome_id(strip(b)) else { return false };
        if !srv.world.is_loaded(x >> 4, z >> 4) || srv.world.chunks[&(x >> 4, z >> 4)].biome(x & 15, z & 15) != id {
            return false;
        }
    }
    if let Some(f) = c.get("feature").and_then(Value::as_str) {
        // ayu/ayp ChunkGenerator.a(world, String, et) isInsideStructure — 우리 생성기에 상자가 있는 것만
        let inside = match f {
            "Fortress" => srv.world.dim == -1 && srv.dims.here.hooks.in_fortress(x, y, z),
            "Stronghold" => srv.world.dim == 0 && srv.world.gen.inside_stronghold(x, y, z),
            _ => false,
        };
        if !inside {
            return false;
        }
    }
    true
}

/// bc EntityPredicate.a(oq, vg): type · distance · location
fn entity_ok(srv: &Server, i: usize, c: &Value, e: &Ent) -> bool {
    if !only(c, &["type", "distance", "location"]) {
        return false;
    }
    if let Some(t) = c.get("type").and_then(Value::as_str) {
        if e.name != Some(strip(t)) {
            return false;
        }
    }
    if let Some(d) = c.get("distance") {
        let p = &srv.players[i];
        if !distance_ok(d, (p.x, p.y, p.z), e.pos) {
            return false;
        }
    }
    if let Some(l) = c.get("location") {
        if !location_ok(srv, l, e.pos) {
            return false;
        }
    }
    true
}

/// 피해 근원 (bb DamageSourcePredicate 가 보는 것)
#[derive(Clone, Default)]
pub struct Dmg {
    pub projectile: bool,
    pub explosion: bool,
    pub fire: bool,
    pub magic: bool,
    /// 직접 맞힌 엔티티 1.12 이름 (화살 "arrow", 화염구 "fireball" …)
    pub direct: Option<&'static str>,
}

/// bb DamageSourcePredicate.a(oq, ur): is_projectile·is_explosion·is_fire·is_magic·direct_entity(type 만)
fn source_ok(c: &Value, d: &Dmg) -> bool {
    if !only(c, &["is_projectile", "is_explosion", "is_fire", "is_magic", "direct_entity"]) {
        return false;
    }
    let flag = |k: &str, v: bool| c.get(k).and_then(Value::as_bool).is_none_or(|w| w == v);
    if !(flag("is_projectile", d.projectile) && flag("is_explosion", d.explosion) && flag("is_fire", d.fire) && flag("is_magic", d.magic)) {
        return false;
    }
    if let Some(de) = c.get("direct_entity") {
        if !only(de, &["type"]) {
            return false;
        }
        if let Some(t) = de.get("type").and_then(Value::as_str) {
            if d.direct != Some(strip(t)) {
                return false;
            }
        }
    }
    true
}

/// ba DamagePredicate: type · blocked (dealt·taken 은 받은 값으로)
fn damage_ok(c: &Value, d: &Dmg, blocked: bool, amount: f32) -> bool {
    if !only(c, &["type", "blocked", "dealt", "taken"]) {
        return false;
    }
    if let Some(t) = c.get("type") {
        if !source_ok(t, d) {
            return false;
        }
    }
    c.get("blocked").and_then(Value::as_bool).is_none_or(|b| b == blocked) && range_ok(c.get("dealt"), amount as f64) && range_ok(c.get("taken"), amount as f64)
}

/// 1.12 생물군계 등록 이름 (정품 anh.t 의 a(번호, "이름", …))
pub fn biome_id(n: &str) -> Option<u8> {
    const B: &[(u8, &str)] = &[
        (0, "ocean"), (1, "plains"), (2, "desert"), (3, "extreme_hills"), (4, "forest"), (5, "taiga"), (6, "swampland"), (7, "river"), (8, "hell"), (9, "sky"),
        (10, "frozen_ocean"), (11, "frozen_river"), (12, "ice_flats"), (13, "ice_mountains"), (14, "mushroom_island"), (15, "mushroom_island_shore"), (16, "beaches"),
        (17, "desert_hills"), (18, "forest_hills"), (19, "taiga_hills"), (20, "smaller_extreme_hills"), (21, "jungle"), (22, "jungle_hills"), (23, "jungle_edge"),
        (24, "deep_ocean"), (25, "stone_beach"), (26, "cold_beach"), (27, "birch_forest"), (28, "birch_forest_hills"), (29, "roofed_forest"), (30, "taiga_cold"),
        (31, "taiga_cold_hills"), (32, "redwood_taiga"), (33, "redwood_taiga_hills"), (34, "extreme_hills_with_trees"), (35, "savanna"), (36, "savanna_rock"),
        (37, "mesa"), (38, "mesa_rock"), (39, "mesa_clear_rock"), (127, "void"), (129, "mutated_plains"), (130, "mutated_desert"), (131, "mutated_extreme_hills"),
        (132, "mutated_forest"), (133, "mutated_taiga"), (134, "mutated_swampland"), (140, "mutated_ice_flats"), (149, "mutated_jungle"), (151, "mutated_jungle_edge"),
        (155, "mutated_birch_forest"), (156, "mutated_birch_forest_hills"), (157, "mutated_roofed_forest"), (158, "mutated_taiga_cold"), (160, "mutated_redwood_taiga"),
        (161, "mutated_redwood_taiga_hills"), (162, "mutated_extreme_hills_with_trees"), (163, "mutated_savanna"), (164, "mutated_savanna_rock"), (165, "mutated_mesa"),
        (166, "mutated_mesa_rock"), (167, "mutated_mesa_clear_rock"),
    ];
    B.iter().find(|(_, s)| *s == n).map(|(k, _)| *k)
}

/// 1.12 효과 등록 이름 (uz MobEffects / va.a 의 "speed" …) → 번호
fn effect_id(n: &str) -> Option<i32> {
    const E: &[&str] = &[
        "speed", "slowness", "haste", "mining_fatigue", "strength", "instant_health", "instant_damage", "jump_boost", "nausea", "regeneration", "resistance",
        "fire_resistance", "water_breathing", "invisibility", "blindness", "night_vision", "hunger", "weakness", "poison", "wither", "health_boost", "absorption",
        "saturation", "glowing", "levitation", "luck", "unluck",
    ];
    E.iter().position(|s| *s == n).map(|k| k as i32 + 1)
}

fn block_name(id: u16) -> &'static str {
    crate::block::row(id).name
}

// ───────── 트리거별 (부르는 곳 = 정품 m.X.a(…) 자리) ─────────

/// m.b player_killed_entity (vg.a(vg, int, ur) onKillEntity → ao.a): entity · killing_blow
pub fn killed(srv: &mut Server, i: usize, e: Ent, blow: Dmg) {
    trigger(srv, i, "player_killed_entity", |s, c| {
        only(c, &["entity", "killing_blow"]) && c.get("entity").is_none_or(|x| entity_ok(s, i, x, &e)) && c.get("killing_blow").is_none_or(|x| source_ok(x, &blow))
    });
}

/// m.c entity_killed_player (oq.a(ur) onDeath): entity · killing_blow
pub fn killed_by(srv: &mut Server, i: usize, e: Option<Ent>, blow: Dmg) {
    trigger(srv, i, "entity_killed_player", |s, c| {
        only(c, &["entity", "killing_blow"])
            && c.get("entity").is_none_or(|x| e.as_ref().is_some_and(|e| entity_ok(s, i, x, e)))
            && c.get("killing_blow").is_none_or(|x| source_ok(x, &blow))
    });
}

/// m.B player_hurt_entity (vp.a(ur,float) 에서 공격자가 플레이어): damage · entity
pub fn hurt_entity(srv: &mut Server, i: usize, e: Ent, d: Dmg, amount: f32) {
    trigger(srv, i, "player_hurt_entity", |s, c| {
        only(c, &["damage", "entity"]) && c.get("damage").is_none_or(|x| damage_ok(x, &d, false, amount)) && c.get("entity").is_none_or(|x| entity_ok(s, i, x, &e))
    });
}

/// m.A entity_hurt_player (oq.a(ur,float)): damage (blocked = 방패로 막음)
pub fn hurt_player(srv: &mut Server, i: usize, d: Dmg, amount: f32, blocked: bool) {
    trigger(srv, i, "entity_hurt_player", |_, c| only(c, &["damage"]) && c.get("damage").is_none_or(|x| damage_ok(x, &d, blocked, amount)));
}

/// 조건 없는 트리거 (slept_in_bed 는 위치 조건이 있을 수 있다 — 표시 있는 것엔 없음)
pub fn simple(srv: &mut Server, i: usize, trig: &str) {
    let pos = (srv.players.get(i).map(|p| (p.x, p.y, p.z))).unwrap_or_default();
    trigger(srv, i, trig, |s, c| {
        only(c, &["location"]) && c.get("location").is_none_or(|l| location_ok(s, l, pos))
    });
}

/// m.y summoned_entity (철 골렘·위더·엔더 드래곤 만들기): entity
pub fn summoned(srv: &mut Server, i: usize, e: Ent) {
    trigger(srv, i, "summoned_entity", |s, c| only(c, &["entity"]) && c.get("entity").is_none_or(|x| entity_ok(s, i, x, &e)));
}

/// m.n bred_animals (xf.e EntityAIMate.spawnBaby): parent · partner · child
pub fn bred(srv: &mut Server, i: usize, parent: Ent, partner: Ent, child: Ent) {
    trigger(srv, i, "bred_animals", |s, c| {
        only(c, &["parent", "partner", "child"])
            && c.get("parent").is_none_or(|x| entity_ok(s, i, x, &parent))
            && c.get("partner").is_none_or(|x| entity_ok(s, i, x, &partner))
            && c.get("child").is_none_or(|x| entity_ok(s, i, x, &child))
    });
}

/// m.x tame_animal: entity
pub fn tamed(srv: &mut Server, i: usize, e: Ent) {
    trigger(srv, i, "tame_animal", |s, c| only(c, &["entity"]) && c.get("entity").is_none_or(|x| entity_ok(s, i, x, &e)));
}

/// m.w? consume_item (aip.a(amu, vp) onItemUseFinish): item
pub fn consumed(srv: &mut Server, i: usize, it: &crate::proto::Item) {
    trigger(srv, i, "consume_item", |_, c| only(c, &["item"]) && c.get("item").is_none_or(|x| item_ok(x, it)));
}

/// m.? placed_block (ItemBlock·ItemSeeds 놓기): block (상태·위치·아이템 조건은 못 봄)
pub fn placed(srv: &mut Server, i: usize, block: u16) {
    trigger(srv, i, "placed_block", |_, c| only(c, &["block"]) && c.get("block").and_then(Value::as_str).is_none_or(|b| strip(b) == block_name(block)));
}

/// m.i enchanted_item (aed.a(aip, int) onEnchant): item · levels
pub fn enchanted(srv: &mut Server, i: usize, it: &crate::proto::Item, levels: i32) {
    trigger(srv, i, "enchanted_item", |_, c| only(c, &["item", "levels"]) && c.get("item").is_none_or(|x| item_ok(x, it)) && range_ok(c.get("levels"), levels as f64));
}

/// m.? villager_trade: item · villager
pub fn traded(srv: &mut Server, i: usize, it: &crate::proto::Item) {
    trigger(srv, i, "villager_trade", |_, c| only(c, &["item"]) && c.get("item").is_none_or(|x| item_ok(x, it)));
}

/// m.? used_totem (vp.e(ur) 토템): item
pub fn used_totem(srv: &mut Server, i: usize, it: &crate::proto::Item) {
    trigger(srv, i, "used_totem", |_, c| only(c, &["item"]) && c.get("item").is_none_or(|x| item_ok(x, it)));
}

/// m.? construct_beacon (avh 피라미드 갱신 — 둘레 플레이어): level
pub fn beacon(srv: &mut Server, i: usize, level: i32) {
    trigger(srv, i, "construct_beacon", |_, c| only(c, &["level"]) && range_ok(c.get("level"), level as f64));
}

/// m.? brewed_potion (양조대 결과 꺼내기): potion 은 못 봄
pub fn brewed(srv: &mut Server, i: usize) {
    trigger(srv, i, "brewed_potion", |_, c| only(c, &[]));
}

/// m.? item_durability_changed (aip.a(int, Random, oq) attemptDamageItem): item · durability · delta
pub fn durability(srv: &mut Server, i: usize, it: &crate::proto::Item, left: i32, delta: i32) {
    trigger(srv, i, "item_durability_changed", |_, c| {
        if !only(c, &["item", "durability", "delta"]) {
            return false;
        }
        let item_ok_ = c.get("item").is_none_or(|x| {
            // 조건의 item 은 깨지기 전 아이템으로 (durability 는 따로 본다)
            let mut x2 = x.clone();
            if let Some(o) = x2.as_object_mut() {
                o.remove("durability");
            }
            item_ok(&x2, it)
        });
        item_ok_ && range_ok(c.get("durability"), left as f64) && range_ok(c.get("delta"), delta as f64)
    });
}

/// `enchant::damage_item` 호출 뒤 `item_durability_changed` 트리거를 발사하는 보조 함수
pub fn on_item_damaged(srv: &mut Server, i: usize, before: &crate::proto::Item, after_damage: i16) {
    let delta = after_damage as i32 - before.damage as i32;
    if delta <= 0 {
        return;
    }
    let max = crate::block::item(before.id as i32).map(|r| r.max_damage).unwrap_or(0);
    if max <= 0 {
        return;
    }
    let left = max - after_damage as i32;
    durability(srv, i, before, left, delta);
}

/// m.? cured_zombie_villager (zombie villager 치료 끝): zombie · villager (조건 없는 것만)
pub fn cured(srv: &mut Server, i: usize) {
    trigger(srv, i, "cured_zombie_villager", |_, c| only(c, &[]));
}

/// m.? enter_block (vg 이 블록 안에 들어감 — 끝 관문 순간이동): block
pub fn entered_block(srv: &mut Server, i: usize, block: u16) {
    trigger(srv, i, "enter_block", |_, c| only(c, &["block"]) && c.get("block").and_then(Value::as_str).is_none_or(|b| strip(b) == block_name(block)));
}

/// 차원이 바뀌는 순간 (oq.b(int) changeDimension): changed_dimension + nether_travel 자리 기억
pub fn changed_dim(srv: &mut Server, i: usize, from: i32, to: i32) {
    if !on(srv) || i >= srv.players.len() {
        return;
    }
    let p = &srv.players[i];
    let pos = (p.x, p.y, p.z);
    // oq.b: 겉세계 → 네더면 cr = 지금 자리, 네더 → 겉세계면 nether_travel(cr) 후 지움
    if from == 0 && to == -1 {
        srv.players[i].adv12.nether_from = Some(pos);
    }
    trigger(srv, i, "changed_dimension", |_, c| {
        only(c, &["from", "to"])
            && c.get("from").and_then(Value::as_str).is_none_or(|d| strip(d) == dim_name(from))
            && c.get("to").and_then(Value::as_str).is_none_or(|d| strip(d) == dim_name(to))
    });
}

/// 겉세계로 돌아온 뒤 자리가 정해지면 (oq.b 끝): nether_travel — 들어간 자리와의 거리
pub fn arrived(srv: &mut Server, i: usize) {
    if !on(srv) || i >= srv.players.len() || srv.world.dim != 0 {
        return;
    }
    let Some(from) = srv.players[i].adv12.nether_from.take() else { return };
    let p = &srv.players[i];
    let now = (p.x, p.y, p.z);
    trigger(srv, i, "nether_travel", |_, c| only(c, &["entered", "exited", "distance"]) && c.get("distance").is_none_or(|d| distance_ok(d, from, now)) && c.get("entered").is_none() && c.get("exited").is_none());
}

/// 효과 번호 집합 해시
fn eff_sig(srv: &Server, i: usize) -> (u64, Vec<i32>) {
    let mut ids: Vec<i32> = crate::potion::active(srv, i).iter().map(|e| e.id).collect();
    ids.sort();
    let mut h: u64 = 0xcbf29ce484222325;
    for id in &ids {
        h = (h ^ *id as u64).wrapping_mul(0x100000001b3);
    }
    (h, ids)
}

// ───────── 대기열: 서버를 못 빌리는 자리(몹 틱 Fx 안 등)에서 쌓고 advance::tick 앞에서 푼다 ─────────

/// 누구에게
pub enum Who {
    Eid(i32),
    Uuid(u128),
    /// 그 상자 안 플레이어 모두 (위더·철 골렘 만들기 — 정품 aat/arc.a: 둘레 상자 안 oq)
    Box((f64, f64, f64), (f64, f64, f64)),
}

pub enum Ev {
    Killed(Ent, Dmg),
    Summoned(Ent),
    Bred(Ent, Ent, Ent),
    Tamed(Ent),
    Simple(&'static str),
    Beacon(i32),
}

thread_local! {
    static QUEUE: std::cell::RefCell<Vec<(Who, Ev)>> = const { std::cell::RefCell::new(Vec::new()) };
}

thread_local! {
    /// adu.bx? conversionStarter: 좀비 주민 eid → 치료를 시작한 플레이어 (정품은 ConversionPlayer NBT 로 저장 — 여기는 메모리만, 미확인)
    static CURE: std::cell::RefCell<std::collections::HashMap<i32, u128>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

pub fn cure_started(eid: i32, who: u128) {
    CURE.with(|c| c.borrow_mut().insert(eid, who));
}

pub fn cure_starter(eid: i32) -> Option<u128> {
    CURE.with(|c| c.borrow_mut().remove(&eid))
}

pub fn queue(w: Who, e: Ev) {
    QUEUE.with(|q| q.borrow_mut().push((w, e)));
}

fn drain(srv: &mut Server) {
    let items = QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()));
    for (w, e) in items {
        let idx: Vec<usize> = match w {
            Who::Eid(eid) => srv.players.iter().position(|p| p.eid == eid).into_iter().collect(),
            Who::Uuid(u) => srv.players.iter().position(|p| p.uuid == u).into_iter().collect(),
            Who::Box(a, b) => (0..srv.players.len())
                .filter(|&i| {
                    let p = &srv.players[i];
                    p.x >= a.0 && p.x <= b.0 && p.y >= a.1 && p.y <= b.1 && p.z >= a.2 && p.z <= b.2
                })
                .collect(),
        };
        for i in idx {
            match &e {
                Ev::Killed(ent, d) => killed(srv, i, ent.clone(), d.clone()),
                Ev::Summoned(ent) => summoned(srv, i, ent.clone()),
                Ev::Bred(a, b, c) => bred(srv, i, a.clone(), b.clone(), c.clone()),
                Ev::Tamed(ent) => tamed(srv, i, ent.clone()),
                Ev::Simple(t) => simple(srv, i, t),
                Ev::Beacon(l) => beacon(srv, i, *l),
            }
        }
    }
}

/// tick::hurt_ex 끝 (vp.a(ur, float) 의 m.A entity_hurt_player · 죽으면 oq.a(ur) 의 m.c entity_killed_player)
pub fn player_hurt(srv: &mut Server, i: usize, src: Option<super::shield::Src>, death_json: &str, amount: f32, blocked: bool, dead: bool) {
    if !on(srv) {
        return;
    }
    let d = Dmg {
        projectile: src.is_some_and(|s| s.projectile),
        explosion: death_json.contains("death.attack.explosion"),
        fire: ["death.attack.inFire", "death.attack.onFire", "death.attack.lava"].iter().any(|k| death_json.contains(k)),
        magic: death_json.contains("death.attack.magic") || death_json.contains("death.attack.indirectMagic"),
        direct: None,
    };
    hurt_player(srv, i, d.clone(), amount, blocked);
    if dead {
        let killer = match src.map(|s| s.attacker) {
            Some(super::shield::Attacker::Mob(eid)) => srv.mobs.list.iter().find(|m| m.eid == eid).map(Ent::mob),
            Some(super::shield::Attacker::Player(j)) if j < srv.players.len() => {
                let p = &srv.players[j];
                Some(Ent { name: Some("player"), pos: (p.x, p.y, p.z) })
            }
            _ => None,
        };
        killed_by(srv, i, killer, d);
    }
}

/// 차원 틱 끝 (dim::tick_here): 조건 검사 → oq.k_ 의 np.b(oq)
pub fn tick(srv: &mut Server) {
    if !on(srv) {
        QUEUE.with(|q| q.borrow_mut().clear());
        return;
    }
    drain(srv);
    let dim = srv.world.dim;
    for i in 0..srv.players.len() {
        if !srv.players[i].joined || !srv.players[i].adv12.on {
            continue;
        }
        // inventory_changed (zp)
        let sig = inv_sig(&srv.players[i].inv);
        let inv_changed = srv.players[i].adv12.inv_sig.is_some_and(|s| s != sig);
        srv.players[i].adv12.inv_sig = Some(sig);
        if inv_changed {
            trigger(srv, i, "inventory_changed", |s, c| {
                let inv = &s.players[i].inv;
                only(c, &["items", "slots"])
                    && c.get("slots").is_none_or(|sl| slots_ok(inv, sl))
                    && c.get("items").and_then(Value::as_array).is_none_or(|items| {
                        items.iter().all(|want| inv.main.iter().chain(inv.armor.iter()).chain(std::iter::once(&inv.offhand)).any(|s| s.as_ref().is_some_and(|it| item_ok(want, it))))
                    })
            });
        }
        // 차원 (dim.rs 의 이동이 changed_dim 을 부르지 않은 경우의 안전장치 — 처음 접속은 제외)
        let last = srv.players[i].adv12.last_dim;
        srv.players[i].adv12.last_dim = Some(dim);
        if let Some(d) = last.filter(|&d| d != dim) {
            changed_dim(srv, i, d, dim);
            arrived(srv, i);
        }
        // effects_changed (z): 효과 집합이 바뀌면
        let (es, ids) = eff_sig(srv, i);
        if srv.players[i].adv12.eff_sig.is_some_and(|s| s != es) {
            trigger(srv, i, "effects_changed", |_, c| {
                only(c, &["effects"])
                    && c.get("effects").and_then(Value::as_object).is_none_or(|m| m.iter().all(|(k, v)| only(v, &[]) && effect_id(strip(k)).is_some_and(|id| ids.contains(&id))))
            });
        }
        srv.players[i].adv12.eff_sig = Some(es);
        // levitation (m.t ap): 공중부양이 걸린 자리에서 위로 간 거리
        let lev = crate::potion::has(srv, i, 25);
        let p = &srv.players[i];
        let here = (p.x, p.y, p.z);
        match (lev, srv.players[i].adv12.lev_start) {
            (true, None) => srv.players[i].adv12.lev_start = Some(here),
            (true, Some(st)) => {
                trigger(srv, i, "levitation", |_, c| {
                    only(c, &["distance", "duration"]) && c.get("duration").is_none() && c.get("distance").is_none_or(|d| {
                        // ap.a: y 는 부호 있는 위쪽 거리
                        let up = here.1 - st.1;
                        distance_ok(&{
                            let mut d2 = d.clone();
                            if let Some(o) = d2.as_object_mut() {
                                o.remove("y");
                            }
                            d2
                        }, st, here) && range_ok(d.get("y"), up)
                    })
                });
            }
            (false, Some(_)) => srv.players[i].adv12.lev_start = None,
            _ => {}
        }
        // location (oq.k_: T % 20 == 0)
        if srv.players[i].ticks_existed % 20 == 0 {
            simple_location(srv, i);
        }
    }
    for i in 0..srv.players.len() {
        if srv.players[i].adv12.on {
            if let Some(o) = srv.players[i].adv12.flush() {
                srv.players[i].conn.send(super::wire::raw12(o));
            }
        }
    }
}

/// ---- isrv12c ---- al.b.a(aec): slots {occupied · full · empty} — aec 41칸(가방 36 · 갑옷 4 · 보조손) 을 센다. full = 개수 ≥ 최대 쌓기
pub(crate) fn slots_ok(inv: &crate::inventory::Inventory, sl: &Value) -> bool {
    if !only(sl, &["occupied", "full", "empty"]) {
        return false;
    }
    let (mut full, mut empty, mut occ) = (0, 0, 0);
    for s in inv.main.iter().chain(inv.armor.iter()).chain(std::iter::once(&inv.offhand)) {
        match s {
            None => empty += 1,
            Some(it) => {
                occ += 1;
                if it.count as i32 >= it.max_stack() {
                    full += 1;
                }
            }
        }
    }
    range_ok(sl.get("full"), full as f64) && range_ok(sl.get("empty"), empty as f64) && range_ok(sl.get("occupied"), occ as f64)
}

/// m.o location: 조건은 bg LocationPredicate 하나
fn simple_location(srv: &mut Server, i: usize) {
    let p = &srv.players[i];
    let pos = (p.x, p.y, p.z);
    trigger(srv, i, "location", |s, c| location_ok(s, c, pos));
}

/// 인벤토리 지문. 정품은 컨테이너 리스너(lf.a(afr, int, aip) sendSlotContents)가 바뀐 칸을 보낼 때 inventory_changed 를 부르는데,
/// 여기는 인벤토리를 바꾸는 자리가 스무 파일 넘게 흩어져 있고 보내는 길(send_slot·send_inventory·창 패킷)도 제각각이라
/// 틱마다 지문을 비교한다 — 「지난 틱 뒤로 뭔가 바뀜」이 정품 리스너와 같은 결과. 자리마다 표시하는 방식으로 바꾸려면 그 109 자리를 한 길로 모은 뒤에.
fn inv_sig(inv: &crate::inventory::Inventory) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for s in inv.main.iter().chain(inv.armor.iter()).chain(std::iter::once(&inv.offhand)) {
        let v = s.as_ref().map(|it| (it.id as u64) << 24 | (it.count as u8 as u64) << 16 | it.damage as u16 as u64).unwrap_or(u64::MAX);
        h = (h ^ v).wrapping_mul(0x100000001b3);
    }
    h
}

/// np.a(i,String) 의 hp("chat.type.advancement." + 틀 이름, 플레이어 이름, i.h) — i.h = "[" (틀 색) + 제목(호버: 제목(틀 색) "\n" 설명) + "]"
pub fn announce_json(srv: &Server, i: usize, ai: usize) -> String {
    let Some(d) = ADV[ai].disp.as_ref() else { return String::new() };
    let (frame, color) = match d.frame {
        1 => ("challenge", "dark_purple"),
        2 => ("goal", "green"),
        _ => ("task", "green"),
    };
    let title: Value = serde_json::from_str(d.title).unwrap_or(Value::Null);
    let desc: Value = serde_json::from_str(d.desc).unwrap_or(Value::Null);
    let mut ht = title.clone();
    ht["color"] = Value::String(color.into());
    let hover = serde_json::json!({"text": "", "extra": [ht, "\n", desc]});
    let mut t = title;
    t["hoverEvent"] = serde_json::json!({"action": "show_text", "value": hover});
    let comp = serde_json::json!({"text": "[", "color": color, "extra": [t, "]"]});
    serde_json::json!({"translate": format!("chat.type.advancement.{frame}"), "with": [crate::cmd_tr::player_display(srv, i), comp]}).to_string()
}

// ───────── /advancement (br CommandAdvancement) ─────────

/// br.b: only · through(부모+자손) · from(자손) · until(부모) · everything
fn modes(m: &str) -> Option<(bool, bool)> {
    Some(match m {
        "only" => (false, false),
        "through" => (true, true),
        "from" => (false, true),
        "until" => (true, false),
        _ => return None,
    })
}

/// br.a: grant → np.a 모든 남은 조건 (이미 다 했으면 거짓), revoke → np.b 받은 조건 모두 (진행이 없으면 거짓)
fn apply_one(srv: &mut Server, t: usize, ai: usize, grant: bool) -> bool {
    if grant {
        if srv.players[t].adv12.done(ai) {
            return false;
        }
        for ci in 0..ADV[ai].criteria.len() {
            award(srv, t, ai, ci);
        }
        true
    } else {
        if !srv.players[t].adv12.any(ai) {
            return false;
        }
        for ci in 0..ADV[ai].criteria.len() {
            srv.players[t].adv12.revoke(ai, ci);
        }
        true
    }
}

fn adv_id(ai: usize) -> Value {
    crate::cmd_tr::s(format!("minecraft:{}", ADV[ai].key))
}

/// br.a(MinecraftServer, bn, String[])
pub fn command(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    use crate::cmd_tr::{err, ok, s, usage};
    if a.is_empty() {
        return vec![usage("commands.advancement.usage")];
    }
    let act = match a[0] {
        "grant" => Some(true),
        "revoke" => Some(false),
        _ => None,
    };
    // br.a(MinecraftServer, String): 없으면 advancementNotFound (nf 는 minecraft: 를 붙인다)
    let find = |n: &str| index(n).ok_or_else(|| err("commands.advancement.advancementNotFound", &[s(n)]));
    if let Some(grant) = act {
        let d = if grant { "commands.advancement.grant" } else { "commands.advancement.revoke" };
        if a.len() < 3 {
            return vec![usage(&format!("{d}.usage"))];
        }
        let t = match crate::cmd_sel::one_player(srv, me, src, a[1]) {
            Ok(t) => t,
            Err(e) => return vec![e],
        };
        let name = srv.players[t].name.clone();
        if a[2] == "everything" {
            if a.len() != 3 {
                return vec![usage(&format!("{d}.everything.usage"))];
            }
            let n = (0..ADV.len()).filter(|&ai| apply_one(srv, t, ai, grant)).count();
            if n == 0 {
                return vec![err(&format!("{d}.everything.failed"), &[s(&name)])];
            }
            return vec![ok(&format!("{d}.everything.success"), &[s(&name), s(n)])];
        }
        let Some((up, down)) = modes(a[2]) else { return vec![usage(&format!("{d}.usage"))] };
        if a.len() < 4 {
            return vec![usage(&format!("{d}.{}.usage", a[2]))];
        }
        let ai = match find(a[3]) {
            Ok(x) => x,
            Err(e) => return vec![e],
        };
        if a[2] == "only" && a.len() == 5 {
            let Some(ci) = crit_index(ai, a[4]) else {
                return vec![err("commands.advancement.criterionNotFound", &[adv_id(ai), s(a[4])])];
            };
            let did = if grant { award(srv, t, ai, ci) } else { srv.players[t].adv12.revoke(ai, ci) };
            if !did {
                return vec![err(&format!("{d}.criterion.failed"), &[adv_id(ai), s(&name), s(a[4])])];
            }
            return vec![ok(&format!("{d}.criterion.success"), &[adv_id(ai), s(&name), s(a[4])])];
        }
        if a.len() != 4 {
            return vec![usage(&format!("{d}.{}.usage", a[2]))];
        }
        // br.a(i, br.b): 부모들(가까운 것부터) → 자신 → 자손(깊이 우선, 자식 순서)
        let mut list = Vec::new();
        if up {
            let mut p = ADV[ai].parent;
            while let Some(x) = p {
                list.push(x);
                p = ADV[x].parent;
            }
        }
        list.push(ai);
        if down {
            fn walk(x: usize, out: &mut Vec<usize>) {
                for c in children(x) {
                    out.push(c);
                    walk(c, out);
                }
            }
            walk(ai, &mut list);
        }
        let n = list.into_iter().filter(|&x| apply_one(srv, t, x, grant)).count();
        if n == 0 {
            return vec![err(&format!("{d}.{}.failed", a[2]), &[adv_id(ai), s(&name)])];
        }
        return vec![ok(&format!("{d}.{}.success", a[2]), &[adv_id(ai), s(&name), s(n)])];
    }
    if a[0] != "test" {
        return vec![usage("commands.advancement.usage")];
    }
    if a.len() != 3 && a.len() != 4 {
        return vec![usage("commands.advancement.test.usage")];
    }
    let t = match crate::cmd_sel::one_player(srv, me, src, a[1]) {
        Ok(t) => t,
        Err(e) => return vec![e],
    };
    let ai = match find(a[2]) {
        Ok(x) => x,
        Err(e) => return vec![e],
    };
    let name = srv.players[t].name.clone();
    if a.len() == 3 {
        if !srv.players[t].adv12.done(ai) {
            return vec![err("commands.advancement.test.advancement.notDone", &[s(&name), adv_id(ai)])];
        }
        return vec![ok("commands.advancement.test.advancement.success", &[s(&name), adv_id(ai)])];
    }
    let Some(ci) = crit_index(ai, a[3]) else {
        return vec![err("commands.advancement.criterionNotFound", &[adv_id(ai), s(a[3])])];
    };
    if srv.players[t].adv12.got[ai][ci].is_none() {
        return vec![err("commands.advancement.test.criterion.notDone", &[s(&name), adv_id(ai), s(a[3])])];
    }
    vec![ok("commands.advancement.test.criterion.success", &[s(&name), adv_id(ai), s(a[3])])]
}

/// C2S 0x19 (ext::ADV_TAB): 0 = 탭 열기 + 키, 1 = 화면 닫기
pub fn seen(srv: &mut Server, i: usize, action: i32, tab: Option<String>) {
    if action == 0 {
        if let Some(o) = srv.players[i].adv12.select_tab(tab.as_deref()) {
            srv.players[i].conn.send(super::wire::raw12(o));
        }
    }
}

#[cfg(test)]
#[path = "advance_tests.rs"]
mod tests;
