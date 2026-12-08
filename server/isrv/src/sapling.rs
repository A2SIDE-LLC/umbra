//! 묘목 6 (정품 ajj BlockSapling): 무작위 틱(b) → 단계(stage, meta bit 8) → 나무 자람(e generateTree).
//! 나무 모양은 장식과 같은 isrv-worldgen 나무 생성기를 쓴다 (aoh 하위 apv/aoi/aoj/aps/apf/ape/app/apn).
//! 세계 난수: 정품은 묘목이 세계 Random 을 그대로 넘긴다 → isrv 는 세계 난수(몹 JRand)의 48비트 상태를
//! worldgen JavaRandom 으로 옮겨 돌리고 다시 되돌린다 (같은 수열).
//!
//! notify: 정품 묘목 나무는 `new apv(true)` 처럼 doBlockNotify=true(flag 3, 이웃 알림) — 거대 가문비만 `apf(false, …)` 로 flag 2.

use crate::server::Server;
use crate::tick;
use isrv_worldgen::feature::tree::{self, Tree};
use isrv_worldgen::rand::JavaRandom;

const SAPLING: u16 = 6;

/// isrv 세계를 나무 생성기에 보여 주는 다리
struct Access<'a> {
    srv: &'a mut Server,
    notify: bool,
}

impl isrv_worldgen::WorldAccess for Access<'_> {
    fn get_block(&mut self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        self.srv.world.get(x, y, z)
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u16) {
        if !(0..256).contains(&y) {
            return;
        }
        if self.notify {
            tick::set_block(self.srv, x, y, z, state);
        } else {
            tick::set_block_quiet(self.srv, x, y, z, state);
        }
    }
    fn height(&mut self, x: i32, z: i32) -> i32 {
        match self.srv.world.chunks.get(&(x >> 4, z >> 4)) {
            Some(c) => c.height[(((z & 15) << 4) | (x & 15)) as usize],
            None => 0,
        }
    }
    fn biome(&mut self, x: i32, z: i32) -> u8 {
        self.srv.world.chunks.get(&(x >> 4, z >> 4)).map(|c| c.biome(x & 15, z & 15)).unwrap_or(1)
    }
    fn area_loaded(&mut self, x0: i32, z0: i32, x1: i32, z1: i32) -> bool {
        for cx in (x0 >> 4)..=(x1 >> 4) {
            for cz in (z0 >> 4)..=(z1 >> 4) {
                if !self.srv.world.is_loaded(cx, cz) {
                    return false;
                }
            }
        }
        true
    }
    fn nether(&self) -> bool {
        self.srv.world.dim == -1
    }
}

/// 다른 모듈(뼛가루 큰 버섯)이 생성기에 세계를 넘길 때
pub(crate) fn access(srv: &mut Server, notify: bool) -> impl isrv_worldgen::WorldAccess + '_ {
    Access { srv, notify }
}

/// ajj.b updateTick (무작위 틱)
pub fn random_tick(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    // afm.b → e checkAndDropBlock
    if !crate::randtick::check_and_drop(srv, x, y, z, state) {
        // 정품 ajj.b 는 super.b 뒤에도 계속 간다 (지워진 자리에서 빛·난수를 본다)
    }
    if crate::randtick::light_neighbors(srv, x, y + 1, z) >= 9 && srv.mobs.rng().next_int_n(7) == 0 {
        grow(srv, x, y, z, state);
    }
}

/// ajj.d grow: 단계 0 이면 1 로 (flag 4), 아니면 나무
pub fn grow(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    if state & 8 == 0 {
        tick::set_block_quiet(srv, x, y, z, state | 8);
    } else {
        generate_tree(srv, x, y, z, state);
    }
}

/// ajj.a(adm, cj, aio.a): 그 칸이 같은 종류 묘목
fn is_type(srv: &Server, x: i32, y: i32, z: i32, kind: u16) -> bool {
    let s = srv.world.get(x, y, z);
    s >> 4 == SAPLING && s & 7 == kind
}

fn square(srv: &Server, x: i32, y: i32, z: i32, dx: i32, dz: i32, kind: u16) -> bool {
    is_type(srv, x + dx, y, z + dz, kind) && is_type(srv, x + dx + 1, y, z + dz, kind) && is_type(srv, x + dx, y, z + dz + 1, kind) && is_type(srv, x + dx + 1, y, z + dz + 1, kind)
}

/// 2×2 를 찾는다 (dx, dz = 0, -1 순서 — ajj.e label 반복)
fn find_square(srv: &Server, x: i32, y: i32, z: i32, kind: u16) -> Option<(i32, i32)> {
    for dx in [0, -1] {
        for dz in [0, -1] {
            if square(srv, x, y, z, dx, dz, kind) {
                return Some((dx, dz));
            }
        }
    }
    None
}

/// ajj.e generateTree
pub fn generate_tree(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    let mut r = JavaRandom::from_raw_state(srv.mobs.rng().raw_state());
    // 첫 줄: rand(10)==0 ? 큰 참나무 aoi(true) : 참나무 apv(true)
    let mut t = if r.next_int_n(10) == 0 { Tree::BigOak } else { Tree::Oak };
    let mut notify = true;
    let mut big = None;
    let kind = state & 7;
    match kind {
        1 => match find_square(srv, x, y, z, 1) {
            Some(d) => {
                t = Tree::MegaPine(r.next_bool());
                notify = false;
                big = Some(d);
            }
            None => t = Tree::Spruce,
        },
        2 => t = Tree::Birch,
        3 => match find_square(srv, x, y, z, 3) {
            Some(d) => {
                t = Tree::MegaJungle;
                big = Some(d);
            }
            None => t = Tree::JungleSapling(4 + r.next_int_n(7)),
        },
        4 => t = Tree::Acacia,
        5 => match find_square(srv, x, y, z, 5) {
            Some(d) => {
                t = Tree::Roofed;
                big = Some(d);
            }
            None => {
                srv.mobs.rng().set_raw_state(r.raw_state());
                return;
            }
        },
        _ => {}
    }
    let (dx, dz) = big.unwrap_or((0, 0));
    let spots: Vec<(i32, i32)> = if big.is_some() { vec![(dx, dz), (dx + 1, dz), (dx, dz + 1), (dx + 1, dz + 1)] } else { vec![(0, 0)] };
    // 묘목 자리를 공기로 (flag 4)
    for &(sx, sz) in &spots {
        tick::set_block_quiet(srv, x + sx, y, z + sz, 0);
    }
    let mut big_h = 0;
    let ok = {
        let mut a = Access { srv, notify };
        tree::generate(t, &mut a, &mut r, x + dx, y, z + dz, &mut big_h)
    };
    if !ok {
        // 실패하면 묘목을 되돌린다 (flag 4, 옛 상태 그대로)
        for &(sx, sz) in &spots {
            tick::set_block_quiet(srv, x + sx, y, z + sz, state);
        }
    }
    srv.mobs.rng().set_raw_state(r.raw_state());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oak_sapling_grows_into_tree_on_second_stage() {
        let mut s = crate::randtick::tests::overworld("sapling");
        // 평지(classic) 위 y=4 가 풀 위 첫 칸
        let (x, y, z) = (2, 4, 2);
        assert_eq!(s.world.get(x, y - 1, z) >> 4, 2, "평지 바닥은 잔디");
        crate::tick::set_block(&mut s, x, y, z, SAPLING << 4);
        grow(&mut s, x, y, z, SAPLING << 4);
        assert_eq!(s.world.get(x, y, z), (SAPLING << 4) | 8, "첫 grow = 단계 1");
        // 둘째 grow — 참나무(또는 큰 참나무): 묘목 자리에 통나무
        let st = s.world.get(x, y, z);
        grow(&mut s, x, y, z, st);
        assert_eq!(s.world.get(x, y, z) >> 4, 17, "통나무가 됨");
        let leaves = (-3..=3).flat_map(|dx| (0..12).flat_map(move |dy| (-3..=3).map(move |dz| (dx, dy, dz)))).filter(|&(dx, dy, dz)| s.world.get(x + dx, y + dy, z + dz) >> 4 == 18).count();
        assert!(leaves > 10, "잎 {leaves}");
    }

    #[test]
    fn dark_oak_needs_two_by_two() {
        let mut s = crate::randtick::tests::overworld("sapling-dark");
        let (x, y, z) = (2, 4, 2);
        crate::tick::set_block(&mut s, x, y, z, (SAPLING << 4) | 5 | 8);
        generate_tree(&mut s, x, y, z, (SAPLING << 4) | 5 | 8);
        assert_eq!(s.world.get(x, y, z), (SAPLING << 4) | 5 | 8, "혼자인 짙은 참나무 묘목은 안 자람");
    }
}
