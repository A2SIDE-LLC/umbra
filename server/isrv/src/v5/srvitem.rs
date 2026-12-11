//! v5 4단계 — 아이템 서버 훅과 서버 전용 import 모듈 `mc_srv_item` (isrv 만 링크 — 클라는 트랩). docs/lanes/mods-v5.md §13.
//!
//! - **훅**: export `mc_item_hook(ev, item, eid, x, y, z, c, damage) -> i32` (선택). 정품 아이템 갈래 자리에서 부른다:
//!   1 use (zw.a(zx, adm, wn) onItemRightClick — items::use_item 맨 앞, 1 = 정품 쓰기 안 함),
//!   2 hit_entity (zw.a(zx, pr, pr) hitEntity — 때린 뒤, 정품 도구 닳기 앞, c = 맞은 eid),
//!   3 use_on_block (zw.a(zx, wn, adm, cj, cq, …) onItemUse — items::use_on_block 맨 앞, c = 누른 면, 1 = 처리함).
//!   `item` = 그 모드가 `reg::item_def` 로 받은 순번. 예산·트랩 규칙은 블록 훅과 같다 (같은 예산 창, 트랩·6 ms 넘김 = 그 모드만 내림).
//! - 훅 안에서 `mc_srv_block` 도 쓸 수 있다 (같은 서버 주소). 훅이 깨운 v5 블록 훅은 줄에 섰다가 이 훅 뒤에 돈다 (logic::drain).
//! - `mc_srv_item` 함수는 훅·`mc_server_tick` 안에서만 서버를 본다 (밖이면 -1).

use super::item::hook;
use super::run::{mem_of, slice, SState};
use crate::proto::Item;
use crate::server::Server;
use wasmtime::{Caller, Linker};

const M: &str = super::MOD_SRV_ITEM;

fn server<'a>(c: &mut Caller<'_, SState>) -> Option<&'a mut Server> {
    let p = c.data().srv;
    if p == 0 {
        return None;
    }
    // 안전: srvblock::server 와 같다 — 훅 호출 동안만 두는 &mut Server 주소, 그동안 바깥은 서버를 만지지 않는다
    Some(unsafe { &mut *(p as *mut Server) })
}

fn player(srv: &Server, eid: i32) -> Option<usize> {
    srv.players.iter().position(|p| p.joined && !p.dead && p.eid == eid)
}

/// 이 아이템 번호가 v5 아이템이고 이 사건 훅을 받나
#[inline]
pub fn wants(id: i16, ev: i32) -> bool {
    id >= super::ITEM_MIN as i16 && super::item::def(id as i32).is_some_and(|d| d.wants(ev))
}

/// 훅 하나 부르기 (실행기를 서버에서 떼어 둔 동안). 받지 않는 아이템이면 0
fn fire(srv: &mut Server, ev: i32, id: i16, args: [i32; 6]) -> i32 {
    if !wants(id, ev) {
        return 0;
    }
    let Some(v) = srv.v5.as_mut() else { return 0 };
    // 훅 안에서 다시 불리는 일은 없지만(아이템 사건은 플레이어 패킷에서만) 혹시면 건너뛴다
    if v.busy {
        return 0;
    }
    let Some(&(mi, local)) = v.item_owner.get(&(id as u16)) else { return 0 };
    let Some(mut runner) = v.runner.take() else { return 0 };
    v.busy = true;
    let ptr = srv as *mut Server as usize;
    let r = runner.call_item_hook(ptr, mi, (ev, local, args[0], args[1], args[2], args[3], args[4], args[5]));
    if let Some(v) = srv.v5.as_mut() {
        v.runner = Some(runner);
        v.busy = false;
    }
    super::logic::drain(srv);
    r
}

/// items::use_item 맨 앞: 든 v5 아이템의 use 훅. true = 모드가 처리함 (정품 쓰기·먹기 안 함)
pub fn on_use(srv: &mut Server, i: usize, held: &Item) -> bool {
    let eid = srv.players[i].eid;
    fire(srv, hook::USE, held.id, [eid, 0, 0, 0, 0, held.damage as i32]) != 0
}

// ---- RTM-B ---- `using` 정의 아이템의 쓰는 중 (wn.f itemInUseCount). 플레이어 eid → (아이템 id, 남은 틱)
thread_local! {
    static USING: std::cell::RefCell<std::collections::HashMap<i32, (i16, u32)>> = Default::default();
}

/// items::use_item 의 use 훅 뒤: `using` 정의가 있고 조건이 맞으면 wn.a(zx, int) setItemInUse. true = 시작함
pub fn start_using(srv: &mut Server, i: usize, held: &Item) -> bool {
    let Some(u) = super::item::def(held.id as i32).and_then(|d| d.starts_using(held.damage)) else { return false };
    let eid = srv.players[i].eid;
    srv.players[i].using = Some(srv.tick);
    USING.with(|m| m.borrow_mut().insert(eid, (held.id, u.duration)));
    true
}

/// tick.rs 플레이어 틱의 쓰기 자리 (wn.t_ 119-131): 쓰는 중이면 zw.onUsingTick(count) → --count == 0 이면 onItemUseFinish (S1A 9).
/// 든 것이 바뀌면 멈춘다 (bV clearItemInUse). 이 갈래를 맡았으면 true
pub fn using_tick(srv: &mut Server, i: usize) -> bool {
    let eid = srv.players[i].eid;
    let Some((id, count)) = USING.with(|m| m.borrow().get(&eid).copied()) else { return false };
    if srv.players[i].using.is_none() {
        USING.with(|m| m.borrow_mut().remove(&eid));
        return false;
    }
    let Some(held) = srv.players[i].inv.held_item().cloned().filter(|h| h.id == id) else {
        srv.players[i].using = None;
        USING.with(|m| m.borrow_mut().remove(&eid));
        return true;
    };
    fire(srv, hook::USING, id, [eid, 0, 0, 0, count as i32, held.damage as i32]);
    let left = count - 1;
    if left == 0 || srv.players.get(i).is_none_or(|p| p.using.is_none()) {
        USING.with(|m| m.borrow_mut().remove(&eid));
        if let Some(p) = srv.players.get_mut(i) {
            if p.using.is_some() {
                p.using = None;
                let mut o = crate::proto::Out::id(0x1A);
                o.i32(p.eid).i8(9);
                p.conn.send(o);
            }
        }
    } else {
        USING.with(|m| m.borrow_mut().insert(eid, (id, left)));
    }
    true
}

/// items::use_on_block 맨 앞: true = 처리함 (블록 놓기로 가지 않음)
pub fn on_use_on_block(srv: &mut Server, i: usize, held: &Item, x: i32, y: i32, z: i32, face: u8) -> bool {
    let eid = srv.players[i].eid;
    fire(srv, hook::USE_ON_BLOCK, held.id, [eid, x, y, z, face as i32, held.damage as i32]) != 0
}

/// 때린 뒤 (wn.attackTargetEntityWithCurrentItem 의 zx.a(pr, wn) hitEntity 자리, 정품 도구 닳기 앞)
pub fn on_hit_entity(srv: &mut Server, i: usize, target: i32) {
    let Some(held) = srv.players[i].inv.held_item().cloned() else { return };
    let eid = srv.players[i].eid;
    fire(srv, hook::HIT_ENTITY, held.id, [eid, 0, 0, 0, target, held.damage as i32]);
}

// ---- eng3 ---- 조합 훅 동안의 조합칸 (craft_slot·craft_nbt 가 읽는다)
thread_local! {
    static CRAFT_GRID: std::cell::RefCell<Option<Vec<Option<Item>>>> = const { std::cell::RefCell::new(None) };
}

/// ---- eng3 ---- container::update_result 에서 맞은 결과가 `craft` 훅을 받는 v5 아이템이면 모드가 손상값을 정한다
/// (원본 SBW SeaMineUpgradeRecipe.assemble — 재료 손상값을 보고 결과 손상값). None = 결과 없음
pub fn on_craft(srv: &mut Server, i: usize, grid: &[Option<Item>], n: usize, out: Item) -> Option<Item> {
    if !wants(out.id, hook::CRAFT) {
        return Some(out);
    }
    let eid = srv.players[i].eid;
    CRAFT_GRID.with(|g| *g.borrow_mut() = Some(grid.to_vec()));
    let r = fire(srv, hook::CRAFT, out.id, [eid, n as i32, out.count as i32, 0, 0, out.damage as i32]);
    CRAFT_GRID.with(|g| *g.borrow_mut() = None);
    craft_result(out, r)
}

/// 훅이 돌려준 값 → 결과 (0 그대로 · n > 0 손상값 n − 1 (32767 까지) · 음수 없음)
pub fn craft_result(mut out: Item, r: i32) -> Option<Item> {
    match r {
        0 => Some(out),
        r if r > 0 => {
            out.damage = (r - 1).min(32767) as i16;
            Some(out)
        }
        _ => None,
    }
}

fn craft_slot_of(slot: i32) -> Option<Option<Item>> {
    CRAFT_GRID.with(|g| g.borrow().as_ref().and_then(|v| usize::try_from(slot).ok().and_then(|k| v.get(k).cloned())))
}

pub fn link(l: &mut Linker<SState>) {
    use crate::v5::hosttrace::HostLink;
    // ---- eng3 ---- craft_slot(칸, ptr) -> 0 / -1: craft 훅 안에서 조합칸 하나 (왼→오·위→아래, 2×2 는 0..3). held 와 같은 8 바이트 (빈칸이면 id -1).
    // 훅 밖·칸 밖이면 -1
    l.host(M, "craft_slot", |mut c: Caller<'_, SState>, slot: i32, p: i32| -> i32 {
        let Some(it) = craft_slot_of(slot) else { return -1 };
        let (id, count, dmg) = it.map(|h| (h.id, h.count, h.damage)).unwrap_or((-1, 0, 0));
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        let p = p as u32 as usize;
        let Some(dst) = p.checked_add(8).and_then(|e| mem.get_mut(p..e)) else { return -1 };
        dst[0..2].copy_from_slice(&id.to_le_bytes());
        dst[2] = count as u8;
        dst[3] = 0;
        dst[4..6].copy_from_slice(&dmg.to_le_bytes());
        dst[6] = 0;
        dst[7] = 0;
        0
    })
    .unwrap();
    // ---- eng3 ---- craft_nbt(칸, ptr, cap) -> 전체 길이 / -1: 그 칸 아이템의 tag (이름 없는 NBT 바이너리, nbt_get 과 같은 꼴). 태그 없으면 0
    l.host(M, "craft_nbt", |mut c: Caller<'_, SState>, slot: i32, p: i32, cap: i32| -> i32 {
        let Some(it) = craft_slot_of(slot) else { return -1 };
        let b = it.and_then(|h| h.tag).map(|t| crate::nbt::write(&t)).unwrap_or_default();
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        let n = b.len().min(cap.max(0) as usize);
        let p = p as u32 as usize;
        let Some(dst) = p.checked_add(n).and_then(|e| mem.get_mut(p..e)) else { return -1 };
        dst.copy_from_slice(&b[..n]);
        b.len() as i32
    })
    .unwrap();
    // held(eid, ptr) -> 0 / -1: 8바이트 = 아이템 id i16le · 개수 i8 · 0 · 손상값 i16le · 0 0 (빈손이면 id -1)
    l.host(M, "held", |mut c: Caller<'_, SState>, eid: i32, p: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(i) = player(srv, eid) else { return -1 };
        let (id, count, dmg) = srv.players[i].inv.held_item().map(|h| (h.id, h.count, h.damage)).unwrap_or((-1, 0, 0));
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        let p = p as u32 as usize;
        let Some(dst) = p.checked_add(8).and_then(|e| mem.get_mut(p..e)) else { return -1 };
        dst[0..2].copy_from_slice(&id.to_le_bytes());
        dst[2] = count as u8;
        dst[3] = 0;
        dst[4..6].copy_from_slice(&dmg.to_le_bytes());
        dst[6] = 0;
        dst[7] = 0;
        0
    })
    .unwrap();
    // damage_held(eid, n) -> 1 부서짐 / 0 / -1: zx.a(int, pr) damageItem — 창작은 안 닳음, 내구성(unbreaking) 건너뛰기, 부서지면 없앰 + stat.breakItem
    l.host(M, "damage_held", |mut c: Caller<'_, SState>, eid: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(i) = player(srv, eid) else { return -1 };
        if !(0..=32767).contains(&n) {
            return -1;
        }
        if srv.players[i].creative() {
            return 0;
        }
        let h = srv.players[i].inv.held;
        let Some(it) = srv.players[i].inv.main[h].as_mut() else { return -1 };
        if crate::block::item(it.id as i32).map(|r| r.max_damage).unwrap_or(0) <= 0 {
            return -1;
        }
        let broke = crate::enchant::with_rng(|r| crate::enchant::damage_item(it, n, false, r));
        if broke {
            let stat = format!("stat.breakItem.{}", crate::block::item(it.id as i32).map(|r| if r.name.contains(':') { r.name.to_string() } else { format!("minecraft.{}", r.name) }).unwrap_or_default());
            srv.players[i].inv.main[h] = None;
            srv.add_stat(i, &stat, 1);
        }
        srv.send_slot(i, 36 + h as i16);
        broke as i32
    })
    .unwrap();
    // consume_held(eid, n) -> 남은 개수 / -1: 창작은 안 줄어듦 (정품 아이템들의 `if (!wn.bA.d) --zx.b`)
    l.host(M, "consume_held", |mut c: Caller<'_, SState>, eid: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(i) = player(srv, eid) else { return -1 };
        if !(0..=64).contains(&n) {
            return -1;
        }
        let creative = srv.players[i].creative();
        let h = srv.players[i].inv.held;
        let Some(it) = srv.players[i].inv.main[h].as_mut() else { return -1 };
        if !creative {
            it.count = (it.count as i32 - n).max(0) as i8;
        }
        let left = it.count as i32;
        if left <= 0 {
            srv.players[i].inv.main[h] = None;
        }
        srv.send_slot(i, 36 + h as i16);
        left
    })
    .unwrap();
    // give(eid, item, count, meta) -> 0 / -1: 인벤토리에 넣고 남으면 발밑에 떨굼 (wn.a(zx) addItemStackToInventory → 못 넣으면 dropPlayerItem)
    l.host(M, "give", |mut c: Caller<'_, SState>, eid: i32, item: i32, count: i32, meta: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(i) = player(srv, eid) else { return -1 };
        if !(1..=64).contains(&count) || !(0..=32767).contains(&meta) || crate::block::item(item).is_none() || super::item::def(item).is_some_and(|d| d.missing) || !srv.props.ver.has_item(item, meta) {
            return -1;
        }
        let left = srv.players[i].inv.add(Item::new(item as i16, count as i8, meta as i16));
        srv.send_inventory(i);
        if let Some(left) = left {
            crate::entity::drop_from_player(srv, i, left, false);
        }
        0
    })
    .unwrap();
    // num(이름) -> 내 아이템 이름 → 이 세계 번호 (-1 = 없음)
    l.host(M, "num", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        let Some(name) = slice(mem, p, n).and_then(|b| std::str::from_utf8(b).ok()) else { return -1 };
        let full = format!("{}:{name}", st.id);
        super::item::with(|s| s.num(&full)).map(|n| n as i32).unwrap_or(-1)
    })
    .unwrap();
}
