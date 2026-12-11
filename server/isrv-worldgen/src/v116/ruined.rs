//! 1.16.5 루인드 포털 — ckp RuinedPortalFeature(시작) · crp RuinedPortalPiece(조각) · 처리기 cst(규칙)·csd(BlockAge)·csk(LavaSubmerged)·csc(BlackstoneReplace)·cse(BlockIgnore).
//!
//! 정품: 시작 청크(O) 장식 때 crp.a 가 `cra2.b(c)` (청크 상자 안에 틀 자리) 일 때만 놓고, 청크 상자를 틀 상자만큼 늘려
//! 틀 전체 + 네더랙 퍼뜨리기(±13)를 한 번에 쓴다. 여기서도 O 장식 때 한 번에 쓴다 — 쓰기는 O 둘레 3×3 영역 안까지
//! (정품 장식 영역은 더 넓지만 틀 상자·퍼뜨리기는 모퉁이 + 틀 크기/2 ± 13 이라 3×3 안에 든다. 틀 크기 32 넘으면 미확인).

use super::states::{self, S};
use super::structure;
use super::template::{self as tp, Mirror, Rot, Template};
use super::terrain::Hm;
use super::{Ctx, Tile, R};

const PORTALS: [&str; 10] = [
    "ruined_portal/portal_1",
    "ruined_portal/portal_2",
    "ruined_portal/portal_3",
    "ruined_portal/portal_4",
    "ruined_portal/portal_5",
    "ruined_portal/portal_6",
    "ruined_portal/portal_7",
    "ruined_portal/portal_8",
    "ruined_portal/portal_9",
    "ruined_portal/portal_10",
];
const GIANT: [&str; 3] = ["ruined_portal/giant_portal_1", "ruined_portal/giant_portal_2", "ruined_portal/giant_portal_3"];

/// crp.b VerticalPlacement
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Vp {
    OnLandSurface,
    PartlyBuried,
    OnOceanFloor,
    InMountain,
    Underground,
    InNether,
}

impl Vp {
    /// crp.a(b) — 바다 바닥은 OCEAN_FLOOR_WG, 나머지 WORLD_SURFACE_WG
    fn hm(self) -> Hm {
        if self == Vp::OnOceanFloor {
            Hm::OceanFloorWg
        } else {
            Hm::WorldSurfaceWg
        }
    }
}

/// crp.a Properties (b cold · c mossiness · d airPocket · e overgrown · f vines · g replaceWithBlackstone)
#[derive(Clone, Copy, Debug)]
struct Props {
    cold: bool,
    moss: f32,
    air_pocket: bool,
    overgrown: bool,
    vines: bool,
    blackstone: bool,
}

/// 시작 하나 = 조각 하나
pub struct Portal {
    name: &'static str,
    t: std::sync::Arc<Template>,
    pos: (i32, i32, i32),
    rot: Rot,
    mirror: Mirror,
    pivot: (i32, i32, i32),
    vp: Vp,
    pr: Props,
    /// 조각 상자 (x0,y0,z0,x1,y1,z1)
    bb: tp::BB,
}

/// ckp.a(Random,int,int) — [a, b]
fn rnd(r: &mut R, a: i32, b: i32) -> i32 {
    r.next_int(b - a + 1) + a
}
/// ckp.b(Random,int,int)
fn rnd_below(r: &mut R, a: i32, b: i32) -> i32 {
    if a < b {
        rnd(r, a, b)
    } else {
        b
    }
}

/// ckp.a.a generatePieces
pub fn start(c: &mut Ctx, cx: i32, cz: i32) -> Option<Portal> {
    let (seed, sea) = (c.seed, c.t.set.sea_level);
    let st = structure::start_at(&mut c.t.source, seed, sea, "minecraft:ruined_portal", cx, cz)?;
    let ty = structure::config(st.configured).get("portal_type").s();
    // crv: 시작 난수 = setLargeFeatureSeed(seed, cx, cz)
    let mut r = R::new(0);
    r.set_large_feature_seed(seed, cx, cz);
    let mut pr = Props { cold: false, moss: 0.2, air_pocket: false, overgrown: false, vines: false, blackstone: false };
    let vp = match ty {
        "desert" => {
            pr.air_pocket = false;
            pr.moss = 0.0;
            Vp::PartlyBuried
        }
        "jungle" => {
            pr.air_pocket = r.next_float() < 0.5;
            pr.moss = 0.8;
            pr.overgrown = true;
            pr.vines = true;
            Vp::OnLandSurface
        }
        "swamp" => {
            pr.air_pocket = false;
            pr.moss = 0.5;
            pr.vines = true;
            Vp::OnOceanFloor
        }
        "mountain" => {
            let b = r.next_float() < 0.5;
            pr.air_pocket = b || r.next_float() < 0.5;
            if b {
                Vp::InMountain
            } else {
                Vp::OnLandSurface
            }
        }
        "ocean" => {
            pr.air_pocket = false;
            pr.moss = 0.8;
            Vp::OnOceanFloor
        }
        "nether" => {
            pr.air_pocket = r.next_float() < 0.5;
            pr.moss = 0.0;
            pr.blackstone = true;
            Vp::InNether
        }
        _ => {
            let b = r.next_float() < 0.5;
            pr.air_pocket = b || r.next_float() < 0.5;
            if b {
                Vp::Underground
            } else {
                Vp::OnLandSurface
            }
        }
    };
    let name = if r.next_float() < 0.05 { GIANT[r.next_int(GIANT.len() as i32) as usize] } else { PORTALS[r.next_int(PORTALS.len() as i32) as usize] };
    // x.a(bzm.values(), random)
    let rot = Rot::from(r.next_int(4));
    let mirror = if r.next_float() < 0.5 { Mirror::None } else { Mirror::FrontBack };
    let t = tp::get(name)?;
    let pivot = (t.size.0 / 2, 0, t.size.2 / 2);
    let p3 = (cx << 4, 0, cz << 4);
    let bb0 = tp::bbox(&t, p3, rot, pivot, mirror);
    let (gx, gz) = center_xz(&bb0);
    let n6 = c.t.base_height(gx, gz, vp.hm()) - 1;
    let n7 = suitable_y(c, &mut r, vp, pr.air_pocket, n6, bb0.4 - bb0.1 + 1, &bb0);
    let pos = (p3.0, n7, p3.2);
    if matches!(ty, "mountain" | "ocean" | "standard") {
        // ckp.b(fx, bsv): 시작 바이옴(getNoiseBiome((cx<<2)+2, 0, (cz<<2)+2)).getTemperature(fx4) < 0.15
        let bid = c.t.source.noise_biome((cx << 2) + 2, 0, (cz << 2) + 2);
        pr.cold = super::biomes::get(bid).temperature_at(pos.0, pos.1, pos.2) < 0.15;
    }
    let bb = tp::bbox(&t, pos, rot, pivot, mirror);
    Some(Portal { name, t, pos, rot, mirror, pivot, vp, pr, bb })
}

/// cra.g() 가운데 x, z
fn center_xz(bb: &tp::BB) -> (i32, i32) {
    (bb.0 + (bb.3 - bb.0 + 1) / 2, bb.2 + (bb.5 - bb.2 + 1) / 2)
}

/// ckp.b(Random, cfy, b, boolean, int, int, cra) findSuitableY
fn suitable_y(c: &mut Ctx, r: &mut R, vp: Vp, air_pocket: bool, n2: i32, n3: i32, bb: &tp::BB) -> i32 {
    let n6 = match vp {
        Vp::InNether => {
            if air_pocket {
                rnd(r, 32, 100)
            } else if r.next_float() < 0.5 {
                rnd(r, 27, 29)
            } else {
                rnd(r, 29, 100)
            }
        }
        Vp::InMountain => rnd_below(r, 70, n2 - n3),
        Vp::Underground => rnd_below(r, 15, n2 - n3),
        Vp::PartlyBuried => n2 - n3 + rnd(r, 2, 8),
        _ => n2,
    };
    // 네 모퉁이의 getBaseColumn
    let cols: Vec<Vec<S>> = [(bb.0, bb.2), (bb.3, bb.2), (bb.0, bb.5), (bb.3, bb.5)].iter().map(|&(x, z)| c.t.base_column(x, z)).collect();
    let hm = vp.hm();
    let mut n4 = n6;
    'outer: while n4 > 15 {
        let mut k = 0;
        for col in &cols {
            // bra.d_: 줄 밖이면 공기
            let s = if n4 >= 0 && (n4 as usize) < col.len() { col[n4 as usize] } else { states::st("air") };
            if hm.test(s) {
                k += 1;
                if k == 3 {
                    break 'outer;
                }
            }
        }
        n4 -= 1;
    }
    n4
}

// ───────── 처리기 ─────────

fn block(s: S) -> &'static str {
    states::block_name(s)
}

/// csd.a(Random, buo) — 아무 가로 방향·아무 반쪽 계단
fn rand_stairs(r: &mut R, name: &str) -> S {
    let f = ["north", "east", "south", "west"][r.next_int(4) as usize];
    let h = ["top", "bottom"][r.next_int(2) as usize];
    states::state(name, &[("facing", f), ("half", h)])
}

/// csd BlockAgeProcessor.processBlock
fn block_age(s: S, w: (i32, i32, i32), moss: f32) -> S {
    let mut r = R::new(tp::mth_seed(w.0, w.1, w.2));
    let pick = |r: &mut R, a: [S; 2], b: [S; 2]| -> S {
        if r.next_float() < moss {
            b[r.next_int(2) as usize]
        } else {
            a[r.next_int(2) as usize]
        }
    };
    let n = block(s);
    let out = if matches!(n, "stone_bricks" | "stone" | "chiseled_stone_bricks") {
        if r.next_float() >= 0.5 {
            None
        } else {
            let a = [states::st("cracked_stone_bricks"), rand_stairs(&mut r, "stone_brick_stairs")];
            let b = [states::st("mossy_stone_bricks"), rand_stairs(&mut r, "mossy_stone_brick_stairs")];
            Some(pick(&mut r, a, b))
        }
    } else if states::in_tag(s, "stairs") {
        let f = states::prop(s, "facing").unwrap_or("north");
        let h = states::prop(s, "half").unwrap_or("bottom");
        if r.next_float() >= 0.5 {
            None
        } else {
            let a = [states::st("stone_slab"), states::st("stone_brick_slab")];
            let b = [states::state("mossy_stone_brick_stairs", &[("facing", f), ("half", h)]), states::st("mossy_stone_brick_slab")];
            Some(pick(&mut r, a, b))
        }
    } else if states::in_tag(s, "slabs") {
        if r.next_float() < moss {
            Some(states::st("mossy_stone_brick_slab"))
        } else {
            None
        }
    } else if states::in_tag(s, "walls") {
        if r.next_float() < moss {
            Some(states::st("mossy_stone_brick_wall"))
        } else {
            None
        }
    } else if n == "obsidian" {
        if r.next_float() < 0.15 {
            Some(states::st("crying_obsidian"))
        } else {
            None
        }
    } else {
        None
    };
    out.unwrap_or(s)
}

/// csc BlackstoneReplaceProcessor — 바뀐 블록 기본 상태 + facing·half·type 옮김
fn blackstone(s: S) -> S {
    let to = match block(s) {
        "cobblestone" | "mossy_cobblestone" => "blackstone",
        "stone" => "polished_blackstone",
        "stone_bricks" | "mossy_stone_bricks" => "polished_blackstone_bricks",
        "cobblestone_stairs" | "mossy_cobblestone_stairs" => "blackstone_stairs",
        "stone_stairs" => "polished_blackstone_stairs",
        "stone_brick_stairs" | "mossy_stone_brick_stairs" => "polished_blackstone_brick_stairs",
        "cobblestone_slab" | "mossy_cobblestone_slab" => "blackstone_slab",
        "smooth_stone_slab" | "stone_slab" => "polished_blackstone_slab",
        "stone_brick_slab" | "mossy_stone_brick_slab" => "polished_blackstone_brick_slab",
        "stone_brick_wall" | "mossy_stone_brick_wall" => "polished_blackstone_brick_wall",
        "cobblestone_wall" | "mossy_cobblestone_wall" => "blackstone_wall",
        "chiseled_stone_bricks" => "chiseled_polished_blackstone",
        "cracked_stone_bricks" => "cracked_polished_blackstone_bricks",
        "iron_bars" => "chain",
        _ => return s,
    };
    let mut o = states::st(to);
    for k in ["facing", "half", "type"] {
        // cak.a HORIZONTAL_FACING · cak.b half · bzw.a 반블록 type — 원래 블록에 있을 때만
        if let Some(v) = states::prop(s, k) {
            if states::has_prop(o, k) {
                o = states::with(o, k, v);
            }
        }
    }
    o
}

impl Portal {
    /// crp.a(ctb, fx) 의 규칙 처리기 (cst) — 첫 번째로 맞는 규칙
    fn rules(&self, s: S, w: (i32, i32, i32)) -> S {
        let mut r = R::new(tp::mth_seed(w.0, w.1, w.2));
        let n = block(s);
        // 1. 금 블록 0.3 → 공기
        if n == "gold_block" && r.next_float() < 0.3 {
            return states::st("air");
        }
        // 2. 용암 (crp.c())
        if n == "lava" {
            if self.vp == Vp::OnOceanFloor {
                return states::st("magma_block");
            }
            if self.pr.cold {
                return states::st("netherrack");
            }
            if r.next_float() < 0.2 {
                return states::st("magma_block");
            }
        }
        // 3. 차갑지 않으면 네더랙 0.07 → 마그마
        if !self.pr.cold && n == "netherrack" && r.next_float() < 0.07 {
            return states::st("magma_block");
        }
        s
    }

    /// crp.a(bsr, …) postProcess — O 장식 때 한 번
    pub fn place(&self, c: &mut Ctx, r: &mut R, cx: i32, cz: i32) {
        // cra2.b(this.c): 청크 상자(y 1..512) 안에 틀 자리
        let (x0, z0) = (cx << 4, cz << 4);
        let p = self.pos;
        if !(p.0 >= x0 && p.0 <= x0 + 15 && p.2 >= z0 && p.2 <= z0 + 15 && p.1 >= 1 && p.1 <= 512) {
            return;
        }
        // cra2.c(틀 상자): 늘린 청크 상자
        let cbb = (x0.min(self.bb.0), 1.min(self.bb.1), z0.min(self.bb.2), (x0 + 15).max(self.bb.3), 512.max(self.bb.4), (z0 + 15).max(self.bb.5));
        self.place_template(c, r, &cbb);
        self.spread_netherrack(c, r);
        self.under_netherrack(c, r);
        if self.pr.vines || self.pr.overgrown {
            let b = self.bb;
            // fx.a(cra) betweenClosed — x 먼저, 그다음 y, z
            for z in b.2..=b.5 {
                for y in b.1..=b.4 {
                    for x in b.0..=b.3 {
                        if self.pr.vines {
                            self.maybe_vine(c, r, (x, y, z));
                        }
                        if self.pr.overgrown {
                            self.maybe_leaves(c, r, (x, y, z));
                        }
                    }
                }
            }
        }
    }

    /// crx.a → ctb.a(bsk, fx, fx, csx, Random, 2)
    fn place_template(&self, c: &mut Ctx, r: &mut R, cbb: &tp::BB) {
        let t = &self.t;
        if t.palettes.is_empty() || t.size.0 < 1 || t.size.1 < 1 || t.size.2 < 1 {
            return;
        }
        let pos = self.pos;
        let pi = R::new(tp::mth_seed(pos.0, pos.1, pos.2)).next_int(t.palettes.len() as i32) as usize;
        let water = states::st("water");
        for b in &t.palettes[pi] {
            let q = tp::transform(b.pos, self.mirror, self.rot, self.pivot);
            let w = (q.0 + pos.0, q.1 + pos.1, q.2 + pos.2);
            let n = block(b.state);
            // cse: 공기 주머니면 구조물 블록만, 아니면 공기+구조물 블록 지움
            if n == "structure_block" || (!self.pr.air_pocket && n == "air") {
                continue;
            }
            let mut s = self.rules(b.state, w);
            s = block_age(s, w, self.pr.moss);
            // csk: 그 자리가 용암이고 놓을 블록 모양이 꽉 찬 블록이 아니면 용암
            if states::is(c.get(w.0, w.1, w.2), "lava") && !states::full_collision(s) {
                s = states::st("lava");
            }
            if self.pr.blackstone {
                s = blackstone(s);
            }
            if !tp::inside(cbb, w) {
                continue;
            }
            let before = c.get(w.0, w.1, w.2);
            let mut s = tp::rotate_state(s, self.mirror, self.rot);
            // byc.a placeLiquid — 물 원천이면 잠김 (흐르는 물 고리 없음 — 미확인)
            if before == water && states::has_prop(s, "waterlogged") && states::prop(s, "waterlogged") == Some("false") {
                s = states::with_b(s, "waterlogged", true);
            }
            c.set(w.0, w.1, w.2, s);
            if matches!(block(s), "iron_bars") {
                c.reg.mark_post(w.0, w.1, w.2);
            }
            // 틀 NBT 가 있는 상자 — LootTableSeed = random.nextLong()
            if b.tag.is_some() && (states::is(s, "chest") || states::is(s, "barrel")) {
                let loot = b.tag.as_ref().and_then(|t| t.get("LootTable")).map(|x| x.str().to_string());
                let seed = r.next_long();
                c.reg.add_tile(Tile { x: w.0, y: w.1, z: w.2, id: if states::is(s, "chest") { "chest" } else { "container" }, loot: loot.map(|l| (l, seed)), spawner: None });
            }
        }
    }

    /// crp.a(bry, fx) canBlockBeReplacedByNetherrackOrMagma
    fn replaceable(&self, c: &Ctx, p: (i32, i32, i32)) -> bool {
        let s = c.get(p.0, p.1, p.2);
        let n = block(s);
        !states::is_air(s) && n != "obsidian" && n != "chest" && (self.vp == Vp::InNether || n != "lava")
    }

    /// crp.d — 네더랙 또는 (차갑지 않으면 0.07) 마그마
    fn nr(&self, c: &mut Ctx, r: &mut R, p: (i32, i32, i32)) {
        let s = if !self.pr.cold && r.next_float() < 0.07 { "magma_block" } else { "netherrack" };
        c.set(p.0, p.1, p.2, states::st(s));
    }

    /// crp.c — 그 자리 + 아래로 0.5 확률씩 최대 8칸
    fn nr_down(&self, c: &mut Ctx, r: &mut R, p: (i32, i32, i32)) {
        let mut q = p;
        self.nr(c, r, q);
        let mut i = 8;
        while i > 0 && r.next_float() < 0.5 {
            q.1 -= 1;
            self.nr(c, r, q);
            i -= 1;
        }
    }

    /// crp.b(Random, bry) spreadNetherrack
    fn spread_netherrack(&self, c: &mut Ctx, r: &mut R) {
        let surf = matches!(self.vp, Vp::OnLandSurface | Vp::OnOceanFloor);
        let b = self.bb;
        let (n2, n3) = center_xz(&b);
        const F: [f32; 14] = [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.9, 0.9, 0.8, 0.7, 0.6, 0.4, 0.2];
        let n4 = F.len() as i32;
        let n5 = ((b.3 - b.0 + 1) + (b.5 - b.2 + 1)) / 2;
        let n6 = r.next_int(1.max(8 - n5 / 2));
        let hm = self.vp.hm();
        for i2 in n2 - n4..=n2 + n4 {
            for i3 in n3 - n4..=n3 + n4 {
                let n8 = (i2 - n2).abs() + (i3 - n3).abs();
                let n9 = 0.max(n8 + n6);
                if n9 >= n4 {
                    continue;
                }
                let f2 = F[n9 as usize];
                if !(r.next_double() < f2 as f64) {
                    continue;
                }
                let n10 = c.height(hm, i2, i3) - 1;
                let n11 = if surf { n10 } else { b.1.min(n10) };
                let p = (i2, n11, i3);
                if (n11 - b.1).abs() > 3 || !self.replaceable(c, p) {
                    continue;
                }
                self.nr(c, r, p);
                if self.pr.overgrown {
                    self.maybe_leaves(c, r, p);
                }
                self.nr_down(c, r, (i2, n11 - 1, i3));
            }
        }
    }

    /// crp.a(Random, bry) — 바닥 층(안쪽)의 네더랙 아래로
    fn under_netherrack(&self, c: &mut Ctx, r: &mut R) {
        let b = self.bb;
        for x in b.0 + 1..b.3 {
            for z in b.2 + 1..b.5 {
                if block(c.get(x, b.1, z)) == "netherrack" {
                    self.nr_down(c, r, (x, b.1 - 1, z));
                }
            }
        }
    }

    /// crp.a(Random, bry, fx) maybeAddVines
    fn maybe_vine(&self, c: &mut Ctx, r: &mut R, p: (i32, i32, i32)) {
        let s = c.get(p.0, p.1, p.2);
        if states::is_air(s) || block(s) == "vine" {
            return;
        }
        // gc.c.a.a(random) — HORIZONTAL 면 [북, 동, 남, 서]
        let (d, opp, dx, dz) = [("north", "south", 0, -1), ("east", "west", 1, 0), ("south", "north", 0, 1), ("west", "east", -1, 0)][r.next_int(4) as usize];
        let _ = d;
        let q = (p.0 + dx, p.1, p.2 + dz);
        if !states::is_air(c.get(q.0, q.1, q.2)) {
            return;
        }
        // buo.a(충돌 모양, 방향) isFaceFull — 꽉 찬 충돌 상자로 갈음 (계단·반블록 면은 미확인)
        if !states::full_collision(s) {
            return;
        }
        c.set(q.0, q.1, q.2, states::with_b(states::st("vine"), opp, true));
    }

    /// crp.b(Random, bry, fx) maybeAddLeavesAbove
    fn maybe_leaves(&self, c: &mut Ctx, r: &mut R, p: (i32, i32, i32)) {
        if r.next_float() < 0.5 && block(c.get(p.0, p.1, p.2)) == "netherrack" && states::is_air(c.get(p.0, p.1 + 1, p.2)) {
            c.set(p.0, p.1 + 1, p.2, states::with_b(states::st("jungle_leaves"), "persistent", true));
        }
    }

    pub fn describe(&self) -> String {
        format!("{} {:?} {:?} {:?} {:?} {:?}", self.name, self.pos, self.rot, self.mirror, self.vp, self.pr)
    }
}

/// bsv.a 의 루인드 포털 차례 — 시작 청크만 놓는다
pub fn place_in_chunk(c: &mut Ctx, r: &mut R, cx: i32, cz: i32) {
    if !tp::available() {
        return;
    }
    if let Some(p) = start(c, cx, cz) {
        p.place(c, r, cx, cz);
    }
}
