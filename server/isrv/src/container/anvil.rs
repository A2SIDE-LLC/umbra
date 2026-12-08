//! 모루 창 (정품 xk ContainerRepair: e() updateRepairOutput, 결과 칸 yg 익명 클래스 canTakeStack/onPickupFromSlot,
//! a(String) updateItemName ← C17 "MC|ItemName" (lm, 30자, ChatAllowedCharacters f.a)).
//! 칸: 0 왼쪽 1 오른쪽 (Local 0·1), 2 결과 (Local 2), 3..30 가방, 30..39 단축칸. 진행값 0 = 경험치 비용.

use super::{Kind, St, Window};
use crate::enchant as en;
use crate::nbt::{Compound, Tag};
use crate::proto::{Buf, Item, Out};
use crate::server::Server;

#[derive(Default, Clone)]
pub struct State {
    /// xk.a maximumCost
    pub cost: i32,
    /// xk.l repairedItemName
    pub name: Option<String>,
    /// xk.k materialCost
    pub material_cost: i32,
}

pub fn open(srv: &mut Server, i: usize, p: (i32, i32, i32)) {
    let mut w = Window::new(0, Kind::Anvil);
    w.pos = Some(p);
    w.local = vec![None, None, None];
    for k in 0..3 {
        w.slots.push(St::Local(k));
    }
    w.add_player_slots();
    let title = super::title_json(None, "tile.anvil.name");
    super::open(srv, i, w, "minecraft:anvil", title, 0);
}

fn max_damage(it: &Item) -> i32 {
    crate::block::item(it.id as i32).map(|r| r.max_damage).unwrap_or(0)
}

/// zx.e() isItemStackDamageable
fn damageable(it: &Item) -> bool {
    max_damage(it) > 0 && !it.tag.as_ref().is_some_and(|t| t.int("Unbreakable") != 0)
}

/// zx.A() getRepairCost
fn repair_cost(it: &Item) -> i32 {
    it.tag.as_ref().map(|t| t.int("RepairCost") as i32).unwrap_or(0)
}

fn set_repair_cost(it: &mut Item, c: i32) {
    it.tag.get_or_insert_with(Compound::new).set("RepairCost", Tag::Int(c));
}

/// zx.s() hasDisplayName / q() getDisplayName (이름 없으면 None)
fn display_name(it: &Item) -> Option<String> {
    let d = it.tag.as_ref()?.compound("display")?;
    match d.get("Name") {
        Some(Tag::Str(s)) => Some(s.clone()),
        _ => None,
    }
}

/// zx.c(String) setStackDisplayName
fn set_name(it: &mut Item, n: &str) {
    let t = it.tag.get_or_insert_with(Compound::new);
    if t.compound("display").is_none() {
        t.set("display", Tag::Compound(Compound::new()));
    }
    t.compound_mut("display").unwrap().set("Name", Tag::Str(n.to_string()));
}

/// zx.r() clearCustomName
fn clear_name(it: &mut Item) {
    let Some(t) = it.tag.as_mut() else { return };
    if let Some(d) = t.compound_mut("display") {
        d.0.retain(|(k, _)| k != "Name");
        if d.0.is_empty() {
            t.0.retain(|(k, _)| k != "display");
        }
    }
    if t.0.is_empty() {
        it.tag = None;
    }
}

fn stored_count(it: &Item) -> usize {
    it.tag.as_ref().map(|t| t.list("StoredEnchantments").len()).unwrap_or(0)
}

fn blank(s: &Option<String>) -> bool {
    s.as_ref().is_none_or(|s| s.trim().is_empty())
}

/// xk.e() updateRepairOutput
pub fn update(srv: &mut Server, i: usize, w: &mut Window) {
    let creative = srv.players[i].creative();
    let st = &mut w.anvil;
    let Some(left) = w.local[0].clone() else {
        w.local[2] = None;
        st.cost = 0;
        return;
    };
    st.cost = 1;
    let mut extra = 0; // ☃xxxxxxxx
    let mut base = 0; // ☃xxxxxxxxx
    let mut rename_cost = 0; // ☃xxxxxxxxxx
    let mut out = left.clone();
    let right = w.local[1].clone();
    let mut map = en::get_map(&out);
    base += repair_cost(&left) + right.as_ref().map(repair_cost).unwrap_or(0);
    st.material_cost = 0;
    let book = right.as_ref().is_some_and(|r| r.id == 403 && stored_count(r) > 0);
    if let Some(r) = &right {
        if damageable(&out) && en::repairable_with(&left, r) {
            // 재료로 고치기: 한 개마다 최대 내구의 1/4
            let mut d = (out.damage as i32).min(max_damage(&out) / 4);
            if d <= 0 {
                w.local[2] = None;
                st.cost = 0;
                return;
            }
            let mut n = 0;
            while d > 0 && n < r.count as i32 {
                out.damage = (out.damage as i32 - d).max(0) as i16;
                extra += 1;
                d = (out.damage as i32).min(max_damage(&out) / 4);
                n += 1;
            }
            st.material_cost = n;
        } else {
            if !book && (out.id != r.id || !damageable(&out)) {
                w.local[2] = None;
                st.cost = 0;
                return;
            }
            if damageable(&out) && !book {
                // 같은 것 둘 합치기: 남은 내구 합 + 12%
                let l = max_damage(&left) - left.damage as i32;
                let rr = max_damage(r) - r.damage as i32;
                let s = rr + max_damage(&out) * 12 / 100;
                let total = l + s;
                let dmg = (max_damage(&out) - total).max(0);
                if dmg < out.damage as i32 {
                    out.damage = dmg as i16;
                    extra += 2;
                }
            }
            for (id, rl) in en::get_map(r) {
                let Some(e) = en::ench(id) else { continue };
                let have = map.iter().find(|x| x.0 == id).map(|x| x.1).unwrap_or(0);
                let mut lvl = if have == rl { rl + 1 } else { rl.max(have) };
                let mut ok = e.anvil.contains(&left.id);
                if creative || left.id == 403 {
                    ok = true;
                }
                for &(other, _) in &map {
                    if other != id && !en::compatible(id, other) {
                        ok = false;
                        extra += 1;
                    }
                }
                if ok {
                    if lvl > e.max_level {
                        lvl = e.max_level;
                    }
                    match map.iter_mut().find(|x| x.0 == id) {
                        Some(x) => x.1 = lvl,
                        None => map.push((id, lvl)),
                    }
                    let mut k = match e.weight {
                        1 => 8,
                        2 => 4,
                        5 => 2,
                        10 => 1,
                        _ => 0,
                    };
                    if book {
                        k = (k / 2).max(1);
                    }
                    extra += k * lvl;
                }
            }
        }
    }
    if blank(&st.name) {
        if display_name(&left).is_some() {
            rename_cost = 1;
            extra += rename_cost;
            clear_name(&mut out);
        }
    } else if st.name.as_deref() != Some(shown_name(&left).as_str()) {
        rename_cost = 1;
        extra += rename_cost;
        set_name(&mut out, st.name.as_deref().unwrap());
    }
    st.cost = base + extra;
    let mut result = if extra <= 0 { None } else { Some(out) };
    if rename_cost == extra && rename_cost > 0 && st.cost >= 40 {
        st.cost = 39;
    }
    if st.cost >= 40 && !creative {
        result = None;
    }
    if let Some(o) = result.as_mut() {
        let mut c = repair_cost(o);
        if let Some(r) = &right {
            if c < repair_cost(r) {
                c = repair_cost(r);
            }
        }
        set_repair_cost(o, c * 2 + 1);
        en::set_map(&map, o);
    }
    w.local[2] = result;
}

/// zx.q(): 이름 붙인 것 아니면 아이템 기본 이름 (정품 서버는 en_US 번역 — 다른 언어 클라는 정품에서도 이름 비용이 붙는다)
fn shown_name(it: &Item) -> String {
    display_name(it).unwrap_or_else(|| en::default_name(it))
}

/// 결과 칸 canTakeStack
pub fn can_take(srv: &Server, i: usize, w: &Window) -> bool {
    let p = &srv.players[i];
    (p.creative() || p.xp_level >= w.anvil.cost) && w.anvil.cost > 0 && w.local[2].is_some()
}

/// 결과 칸 onPickupFromSlot: 레벨 빼기, 재료 소모, 12% 로 모루 닳음 (S28 1020 부서짐 / 1021 씀)
pub fn take(srv: &mut Server, i: usize, w: &mut Window) {
    let creative = srv.players[i].creative();
    if !creative {
        let c = w.anvil.cost;
        crate::xp::add_levels(srv, i, -c);
        srv.send_xp(i);
    }
    w.local[0] = None;
    if w.anvil.material_cost > 0 {
        match w.local[1].as_mut() {
            Some(r) if r.count as i32 > w.anvil.material_cost => r.count -= w.anvil.material_cost as i8,
            _ => w.local[1] = None,
        }
    } else {
        w.local[1] = None;
    }
    w.anvil.cost = 0;
    let Some(p) = w.pos else { return };
    let st = srv.world.get(p.0, p.1, p.2);
    let fx = |srv: &Server, id: i32| {
        let mut o = Out::id(0x28);
        o.i32(id).pos(p.0, p.1, p.2).i32(0).bool(false);
        srv.broadcast(o);
    };
    if !creative && st >> 4 == 145 && crate::enchant::with_rng(|r| r.next_float()) < 0.12 {
        let dmg = ((st & 15) >> 2) + 1;
        if dmg > 2 {
            crate::tick::set_block(srv, p.0, p.1, p.2, 0);
            fx(srv, 1020);
        } else {
            crate::tick::set_block(srv, p.0, p.1, p.2, (145 << 4) | (dmg << 2) | (st & 3));
            fx(srv, 1021);
        }
    } else {
        fx(srv, 1021);
    }
}

/// C17 MC|ItemName (lm.a(im)): 열린 모루 창의 이름 바꾸기
pub fn on_plugin(srv: &mut Server, i: usize, ch: &str, data: &[u8]) {
    if ch != "MC|ItemName" {
        return;
    }
    let eid = srv.players[i].eid;
    let (mut w, open) = super::take_win(eid);
    if open && w.kind == Kind::Anvil {
        let name = if data.is_empty() {
            Some(String::new())
        } else {
            let mut b = Buf::new(data);
            b.string(32767).ok().map(|s| s.chars().filter(|&c| c != '\u{a7}' && c >= ' ' && c != '\u{7f}').collect::<String>())
        };
        if let Some(n) = name.filter(|n| n.chars().count() <= 30) {
            w.anvil.name = Some(n.clone());
            // xk.a(String): 결과가 있으면 그 이름부터 바꾸고 다시 계산
            if let Some(o) = w.local[2].as_mut() {
                if n.trim().is_empty() {
                    clear_name(o);
                } else {
                    set_name(o, &n);
                }
            }
            update(srv, i, &mut w);
            super::sync(srv, i, &mut w);
        }
    }
    super::put_win(eid, w, open);
}
