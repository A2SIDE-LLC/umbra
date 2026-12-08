//! ---- mods v6 컨테이너 ---- 서버 쪽: 컨테이너 훅 부르기 + import 모듈 `mc_container`(묶음 `container`) · `mc_store`(묶음 `store`).
//! docs/lanes/mods-v6-container.md.
//!
//! - 훅 export `mc_container_hook(ev, blk, x, y, z, a, b) -> i32` (선택): 사건은 [`super::inv::ev`]. 정의 `inventory.hooks` 에 적은 것만.
//!   예산·트랩·epoch 규칙은 3단계 블록 훅과 같은 창. 훅 안에서 블록 훅·다른 컨테이너 훅이 깨면 줄에 세웠다가 끝난 뒤.
//! - `mc_container` 는 **어느 컨테이너든**(정품 상자·화로·호퍼… · 다른 모드의 v5 컨테이너) 정품 IInventory/ISidedInventory 규칙
//!   (호퍼와 같은 코드 hopper.rs)으로 넣고 빼는 「아이템 핸들러」다 — 모드끼리 아이템을 옮기는 공용 약속 (파이프 → 남의 기계).
//!   칸을 직접 쓰는 `set`·진행값 `prop` 은 **이 모드가 등록한 블록**의 컨테이너만.
//! - `mc_store` 는 세계마다 모드마다 키-값 저장소 (v5/store.rs). 훅·틱 밖(`mc_server_init`)에서도 된다.

use super::inv::ev;
use super::run::{mem_of, slice, SState};
use crate::container::tiles::{self, Pos, TKind};
use crate::hopper::{self, Target};
use crate::proto::Item;
use crate::server::Server;
use std::cell::RefCell;
use std::collections::VecDeque;
use wasmtime::{Caller, Linker};

/// 훅 안에서 깬 컨테이너 사건 (자리, 사건, a, b)
const QUEUE_MAX: usize = 4096;
thread_local! {
    static QUEUE: RefCell<VecDeque<(Pos, i32, i32, i32)>> = const { RefCell::new(VecDeque::new()) };
}

fn wants(srv: &Server, p: Pos, e: i32) -> Option<u16> {
    let num = srv.world.get(p.0, p.1, p.2) >> 4;
    let d = TKind::V5(num).v5_inv()?;
    (d.inventory.as_ref()?.hooks & ev::bit(e) != 0).then_some(num)
}

/// 컨테이너 사건 하나 (받지 않는 블록이면 아무것도 안 함)
pub fn fire(srv: &mut Server, p: Pos, e: i32, a: i32, b: i32) {
    if wants(srv, p, e).is_none() {
        return;
    }
    let busy = srv.v5.as_ref().is_some_and(|v| v.busy);
    if busy {
        QUEUE.with(|q| {
            let mut q = q.borrow_mut();
            if q.len() < QUEUE_MAX {
                q.push_back((p, e, a, b));
            }
        });
        return;
    }
    call_now(srv, p, e, a, b);
    // 훅 안에서 깬 것들 (블록 훅·컨테이너 훅·칸 바뀜)
    let mut n = 0;
    loop {
        super::logic::drain(srv);
        let more: Vec<(Pos, usize, u8)> = tiles::take_v5_changed();
        for (q, k, c) in more {
            QUEUE.with(|x| x.borrow_mut().push_back((q, ev::CHANGED, k as i32, c as i32)));
        }
        let Some((q, e2, a2, b2)) = QUEUE.with(|x| x.borrow_mut().pop_front()) else { break };
        n += 1;
        if n > super::logic::DRAIN_MAX {
            let left = QUEUE.with(|x| {
                let l = x.borrow().len();
                x.borrow_mut().clear();
                l
            });
            eprintln!("[isrv] v6 컨테이너 훅 사슬이 {} 개를 넘음 — 남은 {left} 개를 버림", super::logic::DRAIN_MAX);
            break;
        }
        if wants(srv, q, e2).is_some() {
            call_now(srv, q, e2, a2, b2);
        }
    }
}

fn call_now(srv: &mut Server, p: Pos, e: i32, a: i32, b: i32) -> i32 {
    let num = srv.world.get(p.0, p.1, p.2) >> 4;
    let Some(v) = srv.v5.as_mut() else { return 0 };
    let Some(&(mi, local)) = v.owner.get(&num) else { return 0 };
    let Some(mut runner) = v.runner.take() else { return 0 };
    v.busy = true;
    let ptr = srv as *mut Server as usize;
    let r = runner.call_container_hook(ptr, mi, (e, local, p.0, p.1, p.2, a, b));
    if let Some(v) = srv.v5.as_mut() {
        v.runner = Some(runner);
        v.busy = false;
    }
    r
}

/// 쌓인 칸 바뀜 → changed 훅 (창 클릭 뒤·컨테이너 틱 뒤)
pub fn drain(srv: &mut Server) {
    for (p, k, c) in tiles::take_v5_changed() {
        fire(srv, p, ev::CHANGED, k as i32, c as i32);
    }
}

// ------------------------------------------------------------------ import

const M: &str = super::MOD_CONTAINER;
const MS: &str = super::MOD_STORE;

fn server<'a>(c: &mut Caller<'_, SState>) -> Option<&'a mut Server> {
    let p = c.data().srv;
    if p == 0 {
        return None;
    }
    // 안전: srvblock.rs 와 같다 — 훅·틱 동안만 주소가 있고 그동안 바깥은 서버를 만지지 않는다
    Some(unsafe { &mut *(p as *mut Server) })
}

fn side(f: i32) -> Option<Option<u8>> {
    match f {
        -1 => Some(None),
        0..=5 => Some(Some(f as u8)),
        _ => None,
    }
}

fn target(srv: &mut Server, x: i32, y: i32, z: i32) -> Option<Target> {
    if !(0..256).contains(&y) || !srv.world.is_loaded(x >> 4, z >> 4) {
        return None;
    }
    hopper::inventory_at(srv, x, y, z)
}

/// 8바이트: id i16le · 개수 u8 · 깃발 u8 (1 = NBT 태그 있음) · 손상값 i16le · 0 · 0. 빈칸은 id -1
fn item_bytes(it: Option<&Item>) -> [u8; 8] {
    let mut b = [0u8; 8];
    match it {
        Some(it) => {
            b[0..2].copy_from_slice(&it.id.to_le_bytes());
            b[2] = it.count as u8;
            b[3] = it.tag.is_some() as u8;
            b[4..6].copy_from_slice(&it.damage.to_le_bytes());
        }
        None => b[0..2].copy_from_slice(&(-1i16).to_le_bytes()),
    }
    b
}

fn write8(c: &mut Caller<'_, SState>, p: i32, b: &[u8; 8]) -> bool {
    let Some((mem, _)) = mem_of(c) else { return false };
    let p = p as u32 as usize;
    let Some(dst) = p.checked_add(8).and_then(|e| mem.get_mut(p..e)) else { return false };
    dst.copy_from_slice(b);
    true
}

/// 이 모드가 등록한 v5 컨테이너인가
fn own(srv: &Server, id: &str, x: i32, y: i32, z: i32) -> bool {
    let num = srv.world.get(x, y, z) >> 4;
    TKind::V5(num).v5_inv().is_some_and(|d| d.name.split_once(':').is_some_and(|(m, _)| m == id))
}

/// 시늉(simulate): 타일 칸·호퍼 쉼을 떠 두었다가 되돌린다 (훅·비교기 알림 없이)
fn snapshot(t: &Target) -> Vec<(Pos, Vec<Option<Item>>, i32, bool)> {
    let mut ps: Vec<Pos> = t.slots.iter().map(|s| s.0).collect();
    ps.dedup();
    tiles::with(|m| ps.iter().filter_map(|p| m.map.get(p).map(|x| (*p, x.items.clone(), x.cooldown, x.dirty))).collect())
}
fn restore(s: Vec<(Pos, Vec<Option<Item>>, i32, bool)>) {
    tiles::with(|m| {
        for (p, items, cd, dirty) in s {
            if let Some(x) = m.map.get_mut(&p) {
                x.items = items;
                x.cooldown = cd;
                x.dirty = dirty;
            }
        }
    });
}

/// 아이템 하나를 넣기 (hopper.rs put = alj.a(og, zx, cq) putStackInInventoryAllSlots). 넣은 개수
fn insert(t: &Target, it: Item, sd: Option<u8>, simulate: bool) -> i32 {
    let n = it.count as i32;
    let snap = simulate.then(|| snapshot(t));
    let left = tiles::with_cause(if simulate { tiles::CAUSE_QUIET } else { tiles::CAUSE_OTHER }, || hopper::put(t, it, sd));
    if let Some(s) = snap {
        restore(s);
        // 시늉 쓰기가 남긴 칸 바뀜 표시는 지운다 (QUIET 라 v5 줄은 없음, 비교기 줄은 무해)
    }
    n - left.map(|l| l.count as i32).unwrap_or(0)
}

pub fn link(l: &mut Linker<SState>) {
    // 칸 수 (큰 상자 54, 그 자리에 인벤토리가 없으면 -1)
    l.func_wrap(M, "size", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        target(srv, x, y, z).map(|t| t.slots.len() as i32).unwrap_or(-1)
    })
    .unwrap();
    l.func_wrap(M, "get", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, slot: i32, p: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(t) = target(srv, x, y, z) else { return -1 };
        if slot < 0 || slot as usize >= t.slots.len() {
            return -1;
        }
        let b = item_bytes(hopper::tget(&t, slot as usize).as_ref());
        if write8(&mut c, p, &b) { 0 } else { -1 }
    })
    .unwrap();
    // 내 컨테이너 칸 쓰기 (id -1 또는 개수 0 = 비움). NBT 태그는 없어진다. changed 훅은 안 부름 (모드 자신의 쓰기)
    l.func_wrap(M, "set", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, slot: i32, id: i32, count: i32, damage: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let mid = c.data().id.clone();
        if !own(srv, &mid, x, y, z) {
            return -1;
        }
        let Some(t) = target(srv, x, y, z) else { return -1 };
        if slot < 0 || slot as usize >= t.slots.len() {
            return -1;
        }
        let v = if id < 0 || count <= 0 {
            None
        } else {
            if crate::block::item(id).is_none() || count > 64 || !(0..=32767).contains(&damage) {
                return -1;
            }
            Some(Item::new(id as i16, count as i8, damage as i16))
        };
        tiles::with_cause(tiles::CAUSE_QUIET, || hopper::tset(&t, slot as usize, v));
        0
    })
    .unwrap();
    // 창 진행값 (S31) — 연 사람에게 다음 틱 보낸다
    l.func_wrap(M, "prop", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, k: i32, v: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let mid = c.data().id.clone();
        if !own(srv, &mid, x, y, z) || tiles::ensure(srv, (x, y, z)).is_none() {
            return -1;
        }
        let n = TKind::V5(srv.world.get(x, y, z) >> 4).v5_inv().and_then(|d| d.inventory.as_ref().map(|i| i.props as i32)).unwrap_or(0);
        if !(0..n).contains(&k) || !(i16::MIN as i32..=i16::MAX as i32).contains(&v) {
            return -1;
        }
        tiles::with(|t| {
            if let Some(x) = t.map.get_mut(&(x, y, z)) {
                if x.props.len() < n as usize {
                    x.props.resize(n as usize, 0);
                }
                x.props[k as usize] = v;
            }
        });
        0
    })
    .unwrap();
    l.func_wrap(M, "prop_get", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, k: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if tiles::ensure(srv, (x, y, z)).is_none() || k < 0 {
            return -1;
        }
        tiles::with(|t| t.map.get(&(x, y, z)).map(|x| x.props.get(k as usize).copied().unwrap_or(0))).unwrap_or(-1)
    })
    .unwrap();
    // 창을 연 사람 수 (aky.l numPlayersUsing 과 같은 뜻)
    l.func_wrap(M, "viewers", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if tiles::ensure(srv, (x, y, z)).is_none() {
            return -1;
        }
        tiles::with(|t| t.map.get(&(x, y, z)).map(|x| x.viewers.max(0))).unwrap_or(0)
    })
    .unwrap();
    // 아이템 핸들러: 넣기 (face = 그 블록의 어느 면으로 들어가나, -1 = 면 없음). 넣은 개수. 태그 있는 아이템은 transfer 로
    l.func_wrap(M, "insert", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, face: i32, id: i32, count: i32, damage: i32, simulate: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(sd) = side(face) else { return -1 };
        if crate::block::item(id).is_none() || !(1..=64).contains(&count) || !(0..=32767).contains(&damage) {
            return -1;
        }
        let Some(t) = target(srv, x, y, z) else { return -1 };
        insert(&t, Item::new(id as i16, count as i8, damage as i16), sd, simulate != 0)
    })
    .unwrap();
    // 빼기: 그 면에서 꺼낼 수 있는 첫 칸(태그 없는 것)에서 max 개까지 → ptr 8바이트. 뺀 개수 (0 = 없음)
    l.func_wrap(M, "extract", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, face: i32, max: i32, simulate: i32, p: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(sd) = side(face) else { return -1 };
        if !(1..=64).contains(&max) {
            return -1;
        }
        let Some(t) = target(srv, x, y, z) else { return -1 };
        for k in hopper::face_slots(&t, sd) {
            let Some(it) = hopper::tget(&t, k) else { continue };
            if it.tag.is_some() || !hopper::can_extract(&t, k, &it, sd) {
                continue;
            }
            let n = (it.count as i32).min(max);
            let mut out = it.clone();
            out.count = n as i8;
            if !write8(&mut c, p, &item_bytes(Some(&out))) {
                return -1;
            }
            if simulate == 0 {
                let mut rest = it;
                rest.count -= n as i8;
                tiles::with_cause(tiles::CAUSE_OTHER, || hopper::tset(&t, k, (rest.count > 0).then_some(rest)));
            }
            return n;
        }
        0
    })
    .unwrap();
    // 옮기기: 앞 컨테이너(면 f1)에서 뒤 컨테이너(면 f2)로 max 개까지, NBT 태그 그대로 (호퍼 push 와 같은 순서: 꺼낼 수 있는 첫 칸부터,
    // 받는 쪽에 하나도 안 들어가면 다음 칸). 옮긴 개수
    l.func_wrap(M, "transfer", |mut c: Caller<'_, SState>, x1: i32, y1: i32, z1: i32, f1: i32, x2: i32, y2: i32, z2: i32, f2: i32, max: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let (Some(s1), Some(s2)) = (side(f1), side(f2)) else { return -1 };
        if !(1..=64).contains(&max) || (x1, y1, z1) == (x2, y2, z2) {
            return -1;
        }
        let (Some(a), Some(b)) = (target(srv, x1, y1, z1), target(srv, x2, y2, z2)) else { return -1 };
        tiles::with_cause(tiles::CAUSE_OTHER, || {
            for k in hopper::face_slots(&a, s1) {
                let Some(it) = hopper::tget(&a, k) else { continue };
                if !hopper::can_extract(&a, k, &it, s1) {
                    continue;
                }
                let n = (it.count as i32).min(max);
                let mut part = it.clone();
                part.count = n as i8;
                let left = hopper::put(&b, part, s2).map(|l| l.count as i32).unwrap_or(0);
                let moved = n - left;
                if moved > 0 {
                    let mut rest = it;
                    rest.count -= moved as i8;
                    hopper::tset(&a, k, (rest.count > 0).then_some(rest));
                    return moved;
                }
            }
            0
        })
    })
    .unwrap();

    // 화로 표 (정품 abo FurnaceRecipes.getSmeltingResult + v5 화로 조합법) — 결과 8바이트, 없으면 -1. 서버 밖에서도 된다
    l.func_wrap(M, "smelt", |mut c: Caller<'_, SState>, id: i32, damage: i32, p: i32| -> i32 {
        if !(0..=i16::MAX as i32).contains(&id) || !(0..=32767).contains(&damage) {
            return -1;
        }
        let Some(r) = crate::craft::smelt(&Item::new(id as i16, 1, damage as i16)) else { return -1 };
        let out = r.out.clone();
        if write8(&mut c, p, &item_bytes(Some(&out))) { 0 } else { -1 }
    })
    .unwrap();
    // 연료 틱 (정품 alh.b getItemBurnTime + v5 아이템 fuel). 연료가 아니면 0
    l.func_wrap(M, "fuel", |_c: Caller<'_, SState>, id: i32, damage: i32| -> i32 {
        if !(0..=i16::MAX as i32).contains(&id) {
            return -1;
        }
        crate::craft::burn_time(Some(&Item::new(id as i16, 1, damage as i16)))
    })
    .unwrap();

    // 아이템 최대 개수 (zw.j getItemStackLimit — 정품·v5 아이템 표). 없는 아이템 -1
    l.func_wrap(M, "max_stack", |_c: Caller<'_, SState>, id: i32| -> i32 { crate::block::item(id).map(|r| r.stack as i32).unwrap_or(-1) }).unwrap();

    // ---------------------------------------------------------------- mc_store (세계마다 모드마다 키-값)
    l.func_wrap(MS, "get", |mut c: Caller<'_, SState>, kp: i32, kl: i32, out: i32, cap: i32| -> i32 {
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        let Some(k) = slice(mem, kp, kl).map(|k| k.to_vec()) else { return -1 };
        let Some(v) = st.store.get(&k).map(|v| v.to_vec()) else { return -1 };
        let (o, cap) = (out as u32 as usize, cap as u32 as usize);
        let n = v.len().min(cap);
        let Some(dst) = o.checked_add(n).and_then(|e| mem.get_mut(o..e)) else { return -1 };
        dst.copy_from_slice(&v[..n]);
        v.len() as i32
    })
    .unwrap();
    l.func_wrap(MS, "set", |mut c: Caller<'_, SState>, kp: i32, kl: i32, vp: i32, vl: i32| -> i32 {
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        let (Some(k), Some(v)) = (slice(mem, kp, kl), slice(mem, vp, vl)) else { return -1 };
        let (k, v) = (k.to_vec(), v.to_vec());
        if st.store.set(&k, &v) { 0 } else { -1 }
    })
    .unwrap();
    l.func_wrap(MS, "del", |mut c: Caller<'_, SState>, kp: i32, kl: i32| -> i32 {
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        let Some(k) = slice(mem, kp, kl).map(|k| k.to_vec()) else { return -1 };
        if st.store.del(&k) { 0 } else { -1 }
    })
    .unwrap();
    // 접두사 키 목록 (u16le 길이 + 키 …) — 돌려주는 값 = 전체 바이트 (모자라면 앞부분만)
    l.func_wrap(MS, "keys", |mut c: Caller<'_, SState>, pp: i32, pl: i32, out: i32, cap: i32| -> i32 {
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        let Some(pre) = slice(mem, pp, pl).map(|k| k.to_vec()) else { return -1 };
        let v = st.store.keys(&pre);
        let (o, cap) = (out as u32 as usize, cap as u32 as usize);
        let n = v.len().min(cap);
        let Some(dst) = o.checked_add(n).and_then(|e| mem.get_mut(o..e)) else { return -1 };
        dst.copy_from_slice(&v[..n]);
        v.len() as i32
    })
    .unwrap();
    l.func_wrap(MS, "used", |c: Caller<'_, SState>| -> i32 { c.data().store.used() as i32 }).unwrap();
    l.func_wrap(MS, "quota", |_c: Caller<'_, SState>| -> i32 { super::store::TOTAL_MAX as i32 }).unwrap();
}
