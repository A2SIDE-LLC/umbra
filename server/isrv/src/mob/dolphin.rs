//! ---- sp1165 ---- 1.16.5 돌고래 goal (정품 baf Dolphin — baf.b DolphinSwimToTreasureGoal · baf.c DolphinSwimWithPlayerGoal). 1.16.5 서버에서만.
//!
//! 대조한 정품: baf.o() goal 목록 (1 baf.b · 2 baf.c(4.0)), baf.b a/b/c/d/e, baf.c a/b/c/d/e, baf.eK/t GotFish · baf.m/g TreasurePos.
//! 옮긴 것:
//! - baf.b 보물(우선순위 1, 움직임|보기): 시작 = 물고기 먹음 && 숨 ≥ 100. 계속 = (보물 x, 내 y, 보물 z) 가 4 칸 안이 아니고 막힘 아님 && 숨 ≥ 100.
//!   시작 때 길 멈춤 · 반반 확률로 매장된 보물/난파선 먼저 찾고 없으면 다른 것 (gen.locate116 — /locate 와 같은 길) · 둘 다 없으면 막힘 ·
//!   찾으면 TreasurePos 저장 + 상태 38. 끝 = 닿았거나 막혔으면 GotFish 끔. 틱 = 길이 없을 때 보물 쪽으로 1.3 속도 · 1/80 상태 38.
//! - baf.c 플레이어와 헤엄(우선순위 2, 움직임|보기): 10 칸 안 가장 가까운 플레이어가 물속이고 내 공격 대상이 아님 → 시작 때 돌고래의 은총(30) 100 틱.
//!   계속 = 물속 && 거리² < 256. 틱 = 바라봄(21, 1) · 거리² < 6.25 면 멈춤 아니면 4.0 속도로 따라감 · 1/6 로 은총 다시. 끝 = 길 멈춤.
//! 빠진 것·미확인:
//! - ---- sp1165b ---- 물고기 받기(baf.b(bfw, aot): fishes 태그 아이템 → entity.dolphin.eat · GotFish · 한 개 줄임) = `interact` (m16::interact 에서 부름).
//! - 정품 찾기 반지름 50 청크·skipExisting=false: locate116 은 반지름 인자가 없음 (그 생성기 기본 그대로). 구조물 위치 y 는 locate116 이 안 줘서 0 (계속 판정은 내 y 를 쓰니 상관 없음).
//! - 틱의 azj.a(16, 1, 방향, π/8) 무작위 물 칸 고르기는 「보물 쪽 16 칸(안 되면 8 칸) 직선」 으로 줄임. 실패 → 막힘.
//! - 플레이어 「물속」(bfw.bB) 은 발 칸·눈 칸이 물(8|9)인지로 봄. azg(10).b().a().c() 의 무적·팀·시야 조건은 closest_player 그대로(관전 제외).
//! - baf.d 놀기 · avl 뛰기 · avq 보트 따라가기 · axh 물 피하기 없음.

use super::ai::Task;
use super::m16::{st, st_mut, T16};
use super::{dist_sq, Ctx, Ent, Fx, Mob};

/// 돌고래의 은총 (apw.D)
const DOLPHINS_GRACE: i32 = 30;

#[derive(Clone, Debug)]
pub enum DolphinTask {
    None,
    /// baf.b: b = 막힘
    Treasure { stuck: bool },
    /// baf.c: b 속도 · c 플레이어
    SwimWith { speed: f64, player: Option<i32> },
}

/// m16::setup_tasks 끝에서 부름 (정품 goal 더하기)
pub fn setup(m: &mut Mob) {
    m.tasks.add(1, Task::M16(T16::DolphinT(DolphinTask::Treasure { stuck: false })));
    m.tasks.add(2, Task::M16(T16::DolphinT(DolphinTask::SwimWith { speed: 4.0, player: None })));
}

/// avv.a.a MOVE 1 · b LOOK 2
pub fn mutex(t: &DolphinTask) -> u32 {
    match t {
        DolphinTask::None => 0,
        DolphinTask::Treasure { .. } | DolphinTask::SwimWith { .. } => 1 | 2,
    }
}

fn got_fish(m: &Mob) -> bool {
    st(m).is_some_and(|s| s.got_fish)
}

fn set_got_fish(m: &mut Mob, v: bool) {
    if let Some(s) = st_mut(m) {
        s.got_fish = v;
    }
    m.meta_dirty = true;
}

/// aeg.T 태그 minecraft:fishes — 대구·연어·열대어·복어(날 349 피해 0..3) · 익힌 대구·연어(350 피해 0·1)
pub fn is_fishes(it: &crate::proto::Item) -> bool {
    (it.id == 349 && (0..4).contains(&it.damage)) || (it.id == 350 && matches!(it.damage, 0 | 1))
}

/// ---- sp1165b ---- baf.b(bfw, aot) Dolphin.mobInteract: 손에 fishes 태그 아이템 → entity.dolphin.eat(1, 1) · GotFish 참 ·
/// 창작 아니면 하나 줄임 → SUCCESS. 아니면 PASS (super = aqn.b — 끈 등은 living.rs 앞에서 이미)
pub fn interact(srv: &mut crate::server::Server, i: usize, mi: usize) -> bool {
    let Some(h) = srv.players[i].inv.held_item().cloned() else { return false };
    if !is_fishes(&h) {
        return false;
    }
    let pos = srv.mobs.list[mi].b.pos;
    super::sound(srv, "entity.dolphin.eat", pos.x, pos.y, pos.z, 1.0, 1.0);
    set_got_fish(&mut srv.mobs.list[mi], true);
    if !srv.players[i].creative() {
        let p = &mut srv.players[i];
        let held = p.inv.held;
        if let Some(it) = &mut p.inv.main[held] {
            it.count -= 1;
            if it.count <= 0 {
                p.inv.main[held] = None;
            }
        }
        srv.send_slot(i, 36 + held as i16);
    }
    true
}

fn treasure(m: &Mob) -> (i32, i32, i32) {
    st(m).map(|s| s.treasure).unwrap_or((0, 0, 0))
}

/// fx(보물 x, 내 y, 보물 z).a(내 위치, 4.0) closerThan: 칸 가운데 거리² < 16
fn near_treasure(m: &Mob) -> bool {
    let p = treasure(m);
    let (dx, dy, dz) = (p.0 as f64 + 0.5 - m.b.pos.x, m.b.pos.y.floor() + 0.5 - m.b.pos.y, p.2 as f64 + 0.5 - m.b.pos.z);
    dx * dx + dy * dy + dz * dz < 16.0
}

fn water(c: &Ctx, x: f64, y: f64, z: f64) -> bool {
    matches!(c.block(x.floor() as i32, y.floor() as i32, z.floor() as i32) >> 4, 8 | 9)
}

/// bfw.bB (물속) — 발 칸 또는 눈 칸이 물
pub(crate) fn in_water(c: &Ctx, e: &Ent) -> bool {
    water(c, e.pos.x, e.pos.y, e.pos.z) || water(c, e.pos.x, e.pos.y + e.eye, e.pos.z)
}

fn grace(fx: &mut Vec<Fx>, target: i32) {
    fx.push(Fx::M12(super::m12::M12Fx::Effect { target, id: DOLPHINS_GRACE, dur: 100, amp: 0 }));
}

pub fn should(t: &mut DolphinTask, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) -> bool {
    match t {
        DolphinTask::None => false,
        DolphinTask::Treasure { .. } => got_fish(m) && m.air >= 100,
        DolphinTask::SwimWith { player, .. } => {
            let Some(p) = c.closest_player(m.b.pos, 10.0) else {
                *player = None;
                return false;
            };
            *player = Some(p.eid);
            // baf.c.a(): c.bB() (헤엄 플래그) && a.A() != c
            p.swimming && in_water(c, p) && m.attack_target != Some(p.eid)
        }
    }
}

pub fn cont(t: &mut DolphinTask, m: &mut Mob, c: &Ctx) -> bool {
    match t {
        DolphinTask::None => false,
        DolphinTask::Treasure { stuck } => !near_treasure(m) && !*stuck && m.air >= 100,
        DolphinTask::SwimWith { player, .. } => player.and_then(|e| c.ent(e)).is_some_and(|p| p.alive && p.swimming && in_water(c, p) && dist_sq(p.pos, m.b.pos) < 256.0),
    }
}

pub fn start(t: &mut DolphinTask, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match t {
        DolphinTask::None => {}
        DolphinTask::Treasure { stuck } => {
            *stuck = false;
            m.nav.clear();
            let (x, z) = (m.b.pos.x.floor() as i32, m.b.pos.z.floor() as i32);
            let found = super::water_nav::locate_treasure(c, x, z, m.rng.next_float() >= 0.5);
            match found {
                Some((tx, tz)) => {
                    if let Some(s) = st_mut(m) {
                        s.treasure = (tx, 0, tz);
                    }
                    m.meta_dirty = true;
                    fx.push(Fx::Status { eid: m.eid, status: 38 });
                }
                None => *stuck = true,
            }
        }
        DolphinTask::SwimWith { player, .. } => {
            if let Some(p) = *player {
                grace(fx, p);
            }
        }
    }
}

pub fn reset(t: &mut DolphinTask, m: &mut Mob, _c: &Ctx) {
    match t {
        DolphinTask::None => {}
        DolphinTask::Treasure { stuck } => {
            if near_treasure(m) || *stuck {
                set_got_fish(m, false);
            }
        }
        DolphinTask::SwimWith { player, .. } => {
            *player = None;
            m.nav.clear();
        }
    }
}

pub fn update(t: &mut DolphinTask, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match t {
        DolphinTask::None => {}
        DolphinTask::Treasure { stuck } => {
            if !near_treasure(m) && !m.nav.no_path() {
                return;
            }
            let p = treasure(m);
            let (dx, dz) = (p.0 as f64 + 0.5 - m.b.pos.x, p.2 as f64 + 0.5 - m.b.pos.z);
            if dx * dx + dz * dz < 1.0e-8 {
                return;
            }
            if let Some(step) = super::water_nav::pick_dolphin_step(m, c, p) {
                m.look_at_pos(step.x, step.y, step.z, 21.0, 1.0);
            } else {
                *stuck = true;
                return;
            }
            if m.rng.next_int_n(80) == 0 {
                fx.push(Fx::Status { eid: m.eid, status: 38 });
            }
        }
        DolphinTask::SwimWith { speed, player } => {
            let Some(p) = player.and_then(|e| c.ent(e)) else { return };
            let p = p.clone();
            m.look_at(&p, 21.0, 1.0);
            if dist_sq(p.pos, m.b.pos) < 6.25 {
                m.nav.clear();
            } else {
                m.move_to_ent(c, &p, *speed);
            }
            if in_water(c, &p) && m.rng.next_int_n(6) == 0 {
                grace(fx, p.eid);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mob::m16::N16;
    use crate::mob::Kind;

    fn world(tag: &str) -> crate::world::World {
        let dir = crate::scratch().join(format!("mob-dolphin-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut w = crate::world::World::new(&dir, 0, Box::new(crate::gen::FlatGen::classic()));
        for cx in -1..=1 {
            for cz in -1..=1 {
                w.load_chunk(cx, cz);
            }
        }
        w
    }

    fn ctx<'a>(w: &'a crate::world::World, ents: &'a [Ent]) -> Ctx<'a> {
        Ctx { w, ents, tick: 0, day_time: 1000, raining: false, difficulty: 2, griefing: true, mob_loot: true, cramming: 0, sky_sub: crate::mob::sky_subtracted(1000, 0.0, 0.0) }
    }

    fn dolphin() -> Mob {
        let mut m = Mob::new(Kind::M16(N16::Dolphin), 0.5, 10.0, 0.5, 3);
        m.eid = 5;
        m.air = 4800;
        m
    }

    #[test]
    fn mutex_move_look() {
        assert_eq!(mutex(&DolphinTask::Treasure { stuck: false }), 3);
        assert_eq!(mutex(&DolphinTask::SwimWith { speed: 4.0, player: None }), 3);
        assert_eq!(mutex(&DolphinTask::None), 0);
    }

    #[test]
    fn treasure_needs_fish_and_air() {
        let w = world("t1");
        let c = ctx(&w, &[]);
        let mut m = dolphin();
        let mut fx = Vec::new();
        let mut t = DolphinTask::Treasure { stuck: false };
        set_got_fish(&mut m, false);
        assert!(!should(&mut t, &mut m, &c, &mut fx));
        set_got_fish(&mut m, true);
        m.air = 99;
        assert!(!should(&mut t, &mut m, &c, &mut fx));
        m.air = 100;
        assert!(should(&mut t, &mut m, &c, &mut fx));
    }

    #[test]
    fn treasure_not_found_clears_fish() {
        // 평지 생성기는 구조물을 모름 → 막힘 → 계속 거짓 → 끝에서 GotFish 끔
        let w = world("t2");
        let c = ctx(&w, &[]);
        let mut m = dolphin();
        set_got_fish(&mut m, true);
        let mut fx = Vec::new();
        let mut t = DolphinTask::Treasure { stuck: false };
        start(&mut t, &mut m, &c, &mut fx);
        assert!(matches!(t, DolphinTask::Treasure { stuck: true }));
        assert!(!cont(&mut t, &mut m, &c));
        reset(&mut t, &mut m, &c);
        assert!(!got_fish(&m));
    }

    #[test]
    fn swim_with_needs_player_in_water() {
        let w = world("t3");
        let mut p = dolphin().ent();
        p.eid = 9;
        p.player = true;
        p.kind = None;
        p.alive = true;
        p.pos.x += 3.0;
        let ents = vec![p];
        let c = ctx(&w, &ents);
        let mut m = dolphin();
        let mut fx = Vec::new();
        let mut t = DolphinTask::SwimWith { speed: 4.0, player: None };
        // 평지 공기 속 플레이어 → 안 함
        assert!(!should(&mut t, &mut m, &c, &mut fx));
        // 플레이어 없음 → 안 함
        let c0 = ctx(&w, &[]);
        assert!(!should(&mut t, &mut m, &c0, &mut fx));
        assert!(matches!(t, DolphinTask::SwimWith { player: None, .. }));
    }

    #[test]
    fn swim_with_start_gives_grace() {
        let w = world("t4");
        let c = ctx(&w, &[]);
        let mut m = dolphin();
        let mut fx = Vec::new();
        let mut t = DolphinTask::SwimWith { speed: 4.0, player: Some(9) };
        start(&mut t, &mut m, &c, &mut fx);
        assert!(fx.iter().any(|f| matches!(f, Fx::M12(super::super::m12::M12Fx::Effect { target: 9, id: 30, dur: 100, amp: 0 }))));
    }
}
