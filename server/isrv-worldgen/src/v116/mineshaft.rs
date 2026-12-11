//! 1.16.5 폐광 — 정품 ckb MineshaftFeature ($a MineShaftStart · $b Type) · crh MineShaftPieces
//! ($a Corridor · $b Crossing · $d Room · $e Stairs · $c 공통: 판자·울타리 종류, isSupportingBox).
//!
//! 정품과 다른 점 (미확인):
//! - 상자 수레(bhq MinecartChest)는 엔티티라 만들지 않는다 — 노획표 씨앗 nextLong 만 정품처럼 쓴다.
//! - 액체 틱 예약이 없다 (cru.a placeBlock 의 getLiquidTicks).

use super::piece::{collides, Base, Bb, Dir, Piece, StartRec};
use super::states::{self, S};
use super::terrain::Terrain;
use super::{Ctx, Tile, R};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MType {
    Normal,
    Mesa,
}

#[derive(Clone, Debug)]
pub enum Kind {
    /// crh.a — hr(레일) · sc(거미 굴) · hps(생성기 놓음) · Num(마디 수)
    Corridor { rails: bool, spider: bool, placed_spider: bool, num: i32 },
    /// crh.b — D(방향) · tf(두 층)
    Crossing { dir: Option<Dir>, two: bool },
    /// crh.d — 입구들
    Room { entrances: Vec<Bb> },
    /// crh.e
    Stairs,
}

#[derive(Clone, Debug)]
pub struct MPiece {
    pub base: Base,
    pub ty: MType,
    pub kind: Kind,
}

fn cave_air() -> S {
    states::st("cave_air")
}

impl MPiece {
    /// crh.c.a() 판자
    fn planks(&self) -> S {
        states::st(if self.ty == MType::Mesa { "dark_oak_planks" } else { "oak_planks" })
    }
    /// crh.c.b() 울타리
    fn fence(&self) -> S {
        states::st(if self.ty == MType::Mesa { "dark_oak_fence" } else { "oak_fence" })
    }
    pub fn shift(&mut self, dx: i32, dy: i32, dz: i32) {
        self.base.bb.shift(dx, dy, dz);
        if let Kind::Room { entrances } = &mut self.kind {
            for e in entrances {
                e.shift(dx, dy, dz);
            }
        }
    }
    /// crh.c.a(brc, cra, x0, x1, y, z) isSupportingBox — 위 칸이 모두 공기가 아님
    fn supporting(&self, c: &Ctx, cbb: &Bb, x0: i32, x1: i32, y: i32, z: i32) -> bool {
        for x in x0..=x1 {
            if states::is_air(self.base.block(c, x, y + 1, z, cbb)) {
                return false;
            }
        }
        true
    }

    pub fn place(&mut self, c: &mut Ctx, r: &mut R, cbb: &Bb) -> bool {
        if self.base.edges_liquid(c, cbb) {
            return false;
        }
        match self.kind.clone() {
            Kind::Corridor { rails, spider, placed_spider, num } => {
                let placed = self.corridor(c, r, cbb, rails, spider, placed_spider, num);
                if let Kind::Corridor { placed_spider: p, .. } = &mut self.kind {
                    *p = placed;
                }
            }
            Kind::Crossing { two, .. } => self.crossing(c, cbb, two),
            Kind::Room { entrances } => self.room(c, cbb, &entrances),
            Kind::Stairs => self.stairs(c, cbb),
        }
        true
    }

    /// crh.a.a(bsr,…) postProcess — 돌려주는 값은 hasPlacedSpider
    #[allow(clippy::too_many_arguments)]
    fn corridor(&self, c: &mut Ctx, r: &mut R, cbb: &Bb, rails: bool, spider: bool, mut placed: bool, num: i32) -> bool {
        let b = &self.base;
        let ca = cave_air();
        let len = num * 5 - 1;
        let planks = self.planks();
        b.gen_box(c, cbb, 0, 0, 0, 2, 1, len, ca, ca, false);
        b.maybe_box(c, cbb, r, 0.8, 0, 2, 0, 2, 2, len, ca, ca, false, false);
        let web = states::st("cobweb");
        if spider {
            b.maybe_box(c, cbb, r, 0.6, 0, 0, 0, 2, 1, len, web, ca, false, true);
        }
        for i in 0..num {
            let z = 2 + i * 5;
            self.support(c, cbb, 0, 0, z, 2, 2, r);
            self.web(c, cbb, r, 0.1, 0, 2, z - 1);
            self.web(c, cbb, r, 0.1, 2, 2, z - 1);
            self.web(c, cbb, r, 0.1, 0, 2, z + 1);
            self.web(c, cbb, r, 0.1, 2, 2, z + 1);
            self.web(c, cbb, r, 0.05, 0, 2, z - 2);
            self.web(c, cbb, r, 0.05, 2, 2, z - 2);
            self.web(c, cbb, r, 0.05, 0, 2, z + 2);
            self.web(c, cbb, r, 0.05, 2, 2, z + 2);
            if r.next_int(100) == 0 {
                self.cart(c, cbb, r, 2, 0, z - 1);
            }
            if r.next_int(100) == 0 {
                self.cart(c, cbb, r, 0, 0, z + 1);
            }
            if !spider || placed {
                continue;
            }
            let wy = b.wy(0);
            let zz = z - 1 + r.next_int(3);
            let (wx, wz) = (b.wx(1, zz), b.wz(1, zz));
            if !cbb.has(wx, wy, wz) || !b.interior(c, 1, 0, zz, cbb) {
                continue;
            }
            placed = true;
            // bsr.a(fx, spawner, 2) — placeBlock 아님 (회전·표시 없음)
            c.set(wx, wy, wz, states::st("spawner"));
            c.reg.add_tile(Tile { x: wx, y: wy, z: wz, id: "mob_spawner", loot: None, spawner: Some("minecraft:cave_spider") });
        }
        for x in 0..=2 {
            for z in 0..=len {
                let s = b.block(c, x, -1, z, cbb);
                if states::is_air(s) && b.interior(c, x, -1, z, cbb) {
                    b.put(c, planks, x, -1, z, cbb);
                }
            }
        }
        if rails {
            let rail = states::with(states::st("rail"), "shape", "north_south");
            for z in 0..=len {
                let s = b.block(c, 1, -1, z, cbb);
                if !states::is_air(s) && states::solid_render(s) {
                    let f = if b.interior(c, 1, 0, z, cbb) { 0.7 } else { 0.9 };
                    b.maybe(c, cbb, r, f, 1, 0, z, rail);
                }
            }
        }
        placed
    }

    /// crh.a.a(bsr, cra, Random, x, y, z, vk) createChest → 레일 + 상자 수레 (수레 엔티티는 안 만듦, nextLong 만)
    fn cart(&self, c: &mut Ctx, cbb: &Bb, r: &mut R, x: i32, y: i32, z: i32) -> bool {
        let b = &self.base;
        let (wx, wy, wz) = b.world(x, y, z);
        if cbb.has(wx, wy, wz) && states::is_air(c.get(wx, wy, wz)) && !states::is_air(c.get(wx, wy - 1, wz)) {
            let shape = if r.next_bool() { "north_south" } else { "east_west" };
            let rail = states::with(states::st("rail"), "shape", shape);
            b.put(c, rail, x, y, z, cbb);
            // bhq(MinecartChest).a(chests/abandoned_mineshaft, random.nextLong()) — 엔티티 없음 (미확인: 몹·엔티티 레인 몫)
            r.next_long();
            true
        } else {
            false
        }
    }

    /// crh.a.a(bsr, cra, x0, y0, z, y1, x1, Random) placeSupport
    #[allow(clippy::too_many_arguments)]
    fn support(&self, c: &mut Ctx, cbb: &Bb, x0: i32, y0: i32, z: i32, y1: i32, x1: i32, r: &mut R) {
        if !self.supporting(c, cbb, x0, x1, y1, z) {
            return;
        }
        let b = &self.base;
        let planks = self.planks();
        let fence = self.fence();
        let ca = cave_air();
        b.gen_box(c, cbb, x0, y0, z, x0, y1 - 1, z, states::with_b(fence, "west", true), ca, false);
        b.gen_box(c, cbb, x1, y0, z, x1, y1 - 1, z, states::with_b(fence, "east", true), ca, false);
        if r.next_int(4) == 0 {
            b.gen_box(c, cbb, x0, y1, z, x0, y1, z, planks, ca, false);
            b.gen_box(c, cbb, x1, y1, z, x1, y1, z, planks, ca, false);
        } else {
            b.gen_box(c, cbb, x0, y1, z, x1, y1, z, planks, ca, false);
            let t = states::st("wall_torch");
            b.maybe(c, cbb, r, 0.05, x0 + 1, y1, z - 1, states::with(t, "facing", "north"));
            b.maybe(c, cbb, r, 0.05, x0 + 1, y1, z + 1, states::with(t, "facing", "south"));
        }
    }

    /// crh.a.a(bsr, cra, Random, float, x, y, z) maybePlaceCobWeb
    #[allow(clippy::too_many_arguments)]
    fn web(&self, c: &mut Ctx, cbb: &Bb, r: &mut R, f: f32, x: i32, y: i32, z: i32) {
        if self.base.interior(c, x, y, z, cbb) {
            self.base.maybe(c, cbb, r, f, x, y, z, states::st("cobweb"));
        }
    }

    /// crh.b.a(bsr,…) postProcess — 교차로 (세계 좌표로 그림: 방향 없음)
    fn crossing(&self, c: &mut Ctx, cbb: &Bb, two: bool) {
        let b = &self.base;
        let n = b.bb;
        let ca = cave_air();
        let planks = self.planks();
        if two {
            b.gen_box(c, cbb, n.x0 + 1, n.y0, n.z0, n.x1 - 1, n.y0 + 3 - 1, n.z1, ca, ca, false);
            b.gen_box(c, cbb, n.x0, n.y0, n.z0 + 1, n.x1, n.y0 + 3 - 1, n.z1 - 1, ca, ca, false);
            b.gen_box(c, cbb, n.x0 + 1, n.y1 - 2, n.z0, n.x1 - 1, n.y1, n.z1, ca, ca, false);
            b.gen_box(c, cbb, n.x0, n.y1 - 2, n.z0 + 1, n.x1, n.y1, n.z1 - 1, ca, ca, false);
            b.gen_box(c, cbb, n.x0 + 1, n.y0 + 3, n.z0 + 1, n.x1 - 1, n.y0 + 3, n.z1 - 1, ca, ca, false);
        } else {
            b.gen_box(c, cbb, n.x0 + 1, n.y0, n.z0, n.x1 - 1, n.y1, n.z1, ca, ca, false);
            b.gen_box(c, cbb, n.x0, n.y0, n.z0 + 1, n.x1, n.y1, n.z1 - 1, ca, ca, false);
        }
        self.pillar(c, cbb, n.x0 + 1, n.y0, n.z0 + 1, n.y1);
        self.pillar(c, cbb, n.x0 + 1, n.y0, n.z1 - 1, n.y1);
        self.pillar(c, cbb, n.x1 - 1, n.y0, n.z0 + 1, n.y1);
        self.pillar(c, cbb, n.x1 - 1, n.y0, n.z1 - 1, n.y1);
        for x in n.x0..=n.x1 {
            for z in n.z0..=n.z1 {
                if states::is_air(b.block(c, x, n.y0 - 1, z, cbb)) && b.interior(c, x, n.y0 - 1, z, cbb) {
                    b.put(c, planks, x, n.y0 - 1, z, cbb);
                }
            }
        }
    }

    /// crh.b.a(bsr, cra, x, y0, z, y1) placeSupportPillar
    fn pillar(&self, c: &mut Ctx, cbb: &Bb, x: i32, y0: i32, z: i32, y1: i32) {
        let b = &self.base;
        if !states::is_air(b.block(c, x, y1 + 1, z, cbb)) {
            b.gen_box(c, cbb, x, y0, z, x, y1, z, self.planks(), cave_air(), false);
        }
    }

    /// crh.d.a(bsr,…) postProcess — 방
    fn room(&self, c: &mut Ctx, cbb: &Bb, entrances: &[Bb]) {
        let b = &self.base;
        let n = b.bb;
        let ca = cave_air();
        b.gen_box(c, cbb, n.x0, n.y0, n.z0, n.x1, n.y0, n.z1, states::st("dirt"), ca, true);
        b.gen_box(c, cbb, n.x0, n.y0 + 1, n.z0, n.x1, (n.y0 + 3).min(n.y1), n.z1, ca, ca, false);
        for e in entrances {
            b.gen_box(c, cbb, e.x0, e.y1 - 2, e.z0, e.x1, e.y1, e.z1, ca, ca, false);
        }
        b.half_sphere(c, cbb, n.x0, n.y0 + 4, n.z0, n.x1, n.y1, n.z1, ca, false);
    }

    /// crh.e.a(bsr,…) postProcess — 계단
    fn stairs(&self, c: &mut Ctx, cbb: &Bb) {
        let b = &self.base;
        let ca = cave_air();
        b.gen_box(c, cbb, 0, 5, 0, 2, 7, 1, ca, ca, false);
        b.gen_box(c, cbb, 0, 0, 7, 2, 2, 8, ca, ca, false);
        for i in 0..5 {
            let y0 = 5 - i - if i < 4 { 1 } else { 0 };
            b.gen_box(c, cbb, 0, y0, 2 + i, 2, 7 - i, 2 + i, ca, ca, false);
        }
    }
}

// ───────── 조각 짓기 (addChildren) ─────────

struct Gen<'a> {
    list: Vec<MPiece>,
    r: &'a mut R,
    ty: MType,
    /// 시작 조각(방) 상자의 x0·z0 (crh.b 의 거리 검사)
    sx: i32,
    sz: i32,
}

impl Gen<'_> {
    fn bbs(&self) -> Vec<Bb> {
        self.list.iter().map(|p| p.base.bb).collect()
    }
    fn hit(&self, b: &Bb) -> bool {
        collides(&self.bbs(), b)
    }

    /// crh.a.a(List, Random, x, y, z, gc) findCorridorSize
    fn corridor_size(&mut self, x: i32, y: i32, z: i32, d: Dir) -> Option<Bb> {
        let mut b = Bb::new(x, y, z, x, y + 3 - 1, z);
        let mut n = self.r.next_int(3) + 2;
        while n > 0 {
            let l = n * 5;
            match d {
                Dir::North => {
                    b.x1 = x + 3 - 1;
                    b.z0 = z - (l - 1);
                }
                Dir::South => {
                    b.x1 = x + 3 - 1;
                    b.z1 = z + l - 1;
                }
                Dir::West => {
                    b.x0 = x - (l - 1);
                    b.z1 = z + 3 - 1;
                }
                Dir::East => {
                    b.x1 = x + l - 1;
                    b.z1 = z + 3 - 1;
                }
            }
            if !self.hit(&b) {
                break;
            }
            n -= 1;
        }
        if n > 0 {
            Some(b)
        } else {
            None
        }
    }

    /// crh.b.a(List, Random, x, y, z, gc) findCrossing
    fn crossing_size(&mut self, x: i32, y: i32, z: i32, d: Dir) -> Option<Bb> {
        let mut b = Bb::new(x, y, z, x, y + 3 - 1, z);
        if self.r.next_int(4) == 0 {
            b.y1 += 4;
        }
        match d {
            Dir::North => {
                b.x0 = x - 1;
                b.x1 = x + 3;
                b.z0 = z - 4;
            }
            Dir::South => {
                b.x0 = x - 1;
                b.x1 = x + 3;
                b.z1 = z + 3 + 1;
            }
            Dir::West => {
                b.x0 = x - 4;
                b.z0 = z - 1;
                b.z1 = z + 3;
            }
            Dir::East => {
                b.x1 = x + 3 + 1;
                b.z0 = z - 1;
                b.z1 = z + 3;
            }
        }
        if self.hit(&b) {
            None
        } else {
            Some(b)
        }
    }

    /// crh.e.a(List, Random, x, y, z, gc) findStairs
    fn stairs_size(&mut self, x: i32, y: i32, z: i32, d: Dir) -> Option<Bb> {
        let mut b = Bb::new(x, y - 5, z, x, y + 3 - 1, z);
        match d {
            Dir::North => {
                b.x1 = x + 3 - 1;
                b.z0 = z - 8;
            }
            Dir::South => {
                b.x1 = x + 3 - 1;
                b.z1 = z + 8;
            }
            Dir::West => {
                b.x0 = x - 8;
                b.z1 = z + 3 - 1;
            }
            Dir::East => {
                b.x1 = x + 8;
                b.z1 = z + 3 - 1;
            }
        }
        if self.hit(&b) {
            None
        } else {
            Some(b)
        }
    }

    /// crh.a(List, Random, x, y, z, gc, depth, type) createRandomShaftPiece
    fn random_piece(&mut self, x: i32, y: i32, z: i32, d: Dir, depth: i32) -> Option<MPiece> {
        let ty = self.ty;
        let n = self.r.next_int(100);
        if n >= 80 {
            let b = self.crossing_size(x, y, z, d)?;
            // crh.b(int, cra, gc, type): tf = 높이 > 3 · setOrientation 을 부르지 않는다 (방향 없음, 세계 좌표로 그림)
            return Some(MPiece { base: Base::new(depth, b, None), ty, kind: Kind::Crossing { dir: Some(d), two: b.ys() > 3 } });
        } else if n >= 70 {
            let b = self.stairs_size(x, y, z, d)?;
            return Some(MPiece { base: Base::new(depth, b, Some(d)), ty, kind: Kind::Stairs });
        } else {
            let b = self.corridor_size(x, y, z, d)?;
            // crh.a(int, Random, cra, gc, type)
            let rails = self.r.next_int(3) == 0;
            let spider = !rails && self.r.next_int(23) == 0;
            let num = if d.axis_z() { b.zs() / 5 } else { b.xs() / 5 };
            return Some(MPiece { base: Base::new(depth, b, Some(d)), ty, kind: Kind::Corridor { rails, spider, placed_spider: false, num } });
        }
    }

    /// crh.b(cru, List, Random, x, y, z, gc, depth) generateAndAddPiece — 넣은 조각 색인
    fn add(&mut self, x: i32, y: i32, z: i32, d: Dir, depth: i32) -> Option<usize> {
        if depth > 8 {
            return None;
        }
        if (x - self.sx).abs() > 80 || (z - self.sz).abs() > 80 {
            return None;
        }
        let p = self.random_piece(x, y, z, d, depth + 1)?;
        self.list.push(p);
        let i = self.list.len() - 1;
        self.children(i);
        Some(i)
    }

    /// cru.a(cru, List, Random) addChildren
    fn children(&mut self, i: usize) {
        let p = self.list[i].clone();
        let n = p.base.bb;
        let dep = p.base.depth;
        match &p.kind {
            Kind::Corridor { .. } => {
                let k = self.r.next_int(4);
                if let Some(d) = p.base.dir {
                    let yy = |g: &mut Gen| n.y0 - 1 + g.r.next_int(3);
                    match d {
                        Dir::North => {
                            if k <= 1 {
                                let y = yy(self);
                                self.add(n.x0, y, n.z0 - 1, d, dep);
                            } else if k == 2 {
                                let y = yy(self);
                                self.add(n.x0 - 1, y, n.z0, Dir::West, dep);
                            } else {
                                let y = yy(self);
                                self.add(n.x1 + 1, y, n.z0, Dir::East, dep);
                            }
                        }
                        Dir::South => {
                            if k <= 1 {
                                let y = yy(self);
                                self.add(n.x0, y, n.z1 + 1, d, dep);
                            } else if k == 2 {
                                let y = yy(self);
                                self.add(n.x0 - 1, y, n.z1 - 3, Dir::West, dep);
                            } else {
                                let y = yy(self);
                                self.add(n.x1 + 1, y, n.z1 - 3, Dir::East, dep);
                            }
                        }
                        Dir::West => {
                            if k <= 1 {
                                let y = yy(self);
                                self.add(n.x0 - 1, y, n.z0, d, dep);
                            } else if k == 2 {
                                let y = yy(self);
                                self.add(n.x0, y, n.z0 - 1, Dir::North, dep);
                            } else {
                                let y = yy(self);
                                self.add(n.x0, y, n.z1 + 1, Dir::South, dep);
                            }
                        }
                        Dir::East => {
                            if k <= 1 {
                                let y = yy(self);
                                self.add(n.x1 + 1, y, n.z0, d, dep);
                            } else if k == 2 {
                                let y = yy(self);
                                self.add(n.x1 - 3, y, n.z0 - 1, Dir::North, dep);
                            } else {
                                let y = yy(self);
                                self.add(n.x1 - 3, y, n.z1 + 1, Dir::South, dep);
                            }
                        }
                    }
                }
                if dep >= 8 {
                    return;
                }
                let d = p.base.dir;
                if d == Some(Dir::North) || d == Some(Dir::South) {
                    let mut z = n.z0 + 3;
                    while z + 3 <= n.z1 {
                        let m = self.r.next_int(5);
                        if m == 0 {
                            self.add(n.x0 - 1, n.y0, z, Dir::West, dep + 1);
                        } else if m == 1 {
                            self.add(n.x1 + 1, n.y0, z, Dir::East, dep + 1);
                        }
                        z += 5;
                    }
                } else {
                    let mut x = n.x0 + 3;
                    while x + 3 <= n.x1 {
                        let m = self.r.next_int(5);
                        if m == 0 {
                            self.add(x, n.y0, n.z0 - 1, Dir::North, dep + 1);
                        } else if m == 1 {
                            self.add(x, n.y0, n.z1 + 1, Dir::South, dep + 1);
                        }
                        x += 5;
                    }
                }
            }
            Kind::Crossing { dir, two } => {
                match dir.unwrap_or(Dir::North) {
                    Dir::North => {
                        self.add(n.x0 + 1, n.y0, n.z0 - 1, Dir::North, dep);
                        self.add(n.x0 - 1, n.y0, n.z0 + 1, Dir::West, dep);
                        self.add(n.x1 + 1, n.y0, n.z0 + 1, Dir::East, dep);
                    }
                    Dir::South => {
                        self.add(n.x0 + 1, n.y0, n.z1 + 1, Dir::South, dep);
                        self.add(n.x0 - 1, n.y0, n.z0 + 1, Dir::West, dep);
                        self.add(n.x1 + 1, n.y0, n.z0 + 1, Dir::East, dep);
                    }
                    Dir::West => {
                        self.add(n.x0 + 1, n.y0, n.z0 - 1, Dir::North, dep);
                        self.add(n.x0 + 1, n.y0, n.z1 + 1, Dir::South, dep);
                        self.add(n.x0 - 1, n.y0, n.z0 + 1, Dir::West, dep);
                    }
                    Dir::East => {
                        self.add(n.x0 + 1, n.y0, n.z0 - 1, Dir::North, dep);
                        self.add(n.x0 + 1, n.y0, n.z1 + 1, Dir::South, dep);
                        self.add(n.x1 + 1, n.y0, n.z0 + 1, Dir::East, dep);
                    }
                }
                if *two {
                    if self.r.next_bool() {
                        self.add(n.x0 + 1, n.y0 + 3 + 1, n.z0 - 1, Dir::North, dep);
                    }
                    if self.r.next_bool() {
                        self.add(n.x0 - 1, n.y0 + 3 + 1, n.z0 + 1, Dir::West, dep);
                    }
                    if self.r.next_bool() {
                        self.add(n.x1 + 1, n.y0 + 3 + 1, n.z0 + 1, Dir::East, dep);
                    }
                    if self.r.next_bool() {
                        self.add(n.x0 + 1, n.y0 + 3 + 1, n.z1 + 1, Dir::South, dep);
                    }
                }
            }
            Kind::Stairs => {
                if let Some(d) = p.base.dir {
                    match d {
                        Dir::North => self.add(n.x0, n.y0, n.z0 - 1, Dir::North, dep),
                        Dir::South => self.add(n.x0, n.y0, n.z1 + 1, Dir::South, dep),
                        Dir::West => self.add(n.x0 - 1, n.y0, n.z0, Dir::West, dep),
                        Dir::East => self.add(n.x1 + 1, n.y0, n.z0, Dir::East, dep),
                    };
                }
            }
            Kind::Room { .. } => {
                let mut ent = Vec::new();
                let mut h = n.ys() - 3 - 1;
                if h <= 0 {
                    h = 1;
                }
                // 북쪽 벽
                let mut k = 0;
                while k < n.xs() {
                    k += self.r.next_int(n.xs());
                    if k + 3 > n.xs() {
                        break;
                    }
                    let y = n.y0 + self.r.next_int(h) + 1;
                    if let Some(j) = self.add(n.x0 + k, y, n.z0 - 1, Dir::North, dep) {
                        let b = self.list[j].base.bb;
                        ent.push(Bb::new(b.x0, b.y0, n.z0, b.x1, b.y1, n.z0 + 1));
                    }
                    k += 4;
                }
                let mut k = 0;
                while k < n.xs() {
                    k += self.r.next_int(n.xs());
                    if k + 3 > n.xs() {
                        break;
                    }
                    let y = n.y0 + self.r.next_int(h) + 1;
                    if let Some(j) = self.add(n.x0 + k, y, n.z1 + 1, Dir::South, dep) {
                        let b = self.list[j].base.bb;
                        ent.push(Bb::new(b.x0, b.y0, n.z1 - 1, b.x1, b.y1, n.z1));
                    }
                    k += 4;
                }
                let mut k = 0;
                while k < n.zs() {
                    k += self.r.next_int(n.zs());
                    if k + 3 > n.zs() {
                        break;
                    }
                    let y = n.y0 + self.r.next_int(h) + 1;
                    if let Some(j) = self.add(n.x0 - 1, y, n.z0 + k, Dir::West, dep) {
                        let b = self.list[j].base.bb;
                        ent.push(Bb::new(n.x0, b.y0, b.z0, n.x0 + 1, b.y1, b.z1));
                    }
                    k += 4;
                }
                let mut k = 0;
                while k < n.zs() {
                    k += self.r.next_int(n.zs());
                    if k + 3 > n.zs() {
                        break;
                    }
                    let y = n.y0 + self.r.next_int(h) + 1;
                    if let Some(j) = self.add(n.x1 + 1, y, n.z0 + k, Dir::East, dep) {
                        let b = self.list[j].base.bb;
                        ent.push(Bb::new(n.x1 - 1, b.y0, b.z0, n.x1, b.y1, b.z1));
                    }
                    k += 4;
                }
                if let Kind::Room { entrances } = &mut self.list[i].kind {
                    entrances.extend(ent);
                }
            }
        }
    }
}

/// ckb.a.a(gn,cfy,csw,int,int,bsv,cme) generatePieces
pub fn generate(s: &mut StartRec, r: &mut R, t: &mut Terrain, configured: &str) {
    let cf = super::structure::config(configured);
    let ty = if cf.get("type").s() == "mesa" { MType::Mesa } else { MType::Normal };
    let (cx, cz) = (s.cx, s.cz);
    // crh.d(0, Random, x, z, type): 상자 (x, 50, z, x+7+r(6), 54+r(6), z+7+r(6)), 방향 없음
    let x = (cx << 4) + 2;
    let z = (cz << 4) + 2;
    let x1 = x + 7 + r.next_int(6);
    let y1 = 54 + r.next_int(6);
    let z1 = z + 7 + r.next_int(6);
    let room = MPiece { base: Base::new(0, Bb::new(x, 50, z, x1, y1, z1), None), ty, kind: Kind::Room { entrances: Vec::new() } };
    let mut g = Gen { list: vec![room], r, ty, sx: x, sz: z };
    g.children(0);
    let Gen { list, r, .. } = g;
    s.pieces = list.into_iter().map(Piece::Mine).collect();
    s.calc_bb();
    let sea = t.set.sea_level;
    if ty == MType::Mesa {
        let d = sea - s.bb.y1 + s.bb.ys() / 2 - -5;
        s.bb.shift(0, d, 0);
        for p in &mut s.pieces {
            p.shift(0, d, 0);
        }
    } else {
        s.move_below_sea(sea, r, 10);
    }
}
