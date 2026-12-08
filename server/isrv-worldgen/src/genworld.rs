//! 장식 중 정품 World/Chunk.setBlockState 가 덤으로 하는 일 흉내.
//!
//! - Chunk.setBlockState(amy.a): 블록 종류가 바뀌면 옛 블록 breakBlock, 새 블록 onBlockAdded
//!   - 잎(ahs)·통나무(ahw) breakBlock: 둘레 잎에 check_decay (flag 4)
//!   - 액체(ahv/agl/ajw) onBlockAdded: 용암 굳기(checkForMixing), 흐르는 액체는 scheduleUpdate
//!   - 모래·자갈(agr) onBlockAdded/onNeighborBlockChange: scheduleUpdate
//! - World.setBlockState flag 1: 이웃 6칸(서·동·아래·위·북·남) onNeighborBlockChange
//! - World.forceBlockUpdateTick(adm.a(afh,cj,Random)): 샘(apr)이 부른다. 그동안 scheduledUpdatesAreImmediate
//!   이라 예약 갱신이 그 자리에서 돌아 — 물·용암이 생성 중에 끝까지 흐르고, 자갈은 BlockFalling.fallInstantly
//!   (populate 동안 참) 로 바로 떨어진다. 그 밖의 예약 갱신은 정품에서도 월드 틱 몫이라 하지 않는다.
//!
//! 식물·덩굴·눈이 받침을 잃고 떨어지는 onNeighborBlockChange 는 흉내내지 않는다 (액체·자갈 흐름이
//! 받침 블록을 바꾸는 일이 거의 없음 — docs 「다른 점」).

use crate::blocks::*;
use crate::WorldAccess;

/// World.doesBlockHaveSolidTopSurface
pub fn solid_top(s: u16) -> bool {
    let id = id_of(s);
    let m = mat_of(s);
    // Material.isOpaque = !translucent && blocksMovement (잎·얼음·유리는 translucent)
    let opaque = m.blocks_movement() && !matches!(m, Mat::Leaves | Mat::Ice) && !matches!(id, 20 | 95);
    if opaque && is_full_cube(s) {
        return true;
    }
    match id {
        53 | 67 | 108 | 109 | 114 | 128 | 134 | 135 | 136 | 156 | 163 | 164 | 180 => meta_of(s) & 4 != 0,
        44 | 126 | 182 => meta_of(s) & 8 != 0,
        154 => true,
        78 => meta_of(s) == 6,
        _ => false,
    }
}

pub const RAIL: u16 = 66;

fn is_rail(s: u16) -> bool {
    matches!(id_of(s), 66 | 27 | 28 | 157)
}

/// afe.a BlockRailBase.Rail (모양 0 남북 1 동서 2 동오름 3 서오름 4 북오름 5 남오름 6 남동 7 남서 8 북서 9 북동)
struct Rail {
    pos: (i32, i32, i32),
    state: u16,
    /// afe.a isPowered (전동·감지·활성 레일: 굽지 않음)
    powered_kind: bool,
    conns: Vec<(i32, i32, i32)>,
}

fn rail_shape(s: u16) -> u16 {
    if id_of(s) == RAIL { meta_of(s) } else { meta_of(s) & 7 }
}

impl Rail {
    fn new<W: WorldAccess>(_g: &mut GenWorld<W>, pos: (i32, i32, i32), state: u16) -> Rail {
        let mut r = Rail { pos, state, powered_kind: id_of(state) != RAIL, conns: Vec::new() };
        r.set_conns(rail_shape(state));
        r
    }
    fn set_conns(&mut self, shape: u16) {
        let (x, y, z) = self.pos;
        let (n, s, w, e) = ((x, y, z - 1), (x, y, z + 1), (x - 1, y, z), (x + 1, y, z));
        let up = |p: (i32, i32, i32)| (p.0, p.1 + 1, p.2);
        self.conns = match shape {
            0 => vec![n, s],
            1 => vec![w, e],
            2 => vec![w, up(e)],
            3 => vec![up(w), e],
            4 => vec![up(n), s],
            5 => vec![n, up(s)],
            6 => vec![e, s],
            7 => vec![w, s],
            8 => vec![w, n],
            9 => vec![e, n],
            _ => vec![],
        };
    }
    /// c(): 되돌아 이어지지 않는 연결 지우기
    fn prune<W: WorldAccess>(&mut self, g: &mut GenWorld<W>) {
        let mut i = 0;
        while i < self.conns.len() {
            match Rail::find(g, self.conns[i]) {
                Some(o) if o.connected_to(self.pos) => {
                    self.conns[i] = o.pos;
                    i += 1;
                }
                _ => {
                    self.conns.remove(i);
                }
            }
        }
    }
    fn find<W: WorldAccess>(g: &mut GenWorld<W>, p: (i32, i32, i32)) -> Option<Rail> {
        for q in [p, (p.0, p.1 + 1, p.2), (p.0, p.1 - 1, p.2)] {
            let s = g.get(q.0, q.1, q.2);
            if is_rail(s) {
                return Some(Rail::new(g, q, s));
            }
        }
        None
    }
    /// c(cj): 같은 x,z 로 이어졌나
    fn connected_to(&self, p: (i32, i32, i32)) -> bool {
        self.conns.iter().any(|c| c.0 == p.0 && c.2 == p.2)
    }
    /// b(Rail) canConnectTo
    fn can_connect(&self, other: &Rail) -> bool {
        self.connected_to(other.pos) || self.conns.len() != 2
    }
    /// d(cj)
    fn try_side<W: WorldAccess>(&self, g: &mut GenWorld<W>, p: (i32, i32, i32)) -> bool {
        match Rail::find(g, p) {
            None => false,
            Some(mut o) => {
                o.prune(g);
                o.can_connect(self)
            }
        }
    }
    fn ascend<W: WorldAccess>(&self, g: &mut GenWorld<W>, mut d: Option<u16>) -> u16 {
        let (x, y, z) = self.pos;
        if d == Some(0) {
            if is_rail(g.get(x, y + 1, z - 1)) {
                d = Some(4);
            }
            if is_rail(g.get(x, y + 1, z + 1)) {
                d = Some(5);
            }
        }
        if d == Some(1) {
            if is_rail(g.get(x + 1, y + 1, z)) {
                d = Some(2);
            }
            if is_rail(g.get(x - 1, y + 1, z)) {
                d = Some(3);
            }
        }
        d.unwrap_or(0)
    }
    fn with_shape(&self, d: u16) -> u16 {
        if id_of(self.state) == RAIL { st(RAIL, d) } else { (self.state & !7) | d }
    }
    /// c(Rail) connectTo
    fn connect<W: WorldAccess>(&mut self, g: &mut GenWorld<W>, other: &Rail) {
        self.conns.push(other.pos);
        let (x, y, z) = self.pos;
        let (fn_, fs, fw, fe) = (self.connected_to((x, y, z - 1)), self.connected_to((x, y, z + 1)), self.connected_to((x - 1, y, z)), self.connected_to((x + 1, y, z)));
        let mut d = None;
        if fn_ || fs {
            d = Some(0);
        }
        if fw || fe {
            d = Some(1);
        }
        if !self.powered_kind {
            if fs && fe && !fn_ && !fw {
                d = Some(6);
            }
            if fs && fw && !fn_ && !fe {
                d = Some(7);
            }
            if fn_ && fw && !fs && !fe {
                d = Some(8);
            }
            if fn_ && fe && !fs && !fw {
                d = Some(9);
            }
        }
        let d = self.ascend(g, d);
        self.state = self.with_shape(d);
        g.set_flags(x, y, z, self.state, 3);
    }
    /// a(boolean powered, boolean initial)
    fn refresh<W: WorldAccess>(&mut self, g: &mut GenWorld<W>, powered: bool, initial: bool) {
        let (x, y, z) = self.pos;
        let (fn_, fs, fw, fe) = (self.try_side(g, (x, y, z - 1)), self.try_side(g, (x, y, z + 1)), self.try_side(g, (x - 1, y, z)), self.try_side(g, (x + 1, y, z)));
        let mut d = None;
        if (fn_ || fs) && !fw && !fe {
            d = Some(0);
        }
        if (fw || fe) && !fn_ && !fs {
            d = Some(1);
        }
        if !self.powered_kind {
            if fs && fe && !fn_ && !fw {
                d = Some(6);
            }
            if fs && fw && !fn_ && !fe {
                d = Some(7);
            }
            if fn_ && fw && !fs && !fe {
                d = Some(8);
            }
            if fn_ && fe && !fs && !fw {
                d = Some(9);
            }
        }
        if d.is_none() {
            if fn_ || fs {
                d = Some(0);
            }
            if fw || fe {
                d = Some(1);
            }
            if !self.powered_kind {
                if powered {
                    if fs && fe {
                        d = Some(6);
                    }
                    if fw && fs {
                        d = Some(7);
                    }
                    if fe && fn_ {
                        d = Some(9);
                    }
                    if fn_ && fw {
                        d = Some(8);
                    }
                } else {
                    if fn_ && fw {
                        d = Some(8);
                    }
                    if fe && fn_ {
                        d = Some(9);
                    }
                    if fw && fs {
                        d = Some(7);
                    }
                    if fs && fe {
                        d = Some(6);
                    }
                }
            }
        }
        let d = self.ascend(g, d);
        self.set_conns(d);
        self.state = self.with_shape(d);
        if initial || g.get(x, y, z) != self.state {
            g.set_flags(x, y, z, self.state, 3);
            let me = Rail { pos: self.pos, state: self.state, powered_kind: self.powered_kind, conns: self.conns.clone() };
            for i in 0..self.conns.len() {
                if let Some(mut o) = Rail::find(g, self.conns[i]) {
                    o.prune(g);
                    if o.can_connect(&me) {
                        o.connect(g, &me);
                    }
                }
            }
        }
    }
}

pub struct GenWorld<'a, W: WorldAccess> {
    pub w: &'a mut W,
    /// World.scheduledUpdatesAreImmediate (adm.e)
    immediate: bool,
    /// agl.a — adjacentSourceBlocks (블록 객체 필드라 갱신마다 0 으로)
    adj: i32,
}

const HORIZ: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)]; // N E S W (EnumFacing.Plane.HORIZONTAL)
/// EnumSet<EnumFacing> 순회 순서 (서수: N S W E) 를 HORIZ 색인으로
const ENUMSET_ORDER: [usize; 4] = [0, 2, 3, 1];

fn is_leaf(id: u16) -> bool {
    id == LEAVES || id == LEAVES2
}

impl<'a, W: WorldAccess> GenWorld<'a, W> {
    pub fn new(w: &'a mut W) -> Self {
        GenWorld { w, immediate: false, adj: 0 }
    }

    #[inline]
    fn get(&mut self, x: i32, y: i32, z: i32) -> u16 {
        self.w.get_block(x, y, z)
    }

    /// World.setBlockState(pos, state, flags). 바뀌었으면 true
    pub fn set_flags(&mut self, x: i32, y: i32, z: i32, state: u16, flags: u8) -> bool {
        if !(0..256).contains(&y) {
            return false;
        }
        let old = self.w.get_block(x, y, z);
        if old == state {
            return false;
        }
        self.w.set_block(x, y, z, state);
        let (o, n) = (id_of(old), id_of(state));
        if o != n {
            // breakBlock (옛 블록) → onBlockAdded (새 블록) — amy.a 순서
            if is_leaf(o) {
                self.mark_leaves(x, y, z, 1);
            } else if o == LOG || o == LOG2 {
                self.mark_leaves(x, y, z, 4);
            }
            self.on_block_added(x, y, z, state);
        }
        if flags & 1 != 0 {
            self.notify_neighbors(x, y, z);
        }
        true
    }

    fn mark_leaves(&mut self, x: i32, y: i32, z: i32, r: i32) {
        if !self.w.area_loaded(x - r - 1, z - r - 1, x + r + 1, z + r + 1) {
            return;
        }
        for dx in -r..=r {
            for dy in -r..=r {
                for dz in -r..=r {
                    let s = self.w.get_block(x + dx, y + dy, z + dz);
                    if is_leaf(id_of(s)) && s & 8 == 0 {
                        // flag 4: 같은 블록이라 훅 없음
                        self.w.set_block(x + dx, y + dy, z + dz, s | 8);
                    }
                }
            }
        }
    }

    fn on_block_added(&mut self, x: i32, y: i32, z: i32, s: u16) {
        match id_of(s) {
            FLOWING_WATER | FLOWING_LAVA => {
                if !self.mix(x, y, z, s) {
                    self.schedule(x, y, z, id_of(s));
                }
            }
            WATER | LAVA => {
                self.mix(x, y, z, s);
            }
            SAND | GRAVEL => self.schedule(x, y, z, id_of(s)),
            // agk BlockTorch.onBlockAdded → checkForDrop: 붙을 데가 없으면 setBlockToAir (flag 3, 아이템은 world rand)
            TORCH => {
                if !self.torch_can_stay(x, y, z, meta_of(s)) {
                    self.set_flags(x, y, z, AIR, 3);
                }
            }
            // afe BlockRailBase.onBlockAdded → new Rail(…).func_180364_a(isBlockPowered, true)
            RAIL => {
                let mut r = Rail::new(self, (x, y, z), s);
                r.refresh(self, false, true);
            }
            _ => {}
        }
    }

    /// agk.b(adm, cj, cq) canPlaceAt — meta 1 동 2 서 3 남 4 북 5 위
    fn torch_can_stay(&mut self, x: i32, y: i32, z: i32, meta: u16) -> bool {
        match meta {
            1 => is_normal_cube(self.get(x - 1, y, z)),
            2 => is_normal_cube(self.get(x + 1, y, z)),
            3 => is_normal_cube(self.get(x, y, z - 1)),
            4 => is_normal_cube(self.get(x, y, z + 1)),
            5 => {
                let b = self.get(x, y - 1, z);
                solid_top(b) || matches!(id_of(b), 85 | 113 | 188..=192 | 20 | 139 | 95)
            }
            _ => false,
        }
    }

    /// adm.c(cj, afh) — 서·동·아래·위·북·남
    fn notify_neighbors(&mut self, x: i32, y: i32, z: i32) {
        for (dx, dy, dz) in [(-1, 0, 0), (1, 0, 0), (0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1)] {
            self.on_neighbor_change(x + dx, y + dy, z + dz);
        }
    }

    fn on_neighbor_change(&mut self, x: i32, y: i32, z: i32) {
        if !(0..256).contains(&y) {
            return;
        }
        let s = self.get(x, y, z);
        match id_of(s) {
            // ajw.a: 굳지 않으면 updateLiquid (흐르는 블록으로 + 예약)
            WATER | LAVA => {
                if !self.mix(x, y, z, s) {
                    let dynamic = id_of(s) - 1;
                    self.set_flags(x, y, z, st(dynamic, meta_of(s)), 2);
                    self.schedule(x, y, z, dynamic);
                }
            }
            FLOWING_WATER | FLOWING_LAVA => {
                self.mix(x, y, z, s);
            }
            SAND | GRAVEL => self.schedule(x, y, z, id_of(s)),
            // agk onNeighborBlockChange → onNeighborChangeInternal: 받침이 없어졌으면 같은 checkForDrop
            TORCH => {
                if !self.torch_can_stay(x, y, z, meta_of(s)) {
                    self.set_flags(x, y, z, AIR, 3);
                }
            }
            _ => {}
        }
    }

    /// WorldServer.updateBlockTick (le.a(cj,afh,int,int)) — 즉시 모드일 때만 그 자리에서
    fn schedule(&mut self, x: i32, y: i32, z: i32, block: u16) {
        if !self.immediate {
            return; // 예약 목록 → 월드 틱 몫
        }
        if y + 8 < 0 || y - 8 >= 256 || !self.w.area_loaded(x - 8, z - 8, x + 8, z + 8) {
            return;
        }
        let s = self.get(x, y, z);
        if mat_of(s) != Mat::Air && id_of(s) == block {
            self.update_tick(x, y, z, block, s);
        }
    }

    fn update_tick(&mut self, x: i32, y: i32, z: i32, block: u16, s: u16) {
        match block {
            FLOWING_WATER | FLOWING_LAVA => self.liquid_tick(x, y, z, block, s),
            SAND | GRAVEL => self.fall_tick(x, y, z, block),
            _ => {}
        }
    }

    /// adm.a(afh, cj, Random) forceBlockUpdateTick
    pub fn force_tick(&mut self, x: i32, y: i32, z: i32, block: u16) {
        self.immediate = true;
        let s = self.get(x, y, z);
        if id_of(s) == block {
            self.update_tick(x, y, z, block, s);
        }
        self.immediate = false;
    }

    // ------------------------------------------------------------ 액체 (ahv / agl)

    fn is_lava(block: u16) -> bool {
        block == FLOWING_LAVA || block == LAVA
    }
    fn liquid_mat(block: u16) -> Mat {
        if Self::is_lava(block) { Mat::Lava } else { Mat::Water }
    }

    /// ahv.e(adm,cj,alz) checkForMixing — 용암이 위·옆에 물을 만나면 흑요석(원천)·조약돌(4 이하)
    fn mix(&mut self, x: i32, y: i32, z: i32, s: u16) -> bool {
        if !Self::is_lava(id_of(s)) {
            return false;
        }
        let water = [(0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)].iter().any(|&(dx, dy, dz)| mat_of(self.get(x + dx, y + dy, z + dz)) == Mat::Water);
        if water {
            let l = meta_of(s);
            if l == 0 {
                self.set_flags(x, y, z, st(OBSIDIAN, 0), 3);
                return true;
            }
            if l <= 4 {
                self.set_flags(x, y, z, st(COBBLESTONE, 0), 3);
                return true;
            }
        }
        false
    }

    /// ahv.e(adq,cj) — 같은 재질이면 level, 아니면 -1
    fn level_of(&mut self, mat: Mat, x: i32, y: i32, z: i32) -> i32 {
        let s = self.get(x, y, z);
        if mat_of(s) == mat { meta_of(s) as i32 } else { -1 }
    }

    /// agl.g — 막힘 (문·표지판·사다리·사탕수수·차원문, 아니면 움직임을 막는 재질)
    fn blocked(&mut self, x: i32, y: i32, z: i32) -> bool {
        let s = self.get(x, y, z);
        let b = id_of(s);
        if matches!(b, 64 | 71 | 193..=197 | 63 | 65 | REEDS) {
            return true;
        }
        let m = mat_of(s);
        m == Mat::Portal || m.blocks_movement()
    }

    /// agl.h canFlowInto
    fn can_flow_into(&mut self, mat: Mat, x: i32, y: i32, z: i32) -> bool {
        let m = mat_of(self.get(x, y, z));
        m != mat && m != Mat::Lava && !self.blocked(x, y, z)
    }

    /// agl.a(adm,cj,int) getSmallestFlowDecay
    fn smallest(&mut self, mat: Mat, x: i32, y: i32, z: i32, cur: i32) -> i32 {
        let mut l = self.level_of(mat, x, y, z);
        if l < 0 {
            return cur;
        }
        if l == 0 {
            self.adj += 1;
        }
        if l >= 8 {
            l = 0;
        }
        if cur >= 0 && l >= cur { cur } else { l }
    }

    /// agl.b updateTick
    fn liquid_tick(&mut self, x: i32, y: i32, z: i32, block: u16, mut s: u16) {
        let mat = Self::liquid_mat(block);
        let lava = mat == Mat::Lava;
        let mut level = meta_of(s) as i32;
        let j = if lava && !self.w.nether() { 2 } else { 1 };
        if level > 0 {
            let mut m = -100;
            self.adj = 0;
            for (dx, dz) in HORIZ {
                m = self.smallest(mat, x + dx, y, z + dz, m);
            }
            let mut nl = m + j;
            if nl >= 8 || m < 0 {
                nl = -1;
            }
            let up = self.level_of(mat, x, y + 1, z);
            if up >= 0 {
                nl = if up >= 8 { up } else { up + 8 };
            }
            if self.adj >= 2 && mat == Mat::Water {
                let below = self.get(x, y - 1, z);
                if mat_of(below).is_solid() || (mat_of(below) == Mat::Water && meta_of(below) == 0) {
                    nl = 0;
                }
            }
            // 용암의 rand.nextInt(4) 는 예약 지연만 바꾼다 (즉시 모드라 무관)
            if nl == level {
                self.place_static(x, y, z, block, s);
            } else {
                level = nl;
                if nl < 0 {
                    self.set_flags(x, y, z, 0, 3);
                } else {
                    s = st(block, nl as u16);
                    self.set_flags(x, y, z, s, 2);
                    self.schedule(x, y, z, block);
                    self.notify_neighbors(x, y, z);
                }
            }
        } else {
            self.place_static(x, y, z, block, s);
        }
        if self.can_flow_into(mat, x, y - 1, z) {
            if lava && mat_of(self.get(x, y - 1, z)) == Mat::Water {
                self.set_flags(x, y - 1, z, st(STONE, 0), 3);
                return;
            }
            let l = if level >= 8 { level } else { level + 8 };
            self.flow_into(block, x, y - 1, z, l);
        } else if level >= 0 && (level == 0 || self.blocked(x, y - 1, z)) {
            let dirs = self.flow_dirs(mat, x, y, z);
            let mut k = level + j;
            if level >= 8 {
                k = 1;
            }
            if k >= 8 {
                return;
            }
            for i in ENUMSET_ORDER {
                if dirs & (1 << i) != 0 {
                    let (dx, dz) = HORIZ[i];
                    self.flow_into(block, x + dx, y, z + dz, k);
                }
            }
        }
    }

    /// agl.f placeStaticBlock
    fn place_static(&mut self, x: i32, y: i32, z: i32, block: u16, s: u16) {
        self.set_flags(x, y, z, st(block + 1, meta_of(s)), 2);
    }

    /// agl.a(adm,cj,alz,int) tryFlowInto — 원래 블록은 아이템으로 떨어뜨림(월드엔 영향 없음)
    fn flow_into(&mut self, block: u16, x: i32, y: i32, z: i32, level: i32) {
        if self.can_flow_into(Self::liquid_mat(block), x, y, z) {
            self.set_flags(x, y, z, st(block, level as u16), 3);
        }
    }

    /// agl.f(adm,cj) getPossibleFlowDirections — HORIZ 색인 비트
    fn flow_dirs(&mut self, mat: Mat, x: i32, y: i32, z: i32) -> u8 {
        let mut best = 1000;
        let mut set = 0u8;
        for (i, (dx, dz)) in HORIZ.iter().copied().enumerate() {
            let (qx, qz) = (x + dx, z + dz);
            let s = self.get(qx, y, qz);
            if !self.blocked(qx, y, qz) && (mat_of(s) != mat || meta_of(s) > 0) {
                let c = if self.blocked(qx, y - 1, qz) { self.flow_cost(mat, qx, y, qz, 1, (i + 2) % 4) } else { 0 };
                if c < best {
                    set = 0;
                }
                if c <= best {
                    set |= 1 << i;
                    best = c;
                }
            }
        }
        set
    }

    /// agl.a(adm,cj,int,cq) func_176374_a — `from` 은 들어온 방향의 반대 (HORIZ 색인)
    fn flow_cost(&mut self, mat: Mat, x: i32, y: i32, z: i32, dist: i32, from: usize) -> i32 {
        let mut best = 1000;
        for (i, (dx, dz)) in HORIZ.iter().copied().enumerate() {
            if i == from {
                continue;
            }
            let (qx, qz) = (x + dx, z + dz);
            let s = self.get(qx, y, qz);
            if !self.blocked(qx, y, qz) && (mat_of(s) != mat || meta_of(s) > 0) {
                if !self.blocked(qx, y - 1, qz) {
                    return dist;
                }
                if dist < 4 {
                    let c = self.flow_cost(mat, qx, y, qz, dist + 1, (i + 2) % 4);
                    if c < best {
                        best = c;
                    }
                }
            }
        }
        best
    }

    // ------------------------------------------------------------ 모래·자갈 (agr, fallInstantly)

    fn can_fall_into(&mut self, x: i32, y: i32, z: i32) -> bool {
        let s = self.get(x, y, z);
        let m = mat_of(s);
        id_of(s) == 51 || m == Mat::Air || m == Mat::Water || m == Mat::Lava
    }

    fn fall_tick(&mut self, x: i32, y: i32, z: i32, block: u16) {
        if self.can_fall_into(x, y - 1, z) && y >= 0 {
            self.set_flags(x, y, z, 0, 3);
            let mut yy = y - 1;
            while self.can_fall_into(x, yy, z) && yy > 0 {
                yy -= 1;
            }
            if yy > 0 {
                // this.Q(): 기본 상태 — 붉은 모래도 모래(메타 0)가 된다 (정품 그대로)
                self.set_flags(x, yy + 1, z, st(block, 0), 3);
            }
        }
    }
}

impl<W: WorldAccess> WorldAccess for GenWorld<'_, W> {
    fn get_block(&mut self, x: i32, y: i32, z: i32) -> u16 {
        self.w.get_block(x, y, z)
    }
    /// 장식 기능의 setBlockState(…, 2)
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u16) {
        self.set_flags(x, y, z, state, 2);
    }
    fn height(&mut self, x: i32, z: i32) -> i32 {
        self.w.height(x, z)
    }
    fn biome(&mut self, x: i32, z: i32) -> u8 {
        self.w.biome(x, z)
    }
    fn sky_visible(&mut self, x: i32, y: i32, z: i32) -> bool {
        self.w.sky_visible(x, y, z)
    }
    fn area_loaded(&mut self, x0: i32, z0: i32, x1: i32, z1: i32) -> bool {
        self.w.area_loaded(x0, z0, x1, z1)
    }
    fn force_update_tick(&mut self, x: i32, y: i32, z: i32, block: u16) {
        self.force_tick(x, y, z, block);
    }
    fn take_reseed(&mut self) -> Option<crate::rand::JavaRandom> {
        self.w.take_reseed()
    }
    fn nether(&self) -> bool {
        self.w.nether()
    }
    fn set_tile(&mut self, x: i32, y: i32, z: i32, t: crate::structure::Tile) {
        self.w.set_tile(x, y, z, t);
    }
}
