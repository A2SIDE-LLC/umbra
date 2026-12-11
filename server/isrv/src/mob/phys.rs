//! 몹 몸 물리: 정품 pk.d moveEntity(블록 충돌 상자·0.6 오르기) + pr.g moveEntityWithHeading(땅·물·용암·사다리) + pk.a moveFlying.
//! 블록 충돌 상자는 클라 src/physics 와 같은 표(data/phys189.json)·같은 이웃 규칙(blocks.rs).
//! pk.d 의 웅크림 모서리 멈춤(`onGround && isSneaking && instanceof wn`)도 여기 있다 — 몹은 is_player=false 라 안 탄다.

use super::blocks::{self, colliding_boxes, floor, table, Kind};
use crate::world::World;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DVec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl DVec3 {
    pub const ZERO: DVec3 = DVec3 { x: 0.0, y: 0.0, z: 0.0 };
    pub fn new(x: f64, y: f64, z: f64) -> DVec3 {
        DVec3 { x, y, z }
    }
}

impl std::ops::Add for DVec3 {
    type Output = DVec3;
    fn add(self, o: DVec3) -> DVec3 {
        DVec3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl std::ops::AddAssign for DVec3 {
    fn add_assign(&mut self, o: DVec3) {
        *self = *self + o;
    }
}

pub trait BlockAccess {
    fn raw(&self, x: i32, y: i32, z: i32) -> u16;
    fn chunk_loaded(&self, _cx: i32, _cz: i32) -> bool {
        true
    }
    /// 세계 경계 네 변 (minX, maxX, minZ, maxZ) — adm.a(pk, aug) 의 배리어 판정에 쓴다
    fn border(&self) -> Option<(f64, f64, f64, f64)> {
        None
    }
}

impl BlockAccess for World {
    #[inline]
    fn raw(&self, x: i32, y: i32, z: i32) -> u16 {
        self.get(x, y, z)
    }
    fn chunk_loaded(&self, cx: i32, cz: i32) -> bool {
        self.is_loaded(cx, cz)
    }
    fn border(&self) -> Option<(f64, f64, f64, f64)> {
        self.border
    }
}

// ───────── AxisAlignedBB (aug) ─────────

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: DVec3,
    pub max: DVec3,
}

impl Aabb {
    pub fn new(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> Aabb {
        Aabb { min: DVec3::new(x0.min(x1), y0.min(y1), z0.min(z1)), max: DVec3::new(x0.max(x1), y0.max(y1), z0.max(z1)) }
    }
    pub fn expand_towards(&self, x: f64, y: f64, z: f64) -> Aabb {
        let (mut a, mut b) = (self.min, self.max);
        if x < 0.0 {
            a.x += x;
        } else if x > 0.0 {
            b.x += x;
        }
        if y < 0.0 {
            a.y += y;
        } else if y > 0.0 {
            b.y += y;
        }
        if z < 0.0 {
            a.z += z;
        } else if z > 0.0 {
            b.z += z;
        }
        Aabb::new(a.x, a.y, a.z, b.x, b.y, b.z)
    }
    pub fn grow(&self, x: f64, y: f64, z: f64) -> Aabb {
        Aabb::new(self.min.x - x, self.min.y - y, self.min.z - z, self.max.x + x, self.max.y + y, self.max.z + z)
    }
    pub fn shrink(&self, x: f64, y: f64, z: f64) -> Aabb {
        Aabb::new(self.min.x + x, self.min.y + y, self.min.z + z, self.max.x - x, self.max.y - y, self.max.z - z)
    }
    pub fn offset(&self, x: f64, y: f64, z: f64) -> Aabb {
        Aabb::new(self.min.x + x, self.min.y + y, self.min.z + z, self.max.x + x, self.max.y + y, self.max.z + z)
    }
    pub fn intersects(&self, o: &Aabb) -> bool {
        o.max.x > self.min.x && o.min.x < self.max.x && o.max.y > self.min.y && o.min.y < self.max.y && o.max.z > self.min.z && o.min.z < self.max.z
    }
    pub fn calc_x(&self, o: &Aabb, mut d: f64) -> f64 {
        if o.max.y > self.min.y && o.min.y < self.max.y && o.max.z > self.min.z && o.min.z < self.max.z {
            if d > 0.0 && o.max.x <= self.min.x {
                let e = self.min.x - o.max.x;
                if e < d {
                    d = e;
                }
            } else if d < 0.0 && o.min.x >= self.max.x {
                let e = self.max.x - o.min.x;
                if e > d {
                    d = e;
                }
            }
        }
        d
    }
    pub fn calc_y(&self, o: &Aabb, mut d: f64) -> f64 {
        if o.max.x > self.min.x && o.min.x < self.max.x && o.max.z > self.min.z && o.min.z < self.max.z {
            if d > 0.0 && o.max.y <= self.min.y {
                let e = self.min.y - o.max.y;
                if e < d {
                    d = e;
                }
            } else if d < 0.0 && o.min.y >= self.max.y {
                let e = self.max.y - o.min.y;
                if e > d {
                    d = e;
                }
            }
        }
        d
    }
    pub fn calc_z(&self, o: &Aabb, mut d: f64) -> f64 {
        if o.max.x > self.min.x && o.min.x < self.max.x && o.max.y > self.min.y && o.min.y < self.max.y {
            if d > 0.0 && o.max.z <= self.min.z {
                let e = self.min.z - o.max.z;
                if e < d {
                    d = e;
                }
            } else if d < 0.0 && o.min.z >= self.max.z {
                let e = self.max.z - o.min.z;
                if e > d {
                    d = e;
                }
            }
        }
        d
    }
}

// ───────── MathHelper (ns) ─────────

fn sin_table() -> &'static [f32] {
    static T: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    T.get_or_init(|| (0..65536).map(|i| (i as f64 * std::f64::consts::PI * 2.0 / 65536.0).sin() as f32).collect())
}
/// ns.a(float) sin (표)
#[inline]
pub fn mc_sin(v: f32) -> f32 {
    sin_table()[((v * 10430.378f32) as i32 & 65535) as usize]
}
/// ns.b(float) cos (표)
#[inline]
pub fn mc_cos(v: f32) -> f32 {
    sin_table()[((v * 10430.378f32 + 16384.0f32) as i32 & 65535) as usize]
}
/// ns.g(float) wrapAngleTo180
pub fn wrap180(v: f32) -> f32 {
    let mut v = v % 360.0;
    if v >= 180.0 {
        v -= 360.0;
    }
    if v < -180.0 {
        v += 360.0;
    }
    v
}
pub fn wrap180d(v: f64) -> f64 {
    let mut v = v % 360.0;
    if v >= 180.0 {
        v -= 360.0;
    }
    if v < -180.0 {
        v += 360.0;
    }
    v
}

// ───────── 몸 ─────────

/// pk.d 웅크림 루프: 이 상자에 블록 충돌이 없나 (getCollidingBoundingBoxes(...).isEmpty())
fn no_collision<B: BlockAccess + ?Sized>(w: &B, bb: &Aabb) -> bool {
    let mut boxes = Vec::new();
    colliding_boxes(w, bb, &mut boxes);
    boxes.is_empty()
}

/// pk.d 웅크림 루프의 한 걸음: 0.05 보다 작으면 0, 아니면 부호대로 0.05 씩
fn shrink_toward_zero(v: f64, step: f64) -> f64 {
    if v < step && v >= -step {
        0.0
    } else if v > 0.0 {
        v - step
    } else {
        v + step
    }
}

#[derive(Clone, Debug)]
pub struct Body {
    pub pos: DVec3,
    pub prev: DVec3,
    pub vel: DVec3,
    pub bb: Aabb,
    pub width: f32,
    pub height: f32,
    pub step_height: f32,
    pub on_ground: bool,
    pub collided_h: bool,
    pub collided_v: bool,
    pub fall_distance: f32,
    pub in_water: bool,
    pub in_web: bool,
    /// pk.ai isAirBorne (넉백·점프 뒤 속도 보내기)
    pub air_borne: bool,
    /// 거미: 옆이 막혔으면 사다리처럼 오름
    pub climber: bool,
    /// 닭: 떨어질 때 0.6 배
    pub slow_fall: bool,
    /// 이번 이동에서 착지했을 때 그때까지 떨어진 거리 (호출자가 읽고 0 으로)
    pub landed: f32,
    /// pk.av() isSneaking — 웅크린 플레이어만 모서리에서 멈춘다
    pub sneaking: bool,
    /// pk.d 의 `instanceof wn` (플레이어). 몹은 false
    pub is_player: bool,
    /// pr.a(double, boolean, afh, cj) updateFallState 덮어쓰기(물이 아니면 W() 부터)를 쓰나 — 몹·플레이어 true.
    /// pr 이 아닌 엔티티(uz 아이템)는 pk.a 그대로라 moveEntity 안에서 물 확인을 안 한다 → false
    pub living: bool,
    /// pk.d moveEntity 끝의 isFlammableWithin(상자 0.001 줄임) 결과를 이동마다 한 비트씩 (bit k = k 번째 이동이 불·용암에 닿음).
    /// 불 남은 틱(pk.i)은 몹이 들고 있어서, 몹 틱(living.rs fire_contacts)이 이 기록을 정품 순서대로 풀어 쓴다
    pub fire_log: u32,
    /// 이번 틱 moveEntity 횟수 (fire_log 비트 수, 32 까지)
    pub fire_moves: u8,
    /// ---- s1122 ---- 공중부양(1.12 vb.y) 세기, 없으면 −1. 몹 틱이 이동 전에 채운다 — 1.8.9 서버에서는 늘 −1
    pub levitation: i32,
}

impl Body {
    pub fn new(x: f64, y: f64, z: f64, width: f32, height: f32) -> Body {
        let mut b = Body {
            pos: DVec3::new(x, y, z),
            prev: DVec3::new(x, y, z),
            vel: DVec3::ZERO,
            bb: Aabb::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            width,
            height,
            step_height: 0.6,
            on_ground: false,
            collided_h: false,
            collided_v: false,
            fall_distance: 0.0,
            in_water: false,
            in_web: false,
            air_borne: false,
            climber: false,
            slow_fall: false,
            landed: 0.0,
            sneaking: false,
            is_player: false,
            living: true,
            fire_log: 0,
            fire_moves: 0,
            levitation: -1,
        };
        b.set_position(x, y, z);
        b
    }

    /// pk.b(double,double,double) setPosition: 상자를 발 가운데 기준으로
    pub fn set_position(&mut self, x: f64, y: f64, z: f64) {
        self.pos = DVec3::new(x, y, z);
        let w = self.width as f64 / 2.0;
        self.bb = Aabb::new(x - w, y, z - w, x + w, y + self.height as f64, z + w);
    }

    /// pk.a(float,float) setSize — 정품처럼 상자 minX/minZ 는 그대로, 너비만 바꾼다 (아기 좀비/슬라임 크기)
    pub fn set_size(&mut self, w: f32, h: f32) {
        if w != self.width || h != self.height {
            let old = self.width;
            self.width = w;
            self.height = h;
            self.bb = Aabb::new(self.bb.min.x, self.bb.min.y, self.bb.min.z, self.bb.min.x + w as f64, self.bb.min.y + h as f64, self.bb.min.z + w as f64);
            if w > old {
                // 정품은 커질 때 moveEntity(old - w, 0, old - w) 로 밀어냄 — 생략(미확인)
            }
        }
    }

    fn reset_pos_to_bb(&mut self) {
        self.pos.x = (self.bb.min.x + self.bb.max.x) / 2.0;
        self.pos.y = self.bb.min.y;
        self.pos.z = (self.bb.min.z + self.bb.max.z) / 2.0;
    }

    /// pk.a(float strafe, float forward, float friction) moveFlying
    pub fn move_flying(&mut self, yaw: f32, mut strafe: f32, mut forward: f32, friction: f32) {
        let mut f = strafe * strafe + forward * forward;
        if f >= 1.0e-4 {
            f = f.sqrt();
            if f < 1.0 {
                f = 1.0;
            }
            f = friction / f;
            strafe *= f;
            forward *= f;
            let s = mc_sin(yaw * std::f32::consts::PI / 180.0);
            let c = mc_cos(yaw * std::f32::consts::PI / 180.0);
            self.vel.x += (strafe * c - forward * s) as f64;
            self.vel.z += (forward * c + strafe * s) as f64;
        }
    }

    /// pk.d(double,double,double) moveEntity (웅크린 플레이어의 모서리 멈춤 포함)
    pub fn move_entity<B: BlockAccess + ?Sized>(&mut self, w: &B, mut x: f64, mut y: f64, mut z: f64) {
        let t = table();
        if self.in_web {
            self.in_web = false;
            x *= 0.25;
            y *= 0.05f32 as f64;
            z *= 0.25;
            self.vel = DVec3::ZERO;
        }
        let mut d3 = x;
        let d4 = y;
        let mut d5 = z;
        // pk.d: 웅크린 플레이어(onGround && av() && instanceof wn)는 발밑에 블록이 없는 쪽으로
        // 이동량을 0.05 씩 줄여 블록 끝에서 떨어지지 않는다 (정품 346-383행)
        if self.on_ground && self.sneaking && self.is_player {
            let step = 0.05;
            while x != 0.0 && no_collision(w, &self.bb.offset(x, -1.0, 0.0)) {
                x = shrink_toward_zero(x, step);
                d3 = x;
            }
            while z != 0.0 && no_collision(w, &self.bb.offset(0.0, -1.0, z)) {
                z = shrink_toward_zero(z, step);
                d5 = z;
            }
            while x != 0.0 && z != 0.0 && no_collision(w, &self.bb.offset(x, -1.0, z)) {
                x = shrink_toward_zero(x, step);
                d3 = x;
                z = shrink_toward_zero(z, step);
                d5 = z;
            }
        }
        let mut boxes = Vec::new();
        colliding_boxes(w, &self.bb.expand_towards(x, y, z), &mut boxes);
        let orig_bb = self.bb;
        for b in &boxes {
            y = b.calc_y(&self.bb, y);
        }
        self.bb = self.bb.offset(0.0, y, 0.0);
        let can_step = self.on_ground || (d4 != y && d4 < 0.0);
        for b in &boxes {
            x = b.calc_x(&self.bb, x);
        }
        self.bb = self.bb.offset(x, 0.0, 0.0);
        for b in &boxes {
            z = b.calc_z(&self.bb, z);
        }
        self.bb = self.bb.offset(0.0, 0.0, z);

        if self.step_height > 0.0 && can_step && (d3 != x || d5 != z) {
            let (d11, d7, d8) = (x, y, z);
            let bb3 = self.bb;
            self.bb = orig_bb;
            y = self.step_height as f64;
            let mut list = Vec::new();
            colliding_boxes(w, &self.bb.expand_towards(d3, y, d5), &mut list);
            let mut bb4 = self.bb;
            let bb5 = bb4.expand_towards(d3, 0.0, d5);
            let mut d9 = y;
            for b in &list {
                d9 = b.calc_y(&bb5, d9);
            }
            bb4 = bb4.offset(0.0, d9, 0.0);
            let mut d15 = d3;
            for b in &list {
                d15 = b.calc_x(&bb4, d15);
            }
            bb4 = bb4.offset(d15, 0.0, 0.0);
            let mut d16 = d5;
            for b in &list {
                d16 = b.calc_z(&bb4, d16);
            }
            bb4 = bb4.offset(0.0, 0.0, d16);
            let mut bb14 = self.bb;
            let mut d17 = y;
            for b in &list {
                d17 = b.calc_y(&bb14, d17);
            }
            bb14 = bb14.offset(0.0, d17, 0.0);
            let mut d18 = d3;
            for b in &list {
                d18 = b.calc_x(&bb14, d18);
            }
            bb14 = bb14.offset(d18, 0.0, 0.0);
            let mut d19 = d5;
            for b in &list {
                d19 = b.calc_z(&bb14, d19);
            }
            bb14 = bb14.offset(0.0, 0.0, d19);
            let d20 = d15 * d15 + d16 * d16;
            let d10 = d18 * d18 + d19 * d19;
            if d20 > d10 {
                x = d15;
                z = d16;
                y = -d9;
                self.bb = bb4;
            } else {
                x = d18;
                z = d19;
                y = -d17;
                self.bb = bb14;
            }
            for b in &list {
                y = b.calc_y(&self.bb, y);
            }
            self.bb = self.bb.offset(0.0, y, 0.0);
            if d11 * d11 + d8 * d8 >= x * x + z * z {
                x = d11;
                y = d7;
                z = d8;
                self.bb = bb3;
            }
        }

        self.reset_pos_to_bb();
        self.collided_h = d3 != x || d5 != z;
        self.collided_v = d4 != y;
        self.on_ground = self.collided_v && d4 < 0.0;
        let bx = floor(self.pos.x);
        let by = floor(self.pos.y - 0.2f32 as f64);
        let bz = floor(self.pos.z);
        let mut below = w.raw(bx, by, bz);
        if t.info(below).mat == blocks::MAT_AIR {
            let r2 = w.raw(bx, by - 1, bz);
            if matches!(t.info(r2).kind, Kind::Fence | Kind::Wall | Kind::FenceGate) {
                below = r2;
            }
        }
        let below_id = t.id(below);
        // pk.a(double, boolean, afh, cj) updateFallState: 물이 아니면 물 확인부터
        if self.living && !self.in_water {
            self.handle_water_movement(w);
        }
        if self.on_ground {
            // pk.a(double, boolean, afh, cj): 땅에 닿으면 fall(거리) — 피해는 호출자가 landed 를 읽어 낸다
            if self.fall_distance > 0.0 {
                self.landed = self.fall_distance;
            }
            self.fall_distance = 0.0;
        } else if y < 0.0 {
            self.fall_distance = (self.fall_distance as f64 - y) as f32;
        }
        if d3 != x {
            self.vel.x = 0.0;
        }
        if d5 != z {
            self.vel.z = 0.0;
        }
        if d4 != y {
            if below_id == blocks::ID_SLIME {
                if self.vel.y < 0.0 {
                    self.vel.y = -self.vel.y;
                }
            } else {
                self.vel.y = 0.0;
            }
        }
        if self.on_ground && below_id == blocks::ID_SLIME && self.vel.y.abs() < 0.1 {
            let d = 0.4 + self.vel.y.abs() * 0.2;
            self.vel.x *= d;
            self.vel.z *= d;
        }
        // doBlockCollisions: 소울샌드·거미줄
        let (x0, y0, z0) = (floor(self.bb.min.x + 0.001), floor(self.bb.min.y + 0.001), floor(self.bb.min.z + 0.001));
        let (x1, y1, z1) = (floor(self.bb.max.x - 0.001), floor(self.bb.max.y - 0.001), floor(self.bb.max.z - 0.001));
        if y1 >= 0 && y0 < 256 {
            for bx in x0..=x1 {
                for by in y0..=y1 {
                    for bz in z0..=z1 {
                        let id = if (0..256).contains(&by) { t.id(w.raw(bx, by, bz)) } else { 0 };
                        if id == blocks::ID_SOUL_SAND {
                            self.vel.x *= 0.4;
                            self.vel.z *= 0.4;
                        } else if id == blocks::ID_WEB {
                            self.in_web = true;
                            self.fall_distance = 0.0;
                        }
                    }
                }
            }
        }
        // pk.d 끝: boolean wet = U(); if (o.e(aR().d(0.001, 0.001, 0.001))) … — 불 남은 틱은 몹 쪽에서 (living.rs fire_contacts)
        if self.fire_moves < 32 {
            if flammable_within(w, &self.bb.shrink(0.001, 0.001, 0.001)) {
                self.fire_log |= 1 << self.fire_moves;
            }
            self.fire_moves += 1;
        }
    }

    /// pk.W handleWaterMovement
    pub fn handle_water_movement<B: BlockAccess + ?Sized>(&mut self, w: &B) -> bool {
        let bb = self.bb.grow(0.0, -0.4f32 as f64, 0.0).shrink(0.001, 0.001, 0.001);
        let (found, push) = material_push(w, &bb, blocks::MAT_WATER, true);
        if let Some(v) = push {
            self.vel.x += v.x * 0.014;
            self.vel.y += v.y * 0.014;
            self.vel.z += v.z * 0.014;
        }
        if found {
            self.fall_distance = 0.0;
            self.in_water = true;
        } else {
            self.in_water = false;
        }
        self.in_water
    }

    /// pk.ab isInLava
    pub fn in_lava<B: BlockAccess + ?Sized>(&self, w: &B) -> bool {
        let bb = self.bb.grow(-0.1f32 as f64, -0.4f32 as f64, -0.1f32 as f64);
        is_material_in_bb(w, &bb, blocks::MAT_LAVA)
    }

    /// pr.k_ isOnLadder (거미는 옆이 막혔을 때도)
    pub fn on_ladder<B: BlockAccess + ?Sized>(&self, w: &B) -> bool {
        if self.climber && self.collided_h {
            return true;
        }
        let raw = w.raw(floor(self.pos.x), floor(self.bb.min.y), floor(self.pos.z));
        let id = table().id(raw);
        // ---- rtmb 사다리 ---- v5 블록 `climbable` (포지 isLadder)
        id == blocks::ID_LADDER || id == blocks::ID_VINE || crate::v5::block::climbable(raw)
    }

    /// pk.c(double,double,double) isOffsetPositionInLiquid: 충돌 없고 액체도 없으면 true
    fn offset_free<B: BlockAccess + ?Sized>(&self, w: &B, x: f64, y: f64, z: f64) -> bool {
        let bb = self.bb.offset(x, y, z);
        let mut boxes = Vec::new();
        colliding_boxes(w, &bb, &mut boxes);
        boxes.is_empty() && !any_liquid(w, &bb)
    }

    /// pr.g(float strafe, float forward) moveEntityWithHeading (몹: 비행 없음, 물갈퀴 인챈트 없음)
    pub fn move_with_heading<B: BlockAccess + ?Sized>(&mut self, w: &B, yaw: f32, strafe: f32, forward: f32, ai_speed: f32, jump_factor: f32) {
        let t = table();
        if self.in_water {
            let y0 = self.pos.y;
            self.move_flying(yaw, strafe, forward, 0.02);
            self.move_entity(w, self.vel.x, self.vel.y, self.vel.z);
            self.vel.x *= 0.8f32 as f64;
            self.vel.y *= 0.8f32 as f64;
            self.vel.z *= 0.8f32 as f64;
            self.vel.y -= 0.02;
            if self.collided_h && self.offset_free(w, self.vel.x, self.vel.y + 0.6f32 as f64 - self.pos.y + y0, self.vel.z) {
                self.vel.y = 0.3f32 as f64;
            }
        } else if self.in_lava(w) {
            let y0 = self.pos.y;
            self.move_flying(yaw, strafe, forward, 0.02);
            self.move_entity(w, self.vel.x, self.vel.y, self.vel.z);
            self.vel.x *= 0.5;
            self.vel.y *= 0.5;
            self.vel.z *= 0.5;
            self.vel.y -= 0.02;
            if self.collided_h && self.offset_free(w, self.vel.x, self.vel.y + 0.6f32 as f64 - self.pos.y + y0, self.vel.z) {
                self.vel.y = 0.3f32 as f64;
            }
        } else {
            let slip_at = |s: &Body| t.info(w.raw(floor(s.pos.x), floor(s.bb.min.y) - 1, floor(s.pos.z))).slip;
            let mut f4 = 0.91f32;
            if self.on_ground {
                f4 = slip_at(self) * 0.91;
            }
            let f = 0.16277136f32 / (f4 * f4 * f4);
            let f5 = if self.on_ground { ai_speed * f } else { jump_factor };
            self.move_flying(yaw, strafe, forward, f5);
            f4 = 0.91;
            if self.on_ground {
                f4 = slip_at(self) * 0.91;
            }
            if self.on_ladder(w) {
                let m = 0.15f32 as f64;
                self.vel.x = self.vel.x.clamp(-m, m);
                self.vel.z = self.vel.z.clamp(-m, m);
                self.fall_distance = 0.0;
                if self.vel.y < -0.15 {
                    self.vel.y = -0.15;
                }
            }
            self.move_entity(w, self.vel.x, self.vel.y, self.vel.z);
            if self.collided_h && self.on_ladder(w) {
                self.vel.y = 0.2;
            }
            let (cx, cz) = (floor(self.pos.x) >> 4, floor(self.pos.z) >> 4);
            if self.levitation >= 0 {
                // vp.g(float,float,float) 1.12: 공중부양이면 중력 대신 0.05·(세기+1) 쪽으로 0.2 씩 다가간다
                self.vel.y += (0.05 * (self.levitation + 1) as f64 - self.vel.y) * 0.2;
            } else if !w.chunk_loaded(cx, cz) {
                // 서버도 안 불러온 청크 위에서는 떨어지지 않게 (정품은 클라 쪽 규칙 — 서버는 청크가 늘 있음)
                self.vel.y = 0.0;
            } else {
                self.vel.y -= 0.08;
            }
            self.vel.y *= 0.98f32 as f64;
            self.vel.x *= f4 as f64;
            self.vel.z *= f4 as f64;
        }
    }
}

/// World.handleMaterialAcceleration
pub fn material_push<B: BlockAccess + ?Sized>(w: &B, bb: &Aabb, mat: u8, pushed: bool) -> (bool, Option<DVec3>) {
    let t = table();
    let x0 = floor(bb.min.x);
    let x1 = floor(bb.max.x + 1.0);
    let y0 = floor(bb.min.y);
    let y1 = floor(bb.max.y + 1.0);
    let z0 = floor(bb.min.z);
    let z1 = floor(bb.max.z + 1.0);
    if !(y1 >= 0 && y0 < 256) {
        return (false, None);
    }
    let mut found = false;
    let mut v = DVec3::ZERO;
    for x in x0..x1 {
        for y in y0..y1 {
            for z in z0..z1 {
                let raw = if (0..256).contains(&y) { w.raw(x, y, z) } else { 0 };
                let info = t.info(raw);
                if info.mat == mat {
                    let lvl = (y + 1) as f32 - liquid_height_percent(t.meta(raw) as i32);
                    if y1 as f64 >= lvl as f64 {
                        found = true;
                        v += flow_vector(w, x, y, z, mat);
                    }
                }
            }
        }
    }
    if ((v.x * v.x + v.y * v.y + v.z * v.z).sqrt() as f32) as f64 > 0.0 && pushed {
        return (found, Some(normalize(v)));
    }
    (found, None)
}

fn liquid_height_percent(mut m: i32) -> f32 {
    if m >= 8 {
        m = 0;
    }
    (m + 1) as f32 / 9.0
}

fn normalize(v: DVec3) -> DVec3 {
    let d = ((v.x * v.x + v.y * v.y + v.z * v.z).sqrt() as f32) as f64;
    if d < 1.0e-4 {
        DVec3::ZERO
    } else {
        DVec3::new(v.x / d, v.y / d, v.z / d)
    }
}

/// BlockLiquid.getFlowVector (ahv.h)
fn flow_vector<B: BlockAccess + ?Sized>(w: &B, x: i32, y: i32, z: i32, mat: u8) -> DVec3 {
    let t = table();
    let raw_at = |x: i32, y: i32, z: i32| if (0..256).contains(&y) { w.raw(x, y, z) } else { 0 };
    let decay = |x: i32, y: i32, z: i32| -> i32 {
        let r = raw_at(x, y, z);
        if t.info(r).mat == mat {
            let l = t.meta(r) as i32;
            if l >= 8 {
                0
            } else {
                l
            }
        } else {
            -1
        }
    };
    let mut v = DVec3::ZERO;
    let own = decay(x, y, z);
    const DIRS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
    for (dx, dz) in DIRS {
        let (nx, nz) = (x + dx, z + dz);
        let l = decay(nx, y, nz);
        if l < 0 {
            if !t.info(raw_at(nx, y, nz)).mblocks {
                let l2 = decay(nx, y - 1, nz);
                if l2 >= 0 {
                    let k = l2 - (own - 8);
                    v += DVec3::new((dx * k) as f64, 0.0, (dz * k) as f64);
                }
            }
        } else {
            let k = l - own;
            v += DVec3::new((dx * k) as f64, 0.0, (dz * k) as f64);
        }
    }
    if t.meta(raw_at(x, y, z)) >= 8 {
        let solid = |x: i32, y: i32, z: i32| {
            let i = t.info(raw_at(x, y, z));
            i.mat != mat && i.mat != blocks::MAT_ICE && i.msolid
        };
        for (dx, dz) in DIRS {
            if solid(x + dx, y, z + dz) || solid(x + dx, y + 1, z + dz) {
                v = normalize(v) + DVec3::new(0.0, -6.0, 0.0);
                break;
            }
        }
    }
    normalize(v)
}

pub fn is_material_in_bb<B: BlockAccess + ?Sized>(w: &B, bb: &Aabb, mat: u8) -> bool {
    let t = table();
    for x in floor(bb.min.x)..floor(bb.max.x + 1.0) {
        for y in floor(bb.min.y)..floor(bb.max.y + 1.0) {
            for z in floor(bb.min.z)..floor(bb.max.z + 1.0) {
                if (0..256).contains(&y) && t.info(w.raw(x, y, z)).mat == mat {
                    return true;
                }
            }
        }
    }
    false
}

/// adm.e(aug) isFlammableWithin: 상자 안에 불(51)·용암(10, 11) — adm.a(…, true) isAreaLoaded 가 아니면 false
pub fn flammable_within<B: BlockAccess + ?Sized>(w: &B, bb: &Aabb) -> bool {
    let (x0, x1) = (floor(bb.min.x), floor(bb.max.x + 1.0));
    let (y0, y1) = (floor(bb.min.y), floor(bb.max.y + 1.0));
    let (z0, z1) = (floor(bb.min.z), floor(bb.max.z + 1.0));
    if y1 < 0 || y0 >= 256 {
        return false;
    }
    for cx in (x0 >> 4)..=(x1 >> 4) {
        for cz in (z0 >> 4)..=(z1 >> 4) {
            if !w.chunk_loaded(cx, cz) {
                return false;
            }
        }
    }
    let t = table();
    for x in x0..x1 {
        for y in y0..y1 {
            for z in z0..z1 {
                if (0..256).contains(&y) && matches!(t.id(w.raw(x, y, z)), 51 | 10 | 11) {
                    return true;
                }
            }
        }
    }
    false
}

/// World.isAnyLiquid
pub fn any_liquid<B: BlockAccess + ?Sized>(w: &B, bb: &Aabb) -> bool {
    let t = table();
    for x in floor(bb.min.x)..=floor(bb.max.x) {
        for y in floor(bb.min.y)..=floor(bb.max.y) {
            for z in floor(bb.min.z)..=floor(bb.max.z) {
                if (0..256).contains(&y) && t.info(w.raw(x, y, z)).mliquid {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Flat;
    impl BlockAccess for Flat {
        fn raw(&self, x: i32, y: i32, z: i32) -> u16 {
            if y < 4 {
                1 << 4
            } else if y == 4 && x == 3 && z == 0 {
                // 반블록 하나 (돌 반블록 아래쪽)
                44 << 4
            } else if (y == 4 || y == 5) && x == 6 && z == 0 {
                1 << 4
            } else {
                0
            }
        }
    }

    #[test]
    fn gravity_and_landing() {
        // 정품 EntityLiving: 매 틱 vy = (vy - 0.08) * 0.98, 땅에 닿으면 0
        let mut b = Body::new(0.5, 10.0, 0.5, 0.6, 1.95);
        for _ in 0..40 {
            b.move_with_heading(&Flat, 0.0, 0.0, 0.0, 0.1, 0.02);
        }
        assert!(b.on_ground);
        assert_eq!(b.pos.y, 4.0);
        assert_eq!(b.vel.y, -0.0784000015258789, "땅 위 정지 vy (정품 값)");
    }

    #[test]
    fn levitation_rises_toward_target_speed() {
        // vp.g 1.12: 공중부양 세기 1 → vy 가 (0.1 − vy)·0.2 씩, 매 틱 0.98 배 — 수렴값 0.1·0.2·0.98/(1 − 0.8·0.98)
        let mut b = Body::new(0.5, 4.0, 0.5, 0.6, 1.95);
        b.levitation = 1;
        for _ in 0..200 {
            b.move_with_heading(&Flat, 0.0, 0.0, 0.0, 0.1, 0.02);
        }
        let target = 0.1 * 0.2 * (0.98f32 as f64) / (1.0 - 0.8 * (0.98f32 as f64));
        assert!((b.vel.y - target).abs() < 1e-6, "vy={}", b.vel.y);
        assert!(b.pos.y > 20.0, "떠오름 y={}", b.pos.y);
    }

    #[test]
    fn steps_up_half_slab_not_full_block() {
        // yaw -90 = +x 방향. 반블록(0.5)은 오르고, 두 칸 벽 앞에서 멈춤
        let mut b = Body::new(0.5, 4.0, 0.5, 0.6, 1.95);
        b.on_ground = true;
        for _ in 0..60 {
            b.move_with_heading(&Flat, -90.0, 0.0, 0.98, 0.23, 0.02);
        }
        assert!(b.pos.x > 4.0 && b.pos.x < 5.7 + 1e-9, "반블록 넘고 돌 앞에서 멈춤: x={}", b.pos.x);
        assert!((b.pos.x - 5.7).abs() < 1e-6, "돌(6) 앞 = 6 - 0.3, x={}", b.pos.x);
        assert!(b.collided_h);
    }

    /// 블록 끝 (x < 2 만 y<4 돌). 낭떠러지 쪽으로 걸어간다
    struct Ledge;
    impl BlockAccess for Ledge {
        fn raw(&self, x: i32, y: i32, _z: i32) -> u16 {
            if y < 4 && x < 2 {
                1 << 4
            } else {
                0
            }
        }
    }

    /// pk.d 의 웅크림 분기: onGround && 웅크림 && 플레이어면 발밑에 블록이 없는 쪽으로
    /// 0.05 씩 줄여 블록 끝에서 멈춘다. 안 웅크리면 그대로 걸어 나가 떨어진다.
    #[test]
    fn sneaking_player_stops_at_block_edge() {
        let mut b = Body::new(1.5, 4.0, 0.5, 0.6, 1.8);
        b.on_ground = true;
        b.is_player = true;
        b.sneaking = true;
        for _ in 0..100 {
            b.move_entity(&Ledge, 0.05, -0.08, 0.0);
        }
        assert!(b.on_ground, "웅크리면 땅에 붙어 있다");
        assert_eq!(b.pos.y, 4.0, "떨어지지 않는다");
        // 발 상자 minX 가 블록 끝(2.0)에 닿을 때까지만 움직인다 (2.25~2.3 — 부동소수 누적)
        assert!(b.pos.x > 2.0 && b.pos.x <= 2.3 + 1e-9, "모서리에서 멈춤: x {}", b.pos.x);
        assert!(!b.collided_h, "웅크림 감속은 가로 충돌이 아니다 (d3 == x)");

        let mut c = Body::new(1.5, 4.0, 0.5, 0.6, 1.8);
        c.on_ground = true;
        c.is_player = true;
        for _ in 0..100 {
            c.move_entity(&Ledge, 0.05, -0.08, 0.0);
        }
        assert!(c.pos.x > 3.0, "안 웅크리면 계속 나간다: x {}", c.pos.x);
        assert!(c.pos.y < 3.0, "안 웅크리면 떨어진다: y {}", c.pos.y);

        // 몹(is_player=false)은 웅크림 값이 있어도 안 멈춘다 (정품 instanceof wn)
        let mut m = Body::new(1.5, 4.0, 0.5, 0.6, 1.8);
        m.on_ground = true;
        m.sneaking = true;
        for _ in 0..100 {
            m.move_entity(&Ledge, 0.05, -0.08, 0.0);
        }
        assert!(m.pos.y < 3.0, "몹은 모서리 멈춤 없음: y {}", m.pos.y);
    }
}
