//! 레드스톤 기본 (정품 ake BlockRedstoneWire 의 세기 감쇠, aju BlockRedstoneTorch 의 뒤집기, ajr 램프, 문·다락문·울타리문 열림).
//! 전력 계산은 `redstone_power` (adm.c/y/z), 반복기·비교기는 `redstone_diode`, 피스톤은 `piston`,
//! 디스펜서·드로퍼는 `dispenser`, 압력판·철사·일광은 `redstone_sensor`, 음 블록은 `noteblock`, TNT 는 `tnt`.
//! 정품과 다른 점: 가루 연결 규칙은 「옆 가루 + 한 칸 위/아래 계단」만 보고, 갱신 순서는 BFS 한 번 (정품은 이웃 알림 순서).

use crate::block;
use crate::redstone_power as rp;
use crate::server::Server;
use crate::tick;
use std::collections::{HashSet, VecDeque};

/// cq 숫자 순서 (0 아래 1 위 2 북 3 남 4 서 5 동) — opposite(k) 를 방향으로 쓸 수 있게
const D6: [(i32, i32, i32); 6] = [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)];
const H4: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

fn is_wire(s: u16) -> bool {
    s >> 4 == 55
}

/// 레버/버튼이 붙은 칸 (그 칸은 강하게 켜진다)
fn attached_to(s: u16, x: i32, y: i32, z: i32) -> Option<(i32, i32, i32)> {
    let (dx, dy, dz) = crate::place::support(s)?;
    Some((x + dx, y + dy, z + dz))
}


/// 가루 이웃 (옆, 옆 위 계단(위가 막히지 않았으면), 옆 아래 계단)
fn wire_links(srv: &Server, x: i32, y: i32, z: i32) -> Vec<(i32, i32, i32)> {
    let mut v = Vec::new();
    let above_open = !block::row(srv.world.get(x, y + 1, z) >> 4).opaque_cube;
    for (dx, dz) in H4 {
        let (nx, nz) = (x + dx, z + dz);
        if is_wire(srv.world.get(nx, y, nz)) {
            v.push((nx, y, nz));
        }
        if above_open && is_wire(srv.world.get(nx, y + 1, nz)) {
            v.push((nx, y + 1, nz));
        }
        if !block::row(srv.world.get(nx, y, nz) >> 4).opaque_cube && is_wire(srv.world.get(nx, y - 1, nz)) {
            v.push((nx, y - 1, nz));
        }
    }
    v
}

/// 소비 블록이 켜졌나 (adm.z isBlockPowered: 이웃 여섯이 이 칸으로 내는 전력)
fn consumer_powered(srv: &Server, x: i32, y: i32, z: i32, skip: Option<(i32, i32, i32)>) -> bool {
    rp::is_block_powered_except(srv, x, y, z, skip)
}

/// (x,y,z) 둘레의 원천이 바뀜 → 이어진 가루 세기 다시, 근처 소비 블록 갱신
pub fn update_around(srv: &mut Server, x: i32, y: i32, z: i32) {
    update_depth(srv, x, y, z, 0);
}

fn update_depth(srv: &mut Server, x: i32, y: i32, z: i32, depth: u32) {
    if depth > 8 {
        return;
    }
    // 시작점: 이 칸, 이웃, 붙은 칸의 이웃
    let mut starts = vec![(x, y, z)];
    for (dx, dy, dz) in D6 {
        starts.push((x + dx, y + dy, z + dz));
        for (ex, ey, ez) in D6 {
            starts.push((x + dx + ex, y + dy + ey, z + dz + ez));
        }
    }
    let mut comp: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut q: VecDeque<_> = starts.iter().copied().filter(|&(a, b, c)| is_wire(srv.world.get(a, b, c))).collect();
    while let Some(p) = q.pop_front() {
        if comp.len() > 4096 || !comp.insert(p) {
            continue;
        }
        for n in wire_links(srv, p.0, p.1, p.2) {
            if !comp.contains(&n) {
                q.push_back(n);
            }
        }
    }
    // 세기: 원천/강한 블록 이웃 = 15, 가루 따라 1 씩 감소 (ake.a(adm, cj, cj, alz) calculateCurrentChanges)
    let mut level: std::collections::HashMap<(i32, i32, i32), u16> = comp.iter().map(|&p| (p, 0)).collect();
    let mut q: VecDeque<(i32, i32, i32)> = VecDeque::new();
    for &p in &comp {
        let mut fed = 0;
        for (k, (dx, dy, dz)) in D6.iter().enumerate() {
            let n = (p.0 + dx, p.1 + dy, p.2 + dz);
            let s = srv.world.get(n.0, n.1, n.2);
            // 가루끼리는 BFS 감쇠가 맡는다. 비교기는 자기 출력 세기(1..15)를 그대로 민다.
            if !is_wire(s) {
                // 정품 ajb: Q=false 로 adm.A(pos) — 가루가 켠 블록을 거쳐 가루 자신이 다시 켜지지 않게
                fed = fed.max(rp::with_wire_calc(|| rp::redstone_power(srv, n.0, n.1, n.2, rp::opposite(k as u8))));
            }
        }
        if fed > 0 {
            level.insert(p, fed as u16);
            q.push_back(p);
        }
    }
    while let Some(p) = q.pop_front() {
        let l = level[&p];
        if l <= 1 {
            continue;
        }
        for n in wire_links(srv, p.0, p.1, p.2) {
            if let Some(&nl) = level.get(&n) {
                if nl < l - 1 {
                    level.insert(n, l - 1);
                    q.push_back(n);
                }
            }
        }
    }
    let mut touched: HashSet<(i32, i32, i32)> = HashSet::new();
    for (&p, &l) in &level {
        let s = srv.world.get(p.0, p.1, p.2);
        if s & 15 != l {
            srv.world.set(p.0, p.1, p.2, (55 << 4) | l);
        }
        for (dx, dy, dz) in D6 {
            touched.insert((p.0 + dx, p.1 + dy, p.2 + dz));
        }
    }
    for s in starts {
        touched.insert(s);
    }
    for p in touched {
        update_consumer(srv, p.0, p.1, p.2, depth);
    }
}

/// afw BlockCommandBlock.onNeighborBlockChange: 신호가 올라가면 깃발(bit 0)을 flag 4 로 세우고 1틱 뒤 실행, 내려가면 깃발만 내림.
/// ---- onecmd ---- tick::neighbor_changed(adm.c 의 서·동·아래·위·북·남 순서)에서도 부른다 — 예전엔 update_around 의
/// HashSet 순서로만 불려 같은 틱 예약 순서가 정품과 달랐다 (tools/onecmd d fill 시계)
pub fn command_block_neighbor(srv: &mut Server, x: i32, y: i32, z: i32) {
    // ---- isrv12b ---- 1.12.2 apo.a neighborChanged (타일 powered, 반복·연쇄)
    if crate::v1122::blocks::on() {
        let p = consumer_powered(srv, x, y, z, None);
        return crate::commandblock::neighbor12(srv, x, y, z, p);
    }
    let s = srv.world.get(x, y, z);
    if s >> 4 != 137 {
        return;
    }
    let powered = consumer_powered(srv, x, y, z, None);
    let triggered = s & 1 != 0;
    if powered && !triggered {
        srv.world.set(x, y, z, s | 1);
        tick::schedule(srv, x, y, z, 137, 1);
    } else if !powered && triggered {
        srv.world.set(x, y, z, s & !1);
    }
}

fn update_consumer(srv: &mut Server, x: i32, y: i32, z: i32, depth: u32) {
    let s = srv.world.get(x, y, z);
    let id = s >> 4;
    match id {
        // ajr.a(adm,cj,alz,afh) onNeighborBlockChange: 켜진 램프가 전원을 잃으면 4틱 뒤 끔, 꺼진 램프는 바로 켬
        123 | 124 => {
            let on = consumer_powered(srv, x, y, z, None);
            if id == 124 && !on {
                tick::schedule(srv, x, y, z, 124, 4);
            } else if id == 123 && on {
                srv.world.set(x, y, z, 124 << 4);
            }
        }
        64 | 71 | 193..=197 => {
            let (lx, ly, lz) = if s & 8 != 0 { (x, y - 1, z) } else { (x, y, z) };
            let lower = srv.world.get(lx, ly, lz);
            if lower >> 4 != id {
                return;
            }
            let on = consumer_powered(srv, lx, ly, lz, None) || consumer_powered(srv, lx, ly + 1, lz, None);
            if on != (lower & 4 != 0) {
                srv.world.set(lx, ly, lz, if on { lower | 4 } else { lower & !4 });
                let mut fx = crate::proto::Out::id(0x28);
                fx.i32(crate::v1122::wire::door_fx_id(id, on, crate::v1122::combat::on(srv)))
                    .pos(lx, ly, lz)
                    .i32(0)
                    .bool(false);
                srv.broadcast(fx);
            }
        }
        96 | 167 | 107 | 183..=187 => {
            let on = consumer_powered(srv, x, y, z, None);
            if on != (s & 4 != 0) {
                srv.world.set(x, y, z, if on { s | 4 } else { s & !4 });
                let mut fx = crate::proto::Out::id(0x28);
                fx.i32(crate::v1122::wire::door_fx_id(id, on, crate::v1122::combat::on(srv)))
                    .pos(x, y, z)
                    .i32(0)
                    .bool(false);
                srv.broadcast(fx);
            }
        }
        75 | 76 => {
            // ajd.a(adm,cj,alz,afh) onNeighborBlockChange: N == shouldBeOff 이면 tickRate 2 예약
            let Some(powered) = torch_powered(srv, x, y, z, s) else { return };
            if powered == (id == 76) {
                tick::schedule(srv, x, y, z, id, 2);
            }
        }
        137 | 210 | 211 => command_block_neighbor(srv, x, y, z),
        // 반복기·비교기: 이웃 변화 → 예약 틱 (agd.g / afx.g)
        93 | 94 => crate::redstone_diode::repeater_update(srv, x, y, z),
        149 | 150 => crate::redstone_diode::comparator_update(srv, x, y, z),
        // 피스톤: 준연결 포함 전원 확인 (als.e)
        29 | 33 => crate::piston::neighbor_changed(srv, x, y, z),
        // 피스톤 머리 (alt.a)
        34 => crate::piston::head_neighbor_changed(srv, x, y, z),
        // 디스펜서·드로퍼: 신호 상승 → 4틱 뒤 (agg.a)
        23 | 158 => crate::dispenser::neighbor_changed(srv, x, y, z),
        // 압력판·철사·일광
        70 | 72 | 147 | 148 | 131 | 132 | 151 | 178 => crate::redstone_sensor::neighbor_changed(srv, x, y, z),
        // 음 블록
        25 => crate::noteblock::neighbor_changed(srv, x, y, z),
        // TNT 점화
        46 => {
            if consumer_powered(srv, x, y, z, None) {
                crate::tnt::ignite(srv, x, y, z);
            }
        }
        // 호퍼 잠금 (ahn.e): enabled = !isBlockPowered
        154 => {
            let enabled = !consumer_powered(srv, x, y, z, None);
            if (s & 8 == 0) != enabled {
                srv.world.set(x, y, z, (154 << 4) | (s & 7) | if enabled { 0 } else { 8 });
            }
        }
        // ---- mods v5 3단계 ---- 가루·원천이 바뀐 둘레의 v5 블록 onNeighborBlockChange (정품은 가루의 이웃 알림)
        n if n >= crate::v5::block::BLOCK_FIRST => {
            crate::v5::logic::fire(srv, crate::v5::block::hook::NEIGHBOR, x, y, z, s, 0, 0);
        }
        _ => {}
    }
    let _ = depth;
}

/// 예약 틱: 버튼 떼기, 횃불 뒤집기
pub fn scheduled(srv: &mut Server, x: i32, y: i32, z: i32, id: u16) {
    let s = srv.world.get(x, y, z);
    if s >> 4 != id {
        return;
    }
    match id {
        // ajr.b(adm,cj,alz,Random) updateTick: 켜진 램프가 여전히 전원이 없으면 끈다 (flag 2)
        124 => {
            if !consumer_powered(srv, x, y, z, None) {
                srv.world.set(x, y, z, 123 << 4);
            }
        }
        77 | 143 => {
            if s & 8 != 0 {
                srv.world.set(x, y, z, s & !8);
                update_depth(srv, x, y, z, 0);
            }
        }
        // ajd.b(adm,cj,alz,Random) updateTick — 번아웃 목록(60틱 안 8번) 포함
        75 | 76 => {
            let Some(powered) = torch_powered(srv, x, y, z, s) else { return };
            let now = srv.world.time as u64;
            let dim = srv.world.dim;
            BURNOUT.with(|b| {
                if let Some(l) = b.borrow_mut().get_mut(&dim) {
                    while !l.is_empty() && now.wrapping_sub(l[0].1) > 60 {
                        l.remove(0);
                    }
                }
            });
            if id == 76 {
                if powered {
                    srv.world.set(x, y, z, (75 << 4) | (s & 15));
                    update_depth(srv, x, y, z, 1);
                    if burnout_check(dim, (x, y, z), now, true) {
                        let pitch = crate::enchant::with_rng(|r| 2.6 + (r.next_float() - r.next_float()) * 0.8);
                        crate::mob::sound(srv, "random.fizz", x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, 0.5, pitch);
                        // 연기 5개는 World.spawnParticle(adm.a(cy,…)) 이라 서버에선 아무에게도 안 간다
                        tick::schedule(srv, x, y, z, 75, 160);
                    }
                }
            } else if !powered && !burnout_check(dim, (x, y, z), now, false) {
                srv.world.set(x, y, z, (76 << 4) | (s & 15));
                update_depth(srv, x, y, z, 1);
            }
        }
        _ => {}
    }
}

thread_local! {
    /// ajd.b (static Map<World, List<Toggle>>) — 차원마다 (자리, 켠→끈 시각)
    static BURNOUT: std::cell::RefCell<std::collections::HashMap<i32, Vec<((i32, i32, i32), u64)>>> = Default::default();
}

/// ajd.a(adm, cj, boolean) isBurnedOut: add 면 지금 시각을 넣고, 같은 자리가 8번 이상이면 true
fn burnout_check(dim: i32, p: (i32, i32, i32), now: u64, add: bool) -> bool {
    BURNOUT.with(|b| {
        let mut b = b.borrow_mut();
        let l = b.entry(dim).or_default();
        if add {
            l.push((p, now));
        }
        l.iter().filter(|e| e.0 == p).count() >= 8
    })
}

/// ajd.g(adm,cj,alz) shouldBeOff: world.isSidePowered(붙은 칸, 횃불→붙은 칸 방향)
fn torch_powered(srv: &Server, x: i32, y: i32, z: i32, s: u16) -> Option<bool> {
    let att = attached_to(s, x, y, z)?;
    let d = rp::dir_of((att.0 - x, att.1 - y, att.2 - z))?;
    // isrv side = 내는 블록→받는 블록 방향
    Some(rp::is_side_powered(srv, att.0, att.1, att.2, rp::opposite(d)))
}
