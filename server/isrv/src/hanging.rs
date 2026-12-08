//! 매달린 엔티티 (정품 `un` EntityHanging): 그림 `uq` EntityPainting · 아이템 액자 `uo` EntityItemFrame.
//! (울타리 매듭 `up` 은 끈과 함께 crate::lead)
//!
//! - 놓기: `zu` ItemHangingEntity.onItemUse — 위·아래 면은 안 됨, 누른 칸 + 면 칸에 붙이고 `un.j()` onValidSurface 일 때만 하나 줄임
//! - 자리: `un.o()` — 칸 가운데에서 벽 쪽으로 0.46875, 너비·높이가 32 의 배수면 0.5 칸 비켜 놓음, 상자 두께 1/32
//! - 검사: `un.t_()` — `c++ == 100` 마다 (101 틱에 한 번) 붙은 면이 없으면 부서짐(떨굼은 b(null))
//! - 때림: `un.l(pk)` hitByEntity → `un.a(ow, float)` — 액자에 아이템이 있으면 아이템만 떨어짐(폭발 제외) `uo.a(ow,float)`
//! - 액자 우클릭 `uo.e(wn)`: 비었으면 든 아이템 1개(크리에이티브는 안 줄음), 있으면 돌리기 (0..7)
//! - 비교기 `afx.f` 가 꽉 찬 블록 너머 공기 칸의 액자(방향이 같은 것 1개)를 읽음 `uo.q()`
//! - 떨굼 `uq.b(pk)`·`uo.a(pk, boolean)`: doEntityDrops, 크리에이티브 플레이어가 부순 것은 안 떨굼, 액자 아이템은 ItemDropChance 확률
//! - 생성 패킷 `lh.c()`: 그림 S10(이름·칸·수평 방향), 액자 S0E 71(칸×32, 데이터 = 수평 방향) + S1C 전체 (pk 0~4, 액자 8·9)
//! - 저장 `un.b(dn)`: Facing·TileX/Y/Z (+ Motive / Item·ItemRotation·ItemDropChance), 읽기는 옛 Direction·Dir 도
//!
//! 다른 점(미확인): 정품 onValidSurface 의 충돌 상자 검사 adm.a(pk, aug) 는 보트·수레 충돌 상자도 보지만 여기선 블록만 본다.
//! 화살·눈덩이가 그림을 맞히는 경로는 아직 없다.

use crate::mob::phys::Aabb;
use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use crate::server::{angle, Server};
use std::cell::RefCell;

/// uq.a EnumArt: (이름, 너비, 높이) 픽셀 — 정품 순서 그대로 (무작위 고르기가 이 순서의 목록을 쓴다)
pub const ARTS: [(&str, i32, i32); 26] = [
    ("Kebab", 16, 16),
    ("Aztec", 16, 16),
    ("Alban", 16, 16),
    ("Aztec2", 16, 16),
    ("Bomb", 16, 16),
    ("Plant", 16, 16),
    ("Wasteland", 16, 16),
    ("Pool", 32, 16),
    ("Courbet", 32, 16),
    ("Sea", 32, 16),
    ("Sunset", 32, 16),
    ("Creebet", 32, 16),
    ("Wanderer", 16, 32),
    ("Graham", 16, 32),
    ("Match", 32, 32),
    ("Bust", 32, 32),
    ("Stage", 32, 32),
    ("Void", 32, 32),
    ("SkullAndRoses", 32, 32),
    ("Wither", 32, 32),
    ("Fighters", 64, 32),
    ("Pointer", 64, 64),
    ("Pigscene", 64, 64),
    ("BurningSkull", 64, 64),
    ("Skeleton", 64, 48),
    ("DonkeyKong", 64, 48),
];

#[derive(Clone, Debug, PartialEq)]
pub enum HKind {
    /// ARTS 의 번호
    Painting(usize),
    Frame { item: Option<Item>, rot: u8, drop_chance: f32 },
    /// up EntityLeashKnot (울타리 매듭 — 끈은 crate::lead)
    Knot,
}

#[derive(Clone, Debug)]
pub struct Hanging {
    pub eid: i32,
    pub kind: HKind,
    /// un.a hangingPosition (벽 앞 칸)
    pub pos: (i32, i32, i32),
    /// un.b — cq 숫자 (2 북 · 3 남 · 4 서 · 5 동)
    pub facing: u8,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub bb: Aabb,
    /// un.c 검사 세기
    counter: i32,
    pub removed: bool,
    pub uuid: u128,
    nbt_extra: Compound,
}

#[derive(Default)]
pub struct Stash {
    pub list: Vec<Hanging>,
    next: i32,
}

thread_local! {
    static STASH: RefCell<Stash> = RefCell::new(Stash::default());
}

pub fn with<R>(f: impl FnOnce(&mut Stash) -> R) -> R {
    STASH.with(|s| f(&mut s.borrow_mut()))
}

pub fn swap_dim(s: &mut Stash) {
    STASH.with(|t| std::mem::swap(&mut *t.borrow_mut(), s));
}

/// cq → 수평 번호 (cq.b(): 남 0 · 서 1 · 북 2 · 동 3)
pub fn horiz(f: u8) -> u8 {
    match f {
        3 => 0,
        4 => 1,
        2 => 2,
        _ => 3,
    }
}

/// 수평 번호 → cq (cq.b(int))
pub fn from_horiz(h: i32) -> u8 {
    match h.rem_euclid(4) {
        0 => 3,
        1 => 4,
        2 => 2,
        _ => 5,
    }
}

fn dir(f: u8) -> (i32, i32) {
    match f {
        2 => (0, -1),
        3 => (0, 1),
        4 => (-1, 0),
        _ => (1, 0),
    }
}

/// cq.f() rotateYCCW: 북→서→남→동→북
fn ccw(f: u8) -> u8 {
    match f {
        2 => 4,
        4 => 3,
        3 => 5,
        _ => 2,
    }
}

impl Hanging {
    /// un.l() / un.m() 너비·높이 (픽셀)
    pub fn size(&self) -> (i32, i32) {
        match &self.kind {
            HKind::Painting(a) => (ARTS[*a].1, ARTS[*a].2),
            HKind::Frame { .. } => (12, 12),
            HKind::Knot => (9, 9),
        }
    }

    /// un.a(cq) + un.o(): 방향을 정하고 자리·상자를 다시 셈
    fn place(&mut self) {
        if self.kind == HKind::Knot {
            // up(adm, cj): 칸 가운데, 상자 ±0.1875 · 아래 −0.125 위 +0.375 (un.b 가 칸을 다시 정하지만 같은 칸이라 o() 안 부름)
            let (x, y, z) = (self.pos.0 as f64 + 0.5, self.pos.1 as f64 + 0.5, self.pos.2 as f64 + 0.5);
            self.x = x;
            self.y = y;
            self.z = z;
            self.bb = Aabb::new(x - 0.1875, y - 0.25 + 0.125, z - 0.1875, x + 0.1875, y + 0.25 + 0.125, z + 0.1875);
            return;
        }
        let (w, h) = self.size();
        let off = |p: i32| if p % 32 == 0 { 0.5 } else { 0.0 };
        let (fx, fz) = dir(self.facing);
        let (cx, cz) = dir(ccw(self.facing));
        let mut x = self.pos.0 as f64 + 0.5 - fx as f64 * 0.46875;
        let mut y = self.pos.1 as f64 + 0.5;
        let mut z = self.pos.2 as f64 + 0.5 - fz as f64 * 0.46875;
        let ow = off(w);
        y += off(h);
        x += ow * cx as f64;
        z += ow * cz as f64;
        self.x = x;
        self.y = y;
        self.z = z;
        let (mut hx, hy, mut hz) = (w as f64, h as f64, w as f64);
        if matches!(self.facing, 2 | 3) {
            hz = 1.0;
        } else {
            hx = 1.0;
        }
        let (hx, hy, hz) = (hx / 32.0, hy / 32.0, hz / 32.0);
        self.bb = Aabb::new(x - hx, y - hy, z - hz, x + hx, y + hy, z + hz);
    }

    fn new(kind: HKind, pos: (i32, i32, i32), facing: u8) -> Hanging {
        let mut h = Hanging { eid: 0, kind, pos, facing, x: 0.0, y: 0.0, z: 0.0, bb: Aabb::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0), counter: 0, removed: false, uuid: 0, nbt_extra: Compound::new() };
        h.place();
        h
    }

    /// uo.q(): 비교기 값
    pub fn comparator(&self) -> i32 {
        match &self.kind {
            HKind::Frame { item: Some(_), rot, .. } => (*rot % 8) as i32 + 1,
            _ => 0,
        }
    }
}

/// un.j() onValidSurface
fn valid(srv: &Server, h: &Hanging, others: &[Hanging]) -> bool {
    if h.kind == HKind::Knot {
        // up.j(): 그 칸이 울타리(agt)
        return crate::lead::is_fence(srv.world.get(h.pos.0, h.pos.1, h.pos.2));
    }
    let mut boxes = Vec::new();
    crate::mob::blocks::colliding_boxes(&srv.world, &h.bb, &mut boxes);
    if boxes.iter().any(|b| b.intersects(&h.bb)) {
        return false;
    }
    let (w, ht) = h.size();
    let (nw, nh) = ((w / 16).max(1), (ht / 16).max(1));
    let (fx, fz) = dir(h.facing);
    let wall = (h.pos.0 - fx, h.pos.1, h.pos.2 - fz);
    let (cx, cz) = dir(ccw(h.facing));
    for i in 0..nw {
        for j in 0..nh {
            let s = srv.world.get(wall.0 + cx * i, wall.1 + j, wall.2 + cz * i);
            // afh.t().a() isSolid || agd.d(afh) isRedstoneRepeaterBlock (반복기·비교기)
            if !crate::randtick::mat_solid(crate::randtick::mat(s)) && !matches!(s >> 4, 93 | 94 | 149 | 150) {
                return false;
            }
        }
    }
    !others.iter().any(|o| o.eid != h.eid && !o.removed && o.bb.intersects(&h.bb))
}

fn alloc_eid() -> i32 {
    with(|s| {
        if s.next < 230_000_000 {
            s.next = 230_000_000;
        }
        s.next += 1;
        s.next
    })
}

/// lh.c() 생성 패킷 + lh.b(lf) 의 S1C 전체 (pk.h 0~4, uo.h 8·9)
fn spawn_packets(h: &Hanging) -> Vec<Out> {
    let mut v = Vec::new();
    match &h.kind {
        HKind::Painting(a) => {
            // fo: eid, 이름(최대 13), 칸, 수평 방향
            let mut o = Out::id(0x10);
            o.varint(h.eid).string(ARTS[*a].0).pos(h.pos.0, h.pos.1, h.pos.2).u8(horiz(h.facing));
            v.push(o);
        }
        HKind::Knot => {
            // fk(this, 77): 자리는 칸 × 32, 데이터 0 (속도 없음)
            let mut o = Out::id(0x0E);
            o.varint(h.eid).u8(77).i32(h.pos.0 * 32).i32(h.pos.1 * 32).i32(h.pos.2 * 32).i8(0).i8(0).i32(0);
            v.push(o);
        }
        HKind::Frame { .. } => {
            // fk(this, 71, b.b()): 자리는 칸 × 32 로 덮어씀, pitch 0, yaw = 방향×90, 데이터 > 0 이면 속도(0)
            let data = horiz(h.facing) as i32;
            let mut o = Out::id(0x0E);
            o.varint(h.eid).u8(71).i32(h.pos.0 * 32).i32(h.pos.1 * 32).i32(h.pos.2 * 32);
            o.i8(0).i8(angle((data * 90) as f32)).i32(data);
            if data > 0 {
                o.i16(0).i16(0).i16(0);
            }
            v.push(o);
        }
    }
    let mut m = Out::id(0x1C);
    m.varint(h.eid);
    m.u8(0).i8(0);
    m.u8((1 << 5) | 1).i16(300);
    m.u8((4 << 5) | 2).string("");
    m.u8(3).i8(0);
    m.u8(4).i8(0);
    if let HKind::Frame { item, rot, .. } = &h.kind {
        m.u8((5 << 5) | 8).slot(item.as_ref());
        m.u8(9).i8(*rot as i8);
    }
    m.u8(0x7F);
    v.push(m);
    v
}

/// 액자 메타 8·9 가 바뀌었을 때 (pz.a → lh.b() S1C)
fn send_frame_meta(srv: &Server, h: &Hanging) {
    if let HKind::Frame { item, rot, .. } = &h.kind {
        let mut m = Out::id(0x1C);
        m.varint(h.eid).u8((5 << 5) | 8).slot(item.as_ref()).u8(9).i8(*rot as i8).u8(0x7F);
        srv.broadcast(m);
    }
}

pub fn add(srv: &mut Server, mut h: Hanging) -> i32 {
    h.eid = alloc_eid();
    if h.uuid == 0 {
        let r = srv.mobs.rng();
        h.uuid = ((r.next_long() as u64 as u128) << 64) | r.next_long() as u64 as u128;
    }
    for o in spawn_packets(&h) {
        srv.broadcast(o);
    }
    let eid = h.eid;
    with(|s| s.list.push(h));
    eid
}

pub fn send_all_to(srv: &Server, i: usize) {
    let pkts = with(|s| s.list.iter().filter(|h| !h.removed).flat_map(spawn_packets).collect::<Vec<_>>());
    for o in pkts {
        srv.players[i].conn.send(o);
    }
}

fn destroy_packet(srv: &Server, eids: &[i32]) {
    if eids.is_empty() {
        return;
    }
    let mut d = Out::id(0x13);
    d.varint(eids.len() as i32);
    for e in eids {
        d.varint(*e);
    }
    srv.broadcast(d);
}

/// 부순 쪽 (un.b(pk) onBroken 의 인자)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Breaker {
    None,
    Player(usize),
    Other,
}

/// pk.a(zx, 0.0F) entityDropItem
fn drop_at(srv: &mut Server, h: &Hanging, it: Item) {
    crate::entity::spawn_item(srv, h.x, h.y, h.z, it, false);
}

/// uq.b(pk) / uo.a(pk, true): 떨굼
fn on_broken(srv: &mut Server, h: &Hanging, by: Breaker) {
    if !srv.level.rule_bool("doEntityDrops") {
        return;
    }
    let creative = matches!(by, Breaker::Player(i) if srv.players.get(i).is_some_and(|p| p.creative()));
    match &h.kind {
        HKind::Painting(_) => {
            if !creative {
                drop_at(srv, h, Item::new(321, 1, 0));
            }
        }
        // up.b(pk): 아무것도 안 떨굼
        HKind::Knot => {}
        HKind::Frame { item, drop_chance, .. } => {
            // uo.b(zx): 지도면 "frame-<eid>" 표시를 지움 — 크리에이티브이거나 아이템이 떨어질 때만
            if creative {
                if let Some(it) = item {
                    crate::map::frame_removed(srv, it, h.eid);
                }
                return;
            }
            drop_at(srv, h, Item::new(389, 1, 0));
            if let Some(it) = item {
                // V.nextFloat() < c — 엔티티 자기 난수 (세계 난수로 대신)
                if srv.mobs.rng().next_float() < *drop_chance {
                    crate::map::frame_removed(srv, it, h.eid);
                    drop_at(srv, h, it.clone());
                }
            }
        }
    }
}

/// uo.a(pk, false): 아이템만 떨굼 (액자는 남음)
fn drop_frame_item(srv: &mut Server, h: &Hanging, by: Breaker) {
    if !srv.level.rule_bool("doEntityDrops") {
        return;
    }
    if matches!(by, Breaker::Player(i) if srv.players.get(i).is_some_and(|p| p.creative())) {
        if let HKind::Frame { item: Some(it), .. } = &h.kind {
            crate::map::frame_removed(srv, it, h.eid);
        }
        return;
    }
    if let HKind::Frame { item: Some(it), drop_chance, .. } = &h.kind {
        if srv.mobs.rng().next_float() < *drop_chance {
            crate::map::frame_removed(srv, it, h.eid);
            drop_at(srv, h, it.clone());
        }
    }
}

/// un.a(ow, float) attackEntityFrom (uo 는 폭발이 아니고 아이템이 있으면 아이템만)
pub fn damage(srv: &mut Server, eid: i32, by: Breaker, explosion: bool) -> bool {
    let Some(h) = with(|s| s.list.iter().find(|h| h.eid == eid && !h.removed).cloned()) else { return false };
    if let HKind::Frame { item: Some(_), .. } = &h.kind {
        if !explosion {
            drop_frame_item(srv, &h, by);
            set_item(srv, eid, None);
            return true;
        }
    }
    with(|s| {
        if let Some(x) = s.list.iter_mut().find(|x| x.eid == eid) {
            x.removed = true;
        }
    });
    on_broken(srv, &h, by);
    destroy_packet(srv, &[eid]);
    with(|s| s.list.retain(|x| x.eid != eid));
    if matches!(h.kind, HKind::Frame { .. }) {
        crate::redstone_diode::notify_comparators(srv, h.pos);
    }
    true
}

/// uo.a(zx, true): 아이템을 넣고(1개 복사) 비교기를 깨움
fn set_item(srv: &mut Server, eid: i32, it: Option<Item>) {
    let changed = with(|s| {
        let h = s.list.iter_mut().find(|h| h.eid == eid)?;
        if let HKind::Frame { item, .. } = &mut h.kind {
            *item = it.map(|mut i| {
                i.count = 1;
                i
            });
            Some(h.clone())
        } else {
            None
        }
    });
    if let Some(h) = changed {
        send_frame_meta(srv, &h);
        crate::redstone_diode::notify_comparators(srv, h.pos);
    }
}

/// C02 (lm.a(in)): 0 = 쓰기(pk.e interactFirst), 1 = 때리기 (wn.f → un.l hitByEntity)
pub fn use_entity(srv: &mut Server, i: usize, target: i32, action: i32) -> bool {
    let Some(h) = with(|s| s.list.iter().find(|h| h.eid == target && !h.removed).cloned()) else { return false };
    if srv.players[i].spectator() {
        return true;
    }
    if h.kind == HKind::Knot && action == 0 {
        crate::lead::knot_interact(srv, i, &h);
        return true;
    }
    match action {
        1 => {
            damage(srv, target, Breaker::Player(i), false);
        }
        0 => {
            if let HKind::Frame { item, rot, .. } = &h.kind {
                if item.is_none() {
                    // uo.e: 든 아이템을 넣고, 크리에이티브가 아니면 하나 줄임
                    let slot = srv.players[i].inv.held;
                    if let Some(held) = srv.players[i].inv.main[slot].clone() {
                        set_item(srv, target, Some(held));
                        if !srv.players[i].creative() {
                            if let Some(s) = &mut srv.players[i].inv.main[slot] {
                                s.count -= 1;
                                if s.count <= 0 {
                                    srv.players[i].inv.main[slot] = None;
                                }
                            }
                            srv.send_slot(i, 36 + slot as i16);
                        }
                    }
                } else {
                    let nr = (*rot + 1) % 8;
                    let h2 = with(|s| {
                        let x = s.list.iter_mut().find(|x| x.eid == target)?;
                        if let HKind::Frame { rot, .. } = &mut x.kind {
                            *rot = nr;
                        }
                        Some(x.clone())
                    });
                    if let Some(h2) = h2 {
                        send_frame_meta(srv, &h2);
                        crate::redstone_diode::notify_comparators(srv, h2.pos);
                    }
                }
            }
        }
        _ => {}
    }
    true
}

/// zu.a onItemUse (그림 321 · 액자 389)
pub fn use_item_on_block(srv: &mut Server, i: usize, held: &Item, x: i32, y: i32, z: i32, face: u8) -> bool {
    if !matches!(held.id, 321 | 389) {
        return false;
    }
    // 위·아래 면이면 false (다음 갈래로)
    if face <= 1 {
        return false;
    }
    let (fx, fz) = dir(face);
    let pos = (x + fx, y, z + fz);
    let others = with(|s| s.list.clone());
    let made = if held.id == 389 {
        Some(Hanging::new(HKind::Frame { item: None, rot: 0, drop_chance: 1.0 }, pos, face))
    } else {
        // uq(adm, cj, cq): 맞는 그림을 모두 모아 무작위 하나 (엔티티 난수 V)
        let mut ok = Vec::new();
        for a in 0..ARTS.len() {
            let h = Hanging::new(HKind::Painting(a), pos, face);
            if valid(srv, &h, &others) {
                ok.push(a);
            }
        }
        let a = if ok.is_empty() { 0 } else { ok[srv.mobs.rng().next_int_n(ok.len() as i32) as usize] };
        Some(Hanging::new(HKind::Painting(a), pos, face))
    };
    let Some(h) = made else { return true };
    if valid(srv, &h, &others) {
        add(srv, h);
        if !srv.players[i].creative() {
            let slot = srv.players[i].inv.held;
            if let Some(s) = &mut srv.players[i].inv.main[slot] {
                s.count -= 1;
                if s.count <= 0 {
                    srv.players[i].inv.main[slot] = None;
                }
            }
            srv.send_slot(i, 36 + slot as i16);
        }
    }
    true
}

/// un.t_(): c++ == 100 마다 붙은 면 검사
pub fn tick(srv: &mut Server) {
    let due: Vec<i32> = with(|s| {
        let mut v = Vec::new();
        for h in s.list.iter_mut() {
            let c = h.counter;
            h.counter += 1;
            if c == 100 {
                h.counter = 0;
                if !h.removed {
                    v.push(h.eid);
                }
            }
        }
        v
    });
    for eid in due {
        let others = with(|s| s.list.clone());
        let Some(h) = others.iter().find(|h| h.eid == eid).cloned() else { continue };
        if !valid(srv, &h, &others) {
            with(|s| s.list.retain(|x| x.eid != eid));
            on_broken(srv, &h, Breaker::None);
            destroy_packet(srv, &[eid]);
            if matches!(h.kind, HKind::Frame { .. }) {
                crate::redstone_diode::notify_comparators(srv, h.pos);
            }
        }
    }
}

/// adi.a doExplosionA 의 엔티티 갈래: 상자가 폭발 범위에 닿고 거리/지름 ≤ 1, 눈 높이 방향 길이 ≠ 0 이면 a(ow 폭발)
pub fn explosion(srv: &mut Server, center: (f64, f64, f64), f3: f64, area: &Aabb) {
    let hit: Vec<i32> = with(|s| {
        s.list
            .iter()
            .filter(|h| !h.removed && h.bb.intersects(area))
            .filter(|h| {
                let (dx, dy, dz) = (h.x - center.0, h.y - center.1, h.z - center.2);
                if (dx * dx + dy * dy + dz * dz).sqrt() / f3 > 1.0 {
                    return false;
                }
                // pk.aS() getEyeHeight = 높이 0.5 × 0.85
                let ey = h.y + 0.5 * 0.85 - center.1;
                (dx * dx + ey * ey + dz * dz).sqrt() != 0.0
            })
            .map(|h| h.eid)
            .collect()
    });
    for eid in hit {
        damage(srv, eid, Breaker::Other, true);
    }
}

/// afx.a(adm, cq, cj): 그 칸 상자에 닿는, 방향이 같은 액자가 꼭 하나면 그 값
pub fn comparator_at(x: i32, y: i32, z: i32, facing: u8) -> Option<i32> {
    let cell = Aabb::new(x as f64, y as f64, z as f64, x as f64 + 1.0, y as f64 + 1.0, z as f64 + 1.0);
    with(|s| {
        let v: Vec<&Hanging> = s.list.iter().filter(|h| !h.removed && matches!(h.kind, HKind::Frame { .. }) && h.facing == facing && h.bb.intersects(&cell)).collect();
        if v.len() == 1 {
            Some(v[0].comparator())
        } else {
            None
        }
    })
}

/// /kill 따위로 없앰 (떨굼 없음, pk.J setDead)
pub fn kill(srv: &mut Server, eid: i32) -> bool {
    let found = with(|s| {
        let k = s.list.iter().position(|h| h.eid == eid)?;
        Some(s.list.remove(k))
    });
    match found {
        Some(h) => {
            destroy_packet(srv, &[eid]);
            if matches!(h.kind, HKind::Frame { .. }) {
                crate::redstone_diode::notify_comparators(srv, h.pos);
            }
            true
        }
        None => false,
    }
}

// ───────── 저장 ─────────

pub fn is_save_id(s: &str) -> bool {
    s == "Painting" || s == "ItemFrame"
}

/// un.a(dn) + uq.a(dn) / uo.a(dn)
pub fn load_tag(srv: &mut Server, t: &Compound) -> Option<i32> {
    let mut pos = (t.int("TileX") as i32, t.int("TileY") as i32, t.int("TileZ") as i32);
    let facing = if t.has("Direction") {
        let f = from_horiz(t.int("Direction") as i32);
        let (dx, dz) = dir(f);
        pos = (pos.0 + dx, pos.1, pos.2 + dz);
        f
    } else if t.has("Facing") {
        from_horiz(t.int("Facing") as i32)
    } else {
        from_horiz(t.int("Dir") as i32)
    };
    let kind = if t.str("id") == "Painting" {
        let name = t.str("Motive");
        HKind::Painting(ARTS.iter().position(|a| a.0 == name).unwrap_or(0))
    } else {
        let mut item = None;
        let mut rot = 0u8;
        let mut drop_chance = 1.0f32;
        if let Some(c) = t.compound("Item") {
            if !c.0.is_empty() {
                item = Item::from_nbt(c).map(|mut i| {
                    i.count = 1;
                    i
                });
                rot = (t.int("ItemRotation") as i32).rem_euclid(8) as u8;
                if t.has("ItemDropChance") {
                    drop_chance = t.float("ItemDropChance") as f32;
                }
                // 옛 저장 (Direction): 돌림이 45° 단위가 아니라 90° 단위였다
                if t.has("Direction") {
                    rot = (rot * 2) % 8;
                }
            }
        }
        HKind::Frame { item, rot, drop_chance }
    };
    let mut h = Hanging::new(kind, pos, facing);
    if t.has("UUIDMost") {
        h.uuid = ((t.int("UUIDMost") as u64 as u128) << 64) | t.int("UUIDLeast") as u64 as u128;
        if with(|s| s.list.iter().any(|o| o.uuid == h.uuid && !o.removed)) {
            return None;
        }
    }
    h.nbt_extra = t.clone();
    Some(add(srv, h))
}

pub fn write_tag(h: &Hanging) -> Compound {
    let mut t = h.nbt_extra.clone();
    for k in ["Direction", "Dir", "Item", "ItemRotation", "ItemDropChance"] {
        t.remove(k);
    }
    t.set("id", Tag::Str(if matches!(h.kind, HKind::Painting(_)) { "Painting" } else { "ItemFrame" }.into()));
    // (매듭은 up.d(dn) 이 false 라 저장되지 않는다 — saved() 가 거름)
    t.set("Pos", Tag::doubles(&[h.x, h.y, h.z]));
    t.set("Motion", Tag::doubles(&[0.0, 0.0, 0.0]));
    t.set("Rotation", Tag::floats(&[(horiz(h.facing) as i32 * 90) as f32, 0.0]));
    t.set("FallDistance", Tag::Float(0.0));
    t.set("Fire", Tag::Short(0));
    t.set("Air", Tag::Short(300));
    t.set("OnGround", Tag::Byte(0));
    if !t.has("Dimension") {
        t.set("Dimension", Tag::Int(0));
    }
    t.set("Invulnerable", Tag::Byte(0));
    t.set("PortalCooldown", Tag::Int(0));
    t.set("UUIDMost", Tag::Long((h.uuid >> 64) as u64 as i64));
    t.set("UUIDLeast", Tag::Long(h.uuid as u64 as i64));
    match &h.kind {
        HKind::Painting(a) => t.set("Motive", Tag::Str(ARTS[*a].0.into())),
        HKind::Knot => {}
        HKind::Frame { item, rot, drop_chance } => {
            if let Some(it) = item {
                t.set("Item", Tag::Compound(it.to_nbt(None)));
                t.set("ItemRotation", Tag::Byte(*rot as i8));
                t.set("ItemDropChance", Tag::Float(*drop_chance));
            }
        }
    }
    t.set("Facing", Tag::Byte(horiz(h.facing) as i8));
    t.set("TileX", Tag::Int(h.pos.0));
    t.set("TileY", Tag::Int(h.pos.1));
    t.set("TileZ", Tag::Int(h.pos.2));
    t
}

/// 저장 직전 청크 Entities 에 넣는다 (자리 = 엔티티 x,z 의 청크)
pub fn saved() -> Vec<((i32, i32), Compound)> {
    with(|s| s.list.iter().filter(|h| !h.removed && h.kind != HKind::Knot).map(|h| (((h.x.floor() as i32) >> 4, (h.z.floor() as i32) >> 4), write_tag(h))).collect())
}

/// 내려간 청크의 것을 목록에서 뺀다
pub fn forget_unloaded(srv: &Server) {
    with(|s| s.list.retain(|h| srv.world.chunks.contains_key(&((h.x.floor() as i32) >> 4, (h.z.floor() as i32) >> 4))));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall(s: &mut Server) {
        // x=5 에 3×3 돌벽 (y 4..6, z 0..2), 앞(서쪽) 공기
        for y in 4..7 {
            for z in 0..3 {
                crate::tick::set_block_quiet(s, 5, y, z, 1 << 4);
            }
        }
    }

    #[test]
    fn frame_position_box_and_valid_surface() {
        let mut s = crate::randtick::tests::overworld("hang-pos");
        wall(&mut s);
        with(|t| t.list.clear());
        // 벽 서쪽 면(4)을 누름 → 칸 (4,5,1), 방향 서
        let h = Hanging::new(HKind::Frame { item: None, rot: 0, drop_chance: 1.0 }, (4, 5, 1), 4);
        assert!((h.x - (4.5 + 0.46875)).abs() < 1e-9 && (h.y - 5.5).abs() < 1e-9 && (h.z - 1.5).abs() < 1e-9, "{h:?}");
        assert!((h.bb.max.z - h.bb.min.z - 0.75).abs() < 1e-9 && (h.bb.max.x - h.bb.min.x - 1.0 / 16.0).abs() < 1e-9);
        assert!(valid(&s, &h, &[]));
        // 벽이 없으면 안 됨
        let h2 = Hanging::new(HKind::Frame { item: None, rot: 0, drop_chance: 1.0 }, (4, 5, 5), 4);
        assert!(!valid(&s, &h2, &[]));
        // 다른 매달린 것과 겹치면 안 됨
        let mut h3 = h.clone();
        h3.eid = 99;
        assert!(!valid(&s, &h, &[h3]));
        // 2×2 그림: 0.5 칸 비켜 (ccw 서→남 = +z), 위로 0.5
        let p = Hanging::new(HKind::Painting(14), (4, 5, 1), 4);
        assert!((p.z - 2.0).abs() < 1e-9 && (p.y - 6.0).abs() < 1e-9, "{p:?}");
        assert!(valid(&s, &p, &[]));
        // 4×4 는 벽이 3×3 이라 안 됨
        let big = Hanging::new(HKind::Painting(21), (4, 5, 1), 4);
        assert!(!valid(&s, &big, &[]));
        with(|t| t.list.clear());
    }

    #[test]
    fn frame_item_rotate_comparator_and_break() {
        let mut s = crate::randtick::tests::overworld("hang-use");
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 2.5, 4.0, 1.5));
        wall(&mut s);
        with(|t| t.list.clear());
        s.players[0].mode = 0;
        s.players[0].inv.main[0] = Some(Item::new(389, 2, 0));
        s.players[0].inv.held = 0;
        assert!(use_item_on_block(&mut s, 0, &Item::new(389, 2, 0), 5, 5, 1, 4));
        assert_eq!(s.players[0].inv.main[0].as_ref().map(|i| i.count), Some(1));
        let eid = with(|t| t.list[0].eid);
        // 위 면은 안 됨
        assert!(!use_item_on_block(&mut s, 0, &Item::new(389, 1, 0), 5, 6, 1, 1));
        // 다이아몬드 3개를 들고 우클릭 → 1개 들어가고 2개 남음
        s.players[0].inv.main[0] = Some(Item::new(264, 3, 0));
        use_entity(&mut s, 0, eid, 0);
        assert_eq!(s.players[0].inv.main[0].as_ref().map(|i| i.count), Some(2));
        assert_eq!(comparator_at(4, 5, 1, 4), Some(1));
        for _ in 0..8 {
            use_entity(&mut s, 0, eid, 0);
        }
        assert_eq!(comparator_at(4, 5, 1, 4), Some(1), "8 번 돌리면 제자리");
        use_entity(&mut s, 0, eid, 0);
        assert_eq!(comparator_at(4, 5, 1, 4), Some(2));
        assert_eq!(comparator_at(4, 5, 1, 5), None, "방향이 다르면 안 읽음");
        // 때리면 아이템만 떨어지고 액자는 남음
        let before = s.entities.len();
        use_entity(&mut s, 0, eid, 1);
        assert_eq!(s.entities.len(), before + 1);
        assert_eq!(comparator_at(4, 5, 1, 4), Some(0));
        // 한 번 더 때리면 액자가 떨어지고 사라짐
        use_entity(&mut s, 0, eid, 1);
        assert_eq!(s.entities.len(), before + 2);
        assert!(with(|t| t.list.is_empty()));
        with(|t| t.list.clear());
    }

    #[test]
    fn painting_falls_when_wall_removed_after_101_ticks_and_saves() {
        let mut s = crate::randtick::tests::overworld("hang-tick");
        wall(&mut s);
        with(|t| t.list.clear());
        let h = Hanging::new(HKind::Painting(0), (4, 5, 1), 4);
        add(&mut s, h);
        let t = write_tag(&with(|t| t.list[0].clone()));
        assert_eq!((t.str("id"), t.str("Motive"), t.int("Facing"), t.int("TileX")), ("Painting", "Kebab", 1, 4));
        crate::tick::set_block_quiet(&mut s, 5, 5, 1, 0);
        for _ in 0..100 {
            tick(&mut s);
        }
        assert_eq!(with(|t| t.list.len()), 1, "100 틱까지는 그대로");
        let before = s.entities.len();
        tick(&mut s);
        assert!(with(|t| t.list.is_empty()), "101 번째 틱에 검사");
        assert_eq!(s.entities.len(), before + 1, "그림 하나 떨굼");
        // 읽기: 옛 Direction 은 칸을 그 방향으로 한 칸 옮김
        let mut old = Compound::new();
        old.set("id", Tag::Str("ItemFrame".into()));
        old.set("TileX", Tag::Int(5));
        old.set("TileY", Tag::Int(5));
        old.set("TileZ", Tag::Int(1));
        old.set("Direction", Tag::Byte(1));
        crate::tick::set_block_quiet(&mut s, 5, 5, 1, 1 << 4);
        load_tag(&mut s, &old);
        let l = with(|t| t.list[0].clone());
        assert_eq!((l.pos, l.facing), ((4, 5, 1), 4));
    }
}

/// up.b(adm, cj): 그 칸의 매듭 / up.a(adm, cj): 새로 만들어 넣음 (forceSpawn)
pub fn knot_at(srv: &mut Server, pos: (i32, i32, i32), create: bool) -> Option<i32> {
    if let Some(e) = with(|s| s.list.iter().find(|h| !h.removed && h.kind == HKind::Knot && h.pos == pos).map(|h| h.eid)) {
        return Some(e);
    }
    if !create {
        return None;
    }
    Some(add(srv, Hanging::new(HKind::Knot, pos, 3)))
}

/// 매듭 setDead (pk.J) — 떨굼 없음
pub fn remove_knot(srv: &mut Server, eid: i32) {
    with(|s| s.list.retain(|h| h.eid != eid));
    destroy_packet(srv, &[eid]);
}

/// 매듭 자리 (끈 당기기 계산용, 서버 없이 읽음)
pub fn knot_pos(eid: i32) -> Option<(f64, f64, f64)> {
    with(|s| s.list.iter().find(|h| h.eid == eid && !h.removed && h.kind == HKind::Knot).map(|h| (h.x, h.y, h.z)))
}
