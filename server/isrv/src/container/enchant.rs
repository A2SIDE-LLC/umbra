//! 인챈트 테이블 창 (정품 xs ContainerEnchantment, ale TileEntityEnchantmentTable).
//! 칸: 0 아이템 (Local 0, 한 개), 1 청금석 (Local 1), 2..29 가방, 29..38 단축칸.
//! 진행값 (S31): 0..2 레벨, 3 = XpSeed & -16, 4..6 = 미리보기 (인챈트 id | 레벨 << 8, 없으면 -1).
//!
//! 1.7.10 (정품 1.7.10 aag ContainerEnchantment, afv EnchantmentHelper): 칸 0 아이템만 (청금석 없음), 1..37 가방·단축칸.
//! 창마다 new Random() (aag.l) 하나를 계속 쓴다 — 레벨 계산 앞 nextLong, 인챈트 목록도 같은 Random (XpSeed·미리보기 없음).
//! 값은 레벨 전체 (g[k] 만큼 깎음), 진행값은 0..2 레벨만.
//!
//! ---- fix12s-core ---- 1.9 이후 (1.12.2 agb ContainerEnchantment): 진행값 10개 — 0..2 레벨, 3 = XpSeed & -16,
//! 4..6 = 미리보기 인챈트 id (h), 7..9 = 그 레벨 (i), 없으면 둘 다 -1 (audit712 #18). 인챈트하면 block.enchantment_table.use 소리.

use super::{get, merge, set, Kind, St, Window};
use crate::enchant as en;
use crate::jrand::JRandom;
use crate::proto::Item;
use crate::server::Server;

#[derive(Default, Clone)]
pub struct State {
    pub levels: [i32; 3],
    pub ids: [i32; 3],
    /// ---- fix12s-core ---- 1.12 agb.i 미리보기 레벨 (1.12 는 ids 에 레벨을 섞지 않고 따로 보냄)
    pub hint_lvl: [i32; 3],
    pub seed: i32,
    /// 1.7.10 aag.l (창마다 new Random()). 1.8.9 에서는 None
    pub r17: Option<JRandom>,
}

fn v17() -> bool {
    crate::ver::current() == crate::ver::SrvVer::V1_7_10
}

/// wn.cj() getXPSeed: 저장(XpSeed)에 없으면 새로 (정품은 플레이어를 만들 때 nextInt)
pub fn xp_seed(srv: &mut Server, i: usize) -> i32 {
    if let Some(crate::nbt::Tag::Int(s)) = srv.players[i].extra.get("XpSeed") {
        return *s;
    }
    let s = srv.rand() as i32;
    srv.players[i].extra.set("XpSeed", crate::nbt::Tag::Int(s));
    s
}

/// afz BlockEnchantmentTable.a onBlockActivated → S2D "minecraft:enchanting_table" (칸 수 0)
pub fn open(srv: &mut Server, i: usize, p: (i32, i32, i32)) {
    let mut w = Window::new(0, Kind::Enchant);
    w.pos = Some(p);
    w.local = vec![None, None];
    w.slots.push(St::Local(0));
    if v17() {
        // 1.7.10 aag(): aai 칸 0 하나 + 가방 (청금석 칸 없음). Random 씨앗은 정품도 맞출 수 없는 값 (seedUniquifier ^ nanoTime)
        w.add_player_slots();
        w.ench = State { levels: [0; 3], ids: [-1; 3], hint_lvl: [-1; 3], seed: 0, r17: Some(JRandom::new(srv.rand() as i64)) };
    } else {
        w.slots.push(St::Local(1));
        w.add_player_slots();
        w.ench = State { levels: [0; 3], ids: [-1; 3], hint_lvl: [-1; 3], seed: xp_seed(srv, i), r17: None };
    }
    // ale.e_(): 이름이 있으면 그 글자, 없으면 container.enchant
    let name = chunk_tile_name(srv, p);
    let title = super::title_json(name.as_deref(), "container.enchant");
    super::open(srv, i, w, "minecraft:enchanting_table", title, 0);
}

/// 청크 TileEntities 에 남은 그 자리 CustomName (인챈트 테이블·모루 이름 붙여 놓은 것)
pub fn chunk_tile_name(srv: &Server, p: (i32, i32, i32)) -> Option<String> {
    let c = srv.world.chunks.get(&(p.0 >> 4, p.2 >> 4))?;
    c.extra.list("TileEntities").iter().filter_map(|t| t.compound()).find(|t| (t.int("x") as i32, t.int("y") as i32, t.int("z") as i32) == p).map(|t| t.str("CustomName").to_string()).filter(|n| !n.is_empty())
}

/// 칸 1: 청금석만 (zy.aW 염료 + zd.l 파랑)
pub fn valid(k: usize, it: &Item) -> bool {
    k != 1 || (it.id == 351 && it.damage == 4)
}

pub fn props(w: &Window) -> Vec<i32> {
    let e = &w.ench;
    if e.r17.is_some() {
        // 1.7.10 aag.b(): 0..2 = g[k] 만
        return e.levels.to_vec();
    }
    if crate::ver::current().v19() {
        // 1.12 agb.a(afx)/b(): it 0..9
        return vec![e.levels[0], e.levels[1], e.levels[2], e.seed & -16, e.ids[0], e.ids[1], e.ids[2], e.hint_lvl[0], e.hint_lvl[1], e.hint_lvl[2]];
    }
    vec![e.levels[0], e.levels[1], e.levels[2], e.seed & -16, e.ids[0], e.ids[1], e.ids[2]]
}

/// 책장 세기 (xs.a(og) 의 반복 그대로: 두 칸 떨어진 고리, 사이가 비어야)
fn bookshelves(srv: &Server, p: (i32, i32, i32)) -> i32 {
    let air = |dx: i32, dy: i32, dz: i32| srv.world.get(p.0 + dx, p.1 + dy, p.2 + dz) >> 4 == 0;
    let shelf = |dx: i32, dy: i32, dz: i32| srv.world.get(p.0 + dx, p.1 + dy, p.2 + dz) >> 4 == 47;
    let mut n = 0;
    for dz in -1..=1 {
        for dx in -1..=1 {
            if (dz != 0 || dx != 0) && air(dx, 0, dz) && air(dx, 1, dz) {
                n += shelf(dx * 2, 0, dz * 2) as i32;
                n += shelf(dx * 2, 1, dz * 2) as i32;
                if dx != 0 && dz != 0 {
                    n += shelf(dx * 2, 0, dz) as i32;
                    n += shelf(dx * 2, 1, dz) as i32;
                    n += shelf(dx, 0, dz * 2) as i32;
                    n += shelf(dx, 1, dz * 2) as i32;
                }
            }
        }
    }
    n
}

/// xs.a(zx, int, int): setSeed(seed + 칸) 뒤 buildEnchantmentList, 책은 하나 뺌
pub(crate) fn list_for(r: &mut JRandom, seed: i32, it: &Item, slot: i32, level: i32) -> Option<Vec<(i16, i32)>> {
    // 정품 xs.k 하나를 다시 씨앗만 바꿔 쓴다 (미리보기 고르기도 같은 Random 이어서)
    r.set_seed(seed as i64 + slot as i64);
    let mut l = en::build_list(r, it, level);
    if it.id == 340 {
        if let Some(v) = l.as_mut() {
            if v.len() > 1 {
                let k = r.next_int_n(v.len() as i32) as usize;
                v.remove(k);
            }
        }
    }
    l
}

/// xs.a(og) onCraftMatrixChanged
pub fn changed(srv: &mut Server, _i: usize, w: &mut Window) {
    let it = w.local[0].clone();
    if let Some(r) = w.ench.r17.as_mut() {
        // 1.7.10 aag.a(rb): x() 이면 f = l.nextLong() (이름 씨앗, 서버에서 안 쓰임), 책장, g[k] = afv.a(l, k, 책장, 아이템)
        match it.filter(en::enchantable) {
            Some(it) => {
                r.next_long();
                let n = bookshelves(srv, w.pos.unwrap());
                let r = w.ench.r17.as_mut().unwrap();
                for k in 0..3 {
                    w.ench.levels[k] = en::table_level(r, k as i32, n, &it);
                }
            }
            None => w.ench.levels = [0; 3],
        }
        return;
    }
    match it.filter(en::enchantable) {
        Some(it) => {
            let n = bookshelves(srv, w.pos.unwrap());
            let mut r = JRandom::new(w.ench.seed as i64);
            for k in 0..3 {
                w.ench.levels[k] = en::table_level(&mut r, k as i32, n, &it);
                w.ench.ids[k] = -1;
                w.ench.hint_lvl[k] = -1;
                if w.ench.levels[k] < k as i32 + 1 {
                    w.ench.levels[k] = 0;
                }
            }
            for k in 0..3 {
                if w.ench.levels[k] > 0 {
                    if let Some(l) = list_for(&mut r, w.ench.seed, &it, k as i32, w.ench.levels[k]) {
                        if !l.is_empty() {
                            let c = l[r.next_int_n(l.len() as i32) as usize];
                            if crate::ver::current().v19() {
                                // 1.12 agb: h = alk.b(id), i = 레벨
                                w.ench.ids[k] = c.0 as i32;
                                w.ench.hint_lvl[k] = c.1;
                            } else {
                                w.ench.ids[k] = c.0 as i32 | c.1 << 8;
                            }
                        }
                    }
                }
            }
        }
        None => {
            w.ench.levels = [0; 3];
            w.ench.ids = [-1; 3];
            w.ench.hint_lvl = [-1; 3];
        }
    }
}

/// C11 창 인챈트 (lm.a(iw) → xs.a(wn, int) enchantItem)
pub fn on_enchant(srv: &mut Server, i: usize, window: u8, which: i8) {
    let eid = srv.players[i].eid;
    let (mut w, open) = super::take_win(eid);
    if w.id == window && w.kind == Kind::Enchant && (0..3).contains(&which) && open {
        if enchant_item(srv, i, &mut w, which as usize) {
            super::sync(srv, i, &mut w);
        }
    }
    super::put_win(eid, w, open);
}

fn enchant_item(srv: &mut Server, i: usize, w: &mut Window, k: usize) -> bool {
    let creative = srv.players[i].creative();
    if w.ench.r17.is_some() {
        return enchant_item17(srv, i, w, k, creative);
    }
    let cost = k as i32 + 1;
    let lapis = w.local[1].clone();
    if lapis.as_ref().is_none_or(|l| (l.count as i32) < cost) && !creative {
        return false;
    }
    let Some(mut it) = w.local[0].clone() else { return false };
    let lvl = w.ench.levels[k];
    let p = &srv.players[i];
    if !(lvl > 0 && (p.xp_level >= cost && p.xp_level >= lvl || creative)) {
        return false;
    }
    let Some(list) = list_for(&mut JRandom::new(0), w.ench.seed, &it, k as i32, lvl) else { return true };
    crate::xp::remove_levels(srv, i, cost);
    let book = it.id == 340;
    if book {
        it.id = 403;
    }
    for (id, l) in list {
        if book {
            en::add_stored(&mut it, id, l);
        } else {
            en::add(&mut it, id, l);
        }
    }
    if !creative {
        let mut l = lapis.unwrap();
        l.count -= cost as i8;
        w.local[1] = if l.count <= 0 { None } else { Some(l) };
    }
    // ---- isrv12b ---- aed.a(aip, int) onEnchant → m.i enchanted_item (levels = 비용 k+1)
    crate::v1122::advance::enchanted(srv, i, &it, cost);
    // ---- fix12s-core ---- 1.12 agb.a(aed,int) 끝: j.a(null, k, qf.aR block.enchantment_table.use, BLOCKS, 1, rand×0.1+0.9)
    if crate::ver::current().v19() {
        if let Some(p) = w.pos {
            let pitch = srv.randf() * 0.1 + 0.9;
            let mut o = crate::proto::Out::id(0x29);
            o.string("block.enchantment_table.use").i32(p.0 * 8 + 4).i32(p.1 * 8 + 4).i32(p.2 * 8 + 4).f32(1.0).u8((pitch * 63.0) as u8);
            srv.broadcast(o);
        }
    }
    w.local[0] = Some(it);
    // na.W 통계 (없음) → p_() → 새 씨앗 → 다시 계산
    w.ench.seed = xp_seed(srv, i);
    changed(srv, i, w);
    true
}

/// 1.7.10 aag.a(yz, int) enchantItem
fn enchant_item17(srv: &mut Server, i: usize, w: &mut Window, k: usize, creative: bool) -> bool {
    let g = w.ench.levels[k];
    let Some(mut it) = w.local[0].clone() else { return false };
    if !(g > 0 && (srv.players[i].xp_level >= g || creative)) {
        return false;
    }
    let r = w.ench.r17.as_mut().unwrap();
    let Some(list) = en::build_list(r, &it, g) else { return true };
    // yz.a(-g) addExperienceLevel: 레벨 전체를 깎는다 (1.8 처럼 k+1 아님)
    crate::xp::add_levels(srv, i, -g);
    srv.send_xp(i);
    let book = it.id == 340;
    if book {
        it.id = 403;
    }
    let skip = if book && list.len() > 1 { w.ench.r17.as_mut().unwrap().next_int_n(list.len() as i32) as usize } else { usize::MAX };
    for (n, (id, l)) in list.into_iter().enumerate() {
        if book {
            if n != skip {
                en::add_stored(&mut it, id, l);
            }
        } else {
            en::add(&mut it, id, l);
        }
    }
    w.local[0] = Some(it);
    changed(srv, i, w);
    true
}

/// xs.b(wn, int) transferStackInSlot
pub fn transfer(srv: &mut Server, i: usize, w: &mut Window, s: usize) -> Option<Item> {
    let mut it = get(srv, i, w, s)?;
    let orig = it.clone();
    if w.ench.r17.is_some() && s == 0 {
        // 1.7.10 aag.b(yz, int): 0 → 1..37
        if !merge(srv, i, w, &mut it, 1, 37, true) {
            return None;
        }
    } else if w.ench.r17.is_some() {
        if get(srv, i, w, 0).is_some() {
            return None;
        }
        if it.tag.is_some() && it.count == 1 {
            set(srv, i, w, 0, Some(it.clone()));
            it.count = 0;
        } else if it.count >= 1 {
            let mut one = it.clone();
            one.count = 1;
            one.tag = None;
            set(srv, i, w, 0, Some(one));
            it.count -= 1;
        }
    } else if s == 0 || s == 1 {
        if !merge(srv, i, w, &mut it, 2, 38, true) {
            return None;
        }
    } else if it.id == 351 && it.damage == 4 {
        if !merge(srv, i, w, &mut it, 1, 2, true) {
            return None;
        }
    } else {
        if get(srv, i, w, 0).is_some() || !valid(0, &it) {
            return None;
        }
        if it.tag.is_some() && it.count == 1 {
            set(srv, i, w, 0, Some(it.clone()));
            it.count = 0;
        } else if it.count >= 1 {
            let mut one = it.clone();
            one.count = 1;
            // 정품은 new zx(item, 1, meta) — NBT 는 안 따라간다
            one.tag = None;
            set(srv, i, w, 0, Some(one));
            it.count -= 1;
        }
    }
    if it.count <= 0 {
        set(srv, i, w, s, None);
    } else {
        set(srv, i, w, s, Some(it.clone()));
    }
    if it.count == orig.count {
        return None;
    }
    super::on_pickup(srv, i, w, s, &it);
    Some(orig)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 정품 xs.a(og) 와 같은 계산을 jar 로 돌린 값 (scratchpad EnchCheck.java: 아이템, 씨앗, 책장 → 레벨·미리보기·3번 칸 전체 목록)
    const VANILLA: &[(i16, i32, i32, [i32; 3], [i32; 3], &str)] = &[
        (276,0,0,[2,2,6],[272,272,275],"16:1 19:1"),
        (276,0,8,[5,6,16],[290,290,528],"34:2 16:2"),
        (276,0,15,[8,13,30],[276,529,784],"34:3 16:3"),
        (276,7919,0,[1,3,6],[274,273,272],"16:1"),
        (276,7919,8,[2,10,16],[274,528,529],"17:2"),
        (276,7919,15,[5,11,30],[273,528,1041],"17:4"),
        (276,15838,0,[1,5,6],[272,273,275],"19:1"),
        (276,15838,8,[5,10,16],[272,528,528],"16:2"),
        (276,15838,15,[6,14,30],[290,529,784],"16:3"),
        (276,23757,0,[2,3,4],[272,272,274],"18:1"),
        (276,23757,8,[4,5,16],[273,272,530],"18:2"),
        (276,23757,15,[6,10,30],[273,546,1042],"18:4 34:3"),
        (276,31676,0,[1,5,3],[272,272,290],"34:1"),
        (276,31676,8,[2,11,16],[272,275,529],"17:2"),
        (276,31676,15,[5,13,30],[274,530,1041],"17:4"),
        (276,39595,0,[1,6,4],[272,273,273],"17:1"),
        (276,39595,8,[4,13,16],[290,529,802],"34:3"),
        (276,39595,15,[5,19,30],[290,785,802],"34:3"),
        (340,0,0,[2,2,6],[256,304,256],"0:1"),
        (340,0,8,[5,6,16],[288,288,560],"48:2"),
        (340,0,15,[8,13,30],[288,276,1072],"48:4"),
        (340,7919,0,[1,3,6],[304,288,259],"3:1"),
        (340,7919,8,[2,10,16],[262,274,529],"17:2"),
        (340,7919,15,[5,11,30],[290,530,816],"48:3"),
        (340,15838,0,[1,5,6],[256,258,260],"4:1"),
        (340,15838,8,[5,10,16],[258,273,528],"16:2"),
        (340,15838,15,[6,14,30],[258,257,1041],"17:4"),
        (340,23757,0,[2,3,4],[288,260,290],"34:1"),
        (340,23757,8,[4,5,16],[256,290,546],"34:2"),
        (340,23757,15,[6,10,30],[256,560,547],"35:2"),
        (340,31676,0,[1,5,3],[304,272,272],"16:1"),
        (340,31676,8,[2,11,16],[256,262,257],"1:1"),
        (340,31676,15,[5,13,30],[260,262,769],"1:3"),
        (340,39595,0,[1,6,4],[288,256,288],"32:1"),
        (340,39595,8,[4,13,16],[273,262,276],"20:1"),
        (340,39595,15,[5,19,30],[273,800,1040],"16:4"),
        (310,0,0,[2,2,6],[262,262,290],"4:1 34:1"),
        (310,0,8,[5,6,16],[256,259,261],"0:2 5:1"),
        (310,0,15,[8,13,30],[262,772,773],"0:3 5:3"),
        (310,7919,0,[1,3,6],[290,256,260],"4:1"),
        (310,7919,8,[2,10,16],[290,512,257],"1:1"),
        (310,7919,15,[5,11,30],[290,512,769],"1:3"),
        (310,15838,0,[1,5,6],[256,290,290],"34:1"),
        (310,15838,8,[5,10,16],[256,516,513],"1:2"),
        (310,15838,15,[6,14,30],[516,772,769],"1:3"),
        (310,23757,0,[2,3,4],[260,290,259],"3:1"),
        (310,23757,8,[4,5,16],[256,290,546],"34:2"),
        (310,23757,15,[6,10,30],[256,257,802],"34:3 0:3"),
        (310,31676,0,[1,5,3],[256,256,256],"0:1"),
        (310,31676,8,[2,11,16],[256,516,513],"1:2"),
        (310,31676,15,[5,13,30],[260,772,1025],"1:4"),
        (310,39595,0,[1,6,4],[260,257,290],"34:1"),
        (310,39595,8,[4,13,16],[259,513,513],"1:2"),
        (310,39595,15,[5,19,30],[259,513,1025],"1:4"),
        (261,0,0,[2,2,6],[304,304,290],"48:1 34:1"),
        (261,0,8,[5,6,16],[290,304,305],"48:2 49:1"),
        (261,0,15,[8,13,30],[290,560,802],"48:4 34:3"),
        (261,7919,0,[1,3,6],[304,304,304],"48:1"),
        (261,7919,8,[2,10,16],[304,560,546],"34:2"),
        (261,7919,15,[5,11,30],[304,560,305],"49:1"),
        (261,15838,0,[1,5,6],[304,290,290],"34:1"),
        (261,15838,8,[5,10,16],[304,290,560],"48:2"),
        (261,15838,15,[6,14,30],[304,305,1072],"48:4"),
        (261,23757,0,[2,3,4],[304,304,304],"48:1"),
        (261,23757,8,[4,5,16],[290,304,560],"48:2"),
        (261,23757,15,[6,10,30],[290,560,802],"34:3 49:1"),
        (261,31676,0,[1,5,3],[304,304,304],"48:1"),
        (261,31676,8,[2,11,16],[304,290,546],"34:2"),
        (261,31676,15,[5,13,30],[304,546,561],"49:2"),
        (261,39595,0,[1,6,4],[304,304,290],"34:1"),
        (261,39595,8,[4,13,16],[304,546,560],"48:2"),
        (261,39595,15,[5,19,30],[304,816,561],"49:2"),
        (278,0,0,[2,2,6],[288,288,290],"32:1 34:1"),
        (278,0,8,[5,6,16],[290,288,544],"34:2 32:2"),
        (278,0,15,[8,13,30],[290,546,1056],"34:3 32:4"),
        (278,7919,0,[1,3,6],[288,290,288],"32:1"),
        (278,7919,8,[2,10,16],[288,544,544],"32:2"),
        (278,7919,15,[5,11,30],[288,544,800],"32:3"),
        (278,15838,0,[1,5,6],[288,290,290],"34:1"),
        (278,15838,8,[5,10,16],[288,546,544],"32:2"),
        (278,15838,15,[6,14,30],[288,289,1056],"32:4"),
        (278,23757,0,[2,3,4],[288,288,288],"32:1"),
        (278,23757,8,[4,5,16],[290,288,544],"32:2"),
        (278,23757,15,[6,10,30],[290,544,1056],"32:4 34:3"),
        (278,31676,0,[1,5,3],[288,288,288],"32:1"),
        (278,31676,8,[2,11,16],[288,544,546],"34:2"),
        (278,31676,15,[5,13,30],[288,546,802],"34:3"),
        (278,39595,0,[1,6,4],[288,544,290],"34:1"),
        (278,39595,8,[4,13,16],[288,546,800],"32:3"),
        (278,39595,15,[5,19,30],[288,802,1056],"32:4")
    ];
    #[test]
    fn enchant_preview_matches_vanilla() {
        for &(id, seed, shelves, lv, clue, full) in VANILLA {
            let it = Item::new(id, 1, 0);
            let mut r = JRandom::new(seed as i64);
            let mut g = [0; 3];
            let mut h = [-1; 3];
            let mut last = String::new();
            for k in 0..3 {
                g[k] = en::table_level(&mut r, k as i32, shelves, &it);
                if g[k] < k as i32 + 1 {
                    g[k] = 0;
                }
            }
            for k in 0..3 {
                if g[k] > 0 {
                    let l = list_for(&mut r, seed, &it, k as i32, g[k]);
                    if let Some(l) = &l {
                        if !l.is_empty() {
                            let c = l[r.next_int_n(l.len() as i32) as usize];
                            h[k] = c.0 as i32 | c.1 << 8;
                        }
                        if k == 2 {
                            last = l.iter().map(|(a, b)| format!("{a}:{b}")).collect::<Vec<_>>().join(" ");
                        }
                    }
                }
            }
            assert_eq!((g, h, last.as_str()), (lv, clue, full), "아이템 {id} 씨앗 {seed} 책장 {shelves}");
        }
    }

    /// 정품 1.7.10 aag 순서를 jar 로 돌린 값 (tools/dump/EnchTable1710.java: 아이템, 씨앗, 책장 → g[0..2], afv.b(l,아이템,g[2]), 책이면 빼는 칸)
    const VANILLA17: &[(i16, i64, i32, [i32; 3], &str, i32)] = &[
        (261,0,0,[1,5,5],"48:1",-1),
        (261,0,8,[2,9,16],"49:1 48:2",-1),
        (261,0,15,[6,12,30],"34:3 48:3",-1),
        (261,7919,0,[1,5,4],"48:1 34:1",-1),
        (261,7919,8,[4,10,16],"48:2 34:2",-1),
        (261,7919,15,[5,11,30],"48:3 34:3",-1),
        (261,31676,0,[2,3,5],"34:1",-1),
        (261,31676,8,[5,10,16],"48:2 34:2",-1),
        (261,31676,15,[6,9,30],"50:1 48:3",-1),
        (278,0,0,[1,5,5],"32:1",-1),
        (278,0,8,[2,9,16],"34:2 32:2",-1),
        (278,0,15,[6,12,30],"34:3 32:4",-1),
        (278,7919,0,[1,5,4],"32:1 34:1",-1),
        (278,7919,8,[4,10,16],"34:2 35:1",-1),
        (278,7919,15,[5,11,30],"34:3 35:2",-1),
        (278,31676,0,[2,3,5],"34:1",-1),
        (278,31676,8,[5,10,16],"33:1 32:2",-1),
        (278,31676,15,[6,9,30],"33:1 32:4",-1),
        (340,0,0,[1,5,5],"0:1",-1),
        (340,0,8,[2,9,16],"16:2 1:1",1),
        (340,0,15,[6,12,30],"7:1 34:3",1),
        (340,7919,0,[1,5,4],"32:1 16:1",0),
        (340,7919,8,[4,10,16],"48:2 32:2",0),
        (340,7919,15,[5,11,30],"35:2 0:3",0),
        (340,31676,0,[2,3,5],"18:1",-1),
        (340,31676,8,[5,10,16],"1:1 48:2",0),
        (340,31676,15,[6,9,30],"16:3 4:4",0),
        (310,0,0,[1,5,5],"4:1",-1),
        (310,0,8,[2,9,16],"5:1 1:2",-1),
        (310,0,15,[6,12,30],"5:3 1:3",-1),
        (310,7919,0,[1,5,4],"0:1 34:1",-1),
        (310,7919,8,[4,10,16],"34:2 1:2",-1),
        (310,7919,15,[5,11,30],"34:3 1:3",-1),
        (310,31676,0,[2,3,5],"6:1",-1),
        (310,31676,8,[5,10,16],"4:3 34:2",-1),
        (310,31676,15,[6,9,30],"4:4 34:3",-1),
        (313,0,0,[1,5,5],"0:1",-1),
        (313,0,8,[2,9,16],"1:2 34:2",-1),
        (313,0,15,[6,12,30],"1:3 34:3",-1),
        (313,7919,0,[1,5,4],"3:1 2:1",-1),
        (313,7919,8,[4,10,16],"1:2 2:3",-1),
        (313,7919,15,[5,11,30],"1:3 2:4",-1),
        (313,31676,0,[2,3,5],"0:1",-1),
        (313,31676,8,[5,10,16],"3:2 34:2",-1),
        (313,31676,15,[6,9,30],"3:4 34:3",-1),
    ];
    #[test]
    fn enchant17_matches_vanilla() {
        crate::ver::set_current(crate::ver::SrvVer::V1_7_10);
        let mut srv = crate::server::test_server("ench17", 1);
        for &(id, seed, shelves, lv, full, skip) in VANILLA17 {
            let it = Item::new(id, 1, 0);
            let mut w = Window::new(0, Kind::Enchant);
            w.pos = Some((0, 40, 0));
            w.local = vec![Some(it.clone()), None];
            w.ench.r17 = Some(JRandom::new(seed));
            let r = if shelves == 0 {
                // 책장 0 (빈 하늘) 이면 실제 changed() 를 탄다
                changed(&mut srv, 0, &mut w);
                assert_eq!(props(&w), lv.to_vec(), "아이템 {id} 씨앗 {seed}");
                w.ench.r17.as_mut().unwrap()
            } else {
                let r = w.ench.r17.as_mut().unwrap();
                r.next_long();
                let mut g = [0; 3];
                for k in 0..3 {
                    g[k] = en::table_level(r, k as i32, shelves, &it);
                }
                assert_eq!(g, lv, "아이템 {id} 씨앗 {seed} 책장 {shelves}");
                r
            };
            let l = en::build_list(r, &it, lv[2]).unwrap_or_default();
            let got = l.iter().map(|(a, b)| format!("{a}:{b}")).collect::<Vec<_>>().join(" ");
            let sk = if id == 340 && l.len() > 1 { r.next_int_n(l.len() as i32) } else { -1 };
            assert_eq!((got.as_str(), sk), (full, skip), "아이템 {id} 씨앗 {seed} 책장 {shelves}");
        }
    }

    #[test]
    fn enchant17_window_shape() {
        crate::ver::set_current(crate::ver::SrvVer::V1_7_10);
        assert!(en::ench(en::DEPTH_STRIDER).is_none(), "1.7.10 aft.b 에는 물갈퀴가 없다");
        let mut w = Window::new(0, Kind::Enchant);
        w.ench.r17 = Some(JRandom::new(1));
        assert_eq!(props(&w).len(), 3);
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        assert!(en::ench(en::DEPTH_STRIDER).is_some());
    }
}
