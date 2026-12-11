//! ---- isrv12c ---- 1.12.2 조합법 책에서 누른 조합법을 조합칸에 놓기: pa.a(ln) → ne ServerRecipeBookHelper.a(oq, akt, boolean).
//! 정품 대조: ne.a(oq,akt,boolean)·a()(조합칸을 가방으로)·b()(놓기)·a(int,boolean)(몇 벌)·a(int,IntList)(칸 채우기)·a(agr,aip)(하나 옮기기)·c()(돌려놓을 자리 있나),
//! aec.d(aip) getSlotFor · aec.k() 빈 칸 · aec.c(aip) 안 쓴 같은 것 · aec.c(int,aip) 칸에 더하기(d(int,aip)) · aec.a(aef,false) 가방 세기, afy.a(aef) 조합칸 세기,
//! jm SPacketPlaceGhostRecipe 0x2B (재료가 모자라면). 재료 매칭은 v1122::recipe::Stacked (aef).

use super::*;
use crate::v1122::recipe::{self as rb, Stacked};

/// aec.b(aip, aip): 같은 아이템 · (하위 종류 없음 또는 같은 메타) · 같은 태그
fn same(a: &Item, b: &Item) -> bool {
    a.id == b.id && (!has_sub(a.id) || a.damage == b.damage) && a.tag == b.tag
}

/// aec.a(aip, aip): 더 얹을 수 있는 같은 것
fn can_stack_onto(have: &Option<Item>, it: &Item) -> bool {
    have.as_ref().is_some_and(|h| same(h, it) && h.max_stack() > 1 && (h.count as i32) < h.max_stack() && (h.count as i32) < 64)
}

fn inv_slot(srv: &Server, i: usize, k: usize) -> &Option<Item> {
    let inv = &srv.players[i].inv;
    if k == 40 {
        &inv.offhand
    } else {
        &inv.main[k]
    }
}

/// aec.d(aip): 든 칸 → 보조손(40) → 가방 0..36
fn slot_for(srv: &Server, i: usize, it: &Item) -> Option<usize> {
    let held = srv.players[i].inv.held;
    if can_stack_onto(inv_slot(srv, i, held), it) {
        return Some(held);
    }
    if can_stack_onto(inv_slot(srv, i, 40), it) {
        return Some(40);
    }
    (0..36).find(|&k| can_stack_onto(inv_slot(srv, i, k), it))
}

/// aec.k()
fn first_empty(srv: &Server, i: usize) -> Option<usize> {
    (0..36).find(|&k| srv.players[i].inv.main[k].is_none())
}

/// aec.c(int, aip) → d(int, aip): 그 칸에 더함 (칸이 비면 같은 것 0개로 만들고), 칸 한도·64 까지. 칸 없으면(-1) 가방 아무 데나 (i(aip))
fn add_one(srv: &mut Server, i: usize, slot: Option<usize>, it: &Item) {
    let Some(k) = slot else {
        let _ = srv.players[i].inv.add(it.clone());
        return;
    };
    let inv = &mut srv.players[i].inv;
    let s = if k == 40 { &mut inv.offhand } else { &mut inv.main[k] };
    match s {
        None => *s = Some(it.clone()),
        Some(h) => {
            let room = (h.max_stack().min(64) - h.count as i32).max(0);
            h.count += (it.count as i32).min(room) as i8;
        }
    }
}

/// ne.c(): 조합칸의 것마다 돌려놓을 자리(getSlotFor 또는 빈 칸)가 있나
fn has_room(srv: &Server, i: usize, grid: &[Option<Item>]) -> bool {
    grid.iter().flatten().all(|it| slot_for(srv, i, it).or_else(|| first_empty(srv, i)).is_some())
}

fn grid_of(srv: &Server, i: usize, w: &Window) -> Vec<Option<Item>> {
    if w.kind == Kind::Player {
        srv.players[i].inv.craft.to_vec()
    } else {
        w.grid.clone()
    }
}

/// ne.a(): 조합칸을 하나씩 가방으로 (자리 없으면 정품도 잃는다 — c() 가 먼저 막음), 그다음 조합칸·결과 비우기 (g.m · f.m)
fn clear_grid(srv: &mut Server, i: usize, w: &mut Window) {
    let n = if w.kind == Kind::Player { 4 } else { 9 };
    for k in 0..n {
        let s = 1 + k;
        while let Some(it) = get(srv, i, w, s) {
            let mut one = it.clone();
            one.count = 1;
            let slot = slot_for(srv, i, &one).or_else(|| first_empty(srv, i));
            add_one(srv, i, slot, &one);
            decr(srv, i, w, s, 1);
        }
    }
    if w.kind == Kind::Player {
        srv.players[i].inv.craft = Default::default();
    } else {
        w.grid = vec![None; 9];
    }
    w.result = None;
    w.recipe = None;
}

/// aec.c(aip) findSlotMatchingUnusedItem: 가방 0..36 에서 같은 것 (닳지·인챈트·이름 없는)
fn unused(srv: &Server, i: usize, it: &Item) -> Option<usize> {
    (0..36).find(|&k| srv.players[i].inv.main[k].as_ref().is_some_and(|h| same(it, h) && !rb::damaged(h) && !rb::enchanted(h) && !rb::named(h)))
}

/// ne.a(agr, aip): 하나 빼서 그 칸에 (비면 놓고, 있으면 1 늘림 — 정품도 한도 검사 없음)
fn move_one(srv: &mut Server, i: usize, w: &mut Window, s: usize, it: &Item) {
    let Some(k) = unused(srv, i, it) else { return };
    let Some(mut one) = srv.players[i].inv.main[k].clone() else { return };
    if one.count > 1 {
        srv.players[i].inv.main[k].as_mut().unwrap().count -= 1;
    } else {
        srv.players[i].inv.main[k] = None;
    }
    one.count = 1;
    match get(srv, i, w, s) {
        None => set(srv, i, w, s, Some(one)),
        Some(mut h) => {
            h.count += 1;
            set(srv, i, w, s, Some(h));
        }
    }
}

/// ne.a(int, IntList): 모양이면 그 너비·높이 안에서 줄마다, 남은 줄 칸은 건너뜀
fn fill(srv: &mut Server, i: usize, w: &mut Window, k: usize, n: i32, list: &[i32]) {
    let gw = if w.kind == Kind::Player { 2 } else { 3 };
    let (mut rw, mut rh) = (gw, gw);
    if let crate::craft::Recipe::Shaped12 { w: ww, h: hh, .. } = &crate::craft::tables().crafting[k] {
        rw = *ww;
        rh = *hh;
    }
    let mut slot = 1usize;
    let mut it = list.iter().peekable();
    let mut row = 0;
    while row < gw && rh != row {
        for col in 0..gw {
            if rw == col || it.peek().is_none() {
                slot += gw - col;
                break;
            }
            let key = *it.next().unwrap();
            match rb::stack_of(key) {
                None => slot += 1,
                Some(st) => {
                    for _ in 0..n {
                        move_one(srv, i, w, slot, &st);
                    }
                    slot += 1;
                }
            }
        }
        if it.peek().is_none() {
            break;
        }
        row += 1;
    }
}

/// ne.b()
fn place_more(srv: &mut Server, i: usize, w: &mut Window, k: usize, make_all: bool, st: &mut Stacked, all: &[Option<Vec<i32>>]) {
    let grid = grid_of(srv, i, w);
    let n = if w.kind == Kind::Player { 2 } else { 3 };
    let dir = srv.level.dir.clone();
    let maps = move |id: i16| map_scale(&dir, id);
    // akt.a(afy, amu): 지금 조합칸이 이 조합법에 맞나
    let matches = crate::craft::find(&crate::craft::Grid { slots: &grid, w: n, h: n }, &maps).is_some_and(|(_, r)| r == k);
    let max = st.biggest(all, None);
    if matches {
        let full = grid.iter().flatten().all(|g| (max.min(g.max_stack())) <= g.count as i32);
        if full {
            return;
        }
    }
    // ne.a(int, boolean)
    let mut want = 1;
    if make_all {
        want = max;
    } else if matches {
        want = 64;
        for g in grid.iter().flatten() {
            if want > g.count as i32 {
                want = g.count as i32;
            }
        }
        if want < 64 {
            want += 1;
        }
    }
    let mut list = Vec::new();
    if st.craft(all, Some(&mut list), want) {
        let mut m = want;
        for &key in &list {
            // aef.b(key).d(): 빈 것(0) 은 공기 = 64
            let ms = rb::stack_of(key).map(|s| s.max_stack()).unwrap_or(64);
            if ms < m {
                m = ms;
            }
        }
        if st.craft(all, Some(&mut list), m) {
            clear_grid(srv, i, w);
            fill(srv, i, w, k, m, &list);
        }
    }
}

/// pa.a(ln) (ext::PLACE_RECIPE): 창 번호 byte · 조합법 varint · 모두(시프트) bool
pub fn place(srv: &mut Server, i: usize, body: &[u8]) {
    let mut b = crate::proto::Buf::new(body);
    let (Ok(window), Ok(k), Ok(make_all)) = (b.i8(), b.varint(), b.bool()) else { return };
    if srv.players[i].spectator() || k < 0 || k as usize >= crate::craft::tables().book.len() {
        return;
    }
    let k = k as usize;
    let eid = srv.players[i].eid;
    let (mut w, open) = take_win(eid);
    // by.d == 창 번호 && by.c(oq) (거절당한 클릭 뒤 막힘 아님), ne.a: 아는 조합법이고 작업대(afz)·플레이어 창(agi)
    if w.id as i8 == window && w.can_craft && srv.players[i].rbook.knows(k) && matches!(w.kind, Kind::Player | Kind::Workbench) {
        let grid = grid_of(srv, i, &w);
        if has_room(srv, i, &grid) || srv.players[i].mode == 1 {
            let all = rb::ingredients(k);
            let mut st = Stacked::default();
            // aec.a(aef, false): 가방 36 칸만 (보조손 빼고) · afy.a(aef): 조합칸
            for it in srv.players[i].inv.main.iter().flatten() {
                st.account(it);
            }
            for it in grid.iter().flatten() {
                st.account(it);
            }
            if st.can_craft(&all, None) {
                place_more(srv, i, &mut w, k, make_all, &mut st, &all);
            } else {
                clear_grid(srv, i, &mut w);
                let mut o = Out::id(0x2B);
                o.i8(w.id as i8).varint(k as i32);
                srv.players[i].conn.send(crate::v1122::wire::raw12(o));
            }
            update_result(srv, i, &mut w);
            sync(srv, i, &mut w);
        }
    }
    put_win(eid, w, open);
}
