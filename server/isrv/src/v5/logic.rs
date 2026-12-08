//! v5 3단계 — 블록 동작·타일 엔티티·레드스톤 (docs/lanes/mods-v5.md §4·§7·§12).
//!
//! - **훅**: isrv 정품 블록 코드가 정품 순서대로 부르는 자리(이웃 알림·예약 틱·무작위 틱·레드스톤 소비 블록 갱신·놓기·부수기·
//!   우클릭·밟기)에 v5 갈래를 한 줄씩 끼우고, 그 갈래가 [`fire`] 를 부른다. [`fire`] 는 블록 정의의 `hooks` 에 그 사건이 있을 때만
//!   그 블록을 등록한 모드의 export `mc_block_hook(ev, blk, x, y, z, meta, a, b) -> i32` 를 부른다.
//! - **겹친 호출**: 훅 안에서 모드가 `mc_srv_block.set` 등으로 세계를 바꾸면 정품 코드가 다시 이웃에 알린다. 그때 v5 블록 훅은
//!   (같은 wasm 을 다시 들어갈 수 없어) **줄에 세웠다가** 바깥 훅이 끝난 바로 뒤에 넣은 순서대로 부른다(정품은 그 자리에서 곧바로 부름 —
//!   v5→v5 사슬에서만 순서가 다르다). 한 번 바깥 호출에서 줄은 [`DRAIN_MAX`] 개까지 — 서로 끝없이 깨우는 블록이 서버를 못 멈춘다.
//! - **전력 출력·비교기 값**은 wasm 을 부르지 않는다: 모드가 `power_out`·`comparator_out` 으로 적어 둔 값을 정품 getWeakPower·
//!   getStrongPower·getComparatorInputOverride 자리에서 읽는다 (레드스톤 가루 갱신 중 wasm 재진입 없음).
//! - **타일 엔티티**: 청크 `TileEntities` 목록의 `{id:"gesshoku:te", x,y,z, B: 블록 이름, D: 모드 바이트, K: 클라에 보낼 바이트,
//!   W·S: 면별 약·강 전력 6바이트, C: 비교기 값}` 한 줄. isrv 청크 저장·읽기가 그대로 들고 다닌다. B 가 그 칸 블록 이름과 다르면
//!   (블록이 다른 길로 바뀐 찌꺼기) 없는 것으로 본다.

use super::block::{self, hook};
use crate::nbt::{Compound, Tag};
use crate::server::Server;

/// 타일 엔티티 id (청크 TileEntities) · 클라 채널
pub const TE_ID: &str = "gesshoku:te";
pub const CH_TE: &str = "gesshoku:te";
/// 모드 바이트(D) 최대
pub const TE_DATA_MAX: usize = 64 << 10;
/// 클라 바이트(K) 최대 (S3F 한 통)
pub const TE_CLIENT_MAX: usize = 30 << 10;
/// 바깥 호출 하나가 풀 수 있는 줄 선 훅 수
pub const DRAIN_MAX: usize = 1024;

/// 줄 선 훅 하나
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Call {
    pub ev: i32,
    pub num: u16,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub meta: u8,
    pub a: i32,
    pub b: i32,
}

/// 이 블록 번호가 v5 블록이고 이 사건 훅을 받나
#[inline]
pub fn wants(num: u16, ev: i32) -> bool {
    num >= block::BLOCK_FIRST && block::def(num).is_some_and(|d| d.wants(ev))
}

/// 정품 블록 갈래에 끼운 v5 훅 부르기. 받지 않는 블록이면 아무것도 안 하고 0
pub fn fire(srv: &mut Server, ev: i32, x: i32, y: i32, z: i32, state: u16, a: i32, b: i32) -> i32 {
    let num = state >> 4;
    if !wants(num, ev) {
        return 0;
    }
    let c = Call { ev, num, x, y, z, meta: (state & 15) as u8, a, b };
    #[cfg(feature = "mods")]
    {
        call(srv, c)
    }
    #[cfg(not(feature = "mods"))]
    {
        let _ = (srv, c);
        0
    }
}

#[cfg(feature = "mods")]
fn call(srv: &mut Server, c: Call) -> i32 {
    let Some(v) = srv.v5.as_mut() else { return 0 };
    if v.busy {
        // 훅 안에서 다시 불림 → 줄에 세운다 (바깥 훅이 끝나면 부른다)
        if v.pending.len() < DRAIN_MAX * 4 {
            v.pending.push_back(c);
        }
        return 0;
    }
    let r = call_now(srv, c);
    drain(srv);
    r
}

/// 줄 선 훅 풀기 (그 사이 블록이 바뀌었으면 건너뜀 — REMOVED 는 이미 바뀐 뒤라 그대로)
#[cfg(feature = "mods")]
pub(crate) fn drain(srv: &mut Server) { // ---- mods v5 4단계 ---- 아이템 훅(v5/srvitem.rs)도 끝나면 푼다

    let mut n = 0;
    loop {
        let Some(v) = srv.v5.as_mut() else { break };
        let Some(next) = v.pending.pop_front() else { break };
        n += 1;
        if n > DRAIN_MAX {
            let left = v.pending.len() + 1;
            v.pending.clear();
            eprintln!("[isrv] v5 훅 사슬이 {DRAIN_MAX} 개를 넘음 — 남은 {left} 개를 버림 (서로 끝없이 깨우는 블록?)");
            break;
        }
        if next.ev != hook::REMOVED && srv.world.get(next.x, next.y, next.z) >> 4 != next.num {
            continue;
        }
        call_now(srv, next);
    }
}

/// 실행기를 서버에서 잠시 떼어 훅 하나를 부른다 (import 가 서버를 고칠 수 있게)
#[cfg(feature = "mods")]
fn call_now(srv: &mut Server, c: Call) -> i32 {
    let Some(v) = srv.v5.as_mut() else { return 0 };
    let Some(&(mi, local)) = v.owner.get(&c.num) else { return 0 };
    let Some(mut runner) = v.runner.take() else { return 0 };
    v.busy = true;
    let ptr = srv as *mut Server as usize;
    let r = runner.call_hook(ptr, mi, local, &c);
    if let Some(v) = srv.v5.as_mut() {
        v.runner = Some(runner);
        v.busy = false;
    }
    r
}

// ---- mods v5 5단계 ---- 엔티티 훅(v5/ent.rs)이 깨운 블록 훅을 푼다
#[cfg(feature = "mods")]
pub(crate) fn drain_pending(srv: &mut Server) {
    drain(srv);
}

/// `mc_server_tick` 도 import 로 서버를 고칠 수 있게 (srv::tick 이 부른다)
#[cfg(feature = "mods")]
pub fn server_tick(srv: &mut Server) {
    let Some(v) = srv.v5.as_mut() else { return };
    let Some(mut runner) = v.runner.take() else { return };
    v.busy = true;
    let ptr = srv as *mut Server as usize;
    runner.tick_with(ptr);
    if let Some(v) = srv.v5.as_mut() {
        v.runner = Some(runner);
        v.busy = false;
    }
    // 틱 안에서 바꾼 세계가 깨운 훅
    drain(srv);
}

// ------------------------------------------------------------------ 타일 엔티티

fn is_te_at(t: &Tag, x: i32, y: i32, z: i32) -> bool {
    t.compound().is_some_and(|c| c.str("id") == TE_ID && c.int("x") == x as i64 && c.int("y") == y as i64 && c.int("z") == z as i64)
}

/// 그 칸의 v5 타일 엔티티 (그 칸이 v5 블록이고 B 가 그 이름일 때만)
pub fn te(srv: &Server, x: i32, y: i32, z: i32) -> Option<&Compound> {
    let num = srv.world.get(x, y, z) >> 4;
    if num < block::BLOCK_FIRST {
        return None;
    }
    let name = block::with(|s| s.def(num).map(|d| d.name.clone()))?;
    let c = srv.world.chunks.get(&(x >> 4, z >> 4))?;
    c.extra.list("TileEntities").iter().find(|t| is_te_at(t, x, y, z)).and_then(|t| t.compound()).filter(|c| c.str("B") == name)
}

/// 그 칸의 v5 타일 엔티티를 고친다 (없으면 만든다 — 그 칸이 v5 블록일 때만)
pub fn te_mut(srv: &mut Server, x: i32, y: i32, z: i32) -> Option<&mut Compound> {
    let num = srv.world.get(x, y, z) >> 4;
    if num < block::BLOCK_FIRST || !(0..256).contains(&y) {
        return None;
    }
    let name = block::with(|s| s.def(num).filter(|d| !d.missing).map(|d| d.name.clone()))?;
    let ch = srv.world.chunks.get_mut(&(x >> 4, z >> 4))?;
    if !matches!(ch.extra.get("TileEntities"), Some(Tag::List(..))) {
        ch.extra.set("TileEntities", Tag::List(10, vec![]));
    }
    ch.dirty = true;
    let Some(Tag::List(_, list)) = ch.extra.get_mut("TileEntities") else { return None };
    let i = match list.iter().position(|t| is_te_at(t, x, y, z)) {
        Some(i) => i,
        None => {
            list.push(Tag::Compound(Compound::new()));
            list.len() - 1
        }
    };
    let Tag::Compound(c) = &mut list[i] else { return None };
    if c.str("B") != name {
        // 새로 만들거나 다른 블록의 찌꺼기 → 비운다
        *c = Compound::new();
        c.set("id", Tag::Str(TE_ID.into()));
        c.set("x", Tag::Int(x));
        c.set("y", Tag::Int(y));
        c.set("z", Tag::Int(z));
        c.set("B", Tag::Str(name));
    }
    Some(c)
}

/// 그 칸의 v5 타일 엔티티를 지운다 (블록이 바뀐 뒤)
pub fn te_remove(srv: &mut Server, x: i32, y: i32, z: i32) {
    let Some(ch) = srv.world.chunks.get_mut(&(x >> 4, z >> 4)) else { return };
    if !ch.extra.list("TileEntities").iter().any(|t| is_te_at(t, x, y, z)) {
        return;
    }
    if let Some(Tag::List(_, list)) = ch.extra.get_mut("TileEntities") {
        list.retain(|t| !is_te_at(t, x, y, z));
        ch.dirty = true;
    }
}

fn bytes<'a>(c: &'a Compound, k: &str) -> &'a [u8] {
    match c.get(k) {
        Some(Tag::Bytes(b)) => b,
        _ => &[],
    }
}

/// 모드 바이트 (D)
pub fn te_data(srv: &Server, x: i32, y: i32, z: i32) -> Option<Vec<u8>> {
    te(srv, x, y, z).map(|c| bytes(c, "D").to_vec())
}

/// 클라에 보낼 S3F `gesshoku:te`: x·y·z i32be, 블록 이름(u16be 길이 + utf8), 나머지 = K 바이트
pub fn te_packet(c: &Compound) -> Option<crate::proto::Out> {
    let k = bytes(c, "K");
    if !matches!(c.get("K"), Some(Tag::Bytes(_))) {
        return None;
    }
    let mut d = Vec::with_capacity(14 + k.len());
    for v in [c.int("x"), c.int("y"), c.int("z")] {
        d.extend((v as i32).to_be_bytes());
    }
    let name = c.str("B");
    d.extend((name.len() as u16).to_be_bytes());
    d.extend(name.as_bytes());
    d.extend(k);
    let mut o = crate::proto::Out::id(0x3F);
    o.string(CH_TE).bytes(&d);
    Some(o)
}

/// K 를 바꾸고 v5 확인을 마친 플레이어들에게 보낸다
pub fn te_sync(srv: &mut Server, x: i32, y: i32, z: i32, k: &[u8]) -> bool {
    let Some(c) = te_mut(srv, x, y, z) else { return false };
    c.set("K", Tag::Bytes(k.to_vec()));
    let Some(o) = te_packet(c) else { return false };
    for p in srv.players.iter().filter(|p| p.joined && p.v5.st == super::srv::St::Ready) {
        p.conn.send_raw(o.0.clone());
    }
    true
}

// ------------------------------------------------------------------ 레드스톤 (정품 getWeakPower·getStrongPower·comparator 자리)

fn side_byte(c: &Compound, k: &str, side: u8) -> i32 {
    bytes(c, k).get(side as usize).map(|v| (*v).min(15) as i32).unwrap_or(0)
}

/// afh.i() canProvidePower 의 v5 판
#[inline]
pub fn power_source(num: u16) -> bool {
    num >= block::BLOCK_FIRST && block::def(num).is_some_and(|d| d.power_source && !d.missing)
}

/// afh.O hasComparatorInputOverride 의 v5 판
#[inline]
pub fn comparator_source(num: u16) -> bool {
    // ---- mods v6 컨테이너 ---- inventory.comparator 도 (정품 BlockFurnace.hasComparatorInputOverride)
    num >= block::BLOCK_FIRST && block::def(num).is_some_and(|d| (d.comparator || d.inventory.as_ref().is_some_and(|i| i.comparator)) && !d.missing)
}

/// afh.a(adq, cj, alz, cq) getWeakPower — isrv `side` = 이 블록 → 받는 블록 방향 (cq 번호)
pub fn weak_power(srv: &Server, x: i32, y: i32, z: i32, side: u8) -> i32 {
    te(srv, x, y, z).map(|c| side_byte(c, "W", side)).unwrap_or(0)
}

/// afh.b(adq, cj, alz, cq) getStrongPower
pub fn strong_power(srv: &Server, x: i32, y: i32, z: i32, side: u8) -> i32 {
    te(srv, x, y, z).map(|c| side_byte(c, "S", side)).unwrap_or(0)
}

/// afh.l getComparatorInputOverride
pub fn comparator_value(srv: &Server, x: i32, y: i32, z: i32) -> i32 {
    // ---- mods v6 컨테이너 ---- xi.a(akw) calcRedstoneFromInventory (inventory.comparator 가 comparator_out 보다 먼저)
    if block::def(srv.world.get(x, y, z) >> 4).is_some_and(|d| d.inventory.as_ref().is_some_and(|i| i.comparator)) {
        crate::container::tiles::ensure(srv, (x, y, z));
        return crate::redstone_diode::container_signal(srv, x, y, z);
    }
    te(srv, x, y, z).map(|c| c.int("C").clamp(0, 15) as i32).unwrap_or(0)
}

/// `mc_srv_block.power_out`: 면마다 약·강 전력. mask 비트 k = cq k 쪽(이 블록 → 받는 블록). 바뀌면 정품 레버처럼 알린다
/// (ahu.a onBlockActivated: notifyNeighborsOfStateChange(pos) + 붙은 칸) — 여기서는 강전력이 바뀐 면의 칸마다, 그리고 가루 갱신.
pub fn power_out(srv: &mut Server, x: i32, y: i32, z: i32, weak: u8, strong: u8, mask: u8) -> bool {
    if !power_source(srv.world.get(x, y, z) >> 4) {
        return false;
    }
    let mut w = [0u8; 6];
    let mut s = [0u8; 6];
    for k in 0..6 {
        if mask & (1 << k) != 0 {
            w[k] = weak.min(15);
            s[k] = strong.min(15);
        }
    }
    let Some(c) = te_mut(srv, x, y, z) else { return false };
    let (ow, os) = (bytes(c, "W").to_vec(), bytes(c, "S").to_vec());
    if ow.as_slice() == w || (ow.is_empty() && w == [0; 6]) {
        if os.as_slice() == s || (os.is_empty() && s == [0; 6]) {
            return true;
        }
    }
    c.set("W", Tag::Bytes(w.to_vec()));
    c.set("S", Tag::Bytes(s.to_vec()));
    crate::tick::notify_block(srv, x, y, z);
    for k in 0..6u8 {
        let was = os.get(k as usize).copied().unwrap_or(0);
        if was != s[k as usize] {
            let (dx, dy, dz) = crate::redstone_power::offset(k);
            crate::tick::notify_block(srv, x + dx, y + dy, z + dz);
        }
    }
    crate::redstone::update_around(srv, x, y, z);
    true
}

/// `mc_srv_block.comparator_out`: 비교기 값 (바뀌면 정품 World.updateComparatorOutputLevel)
pub fn comparator_out(srv: &mut Server, x: i32, y: i32, z: i32, v: i32) -> bool {
    if !comparator_source(srv.world.get(x, y, z) >> 4) {
        return false;
    }
    let v = v.clamp(0, 15);
    let Some(c) = te_mut(srv, x, y, z) else { return false };
    if c.has("C") && c.int("C") == v as i64 {
        return true;
    }
    c.set("C", Tag::Int(v));
    crate::redstone_diode::notify_comparators(srv, (x, y, z));
    true
}

// ------------------------------------------------------------------ set_block 안 (Chunk.setBlockState 의 breakBlock / onBlockAdded)

/// tick::set_block: 블록 종류가 바뀌었을 때 (정품 Chunk.setBlockState: 옛 블록 breakBlock → 새 블록 onBlockAdded, 이웃 알림은 그 뒤)
pub fn block_changed(srv: &mut Server, x: i32, y: i32, z: i32, old: u16, new: u16) {
    if old >> 4 == new >> 4 {
        return;
    }
    if old >> 4 >= block::BLOCK_FIRST {
        fire(srv, hook::REMOVED, x, y, z, old, new as i32, 0);
        // ---- mods v6 컨테이너 ---- BlockFurnace/BlockChest.breakBlock: 내용물 떨굼 (정의 drop_on_break)
        if block::def(old >> 4).is_some_and(|d| d.inventory.is_some()) {
            crate::container::v5_removed(srv, (x, y, z), old >> 4);
        }
        // BlockContainer.breakBlock: removeTileEntity
        te_remove(srv, x, y, z);
    }
    if new >> 4 >= block::BLOCK_FIRST {
        // ---- mods v6 컨테이너 ---- 새 컨테이너는 바로 살아 있는 타일로 (틱 훅이 놓자마자 돈다 — 정품은 setBlockState 가 createNewTileEntity)
        if block::def(new >> 4).is_some_and(|d| d.inventory.is_some()) {
            crate::container::tiles::ensure(srv, (x, y, z));
        }
        fire(srv, hook::ADDED, x, y, z, new, old as i32, 0);
    }
}

/// randtick 표 (needsRandomTick) 의 v5 판
#[inline]
pub fn ticks_randomly(num: u16) -> bool {
    num >= block::BLOCK_FIRST && block::def(num).is_some_and(|d| d.wants(hook::RANDOM_TICK))
}
