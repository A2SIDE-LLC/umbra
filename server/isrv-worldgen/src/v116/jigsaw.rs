//! 1.16.5 지그소 구조물 (마을 5종·약탈자 전초기지·바스티온) — 정품
//! cjx JigsawFeature ($a 시작: (cx*16, u, cz*16) · u=0 마을/전초기지(clf·ckj), 33 바스티온(cio)),
//! coe JigsawPlacement (자유 공간 VoxelShape·접합점·확장 꼼수), cok StructureTemplatePool (무게만큼 펼친 목록·섞기),
//! coi/coh/cof/cog/coc/cob 풀 요소, cro PoolElementStructurePiece, cod JigsawJunction, cqz BeardedStructureStart (+12),
//! 처리기 cse BlockIgnore · csj JigsawReplacement · csi Gravity · cst Rule(csq·csr·csf·csh·ctc·csa·csn·csb·csl) · csg BlockRot,
//! cho.fillFromNoise 의 수염(beard) 값.
//!
//! 풀은 data/wg1165pools.json (정품 레지스트리 덤프), 틀은 실행 때 정품 jar 에서 읽는다 (template.rs).
//!
//! 정품과 다른 점 (미확인):
//! - 엔티티(마을 주민·고양이·골렘·약탈자·피글린 …)는 만들지 않는다.
//! - 흐르는 물 칸의 placeLiquid 재시도 고리 없음 (물 원천 칸만 잠김).
//! - 여러 시작이 한 청크를 참조할 때 차례 (x·z 차례).

use super::feature;
use super::json::{self, J};
use super::noise::{clamped_lerp, fast_inv_sqrt};
use super::piece::{Bb, StartRec};
use super::states::{self, S};
use super::template::{self as tp, Mirror, Rot, Template};
use super::terrain::{Hm, Terrain};
use super::{Ctx, Tile, R};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

// ───────── 풀 (cok) ─────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Proj {
    /// cok.a.a terrain_matching (GravityProcessor WORLD_SURFACE_WG, -1)
    Terrain,
    /// cok.a.b rigid
    Rigid,
}

pub enum Elem {
    /// coh (legacy=false) · cof (legacy=true)
    Single { loc: String, procs: Vec<Proc>, legacy: bool, proj: Proj },
    /// cog
    List { elems: Vec<Arc<Elem>>, proj: Proj },
    /// coc — 설정된 장식 (풀 JSON 안의 그대로)
    Feature { feat: &'static J, proj: Proj },
    /// cob.b
    Empty,
}

pub struct Pool {
    pub fallback: String,
    /// cok.f — 무게만큼 펼친 목록 (JSON 차례)
    pub templates: Vec<Arc<Elem>>,
    /// cok.h getMaxSize 캐시
    max: OnceLock<i32>,
}

static POOL_SRC: &str = include_str!("../../../../data/wg1165pools.json");

fn pools() -> &'static HashMap<String, Pool> {
    static P: OnceLock<HashMap<String, Pool>> = OnceLock::new();
    P.get_or_init(|| {
        let root: &'static J = Box::leak(Box::new(json::parse(POOL_SRC)));
        let mut m = HashMap::new();
        for (name, p) in root.obj() {
            let mut templates = Vec::new();
            for e in p.get("elements").arr() {
                let el = Arc::new(parse_elem(e.get("element"), None));
                for _ in 0..e.get("weight").i() {
                    templates.push(el.clone());
                }
            }
            m.insert(name.clone(), Pool { fallback: p.get("fallback").s().to_string(), templates, max: OnceLock::new() });
        }
        m
    })
}

fn norm(n: &str) -> String {
    if n.contains(':') {
        n.to_string()
    } else {
        format!("minecraft:{n}")
    }
}

fn pool(name: &str) -> Option<&'static Pool> {
    pools().get(&norm(name))
}

fn parse_proj(j: &J) -> Proj {
    if j.s() == "terrain_matching" {
        Proj::Terrain
    } else {
        Proj::Rigid
    }
}

/// cog 는 자식 projection 을 자기 것으로 덮는다 (cog.b(a))
fn parse_elem(e: &'static J, force: Option<Proj>) -> Elem {
    let proj = force.unwrap_or_else(|| parse_proj(e.get("projection")));
    match e.get("element_type").id() {
        "single_pool_element" | "legacy_single_pool_element" => {
            let legacy = e.get("element_type").id() == "legacy_single_pool_element";
            let procs = parse_procs(e.get("processors"));
            let loc = e.get("location").s();
            let loc = loc.strip_prefix("minecraft:").unwrap_or(loc).to_string();
            Elem::Single { loc, procs, legacy, proj }
        }
        "list_pool_element" => Elem::List { elems: e.get("elements").arr().iter().map(|x| Arc::new(parse_elem(x, Some(proj)))).collect(), proj },
        "feature_pool_element" => Elem::Feature { feat: e.get("feature"), proj },
        _ => Elem::Empty,
    }
}

// ───────── 처리기 (csy) ─────────

pub enum Pred {
    Always,
    Block(u16),
    RandBlock(u16, f32),
    State(S),
    Tag(String),
}

pub enum PosPred {
    Always,
    /// csb: (min_chance, max_chance, min_dist, max_dist, axis 0=x 1=y 2=z)
    AxisLinear(f32, f32, i32, i32, usize),
    /// csl
    Linear(f32, f32, i32, i32),
}

pub struct Rule {
    input: Pred,
    loc: Pred,
    pos: PosPred,
    out: S,
    out_nbt: Option<&'static J>,
}

pub enum Proc {
    Rule(Vec<Rule>),
    Rot(f32),
}

fn parse_pred(j: &J) -> Pred {
    let blk = |j: &J| states::block_index(j.get("block").s()).unwrap_or(u16::MAX);
    match j.get("predicate_type").id() {
        "block_match" => Pred::Block(blk(j)),
        "random_block_match" => Pred::RandBlock(blk(j), j.get("probability").f() as f32),
        "blockstate_match" => Pred::State(states::from_json(j.get("block_state"))),
        "tag_match" => Pred::Tag(j.get("tag").s().strip_prefix("minecraft:").unwrap_or(j.get("tag").s()).to_string()),
        "random_blockstate_match" => Pred::Always, // 풀에는 없음
        _ => Pred::Always,
    }
}

fn parse_procs(j: &'static J) -> Vec<Proc> {
    let mut v = Vec::new();
    for p in j.get("processors").arr() {
        match p.get("processor_type").id() {
            "rule" => {
                let rules = p
                    .get("rules")
                    .arr()
                    .iter()
                    .map(|r| {
                        let pp = r.get("position_predicate");
                        let pos = match pp.get("predicate_type").id() {
                            "axis_aligned_linear_pos" => {
                                let ax = match pp.get("axis").s() {
                                    "x" => 0,
                                    "z" => 2,
                                    _ => 1,
                                };
                                PosPred::AxisLinear(pp.get("min_chance").f() as f32, pp.get("max_chance").f() as f32, pp.get("min_dist").i(), pp.get("max_dist").i(), ax)
                            }
                            "linear_pos" => PosPred::Linear(pp.get("min_chance").f() as f32, pp.get("max_chance").f() as f32, pp.get("min_dist").i(), pp.get("max_dist").i()),
                            _ => PosPred::Always,
                        };
                        let nbt = r.get("output_nbt");
                        Rule {
                            input: parse_pred(r.get("input_predicate")),
                            loc: parse_pred(r.get("location_predicate")),
                            pos,
                            out: states::from_json(r.get("output_state")),
                            out_nbt: if nbt.is_null() { None } else { Some(nbt) },
                        }
                    })
                    .collect();
                v.push(Proc::Rule(rules));
            }
            "block_rot" => v.push(Proc::Rot(p.get("integrity").f() as f32)),
            _ => {}
        }
    }
    v
}

/// csu.a(ceh, Random)
fn test_pred(p: &Pred, s: S, r: &mut R) -> bool {
    match p {
        Pred::Always => true,
        Pred::Block(b) => states::block_of(s) == *b,
        Pred::RandBlock(b, f) => states::block_of(s) == *b && r.next_float() < *f,
        Pred::State(t) => s == *t,
        Pred::Tag(t) => states::in_tag(s, t),
    }
}

/// cso.a(local, world, structurePos, Random)
fn test_pos(p: &PosPred, world: (i32, i32, i32), sp: (i32, i32, i32), r: &mut R) -> bool {
    match *p {
        PosPred::Always => true,
        PosPred::AxisLinear(a, b, lo, hi, ax) => {
            let d = [(world.0 - sp.0).abs(), (world.1 - sp.1).abs(), (world.2 - sp.2).abs()][ax];
            let f = r.next_float();
            f as f64 <= clamped_lerp(a as f64, b as f64, (d as f64 - lo as f64) / (hi as f64 - lo as f64))
        }
        PosPred::Linear(a, b, lo, hi) => {
            // gr.k(gr) distManhattan
            let d = (world.0 - sp.0).abs() + (world.1 - sp.1).abs() + (world.2 - sp.2).abs();
            let f = r.next_float();
            f as f64 <= clamped_lerp(a as f64, b as f64, (d as f64 - lo as f64) / (hi as f64 - lo as f64))
        }
    }
}

// ───────── 틀 속 지그소 블록 ─────────

#[derive(Clone, Debug)]
pub struct JBlock {
    pub pos: (i32, i32, i32),
    /// 회전한 상태 (orientation)
    pub state: S,
    pub name: String,
    pub target: String,
    pub pool: String,
    pub joint: String,
}

fn dir_vec(d: &str) -> (i32, i32, i32) {
    match d {
        "down" => (0, -1, 0),
        "up" => (0, 1, 0),
        "north" => (0, 0, -1),
        "south" => (0, 0, 1),
        "west" => (-1, 0, 0),
        _ => (1, 0, 0),
    }
}

/// bxr.h front · bxr.l top (orientation "front_top")
fn front_top(s: S) -> (&'static str, &'static str) {
    let o = states::prop(s, "orientation").unwrap_or("north_up");
    let mut it = o.splitn(2, '_');
    let f = it.next().unwrap_or("north");
    let t = it.next().unwrap_or("up");
    (intern(f), intern(t))
}

fn intern(d: &str) -> &'static str {
    match d {
        "down" => "down",
        "up" => "up",
        "north" => "north",
        "south" => "south",
        "west" => "west",
        _ => "east",
    }
}

fn opposite(d: &str) -> &'static str {
    match d {
        "down" => "up",
        "up" => "down",
        "north" => "south",
        "south" => "north",
        "west" => "east",
        _ => "west",
    }
}

/// bxr.a(c, c) canAttach
fn can_attach(a: &JBlock, b: &JBlock) -> bool {
    let (fa, ta) = front_top(a.state);
    let (fb, tb) = front_top(b.state);
    let rollable = match a.joint.as_str() {
        "rollable" => true,
        "aligned" => false,
        _ => !matches!(fa, "north" | "south" | "west" | "east"),
    };
    fa == opposite(fb) && (rollable || ta == tb) && a.target == b.name
}

/// java.util.Collections.shuffle(list, rnd) — RandomAccess 갈래
fn coll_shuffle<T>(v: &mut [T], r: &mut R) {
    let n = v.len();
    let mut i = n;
    while i > 1 {
        let j = r.next_int(i as i32) as usize;
        v.swap(i - 1, j);
        i -= 1;
    }
}

/// fastutil ObjectArrays.shuffle — i 가 0 일 때도 nextInt(1) 을 쓴다
fn fu_shuffle<T>(v: &mut [T], r: &mut R) {
    let mut i = v.len();
    while i > 0 {
        i -= 1;
        let p = r.next_int(i as i32 + 1) as usize;
        v.swap(i, p);
    }
}

/// bzm.b(Random) getShuffled
fn rots_shuffled(r: &mut R) -> [Rot; 4] {
    let mut v = [Rot::None, Rot::Cw90, Rot::Cw180, Rot::Ccw90];
    coll_shuffle(&mut v, r);
    v
}

fn add(a: (i32, i32, i32), b: (i32, i32, i32)) -> (i32, i32, i32) {
    (a.0 + b.0, a.1 + b.1, a.2 + b.2)
}

fn tbb(t: &Template, pos: (i32, i32, i32), rot: Rot) -> Bb {
    let b = tp::bbox(t, pos, rot, (0, 0, 0), Mirror::None);
    Bb::new(b.0, b.1, b.2, b.3, b.4, b.5)
}

/// ctb.a(fx, csx, JIGSAW, true) — 팔레트 고르기(new Random(Mth.getSeed(pos))) → 그 팔레트의 지그소 블록 (회전·옮김)
fn template_jigsaws(t: &Template, pos: (i32, i32, i32), rot: Rot) -> Vec<JBlock> {
    if t.palettes.is_empty() {
        return Vec::new();
    }
    let pi = R::new(tp::mth_seed(pos.0, pos.1, pos.2)).next_int(t.palettes.len() as i32) as usize;
    let mut out = Vec::new();
    for b in &t.palettes[pi] {
        if !states::is(b.state, "jigsaw") {
            continue;
        }
        let q = tp::transform(b.pos, Mirror::None, rot, (0, 0, 0));
        let tag = b.tag.as_ref();
        let g = |k: &str| tag.and_then(|t| t.get(k)).map(|x| x.str().to_string()).unwrap_or_default();
        out.push(JBlock {
            pos: add(q, pos),
            state: tp::rotate_state(b.state, Mirror::None, rot),
            name: g("name"),
            target: g("target"),
            pool: g("pool"),
            joint: g("joint"),
        });
    }
    out
}

impl Elem {
    pub fn proj(&self) -> Proj {
        match self {
            Elem::Single { proj, .. } | Elem::List { proj, .. } | Elem::Feature { proj, .. } => *proj,
            Elem::Empty => Proj::Terrain,
        }
    }
    /// coi.a(csw, fx, bzm, Random) getShuffledJigsawBlocks
    fn jigsaws(&self, pos: (i32, i32, i32), rot: Rot, r: &mut R) -> Vec<JBlock> {
        match self {
            Elem::Single { loc, .. } => {
                let Some(t) = tp::get(loc) else { return Vec::new() };
                let mut v = template_jigsaws(&t, pos, rot);
                coll_shuffle(&mut v, r);
                v
            }
            Elem::List { elems, .. } => elems[0].jigsaws(pos, rot, r),
            Elem::Feature { .. } => vec![JBlock {
                pos,
                state: states::with(states::st("jigsaw"), "orientation", "down_south"),
                name: "minecraft:bottom".into(),
                target: "minecraft:empty".into(),
                pool: "minecraft:empty".into(),
                joint: "rollable".into(),
            }],
            Elem::Empty => Vec::new(),
        }
    }
    /// coi.a(csw, fx, bzm) getBoundingBox
    fn bbox(&self, pos: (i32, i32, i32), rot: Rot) -> Bb {
        match self {
            Elem::Single { loc, .. } => match tp::get(loc) {
                Some(t) => tbb(&t, pos, rot),
                None => Bb::new(pos.0, pos.1, pos.2, pos.0, pos.1, pos.2),
            },
            Elem::List { elems, .. } => {
                let mut b = Bb::unknown();
                for e in elems {
                    b.expand(&e.bbox(pos, rot));
                }
                b
            }
            Elem::Feature { .. } => Bb::new(pos.0, pos.1, pos.2, pos.0, pos.1, pos.2),
            Elem::Empty => Bb::unknown(),
        }
    }
    /// coi.f() getGroundLevelDelta
    fn gld(&self) -> i32 {
        1
    }
    /// coi.a(csw, bsr, bsn, cfy, pos, pivot, rot, cbb, Random, keepJigsaws=false) place
    #[allow(clippy::too_many_arguments)]
    fn place(&self, c: &mut Ctx, r: &mut R, pos: (i32, i32, i32), pivot: (i32, i32, i32), rot: Rot, cbb: &Bb) -> bool {
        match self {
            Elem::Single { loc, procs, legacy, proj } => {
                let Some(t) = tp::get(loc) else { return false };
                place_template(c, r, &t, pos, pivot, rot, cbb, procs, *legacy, *proj)
            }
            Elem::List { elems, .. } => {
                for e in elems {
                    if !e.place(c, r, pos, pivot, rot, cbb) {
                        return false;
                    }
                }
                true
            }
            Elem::Feature { feat, .. } => feature::place(c, r, feat, pos),
            Elem::Empty => true,
        }
    }
}

impl Pool {
    /// cok.a(csw) getMaxSize — 회전 없는 원점 상자 높이 중 최대 (빈 요소는 int 넘침으로 2)
    fn max_size(&self) -> i32 {
        *self.max.get_or_init(|| {
            self.templates
                .iter()
                .map(|e| {
                    let b = e.bbox((0, 0, 0), Rot::None);
                    b.y1.wrapping_sub(b.y0).wrapping_add(1)
                })
                .max()
                .unwrap_or(0)
        })
    }
    /// cok.b(Random) getShuffledTemplates
    fn shuffled(&self, r: &mut R) -> Vec<Arc<Elem>> {
        let mut v = self.templates.clone();
        fu_shuffle(&mut v, r);
        v
    }
}

// ───────── 조각 (cro) ─────────

#[derive(Clone, Copy, Debug)]
pub struct Junction {
    pub x: i32,
    pub gy: i32,
    pub z: i32,
    pub dy: i32,
    pub proj: Proj,
}

pub struct PoolPiece {
    pub elem: Arc<Elem>,
    pub pos: (i32, i32, i32),
    pub gld: i32,
    pub rot: Rot,
    pub bb: Bb,
    pub junctions: Vec<Junction>,
    /// 구조물 시작 조각의 초기 몹 생성 표시 (한 번만 실행)
    pub init_mobs: Option<&'static str>,
}

impl PoolPiece {
    pub fn shift(&mut self, dx: i32, dy: i32, dz: i32) {
        self.bb.shift(dx, dy, dz);
        self.pos = add(self.pos, (dx, dy, dz));
    }
    /// cro.a(bsr,bsn,cfy,Random,cra,brd,fx) postProcess
    pub fn place(&mut self, c: &mut Ctx, r: &mut R, cbb: &Bb, origin: (i32, i32, i32)) -> bool {
        let e = self.elem.clone();
        let ok = e.place(c, r, self.pos, origin, self.rot, cbb);
        if let Some("minecraft:pillager_outpost") = self.init_mobs {
            let ctr = self.bb.center();
            let wy = c.height(Hm::MotionBlockingNoLeaves, ctr.0, ctr.2).max(self.bb.y0 + 1);
            if cbb.has(ctr.0, wy, ctr.2) {
                self.init_mobs = None;
                for ent in super::struct_mobs::pillager_outpost_mobs(ctr.0, wy, ctr.2, r) {
                    c.reg.add_entity(ent);
                }
            }
        }
        ok
    }
}

// ───────── 짓기 (coe) ─────────

/// 남은 자리 (VoxelShape: 바깥 상자 − 놓인 상자들) — 칸 단위로 같다
struct Free {
    outer: Bb,
    removed: Vec<Bb>,
}

impl Free {
    /// dde.c(free, box.deflate(0.25), ONLY_SECOND) 가 false = 상자 칸이 모두 남은 자리
    fn fits(&self, b: &Bb) -> bool {
        b.x0 >= self.outer.x0
            && b.y0 >= self.outer.y0
            && b.z0 >= self.outer.z0
            && b.x1 <= self.outer.x1
            && b.y1 <= self.outer.y1
            && b.z1 <= self.outer.z1
            && !self.removed.iter().any(|o| o.hits(b))
    }
}

type FreeRef = Rc<RefCell<Option<Free>>>;

struct Placer<'a> {
    max_depth: i32,
    t: &'a mut Terrain,
    r: &'a mut R,
    list: Vec<PoolPiece>,
    queue: VecDeque<(usize, FreeRef, i32)>,
}

impl Placer<'_> {
    fn base_height(&mut self, x: i32, z: i32) -> i32 {
        self.t.base_height(x, z, Hm::WorldSurfaceWg)
    }

    /// coe.c.a(cro, MutableObject, int, int, boolean) tryPlacingChildren
    fn children(&mut self, pi: usize, free: FreeRef, depth: i32, hack: bool) {
        let (elem, pos, rot, bb, pgld) = {
            let p = &self.list[pi];
            (p.elem.clone(), p.pos, p.rot, p.bb, p.gld)
        };
        let a2 = elem.proj();
        let bl3 = a2 == Proj::Rigid;
        let inner: FreeRef = Rc::new(RefCell::new(None));
        let n4 = bb.y0;
        let jigs = elem.jigsaws(pos, rot, self.r);
        'block0: for c3 in jigs {
            let (front, _) = front_top(c3.state);
            let dv = dir_vec(front);
            let fx3 = c3.pos;
            let fx4 = add(fx3, dv);
            let n6 = fx3.1 - n4;
            let mut n7 = -1;
            let Some(pool_a) = pool(&c3.pool) else { continue };
            if pool_a.templates.is_empty() && norm(&c3.pool) != "minecraft:empty" {
                continue;
            }
            let Some(pool_b) = pool(&pool_a.fallback) else { continue };
            if pool_b.templates.is_empty() && norm(&pool_a.fallback) != "minecraft:empty" {
                continue;
            }
            let bl4 = bb.has(fx4.0, fx4.1, fx4.2);
            let mo3: FreeRef = if bl4 {
                if inner.borrow().is_none() {
                    *inner.borrow_mut() = Some(Free { outer: bb, removed: Vec::new() });
                }
                inner.clone()
            } else {
                free.clone()
            };
            let mut cands: Vec<Arc<Elem>> = Vec::new();
            if depth != self.max_depth {
                cands.extend(pool_a.shuffled(self.r));
            }
            cands.extend(pool_b.shuffled(self.r));
            for coi3 in cands {
                if matches!(*coi3, Elem::Empty) {
                    break;
                }
                for rot3 in rots_shuffled(self.r) {
                    let list = coi3.jigsaws((0, 0, 0), rot3, self.r);
                    let bb3 = coi3.bbox((0, 0, 0), rot3);
                    let n8 = if !hack || bb3.y1.wrapping_sub(bb3.y0).wrapping_add(1) > 16 {
                        0
                    } else {
                        list.iter()
                            .map(|c2| {
                                let (f2, _) = front_top(c2.state);
                                let q = add(c2.pos, dir_vec(f2));
                                if !bb3.has(q.0, q.1, q.2) {
                                    return 0;
                                }
                                let pa = pool(&c2.pool);
                                let n2 = pa.map(|p| p.max_size()).unwrap_or(0);
                                let n3 = pa.and_then(|p| pool(&p.fallback)).map(|p| p.max_size()).unwrap_or(0);
                                n2.max(n3)
                            })
                            .max()
                            .unwrap_or(0)
                    };
                    for c4 in &list {
                        if !can_attach(&c3, c4) {
                            continue;
                        }
                        let fx5 = c4.pos;
                        let fx6 = (fx4.0 - fx5.0, fx4.1 - fx5.1, fx4.2 - fx5.2);
                        let bb4 = coi3.bbox(fx6, rot3);
                        let n12 = bb4.y0;
                        let a3 = coi3.proj();
                        let bl5 = a3 == Proj::Rigid;
                        let n13 = fx5.1;
                        let n14 = n6 - n13 + dv.1;
                        let n11 = if bl3 && bl5 {
                            n4 + n14
                        } else {
                            if n7 == -1 {
                                n7 = self.base_height(fx3.0, fx3.2);
                            }
                            n7 - n13
                        };
                        let n15 = n11 - n12;
                        let mut bb5 = bb4.moved(0, n15, 0);
                        let fx7 = add(fx6, (0, n15, 0));
                        if n8 > 0 {
                            let n10 = (n8 + 1).max(bb5.y1 - bb5.y0);
                            bb5.y1 = bb5.y0 + n10;
                        }
                        {
                            let f = mo3.borrow();
                            if !f.as_ref().is_some_and(|f| f.fits(&bb5)) {
                                continue;
                            }
                        }
                        mo3.borrow_mut().as_mut().unwrap().removed.push(bb5);
                        let n10 = pgld;
                        let n16 = if bl5 { n10 - n14 } else { coi3.gld() };
                        let n9 = if bl3 {
                            n4 + n6
                        } else if bl5 {
                            n11 + n13
                        } else {
                            if n7 == -1 {
                                n7 = self.base_height(fx3.0, fx3.2);
                            }
                            n7 + n14 / 2
                        };
                        self.list[pi].junctions.push(Junction { x: fx4.0, gy: n9 - n6 + n10, z: fx4.2, dy: n14, proj: a3 });
                        let mut np = PoolPiece { elem: coi3.clone(), pos: fx7, gld: n16, rot: rot3, bb: bb5, junctions: Vec::new(), init_mobs: None };
                        np.junctions.push(Junction { x: fx3.0, gy: n9 - n13 + n16, z: fx3.2, dy: -n14, proj: a2 });
                        self.list.push(np);
                        if depth + 1 > self.max_depth {
                            continue 'block0;
                        }
                        let ni = self.list.len() - 1;
                        self.queue.push_back((ni, mo3.clone(), depth + 1));
                        continue 'block0;
                    }
                }
            }
        }
    }
}

/// cjx.a.a(…) generatePieces → coe.a(gn, cmc, factory, cfy, csw, fx, list, Random, hack, project)
pub fn generate(s: &mut StartRec, r: &mut R, t: &mut Terrain, _seed: i64, configured: &str) {
    if !tp::available() {
        return;
    }
    let kind = super::structure::kind_of(configured);
    let (y0, hack, project) = match kind {
        "minecraft:bastion_remnant" => (33, false, false),
        _ => (0, true, true),
    };
    let cf = super::structure::config(configured);
    let size = cf.get("size").i();
    let Some(start) = pool(cf.get("start_pool").get("name").s()) else { return };
    let pos = (s.cx * 16, y0, s.cz * 16);
    // bzm.a(Random) → cok.a(Random)
    let rot = Rot::from(r.next_int(4));
    if start.templates.is_empty() {
        return;
    }
    let elem = start.templates[r.next_int(start.templates.len() as i32) as usize].clone();
    let bb = elem.bbox(pos, rot);
    let init_mobs = (kind == "minecraft:pillager_outpost").then_some(kind);
    let mut p = PoolPiece { elem: elem.clone(), pos, gld: elem.gld(), rot, bb, junctions: Vec::new(), init_mobs };
    let n2 = (bb.x1 + bb.x0) / 2;
    let n3 = (bb.z1 + bb.z0) / 2;
    let n4 = if project { pos.1 + t.base_height(n2, n3, Hm::WorldSurfaceWg) } else { pos.1 };
    let n5 = bb.y0 + p.gld;
    p.shift(0, n4 - n5, 0);
    let bb = p.bb;
    let mut pl = Placer { max_depth: size, t, r, list: vec![p], queue: VecDeque::new() };
    if size > 0 {
        let outer = Bb::new(n2 - 80, n4 - 80, n3 - 80, n2 + 80, n4 + 80, n3 + 80);
        let free = Rc::new(RefCell::new(Some(Free { outer, removed: vec![bb] })));
        pl.queue.push_back((0, free, 0));
        while let Some((i, f, d)) = pl.queue.pop_front() {
            pl.children(i, f, d, hack);
        }
    }
    let list = std::mem::take(&mut pl.list);
    s.pieces = list.into_iter().map(super::piece::Piece::Pool).collect();
    s.pad = 12;
    s.calc_bb();
}

// ───────── 틀 놓기 (ctb.a(bsk, fx, fx, csx, Random, int) + processBlockInfos) ─────────

struct Info {
    pos: (i32, i32, i32),
    state: S,
    tag: Option<tp::Nbt>,
    /// RuleProcessor output_nbt (JSON)
    jtag: Option<&'static J>,
}

/// 지그소 블록의 final_state 문자열 ("minecraft:oak_log[axis=y]")
fn parse_state(s: &str) -> S {
    let (name, props) = match s.find('[') {
        Some(i) => (&s[..i], s[i + 1..].trim_end_matches(']')),
        None => (s, ""),
    };
    let kv: Vec<(&str, &str)> = props.split(',').filter(|x| !x.is_empty()).filter_map(|x| x.split_once('=')).collect();
    states::state(name, &kv)
}

#[allow(clippy::too_many_arguments)]
fn place_template(c: &mut Ctx, r: &mut R, t: &Template, pos: (i32, i32, i32), pivot: (i32, i32, i32), rot: Rot, cbb: &Bb, procs: &[Proc], legacy: bool, proj: Proj) -> bool {
    if t.palettes.is_empty() || t.size.0 < 1 || t.size.1 < 1 || t.size.2 < 1 {
        return false;
    }
    let pi = R::new(tp::mth_seed(pos.0, pos.1, pos.2)).next_int(t.palettes.len() as i32) as usize;
    let list = &t.palettes[pi];
    if list.is_empty() {
        return false;
    }
    let air = states::block_index("air").unwrap_or(0);
    let sblock = states::block_index("structure_block").unwrap_or(u16::MAX);
    let svoid = states::block_index("structure_void").unwrap_or(u16::MAX);
    let jig = states::block_index("jigsaw").unwrap_or(u16::MAX);
    let water = states::st("water");
    for b in list {
        // processBlockInfos: 처리기 차례 = [BlockIgnore(구조물 블록) (legacy 는 빼고)] JigsawReplacement, 요소 처리기들, (지형 맞춤) Gravity, [legacy: BlockIgnore(공기+구조물 블록)]
        let wp = add(tp::transform(b.pos, Mirror::None, rot, (0, 0, 0)), pos);
        let mut cur = Info { pos: wp, state: b.state, tag: b.tag.clone(), jtag: None };
        let mut keep = true;
        if !legacy && states::block_of(cur.state) == sblock {
            keep = false;
        }
        if keep && states::block_of(cur.state) == jig {
            let fs = cur.tag.as_ref().and_then(|t| t.get("final_state")).map(|x| x.str().to_string()).unwrap_or_else(|| "minecraft:air".into());
            let ns = parse_state(&fs);
            if states::block_of(ns) == svoid {
                keep = false;
            } else {
                cur = Info { pos: cur.pos, state: ns, tag: None, jtag: None };
            }
        }
        if keep {
            for p in procs {
                match p {
                    Proc::Rule(rules) => {
                        let mut rr = R::new(tp::mth_seed(cur.pos.0, cur.pos.1, cur.pos.2));
                        let here = c.get(cur.pos.0, cur.pos.1, cur.pos.2);
                        for ru in rules {
                            if test_pred(&ru.input, cur.state, &mut rr) && test_pred(&ru.loc, here, &mut rr) && test_pos(&ru.pos, cur.pos, pivot, &mut rr) {
                                cur = Info { pos: cur.pos, state: ru.out, tag: None, jtag: ru.out_nbt };
                                break;
                            }
                        }
                    }
                    Proc::Rot(f) => {
                        let mut rr = R::new(tp::mth_seed(cur.pos.0, cur.pos.1, cur.pos.2));
                        if !(*f >= 1.0 || rr.next_float() <= *f) {
                            keep = false;
                            break;
                        }
                    }
                }
            }
        }
        if keep && proj == Proj::Terrain {
            // csi: 영역의 WORLD_SURFACE_WG + (-1) + 틀 속 y
            let h = c.height(Hm::WorldSurfaceWg, cur.pos.0, cur.pos.2);
            cur.pos.1 = h - 1 + b.pos.1;
        }
        if keep && legacy {
            let bi = states::block_of(cur.state);
            if bi == air || bi == sblock {
                keep = false;
            }
        }
        if !keep {
            continue;
        }
        let w = cur.pos;
        if !cbb.has(w.0, w.1, w.2) {
            continue;
        }
        let before = c.get(w.0, w.1, w.2);
        let mut s = tp::rotate_state(cur.state, Mirror::None, rot);
        // byc.a placeLiquid — 물 원천 칸이면 잠김 (흐르는 물 고리는 없음 — 미확인)
        if before == water && states::has_prop(s, "waterlogged") && states::prop(s, "waterlogged") == Some("false") {
            s = states::with_b(s, "waterlogged", true);
        }
        c.set(w.0, w.1, w.2, s);
        let has_nbt = cur.tag.is_some() || cur.jtag.is_some();
        if has_nbt && tile_container(s) {
            let loot = cur
                .tag
                .as_ref()
                .and_then(|t| t.get("LootTable"))
                .map(|x| x.str().to_string())
                .or_else(|| cur.jtag.map(|j| j.get("LootTable").s().to_string()).filter(|x| !x.is_empty()));
            let seed = r.next_long();
            let id: &'static str = if states::is(s, "chest") || states::is(s, "trapped_chest") { "chest" } else { "container" };
            c.reg.add_tile(Tile { x: w.0, y: w.1, z: w.2, id, loot: loot.map(|l| (l, seed)), spawner: None });
        }
    }
    for e in &t.entities {
        let mut wp = add(tp::transform(e.block_pos, Mirror::None, rot, (0, 0, 0)), pos);
        let terrain_y = if proj == Proj::Terrain {
            let h = c.height(Hm::WorldSurfaceWg, wp.0, wp.2);
            wp.1 = h - 1 + e.block_pos.1;
            Some(wp.1)
        } else {
            None
        };
        if cbb.has(wp.0, wp.1, wp.2) {
            c.reg.add_entity(super::struct_mobs::from_template_entity(e, pos, rot, Mirror::None, (0, 0, 0), terrain_y));
        }
    }
    true
}

/// cdd RandomizableContainerBlockEntity 를 갖는 블록
fn tile_container(s: S) -> bool {
    let n = states::block_name(s);
    matches!(n, "chest" | "trapped_chest" | "barrel" | "dispenser" | "dropper" | "hopper") || n.ends_with("shulker_box")
}

// ───────── 수염 (cho.fillFromNoise 의 구조물 몫) ─────────

/// cho.i 24³ 표 (float 로 저장)
fn beard_table() -> &'static [f32] {
    static T: OnceLock<Vec<f32>> = OnceLock::new();
    T.get_or_init(|| {
        let mut v = vec![0f32; 13824];
        for i2 in 0..24 {
            for i3 in 0..24 {
                for i4 in 0..24 {
                    v[(i2 * 24 * 24 + i3 * 24 + i4) as usize] = contribution(i3 - 12, i4 - 12, i2 - 12) as f32;
                }
            }
        }
        v
    })
}

/// cho.b(int,int,int) computeContribution
fn contribution(x: i32, y: i32, z: i32) -> f64 {
    let d2 = (x * x + z * z) as f64;
    let d3 = y as f64 + 0.5;
    let d4 = d3 * d3;
    let d5 = (-(d4 / 16.0 + d2 / 16.0)).exp();
    let d6 = -d3 * fast_inv_sqrt(d4 / 2.0 + d2 / 2.0) / 2.0;
    d6 * d5
}

/// cho.a(int,int,int) getContribution
fn beard_at(x: i32, y: i32, z: i32) -> f64 {
    let (a, b, cc) = (x + 12, y + 12, z + 12);
    if !(0..24).contains(&a) || !(0..24).contains(&b) || !(0..24).contains(&cc) {
        return 0.0;
    }
    beard_table()[(cc * 24 * 24 + a * 24 + b) as usize] as f64
}

/// 한 청크의 수염 재료 — (상자, 바닥 보정) 목록과 접합점 목록
#[derive(Default)]
pub struct Beard {
    pieces: Vec<(Bb, i32)>,
    junctions: Vec<(i32, i32, i32)>,
}

impl Beard {
    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty() && self.junctions.is_empty()
    }
    /// cho 의 d12 += … 부분
    pub fn value(&self, x: i32, y: i32, z: i32) -> f64 {
        let mut d = 0.0;
        for (b, g) in &self.pieces {
            let dx = 0.max((b.x0 - x).max(x - b.x1));
            let dy = y - (b.y0 + g);
            let dz = 0.max((b.z0 - z).max(z - b.z1));
            d += beard_at(dx, dy, dz) * 0.8;
        }
        for &(jx, jy, jz) in &self.junctions {
            d += beard_at(x - jx, y - jy, z - jz) * 0.4;
        }
        d
    }
}

/// cho.a(bry, bsn, cfw) 앞부분 — cla.t (약탈자 전초기지·마을·네더 화석) 시작들 중 이 청크를 참조하는 것
pub fn beard_for(starts: &super::piece::Starts, t: &mut Terrain, seed: i64, cx: i32, cz: i32) -> Beard {
    let mut out = Beard::default();
    let (n2, n3) = (cx << 4, cz << 4);
    for kind in ["minecraft:pillager_outpost", "minecraft:village"] {
        for s in starts.referencing(t, seed, kind, cx, cz) {
            let s = s.lock().unwrap();
            for p in &s.pieces {
                let super::piece::Piece::Pool(pp) = p else { continue };
                // cru.a(brd, 12) isCloseToChunk
                if !pp.bb.hits_xz(n2 - 12, n3 - 12, n2 + 15 + 12, n3 + 15 + 12) {
                    continue;
                }
                if pp.elem.proj() == Proj::Rigid {
                    out.pieces.push((pp.bb, pp.gld));
                }
                for j in &pp.junctions {
                    if j.x <= n2 - 12 || j.z <= n3 - 12 || j.x >= n2 + 15 + 12 || j.z >= n3 + 15 + 12 {
                        continue;
                    }
                    out.junctions.push((j.x, j.gy, j.z));
                }
            }
        }
    }
    out
}
