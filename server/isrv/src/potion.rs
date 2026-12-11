//! 물약 효과 (정품 pf PotionEffect, pe Potion.a performEffect / a(int,int) isReady, pd 즉시 효과, pr.bi updatePotionEffects,
//! pr.c(pf) addPotionEffect, aai ItemPotion 마시기, 우유 aaj). 양조 결과·효과 목록은 data/magic189.json (정품 abe 로 뽑은 표).
//! S1D 효과 / S1E 효과 끝. 저장은 플레이어 NBT ActiveEffects (Player.extra 에 그대로 써 둠).
//! 힘·나약함은 items::player_attack_damage 가 공격력 속성으로 계산, 흡수(22)는 Player.absorption (attr_apply/attr_remove).
//! 정품과 다른 점: 속도·체력 신장 같은 나머지 속성(attribute) 효과는 서버 계산에 아직 안 들어감 (클라 표시만), 머리 위 물약 색(메타 7·8) 안 보냄,
//! 투척 물약(aai.f: meta & 16384)은 potion_entity::throw_player 로 던진다. 몹의 효과는 mob/effects.rs.

use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use crate::server::Server;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub id: i32,
    pub amp: i32,
    pub dur: i32,
    pub ambient: bool,
    pub particles: bool,
}

pub struct Brew {
    /// 재료 식 순서 (ingredient_order) 별 다음 meta
    pub next: Vec<i32>,
    /// None = 정품 null (효과 없음)
    pub fx: Option<Vec<(i32, i32, i32)>>,
}

pub struct Tables {
    pub potions: HashMap<i32, Brew>,
    /// (아이템, meta 또는 아무거나) → 식 번호
    pub ingredients: Vec<(i16, Option<i16>, usize)>,
}

pub fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let v: &Value = &crate::enchant::tables189().json;
        let order: Vec<String> = v["ingredient_order"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect();
        let ingredients = v["ingredients"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| {
                let k = order.iter().position(|o| o == g["str"].as_str().unwrap()).unwrap();
                let meta = if g["any_meta"].as_bool().unwrap() { None } else { Some(g["meta"].as_i64().unwrap() as i16) };
                (g["id"].as_i64().unwrap() as i16, meta, k)
            })
            .collect();
        let potions = v["potions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let next = p["next"].as_array().unwrap().iter().map(|n| n.as_i64().unwrap() as i32).collect();
                let fx = p["fx"].as_array().map(|a| a.iter().map(|e| (e[0].as_i64().unwrap() as i32, e[1].as_i64().unwrap() as i32, e[2].as_i64().unwrap() as i32)).collect());
                (p["meta"].as_i64().unwrap() as i32, Brew { next, fx })
            })
            .collect();
        Tables { potions, ingredients }
    })
}

/// zw.l(zx) isPotionIngredient → 식 번호
pub fn ingredient(it: &Item) -> Option<usize> {
    tables().ingredients.iter().find(|(id, m, _)| *id == it.id && m.is_none_or(|m| m == it.damage)).map(|x| x.2)
}

/// akx.c(int, zx) → abe.a(meta, 식). 표에 없는 meta 는 미확인 (그대로 둠)
pub fn brew_result(meta: i32, ing: usize) -> i32 {
    tables().potions.get(&meta).map(|b| b.next[ing]).unwrap_or(meta)
}

/// aai.e(int) getEffects(meta). 표 밖 meta 는 None (미확인)
pub fn effects_of_meta(meta: i32) -> Option<Vec<(i32, i32, i32)>> {
    tables().potions.get(&meta).and_then(|b| b.fx.clone())
}

/// aai.h(zx): CustomPotionEffects 가 있으면 그것
pub fn effects_of(it: &Item) -> Vec<Effect> {
    if let Some(t) = &it.tag {
        if let Some(Tag::List(_, l)) = t.get("CustomPotionEffects") {
            return l.iter().filter_map(|e| e.compound()).filter_map(from_nbt).collect();
        }
    }
    effects_of_meta(it.damage as i32).unwrap_or_default().into_iter().map(|(id, amp, dur)| Effect { id, amp, dur, ambient: false, particles: true }).collect()
}

/// aai.f(int) isSplash
pub fn is_splash(meta: i32) -> bool {
    meta & 16384 != 0
}

pub(crate) fn from_nbt(c: &Compound) -> Option<Effect> {
    let id = c.int("Id") as i32 & 255;
    // ---- s1122 ---- 1.9 이후 서버는 uz 24..=27 (발광·공중부양·행운·불운), 1.16.5 는 apw 28..=32 (느린 낙하·전달체·돌고래·나쁜 징조·마을의 영웅) 도 — 1.8.9 서버는 그대로 1..=23
    let max = if crate::flat::on() { 32 } else if crate::ver::current().v19() { 27 } else { 23 };
    if !(1..=max).contains(&id) {
        return None;
    }
    let particles = !c.has("ShowParticles") || c.int("ShowParticles") != 0;
    Some(Effect { id, amp: c.int("Amplifier") as i8 as i32, dur: c.int("Duration") as i32, ambient: c.int("Ambient") != 0, particles })
}

pub(crate) fn to_nbt(e: &Effect) -> Tag {
    Tag::Compound(Compound(vec![
        ("Id".into(), Tag::Byte(e.id as i8)),
        ("Amplifier".into(), Tag::Byte(e.amp as i8)),
        ("Duration".into(), Tag::Int(e.dur)),
        ("Ambient".into(), Tag::Byte(e.ambient as i8)),
        ("ShowParticles".into(), Tag::Byte(e.particles as i8)),
    ]))
}

thread_local! {
    /// eid → (효과 id → 효과). 정품 pr.g 는 HashMap<Integer, pf> — id 순서로 돌게 BTreeMap (작은 id 는 HashMap 도 같은 순서)
    static FX: RefCell<HashMap<i32, BTreeMap<i32, Effect>>> = RefCell::new(HashMap::new());
}

fn load(srv: &Server, i: usize) {
    let p = &srv.players[i];
    FX.with(|m| {
        let mut m = m.borrow_mut();
        m.entry(p.eid).or_insert_with(|| {
            let mut b = BTreeMap::new();
            if let Some(Tag::List(_, l)) = p.extra.get("ActiveEffects") {
                for e in l.iter().filter_map(|e| e.compound()).filter_map(from_nbt) {
                    b.insert(e.id, e);
                }
            }
            b
        });
    });
}

fn store(srv: &mut Server, i: usize) {
    let eid = srv.players[i].eid;
    let list: Vec<Tag> = FX.with(|m| m.borrow().get(&eid).map(|b| b.values().map(to_nbt).collect()).unwrap_or_default());
    let p = &mut srv.players[i];
    if list.is_empty() {
        p.extra.0.retain(|(k, _)| k != "ActiveEffects");
    } else {
        p.extra.set("ActiveEffects", Tag::List(10, list));
    }
}

/// ---- isrv12c ---- 시험용: eid 에 효과를 바로 넣는다
#[cfg(test)]
pub fn test_set(eid: i32, id: i32, amp: i32) {
    FX.with(|m| m.borrow_mut().entry(eid).or_default().insert(id, Effect { id, amp, dur: 100, ambient: false, particles: true }));
}

/// 몹 레인·명령이 쓰는 조회: 그 효과 세기 (없으면 None)
pub fn amplifier(eid: i32, id: i32) -> Option<i32> {
    FX.with(|m| m.borrow().get(&eid).and_then(|b| b.get(&id)).map(|e| e.amp))
}

/// 플레이어가 그 효과를 받고 있나 (NBT 에서 처음 읽기 포함)
pub fn has(srv: &Server, i: usize, id: i32) -> bool {
    load(srv, i);
    amplifier(srv.players[i].eid, id).is_some()
}

pub fn active(srv: &Server, i: usize) -> Vec<Effect> {
    load(srv, i);
    FX.with(|m| m.borrow().get(&srv.players[i].eid).map(|b| b.values().cloned().collect()).unwrap_or_default())
}

fn send_effect(srv: &Server, i: usize, e: &Effect) {
    let mut o = Out::id(0x1D);
    o.varint(srv.players[i].eid).i8(e.id as i8).i8(e.amp as i8).varint(e.dur.min(32767)).bool(!e.particles);
    srv.players[i].conn.send(o);
}

fn send_remove(srv: &Server, i: usize, id: i32) {
    let mut o = Out::id(0x1E);
    o.varint(srv.players[i].eid).i8(id as i8);
    srv.players[i].conn.send(o);
}

/// pr.c(pf) addPotionEffect (+ pf.a(pf) combine). 즉시 효과도 여기 들어갔다가 다음 틱에 한 번 듣는다 (정품과 같음)
pub fn add(srv: &mut Server, i: usize, e: Effect) {
    load(srv, i);
    let eid = srv.players[i].eid;
    let mut combined = false;
    let now = FX.with(|m| {
        let mut m = m.borrow_mut();
        let b = m.get_mut(&eid).unwrap();
        match b.get_mut(&e.id) {
            Some(h) => {
                combined = true;
                if e.amp > h.amp {
                    h.amp = e.amp;
                    h.dur = e.dur;
                } else if e.amp == h.amp && h.dur < e.dur {
                    h.dur = e.dur;
                } else if !e.ambient && h.ambient {
                    h.ambient = e.ambient;
                }
                h.particles = e.particles;
                h.clone()
            }
            None => {
                b.insert(e.id, e.clone());
                e.clone()
            }
        }
    });
    // pr.c(pf): 있던 것과 합치면 a(pf, true) onChangedPotionEffect = 수정자 빼고(pe.a) 다시 넣기(pe.b) — 합친 세기로,
    // 새 것이면 a(pf) onNewPotionEffect = 넣기(pe.b)
    if combined {
        attr_remove(srv, i, now.id, now.amp);
    }
    attr_apply(srv, i, now.id, now.amp);
    send_effect(srv, i, &now);
    store(srv, i);
}

/// pe.b(pr, qf, int) applyAttributesModifiersToEntity: 신속·구속(1·2), 체력 신장(21), 흡수(22)
fn attr_apply(srv: &mut Server, i: usize, id: i32, amp: i32) {
    // pe.b: 신속(1)·구속(2) movementSpeed 수정자 빼고 넣기 → qh.f dirty (값은 attr_sync 가 물약 표에서 만든다)
    if id == 1 || id == 2 {
        crate::attr_sync::mark(srv, i, crate::attr_sync::MOVE_SPEED);
    }
    if id == 21 {
        crate::attr_sync::mark(srv, i, crate::attr_sync::MAX_HEALTH);
    }
    if id == 22 {
        let p = &mut srv.players[i];
        // wn.m(float): 0 보다 작으면 0 (DataWatcher 17)
        p.absorption = (p.absorption + (4 * (amp + 1)) as f32).max(0.0);
    }
}

/// pe.a(pr, qf, int) removeAttributesModifiersFromEntity: 신속·구속(1·2), 체력 신장(21), 흡수(22)
fn attr_remove(srv: &mut Server, i: usize, id: i32, amp: i32) {
    // pe.a: movementSpeed 수정자 빼기 → qh.c → f() dirty
    if id == 1 || id == 2 {
        crate::attr_sync::mark(srv, i, crate::attr_sync::MOVE_SPEED);
    }
    if id == 21 {
        crate::attr_sync::mark(srv, i, crate::attr_sync::MAX_HEALTH);
        let max_hp = srv.players[i].max_health();
        if srv.players[i].health > max_hp {
            srv.players[i].health = max_hp;
            srv.send_health(i);
        }
    }
    if id == 22 {
        let p = &mut srv.players[i];
        p.absorption = (p.absorption - (4 * (amp + 1)) as f32).max(0.0);
    }
}

/// 우유 (pr.bj clearActivePotions) / 죽음
pub fn clear(srv: &mut Server, i: usize) {
    load(srv, i);
    let eid = srv.players[i].eid;
    let ids: Vec<Effect> = FX.with(|m| m.borrow_mut().get_mut(&eid).map(|b| std::mem::take(b).into_values().collect()).unwrap_or_default());
    // pr.bj → b(pf) onFinishedPotionEffect: 수정자 빼기 (흡수) + S1E
    for e in ids {
        attr_remove(srv, i, e.id, e.amp);
        send_remove(srv, i, e.id);
    }
    store(srv, i);
}

/// pf 하나만 빼기 (/effect <target> <effect> 0)
pub fn remove(srv: &mut Server, i: usize, id: i32) {
    load(srv, i);
    let eid = srv.players[i].eid;
    let had = FX.with(|m| m.borrow_mut().get_mut(&eid).and_then(|b| b.remove(&id)));
    if let Some(e) = had {
        attr_remove(srv, i, e.id, e.amp);
        send_remove(srv, i, id);
    }
    store(srv, i);
}

/// pe.a(int dur, int amp) isReady (pd 즉시 효과는 dur >= 1)
fn ready(id: i32, dur: i32, amp: i32) -> bool {
    let every = |base: i32| {
        let k = base >> amp;
        if k > 0 {
            dur % k == 0
        } else {
            true
        }
    };
    match id {
        10 => every(50),
        19 => every(25),
        20 => every(40),
        17 => true,
        31 => crate::flat::on(),
        6 | 7 | 23 => dur >= 1,
        _ => false,
    }
}

fn heal(srv: &mut Server, i: usize, n: f32) {
    let p = &mut srv.players[i];
    if p.health > 0.0 {
        p.health = (p.health + n).min(p.max_health());
        srv.send_health(i);
    }
}

/// pe.a(pr, int) performEffect (플레이어는 언데드 아님)
fn perform(srv: &mut Server, i: usize, id: i32, amp: i32) {
    let name = srv.players[i].name.clone();
    let magic = format!("{{\"translate\":\"death.attack.magic\",\"with\":[\"{name}\"]}}");
    match id {
        // ---- raid1165 ---- apw.E 나쁜 징조 (1.16.5 서버만)
        31 => crate::mob::raid::bad_omen_tick(srv, i),
        10 => {
            if srv.players[i].health < 20.0 {
                heal(srv, i, 1.0);
            }
        }
        19 => {
            if srv.players[i].health > 1.0 {
                crate::tick::hurt(srv, i, 1.0, &magic, false);
            }
        }
        20 => crate::tick::hurt(srv, i, 1.0, &format!("{{\"translate\":\"death.attack.wither\",\"with\":[\"{name}\"]}}"), false),
        17 => srv.players[i].exhaustion += 0.025 * (amp + 1) as f32,
        23 => {
            // zr.a(int, float) addStats
            let p = &mut srv.players[i];
            p.food = (p.food + amp + 1).min(20);
            p.saturation = (p.saturation + (amp + 1) as f32 * 1.0 * 2.0).min(p.food as f32);
            srv.send_health(i);
        }
        6 => heal(srv, i, (4 << amp).max(0) as f32),
        // pe.a(pr, int): a(ow.l, 6 << L) — 보통 pr.a(ow, float) 라 무적 틱이면 차이만 (PVP-DIFF 2)
        7 => crate::tick::hurt(srv, i, (6 << amp) as f32, &magic, false),
        _ => {}
    }
}

/// pr.bi() updatePotionEffects: 매 틱 플레이어마다 (container::tick 에서)
pub fn tick(srv: &mut Server) {
    for i in 0..srv.players.len() {
        if srv.players[i].dead {
            continue;
        }
        load(srv, i);
        let eid = srv.players[i].eid;
        let list: Vec<Effect> = FX.with(|m| m.borrow().get(&eid).map(|b| b.values().cloned().collect()).unwrap_or_default());
        if list.is_empty() {
            continue;
        }
        let mut changed = false;
        for e in list {
            // pf.a(pr): 남은 시간 > 0 이면 isReady 일 때 효과, 그리고 하나 줄임
            let mut left = e.dur;
            if left > 0 {
                if ready(e.id, left, e.amp) {
                    perform(srv, i, e.id, e.amp);
                    if i >= srv.players.len() || srv.players[i].eid != eid {
                        return;
                    }
                }
                left -= 1;
            }
            FX.with(|m| {
                if let Some(b) = m.borrow_mut().get_mut(&eid) {
                    if left > 0 {
                        if let Some(x) = b.get_mut(&e.id) {
                            x.dur = left;
                        }
                    } else {
                        b.remove(&e.id);
                    }
                }
            });
            if left <= 0 {
                // pr.bi: 다 되면 b(pf) onFinishedPotionEffect (흡수 빼기)
                attr_remove(srv, i, e.id, e.amp);
                send_remove(srv, i, e.id);
                changed = true;
            } else if left % 600 == 0 {
                let now = FX.with(|m| m.borrow().get(&eid).and_then(|b| b.get(&e.id)).cloned());
                if let Some(now) = now {
                    send_effect(srv, i, &now);
                }
            }
        }
        let _ = changed;
        store(srv, i);
    }
    // 나간 플레이어 정리 — 모든 차원의 플레이어로 본다. srv.players 는 지금 틱 도는 차원 것뿐이라, 네더·엔드 틱
    // (dim.rs swap_in, 거기 사람이 없음)마다 겉세계 사람의 효과까지 지워져 저항·재생 등이 피해 계산에서 사라졌다
    // (c1101-mobcmp: 저항 V 인데 좀비에 3씩 맞아 죽음 — 정품 pr.bi() 는 엔티티마다 효과를 들고 있어 이런 일이 없다)
    let live: Vec<i32> = crate::dim::all_players(srv).map(|p| p.eid).collect();
    FX.with(|m| m.borrow_mut().retain(|e, _| live.contains(e)));
}

/// 들어올 때 저장된 효과를 S1D 로 (lf 의 a(pf) 와 같은 결과)
pub fn send_all_to(srv: &Server, i: usize) {
    for e in active(srv, i) {
        send_effect(srv, i, &e);
    }
}

/// aai.b(zx, adm, wn) onItemUseFinish (물약) / aaj 우유. 처리했으면 true
pub fn finish_drink(srv: &mut Server, i: usize) -> bool {
    let Some(held) = srv.players[i].inv.held_item().cloned() else { return false };
    let creative = srv.players[i].creative();
    let h = srv.players[i].inv.held;
    let empty = match held.id {
        373 if !is_splash(held.damage as i32) => {
            for e in effects_of(&held) {
                add(srv, i, e);
            }
            Item::new(374, 1, 0)
        }
        335 => {
            clear(srv, i);
            Item::new(325, 1, 0)
        }
        _ => return false,
    };
    if !creative {
        let p = &mut srv.players[i];
        let it = p.inv.main[h].as_mut().unwrap();
        it.count -= 1;
        if it.count <= 0 {
            p.inv.main[h] = Some(empty);
        } else if let Some(left) = p.inv.add(empty) {
            crate::entity::drop_from_player(srv, i, left, false);
        }
    }
    let p = &srv.players[i];
    let mut o = Out::id(0x1A);
    o.i32(p.eid).i8(9);
    p.conn.send(o);
    srv.send_inventory(i);
    true
}

/// 마시기 시작할 수 있나 (aai.a: 투척이 아니면 32틱 쓰기, 우유도)
pub fn drinkable(it: &Item) -> bool {
    (it.id == 373 && !is_splash(it.damage as i32)) || it.id == 335
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn brew_table() {
        // 물병 + 네더 사마귀 → 이상한 물약 16, + 반짝이는 수박 → 즉시 치유 8197 (정품 표)
        let wart = ingredient(&Item::new(372, 1, 0)).unwrap();
        assert_eq!(brew_result(0, wart), 16);
        let melon = ingredient(&Item::new(382, 1, 0)).unwrap();
        assert_eq!(brew_result(16, melon), 8197);
        assert_eq!(effects_of_meta(8197), Some(vec![(6, 0, 1)]));
        assert_eq!(effects_of_meta(8193), Some(vec![(10, 0, 900)]));
        assert!(ingredient(&Item::new(349, 1, 3)).is_some() && ingredient(&Item::new(349, 1, 0)).is_none());
        assert!(ready(10, 50, 0) && !ready(10, 49, 0) && ready(10, 25, 1));
    }
}
