//! 화로 틱 (정품 alh TileEntityFurnace.c update, o canSmelt, n smeltItem) 과 불 켜진 블록 바꾸기 (ahb BlockFurnace.a setState).

use crate::container::tiles::{self, Pos};
use crate::craft;
use crate::proto::Item;
use crate::server::Server;

/// ---- isflat ---- 이 칸의 굽기 종류 (화로 None · 용광로 "blasting" · 훈연기 "smoking") — 1.16 AbstractFurnaceBlockEntity 의 recipeType
fn kind_at(srv: &Server, p: Pos) -> Option<&'static str> {
    crate::flat::cook_kind(srv.world.get(p.0, p.1, p.2))
}

/// 종류에 맞는 조합법 (화로 = craft::smelt 그대로, 용광로·훈연기 = 데이터팩 blasting·smoking)
fn recipe(kind: Option<&'static str>, it: &Item) -> Option<&'static craft::Smelt> {
    match kind {
        None => craft::smelt(it),
        Some(k) => crate::flat::cook_recipe(k, it),
    }
}

/// alh.o() canSmelt
fn can_smelt_k(kind: Option<&'static str>, items: &[Option<Item>]) -> bool {
    let Some(input) = &items[0] else { return false };
    let Some(r) = recipe(kind, input) else { return false };
    match &items[2] {
        None => true,
        Some(o) => {
            if !(o.id == r.out.id && o.damage == r.out.damage) {
                return false;
            }
            (o.count < 64 && (o.count as i32) < o.max_stack()) || (o.count as i32) < r.out.max_stack()
        }
    }
}

pub fn tick(srv: &mut Server, p: Pos) {
    let kind = kind_at(srv, p);
    // 1.16 AbstractFurnaceBlockEntity: 화로 200 틱, 용광로·훈연기 100 틱 (조합법 cookingtime — 정품 vanilla 값이 모두 그렇다)
    let total = if kind.is_some() { 100 } else { 200 };
    let can_smelt = |items: &[Option<Item>]| can_smelt_k(kind, items);
    let smelt_item = |items: &mut [Option<Item>]| smelt_item_k(kind, items);
    let (was, now) = tiles::with(|t| {
        let Some(f) = t.map.get_mut(&p) else { return (false, false) };
        let was = f.burn > 0;
        // ---- isflat ---- 칸 0 을 바꾸면 tiles::set 이 200 으로 되돌린다 — 용광로·훈연기는 100
        if total != 200 && f.cook_total == 200 {
            f.cook_total = total;
        }
        let mut changed = false;
        if f.burn > 0 {
            f.burn -= 1;
        }
        if f.burn > 0 || (f.items[1].is_some() && f.items[0].is_some()) {
            if f.burn == 0 && can_smelt(&f.items) {
                f.burn = craft::burn_time(f.items[1].as_ref());
                f.burn_total = f.burn;
                if f.burn > 0 {
                    changed = true;
                    if let Some(fuel) = &mut f.items[1] {
                        fuel.count -= 1;
                        if fuel.count == 0 {
                            f.items[1] = craft::container_item(fuel.id);
                        }
                    }
                }
            }
            if f.burn > 0 && can_smelt(&f.items) {
                f.cook += 1;
                if f.cook == f.cook_total {
                    f.cook = 0;
                    f.cook_total = total;
                    smelt_item(&mut f.items);
                    changed = true;
                }
            } else {
                f.cook = 0;
            }
        } else if f.burn <= 0 && f.cook > 0 {
            f.cook = (f.cook - 2).clamp(0, f.cook_total.max(0));
        }
        // 진행값만 바뀌어도 저장할 것이 생긴다 (정품은 markDirty 를 바뀐 경우에만 — 여기선 늘 표시)
        let _ = changed;
        f.dirty = true;
        (was, f.burn > 0)
    });
    if was != now {
        // ---- isflat ---- 용광로·훈연기: lit 속성 (AbstractFurnaceBlockEntity.tick 의 setBlock(LIT))
        if kind.is_some() {
            if let Some((b, k)) = crate::flat::ext(srv.world.get(p.0, p.1, p.2)) {
                let n = b.with(k, "lit", if now { "true" } else { "false" });
                crate::tick::set_block(srv, p.0, p.1, p.2, b.raw(n));
            }
            return;
        }
        // ahb.a(boolean, adm, cj): 61 ↔ 62, 방향 유지, 블록 엔티티 유지
        let st = srv.world.get(p.0, p.1, p.2);
        let id = if now { 62 } else { 61 };
        crate::tick::set_block(srv, p.0, p.1, p.2, (id << 4) | (st & 15));
    }
}

/// alh.n() smeltItem
fn smelt_item_k(kind: Option<&'static str>, items: &mut [Option<Item>]) {
    if !can_smelt_k(kind, items) {
        return;
    }
    let r = recipe(kind, items[0].as_ref().unwrap()).unwrap();
    match &mut items[2] {
        None => items[2] = Some(r.out.clone()),
        Some(o) if o.id == r.out.id => o.count += 1,
        _ => {}
    }
    let input = items[0].as_mut().unwrap();
    // 젖은 스펀지 + 연료 칸 빈 양동이 → 물 양동이
    if input.id == 19 && input.damage == 1 && items[1].as_ref().is_some_and(|f| f.id == 325) {
        items[1] = Some(Item::new(326, 1, 0));
    }
    let input = items[0].as_mut().unwrap();
    input.count -= 1;
    if input.count <= 0 {
        items[0] = None;
    }
}
