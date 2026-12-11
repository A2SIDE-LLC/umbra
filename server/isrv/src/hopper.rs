//! 호퍼 (정품 alj TileEntityHopper): 8틱마다 앞(meta&7 방향) 인벤토리로 하나 밀고, 위 인벤토리/바닥 아이템에서 하나 당김.
//! 옆면 규칙 (ot ISidedInventory): 화로 alh (위 → 0, 아래 → 2·1, 옆 → 1), 양조대 akx (위 → 3, 그 밖 → 0·1·2).
//! 정품과 다른 점: 레드스톤으로 끄기(meta 8)는 블록 meta 를 읽기만 한다 (meta 를 바꾸는 쪽은 redstone.rs 에 아직 없음). 광산 수레 호퍼·상자 수레 없음.

use crate::container::tiles::{self, Pos, TKind};
use crate::craft;
use crate::proto::{Item, Out};
use crate::server::Server;

/// 면 (cq): 0 아래 1 위 2 북 3 남 4 서 5 동
type Side = Option<u8>;

/// 한 덩어리 인벤토리 (큰 상자는 두 타일)
pub struct Target {
    pub kind: TKind,
    pub slots: Vec<(Pos, usize)>,
}

/// alj.b(adm, double, double, double) getInventoryAtPosition (블록 엔티티만; 큰 상자는 afs.f 로 합침)
pub fn inventory_at(srv: &mut Server, x: i32, y: i32, z: i32) -> Option<Target> {
    let p = (x, y, z);
    let kind = tiles::ensure(srv, p)?;
    // ---- blk1165 ---- 독서대 cdb·모닥불 ccm 은 Container 가 아님 (Clearable 만) — 호퍼가 못 봄
    if matches!(kind, TKind::Lectern | TKind::Campfire) {
        return None;
    }
    if kind == TKind::Chest {
        let parts = crate::container::chest_parts(srv, p)?;
        let slots = parts.iter().flat_map(|q| (0..27).map(move |k| (*q, k))).collect();
        return Some(Target { kind, slots });
    }
    Some(Target { kind, slots: (0..kind.size()).map(|k| (p, k)).collect() })
}

/// ot.a(cq) getSlotsForFace (옆면이 없는 인벤토리는 전부)
pub(crate) fn face_slots(t: &Target, side: Side) -> Vec<usize> {
    match (t.kind, side) {
        (TKind::Furnace, Some(0)) => vec![2, 1],
        (TKind::Furnace, Some(1)) => vec![0],
        (TKind::Furnace, Some(_)) => vec![1],
        // ---- fix12s-core ---- 1.12 avk.a(fa): 위 {3} · 아래 {0,1,2,3} · 옆 {0,1,2,4}
        (TKind::Brewing, Some(1)) => vec![3],
        (TKind::Brewing, Some(0)) if crate::ver::current().v19() => vec![0, 1, 2, 3],
        (TKind::Brewing, Some(_)) if crate::ver::current().v19() => vec![0, 1, 2, 4],
        (TKind::Brewing, Some(_)) => vec![0, 1, 2],
        // ---- mods v6 컨테이너 ---- 정의 faces (ISidedInventory.getSlotsForFace), 없으면 모든 칸
        (TKind::V5(_), _) => match t.kind.v5_inv() {
            Some(d) => d.inventory.as_ref().map(|i| i.face_slots(side)).unwrap_or_default(),
            None => vec![],
        },
        _ => (0..t.slots.len()).collect(),
    }
}

/// og.b(int, zx) isItemValidForSlot
fn valid_for(t: &Target, k: usize, it: &Item) -> bool {
    match t.kind {
        TKind::Furnace => match k {
            2 => false,
            1 => craft::burn_time(Some(it)) > 0 || it.id == 325,
            _ => true,
        },
        // ---- fix12s-core ---- 1.12 avk.b(int, aip): 병 칸은 비었을 때만
        TKind::Brewing if crate::ver::current().v19() => crate::brewing::valid12(k, it, tget(t, k).is_none()),
        TKind::Brewing => {
            if k == 3 {
                crate::potion::ingredient(it).is_some()
            } else {
                it.id == 373 || it.id == 374
            }
        }
        // ---- mods v6 컨테이너 ---- og.b isItemValidForSlot = 칸 규칙 (+ 칸 max 가 다 찼으면 안 들어감은 insert 에서)
        TKind::V5(_) => t.kind.v5_inv().is_some_and(|d| d.inventory.as_ref().is_some_and(|i| i.rules.get(k).is_some_and(|r| crate::v5::inv::accepts(&r.accept, it.id, it.damage)))),
        _ => true,
    }
}

/// ---- mods v6 컨테이너 ---- 칸 최대 (og.q_ getInventoryStackLimit 자리 — 정의 칸 max)
fn slot_max(t: &Target, k: usize, it: &Item) -> i32 {
    match t.kind {
        TKind::V5(_) => t.kind.v5_inv().and_then(|d| d.inventory.as_ref().map(|i| i.limit(k, it.id, it.max_stack()))).unwrap_or(0),
        _ => it.max_stack(),
    }
}

/// ot.b(int, zx, cq) canExtractItem
pub(crate) fn can_extract(t: &Target, k: usize, it: &Item, side: Side) -> bool {
    // ---- mods v6 컨테이너 ---- 칸 규칙 extract
    if let TKind::V5(_) = t.kind {
        return t.kind.v5_inv().is_some_and(|d| d.inventory.as_ref().is_some_and(|i| i.rules.get(k).is_some_and(|r| r.extract)));
    }
    // ---- fix12s-core ---- 1.12 avk.b(int, aip, fa): 재료 칸(3)에선 유리병만 뺀다 (드래곤 숨의 남은 병)
    if t.kind == TKind::Brewing && k == 3 && crate::ver::current().v19() {
        return it.id == crate::brewing::GLASS_BOTTLE;
    }
    if t.kind == TKind::Furnace && side == Some(0) && k == 1 {
        return it.id == 326 || it.id == 325;
    }
    true
}

pub(crate) fn tget(t: &Target, k: usize) -> Option<Item> {
    let (p, s) = t.slots[k];
    tiles::get(p, s)
}
pub(crate) fn tset(t: &Target, k: usize, v: Option<Item>) {
    let (p, s) = t.slots[k];
    tiles::set(p, s, v);
}

/// alj.a(zx, zx) canCombine
fn can_combine(a: &Item, b: &Item) -> bool {
    a.id == b.id && a.damage == b.damage && (a.count as i32) <= a.max_stack() && a.tag == b.tag
}

/// alj.c(og, zx, int, cq) insertStack
fn insert_into(t: &Target, mut it: Item, k: usize, _side: Side) -> Option<Item> {
    let have = tget(t, k);
    // alj.a(og, zx, int, cq) canInsertItemInSlot: isItemValidForSlot && (옆면 있으면 canInsertItem = 같은 판정)
    if valid_for(t, k, &it) {
        let mut moved = false;
        let max = slot_max(t, k, &it);
        match have {
            // ---- mods v6 컨테이너 ---- 칸 max 보다 많으면 max 만 (정품 화로·상자는 64 라 같은 갈래)
            None if (it.count as i32) > max => {
                if max > 0 {
                    let mut part = it.clone();
                    part.count = max as i8;
                    tset(t, k, Some(part));
                    it.count -= max as i8;
                    moved = true;
                }
            }
            None => {
                tset(t, k, Some(it.clone()));
                it.count = 0;
                moved = true;
            }
            Some(mut h) if can_combine(&h, &it) => {
                let room = (max - h.count as i32).max(0);
                let n = (it.count as i32).min(room);
                it.count -= n as i8;
                h.count += n as i8;
                tset(t, k, Some(h));
                moved = n > 0;
            }
            _ => {}
        }
        if moved && t.kind == TKind::Hopper {
            // 받은 호퍼가 막 옮긴 참이 아니면 8틱 쉼 (alj.o() isOnTransferCooldown <= 1)
            let p = t.slots[0].0;
            tiles::with(|x| {
                if let Some(h) = x.map.get_mut(&p) {
                    if h.cooldown <= 1 {
                        h.cooldown = 8;
                    }
                }
            });
        }
    }
    if it.count <= 0 {
        None
    } else {
        Some(it)
    }
}

/// alj.a(og, zx, cq) putStackInInventoryAllSlots: 남은 것 (None = 다 들어감)
pub fn put(t: &Target, it: Item, side: Side) -> Option<Item> {
    let mut cur = Some(it);
    let slots = if side.is_some() { face_slots(t, side) } else { (0..t.slots.len()).collect() };
    for k in slots {
        let Some(c) = cur.take() else { break };
        if c.count <= 0 {
            break;
        }
        cur = insert_into(t, c, k, side);
    }
    cur.filter(|c| c.count > 0)
}

fn is_full(t: &Target, side: Side) -> bool {
    face_slots(t, side).into_iter().all(|k| tget(t, k).is_some_and(|i| i.count as i32 >= slot_max(t, k, &i)))
}
fn is_empty(t: &Target, side: Side) -> bool {
    face_slots(t, side).into_iter().all(|k| tget(t, k).is_none())
}

/// meta & 7 → 면 → 칸 차이
fn facing_offset(f: u16) -> (i32, i32, i32) {
    match f {
        0 => (0, -1, 0),
        1 => (0, 1, 0),
        2 => (0, 0, -1),
        3 => (0, 0, 1),
        4 => (-1, 0, 0),
        _ => (1, 0, 0),
    }
}
fn opposite(f: u16) -> u8 {
    match f {
        0 => 1,
        1 => 0,
        2 => 3,
        3 => 2,
        4 => 5,
        _ => 4,
    }
}

pub fn tick(srv: &mut Server, p: Pos) {
    let cd = tiles::with(|t| {
        let h = t.map.get_mut(&p)?;
        h.cooldown -= 1;
        Some(h.cooldown)
    });
    let Some(cd) = cd else { return };
    if cd > 0 {
        return;
    }
    tiles::with(|t| {
        if let Some(h) = t.map.get_mut(&p) {
            h.cooldown = 0;
        }
    });
    update(srv, p);
}

/// alj.m() updateHopper
fn update(srv: &mut Server, p: Pos) {
    let meta = srv.world.get(p.0, p.1, p.2) & 15;
    if meta & 8 == 8 {
        return;
    }
    let me = Target { kind: TKind::Hopper, slots: (0..5).map(|k| (p, k)).collect() };
    let mut moved = false;
    if !is_empty(&me, None) {
        moved = push(srv, p, &me, meta & 7);
    }
    if !is_full(&me, None) {
        moved = pull(srv, p, &me) || moved;
    }
    if moved {
        tiles::with(|t| {
            if let Some(h) = t.map.get_mut(&p) {
                h.cooldown = 8;
                h.dirty = true;
            }
        });
    }
}

/// alj.r(): 앞 인벤토리로 하나
fn push(srv: &mut Server, p: Pos, me: &Target, facing: u16) -> bool {
    let (dx, dy, dz) = facing_offset(facing);
    let Some(t) = inventory_at(srv, p.0 + dx, p.1 + dy, p.2 + dz) else { return false };
    let side = Some(opposite(facing));
    if is_full(&t, side) {
        return false;
    }
    for k in 0..5 {
        let Some(it) = tget(me, k) else { continue };
        let mut one = it.clone();
        one.count = 1;
        let mut rest = it.clone();
        rest.count -= 1;
        tset(me, k, if rest.count <= 0 { None } else { Some(rest) });
        if put(&t, one, side).is_none() {
            return true;
        }
        tset(me, k, Some(it));
    }
    false
}

/// alj.a(ali): 위 인벤토리에서 하나, 없으면 위 칸 바닥 아이템
fn pull(srv: &mut Server, p: Pos, me: &Target) -> bool {
    if let Some(src) = inventory_at(srv, p.0, p.1 + 1, p.2) {
        let side = Some(0u8);
        if is_empty(&src, side) {
            return false;
        }
        for k in face_slots(&src, side) {
            let Some(it) = tget(&src, k) else { continue };
            if !can_extract(&src, k, &it, side) {
                continue;
            }
            let mut one = it.clone();
            one.count = 1;
            let mut rest = it.clone();
            rest.count -= 1;
            tset(&src, k, if rest.count <= 0 { None } else { Some(rest) });
            if put(me, one, None).is_none() {
                return true;
            }
            tset(&src, k, Some(it));
        }
        return false;
    }
    // alj.a(adm, double, double, double): 가운데 (x+.5, y+1.5, z+.5) 의 ±0.5 상자와 겹치는 아이템
    let (x0, y0, z0) = (p.0 as f64, p.1 as f64 + 1.0, p.2 as f64);
    let mut pkts = Vec::new();
    let mut done = false;
    for e in srv.entities.iter_mut() {
        if e.removed {
            continue;
        }
        let crate::entity::Kind::Item { item, .. } = &mut e.kind else { continue };
        // 아이템 상자 0.25×0.25 (반폭 0.125)
        let hit = e.x + 0.125 > x0 && e.x - 0.125 < x0 + 1.0 && e.y + 0.25 > y0 && e.y < y0 + 1.0 && e.z + 0.125 > z0 && e.z - 0.125 < z0 + 1.0;
        if !hit {
            continue;
        }
        match put(me, item.clone(), None) {
            None => {
                e.removed = true;
                done = true;
                break;
            }
            Some(left) => {
                if left.count != item.count {
                    *item = left;
                    let mut m = Out::id(0x1C);
                    m.varint(e.eid).u8((5 << 5) | 10).slot(Some(item)).u8(0x7F);
                    pkts.push(m);
                }
            }
        }
    }
    for m in pkts {
        srv.broadcast(m);
    }
    done
}
