//! ---- rest165 ---- 1.16.5 드라운드 bde.b DrownedGoToBeachGoal (awj MoveToBlockGoal(드라운드, 1.0, 찾기 8, 세로 2)).
//! 밤에 물속이고 바다 높이 −3 위면 위 두 칸이 빈 「설 수 있는 칸」을 찾아 뭍으로 올라간다.

use super::phys::DVec3;
use super::{Ctx, Mob};

#[derive(Clone, Debug, Default)]
pub struct Beach {
    /// awj.c nextStartTick · d tryTicks · g maxStayTicks · e blockPos · h reachedTarget
    next: i32,
    tries: i32,
    stay: i32,
    target: Option<(i32, i32, i32)>,
    reached: bool,
}

/// awj flags MOVE · JUMP (avv.a.a · avv.a.c) → 우리 mutex 1 | 4
pub fn mutex() -> u32 {
    1 | 4
}

/// fx.a(gk, double) closerThan: 칸 가운데(+0.5) 와 자리의 거리² < d²
fn closer(p: (i32, i32, i32), at: DVec3, d: f64) -> bool {
    let (dx, dy, dz) = (p.0 as f64 + 0.5 - at.x, p.1 as f64 + 0.5 - at.y, p.2 as f64 + 0.5 - at.z);
    dx * dx + dy * dy + dz * dz < d * d
}

/// bde.b.a(brz, fx) isValidTarget: 위 두 칸이 비고(isEmptyBlock) 그 칸에 설 수 있음 (ceh.a(brc, fx, aqa) entityCanStandOn —
/// 윗면이 꽉 찬 블록. 표의 「normal」(꽉 찬 불투명 블록)로 가름 — 반 블록·계단 윗면은 미확인)
fn valid(c: &Ctx, p: (i32, i32, i32)) -> bool {
    c.block(p.0, p.1 + 1, p.2) >> 4 == 0 && c.block(p.0, p.1 + 2, p.2) >> 4 == 0 && super::blocks::table().info(c.block(p.0, p.1, p.2)).normal
}

/// awj.m findNearestBlock (찾기 8 · 세로 2 · f 0): k 0,1,−1,2,−2 · 반지름 l · x 0,1,−1… · z 는 가장자리 꼴 — 칸 (x, k−1, z)
fn find(m: &Mob, c: &Ctx) -> Option<(i32, i32, i32)> {
    let b = (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32);
    let (range, vert) = (8, 2);
    let mut k = 0;
    while k <= vert {
        for l in 0..range {
            let mut x = 0;
            while x <= l {
                let mut z = if x < l && x > -l { l } else { 0 };
                while z <= l {
                    let p = (b.0 + x, b.1 + k - 1, b.2 + z);
                    // aqu.a(fx) isWithinRestriction — 드라운드는 집 제한이 없다 (늘 참)
                    if valid(c, p) {
                        return Some(p);
                    }
                    z = if z > 0 { -z } else { 1 - z };
                }
                x = if x > 0 { -x } else { 1 - x };
            }
        }
        k = if k > 0 { -k } else { 1 - k };
    }
    None
}

/// bde.b.a: super.a() (기다림 → 200 + rand(200) · 찾기) && 낮 아님(brx.M isDay) && 물속 && y ≥ 바다 − 3
pub fn should(t: &mut Beach, m: &mut Mob, c: &Ctx, sea: i32) -> bool {
    if t.next > 0 {
        t.next -= 1;
        return false;
    }
    t.next = 200 + m.rng.next_int_n(200);
    t.target = find(m, c);
    t.target.is_some() && !c.is_day16() && m.b.in_water && m.b.pos.y >= (sea - 3) as f64
}

/// awj.b: d ≥ −g && d ≤ 1200 && 아직 맞는 칸
pub fn cont(t: &Beach, c: &Ctx) -> bool {
    t.tries >= -t.stay && t.tries <= 1200 && t.target.is_some_and(|p| valid(c, p))
}

/// bde.b.c: t(false) (물 찾기 끔) · 땅 길찾기 · awj.c: 칸 위로 moveTo(1.0) · d = 0 · g = rand(rand(1200) + 1200) + 1200
pub fn start(t: &mut Beach, m: &mut Mob, c: &Ctx) {
    if let Some(s) = super::m16::st_mut(m) {
        s.swim_up = false;
    }
    if let Some(p) = t.target {
        m.move_to(c, p.0 as f64 + 0.5, p.1 as f64 + 1.0, p.2 as f64 + 0.5, 1.0);
    }
    t.tries = 0;
    let a = m.rng.next_int_n(1200) + 1200;
    t.stay = m.rng.next_int_n(a) + 1200;
}

/// awj.e: 위 칸이 1.0 안이 아니면 다가감(40 틱마다 길 다시), 닿았으면 d−−
pub fn update(t: &mut Beach, m: &mut Mob, c: &Ctx) {
    let Some(p) = t.target else { return };
    let up = (p.0, p.1 + 1, p.2);
    if !closer(up, m.b.pos, 1.0) {
        t.reached = false;
        t.tries += 1;
        if t.tries % 40 == 0 {
            m.move_to(c, up.0 as f64 + 0.5, up.1 as f64, up.2 as f64 + 0.5, 1.0);
        }
    } else {
        t.reached = true;
        t.tries -= 1;
    }
}

/// awj.d (avv.d): 따로 하는 일 없음 — 길은 다음 목표가 바꾼다
pub fn reset(t: &mut Beach) {
    t.reached = false;
}
