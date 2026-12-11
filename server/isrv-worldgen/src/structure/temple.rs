//! 사원 — MapGenScatteredFeature (aqm), 시작점 aqm.a, 조각 aqn: a 사막 사원(TeDP) · b 정글 사원(TeJP) · d 마녀 오두막(TeSH), c 공통 틀.

use super::*;

/// aqn.a.f / aqn.b.i — 사막·정글 사원 상자 (끝에 마법 부여 책 한 권: ob.a(list, zy.cd.b(random)))
const TEMPLE_LOOT: [(&str, i16, i32, i32, i32, i32); 10] = [
    loot("minecraft:diamond", 0, 1, 3, 3, 64),
    loot("minecraft:iron_ingot", 0, 1, 5, 10, 64),
    loot("minecraft:gold_ingot", 0, 2, 7, 15, 64),
    loot("minecraft:emerald", 0, 1, 3, 2, 64),
    loot("minecraft:bone", 0, 4, 6, 20, 64),
    loot("minecraft:rotten_flesh", 0, 3, 7, 16, 64),
    loot("minecraft:saddle", 0, 1, 1, 3, 1),
    loot("minecraft:iron_horse_armor", 0, 1, 1, 1, 1),
    loot("minecraft:golden_horse_armor", 0, 1, 1, 1, 1),
    loot("minecraft:diamond_horse_armor", 0, 1, 1, 1, 1),
];

/// aqn.b.j — 정글 사원 발사기
const ARROWS: [(&str, i16, i32, i32, i32, i32); 1] = [loot("minecraft:arrow", 0, 2, 7, 30, 64)];

/// 책을 먼저 뽑고 (인수 평가 순서) 목록 끝에 붙인다
fn with_book(r: &mut R) -> Vec<Loot> {
    let mut list = loot_list(&TEMPLE_LOOT);
    list.push(enchanted_book(r));
    list
}

/// ahu.a(cq) — 레버 메타 (아래 0, 위 5, 북 4, 남 3, 서 2, 동 1)
fn lever_meta(index: i32) -> u16 {
    // cq.a(int) = 값 표[|i % 6|]: 아래, 위, 북, 남, 서, 동
    [0, 5, 4, 3, 2, 1][(index % 6).unsigned_abs() as usize]
}

/// aqn.b.a — 정글 사원 돌 고르기 (0.4 미만 조약돌, 아니면 이끼 낀 조약돌)
fn jungle_stone(r: &mut R, _x: i32, _y: i32, _z: i32, _edge: bool) -> u16 {
    if r.next_float() < 0.4 {
        st(4, 0)
    } else {
        st(48, 0)
    }
}

#[derive(Clone, Debug)]
pub enum Kind {
    /// aqn.a — hasPlacedChest0..3 (가로 색인 순)
    Desert { chests: [bool; 4] },
    /// aqn.b — placedMainChest, placedHiddenChest, placedTrap1, placedTrap2
    Jungle { main: bool, hidden: bool, trap1: bool, trap2: bool },
    /// aqn.d — Witch
    Hut { witch: bool },
    /// ---- fix12s-struct ---- 1.12 bbr.b 이글루 (틀 igloo/igloo_top·middle·bottom)
    Igloo,
}

#[derive(Clone, Debug)]
pub struct P {
    pub b: Base,
    /// aqn.c Width / Height / Depth / HPos
    pub width: i32,
    pub height: i32,
    pub depth: i32,
    pub hpos: i32,
    pub k: Kind,
    /// 마녀 오두막이 세운 마녀(wd) 자리 — 서버 몹 레인이 가져가 세운다 (aqn.d: x + 0.5, y, z + 0.5, onInitialSpawn)
    pub spawns: Vec<(i32, i32, i32)>,
    /// ---- fix12s-struct ---- 틀 엔티티 (이글루 지하실 주민·좀비 주민)
    pub ents: Vec<super::endcity::EntSpawn>,
}

impl Piece for P {
    fn base(&self) -> &Base {
        &self.b
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.b
    }
}

impl P {
    /// aqn.c(Random, x, y, z, w, h, d)
    #[allow(clippy::too_many_arguments)]
    fn new(r: &mut R, x: i32, y: i32, z: i32, width: i32, height: i32, depth: i32, k: Kind) -> P {
        let f = Facing::random(r);
        let bb = match f {
            Facing::North | Facing::South => BB::new(x, y, z, x + width - 1, y + height - 1, z + depth - 1),
            _ => BB::new(x, y, z, x + depth - 1, y + height - 1, z + width - 1),
        };
        P {
            b: Base::new(0, bb, Some(f)),
            width,
            height,
            depth,
            hpos: -1,
            k,
            spawns: Vec::new(),
            ents: Vec::new(),
        }
    }

    /// aqn.c.a(adm, aqe, int) — 상자 안 y=64 칸들의 평균 지면으로 올린다 (한 번만)
    fn avg_ground<W: WorldAccess>(&mut self, w: &mut W, sbb: &BB, off: i32) -> bool {
        if self.hpos >= 0 {
            return true;
        }
        let (mut j, mut k) = (0, 0);
        for z in self.b.bb.z0..=self.b.bb.z1 {
            for x in self.b.bb.x0..=self.b.bb.x1 {
                if sbb.contains(x, 64, z) {
                    // adm.r(pos).o() getTopSolidOrLiquidBlock, adm.t.i() getAverageGroundLevel (지상 64)
                    j += crate::feature::top_solid_or_liquid(w, x, z).max(64);
                    k += 1;
                }
            }
        }
        if k == 0 {
            return false;
        }
        self.hpos = j / k;
        let dy = self.hpos - self.b.bb.y0 + off;
        self.b.bb.offset(0, dy, 0);
        true
    }

    pub fn add_parts<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, sbb: &BB) -> bool {
        if matches!(self.k, Kind::Igloo) {
            return self.igloo(w, r, sbb);
        }
        if !matches!(self.k, Kind::Desert { .. }) && !self.avg_ground(w, sbb, 0) {
            return false;
        }
        let b = self.b.clone();
        let (sx, sz) = (self.width, self.depth);
        let _ = self.height;
        match &mut self.k {
            Kind::Desert { chests } => {
                b.fill(w, sbb, 0, -4, 0, sx - 1, 0, sz - 1, st(24, 0), st(24, 0), false);

                for i in 1..=9 {
                    b.fill(w, sbb, i, i, i, sx - 1 - i, i, sz - 1 - i, st(24, 0), st(24, 0), false);
                    b.fill(w, sbb, i + 1, i, i + 1, sx - 2 - i, i, sz - 2 - i, st(0, 0), st(0, 0), false);
                }

                for j2 in 0..sx {
                    for j in 0..sz {
                        let k = -5;
                        b.fill_down(w, st(24, 0), j2, k, j, sbb);
                    }
                }

                let k2 = b.meta(128, 3);
                let l2 = b.meta(128, 2);
                let i3 = b.meta(128, 0);
                let l = b.meta(128, 1);
                let i1 = 1;
                let j1 = 11;
                b.fill(w, sbb, 0, 0, 0, 4, 9, 4, st(24, 0), st(0, 0), false);
                b.fill(w, sbb, 1, 10, 1, 3, 10, 3, st(24, 0), st(24, 0), false);
                b.set(w, st(128, (k2) as u16), 2, 10, 0, sbb);
                b.set(w, st(128, (l2) as u16), 2, 10, 4, sbb);
                b.set(w, st(128, (i3) as u16), 0, 10, 2, sbb);
                b.set(w, st(128, (l) as u16), 4, 10, 2, sbb);
                b.fill(w, sbb, sx - 5, 0, 0, sx - 1, 9, 4, st(24, 0), st(0, 0), false);
                b.fill(w, sbb, sx - 4, 10, 1, sx - 2, 10, 3, st(24, 0), st(24, 0), false);
                b.set(w, st(128, (k2) as u16), sx - 3, 10, 0, sbb);
                b.set(w, st(128, (l2) as u16), sx - 3, 10, 4, sbb);
                b.set(w, st(128, (i3) as u16), sx - 5, 10, 2, sbb);
                b.set(w, st(128, (l) as u16), sx - 1, 10, 2, sbb);
                b.fill(w, sbb, 8, 0, 0, 12, 4, 4, st(24, 0), st(0, 0), false);
                b.fill(w, sbb, 9, 1, 0, 11, 3, 4, st(0, 0), st(0, 0), false);
                b.set(w, st(24, (2) as u16), 9, 1, 1, sbb);
                b.set(w, st(24, (2) as u16), 9, 2, 1, sbb);
                b.set(w, st(24, (2) as u16), 9, 3, 1, sbb);
                b.set(w, st(24, (2) as u16), 10, 3, 1, sbb);
                b.set(w, st(24, (2) as u16), 11, 3, 1, sbb);
                b.set(w, st(24, (2) as u16), 11, 2, 1, sbb);
                b.set(w, st(24, (2) as u16), 11, 1, 1, sbb);
                b.fill(w, sbb, 4, 1, 1, 8, 3, 3, st(24, 0), st(0, 0), false);
                b.fill(w, sbb, 4, 1, 2, 8, 2, 2, st(0, 0), st(0, 0), false);
                b.fill(w, sbb, 12, 1, 1, 16, 3, 3, st(24, 0), st(0, 0), false);
                b.fill(w, sbb, 12, 1, 2, 16, 2, 2, st(0, 0), st(0, 0), false);
                b.fill(w, sbb, 5, 4, 5, sx - 6, 4, sz - 6, st(24, 0), st(24, 0), false);
                b.fill(w, sbb, 9, 4, 9, 11, 4, 11, st(0, 0), st(0, 0), false);
                b.fill(w, sbb, 8, 1, 8, 8, 3, 8, st(24, (2) as u16), st(24, (2) as u16), false);
                b.fill(w, sbb, 12, 1, 8, 12, 3, 8, st(24, (2) as u16), st(24, (2) as u16), false);
                b.fill(w, sbb, 8, 1, 12, 8, 3, 12, st(24, (2) as u16), st(24, (2) as u16), false);
                b.fill(w, sbb, 12, 1, 12, 12, 3, 12, st(24, (2) as u16), st(24, (2) as u16), false);
                b.fill(w, sbb, 1, 1, 5, 4, 4, 11, st(24, 0), st(24, 0), false);
                b.fill(w, sbb, sx - 5, 1, 5, sx - 2, 4, 11, st(24, 0), st(24, 0), false);
                b.fill(w, sbb, 6, 7, 9, 6, 7, 11, st(24, 0), st(24, 0), false);
                b.fill(w, sbb, sx - 7, 7, 9, sx - 7, 7, 11, st(24, 0), st(24, 0), false);
                b.fill(w, sbb, 5, 5, 9, 5, 7, 11, st(24, (2) as u16), st(24, (2) as u16), false);
                b.fill(w, sbb, sx - 6, 5, 9, sx - 6, 7, 11, st(24, (2) as u16), st(24, (2) as u16), false);
                b.set(w, st(0, 0), 5, 5, 10, sbb);
                b.set(w, st(0, 0), 5, 6, 10, sbb);
                b.set(w, st(0, 0), 6, 6, 10, sbb);
                b.set(w, st(0, 0), sx - 6, 5, 10, sbb);
                b.set(w, st(0, 0), sx - 6, 6, 10, sbb);
                b.set(w, st(0, 0), sx - 7, 6, 10, sbb);
                b.fill(w, sbb, 2, 4, 4, 2, 6, 4, st(0, 0), st(0, 0), false);
                b.fill(w, sbb, sx - 3, 4, 4, sx - 3, 6, 4, st(0, 0), st(0, 0), false);
                b.set(w, st(128, (k2) as u16), 2, 4, 5, sbb);
                b.set(w, st(128, (k2) as u16), 2, 3, 4, sbb);
                b.set(w, st(128, (k2) as u16), sx - 3, 4, 5, sbb);
                b.set(w, st(128, (k2) as u16), sx - 3, 3, 4, sbb);
                b.fill(w, sbb, 1, 1, 3, 2, 2, 3, st(24, 0), st(24, 0), false);
                b.fill(w, sbb, sx - 3, 1, 3, sx - 2, 2, 3, st(24, 0), st(24, 0), false);
                // afi.bO.Q(): 계단 기본 상태는 북향 (메타 3)
                b.set(w, st(128, 3), 1, 1, 2, sbb);
                b.set(w, st(128, 3), sx - 2, 1, 2, sbb);
                b.set(w, st(44, (1) as u16), 1, 2, 2, sbb);
                b.set(w, st(44, (1) as u16), sx - 2, 2, 2, sbb);
                b.set(w, st(128, (l) as u16), 2, 1, 2, sbb);
                b.set(w, st(128, (i3) as u16), sx - 3, 1, 2, sbb);
                b.fill(w, sbb, 4, 3, 5, 4, 3, 18, st(24, 0), st(24, 0), false);
                b.fill(w, sbb, sx - 5, 3, 5, sx - 5, 3, 17, st(24, 0), st(24, 0), false);
                b.fill(w, sbb, 3, 1, 5, 4, 2, 16, st(0, 0), st(0, 0), false);
                b.fill(w, sbb, sx - 6, 1, 5, sx - 5, 2, 16, st(0, 0), st(0, 0), false);

                for k1 in (5..=17).step_by((2) as usize) {
                    b.set(w, st(24, (2) as u16), 4, 1, k1, sbb);
                    b.set(w, st(24, (1) as u16), 4, 2, k1, sbb);
                    b.set(w, st(24, (2) as u16), sx - 5, 1, k1, sbb);
                    b.set(w, st(24, (1) as u16), sx - 5, 2, k1, sbb);
                }

                b.set(w, st(159, (i1) as u16), 10, 0, 7, sbb);
                b.set(w, st(159, (i1) as u16), 10, 0, 8, sbb);
                b.set(w, st(159, (i1) as u16), 9, 0, 9, sbb);
                b.set(w, st(159, (i1) as u16), 11, 0, 9, sbb);
                b.set(w, st(159, (i1) as u16), 8, 0, 10, sbb);
                b.set(w, st(159, (i1) as u16), 12, 0, 10, sbb);
                b.set(w, st(159, (i1) as u16), 7, 0, 10, sbb);
                b.set(w, st(159, (i1) as u16), 13, 0, 10, sbb);
                b.set(w, st(159, (i1) as u16), 9, 0, 11, sbb);
                b.set(w, st(159, (i1) as u16), 11, 0, 11, sbb);
                b.set(w, st(159, (i1) as u16), 10, 0, 12, sbb);
                b.set(w, st(159, (i1) as u16), 10, 0, 13, sbb);
                b.set(w, st(159, (j1) as u16), 10, 0, 10, sbb);

                for j3 in (0..=sx - 1).step_by((sx - 1) as usize) {
                    b.set(w, st(24, (2) as u16), j3, 2, 1, sbb);
                    b.set(w, st(159, (i1) as u16), j3, 2, 2, sbb);
                    b.set(w, st(24, (2) as u16), j3, 2, 3, sbb);
                    b.set(w, st(24, (2) as u16), j3, 3, 1, sbb);
                    b.set(w, st(159, (i1) as u16), j3, 3, 2, sbb);
                    b.set(w, st(24, (2) as u16), j3, 3, 3, sbb);
                    b.set(w, st(159, (i1) as u16), j3, 4, 1, sbb);
                    b.set(w, st(24, (1) as u16), j3, 4, 2, sbb);
                    b.set(w, st(159, (i1) as u16), j3, 4, 3, sbb);
                    b.set(w, st(24, (2) as u16), j3, 5, 1, sbb);
                    b.set(w, st(159, (i1) as u16), j3, 5, 2, sbb);
                    b.set(w, st(24, (2) as u16), j3, 5, 3, sbb);
                    b.set(w, st(159, (i1) as u16), j3, 6, 1, sbb);
                    b.set(w, st(24, (1) as u16), j3, 6, 2, sbb);
                    b.set(w, st(159, (i1) as u16), j3, 6, 3, sbb);
                    b.set(w, st(159, (i1) as u16), j3, 7, 1, sbb);
                    b.set(w, st(159, (i1) as u16), j3, 7, 2, sbb);
                    b.set(w, st(159, (i1) as u16), j3, 7, 3, sbb);
                    b.set(w, st(24, (2) as u16), j3, 8, 1, sbb);
                    b.set(w, st(24, (2) as u16), j3, 8, 2, sbb);
                    b.set(w, st(24, (2) as u16), j3, 8, 3, sbb);
                }

                for k3 in (2..=sx - 3).step_by((sx - 3 - 2) as usize) {
                    b.set(w, st(24, (2) as u16), k3 - 1, 2, 0, sbb);
                    b.set(w, st(159, (i1) as u16), k3, 2, 0, sbb);
                    b.set(w, st(24, (2) as u16), k3 + 1, 2, 0, sbb);
                    b.set(w, st(24, (2) as u16), k3 - 1, 3, 0, sbb);
                    b.set(w, st(159, (i1) as u16), k3, 3, 0, sbb);
                    b.set(w, st(24, (2) as u16), k3 + 1, 3, 0, sbb);
                    b.set(w, st(159, (i1) as u16), k3 - 1, 4, 0, sbb);
                    b.set(w, st(24, (1) as u16), k3, 4, 0, sbb);
                    b.set(w, st(159, (i1) as u16), k3 + 1, 4, 0, sbb);
                    b.set(w, st(24, (2) as u16), k3 - 1, 5, 0, sbb);
                    b.set(w, st(159, (i1) as u16), k3, 5, 0, sbb);
                    b.set(w, st(24, (2) as u16), k3 + 1, 5, 0, sbb);
                    b.set(w, st(159, (i1) as u16), k3 - 1, 6, 0, sbb);
                    b.set(w, st(24, (1) as u16), k3, 6, 0, sbb);
                    b.set(w, st(159, (i1) as u16), k3 + 1, 6, 0, sbb);
                    b.set(w, st(159, (i1) as u16), k3 - 1, 7, 0, sbb);
                    b.set(w, st(159, (i1) as u16), k3, 7, 0, sbb);
                    b.set(w, st(159, (i1) as u16), k3 + 1, 7, 0, sbb);
                    b.set(w, st(24, (2) as u16), k3 - 1, 8, 0, sbb);
                    b.set(w, st(24, (2) as u16), k3, 8, 0, sbb);
                    b.set(w, st(24, (2) as u16), k3 + 1, 8, 0, sbb);
                }

                b.fill(w, sbb, 8, 4, 0, 12, 6, 0, st(24, (2) as u16), st(24, (2) as u16), false);
                b.set(w, st(0, 0), 8, 6, 0, sbb);
                b.set(w, st(0, 0), 12, 6, 0, sbb);
                b.set(w, st(159, (i1) as u16), 9, 5, 0, sbb);
                b.set(w, st(24, (1) as u16), 10, 5, 0, sbb);
                b.set(w, st(159, (i1) as u16), 11, 5, 0, sbb);
                b.fill(w, sbb, 8, -14, 8, 12, -11, 12, st(24, (2) as u16), st(24, (2) as u16), false);
                b.fill(w, sbb, 8, -10, 8, 12, -10, 12, st(24, (1) as u16), st(24, (1) as u16), false);
                b.fill(w, sbb, 8, -9, 8, 12, -9, 12, st(24, (2) as u16), st(24, (2) as u16), false);
                b.fill(w, sbb, 8, -8, 8, 12, -1, 12, st(24, 0), st(24, 0), false);
                b.fill(w, sbb, 9, -11, 9, 11, -1, 11, st(0, 0), st(0, 0), false);
                b.set(w, st(70, 0), 10, -11, 10, sbb);
                b.fill(w, sbb, 9, -13, 9, 11, -13, 11, st(46, 0), st(0, 0), false);
                b.set(w, st(0, 0), 8, -11, 10, sbb);
                b.set(w, st(0, 0), 8, -10, 10, sbb);
                b.set(w, st(24, (1) as u16), 7, -10, 10, sbb);
                b.set(w, st(24, (2) as u16), 7, -11, 10, sbb);
                b.set(w, st(0, 0), 12, -11, 10, sbb);
                b.set(w, st(0, 0), 12, -10, 10, sbb);
                b.set(w, st(24, (1) as u16), 13, -10, 10, sbb);
                b.set(w, st(24, (2) as u16), 13, -11, 10, sbb);
                b.set(w, st(0, 0), 10, -11, 8, sbb);
                b.set(w, st(0, 0), 10, -10, 8, sbb);
                b.set(w, st(24, (1) as u16), 10, -10, 7, sbb);
                b.set(w, st(24, (2) as u16), 10, -11, 7, sbb);
                b.set(w, st(0, 0), 10, -11, 12, sbb);
                b.set(w, st(0, 0), 10, -10, 12, sbb);
                b.set(w, st(24, (1) as u16), 10, -10, 13, sbb);
                b.set(w, st(24, (2) as u16), 10, -11, 13, sbb);

                for f in [Facing::North, Facing::East, Facing::South, Facing::West] {
                    let h = f.horizontal_index() as usize;
                    if !chests[h] {
                        let l1 = f.dx() * 2;
                        let i2 = f.dz() * 2;
                        let list = with_book(r);
                        let n = 2 + r.next_int_n(5);
                        chests[h] = b.chest(w, sbb, r, 10 + l1, -11, 10 + i2, &list, n);
                    }
                }

                return true;
            }
            Kind::Jungle { main, hidden, trap1, trap2 } => {
                let arrows = loot_list(&ARROWS);
                let i = b.meta(67, 3);
                let j = b.meta(67, 2);
                let k = b.meta(67, 0);
                let l = b.meta(67, 1);
                b.fill_random(w, sbb, 0, -4, 0, sx - 1, 0, sz - 1, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 2, 1, 2, 9, 2, 2, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 2, 1, 12, 9, 2, 12, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 2, 1, 3, 2, 2, 11, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 9, 1, 3, 9, 2, 11, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 1, 3, 1, 10, 6, 1, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 1, 3, 13, 10, 6, 13, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 1, 3, 2, 1, 6, 12, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 10, 3, 2, 10, 6, 12, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 2, 3, 2, 9, 3, 12, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 2, 6, 2, 9, 6, 12, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 3, 7, 3, 8, 7, 11, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 4, 8, 4, 7, 8, 10, false, r, &mut jungle_stone);
                b.fill_air(w, sbb, 3, 1, 3, 8, 2, 11);
                b.fill_air(w, sbb, 4, 3, 6, 7, 3, 9);
                b.fill_air(w, sbb, 2, 4, 2, 9, 5, 12);
                b.fill_air(w, sbb, 4, 6, 5, 7, 6, 9);
                b.fill_air(w, sbb, 5, 7, 6, 6, 7, 8);
                b.fill_air(w, sbb, 5, 1, 2, 6, 2, 2);
                b.fill_air(w, sbb, 5, 2, 12, 6, 2, 12);
                b.fill_air(w, sbb, 5, 5, 1, 6, 5, 1);
                b.fill_air(w, sbb, 5, 5, 13, 6, 5, 13);
                b.set(w, st(0, 0), 1, 5, 5, sbb);
                b.set(w, st(0, 0), 10, 5, 5, sbb);
                b.set(w, st(0, 0), 1, 5, 9, sbb);
                b.set(w, st(0, 0), 10, 5, 9, sbb);

                for i1 in (0..=14).step_by((14) as usize) {
                    b.fill_random(w, sbb, 2, 4, i1, 2, 5, i1, false, r, &mut jungle_stone);
                    b.fill_random(w, sbb, 4, 4, i1, 4, 5, i1, false, r, &mut jungle_stone);
                    b.fill_random(w, sbb, 7, 4, i1, 7, 5, i1, false, r, &mut jungle_stone);
                    b.fill_random(w, sbb, 9, 4, i1, 9, 5, i1, false, r, &mut jungle_stone);
                }

                b.fill_random(w, sbb, 5, 6, 0, 6, 6, 0, false, r, &mut jungle_stone);

                for k1 in (0..=11).step_by((11) as usize) {
                    for j1 in (2..=12).step_by((2) as usize) {
                        b.fill_random(w, sbb, k1, 4, j1, k1, 5, j1, false, r, &mut jungle_stone);
                    }

                    b.fill_random(w, sbb, k1, 6, 5, k1, 6, 5, false, r, &mut jungle_stone);
                    b.fill_random(w, sbb, k1, 6, 9, k1, 6, 9, false, r, &mut jungle_stone);
                }

                b.fill_random(w, sbb, 2, 7, 2, 2, 9, 2, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 9, 7, 2, 9, 9, 2, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 2, 7, 12, 2, 9, 12, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 9, 7, 12, 9, 9, 12, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 4, 9, 4, 4, 9, 4, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 7, 9, 4, 7, 9, 4, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 4, 9, 10, 4, 9, 10, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 7, 9, 10, 7, 9, 10, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 5, 9, 7, 6, 9, 7, false, r, &mut jungle_stone);
                b.set(w, st(67, (i) as u16), 5, 9, 6, sbb);
                b.set(w, st(67, (i) as u16), 6, 9, 6, sbb);
                b.set(w, st(67, (j) as u16), 5, 9, 8, sbb);
                b.set(w, st(67, (j) as u16), 6, 9, 8, sbb);
                b.set(w, st(67, (i) as u16), 4, 0, 0, sbb);
                b.set(w, st(67, (i) as u16), 5, 0, 0, sbb);
                b.set(w, st(67, (i) as u16), 6, 0, 0, sbb);
                b.set(w, st(67, (i) as u16), 7, 0, 0, sbb);
                b.set(w, st(67, (i) as u16), 4, 1, 8, sbb);
                b.set(w, st(67, (i) as u16), 4, 2, 9, sbb);
                b.set(w, st(67, (i) as u16), 4, 3, 10, sbb);
                b.set(w, st(67, (i) as u16), 7, 1, 8, sbb);
                b.set(w, st(67, (i) as u16), 7, 2, 9, sbb);
                b.set(w, st(67, (i) as u16), 7, 3, 10, sbb);
                b.fill_random(w, sbb, 4, 1, 9, 4, 1, 9, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 7, 1, 9, 7, 1, 9, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 4, 1, 10, 7, 2, 10, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 5, 4, 5, 6, 4, 5, false, r, &mut jungle_stone);
                b.set(w, st(67, (k) as u16), 4, 4, 5, sbb);
                b.set(w, st(67, (l) as u16), 7, 4, 5, sbb);

                for l1 in 0..4 {
                    b.set(w, st(67, (j) as u16), 5, 0 - l1, 6 + l1, sbb);
                    b.set(w, st(67, (j) as u16), 6, 0 - l1, 6 + l1, sbb);
                    b.fill_air(w, sbb, 5, 0 - l1, 7 + l1, 6, 0 - l1, 9 + l1);
                }

                b.fill_air(w, sbb, 1, -3, 12, 10, -1, 13);
                b.fill_air(w, sbb, 1, -3, 1, 3, -1, 13);
                b.fill_air(w, sbb, 1, -3, 1, 9, -1, 5);

                for i2 in (1..=13).step_by((2) as usize) {
                    b.fill_random(w, sbb, 1, -3, i2, 1, -2, i2, false, r, &mut jungle_stone);
                }

                for j2 in (2..=12).step_by((2) as usize) {
                    b.fill_random(w, sbb, 1, -1, j2, 3, -1, j2, false, r, &mut jungle_stone);
                }

                b.fill_random(w, sbb, 2, -2, 1, 5, -2, 1, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 7, -2, 1, 9, -2, 1, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 6, -3, 1, 6, -3, 1, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 6, -1, 1, 6, -1, 1, false, r, &mut jungle_stone);
                b.set(w, st(131, (b.meta(131, 3) | 4) as u16), 1, -3, 8, sbb);
                b.set(w, st(131, (b.meta(131, 1) | 4) as u16), 4, -3, 8, sbb);
                b.set(w, st(132, 4), 2, -3, 8, sbb);
                b.set(w, st(132, 4), 3, -3, 8, sbb);
                b.set(w, st(55, 0), 5, -3, 7, sbb);
                b.set(w, st(55, 0), 5, -3, 6, sbb);
                b.set(w, st(55, 0), 5, -3, 5, sbb);
                b.set(w, st(55, 0), 5, -3, 4, sbb);
                b.set(w, st(55, 0), 5, -3, 3, sbb);
                b.set(w, st(55, 0), 5, -3, 2, sbb);
                b.set(w, st(55, 0), 5, -3, 1, sbb);
                b.set(w, st(55, 0), 4, -3, 1, sbb);
                b.set(w, st(48, 0), 3, -3, 1, sbb);
                if !*trap1 {
                    *trap1 = b.dispenser(w, sbb, r, 3, -2, 1, 2, &arrows, 2);
                }

                b.set(w, st(106, (15) as u16), 3, -2, 2, sbb);
                b.set(w, st(131, (b.meta(131, 2) | 4) as u16), 7, -3, 1, sbb);
                b.set(w, st(131, (b.meta(131, 0) | 4) as u16), 7, -3, 5, sbb);
                b.set(w, st(132, 4), 7, -3, 2, sbb);
                b.set(w, st(132, 4), 7, -3, 3, sbb);
                b.set(w, st(132, 4), 7, -3, 4, sbb);
                b.set(w, st(55, 0), 8, -3, 6, sbb);
                b.set(w, st(55, 0), 9, -3, 6, sbb);
                b.set(w, st(55, 0), 9, -3, 5, sbb);
                b.set(w, st(48, 0), 9, -3, 4, sbb);
                b.set(w, st(55, 0), 9, -2, 4, sbb);
                if !*trap2 {
                    *trap2 = b.dispenser(w, sbb, r, 9, -2, 3, 4, &arrows, 2);
                }

                b.set(w, st(106, (15) as u16), 8, -1, 3, sbb);
                b.set(w, st(106, (15) as u16), 8, -2, 3, sbb);
                if !*main {
                    let list = with_book(r);
                    let n = 2 + r.next_int_n(5);
                    *main = b.chest(w, sbb, r, 8, -3, 3, &list, n);
                }

                b.set(w, st(48, 0), 9, -3, 2, sbb);
                b.set(w, st(48, 0), 8, -3, 1, sbb);
                b.set(w, st(48, 0), 4, -3, 5, sbb);
                b.set(w, st(48, 0), 5, -2, 5, sbb);
                b.set(w, st(48, 0), 5, -1, 5, sbb);
                b.set(w, st(48, 0), 6, -3, 5, sbb);
                b.set(w, st(48, 0), 7, -2, 5, sbb);
                b.set(w, st(48, 0), 7, -1, 5, sbb);
                b.set(w, st(48, 0), 8, -3, 5, sbb);
                b.fill_random(w, sbb, 9, -1, 1, 9, -1, 5, false, r, &mut jungle_stone);
                b.fill_air(w, sbb, 8, -3, 8, 10, -1, 10);
                b.set(w, st(98, 3), 8, -2, 11, sbb);
                b.set(w, st(98, 3), 9, -2, 11, sbb);
                b.set(w, st(98, 3), 10, -2, 11, sbb);
                b.set(w, st(69, lever_meta(b.meta(69, 2))), 8, -2, 12, sbb);
                b.set(w, st(69, lever_meta(b.meta(69, 2))), 9, -2, 12, sbb);
                b.set(w, st(69, lever_meta(b.meta(69, 2))), 10, -2, 12, sbb);
                b.fill_random(w, sbb, 8, -3, 8, 8, -3, 10, false, r, &mut jungle_stone);
                b.fill_random(w, sbb, 10, -3, 8, 10, -3, 10, false, r, &mut jungle_stone);
                b.set(w, st(48, 0), 10, -2, 9, sbb);
                b.set(w, st(55, 0), 8, -2, 9, sbb);
                b.set(w, st(55, 0), 8, -2, 10, sbb);
                b.set(w, st(55, 0), 10, -1, 9, sbb);
                b.set(w, st(29, (1) as u16), 9, -2, 8, sbb);
                b.set(w, st(29, (b.meta(29, 4)) as u16), 10, -2, 8, sbb);
                b.set(w, st(29, (b.meta(29, 4)) as u16), 10, -1, 8, sbb);
                b.set(w, st(93, (b.meta(93, 2)) as u16), 10, -2, 10, sbb);
                if !*hidden {
                    let list = with_book(r);
                    let n = 2 + r.next_int_n(5);
                    *hidden = b.chest(w, sbb, r, 9, -3, 10, &list, n);
                }

                return true;
            }
            Kind::Hut { witch } => {
                b.fill(w, sbb, 1, 1, 1, 5, 1, 7, st(5, 1), st(5, 1), false);
                b.fill(w, sbb, 1, 4, 2, 5, 4, 7, st(5, 1), st(5, 1), false);
                b.fill(w, sbb, 2, 1, 0, 4, 1, 0, st(5, 1), st(5, 1), false);
                b.fill(w, sbb, 2, 2, 2, 3, 3, 2, st(5, 1), st(5, 1), false);
                b.fill(w, sbb, 1, 2, 3, 1, 3, 6, st(5, 1), st(5, 1), false);
                b.fill(w, sbb, 5, 2, 3, 5, 3, 6, st(5, 1), st(5, 1), false);
                b.fill(w, sbb, 2, 2, 7, 4, 3, 7, st(5, 1), st(5, 1), false);
                b.fill(w, sbb, 1, 0, 2, 1, 3, 2, st(17, 0), st(17, 0), false);
                b.fill(w, sbb, 5, 0, 2, 5, 3, 2, st(17, 0), st(17, 0), false);
                b.fill(w, sbb, 1, 0, 7, 1, 3, 7, st(17, 0), st(17, 0), false);
                b.fill(w, sbb, 5, 0, 7, 5, 3, 7, st(17, 0), st(17, 0), false);
                b.set(w, st(85, 0), 2, 3, 2, sbb);
                b.set(w, st(85, 0), 3, 3, 7, sbb);
                b.set(w, st(0, 0), 1, 3, 4, sbb);
                b.set(w, st(0, 0), 5, 3, 4, sbb);
                b.set(w, st(0, 0), 5, 3, 5, sbb);
                b.set(w, st(140, 0), 1, 3, 5, sbb);
                b.set(w, st(58, 0), 3, 2, 6, sbb);
                b.set(w, st(118, 0), 4, 2, 6, sbb);
                b.set(w, st(85, 0), 1, 2, 1, sbb);
                b.set(w, st(85, 0), 5, 2, 1, sbb);
                let i = b.meta(53, 3);
                let j = b.meta(53, 1);
                let k = b.meta(53, 0);
                let l = b.meta(53, 2);
                b.fill(w, sbb, 0, 4, 1, 6, 4, 1, st(134, (i) as u16), st(134, (i) as u16), false);
                b.fill(w, sbb, 0, 4, 2, 0, 4, 7, st(134, (k) as u16), st(134, (k) as u16), false);
                b.fill(w, sbb, 6, 4, 2, 6, 4, 7, st(134, (j) as u16), st(134, (j) as u16), false);
                b.fill(w, sbb, 0, 4, 8, 6, 4, 8, st(134, (l) as u16), st(134, (l) as u16), false);

                for i1 in (2..=7).step_by((5) as usize) {
                    for j1 in (1..=5).step_by((4) as usize) {
                        b.fill_down(w, st(17, 0), j1, -1, i1, sbb);
                    }
                }

                // 마녀(wd) 엔티티: 정품은 여기서 소환 (rand 안 씀). 엔티티 저장은 이 생성기 밖 — 칸 표시만 맞춘다
                if !*witch {
                    let (l1, i2, k1) = (b.wx(2, 5), b.wy(2), b.wz(2, 5));
                    if sbb.contains(l1, i2, k1) {
                        *witch = true;
                        self.spawns.push((l1, i2, k1));
                    }
                }

                return true;
            }
            Kind::Igloo => true,
        }
    }
}

impl P {
    /// ---- fix12s-struct ---- bbr.b.a(amu, Random, bbg) 이글루. 정품은 틀마다 a(amu, et, bch) addBlocksToWorldChunk 를 불러
    /// 설정의 상자를 chunk(null) 로 지운다 → 장식 상자 밖까지 통째로 놓는다 (그대로 옮김)
    fn igloo<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, sbb: &BB) -> bool {
        use super::template::{self, Place, Rot, Template};
        if !self.avg_ground(w, sbb, -1) {
            return false;
        }
        let bb = self.b.bb;
        let pos = (bb.x0, bb.y0, bb.z0);
        let rot = Rot::random(r);
        let place = Place { rot, replaced: Some(template::STRUCTURE_VOID), bb: None, ..Default::default() };
        let (Some(top), Some(mid), Some(bot)) = (template::get("igloo/igloo_top"), template::get("igloo/igloo_middle"), template::get("igloo/igloo_bottom")) else {
            return true;
        };
        let add = |a: (i32, i32, i32), b: (i32, i32, i32)| (a.0 + b.0, a.1 + b.1, a.2 + b.2);
        top.place(w, pos, &place, None);
        if r.next_double() < 0.5 {
            let n = r.next_int_n(8) + 4;
            for j in 0..n {
                let off = Template::connected(&place, (3, -1 - j * 3, 5), &place, (1, 2, 1));
                mid.place(w, add(pos, off), &place, None);
            }
            let p2 = add(pos, Template::connected(&place, (3, -1 - n * 3, 5), &place, (3, 5, 7)));
            let ents = bot.place(w, p2, &place, None);
            for (dp, name) in bot.data_blocks(p2, &place) {
                if name == "chest" {
                    w.set_block(dp.0, dp.1, dp.2, AIR);
                    let c = (dp.0, dp.1 - 1, dp.2);
                    if id_of(w.get_block(c.0, c.1, c.2)) == CHEST {
                        // avl.a(bfn.n chests/igloo_chest, nextLong)
                        w.set_tile(c.0, c.1, c.2, super::endcity::loot_chest(c, "minecraft:chests/igloo_chest", r.next_long()));
                    }
                }
            }
            for e in ents {
                let id = e.nbt.get("id").and_then(template::Nbt::str).unwrap_or("").to_string();
                self.ents.push(super::endcity::EntSpawn { id, x: e.x, y: e.y, z: e.z, yaw: e.yaw, pitch: e.pitch, nbt: e.nbt });
            }
        } else {
            // bcj.a(bch, et) transformedBlockPos(3,0,5) 에 눈 블록 (aox.aJ)
            let p = add(pos, template::transform_pos((3, 0, 5), place.mirror, place.rot));
            w.set_block(p.0, p.1, p.2, st(80, 0));
        }
        true
    }
}

/// aqm MapGenScatteredFeature — 거리 32, 최소 간격 8
pub struct MapGen {
    pub starts: JavaMap<Start<P>>,
    pub distance: i32,
    pub min_spacing: i32,
    /// 마녀 자리 (take_spawns 로 꺼낸다)
    pub spawns: Vec<(i32, i32, i32)>,
    /// ---- fix12s-struct ---- 1.12 bbq: 목록에 얼음 평원(12)·차가운 타이가(30) → 이글루
    pub v112: bool,
    pub ents: Vec<super::endcity::EntSpawn>,
}

impl Default for MapGen {
    fn default() -> Self {
        MapGen {
            starts: JavaMap::default(),
            distance: 32,
            min_spacing: 8,
            spawns: Vec::new(),
            v112: false,
            ents: Vec::new(),
        }
    }
}

/// aqm.d — 사막 2, 사막 언덕 17, 정글 21, 정글 언덕 22, 늪 6
const BIOMES: [u8; 5] = [2, 17, 21, 22, 6];

impl MapGen {
    /// aqm.a(int,int) canSpawnStructureAtCoords
    pub(crate) fn can_spawn(&self, seed: i64, i: i32, j: i32, biome: &mut dyn FnMut(i32, i32) -> u8) -> bool {
        let (k, l) = (i, j);
        let (mut i, mut j) = (i, j);
        if i < 0 {
            i -= self.distance - 1;
        }
        if j < 0 {
            j -= self.distance - 1;
        }
        let mut i1 = i / self.distance;
        let mut j1 = j / self.distance;
        // adm.a(int,int,int) setRandomSeed
        let mut r = R::new(
            (i1 as i64)
                .wrapping_mul(341873128712)
                .wrapping_add((j1 as i64).wrapping_mul(132897987541))
                .wrapping_add(seed)
                .wrapping_add(14357617),
        );
        i1 *= self.distance;
        j1 *= self.distance;
        i1 += r.next_int_n(self.distance - self.min_spacing);
        j1 += r.next_int_n(self.distance - self.min_spacing);
        k == i1 && l == j1 && {
            let b = biome(k * 16 + 8, l * 16 + 8);
            BIOMES.contains(&b) || (self.v112 && (b == 12 || b == 30))
        }
    }

    /// aqq.a recursiveGenerate
    pub fn recursive(&mut self, r: &mut R, seed: i64, i: i32, j: i32, biome: &mut dyn FnMut(i32, i32) -> u8) {
        let key = chunk_key(i, j);
        if self.starts.contains(key) {
            return;
        }
        r.next_int();
        if self.can_spawn(seed, i, j, biome) {
            // aqm.a 시작점: 그 칸 바이옴으로 종류
            let mut s = Start::new(i, j);
            let (x, z) = (i * 16, j * 16);
            match biome(x + 8, z + 8) {
                21 | 22 => s.pieces.push(P::new(
                    r,
                    x,
                    64,
                    z,
                    12,
                    10,
                    15,
                    Kind::Jungle {
                        main: false,
                        hidden: false,
                        trap1: false,
                        trap2: false,
                    },
                )),
                6 => s.pieces.push(P::new(r, x, 64, z, 7, 7, 9, Kind::Hut { witch: false })),
                2 | 17 => s.pieces.push(P::new(r, x, 64, z, 21, 15, 21, Kind::Desert { chests: [false; 4] })),
                // ---- fix12s-struct ---- bbq.a.<init>: anm.n·anm.F → bbr.b(Random, x, z) = c(Random, x, 64, z, 7, 5, 8)
                12 | 30 if self.v112 => s.pieces.push(P::new(r, x, 64, z, 7, 5, 8, Kind::Igloo)),
                _ => {}
            }
            s.update_bb();
            self.starts.insert(key, s);
        }
    }

    /// aqq.a(adm, Random, adg) generateStructure
    pub fn generate<W: WorldAccess>(&mut self, w: &mut W, r: &mut R, cx: i32, cz: i32) -> bool {
        let sbb = chunk_box(cx, cz);
        let mut any = false;
        for i in self.starts.order() {
            let s = self.starts.get_mut_at(i);
            if s.valid && s.bb.intersects_xz(sbb.x0, sbb.z0, sbb.x1, sbb.z1) {
                let mut got = Vec::new();
                let mut ents = Vec::new();
                s.pieces.retain_mut(|p| {
                    let keep = !p.b.bb.intersects(&sbb) || p.add_parts(w, r, &sbb);
                    got.append(&mut p.spawns);
                    ents.append(&mut p.ents);
                    keep
                });
                self.spawns.append(&mut got);
                self.ents.append(&mut ents);
                any = true;
            }
        }
        any
    }

    pub fn take_spawns(&mut self) -> Vec<(i32, i32, i32)> {
        std::mem::take(&mut self.spawns)
    }

    /// aqm.a(cj): aqq.c(cj) — 상자가 그 칸을 품고 조각 하나가 품는 첫 시작점의 첫 조각이 마녀 오두막(aqn.d) 인가
    pub fn inside_hut(&self, x: i32, y: i32, z: i32) -> bool {
        for i in self.starts.order() {
            let s = self.starts.get_at(i);
            if s.valid && s.bb.contains(x, y, z) && s.pieces.iter().any(|p| p.b.bb.contains(x, y, z)) {
                return matches!(s.pieces.first().map(|p| &p.k), Some(Kind::Hut { .. }));
            }
        }
        false
    }
}

#[cfg(test)]
mod hut_tests {
    use super::*;
    use crate::memworld::MemWorld;
    use crate::Chunk;

    fn ground(cx: i32, cz: i32) -> Chunk {
        let mut c = Chunk { blocks: Box::new([0; 16 * 256 * 16]), biomes: [6; 256], heightmap: [0; 256] };
        for y in 0..63usize {
            for i in 0..256usize {
                c.blocks[(y << 8) | i] = 1 << 4;
            }
        }
        let _ = (cx, cz);
        c.recompute_heightmap();
        c
    }

    /// aqm 늪 시작점 → aqn.d 가 마녀 자리를 남기고, aqm.a(cj) 는 그 상자 안에서만 참
    #[test]
    fn swamp_hut_spawns_witch_and_marks_inside() {
        let seed = 12345i64;
        let mut g = MapGen::default();
        let mut r = R::new(seed);
        let mut biome = |_: i32, _: i32| 6u8;
        let mut found = None;
        'outer: for i in 0..64 {
            for j in 0..64 {
                g.recursive(&mut r, seed, i, j, &mut biome);
                if g.starts.len() > 0 {
                    found = Some((i, j));
                    break 'outer;
                }
            }
        }
        let (i, j) = found.expect("늪 오두막 시작점");
        let mut w = MemWorld::new();
        for cx in i - 1..=i + 1 {
            for cz in j - 1..=j + 1 {
                w.insert(cx, cz, ground(cx, cz));
            }
        }
        for cx in i - 1..=i + 1 {
            for cz in j - 1..=j + 1 {
                let mut r2 = R::new(seed ^ ((cx as i64) << 8) ^ cz as i64);
                g.generate(&mut w, &mut r2, cx, cz);
            }
        }
        let spawns = g.take_spawns();
        assert_eq!(spawns.len(), 1, "마녀 한 마리 {spawns:?}");
        let (x, y, z) = spawns[0];
        assert!(g.inside_hut(x, y, z));
        assert!(!g.inside_hut(x + 40, y, z));
        assert!(g.take_spawns().is_empty(), "두 번 세우지 않음");
    }
}
