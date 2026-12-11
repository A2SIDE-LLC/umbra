//! ---- sbwengine ---- 엔티티(또는 모드가 정한 가상 키)에 붙은 상자 창 — import `mc_container.ent_*` (묶음 `container`).
//! docs/lanes/sbwengine.md §8.
//!
//! - 칸 저장은 **호스트 몫**: 모드·키(i32)마다 칸 목록을 메모리에 두고, 세계 저장(save_all) 때
//!   `<세계>/gesshoku-store/<모드id>.entinv` (gzip NBT) 로 쓴다. 아이템 NBT(마법 부여·이름)까지 그대로 남는다.
//!   eid 는 서버를 다시 켜면 바뀌므로 **키는 모드가 정한 안정된 번호**(예: 몹 데이터에 적어 둔 번호)를 쓴다.
//! - 지우기도 모드 몫: 탈것이 부서지면 `ent_spill`(바닥에 떨굼) 뒤 `ent_free`. 안 지우면 남는다 (모드당 키 [`KEYS_MAX`] 개).
//! - 창은 정품 상자 창 `minecraft:chest` (9 의 배수, 최대 54 = generic_9x6) — 바닐라 클라도 그린다. 남는 칸은 잠긴 빈칸.
//! - 붙은 엔티티가 사라지거나 죽거나 8칸(거리 제곱 64, 정품 isUsableByPlayer)보다 멀어지면 다음 틱에 서버가 창을 닫는다.
//!   붙은 eid 가 -1 이면 가상 상자 — 거리 검사 없이 `ent_close`·`ent_free`·죽음·나감으로만 닫힌다.
//! - 사건은 모드의 `mc_container_hook(ev, blk, x, y, z, a, b)` 로 **blk = -1, x = 키, y = 붙은 eid, z = 0** 으로 간다
//!   (open a=플레이어 eid b=창 번호 · close a=플레이어 eid · changed a=칸 b=0 창 클릭). 모드 자신의 `ent_set` 은 안 온다.

use crate::proto::Item;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};

/// 모드 하나(세계 하나)의 상자 수
pub const KEYS_MAX: usize = 4096;
/// 상자 칸 최대 (원본 SBW Huge 6×17). `ent_open` (정품 상자 창)은 54 까지, 넘으면 `ent_open_def`
pub const SLOTS_MAX: usize = crate::v5::inv::MAX_ENT_SLOTS;
/// `ent_open` 정품 상자 창 칸 최대 (generic_9x6)
pub const PLAIN_MAX: usize = 54;
/// `ent_open_def` 정의 JSON 최대 바이트
pub const DEF_MAX: usize = 16 << 10;
/// 이만큼 쌓인 사건은 버린다
const EV_MAX: usize = 4096;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inv {
    pub items: Vec<Option<Item>>,
}

#[derive(Default)]
struct ModInv {
    map: BTreeMap<i32, Inv>,
    dirty: bool,
}

/// (세계 폴더, 모드 id)
type Owner = (PathBuf, String);

#[derive(Default)]
struct Table {
    mods: HashMap<Owner, ModInv>,
    /// 창 칸이 들고 다니는 손잡이 → (주인, 키)
    handles: Vec<(Owner, i32)>,
    /// (모드 id, 사건, 키, 붙은 eid, a, b)
    ev: VecDeque<(String, i32, i32, i32, i32, i32)>,
}

thread_local! {
    static T: RefCell<Table> = RefCell::new(Table::default());
}

pub fn file(dir: &Path, mod_id: &str) -> PathBuf {
    dir.join("gesshoku-store").join(format!("{mod_id}.entinv"))
}

fn load(dir: &Path, mod_id: &str) -> ModInv {
    let mut m = ModInv::default();
    let Ok(b) = std::fs::read(file(dir, mod_id)) else { return m };
    let Ok(root) = crate::nbt::read_gzip(&b) else {
        eprintln!("[isrv] 엔티티 상자 파일 {} 이 깨졌다 — 비운다", file(dir, mod_id).display());
        return m;
    };
    for t in root.list("Inv") {
        let Some(c) = t.compound() else { continue };
        let n = (c.int("Size") as usize).clamp(1, SLOTS_MAX);
        let mut items = vec![None; n];
        for e in c.list("Items") {
            if let Some(ec) = e.compound() {
                let s = (ec.int("Slot") & 255) as usize;
                if s < n {
                    items[s] = Item::from_nbt(ec);
                }
            }
        }
        if m.map.len() < KEYS_MAX {
            m.map.insert(c.int("Key") as i32, Inv { items });
        }
    }
    m
}

fn with_mod<R>(dir: &Path, mod_id: &str, f: impl FnOnce(&mut ModInv) -> R) -> R {
    T.with(|t| {
        let mut t = t.borrow_mut();
        let k = (dir.to_path_buf(), mod_id.to_string());
        let m = t.mods.entry(k).or_insert_with(|| load(dir, mod_id));
        f(m)
    })
}

/// 상자 만들기 (이미 있으면 크기 그대로). 0 = 새로 · 1 = 있었음 · -1 = 크기가 틀림/키가 너무 많음
pub fn make(dir: &Path, mod_id: &str, key: i32, slots: i32) -> i32 {
    if !(1..=SLOTS_MAX as i32).contains(&slots) {
        return -1;
    }
    with_mod(dir, mod_id, |m| {
        if m.map.contains_key(&key) {
            return 1;
        }
        if m.map.len() >= KEYS_MAX {
            return -1;
        }
        m.map.insert(key, Inv { items: vec![None; slots as usize] });
        m.dirty = true;
        0
    })
}

pub fn size(dir: &Path, mod_id: &str, key: i32) -> Option<usize> {
    with_mod(dir, mod_id, |m| m.map.get(&key).map(|i| i.items.len()))
}

pub fn get(dir: &Path, mod_id: &str, key: i32, slot: usize) -> Option<Option<Item>> {
    with_mod(dir, mod_id, |m| m.map.get(&key).and_then(|i| i.items.get(slot).cloned()))
}

/// 칸 쓰기 (사건 없음). 없는 상자·칸이면 false
pub fn set(dir: &Path, mod_id: &str, key: i32, slot: usize, v: Option<Item>) -> bool {
    with_mod(dir, mod_id, |m| {
        let Some(s) = m.map.get_mut(&key).and_then(|i| i.items.get_mut(slot)) else { return false };
        *s = v;
        m.dirty = true;
        true
    })
}

/// 상자를 지우고 내용물을 돌려준다
pub fn free(dir: &Path, mod_id: &str, key: i32) -> Option<Inv> {
    with_mod(dir, mod_id, |m| {
        let r = m.map.remove(&key);
        m.dirty |= r.is_some();
        r
    })
}

/// 비우고 내용물을 돌려준다 (상자는 남음)
pub fn take_all(dir: &Path, mod_id: &str, key: i32) -> Option<Vec<Item>> {
    with_mod(dir, mod_id, |m| {
        let i = m.map.get_mut(&key)?;
        let v: Vec<Item> = i.items.iter_mut().filter_map(|s| s.take()).collect();
        m.dirty = true;
        Some(v)
    })
}

/// 창 칸 손잡이 (St::Ent 에 들어감)
pub fn handle(dir: &Path, mod_id: &str, key: i32) -> u32 {
    T.with(|t| {
        let mut t = t.borrow_mut();
        let o = ((dir.to_path_buf(), mod_id.to_string()), key);
        if let Some(i) = t.handles.iter().position(|h| *h == o) {
            return i as u32;
        }
        t.handles.push(o);
        (t.handles.len() - 1) as u32
    })
}

/// 손잡이 → (모드 id, 키)
pub fn of_handle(h: u32) -> Option<(String, i32)> {
    T.with(|t| t.borrow().handles.get(h as usize).map(|((_, m), k)| (m.clone(), *k)))
}

fn owner_of(h: u32) -> Option<(Owner, i32)> {
    T.with(|t| t.borrow().handles.get(h as usize).cloned())
}

/// 창 칸 읽기 (없어진 상자면 None)
pub fn slot_get(h: u32, k: usize) -> Option<Item> {
    let ((dir, m), key) = owner_of(h)?;
    get(&dir, &m, key, k).flatten()
}

/// 창 클릭으로 칸 쓰기 — 바뀌었으면 changed 사건 (까닭 0)
pub fn slot_set(h: u32, k: usize, v: Option<Item>, bound: i32) {
    let Some(((dir, m), key)) = owner_of(h) else { return };
    if get(&dir, &m, key, k).flatten() == v {
        return;
    }
    if set(&dir, &m, key, k, v) {
        push(&m, crate::v5::inv::ev::CHANGED, key, bound, k as i32, 0);
    }
}

/// 상자가 아직 있나 (창 still_valid)
pub fn exists(h: u32) -> bool {
    owner_of(h).is_some_and(|((dir, m), key)| size(&dir, &m, key).is_some())
}

pub fn push(mod_id: &str, ev: i32, key: i32, bound: i32, a: i32, b: i32) {
    T.with(|t| {
        let mut t = t.borrow_mut();
        if t.ev.len() < EV_MAX {
            t.ev.push_back((mod_id.to_string(), ev, key, bound, a, b));
        }
    });
}

pub fn pop() -> Option<(String, i32, i32, i32, i32, i32)> {
    T.with(|t| t.borrow_mut().ev.pop_front())
}

/// 세계 저장 (save_all): 이 세계의 바뀐 모드만
pub fn save(dir: &Path) {
    T.with(|t| {
        let mut t = t.borrow_mut();
        for ((d, id), m) in t.mods.iter_mut() {
            if d != dir || !m.dirty {
                continue;
            }
            let mut list = Vec::new();
            for (k, inv) in &m.map {
                let mut c = crate::nbt::Compound::new();
                c.set("Key", crate::nbt::Tag::Int(*k));
                c.set("Size", crate::nbt::Tag::Int(inv.items.len() as i32));
                let items = inv.items.iter().enumerate().filter_map(|(s, it)| it.as_ref().map(|it| crate::nbt::Tag::Compound(it.to_nbt(Some(s as i8))))).collect();
                c.set("Items", crate::nbt::Tag::List(10, items));
                list.push(crate::nbt::Tag::Compound(c));
            }
            let mut root = crate::nbt::Compound::new();
            root.set("Inv", crate::nbt::Tag::List(10, list));
            let p = file(d, id);
            let _ = std::fs::create_dir_all(p.parent().unwrap());
            match crate::nbt::write_gzip(&root).and_then(|b| {
                let tmp = p.with_extension("entinv_new");
                std::fs::write(&tmp, b)?;
                std::fs::rename(&tmp, &p)
            }) {
                Ok(()) => m.dirty = false,
                Err(e) => eprintln!("[isrv] 엔티티 상자 {} 저장 실패: {e}", p.display()),
            }
        }
    });
}

/// 시험: 이 스레드의 표를 비운다 (다시 읽게)
pub fn forget_all() {
    T.with(|t| *t.borrow_mut() = Table::default());
}

// ------------------------------------------------------------------ import (mods 기능)

#[cfg(feature = "mods")]
pub use imp::{drain, link};

#[cfg(feature = "mods")]
mod imp {
    use super::*;
    use crate::server::Server;
    use crate::v5::run::{mem_of, slice, SState};
    use wasmtime::{Caller, Linker};

    const M: &str = crate::v5::MOD_CONTAINER;

    fn server<'a>(c: &mut Caller<'_, SState>) -> Option<&'a mut Server> {
        let p = c.data().srv;
        if p == 0 {
            return None;
        }
        // 안전: v5/container.rs 와 같다 — 훅·틱 동안만 주소가 있고 그동안 바깥은 서버를 만지지 않는다
        Some(unsafe { &mut *(p as *mut Server) })
    }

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

    /// 쌓인 엔티티 상자 사건 → 각 모드의 `mc_container_hook` (blk = -1). 훅 안이면 다음 기회에
    pub fn drain(srv: &mut Server) {
        if srv.v5.as_ref().is_none_or(|v| v.busy || v.runner.is_none()) {
            return;
        }
        let mut n = 0;
        while let Some((id, ev, key, bound, a, b)) = pop() {
            n += 1;
            if n > crate::v5::logic::DRAIN_MAX {
                while pop().is_some() {}
                eprintln!("[isrv] 엔티티 상자 사건이 너무 많다 — 남은 것을 버림");
                break;
            }
            let Some(v) = srv.v5.as_mut() else { return };
            let Some(mut runner) = v.runner.take() else { return };
            let Some(mi) = runner.mods.iter().position(|m| m.manifest.id == id) else {
                v.runner = Some(runner);
                continue;
            };
            v.busy = true;
            let ptr = srv as *mut Server as usize;
            runner.call_container_hook(ptr, mi, (ev, -1, key, bound, 0, a, b));
            if let Some(v) = srv.v5.as_mut() {
                v.runner = Some(runner);
                v.busy = false;
            }
        }
    }

    pub fn link(l: &mut Linker<SState>) {
    use crate::v5::hosttrace::HostLink;
        // 상자 만들기 (창을 열기 전에 채워 두려고). 0 새로 · 1 이미 있음(크기 그대로) · -1
        l.host(M, "ent_make", |mut c: Caller<'_, SState>, key: i32, slots: i32| -> i32 {
            let Some(srv) = server(&mut c) else { return -1 };
            make(&srv.level.dir, &c.data().id, key, slots)
        })
        .unwrap();
        // 플레이어에게 상자 창 열기 (없으면 slots 칸으로 만든다). 창 번호 1..=100 또는 -1
        l.host(M, "ent_open", |mut c: Caller<'_, SState>, player: i32, key: i32, bound: i32, slots: i32, tp: i32, tl: i32| -> i32 {
            let Some(srv) = server(&mut c) else { return -1 };
            let id = c.data().id.clone();
            let Some((mem, _)) = mem_of(&mut c) else { return -1 };
            let title = if tl == 0 {
                String::new()
            } else {
                match slice(mem, tp, tl).and_then(|b| std::str::from_utf8(b).ok()) {
                    Some(s) if s.len() <= 256 => s.to_string(),
                    _ => return -1,
                }
            };
            let Some(i) = srv.players.iter().position(|p| p.joined && p.eid == player && !p.dead) else { return -1 };
            if slots as usize > PLAIN_MAX || make(&srv.level.dir, &id, key, slots) < 0 {
                return -1;
            }
            let h = handle(&srv.level.dir, &id, key);
            let n = size(&srv.level.dir, &id, key).unwrap_or(0);
            if n > PLAIN_MAX {
                return -1;
            }
            crate::container::open_ent(srv, i, h, bound, n, &title, None) as i32
        })
        .unwrap();
        // 모드 정의 화면으로 열기: 정의 = v6 블록 `inventory` JSON 꼴 (slots 또는 cols·rows ≤ 102, gui, ---- rtmgaps ---- rules) — 면·진행값·훅은 못 씀 (InvDef::parse_ent).
        // 우리 클라에는 S2D 앞에 gesshoku:ewin(창 번호 · 모드 id · 정의 JSON)을 보내 그 화면으로 그린다. 바닐라 클라는 정품 상자 창(9 열, 칸 수 9 의 배수)
        l.host(M, "ent_open_def", |mut c: Caller<'_, SState>, player: i32, key: i32, bound: i32, dp: i32, dl: i32, tp: i32, tl: i32| -> i32 {
            let Some(srv) = server(&mut c) else { return -1 };
            let id = c.data().id.clone();
            let Some((mem, _)) = mem_of(&mut c) else { return -1 };
            let Some(json) = (dl as u32 as usize <= DEF_MAX).then(|| slice(mem, dp, dl)).flatten().and_then(|b| std::str::from_utf8(b).ok()).map(str::to_string) else { return -1 };
            let title = if tl == 0 {
                String::new()
            } else {
                match slice(mem, tp, tl).and_then(|b| std::str::from_utf8(b).ok()) {
                    Some(s) if s.len() <= 256 => s.to_string(),
                    _ => return -1,
                }
            };
            let def = match serde_json::from_str::<serde_json::Value>(&json).map_err(|e| e.to_string()).and_then(|v| crate::v5::inv::InvDef::parse_ent(&v)) {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("[isrv] {id}: ent_open_def 정의가 틀렸다: {e}");
                    return -1;
                }
            };
            let n = def.slots as usize;
            let Some(i) = srv.players.iter().position(|p| p.joined && p.eid == player && !p.dead) else { return -1 };
            if make(&srv.level.dir, &id, key, n as i32) < 0 || size(&srv.level.dir, &id, key) != Some(n) {
                return -1;
            }
            let h = handle(&srv.level.dir, &id, key);
            // ---- rtmgaps ---- 칸 규칙(rules)을 창에 — 넣을 수 있는 것·칸 최대·집기
            crate::container::open_ent_def(srv, i, h, bound, n, &title, Some((&id, &json)), Some(def)) as i32
        })
        .unwrap();
        l.host(M, "ent_size", |mut c: Caller<'_, SState>, key: i32| -> i32 {
            let Some(srv) = server(&mut c) else { return -1 };
            size(&srv.level.dir, &c.data().id, key).map(|n| n as i32).unwrap_or(-1)
        })
        .unwrap();
        l.host(M, "ent_get", |mut c: Caller<'_, SState>, key: i32, slot: i32, p: i32| -> i32 {
            let Some(srv) = server(&mut c) else { return -1 };
            let Some(it) = get(&srv.level.dir, &c.data().id, key, slot.max(0) as usize).filter(|_| slot >= 0) else { return -1 };
            let b = item_bytes(it.as_ref());
            let Some((mem, _)) = mem_of(&mut c) else { return -1 };
            let p = p as u32 as usize;
            let Some(dst) = p.checked_add(8).and_then(|e| mem.get_mut(p..e)) else { return -1 };
            dst.copy_from_slice(&b);
            0
        })
        .unwrap();
        // 칸 쓰기 (id -1 또는 개수 0 = 비움). NBT 는 없어진다. changed 사건은 안 온다
        l.host(M, "ent_set", |mut c: Caller<'_, SState>, key: i32, slot: i32, id: i32, count: i32, damage: i32| -> i32 {
            let Some(srv) = server(&mut c) else { return -1 };
            if slot < 0 {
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
            if set(&srv.level.dir, &c.data().id, key, slot as usize, v) { 0 } else { -1 }
        })
        .unwrap();
        // ---- rtmgaps ---- 칸 아이템 NBT 통째로 읽기 (mc_srv_data.slot_get 과 같은 형식: 정품 아이템 NBT {id,Count,Damage,tag}, 빈칸 = 0 바이트).
        // 돌려주는 값 = 전체 길이 (cap 보다 길면 cap 만큼만 쓰고 전체 길이 — 다시 부를 것) · 없는 상자·칸 -1
        l.host(M, "ent_get_item", |mut c: Caller<'_, SState>, key: i32, slot: i32, p: i32, cap: i32| -> i32 {
            let Some(srv) = server(&mut c) else { return -1 };
            if slot < 0 {
                return -1;
            }
            let Some(it) = get(&srv.level.dir, &c.data().id, key, slot as usize) else { return -1 };
            let b = match &it {
                Some(it) => crate::nbt::write(&it.to_nbt(None)),
                None => Vec::new(),
            };
            let Some((mem, _)) = mem_of(&mut c) else { return -1 };
            let n = b.len().min(cap.max(0) as usize);
            let p = p as u32 as usize;
            let Some(dst) = p.checked_add(n).and_then(|e| mem.get_mut(p..e)) else { return -1 };
            dst.copy_from_slice(&b[..n]);
            b.len() as i32
        })
        .unwrap();
        // ---- rtmgaps ---- 칸 쓰기 NBT 그대로 (0 바이트 = 비움, 64 KiB 까지). ent_set 과 같이 사건 없음·칸 규칙 안 봄. 0 / -1
        l.host(M, "ent_set_item", |mut c: Caller<'_, SState>, key: i32, slot: i32, p: i32, n: i32| -> i32 {
            let Some(srv) = server(&mut c) else { return -1 };
            if slot < 0 || !(0..=64 << 10).contains(&n) {
                return -1;
            }
            let Some((mem, _)) = mem_of(&mut c) else { return -1 };
            let Some(b) = slice(mem, p, n).map(|b| b.to_vec()) else { return -1 };
            let v = if b.is_empty() {
                None
            } else {
                let Ok(t) = crate::nbt::read(&b) else { return -1 };
                let Some(it) = Item::from_nbt(&t) else { return -1 };
                if crate::block::item(it.id as i32).is_none() || it.count <= 0 {
                    return -1;
                }
                Some(it)
            };
            if set(&srv.level.dir, &c.data().id, key, slot as usize, v) { 0 } else { -1 }
        })
        .unwrap();
        // 지금 이 상자 창을 연 사람 수 (없는 상자 -1)
        l.host(M, "ent_viewers", |mut c: Caller<'_, SState>, key: i32| -> i32 {
            let Some(srv) = server(&mut c) else { return -1 };
            let id = c.data().id.clone();
            if size(&srv.level.dir, &id, key).is_none() {
                return -1;
            }
            let h = handle(&srv.level.dir, &id, key);
            crate::container::ent_viewers(srv, h).len() as i32
        })
        .unwrap();
        // 연 사람 모두 닫기. 닫은 수
        l.host(M, "ent_close", |mut c: Caller<'_, SState>, key: i32| -> i32 {
            let Some(srv) = server(&mut c) else { return -1 };
            let h = handle(&srv.level.dir, &c.data().id, key);
            crate::container::close_ent(srv, h)
        })
        .unwrap();
        // ---- sbwengine 6 ---- 그 사람만 닫기 (원본 stillValid: 멀어진 사람만). 1 닫음 · 0 그 상자를 안 보고 있음 · -1 없는 사람·없는 상자
        l.host(M, "ent_close_for", |mut c: Caller<'_, SState>, player: i32, key: i32| -> i32 {
            let Some(srv) = server(&mut c) else { return -1 };
            let id = c.data().id.clone();
            if size(&srv.level.dir, &id, key).is_none() {
                return -1;
            }
            let Some(i) = srv.players.iter().position(|p| p.joined && p.eid == player) else { return -1 };
            let h = handle(&srv.level.dir, &id, key);
            crate::container::close_ent_for(srv, h, i)
        })
        .unwrap();
        // 내용물을 블록 자리에 떨구고 비우기 (상자는 남음). 떨군 묶음 수, 없는 상자 -1
        l.host(M, "ent_spill", |mut c: Caller<'_, SState>, key: i32, x: i32, y: i32, z: i32| -> i32 {
            let Some(srv) = server(&mut c) else { return -1 };
            if !(0..256).contains(&y) || !srv.world.is_loaded(x >> 4, z >> 4) {
                return -1;
            }
            let Some(items) = take_all(&srv.level.dir, &c.data().id, key) else { return -1 };
            let n = items.len() as i32;
            for it in items {
                crate::container::tiles::drop_stack(srv, (x, y, z), it);
            }
            n
        })
        .unwrap();
        // 상자 지우기 (연 창은 닫힘, 내용물은 없어짐 — 먼저 ent_spill). 0 또는 -1
        l.host(M, "ent_free", |mut c: Caller<'_, SState>, key: i32| -> i32 {
            let Some(srv) = server(&mut c) else { return -1 };
            let id = c.data().id.clone();
            let h = handle(&srv.level.dir, &id, key);
            crate::container::close_ent(srv, h);
            if free(&srv.level.dir, &id, key).is_some() { 0 } else { -1 }
        })
        .unwrap();
    }
}
