//! 1.16.5 신전들 — crq ScatteredFeaturePiece(공통: 아무 방향·상자·땅 높이 평균) · crc DesertPyramidPiece · crw SwampHutPiece · crf JunglePyramidPiece.
//! 시작: cje DesertPyramidFeature · clc SwampHutFeature · cjy JunglePyramidFeature — 조각 하나 (청크 x*16, 64, z*16).
//!
//! 정품과 다른 점 (미확인): 마녀·고양이 엔티티 없음. 땅 높이 평균(crq.a)은 처음 놓는 청크가 정한다 —
//! 정품도 같지만 어느 청크가 먼저인지는 생성 차례에 달려 있어 청크 경계에 걸친 오두막은 높이가 다를 수 있다.

use super::piece::{Base, Bb, Dir, Piece, StartRec};
use super::states::{self, S};
use super::terrain::Hm;
use super::{Ctx, Tile, R};

#[derive(Clone, Debug)]
pub enum Kind {
    /// crc — e[4] 상자 놓음 (2D 방향 값 차례)
    Desert { chests: [bool; 4] },
    /// crw (마녀·검은 고양이 중복 소환 방지)
    Swamp { witch: bool, cat: bool },
    /// crf — e·f 상자, g·h 발사기 놓음
    Jungle { e: bool, f: bool, g: bool, h: bool },
}

#[derive(Clone, Debug)]
pub struct TPiece {
    pub base: Base,
    /// crq.d 땅 높이 평균 (-1 = 아직)
    pub avg: i32,
    pub kind: Kind,
}

impl TPiece {
    pub fn shift(&mut self, dx: i32, dy: i32, dz: i32) {
        self.base.bb.shift(dx, dy, dz);
    }
    /// crq.a(bry, cra, int) updateAverageGroundHeight — 청크 상자 안 칸의 MOTION_BLOCKING_NO_LEAVES 평균
    fn ground(&mut self, c: &mut Ctx, cbb: &Bb, off: i32) -> bool {
        let avg = &mut self.avg;
        if *avg >= 0 {
            return true;
        }
        let (mut sum, mut n) = (0, 0);
        let b = self.base.bb;
        for z in b.z0..=b.z1 {
            for x in b.x0..=b.x1 {
                if !cbb.has(x, 64, z) {
                    continue;
                }
                sum += c.height(Hm::MotionBlockingNoLeaves, x, z);
                n += 1;
            }
        }
        if n == 0 {
            return false;
        }
        *avg = sum / n;
        let dy = *avg - b.y0 + off;
        self.base.bb.shift(0, dy, 0);
        true
    }
    pub fn place(&mut self, c: &mut Ctx, r: &mut R, cbb: &Bb) -> bool {
        // 사막 피라미드는 땅을 맞추지 않는다 (y 64 그대로)
        if !matches!(self.kind, Kind::Desert { .. }) && !self.ground(c, cbb, 0) {
            return false;
        }
        let b = self.base.clone();
        match &mut self.kind {
            Kind::Desert { chests } => desert(&b, c, r, cbb, chests),
            Kind::Swamp { witch, cat } => swamp(&b, c, cbb, witch, cat),
            Kind::Jungle { e, f, g, h } => jungle(&b, c, r, cbb, e, f, g, h),
        }
        true
    }
}

/// crq(clb, Random, x, y, z, w, h, d) — 방향 = 아무 가로, z 축이면 (w × d) 아니면 (d × w)
fn scattered(r: &mut R, x: i32, y: i32, z: i32, w: i32, h: i32, d: i32) -> Base {
    let dir = Dir::random(r);
    let bb = if dir.axis_z() { Bb::new(x, y, z, x + w - 1, y + h - 1, z + d - 1) } else { Bb::new(x, y, z, x + d - 1, y + h - 1, z + w - 1) };
    Base::new(0, bb, Some(dir))
}

/// cje / clc 시작 generatePieces
pub fn generate(s: &mut StartRec, r: &mut R, kind: &str) {
    let (x, z) = (s.cx * 16, s.cz * 16);
    let p = match kind {
        "minecraft:desert_pyramid" => TPiece { base: scattered(r, x, 64, z, 21, 15, 21), avg: -1, kind: Kind::Desert { chests: [false; 4] } },
        "minecraft:jungle_pyramid" => TPiece { base: scattered(r, x, 64, z, 12, 10, 15), avg: -1, kind: Kind::Jungle { e: false, f: false, g: false, h: false } },
        _ => TPiece { base: scattered(r, x, 64, z, 7, 7, 9), avg: -1, kind: Kind::Swamp { witch: false, cat: false } },
    };
    s.pieces.push(Piece::Temple(p));
    s.calc_bb();
}

/// crc DesertPyramidPiece.postProcess
#[allow(non_snake_case)]
fn desert(b: &Base, c: &mut Ctx, r: &mut R, cbb: &Bb, chests: &mut [bool; 4]) {
    let (W, D) = (21, 21);
    b.gen_box(c, cbb, 0, -4, 0, W - 1, 0, D - 1, states::st("sandstone"), states::st("sandstone"), false);
    for n3 in 1..=9 {
        b.gen_box(c, cbb, n3, n3, n3, W - 1 - n3, n3, D - 1 - n3, states::st("sandstone"), states::st("sandstone"), false);
        b.gen_box(c, cbb, n3 + 1, n3, n3 + 1, W - 2 - n3, n3, D - 2 - n3, states::st("air"), states::st("air"), false);
    }
    for n3 in 0..W {
        for i2 in 0..D {
            let n4 = -5;
            b.fill_down(c, states::st("sandstone"), n3, -5, i2, cbb);
        }
    }
    let ceh2 = states::with(states::st("sandstone_stairs"), "facing", "north");
    let ceh3 = states::with(states::st("sandstone_stairs"), "facing", "south");
    let ceh4 = states::with(states::st("sandstone_stairs"), "facing", "east");
    let ceh5 = states::with(states::st("sandstone_stairs"), "facing", "west");
    b.gen_box(c, cbb, 0, 0, 0, 4, 9, 4, states::st("sandstone"), states::st("air"), false);
    b.gen_box(c, cbb, 1, 10, 1, 3, 10, 3, states::st("sandstone"), states::st("sandstone"), false);
    b.put(c, ceh2, 2, 10, 0, cbb);
    b.put(c, ceh3, 2, 10, 4, cbb);
    b.put(c, ceh4, 0, 10, 2, cbb);
    b.put(c, ceh5, 4, 10, 2, cbb);
    b.gen_box(c, cbb, W - 5, 0, 0, W - 1, 9, 4, states::st("sandstone"), states::st("air"), false);
    b.gen_box(c, cbb, W - 4, 10, 1, W - 2, 10, 3, states::st("sandstone"), states::st("sandstone"), false);
    b.put(c, ceh2, W - 3, 10, 0, cbb);
    b.put(c, ceh3, W - 3, 10, 4, cbb);
    b.put(c, ceh4, W - 5, 10, 2, cbb);
    b.put(c, ceh5, W - 1, 10, 2, cbb);
    b.gen_box(c, cbb, 8, 0, 0, 12, 4, 4, states::st("sandstone"), states::st("air"), false);
    b.gen_box(c, cbb, 9, 1, 0, 11, 3, 4, states::st("air"), states::st("air"), false);
    b.put(c, states::st("cut_sandstone"), 9, 1, 1, cbb);
    b.put(c, states::st("cut_sandstone"), 9, 2, 1, cbb);
    b.put(c, states::st("cut_sandstone"), 9, 3, 1, cbb);
    b.put(c, states::st("cut_sandstone"), 10, 3, 1, cbb);
    b.put(c, states::st("cut_sandstone"), 11, 3, 1, cbb);
    b.put(c, states::st("cut_sandstone"), 11, 2, 1, cbb);
    b.put(c, states::st("cut_sandstone"), 11, 1, 1, cbb);
    b.gen_box(c, cbb, 4, 1, 1, 8, 3, 3, states::st("sandstone"), states::st("air"), false);
    b.gen_box(c, cbb, 4, 1, 2, 8, 2, 2, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 12, 1, 1, 16, 3, 3, states::st("sandstone"), states::st("air"), false);
    b.gen_box(c, cbb, 12, 1, 2, 16, 2, 2, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 5, 4, 5, W - 6, 4, D - 6, states::st("sandstone"), states::st("sandstone"), false);
    b.gen_box(c, cbb, 9, 4, 9, 11, 4, 11, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, 8, 1, 8, 8, 3, 8, states::st("cut_sandstone"), states::st("cut_sandstone"), false);
    b.gen_box(c, cbb, 12, 1, 8, 12, 3, 8, states::st("cut_sandstone"), states::st("cut_sandstone"), false);
    b.gen_box(c, cbb, 8, 1, 12, 8, 3, 12, states::st("cut_sandstone"), states::st("cut_sandstone"), false);
    b.gen_box(c, cbb, 12, 1, 12, 12, 3, 12, states::st("cut_sandstone"), states::st("cut_sandstone"), false);
    b.gen_box(c, cbb, 1, 1, 5, 4, 4, 11, states::st("sandstone"), states::st("sandstone"), false);
    b.gen_box(c, cbb, W - 5, 1, 5, W - 2, 4, 11, states::st("sandstone"), states::st("sandstone"), false);
    b.gen_box(c, cbb, 6, 7, 9, 6, 7, 11, states::st("sandstone"), states::st("sandstone"), false);
    b.gen_box(c, cbb, W - 7, 7, 9, W - 7, 7, 11, states::st("sandstone"), states::st("sandstone"), false);
    b.gen_box(c, cbb, 5, 5, 9, 5, 7, 11, states::st("cut_sandstone"), states::st("cut_sandstone"), false);
    b.gen_box(c, cbb, W - 6, 5, 9, W - 6, 7, 11, states::st("cut_sandstone"), states::st("cut_sandstone"), false);
    b.put(c, states::st("air"), 5, 5, 10, cbb);
    b.put(c, states::st("air"), 5, 6, 10, cbb);
    b.put(c, states::st("air"), 6, 6, 10, cbb);
    b.put(c, states::st("air"), W - 6, 5, 10, cbb);
    b.put(c, states::st("air"), W - 6, 6, 10, cbb);
    b.put(c, states::st("air"), W - 7, 6, 10, cbb);
    b.gen_box(c, cbb, 2, 4, 4, 2, 6, 4, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, W - 3, 4, 4, W - 3, 6, 4, states::st("air"), states::st("air"), false);
    b.put(c, ceh2, 2, 4, 5, cbb);
    b.put(c, ceh2, 2, 3, 4, cbb);
    b.put(c, ceh2, W - 3, 4, 5, cbb);
    b.put(c, ceh2, W - 3, 3, 4, cbb);
    b.gen_box(c, cbb, 1, 1, 3, 2, 2, 3, states::st("sandstone"), states::st("sandstone"), false);
    b.gen_box(c, cbb, W - 3, 1, 3, W - 2, 2, 3, states::st("sandstone"), states::st("sandstone"), false);
    b.put(c, states::st("sandstone"), 1, 1, 2, cbb);
    b.put(c, states::st("sandstone"), W - 2, 1, 2, cbb);
    b.put(c, states::st("sandstone_slab"), 1, 2, 2, cbb);
    b.put(c, states::st("sandstone_slab"), W - 2, 2, 2, cbb);
    b.put(c, ceh5, 2, 1, 2, cbb);
    b.put(c, ceh4, W - 3, 1, 2, cbb);
    b.gen_box(c, cbb, 4, 3, 5, 4, 3, 17, states::st("sandstone"), states::st("sandstone"), false);
    b.gen_box(c, cbb, W - 5, 3, 5, W - 5, 3, 17, states::st("sandstone"), states::st("sandstone"), false);
    b.gen_box(c, cbb, 3, 1, 5, 4, 2, 16, states::st("air"), states::st("air"), false);
    b.gen_box(c, cbb, W - 6, 1, 5, W - 5, 2, 16, states::st("air"), states::st("air"), false);
    for n2 in (5..=17).step_by((2) as usize) {
        b.put(c, states::st("cut_sandstone"), 4, 1, n2, cbb);
        b.put(c, states::st("chiseled_sandstone"), 4, 2, n2, cbb);
        b.put(c, states::st("cut_sandstone"), W - 5, 1, n2, cbb);
        b.put(c, states::st("chiseled_sandstone"), W - 5, 2, n2, cbb);
    }
    b.put(c, states::st("orange_terracotta"), 10, 0, 7, cbb);
    b.put(c, states::st("orange_terracotta"), 10, 0, 8, cbb);
    b.put(c, states::st("orange_terracotta"), 9, 0, 9, cbb);
    b.put(c, states::st("orange_terracotta"), 11, 0, 9, cbb);
    b.put(c, states::st("orange_terracotta"), 8, 0, 10, cbb);
    b.put(c, states::st("orange_terracotta"), 12, 0, 10, cbb);
    b.put(c, states::st("orange_terracotta"), 7, 0, 10, cbb);
    b.put(c, states::st("orange_terracotta"), 13, 0, 10, cbb);
    b.put(c, states::st("orange_terracotta"), 9, 0, 11, cbb);
    b.put(c, states::st("orange_terracotta"), 11, 0, 11, cbb);
    b.put(c, states::st("orange_terracotta"), 10, 0, 12, cbb);
    b.put(c, states::st("orange_terracotta"), 10, 0, 13, cbb);
    b.put(c, states::st("blue_terracotta"), 10, 0, 10, cbb);
    for n2 in (0..=W - 1).step_by((W - 1) as usize) {
        b.put(c, states::st("cut_sandstone"), n2, 2, 1, cbb);
        b.put(c, states::st("orange_terracotta"), n2, 2, 2, cbb);
        b.put(c, states::st("cut_sandstone"), n2, 2, 3, cbb);
        b.put(c, states::st("cut_sandstone"), n2, 3, 1, cbb);
        b.put(c, states::st("orange_terracotta"), n2, 3, 2, cbb);
        b.put(c, states::st("cut_sandstone"), n2, 3, 3, cbb);
        b.put(c, states::st("orange_terracotta"), n2, 4, 1, cbb);
        b.put(c, states::st("chiseled_sandstone"), n2, 4, 2, cbb);
        b.put(c, states::st("orange_terracotta"), n2, 4, 3, cbb);
        b.put(c, states::st("cut_sandstone"), n2, 5, 1, cbb);
        b.put(c, states::st("orange_terracotta"), n2, 5, 2, cbb);
        b.put(c, states::st("cut_sandstone"), n2, 5, 3, cbb);
        b.put(c, states::st("orange_terracotta"), n2, 6, 1, cbb);
        b.put(c, states::st("chiseled_sandstone"), n2, 6, 2, cbb);
        b.put(c, states::st("orange_terracotta"), n2, 6, 3, cbb);
        b.put(c, states::st("orange_terracotta"), n2, 7, 1, cbb);
        b.put(c, states::st("orange_terracotta"), n2, 7, 2, cbb);
        b.put(c, states::st("orange_terracotta"), n2, 7, 3, cbb);
        b.put(c, states::st("cut_sandstone"), n2, 8, 1, cbb);
        b.put(c, states::st("cut_sandstone"), n2, 8, 2, cbb);
        b.put(c, states::st("cut_sandstone"), n2, 8, 3, cbb);
    }
    for n2 in (2..=W - 3).step_by((W - 3 - 2) as usize) {
        b.put(c, states::st("cut_sandstone"), n2 - 1, 2, 0, cbb);
        b.put(c, states::st("orange_terracotta"), n2, 2, 0, cbb);
        b.put(c, states::st("cut_sandstone"), n2 + 1, 2, 0, cbb);
        b.put(c, states::st("cut_sandstone"), n2 - 1, 3, 0, cbb);
        b.put(c, states::st("orange_terracotta"), n2, 3, 0, cbb);
        b.put(c, states::st("cut_sandstone"), n2 + 1, 3, 0, cbb);
        b.put(c, states::st("orange_terracotta"), n2 - 1, 4, 0, cbb);
        b.put(c, states::st("chiseled_sandstone"), n2, 4, 0, cbb);
        b.put(c, states::st("orange_terracotta"), n2 + 1, 4, 0, cbb);
        b.put(c, states::st("cut_sandstone"), n2 - 1, 5, 0, cbb);
        b.put(c, states::st("orange_terracotta"), n2, 5, 0, cbb);
        b.put(c, states::st("cut_sandstone"), n2 + 1, 5, 0, cbb);
        b.put(c, states::st("orange_terracotta"), n2 - 1, 6, 0, cbb);
        b.put(c, states::st("chiseled_sandstone"), n2, 6, 0, cbb);
        b.put(c, states::st("orange_terracotta"), n2 + 1, 6, 0, cbb);
        b.put(c, states::st("orange_terracotta"), n2 - 1, 7, 0, cbb);
        b.put(c, states::st("orange_terracotta"), n2, 7, 0, cbb);
        b.put(c, states::st("orange_terracotta"), n2 + 1, 7, 0, cbb);
        b.put(c, states::st("cut_sandstone"), n2 - 1, 8, 0, cbb);
        b.put(c, states::st("cut_sandstone"), n2, 8, 0, cbb);
        b.put(c, states::st("cut_sandstone"), n2 + 1, 8, 0, cbb);
    }
    b.gen_box(c, cbb, 8, 4, 0, 12, 6, 0, states::st("cut_sandstone"), states::st("cut_sandstone"), false);
    b.put(c, states::st("air"), 8, 6, 0, cbb);
    b.put(c, states::st("air"), 12, 6, 0, cbb);
    b.put(c, states::st("orange_terracotta"), 9, 5, 0, cbb);
    b.put(c, states::st("chiseled_sandstone"), 10, 5, 0, cbb);
    b.put(c, states::st("orange_terracotta"), 11, 5, 0, cbb);
    b.gen_box(c, cbb, 8, -14, 8, 12, -11, 12, states::st("cut_sandstone"), states::st("cut_sandstone"), false);
    b.gen_box(c, cbb, 8, -10, 8, 12, -10, 12, states::st("chiseled_sandstone"), states::st("chiseled_sandstone"), false);
    b.gen_box(c, cbb, 8, -9, 8, 12, -9, 12, states::st("cut_sandstone"), states::st("cut_sandstone"), false);
    b.gen_box(c, cbb, 8, -8, 8, 12, -1, 12, states::st("sandstone"), states::st("sandstone"), false);
    b.gen_box(c, cbb, 9, -11, 9, 11, -1, 11, states::st("air"), states::st("air"), false);
    b.put(c, states::st("stone_pressure_plate"), 10, -11, 10, cbb);
    b.gen_box(c, cbb, 9, -13, 9, 11, -13, 11, states::st("tnt"), states::st("air"), false);
    b.put(c, states::st("air"), 8, -11, 10, cbb);
    b.put(c, states::st("air"), 8, -10, 10, cbb);
    b.put(c, states::st("chiseled_sandstone"), 7, -10, 10, cbb);
    b.put(c, states::st("cut_sandstone"), 7, -11, 10, cbb);
    b.put(c, states::st("air"), 12, -11, 10, cbb);
    b.put(c, states::st("air"), 12, -10, 10, cbb);
    b.put(c, states::st("chiseled_sandstone"), 13, -10, 10, cbb);
    b.put(c, states::st("cut_sandstone"), 13, -11, 10, cbb);
    b.put(c, states::st("air"), 10, -11, 8, cbb);
    b.put(c, states::st("air"), 10, -10, 8, cbb);
    b.put(c, states::st("chiseled_sandstone"), 10, -10, 7, cbb);
    b.put(c, states::st("cut_sandstone"), 10, -11, 7, cbb);
    b.put(c, states::st("air"), 10, -11, 12, cbb);
    b.put(c, states::st("air"), 10, -10, 12, cbb);
    b.put(c, states::st("chiseled_sandstone"), 10, -10, 13, cbb);
    b.put(c, states::st("cut_sandstone"), 10, -11, 13, cbb);
    // gc.c.a 가로 면 차례 (북·동·남·서) — e[get2DDataValue] 는 놓았는지
        for d in [Dir::North, Dir::East, Dir::South, Dir::West] {
            let k = d.data2d() as usize;
            if chests[k] {
                continue;
            }
            chests[k] = b.chest(c, cbb, r, 10 + d.dx() * 2, -11, 10 + d.dz() * 2, "minecraft:chests/desert_pyramid", None);
        }
}

/// crw SwampHutPiece.postProcess (ground 맞춘 뒤)
fn swamp(b: &Base, c: &mut Ctx, cbb: &Bb, witch: &mut bool, cat: &mut bool) {
    b.gen_box(c, cbb, 1, 1, 1, 5, 1, 7, states::st("spruce_planks"), states::st("spruce_planks"), false);
    b.gen_box(c, cbb, 1, 4, 2, 5, 4, 7, states::st("spruce_planks"), states::st("spruce_planks"), false);
    b.gen_box(c, cbb, 2, 1, 0, 4, 1, 0, states::st("spruce_planks"), states::st("spruce_planks"), false);
    b.gen_box(c, cbb, 2, 2, 2, 3, 3, 2, states::st("spruce_planks"), states::st("spruce_planks"), false);
    b.gen_box(c, cbb, 1, 2, 3, 1, 3, 6, states::st("spruce_planks"), states::st("spruce_planks"), false);
    b.gen_box(c, cbb, 5, 2, 3, 5, 3, 6, states::st("spruce_planks"), states::st("spruce_planks"), false);
    b.gen_box(c, cbb, 2, 2, 7, 4, 3, 7, states::st("spruce_planks"), states::st("spruce_planks"), false);
    b.gen_box(c, cbb, 1, 0, 2, 1, 3, 2, states::st("oak_log"), states::st("oak_log"), false);
    b.gen_box(c, cbb, 5, 0, 2, 5, 3, 2, states::st("oak_log"), states::st("oak_log"), false);
    b.gen_box(c, cbb, 1, 0, 7, 1, 3, 7, states::st("oak_log"), states::st("oak_log"), false);
    b.gen_box(c, cbb, 5, 0, 7, 5, 3, 7, states::st("oak_log"), states::st("oak_log"), false);
    b.put(c, states::st("oak_fence"), 2, 3, 2, cbb);
    b.put(c, states::st("oak_fence"), 3, 3, 7, cbb);
    b.put(c, states::st("air"), 1, 3, 4, cbb);
    b.put(c, states::st("air"), 5, 3, 4, cbb);
    b.put(c, states::st("air"), 5, 3, 5, cbb);
    b.put(c, states::st("potted_red_mushroom"), 1, 3, 5, cbb);
    b.put(c, states::st("crafting_table"), 3, 2, 6, cbb);
    b.put(c, states::st("cauldron"), 4, 2, 6, cbb);
    b.put(c, states::st("oak_fence"), 1, 2, 1, cbb);
    b.put(c, states::st("oak_fence"), 5, 2, 1, cbb);
    let ceh2 = states::with(states::st("spruce_stairs"), "facing", "north");
    let ceh3 = states::with(states::st("spruce_stairs"), "facing", "east");
    let ceh4 = states::with(states::st("spruce_stairs"), "facing", "west");
    let ceh5 = states::with(states::st("spruce_stairs"), "facing", "south");
    b.gen_box(c, cbb, 0, 4, 1, 6, 4, 1, ceh2, ceh2, false);
    b.gen_box(c, cbb, 0, 4, 2, 0, 4, 7, ceh3, ceh3, false);
    b.gen_box(c, cbb, 6, 4, 2, 6, 4, 7, ceh4, ceh4, false);
    b.gen_box(c, cbb, 0, 4, 8, 6, 4, 8, ceh5, ceh5, false);
    b.put(c, states::with(ceh2, "shape", "outer_right"), 0, 4, 1, cbb);
    b.put(c, states::with(ceh2, "shape", "outer_left"), 6, 4, 1, cbb);
    b.put(c, states::with(ceh5, "shape", "outer_left"), 0, 4, 8, cbb);
    b.put(c, states::with(ceh5, "shape", "outer_right"), 6, 4, 8, cbb);
    for n4 in (2..=7).step_by((5) as usize) {
        for n3 in (1..=5).step_by((4) as usize) {
            b.fill_down(c, states::st("oak_log"), n3, -1, n4, cbb);
        }
    }
    // crw.a: 마녀(beg) + 검은 고양이(bab, CatType=10) 초기 소환 — 자리 (2, 2, 5)
    let (wx, wy, wz) = (b.wx(2, 5), b.wy(2), b.wz(2, 5));
    if cbb.has(wx, wy, wz) {
        if !*witch {
            *witch = true;
            c.reg.add_hut(wx, wy, wz);
        }
        if !*cat {
            *cat = true;
            c.reg.add_entity(super::struct_mobs::swamp_hut_cat(wx, wy, wz));
        }
    }
}

/// crf JunglePyramidPiece.postProcess (땅 맞춘 뒤) — 돌 고르기는 crf.a: nextFloat < 0.4 조약돌, 아니면 이끼 낀 조약돌
#[allow(non_snake_case, clippy::too_many_arguments)]
fn jungle(b: &Base, c: &mut Ctx, r: &mut R, cbb: &Bb, e: &mut bool, f: &mut bool, g: &mut bool, h: &mut bool) {
    let (W, D) = (12, 15);
    let mut sel = |r: &mut R, _x: i32, _y: i32, _z: i32, _edge: bool| -> S {
        if r.next_float() < 0.4 {
            states::st("cobblestone")
        } else {
            states::st("mossy_cobblestone")
        }
    };
    b.gen_box_sel(c, cbb, 0, -4, 0, W - 1, 0, D - 1, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 2, 1, 2, 9, 2, 2, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 2, 1, 12, 9, 2, 12, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 2, 1, 3, 2, 2, 11, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 9, 1, 3, 9, 2, 11, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 1, 3, 1, 10, 6, 1, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 1, 3, 13, 10, 6, 13, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 1, 3, 2, 1, 6, 12, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 10, 3, 2, 10, 6, 12, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 2, 3, 2, 9, 3, 12, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 2, 6, 2, 9, 6, 12, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 3, 7, 3, 8, 7, 11, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 4, 8, 4, 7, 8, 10, false, r, &mut sel);
    b.air_box(c, cbb, 3, 1, 3, 8, 2, 11);
    b.air_box(c, cbb, 4, 3, 6, 7, 3, 9);
    b.air_box(c, cbb, 2, 4, 2, 9, 5, 12);
    b.air_box(c, cbb, 4, 6, 5, 7, 6, 9);
    b.air_box(c, cbb, 5, 7, 6, 6, 7, 8);
    b.air_box(c, cbb, 5, 1, 2, 6, 2, 2);
    b.air_box(c, cbb, 5, 2, 12, 6, 2, 12);
    b.air_box(c, cbb, 5, 5, 1, 6, 5, 1);
    b.air_box(c, cbb, 5, 5, 13, 6, 5, 13);
    b.put(c, states::st("air"), 1, 5, 5, cbb);
    b.put(c, states::st("air"), 10, 5, 5, cbb);
    b.put(c, states::st("air"), 1, 5, 9, cbb);
    b.put(c, states::st("air"), 10, 5, 9, cbb);
    for n3 in (0..=14).step_by((14) as usize) {
        b.gen_box_sel(c, cbb, 2, 4, n3, 2, 5, n3, false, r, &mut sel);
        b.gen_box_sel(c, cbb, 4, 4, n3, 4, 5, n3, false, r, &mut sel);
        b.gen_box_sel(c, cbb, 7, 4, n3, 7, 5, n3, false, r, &mut sel);
        b.gen_box_sel(c, cbb, 9, 4, n3, 9, 5, n3, false, r, &mut sel);
    }
    b.gen_box_sel(c, cbb, 5, 6, 0, 6, 6, 0, false, r, &mut sel);
    for n3 in (0..=11).step_by((11) as usize) {
        for i2 in (2..=12).step_by((2) as usize) {
            b.gen_box_sel(c, cbb, n3, 4, i2, n3, 5, i2, false, r, &mut sel);
        }
        b.gen_box_sel(c, cbb, n3, 6, 5, n3, 6, 5, false, r, &mut sel);
        b.gen_box_sel(c, cbb, n3, 6, 9, n3, 6, 9, false, r, &mut sel);
    }
    b.gen_box_sel(c, cbb, 2, 7, 2, 2, 9, 2, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 9, 7, 2, 9, 9, 2, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 2, 7, 12, 2, 9, 12, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 9, 7, 12, 9, 9, 12, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 4, 9, 4, 4, 9, 4, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 7, 9, 4, 7, 9, 4, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 4, 9, 10, 4, 9, 10, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 7, 9, 10, 7, 9, 10, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 5, 9, 7, 6, 9, 7, false, r, &mut sel);
    let ceh2 = states::with(states::st("cobblestone_stairs"), "facing", "east");
    let ceh3 = states::with(states::st("cobblestone_stairs"), "facing", "west");
    let ceh4 = states::with(states::st("cobblestone_stairs"), "facing", "south");
    let ceh5 = states::with(states::st("cobblestone_stairs"), "facing", "north");
    b.put(c, ceh5, 5, 9, 6, cbb);
    b.put(c, ceh5, 6, 9, 6, cbb);
    b.put(c, ceh4, 5, 9, 8, cbb);
    b.put(c, ceh4, 6, 9, 8, cbb);
    b.put(c, ceh5, 4, 0, 0, cbb);
    b.put(c, ceh5, 5, 0, 0, cbb);
    b.put(c, ceh5, 6, 0, 0, cbb);
    b.put(c, ceh5, 7, 0, 0, cbb);
    b.put(c, ceh5, 4, 1, 8, cbb);
    b.put(c, ceh5, 4, 2, 9, cbb);
    b.put(c, ceh5, 4, 3, 10, cbb);
    b.put(c, ceh5, 7, 1, 8, cbb);
    b.put(c, ceh5, 7, 2, 9, cbb);
    b.put(c, ceh5, 7, 3, 10, cbb);
    b.gen_box_sel(c, cbb, 4, 1, 9, 4, 1, 9, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 7, 1, 9, 7, 1, 9, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 4, 1, 10, 7, 2, 10, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 5, 4, 5, 6, 4, 5, false, r, &mut sel);
    b.put(c, ceh2, 4, 4, 5, cbb);
    b.put(c, ceh3, 7, 4, 5, cbb);
    for n2 in 0..4 {
        b.put(c, ceh4, 5, 0 - n2, 6 + n2, cbb);
        b.put(c, ceh4, 6, 0 - n2, 6 + n2, cbb);
        b.air_box(c, cbb, 5, 0 - n2, 7 + n2, 6, 0 - n2, 9 + n2);
    }
    b.air_box(c, cbb, 1, -3, 12, 10, -1, 13);
    b.air_box(c, cbb, 1, -3, 1, 3, -1, 13);
    b.air_box(c, cbb, 1, -3, 1, 9, -1, 5);
    for n2 in (1..=13).step_by((2) as usize) {
        b.gen_box_sel(c, cbb, 1, -3, n2, 1, -2, n2, false, r, &mut sel);
    }
    for n2 in (2..=12).step_by((2) as usize) {
        b.gen_box_sel(c, cbb, 1, -1, n2, 3, -1, n2, false, r, &mut sel);
    }
    b.gen_box_sel(c, cbb, 2, -2, 1, 5, -2, 1, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 7, -2, 1, 9, -2, 1, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 6, -3, 1, 6, -3, 1, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 6, -1, 1, 6, -1, 1, false, r, &mut sel);
    b.put(c, states::with_b(states::with(states::st("tripwire_hook"), "facing", "east"), "attached", true), 1, -3, 8, cbb);
    b.put(c, states::with_b(states::with(states::st("tripwire_hook"), "facing", "west"), "attached", true), 4, -3, 8, cbb);
    b.put(c, states::with_b(states::with_b(states::with_b(states::st("tripwire"), "east", true), "west", true), "attached", true), 2, -3, 8, cbb);
    b.put(c, states::with_b(states::with_b(states::with_b(states::st("tripwire"), "east", true), "west", true), "attached", true), 3, -3, 8, cbb);
    let ceh6 = states::with(states::with(states::st("redstone_wire"), "north", "side"), "south", "side");
    b.put(c, ceh6, 5, -3, 7, cbb);
    b.put(c, ceh6, 5, -3, 6, cbb);
    b.put(c, ceh6, 5, -3, 5, cbb);
    b.put(c, ceh6, 5, -3, 4, cbb);
    b.put(c, ceh6, 5, -3, 3, cbb);
    b.put(c, ceh6, 5, -3, 2, cbb);
    b.put(c, states::with(states::with(states::st("redstone_wire"), "north", "side"), "west", "side"), 5, -3, 1, cbb);
    b.put(c, states::with(states::with(states::st("redstone_wire"), "east", "side"), "west", "side"), 4, -3, 1, cbb);
    b.put(c, states::st("mossy_cobblestone"), 3, -3, 1, cbb);
    if !*g {
        *g = dispenser(b, c, cbb, r, 3, -2, 1, "north");
    }
    b.put(c, states::with_b(states::st("vine"), "south", true), 3, -2, 2, cbb);
    b.put(c, states::with_b(states::with(states::st("tripwire_hook"), "facing", "north"), "attached", true), 7, -3, 1, cbb);
    b.put(c, states::with_b(states::with(states::st("tripwire_hook"), "facing", "south"), "attached", true), 7, -3, 5, cbb);
    b.put(c, states::with_b(states::with_b(states::with_b(states::st("tripwire"), "north", true), "south", true), "attached", true), 7, -3, 2, cbb);
    b.put(c, states::with_b(states::with_b(states::with_b(states::st("tripwire"), "north", true), "south", true), "attached", true), 7, -3, 3, cbb);
    b.put(c, states::with_b(states::with_b(states::with_b(states::st("tripwire"), "north", true), "south", true), "attached", true), 7, -3, 4, cbb);
    b.put(c, states::with(states::with(states::st("redstone_wire"), "east", "side"), "west", "side"), 8, -3, 6, cbb);
    b.put(c, states::with(states::with(states::st("redstone_wire"), "west", "side"), "south", "side"), 9, -3, 6, cbb);
    b.put(c, states::with(states::with(states::st("redstone_wire"), "north", "side"), "south", "up"), 9, -3, 5, cbb);
    b.put(c, states::st("mossy_cobblestone"), 9, -3, 4, cbb);
    b.put(c, ceh6, 9, -2, 4, cbb);
    if !*h {
        *h = dispenser(b, c, cbb, r, 9, -2, 3, "west");
    }
    b.put(c, states::with_b(states::st("vine"), "east", true), 8, -1, 3, cbb);
    b.put(c, states::with_b(states::st("vine"), "east", true), 8, -2, 3, cbb);
    if !*e {
        *e = b.chest(c, cbb, r, 8, -3, 3, "minecraft:chests/jungle_temple", None);
    }
    b.put(c, states::st("mossy_cobblestone"), 9, -3, 2, cbb);
    b.put(c, states::st("mossy_cobblestone"), 8, -3, 1, cbb);
    b.put(c, states::st("mossy_cobblestone"), 4, -3, 5, cbb);
    b.put(c, states::st("mossy_cobblestone"), 5, -2, 5, cbb);
    b.put(c, states::st("mossy_cobblestone"), 5, -1, 5, cbb);
    b.put(c, states::st("mossy_cobblestone"), 6, -3, 5, cbb);
    b.put(c, states::st("mossy_cobblestone"), 7, -2, 5, cbb);
    b.put(c, states::st("mossy_cobblestone"), 7, -1, 5, cbb);
    b.put(c, states::st("mossy_cobblestone"), 8, -3, 5, cbb);
    b.gen_box_sel(c, cbb, 9, -1, 1, 9, -1, 5, false, r, &mut sel);
    b.air_box(c, cbb, 8, -3, 8, 10, -1, 10);
    b.put(c, states::st("chiseled_stone_bricks"), 8, -2, 11, cbb);
    b.put(c, states::st("chiseled_stone_bricks"), 9, -2, 11, cbb);
    b.put(c, states::st("chiseled_stone_bricks"), 10, -2, 11, cbb);
    let ceh7 = states::with(states::with(states::st("lever"), "facing", "north"), "face", "wall");
    b.put(c, ceh7, 8, -2, 12, cbb);
    b.put(c, ceh7, 9, -2, 12, cbb);
    b.put(c, ceh7, 10, -2, 12, cbb);
    b.gen_box_sel(c, cbb, 8, -3, 8, 8, -3, 10, false, r, &mut sel);
    b.gen_box_sel(c, cbb, 10, -3, 8, 10, -3, 10, false, r, &mut sel);
    b.put(c, states::st("mossy_cobblestone"), 10, -2, 9, cbb);
    b.put(c, ceh6, 8, -2, 9, cbb);
    b.put(c, ceh6, 8, -2, 10, cbb);
    b.put(c, states::with(states::with(states::with(states::with(states::st("redstone_wire"), "north", "side"), "south", "side"), "east", "side"), "west", "side"), 10, -1, 9, cbb);
    b.put(c, states::with(states::st("sticky_piston"), "facing", "up"), 9, -2, 8, cbb);
    b.put(c, states::with(states::st("sticky_piston"), "facing", "west"), 10, -2, 8, cbb);
    b.put(c, states::with(states::st("sticky_piston"), "facing", "west"), 10, -1, 8, cbb);
    b.put(c, states::with(states::st("repeater"), "facing", "north"), 10, -2, 10, cbb);
    if !*f {
        *f = b.chest(c, cbb, r, 9, -3, 10, "minecraft:chests/jungle_temple", None);
    }
}

/// cru.a(bsr, cra, Random, x, y, z, gc, vk) createDispenser — 노획표 jungle_temple_dispenser
#[allow(clippy::too_many_arguments)]
fn dispenser(b: &Base, c: &mut Ctx, cbb: &Bb, r: &mut R, x: i32, y: i32, z: i32, facing: &str) -> bool {
    let p = b.world(x, y, z);
    if !cbb.has(p.0, p.1, p.2) || states::is(c.get(p.0, p.1, p.2), "dispenser") {
        return false;
    }
    b.put(c, states::with(states::st("dispenser"), "facing", facing), x, y, z, cbb);
    let seed = r.next_long();
    c.reg.add_tile(Tile { x: p.0, y: p.1, z: p.2, id: "container", loot: Some(("minecraft:chests/jungle_temple_dispenser".into(), seed)), spawner: None });
    true
}
