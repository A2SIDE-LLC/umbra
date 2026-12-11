//! 피스톤 (33/29, als BlockPistonBase), 피스톤 머리 (34, alt), 움직이는 블록 (36, alv + alu TileEntityPiston).
//!
//! - 전원: 자기 여섯 면(미는 방향 제외) + 아래 면 + **위 칸의 여섯 면(아래 제외)** = 준연결(QC)
//!   (als.shouldBeExtended, 1.8.9 BlockPistonBase.shouldBeExtended)
//! - 밀기: alw BlockPistonStructureHelper. 최대 12개, 공기/밀 수 있는 블록만, 부서지는 블록(DESTROY)은
//!   아이템으로 떨어뜨리고, 흑요석·기반암·타일 있는 블록·BLOCK 이동성 블록은 못 민다.
//! - 확장: 머리(34)와 밀린 블록을 36 + 타일(Piston)로 바꾸고 2틱 뒤(정품 타일 진행 0.5→1.0→끝) 실제 블록으로.
//! - 수축: 끈끈이는 앞 두 칸 블록을 당긴다. 피스톤 본체도 36 으로 잠깐 바뀌었다 돌아온다.
//! - 블록 이벤트 S24 (0 확장 / 1 수축) + 소리 tile.piston.out/in.
//! - 블록별 이동성·타일·단단함은 `data/piston189.txt` (정품 jar 덤프, 클라 `src/tile/piston.rs` 와 같은 표).
//! - ---- fix12s-core ---- 1.9 이후 서버(1.12.2·1.16.5)는 `data/piston1122.txt` (1.12.2 jar 덤프 — 198~255 콘크리트·테라코타·셜커 상자·관찰자…
//!   예전엔 1.8.9 표뿐이라 이 블록들이 공기로 보여 밀면 사라졌다). 1.12 awj.a canPush 는 피스톤 방향 인수가 하나 더 있어
//!   유약 테라코타(PUSH_ONLY, bdc.e)는 미는 방향 = 피스톤 방향일 때만 밀린다(끈끈이로 안 당김·슬라임 옆으로 안 붙음).

use crate::nbt::{Compound, Tag};
use crate::proto::Out;
use crate::redstone_power as rp;
use crate::server::Server;
use crate::tick;

pub const STICKY: u16 = 29;
pub const PISTON: u16 = 33;
pub const HEAD: u16 = 34;
pub const MOVING: u16 = 36;

/// data/piston189.txt · piston1122.txt: id mobility air container hardness
/// mobility: 0 보통(bdc.a NORMAL) 1 부서짐(b DESTROY) 2 못 밂(c BLOCK) 3 무시(d IGNORE) 4 밀기만(e PUSH_ONLY — 1.12 표에만)
struct PistonTab {
    mob: [u8; 256],
    air: [bool; 256],
    cont: [bool; 256],
    hard: [f32; 256],
}

fn parse_tab(src: &str) -> PistonTab {
    let mut t = PistonTab { mob: [0; 256], air: [true; 256], cont: [false; 256], hard: [0.0; 256] };
    for l in src.lines() {
        if l.starts_with('#') {
            continue;
        }
        let v: Vec<&str> = l.split_whitespace().collect();
        // `id:meta` 줄(메타마다 다른 값)은 1.12.2 덤프에 하나도 없다 — 있으면 건너뛴다
        let Ok(id) = v[0].parse::<usize>() else { continue };
        t.mob[id] = v[1].parse().unwrap_or(0);
        t.air[id] = v[2] == "1";
        t.cont[id] = v[3] == "1";
        t.hard[id] = v[4].parse().unwrap_or(0.0);
    }
    t
}

/// 지금 서버 버전의 표 (1.8.9·1.7.10 = 1.8.9 덤프, 1.12.2·1.16.5 = 1.12.2 덤프)
fn tab() -> &'static PistonTab {
    static T189: std::sync::OnceLock<PistonTab> = std::sync::OnceLock::new();
    static T1122: std::sync::OnceLock<PistonTab> = std::sync::OnceLock::new();
    if crate::ver::current().v19() {
        T1122.get_or_init(|| parse_tab(include_str!("../../../data/piston1122.txt")))
    } else {
        T189.get_or_init(|| parse_tab(include_str!("../../../data/piston189.txt")))
    }
}

fn is_piston(id: u16) -> bool {
    matches!(id, STICKY | PISTON)
}

/// pos + 방향 d 로 n 칸
fn off(p: (i32, i32, i32), d: u8, n: i32) -> (i32, i32, i32) {
    let (dx, dy, dz) = rp::offset(d);
    (p.0 + dx * n, p.1 + dy * n, p.2 + dz * n)
}

/// als.shouldBeExtended (1.8.9 BlockPistonBase.shouldBeExtended)
fn should_be_extended(srv: &Server, x: i32, y: i32, z: i32, facing: u8) -> bool {
    for f in 0..6u8 {
        if f != facing && rp::is_side_powered(srv, x + rp::F6[f as usize].0, y + rp::F6[f as usize].1, z + rp::F6[f as usize].2, f) {
            return true;
        }
    }
    if rp::is_side_powered(srv, x, y, z, 0) {
        return true;
    }
    let (ux, uy, uz) = (x, y + 1, z);
    for f in 0..6u8 {
        if f != 0 {
            let (dx, dy, dz) = rp::F6[f as usize];
            if rp::is_side_powered(srv, ux + dx, uy + dy, uz + dz, f) {
                return true;
            }
        }
    }
    false
}

/// ---- engfix ---- 번호 256 이상 v5 모드 블록의 정의 (정품 표는 0..255 뿐 — 예전 `id & 255` 는 엉뚱한 정품 줄을 읽었다:
/// 용치 521 → 9 물 → 부서짐). v5 묶음이 없거나 없는 번호면 None
fn v5_def(id: u16) -> Option<std::sync::Arc<crate::v5::block::BlockDef>> {
    if id < crate::v5::BLOCK_MIN {
        return None;
    }
    crate::v5::block::def(id)
}

/// afh.k() getMobilityFlag: 0 보통, 1 부서짐, 2 못 밀음 (v5 = 정의 `push`, 정품 Material 기본 NORMAL)
fn mobility(id: u16) -> u8 {
    // ---- bug1165 ---- 1.16.5 모드 확장 블록(1.13+ 새 블록): 정품 cva PushReaction (표 St.push) — 예전엔 v5 갈래로 가서 공기 취급
    if let Some(st) = ext_st(id) {
        return match st.push() {
            3 => 0,
            n => n,
        };
    }
    if id >= crate::v5::BLOCK_MIN {
        return v5_def(id).map(|d| d.push as u8).unwrap_or(0);
    }
    tab().mob[id as usize]
}

/// ---- bug1165 ---- 1.16.5 모드 확장 블록이면 그 번호 첫 상태 값
fn ext_st(id: u16) -> Option<&'static crate::flat::St> {
    if id < crate::flat::EXT_FIRST || !crate::flat::on() {
        return None;
    }
    crate::flat::st(id << 4)
}

/// getMaterial() == Material.air (v5 블록은 공기가 아니다 — 묶음이 없는 번호만 공기 취급, block::row 의 UNKNOWN 과 같음)
fn is_air(id: u16) -> bool {
    if ext_st(id).is_some() {
        return false;
    }
    if id >= crate::v5::BLOCK_MIN {
        return v5_def(id).is_none();
    }
    tab().air[id as usize]
}

/// 타일 엔티티를 스스로 만드는 블록 (ITileEntityProvider) — v5 는 정의 `tile`·`inventory`
fn has_tile(id: u16) -> bool {
    // ---- bug1165 ---- cea.a isPushable: 블록 엔티티가 있는 블록(isEntityBlock)은 못 민다 — 확장 블록 중 블록 엔티티 있는 것
    if ext_st(id).is_some() {
        return crate::flat::ext(id << 4).is_some_and(|(b, _)| {
            let n = b.local();
            n.ends_with("_sign") || n.ends_with("campfire") || matches!(n, "barrel" | "smoker" | "blast_furnace" | "lectern" | "bell" | "beehive" | "bee_nest" | "jigsaw" | "conduit")
        });
    }
    if id >= crate::v5::BLOCK_MIN {
        return v5_def(id).is_some_and(|d| d.tile || d.inventory.is_some());
    }
    tab().cont[id as usize]
}

/// getBlockHardness (v5 = 정의 `hardness`, 자리표시는 -1)
fn hardness(id: u16) -> f32 {
    if let Some(st) = ext_st(id) {
        return st.hardness;
    }
    if id >= crate::v5::BLOCK_MIN {
        return v5_def(id).map(|d| d.hardness).unwrap_or(0.0);
    }
    tab().hard[id as usize]
}

/// als.a(afh, adm, cj, cq, boolean) canPush · 1.12 awj.a(awt, amu, et, fa 미는 방향, boolean, fa 피스톤 방향)
/// `facing` 은 1.12 PUSH_ONLY(유약 테라코타) 에만 쓰인다 — 1.8.9 표엔 4 가 없어 1.8.9 동작은 그대로
fn can_push(srv: &Server, x: i32, y: i32, z: i32, direction: u8, allow_destroy: bool, facing: u8) -> bool {
    let s = srv.world.get(x, y, z);
    let id = s >> 4;
    if id == 49 {
        return false;
    }
    if y < 0 || (direction == 0 && y == 0) {
        return false;
    }
    if y > 255 || (direction == 1 && y == 255) {
        return false;
    }
    if is_piston(id) {
        if s & 8 != 0 {
            return false;
        }
    } else {
        if hardness(id) < 0.0 {
            return false;
        }
        match mobility(id) {
            2 => return false,
            1 => return allow_destroy,
            // 1.12 awj.a 의 `case e: return ☃ == ☃` (미는 방향 == 피스톤 방향)
            4 => return direction == facing,
            _ => {}
        }
    }
    !has_tile(id)
}

struct Helper {
    direction: u8,
    start: (i32, i32, i32),
    piston: (i32, i32, i32),
    moving: Vec<(i32, i32, i32)>,
    destroy: Vec<(i32, i32, i32)>,
}

impl Helper {
    /// alw.<init>
    fn new(piston: (i32, i32, i32), facing: u8, extending: bool) -> Helper {
        if extending {
            let (dx, dy, dz) = rp::offset(facing);
            Helper { direction: facing, start: (piston.0 + dx, piston.1 + dy, piston.2 + dz), piston, moving: Vec::new(), destroy: Vec::new() }
        } else {
            let dir = rp::opposite(facing);
            let (dx, dy, dz) = rp::offset(facing);
            Helper { direction: dir, start: (piston.0 + dx * 2, piston.1 + dy * 2, piston.2 + dz * 2), piston, moving: Vec::new(), destroy: Vec::new() }
        }
    }

    /// alw.a() canMove
    fn can_move(&mut self, srv: &Server) -> bool {
        self.moving.clear();
        self.destroy.clear();
        let (sx, sy, sz) = self.start;
        let s = srv.world.get(sx, sy, sz);
        if !can_push(srv, sx, sy, sz, self.direction, false, self.direction) {
            if mobility(s >> 4) != 1 {
                return false;
            }
            self.destroy.push(self.start);
            return true;
        }
        if !self.add_block_line(srv, self.start, self.direction) {
            return false;
        }
        // alw.a(): 밀리는 것 중 슬라임 블록은 옆으로 번지는 블록까지 확인한다.
        // (이 검사가 없으면 슬라임에 붙은 블록을 밀지 않고 지나가고, 12개 제한도 세지 않는다)
        let mut i = 0;
        while i < self.moving.len() {
            let p = self.moving[i];
            // ---- bug1165 ---- 1.16 cee.a(buo) isSticky: 슬라임 + 꿀 블록
            if crate::flat::redstone::sticky(srv.world.get(p.0, p.1, p.2)) && !self.branch(srv, p) {
                return false;
            }
            i += 1;
        }
        true
    }

    fn contains(&self, p: (i32, i32, i32)) -> bool {
        self.moving.contains(&p)
    }

    /// alw.a(cj) addBlockLine · 1.12 awn.a(et, fa) — `facing` 은 이 줄을 찾은 방향 (처음 = 미는 방향, 슬라임 옆 = 옆 방향)
    fn add_block_line(&mut self, srv: &Server, pos: (i32, i32, i32), facing: u8) -> bool {
        let s = srv.world.get(pos.0, pos.1, pos.2);
        let mut id = s >> 4;
        if is_air(id) {
            return true;
        }
        if !can_push(srv, pos.0, pos.1, pos.2, self.direction, false, facing) {
            return true;
        }
        if pos == self.piston || self.contains(pos) {
            return true;
        }
        let mut count = 1;
        if count + self.moving.len() > 12 {
            return false;
        }
        // 슬라임 블록이면 뒤로 이어지는 슬라임도 같이 (alw.a 의 while (block == afi.cE))
        // ---- bug1165 ---- 1.16 cee: while isSticky(앞) — 뒤 블록과 canStickToEachOther 가 아니면 멈춤 (꿀·슬라임끼리 안 붙음)
        let mut cur = s;
        while crate::flat::redstone::sticky(cur) {
            let p = off(pos, rp::opposite(self.direction), count as i32);
            let ps = srv.world.get(p.0, p.1, p.2);
            id = ps >> 4;
            let prev = cur;
            cur = ps;
            if is_air(id) || !crate::flat::redstone::can_stick(prev, ps) || !can_push(srv, p.0, p.1, p.2, self.direction, false, rp::opposite(self.direction)) || p == self.piston {
                break;
            }
            count += 1;
            if count + self.moving.len() > 12 {
                return false;
            }
        }
        let (dx, dy, dz) = rp::offset(self.direction);
        let mut behind = 0;
        for k in (0..count).rev() {
            let k = k as i32;
            self.moving.push((pos.0 - dx * k, pos.1 - dy * k, pos.2 - dz * k));
            behind += 1;
        }
        let mut step = 1;
        loop {
            let next = (pos.0 + dx * step, pos.1 + dy * step, pos.2 + dz * step);
            if let Some(idx) = self.moving.iter().position(|&p| p == next) {
                // alw.a(int,int) 재정렬 (슬라임용)
                self.reorder(behind, idx);
                // 이어진 슬라임이 옆으로 번질 수 있는지
                let mut l = 0;
                while l <= idx + behind && l < self.moving.len() {
                    let q = self.moving[l];
                    if crate::flat::redstone::sticky(srv.world.get(q.0, q.1, q.2)) && !self.branch(srv, q) {
                        return false;
                    }
                    l += 1;
                }
                return true;
            }
            let ns = srv.world.get(next.0, next.1, next.2);
            let nid = ns >> 4;
            if is_air(nid) {
                return true;
            }
            if !can_push(srv, next.0, next.1, next.2, self.direction, true, self.direction) || next == self.piston {
                return false;
            }
            if mobility(nid) == 1 {
                self.destroy.push(next);
                return true;
            }
            if self.moving.len() >= 12 {
                return false;
            }
            self.moving.push(next);
            behind += 1;
            step += 1;
        }
    }

    /// alw.a(int,int) — 슬라임 연결 순서 바꾸기. 정품은 두 번째 인자를 쓰지 않는다
    /// alw.a(int a, int b): subList(0,b) + subList(n-a,n) + subList(b,n-a) — 새 줄 a 개를 찾은 자리 b 앞으로
    /// (javap: 0·iload_2 / size−iload_1·size / iload_2·size−iload_1). 디컴파일은 ☃ 이름이 겹쳐 a·b 를 가릴 수 없다.
    fn reorder(&mut self, a: usize, b: usize) {
        let n = self.moving.len();
        // 정품은 b > n-a 면 subList 예외 — 정상 경로엔 없지만 죽지 않게 그냥 둔다
        if a > n || b > n - a {
            return;
        }
        let mut v = Vec::with_capacity(n);
        v.extend_from_slice(&self.moving[0..b]);
        v.extend_from_slice(&self.moving[n - a..n]);
        v.extend_from_slice(&self.moving[b..n - a]);
        self.moving = v;
    }

    /// alw.b(cj): 슬라임 블록 옆(같은 축 제외)으로 번지는 블록도 같이 민다
    fn branch(&mut self, srv: &Server, p: (i32, i32, i32)) -> bool {
        // ---- bug1165 ---- 1.16 cee.a(fx): 옆 블록과 canStickToEachOther 일 때만 (1.8 은 끈끈한 쪽이 늘 슬라임이라 같은 결과)
        let here = srv.world.get(p.0, p.1, p.2);
        for d in 0..6u8 {
            let n = off(p, d, 1);
            if d >> 1 != self.direction >> 1 && crate::flat::redstone::can_stick(srv.world.get(n.0, n.1, n.2), here) && !self.add_block_line(srv, n, d) {
                return false;
            }
        }
        true
    }
}

/// 블록 이벤트 S24 (S24PacketBlockAction: 위치, 동작 바이트, 값 바이트, 블록 varint)
fn block_event(srv: &Server, x: i32, y: i32, z: i32, event: u8, param: u8, block: u16) {
    let mut o = Out::id(0x24);
    o.pos(x, y, z).u8(event).u8(param).varint(block as i32);
    srv.broadcast(o);
}

fn sound(srv: &Server, x: i32, y: i32, z: i32, name: &str, pitch: f32) {
    let mut o = Out::id(0x29);
    o.string(name).i32((x * 8) as i32).i32((y * 8) as i32).i32((z * 8) as i32).f32(0.5).u8((pitch * 63.0) as u8);
    srv.broadcast(o);
}

/// 이웃이 바뀌었을 때 (als.a(adm,cj,alz,afh) → e checkForMove)
pub fn neighbor_changed(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    let id = s >> 4;
    if !is_piston(id) {
        return;
    }
    let facing = (s & 7) as u8;
    let extended = s & 8 != 0;
    let should = should_be_extended(srv, x, y, z, facing);
    if should && !extended {
        let mut h = Helper::new((x, y, z), facing, true);
        if h.can_move(srv) {
            add_event(srv, x, y, z, 0);
        }
    } else if !should && extended {
        // 정품 world.a(pos, state.a(b,false), 2): 이웃에 알리지 않고 클라에만
        tick::set_block_quiet(srv, x, y, z, s & !8);
        add_event(srv, x, y, z, 1);
    }
}

thread_local! {
    /// le.S (WorldServer 의 블록 이벤트 목록 두 개) — (차원, 자리, 이벤트)
    static EVENTS: std::cell::RefCell<Vec<(i32, (i32, i32, i32), u8)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// le.c(cj, afh, int, int) addBlockEvent: 같은 (자리, 블록, 이벤트, 인수)가 이미 있으면 넣지 않는다.
/// 바로 실행하지 않고 틱 끝(le.ak sendQueuedBlockEvents)에 실행한다 — 그때 전원을 다시 보므로
/// 같은 틱에 켰다 끈 0틱 펄스에는 피스톤이 움직이지 않는다.
fn add_event(srv: &Server, x: i32, y: i32, z: i32, event: u8) {
    let e = (srv.world.dim, (x, y, z), event);
    EVENTS.with(|q| {
        let mut q = q.borrow_mut();
        if !q.contains(&e) {
            q.push(e);
        }
    });
}

/// le.ak() sendQueuedBlockEvents: 목록이 빌 때까지 (실행 중 새로 들어온 것은 다음 바퀴에)
pub fn process_events(srv: &mut Server) {
    let dim = srv.world.dim;
    loop {
        let batch: Vec<_> = EVENTS.with(|q| {
            let mut q = q.borrow_mut();
            let (mine, rest): (Vec<_>, Vec<_>) = q.drain(..).partition(|e| e.0 == dim);
            *q = rest;
            mine
        });
        if batch.is_empty() {
            break;
        }
        for (_, (x, y, z), ev) in batch {
            run_event(srv, x, y, z, ev);
        }
    }
}

/// alt.a(adm,cj,alz,afh) BlockPistonExtension.onNeighborBlockChange:
/// 뒤가 피스톤이 아니면 머리 블록은 스스로 사라진다 (피스톤을 부수면 머리가 남지 않는다).
pub fn head_neighbor_changed(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    if s >> 4 != HEAD {
        return;
    }
    let facing = (s & 7) as u8;
    if facing > 5 {
        return;
    }
    let (dx, dy, dz) = rp::offset(rp::opposite(facing));
    let (bx, by, bz) = (x + dx, y + dy, z + dz);
    let st = srv.world.get(bx, by, bz);
    if !is_piston(st >> 4) {
        tick::set_block(srv, x, y, z, 0);
    } else {
        neighbor_changed(srv, bx, by, bz);
    }
}

/// alt.b(adm,cj,alz) BlockPistonExtension.breakBlock: 머리를 부수면 뒤의 확장된 피스톤도
/// 아이템으로 떨어지고 사라진다.
pub fn head_broken(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    if s >> 4 != HEAD {
        return;
    }
    let facing = (s & 7) as u8;
    if facing > 5 {
        return;
    }
    let (dx, dy, dz) = rp::offset(rp::opposite(facing));
    let (bx, by, bz) = (x + dx, y + dy, z + dz);
    let st = srv.world.get(bx, by, bz);
    if is_piston(st >> 4) && st & 8 != 0 {
        if srv.level.rule_bool("doTileDrops") {
            for it in crate::drops::drops(st, None, srv.rand()) {
                crate::entity::spawn_item(srv, bx as f64 + 0.5, by as f64 + 0.5, bz as f64 + 0.5, it, true);
            }
        }
        tick::set_block(srv, bx, by, bz, 0);
    }
}

/// als.a(adm,cj,alz,int,int) onBlockEventReceived
pub fn run_event(srv: &mut Server, x: i32, y: i32, z: i32, event: u8) {
    let s = srv.world.get(x, y, z);
    let id = s >> 4;
    if !is_piston(id) {
        return;
    }
    let facing = (s & 7) as u8;
    if facing > 5 {
        return;
    }
    let sticky = id == STICKY;
    // 정품 als.a(adm,cj,alz,int,int) 87~97줄: 서버는 이벤트를 받을 때 전원을 다시 본다.
    // 전원이 남아 있는데 수축(1)이 오면 확장 상태만 되돌리고, 전원이 없는데 확장(0)이 오면 무시.
    let should = should_be_extended(srv, x, y, z, facing);
    if should && event == 1 {
        tick::set_block_quiet(srv, x, y, z, s | 8);
        return;
    }
    if !should && event == 0 {
        return;
    }
    match event {
        0 => {
            if !do_move(srv, x, y, z, facing, true) {
                return;
            }
            // 정품 setBlockState(..., 2): 이웃에 알리지 않고 클라에만 (S23)
            tick::set_block_quiet(srv, x, y, z, s | 8);
            block_event(srv, x, y, z, 0, facing, id);
            let pitch = 0.6 + srv.randf() * 0.25;
            sound(srv, x, y, z, "tile.piston.out", pitch);
        }
        1 => {
            let (dx, dy, dz) = rp::offset(facing);
            let (hx, hy, hz) = (x + dx, y + dy, z + dz);
            // 정품 alu.h(): 앞의 움직이는 타일을 끝내 저장된 상태(보통 머리 34)로 되돌린다.
            // 이웃 알림은 본체를 36 으로 바꿀 때 일어나고, 그때 머리 블록(alt.a)이 스스로 사라진다.
            finish_moving(srv, hx, hy, hz);
            // 본체를 움직이는 블록으로 (정품 setBlockState(..., 3): 이웃 알림 포함)
            tick::set_block(srv, x, y, z, (MOVING << 4) | (facing as u16) | if sticky { 8 } else { 0 });
            put_moving_tile(srv, x, y, z, s, facing, false);
            if sticky {
                let (tx, ty, tz) = (x + dx * 2, y + dy * 2, z + dz * 2);
                let ts = srv.world.get(tx, ty, tz);
                let mut pulled = false;
                if ts >> 4 == MOVING {
                    if let Some(c) = crate::tile::get_nbt(srv, tx, ty, tz) {
                        if c.str("id") == "Piston" && c.int("facing") as u8 == facing && c.boolean("extending") {
                            finish_moving(srv, tx, ty, tz);
                            pulled = true;
                        }
                    }
                }
                if !pulled {
                    let tid = ts >> 4;
                    let target_ok = !is_air(tid)
                        && can_push(srv, tx, ty, tz, rp::opposite(facing), false, facing)
                        && (mobility(tid) == 0 || is_piston(tid));
                    if target_ok {
                        do_move(srv, x, y, z, facing, false);
                    }
                }
            } else {
                tick::set_block(srv, hx, hy, hz, 0);
            }
            block_event(srv, x, y, z, 1, (s & 15) as u8, id);
            let pitch = 0.6 + srv.randf() * 0.15;
            sound(srv, x, y, z, "tile.piston.in", pitch);
        }
        _ => {}
    }
}

/// alu.h() clearPistonTileEntity: 진행도를 1 로 하고 타일을 지운 뒤 36 이면 저장한 상태로.
/// 정품은 setBlockState(..., 3) 로 이웃에 알리지만, 여기서는 즉시 호출되는 서버라 재귀를 피해
/// 조용히 바꾼다. 이웃 알림은 바로 뒤의 본체 36 변경이 대신한다 (최종 상태는 같다).
fn finish_moving(srv: &mut Server, x: i32, y: i32, z: i32) {
    let Some(c) = crate::tile::get_nbt(srv, x, y, z) else { return };
    if c.str("id") != "Piston" {
        return;
    }
    crate::tile::remove(srv, x, y, z);
    if srv.world.get(x, y, z) >> 4 == MOVING {
        let id = block_id_from_name(&c.str("blockId")).unwrap_or(0);
        let data = (c.int("blockData") as u16) & 15;
        tick::set_block_quiet(srv, x, y, z, (id << 4) | data);
    }
}

/// als.a(adm,cj,cq,boolean) doMove
fn do_move(srv: &mut Server, x: i32, y: i32, z: i32, facing: u8, extending: bool) -> bool {
    let (dx, dy, dz) = rp::offset(facing);
    if !extending {
        tick::set_block_quiet(srv, x + dx, y + dy, z + dz, 0);
    }
    let mut h = Helper::new((x, y, z), facing, extending);
    if !h.can_move(srv) {
        return false;
    }
    let moving = h.moving.clone();
    let destroy = h.destroy.clone();
    let dir = if extending { facing } else { rp::opposite(facing) };
    let (mdx, mdy, mdz) = rp::offset(dir);
    // 부서지는 블록: 아이템으로 떨어뜨리고 공기로 (als.doMove)
    for &(bx, by, bz) in destroy.iter().rev() {
        let st = srv.world.get(bx, by, bz);
        if srv.level.rule_bool("doTileDrops") {
            for it in crate::drops::drops(st, None, srv.rand()) {
                crate::entity::spawn_item(srv, bx as f64 + 0.5, by as f64 + 0.5, bz as f64 + 0.5, it, true);
            }
        }
        // ---- fix12s-core ---- 1.12 셜커 상자(부서짐): atr.a(…, float, int) dropBlockAsItem 은 비었고, 공기로 바뀔 때
        // atr.b breakBlock 이 내용물을 담은 셜커 상자 하나를 떨군다 (tick/mine.rs 와 같은 길, 창작 아님)
        if crate::v1122::blocks::is_shulker(st >> 4) {
            crate::container::tiles::ensure(srv, (bx, by, bz));
            if let Some(t) = crate::container::tiles::with(|t| t.map.remove(&(bx, by, bz))) {
                if let Some(it) = crate::v1122::blocks::shulker_item(st >> 4, &t.items, t.name.as_deref(), false).filter(|_| srv.level.rule_bool("doTileDrops")) {
                    crate::entity::spawn_item(srv, bx as f64 + 0.5, by as f64 + 0.5, bz as f64 + 0.5, it, true);
                }
            }
            crate::container::on_break(srv, bx, by, bz);
        }
        crate::tile::remove(srv, bx, by, bz);
        tick::set_block_quiet(srv, bx, by, bz, 0);
    }
    // 밀리는 블록: 새 자리에 움직이는 블록(36) + 타일
    for &(bx, by, bz) in moving.iter().rev() {
        let st = srv.world.get(bx, by, bz);
        crate::tile::remove(srv, bx, by, bz);
        tick::set_block_quiet(srv, bx, by, bz, 0);
        let (nx, ny, nz) = (bx + mdx, by + mdy, bz + mdz);
        tick::set_block_quiet(srv, nx, ny, nz, (MOVING << 4) | (facing as u16));
        put_moving_tile(srv, nx, ny, nz, st, facing, extending);
    }
    if extending {
        // 머리 (als.doMove 의 pos+facing)
        let (hx, hy, hz) = (x + dx, y + dy, z + dz);
        let sticky = srv.world.get(x, y, z) >> 4 == STICKY;
        let head = (HEAD << 4) | (facing as u16) | if sticky { 8 } else { 0 };
        tick::set_block_quiet(srv, hx, hy, hz, (MOVING << 4) | (facing as u16) | if sticky { 8 } else { 0 });
        put_moving_tile(srv, hx, hy, hz, head, facing, true);
    }
    // 정품 notifyNeighborsOfStateChange: 옮긴 자리·지운 자리 둘레에 알림
    for &(bx, by, bz) in destroy.iter().chain(moving.iter()) {
        tick::notify_block(srv, bx, by, bz);
        crate::redstone::update_around(srv, bx, by, bz);
    }
    if extending {
        tick::notify_block(srv, x + dx, y + dy, z + dz);
        tick::notify_block(srv, x, y, z);
    }
    true
}

fn put_moving_tile(srv: &mut Server, x: i32, y: i32, z: i32, state: u16, facing: u8, extending: bool) {
    let id = state >> 4;
    let name = crate::block::row(id).name;
    let mut c = Compound::new();
    c.set("id", Tag::Str("Piston".into()));
    c.set("x", Tag::Int(x));
    c.set("y", Tag::Int(y));
    c.set("z", Tag::Int(z));
    c.set("blockId", Tag::Str(format!("minecraft:{name}")));
    c.set("blockData", Tag::Int((state & 15) as i32));
    c.set("facing", Tag::Int(facing as i32));
    c.set("progress", Tag::Float(0.0));
    c.set("extending", Tag::Byte(extending as i8));
    crate::tile::put_nbt(srv, x, y, z, c.clone());
    // 정품 PlayerInstance.b(): 블록 변경(S23) 뒤에 S35. 타일 진행도 갱신은 보내지 않는다
    crate::tile::send_update_later(srv, x, y, z);
    tick::schedule(srv, x, y, z, MOVING, 1);
}

/// 움직이는 블록 예약 틱 (alu.c update)
pub fn moving_tick(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    if s >> 4 != MOVING {
        return;
    }
    let Some(mut c) = crate::tile::get_nbt(srv, x, y, z) else {
        tick::set_block(srv, x, y, z, 0);
        return;
    };
    if c.str("id") != "Piston" {
        return;
    }
    let progress = c.float("progress");
    if progress >= 1.0 {
        // alu.c() 끝: 엔티티를 마저 밀고(1.0, 0.25) 저장한 블록으로 되돌린다
        push_entities(srv, x, y, z, &c, 1.0, 0.25);
        let id = block_id_from_name(&c.str("blockId")).unwrap_or(0);
        let data = c.int("blockData") as u16;
        crate::tile::remove(srv, x, y, z);
        tick::set_block(srv, x, y, z, (id << 4) | (data & 15));
    } else {
        let p = (progress + 0.5).min(1.0);
        // alu.c(): 확장 중일 때만 a(i, i - j + 0.0625)
        if c.boolean("extending") {
            push_entities(srv, x, y, z, &c, p as f32, (p - progress + 0.0625) as f32);
        }
        c.set("progress", Tag::Float(p as f32));
        crate::tile::put_nbt(srv, x, y, z, c);
        tick::schedule(srv, x, y, z, MOVING, 1);
    }
}

fn block_id_from_name(name: &str) -> Option<u16> {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    crate::block::block_by_name(n)
}

// ───────── 움직이는 블록에 밀리는 엔티티 (alu.a(float,float) updatePushedObjects) ─────────

/// data/bounds189.json: 상태(raw)별 getSelectedBoundingBox = 블록 bounds.
/// 없는 상태는 꽉 찬 정육면체. (getCollisionBoundingBox 도 같은 bounds 를 쓴다)
fn bounds_table() -> &'static std::collections::HashMap<String, [f64; 6]> {
    static T: std::sync::OnceLock<std::collections::HashMap<String, [f64; 6]>> = std::sync::OnceLock::new();
    T.get_or_init(|| serde_json::from_str(include_str!("../../../data/bounds189.json")).expect("bounds189.json"))
}

/// 블록 상태의 충돌 상자 (블록 좌표 기준). 없으면 None (공기·꽃·횃불 …)
fn collision_box(state: u16, x: i32, y: i32, z: i32) -> Option<crate::mob::phys::Aabb> {
    let t = crate::mob::blocks::table();
    let i = t.raw_state[state as usize];
    if i == u32::MAX {
        return None;
    }
    if t.states[i as usize].boxes.is_empty() {
        return None;
    }
    let b = bounds_table().get(&state.to_string()).copied().unwrap_or([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    let (fx, fy, fz) = (x as f64, y as f64, z as f64);
    Some(crate::mob::phys::Aabb::new(fx + b[0], fy + b[1], fz + b[2], fx + b[3], fy + b[4], fz + b[5]))
}

/// alv.a(adm,cj,alz,float,cq) getCollisionBoundingBox: 저장한 블록의 충돌 상자를
/// 진행도만큼 앞/뒤로 민 상자 (정품 alv.java 144~179줄 그대로).
fn moving_box(state: u16, x: i32, y: i32, z: i32, progress: f32, facing: u8) -> Option<crate::mob::phys::Aabb> {
    if state >> 4 == MOVING {
        return None;
    }
    let bb = collision_box(state, x, y, z)?;
    let (fx, fy, fz) = rp::offset(facing);
    let p = progress as f64;
    let (mut x0, mut y0, mut z0) = (bb.min.x, bb.min.y, bb.min.z);
    let (mut x1, mut y1, mut z1) = (bb.max.x, bb.max.y, bb.max.z);
    if fx < 0 {
        x0 -= fx as f64 * p;
    } else {
        x1 -= fx as f64 * p;
    }
    if fy < 0 {
        y0 -= fy as f64 * p;
    } else {
        y1 -= fy as f64 * p;
    }
    if fz < 0 {
        z0 -= fz as f64 * p;
    } else {
        z1 -= fz as f64 * p;
    }
    Some(crate::mob::phys::Aabb::new(x0, y0, z0, x1, y1, z1))
}

/// alu.a(float progress, float delta) updatePushedObjects:
/// 움직이는 블록의 충돌 상자에 걸린 엔티티를 delta 만큼 민다. 슬라임+확장은 속도를 준다.
fn push_entities(srv: &mut Server, x: i32, y: i32, z: i32, c: &Compound, progress: f32, delta: f32) {
    let id = block_id_from_name(&c.str("blockId")).unwrap_or(0);
    let state = (id << 4) | ((c.int("blockData") as u16) & 15);
    let facing = (c.int("facing") as u8) & 7;
    if facing > 5 {
        return;
    }
    let extending = c.boolean("extending");
    let (mut pr, mut dl) = (progress, delta);
    if extending {
        pr = 1.0 - pr;
    } else {
        dl -= 1.0;
    }
    let Some(bb) = moving_box(state, x, y, z, pr, facing) else { return };
    let (fx, fy, fz) = rp::offset(facing);
    let slime = id == 165;
    // 플레이어: 서버가 밀고 S08 로 알린다 (정품은 클라도 같은 타일로 밀지만 이 클라는 아직 안 한다)
    let mut send: Vec<(usize, f64, f64, f64, f32, f32)> = Vec::new();
    let mut s12: Vec<(usize, f64, f64, f64)> = Vec::new();
    for i in 0..srv.players.len() {
        let p = &srv.players[i];
        if p.dead || p.mode == 3 {
            continue;
        }
        let pbb = p.bb();
        if !bb.intersects(&pbb) {
            continue;
        }
        if slime && extending {
            let mut v = p.vel;
            if fx != 0 {
                v.x = fx as f64;
            }
            if fy != 0 {
                v.y = fy as f64;
            }
            if fz != 0 {
                v.z = fz as f64;
            }
            s12.push((i, v.x, v.y, v.z));
        } else {
            let mut body = crate::mob::phys::Body::new(p.x, p.y, p.z, 0.6, 1.8);
            body.vel = p.vel;
            body.move_entity(&srv.world, fx as f64 * dl as f64, fy as f64 * dl as f64, fz as f64 * dl as f64);
            send.push((i, body.pos.x, body.pos.y, body.pos.z, p.yaw, p.pitch));
        }
    }
    for (i, x, y, z, yaw, pitch) in send {
        srv.teleport(i, Some((x, y, z, yaw, pitch)));
    }
    for (i, vx, vy, vz) in s12 {
        srv.players[i].vel = crate::mob::phys::DVec3::new(vx, vy, vz);
        let c = |x: f64| (x.clamp(-3.9, 3.9) * 8000.0) as i16;
        let mut o = Out::id(0x12);
        o.varint(srv.players[i].eid).i16(c(vx)).i16(c(vy)).i16(c(vz));
        srv.players[i].conn.send(o);
    }
    // 몹
    for m in srv.mobs.list.iter_mut() {
        if m.health <= 0.0 || !bb.intersects(&m.b.bb) {
            continue;
        }
        if slime && extending {
            if fx != 0 {
                m.b.vel.x = fx as f64;
            }
            if fy != 0 {
                m.b.vel.y = fy as f64;
            }
            if fz != 0 {
                m.b.vel.z = fz as f64;
            }
        } else {
            m.b.move_entity(&srv.world, fx as f64 * dl as f64, fy as f64 * dl as f64, fz as f64 * dl as f64);
        }
    }
    // 아이템·낙하 블록(entity.rs)은 아직 안 민다 — 미확인
}

/// 움직이는 블록이 부서지면 타일도 지운다 (alv.b)
pub fn moving_removed(srv: &mut Server, x: i32, y: i32, z: i32) {
    crate::tile::remove(srv, x, y, z);
}

