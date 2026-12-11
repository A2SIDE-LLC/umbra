//! 1.16.5 해저 신전 (`minecraft:monument`) — 정품 ckh OceanMonumentFeature / OceanMonumentPieces.
//!
//! 조각 배치·방 연결·엘더 가디언 3마리 자리는 1.8~1.16.5 동일하므로 `crate::structure::monument::Monument` 를
//! 1.16 블록 상태 어댑터(`WorldAccess`)로 연결하고, 기록된 엘더 자리를 `Region::add_elder` 로 넘긴다.

use crate::blocks::st;
use crate::structure::monument::Monument;
use crate::structure::{Facing, BB};
use crate::WorldAccess;

use super::piece::{Bb, Piece, StartRec};
use super::states::{self, S};
use super::terrain::Hm;
use super::{Ctx, R};

/// `v116::piece::Piece` 에 들어가는 해저 신전 조각 래퍼
pub struct MonPiece {
    pub bb: Bb,
    pub inner: Box<Monument>,
}

impl MonPiece {
    pub fn shift(&mut self, dx: i32, dy: i32, dz: i32) {
        self.bb.shift(dx, dy, dz);
        self.inner.b.bb.offset(dx, dy, dz);
    }

    pub fn place(&mut self, c: &mut Ctx, r: &mut R, cbb: &Bb) -> bool {
        let sbb = BB::new(cbb.x0, cbb.y0, cbb.z0, cbb.x1, cbb.y1, cbb.z1);
        let ok = {
            let mut w = MonAdapter { c };
            self.inner.add_parts(&mut w, &mut r.0, &sbb)
        };
        for (x, y, z) in std::mem::take(&mut self.inner.spawns) {
            c.reg.add_elder(x, y, z);
        }
        ok
    }
}

/// ckh.a generatePieces — 청크 (cx, cz) 중심 58×58 본관 + 방 + 날개 + 옥상방 (엘더 3마리)
pub fn generate(s: &mut StartRec, r: &mut R, sea: i32) {
    let (x, z) = (s.cx * 16 - 29, s.cz * 16 - 29);
    let f = Facing::random(&mut r.0);
    let m = Monument::new(&mut r.0, x, z, f, sea);
    let b = m.b.bb;
    let bb = Bb::new(b.x0, b.y0, b.z0, b.x1, b.y1, b.z1);
    s.pieces.push(Piece::Monument(MonPiece { bb, inner: Box::new(m) }));
    s.calc_bb();
}

/// 1.8 해저 신전 블록 상태 → 1.16.5 블록 상태
#[inline]
fn to_v116_state(raw: u16) -> S {
    match raw {
        0 => states::st("air"),
        x if x == st(9, 0) => states::st("water"),
        x if x == st(168, 0) => states::st("prismarine"),
        x if x == st(168, 1) => states::st("prismarine_bricks"),
        x if x == st(168, 2) => states::st("dark_prismarine"),
        x if x == st(169, 0) => states::st("sea_lantern"),
        x if x == st(41, 0) => states::st("gold_block"),
        x if x == st(19, 1) => states::st("wet_sponge"),
        _ => states::st("prismarine"),
    }
}

struct MonAdapter<'a, 'b> {
    c: &'a mut Ctx<'b>,
}

impl WorldAccess for MonAdapter<'_, '_> {
    fn get_block(&mut self, x: i32, y: i32, z: i32) -> u16 {
        let s = self.c.get(x, y, z);
        if states::is_air(s) {
            0
        } else if states::fluid(s) != 0 {
            st(9, 0)
        } else {
            st(1, 0)
        }
    }

    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u16) {
        self.c.set(x, y, z, to_v116_state(state));
    }

    fn height(&mut self, x: i32, z: i32) -> i32 {
        self.c.height(Hm::MotionBlocking, x, z)
    }

    fn biome(&mut self, x: i32, z: i32) -> u8 {
        self.c.biome(x, 63, z).id as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DummyWorld;
    impl WorldAccess for DummyWorld {
        fn get_block(&mut self, _x: i32, y: i32, _z: i32) -> u16 {
            if y < 63 { st(9, 0) } else { 0 }
        }
        fn set_block(&mut self, _x: i32, _y: i32, _z: i32, _state: u16) {}
        fn height(&mut self, _x: i32, _z: i32) -> i32 {
            63
        }
        fn biome(&mut self, _x: i32, _z: i32) -> u8 {
            24
        }
    }

    #[test]
    fn v116_monument_records_three_elder_guardians() {
        let mut r = R::new(12345);
        let mut m = Monument::new(&mut r.0, 0, 0, Facing::North, 63);
        let sbb = m.b.bb;
        let mut w = DummyWorld;
        assert!(m.add_parts(&mut w, &mut r.0, &sbb));
        assert_eq!(m.spawns.len(), 3, "해저 신전은 엘더 가디언 3마리를 기록해야 한다");
        for &(x, y, z) in &m.spawns {
            assert!(sbb.contains(x, y, z), "엘더 자리 ({x},{y},{z})가 신전 상자 밖");
        }
        assert!(m.spawns[0] != m.spawns[1] && m.spawns[1] != m.spawns[2] && m.spawns[0] != m.spawns[2]);
    }

    #[test]
    fn v116_monument_block_mapping_valid() {
        assert_ne!(to_v116_state(st(168, 0)), 0);
        assert_ne!(to_v116_state(st(168, 1)), 0);
        assert_ne!(to_v116_state(st(168, 2)), 0);
        assert_ne!(to_v116_state(st(169, 0)), 0);
        assert_ne!(to_v116_state(st(41, 0)), 0);
        assert_ne!(to_v116_state(st(19, 1)), 0);
        assert_ne!(to_v116_state(st(9, 0)), 0);
        assert_eq!(to_v116_state(0), states::st("air"));
    }
}
